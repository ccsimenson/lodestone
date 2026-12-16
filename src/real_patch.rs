//! Safe, game-valid binary patch generator for real Skyrim SE & Oblivion installations.
//!
//! Writes `Data/Ostryx_Lodestone_Patch.esp` by merging additive list conflicts (`LVLI`, `LVLN`,
//! `LVSP`, `FLST`) across active plugins with:
//!   * `flate2` zlib decompression for `0x00040000` compressed records
//!   * Deterministic FormID remapping to the patch's minimal ordered `MAST` table
//!   * Strict guards: skips `FLAG_DELETED` (0x20) records, skips `VMAD`/`COED`/unmappable `0xFE`
//!     FormIDs, caps `LVLO` entries at 255 (`LLCT` u8 limit), never touches nested `CELL`/`WRLD`
//!     GRUPs, and flags Skyrim SE patches as `FLAG_ESL` (0x200) so no full plugin slot is used.

use crate::esp_binary::FLAG_DELETED;
use crate::real_skyrim::{detect_game_kind_from_data_dir, lodestone_app_data_dir, user_home_dir, GameKind};
use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

const FLAG_COMPRESSED: u32 = 0x0004_0000;
const FLAG_ESL: u32 = 0x0000_0200;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct CanonicalFormId {
    origin: String, // lowercase plugin filename
    local_id: u32,  // 24-bit local ID (0x00FFFFFF)
}

#[derive(Debug, Clone)]
struct LvloEntry {
    level: u16,
    pad1: u16,
    form: CanonicalFormId,
    count: u16,
    pad2: u16,
}

