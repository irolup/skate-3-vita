//! A race run, re-implemented from the retail race graph `race_shared` (research b876, b982; doc 42). Player first:
//! opponents only report their finishes. First place in time owns it, first place under KilledItTime kills it, behind
//! an AI skater loses (end_heat's place rule, research b984).
//! Details: docs/hails-additions/42-challenges.md#change-the-race-run-cratesskate-coresrcchallengesrace_runrs

use super::timers::{TimerId, Timers, TICKS_PER_SECOND};
use super::{Completion, Flow};

/// The countdown movie's GO: its intro timeline hides itself 60 frames on (2.0 s at 30 a second); see
/// `Params::go_display_time`.
pub const GO_DISPLAY_TIME: f32 = 2.0;

/// One race's values from the setup export (challenges.json `races`) or a mod; graph constants as defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Split trigger volume ids per leg; the last of the last leg is the finish.
    pub splits: Vec<Vec<u64>>,
    /// Seconds added to the heat timer at the end of each leg but the last (EndTimeBonus; 0 on every disc row).
    pub end_time_bonus: Vec<f32>,
    pub time_limit: f32,
    pub time_limit_warning: f32,
    pub killed_it_time: f32,
    pub place_to_win: u32,
    pub include_321: bool,
    pub countdown_delay: f32,
    pub countdown_time: f32,
    /// Seconds GO stays on the countdown HUD after the start: the countdown component (vtable 82306260, update
    /// 82664990) stops at 0 without hiding, and the movie's `intro` timeline reaches `invisible` / `nothing` 60 frames
    /// on (2.0 s at 30 a second), so the hide after that changes nothing on screen. A mod can replace it.
    pub go_display_time: f32,
    /// RacePassTimerUpdate's period (run_heat, re-armed; b982 @384-481): the position DPO follows the standings.
    pub pass_refresh_time: f32,
    /// Racers in the heat with the player (NumCompetitors, the position DPO's "of N").
    pub competitors: u32,
    /// TeamsEnabled (race_shared setup_code; single player: the row's Teams flag): only then does setup_heat set up
    /// the position DPO.
    pub teams: bool,
    pub end_round_time: f32,
    pub owned_display_time: f32,
    pub killed_display_time: f32,
    pub lose_display_time: f32,
    /// A stored best under this does not count as a record.
    pub no_record_below: f32,
}

