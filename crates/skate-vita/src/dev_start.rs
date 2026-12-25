//! Unattended challenge runs (feature `dev-start`, Phase 5 C4): `ux0:data/SKATEVITA/dev-start.txt` lists steps, one
//! per line, run in order on the simulation thread; each logs a `CHALLENGE` line, so a device batch is checked with
//! `grep`. It replaces upstream's `SKATE_RACE` / `SKATE_CONTEST` / `SKATE_FTL` start variables.
//!
//! - `world <Name>`: change world (`packs::WORLDS` name) and wait until it is loaded;
//! - `challenge <id>`: read its row from `career.pak`, arm its volumes, start the facts, put the player at its start;
//! - `ride <seconds>`: a scripted pad (push and carve) for that long;
//! - `wait <seconds>`: the pad as usual (or neutral) for that long;
//! - `goto <id>`: the player teleported to a spot's or tutorial's location (its sign-up prompt shows; the pad is the player's);
//! - `signup <id>`: signs up to an own the spot of this world, as the poster's Start does (the director runs it);
//! - `abort`: the challenge's volumes disarmed, the facts stopped;
//! - `quit`: leave the game;
//! - `career open`: every challenge open (the "all challenges open" setting on);
//! - `career new` / `career skip`: a new career; the career's start chain done (upstream `skip_start`);
//! - `grant all`: every career reward's unlock granted (each reward kind);
//! - `result <id> owned|killed|abandoned`: a challenge result for the career, as a challenge host sends it;
//! - `complete <n>`: the first n challenges of `career.pak`'s index completed as owned;
//! - `hud ots|race|contest|ftl`: that family's challenge HUD components loaded and shown with demo values; `hud off`
//!   drops them; `hud timer <text>` and `hud countdown <n>` change what the loaded ones show;
//! - `screens load|unload|poster|end pass|end fail|off`: the challenge screens' movies loaded or dropped, the sign-up
//!   poster or the end dialog raised (A / B / X / Y answers: logged as `CHALLENGE_SCREENS ...`). The reward summary comes
//!   from `result <id> owned` once the screens are loaded.
//!
//! Lines starting with `#` and blank lines are skipped. The log line:
//! `CHALLENGE id=<id> step=<step> state=<started|running|aborted|...> tick_ms=<avg> max_ms=<worst> events=<n> heap=<KiB>`.
#[cfg(target_os = "vita")]
use crate::lab::Shared;
#[cfg(target_os = "vita")]
use skate_core::input::xbox::XboxState;
#[cfg(target_os = "vita")]
use skate_sim::live::Session;
#[cfg(target_os = "vita")]
use std::sync::Mutex;

pub const SCRIPT: &str = "ux0:data/SKATEVITA/dev-start.txt";

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_os = "vita"), allow(dead_code))]
enum Step {
    World(String),
    Challenge(String),
    Ride(u32),
    Wait(u32),
    Abort,
    /// `riders <n>`: at most n AI riders in the contests that start next (a test aid).
    Riders(usize),
    /// `ftlpeds <per mille>`: the pedestrians' share kept in follow the leader (a test aid; 500 = half).
    FtlPeds(u32),
    SignUp(String),
    Goto(String),
    Quit,
    Career(String),
    GrantAll,
    Result(String, skate_core::challenges::Completion),
    Complete(u32),
    Hud(HudCommand),
    Screens(String),
}

/// A `hud` step.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_os = "vita"), allow(dead_code))]
enum HudCommand {
    Family(skate_ui::hud_challenge::Family),
    Off,
    Timer(String),
    Countdown(i32),
}

