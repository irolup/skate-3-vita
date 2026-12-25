//! Races in play (Phase 5 C9; upstream `race_host.rs` and `race_ai_host.rs`): a race row from `career.pak` runs through
//! `skate_core::challenges::race_run` with the race tracker and its AI racers. The racers are line puppets of the living
//! world (replay tier): this module decides what the world must do for them (spawn on the race's lines at the start
//! slots, hold them pinned, pace them with the clock, release them at GO) and reads where they are; `Session` carries it
//! out (`RaceActions`) and answers with the positions (`RaceInputs`). One call per sim tick.
use super::{ArmedVolume, ChallengeFacts};
use skate_core::challenges::race::{Course, RaceTracker, RaceTuning};
use skate_core::challenges::race_ai::{self, BandTuning, RacerAi};
use skate_core::challenges::race_run::{Banner, Command, Event, Params, RaceRun, State};
use super::contest::TeamBoard;
use super::teams::{self, TeamFacts};
use skate_core::challenges::results::{race_results, ResultsRules, ResultsView, Standing, TeamResultsView, TeamRow, LAYOUT_PLACE_NAME_SCORE_TIME};
use skate_core::challenges::timers::TICKS_PER_SECOND;
use skate_core::challenges::Completion;
use skate_core::living_world::LivingWorldId;
use skate_data::career_rows::{ChallengeFile, Heat, Row};
use std::collections::BTreeMap;

pub const PLAYER: u32 = 0;
/// C.PlaceHigherToWin: the places that win the race (retail 1; end_heat@213-244).
const PLACE_TO_WIN: u32 = 1;

/// What the world gives the race each tick.
#[derive(Default)]
pub struct RaceInputs {
    /// Each racer's deck position (the racer id, 1..), for the racers that stand in the world.
    pub positions: BTreeMap<u32, [f32; 3]>,
    pub world_tick: u64,
    /// The tricks the racers / riders started this tick (contests and the 1-Up score them).
    pub tricks: Vec<super::rider_lines::RiderTrick>,
}

/// A racer to stand on its start slot.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceRacer {
    pub id: u32,
    /// The living world's character (look) key it rides as.
    pub character: String,
    pub slot: [[f32; 4]; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClockUpdate {
    pub npc: LivingWorldId,
    pub held: u64,
    pub extra: i64,
    pub moving: bool,
    pub scale: f32,
}

/// What the session must do for the racers this tick.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct RaceActions {
    /// The race's AI line set (bytes of `career.pak`'s `paths/ch_<race>.bin`) to add to the NPC lines, or drop again.
    pub merge: Option<(Vec<u8>, bool)>,
    /// Stand these racers on their slots (despawning any `despawn` first); `valid` = the heat's allowed lines.
    pub place: Option<Vec<PlaceRacer>>,
    pub despawn: Vec<LivingWorldId>,
    /// Move these racers (already in the world, by world id) to their slots instead of spawning new ones (a contest's next round).
    pub reposition: Option<Vec<(u32, LivingWorldId, [[f32; 4]; 4])>>,
    pub clocks: Vec<ClockUpdate>,
    /// The racers' line filter: the heat's lines (None: every line of the set).
    pub scripted_lines: Option<Option<Vec<[u8; 16]>>>,
}

/// One row of the leaderboard (refreshed once a second).
#[derive(Clone, Debug, PartialEq)]
pub struct LeaderRow {
    pub id: u32,
    pub rank: i32,
    pub finished: bool,
    pub time: f32,
}

/// One gate of the minimap group: the next gates of the shown leg and its finish (retail's MiniMapManager group C).
#[derive(Clone, Debug, PartialEq)]
pub struct GateIcon {
    pub id: String,
    /// The leg's finish (the checkpoint record) rather than a gate.
    pub finish: bool,
    /// World position on the ground plane (x, z).
    pub position: [f32; 2],
}

/// The gates' indicator row (the races' and the tutorials').
pub(crate) const GATE_INDICATOR: &str = "Hash_624E29026A97C02E";

