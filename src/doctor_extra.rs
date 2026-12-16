//! Extra evidence sources for the Crash Doctor that don't require a crash log:
//!   * Papyrus script logs (`Logs/Script/Papyrus.0.log`) — real, always written when enabled
//!   * BSA archive indexing (script names only) so we don't blame the wrong mod
//!   * "Is a crash logger even installed?" check
//!   * Proton / kernel / memory evidence (OOM kills, GPU hangs, Proton `err:` lines, low RAM)
//!
//! Everything here is pure parsing over text or bytes so it can be unit-tested; the thin
//! `*_findings` wrappers do the file / process I/O.

use crate::doctor::{Finding, Severity};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------
// BSA (v104 / v105) script-name index
// ---------------------------------------------------------------------------------------

fn u32le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Parses BSA metadata bytes (header + folder/file records + name block) and returns the
/// lowercase stems of every `.pex` stored under the `scripts` folder.
pub fn bsa_script_names_from_bytes(meta: &[u8]) -> Vec<String> {
    if meta.len() < 36 || &meta[0..4] != b"BSA\0" {
        return vec![];
    }
    let (Some(ver), Some(flags), Some(folders), Some(files), Some(_fnl), Some(_flen)) = (
        u32le(meta, 4),
        u32le(meta, 12),
        u32le(meta, 16),
        u32le(meta, 20),
        u32le(meta, 24),
        u32le(meta, 28),
    ) else {
        return vec![];
    };
    let rec = if ver >= 105 { 24 } else { 16 };
    let mut pos = 36usize;
    // Folder records -> per-folder file counts.
    let mut counts = Vec::with_capacity(folders as usize);
    for _ in 0..folders {
        let Some(c) = u32le(meta, pos + 8) else {
            return vec![];
        };
        counts.push(c as usize);
        pos += rec;
    }
    // File-record blocks (optionally preceded by the folder name).
    let mut folder_names = Vec::with_capacity(counts.len());
    for c in &counts {
        let mut name = String::new();
        if flags & 1 != 0 {
            let Some(&len) = meta.get(pos) else {
                return vec![];
            };
            let len = len as usize;
            let Some(raw) = meta.get(pos + 1..pos + 1 + len) else {
                return vec![];
            };
            name = String::from_utf8_lossy(&raw[..raw.len().saturating_sub(1)]).to_lowercase();
            pos += 1 + len;
        }
        folder_names.push(name);
        pos += c * 16;
    }
    // File-name block.
    if flags & 2 == 0 {
        return vec![];
    }
    let names_raw = meta.get(pos..).unwrap_or(&[]);
    let all_names: Vec<String> = names_raw
        .split(|&b| b == 0)
        .take(files as usize)
        .map(|s| String::from_utf8_lossy(s).to_lowercase())
        .collect();

    let mut out = Vec::new();
    let mut idx = 0usize;
    for (fi, c) in counts.iter().enumerate() {
        let is_scripts = folder_names[fi].replace('\\', "/") == "scripts";
        for _ in 0..*c {
            if is_scripts {
                if let Some(n) = all_names.get(idx) {
                    if let Some(stem) = n.strip_suffix(".pex") {
                        out.push(stem.to_string());
                    }
                }
            }
            idx += 1;
        }
    }
    out
}

pub fn bsa_script_names(path: &Path) -> Vec<String> {
    let Ok(mut f) = fs::File::open(path) else {
        return vec![];
    };
    let mut hdr = [0u8; 36];
    if f.read_exact(&mut hdr).is_err() || &hdr[0..4] != b"BSA\0" {
        return vec![];
    }
    let ver = u32le(&hdr, 4).unwrap_or(0);
    let flags = u32le(&hdr, 12).unwrap_or(0) as u64;
    let folders = u32le(&hdr, 16).unwrap_or(0) as u64;
    let files = u32le(&hdr, 20).unwrap_or(0) as u64;
    let fnl = u32le(&hdr, 24).unwrap_or(0) as u64;
    let flen = u32le(&hdr, 28).unwrap_or(0) as u64;
    let rec = if ver >= 105 { 24 } else { 16 };
    let mut total = 36 + folders * rec + files * 16;
    if flags & 1 != 0 {
        total += fnl + folders;
    }
    if flags & 2 != 0 {
        total += flen;
    }
    if total > 128 * 1024 * 1024 {
        return vec![];
    }
    let mut meta = vec![0u8; total as usize];
    if f.seek(SeekFrom::Start(0)).is_err() || f.read_exact(&mut meta).is_err() {
        return vec![];
    }
    bsa_script_names_from_bytes(&meta)
}