#[cfg_attr(not(target_os = "vita"), allow(dead_code))]
fn parse(text: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, arg) = line.split_once(char::is_whitespace).map_or((line, ""), |(w, a)| (w, a.trim()));
        let seconds = || arg.parse::<f32>().ok().map(|s| (s * 60.0).round() as u32);
        let step = match word {
            "world" if !arg.is_empty() => Some(Step::World(arg.to_owned())),
            "challenge" if !arg.is_empty() => Some(Step::Challenge(arg.to_owned())),
            "ride" => seconds().map(Step::Ride),
            "wait" => seconds().map(Step::Wait),
            "abort" => Some(Step::Abort),
            "riders" => arg.parse().ok().map(Step::Riders),
            "ftlpeds" => arg.parse().ok().map(Step::FtlPeds),
            "goto" if !arg.is_empty() => Some(Step::Goto(arg.to_owned())),
            "signup" if !arg.is_empty() => Some(Step::SignUp(arg.to_owned())),
            "quit" => Some(Step::Quit),
            "career" if arg == "open" => Some(Step::Career("open".into())),
            "career" if matches!(arg, "new" | "skip") => Some(Step::Career(arg.to_owned())),
            "grant" if arg == "all" => Some(Step::GrantAll),
            "result" => arg.split_once(char::is_whitespace).and_then(|(id, c)| {
                use skate_core::challenges::Completion;
                let c = match c.trim() {
                    "owned" => Completion::Owned,
                    "killed" => Completion::Killed,
                    "abandoned" => Completion::Abandoned,
                    _ => return None,
                };
                Some(Step::Result(id.to_owned(), c))
            }),
            "complete" => arg.parse().ok().map(Step::Complete),
            "hud" => match arg {
                "off" => Some(Step::Hud(HudCommand::Off)),
                _ if skate_ui::hud_challenge::Family::from_name(arg).is_some() => {
                    skate_ui::hud_challenge::Family::from_name(arg).map(|f| Step::Hud(HudCommand::Family(f)))
                }
                _ => match arg.split_once(char::is_whitespace) {
                    Some(("timer", text)) => Some(Step::Hud(HudCommand::Timer(text.trim().to_owned()))),
                    Some(("countdown", n)) => n.trim().parse().ok().map(|n| Step::Hud(HudCommand::Countdown(n))),
                    _ => None,
                },
            },
            "screens" if matches!(arg, "load" | "unload" | "poster" | "end pass" | "end fail" | "off") => Some(Step::Screens(arg.to_owned())),
            _ => None,
        };
        match step {
            Some(s) => steps.push(s),
            None => println!("CHALLENGE dev-start line {}: not understood: {line}", n + 1),
        }
    }
    steps
}

#[cfg(target_os = "vita")]
struct Run {
    steps: Vec<Step>,
    at: usize,
    /// Ticks spent in the current step.
    ticks: u32,
    /// The running challenge's id and its volume events so far.
    challenge: Option<String>,
    events: usize,
    cost_sum: f64,
    cost_ticks: u32,
    cost_max: f32,
}

#[cfg(target_os = "vita")]
static RUN: Mutex<Option<Run>> = Mutex::new(None);

#[cfg(target_os = "vita")]
fn heap_kib() -> usize {
    (crate::alloc::large_blocks().0 + crate::alloc::small_blocks()) / 1024
}

#[cfg(target_os = "vita")]
fn log(run: &mut Run, step: &str, state: &str) {
    let avg = if run.cost_ticks > 0 { run.cost_sum / f64::from(run.cost_ticks) } else { 0.0 };
    println!(
        "CHALLENGE id={} step={step} state={state} tick_ms={avg:.4} max_ms={:.3} events={} heap={}",
        run.challenge.as_deref().unwrap_or("-"),
        run.cost_max,
        run.events,
        heap_kib()
    );
    (run.cost_sum, run.cost_ticks, run.cost_max) = (0.0, 0, 0.0);
}

