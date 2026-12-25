//! The Hall of Meat challenges in play (Phase 5 CH; upstream `hom_host.rs`, doc 42 "Hall of Meat"): a `hall_of_meats` row
//! from `career.pak` runs on the core's `HomRun` (the retail hom_challenge graph, research b1005). The rows share the
//! films' reader and objective groups; the bail's score comes from the career stats tracker (final at the bail's
//! close, handed over in the facts). One call per sim tick; the output goes through [`FtlOut`] like the other hosts.
//!
//! Not retail yet, as upstream: the stored result (every run is a first attempt), the highlight reel (the best bail's
//! clip: answered at once), the DPO bar and the homscoring HUD group, the intro NIS and presentation (answered at once),
//! the session marker at the countdown and the pause menu switches.
use super::ftl::{objective_rows, start_intro, Central, EndOptions, FtlLike, FtlOut, ObjectiveFeed};
use super::objectives::DataObjectives;
use super::presenter::Presenter;
use super::race::{RaceActions, RaceInputs};
use super::ChallengeFacts;
use skate_core::challenges::film_run::HudComponent as FilmHud;
use skate_core::challenges::hom_run::{Command, Event, HomRun, HudComponent, Params};
use skate_core::challenges::objectives::Event as GroupEvent;
use skate_core::challenges::{Completion, Flow};
use skate_core::living_world::LivingWorldId;
use skate_data::career_rows::{ChallengeFile, Film, Row};

pub struct HomHost {
    pub id: String,
    file: ChallengeFile,
    run: HomRun,
    /// The owned group, then the killed group when the row has one.
    groups: Vec<(bool, DataObjectives)>,
    feed: ObjectiveFeed,
    evaluating: bool,
    intro_group: Option<String>,
    markers_shown: Option<Vec<bool>>,
    pinned: bool,
    awaiting_teleport: bool,
    dialog_open: bool,
    queued: Vec<Command>,
    bails_seen: u32,
    /// The popup last sent to the HUD.
    popup: Option<skate_core::career_stats::HomPopup>,
    /// The bail's body was at rest on the last tick.
    was_at_rest: bool,
    last_rows: Vec<super::ftl::ObjectiveHudRow>,
    /// C.EndTeleport's target: the challenge's sign-up locator.
    location: Option<[[f32; 4]; 4]>,
    ended: bool,
    /// The best bail's highlight, and the tick the bail in progress began.
    reel: super::reel::Reel,
    reel_dropped: bool,
    bail_begin: u64,
}

fn film(file: &ChallengeFile) -> Option<&Film> {
    match &file.row {
        Row::Film(f) => Some(f),
        _ => None,
    }
}

/// The row's values over the graph's defaults. NOT RETAIL YET (as upstream): the stored result is not read from the
/// career, so every run is a first attempt.
fn params(f: &Film) -> Params {
    let r = Params::retail();
    Params {
        time_limit: f.time_limit.filter(|t| *t > 0.0),
        disable_time_limit_for_single_player: f.disable_time_limit_for_single_player,
        boundary: f.base.boundary.as_ref().map(|v| v.id),
        has_killed_group: !f.base.killed.rows.is_empty(),
        disable_hom: f.disable_hom,
        countdown_delay: f.base.countdown_delay.unwrap_or(r.countdown_delay),
        out_of_bounds_time: f.out_of_bounds_time.unwrap_or(r.out_of_bounds_time),
        owned_display_time: f.owned_display_time.unwrap_or(r.owned_display_time),
        killed_display_time: f.killed_display_time.unwrap_or(r.killed_display_time),
        // the row's intro NIS (Phase 5 CN1)
        intro_presentation: !f.intro.is_empty(),
        ..r
    }
}

fn hud(c: HudComponent) -> Option<FilmHud> {
    match c {
        HudComponent::Objective => Some(FilmHud::Objective),
        HudComponent::Timer => Some(FilmHud::Timer),
        HudComponent::Countdown => Some(FilmHud::Countdown),
        HudComponent::OwnedIt => Some(FilmHud::OwnedIt),
        HudComponent::KilledIt => Some(FilmHud::KilledIt),
        // the minimap and trick display are the free-skate HUD's; the DPO bar is not hosted (NOT RETAIL YET)
        HudComponent::MiniMap | HudComponent::TrickDisplay | HudComponent::Dpo => None,
    }
}

