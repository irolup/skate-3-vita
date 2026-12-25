//! `sim-oracle challenge` (Phase 5 C4): one challenge's world from the baked packs, its row from `career.pak`, its
//! trigger volumes armed in the session's challenge slot, the player at its start, a scripted ride; prints every
//! volume event and the tick cost. Layer 2 of the plan's proof for C7 to C10 (the hosts will run here too).
//!
//! `sim-oracle challenge --packs DIR <id> [TICKS]`: DIR holds sim.pak, anim.pak, the world's district_ / map_ pack
//! and career.pak (`CAREER_PAK=<folder>` reads career.pak from another folder).
use skate_data::career_pack::{self, CareerIndex};
use skate_data::career_rows::ChallengeFile;
use skate_sim::challenges::ArmedVolume;
use std::collections::HashMap;
use std::path::Path;

/// The world pack for a map named in the index (lowercase): `district_<Map>.pak` or `map_<Map>.pak`, any case.
pub fn world_pack(dir: &Path, map: &str) -> Result<std::path::PathBuf, String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == format!("district_{map}.pak") || name == format!("map_{map}.pak") {
            return Ok(entry.path());
        }
    }
    Err(format!("no district_ or map_ pack for {map} in {}", dir.display()))
}

pub fn run(packs: &Path, id: &str, ticks: u32) -> Result<bool, String> {
    let career_dir = std::env::var_os("CAREER_PAK").map(std::path::PathBuf::from).unwrap_or_else(|| packs.to_path_buf());
    let pack = std::fs::read(career_dir.join("career.pak")).map_err(|e| format!("{}/career.pak: {e}", career_dir.display()))?;
    let files: HashMap<String, std::sync::Arc<[u8]>> = vita_pack::files::from_pack(&pack)?.into_iter().collect();
    drop(pack);
    let get = |p: &str| files.get(p).cloned().ok_or_else(|| format!("{p} not in career.pak"));
    let index = CareerIndex::decode(&get(career_pack::INDEX)?)?;
    let entry = index.find(id).ok_or_else(|| format!("{id}: not in the career index"))?;
    let file = ChallengeFile::decode(&get(&career_pack::row_path(id))?)?;
    let map = index.str(entry.map).to_owned();
    let (volumes, start) = (file.volumes(), file.start());
    println!("CHALLENGE {id}: {:?} on {map}, {} volumes, start {:?}", entry.family, volumes.len(), start.map(|s| s.0[3]));
    let names: HashMap<u64, String> = volumes.iter().map(|v| (v.id, v.name.clone())).collect();

    let root = crate::mount_packs(packs)?;
    let world = world_pack(packs, &map)?;
    let sim = open_world(&world)?;
    let mut session = skate_sim::live::Session::load_map(Path::new(&root), "normal", Some(sim))?;
    session.set_camera_type(1);
    session.arm_volumes(volumes.iter().map(|v| ArmedVolume::from_row(v)).collect());
    session.set_challenge_active(true);
    let mut events = 0;
    let (mut step_ms, mut step_max, mut slot_ms, mut slot_max) = (0.0f64, 0.0f64, 0.0f64, 0.0f32);
    let mut placed = start.is_none();
    for t in 0..ticks {
        if !placed && t >= 1 {
            let (m, on_board) = start.unwrap();
            placed = session.teleport_ex(m, on_board).is_ok();
        }
        let mut pad = skate_core::input::xbox::XboxState::default();
        // PIN_PROBE=1: the skater placed at the start, pinned and idle (a challenge's wait before GO): its speed each half second.
        let probe = std::env::var_os("PIN_PROBE").is_some();
        if probe {
            session.set_player_pinned(true);
            if t % 30 == 0 {
                let facts = session.challenge_facts();
                println!("PIN_PROBE tick {t}: speed {:.3} state {} at {:?}", facts.speed, facts.state_id, facts.points[0]);
            }
        }
        if t >= 120 && !probe {
            if (t - 120) % 40 < 18 {
                pad.buttons = 0x1000;
            }
            let a = (90.0f32 + 25.0 * (((t - 120) / 200) as f32).sin()).to_radians();
            pad.left = [(a.cos() * 32767.0) as i16, (a.sin() * 32767.0) as i16];
        }
        let started = std::time::Instant::now();
        let report = session.step(pad);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        if let Some(e) = report.error {
            println!("CHALLENGE tick {t}: {e}");
            return Ok(false);
        }
        step_ms += ms;
        step_max = step_max.max(ms);
        let (slot, worst) = session.take_challenge_cost();
        slot_ms += f64::from(slot);
        slot_max = slot_max.max(worst);
        let facts = session.challenge_facts();
        for e in &facts.volumes {
            events += 1;
            println!("CHALLENGE tick {t}: {} {:016x} {}", if e.entered { "enter" } else { "exit " }, e.volume, names.get(&e.volume).map_or("?", String::as_str));
        }
        for b in &facts.banked {
            println!("CHALLENGE tick {t}: banked {} (wiped out {})", b.score, b.wiped_out);
        }
    }
    let n = f64::from(ticks.max(1));
    println!(
        "CHALLENGE {id} done: {ticks} ticks, {events} volume events; step {:.3} ms a tick (worst {step_max:.2}), challenge slot {:.4} ms (worst {slot_max:.3})",
        step_ms / n,
        slot_ms / n
    );
    Ok(true)
}

/// The world's sim map from its pack (a district's collision streamed, or a park's map).
pub fn open_world(world: &Path) -> Result<skate_data::skate_map::SkateMap, String> {
    Ok(    if world.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("district_")) {
        let (district, source) = vita_pack::district::open(world)?;
        skate_sim::collision_window::configure(60.0, 8.0);
        skate_sim::collision_window::install_district(skate_sim::collision_window::DistrictCollision {
            clusters: district.clusters.clone(),
            source: std::sync::Arc::new(source),
            limits: district.limits,
        });
        district.sim
    } else {
        vita_pack::map::Map::from_pack(&std::fs::read(world).map_err(|e| e.to_string())?)?.sim_map()
    })
}
