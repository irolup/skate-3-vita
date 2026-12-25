//! A contest run (street / vert contests, demos), re-implemented from the retail graph `contest_shared`, single player
//! (research b1009, b877). Rounds rank the competitors by their round score and give place points (N - i, a tie keeps
//! the higher points); the player wins with the top total (ties win). Team rows (research b1092): two teams, the
//! round's leading team gets a point, team 1 wins with strictly more. Details:
//! docs/hails-additions/42-challenges.md#contests
use super::timers::{TimerId, Timers};
use super::Completion;

/// How a round is run (eRunType; b877 / b1009).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunType {
    /// Everyone skates the round at once; the round score comes from the score events.
    Normal,
    /// The player has `runs` runs, the best counts; each AI rolls one score in `ai_min..=ai_max` at the round's setup
    /// (no adjustment).
    SoloRun { runs: u32, ai_min: f32, ai_max: f32 },
    /// One timed run to the path end: the round timer running out scores the player 0.
    TimedRunSingle,
}

/// One round's values (ContestRounds rows; setup export or a mod).
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub round_time: f32,
    pub run_type: RunType,
    /// CumulativeScoring: scores add up (each at least `cumulative_min`); else the best single score counts.
    pub cumulative: bool,
    pub cumulative_min: f32,
    /// AIScoreAdjustment: every AI score in a normal round is multiplied by it (single player).
    pub ai_adjustment: f32,
    /// A demo round's target (DemoTargetScore): below it the demo fails.
    pub demo_target: Option<f32>,
}

/// One contest's values; graph constants as defaults (a mod can replace any of them).
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub rounds: Vec<Round>,
    /// AI competitors (NumCompetitors = ai + 1).
    pub ai: usize,
    pub demo: bool,
    /// TeamsEnabled: competitors 0 .. n/2 are team 0 (the player's), the rest team 1.
    pub teams: bool,
    pub countdown_time: f32,
    /// Seconds before the round's end when the music's AlmostOver fades it (AudioRoundEndTimerID = RoundTime - 3).
    pub audio_end_time: f32,
    pub solo_pause: f32,
    pub demo_pause: f32,
    pub cleanup_fade: f32,
    /// The RNG seed for the SoloRun rolls (the authority's).
    pub seed: u32,
}

