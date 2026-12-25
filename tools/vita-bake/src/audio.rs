//! `vita-bake audio EXPORT OUT`: `sound.pak` (retail audio) from the reference's audio export.
//!
//! EXPORT is the `audio/` folder that the reference's own exporter writes
//! (`skate-3-rust-engine/tools/asset_pipeline/audio_export.py` `convert`, run with the vgmstream
//! r2117 CLI on the build machine): decoded PCM16 WAVs, the AEMS files and
//! `audio_manifest.json`. The pack keeps the board set: the sample banks of [`BANKS`], the
//! rolling grains, the wheel spins, the AEMS projects, MixMap and Splice trees, and the AEMS banks
//! of [`BANKS`]. Every WAV becomes an `.ima` file (4-bit IMA ADPCM, `skate_audio::adpcm`), and the
//! manifest names those. The ambience beds and speech are left out (to be streamed later).
//! Retail-derived output: write it beside the other packs, never into the repository.
use serde_json::Value;
use std::path::Path;
use vita_pack::files::File;

/// The reference's `audio_export.BANKS` (`b3c9679`): the banks the player components play.
pub const BANKS: [&str; 28] = [
    "Skate_Collisions", "Skate_Metal", "sk8_foley", "Sk82_Whsh_Bys", "Sk8_Air_Flip_Tricks", "GRINDS", "board_scrapes",
    "Brd_Squeaks", "WHEEL_SKID_BANK", "FOOT_DRAG", "fstep_skateshoe1_sm", "Bodyslide", "Rolling_Rattles", "Seams_Bank",
    "PatchBank_Rolling_Surfaces", "sense_of_speed", "water_misc", "Foley_Cloth", "PatchBank_SpiderCracks", "PatchBank_Objects",
    "PatchBank_RocksBounce", "Treatments", "water_lapping", "water_lapping_pond", "fountains_waterlaps_left", "water_fountain",
    "ocean_wave_small", "sk8_menu",
];

/// The reference's `audio_export.AEMS_EXTRA_BANKS`: the boot utilities the host posts at start
/// (`c_emitter_utility`, `Start_up_Play_ctl`).
/// `fade_to_white`: the highlight reel's whoosh (`SFXObj_Bloom`, upstream `ae08cee9`).
pub const EXTRA_BANKS: [&str; 3] = ["emitter_utility", "Common", "fade_to_white"];

/// The `.ems` emitter files each retail map loads (the reference's `map_audio::tests::old_ems_files`,
/// read from the stock collections at run time upstream).
pub const MAP_EMS: [(&str, &[&str]); 10] = [
    ("University", &["music_university", "sfx_university", "reverb_university", "speakers_university", "crowds_university"]),
    ("DownTown", &["music_downtown", "sfx_downtown", "reverb_downtown", "speakers_downtown", "crowds_downtown"]),
    ("Industrial", &["music_industrial", "sfx_industrial", "reverb_industrial", "speakers_industrial", "crowds_industrial"]),
    ("DownTownSkatePark", &["sfx_dt_skatepark"]),
    ("IndustrialSkatePark", &["sfx_ind_skatepark"]),
    ("MegaPark", &["sfx_mega_skatepark"]),
    ("MaloofMoneyCup", &["sfx_maloof_money_cup"]),
    ("StartPark", &["sfx_startpark"]),
    ("BlackBoxPark", &["sfx_blackbox_park"]),
    ("SkateSchool", &["skateschool"]),
];

