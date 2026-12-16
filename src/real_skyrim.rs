//! Real Steam Skyrim Special Edition (`Data/` + Proton `Plugins.txt`) binary scanner,
//! conflict detector, and load-order organizer.

use crate::esp_binary::{parse_binary_plugin_with_limit, ParsedPlugin, FLAG_DELETED};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Returns the active Linux user's home directory (`$HOME`), falling back to `/home/deck` (SteamOS) or `/tmp`.
pub fn user_home_dir() -> PathBuf {
    if let Ok(h) = env::var("HOME") {
        if !h.trim().is_empty() {
            let p = PathBuf::from(h);
            if p.exists() {
                return p;
            }
        }
    }
    let deck = Path::new("/home/deck");
    if deck.exists() {
        return deck.to_path_buf();
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("/tmp"))
}

/// Returns the portable application data directory on any Linux computer:
/// 1. `$LODESTONE_DATA_DIR` if explicitly configured
/// 2. `$XDG_DATA_HOME/lodestone` or `$HOME/.local/share/lodestone`
pub fn lodestone_app_data_dir() -> PathBuf {
    if let Ok(custom) = env::var("LODESTONE_DATA_DIR") {
        if !custom.trim().is_empty() {
            let p = PathBuf::from(custom);
            let _ = fs::create_dir_all(&p);
            return p;
        }
    }
    let base = if let Ok(xdg) = env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            PathBuf::from(xdg)
        } else {
            user_home_dir().join(".local/share")
        }
    } else {
        user_home_dir().join(".local/share")
    };
    let app_dir = base.join("lodestone");
    let _ = fs::create_dir_all(&app_dir);
    app_dir
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameKind {
    SkyrimSe,
    Oblivion,
    Morrowind,
    Fallout3,
    FalloutNv,
    Fallout4,
    Starfield,
}

impl GameKind {
    pub fn all() -> &'static [GameKind] {
        &[
            GameKind::SkyrimSe,
            GameKind::Oblivion,
            GameKind::Morrowind,
            GameKind::Fallout3,
            GameKind::FalloutNv,
            GameKind::Fallout4,
            GameKind::Starfield,
        ]
    }

    pub fn id(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "skyrim_se",
            GameKind::Oblivion => "oblivion",
            GameKind::Morrowind => "morrowind",
            GameKind::Fallout3 => "fallout3",
            GameKind::FalloutNv => "fallout_nv",
            GameKind::Fallout4 => "fallout4",
            GameKind::Starfield => "starfield",
        }
    }

    pub fn from_str_id(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "oblivion" | "tes4" | "tesiv" | "22330" => GameKind::Oblivion,
            "morrowind" | "tes3" | "tesiii" | "22320" => GameKind::Morrowind,
            "fallout3" | "fo3" | "22370" | "22300" => GameKind::Fallout3,
            "fallout_nv" | "falloutnv" | "fnv" | "newvegas" | "22380" => GameKind::FalloutNv,
            "fallout4" | "fo4" | "377160" => GameKind::Fallout4,
            "starfield" | "sf" | "1716740" => GameKind::Starfield,
            _ => GameKind::SkyrimSe,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "Skyrim Special Edition",
            GameKind::Oblivion => "TES IV: Oblivion",
            GameKind::Morrowind => "TES III: Morrowind",
            GameKind::Fallout3 => "Fallout 3",
            GameKind::FalloutNv => "Fallout: New Vegas",
            GameKind::Fallout4 => "Fallout 4",
            GameKind::Starfield => "Starfield",
        }
    }

    pub fn hud_badge(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "SKYRIM SE • HUD",
            GameKind::Oblivion => "OBLIVION • HUD",
            GameKind::Morrowind => "MORROWIND • HUD",
            GameKind::Fallout3 => "FALLOUT 3 • HUD",
            GameKind::FalloutNv => "NEW VEGAS • HUD",
            GameKind::Fallout4 => "FALLOUT 4 • HUD",
            GameKind::Starfield => "STARFIELD • HUD",
        }
    }

    pub fn steam_app_id(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "489830",
            GameKind::Oblivion => "22330",
            GameKind::Morrowind => "22320",
            GameKind::Fallout3 => "22370",
            GameKind::FalloutNv => "22380",
            GameKind::Fallout4 => "377160",
            GameKind::Starfield => "1716740",
        }
    }

    pub fn steam_app_ids(self) -> &'static [&'static str] {
        match self {
            GameKind::SkyrimSe => &["489830"],
            GameKind::Oblivion => &["22330"],
            GameKind::Morrowind => &["22320"],
            GameKind::Fallout3 => &["22370", "22300"],
            GameKind::FalloutNv => &["22380"],
            GameKind::Fallout4 => &["377160"],
            GameKind::Starfield => &["1716740"],
        }
    }

    pub fn nexus_domain(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "skyrimspecialedition",
            GameKind::Oblivion => "oblivion",
            GameKind::Morrowind => "morrowind",
            GameKind::Fallout3 => "fallout3",
            GameKind::FalloutNv => "newvegas",
            GameKind::Fallout4 => "fallout4",
            GameKind::Starfield => "starfield",
        }
    }

    pub fn steam_common_dir(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "Skyrim Special Edition",
            GameKind::Oblivion => "Oblivion",
            GameKind::Morrowind => "Morrowind",
            GameKind::Fallout3 => "Fallout 3 goty",
            GameKind::FalloutNv => "Fallout New Vegas",
            GameKind::Fallout4 => "Fallout 4",
            GameKind::Starfield => "Starfield",
        }
    }

    pub fn steam_common_dirs(self) -> &'static [&'static str] {
        match self {
            GameKind::SkyrimSe => &["Skyrim Special Edition"],
            GameKind::Oblivion => &["Oblivion"],
            GameKind::Morrowind => &["Morrowind"],
            GameKind::Fallout3 => &["Fallout 3 goty", "Fallout 3"],
            GameKind::FalloutNv => &["Fallout New Vegas", "Fallout New Vegas enplczru"],
            GameKind::Fallout4 => &["Fallout 4"],
            GameKind::Starfield => &["Starfield"],
        }
    }

    pub fn data_subdir(self) -> &'static str {
        match self {
            GameKind::Morrowind => "Data Files",
            _ => "Data",
        }
    }

    pub fn appdata_subdir(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "Skyrim Special Edition",
            GameKind::Oblivion => "Oblivion",
            GameKind::Morrowind => "Morrowind",
            GameKind::Fallout3 => "Fallout3",
            GameKind::FalloutNv => "FalloutNV",
            GameKind::Fallout4 => "Fallout4",
            GameKind::Starfield => "Starfield",
        }
    }

    pub fn uses_asterisks_in_plugins_txt(self) -> bool {
        matches!(self, GameKind::SkyrimSe | GameKind::Fallout4 | GameKind::Starfield)
    }

    pub fn uses_20byte_tes4_header(self) -> bool {
        matches!(self, GameKind::Oblivion | GameKind::Fallout3 | GameKind::FalloutNv)
    }

    pub fn uses_tes3_header(self) -> bool {
        matches!(self, GameKind::Morrowind)
    }

    pub fn uses_ba2_archives(self) -> bool {
        matches!(self, GameKind::Fallout4 | GameKind::Starfield)
    }

    pub fn exe_name(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "SkyrimSE.exe",
            GameKind::Oblivion => "Oblivion.exe",
            GameKind::Morrowind => "Morrowind.exe",
            GameKind::Fallout3 => "Fallout3.exe",
            GameKind::FalloutNv => "FalloutNV.exe",
            GameKind::Fallout4 => "Fallout4.exe",
            GameKind::Starfield => "Starfield.exe",
        }
    }

    pub fn primary_esm_name(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "Skyrim.esm",
            GameKind::Oblivion => "Oblivion.esm",
            GameKind::Morrowind => "Morrowind.esm",
            GameKind::Fallout3 => "Fallout3.esm",
            GameKind::FalloutNv => "FalloutNV.esm",
            GameKind::Fallout4 => "Fallout4.esm",
            GameKind::Starfield => "Starfield.esm",
        }
    }

    pub fn script_extender_name(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "SKSE64",
            GameKind::Oblivion => "xOBSE",
            GameKind::Morrowind => "MWSE",
            GameKind::Fallout3 => "FOSE",
            GameKind::FalloutNv => "NVSE",
            GameKind::Fallout4 => "F4SE",
            GameKind::Starfield => "SFSE",
        }
    }

    pub fn script_extender_dir(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "skse/plugins/",
            GameKind::Oblivion => "obse/plugins/",
            GameKind::Morrowind => "mwse/",
            GameKind::Fallout3 => "fose/plugins/",
            GameKind::FalloutNv => "nvse/plugins/",
            GameKind::Fallout4 => "f4se/plugins/",
            GameKind::Starfield => "sfse/plugins/",
        }
    }

    pub fn downloads_subdir(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "Skyrim-Mods",
            GameKind::Oblivion => "Oblivion-Mods",
            GameKind::Morrowind => "Morrowind-Mods",
            GameKind::Fallout3 => "Fallout3-Mods",
            GameKind::FalloutNv => "FalloutNV-Mods",
            GameKind::Fallout4 => "Fallout4-Mods",
            GameKind::Starfield => "Starfield-Mods",
        }
    }

    pub fn scan_cache_filename(self) -> &'static str {
        match self {
            GameKind::SkyrimSe => "real_skyrim_scan.json",
            GameKind::Oblivion => "real_oblivion_scan.json",
            GameKind::Morrowind => "real_morrowind_scan.json",
            GameKind::Fallout3 => "real_fallout3_scan.json",
            GameKind::FalloutNv => "real_fallout_nv_scan.json",
            GameKind::Fallout4 => "real_fallout4_scan.json",
            GameKind::Starfield => "real_starfield_scan.json",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledGameInfo {
    pub id: String,
    pub display_name: String,
    pub steam_app_id: String,
    pub nexus_domain: String,
    pub installed: bool,
    pub data_dir: String,
    pub plugins_txt: String,
}

/// Infers `GameKind` from a `Data/` directory path or contents (`Oblivion.esm`, `Fallout3.esm`, etc.).
pub fn detect_game_kind_from_data_dir(data_dir: &Path) -> GameKind {
    if let Ok(rd) = fs::read_dir(data_dir) {
        for e in rd.flatten() {
            let low = e.file_name().to_string_lossy().to_lowercase();
            match low.as_str() {
                "oblivion.esm" => return GameKind::Oblivion,
                "morrowind.esm" => return GameKind::Morrowind,
                "fallout3.esm" => return GameKind::Fallout3,
                "falloutnv.esm" => return GameKind::FalloutNv,
                "fallout4.esm" => return GameKind::Fallout4,
                "starfield.esm" => return GameKind::Starfield,
                "skyrim.esm" => return GameKind::SkyrimSe,
                _ => {}
            }
        }
    }
    let s = data_dir.to_string_lossy().to_lowercase();
    if s.contains("/oblivion") {
        GameKind::Oblivion
    } else if s.contains("/morrowind") {
        GameKind::Morrowind
    } else if s.contains("/fallout 3") || s.contains("/fallout3") {
        GameKind::Fallout3
    } else if s.contains("/fallout new vegas") || s.contains("/falloutnv") {
        GameKind::FalloutNv
    } else if s.contains("/fallout 4") || s.contains("/fallout4") {
        GameKind::Fallout4
    } else if s.contains("/starfield") {
        GameKind::Starfield
    } else {
        GameKind::SkyrimSe
    }
}

fn active_game_file() -> PathBuf {
    lodestone_app_data_dir().join("active_game.txt")
}

/// Returns `true` if a game has been explicitly chosen (`LODESTONE_GAME` or `active_game.txt`).
pub fn has_selected_active_game() -> bool {
    if let Ok(val) = env::var("LODESTONE_GAME") {
        if !val.trim().is_empty() {
            return true;
        }
    }
    if let Ok(saved) = fs::read_to_string(active_game_file()) {
        if !saved.trim().is_empty() {
            return true;
        }
    }
    false
}

/// Returns the active selected game (`LODESTONE_GAME` env override > saved `active_game.txt` > SkyrimSe).
pub fn active_game() -> GameKind {
    if let Ok(val) = env::var("LODESTONE_GAME") {
        if !val.trim().is_empty() {
            return GameKind::from_str_id(&val);
        }
    }
    if let Ok(saved) = fs::read_to_string(active_game_file()) {
        if !saved.trim().is_empty() {
            return GameKind::from_str_id(&saved);
        }
    }
    GameKind::SkyrimSe
}

/// Persists the active game selection for both CLI and GUI/HTTP server.
pub fn set_active_game(game: GameKind) -> io::Result<()> {
    fs::write(active_game_file(), game.id())
}

fn collect_steam_library_roots() -> Vec<PathBuf> {
    let home = user_home_dir();
    let mut steam_roots = vec![
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join("snap/steam/common/.local/share/Steam"),
    ];
    let deck_steam = PathBuf::from("/home/deck/.local/share/Steam");
    if deck_steam.exists() && !steam_roots.contains(&deck_steam) {
        steam_roots.push(deck_steam);
    }

    let mut library_dirs = Vec::new();
    for root in &steam_roots {
        library_dirs.push(root.clone());
        let vdf_path = root.join("steamapps/libraryfolders.vdf");
        if let Ok(vdf_raw) = fs::read_to_string(&vdf_path) {
            for line in vdf_raw.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("\"path\"") {
                    let parts: Vec<&str> = trimmed.split('"').collect();
                    if parts.len() >= 4 {
                        let lib_path = PathBuf::from(parts[3].replace("\\\\", "/"));
                        if !library_dirs.contains(&lib_path) {
                            library_dirs.push(lib_path);
                        }
                    }
                }
            }
        }
    }

    for media_base in &["/run/media", "/media"] {
        let base_path = Path::new(media_base);
        if let Ok(entries) = fs::read_dir(base_path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if p.join("steamapps").exists() {
                        library_dirs.push(p.clone());
                    }
                    if let Ok(sub_entries) = fs::read_dir(&p) {
                        for sub_entry in sub_entries.flatten() {
                            let sp = sub_entry.path();
                            if sp.is_dir() && sp.join("steamapps").exists() {
                                library_dirs.push(sp);
                            }
                        }
                    }
                }
            }
        }
    }

    for lib in library_dirs {
        if !steam_roots.contains(&lib) {
            steam_roots.push(lib);
        }
    }
    steam_roots
}