/// One gate (or finish) ribbon: its indicator row and colour names as exported, the box frame (rows right, up, forward,
/// centre) and the box's half extents the ribbon is fitted to (upstream `race_host::gate_ribbons`).
#[derive(Clone, Debug, PartialEq)]
pub struct GatePlacement {
    pub key: String,
    pub colour: Option<String>,
    pub matrix: [[f32; 4]; 4],
    pub half: [f32; 3],
}

/// What a tick of the race tells the game besides the world actions.
#[derive(Default, Debug)]
pub struct RaceOut {
    /// The run's commands the HUD and the audio act on, in order (the world ones are handled here).
    pub commands: Vec<Command>,
    /// The player's place now (for the position DPO), when a pass timer update asked.
    pub place: Option<u32>,
    pub teleport: Option<[[f32; 4]; 4]>,
    pub results: Option<(ResultsView, bool, bool)>,
    /// A team race's results, with `results`.
    pub team_results: Option<Box<TeamResultsView>>,
    pub finished: Option<Completion>,
    pub best_time: Option<f32>,
    pub music: Vec<u8>,
    pub leaderboard: Option<Vec<LeaderRow>>,
    /// The race timer's ticks while it shows, the countdown's whole seconds (0 = GO) while it shows.
    pub timer_ticks: Option<i32>,
    pub countdown: Option<i32>,
    /// The gates now shown (leg, how many the player passed), when they changed.
    pub gates: Option<(Option<usize>, usize)>,
    /// The minimap's gate icons, whenever the gates change (empty: none).
    pub gate_icons: Option<Vec<GateIcon>>,
    /// The gate ribbons shown (the shown leg's, with the finish's), set when the gates show; empty removes them.
    pub ribbons: Option<Vec<GatePlacement>>,
    pub log: Vec<String>,
}

impl RaceOut {
    pub fn clear(&mut self) {
        let keep = (self.timer_ticks, self.countdown);
        *self = Self::default();
        (self.timer_ticks, self.countdown) = keep;
    }
}

struct Racer {
    ai: RacerAi,
    character: String,
    name: String,
    npc: Option<LivingWorldId>,
    leg: usize,
    split: usize,
    carry: f32,
}

pub struct RaceHost {
    pub id: String,
    pub title_id: Option<String>,
    file: ChallengeFile,
    run: RaceRun,
    tracker: RaceTracker,
    racers: Vec<Racer>,
    pack: Option<Vec<u8>>,
    band: BandTuning,
    /// The heat's volumes as armed boxes by id (the splits' test for the racers).
    splits: Vec<Vec<ArmedVolume>>,
    gate_ids: Vec<Vec<u64>>,
    gate_leg: Option<usize>,
    gates_passed: usize,
    last_tick: Option<u64>,
    leaderboard_age: i64,
    killed: bool,
    dialog_open: bool,
    player_name: String,
    started: bool,
    pending: RaceActions,
    ended: bool,
    /// Output of the start (the setup commands), delivered with the first step.
    /// The run's timers stand still while its HUD loads (the director's `wait_for_hud`): the countdown is seen.
    pub hold_run: bool,
    carried: RaceOut,
    /// A team race: the teams' names and logos, and the scene before the start.
    team_names: Option<[String; 2]>,
    team_logos: [String; 2],
    intro: Option<teams::Intro>,
}

fn heat(file: &ChallengeFile) -> Option<&Heat> {
    match &file.row {
        Row::Race(r) => r.heats.first(),
        _ => None,
    }
}

fn centre(v: &skate_data::career_rows::Volume) -> [f32; 3] {
    v.center
}

fn tracker_for(heat: &Heat, tuning: RaceTuning) -> RaceTracker {
    let start = heat.slots.first().map_or(heat.start.matrix[3], |m| m[3]);
    let course = Course::new([start[0], start[1], start[2]], &heat.legs.iter().map(|l| l.splits.iter().map(centre).collect()).collect::<Vec<_>>());
    let mut tracker = RaceTracker::new(course, tuning);
    tracker.add_racer(PLAYER, None);
    tracker
}