impl Params {
    pub fn new(rounds: Vec<Round>, ai: usize) -> Self {
        Self { rounds, ai, demo: false, teams: false, countdown_time: 3.0, audio_end_time: 3.0, solo_pause: 2.0, demo_pause: 2.0, cleanup_fade: 0.3, seed: 1 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    SetupRound,
    Countdown,
    RunRound,
    EndRound,
    Results,
    CleanupRound,
    EndChallenge,
    EndOptions,
    Complete,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A competitor's score (0 = the player, 1.. = AI) after the trick-type gates (run_round.sequencecomplete).
    Score { competitor: usize, points: f32 },
    /// The player reached the path end (TimedRunSingle).
    PathEnd,
    /// Continue on the round results / the end options.
    Continue,
    Retry,
    Abandon,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The audio's mission music trigger (eSk8MissionMusicTrigger: 0 Countdown, 1 Start, 6 AlmostOver, 7 Over, 8 Win,
    /// 9 Lose, 5 Abort).
    MusicTrigger(u8),
    StartCountdownHud { ticks: i32 },
    /// Put the player at the round's start (setup_round; SoloRun: before each run) and pin the AI there.
    TeleportToStart { round: usize },
    /// The round runs: scoring on, AI unpinned, the round timer (ticks) on the HUD; `run` counts SoloRun runs from 1.
    RoundStart { round: usize, run: u32, ticks: i32 },
    /// Scoring off, AI pinned.
    RoundStop,
    /// Each competitor's round and total score after a change.
    Scores { round: Vec<f32>, total: Vec<u32> },
    /// The round's results (place points given): show them, then Continue.
    RoundResults { round: usize },
    Banner(bool),
    /// The end options (Continue / Retry / Quit).
    EndOptions { won: bool },
    Complete(Completion),
}

#[derive(Clone, Debug)]
pub struct ContestRun {
    params: Params,
    state: State,
    timers: Timers,
    round: usize,
    run: u32,
    round_scores: Vec<f32>,
    best_run: f32,
    totals: Vec<u32>,
    team_totals: [u32; 2],
    won: bool,
    demo_failed: bool,
    rng: u32,
    round_timer: Option<TimerId>,
    audio_end: Option<TimerId>,
    countdown: Option<TimerId>,
    pause: Option<TimerId>,
    fade: Option<TimerId>,
}

impl ContestRun {
    pub fn new(params: Params) -> Self {
        let n = params.ai + 1;
        Self {
            rng: params.seed.max(1),
            params,
            state: State::SetupRound,
            timers: Timers::default(),
            round: 0,
            run: 0,
            round_scores: vec![0.0; n],
            best_run: 0.0,
            totals: vec![0; n],
            team_totals: [0; 2],
            won: false,
            demo_failed: false,
            round_timer: None,
            audio_end: None,
            countdown: None,
            pause: None,
            fade: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }
    pub fn round(&self) -> usize {
        self.round
    }
    pub fn round_scores(&self) -> &[f32] {
        &self.round_scores
    }
    pub fn totals(&self) -> &[u32] {
        &self.totals
    }
    pub fn teams(&self) -> bool {
        self.params.teams
    }
    /// Competitor `c`'s team (0 = the player's): Competitor[1 .. N/2].team = 1, the rest 2 (setup_code @432-478).
    pub fn team_of(&self, c: usize) -> usize {
        usize::from(c >= self.round_scores.len() / 2)
    }
    /// Each team's round score: the sum of its members' (UpdateScore adds each rise; setup_round adds SoloRun rolls).
    pub fn team_round_scores(&self) -> [f32; 2] {
        let mut out = [0.0; 2];
        for (c, s) in self.round_scores.iter().enumerate() {
            out[self.team_of(c)] += s;
        }
        out
    }
    /// Rounds won per team (end_round @142-218).
    pub fn team_totals(&self) -> [u32; 2] {
        self.team_totals
    }
    /// The team at rank 1: only when strictly ahead; a tie leaves both at rank 2 (setup_code @337-415).
    pub fn team_leader(&self) -> Option<usize> {
        let [a, b] = self.team_round_scores();
        if a > b {
            Some(0)
        } else if b > a {
            Some(1)
        } else {
            None
        }
    }
    /// Ticks left on the round's 3 s HUD countdown (countdown state); `None` outside it.
    pub fn countdown_hud_ticks(&self) -> Option<i32> {
        if self.state != State::Countdown {
            return None;
        }
        self.countdown.and_then(|id| self.timers.remaining(id))
    }

    pub fn round_ticks(&self) -> Option<i32> {
        self.round_timer.and_then(|id| self.timers.remaining(id))
    }

    pub fn start(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        self.round = 0;
        self.totals = vec![0; self.params.ai + 1];
        self.team_totals = [0; 2];
        self.enter(State::SetupRound, &mut out);
        out
    }

    fn current(&self) -> &Round {
        &self.params.rounds[self.round.saturating_sub(1).min(self.params.rounds.len().saturating_sub(1))]
    }

    fn random(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        let mut out = Vec::new();
        match event {
            Event::Score { competitor, points } if self.state == State::RunRound && competitor < self.round_scores.len() => {
                self.update_score(competitor, points);
                out.push(self.scores());
            }
            Event::PathEnd if self.state == State::RunRound && self.current().run_type == RunType::TimedRunSingle => {
                self.enter(State::EndRound, &mut out);
            }
            Event::Continue if self.state == State::Results => self.enter(State::CleanupRound, &mut out),
            Event::Continue if self.state == State::EndOptions => {
                self.state = State::Complete;
                out.push(Command::Complete(if self.won { Completion::Owned } else { Completion::Abandoned }));
            }
            Event::Retry if self.state == State::EndOptions => out.extend(self.start()),
            Event::Abandon if self.state != State::Complete => {
                out.push(Command::MusicTrigger(5));
                out.push(Command::RoundStop);
                self.state = State::Complete;
                out.push(Command::Complete(Completion::Abandoned));
            }
            _ => {}
        }
        out
    }

    /// One 60 Hz update: the countdown timers.
    pub fn tick(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        for id in self.timers.tick() {
            if self.state == State::Complete {
                break;
            }
            self.expired(id, &mut out);
        }
        out
    }

    /// UpdateScore (setup_code closure 1): AI scores take the round's adjustment; cumulative rounds add scores of at
    /// least the minimum, others keep the best.
    fn update_score(&mut self, competitor: usize, points: f32) {
        let round = self.current().clone();
        let points = if competitor == 0 { points } else { points * round.ai_adjustment };
        let score = &mut self.round_scores[competitor];
        if round.cumulative {
            if round.cumulative_min <= points {
                *score += points;
            }
        } else if *score < points {
            *score = points;
        }
    }

    fn scores(&self) -> Command {
        Command::Scores { round: self.round_scores.clone(), total: self.totals.clone() }
    }

    fn enter(&mut self, state: State, out: &mut Vec<Command>) {
        self.state = state;
        match state {
            State::SetupRound => {
                self.round += 1;
                self.run = 1;
                self.best_run = 0.0;
                self.round_scores = vec![0.0; self.params.ai + 1];
                if let RunType::SoloRun { ai_min, ai_max, .. } = self.current().run_type {
                    if !self.params.demo {
                        for c in 1..self.round_scores.len() {
                            let r = self.random() as f32 / u32::MAX as f32;
                            self.round_scores[c] = ai_min + (ai_max - ai_min) * r;
                        }
                    }
                }
                out.push(self.scores());
                out.push(Command::TeleportToStart { round: self.round });
                self.enter(State::Countdown, out);
            }
            State::Countdown => {
                out.push(Command::MusicTrigger(0));
                out.push(Command::StartCountdownHud { ticks: Timers::ticks(self.params.countdown_time) });
                self.countdown = Some(self.timers.add_countdown(self.params.countdown_time));
            }
            State::RunRound => {
                out.push(Command::MusicTrigger(1));
                let time = self.current().round_time;
                self.round_timer = Some(self.timers.add_countdown(time));
                if time > self.params.audio_end_time {
                    self.audio_end = Some(self.timers.add_countdown(time - self.params.audio_end_time));
                }
                out.push(Command::RoundStart { round: self.round, run: self.run, ticks: Timers::ticks(time) });
            }
            State::EndRound => {
                self.clear_round_timers();
                out.push(Command::RoundStop);
                out.push(Command::MusicTrigger(7));
                if self.params.teams {
                    if let Some(t) = self.team_leader() {
                        self.team_totals[t] += 1;
                    }
                } else {
                    self.give_place_points();
                }
                out.push(self.scores());
                self.state = State::Results;
                out.push(Command::RoundResults { round: self.round });
            }
            State::Results => {}
            State::CleanupRound => {
                let round = self.current().clone();
                self.demo_failed = self.params.demo && round.demo_target.is_some_and(|t| self.round_scores[0] < t);
                if self.demo_failed || self.round >= self.params.rounds.len() {
                    self.enter(State::EndChallenge, out);
                } else {
                    self.fade = Some(self.timers.add_countdown(self.params.cleanup_fade));
                }
            }
            State::EndChallenge => {
                // end_challenge.stateenter: a demo wins unless it failed; otherwise the top total wins (ties win).
                let top = self.totals.iter().copied().max().unwrap_or(0);
                self.won = if self.params.demo {
                    !self.demo_failed
                } else if self.params.teams {
                    // end_challenge @39-54: strictly more rounds won; a tie loses.
                    self.team_totals[0] > self.team_totals[1]
                } else {
                    self.totals[0] == top
                };
                out.push(Command::MusicTrigger(if self.won { 8 } else { 9 }));
                out.push(Command::Banner(self.won));
                self.state = State::EndOptions;
                out.push(Command::EndOptions { won: self.won });
            }
            State::EndOptions | State::Complete => {}
        }
    }

    /// end_round: rank by round score, place points N - i into the totals; a tie with the place above keeps its points.
    fn give_place_points(&mut self) {
        let n = self.round_scores.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| self.round_scores[b].total_cmp(&self.round_scores[a]));
        let mut points = 0u32;
        for (place, &c) in order.iter().enumerate() {
            let tied = place > 0 && self.round_scores[c] == self.round_scores[order[place - 1]];
            if !tied {
                points = (n - 1 - place) as u32;
            }
            self.totals[c] += points;
        }
    }

    fn clear_round_timers(&mut self) {
        for id in [self.round_timer.take(), self.audio_end.take(), self.pause.take()].into_iter().flatten() {
            self.timers.remove(id);
        }
    }

    fn expired(&mut self, id: TimerId, out: &mut Vec<Command>) {
        if Some(id) == self.countdown {
            self.countdown = None;
            self.enter(State::RunRound, out);
        } else if Some(id) == self.audio_end {
            self.audio_end = None;
            out.push(Command::MusicTrigger(6));
        } else if Some(id) == self.round_timer {
            self.round_timer = None;
            let round = self.current().clone();
            match round.run_type {
                RunType::SoloRun { runs, .. } => {
                    self.best_run = self.best_run.max(self.round_scores[0]);
                    out.push(Command::RoundStop);
                    if self.run >= runs {
                        self.round_scores[0] = self.best_run;
                        self.enter(State::EndRound, out);
                    } else {
                        self.pause = Some(self.timers.add_countdown(self.params.solo_pause));
                    }
                }
                RunType::TimedRunSingle => {
                    self.round_scores[0] = 0.0;
                    self.enter(State::EndRound, out);
                }
                RunType::Normal if self.params.demo => {
                    out.push(Command::RoundStop);
                    self.pause = Some(self.timers.add_countdown(self.params.demo_pause));
                }
                RunType::Normal => self.enter(State::EndRound, out),
            }
        } else if Some(id) == self.pause {
            self.pause = None;
            if matches!(self.current().run_type, RunType::SoloRun { .. }) {
                // The next run starts at 0 (the best so far is kept).
                self.run += 1;
                self.round_scores[0] = 0.0;
                out.push(self.scores());
                out.push(Command::TeleportToStart { round: self.round });
                self.enter(State::RunRound, out);
            } else {
                self.enter(State::EndRound, out);
            }
        } else if Some(id) == self.fade {
            self.fade = None;
            self.enter(State::SetupRound, out);
        }
    }
}

/// `Contest.eContestType` values, from its enum builder 8284C8A8 (each name followed by its number).
pub mod variant {
    pub const SEQUENCE: i32 = 0;
    pub const SEQUENCE_GRAB: i32 = 1;
    pub const SEQUENCE_GRIND: i32 = 2;
    pub const SEQUENCE_FLIP: i32 = 3;
    pub const SEQUENCE_FOOTPLANT: i32 = 4;
    pub const SEQUENCE_HANDPLANT: i32 = 5;
    pub const SEQUENCE_HIPPYJUMP: i32 = 6;
    pub const GRIND_LENGTH: i32 = 7;
    pub const SPEED: i32 = 8;
    pub const AIR_DISTANCE: i32 = 9;
    pub const AIR_GRAB_TIME: i32 = 10;
    pub const AIR_HEIGHT: i32 = 11;
    pub const AIR_SPIN: i32 = 12;
    pub const AIR_TIME: i32 = 13;
    pub const BEST_LINE: i32 = 14;
    pub const AIR_ONLY: i32 = 15;
    pub const GRIND_ONLY: i32 = 16;
}

/// One competitor's volume state in a round (contest_shared Competitor fields; setup_round @173-224 starts them
/// in bounds, in no spot volume).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gates {
    pub in_boundary: bool,
    pub in_spot_volumes: u32,
    pub hit_spot: bool,
}

impl Default for Gates {
    fn default() -> Self {
        Self { in_boundary: true, in_spot_volumes: 0, hit_spot: false }
    }
}

impl Gates {
    /// run_round.sequencebegin: outside Best_Line, the line counts as started in a spot volume when one holds the skater.
    pub fn sequence_begin(&mut self, variant: i32) {
        if variant != variant::BEST_LINE {
            self.hit_spot = self.in_spot_volumes > 0;
        }
    }

