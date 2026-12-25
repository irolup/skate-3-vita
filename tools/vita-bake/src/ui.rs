//! ui.pak: the original HUD movie and everything it draws, as the
//! prepared data has them: `private/hud/runtime/trickdisplay.json` and the RGBA textures
//! it names (the shape atlases and the Futura font atlases), unchanged. The Vita mounts
//! the pack under the same virtual root as `sim.pak` and the HUD code reads the same
//! relative paths.
use std::path::Path;

use vita_pack::files::{self, File};

const HUD: &str = "private/hud";
const MARKER: &str = "private/session-marker";
const UI: &str = "private/ui";
/// R2: the retail menu movie set the setup exports (`menu-movies/`: manifest, shared language and fonts,
/// the movies and their textures).
const MENU_MOVIES: &str = "private/menu-movies";
/// R2: the menu tables `tools/menu-tables` writes from the user's executable.
const MENU_TABLES: &str = "private/menu-tables.json";
/// R2: the fe sound names the menus register (skate-ui `menu_stage::FE_SOUNDS`), from the audio manifest.
const MENU_SOUNDS: &str = "private/menu-sounds.json";
/// R2: the Trick Guide's data (skate-ui `menu_stage::TRICK_GUIDE_DATA`), built from the skater collections and the
/// menu tables (the Vita does not load the collections a second time for it).
const TRICK_GUIDE: &str = "private/trick-guide.json";
const AUDIO_MANIFEST: &str = "private/audio/audio_manifest.json";
/// R2: the Challenge Map's data (skate-ui `menu_stage::CHALLENGE_MAP_DATA`): its tree, pictures, markers and
/// teleports, from the skater collections, the set's world maps and `teleports.json`.
const CHALLENGE_MAP: &str = "private/challenge-map.json";
/// The retail teleporters (setup `teleporters.py`, research b420 / b421), every volume inline.
const TELEPORTERS: &str = "private/teleporters.json";

fn collect(dir: &Path, rel: &str, out: &mut Vec<File>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let rel = format!("{rel}/{name}");
        if path.is_dir() {
            collect(&path, &rel, out)?;
        } else {
            out.push(File { path: rel, bytes: std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))? });
        }
    }
    Ok(())
}

/// Phase 5 C11f: the export's own Create-a-Skater pictures (`fe/cas/male`, `female`, `skateboard`, `skatewheel`,
/// `skatetruck`, `tattoo`, `general`, and the brand `logo_object_logo_*` / tattoo / user logo textures: 150 MB, 2,300
/// images) belong to upstream's customiser screens; the Vita customises through Slappy's (`cas.pak`), so only the team
/// logos' textures (`logo_object_team_logo_*`, 128 x 128, the logo picker; `logo_object_team_brand_logo_*`, the team events'
/// other teams) stay. The files and the manifest's `images`
/// and `files` entries go together.
fn prune_menu_set(list: &mut Vec<File>) -> Result<(), String> {
    const CAS: &str = "assets/data/fe/cas/";
    let keep = |rel: &str| !rel.starts_with(CAS) || ["team_logo_", "team_brand_logo_"].iter().any(|k| rel.starts_with(&format!("{CAS}logos/logo_object_{k}")));
    let prefix = format!("{MENU_MOVIES}/");
    let before = (list.len(), list.iter().map(|f| f.bytes.len()).sum::<usize>());
    list.retain(|f| f.path.strip_prefix(&prefix).is_none_or(&keep));
    let manifest = list.iter().find(|f| f.path == format!("{MENU_MOVIES}/manifest.json")).ok_or("no menu-movies manifest.json")?;
    let mut json: serde_json::Value = serde_json::from_slice(&manifest.bytes).map_err(|e| format!("menu manifest: {e}"))?;
    if let Some(images) = json["images"].as_object_mut() {
        images.retain(|_, v| v["rgba"].as_str().is_none_or(&keep));
    }
    if let Some(files) = json["files"].as_object_mut() {
        files.retain(|k, _| keep(k));
    }
    // The magazine pages' pictures (CP2): halved to at most 512 a side (97 MB of 1024 x 1024 RGBA otherwise).
    let mut shrunk = 0;
    if let Some(images) = json["images"].as_object_mut() {
        for (key, image) in images.iter_mut().filter(|(k, _)| k.starts_with(skate_data::menu_images::MAGAZINE_DIR)) {
            let (Some(rgba), Some(w), Some(h)) = (image["rgba"].as_str().map(str::to_owned), image["width"].as_u64(), image["height"].as_u64()) else { continue };
            let max = skate_data::menu_images::MAGAZINE_MAX;
            if w as u32 <= max && h as u32 <= max {
                continue;
            }
            let Some(file) = list.iter_mut().find(|f| f.path == format!("{prefix}{rgba}")) else { continue };
            if file.bytes.len() != (w * h * 4) as usize {
                println!("  magazine picture {key}: {} bytes for {w} x {h}, left as it is", file.bytes.len());
                continue;
            }
            let (bytes, nw, nh) = skate_data::menu_images::shrink_rgba(&file.bytes, w as u32, h as u32, max);
            file.bytes = bytes;
            image["width"] = nw.into();
            image["height"] = nh.into();
            shrunk += 1;
        }
    }
    if shrunk > 0 {
        println!("  magazine pictures: {shrunk} halved to at most {} a side", skate_data::menu_images::MAGAZINE_MAX);
    }
    let manifest = list.iter_mut().find(|f| f.path == format!("{MENU_MOVIES}/manifest.json")).ok_or("no menu-movies manifest.json")?;
    manifest.bytes = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
    let after = (list.len(), list.iter().map(|f| f.bytes.len()).sum::<usize>());
    println!("  menu movies pruned: {} files, {} MiB left out (the customiser's pictures; the team logos stay)", before.0 - after.0, (before.1 - after.1) >> 20);
    Ok(())
}

