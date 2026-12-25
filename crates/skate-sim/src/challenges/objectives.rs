//! A running challenge's objectives from the baked rows (Phase 5 C7; upstream `challenge_objectives.rs` `DataObjectives`,
//! doc 42 "Decision: objectives as data, not Lua"): a `career.pak` row's objective set (activation mode, trigger bytes,
//! the compiled completion and PointsValid programs, failure and hint rows) becomes an objective group
//! (`skate_core::challenges::objectives`) whose conditions run through the objective API. The programs are compiled at
//! bake time, so nothing here parses JSON. Own the spot's native check (`ots.rs` `Objectives`) is the fallback for a
//! row whose set does not load.
use skate_core::challenges::api::{DmoFacts, FlowCommand, ObjectiveApi, SkaterFacts};
use skate_core::challenges::objectives::{Activation, Conditions, Context, Definition, Event, Group, Message, Objective, State, MASK_BYTES};
use skate_core::challenges::predicate::{condition, Program, Value};
use skate_data::career_rows::{ChallengeFile, ObjectiveSet};
use skate_data::objective_program::Names;
use std::collections::{BTreeMap, BTreeSet};

pub type TrickGroups = std::sync::Arc<BTreeMap<u64, BTreeSet<u64>>>;

/// eTriggerActivationMode to the group's modes (b864). Modes 1 and 2 / 3 without their activation volume read as
/// immediate [inferred]; own the spot uses 0 and 5.
fn activation(mode: u32) -> Activation {
    match mode {
        4 => Activation::Wipeout,
        5 => Activation::Sequence,
        _ => Activation::Immediate,
    }
}

fn trick_key(name: &str) -> u64 {
    skate_data::attrib_hash::hash(name)
}

/// What a banked sequence did to the group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Banked {
    /// An objective completed (the spot reached in a landed line).
    pub completed: bool,
    pub all_complete: bool,
    pub points: i32,
}

#[derive(Clone, Debug)]
pub struct DataObjectives {
    group: Group,
    /// Rows whose ActivationMode is 1: the ones ActivateChallengeStartObjectives activates (82C61158 reads the row's
    /// attribute d7332063be5cc0eb and activates each objective that holds 1).
    start: Vec<bool>,
    programs: Vec<(Program, Option<Program>)>,
    /// Per objective: its failure rows' programs by row index, the inline ones after the with-events ones (None: the
    /// row never fires).
    failures: Vec<Vec<Option<Program>>>,
    hints: Vec<Vec<Option<Program>>>,
    names: Names,
    vars: Vec<Vec<Value>>,
    globals: Vec<Value>,
    /// The challenge's volumes as (`name`, id) for EnteredVolume's `DISTRICT|name` argument.
    volumes: Vec<(String, u64)>,
    /// The volumes the player is in (IsInVolume), kept ahead of the group's own message handling.
    inside: Vec<u64>,
    /// This tick's skater flags (ObjectiveLocomotion / Wipeout).
    pub skater: SkaterFacts,
    /// Per objective: the "n" its condition last set (SetFractionValue: 82C69418 stores it on the objective, +0x508).
    numerators: Vec<i32>,
    /// Leader.AddFollowIndicator / RemoveFollowIndicator (competitor, on) in call order (follow the leader, C10).
    pub follow_indicator: Vec<(u32, bool)>,
    /// ObjectDropper.SetCatalogFilter / SetCachedOrientation in call order, for the session's Object Dropper.
    pub dropper_requests: Vec<FlowCommand>,
    trick_groups: TrickGroups,
    pub tricks_this_frame: Vec<u64>,
    pub tricks_began: Vec<u64>,
    /// This tick's movable objects (DMOs.*; empty for a challenge without any).
    pub dmos: DmoFacts,
}

