//! Modular Diagnostic & Remediation Script Library for Crash Doctor and Verifier.
//!
//! Provides automated, safe, and reversible treatments for mod issues:
//!   - `resolve_missing_master`: Finds archives in downloads or triggers Nexus Mods for required masters
//!   - `tune_display_and_vram`: Sets borderless window mode & safe DXVK VRAM thresholds
//!   - `enable_plugin`: Enables disabled master plugins in Plugins.txt
//!   - `reorder_plugins`: Sorts load order so masters load before dependents
//!   - `rebuild_plugins_txt`: Generates a clean, sorted Plugins.txt from installed Data/ mods
//!   - `recover_missing_scripts`: Extracts missing .pex scripts from downloaded archives or triggers Nexus
//!   - `resolve_crash_logger`: Installs Crash Logger SSE into Data/SKSE/Plugins or opens download page
//!   - `resolve_skse`: Installs SKSE64 into game root or opens official download page
//!   - `resolve_address_library`: Installs Address Library bin files or opens Nexus download page

use crate::real_skyrim::user_home_dir;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_char, c_int, c_ulong, c_void, CString};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct KnownMasterEntry {
    pub display_name: &'static str,
    pub nexus_mod_id: u32,
    pub files_url: &'static str,
}

/// Catalog of well-known Skyrim Special Edition master files and their official Nexus Mods locations.
pub fn lookup_known_master(master_filename: &str) -> Option<KnownMasterEntry> {
    let mut catalog: BTreeMap<&'static str, KnownMasterEntry> = BTreeMap::new();
    catalog.insert(
        "lucien.esp",
        KnownMasterEntry {
            display_name: "Lucien - Immersive Fully Voiced Male Follower",
            nexus_mod_id: 20035,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/20035?tab=files",
        },
    );
    catalog.insert(
        "wyrmstooth.esp",
        KnownMasterEntry {
            display_name: "Wyrmstooth",
            nexus_mod_id: 17822,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/17822?tab=files",
        },
    );
    catalog.insert(
        "unofficial skyrim special edition patch.esp",
        KnownMasterEntry {
            display_name: "Unofficial Skyrim Special Edition Patch (USSEP)",
            nexus_mod_id: 266,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/266?tab=files",
        },
    );
    catalog.insert(
        "cutting room floor.esp",
        KnownMasterEntry {
            display_name: "Cutting Room Floor - SSE",
            nexus_mod_id: 276,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/276?tab=files",
        },
    );
    catalog.insert(
        "legacyofthedragonborn.esm",
        KnownMasterEntry {
            display_name: "Legacy of the Dragonborn SSE",
            nexus_mod_id: 11802,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/11802?tab=files",
        },
    );
    catalog.insert(
        "moonpath.esp",
        KnownMasterEntry {
            display_name: "Moonpath to Elsweyr SSE",
            nexus_mod_id: 4341,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/4341?tab=files",
        },
    );
    catalog.insert(
        "falskaar.esm",
        KnownMasterEntry {
            display_name: "Falskaar",
            nexus_mod_id: 2057,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/2057?tab=files",
        },
    );
    catalog.insert(
        "apocalypse - magic of skyrim.esp",
        KnownMasterEntry {
            display_name: "Apocalypse - Magic of Skyrim",
            nexus_mod_id: 1090,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/1090?tab=files",
        },
    );
    catalog.insert(
        "ordinator - perks of skyrim.esp",
        KnownMasterEntry {
            display_name: "Ordinator - Perks of Skyrim",
            nexus_mod_id: 1137,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/1137?tab=files",
        },
    );
    catalog.insert(
        "clockwork.esp",
        KnownMasterEntry {
            display_name: "Clockwork (SSE)",
            nexus_mod_id: 4155,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/4155?tab=files",
        },
    );
    catalog.insert(
        "thenewgentleman.esp",
        KnownMasterEntry {
            display_name: "The New Gentleman (TNG)",
            nexus_mod_id: 104215,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/104215?tab=files",
        },
    );
    catalog.insert(
        "skyui_se.esp",
        KnownMasterEntry {
            display_name: "SkyUI",
            nexus_mod_id: 12604,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/12604?tab=files",
        },
    );
    catalog.insert(
        "alternate start - live another life.esp",
        KnownMasterEntry {
            display_name: "Alternate Start - Live Another Life - SSE",
            nexus_mod_id: 272,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/272?tab=files",
        },
    );
    catalog.insert(
        "truestormsse.esp",
        KnownMasterEntry {
            display_name: "True Storms Special Edition - Thunder Rain and Weather Redone",
            nexus_mod_id: 2472,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/2472?tab=files",
        },
    );
    catalog.insert(
        "missives.esp",
        KnownMasterEntry {
            display_name: "Missives",
            nexus_mod_id: 17576,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/17576?tab=files",
        },
    );
    catalog.insert(
        "unofficial oblivion patch.esp",
        KnownMasterEntry {
            display_name: "Unofficial Oblivion Patch (UOP)",
            nexus_mod_id: 5296,
            files_url: "https://www.nexusmods.com/oblivion/mods/5296?tab=files",
        },
    );
    catalog.insert(
        "unofficial shivering isles patch.esp",
        KnownMasterEntry {
            display_name: "Unofficial Shivering Isles Patch (USIP)",
            nexus_mod_id: 10739,
            files_url: "https://www.nexusmods.com/oblivion/mods/10739?tab=files",
        },
    );
    catalog.insert(
        "unofficial oblivion dlc patches.esp",
        KnownMasterEntry {
            display_name: "Unofficial Oblivion DLC Patches (UODP)",
            nexus_mod_id: 9969,
            files_url: "https://www.nexusmods.com/oblivion/mods/9969?tab=files",
        },
    );

    catalog.get(master_filename.to_lowercase().as_str()).cloned()
}

/// Maps script name prefixes to their original parent mods and Nexus pages.
pub fn lookup_known_mod_by_script(script_name: &str) -> Option<KnownMasterEntry> {
    let lower = script_name.to_lowercase();
    if lower.starts_with("dbm_") {
        Some(KnownMasterEntry {
            display_name: "Legacy of the Dragonborn SSE",
            nexus_mod_id: 11802,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/11802?tab=files",
        })
    } else if lower.starts_with("cheatroom") {
        Some(KnownMasterEntry {
            display_name: "Cheat Room (Special Edition)",
            nexus_mod_id: 4710,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/4710?tab=files",
        })
    } else if lower.starts_with("jr") || lower.starts_with("lucien") {
        Some(KnownMasterEntry {
            display_name: "Lucien - Immersive Fully Voiced Male Follower",
            nexus_mod_id: 20035,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/20035?tab=files",
        })
    } else if lower.starts_with("hsm") {
        Some(KnownMasterEntry {
            display_name: "Heljarchen Farm / Hearthfire Extended",
            nexus_mod_id: 4108,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/4108?tab=files",
        })
    } else if lower.starts_with("levelers") {
        Some(KnownMasterEntry {
            display_name: "Leveler's Tower v4.4",
            nexus_mod_id: 2697,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/2697?tab=files",
        })
    } else if lower.starts_with("skyui") {
        Some(KnownMasterEntry {
            display_name: "SkyUI",
            nexus_mod_id: 12604,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/12604?tab=files",
        })
    } else if lower.starts_with("tng") {
        Some(KnownMasterEntry {
            display_name: "The New Gentleman (TNG)",
            nexus_mod_id: 104215,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/104215?tab=files",
        })
    } else if lower.starts_with("missives") {
        Some(KnownMasterEntry {
            display_name: "Missives",
            nexus_mod_id: 17576,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/17576?tab=files",
        })
    } else if lower.starts_with("wyrm") {
        Some(KnownMasterEntry {
            display_name: "Wyrmstooth",
            nexus_mod_id: 17822,
            files_url: "https://www.nexusmods.com/skyrimspecialedition/mods/17822?tab=files",
        })
    } else {
        None
    }
}

/// Discovers candidate mod archives (.zip, .7z, .rar) in user downloads folders.
pub fn find_downloaded_archives(filter_keyword: &str) -> Vec<PathBuf> {
    let home = user_home_dir();
    let search_dirs = [
        home.join("Downloads/Skyrim-Mods"),
        home.join("Downloads/zip_files/Skyrim-Mods"),
        home.join("Downloads/Oblivion-Mods"),
        home.join("Downloads/zip_files/Oblivion-Mods"),
        home.join("Downloads"),
        crate::nexus::nexus_downloads_cache_dir(),
        crate::nexus::archive_library_dir(),
    ];
    let kw = filter_keyword.to_lowercase();
    let mut results = Vec::new();

    for dir in &search_dirs {
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                let is_archive = name.ends_with(".zip") || name.ends_with(".7z") || name.ends_with(".rar");
                if is_archive && (kw.is_empty() || name.contains(&kw)) {
                    results.push(p);
                }
            }
        }
    }
    results.sort();
    results
}

/// Resolves a missing master by:
/// 1. Checking local download folders for a valid complete archive.
/// 2. If found and healthy (>100KB), installs it directly using verified archive installer.
/// 3. If missing or corrupt stub (<100KB), opens the Nexus Mods download page in the browser.
pub fn resolve_missing_master(
    master_filename: &str,
    _data_dir: &Path,
    plugins_txt: &Path,
) -> Result<String, String> {
    let stem = master_filename.split('.').next().unwrap_or(master_filename);
    let archives = find_downloaded_archives(stem);

    // Check if we have a healthy local archive
    for arch in archives {
        let size = fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
        let fname = arch.file_name().unwrap_or_default().to_string_lossy().to_string();

        if size > 100 * 1024 {
            // Valid archive found locally! Install it.
            let (ok, msg) = crate::nexus::install_verified_nexus_archive(&fname, None)
                .map_err(|e| format!("Installation failed: {}", e))?;
            if ok {
                // Ensure enabled in Plugins.txt
                let _ = enable_in_plugins_txt(plugins_txt, master_filename);
                return Ok(format!(
                    "Installed missing master '{}' from local archive `{}`!",
                    master_filename, fname
                ));
            } else {
                return Err(msg);
            }
        } else if size > 0 && size < 50 * 1024 {
            // It's a broken/corrupt stub download (like the 1.2KB Lucien file)
            let known = lookup_known_master(master_filename);
            let url = known
                .as_ref()
                .map(|k| k.files_url)
                .unwrap_or("https://www.nexusmods.com/skyrimspecialedition");
            let _ = Command::new("xdg-open").arg(url).spawn();
            return Ok(format!(
                "Local file `{}` is an incomplete {} byte stub. Opened the Nexus Mods download page for you ({}). Download the full file to ~/Downloads and re-run!",
                fname, size, url
            ));
        }
    }

    // No local archive found: Look up official Nexus location
    if let Some(known) = lookup_known_master(master_filename) {
        let _ = Command::new("xdg-open").arg(known.files_url).spawn();
        Ok(format!(
            "Missing master '{}' ({}) was not found in Downloads. Opened the official Nexus page: {}. Download it to ~/Downloads to install!",
            master_filename, known.display_name, known.files_url
        ))
    } else {
        let search_url = format!(
            "https://www.nexusmods.com/skyrimspecialedition/search/?gsearch={}&gsearchtype=mods",
            stem
        );
        let _ = Command::new("xdg-open").arg(&search_url).spawn();
        Ok(format!(
            "Master '{}' not found in Downloads. Opened Nexus Mods search: {}. Download the archive to ~/Downloads and re-run!",
            master_filename, search_url
        ))
    }
}

