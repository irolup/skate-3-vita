//! The challenge host on the simulation thread (Phase 5 C7): installs the director for the loaded world, carries what
//! the director reports into `lab::Shared` (the HUD's components and state, the sign-up prompt's near list, the career's
//! messages) and takes the main thread's requests (a sign-up, an abandon, the profile's records, "the HUD is loaded").
//! The prompt, the poster and the HUD movies are the main thread's (`challenge_host.rs`).
use std::sync::Mutex;

use skate_core::challenges::ots::{Command, HudComponent, TargetText};
use skate_core::challenges::Completion;
use skate_sim::challenges::director::{Director, Event};
use skate_sim::challenges::ots::catalog;
use skate_sim::live::Session;
use skate_ui::career_host::CareerMessage;
use skate_ui::hud_challenge::{ChallengeHudState, Component, DpoSlot, DpoValue, LeaderboardHud, LeaderboardRow, ObjectiveRow, LEADERBOARD_NO_VARIANT, LEADERBOARD_RANK_NAME_TIME};

use crate::lab::Shared;
use crate::packs::ROOT;

const DPO_TARGET_TITLE: &str = "ID_COMMON_TARGET";
const DPO_PERSONAL_BEST_TITLE: &str = "ID_DPO_PERSONALBEST";

fn read(p: &str) -> Option<Vec<u8>> {
    skate_data::vfs::read(&std::path::Path::new(ROOT).join(p)).ok()
}

/// What the main thread asks of a running or waiting host.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    SignUp(String),
    Abandon,
    /// The pause menu's Restart Challenge.
    Restart,
}

/// A spot the sign-up prompt and the poster show (copied from the director's listing).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListingInfo {
    pub id: String,
    pub title_id: String,
    pub description_id: String,
    pub description_arg: i64,
    pub objectives_enabled: bool,
    pub owned_points: i32,
    pub killed_points: i32,
    pub killable: bool,
    /// The action overlay state of the sign-up (5 own the spot, 1 other challenges).
    pub state: i32,
    pub tutorial: bool,
    pub race: bool,
    pub contest: bool,
    pub ftl: bool,
    pub hom: bool,
    pub one_up: bool,
    pub otl: bool,
    /// A team challenge: how many of the player's team it needs (the player included).
    pub team_size: Option<usize>,
    /// The sign-up spot on the ground (x, z), for the minimap icon; an anywhere challenge has none.
    pub position: Option<[f32; 2]>,
}

/// The sign-up's facts of a catalog listing.
fn listing_info(l: &skate_sim::challenges::ots::Listing) -> ListingInfo {
    ListingInfo {
        id: l.id.clone(),
        title_id: l.title_id.clone(),
        description_id: l.description_id.clone(),
        description_arg: l.description_arg,
        objectives_enabled: l.objectives_enabled,
        owned_points: l.owned_points,
        killed_points: l.killed_points,
        killable: l.killable,
        state: l.sign_up_state(),
        tutorial: l.tutorial,
        race: l.race,
        contest: l.contest,
        ftl: l.ftl,
        hom: l.hom,
        one_up: l.one_up,
        otl: l.otl,
        team_size: l.team_size,
        position: (!l.anywhere).then_some([l.location[3][0], l.location[3][2]]),
    }
}

/// The listing of challenge `id` on any world (the Challenge Map shows challenges of other worlds too).
pub fn listing_anywhere(id: &str) -> Option<ListingInfo> {
    let index = read(skate_data::career_pack::INDEX).and_then(|b| skate_data::career_pack::CareerIndex::decode(&b).ok())?;
    let e = index.entries.iter().find(|e| index.str(e.id) == id)?;
    let file = skate_data::career_rows::ChallengeFile::decode(&read(&skate_data::career_pack::row_path(id))?).ok()?;
    skate_sim::challenges::ots::Listing::new(&index, e, &file).as_ref().map(listing_info)
}

impl ListingInfo {
    /// Hosted by a run of its own (not an own the spot).
    pub fn hosted(&self) -> bool {
        self.tutorial || self.race || self.contest || self.ftl || self.hom || self.one_up || self.otl
    }
}

/// A tutorial's HUD: the owned it banner, the callout and the objective HUD (its rows' titles from the export, upstream
/// 91e1d53e).
pub const TUTORIAL_COMPONENTS: [Component; 3] = [Component::OwnedIt, Component::Tutorial, Component::Objective];

/// A contest's HUD set: the round timer, the countdown and the leaderboard (scores, not times).
pub const CONTEST_COMPONENTS: [Component; 4] = [Component::Timer, Component::Countdown, Component::Leaderboard, Component::Central];

/// A 1-Up's: the contest's, with the score display (DPOHUD in the 1up graph's HUD group: the run's best line against the
/// score to beat).
pub const ONE_UP_COMPONENTS: [Component; 5] = [Component::Timer, Component::Countdown, Component::Leaderboard, Component::Dpo, Component::Central];

/// A follow the leader's HUD set: the objective, the distance meter, the timer (the window after the leader finishes), the
/// countdown and the banners.
pub const FTL_COMPONENTS: [Component; 7] = [Component::Timer, Component::Countdown, Component::Objective, Component::DistanceMeter, Component::OwnedIt, Component::KilledIt, Component::Central];