#[derive(Debug, Clone)]
struct ParsedListRecord {
    rec_type: [u8; 4],
    canonical_id: CanonicalFormId,
    edid: Vec<u8>,
    obnd: Option<Vec<u8>>,
    lvld: Option<Vec<u8>>,
    lvlf: Option<Vec<u8>>,
    lvlg: Option<CanonicalFormId>,
    lvlo: Vec<LvloEntry>,
    lnam: Vec<CanonicalFormId>,
    raw_hash: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct RealPatchOptions {
    pub merge_lvli: bool,
    pub merge_lvln_lvsp: bool,
    pub merge_flst: bool,
}

impl Default for RealPatchOptions {
    fn default() -> Self {
        Self {
            merge_lvli: true,
            merge_lvln_lvsp: true,
            merge_flst: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RealPatchResult {
    pub patch_path: String,
    pub merged_records: usize,
    pub masters_count: usize,
    pub bytes_written: usize,
    pub message: String,
}

fn u16le(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Resolves a raw 32-bit FormID from a source plugin into a canonical `(origin, local_id)`.
/// Returns `None` for `0` (null FormID) or ambiguous `0xFE` ESL-packed FormIDs.
fn resolve_form_id(
    raw: u32,
    plugin_lower: &str,
    masters_lower: &[String],
) -> Option<CanonicalFormId> {
    if raw == 0 {
        return None;
    }
    let idx = (raw >> 24) as usize;
    if idx == 0xFE {
        // 0xFE FormIDs pack an ESL slot index in bits 12..23; skip unless we have an exact
        // unambiguous self-reference and no ESL masters, to avoid ever mis-mapping a FormID.
        return None;
    }
    let origin = if idx < masters_lower.len() {
        masters_lower[idx].clone()
    } else {
        plugin_lower.to_string()
    };
    Some(CanonicalFormId {
        origin,
        local_id: raw & 0x00FF_FFFF,
    })
}

fn read_tes4_masters(data: &[u8], rec_hdr_size: usize) -> Option<(usize, Vec<String>)> {
    if data.len() < rec_hdr_size || &data[0..4] != b"TES4" {
        return None;
    }
    let tes4_size = u32le(data, 4)? as usize;
    let payload = data.get(rec_hdr_size..rec_hdr_size + tes4_size)?;
    let mut masters = Vec::new();
    let mut i = 0usize;
    while i + 6 <= payload.len() {
        let sig = &payload[i..i + 4];
        let sz = u16le(payload, i + 4)? as usize;
        i += 6;
        let sub = payload.get(i..i + sz)?;
        if sig == b"MAST" {
            let end = sub.iter().position(|&b| b == 0).unwrap_or(sub.len());
            masters.push(String::from_utf8_lossy(&sub[..end]).to_lowercase());
        }
        i += sz;
    }
    Some((rec_hdr_size + tes4_size, masters))
}

fn decode_record_payload(raw: &[u8], flags: u32) -> Option<Vec<u8>> {
    if (flags & FLAG_COMPRESSED) == 0 {
        return Some(raw.to_vec());
    }
    if raw.len() < 4 {
        return None;
    }
    let expected_len = u32le(raw, 0)? as usize;
    if expected_len > 32 * 1024 * 1024 {
        return None;
    }
    let mut dec = ZlibDecoder::new(&raw[4..]);
    let mut out = Vec::with_capacity(expected_len);
    dec.read_to_end(&mut out).ok()?;
    if out.len() != expected_len {
        return None;
    }
    Some(out)
}

fn parse_list_record(
    rec_type: [u8; 4],
    form_id: u32,
    flags: u32,
    raw_payload: &[u8],
    plugin_lower: &str,
    masters_lower: &[String],
) -> Option<ParsedListRecord> {
    if (flags & FLAG_DELETED) != 0 {
        return None;
    }
    let canonical_id = resolve_form_id(form_id, plugin_lower, masters_lower)?;
    let payload = decode_record_payload(raw_payload, flags)?;
    let raw_hash = fnv1a(&payload);

    let mut edid = Vec::new();
    let mut obnd = None;
    let mut lvld = None;
    let mut lvlf = None;
    let mut lvlg = None;
    let mut lvlo = Vec::new();
    let mut lnam = Vec::new();

    let mut i = 0usize;
    while i + 6 <= payload.len() {
        let sig: [u8; 4] = payload[i..i + 4].try_into().ok()?;
        let sz = u16le(&payload, i + 4)? as usize;
        i += 6;
        let sub = payload.get(i..i + sz)?;
        i += sz;

        match &sig {
            b"EDID" => edid = sub.to_vec(),
            b"OBND" => obnd = Some(sub.to_vec()),
            b"LVLD" => lvld = Some(sub.to_vec()),
            b"LVLF" => lvlf = Some(sub.to_vec()),
            b"LVLG" => {
                if sub.len() == 4 {
                    let raw_f = u32le(sub, 0)?;
                    lvlg = Some(resolve_form_id(raw_f, plugin_lower, masters_lower)?);
                } else {
                    return None;
                }
            }
            b"LLCT" => {}
            b"LVLO" => {
                // Skyrim SE LVLO is 12 bytes: level(u16), pad(u16), form_id(u32), count(u16), pad(u16)
                // Oblivion LVLO is 8 bytes: level(u16), pad(u16), form_id(u32) -> skip non-12-byte for safety
                if sub.len() == 12 {
                    let level = u16le(sub, 0)?;
                    let pad1 = u16le(sub, 2)?;
                    let raw_f = u32le(sub, 4)?;
                    let form = resolve_form_id(raw_f, plugin_lower, masters_lower)?;
                    let count = u16le(sub, 8)?;
                    let pad2 = u16le(sub, 10)?;
                    lvlo.push(LvloEntry {
                        level,
                        pad1,
                        form,
                        count,
                        pad2,
                    });
                } else {
                    return None;
                }
            }
            b"LNAM" => {
                if sub.len() == 4 {
                    let raw_f = u32le(sub, 0)?;
                    lnam.push(resolve_form_id(raw_f, plugin_lower, masters_lower)?);
                } else {
                    return None;
                }
            }
            // Any complex/unexpected subrecord (VMAD, COED, MODL, etc.) -> skip record for 100% safety
            _ => return None,
        }
    }

    Some(ParsedListRecord {
        rec_type,
        canonical_id,
        edid,
        obnd,
        lvld,
        lvlf,
        lvlg,
        lvlo,
        lnam,
        raw_hash,
    })
}

fn scan_plugin_lists(path: &Path, plugin_lower: &str, rec_hdr_size: usize) -> Vec<ParsedListRecord> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let Some((mut pos, masters_lower)) = read_tes4_masters(&bytes, rec_hdr_size) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    while pos + rec_hdr_size <= bytes.len() {
        let sig = &bytes[pos..pos + 4];
        if sig != b"GRUP" {
            break;
        }
        let Some(grup_size) = u32le(&bytes, pos + 4).map(|s| s as usize) else {
            break;
        };
        if grup_size < rec_hdr_size || pos + grup_size > bytes.len() {
            break;
        }
        let label: [u8; 4] = bytes[pos + 8..pos + 12].try_into().unwrap_or([0; 4]);
        let group_type = u32le(&bytes, pos + 12).unwrap_or(99);
        let is_target = group_type == 0
            && matches!(&label, b"LVLI" | b"LVLN" | b"LVSP" | b"FLST");

        if is_target {
            let grup_end = pos + grup_size;
            let mut rpos = pos + rec_hdr_size;
            while rpos + rec_hdr_size <= grup_end {
                let rsig: [u8; 4] = bytes[rpos..rpos + 4].try_into().unwrap_or([0; 4]);
                if &rsig == b"GRUP" {
                    let sub_sz = u32le(&bytes, rpos + 4).unwrap_or(0) as usize;
                    if sub_sz < rec_hdr_size {
                        break;
                    }
                    rpos += sub_sz;
                    continue;
                }
                let rsize = u32le(&bytes, rpos + 4).unwrap_or(0) as usize;
                let rflags = u32le(&bytes, rpos + 8).unwrap_or(0);
                let form_id = u32le(&bytes, rpos + 12).unwrap_or(0);
                let pay_start = rpos + rec_hdr_size;
                let pay_end = (pay_start + rsize).min(grup_end);
                if rsig == label {
                    if let Some(parsed) = parse_list_record(
                        rsig,
                        form_id,
                        rflags,
                        &bytes[pay_start..pay_end],
                        plugin_lower,
                        &masters_lower,
                    ) {
                        out.push(parsed);
                    }
                }
                rpos = pay_end;
            }
        }
        pos += grup_size;
    }
    out
}

fn active_load_order(data_dir: &Path, plugins_txt: &Path, game: GameKind) -> Vec<String> {
    let mut disk_ci: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(rd) = fs::read_dir(data_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let low = n.to_lowercase();
            if low.ends_with(".esp") || low.ends_with(".esm") || low.ends_with(".esl") {
                disk_ci.insert(low, n);
            }
        }
    }

    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push_if_exists = |name: &str| {
        let low = name.to_lowercase();
        if low == "ostryx_lodestone_patch.esp" {
            return;
        }
        if let Some(actual) = disk_ci.get(&low) {
            if seen.insert(low) {
                order.push(actual.clone());
            }
        }
    };

    if game.uses_20byte_tes4_header() || game.uses_tes3_header() {
        push_if_exists(game.primary_esm_name());
    } else if game == GameKind::Fallout4 {
        for base in [
            "Fallout4.esm",
            "DLCRobot.esm",
            "DLCworkshop01.esm",
            "DLCCoast.esm",
            "DLCworkshop02.esm",
            "DLCworkshop03.esm",
            "DLCNukaWorld.esm",
        ] {
            push_if_exists(base);
        }
    } else if game == GameKind::Starfield {
        for base in [
            "Starfield.esm",
            "ShatteredSpace.esm",
            "Constellation.esm",
            "OldMars.esm",
            "BlueprintShips-Starfield.esm",
        ] {
            push_if_exists(base);
        }
    } else {
        for base in [
            "Skyrim.esm",
            "Update.esm",
            "Dawnguard.esm",
            "HearthFires.esm",
            "Dragonborn.esm",
            "_ResourcePack.esl",
        ] {
            push_if_exists(base);
        }
        if let Some(root) = data_dir.parent() {
            let ccc = root.join("Skyrim.ccc");
            if let Ok(raw) = fs::read_to_string(ccc) {
                for l in raw.lines() {
                    let t = l.trim();
                    if !t.is_empty() {
                        push_if_exists(t);
                    }
                }
            }
        }
    }

    if let Ok(raw) = fs::read_to_string(plugins_txt) {
        let uses_ast = game.uses_asterisks_in_plugins_txt();
        for l in raw.lines() {
            let t = l.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            if uses_ast {
                if let Some(rest) = t.strip_prefix('*') {
                    push_if_exists(rest.trim());
                }
            } else {
                push_if_exists(t);
            }
        }
    }
    order
}

fn subrec(sig: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(6 + payload.len());
    v.extend_from_slice(sig);
    v.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    v.extend_from_slice(payload);
    v
}

fn rec_hdr_24(sig: &[u8; 4], size: u32, flags: u32, form_id: u32) -> [u8; 24] {
    let mut h = [0u8; 24];
    h[0..4].copy_from_slice(sig);
    h[4..8].copy_from_slice(&size.to_le_bytes());
    h[8..12].copy_from_slice(&flags.to_le_bytes());
    h[12..16].copy_from_slice(&form_id.to_le_bytes());
    // bytes 20..24: Form Version 44 (0x2C) for Skyrim SE
    h[20..22].copy_from_slice(&44u16.to_le_bytes());
    h
}

/// Scans active plugins in `data_dir` and writes a safe, game-valid `Data/Ostryx_Lodestone_Patch.esp`
/// merging conflicting leveled lists (`LVLI`, `LVLN`, `LVSP`) and form lists (`FLST`).
pub fn synthesize_real_patch(data_dir: &Path, plugins_txt: &Path) -> io::Result<RealPatchResult> {
    synthesize_real_patch_with_options(data_dir, plugins_txt, RealPatchOptions::default())
}

/// Scans active plugins in `data_dir` and writes a safe, game-valid `Data/Ostryx_Lodestone_Patch.esp`
/// with caller-selected merge categories.
pub fn synthesize_real_patch_with_options(
    data_dir: &Path,
    plugins_txt: &Path,
    opts: RealPatchOptions,
) -> io::Result<RealPatchResult> {
    let game = detect_game_kind_from_data_dir(data_dir);
    if game != GameKind::SkyrimSe {
        return Ok(RealPatchResult {
            patch_path: String::new(),
            merged_records: 0,
            masters_count: 0,
            bytes_written: 0,
            message: "Real-mode binary patch synthesis is currently enabled for Skyrim Special Edition only.".to_string(),
        });
    }

    let order = active_load_order(data_dir, plugins_txt, game);
    let slot_index: BTreeMap<String, usize> = order
        .iter()
        .enumerate()
        .map(|(i, n)| (n.to_lowercase(), i))
        .collect();
    let actual_case: BTreeMap<String, String> = order
        .iter()
        .map(|n| (n.to_lowercase(), n.clone()))
        .collect();

    let mut by_form: BTreeMap<([u8; 4], CanonicalFormId), Vec<ParsedListRecord>> = BTreeMap::new();
    for plugin_name in &order {
        let low = plugin_name.to_lowercase();
        let path = data_dir.join(plugin_name);
        for rec in scan_plugin_lists(&path, &low, 24) {
            by_form
                .entry((rec.rec_type, rec.canonical_id.clone()))
                .or_default()
                .push(rec);
        }
    }

    // Only merge records touched by 2+ active plugins that actually differ.
    struct MergedRecord {
        rec_type: [u8; 4],
        canonical_id: CanonicalFormId,
        edid: Vec<u8>,
        obnd: Option<Vec<u8>>,
        lvld: Option<Vec<u8>>,
        lvlf: Option<Vec<u8>>,
        lvlg: Option<CanonicalFormId>,
        lvlo: Vec<LvloEntry>,
        lnam: Vec<CanonicalFormId>,
    }

    let mut merged = Vec::new();
    let mut needed_masters: BTreeSet<String> = BTreeSet::new();

    for ((rec_type, cid), touches) in by_form {
        if (&rec_type == b"LVLI" && !opts.merge_lvli)
            || ((&rec_type == b"LVLN" || &rec_type == b"LVSP") && !opts.merge_lvln_lvsp)
            || (&rec_type == b"FLST" && !opts.merge_flst)
        {
            continue;
        }
        if touches.len() < 2 {
            continue;
        }
        let first_h = touches[0].raw_hash;
        if touches.iter().all(|t| t.raw_hash == first_h) {
            continue;
        }
        if !slot_index.contains_key(&cid.origin) {
            continue;
        }

        let last = touches.last().unwrap();
        let mut lvlo_merged = Vec::new();
        let mut seen_lvlo = BTreeSet::new();
        for t in &touches {
            for e in &t.lvlo {
                if !slot_index.contains_key(&e.form.origin) {
                    continue;
                }
                let key = (e.level, e.form.clone(), e.count);
                if seen_lvlo.insert(key) && lvlo_merged.len() < 255 {
                    lvlo_merged.push(e.clone());
                }
            }
        }

        let mut lnam_merged = Vec::new();
        let mut seen_lnam = BTreeSet::new();
        for t in &touches {
            for f in &t.lnam {
                if !slot_index.contains_key(&f.origin) {
                    continue;
                }
                if seen_lnam.insert(f.clone()) {
                    lnam_merged.push(f.clone());
                }
            }
        }

        if let Some(ref g) = last.lvlg {
            if !slot_index.contains_key(&g.origin) {
                continue;
            }
            needed_masters.insert(g.origin.clone());
        }
        needed_masters.insert(cid.origin.clone());
        for e in &lvlo_merged {
            needed_masters.insert(e.form.origin.clone());
        }
        for f in &lnam_merged {
            needed_masters.insert(f.origin.clone());
        }

        merged.push(MergedRecord {
            rec_type,
            canonical_id: cid,
            edid: last.edid.clone(),
            obnd: last.obnd.clone(),
            lvld: last.lvld.clone(),
            lvlf: last.lvlf.clone(),
            lvlg: last.lvlg.clone(),
            lvlo: lvlo_merged,
            lnam: lnam_merged,
        });
    }

    if merged.is_empty() {
        return Ok(RealPatchResult {
            patch_path: String::new(),
            merged_records: 0,
            masters_count: 0,
            bytes_written: 0,
            message: "No conflicting leveled-list (LVLI/LVLN/LVSP) or form-list (FLST) overrides needed merging in your active load order.".to_string(),
        });
    }

    let mut masters_sorted: Vec<String> = needed_masters.into_iter().collect();
    masters_sorted.sort_by_key(|m| slot_index.get(m).copied().unwrap_or(usize::MAX));
    if masters_sorted.len() > 254 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Patch would require more than 254 masters; aborting safely.",
        ));
    }
    let master_idx: BTreeMap<String, u32> = masters_sorted
        .iter()
        .enumerate()
        .map(|(i, m)| (m.clone(), i as u32))
        .collect();
    let remap = |c: &CanonicalFormId| -> u32 {
        let idx = master_idx[&c.origin];
        (idx << 24) | (c.local_id & 0x00FF_FFFF)
    };