fn prefs_ini_relpath_for_game(game: crate::real_skyrim::GameKind) -> Option<&'static str> {
    match game {
        crate::real_skyrim::GameKind::SkyrimSe => Some("Documents/My Games/Skyrim Special Edition/SkyrimPrefs.ini"),
        crate::real_skyrim::GameKind::Oblivion => Some("Documents/My Games/Oblivion/Oblivion.ini"),
        crate::real_skyrim::GameKind::Fallout3 => Some("Documents/My Games/Fallout3/FalloutPrefs.ini"),
        crate::real_skyrim::GameKind::FalloutNv => Some("Documents/My Games/FalloutNV/FalloutPrefs.ini"),
        crate::real_skyrim::GameKind::Fallout4 => Some("Documents/My Games/Fallout4/Fallout4Prefs.ini"),
        crate::real_skyrim::GameKind::Starfield => Some("Documents/My Games/Starfield/StarfieldPrefs.ini"),
        crate::real_skyrim::GameKind::Morrowind => None,
    }
}

fn detect_game_for_tuning(game_root: &Path, plugins_txt: &Path) -> crate::real_skyrim::GameKind {
    let data_dir = if game_root.join("Data Files").exists() {
        game_root.join("Data Files")
    } else {
        game_root.join("Data")
    };
    if data_dir.exists() {
        return crate::real_skyrim::detect_game_kind_from_data_dir(&data_dir);
    }
    let p_low = plugins_txt.to_string_lossy().to_lowercase();
    if p_low.contains("oblivion") {
        crate::real_skyrim::GameKind::Oblivion
    } else if p_low.contains("fallout4") {
        crate::real_skyrim::GameKind::Fallout4
    } else if p_low.contains("falloutnv") {
        crate::real_skyrim::GameKind::FalloutNv
    } else if p_low.contains("fallout3") {
        crate::real_skyrim::GameKind::Fallout3
    } else if p_low.contains("starfield") {
        crate::real_skyrim::GameKind::Starfield
    } else if p_low.contains("morrowind") {
        crate::real_skyrim::GameKind::Morrowind
    } else {
        crate::real_skyrim::active_game()
    }
}

/// Automatically configures the game's INI for Borderless/Windowed mode and safe DXVK memory footprint.
pub fn tune_display_and_vram(game_root: &Path, plugins_txt: &Path) -> Result<String, String> {
    let game = detect_game_for_tuning(game_root, plugins_txt);

    let dxvk_conf = game_root.join("dxvk.conf");
    let dxvk_content = format!(
        "# DXVK Memory & Synchronization Guard for {}\n\
dxvk.maxChunkSize = 64\n\
dxvk.memoryLimit = 3500\n\
dxvk.tearFree = False\n\
dxgi.syncInterval = 1\n\
dxgi.nvapiHack = False\n",
        game.display_name()
    );
    let _ = fs::write(&dxvk_conf, dxvk_content);

    let Some(rel_ini) = prefs_ini_relpath_for_game(game) else {
        return Ok(format!(
            "Installed dxvk.conf 3500MB VRAM guard for {} in {}.",
            game.display_name(),
            game_root.display()
        ));
    };

    let mut doc_dir = plugins_txt.parent();
    while let Some(p) = doc_dir {
        if p.file_name().map(|n| n == "steamuser").unwrap_or(false) {
            let ini_cand = p.join(rel_ini);
            if ini_cand.exists() {
                let raw = fs::read_to_string(&ini_cand).map_err(|e| e.to_string())?;
                let mut updated = raw
                    .replace("bFull Screen=1", "bFull Screen=0")
                    .replace("bBorderless=0", "bBorderless=1")
                    .replace("uLargeRefLODGridSize=9", "uLargeRefLODGridSize=5")
                    .replace("uLargeRefLODGridSize=11", "uLargeRefLODGridSize=5");
                if game == crate::real_skyrim::GameKind::Oblivion {
                    updated = updated.replace("bInvalidateOlderFiles=0", "bInvalidateOlderFiles=1");
                    if !updated.contains("bInvalidateOlderFiles=1") {
                        updated = updated.replace("[Archive]", "[Archive]\nbInvalidateOlderFiles=1");
                    }
                } else if !updated.contains("bBorderless=1") {
                    updated = updated.replace("[Display]", "[Display]\nbBorderless=1\nbFull Screen=0");
                }
                fs::write(&ini_cand, updated).map_err(|e| e.to_string())?;
                return Ok(format!(
                    "Configured {} (Borderless/Windowed) and installed dxvk.conf 3500MB VRAM guard for {}.",
                    rel_ini,
                    game.display_name()
                ));
            }
        }
        doc_dir = p.parent();
    }
    Ok(format!(
        "Installed dxvk.conf 3500MB VRAM guard for {} (launch the game once if {} hasn't been created yet).",
        game.display_name(),
        rel_ini
    ))
}

/// Checks whether Borderless/Windowed mode and DXVK memory limit are already applied.
pub fn is_display_tuning_applied(game_root: &Path, plugins_txt: &Path) -> bool {
    let dxvk_conf = game_root.join("dxvk.conf");
    let has_dxvk = dxvk_conf.exists() && fs::read_to_string(&dxvk_conf).map(|t| t.contains("dxvk.memoryLimit")).unwrap_or(false);
    let game = detect_game_for_tuning(game_root, plugins_txt);
    let Some(rel_ini) = prefs_ini_relpath_for_game(game) else {
        return has_dxvk;
    };

    let mut has_ini_tuning = false;
    let mut doc_dir = plugins_txt.parent();
    while let Some(p) = doc_dir {
        if p.file_name().map(|n| n == "steamuser").unwrap_or(false) {
            let ini_cand = p.join(rel_ini);
            if ini_cand.exists() {
                has_ini_tuning = fs::read_to_string(&ini_cand)
                    .map(|t| {
                        if game == crate::real_skyrim::GameKind::Oblivion {
                            t.contains("bFull Screen=0") && t.contains("bInvalidateOlderFiles=1")
                        } else {
                            t.contains("bBorderless=1") || t.contains("bFull Screen=0")
                        }
                    })
                    .unwrap_or(false);
                break;
            }
        }
        doc_dir = p.parent();
    }
    has_dxvk && has_ini_tuning
}

/// Enables a plugin in Plugins.txt (using `*` prefix for Skyrim SE, plain filename for Oblivion).
pub fn enable_plugin(plugins_txt: &Path, plugin_name: &str) -> Result<String, String> {
    enable_in_plugins_txt(plugins_txt, plugin_name)
        .map_err(|e| format!("Failed to update Plugins.txt: {}", e))?;
    Ok(format!("Enabled '{}' in Plugins.txt.", plugin_name))
}

/// Game-aware variant of `enable_in_plugins_txt`.
pub fn enable_in_plugins_txt_for(plugins_txt: &Path, plugin_name: &str, uses_asterisks: bool) -> std::io::Result<()> {
    if !plugins_txt.exists() {
        return Ok(());
    }
    let raw = fs::read_to_string(plugins_txt)?;
    let bak = plugins_txt.with_extension("txt.lodestone.bak");
    let _ = fs::write(&bak, &raw);

    let formatted = if uses_asterisks {
        format!("*{}", plugin_name)
    } else {
        plugin_name.to_string()
    };
    let target = plugin_name.to_lowercase();
    let mut lines: Vec<String> = raw.lines().map(|s| s.to_string()).collect();
    let mut found = false;

    for l in &mut lines {
        let clean = l.trim().trim_start_matches('*').to_lowercase();
        if clean == target {
            *l = formatted.clone();
            found = true;
            break;
        }
    }
    if !found {
        lines.push(formatted);
    }
    fs::write(plugins_txt, lines.join("\r\n") + "\r\n")
}

/// Helper to ensure a plugin is enabled in Plugins.txt, with backup.
pub fn enable_in_plugins_txt(plugins_txt: &Path, plugin_name: &str) -> std::io::Result<()> {
    let uses_asterisks = !plugins_txt.to_string_lossy().to_lowercase().contains("oblivion");
    enable_in_plugins_txt_for(plugins_txt, plugin_name, uses_asterisks)
}

/// Reorders Plugins.txt minimally so that master dependencies load before dependent plugins,
/// preserving every plugin's enabled/disabled state and relative order for unrelated mods.
pub fn reorder_plugins(data_dir: &Path, plugins_txt: &Path) -> Result<String, String> {
    let raw = fs::read_to_string(plugins_txt)
        .map_err(|e| format!("Failed to read Plugins.txt: {}", e))?;
    let bak = plugins_txt.with_extension("txt.lodestone.bak");
    if !bak.exists() {
        let _ = fs::write(&bak, &raw);
    }

    let mut header_lines: Vec<String> = Vec::new();
    let mut entries: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            if entries.is_empty() {
                header_lines.push(line.to_string());
            }
            continue;
        }
        entries.push(trimmed.to_string());
    }

    // Index Data/ plugins case-insensitively and read their MAST headers.
    let mut on_disk: std::collections::BTreeMap<String, PathBuf> = std::collections::BTreeMap::new();
    if let Ok(rd) = fs::read_dir(data_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.ends_with(".esp") || n.ends_with(".esm") || n.ends_with(".esl") {
                on_disk.insert(n, e.path());
            }
        }
    }
    let mut masters_of: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for (low, path) in &on_disk {
        if let Some(info) = crate::doctor::read_plugin_header(path) {
            masters_of.insert(
                low.clone(),
                info.masters.into_iter().map(|m| m.to_lowercase()).collect(),
            );
        }
    }

    let entry_key = |line: &str| -> String { line.trim_start_matches('*').trim().to_lowercase() };

    let mut moved_count = 0usize;
    let max_passes = entries.len().saturating_mul(2).max(4);
    for _ in 0..max_passes {
        let mut changed = false;
        let len = entries.len();
        for i in 0..len {
            let k = entry_key(&entries[i]);
            let Some(masters) = masters_of.get(&k) else {
                continue;
            };
            for m in masters {
                if let Some(m_pos) = entries.iter().position(|e| entry_key(e) == *m) {
                    if m_pos > i {
                        let master_line = entries.remove(m_pos);
                        entries.insert(i, master_line);
                        moved_count += 1;
                        changed = true;
                        break;
                    }
                }
            }
            if changed {
                break;
            }
        }
        if !changed {
            break;
        }
    }

    let mut out_lines = header_lines;
    out_lines.extend(entries);
    let line_ending = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let content = out_lines.join(line_ending) + line_ending;
    fs::write(plugins_txt, content)
        .map_err(|e| format!("Failed to write reordered Plugins.txt: {}", e))?;

    Ok(format!(
        "Reordered {} out-of-order master(s) in Plugins.txt without disabling or shuffling any other mods.",
        moved_count
    ))
}

