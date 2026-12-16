//! Real Crash Doctor: inspects the user's ACTUAL Skyrim install (no sample data).
//!
//! It answers "why won't my game work / why did it crash?" in plain English by checking:
//!   * SKSE loader/runtime DLL presence and version match
//!   * `skse64.log` (plugins SKSE refused to load, and why)
//!   * every SKSE plugin DLL (old 1.5.97-only vs. modern version-independent exports)
//!   * Address Library `.bin` for the detected runtime
//!   * `Plugins.txt` entries (missing files, missing masters, plugin-count limit)
//!   * real crash logs (CrashLogger / .NET Script Framework) when present
//!
//! Every finding carries concrete evidence. Nothing is guessed: when the data needed to
//! decide is missing, the doctor says so instead of inventing a culprit.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    Warning,
    Info,
    Ok,
}

/// An action Lodestone can perform automatically (and reversibly).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixAction {
    /// Move an incompatible SKSE plugin DLL into `Data/SKSE/Plugins/_lodestone_disabled/`.
    QuarantineDll { path: String },
    /// Remove `Plugins.txt` lines that point at files that don't exist.
    PrunePluginsTxt { entries: Vec<String> },
    /// Downloads or installs a missing master required by other mods.
    ResolveMissingMaster { master_filename: String },
    /// Configures SkyrimPrefs.ini for Borderless Window mode & adds dxvk.conf memory guard.
    TuneDisplayAndVram,
    /// Enables a disabled plugin required as a master.
    EnablePlugin { plugin_name: String },
    /// Re-sorts Plugins.txt so masters load before their dependents.
    ReorderPlugins,
    /// Generates / rebuilds a fresh Plugins.txt from installed Data/ plugins.
    RebuildPluginsTxt,
    /// Recovers missing scripts from local archives or opens Nexus for missing packages.
    RecoverMissingScripts { script_names: Vec<String> },
    /// Installs or guides installation of CrashLogger SSE.
    InstallCrashLogger,
    /// Installs or guides installation of SKSE64.
    InstallSkse,
    /// Installs or guides installation of Address Library.
    InstallAddressLibrary,
    /// Repairs 0-byte or truncated scripts/textures/meshes from archives or quarantines them.
    RepairCorruptAssets,
    /// Merges recursive case-duplicate subdirectories under Data/ into canonical folders.
    MergeCaseDuplicates,
    /// Generates missing .seq files for plugins with Start-Game-Enabled quests.
    GenerateSeqFiles,
    /// Syncs renamed mod voice/FaceGen folders and cleans redundant Oldrim vanilla overrides.
    SyncMismatchedModFolders,
    /// Installs or runs FNIS / Behavior Engine when SexLab or FNIS behavior packs are present.
    InstallOrRunFnis,
    /// Enables Proton-level crash interception (PROTON_LOG=1) in Steam launch options.
    EnableProtonCrashInterceptor,
    /// Extracts missing MCM translation files (e.g. SexLab_ENGLISH.txt) from local archives.
    RecoverMissingTranslations { missing: Vec<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub severity: Severity,
    pub title: String,
    /// Plain-English explanation for someone who has never modded.
    pub explanation: String,
    /// Raw facts that led to this conclusion.
    pub evidence: Vec<String>,
    /// What the user should do (always present for non-OK findings).
    pub how_to_fix: String,
    pub auto_fix: Option<FixAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub game_root: String,
    pub data_dir: String,
    pub runtime_version: Option<String>,
    pub skse_version: Option<String>,
    pub findings: Vec<Finding>,
}

impl DoctorReport {
    pub fn count(&self, s: Severity) -> usize {
        self.findings.iter().filter(|f| f.severity == s).count()
    }
}

struct Ctx {
    root: PathBuf,
    data: PathBuf,
    plugins_txt: PathBuf,
    skse_log_dir: Option<PathBuf>,
}

fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let want = name.to_lowercase();
    fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        if e.file_name().to_string_lossy().to_lowercase() == want {
            Some(e.path())
        } else {
            None
        }
    })
}

fn find_path_ci(base: &Path, rel: &[&str]) -> Option<PathBuf> {
    let mut cur = base.to_path_buf();
    for part in rel {
        cur = find_ci(&cur, part)?;
    }
    Some(cur)
}

/// Derives `.../steamuser/Documents/My Games/Skyrim Special Edition/SKSE` from the Proton
/// `Plugins.txt` path (`.../steamuser/AppData/Local/Skyrim Special Edition/Plugins.txt`).
fn skse_log_dir_from_plugins_txt(plugins_txt: &Path) -> Option<PathBuf> {
    let mut cur = plugins_txt.parent();
    while let Some(p) = cur {
        if p.file_name().map(|n| n == "steamuser").unwrap_or(false) {
            for variant in ["Skyrim Special Edition", "Skyrim.INI"] {
                let cand = p.join("Documents/My Games").join(variant).join("SKSE");
                if cand.exists() {
                    return Some(cand);
                }
            }
            return None;
        }
        cur = p.parent();
    }
    None
}

/// `01070680` -> `1.7.104.0` (SKSE packs `major<<24 | minor<<16 | build<<4 | sub`).
pub fn decode_packed_version(packed: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        packed >> 24,
        (packed >> 16) & 0xFF,
        (packed >> 4) & 0xFFF,
        packed & 0xF
    )
}

fn parse_runtime_from_skse_log(log: &str) -> (Option<String>, Option<String>) {
    // "SKSE64 runtime: initialize (version = 2.3.1 01070680 01DD6DDAB98143BA, os = ...)"
    for line in log.lines() {
        if let Some(idx) = line.find("version = ") {
            let rest = &line[idx + "version = ".len()..];
            let toks: Vec<&str> = rest.split_whitespace().collect();
            if toks.len() >= 2 {
                let skse = toks[0].to_string();
                let packed = u32::from_str_radix(toks[1].trim_end_matches(','), 16).ok();
                return (packed.map(decode_packed_version), Some(skse));
            }
        }
    }
    (None, None)
}

#[derive(Debug, PartialEq, Eq)]
pub enum DllKind {
    /// Exports `SKSEPlugin_Version` -> declares its own compatibility (modern, Address-Library based).
    Modern,
    /// Only exports `SKSEPlugin_Query` -> built against one exact game version (old 1.5.97 style).
    LegacyOnly,
    Unknown,
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || hay.len() < needle.len() {
        return false;
    }
    let first = needle[0];
    let mut i = 0;
    let end = hay.len() - needle.len();
    while i <= end {
        match hay[i..=end].iter().position(|&b| b == first) {
            None => return false,
            Some(p) => {
                i += p;
                if &hay[i..i + needle.len()] == needle {
                    return true;
                }
                i += 1;
            }
        }
    }
    false
}

pub fn check_pe64_validity(path: &Path) -> Result<(), &'static str> {
    use std::io::Read;
    let mut f = fs::File::open(path).map_err(|_| "cannot open DLL file")?;
    let mut buf = [0u8; 4096];
    let n = f.read(&mut buf).map_err(|_| "cannot read DLL file")?;
    let hdr = &buf[..n];
    if hdr.len() < 64 || &hdr[0..2] != b"MZ" {
        return Err("not a valid Windows DLL (missing MZ header — often a corrupt download or HTML error page)");
    }
    let pe_off = u32::from_le_bytes([hdr[60], hdr[61], hdr[62], hdr[63]]) as usize;
    if pe_off + 6 > hdr.len() || &hdr[pe_off..pe_off + 4] != b"PE\0\0" {
        return Err("damaged or truncated PE header");
    }
    let machine = u16::from_le_bytes([hdr[pe_off + 4], hdr[pe_off + 5]]);
    if machine == 0x014c {
        return Err("32-bit (Oldrim/LE) DLL — Skyrim Special Edition requires 64-bit x86_64 DLLs");
    }
    if machine != 0x8664 {
        return Err("unsupported CPU architecture (expected 64-bit x86_64)");
    }
    Ok(())
}

fn detect_runtime_from_skse_dll(root: &Path) -> Option<String> {
    let rd = fs::read_dir(root).ok()?;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if let Some(rest) = n.strip_prefix("skse64_").and_then(|s| s.strip_suffix(".dll")) {
            let parts: Vec<&str> = rest.split('_').collect();
            if parts.len() == 3 && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
                return Some(format!("{}.{}.{}.0", parts[0], parts[1], parts[2]));
            }
        }
    }
    None
}

pub fn classify_skse_dll(path: &Path) -> DllKind {
    let Ok(bytes) = fs::read(path) else {
        return DllKind::Unknown;
    };
    if bytes.len() < 2 || &bytes[0..2] != b"MZ" {
        return DllKind::Unknown;
    }
    let has_version = contains(&bytes, b"SKSEPlugin_Version");
    let has_query = contains(&bytes, b"SKSEPlugin_Query");
    match (has_version, has_query) {
        (true, _) => DllKind::Modern,
        (false, true) => DllKind::LegacyOnly,
        _ => DllKind::Unknown,
    }
}

fn runtime_to_skse_dll(rt: &str) -> String {
    let p: Vec<&str> = rt.split('.').collect();
    format!("skse64_{}_{}_{}.dll", p[0], p[1], p[2])
}

fn address_library_names(rt: &str) -> Vec<String> {
    let p: Vec<&str> = rt.split('.').collect();
    let (maj, min, build, sub) = (p[0], p[1], p[2], p.get(3).copied().unwrap_or("0"));
    // Pre-1.6 (SE): version-1-5-97-0.bin ; 1.6+ (AE): versionlib-1-6-1170-0.bin
    let is_ae = min.parse::<u32>().unwrap_or(0) >= 6;
    let prefix = if is_ae { "versionlib" } else { "version" };
    vec![format!("{}-{}-{}-{}-{}.bin", prefix, maj, min, build, sub)]
}

fn plugin_dir(ctx: &Ctx) -> Option<PathBuf> {
    find_path_ci(&ctx.data, &["SKSE", "Plugins"])
}

fn list_dlls(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("dll"))
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn fname(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().to_string()
}

// ---------------------------------------------------------------------------------------
// Plugin file helpers
// ---------------------------------------------------------------------------------------

pub(crate) struct PluginInfo {
    pub(crate) masters: Vec<String>,
    pub(crate) is_esl: bool,
    pub(crate) is_esm: bool,
}

