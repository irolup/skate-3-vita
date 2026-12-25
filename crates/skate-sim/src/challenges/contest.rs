//! Contests and demos in play (Phase 5 C10; upstream `contest_host.rs` and `contest_ai_host.rs`): a contest row from
//! `career.pak` runs through `skate_core::challenges::contest_run`, rounds of scored lines against AI competitors.
//! The competitors are line puppets of the living world that ride the contest's lines (`ch_<contest>`) from the round's
//! start slots, pinned through the countdown and released at the round's start; this module decides what the world
//! must do for them (`RaceActions`, as the races') and `Session` carries it out.
//!
//! NOT RETAIL (owner decision D3): retail's riders land their own tricks (`npc_sim`, never ported). Their scores here are
//! upstream's stand-in: one second before a normal round ends each AI scores the player's round score times a seeded
//! factor (`AiScoreStandIn`, 0.7 to 1.3), for every competitor, riding or not. Solo runs roll their scores in the run.
//! Ours (the owner, 23 Nov: the AI scores did not move while playing): the factor is drawn once per round for each AI and
//! every line the player banks gives each AI its fraction at once, so the leaderboard moves with the player and the round's
//! totals come out as upstream's single end-of-round score (cumulative rounds add the lines, best-line rounds keep the
//! best, both times the same factor).
//! One call per sim tick.
use super::race::{ClockUpdate, PlaceRacer, RaceActions, RaceInputs};
use super::{ArmedVolume, ChallengeFacts};
use skate_core::challenges::contest_run::{
    air_contest, air_points, gate_line, grind_points, uses_sequence, variant, wrong_type_modifier, Command, ContestRun, Event, Gate, Gates, LineFacts, Params, Round, RunType, State, WrongTricks,
};
use super::contest_speech::{took_the_lead, About, Call, Commentary, Lead};
use super::ftl::Central;
use super::teams::{self, TeamFacts};
use skate_core::challenges::results::{contest_results, ContestScore, ResultsView, TeamResultsView, TeamRow, LAYOUT_NAME, LAYOUT_TEAM_FLOAT, LAYOUT_TEAM_INT, MENU_FINAL_RESULTS, MENU_ROUND_RESULTS};
use skate_core::challenges::timers::TICKS_PER_SECOND;
use skate_core::challenges::Completion;
use skate_core::living_world::LivingWorldId;
use skate_data::career_rows::{ChallengeFile, Row};

pub const PLAYER: usize = 0;
// What the world gives the contest each tick is the race's `RaceInputs`: each rider's position (competitor id) and the
// world's tick.
/// The stand-in's factor range (upstream `AiScoreStandIn`).
const STAND_IN: (f32, f32) = (0.7, 1.3);
/// Riders that ride at most (owner decision 23 Nov, the sim is over its tick budget with 5): the other competitors still
/// score and show on the leaderboard, they just do not ride.
pub const MAX_RIDERS: usize = 3;
/// A test aid (the Vita's dev-start `riders <n>`): fewer riders than [`MAX_RIDERS`] in the contests that start from now on
/// (`usize::MAX`: no override). Used to tell whether the AI skaters matter to a crash.
pub static RIDERS_OVERRIDE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

/// The scoring layout of a round (setup_round's UseIntScore; contest_shared @742-785): Sequence and its trick types
/// (0..6), Air_Spin 12, Best_Line 14, Air_Only 15 and Grind_Only 16 score in whole points, the distance, height, time,
/// length and speed variants in floats.
/// A leaderboard row's score text as 8265DFD8 writes it (upstream 3973c613): an int score grouped (`1,234`), a float
/// score `%.1f` of the score clamped at 0.
pub fn score_text(int: bool, score: f32) -> String {
    if !int {
        return format!("{:.1}", score.max(0.0));
    }
    let n = score as i64;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub fn uses_int_score(variant: i32) -> bool {
    matches!(variant, 0..=6 | 12 | 14..=16)
}

/// The leaderboard rows' places: round score descending, a tie keeps the place above (end_round's PointSorter).
pub fn round_ranks(scores: &[f32]) -> Vec<i32> {
    scores.iter().map(|s| 1 + scores.iter().filter(|o| *o > s).count() as i32).collect()
}

/// One leaderboard row of a round.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreRow {
    pub id: u32,
    pub rank: i32,
    pub score: f32,
    pub name: String,
}

/// The leaderboard a round shows: whole points or floats, every competitor's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub int: bool,
    /// The leaderboard movie's layout instead of the score one (the 1-Up's: `eLeaderBoardHUD_1up` = 1, its letters).
    pub layout: Option<i32>,
    pub rows: Vec<ScoreRow>,
    /// The header's variant label (a text id: "Jam", "Grinds Only", "Air Height"...) and the contest's title text id. Upstream
    /// leaves both empty; the movie has the fields (`mVariant`, `Mission.GetTitle`) and the table the short `_JAM` texts
    /// (the owner asked, 23 Nov; the mapping is inferred from the table, not read from the retail graph).
    pub variant: String,
    pub title: String,
    /// A team contest's two team rows.
    pub teams: Option<TeamBoard>,
}

/// The leaderboard's team rows (LeaderboardHUDSetTeamScore / SetTeamRank).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TeamBoard {
    pub names: [String; 2],
    pub ranks: [i32; 2],
    pub scores: [f32; 2],
    pub highlight: [bool; 2],
    /// The player's team, by competitor id.
    pub top: Vec<u32>,
}