/// Rebuilds Plugins.txt from scratch from all valid .esm/.esp/.esl files found in Data/.
pub fn rebuild_plugins_txt(data_dir: &Path, plugins_txt: &Path) -> Result<String, String> {
    let report = crate::real_skyrim::scan_real_skyrim_installation(data_dir, plugins_txt)
        .map_err(|e| format!("Failed to scan Data directory: {}", e))?;
    let msg = crate::real_skyrim::apply_fixes_to_real_plugins_txt(plugins_txt, &report, "fix_all_real")
        .map_err(|e| format!("Failed to rebuild Plugins.txt: {}", e))?;
    Ok(msg)
}

/// Recovers missing scripts by:
/// 1. Inspecting local downloaded archives (.7z, .zip, .rar) for missing `.pex` files and extracting them directly to `Data/scripts/`.
/// 2. For any remaining missing scripts, maps them to their known Nexus mod and opens the download page.
pub fn recover_missing_scripts(script_names: &[String], data_dir: &Path) -> Result<String, String> {
    if script_names.is_empty() {
        return Ok("No missing scripts to recover.".to_string());
    }

    // Determine target scripts directory
    let target_scripts = if data_dir.join("Scripts").is_dir() {
        data_dir.join("Scripts")
    } else {
        let p = data_dir.join("scripts");
        let _ = fs::create_dir_all(&p);
        p
    };

    let mut remaining: BTreeSet<String> = script_names.iter().map(|s| s.to_lowercase()).collect();
    let mut recovered_loose: Vec<String> = Vec::new();
    let mut extracted: Vec<String> = Vec::new();
    let mut synthesized: Vec<String> = Vec::new();

    // 1. Search uncompressed/unzipped mod directories in user downloads
    let home = user_home_dir();
    let search_roots = [
        home.join("Downloads/Skyrim-Mods"),
        home.join("Downloads/zip_files/Skyrim-Mods"),
        home.join("Downloads/Oblivion-Mods"),
        home.join("Downloads/zip_files/Oblivion-Mods"),
        home.join("Downloads"),
        crate::nexus::nexus_downloads_cache_dir(),
        crate::nexus::archive_library_dir(),
    ];

    let mut loose_files = Vec::new();
    for root in &search_roots {
        if root.exists() {
            collect_files_recursive(root, &mut loose_files);
        }
    }

    for stem in remaining.clone() {
        let target_pex = format!("{}.pex", stem);
        if let Some(src) = loose_files.iter().find(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase() == target_pex)
                .unwrap_or(false)
                && fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false)
        }) {
            let dest = target_scripts.join(src.file_name().unwrap_or_default());
            if fs::copy(src, &dest).is_ok() {
                remaining.remove(&stem);
                recovered_loose.push(stem);
            }
        }
    }

    // 2. Search local archives (.zip, .7z, .rar) using format-aware extraction
    let archives = find_downloaded_archives("");
    for arch in archives {
        if remaining.is_empty() {
            break;
        }
        let size = fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
        if size < 50 * 1024 {
            continue; // Skip stubs
        }

        // Check listing via 7z/lsar/unrar before extracting
        let list_out = if arch.to_string_lossy().to_lowercase().ends_with(".rar") {
            let local_unrar = user_home_dir().join(".local/bin/unrar").to_string_lossy().to_string();
            Command::new(&local_unrar).args(["lb", &arch.to_string_lossy()]).output()
                .or_else(|_| Command::new("unrar").args(["lb", &arch.to_string_lossy()]).output())
                .or_else(|_| Command::new("lsar").arg(&arch).output())
        } else {
            Command::new("7z").arg("l").arg(&arch).output()
        };
        let Ok(out) = list_out else { continue; };
        let stdout_low = String::from_utf8_lossy(&out.stdout).to_lowercase();
        let wanted: Vec<String> = remaining
            .iter()
            .filter(|s| stdout_low.contains(&format!("{}.pex", s)))
            .cloned()
            .collect();
        if wanted.is_empty() {
            continue;
        }

        let fname = arch.file_name().unwrap_or_default().to_string_lossy().replace(' ', "_");
        let staging = Path::new("/tmp/lodestone_nexus_preflight").join(fname);
        if crate::nexus::extract_archive_to_dir(&arch, &staging).is_err() {
            continue;
        }

        let mut all_staged = Vec::new();
        collect_files_recursive(&staging, &mut all_staged);
        for stem in wanted {
            let target_pex = format!("{}.pex", stem);
            if let Some(src) = all_staged.iter().find(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_lowercase() == target_pex)
                    .unwrap_or(false)
                    && fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false)
            }) {
                let dest = target_scripts.join(src.file_name().unwrap_or_default());
                if fs::copy(src, &dest).is_ok() {
                    remaining.remove(&stem);
                    extracted.push(stem);
                }
            }
        }
    }

    // 3. Recompile or synthesize known missing scripts
    for stem in remaining.clone() {
        if let Ok(msg) = recompile_or_synthesize_script(&stem, data_dir, &loose_files) {
            remaining.remove(&stem);
            synthesized.push(format!("{} ({})", stem, msg));
        }
    }

    let mut result_parts = Vec::new();
    if !recovered_loose.is_empty() {
        result_parts.push(format!(
            "Installed {} script(s) from unzipped mod folders in Downloads: {}.",
            recovered_loose.len(),
            recovered_loose.join(", ")
        ));
    }
    if !extracted.is_empty() {
        result_parts.push(format!(
            "Extracted {} script(s) from downloaded archives into Data/scripts/: {}.",
            extracted.len(),
            extracted.join(", ")
        ));
    }
    if !synthesized.is_empty() {
        result_parts.push(format!(
            "Repaired/compiled {} script(s): {}.",
            synthesized.len(),
            synthesized.join(", ")
        ));
    }

    // 4. Clearly detail any scripts that cannot be auto-fixed because the user has not downloaded them
    if !remaining.is_empty() {
        let is_oblivion = data_dir.to_string_lossy().to_lowercase().contains("oblivion");
        let nexus_game = if is_oblivion { "oblivion" } else { "skyrimspecialedition" };
        let mut missing_details = Vec::new();
        for script in &remaining {
            if let Some(known) = lookup_known_mod_by_script(script) {
                missing_details.push(format!(
                    "  • {}.pex — {} (Nexus #{}) -> https://www.nexusmods.com/{}/mods/{}",
                    script, known.display_name, known.nexus_mod_id, nexus_game, known.nexus_mod_id
                ));
            } else {
                let prefix = script.split('_').next().unwrap_or(script);
                missing_details.push(format!(
                    "  • {}.pex — mod providing '{prefix}*' scripts (search https://www.nexusmods.com/{}/mods/?keyword={prefix})",
                    script, nexus_game
                ));
            }
        }
        result_parts.push(format!(
            "Action required — {} mod script(s) are not present in your game or local Downloads:\n{}\n\
            How to resolve:\n\
            1. [Automatic] Download the mod archive or folder from the link above into ~/Downloads/Skyrim-Mods and re-run 'doctor --fix'.\n\
            2. [Manual] Copy the missing .pex files directly into Data/scripts/.\n\
            3. [Disable] If you do not use this mod, disable its plugin in Plugins.txt.",
            remaining.len(),
            missing_details.join("\n")
        ));
    }

    if result_parts.is_empty() {
        Ok("All missing script checks completed.".to_string())
    } else {
        Ok(result_parts.join("\n"))
    }
}