impl RaceHost {
    /// `pack`: the race's AI line set. `characters`: the living world's looks the racers may wear (they take turns);
    /// `seed` shuffles the line-up; `team`: the player's team and whether they ride goofy (a team race). Returns the host and the volumes to arm (every split and gate).
    pub fn new(file: &ChallengeFile, pack: Option<Vec<u8>>, best: f32, seed: u64, characters: &[String], player_name: &str,
               title_id: Option<String>, team: (&TeamFacts, bool)) -> Result<(Self, Vec<ArmedVolume>), String> {
        let Row::Race(race) = &file.row else { return Err(format!("{}: not a race", file.id)) };
        let h = race.heats.first().ok_or("no heat")?;
        let splits: Vec<Vec<u64>> = h.legs.iter().map(|l| l.splits.iter().map(|v| v.id).collect()).collect();
        if splits.is_empty() || splits.iter().any(Vec::is_empty) {
            return Err(format!("{}: a leg without split triggers", file.id));
        }
        let mut p = Params::new(splits, h.time_limit.unwrap_or(0) as f32, h.time_limit_warning.unwrap_or(0) as f32, h.killed_it_time.unwrap_or(0.0));
        p.end_time_bonus = h.legs.iter().map(|l| l.end_time_bonus as f32).collect();
        let mut state = seed | 1;
        let mut rng = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u32
        };
        let listed: Vec<_> = race.competitors.iter().filter(|c| c.kind == 0).cloned().collect();
        let (team_facts, goofy) = team;
        let names: Vec<String> = match &race.teams {
            Some(t) => teams::riders(t, &listed, team_facts, goofy, &mut rng),
            None => listed.iter().map(|c| teams::display_name(&c.character)).collect(),
        };
        p.competitors = names.len() as u32 + 1;
        p.teams = race.teams.is_some();
        let character = |id: u32| characters[(id as usize - 1) % characters.len()].clone();
        // A team race keeps its teams together (no shuffle: racer = competitor).
        let racers = if pack.is_some() && !characters.is_empty() {
            race_ai::lineup(&names, race.teams.is_none(), &mut rng)
                .into_iter()
                .filter_map(|c| Some(Racer { ai: RacerAi::new(c.id), name: c.character?, character: character(c.id), npc: None, leg: 0, split: 0, carry: 0.0 }))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let intro = race.teams.as_ref().filter(|_| !racers.is_empty()).and_then(|t| {
            let looks: Vec<u32> = racers.iter().map(|r| crate::living_world::npc_skaters::look_of(&r.character)).collect();
            teams::intro(t, goofy, &looks)
        });
        let team_names = race.teams.as_ref().map(|t| teams::team_names(t, team_facts, goofy, seed as usize));
        let team_logos = race.teams.as_ref().map_or_else(Default::default, |t| teams::team_logos(t, team_facts, goofy));
        let mut tracker = tracker_for(h, RaceTuning::default());
        racers.iter().for_each(|r| tracker.add_racer(r.ai.id, None));
        let armed: Vec<ArmedVolume> = h.legs.iter().flat_map(|l| l.splits.iter().chain(l.gates.iter().map(|g| &g.volume))).map(ArmedVolume::from_row).collect();
        let split_boxes = h.legs.iter().map(|l| l.splits.iter().map(ArmedVolume::from_row).collect()).collect();
        let gate_ids = h.legs.iter().map(|l| l.gates.iter().map(|g| g.volume.id).collect()).collect();
        let mut run = RaceRun::new(p, best);
        let commands = run.start();
        let mut host = Self {
            id: file.id.clone(),
            title_id,
            file: file.clone(),
            run,
            tracker,
            racers,
            pack,
            band: BandTuning::default(),
            splits: split_boxes,
            gate_ids,
            gate_leg: None,
            gates_passed: 0,
            last_tick: None,
            leaderboard_age: 0,
            killed: false,
            dialog_open: false,
            player_name: player_name.to_owned(),
            started: false,
            pending: RaceActions::default(),
            ended: false,
            hold_run: false,
            carried: RaceOut::default(),
            team_names,
            team_logos,
            intro,
        };
        host.pending.merge = host.pack.clone().map(|p| (p, true));
        let mut out = RaceOut::default();
        host.apply(commands, &mut out);
        out.log.push(format!("{} teams {:?} racers {:?} lines pack {} B, {} looks", host.id, host.team_names, host.racers.iter().map(|r| (r.ai.id, r.name.as_str(), r.character.as_str())).collect::<Vec<_>>(), host.pack.as_ref().map_or(0, Vec::len), characters.len()));
        host.carried = out;
        Ok((host, armed))
    }
}