/// The banks the maps' sound emitters play (`eVolumeType` 1 records with a bank): 100 banks, 64 MiB
/// of ADPCM and 21 MiB of bank programs. They go to `world.pak`, which stays on the card and is
/// read by proximity; `sound.pak` keeps their manifest entries.
fn world_banks(manifest: &Value) -> std::collections::BTreeSet<String> {
    let mut banks = std::collections::BTreeSet::new();
    for (_, groups) in MAP_EMS {
        for group in groups {
            let records = manifest.get("emitters").and_then(|e| e.get(*group)).and_then(Value::as_array);
            for r in records.into_iter().flatten() {
                if r.get("kind").and_then(Value::as_i64) == Some(1) && r.get("flags").and_then(Value::as_i64) == Some(0) {
                    if let Some(b) = r.get("bank").and_then(Value::as_str) {
                        banks.insert(b.to_owned());
                    }
                }
            }
        }
    }
    // The zone crossfades' banks (`Main_Ambience_Crossfade_*`): looping transition sounds, 0.2-0.5 MiB each.
    banks.extend(["Main_Ambience_Crossfade_DT", "Main_Ambience_Crossfade_Ind", "Main_Ambience_Crossfade_Uni"].map(str::to_owned));
    // The dynamic props' banks (PR #52 `3d14a7bb`, retail prop sounds): the shared start and loop banks, then the main
    // loop and one-shot banks of the prop types (the `Moveable_*` and `*_Randoms` stems, 27 MiB of PCM16 and about 7 MiB
    // of ADPCM in all). On the card with the emitters' banks; each loads when a prop of its kind first sounds.
    banks.extend(PROP_BANKS.map(str::to_owned));
    banks
}

/// The prop sound banks (`skate_audio::world::props::LOOP_BANKS`, `moveable::START_BANK`, and every `MovingType` main
/// and one-shot bank of the DMO types in the stock vault).
const PROP_BANKS: [&str; 30] = [
    "DMO_Starts", "Dynamics_Objects_Roll", "Dynamics_Objects_Slide_A", "Dynamics_Objects_Slide_B",
    "Moveable_Concrete_Bench", "Moveable_Concrete_Bench_2", "Moveable_Concrete_Globe", "Moveable_Drum_Pylon", "Moveable_Metal_1",
    "Moveable_Metal_2", "Moveable_Metal_Box_Large", "Moveable_Metal_Box_Large_2", "Moveable_Metal_Rail_3", "Moveable_Metal_Rail_4",
    "Moveable_Metal_Ramp", "Moveable_Objects_Wood", "Moveable_Oil_Drum", "Moveable_Plastic_Box_Large", "Moveable_Plastic_Table",
    "Moveable_Shopping_Cart", "Moveable_Wood_Bench_A", "Moveable_Wood_Box_B", "SK82_ConcBench_Randoms", "SK82_Dumpster_Randoms",
    "SK82_Metal2_Randoms", "SK82_Metal_Box_Randoms", "SK82_Recycle_Bin_Randoms", "SK82_Shopcart_Randoms", "SK82_Wood2_Randoms",
    "Sk82_Wood_Box_Small_Randoms",
];

/// A scene's pre-mixed audio (Phase 5 CN2: a pro intro's `PRO-PHIL-NIS` line, 30 s of dialogue and music in 5 channels):
/// one channel at half the rate (48 to 24 kHz), levelled to a peak of 0.9 (the mix of all channels is quiet), as IMA ADPCM.
pub fn scene_audio(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (rate, planar) = wav(bytes)?;
    let frames = planar[0].len();
    let mono: Vec<f32> = (0..frames).map(|i| planar.iter().map(|c| f32::from(c[i])).sum::<f32>()).collect();
    let peak = mono.iter().fold(1.0f32, |m, x| m.max(x.abs()));
    let gain = (0.9 * 32767.0 / peak).min(6.0);
    let level = |x: f32| (x * gain).clamp(-32768.0, 32767.0) as i16;
    let (out_rate, samples): (u32, Vec<i16>) = if rate == 48_000 {
        (24_000, mono.chunks(2).map(|p| level((p[0] + p.get(1).copied().unwrap_or(p[0])) / 2.0)).collect())
    } else {
        (rate, mono.iter().map(|&x| level(x)).collect())
    };
    Ok(skate_audio::adpcm::to_ima(out_rate, &[samples]))
}

