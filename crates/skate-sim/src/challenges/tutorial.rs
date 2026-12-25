//! Tutorials in play (Phase 5 C8; upstream `tutorial_run.rs`, research b858, doc 42 "Tutorials"): the `tutorials` state
//! machine (`skate_core::challenges::tutorial`) driven by the sim tick's facts, its objectives from the baked row
//! (`objectives.rs`). The intro / outro / restart groups and the failure / hint rows' tips play on the presenter
//! (`presenter.rs`). One call per sim tick (one 60 Hz challenge tick), so there is no frame-rate catch-up as upstream
//! has; the map's volume list is built once at the start, not each frame.
use super::race::GatePlacement;
use super::objectives::{DataObjectives, TrickGroups};
use super::presenter::Presenter;
use super::ChallengeFacts;
use skate_core::challenges::objectives::{Event as GroupEvent, Message};
use skate_core::challenges::tutorial::{Command, Event, Hud, Params, Presentation, Tutorial as Machine};
use skate_core::challenges::Completion;
use skate_core::presentation::{Group, Out, Started};
use skate_data::career_rows::{ChallengeFile, EventList, Row};

/// What the game must do for the run.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Teleport { matrix: [[f32; 4]; 4], offboard: bool },
    Finished(Completion),
    /// Show the end dialog (retail FrontEnd.OpenContinueRetryDialog); tutorials open it as passed (b920).
    OpenEndDialog,
    /// HUD2 show / hide of one of the tutorial's HUD components (ObjectiveHUD, OwnedItHUD; b858 make_hud).
    ShowHud(Hud, bool),
}

/// Off board = on foot (500 biped ground / air, 501, 502 pushing off board); wipeout = 300 (b864 §2.2 / §2.3).
pub fn off_board(state: u32) -> bool {
    matches!(state, 500 | 501 | 502)
}

/// The per-tick extras the facts do not hold.
pub struct Extras {
    /// The player's distance from the row's start locator.
    pub distance: f32,
    /// The end dialog's pick, taken while the run waits in its end options.
    pub end_choice: Option<skate_core::challenges::end_dialog::Action>,
    /// Game seconds this tick (the presenter's clock).
    pub dt: f32,
}

/// One row of the tutorial's objective HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectiveHudRow {
    pub state: i32,
    /// 1 a checkbox row, 0 a counter row showing `value` (retail 82C726E8 / 82664CC8; upstream sends 0 for all).
    pub kind: i32,
    pub value: String,
    pub title: String,
    pub title_arg: Option<String>,
}

pub struct TutorialRun {
    pub id: String,
    file: ChallengeFile,
    machine: Machine,
    objectives: Option<DataObjectives>,
    volumes: Vec<(String, u64)>,
    evaluating: bool,
    awaiting_teleport: bool,
    /// Restart Challenge asked.
    restart_asked: bool,
    /// Which volumes' gates were done at the last [`Self::take_gates`].
    markers_shown: Option<Vec<bool>>,
    practice_released: bool,
    /// A presentation TeleportLocalPlayer move is under way (its event finishes when it is no longer pending).
    presentation_teleport: bool,
    /// The presenter lets the objectives evaluate this tick (the world steps, or EvaluateObjectivesWhileSimPaused).
    eval_open: bool,
    end_open: bool,
    started: bool,
    was_off_board: bool,
    last_state: u32,
    /// The spin of the air in progress (half turns), kept for its landing (GetDegreesOfSpin).
    line: super::objectives::Line,
    air_half_turns: u32,
    air_flips: u32,
    /// The rail of the grind in progress or last ground, for its GrindCompleted ids.
    last_rail: Option<[u64; 2]>,
    /// The current manual's distance, m (speed integrated while it is held).
    manual_distance: f32,
    trick_groups: TrickGroups,
    /// The tutorial's groups on the manager whose finish the state machine waits for.
    waiting: Vec<(String, Presentation)>,
    /// Failure / hint row tips fired this tick, started before the tick's events reach the state machine.
    tips: Vec<(String, Vec<skate_core::presentation::Event>)>,
    pub log: Vec<String>,
}