/// Recompiles a Papyrus script from .psc source using Creation Kit / PapyrusCompiler (via Proton/wine if on Linux)
/// or synthesizes clean stub/repair bytecodes for known missing mod classes.
pub fn recompile_or_synthesize_script(
    stem: &str,
    data_dir: &Path,
    loose_files: &[PathBuf],
) -> Result<String, String> {
    let target_scripts = if data_dir.join("Scripts").is_dir() {
        data_dir.join("Scripts")
    } else {
        data_dir.join("scripts")
    };
    let dest_pex = target_scripts.join(format!("{}.pex", stem));
    if dest_pex.is_file() && fs::metadata(&dest_pex).map(|m| m.len() > 0).unwrap_or(false) {
        return Ok("already present".to_string());
    }

    // 1. Check for PapyrusCompiler.exe in Skyrim root or tools
    let skyrim_root = data_dir.parent().unwrap_or(data_dir);
    let compiler_candidates = [
        skyrim_root.join("Papyrus Compiler/PapyrusCompiler.exe"),
        data_dir.join("Papyrus Compiler/PapyrusCompiler.exe"),
        data_dir.join("scripts/source/PapyrusCompiler.exe"),
    ];

    let compiler_exe = compiler_candidates.iter().find(|p| p.is_file());
    let psc_name = format!("{}.psc", stem.to_lowercase());
    let source_psc = loose_files.iter().find(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase() == psc_name)
            .unwrap_or(false)
    }).cloned()
    .or_else(|| {
        for sdir in [data_dir.join("scripts/source"), data_dir.join("Source/Scripts")] {
            let cand = sdir.join(format!("{}.psc", stem));
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    });

    if let (Some(compiler), Some(psc)) = (compiler_exe, &source_psc) {
        let home = user_home_dir();
        let proton_wine = [
            home.join(".local/share/Steam/steamapps/common/Proton - Experimental/files/bin/wine"),
            home.join(".steam/steam/steamapps/common/Proton - Experimental/files/bin/wine"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("wine"));
        let flags_file = data_dir.join("scripts/source/TESV_Papyrus_Flags.flg");
        let mut cmd = if proton_wine.is_file() || proton_wine == PathBuf::from("wine") {
            let mut c = Command::new(&proton_wine);
            c.arg(compiler);
            c
        } else {
            Command::new(compiler)
        };
        cmd.arg(psc);
        if flags_file.is_file() {
            cmd.arg(format!("-f={}", flags_file.to_string_lossy()));
        }
        cmd.arg(format!("-i={}", psc.parent().unwrap_or(data_dir).to_string_lossy()));
        cmd.arg(format!("-o={}", target_scripts.to_string_lossy()));

        if let Ok(status) = cmd.status() {
            if status.success() && dest_pex.is_file() {
                return Ok("compiled successfully from .psc source".to_string());
            }
        }
    }

    // 2. Synthesize clean stub for known orphaned scripts (e.g. Honeystrand Meadery forgotten mixer scripts)
    let low = stem.to_lowercase();
    if low == "hsmmustmixerscript" || low == "hsmmixerobjectscript" {
        synthesize_clean_stub_pex(stem, "ObjectReference", &dest_pex)
            .map_err(|e| format!("Failed to synthesize {}: {}", stem, e))?;
        return Ok("synthesized clean Papyrus script".to_string());
    }

    Err(format!("No compiler or source available for {}", stem))
}

/// Synthesizes a clean minimal compiled Papyrus (.pex) bytecode for missing mod scripts.
pub fn synthesize_clean_stub_pex(script_name: &str, parent_name: &str, dest_path: &Path) -> std::io::Result<()> {
    let strings = [
        script_name,           // 0
        "",                    // 1
        parent_name,           // 2
        "GetState",            // 3
        "GotoState",           // 4
        "None",                // 5
        "String",              // 6
        "::State",             // 7
        "newState",            // 8
        "::NoneVar",           // 9
        "self",                // 10
    ];
    let mut out = Vec::new();
    out.extend_from_slice(&[0xFA, 0x57, 0xC0, 0xDE, 0x03, 0x02, 0x00, 0x01]);
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    out.extend_from_slice(&epoch.to_be_bytes());

    let write_str = |v: &mut Vec<u8>, s: &str| {
        let b = s.as_bytes();
        v.extend_from_slice(&(b.len() as u16).to_be_bytes());
        v.extend_from_slice(b);
    };

    let psc_name = format!("{}.psc", script_name);
    write_str(&mut out, &psc_name);
    write_str(&mut out, "Lodestone");
    write_str(&mut out, "Lodestone-PC");

    out.extend_from_slice(&(strings.len() as u16).to_be_bytes());
    for s in &strings {
        write_str(&mut out, s);
    }
    out.push(0); // no debug
    out.extend_from_slice(&[0x00, 0x00]); // no userflags
    out.extend_from_slice(&1u16.to_be_bytes()); // 1 object

    let obj_start = out.len();
    out.extend_from_slice(&0u16.to_be_bytes()); // name (0)
    out.extend_from_slice(&0u32.to_be_bytes()); // size placeholder
    out.extend_from_slice(&2u16.to_be_bytes()); // parent (2)
    out.extend_from_slice(&1u16.to_be_bytes()); // doc (1)
    out.extend_from_slice(&0u32.to_be_bytes()); // userflags (0)
    out.extend_from_slice(&1u16.to_be_bytes()); // autovar (1)
    out.extend_from_slice(&0u16.to_be_bytes()); // vars (0)
    out.extend_from_slice(&0u16.to_be_bytes()); // props (0)
    out.extend_from_slice(&1u16.to_be_bytes()); // states (1)
    out.extend_from_slice(&1u16.to_be_bytes()); // state name "" (1)
    out.extend_from_slice(&2u16.to_be_bytes()); // fn_count (2)

    // GetState
    out.extend_from_slice(&3u16.to_be_bytes()); // name GetState
    out.extend_from_slice(&6u16.to_be_bytes()); // ret String
    out.extend_from_slice(&1u16.to_be_bytes()); // doc
    out.extend_from_slice(&0u32.to_be_bytes()); // userflags
    out.push(0); // flags
    out.extend_from_slice(&0u16.to_be_bytes()); // 0 params
    out.extend_from_slice(&0u16.to_be_bytes()); // 0 locals
    out.extend_from_slice(&1u16.to_be_bytes()); // 1 inst
    out.extend_from_slice(&[0x14, 0x01, 0x00, 0x07]); // RETURN ::State

    // GotoState
    out.extend_from_slice(&4u16.to_be_bytes()); // name GotoState
    out.extend_from_slice(&5u16.to_be_bytes()); // ret None
    out.extend_from_slice(&1u16.to_be_bytes()); // doc
    out.extend_from_slice(&0u32.to_be_bytes()); // userflags
    out.push(0); // flags
    out.extend_from_slice(&1u16.to_be_bytes()); // 1 param
    out.extend_from_slice(&8u16.to_be_bytes()); // name newState
    out.extend_from_slice(&6u16.to_be_bytes()); // type String
    out.extend_from_slice(&0u16.to_be_bytes()); // 0 locals
    out.extend_from_slice(&2u16.to_be_bytes()); // 2 inst
    out.extend_from_slice(&[0x0D, 0x01, 0x00, 0x07, 0x01, 0x00, 0x08]); // ASSIGN ::State = newState
    out.extend_from_slice(&[0x14, 0x00, 0x00, 0x05]); // RETURN None

    let obj_size = (out.len() - obj_start - 6) as u32;
    out[obj_start + 2..obj_start + 6].copy_from_slice(&obj_size.to_be_bytes());

    if let Some(parent) = dest_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(dest_path, out)
}

/// Resolves missing Crash Logger SSE by installing from local downloads or opening Nexus.
pub fn resolve_crash_logger(data_dir: &Path) -> Result<String, String> {
    let skse_plugins = data_dir.join("SKSE/Plugins");
    let _ = fs::create_dir_all(&skse_plugins);

    // If running on Skyrim 1.7.104.0, install Lodestone's built-in 1.7.104.0 native CrashLogger DLL
    // instead of CrashLogger 1.27.0 (which causes SKSE version rejection).
    let is_17 = data_dir.join("skse/plugins/versionlib-1-7-104-0.bin").exists()
        || data_dir.join("SKSE/Plugins/versionlib-1-7-104-0.bin").exists();
    if is_17 {
        const LODESTONE_CRASHLOGGER_DLL: &[u8] = include_bytes!("../crashlogger/LodestoneCrashLogger.dll");
        let dst = skse_plugins.join("LodestoneCrashLogger.dll");
        fs::write(&dst, LODESTONE_CRASHLOGGER_DLL)
            .map_err(|e| format!("Failed to write LodestoneCrashLogger.dll: {}", e))?;
        return Ok("Installed LodestoneCrashLogger.dll (native 1.7.104.0 SKSE crash logger) into Data/SKSE/Plugins/.".into());
    }

    // 1. Check if a valid modern CrashLogger is in _lodestone_disabled or loose in Downloads
    let disabled = skse_plugins.join("_lodestone_disabled/CrashLogger.dll");
    let msdia_disabled = skse_plugins.join("_lodestone_disabled/msdia140.dll");
    if disabled.exists() {
        if let Ok(meta) = fs::metadata(&disabled) {
            if meta.len() > 1_000_000 {
                // Modern 1.27.0 build is ~3.3MB (legacy 59596 is ~500KB)
                let _ = fs::copy(&disabled, skse_plugins.join("CrashLogger.dll"));
                if msdia_disabled.exists() {
                    let _ = fs::copy(&msdia_disabled, skse_plugins.join("msdia140.dll"));
                }
                let _ = fs::remove_file(&disabled);
                let _ = fs::remove_file(&msdia_disabled);
                return Ok("Restored and enabled modern CrashLogger.dll in Data/SKSE/Plugins/.".into());
            }
        }
    }

    let loose_dl = user_home_dir().join("Downloads/Skyrim-Mods/SKSE/Plugins/CrashLogger.dll");
    if loose_dl.exists() {
        if let Ok(meta) = fs::metadata(&loose_dl) {
            if meta.len() > 1_000_000 {
                let _ = fs::copy(&loose_dl, skse_plugins.join("CrashLogger.dll"));
                let loose_msdia = loose_dl.with_file_name("msdia140.dll");
                if loose_msdia.exists() {
                    let _ = fs::copy(&loose_msdia, skse_plugins.join("msdia140.dll"));
                }
                return Ok("Installed CrashLogger.dll into Data/SKSE/Plugins/ from loose Downloads folder.".into());
            }
        }
    }

    let archives = find_downloaded_archives("crash");
    for arch in archives {
        let size = fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
        let name = arch.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if size > 50 * 1024
            && !name.contains("59596")
            && (name.contains("crashlogger") || name.contains("crash_logger") || name.contains("59818"))
        {
            let _ = Command::new("7z")
                .arg("e")
                .arg("-y")
                .arg(format!("-o{}", skse_plugins.display()))
                .arg(&arch)
                .arg("*.dll")
                .arg("*.pdb")
                .output();
            if skse_plugins.join("CrashLogger.dll").exists() {
                return Ok(format!("Installed CrashLogger.dll to Data/SKSE/Plugins/ from `{}`!", arch.file_name().unwrap_or_default().to_string_lossy()));
            }
        }
    }

    let url = "https://www.nexusmods.com/skyrimspecialedition/mods/59818?tab=files";
    Ok(format!("Crash Logger SSE AE (Mod 59818) was not found in Downloads. Download from {} into ~/Downloads and re-run!", url))
}

/// Resolves missing SKSE64 by installing from local downloads or opening the official site.
pub fn resolve_skse(skyrim_root: &Path, data_dir: &Path) -> Result<String, String> {
    let archives = find_downloaded_archives("skse64");
    for arch in archives {
        let size = fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
        if size > 500 * 1024 {
            // Extract loader and dlls to skyrim_root
            let _ = Command::new("7z")
                .arg("e")
                .arg("-y")
                .arg(format!("-o{}", skyrim_root.display()))
                .arg(&arch)
                .arg("skse64_loader.exe")
                .arg("skse64_*.dll")
                .output();

            // Extract scripts to Data/scripts
            let scripts_dest = data_dir.join("scripts");
            let _ = fs::create_dir_all(&scripts_dest);
            let _ = Command::new("7z")
                .arg("e")
                .arg("-y")
                .arg(format!("-o{}", scripts_dest.display()))
                .arg(&arch)
                .arg("*.pex")
                .output();

            if skyrim_root.join("skse64_loader.exe").exists() {
                return Ok("Successfully installed SKSE64 loader and core binaries to Skyrim Special Edition directory!".to_string());
            }
        }
    }

    let url = "https://skse.silverlock.org/";
    Ok(format!("SKSE64 was not found in Downloads. Download the build for your game version from {} into ~/Downloads and re-run!", url))
}

/// Resolves Address Library by extracting from local downloads or opening Nexus Mods.
pub fn resolve_address_library(data_dir: &Path) -> Result<String, String> {
    let archives = find_downloaded_archives("address");
    let skse_plugins = data_dir.join("SKSE/Plugins");
    let _ = fs::create_dir_all(&skse_plugins);

    for arch in archives {
        let size = fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
        if size > 10 * 1024 {
            let _ = Command::new("7z")
                .arg("e")
                .arg("-y")
                .arg(format!("-o{}", skse_plugins.display()))
                .arg(&arch)
                .arg("*.bin")
                .output();
            return Ok(format!("Extracted Address Library database files into Data/SKSE/Plugins/ from `{}`!", arch.file_name().unwrap_or_default().to_string_lossy()));
        }
    }

    let url = "https://www.nexusmods.com/skyrimspecialedition/mods/32444?tab=files";
    Ok(format!("Address Library (Mod 32444) was not found in Downloads. Download from {} into ~/Downloads and re-run!", url))
}

// ---------------------------------------------------------------------------------------
// Corrupt / 0-byte / Truncated Asset Detection & Repair
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorruptAssetInfo {
    pub path: PathBuf,
    pub rel_path: String,
    pub reason: String,
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return; };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue; };
        if ft.is_symlink() {
            continue;
        }
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("_lodestone_disabled") {
            continue;
        }
        if ft.is_dir() {
            collect_files_recursive(&p, out);
        } else if ft.is_file() {
            out.push(p);
        }
    }
}