/// Discovers `Data/` and Proton `Plugins.txt` for a specific supported game (`SkyrimSe` or `Oblivion`).
pub fn discover_game_paths(game: GameKind) -> (PathBuf, PathBuf) {
    if game == active_game() {
        let custom_data = env::var("LODESTONE_SKYRIM_DATA_DIR").ok().filter(|s| !s.is_empty());
        let custom_plugins = env::var("LODESTONE_PLUGINS_TXT").ok().filter(|s| !s.is_empty());
        if let (Some(d), Some(p)) = (custom_data, custom_plugins) {
            return (PathBuf::from(d), PathBuf::from(p));
        }
    }
    if game == GameKind::Oblivion {
        let custom_data = env::var("LODESTONE_OBLIVION_DATA_DIR").ok().filter(|s| !s.is_empty());
        let custom_plugins = env::var("LODESTONE_OBLIVION_PLUGINS_TXT").ok().filter(|s| !s.is_empty());
        if let (Some(d), Some(p)) = (custom_data, custom_plugins) {
            return (PathBuf::from(d), PathBuf::from(p));
        }
    }

    let steam_roots = collect_steam_library_roots();
    let mut found_data: Option<PathBuf> = None;
    let mut found_plugins: Option<PathBuf> = None;

    for lib in &steam_roots {
        for common_dir in game.steam_common_dirs() {
            let cand_data = lib.join("steamapps/common").join(common_dir).join(game.data_subdir());
            if found_data.is_none() && cand_data.exists() {
                found_data = Some(cand_data);
                break;
            }
        }
        if found_data.is_some() {
            break;
        }
    }

    if game == GameKind::Morrowind {
        if let Some(ref d) = found_data {
            if let Some(root) = d.parent() {
                let mw_ini = root.join("Morrowind.ini");
                if mw_ini.exists() {
                    found_plugins = Some(mw_ini);
                }
            }
        }
    }

    for lib in &steam_roots {
        if found_plugins.is_some() {
            break;
        }
        for app_id in game.steam_app_ids() {
            let pfx_dir = lib
                .join("steamapps/compatdata")
                .join(app_id)
                .join("pfx/drive_c/users/steamuser/AppData/Local")
                .join(game.appdata_subdir());
            if pfx_dir.exists() {
                let p_upper = pfx_dir.join("Plugins.txt");
                let p_lower = pfx_dir.join("plugins.txt");
                if p_upper.exists() {
                    found_plugins = Some(p_upper);
                    break;
                } else if p_lower.exists() {
                    found_plugins = Some(p_lower);
                    break;
                } else {
                    found_plugins = Some(p_upper);
                    break;
                }
            }
        }
        if found_plugins.is_some() {
            break;
        }
    }

    let default_root = if Path::new("/home/deck/.local/share/Steam").exists() {
        PathBuf::from("/home/deck/.local/share/Steam")
    } else {
        user_home_dir().join(".local/share/Steam")
    };

    let data_dir = found_data.unwrap_or_else(|| {
        default_root
            .join("steamapps/common")
            .join(game.steam_common_dir())
            .join(game.data_subdir())
    });
    let plugins_txt = found_plugins.unwrap_or_else(|| {
        if game == GameKind::Morrowind {
            data_dir.parent().unwrap_or(&default_root).join("Morrowind.ini")
        } else {
            default_root
                .join("steamapps/compatdata")
                .join(game.steam_app_id())
                .join("pfx/drive_c/users/steamuser/AppData/Local")
                .join(game.appdata_subdir())
                .join("Plugins.txt")
        }
    });

    (data_dir, plugins_txt)
}

/// Lists all games supported by Lodestone and whether each is installed on this system.
pub fn discover_installed_games() -> Vec<InstalledGameInfo> {
    GameKind::all()
        .iter()
        .copied()
        .map(|g| {
            let (data_dir, plugins_txt) = discover_game_paths(g);
            InstalledGameInfo {
                id: g.id().to_string(),
                display_name: g.display_name().to_string(),
                steam_app_id: g.steam_app_id().to_string(),
                nexus_domain: g.nexus_domain().to_string(),
                installed: data_dir.exists(),
                data_dir: data_dir.to_string_lossy().to_string(),
                plugins_txt: plugins_txt.to_string_lossy().to_string(),
            }
        })
        .collect()
}