    let mut grouped: BTreeMap<[u8; 4], Vec<Vec<u8>>> = BTreeMap::new();
    for m in &merged {
        let mut subs = Vec::new();
        if !m.edid.is_empty() {
            subs.extend_from_slice(&subrec(b"EDID", &m.edid));
        }
        if let Some(ref obnd) = m.obnd {
            subs.extend_from_slice(&subrec(b"OBND", obnd));
        }
        if let Some(ref lvld) = m.lvld {
            subs.extend_from_slice(&subrec(b"LVLD", lvld));
        }
        if let Some(ref lvlf) = m.lvlf {
            subs.extend_from_slice(&subrec(b"LVLF", lvlf));
        }
        if let Some(ref lvlg) = m.lvlg {
            subs.extend_from_slice(&subrec(b"LVLG", &remap(lvlg).to_le_bytes()));
        }
        if &m.rec_type != b"FLST" {
            subs.extend_from_slice(&subrec(b"LLCT", &[m.lvlo.len() as u8]));
            for e in &m.lvlo {
                let mut buf = [0u8; 12];
                buf[0..2].copy_from_slice(&e.level.to_le_bytes());
                buf[2..4].copy_from_slice(&e.pad1.to_le_bytes());
                buf[4..8].copy_from_slice(&remap(&e.form).to_le_bytes());
                buf[8..10].copy_from_slice(&e.count.to_le_bytes());
                buf[10..12].copy_from_slice(&e.pad2.to_le_bytes());
                subs.extend_from_slice(&subrec(b"LVLO", &buf));
            }
        } else {
            for f in &m.lnam {
                subs.extend_from_slice(&subrec(b"LNAM", &remap(f).to_le_bytes()));
            }
        }
        let rh = rec_hdr_24(&m.rec_type, subs.len() as u32, 0, remap(&m.canonical_id));
        let mut rec_bytes = Vec::with_capacity(24 + subs.len());
        rec_bytes.extend_from_slice(&rh);
        rec_bytes.extend_from_slice(&subs);
        grouped.entry(m.rec_type).or_default().push(rec_bytes);
    }

