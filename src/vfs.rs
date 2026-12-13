//! Zero-Hook Virtual File System (VFS) & Linux `fuse-overlayfs` / Atomic Hardlink Staging Engine.
//!
//! Replaces MO2's brittle 32/64-bit Win32 API hook DLL injection (`usvfs`) with deterministic
//! lowerdir OverlayFS composition and zero-copy atomic hardlink staging.

use crate::sample_data::WorkspaceState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfsLayerSource {
    pub mod_id: String,
    pub mod_name: String,
    pub vfs_priority: usize,
    pub size_bytes: u64,
    pub content_hash: String,
    pub summary_preview: String,
    pub has_mesh_corruption: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfsVirtualFile {
    pub virtual_path: String,
    pub category: String,
    pub winner: VfsLayerSource,
    /// Lower-priority mods whose version of this file is shadowed/overwritten
    pub shadowed_losers: Vec<VfsLayerSource>,
    pub is_conflicted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfsDeployReport {
    pub staged_dir: String,
    pub total_files_staged: usize,
    pub hardlinked_files: usize,
    pub conflicted_files_count: usize,
    pub overlayfs_command: String,
    pub plugins_txt_path: String,
    pub mount_script_path: String,
    pub timestamp: String,
}

fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:016x}", hash)
}

fn classify_file(rel_path: &str) -> String {
    let lower = rel_path.to_lowercase();
    if lower.ends_with(".esm") || lower.ends_with(".esp") || lower.ends_with(".esl") {
        "Plugin (.esm/.esp/.esl)".to_string()
    } else if lower.ends_with(".nif") {
        "Mesh (.nif)".to_string()
    } else if lower.ends_with(".dds") {
        "Texture (.dds)".to_string()
    } else if lower.ends_with(".pex") {
        "Papyrus Script (.pex)".to_string()
    } else if lower.ends_with(".hkx") {
        "Havok Behavior (.hkx)".to_string()
    } else {
        "Asset".to_string()
    }
}

fn inspect_asset_preview(bytes: &[u8]) -> (String, bool) {
    let text = String::from_utf8_lossy(bytes);
    let has_corruption = text.contains("CORRUPT_TANGENT_SPACE_SHADOW_CASTER");
    if bytes.starts_with(b"Gamebryo File Format") {
        let lines: Vec<&str> = text.lines().collect();
        let detail = lines.last().copied().unwrap_or("NIF Mesh");
        (format!("NIF v20.2.0.7 | {}", detail), has_corruption)
    } else if bytes.starts_with(&[0xFA, 0x57, 0xC0, 0xDE]) {
        let sym = String::from_utf8_lossy(&bytes[6..]);
        (format!("Papyrus PEX (0xFA57C0DE) | {}", sym), false)
    } else if bytes.starts_with(b"DDS ") {
        let info = String::from_utf8_lossy(&bytes[8..]);
        (format!("DirectDraw Surface | {}", info), false)
    } else if bytes.starts_with(b"TES4") {
        (format!("Creation Engine TES4 Binary Plugin ({} bytes)", bytes.len()), false)
    } else {
        (format!("Binary Asset ({} bytes)", bytes.len()), false)
    }
}

fn walk_mod_files(base_dir: &Path, current_dir: &Path, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    if !current_dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(current_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_mod_files(base_dir, &path, out)?;
        } else if let Ok(rel) = path.strip_prefix(base_dir) {
            let rel_str = rel
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel_str, path));
        }
    }
    Ok(())
}

/// Computes the complete virtual `Data/` directory tree across all enabled mods in `vfs_priority` order.
pub fn compute_vfs_tree(workspace_dir: &Path, state: &WorkspaceState) -> io::Result<Vec<VfsVirtualFile>> {
    let mods_dir = workspace_dir.join("mods");
    let mut enabled_mods: Vec<_> = state.mods.iter().filter(|m| m.enabled).collect();
    enabled_mods.sort_by_key(|m| m.vfs_priority);

    // Map lowercased virtual_path -> (canonical_virtual_path, Vec<VfsLayerSource>)
    let mut file_layers: BTreeMap<String, (String, Vec<VfsLayerSource>)> = BTreeMap::new();

    for m in enabled_mods {
        let mod_folder = mods_dir.join(&m.id);
        let mut discovered = Vec::new();
        walk_mod_files(&mod_folder, &mod_folder, &mut discovered)?;

        for (rel_path, full_path) in discovered {
            let bytes = fs::read(&full_path).unwrap_or_default();
            let (summary_preview, has_mesh_corruption) = inspect_asset_preview(&bytes);
            let source = VfsLayerSource {
                mod_id: m.id.clone(),
                mod_name: m.name.clone(),
                vfs_priority: m.vfs_priority,
                size_bytes: bytes.len() as u64,
                content_hash: fnv1a_64_hex(&bytes),
                summary_preview,
                has_mesh_corruption,
            };

            let key = rel_path.to_lowercase();
            let entry = file_layers
                .entry(key)
                .or_insert_with(|| (rel_path.clone(), Vec::new()));
            entry.0 = rel_path;
            entry.1.push(source);
        }
    }

    let mut result = Vec::new();
    for (_key, (virtual_path, mut layers)) in file_layers {
        // layers are ordered lowest priority -> highest priority
        let winner = layers.pop().expect("At least one layer must exist");
        let shadowed_losers = layers;
        let is_conflicted = !shadowed_losers.is_empty();
        let category = classify_file(&virtual_path);

        result.push(VfsVirtualFile {
            virtual_path,
            category,
            winner,
            shadowed_losers,
            is_conflicted,
        });
    }

    Ok(result)
}

