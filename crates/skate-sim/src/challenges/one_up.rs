//! 1-Ups in play (Phase 5 CU; upstream `one_up_host.rs`, research b1055, doc 42 "1-Ups"): a `one_ups` row from
//! `career.pak` runs on the core's `OneUpRun`. The pro rides the challenge's lines (`ch_<id>`) on its turns; between turns
//! everyone stands at the round's wait spot and the runner at its start spot. The player's score is its clean landed
//! lines in its run (the run counts only a line that began inside it). One call per sim tick; the output goes through
//! [`FtlOut`] like the other hosts (the leaderboard shows the letters as its score column, as upstream).
//!
//! **Not retail (ours, owner decision pending):** upstream's pro is a simulated physics skater whose landed lines score;
//! the Vita has no simulated tier, so the pro rides its line as a puppet and *banks one stand-in line* in its run: the score to
//! beat (or, when it sets the score, the row's first threshold) times a seeded factor of 0.75 to 1.3. As upstream's open
//! list says (but the turn fades and the camera on the pro's run, which are here): no speech lines, no highlight reel, and the intro NIS is answered
//! at once. Rows without a pro (10 of 14) are not run (as upstream).
use super::contest::{Board, ScoreRow};
use super::ftl::{start_intro, Central, DpoOut, EndOptions, FtlLike, FtlOut, Staging};
use skate_core::presentation_fade::{Fade, FadeMode, FadeMsg};
use super::presenter::Presenter;
use super::race::{ClockUpdate, PlaceRacer, RaceActions, RaceInputs};
use super::ChallengeFacts;
use skate_core::challenges::one_up_run::{Banner, Command, Event, OneUpRun, Params, State};
use skate_core::challenges::{Completion, Flow};
use skate_core::living_world::LivingWorldId;
use skate_data::career_rows::{ChallengeFile, OneUp, Row};

const SKATE: &str = "SKATE";
/// `eLeaderBoardHUD_1up` (the leaderboard movie's enum: IntStringInt 0, 1up 1, ...).
const ONE_UP_LAYOUT: i32 = 1;

pub struct OneUpHost {
    pub id: String,
    file: ChallengeFile,
    run: OneUpRun,
    pro: Option<Pro>,
    pack: Option<Vec<u8>>,
    names: Vec<String>,
    queued: Vec<Command>,
    pending: RaceActions,
    dialog_open: bool,
    was_bailing: bool,
    /// Per competitor: a line began inside this run.
    began: Vec<bool>,
    player_active: bool,
    /// The competitors each turn holds (pinned) or lets ride.
    pinned: Vec<bool>,
    /// The pro's stand-in line: the run ticks left when it lands, and its score.
    stand_in: Vec<(i32, f32)>,
    /// The pro's own lines while it rides ([`super::rider_lines`]).
    lines: super::rider_lines::RiderLines,
    intro_group: Option<String>,
    /// The challenge's title text id (the leaderboard's header, Mission.GetTitle).
    pub title_id: Option<String>,
    /// PlaySkaterSpeech's speaker: the pro's voice (its characters_marquee record's eSk8Characters).
    pub voice: Option<u32>,
    /// Online.SwitchCamera's competitor (0 = the player).
    watching: usize,
    /// The turn fades (LuaBind_StartEffect 82D5B7B8 -> Fade_Start 82D5BEB0).
    fade: Fade,
    fade_alpha: f32,
    seed: u64,
    last_tick: Option<u64>,
    started: bool,
    ended: bool,
    /// The player's best line this round.
    reel: super::reel::Reel,
    reel_dropped: bool,
    last_board: Option<Vec<(u32, i32, String)>>,
    last_timer: Option<i32>,
}

struct Pro {
    id: u32,
    character: String,
    npc: Option<LivingWorldId>,
    moving: bool,
}

fn one_up(file: &ChallengeFile) -> Option<&OneUp> {
    match &file.row {
        Row::OneUp(o) => Some(o),
        _ => None,
    }
}

/// A row with a pro runs; the others are not run (upstream).
pub fn runs(file: &ChallengeFile) -> bool {
    one_up(file).is_some_and(|o| !o.competitors.is_empty() && !o.starts.is_empty() && !o.waits.is_empty())
}