    /// triggerentercollision / triggerexitcollision of the round boundary.
    pub fn boundary(&mut self, inside: bool) {
        self.in_boundary = inside;
    }

    /// triggerentercollision of a spot volume (outside Best_Line): one more volume holds the skater, the line hit one.
    pub fn enter_spot(&mut self) {
        self.in_spot_volumes += 1;
        self.hit_spot = true;
    }

    /// triggerexitcollision of a spot volume.
    pub fn exit_spot(&mut self) {
        self.in_spot_volumes = self.in_spot_volumes.saturating_sub(1);
    }
}

/// What a banked line held, for the trick type gate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineFacts<'a> {
    /// Completed tricks by catalog category (`Trick.GetNumTrickType`).
    pub tricks: &'a [u16],
    /// An air of the line landed with body flips (`didFlip`, `Trick.GetCompletedAirNumFlips`).
    pub flipped: bool,
}

/// Why a line scored nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Scored,
    OutOfBounds,
    NoSpotVolume,
    WrongTrickType,
}

/// The catalog category a trick type variant asks for (`Trick.eTrickType` Grab / Grind / Footplant / Handplant /
/// Hippyjump, matched to the catalog categories by name).
pub fn variant_category(v: i32) -> Option<usize> {
    match v {
        variant::SEQUENCE_GRAB => Some(4),
        variant::SEQUENCE_GRIND => Some(5),
        variant::SEQUENCE_FOOTPLANT => Some(13),
        variant::SEQUENCE_HANDPLANT => Some(6),
        variant::SEQUENCE_HIPPYJUMP => Some(10),
        _ => None,
    }
}