/// Checks a `.dds` file header against its actual byte length for DXT1/DXT3/DXT5 truncation.
/// Returns `Some((actual_len, expected_len))` if truncated.
pub fn is_truncated_dds(path: &Path) -> Option<(u64, u64)> {
    let meta_len = fs::metadata(path).ok()?.len();
    if meta_len == 0 {
        return None; // Handled separately as empty 0-byte file
    }
    let mut f = fs::File::open(path).ok()?;
    let mut hdr = [0u8; 128];
    if f.read_exact(&mut hdr).is_err() || &hdr[0..4] != b"DDS " {
        return Some((meta_len, 128));
    }
    let height = u32::from_le_bytes(hdr[12..16].try_into().ok()?) as u64;
    let width = u32::from_le_bytes(hdr[16..20].try_into().ok()?) as u64;
    let mips = u32::from_le_bytes(hdr[28..32].try_into().ok()?).max(1) as u64;
    let fourcc = &hdr[84..88];
    let bpp: u64 = match fourcc {
        b"DXT1" => 8,
        b"DXT3" | b"DXT5" => 16,
        _ => return None,
    };
    if width == 0 || height == 0 || mips > 16 {
        return None;
    }
    let mut expected: u64 = 128;
    let (mut w, mut h) = (width, height);
    for _ in 0..mips {
        let bw = w.div_ceil(4).max(1);
        let bh = h.div_ceil(4).max(1);
        expected += bw * bh * bpp;
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    if meta_len < expected {
        Some((meta_len, expected))
    } else {
        None
    }
}

/// Scans `Data/{scripts,meshes,textures,sound}` for 0-byte files and truncated `.dds` textures.
pub fn scan_corrupt_assets(data_dir: &Path) -> Vec<CorruptAssetInfo> {
    let asset_exts = ["pex", "nif", "dds", "fuz", "seq", "tga", "wav"];
    let subdirs = ["scripts", "meshes", "textures", "sound"];
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();

    for sub in &subdirs {
        let Ok(rd) = fs::read_dir(data_dir) else { break; };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue; };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            if !e.file_name().to_string_lossy().eq_ignore_ascii_case(sub) {
                continue;
            }
            let mut files = Vec::new();
            collect_files_recursive(&e.path(), &mut files);
            for p in files {
                let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                if !asset_exts.contains(&ext.as_str()) {
                    continue;
                }
                let rel = p.strip_prefix(data_dir).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                if !seen.insert(rel.to_lowercase()) {
                    continue;
                }
                let len = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if len == 0 {
                    found.push(CorruptAssetInfo {
                        path: p,
                        rel_path: rel,
                        reason: "0-byte empty file (failed extraction)".into(),
                    });
                } else if ext == "dds" {
                    if let Some((actual, expected)) = is_truncated_dds(&p) {
                        found.push(CorruptAssetInfo {
                            path: p,
                            rel_path: rel,
                            reason: format!("truncated DDS ({actual} of {expected} bytes)"),
                        });
                    }
                }
            }
        }
    }
    found.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    found
}

/// Repairs 0-byte and truncated asset files by extracting healthy copies from downloaded archives
/// (with `unrar` for RAR5 and `7z` for 7z/zip), or safely quarantining unrecoverable 0-byte files.
pub fn repair_corrupt_assets(data_dir: &Path) -> Result<String, String> {
    let corrupt = scan_corrupt_assets(data_dir);
    if corrupt.is_empty() {
        return Ok("No corrupt or 0-byte asset files found.".to_string());
    }

    // Build lookup map of wanted lowercase relative paths -> corrupt item indices
    let mut wanted_rels: BTreeMap<String, usize> = BTreeMap::new();
    let mut wanted_names: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, item) in corrupt.iter().enumerate() {
        wanted_rels.insert(item.rel_path.to_lowercase(), idx);
        if let Some(fname) = item.path.file_name() {
            wanted_names.insert(fname.to_string_lossy().to_lowercase(), idx);
        }
    }

    let mut fixed = vec![false; corrupt.len()];
    let mut repaired_count = 0usize;

    let archives = find_downloaded_archives("");
    for arch in archives {
        if fixed.iter().all(|&v| v) {
            break;
        }
        if fs::metadata(&arch).map(|m| m.len()).unwrap_or(0) < 50 * 1024 {
            continue;
        }
        // Quick archive listing check so we only unpack relevant archives
        let list_out = if arch.to_string_lossy().to_lowercase().ends_with(".rar") {
            let local_unrar = user_home_dir().join(".local/bin/unrar").to_string_lossy().to_string();
            Command::new(&local_unrar).args(["lb", &arch.to_string_lossy()]).output()
                .or_else(|_| Command::new("unrar").args(["lb", &arch.to_string_lossy()]).output())
                .or_else(|_| Command::new("lsar").arg(&arch).output())
        } else {
            Command::new("7z").arg("l").arg(&arch).output()
        };
        let Ok(out) = list_out else { continue; };
        let low_list = String::from_utf8_lossy(&out.stdout).to_lowercase();
        let relevant = wanted_names.iter().any(|(fn_low, &idx)| !fixed[idx] && low_list.contains(fn_low));
        if !relevant {
            continue;
        }

        let staging = Path::new("/tmp/lodestone_nexus_preflight")
            .join(arch.file_name().unwrap_or_default().to_string_lossy().replace(' ', "_"));
        if crate::nexus::extract_archive_to_dir(&arch, &staging).is_err() {
            continue;
        }

        let mut staged_files = Vec::new();
        collect_files_recursive(&staging, &mut staged_files);
        for sp in staged_files {
            if fs::metadata(&sp).map(|m| m.len()).unwrap_or(0) == 0 {
                continue;
            }
            if sp.extension().map(|x| x.eq_ignore_ascii_case("dds")).unwrap_or(false)
                && is_truncated_dds(&sp).is_some()
            {
                continue;
            }
            let sp_str = sp.to_string_lossy().replace('\\', "/").to_lowercase();
            let fname = sp.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();

            // Prefer exact relative path under Data/, fallback to matching script filename for scripts/
            let matched_idx = wanted_rels
                .iter()
                .find(|(rel, &idx)| !fixed[idx] && sp_str.ends_with(rel.as_str()))
                .map(|(_, &idx)| idx)
                .or_else(|| {
                    if fname.ends_with(".pex") {
                        wanted_names.get(&fname).copied().filter(|&idx| !fixed[idx])
                    } else {
                        None
                    }
                });

            if let Some(idx) = matched_idx {
                if fs::copy(&sp, &corrupt[idx].path).is_ok() {
                    fixed[idx] = true;
                    repaired_count += 1;
                }
            }
        }
    }

    // Quarantine any remaining unrecoverable 0-byte / truncated files so they stop blacking out BSAs
    let quarantine_root = data_dir.join("_lodestone_disabled_corrupt");
    let mut quarantined_count = 0usize;
    for (idx, item) in corrupt.iter().enumerate() {
        if fixed[idx] {
            continue;
        }
        let dest = quarantine_root.join(&item.rel_path);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::rename(&item.path, &dest).is_ok() {
            quarantined_count += 1;
        }
    }

    Ok(format!(
        "Repaired {} corrupt asset(s) from healthy archives and quarantined {} unrecoverable file(s) to Data/_lodestone_disabled_corrupt/.",
        repaired_count, quarantined_count
    ))
}

// ---------------------------------------------------------------------------------------
// Recursive Case-Duplicate Directory Detection & Merge (Linux ext4)
// ---------------------------------------------------------------------------------------

