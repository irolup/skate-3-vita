//! `nis.pak` (Phase 5 C11g): the career's scenes, retail's NIS (upstream `nis_player.rs`, PR #68): the Skate School lesson
//! demos, the pros' challenge intros, the teams' intros, the win scenes, and every scene's own audio line.
//! From the install's `private/hud/scene` (upstream's setup): the scene table and the ICE camera takes, the clip of
//! each scene the challenges name, and each actor's model, converted by upstream's customiser setup
//! (`private/customisation/sets/<set>/native-roster`), as a skater mesh. The Vita reads it from the card a file at a
//! time. Layout: `nis/scene_000.bin`, `nis/ice_000.bin`, `nis/anim/<clip>.abin.ncl`, `nis/audio/<scene>.ima`,
//! `nis/looks/<character>.skater`.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;
use vita_pack::files::File;

/// The scene names of every NIS event under the tutorials (intro, restart, outro and the objectives' lists).
fn named(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => {
            if o.get("type").and_then(Value::as_str) == Some("NIS") {
                if let Some(name) = o.get("args").and_then(|a| a[0].as_str()) {
                    out.insert(name.to_owned());
                }
            }
            o.values().for_each(|v| named(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| named(v, out)),
        _ => {}
    }
}

/// Every string of a JSON document (the progression and the challenges name scenes in more places than their NIS events).
fn strings(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => o.values().for_each(|v| strings(v, out)),
        Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        Value::String(s) => {
            out.insert(s.clone());
        }
        _ => {}
    }
}

/// The families whose intros and outros play with their cast.
const FAMILIES: [&str; 7] = ["tutorials", "challenges", "films", "photos", "hall_of_meats", "one_ups", "follow_the_leaders"];

