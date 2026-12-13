//! DEMO-ONLY crash scenarios (sample workspace). This module is NOT used for real installs.
//!
//! The real Crash Doctor lives in `crate::doctor` and inspects the actual game folder.
//! This file only powers the three canned demo scenarios shown when no Skyrim install is
//! detected, and it refuses to analyze anything that isn't one of them.
//!
//! Original description: cross-references CrashLogger / NetScriptFramework
//! instruction offsets, CPU registers, FormIDs, and NIF/PEX paths directly against the live
//! binary plugin load order and VFS layer stack.

use crate::conflicts::analyze_workspace_conflicts;
use crate::sample_data::WorkspaceState;
use crate::vfs::compute_vfs_tree;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashScenarioPreset {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub raw_log: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedFormIdRef {
    pub form_id_hex: String,
    pub rec_type: String,
    pub editor_id: String,
    pub originating_plugin: String,
    pub winning_plugin: String,
    pub conflict_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CulpritSuspect {
    pub rank: usize,
    pub confidence_pct: u8,
    pub mod_name: String,
    pub plugin_or_asset: String,
    pub role: String,
    pub forensic_evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashForensicReport {
    pub exception_code: String,
    pub module_offset: String,
    pub engine_function: String,
    pub subsystem: String,
    pub root_cause_headline: String,
    pub chain_of_events: Vec<String>,
    pub suspects: Vec<CulpritSuspect>,
    pub decoded_form_ids: Vec<DecodedFormIdRef>,
    pub recommended_fix_action: String,
    pub recommended_fix_label: String,
    pub is_already_fixed_in_workspace: bool,
}

pub fn get_crash_presets() -> Vec<CrashScenarioPreset> {
    vec![
        CrashScenarioPreset {
            id: "crash-nif-shadow".to_string(),
            title: "Crash #1: Entering Dragonsreach CTD (SkyrimSE.exe+0xD6DDDA)".to_string(),
            subtitle: "BSLightingShaderProperty tangent-space crash with JK's Skyrim + Lux".to_string(),
            raw_log: r#"CrashLoggerSSE v1.15.0-0 Oct 28 2026 01:42:19
Unhandled exception "EXCEPTION_ACCESS_VIOLATION" at 0x7FF7A1D6DDDA SkyrimSE.exe+0D6DDDA movups xmm0, [rcx+0x18]

SYSTEM SPECS:
    OS: Linux 6.11 (SteamOS / Proton 9.0-3 Experimental)
    CPU: AMD Ryzen 7 7800X3D 8-Core Processor
    GPU #1: AMD Radeon RX 7900 XTX (RADV NAVI31)
    RAM: 14.21 GiB / 31.18 GiB

PROBABLE CALL STACK:
    [0] 0x7FF7A1D6DDDA SkyrimSE.exe+0D6DDDA -> BSLightingShaderProperty::SetupGeometry+0x14A
    [1] 0x7FF7A1D84120 SkyrimSE.exe+0D84120 -> BSShadowParabolicLight::AccumulateShadowCasterGeometry+0x8C
    [2] 0x7FF7A1328B10 SkyrimSE.exe+0328B10 -> TESObjectCELL::AttachInterior3D+0x210
    [3] 0x7FF7A149C040 SkyrimSE.exe+049C040 -> PlayerCharacter::SetParentCell+0x1B4

REGISTERS:
    RAX 0x0000000000000000 (size_t) [NULL Tangent Buffer Pointer]
    RCX 0x0000000000000000 (size_t)
    RDX 0x000001F4A8912400 (BSTriShape*) -> Name: "WRDragonsreachChandelier01:0"
    RBX 0x000001F488104B20 (BSFadeNode*) -> File: "meshes\architecture\whiterun\wrdragonsreachchandelier01.nif"
    RSI 0x000001F432901180 (TESObjectCELL*) -> FormID: 0x0001643A, EditorID: "WhiterunDragonsreach"
    RDI 0x000001F477419020 (TESObjectLIGH*) -> FormID: 0xFE009801, File: "Lux.esp"
    RBP 0x00000048F1FF9320 (void*)
    RSP 0x00000048F1FF92A0 (void*)
"#.to_string(),
        },
        CrashScenarioPreset {
            id: "crash-deleted-navmesh".to_string(),
            title: "Crash #2: Whiterun Gate Pathfinding CTD (SkyrimSE.exe+0x92A110)".to_string(),
            subtitle: "AI Overhaul NPC traversing Deleted NavMesh (0x0003B681) in JK's Skyrim".to_string(),
            raw_log: r#"CrashLoggerSSE v1.15.0-0 Oct 28 2026 01:49:03
Unhandled exception "EXCEPTION_ACCESS_VIOLATION" at 0x7FF7A192A110 SkyrimSE.exe+092A110 movzx eax, word ptr [rdi+0x0C]

PROBABLE CALL STACK:
    [0] 0x7FF7A192A110 SkyrimSE.exe+092A110 -> PathingCell::FindTrianglePath+0x90
    [1] 0x7FF7A191F440 SkyrimSE.exe+091F440 -> BGSProcedureTreeStacked::EvaluateNavMeshPortal+0x112
    [2] 0x7FF7A1642080 SkyrimSE.exe+0642080 -> Character::UpdateMovementActorPath+0x1E0

REGISTERS:
    RAX 0x0000000000000020 (size_t) [Record Flag 0x20 DELETED]
    RDI 0x0000000000000000 (NavMesh*) -> FormID: 0x0003B681, EditorID: "NavMeshWhiterunExt04", File: "JKs Skyrim.esp"
    RSI 0x000001F455201900 (Character*) -> BaseForm: NPC_ 0x0001347E "Lydia" ("HousecarlWhiterun"), File: "AI Overhaul - Combat & Perks.esp"
    RBX 0x000001F411004500 (TESPackage*) -> EditorID: "AIO_WhiterunMarketSandbox"
"#.to_string(),
        },
        CrashScenarioPreset {
            id: "crash-papyrus-vm".to_string(),
            title: "Crash #3: Bleak Falls Barrow Dragonstone Freeze (SkyrimSE.exe+0x12F4A00)".to_string(),
            subtitle: "Papyrus VM stack corruption from mismatched loose .pex vs USSEP QUST record".to_string(),
            raw_log: r#"CrashLoggerSSE v1.15.0-0 Oct 28 2026 01:54:51
Unhandled exception "EXCEPTION_ACCESS_VIOLATION" at 0x7FF7A22F4A00 SkyrimSE.exe+12F4A00 call qword ptr [rax+0x38]

PROBABLE CALL STACK:
    [0] 0x7FF7A22F4A00 SkyrimSE.exe+12F4A00 -> BSScript::Internal::VirtualMachine::BindQuestAliases+0x160
    [1] 0x7FF7A1588910 SkyrimSE.exe+0588910 -> TESQuest::StartQuestStageVM+0xA4

REGISTERS:
    RAX 0x0000000000000000 (size_t) [Unbound Alias Property "USSEP_SceneSafetyAlias"]
    RCX 0x000001F499201440 (TESQuest*) -> FormID: 0x000241B0, EditorID: "MQ103BleakFallsBarrow", LastModifiedBy: "Unofficial Skyrim Special Edition Patch.esp"
    RDX 0x000001F4BB812000 (BSScript::ObjectTypeInfo*) -> Script: "scripts\qf_dunbleakfallsbarrow_000241b0.pex"
"#.to_string(),
        },
    ]
}

pub fn analyze_crash_log(
    workspace_dir: &Path,
    state: &WorkspaceState,
    raw_log: &str,
) -> io::Result<CrashForensicReport> {
    let conflicts_report = analyze_workspace_conflicts(workspace_dir, state)?;
    let vfs_files = compute_vfs_tree(workspace_dir, state)?;

    // Decode all known FormIDs mentioned in the crash log against the live load order
    let mut decoded_form_ids = Vec::new();
    for rec in &conflicts_report.record_conflicts {
        let needle = format!("0x{}", rec.form_id_hex);
        if raw_log.to_uppercase().contains(&needle.to_uppercase())
            || raw_log.contains(&rec.editor_id)
        {
            decoded_form_ids.push(DecodedFormIdRef {
                form_id_hex: format!("0x{}", rec.form_id_hex),
                rec_type: rec.rec_type.clone(),
                editor_id: rec.editor_id.clone(),
                originating_plugin: rec
                    .participating_plugins
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Skyrim.esm".to_string()),
                winning_plugin: rec.unpatched_winner.clone(),
                conflict_state: rec.conflict_severity.clone(),
            });
        }
    }

    let lower_log = raw_log.to_lowercase();

    if lower_log.contains("0d6ddda")
        || lower_log.contains("wrdragonsreachchandelier01.nif")
        || lower_log.contains("bslightingshaderproperty")
    {
        let chandelier_vf = vfs_files.iter().find(|f| {
            f.virtual_path
                .to_lowercase()
                .contains("wrdragonsreachchandelier01.nif")
        });
        let already_fixed = chandelier_vf
            .map(|vf| !vf.winner.has_mesh_corruption)
            .unwrap_or(false);

        Ok(CrashForensicReport {
            exception_code: "EXCEPTION_ACCESS_VIOLATION (0xC0000005)".to_string(),
            module_offset: "SkyrimSE.exe+0x0D6DDDA".to_string(),
            engine_function: "BSLightingShaderProperty::SetupGeometry + 0x14A".to_string(),
            subsystem: "Creation Engine Renderer / Shadow-Caster NIF Tangent Pass".to_string(),
            root_cause_headline: "Corrupt BSTriShape Vertex Flag (0x51) in `wrdragonsreachchandelier01.nif` triggered by `Lux.esp` Shadow-Caster Lights in `CELL:0001643A`".to_string(),
            chain_of_events: vec![
                "1. Player enters `CELL:0001643A` (`WhiterunDragonsreach`), triggering `TESObjectCELL::AttachInterior3D`.".to_string(),
                "2. `Lux.esp` (ESL Light FormID `0xFE009801`) activates 4 parabolic shadow-caster lights inside Dragonsreach.".to_string(),
                "3. `BSShadowParabolicLight` evaluates `meshes/architecture/whiterun/wrdragonsreachchandelier01.nif` (won in VFS by `JK's Skyrim` at priority #3, shadowing `SMIM`'s clean mesh at priority #2).".to_string(),
                "4. `JK's Skyrim`'s mesh has `BSTriShape::Flags = 0x0051` (missing tangent-space vectors), causing `BSLightingShaderProperty::SetupGeometry` to dereference `RCX = 0x0` at `SkyrimSE.exe+0x0D6DDDA`.".to_string(),
            ],
            suspects: vec![
                CulpritSuspect {
                    rank: 1,
                    confidence_pct: 98,
                    mod_name: "JK's Skyrim All-in-One".to_string(),
                    plugin_or_asset: "meshes/architecture/whiterun/wrdragonsreachchandelier01.nif".to_string(),
                    role: "Primary Faulting Asset (VFS Winner #3)".to_string(),
                    forensic_evidence: "RBX register points directly to BSFadeNode `wrdragonsreachchandelier01.nif`; VFS inspection confirms corrupt BSTriShape flag 0x51 shadowing SMIM's valid mesh.".to_string(),
                },
                CulpritSuspect {
                    rank: 2,
                    confidence_pct: 84,
                    mod_name: "Lux Interior Lighting".to_string(),
                    plugin_or_asset: "Lux.esp (CELL:0001643A / LIGH:FE009801)".to_string(),
                    role: "Triggering Shadow-Caster Override (Load Order #9)".to_string(),
                    forensic_evidence: "RDI register holds `TESObjectLIGH* 0xFE009801` from `Lux.esp`, which forces shadow-caster tangent evaluation on the chandelier mesh.".to_string(),
                },
            ],
            decoded_form_ids,
            recommended_fix_action: "heal_corrupt_nif".to_string(),
            recommended_fix_label: "Auto-Heal Corrupt NIF Header & Restore Clean SMIM Tangent Mesh".to_string(),
            is_already_fixed_in_workspace: already_fixed,
        })
    } else if lower_log.contains("092a110")
        || lower_log.contains("findtrianglepath")
        || lower_log.contains("0003b681")
    {
        let already_fixed = state.synthesis_patch_built;
        Ok(CrashForensicReport {
            exception_code: "EXCEPTION_ACCESS_VIOLATION (0xC0000005)".to_string(),
            module_offset: "SkyrimSE.exe+0x092A110".to_string(),
            engine_function: "PathingCell::FindTrianglePath + 0x90".to_string(),
            subsystem: "Havok AI NavMesh Pathfinding Engine".to_string(),
            root_cause_headline: "Deleted Vanilla NavMesh Record (`NAVM:0003B681`, Flag `0x20`) in `JKs Skyrim.esp` traversed by `AI Overhaul` NPC Package".to_string(),
            chain_of_events: vec![
                "1. `AI Overhaul - Combat & Perks.esp` assigns sandbox package `AIO_WhiterunMarketSandbox` to `NPC_:0001347E` (Lydia).".to_string(),
                "2. Lydia transitions from Whiterun Exterior Gate across portal edge into `NAVM:0003B681` (`NavMeshWhiterunExt04`).".to_string(),
                "3. `JKs Skyrim.esp` sets the `0x00000020 DELETED` record flag on `NAVM:0003B681` instead of dropping it below ground (`Z = -30000`), leaving a null `NavMesh*` pointer (`RDI = 0x0`).".to_string(),
                "4. `PathingCell::FindTrianglePath` dereferences `[rdi+0x0C]` at `SkyrimSE.exe+0x092A110`, causing an instant CTD.".to_string(),
            ],
            suspects: vec![
                CulpritSuspect {
                    rank: 1,
                    confidence_pct: 99,
                    mod_name: "JK's Skyrim All-in-One".to_string(),
                    plugin_or_asset: "JKs Skyrim.esp -> NAVM:0003B681".to_string(),
                    role: "Deleted NavMesh Record (Flag 0x00000020)".to_string(),
                    forensic_evidence: "Binary ESP scan confirms `NAVM:0003B681` carries `flags = 0x00000020 (DELETED)` in `JKs Skyrim.esp`.".to_string(),
                },
                CulpritSuspect {
                    rank: 2,
                    confidence_pct: 76,
                    mod_name: "AI Overhaul - Combat & Perks".to_string(),
                    plugin_or_asset: "AI Overhaul - Combat & Perks.esp -> NPC_:0001347E".to_string(),
                    role: "Pathing Actor Trigger".to_string(),
                    forensic_evidence: "RSI register holds `Character*` for `NPC_:0001347E` executing `AIO_WhiterunMarketSandbox` across the deleted navmesh boundary.".to_string(),
                },
            ],
            decoded_form_ids,
            recommended_fix_action: "synthesize_patch".to_string(),
            recommended_fix_label: "Synthesize Binary Patch (Clears 0x20 Deleted Flag & Relinks NavMesh Portals)".to_string(),
            is_already_fixed_in_workspace: already_fixed,
        })
    } else if lower_log.contains("12f4a00")
        || lower_log.contains("bindquestaliases")
        || lower_log.contains("qf_dunbleakfallsbarrow")
    {
        let pex_vf = vfs_files.iter().find(|f| {
            f.virtual_path
                .to_lowercase()
                .ends_with("qf_dunbleakfallsbarrow_000241b0.pex")
        });
        let already_fixed = pex_vf
            .map(|vf| vf.winner.mod_id == "01_USSEP")
            .unwrap_or(false);

        Ok(CrashForensicReport {
            exception_code: "EXCEPTION_ACCESS_VIOLATION (0xC0000005)".to_string(),
            module_offset: "SkyrimSE.exe+0x12F4A00".to_string(),
            engine_function: "BSScript::Internal::VirtualMachine::BindQuestAliases + 0x160".to_string(),
            subsystem: "Papyrus Virtual Machine / Quest Alias Binder".to_string(),
            root_cause_headline: "Split-Brain VFS vs. Plugin Desync: `MorrowLoot Ultimate` overwrites USSEP's `qf_dunbleakfallsbarrow_000241b0.pex` with an outdated loose script".to_string(),
            chain_of_events: vec![
                "1. Quest `QUST:000241B0` (`MQ103BleakFallsBarrow`) advances stage when player loot-triggers the Dragonstone.".to_string(),
                "2. In the plugin load order, `Unofficial Skyrim Special Edition Patch.esp` modifies `QUST:000241B0` to bind `USSEP_SceneSafetyAlias`.".to_string(),
                "3. However, in the VFS layer tree, `MorrowLoot Ultimate` (VFS Priority #5) ships an older loose `scripts/qf_dunbleakfallsbarrow_000241b0.pex` that shadows USSEP's script (VFS Priority #1).".to_string(),
                "4. `VirtualMachine::BindQuestAliases` fails to resolve the v4.3.2 alias property table (`RAX = 0x0`) and crashes at `SkyrimSE.exe+0x12F4A00`.".to_string(),
            ],
            suspects: vec![
                CulpritSuspect {
                    rank: 1,
                    confidence_pct: 97,
                    mod_name: "MorrowLoot Ultimate (MLU)".to_string(),
                    plugin_or_asset: "scripts/qf_dunbleakfallsbarrow_000241b0.pex".to_string(),
                    role: "Shadowing Loose Script Winner (VFS #5)".to_string(),
                    forensic_evidence: "PEX bytecode header inspection reveals `MLU_OldVanillaCopy_MISSING_USSEP_ALIAS_GUARD` shadowing USSEP's v4.3.2 PEX.".to_string(),
                },
                CulpritSuspect {
                    rank: 2,
                    confidence_pct: 80,
                    mod_name: "Unofficial Skyrim Special Edition Patch".to_string(),
                    plugin_or_asset: "QUST:000241B0 (MQ103BleakFallsBarrow)".to_string(),
                    role: "Shadowed Script Provider (VFS #1)".to_string(),
                    forensic_evidence: "USSEP wins `QUST:000241B0` in ESP load order, but its matching `.pex` script is overwritten in VFS.".to_string(),
                },
            ],
            decoded_form_ids,
            recommended_fix_action: "fix_script_desync".to_string(),
            recommended_fix_label: "Quarantine Outdated Loose PEX in MLU & Restore USSEP v4.3.2 Script".to_string(),
            is_already_fixed_in_workspace: already_fixed,
        })
    } else {
        // Never guess: this module only understands its three built-in DEMO scenarios.
        // Real logs are handled by `crate::doctor`.
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Not a demo scenario. Use the real Crash Doctor (`doctor`) for actual crash logs.",
        ))
    }
}

