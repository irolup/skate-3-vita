//! The career in play (Phase 5 C5): upstream `skate-game/src/career.rs` (PR #68 at `06f27a5c`) without Bevy, for the
//! Vita's main thread and the PC tools. It loads `career.pak`'s progression (graphs, challenge rewards and reward texts
//! kept packed: C3 / C5 memory), the saved career, takes challenge results and discoveries as [`CareerMessage`]s (from
//! the sim thread's challenge hosts, or `dev-start`), runs the PR's `Career` (pay order, actions, graphs) and gives the
//! game what changed: the save text, the crossbar facts, the Skate Profile page and the challenge gate.
//!
//! Where it differs from upstream (all owner-agreed in `docs/phase5-plan.md` C5):
//! - the unlock store is ours (`skate_core::unlocks`, the CAC depends on it): rewards are granted there; the PR's
//!   `Career::unlocks` keeps only the reward summary lists;
//! - board sales and cash are our `TeamBrand` (saved in `progression.json`, cash earnings write career stats row 62):
//!   the career's `Counters` are a view of it, read before and written back after every career change;
//! - the starting actions arm in retail's order, ascending vault key hash (827CEA60 over 828DA0D8, checked 21 Nov
//!   2026), not by name: `starting_action` first, then the DLC ones;
//! - the save also keeps the graph runner (running graph, its state and the queue): retail's evaluator record could
//!   not be shown to hold it, and the plan's rule then is to keep the queue;
//! - the "all challenges open" switch is for the test scripts (the player's setting was removed, owner 24 Dec), and is not
//!   the unlock store's unlock-all.
//!
//! Presentation the Vita does not have yet (Skate 101 cards, yes / no popups, career photos, reward screens) is
//! answered at once and logged NOT RETAIL YET, as upstream without its movies.
use skate_core::career::graph::{Event, EventMode, GraphSource, Request, Running};
use skate_core::career::presentation::{Out, Presentation};
use skate_core::career::{achievements::Achievements, Career, Counters, Effect};
use skate_core::career_stats::CareerStats;
use skate_core::challenges::Completion;
use skate_core::offline_profile::ProfileData;
use skate_core::team_brand::TeamBrand;
use skate_core::unlocks::{UnlockKind, UnlockStore};
use skate_data::career_pack::{self, CareerTables, PackedProgression};
use skate_data::career_save::{AchievementsFile, CareerFile, ChallengeEntry};
use skate_data::progression::Loaded;
use std::collections::BTreeSet;

/// The challenge entry's key of a race's best time (seconds).
pub const BEST_TIME_KEY: &str = "best_time";

/// What the sim thread sends the career (upstream's `ChallengeResult` / `ChallengeDiscovered` messages, plus Extras'
/// challenge grants).
#[derive(Clone, Debug, PartialEq)]
pub enum CareerMessage {
    /// A challenge run ended. `reactivate`: CompleteChallenge's re-activate flag (research b918): own the spot true,
    /// tutorials their Persistent field, the other families false.
    Result { challenge: String, completion: Completion, reactivate: bool },
    /// The player discovered a challenge: retail activates it (8255BD38, research b910).
    Discovered { challenge: String },
    /// An Extras code's `challenge` grant (retail hands it to the progression manager, vt+0x14 = Activate).
    Activate { challenge: String },
    /// A run's new high score (own the spot's personal best; kept in the save, Phase 5 C7).
    HighScore { challenge: String, points: i32 },
    /// A race's new best time in seconds (Phase 5 C9; kept in the challenge's entry).
    BestTime { challenge: String, seconds: f32 },
    /// The own the spot intro was shown (retail MarkIntroSeen: the challenge's discovery status 2).
    IntroSeen { challenge: String },
}

/// What the reward screens show and report, between the career and the menu stage (upstream `RewardScreens`): the
/// career fills `view` and `open`; the stage shows the movies and sets `accepted` on A and `available` when it has them.
#[derive(Clone, Debug, Default)]
pub struct RewardScreens {
    pub view: skate_core::career::presentation::SummaryView,
    pub generation: u64,
    /// The screen the stage shows (screen, card index).
    pub open: Option<(skate_core::career::presentation::Screen, u32)>,
    pub accepted: bool,
    /// The stage has every reward movie; without it each screen is accepted the frame it opens.
    pub available: bool,
    /// The teammate card's: the joined teammate's number, the team's name and its logo (a row key).
    pub teammate: usize,
    pub team_name: String,
    pub team_logo: Option<String>,
    /// The teammate card (8264FB90): the first row picked asks for the teammate's name. The stage sets `ask_name`; the
    /// game opens the keyboard and sets `name_answer` (false: cancelled, the pick is dropped).
    pub ask_name: bool,
    pub name_answer: Option<bool>,
    /// The teammate whose card already has a name (kept while the preset list or the customisation is over it).
    pub card_named: Option<usize>,
    /// The card's row waiting on the name.
    pub card_pick: Option<i32>,
    /// The card's Create row: the game opens the customisation on this teammate's slot (8264FC70).
    pub create: Option<usize>,
}

/// The game state the career changes besides its own.
pub struct World<'a> {
    pub unlocks: &'a mut UnlockStore,
    pub brand: &'a mut TeamBrand,
    pub stats: &'a mut CareerStats,
}

/// The save's key for the graph runner (kept in the career file's open part; upstream does not save it).
const RUNNER_KEY: &str = "vita_runner";
/// Our save key: a graph has allowed discovery (retail keeps it in its discovery manager).
const DISCOVERY_KEY: &str = "allow_discovery";

/// What a graph asks of the game that the host cannot do itself (C11b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameRequest {
    /// AutoSignUp: start the challenge (with `teleport`, TeleportToChallenge came first: go to its sign-up spot).
    SignUp { id: String, teleport: bool },
    /// Teleport to a named locator of a district.
    Teleport { locator: String, district: String },
    /// ShowYesNo: ask (Yes, No), then call [`CareerHost::answer`].
    Ask { title: String, description: String },
}