fn params(o: &OneUp) -> Params {
    Params {
        time_limit: o.time_limit, cumulative: o.cumulative, pro_goes_first: o.pro_goes_first, allow_bail: o.allow_player_bail,
        thresholds: o.thresholds, multipliers: o.multipliers, ..Params::retail(o.competitors.len() + 1)
    }
}

fn display(character: &str) -> String {
    let words: Vec<String> = character
        .split('_')
        .filter(|w| !matches!(*w, "1up" | "race" | "races" | "general" | "contest"))
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect();
    format!("#{}", words.join(" "))
}

/// The row's text for a banner (b1055 section 3: the row fields, else the graph's constant ids): the language id, its
/// comma-separated arguments and whether it goes to the modified slot.
fn banner_text(o: &OneUp, b: &Banner, names: &[String]) -> (String, Option<String>, bool) {
    let row = |k: &str, default: &str| o.central_messages.iter().find(|(n, _)| n == k).map_or_else(|| default.to_owned(), |(_, t)| t.clone());
    let name = |c: usize| names.get(c).map(|n| n.strip_prefix('#').unwrap_or(n).to_owned()).unwrap_or_default();
    let id = |s: &str| s.to_owned();
    match b {
        Banner::IsLeading { leader, score } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_ISLEADING"), Some(format!("{},{score}", name(*leader))), false),
        Banner::Turn { runner: 0, setting: true } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_SETYOURSCORE"), None, true),
        Banner::Turn { runner: 0, setting: false } => (row("CentralMessageHALIDYourTurn", "ID_CHALLENGE_CENTRAL_MESSAGE_YOURTURN"), None, true),
        Banner::Turn { runner, .. } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_OTHERSTURN"), Some(name(*runner)), true),
        Banner::OneUpped { .. } => (row("ModifiedCentralMessageHALIDOneUpped", "ID_CHALLENGE_CENTRAL_MESSAGE_MODIFIED_1UP_ONEUPPED"), None, true),
        Banner::Bailed { runner: 0 } => (row("ModifiedCentralMessageHALIDBailed", "ID_CHALLENGE_CENTRAL_MESSAGE_1UP_BAILED"), None, true),
        Banner::Bailed { runner } => (row("CentralMessageHALIDNameBailed", "ID_CHALLENGE_CENTRALMESSAGE_FREESKATEACTIVITY_BAIL"), Some(name(*runner)), false),
        Banner::ScoreSet { score, first: true, .. } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_SCORESET"), Some(score.to_string()), false),
        Banner::ScoreSet { score, .. } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_NEWSCORESET"), Some(score.to_string()), false),
        Banner::ScoreNotSet => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_SCORENOTSET"), None, false),
        Banner::Eliminated { runner } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_ELIMINATED"), Some(name(*runner)), false),
        Banner::OutForRound { runner: 0 } => (row("CentralMessageHALIDDidNotBeatHighScore", "ID_CHALLENGE_CENTRAL_MESSAGE_1UP_SCOREDLOW"), None, false),
        Banner::OutForRound { runner } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_OTHER_OUTFORROUND"), Some(name(*runner)), false),
        Banner::RoundOver { leader } => (row("CentralMessageHALIDRoundOver", "ID_CHALLENGE_CENTRAL_MESSAGE_1UP_ROUNDOVER"), Some(name(*leader)), false),
        Banner::Wins { winner } => (id("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_WINS"), Some(name(*winner)), false),
    }
}