pub(crate) fn read_plugin_header(path: &Path) -> Option<PluginInfo> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).ok()?;
    let mut hdr = [0u8; 24];
    f.read_exact(&mut hdr).ok()?;
    if &hdr[0..4] == b"TES3" {
        let size = u32::from_le_bytes(hdr[4..8].try_into().ok()?) as usize;
        f.seek(SeekFrom::Start(16)).ok()?;
        let mut data = vec![0u8; size.min(4 * 1024 * 1024)];
        let n = f.read(&mut data).ok()?;
        data.truncate(n);
        let mut masters = Vec::new();
        let mut i = 0;
        while i + 8 <= data.len() {
            let sig = &data[i..i + 4];
            let sz = u32::from_le_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]]) as usize;
            i += 8;
            if i + sz > data.len() {
                break;
            }
            if sig == b"MAST" {
                let s = &data[i..i + sz];
                let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                masters.push(String::from_utf8_lossy(&s[..end]).to_string());
            }
            i += sz;
        }
        let is_esm = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("esm"))
            .unwrap_or(false);
        return Some(PluginInfo {
            masters,
            is_esm,
            is_esl: false,
        });
    }
    if &hdr[0..4] != b"TES4" {
        return None;
    }
    let size = u32::from_le_bytes(hdr[4..8].try_into().ok()?) as usize;
    let flags = u32::from_le_bytes(hdr[8..12].try_into().ok()?);
    // Oblivion uses a 20-byte record header, so bytes 20..24 are the start of the "HEDR" subrecord.
    let is_oblivion = &hdr[20..24] == b"HEDR";
    if is_oblivion {
        f.seek(SeekFrom::Start(20)).ok()?;
    }
    let mut data = vec![0u8; size.min(4 * 1024 * 1024)];
    f.read_exact(&mut data).ok()?;
    let mut masters = Vec::new();
    let mut i = 0;
    while i + 6 <= data.len() {
        let sig = &data[i..i + 4];
        let sz = u16::from_le_bytes([data[i + 4], data[i + 5]]) as usize;
        i += 6;
        if i + sz > data.len() {
            break;
        }
        if sig == b"MAST" {
            let s = &data[i..i + sz];
            let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
            masters.push(String::from_utf8_lossy(&s[..end]).to_string());
        }
        i += sz;
    }
    Some(PluginInfo {
        masters,
        is_esm: flags & 0x1 != 0,
        is_esl: if is_oblivion { false } else { flags & 0x200 != 0 },
    })
}

fn parse_plugins_txt(path: &Path, uses_asterisks: bool) -> Vec<(String, bool)> {
    let Ok(raw) = fs::read_to_string(path) else {
        return vec![];
    };
    raw.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            if uses_asterisks {
                match l.strip_prefix('*') {
                    Some(n) => Some((n.to_string(), true)),
                    None => Some((l.to_string(), false)),
                }
            } else {
                // Oblivion lists active plugins without a leading '*'.
                Some((l.trim_start_matches('*').to_string(), true))
            }
        })
        .collect()
}

const OFFICIAL: &[&str] = &[
    "skyrim.esm",
    "update.esm",
    "dawnguard.esm",
    "hearthfires.esm",
    "dragonborn.esm",
];

// ---------------------------------------------------------------------------------------
// Checks
// ---------------------------------------------------------------------------------------

fn check_skse_install(ctx: &Ctx, rt: Option<&str>, out: &mut Vec<Finding>) {
    let loader = ctx.root.join("skse64_loader.exe");
    if !loader.exists() {
        out.push(Finding {
            id: "skse-missing".into(),
            severity: Severity::Critical,
            title: "Script Extender (SKSE64) is not installed".into(),
            explanation: "Most mods need a helper program called SKSE to work. Its launcher \
                (skse64_loader.exe) is not next to SkyrimSE.exe, so those mods will silently do nothing."
                .into(),
            evidence: vec![format!("missing: {}", loader.display())],
            how_to_fix: "Install SKSE64 so skse64_loader.exe and the matching skse64_*.dll sit in the \
                game folder (next to SkyrimSE.exe), not inside Data/."
                .into(),
            auto_fix: Some(FixAction::InstallSkse),
        });
        return;
    }
    if let Some(rt) = rt {
        let want = runtime_to_skse_dll(rt);
        if find_ci(&ctx.root, &want).is_none() {
            out.push(Finding {
                id: "skse-dll-mismatch".into(),
                severity: Severity::Critical,
                title: "SKSE doesn't match your game version".into(),
                explanation: format!(
                    "Your Skyrim is version {rt}, but the SKSE file for that version ({want}) is missing. \
                     The game will show 'SKSE version mismatch' or start without mods."
                ),
                evidence: vec![format!("expected {} in {}", want, ctx.root.display())],
                how_to_fix: "Download the SKSE64 build that matches your game version and put its \
                    .dll in the game folder."
                    .into(),
                auto_fix: Some(FixAction::InstallSkse),
            });
            return;
        }
    }
    out.push(ok("skse-ok", "SKSE is installed in the right place"));
}

fn ok(id: &str, title: &str) -> Finding {
    Finding {
        id: id.into(),
        severity: Severity::Ok,
        title: title.into(),
        explanation: String::new(),
        evidence: vec![],
        how_to_fix: String::new(),
        auto_fix: None,
    }
}

/// Interprets lines such as
/// `plugin CrashLogger.dll (00000001 CrashLogger 011B0000) disabled, fatal error occurred while loading plugin 0 (handle 1)`
fn check_skse_log(ctx: &Ctx, log: Option<&str>, out: &mut Vec<Finding>) {
    let Some(log) = log else {
        out.push(Finding {
            id: "skse-log-missing".into(),
            severity: Severity::Info,
            title: "No SKSE log found yet".into(),
            explanation: "Lodestone can diagnose far more once SKSE has run at least once, because SKSE \
                writes a log saying which mods loaded and which were rejected."
                .into(),
            evidence: vec![],
            how_to_fix: "Start the game once using skse64_loader.exe (not the normal Play button), \
                quit, then run the Crash Doctor again."
                .into(),
            auto_fix: None,
        });
        return;
    };
    let _ = ctx;
    let mut bad: Vec<(String, String)> = Vec::new();
    let mut good = 0;
    for line in log.lines() {
        let l = line.trim();
        if !l.starts_with("plugin ") {
            continue;
        }
        let name = l
            .trim_start_matches("plugin ")
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string();
        if l.contains("loaded correctly") {
            good += 1;
        } else if l.contains("disabled")
            || l.contains("incompatible")
            || l.contains("couldn't load")
            || l.contains("bad version")
            || l.contains("no version")
            || l.contains("must be recompiled")
            || l.contains("address library")
        {
            bad.push((name, l.to_string()));
        }
    }
    // Also: "couldn't load plugin" style lines that don't start with "plugin "
    for line in log.lines() {
        let l = line.trim();
        if l.starts_with("couldn't load plugin") || l.contains("LoadLibrary failed") {
            bad.push(("(unknown)".into(), l.to_string()));
        }
    }
    let mut active_bad = Vec::new();
    for (name, line) in bad {
        let name_clean = name.trim().to_lowercase();
        if name_clean == "msdia140.dll" {
            // Helper debugging library, not an SKSE plugin.
            continue;
        }
        if let Some(path) = plugin_dir(ctx).map(|d| d.join(&name)).filter(|p| p.exists()) {
            active_bad.push((name, line, path));
        }
    }

    if active_bad.is_empty() {
        // Check if SKSE crashed mid-startup before finishing initialization.
        let has_init_complete = log.lines().any(|l| {
            let low = l.to_lowercase();
            low.contains("init complete") || low.contains("dispatchmessage")
        });
        let last_plugin_line = log
            .lines()
            .rev()
            .map(|l| l.trim())
            .find(|l| l.starts_with("plugin ") || l.starts_with("checking plugin "));
        if !has_init_complete && (good > 0 || last_plugin_line.is_some()) {
            let suspect = last_plugin_line.unwrap_or("SKSE plugin initialization");
            out.push(Finding {
                id: "skse-startup-crash".into(),
                severity: Severity::Critical,
                title: "SKSE appears to have crashed during game startup".into(),
                explanation: format!(
                    "Your skse64.log stopped before Skyrim finished initializing. The last SKSE activity recorded was: {suspect}"
                ),
                evidence: log
                    .lines()
                    .rev()
                    .take(6)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|s| s.to_string())
                    .collect(),
                how_to_fix: "Check the last plugin listed in skse64.log (it may be incompatible or missing a dependency), or enable/check the Proton crash log for the exact fault.".into(),
                auto_fix: None,
            });
            return;
        }
        if good > 0 {
            out.push(ok(
                "skse-log-ok",
                &format!("SKSE loaded all {good} plugin(s) without errors"),
            ));
        }
        return;
    }
    for (name, line, path) in active_bad {
        let reason = if line.contains("fatal error") {
            "its built-in version check failed (it was almost certainly made for a different game version)"
        } else if line.contains("incompatible") || line.contains("bad version") {
            "it says it is not compatible with your game version"
        } else if line.contains("no version") {
            "it is an old-style plugin with no version information"
        } else {
            "SKSE refused to start it"
        };
        out.push(Finding {
            id: format!("skse-plugin-rejected:{name}"),
            severity: Severity::Critical,
            title: format!("SKSE rejected the mod file '{name}'"),
            explanation: format!(
                "SKSE tried to start '{name}' but {reason}. Everything that depends on it will be \
                 broken (missing menus, errors about 'version mismatch', etc.)."
            ),
            evidence: vec![line],
            how_to_fix: format!(
                "Install the version of that mod made for your game version, or remove '{name}'. \
                 Lodestone can move it aside for you (it is not deleted)."
            ),
            auto_fix: Some(FixAction::QuarantineDll {
                path: path.to_string_lossy().to_string(),
            }),
        });
    }
}