/// The leaderboard's variant label (setup_round @1005-1034 of contest_shared, LeaderboardHUDSetVariantType 828519E8): a
/// solo run round says ID_CONTEST_ROUND_VARIANT_SOLORUN; else the native picks the plain name (table 83025D30) when its
/// flag is set, which the script sets for a Street / Vert contest round without cumulative scoring (and for a Photo
/// challenge), else the `_JAM` name (table 83025D78; AIR_LINE has none there).
pub fn variant_text(variant: i32, plain: bool) -> &'static str {
    const PLAIN: [&str; 17] = ["ID_CONTEST_VARIANT_SEQUENCE", "ID_CONTEST_VARIANT_SEQUENCE_GRAB", "ID_CONTEST_VARIANT_SEQUENCE_GRIND",
        "ID_CONTEST_VARIANT_SEQUENCE_FLIP", "ID_CONTEST_VARIANT_SEQUENCE_FOOTPLANT", "ID_CONTEST_VARIANT_SEQUENCE_HANDPLANT",
        "ID_CONTEST_VARIANT_SEQUENCE_HIPPYJUMP", "ID_CONTEST_VARIANT_GRIND_LENGTH", "ID_CONTEST_VARIANT_SPEED",
        "ID_CONTEST_VARIANT_AIR_DISTANCE", "ID_CONTEST_VARIANT_AIR_GRAB_TIME", "ID_CONTEST_VARIANT_AIR_HEIGHT",
        "ID_CONTEST_VARIANT_AIR_SPIN", "ID_CONTEST_VARIANT_AIR_TIME", "ID_CONTEST_VARIANT_AIR_LINE", "ID_CONTEST_VARIANT_AIR_ONLY",
        "ID_CONTEST_VARIANT_GRIND_ONLY"];
    const JAM: [&str; 17] = ["ID_CONTEST_VARIANT_SEQUENCE_JAM", "ID_CONTEST_VARIANT_SEQUENCE_GRAB_JAM",
        "ID_CONTEST_VARIANT_SEQUENCE_GRIND_JAM", "ID_CONTEST_VARIANT_SEQUENCE_FLIP_JAM", "ID_CONTEST_VARIANT_SEQUENCE_FOOTPLANT_JAM",
        "ID_CONTEST_VARIANT_SEQUENCE_HANDPLANT_JAM", "ID_CONTEST_VARIANT_SEQUENCE_HIPPYJUMP_JAM", "ID_CONTEST_VARIANT_GRIND_LENGTH_JAM",
        "ID_CONTEST_VARIANT_SPEED_JAM", "ID_CONTEST_VARIANT_AIR_DISTANCE_JAM", "ID_CONTEST_VARIANT_AIR_GRAB_TIME_JAM",
        "ID_CONTEST_VARIANT_AIR_HEIGHT_JAM", "ID_CONTEST_VARIANT_AIR_SPIN_JAM", "ID_CONTEST_VARIANT_AIR_TIME_JAM", "ID_COMMON_UNKNOWN",
        "ID_CONTEST_VARIANT_AIR_ONLY_JAM", "ID_CONTEST_VARIANT_GRIND_ONLY_JAM"];
    let table = if plain { &PLAIN } else { &JAM };
    usize::try_from(variant).ok().and_then(|v| table.get(v)).copied().unwrap_or("ID_COMMON_UNKNOWN")
}

/// The solo run header (setup_round: SoloRun = single player and RunType SoloRun or SoloRunCycle).
pub const SOLO_RUN_TEXT: &str = "ID_CONTEST_ROUND_VARIANT_SOLORUN";

/// An end dialog of the run.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    /// A round's results (Next) with the contest standings behind them (Continue / Previous).
    Round { round: ResultsView, standings: ResultsView, teams: Option<Box<TeamResultsView>> },
    /// The final standings: Continue / Retry (Retry / Quit, Change Difficulty after a loss).
    End { standings: ResultsView, won: bool, teams: Option<Box<TeamResultsView>> },
}

/// What a tick of the contest tells the game besides the world actions.
#[derive(Default, Debug)]
pub struct ContestOut {
    /// Run commands the audio and HUD act on that are not handled here.
    pub commands: Vec<Command>,
    pub teleport: Option<[[f32; 4]; 4]>,
    /// The session marker goes to this matrix (each round's start slot; NOT RETAIL, the owner's request).
    pub marker: Option<[[f32; 4]; 4]>,
    pub dialog: Option<DialogOut>,
    pub finished: Option<Completion>,
    pub music: Vec<u8>,
    /// The leaderboard, when it opens or a score changed; `Some(None)`: it closes.
    pub board: Option<Option<Board>>,
    /// The round timer's ticks while it shows, the countdown's whole seconds (0 = GO) while it shows.
    pub timer_ticks: Option<i32>,
    pub countdown: Option<i32>,
    /// The wrong trick type warning (the variant's modifier for the text).
    pub wrong_type: Option<u32>,
    /// The first countdown of a team contest: the "You are on ..." banner.
    pub team_banner: Option<TeamBanner>,
    /// Messages in the middle of the screen.
    pub central: Vec<Central>,
    /// Lines the commentator (or a pro) says.
    pub speech: Vec<Call>,
    /// How much of the screen the out of bounds static covers, 0 to 1.
    pub static_amount: f32,
    pub log: Vec<String>,
}

/// The central HUD's team banner (HUD2.ShowTeamCentralMessage).
#[derive(Clone, Debug, PartialEq)]
pub struct TeamBanner {
    pub text: String,
    pub team: usize,
    pub name: String,
    pub logo: String,
}

/// A dialog and its title.
#[derive(Clone, Debug, PartialEq)]
pub struct DialogOut {
    pub dialog: Dialog,
    pub title: Option<String>,
}

struct Rider {
    id: u32,
    character: String,
    name: String,
    /// The start slot rolled for this rider when the contest starts; the player keeps slot 0.
    slot: u32,
    npc: Option<LivingWorldId>,
    moving: bool,
}