impl RaceHost {
    /// The ribbons of the shown leg: every gate with its own ribbon fitted to its box, and the finish with the final
    /// ribbon (one leg: red, else green), replacing a gate on the same volume (keyed by volume, the last wins).
    fn ribbons(&self, leg_index: usize) -> Vec<GatePlacement> {
        let Some(h) = heat(&self.file) else { return Vec::new() };
        let Some(leg) = h.legs.get(leg_index) else { return Vec::new() };
        let placement = |v: &skate_data::career_rows::Volume, key: &str, colour: Option<String>| {
            let a = v.axes;
            GatePlacement {
                key: key.to_owned(),
                colour,
                matrix: [[a[0][0], a[0][1], a[0][2], 0.0], [a[1][0], a[1][1], a[1][2], 0.0], [a[2][0], a[2][1], a[2][2], 0.0], [v.center[0], v.center[1], v.center[2], 1.0]],
                half: v.half_extents,
            }
        };
        let mut by_volume: Vec<(u64, GatePlacement)> = leg
            .gates
            .iter()
            .filter_map(|g| g.ribbon.as_ref().map(|r| (g.volume.id, placement(&g.volume, &r.indicator, r.colour.clone()))))
            .collect();
        if let Some(finish) = leg.splits.last() {
            let last_leg = leg_index + 1 >= h.legs.len();
            let key = leg.gates.iter().find_map(|g| g.ribbon.as_ref()).map_or(GATE_INDICATOR.to_owned(), |r| r.indicator.clone());
            by_volume.retain(|(id, _)| *id != finish.id);
            by_volume.push((finish.id, placement(finish, &key, Some(if last_leg { "red" } else { "green" }.to_owned()))));
        }
        by_volume.into_iter().map(|(_, p)| p).collect()
    }

    /// The minimap icons of the shown leg after `passed` gates: the next `max_icons` gates, then the finish.
    fn gate_icons(&self) -> Vec<GateIcon> {
        let Some(h) = heat(&self.file) else { return Vec::new() };
        let Some(leg) = self.gate_leg.and_then(|l| h.legs.get(l)) else { return Vec::new() };
        let (window, finish) = skate_core::challenges::race::visible_gates(self.gates_passed, leg.gates.len(), skate_core::challenges::race::GateIcons::default().max_icons);
        let mut icons: Vec<GateIcon> = window.map(|i| GateIcon { id: format!("race:gate{i}"), finish: false, position: [leg.gates[i].volume.center[0], leg.gates[i].volume.center[2]] }).collect();
        if finish {
            if let Some(v) = leg.splits.last() {
                icons.push(GateIcon { id: "race:finish".into(), finish: true, position: [v.center[0], v.center[2]] });
            }
        }
        icons
    }

    /// Between GO and the finish (RaceStart to RaceStop): the player rides; before and after the pad is ignored.
    pub fn started(&self) -> bool {
        self.started
    }

    pub fn state(&self) -> State {
        self.run.state()
    }

    pub fn racer_ids(&self) -> Vec<(u32, Option<LivingWorldId>)> {
        self.racers.iter().map(|r| (r.ai.id, r.npc)).collect()
    }