/// The challenge's row from the mounted `career.pak`.
#[cfg(target_os = "vita")]
fn row(id: &str) -> Result<skate_data::career_rows::ChallengeFile, String> {
    let path = std::path::Path::new(crate::packs::ROOT).join(skate_data::career_pack::row_path(id));
    let bytes = skate_data::vfs::read(&path).map_err(|e| format!("{id}: {e} (is career.pak on the card?)"))?;
    skate_data::career_rows::ChallengeFile::decode(&bytes)
}

/// The first `n` challenge ids of the mounted `career.pak`'s index.
#[cfg(target_os = "vita")]
fn index_ids(n: usize) -> Vec<String> {
    let path = std::path::Path::new(crate::packs::ROOT).join(skate_data::career_pack::INDEX);
    match skate_data::vfs::read(&path).map_err(|e| e.to_string()).and_then(|b| skate_data::career_pack::CareerIndex::decode(&b)) {
        Ok(index) => index.entries.iter().take(n).map(|e| index.str(e.id).to_owned()).collect(),
        Err(e) => {
            println!("CHALLENGE dev-start: no career index ({e})");
            Vec::new()
        }
    }
}

/// One tick of the script: the pad to use instead of the player's (a `ride` step), else None.
#[cfg(target_os = "vita")]
pub fn tick(shared: &Mutex<Shared>, session: &mut Session) -> Option<XboxState> {
    let mut guard = RUN.lock().unwrap();
    let run = guard.get_or_insert_with(|| {
        let text = std::fs::read_to_string(SCRIPT).unwrap_or_default();
        let steps = parse(&text);
        println!("CHALLENGE dev-start: {} steps from {SCRIPT}", steps.len());
        Run { steps, at: 0, ticks: 0, challenge: None, events: 0, cost_sum: 0.0, cost_ticks: 0, cost_max: 0.0 }
    });
    // The running challenge's cost and events, every tick.
    if run.challenge.is_some() {
        let (last, worst) = session.take_challenge_cost();
        run.cost_sum += f64::from(last);
        run.cost_ticks += 1;
        run.cost_max = run.cost_max.max(worst);
        run.events += session.challenge_facts().volumes.len();
    }
    let step = run.steps.get(run.at)?.clone();
    run.ticks += 1;
    let mut done = false;
    let mut pad = None;
    match &step {
        Step::World(name) => {
            let Some(index) = crate::packs::WORLDS.iter().position(|w| w.eq_ignore_ascii_case(name)) else {
                println!("CHALLENGE dev-start: no world {name}");
                run.at += 1;
                run.ticks = 0;
                return None;
            };
            let mut s = shared.lock().unwrap();
            if run.ticks == 1 {
                s.world = index;
                s.reload = true;
            } else if s.world_loaded == index && !s.reload && run.ticks > 60 {
                drop(s);
                log(run, &format!("world:{name}"), "loaded");
                done = true;
            }
        }
        Step::Challenge(id) => match row(id) {
            Ok(file) => {
                session.arm_volumes(file.volumes().iter().map(|v| skate_sim::challenges::ArmedVolume::from_row(v)).collect());
                session.set_challenge_active(true);
                if let Some((matrix, on_board)) = file.start() {
                    if let Err(e) = session.teleport_ex(matrix, on_board) {
                        println!("CHALLENGE dev-start: {id} start: {e}");
                    }
                }
                run.challenge = Some(id.clone());
                run.events = 0;
                log(run, "challenge", "started");
                done = true;
            }
            Err(e) => {
                println!("CHALLENGE id={id} step=challenge state=failed error={e}");
                done = true;
            }
        },
        Step::Ride(ticks) | Step::Wait(ticks) => {
            if matches!(step, Step::Ride(_)) {
                let t = run.ticks;
                let mut p = XboxState::default();
                if t % 40 < 18 {
                    p.buttons = 0x1000;
                }
                let a = (90.0f32 + 25.0 * ((t / 200) as f32).sin()).to_radians();
                p.left = [(a.cos() * 32767.0) as i16, (a.sin() * 32767.0) as i16];
                pad = Some(p);
            }
            if run.ticks >= *ticks {
                log(run, if matches!(step, Step::Ride(_)) { "ride" } else { "wait" }, "running");
                done = true;
            }
        }
        Step::Abort => {
            session.arm_volumes(Vec::new());
            session.set_challenge_active(false);
            log(run, "abort", "aborted");
            run.challenge = None;
            done = true;
        }
        Step::Riders(n) => {
            skate_sim::challenges::contest::RIDERS_OVERRIDE.store(*n, std::sync::atomic::Ordering::Relaxed);
            log(run, &format!("riders:{n}"), "set");
            done = true;
        }
        Step::FtlPeds(n) => {
            skate_sim::FTL_PEDS_SHARE.store(*n, std::sync::atomic::Ordering::Relaxed);
            log(run, &format!("ftlpeds:{n}"), "set");
            done = true;
        }
        Step::Quit => {
            log(run, "quit", "quit");
            shared.lock().unwrap().quit = true;
            done = true;
        }
        Step::Career(command) => {
            shared.lock().unwrap().career_commands.push(match command.as_str() { "new" => "new", "open" => "open", _ => "skip" }.into());
            log(run, &format!("career:{command}"), "sent");
            done = true;
        }
        Step::GrantAll => {
            shared.lock().unwrap().career_commands.push("grant".into());
            log(run, "grant", "sent");
            done = true;
        }
        Step::Goto(id) => {
            let at = session.director_mut().and_then(|d| d.listings().iter().find(|l| &l.id == id).map(|l| l.location));
            match at {
                Some(m) => {
                    // The locator's translation, facing along its forward row.
                    let ok = session.teleport(m);
                    println!("CHALLENGE dev-start: goto {id} {:?} ok={}", m[3], ok.is_ok());
                }
                None => println!("CHALLENGE dev-start: goto {id}: not a spot of this world"),
            }
            done = true;
        }
        Step::SignUp(id) => {
            shared.lock().unwrap().challenge_request = Some(crate::challenge_flow::Request::SignUp(id.clone()));
            println!("CHALLENGE dev-start: signup {id}");
            done = true;
        }
        Step::Result(id, completion) => {
            shared.lock().unwrap().career_messages.push(skate_ui::career_host::CareerMessage::Result {
                challenge: id.clone(), completion: *completion, reactivate: false });
            println!("CHALLENGE id={id} step=result state={completion:?} heap={}", heap_kib());
            done = true;
        }
        Step::Hud(command) => {
            use skate_ui::hud_challenge::ChallengeHudState;
            let mut s = shared.lock().unwrap();
            match command {
                HudCommand::Family(f) => {
                    let components = f.components().to_vec();
                    let state = ChallengeHudState::demo(&components);
                    s.challenge_hud.set(components, state);
                }
                HudCommand::Off => s.challenge_hud.set(Vec::new(), ChallengeHudState::default()),
                HudCommand::Timer(text) => s.challenge_hud.publish(|st| st.timer_text = text.clone()),
                HudCommand::Countdown(n) => s.challenge_hud.publish(|st| st.countdown = *n),
            }
            drop(s);
            println!("CHALLENGE dev-start: hud {command:?} heap={}", heap_kib());
            done = true;
        }
        Step::Screens(command) => {
            shared.lock().unwrap().screen_commands.push(command.clone());
            println!("CHALLENGE dev-start: screens {command}");
            done = true;
        }
        Step::Complete(n) => {
            let ids = index_ids(*n as usize);
            let mut s = shared.lock().unwrap();
            for id in &ids {
                s.career_messages.push(skate_ui::career_host::CareerMessage::Result {
                    challenge: id.clone(), completion: skate_core::challenges::Completion::Owned, reactivate: false });
            }
            drop(s);
            println!("CHALLENGE dev-start: completed {} challenges as owned ({:?} ...)", ids.len(), ids.first());
            done = true;
        }
    }
    if done {
        run.at += 1;
        run.ticks = 0;
        if run.at == run.steps.len() {
            println!("CHALLENGE dev-start: done");
        }
    }
    pad
}