/// A race's HUD set: the timer, the DPOs (killed it time, position), the countdown and the leaderboard. The owned it and
/// killed it banners (3.6 MB of texture each) are not loaded for a race yet (C9: the memory budget is 3 MB).
pub const RACE_COMPONENTS: [Component; 6] = [Component::Timer, Component::Dpo, Component::Countdown, Component::Leaderboard, Component::OwnedIt, Component::KilledIt];

/// The end dialog the main thread opens (tutorials: passed, no table; races: the results table).
#[derive(Clone, Debug, Default)]
pub struct EndRequest {
    pub title: String,
    pub passed: bool,
    pub killed: bool,
    pub results: Option<skate_core::challenges::results::ResultsView>,
    /// A contest's dialog: the slots shown first, and the other results block with its slots (Next / Previous).
    pub slots: Option<[u32; 4]>,
    pub other: Option<([u32; 4], skate_core::challenges::results::ResultsView)>,
    /// A team challenge's results: the team dialog.
    pub team_results: Option<skate_core::challenges::results::TeamResultsView>,
}

/// A callout change for the main thread, which knows the trick guide (gestures and buttons per stance).
#[derive(Clone, Debug, PartialEq)]
pub struct CalloutCommand {
    pub key: String,
    pub text: String,
    pub text_only: bool,
    pub regular: bool,
    pub states: Vec<i32>,
}

/// The components an own the spot run loads (retail's HUD set: the timer, the objective, both DPOs, the banners).
pub const OTS_COMPONENTS: [Component; 6] = [Component::Timer, Component::Objective, Component::Dpo, Component::OwnedIt, Component::KilledIt, Component::Central];

fn objective_text(text: TargetText) -> &'static str {
    match text {
        TargetText::BeatOwnSpot => "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT",
        TargetText::BeatKillSpot => "ID_CHALLENGE_OBJECTIVE_BEAT_KILLSPOT",
        TargetText::BeatPersonalScore => "ID_CHALLENGE_OBJECTIVE_BEAT_PERSONALSCORE",
    }
}

fn component(c: HudComponent) -> Component {
    match c {
        HudComponent::Countdown => Component::Countdown,
        HudComponent::Timer => Component::Timer,
        HudComponent::Objective => Component::Objective,
        HudComponent::Dpo => Component::Dpo,
        HudComponent::OwnedIt => Component::OwnedIt,
        HudComponent::KilledIt => Component::KilledIt,
    }
}

/// `UpdateHud`: DPO 0 = score / target, DPO 1 = score / personal best, objective row 0 = the target text (b845).
fn update_hud(hud: &mut ChallengeHudState, score: i32, target: i32, personal_best: i32, text: TargetText) {
    hud.dpo[0] = DpoSlot { numerator: score.to_string(), denominator: target.to_string(), title: DPO_TARGET_TITLE.into(), highlight: hud.dpo[0].highlight, ..Default::default() };
    hud.dpo[1] = DpoSlot { numerator: score.to_string(), denominator: personal_best.to_string(), title: DPO_PERSONAL_BEST_TITLE.into(), highlight: hud.dpo[1].highlight, ..Default::default() };
    hud.two_dpos = true;
    hud.objectives = vec![ObjectiveRow { state: 3, kind: 1, title: objective_text(text).into(), value: String::new(), title_arg: None, retired: false }];
}

#[derive(Default)]
pub struct Flow {
    installed: bool,
    /// The career's records reached this world's director.
    have_records: bool,
    state: ChallengeHudState,
    /// The run asked for its HUD and waits for the main thread to have it loaded.
    waiting_for_hud: bool,
    running: Option<String>,
    /// The race's racers (id, name) for the leaderboard rows.
    roster: Vec<(u32, String)>,
    /// A team race's team rows.
    roster_teams: Option<skate_ui::hud_challenge::TeamBoard>,
    /// When the centre message came up (it goes after its time).
    central_at: [Option<std::time::Instant>; 2],
    /// What the feed holds now: a state equal to it is not published again (each publish makes every movie sync).
    published: ChallengeHudState,
    /// When the leaderboard was last published (its gap texts change every tick; it goes out at 1 Hz unless a rank moved).
    board_at: Option<std::time::Instant>,
    /// The timer's last refresh (challenge ticks): the timer element re-reads its timer on every 5th HUD tick at 30 Hz
    /// (82663B60, b845; upstream 91e1d53e `TimerTicks`), so every 10 challenge ticks.
    timer_read: Option<i32>,
    /// When each objective row turned green (by row): it stays in view for [`DONE_SHOWN`] before it may leave.
    done_since: Vec<Option<std::time::Instant>>,
}

const DONE_SHOWN: std::time::Duration = std::time::Duration::from_secs(2);

/// Challenge ticks between two reads of the timer element (5 HUD ticks at 30 Hz).
const TIMER_REFRESH_TICKS: i32 = 10;

impl Flow {
    /// The timer element reads its timer now: the first time, then every `TIMER_REFRESH_TICKS`.
    fn timer_due(&mut self, ticks: i32) -> bool {
        let due = self.timer_read.is_none_or(|last| (last - ticks).abs() >= TIMER_REFRESH_TICKS);
        if due {
            self.timer_read = Some(ticks);
        }
        due
    }