/// Planar PCM16 channels and the rate of a PCM16 WAV.
fn wav(bytes: &[u8]) -> Result<(u32, Vec<Vec<i16>>), String> {
    let u16le = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32le = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV".into());
    }
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let size = u32le(at + 4) as usize;
        let body = at + 8;
        match &bytes[at..at + 4] {
            b"fmt " => format = Some((u16le(body), u16le(body + 2) as usize, u32le(body + 4), u16le(body + 14))),
            b"data" => {
                let Some((1, channels, rate, 16)) = format else { return Err("not a PCM16 WAV".into()) };
                let data = &bytes[body..(body + size).min(bytes.len())];
                let mut planar = vec![Vec::with_capacity(data.len() / 2 / channels.max(1)); channels];
                for (i, s) in data.chunks_exact(2).enumerate() {
                    planar[i % channels].push(i16::from_le_bytes([s[0], s[1]]));
                }
                return Ok((rate, planar));
            }
            _ => {}
        }
        at = body + size + (size & 1);
    }
    Err("WAV without data".into())
}

/// Every `"file": "….wav"` under `value`, renamed to `.ima` in place; returns the WAV paths.
fn retarget(value: &mut Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if k == "file" {
                    if let Value::String(s) = v {
                        if let Some(stem) = s.strip_suffix(".wav") {
                            found.push(s.clone());
                            *s = format!("{stem}.ima");
                        }
                    }
                } else {
                    retarget(v, found);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| retarget(v, found)),
        _ => {}
    }
}