impl OneUpHost {
    /// `pack`: the row's line set (`paths/ch_<id>.bin`); `characters`: the living world's looks the pro may wear;
    /// `player`: the leaderboard's name for the player; `seed` draws the stand-in.
    pub fn new(file: &ChallengeFile, pack: Option<Vec<u8>>, characters: &[String], player: &str, seed: u64) -> Result<Self, String> {
        let o = one_up(file).filter(|_| runs(file)).ok_or_else(|| format!("{}: a 1-Up without a pro is not run", file.id))?;
        let pro = o.competitors.first().map(|c| Pro {
            id: 1,
            // the row's own character when the living world wears it, else one of its looks
            character: characters.iter().find(|k| **k == c.character).or_else(|| characters.first()).cloned().unwrap_or_else(|| c.character.clone()),
            npc: None,
            moving: false,
        });
        let mut names = vec![format!("#{player}")];
        names.extend(o.competitors.iter().map(|c| display(&c.character)));
        let mut run = OneUpRun::new(params(o));
        let queued = run.start();
        let n = o.competitors.len() + 1;
        let mut host = Self {
            id: file.id.clone(), file: file.clone(), run, pro, pack, names, queued, pending: RaceActions::default(), dialog_open: false,
            was_bailing: false, began: vec![false; n], player_active: false, pinned: vec![true; n], stand_in: Vec::new(), lines: Default::default(), intro_group: None, title_id: None, voice: None, watching: 0, fade: Fade::default(), fade_alpha: 0.0, seed: seed | 1,
            last_tick: None, started: false, ended: false, reel: Default::default(), reel_dropped: false, last_board: None, last_timer: None,
        };
        host.pending.merge = host.pack.clone().filter(|_| host.pro.is_some()).map(|p| (p, true));
        Ok(host)
    }

    /// The row's pro (its living world character key).
    pub fn pro_character(&self) -> Option<&str> {
        self.pro.as_ref().map(|p| p.character.as_str())
    }

    fn row(&self) -> &OneUp {
        one_up(&self.file).expect("a 1-Up row")
    }

    fn draw(&mut self) -> f32 {
        // xorshift: the stand-in's factor 0.75 .. 1.3
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        0.75 + 0.55 * ((self.seed >> 11) as f32 / (1u64 << 53) as f32)
    }

    fn board(&mut self, out: &mut FtlOut) {
        let letters = self.run.letters();
        let key: Vec<(u32, i32, String)> = letters.iter().enumerate().map(|(i, l)| (i as u32, *l as i32, self.names[i].clone())).collect();
        if self.last_board.as_ref() == Some(&key) {
            return;
        }
        let rows = key.iter().map(|(i, l, n)| ScoreRow { id: *i, rank: *i as i32 + 1, score: *l as f32, name: n.clone() }).collect();
        self.last_board = Some(key);
        // LeaderboardHUDInit(Name, ThrowDown, ...): the movie's 1up layout draws each competitor's letters from its int.
        out.board = Some(Some(Board { int: true, layout: Some(ONE_UP_LAYOUT), rows, variant: "ID_COMMON_UNKNOWN".into(), title: self.title_id.clone().unwrap_or_default(), teams: None }));
    }