/// `screens unload` was asked and has not gone through yet (a screen still shows).
#[cfg(target_os = "vita")]
static UNLOAD_SCREENS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The challenge screens' commands on the main thread (they need the front end and the GPU): `screens ...` from the
/// script. `load` and `unload` go through the front end's own methods (`unload` waits until no screen shows).
#[cfg(target_os = "vita")]
pub fn screens(command: &str, fe: &mut crate::fe_menus::FeMenus, apt: &mut vita_render::apt::Apt) {
    use skate_core::challenges::{end_dialog::EndDialog, poster::{Poster, PosterView}};
    match command {
        "load" => {
            let ok = fe.load_challenge_screens();
            println!("CHALLENGE_SCREENS load ok={ok} heap={}", heap_kib());
        }
        "unload" => UNLOAD_SCREENS.store(true, std::sync::atomic::Ordering::Relaxed),
        "poster" => {
            let view = PosterView {
                challenge_id: "dev_poster".into(),
                title_id: Some("ID_CHALLENGE_GVR".into()),
                can_sign_up: true,
                rewards: (7500, 2500, 0),
                ..Default::default()
            };
            if let Some(p) = fe.poster() {
                p.poster = Some(Poster::new(view));
            }
        }
        "end pass" | "end fail" => {
            if let Some(e) = fe.end_dialog() {
                e.dialog = EndDialog { passed: command == "end pass", ..Default::default() };
                e.title = Some("ID_CHALLENGE_GVR".into());
                e.open = true;
            }
        }
        "off" => {
            if let Some(p) = fe.poster() {
                p.poster = None;
            }
            if let Some(e) = fe.end_dialog() {
                e.open = false;
            }
        }
        _ => {}
    }
    let _ = apt;
}

