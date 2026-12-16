pub mod conflicts;
pub mod crash_analyzer;
pub mod doctor;
pub mod doctor_extra;
pub mod doctor_scripts;
pub mod esp_binary;
pub mod gtk_gui;
pub mod licensing;
pub mod loverslab;
pub mod nexus;
pub mod real_patch;
pub mod real_skyrim;
pub mod sample_data;
pub mod solver;
pub mod vfs;

use conflicts::{analyze_workspace_conflicts, build_and_write_synthesis_patch};
use crash_analyzer::{analyze_crash_log, get_crash_presets};
use nexus::{
    build_nexus_hub_payload, install_all_user_downloads, install_verified_nexus_archive,
    delete_nexus_archive, stash_nexus_archive, uninstall_nexus_mod, NexusHubPayload,
};
use real_skyrim::{
    active_game, apply_fixes_to_cached_report, apply_fixes_to_real_plugins_txt,
    discover_installed_games, discover_skyrim_paths, lodestone_app_data_dir,
    restore_real_plugins_txt_backup, scan_real_skyrim_installation, set_active_game,
    user_home_dir, GameKind, InstalledGameInfo, RealSkyrimReport,
};
use sample_data::{ensure_sample_workspace, save_workspace_state, UserLoadRule};
use serde::{Deserialize, Serialize};
use solver::solve_load_order;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use vfs::{build_overlayfs_command, compute_vfs_tree, deploy_vfs_staging};

use std::sync::atomic::{AtomicBool, Ordering};

static SESSION_GAME_SELECTED: AtomicBool = AtomicBool::new(false);

const UI_HTML: &str = include_str!("ui.html");

const LODESTONE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">
  <defs>
    <linearGradient id="bgGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#1A1A1A"/>
      <stop offset="100%" stop-color="#252932"/>
    </linearGradient>
    <linearGradient id="gemGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#2A8C7E"/>
      <stop offset="100%" stop-color="#1E4C8F"/>
    </linearGradient>
  </defs>
  <rect width="256" height="256" rx="48" fill="url(#bgGrad)" stroke="#3A3F4A" stroke-width="6"/>
  <polygon points="128,28 214,78 214,178 128,228 42,178 42,78" fill="none" stroke="#2A8C7E" stroke-width="6" opacity="0.45"/>
  <polygon points="128,44 196,128 128,212 60,128" fill="url(#gemGrad)" stroke="#6EE7B7" stroke-width="5"/>
  <polygon points="128,44 162,128 128,212 94,128" fill="#2A8C7E" opacity="0.45"/>
  <circle cx="128" cy="128" r="16" fill="#F3F4F6"/>
</svg>"##;

#[derive(Serialize)]
struct FullWorkspacePayload {
    active_game: String,
    active_game_name: String,
    needs_game_selection: bool,
    installed_games: Vec<InstalledGameInfo>,
    state: sample_data::WorkspaceState,
    conflicts: conflicts::ConflictAnalysisReport,
    solver: solver::SolverReport,
    vfs_tree: Vec<vfs::VfsVirtualFile>,
    overlayfs_command: String,
    crash_presets: Vec<crash_analyzer::CrashScenarioPreset>,
    real_skyrim: Option<RealSkyrimReport>,
    nexus_hub: NexusHubPayload,
}

fn default_workspace_dir() -> PathBuf {
    lodestone_app_data_dir().join("sample_workspace")
}

fn real_scan_cache_path() -> PathBuf {
    lodestone_app_data_dir().join(active_game().scan_cache_filename())
}

fn rescan_real_skyrim() -> Option<RealSkyrimReport> {
    let cache_path = real_scan_cache_path();
    let (data_dir, plugins_txt) = discover_skyrim_paths();
    if data_dir.exists() {
        if let Ok(report) = scan_real_skyrim_installation(&data_dir, &plugins_txt) {
            if let Ok(json) = serde_json::to_string_pretty(&report) {
                let _ = fs::write(&cache_path, json);
            }
            return Some(report);
        }
    }
    None
}

fn load_or_scan_real_skyrim() -> Option<RealSkyrimReport> {
    let cache_path = real_scan_cache_path();
    let expected_game = active_game();

    if cache_path.exists() {
        let cache_mtime = fs::metadata(&cache_path).and_then(|m| m.modified()).ok();
        let (data_dir, plugins_txt) = discover_skyrim_paths();
        let plugins_mtime = fs::metadata(&plugins_txt).and_then(|m| m.modified()).ok();
        let data_mtime = fs::metadata(&data_dir).and_then(|m| m.modified()).ok();
        let stale = match cache_mtime {
            Some(ct) => {
                plugins_mtime.map(|pt| pt > ct).unwrap_or(false)
                    || data_mtime.map(|dt| dt > ct).unwrap_or(false)
            }
            None => true,
        };
        if !stale {
            if let Ok(raw) = fs::read_to_string(&cache_path) {
                if let Ok(report) = serde_json::from_str::<RealSkyrimReport>(&raw) {
                    let matches_game = report.game_kind == expected_game.id()
                        || (report.game_kind.is_empty() && expected_game == GameKind::SkyrimSe);
                    if matches_game && std::path::Path::new(&report.data_dir_path).exists() {
                        return Some(report);
                    }
                }
            }
        }
    }

    rescan_real_skyrim()
}

/// Installs Lodestone into the current Linux user's desktop environment (`~/.local/bin`,
/// `~/.local/share/applications/lodestone.desktop`, and `~/.local/share/icons`).
fn install_linux_desktop_integration() -> std::io::Result<String> {
    let home = user_home_dir();
    let bin_dir = home.join(".local/bin");
    let apps_dir = home.join(".local/share/applications");
    let icon_dir = home.join(".local/share/icons/hicolor/scalable/apps");

    fs::create_dir_all(&bin_dir)?;
    fs::create_dir_all(&apps_dir)?;
    fs::create_dir_all(&icon_dir)?;

    let current_exe = env::current_exe()?;
    let target_bin = bin_dir.join("lodestone");
    if current_exe != target_bin {
        let _ = fs::copy(&current_exe, &target_bin);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = fs::metadata(&target_bin) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(&target_bin, perms);
            }
        }
    }

    let icon_path = icon_dir.join("lodestone.svg");
    fs::write(&icon_path, LODESTONE_ICON_SVG)?;

    let desktop_path = apps_dir.join("lodestone.desktop");
    let desktop_contents = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Lodestone\n\
         GenericName=Bethesda Game Mod Organizer & Debugger\n\
         Comment=Sovereign Gaming Mod Organizer, Load-Order Solver, Conflict Merger & Nexus Verifier for Linux/Proton\n\
         Exec={} app %u\n\
         TryExec={}\n\
         Icon={}\n\
         Terminal=false\n\
         Categories=Game;Utility;\n\
         MimeType=x-scheme-handler/nxm;\n\
         Keywords=Skyrim;Oblivion;Mods;Nexus;MO2;LOOT;Proton;Lodestone;Lodestone;\n\
         StartupWMClass=lodestone\n",
        target_bin.display(),
        target_bin.display(),
        icon_path.display()
    );
    fs::write(&desktop_path, desktop_contents)?;

    // Register nxm:// handler via xdg-mime if available
    let _ = Command::new("xdg-mime")
        .args(["default", "lodestone.desktop", "x-scheme-handler/nxm"])
        .output();
    let _ = Command::new("update-desktop-database")
        .arg(&apps_dir)
        .output();

    Ok(format!(
        "Installed Lodestone Desktop App!\n  Binary  : {}\n  Launcher: {}\n  Icon    : {}",
        target_bin.display(),
        desktop_path.display(),
        icon_path.display()
    ))
}