    fn command(&mut self, c: Command, queue: &mut std::collections::VecDeque<Command>, presenter: &mut Presenter, out: &mut FtlOut, player: [f32; 3]) {
        let _ = player;
        match c {
            Command::Intro => {
                let list = self.row().intro.clone();
                self.intro_group = start_intro(presenter, &self.id, &list, &mut out.log);
                if self.intro_group.is_none() {
                    queue.extend(self.run.handle(Event::IntroFinished));
                }
            }
            // The fade runs its time; its finish answers on a later tick (a FadeOut while held finishes at once).
            Command::FadeOut(seconds) => {
                let msgs = self.fade.start(FadeMode::Out, seconds);
                queue.extend(self.faded(msgs).into_iter().flat_map(|e| self.run.handle(e)).collect::<Vec<_>>());
            }
            Command::FadeIn(seconds) => {
                let msgs = self.fade.start(FadeMode::In, seconds);
                queue.extend(self.faded(msgs).into_iter().flat_map(|e| self.run.handle(e)).collect::<Vec<_>>());
            }
            Command::Pin { competitor, on } => {
                if let Some(p) = self.pinned.get_mut(competitor) {
                    *p = on;
                }
                if competitor > 0 {
                    if let Some(pro) = self.pro.as_mut() {
                        pro.moving = !on;
                    }
                }
            }
            // setup_run FadeOutDelay: the runner to the round's start spot, everyone else to its wait spot.
            Command::Place { runner, rotation } => {
                // Online.SwitchCamera(runner) in the same handler (b1055 setup_run FadeOutDelay).
                self.watching = runner;
                let o = self.row();
                let pick = |spots: &[skate_data::career_rows::Start]| spots.get((rotation.max(1) - 1) % spots.len().max(1)).map(|s| s.matrix);
                let (start, wait) = (pick(&o.starts), pick(&o.waits));
                out.log.push(format!("{} turn: runner {runner} to {:?}, the others to {:?}", self.id, start.map(|m| &m[3][..3] == [0.0; 3]), wait.is_some()));
                if let Some(at) = if runner == 0 { start } else { wait } {
                    out.teleport = Some(at);
                }
                if let Some(pro) = self.pro.as_mut() {
                    if let Some(at) = if runner == 1 { start } else { wait } {
                        match pro.npc {
                            Some(npc) => self.pending.reposition = Some(vec![(pro.id, npc, at)]),
                            None => {
                                self.pending.place = Some(vec![PlaceRacer { id: pro.id, character: pro.character.clone(), slot: at }]);
                                self.pending.scripted_lines = Some(self.pack.as_deref().and_then(|p| {
                                    let tiles = skate_data::aipath::parse_pack(p).ok()?;
                                    let (found, _) = skate_data::aipath::district_paths(&tiles).ok()?;
                                    Some(found.iter().map(|p| p.path.id.0).collect())
                                }));
                            }
                        }
                    }
                    pro.moving = false;
                }
                queue.extend(self.run.handle(Event::Placed));
            }
            Command::Banner(b) => {
                let (text, args, modified) = banner_text(self.row(), &b, &self.names);
                out.log.push(format!("{} banner {b:?}", self.id));
                out.central.push(Central { text, modified, args });
            }
            Command::ShowLeaderboard | Command::Letters(_) => self.board(out),
            // The score display: the runner's best line against the score to beat (upstream's title: the leader's name,
            // else the "set a score" text).
            Command::Dpo { score, target, title } => {
                let title = title.and_then(|c| self.names.get(c).cloned()).unwrap_or_else(|| {
                    self.row().central_messages.iter().find(|(n, _)| n == "CentralMessageHALIDSetScore").map_or_else(|| "ID_1UP_SET_A_SCORE".to_owned(), |(_, t)| t.clone())
                });
                let visible = target.is_some() || score > 0.0 || self.run.state() == State::SetupRun;
                out.dpo = Some(DpoOut { score: score as i32, target: target.map(|t| t as i32), title, visible });
            }
            // PlaySkaterSpeech(NPCSpeechID, event, param) on the pro's voice (upstream). NOT RETAIL YET: the parameter, which
            // picks among an event's clips, is not read: the clip is any of the voice's for the id.
            Command::Speech { event, param } => {
                out.log.push(format!("{} speech {event} ({param}) voice {:?}", self.id, self.voice));
                if let Some(v) = self.voice {
                    out.speech.push((v, event));
                }
            }
            Command::Turn { .. } | Command::StartCountdownHud { .. } | Command::SetSessionMarker | Command::AiDifficulty { .. } => {}
            Command::RunStart { runner, ticks } => {
                out.log.push(format!("{} run: competitor {runner}, {} s", self.id, ticks as f32 / 60.0));
                self.began.iter_mut().for_each(|b| *b = false);
                out.hud.push((skate_core::challenges::film_run::HudComponent::Timer, true));
                self.stand_in.clear();
                self.lines.clear();
                // A pro riding in the world scores its own tricks; the stand-in only for one that is not there.
                if runner > 0 && self.pro.as_ref().is_none_or(|p| p.npc.is_none()) {
                    // the pro's line: the score to beat, or the first threshold when setting the score, times the draw
                    let beat = self.run.round_best();
                    let base = if beat > 0.0 { beat } else { self.row().thresholds[0].max(400.0) };
                    let score = (base * self.draw() * self.run.multiplier()).round();
                    // The pro's lines land one after the other, each a better one (a score that climbs as it rides): the
                    // last is the whole stand-in. A cumulative run adds its lines up, so each is the step.
                    let fractions = [(0.2, 0.3), (0.4, 0.55), (0.6, 0.8), (0.8, 1.0)];
                    let cumulative = self.row().cumulative;
                    let mut before = 0.0;
                    for (at, share) in fractions {
                        let reached = (score * share).round();
                        self.stand_in.push(((ticks as f32 * (1.0 - at)) as i32, if cumulative { reached - before } else { reached }));
                        before = reached;
                    }
                }
            }
            Command::RunStop { runner } => {
                out.log.push(format!("{} run over: competitor {runner} scored {}", self.id, self.run.run_score()));
                out.hud.push((skate_core::challenges::film_run::HudComponent::Timer, false));
                self.stand_in.clear();
            }
            // HUD2.ShowSkateMessage(Name, letters, ...): the letters as a central message.
            Command::ShowLetters { runner, letters } => {
                out.log.push(format!("{} competitor {runner} letters {letters}", self.id));
                let shown: String = SKATE.chars().take(letters as usize).collect();
                out.central.push(Central { text: format!("#{shown}"), modified: false, args: None });
                self.board(out);
            }
            // The player's best line: C.HighlightDefinition over the last 300 frames; a win without one shows the last 180.
            Command::HighlightBestLine | Command::HighlightIfNone => {
                let best = matches!(c, Command::HighlightBestLine);
                let begin = self.reel.now.saturating_sub(if best { 300 } else { 180 });
                if best || self.reel.highlights.list().is_empty() {
                    if let Some(h) = self.row().highlight.as_ref().map(|h| h.definition()) {
                        let kept = self.reel.replace(&h, begin);
                        out.log.push(format!("{} highlight (best line {best}) from {begin} to {}: kept {kept}", self.id, self.reel.now));
                    }
                }
            }
            Command::RemoveAllHighlights => self.reel.highlights.clear(),
            Command::PlayHighlightReel => {
                let next = self.reel.play(&self.id, presenter, true);
                if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) {
                    queue.extend(self.run.handle(Event::ReelComplete));
                }
            }
            Command::Results(rows) => out.log.push(format!("{} results {rows:?}", self.id)),
            Command::EndOptions { won } => {
                out.log.push(format!("{} end won={won}", self.id));
                out.dialog = Some(EndOptions { won, killed: false });
                self.dialog_open = true;
            }
            Command::Complete(c) => {
                out.finished = Some(c);
                presenter.manager.remove_owner(&self.id, &mut presenter.handlers);
                self.ended = true;
                out.board = Some(None);
                if let Some(pro) = self.pro.as_mut() {
                    self.pending.despawn.extend(pro.npc.take());
                }
                self.pending.merge = self.pack.clone().filter(|_| self.pro.is_some()).map(|p| (p, false));
                self.pending.scripted_lines = Some(None);
            }
        }
    }
}