    /// The session spawned these racers (racer id to its world id).
    pub fn racers_placed(&mut self, spawned: &[(u32, Option<LivingWorldId>)]) {
        for (id, npc) in spawned {
            if let Some(r) = self.racers.iter_mut().find(|r| r.ai.id == *id) {
                r.npc = *npc;
            }
        }
    }

    /// The scene both teams stand in before the start, once.
    pub fn take_intro(&mut self) -> Option<teams::Intro> {
        self.intro.take()
    }

    /// The leaderboard's team rows (names and colours; the race layout shows no team scores).
    pub fn team_board(&self) -> Option<TeamBoard> {
        let top = std::iter::once(PLAYER).chain(self.racers.iter().map(|r| r.ai.id)).filter(|id| self.run.team_of(*id) == 0).collect();
        Some(TeamBoard { names: self.team_names.clone()?, ranks: [2; 2], scores: [0.0; 2], highlight: [true, false], top })
    }

    /// build_results with teams (race_shared build_results.stateenter @3-414): the team rows ranked by the heat's
    /// points, then each team's racers in finish order with their points.
    fn team_view(&self) -> Option<Box<TeamResultsView>> {
        let names = self.team_names.as_ref()?;
        let (points, leader) = self.run.team_points();
        let heat = self.run.heat_points();
        let tables = [0, 1].map(|t| {
            let mut rows: Vec<Standing> = self.standings().into_iter().filter(|s| self.run.team_of(s.id) == t).collect();
            rows.sort_by(|a, b| a.finish.unwrap_or(f32::MAX).total_cmp(&b.finish.unwrap_or(f32::MAX)));
            rows.into_iter().map(|s| TeamRow {
                score: heat.iter().find(|(c, _)| *c == s.id).map_or(0, |(_, p)| *p) as i32,
                value: 0.0,
                local: s.local,
                time: Some(s.finish.unwrap_or(-1.0)),
                name: s.name,
            }).collect()
        });
        Some(Box::new(TeamResultsView { title: "ID_CHALLENGE_COMMON_ROUND_RESULTS".into(), final_results: false, local_team: 0, layout: LAYOUT_PLACE_NAME_SCORE_TIME,
            teams: teams::headers(names, leader, points.map(|p| p as i32), [0; 2]), tables, logos: self.team_logos.clone() }))
    }

    /// The scene a win plays.
    pub fn outro(&self) -> Option<&skate_data::career_rows::OutroScene> {
        match &self.file.row {
            Row::Race(r) => r.outro_nis.as_ref(),
            _ => None,
        }
    }

    /// The end dialog's pick.
    pub fn end_choice(&mut self, choice: skate_core::challenges::end_dialog::Action, out: &mut RaceOut) {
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
        let commands = self.run.handle(event);
        self.apply(commands, out);
    }

    pub fn restart(&mut self, out: &mut RaceOut) {
        self.dialog_open = false;
        let commands = self.run.handle(Event::RestartChallenge);
        self.apply(commands, out);
    }

    pub fn abandon(&mut self, out: &mut RaceOut) {
        let commands = self.run.handle(Event::Abandon);
        self.apply(commands, out);
    }

    /// The world actions pending, taken by the session.
    pub fn take_actions(&mut self) -> RaceActions {
        std::mem::take(&mut self.pending)
    }

    fn standings(&self) -> Vec<Standing> {
        let entry = |id: u32, name: String, local: bool| {
            let r = self.tracker.racer(id);
            Standing { id, name, local, finish: r.and_then(|r| r.finish_time), eta: r.map_or(0.0, |r| r.eta) }
        };
        let mut out = vec![entry(PLAYER, format!("#{}", self.player_name), true)];
        out.extend(self.racers.iter().map(|r| entry(r.ai.id, r.name.clone(), false)));
        out
    }