fn check_dlls_and_address_library(
    ctx: &Ctx,
    rt: Option<&str>,
    out: &mut Vec<Finding>,
) {
    let Some(pd) = plugin_dir(ctx) else {
        return;
    };
    let dlls = list_dlls(&pd);
    if dlls.is_empty() {
        return;
    }
    let is_ae_runtime = rt
        .and_then(|r| r.split('.').nth(1).and_then(|m| m.parse::<u32>().ok()))
        .map(|m| m >= 6)
        .unwrap_or(false);

    let helper_dlls = [
        "msdia140.dll",
        "tbb.dll",
        "tbbmalloc.dll",
        "d3dcompiler_47.dll",
        "amd_ags_x64.dll",
    ];
    let mut modern = 0;
    for d in &dlls {
        let name_lc = fname(d).to_lowercase();
        if let Err(reason) = check_pe64_validity(d) {
            out.push(Finding {
                id: format!("dll-invalid-pe:{}", fname(d)),
                severity: Severity::Critical,
                title: format!("'{}' is not a valid 64-bit Skyrim SE DLL", fname(d)),
                explanation: format!(
                    "Pre-flight check found that '{}' cannot be loaded by Skyrim SE: {reason}.",
                    fname(d)
                ),
                evidence: vec![format!("{} ({reason})", d.display())],
                how_to_fix: "Remove or replace this DLL with a valid 64-bit Skyrim SE build.".into(),
                auto_fix: Some(FixAction::QuarantineDll {
                    path: d.to_string_lossy().to_string(),
                }),
            });
            continue;
        }
        match classify_skse_dll(d) {
            DllKind::LegacyOnly if is_ae_runtime => {
                out.push(Finding {
                    id: format!("dll-legacy:{}", fname(d)),
                    severity: Severity::Critical,
                    title: format!("'{}' is an old mod file that cannot work on your game version", fname(d)),
                    explanation: format!(
                        "'{}' was built only for the original Skyrim SE (1.5.97). Your game is {}, so it \
                         will fail to load or cause crashes. Look for an updated version or a modern \
                         replacement (for example 'The New Gentleman' replaces Schlongs of Skyrim).",
                        fname(d),
                        rt.unwrap_or("newer")
                    ),
                    evidence: vec![format!(
                        "{} exports SKSEPlugin_Query but not SKSEPlugin_Version",
                        d.display()
                    )],
                    how_to_fix: "Replace it with a build for your game version, or move it aside.".into(),
                    auto_fix: Some(FixAction::QuarantineDll {
                        path: d.to_string_lossy().to_string(),
                    }),
                });
            }
            DllKind::Modern => modern += 1,
            DllKind::Unknown if !helper_dlls.contains(&name_lc.as_str()) => {
                out.push(Finding {
                    id: format!("dll-not-skse:{}", fname(d)),
                    severity: Severity::Warning,
                    title: format!("'{}' in SKSE/Plugins does not export SKSE plugin symbols", fname(d)),
                    explanation: format!(
                        "Pre-flight check did not find SKSEPlugin_Version or SKSEPlugin_Query in '{}'. It may be a misplaced helper DLL or an incompatible/corrupt plugin.",
                        fname(d)
                    ),
                    evidence: vec![format!("{}", d.display())],
                    how_to_fix: "Verify this DLL belongs in Data/SKSE/Plugins/, or move it aside.".into(),
                    auto_fix: Some(FixAction::QuarantineDll {
                        path: d.to_string_lossy().to_string(),
                    }),
                });
            }
            _ => {}
        }
    }

    // Address Library is required by most modern plugins.
    if modern > 0 {
        match rt {
            Some(rt) => {
                let names = address_library_names(rt);
                let present = names.iter().any(|n| find_ci(&pd, n).is_some());
                if !present {
                    out.push(Finding {
                        id: "address-library-missing".into(),
                        severity: Severity::Critical,
                        title: "Address Library is missing for your game version".into(),
                        explanation: format!(
                            "Almost every modern SKSE mod needs a small data file called Address Library \
                             that matches your exact game version ({rt}). Without it those mods all fail \
                             to load."
                        ),
                        evidence: vec![format!("expected Data/SKSE/Plugins/{}", names[0])],
                        how_to_fix: format!(
                            "Install 'Address Library for SKSE Plugins' (the build for game version {rt}) \
                             from Nexus Mods."
                        ),
                        auto_fix: Some(FixAction::InstallAddressLibrary),
                    });
                } else {
                    out.push(ok(
                        "address-library-ok",
                        &format!("Address Library for {rt} is installed"),
                    ));
                }
            }
            None => out.push(Finding {
                id: "runtime-unknown".into(),
                severity: Severity::Info,
                title: "Couldn't detect your game version".into(),
                explanation: "Lodestone reads your game version from the SKSE log. Run the game once \
                    through skse64_loader.exe so it can check Address Library and plugin versions."
                    .into(),
                evidence: vec![],
                how_to_fix: "Launch via skse64_loader.exe once, then re-run the doctor.".into(),
                auto_fix: None,
            }),
        }
    }
}