pub fn bake(export: &Path, out: &Path) -> Result<(), String> {
    let started = std::time::Instant::now();
    let read = |rel: &str| std::fs::read(export.join(rel)).map_err(|e| format!("{rel}: {e}"));
    let mut manifest: Value = serde_json::from_slice(&read("audio_manifest.json")?).map_err(|e| e.to_string())?;
    let obj = manifest.as_object_mut().ok_or("audio_manifest.json is not an object")?;
    // The board set: drop the other banks, the ambience beds and the decoded speech. The
    // samples of every Splice tree stay too (the trees play them: `CellPhone_Rings` is the
    // session marker's phone UI).
    let splice: Vec<String> = obj.get("aems").and_then(|a| a.get("splice")).and_then(Value::as_object).map_or(Vec::new(), |m| m.keys().cloned().collect());
    let world = world_banks(&Value::Object(obj.clone()));
    let board = |k: &str| BANKS.contains(&k) || EXTRA_BANKS.contains(&k) || splice.iter().any(|s| s == k);
    if let Some(Value::Object(banks)) = obj.get_mut("banks") {
        banks.retain(|k, _| board(k) || world.contains(k));
    }
    // The music's own data is `vita-bake music-live`'s (its overlays would stay in memory with this pack).
    for key in ["music_overlays", "music_zones", "music_settings", "race_music"] {
        obj.remove(key);
    }
    obj.insert("ambience".into(), Value::Object(Default::default()));
    if let Some(Value::Object(speech)) = obj.get_mut("speech") {
        for entry in speech.values_mut() {
            if let Some(e) = entry.as_object_mut() {
                e.insert("audio".into(), Value::Null);
            }
        }
    }
    let mut copied: Vec<String> = Vec::new();
    if let Some(Value::Object(aems)) = obj.get_mut("aems") {
        if let Some(Value::Object(banks)) = aems.get_mut("banks") {
            banks.retain(|k, _| board(k) || world.contains(k));
        }
        let mut strings = Vec::new();
        collect_strings(&Value::Object(aems.clone()), &mut strings);
        copied.extend(strings.into_iter().filter(|s| s.starts_with("aems/")));
    }
    let mut wavs = Vec::new();
    retarget(&mut manifest, &mut wavs);
    // The world banks (emitters) go to world.pak: their samples and their bank programs.
    let world_only: Vec<&String> = world.iter().filter(|b| !board(b)).collect();
    let world_abk: std::collections::BTreeSet<String> = world_only
        .iter()
        .filter_map(|b| manifest.get("aems")?.get("banks")?.get(b.as_str())?.as_str().map(str::to_owned))
        .collect();
    let in_world = |rel: &str| world_only.iter().any(|b| rel.starts_with(&format!("banks/{b}/")));
    let mut files = Vec::new();
    let mut world_files = Vec::new();
    let (mut pcm_bytes, mut ima_bytes) = (0usize, 0usize);
    for rel in &wavs {
        let bytes = read(rel)?;
        let (rate, planar) = wav(&bytes).map_err(|e| format!("{rel}: {e}"))?;
        let ima = skate_audio::adpcm::to_ima(rate, &planar);
        let file = File { path: format!("private/audio/{}.ima", rel.strip_suffix(".wav").unwrap()), bytes: ima };
        if in_world(rel) {
            world_files.push(file);
        } else {
            pcm_bytes += bytes.len();
            ima_bytes += file.bytes.len();
            files.push(file);
        }
    }
    copied.sort();
    copied.dedup();
    for rel in &copied {
        let file = File { path: format!("private/audio/{rel}"), bytes: read(rel)? };
        if world_abk.contains(rel) {
            world_files.push(file);
        } else {
            files.push(file);
        }
    }
    let manifest_bytes = serde_json::to_vec(&manifest).map_err(|e| e.to_string())?;
    files.push(File { path: "private/audio/audio_manifest.json".into(), bytes: manifest_bytes });
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let pack = vita_pack::files::to_pack(&files);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let path = out.join("sound.pak");
    std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
    write_index(&path, &pack)?;
    // Read back: every file present and every .ima parses.
    let back = vita_pack::files::from_pack(&std::fs::read(&path).map_err(|e| e.to_string())?)?;
    for (p, b) in &back {
        if p.ends_with(".ima") {
            skate_audio::adpcm::pcm_from_ima(b).map_err(|e| format!("{p}: {e}"))?;
        }
    }
    if !world_files.is_empty() {
        world_files.sort_by(|a, b| a.path.cmp(&b.path));
        let pack = vita_pack::files::to_pack(&world_files);
        let path = out.join("world.pak");
        std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
        write_index(&path, &pack)?;
        for (p, b) in vita_pack::files::from_pack(&std::fs::read(&path).map_err(|e| e.to_string())?)? {
            if p.ends_with(".ima") {
                skate_audio::adpcm::pcm_from_ima(&b).map_err(|e| format!("{p}: {e}"))?;
            }
        }
        println!("{}: {:.1} MiB; {} banks, {} files (emitters: read by proximity from the card)", path.display(), pack.len() as f64 / 1048576.0, world_only.len(), world_files.len());
    }
    println!(
        "{}: {:.1} MiB; {} samples ({:.1} MiB PCM16 -> {:.1} MiB ADPCM), {} AEMS files [{:.1} s]",
        path.display(),
        pack.len() as f64 / 1048576.0,
        wavs.len(),
        pcm_bytes as f64 / 1048576.0,
        ima_bytes as f64 / 1048576.0,
        copied.len(),
        started.elapsed().as_secs_f32()
    );
    Ok(())
}

/// Writes `<pack>.idx` next to a pack just written (its index, so the Vita does not read the whole
/// pack to index it on first launch).
fn write_index(path: &Path, pack: &[u8]) -> Result<(), String> {
    let index = vita_pack::files::index_of(pack)?;
    let idx = format!("{}.idx", path.display());
    std::fs::write(&idx, vita_pack::files::encode_index(&pack[24..56], &index)).map_err(|e| format!("{idx}: {e}"))
}