/// run_round.sequencecomplete @17-206: the first failing gate zeroes the line (out of the boundary; a round with spot
/// volumes and a line that hit none; the variant's trick type missing, or a flip round without a flip).
pub fn gate_line(variant: i32, spot_volumes: usize, gates: &Gates, line: LineFacts) -> Gate {
    if !gates.in_boundary {
        Gate::OutOfBounds
    } else if spot_volumes > 0 && !gates.hit_spot {
        Gate::NoSpotVolume
    } else if variant_category(variant).is_some_and(|c| line.tricks.get(c).copied().unwrap_or(0) == 0)
        || variant == variant::SEQUENCE_FLIP && !line.flipped
    {
        Gate::WrongTrickType
    } else {
        Gate::Scored
    }
}

/// setup_round `UseSequence` (@651-686): the rounds whose banked lines score. Grind_Length and Speed score their own
/// completion messages, the air rounds ([`air_contest`]) each landed air.
pub fn uses_sequence(v: i32) -> bool {
    matches!(v, variant::SEQUENCE | variant::BEST_LINE | variant::SEQUENCE_FLIP | variant::AIR_ONLY | variant::GRIND_ONLY)
        || variant_category(v).is_some()
}

/// setup_round `AirContest` (@566-605): Air_Distance .. Air_Time score every clean air (run_round.aircompleted).
pub fn air_contest(v: i32) -> bool {
    (variant::AIR_DISTANCE..=variant::AIR_TIME).contains(&v)
}