fn check_plugins_txt(ctx: &Ctx, game: crate::real_skyrim::GameKind, out: &mut Vec<Finding>) {
    let entries = if game == crate::real_skyrim::GameKind::Morrowind {
        let raw = fs::read_to_string(&ctx.plugins_txt).unwrap_or_default();
        let mut list = Vec::new();
        let mut in_gf = false;
        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                in_gf = t.eq_ignore_ascii_case("[Game Files]");
                continue;
            }
            if in_gf {
                if let Some((k, v)) = t.split_once('=') {
                    if k.trim().to_lowercase().starts_with("gamefile") && !v.trim().is_empty() {
                        list.push((v.trim().to_string(), true));
                    }
                }
            }
        }
        list
    } else {
        parse_plugins_txt(&ctx.plugins_txt, game.uses_asterisks_in_plugins_txt())
    };
    if entries.is_empty() {
        out.push(Finding {
            id: "plugins-txt-empty".into(),
            severity: Severity::Warning,
            title: "No Plugins.txt found (or it's empty)".into(),
            explanation: format!(
                "{} reads Plugins.txt to know which mods to turn on. Without it, \
                .esp/.esm mods may not be enabled.",
                game.display_name()
            ),
            evidence: vec![format!("{}", ctx.plugins_txt.display())],
            how_to_fix: "Run the game once, or let Lodestone rebuild the load order.".into(),
            auto_fix: Some(FixAction::RebuildPluginsTxt),
        });
        return;
    }

    // Index Data/ plugin files case-insensitively.
    let mut on_disk: BTreeMap<String, PathBuf> = BTreeMap::new();
    if let Ok(rd) = fs::read_dir(&ctx.data) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.ends_with(".esp") || n.ends_with(".esm") || n.ends_with(".esl") {
                on_disk.insert(n, e.path());
            }
        }
    }

    let is_skyrim = game == crate::real_skyrim::GameKind::SkyrimSe;
    let is_20byte = game.uses_20byte_tes4_header();
    let official_list: &[&str] = match game {
        crate::real_skyrim::GameKind::Oblivion => &["oblivion.esm"],
        crate::real_skyrim::GameKind::Morrowind => &["morrowind.esm"],
        crate::real_skyrim::GameKind::Fallout3 => &[
            "fallout3.esm", "anchorage.esm", "thepitt.esm", "brokensteel.esm", "pointlookout.esm", "zeta.esm",
        ],
        crate::real_skyrim::GameKind::FalloutNv => &[
            "falloutnv.esm", "deadmoney.esm", "honesthearts.esm", "oldworldblues.esm", "lonesomeroad.esm",
            "gunrunnersarsenal.esm", "caravanpack.esm", "classicpack.esm", "mercenarypack.esm", "tribalpack.esm",
        ],
        crate::real_skyrim::GameKind::Fallout4 => &[
            "fallout4.esm", "dlcrobot.esm", "dlcworkshop01.esm", "dlccoast.esm",
            "dlcworkshop02.esm", "dlcworkshop03.esm", "dlcnukaworld.esm",
        ],
        crate::real_skyrim::GameKind::Starfield => &[
            "starfield.esm", "shatteredspace.esm", "constellation.esm", "oldmars.esm", "blueprintships-starfield.esm",
        ],
        crate::real_skyrim::GameKind::SkyrimSe => OFFICIAL,
    };

    let enabled: Vec<&String> = entries.iter().filter(|e| e.1).map(|e| &e.0).collect();
    // Creation Club / official extras listed in Skyrim.ccc are force-loaded by Skyrim SE itself,
    // even though they never appear in Plugins.txt.
    let ccc: BTreeSet<String> = if !is_skyrim {
        BTreeSet::new()
    } else {
        find_ci(&ctx.root, "Skyrim.ccc")
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|t| {
                t.lines()
                    .map(|l| l.trim().to_lowercase())
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut enabled_lc: BTreeSet<String> = enabled.iter().map(|n| n.to_lowercase()).collect();
    enabled_lc.extend(ccc.iter().cloned());
    let primary_lc = game.primary_esm_name().to_lowercase();
    if !is_skyrim && on_disk.contains_key(&primary_lc) {
        // Primary base ESM is implicitly loaded even when omitted from Plugins.txt.
        enabled_lc.insert(primary_lc);
    }
    let _ = is_20byte;

    // 1. Listed + enabled but file missing
    let missing_files: Vec<String> = enabled
        .iter()
        .filter(|n| {
            let l = n.to_lowercase();
            !official_list.contains(&l.as_str()) && !on_disk.contains_key(&l)
        })
        .map(|n| n.to_string())
        .collect();
    if !missing_files.is_empty() {
        out.push(Finding {
            id: "plugins-missing-files".into(),
            severity: Severity::Warning,
            title: format!("{} mod(s) are turned on but their files are gone", missing_files.len()),
            explanation: "Your load order lists mods that are no longer in the Data folder. Usually \
                harmless, but it can cause 'missing master' warnings and confuses tools."
                .into(),
            evidence: missing_files.clone(),
            how_to_fix: "Remove the stale entries (Lodestone can do this), or reinstall those mods.".into(),
            auto_fix: Some(FixAction::PrunePluginsTxt { entries: missing_files }),
        });
    }

    // 2. Enabled plugin whose masters are missing/disabled/loaded later — the #1 cause of CTD on load.
    let order: Vec<String> = entries.iter().filter(|e| e.1).map(|e| e.0.to_lowercase()).collect();
    let pos: BTreeMap<&str, usize> = order.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
    let mut full_count = 0usize;
    for name in &enabled {
        let l = name.to_lowercase();
        let Some(path) = on_disk.get(&l) else {
            continue;
        };
        let Some(info) = read_plugin_header(path) else {
            out.push(Finding {
                id: format!("plugin-corrupt:{name}"),
                severity: Severity::Critical,
                title: format!("'{name}' is damaged or not a real {} plugin", game.display_name()),
                explanation: format!(
                    "The file is empty or corrupted (often a failed/partial extraction). \
                    {} will crash on startup if it tries to load it.",
                    game.display_name()
                ),
                evidence: vec![format!(
                    "{} ({} bytes)",
                    path.display(),
                    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
                )],
                how_to_fix: "Re-download and reinstall the mod.".into(),
                auto_fix: None,
            });
            continue;
        };
        if !(info.is_esl) {
            full_count += 1;
        }
        let _ = info.is_esm;
        for m in &info.masters {
            let ml = m.to_lowercase();
            let official = official_list.contains(&ml.as_str()) || ccc.contains(&ml);
            let cc = is_skyrim && ml.starts_with("cc") && on_disk.contains_key(&ml);
            if official && is_skyrim {
                continue;
            }
            if official && !is_skyrim {
                // Oblivion.esm must exist in Data/ even though it may be omitted from Plugins.txt.
                if on_disk.contains_key(&ml) {
                    continue;
                }
            }
            let available = on_disk.contains_key(&ml) || cc;
            if !available {
                out.push(Finding {
                    id: format!("master-missing:{name}:{m}"),
                    severity: Severity::Critical,
                    title: format!("'{name}' needs '{m}', which isn't installed"),
                    explanation: format!(
                        "'{name}' depends on another mod ('{m}') that isn't in your game. Skyrim will \
                         refuse to start or crash when loading a save."
                    ),
                    evidence: vec![format!("{name} lists master {m}")],
                    how_to_fix: format!("Install '{m}' (Lodestone can find or download this for you), or disable/remove '{name}'."),
                    auto_fix: Some(FixAction::ResolveMissingMaster { master_filename: m.to_string() }),
                });
            } else if !enabled_lc.contains(&ml) && on_disk.contains_key(&ml) {
                out.push(Finding {
                    id: format!("master-disabled:{name}:{m}"),
                    severity: Severity::Critical,
                    title: format!("'{name}' needs '{m}', but it's turned off"),
                    explanation: "A mod requires another mod that is installed but disabled. This \
                        crashes the game at startup."
                        .into(),
                    evidence: vec![format!("{name} lists master {m}; {m} is not enabled in Plugins.txt")],
                    how_to_fix: format!("Enable '{m}' (or disable '{name}')."),
                    auto_fix: Some(FixAction::EnablePlugin { plugin_name: m.to_string() }),
                });
            } else if let (Some(&pm), Some(&pn)) = (pos.get(ml.as_str()), pos.get(l.as_str())) {
                if pm > pn {
                    out.push(Finding {
                        id: format!("master-order:{name}:{m}"),
                        severity: Severity::Critical,
                        title: format!("'{name}' loads before its required mod '{m}'"),
                        explanation: "A mod must load AFTER the mods it depends on. Wrong order is a \
                            classic cause of crashes on load."
                            .into(),
                        evidence: vec![format!("{name} at #{pn}, master {m} at #{pm}")],
                        how_to_fix: "Let Lodestone re-sort the load order.".into(),
                        auto_fix: Some(FixAction::ReorderPlugins),
                    });
                }
            }
        }
    }
    if full_count > 254 {
        out.push(Finding {
            id: "plugin-limit".into(),
            severity: Severity::Critical,
            title: format!("Too many mods ({full_count} full plugins; the game's limit is 254)"),
            explanation: "Skyrim can only load 254 regular plugins (light ESL plugins don't count).".into(),
            evidence: vec![format!("{full_count} non-ESL plugins enabled")],
            how_to_fix: "Disable some mods or convert small plugins to light (ESL) format.".into(),
            auto_fix: None,
        });
    }
}

fn check_case_duplicates(ctx: &Ctx, out: &mut Vec<Finding>) {
    let dups = crate::doctor_scripts::find_case_duplicates_recursive(&ctx.data);
    if dups.is_empty() {
        return;
    }
    let mut evidence = Vec::new();
    for (parent, names) in dups.iter().take(12) {
        let rel = parent.strip_prefix(&ctx.data).unwrap_or(parent).to_string_lossy();
        let prefix = if rel.is_empty() { "Data".to_string() } else { format!("Data/{rel}") };
        evidence.push(format!("{prefix}: {}", names.join("  vs  ")));
    }
    out.push(Finding {
        id: "case-dup:recursive".into(),
        severity: Severity::Warning,
        title: format!("{} folder(s) under Data/ exist in conflicting spellings", dups.len()),
        explanation: "Linux treats 'Voice' and 'voice' (or 'Plugins' and 'plugins') as completely \
            separate folders, so Skyrim under Proton can miss half a mod's dialogue, SKSE plugins, \
            or textures."
            .into(),
        evidence,
        how_to_fix: "Let Lodestone merge all conflicting folders into one unified lowercase path.".into(),
        auto_fix: Some(FixAction::MergeCaseDuplicates),
    });
}

fn check_corrupt_assets(ctx: &Ctx, out: &mut Vec<Finding>) {
    let corrupt = crate::doctor_scripts::scan_corrupt_assets(&ctx.data);
    if corrupt.is_empty() {
        return;
    }
    let evidence: Vec<String> = corrupt
        .iter()
        .take(20)
        .map(|c| format!("{}  —  {}", c.rel_path, c.reason))
        .collect();
    out.push(Finding {
        id: "corrupt-empty-assets".into(),
        severity: Severity::Critical,
        title: format!("{} mod script/texture/mesh file(s) are 0-byte or truncated", corrupt.len()),
        explanation: "Failed archive extractions left empty (0-byte) scripts or truncated .dds textures \
            in Data/. Empty dialogue scripts prevent quests from advancing (like Neldam's Honeystrand \
            ownership dialogue), and empty/truncated textures turn in-game objects into black blotches."
            .into(),
        evidence,
        how_to_fix: "Let Lodestone re-extract clean replacements using official unrar/7z and quarantine any unrecoverable leftovers.".into(),
        auto_fix: Some(FixAction::RepairCorruptAssets),
    });
}

fn check_missing_seq_files(ctx: &Ctx, out: &mut Vec<Finding>) {
    let missing = crate::doctor_scripts::find_plugins_missing_seq(&ctx.data);
    if missing.is_empty() {
        return;
    }
    let evidence: Vec<String> = missing
        .iter()
        .take(15)
        .map(|(p, qids)| format!("{} ({} Start-Game-Enabled quest(s))", p, qids.len()))
        .collect();
    out.push(Finding {
        id: "missing-seq-files".into(),
        severity: Severity::Warning,
        title: format!("{} mod plugin(s) with Start-Game-Enabled quests are missing a .seq file", missing.len()),
        explanation: "Mods with Start-Game-Enabled quests (such as Honeystrand Meadery's startup quest) \
            need a Data/seq/<Plugin>.seq file so Skyrim initializes their quest dialogue on existing saves."
            .into(),
        evidence,
        how_to_fix: "Let Lodestone generate the exact binary .seq files directly from your installed plugins.".into(),
        auto_fix: Some(FixAction::GenerateSeqFiles),
    });
}

fn check_mismatched_mod_asset_folders(ctx: &Ctx, out: &mut Vec<Finding>) {
    let issues = crate::doctor_scripts::find_mismatched_mod_issues(&ctx.data);
    if issues.folder_remaps.is_empty() && issues.oldrim_vanilla_overrides.is_empty() {
        return;
    }
    let mut evidence: Vec<String> = issues
        .folder_remaps
        .iter()
        .map(|(_, _, desc)| format!("Folder mismatch: {desc}"))
        .collect();
    for p in &issues.oldrim_vanilla_overrides {
        let rel = p.strip_prefix(&ctx.data).unwrap_or(p).to_string_lossy();
        evidence.push(format!("Oldrim vanilla override blocking SSE/USSEP BSA: Data/{rel}"));
    }
    out.push(Finding {
        id: "mismatched-mod-assets".into(),
        severity: Severity::Warning,
        title: format!(
            "{} mismatched mod voice/FaceGen folder(s) detected",
            issues.folder_remaps.len() + issues.oldrim_vanilla_overrides.len()
        ),
        explanation: "Some SSE ports (such as Honeystrand Meadery) ship voice/FaceGen folders under an old \
            plugin name ('meadery.esp' instead of 'Honeystrand Meadery.esp'), causing silent dialogue or gray-face bugs."
            .into(),
        evidence,
        how_to_fix: "Let Lodestone sync the voice/FaceGen folders to match the installed plugin names.".into(),
        auto_fix: Some(FixAction::SyncMismatchedModFolders),
    });
}

// ---------------------------------------------------------------------------------------
// Crash log analysis (real logs only)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashLogSummary {
    pub file: String,
    pub exception: Option<String>,
    pub fault_module: Option<String>,
    pub plugins_mentioned: Vec<(String, usize)>,
    pub dlls_mentioned: Vec<(String, usize)>,
    pub plain_english: String,
}

fn find_crash_logs(ctx: &Ctx) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = &ctx.skse_log_dir {
        dirs.push(d.clone());
        dirs.push(d.join("Crashlogs"));
        dirs.push(d.join("CrashLogger"));
        dirs.push(d.parent().map(|p| p.join("SKSE/Crashlogs")).unwrap_or_default());
    }
    if let Some(pd) = plugin_dir(ctx) {
        dirs.push(pd.clone());
        dirs.push(pd.join("Trainwreck"));
    }
    if let Some(n) = find_path_ci(&ctx.data, &["NetScriptFramework", "Crash"]) {
        dirs.push(n);
    }
    for d in dirs {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if (n.starts_with("crash-") || n.starts_with("crash_") || n.contains("crash"))
                    && (n.ends_with(".log") || n.ends_with(".txt"))
                {
                    v.push(e.path());
                }
            }
        }
    }
    // Host-Level Proton Crash Interceptor: check ~/steam-<appid>.log (and Flatpak Steam)
    let app_id = crate::real_skyrim::active_game().steam_app_id();
    if let Some(plog) = crate::doctor_extra::proton_log_path_for(app_id) {
        if let Ok(mut f) = fs::File::open(&plog) {
            use std::io::{Read, Seek, SeekFrom};
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            let start = len.saturating_sub(8 * 1024 * 1024);
            let mut buf = Vec::new();
            if f.seek(SeekFrom::Start(start)).is_ok() && f.read_to_end(&mut buf).is_ok() {
                let s = String::from_utf8_lossy(&buf).to_lowercase();
                if s.contains("unhandled exception")
                    || s.contains("page fault on")
                    || s.contains("err:seh")
                    || s.contains("vk_error_device_lost")
                    || s.contains("dxvkmemoryallocator: memory allocation failed")
                    || s.contains("exception_access_violation")
                    || s.contains("exception_stack_overflow")
                    || s.contains("c0000005")
                    || s.contains("c00000fd")
                    || (s.contains("err:virtual") && s.contains("out of memory"))
                    || s.contains("err:module:import_dll")
                    || s.contains("fatal error")
                    || s.contains("assertion failed")
                    || s.contains("terminate called")
                    || s.contains("sigsegv")
                    || s.contains("sigabrt")
                {
                    v.push(plog);
                }
            }
        }
    }
    v.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    v.reverse();
    v.dedup();
    v
}