// ---------------------------------------------------------------------------------------
// Papyrus log parsing
// ---------------------------------------------------------------------------------------

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PapyrusSummary {
    /// class name (as written in log) -> occurrences of "Cannot open store for class"
    pub missing_scripts: BTreeMap<String, usize>,
    /// script -> (property names that could not be bound)
    pub unbound_props: BTreeMap<String, BTreeSet<String>>,
    /// script -> occurrences of "Unable to bind script ... base types do not match"
    pub base_type_mismatch: BTreeMap<String, usize>,
    /// function name -> occurrences of "Cannot call F() on a None object"
    pub none_calls: BTreeMap<String, usize>,
    pub lines: usize,
}

fn strip_ts(line: &str) -> &str {
    let l = line.trim();
    if l.starts_with('[') {
        if let Some(end) = l.find("] ") {
            return &l[end + 2..];
        }
    }
    l
}

pub fn parse_papyrus_log(text: &str) -> PapyrusSummary {
    let mut s = PapyrusSummary::default();
    for raw in text.lines() {
        s.lines += 1;
        let l = strip_ts(raw);
        if let Some(rest) = l.strip_prefix("Cannot open store for class \"") {
            if let Some(end) = rest.find('"') {
                *s.missing_scripts.entry(rest[..end].to_string()).or_default() += 1;
            }
        } else if let Some(rest) = l.strip_prefix("error: Unable to bind script ") {
            if let Some(end) = rest.find(' ') {
                if l.contains("base types do not match") {
                    *s.base_type_mismatch.entry(rest[..end].to_string()).or_default() += 1;
                }
            }
        } else if let Some(rest) = l.strip_prefix("error: Property ") {
            // "Property P on script S attached to ... cannot be bound because <nullptr form> ..."
            if let (Some(on), true) = (rest.find(" on script "), l.contains("cannot be bound")) {
                let prop = &rest[..on];
                let after = &rest[on + " on script ".len()..];
                if let Some(end) = after.find(" attached") {
                    s.unbound_props
                        .entry(after[..end].to_string())
                        .or_default()
                        .insert(prop.to_string());
                }
            }
        } else if let Some(rest) = l.strip_prefix("error: Cannot call ") {
            if l.contains("on a None object") {
                if let Some(p) = rest.find('(') {
                    *s.none_calls.entry(rest[..p].to_string()).or_default() += 1;
                }
            }
        }
    }
    s
}

/// Scripts shipped by Bethesda (base game / DLC / Creation Club). Their log noise is normal
/// and must NOT be blamed on the user's mods.
pub fn is_vanilla_script(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("cc")
        || n.contains("_cc")
        || n.starts_with("dlc")
        || n.starts_with("sse_")
        || n.starts_with("default")
        || n.starts_with("tif__")
        || n.starts_with("tif_")
        || n.starts_with("qf_")
        || n.starts_with("sf_")
        || n.starts_with("pf_")
        || n.starts_with("prkf_")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    Loose,
    Archive(String),
    Missing,
}

pub struct ScriptIndex {
    loose: BTreeSet<String>,
    archives: BTreeMap<String, String>, // script stem -> archive file name
}

impl ScriptIndex {
    pub fn build(data_dir: &Path) -> Self {
        let mut loose = BTreeSet::new();
        if let Ok(rd) = fs::read_dir(data_dir) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().eq_ignore_ascii_case("scripts") {
                    if let Ok(inner) = fs::read_dir(e.path()) {
                        for f in inner.flatten() {
                            let n = f.file_name().to_string_lossy().to_lowercase();
                            if let Some(stem) = n.strip_suffix(".pex") {
                                loose.insert(stem.to_string());
                            }
                        }
                    }
                }
            }
        }
        let mut archives = BTreeMap::new();
        if let Ok(rd) = fs::read_dir(data_dir) {
            let mut bsas: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .map(|x| x.to_string_lossy().eq_ignore_ascii_case("bsa"))
                        .unwrap_or(false)
                })
                .collect();
            bsas.sort();
            for b in bsas {
                let bname = b.file_name().unwrap_or_default().to_string_lossy().to_string();
                for s in bsa_script_names(&b) {
                    archives.entry(s).or_insert_with(|| bname.clone());
                }
            }
        }
        ScriptIndex { loose, archives }
    }

    pub fn provider(&self, script: &str) -> Provider {
        let k = script.to_lowercase();
        if self.loose.contains(&k) {
            Provider::Loose
        } else if let Some(a) = self.archives.get(&k) {
            Provider::Archive(a.clone())
        } else {
            Provider::Missing
        }
    }
}