/// Phase 5 C6: the challenge HUD components (skate-ui `hud_challenge::Component::file`) and the central message HUD.
/// The Vita builds them with the front end's language table (the same 13,607 strings, resident anyway), so their copies
/// are left out of the pack: 1 MB of JSON each, and the parse peak with it.
const COMPONENT_MOVIES: [&str; 11] = [
    "hudtimer", "hudobjective2", "dpo", "ownthespot", "killedit", "hudcountdown", "leaderboardhud", "hudtutorial", "huddistance",
    "hudcentral", "homscoring",
];

/// Takes `language` out of the component movies in `list` (compact JSON again). Returns how many it changed.
fn strip_component_language(list: &mut [File]) -> Result<usize, String> {
    let mut changed = 0;
    for file in list.iter_mut() {
        let Some(name) = file.path.strip_prefix("private/hud/runtime/").and_then(|n| n.strip_suffix(".json")) else { continue };
        if !COMPONENT_MOVIES.contains(&name) {
            continue;
        }
        let mut json: serde_json::Value = serde_json::from_slice(&file.bytes).map_err(|e| format!("{}: {e}", file.path))?;
        if json.as_object_mut().and_then(|o| o.remove("language")).is_some() {
            file.bytes = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// The session marker panel's second face of its B row (Place Photographer, exported since pin 3a099ce9): the Vita lays that
/// row itself (skate-vita `retail_hud.rs` `lay_rows`) over the panel's fifteen meshes, which it knows by their place.
fn drop_photographer_row(list: &mut [File]) -> Result<(), String> {
    let Some(file) = list.iter_mut().find(|f| f.path == format!("{MARKER}/hud.json")) else { return Ok(()) };
    let mut json: serde_json::Value = serde_json::from_slice(&file.bytes).map_err(|e| format!("{}: {e}", file.path))?;
    if let Some(meshes) = json["meshes"].as_array_mut() {
        meshes.retain(|m| m["role"] != "photographer");
        if meshes.len() != 15 {
            return Err(format!("{}: {} meshes in the panel, the game expects 15", file.path, meshes.len()));
        }
    }
    file.bytes = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
    Ok(())
}

/// String ids the game passes to the screens itself (not named in the movies).
const PASSED_IN: [&str; 3] = ["ID_REPLAYEDITOR_", "ID_REPLAY_EDITOR_", "ID_COMMON_"];

/// Keeps the strings of a linked screen's `language` table that its movie names (`ID_...` in
/// its actions and characters) or that the game passes in (`PASSED_IN`).
fn trim_language(json: &mut serde_json::Value) {
    let Some(language) = json.get_mut("language").map(std::mem::take) else { return };
    let rest = json.to_string();
    let mut named = std::collections::BTreeSet::new();
    let bytes = rest.as_bytes();
    let mut i = 0;
    while let Some(at) = rest[i..].find("ID_") {
        let start = i + at;
        let end = start + bytes[start..].iter().take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || **b == b'_').count();
        named.insert(&rest[start..end]);
        i = end.max(start + 3);
    }
    let kept: serde_json::Map<String, serde_json::Value> = language
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| named.contains(k.as_str()) || PASSED_IN.iter().any(|p| k.starts_with(p)))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    json["language"] = serde_json::Value::Object(kept);
}

/// The linked screens the game still loads (`skate_ui::menu_runtime`: the manual meter, the trick analyzer and the HUD
/// minimap's frame).
const LINKED_SCREENS: [&str; 3] = ["manualmeter.linked.json", "trickanalyser.linked.json", "hudminimap.linked.json"];

/// The linked front-end screens (`tools/link_ui_screen.py`, in `SCREENS/runtime/`) and
/// the textures they name, under `private/ui/` in the pack (the movie JSON keeps its
/// texture paths, relative to the prepare folder).
fn screens(dir: &Path, list: &mut Vec<File>) -> Result<(), String> {
    let runtime = dir.join("runtime");
    let mut linked: Vec<_> = std::fs::read_dir(&runtime)
        .map_err(|e| format!("{}: {e}", runtime.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".linked.json")))
        .collect();
    linked.sort();
    for path in linked {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        // Only the HUD meters and the minimap still run as linked screens; the crossbar (R2), the replay editor, its help and the popup
        // (resync b110bab) run on the menu stage from the menu movie set.
        if !LINKED_SCREENS.contains(&name.as_str()) {
            println!("  screen {name}: skipped (the menu stage runs it from the menu movie set)");
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("{name}: {e}"))?;
        // Every linked screen carries the game's whole string table (13,607 strings, 1 MB);
        // each keeps only the ids its movie names and the families the game passes in (the
        // replay editor's items and the common buttons). Six resident copies of the
        // whole table fragmented the heap (a park's 17 MB pack could no longer be read).
        let strings_before = json["language"].as_object().map_or(0, |l| l.len());
        trim_language(&mut json);
        let bytes = serde_json::to_vec(&json).map_err(|e| format!("{name}: {e}"))?;
        println!("  screen {name}: {} of {strings_before} strings kept", json["language"].as_object().map_or(0, |l| l.len()));
        let mut wanted: std::collections::BTreeMap<String, u64> = Default::default();
        for shape in json["shapes"].as_object().ok_or("no shapes")?.values().filter_map(|v| v.as_array()).flatten() {
            if let Some(t) = shape["texture"].as_object() {
                let file = t["rgba"].as_str().ok_or("shape texture without a file")?;
                wanted.insert(file.to_owned(), t["width"].as_u64().unwrap_or(0) * t["height"].as_u64().unwrap_or(0) * 4);
            }
        }
        // Font atlases: the size is inside the font definition, so only check that the file
        // is a square RGBA texture (the runtime checks it against the font when loading).
        let mut atlases: Vec<String> = Vec::new();
        for font in json["fonts"].as_object().into_iter().flat_map(|o| o.values()) {
            if let Some(file) = font["texture"].as_str() {
                atlases.push(file.to_owned());
            }
        }
        for (file, size) in &wanted {
            let data = std::fs::read(dir.join(file)).map_err(|e| format!("{name}: {file}: {e}"))?;
            if data.len() as u64 != *size {
                return Err(format!("{name}: {file} is {} bytes, the movie says {size}", data.len()));
            }
            list.push(File { path: format!("{UI}/{file}"), bytes: data });
        }
        for file in &atlases {
            let data = std::fs::read(dir.join(file)).map_err(|e| format!("{name}: font atlas {file}: {e}"))?;
            let side = ((data.len() / 4) as f64).sqrt() as usize;
            if data.is_empty() || side * side * 4 != data.len() {
                return Err(format!("{name}: font atlas {file} is {} bytes, not a square RGBA texture", data.len()));
            }
            list.push(File { path: format!("{UI}/{file}"), bytes: data });
        }
        println!("  screen {name}: {} KiB of movie, {} textures, {} font atlases", bytes.len() / 1024, wanted.len(), atlases.len());
        list.push(File { path: format!("{UI}/{name}"), bytes });
    }
    Ok(())
}