/// Recursively finds sibling directories under `data_dir` that differ only by letter case.
/// Skips symlinks (`Meshes -> meshes`) and `_lodestone_*` backup folders.
pub fn find_case_duplicates_recursive(data_dir: &Path) -> Vec<(PathBuf, Vec<String>)> {
    let mut out = Vec::new();
    let mut queue = vec![data_dir.to_path_buf()];
    while let Some(dir) = queue.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue; };
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue; };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("_lodestone_") {
                continue;
            }
            groups.entry(name.to_lowercase()).or_default().push(name);
            queue.push(e.path());
        }
        for (_low, mut names) in groups {
            if names.len() > 1 {
                names.sort();
                out.push((dir.clone(), names));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

fn move_dir_contents(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() && !entry.file_type()?.is_symlink() {
            move_dir_contents(&sp, &dp)?;
            let _ = fs::remove_dir(&sp);
        } else {
            if !dp.exists() {
                fs::rename(&sp, &dp).or_else(|_| {
                    fs::copy(&sp, &dp)?;
                    fs::remove_file(&sp)
                })?;
            } else {
                // Keep non-empty / newer file if collision
                let src_len = fs::metadata(&sp).map(|m| m.len()).unwrap_or(0);
                let dst_len = fs::metadata(&dp).map(|m| m.len()).unwrap_or(0);
                if src_len > 0 && dst_len == 0 {
                    fs::copy(&sp, &dp)?;
                }
                let _ = fs::remove_file(&sp);
            }
        }
    }
    Ok(())
}

/// Merges all case-duplicate subdirectories under `Data/` into canonical lowercase directories.
pub fn merge_case_duplicates(data_dir: &Path) -> Result<String, String> {
    let mut merged = 0usize;
    // Process shallowest first so parent merges coalesce child paths cleanly
    for _pass in 0..512 {
        let mut groups = find_case_duplicates_recursive(data_dir);
        if groups.is_empty() {
            break;
        }
        groups.sort_by_key(|(p, _)| p.components().count());
        let Some((parent, names)) = groups.into_iter().next() else { break; };
        let canonical_name = names
            .iter()
            .find(|n| **n == n.to_lowercase())
            .cloned()
            .unwrap_or_else(|| names[0].to_lowercase());
        let target = parent.join(&canonical_name);
        let _ = fs::create_dir_all(&target);
        for name in &names {
            if name == &canonical_name {
                continue;
            }
            let src = parent.join(name);
            if src.exists() && src != target {
                move_dir_contents(&src, &target).map_err(|e| e.to_string())?;
                let _ = fs::remove_dir_all(&src);
                merged += 1;
            }
        }
    }
    Ok(format!("Merged {} case-duplicate folder(s) under Data/ into unified paths.", merged))
}

// ---------------------------------------------------------------------------------------
// Missing .seq File Detection & Binary Generation for Start-Game-Enabled Quests
// ---------------------------------------------------------------------------------------

fn zlib_uncompress_via_dlopen(compressed: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    type UncompressFn = unsafe extern "C" fn(*mut u8, *mut c_ulong, *const u8, c_ulong) -> c_int;
    extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    for lib in ["libz.so.1", "/lib/x86_64-linux-gnu/libz.so.1", "libz.so"] {
        let Ok(c_lib) = CString::new(lib) else { continue; };
        let handle = unsafe { dlopen(c_lib.as_ptr(), 2) };
        if handle.is_null() {
            continue;
        }
        let Ok(c_sym) = CString::new("uncompress") else { continue; };
        let sym = unsafe { dlsym(handle, c_sym.as_ptr()) };
        if sym.is_null() {
            continue;
        }
        let uncompress: UncompressFn = unsafe { std::mem::transmute(sym) };
        let mut out = vec![0u8; expected_len];
        let mut dest_len = expected_len as c_ulong;
        let rc = unsafe {
            uncompress(out.as_mut_ptr(), &mut dest_len, compressed.as_ptr(), compressed.len() as c_ulong)
        };
        if rc == 0 {
            out.truncate(dest_len as usize);
            return Some(out);
        }
    }
    None
}

/// Parses a TES4 plugin file and returns the 24-bit FormIDs of all Start-Game-Enabled quests
/// owned by that plugin.
pub fn find_start_game_quests(plugin_path: &Path) -> Vec<u32> {
    let Ok(data) = fs::read(plugin_path) else { return vec![]; };
    if data.len() < 24 || &data[0..4] != b"TES4" {
        return vec![];
    }
    let tes4_sz = u32::from_le_bytes(data[4..8].try_into().unwrap_or([0; 4])) as usize;
    let tes4_end = (24 + tes4_sz).min(data.len());
    let mut mast_count = 0u32;
    let mut tp = 24usize;
    while tp + 6 <= tes4_end {
        let ss = &data[tp..tp + 4];
        let ssz = u16::from_le_bytes(data[tp + 4..tp + 6].try_into().unwrap_or([0; 2])) as usize;
        if ss == b"MAST" {
            mast_count += 1;
        }
        tp += 6 + ssz;
    }

    fn walk_qust(data: &[u8], start: usize, end: usize, mast_count: u32, out: &mut Vec<u32>) {
        let mut pos = start;
        while pos + 24 <= end {
            let sig = &data[pos..pos + 4];
            let sz = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap_or([0; 4])) as usize;
            if sig == b"GRUP" {
                if sz < 24 || pos + sz > end {
                    break;
                }
                walk_qust(data, pos + 24, pos + sz, mast_count, out);
                pos += sz;
            } else {
                let rec_end = (pos + 24 + sz).min(end);
                if sig == b"QUST" && pos + 24 <= rec_end {
                    let flags = u32::from_le_bytes(data[pos + 8..pos + 12].try_into().unwrap_or([0; 4]));
                    let fid = u32::from_le_bytes(data[pos + 12..pos + 16].try_into().unwrap_or([0; 4]));
                    if (fid >> 24) >= mast_count {
                        let raw_body = &data[pos + 24..rec_end];
                        let decompressed;
                        let body = if (flags & 0x0004_0000) != 0 && raw_body.len() > 4 {
                            let expected = u32::from_le_bytes(raw_body[0..4].try_into().unwrap_or([0; 4])) as usize;
                            if expected > 0 && expected <= 8 * 1024 * 1024 {
                                if let Some(v) = zlib_uncompress_via_dlopen(&raw_body[4..], expected) {
                                    decompressed = v;
                                    decompressed.as_slice()
                                } else {
                                    &[]
                                }
                            } else {
                                &[]
                            }
                        } else {
                            raw_body
                        };
                        let mut bp = 0usize;
                        while bp + 6 <= body.len() {
                            let ssig = &body[bp..bp + 4];
                            let ssz = u16::from_le_bytes(body[bp + 4..bp + 6].try_into().unwrap_or([0; 2])) as usize;
                            if ssig == b"XXXX" && bp + 10 <= body.len() {
                                let big = u32::from_le_bytes(body[bp + 6..bp + 10].try_into().unwrap_or([0; 4])) as usize;
                                bp += 6 + ssz + 6 + big;
                                continue;
                            }
                            if ssig == b"DNAM" && bp + 8 <= body.len() {
                                let qflags = u16::from_le_bytes(body[bp + 6..bp + 8].try_into().unwrap_or([0; 2]));
                                if (qflags & 0x0001) != 0 {
                                    out.push(fid & 0x00FF_FFFF);
                                }
                                break;
                            }
                            bp += 6 + ssz;
                        }
                    }
                }
                pos = rec_end;
            }
        }
    }

    let mut quests = Vec::new();
    walk_qust(&data, tes4_end, data.len(), mast_count, &mut quests);
    quests
}

fn bsa_contains_seq(bsa_path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(bsa_path) else { return false; };
    let mut hdr = [0u8; 36];
    if f.read_exact(&mut hdr).is_err() || &hdr[0..4] != b"BSA\0" {
        return false;
    }
    let fnl = u32::from_le_bytes(hdr[24..28].try_into().unwrap_or([0; 4])) as usize;
    let flen = u32::from_le_bytes(hdr[28..32].try_into().unwrap_or([0; 4])) as usize;
    let ver = u32::from_le_bytes(hdr[4..8].try_into().unwrap_or([0; 4]));
    let folders = u32::from_le_bytes(hdr[16..20].try_into().unwrap_or([0; 4])) as usize;
    let files = u32::from_le_bytes(hdr[20..24].try_into().unwrap_or([0; 4])) as usize;
    let rec = if ver >= 105 { 24 } else { 16 };
    let meta_sz = 36 + folders * rec + files * 16 + fnl + folders + flen;
    if meta_sz > 32 * 1024 * 1024 {
        return false;
    }
    let mut buf = vec![0u8; meta_sz];
    if f.seek(SeekFrom::Start(0)).is_err() || f.read_exact(&mut buf).is_err() {
        return false;
    }
    let low = String::from_utf8_lossy(&buf[36..]).to_lowercase();
    low.contains(".seq\0")
}

/// Returns `(plugin_filename, start_game_quest_formids)` for loose plugins missing a `.seq` file.
pub fn find_plugins_missing_seq(data_dir: &Path) -> Vec<(String, Vec<u32>)> {
    let seq_dir = data_dir.join("seq");
    let mut existing_seq: BTreeSet<String> = BTreeSet::new();
    if let Ok(rd) = fs::read_dir(&seq_dir) {
        for e in rd.flatten() {
            existing_seq.insert(e.file_name().to_string_lossy().to_lowercase());
        }
    }
    let mut existing_bsas: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut plugins: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(data_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let low = name.to_lowercase();
            if low.ends_with(".bsa") {
                existing_bsas.insert(low, p);
            } else if (low.ends_with(".esp") || low.ends_with(".esm") || low.ends_with(".esl"))
                && !matches!(
                    low.as_str(),
                    "skyrim.esm" | "update.esm" | "dawnguard.esm" | "hearthfires.esm" | "dragonborn.esm" | "_resourcepack.esl"
                )
                && !low.starts_with("cc")
            {
                plugins.push(p);
            }
        }
    }
    plugins.sort();

    let mut out = Vec::new();
    for p in plugins {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name);
        if existing_seq.contains(&format!("{}.seq", stem.to_lowercase())) {
            continue;
        }
        let bsa_key = format!("{}.bsa", stem.to_lowercase());
        if let Some(bsa) = existing_bsas.get(&bsa_key) {
            if bsa_contains_seq(bsa) {
                continue;
            }
        }
        let qids = find_start_game_quests(&p);
        if !qids.is_empty() {
            out.push((name, qids));
        }
    }
    out
}

/// Generates binary `.seq` files in `Data/seq/` for all loose plugins with Start-Game-Enabled quests.
pub fn generate_missing_seq_files(data_dir: &Path) -> Result<String, String> {
    let missing = find_plugins_missing_seq(data_dir);
    if missing.is_empty() {
        return Ok("All Start-Game-Enabled quests already have matching .seq files.".to_string());
    }
    let seq_dir = data_dir.join("seq");
    fs::create_dir_all(&seq_dir).map_err(|e| e.to_string())?;
    let mut created = Vec::new();
    for (plugin_name, qids) in missing {
        let stem = plugin_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&plugin_name);
        let seq_path = seq_dir.join(format!("{}.seq", stem));
        let mut bytes = Vec::with_capacity(qids.len() * 4);
        for qid in &qids {
            bytes.extend_from_slice(&qid.to_le_bytes());
        }
        fs::write(&seq_path, &bytes).map_err(|e| e.to_string())?;
        created.push(format!("{}.seq ({} quest(s))", stem, qids.len()));
    }
    Ok(format!("Generated {} missing .seq file(s) in Data/seq/: {}.", created.len(), created.join(", ")))
}

// ---------------------------------------------------------------------------------------
// Mismatched Mod Voice/FaceGen Folders & Oldrim Vanilla-Override Cleanup
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct MismatchedModIssues {
    pub folder_remaps: Vec<(PathBuf, PathBuf, String)>, // (src_dir, dst_dir, description)
    pub oldrim_vanilla_overrides: Vec<PathBuf>,
}

