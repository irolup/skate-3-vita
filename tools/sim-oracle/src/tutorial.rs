//! `sim-oracle tutorial --packs DIR <id> [TICKS]` (Phase 5 C8): one tutorial played through the director on the baked packs
//! (SkateSchool): the sign-up, the intro on the presenter, the start teleport, the callout and speech events, a scripted
//! ride, the end dialog (Continue is answered) and the result. `CAREER_PAK=<folder>` reads career.pak from another folder.
use skate_core::challenges::end_dialog::Action as Pick;
use skate_data::career_pack::{self, CareerIndex};
use skate_sim::challenges::director::{Director, Event, Records};
use skate_sim::challenges::ots::catalog;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The scripted pad of a tutorial at tick `k` since the start: pushes, then tricks in turn.
fn pad(id: &str, k: u32) -> skate_core::input::xbox::XboxState {
    let mut p = skate_core::input::xbox::XboxState::default();
    // A gesture: crouch (stick down) 12 ticks, then each angle 4 ticks.
    let flick = |p: &mut skate_core::input::xbox::XboxState, k: u32, gestures: &[&[f32]]| {
        let c = k % 120;
        let g = gestures[(k / 120) as usize % gestures.len()];
        if c < 12 {
            p.right = [0, -32767];
        } else if let Some(&a) = g.get(((c - 12) / 4) as usize) {
            let a = a.to_radians();
            p.right = [(a.cos() * 32767.0) as i16, (a.sin() * 32767.0) as i16];
        }
    };
    if k < 60 {
        if k % 30 < 14 {
            p.buttons = 0x1000;
        }
        return p;
    }
    match id {
        "tut_sksc_06" => flick(&mut p, k - 60, &[&[350.0], &[335.0], &[320.0, 350.0], &[290.0, 340.0, 0.0], &[10.0], &[0.0, 0.0], &[225.0, 180.0], &[135.0], &[45.0], &[200.0]]),
        "tut_sksc_08" | "tut_sksc_09" => {
            // A tail manual, a nose manual, then tricks.
            match (k - 60) % 900 {
                0..=250 => p.right = [0, -22000],
                251..=500 => p.right = [0, 22000],
                _ => flick(&mut p, k - 60, &[&[135.0], &[45.0], &[90.0]]),
            }
        }
        _ => flick(&mut p, k - 60, &[&[90.0], &[135.0], &[45.0]]),
    }
    if (k / 60) % 2 == 0 && k % 30 < 12 {
        p.buttons |= 0x1000;
    }
    p
}