/// Builds the exact `fuse-overlayfs` command string for Linux / SteamOS Proton.
pub fn build_overlayfs_command(workspace_dir: &Path, state: &WorkspaceState) -> String {
    let mods_dir = workspace_dir.join("mods");
    let mut enabled_mods: Vec<_> = state.mods.iter().filter(|m| m.enabled).collect();
    // In OverlayFS, leftmost lowerdir is TOPMOST priority!
    enabled_mods.sort_by(|a, b| b.vfs_priority.cmp(&a.vfs_priority));

    let lowerdirs: Vec<String> = enabled_mods
        .iter()
        .map(|m| mods_dir.join(&m.id).to_string_lossy().to_string())
        .collect();

    let upper = workspace_dir.join("overlay_upper").to_string_lossy().to_string();
    let work = workspace_dir.join("overlay_work").to_string_lossy().to_string();
    let merged = workspace_dir.join("staged_data").to_string_lossy().to_string();

    format!(
        "fuse-overlayfs -o lowerdir={},upperdir={},workdir={} {}",
        lowerdirs.join(":"),
        upper,
        work,
        merged
    )
}

/// Materializes the composed virtual `Data/` tree onto disk using atomic hardlinks,
/// writes `plugins.txt`, and generates `mount_overlayfs.sh`.
pub fn deploy_vfs_staging(
    workspace_dir: &Path,
    state: &WorkspaceState,
) -> io::Result<VfsDeployReport> {
    let vfs_files = compute_vfs_tree(workspace_dir, state)?;
    let staged_dir = workspace_dir.join("staged_data");
    if staged_dir.exists() {
        fs::remove_dir_all(&staged_dir)?;
    }
    fs::create_dir_all(&staged_dir)?;

    let mods_dir = workspace_dir.join("mods");
    let mut hardlinked_files = 0usize;
    let mut conflicted_files_count = 0usize;

    for vf in &vfs_files {
        if vf.is_conflicted {
            conflicted_files_count += 1;
        }
        let src_path = mods_dir.join(&vf.winner.mod_id).join(&vf.virtual_path);
        let dst_path = staged_dir.join(&vf.virtual_path);
        if let Some(parent) = dst_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if src_path.exists() {
            if fs::hard_link(&src_path, &dst_path).is_ok() {
                hardlinked_files += 1;
            } else {
                fs::copy(&src_path, &dst_path)?;
            }
        }
    }

    // Also include Ostryx_Lodestone_Patch.esp if built
    let synth_src = workspace_dir.join("Ostryx_Lodestone_Patch.esp");
    let mut total_files_staged = vfs_files.len();
    if state.synthesis_patch_built && synth_src.exists() {
        let synth_dst = staged_dir.join("Ostryx_Lodestone_Patch.esp");
        if fs::hard_link(&synth_src, &synth_dst).is_ok() {
            hardlinked_files += 1;
        } else {
            fs::copy(&synth_src, &synth_dst)?;
        }
        total_files_staged += 1;
    }

    // Write Creation Engine plugins.txt
    let mut active_plugins: Vec<_> = state
        .mods
        .iter()
        .filter(|m| m.enabled && m.plugin_file.is_some())
        .collect();
    active_plugins.sort_by_key(|m| m.load_order.unwrap_or(999));

    let mut plugins_txt = String::from("# Generated by Lodestone Next-Gen Mod Engine\n");
    for m in active_plugins {
        if let Some(pf) = &m.plugin_file {
            plugins_txt.push_str(&format!("*{}\n", pf));
        }
    }
    if state.synthesis_patch_built {
        plugins_txt.push_str("*Ostryx_Lodestone_Patch.esp\n");
    }
    let plugins_txt_path = staged_dir.join("plugins.txt");
    fs::write(&plugins_txt_path, &plugins_txt)?;

    // Write executable Linux fuse-overlayfs script
    let overlay_cmd = build_overlayfs_command(workspace_dir, state);
    let script_path = workspace_dir.join("mount_overlayfs.sh");
    let script_content = format!(
        "#!/usr/bin/env bash\n# Lodestone Zero-Hook Linux / Proton OverlayFS Mount Script\nset -euo pipefail\nmkdir -p \"{}\" \"{}\" \"{}\"\n{}\n",
        workspace_dir.join("overlay_upper").display(),
        workspace_dir.join("overlay_work").display(),
        staged_dir.display(),
        overlay_cmd
    );
    fs::write(&script_path, script_content)?;

    Ok(VfsDeployReport {
        staged_dir: staged_dir.to_string_lossy().to_string(),
        total_files_staged,
        hardlinked_files,
        conflicted_files_count,
        overlayfs_command: overlay_cmd,
        plugins_txt_path: plugins_txt_path.to_string_lossy().to_string(),
        mount_script_path: script_path.to_string_lossy().to_string(),
        timestamp: "2026-10-28T02:08:00-06:00".to_string(),
    })
}