struct Eval<'a> {
    programs: &'a [(Program, Option<Program>)],
    failures: &'a [Vec<Option<Program>>],
    hints: &'a [Vec<Option<Program>>],
    names: &'a Names,
    vars: &'a mut [Vec<Value>],
    globals: &'a mut [Value],
    volumes: &'a [(String, u64)],
    inside: &'a [u64],
    statuses: Vec<State>,
    flow: Vec<FlowCommand>,
    /// AwardSequencePointsImmediately calls as (objective index, the line's score).
    awards: Vec<(usize, i32)>,
    /// SetFractionValue calls as (objective index, n).
    fractions: Vec<(usize, i32)>,
    skater: SkaterFacts,
    tricks_this_frame: &'a [u64],
    tricks_began: &'a [u64],
    trick_groups: &'a BTreeMap<u64, BTreeSet<u64>>,
    dmos: &'a DmoFacts,
}

impl Eval<'_> {
    fn run(&mut self, p: &Program, i: usize, o: &Objective, ctx: Context, default: bool) -> bool {
        let volumes = self.volumes;
        let lookup = move |arg: &str| {
            let name = arg.rsplit('|').next().unwrap_or(arg);
            volumes.iter().find(|(n, _)| n == name).map(|(_, id)| *id)
        };
        let before = self.flow.len();
        let mut api = ObjectiveApi {
            names: &self.names.api,
            objective: o,
            ctx,
            volume: &lookup,
            inside: self.inside,
            statuses: &self.statuses,
            flow: &mut self.flow,
            skater: self.skater,
            tricks_this_frame: self.tricks_this_frame,
            tricks_began: self.tricks_began,
            trick_groups: self.trick_groups,
            key: &trick_key,
            dmos: self.dmos,
        };
        let result = condition(p, &mut api, &mut self.vars[i], self.globals, default);
        // AwardSequencePointsImmediately belongs to the objective whose program called it.
        let mut kept = Vec::new();
        for c in self.flow.drain(before..) {
            match c {
                FlowCommand::AwardImmediately { score } => self.awards.push((i, score)),
                FlowCommand::Fraction(n) => self.fractions.push((i, n)),
                other => kept.push(other),
            }
        }
        self.flow.extend(kept);
        result
    }

    /// The rows in order, the first that holds wins (82C75490 / 82C755B8: later rows do not run; they share the
    /// objective's vars).
    fn first_row(&mut self, rows: &[Option<Program>], i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        rows.iter().enumerate().find_map(|(row, p)| p.as_ref().filter(|p| self.run(p, i, o, ctx, false)).map(|_| row))
    }
}

impl Conditions for Eval<'_> {
    fn observe(&mut self, objectives: &[Objective]) {
        self.statuses.clear();
        self.statuses.extend(objectives.iter().map(|o| o.state));
    }
    fn completion(&mut self, i: usize, o: &Objective, ctx: Context) -> bool {
        let programs = self.programs;
        self.run(&programs[i].0, i, o, ctx, true)
    }
    fn points_valid(&mut self, i: usize, o: &Objective, ctx: Context) -> bool {
        let programs = self.programs;
        programs[i].1.as_ref().is_some_and(|p| self.run(p, i, o, ctx, false))
    }
    fn failure(&mut self, i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        let failures = self.failures;
        self.first_row(failures.get(i)?, i, o, ctx)
    }
    fn hint(&mut self, i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        let hints = self.hints;
        self.first_row(hints.get(i)?, i, o, ctx)
    }
}