    /// A message in the middle of the screen, in the upper or the lower (`modified`) slot; a new one replaces its slot's.
    fn central(&mut self, text: &str, arg: Option<String>, team: Option<i32>, modified: bool) {
        println!("CHALLENGE central message {text} {}{}", arg.as_deref().unwrap_or(""), if modified { " (lower)" } else { "" });
        let slot = if modified { &mut self.state.lower } else { &mut self.state.central };
        let serial = slot.serial.wrapping_add(1);
        *slot = skate_ui::hud_challenge::CentralHud { text: text.to_owned(), arg, team, up: true, serial };
        self.state.show(Component::Central, true);
        self.central_at[usize::from(modified)] = Some(std::time::Instant::now());
    }

    /// The director for `map` (a world the index lists spots of); a world without spots, or without `career.pak`, runs
    /// as before. Call once after the session loads.
    pub fn install(&mut self, session: &mut Session, shared: &Mutex<Shared>, map: &str) {
        self.installed = false;
        let Some(index) = read(skate_data::career_pack::INDEX).and_then(|b| skate_data::career_pack::CareerIndex::decode(&b).ok()) else {
            println!("CHALLENGE no career index: no challenges on {map}");
            return;
        };
        let listings = catalog(&index, map, &read);
        drop(index);
        let mut s = shared.lock().unwrap();
        s.challenge_listings = listings
            .iter()
            .map(listing_info)
            .collect();
        s.challenge_near.clear();
        s.challenge_running = None;
        s.challenge_request = None;
        (s.nis, s.nis_done, s.oob_static) = (None, false, 0.0);
        s.challenge_hud.set(Vec::new(), ChallengeHudState::default());
        // A Challenge Map sign-up waiting for this world: dropped if the challenge is not one of this world's.
        if let Some(id) = s.challenge_map_sign_up.take() {
            if listings.iter().any(|l| l.id == id) {
                s.challenge_map_sign_up = Some(id);
            } else {
                println!("CHALLENGE map sign-up {id}: not on {map}, dropped");
            }
        }
        drop(s);
        println!("CHALLENGE {} challenges on {map}", listings.len());
        if listings.is_empty() {
            return;
        }
        // The trick groups the objectives ask about ("did an ollie"): without them none of those ever completes.
        let groups = read(skate_data::career_pack::TRICK_GROUPS).and_then(|b| skate_data::career_pack::decode_trick_groups(&b).ok()).unwrap_or_else(|| {
            println!("CHALLENGE no trick groups in career.pak: trick objectives cannot complete");
            Default::default()
        });
        let mut director = Director::new(listings, Box::new(read), std::sync::Arc::new(groups));
        director.wait_for_hud(true);
        director.set_race_cast(session.skater_characters(), "Player");
        director.set_voices(session.skater_voices());
        if let Some((speakers, lines)) = crate::speech_play::index() {
            *director.presenter().speech.lock().unwrap() = skate_sim::challenges::presenter::SpeechLines::from_index(speakers, lines);
        }
        session.set_director(Some(director));
        shared.lock().unwrap().challenge_records_wanted = true;
        self.installed = true;
        self.have_records = false;
        self.running = None;
        self.waiting_for_hud = false;
        self.state = ChallengeHudState::default();
    }