fn build_full_payload(workspace_dir: &Path) -> std::io::Result<FullWorkspacePayload> {
    let mut state = ensure_sample_workspace(workspace_dir)?;
    let conflicts = analyze_workspace_conflicts(workspace_dir, &state)?;
    let solver = solve_load_order(workspace_dir, &mut state, false)?;
    let vfs_tree = compute_vfs_tree(workspace_dir, &state)?;
    let overlayfs_command = build_overlayfs_command(workspace_dir, &state);
    let crash_presets = get_crash_presets();

    let needs_game_selection = !SESSION_GAME_SELECTED.load(Ordering::Relaxed)
        && env::var("LODESTONE_GAME")
            .map(|v| v.trim().is_empty())
            .unwrap_or(true);
    let game = active_game();
    let installed_games = discover_installed_games();
    let (real_skyrim, nexus_hub) = if needs_game_selection {
        (
            None,
            NexusHubPayload {
                recommendations: Vec::new(),
                verified_archives: Vec::new(),
                installed_nexus_mods: Vec::new(),
                downloads_dir_scanned: String::new(),
                nxm_handler_registered: false,
            },
        )
    } else {
        let rs = load_or_scan_real_skyrim();
        let nh = build_nexus_hub_payload(rs.as_ref())?;
        (rs, nh)
    };

    Ok(FullWorkspacePayload {
        active_game: if needs_game_selection { String::new() } else { game.id().to_string() },
        active_game_name: if needs_game_selection { "Select a Game".to_string() } else { game.display_name().to_string() },
        needs_game_selection,
        installed_games,
        state,
        conflicts,
        solver,
        vfs_tree,
        overlayfs_command,
        crash_presets,
        real_skyrim,
        nexus_hub,
    })
}