impl DataObjectives {
    /// The group for one objective set of `file`'s row (own the spot: the owned set). Err when the set uses an API the
    /// game does not have (the row lists it in `unported`): the caller runs the native check.
    pub fn new(file: &ChallengeFile, set: &ObjectiveSet, volumes: Vec<(String, u64)>, trick_groups: TrickGroups) -> Result<Self, String> {
        if set.rows.is_empty() {
            return Err("no objective rows".into());
        }
        if !set.unported.is_empty() {
            return Err(format!("unported API {:?}", set.unported));
        }
        let names = Names { api: file.api.clone(), vars: file.vars.clone(), globals: file.globals.clone() };
        let mut definitions = Vec::new();
        let (mut programs, mut failures, mut hints) = (Vec::new(), Vec::new(), Vec::new());
        for o in &set.rows {
            let mut mask = [false; MASK_BYTES];
            for (i, on) in o.triggers.iter().take(MASK_BYTES).enumerate() {
                mask[i] = *on;
            }
            definitions.push(Definition { activation: activation(o.activation), mask, failure_first: o.failure_first, completes_group: o.completes_all });
            programs.push((o.condition.clone(), o.points_valid.clone()));
            let mut f: Vec<Option<Program>> = o.failures.iter().map(|r| r.condition.clone()).collect();
            f.extend(o.failures_inline.iter().map(|r| r.condition.clone()));
            failures.push(f);
            hints.push(o.hints.iter().map(|r| r.condition.clone()).collect());
        }
        let vars = vec![vec![Value::Nil; names.vars.len()]; set.rows.len()];
        let globals = vec![Value::Nil; names.globals.len()];
        Ok(Self {
            group: {
                let mut group = Group::new(definitions);
                group.flow = set.flow;
                group.requirement = set.requirement;
                group.master = set.rows.iter().position(|o| o.master);
                group
            },
            start: set.rows.iter().map(|o| o.activation == 1).collect(),
            programs,
            failures,
            hints,
            names,
            vars,
            globals,
            volumes,
            inside: Vec::new(),
            skater: SkaterFacts::default(),
            numerators: Vec::new(),
            follow_indicator: Vec::new(),
            dropper_requests: Vec::new(),
            trick_groups,
            tricks_this_frame: Vec::new(),
            tricks_began: Vec::new(),
            dmos: DmoFacts::default(),
        })
    }

    /// Which volumes the player is in, kept while the objectives are not evaluating (an Object Dropper session, a
    /// closed window): a volume entered then still holds when IsInVolume reads it later.
    pub fn note_volume(&mut self, message: Message) {
        self.group.note_volume(message);
        match message {
            Message::TriggerEnter { volume } if !self.inside.contains(&volume) => self.inside.push(volume),
            Message::TriggerExit { volume } => self.inside.retain(|&v| v != volume),
            _ => {}
        }
    }

    pub fn handle(&mut self, message: Message) -> Vec<Event> {
        match message {
            Message::TriggerEnter { volume } if !self.inside.contains(&volume) => self.inside.push(volume),
            Message::TriggerExit { volume } => self.inside.retain(|&v| v != volume),
            _ => {}
        }
        let statuses = self.group.objectives.iter().map(|o| o.state).collect();
        let mut eval = Eval {
            programs: &self.programs,
            failures: &self.failures,
            hints: &self.hints,
            names: &self.names,
            vars: &mut self.vars,
            globals: &mut self.globals,
            volumes: &self.volumes,
            inside: &self.inside,
            statuses,
            flow: Vec::new(),
            awards: Vec::new(),
            fractions: Vec::new(),
            skater: self.skater,
            tricks_this_frame: &self.tricks_this_frame,
            tricks_began: &self.tricks_began,
            trick_groups: &self.trick_groups,
            dmos: &self.dmos,
        };
        let mut events = self.group.handle_with(message, &mut eval);
        for (i, n) in std::mem::take(&mut eval.fractions) {
            if self.numerators.len() <= i {
                self.numerators.resize(i + 1, 0);
            }
            self.numerators[i] = n;
        }
        for (i, score) in std::mem::take(&mut eval.awards) {
            if let Some(o) = self.group.objectives.get_mut(i) {
                o.points += score;
            }
        }
        for command in std::mem::take(&mut eval.flow) {
            match command {
                FlowCommand::Activate(i) => self.group.activate(i, &mut events),
                FlowCommand::Deactivate(i) => self.group.deactivate(i),
                // ResetAt 82C6F4D0 / ResetAll 82C6F430 both end in the activate pass.
                FlowCommand::Reset(i) => {
                    self.group.reset(i, true);
                    if i < self.group.objectives.len() {
                        self.flow_pass(&mut events);
                    }
                }
                FlowCommand::ResetAll => {
                    self.group.reset_all();
                    self.vars.iter_mut().for_each(|v| v.fill(Value::Nil));
                    self.flow_pass(&mut events);
                }
                FlowCommand::FailAll => self.group.fail_all(&mut events),
                // Kept per objective in `run`.
                FlowCommand::Fraction(..) => {}
                FlowCommand::FollowIndicator { competitor, on } => self.follow_indicator.push((competitor, on)),
                FlowCommand::AwardImmediately { .. } => {}
                c @ (FlowCommand::CatalogFilter(_)
                | FlowCommand::CachedOrientation(_)
                | FlowCommand::Spawn { .. }
                | FlowCommand::LockPiece { .. }
                | FlowCommand::LockVolume { .. }
                | FlowCommand::UnlockAll
                | FlowCommand::Cull { .. }
                | FlowCommand::ClearProps { .. }) => self.dropper_requests.push(c),
            }
        }
        events
    }