    fn apply(&mut self, commands: Vec<Command>, out: &mut RaceOut) {
        for command in commands {
            match command {
                Command::TeleportToStart => {
                    let h = heat(&self.file).expect("heat");
                    out.teleport = Some(h.slots.first().copied().unwrap_or(h.start.matrix));
                    // The racers stand on their slots (the line choice is the world's).
                    let place: Vec<PlaceRacer> = self
                        .racers
                        .iter()
                        .map(|r| PlaceRacer { id: r.ai.id, character: r.character.clone(), slot: h.slots.get(r.ai.id as usize).copied().unwrap_or(h.start.matrix) })
                        .collect();
                    self.pending.despawn.extend(self.racers.iter_mut().filter_map(|r| r.npc.take()));
                    let lines = h.ai_paths.paths();
                    self.pending.scripted_lines = Some(lines_filter(&lines, self.pack.as_deref()));
                    if !place.is_empty() {
                        self.pending.place = Some(place);
                    }
                    for r in &mut self.racers {
                        r.ai = RacerAi::new(r.ai.id);
                        r.ai.pinned = true;
                        r.ai.start_lap_paths(1);
                        (r.leg, r.split, r.carry) = (0, 0, 0.0);
                    }
                }
                Command::RaceReset => {
                    let h = heat(&self.file).expect("heat");
                    self.tracker = tracker_for(h, self.tracker.tuning);
                    self.racers.iter().for_each(|r| self.tracker.add_racer(r.ai.id, None));
                }
                Command::MusicTrigger(code) => out.music.push(code),
                Command::RaceStart => {
                    self.started = true;
                    self.racers.iter_mut().filter(|r| !r.ai.finished).for_each(|r| r.ai.go());
                }
                Command::RaceStop => {
                    self.started = false;
                    self.racers.iter_mut().for_each(|r| r.ai.pinned = true);
                }
                Command::RaceSetProgress { leg, split } => {
                    out.log.push(format!("{} split leg={leg} split={split}", self.id));
                    self.tracker.set_progress(PLAYER, leg, split);
                }
                Command::RaceFinishPlayer { time } => {
                    out.log.push(format!("{} finish time={time:.2} rank={}", self.id, self.tracker.rank(PLAYER)));
                    self.tracker.finish(PLAYER, time);
                }
                Command::RacePassTimerUpdate => {
                    let place = self.tracker.rank(PLAYER);
                    if place > 0 {
                        out.place = Some(place as u32);
                    }
                    out.commands.push(Command::RacePassTimerUpdate);
                }
                Command::Banner(Banner::KilledIt, shown) => {
                    self.killed |= shown;
                    out.commands.push(Command::Banner(Banner::KilledIt, shown));
                }
                Command::Banner(Banner::OwnedIt, shown) => out.commands.push(Command::Banner(Banner::OwnedIt, shown)),
                Command::RemoveGates => {
                    (self.gate_leg, self.gates_passed) = (None, 0);
                    out.gates = Some((None, 0));
                    out.gate_icons = Some(Vec::new());
                    out.ribbons = Some(Vec::new());
                    out.commands.push(Command::RemoveGates);
                }
                Command::ShowGates { leg } => {
                    (self.gate_leg, self.gates_passed) = (Some(leg), 0);
                    out.gates = Some((Some(leg), 0));
                    out.gate_icons = Some(self.gate_icons());
                    out.ribbons = Some(self.ribbons(leg));
                    out.commands.push(Command::ShowGates { leg });
                }
                Command::SetBestTime(t) => {
                    out.log.push(format!("{} best time {t:.2}", self.id));
                    out.best_time = Some(t);
                }
                Command::Results { time, place } => {
                    // A team race is won by the team's points, whatever the player's own place.
                    let first = if self.team_names.is_some() { self.run.team_points().1 == Some(0) } else { place.is_some_and(|p| p <= PLACE_TO_WIN) };
                    let passed = first && time.is_some();
                    let outcome = if time.is_none() { "time up" } else if passed { "won" } else { "lost" };
                    out.log.push(format!("{} results {outcome} time={time:?} place={place:?}", self.id));
                    let view = race_results(&self.standings(), self.run.elapsed(), false, PLACE_TO_WIN, &ResultsRules::default());
                    for r in &self.tracker.racers {
                        out.log.push(format!("{} standing racer {} leg {} split {} eta {:.2} finish {:?} rank {}", self.id, r.id, r.leg, r.split, r.eta, r.finish_time, r.rank));
                    }
                    // end_heat posts Win (8) or Lose (9).
                    out.music.push(if passed { 8 } else { 9 });
                    self.dialog_open = true;
                    out.results = Some((view, passed, self.killed));
                    out.team_results = self.team_view();
                    out.commands.push(Command::Results { time, place });
                }
                Command::Complete(c) => {
                    out.music.push(12);
                    out.finished = Some(c);
                    out.gate_icons = Some(Vec::new());
                    out.ribbons = Some(Vec::new());
                    self.ended = true;
                    // The racers leave the world and the lines go (the session does it).
                    self.pending.despawn.extend(self.racers.iter_mut().filter_map(|r| r.npc.take()));
                    self.pending.merge = self.pack.clone().map(|p| (p, false));
                    self.pending.scripted_lines = Some(None);
                }
                other => out.commands.push(other),
            }
        }
    }

