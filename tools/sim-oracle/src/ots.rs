//! `sim-oracle ots` (Phase 5 C7): one own the spot played through the director from the baked packs: the map's listings,
//! discovery, the sign-up, the run, a scripted line through the spot, and the result. Layer 2 of C7's proof.
//!
//! `sim-oracle ots --packs DIR <id> [TICKS] [kill]`: DIR as for `challenge`. The script signs up, waits for the start, puts
//! the skater at the spot's far edge on the board and rides through it doing tricks; `kill` repeats lines until the
//! killed it target is met (or the ticks run out).
use skate_data::career_pack::{self, CareerIndex};
use skate_data::career_rows::{ChallengeFile, Row};
use skate_sim::challenges::director::{Director, Event, Records};
use skate_sim::challenges::ots::catalog;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub fn run(packs: &Path, id: &str, ticks: u32, kill: bool) -> Result<bool, String> {
    let career_dir = std::env::var_os("CAREER_PAK").map(std::path::PathBuf::from).unwrap_or_else(|| packs.to_path_buf());
    let pack = std::fs::read(career_dir.join("career.pak")).map_err(|e| format!("{}/career.pak: {e}", career_dir.display()))?;
    let files: Arc<HashMap<String, Arc<[u8]>>> = Arc::new(vita_pack::files::from_pack(&pack)?.into_iter().collect());
    drop(pack);
    let get = |p: &str| files.get(p).cloned().ok_or_else(|| format!("{p} not in career.pak"));
    let index = CareerIndex::decode(&get(career_pack::INDEX)?)?;
    if id == "list" {
        for e in index.entries.iter().filter(|e| e.family == skate_data::career_pack::Family::OwnTheSpot) {
            let l = e.location.map_or([0.0; 3], |m| [m[3][0], m[3][1], m[3][2]]);
            println!("{} {} at ({:.0}, {:.0}, {:.0}) sign-up radius {:.0} m", index.str(e.id), index.str(e.map), l[0], l[1], l[2], e.sign_up_radius);
        }
        return Ok(true);
    }
    let entry = index.find(id).ok_or_else(|| format!("{id}: not in the career index"))?;
    let file = ChallengeFile::decode(&get(&career_pack::row_path(id))?)?;
    let mut file = file;
    // OTS_POINTS=<owned>,<killed>: the scripted line scores tens of points, not a thousand (ollies and flips; no combo
    // routes are scripted), so the proof scales the row's targets. The full targets run in the unit tests.
    if let Some(points) = std::env::var("OTS_POINTS").ok().and_then(|v| v.split_once(',').map(|(a, b)| (a.parse::<i32>(), b.parse::<i32>()))) {
        if let (Row::OwnTheSpot(o), (Ok(owned), Ok(killed))) = (&mut file.row, points) {
            o.owned_points = owned;
            o.killed_points = killed;
        }
    }
    let Row::OwnTheSpot(o) = &file.row else { return Err(format!("{id}: not an own the spot")) };
    let map = index.str(entry.map).to_owned();
    let reader = files.clone();
    let listings = catalog(&index, &map, &|p| reader.get(p).map(|b| b.to_vec()));
    for (n, v) in [("boundary", &o.boundary), ("scoring", &o.scoring), ("spot", &o.spot)] {
        println!("OTS {id} {n} {} centre ({:.0}, {:.0}, {:.0}) half extents ({:.1}, {:.1}, {:.1})", v.name, v.center[0], v.center[1], v.center[2], v.half_extents[0], v.half_extents[1], v.half_extents[2]);
    }
    println!("OTS {id} start ({:.0}, {:.0}, {:.0})", o.start.matrix[3][0], o.start.matrix[3][1], o.start.matrix[3][2]);
    println!("OTS {id} on {map}: {} spots on the map, owned {} killed {}", listings.len(), o.owned_points, o.killed_points);

    let world = crate::challenge::world_pack(packs, &map)?;
    let root = crate::mount_packs(packs)?;
    let sim = crate::challenge::open_world(&world)?;
    let mut session = skate_sim::live::Session::load_map(Path::new(&root), "normal", Some(sim))?;
    session.set_camera_type(1);
    let reader = files.clone();
    let row_path = career_pack::row_path(id);
    let row_bytes = file.encode()?;
    let mut director = Director::new(listings, Box::new(move |p| if p == row_path { Some(row_bytes.clone()) } else { reader.get(p).map(|b| b.to_vec()) }), Default::default());
    director.set_records(Records::default());
    session.set_director(Some(director));

    let spot = o.spot.center;
    let start = o.start.matrix;
    let mut finished = None;
    let mut results = Vec::new();
    let mut next_sign_up = 20u32;
    let mut placed_line = 0u32;
    let mut line_from = 0u32;
    let mut signed = false;
    let (mut step_ms, mut worst) = (0.0f64, 0.0f64);
    for t in 0..ticks {
        let mut pad = skate_core::input::xbox::XboxState::default();
        let running = session.director_mut().and_then(|d| d.running().map(str::to_owned)).is_some();
        if t == next_sign_up && !signed {
            signed = true;
            session.director_mut().unwrap().sign_up(id);
        }
        if running && line_from > 0 {
            // A line: push, then an ollie and flips, 40 ticks a trick.
            let k = t - line_from;
            if k < 60 {
                if (k % 30) < 14 {
                    pad.buttons = 0x1000;
                }
            } else {
                let c = (k - 60) % 90;
                if c < 20 {
                    pad.right = skate_core::input::xbox::XboxState::default().right;
                    pad.right = [0, -32767];
                } else if c < 24 {
                    let flick = if (k - 60) / 90 % 2 == 0 { 135.0f32 } else { 45.0 };
                    let r = flick.to_radians();
                    pad.right = [(r.cos() * 32767.0) as i16, (r.sin() * 32767.0) as i16];
                }
            }
        }
        let began = std::time::Instant::now();
        let report = session.step(pad);
        let ms = began.elapsed().as_secs_f64() * 1000.0;
        step_ms += ms;
        worst = worst.max(ms);
        if let Some(e) = report.error {
            println!("OTS tick {t}: {e}");
            return Ok(false);
        }
        for b in &session.challenge_facts().banked {
            println!("OTS tick {t}: banked {} (wiped out {})", b.score, b.wiped_out);
        }
        let events = session.director_mut().unwrap().take_events();
        for e in events {
            match &e {
                Event::Started(_) => println!("OTS tick {t}: started"),
                Event::Finished { completion, high_score, .. } => {
                    println!("OTS tick {t}: finished {completion:?} high score {high_score:?}");
                    finished = Some(*completion);
                    results.push(*completion);
                }
                Event::Timer(timer) => {
                    if timer.map_or(true, |t| t % 60 == 0) {
                        println!("OTS tick {t}: timer {timer:?}")
                    }
                }
                Event::Hud(c) => println!("OTS tick {t}: hud {c:?}"),
                other => println!("OTS tick {t}: {other:?}"),
            }
        }
        // The run's teleport has landed (a few ticks after the start): put the skater at the spot's far side on the board.
        if running && (placed_line == 0 && t > 40 || placed_line > 0 && t >= placed_line + 260) {
            // Facing the spot's centre from 14 m out (retail's start locator is not always on the approach).
            let (dx, dz) = (spot[0] - start[3][0], spot[2] - start[3][2]);
            let len = (dx * dx + dz * dz).sqrt().max(0.001);
            let (fx, fz) = (dx / len, dz / len);
            let m = [[fz, 0.0, -fx, 0.0], [0.0, 1.0, 0.0, 0.0], [fx, 0.0, fz, 0.0], [spot[0] - fx * 14.0, spot[1] + 0.5, spot[2] - fz * 14.0, 1.0]];
            let _ = session.teleport_ex(m, true);
            placed_line = t;
            line_from = t + 10;
        }
        if finished.take().is_some() {
            if kill && results.len() < 2 && results.last() == Some(&skate_core::challenges::Completion::Owned) {
                signed = false;
                placed_line = 0;
                line_from = 0;
                next_sign_up = t + 60;
            } else {
                finished = results.last().copied();
                break;
            }
        }
    }
    println!("OTS {id} done: results {results:?}; step {:.3} ms a tick (worst {worst:.2})", step_ms / f64::from(ticks.max(1)));
    Ok(finished.is_some())
}
