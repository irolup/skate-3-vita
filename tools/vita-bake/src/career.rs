//! `career.pak` (Phase 5 C3): the career and challenge data the Vita reads without parsing JSON
//! (`skate_data::career_pack`, `skate_data::career_rows`). A file pack with its index (`career.pak.idx`), read on
//! access like `living.pak`:
//!
//! - `private/career/progression.bin`, `index.bin`, `tables.bin`: resident once the career loads;
//! - `private/career/ch/<id>.bin`: one challenge's row, read at sign-up;
//! - `private/career/paths/<set>.bin`: a challenge's AI line set, as setup wrote it.
//!
//! Every part is decoded again here and compared with what the JSON loaders give, so the pack is proven equal to
//! setup's data. With DLC, `tools/career_dlc_names.py` must have written `private/progression-dlc-names.json` first:
//! setup leaves the DLC graphs' state names as record keys, and a graph without an `initial` state stops the bake.
use skate_data::career_pack::{self, CareerIndex, CareerTables};
use skate_data::career_rows::{self, ChallengeFile};
use std::path::Path;
use vita_pack::files::File;

pub fn bake(install: &Path, out: &Path) -> Result<(), String> {
    let assets = install.join("assets");
    let private = assets.join("private");
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut files = Vec::new();

    // Progression, with the DLC graphs' names repaired.
    let mut loaded = skate_data::progression::parse(&String::from_utf8(read(&private.join("progression.json"))?).map_err(|e| e.to_string())?)?;
    let names_path = assets.join(career_pack::DLC_NAMES);
    if names_path.is_file() {
        let names = career_pack::parse_dlc_names(&read(&names_path)?)?;
        let renamed = career_pack::apply_dlc_names(&mut loaded, &names);
        println!("  DLC graph names: {renamed} renamed ({} in the map)", names.len());
    }
    let unnamed: Vec<&String> = loaded.graphs.iter().filter(|(_, g)| !g.states.contains_key(skate_core::career::graph::INITIAL)).map(|(k, _)| k).collect();
    if !unnamed.is_empty() {
        return Err(format!(
            "{} progression graphs have no `initial` state ({:?}...): with DLC, run tools/career_dlc_names.py on this install first",
            unnamed.len(),
            &unnamed[..unnamed.len().min(3)]
        ));
    }
    let bytes = career_pack::encode_progression(&loaded);
    if career_pack::decode_progression(&bytes)? != loaded {
        return Err("progression.bin does not decode to the loaded progression".into());
    }
    println!("  progression.bin: {} KiB ({} actions, {} graphs, {} rewarded challenges)", bytes.len() / 1024, loaded.progression.actions.len(), loaded.graphs.len(), loaded.progression.challenge_rewards.len());
    files.push(File { path: career_pack::PROGRESSION.into(), bytes });

    // The index and every row.
    let mut doc: serde_json::Value = serde_json::from_slice(&read(&private.join("challenges.json"))?).map_err(|e| e.to_string())?;
    // Phase 5 CL1: the own the lot activities (tools/otl_activities.py), a family of their own.
    match std::fs::read(private.join("otl-activities.json")) {
        Ok(bytes) => {
            let otl: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("otl-activities.json: {e}"))?;
            doc["otl_activities"] = otl["otl_activities"].clone();
            println!("  otl-activities.json: {} activities", otl["otl_activities"].as_array().map_or(0, Vec::len));
        }
        Err(_) => println!("  no otl-activities.json (run tools/otl_activities.py): the lots' activities cannot run"),
    }
    // Phase 5 CS: the career start chain's films (tools/career_start_rows.py). Its park lessons (`tutorials`) wait for
    // their Object Dropper and terrain calls: a row whose objectives call an unported function would complete at once.
    let mut inherited_rules = serde_json::Value::Null;
    let mut spots = skate_data::career_rows::Spots::new();
    match std::fs::read(private.join("career-start.json")) {
        Ok(bytes) => {
            let mut start: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("career-start.json: {e}"))?;
            inherited_rules = start["conditions"].take();
            // The places the career's graphs send the player to between its scenes.
            match serde_json::from_value(start["teleports"].take()) {
                Ok(list) => spots = list,
                Err(_) => println!("  career-start.json has no teleports (rerun tools/career_start_rows.py): after a scene the player lands at the district's entrance"),
            }
            let films = start["films"].as_array().cloned().unwrap_or_default();
            println!("  career-start.json: {} films ({})", films.len(),
                films.iter().filter_map(|f| f["id"].as_str()).collect::<Vec<_>>().join(", "));
            // (A row of these replaces upstream's of the same id, which has no map.)
            if let Some(list) = doc["films"].as_array_mut() {
                list.retain(|row| !films.iter().any(|f| f["id"] == row["id"]));
                list.extend(films);
            }
            let lessons = start["tutorials"].as_array().cloned().unwrap_or_default();
            println!("  career-start.json: {} park lessons ({})", lessons.len(), lessons.iter().filter_map(|f| f["id"].as_str()).collect::<Vec<_>>().join(", "));
            if let Some(list) = doc["tutorials"].as_array_mut() {
                list.retain(|row| !lessons.iter().any(|f| f["id"] == row["id"]));
                list.extend(lessons);
            }
        }
        Err(_) => println!("  no career-start.json (run tools/career_start_rows.py): the career start chain's films cannot run"),
    }
    crate::scene_ground::drop_scenes(install, &mut doc)?;
    let index = CareerIndex::build(&doc, &loaded.progression.killable)?;
    let bytes = index.encode();
    if CareerIndex::decode(&bytes)? != index {
        return Err("index.bin does not decode to the index".into());
    }
    println!("  index.bin: {} KiB ({} challenges)", bytes.len() / 1024, index.entries.len());
    files.push(File { path: career_pack::INDEX.into(), bytes });
    println!("  spots.bin: {} places", spots.len());
    files.push(File { path: career_pack::SPOTS.into(), bytes: skate_data::career_rows::encode_spots(&spots)? });
    // The sign-up cards' cameras (tools/signup_cameras.py).
    // CP2: the districts' career photo billboards (vita-bake billboards).
    match std::fs::read(private.join("billboards.json")) {
        Ok(bytes) => {
            println!("  billboards.json: {} KiB", bytes.len() / 1024);
            files.push(File { path: career_pack::BILLBOARDS.into(), bytes });
        }
        Err(_) => println!("  no billboards.json (run vita-bake billboards): the billboards keep their ads"),
    }
    match std::fs::read(private.join("signup-cameras.json")) {
        Ok(bytes) => {
            let doc: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("signup-cameras.json: {e}"))?;
            let cameras: std::collections::BTreeMap<String, [f32; 7]> =
                serde_json::from_value(doc["cameras"].clone()).map_err(|e| format!("signup-cameras.json: {e}"))?;
            let bytes = skate_data::career_rows::encode_cameras(&cameras)?;
            println!("  cameras.bin: {} sign-up cameras", cameras.len());
            files.push(File { path: career_pack::CAMERAS.into(), bytes });
        }
        Err(_) => println!("  no signup-cameras.json (run tools/signup_cameras.py): the sign-up cards keep the game's camera"),
    }
    let mut tutorial_extras: serde_json::Value = std::fs::read(private.join("tutorial-volumes.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let tutorial_volumes = tutorial_extras["tutorials"].take();
    let tutorial_targets = tutorial_extras["targets"].take();
    let tutorial_finishers: Vec<String> = serde_json::from_value(tutorial_extras["finishers"].take()).unwrap_or_default();
    if tutorial_finishers.is_empty() {
        println!("  no finishing objectives (rerun tools/tutorial_volumes.py): a tutorial with hidden objectives cannot end");
    }
    let mut tutorial_markers = tutorial_extras["markers"].take();
    if !tutorial_markers.is_object() {
        println!("  no objective markers (rerun tools/tutorial_volumes.py): the tutorials show no arrows or gates");
    }
    let mission_objects: serde_json::Value = match std::fs::read(private.join("mission-objects.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("mission-objects.json: {e}"))?,
        Err(_) => {
            println!("  no mission-objects.json (run tools/mission_objects.py): the challenges' own ramps and obstacles are missing");
            serde_json::Value::Null
        }
    };
    let mut with_objects = 0;
    let (mut row_bytes, mut largest, mut refused) = (0, (0, String::new()), Vec::new());
    for family in career_pack::FAMILIES {
        for v in doc[family].as_array().into_iter().flatten() {
            let mut v = v.clone();
            if family == "tutorials" {
                let id = v["id"].clone();
                for o in v["objectives"].as_array_mut().into_iter().flatten() {
                    if let Some(n) = o["key"].as_str().and_then(|k| tutorial_targets.get(k)).cloned() {
                        o["target"] = n;
                    }
                    if o["key"].as_str().is_some_and(|k| tutorial_finishers.iter().any(|f| f == k)) {
                        o["completes_all"] = true.into();
                    }
                    // the rules upstream's export left empty (career_start_rows.py)
                    if let Some(rule) = o["key"].as_str().and_then(|k| inherited_rules.get(k)).cloned() {
                        o["condition"] = rule;
                    }
                    if let Some(mut markers) = o["key"].as_str().and_then(|k| tutorial_markers.get_mut(k)).map(serde_json::Value::take) {
                        for m in markers.as_array_mut().into_iter().flatten() {
                            m["tutorial"] = id.clone();
                        }
                        o["markers"] = markers;
                    }
                }
                // Setup's export has no volumes for the tutorials: tools/tutorial_volumes.py reads them from their hulls.
                match tutorial_volumes.get(v["id"].as_str().unwrap_or_default()) {
                    Some(volumes) => v["objective_volumes"] = volumes.clone(),
                    // the park lessons carry their own (career_start_rows.py)
                    None if v["objective_volumes"].as_array().is_some_and(|a| !a.is_empty()) => {}
                    None => println!("  {}: no hull volumes (tools/tutorial_volumes.py): its gates cannot be passed", v["id"]),
                }
            }
            // the mission hulls' objects and scenery, for the whole run and per contest round: tools/mission_objects.py (the
            // start chain's films and lessons carry their own)
            if let Some(row) = v["id"].as_str().and_then(|k| mission_objects["challenges"].get(k)).filter(|_| v["dmos"].is_null()) {
                let set = |hulls: &serde_json::Value| {
                    let hulls: Vec<&serde_json::Value> = hulls.as_array().into_iter().flatten().filter_map(|h| mission_objects["hulls"].get(h.as_str()?)).collect();
                    serde_json::json!({
                        "dmos": hulls.iter().flat_map(|h| h["dmos"].as_array().into_iter().flatten()).collect::<Vec<_>>(),
                        "scenery": hulls.iter().map(|h| &h["scenery"]).filter(|s| s.is_string()).collect::<Vec<_>>(),
                    })
                };
                let sets: Vec<serde_json::Value> = std::iter::once(set(&row["hulls"])).chain(row["rounds"].as_array().into_iter().flatten().map(set)).collect();
                with_objects += 1;
                v["objects"] = sets.into();
            }
            // Phase 5 CM1: the other families' objectives carry their markers too (the hull's locators and shapes).
            if family != "tutorials" {
                let id = v["id"].clone();
                // the challenge's own markers (CM2): shown for the whole run
                if let Some(mut markers) = id.as_str().and_then(|k| tutorial_markers.get(k)).cloned() {
                    for m in markers.as_array_mut().into_iter().flatten() {
                        m["tutorial"] = id.clone();
                    }
                    v["markers"] = markers;
                }
                for list in ["owned", "killed"] {
                    for o in v["objectives"][list].as_array_mut().into_iter().flatten() {
                        // the counters ("3/8") and the finishing objectives, as the tutorials'
                        if let Some(n) = o["key"].as_str().and_then(|k| tutorial_targets.get(k)).cloned() {
                            o["target"] = n;
                        }
                        if o["key"].as_str().is_some_and(|k| tutorial_finishers.iter().any(|f| f == k)) {
                            o["completes_all"] = true.into();
                        }
                        if let Some(mut markers) = o["key"].as_str().and_then(|k| tutorial_markers.get(k)).cloned() {
                            for m in markers.as_array_mut().into_iter().flatten() {
                                m["tutorial"] = id.clone();
                            }
                            o["markers"] = markers;
                        }
                    }
                }
            }
            let file = career_rows::build(family, &v).map_err(|e| format!("{family} {}: {e}", v["id"]))?;
            let bytes = file.encode()?;
            if ChallengeFile::decode(&bytes)? != file {
                return Err(format!("{}: the row does not decode to itself", file.id));
            }
            for set in file.objective_sets().into_iter().filter(|s| !s.unported.is_empty()) {
                refused.push(format!("{} ({})", file.id, set.unported.join(", ")));
            }
            row_bytes += bytes.len();
            if bytes.len() > largest.0 {
                largest = (bytes.len(), file.id.clone());
            }
            files.push(File { path: career_pack::row_path(&file.id), bytes });
        }
    }
    for (id, list) in tutorial_extras["run_markers"].as_object().into_iter().flatten() {
        let mut list = list.clone();
        // a contest round's list is `<id>/<round>`: its hull shapes are the contest's
        let owner = id.split('/').next().unwrap_or(id);
        for m in list.as_array_mut().into_iter().flatten() {
            m["tutorial"] = owner.into();
        }
        files.push(File { path: career_pack::markers_path(id), bytes: career_rows::encode_markers(owner, &list)? });
    }
    let icons: std::collections::BTreeMap<String, String> = serde_json::from_value(tutorial_extras["world_icons"].take()).unwrap_or_default();
    files.push(File { path: career_pack::ICONS.into(), bytes: career_rows::encode_icons(&icons)? });
    println!("  icons.bin: {} challenges", icons.len());
    println!("  mission objects: {with_objects} challenges");
    println!("  ch/: {} rows, {} KiB (largest {} {} KiB)", index.entries.len(), row_bytes / 1024, largest.1, largest.0 / 1024);
    if !refused.is_empty() {
        println!("  objective sets calling unported API functions (the game refuses them): {}", refused.join("; "));
    }

    // The tables the career reads from the skater collections.
    let collections = skate_data::collections::Collections::load(&assets)?;
    let tables = CareerTables::build(&collections, &loaded.graphs);
    let groups = skate_data::objective_program::trick_groups(&collections);
    drop(collections);
    let group_bytes = career_pack::encode_trick_groups(&groups);
    if career_pack::decode_trick_groups(&group_bytes)? != groups {
        return Err("trick_groups.bin does not decode to the groups".into());
    }
    println!("  trick_groups.bin: {} groups, {} KiB", groups.len(), group_bytes.len() / 1024);
    files.push(File { path: career_pack::TRICK_GROUPS.into(), bytes: group_bytes });
    let bytes = tables.encode();
    if CareerTables::decode(&bytes)? != tables {
        return Err("tables.bin does not decode to the tables".into());
    }
    println!("  tables.bin: {} KiB", bytes.len() / 1024);
    files.push(File { path: career_pack::TABLES.into(), bytes });

    // The challenge AI line sets, as setup wrote them.
    let dir = private.join("living_world/challenge_paths");
    let mut sets: Vec<_> = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bin")).collect();
    sets.sort();
    let mut path_bytes = 0;
    for p in &sets {
        let bytes = read(p)?;
        skate_data::aipath::parse_pack(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
        path_bytes += bytes.len();
        files.push(File { path: career_pack::paths_path(&p.file_stem().unwrap().to_string_lossy()), bytes });
    }
    println!("  paths/: {} sets, {} KiB", sets.len(), path_bytes / 1024);

    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let pack = vita_pack::files::to_pack(&files);
    std::fs::write(out.join("career.pak"), &pack).map_err(|e| e.to_string())?;
    let entries = vita_pack::files::index_of(&pack)?;
    std::fs::write(out.join("career.pak.idx"), vita_pack::files::encode_index(&pack[24..56], &entries)).map_err(|e| e.to_string())?;
    println!("{}: {} files, {} KiB", out.join("career.pak").display(), files.len(), pack.len() / 1024);
    Ok(())
}