impl FtlLike for OneUpHost {
    fn id(&self) -> &str {
        &self.id
    }

    fn volumes(&self) -> Vec<&skate_data::career_rows::Volume> {
        Vec::new()
    }

    fn log_start(&self, out: &mut FtlOut) {
        let o = self.row();
        out.log.push(format!("{} start: pro {:?} time {} thresholds {:?}", self.id, o.competitors.iter().map(|c| c.character.as_str()).collect::<Vec<_>>(), o.time_limit, o.thresholds));
    }

    fn staging(&self) -> Staging {
        let watch = self.pro.as_ref().filter(|_| self.watching > 0).and_then(|p| p.npc);
        Staging { watch, fade: self.fade_alpha }
    }

    fn player_pinned(&self) -> bool {
        self.pinned.first().copied().unwrap_or(false)
    }

    fn follow_ids(&self) -> &[u32] {
        &[]
    }

    fn leader_ids(&self) -> Vec<(u32, Option<LivingWorldId>)> {
        self.pro.iter().map(|p| (p.id, p.npc)).collect()
    }

    fn leaders_placed(&mut self, spawned: &[(u32, Option<LivingWorldId>)]) {
        for (id, npc) in spawned {
            if let Some(p) = self.pro.as_mut().filter(|p| p.id == *id) {
                p.npc = *npc;
            }
        }
    }

    fn take_actions(&mut self) -> RaceActions {
        std::mem::take(&mut self.pending)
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
        self.clear_fade();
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
        self.clear_fade();
        self.queued.extend(self.run.handle(Event::Abandon));
    }