/// A presentation event the game plays for the graphs (upstream only logs them), one at a time and in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Show {
    /// NIS: a cutscene.
    Scene(String),
    /// TeleportLocalPlayer: the player goes to a named locator of a district.
    Teleport { locator: String, district: String },
    /// FMV: a movie. NOT RETAIL YET: the packs hold none of the career's; the game passes over it.
    Movie(String),
}

/// What waits in the queue of shows: the host does the last two itself when their turn comes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Queued {
    Show(Show),
    Achievement(String),
    /// The end of an Execute group: its graph moves on (827D1420).
    GroupEnd,
}

pub struct CareerHost {
    pub career: Career,
    /// The progression without its packed parts (graphs, challenge rewards, reward texts are in `packed`).
    data: Loaded,
    packed: PackedProgression,
    pub tables: CareerTables,
    /// The milestones and their thresholds, sorted (computed once: upstream re-walks every action's parents per call).
    milestones: Vec<(String, u64)>,
    pub file: CareerFile,
    pub achievements: Achievements,
    achievements_file: AchievementsFile,
    /// Every challenge open, for the `dev-start` scripts (off: the career opens them).
    pub all_open: bool,
    /// The game plays Execute groups itself and calls [`Self::execute_finished`] (C6 / C8); false: they play at once.
    pub hold_execute: bool,
    /// The game plays the presentation events ([`Self::next_show`], [`Self::show_done`]); false: they are logged only.
    pub plays_shows: bool,
    shows: std::collections::VecDeque<Queued>,
    presentation: Presentation,
    /// The Execute group the running graph waits for (events), and the deferred groups released to play.
    execute: Option<Vec<Event>>,
    executing: bool,
    release: Vec<Vec<Event>>,
    /// Graph discovery statuses (Discovery.SetDiscoveryStatus) for the challenge records (C7 applies them).
    pub discovery: Vec<(String, String)>,
    /// Phase 5 C11b: what the graphs ask of the game (sign-ups, teleports, a question), for the game to take.
    pub game_requests: Vec<GameRequest>,
    /// true (the default; headless runs): a yes / no question is answered "yes" at once. The Vita sets false and
    /// answers it with [`Self::answer`].
    pub prompts_at_once: bool,
    dirty: bool,
    achievements_dirty: bool,
    facts: Option<[f64; 6]>,
    /// Bumped when anything a screen shows changed.
    pub generation: u64,
    /// Log lines for the game to print (`CAREER ...`).
    pub log: Vec<String>,
}

fn completion_text(c: Completion) -> Option<&'static str> {
    match c {
        Completion::Owned => Some("owned"),
        Completion::Killed => Some("killed"),
        Completion::Abandoned => None,
    }
}

fn completion_of(text: Option<&str>) -> Option<Completion> {
    match text {
        Some("owned") => Some(Completion::Owned),
        Some("killed") => Some(Completion::Killed),
        _ => None,
    }
}

fn counters_of(b: &TeamBrand) -> Counters {
    Counters {
        sales_owned: u64::from(b.sales[0]),
        sales_killed: u64::from(b.sales[1]),
        sales_bonus: u64::from(b.sales[2]),
        sales_set: u64::from(b.sales[3]),
        money: u64::from(b.cash),
        money_earned: u64::from(b.cash_earned),
    }
}

fn clamp(v: u64) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// The milestones of `data`, sorted by threshold (upstream `milestones::milestones`).
fn milestone_list(data: &skate_core::career::Progression) -> Vec<(String, u64)> {
    skate_core::career::milestones::milestones(data)
}

impl CareerHost {
    /// The career from `career.pak`'s `progression.bin` and `tables.bin`, the saved career (None or unreadable: a new
    /// one, the first challenge pending) and the achievements file; then the load replay and the start.
    pub fn load(progression: &[u8], tables: &[u8], saved: Option<&str>, achievements: Option<&str>, team_name: &str,
                w: &mut World) -> Result<Self, String> {
        let (data, packed) = career_pack::decode_progression_packed(progression)?;
        let tables = CareerTables::decode(tables)?;
        let milestones = milestone_list(&data.progression);
        let mut log = Vec::new();
        let existing = saved.and_then(|t| match CareerFile::parse(t) {
            Ok(f) => Some(f),
            Err(e) => {
                log.push(format!("CAREER save unreadable, a new career starts ({e})"));
                None
            }
        });
        let new_career = existing.is_none();
        let mut file = existing.unwrap_or_default();
        if new_career {
            // The profile reset sets "new career pending" (825009F0, research b976).
            file.boot.pending = true;
        }
        let achievements_file = achievements.and_then(|t| AchievementsFile::parse(t).ok()).unwrap_or_default();
        let mut host = Self {
            career: Career::default(),
            data,
            packed,
            tables,
            milestones,
            file,
            achievements: Achievements { granted: achievements_file.granted.clone() },
            achievements_file,
            all_open: false,
            hold_execute: false,
            presentation: Presentation::default(),
            execute: None,
            executing: false,
            release: Vec::new(),
            plays_shows: false,
            shows: Default::default(),
            discovery: Vec::new(),
            game_requests: Vec::new(),
            prompts_at_once: true,
            dirty: true,
            achievements_dirty: false,
            facts: None,
            generation: 0,
            log,
        };
        host.career.unlocks.unlock_all = false;
        host.adopt(team_name);
        host.drop_unknown();
        let tiers = host.tables.tiers.clone();
        host.career.team.apply_defaults(&tiers);
        host.log.push(format!("CAREER loaded board_sales={} armed={} fired={} new={new_career} graphs={} resident_packed={} KiB",
            w.brand.board_sales(), host.career.tracker.armed.len(), host.career.tracker.fired.len(), host.packed.graphs.len(),
            host.packed.heap_bytes() / 1024));
        // The load replay (827CE7B0): milestone achievements whose board sales are already reached.
        let sales = w.brand.board_sales();
        for (name, threshold) in skate_core::career::achievements::load_replay(&host.data.progression, &host.packed.graphs) {
            if sales >= threshold {
                host.grant_achievement(&name);
            }
        }
        host.start(w);
        host.resume(w);
        Ok(host)
    }