/// The last landed air: the score state's completed-air record (P+0x2648..0x2674, valid at P+0x3932), the air
/// collector's measurements snapshotted by 82DA8360 when the air ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CompletedAir {
    /// Air collector updates (+0x930, one per unsuspended update).
    pub ticks: u32,
    /// Takeoff to landing with the height left out (+0x318).
    pub horizontal_distance: f32,
    /// Peak height above the takeoff (+0x31C).
    pub height: f32,
    /// Seconds with a grab as the current trick (+0x328).
    pub grab_time: f32,
    /// Signed half turns of spin (+0x928).
    pub spin_half_turns: i32,
    /// Signed body flips (+0x92C).
    pub flips: i32,
}

impl CompletedAir {
    /// GetCompletedAirTime (8283D0D0): ticks times 1/60 (0x820849C8).
    pub fn time(&self) -> f32 {
        self.ticks as f32 * f32::from_bits(0x3C88_8889)
    }

    /// GetCompletedAirDegreesOfSpin (8283CF28).
    pub fn degrees_of_spin(&self) -> f32 {
        (self.spin_half_turns * 180) as f32
    }
}

/// run_round.aircompleted: the points of one clean air in an air round, by variant (None outside the air rounds).
pub fn air_points(v: i32, air: &CompletedAir) -> Option<f32> {
    match v {
        variant::AIR_DISTANCE => Some(air.horizontal_distance),
        variant::AIR_GRAB_TIME => Some(air.grab_time),
        variant::AIR_HEIGHT => Some(air.height),
        variant::AIR_SPIN => Some(air.degrees_of_spin().abs()),
        variant::AIR_TIME => Some(air.time()),
        _ => None,
    }
}