/// The converted marquee characters by key: each library entry's `character.glb`.
fn roster(assets: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let dir = assets.join("private/customisation");
    let read = |p: &Path| -> Result<Value, String> {
        serde_json::from_slice(&std::fs::read(p).map_err(|e| format!("{}: {e} (run upstream's customiser setup)", p.display()))?)
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let current = read(&dir.join("current.json"))?;
    let set = current["set"].as_str().ok_or("customisation/current.json has no set")?;
    let entries = dir.join("sets").join(set).join("native-roster/entries");
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(&entries).map_err(|e| format!("{}: {e} (run upstream's customiser setup)", entries.display()))? {
        let entry = entry.map_err(|e| e.to_string())?.path();
        let Ok(manifest) = read(&entry.join("manifest.json")) else { continue };
        if let Some(key) = manifest["native"]["key"].as_str() {
            out.insert(key.to_owned(), entry.join("character.glb"));
        }
    }
    Ok(out)
}

/// The objects some scenes move (`zprop_dumpster`, `zprop_podium`), from the living world's models.
fn objects(assets: &Path) -> BTreeMap<String, PathBuf> {
    let models = std::fs::read_dir(assets.join("private/living_world/models")).into_iter().flatten().flatten().map(|e| e.path());
    models.filter(|p| p.extension().is_some_and(|e| e == "glb"))
        .filter_map(|p| Some((p.file_stem()?.to_str()?.to_owned(), p))).filter(|(name, _)| name.starts_with("zprop_")).collect()
}

/// An object's clip holds a whole person's bones; its model hangs on the hips and the spine.
fn trim(clip: &mut skate_data::scene_clip::SceneClip) {
    if let Some(last) = clip.bone_names.iter().position(|b| b == "SPINE3") {
        clip.bone_names.truncate(last + 1);
        clip.parents.truncate(last + 1);
        clip.frames.iter_mut().for_each(|f| f.truncate(last + 1));
    }
}

/// What one scene's clips may hold together in memory on the Vita (Phase 5 CN2).
const CAST_CLIP_BYTES: usize = 3 << 20;

/// The scene's pre-mixed audio as an `.ima` file: the speech export's line the ICE block's AUDIO_POST_ID names.
fn post_line(scene_dir: &Path, assets: &Path, scene: &skate_data::scene_table::Scene) -> Result<Option<Vec<u8>>, String> {
    let ice = std::fs::read(scene_dir.join("ice_000.bin")).map_err(|e| e.to_string())?;
    let id = skate_data::ice_camera::raw_element(&ice, scene.hash, "AUDIO_POST_ID").unwrap_or_default().iter().flat_map(|t| t.2.iter().copied()).find(|&v| v != 0);
    let Some(id) = id else { return Ok(None) };
    // Most lines are speech (nis.big); the win scenes, billboards and intros of post.big are `tools/post_audio.py`'s.
    let speech = assets.join("private/audio/speech");
    let nis: Value = match std::fs::read(speech.join("nis.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
        Err(_) => Value::Null,
    };
    let file = nis["lines"].as_array().and_then(|l| l.iter().find(|t| t["id"].as_u64() == Some(u64::from(id)))).and_then(|t| t["file"].as_str());
    let post = speech.join(format!("post/{id}.wav"));
    let path = match file {
        Some(file) => speech.join("nis").join(format!("{file}.wav")),
        None if post.is_file() => post,
        None => {
            println!("  {}: audio line {id} is not in the speech export (tools/post_audio.py)", scene.name);
            return Ok(None);
        }
    };
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    crate::audio::scene_audio(&bytes).map(Some)
}

pub fn bake(assets: &Path, out: &Path) -> Result<(), String> {
    let started = std::time::Instant::now();
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let scene_dir = assets.join("private/hud/scene");
    let table = read(&scene_dir.join("scene_000.bin"))?;
    let scenes = skate_data::scene_table::parse(&table)?;
    let challenges = assets.join("private/challenges.json");
    let challenges: Value = serde_json::from_slice(&read(&challenges)?).map_err(|e| format!("{}: {e}", challenges.display()))?;
    let mut names = BTreeSet::new();
    for family in FAMILIES {
        named(&challenges[family], &mut names);
    }
    // The career start chain's rows (tools/career_start_rows.py) and its graphs; every other scene the career names needs
    // its audio line only (the camera flythroughs come from the scene table).
    let optional = |file: &str| -> Result<Value, String> {
        match std::fs::read(assets.join("private").join(file)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{file}: {e}")),
            Err(_) => Ok(Value::Null),
        }
    };
    let (start, progression) = (optional("career-start.json")?, optional("progression.json")?);
    named(&start, &mut names);
    // The scenes the career's graphs play between challenges (not the game modes' graphs, `gpmm_`).
    for (_, graph) in progression["graphs"].as_object().into_iter().flatten().filter(|(name, _)| !name.starts_with("gpmm_")) {
        named(graph, &mut names);
    }
    let mut audio_only = BTreeSet::new();
    for doc in [&challenges, &start, &progression] {
        strings(doc, &mut audio_only);
    }
    audio_only.retain(|n| scenes.iter().any(|s| &s.name == n));
    // A win's outro scenes (contests and races).
    let mut outros = BTreeSet::new();
    for row in ["contests", "races"].iter().filter_map(|f| challenges[*f].as_array()).flatten() {
        let outro = row.get("outro_nis").or_else(|| row["heats"][0].get("outro_nis"));
        outros.extend(outro.and_then(|o| o["scene"].as_str()).map(str::to_owned));
    }
    // The scenes both teams stand in before a team contest or race.
    let mut intros = BTreeSet::new();
    for row in ["contests", "races"].iter().filter_map(|f| challenges[*f].as_array()).flatten() {
        if row["teams"]["enabled"] == true {
            intros.extend(row["intro_nis"]["scene"].as_str().map(str::to_owned));
        }
    }
    names.extend(outros.iter().chain(&intros).cloned());
    // The own the lots' sign-up scenes (tools/otl_activities.py).
    if let Ok(bytes) = std::fs::read(assets.join("private/otl-activities.json")) {
        named(&serde_json::from_slice(&bytes).map_err(|e| format!("otl-activities.json: {e}"))?, &mut audio_only);
    }
    audio_only.retain(|n| !names.contains(n));
    let roster = roster(assets)?;
    let objects = objects(assets);
    let mut files = vec![
        File { path: "nis/scene_000.bin".into(), bytes: table.clone() },
        File { path: "nis/ice_000.bin".into(), bytes: read(&scene_dir.join("ice_000.bin"))? },
    ];
    let (mut clips, mut characters) = (BTreeSet::new(), BTreeSet::new());
    for name in names.iter().chain(audio_only.iter()) {
        let Some(scene) = scenes.iter().find(|s| &s.name == name) else {
            println!("  {name}: not in the scene table");
            continue;
        };
        // The scene's own audio (CN2): the line its camera track's AUDIO_POST_ID names, from the speech export.
        // (The lessons' speech comes from the challenges' own events.)
        if let Some(line) = post_line(&scene_dir, assets, scene)?.filter(|_| !name.starts_with("tut_")) {
            println!("  {name}: audio {} KiB", line.len() / 1024);
            files.push(File { path: format!("nis/audio/{name}.ima"), bytes: line });
        }
        if audio_only.contains(name) {
            continue;
        }
        // A scene without an actor is camera only (CN1). The cast: the player (their own look, no model here) and up
        // to MAX_CAST roster models (CN2).
        let has_model = |key: &str| roster.contains_key(key) || objects.contains_key(key);
        let cast = if intros.contains(name) { scene.team_cast() } else if outros.contains(name) { scene.win_cast(has_model).0 } else { scene.cast(has_model) };
        if cast.is_empty() {
            println!("  {name}: no actor");
            continue;
        }
        // The clips are kept compactly (skate_data::scene_clip_compact): every `stride`th frame so that a scene's cast
        // holds about CAST_CLIP_BYTES together on the Vita.
        let mut parsed = Vec::new();
        for actor in &cast {
            let file = actor.clip.rsplit('/').next().unwrap_or_default().to_owned();
            if clips.contains(&file) {
                continue;
            }
            let mut clip = skate_data::scene_clip::SceneClip::parse(read(&scene_dir.join("anim").join(&file))?).map_err(|e| format!("{file}: {e}"))?;
            if actor.is_object() {
                trim(&mut clip);
            }
            parsed.push((file, clip, actor.is_object()));
        }
        let total: usize = parsed.iter().filter(|p| !p.2).map(|(_, c, _)| c.frames.len() * c.bone_names.len() * 20).sum();
        let stride = total.div_ceil(CAST_CLIP_BYTES).clamp(1, 3);
        for (file, clip, object) in parsed {
            // (An object's few bones keep every frame: it falls fast.)
            let bytes = skate_data::scene_clip_compact::encode(&clip, if object { 1 } else { stride });
            clips.insert(file.clone());
            files.push(File { path: format!("nis/anim/{file}.ncl"), bytes });
        }
        for actor in cast {
            // (An outro's first actor wears the player's look; its own model is still baked for other scenes.)
            // (A team intro's wear the player's look and the living world's.)
            if !actor.is_player() && !intros.contains(name) {
                characters.insert(actor.model_key().to_owned());
            }
        }
    }
    // Free Play is played as any of them: every roster model, read one at a time (NIS_CAST_ONLY=1: the scenes' alone).
    if std::env::var_os("NIS_CAST_ONLY").is_none() {
        characters.extend(roster.keys().cloned());
    }
    for character in &characters {
        let skater = crate::skinned_model(roster.get(character).unwrap_or_else(|| &objects[character]), &|_| false).map_err(|e| format!("{character}: {e}"))?;
        let textures: usize = skater.textures.iter().map(vita_pack::texture::Texture::bytes).sum();
        println!("  {character}: {} vertices, {} materials, textures {} KiB", skater.vertex_count(), skater.materials.len(), textures / 1024);
        files.push(File { path: format!("nis/looks/{character}.skater"), bytes: skater.to_pack() });
    }
    let pack = vita_pack::files::to_pack(&files);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let path = out.join("nis.pak");
    std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
    let index = vita_pack::files::index_of(&pack)?;
    std::fs::write(out.join("nis.pak.idx"), vita_pack::files::encode_index(&pack[24..56], &index)).map_err(|e| e.to_string())?;
    println!("{}: {} clips, {} actors, {} KiB [{:.1} s]", path.display(), clips.len(), characters.len(), pack.len() / 1024, started.elapsed().as_secs_f32());
    Ok(())
}