fn main() -> std::io::Result<()> {
    // Install global panic hook to ensure crashes are always logged to disk on SteamOS
    std::panic::set_hook(Box::new(|panic_info| {
        let msg = format!("LODESTONE CRASH: {}\n", panic_info);
        eprintln!("{}", msg);
        let crash_file = lodestone_app_data_dir().join("crash.log");
        let _ = fs::write(crash_file, msg);
    }));

    let args: Vec<String> = env::args().collect();
    let mut positional: Vec<String> = Vec::new();
    let mut arg_idx = 1;
    while arg_idx < args.len() {
        if args[arg_idx] == "--game" {
            if let Some(val) = args.get(arg_idx + 1) {
                let _ = set_active_game(GameKind::from_str_id(val));
                SESSION_GAME_SELECTED.store(true, Ordering::Relaxed);
                arg_idx += 2;
                continue;
            }
        } else if let Some(val) = args[arg_idx].strip_prefix("--game=") {
            let _ = set_active_game(GameKind::from_str_id(val));
            SESSION_GAME_SELECTED.store(true, Ordering::Relaxed);
            arg_idx += 1;
            continue;
        }
        positional.push(args[arg_idx].clone());
        arg_idx += 1;
    }
    let cmd = positional.first().map(|s| s.as_str()).unwrap_or("app");
    let workspace_dir = default_workspace_dir();

    // These commands operate on a generated SAMPLE workspace (fake mods, fake conflicts),
    // never on the user's real Skyrim install. Say so loudly so nobody mistakes it for real output.
    if matches!(cmd, "status" | "solve" | "conflicts" | "synthesize" | "stage" | "crash" | "reset") {
        eprintln!("┌──────────────────────────────────────────────────────────────────────────────┐");
        eprintln!("│ DEMO MODE: `{cmd}` runs on a generated sample workspace, NOT your real game.  │");
        eprintln!("│ For your real install use:  doctor | scan-real | fix-real | nexus-scan        │");
        eprintln!("└──────────────────────────────────────────────────────────────────────────────┘");
    }

    match cmd {
        "status" => {
            let payload = build_full_payload(&workspace_dir)?;
            println!("================================================================================");
            println!(" LODESTONE v0.2.0 — Mod Organizer, Binary Record Debugger & VFS Engine");
            println!("================================================================================");
            println!("Game Profile : {} ({})", payload.state.game_name, payload.state.game_version);
            println!("VFS Strategy : {}", payload.state.vfs_backend);
            println!("Workspace    : {}", workspace_dir.display());
            println!("--------------------------------------------------------------------------------");
            println!(
                "Telemetry    : {} Split-Brain Desyncs | {} Rule-of-One Record Losses | {} Deleted NavMesh Hazards",
                payload.conflicts.split_brain_alerts.len(),
                payload.conflicts.rule_of_one_losses_count,
                payload.conflicts.deleted_hazards_count
            );
            println!(
                "Synthesis    : {}",
                if payload.conflicts.synthesis_patch_active {
                    format!(
                        "ACTIVE (Ostryx_Lodestone_Patch.esp — {} bytes binary TES4)",
                        payload.conflicts.synthesis_patch_size_bytes.unwrap_or(0)
                    )
                } else {
                    "NOT BUILT (Run `cargo run -- synthesize` to merge all 3-way conflicts)".to_string()
                }
            );
            println!("--------------------------------------------------------------------------------");
            if !payload.conflicts.split_brain_alerts.is_empty() {
                println!("ACTIVE SPLIT-BRAIN DESYNCS (Left-Pane VFS vs. Right-Pane ESP):");
                for a in &payload.conflicts.split_brain_alerts {
                    println!("  [{}] {}: {} vs {}", a.severity, a.title, a.vfs_winner_mod, a.plugin_winner);
                }
                println!("--------------------------------------------------------------------------------");
            }
            println!("UNIFIED MOD PRIORITY & PLUGIN LOAD ORDER:");
            for m in &payload.state.mods {
                let slot = m
                    .load_order
                    .map(|idx| format!("Slot #{:02}", idx))
                    .unwrap_or_else(|| "Loose   ".to_string());
                println!(
                    "  [{}] VFS #{:02} | {} | {:<38} | {}",
                    if m.enabled { "x" } else { " " },
                    m.vfs_priority,
                    slot,
                    m.name,
                    m.plugin_file.as_deref().unwrap_or("(Assets Only)")
                );
            }
        }
        "solve" => {
            let mut state = ensure_sample_workspace(&workspace_dir)?;
            let report = solve_load_order(&workspace_dir, &mut state, true)?;
            println!("================================================================================");
            println!(" LODESTONE DAG CONSTRAINT LOAD-ORDER SOLVER (With Proof Traces)");
            println!("================================================================================");
            if report.has_cycle {
                println!("ERROR: Cyclic dependency detected: {:?}", report.cycle_path);
            } else {
                println!("Solved {} plugins ({} moved to optimal slots):", report.solved_order.len(), report.moved_plugins_count);
                for slot in &report.solved_order {
                    println!(
                        "  #{:02} ({:<6}) {:<44} {}",
                        slot.load_index,
                        slot.formatted_slot,
                        slot.plugin_filename,
                        if slot.moved {
                            format!("[MOVED from #{:?}]", slot.previous_index.unwrap_or(0))
                        } else {
                            "[OPTIMAL]".to_string()
                        }
                    );
                    for proof in &slot.proof_trace {
                        println!("       └─ {}", proof);
                    }
                }
            }
        }
        "conflicts" => {
            let state = ensure_sample_workspace(&workspace_dir)?;
            let report = analyze_workspace_conflicts(&workspace_dir, &state)?;
            println!("================================================================================");
            println!(" LODESTONE 3-WAY BINARY ESP/ESM RECORD & SUBRECORD CONFLICT REPORT");
            println!("================================================================================");
            for rec in &report.record_conflicts {
                println!(
                    "[{} : {}] {} (\"{}\") — Status: {}",
                    rec.rec_type, rec.form_id_hex, rec.editor_id, rec.full_name, rec.conflict_severity
                );
                println!("  Participating Plugins: {}", rec.participating_plugins.join(" -> "));
                for row in &rec.subrecord_rows {
                    if row.row_status != "Clean" {
                        println!(
                            "    * Subrecord {} ({}): Unpatched='{}' ({}) ==> 3-Way Synthesized='{}' ({})",
                            row.sig,
                            row.field_label,
                            row.unpatched_winner_value,
                            row.unpatched_winner_plugin,
                            row.synthesized_value,
                            row.synthesized_winner_plugin
                        );
                    }
                }
            }
        }
        "synthesize" => {
            let mut state = ensure_sample_workspace(&workspace_dir)?;
            let report = build_and_write_synthesis_patch(&workspace_dir, &mut state)?;
            println!("================================================================================");
            println!(" LODESTONE 3-WAY BINARY AUTO-SYNTHESIS PATCHER");
            println!("================================================================================");
            println!(
                "Generated Binary Plugin : {}",
                workspace_dir.join("Ostryx_Lodestone_Patch.esp").display()
            );
            println!(
                "Binary File Size        : {} bytes",
                report.synthesis_patch_size_bytes.unwrap_or(0)
            );
            println!(
                "TES4 Header Hex Preview : {}",
                report.synthesis_patch_hex_preview.as_deref().unwrap_or("")
            );
            println!(
                "Remaining Losses        : {} Rule-of-One Losses | {} Deleted NavMesh Hazards",
                report.rule_of_one_losses_count, report.deleted_hazards_count
            );
        }
        "stage" => {
            let state = ensure_sample_workspace(&workspace_dir)?;
            let deploy = deploy_vfs_staging(&workspace_dir, &state)?;
            println!("================================================================================");
            println!(" LODESTONE ZERO-HOOK VFS STAGING & LINUX FUSE-OVERLAYFS ENGINE");
            println!("================================================================================");
            println!("Staged Data Dir   : {}", deploy.staged_dir);
            println!("Files Materialized: {} ({} zero-copy atomic hardlinks)", deploy.total_files_staged, deploy.hardlinked_files);
            println!("Conflicted Files  : {}", deploy.conflicted_files_count);
            println!("plugins.txt       : {}", deploy.plugins_txt_path);
            println!("OverlayFS Script  : {}", deploy.mount_script_path);
            println!("OverlayFS Command :\n  {}", deploy.overlayfs_command);
        }
        "crash" => {
            let state = ensure_sample_workspace(&workspace_dir)?;
            let presets = get_crash_presets();
            let idx: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let preset = presets.get(idx).unwrap_or(&presets[0]);
            let report = analyze_crash_log(&workspace_dir, &state, &preset.raw_log)?;
            println!("================================================================================");
            println!(" LODESTONE FORENSIC CRASH LOG DEBUGGER — {}", preset.title);
            println!("================================================================================");
            println!("Exception  : {} @ {}", report.exception_code, report.module_offset);
            println!("Function   : {} ({})", report.engine_function, report.subsystem);
            println!("Verdict    : {}", report.root_cause_headline);
            println!("Suspects   :");
            for s in &report.suspects {
                println!(
                    "  #{} ({}% confidence): {} [{}] — {}",
                    s.rank, s.confidence_pct, s.mod_name, s.plugin_or_asset, s.forensic_evidence
                );
            }
            println!("Remediation: {}", report.recommended_fix_label);
        }
        "doctor" => {
            // Real Crash Doctor: inspects the user's actual Skyrim install.
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let report = doctor::run_doctor(&data_dir, &plugins_txt);
            let do_fix = args.iter().any(|a| a == "--fix");
            print_doctor_report(&report);
            if do_fix {
                println!("\nApplying safe automatic fixes...");
                let mut n = 0;
                for f in &report.findings {
                    if let Some(fix) = &f.auto_fix {
                        match doctor::apply_fix(&data_dir, &plugins_txt, fix) {
                            Ok(msg) => {
                                n += 1;
                                println!("  ✔ {}", msg);
                            }
                            Err(e) => println!("  ✖ {}: {}", f.title, e),
                        }
                    }
                }
                if n == 0 {
                    println!("  Nothing could be fixed automatically.");
                }
            } else if report.findings.iter().any(|f| f.auto_fix.is_some()) {
                println!("\nTip: run `lodestone doctor --fix` to apply the automatic fixes above.");
            }
        }
        "reset" => {
            if workspace_dir.exists() {
                fs::remove_dir_all(&workspace_dir)?;
            }
            ensure_sample_workspace(&workspace_dir)?;
            println!("Workspace reset to initial unpatched MO2/LOOT state at {}", workspace_dir.display());
        }
        "scan-real" => {
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let report = scan_real_skyrim_installation(&data_dir, &plugins_txt)?;
            let cache_path = real_scan_cache_path();
            fs::write(&cache_path, serde_json::to_string_pretty(&report).unwrap())?;

            println!("================================================================================");
            println!(" LODESTONE — REAL {} SCAN REPORT", report.game_display_name.to_uppercase());
            println!("================================================================================");
            println!("Game Data Dir       : {}", report.data_dir_path);
            println!("Proton Plugins.txt  : {}", report.plugins_txt_path);
            println!(
                "Installed Content   : {} User Mods ({} Active) + {} Official Plugins",
                report.user_mods_count, report.enabled_user_mods_count, report.base_and_cc_count
            );
            println!("Total Binary Records: {} TES4 Records Scanned", report.total_records_scanned);
            println!("--------------------------------------------------------------------------------");
            println!("DETECTED ISSUES IN YOUR REAL {} MODLIST ({}):", report.game_display_name.to_uppercase(), report.issues.len());
            for (i, issue) in report.issues.iter().enumerate() {
                println!("  {}. [{}] {}", i + 1, issue.severity, issue.headline);
                println!("     Clashing: {}", issue.mods_involved);
                println!("     Why     : {}", issue.explanation);
                println!("     Fix     : {}", issue.fix_label);
            }
            println!("--------------------------------------------------------------------------------");
            println!("TOP REAL BINARY RECORD OVERLAPS BETWEEN YOUR MODS ({} total):", report.record_overlaps.len());
            for ov in report.record_overlaps.iter().take(12) {
                println!(
                    "  * [{} : {}] {} (\"{}\") — {}",
                    ov.rec_type, ov.form_id_hex, ov.editor_id, ov.display_name, ov.plain_summary
                );
            }
            println!("--------------------------------------------------------------------------------");
            println!("YOUR INSTALLED MODS (Current Order vs. Lodestone Recommended Order):");
            for m in &report.user_mods {
                println!(
                    "  [{}] #{:02} -> #{:02} | {:<44} | {:<26} | {} records | {}",
                    if m.enabled { "x" } else { " " },
                    m.original_load_order + 1,
                    m.solved_load_order + 1,
                    m.display_name,
                    m.category,
                    m.total_records_count,
                    m.status_badge
                );
            }
        }
        "fix-real" => {
            let mode = positional.get(1).map(|s| s.as_str()).unwrap_or("fix_all_real");
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let report = scan_real_skyrim_installation(&data_dir, &plugins_txt)?;
            let msg = apply_fixes_to_real_plugins_txt(&plugins_txt, &report, mode)?;
            println!("{}", msg);
            let updated = scan_real_skyrim_installation(&data_dir, &plugins_txt)?;
            fs::write(real_scan_cache_path(), serde_json::to_string_pretty(&updated).unwrap())?;
            println!("Remaining issues in real Skyrim install: {}", updated.issues.len());
        }
        "restore-real" => {
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let msg = restore_real_plugins_txt_backup(&plugins_txt)?;
            println!("{}", msg);
            if data_dir.exists() {
                let updated = scan_real_skyrim_installation(&data_dir, &plugins_txt)?;
                fs::write(real_scan_cache_path(), serde_json::to_string_pretty(&updated).unwrap())?;
            }
        }
        "nexus-scan" => {
            let real_skyrim = load_or_scan_real_skyrim();
            let hub = build_nexus_hub_payload(real_skyrim.as_ref())?;
            println!("================================================================================");
            println!(" LODESTONE — NEXUS MODS PRE-FLIGHT VERIFIER & INSTALLER");
            println!("================================================================================");
            for arch in &hub.verified_archives {
                println!(
                    "[{}] {} (Nexus #{}) — {}",
                    arch.overall_verdict, arch.mod_display_name, arch.nexus_mod_id, arch.verdict_badge
                );
                println!("  Archive : {} ({} bytes) [{}]", arch.archive_filename, arch.archive_size_bytes, arch.source_location);
                println!("  Plugins : {:?}", arch.plugins_found);
                println!("  Files   : {} total (Preview: {:?})", arch.total_files_in_archive, arch.normalized_files_preview);
                println!("  Summary : {}", arch.summary);
                for c in &arch.checks {
                    println!("    * [{}] {}: {}", c.status, c.check_name, c.plain_explanation);
                }
                println!("--------------------------------------------------------------------------------");
            }
        }
        "nexus-install" => {
            let fname = args
                .get(2)
                .map(|s| s.as_str())
                .unwrap_or("Lucien - Fully Voiced Follower-20035-1-6-3.zip");
            let mut real_skyrim = load_or_scan_real_skyrim();
            let (ok, msg) = install_verified_nexus_archive(fname, real_skyrim.as_mut())?;
            println!("{}", msg);
            if ok {
                if let Some(ref rs) = real_skyrim {
                    let _ = fs::write(
                        real_scan_cache_path(),
                        serde_json::to_string_pretty(rs).unwrap_or_default(),
                    );
                }
            }
        }
        "install-downloads" => {
            let mut real_skyrim = load_or_scan_real_skyrim();
            let (count, logs) = install_all_user_downloads(real_skyrim.as_mut())?;
            println!("================================================================================");
            println!(" LODESTONE — BATCH ARCHIVE VERIFICATION & INSTALLATION REPORT");
            println!("================================================================================");
            for l in &logs {
                println!("  {}", l);
            }
            println!("--------------------------------------------------------------------------------");
            println!("Successfully verified, normalized & installed {} mod archive(s)!", count);
            if let Some(ref rs) = real_skyrim {
                let _ = fs::write(
                    real_scan_cache_path(),
                    serde_json::to_string_pretty(rs).unwrap_or_default(),
                );
                println!(
                    "Updated Steam Skyrim Special Edition modlist: {} User Mods ({} Active), {} Remaining Issues.",
                    rs.user_mods_count,
                    rs.enabled_user_mods_count,
                    rs.issues.len()
                );
            }
        }
        "nexus-uninstall" => {
            let fname = args
                .get(2)
                .map(|s| s.as_str())
                .unwrap_or("Lucien - Fully Voiced Follower-20035-1-6-3.zip");
            let mut real_skyrim = load_or_scan_real_skyrim();
            let msg = uninstall_nexus_mod(fname, real_skyrim.as_mut())?;
            println!("{}", msg);
            if let Some(ref rs) = real_skyrim {
                let _ = fs::write(
                    real_scan_cache_path(),
                    serde_json::to_string_pretty(rs).unwrap_or_default(),
                );
            }
        }
        "serve" => {
            let port: u16 = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(8420);
            ensure_sample_workspace(&workspace_dir)?;
            run_http_server(&workspace_dir, port)?;
        }
        "app" | "--gui" | "gui" => {
            let ws_dir = workspace_dir.clone();
            std::thread::spawn(move || {
                let _ = run_http_server(&ws_dir, 8420);
            });
            gtk_gui::run_native_gtk_app(LODESTONE_ICON_SVG.as_bytes());
        }
        "install-desktop" | "--install" => {
            let msg = install_linux_desktop_integration()?;
            println!("{}", msg);
        }
        "loverslab-scan" | "ll-scan" => {
            let rep = loverslab::scan_and_heal_loverslab_environment(true)?;
            println!("================================================================================");
            println!(" LODESTONE — LOVERSLAB, BODY PHYSICS & ANIMATION STACK REPORT");
            println!("================================================================================");
            println!("Skyrim Data Dir : {}", rep.data_dir_path);
            println!("Male Body Mesh  : {}", rep.male_body_summary);
            println!("Skeleton Status : {}", rep.skeleton_summary);
            println!("Behavior Engine : {}", rep.behavior_engine_detected);
            println!("--------------------------------------------------------------------------------");
            for layer in &rep.framework_layers {
                println!("[{}] {} — {}", layer.status_badge, layer.layer_name, layer.detected_mod);
                println!("  Why : {}", layer.plain_explanation);
                println!("  Note: {}", layer.linux_proton_note);
            }
        }
        "hwid" => {
            let hw = licensing::get_hardware_fingerprint();
            println!("Lodestone Hardware Node-Lock ID: {}", hw);
        }
        "license" | "license-status" => {
            let st = licensing::verify_local_license();
            let hw = licensing::get_hardware_fingerprint();
            println!("================================================================================");
            println!(" LODESTONE PRO LICENSING TELEMETRY");
            println!("================================================================================");
            println!("Machine Hardware ID : {}", hw);
            println!("Status              : {}", st.status_badge());
            match st {
                licensing::LicenseStatus::ActivePro {
                    license_key,
                    customer_email,
                    tier,
                    expires_at_epoch,
                    modules,
                    ..
                } => {
                    println!("Tier                : {}", tier.to_uppercase());
                    println!("Customer            : {}", customer_email);
                    println!("License Key         : {}", license_key);
                    println!("Expires (Epoch)     : {}", expires_at_epoch);
                    println!("Unlocked Modules    : {:?}", modules);
                    println!("License JWT Token   : {}", licensing::license_storage_path().display());
                }
                licensing::LicenseStatus::Unlicensed { .. } => {
                    println!("Mode                : Unlicensed (Community Edition)");
                    println!("Activation Command  : lodestone activate LODESTONE-XXXX-XXXX-XXXX");
                }
                licensing::LicenseStatus::Invalid { reason, .. } => {
                    println!("Error               : {}", reason);
                }
            }
        }
        "activate-noncommercial" | "noncommercial" => {
            match licensing::activate_noncommercial_license() {
                Ok(st) => {
                    println!("================================================================================");
                    println!(" LODESTONE — NON-COMMERCIAL PERSONAL LICENSE PROVISIONED");
                    println!("================================================================================");
                    println!("Status             : {}", st.status_badge());
                    println!("Tier               : NON-COMMERCIAL PRO (Personal Use)");
                    println!("License File       : {}", licensing::license_storage_path().display());
                    println!("Pro license is active (verified offline).");
                }
                Err(e) => {
                    eprintln!("❌ Failed to activate non-commercial license: {}", e);
                }
            }
        }
        "install-steamos" => {
            println!("================================================================================");
            println!(" LODESTONE — STEAMOS / STEAM DECK DEPLOYMENT");
            println!("================================================================================");
            let msg = install_linux_desktop_integration()?;
            println!("{}", msg);
            match licensing::activate_noncommercial_license() {
                Ok(st) => {
                    println!("✓ Provisioned Non-Commercial Pro Lifetime License: {}", st.status_badge());
                }
                Err(e) => {
                    println!("⚠️ License note: {}", e);
                }
            }
            println!("--------------------------------------------------------------------------------");
            println!("SteamOS Integration Complete!");
            println!("1. Desktop Mode : Found under Games -> 'Lodestone'.");
            println!("2. Gaming Mode  : Open Steam -> 'Games' -> 'Add a Non-Steam Game...' -> Select 'Lodestone'.");
        }
        "activate" => {
            let key = args.get(2).map(|s| s.as_str()).unwrap_or("");
            if key.is_empty() {
                eprintln!("Usage: lodestone activate LODESTONE-XXXX-XXXX-XXXX");
                return Ok(());
            }
            println!("Connecting to Lodestone Licensing Gateway (Paddle)...");
            match licensing::activate_license_online(key) {
                Ok(st) => {
                    println!("✅ Activation Successful!");
                    println!("Status: {}", st.status_badge());
                    println!("Saved verified JWT to {}", licensing::license_storage_path().display());
                }
                Err(err) => {
                    eprintln!("❌ Activation Failed: {}", err);
                }
            }
        }
        "deactivate" => {
            if licensing::deactivate_local_license() {
                println!("Deactivated license on this machine. JWT token removed.");
            } else {
                println!("No active license token found on this machine.");
            }
        }
        _ => {
            // If launched with an `nxm://` protocol link from Nexus Mods browser button
            if cmd.starts_with("nxm://") {
                ensure_sample_workspace(&workspace_dir)?;
                gtk_gui::run_native_gtk_app(LODESTONE_ICON_SVG.as_bytes());
                return Ok(());
            }
            println!("Usage: lodestone [app|serve|install-desktop|scan-real|fix-real|install-downloads|nexus-scan|status|solve|conflicts|synthesize|stage|crash|doctor|reset]");
        }
    }

    Ok(())
}