impl HomHost {
    /// `volumes`: the map's volumes as (name, id) for the objectives' `DISTRICT|name` arguments; `location`: the sign-up
    /// locator the run ends at.
    pub fn new(file: &ChallengeFile, volumes: Vec<(String, u64)>, trick_groups: super::objectives::TrickGroups, location: Option<[[f32; 4]; 4]>,
               bails_seen: u32) -> Result<Self, String> {
        let f = film(file).ok_or_else(|| format!("{}: not a Hall of Meat row", file.id))?;
        let mut volumes = volumes;
        volumes.extend(f.base.objective_volumes.iter().map(|v| (v.name.clone(), v.id)));
        let owned = DataObjectives::new(file, &f.base.owned, volumes.clone(), trick_groups.clone()).map_err(|e| format!("{}: its owned objectives do not load ({e})", file.id))?;
        let mut groups = vec![(false, owned)];
        if !f.base.killed.rows.is_empty() {
            if let Ok(killed) = DataObjectives::new(file, &f.base.killed, volumes, trick_groups) {
                groups.push((true, killed));
            }
        }
        // Group +0x218 (82C6CD28: the Hall of Meat playlist type): each bail's score counts toward the points.
        for (_, g) in &mut groups {
            g.count_wipeout_points();
        }
        let mut run = HomRun::new(params(f));
        let queued = run.start();
        Ok(Self {
            id: file.id.clone(),
            file: file.clone(),
            run,
            groups,
            feed: ObjectiveFeed::default(),
            evaluating: false,
            intro_group: None,
            markers_shown: None,
            pinned: false,
            awaiting_teleport: false,
            dialog_open: false,
            queued,
            bails_seen,
            popup: None,
            was_at_rest: false,
            last_rows: Vec::new(),
            location,
            ended: false,
            reel: Default::default(),
            reel_dropped: false,
            bail_begin: 0,
        })
    }

    fn row(&self) -> &Film {
        film(&self.file).expect("a Hall of Meat row")
    }