    /// Once per simulation tick, after the step.
    pub fn pump(&mut self, session: &mut Session, s: &mut Shared) {
        if !self.installed {
            return;
        }
        let period = session.period().as_secs_f32();
        let Some(director) = session.director_mut() else { return };
        director.set_tick_seconds(period);
        director.set_nis_available(s.nis_available);
        if !s.nis_career && std::mem::take(&mut s.nis_done) {
            s.nis = None;
            director.nis_finished(std::mem::take(&mut s.nis_failed));
        }
        if let Some(choice) = s.challenge_end_choice.take() {
            director.end_choice(choice);
        }
        if std::mem::take(&mut s.photo_reel_shown) {
            director.photo_reel_shown();
        }
        if std::mem::take(&mut s.reel_skipped) {
            director.reel_skipped();
        }
        if let Some(mode) = s.photo_taken.take() {
            s.photo_picker = false;
            director.photo_taken(mode);
        }
        if let Some(records) = s.challenge_records.take() {
            director.set_records(*records);
            self.have_records = true;
        }
        // A Challenge Map sign-up: after the teleport, with the career's records in (without a career no records come
        // and the map has no challenge tabs).
        if self.have_records && s.teleport.is_none() && !s.reload && !s.loading {
            if let Some(id) = s.challenge_map_sign_up.take() {
                // Only this world's: another world's sign-up waits for its load.
                if s.challenge_listings.iter().any(|l| l.id == id) {
                    println!("CHALLENGE map sign-up {id}");
                    director.sign_up(&id);
                } else {
                    s.challenge_map_sign_up = Some(id);
                }
            }
        }
        match s.challenge_request.take() {
            Some(Request::SignUp(id)) => director.sign_up(&id),
            Some(Request::Abandon) => director.abandon(),
            Some(Request::Restart) => director.restart(),
            None => {}
        }
        if self.waiting_for_hud && s.challenge_hud_ready {
            self.waiting_for_hud = false;
            director.hud_loaded();
        }
        crate::speech_play::update();
        let events = director.take_events();
        s.oob_static = director.static_amount();
        let mut hud_changed = false;
        for event in events {
            match event {
                Event::Near(ids) => s.challenge_near = ids,
                Event::Discovered(id) => {
                    println!("CHALLENGE discovered {id}");
                    s.career_messages.push(CareerMessage::Discovered { challenge: id });
                }
                Event::Started(id) => {
                    println!("CHALLENGE started {id}");
                    crate::speech_play::open_booth();
                    self.state = ChallengeHudState::default();
                    self.published = ChallengeHudState::default();
                    self.timer_read = None;
                    self.central_at = [None; 2];
                    s.challenge_hud_ready = false;
                    let tutorial = s.challenge_listings.iter().any(|l| l.id == id && l.tutorial);
                    let race = s.challenge_listings.iter().any(|l| l.id == id && l.race);
                    let contest = s.challenge_listings.iter().any(|l| l.id == id && l.contest);
                    let ftl = s.challenge_listings.iter().any(|l| l.id == id && (l.ftl || l.hom || l.otl));
                    let hom = s.challenge_listings.iter().any(|l| l.id == id && l.hom);
                    let one_up = s.challenge_listings.iter().any(|l| l.id == id && l.one_up);
                    let components = if tutorial {
                        TUTORIAL_COMPONENTS.to_vec()
                    } else if hom {
                        FTL_COMPONENTS.iter().copied().chain([Component::Thrasher]).collect()
                    } else if ftl {
                        FTL_COMPONENTS.to_vec()
                    } else if one_up {
                        ONE_UP_COMPONENTS.to_vec()
                    } else if contest {
                        CONTEST_COMPONENTS.to_vec()
                    } else if race {
                        RACE_COMPONENTS.to_vec()
                    } else {
                        OTS_COMPONENTS.to_vec()
                    };
                    // A tutorial answers CreateHud at once: its HUD loads in the background and shows when it is up.
                    s.challenge_hud.set(components, self.state.clone());
                    // A race's or contest's countdown waits for its HUD (its movies take seconds to load).
                    if race || contest {
                        self.waiting_for_hud = true;
                    }
                    s.challenge_running = Some(id.clone());
                    self.running = Some(id);
                }
                Event::Hud(commands) => {
                    for command in commands {
                        match command {
                            Command::CreateHud => self.waiting_for_hud = true,
                            Command::ShowHud(c, on) => {
                                // Own the spot names itself over its objective rows too (the owner, from the real game;
                                // b844 read its 3-argument SetupObjectiveHUDData as having no such line).
                                if component(c) == Component::Objective {
                                    let title = self.running.as_ref()
                                        .and_then(|id| s.challenge_listings.iter().find(|l| &l.id == id))
                                        .map(|l| l.title_id.clone()).filter(|t| !t.is_empty());
                                    self.state.activity_title = if on { title } else { None };
                                }
                                self.state.show(component(c), on);
                                hud_changed = true;
                            }
                            Command::UpdateHud { score, target, personal_best, text } => {
                                update_hud(&mut self.state, score, target, personal_best, text);
                                hud_changed = true;
                            }
                            Command::StartTimerHud { ticks } => {
                                (self.state.timer_text, self.state.timer_flag) = skate_core::challenges::timers::hud_text(ticks);
                                self.state.show(Component::Timer, true);
                                hud_changed = true;
                            }
                            Command::NewPersonalBestMessage => {
                                self.central("ID_LEADERBOARD_NEW_PERSONAL_BEST", None, None, false);
                                hud_changed = true;
                            }
                            other => println!("CHALLENGE hud {other:?}"),
                        }
                    }
                }
                Event::Timer(Some(ticks)) => {
                    if self.state.is_shown(Component::Timer) && self.timer_due(ticks) {
                        let (text, flag) = skate_core::challenges::timers::hud_text(ticks);
                        if self.state.timer_text != text || self.state.timer_flag != flag {
                            (self.state.timer_text, self.state.timer_flag) = (text, flag);
                            hud_changed = true;
                        }
                    }
                }
                Event::Timer(None) => {}
                Event::Message(text) => {
                    self.central(&text, None, None, false);
                    hud_changed = true;
                }
                Event::IntroSeen(id) => s.career_messages.push(CareerMessage::IntroSeen { challenge: id }),
                Event::TutorialHud(hud, on) => {
                    use skate_core::challenges::tutorial::Hud;
                    match hud {
                        Hud::OwnedIt => {
                            self.state.show(Component::OwnedIt, on);
                            hud_changed = true;
                        }
                        // The objective HUD lists the rows with DisplayInHUD by their titles, the tutorial's title on
                        // the activity line (upstream 91e1d53e "Tutorial HUD").
                        Hud::Objective => {
                            let title = self.running.as_ref()
                                .and_then(|id| s.challenge_listings.iter().find(|l| &l.id == id))
                                .map(|l| l.title_id.clone()).filter(|t| !t.is_empty());
                            self.state.activity_title = if on { title } else { None };
                            self.state.show(Component::Objective, on);
                            hud_changed = true;
                        }
                    }
                }
                Event::Callout { key, text, text_only, goofy, states } => {
                    s.challenge_callouts.push(CalloutCommand { key, text, text_only, regular: !goofy, states });
                }
                Event::EndDialog { id } => {
                    let title = s.challenge_listings.iter().find(|l| l.id == id).map(|l| l.title_id.clone());
                    s.challenge_end_dialog = Some(EndRequest { title: title.unwrap_or_default(), passed: true, ..Default::default() });
                }
                Event::RaceResults { id, view, passed, killed, teams } => {
                    let title = s.challenge_listings.iter().find(|l| l.id == id).map(|l| l.title_id.clone());
                    s.challenge_end_dialog = Some(EndRequest { title: title.unwrap_or_default(), passed, killed, results: Some(view), team_results: teams.map(|t| *t), ..Default::default() });
                }
                Event::FtlHud(list) => {
                    use skate_core::challenges::film_run::HudComponent as F;
                    for (c, on) in list {
                        let c = match c {
                            F::Countdown => Component::Countdown,
                            F::Timer => Component::Timer,
                            // The activity line over the objective rows names the challenge, as the lessons' does
                            // (the owner: films, Hall of Meat and the others show it in the real game).
                            F::Objective => {
                                let title = self.running.as_ref()
                                    .and_then(|id| s.challenge_listings.iter().find(|l| &l.id == id))
                                    .map(|l| l.title_id.clone()).filter(|t| !t.is_empty());
                                self.state.activity_title = if on { title } else { None };
                                Component::Objective
                            }
                            F::OwnedIt => Component::OwnedIt,
                            F::KilledIt => Component::KilledIt,
                            F::DistanceMeter => Component::DistanceMeter,
                            // The unique-tricks list (ABDHUD) is not ported (NOT RETAIL YET).
                            F::Abd => continue,
                        };
                        self.state.show(c, on);
                    }
                    hud_changed = true;
                }
                Event::FtlTimer(Some(ticks)) => {
                    if self.state.is_shown(Component::Timer) && self.timer_due(ticks) {
                        let (text, flag) = skate_core::challenges::timers::hud_text(ticks);
                        if self.state.timer_text != text || self.state.timer_flag != flag {
                            (self.state.timer_text, self.state.timer_flag) = (text, flag);
                            hud_changed = true;
                        }
                    }
                }
                Event::FtlTimer(None) => {}
                Event::FtlObjectives(rows) => {
                    self.state.objectives = rows.into_iter()
                        .map(|r| ObjectiveRow { state: r.state, kind: r.kind, title: r.title, value: r.value, title_arg: r.title_arg, retired: false })
                        .collect();
                    hud_changed = true;
                }
                Event::FtlMeter(m) => {
                    let now = skate_ui::hud_challenge::DistanceHud { metres: m.metres, imperial: s.imperial, flag: m.flag };
                    if self.state.distance != now {
                        self.state.distance = now;
                        hud_changed = true;
                    }
                }
                Event::FtlPopup(popup) => {
                    self.state.show(Component::Thrasher, popup.is_some());
                    self.state.imperial = s.imperial;
                    if popup.is_some() {
                        self.state.hom = popup;
                    }
                    hud_changed = true;
                }
                Event::FtlFollow(ids) => println!("CHALLENGE follow trail on competitors {ids:?} (drawn by called_trails.rs)"),
                Event::FtlCentral(list) => {
                    for c in list {
                        self.central(&c.text, c.args, None, c.modified);
                    }
                    hud_changed = true;
                }
                Event::FtlEnd { id, options } => {
                    use skate_core::challenges::end_dialog::{CHANGE_DIFFICULTY, CONTINUE_RETRY, NONE, RETRY_QUIT};
                    let title = s.challenge_listings.iter().find(|l| l.id == id).map(|l| l.title_id.clone()).unwrap_or_default();
                    // end_options: Continue / Retry, Retry / Quit, Change Difficulty after a loss (the table-less dialog).
                    s.challenge_end_dialog = Some(EndRequest { title, passed: options.won, killed: options.killed, results: None,
                        slots: Some([CONTINUE_RETRY, RETRY_QUIT, if options.won { NONE } else { CHANGE_DIFFICULTY }, NONE]), ..Default::default() });
                }
                Event::ContestBoard(Some(board)) => {
                    use skate_ui::hud_challenge::{LEADERBOARD_RANK_NAME_FLOATSCORE, LEADERBOARD_RANK_NAME_SCORE};
                    let rows = board.rows.iter().map(|r| LeaderboardRow { id: r.id, rank: r.rank, score: r.score, name: r.name.clone(), highlight: r.id == 0,
                        score_text: skate_sim::challenges::contest::score_text(board.int, r.score) }).collect();
                    let layout = board.layout.unwrap_or(if board.int { LEADERBOARD_RANK_NAME_SCORE } else { LEADERBOARD_RANK_NAME_FLOATSCORE });
                    self.state.imperial = s.imperial;
                    let teams = board.teams.map(team_board);
                    if self.state.leaderboard.layout != layout || self.state.leaderboard.teams != teams || self.state.leaderboard.rows != rows || self.state.leaderboard.variant != board.variant {
                        self.state.leaderboard = LeaderboardHud { layout, title: board.title.clone(), variant: board.variant.clone(), rows, teams };
                    }
                    self.state.show(Component::Leaderboard, true);
                    hud_changed = true;
                }
                Event::ContestBoard(None) => {
                    // end_round: the HUD goes off (setup_round shows the leaderboard again).
                    self.state.show(Component::Timer, false);
                    self.state.show(Component::Leaderboard, false);
                    hud_changed = true;
                }
                Event::ContestTimer(Some(ticks)) => {
                    let (text, flag) = skate_core::challenges::timers::hud_text(ticks);
                    if !self.state.is_shown(Component::Timer) {
                        self.state.show(Component::Timer, true);
                        hud_changed = true;
                    }
                    if self.timer_due(ticks) && (self.state.timer_text != text || self.state.timer_flag != flag) {
                        (self.state.timer_text, self.state.timer_flag) = (text, flag);
                        hud_changed = true;
                    }
                }
                Event::ContestTimer(None) => {}
                Event::ContestDpo(d) => {
                    self.state.dpo[0] = DpoSlot { numerator: d.score.to_string(), denominator: d.target.map_or_else(String::new, |t| t.to_string()),
                        title: d.title, highlight: self.state.dpo[0].highlight, ..Default::default() };
                    self.state.show(Component::Dpo, d.visible);
                    hud_changed = true;
                }
                Event::ContestCountdown(seconds) => {
                    match seconds {
                        Some(n) => {
                            self.state.countdown = n;
                            self.state.show(Component::Countdown, true);
                        }
                        None => self.state.show(Component::Countdown, false),
                    }
                    hud_changed = true;
                }
                Event::ContestWrongType(modifier) => {
                    println!("CHALLENGE wrong trick type (modifier {modifier})");
                    self.central("ID_CONTEST_WRONG_TYPE", None, None, true);
                    hud_changed = true;
                }
                Event::TeamBanner(b) => {
                    println!("CHALLENGE team banner {} {}", b.text, b.name);
                    self.central(&b.text, Some(b.name), Some(b.team as i32), false);
                    hud_changed = true;
                }
                Event::ContestDialog { id, dialog } => {
                    use skate_core::challenges::end_dialog::{CHANGE_DIFFICULTY, CONTINUE, CONTINUE_RETRY, NEXT, NONE, PREVIOUS, RETRY_QUIT};
                    use skate_sim::challenges::contest::Dialog;
                    let fallback = s.challenge_listings.iter().find(|l| l.id == id).map(|l| l.title_id.clone()).unwrap_or_default();
                    let title = dialog.title.clone().unwrap_or(fallback);
                    s.challenge_end_dialog = Some(match dialog.dialog {
                        // results_screen: the round results (Next) shown first, the standings behind them (Continue / Previous).
                        Dialog::Round { round, standings, teams } => EndRequest { title, passed: true, killed: false, results: Some(round),
                            slots: Some([NEXT, NONE, NONE, NONE]), other: Some(([CONTINUE, PREVIOUS, NONE, NONE], standings)), team_results: teams.map(|t| *t) },
                        // end_options: the final standings, Continue / Retry (Retry / Quit, Change Difficulty after a loss).
                        Dialog::End { standings, won, teams } => EndRequest { title, passed: won, killed: false, results: Some(standings),
                            slots: Some([CONTINUE_RETRY, RETRY_QUIT, if won { NONE } else { CHANGE_DIFFICULTY }, NONE]), other: None, team_results: teams.map(|t| *t) },
                    });
                }
                Event::RaceRoster(roster, teams) => (self.roster, self.roster_teams) = (roster, teams.map(team_board)),
                Event::RaceHud { commands, place } => {
                    for command in commands {
                        race_command(&mut self.state, &self.roster, &self.roster_teams, command, place);
                    }
                    hud_changed = true;
                }
                Event::RaceTimer(Some(ticks)) => {
                    if self.state.is_shown(Component::Timer) && self.timer_due(ticks) {
                        let (text, flag) = skate_core::challenges::timers::hud_text(ticks);
                        if self.state.timer_text != text || self.state.timer_flag != flag {
                            (self.state.timer_text, self.state.timer_flag) = (text, flag);
                            hud_changed = true;
                        }
                    }
                }
                Event::RaceTimer(None) => {}
                Event::RaceCountdown(seconds) => {
                    match seconds {
                        Some(n) => {
                            self.state.countdown = n;
                            self.state.show(Component::Countdown, true);
                        }
                        None => self.state.show(Component::Countdown, false),
                    }
                    hud_changed = true;
                }
                Event::RaceLeaderboard(rows) => {
                    let mut ranks_moved = false;
                    for r in rows {
                        if let Some(row) = self.state.leaderboard.rows.iter_mut().find(|x| x.id == r.id) {
                            if r.rank > 0 {
                                ranks_moved |= row.rank != r.rank;
                                row.rank = r.rank;
                            }
                            ranks_moved |= r.finished;
                            row.score = r.time;
                            let text = skate_core::challenges::dpo::time_text(r.time);
                            row.score_text = if r.finished || r.rank == 1 { text } else { format!("+{text}") };
                        }
                    }
                    let due = self.board_at.map_or(true, |t| t.elapsed().as_millis() >= 1000);
                    if ranks_moved || due {
                        self.board_at = Some(std::time::Instant::now());
                        hud_changed = true;
                    }
                }
                Event::RaceGateIcons(icons) => s.challenge_gate_icons = icons,
                Event::RaceRibbons(list) => {
                    println!("CHALLENGE ribbons: {} markers {:?}", list.len(), list.first().map(|g| (&g.key, &g.colour)));
                    s.challenge_ribbons = list.into_iter().map(|g| (g.key, g.colour, g.matrix, g.half)).collect();
                }
                Event::WorldIcons(list) => {
                    println!("CHALLENGE world icons: {}", list.len());
                    s.challenge_world_icons = list.into_iter().map(|g| (g.key, g.colour, g.matrix, g.half)).collect();
                }
                Event::OwnRibbons(list) => {
                    println!("CHALLENGE own ribbons: {} markers", list.len());
                    s.challenge_own_ribbons = list.into_iter().map(|g| (g.key, g.colour, g.matrix, g.half)).collect();
                }
                Event::RaceGates { leg, passed } => println!("CHALLENGE gates leg {leg:?} passed {passed} (ribbons: not drawn yet)"),
                Event::BestTime { id, seconds } => s.career_messages.push(CareerMessage::BestTime { challenge: id, seconds }),
                Event::Music(codes) => {
                    let contest = s.challenge_listings.iter().any(|l| Some(&l.id) == self.running.as_ref() && l.contest);
                    s.music_triggers.extend(codes.into_iter().map(|c| (c, contest)));
                }
                Event::Nis(name) => {
                    println!("CHALLENGE NIS {name:?}");
                    s.nis_serial = s.nis_serial.wrapping_add(1);
                    s.nis = name;
                    (s.nis_done, s.nis_failed, s.nis_outro, s.nis_cast) = (false, false, None, None);
                }
                Event::Outro(outro) => {
                    println!("CHALLENGE win outro {}", outro.scene);
                    s.nis_serial = s.nis_serial.wrapping_add(1);
                    s.nis = Some(outro.scene.clone());
                    (s.nis_done, s.nis_failed, s.nis_outro, s.nis_cast) = (false, false, Some(outro), None);
                }
                Event::TeamIntro(intro) => {
                    println!("CHALLENGE team intro {} {:?}", intro.scene.scene, intro.cast);
                    s.nis_serial = s.nis_serial.wrapping_add(1);
                    s.nis = Some(intro.scene.scene.clone());
                    (s.nis_done, s.nis_failed, s.nis_outro, s.nis_cast) = (false, false, Some(intro.scene), Some(intro.cast));
                }
                Event::Speech(lines) => {
                    for l in lines {
                        println!("CHALLENGE speech {} {} {:.1} s ({})", l.character, l.id, l.seconds, l.file);
                        crate::speech_play::play(&l.file);
                    }
                }
                Event::PhotoReel(reel) => {
                    println!("CHALLENGE {kind} {} ticks {}..{}{}", reel.scene, reel.start, reel.end, if reel.photographer.is_some() { " (photographer)" } else { "" }, kind = if reel.clip { "highlight clip" } else { "photo NIS" });
                    s.photo_reel = Some(reel);
                }
                Event::ReelOver => {
                    println!("CHALLENGE reel over");
                    (s.reel_over, s.photo_reel, s.photo_picker) = (true, None, false);
                }
                Event::PhotoPicker => {
                    println!("CHALLENGE photo picker asked");
                    s.photo_picker = true;
                }
                Event::ProSpeech { voice, id } => crate::speech_play::play_voice(voice, id),
                Event::Announcer(calls) => crate::speech_play::announce(&calls),
                Event::CastSpeech(lines) => {
                    for l in lines {
                        println!("CHALLENGE cast speech {l:?}");
                        if let Some(name) = crate::speech_play::speaker(l.character) {
                            crate::speech_play::play_cast(&name, l.id);
                        }
                    }
                }
                Event::Grants(names) => println!("CHALLENGE achievements asked for {names:?}"),
                // Presentation effects without a Vita host yet (upstream 91e1d53e): logged.
                Event::Central(ids) => println!("CHALLENGE central message {ids:?} (central HUD: not drawn yet)"),
                Event::Sfx(names) => println!("CHALLENGE presentation SFX {names:?} (front-end sounds: not played yet)"),
                Event::TutorialObjectives(rows) => {
                    self.state.objectives = rows.into_iter()
                        .map(|r| ObjectiveRow { state: r.state, kind: r.kind, title: r.title, value: r.value, title_arg: r.title_arg, retired: false })
                        .collect();
                    hud_changed = true;
                }
                Event::TrickDisplay(shown) => println!("CHALLENGE trick display parts {shown:?} (minimal scoring HUD: not applied yet)"),
                Event::Finished { id, completion, high_score, reactivate } => {
                    println!("CHALLENGE finished {id} {completion:?} high score {high_score:?}");
                    if let Some(points) = high_score {
                        s.career_messages.push(CareerMessage::HighScore { challenge: id.clone(), points });
                    }
                    // Own the spot re-activates (research b918).
                    s.career_messages.push(CareerMessage::Result { challenge: id, completion, reactivate });
                    let _ = Completion::Abandoned;
                    crate::speech_play::stop();
                    self.state = ChallengeHudState::default();
                    s.challenge_hud.set(Vec::new(), ChallengeHudState::default());
                    s.challenge_running = None;
                    s.challenge_gate_icons.clear();
                    s.challenge_ribbons.clear();
                    self.running = None;
                    self.waiting_for_hud = false;
                    hud_changed = false;
                }
                Event::Failed { id, why } => println!("CHALLENGE {id} did not start: {why}"),
                Event::Log(line) => {
                    println!("CHALLENGE {line}");
                    // The heap at the moments a challenge places or moves its AI skaters (the contest ran out of memory at the
                    // third round's placement, 23 Nov).
                    if line.contains("racers placed") || line.contains("riders moved") {
                        let (large, small) = (crate::alloc::large_blocks().0, crate::alloc::small_blocks());
                        println!("CHALLENGE heap after the AI skaters: large {:.1} MB, small {:.1} MB", large as f64 / 1e6, small as f64 / 1e6);
                    }
                }
            }
        }
        for (at, slot) in self.central_at.iter_mut().zip([&mut self.state.central, &mut self.state.lower]) {
            if at.is_some_and(|t| t.elapsed().as_secs_f32() >= slot.seconds()) {
                (*at, slot.up) = (None, false);
                hud_changed = true;
            }
        }
        if self.central_at == [None; 2] {
            self.state.show(Component::Central, false);
        }
        self.done_since.resize(self.state.objectives.len(), None);
        for (row, since) in self.state.objectives.iter_mut().zip(&mut self.done_since) {
            if row.state != 1 {
                *since = None;
            } else if since.get_or_insert_with(std::time::Instant::now).elapsed() >= DONE_SHOWN && !row.retired {
                row.retired = true;
                hud_changed = true;
            }
        }
        if hud_changed && self.running.is_some() && self.state != self.published {
            self.published = self.state.clone();
            let state = self.state.clone();
            // The callout is the main thread's (its gestures come from the menus' trick guide): kept.
            s.challenge_hud.publish(|st| {
                let callout = std::mem::take(&mut st.callout);
                *st = state;
                st.callout = callout;
            });
        }
    }
}