impl Params {
    pub fn new(splits: Vec<Vec<u64>>, time_limit: f32, time_limit_warning: f32, killed_it_time: f32) -> Self {
        Self {
            splits,
            end_time_bonus: Vec::new(),
            time_limit,
            time_limit_warning,
            killed_it_time,
            place_to_win: 1,
            include_321: true,
            countdown_delay: 1.5,
            countdown_time: 3.0,
            go_display_time: GO_DISPLAY_TIME,
            pass_refresh_time: 1.5,
            competitors: 1,
            teams: false,
            end_round_time: 3.0,
            owned_display_time: 3.1,
            killed_display_time: 3.3,
            lose_display_time: 2.0,
            no_record_below: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    SetupHeat,
    Countdown,
    RunHeat,
    KilledIt,
    CleanupHeat,
    Results,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    TriggerEnter { volume: u64 },
    /// An opponent crossed the finish (the finish order moves on): its competitor id (1 .. N - 1, the player is 0).
    OpponentFinished { competitor: u32 },
    Continue,
    Retry,
    RestartChallenge,
    Abandon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Banner {
    OwnedIt,
    KilledIt,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    TeleportToStart,
    RaceReset,
    RaceStart,
    RaceSetProgress { leg: usize, split: usize },
    RaceFinishPlayer { time: f32 },
    RaceStop,
    ShowGates { leg: usize },
    RemoveGates,
    StartCountdownHud { ticks: i32 },
    /// The audio's mission music trigger (eSk8MissionMusicTrigger, posted by the race scripts' state entries:
    /// 0 Countdown in `countdown`, 1 Start in `run_heat`; research music-challenges §6).
    MusicTrigger(u8),
    StartTimerHud { ticks: i32 },
    /// setup_heat DPO 1 (when the heat has a KilledItTime): ID_CHALLENGE_RACE_KILLED_IT_TIME, icon KilledIt, Time.
    DpoKilledItTime(f32),
    /// setup_heat's position DPO (TeamsEnabled only): ID_DPO_POSITION, Ints, (1, of); `second`: after the KilledIt
    /// DPO, in slot 1 (DPOUseSecondDPO), else the only DPO in slot 0.
    DpoPosition { of: u32, second: bool },
    /// run_heat RacePassTimerUpdate (every `pass_refresh_time`): the host puts the player's place in the position DPO.
    RacePassTimerUpdate,
    /// cleanup_heat: the DPOs go with the leaderboard.
    DpoHide,
    Leaderboard(bool),
    RaceFinishedMessage,
    TimeUpMessage,
    Banner(Banner, bool),
    KilledItEffect(bool),
    SetBestTime(f32),
    Results { time: Option<f32>, place: Option<u32> },
    PauseMenu(bool),
    Complete(Completion),
}

#[derive(Clone, Debug, PartialEq)]
pub struct RaceRun {
    params: Params,
    state: State,
    timers: Timers,
    best_time: f32,
    leg: usize,
    split: usize,
    racing: bool,
    countdown_hud: bool,
    elapsed_ticks: i64,
    time: Option<f32>,
    place: Option<u32>,
    next_place: u32,
    /// The opponents who finished before the player, in order.
    ahead: Vec<u32>,
    result: Flow,
    warning: Option<TimerId>,
    limit: Option<TimerId>,
    countdown: Option<TimerId>,
    /// RacePassTimerUpdate's re-armed timer while racing.
    pass: Option<TimerId>,
    end_round: Option<TimerId>,
    banner: Option<TimerId>,
}

impl RaceRun {
    /// A new run; `best_time` is the stored record (0 = none).
    pub fn new(params: Params, best_time: f32) -> Self {
        Self {
            params,
            state: State::SetupHeat,
            timers: Timers::default(),
            best_time,
            leg: 0,
            split: 0,
            racing: false,
            countdown_hud: false,
            elapsed_ticks: 0,
            time: None,
            place: None,
            next_place: 1,
            ahead: Vec::new(),
            result: Flow::Lose,
            warning: None,
            limit: None,
            countdown: None,
            pass: None,
            end_round: None,
            banner: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn params(&self) -> &Params {
        &self.params
    }

    /// Ticks left on the 3-2-1 HUD countdown (AddHUDCountdownTimer, b995 item 4), while it runs: the HUD's
    /// `Countdown_GetCountdownTime` reads its whole seconds. `None` before it starts (the CountdownDelay) and after it.
    pub fn countdown_hud_ticks(&self) -> Option<i32> {
        if self.state != State::Countdown || !self.countdown_hud {
            return None;
        }
        self.countdown.and_then(|id| self.timers.remaining(id))
    }

    pub fn best_time(&self) -> f32 {
        self.best_time
    }

    /// The count-up race time in seconds.
    pub fn elapsed(&self) -> f32 {
        self.elapsed_ticks as f32 / TICKS_PER_SECOND
    }

    pub fn limit_ticks(&self) -> Option<i32> {
        self.limit.and_then(|id| self.timers.remaining(id))
    }

    pub fn finished(&self) -> bool {
        self.state == State::Complete
    }

    pub fn start(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        self.enter(State::SetupHeat, &mut out);
        out
    }

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        let mut out = Vec::new();
        if self.finished() {
            return out;
        }
        match event {
            Event::TriggerEnter { volume } if self.state == State::RunHeat && self.racing => self.split_entered(volume, &mut out),
            Event::OpponentFinished { competitor } if self.state == State::RunHeat => {
                self.next_place += 1;
                if self.time.is_none() {
                    self.ahead.push(competitor);
                }
            }
            Event::Continue if self.state == State::Results => self.complete(&mut out),
            Event::Retry if self.state == State::Results => self.enter(State::SetupHeat, &mut out),
            Event::RestartChallenge => {
                out.push(Command::RaceStop);
                self.enter(State::SetupHeat, &mut out);
            }
            Event::Abandon => {
                out.push(Command::RaceStop);
                self.result = Flow::Exit;
                self.complete(&mut out);
            }
            _ => {}
        }
        out
    }

    /// One 60 Hz update: the count-up race time, then the countdown timers.
    pub fn tick(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        if self.state == State::RunHeat && self.racing {
            self.elapsed_ticks += 1;
        }
        for id in self.timers.tick() {
            if self.finished() {
                break;
            }
            self.expired(id, &mut out);
        }
        out
    }

    fn enter(&mut self, state: State, out: &mut Vec<Command>) {
        self.state = state;
        match state {
            State::SetupHeat => {
                self.timers = Timers::default();
                (self.leg, self.split, self.elapsed_ticks, self.next_place) = (0, 0, 0, 1);
                self.ahead.clear();
                (self.racing, self.countdown_hud, self.time, self.place, self.result) = (false, false, None, None, Flow::Lose);
                (self.warning, self.limit, self.countdown, self.end_round, self.banner) = (None, None, None, None, None);
                self.pass = None;
                out.extend([Command::TeleportToStart, Command::RaceReset, Command::Leaderboard(true)]);
                if self.params.killed_it_time > 0.0 {
                    out.push(Command::DpoKilledItTime(self.params.killed_it_time));
                }
                // setup_heat: the position DPO only with TeamsEnabled, in slot 1 after a KilledIt DPO
                // (DPOUseSecondDPO), else in slot 0; with neither the DPO stays hidden.
                if self.params.teams {
                    out.push(Command::DpoPosition { of: self.params.competitors, second: self.params.killed_it_time > 0.0 });
                }
                self.enter(State::Countdown, out);
            }
            State::Countdown => {
                out.push(Command::MusicTrigger(0));
                out.push(Command::ShowGates { leg: 0 });
                if self.params.include_321 {
                    self.countdown = Some(self.timers.add_countdown(self.params.countdown_delay));
                } else {
                    self.enter(State::RunHeat, out);
                }
            }
            State::RunHeat => {
                self.racing = true;
                out.push(Command::MusicTrigger(1));
                out.push(Command::RaceStart);
                self.pass = Some(self.timers.add_countdown(self.params.pass_refresh_time));
                let p = &self.params;
                if p.time_limit > 0.0 {
                    if p.time_limit_warning < p.time_limit {
                        self.warning = Some(self.timers.add_countdown(p.time_limit - p.time_limit_warning));
                    } else {
                        let id = self.timers.add_countdown(p.time_limit);
                        self.limit = Some(id);
                        out.push(Command::StartTimerHud { ticks: Timers::ticks(p.time_limit) });
                    }
                }
            }
            State::KilledIt => {
                out.push(Command::RaceStop);
                let won = if self.params.teams {
                    self.time.is_some() && self.team_points().1 == Some(0)
                } else {
                    self.place.is_some_and(|p| p <= self.params.place_to_win)
                };
                let killed = won && self.time.is_some_and(|t| t > 0.0 && t <= self.params.killed_it_time);
                self.result = if killed { Flow::Kill } else if won { Flow::Win } else { Flow::Lose };
                match self.result {
                    Flow::Kill => out.extend([Command::KilledItEffect(true), Command::Banner(Banner::KilledIt, true)]),
                    Flow::Win => out.push(Command::Banner(Banner::OwnedIt, true)),
                    _ => {}
                }
                self.end_round = Some(self.timers.add_countdown(self.params.end_round_time));
            }
            State::CleanupHeat => {
                out.extend([Command::RemoveGates, Command::Leaderboard(false), Command::DpoHide]);
                let display = match self.result {
                    Flow::Kill => self.params.killed_display_time,
                    Flow::Win => self.params.owned_display_time,
                    _ => {
                        out.push(Command::Banner(Banner::Failed, true));
                        self.params.lose_display_time
                    }
                };
                if let Some(t) = self.time.filter(|&t| t > 0.0) {
                    if self.best_time < self.params.no_record_below || t < self.best_time {
                        self.best_time = t;
                        out.push(Command::SetBestTime(t));
                    }
                }
                self.banner = Some(self.timers.add_countdown(display));
            }
            State::Results => {
                out.push(Command::Results { time: self.time, place: self.place });
                out.push(Command::PauseMenu(true));
            }
            State::Complete => {}
        }
    }

    fn split_entered(&mut self, volume: u64, out: &mut Vec<Command>) {
        let splits = &self.params.splits[self.leg];
        let Some(i) = splits.iter().enumerate().skip(self.split).filter(|&(_, &v)| v == volume).map(|(i, _)| i + 1).last() else { return };
        self.split = i;
        out.push(Command::RaceSetProgress { leg: self.leg, split: i });
        if i < splits.len() {
            return;
        }
        if self.leg + 1 < self.params.splits.len() {
            let bonus = self.params.end_time_bonus.get(self.leg).copied().unwrap_or(0.0);
            if let Some(left) = self.limit_ticks().filter(|_| self.params.time_limit > 0.0 && bonus > 0.0) {
                let seconds = left as f32 / TICKS_PER_SECOND + bonus;
                self.timers.remove(self.limit.take().unwrap_or(TimerId(0)));
                self.limit = Some(self.timers.add_countdown(seconds));
                out.push(Command::StartTimerHud { ticks: Timers::ticks(seconds) });
            }
            self.leg += 1;
            self.split = 0;
            out.push(Command::ShowGates { leg: self.leg });
            return;
        }
        self.racing = false;
        let time = self.elapsed();
        self.time = Some(time);
        self.place = Some(self.next_place);
        self.next_place += 1;
        out.extend([Command::RaceFinishPlayer { time }, Command::RaceFinishedMessage]);
        self.drop_heat_timers();
        self.enter(State::KilledIt, out);
    }

    fn expired(&mut self, id: TimerId, out: &mut Vec<Command>) {
        if Some(id) == self.countdown {
            self.countdown = None;
            if !self.countdown_hud {
                self.countdown_hud = true;
                out.push(Command::StartCountdownHud { ticks: Timers::ticks(self.params.countdown_time) });
                self.countdown = Some(self.timers.add_countdown(self.params.countdown_time));
            } else {
                self.enter(State::RunHeat, out);
            }
        } else if Some(id) == self.warning {
            self.warning = None;
            let p = &self.params;
            let id = self.timers.add_countdown(p.time_limit_warning);
            self.limit = Some(id);
            out.push(Command::StartTimerHud { ticks: Timers::ticks(p.time_limit_warning) });
        } else if Some(id) == self.limit {
            self.limit = None;
            self.racing = false;
            out.push(Command::TimeUpMessage);
            self.drop_heat_timers();
            self.enter(State::KilledIt, out);
        } else if Some(id) == self.end_round {
            self.end_round = None;
            if self.result == Flow::Kill {
                out.push(Command::KilledItEffect(false));
            }
            self.enter(State::CleanupHeat, out);
        } else if Some(id) == self.banner {
            self.banner = None;
            self.enter(State::Results, out);
        } else if Some(id) == self.pass {
            self.pass = None;
            if self.racing {
                out.push(Command::RacePassTimerUpdate);
                self.pass = Some(self.timers.add_countdown(self.params.pass_refresh_time));
            }
        }
    }

    /// Competitor `c`'s team (0 = the player's): Competitor[1 .. N/2].Team = 1, the rest 2 (setup_code @224-302).
    pub fn team_of(&self, c: u32) -> usize {
        usize::from(c >= self.params.competitors / 2)
    }

    /// A team heat's points and the rank 1 team (doc 42 "Team contests"). The single player heat ends at the player's
    /// finish (run_heat.triggerentercollision @378-391), so the standings are the opponents ahead, then the player;
    /// the rest did not finish. Place i scores N - i (run_heat @205-221); with N <= 4 every finisher but last gets
    /// +1, a DNF 0 (end_heat @103-162). More points rank 1; level points: the winner's team (end_heat @486-542).
    pub fn team_points(&self) -> ([u32; 2], Option<usize>) {
        let mut points = [0u32; 2];
        let order = self.heat_points();
        for &(c, p) in &order {
            points[self.team_of(c)] += p;
        }
        let leader = match points[0].cmp(&points[1]) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal => order.first().map(|&(c, _)| self.team_of(c)),
        };
        (points, leader)
    }

    /// Each finisher's race points in finish order (competitor, points); the rest did not finish and score 0.
    pub fn heat_points(&self) -> Vec<(u32, u32)> {
        let n = self.params.competitors;
        let bonus = u32::from(n <= 4);
        self.ahead.iter().copied().chain(self.time.map(|_| 0)).enumerate()
            .map(|(i, c)| { let place = i as u32 + 1; (c, if place < n { n - place + bonus } else { 0 }) })
            .collect()
    }

    fn drop_heat_timers(&mut self) {
        for id in [self.warning.take(), self.limit.take(), self.pass.take()].into_iter().flatten() {
            self.timers.remove(id);
        }
    }

    fn complete(&mut self, out: &mut Vec<Command>) {
        let completion = match self.result {
            Flow::Kill => Completion::Killed,
            Flow::Win => Completion::Owned,
            _ => Completion::Abandoned,
        };
        self.drop_heat_timers();
        out.extend([Command::PauseMenu(false), Command::Complete(completion)]);
        self.state = State::Complete;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Params {
        Params::new(vec![vec![1, 2]], 60.0, 30.0, 10.0)
    }

    fn expire(run: &mut RaceRun, seconds: f32) -> Vec<Command> {
        (0..=Timers::ticks(seconds)).flat_map(|_| run.tick()).collect()
    }

    #[test]
    fn setup_heat_sets_the_two_dpos_and_racing_refreshes_the_position_every_one_and_a_half_seconds() {
        let mut p = params();
        p.competitors = 5;
        p.teams = true;
        let mut run = RaceRun::new(p.clone(), 0.0);
        let setup = run.start();
        assert!(setup.contains(&Command::DpoKilledItTime(10.0)), "{setup:?}");
        assert!(setup.contains(&Command::DpoPosition { of: 5, second: true }));
        p.teams = false;
        let solo = RaceRun::new(p.clone(), 0.0).start();
        assert!(!solo.iter().any(|c| matches!(c, Command::DpoPosition { .. })), "no TeamsEnabled, no position DPO");
        p.teams = true;
        p.killed_it_time = 0.0;
        let only = RaceRun::new(p, 0.0).start();
        assert!(only.contains(&Command::DpoPosition { of: 5, second: false }), "the only DPO, slot 0");
        expire(&mut run, 1.5);
        expire(&mut run, 3.0);
        assert_eq!(run.state(), State::RunHeat);
        let passes = (0..(60 * 4)).flat_map(|_| run.tick()).filter(|c| *c == Command::RacePassTimerUpdate).count();
        assert_eq!(passes, 2, "4 s of racing: updates at about 1.5 and 3.0 s");
        let mut none = params();
        none.killed_it_time = 0.0;
        let setup = RaceRun::new(none, 0.0).start();
        assert!(!setup.iter().any(|c| matches!(c, Command::DpoKilledItTime(_))), "no KilledItTime, no DPO 1");
    }

    #[test]
    fn the_hud_countdown_reads_its_ticks_only_while_it_runs() {
        let mut run = RaceRun::new(params(), 0.0);
        run.start();
        assert_eq!(run.countdown_hud_ticks(), None, "not during the countdown delay");
        expire(&mut run, 1.5);
        let start = run.countdown_hud_ticks().expect("the 3 s HUD countdown runs");
        assert!((178..=180).contains(&start), "{start}");
        for _ in 0..60 {
            run.tick();
        }
        assert_eq!(run.countdown_hud_ticks(), Some(start - 60), "one tick per update");
        expire(&mut run, 3.0);
        assert_eq!(run.state(), State::RunHeat);
        assert_eq!(run.countdown_hud_ticks(), None, "over at the start");
    }

    fn racing(best: f32) -> RaceRun {
        let mut run = RaceRun::new(params(), best);
        run.start();
        assert_eq!(run.state(), State::Countdown);
        assert!(expire(&mut run, 1.5).contains(&Command::StartCountdownHud { ticks: 180 }));
        expire(&mut run, 3.0);
        assert_eq!(run.state(), State::RunHeat);
        run
    }

    fn finish_after(run: &mut RaceRun, seconds: f32) -> Vec<Command> {
        for _ in 0..Timers::ticks(seconds) {
            run.tick();
        }
        run.handle(Event::TriggerEnter { volume: 1 });
        run.handle(Event::TriggerEnter { volume: 2 })
    }

    fn to_complete(run: &mut RaceRun, display: f32) -> Vec<Command> {
        let mut out = expire(run, 3.0);
        out.extend(expire(run, display));
        assert_eq!(run.state(), State::Results);
        out.extend(run.handle(Event::Continue));
        out
    }

    #[test]
    fn first_place_under_the_killed_it_time_kills_it() {
        let mut run = racing(0.0);
        let out = finish_after(&mut run, 8.0);
        assert!(out.contains(&Command::RaceFinishPlayer { time: 8.0 }));
        assert!(out.contains(&Command::Banner(Banner::KilledIt, true)));
        let out = to_complete(&mut run, 3.3);
        assert!(out.contains(&Command::SetBestTime(8.0)));
        assert_eq!(out.last(), Some(&Command::Complete(Completion::Killed)));
    }

    #[test]
    fn first_place_over_the_killed_it_time_owns_it() {
        let mut run = racing(0.0);
        assert!(finish_after(&mut run, 20.0).contains(&Command::Banner(Banner::OwnedIt, true)));
        assert_eq!(to_complete(&mut run, 3.1).last(), Some(&Command::Complete(Completion::Owned)));
    }

    fn team_racing(competitors: u32) -> RaceRun {
        let mut p = params();
        (p.teams, p.competitors) = (true, competitors);
        let mut run = RaceRun::new(p, 0.0);
        run.start();
        expire(&mut run, 1.5);
        expire(&mut run, 3.0);
        assert_eq!(run.state(), State::RunHeat);
        run
    }

    #[test]
    fn a_team_heat_is_won_by_the_team_with_more_points() {
        // Four riders: the player and 1 against 2 and 3. 2 then 1 finish ahead: 2 gets 3 + 1, 1 gets 2 + 1, the
        // player in third 1 + 1; 3 did not finish. Team 0: 5, team 1: 4.
        let mut run = team_racing(4);
        assert_eq!((run.team_of(0), run.team_of(1), run.team_of(2), run.team_of(3)), (0, 0, 1, 1));
        run.handle(Event::OpponentFinished { competitor: 2 });
        run.handle(Event::OpponentFinished { competitor: 1 });
        let out = finish_after(&mut run, 8.0);
        assert_eq!(run.team_points(), ([5, 4], Some(0)));
        assert_eq!(run.heat_points(), vec![(2, 4), (1, 3), (0, 2)]);
        assert!(out.contains(&Command::Banner(Banner::KilledIt, true)), "third place still kills it with the team");
        // Six riders (no bonus): 3, 4 and 5 ahead give team 1 5 + 4 + 3; the player in fourth gets 2.
        let mut run = team_racing(6);
        for c in [3, 4, 5] {
            run.handle(Event::OpponentFinished { competitor: c });
        }
        let out = finish_after(&mut run, 8.0);
        assert_eq!(run.team_points(), ([2, 12], Some(1)));
        assert!(!out.iter().any(|c| matches!(c, Command::Banner(..))), "the other team ranks first: a loss");
        // Level points (six riders, 1, 3, 4 ahead: 5 + 2 against 4 + 3): the heat winner.s team ranks first.
        let mut run = team_racing(6);
        for c in [1, 3, 4] {
            run.handle(Event::OpponentFinished { competitor: c });
        }
        finish_after(&mut run, 8.0);
        assert_eq!(run.team_points(), ([7, 7], Some(0)));
        // The player in last scores 0.
        let mut run = team_racing(4);
        for c in [1, 2, 3] {
            run.handle(Event::OpponentFinished { competitor: c });
        }
        finish_after(&mut run, 8.0);
        assert_eq!(run.team_points(), ([4, 5], Some(1)));
    }

    #[test]
    fn finishing_behind_an_ai_skater_loses_but_keeps_the_best_time() {
        let mut run = racing(0.0);
        run.handle(Event::OpponentFinished { competitor: 1 });
        let out = finish_after(&mut run, 5.0);
        assert!(!out.iter().any(|c| matches!(c, Command::Banner(..))));
        let out = to_complete(&mut run, 2.0);
        assert!(out.contains(&Command::Banner(Banner::Failed, true)));
        assert!(out.contains(&Command::SetBestTime(5.0)), "retail records the time on any finish");
        assert_eq!(out.last(), Some(&Command::Complete(Completion::Abandoned)));
    }

    #[test]
    fn the_time_limit_shows_its_last_thirty_seconds_then_fails_the_race() {
        let mut run = racing(0.0);
        assert!(expire(&mut run, 30.0).contains(&Command::StartTimerHud { ticks: 1800 }));
        let out = expire(&mut run, 30.0);
        assert!(out.contains(&Command::TimeUpMessage));
        assert_eq!(run.state(), State::KilledIt);
        let out = to_complete(&mut run, 2.0);
        assert!(!out.iter().any(|c| matches!(c, Command::SetBestTime(_))));
        assert_eq!(out.last(), Some(&Command::Complete(Completion::Abandoned)));
    }

    #[test]
    fn splits_may_be_skipped_but_never_counted_backwards() {
        let mut run = RaceRun::new(Params::new(vec![vec![1, 2, 3]], 60.0, 30.0, 10.0), 0.0);
        run.start();
        expire(&mut run, 1.5);
        expire(&mut run, 3.0);
        assert_eq!(run.handle(Event::TriggerEnter { volume: 2 }), vec![Command::RaceSetProgress { leg: 0, split: 2 }]);
        assert!(run.handle(Event::TriggerEnter { volume: 1 }).is_empty());
        assert!(run.handle(Event::TriggerEnter { volume: 3 }).contains(&Command::RaceFinishedMessage));
    }

    #[test]
    fn a_leg_end_moves_to_the_next_leg() {
        let mut run = RaceRun::new(Params::new(vec![vec![1], vec![2]], 0.0, 30.0, 10.0), 0.0);
        run.start();
        expire(&mut run, 1.5);
        expire(&mut run, 3.0);
        assert!(run.handle(Event::TriggerEnter { volume: 1 }).contains(&Command::ShowGates { leg: 1 }));
        assert!(run.handle(Event::TriggerEnter { volume: 2 }).contains(&Command::RaceSetProgress { leg: 1, split: 1 }));
        assert_eq!(run.state(), State::KilledIt);
    }

    #[test]
    fn the_best_time_only_improves_and_retry_runs_the_heat_again() {
        let mut run = racing(7.0);
        finish_after(&mut run, 8.0);
        let out = expire(&mut run, 3.0);
        assert!(!out.iter().any(|c| matches!(c, Command::SetBestTime(_))));
        expire(&mut run, 3.3);
        run.handle(Event::Retry);
        assert_eq!(run.state(), State::Countdown);
        assert_eq!(run.best_time(), 7.0);
        let mut fresh = racing(0.5);
        finish_after(&mut fresh, 9.0);
        assert!(expire(&mut fresh, 3.0).contains(&Command::SetBestTime(9.0)), "a stored best under 1 s is no record");
    }

    #[test]
    fn a_volume_listed_twice_counts_as_its_later_split() {
        let mut run = RaceRun::new(Params::new(vec![vec![1, 1, 2]], 60.0, 30.0, 10.0), 0.0);
        run.start();
        expire(&mut run, 1.5);
        expire(&mut run, 3.0);
        assert_eq!(run.handle(Event::TriggerEnter { volume: 1 }), vec![Command::RaceSetProgress { leg: 0, split: 2 }]);
    }

    #[test]
    fn a_leg_end_time_bonus_extends_the_heat_timer() {
        let mut params = Params::new(vec![vec![1], vec![2]], 10.0, 30.0, 10.0);
        params.end_time_bonus = vec![5.0];
        let mut run = RaceRun::new(params, 0.0);
        run.start();
        expire(&mut run, 1.5);
        assert!(expire(&mut run, 3.0).contains(&Command::StartTimerHud { ticks: 600 }));
        assert!(run.handle(Event::TriggerEnter { volume: 1 }).contains(&Command::StartTimerHud { ticks: 900 }));
        assert_eq!(run.limit_ticks(), Some(900));
    }

    #[test]
    fn abandon_completes_as_abandoned() {
        let mut run = racing(0.0);
        let out = run.handle(Event::Abandon);
        assert_eq!(out.last(), Some(&Command::Complete(Completion::Abandoned)));
        assert!(run.finished());
    }
}