fn row(file: &ChallengeFile) -> Option<&skate_data::career_rows::Tutorial> {
    match &file.row {
        Row::Tutorial(t) => Some(t),
        _ => None,
    }
}

impl TutorialRun {
    /// `volumes`: the map's trigger volumes as (name, id) for the objectives' `DISTRICT|name` arguments (built once).
    pub fn new(file: ChallengeFile, volumes: Vec<(String, u64)>, trick_groups: TrickGroups) -> Result<Self, String> {
        let t = row(&file).ok_or_else(|| format!("{}: not a tutorial", file.id))?;
        let params = Params {
            intro: !t.intro.is_empty(),
            outro: !t.outro.is_empty(),
            restart: !t.restart.is_empty(),
            ignore_initial_reposition: t.ignore_initial_reposition,
            spawn_offboard: t.spawn_offboard,
        };
        Ok(Self {
            id: file.id.clone(),
            machine: Machine::new(params),
            file,
            objectives: None,
            volumes,
            evaluating: false,
            awaiting_teleport: false,
            restart_asked: false,
            markers_shown: None,
            practice_released: false,
            presentation_teleport: false,
            eval_open: true,
            end_open: false,
            started: false,
            was_off_board: false,
            line: Default::default(),
            air_half_turns: 0,
            air_flips: 0,
            last_rail: None,
            manual_distance: 0.0,
            last_state: 0,
            trick_groups,
            waiting: Vec::new(),
            tips: Vec::new(),
            log: Vec::new(),
        })
    }

    /// skate_vita (Phase 5 C11): a lesson that pins its player (Ollie Timing: two ollies standing, then the gaps) lets
    /// go once its first objective, the practice, is complete. No event of the row's data releases it. [inferred: the
    /// next objective counts gaps across the school]
    pub(crate) fn release_practice(&mut self, presenter: &mut Presenter) {
        use skate_core::challenges::objectives::State as S;
        let pins = self.tutorial().intro.events().iter().any(|e| e.kind == "PinLocalPlayer");
        let done = self.objectives.as_ref().is_some_and(|o| o.states().first() == Some(&S::Complete));
        if pins && done && !self.practice_released {
            presenter.release_hold();
            self.log.push(format!("{} practice done: released", self.id));
        }
        self.practice_released = done;
    }

    /// skate_vita (Phase 5 C11): the markers' ribbons when they changed since the last call: those of the armed and
    /// active objectives (82C73FC8: added in states 2 and 4, removed in every other).
    pub fn take_markers(&mut self) -> Option<Vec<GatePlacement>> {
        use skate_core::challenges::objectives::State as S;
        let states = self.objectives.as_ref()?.states();
        let shown: Vec<bool> = states.iter().map(|s| matches!(s, S::Armed | S::Active)).collect();
        if self.markers_shown.as_ref() == Some(&shown) {
            return None;
        }
        let markers = self.tutorial().objectives.rows.iter().zip(&shown).filter(|(_, shown)| **shown)
            .flat_map(|(row, _)| &row.markers)
            // No box (`half` zero): the ribbon at the marker's own frame and size.
            .map(|m| GatePlacement { key: m.key.clone(), colour: m.colour.clone(), matrix: m.matrix, half: [0.0; 3] })
            .collect();
        self.markers_shown = Some(shown);
        Some(markers)
    }

    /// The objective HUD's rows: the objectives shown in the HUD (DisplayInHUD) by their titles, with the movie's
    /// state numbers (0 failed, 1 complete, 2 inactive or armed, 3 active; upstream 91e1d53e `objective_rows`).
    pub fn objective_rows(&self) -> Vec<ObjectiveHudRow> {
        use skate_core::challenges::objectives::State as S;
        let Some(o) = self.objectives.as_ref() else { return Vec::new() };
        self.tutorial().objectives.rows.iter().zip(o.states()).enumerate().filter(|(_, (r, _))| r.display_in_hud).map(|(i, (r, s))| ObjectiveHudRow {
            kind: i32::from(r.target <= 1),
            // "#%d/%d" (821F5230): the leading # is a literal text, not a string id.
            value: if r.target > 1 { format!("#{}/{}", o.numerator(i), r.target) } else { String::new() },
            state: match s {
                S::Failed => 0,
                S::Complete => 1,
                S::Inactive | S::Armed => 2,
                S::Active => 3,
            },
            title: r.title_id.clone().unwrap_or_else(|| "#OBJECTIVE NOT VALID!".into()),
            title_arg: r.title_arg.clone(),
        }).collect()
    }