fn top<K: Clone + Ord>(m: &BTreeMap<K, usize>, n: usize) -> Vec<(K, usize)> {
    let mut v: Vec<(K, usize)> = m.iter().map(|(k, c)| (k.clone(), *c)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(n);
    v
}

/// Turns a parsed Papyrus log into findings, attributing scripts using `provider`.
pub fn papyrus_findings_from_summary(
    s: &PapyrusSummary,
    provider: &dyn Fn(&str) -> Provider,
) -> Vec<Finding> {
    let mut out = Vec::new();

    // 1. Scripts that are referenced by plugins but exist nowhere (not loose, not in any BSA).
    let missing: BTreeMap<String, usize> = s
        .missing_scripts
        .iter()
        .filter(|(n, _)| !is_vanilla_script(n) && provider(n) == Provider::Missing)
        .map(|(n, c)| (n.clone(), *c))
        .collect();
    if !missing.is_empty() {
        let names = top(&missing, 8);
        let script_names: Vec<String> = missing.keys().cloned().collect();
        out.push(Finding {
            id: "papyrus-missing-scripts".into(),
            severity: Severity::Info,
            title: format!("{} mod script(s) were referenced in Papyrus log but not found on disk", missing.len()),
            explanation: "Papyrus logged 'Cannot open store for class' for these scripts. This is usually harmless save-game residue, optional compatibility checks (e.g. UIExtensions, Legacy of the Dragonborn, or CC patches), or scripts removed in a mod update—only investigate if one of those specific mods is misbehaving."
                .into(),
            evidence: names.iter().map(|(n, c)| format!("{n}  (x{c})")).collect(),
            how_to_fix: "No action needed unless a specific mod feature is broken. If it is, reinstall that mod or extract its scripts."
                .into(),
            auto_fix: Some(crate::doctor::FixAction::RecoverMissingScripts { script_names }),
        });
    }

    // 2. Scripts that exist but can't find forms they depend on.
    let mut unbound: Vec<(String, usize)> = s
        .unbound_props
        .iter()
        .filter(|(n, _)| !is_vanilla_script(n))
        .map(|(n, p)| (n.clone(), p.len()))
        .collect();
    unbound.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    if !unbound.is_empty() {
        let ev: Vec<String> = unbound
            .iter()
            .take(8)
            .map(|(n, c)| {
                let src = match provider(n) {
                    Provider::Loose => "loose script file".to_string(),
                    Provider::Archive(a) => format!("from archive {a}"),
                    Provider::Missing => "script file not found".to_string(),
                };
                format!("{n}: {c} property(ies) point at things that don't exist ({src})")
            })
            .collect();
        out.push(Finding {
            id: "papyrus-unbound-properties".into(),
            severity: Severity::Info,
            title: format!("{} mod script(s) have optional/unbound properties in plugins", unbound.len()),
            explanation: "These scripts have properties referencing FormIDs not present in your current loadout (common in large mods like Heljarchen Farm or Lucien when optional DLC/patch records are omitted). They only disable that specific minor feature (e.g. an optional workbench or display case) and are generally harmless unless you notice an issue in that specific area."
                .into(),
            evidence: ev,
            how_to_fix: "No action needed unless a specific mod feature misbehaves. If you encounter an issue, verify if that mod offers an optional patch."
                .into(),
            auto_fix: None,
        });
    }

    // 3. Type mismatches for non-vanilla scripts.
    let mism: BTreeMap<String, usize> = s
        .base_type_mismatch
        .iter()
        .filter(|(n, _)| !is_vanilla_script(n))
        .map(|(n, c)| (n.clone(), *c))
        .collect();
    if !mism.is_empty() {
        out.push(Finding {
            id: "papyrus-base-type-mismatch".into(),
            severity: Severity::Info,
            title: format!("{} mod script(s) have minor object type binding mismatches", mism.len()),
            explanation: "A script was compiled for one object type but attached to another in a plugin record. This is a common minor author defect in mods (like custom activator crates or quest triggers). Skyrim safely ignores the binding."
                .into(),
            evidence: top(&mism, 8).iter().map(|(n, c)| format!("{n}  (x{c})")).collect(),
            how_to_fix: "Harmless engine notice from mod authors. No action needed."
                .into(),
            auto_fix: None,
        });
    }

    // 4. Runtime errors worth knowing about, but rarely fatal.
    let nones: usize = s.none_calls.values().sum();
    if nones >= 20 {
        let t = top(&s.none_calls, 4);
        out.push(Finding {
            id: "papyrus-none-calls".into(),
            severity: Severity::Info,
            title: format!("Scripts tried to use something that doesn't exist {nones} times"),
            explanation: "A script called a function on an object that isn't there. A few of these \
                are normal; hundreds can mean a mod is broken or a required mod is missing."
                .into(),
            evidence: t.iter().map(|(f, c)| format!("{f}()  x{c}")).collect(),
            how_to_fix: "If a mod seems broken, check its requirements are installed.".into(),
            auto_fix: None,
        });
    }
    out
}

pub fn papyrus_findings(logs_script_dir: &Path, data_dir: &Path) -> Vec<Finding> {
    let log = fs::read(logs_script_dir.join("Papyrus.0.log"))
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .ok();
    let Some(text) = log else {
        return vec![Finding {
            id: "papyrus-log-clean".into(),
            severity: Severity::Ok,
            title: "Papyrus script logs are clean".into(),
            explanation: "No active Papyrus script errors or missing classes were recorded for the current session.".into(),
            evidence: vec!["Papyrus.0.log is clean or empty".into()],
            how_to_fix: String::new(),
            auto_fix: None,
        }];
    };
    let summary = parse_papyrus_log(&text);
    let idx = ScriptIndex::build(data_dir);
    papyrus_findings_from_summary(&summary, &|n| idx.provider(n))
}

// ---------------------------------------------------------------------------------------
// Crash logger installed?
// ---------------------------------------------------------------------------------------

pub fn proton_log_path_for(app_id: &str) -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let p = PathBuf::from(&home);
    let candidates = [
        p.join(format!("steam-{app_id}.log")),
        p.join(format!(".var/app/com.valvesoftware.Steam/steam-{app_id}.log")),
    ];
    candidates.into_iter().find(|c| c.is_file())
}