pub fn run(packs: &Path, id: &str, ticks: u32) -> Result<bool, String> {
    let career_dir = std::env::var_os("CAREER_PAK").map(std::path::PathBuf::from).unwrap_or_else(|| packs.to_path_buf());
    let pack = std::fs::read(career_dir.join("career.pak")).map_err(|e| format!("{}/career.pak: {e}", career_dir.display()))?;
    let files: Arc<HashMap<String, Arc<[u8]>>> = Arc::new(vita_pack::files::from_pack(&pack)?.into_iter().collect());
    drop(pack);
    let get = |p: &str| files.get(p).cloned().ok_or_else(|| format!("{p} not in career.pak"));
    let index = CareerIndex::decode(&get(career_pack::INDEX)?)?;
    let entry = index.find(id).ok_or_else(|| format!("{id}: not in the career index"))?;
    let map = index.str(entry.map).to_owned();
    let groups = career_pack::decode_trick_groups(&get(career_pack::TRICK_GROUPS)?)?;
    let reader = files.clone();
    let listings = catalog(&index, &map, &|p| reader.get(p).map(|b| b.to_vec()));
    println!("TUTORIAL {id} on {map}: {} listings, {} trick groups", listings.len(), groups.len());
    let world = crate::challenge::world_pack(packs, &map)?;
    let root = crate::mount_packs(packs)?;
    let sim = crate::challenge::open_world(&world)?;
    let mut session = skate_sim::live::Session::load_map(Path::new(&root), "normal", Some(sim))?;
    session.set_camera_type(1);
    let reader = files.clone();
    let mut director = Director::new(listings, Box::new(move |p| reader.get(p).map(|b| b.to_vec())), Arc::new(groups));
    director.set_records(Records::default());
    director.set_tick_seconds(session.period().as_secs_f32());
    // SPEECH_PAK=<folder with speech.pak>: the lines' index, so the Speech events find their takes.
    if let Some(dir) = std::env::var_os("SPEECH_PAK") {
        let pack = std::fs::read(Path::new(&dir).join("speech.pak")).map_err(|e| e.to_string())?;
        let speech: HashMap<String, Arc<[u8]>> = vita_pack::files::from_pack(&pack)?.into_iter().collect();
        let json: serde_json::Value = serde_json::from_slice(&speech["private/audio/speech/index.json"]).map_err(|e| e.to_string())?;
        let speakers = json["speakers"].as_array().unwrap().iter().map(|s| s.as_str().unwrap_or("").to_owned()).collect();
        let mut lines: std::collections::BTreeMap<(u32, u32), Vec<skate_sim::challenges::presenter::Take>> = Default::default();
        for l in json["lines"].as_array().unwrap() {
            lines.entry((l["character"].as_u64().unwrap() as u32, l["id"].as_u64().unwrap() as u32)).or_default()
                .push(skate_sim::challenges::presenter::Take { file: l["file"].as_str().unwrap().into(), seconds: l["seconds"].as_f64().unwrap() as f32 });
        }
        *director.presenter().speech.lock().unwrap() = skate_sim::challenges::presenter::SpeechLines::from_index(speakers, lines);
    }
    session.set_director(Some(director));
    let mut result = None;
    let (mut step_ms, mut worst) = (0.0f64, 0.0f64);
    let mut started_at = None;
    // TUTORIAL_GATES=1 (C11): the skater is moved through the tutorial's gates one after another, in name order.
    let mut gates: Vec<(String, [f32; 3])> = if std::env::var_os("TUTORIAL_GATES").is_some() {
        let row = skate_data::career_rows::ChallengeFile::decode(&get(&career_pack::row_path(id))?)?;
        row.volumes().into_iter().filter(|v| v.name.contains("_gate_")).map(|v| (v.name.clone(), v.center)).collect()
    } else {
        Vec::new()
    };
    gates.reverse();
    for t in 0..ticks {
        if started_at.is_some_and(|s| t > s + 600 && (t - s) % 90 == 0) {
            if let Some((name, c)) = gates.pop() {
                println!("TUTORIAL tick {t}: moved to {name}");
                session.teleport([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [c[0], c[1] - 0.8, c[2], 1.0]])?;
            }
        }
        let running = session.director_mut().and_then(|d| d.running().map(str::to_owned)).is_some();
        if t == 20 {
            session.director_mut().unwrap().sign_up(id);
        }
        let k = started_at.map_or(0, |s: u32| t - s);
        let p = if running && started_at.is_some() { pad(id, k) } else { Default::default() };
        let began = std::time::Instant::now();
        let report = session.step(p);
        let ms = began.elapsed().as_secs_f64() * 1000.0;
        step_ms += ms;
        worst = worst.max(ms);
        if let Some(e) = report.error {
            println!("TUTORIAL tick {t}: {e}");
            return Ok(false);
        }
        for b in &session.challenge_facts().banked {
            println!("TUTORIAL tick {t}: banked {} (wiped out {})", b.score, b.wiped_out);
        }
        if let Some(trick) = &report.new_trick {
            println!("TUTORIAL tick {t}: trick {trick:?}");
        }
        let period = session.period().as_secs_f32();
        let d = session.director_mut().unwrap();
        d.set_tick_seconds(period);
        for e in d.take_events() {
            match e {
                Event::Started(_) => {
                    println!("TUTORIAL tick {t}: started");
                    started_at = Some(t);
                }
                Event::Finished { completion, reactivate, .. } => {
                    println!("TUTORIAL tick {t}: finished {completion:?} (reactivate {reactivate})");
                    result = Some(completion);
                }
                Event::EndDialog { .. } => {
                    println!("TUTORIAL tick {t}: end dialog (Continue)");
                    d.end_choice(Pick::Continue);
                }
                Event::Near(_) | Event::Timer(_) => {}
                Event::RaceRibbons(markers) => println!(
                    "TUTORIAL tick {t}: {} marker ribbons ({} hull shapes), rows {:?}", markers.len(),
                    markers.iter().filter(|m| m.key.starts_with("hull:")).count(),
                    markers.iter().filter(|m| !m.key.starts_with("hull:")).map(|m| m.key.as_str()).collect::<std::collections::BTreeSet<_>>(),
                ),
                other => println!("TUTORIAL tick {t}: {other:?}"),
            }
        }
        if result.is_some() {
            break;
        }
    }
    println!("TUTORIAL {id} done: {result:?}; step {:.3} ms a tick (worst {worst:.2})", step_ms / f64::from(ticks.max(1)));
    Ok(result.is_some())
}