pub struct ContestHost {
    pub id: String,
    pub title_id: Option<String>,
    file: ChallengeFile,
    run: ContestRun,
    riders: Vec<Rider>,
    /// The riders' own lines (ours, [`super::rider_lines`]).
    lines: super::rider_lines::RiderLines,
    names: Vec<String>,
    pack: Option<Vec<u8>>,
    /// Per round: the boundary and the spot volumes as boxes.
    boundaries: Vec<Option<ArmedVolume>>,
    spots: Vec<Vec<ArmedVolume>>,
    /// Per round: where a timed run ends, and whether the player was in it last tick.
    path_ends: Vec<Option<ArmedVolume>>,
    in_path_end: bool,
    commentary: Commentary,
    /// The AI riders' row names (competitor 1 first; empty: a teammate), for the lines about them.
    rows: Vec<String>,
    /// Per competitor (the player 0): run_round's volume state, reset at setup_round.
    gates: Vec<Gates>,
    /// Per competitor: inside the round boundary, and which spot volumes hold it (a bit per volume), last tick.
    inside: Vec<(bool, u64)>,
    wrong: WrongTricks,
    player_sequence: bool,
    rng: u32,
    /// Each AI's factor of the player's lines this round (competitor 1.. at index 0..), drawn at the round's start.
    factors: Vec<f32>,
    go_ticks: i32,
    dialog_open: bool,
    last_tick: Option<u64>,
    pending: RaceActions,
    ended: bool,
    /// Output of the start, delivered with the first step.
    /// The run's timers stand still while its HUD loads (the director's `wait_for_hud`): the countdown is seen.
    pub hold_run: bool,
    carried: ContestOut,
    demo: bool,
    /// A team contest: the teams' names and logos, and the scene before the start.
    team_names: Option<[String; 2]>,
    team_logos: [String; 2],
    intro: Option<teams::Intro>,
}

/// The contest's values for the run (eRunType 0 normal, 1 SoloRun, 3 TimedRunSingle; 4 TimedRunMulti and 5 run as normal
/// rounds: NOT RETAIL YET, upstream's rule).
fn params(c: &skate_data::career_rows::Contest, seed: u32, ai: usize) -> Params {
    let rounds = c.rounds.iter().map(|r| Round {
        round_time: r.round_time.max(1) as f32,
        run_type: match r.run_type {
            1 => RunType::SoloRun { runs: r.solo_runs.max(1) as u32, ai_min: r.solo_ai_min as f32, ai_max: r.solo_ai_max as f32 },
            3 => RunType::TimedRunSingle,
            _ => RunType::Normal,
        },
        cumulative: r.cumulative,
        cumulative_min: r.cumulative_min as f32,
        ai_adjustment: r.ai_adjustment,
        demo_target: r.demo_target.map(|t| t as f32),
    }).collect();
    let mut p = Params::new(rounds, if c.demo { 0 } else { ai });
    p.demo = c.demo;
    p.teams = c.teams.is_some() && !c.demo;
    p.seed = seed;
    p
}

fn lines_filter(paths: &skate_core::challenges::path_filter::RoundPaths, pack: Option<&[u8]>) -> Option<Vec<[u8; 16]>> {
    let tiles = skate_data::aipath::parse_pack(pack?).ok()?;
    let (found, _) = skate_data::aipath::district_paths(&tiles).ok()?;
    let ids: Vec<[u8; 16]> = found.iter().map(|p| p.path.id.0).collect();
    Some(paths.valid_lines(ids.iter()).unwrap_or(ids))
}