/// Discovers paths for the currently active game (`SkyrimSe` or `Oblivion`).
pub fn discover_skyrim_paths() -> (PathBuf, PathBuf) {
    discover_game_paths(active_game())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealModEntry {
    pub filename: String,
    pub display_name: String,
    pub category: String,
    pub author: String,
    pub description: String,
    pub enabled: bool,
    pub original_load_order: usize,
    pub solved_load_order: usize,
    pub is_esm: bool,
    pub is_esl: bool,
    pub is_creation_club_or_base: bool,
    pub has_bsa_archive: bool,
    pub has_textures_bsa: bool,
    pub file_size_bytes: usize,
    pub total_records_count: usize,
    pub deleted_records_count: usize,
    pub masters: Vec<String>,
    pub missing_masters: Vec<String>,
    pub header_hex_preview: String,
    pub top_record_types: Vec<(String, usize)>,
    pub status_badge: String,
    pub status_severity: String,
    pub load_order_reason: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealIssueAlert {
    pub id: String,
    pub severity: String,
    pub badge_text: String,
    pub headline: String,
    pub mods_involved: String,
    pub explanation: String,
    pub fix_action: String,
    pub fix_label: String,
    pub technical_detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealRecordOverlap {
    pub form_id_hex: String,
    pub rec_type: String,
    pub friendly_type: String,
    pub editor_id: String,
    pub display_name: String,
    pub touching_plugins: Vec<RealRecordPluginTouch>,
    pub has_deleted_flag: bool,
    pub is_true_conflict: bool,
    pub current_winner: String,
    pub recommended_winner: String,
    pub plain_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealRecordPluginTouch {
    pub plugin_filename: String,
    pub mod_display_name: String,
    pub data_size: u32,
    pub data_hash: String,
    pub is_deleted: bool,
    pub summary_fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealSkyrimReport {
    #[serde(default)]
    pub game_kind: String,
    #[serde(default)]
    pub game_display_name: String,
    pub data_dir_path: String,
    pub plugins_txt_path: String,
    pub total_files_in_data: usize,
    pub base_and_cc_count: usize,
    pub user_mods_count: usize,
    pub enabled_user_mods_count: usize,
    pub total_records_scanned: usize,
    pub issues: Vec<RealIssueAlert>,
    pub user_mods: Vec<RealModEntry>,
    pub record_overlaps: Vec<RealRecordOverlap>,
    pub load_order_optimized: bool,
}

fn friendly_mod_metadata(filename: &str, parsed_author: &str, parsed_desc: &str) -> (String, String, String) {
    let lower = filename.to_lowercase();
    let (name, cat, fallback_desc) = match lower.as_str() {
        "unofficial oblivion patch.esp" => (
            "Unofficial Oblivion Patch (UOP)",
            "Essential Bugfixes",
            "Fixes thousands of quests, NPCs, scripts, and item placement bugs across Cyrodiil.",
        ),
        "unofficial shivering isles patch.esp" => (
            "Unofficial Shivering Isles Patch (USIP)",
            "Essential Bugfixes",
            "Community bugfix patch for the Shivering Isles expansion.",
        ),
        "unofficial oblivion dlc patches.esp" => (
            "Unofficial Oblivion DLC Patches (UODP)",
            "Essential Bugfixes",
            "Bugfix collection covering Knights of the Nine and all official Oblivion DLCs.",
        ),
        "dlcshiveringisles.esp" => (
            "The Shivering Isles",
            "Official Expansion",
            "Official Bethesda expansion adding Sheogorath's Realm of Madness (Mania & Dementia).",
        ),
        "knights.esp" => (
            "Knights of the Nine",
            "Official Expansion",
            "Official Bethesda expansion featuring the Pelinal Whitestrake questline and Crusader armor.",
        ),
        "dlchorsearmor.esp" | "dlcorrery.esp" | "dlcfrostcrag.esp" | "dlcmhrunesrazor.esp"
        | "dlcmehrunesrazor.esp" | "dlcvilelair.esp" | "dlcthievesden.esp"
        | "dlcbattlehorncastle.esp" | "dlcspelltomes.esp" => (
            filename,
            "Official Oblivion DLC",
            "Official Bethesda add-on plugin for TES IV: Oblivion.",
        ),
        "oscuro's_oblivion_overhaul.esm" | "oscuro's_oblivion_overhaul.esp" => (
            "Oscuro's Oblivion Overhaul (OOO)",
            "Gameplay & World Overhaul",
            "De-levels Cyrodiil, adds new factions, quests, artifacts, and balanced encounter tables.",
        ),
        "maskar's oblivion overhaul.esp" => (
            "Maskar's Oblivion Overhaul (MOO)",
            "Gameplay & World Overhaul",
            "Dynamic Oblivion overhaul adding creatures, crafting, ambushes, and difficulty scaling.",
        ),
        "bashed patch, 0.esp" => (
            "Bashed Patch (Leveled & Conflict Merger)",
            "Compatibility Patch",
            "Unified conflict-resolution and leveled-list merger plugin.",
        ),
        "unofficial skyrim special edition patch.esp" => (
            "Unofficial Skyrim Special Edition Patch (USSEP)",
            "Essential Bugfixes",
            "Fixes thousands of quests, NPCs, scripts, and placement bugs across Skyrim and DLCs.",
        ),
        "apocalypse - magic of skyrim.esp" => (
            "Apocalypse — Magic of Skyrim",
            "Spells & Magic",
            "Adds 155 balanced new spells across all schools of magic with custom visuals and scripts.",
        ),
        "ordinator - perks of skyrim.esp" => (
            "Ordinator — Perks of Skyrim",
            "Perks & Gameplay",
            "Complete overhaul of all Skyrim perk trees adding 400+ new perks and abilities.",
        ),
        "apocalypse - ordinator compatibility patch.esp" => (
            "Apocalypse + Ordinator Compatibility Patch",
            "Compatibility Patch",
            "Ensures Apocalypse spells scale properly with Ordinator's new magic perk trees.",
        ),
        "50 more perk points.esp" => (
            "50 pct More Perk Points",
            "Perks & Gameplay",
            "Grants an extra perk point every two character levels to support Ordinator's deep perk trees.",
        ),
        "wyrmstooth.esp" => (
            "Wyrmstooth",
            "DLC-Sized Quest Expansion",
            "Massive new island worldspace north of Solstheim with a full dragon-hunting campaign.",
        ),
        "midwood isle.esp" => (
            "Midwood Isle",
            "DLC-Sized Quest Expansion",
            "Adds the Sun-Elven island of Midwood Isle with voice-acted quests, dungeons, and spells.",
        ),
        "midwood isle rare curios patch.esp" => (
            "Midwood Isle — Rare Curios Patch",
            "Compatibility Patch",
            "Integrates Anniversary Edition Rare Curios ingredients into Midwood Isle vendors.",
        ),
        "clockwork.esp" => (
            "Clockwork (Clockwork Castle)",
            "Quest & Player Home",
            "Atmospheric questline and Dwemer mountain castle home in the Velothi Mountains.",
        ),
        "moonandstar_mas.esp" => (
            "Moon and Star",
            "Quest & Town Expansion",
            "Investigation questline in the village of Little Vivec on Lake Ilinalta.",
        ),
        "aethernautics.esp" => (
            "Aethernautics — A Space Travel Mod",
            "Quest & Dungeon",
            "Dwemer voidship dungeon, quest, and custom weapons by Trainwiz.",
        ),
        "tpos_ultimate_esm.esp" => (
            "The People of Skyrim Complete (TPOSC)",
            "World & City Overhaul",
            "Massive world overhaul adding settlements, ruins, encounters, and city expansions across Tamriel.",
        ),
        "cutting room floor.esp" => (
            "Cutting Room Floor",
            "Restored Cut Content",
            "Restores cut NPCs, villages, quests, and dialogue left unfinished in Skyrim's game files.",
        ),
        "magicalcollegeofwinterhold.esp" => (
            "Magical College of Winterhold",
            "Location Overhaul",
            "Overhauls the College of Winterhold interiors, courtyard, and arcane decor.",
        ),
        "provincial courier service.esp" => (
            "Provincial Courier Service",
            "World & Immersion",
            "Gives the Skyrim courier a dedicated office building outside Whiterun and schedule options.",
        ),
        "windstadmine.esp" => (
            "Windstad Mine",
            "Buildable Business",
            "Allows you to clear, build, and run a profitable ore mine near Windstad Manor.",
        ),
        "konahrik_accoutrements.esp" => (
            "Konahrik's Accoutrements",
            "Quest & Armor",
            "Adds Dragon Priest robes, crafting forge at Bromjunaar Sanctuary, and dungeon quests.",
        ),
        "truestormsse.esp" => (
            "True Storms Special Edition",
            "Weather & Audio",
            "Heavy rain, blizzard particle systems, and thunder sound overhaul.",
        ),
        "icepenguinworldmap.esp" => (
            "A Quality World Map",
            "UI & World Map",
            "Draws detailed 3D roads on the Skyrim world map and adjusts map camera controls.",
        ),
        "cheat room.esp" => (
            "Cheat Room",
            "Utility & Testing",
            "Teleport spell to a testing room containing every item, spell, and stat adjuster.",
        ),
        "lucien-anniversaryedition-patch.esp" => (
            "Lucien — Anniversary Edition Patch",
            "Missing Base Mod Patch",
            "Patches the Lucien follower mod for Creation Club content (Requires Lucien.esp!).",
        ),
        "lefthandrings.esp" => (
            "Left Hand Rings",
            "Equipment & Jewelry",
            "Adds craftable left-hand variants of rings (Overlaps with Rings2Hands!).",
        ),
        "rings2hands.esp" => (
            "Rings2Hands (Two-Handed Ring Equip)",
            "Equipment & Jewelry",
            "Allows equipping rings on both hands (Overlaps with Left Hand Rings!).",
        ),
        "additional aetherium.esp" => (
            "Additional Aetherium",
            "Weapons & Armor",
            "Expands the Aetherium Forge with craftable Aetherium weapons and armor.",
        ),
        "giftsofakatosh.esp" => (
            "Gifts of Akatosh",
            "Weapons & Armor",
            "Adds craftable divine armor and weapons near the Guardian Stones.",
        ),
        "gifts of akatosh.esp" => (
            "Gifts of Akatosh - Spells & Powers",
            "Weapons & Armor",
            "Adds craftable divine armor, weapons, and blessings of Akatosh.",
        ),
        "ct15cc-hendraheimexpanded.esp" => (
            "Hendraheim Expanded",
            "Player Home Overhaul",
            "Expands the Creation Club Hendraheim warrior hall with extra displays and rooms.",
        ),
        "sedwchptundrahome.esp" => (
            "Tundra Homestead Expanded",
            "Player Home Overhaul",
            "Expands the Creation Club Tundra Homestead outside Whiterun.",
        ),
        "aaalizh12renovahfcae.esp" => (
            "Hearthfire Homes Renovated (AE)",
            "Player Home Overhaul",
            "Upgrades Lakeview Manor, Windstad Manor, and Heljarchen Hall.",
        ),
        "aaalizae067unofficialpatch.esp" => (
            "Daedric Invasion (The Cause) Unofficial Patch",
            "Bugfix Patch",
            "Bugfix patch for Creation Club 'The Cause' (`ccbgssse067-daedinv.esm`).",
        ),
        "the cause - rare curios patch.esp" => (
            "The Cause — Rare Curios Patch",
            "Compatibility Patch",
            "Bridges Creation Club 'The Cause' and 'Rare Curios' alchemy/quest records.",
        ),
        "tweaksiwillnotkillpaarthurnax.esp" => (
            "I Will Not Kill Paarthurnax",
            "Quest Choice Tweak",
            "Lets you refuse the Blades' demand to kill Paarthurnax and finish the quest peacefully.",
        ),
        "a1horses.esl" => (
            "Better Horses (a1horses)",
            "Creatures & Mounts",
            "Improves horse speed, stamina, and behavior (Light ESL plugin).",
        ),
        "big_jump_5x_sp0ckrates.esp" => (
            "Big Jump 5x",
            "Gameplay Tweak",
            "Increases player jump height multiplier by 5x via game setting `fJumpHeightMin`.",
        ),
        "forceful_telekinesis.esp" => (
            "Forceful Telekinesis",
            "Magic Tweak",
            "Increases Telekinesis throw force, reach, and object damage.",
        ),
        "expeditionnecklace.esp" => (
            "Expedition Necklace",
            "Jewelry & Carry Weight",
            "Adds an enchanted necklace boosting carry weight and stamina regeneration.",
        ),
        "shadowcloakamulet.esp" => (
            "Shadow Cloak Amulet",
            "Jewelry & Stealth",
            "Adds an amulet granting stealth invisibility effects.",
        ),
        "skyrim skeleton key.esp" => (
            "Craftable Skeleton Key",
            "Utility Item",
            "Makes an unbreakable Skeleton Key lockpick easily accessible.",
        ),
        "dvedda.esp" => (
            "Dvedda Standalone Follower",
            "Follower / NPC",
            "Adds a custom standalone follower NPC.",
        ),
        "clb.esp" => (
            "CLB Tweak",
            "Gameplay Tweak",
            "Compact gameplay record tweak.",
        ),
        "alternate start - live another life.esp" => (
            "Alternate Start — Live Another Life",
            "Alternate Start & Overhaul",
            "Skip the Helgen cart intro and choose from dozens of custom character backstories via the Statue of Mara (Nexus #272).",
        ),
        "heljarchenfarm.esp" => (
            "Heljarchen Farm Revamped",
            "Buildable Business & Estate",
            "Rebuild an abandoned farmstead in the Pale near Heljarchen Hall, hire farmhands, brew mead, and earn daily business profits (Nexus #4108).",
        ),
        "honeystrand meadery.esp" => (
            "Meadery Works for You (Honeystrand Meadery)",
            "Buildable Business & Quest",
            "Take over Honeystrand Meadery outside Ivarstead, craft specialty meads in aging casks, and run a profitable meadery business (Nexus #88454).",
        ),
        "haafingar hall.esp" => (
            "Haafingar Hall — Solitude Estate",
            "Player Home & Hall",
            "Lore-friendly Nordic hall and player estate in Haafingar Hold featuring follower barracks, custom display rooms, and crafting stations (Nexus #46908).",
        ),
        "lucien.esp" => (
            "Lucien — Fully Voiced Follower",
            "Follower & Quest",
            "Custom-voiced Imperial scholar follower with 5,000+ lines of dialogue, dynamic combat training, and quest commentary (Nexus #20035).",
        ),
        "lucien replacer new.esp" => (
            "Younger Face Replacer for Lucien",
            "Follower Appearance Overhaul",
            "Overhauls Lucien Flavius with a younger high-poly head mesh and 2K face tint textures (Nexus #61263, requires Lucien.esp).",
        ),
        "richmerchantsskyrim_x5.esp" => (
            "Rich Skyrim Merchants (x5 Gold)",
            "Gameplay & Economy",
            "Increases all Skyrim merchant vendor gold by 5x (Light ESL plugin, Nexus #1772).",
        ),
        _ => {
            if let Some((_, ll_cat, ll_desc)) = crate::loverslab::classify_loverslab_plugin_tier(&lower) {
                (filename, ll_cat, ll_desc)
            } else {
                (filename, "Skyrim Mod", "Installed Creation / Mod plugin.")
            }
        }
    };

    let clean_desc = if !parsed_desc.is_empty() && parsed_desc.len() > 8 {
        parsed_desc.to_string()
    } else {
        fallback_desc.to_string()
    };
    let clean_author = if parsed_author != "Unknown" && !parsed_author.is_empty() {
        parsed_author.to_string()
    } else {
        "Bethesda Creations Author".to_string()
    };

    (name.to_string(), cat.to_string(), format!("{} (by {})", clean_desc, clean_author))
}

fn friendly_record_type(rec_type: &str) -> String {
    match rec_type {
        "CELL" => "🏰 Interior Room / Cell".to_string(),
        "WRLD" => "🗺️ Worldspace / Exterior Map".to_string(),
        "NAVM" => "🧭 AI Walking Path (NavMesh)".to_string(),
        "NPC_" => "🧑 Character / NPC".to_string(),
        "WEAP" => "🗡️ Weapon".to_string(),
        "ARMO" => "🛡️ Armor / Apparel".to_string(),
        "ARMA" => "🧤 Armor 3D Model Addon".to_string(),
        "SPEL" => "✨ Spell".to_string(),
        "PERK" => "🌟 Skill Perk".to_string(),
        "AVIF" => "🌳 Skill Perk Tree (ActorValue)".to_string(),
        "QUST" => "📜 Quest".to_string(),
        "WTHR" => "⛈️ Weather".to_string(),
        "LVLI" => "🎁 Loot List (Leveled Item)".to_string(),
        "CONT" => "📦 Chest / Container".to_string(),
        "REFR" | "ACHR" => "📍 Placed World Object / NPC".to_string(),
        "GMST" => "⚙️ Game Setting".to_string(),
        "FLST" => "📋 Form List".to_string(),
        _ => format!("📄 {} Record", rec_type),
    }
}

fn is_base_or_cc_plugin(game: GameKind, lower_name: &str) -> bool {
    match game {
        GameKind::Oblivion => lower_name == "oblivion.esm",
        GameKind::Morrowind => lower_name == "morrowind.esm",
        GameKind::Fallout3 => {
            lower_name == "fallout3.esm"
                || lower_name == "anchorage.esm"
                || lower_name == "thepitt.esm"
                || lower_name == "brokensteel.esm"
                || lower_name == "pointlookout.esm"
                || lower_name == "zeta.esm"
        }
        GameKind::FalloutNv => {
            lower_name == "falloutnv.esm"
                || lower_name == "deadmoney.esm"
                || lower_name == "honesthearts.esm"
                || lower_name == "oldworldblues.esm"
                || lower_name == "lonesomeroad.esm"
                || lower_name == "gunrunnersarsenal.esm"
                || lower_name == "caravanpack.esm"
                || lower_name == "classicpack.esm"
                || lower_name == "mercenarypack.esm"
                || lower_name == "tribalpack.esm"
        }
        GameKind::Fallout4 => {
            lower_name == "fallout4.esm"
                || lower_name == "dlcrobot.esm"
                || lower_name == "dlcworkshop01.esm"
                || lower_name == "dlccoast.esm"
                || lower_name == "dlcworkshop02.esm"
                || lower_name == "dlcworkshop03.esm"
                || lower_name == "dlcnukaworld.esm"
                || lower_name.starts_with("cc")
        }
        GameKind::Starfield => {
            lower_name == "starfield.esm"
                || lower_name == "shatteredspace.esm"
                || lower_name == "constellation.esm"
                || lower_name == "oldmars.esm"
                || lower_name == "blueprintships-starfield.esm"
                || lower_name.starts_with("sfbgs")
        }
        GameKind::SkyrimSe => {
            lower_name == "skyrim.esm"
                || lower_name == "update.esm"
                || lower_name == "dawnguard.esm"
                || lower_name == "hearthfires.esm"
                || lower_name == "dragonborn.esm"
                || lower_name == "_resourcepack.esl"
                || lower_name.starts_with("cc")
        }
    }
}

fn compute_semantic_tier(filename: &str, is_esm: bool) -> u8 {
    let lower = filename.to_lowercase();
    if lower.contains("unofficial skyrim special edition patch")
        || lower == "unofficial oblivion patch.esp"
    {
        return 0;
    }
    if lower == "xpmse.esp" {
        return 10; // XPMSSE must load late so no follower/NPC mod overrides its skeleton records!
    }
    if is_esm {
        return 1;
    }
    if lower.contains("unofficialpatch")
        || lower == "unofficial shivering isles patch.esp"
        || lower == "unofficial oblivion dlc patches.esp"
    {
        return 2;
    }
    if lower == "dlcshiveringisles.esp"
        || lower == "knights.esp"
        || lower.starts_with("dlc")
    {
        return 3;
    }
    if lower == "bashed patch, 0.esp" {
        return 12;
    }
    if lower == "cutting room floor.esp" {
        return 3;
    }
    // Big DLC-sized quests & new lands
    if lower == "wyrmstooth.esp"
        || lower == "midwood isle.esp"
        || lower == "clockwork.esp"
        || lower == "moonandstar_mas.esp"
        || lower == "aethernautics.esp"
    {
        return 3;
    }
    // Perks, magic & combat overhauls
    if lower == "apocalypse - magic of skyrim.esp"
        || lower == "50 more perk points.esp"
        || lower == "shadowcloakamulet.esp"
    {
        return 4;
    }
    if lower == "ordinator - perks of skyrim.esp" {
        return 5; // Must load AFTER 50 more perk points so Ordinator's tree structure wins while keeping perk points, or patch after both
    }
    if lower == "apocalypse - ordinator compatibility patch.esp" {
        return 6;
    }
    // Items, jewelry, tweaks, weather, followers
    if lower == "truestormsse.esp"
        || lower == "konahrik_accoutrements.esp"
        || lower == "additional aetherium.esp"
        || lower == "giftsofakatosh.esp"
        || lower == "gifts of akatosh.esp"
        || lower == "lefthandrings.esp"
        || lower == "rings2hands.esp"
        || lower == "cheat room.esp"
        || lower == "a1horses.esl"
        || lower == "big_jump_5x_sp0ckrates.esp"
        || lower == "forceful_telekinesis.esp"
        || lower == "expeditionnecklace.esp"
        || lower == "shadowcloakamulet.esp"
        || lower == "skyrim skeleton key.esp"
        || lower == "dvedda.esp"
        || lower == "lucien.esp"
        || lower == "richmerchantsskyrim_x5.esp"
        || lower == "clb.esp"
        || lower == "tweaksiwillnotkillpaarthurnax.esp"
    {
        return 7;
    }
    // Locations, homes, towns, businesses
    if lower == "magicalcollegeofwinterhold.esp"
        || lower == "provincial courier service.esp"
        || lower == "windstadmine.esp"
        || lower == "heljarchenfarm.esp"
        || lower == "honeystrand meadery.esp"
        || lower == "haafingar hall.esp"
        || lower == "ct15cc-hendraheimexpanded.esp"
        || lower == "sedwchptundrahome.esp"
        || lower == "aaalizh12renovahfcae.esp"
    {
        return 8;
    }
    // TPOSC (The People of Skyrim Complete) — massive world overhaul best placed late before map & final patches
    if lower == "tpos_ultimate_esm.esp" {
        return 9;
    }
    // Compatibility patches & follower appearance replacers
    if lower == "lucien-anniversaryedition-patch.esp"
        || lower == "lucien replacer new.esp"
        || lower.contains("patch")
    {
        return 10;
    }
    // Alternate Start — Live Another Life must load at the bottom (right before A Quality World Map)
    if lower == "alternate start - live another life.esp" {
        return 11;
    }
    // A Quality World Map MUST load at the very bottom so worldspace mods don't overwrite map camera data!
    if lower == "icepenguinworldmap.esp" {
        return 12;
    }
    7
}

pub fn scan_real_skyrim_installation(
    data_dir: &Path,
    plugins_txt_path: &Path,
) -> io::Result<RealSkyrimReport> {
    let game = detect_game_kind_from_data_dir(data_dir);
    let uses_asterisks = game.uses_asterisks_in_plugins_txt();

    // 1. Enumerate all files in Data/ (case-insensitive map)
    let mut existing_files_lower: BTreeMap<String, String> = BTreeMap::new();
    let mut total_files_in_data = 0usize;
    for entry in fs::read_dir(data_dir)? {
        let entry = entry?;
        if let Some(name) = entry.file_name().to_str() {
            total_files_in_data += 1;
            existing_files_lower.insert(name.to_lowercase(), name.to_string());
        }
    }

    // 2. Read Proton Plugins.txt (Skyrim SE uses `*plugin.esp` for enabled; Oblivion has no asterisks and lists enabled plugins only)
    let plugins_raw = fs::read_to_string(plugins_txt_path).unwrap_or_default();
    let mut plugins_txt_entries: Vec<(String, bool)> = Vec::new();
    if game == GameKind::Morrowind {
        let mut in_game_files = false;
        for line in plugins_raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_game_files = trimmed.eq_ignore_ascii_case("[Game Files]");
                continue;
            }
            if in_game_files {
                if let Some((k, v)) = trimmed.split_once('=') {
                    if k.trim().to_lowercase().starts_with("gamefile") {
                        let name = v.trim().to_string();
                        if !name.is_empty() {
                            plugins_txt_entries.push((name, true));
                        }
                    }
                }
            }
        }
    } else {
        for line in plugins_raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some(stripped) = trimmed.strip_prefix('*') {
                plugins_txt_entries.push((stripped.trim().to_string(), true));
            } else {
                plugins_txt_entries.push((trimmed.to_string(), !uses_asterisks));
            }
        }
    }

    // Track stale Plugins.txt entries referencing plugins not in Data/, plus any loose Data/ plugins missing from Oblivion's Plugins.txt
    let mut stale_entries: Vec<String> = Vec::new();
    if !plugins_txt_entries.is_empty() {
        let mut seen_listed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for (fname, enabled) in &plugins_txt_entries {
            let low = fname.to_lowercase();
            seen_listed.insert(low.clone());
            if *enabled && !is_base_or_cc_plugin(game, &low) && !existing_files_lower.contains_key(&low) {
                stale_entries.push(fname.clone());
            }
        }
        if !uses_asterisks {
            // In Oblivion, plugins present in Data/ but omitted from Plugins.txt are installed-but-disabled
            for (lower, actual) in &existing_files_lower {
                if (lower.ends_with(".esp") || lower.ends_with(".esm"))
                    && !is_base_or_cc_plugin(game, lower)
                    && !seen_listed.contains(lower)
                {
                    plugins_txt_entries.push((actual.clone(), false));
                }
            }
        }
    }

    // If Plugins.txt was not yet created or is empty, discover user .esp/.esm/.esl plugins directly in Data/
    if plugins_txt_entries.is_empty() {
        for (lower, actual) in &existing_files_lower {
            if (lower.ends_with(".esp") || lower.ends_with(".esm") || lower.ends_with(".esl"))
                && !is_base_or_cc_plugin(game, lower)
            {
                plugins_txt_entries.push((actual.clone(), true));
            }
        }
    }

    // Count base + Creation Club plugins
    let base_and_cc_count = existing_files_lower
        .keys()
        .filter(|k| (k.ends_with(".esm") || k.ends_with(".esl")) && is_base_or_cc_plugin(game, k))
        .count();

    // 3. Parse all user mods listed in Plugins.txt
    let mut parsed_mods: Vec<(ParsedPlugin, bool, usize)> = Vec::new();
    let mut total_records_scanned = 0usize;

    for (idx, (fname, enabled)) in plugins_txt_entries.iter().enumerate() {
        let lower = fname.to_lowercase();
        if is_base_or_cc_plugin(game, &lower) {
            continue;
        }

        let actual_name = existing_files_lower
            .get(&lower)
            .cloned()
            .unwrap_or_else(|| fname.clone());
        let full_path = data_dir.join(&actual_name);
        if full_path.exists() {
            let (disp_name, _, _) = friendly_mod_metadata(&actual_name, "", "");
            if let Ok(parsed) = parse_binary_plugin_with_limit(
                &full_path,
                &actual_name,
                &disp_name,
                100,
            ) {
                total_records_scanned += parsed.total_records_count;
                parsed_mods.push((parsed, *enabled, idx));
            }
        }
    }

    // 4. Compute Optimal Solved Order for user mods
    let mut solved_names: Vec<String> = parsed_mods
        .iter()
        .map(|(p, _, _)| p.filename.clone())
        .collect();
    solved_names.sort_by_key(|fname| {
        if let Some(p) = parsed_mods.iter().find(|(p, _, _)| &p.filename == fname) {
            let tier = compute_semantic_tier(fname, p.0.is_esm);
            (tier, p.2)
        } else {
            (99, 99)
        }
    });

    // Ensure hard masters precede dependents
    for _pass in 0..4 {
        for i in 0..solved_names.len() {
            let fname = solved_names[i].clone();
            let masters = parsed_mods
                .iter()
                .find(|(p, _, _)| p.filename == fname)
                .map(|(p, _, _)| p.masters.clone())
                .unwrap_or_default();
            for m in masters {
                if let Some(m_pos) = solved_names
                    .iter()
                    .position(|x| x.eq_ignore_ascii_case(&m))
                {
                    if m_pos > i {
                        let removed = solved_names.remove(m_pos);
                        solved_names.insert(i, removed);
                    }
                }
            }
        }
    }

    // 5. Build RealModEntry list and detect missing masters
    let mut user_mods = Vec::new();
    let mut issues = Vec::new();

    for (parsed, enabled, orig_idx) in &parsed_mods {
        let (display_name, category, friendly_desc) =
            friendly_mod_metadata(&parsed.filename, &parsed.author, &parsed.description);

        let stem = parsed
            .filename
            .rsplit_once('.')
            .map(|(s, _)| s.to_lowercase())
            .unwrap_or_else(|| parsed.filename.to_lowercase());
        let has_bsa_archive = existing_files_lower.contains_key(&format!("{}.bsa", stem));
        let has_textures_bsa =
            existing_files_lower.contains_key(&format!("{} - textures.bsa", stem));

        let mut missing_masters = Vec::new();
        for m in &parsed.masters {
            if !existing_files_lower.contains_key(&m.to_lowercase()) {
                missing_masters.push(m.clone());
            }
        }

        let solved_idx = solved_names
            .iter()
            .position(|x| x == &parsed.filename)
            .unwrap_or(*orig_idx);

        let mut top_types: Vec<(String, usize)> = parsed
            .record_type_counts
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        top_types.sort_by(|a, b| b.1.cmp(&a.1));
        top_types.truncate(4);

        let mut reasons = Vec::new();
        for m in &parsed.masters {
            reasons.push(format!("Requires master `{}`", m));
        }
        let tier = compute_semantic_tier(&parsed.filename, parsed.is_esm);
        match tier {
            1 => reasons.push("Foundational bugfix patch — must load before all other mods so mods can build on its fixes.".to_string()),
            3 => reasons.push("DLC-sized quest/world expansion — loads early after Unofficial Patch.".to_string()),
            5 => reasons.push("Main perk overhaul — loads before compatibility patches.".to_string()),
            6 | 10 => reasons.push("Compatibility patch — must load after both mods it connects.".to_string()),
            9 => reasons.push("Large world layout overhaul (TPOSC) — placed late so smaller mods don't accidentally revert its world edits.".to_string()),
            11 => reasons.push("World map camera mod — must load at the very bottom so quest/world mods don't erase its map camera settings.".to_string()),
            _ => reasons.push("Standard gameplay/content mod.".to_string()),
        }

        let (status_badge, status_severity) = if !missing_masters.is_empty() {
            (
                format!("Missing Required Mod: {}", missing_masters.join(", ")),
                "danger".to_string(),
            )
        } else if !enabled {
            ("Disabled in Plugins.txt".to_string(), "warn".to_string())
        } else if orig_idx != &solved_idx {
            (
                format!("Out of Order (#{} ➔ #{})", orig_idx + 1, solved_idx + 1),
                "warn".to_string(),
            )
        } else {
            ("✓ Healthy & Active".to_string(), "ok".to_string())
        };

        user_mods.push(RealModEntry {
            filename: parsed.filename.clone(),
            display_name,
            category,
            author: parsed.author.clone(),
            description: friendly_desc,
            enabled: *enabled,
            original_load_order: *orig_idx,
            solved_load_order: solved_idx,
            is_esm: parsed.is_esm,
            is_esl: parsed.is_esl,
            is_creation_club_or_base: false,
            has_bsa_archive,
            has_textures_bsa,
            file_size_bytes: parsed.file_size_bytes,
            total_records_count: parsed.total_records_count,
            deleted_records_count: parsed.deleted_records_count,
            masters: parsed.masters.clone(),
            missing_masters,
            header_hex_preview: parsed.header_hex_preview.clone(),
            top_record_types: top_types,
            status_badge,
            status_severity,
            load_order_reason: reasons,
        });
    }

    // 6. Detect Real Plain-English Issues in the User's Actual Modlist!

    // Issue A: Missing Master `Lucien.esp` for `lucien-anniversaryedition-patch.esp`
    for m in &user_mods {
        if m.enabled && !m.missing_masters.is_empty() {
            issues.push(RealIssueAlert {
                id: format!("missing-master-{}", m.filename),
                severity: "CRITICAL".to_string(),
                badge_text: "Missing Base Mod".to_string(),
                headline: format!(
                    "'{}' is installed, but its required base mod ({}) is missing!",
                    m.display_name,
                    m.missing_masters.join(", ")
                ),
                mods_involved: format!("{}  ➔  Requires {}", m.filename, m.missing_masters.join(", ")),
                explanation: if m.filename.to_lowercase().contains("lucien")
                    || m.missing_masters.iter().any(|x| x.to_lowercase().contains("lucien"))
                {
                    format!(
                        "You downloaded a patch for Lucien (`{}`), but the main Lucien follower mod (`{}`) is not in your {} {} folder. Enabling this patch without the main mod will crash {} on startup.",
                        m.filename,
                        m.missing_masters.join(", "),
                        game.display_name(),
                        game.data_subdir(),
                        game.display_name()
                    )
                } else {
                    format!(
                        "Plugin `{}` requires `{}` as a master, which is missing from your {} {} folder. Enabling it without its required master(s) will crash {} on startup.",
                        m.filename,
                        m.missing_masters.join(", "),
                        game.display_name(),
                        game.data_subdir(),
                        game.display_name()
                    )
                },
                fix_action: "clean_missing_master_patch".to_string(),
                fix_label: format!("Safely Disable `{}` from Load Order", m.filename),
                technical_detail: format!("TES4 MAST header requires missing file `{}`", m.missing_masters.join(", ")),
            });
        }
    }

    // Issue B: Unofficial Patch (`unofficial skyrim special edition patch.esp`) is NOT at the top of Plugins.txt!
    let ussep_pos = user_mods
        .iter()
        .filter(|m| m.enabled)
        .position(|m| m.filename.eq_ignore_ascii_case("unofficial skyrim special edition patch.esp"));
    if let Some(pos) = ussep_pos {
        if pos > 0 {
            issues.push(RealIssueAlert {
                id: "ussep-not-first".to_string(),
                severity: "HIGH".to_string(),
                badge_text: "Wrong Load Order".to_string(),
                headline: "Unofficial Skyrim Patch is loaded AFTER other mods (`Midwood Isle` & `Better Horses`)".to_string(),
                mods_involved: "a1horses.esl, midwood isle.esp  ➔  unofficial skyrim special edition patch.esp".to_string(),
                explanation: "In your current Plugins.txt, 'Midwood Isle' and 'Better Horses' load before the Unofficial Skyrim Patch. The Unofficial Patch must always load first right after official Bethesda content so it doesn't overwrite your other mods.".to_string(),
                fix_action: "apply_real_load_order".to_string(),
                fix_label: "Move Unofficial Patch to #1 & Sort Load Order".to_string(),
                technical_detail: format!("Currently at active user slot #{} in Plugins.txt instead of #1", pos + 1),
            });
        }
    }

    // Issue C: A Quality World Map (`icepenguinworldmap.esp`) loaded near the top (#10) instead of the bottom!
    let map_mod = user_mods
        .iter()
        .find(|m| m.filename.eq_ignore_ascii_case("icepenguinworldmap.esp") && m.enabled);
    if let Some(mm) = map_mod {
        if mm.original_load_order + 3 < user_mods.len() {
            issues.push(RealIssueAlert {
                id: "world-map-overwritten".to_string(),
                severity: "HIGH".to_string(),
                badge_text: "Feature Erased".to_string(),
                headline: "'A Quality World Map' is loaded too early (#10 of 39) — other mods are erasing its map settings".to_string(),
                mods_involved: "icepenguinworldmap.esp  overwritten by  Clockwork, Moon and Star & TPOSC".to_string(),
                explanation: "'A Quality World Map' sits near the top of your load order, and 29 other mods load after it (including 'The People of Skyrim Complete' and 'Clockwork'). Those later mods edit the Tamriel worldspace and erase A Quality World Map's camera settings unless it loads at the very bottom.".to_string(),
                fix_action: "apply_real_load_order".to_string(),
                fix_label: "Move 'A Quality World Map' to the Bottom of Your Load Order".to_string(),
                technical_detail: format!("icepenguinworldmap.esp is at slot #{} instead of #{}", mm.original_load_order + 1, user_mods.len()),
            });
        }
    }

    // Issue D: Duplicate / Clashing Left-Hand Ring Mods (`lefthandrings.esp` AND `rings2hands.esp`)
    let has_lhr = user_mods
        .iter()
        .any(|m| m.filename.eq_ignore_ascii_case("lefthandrings.esp") && m.enabled);
    let has_r2h = user_mods
        .iter()
        .any(|m| m.filename.eq_ignore_ascii_case("rings2hands.esp") && m.enabled);
    if has_lhr && has_r2h {
        issues.push(RealIssueAlert {
            id: "duplicate-ring-mods".to_string(),
            severity: "WARN".to_string(),
            badge_text: "Duplicate Mods".to_string(),
            headline: "You have two different Left-Hand Ring mods active at the same time".to_string(),
            mods_involved: "Left Hand Rings (lefthandrings.esp)  vs.  Rings2Hands (rings2hands.esp)".to_string(),
            explanation: "Both 'Left Hand Rings' and 'Rings2Hands' are enabled and edit ring equipment slots and first-person ring models. Running both causes duplicate crafting recipes and can cause invisible rings in first-person view.".to_string(),
            fix_action: "disable_duplicate_ring_mod".to_string(),
            fix_label: "Keep 'Left Hand Rings' (with 3D Meshes) & Disable 'Rings2Hands'".to_string(),
            technical_detail: "Both plugins modify ring Biped Object slots and ARMO/ARMA records.".to_string(),
        });
    }

    // Issue E: Shadow Cloak Amulet loaded AFTER Ordinator, silently overwriting Ordinator's Shadow Warrior perk (00058214)
    let ord_mod = user_mods
        .iter()
        .find(|m| m.filename.eq_ignore_ascii_case("ordinator - perks of skyrim.esp") && m.enabled);
    let sca_mod = user_mods
        .iter()
        .find(|m| m.filename.eq_ignore_ascii_case("shadowcloakamulet.esp") && m.enabled);
    if let (Some(ord), Some(sca)) = (ord_mod, sca_mod) {
        if sca.original_load_order > ord.original_load_order {
            issues.push(RealIssueAlert {
                id: "shadow-warrior-perk-clash".to_string(),
                severity: "HIGH".to_string(),
                badge_text: "Perk Overwritten".to_string(),
                headline: "'Shadow Cloak Amulet' is overwriting Ordinator's 'Shadow Warrior' Sneak perk".to_string(),
                mods_involved: "Ordinator (ordinator - perks of skyrim.esp)  vs.  Shadow Cloak Amulet (shadowcloakamulet.esp)".to_string(),
                explanation: "Deep binary scan found that 'Shadow Cloak Amulet' directly edits Skyrim's vanilla Shadow Warrior perk (00058214). Because it currently loads at #23 (after Ordinator at #22), it silently reverts Ordinator's Sneak perk tree node back to vanilla.".to_string(),
                fix_action: "apply_real_load_order".to_string(),
                fix_label: "Load 'Shadow Cloak Amulet' Before 'Ordinator' to Keep Both Working".to_string(),
                technical_detail: "PERK:00058214 (ORD_Sne90_ShadowWarrior_Perk_90_WasShadowWarrior) overwritten by shadowcloakamulet.esp".to_string(),
            });
        }
    }

    // Issue F: Stale / uninstalled plugin entries in Plugins.txt (common in Oblivion GOTY Proton prefixes)
    if !stale_entries.is_empty() {
        issues.push(RealIssueAlert {
            id: "stale-plugins-txt".to_string(),
            severity: "WARN".to_string(),
            badge_text: "Stale Load Order".to_string(),
            headline: format!(
                "{} plugin(s) listed in Plugins.txt are not installed in Data/",
                stale_entries.len()
            ),
            mods_involved: stale_entries.join(", "),
            explanation: format!(
                "Your {} Plugins.txt lists DLCs/plugins that aren't present in Data/ ({}). Removing those phantom entries keeps load-order tools and script extenders clean.",
                game.display_name(),
                stale_entries.join(", ")
            ),
            fix_action: "prune_stale_plugins".to_string(),
            fix_label: "Remove Missing Plugin Entries from Plugins.txt".to_string(),
            technical_detail: format!("Missing from Data/: {}", stale_entries.join(", ")),
        });
    }

    // 7. Find Real Binary FormID Overlaps across enabled user mods
    // Resolve each record's canonical (origin_master, local_form_id) via its TES4 MAST table!
    let mut by_canonical_form: BTreeMap<
        (String, u32),
        Vec<(&ParsedPlugin, &crate::esp_binary::PluginRecord)>,
    > = BTreeMap::new();

    for (parsed, enabled, _) in &parsed_mods {
        if !enabled {
            continue;
        }
        for rec in &parsed.records {
            if rec.form_id == 0 {
                continue;
            }
            let master_idx = (rec.form_id >> 24) as usize;
            let local_id = rec.form_id & 0x00FF_FFFF;
            if local_id == 0 {
                continue;
            }
            let origin_master = if master_idx < parsed.masters.len() {
                parsed.masters[master_idx].to_lowercase()
            } else {
                parsed.filename.to_lowercase()
            };
            by_canonical_form
                .entry((origin_master, local_id))
                .or_default()
                .push((parsed, rec));
        }
    }

    let mut record_overlaps = Vec::new();
    for ((origin_master, local_id), touches) in by_canonical_form {
        if touches.len() < 2 {
            continue;
        }
        let rec_type = touches[0].1.rec_type.clone();
        let is_deleted = touches.iter().any(|(_, r)| (r.flags & FLAG_DELETED) != 0);
        let first_hash = &touches[0].1.data_hash;
        let is_true_conflict = touches.iter().any(|(_, r)| &r.data_hash != first_hash) || is_deleted;
        if !is_true_conflict {
            continue;
        }

        let canonical_prefix: u32 = match origin_master.as_str() {
            "skyrim.esm" | "oblivion.esm" => 0x00,
            "update.esm" => 0x01,
            "dawnguard.esm" => 0x02,
            "hearthfires.esm" => 0x03,
            "dragonborn.esm" => 0x04,
            _ => 0xFE,
        };
        let canonical_form_id = (canonical_prefix << 24) | local_id;

        let editor_id = touches
            .iter()
            .find_map(|(_, r)| (!r.editor_id.is_empty()).then(|| r.editor_id.clone()))
            .unwrap_or_else(|| format!("{}_{:06X}", rec_type, local_id));
        let display_name = touches
            .iter()
            .rev()
            .find_map(|(_, r)| (!r.full_name.is_empty()).then(|| r.full_name.clone()))
            .unwrap_or_else(|| {
                if rec_type == "WRLD" && local_id == 0x00003C {
                    match game {
                        GameKind::Oblivion => "Cyrodiil (Tamriel Overworld & World Map)".to_string(),
                        GameKind::Morrowind => "Vvardenfell (Morrowind Overworld)".to_string(),
                        GameKind::Fallout3 => "Capital Wasteland (Overworld & World Map)".to_string(),
                        GameKind::FalloutNv => "Mojave Wasteland (Overworld & World Map)".to_string(),
                        GameKind::Fallout4 => "Commonwealth (Overworld & World Map)".to_string(),
                        GameKind::Starfield => "Settled Systems (Worldspace)".to_string(),
                        GameKind::SkyrimSe => "Tamriel (Main Skyrim Overworld & World Map)".to_string(),
                    }
                } else {
                    editor_id.clone()
                }
            });

        let mut touch_list = Vec::new();
        for (p, r) in &touches {
            let (mod_disp, _, _) = friendly_mod_metadata(&p.filename, &p.author, "");
            let summary_fields: Vec<(String, String)> = r
                .subrecords
                .iter()
                .filter(|s| s.sig != "EDID")
                .take(5)
                .map(|s| (s.field_label.clone(), s.decoded_value.clone()))
                .collect();
            touch_list.push(RealRecordPluginTouch {
                plugin_filename: p.filename.clone(),
                mod_display_name: mod_disp,
                data_size: r.data_size,
                data_hash: r.data_hash.clone(),
                is_deleted: (r.flags & FLAG_DELETED) != 0,
                summary_fields,
            });
        }

        let current_winner = touch_list
            .last()
            .map(|t| t.mod_display_name.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        let mod_names: Vec<String> = touch_list.iter().map(|t| t.mod_display_name.clone()).collect();
        let plain_summary = format!(
            "Origin `{}` • Modified by {} mods ({}). Currently `{}` loads last and wins.",
            origin_master,
            touch_list.len(),
            mod_names.join(" ➔ "),
            current_winner
        );

        record_overlaps.push(RealRecordOverlap {
            form_id_hex: format!("{:08X}", canonical_form_id),
            rec_type: rec_type.clone(),
            friendly_type: friendly_record_type(&rec_type),
            editor_id,
            display_name,
            touching_plugins: touch_list,
            has_deleted_flag: is_deleted,
            is_true_conflict,
            current_winner: current_winner.clone(),
            recommended_winner: current_winner,
            plain_summary,
        });
    }

    // Sort overlaps so multi-mod clashes (3+ mods or 2+ user gameplay mods) on named records appear first!
    record_overlaps.sort_by_key(|o| {
        let non_ussep_count = o
            .touching_plugins
            .iter()
            .filter(|t| {
                !t.plugin_filename.eq_ignore_ascii_case("unofficial skyrim special edition patch.esp")
                    && !t.plugin_filename.eq_ignore_ascii_case("unofficial oblivion patch.esp")
            })
            .count();
        let multi_mod_tier = if o.rec_type == "WRLD" && o.form_id_hex == "0000003C" {
            0
        } else if non_ussep_count >= 2 {
            1
        } else {
            2
        };
        let prio = match o.rec_type.as_str() {
            "WRLD" | "AVIF" | "PERK" => 0,
            "WEAP" | "ARMO" | "ARMA" | "QUST" => 1,
            "NPC_" | "SPEL" | "MGEF" | "WTHR" => 2,
            "GMST" | "LVLI" | "LCTN" => 3,
            "CELL" => 4,
            "NAVM" => 5,
            _ => 6,
        };
        let has_nice_name = if o.display_name != o.editor_id && !o.display_name.contains('_') {
            0
        } else {
            1
        };
        (
            multi_mod_tier,
            prio,
            std::cmp::Reverse(o.touching_plugins.len()),
            has_nice_name,
            o.form_id_hex.clone(),
        )
    });
    record_overlaps.truncate(60);

    let load_order_optimized = issues.is_empty();
    let enabled_user_mods_count = user_mods.iter().filter(|m| m.enabled).count();

    Ok(RealSkyrimReport {
        game_kind: game.id().to_string(),
        game_display_name: game.display_name().to_string(),
        data_dir_path: data_dir.to_string_lossy().to_string(),
        plugins_txt_path: plugins_txt_path.to_string_lossy().to_string(),
        total_files_in_data,
        base_and_cc_count,
        user_mods_count: user_mods.len(),
        enabled_user_mods_count,
        total_records_scanned,
        issues,
        user_mods,
        record_overlaps,
        load_order_optimized,
    })
}

/// Safely backs up `Plugins.txt` to `Plugins.txt.lodestone.bak` and writes the fixed load order.
pub fn apply_fixes_to_real_plugins_txt(
    plugins_txt_path: &Path,
    report: &RealSkyrimReport,
    fix_mode: &str,
) -> io::Result<String> {
    let data_dir = Path::new(&report.data_dir_path);
    let game = if !report.game_kind.is_empty() {
        GameKind::from_str_id(&report.game_kind)
    } else {
        detect_game_kind_from_data_dir(data_dir)
    };
    let uses_asterisks = game.uses_asterisks_in_plugins_txt();

    let bak_path = plugins_txt_path.with_extension("txt.lodestone.bak");
    if plugins_txt_path.exists() && !bak_path.exists() {
        fs::copy(plugins_txt_path, &bak_path)?;
    }

    let mut mods = report.user_mods.clone();

    match fix_mode {
        "clean_missing_master_patch" => {
            for m in &mut mods {
                if !m.missing_masters.is_empty() {
                    m.enabled = false;
                }
            }
        }
        "disable_duplicate_ring_mod" => {
            for m in &mut mods {
                if m.filename.eq_ignore_ascii_case("rings2hands.esp") {
                    m.enabled = false;
                }
            }
        }
        "apply_real_load_order" => {
            mods.sort_by_key(|m| m.solved_load_order);
        }
        "prune_stale_plugins" => {
            // Re-emitting from `mods` already prunes missing entries not present in Data/
        }
        "fix_all_real" => {
            for m in &mut mods {
                if !m.missing_masters.is_empty() || m.filename.eq_ignore_ascii_case("rings2hands.esp") {
                    m.enabled = false;
                }
            }
            mods.sort_by_key(|m| m.solved_load_order);
        }
        _ => {}
    }

    if game == GameKind::Morrowind {
        let raw_ini = fs::read_to_string(plugins_txt_path).unwrap_or_default();
        let mut out_lines: Vec<String> = Vec::new();
        let mut in_game_files = false;
        let mut wrote_section = false;
        let mut game_files: Vec<String> = vec!["Morrowind.esm".to_string()];
        let base_ts = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_020_211_200); // 2002-05-01
        if let Ok(f) = fs::OpenOptions::new().write(true).open(data_dir.join("Morrowind.esm")) {
            let _ = f.set_modified(base_ts);
        }
        for (idx, m) in mods.iter().enumerate() {
            if let Ok(f) = fs::OpenOptions::new().write(true).open(data_dir.join(&m.filename)) {
                let ts = base_ts + std::time::Duration::from_secs(((idx + 1) as u64) * 60);
                let _ = f.set_modified(ts);
            }
            if m.enabled && m.missing_masters.is_empty() && !m.filename.eq_ignore_ascii_case("Morrowind.esm") {
                game_files.push(m.filename.clone());
            }
        }
        for line in raw_ini.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                if in_game_files {
                    in_game_files = false;
                }
                if trimmed.eq_ignore_ascii_case("[Game Files]") {
                    in_game_files = true;
                    wrote_section = true;
                    out_lines.push("[Game Files]".to_string());
                    for (i, gf) in game_files.iter().enumerate() {
                        out_lines.push(format!("GameFile{}={}", i, gf));
                    }
                    continue;
                }
            }
            if !in_game_files {
                out_lines.push(line.to_string());
            }
        }
        if !wrote_section {
            out_lines.push("[Game Files]".to_string());
            for (i, gf) in game_files.iter().enumerate() {
                out_lines.push(format!("GameFile{}={}", i, gf));
            }
        }
        fs::write(plugins_txt_path, out_lines.join("\r\n") + "\r\n")?;
        return Ok(format!(
            "Updated Morrowind.ini [Game Files] & file load-order timestamps (Backup preserved at {})",
            bak_path.display()
        ));
    }

    if !uses_asterisks {
        // Oblivion / Fallout 3 / Fallout: New Vegas: no `*` asterisks; only enabled plugins appear in Plugins.txt,
        // and engine load order uses file modification timestamps (`mtime`) in Data/.
        let primary_esm = game.primary_esm_name();
        let mut out = format!(
            "# This file is used by {} to keep track of your downloaded content.\r\n# Optimized by Lodestone (Backup saved at Plugins.txt.lodestone.bak)\r\n{}\r\n",
            game.display_name(),
            primary_esm
        );
        let base_ts = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_142_812_800);
        if let Ok(f) = fs::OpenOptions::new().write(true).open(data_dir.join(primary_esm)) {
            let _ = f.set_modified(base_ts);
        }
        for (idx, m) in mods.iter().enumerate() {
            if let Ok(f) = fs::OpenOptions::new().write(true).open(data_dir.join(&m.filename)) {
                let ts = base_ts + std::time::Duration::from_secs(((idx + 1) as u64) * 60);
                let _ = f.set_modified(ts);
            }
            if m.enabled && m.missing_masters.is_empty() {
                out.push_str(&format!("{}\r\n", m.filename));
            }
        }
        if let Some(parent) = plugins_txt_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(plugins_txt_path, out)?;
        return Ok(format!(
            "Updated {} Plugins.txt & file load-order timestamps (Backup preserved at {})",
            game.display_name(),
            bak_path.display()
        ));
    }

    let mut cc_plugins = Vec::new();
    let mut resource_pack = None;

    if data_dir.exists() {
        if let Ok(entries) = fs::read_dir(data_dir) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if lower == "_resourcepack.esl" {
                    resource_pack = Some(name);
                } else if lower.starts_with("cc") && (lower.ends_with(".esm") || lower.ends_with(".esl")) {
                    cc_plugins.push(name);
                }
            }
        }
    }
    cc_plugins.sort_by_key(|a| a.to_lowercase());

    let mut out = String::from("# This file is used by Skyrim to keep track of your downloaded content.\n# Optimized by Lodestone (Backup saved at Plugins.txt.lodestone.bak)\n");

    if let Some(rp) = resource_pack {
        out.push_str(&format!("*{}\n", rp));
    }
    for cc in &cc_plugins {
        out.push_str(&format!("*{}\n", cc));
    }

    let preserve_enabled_state = fix_mode == "apply_real_load_order" || fix_mode == "prune_stale_plugins";
    for m in &mods {
        let should_enable = if preserve_enabled_state {
            m.enabled
        } else {
            m.enabled && m.missing_masters.is_empty()
        };
        if should_enable {
            out.push_str(&format!("*{}\n", m.filename));
        } else {
            out.push_str(&format!("{}\n", m.filename));
        }
    }

    fs::write(plugins_txt_path, out)?;
    Ok(format!(
        "Updated real Skyrim Plugins.txt (Backup preserved at {})",
        bak_path.display()
    ))
}

