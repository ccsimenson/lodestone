//! Deterministic Directed Acyclic Graph (DAG) Constraint & Conflict-Aware Load Order Solver.
//!
//! Replaces LOOT's opaque masterlist with transparent graph edges, VFS-to-Plugin Split-Brain
//! alignment rules, cycle detection, and per-plugin Proof Traces explaining *why* every
//! plugin sits at its exact load order slot.

use crate::conflicts::load_all_active_plugins;
use crate::sample_data::{save_workspace_state, WorkspaceState};
use crate::vfs::compute_vfs_tree;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DagEdge {
    pub from_plugin: String,
    pub to_plugin: String,
    /// `HardMaster`, `SplitBrainSync`, `RecordConflictRule`, `SemanticTier`, `UserRule`
    pub edge_type: String,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolvedPluginSlot {
    pub load_index: usize,
    pub formatted_slot: String,
    pub plugin_filename: String,
    pub mod_id: String,
    pub mod_name: String,
    pub is_esm: bool,
    pub is_esl: bool,
    pub previous_index: Option<usize>,
    pub moved: bool,
    pub proof_trace: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolverReport {
    pub has_cycle: bool,
    pub cycle_path: Vec<String>,
    pub edges: Vec<DagEdge>,
    pub solved_order: Vec<SolvedPluginSlot>,
    pub moved_plugins_count: usize,
}

pub fn solve_load_order(
    workspace_dir: &Path,
    state: &mut WorkspaceState,
    apply_changes: bool,
) -> io::Result<SolverReport> {
    let plugins = load_all_active_plugins(workspace_dir, state)?;
    let vfs_files = compute_vfs_tree(workspace_dir, state)?;

    // Filter out synthesis patch during base plugin DAG construction (synthesis patch always loads last)
    let base_plugins: Vec<_> = plugins
        .iter()
        .filter(|p| p.filename != "Ostryx_Lodestone_Patch.esp")
        .collect();

    let mut edges: Vec<DagEdge> = Vec::new();
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut proofs: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for p in &base_plugins {
        adj.insert(p.filename.clone(), BTreeSet::new());
        in_degree.insert(p.filename.clone(), 0);
        let mut p_proofs = Vec::new();
        if p.is_esm {
            p_proofs.push("Header Flag 0x01 (ESM Master): Pinned to top master block.".to_string());
        }
        if p.is_esl {
            p_proofs.push("Header Flag 0x200 (ESL Light): Maps to FE:xxx light FormID space (consumes 0 full 254-plugin slots).".to_string());
        }
        proofs.insert(p.filename.clone(), p_proofs);
    }

    let mut add_edge = |from: &str, to: &str, edge_type: &str, reason: String, skip_if_reverse: bool| {
        if from == to || !adj.contains_key(from) || !adj.contains_key(to) {
            return;
        }
        if skip_if_reverse {
            let reverse_exists = adj
                .get(to)
                .map(|s| s.contains(from))
                .unwrap_or(false);
            if reverse_exists {
                return;
            }
        }
        if adj.get_mut(from).unwrap().insert(to.to_string()) {
            *in_degree.get_mut(to).unwrap() += 1;
            edges.push(DagEdge {
                from_plugin: from.to_string(),
                to_plugin: to.to_string(),
                edge_type: edge_type.to_string(),
                explanation: reason.clone(),
            });
            proofs
                .entry(to.to_string())
                .or_default()
                .push(format!("[{}] Must load after `{}`: {}", edge_type, from, reason));
        }
    };

    // 1. Hard Binary TES4 `MAST` Dependencies
    for p in &base_plugins {
        for master in &p.masters {
            add_edge(
                master,
                &p.filename,
                "HardMaster",
                format!("Binary TES4 header declares `{}` in MAST subrecord", master),
                false,
            );
        }
    }

    // 2. ESM Masters must precede non-ESM plugins
    for esm_p in base_plugins.iter().filter(|p| p.is_esm) {
        for esp_p in base_plugins.iter().filter(|p| !p.is_esm) {
            add_edge(
                &esm_p.filename,
                &esp_p.filename,
                "HardMaster",
                "Engine constraint: ESM-flagged plugins must precede standard ESP plugins".to_string(),
                false,
            );
        }
    }

    // 3. Explicit User Rules first (so if a user defines a custom constraint, it takes precedence)
    for rule in &state.user_rules {
        add_edge(
            &rule.target_plugin,
            &rule.must_load_after,
            "UserRule",
            format!("User Rule: {}", rule.reason),
            false,
        );
    }

    // 4. Split-Brain VFS-to-Plugin Synchronization Rules
    // Check who wins Lydia's FaceGen NIF (0001347e.nif) in VFS:
    if let Some(facegen_vf) = vfs_files.iter().find(|f| {
        f.virtual_path
            .to_lowercase()
            .ends_with("facegeom/skyrim.esm/0001347e.nif")
    }) {
        if facegen_vf.winner.mod_id == "06_Bijin_Warmaidens" {
            add_edge(
                "AI Overhaul - Combat & Perks.esp",
                "Bijin Warmaidens.esp",
                "SplitBrainSync",
                "Bijin Warmaidens wins `0001347e.nif` in VFS (#7); placing `Bijin Warmaidens.esp` after `AI Overhaul` prevents Creation Engine Dark Face Bug on Lydia (0001347E)".to_string(),
                true,
            );
        }
    }

    // 5. Record-Level Conflict & Semantic Tier Heuristics
    let tier_by_plugin: BTreeMap<String, u8> = state
        .mods
        .iter()
        .filter_map(|m| m.plugin_file.as_ref().map(|pf| (pf.clone(), m.tier_hint)))
        .collect();

    for p1 in &base_plugins {
        for p2 in &base_plugins {
            if p1.filename == p2.filename {
                continue;
            }
            let t1 = tier_by_plugin.get(&p1.filename).copied().unwrap_or(5);
            let t2 = tier_by_plugin.get(&p2.filename).copied().unwrap_or(5);
            if t1 < t2 {
                add_edge(
                    &p1.filename,
                    &p2.filename,
                    "SemanticTier",
                    format!(
                        "Tier {} ({}) precedes Tier {} ({})",
                        t1, p1.mod_name, t2, p2.mod_name
                    ),
                    true,
                );
            }
        }
    }

    // 6. Kahn's Deterministic Topological Sort
    let mut sorted_filenames = Vec::new();
    let mut ready: Vec<String> = in_degree
        .iter()
        .filter(|(_, &deg)| deg == 0)
        .map(|(k, _)| k.clone())
        .collect();
    ready.sort_by_key(|fname| tier_by_plugin.get(fname).copied().unwrap_or(99));

    let mut current_in_deg = in_degree.clone();
    while !ready.is_empty() {
        let next = ready.remove(0);
        sorted_filenames.push(next.clone());
        if let Some(neighbors) = adj.get(&next) {
            for n in neighbors {
                if let Some(d) = current_in_deg.get_mut(n) {
                    *d -= 1;
                    if *d == 0 {
                        ready.push(n.clone());
                    }
                }
            }
            ready.sort_by_key(|fname| tier_by_plugin.get(fname).copied().unwrap_or(99));
        }
    }

    if sorted_filenames.len() < base_plugins.len() {
        // Cycle detected! Identify plugins still having in_degree > 0
        let cycle_nodes: Vec<String> = current_in_deg
            .into_iter()
            .filter(|(_, deg)| *deg > 0)
            .map(|(k, _)| k)
            .collect();
        return Ok(SolverReport {
            has_cycle: true,
            cycle_path: cycle_nodes,
            edges,
            solved_order: Vec::new(),
            moved_plugins_count: 0,
        });
    }

    let mut solved_order = Vec::new();
    let mut full_slot_counter = 0usize;
    let mut light_slot_counter = 0usize;
    let mut moved_plugins_count = 0usize;

    for (idx, fname) in sorted_filenames.iter().enumerate() {
        let p = base_plugins.iter().find(|p| &p.filename == fname).unwrap();
        let prev_idx = state
            .mods
            .iter()
            .find(|m| m.plugin_file.as_deref() == Some(fname.as_str()))
            .and_then(|m| m.load_order);

        let moved = prev_idx != Some(idx);
        if moved {
            moved_plugins_count += 1;
        }

        let formatted_slot = if p.is_esl {
            let s = format!("FE:{:03X}", light_slot_counter);
            light_slot_counter += 1;
            s
        } else {
            let s = format!("{:02X}", full_slot_counter);
            full_slot_counter += 1;
            s
        };

        solved_order.push(SolvedPluginSlot {
            load_index: idx,
            formatted_slot,
            plugin_filename: p.filename.clone(),
            mod_id: p.mod_id.clone(),
            mod_name: p.mod_name.clone(),
            is_esm: p.is_esm,
            is_esl: p.is_esl,
            previous_index: prev_idx,
            moved,
            proof_trace: proofs.remove(fname).unwrap_or_default(),
        });
    }

    if apply_changes {
        for slot in &solved_order {
            if let Some(m) = state
                .mods
                .iter_mut()
                .find(|m| m.plugin_file.as_deref() == Some(slot.plugin_filename.as_str()))
            {
                m.load_order = Some(slot.load_index);
            }
        }
        save_workspace_state(workspace_dir, state)?;
    }

    Ok(SolverReport {
        has_cycle: false,
        cycle_path: Vec::new(),
        edges,
        solved_order,
        moved_plugins_count,
    })
}