    fn command(&mut self, c: Command, queue: &mut std::collections::VecDeque<Command>, presenter: &mut Presenter, out: &mut FtlOut) {
        match c {
            Command::PinPlayer(on) => self.pinned = on,
            Command::CreateHud => queue.extend(self.run.handle(Event::HudLoaded)),
            Command::EnterNis => queue.extend(self.run.handle(Event::NisComplete)),
            // The intro (the row's NIS flythrough); the outro has none.
            Command::StartPresentation(skate_core::challenges::hom_run::Presentation::Intro) => {
                let list = film(&self.file).map(|f| f.intro.clone()).unwrap_or(skate_data::career_rows::EventList::Count(0));
                self.intro_group = start_intro(presenter, &self.id, &list, &mut out.log);
                if self.intro_group.is_none() {
                    queue.extend(self.run.handle(Event::PresentationFinished));
                }
            }
            Command::StartPresentation(_) => queue.extend(self.run.handle(Event::PresentationFinished)),
            Command::RepositionToStart => {
                let f = &self.row().base;
                out.teleport = Some(f.slots.first().copied().unwrap_or(f.start.matrix));
                self.awaiting_teleport = true;
            }
            Command::ResetObjectives => {
                for (_, g) in &mut self.groups {
                    g.reset_only();
                }
            }
            Command::Evaluation(on) => {
                // the run's start activates every objective (hom_challenge's flow mode 0, as the films', b934)
                if on && !self.evaluating {
                    for (_, g) in &mut self.groups {
                        g.activate_flow();
                    }
                }
                self.evaluating = on;
            }
            Command::ShowHud(c, shown) => match hud(c) {
                Some(c) => out.hud.push((c, shown)),
                None => out.log.push(format!("{} ShowHud({c:?}, {shown}) not hosted", self.id)),
            },
            Command::StartCountdownHud { .. } => out.hud.push((FilmHud::Countdown, true)),
            Command::StartTimerHud { .. } => out.hud.push((FilmHud::Timer, true)),
            Command::ReturnToChallengeArea => {
                let text = self.row().base.central_messages.iter().find(|(k, _)| k == "return_to_area").map(|(_, t)| t.clone())
                    .unwrap_or_else(|| super::ots::RETURN_TO_AREA.into());
                out.central.push(Central { text, modified: false, args: None });
            }
            // HUD2.ShowCentralMessage(C.ModifiedCentralMessageHALIDScoredLow, red) (didnotgetenoughpoints@19-25)
            Command::ScoredLow => match self.row().base.central_messages.iter().find(|(k, _)| k == "scored_low") {
                Some((_, text)) => out.central.push(Central { text: text.clone(), modified: true, args: None }),
                None => out.log.push(format!("{} ScoredLow: no text id in the export (Refresh Game Files)", self.id)),
            },
            Command::OpenContinueRetry => {
                let result = self.run.competitor().result;
                let (won, killed) = (result != Completion::Abandoned, result == Completion::Killed);
                out.log.push(format!("{} end options won={won} killed={killed} best bail {}", self.id, self.run.competitor().highest_score));
                out.dialog = Some(EndOptions { won, killed });
                self.dialog_open = true;
            }
            Command::EndTeleport => {
                if let Some(at) = self.location {
                    out.teleport = Some(at);
                }
            }
            // The best bail's clip: from the bail's first frame to now with C.HighlightDefinition's own lead and tail; without
            // one, the last 180 frames (HomRun's commands, research b1005).
            Command::HighlightFromBail | Command::HighlightFromDefinition => {
                let begin = if c == Command::HighlightFromBail { self.bail_begin } else { self.reel.now.saturating_sub(180) };
                if let Some(h) = self.row().highlight.as_ref().map(|h| h.definition()) {
                    let kept = self.reel.replace(&h, begin);
                    out.log.push(format!("{} highlight ({c:?}) from {begin} to {}: kept {kept}", self.id, self.reel.now));
                }
            }
            Command::RemoveAllHighlights => self.reel.highlights.clear(),
            Command::PlayHighlightReel => {
                let next = self.reel.play(&self.id, presenter, true);
                if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) {
                    queue.extend(self.run.handle(Event::HighlightReelComplete));
                }
            }
            Command::Complete(c) => {
                out.finished = Some(c);
                presenter.manager.remove_owner(&self.id, &mut presenter.handlers);
                self.ended = true;
            }
            other => out.log.push(format!("{} {other:?}", self.id)),
        }
    }
}

impl FtlLike for HomHost {
    fn take_markers(&mut self) -> Option<Vec<super::race::GatePlacement>> {
        let f = &film(&self.file).expect("a Hall of Meat row").base;
        let sets: Vec<_> = self.groups.iter().map(|(killed, g)| (if *killed { &f.killed } else { &f.owned }, g)).collect();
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
        out.log.push(format!("{} start: limit {:?} boundary {:?} groups {} (killed it: {})", self.id, f.time_limit, f.base.boundary.as_ref().map(|v| v.name.as_str()),
            self.groups.len(), self.groups.iter().any(|g| g.0)));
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
        if !self.dialog_open {
            return;
        }
        let event = match choice {
            Action::Continue => Event::Continue,
            Action::Retry { .. } => Event::Retry,
            _ => return,
        };
        self.dialog_open = false;
        self.queued.extend(self.run.handle(event));
    }

    fn restart(&mut self) {
        self.dialog_open = false;
        self.reel_dropped = self.reel.playing();
        self.queued.extend(self.run.handle(Event::Restart));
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
        self.queued.extend(self.run.handle(Event::Abandon));
    }