pub fn summarize_crash_log(file: &str, text: &str) -> CrashLogSummary {
    let exception = text
        .lines()
        .find(|l| {
            let low = l.to_lowercase();
            low.contains("unhandled exception")
                || low.contains("exception_")
                || low.contains("page fault on")
                || low.contains("err:seh:")
                || low.contains("vk_error_device_lost")
                || low.contains("err:module:import_dll")
                || low.contains("fatal error")
                || low.contains("assertion failed")
                || low.contains("terminate called")
        })
        .map(|l| l.trim().to_string());

    let mut plugs: BTreeMap<String, usize> = BTreeMap::new();
    let mut dlls: BTreeMap<String, usize> = BTreeMap::new();
    for raw in text.split(|c: char| c.is_whitespace() || "\"'(),[]<>:;".contains(c)) {
        let t = raw.trim_matches(|c: char| c == '.' || c == '+');
        let tl = t.to_lowercase();
        if tl.len() > 4 && (tl.ends_with(".esp") || tl.ends_with(".esm") || tl.ends_with(".esl")) {
            if !OFFICIAL.contains(&tl.as_str()) && !tl.starts_with("cc") {
                *plugs.entry(t.to_string()).or_default() += 1;
            }
        }
        if let Some(stem) = tl.split('+').next() {
            if stem.ends_with(".dll") {
                let orig = t.split('+').next().unwrap_or(t).to_string();
                *dlls.entry(orig).or_default() += 1;
            }
        } else if tl.ends_with(".dll") {
            *dlls.entry(t.to_string()).or_default() += 1;
        }
    }
    // Windows/system DLLs aren't suspects.
    let system = [
        "kernel32.dll", "ntdll.dll", "kernelbase.dll", "user32.dll", "gdi32.dll", "d3d11.dll",
        "dxgi.dll", "ucrtbase.dll", "msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll",
        "vcruntime140_1.dll", "concrt140.dll", "winmm.dll", "ole32.dll", "msvcrt.dll",
        "ws2_32.dll", "advapi32.dll", "shell32.dll", "version.dll", "dbghelp.dll",
        "lodestonecrashlogger.dll",
    ];
    dlls.retain(|k, _| !system.contains(&k.to_lowercase().as_str()));

    // Fault module: first call-stack frame whose module isn't SkyrimSE.exe, else SkyrimSE.exe.
    let mut fault_module = None;
    for l in text.lines() {
        let lt = l.trim_start();
        if lt.starts_with("[0]") || lt.starts_with("[ 0]") || lt.starts_with("0 ") || lt.starts_with("#0") {
            for tok in lt.split_whitespace() {
                let low = tok.to_lowercase();
                if low.contains(".dll+") || low.contains(".exe+") {
                    fault_module = Some(tok.split('+').next().unwrap_or(tok).to_string());
                    break;
                }
            }
            break;
        } else if lt.contains("virtual_unwind backtrace:") {
            // Proton / Wine SEH unwind: ...: L"TheNewGentleman.dll" + 00000000000691BC.
            if let Some(start) = lt.find("l\"").or_else(|| lt.find("L\"")) {
                let after = &lt[start + 2..];
                if let Some(end) = after.find('"') {
                    let mod_name = &after[..end];
                    let low = mod_name.to_lowercase();
                    if !low.is_empty() && !system.contains(&low.as_str()) {
                        fault_module = Some(mod_name.to_string());
                        break;
                    }
                }
            }
        } else if lt.starts_with("=>0") || lt.starts_with("=> 0") {
            // Wine / Proton backtrace: =>0 0x0000000140xxxxxx in skyrimse (+0x...)
            if let Some(pos) = lt.find(" in ") {
                let after = &lt[pos + 4..];
                let mod_name = after.split_whitespace().next().unwrap_or("").trim_matches(':');
                if !mod_name.is_empty() {
                    let mut s = mod_name.to_string();
                    if !s.ends_with(".exe") && !s.ends_with(".dll") {
                        if s.to_lowercase() == "skyrimse" {
                            s.push_str(".exe");
                        } else {
                            s.push_str(".dll");
                        }
                    }
                    fault_module = Some(s);
                    break;
                }
            }
        }
    }
    if fault_module.is_none() {
        if let Some(ex) = &exception {
            if let Some(tok) = ex.split_whitespace().find(|t| t.to_lowercase().contains(".dll+") || t.to_lowercase().contains(".exe+")) {
                fault_module = Some(tok.split('+').next().unwrap_or(tok).to_string());
            }
        }
    }

    let lower = text.to_lowercase();
    let mut hints: Vec<String> = Vec::new();
    if let Some(m) = &fault_module {
        if !m.to_lowercase().starts_with("skyrimse") {
            hints.push(format!(
                "The crash happened inside '{m}' (a mod's own code, not the base game), so '{m}' is the \
                 prime suspect — update or remove it."
            ));
        }
    }
    if lower.contains("exception_stack_overflow") || lower.contains("c00000fd") {
        hints.push("A script or mod looped endlessly (stack overflow). Often a script-heavy mod conflicting with another.".into());
    }
    if lower.contains("err:module:import_dll") {
        hints.push("A required Windows/VC++ or mod DLL could not be loaded (import_dll failure). Check that Visual C++ Redistributables and SKSE/Address Library dependencies are installed.".into());
    }
    if lower.contains("page fault on") || lower.contains("c0000005") {
        hints.push("The game hit a memory access violation / page fault (null/invalid pointer). In modded Skyrim/Oblivion this is most commonly caused by a corrupt mesh (.nif), an incompatible SKSE/OBSE DLL, or a missing asset/master.".into());
    }
    if lower.contains("bsscript") || lower.contains("papyrus") {
        hints.push("Papyrus (the scripting engine) was involved — usually a mod script that doesn't match its plugin.".into());
    }
    if lower.contains("vk_error_device_lost") || lower.contains("d3d11") || lower.contains("dxvk") || lower.contains("vkd3d") || lower.contains("amdgpu") || lower.contains("err:vulkan") {
        hints.push("The graphics layer (DXVK/Vulkan/GPU driver) reported a device loss or error — lower shadow/LOD/texture settings, enable Borderless Window + DXVK VRAM guard, or check GPU memory.".into());
    }
    if lower.contains("navmesh") || lower.contains("pathing") {
        hints.push("NPC pathfinding/navmesh data was involved — often two mods editing the same area.".into());
    }
    if lower.contains("out of memory") || lower.contains("bad_alloc") || (lower.contains("err:virtual") && lower.contains("memory")) {
        hints.push("The game ran out of memory — remove heavy texture/LOD mods or close other programs.".into());
    }
    if lower.contains("assertion failed") || lower.contains("terminate called") || lower.contains("fatal error") {
        hints.push("A C++ runtime assertion or fatal error aborted the process — check the exception line and any DLLs listed in the trace.".into());
    }
    let mut top_plugins: Vec<(String, usize)> = plugs.into_iter().collect();
    top_plugins.sort_by(|a, b| b.1.cmp(&a.1));
    top_plugins.truncate(8);
    let mut top_dlls: Vec<(String, usize)> = dlls.into_iter().collect();
    top_dlls.sort_by(|a, b| b.1.cmp(&a.1));
    top_dlls.truncate(8);

    if hints.is_empty() {
        hints.push(
            "This log doesn't point to one obvious cause. Check the mods listed in it first, and \
             disable the most recently added ones."
                .into(),
        );
    }
    CrashLogSummary {
        file: file.to_string(),
        exception,
        fault_module,
        plugins_mentioned: top_plugins,
        dlls_mentioned: top_dlls,
        plain_english: hints.join(" "),
    }
}

fn check_crash_logs(ctx: &Ctx, out: &mut Vec<Finding>) {
    let logs = find_crash_logs(ctx);
    let Some(latest) = logs.first() else {
        return;
    };
    let text = if let Ok(mut f) = fs::File::open(latest) {
        use std::io::{Read, Seek, SeekFrom};
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let start = len.saturating_sub(4 * 1024 * 1024);
        let mut buf = Vec::new();
        if f.seek(SeekFrom::Start(start)).is_ok() && f.read_to_end(&mut buf).is_ok() {
            String::from_utf8_lossy(&buf).to_string()
        } else {
            return;
        }
    } else {
        return;
    };
    let s = summarize_crash_log(&latest.to_string_lossy(), &text);
    let mut ev = vec![format!("log: {}", s.file)];
    if let Some(e) = &s.exception {
        ev.push(e.clone());
    }
    if let Some(m) = &s.fault_module {
        ev.push(format!("fault module: {m}"));
    }
    if !s.plugins_mentioned.is_empty() {
        ev.push(format!(
            "plugins in trace: {}",
            s.plugins_mentioned.iter().map(|(n, c)| format!("{n} x{c}")).collect::<Vec<_>>().join(", ")
        ));
    }
    if !s.dlls_mentioned.is_empty() {
        ev.push(format!(
            "SKSE/other DLLs in trace: {}",
            s.dlls_mentioned.iter().map(|(n, c)| format!("{n} x{c}")).collect::<Vec<_>>().join(", ")
        ));
    }
    out.push(Finding {
        id: "latest-crash".into(),
        severity: Severity::Warning,
        title: "Your most recent crash log was analyzed".into(),
        explanation: s.plain_english,
        evidence: ev,
        how_to_fix: "Fix any Critical items above first; they are the most common causes. If the \
            crash continues, disable the mods named in this log one at a time."
            .into(),
        auto_fix: None,
    });
}

// ---------------------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------------------