/// `sim-oracle tutorial-facts --packs DIR <id>`: the same director and rows, no world: the tricks the tutorial asks for
/// arrive as the scoring runtime would announce them (`done`, one per 90 ticks, each in its own clean banked line). Proves
/// the chain of objectives, the callout / HUD events and the result for rows a scripted ride cannot do on the PC.
pub fn run_facts(packs: &Path, id: &str) -> Result<bool, String> {
    use skate_sim::challenges::{Banked, ChallengeFacts};
    let career_dir = std::env::var_os("CAREER_PAK").map(std::path::PathBuf::from).unwrap_or_else(|| packs.to_path_buf());
    let pack = std::fs::read(career_dir.join("career.pak")).map_err(|e| e.to_string())?;
    let files: Arc<HashMap<String, Arc<[u8]>>> = Arc::new(vita_pack::files::from_pack(&pack)?.into_iter().collect());
    let get = |p: &str| files.get(p).cloned().ok_or_else(|| format!("{p} not in career.pak"));
    let index = CareerIndex::decode(&get(career_pack::INDEX)?)?;
    let entry = index.find(id).ok_or_else(|| format!("{id}: not in the career index"))?;
    let map = index.str(entry.map).to_owned();
    let groups = career_pack::decode_trick_groups(&get(career_pack::TRICK_GROUPS)?)?;
    let reader = files.clone();
    let listings = catalog(&index, &map, &|p| reader.get(p).map(|b| b.to_vec()));
    let reader = files.clone();
    let mut d = Director::new(listings, Box::new(move |p| reader.get(p).map(|b| b.to_vec())), Arc::new(groups));
    d.set_records(Records::default());
    // The tricks each tutorial asks for, in the order its objectives chain.
    let script: &[&str] = match id {
        "tut_sksc_06" => &["popshuvit", "fspopshuvit", "kickflip", "heelflip", "nollie"],
        _ => return Err(format!("{id}: no facts script")),
    };
    let key = |n: &str| skate_data::attrib_hash::hash(n);
    d.sign_up(id);
    let mut result = None;
    let mut next = 0usize;
    let mut teleport_done = false;
    for t in 0..6000u32 {
        let mut f = ChallengeFacts { state_id: 100, tick: u64::from(t), points: [[0.0; 3]; 3], ..Default::default() };
        if teleport_done && t % 90 == 0 && next < script.len() {
            f.done = vec![key(script[next])];
            f.began = f.done.clone();
            f.banked = vec![Banked { score: 100, wiped_out: false, tricks: [0; 14], flipped: false }];
            println!("FACTS tick {t}: {}", script[next]);
            next += 1;
        }
        let a = d.step(&f);
        teleport_done |= a.teleport.is_some() || t > 40;
        for e in d.take_events() {
            match e {
                Event::Finished { completion, .. } => {
                    println!("FACTS tick {t}: finished {completion:?}");
                    result = Some(completion);
                }
                Event::EndDialog { .. } => {
                    println!("FACTS tick {t}: end dialog (Continue)");
                    d.end_choice(Pick::Continue);
                }
                Event::Near(_) | Event::Timer(_) | Event::Speech(_) => {}
                other => println!("FACTS tick {t}: {other:?}"),
            }
        }
        if result.is_some() {
            break;
        }
    }
    println!("FACTS {id} done: {result:?}");
    Ok(result.is_some())
}
