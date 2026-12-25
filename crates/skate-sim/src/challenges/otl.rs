//! Own the lot activities in play (Phase 5 CL; retail's `freeskate_ol` graphs, single player, read from the compiled Lua in
//! `db.big` on 1 Dec 2026): an `otl_activities` row from `career.pak` is an objective challenge like a film: its objectives (gap
//! volumes with a trick group, a tag, an accumulation of points, a trick list ...) are Lua conditions the shared objective feed
//! evaluates. The graph's single player flow, which this host follows:
//!
//! * setup: the player is put at the challenge's `Location` (RepositionAI) and held; the HUD countdown runs (`CountdownDelay`,
//!   then the 3 s count); the session marker is set;
//! * run: the player is released, the timer HUD counts the row's `TimeLimit` down, the objectives are on; leaving the boundary
//!   starts the out of bounds timer (the central message, expiry puts the player back at the `Location`);
//! * every objective complete: the challenge is owned (the finish message, a short wait, the end options Continue / Retry);
//!   the time running out ends it lost (Retry / Quit).
//!
//! Not ported (single player only): the DPO (players finished) bar and its icons, the online results, the team texts, the
//! "N of M activities" progress banner. The lot's More Activities option ends the run as Continue does; the sign-up host then
//! opens the lot's list again.
//! The activity types differ only in their objectives, so one host runs the five types the Vita can (the simultaneous trick's
//! other skaters are not ridden: its objectives count the player's own tricks).
use super::ftl::{objective_rows, Central, EndOptions, FtlLike, FtlOut, ObjectiveFeed};
use super::objectives::DataObjectives;
use super::presenter::Presenter;
use super::race::{RaceActions, RaceInputs};
use super::ChallengeFacts;
use skate_core::challenges::film_run::HudComponent;
use skate_core::challenges::objectives::Event as GroupEvent;
use skate_core::challenges::{Completion, Flow};
use skate_core::living_world::LivingWorldId;
use skate_data::career_rows::{ChallengeFile, Film, Row};

const TPS: i32 = 60;
/// The graph's constants (`freeskate_ol`): the countdown after its delay, the wait after the finish message, the default out of
/// bounds time and countdown delay. [inferred] where the row sets none.
const COUNT_SECONDS: f32 = 3.0;
const END_DELAY_SECONDS: f32 = 2.0;
const DEFAULT_COUNTDOWN_DELAY: f32 = 1.5;
const DEFAULT_OUT_OF_BOUNDS: f32 = 5.0;
const DEFAULT_TIME_LIMIT: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The lot's sign-up scenes, before its first activity.
    SignUp,
    /// Waiting for the teleport to the location to land.
    Placing,
    /// The delay and the count before the run.
    Countdown { left: i32 },
    Running,
    /// The finish message plays; then the end options.
    Ending { left: i32, won: bool },
    /// The highlight reel plays, then the end options.
    Highlight { won: bool },
    Options { won: bool },
    Done,
}

pub struct OtlHost {
    pub id: String,
    file: ChallengeFile,
    groups: Vec<(bool, DataObjectives)>,
    feed: ObjectiveFeed,
    location: [[f32; 4]; 4],
    phase: Phase,
    /// Run ticks left (None: the row has no limit).
    left: Option<i32>,
    placed_asked: bool,
    /// Ticks until the player is put back, and the time they had.
    out_of_bounds: Option<(i32, i32)>,
    pinned: bool,
    started: bool,
    dialog_open: bool,
    last_rows: Vec<super::ftl::ObjectiveHudRow>,
    last_timer: Option<i32>,
    pending_restart: bool,
    pending_abandon: bool,
    /// An accumulation (type 0) with its target score: the points banked by sequences that scored in its volumes so far.
    accumulated: i32,
    markers_shown: Option<Vec<bool>>,
    /// The activity's description text id, said at the countdown (what to do).
    description: Option<String>,
    reel: super::reel::Reel,
    reel_dropped: bool,
    /// The sign-up scenes' presentation, once started.
    sign_up: Option<String>,
}

fn film(file: &ChallengeFile) -> Option<&Film> {
    match &file.row {
        Row::Film(f) => Some(f),
        _ => None,
    }
}