    /// The saved file into the career (counters and unlocks are not taken: they are the game's, in `progression.json`).
    fn adopt(&mut self, team_name: &str) {
        let f = &self.file;
        let c = &mut self.career;
        c.status = f.challenges.iter().filter_map(|(id, e)| completion_of(e.completion.as_deref()).map(|x| (id.clone(), x))).collect();
        c.tracker.armed = f.actions.armed.clone();
        c.tracker.fired = f.actions.fired.clone();
        c.runner.flags = f.flags.clone();
        c.pending.milestones = f.rewards.milestones_pending;
        c.pending.teammates = f.rewards.teammates_pending;
        c.team.logo = f.team.logo.clone();
        for (i, t) in c.team.teammates.iter_mut().enumerate() {
            match f.team.teammates.get(i) {
                Some(saved) => (t.joined, t.name) = (saved.joined, skate_core::career::team::clip_name(&saved.name)),
                None => t.joined = f.team.members.get(i + 1).copied().unwrap_or(false),
            }
        }
        c.team.tiers = f.team.tiers.iter().cloned().collect();
        c.active = f.active.iter().cloned().collect();
        // The team's name is the game's (progression.json, the team screen edits it); without one, the save's.
        if let Some(name) = Some(team_name).filter(|n| !n.is_empty()).or(f.team.name.as_deref()) {
            c.team.name = skate_core::career::team::clip_name(name);
        }
        if let Some(r) = f.extra.get(RUNNER_KEY) {
            let s = |v: &serde_json::Value| v.as_str().map(str::to_owned);
            c.runner.queue = r["queue"].as_array().into_iter().flatten().filter_map(s).collect();
            c.runner.next_request = r["next_request"].as_u64().unwrap_or(0) as u32;
            let run = &r["running"];
            if let (Some(graph), Some(state)) = (s(&run["graph"]), s(&run["state"])) {
                c.runner.running = Some(Running { graph, state, picked: s(&run["picked"]), waiting: s(&run["waiting"]),
                    request: run["request"].as_u64().map(|v| v as u32) });
            }
        }
    }

    /// The career back into the file (other keys of the file stay). The counters are written as a copy of the team
    /// brand for reading; loading never takes them.
    fn capture(&mut self, brand: &TeamBrand) {
        let c = &self.career;
        let f = &mut self.file;
        let k = counters_of(brand);
        (f.counters.sales_owned, f.counters.sales_killed, f.counters.sales_bonus, f.counters.sales_set) =
            (k.sales_owned, k.sales_killed, k.sales_bonus, k.sales_set);
        (f.counters.money, f.counters.money_earned) = (k.money, k.money_earned);
        for (id, completion) in &c.status {
            let entry = f.challenges.entry(id.clone()).or_insert_with(ChallengeEntry::default);
            entry.completion = completion_text(*completion).map(str::to_owned);
        }
        f.actions.armed = c.tracker.armed.clone();
        f.actions.fired = c.tracker.fired.clone();
        f.flags = c.runner.flags.clone();
        f.rewards.milestones_pending = c.pending.milestones;
        f.rewards.teammates_pending = c.pending.teammates;
        f.team.name = Some(c.team.name.clone());
        f.team.logo = c.team.logo.clone();
        f.team.teammates.resize_with(c.team.teammates.len(), Default::default);
        for (saved, t) in f.team.teammates.iter_mut().zip(&c.team.teammates) {
            (saved.joined, saved.name) = (t.joined, t.name.clone());
        }
        f.team.members = c.team.members();
        f.team.tiers = c.team.tiers.iter().cloned().collect();
        f.unlocks.clear();
        f.active = c.active.iter().cloned().collect();
        let run = c.runner.running.as_ref().map(|r| serde_json::json!({"graph": r.graph, "state": r.state, "picked": r.picked,
            "waiting": r.waiting, "request": r.request}));
        f.extra.insert(RUNNER_KEY.into(), serde_json::json!({"running": run, "queue": c.runner.queue, "next_request": c.runner.next_request}));
    }

    /// Save entries that point at ids the data does not have (a DLC removed from the card) are removed.
    fn drop_unknown(&mut self) {
        let c = &mut self.career;
        let actions = &self.data.progression.actions;
        let graphs = &self.packed.graphs;
        let mut dropped: Vec<String> = c.tracker.armed.iter().chain(&c.tracker.fired).filter(|a| !actions.contains_key(*a)).cloned().collect();
        c.tracker.armed.retain(|a| actions.contains_key(a));
        c.tracker.fired.retain(|a| actions.contains_key(a));
        dropped.extend(c.runner.queue.iter().filter(|g| !graphs.contains(g)).cloned());
        c.runner.queue.retain(|g| graphs.contains(g));
        if c.runner.running.as_ref().is_some_and(|r| !graphs.contains(&r.graph)) {
            dropped.extend(c.runner.running.take().map(|r| r.graph));
        }
        if !self.tables.tiers.is_empty() {
            dropped.extend(c.team.tiers.iter().filter(|t| !self.tables.tiers.contains_key(*t)).cloned());
            c.team.tiers.retain(|t| self.tables.tiers.contains_key(t));
        }
        if !dropped.is_empty() {
            self.log.push(format!("CAREER dropped unknown save entries {dropped:?}"));
        }
    }

    /// Runs a career change against the game state: the counters are read from the team brand first and written back
    /// after (cash earned through `TeamBrand::earn`, so career stats row 62 follows).
    fn with_counters<T>(&mut self, w: &mut World, f: impl FnOnce(&mut Self) -> T) -> T {
        self.career.counters = counters_of(w.brand);
        let before = self.career.counters;
        let out = f(self);
        let after = self.career.counters;
        let earned = after.money_earned.saturating_sub(before.money_earned);
        if earned > 0 {
            w.brand.earn(clamp(earned), w.stats);
        }
        w.brand.sales = [clamp(after.sales_owned), clamp(after.sales_killed), clamp(after.sales_bonus), clamp(after.sales_set)];
        out
    }