    let total_grup_and_recs = merged.len() + grouped.len();
    let mut tes4_subs = Vec::new();
    let mut hedr = Vec::with_capacity(12);
    hedr.extend_from_slice(&1.70f32.to_le_bytes());
    hedr.extend_from_slice(&(total_grup_and_recs as u32).to_le_bytes());
    hedr.extend_from_slice(&0x0000_0800u32.to_le_bytes());
    tes4_subs.extend_from_slice(&subrec(b"HEDR", &hedr));
    tes4_subs.extend_from_slice(&subrec(b"CNAM", b"Lodestone Binary Patcher\0"));
    tes4_subs.extend_from_slice(&subrec(
        b"SNAM",
        b"Safe merged leveled lists (LVLI/LVLN/LVSP) and form lists (FLST)\0",
    ));
    for m in &masters_sorted {
        let name = actual_case.get(m).map(|s| s.as_str()).unwrap_or(m.as_str());
        let mut z = name.as_bytes().to_vec();
        z.push(0);
        tes4_subs.extend_from_slice(&subrec(b"MAST", &z));
        tes4_subs.extend_from_slice(&subrec(b"DATA", &0u64.to_le_bytes()));
    }

    let mut out = Vec::new();
    out.extend_from_slice(&rec_hdr_24(b"TES4", tes4_subs.len() as u32, FLAG_ESL, 0));
    out.extend_from_slice(&tes4_subs);

    for (label, recs) in grouped {
        let payload_len: usize = recs.iter().map(|r| r.len()).sum();
        let mut gh = [0u8; 24];
        gh[0..4].copy_from_slice(b"GRUP");
        gh[4..8].copy_from_slice(&((24 + payload_len) as u32).to_le_bytes());
        gh[8..12].copy_from_slice(&label);
        out.extend_from_slice(&gh);
        for r in recs {
            out.extend_from_slice(&r);
        }
    }

    let patch_path = data_dir.join("Ostryx_Lodestone_Patch.esp");
    fs::write(&patch_path, &out)?;
    crate::doctor_scripts::enable_in_plugins_txt_for(
        plugins_txt,
        "Ostryx_Lodestone_Patch.esp",
        true,
    )?;

    Ok(RealPatchResult {
        patch_path: patch_path.to_string_lossy().to_string(),
        merged_records: merged.len(),
        masters_count: masters_sorted.len(),
        bytes_written: out.len(),
        message: format!(
            "Synthesized game-valid ESL patch Data/Ostryx_Lodestone_Patch.esp ({} bytes): merged {} leveled/form list(s) across {} master(s) and enabled it at the bottom of Plugins.txt.",
            out.len(),
            merged.len(),
            masters_sorted.len()
        ),
    })
}

