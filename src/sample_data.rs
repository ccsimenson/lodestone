//! Generates a realistic Creation Engine workspace on disk with genuine binary `.esm`/`.esp`/`.esl`
//! plugins and loose VFS assets (`.nif`, `.dds`, `.pex`, `.hkx`).

use crate::esp_binary::{
    build_binary_plugin, PluginRecordSpec, FLAG_DELETED, FLAG_ESL, FLAG_ESM,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModMetadata {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: String,
    pub enabled: bool,
    /// Left-pane VFS asset priority (higher number = overwrites lower number in VFS)
    pub vfs_priority: usize,
    pub plugin_file: Option<String>,
    /// Right-pane plugin load order index
    pub load_order: Option<usize>,
    pub tier_hint: u8,
    pub nexus_id: u32,
    pub author: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserLoadRule {
    pub id: String,
    pub must_load_after: String,
    pub target_plugin: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceState {
    pub game_name: String,
    pub game_version: String,
    pub vfs_backend: String,
    pub mods: Vec<ModMetadata>,
    pub user_rules: Vec<UserLoadRule>,
    /// Custom user-chosen subrecord winner overrides: key = `FormIDHex::SubrecordSig::FieldLabel`, value = `plugin_filename`
    pub cell_overrides: std::collections::BTreeMap<String, String>,
    pub synthesis_patch_built: bool,
    pub synthesis_patch_timestamp: Option<String>,
}

pub fn ensure_sample_workspace(workspace_dir: &Path) -> io::Result<WorkspaceState> {
    let mods_dir = workspace_dir.join("mods");
    let state_file = workspace_dir.join("workspace_state.json");

    if state_file.exists() && mods_dir.exists() {
        if let Ok(raw) = fs::read_to_string(&state_file) {
            if let Ok(state) = serde_json::from_str::<WorkspaceState>(&raw) {
                return Ok(state);
            }
        }
    }

    fs::create_dir_all(&mods_dir)?;

    // -------------------------------------------------------------------------
    // 00. Skyrim.esm (Base Master)
    // -------------------------------------------------------------------------
    let mod0_dir = mods_dir.join("00_Skyrim_Base");
    fs::create_dir_all(mod0_dir.join("meshes/weapons/ebonyblade"))?;
    fs::create_dir_all(mod0_dir.join("meshes/actors/character/facegendata/facegeom/skyrim.esm"))?;
    fs::create_dir_all(mod0_dir.join("scripts"))?;

    let skyrim_esm_bytes = build_binary_plugin(
        FLAG_ESM,
        "Bethesda Game Studios",
        "The Elder Scrolls V: Skyrim Special Edition Base Master (v1.6.1170)",
        &[],
        &[
            PluginRecordSpec {
                rec_type: *b"WEAP",
                form_id: 0x0001_39B5,
                flags: 0,
                editor_id: "DA08EbonyBlade".to_string(),
                full_name: "Ebony Blade".to_string(),
                fields: vec![
                    (*b"DATA", "Base Damage".to_string(), "11".to_string()),
                    (*b"DATA", "Weight".to_string(), "10.0".to_string()),
                    (*b"DATA", "Gold Value".to_string(), "2000".to_string()),
                    (*b"DNAM", "Swing Speed".to_string(), "1.00 (Greatsword)".to_string()),
                    (*b"DNAM", "Critical Multiplier".to_string(), "1.0x".to_string()),
                    (*b"KWDA", "Keywords".to_string(), "WeapTypeGreatsword, WeapMaterialEbony, DaedricArtifact".to_string()),
                    (*b"CNAM", "Tempering Recipe".to_string(), "None (Uncraftable)".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"NPC_",
                form_id: 0x0001_347E,
                flags: 0,
                editor_id: "HousecarlWhiterun".to_string(),
                full_name: "Lydia".to_string(),
                fields: vec![
                    (*b"ACBS", "Level / Calc Bounds".to_string(), "PC Mult 1.00 (Min 6, Max 50)".to_string()),
                    (*b"ACBS", "Base Health / Stamina".to_string(), "HP 100 / Stam 100 / Mag 50".to_string()),
                    (*b"RNAM", "HeadParts (FaceGen)".to_string(), "FemaleHeadNord, HairFemaleNord01, EyesFemaleHumanBrown".to_string()),
                    (*b"QNAM", "Skin Texture Tint".to_string(), "RGB(218, 192, 178) VanillaNord".to_string()),
                    (*b"PKID", "AI Packages".to_string(), "DefaultFollowerPackage, HousecarlGreetPackage".to_string()),
                    (*b"PRKR", "Combat Perks".to_string(), "ShieldWall00".to_string()),
                    (*b"DOFT", "Default Outfit".to_string(), "ArmorSteelOutfitNoHelmet".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"CELL",
                form_id: 0x0001_643A,
                flags: 0,
                editor_id: "WhiterunDragonsreach".to_string(),
                full_name: "Dragonsreach".to_string(),
                fields: vec![
                    (*b"LTMP", "Lighting Template".to_string(), "WhiterunCastlesMedium (0003128E)".to_string()),
                    (*b"XCLL", "Ambient / Directional Light".to_string(), "Amb #3A342E / Dir #7F6A52 (Max 4 Shadow Casters)".to_string()),
                    (*b"XCIM", "ImageSpace Adapter".to_string(), "ISWhiterunDragonsreach (00059B60)".to_string()),
                    (*b"XCLW", "Cell Water Height".to_string(), "-2048.0".to_string()),
                    (*b"XCLR", "Placed Static Refs".to_string(), "412 Vanilla References".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"WTHR",
                form_id: 0x0001_2FD0,
                flags: 0,
                editor_id: "SkyrimClear".to_string(),
                full_name: "Skyrim Clear Weather".to_string(),
                fields: vec![
                    (*b"DNAM", "Cloud Speed & Layers".to_string(), "Layer0=0.12, Layer1=0.08 (Vanilla)".to_string()),
                    (*b"FNAM", "Fog Near / Far Distance".to_string(), "Near=1200, Far=85000, Pow=1.4".to_string()),
                    (*b"NAM0", "Horizon & Sky Colors".to_string(), "Day=#8BA8C7, Sunset=#D97F54, Night=#0E1420".to_string()),
                    (*b"HNAM", "Volumetric Lighting".to_string(), "GodraysIntensity=0.45".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"ARMO",
                form_id: 0x0001_3989,
                flags: 0,
                editor_id: "ArmorDaedricCuirass".to_string(),
                full_name: "Daedric Armor".to_string(),
                fields: vec![
                    (*b"DATA", "Armor Rating".to_string(), "4900 (49.0 Base AR)".to_string()),
                    (*b"DATA", "Weight & Value".to_string(), "Weight 50.0 / Value 3200".to_string()),
                    (*b"KWDA", "Armor Keywords".to_string(), "ArmorHeavy, ArmorCuirass, ArmorMaterialDaedric".to_string()),
                    (*b"EITM", "Intrinsic Enchantment".to_string(), "None".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"NAVM",
                form_id: 0x0003_B681,
                flags: 0,
                editor_id: "NavMeshWhiterunExt04".to_string(),
                full_name: "Whiterun Exterior Gate NavMesh".to_string(),
                fields: vec![
                    (*b"NVNM", "NavMesh Geometry".to_string(), "248 Triangles, 164 Vertices, 6 Edge Portals".to_string()),
                    (*b"ONAM", "Parent Worldspace/Cell".to_string(), "Tamriel (0000003C) Cell(-5, -2)".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"QUST",
                form_id: 0x0002_41B0,
                flags: 0,
                editor_id: "MQ103BleakFallsBarrow".to_string(),
                full_name: "Bleak Falls Barrow".to_string(),
                fields: vec![
                    (*b"VMAD", "Papyrus Script Fragment".to_string(), "QF_dunBleakFallsBarrow_000241B0 (v1.0 Vanilla)".to_string()),
                    (*b"ALST", "Quest Aliases".to_string(), "DragonstoneAlias, FarengarAlias, DelphineAlias".to_string()),
                ],
            },
        ],
    );
    fs::write(mod0_dir.join("Skyrim.esm"), skyrim_esm_bytes)?;
    write_dummy_nif(&mod0_dir.join("meshes/weapons/ebonyblade/ebonyblade.nif"), "Vanilla Ebony Blade Mesh v1.0", false)?;
    write_dummy_nif(&mod0_dir.join("meshes/actors/character/facegendata/facegeom/skyrim.esm/0001347e.nif"), "Vanilla Lydia FaceGen NIF (FemaleHeadNord)", false)?;
    write_dummy_pex(&mod0_dir.join("scripts/qf_dunbleakfallsbarrow_000241b0.pex"), "QF_dunBleakFallsBarrow_000241B0::Vanilla_v1.0")?;

    // -------------------------------------------------------------------------
    // 01. USSEP (Unofficial Skyrim Special Edition Patch.esp)
    // -------------------------------------------------------------------------
    let mod1_dir = mods_dir.join("01_USSEP");
    fs::create_dir_all(mod1_dir.join("scripts"))?;
    let ussep_bytes = build_binary_plugin(
        FLAG_ESM | FLAG_ESL,
        "Arthmoor & USKP Team",
        "Unofficial Skyrim Special Edition Patch v4.3.2 — Comprehensive bugfixes",
        &["Skyrim.esm"],
        &[
            PluginRecordSpec {
                rec_type: *b"WEAP",
                form_id: 0x0001_39B5,
                flags: 0,
                editor_id: "DA08EbonyBlade".to_string(),
                full_name: "Ebony Blade".to_string(),
                fields: vec![
                    (*b"DATA", "Base Damage".to_string(), "11".to_string()),
                    (*b"DATA", "Weight".to_string(), "10.0".to_string()),
                    (*b"DATA", "Gold Value".to_string(), "2000".to_string()),
                    (*b"DNAM", "Swing Speed".to_string(), "1.35 (Two-Handed Katana Speed Fix)".to_string()),
                    (*b"DNAM", "Critical Multiplier".to_string(), "1.0x".to_string()),
                    (*b"KWDA", "Keywords".to_string(), "WeapTypeGreatsword, WeapMaterialEbony, DaedricArtifact, USSEP_FixedTwoHandPerk".to_string()),
                    (*b"CNAM", "Tempering Recipe".to_string(), "None (Uncraftable)".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"QUST",
                form_id: 0x0002_41B0,
                flags: 0,
                editor_id: "MQ103BleakFallsBarrow".to_string(),
                full_name: "Bleak Falls Barrow".to_string(),
                fields: vec![
                    (*b"VMAD", "Papyrus Script Fragment".to_string(), "QF_dunBleakFallsBarrow_000241B0 (v4.3.2 USSEP Null-Check Guard)".to_string()),
                    (*b"ALST", "Quest Aliases".to_string(), "DragonstoneAlias, FarengarAlias, DelphineAlias, USSEP_SceneSafetyAlias".to_string()),
                ],
            },
        ],
    );
    fs::write(
        mod1_dir.join("Unofficial Skyrim Special Edition Patch.esp"),
        ussep_bytes,
    )?;
    write_dummy_pex(
        &mod1_dir.join("scripts/qf_dunbleakfallsbarrow_000241b0.pex"),
        "QF_dunBleakFallsBarrow_000241B0::USSEP_v4.3.2_SafeAliasCheck",
    )?;

    // -------------------------------------------------------------------------
    // 02. Static Mesh Improvement Mod (SMIM)
    // -------------------------------------------------------------------------
    let mod2_dir = mods_dir.join("02_SMIM");
    fs::create_dir_all(mod2_dir.join("meshes/architecture/whiterun"))?;
    fs::create_dir_all(mod2_dir.join("meshes/clutter"))?;
    fs::create_dir_all(mod2_dir.join("textures/clutter"))?;
    let smim_bytes = build_binary_plugin(
        FLAG_ESL,
        "Brumbek",
        "Static Mesh Improvement Mod (SMIM) SE Merged All",
        &["Skyrim.esm"],
        &[],
    );
    fs::write(mod2_dir.join("SMIM-SE-Merged-All.esp"), smim_bytes)?;
    write_dummy_nif(
        &mod2_dir.join("meshes/architecture/whiterun/wrdragonsreachchandelier01.nif"),
        "SMIM High-Poly Chandelier (12,400 tris, Clean Tangents)",
        false,
    )?;
    write_dummy_nif(
        &mod2_dir.join("meshes/clutter/noblebed01.nif"),
        "SMIM 3D Rope & Canopy Noble Bed",
        false,
    )?;
    fs::write(
        mod2_dir.join("textures/clutter/noblebed01.dds"),
        b"DDS |\x00\x00\x00SMIM_BC7_2K_TEXTURE_PAYLOAD",
    )?;

    // -------------------------------------------------------------------------
    // 03. JK's Skyrim (JKs Skyrim.esp)
    // -------------------------------------------------------------------------
    let mod3_dir = mods_dir.join("03_JKs_Skyrim");
    fs::create_dir_all(mod3_dir.join("meshes/architecture/whiterun"))?;
    let jks_bytes = build_binary_plugin(
        0,
        "Jkrojmal",
        "JK's Skyrim All-in-One City & Interior Overhaul",
        &["Skyrim.esm"],
        &[
            PluginRecordSpec {
                rec_type: *b"CELL",
                form_id: 0x0001_643A,
                flags: 0,
                editor_id: "WhiterunDragonsreach".to_string(),
                full_name: "Dragonsreach".to_string(),
                fields: vec![
                    (*b"LTMP", "Lighting Template".to_string(), "WhiterunCastlesMedium (0003128E)".to_string()),
                    (*b"XCLL", "Ambient / Directional Light".to_string(), "Amb #3A342E / Dir #7F6A52 (Max 4 Shadow Casters)".to_string()),
                    (*b"XCIM", "ImageSpace Adapter".to_string(), "ISWhiterunDragonsreach (00059B60)".to_string()),
                    (*b"XCLW", "Cell Water Height".to_string(), "-1024.0 (JK Basin Fountain Height)".to_string()),
                    (*b"XCLR", "Placed Static Refs".to_string(), "412 Vanilla + 184 JK Banners, Braziers & Clutter Refs".to_string()),
                ],
            },
            // Classic Creation Engine modding hazard: Deleted vanilla Navmesh!
            PluginRecordSpec {
                rec_type: *b"NAVM",
                form_id: 0x0003_B681,
                flags: FLAG_DELETED,
                editor_id: "NavMeshWhiterunExt04".to_string(),
                full_name: "Whiterun Exterior Gate NavMesh [DELETED FLAG 0x20]".to_string(),
                fields: vec![
                    (*b"NVNM", "NavMesh Geometry".to_string(), "[DELETED RECORD 0x00000020] Replaced by new JK NavMesh 0x0308F112".to_string()),
                    (*b"ONAM", "Parent Worldspace/Cell".to_string(), "Tamriel (0000003C) Cell(-5, -2)".to_string()),
                ],
            },
        ],
    );
    fs::write(mod3_dir.join("JKs Skyrim.esp"), jks_bytes)?;
    // Corrupt BSTriShape tangent flag mesh in JK's Chandelier addon!
    write_dummy_nif(
        &mod3_dir.join("meshes/architecture/whiterun/wrdragonsreachchandelier01.nif"),
        "JKs Chandelier Mesh Addon [WARNING: Corrupt BSTriShape Vertex Flag 0x51 + Unbounded Shadow NiNode]",
        true,
    )?;

    // -------------------------------------------------------------------------
    // 04. Ordinator - Perks of Skyrim
    // -------------------------------------------------------------------------
    let mod4_dir = mods_dir.join("04_Ordinator_Perks");
    fs::create_dir_all(&mod4_dir)?;
    let ordinator_bytes = build_binary_plugin(
        0,
        "EnaiSiaion",
        "Ordinator - Perks of Skyrim v9.31.0",
        &["Skyrim.esm"],
        &[
            PluginRecordSpec {
                rec_type: *b"WEAP",
                form_id: 0x0001_39B5,
                flags: 0,
                editor_id: "DA08EbonyBlade".to_string(),
                full_name: "Ebony Blade".to_string(),
                fields: vec![
                    (*b"DATA", "Base Damage".to_string(), "11".to_string()),
                    (*b"DATA", "Weight".to_string(), "10.0".to_string()),
                    (*b"DATA", "Gold Value".to_string(), "2000".to_string()),
                    (*b"DNAM", "Swing Speed".to_string(), "1.35 (Two-Handed Katana Speed Fix)".to_string()),
                    (*b"DNAM", "Critical Multiplier".to_string(), "2.5x (Ordinator Clash of Champions Scaling)".to_string()),
                    (*b"KWDA", "Keywords".to_string(), "WeapTypeGreatsword, WeapMaterialEbony, DaedricArtifact, ORD_TwoHandedBleedKeyword".to_string()),
                    (*b"CNAM", "Tempering Recipe".to_string(), "None (Uncraftable)".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"ARMO",
                form_id: 0x0001_3989,
                flags: 0,
                editor_id: "ArmorDaedricCuirass".to_string(),
                full_name: "Daedric Armor".to_string(),
                fields: vec![
                    (*b"DATA", "Armor Rating".to_string(), "4900 (49.0 Base AR)".to_string()),
                    (*b"DATA", "Weight & Value".to_string(), "Weight 50.0 / Value 3200".to_string()),
                    (*b"KWDA", "Armor Keywords".to_string(), "ArmorHeavy, ArmorCuirass, ArmorMaterialDaedric, ORD_HeavyArmorMasteryKeyword".to_string()),
                    (*b"EITM", "Intrinsic Enchantment".to_string(), "ORD_DaedricPresenceAura (0x04099A12)".to_string()),
                ],
            },
        ],
    );
    fs::write(
        mod4_dir.join("Ordinator - Perks of Skyrim.esp"),
        ordinator_bytes,
    )?;

    // -------------------------------------------------------------------------
    // 05. Morrowloot Ultimate (MLU.esp)
    // -------------------------------------------------------------------------
    let mod5_dir = mods_dir.join("05_Morrowloot_Ultimate");
    fs::create_dir_all(mod5_dir.join("scripts"))?;
    fs::create_dir_all(mod5_dir.join("meshes/weapons/ebonyblade"))?;
    let mlu_bytes = build_binary_plugin(
        0,
        "Chocolambot",
        "MorrowLoot Ultimate - De-leveled World, Artifact & Loot Overhaul",
        &["Skyrim.esm", "Unofficial Skyrim Special Edition Patch.esp"],
        &[
            PluginRecordSpec {
                rec_type: *b"WEAP",
                form_id: 0x0001_39B5,
                flags: 0,
                editor_id: "DA08EbonyBlade".to_string(),
                full_name: "Mephala's Ebony Blade".to_string(),
                fields: vec![
                    (*b"DATA", "Base Damage".to_string(), "28 (MLU De-leveled Artifact Buff)".to_string()),
                    (*b"DATA", "Weight".to_string(), "14.0".to_string()),
                    (*b"DATA", "Gold Value".to_string(), "8500".to_string()),
                    // Notice MLU reverts Critical Multiplier and Keywords to vanilla/USSEP, overwriting Ordinator!
                    (*b"DNAM", "Swing Speed".to_string(), "1.35 (Two-Handed Katana Speed Fix)".to_string()),
                    (*b"DNAM", "Critical Multiplier".to_string(), "1.0x".to_string()),
                    (*b"KWDA", "Keywords".to_string(), "WeapTypeGreatsword, WeapMaterialEbony, DaedricArtifact, USSEP_FixedTwoHandPerk".to_string()),
                    (*b"CNAM", "Tempering Recipe".to_string(), "TemperWeaponEbonyBlade (Requires Daedric Smithing + Ebony Ingot)".to_string()),
                ],
            },
            PluginRecordSpec {
                rec_type: *b"ARMO",
                form_id: 0x0001_3989,
                flags: 0,
                editor_id: "ArmorDaedricCuirass".to_string(),
                full_name: "Daedric Cuirass".to_string(),
                fields: vec![
                    (*b"DATA", "Armor Rating".to_string(), "7200 (72.0 MLU Artifact Tier AR)".to_string()),
                    (*b"DATA", "Weight & Value".to_string(), "Weight 60.0 / Value 12000".to_string()),
                    // Reverts Ordinator's keyword and intrinsic enchantment unless patched!
                    (*b"KWDA", "Armor Keywords".to_string(), "ArmorHeavy, ArmorCuirass, ArmorMaterialDaedric".to_string()),
                    (*b"EITM", "Intrinsic Enchantment".to_string(), "None".to_string()),
                ],
            },
        ],
    );
    fs::write(mod5_dir.join("MLU.esp"), mlu_bytes)?;
    write_dummy_nif(
        &mod5_dir.join("meshes/weapons/ebonyblade/ebonyblade.nif"),
        "MLU Thin-Scabbard Ebony Blade Mesh v2.1",
        false,
    )?;
    // Outdated loose script bundled in MLU that conflicts with USSEP's QUST:000241B0!
    write_dummy_pex(
        &mod5_dir.join("scripts/qf_dunbleakfallsbarrow_000241b0.pex"),
        "QF_dunBleakFallsBarrow_000241B0::MLU_OldVanillaCopy_MISSING_USSEP_ALIAS_GUARD",
    )?;

    // -------------------------------------------------------------------------
    // 06. Bijin Warmaidens
    // -------------------------------------------------------------------------
    let mod6_dir = mods_dir.join("06_Bijin_Warmaidens");
    fs::create_dir_all(mod6_dir.join("meshes/actors/character/facegendata/facegeom/skyrim.esm"))?;
    fs::create_dir_all(mod6_dir.join("textures/actors/character/facegendata/facetint/skyrim.esm"))?;
    let bijin_bytes = build_binary_plugin(
        0,
        "rxkx22",
        "Bijin Warmaidens SE - High-Poly NPC FaceGen Overhaul",
        &["Skyrim.esm"],
        &[PluginRecordSpec {
            rec_type: *b"NPC_",
            form_id: 0x0001_347E,
            flags: 0,
            editor_id: "HousecarlWhiterun".to_string(),
            full_name: "Lydia".to_string(),
            fields: vec![
                (*b"ACBS", "Level / Calc Bounds".to_string(), "PC Mult 1.00 (Min 6, Max 50)".to_string()),
                (*b"ACBS", "Base Health / Stamina".to_string(), "HP 100 / Stam 100 / Mag 50".to_string()),
                (*b"RNAM", "HeadParts (FaceGen)".to_string(), "BijinLydiaHead01, KS_Hairdo_WavyBrunette, EyesBijinAmber02".to_string()),
                (*b"QNAM", "Skin Texture Tint".to_string(), "RGB(244, 216, 205) BijinFairSkin".to_string()),
                (*b"PKID", "AI Packages".to_string(), "DefaultFollowerPackage, HousecarlGreetPackage".to_string()),
                (*b"PRKR", "Combat Perks".to_string(), "ShieldWall00".to_string()),
                (*b"DOFT", "Default Outfit".to_string(), "ArmorSteelOutfitNoHelmet".to_string()),
            ],
        }],
    );
    fs::write(mod6_dir.join("Bijin Warmaidens.esp"), bijin_bytes)?;
    write_dummy_nif(
        &mod6_dir.join("meshes/actors/character/facegendata/facegeom/skyrim.esm/0001347e.nif"),
        "Bijin Lydia High-Poly FaceGen NIF (Requires HeadParts: BijinLydiaHead01, KS_Hairdo_WavyBrunette)",
        false,
    )?;
    fs::write(
        mod6_dir.join("textures/actors/character/facegendata/facetint/skyrim.esm/0001347e.dds"),
        b"DDS |\x00\x00\x00BIJIN_LYDIA_FACETINT_DDS",
    )?;

    // -------------------------------------------------------------------------
    // 07. AI Overhaul - Combat & Perks
    // -------------------------------------------------------------------------
    let mod7_dir = mods_dir.join("07_AI_Combat_Overhaul");
    fs::create_dir_all(&mod7_dir)?;
    let ai_bytes = build_binary_plugin(
        0,
        "SpiderAkira & mnikjom",
        "AI Overhaul - Dynamic NPC Schedules, Combat Packages & Follower Perks",
        &["Skyrim.esm", "Unofficial Skyrim Special Edition Patch.esp"],
        &[PluginRecordSpec {
            rec_type: *b"NPC_",
            form_id: 0x0001_347E,
            flags: 0,
            editor_id: "HousecarlWhiterun".to_string(),
            full_name: "Lydia".to_string(),
            fields: vec![
                (*b"ACBS", "Level / Calc Bounds".to_string(), "PC Mult 1.25 (Min 10, Max 80 Uncapped)".to_string()),
                (*b"ACBS", "Base Health / Stamina".to_string(), "HP 220 / Stam 190 / Mag 50".to_string()),
                // Notice: AI Overhaul keeps vanilla HeadParts/SkinTint, causing Dark Face Bug when loaded after Bijin!
                (*b"RNAM", "HeadParts (FaceGen)".to_string(), "FemaleHeadNord, HairFemaleNord01, EyesFemaleHumanBrown".to_string()),
                (*b"QNAM", "Skin Texture Tint".to_string(), "RGB(218, 192, 178) VanillaNord".to_string()),
                (*b"PKID", "AI Packages".to_string(), "AIO_WhiterunMarketSandbox, AIO_DragonsreachDining, DefaultFollowerPackage".to_string()),
                (*b"PRKR", "Combat Perks".to_string(), "ShieldWall80, DeflectArrows, ArmoredJuggernaut40, PowerBash".to_string()),
                (*b"DOFT", "Default Outfit".to_string(), "ArmorWolfCompanionsOutfit".to_string()),
            ],
        }],
    );
    fs::write(
        mod7_dir.join("AI Overhaul - Combat & Perks.esp"),
        ai_bytes,
    )?;

    // -------------------------------------------------------------------------
    // 08. Cathedral Weathers and Seasons
    // -------------------------------------------------------------------------
    let mod8_dir = mods_dir.join("08_Cathedral_Weathers");
    fs::create_dir_all(&mod8_dir)?;
    let cw_bytes = build_binary_plugin(
        0,
        "Jonx0r",
        "Cathedral Weathers and Seasons - Horizon & Volumetric Atmosphere Overhaul",
        &["Skyrim.esm"],
        &[PluginRecordSpec {
            rec_type: *b"WTHR",
            form_id: 0x0001_2FD0,
            flags: 0,
            editor_id: "SkyrimClear".to_string(),
            full_name: "Cathedral Crisp Clear".to_string(),
            fields: vec![
                (*b"DNAM", "Cloud Speed & Layers".to_string(), "Layer0=0.18, Layer1=0.11 (Cathedral 4K Cumulus)".to_string()),
                (*b"FNAM", "Fog Near / Far Distance".to_string(), "Near=4500, Far=140000, Pow=1.15 (Distant Mountain Clarity)".to_string()),
                (*b"NAM0", "Horizon & Sky Colors".to_string(), "Day=#6E96C4, Sunset=#E86A38, Night=#070A12 (Seamless Horizon)".to_string()),
                (*b"HNAM", "Volumetric Lighting".to_string(), "GodraysIntensity=0.82 (Cathedral Mie Scattering)".to_string()),
            ],
        }],
    );
    fs::write(mod8_dir.join("Cathedral Weathers.esp"), cw_bytes)?;

    // -------------------------------------------------------------------------
    // 09. Lux Interior Lighting (Lux.esp)
    // -------------------------------------------------------------------------
    let mod9_dir = mods_dir.join("09_Lux_Lighting");
    fs::create_dir_all(&mod9_dir)?;
    let lux_bytes = build_binary_plugin(
        FLAG_ESL,
        "GGUNIT",
        "Lux v6.7 - Physically Based Interior Lighting & Shadow-Caster Overhaul",
        &["Skyrim.esm"],
        &[PluginRecordSpec {
            rec_type: *b"CELL",
            form_id: 0x0001_643A,
            flags: 0,
            editor_id: "WhiterunDragonsreach".to_string(),
            full_name: "Dragonsreach".to_string(),
            fields: vec![
                (*b"LTMP", "Lighting Template".to_string(), "Lux_Template_Dragonsreach_Dark (FE009801)".to_string()),
                (*b"XCLL", "Ambient / Directional Light".to_string(), "Amb #0B0A0D / Dir #1C1822 (4 Split Shadow-Casters + Beam Mesh)".to_string()),
                (*b"XCIM", "ImageSpace Adapter".to_string(), "Lux_IS_Dragonsreach_HighContrast (FE009802)".to_string()),
                // Notice: Lux reverts JK's cell water height and placed static refs unless patched!
                (*b"XCLW", "Cell Water Height".to_string(), "-2048.0".to_string()),
                (*b"XCLR", "Placed Static Refs".to_string(), "412 Vanilla + 38 Lux Window Light Shafts (Missing JK's 184 Refs!)".to_string()),
            ],
        }],
    );
    fs::write(mod9_dir.join("Lux.esp"), lux_bytes)?;

    // Initial workspace state intentionally mirrors a user's messy MO2 + LOOT setup BEFORE Loadstone fixes it:
    // - Load order has sub-optimal ordering and unresolved 3-way subrecord conflicts
    // - Split-brain desyncs exist between VFS winners and Plugin winners
    let state = WorkspaceState {
        game_name: "The Elder Scrolls V: Skyrim Special Edition".to_string(),
        game_version: "1.6.1170 (Steam / Proton 9.0-3)".to_string(),
        vfs_backend: "fuse-overlayfs + Atomic Hardlink Staging (Linux / SteamOS Native)".to_string(),
        mods: vec![
            ModMetadata {
                id: "00_Skyrim_Base".to_string(),
                name: "Skyrim Base Master (Skyrim.esm)".to_string(),
                version: "1.6.1170".to_string(),
                category: "Core Master".to_string(),
                enabled: true,
                vfs_priority: 0,
                plugin_file: Some("Skyrim.esm".to_string()),
                load_order: Some(0),
                tier_hint: 0,
                nexus_id: 0,
                author: "Bethesda Game Studios".to_string(),
                notes: "Official base game records and assets".to_string(),
            },
            ModMetadata {
                id: "01_USSEP".to_string(),
                name: "Unofficial Skyrim Special Edition Patch".to_string(),
                version: "4.3.2".to_string(),
                category: "Bugfixes & Foundation".to_string(),
                enabled: true,
                vfs_priority: 1,
                plugin_file: Some("Unofficial Skyrim Special Edition Patch.esp".to_string()),
                load_order: Some(1),
                tier_hint: 1,
                nexus_id: 266,
                author: "Arthmoor & USKP Team".to_string(),
                notes: "ESM+ESL flagged foundational bugfix master".to_string(),
            },
            ModMetadata {
                id: "02_SMIM".to_string(),
                name: "Static Mesh Improvement Mod (SMIM)".to_string(),
                version: "2.08".to_string(),
                category: "Meshes & Models".to_string(),
                enabled: true,
                vfs_priority: 2,
                plugin_file: Some("SMIM-SE-Merged-All.esp".to_string()),
                load_order: Some(2),
                tier_hint: 2,
                nexus_id: 659,
                author: "Brumbek".to_string(),
                notes: "Base 3D high-poly architectural and clutter meshes".to_string(),
            },
            ModMetadata {
                id: "03_JKs_Skyrim".to_string(),
                name: "JK's Skyrim All-in-One".to_string(),
                version: "1.7".to_string(),
                category: "Cities & World Layout".to_string(),
                enabled: true,
                vfs_priority: 3,
                plugin_file: Some("JKs Skyrim.esp".to_string()),
                load_order: Some(3),
                tier_hint: 3,
                nexus_id: 6289,
                author: "Jkrojmal".to_string(),
                notes: "Overhauls city exteriors and Dragonsreach interior layout".to_string(),
            },
            ModMetadata {
                id: "04_Ordinator_Perks".to_string(),
                name: "Ordinator - Perks of Skyrim".to_string(),
                version: "9.31.0".to_string(),
                category: "Perks & Gameplay".to_string(),
                enabled: true,
                vfs_priority: 4,
                plugin_file: Some("Ordinator - Perks of Skyrim.esp".to_string()),
                load_order: Some(4),
                tier_hint: 4,
                nexus_id: 1137,
                author: "EnaiSiaion".to_string(),
                notes: "Adds 400+ perks and weapon/armor scaling keywords".to_string(),
            },
            ModMetadata {
                id: "05_Morrowloot_Ultimate".to_string(),
                name: "MorrowLoot Ultimate (MLU)".to_string(),
                version: "2.0e".to_string(),
                category: "Loot & Encounter Zones".to_string(),
                enabled: true,
                vfs_priority: 5,
                plugin_file: Some("MLU.esp".to_string()),
                load_order: Some(5),
                tier_hint: 4,
                nexus_id: 3058,
                author: "Chocolambot".to_string(),
                notes: "De-levels artifacts & world loot; bundles older quest script".to_string(),
            },
            ModMetadata {
                id: "06_Bijin_Warmaidens".to_string(),
                name: "Bijin Warmaidens SE".to_string(),
                version: "3.1.3".to_string(),
                category: "NPC Visual Overhaul".to_string(),
                enabled: true,
                vfs_priority: 7, // Wins 0001347e.nif in VFS!
                plugin_file: Some("Bijin Warmaidens.esp".to_string()),
                load_order: Some(6), // Loses NPC_:0001347E to AI Overhaul at #7 -> Dark Face Bug!
                tier_hint: 6,
                nexus_id: 1825,
                author: "rxkx22".to_string(),
                notes: "High-poly FaceGen NIFs + custom NPC headparts for Lydia & housecarls".to_string(),
            },
            ModMetadata {
                id: "07_AI_Combat_Overhaul".to_string(),
                name: "AI Overhaul - Combat & Perks".to_string(),
                version: "1.8.6".to_string(),
                category: "NPC AI & Combat".to_string(),
                enabled: true,
                vfs_priority: 6,
                plugin_file: Some("AI Overhaul - Combat & Perks.esp".to_string()),
                load_order: Some(7), // Currently loads AFTER Bijin Warmaidens, causing Dark Face Bug!
                tier_hint: 5,
                nexus_id: 21654,
                author: "SpiderAkira & mnikjom".to_string(),
                notes: "Overhauls NPC AI packages and combat perks (reverts FaceGen headparts)".to_string(),
            },
            ModMetadata {
                id: "08_Cathedral_Weathers".to_string(),
                name: "Cathedral Weathers and Seasons".to_string(),
                version: "2.41".to_string(),
                category: "Weather & Atmosphere".to_string(),
                enabled: true,
                vfs_priority: 8,
                plugin_file: Some("Cathedral Weathers.esp".to_string()),
                load_order: Some(8),
                tier_hint: 7,
                nexus_id: 24791,
                author: "Jonx0r".to_string(),
                notes: "Overhauls exterior weather records and volumetric fog".to_string(),
            },
            ModMetadata {
                id: "09_Lux_Lighting".to_string(),
                name: "Lux Interior Lighting".to_string(),
                version: "6.7".to_string(),
                category: "Interior Lighting".to_string(),
                enabled: true,
                vfs_priority: 9,
                plugin_file: Some("Lux.esp".to_string()),
                load_order: Some(9),
                tier_hint: 8,
                nexus_id: 43158,
                author: "GGUNIT".to_string(),
                notes: "ESL-flagged physically based interior lighting overhaul".to_string(),
            },
        ],
        user_rules: vec![UserLoadRule {
            id: "rule-lux-late".to_string(),
            must_load_after: "Lux.esp".to_string(),
            target_plugin: "JKs Skyrim.esp".to_string(),
            reason: "Interior lighting templates must load after interior architecture overhauls".to_string(),
        }],
        cell_overrides: std::collections::BTreeMap::new(),
        synthesis_patch_built: false,
        synthesis_patch_timestamp: None,
    };

    save_workspace_state(workspace_dir, &state)?;
    Ok(state)
}

pub fn save_workspace_state(workspace_dir: &Path, state: &WorkspaceState) -> io::Result<()> {
    let state_file = workspace_dir.join("workspace_state.json");
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    fs::write(state_file, json)
}

fn write_dummy_nif(path: &Path, description: &str, corrupt_flag: bool) -> io::Result<()> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"Gamebryo File Format, Version 20.2.0.7\n");
    bytes.extend_from_slice(&[0x14, 0x02, 0x00, 0x07]); // Version 20.2.0.7
    if corrupt_flag {
        bytes.extend_from_slice(b"BSTriShape::Flags=0x0051_CORRUPT_TANGENT_SPACE_SHADOW_CASTER\n");
    } else {
        bytes.extend_from_slice(b"BSTriShape::Flags=0x0014_VALID_SSE_VERTEX_DESC\n");
    }
    bytes.extend_from_slice(description.as_bytes());
    fs::write(path, bytes)
}

fn write_dummy_pex(path: &Path, symbol_info: &str) -> io::Result<()> {
    let mut bytes = Vec::new();
    // Creation Engine Papyrus `.pex` big-endian magic `0xFA57C0DE`
    bytes.extend_from_slice(&[0xFA, 0x57, 0xC0, 0xDE, 0x03, 0x02]);
    bytes.extend_from_slice(symbol_info.as_bytes());
    fs::write(path, bytes)
}