    fn step(&mut self, facts: &ChallengeFacts, inputs: &RaceInputs, presenter: &mut Presenter, out: &mut FtlOut) {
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
            commands.extend(self.run.handle(Event::ReelComplete));
        }
        let _ = presenter.update(1.0 / 60.0);
        if let Some(group) = self.intro_group.clone() {
            if presenter.take_finished(&group) {
                self.intro_group = None;
                commands.extend(self.run.handle(Event::IntroFinished));
            }
        }
        // The run's score: the runner's clean landed lines (its objective is armed from a sequence begin after the run started:
        // the player's line in progress at the start does not count).
        let running = self.run.state() == State::PerformRun;
        if running && facts.in_sequence && !self.player_active {
            self.began[0] = true;
        }
        self.player_active = facts.in_sequence;
        if running {
            for b in facts.banked.iter().filter(|b| !b.wiped_out) {
                if !std::mem::take(&mut self.began[0]) {
                    out.log.push(format!("{} player line {} began before the run: not counted", self.id, b.score));
                    continue;
                }
                commands.extend(self.run.handle(Event::Sequence { competitor: 0, score: b.score as f32 }));
            }
            let bailing = facts.state_id == 300;
            if bailing && !self.was_bailing {
                commands.extend(self.run.handle(Event::Wipeout { competitor: 0 }));
            }
            self.was_bailing = bailing;
            // the pro's stand-in line lands at its time
            // The pro's lines from its tricks (times the row's skill bias, as upstream's pro lines). A best-line row
            // takes the line as it grows (its score climbs with each trick); a cumulative one adds each ended line.
            let pro = self.pro.as_ref().filter(|p| p.npc.is_some()).map(|p| p.id);
            let c = self.run.runner();
            if let Some(id) = pro.filter(|_| c > 0) {
                let cumulative = self.row().cumulative;
                let bias = self.run.multiplier();
                for t in inputs.tricks.iter().filter(|t| t.rider == id) {
                    self.lines.add(*t, facts.tick);
                    if !cumulative {
                        let score = (self.lines.running(id).map_or(0.0, |l| l.score()) * bias).round();
                        out.log.push(format!("{} pro line so far {score}", self.id));
                        commands.extend(self.run.handle(Event::Sequence { competitor: c, score }));
                    }
                }
                for (_, line) in self.lines.ended(facts.tick) {
                    if cumulative {
                        let score = (line.score() * bias).round();
                        out.log.push(format!("{} pro line {score} ({} tricks)", self.id, line.count));
                        commands.extend(self.run.handle(Event::Sequence { competitor: c, score }));
                    }
                }
            }
            if let Some(left) = self.run.run_ticks() {
                while self.stand_in.first().is_some_and(|(at, _)| left <= *at) && self.run.runner() > 0 {
                    let (_, score) = self.stand_in.remove(0);
                    let c = self.run.runner();
                    out.log.push(format!("{} pro line (stand-in) {score}", self.id));
                    commands.extend(self.run.handle(Event::Sequence { competitor: c, score }));
                }
            }
        } else {
            self.was_bailing = false;
        }
        let faded = self.fade.tick();
        for event in self.faded(faded) {
            commands.extend(self.run.handle(event));
        }
        commands.extend(self.run.tick());
        let player = facts.points[0];
        let mut guard = 0;
        let mut queue: std::collections::VecDeque<Command> = commands.into();
        while let Some(c) = queue.pop_front() {
            guard += 1;
            if guard > 512 {
                break;
            }
            self.command(c, &mut queue, presenter, out, player);
        }
        if !self.started && self.run.state() != State::Intro {
            self.started = true;
        }
        let timer = if self.run.state() == State::PerformRun { self.run.run_ticks() } else { None };
        out.timer_ticks = timer;
        let _ = self.last_timer;
        // the pro's clock: held while pinned, riding on its run
        let ticks = self.last_tick.map_or(0, |t| inputs.world_tick.saturating_sub(t));
        self.last_tick = Some(inputs.world_tick);
        if let Some(pro) = &self.pro {
            if let Some(npc) = pro.npc {
                self.pending.clocks.push(ClockUpdate { npc, held: if pro.moving { 0 } else { ticks }, extra: 0, moving: pro.moving, scale: 1.0 });
            }
        }
    }

    fn result(&self) -> Flow {
        // the standings: the career's result is the run's completion
        if self.run.finished() && self.run.standings().first() == Some(&0) { Flow::Win } else { Flow::Lose }
    }
}