fn team_board(t: skate_sim::challenges::contest::TeamBoard) -> skate_ui::hud_challenge::TeamBoard {
    skate_ui::hud_challenge::TeamBoard { names: t.names, ranks: t.ranks, scores: t.scores, highlight: t.highlight, top: t.top }
}

/// A race's HUD command into the state (upstream `race_host::apply`, the HUD part).
fn race_command(hud: &mut ChallengeHudState, roster: &[(u32, String)], teams: &Option<skate_ui::hud_challenge::TeamBoard>, command: skate_core::challenges::race_run::Command, place: Option<u32>) {
    use skate_core::challenges::dpo::{self, DpoFormat};
    use skate_core::challenges::race_run::{Banner, Command as C};
    match command {
        C::StartTimerHud { .. } => hud.show(Component::Timer, true),
        // setup_heat's DPOs: the killed it time first when the heat has one, then the position.
        C::DpoKilledItTime(t) => {
            hud.dpo[0] = DpoSlot { title: "ID_CHALLENGE_RACE_KILLED_IT_TIME".into(), icon: dpo::icon::KILLED_IT,
                value: Some(DpoValue { format: DpoFormat::Time.value(), numerator: 0.0, denominator: t }), ..Default::default() };
            hud.two_dpos = true;
        }
        C::DpoPosition { of, second } => {
            hud.two_dpos = second;
            let slot = usize::from(second);
            hud.dpo[slot] = DpoSlot { title: "ID_DPO_POSITION".into(), icon: dpo::icon::CHALLENGE,
                value: Some(DpoValue { format: DpoFormat::Ints.value(), numerator: 1.0, denominator: of as f32 }), ..Default::default() };
            hud.show(Component::Dpo, true);
        }
        C::RacePassTimerUpdate => {
            let slot = usize::from(hud.two_dpos);
            if let (Some(p), Some(v)) = (place, hud.dpo[slot].value.as_mut()) {
                if v.numerator != p as f32 {
                    v.numerator = p as f32;
                }
            }
        }
        C::DpoHide => {
            hud.show(Component::Dpo, false);
            hud.two_dpos = false;
        }
        C::Banner(Banner::OwnedIt, shown) => hud.show(Component::OwnedIt, shown),
        C::Banner(Banner::KilledIt, shown) => hud.show(Component::KilledIt, shown),
        C::RemoveGates => hud.show(Component::Timer, false),
        C::Leaderboard(false) => {
            hud.show(Component::Timer, false);
            hud.show(Component::Leaderboard, false);
        }
        // setup_heat: the standings, one row per racer, shown until cleanup_heat.
        C::Leaderboard(true) => {
            let rows = roster
                .iter()
                .map(|(id, name)| LeaderboardRow { id: *id, rank: *id as i32 + 1, score: -1.0, name: name.clone(), highlight: *id == 0, ..Default::default() })
                .collect();
            hud.leaderboard = LeaderboardHud { layout: LEADERBOARD_RANK_NAME_TIME, title: String::new(), variant: LEADERBOARD_NO_VARIANT.into(), rows, teams: teams.clone() };
            hud.show(Component::Leaderboard, true);
        }
        C::RaceFinishedMessage => println!("CHALLENGE central message ID_RACE_FINISHED"),
        C::TimeUpMessage => println!("CHALLENGE central message ID_MISSION_CHALLENGE_FAILED"),
        other => println!("CHALLENGE race hud {other:?}"),
    }
}