fn check_oblivion_health(ctx: &Ctx, out: &mut Vec<Finding>) {
    // 1. Check Oblivion Script Extender (OBSE) presence when OBSE DLLs exist
    let obse_dir = find_path_ci(&ctx.data, &["OBSE", "Plugins"]);
    let obse_dlls = obse_dir.as_ref().map(|d| list_dlls(d)).unwrap_or_default();
    let has_obse_loader = find_ci(&ctx.root, "obse_loader.exe").is_some()
        || find_ci(&ctx.root, "obse_1_2_416.dll").is_some();

    if !obse_dlls.is_empty() && !has_obse_loader {
        out.push(Finding {
            id: "obse-missing".into(),
            severity: Severity::Critical,
            title: "OBSE plugin DLLs installed, but OBSE (obse_1_2_416.dll / obse_loader.exe) is missing".into(),
            explanation: format!(
                "You have {} OBSE DLL plugin(s) in Data/OBSE/Plugins, which require the Oblivion Script Extender (xOBSE).",
                obse_dlls.len()
            ),
            evidence: obse_dlls.iter().map(|p| fname(p)).collect(),
            how_to_fix: "Install xOBSE into the Oblivion game folder (alongside Oblivion.exe).".into(),
            auto_fix: None,
        });
    } else if has_obse_loader {
        out.push(Finding {
            id: "obse-ok".into(),
            severity: Severity::Ok,
            title: format!("Oblivion Script Extender (OBSE) installed ({} plugin DLL(s))", obse_dlls.len()),
            explanation: "OBSE loader files are present next to Oblivion.exe.".into(),
            evidence: vec![],
            how_to_fix: "".into(),
            auto_fix: None,
        });
    }

    // 2. Check PE IMAGE_FILE_LARGE_ADDRESS_AWARE (4GB Patch) on Oblivion.exe
    if let Some(exe_path) = find_ci(&ctx.root, "Oblivion.exe") {
        if let Ok(bytes) = fs::read(&exe_path) {
            if bytes.len() > 0x40 && &bytes[0..2] == b"MZ" {
                let pe_off = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap_or([0; 4])) as usize;
                if pe_off + 24 <= bytes.len() && &bytes[pe_off..pe_off + 4] == b"PE\0\0" {
                    let characteristics = u16::from_le_bytes([bytes[pe_off + 22], bytes[pe_off + 23]]);
                    let laa = (characteristics & 0x0020) != 0;
                    if !laa {
                        out.push(Finding {
                            id: "oblivion-4gb-missing".into(),
                            severity: Severity::Info,
                            title: "Oblivion.exe is limited to 2 GB RAM (4GB LAA patch not applied)".into(),
                            explanation: "Stock 32-bit Oblivion.exe caps virtual memory at 2 GB. Vanilla runs fine, but heavy texture/overhaul mods can hit out-of-memory crashes without the 4GB patch.".into(),
                            evidence: vec![format!("COFF Characteristics: 0x{:04X} (bit 0x0020 unset)", characteristics)],
                            how_to_fix: "If you install large texture/overhaul mods, apply NTCore's 4GB Patcher to Oblivion.exe.".into(),
                            auto_fix: None,
                        });
                    }
                }
            }
        }
    }

    // 3. Check Oblivion.ini for bInvalidateOlderFiles=1 (Archive Invalidation)
    let mut doc_dir = ctx.plugins_txt.parent();
    while let Some(p) = doc_dir {
        if p.file_name().map(|n| n == "steamuser").unwrap_or(false) {
            let ini_cand = p.join("Documents/My Games/Oblivion/Oblivion.ini");
            if ini_cand.exists() {
                if let Ok(raw) = fs::read_to_string(&ini_cand) {
                    if !raw.contains("bInvalidateOlderFiles=1") {
                        out.push(Finding {
                            id: "oblivion-archive-invalidation".into(),
                            severity: Severity::Warning,
                            title: "Oblivion.ini has bInvalidateOlderFiles disabled (loose mod assets ignored)".into(),
                            explanation: "Without bInvalidateOlderFiles=1 in Oblivion.ini, loose meshes/textures from mods get overridden by vanilla BSA archives, causing missing textures or invisible meshes.".into(),
                            evidence: vec![format!("{}", ini_cand.display())],
                            how_to_fix: "Let Lodestone enable bInvalidateOlderFiles=1 and configure DXVK/windowed guard.".into(),
                            auto_fix: Some(FixAction::TuneDisplayAndVram),
                        });
                    }
                }
            }
            break;
        }
        doc_dir = p.parent();
    }
}

fn check_missing_translations(ctx: &Ctx, out: &mut Vec<Finding>) {
    const EXPECTED: &[(&str, &str)] = &[
        ("sexlab.esm", "SexLab_ENGLISH.txt"),
        ("sexlabaroused.esm", "SexLabAroused_ENGLISH.txt"),
        ("slso.esp", "SLSO_ENGLISH.txt"),
    ];

    let trans_dir = find_path_ci(&ctx.data, &["Interface", "Translations"]);
    let present: BTreeSet<String> = trans_dir
        .as_ref()
        .and_then(|d| fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .collect()
        })
        .unwrap_or_default();

    let mut missing = Vec::new();
    for (plugin, trans_file) in EXPECTED {
        if find_ci(&ctx.data, plugin).is_some() && !present.contains(&trans_file.to_lowercase()) {
            missing.push((*trans_file).to_string());
        }
    }
    if missing.is_empty() {
        return;
    }

    out.push(Finding {
        id: "missing-mcm-translations".into(),
        severity: Severity::Warning,
        title: format!(
            "{} MCM translation file(s) are missing (causes $SSL_... raw keys in menus)",
            missing.len()
        ),
        explanation: "SkyUI Mod Configuration Menus look up English labels in Data/Interface/Translations/. When those .txt files are missing, options appear as raw '$SSL_...' tokens instead of readable English.".into(),
        evidence: missing.clone(),
        how_to_fix: "Let Lodestone extract the missing translation .txt files from your local mod archives in ~/Downloads/Skyrim-Mods/.".into(),
        auto_fix: Some(FixAction::RecoverMissingTranslations { missing }),
    });
}

fn check_fnis_and_behaviors(ctx: &Ctx, out: &mut Vec<Finding>) {
    let has_sexlab = find_ci(&ctx.data, "SexLab.esm").is_some();
    let beh_dir = find_path_ci(&ctx.data, &["meshes", "actors", "character", "behaviors"]);
    let mut fnis_packs = Vec::new();
    let mut has_master_hkx = false;
    if let Some(ref d) = beh_dir {
        if let Ok(rd) = fs::read_dir(d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                let low = n.to_lowercase();
                if low == "0_master.hkx" {
                    has_master_hkx = true;
                } else if low.starts_with("fnis_") && low.ends_with("_behavior.hkx") {
                    fnis_packs.push(n);
                }
            }
        }
    }
    if !has_sexlab && fnis_packs.is_empty() {
        return;
    }

    let has_fnis_script = find_path_ci(&ctx.data, &["scripts", "FNIS.pex"]).is_some();
    let has_fnis_exe = find_path_ci(&ctx.data, &["tools", "GenerateFNIS_for_Users", "GenerateFNISforUsers.exe"]).is_some();
    let has_nemesis = find_path_ci(&ctx.data, &["Nemesis_Engine"]).is_some();
    let has_pandora = find_path_ci(&ctx.data, &["Pandora_Engine"]).is_some();

    if !has_fnis_script && !has_nemesis && !has_pandora {
        out.push(Finding {
            id: "fnis-missing".into(),
            severity: Severity::Critical,
            title: format!(
                "FNIS / Behavior Generator is not installed ({} animation pack(s) waiting)",
                fnis_packs.len()
            ),
            explanation: "SexLab and your installed animation packs (FNIS_*_Behavior.hkx) require Fores New Idles in Skyrim SE (FNIS) or Pandora Behavior Engine to generate Data/meshes/actors/character/behaviors/0_master.hkx and Data/scripts/FNIS.pex. Without it, characters freeze or animations fail to start.".into(),
            evidence: fnis_packs.into_iter().take(6).collect(),
            how_to_fix: "Download FNIS Behavior SE (Nexus #3038) or Pandora Behavior Engine Plus (Nexus #133232) into ~/Downloads/Skyrim-Mods and click Apply Fix.".into(),
            auto_fix: Some(FixAction::InstallOrRunFnis),
        });
    } else if !has_master_hkx {
        out.push(Finding {
            id: "fnis-not-run".into(),
            severity: Severity::Warning,
            title: "FNIS / Behavior Generator is installed, but behaviors haven't been generated yet".into(),
            explanation: format!(
                "Found {} FNIS behavior pack(s), but Data/meshes/actors/character/behaviors/0_master.hkx has not been generated yet.{}",
                fnis_packs.len(),
                if has_fnis_exe { " GenerateFNISforUsers.exe is present and needs to be run." } else { "" }
            ),
            evidence: fnis_packs.into_iter().take(6).collect(),
            how_to_fix: "Run GenerateFNISforUsers.exe (or Pandora) via Proton/Wine to generate 0_master.hkx.".into(),
            auto_fix: Some(FixAction::InstallOrRunFnis),
        });
    }
}