    /// One sim tick: the player's volumes, the run's tick, the racers' clocks and splits, the leaderboard.
    pub fn step(&mut self, facts: &ChallengeFacts, inputs: &RaceInputs, out: &mut RaceOut) {
        out.commands.append(&mut self.carried.commands);
        out.music.append(&mut self.carried.music);
        out.log.append(&mut self.carried.log);
        if out.teleport.is_none() {
            out.teleport = self.carried.teleport.take();
        }
        // What the start set up (the gates shown with their ribbons and icons) goes out with the first step.
        out.gates = out.gates.take().or_else(|| self.carried.gates.take());
        out.gate_icons = out.gate_icons.take().or_else(|| self.carried.gate_icons.take());
        out.ribbons = out.ribbons.take().or_else(|| self.carried.ribbons.take());
        if self.ended {
            return;
        }
        let mut commands = Vec::new();
        // Gate hits: the furthest gate of the shown leg the player entered (a skipped gate counts as passed).
        for e in facts.volumes.iter().filter(|e| e.entered) {
            if let Some(gates) = self.gate_leg.and_then(|l| self.gate_ids.get(l)) {
                if let Some(i) = gates.iter().position(|g| *g == e.volume) {
                    if i + 1 > self.gates_passed {
                        self.gates_passed = i + 1;
                        out.gates = Some((self.gate_leg, self.gates_passed));
                        out.gate_icons = Some(self.gate_icons());
                    }
                }
            }
            commands.extend(self.run.handle(Event::TriggerEnter { volume: e.volume }));
        }
        if !self.hold_run {
            commands.extend(self.run.tick());
        }
        let feet = facts.points[0];
        let elapsed = self.run.elapsed();
        let mut positions = inputs.positions.clone();
        positions.insert(PLAYER, feet);
        self.tracker.update(|id| positions.get(&id).copied(), |_| elapsed);
        let finished = self.step_racers(inputs, &positions, elapsed, out);
        for competitor in finished {
            commands.extend(self.run.handle(Event::OpponentFinished { competitor }));
        }
        self.apply(commands, out);
        // HUD state that follows the run every tick.
        out.timer_ticks = self.run.limit_ticks();
        out.countdown = match self.run.countdown_hud_ticks() {
            Some(ticks) => Some((ticks.max(0) + TICKS_PER_SECOND as i32 - 1) / TICKS_PER_SECOND as i32),
            None if self.run.state() == State::RunHeat && self.run.elapsed() < self.run.params().go_display_time => Some(0),
            None => None,
        };
        self.leaderboard_age += 1;
        if self.leaderboard_age as f32 >= self.tracker.tuning.hud_refresh_seconds * TICKS_PER_SECOND {
            self.leaderboard_age = 0;
            out.leaderboard = Some(self.rows(elapsed));
        }
    }