    /// The new or loaded career's start (827CEA60): the auto-start actions not fired yet, armed in ascending vault key
    /// hash order; rows another row inherits from are not actions (828DA0D8 leaves them out).
    fn start(&mut self, w: &mut World) {
        let actions = &self.data.progression.actions;
        let parents: BTreeSet<&str> = actions.values().filter_map(|a| a.parent.as_deref()).collect();
        let mut auto: Vec<String> = actions.iter()
            .filter(|(id, a)| a.record_fired && !parents.contains(id.as_str()) && !self.career.tracker.fired.contains(id))
            .map(|(id, _)| id.clone()).collect();
        auto.sort_by_key(|id| skate_data::attrib_hash::numeric_key(id));
        if !auto.is_empty() {
            self.log.push(format!("CAREER start: arming {auto:?}"));
        }
        let effects: Vec<Effect> = self.with_counters(w, |h| auto.iter().flat_map(|id| h.career.arm(id, &h.data.progression)).collect());
        self.apply_effects(w, effects);
    }

    /// A graph saved while it waited for an Execute group goes on as if the group had finished (the group does not
    /// replay: retail keeps no record of it either way).
    fn resume(&mut self, w: &mut World) {
        let Some(run) = self.career.runner.running.as_ref() else { return };
        self.log.push(format!("CAREER resumed graph {} in state {} (waiting {:?})", run.graph, run.state, run.waiting));
        if run.waiting.is_some() {
            let requests = self.with_counters(w, |h| h.career.events_finished(&h.data.progression, &h.packed.graphs));
            self.settle_all(w, requests);
        }
    }

    /// One message from the sim thread.
    pub fn message(&mut self, w: &mut World, m: CareerMessage) {
        match m.clone() {
            CareerMessage::BestTime { challenge, seconds } => {
                let entry = self.file.challenges.entry(challenge).or_default();
                let current = entry.extra.get(BEST_TIME_KEY).and_then(serde_json::Value::as_f64);
                if current.is_none_or(|c| f64::from(seconds) < c) {
                    entry.extra.insert(BEST_TIME_KEY.into(), serde_json::json!(seconds));
                    self.changed();
                }
            }
            CareerMessage::HighScore { challenge, points } => {
                let entry = self.file.challenges.entry(challenge).or_default();
                if points > entry.high_score {
                    entry.high_score = points;
                    self.changed();
                }
            }
            CareerMessage::IntroSeen { challenge } => {
                let entry = self.file.challenges.entry(challenge).or_default();
                if entry.discovery < 2 {
                    entry.discovery = 2;
                    self.changed();
                }
            }
            CareerMessage::Discovered { challenge } | CareerMessage::Activate { challenge } => {
                if matches!(m, CareerMessage::Discovered { .. }) {
                    let entry = self.file.challenges.entry(challenge.clone()).or_default();
                    if entry.discovery == 0 {
                        entry.discovery = 1;
                        self.changed();
                    }
                }
                if self.career.activate(&challenge) {
                    self.log.push(format!("CAREER activated {challenge}"));
                    self.changed();
                }
            }
            CareerMessage::Result { challenge, completion, reactivate } => self.result(w, &challenge, completion, reactivate),
        }
    }

    /// A challenge result through the PR's pay order; the challenge's reward row is decoded for the call only.
    pub fn result(&mut self, w: &mut World, challenge: &str, completion: Completion, reactivate: bool) {
        if let Some(r) = self.packed.challenge_rewards.decode(challenge) {
            self.data.progression.challenge_rewards.insert(challenge.to_owned(), r);
        }
        let effects = self.with_counters(w, |h| h.career.challenge_result(challenge, completion, &h.data.progression));
        self.data.progression.challenge_rewards.clear();
        self.career.settle_active(challenge, completion, reactivate);
        self.presentation.result(completion != Completion::Abandoned, false);
        self.log.push(format!("CAREER result {challenge} {completion:?}"));
        self.apply_effects(w, effects);
        self.changed();
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.generation += 1;
    }

    /// Logs career effects, grants the paid rewards, starts the fired actions' graphs and settles their requests.
    fn apply_effects(&mut self, w: &mut World, effects: Vec<Effect>) {
        for e in &effects {
            self.log.push(format!("CAREER {e:?}"));
            if let Effect::Paid { rewards, .. } = e {
                for reward in rewards {
                    self.grant_reward(w, reward, false);
                }
            }
        }
        let requests = self.with_counters(w, |h| h.career.drive(effects, &h.data.progression, &h.packed.graphs));
        self.settle_all(w, requests);
        self.log.push(format!("CAREER board_sales={} cash={}", w.brand.board_sales(), w.brand.cash));
    }

    /// A progression reward row into our unlock store and the reward summary list; a reward with no row is logged.
    fn grant_reward(&mut self, w: &mut World, reward: &str, big: bool) {
        // A reference with no record (the null key 80 challenges carry) is skipped before it reaches the summary: the
        // payout (827CDDD8) grants a reward only when its record resolves (read 22 Dec), as upstream's grant_reward.
        let Some((kind, name)) = self.data.rewards.get(reward) else {
            self.log.push(format!("CAREER reward {reward} has no reward row"));
            return;
        };
        let list = if big { &mut self.career.unlocks.summary_big } else { &mut self.career.unlocks.summary_other };
        list.push(reward.to_owned());
        if name.is_empty() {
            return; // a card with nothing to unlock (milestone, photo cards): only the summary lists it
        }
        match UnlockKind::from_index(*kind) {
            Some(k) => {
                if w.unlocks.grant(k, name) {
                    self.log.push(format!("CAREER unlock {} {name} (reward {reward}, big={big})", k.name()));
                }
            }
            None => self.log.push(format!("CAREER reward {reward}: unlock kind {kind} unknown")),
        }
    }