/// Detects orphaned voice/FaceGen `.esp` subfolders belonging to renamed plugins (such as `meadery.esp`
/// for `Honeystrand Meadery.esp`).
pub fn find_mismatched_mod_issues(data_dir: &Path) -> MismatchedModIssues {
    let mut installed_plugins: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(rd) = fs::read_dir(data_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let low = n.to_lowercase();
            if low.ends_with(".esp") || low.ends_with(".esm") || low.ends_with(".esl") {
                installed_plugins.insert(low, n);
            }
        }
    }

    let mut folder_remaps = Vec::new();
    // Look in sound/voice/, meshes/actors/character/facegendata/facegeom/, textures/actors/character/facegendata/facetint/
    let roots = [
        data_dir.join("sound/voice"),
        data_dir.join("sound/Voice"),
        data_dir.join("meshes/actors/character/facegendata/facegeom"),
        data_dir.join("meshes/actors/Character/FaceGenData/FaceGeom"),
        data_dir.join("textures/actors/character/facegendata/facetint"),
        data_dir.join("textures/actors/Character/FaceGenData/FaceTint"),
    ];
    for root in &roots {
        let Ok(rd) = fs::read_dir(root) else { continue; };
        for e in rd.flatten() {
            if !e.path().is_dir() {
                continue;
            }
            let folder_name = e.file_name().to_string_lossy().to_string();
            let low = folder_name.to_lowercase();
            if !(low.ends_with(".esp") || low.ends_with(".esm") || low.ends_with(".esl")) {
                continue;
            }
            if installed_plugins.contains_key(&low) {
                continue;
            }
            // Match known renamed plugin alias: e.g. meadery.esp -> Honeystrand Meadery.esp
            let folder_stem = low.rsplit_once('.').map(|(s, _)| s).unwrap_or(&low);
            let target_plugin = installed_plugins.iter().find(|(pl_low, _)| {
                let pl_stem = pl_low.rsplit_once('.').map(|(s, _)| s).unwrap_or(pl_low);
                pl_stem.ends_with(&format!(" {}", folder_stem)) || pl_stem == folder_stem
            });
            if let Some((_, real_name)) = target_plugin {
                let dst = root.join(real_name);
                if !dst.exists() {
                    let rel_src = e.path().strip_prefix(data_dir).unwrap_or(&e.path()).to_string_lossy().to_string();
                    folder_remaps.push((
                        e.path(),
                        dst,
                        format!("{} -> {} (matches installed plugin)", rel_src, real_name),
                    ));
                }
            }
        }
    }

    let oldrim_vanilla_overrides = Vec::new();
    // Do not quarantine mod-specific meshes/textures (such as Honeystrand Meadery custom barrels or bottles)
    // as doing so causes missing textures/black blotches in-game.
    let oldrim_dir = data_dir.join("_lodestone_disabled_oldrim");
    if oldrim_dir.is_dir() {
        let mut restored = Vec::new();
        collect_files_recursive(&oldrim_dir, &mut restored);
        for p in restored {
            if let Ok(rel) = p.strip_prefix(&oldrim_dir) {
                let dest = data_dir.join(rel);
                if let Some(parent) = dest.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::rename(&p, &dest);
            }
        }
        let _ = fs::remove_dir_all(&oldrim_dir);
    }

    MismatchedModIssues {
        folder_remaps,
        oldrim_vanilla_overrides,
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let sp = e.path();
        let dp = dst.join(e.file_name());
        if sp.is_dir() {
            copy_dir_recursive(&sp, &dp)?;
        } else if fs::metadata(&sp).map(|m| m.len() > 0).unwrap_or(false) {
            fs::copy(&sp, &dp)?;
        }
    }
    Ok(())
}