/// Moves `winner_plugin` immediately after `current_winner` in `Plugins.txt` so it wins in-game,
/// refusing safely if `winner_plugin` is an `.esm` or if `current_winner` requires it as a master.
pub fn set_overlap_winner_in_plugins_txt(
    data_dir: &Path,
    plugins_txt: &Path,
    winner_plugin: &str,
    current_winner: &str,
) -> Result<String, String> {
    if winner_plugin.eq_ignore_ascii_case(current_winner) {
        return Ok(format!("`{}` is already the active winner.", winner_plugin));
    }
    if winner_plugin.to_lowercase().ends_with(".esm") {
        return Err(format!(
            "Cannot move master file `{}` after `{}` (ESM files must load before ESPs).",
            winner_plugin, current_winner
        ));
    }
    let raw = fs::read_to_string(plugins_txt)
        .map_err(|e| format!("Could not read Plugins.txt: {}", e))?;

    let mut header_lines: Vec<String> = Vec::new();
    let mut entries: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            header_lines.push(line.to_string());
        } else {
            entries.push(line.to_string());
        }
    }

    let name_of = |l: &str| l.trim().trim_start_matches('*').to_lowercase();
    let win_low = winner_plugin.to_lowercase();
    let cur_low = current_winner.to_lowercase();

    let Some(win_idx) = entries.iter().position(|l| name_of(l) == win_low) else {
        return Err(format!("`{}` was not found in Plugins.txt.", winner_plugin));
    };
    let Some(cur_idx) = entries.iter().position(|l| name_of(l) == cur_low) else {
        return Err(format!("`{}` was not found in Plugins.txt.", current_winner));
    };
    if win_idx > cur_idx {
        return Ok(format!("`{}` already loads after `{}`.", winner_plugin, current_winner));
    }

    // Check if any plugin between win_idx+1..=cur_idx requires winner_plugin as a MAST master.
    for entry in &entries[(win_idx + 1)..=cur_idx] {
        let pname = entry.trim().trim_start_matches('*');
        let ppath = data_dir.join(pname);
        if let Ok(parsed) = crate::esp_binary::parse_binary_plugin_with_limit(&ppath, pname, pname, 0) {
            if parsed.masters.iter().any(|m| m.eq_ignore_ascii_case(winner_plugin)) {
                return Err(format!(
                    "Cannot move `{}` after `{}` because `{}` requires `{}` as a master file.",
                    winner_plugin, pname, pname, winner_plugin
                ));
            }
        }
    }

    let moved_line = entries.remove(win_idx);
    // cur_idx shifted left by 1 after removing win_idx (< cur_idx)
    entries.insert(cur_idx, moved_line);

    // Keep Ostryx_Lodestone_Patch.esp at the very bottom if present
    if let Some(patch_pos) = entries
        .iter()
        .position(|l| name_of(l) == "ostryx_lodestone_patch.esp")
    {
        let patch_line = entries.remove(patch_pos);
        entries.push(patch_line);
    }

    let mut out = String::new();
    for h in &header_lines {
        out.push_str(h);
        out.push('\n');
    }
    for e in &entries {
        out.push_str(e);
        out.push('\n');
    }
    fs::write(plugins_txt, out).map_err(|e| format!("Failed to write Plugins.txt: {}", e))?;

    if data_dir.join("Ostryx_Lodestone_Patch.esp").exists() {
        let _ = synthesize_real_patch(data_dir, plugins_txt);
    }

    Ok(format!(
        "Moved `{}` after `{}` in Plugins.txt so its version wins in-game.",
        winner_plugin, current_winner
    ))
}

/// Moves a plugin up (`delta = -1`) or down (`delta = 1`) one slot in `Plugins.txt`,
/// enforcing `.esm` before `.esp` and `MAST` master dependency order.
pub fn move_real_plugin_in_plugins_txt(
    data_dir: &Path,
    plugins_txt: &Path,
    plugin_filename: &str,
    delta: i32,
) -> Result<String, String> {
    if delta != -1 && delta != 1 {
        return Err("Invalid move direction.".to_string());
    }
    if plugin_filename.eq_ignore_ascii_case("ostryx_lodestone_patch.esp") {
        return Err("`Ostryx_Lodestone_Patch.esp` must stay at the bottom of your load order.".to_string());
    }
    let raw = fs::read_to_string(plugins_txt)
        .map_err(|e| format!("Could not read Plugins.txt: {}", e))?;

    let mut header_lines: Vec<String> = Vec::new();
    let mut entries: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            header_lines.push(line.to_string());
        } else {
            entries.push(line.to_string());
        }
    }

    let name_of = |l: &str| l.trim().trim_start_matches('*').to_string();
    let target_low = plugin_filename.to_lowercase();
    let Some(idx) = entries.iter().position(|l| name_of(l).to_lowercase() == target_low) else {
        return Err(format!("`{}` was not found in Plugins.txt.", plugin_filename));
    };

    let neighbor_idx = if delta < 0 {
        if idx == 0 {
            return Err(format!("`{}` is already at the top of Plugins.txt.", plugin_filename));
        }
        idx - 1
    } else {
        if idx + 1 >= entries.len() {
            return Err(format!("`{}` is already at the bottom of Plugins.txt.", plugin_filename));
        }
        idx + 1
    };

    let neighbor_name = name_of(&entries[neighbor_idx]);
    if neighbor_name.eq_ignore_ascii_case("ostryx_lodestone_patch.esp") {
        return Err("`Ostryx_Lodestone_Patch.esp` must stay at the bottom of your load order.".to_string());
    }

    let cur_is_esm = plugin_filename.to_lowercase().ends_with(".esm");
    let nbr_is_esm = neighbor_name.to_lowercase().ends_with(".esm");
    if cur_is_esm && !nbr_is_esm && delta > 0 {
        return Err(format!("Cannot move master `{}` below `{}` (ESM files must load before ESPs).", plugin_filename, neighbor_name));
    }
    if !cur_is_esm && nbr_is_esm && delta < 0 {
        return Err(format!("Cannot move `{}` above master `{}` (ESM files must load before ESPs).", plugin_filename, neighbor_name));
    }

    // Enforce MAST dependency order between the two swapped plugins.
    let (upper_name, lower_name) = if delta < 0 {
        (neighbor_name.as_str(), plugin_filename)
    } else {
        (plugin_filename, neighbor_name.as_str())
    };
    let lower_path = data_dir.join(lower_name);
    if let Ok(parsed) = crate::esp_binary::parse_binary_plugin_with_limit(&lower_path, lower_name, lower_name, 0) {
        if parsed.masters.iter().any(|m| m.eq_ignore_ascii_case(upper_name)) {
            return Err(format!(
                "Cannot swap `{}` and `{}` because `{}` requires `{}` as a master file.",
                plugin_filename, neighbor_name, lower_name, upper_name
            ));
        }
    }

    entries.swap(idx, neighbor_idx);

    let mut out = String::new();
    for h in &header_lines {
        out.push_str(h);
        out.push('\n');
    }
    for e in &entries {
        out.push_str(e);
        out.push('\n');
    }
    fs::write(plugins_txt, out).map_err(|e| format!("Failed to write Plugins.txt: {}", e))?;

    Ok(format!(
        "Moved `{}` {} past `{}` in Plugins.txt.",
        plugin_filename,
        if delta < 0 { "up" } else { "down" },
        neighbor_name
    ))
}