pub fn run_doctor(data_dir: &Path, plugins_txt: &Path) -> DoctorReport {
    let root = data_dir.parent().unwrap_or(data_dir).to_path_buf();
    let game = crate::real_skyrim::detect_game_kind_from_data_dir(data_dir);
    let ctx = Ctx {
        root,
        data: data_dir.to_path_buf(),
        plugins_txt: plugins_txt.to_path_buf(),
        skse_log_dir: skse_log_dir_from_plugins_txt(plugins_txt),
    };

    let mut findings = Vec::new();
    let (runtime, skse_ver) = if game != crate::real_skyrim::GameKind::SkyrimSe {
        if game == crate::real_skyrim::GameKind::Oblivion {
            check_oblivion_health(&ctx, &mut findings);
        }
        check_plugins_txt(&ctx, game, &mut findings);
        check_case_duplicates(&ctx, &mut findings);
        check_corrupt_assets(&ctx, &mut findings);
        let rt_label = match game {
            crate::real_skyrim::GameKind::Oblivion => "1.2.0416 (Oblivion GOTY)",
            crate::real_skyrim::GameKind::Morrowind => "1.6.1820 (Morrowind GOTY)",
            crate::real_skyrim::GameKind::Fallout3 => "1.7.0.3 (Fallout 3)",
            crate::real_skyrim::GameKind::FalloutNv => "1.4.0.525 (Fallout: New Vegas)",
            crate::real_skyrim::GameKind::Fallout4 => "Fallout 4",
            crate::real_skyrim::GameKind::Starfield => "Starfield",
            crate::real_skyrim::GameKind::SkyrimSe => "Skyrim SE",
        };
        (Some(rt_label.to_string()), None)
    } else {
        let log_text = ctx
            .skse_log_dir
            .as_ref()
            .and_then(|d| find_ci(d, "skse64.log"))
            .and_then(|p| fs::read(&p).ok())
            .map(|b| String::from_utf8_lossy(&b).replace('\r', ""));

        let (mut rt, sv) = log_text
            .as_deref()
            .map(parse_runtime_from_skse_log)
            .unwrap_or((None, None));
        if rt.is_none() {
            rt = detect_runtime_from_skse_dll(&ctx.root);
        }

        check_skse_install(&ctx, rt.as_deref(), &mut findings);
        check_skse_log(&ctx, log_text.as_deref(), &mut findings);
        check_dlls_and_address_library(&ctx, rt.as_deref(), &mut findings);
        check_plugins_txt(&ctx, game, &mut findings);
        check_case_duplicates(&ctx, &mut findings);
        check_corrupt_assets(&ctx, &mut findings);
        check_missing_seq_files(&ctx, &mut findings);
        check_mismatched_mod_asset_folders(&ctx, &mut findings);
        check_fnis_and_behaviors(&ctx, &mut findings);
        check_missing_translations(&ctx, &mut findings);
        check_crash_logs(&ctx, &mut findings);

        // Extra evidence that doesn't need a crash: script logs, crash-logger presence.
        if let Some(logs_dir) = ctx
            .skse_log_dir
            .as_ref()
            .and_then(|d| d.parent())
            .map(|p| p.join("Logs/Script"))
        {
            findings.extend(crate::doctor_extra::papyrus_findings(&logs_dir, &ctx.data));
        }
        findings.extend(crate::doctor_extra::crash_logger_finding(
            plugin_dir(&ctx).as_deref(),
            rt.as_deref(),
            game.steam_app_id(),
        ));
        (rt, sv)
    };
    let tuning_active = crate::doctor_scripts::is_display_tuning_applied(&ctx.root, &ctx.plugins_txt);
    let mut sys = crate::doctor_extra::system_findings_for(game);
    if tuning_active {
        for f in &mut sys {
            if f.id == "sys-gpu-hang" {
                f.severity = Severity::Ok;
                f.title = "Graphics guard active: Borderless mode & DXVK 3500MB VRAM limit installed".into();
                f.explanation = "A past GPU timeout was recorded in Linux system logs, but Lodestone has already installed the DXVK VRAM guard and configured Borderless Window mode to prevent crashes.".into();
                f.how_to_fix = "".into();
                f.auto_fix = None;
            } else if f.id == "low-ram" {
                f.severity = Severity::Ok;
                f.title = "System RAM guarded: DXVK 3500MB VRAM limit and Borderless mode active".into();
                f.explanation = "Lodestone's memory limits protect your 7.1 GB RAM system against out-of-memory lockups.".into();
                f.how_to_fix = "".into();
                f.auto_fix = None;
            }
        }
    }
    findings.extend(sys);
    // De-duplicate (the same DLL can be flagged by both the log and the PE check).
    let mut seen_dll: BTreeSet<String> = BTreeSet::new();
    findings.retain(|f| match &f.auto_fix {
        Some(FixAction::QuarantineDll { path }) => seen_dll.insert(path.clone()),
        _ => true,
    });

    findings.sort_by_key(|f| match f.severity {
        Severity::Critical => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
        Severity::Ok => 3,
    });

    DoctorReport {
        game_root: ctx.root.to_string_lossy().to_string(),
        data_dir: ctx.data.to_string_lossy().to_string(),
        runtime_version: runtime,
        skse_version: skse_ver,
        findings,
    }
}