/// Once a frame: retries a pending `screens unload`, and logs what the player answered (`CHALLENGE_SCREENS poster
/// outcome=...`, `end choice=...`).
#[cfg(target_os = "vita")]
pub fn watch_screens(fe: &mut crate::fe_menus::FeMenus, apt: &mut vita_render::apt::Apt) {
    use std::sync::atomic::Ordering;
    if UNLOAD_SCREENS.load(Ordering::Relaxed) && fe.unload_challenge_screens(apt) {
        UNLOAD_SCREENS.store(false, Ordering::Relaxed);
        println!("CHALLENGE_SCREENS unloaded heap={}", heap_kib());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_parses() {
        let steps = parse("# a batch\nworld DownTown\nchallenge race_dwtn_02\n\nride 1.5\nwait 2\nabort\nbogus\ncareer new\ncareer bad\ngrant all\nresult ots_dwtn_01 killed\nresult x maybe\ncomplete 20\nhud race\nhud timer 0:09.50\nhud countdown 2\nhud off\nhud nonsense\nscreens poster\nscreens end fail\nscreens bogus\nquit\n");
        assert_eq!(steps, vec![
            Step::World("DownTown".into()),
            Step::Challenge("race_dwtn_02".into()),
            Step::Ride(90),
            Step::Wait(120),
            Step::Abort,
            Step::Career("new".into()),
            Step::GrantAll,
            Step::Result("ots_dwtn_01".into(), skate_core::challenges::Completion::Killed),
            Step::Complete(20),
            Step::Hud(HudCommand::Family(skate_ui::hud_challenge::Family::Race)),
            Step::Hud(HudCommand::Timer("0:09.50".into())),
            Step::Hud(HudCommand::Countdown(2)),
            Step::Hud(HudCommand::Off),
            Step::Screens("poster".into()),
            Step::Screens("end fail".into()),
            Step::Quit,
        ]);
    }
}