/// Enables or disables a plugin in `Plugins.txt` without changing its load-order position.
pub fn toggle_real_plugin_in_plugins_txt(
    data_dir: &Path,
    plugins_txt: &Path,
    plugin_filename: &str,
    enable: bool,
) -> Result<String, String> {
    let uses_asterisks = detect_game_kind_from_data_dir(data_dir).uses_asterisks_in_plugins_txt();
    crate::doctor_scripts::enable_in_plugins_txt_for(plugins_txt, plugin_filename, enable && uses_asterisks)
        .map_err(|e| format!("Failed to update Plugins.txt: {}", e))?;
    Ok(format!(
        "{} `{}` in Plugins.txt.",
        if enable { "Enabled" } else { "Disabled" },
        plugin_filename
    ))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingMasterResolution {
    pub missing_master: String,
    pub required_by: Vec<String>,
    pub found_in_archive: Option<String>,
    pub archive_entry_path: Option<String>,
    pub nexus_search_url: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub recommended_mod_label: String,
}

/// Explains where a missing `.esp`/`.esm`/`.esl` master lives when searching by filename on Nexus fails
/// (especially for FOMOD-bundled patches like `DBM_*`), returning `(hint, button_label, url)`.
pub fn explain_missing_master_source(master: &str) -> (String, String, String) {
    let low = master.trim().to_lowercase();
    let stem = Path::new(master)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(master)
        .replace(' ', "+");
    if low.starts_with("dbm_cc_") {
        return (
            format!(
                "`{}` is not a standalone mod — it is an optional plugin inside the Legacy of the Dragonborn Creation Club Patches FOMOD.",
                master
            ),
            "Legacy of the Dragonborn CC Patches (#31563)".to_string(),
            "https://www.nexusmods.com/skyrimspecialedition/mods/31563".to_string(),
        );
    }
    if low.starts_with("dbm_") {
        return (
            format!(
                "`{}` is not a standalone mod on Nexus — it is bundled inside the official Legacy of the Dragonborn Patches FOMOD installer (select the matching patch during FOMOD install).",
                master
            ),
            "Legacy of the Dragonborn Patches (#30980)".to_string(),
            "https://www.nexusmods.com/skyrimspecialedition/mods/30980".to_string(),
        );
    }
    if low == "wraithguardvaultfixer.esp" {
        return (
            format!(
                "`{}` is bundled inside the Unofficial Skyrim Creation Club Content Patches FOMOD.",
                master
            ),
            "Unofficial CC Content Patches (#18975)".to_string(),
            "https://www.nexusmods.com/skyrimspecialedition/mods/18975".to_string(),
        );
    }
    if low == "unofficial skyrim special edition patch.esp" {
        return (
            "Requires USSEP (Unofficial Skyrim Special Edition Patch).".to_string(),
            "USSEP (#266)".to_string(),
            "https://www.nexusmods.com/skyrimspecialedition/mods/266".to_string(),
        );
    }
    if low == "lucien.esp" {
        return (
            "Requires Lucien — Fully Voiced Follower.".to_string(),
            "Lucien (#20035)".to_string(),
            "https://www.nexusmods.com/skyrimspecialedition/mods/20035".to_string(),
        );
    }
    if low == "moonandstar_mas.esp" {
        return (
            "Requires Moon and Star.".to_string(),
            "Moon and Star (#4301)".to_string(),
            "https://www.nexusmods.com/skyrimspecialedition/mods/4301".to_string(),
        );
    }
    (
        format!(
            "Not found locally. If searching `{}` on Nexus returns nothing, check the parent mod's Requirements tab on Nexus — many `.esp` masters live inside multi-mod FOMOD patch hubs.",
            master
        ),
        "Search on Nexus Mods".to_string(),
        format!(
            "https://www.nexusmods.com/skyrimspecialedition/search/?gsearch={}",
            stem
        ),
    )
}

fn candidate_download_dirs() -> Vec<PathBuf> {
    let home = user_home_dir();
    vec![
        home.join("Downloads/Skyrim-Mods"),
        home.join("Downloads/Skyrim_Mods"),
        home.join("Downloads/zip_files/Skyrim-Mods"),
        lodestone_app_data_dir().join("nexus_downloads"),
        lodestone_app_data_dir().join("archive_library"),
    ]
}

fn collect_missing_masters_map(data_dir: &Path, plugins_txt: &Path) -> BTreeMap<String, Vec<String>> {
    let mut present_lower: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(rd) = fs::read_dir(data_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let low = n.to_lowercase();
            if low.ends_with(".esp") || low.ends_with(".esm") || low.ends_with(".esl") {
                present_lower.insert(low, n);
            }
        }
    }

    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Ok(raw) = fs::read_to_string(plugins_txt) else {
        return missing;
    };
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || !t.starts_with('*') {
            continue;
        }
        let pname = t.trim_start_matches('*');
        let Some(actual) = present_lower.get(&pname.to_lowercase()) else {
            continue;
        };
        let ppath = data_dir.join(actual);
        if let Ok(parsed) = crate::esp_binary::parse_binary_plugin_with_limit(&ppath, actual, actual, 0) {
            for mast in parsed.masters {
                if !present_lower.contains_key(&mast.to_lowercase()) {
                    missing.entry(mast).or_default().push(actual.clone());
                }
            }
        }
    }
    missing
}