impl OtlHost {
    /// `volumes`: the map's volumes as (name, id) for the objectives' `DISTRICT|name` arguments; `location`: the activity's sign-up
    /// locator (retail's `Location`: where the player is put).
    pub fn new(file: &ChallengeFile, volumes: Vec<(String, u64)>, trick_groups: super::objectives::TrickGroups, location: [[f32; 4]; 4],
               description: Option<String>, lot_seen: bool) -> Result<Self, String> {
        let f = film(file).ok_or_else(|| format!("{}: not an own the lot activity", file.id))?;
        let mut volumes = volumes;
        volumes.extend(f.base.objective_volumes.iter().map(|v| (v.name.clone(), v.id)));
        let owned = DataObjectives::new(file, &f.base.owned, volumes, trick_groups).map_err(|e| format!("{}: its objectives do not load ({e})", file.id))?;
        Ok(Self {
            id: file.id.clone(),
            file: file.clone(),
            groups: vec![(false, owned)],
            feed: ObjectiveFeed::default(),
            location,
            phase: if f.sign_up_events.is_empty() || lot_seen { Phase::Placing } else { Phase::SignUp },
            sign_up: None,
            left: None,
            placed_asked: false,
            out_of_bounds: None,
            pinned: true,
            started: false,
            dialog_open: false,
            last_rows: Vec::new(),
            last_timer: None,
            pending_restart: false,
            pending_abandon: false,
            accumulated: 0,
            markers_shown: None,
            description,
            reel: Default::default(),
            reel_dropped: false,
        })
    }

    fn row(&self) -> &Film {
        film(&self.file).expect("an own the lot activity row")
    }

    fn secs(seconds: f32) -> i32 {
        (seconds * TPS as f32).round() as i32
    }

    /// The setup again (a retry): the objectives reset, the player back, the count.
    fn reset(&mut self) {
        for (_, g) in &mut self.groups {
            g.reset_only();
        }
        self.phase = Phase::Placing;
        self.placed_asked = false;
        self.out_of_bounds = None;
        self.pinned = true;
        self.dialog_open = false;
        self.left = None;
        self.accumulated = 0;
    }

    /// The accumulation's target score (type 0 with a score): retail's global points objective is not in the export, so the
    /// score is kept here: every clean sequence that satisfies the volumes' objective adds its score (the objective is then
    /// armed again), and the activity is owned at the target.
    fn target(&self) -> Option<i32> {
        let f = self.row();
        f.target_score.filter(|_| f.activity_type == Some(0))
    }

    fn won(&self) -> bool {
        match self.target() {
            Some(target) => self.accumulated >= target,
            None => self.groups[0].1.states().iter().all(|s| matches!(s, skate_core::challenges::objectives::State::Complete)),
        }
    }

    fn end_options(&mut self, won: bool, out: &mut FtlOut) {
        out.dialog = Some(EndOptions { won, killed: false });
        self.dialog_open = true;
        self.phase = Phase::Options { won };
    }

    fn central(&self, out: &mut FtlOut, text: &str, modified: bool) {
        out.central.push(Central { text: text.to_owned(), modified, args: None });
    }
}