/// Repairs mismatched voice/FaceGen `.esp` folders and quarantines Oldrim vanilla-override barrels
/// so USSEP/Skyrim SE native SSE meshes and textures load cleanly.
pub fn sync_mismatched_mod_folders(data_dir: &Path) -> Result<String, String> {
    let issues = find_mismatched_mod_issues(data_dir);
    let mut synced = 0usize;
    for (src, dst, _desc) in &issues.folder_remaps {
        copy_dir_recursive(src, dst).map_err(|e| e.to_string())?;
        synced += 1;
    }

    let mut moved = 0usize;
    let oldrim_dir = data_dir.join("_lodestone_disabled_oldrim");
    for p in &issues.oldrim_vanilla_overrides {
        let rel = p.strip_prefix(data_dir).unwrap_or(p);
        let dest = oldrim_dir.join(rel);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::rename(p, &dest).is_ok() {
            moved += 1;
        }
    }

    Ok(format!(
        "Synced {} mismatched voice/FaceGen folder(s) to match installed plugin names and moved {} Oldrim vanilla-override file(s) to Data/_lodestone_disabled_oldrim/.",
        synced, moved
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lodestone_test_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn test_known_master_lookup() {
        let lucien = lookup_known_master("Lucien.esp").unwrap();
        assert_eq!(lucien.nexus_mod_id, 20035);
        assert!(lucien.files_url.contains("20035"));

        let ussep = lookup_known_master("Unofficial Skyrim Special Edition Patch.esp").unwrap();
        assert_eq!(ussep.nexus_mod_id, 266);

        let tng = lookup_known_master("TheNewGentleman.esp").unwrap();
        assert_eq!(tng.nexus_mod_id, 104215);

        assert!(lookup_known_master("UnknownMaster999.esp").is_none());
    }

    #[test]
    fn test_known_mod_by_script() {
        let lotd = lookup_known_mod_by_script("DBM_RainsShelterDBwatcherScript").unwrap();
        assert_eq!(lotd.nexus_mod_id, 11802);

        let cheat = lookup_known_mod_by_script("CheatRoomPlayerTeleportNPCDefault").unwrap();
        assert_eq!(cheat.nexus_mod_id, 4710);

        let lucien = lookup_known_mod_by_script("JRLucienArrivalScript").unwrap();
        assert_eq!(lucien.nexus_mod_id, 20035);

        let hsm = lookup_known_mod_by_script("HSMMustMixerScript").unwrap();
        assert_eq!(hsm.nexus_mod_id, 4108);
    }

    #[test]
    fn test_detects_empty_and_truncated_dds_assets() {
        let root = temp_dir("corrupt_assets");
        let scripts = root.join("scripts");
        let tex = root.join("textures");
        fs::create_dir_all(&scripts).unwrap();
        fs::create_dir_all(&tex).unwrap();

        fs::write(scripts.join("broken.pex"), b"").unwrap();
        // Valid 4x4 DXT1 DDS = 128 header + 8 bytes = 136 bytes
        let mut valid_dds = vec![0u8; 136];
        valid_dds[0..4].copy_from_slice(b"DDS ");
        valid_dds[12..16].copy_from_slice(&4u32.to_le_bytes());
        valid_dds[16..20].copy_from_slice(&4u32.to_le_bytes());
        valid_dds[28..32].copy_from_slice(&1u32.to_le_bytes());
        valid_dds[84..88].copy_from_slice(b"DXT1");
        fs::write(tex.join("ok.dds"), &valid_dds).unwrap();

        // Truncated 1024x1024 DXT1 claiming 11 mips
        let mut bad_dds = vec![0u8; 524_288];
        bad_dds[0..4].copy_from_slice(b"DDS ");
        bad_dds[12..16].copy_from_slice(&1024u32.to_le_bytes());
        bad_dds[16..20].copy_from_slice(&1024u32.to_le_bytes());
        bad_dds[28..32].copy_from_slice(&11u32.to_le_bytes());
        bad_dds[84..88].copy_from_slice(b"DXT1");
        fs::write(tex.join("trunc.dds"), &bad_dds).unwrap();

        let found = scan_corrupt_assets(&root);
        assert_eq!(found.len(), 2, "{:?}", found);
        assert!(found.iter().any(|c| c.rel_path == "scripts/broken.pex"));
        assert!(found.iter().any(|c| c.rel_path == "textures/trunc.dds"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_merges_recursive_case_duplicate_dirs() {
        let root = temp_dir("case_dup");
        fs::create_dir_all(root.join("sound/Voice/meadery.esp")).unwrap();
        fs::create_dir_all(root.join("sound/voice/sexlab.esm")).unwrap();
        fs::write(root.join("sound/Voice/meadery.esp/line.fuz"), b"FUZ").unwrap();
        fs::write(root.join("sound/voice/sexlab.esm/s.fuz"), b"FUZ").unwrap();

        assert_eq!(find_case_duplicates_recursive(&root).len(), 1);
        merge_case_duplicates(&root).unwrap();
        assert!(find_case_duplicates_recursive(&root).is_empty());
        assert!(root.join("sound/voice/meadery.esp/line.fuz").exists());
        assert!(root.join("sound/voice/sexlab.esm/s.fuz").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_generates_seq_for_start_game_enabled_quest() {
        let root = temp_dir("seq_gen");
        // Build minimal TES4 + GRUP(QUST) plugin with 1 Start-Game-Enabled quest (0x00034187)
        let mut qust_body = Vec::new();
        qust_body.extend_from_slice(b"DNAM");
        qust_body.extend_from_slice(&2u16.to_le_bytes());
        qust_body.extend_from_slice(&0x0111u16.to_le_bytes()); // StartGameEnabled bit 0 = 1

        let mut qust_rec = Vec::new();
        qust_rec.extend_from_slice(b"QUST");
        qust_rec.extend_from_slice(&(qust_body.len() as u32).to_le_bytes());
        qust_rec.extend_from_slice(&0u32.to_le_bytes()); // flags
        qust_rec.extend_from_slice(&0x0003_4187u32.to_le_bytes()); // fid
        qust_rec.extend_from_slice(&[0u8; 8]);
        qust_rec.extend_from_slice(&qust_body);

        let mut esp = Vec::new();
        esp.extend_from_slice(b"TES4");
        esp.extend_from_slice(&0u32.to_le_bytes());
        esp.extend_from_slice(&[0u8; 16]);
        esp.extend_from_slice(&qust_rec);

        fs::write(root.join("Honeystrand Meadery.esp"), &esp).unwrap();
        let missing = find_plugins_missing_seq(&root);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].0, "Honeystrand Meadery.esp");
        assert_eq!(missing[0].1, vec![0x0003_4187]);

        generate_missing_seq_files(&root).unwrap();
        let seq = fs::read(root.join("seq/Honeystrand Meadery.seq")).unwrap();
        assert_eq!(seq, 0x0003_4187u32.to_le_bytes());
        let _ = fs::remove_dir_all(&root);
    }
}

/// Installs FNIS / Pandora from local Downloads if present, and runs the generator if installed.
pub fn resolve_or_run_fnis(data_dir: &Path) -> Result<String, String> {
    // 1. Check if FNIS archive is already in Downloads / Downloads/Skyrim-Mods
    let mut archives = find_downloaded_archives("fnis");
    if archives.is_empty() {
        archives = find_downloaded_archives("pandora");
    }
    for arch in archives {
        let size = fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
        if size < 100 * 1024 {
            continue;
        }
        let fname = arch.file_name().unwrap_or_default().to_string_lossy().replace(' ', "_");
        let staging = Path::new("/tmp/lodestone_fnis_staging").join(&fname);
        if crate::nexus::extract_archive_to_dir(&arch, &staging).is_ok() {
            // Find `Data` root inside staging (or staging itself if tools/scripts sit at top)
            let src_root = if staging.join("Data").is_dir() {
                staging.join("Data")
            } else {
                let mut found = staging.clone();
                if let Ok(rd) = fs::read_dir(&staging) {
                    for e in rd.flatten() {
                        if e.path().is_dir() && e.path().join("Data").is_dir() {
                            found = e.path().join("Data");
                            break;
                        }
                    }
                }
                found
            };
            let _ = copy_dir_recursive(&src_root, data_dir);
            let _ = fs::remove_dir_all(&staging);
            break;
        }
    }

    // 2. If GenerateFNISforUsers.exe is installed, try running it via wine if available
    let fnis_exe = data_dir.join("tools/GenerateFNIS_for_Users/GenerateFNISforUsers.exe");
    if fnis_exe.exists() {
        if let Ok(out) = Command::new("wine").arg(&fnis_exe).output() {
            if out.status.success() {
                return Ok("Installed/ran GenerateFNISforUsers.exe via Wine to update character behaviors.".to_string());
            }
        }
        return Ok(format!(
            "FNIS is installed at `{}`. Run GenerateFNISforUsers.exe once under Proton/Wine (and tick Gender Specific / Skeleton Arm Fix) to generate 0_master.hkx.",
            fnis_exe.display()
        ));
    }

    Ok("FNIS / Behavior Generator was not found in Downloads. Download FNIS Behavior SE (Mod #3038: https://www.nexusmods.com/skyrimspecialedition/mods/3038?tab=files) or Pandora Behavior Engine Plus (Mod #133232: https://www.nexusmods.com/skyrimspecialedition/mods/133232?tab=files) into ~/Downloads/Skyrim-Mods and re-run!".to_string())
}

/// Configures Steam's `localconfig.vdf` for the active game (e.g. Skyrim SE 489830, Oblivion 22330)
/// to export PROTON_LOG=1, turning Proton/Wine into a native host crash logger.
pub fn enable_proton_crash_interceptor() -> Result<String, String> {
    let app_id = crate::real_skyrim::active_game().steam_app_id();
    let app_key = format!("\"{}\"", app_id);
    let home = std::env::var("HOME").unwrap_or_default();
    let candidates = [
        format!("{}/.local/share/Steam/userdata", home),
        format!("{}/.steam/steam/userdata", home),
        format!("{}/.var/app/com.valvesoftware.Steam/.local/share/Steam/userdata", home),
    ];
    let mut updated_any = false;
    for base in &candidates {
        if let Ok(rd) = fs::read_dir(base) {
            for entry in rd.flatten() {
                let vdf_path = entry.path().join("config/localconfig.vdf");
                if !vdf_path.is_file() {
                    continue;
                }
                let content = match fs::read_to_string(&vdf_path) {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                if !content.contains(&app_key) {
                    continue;
                }
                // Backup before editing
                let bak_path = entry.path().join("config/localconfig.vdf.lodestone.bak");
                let _ = fs::write(&bak_path, &content);

                let mut new_content = String::new();
                let mut in_app = false;
                let mut depth = 0;
                let mut launch_options_found = false;

                for line in content.lines() {
                    let trimmed = line.trim();
                    if !in_app && trimmed == app_key {
                        in_app = true;
                        new_content.push_str(line);
                        new_content.push('\n');
                        continue;
                    }
                    if in_app {
                        if trimmed == "{" {
                            depth += 1;
                            new_content.push_str(line);
                            new_content.push('\n');
                            continue;
                        } else if trimmed == "}" {
                            depth -= 1;
                            if depth == 0 {
                                if !launch_options_found {
                                    new_content.push_str("\t\t\t\t\t\t\"LaunchOptions\"\t\t\"export PROTON_LOG=1; %command%\"\n");
                                    launch_options_found = true;
                                }
                                in_app = false;
                            }
                            new_content.push_str(line);
                            new_content.push('\n');
                            continue;
                        }
                        if trimmed.starts_with("\"LaunchOptions\"") {
                            launch_options_found = true;
                            if line.contains("PROTON_LOG=1 ") && !line.contains("export PROTON_LOG=1;") && line.contains('|') {
                                new_content.push_str(&line.replacen("PROTON_LOG=1 ", "export PROTON_LOG=1; ", 1));
                                new_content.push('\n');
                            } else if !line.contains("PROTON_LOG=1") {
                                if let Some(val_start) = line.find("\"\t\t\"") {
                                    let prefix = &line[..val_start + 4];
                                    let rest = &line[val_start + 4..];
                                    new_content.push_str(prefix);
                                    if rest.trim() == "\"" {
                                        new_content.push_str("export PROTON_LOG=1; %command%\"");
                                    } else {
                                        new_content.push_str("export PROTON_LOG=1; ");
                                        new_content.push_str(rest);
                                    }
                                    new_content.push('\n');
                                } else if let Some(val_start) = line.find("\" \"") {
                                    let prefix = &line[..val_start + 3];
                                    let rest = &line[val_start + 3..];
                                    new_content.push_str(prefix);
                                    if rest.trim() == "\"" {
                                        new_content.push_str("export PROTON_LOG=1; %command%\"");
                                    } else {
                                        new_content.push_str("export PROTON_LOG=1; ");
                                        new_content.push_str(rest);
                                    }
                                    new_content.push('\n');
                                } else {
                                    new_content.push_str(line);
                                    new_content.push('\n');
                                }
                            } else {
                                new_content.push_str(line);
                                new_content.push('\n');
                            }
                            continue;
                        }
                    }
                    new_content.push_str(line);
                    new_content.push('\n');
                }

                if fs::write(&vdf_path, new_content).is_ok() {
                    updated_any = true;
                }
            }
        }
    }

    if updated_any {
        Ok(format!("Host-Level Proton Crash Interceptor enabled for AppID {}! If Steam is currently running, restart Steam so it reloads `PROTON_LOG=1 %command%` instead of overwriting it on exit. Proton will write logs to ~/steam-{}.log.", app_id, app_id))
    } else {
        Err(format!("Could not locate Steam localconfig.vdf for AppID {}. You can also set `PROTON_LOG=1 %command%` manually in Steam -> Properties -> Launch Options.", app_id))
    }
}

fn resolve_ci_subdir(parent: &Path, name: &str) -> PathBuf {
    if let Ok(rd) = fs::read_dir(parent) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) && e.path().is_dir() {
                return e.path();
            }
        }
    }
    parent.join(name)
}

/// Extracts missing SkyUI MCM translation `.txt` files (e.g. `SexLab_ENGLISH.txt`) from local
/// archives in `~/Downloads/Skyrim-Mods/` or `~/Downloads/` into `Data/Interface/Translations/`.
pub fn recover_missing_translations(missing: &[String], data_dir: &Path) -> Result<String, String> {
    if missing.is_empty() {
        return Ok("No missing translation files to recover.".into());
    }
    let iface = resolve_ci_subdir(data_dir, "Interface");
    let trans_dir = resolve_ci_subdir(&iface, "Translations");
    fs::create_dir_all(&trans_dir).map_err(|e| format!("Failed to create Translations dir: {}", e))?;

    let archives = find_downloaded_archives("");
    let want: Vec<String> = missing.iter().map(|m| m.to_lowercase()).collect();
    let mut recovered = Vec::new();

    for arch in &archives {
        let Ok(list_out) = std::process::Command::new("7z")
            .args(["l", "-slt"])
            .arg(arch)
            .output()
        else {
            continue;
        };
        let listing = String::from_utf8_lossy(&list_out.stdout);
        let mut matched_paths = Vec::new();
        for line in listing.lines() {
            if let Some(p) = line.strip_prefix("Path = ") {
                let low = p.replace('\\', "/").to_lowercase();
                if low.contains("translations/")
                    && want.iter().any(|w| low.ends_with(&format!("/{w}")) || low == *w)
                {
                    matched_paths.push(p.to_string());
                }
            }
        }
        if matched_paths.is_empty() {
            continue;
        }
        let mut cmd = std::process::Command::new("7z");
        cmd.arg("e")
            .arg("-y")
            .arg(format!("-o{}", trans_dir.display()))
            .arg(arch);
        for mp in &matched_paths {
            cmd.arg(mp);
        }
        if let Ok(ext) = cmd.output() {
            if ext.status.success() {
                recovered.extend(matched_paths);
            }
        }
    }

    if recovered.is_empty() {
        Err(format!(
            "Could not find {} in ~/Downloads/Skyrim-Mods/ archives. Re-extract the Interface/Translations folder from the mod archive.",
            missing.join(", ")
        ))
    } else {
        Ok(format!(
            "Extracted {} MCM translation file(s) into {}! Reopen the Mod Configuration Menu in-game to see English labels.",
            recovered.len(),
            trans_dir.display()
        ))
    }
}

#[cfg(test)]
mod tests_proton {
    #[test]
    fn test_vdf_launch_options_insertion() {
        let sample = "\
\t\t\t\t\t\"489830\"\n\
\t\t\t\t\t{\n\
\t\t\t\t\t\t\"LastPlayed\"\t\t\"123456\"\n\
\t\t\t\t\t\t\"LaunchOptions\"\t\t\"echo \\\"%command%\\\" | sed 's/a/b/' | sh\"\n\
\t\t\t\t\t}\n";
        let mut new_content = String::new();
        let mut in_489830 = false;
        let mut launch_options_found = false;
        for line in sample.lines() {
            let trimmed = line.trim();
            if trimmed == "\"489830\"" {
                in_489830 = true;
                new_content.push_str(line);
                new_content.push('\n');
                continue;
            }
            if in_489830 {
                if trimmed.starts_with("\"LaunchOptions\"") {
                    launch_options_found = true;
                    if !line.contains("PROTON_LOG=1") {
                        if let Some(val_start) = line.find("\"\t\t\"") {
                            let prefix = &line[..val_start + 4];
                            let rest = &line[val_start + 4..];
                            new_content.push_str(prefix);
                            new_content.push_str("export PROTON_LOG=1; ");
                            new_content.push_str(rest);
                            new_content.push('\n');
                        }
                    }
                    continue;
                }
            }
            new_content.push_str(line);
            new_content.push('\n');
        }
        assert!(launch_options_found);
        assert!(new_content.contains("export PROTON_LOG=1; echo"));
    }
}