/// Searches `Downloads` and `archive_library/` for the given `.esp`/`.esm`/`.esl` master names,
/// returning `master_lowercase -> (archive_filename, archive_entry_path)`.
pub fn find_masters_in_download_archives(
    master_names: &[String],
) -> BTreeMap<String, (String, String)> {
    let mut found = BTreeMap::new();
    if master_names.is_empty() {
        return found;
    }
    let targets: BTreeSet<String> = master_names.iter().map(|m| m.to_lowercase()).collect();
    let mut seen_archives = BTreeSet::new();

    for dir in candidate_download_dirs() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let low = name.to_lowercase();
            if !(low.ends_with(".7z") || low.ends_with(".zip") || low.ends_with(".rar")) {
                continue;
            }
            if !seen_archives.insert(low) {
                continue;
            }
            if let Ok(out) = Command::new("7z").args(["l", "-ba"]).arg(&p).output() {
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    for l in stdout.lines() {
                        if let Some(entry_path) = l.get(53..).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                            if let Some(fname) = Path::new(entry_path).file_name().and_then(|f| f.to_str()) {
                                let flow = fname.to_lowercase();
                                if targets.contains(&flow) && !found.contains_key(&flow) {
                                    found.insert(flow, (name.clone(), entry_path.to_string()));
                                }
                            }
                        }
                    }
                }
            }
            if found.len() == targets.len() {
                return found;
            }
        }
    }
    found
}

/// Scans active plugins for missing `MAST` masters and checks `~/Downloads/Skyrim-Mods` / `Skyrim_Mods`
/// archives to see whether any downloaded `.7z`/`.zip`/`.rar` already contains them.
pub fn scan_missing_masters_and_archives(
    data_dir: &Path,
    plugins_txt: &Path,
) -> Vec<MissingMasterResolution> {
    let missing_map = collect_missing_masters_map(data_dir, plugins_txt);
    if missing_map.is_empty() {
        return Vec::new();
    }

    let wanted: Vec<String> = missing_map.keys().cloned().collect();
    let found_map = find_masters_in_download_archives(&wanted);

    let mut results = Vec::new();
    for (mast, req_by) in missing_map {
        let hit = found_map.get(&mast.to_lowercase());
        let (hint, rec_label, rec_url) = explain_missing_master_source(&mast);
        results.push(MissingMasterResolution {
            missing_master: mast.clone(),
            required_by: req_by,
            found_in_archive: hit.map(|(aname, _)| aname.clone()),
            archive_entry_path: hit.map(|(_, ep)| ep.clone()),
            nexus_search_url: rec_url,
            hint,
            recommended_mod_label: rec_label,
        });
    }
    results
}