/// The install's teleporters with every volume inline: setup leaves a volume out when it is in the district's own
/// world stream, where the map's `.triggers` sidecar has it (the Vita reads no sidecars). A teleporter whose volume
/// does not resolve is left out.
fn teleporters(assets: &Path) -> Result<Option<Vec<u8>>, String> {
    let Ok(bytes) = std::fs::read(assets.join(TELEPORTERS)) else { return Ok(None) };
    let mut json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("{TELEPORTERS}: {e}"))?;
    let maps = assets.parent().ok_or("assets has no parent")?.join("maps");
    let mut sidecars: std::collections::BTreeMap<String, Vec<skate_data::trigger_volumes::TriggerVolumeRecord>> = Default::default();
    let list = json["teleporters"].as_array_mut().ok_or("teleporters.json: no teleporters")?;
    // Phase 5 C11: each exit at its locator's slot (tools/teleporter_slots.py); without the file Skate School's "Back to
    // the top" lands under the course.
    match std::fs::read(assets.join("private/teleporter-slots.json")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
        Some(slots) => {
            let mut moved = 0;
            for t in list.iter_mut() {
                let Some(of) = t["id"].as_str().and_then(|id| slots["exits"].get(id)).cloned() else { continue };
                for (i, exit) in t["exits"].as_array_mut().into_iter().flatten().enumerate() {
                    if let Some(matrix) = of.get(i.to_string()) {
                        exit["matrix"] = matrix.clone();
                        moved += 1;
                    }
                }
            }
            println!("  teleporters: {moved} exits at their slot");
        }
        None => println!("  (no teleporter-slots.json: run tools/teleporter_slots.py)"),
    }
    let before = list.len();
    list.retain_mut(|t| {
        if !t["volume"].is_null() {
            return true;
        }
        let (Some(map), Some(id)) = (t["map"].as_str().map(str::to_owned), t["volume_id"].as_str().map(str::to_owned)) else { return false };
        let volumes = sidecars.entry(map.clone()).or_insert_with(|| {
            std::fs::read(maps.join(format!("{map}.triggers")))
                .ok()
                .and_then(|b| skate_data::trigger_volumes::parse(&b).ok())
                .map(|f| f.volumes)
                .unwrap_or_default()
        });
        match volumes.iter().find(|v| v.id.eq_ignore_ascii_case(&id)) {
            Some(record) => {
                t["volume"] = serde_json::to_value(record).unwrap_or_default();
                true
            }
            None => {
                println!("  teleporter {}: no volume {id} in {map}.triggers, left out", t["id"]);
                false
            }
        }
    });
    println!("  teleporters: {} of {before}", list.len());
    serde_json::to_vec(&json).map(Some).map_err(|e| e.to_string())
}

