//! `sim-oracle objects --packs DIR <map>`: every challenge of a map that brings objects into the world (its mission
//! hulls' ramps, obstacles and scenery) started through the director, its objects counted where the hull puts them, then
//! abandoned and counted again. `CAREER_PAK` / `CATALOG_PAK=<folder>` read those packs from another folder.
use skate_data::career_pack::{self, CareerIndex};
use skate_data::career_rows::ChallengeFile;
use skate_sim::challenges::director::{Director, Event, Records};
use skate_sim::challenges::ots::catalog;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub fn run(packs: &Path, map: &str) -> Result<bool, String> {
    let dir = |var: &str| std::env::var_os(var).map(std::path::PathBuf::from).unwrap_or_else(|| packs.to_path_buf());
    let read = |path: std::path::PathBuf| std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
    let files: Arc<HashMap<String, Arc<[u8]>>> = Arc::new(vita_pack::files::from_pack(&read(dir("CAREER_PAK").join("career.pak"))?)?.into_iter().collect());
    let get = |p: &str| files.get(p).cloned().ok_or_else(|| format!("{p} not in career.pak"));
    let index = CareerIndex::decode(&get(career_pack::INDEX)?)?;
    let groups = career_pack::decode_trick_groups(&get(career_pack::TRICK_GROUPS)?)?;
    let reader = files.clone();
    let listings = catalog(&index, map, &|p| reader.get(p).map(|b| b.to_vec()));
    let starts: std::collections::HashMap<String, [[f32; 4]; 4]> = listings.iter().map(|l| (l.id.clone(), l.location)).collect();
    let mut rows = Vec::new();
    for l in &listings {
        let file = ChallengeFile::decode(&get(&career_pack::row_path(&l.id))?)?;
        // ORACLE_ONLY=<part of an id>: those challenges alone.
        // ORACLE_TRICKS=<ticks>: the score challenges (type 0 with a target) instead, tricked in from their starts.
        let wanted = if std::env::var_os("ORACLE_TRICKS").is_some() {
            matches!(&file.row, skate_data::career_rows::Row::Film(f) if f.activity_type == Some(0) && f.target_score.is_some())
        } else {
            file.objects.iter().any(|o| !o.is_empty())
        };
        if wanted && std::env::var("ORACLE_ONLY").map_or(true, |v| l.id.contains(&v)) {
            rows.push(file);
        }
    }
    println!("OBJECTS {map}: {} challenges with objects", rows.len());
    if rows.is_empty() {
        return Ok(true);
    }
    let world = crate::challenge::world_pack(packs, map)?;
    let root = crate::mount_packs(packs)?;
    for (path, data) in vita_pack::files::from_pack(&read(dir("CATALOG_PAK").join("catalog.pak"))?)? {
        skate_data::vfs::mount(Path::new(&root).join(path), data);
    }
    let sim = crate::challenge::open_world(&world)?;
    let mut session = skate_sim::live::Session::load_map(Path::new(&root), "normal", Some(sim))?;
    session.set_camera_type(1);
    let reader = files.clone();
    let mut director = Director::new(listings, Box::new(move |p| reader.get(p).map(|b| b.to_vec())), Arc::new(groups));
    director.set_records(Records::default());
    director.set_tick_seconds(session.period().as_secs_f32());
    session.set_director(Some(director));
    let mut good = true;
    let drawn = |s: &skate_sim::live::Session| s.dropper_frame().map_or(0, |f| f.items.len());
    if let Some(ticks) = std::env::var("ORACLE_TRICKS").ok().and_then(|v| v.parse().ok()) {
        for file in &rows {
            good &= tricks(&mut session, file, starts[&file.id], ticks);
        }
        return Ok(good);
    }
    for file in rows {
        let id = file.id.clone();
        session.director_mut().unwrap().sign_up(&id);
        let (mut started, mut why, mut worst, mut line) = (false, String::new(), 0.0f64, String::new());
        // ORACLE_TICKS=<n>: how long each run lasts before it is judged (do the objects stay where the hull puts them?).
        let ticks = std::env::var("ORACLE_TICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
        for _ in 0..ticks {
            let began = std::time::Instant::now();
            if let Some(e) = session.step(Default::default()).error {
                return Err(format!("{id}: {e}"));
            }
            worst = worst.max(began.elapsed().as_secs_f64() * 1000.0);
            for e in session.director_mut().unwrap().take_events() {
                match e {
                    Event::Started(_) => started = true,
                    Event::Failed { why: w, .. } => why = w,
                    Event::Finished { completion, .. } => why = format!("ended {completion:?}"),
                    Event::Log(l) if l.contains("film setup") => line = l,
                    Event::Log(l) if std::env::var_os("ORACLE_LOG").is_some() => println!("  {l}"),
                    _ => {}
                }
            }
        }
        let base = &file.objects[0];
        let (mut found, mut typed) = (0, Vec::new());
        for d in &base.dmos {
            let p = d.matrix[3];
            let (types, ground, _) = session.objects_below([p[0], p[1] + 6.0, p[2]]);
            found += usize::from(ground.is_some());
            let guid = d.guid;
            if let Some((_, at)) = session.challenge_facts().dmos.positions.iter().find(|(g, _)| *g == guid) {
                let off = ((at[0] - p[0]).powi(2) + (at[1] - p[1]).powi(2) + (at[2] - p[2]).powi(2)).sqrt();
                if off > 0.5 {
                    println!("  moved {id}: {} {off:.2} m from {p:.2?} to {at:.2?}", d.name);
                }
            }
            typed.extend(types);
        }
        let count = drawn(&session);
        let want = base.dmos.len() + base.scenery.len();
        let ok = started && count == want;
        println!("{} {id}: started {started} {why} drawn {count} of {want}, grounds {found}, types {typed:?}, worst tick {worst:.1} ms; {line}", if ok { "ok  " } else { "FAIL" });
        good &= ok;
        // ORACLE_LIPS=<part of an id>: the step from the ground onto each object, the player beside it (the ground is
        // streamed in around the player).
        if std::env::var("ORACLE_LIPS").is_ok_and(|v| id.contains(&v)) {
            for d in &base.dmos {
                let (p, m) = (d.matrix[3], d.matrix[0]);
                let l = m[0].hypot(m[2]).max(1e-6);
                let _ = session.teleport([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [p[0] + m[0] / l * 8.0, p[1] + 1.0, p[2] + m[2] / l * 8.0, 1.0]]);
                for _ in 0..12 {
                    session.step(Default::default());
                }
                let at = session.challenge_facts().dmos.positions.iter().find(|(g, _)| *g == d.guid).map_or([p[0], p[1], p[2]], |(_, at)| *at);
                for (dir, step, rise, ground, r) in session.object_lips(at, [m[0] / l, m[2] / l]) {
                    println!("  lip {id} {} up {:.3} dir {dir:.2?} step {:.1} cm, next 10 cm rise {:.1} cm, ground {ground:.3}, at {r:.2?}, placed y {:.3} now {:.3}", d.name, d.matrix[1][1], step * 100.0, rise * 100.0, p[1], at[1]);
                    // ORACLE_ROLL=auto: onto it from each side that starts low and climbs.
                    if std::env::var("ORACLE_ROLL").is_ok_and(|v| v == "auto") && step < 0.04 && (0.004..0.07).contains(&rise) {
                        // ORACLE_PHASES=<n>: from n distances a centimetre apart (the board moves 10 cm a tick at speed).
                        for k in 0..std::env::var("ORACLE_PHASES").ok().and_then(|v| v.parse().ok()).unwrap_or(1) {
                            let far = 7.0 + k as f32 * 0.0107;
                            let lost = roll_at(&mut session, [r[0] + dir[0] * far, ground + 0.1, r[1] + dir[1] * far, (-dir[0]).atan2(-dir[1]).to_degrees()], r);
                            println!("  rolled {id} {} dir {dir:.2?}: {lost}; it stands at {:.3?}", d.name, session.challenge_facts().dmos.positions.iter().find(|(g, _)| *g == d.guid).map(|p| p.1));
                        }
                    }
                }
            }
        }
        if let Ok(line) = std::env::var("ORACLE_ROLL") {
            if line != "auto" {
                roll(&mut session, &line);
            }
        }
        if std::env::var("ORACLE_RIDE").is_ok_and(|v| v == id) {
            ride(&mut session, &file);
        }
        session.director_mut().unwrap().abandon();
        for _ in 0..10 {
            session.step(Default::default());
        }
        let left = drawn(&session);
        if left != 0 || session.director_mut().unwrap().running().is_some() {
            println!("FAIL {id}: {left} objects left after it, running {:?}", session.director_mut().unwrap().running());
            good = false;
        }
        session.director_mut().unwrap().take_events();
    }
    Ok(good)
}

/// Rolls from `from` (x, y, z, heading) over the lip at `lip`: the speed before it, the biggest loss within a metre of
/// it, how far past it the board got and how high.
fn roll_at(session: &mut skate_sim::live::Session, from: [f32; 4], lip: [f32; 2]) -> String {
    let (sin, cos) = from[3].to_radians().sin_cos();
    let _ = session.teleport([[cos, 0.0, -sin, 0.0], [0.0, 1.0, 0.0, 0.0], [sin, 0.0, cos, 0.0], [from[0], from[1], from[2], 1.0]]);
    let dt = session.period().as_secs_f32();
    let (mut last, mut speed, mut before, mut loss, mut past, mut high) = (session.deck_position(), 0.0f32, 0.0f32, 0.0f32, f32::MIN, f32::MIN);
    for t in 0..330u32 {
        let mut pad = skate_core::input::xbox::XboxState::default();
        if t > 20 && t % 40 < 14 {
            pad.buttons = 0x1000;
        }
        session.step(pad);
        let p = session.deck_position();
        let now = ((p[0] - last[0]).powi(2) + (p[1] - last[1]).powi(2) + (p[2] - last[2]).powi(2)).sqrt() / dt;
        let along = (p[0] - lip[0]) * sin + (p[2] - lip[1]) * cos;
        if t > 5 && along < -0.6 {
            before = now;
        }
        if (-0.6..0.6).contains(&along) {
            loss = loss.max(speed - now);
        }
        if past < along && along < 12.0 {
            past = along;
            high = high.max(p[1] - from[1]);
        }
        (last, speed) = (p, now);
    }
    let verdict = if past < -0.6 { "not reached" } else if past < 0.8 || loss > 1.0 { "STOPPED" } else { "over" };
    format!("{verdict}: speed {before:.1}, biggest loss {loss:.2} m/s, {past:.1} m past the lip, {high:.2} m up")
}

/// `ORACLE_ROLL=x,y,z,heading degrees,pushes[,ticks]`: rolls straight ahead from there and prints every tick near an object
/// (the deck, its speed along the ground, its height rate, the state, the objects), then the biggest loss of speed in
/// a tick: does the board roll onto a ramp?
fn roll(session: &mut skate_sim::live::Session, line: &str) {
    let v: Vec<f32> = line.split(',').filter_map(|x| x.parse().ok()).collect();
    let (sin, cos) = v[3].to_radians().sin_cos();
    let start = [[cos, 0.0, -sin, 0.0], [0.0, 1.0, 0.0, 0.0], [sin, 0.0, cos, 0.0], [v[0], v[1], v[2], 1.0]];
    let _ = session.teleport(start);
    // ORACLE_PROFILE=<from,to metres>: the ground and prop heights along the line every 2 cm.
    if let Ok(range) = std::env::var("ORACLE_PROFILE") {
        let r: Vec<f32> = range.split(',').filter_map(|x| x.parse().ok()).collect();
        for _ in 0..12 {
            session.step(Default::default());
        }
        let mut d = r[0];
        while d < r[1] {
            println!("  profile {d:.2}: {:.3?}", session.ground_heights(v[0] + sin * d, v[2] + cos * d, v[1] + 1.5));
            d += 0.02;
        }
    }
    let (mut last, mut speed, mut worst) = ([v[0], v[1], v[2]], 0.0f32, (0.0f32, 0u32));
    let dt = session.period().as_secs_f32();
    for t in 0..v.get(5).map_or(400, |t| *t as u32) {
        let mut pad = skate_core::input::xbox::XboxState::default();
        if t > 30 && t < 30 + 40 * v[4] as u32 && t % 40 < 14 {
            pad.buttons = 0x1000;
        }
        session.step(pad);
        let p = session.deck_position();
        let now = ((p[0] - last[0]).powi(2) + (p[2] - last[2]).powi(2)).sqrt() / dt;
        let near = session.challenge_facts().dmos.positions.iter().map(|(_, o)| (o[0] - p[0]).hypot(o[2] - p[2])).fold(f32::MAX, f32::min);
        if t > 40 && near < 6.0 && now - speed < worst.0 {
            worst = (now - speed, t);
        }
        if near < 2.0 || t % 40 == 0 {
            println!("  roll {t}: {p:.3?} speed {now:.2} rise {:.2} near {near:.2} state {} objects {:.3?}", (p[1] - last[1]) / dt, session.challenge_facts().state_id, session.challenge_facts().dmos.positions.iter().map(|(_, o)| *o).collect::<Vec<_>>());
        }
        (last, speed) = (p, now);
    }
    println!("  roll: biggest loss {:.2} m/s at tick {}, ends {last:.2?}", worst.0, worst.1);
}

/// `ORACLE_TRICKS=<ticks>`: signs up, waits for the run, then pushes, ollies and flips from the start (put back there every
/// ten seconds). Every clean line banked inside the volume must raise the challenge's score.
fn tricks(session: &mut skate_sim::live::Session, file: &ChallengeFile, mut start: [[f32; 4]; 4], ticks: u32) -> bool {
    session.director_mut().unwrap().sign_up(&file.id);
    let (mut from, mut banked, mut scores) = (None, Vec::new(), Vec::new());
    // A start outside the scoring volume (the player has to ride there): the nearest place 2 m inside it instead.
    let skate_data::career_rows::Row::Film(f) = &file.row else { return false };
    let holds = |v: &skate_data::career_rows::Volume, p: [f32; 3]| {
        let d: Vec<f32> = (0..3).map(|i| p[i] + if i == 1 { 1.0 } else { 0.0 } - v.center[i]).collect();
        (0..3).all(|i| (0..3).map(|j| d[j] * v.axes[i][j]).sum::<f32>().abs() <= v.half_extents[i])
    };
    let volumes = &f.base.objective_volumes;
    let inside = |p: [f32; 3]| volumes.iter().any(|v| holds(v, p));
    let mut moved = None;
    if let Some(v) = volumes.first().filter(|_| !inside([start[3][0], start[3][1], start[3][2]])) {
        let d: [f32; 3] = std::array::from_fn(|i| start[3][i] - v.center[i]);
        let mut at = v.center;
        for i in 0..3 {
            let half = (v.half_extents[i] - 2.0).max(0.0);
            let along = (0..3).map(|j| d[j] * v.axes[i][j]).sum::<f32>().clamp(-half, half);
            (0..3).for_each(|j| at[j] += along * v.axes[i][j]);
        }
        moved = Some(at);
    }
    for t in 0..ticks + 2000 {
        let mut pad = skate_core::input::xbox::XboxState::default();
        if let Some(k) = from.map(|f| t - f) {
            if k >= ticks {
                break;
            }
            let k = k % 600;
            if let (0, Some(c)) = (k, moved.take()) {
                println!("     {}: starts at {:.0?}, outside its volume; tricks from {c:.0?}", file.id, &start[3][..3]);
                start[3] = [c[0], c[1], c[2], 1.0];
            }
            if k == 0 {
                let _ = session.teleport_ex(start, true);
            } else if (20..60).contains(&k) && k % 20 < 12 {
                pad.buttons = 0x1000;
            } else if k >= 80 {
                match (k - 80) % 90 {
                    0..20 => pad.right = [0, -32767],
                    20..24 => {
                        let r = [90.0f32, 135.0, 45.0][((k - 80) / 90 % 3) as usize].to_radians();
                        pad.right = [(r.cos() * 32767.0) as i16, (r.sin() * 32767.0) as i16];
                    }
                    _ => {}
                }
            }
        }
        if let Some(e) = session.step(pad).error {
            println!("FAIL {}: {e}", file.id);
            return false;
        }
        if from.is_some() {
            banked.extend(session.challenge_facts().banked.iter().filter(|b| !b.wiped_out).map(|b| (b.score, inside(session.challenge_facts().points[0]))));
        }
        for e in session.director_mut().unwrap().take_events() {
            let text = format!("{e:?}");
            if text.contains(" run: objectives") {
                from = Some(t + 1);
            }
            if let Some(i) = text.find(" accumulated ") {
                scores.push(text[i + 13..].trim_end_matches(['"', ')', ']']).to_owned());
            }
        }
    }
    session.director_mut().unwrap().abandon();
    for _ in 0..10 {
        session.step(Default::default());
    }
    session.director_mut().unwrap().take_events();
    let good = !scores.is_empty();
    println!("{} {}: {} clean lines, {} ended inside, counted {}; (score, inside) {banked:?}; {scores:?}", if good { "ok  " } else { "NONE" }, file.id, banked.len(),
        banked.iter().filter(|b| b.1).count(), scores.len());
    good
}

/// `ORACLE_RIDE=<challenge>`: from its sign-up spot straight ahead with pushes, an ollie at a different distance each
/// time; prints what the finished airs did with the objects and what the run answered.
fn ride(session: &mut skate_sim::live::Session, file: &ChallengeFile) {
    let Some((mut start, _)) = file.start() else { return println!("ride: no start") };
    // ORACLE_FROM=x,y,z,heading degrees: another start; ORACLE_AT=<metres,...>: where the ollies come.
    if let Ok(v) = std::env::var("ORACLE_FROM") {
        let v: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        let (sin, cos) = v[3].to_radians().sin_cos();
        start = [[cos, 0.0, -sin, 0.0], [0.0, 1.0, 0.0, 0.0], [sin, 0.0, cos, 0.0], [v[0], v[1], v[2], 1.0]];
    }
    let ats: Vec<u32> = std::env::var("ORACLE_AT").map_or_else(|_| (60..130).step_by(5).collect(), |v| v.split(',').filter_map(|x| x.parse().ok()).collect());
    for at in ats {
        let _ = session.teleport(start);
        let (mut flick, mut high, mut airs) = (None, 0.0f32, 0);
        for t in 0..1100u32 {
            let p = session.challenge_facts().points[0];
            let gone = ((p[0] - start[3][0]).powi(2) + (p[2] - start[3][2]).powi(2)).sqrt();
            let mut pad = skate_core::input::xbox::XboxState::default();
            if t > 30 && gone < (at as f32 - 12.0).max(at as f32 * 0.6) && t % 40 < 14 {
                pad.buttons = 0x1000;
            }
            if gone >= (at as f32 - 8.0).max(at as f32 * 0.65) && flick.is_none() {
                pad.right = [0, -32767];
                if gone >= at as f32 {
                    flick = Some(t);
                }
            }
            if (200..=202).contains(&session.challenge_facts().state_id) && std::env::var_os("ORACLE_AIR").is_some() {
                let deck = session.deck_position();
                let running = session.director_mut().unwrap().running().is_some();
                println!("  air {at}: tick {t} {p:.2?} deck {deck:.2?} state {} running {:?} over {:?} below {:?}", session.challenge_facts().state_id, running, session.challenge_facts().dmos.over, session.objects_below(deck));
            }
            if flick.is_some_and(|f| t < f + 4) {
                pad.right = [0, 32767];
            }
            session.step(pad);
            high = high.max(p[1]);
            if t % 20 == 0 && std::env::var_os("ORACLE_PATH").is_some() {
                println!("  path {at}: tick {t} {p:.1?} state {} objects {:.2?}", session.challenge_facts().state_id, session.challenge_facts().dmos.positions);
            }
            let facts = session.challenge_facts();
            if !facts.dmos.last_air.is_empty() {
                airs += 1;
                if airs < 4 {
                    println!("  ride {at}: tick {t} at {p:.1?} ({gone:.0} m): {:?}", facts.dmos.last_air);
                }
            }
            for e in session.director_mut().unwrap().take_events() {
                let text = format!("{e:?}");
                if text.contains("Objective") || text.contains("Finished") || text.contains("complete") {
                    println!("  ride {at}: tick {t} at {p:.1?}: {}", &text[..text.len().min(300)]);
                }
            }
        }
        println!("  ride {at}: ends at {:.1?}", session.challenge_facts().points[0]);
    }
}