impl FtlLike for OtlHost {
    fn take_markers(&mut self) -> Option<Vec<super::race::GatePlacement>> {
        let f = &film(&self.file).expect("an own the lot activity row").base;
        let sets: Vec<_> = self.groups.iter().map(|(_, g)| (&f.owned, g)).collect();
        super::ftl::objective_markers(&sets, &f.markers, &mut self.markers_shown)
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn volumes(&self) -> Vec<&skate_data::career_rows::Volume> {
        let f = &self.row().base;
        f.boundary.iter().chain(f.end_volume.iter()).chain(f.objective_volumes.iter()).collect()
    }

    fn log_start(&self, out: &mut FtlOut) {
        let f = self.row();
        out.log.push(format!("{} start: type {:?} limit {:?} boundary {:?} objectives {}", self.id, f.activity_type, f.time_limit,
            f.base.boundary.as_ref().map(|v| v.name.as_str()), self.groups[0].1.states().len()));
    }

    fn player_pinned(&self) -> bool {
        self.pinned
    }

    fn follow_ids(&self) -> &[u32] {
        &[]
    }

    fn leader_ids(&self) -> Vec<(u32, Option<LivingWorldId>)> {
        Vec::new()
    }

    fn leaders_placed(&mut self, _: &[(u32, Option<LivingWorldId>)]) {}

    fn take_actions(&mut self) -> RaceActions {
        RaceActions::default()
    }

    fn end_choice(&mut self, choice: skate_core::challenges::end_dialog::Action) {
        use skate_core::challenges::end_dialog::Action;
        let Phase::Options { won } = self.phase else { return };
        if !self.dialog_open {
            return;
        }
        match choice {
            Action::Continue | Action::MoreActivities => {
                self.dialog_open = false;
                self.phase = Phase::Done;
                let _ = won;
            }
            Action::Retry { .. } => self.pending_restart = true,
            _ => {}
        }
    }

    fn restart(&mut self) {
        self.reel_dropped = self.reel.playing();
        self.pending_restart = true;
    }

    fn reel_shown(&mut self) {
        self.reel.shown();
    }
    fn reel_skipped(&mut self) {
        self.reel.skip();
    }
    fn highlight_windows(&self) -> Vec<(u64, u64)> {
        self.reel.windows().collect()
    }

    fn abandon(&mut self) {
        self.reel_dropped = self.reel.playing();
        self.pending_abandon = true;
    }

    fn step(&mut self, facts: &ChallengeFacts, _inputs: &RaceInputs, presenter: &mut Presenter, out: &mut FtlOut) {
        out.static_amount = 0.0;
        if self.phase == Phase::Done && out.finished.is_some() {
            return;
        }
        self.reel.track(facts.tick, facts.in_sequence);
        if std::mem::take(&mut self.reel_dropped) {
            out.reel.over |= self.reel.stop(presenter);
        }
        let f = self.row().clone();
        let delay = f.base.countdown_delay.unwrap_or(DEFAULT_COUNTDOWN_DELAY);
        if std::mem::take(&mut self.pending_abandon) {
            self.dialog_open = false;
            self.phase = Phase::Done;
        }
        if std::mem::take(&mut self.pending_restart) {
            self.reset();
        }
        if self.phase != Phase::Running {
            self.feed.idle(&mut self.groups, facts);
        }
        match self.phase {
            // `freeskate_ol` show_nis (offline, the lot's discovery status not SeenIntro): the lot's sign-up scenes, then the
            // status, then the setup. A scene that cannot be shown is over at once.
            Phase::SignUp => {
                let started = match self.sign_up.clone() {
                    Some(group) => Some(group),
                    None => {
                        self.sign_up = super::ftl::start_intro(presenter, &self.id, &f.sign_up_events, &mut out.log);
                        self.sign_up.clone()
                    }
                };
                let _ = presenter.update(1.0 / 60.0);
                if started.is_none_or(|g| presenter.take_finished(&g)) {
                    self.sign_up = None;
                    out.lot_seen = f.lot.clone();
                    self.phase = Phase::Placing;
                }
            }
            Phase::Placing => {
                if !self.placed_asked {
                    // RepositionAI(player, Location)
                    out.teleport = Some(self.location);
                    self.placed_asked = true;
                } else if !facts.teleport_pending {
                    self.phase = Phase::Countdown { left: Self::secs(delay + COUNT_SECONDS) };
                    out.hud.push((HudComponent::Countdown, true));
                    out.hud.push((HudComponent::Objective, true));
                    if let Some(text) = self.description.clone() {
                        self.central(out, &text, false);
                    }
                    out.log.push(format!("{} countdown", self.id));
                }
            }
            Phase::Countdown { left } => {
                if left <= 1 {
                    self.phase = Phase::Running;
                    self.pinned = false;
                    self.left = Some(Self::secs(f.time_limit.filter(|t| *t > 0.0).unwrap_or(DEFAULT_TIME_LIMIT)));
                    for (_, g) in &mut self.groups {
                        g.activate_flow();
                    }
                    out.hud.push((HudComponent::Countdown, false));
                    out.hud.push((HudComponent::Timer, true));
                    out.log.push(format!("{} run: objectives {:?}", self.id, self.groups[0].1.states()));
                } else {
                    self.phase = Phase::Countdown { left: left - 1 };
                }
            }
            Phase::Running => {
                // the boundary: leaving it starts the out of bounds timer, coming back stops it
                let boundary = f.base.boundary.as_ref().map(|v| v.id);
                for e in facts.volumes.iter().filter(|e| Some(e.volume) == boundary) {
                    if e.entered {
                        self.out_of_bounds = None;
                    } else {
                        let time = Self::secs(f.out_of_bounds_time.unwrap_or(DEFAULT_OUT_OF_BOUNDS));
                        self.out_of_bounds = Some((time, time));
                        // triggerexitcollision: ShowCentralMessage(CentralMessageHALIDReturnToChallengeArea)
                        let text = f.base.central_messages.iter().find(|(k, _)| k == "return_to_area").map_or(super::ots::RETURN_TO_AREA, |(_, t)| t.as_str());
                        self.central(out, text, false);
                    }
                }
                if let Some((left, time)) = self.out_of_bounds {
                    if left <= 1 {
                        self.out_of_bounds = None;
                        out.teleport = Some(self.location);
                    } else {
                        self.out_of_bounds = Some((left - 1, time));
                        // Effects.StartEffect(OOB, OutOfBoundsTime): the static grows until the player is put back
                        out.static_amount = 1.0 - (left - 1) as f32 / time.max(1) as f32;
                    }
                }
                let fed = self.feed.step(&mut self.groups, facts, [None; 4], true);
                let mut finished = false;
                let target = self.target();
                for (_, e) in fed {
                    match e {
                        GroupEvent::Completed(o) => out.log.push(format!("{} objective {o} complete", self.id)),
                        GroupEvent::AllComplete => match target {
                            Some(target) => {
                                let score: i32 = facts.banked.iter().filter(|b| !b.wiped_out).map(|b| b.score).sum();
                                self.accumulated += score;
                                out.log.push(format!("{} accumulated {}/{target} (+{score})", self.id, self.accumulated));
                                if self.accumulated >= target {
                                    finished = true;
                                } else {
                                    // armed again for the next line
                                    for (_, g) in &mut self.groups {
                                        g.reset_only();
                                        g.activate_flow();
                                    }
                                }
                            }
                            None => finished = true,
                        },
                        _ => {}
                    }
                }
                if let Some(left) = self.left {
                    self.left = Some(left - 1);
                }
                if finished {
                    self.central(out, "ID_CHALLENGE_FREESKATEACTIVITY_GAP_YOUFINISHED", false);
                    out.log.push(format!("{} finished with {} ticks left", self.id, self.left.unwrap_or(0)));
                    self.phase = Phase::Ending { left: Self::secs(END_DELAY_SECONDS), won: true };
                } else if self.left.is_some_and(|l| l <= 0) {
                    out.log.push(format!("{} time up", self.id));
                    self.phase = Phase::Ending { left: Self::secs(END_DELAY_SECONDS), won: false };
                }
            }
            Phase::Ending { left, won } => {
                if left <= 1 {
                    // `freeskate_ol`'s highlight state: C.HighlightDefinition ending at the last frame (the rows without a
                    // definition keep nothing: the reel is over at once), then the results.
                    out.hud.push((HudComponent::Timer, false));
                    self.pinned = true;
                    self.reel.highlights.clear();
                    if let Some(h) = f.highlight.as_ref().map(|h| h.definition()) {
                        let now = self.reel.now;
                        self.reel.add(&h, false, now, 0.0, 0.0);
                    }
                    let next = self.reel.play(&self.id, presenter, true);
                    if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) {
                        self.end_options(won, out);
                    } else {
                        self.phase = Phase::Highlight { won };
                    }
                } else {
                    self.phase = Phase::Ending { left: left - 1, won };
                }
            }
            Phase::Highlight { won } => {
                let next = self.reel.step(&self.id, presenter);
                if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) {
                    self.end_options(won, out);
                }
            }
            Phase::Options { .. } => {}
            Phase::Done => {}
        }
        if self.phase == Phase::Done {
            // the result: owned when every objective completed, else the run failed
            let won = self.won();
            out.finished = Some(if won { Completion::Owned } else { Completion::Abandoned });
            self.started = false;
            return;
        }
        self.started = true;
        out.timer_ticks = self.left.map(|l| l.max(0)).filter(|_| matches!(self.phase, Phase::Running | Phase::Ending { .. }));
        if out.timer_ticks != self.last_timer {
            self.last_timer = out.timer_ticks;
        }
        let mut rows = objective_rows(&f.base.owned, &self.groups);
        if let (Some(target), Some(first)) = (self.target(), rows.first_mut()) {
            // the accumulation shows its score against the target in the row's title: the counter field is narrow (the digits
            // overlapped the text on the device, 3 Dec)
            (first.kind, first.value, first.title, first.title_arg) = (1, String::new(), format!("#Target Score: {} / {target}", self.accumulated), None);
        }
        if rows != self.last_rows {
            self.last_rows = rows.clone();
            out.objectives = Some(rows);
        }
    }

    fn result(&self) -> Flow {
        if self.won() { Flow::Win } else { Flow::Lose }
    }
}