/// The teleporters' floating icons (upstream setup `visual_indicators.py` at `74c124a`, research b532 to b539): the
/// `visual-indicators.json` rows the teleporters name (their `ribbon_indicator` rows, splines and styles, the
/// `default` colour retail's teleporter requests resolve to) and those colours' textures, as PNGs; and the called
/// skater's trail row (`trail_follow`, which setup exports under its vault hash; b566, upstream `36018e19`).
const INDICATORS: &str = "private/visual-indicators.json";
/// The loading screen's lines (`skate_data::tips_loader::TipsLines`, read by `skate_ui::fe::menu_stage`).
const TIPS_LOADER: &str = "private/tips-loader.json";
const TRAIL_STYLES: [&str; 2] = ["trail_follow", "Hash_8330C6CBB7402726"];

fn indicators(assets: &Path, teleporters: &[u8]) -> Result<Option<Vec<File>>, String> {
    let Ok(bytes) = std::fs::read(assets.join(INDICATORS)) else { return Ok(None) };
    let full: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("{INDICATORS}: {e}"))?;
    let tele: serde_json::Value = serde_json::from_slice(teleporters).map_err(|e| e.to_string())?;
    let keys: std::collections::BTreeSet<String> = tele["teleporters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["indicator"]["key"].as_str().map(str::to_owned))
        .collect();
    let pick = |table: &str, names: &std::collections::BTreeSet<String>| -> serde_json::Map<String, serde_json::Value> {
        full[table].as_object().into_iter().flatten().filter(|(k, _)| names.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect()
    };
    // The race gates' ribbon rows (Phase 5 C9d): every `ribbon.indicator` of the races' gates in challenges.json, whose splines and
    // styles come with them, and every colour (their textures are a few KiB each).
    let mut keys = keys;
    if let Ok(c) = std::fs::read(assets.join("private/challenges.json")).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).map_err(|e| e.to_string())) {
        for race in c["races"].as_array().into_iter().flatten() {
            for leg in race["heats"].as_array().into_iter().flatten().flat_map(|h| h["legs"].as_array().into_iter().flatten()) {
                keys.extend(leg["gates"].as_array().into_iter().flatten().filter_map(|g| g["ribbon"]["indicator"].as_str().map(str::to_owned)));
            }
        }
    }
    // Phase 5 C11: the tutorials' markers (tools/tutorial_volumes.py): their `ribbon_indicator` rows (named there by
    // hash) and the hulls' authored shapes, added as rows of their own (`Marker::hull`).
    let tutorial: serde_json::Value = std::fs::read(assets.join("private/tutorial-volumes.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let hashed: std::collections::BTreeSet<u64> = tutorial["markers"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(_, list)| list.as_array().into_iter().flatten())
        .filter_map(|m| u64::from_str_radix(m["indicator"].as_str()?.strip_prefix("Hash_")?, 16).ok())
        // the challenges' own run markers and free skate icons (the same export)
        .chain(tutorial["run_markers"].as_object().into_iter().flatten()
            .flat_map(|(_, list)| list.as_array().into_iter().flatten())
            .filter_map(|m| u64::from_str_radix(m["indicator"].as_str()?.strip_prefix("Hash_")?, 16).ok()))
        .chain(tutorial["world_icons"].as_object().into_iter().flatten()
            .filter_map(|(_, k)| u64::from_str_radix(k.as_str()?.strip_prefix("Hash_")?, 16).ok()))
        .collect();
    for key in full["indicators"].as_object().into_iter().flat_map(|o| o.keys()) {
        let hash = key.strip_prefix("Hash_").and_then(|h| u64::from_str_radix(h, 16).ok()).unwrap_or_else(|| skate_data::attrib_hash::hash(key));
        if hashed.contains(&hash) {
            keys.insert(key.clone());
        }
    }
    // The placed anywhere photographer's icon (skate-sim `PHOTOGRAPHER_INDICATOR`).
    keys.insert("Hash_A4603BEC53481746".to_owned());
    let mut rows = pick("indicators", &keys);
    let field = |name: &str| rows.values().filter_map(|r| r[name].as_str().map(str::to_owned)).collect::<std::collections::BTreeSet<_>>();
    let colours: serde_json::Map<String, serde_json::Value> = full["colours"].as_object().cloned().unwrap_or_default();
    let mut slim = full.clone();
    let mut splines = pick("splines", &field("spline"));
    let styles = field("style").into_iter().chain(["default".to_owned()]).chain(TRAIL_STYLES.map(str::to_owned));
    slim["styles"] = pick("styles", &styles.collect()).into();
    let mut shapes = 0;
    for (id, list) in tutorial["splines"].as_object().into_iter().flatten() {
        for (spline, shape) in list.as_object().into_iter().flatten() {
            let name = skate_data::career_rows::Marker::hull(id, spline);
            // NOT RETAIL YET [inferred]: retail's draw style for an authored shape is not read; the `default` row.
            rows.insert(name.clone(), serde_json::json!({"offset": [0.0, 0.0, 0.0], "spline": name, "enabled": true, "style": "default"}));
            splines.insert(name, shape.clone());
            shapes += 1;
        }
    }
    println!("  tutorial markers: {} indicator rows, {shapes} hull shapes", hashed.len());
    slim["indicators"] = rows.clone().into();
    slim["splines"] = splines.into();
    slim["colours"] = colours.clone().into();
    let folder = full["textures"].as_str().unwrap_or("visual-indicators").to_owned();
    let mut files = vec![File { path: INDICATORS.to_owned(), bytes: serde_json::to_vec(&slim).map_err(|e| e.to_string())? }];
    for colour in colours.values() {
        for pass in ["front", "background"] {
            let Some(name) = colour[pass].as_str() else { continue };
            let path = format!("private/{folder}/{name}.png");
            match std::fs::read(assets.join(&path)) {
                Ok(bytes) => files.push(File { path, bytes }),
                Err(e) => println!("  indicator texture {path}: {e}"),
            }
        }
    }
    println!("  teleporter icons: {} indicator rows, {} files", rows.len(), files.len());
    Ok(Some(files))
}

pub fn bake(assets: &Path, out: &Path, screens_dir: Option<&Path>) -> Result<(), String> {
    let mut list = Vec::new();
    collect(&assets.join(HUD), HUD, &mut list)?;
    // The Trick Guide's demo scene and clips (newer converters export them under `hud/scene`,
    // about 33 MB): the Vita version has no Trick Guide.
    list.retain(|f| !f.path.starts_with(&format!("{HUD}/scene/")));
    let stripped = strip_component_language(&mut list)?;
    if stripped > 0 {
        println!("  {stripped} HUD component movies without their language table (the front end's serves)");
    }
    collect(&assets.join(MARKER), MARKER, &mut list)?;
    drop_photographer_row(&mut list)?;
    match teleporters(assets) {
        Ok(Some(bytes)) => {
            match indicators(assets, &bytes) {
                Ok(Some(files)) => list.extend(files),
                Ok(None) => println!("  (no visual-indicators.json: the prepared data predates the teleporter icons)"),
                Err(e) => println!("  (no teleporter icons: {e})"),
            }
            list.push(File { path: TELEPORTERS.to_owned(), bytes })
        }
        Ok(None) => println!("  (no teleporters.json: the prepared data predates them)"),
        Err(e) => println!("  (no teleporters: {e})"),
    }
    // R2: the retail menus' movies and tables, when the prepared data has them.
    if assets.join(MENU_MOVIES).is_dir() {
        let before = list.len();
        // The Challenge Map's world maps (14 MB) stay in the pack on the card; the Vita reads one when the map shows it.
        collect(&assets.join(MENU_MOVIES), MENU_MOVIES, &mut list)?;
        println!("  menu movies: {} files", list.len() - before);
        prune_menu_set(&mut list)?;
    } else {
        println!("  (no menu-movies in the prepared data: no retail menus 2)");
    }
    match std::fs::read(assets.join(MENU_TABLES)) {
        Ok(bytes) => {
            println!("  menu tables: {} KiB", bytes.len() / 1024);
            let tables = std::str::from_utf8(&bytes).map_err(|e| e.to_string()).and_then(skate_data::menu_tables::MenuTables::from_json);
            match (tables, skate_data::collections::Collections::load(assets)) {
                (Ok(tables), Ok(collections)) if !tables.trick_guide.categories.is_empty() => {
                    let guide = skate_data::trick_guide::load(&collections, &tables.trick_guide);
                    let json = serde_json::to_vec(&skate_data::trick_guide::to_json(&guide)).map_err(|e| e.to_string())?;
                    println!("  trick guide: {} categories, {} tricks, {} KiB", guide.category.len(), guide.tricks.len(), json.len() / 1024);
                    list.push(File { path: TRICK_GUIDE.to_owned(), bytes: json });
                    // The Challenge Map: its world maps come with the movie set's manifest.
                    let manifest: serde_json::Value = std::fs::read(assets.join(MENU_MOVIES).join("manifest.json"))
                        .ok()
                        .and_then(|b| serde_json::from_slice(&b).ok())
                        .unwrap_or_default();
                    let world_maps = serde_json::from_value(manifest["world_maps"].clone()).unwrap_or_default();
                    let teleports: serde_json::Value = std::fs::read(assets.join("private/teleports.json"))
                        .ok()
                        .and_then(|b| serde_json::from_slice(&b).ok())
                        .unwrap_or_default();
                    // Phase 5 C5: the career's location rewards lock their leaves (CAREER_PROGRESSION=<progression.json>
                    // when this install predates the career).
                    let mut unlocks = skate_data::challenge_map::LocationUnlocks::load(assets);
                    if let Some(p) = std::env::var_os("CAREER_PROGRESSION") {
                        unlocks.locked.extend(skate_data::challenge_map::career_locations_in(Path::new(&p)));
                    }
                    let mut map = skate_data::challenge_map::bake(&collections, &world_maps, &teleports, &unlocks);
                    // Phase 5 CD: the DLC locations' names are not in the disc's language table (their texts are in the packs):
                    // the teleports' own `label_key` / `name` pairs fill the gaps, so the Challenge Map shows "Zen Plaza - Full"
                    // and not `ID_WORLD_SKATEPARK_ZENPLAZA_FULL`.
                    if let Some(shared) = list.iter_mut().find(|f| f.path == format!("{MENU_MOVIES}/shared.json")) {
                        if let Ok(mut json) = serde_json::from_slice::<serde_json::Value>(&shared.bytes) {
                            let mut added = 0;
                            if let Some(language) = json["language"].as_object_mut() {
                                for d in teleports["destinations"].as_array().into_iter().flatten() {
                                    if let (Some(key), Some(name)) = (d["label_key"].as_str(), d["name"].as_str()) {
                                        if !language.contains_key(key) {
                                            language.insert(key.to_owned(), name.into());
                                            added += 1;
                                        }
                                    }
                                }
                            }
                            // and the maps' own names (the DLC districts' folders: `name_id` with the English `display` of maps.json)
                            if let Some(language) = json["language"].as_object_mut() {
                                let maps = std::fs::read(assets.parent().unwrap_or(assets).join("maps.json")).ok()
                                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
                                for m in maps.as_ref().and_then(serde_json::Value::as_array).into_iter().flatten() {
                                    if let (Some(key), Some(name)) = (m["name_id"].as_str(), m["display"].as_str()) {
                                        if !language.contains_key(key) {
                                            language.insert(key.to_owned(), name.into());
                                            added += 1;
                                        }
                                    }
                                }
                            }
                            // and the DLC packages' own strings (clothing and hair names...: `private/dlc-language.json`, the language
                            // setup's later table holds that the table the screens were exported with does not)
                            if let (Some(language), Some(extra)) = (
                                json["language"].as_object_mut(),
                                std::fs::read(assets.join("private/dlc-language.json")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()),
                            ) {
                                for (key, text) in extra.as_object().into_iter().flatten() {
                                    if !language.contains_key(key) {
                                        language.insert(key.clone(), text.clone());
                                        added += 1;
                                    }
                                }
                            }
                            if added > 0 {
                                println!("  language: {added} location names from the teleports");
                                shared.bytes = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
                            }
                        }
                    }
                    // Phase 5 C11: the challenge pool of the map's challenge tabs (CAREER_CHALLENGES=<challenges.json>
                    // when this install predates the export's `map_items`).
                    let challenges_path = std::env::var_os("CAREER_CHALLENGES")
                        .map_or_else(|| assets.join("private/challenges.json"), std::path::PathBuf::from);
                    let challenges: serde_json::Value = std::fs::read(&challenges_path)
                        .ok()
                        .and_then(|b| serde_json::from_slice(&b).ok())
                        .unwrap_or_default();
                    map.items = skate_data::challenge_map::pool_items(&challenges);
                    // skate_vita (CS): the career start chain's rows upstream's export leaves out (`career-start.json`,
                    // tools/career_start_rows.py) give their items the map and sign-up spot the export could not.
                    let start: serde_json::Value = std::fs::read(assets.join("private/career-start.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                    let mut placed = 0;
                    for row in ["tutorials", "films"].iter().flat_map(|f| start[*f].as_array().into_iter().flatten()) {
                        let Some(item) = map.items.iter_mut().find(|i| Some(i.id.as_str()) == row["id"].as_str() && i.location.is_none()) else { continue };
                        if let (Some(m), Ok(location)) = (row["map"].as_str(), serde_json::from_value(row["location"].clone())) {
                            item.map = Some(m.to_owned());
                            item.location = Some(location);
                            placed += 1;
                        }
                    }
                    if placed > 0 {
                        println!("  challenge map: {placed} career start rows given their sign-up spot");
                    }
                    skate_data::challenge_map::challenge_markers(&mut map, &collections, &world_maps, &start["categories"]);
                    if start["categories"].is_null() {
                        println!("  challenge map: no challenge families (rerun tools/career_start_rows.py): a list shows all its icons");
                    }
                    println!("  challenge map: {} challenge folders, {} challenges", map.folders.len(), map.items.len());
                    let json = serde_json::to_vec(&map.to_json()).map_err(|e| e.to_string())?;
                    println!("  challenge map: {} nodes, {} markers, {} teleports, {} locked leaves {:?}, {} KiB", map.nodes.len(), map.markers.len(),
                        map.teleports.len(), map.locks.len(), map.locks.values().collect::<std::collections::BTreeSet<_>>(), json.len() / 1024);
                    list.push(File { path: CHALLENGE_MAP.to_owned(), bytes: json });
                    // The loading screen's lines (FE 52, upstream `0947dea5`): Coach Frank's and the hints' string ids.
                    let tips = skate_data::tips_loader::read(&collections);
                    println!("  loading screen tips: {} Coach Frank lines, {} hints", tips.coach.len(), tips.hints.len());
                    list.push(File { path: TIPS_LOADER.to_owned(), bytes: serde_json::to_vec(&tips).map_err(|e| e.to_string())? });
                }
                (Err(e), _) | (_, Err(e)) => println!("  (no trick guide: {e})"),
                _ => println!("  (no trick guide: the menu tables have no categories)"),
            }
            list.push(File { path: MENU_TABLES.to_owned(), bytes });
        }
        Err(_) => println!("  (no menu-tables.json: run tools/menu-tables first for the retail menus 2)"),
    }
    // R2: the fe sound records' names (the menus register them at boot); the Vita does not read the 17 MB audio
    // manifest for them.
    if let Ok(bytes) = std::fs::read(assets.join(AUDIO_MANIFEST)) {
        let manifest: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("{AUDIO_MANIFEST}: {e}"))?;
        let mut names: Vec<&str> = manifest["frontend"]["sounds"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .filter_map(|s| s["name"].as_str())
            .collect();
        names.sort_unstable();
        println!("  menu sounds: {} names", names.len());
        list.push(File { path: MENU_SOUNDS.to_owned(), bytes: serde_json::to_vec(&names).map_err(|e| e.to_string())? });
    }
    match screens_dir {
        Some(dir) if dir.join("runtime").is_dir() => screens(dir, &mut list)?,
        _ => println!("  (no linked front-end screens: the plain menus only)"),
    }
    // Several screens share font atlases: one copy of each file.
    let mut seen = std::collections::BTreeSet::new();
    list.retain(|f| seen.insert(f.path.clone()));
    // The movie must name only textures that are in the pack, at the sizes it says.
    let movie = list
        .iter()
        .find(|f| f.path == format!("{HUD}/runtime/trickdisplay.json"))
        .ok_or("no private/hud/runtime/trickdisplay.json in the prepared data")?;
    let json: serde_json::Value = serde_json::from_slice(&movie.bytes).map_err(|e| e.to_string())?;
    let mut wanted: Vec<(String, u64)> = Vec::new();
    for shape in json["shapes"].as_object().ok_or("no shapes")?.values().filter_map(|v| v.as_array()).flatten() {
        let t = &shape["texture"];
        wanted.push((t["rgba"].as_str().ok_or("shape texture without a file")?.to_owned(), t["width"].as_u64().unwrap_or(0) * t["height"].as_u64().unwrap_or(0) * 4));
    }
    for font in json["fonts"].as_object().map(|o| o.values().collect::<Vec<_>>()).or_else(|| json["fonts"].as_array().map(|a| a.iter().collect())).unwrap_or_default() {
        if let (Some(file), Some(size)) = (font["texture"].as_str(), font["size"].as_array()) {
            wanted.push((file.to_owned(), size.iter().filter_map(|v| v.as_u64()).product::<u64>() * 4));
        }
    }
    for (file, bytes) in &wanted {
        let path = format!("{HUD}/{file}");
        match list.iter().find(|f| f.path == path) {
            Some(f) if f.bytes.len() as u64 == *bytes => {}
            Some(f) => return Err(format!("{path}: {} bytes, the movie says {bytes}", f.bytes.len())),
            None => return Err(format!("{path} is named by the movie but missing")),
        }
    }
    // The session marker panel: hud.json names its textures (single file names, sizes).
    let marker = list
        .iter()
        .find(|f| f.path == format!("{MARKER}/hud.json"))
        .ok_or("no private/session-marker/hud.json in the prepared data")?;
    let hud: serde_json::Value = serde_json::from_slice(&marker.bytes).map_err(|e| e.to_string())?;
    for t in hud["textures"].as_array().ok_or("no marker textures")? {
        let (file, w, h) = (t["file"].as_str().ok_or("marker texture without a file")?, t["width"].as_u64().unwrap_or(0), t["height"].as_u64().unwrap_or(0));
        let path = format!("{MARKER}/{file}");
        match list.iter().find(|f| f.path == path) {
            Some(f) if f.bytes.len() as u64 == w * h * 4 => {}
            Some(f) => return Err(format!("{path}: {} bytes, the manifest says {}", f.bytes.len(), w * h * 4)),
            None => return Err(format!("{path} is named by the marker HUD but missing")),
        }
    }
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let pack = files::to_pack(&list);
    std::fs::write(out.join("ui.pak"), &pack).map_err(|e| e.to_string())?;
    let index = files::index_of(&pack)?;
    std::fs::write(out.join("ui.pak.idx"), files::encode_index(&pack[24..56], &index)).map_err(|e| e.to_string())?;
    let raw: usize = list.iter().map(|f| f.bytes.len()).sum();
    println!("{}: {} files ({} textures checked), {} KiB (contents {} KiB)", out.join("ui.pak").display(), list.len(), wanted.len(), pack.len() / 1024, raw / 1024);
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_movies_lose_their_language_and_the_trick_display_keeps_it() {
        let file = |path: &str| File { path: path.into(), bytes: br#"{"language":{"ID_A":"a"},"characters":[],"fonts":{}}"#.to_vec() };
        let mut list = vec![file("private/hud/runtime/hudtimer.json"), file("private/hud/runtime/trickdisplay.json"), file("private/hud/assets/x.json")];
        assert_eq!(strip_component_language(&mut list).unwrap(), 1);
        let has = |f: &File| serde_json::from_slice::<serde_json::Value>(&f.bytes).unwrap().get("language").is_some();
        assert!(!has(&list[0]) && has(&list[1]) && has(&list[2]));
        let timer: serde_json::Value = serde_json::from_slice(&list[0].bytes).unwrap();
        assert!(timer.get("fonts").is_some() && timer.get("characters").is_some(), "the rest is kept");
    }
}