    /// A Hall of Meat group: WipeoutOver adds the bail's score (82C6D890).
    pub fn count_wipeout_points(&mut self) {
        self.group.wipeout_points = true;
    }

    /// ResetObjectives: every objective back to the start and activated; the per-line ones wait for the next line's begin.
    pub fn reset(&mut self, requirement: i32) {
        self.numerators.clear();
        self.group.reset_all();
        self.group.requirement = requirement;
        self.vars.iter_mut().for_each(|v| v.fill(Value::Nil));
        self.flow_pass(&mut Vec::new());
    }

    /// A counted grind's length (and its rail) into every active objective (82C74528: last, the line's sum and max).
    pub fn record_grind(&mut self, length: f32, rail: Option<[u64; 2]>) {
        self.group.record_grind(length, rail);
    }

    /// A clean air's spin, body flips and what it did with the objects go into every active objective's record (82C74738: obj+0x470 / +0x474; upstream 91e1d53e / f850698f).
    pub fn record_air(&mut self, spin_degrees: u32, flips: u32, objects: &[skate_core::challenges::objectives::Achievement]) {
        for o in self.group.objectives.iter_mut().filter(|o| o.state == skate_core::challenges::objectives::State::Active) {
            o.records.air_spin_degrees = spin_degrees;
            o.records.air_body_flips = flips;
            for a in objects {
                if !o.records.achievements.contains(a) {
                    o.records.achievements.push(*a);
                }
            }
        }
    }

    /// Reset.ResetAllObjectives (a tutorial's restart; `activate_start` follows): ResetAll 82C6F430 ends in the
    /// activate pass unconditionally.
    pub fn reset_only(&mut self) {
        self.numerators.clear();
        self.group.reset_all();
        self.vars.iter_mut().for_each(|v| v.fill(Value::Nil));
        self.flow_pass(&mut Vec::new());
    }

    /// A challenge start: the activate pass, then ActivateChallengeStartObjectives (82C61158, Ghidra): every
    /// objective whose ActivationMode is 1 goes active.
    pub fn activate_start(&mut self) {
        self.flow_pass(&mut Vec::new());
        for i in 0..self.start.len() {
            if self.start[i] {
                self.group.start_active(i);
            }
        }
    }

    /// The objectives_shared start and re-arm: the group's activate pass (82C6D168) by its ObjectiveFlow (b934 §1):
    /// mode 0 (most films) every objective, so they can be done in any order; modes 1 / 2 a window of rows (the
    /// anywhere films, the career start chain's films and park lessons).
    pub fn activate_flow(&mut self) {
        self.flow_pass(&mut Vec::new());
    }

    fn flow_pass(&mut self, events: &mut Vec<Event>) {
        let [mode, count] = self.group.flow;
        self.group.activate_flow(mode, count, events);
    }

    /// The group's point requirement (an accumulation's target score).
    pub fn set_requirement(&mut self, requirement: i32) {
        self.group.requirement = requirement;
    }

    /// The group's accumulated points (GetGroupAccumulatedPoints).
    pub fn accumulated(&self) -> i32 {
        self.group.accumulated()
    }

    /// The "n" objective `i` last set.
    pub fn numerator(&self, i: usize) -> i32 {
        self.numerators.get(i).copied().unwrap_or(0)
    }