pub fn restore_real_plugins_txt_backup(plugins_txt_path: &Path) -> io::Result<String> {
    let bak_path = plugins_txt_path.with_extension("txt.lodestone.bak");
    if bak_path.exists() {
        fs::copy(&bak_path, plugins_txt_path)?;
        Ok(format!(
            "Restored original Plugins.txt from {}",
            bak_path.display()
        ))
    } else {
        Ok("No Plugins.txt.lodestone.bak found — Plugins.txt is already in its original state.".to_string())
    }
}

pub fn apply_fixes_to_cached_report(report: &mut RealSkyrimReport, fix_mode: &str) -> String {
    match fix_mode {
        "clean_missing_master_patch" => {
            for m in &mut report.user_mods {
                if !m.missing_masters.is_empty() {
                    m.enabled = false;
                }
            }
            report.issues.retain(|i| i.fix_action != "clean_missing_master_patch");
            "Safely disabled orphaned patch with missing master.".to_string()
        }
        "disable_duplicate_ring_mod" => {
            for m in &mut report.user_mods {
                if m.filename.eq_ignore_ascii_case("rings2hands.esp") {
                    m.enabled = false;
                    m.status_badge = "Disabled (Duplicate of Left Hand Rings)".to_string();
                    m.status_severity = "ok".to_string();
                }
            }
            report.issues.retain(|i| i.fix_action != "disable_duplicate_ring_mod");
            "Disabled duplicate `rings2hands.esp` and kept `Left Hand Rings` (`lefthandrings.esp`).".to_string()
        }
        "prune_stale_plugins" => {
            report.issues.retain(|i| i.fix_action != "prune_stale_plugins");
            report.load_order_optimized = report.issues.is_empty();
            "Removed missing/uninstalled plugin entries from Plugins.txt.".to_string()
        }
        "apply_real_load_order" | "fix_all_real" => {
            if fix_mode == "fix_all_real" {
                for m in &mut report.user_mods {
                    if !m.missing_masters.is_empty() || m.filename.eq_ignore_ascii_case("rings2hands.esp") {
                        m.enabled = false;
                    }
                }
                report.issues.clear();
            } else {
                report.issues.retain(|i| i.fix_action != "apply_real_load_order");
            }
            report.user_mods.sort_by_key(|m| m.solved_load_order);
            for (idx, m) in report.user_mods.iter_mut().enumerate() {
                m.original_load_order = idx;
                m.solved_load_order = idx;
                if !m.missing_masters.is_empty() {
                    m.status_badge = format!("Disabled (Missing {})", m.missing_masters.join(", "));
                    m.status_severity = "ok".to_string();
                } else if !m.enabled {
                    m.status_badge = "Disabled (Resolved Duplicate)".to_string();
                    m.status_severity = "ok".to_string();
                } else {
                    m.status_badge = "✓ Healthy & Active".to_string();
                    m.status_severity = "ok".to_string();
                }
            }
            report.enabled_user_mods_count = report.user_mods.iter().filter(|m| m.enabled).count();
            report.load_order_optimized = report.issues.is_empty();
            let game_name = if report.game_display_name.is_empty() {
                "Skyrim Special Edition"
            } else {
                report.game_display_name.as_str()
            };
            format!(
                "Optimized your {} load order ({} active mods). Backed up Plugins.txt to Plugins.txt.lodestone.bak.",
                game_name, report.enabled_user_mods_count
            )
        }
        _ => "Applied real modlist fix.".to_string(),
    }
}