/// `ambience.pak`: the zone beds (`ambience/<bed>.wav` of the export) as `.ima` files named
/// `private/audio/ambience/<bed>.ima` (the layout of sound.pak). The Vita keeps this pack on the card and streams the beds from it
/// (`skate_audio::stream`); 137 MB for the 22 beds.
pub fn bake_ambience(export: &Path, out: &Path) -> Result<(), String> {
    let started = std::time::Instant::now();
    let dir = export.join("ambience");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".wav").map(str::to_owned))
        .collect();
    names.sort();
    let (mut pcm_bytes, mut files) = (0usize, Vec::new());
    for name in &names {
        let bytes = std::fs::read(dir.join(format!("{name}.wav"))).map_err(|e| format!("{name}: {e}"))?;
        let (rate, planar) = wav(&bytes).map_err(|e| format!("{name}: {e}"))?;
        pcm_bytes += bytes.len();
        files.push(File { path: format!("private/audio/ambience/{name}.ima"), bytes: skate_audio::adpcm::to_ima(rate, &planar) });
    }
    let pack = vita_pack::files::to_pack(&files);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let path = out.join("ambience.pak");
    std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
    write_index(&path, &pack)?;
    // Read back: every bed parses.
    for (p, b) in vita_pack::files::from_pack(&std::fs::read(&path).map_err(|e| e.to_string())?)? {
        skate_audio::adpcm::pcm_from_ima(&b).map_err(|e| format!("{p}: {e}"))?;
    }
    println!(
        "{}: {:.1} MiB; {} beds ({:.1} MiB PCM16) [{:.1} s]",
        path.display(),
        pack.len() as f64 / 1048576.0,
        names.len(),
        pcm_bytes as f64 / 1048576.0,
        started.elapsed().as_secs_f32()
    );
    Ok(())
}

fn collect_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| collect_strings(x, out)),
        Value::Object(m) => m.values().for_each(|x| collect_strings(x, out)),
        _ => {}
    }
}

/// The 1-Up's speech ids (`one_up_run` Speech events) and the takes kept of each clip.
const ONE_UP_IDS: std::ops::RangeInclusive<u32> = 1201..=1239;
const ONE_UP_TAKES: usize = 3;

/// The contests' announcer: the script lines baked (tools/prepare_cast_speech.py `ANNOUNCER_LINES`), the takes kept of a clip.
const ANNOUNCER_LINES: [&str; 13] = ["307", "403", "408", "411", "413", "415", "424", "425", "436", "442", "481", "482", "483"];

/// One WAV as a mono ADPCM file at half its rate, and its seconds. `size`: the PCM bytes read, for the report.
fn speech_file(path: &Path, size: &mut usize) -> Result<(Vec<u8>, f32), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (rate, planar) = wav(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    *size += bytes.len();
    let mono: Vec<i32> = (0..planar[0].len()).map(|k| planar.iter().map(|c| i32::from(c[k])).sum::<i32>() / planar.len() as i32).collect();
    let samples: Vec<i16> = mono.chunks(2).map(|p| ((p[0] + p.get(1).unwrap_or(&p[0])) / 2) as i16).collect();
    let seconds = samples.len() as f32 / (rate / 2) as f32;
    Ok((skate_audio::adpcm::to_ima(rate / 2, &[samples]), seconds))
}