    fn tutorial(&self) -> &skate_data::career_rows::Tutorial {
        row(&self.file).expect("a tutorial row")
    }

    /// A park lesson's layout (the career start chain's skate.Park lessons), laid as a film's is.
    pub fn film_setup(&self) -> Option<super::ftl::FilmSetup<'_>> {
        let t = row(&self.file)?;
        t.park_layout.as_ref()?;
        Some(super::ftl::FilmSetup { id: &self.id, start: (&t.start.locator, t.start.matrix), park_layout: t.park_layout.as_deref(), dmos: &t.dmos })
    }

    /// A park lesson's volumes and named locators (Terrain.* calls name them).
    pub fn lesson_world(&self) -> (Vec<super::ArmedVolume>, Vec<(String, [[f32; 4]; 4])>) {
        row(&self.file).map_or_else(Default::default, |t| (t.volumes.iter().map(super::ArmedVolume::from_row).collect(), t.locators.clone()))
    }

    /// The Object Dropper and Terrain requests the lesson's objectives made since the last call.
    pub fn take_dropper_requests(&mut self) -> Vec<skate_core::challenges::api::FlowCommand> {
        self.objectives.as_mut().map(|o| std::mem::take(&mut o.dropper_requests)).unwrap_or_default()
    }

    pub fn persistent(&self) -> bool {
        self.tutorial().persistent
    }

    pub fn start_matrix(&self) -> [[f32; 4]; 4] {
        self.tutorial().start.matrix
    }

    pub fn finished(&self) -> bool {
        self.machine.finished()
    }

    /// Adds one of this tutorial's groups to the manager (owner = the tutorial id). None: nothing to wait for (no events
    /// from a count-only export, or the queue was full).
    fn start_group(&mut self, slot: &str, events: Vec<skate_core::presentation::Event>, presenter: &mut Presenter) -> Option<String> {
        if events.is_empty() {
            return None;
        }
        let id = format!("{}/{slot}", self.id);
        let started = presenter.manager.start(Group { id: id.clone(), owner: self.id.clone(), events });
        self.log.push(format!("{} presentation {id} {started:?}", self.id));
        // Skipped = the same group already plays or is last in the queue: its finish is the one to wait for.
        (started != Started::Dropped).then_some(id)
    }

    fn row_tip(&mut self, kind: &str, objective: usize, index: usize) {
        let set = &self.tutorial().objectives;
        let list: Option<&EventList> = set.rows.get(objective).and_then(|o| {
            let rows = if kind == "failure" { &o.failures } else { &o.hints };
            rows.get(index).map(|r| &r.presentation)
        });
        let events = list.map(EventList::events).unwrap_or_default();
        self.tips.push((format!("obj{objective}/{kind}{index}"), events));
    }

    fn feed(&mut self, message: Message, events: &mut Vec<Event>) {
        if !self.evaluating || !self.eval_open {
            if let Some(objectives) = self.objectives.as_mut() {
                objectives.note_volume(message);
            }
            return;
        }
        let Some(objectives) = self.objectives.as_mut() else { return };
        for e in objectives.handle(message) {
            match e {
                GroupEvent::AllComplete => {
                    self.log.push(format!("{} all objectives complete", self.id));
                    events.push(Event::AllObjectivesComplete);
                }
                GroupEvent::Completed(i) => self.log.push(format!("{} objective {i} complete", self.id)),
                GroupEvent::Activated(i) => self.log.push(format!("{} objective {i} active", self.id)),
                // objectivefailed comes only from a failure row on an active objective (82C6E4B0, research b940); the
                // row's tip group is queued first.
                GroupEvent::FailureCondition { objective, row } => {
                    self.log.push(format!("{} objective {objective} failure row {row}", self.id));
                    self.row_tip("failure", objective, row);
                    events.push(Event::ObjectiveFailed(objective));
                }
                // A hint row plays its presentation only; no message to the tutorial graph (82C755B8, research b942).
                GroupEvent::Hint { objective, row } => {
                    self.log.push(format!("{} objective {objective} hint row {row}", self.id));
                    self.row_tip("hint", objective, row);
                }
                _ => {}
            }
        }
    }

    /// One sim tick: the facts to the objectives, the machine's tick, every command and its immediate reply.
    pub fn step(&mut self, facts: &ChallengeFacts, extras: &Extras, presenter: &mut Presenter) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut commands = Vec::new();
        self.machine.set_distance(extras.distance);
        if !self.started {
            self.started = true;
            commands.extend(self.machine.start());
        }
        let state = facts.state_id;
        let off = off_board(state);
        let in_air = |s: u32| (200..=202).contains(&s);
        let air_completed = in_air(self.last_state) && !in_air(state) && state != 300;
        // The bail opens and closes on the wipeout state's edges: Wipeout arms the mode 4 objectives, WipeoutOver
        // re-arms them (b967 §5 step 1; upstream 91e1d53e `ObjectiveFeed`).
        let bail_opened = state == 300 && self.last_state != 300;
        let bail_closed = state != 300 && self.last_state == 300;
        self.last_state = state;
        self.eval_open = presenter.objectives_evaluate();
        if in_air(state) {
            // The scoring zeroes its count as the landing begins, still in an air state: keep the air's highest.
            self.air_half_turns = self.air_half_turns.max(facts.spin_half_turns);
            self.air_flips = self.air_flips.max(facts.body_flips);
        }
        self.manual_distance = if facts.manual.is_some() { self.manual_distance + facts.speed / 60.0 } else { 0.0 };
        if let Some(o) = self.objectives.as_mut() {
            o.skater = skate_core::challenges::api::SkaterFacts {
                in_sequence: facts.in_sequence,
                sequence_completed: facts.banked.iter().any(|b| !b.wiped_out),
                wiping_out: state == 300,
                wipeout_over: state == 300 && facts.wipeout_over,
                off_board: off,
                went_off_board: off && !self.was_off_board,
                went_on_board: !off && self.was_off_board,
                grinding: (400..=405).contains(&state),
                on_board: !off && state != 300 && state < 700,
                on_ground: (100..=105).contains(&state),
                air_completed,
                in_air: in_air(state),
                right_stick_y: facts.right_stick_y,
                triggers: facts.triggers,
                manual: facts.manual,
                pump_acceleration: facts.pump_acceleration,
                last_pump_user: facts.pump_user,
                grind_rail: facts.grind_rail,
                time_to_grind: facts.time_to_grind,
                board_adjust: facts.board_adjust,
                competitor_distances: [None; 4],
                spin_half_turns: facts.spin_half_turns,
                fakie: facts.fakie,
                switch: facts.switch,
                regular: !facts.goofy,
                bumpers: facts.bumpers,
                sticks: facts.sticks,
                right_stick_x: facts.right_stick_x,
                speed: facts.speed,
                manual_distance: self.manual_distance,
                sequence_score: facts.sequence_score,
                finished_sequence_score: facts.banked.iter().find(|b| !b.wiped_out).map_or(0, |b| b.score),
                // Phase 5 pin 91e1d53e: the Hall of Meat getters. NOT FED YET: the bail pose and the bail record are
                // not in `ChallengeFacts` (false / empty until a host needs them).
                ..Default::default()
            };
            o.tricks_this_frame.clone_from(&facts.done);
            o.tricks_began.clone_from(&facts.began);
            // The park lessons read the Object Dropper and the pieces (ObjectDropper.*, Terrain.*).
            if let Some(t) = row(&self.file).filter(|t| t.park_layout.is_some()) {
                o.dmos = super::ftl::dmo_facts(facts, &t.volumes.iter().collect::<Vec<_>>(), &t.locators);
            }
        }
        self.was_off_board = off;
        let mut events = Vec::new();
        for e in &facts.volumes {
            self.log.push(format!("{} volume {:016x} {}", self.id, e.volume, if e.entered { "entered" } else { "left" }));
        }
        for e in facts.volumes.iter().filter(|e| !e.entered) {
            self.feed(Message::TriggerExit { volume: e.volume }, &mut events);
        }
        for e in facts.volumes.iter().filter(|e| e.entered) {
            self.feed(Message::TriggerEnter { volume: e.volume }, &mut events);
        }
        let (begin, line) = self.line.step(facts.in_sequence, &facts.banked);
        if let Some(m) = begin {
            self.feed(m, &mut events);
        }
        if air_completed {
            self.log.push(format!("{} air completed: {} half turns", self.id, self.air_half_turns));
            // 82C74738: a clean air's spin into every active objective (obj+0x470) before the message's evaluation.
            if let Some(o) = self.objectives.as_mut() {
                o.record_air(self.air_half_turns * 180, self.air_flips, &facts.dmos.last_air);
            }
            self.air_half_turns = 0;
            self.air_flips = 0;
            self.feed(Message::AirCompleted, &mut events);
        }
        if facts.grind_rail.is_some() {
            self.last_rail = facts.grind_rail;
        }
        for &length in &facts.grinds {
            if let Some(o) = self.objectives.as_mut() {
                o.record_grind(length, self.last_rail);
            }
            self.feed(Message::GrindCompleted, &mut events);
        }
        if bail_opened {
            self.feed(Message::Wipeout, &mut events);
        }
        if bail_closed {
            self.feed(Message::WipeoutOver { score: facts.bail_score as i32 }, &mut events);
        }
        for _ in 0..facts.pushes {
            self.feed(Message::SkaterPushed, &mut events);
        }
        for &key in &facts.done {
            self.feed(Message::TrickDone { key }, &mut events);
        }
        for &used in &facts.markers {
            self.feed(if used { Message::MarkerUsed } else { Message::MarkerSet }, &mut events);
        }
        for m in line {
            self.feed(m, &mut events);
        }
        // The objectives evaluate once per 60 Hz challenge tick (a row's own counters keep their time) [inferred:
        // retail's evaluation rate is open, b1006].
        self.feed(Message::Tick { gated: false }, &mut events);
        if self.awaiting_teleport && !facts.teleport_pending {
            self.awaiting_teleport = false;
            events.push(Event::TeleportFinished);
        }
        if let Some(choice) = extras.end_choice.filter(|_| self.end_open) {
            use skate_core::challenges::end_dialog::Action as Pick;
            match choice {
                Pick::Continue => {
                    self.end_open = false;
                    events.push(Event::HudContinue);
                }
                Pick::Retry { .. } => {
                    self.end_open = false;
                    events.push(Event::HudRetry);
                }
                Pick::ChangeDifficulty | Pick::MoreActivities | Pick::Page | Pick::Nothing => {}
            }
        }
        if std::mem::take(&mut self.restart_asked) {
            self.end_open = false;
            events.push(Event::RestartChallenge);
        }
        for (slot, list) in std::mem::take(&mut self.tips) {
            self.start_group(&slot, list, presenter);
        }
        for e in events {
            commands.extend(self.machine.handle(e));
        }
        commands.extend(self.machine.tick());
        let mut guard = 0;
        // The manager runs once per tick on the tick's game time; a group a reply starts gets zero-time passes so
        // instant groups finish in the tick they start, as retail's events with no wait do.
        let mut dt = extras.dt;
        for _pass in 0..8 {
            while !commands.is_empty() && guard < 64 {
                guard += 1;
                let mut replies = Vec::new();
                for c in std::mem::take(&mut commands) {
                    match c {
                        Command::CreateHud => replies.push(Event::HudLoaded),
                        Command::MakeObjectives => {
                            let set = &self.tutorial().objectives;
                            self.objectives = DataObjectives::new(&self.file, set, self.volumes.clone(), self.trick_groups.clone()).ok();
                            if self.objectives.is_none() {
                                self.log.push(format!("{} cannot run its objectives: abandoned", self.id));
                                replies.push(Event::Abandon);
                            }
                        }
                        Command::Evaluation(on) => self.evaluating = on,
                        Command::StartPresentation(p) => {
                            let t = self.tutorial();
                            let (slot, list) = match p {
                                Presentation::Intro => ("intro", &t.intro),
                                Presentation::Outro => ("outro", &t.outro),
                                Presentation::Restart => ("restart", &t.restart),
                            };
                            let events = list.events();
                            match self.start_group(slot, events, presenter) {
                                Some(group) => self.waiting.push((group, p)),
                                None => replies.push(Event::PresentationFinished(p)),
                            }
                        }
                        Command::LoadAssets => replies.push(Event::AssetLoadComplete),
                        Command::Reposition { offboard } => {
                            actions.push(Action::Teleport { matrix: self.start_matrix(), offboard });
                            self.awaiting_teleport = true;
                        }
                        Command::ResetObjectives => {
                            if let Some(o) = self.objectives.as_mut() {
                                o.reset_only();
                            }
                        }
                        Command::ActivateStartObjectives => {
                            if let Some(o) = self.objectives.as_mut() {
                                o.activate_start();
                            }
                        }
                        Command::ResetObjective(i) => {
                            if let Some(o) = self.objectives.as_mut() {
                                o.reset_one(i);
                            }
                        }
                        Command::OpenEndOptions => {
                            self.log.push(format!("{} end options", self.id));
                            self.end_open = true;
                            actions.push(Action::OpenEndDialog);
                        }
                        Command::ShowHud(hud, shown) => actions.push(Action::ShowHud(hud, shown)),
                        Command::Complete(c) => {
                            self.log.push(format!("{} complete {c:?}", self.id));
                            self.cleanup(presenter);
                            actions.push(Action::Finished(c));
                        }
                        other => self.log.push(format!("{} {other:?}", self.id)),
                    }
                }
                for e in replies {
                    commands.extend(self.machine.handle(e));
                }
            }
            for out in presenter.update(std::mem::take(&mut dt)) {
                if let Out::GroupFinished(group) = out {
                    if let Some(i) = self.waiting.iter().position(|(w, _)| *w == group) {
                        let (_, p) = self.waiting.remove(i);
                        commands.extend(self.machine.handle(Event::PresentationFinished(p)));
                    }
                }
            }
            if commands.is_empty() {
                break;
            }
        }
        // TeleportLocalPlayer: the locator from the tutorial's row; done once the move is no longer pending (the
        // transition end, 8257A7D8). A name the row does not have is logged and done at once.
        if let Ok(mut t) = presenter.teleport.lock() {
            if let Some(name) = t.request.take() {
                match self.tutorial().locator(&name) {
                    Some(matrix) => {
                        self.log.push(format!("{} presentation teleport to {name} ({:.1}, {:.1}, {:.1})", self.id, matrix[3][0], matrix[3][1], matrix[3][2]));
                        actions.push(Action::Teleport { matrix, offboard: self.tutorial().spawn_offboard });
                        self.presentation_teleport = true;
                    }
                    None => {
                        self.log.push(format!("{} presentation teleport: no locator {name} in the row", self.id));
                        t.finished = true;
                    }
                }
            } else if self.presentation_teleport && !facts.teleport_pending {
                self.presentation_teleport = false;
                t.finished = true;
            }
        }
        actions
    }

    /// The tutorial's groups leave the manager (retail's challenge cleanup, 82DBA8F8): the running event stops.
    fn cleanup(&mut self, presenter: &mut Presenter) {
        presenter.manager.remove_owner(&self.id, &mut presenter.handlers);
        presenter.reset_callout();
        presenter.reset_sim();
        self.waiting.clear();
        self.tips.clear();
    }

    /// The pause menu's Restart Challenge, taken on the next step.
    pub fn restart(&mut self) {
        self.restart_asked = true;
    }

    pub fn abandon(&mut self, presenter: &mut Presenter) -> Vec<Action> {
        let mut out = Vec::new();
        for c in self.machine.handle(Event::Abandon) {
            if let Command::Complete(r) = c {
                out.push(Action::Finished(r));
            }
        }
        self.cleanup(presenter);
        out
    }
}

#[cfg(test)]
pub(crate) mod tests;
