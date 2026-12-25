//! `sim-oracle race --packs DIR <id> [TICKS]` (Phase 5 C9): one race played through the director on the baked packs, the
//! player idle at its start slot: the sign-up, the setup, the countdown, the racers on their lines, the finish order, the
//! results table and the result. `CAREER_PAK=<folder>` reads career.pak from another folder.
use skate_core::challenges::end_dialog::Action as Pick;
use skate_core::challenges::race_run::Command;
use skate_data::career_pack::{self, CareerIndex};
use skate_sim::challenges::director::{Director, Event, Records};
use skate_sim::challenges::ots::catalog;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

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
    let world = crate::challenge::world_pack(packs, &map)?;
    let root = crate::mount_packs(packs)?;
    // The living world's data (NPC skaters, their lines and looks, traffic, peds).
    let living = std::fs::read(packs.join("living.pak")).map_err(|e| format!("living.pak: {e}"))?;
    for (path, data) in vita_pack::files::from_pack(&living)? {
        skate_data::vfs::mount(Path::new(&root).join(path), data);
    }
    drop(living);
    let sim = crate::challenge::open_world(&world)?;
    let mut session = skate_sim::live::Session::load_map(Path::new(&root), "normal", Some(sim))?;
    session.set_camera_type(1);
    let mut settings = skate_sim::LivingWorldSettings::default();
    settings.vehicles = skate_sim::KindSetting { enabled: true, density: 0.2 };
    settings.pedestrians = skate_sim::KindSetting { enabled: true, density: 0.25 };
    settings.skaters.enabled = true;
    if !session.start_living_world(settings) {
        return Err("the living world did not start".into());
    }
    let reader = files.clone();
    let mut director = Director::new(listings, Box::new(move |p| reader.get(p).map(|b| b.to_vec())), Arc::new(groups));
    // ORACLE_TEAM=<names, comma-separated>: the player's teammates (default two, as a career past its first lots has).
    let teammates = std::env::var("ORACLE_TEAM").unwrap_or_else(|_| "Mate One,Mate Two".into());
    let teammates = teammates.split(',').filter(|n| !n.is_empty()).map(str::to_owned).collect();
    director.set_records(Records { team: skate_sim::challenges::teams::TeamFacts { name: "Oracle".into(), logo: Some("logo_mongo".into()), teammates }, ..Records::default() });
    director.set_tick_seconds(session.period().as_secs_f32());
    director.set_race_cast(session.skater_characters(), "Player");
    session.set_director(Some(director));
    let (mut step_ms, mut worst) = (0.0f64, 0.0f64);
    let mut result = None;
    let mut started = false;
    let mut last_pinned = false;
    for t in 0..ticks {
        if t == 20 {
            session.director_mut().unwrap().sign_up(id);
        }
        let began = std::time::Instant::now();
        let report = session.step(Default::default());
        let pinned_now = session.player_pinned();
        if pinned_now != last_pinned {
            println!("RACE tick {t}: player pinned {pinned_now}");
            last_pinned = pinned_now;
        }
        let ms = began.elapsed().as_secs_f64() * 1000.0;
        step_ms += ms;
        worst = worst.max(ms);
        if ms > 4.0 {
            println!("RACE tick {t}: slow {ms:.2} ms");
        }
        if let Some(e) = report.error {
            println!("RACE tick {t}: {e}");
            return Ok(false);
        }
        let period = session.period().as_secs_f32();
        let d = session.director_mut().unwrap();
        d.set_tick_seconds(period);
        for e in d.take_events() {
            match e {
                Event::Started(_) => {
                    println!("RACE tick {t}: started");
                    started = true;
                }
                Event::Finished { completion, .. } => {
                    println!("RACE tick {t}: finished {completion:?}");
                    result = Some(completion);
                }
                Event::RaceResults { view, passed, killed, teams, .. } => {
                    if let Some(v) = teams {
                        println!("RACE tick {t}: teams {v:?}");
                    }
                    println!("RACE tick {t}: results passed={passed} killed={killed} {} rows, self rank {}", view.rows.len(), view.self_rank());
                    d.end_choice(Pick::Continue);
                }
                Event::RaceHud { commands, place } => {
                    for c in commands {
                        if matches!(c, Command::RacePassTimerUpdate) {
                            continue;
                        }
                        println!("RACE tick {t}: hud {c:?} place {place:?}");
                    }
                }
                Event::RaceCountdown(Some(s)) if t % 30 == 0 || s == 0 => println!("RACE tick {t}: countdown {s}"),
                Event::RaceLeaderboard(rows) if t % 120 == 0 => println!("RACE tick {t}: leaderboard {rows:?}"),
                Event::TeamBanner(b) => println!("RACE tick {t}: team banner {b:?}"),
                Event::Log(l) => println!("RACE tick {t}: {l}"),
                Event::RaceRibbons(r) => println!("RACE tick {t}: ribbons {} ({:?})", r.len(), r.first().map(|g| (&g.key, &g.colour, g.half))),
                Event::RaceGateIcons(i) => println!("RACE tick {t}: gate icons {}", i.len()),
                Event::Failed { why, .. } => println!("RACE tick {t}: failed: {why}"),
                _ => {}
            }
        }
        if result.is_some() {
            break;
        }
    }
    println!("RACE {id} done: {result:?} started={started}; step {:.3} ms a tick (worst {worst:.2})", step_ms / f64::from(ticks.max(1)));
    Ok(result.is_some())
}