    /// The leaderboard rows: the player, then the racers.
    pub fn rows(&self, elapsed: f32) -> Vec<LeaderRow> {
        let mut ids = vec![PLAYER];
        ids.extend(self.racers.iter().map(|r| r.ai.id));
        ids.into_iter()
            .filter_map(|id| {
                let r = self.tracker.racer(id)?;
                let time = r.finish_time.unwrap_or(if r.rank == 1 { elapsed } else { r.gap });
                Some(LeaderRow { id, rank: r.rank, finished: r.finish_time.is_some(), time })
            })
            .collect()
    }

    /// The leaderboard's first rows when it opens (everyone, no time yet): the player and the racers by id.
    pub fn roster(&self) -> Vec<(u32, String)> {
        let mut v = vec![(PLAYER, format!("#{}", self.player_name))];
        v.extend(self.racers.iter().map(|r| (r.ai.id, r.name.clone())));
        v
    }

    /// The racers' clocks (held while pinned, the band while moving), then their splits and the finish.
    fn step_racers(&mut self, inputs: &RaceInputs, positions: &BTreeMap<u32, [f32; 3]>, elapsed: f32, out: &mut RaceOut) -> Vec<u32> {
        let ticks = self.last_tick.map_or(0, |t| inputs.world_tick.saturating_sub(t));
        self.last_tick = Some(inputs.world_tick);
        let player_eta = self.tracker.eta(PLAYER);
        let leg_count = heat(&self.file).map_or(0, |h| h.legs.len());
        let mut finished = Vec::new();
        for r in &mut self.racers {
            let Some(npc) = r.npc else { continue };
            let mut clock = ClockUpdate { npc, held: 0, extra: 0, moving: r.ai.moving(), scale: 1.0 };
            if r.ai.moving() {
                let factor = race_ai::eta_band(player_eta, self.tracker.eta(r.ai.id), false, &self.band);
                clock.scale = race_ai::shaped_speed(1.0, 0.0, factor, &self.band);
                r.carry += ticks as f32 * self.band.band_gain * factor;
                let whole = r.carry.trunc();
                r.carry -= whole;
                clock.extra = whole as i64;
            } else {
                clock.held = ticks;
            }
            self.pending.clocks.push(clock);
            if !r.ai.moving() {
                continue;
            }
            let Some(&p) = positions.get(&r.ai.id) else { continue };
            let Some(splits) = self.splits.get(r.leg) else { continue };
            let hit = splits.iter().enumerate().skip(r.split).filter(|(_, v)| v.shape.contains_point(p)).map(|(i, _)| i + 1).last();
            let Some(i) = hit else { continue };
            r.split = i;
            self.tracker.set_progress(r.ai.id, r.leg, i);
            if i < splits.len() {
                continue;
            }
            if r.leg + 1 < leg_count {
                r.leg += 1;
                r.split = 0;
                r.ai.start_lap_paths(r.leg as i32 + 1);
                continue;
            }
            self.tracker.finish(r.ai.id, elapsed);
            r.ai.finish();
            finished.push(r.ai.id);
            out.log.push(format!("{} racer {} ({}) finished {elapsed:.2}", self.id, r.ai.id, r.name));
        }
        finished
    }
}

/// The lines the heat's racers may take: the heat's AIPaths over the set's lines (None: every line of the set).
fn lines_filter(paths: &skate_core::challenges::path_filter::RoundPaths, pack: Option<&[u8]>) -> Option<Vec<[u8; 16]>> {
    let tiles = skate_data::aipath::parse_pack(pack?).ok()?;
    let (found, _) = skate_data::aipath::district_paths(&tiles).ok()?;
    let ids: Vec<[u8; 16]> = found.iter().map(|p| p.path.id.0).collect();
    Some(paths.valid_lines(ids.iter()).unwrap_or(ids))
}