pub fn is_proton_interceptor_active(app_id: &str) -> bool {
    if std::env::var("PROTON_LOG").map(|v| v == "1").unwrap_or(false) {
        return true;
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let candidates = [
        format!("{}/.local/share/Steam/userdata", home),
        format!("{}/.steam/steam/userdata", home),
        format!("{}/.var/app/com.valvesoftware.Steam/.local/share/Steam/userdata", home),
    ];
    for base in &candidates {
        if let Ok(rd) = fs::read_dir(base) {
            for entry in rd.flatten() {
                let vdf_path = entry.path().join("config/localconfig.vdf");
                if let Ok(content) = fs::read_to_string(&vdf_path) {
                    let needle = format!("\"{}\"", app_id);
                    let mut search_from = 0;
                    while let Some(rel) = content[search_from..].find(&needle) {
                        let pos = search_from + rel;
                        let slice = &content[pos..pos.saturating_add(1600).min(content.len())];
                        if slice.contains("export PROTON_LOG=1;")
                            || (slice.contains("PROTON_LOG=1") && !slice.contains("PROTON_LOG=1 echo"))
                        {
                            return true;
                        }
                        search_from = pos + needle.len();
                    }
                }
            }
        }
    }
    false
}

pub fn crash_logger_finding(plugins_dir: Option<&Path>, runtime: Option<&str>, app_id: &str) -> Option<Finding> {
    let has = plugins_dir
        .and_then(|pd| fs::read_dir(pd).ok())
        .map(|rd| {
            rd.flatten().any(|e| {
                let p = e.path();
                if !p.is_file() {
                    return false;
                }
                let n = e.file_name().to_string_lossy().to_lowercase();
                n.ends_with(".dll")
                    && (n.contains("crashlogger")
                        || n.contains("netscriptframework")
                        || n.contains("trainwreck")
                        || n.contains("crash_logger"))
            })
        })
        .unwrap_or(false);
    if has {
        return None;
    }

    if is_proton_interceptor_active(app_id) {
        if let Some(log_path) = proton_log_path_for(app_id) {
            return Some(Finding {
                id: "proton-crash-interceptor-active".into(),
                severity: Severity::Ok,
                title: "Host-Level Proton Crash Interceptor is active".into(),
                explanation: format!(
                    "Proton is configured with PROTON_LOG=1 and writing crash/exception logs to {}. Lodestone will catch any game crash in plain English with 0 SKSE plugin dependencies.",
                    log_path.display()
                ),
                evidence: vec![
                    "Proton crash logging enabled in Steam launch options (PROTON_LOG=1)".into(),
                    format!("Log file present: {}", log_path.display()),
                ],
                how_to_fix: String::new(),
                auto_fix: None,
            });
        }
        return Some(Finding {
            id: "proton-crash-interceptor-pending".into(),
            severity: Severity::Info,
            title: "Proton Crash Interceptor configured, but no Proton log file exists yet".into(),
            explanation: format!(
                "PROTON_LOG=1 is present in Steam's localconfig.vdf for AppID {app_id}, but ~/steam-{app_id}.log has not been created yet. If Steam was already running when you enabled it, Steam ignores disk edits until restarted (and may overwrite them on exit)."
            ),
            evidence: vec![format!("Expected log not found yet: ~/steam-{app_id}.log")],
            how_to_fix: format!("Quit Steam completely, re-apply or verify `PROTON_LOG=1 %command%` in Steam -> Properties -> Launch Options, and launch the game from Steam."),
            auto_fix: Some(crate::doctor::FixAction::EnableProtonCrashInterceptor),
        });
    }

    let is_17 = runtime.map(|r| r.starts_with("1.7.")).unwrap_or(false);
    Some(Finding {
        id: "proton-crash-interceptor-available".into(),
        severity: if is_17 { Severity::Info } else { Severity::Warning },
        title: "Host-Level Proton Crash Interceptor is ready to activate".into(),
        explanation: "Lodestone can catch any Skyrim/Oblivion crash directly from the Proton/Wine compatibility layer without needing an in-game SKSE crash logger mod. This never breaks across game updates.".into(),
        evidence: vec!["No in-game crash logger active and PROTON_LOG=1 not yet configured in Steam".into()],
        how_to_fix: "Enable Proton Crash Interceptor in Steam launch options (and restart Steam if it is running) so Lodestone can diagnose any crash automatically.".into(),
        auto_fix: Some(crate::doctor::FixAction::EnableProtonCrashInterceptor),
    })
}

// ---------------------------------------------------------------------------------------
// System / Proton evidence
// ---------------------------------------------------------------------------------------

/// Parses kernel journal lines already filtered by `journalctl -g`.
pub fn journal_findings(text: &str) -> Vec<Finding> {
    let mut oom: Vec<String> = vec![];
    let mut gpu: Vec<String> = vec![];
    let mut seg: Vec<String> = vec![];
    for line in text.lines() {
        let l = line.to_lowercase();
        if l.contains("out of memory") || l.contains("oom-kill") || l.contains("oom_reaper") {
            oom.push(line.trim().to_string());
        } else if l.contains("amdgpu")
            && (l.contains("timeout") || l.contains("gpu reset") || l.contains("ring") && l.contains("fail") || l.contains("hang"))
        {
            gpu.push(line.trim().to_string());
        } else if (l.contains("segfault") || l.contains("general protection") || l.contains("traps:"))
            && (l.contains("skyrimse") || l.contains("wine") || l.contains("proton"))
        {
            seg.push(line.trim().to_string());
        }
    }
    let mut out = Vec::new();
    let mk = |id: &str, sev, title: &str, expl: &str, fix: &str, ev: Vec<String>| Finding {
        id: id.into(),
        severity: sev,
        title: title.into(),
        explanation: expl.into(),
        evidence: ev.into_iter().take(3).collect(),
        how_to_fix: fix.into(),
        auto_fix: None,
    };
    if !oom.is_empty() {
        let mut f = mk(
            "sys-oom",
            Severity::Critical,
            "Your computer ran out of memory and Linux shut down a program",
            "Linux kills programs when RAM and swap run out. If Skyrim vanished suddenly, this is a \
             likely cause. Modded Skyrim needs a lot of RAM.",
            "Close other apps (browser, editors) before playing, lower texture/LOD settings, or add RAM.",
            oom,
        );
        f.auto_fix = Some(crate::doctor::FixAction::TuneDisplayAndVram);
        out.push(f);
    }
    if !gpu.is_empty() {
        let mut f = mk(
            "sys-gpu-hang",
            Severity::Critical,
            "Your graphics card stopped responding",
            "The GPU driver reported a timeout or reset. This freezes the screen or the whole PC and \
             is often caused by too much video memory use or a display-mode switch.",
            "Lower shadow/LOD/texture settings, use borderless-window mode, and update graphics drivers.",
            gpu,
        );
        f.auto_fix = Some(crate::doctor::FixAction::TuneDisplayAndVram);
        out.push(f);
    }
    if !seg.is_empty() {
        out.push(mk(
            "sys-segfault",
            Severity::Warning,
            "The system recorded Skyrim/Proton crashing",
            "The kernel logged a hard fault in the game or its Wine layer.",
            "Check the Crash Doctor items above; if none apply, try without the newest mods.",
            seg,
        ));
    }
    out
}

/// Parses a Proton log (`PROTON_LOG=1` -> `~/steam-<appid>.log`).
pub fn proton_log_findings(text: &str) -> Vec<Finding> {
    let mut hits: Vec<String> = vec![];
    let mut has_access_violation = false;
    let mut has_missing_dll = false;
    let mut has_device_lost = false;
    let mut has_oom = false;
    let mut fault_dll: Option<String> = None;
    let system_dlls = [
        "ntdll.dll",
        "kernel32.dll",
        "kernelbase.dll",
        "ucrtbase.dll",
        "msvcrt.dll",
        "msvcp140.dll",
        "msvcp140_1.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
        "concrt140.dll",
        "d3d11.dll",
        "dxgi.dll",
    ];
    for line in text.lines() {
        let l = line.to_lowercase();
        let matched = l.contains("unhandled exception")
            || l.contains("page fault on")
            || l.contains("vk_error_device_lost")
            || l.contains("dxvkmemoryallocator: memory allocation failed")
            || (l.contains("err:virtual") && l.contains("out of memory"))
            || l.contains("err:seh")
            || l.contains("virtual_unwind backtrace:")
            || l.contains("err:module:import_dll")
            || l.contains("c0000005")
            || l.contains("c00000fd")
            || l.contains("fatal error")
            || l.contains("assertion failed")
            || l.contains("terminate called")
            || l.contains("sigsegv")
            || l.contains("sigabrt");
        if matched {
            if fault_dll.is_none() && l.contains("virtual_unwind backtrace:") {
                if let Some(s) = line.find("L\"") {
                    let rest = &line[s + 2..];
                    if let Some(e) = rest.find('"') {
                        let m = &rest[..e];
                        if !system_dlls.contains(&m.to_lowercase().as_str()) {
                            fault_dll = Some(m.to_string());
                        }
                    }
                }
            }
            if l.contains("page fault on") || l.contains("c0000005") {
                has_access_violation = true;
            }
            if l.contains("err:module:import_dll") {
                has_missing_dll = true;
            }
            if l.contains("vk_error_device_lost") || l.contains("dxvkmemoryallocator: memory allocation failed") {
                has_device_lost = true;
            }
            if l.contains("out of memory") {
                has_oom = true;
            }
            hits.push(line.trim().chars().take(220).collect());
        }
    }
    if hits.is_empty() {
        return vec![];
    }
    let mut reasons = Vec::new();
    if has_missing_dll {
        reasons.push("a required DLL failed to load (import_dll)");
    }
    if has_access_violation {
        reasons.push("the game hit a memory access violation / page fault (often a corrupt .nif mesh, incompatible SKSE/OBSE DLL, or missing asset)");
    }
    if has_device_lost {
        reasons.push("the GPU/Vulkan driver reported VK_ERROR_DEVICE_LOST (VRAM exhaustion or driver timeout)");
    }
    if has_oom {
        reasons.push("virtual memory ran out");
    }
    if fault_dll.is_some() {
        reasons.insert(0, "a mod DLL crashed");
    }
    let explanation = if let Some(ref dll) = fault_dll {
        format!(
            "The crash occurred inside `{}` ({}). Update, reconfigure, or disable `{}` if the crash persists.",
            dll,
            if reasons.len() > 1 { reasons[1..].join("; ") } else { "unhandled exception".to_string() },
            dll
        )
    } else if reasons.is_empty() {
        "Proton (the Windows compatibility layer) recorded fatal exception/crash lines.".to_string()
    } else {
        format!("Proton's crash log shows: {}.", reasons.join("; "))
    };
    let title = if let Some(ref dll) = fault_dll {
        format!("Proton caught a crash inside '{}' ({} trace lines)", dll, hits.len())
    } else {
        format!("Proton captured {} crash/error line(s) from the game", hits.len())
    };
    vec![Finding {
        id: "proton-log-errors".into(),
        severity: Severity::Critical,
        title,
        explanation,
        evidence: hits.into_iter().take(6).collect(),
        how_to_fix: "Review the captured exception lines below and fix any Critical items above (corrupt assets, incompatible DLLs, or VRAM guard).".into(),
        auto_fix: None,
    }]
}

pub fn low_ram_finding(meminfo: &str) -> Option<Finding> {
    let kb: u64 = meminfo
        .lines()
        .find(|l| l.starts_with("MemTotal:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    let gib = kb as f64 / 1024.0 / 1024.0;
    if gib >= 11.5 {
        return None;
    }
    Some(Finding {
        id: "low-ram".into(),
        severity: Severity::Warning,
        title: format!("Only {gib:.1} GB of RAM — heavily modded Bethesda games want 12 GB or more"),
        explanation: "With many mods the game uses 4–6 GB by itself, and the desktop, browser and Proton \
            add more. When memory runs out the computer slows to a crawl or freezes."
            .into(),
        evidence: vec![format!("MemTotal: {gib:.2} GiB")],
        how_to_fix: "Close other programs while playing, lower texture and LOD settings, and use a \
            swap file/zram. Adding RAM is the real fix."
            .into(),
        auto_fix: Some(crate::doctor::FixAction::TuneDisplayAndVram),
    })
}

pub fn system_findings() -> Vec<Finding> {
    system_findings_for(crate::real_skyrim::active_game())
}

pub fn system_findings_for(game: crate::real_skyrim::GameKind) -> Vec<Finding> {
    let mut out = Vec::new();
    if let Ok(m) = fs::read_to_string("/proc/meminfo") {
        out.extend(low_ram_finding(&m));
    }
    // Proton log, only if the user enabled PROTON_LOG=1.
    if let Some(plog) = proton_log_path_for(game.steam_app_id()) {
        if let Ok(mut f) = fs::File::open(&plog) {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            let start = len.saturating_sub(8 * 1024 * 1024);
            let mut buf = Vec::new();
            if f.seek(SeekFrom::Start(start)).is_ok() && f.read_to_end(&mut buf).is_ok() {
                out.extend(proton_log_findings(&String::from_utf8_lossy(&buf)));
            }
        }
    }
    // Kernel journal (last 3 days), pre-filtered so we never ingest firewall spam.
    let pat = "Out of memory|oom-kill|oom_reaper|amdgpu.*(timeout|reset|hang)|SkyrimSE|Oblivion|segfault.*(wine|proton)";
    if let Ok(o) = std::process::Command::new("journalctl")
        .args(["-k", "--since", "-3 days", "--no-pager", "-o", "short-iso", "-g", pat])
        .output()
    {
        if o.status.success() || !o.stdout.is_empty() {
            out.extend(journal_findings(&String::from_utf8_lossy(&o.stdout)));
        }
    }
    // Userspace systemd-coredump entries (catches crashes even without PROTON_LOG=1; -t is indexed & fast)
    if let Ok(o) = std::process::Command::new("journalctl")
        .args(["-t", "systemd-coredump", "--since", "-3 days", "--no-pager", "-n", "20", "-o", "short-iso"])
        .output()
    {
        if (o.status.success() || !o.stdout.is_empty()) && !out.iter().any(|f| f.id == "sys-segfault") {
            let txt = String::from_utf8_lossy(&o.stdout);
            let lines: Vec<String> = txt
                .lines()
                .filter(|l| {
                    let low = l.to_lowercase();
                    low.contains("skyrimse") || low.contains("oblivion") || low.contains("wine") || low.contains("proton")
                })
                .map(|l| l.trim().to_string())
                .collect();
            if !lines.is_empty() {
                out.push(Finding {
                    id: "sys-coredump".into(),
                    severity: Severity::Warning,
                    title: "Linux recorded a game/Proton crash (coredump)".into(),
                    explanation: "systemd-coredump logged a hard crash in the game or Proton layer. Enable the Host-Level Proton Crash Interceptor (`PROTON_LOG=1 %command%` in Steam Launch Options) to capture the full exception and backtrace.".into(),
                    evidence: lines.into_iter().take(4).collect(),
                    how_to_fix: "Check the Crash Doctor items above, or enable Proton Crash Interceptor and reproduce once to capture the full exception.".into(),
                    auto_fix: None,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines copied verbatim (modulo timestamps) from a real Papyrus.0.log on this machine.
    const REAL_PAPYRUS: &str = "\
[11/06/2026 - 02:21:08PM] Papyrus log opened (PC)
[11/06/2026 - 02:21:09PM] Cannot open store for class \"DLCDwarvenPuzzleWinterFreezing\", missing file?
[11/06/2026 - 02:21:10PM] Cannot open store for class \"SSE_SF_ccFFBSSE001_QuestScene_02005EB3\", missing file?
[11/06/2026 - 02:21:10PM] Cannot open store for class \"HSMMustMixerScript\", missing file?
[11/06/2026 - 02:21:10PM] Cannot open store for class \"HSMMustMixerScript\", missing file?
[11/06/2026 - 02:21:10PM] error: Unable to bind script SSE_SF_ccFFBSSE001_QuestScene_02005EB3 to  (FE01B934) because their base types do not match
[11/06/2026 - 02:21:10PM] error: Unable to bind script SKHFLootCrateOpen to  (3E001234) because their base types do not match
[11/06/2026 - 02:21:11PM] error: Property StaticWeapon on script LevelersDisplayDaedricWpnScript attached to  (3A0D7EC1) cannot be bound because <nullptr form> is not the right type
[11/06/2026 - 02:21:11PM] error: Property LevDisplayContREF on script LevelersDisplayDaedricWpnScript attached to  (3A0D7EC1) cannot be bound because <nullptr form> is not the right type
[11/06/2026 - 02:21:12PM] warning: Property pDoomWarriorRemovedMSG on script CheatRoomDoomShrineScript attached to  (3A001111) cannot be initialized because the value is not available
[11/06/2026 - 09:47:41PM] error: Cannot call AddItem() on a None object, aborting function call
";

    #[test]
    fn parses_real_papyrus_lines() {
        let s = parse_papyrus_log(REAL_PAPYRUS);
        assert_eq!(s.missing_scripts["HSMMustMixerScript"], 2);
        assert_eq!(s.base_type_mismatch["SKHFLootCrateOpen"], 1);
        assert_eq!(s.unbound_props["LevelersDisplayDaedricWpnScript"].len(), 2);
        assert_eq!(s.none_calls["AddItem"], 1);
        // warnings (cannot be initialized) must not be counted as unbound errors
        assert!(!s.unbound_props.contains_key("CheatRoomDoomShrineScript"));
    }

    #[test]
    fn vanilla_and_cc_noise_is_never_blamed_on_user_mods() {
        let s = parse_papyrus_log(REAL_PAPYRUS);
        let f = papyrus_findings_from_summary(&s, &|_| Provider::Missing);
        let all = f.iter().flat_map(|x| x.evidence.clone()).collect::<Vec<_>>().join("\n");
        assert!(!all.contains("DLCDwarven"), "{all}");
        assert!(!all.contains("ccFFBSSE001"), "{all}");
        assert!(all.contains("HSMMustMixerScript"), "{all}");
        assert!(all.contains("SKHFLootCrateOpen"), "{all}");
    }

    #[test]
    fn script_present_in_archive_is_not_reported_missing() {
        let s = parse_papyrus_log(REAL_PAPYRUS);
        let f = papyrus_findings_from_summary(&s, &|n| {
            if n == "HSMMustMixerScript" {
                Provider::Archive("Honeystrand.bsa".into())
            } else {
                Provider::Missing
            }
        });
        assert!(f.iter().all(|x| x.id != "papyrus-missing-scripts"));
    }

    #[test]
    fn unbound_properties_name_the_providing_archive() {
        let s = parse_papyrus_log(REAL_PAPYRUS);
        let f = papyrus_findings_from_summary(&s, &|n| {
            if n == "LevelersDisplayDaedricWpnScript" {
                Provider::Archive("Leveler.bsa".into())
            } else {
                Provider::Missing
            }
        });
        let ev = f.iter().find(|x| x.id == "papyrus-unbound-properties").unwrap();
        assert!(ev.evidence[0].contains("Leveler.bsa"), "{:?}", ev.evidence);
    }

    fn build_bsa() -> Vec<u8> {
        // v105, flags: include dir names (1) + file names (2).
        let folders = [("scripts", vec!["a.pex", "b.PEX"]), ("meshes\\x", vec!["m.nif"])];
        let file_count: usize = folders.iter().map(|f| f.1.len()).sum();
        let total_folder_names: usize = folders.iter().map(|f| f.0.len() + 1).sum();
        let total_file_names: usize = folders.iter().flat_map(|f| f.1.iter()).map(|n| n.len() + 1).sum();
        let mut b = Vec::new();
        b.extend_from_slice(b"BSA\0");
        for v in [105u32, 36, 3, folders.len() as u32, file_count as u32, total_folder_names as u32, total_file_names as u32] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&[0u8; 4]); // file flags + pad
        for f in &folders {
            b.extend_from_slice(&[0u8; 8]); // hash
            b.extend_from_slice(&(f.1.len() as u32).to_le_bytes());
            b.extend_from_slice(&[0u8; 4]); // pad
            b.extend_from_slice(&[0u8; 8]); // offset
        }
        for f in &folders {
            b.push((f.0.len() + 1) as u8);
            b.extend_from_slice(f.0.as_bytes());
            b.push(0);
            for _ in &f.1 {
                b.extend_from_slice(&[0u8; 16]);
            }
        }
        for f in &folders {
            for n in &f.1 {
                b.extend_from_slice(n.as_bytes());
                b.push(0);
            }
        }
        b
    }

    #[test]
    fn indexes_only_scripts_folder_in_bsa() {
        let names = bsa_script_names_from_bytes(&build_bsa());
        assert_eq!(names, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn journal_detects_oom_and_gpu_hang() {
        let t = "2026-11-06T11:02:01-0700 zora kernel: Out of memory: Killed process 4242 (SkyrimSE.exe) total-vm:9000kB\n\
                 2026-11-06T11:02:05-0700 zora kernel: amdgpu 0000:03:00.0: ring gfx timeout, signaled seq=1\n";
        let ids: Vec<String> = journal_findings(t).into_iter().map(|f| f.id).collect();
        assert!(ids.contains(&"sys-oom".to_string()), "{ids:?}");
        assert!(ids.contains(&"sys-gpu-hang".to_string()), "{ids:?}");
    }

    #[test]
    fn low_ram_flags_this_machine_but_not_a_big_one() {
        assert!(low_ram_finding("MemTotal:        7442496 kB\n").is_some());
        assert!(low_ram_finding("MemTotal:       32000000 kB\n").is_none());
    }

    #[test]
    fn proton_log_flags_device_lost() {
        let f = proton_log_findings("0124:err:seh:dispatch_exception boom\nfine line\nVK_ERROR_DEVICE_LOST\n");
        assert_eq!(f.len(), 1);
        assert!(f[0].evidence.len() == 2);
        assert!(proton_log_findings("all good\n").is_empty());
    }
}