/// run_round.grindcompleted: a Grind_Length round scores each counted grind's length (`M.GrindLength`), zeroed out of
/// the boundary (no spot volume gate).
pub fn grind_points(gates: &Gates, length: f32) -> (f32, Gate) {
    if gates.in_boundary { (length, Gate::Scored) } else { (0.0, Gate::OutOfBounds) }
}

/// The wrong-type warning's announcer modifier per variant (@233-289, PlayAnnouncerSpeech(307, n)): 2 for the air
/// rounds, 3 grab, 4 grind, 5 spin, else 1.
pub fn wrong_type_modifier(v: i32) -> u32 {
    match v {
        variant::AIR_DISTANCE | variant::AIR_GRAB_TIME | variant::AIR_ONLY | variant::AIR_TIME => 2,
        variant::SEQUENCE_GRAB => 3,
        variant::SEQUENCE_GRIND => 4,
        variant::AIR_SPIN => 5,
        _ => 1,
    }
}

/// The local player's wrong trick counter (@215-299; NumWrongTricksToWarn 3 from setup_code).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrongTricks {
    pub count: u32,
    pub warn_at: u32,
}

impl Default for WrongTricks {
    fn default() -> Self {
        Self { count: 0, warn_at: 3 }
    }
}

impl WrongTricks {
    /// After the player's line: true when the warning shows now (central message + speech line 307).
    pub fn line(&mut self, gate: Gate, points: f32) -> bool {
        if gate == Gate::WrongTrickType {
            self.count += 1;
            if self.count >= self.warn_at {
                self.count = 0;
                return true;
            }
        } else if points > 0.0 {
            self.count = 0;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_rounds_score_each_air_by_their_measure_and_skip_lines() {
        let air = CompletedAir { ticks: 90, horizontal_distance: 7.5, height: 2.25, grab_time: 0.8, spin_half_turns: -3, flips: 1 };
        assert_eq!(air_points(variant::AIR_DISTANCE, &air), Some(7.5));
        assert_eq!(air_points(variant::AIR_GRAB_TIME, &air), Some(0.8));
        assert_eq!(air_points(variant::AIR_HEIGHT, &air), Some(2.25));
        assert_eq!(air_points(variant::AIR_SPIN, &air), Some(540.0));
        assert!((air_points(variant::AIR_TIME, &air).unwrap() - 1.5).abs() < 1e-5);
        assert_eq!(air_points(variant::AIR_ONLY, &air), None);
        assert!((9..=13).all(air_contest) && !air_contest(variant::AIR_ONLY) && !air_contest(variant::SEQUENCE));
        assert!([0, 1, 2, 3, 4, 5, 6, 14, 15, 16].into_iter().all(uses_sequence));
        assert!(!(7..=13).any(uses_sequence));
    }

    #[test]
    fn a_grind_length_round_scores_the_grind_inside_the_boundary_only() {
        let mut g = Gates { hit_spot: false, ..Gates::default() };
        assert_eq!(grind_points(&g, 12.5), (12.5, Gate::Scored), "no spot volume gate");
        g.boundary(false);
        assert_eq!(grind_points(&g, 12.5), (0.0, Gate::OutOfBounds));
    }

    #[test]
    fn line_gates_follow_the_contest_graph() {
        let mut g = Gates::default();
        let mut tricks = [0u16; 14];
        fn line(t: &[u16; 14], flipped: bool) -> LineFacts<'_> {
            LineFacts { tricks: &t[..], flipped }
        }
        assert_eq!(gate_line(variant::SEQUENCE, 0, &g, line(&tricks, false)), Gate::Scored);
        // A round with spot volumes: the line must start in one or enter one.
        assert_eq!(gate_line(variant::SEQUENCE, 1, &g, line(&tricks, false)), Gate::NoSpotVolume);
        g.enter_spot();
        g.exit_spot();
        assert_eq!(gate_line(variant::SEQUENCE, 1, &g, line(&tricks, false)), Gate::Scored, "entered during the line");
        g.sequence_begin(variant::SEQUENCE);
        assert_eq!(gate_line(variant::SEQUENCE, 1, &g, line(&tricks, false)), Gate::NoSpotVolume, "next line began outside");
        g.enter_spot();
        g.sequence_begin(variant::SEQUENCE);
        assert!(g.hit_spot, "began inside");
        // Trick type rounds.
        assert_eq!(gate_line(variant::SEQUENCE_GRAB, 1, &g, line(&tricks, false)), Gate::WrongTrickType);
        tricks[4] = 1;
        assert_eq!(gate_line(variant::SEQUENCE_GRAB, 1, &g, line(&tricks, false)), Gate::Scored);
        assert_eq!(gate_line(variant::SEQUENCE_FLIP, 1, &g, line(&tricks, false)), Gate::WrongTrickType);
        assert_eq!(gate_line(variant::SEQUENCE_FLIP, 1, &g, line(&tricks, true)), Gate::Scored);
        // Out of bounds wins over every other gate.
        g.boundary(false);
        assert_eq!(gate_line(variant::SEQUENCE_FLIP, 1, &g, line(&tricks, false)), Gate::OutOfBounds);
    }

    #[test]
    fn three_wrong_lines_warn_and_a_scoring_line_resets() {
        let mut w = WrongTricks::default();
        assert!(!w.line(Gate::WrongTrickType, 0.0));
        assert!(!w.line(Gate::Scored, 120.0), "a scoring line resets the count");
        assert!(!w.line(Gate::WrongTrickType, 0.0));
        assert!(!w.line(Gate::WrongTrickType, 0.0));
        assert!(w.line(Gate::WrongTrickType, 0.0), "the third in a row warns");
        assert_eq!(w.count, 0);
        assert!(!w.line(Gate::OutOfBounds, 0.0) && w.count == 0, "other gates leave the count");
        assert_eq!((wrong_type_modifier(variant::SEQUENCE_GRAB), wrong_type_modifier(variant::AIR_TIME), wrong_type_modifier(variant::SEQUENCE)), (3, 2, 1));
    }

    fn round(run_type: RunType) -> Round {
        Round { round_time: 2.0, run_type, cumulative: false, cumulative_min: 0.0, ai_adjustment: 1.0, demo_target: None }
    }

    fn run_until(run: &mut ContestRun, state: State) -> Vec<Command> {
        let mut out = Vec::new();
        for _ in 0..10_000 {
            if run.state() == state {
                return out;
            }
            out.extend(run.tick());
        }
        panic!("never reached {state:?}");
    }

    #[test]
    fn place_points_give_n_minus_i_and_ties_keep_the_higher_points() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal)], 3));
        run.start();
        run_until(&mut run, State::RunRound);
        for (c, p) in [(0, 500.0), (1, 900.0), (2, 500.0), (3, 100.0)] {
            run.handle(Event::Score { competitor: c, points: p });
        }
        run_until(&mut run, State::Results);
        assert_eq!(run.totals(), [2, 3, 2, 0]);
    }

    fn play_team_round(run: &mut ContestRun, scores: &[(usize, f32)]) {
        run_until(run, State::RunRound);
        for &(c, p) in scores {
            run.handle(Event::Score { competitor: c, points: p });
        }
        run_until(run, State::Results);
        run.handle(Event::Continue);
    }

    #[test]
    fn team_rows_score_by_team_give_the_leading_team_a_point_and_win_only_when_ahead() {
        let mut p = Params::new(vec![round(RunType::Normal); 3], 3);
        p.teams = true;
        let mut run = ContestRun::new(p);
        run.start();
        assert_eq!((0..4).map(|c| run.team_of(c)).collect::<Vec<_>>(), [0, 0, 1, 1]);
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 300.0 });
        run.handle(Event::Score { competitor: 2, points: 400.0 });
        assert_eq!((run.team_round_scores(), run.team_leader()), ([300.0, 400.0], Some(1)));
        run.handle(Event::Score { competitor: 1, points: 100.0 });
        assert_eq!(run.team_leader(), None, "level teams: nobody leads");
        run_until(&mut run, State::Results);
        assert_eq!((run.team_totals(), run.totals()), ([0, 0], &[0u32; 4][..]), "a tied round gives no point, no place points");
        run.handle(Event::Continue);
        play_team_round(&mut run, &[(1, 500.0), (3, 200.0)]);
        play_team_round(&mut run, &[(2, 50.0)]);
        assert_eq!(run.team_totals(), [1, 1]);
        assert_eq!(run.state(), State::EndOptions);
        assert!(matches!(run.handle(Event::Continue).last(), Some(Command::Complete(Completion::Abandoned))), "a tie loses");
    }

    #[test]
    fn the_best_score_counts_unless_cumulative_and_ai_scores_take_the_adjustment() {
        let mut r = round(RunType::Normal);
        r.ai_adjustment = 0.5;
        let mut run = ContestRun::new(Params::new(vec![r], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 300.0 });
        run.handle(Event::Score { competitor: 0, points: 200.0 });
        run.handle(Event::Score { competitor: 1, points: 800.0 });
        assert_eq!(run.round_scores(), [300.0, 400.0]);
        let mut r = round(RunType::Normal);
        (r.cumulative, r.cumulative_min) = (true, 100.0);
        let mut run = ContestRun::new(Params::new(vec![r], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        for p in [300.0, 50.0, 200.0] {
            run.handle(Event::Score { competitor: 0, points: p });
        }
        assert_eq!(run.round_scores()[0], 500.0);
    }

    #[test]
    fn a_tie_for_the_top_total_wins_and_the_music_follows_the_rounds() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal), round(RunType::Normal)], 1));
        let mut music = Vec::new();
        let take = |cmds: Vec<Command>, music: &mut Vec<u8>| {
            music.extend(cmds.into_iter().filter_map(|c| if let Command::MusicTrigger(m) = c { Some(m) } else { None }));
        };
        take(run.start(), &mut music);
        for (player, ai) in [(900.0, 100.0), (100.0, 900.0)] {
            take(run_until(&mut run, State::RunRound), &mut music);
            run.handle(Event::Score { competitor: 0, points: player });
            run.handle(Event::Score { competitor: 1, points: ai });
            take(run_until(&mut run, State::Results), &mut music);
            take(run.handle(Event::Continue), &mut music);
        }
        assert_eq!(run.totals(), [1, 1]);
        assert_eq!(run.state(), State::EndOptions);
        assert_eq!(music, [0, 1, 7, 0, 1, 7, 8], "the round timer (2 s) is shorter than the audio end lead (3 s)");
        assert_eq!(run.handle(Event::Continue), [Command::Complete(Completion::Owned)]);
    }

    #[test]
    fn solo_runs_keep_the_best_run_and_ai_roll_once() {
        let mut p = Params::new(vec![round(RunType::SoloRun { runs: 2, ai_min: 100.0, ai_max: 100.0 })], 1);
        p.seed = 7;
        let mut run = ContestRun::new(p);
        run.start();
        assert_eq!(run.round_scores(), [0.0, 100.0]);
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 300.0 });
        run.tick();
        let mut runs = 1;
        for _ in 0..10_000 {
            if run.state() == State::Results {
                break;
            }
            for c in run.tick() {
                if let Command::RoundStart { run: r, .. } = c {
                    runs = r;
                    assert_eq!(run.round_scores()[0], 0.0, "each run starts at 0");
                    run.handle(Event::Score { competitor: 0, points: 50.0 });
                }
            }
        }
        assert_eq!((runs, run.round_scores()[0], run.totals()), (2, 300.0, &[1, 0][..]));
    }

    #[test]
    fn a_timed_run_scores_zero_when_time_runs_out_and_a_demo_below_target_fails() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::TimedRunSingle)], 0));
        run.start();
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 500.0 });
        run_until(&mut run, State::Results);
        assert_eq!(run.round_scores(), [0.0]);
        let mut r = round(RunType::Normal);
        r.demo_target = Some(1000.0);
        let mut p = Params::new(vec![r, round(RunType::Normal)], 0);
        p.demo = true;
        let mut run = ContestRun::new(p);
        run.start();
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 400.0 });
        run_until(&mut run, State::Results);
        let out = run.handle(Event::Continue);
        assert!(out.contains(&Command::MusicTrigger(9)) && out.contains(&Command::EndOptions { won: false }), "{out:?}");
    }
}