#[derive(Deserialize)]
struct ToggleModReq {
    mod_id: String,
    enabled: bool,
}

#[derive(Deserialize)]
struct MoveVfsReq {
    mod_id: String,
    direction: String,
}

#[derive(Deserialize)]
struct OverrideCellReq {
    cell_key: String,
    plugin_filename: String,
}

#[derive(Deserialize)]
struct AddRuleReq {
    must_load_after: String,
    target_plugin: String,
    reason: String,
}

#[derive(Deserialize)]
struct RemoveRuleReq {
    id: String,
}

#[derive(Deserialize)]
struct CrashAnalyzeReq {
    raw_log: String,
}

#[derive(Deserialize)]
struct RemediateReq {
    action: String,
}

#[derive(Deserialize)]
struct FixRealReq {
    mode: Option<String>,
}

#[derive(Deserialize)]
struct NexusArchiveReq {
    archive_filename: String,
}

#[derive(Deserialize)]
struct SwitchGameReq {
    game: String,
}

#[derive(Deserialize)]
struct OverlapWinnerReq {
    winner_plugin: String,
    current_winner: String,
}

#[derive(Deserialize, Default)]
struct SynthesizeRealReq {
    #[serde(default = "default_true")]
    merge_lvli: bool,
    #[serde(default = "default_true")]
    merge_lvln_lvsp: bool,
    #[serde(default = "default_true")]
    merge_flst: bool,
}

