//! `vita-bake billboards INSTALL TEAMBRAND_DIR`: the districts' career photo billboards (Phase 5 CP2 step 5; upstream
//! `team_brand.rs`, research b1068 / b1072). Upstream setup's `tools/asset_pipeline/team_brand.py` writes
//! `<Map>.teambrand` (the presentation streams' 0x00EB0028 bindings: texture, brand tier); this keeps the bindings of
//! the photo tiers (kind 2, a challenge photo) with the district pack's texture id of the bound texture ([`tiles::texture_ids`],
//! the same numbering the district bake uses) and the challenge's career photo slot, into
//! `INSTALL/assets/private/billboards.json`, which `vita-bake career` puts in career.pak.
use std::collections::BTreeMap;
use std::path::Path;

use crate::tiles;

pub const OUT: &str = "assets/private/billboards.json";

pub fn bake(install: &Path, teambrand: &Path) -> Result<(), String> {
    let assets = install.join("assets");
    let collections = skate_data::collections::Collections::load(&assets)?;
    let tiers = skate_data::career_summary::tier_rows(&collections, &[]);
    let by_hash: BTreeMap<u64, (&String, &skate_core::career::team::TierRow)> =
        tiers.iter().map(|(k, r)| (skate_data::challenge_map::key_hash_pub(k), (k, r))).collect();
    let challenges: serde_json::Value = serde_json::from_slice(&std::fs::read(assets.join("private/challenges.json")).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let slots: BTreeMap<u64, (String, u64)> = challenges["photos"].as_array().into_iter().flatten()
        .filter_map(|p| Some((skate_data::attrib_hash::hash(p["id"].as_str()?), (p["id"].as_str()?.to_owned(), p["photo_slot"].as_u64()?))))
        .collect();
    let mut out = serde_json::Map::new();
    for entry in std::fs::read_dir(teambrand).map_err(|e| format!("{}: {e}", teambrand.display()))?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("teambrand") {
            continue;
        }
        let map_name = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_owned();
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let mut photos: Vec<(String, u64, u64, String, u64)> = Vec::new();
        for b in json["bindings"].as_array().into_iter().flatten() {
            let Some(tier) = b["tier"].as_str().and_then(|t| u64::from_str_radix(t, 16).ok()) else { continue };
            let Some((_, row)) = by_hash.get(&tier).filter(|(_, r)| r.kind == 2) else { continue };
            let Some((challenge, slot)) = row.challenge.and_then(|c| slots.get(&c)) else { continue };
            photos.push((b["texture"].as_str().unwrap_or_default().to_ascii_lowercase(), tier, row.bit as u64, challenge.clone(), *slot));
        }
        photos.sort();
        photos.dedup();
        if photos.is_empty() {
            continue;
        }
        let map = skate_data::skate_map::SkateMap::load(&install.join("maps").join(format!("{map_name}.skate")))?;
        let props_path = assets.join("private/native-props").join(format!("{map_name}.skate"));
        let props = if props_path.is_file() {
            Some(skate_data::skate_map::SkateMap::parse_render_only(&std::fs::read(&props_path).map_err(|e| e.to_string())?)?)
        } else {
            None
        };
        let ids = tiles::texture_ids(&map, props.as_ref());
        let mut rows = Vec::new();
        for (texture, tier, _, challenge, slot) in &photos {
            let found: Vec<_> = ids.iter().filter(|(n, ..)| n.eq_ignore_ascii_case(texture)).collect();
            if found.len() > 1 {
                println!("  {map_name} {texture}: {} copies (alpha-tested and opaque): their order on a pack baked before 21 Dec may differ", found.len());
            }
            if found.is_empty() {
                println!("  {map_name} {texture}: not in the baked textures (not drawn)");
            }
            for (_, id, w, h) in found {
                rows.push(serde_json::json!({"texture": id, "width": w, "height": h, "tier": format!("{tier:016X}"), "challenge": challenge, "slot": slot, "name": texture}));
            }
        }
        println!("  {map_name}: {} photo billboard textures of {} bindings", rows.len(), json["bindings"].as_array().map_or(0, Vec::len));
        out.insert(map_name, rows.into());
    }
    let path = install.join(OUT);
    std::fs::write(&path, serde_json::to_vec_pretty(&serde_json::json!({"format": "skate-vita.billboards", "version": 1, "districts": out})).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(())
}