    /// Every objective's state, in row order (the objective HUD's rows; upstream 91e1d53e).
    pub fn states(&self) -> Vec<skate_core::challenges::objectives::State> {
        self.group.objectives.iter().map(|o| o.state).collect()
    }

    /// The graph's ResetObjective(group, i, true, false) on objectivefailed: progress cleared, state kept (b936).
    pub fn reset_one(&mut self, i: usize) {
        self.group.reset(i, false);
    }

    pub fn enter(&mut self, volume: u64) {
        self.handle(Message::TriggerEnter { volume });
    }

    pub fn exit(&mut self, volume: u64) {
        self.handle(Message::TriggerExit { volume });
    }

    /// A line opens (cMsgSequenceBegin, 82C6DA68): the per-line objectives go active, holding the volumes the player is in.
    pub fn begin_line(&mut self) {
        self.handle(Message::SequenceBegin);
    }

    /// A banked sequence (cMsgSequenceComplete).
    pub fn bank(&mut self, score: i32, wiped_out: bool, requirement: i32) -> Banked {
        self.group.requirement = requirement;
        let events = self.handle(Message::SequenceComplete { score, clean: !wiped_out });
        Banked {
            completed: events.iter().any(|e| matches!(e, Event::Completed(_))),
            all_complete: events.contains(&Event::AllComplete),
            points: self.group.accumulated(),
        }
    }
}

/// The player's line as the objective groups hear of it: its begin once when it opens (cMsgSequenceBegin), its complete
/// when it banks. The next one begins with its own first trick, not at the last one's bank: a volume left in between is
/// not of the new line.
#[derive(Clone, Copy, Debug, Default)]
pub struct Line {
    open: bool,
}

impl Line {
    /// This tick's messages in order: before the tick's tricks and airs (a begin, when a line opened), and after them (the
    /// banked lines, with the begin of any that opened and closed inside the tick).
    pub fn step(&mut self, in_sequence: bool, banked: &[super::Banked]) -> (Option<Message>, Vec<Message>) {
        let first = (!self.open && (in_sequence || !banked.is_empty())).then_some(Message::SequenceBegin);
        let mut after = Vec::new();
        for (i, b) in banked.iter().enumerate() {
            if i > 0 {
                after.push(Message::SequenceBegin);
            }
            after.push(Message::SequenceComplete { score: b.score, clean: !b.wiped_out });
        }
        if in_sequence && !banked.is_empty() {
            after.push(Message::SequenceBegin);
        }
        self.open = in_sequence;
        (first, after)
    }
}

#[cfg(test)]
mod real_lesson {
    use super::*;
    use skate_core::challenges::objectives::{Message, State};

    /// Connect the Pipes' last objective on the exported row (skipped without the private export).
    #[test]
    fn the_half_pipe_spin_completes_the_last_objective() {
        let Ok(dir) = std::env::var("CAREER_START_JSON") else { return };
        let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(dir).unwrap()).unwrap();
        let row = doc["tutorials"].as_array().unwrap().iter().find(|t| t["id"] == "tut_skpk_02").unwrap();
        let file = skate_data::career_rows::build("tutorials", row).unwrap();
        let skate_data::career_rows::Row::Tutorial(t) = &file.row else { panic!() };
        let mut names: Vec<(String, u64)> = Vec::new();
        names.extend(file.volumes().iter().map(|v| (v.name.clone(), v.id)));
        let mut o = DataObjectives::new(&file, &t.objectives, names, Default::default()).unwrap();
        for i in 0..3 {
            o.group.objectives[i].state = State::Complete;
        }
        o.group.objectives[3].state = State::Active;
        o.note_volume(Message::TriggerEnter { volume: 0x2c7017060024027a });
        let mut events = Vec::new();
        for _ in 0..3 {
            events.extend(o.handle(Message::Tick { gated: false }));
        }
        o.record_air(360, 0, &[]);
        for _ in 0..5 {
            events.extend(o.handle(Message::Tick { gated: false }));
        }
        println!("{events:?}");
        assert!(events.iter().any(|e| matches!(e, skate_core::challenges::objectives::Event::Completed(3))), "{events:?}");
    }
}