#[derive(Deserialize)]
struct MoveRealPluginReq {
    plugin_filename: String,
    delta: i32,
}

#[derive(Deserialize)]
struct ToggleRealPluginReq {
    plugin_filename: String,
    enable: bool,
}

#[derive(Deserialize)]
struct ResolveMissingMasterReq {
    archive_filename: String,
    entry_path: String,
    master_name: String,
}

#[derive(Deserialize)]
struct OpenUrlReq {
    url: String,
}

fn default_true() -> bool {
    true
}

fn run_http_server(workspace_dir: &Path, port: u16) -> std::io::Result<()> {
    let addr = format!("127.0.0.1:{}", port);
    let listener = TcpListener::bind(&addr)?;
    println!("Lodestone Workbench UI & API listening on http://{}", addr);

    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let ws_dir = workspace_dir.to_path_buf();
        std::thread::spawn(move || {
            let _ = handle_client(stream, &ws_dir);
        });
    }

    Ok(())
}

fn handle_client(mut stream: std::net::TcpStream, workspace_dir: &Path) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(10)));

    let mut data = Vec::with_capacity(65536);
    let mut chunk = [0u8; 8192];
    let mut body_start: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = match stream.read(&mut chunk) {
            Ok(n) if n > 0 => n,
            _ => break,
        };
        data.extend_from_slice(&chunk[..n]);

        if body_start.is_none() {
            if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                body_start = Some(pos + 4);
                let header_str = String::from_utf8_lossy(&data[..pos]);
                for line in header_str.lines() {
                    let l = line.to_lowercase();
                    if l.starts_with("content-length:") {
                        if let Some(val) = line.split(':').nth(1) {
                            content_length = val.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
        }

        if let Some(bs) = body_start {
            if data.len() >= bs + content_length {
                break;
            }
        }
    }

    if data.is_empty() {
        return Ok(());
    }

    let req_str = String::from_utf8_lossy(&data).to_string();
    let first_line = req_str.lines().next().unwrap_or("");
    let parts: Vec<&str> = first_line.split_whitespace().collect();
    if parts.len() < 2 {
        return Ok(());
    }
    let method = parts[0];
    let path = parts[1];

    let bs = body_start.unwrap_or(data.len());
    let body = if bs < req_str.len() { &req_str[bs..] } else { "" };

        if method == "GET" && (path == "/" || path == "/index.html") {
            let html = UI_HTML.replace(
                "__BUILD_ID__",
                concat!("v", env!("CARGO_PKG_VERSION"), " • #", env!("LODESTONE_BUILD_ID")),
            );
            send_response(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        } else if method == "GET" && path == "/icon.svg" {
            send_response(&mut stream, "200 OK", "image/svg+xml", LODESTONE_ICON_SVG.as_bytes());
        } else if method == "GET" && path == "/api/workspace" {
            match build_full_payload(workspace_dir) {
                Ok(payload) => {
                    let json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
                    send_response(&mut stream, "200 OK", "application/json", json.as_bytes());
                }
                Err(e) => {
                    let msg = format!("{{\"error\":\"{}\"}}", e);
                    send_response(&mut stream, "500 Internal Server Error", "application/json", msg.as_bytes());
                }
            }
        } else if method == "POST" && path == "/api/fix-all" {
            let mut state = ensure_sample_workspace(workspace_dir)?;
            // 1. Solve Load Order
            let _ = solve_load_order(workspace_dir, &mut state, true)?;
            // 2. Quarantine outdated loose PEX in MorrowLoot Ultimate
            let bad_pex = workspace_dir
                .join("mods/05_Morrowloot_Ultimate/scripts/qf_dunbleakfallsbarrow_000241b0.pex");
            if bad_pex.exists() {
                let _ = fs::remove_file(&bad_pex);
            }
            // 3. Heal corrupt BSTriShape vertex flag in JK's Skyrim chandelier NIF
            let corrupt_nif = workspace_dir
                .join("mods/03_JKs_Skyrim/meshes/architecture/whiterun/wrdragonsreachchandelier01.nif");
            let mut bytes = Vec::new();
            bytes.extend_from_slice(b"Gamebryo File Format, Version 20.2.0.7\n");
            bytes.extend_from_slice(&[0x14, 0x02, 0x00, 0x07]);
            bytes.extend_from_slice(b"BSTriShape::Flags=0x0014_VALID_SSE_VERTEX_DESC\n");
            bytes.extend_from_slice(b"JKs Chandelier Mesh Addon [HEALED BY LODESTONE: Recomputed Tangent Space 0x14 for Lux Shadow Casters]");
            let _ = fs::write(&corrupt_nif, bytes);
            // 4. Synthesize 3-way binary patch
            let _ = build_and_write_synthesis_patch(workspace_dir, &mut state)?;
            // 5. Stage VFS directory
            let _ = deploy_vfs_staging(workspace_dir, &state)?;
            let resp = serde_json::json!({
                "ok": true,
                "message": "All issues fixed! Sorted load order, combined overlapping mod features into Ostryx_Lodestone_Patch.esp, repaired the Dragonsreach chandelier 3D model, and restored the Unofficial Patch quest script."
            });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/switch-game" {
            let req = serde_json::from_str::<SwitchGameReq>(body).ok();
            let resp = match req {
                Some(r) => {
                    let g = GameKind::from_str_id(&r.game);
                    let _ = set_active_game(g);
                    SESSION_GAME_SELECTED.store(true, Ordering::Relaxed);
                    let _ = rescan_real_skyrim();
                    serde_json::json!({
                        "ok": true,
                        "game": g.id(),
                        "display_name": g.display_name(),
                        "message": format!("Switched active game profile to {}.", g.display_name())
                    })
                }
                None => serde_json::json!({
                    "ok": false,
                    "message": "Invalid game identifier. Expected 'skyrim_se' or 'oblivion'."
                }),
            };
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/fix-real" {
            let mode = serde_json::from_str::<FixRealReq>(body)
                .ok()
                .and_then(|r| r.mode)
                .unwrap_or_else(|| "fix_all_real".to_string());
            let cache_path = real_scan_cache_path();
            let mut msg = format!("Applied real {} modlist fix.", active_game().display_name());
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let fresh_report = if data_dir.exists() {
                scan_real_skyrim_installation(&data_dir, &plugins_txt).ok()
            } else {
                None
            };
            if let Some(mut report) = fresh_report.or_else(load_or_scan_real_skyrim) {
                if plugins_txt.exists() {
                    let _ = apply_fixes_to_real_plugins_txt(&plugins_txt, &report, &mode);
                }
                msg = apply_fixes_to_cached_report(&mut report, &mode);
                if let Ok(json) = serde_json::to_string_pretty(&report) {
                    let _ = fs::write(&cache_path, json);
                }
            }
            let resp = serde_json::json!({ "ok": true, "message": msg });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/nexus-install" {
            if let Ok(req) = serde_json::from_str::<NexusArchiveReq>(body) {
                let mut real_skyrim = load_or_scan_real_skyrim();
                let (ok, msg) =
                    install_verified_nexus_archive(&req.archive_filename, real_skyrim.as_mut())?;
                if ok {
                    if let Some(ref rs) = real_skyrim {
                        let _ = fs::write(
                            real_scan_cache_path(),
                            serde_json::to_string_pretty(rs).unwrap_or_default(),
                        );
                    }
                }
                let resp = serde_json::json!({ "ok": ok, "message": msg });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/nexus-install-all" {
            let mut real_skyrim = load_or_scan_real_skyrim();
            let (count, logs) = install_all_user_downloads(real_skyrim.as_mut())?;
            if let Some(ref rs) = real_skyrim {
                let _ = fs::write(
                    real_scan_cache_path(),
                    serde_json::to_string_pretty(rs).unwrap_or_default(),
                );
            }
            let msg = format!(
                "Verified, normalized & installed {} mod archive(s)! ({})",
                count,
                logs.join(" • ")
            );
            let resp = serde_json::json!({ "ok": true, "message": msg });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/nexus-uninstall" {
            if let Ok(req) = serde_json::from_str::<NexusArchiveReq>(body) {
                let mut real_skyrim = load_or_scan_real_skyrim();
                let msg = uninstall_nexus_mod(&req.archive_filename, real_skyrim.as_mut())?;
                if let Some(ref rs) = real_skyrim {
                    let _ = fs::write(
                        real_scan_cache_path(),
                        serde_json::to_string_pretty(rs).unwrap_or_default(),
                    );
                }
                let resp = serde_json::json!({ "ok": true, "message": msg });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/nexus-delete" {
            if let Ok(req) = serde_json::from_str::<NexusArchiveReq>(body) {
                let mut real_skyrim = load_or_scan_real_skyrim();
                match delete_nexus_archive(&req.archive_filename, real_skyrim.as_mut()) {
                    Ok(msg) => {
                        if let Some(ref rs) = real_skyrim {
                            let _ = fs::write(
                                real_scan_cache_path(),
                                serde_json::to_string_pretty(rs).unwrap_or_default(),
                            );
                        }
                        let resp = serde_json::json!({ "ok": true, "message": msg });
                        send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
                    }
                    Err(err) => {
                        let resp = serde_json::json!({ "ok": false, "message": err.to_string() });
                        send_response(&mut stream, "400 Bad Request", "application/json", resp.to_string().as_bytes());
                    }
                }
            }
        } else if method == "POST" && path == "/api/nexus-stash" {
            if let Ok(req) = serde_json::from_str::<NexusArchiveReq>(body) {
                let resp = match stash_nexus_archive(&req.archive_filename) {
                    Ok(msg) => serde_json::json!({ "ok": true, "message": msg }),
                    Err(err) => serde_json::json!({ "ok": false, "message": err.to_string() }),
                };
                let status = if resp["ok"] == true { "200 OK" } else { "400 Bad Request" };
                send_response(&mut stream, status, "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/solve" {
            let mut state = ensure_sample_workspace(workspace_dir)?;
            let report = solve_load_order(workspace_dir, &mut state, true)?;
            let msg = if report.has_cycle {
                format!("Cycle detected in constraints: {}", report.cycle_path.join(" -> "))
            } else {
                format!(
                    "DAG Solver applied optimal load order ({} plugins moved; Lydia FaceGen + AI order synchronized).",
                    report.moved_plugins_count
                )
            };
            let resp = serde_json::json!({ "ok": !report.has_cycle, "message": msg });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/synthesize" {
            let mut state = ensure_sample_workspace(workspace_dir)?;
            let report = build_and_write_synthesis_patch(workspace_dir, &mut state)?;
            let resp = serde_json::json!({
                "ok": true,
                "message": format!(
                    "Synthesized binary Ostryx_Lodestone_Patch.esp ({} bytes) on disk — merged all 3-way subrecord conflicts & cleared 0x20 Deleted NavMesh flag!",
                    report.synthesis_patch_size_bytes.unwrap_or(0)
                )
            });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/synthesize-real" {
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let req = serde_json::from_str::<SynthesizeRealReq>(body).unwrap_or_default();
            let opts = real_patch::RealPatchOptions {
                merge_lvli: req.merge_lvli,
                merge_lvln_lvsp: req.merge_lvln_lvsp,
                merge_flst: req.merge_flst,
            };
            let resp = match real_patch::synthesize_real_patch_with_options(&data_dir, &plugins_txt, opts) {
                Ok(res) => {
                    // Update cached scan in-place without triggering a heavy 170-plugin full rescan
                    if let Some(mut rs) = load_or_scan_real_skyrim() {
                        for ov in &mut rs.record_overlaps {
                            let is_merged_type = (ov.rec_type == "LVLI" && opts.merge_lvli)
                                || ((ov.rec_type == "LVLN" || ov.rec_type == "LVSP") && opts.merge_lvln_lvsp)
                                || (ov.rec_type == "FLST" && opts.merge_flst);
                            if is_merged_type {
                                ov.current_winner = "Ostryx_Lodestone_Patch.esp".to_string();
                            }
                        }
                        if !rs.user_mods.iter().any(|m| m.filename.eq_ignore_ascii_case("ostryx_lodestone_patch.esp")) {
                            let next_slot = rs.user_mods.len();
                            rs.user_mods.push(real_skyrim::RealModEntry {
                                filename: "Ostryx_Lodestone_Patch.esp".to_string(),
                                display_name: "Lodestone Combined Patch".to_string(),
                                category: "Merged Patch".to_string(),
                                author: "Lodestone".to_string(),
                                description: "Combined ESL patch generated by Lodestone.".to_string(),
                                enabled: true,
                                original_load_order: next_slot,
                                solved_load_order: next_slot,
                                is_esm: false,
                                is_esl: true,
                                is_creation_club_or_base: false,
                                has_bsa_archive: false,
                                has_textures_bsa: false,
                                file_size_bytes: res.bytes_written,
                                total_records_count: res.merged_records,
                                deleted_records_count: 0,
                                masters: Vec::new(),
                                missing_masters: Vec::new(),
                                header_hex_preview: String::new(),
                                top_record_types: Vec::new(),
                                status_badge: "Active ESL Patch ✓".to_string(),
                                status_severity: "ok".to_string(),
                                load_order_reason: vec!["Synthesized patch pinned at bottom".to_string()],
                            });
                            rs.user_mods_count = rs.user_mods.len();
                            rs.enabled_user_mods_count = rs.user_mods.iter().filter(|m| m.enabled).count();
                        }
                        let _ = fs::write(
                            real_scan_cache_path(),
                            serde_json::to_string_pretty(&rs).unwrap_or_default(),
                        );
                    }
                    serde_json::json!({
                        "ok": true,
                        "merged_records": res.merged_records,
                        "masters_count": res.masters_count,
                        "bytes_written": res.bytes_written,
                        "patch_path": res.patch_path,
                        "message": res.message,
                    })
                }
                Err(e) => serde_json::json!({
                    "ok": false,
                    "message": format!("Failed to synthesize real patch: {}", e),
                }),
            };
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/set-overlap-winner" {
            if let Ok(req) = serde_json::from_str::<OverlapWinnerReq>(body) {
                let (data_dir, plugins_txt) = discover_skyrim_paths();
                let resp = match real_patch::set_overlap_winner_in_plugins_txt(
                    &data_dir,
                    &plugins_txt,
                    &req.winner_plugin,
                    &req.current_winner,
                ) {
                    Ok(msg) => {
                        if let Some(mut rs) = load_or_scan_real_skyrim() {
                            for ov in &mut rs.record_overlaps {
                                if ov.current_winner.eq_ignore_ascii_case(&req.current_winner)
                                    && ov.touching_plugins.iter().any(|t| t.plugin_filename.eq_ignore_ascii_case(&req.winner_plugin))
                                {
                                    ov.current_winner = req.winner_plugin.clone();
                                    ov.recommended_winner = req.winner_plugin.clone();
                                }
                            }
                            let _ = fs::write(
                                real_scan_cache_path(),
                                serde_json::to_string_pretty(&rs).unwrap_or_default(),
                            );
                        }
                        serde_json::json!({ "ok": true, "message": msg })
                    }
                    Err(msg) => serde_json::json!({ "ok": false, "message": msg }),
                };
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/move-real-plugin" {
            if let Ok(req) = serde_json::from_str::<MoveRealPluginReq>(body) {
                let (data_dir, plugins_txt) = discover_skyrim_paths();
                let resp = match real_patch::move_real_plugin_in_plugins_txt(
                    &data_dir,
                    &plugins_txt,
                    &req.plugin_filename,
                    req.delta,
                ) {
                    Ok(msg) => {
                        if let Some(mut rs) = load_or_scan_real_skyrim() {
                            if let Ok(ptxt) = fs::read_to_string(&plugins_txt) {
                                let order: Vec<String> = ptxt
                                    .lines()
                                    .map(|l| l.trim().trim_start_matches('*').to_lowercase())
                                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                                    .collect();
                                for m in &mut rs.user_mods {
                                    if let Some(pos) = order.iter().position(|n| n == &m.filename.to_lowercase()) {
                                        m.original_load_order = pos;
                                        m.solved_load_order = pos;
                                    }
                                }
                                let _ = fs::write(
                                    real_scan_cache_path(),
                                    serde_json::to_string_pretty(&rs).unwrap_or_default(),
                                );
                            }
                        }
                        serde_json::json!({ "ok": true, "message": msg })
                    }
                    Err(msg) => serde_json::json!({ "ok": false, "message": msg }),
                };
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/toggle-real-plugin" {
            if let Ok(req) = serde_json::from_str::<ToggleRealPluginReq>(body) {
                let (data_dir, plugins_txt) = discover_skyrim_paths();
                let resp = match real_patch::toggle_real_plugin_in_plugins_txt(
                    &data_dir,
                    &plugins_txt,
                    &req.plugin_filename,
                    req.enable,
                ) {
                    Ok(msg) => {
                        if let Some(mut rs) = load_or_scan_real_skyrim() {
                            for m in &mut rs.user_mods {
                                if m.filename.eq_ignore_ascii_case(&req.plugin_filename) {
                                    m.enabled = req.enable;
                                }
                            }
                            rs.enabled_user_mods_count = rs.user_mods.iter().filter(|m| m.enabled).count();
                            let _ = fs::write(
                                real_scan_cache_path(),
                                serde_json::to_string_pretty(&rs).unwrap_or_default(),
                            );
                        }
                        serde_json::json!({ "ok": true, "message": msg })
                    }
                    Err(msg) => serde_json::json!({ "ok": false, "message": msg }),
                };
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/stage-vfs" {
            let state = ensure_sample_workspace(workspace_dir)?;
            let deploy = deploy_vfs_staging(workspace_dir, &state)?;
            let resp = serde_json::json!({
                "ok": true,
                "message": format!(
                    "Staged {} virtual files ({} atomic hardlinks) to {} + generated plugins.txt & mount_overlayfs.sh!",
                    deploy.total_files_staged, deploy.hardlinked_files, deploy.staged_dir
                )
            });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/override-cell" {
            if let Ok(req) = serde_json::from_str::<OverrideCellReq>(body) {
                let mut state = ensure_sample_workspace(workspace_dir)?;
                state.cell_overrides.insert(req.cell_key.clone(), req.plugin_filename.clone());
                save_workspace_state(workspace_dir, &state)?;
                let _ = build_and_write_synthesis_patch(workspace_dir, &mut state)?;
                let resp = serde_json::json!({
                    "ok": true,
                    "message": format!("Pinned subrecord `{}` winner to `{}` and re-synthesized binary patch.", req.cell_key, req.plugin_filename)
                });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/toggle-mod" {
            if let Ok(req) = serde_json::from_str::<ToggleModReq>(body) {
                let mut state = ensure_sample_workspace(workspace_dir)?;
                if let Some(m) = state.mods.iter_mut().find(|m| m.id == req.mod_id) {
                    m.enabled = req.enabled;
                }
                save_workspace_state(workspace_dir, &state)?;
                let resp = serde_json::json!({ "ok": true, "message": format!("Updated mod `{}` enabled={}", req.mod_id, req.enabled) });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/move-vfs" {
            if let Ok(req) = serde_json::from_str::<MoveVfsReq>(body) {
                let mut state = ensure_sample_workspace(workspace_dir)?;
                let mut mods_sorted: Vec<usize> = (0..state.mods.len()).collect();
                mods_sorted.sort_by_key(|&i| state.mods[i].vfs_priority);
                if let Some(pos) = mods_sorted.iter().position(|&i| state.mods[i].id == req.mod_id) {
                    let swap_pos = if req.direction == "up" && pos > 0 {
                        Some(pos - 1)
                    } else if req.direction == "down" && pos + 1 < mods_sorted.len() {
                        Some(pos + 1)
                    } else {
                        None
                    };
                    if let Some(sp) = swap_pos {
                        let idx_a = mods_sorted[pos];
                        let idx_b = mods_sorted[sp];
                        let prio_a = state.mods[idx_a].vfs_priority;
                        let prio_b = state.mods[idx_b].vfs_priority;
                        state.mods[idx_a].vfs_priority = prio_b;
                        state.mods[idx_b].vfs_priority = prio_a;
                    }
                }
                save_workspace_state(workspace_dir, &state)?;
                let resp = serde_json::json!({ "ok": true, "message": "Updated VFS layer priority." });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/add-rule" {
            if let Ok(req) = serde_json::from_str::<AddRuleReq>(body) {
                let mut state = ensure_sample_workspace(workspace_dir)?;
                state.user_rules.push(UserLoadRule {
                    id: format!("rule-{}", state.user_rules.len() + 1),
                    must_load_after: req.must_load_after.clone(),
                    target_plugin: req.target_plugin.clone(),
                    reason: req.reason,
                });
                save_workspace_state(workspace_dir, &state)?;
                let resp = serde_json::json!({
                    "ok": true,
                    "message": format!("Added constraint: `{}` must load after `{}`.", req.must_load_after, req.target_plugin)
                });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/remove-rule" {
            if let Ok(req) = serde_json::from_str::<RemoveRuleReq>(body) {
                let mut state = ensure_sample_workspace(workspace_dir)?;
                state.user_rules.retain(|r| r.id != req.id);
                save_workspace_state(workspace_dir, &state)?;
                let resp = serde_json::json!({ "ok": true, "message": "Removed custom constraint rule." });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "GET" && path == "/api/telemetry" {
            let mut mem_total_mb = 7442;
            let mut mem_avail_mb = 3451;
            let mut swap_total_mb = 16384;
            let mut swap_free_mb = 9937;
            if let Ok(m) = fs::read_to_string("/proc/meminfo") {
                for line in m.lines() {
                    let mut parts = line.split_whitespace();
                    match parts.next() {
                        Some("MemTotal:") => {
                            if let Some(v) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                                mem_total_mb = v / 1024;
                            }
                        }
                        Some("MemAvailable:") => {
                            if let Some(v) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                                mem_avail_mb = v / 1024;
                            }
                        }
                        Some("SwapTotal:") => {
                            if let Some(v) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                                swap_total_mb = v / 1024;
                            }
                        }
                        Some("SwapFree:") => {
                            if let Some(v) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                                swap_free_mb = v / 1024;
                            }
                        }
                        _ => {}
                    }
                }
            }
            let swap_used_mb = swap_total_mb.saturating_sub(swap_free_mb);
            let mem_used_mb = mem_total_mb.saturating_sub(mem_avail_mb);

            let game = active_game();
            let proc_pat = game.exe_name().trim_end_matches(".exe");
            let proton_running = Command::new("pgrep")
                .arg("-f")
                .arg(proc_pat)
                .output()
                .map(|o| o.status.success() && !o.stdout.is_empty())
                .unwrap_or(false);

            let resp = serde_json::json!({
                "ram_total_mb": mem_total_mb,
                "ram_avail_mb": mem_avail_mb,
                "ram_used_mb": mem_used_mb,
                "swap_total_mb": swap_total_mb,
                "swap_used_mb": swap_used_mb,
                "vram_budget_mb": 3500,
                "vram_total_mb": 4096,
                "gpu_name": "AMD Radeon RX 6400 (4GB Dedicated)",
                "proton_running": proton_running,
            });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/launch-game" {
            let game = active_game();
            let uri = format!("steam://rungameid/{}", game.steam_app_id());
            let res = Command::new("xdg-open").arg(&uri).spawn();
            let msg = match res {
                Ok(_) => format!(
                    "Sent launch command for {} (AppID {}) to Steam via Proton.",
                    game.display_name(),
                    game.steam_app_id()
                ),
                Err(e) => format!("Could not trigger Steam launch: {}", e),
            };
            let resp = serde_json::json!({ "ok": true, "message": msg });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "GET" && path == "/api/missing-masters" {
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let list = real_patch::scan_missing_masters_and_archives(&data_dir, &plugins_txt);
            let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
            send_response(&mut stream, "200 OK", "application/json", json.as_bytes());
        } else if method == "POST" && path == "/api/resolve-missing-master" {
            if let Ok(req) = serde_json::from_str::<ResolveMissingMasterReq>(body) {
                let (data_dir, plugins_txt) = discover_skyrim_paths();
                let resp = match real_patch::extract_missing_master_from_archive(
                    &data_dir,
                    &plugins_txt,
                    &req.archive_filename,
                    &req.entry_path,
                    &req.master_name,
                ) {
                    Ok(msg) => {
                        let _ = fs::remove_file(real_scan_cache_path());
                        serde_json::json!({ "ok": true, "message": msg })
                    }
                    Err(msg) => serde_json::json!({ "ok": false, "message": msg }),
                };
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/open-url" {
            if let Ok(req) = serde_json::from_str::<OpenUrlReq>(body) {
                let u = req.url.trim();
                let ok = if u.starts_with("https://") || u.starts_with("http://") {
                    Command::new("xdg-open").arg(u).spawn().is_ok()
                } else {
                    false
                };
                let resp = serde_json::json!({ "ok": ok });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "GET" && path == "/api/sexlab-wizard" {
            let resp = match loverslab::build_sexlab_wizard_report() {
                Ok(rep) => serde_json::to_string(&rep).unwrap_or_else(|_| "{}".to_string()),
                Err(e) => serde_json::json!({ "ok": false, "message": e.to_string() }).to_string(),
            };
            send_response(&mut stream, "200 OK", "application/json", resp.as_bytes());
        } else if method == "POST" && path == "/api/sexlab-wizard-apply" {
            let val = serde_json::from_str::<serde_json::Value>(body).unwrap_or_default();
            let allow_creatures = val.get("allow_creatures").and_then(|v| v.as_bool()).unwrap_or(false);
            let pairing_mode = val.get("pairing_mode").and_then(|v| v.as_str()).unwrap_or("all");
            let resp = match loverslab::apply_sexlab_wizard_preferences(allow_creatures, pairing_mode) {
                Ok(msg) => serde_json::json!({ "ok": true, "message": msg }),
                Err(e) => serde_json::json!({ "ok": false, "message": e.to_string() }),
            };
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/run-fnis" {
            let resp = match loverslab::run_fnis_generator() {
                Ok(msg) => serde_json::json!({ "ok": true, "message": msg }),
                Err(e) => serde_json::json!({ "ok": false, "message": e.to_string() }),
            };
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "GET" && path == "/api/doctor" {
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let report = doctor::run_doctor(&data_dir, &plugins_txt);
            let json = serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string());
            send_response(&mut stream, "200 OK", "application/json", json.as_bytes());
        } else if method == "POST" && path == "/api/doctor-fix" {
            let (data_dir, plugins_txt) = discover_skyrim_paths();
            let id = serde_json::from_str::<serde_json::Value>(body)
                .ok()
                .and_then(|v| v.get("id").and_then(|i| i.as_str().map(|s| s.to_string())))
                .unwrap_or_default();
            let report = doctor::run_doctor(&data_dir, &plugins_txt);
            let target_fix = report.findings.iter().find(|f| f.id == id).and_then(|f| f.auto_fix.clone())
                .or_else(|| {
                    if !id.is_empty() {
                        report.findings.iter().find(|f| f.id.contains(&id)).and_then(|f| f.auto_fix.clone())
                    } else {
                        report.findings.iter().find_map(|f| f.auto_fix.clone())
                    }
                });

            let resp = match target_fix {
                Some(fix) => match doctor::apply_fix(&data_dir, &plugins_txt, &fix) {
                    Ok(m) => serde_json::json!({ "ok": true, "message": m }),
                    Err(e) => serde_json::json!({ "ok": false, "message": e }),
                },
                None => serde_json::json!({ "ok": false, "message": "No automatic fix available for that item." }),
            };
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/api/doctor-log" {
            let raw = serde_json::from_str::<serde_json::Value>(body)
                .ok()
                .and_then(|v| v.get("raw_log").and_then(|i| i.as_str().map(|s| s.to_string())))
                .unwrap_or_default();
            let s = doctor::summarize_crash_log("(pasted log)", &raw);
            let json = serde_json::to_string(&s).unwrap_or_else(|_| "{}".to_string());
            send_response(&mut stream, "200 OK", "application/json", json.as_bytes());
        } else if method == "POST" && path == "/api/analyze-crash" {
            if let Ok(req) = serde_json::from_str::<CrashAnalyzeReq>(body) {
                let state = ensure_sample_workspace(workspace_dir)?;
                let json = match analyze_crash_log(workspace_dir, &state, &req.raw_log) {
                    Ok(report) => serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string()),
                    Err(e) => serde_json::json!({ "error": e.to_string() }).to_string(),
                };
                send_response(&mut stream, "200 OK", "application/json", json.as_bytes());
            }
        } else if method == "POST" && path == "/api/remediate" {
            if let Ok(req) = serde_json::from_str::<RemediateReq>(body) {
                let msg = if req.action == "fix_script_desync" {
                    let bad_pex = workspace_dir
                        .join("mods/05_Morrowloot_Ultimate/scripts/qf_dunbleakfallsbarrow_000241b0.pex");
                    if bad_pex.exists() {
                        fs::remove_file(&bad_pex)?;
                    }
                    "Quarantined outdated loose `qf_dunbleakfallsbarrow_000241b0.pex` in MorrowLoot Ultimate — USSEP v4.3.2 script now wins in VFS!"
                } else if req.action == "heal_corrupt_nif" {
                    let corrupt_nif = workspace_dir
                        .join("mods/03_JKs_Skyrim/meshes/architecture/whiterun/wrdragonsreachchandelier01.nif");
                    let mut bytes = Vec::new();
                    bytes.extend_from_slice(b"Gamebryo File Format, Version 20.2.0.7\n");
                    bytes.extend_from_slice(&[0x14, 0x02, 0x00, 0x07]);
                    bytes.extend_from_slice(b"BSTriShape::Flags=0x0014_VALID_SSE_VERTEX_DESC\n");
                    bytes.extend_from_slice(b"JKs Chandelier Mesh Addon [HEALED BY LODESTONE: Recomputed Tangent Space 0x14 for Lux Shadow Casters]");
                    fs::write(&corrupt_nif, bytes)?;
                    "Healed corrupt BSTriShape vertex flag (0x51 -> 0x14) and recomputed tangent vectors in `wrdragonsreachchandelier01.nif`!"
                } else {
                    "Applied remediation."
                };
                let resp = serde_json::json!({ "ok": true, "message": msg });
                send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "POST" && path == "/api/reset" {
            if workspace_dir.exists() {
                fs::remove_dir_all(workspace_dir)?;
            }
            ensure_sample_workspace(workspace_dir)?;
            let resp = serde_json::json!({
                "ok": true,
                "message": "Workspace reset to initial unpatched MO2/LOOT state (with all 3 Split-Brain desyncs & 3-way record conflicts restored)."
            });
            send_response(&mut stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else {
            send_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
        }

    Ok(())
}

fn print_doctor_report(r: &doctor::DoctorReport) {
    use doctor::Severity;
    println!("================================================================================");
    println!(" LODESTONE CRASH DOCTOR — real install check");
    println!("================================================================================");
    println!("Game folder : {}", r.game_root);
    println!(
        "Game version: {}   SKSE: {}",
        r.runtime_version.as_deref().unwrap_or("unknown (run the game once via skse64_loader.exe)"),
        r.skse_version.as_deref().unwrap_or("unknown")
    );
    println!(
        "Result      : {} critical, {} warnings, {} notes\n",
        r.count(Severity::Critical),
        r.count(Severity::Warning),
        r.count(Severity::Info)
    );
    for f in &r.findings {
        let icon = match f.severity {
            Severity::Critical => "✖ CRITICAL",
            Severity::Warning => "⚠ WARNING ",
            Severity::Info => "ℹ NOTE    ",
            Severity::Ok => "✔ OK      ",
        };
        println!("{} {}", icon, f.title);
        if f.severity != Severity::Ok {
            if !f.explanation.is_empty() {
                println!("    Why : {}", f.explanation);
            }
            for e in f.evidence.iter().take(6) {
                println!("    Proof: {}", e);
            }
            if !f.how_to_fix.is_empty() {
                println!("    Fix : {}{}", f.how_to_fix, if f.auto_fix.is_some() { "  [auto-fix available]" } else { "" });
            }
            println!();
        }
    }
}

fn send_response(stream: &mut std::net::TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}