    fn grant_achievement(&mut self, name: &str) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if self.achievements.grant(name, self.tables.achievements.get(name), now) {
            self.log.push(format!("CAREER achievement {name}"));
            self.achievements_file.granted = self.achievements.granted.clone();
            self.achievements_dirty = true;
        }
    }

    /// Upstream `settle`: logs the requests, answers the presentation ones at once, queues presentation events, and
    /// repeats until nothing waits.
    fn settle(&mut self, w: &mut World, mut requests: Vec<Request>) {
        let mut guard = 0;
        while !requests.is_empty() && guard < 256 {
            guard += 1;
            let mut next = Vec::new();
            for r in requests {
                match &r {
                    Request::UnlockReward { reward, big } => self.grant_reward(w, reward, *big),
                    Request::GrantAchievement(name) => self.grant_achievement(name),
                    Request::SetDiscovery { challenge, status } => {
                        // Phase 5 C11c, as upstream: Discovered = 1, Undiscovered / NotDiscovered = 0 (a record the
                        // director reads on the next records build); an unknown status is logged and skipped.
                        match status.as_str() {
                            "Discovered" | "Undiscovered" | "NotDiscovered" => {
                                let value = u32::from(status == "Discovered");
                                self.file.challenges.entry(challenge.clone()).or_default().discovery = value;
                                self.changed();
                            }
                            other => self.log.push(format!("CAREER unknown discovery status {other} for {challenge}")),
                        }
                        self.discovery.push((challenge.clone(), status.clone()));
                    }
                    Request::AllowDiscovery => {
                        self.file.extra.insert(DISCOVERY_KEY.into(), true.into());
                        self.changed();
                    }
                    Request::TeleportToChallenge(id) if !id.is_empty() => {
                        self.game_requests.push(GameRequest::SignUp { id: id.clone(), teleport: true });
                    }
                    Request::AutoSignUp(id) if !id.is_empty() => {
                        // After TeleportToChallenge for the same challenge it is the same request.
                        if !matches!(self.game_requests.last(), Some(GameRequest::SignUp { id: last, .. }) if last == id) {
                            self.game_requests.push(GameRequest::SignUp { id: id.clone(), teleport: false });
                        }
                    }
                    Request::Teleport { locator, district } => {
                        self.game_requests.push(GameRequest::Teleport { locator: locator.clone(), district: district.clone() });
                    }
                    Request::ShowYesNo { title, description } if !self.prompts_at_once => {
                        self.game_requests.push(GameRequest::Ask { title: title.clone(), description: description.clone() });
                    }
                    Request::Events { graph, state, mode, .. } => {
                        let events = self.packed.graphs.graph(graph).and_then(|g| g.states.get(state).map(|s| s.events.clone())).unwrap_or_default();
                        match mode {
                            // 827D1480 builds no group for a state without events (the graph already moved on).
                            EventMode::Execute if !events.is_empty() => self.execute = Some(events),
                            EventMode::Defer => self.career.deferred.extend(events),
                            _ => {}
                        }
                    }
                    _ => {}
                }
                let reply = match &r {
                    Request::Show101 { .. } => Some(("hudcomplete", None)),
                    Request::ShowYesNo { .. } if self.prompts_at_once => Some(("hudyes", None)),
                    Request::LoadCareerPhoto { request, .. } => Some(("challengeteambrandimagecomplete", Some(*request))),
                    _ => None,
                };
                self.log.push(format!("CAREER {r:?}{}", if reply.is_some() { " NOT RETAIL YET: answered at once" } else { "" }));
                if let Some((message, request)) = reply {
                    next.extend(self.with_counters(w, |h| h.career.deliver(message, request, &h.data.progression, &h.packed.graphs)));
                }
            }
            next.extend(self.with_counters(w, |h| h.career.update(&h.data.progression, &h.packed.graphs)));
            requests = next;
        }
    }

    /// The graphs' requests of the game since the last call. None while presentation events are still to play: the
    /// challenge a graph signs up for comes after its scene and its trip (`ftl_univ_03`: Reda leaves, the park, then
    /// `film_univ_09`).
    pub fn take_game_requests(&mut self) -> Vec<GameRequest> {
        if self.shows_ahead() {
            return Vec::new();
        }
        std::mem::take(&mut self.game_requests)
    }

    /// Presentation events are queued, or wait behind the reward cards.
    fn shows_ahead(&self) -> bool {
        use skate_core::career::presentation::Phase;
        self.plays_shows && (!self.shows.is_empty() || self.executing || (self.presentation.phase != Phase::Idle && !self.career.deferred.is_empty()))
    }

    /// The event the game plays now (the same one until [`Self::show_done`]).
    pub fn next_show(&self) -> Option<&Show> {
        match self.shows.front() {
            Some(Queued::Show(show)) => Some(show),
            _ => None,
        }
    }

    /// The game played the event [`Self::next_show`] gave.
    pub fn show_done(&mut self, w: &mut World) {
        if self.next_show().is_some() {
            self.shows.pop_front();
        }
        self.settle_shows(w);
        self.changed();
    }

    /// What needs no playing at the front of the queue: achievements, and a group's end.
    fn settle_shows(&mut self, w: &mut World) {
        loop {
            match self.shows.front() {
                None | Some(Queued::Show(_)) => return,
                Some(Queued::Achievement(name)) => {
                    let name = name.clone();
                    self.shows.pop_front();
                    self.grant_achievement(&name);
                }
                Some(Queued::GroupEnd) => {
                    self.shows.pop_front();
                    self.execute_finished(w);
                }
            }
        }
    }

    /// The player's answer to a [`GameRequest::Ask`]: the graph's `hudyes` / `hudno` message.
    pub fn answer(&mut self, w: &mut World, yes: bool) {
        let message = if yes { "hudyes" } else { "hudno" };
        self.log.push(format!("CAREER answer {message}"));
        let requests = self.with_counters(w, |h| h.career.deliver(message, None, &h.data.progression, &h.packed.graphs));
        self.settle_all(w, requests);
        self.changed();
    }

    /// `settle`, then the presentation groups it queued.
    fn settle_all(&mut self, w: &mut World, requests: Vec<Request>) {
        self.settle(w, requests);
        self.run_presentation(w);
    }

    /// Execute and released deferred groups: played at once (GrantAchievement grants; the rest are logged), unless
    /// the game holds Execute groups ([`Self::hold_execute`]).
    fn run_presentation(&mut self, w: &mut World) {
        for _ in 0..8 {
            for events in std::mem::take(&mut self.release) {
                self.play(events);
            }
            self.settle_shows(w);
            if self.executing {
                return;
            }
            let Some(events) = self.execute.take() else { return };
            if self.hold_execute {
                self.log.push(format!("CAREER execute group of {} events (held)", events.len()));
                self.executing = true;
                return;
            }
            self.play(events);
            if !self.shows.is_empty() {
                self.shows.push_back(Queued::GroupEnd);
                self.executing = true;
                return;
            }
            let requests = self.with_counters(w, |h| h.career.events_finished(&h.data.progression, &h.packed.graphs));
            self.settle(w, requests);
        }
    }

    /// The game finished playing the held Execute group: the graph moves on.
    pub fn execute_finished(&mut self, w: &mut World) {
        if !std::mem::take(&mut self.executing) {
            return;
        }
        let requests = self.with_counters(w, |h| h.career.events_finished(&h.data.progression, &h.packed.graphs));
        self.settle_all(w, requests);
        self.changed();
    }

    fn play(&mut self, events: Vec<Event>) {
        for e in events {
            let show = match (e.kind.as_str(), &e.args) {
                _ if !self.plays_shows => None,
                ("NIS", [Some(name), _]) => Some(Show::Scene(name.clone())),
                ("FMV", [Some(name), _]) => Some(Show::Movie(name.clone())),
                ("TeleportLocalPlayer", [Some(locator), Some(district)]) => Some(Show::Teleport { locator: locator.clone(), district: district.clone() }),
                _ => None,
            };
            if let Some(show) = show {
                self.log.push(format!("CAREER event {show:?} queued"));
                self.shows.push_back(Queued::Show(show));
                continue;
            }
            match (e.kind.as_str(), &e.args[0]) {
                // In its turn: after the scene before it.
                ("GrantAchievement", Some(name)) if !self.shows.is_empty() => self.shows.push_back(Queued::Achievement(name.clone())),
                ("GrantAchievement", Some(name)) => self.grant_achievement(name),
                _ => self.log.push(format!("CAREER event {} {:?} NOT RETAIL YET", e.kind, e.args)),
            }
        }
    }

    /// Per frame (cheap when nothing happens): queued graphs start, and the reward presentation, with no reward screens
    /// on the Vita yet (C6), accepts each screen at once so its lists clear and deferred events release.
    /// `runner_idle`: no challenge runs.
    pub fn update(&mut self, w: &mut World, runner_idle: bool, screens: &mut RewardScreens) {
        let requests = self.with_counters(w, |h| h.career.update(&h.data.progression, &h.packed.graphs));
        if !requests.is_empty() {
            self.settle_all(w, requests);
            self.changed();
        }
        // The summary opens when the challenge's graph has finished (research b893): after its Execute groups.
        if self.present(runner_idle && !self.executing, screens) {
            self.run_presentation(w);
            self.changed();
        }
    }

    /// skate_vita: a passed result waits for its reward summary (the screens' movies must be loaded to show it).
    pub fn summary_waiting(&self) -> bool {
        self.presentation.phase == skate_core::career::presentation::Phase::Waiting
    }

    /// What the summary and milestone screens show for the rewards earned so far (upstream `summary_view`): the reward
    /// rows by tab, the milestone cards, the totals and the milestone thresholds around the board sales.
    fn summary_view(&self) -> skate_core::career::presentation::SummaryView {
        use skate_core::career::presentation::{Card, SummaryView, Tab};
        let c = &self.career;
        let tabs: Vec<Tab> = self.tables.reward_tabs.iter()
            .map(|t| Tab { id: t.key.clone(), title: t.title.clone(), list: t.list, kinds: t.kinds.clone() }).collect();
        let card = |r: &str| self.packed.reward_text.decode(r)
            .map(|t| Card { title: t.title, image: t.image, description: t.description })
            .unwrap_or_else(|| Card { title: r.to_owned(), ..Default::default() });
        let mut view = SummaryView::build(&tabs, &c.unlocks.summary_other, &c.unlocks.summary_big,
            |r| self.data.rewards.get(r).map(|(kind, _)| *kind), card);
        view.totals = c.summary;
        view.total_cash = c.counters.money;
        view.total_sales = c.counters.board_sales();
        (view.prev_milestone, view.next_milestone) = self.summary_milestones();
        // The summary's bar divides by next minus previous: past the last milestone (next 0) it computes a negative
        // width, its animation never ends and the screen cannot close (found with the stage test). NOT RETAIL: what
        // retail's movie shows there is not decoded; the bar shows full.
        if view.next_milestone <= view.prev_milestone {
            (view.prev_milestone, view.next_milestone) = (view.prev_milestone.min(view.total_sales as f64), (view.total_sales as f64).max(1.0));
        }
        view
    }

    /// FERewardSummary's previous and next board sales milestones (825B1570 / 825B1540 -> 827CD8D0 / 827CD9A0): the
    /// thresholds around retail's milestone index 827CD728, which is 0 while the Thrasher cover challenge (hash of
    /// `photo_univ_05`, the second crossbar gate) has no status, else milestones - pending - still armed. Unlike the
    /// crossbar's GetProgressionData it has no -2 / -1 states: before the cover the bar runs from 0 to milestone 1.
    fn summary_milestones(&self) -> (f64, f64) {
        let c = &self.career;
        let list = &self.milestones;
        let cover = self.data.progression.config.crossbar_gates.get(1);
        let idx = if cover.is_some_and(|g| !c.status.contains_key(g)) {
            0
        } else {
            let armed = list.iter().filter(|(id, _)| c.tracker.armed.contains(id)).count() as i64;
            list.len() as i64 - i64::from(c.pending.milestones) - armed
        };
        let at = |i: i64| usize::try_from(i).ok().and_then(|i| list.get(i)).map_or(0, |m| m.1);
        (at(idx - 1) as f64, at(idx) as f64)
    }

    /// The reward presentation: the stage shows each screen and reports A (`screens`). Without its movies
    /// (`screens.available` false) each screen is accepted the frame it opens, as upstream without them.
    fn present(&mut self, runner_idle: bool, screens: &mut RewardScreens) -> bool {
        let u = &self.career.unlocks;
        let summary = !self.career.summary.is_empty() || !u.summary_big.is_empty() || !u.summary_other.is_empty();
        let mut out = if runner_idle { self.presentation.runner_idle(summary) } else { Vec::new() };
        if std::mem::take(&mut screens.accepted) && screens.open.is_some() {
            out.extend(self.presentation.accept(self.career.pending));
        }
        let mut i = 0;
        while i < out.len() {
            let o = out[i];
            i += 1;
            match o {
                Out::Open(screen, index) => {
                    if index == 0 {
                        screens.view = self.summary_view();
                        screens.generation += 1;
                    }
                    self.log.push(format!("CAREER presentation open {screen:?} {index} big={:?} other={:?} totals={:?} pending={:?}{}",
                        self.career.unlocks.summary_big, self.career.unlocks.summary_other, self.career.summary, self.career.pending,
                        if screens.available { "" } else { " NOT RETAIL YET (no movie, accepted at once)" }));
                    if screen == skate_core::career::presentation::Screen::Teammate {
                        // The cards go through the pending teammates in the order they joined.
                        let joined = self.career.team.teammates.iter().filter(|t| t.joined).count();
                        screens.teammate = (joined + 1 + index as usize).saturating_sub(self.career.pending.teammates as usize).max(1);
                        screens.team_name = self.career.team.name.clone();
                        screens.team_logo = self.career.team.logo.clone();
                    }
                    if screens.available {
                        screens.open = Some((screen, index));
                    } else {
                        out.extend(self.presentation.accept(self.career.pending));
                    }
                }
                Out::Close(_) => screens.open = None,
                Out::ClearOthers => {
                    self.career.unlocks.summary_other.clear();
                    self.career.summary = Default::default();
                }
                Out::ClearCards => {
                    self.career.unlocks.summary_big.clear();
                    self.career.pending = Default::default();
                }
                Out::PlayDeferred => {
                    let events: Vec<_> = std::mem::take(&mut self.career.deferred).into();
                    if !events.is_empty() {
                        self.release.push(events);
                    }
                }
                Out::Started | Out::Done => {}
            }
        }
        i > 0
    }

    /// The crossbar's GetProgressionData slots when they changed since the last call (825B73D8; b873 §1.1).
    pub fn take_facts(&mut self, brand: &TeamBrand) -> Option<[f64; 6]> {
        self.career.counters = counters_of(brand);
        let f = self.facts_now();
        (self.facts != Some(f)).then(|| {
            self.facts = Some(f);
            f
        })
    }

    /// GetProgressionData's six numbers: index, count, previous threshold, goal, board sales, money (upstream
    /// `milestones::facts` over the list computed at load). The counters as of the last career change.
    pub fn facts_now(&self) -> [f64; 6] {
        let c = &self.career;
        let data = &self.data.progression;
        let list = &self.milestones;
        let mut idx = None;
        for (i, gate) in data.config.crossbar_gates.iter().take(2).enumerate() {
            if !c.status.contains_key(gate) {
                idx = Some(i as i64 - 2);
                break;
            }
        }
        let idx = idx.unwrap_or_else(|| {
            let armed = list.iter().filter(|(id, _)| c.tracker.armed.contains(id)).count() as i64;
            list.len() as i64 - i64::from(c.pending.milestones) - armed
        });
        let at = |i: i64| usize::try_from(i).ok().and_then(|i| list.get(i)).map_or(0, |m| m.1);
        [idx as f64, list.len() as f64, at(idx - 1) as f64, at(idx) as f64, c.counters.board_sales() as f64, c.counters.money as f64]
    }

    /// The Skate Profile's progression page (upstream `publish_profile`): summary rows gated by real grants (82503AE0 /
    /// 82503D50: the unlock-all byte does not apply).
    pub fn profile(&mut self, unlocks: &UnlockStore, brand: &TeamBrand, page: &mut ProfileData) {
        self.career.counters = counters_of(brand);
        let granted = |[kind, hash]: [u32; 2]| unlocks.granted.iter().any(|e| e.kind as u32 == kind && e.hash == hash);
        let (groups, overall) = skate_data::career_summary::summary_groups(&self.tables.summary, &self.data.progression, granted);
        skate_core::career::profile::fill(page, &groups, [&overall[0], &overall[1]], &self.career, &self.data.progression);
    }

    /// A challenge's saved record: the completion, the high score, the discovery status (0, 1 discovered, 2 intro seen).
    pub fn challenge_record(&self, id: &str) -> (Option<Completion>, i32, u32) {
        let entry = self.file.challenges.get(id);
        (self.career.status.get(id).copied(), entry.map_or(0, |e| e.high_score), entry.map_or(0, |e| e.discovery))
    }

    /// A race's best time in seconds, when it has one.
    pub fn best_time(&self, id: &str) -> Option<f32> {
        self.file.challenges.get(id)?.extra.get(BEST_TIME_KEY)?.as_f64().map(|t| t as f32)
    }

    /// The challenges with anything saved (the director's records).
    pub fn recorded_challenges(&self) -> impl Iterator<Item = &str> {
        self.file.challenges.keys().map(String::as_str).chain(self.career.status.keys().map(String::as_str))
    }

    /// Whether own the spots can be found (8255B8C8: the discovery manager's +0x20, set by a graph's AllowDiscovery: the
    /// end of the first billboard). A career saved before it was kept has it when that graph's challenge is done.
    pub fn discovery_allowed(&self) -> bool {
        self.file.extra.get(DISCOVERY_KEY).and_then(|v| v.as_bool()).unwrap_or(false)
            || self.career.status.get("photo_anyw_11").is_some_and(|c| *c != Completion::Abandoned)
    }

    /// Which challenges can be signed up for: None = all (the switch), else the career's active list.
    pub fn gate(&self) -> Option<&BTreeSet<String>> {
        (!self.all_open).then_some(&self.career.active)
    }

    /// The team's name changed on the team screen.
    pub fn set_team_name(&mut self, name: &str) {
        let name = skate_core::career::team::clip_name(name);
        if self.career.team.name != name {
            self.career.team.name = name;
            self.changed();
        }
    }

    /// Phase 5 C11d: the team screen's members: `player` (member 0, the profile's name), then each joined teammate's name.
    pub fn team_members(&self, player: &str) -> Vec<String> {
        std::iter::once(player.to_owned())
            .chain(self.career.team.teammates.iter().filter(|t| t.joined).map(|t| t.name.clone())).collect()
    }

    /// The team's logo row key (None = the data's fallback, no picture).
    pub fn team_logo(&self) -> Option<String> {
        self.career.team.logo.clone()
    }

    /// A logo taken on the team screen (a row key of the menu set's `team_logos`).
    pub fn set_team_logo(&mut self, key: &str) {
        if self.career.team.logo.as_deref() != Some(key) {
            self.career.team.logo = Some(key.to_owned());
            self.changed();
        }
    }

    /// A joined teammate renamed on the team screen (member `n`, 1-based, in join order).
    pub fn set_teammate_name(&mut self, n: usize, name: &str) {
        let name = skate_core::career::team::clip_name(name);
        let joined = self.career.team.teammates.iter_mut().filter(|t| t.joined).nth(n.wrapping_sub(1));
        if let Some(t) = joined.filter(|t| t.name != name) {
            t.name = name;
            self.changed();
        }
    }

    /// The career save's text when it changed since the last call (the game writes it with its other files).
    pub fn take_save(&mut self, brand: &TeamBrand) -> Option<String> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        self.career.counters = counters_of(brand);
        self.capture(brand);
        Some(self.file.to_json())
    }

    /// The achievements file's text when it changed (kept across a new career).
    pub fn take_achievements_save(&mut self) -> Option<String> {
        std::mem::take(&mut self.achievements_dirty).then(|| self.achievements_file.to_json())
    }

    /// A new career (825F2C98 with mode 2): the counters (the team brand) to zero, statuses, actions, flags, team and
    /// active list cleared, the first challenge pending; then the start. The achievements stay.
    ///
    /// NOT RETAIL (owner, 24 Dec 2026): the unlock store goes back to a fresh profile's too (825046B0). Retail's in-game
    /// reset keeps it; there a player who starts over makes a new profile, and the Vita has only the one.
    pub fn new_career(&mut self, w: &mut World) {
        *w.brand = TeamBrand::default();
        *w.unlocks = UnlockStore { unlock_all: w.unlocks.unlock_all, ..UnlockStore::fresh_profile() };
        self.career = Career::default();
        self.career.unlocks.unlock_all = false;
        let tiers = self.tables.tiers.clone();
        self.career.team.apply_defaults(&tiers);
        self.file = CareerFile::default();
        self.file.boot.pending = true;
        self.presentation = Presentation::default();
        (self.execute, self.executing) = (None, false);
        self.release.clear();
        self.shows.clear();
        self.log.push("CAREER new career".into());
        self.start(w);
        self.changed();
    }

    /// Sets boot progress bits (FE 67 reached, profile named; 82704FD8 / 82500BC8): saved with the career.
    pub fn add_boot_progress(&mut self, bits: u32) {
        if self.file.boot.progress & bits != bits {
            self.file.boot.progress |= bits;
            self.changed();
        }
    }

    /// A new career's first challenge (827CF960, research b976 / b1000): while the profile's new-career flag is set, the
    /// first world loaded picks one challenge by the world's district key (the skate school: the first tutorial; any
    /// other: the university follow the leader) and clears the flag, whether or not the Vita can run it.
    pub fn first_challenge(&mut self, district: Option<&str>) -> Option<String> {
        if !self.file.boot.pending {
            return None;
        }
        self.file.boot.pending = false;
        let id = skate_core::career::boot::FirstChallenge::default().pick(district).to_owned();
        self.log.push(format!("CAREER new career: first challenge {id} (world {district:?})"));
        self.changed();
        Some(id)
    }

    /// Upstream `skip_start` (b887 U1): each crossbar gate challenge with no status completes as owned through the
    /// normal result path, the actions waiting for it armed first. Returns how many gates it completed.
    pub fn skip_start(&mut self, w: &mut World) -> usize {
        let gates: Vec<String> = self.data.progression.config.crossbar_gates.iter()
            .filter(|g| !self.career.status.contains_key(*g)).cloned().collect();
        for gate in &gates {
            let waiting: Vec<String> = self.data.progression.actions.iter()
                .filter(|(id, a)| a.conditions.iter().any(|c| matches!(c, skate_core::career::Condition::ChallengeDone(g) if g == gate))
                    && !self.career.tracker.armed.contains(*id) && !self.career.tracker.fired.contains(*id))
                .map(|(id, _)| id.clone()).collect();
            for id in &waiting {
                let effects = self.with_counters(w, |h| h.career.arm(id, &h.data.progression));
                self.apply_effects(w, effects);
            }
            self.log.push(format!("CAREER skip start: {gate} owned (armed first: {waiting:?})"));
            self.result(w, gate, Completion::Owned, false);
        }
        gates.len()
    }

    /// Every reward row's unlock granted (a test of each reward kind; `dev-start grant all`). Returns how many were new.
    pub fn grant_all(&mut self, w: &mut World) -> usize {
        let mut n = 0;
        for (kind, name) in self.data.rewards.values() {
            if let (Some(k), false) = (UnlockKind::from_index(*kind), name.is_empty()) {
                n += usize::from(w.unlocks.grant(k, name));
            }
        }
        self.log.push(format!("CAREER granted every reward unlock ({n} new)"));
        n
    }

    /// The location names career rewards grant (kind 0): the Challenge Map hides their leaves until granted.
    pub fn location_rewards(&self) -> impl Iterator<Item = &str> {
        self.data.rewards.values().filter(|(k, n)| *k == 0 && !n.is_empty()).map(|(_, n)| n.as_str())
    }

    /// Names of every challenge with a reward row (tests, `dev-start`).
    pub fn rewarded_challenges(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.packed.challenge_rewards.for_each(|name, _| out.push(name.to_owned()));
        out
    }

    /// The progression as loaded (packed parts empty).
    pub fn data(&self) -> &Loaded {
        &self.data
    }

    pub fn packed(&self) -> &PackedProgression {
        &self.packed
    }
}

#[cfg(test)]
mod tests;