/// Extracts a missing master plugin (and any matching `.bsa` in the same archive folder)
/// into `data_dir`, enables it in `Plugins.txt`, and rebuilds `Ostryx_Lodestone_Patch.esp`.
pub fn extract_missing_master_from_archive(
    data_dir: &Path,
    plugins_txt: &Path,
    archive_filename: &str,
    entry_path: &str,
    master_name: &str,
) -> Result<String, String> {
    if archive_filename.contains("..") || archive_filename.contains('/') || archive_filename.contains('\\') {
        return Err("Invalid archive filename.".to_string());
    }
    let archive_path = candidate_download_dirs()
        .into_iter()
        .map(|d| d.join(archive_filename))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("Archive `{}` was not found in Downloads.", archive_filename))?;

    let tmp_dir = std::env::temp_dir().join("lodestone_missing_master_extract");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("Failed to create temp dir: {}", e))?;

    let status = Command::new("7z")
        .args(["e", "-y", &format!("-o{}", tmp_dir.display())])
        .arg(&archive_path)
        .arg(entry_path)
        .output()
        .map_err(|e| format!("Failed to run 7z: {}", e))?;
    if !status.status.success() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(format!("7z failed to extract `{}` from `{}`.", entry_path, archive_filename));
    }

    let extracted_file = fs::read_dir(&tmp_dir)
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.is_file()
                        && p.file_name()
                            .map(|f| f.to_string_lossy().eq_ignore_ascii_case(master_name))
                            .unwrap_or(false)
                })
        })
        .ok_or_else(|| format!("Extracted file for `{}` not found.", master_name))?;

    let target_name = extracted_file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| master_name.to_string());
    fs::copy(&extracted_file, data_dir.join(&target_name))
        .map_err(|e| format!("Failed to copy `{}` to Data/: {}", target_name, e))?;

    // Also extract matching BSA if present in the archive (e.g. MasterName.bsa)
    let stem = Path::new(&target_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if !stem.is_empty() {
        let bsa_pattern = format!("{}.bsa", stem);
        let _ = Command::new("7z")
            .args(["e", "-y", "-r", &format!("-o{}", tmp_dir.display())])
            .arg(&archive_path)
            .arg(&bsa_pattern)
            .output();
        if let Ok(rd) = fs::read_dir(&tmp_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file()
                    && p.file_name()
                        .map(|f| f.to_string_lossy().eq_ignore_ascii_case(&bsa_pattern))
                        .unwrap_or(false)
                {
                    let bsa_name = p.file_name().unwrap().to_string_lossy().to_string();
                    let _ = fs::copy(&p, data_dir.join(bsa_name));
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp_dir);

    let uses_asterisks = detect_game_kind_from_data_dir(data_dir).uses_asterisks_in_plugins_txt();
    crate::doctor_scripts::enable_in_plugins_txt_for(plugins_txt, &target_name, uses_asterisks)
        .map_err(|e| format!("Failed to enable `{}` in Plugins.txt: {}", target_name, e))?;

    // Rebuild Ostryx_Lodestone_Patch.esp if it exists
    if data_dir.join("Ostryx_Lodestone_Patch.esp").exists() {
        let _ = synthesize_real_patch(data_dir, plugins_txt);
    }

    Ok(format!(
        "Extracted `{}` from `{}` into Data/, enabled it in Plugins.txt, and updated Ostryx_Lodestone_Patch.esp.",
        target_name, archive_filename
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn make_plugin(masters: &[&str], grups: &[([u8; 4], Vec<Vec<u8>>)]) -> Vec<u8> {
        let mut tes4_subs = Vec::new();
        let mut hedr = Vec::new();
        hedr.extend_from_slice(&1.70f32.to_le_bytes());
        hedr.extend_from_slice(&10u32.to_le_bytes());
        hedr.extend_from_slice(&0x800u32.to_le_bytes());
        tes4_subs.extend_from_slice(&subrec(b"HEDR", &hedr));
        for m in masters {
            let mut z = m.as_bytes().to_vec();
            z.push(0);
            tes4_subs.extend_from_slice(&subrec(b"MAST", &z));
            tes4_subs.extend_from_slice(&subrec(b"DATA", &0u64.to_le_bytes()));
        }
        let mut out = Vec::new();
        out.extend_from_slice(&rec_hdr_24(b"TES4", tes4_subs.len() as u32, 0, 0));
        out.extend_from_slice(&tes4_subs);
        for (label, recs) in grups {
            let plen: usize = recs.iter().map(|r| r.len()).sum();
            let mut gh = [0u8; 24];
            gh[0..4].copy_from_slice(b"GRUP");
            gh[4..8].copy_from_slice(&((24 + plen) as u32).to_le_bytes());
            gh[8..12].copy_from_slice(label);
            out.extend_from_slice(&gh);
            for r in recs {
                out.extend_from_slice(r);
            }
        }
        out
    }

    fn make_lvli(form_id: u32, edid: &str, items: &[(u16, u32, u16)], compress: bool) -> Vec<u8> {
        let mut subs = Vec::new();
        let mut ez = edid.as_bytes().to_vec();
        ez.push(0);
        subs.extend_from_slice(&subrec(b"EDID", &ez));
        subs.extend_from_slice(&subrec(b"LLCT", &[items.len() as u8]));
        for &(lvl, fid, cnt) in items {
            let mut b = [0u8; 12];
            b[0..2].copy_from_slice(&lvl.to_le_bytes());
            b[4..8].copy_from_slice(&fid.to_le_bytes());
            b[8..10].copy_from_slice(&cnt.to_le_bytes());
            subs.extend_from_slice(&subrec(b"LVLO", &b));
        }
        let (payload, flags) = if compress {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(&subs).unwrap();
            let comp = enc.finish().unwrap();
            let mut p = (subs.len() as u32).to_le_bytes().to_vec();
            p.extend_from_slice(&comp);
            (p, FLAG_COMPRESSED)
        } else {
            (subs, 0)
        };
        let mut rec = rec_hdr_24(b"LVLI", payload.len() as u32, flags, form_id).to_vec();
        rec.extend_from_slice(&payload);
        rec
    }

    #[test]
    fn merges_compressed_and_remapped_lvli_into_valid_esl_patch() {
        let base = std::env::temp_dir().join(format!("lodestone_real_patch_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let data = base.join("Data");
        fs::create_dir_all(&data).unwrap();
        fs::write(base.join("SkyrimSE.exe"), b"MZ").unwrap();

        fs::write(data.join("Skyrim.esm"), make_plugin(&[], &[])).unwrap();
        fs::write(
            data.join("ModA.esp"),
            make_plugin(
                &["Skyrim.esm"],
                &[(
                    *b"LVLI",
                    vec![make_lvli(0x0001_2345, "LootBandit", &[(1, 0x0100_0800, 1)], true)],
                )],
            ),
        )
        .unwrap();
        fs::write(
            data.join("ModB.esp"),
            make_plugin(
                &["Skyrim.esm"],
                &[(
                    *b"LVLI",
                    vec![make_lvli(0x0001_2345, "LootBandit", &[(1, 0x0100_0900, 2)], false)],
                )],
            ),
        )
        .unwrap();

        let ptxt = base.join("Plugins.txt");
        fs::write(&ptxt, "*ModA.esp\n*ModB.esp\n").unwrap();

        let res = synthesize_real_patch(&data, &ptxt).unwrap();
        assert_eq!(res.merged_records, 1);
        assert_eq!(res.masters_count, 3); // Skyrim.esm, ModA.esp, ModB.esp

        let patch_bytes = fs::read(data.join("Ostryx_Lodestone_Patch.esp")).unwrap();
        let (_, masters) = read_tes4_masters(&patch_bytes, 24).unwrap();
        assert_eq!(masters, vec!["skyrim.esm", "moda.esp", "modb.esp"]);

        let merged_recs = scan_plugin_lists(&data.join("Ostryx_Lodestone_Patch.esp"), "ostryx_lodestone_patch.esp", 24);
        assert_eq!(merged_recs.len(), 1);
        assert_eq!(merged_recs[0].lvlo.len(), 2);
        assert_eq!(merged_recs[0].lvlo[0].form.origin, "moda.esp");
        assert_eq!(merged_recs[0].lvlo[1].form.origin, "modb.esp");

        let ptxt_after = fs::read_to_string(&ptxt).unwrap();
        assert!(ptxt_after.contains("*Ostryx_Lodestone_Patch.esp"));
        let _ = fs::remove_dir_all(&base);
    }
}