/// The `announcer` section of the speech index: the events a contest asks for with their records, the clips' takes, the
/// events' tuning, each commentator's word and each pro's word by the contests' row names.
fn announcer(private: &Path, challenges: &Value, files: &mut Vec<File>, size: &mut usize) -> Result<Value, String> {
    let json = |p: &str| -> Result<Value, String> { serde_json::from_slice(&std::fs::read(private.join(p)).map_err(|e| format!("{p}: {e}"))?).map_err(|e| format!("{p}: {e}")) };
    let speech = json("audio/speech/announcer.json")?;
    let tuning = &json("audio/audio_manifest.json")?["world_tuning"];
    let mut events = Vec::new();
    let mut wanted = std::collections::BTreeSet::new();
    let mut tuned = serde_json::Map::new();
    for e in speech["rules"]["events"].as_array().ok_or("announcer.json has no events")? {
        let line = e["name"].as_str().and_then(|n| n.split('_').next()).unwrap_or("");
        if !ANNOUNCER_LINES.contains(&line) {
            continue;
        }
        let id = e["id"].to_string();
        tuned.insert(id.clone(), tuning["speech_tuning"]["3"][id.as_str()].clone());
        let records: Vec<Value> = e["records"].as_array().into_iter().flatten().map(|r| {
            wanted.extend(r["clips"].as_array().into_iter().flatten().filter_map(Value::as_u64));
            serde_json::json!({"weight": r["weight"], "probability": r["probability"], "mode": r["mode"], "locals": r["locals"], "values": r["values"], "clips": r["clips"]})
        }).collect();
        events.push(serde_json::json!({"id": e["id"], "name": e["name"], "queue_timeout": e["queue_timeout"], "priority": e["priority"],
            "conditions": e["conditions"], "flags": e["flags"], "probability": e["probability"], "flags2": e["flags2"], "fields": e["fields"], "records": records}));
    }
    let mut clips = Vec::new();
    for c in speech["clips"].as_array().ok_or("announcer.json has no clips")?.iter().filter(|c| c["id"].as_u64().is_some_and(|i| wanted.contains(&i))) {
        let stem = c["name"].as_str().map(|n| n.strip_suffix(".dat").unwrap_or(n)).ok_or("an announcer clip without a name")?;
        let folder = private.join("audio/speech/announcer").join(stem);
        let mut takes = Vec::new();
        for i in 0.. {
            let path = folder.join(format!("{i:02}.wav"));
            if !path.is_file() {
                break;
            }
            let (bytes, seconds) = speech_file(&path, size)?;
            let file = format!("ann_{stem}_{i:02}");
            files.push(File { path: format!("private/audio/speech/{file}.ima"), bytes });
            takes.push(serde_json::json!({"file": file, "seconds": seconds}));
        }
        if takes.is_empty() {
            return Err(format!("{}: no takes (run tools/prepare_cast_speech.py first)", folder.display()));
        }
        clips.push(serde_json::json!({"id": c["id"], "voice": c["voice"], "history": c["history"], "takes": takes}));
    }
    let models = &tuning["ped_models"];
    let voices: serde_json::Map<String, Value> = [35, 36].iter().map(|v| (v.to_string(), models[v.to_string()]["announcer_id"].clone())).collect();
    // A contest's rider: its row's look, the look's voice, that voice's announcer word.
    let profiles = json("living_world/skater_profiles.json")?;
    let mut pros = serde_json::Map::new();
    for contest in challenges["contests"].as_array().into_iter().flatten() {
        let teams = &contest["teams"];
        for row in [&contest["competitors"], &teams["competitors_regular"], &teams["competitors_goofy"]].into_iter().filter_map(Value::as_array).flatten() {
            let Some(row) = row["character"].as_str() else { continue };
            let look = profiles["ai_characters"][row]["look"].as_str().unwrap_or(row);
            let word = profiles["characters"][look]["voice"].as_u64().and_then(|v| models[v.to_string()]["announcer_pro"].as_u64());
            if let Some(word) = word.filter(|w| *w > 0) {
                pros.insert(row.to_owned(), word.into());
            }
        }
    }
    println!("announcer: {} events, {} clips, {} pros named", events.len(), clips.len(), pros.len());
    Ok(serde_json::json!({"events": events, "clips": clips, "tuning": tuned, "voices": voices, "pros": pros}))
}

/// The speaker table of the lines the pack holds: the NIS lines the exported challenges name are all Coach Frank's
/// (character 31 in the speech export, the `SkateCoach` speaker). Cast lines (ids under 5000) go to the main cast and
/// are not in the pack, so their speakers are not needed.
const SPEAKER_COACH: usize = 31;