/// Applies a single reversible fix. Returns a human-readable result.
pub fn apply_fix(data_dir: &Path, plugins_txt: &Path, fix: &FixAction) -> Result<String, String> {
    match fix {
        FixAction::QuarantineDll { path } => {
            let p = Path::new(path);
            // Safety: only operate inside Data/SKSE/Plugins.
            let pd = find_path_ci(data_dir, &["SKSE", "Plugins"]).ok_or("SKSE/Plugins not found")?;
            let canon_pd = pd.canonicalize().map_err(|e| e.to_string())?;
            let canon_p = p.canonicalize().map_err(|e| e.to_string())?;
            if !canon_p.starts_with(&canon_pd) {
                return Err("Refusing to touch a file outside Data/SKSE/Plugins".into());
            }
            let dest_dir = canon_pd.join("_lodestone_disabled");
            fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
            let dest = dest_dir.join(p.file_name().ok_or("bad path")?);
            fs::rename(&canon_p, &dest).map_err(|e| e.to_string())?;
            Ok(format!(
                "Moved {} to {} (move it back to undo).",
                fname(p),
                dest.display()
            ))
        }
        FixAction::PrunePluginsTxt { entries } => {
            let raw = fs::read_to_string(plugins_txt).map_err(|e| e.to_string())?;
            let bak = plugins_txt.with_extension("txt.lodestone.bak");
            fs::write(&bak, &raw).map_err(|e| e.to_string())?;
            let drop: BTreeSet<String> = entries.iter().map(|e| e.to_lowercase()).collect();
            let kept: Vec<&str> = raw
                .lines()
                .filter(|l| {
                    let n = l.trim().trim_start_matches('*').to_lowercase();
                    !drop.contains(&n)
                })
                .collect();
            fs::write(plugins_txt, kept.join("\r\n") + "\r\n").map_err(|e| e.to_string())?;
            Ok(format!(
                "Removed {} stale entr{} from Plugins.txt (backup: {}).",
                entries.len(),
                if entries.len() == 1 { "y" } else { "ies" },
                bak.display()
            ))
        }
        FixAction::ResolveMissingMaster { master_filename } => {
            crate::doctor_scripts::resolve_missing_master(master_filename, data_dir, plugins_txt)
        }
        FixAction::TuneDisplayAndVram => {
            let root = data_dir.parent().unwrap_or(data_dir);
            crate::doctor_scripts::tune_display_and_vram(root, plugins_txt)
        }
        FixAction::EnablePlugin { plugin_name } => {
            let uses_asterisks = crate::real_skyrim::detect_game_kind_from_data_dir(data_dir)
                .uses_asterisks_in_plugins_txt();
            crate::doctor_scripts::enable_in_plugins_txt_for(plugins_txt, plugin_name, uses_asterisks)
                .map_err(|e| format!("Failed to update Plugins.txt: {}", e))?;
            Ok(format!("Enabled '{}' in Plugins.txt.", plugin_name))
        }
        FixAction::ReorderPlugins => {
            crate::doctor_scripts::reorder_plugins(data_dir, plugins_txt)
        }
        FixAction::RebuildPluginsTxt => {
            crate::doctor_scripts::rebuild_plugins_txt(data_dir, plugins_txt)
        }
        FixAction::RecoverMissingScripts { script_names } => {
            crate::doctor_scripts::recover_missing_scripts(script_names, data_dir)
        }
        FixAction::InstallCrashLogger => {
            crate::doctor_scripts::resolve_crash_logger(data_dir)
        }
        FixAction::InstallSkse => {
            let root = data_dir.parent().unwrap_or(data_dir);
            crate::doctor_scripts::resolve_skse(root, data_dir)
        }
        FixAction::InstallAddressLibrary => {
            crate::doctor_scripts::resolve_address_library(data_dir)
        }
        FixAction::RepairCorruptAssets => {
            crate::doctor_scripts::repair_corrupt_assets(data_dir)
        }
        FixAction::MergeCaseDuplicates => {
            crate::doctor_scripts::merge_case_duplicates(data_dir)
        }
        FixAction::GenerateSeqFiles => {
            crate::doctor_scripts::generate_missing_seq_files(data_dir)
        }
        FixAction::SyncMismatchedModFolders => {
            crate::doctor_scripts::sync_mismatched_mod_folders(data_dir)
        }
        FixAction::InstallOrRunFnis => {
            crate::doctor_scripts::resolve_or_run_fnis(data_dir)
        }
        FixAction::EnableProtonCrashInterceptor => {
            crate::doctor_scripts::enable_proton_crash_interceptor()
        }
        FixAction::RecoverMissingTranslations { missing } => {
            crate::doctor_scripts::recover_missing_translations(missing, data_dir)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_packed_runtime() {
        assert_eq!(decode_packed_version(0x01070680), "1.7.104.0");
        assert_eq!(decode_packed_version(0x01061120), "1.6.274.0");
    }

    #[test]
    fn parses_skse_log_header() {
        let log = "SKSE64 runtime: initialize (version = 2.3.1 01070680 01DD6DDAB98143BA, os = 6.2 (9200))";
        let (rt, sk) = parse_runtime_from_skse_log(log);
        assert_eq!(rt.as_deref(), Some("1.7.104.0"));
        assert_eq!(sk.as_deref(), Some("2.3.1"));
    }

    #[test]
    fn address_library_names_match_conventions() {
        assert_eq!(address_library_names("1.7.104.0"), vec!["versionlib-1-7-104-0.bin"]);
        assert_eq!(address_library_names("1.5.97.0"), vec!["version-1-5-97-0.bin"]);
        assert_eq!(runtime_to_skse_dll("1.7.104.0"), "skse64_1_7_104.dll");
    }

    #[test]
    fn crash_log_without_clear_cause_is_not_blamed_on_a_mod() {
        let s = summarize_crash_log("x.log", "Unhandled exception \"EXCEPTION_ACCESS_VIOLATION\" at 0x1 SkyrimSE.exe+0D6DDDA\n");
        assert!(s.plugins_mentioned.is_empty());
        assert!(s.plain_english.contains("doesn't point to one obvious cause"));
    }

    #[test]
    fn crash_log_in_mod_dll_blames_that_dll() {
        let log = "Unhandled exception \"EXCEPTION_ACCESS_VIOLATION\" at 0x1 FooMod.dll+0x10\nPROBABLE CALL STACK:\n\t[0] 0x1 FooMod.dll+0x10 -> bar\n";
        let s = summarize_crash_log("x.log", log);
        assert_eq!(s.fault_module.as_deref(), Some("FooMod.dll"));
        assert!(s.plain_english.contains("FooMod.dll"));
    }

    fn tes4(masters: &[&str]) -> Vec<u8> {
        let mut data = Vec::new();
        for m in masters {
            data.extend_from_slice(b"MAST");
            data.extend_from_slice(&((m.len() + 1) as u16).to_le_bytes());
            data.extend_from_slice(m.as_bytes());
            data.push(0);
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&[0u8; 16]);
        out.extend_from_slice(&data);
        out
    }

    /// Reproduces the exact failures seen on a real Steam Deck/Proton install.
    #[test]
    fn detects_real_world_failures_on_broken_install() {
        let base = std::env::temp_dir().join(format!("lodestone_doctor_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("Skyrim Special Edition");
        let data = root.join("Data");
        let plugins_dir = data.join("SKSE/Plugins");
        fs::create_dir_all(&plugins_dir).unwrap();
        fs::write(root.join("skse64_loader.exe"), b"MZ").unwrap();
        fs::write(root.join("skse64_1_7_104.dll"), b"MZ").unwrap();

        let pe64 = |sym: &[u8]| -> Vec<u8> {
            let mut b = vec![0u8; 128];
            b[0..2].copy_from_slice(b"MZ");
            b[60..64].copy_from_slice(&64u32.to_le_bytes());
            b[64..68].copy_from_slice(b"PE\0\0");
            b[68..70].copy_from_slice(&0x8664u16.to_le_bytes());
            b.extend_from_slice(sym);
            b
        };
        // Old-style DLL (SKSEPlugin_Query only) and a modern one.
        fs::write(plugins_dir.join("OldSOS.dll"), pe64(b"SKSEPlugin_Query")).unwrap();
        fs::write(plugins_dir.join("NewMod.dll"), pe64(b"SKSEPlugin_Version")).unwrap();
        // NOTE: no versionlib-1-7-104-0.bin -> Address Library missing.

        // Proton layout so the SKSE log is discoverable.
        let pfx = base.join("pfx/drive_c/users/steamuser");
        let skse_log = pfx.join("Documents/My Games/Skyrim Special Edition/SKSE");
        fs::create_dir_all(&skse_log).unwrap();
        let ptxt_dir = pfx.join("AppData/Local/Skyrim Special Edition");
        fs::create_dir_all(&ptxt_dir).unwrap();
        fs::write(
            skse_log.join("skse64.log"),
            "SKSE64 runtime: initialize (version = 2.3.1 01070680 01DD6DDAB98143BA, os = 6.2 (9200))\r\n\
             plugin CrashLogger.dll (00000001 CrashLogger 011B0000) disabled, fatal error occurred while loading plugin 0 (handle 1)\r\n",
        )
        .unwrap();
        fs::write(plugins_dir.join("CrashLogger.dll"), pe64(b"SKSEPlugin_Version")).unwrap();

        // Plugins: one 0-byte (failed extraction), one with a missing master, one stale entry.
        fs::write(data.join("Empty.esp"), b"").unwrap();
        fs::write(data.join("NeedsMaster.esp"), tes4(&["NotInstalled.esm"])).unwrap();
        fs::write(
            ptxt_dir.join("Plugins.txt"),
            "*Empty.esp\r\n*NeedsMaster.esp\r\n*Gone.esp\r\n",
        )
        .unwrap();

        let r = run_doctor(&data, &ptxt_dir.join("Plugins.txt"));
        let ids: Vec<&str> = r.findings.iter().map(|f| f.id.as_str()).collect();
        let has = |p: &str| ids.iter().any(|i| i.starts_with(p));

        assert_eq!(r.runtime_version.as_deref(), Some("1.7.104.0"));
        assert!(has("skse-plugin-rejected:CrashLogger.dll"), "{ids:?}");
        assert!(has("dll-legacy:OldSOS.dll"), "{ids:?}");
        assert!(has("address-library-missing"), "{ids:?}");
        assert!(has("plugin-corrupt:Empty.esp"), "{ids:?}");
        assert!(has("master-missing:NeedsMaster.esp:NotInstalled.esm"), "{ids:?}");
        assert!(has("plugins-missing-files"), "{ids:?}");

        // Auto-fix quarantines (never deletes) and refuses paths outside SKSE/Plugins.
        let fix = r
            .findings
            .iter()
            .find(|f| f.id == "dll-legacy:OldSOS.dll")
            .and_then(|f| f.auto_fix.clone())
            .unwrap();
        apply_fix(&data, &ptxt_dir.join("Plugins.txt"), &fix).unwrap();
        assert!(!plugins_dir.join("OldSOS.dll").exists());
        assert!(plugins_dir.join("_lodestone_disabled/OldSOS.dll").exists());
        let evil = FixAction::QuarantineDll { path: root.join("skse64_loader.exe").to_string_lossy().to_string() };
        assert!(apply_fix(&data, &ptxt_dir.join("Plugins.txt"), &evil).is_err());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn diagnoses_oblivion_20byte_plugins_and_stale_dlcs() {
        let base = std::env::temp_dir().join(format!("lodestone_oblivion_doc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("Oblivion");
        let data = root.join("Data");
        fs::create_dir_all(&data).unwrap();
        fs::write(root.join("Oblivion.exe"), b"MZ").unwrap();

        // Build minimal 20-byte Oblivion TES4 plugins with HEDR + MAST
        let obl_plugin = |masters: &[&str]| -> Vec<u8> {
            let mut sub = Vec::new();
            sub.extend_from_slice(b"HEDR");
            sub.extend_from_slice(&12u16.to_le_bytes());
            sub.extend_from_slice(&0.8f32.to_le_bytes());
            sub.extend_from_slice(&10u32.to_le_bytes());
            sub.extend_from_slice(&0x800u32.to_le_bytes());
            for m in masters {
                sub.extend_from_slice(b"MAST");
                sub.extend_from_slice(&((m.len() + 1) as u16).to_le_bytes());
                sub.extend_from_slice(m.as_bytes());
                sub.push(0);
            }
            let mut out = Vec::new();
            out.extend_from_slice(b"TES4");
            out.extend_from_slice(&(sub.len() as u32).to_le_bytes());
            out.extend_from_slice(&[0u8; 12]);
            out.extend_from_slice(&sub);
            out
        };

        fs::write(data.join("Oblivion.esm"), obl_plugin(&[])).unwrap();
        fs::write(data.join("DLCShiveringIsles.esp"), obl_plugin(&["Oblivion.esm"])).unwrap();

        let pfx = base.join("pfx/drive_c/users/steamuser");
        let ptxt_dir = pfx.join("AppData/Local/Oblivion");
        fs::create_dir_all(&ptxt_dir).unwrap();
        let ptxt = ptxt_dir.join("Plugins.txt");
        // No asterisks; includes one stale DLC entry not present on disk
        fs::write(&ptxt, "DLCHorseArmor.esp\r\nDLCShiveringIsles.esp\r\n").unwrap();

        let r = run_doctor(&data, &ptxt);
        let ids: Vec<&str> = r.findings.iter().map(|f| f.id.as_str()).collect();
        // Should NOT complain about SKSE or missing Oblivion.esm
        assert!(!ids.iter().any(|i| i.starts_with("skse")), "{ids:?}");
        assert!(!ids.iter().any(|i| i.starts_with("master-disabled")), "{ids:?}");
        // Should detect DLCHorseArmor.esp as stale missing plugin
        assert!(ids.iter().any(|i| *i == "plugins-missing-files"), "{ids:?}");

        let prune = r
            .findings
            .iter()
            .find(|f| f.id == "plugins-missing-files")
            .and_then(|f| f.auto_fix.clone())
            .unwrap();
        apply_fix(&data, &ptxt, &prune).unwrap();
        let cleaned = fs::read_to_string(&ptxt).unwrap();
        assert!(!cleaned.contains("DLCHorseArmor.esp"));
        assert!(cleaned.contains("DLCShiveringIsles.esp"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn reorder_plugins_never_disables_or_moves_unrelated_mods() {
        let base = std::env::temp_dir().join(format!("lodestone_reorder_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let data = base.join("Data");
        fs::create_dir_all(&data).unwrap();

        // Build minimal 24-byte Skyrim SE TES4 plugins
        let sse_plugin = |masters: &[&str]| -> Vec<u8> {
            let mut sub = Vec::new();
            for m in masters {
                sub.extend_from_slice(b"MAST");
                sub.extend_from_slice(&((m.len() + 1) as u16).to_le_bytes());
                sub.extend_from_slice(m.as_bytes());
                sub.push(0);
            }
            let mut out = Vec::new();
            out.extend_from_slice(b"TES4");
            out.extend_from_slice(&(sub.len() as u32).to_le_bytes());
            out.extend_from_slice(&[0u8; 16]);
            out.extend_from_slice(&sub);
            out
        };

        fs::write(data.join("GiftsofAkatosh.esp"), sse_plugin(&["Skyrim.esm"])).unwrap();
        fs::write(data.join("Dependent.esp"), sse_plugin(&["MasterMod.esm"])).unwrap();
        fs::write(data.join("MasterMod.esm"), sse_plugin(&[])).unwrap();

        let ptxt = base.join("Plugins.txt");
        fs::write(
            &ptxt,
            "# header\n*GiftsofAkatosh.esp\n*Dependent.esp\n*MasterMod.esm\n",
        )
        .unwrap();

        crate::doctor_scripts::reorder_plugins(&data, &ptxt).unwrap();
        let after = fs::read_to_string(&ptxt).unwrap();
        let lines: Vec<&str> = after.lines().collect();
        assert_eq!(
            lines,
            vec![
                "# header",
                "*GiftsofAkatosh.esp",
                "*MasterMod.esm",
                "*Dependent.esp",
            ]
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn summarize_crash_log_explains_proton_page_fault_and_missing_dll() {
        let proton_pf = "1234.56:0124:0128:err:seh:raise_exception Unhandled exception code c0000005 flags 0 addr 0x140d6ddda\n\
                         wine: Unhandled page fault on read access to 0000000000000008 at address 0000000140D6DDDA (thread 0128)\n";
        let s1 = summarize_crash_log("/home/user/steam-489830.log", proton_pf);
        assert!(s1.exception.is_some());
        assert!(s1.plain_english.contains("access violation"), "{}", s1.plain_english);

        let proton_dll = "0124:err:module:import_dll Library MSVCP140_1.dll (which is needed by L\"Z:\\\\Mod.dll\") not found\n";
        let s2 = summarize_crash_log("/home/user/steam-489830.log", proton_dll);
        assert!(s2.exception.is_some());
        assert!(s2.plain_english.contains("import_dll"), "{}", s2.plain_english);
    }
}