    fn step(&mut self, facts: &ChallengeFacts, inputs: &RaceInputs, presenter: &mut Presenter, out: &mut FtlOut) {
        let _ = inputs;
        if self.ended {
            return;
        }
        let mut commands = std::mem::take(&mut self.queued);
        self.reel.track(facts.tick, facts.in_sequence);
        if std::mem::take(&mut self.reel_dropped) {
            out.reel.over |= self.reel.stop(presenter);
        }
        let next = self.reel.step(&self.id, presenter);
        if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) {
            commands.extend(self.run.handle(Event::HighlightReelComplete));
        }
        let _ = presenter.update(1.0 / 60.0);
        if let Some(group) = self.intro_group.clone() {
            if presenter.take_finished(&group) {
                self.intro_group = None;
                commands.extend(self.run.handle(Event::PresentationFinished));
            }
        }
        // The player's volumes (the boundary) and the bail: Wipeout as it opens, WipeoutOver with its score once the
        // career stats closed it (the score is final at close, b880 section 1.1).
        for e in facts.volumes.iter().filter(|e| !e.entered) {
            commands.extend(self.run.handle(Event::TriggerExit { volume: e.volume }));
        }
        for e in facts.volumes.iter().filter(|e| e.entered) {
            commands.extend(self.run.handle(Event::TriggerEnter { volume: e.volume }));
        }
        if facts.state_id == 300 && self.feed.last_state() != 300 {
            out.log.push(format!("{} bail begins", self.id));
            self.bail_begin = facts.tick;
            commands.extend(self.run.handle(Event::Wipeout));
        }
        // The body at rest (the wipeout's auto-reset): the restart teleport goes now.
        let at_rest = facts.state_id == 300 && facts.wipeout_over;
        if at_rest && !self.was_at_rest {
            out.log.push(format!("{} bail body at rest", self.id));
            commands.extend(self.run.handle(Event::BodyAtRest));
        }
        self.was_at_rest = at_rest;
        if facts.bails_closed != self.bails_seen {
            self.bails_seen = facts.bails_closed;
            out.log.push(format!("{} bail closed: score {}", self.id, facts.bail_score));
            commands.extend(self.run.handle(Event::WipeoutOver { score: facts.bail_score as i32 }));
        }
        if facts.markers.contains(&true) {
            commands.extend(self.run.handle(Event::UseMarker));
        }
        // The objective groups: the shared feed, one evaluation per 60 Hz tick.
        let fed = self.feed.step(&mut self.groups, facts, [None; 4], self.evaluating);
        let killed_of: Vec<bool> = self.groups.iter().map(|g| g.0).collect();
        for (i, e) in fed {
            let killed = killed_of[i];
            match e {
                GroupEvent::Completed(o) => {
                    out.log.push(format!("{} objective {o} complete (killed it group: {killed})", self.id));
                    commands.extend(self.run.handle(Event::ObjectiveComplete));
                }
                GroupEvent::AllComplete => {
                    out.log.push(format!("{} all objectives complete (killed it group: {killed})", self.id));
                    commands.extend(self.run.handle(Event::AllObjectivesComplete { killed }));
                }
                _ => {}
            }
        }
        if self.awaiting_teleport && !facts.teleport_pending {
            self.awaiting_teleport = false;
            commands.extend(self.run.handle(Event::TeleportFinished));
        }
        commands.extend(self.run.tick());
        let mut guard = 0;
        let mut queue: std::collections::VecDeque<Command> = commands.into();
        while let Some(c) = queue.pop_front() {
            guard += 1;
            if guard > 256 {
                out.log.push(format!("{}: command loop cut at 256", self.id));
                break;
            }
            self.command(c, &mut queue, presenter, out);
        }
        out.timer_ticks = self.run.time_left_ticks();
        // The popup follows the bail while the run counts it.
        let popup = facts.bail_popup.as_ref().filter(|_| self.evaluating && !self.ended);
        if popup != self.popup.as_ref() {
            self.popup = popup.cloned();
            out.popup = Some(self.popup.clone());
        }
        let rows = objective_rows(&self.row().base.owned, &self.groups);
        if rows != self.last_rows {
            self.last_rows = rows.clone();
            out.objectives = Some(rows);
        }
    }

    fn result(&self) -> Flow {
        match self.run.result() {
            Completion::Abandoned => Flow::Lose,
            _ => Flow::Win,
        }
    }
}