impl ContestHost {
    /// `pack`: the contest's AI line set (`paths/ch_<contest>.bin`). `characters`: the living world's looks the riders
    /// may wear (they take turns); `seed` shuffles the start slots and seeds the stand-in.
    /// `team`: the player's team and whether they ride goofy (a team contest).
    pub fn new(file: &ChallengeFile, pack: Option<Vec<u8>>, seed: u64, characters: &[String], player_name: &str, title_id: Option<String>, team: (&TeamFacts, bool))
        -> Result<Self, String> {
        let Row::Contest(c) = &file.row else { return Err(format!("{}: not a contest", file.id)) };
        if c.rounds.is_empty() {
            return Err(format!("{}: no rounds", file.id));
        }
        let rng_seed = (seed as u32).wrapping_mul(2_654_435_761) | 1;
        let mut state = seed | 1;
        let mut rng = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u32
        };
        let (team_facts, goofy) = team;
        let teamed = c.teams.as_ref().filter(|_| !c.demo);
        let order: Vec<String> = match teamed {
            Some(t) => teams::riders(t, &c.competitors, team_facts, goofy, &mut rng),
            None => c.competitors.iter().map(|x| teams::display_name(&x.character)).collect(),
        };
        let mut run = ContestRun::new(params(c, rng_seed, order.len()));
        let commands = run.start();
        // Each rider's start slot: the race line-up shuffle over slots 1..N, the player on 0 (b992), once per contest; a
        // team contest keeps its teams together (slot = competitor).
        let numbered: Vec<String> = (0..order.len()).map(|i| i.to_string()).collect();
        let lineup = skate_core::challenges::race_ai::lineup(&numbered, teamed.is_none(), &mut rng);
        let character = |id: u32| characters[(id as usize - 1) % characters.len()].clone();
        let most = MAX_RIDERS.min(RIDERS_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed));
        let riders: Vec<Rider> = if c.demo || pack.is_none() || characters.is_empty() {
            Vec::new()
        } else {
            let ids: Vec<u32> = if teamed.is_some() { teams::riding(order.len(), most) } else { (1..=order.len() as u32).take(most).collect() };
            ids.into_iter().map(|id| {
                let i = id as usize - 1;
                let slot = lineup.iter().find(|l| l.character.as_deref() == Some(numbered[i].as_str())).map_or(id, |l| l.id);
                Rider { id, character: character(id), name: order[i].clone(), slot, npc: None, moving: false }
            }).collect()
        };
        // The lines name a pro by the row; a teammate has none.
        let listed = || c.competitors.iter().chain(teamed.into_iter().flat_map(|t| t.against_regular.iter().chain(&t.against_goofy)));
        let rows = order.iter().map(|n| listed().find(|x| teams::display_name(&x.character) == *n).map(|x| x.character.clone()).unwrap_or_default()).collect();
        let intro = teamed.filter(|_| !characters.is_empty()).and_then(|t| {
            let looks: Vec<u32> = (1..=order.len() as u32).map(|id| crate::living_world::npc_skaters::look_of(&character(id))).collect();
            teams::intro(t, goofy, &looks)
        });
        let team_names = teamed.map(|t| teams::team_names(t, team_facts, goofy, seed as usize));
        let team_logos = teamed.map_or_else(Default::default, |t| teams::team_logos(t, team_facts, goofy));
        let n = order.len() + 1;
        let mut names = vec![format!("#{player_name}")];
        names.extend(order);
        let boundaries = c.rounds.iter().map(|r| r.boundary_volume.as_ref().map(ArmedVolume::from_row)).collect();
        let path_ends = c.rounds.iter().map(|r| r.path_end_volume.as_ref().map(ArmedVolume::from_row)).collect();
        let spots = c.rounds.iter().map(|r| r.spot_volume_shapes.iter().map(ArmedVolume::from_row).collect()).collect();
        let mut host = Self {
            id: file.id.clone(),
            title_id,
            file: file.clone(),
            run,
            riders,
            lines: Default::default(),
            names,
            pack,
            boundaries,
            spots,
            path_ends,
            in_path_end: false,
            commentary: Commentary::new(c.announcer),
            rows,
            gates: vec![Gates::default(); n],
            inside: vec![(true, 0); n],
            wrong: WrongTricks::default(),
            player_sequence: false,
            rng: rng_seed,
            factors: Vec::new(),
            go_ticks: 0,
            dialog_open: false,
            last_tick: None,
            pending: RaceActions::default(),
            ended: false,
            hold_run: false,
            carried: ContestOut::default(),
            demo: c.demo,
            team_names,
            team_logos,
            intro,
        };
        host.pending.merge = host.pack.clone().filter(|_| !host.riders.is_empty()).map(|p| (p, true));
        let mut out = ContestOut::default();
        host.apply(commands, &mut out);
        out.log.push(format!("{} rounds {} ai {} riders {:?} demo {} teams {:?}", host.id, c.rounds.len(), host.names.len() - 1,
            host.riders.iter().map(|r| (r.id, r.name.as_str(), r.slot)).collect::<Vec<_>>(), c.demo, host.team_names));
        host.carried = out;
        Ok(host)
    }

    fn contest(&self) -> &skate_data::career_rows::Contest {
        match &self.file.row {
            Row::Contest(c) => c,
            _ => unreachable!("a contest host holds a contest row"),
        }
    }

    fn round_row(&self, round: usize) -> Option<&skate_data::career_rows::Round> {
        self.contest().rounds.get(round.saturating_sub(1))
    }

    /// setup_round pins every competitor, run_round unpins them and end_round pins them again until the cleanup
    /// (contest_shared, b877): the player's pad is ignored outside the round.
    pub fn player_pinned(&self) -> bool {
        !matches!(self.run.state(), State::RunRound | State::EndChallenge | State::EndOptions | State::Complete)
    }

    pub fn state(&self) -> State {
        self.run.state()
    }

    /// The round in play, from 1.
    pub fn round(&self) -> usize {
        self.run.round().max(1)
    }

    /// The riders that stand in the world (competitor id, world id).
    pub fn rider_ids(&self) -> Vec<(u32, Option<LivingWorldId>)> {
        self.riders.iter().map(|r| (r.id, r.npc)).collect()
    }

    /// The session spawned these riders (competitor id to its world id).
    pub fn riders_placed(&mut self, spawned: &[(u32, Option<LivingWorldId>)]) {
        for (id, npc) in spawned {
            if let Some(r) = self.riders.iter_mut().find(|r| r.id == *id) {
                r.npc = *npc;
            }
        }
    }

    /// The world actions pending, taken by the session.
    pub fn take_actions(&mut self) -> RaceActions {
        std::mem::take(&mut self.pending)
    }

    /// The scene both teams stand in before the start, once.
    pub fn take_intro(&mut self) -> Option<teams::Intro> {
        self.intro.take()
    }

    /// The scene a win plays (none for a demo).
    pub fn outro(&self) -> Option<&skate_data::career_rows::OutroScene> {
        self.contest().outro_nis.as_ref().filter(|_| !self.demo)
    }

    /// The end dialog's pick.
    pub fn end_choice(&mut self, choice: skate_core::challenges::end_dialog::Action, out: &mut ContestOut) {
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

    pub fn abandon(&mut self, out: &mut ContestOut) {
        let commands = self.run.handle(Event::Abandon);
        self.apply(commands, out);
    }

    fn board(&self, round: usize, scores: &[f32]) -> Board {
        let row = self.round_row(round);
        let variant = row.map_or(0, |r| r.variant);
        let ranks = round_ranks(scores);
        // RunType 1 SoloRun, 2 SoloRunCycle (eRunType by the image's string order, b877); a demo is not Street / Vert.
        let text = match row {
            Some(r) if matches!(r.run_type, 1 | 2) => SOLO_RUN_TEXT,
            Some(r) => variant_text(variant, !self.demo && !r.cumulative),
            None => variant_text(variant, false),
        };
        Board {
            int: uses_int_score(variant),
            layout: None,
            variant: text.to_owned(),
            title: self.title_id.clone().unwrap_or_default(),
            teams: self.team_board(scores),
            rows: self.names.iter().enumerate().map(|(i, n)| ScoreRow {
                id: i as u32,
                rank: ranks.get(i).copied().unwrap_or(1),
                score: scores.get(i).copied().unwrap_or(0.0),
                name: n.clone(),
            }).collect(),
        }
    }

    /// The team rows for a round's scores (upstream lights neither in a contest).
    fn team_board(&self, scores: &[f32]) -> Option<TeamBoard> {
        let names = self.team_names.clone()?;
        let mut sums = [0.0f32; 2];
        scores.iter().enumerate().for_each(|(c, s)| sums[self.run.team_of(c)] += s);
        let leader = teams::ahead(sums);
        let ranks = [0, 1].map(|t| if leader == Some(t) { 1 } else { 2 });
        let top = (0..scores.len()).filter(|c| self.run.team_of(*c) == 0).map(|c| c as u32).collect();
        Some(TeamBoard { names, ranks, scores: sums, highlight: [false; 2], top })
    }

    /// results_screen with teams (contest_shared @283-349, @455-776): the team rows (rank by rounds won, the round's
    /// score, the rounds won), then each team's riders with their round scores.
    fn team_round(&self, int: bool) -> Option<Box<TeamResultsView>> {
        let names = self.team_names.as_ref()?;
        let won = self.run.team_totals();
        let headers = teams::headers(names, teams::ahead(won), self.run.team_round_scores().map(|s| s as i32), won.map(|w| w as i32));
        let tables = [0, 1].map(|t| {
            let of_team = self.run.round_scores().iter().enumerate().filter(|(i, _)| self.run.team_of(*i) == t);
            of_team.map(|(i, s)| TeamRow { score: if int { *s as i32 } else { 0 }, value: if int { 0.0 } else { *s }, ..self.team_row(i) }).collect()
        });
        Some(Box::new(TeamResultsView { title: "ID_CHALLENGE_COMMON_ROUND_RESULTS".into(), final_results: false, local_team: 0,
            layout: if int { LAYOUT_TEAM_INT } else { LAYOUT_TEAM_FLOAT }, teams: headers, tables, logos: self.team_logos.clone() }))
    }

    /// end_options.stateenter with teams (contest_shared @210-398): the rounds won as the team rows' score, then the
    /// riders' names, the last round's best first.
    fn team_final(&self) -> Option<Box<TeamResultsView>> {
        let names = self.team_names.as_ref()?;
        let won = self.run.team_totals();
        let scores = self.run.round_scores();
        let tables = [0, 1].map(|t| {
            let mut members: Vec<usize> = (0..scores.len()).filter(|i| self.run.team_of(*i) == t).collect();
            members.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
            members.into_iter().map(|i| self.team_row(i)).collect()
        });
        Some(Box::new(TeamResultsView { title: "ID_CHALLENGE_COMMON_CONTEST_STANDINGS".into(), final_results: true, local_team: 0, layout: LAYOUT_NAME,
            teams: teams::headers(names, teams::ahead(won), won.map(|w| w as i32), [0; 2]), tables, logos: self.team_logos.clone() }))
    }

    fn team_row(&self, competitor: usize) -> TeamRow {
        TeamRow { name: self.names.get(competitor).cloned().unwrap_or_default(), score: 0, value: 0.0, local: competitor == PLAYER, time: None }
    }

    fn scores(&self, values: Vec<f32>) -> Vec<ContestScore> {
        values.into_iter().enumerate().map(|(i, score)| ContestScore { id: i as u32, name: self.names.get(i).cloned().unwrap_or_default(), local: i == 0, score }).collect()
    }

    /// results_screen.stateenter@220-450 (single player, no elimination, no teams): block FinalResults = the standings by
    /// total, block RoundResults = this round by round score, shown first.
    fn round_dialog(&self, round: usize) -> Dialog {
        let row = self.round_row(round);
        let int = uses_int_score(row.map_or(0, |r| r.variant));
        let columns = row.map(|r| r.result_columns.clone()).unwrap_or_default();
        let round_view = contest_results(&self.scores(self.run.round_scores().to_vec()), int, "ID_CHALLENGE_COMMON_ROUND_RESULTS", &columns, MENU_ROUND_RESULTS);
        let totals = self.run.totals().iter().map(|t| *t as f32).collect();
        let standings = contest_results(&self.scores(totals), true, "ID_CHALLENGE_COMMON_CONTEST_STANDINGS", &columns, MENU_FINAL_RESULTS);
        Dialog::Round { round: round_view, standings, teams: self.team_round(int) }
    }

    /// end_options.stateenter: the final standings (no rows for a demo), the last round's columns.
    fn end_dialog(&self, won: bool) -> Dialog {
        let columns = self.contest().rounds.last().map(|r| r.result_columns.clone()).unwrap_or_default();
        let scores = if self.demo { Vec::new() } else { self.scores(self.run.totals().iter().map(|t| *t as f32).collect()) };
        Dialog::End { standings: contest_results(&scores, true, "ID_CHALLENGE_COMMON_CONTEST_STANDINGS", &columns, MENU_FINAL_RESULTS), won, teams: self.team_final() }
    }

    fn apply(&mut self, commands: Vec<Command>, out: &mut ContestOut) {
        let mut queue: std::collections::VecDeque<Command> = commands.into();
        while let Some(command) = queue.pop_front() {
            match command {
                Command::MusicTrigger(code) => {
                    // AudioRoundEndTimerID (RoundTime - 3 s) says AudioRoundEnd with the almost over music.
                    if code == 6 {
                        self.commentary.round_end(&self.speech());
                    }
                    out.music.push(code);
                }
                Command::TeleportToStart { round } => {
                    // setup_round @173-224: every competitor starts the round in bounds, in no spot volume.
                    self.gates.iter_mut().for_each(|g| *g = Gates::default());
                    self.inside.iter_mut().for_each(|i| *i = (true, 0));
                    self.in_path_end = false;
                    let Some(row) = self.round_row(round) else { continue };
                    let (start, slots, paths) = (row.start_matrix, row.start_slots.clone(), row.ai_paths.paths());
                    let Some(m) = start else { continue };
                    out.log.push(format!("{} round {round} start {:?}", self.id, &m[3][..3]));
                    out.board = Some(Some(self.board(round, &vec![0.0; self.names.len()])));
                    // RepositionAI(id, StartLocation, id) puts the player (competitor 0) on slot 0 of the locator, like the
                    // race heats (b992); the locator itself can sit under the ground. The locator when it has no slots.
                    out.teleport = Some(slots.first().copied().unwrap_or(m));
                    out.marker = out.teleport;
                    let place: Vec<PlaceRacer> = self.riders.iter()
                        .map(|r| PlaceRacer { id: r.id, character: r.character.clone(), slot: slots.get(r.slot as usize).copied().unwrap_or(m) })
                        .collect();
                    self.pending.scripted_lines = Some(lines_filter(&paths, self.pack.as_deref()));
                    // Riders already in the world move to the next round's slots (their clip caches and buffers stay); only a
                    // rider that is missing is placed again.
                    let standing: Vec<(u32, LivingWorldId, [[f32; 4]; 4])> =
                        place.iter().filter_map(|p| Some((p.id, self.riders.iter().find(|r| r.id == p.id)?.npc?, p.slot))).collect();
                    let missing: Vec<PlaceRacer> = place.into_iter().filter(|p| !standing.iter().any(|s| s.0 == p.id)).collect();
                    if !standing.is_empty() {
                        self.pending.reposition = Some(standing);
                    }
                    if !missing.is_empty() {
                        self.pending.place = Some(missing);
                    }
                    self.riders.iter_mut().for_each(|r| r.moving = false);
                }
                Command::RoundStart { round, run, ticks } => {
                    self.draw_factors();
                    self.go_ticks = 0;
                    let time = self.round_row(round).map_or(0, |r| r.round_time);
                    self.commentary.round_start(&self.speech(), time);
                    self.riders.iter_mut().for_each(|r| r.moving = true);
                    out.log.push(format!("{} round {round} run {run} start {} s", self.id, ticks as f32 / TICKS_PER_SECOND));
                }
                Command::Scores { round, total } => {
                    out.log.push(format!("{} scores round={round:?} total={total:?}", self.id));
                    let number = self.run.round();
                    self.commentary.standings(&round);
                    out.board = Some(Some(self.board(number, &round)));
                }
                Command::StartCountdownHud { .. } => {
                    let wins = self.run.teams().then(|| self.run.team_totals()[self.run.team_of(PLAYER)]);
                    self.commentary.countdown(&self.speech(), self.run.round(), wins);
                    // countdown.stateenter @0-31: the first round's countdown names the player's team.
                    let text = self.contest().teams.as_ref().and_then(|t| t.indication.clone()).filter(|_| self.run.round() <= 1);
                    out.team_banner = text.zip(self.team_names.as_ref()).map(|(text, names)| TeamBanner { text, team: 0, name: names[0].clone(), logo: self.team_logos[0].clone() });
                }
                // end_round: HUD off (setup_round shows the leaderboard again).
                Command::RoundStop => {
                    self.commentary.round_stop();
                    out.board = Some(None);
                    self.riders.iter_mut().for_each(|r| r.moving = false);
                }
                Command::RoundResults { round } => {
                    self.commentary.results(&self.speech(), round);
                    out.log.push(format!("{} round {round} results", self.id));
                    out.dialog = Some(DialogOut { dialog: self.round_dialog(round), title: self.title_id.clone() });
                    self.dialog_open = true;
                }
                Command::EndOptions { won } => {
                    out.log.push(format!("{} end won={won}", self.id));
                    out.dialog = Some(DialogOut { dialog: self.end_dialog(won), title: self.title_id.clone() });
                    self.dialog_open = true;
                }
                Command::Complete(c) => {
                    out.finished = Some(c);
                    out.music.push(12);
                    self.ended = true;
                    // The riders leave the world and the lines go (the session does it).
                    self.pending.despawn.extend(self.riders.iter_mut().filter_map(|r| r.npc.take()));
                    self.pending.merge = self.pack.clone().filter(|_| !self.riders.is_empty()).map(|p| (p, false));
                    self.pending.scripted_lines = Some(None);
                }
                other => out.commands.push(other),
            }
        }
        out.speech.append(&mut self.commentary.calls);
    }

    /// The lines of the round in play.
    fn speech(&self) -> skate_data::career_rows::RoundSpeech {
        self.round_row(self.run.round()).map(|r| r.speech.clone()).unwrap_or_default()
    }

    /// Who a line about a competitor names.
    fn about(rows: &[String], competitor: usize) -> About {
        match competitor.checked_sub(1).map(|i| rows.get(i)) {
            None => About::Player,
            Some(Some(row)) if !row.is_empty() => About::Rider(row.clone()),
            _ => About::Nobody,
        }
    }

    /// UpdateScore: the run scores a competitor's line, and the commentator says who took the lead.
    fn score(&mut self, competitor: usize, points: f32, commands: &mut Vec<Command>) {
        let (before, teams_before) = (self.run.round_scores().to_vec(), self.run.team_round_scores());
        commands.extend(self.run.handle(Event::Score { competitor, points }));
        if self.run.state() != State::RunRound {
            return;
        }
        let first = self.commentary.first_points(points);
        let teams = self.run.teams();
        let took = if teams {
            let (t, after) = (self.run.team_of(competitor), self.run.team_round_scores());
            teams_before[t] <= teams_before[1 - t] && after[t] > after[1 - t]
        } else {
            took_the_lead(&before, self.run.round_scores(), competitor, first)
        };
        let Some((total, solo)) = self.round_row(self.run.round()).map(|r| (r.round_time as f32, matches!(r.run_type, 1 | 2))) else { return };
        let left = self.run.round_ticks().map_or(total, |t| t as f32 / TICKS_PER_SECOND);
        let lead = Lead { competitor, took, teams, solo, elapsed: total - left, left };
        self.commentary.score(&self.speech(), lead, Self::about(&self.rows, competitor));
    }

    /// One sim tick: the gates, the player's lines, the stand-in scores, the run's tick, the riders' clocks.
    pub fn step(&mut self, facts: &ChallengeFacts, inputs: &RaceInputs, out: &mut ContestOut) {
        out.commands.append(&mut self.carried.commands);
        out.music.append(&mut self.carried.music);
        out.log.append(&mut self.carried.log);
        out.speech.append(&mut self.carried.speech);
        out.static_amount = 0.0;
        if out.teleport.is_none() {
            out.teleport = self.carried.teleport.take();
            out.marker = out.marker.or(self.carried.marker.take());
        }
        if out.board.is_none() {
            out.board = self.carried.board.take();
        }
        if self.ended {
            return;
        }
        let mut commands = Vec::new();
        let round_number = self.run.round();
        let variant = self.round_row(round_number).map_or(0, |r| r.variant);
        let running = self.run.state() == State::RunRound;
        // Positions (hips height; [inferred]: retail tests the skater's own trigger body): the player, then each rider.
        let mut points: Vec<Option<[f32; 3]>> = vec![None; self.gates.len()];
        points[PLAYER] = Some(facts.points[2]);
        for r in &self.riders {
            if let (Some(at), Some(slot)) = (inputs.positions.get(&r.id), points.get_mut(r.id as usize)) {
                *slot = Some([at[0], at[1] + 1.0, at[2]]);
            }
        }
        if running {
            // triggerentercollision: the player reaching PathEndVolume ends a timed run.
            if let (Some(v), Some(at)) = (self.path_ends.get(round_number.saturating_sub(1)).and_then(Option::as_ref), points[PLAYER]) {
                let now_in = v.shape.contains_point(at);
                if now_in && !self.in_path_end {
                    out.log.push(format!("{} player reached the path end", self.id));
                    self.commentary.path_end(&self.speech());
                    commands.extend(self.run.handle(Event::PathEnd));
                }
                self.in_path_end = now_in;
            }
            let boundary = self.boundaries.get(round_number.saturating_sub(1)).and_then(Option::as_ref);
            let spots = self.spots.get(round_number.saturating_sub(1)).cloned().unwrap_or_default();
            for (c, at) in points.iter().enumerate() {
                let Some(at) = *at else { continue };
                let (was_in, was_mask) = self.inside[c];
                if let Some(b) = boundary {
                    let now_in = b.shape.contains_point(at);
                    if now_in != was_in {
                        self.gates[c].boundary(now_in);
                        if c == PLAYER {
                            out.log.push(format!("{} player {} the round boundary", self.id, if now_in { "entered" } else { "left" }));
                            if now_in {
                                self.commentary.in_bounds();
                            } else {
                                self.commentary.left(&self.speech());
                                let text = self.contest().return_to_area.clone().unwrap_or_else(|| super::ots::RETURN_TO_AREA.to_owned());
                                out.central.push(Central { text, modified: false, args: None });
                            }
                        }
                    }
                    self.inside[c].0 = now_in;
                }
                let mut mask = 0u64;
                for (i, s) in spots.iter().enumerate().take(64) {
                    if s.shape.contains_point(at) {
                        mask |= 1 << i;
                    }
                }
                if variant != variant::BEST_LINE {
                    for _ in 0..(mask & !was_mask).count_ones() {
                        self.gates[c].enter_spot();
                    }
                    for _ in 0..(was_mask & !mask).count_ones() {
                        self.gates[c].exit_spot();
                    }
                }
                self.inside[c].1 = mask;
            }
        }
        // sequencebegin: the player's scoring runtime opening a sequence.
        if running && facts.in_sequence && !self.player_sequence {
            self.gates[PLAYER].sequence_begin(variant);
        }
        self.player_sequence = facts.in_sequence;
        // sequencecomplete with its gates (b1009 §2): the player's banked line is gated, then UpdateScore (the run
        // applies AIScoreAdjustment). A bailed line scores nothing.
        let spot_count = self.spots.get(round_number.saturating_sub(1)).map_or(0, Vec::len);
        // run_round.sequencecomplete scores lines only with UseSequence. NOT RETAIL YET (upstream): Speed still scores
        // lines (its own handler is not ported).
        let lines = uses_sequence(variant) || variant == variant::SPEED;
        for b in facts.banked.iter().filter(|b| lines && !b.wiped_out) {
            let gate = gate_line(variant, spot_count, &self.gates[PLAYER], LineFacts { tricks: &b.tricks[..], flipped: b.flipped });
            let points = if gate == Gate::Scored { b.score as f32 } else { 0.0 };
            if running && self.wrong.line(gate, points) {
                out.wrong_type = Some(wrong_type_modifier(variant));
                out.log.push(format!("{} wrong trick type warning (ID_CONTEST_WRONG_TYPE {}, speech 307)", self.id, wrong_type_modifier(variant)));
                self.commentary.wrong_type(wrong_type_modifier(variant));
            }
            if gate != Gate::Scored {
                out.log.push(format!("{} player line {} -> {points} ({gate:?})", self.id, b.score));
            }
            self.score(PLAYER, points, &mut commands);
            self.stand_in(running, points, &mut commands);
        }
        // run_round.grindcompleted / aircompleted (upstream 3973c613): Grind_Length scores each counted grind's length,
        // the air rounds each clean air by their measure, after the gates; none while the player wipes out.
        let player_ok = facts.state_id != 300;
        if variant == variant::GRIND_LENGTH {
            for &length in facts.grinds.iter().filter(|_| player_ok) {
                let (points, gate) = grind_points(&self.gates[PLAYER], length);
                out.log.push(format!("{} player grind {length:.2} -> {points:.2} ({gate:?})", self.id));
                self.score(PLAYER, points, &mut commands);
                self.stand_in(running, points, &mut commands);
            }
        }
        if air_contest(variant) {
            for air in facts.airs.iter().filter(|_| player_ok) {
                let raw = air_points(variant, air).unwrap_or(0.0);
                let gate = gate_line(variant, spot_count, &self.gates[PLAYER], LineFacts::default());
                let points = if gate == Gate::Scored { raw } else { 0.0 };
                out.log.push(format!("{} player air {raw:.2} -> {points:.2} ({gate:?})", self.id));
                self.score(PLAYER, points, &mut commands);
                self.stand_in(running, points, &mut commands);
            }
        }
        // The riders' own lines in a line round (ours: the tricks their puppets start, [`super::rider_lines`]), through
        // the same gates as the player's; out of a round their lines are dropped.
        if running && lines {
            let riding: Vec<_> = inputs.tricks.iter().copied().filter(|t| self.riding(t.rider)).collect();
            for t in &riding {
                if self.lines.add(*t, facts.tick) {
                    if let Some(g) = self.gates.get_mut(t.rider as usize) {
                        g.sequence_begin(variant);
                    }
                }
            }
            for (rider, line) in self.lines.ended(facts.tick) {
                let Some(g) = self.gates.get(rider as usize) else { continue };
                let gate = gate_line(variant, spot_count, g, LineFacts { tricks: &line.tricks[..], flipped: false });
                let points = if gate == Gate::Scored { line.score() } else { 0.0 };
                out.log.push(format!("{} rider {rider} line {} tricks {} -> {points} ({gate:?})", self.id, line.count, line.score()));
                self.score(rider as usize, points, &mut commands);
            }
        } else {
            self.lines.clear();
        }
        if self.run.state() == State::RunRound {
            let scores = self.run.round_scores().to_vec();
            if self.commentary.tick(&self.speech(), &scores, |c| Self::about(&self.rows, c)) {
                // RepositionAI(id, StartLocation, id): the player's slot.
                out.teleport = self.round_row(round_number).and_then(|r| r.start_slots.first().copied().or(r.start_matrix));
                out.log.push(format!("{} out of bounds: the player goes back to the start slot", self.id));
            }
        }
        if !self.hold_run {
            commands.extend(self.run.tick());
        }
        self.apply(commands, out);
        out.static_amount = self.commentary.static_amount();
        self.step_riders(inputs);
        // A rider's position every 10 s of a round (they ride the lines after a move, not only after a spawn).
        if running && facts.tick % 600 == 0 {
            if let Some(p) = inputs.positions.get(&1) {
                out.log.push(format!("{} rider 1 at ({:.0}, {:.0}, {:.0})", self.id, p[0], p[1], p[2]));
            }
        }
        // HUD state that follows the run every tick: the countdown (3-2-1, GO for a second into the round) and the timer.
        out.countdown = match self.run.countdown_hud_ticks() {
            Some(t) => Some((t.max(0) + TICKS_PER_SECOND as i32 - 1) / TICKS_PER_SECOND as i32),
            None if self.run.state() == State::RunRound && self.go_ticks < (skate_core::challenges::race_run::GO_DISPLAY_TIME * TICKS_PER_SECOND) as i32 => {
                self.go_ticks += 1;
                Some(0)
            }
            None => None,
        };
        out.timer_ticks = if self.run.state() == State::RunRound { self.run.round_ticks() } else { None };
    }

    /// A rider stands in the world as competitor `id`.
    fn riding(&self, id: u32) -> bool {
        self.riders.iter().any(|r| r.id == id && r.npc.is_some())
    }

    /// The AI stand-in (NOT RETAIL, owner decision D3): each AI scores its fraction of the player's scored move at once
    /// (retail's riders land their own tricks).
    fn stand_in(&mut self, running: bool, points: f32, commands: &mut Vec<Command>) {
        if running && points > 0.0 {
            // A rider on its line in a line round scores its own lines instead.
            let variant = self.round_row(self.run.round()).map_or(0, |r| r.variant);
            let lines = uses_sequence(variant) || variant == variant::SPEED;
            for (i, f) in self.factors.clone().into_iter().enumerate() {
                if lines && self.riding((i + 1) as u32) {
                    continue;
                }
                self.score(i + 1, points * f, commands);
            }
        }
    }

    /// The round's AI factors, seeded (xorshift) once per round.
    fn draw_factors(&mut self) {
        let ai = self.run.round_scores().len().saturating_sub(1);
        self.factors = (0..ai).map(|_| {
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            STAND_IN.0 + (STAND_IN.1 - STAND_IN.0) * (self.rng as f32 / u32::MAX as f32)
        }).collect();
    }

    /// The riders' clocks: a pinned rider's is held for the world ticks since the last step, a released one runs.
    fn step_riders(&mut self, inputs: &RaceInputs) {
        let ticks = self.last_tick.map_or(0, |t| inputs.world_tick.saturating_sub(t));
        self.last_tick = Some(inputs.world_tick);
        for r in &self.riders {
            let Some(npc) = r.npc else { continue };
            self.pending.clocks.push(ClockUpdate { npc, held: if r.moving { 0 } else { ticks }, extra: 0, moving: r.moving, scale: 1.0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_score_variants_and_tied_places_follow_setup_round() {
        assert!([0, 3, 6, 12, 14, 15, 16].iter().all(|v| uses_int_score(*v)));
        assert_eq!((score_text(true, 12345.0), score_text(true, 0.0), score_text(true, 999.0)), ("12,345".into(), "0".into(), "999".into()));
        assert_eq!((score_text(false, 12.34), score_text(false, -2.0)), ("12.3".into(), "0.0".into()));
        assert!([7, 8, 9, 10, 11, 13].iter().all(|v| !uses_int_score(*v)));
        assert_eq!(round_ranks(&[500.0, 900.0, 500.0, 0.0]), [2, 1, 2, 4]);
    }

    #[test]
    fn every_contest_type_has_a_label_text() {
        assert_eq!(variant_text(0, false), "ID_CONTEST_VARIANT_SEQUENCE_JAM");
        assert_eq!(variant_text(7, true), "ID_CONTEST_VARIANT_GRIND_LENGTH");
        assert!((0..=16).all(|v| variant_text(v, true) != "ID_COMMON_UNKNOWN"));
        assert!((0..=16).filter(|v| *v != 14).all(|v| variant_text(v, false) != "ID_COMMON_UNKNOWN"));
        assert_eq!(variant_text(99, true), "ID_COMMON_UNKNOWN");
    }

}