/// `vita-bake speech ASSETS OUT`: `speech.pak`, the NIS speech lines the exported challenges name (their `Speech` /
/// `SpeechNoWait` presentation events with an id from 5000 on), as 24 kHz mono IMA ADPCM (low quality on purpose: the
/// export is 48 kHz PCM, 40 MB for these lines), and `private/audio/speech/index.json` with the speakers and each take's
/// seconds. ASSETS is the install's `assets` folder (`private/challenges.json`, `private/audio/speech/nis.json` and
/// the decoded takes in `private/audio/speech/nis/`).
pub fn bake_speech(assets: &Path, out: &Path) -> Result<(), String> {
    let started = std::time::Instant::now();
    let private = assets.join("private");
    let challenges: Value = serde_json::from_slice(&std::fs::read(private.join("challenges.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fn walk(v: &Value, out: &mut std::collections::BTreeSet<(String, u32)>) {
        match v {
            Value::Object(m) => {
                if matches!(m.get("type").and_then(Value::as_str), Some("Speech" | "SpeechNoWait")) {
                    let args = m.get("args").and_then(Value::as_array);
                    let speaker = args.and_then(|a| a.first()).and_then(Value::as_str);
                    let id = args.and_then(|a| a.get(1)).and_then(Value::as_str).and_then(|s| s.trim().parse::<u32>().ok());
                    if let (Some(s), Some(id)) = (speaker, id) {
                        out.insert((s.to_owned(), id));
                    }
                }
                m.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut named = std::collections::BTreeSet::new();
    walk(&challenges, &mut named);
    let nis: Value = serde_json::from_slice(&std::fs::read(private.join("audio/speech/nis.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let takes = nis["lines"].as_array().ok_or("nis.json has no lines")?;
    let mut speakers = vec![String::new(); SPEAKER_COACH + 1];
    speakers[SPEAKER_COACH] = "SkateCoach".into();
    let (mut files, mut lines, mut pcm_bytes) = (Vec::new(), Vec::new(), 0usize);
    let mut missing = Vec::new();
    for (speaker, id) in named.iter().filter(|(s, id)| *id >= 5000 && s == "SkateCoach") {
        let found: Vec<&Value> = takes.iter().filter(|t| t["id"].as_u64() == Some(u64::from(*id)) && t["character"].as_u64() == Some(SPEAKER_COACH as u64)).collect();
        if found.is_empty() {
            missing.push(format!("{speaker} {id}"));
        }
        for t in found {
            let file = t["file"].as_str().ok_or("a take without a file")?;
            let path = private.join("audio/speech/nis").join(format!("{file}.wav"));
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let (rate, planar) = wav(&bytes).map_err(|e| format!("{file}: {e}"))?;
            pcm_bytes += bytes.len();
            // Mix to mono and halve the rate by averaging pairs (48 kHz to 24 kHz).
            let frames = planar[0].len();
            let mono: Vec<i16> = (0..frames).map(|i| (planar.iter().map(|c| i32::from(c[i])).sum::<i32>() / planar.len() as i32) as i16).collect();
            let (out_rate, samples): (u32, Vec<i16>) = if rate == 48_000 {
                (24_000, mono.chunks(2).map(|p| ((i32::from(p[0]) + i32::from(*p.get(1).unwrap_or(&p[0]))) / 2) as i16).collect())
            } else {
                (rate, mono)
            };
            let seconds = samples.len() as f32 / out_rate as f32;
            files.push(File { path: format!("private/audio/speech/{file}.ima"), bytes: skate_audio::adpcm::to_ima(out_rate, &[samples]) });
            lines.push(serde_json::json!({"character": SPEAKER_COACH, "id": id, "file": file, "seconds": seconds}));
        }
    }
    // The main cast's lines the exported challenges name by a cast id (under 5000) for follow the leader (308 behind /
    // 309 chatter / 310 pass): every voice's clip of the event, its takes at half rate. The Vita picks the clip by the
    // speaker's name (the first four letters of the clip's voice name) or the generic voice.
    let mut cast_lines = Vec::new();
    let mut cast_ids: std::collections::BTreeSet<u32> = named.iter().map(|(_, id)| *id).filter(|id| (308..=310).contains(id)).collect();
    // The 1-Up pros' lines (PlaySkaterSpeech 1201-1239), by voice: at most ONE_UP_TAKES takes a clip (card space).
    cast_ids.extend(ONE_UP_IDS);
    if !cast_ids.is_empty() {
        let maincast: Value = serde_json::from_slice(&std::fs::read(private.join("audio/speech/maincast.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        for clip in maincast["clips"].as_array().ok_or("maincast.json has no clips")? {
            let Some(event) = clip["event"].as_u64().map(|e| e as u32).filter(|e| cast_ids.contains(e)) else { continue };
            let name = clip["name"].as_str().ok_or("a clip without a name")?;
            let stem = name.strip_suffix(".dat").unwrap_or(name);
            let folder = private.join("audio/speech/maincast").join(stem);
            if !folder.is_dir() {
                missing.push(format!("cast clip {stem} (decode it first)"));
                continue;
            }
            let mut takes = Vec::new();
            let count = clip["takes"].as_array().map_or(0, Vec::len);
            let count = if ONE_UP_IDS.contains(&event) { count.min(ONE_UP_TAKES) } else { count };
            for i in 0..count {
                let path = folder.join(format!("{i:02}.wav"));
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let (rate, planar) = wav(&bytes).map_err(|e| format!("{stem}/{i}: {e}"))?;
                pcm_bytes += bytes.len();
                let frames = planar[0].len();
                let mono: Vec<i16> = (0..frames).map(|k| (planar.iter().map(|c| i32::from(c[k])).sum::<i32>() / planar.len() as i32) as i16).collect();
                let (out_rate, samples): (u32, Vec<i16>) = if rate >= 40_000 {
                    (rate / 2, mono.chunks(2).map(|p| ((i32::from(p[0]) + i32::from(*p.get(1).unwrap_or(&p[0]))) / 2) as i16).collect())
                } else {
                    (rate, mono)
                };
                let seconds = samples.len() as f32 / out_rate as f32;
                let file = format!("cast_{stem}_{i:02}");
                files.push(File { path: format!("private/audio/speech/{file}.ima"), bytes: skate_audio::adpcm::to_ima(out_rate, &[samples]) });
                takes.push(serde_json::json!({"file": file, "seconds": seconds}));
            }
            cast_lines.push(serde_json::json!({"id": event, "voice": clip["voice"], "voice_name": clip["voice_name"], "takes": takes}));
        }
    }
    // The cast speakers the rows name (Haslam, Dyrdek...): after the coach, so the presenter finds them by name; the Vita
    // reads a clip's voice from the name.
    for (speaker, id) in named.iter().filter(|(_, id)| cast_ids.contains(id)) {
        let _ = id;
        if !speakers.contains(speaker) {
            speakers.push(speaker.clone());
        }
    }
    let announcer = announcer(&private, &challenges, &mut files, &mut pcm_bytes)?;
    let index = serde_json::json!({"speakers": speakers, "lines": lines, "cast": cast_lines, "announcer": announcer});
    files.push(File { path: "private/audio/speech/index.json".into(), bytes: serde_json::to_vec(&index).map_err(|e| e.to_string())? });
    let pack = vita_pack::files::to_pack(&files);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let path = out.join("speech.pak");
    std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
    write_index(&path, &pack)?;
    println!(
        "{}: {:.1} MiB; {} takes of {} named lines ({:.1} MiB PCM16 in the export){} [{:.1} s]",
        path.display(),
        pack.len() as f64 / 1048576.0,
        lines.len(),
        named.iter().filter(|(s, id)| *id >= 5000 && s == "SkateCoach").count(),
        pcm_bytes as f64 / 1048576.0,
        if missing.is_empty() { String::new() } else { format!("; no take for {}", missing.join(", ")) },
        started.elapsed().as_secs_f32()
    );
    Ok(())
}