impl OneUpHost {
    /// A fade's messages: the overlay's alpha kept, its finishes as the graph's events.
    fn faded(&mut self, msgs: Vec<FadeMsg>) -> Vec<Event> {
        msgs.into_iter().filter_map(|m| match m {
            FadeMsg::Alpha(a) => {
                self.fade_alpha = a;
                None
            }
            FadeMsg::Finished(FadeMode::Out) => Some(Event::FadeOutDone),
            FadeMsg::Finished(FadeMode::In) => {
                self.fade_alpha = 0.0;
                Some(Event::FadeInDone)
            }
            _ => None,
        }).collect()
    }

    fn clear_fade(&mut self) {
        self.fade = Fade::default();
        self.fade_alpha = 0.0;
    }
}

#[allow(dead_code)]
fn completion_won(c: Completion) -> bool {
    c != Completion::Abandoned
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_data::career_rows::{Competitor, Start, VERSION};

    /// A whole run against the pro, the player never scoring: the turns fade to black and back, the camera follows the
    /// pro on its turns only, and the run reaches its end dialog.
    #[test]
    fn a_run_fades_between_turns_and_watches_the_pro() {
        let spot = |x: f32| Start { locator: String::new(), matrix: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x, 0.0, 0.0, 1.0]] };
        let row = OneUp {
            starts: vec![spot(0.0)], waits: vec![spot(5.0)], competitors: vec![Competitor { character: "pro".into(), kind: 0 }],
            time_limit: 4.0, cumulative: false, pro_goes_first: true, allow_player_bail: true, thresholds: [500.0; 4],
            multipliers: [1.0; 5], central_messages: Vec::new(), intro: Default::default(), highlight: None,
        };
        let file = ChallengeFile { version: VERSION, id: "1up_test".into(), objects: Vec::new(), api: Vec::new(), vars: Vec::new(), globals: Vec::new(), row: Row::OneUp(row) };
        let mut host = OneUpHost::new(&file, None, &[], "me", 7).unwrap();
        let mut presenter = Presenter::default();
        let (mut black, mut watched, mut watched_off, mut ended) = (false, false, false, false);
        let mut scores = Vec::new();
        let pro = LivingWorldId { kind: skate_core::living_world::Kind::Skater, serial: 9 };
        for tick in 0..60 * 120 {
            let mut out = FtlOut::default();
            // The pro lands a trick every second of its runs.
            let pro_running = host.run.state() == State::PerformRun && host.run.runner() > 0 && tick % 60 == 0;
            let tricks = if pro_running { vec![crate::challenges::rider_lines::RiderTrick { rider: 1, points: 100.0, category: 0 }] } else { Vec::new() };
            let facts = ChallengeFacts { tick, ..Default::default() };
            host.step(&facts, &RaceInputs { world_tick: tick, tricks, ..Default::default() }, &mut presenter, &mut out);
            if host.take_actions().place.is_some() {
                host.leaders_placed(&[(1, Some(pro))]);
            }
            scores.extend(out.dpo.as_ref().map(|d| d.score));
            let staging = host.staging();
            black |= staging.fade >= 1.0;
            watched |= staging.watch == Some(pro);
            watched_off |= watched && staging.watch.is_none();
            if out.dialog.is_some() {
                ended = true;
                break;
            }
        }
        assert!(ended, "the run ends");
        let mut climbing: Vec<i32> = scores.iter().copied().filter(|s| *s > 0).collect();
        climbing.dedup();
        assert!(climbing.len() >= 3 && climbing.windows(2).take(2).all(|w| w[1] > w[0]), "the pro's score climbs in steps: {scores:?}");
        assert!(black && watched && watched_off, "black {black}, watched {watched}, back {watched_off}");
    }
}
