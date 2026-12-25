//! skate_vita (Phase 5 C3): the career data in binary form, written by `tools/vita-bake career` from the JSON setup
//! wrote (`progression.json`, `challenges.json`) and read on the Vita without parsing JSON. Each part decodes into the
//! same values the JSON loaders give (the bake decodes what it wrote and compares), so the PR's code runs on it
//! unchanged. Layout: `skate_data::binary` records (magic, kind tag, little-endian fields; strings as u32 length +
//! UTF-8).
//!
//! - `career/progression.bin` (kind `PROG`): `progression::Loaded`: actions, groups, challenge rewards, killable,
//!   config, graphs, reward unlocks and reward texts, with the DLC graphs' names repaired ([`apply_dlc_names`]).
//! - `career/index.bin` (kind `CIDX`, resident): one [`IndexEntry`] per exported challenge, its text in one buffer.
//! - `career/tables.bin` (kind `CTAB`, resident): what upstream reads from the skater collections at run time
//!   ([`CareerTables`]).
//! - `career/ch/<id>.bin`: one challenge's row (`career_rows`), read at sign-up.
//! - `career/paths/<set>.bin`: a challenge's AI line set, setup's `living_world/challenge_paths/<set>.bin` as it is.
use crate::binary::{Reader, Writer};
use crate::career_summary::{RewardTab, SummaryRow};
use crate::challenge_map::MapIcon;
use crate::teammate_presets::PresetRow;
use skate_core::career::achievements::AchievementRow;
use skate_core::career::team::TierRow;
use crate::progression::{Loaded, RewardText};
use skate_core::career::graph::{Cond, Event, EventMode, Graph, Op, State, Target};
use skate_core::career::{Action, CareerConfig, ChallengeRewards, Condition, Progression, Reward};
use skate_core::challenges::Completion;
use std::collections::{BTreeMap, BTreeSet};

pub const PROGRESSION: &str = "private/career/progression.bin";
const PROGRESSION_KIND: &[u8; 4] = b"PROG";

// ---------------------------------------------------------------------------------------------------- primitives

fn put_bool(w: &mut Writer, v: bool) {
    w.u32(u32::from(v));
}

fn get_bool(r: &mut Reader) -> Result<bool, String> {
    match r.u32()? {
        0 => Ok(false),
        1 => Ok(true),
        v => Err(format!("bad bool {v}")),
    }
}

fn put_opt(w: &mut Writer, v: &Option<String>) {
    match v {
        Some(s) => {
            w.u32(1);
            w.str(s);
        }
        None => w.u32(0),
    }
}

fn get_opt(r: &mut Reader) -> Result<Option<String>, String> {
    Ok(if get_bool(r)? { Some(r.str()?) } else { None })
}

fn put_strs<'a>(w: &mut Writer, v: impl ExactSizeIterator<Item = &'a String>) {
    w.u32(v.len() as u32);
    for s in v {
        w.str(s);
    }
}

fn get_strs(r: &mut Reader) -> Result<Vec<String>, String> {
    let n = r.u32()? as usize;
    (0..n).map(|_| r.str()).collect()
}

fn put_completion(w: &mut Writer, c: Completion) {
    w.u32(c as u32);
}

fn get_completion(r: &mut Reader) -> Result<Completion, String> {
    Ok(match r.u32()? {
        0 => Completion::Abandoned,
        1 => Completion::Owned,
        2 => Completion::Killed,
        v => return Err(format!("bad completion {v}")),
    })
}

// ---------------------------------------------------------------------------------------------------- progression

fn put_condition(w: &mut Writer, c: &Condition) {
    match c {
        Condition::BoardSales(n) => {
            w.u32(0);
            w.u64(*n);
        }
        Condition::GroupDone { group, at_least } => {
            w.u32(1);
            w.str(group);
            w.u64(*at_least);
        }
        Condition::ChallengeDone(id) => {
            w.u32(2);
            w.str(id);
        }
        Condition::Never => w.u32(3),
        Condition::MoneyEarned(n) => {
            w.u32(4);
            w.u64(*n);
        }
        Condition::Money(n) => {
            w.u32(5);
            w.u64(*n);
        }
        Condition::Ignored(t) => {
            w.u32(6);
            w.u32(*t);
        }
    }
}

fn get_condition(r: &mut Reader) -> Result<Condition, String> {
    Ok(match r.u32()? {
        0 => Condition::BoardSales(r.u64()?),
        1 => Condition::GroupDone { group: r.str()?, at_least: r.u64()? },
        2 => Condition::ChallengeDone(r.str()?),
        3 => Condition::Never,
        4 => Condition::MoneyEarned(r.u64()?),
        5 => Condition::Money(r.u64()?),
        6 => Condition::Ignored(r.u32()?),
        t => return Err(format!("bad condition tag {t}")),
    })
}

fn put_reward(w: &mut Writer, r: &Reward) {
    w.u64(r.money);
    w.u64(r.sales);
    put_strs(w, r.rewards.iter());
}

fn get_reward(r: &mut Reader) -> Result<Reward, String> {
    Ok(Reward { money: r.u64()?, sales: r.u64()?, rewards: get_strs(r)? })
}

fn put_target(w: &mut Writer, t: &Target) {
    match t {
        Target::Named(s) => {
            w.u32(0);
            w.str(s);
        }
        Target::Picked => w.u32(1),
    }
}

fn get_target(r: &mut Reader) -> Result<Target, String> {
    Ok(match r.u32()? {
        0 => Target::Named(r.str()?),
        1 => Target::Picked,
        t => return Err(format!("bad target tag {t}")),
    })
}

fn put_cond(w: &mut Writer, c: &Cond) {
    match c {
        Cond::FlagFalse(f) => {
            w.u32(0);
            w.str(f);
        }
        Cond::ReplyMatches => w.u32(1),
        Cond::CompletionIs { challenge, level } => {
            w.u32(2);
            w.str(challenge);
            put_completion(w, *level);
        }
        Cond::PickedNone => w.u32(3),
    }
}

fn get_cond(r: &mut Reader) -> Result<Cond, String> {
    Ok(match r.u32()? {
        0 => Cond::FlagFalse(r.str()?),
        1 => Cond::ReplyMatches,
        2 => Cond::CompletionIs { challenge: r.str()?, level: get_completion(r)? },
        3 => Cond::PickedNone,
        t => return Err(format!("bad cond tag {t}")),
    })
}

fn put_ops(w: &mut Writer, ops: &[Op]) {
    w.u32(ops.len() as u32);
    for op in ops {
        put_op(w, op);
    }
}

fn get_ops(r: &mut Reader) -> Result<Vec<Op>, String> {
    let n = r.u32()? as usize;
    (0..n).map(|_| get_op(r)).collect()
}

fn put_op(w: &mut Writer, op: &Op) {
    let tag_str = |w: &mut Writer, tag: u32, s: &str| {
        w.u32(tag);
        w.str(s);
    };
    match op {
        Op::ChangeState { state, events } => {
            tag_str(w, 0, state);
            w.u32(match events {
                EventMode::None => 0,
                EventMode::Execute => 1,
                EventMode::Defer => 2,
            });
        }
        Op::ArmAction(s) => tag_str(w, 1, s),
        Op::UnlockReward { reward, big } => {
            tag_str(w, 2, reward);
            put_bool(w, *big);
        }
        Op::ActivateChallenge(s) => tag_str(w, 3, s),
        Op::DeactivateChallenge(s) => tag_str(w, 4, s),
        Op::ActivateGroup(s) => tag_str(w, 5, s),
        Op::BrandTier(s) => tag_str(w, 6, s),
        Op::GrantAchievement(s) => tag_str(w, 7, s),
        Op::SkateFeed(s) => tag_str(w, 8, s),
        Op::AutoSignUp(t) => {
            w.u32(9);
            put_target(w, t);
        }
        Op::UnlockTeammate => w.u32(10),
        Op::MilestoneEarned => w.u32(11),
        Op::AllowDiscovery => w.u32(12),
        Op::SetDiscovery { challenge, status } => {
            tag_str(w, 13, challenge);
            w.str(status);
        }
        Op::HideScreen => w.u32(14),
        Op::UnhideScreen => w.u32(15),
        Op::Show101 { title, description } => {
            tag_str(w, 16, title);
            w.str(description);
        }
        Op::ShowYesNo { title, description } => {
            tag_str(w, 17, title);
            w.str(description);
        }
        Op::LoadCareerPhoto { challenge } => tag_str(w, 18, challenge),
        Op::UnloadCareerPhoto(s) => tag_str(w, 19, s),
        Op::Teleport { locator, district } => {
            tag_str(w, 20, locator);
            w.str(district);
        }
        Op::TeleportToChallenge(t) => {
            w.u32(21);
            put_target(w, t);
        }
        Op::SetFlag { name, value } => {
            tag_str(w, 22, name);
            put_bool(w, *value);
        }
        Op::Pick(s) => tag_str(w, 23, s),
        Op::If { cond, then, otherwise } => {
            w.u32(24);
            put_cond(w, cond);
            put_ops(w, then);
            put_ops(w, otherwise);
        }
    }
}

fn get_op(r: &mut Reader) -> Result<Op, String> {
    Ok(match r.u32()? {
        0 => {
            let state = r.str()?;
            let events = match r.u32()? {
                0 => EventMode::None,
                1 => EventMode::Execute,
                2 => EventMode::Defer,
                v => return Err(format!("bad event mode {v}")),
            };
            Op::ChangeState { state, events }
        }
        1 => Op::ArmAction(r.str()?),
        2 => Op::UnlockReward { reward: r.str()?, big: get_bool(r)? },
        3 => Op::ActivateChallenge(r.str()?),
        4 => Op::DeactivateChallenge(r.str()?),
        5 => Op::ActivateGroup(r.str()?),
        6 => Op::BrandTier(r.str()?),
        7 => Op::GrantAchievement(r.str()?),
        8 => Op::SkateFeed(r.str()?),
        9 => Op::AutoSignUp(get_target(r)?),
        10 => Op::UnlockTeammate,
        11 => Op::MilestoneEarned,
        12 => Op::AllowDiscovery,
        13 => Op::SetDiscovery { challenge: r.str()?, status: r.str()? },
        14 => Op::HideScreen,
        15 => Op::UnhideScreen,
        16 => Op::Show101 { title: r.str()?, description: r.str()? },
        17 => Op::ShowYesNo { title: r.str()?, description: r.str()? },
        18 => Op::LoadCareerPhoto { challenge: r.str()? },
        19 => Op::UnloadCareerPhoto(r.str()?),
        20 => Op::Teleport { locator: r.str()?, district: r.str()? },
        21 => Op::TeleportToChallenge(get_target(r)?),
        22 => Op::SetFlag { name: r.str()?, value: get_bool(r)? },
        23 => Op::Pick(r.str()?),
        24 => Op::If { cond: get_cond(r)?, then: get_ops(r)?, otherwise: get_ops(r)? },
        t => return Err(format!("bad op tag {t}")),
    })
}

fn put_graph(w: &mut Writer, g: &Graph) {
    w.u32(g.states.len() as u32);
    for (name, state) in &g.states {
        w.str(name);
        w.u32(state.events.len() as u32);
        for e in &state.events {
            w.str(&e.kind);
            put_opt(w, &e.args[0]);
            put_opt(w, &e.args[1]);
            w.u32(e.mask);
        }
        w.u32(state.on.len() as u32);
        for (message, ops) in &state.on {
            w.str(message);
            put_ops(w, ops);
        }
    }
}

fn get_graph(r: &mut Reader) -> Result<Graph, String> {
    let mut states = BTreeMap::new();
    for _ in 0..r.u32()? {
        let name = r.str()?;
        let n = r.u32()? as usize;
        let events = (0..n)
            .map(|_| Ok(Event { kind: r.str()?, args: [get_opt(r)?, get_opt(r)?], mask: r.u32()? }))
            .collect::<Result<Vec<_>, String>>()?;
        let mut on = BTreeMap::new();
        for _ in 0..r.u32()? {
            let message = r.str()?;
            on.insert(message, get_ops(r)?);
        }
        states.insert(name, State { events, on });
    }
    Ok(Graph { states })
}

/// `tools/career_dlc_names.py`'s output in an install (absent without DLC).
pub const DLC_NAMES: &str = "private/progression-dlc-names.json";

/// Renames the DLC graphs' states and handler messages that setup left as record keys (`Hash_...`: the DLC banks key
/// their `Name` field by its hash, which setup does not read) to their real names. Returns how many were renamed.
/// A graph's change-state ops already name their targets in plain text, so after this the DLC graphs start in
/// `initial` and run like the disc's.
pub fn apply_dlc_names(l: &mut Loaded, names: &BTreeMap<String, String>) -> usize {
    let mut renamed = 0;
    for graph in l.graphs.values_mut() {
        let states = std::mem::take(&mut graph.states);
        for (name, mut state) in states {
            let on = std::mem::take(&mut state.on);
            for (message, ops) in on {
                let message = match names.get(&message) {
                    Some(n) => {
                        renamed += 1;
                        n.clone()
                    }
                    None => message,
                };
                state.on.insert(message, ops);
            }
            let name = match names.get(&name) {
                Some(n) => {
                    renamed += 1;
                    n.clone()
                }
                None => name,
            };
            graph.states.insert(name, state);
        }
    }
    renamed
}

/// The names map of `tools/career_dlc_names.py` (`{"names": {"Hash_...": "name"}}`).
pub fn parse_dlc_names(json: &[u8]) -> Result<BTreeMap<String, String>, String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    if v["format"] != "skate-vita.progression-dlc-names" {
        return Err("not a progression-dlc-names file".into());
    }
    Ok(v["names"].as_object().ok_or("no names")?.iter().filter_map(|(k, n)| Some((k.clone(), n.as_str()?.to_owned()))).collect())
}

/// `progression::Loaded` as `career/progression.bin`.
pub fn encode_progression(l: &Loaded) -> Vec<u8> {
    let mut w = Writer::new(PROGRESSION_KIND);
    let p = &l.progression;
    w.u32(p.actions.len() as u32);
    for (key, a) in &p.actions {
        w.str(key);
        w.str(&a.id);
        put_opt(&mut w, &a.parent);
        w.u32(a.conditions.len() as u32);
        for c in &a.conditions {
            put_condition(&mut w, c);
        }
        put_opt(&mut w, &a.graph);
        put_bool(&mut w, a.record_fired);
    }
    w.u32(p.groups.len() as u32);
    for (key, members) in &p.groups {
        w.str(key);
        put_strs(&mut w, members.iter());
    }
    w.u32(p.challenge_rewards.len() as u32);
    for (key, c) in &p.challenge_rewards {
        w.str(key);
        put_reward(&mut w, &c.owned);
        put_reward(&mut w, &c.killed);
    }
    put_strs(&mut w, p.killable.iter());
    w.str(&p.config.milestone_parent);
    put_strs(&mut w, p.config.crossbar_gates.iter());
    w.u32(l.graphs.len() as u32);
    for (name, g) in &l.graphs {
        w.str(name);
        put_graph(&mut w, g);
    }
    w.u32(l.rewards.len() as u32);
    for (key, (kind, name)) in &l.rewards {
        w.str(key);
        w.u32(*kind);
        w.str(name);
    }
    w.u32(l.reward_text.len() as u32);
    for (key, t) in &l.reward_text {
        w.str(key);
        w.str(&t.title);
        w.str(&t.image);
        w.str(&t.description);
    }
    w.bytes
}

/// `career/progression.bin` back into `progression::Loaded`.
pub fn decode_progression(bytes: &[u8]) -> Result<Loaded, String> {
    decode_progression_with(bytes, false).map(|(l, _)| l)
}

/// skate_vita (Phase 5 C5): `progression.bin` with the graphs, challenge rewards and reward texts left encoded (those
/// maps of `Loaded` are empty): the career host on the Vita reads them through [`PackedProgression`].
pub fn decode_progression_packed(bytes: &[u8]) -> Result<(Loaded, PackedProgression), String> {
    decode_progression_with(bytes, true)
}

/// skate_vita (Phase 5 C5): a named section of `progression.bin` (graphs, challenge rewards, reward texts) kept as it is
/// in the file, with an index sorted by name hash: two blocks instead of the decoded map's thousands. An entry is decoded
/// each time it is asked for (the career asks on events, not per tick; the largest graph decodes in about 5 us).
#[derive(Clone, Debug)]
pub struct Packed<T> {
    bytes: Vec<u8>,
    /// (FNV-1a 64 of the name, offset of the entry's name in `bytes`), sorted.
    index: Vec<(u64, u32)>,
    get: fn(&mut Reader) -> Result<T, String>,
}

/// The graphs, packed.
pub type PackedGraphs = Packed<Graph>;

fn name_hash(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

impl<T> Packed<T> {
    fn new(get: fn(&mut Reader) -> Result<T, String>) -> Self {
        Self { bytes: Vec::new(), index: Vec::new(), get }
    }
    pub fn len(&self) -> usize {
        self.index.len()
    }
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }
    /// The bytes it keeps (section and index).
    pub fn heap_bytes(&self) -> usize {
        self.bytes.capacity() + self.index.capacity() * std::mem::size_of::<(u64, u32)>()
    }
    fn at(&self, offset: u32) -> Result<(String, T), String> {
        let mut r = Reader::raw(&self.bytes, offset as usize);
        Ok((r.str()?, (self.get)(&mut r)?))
    }
    /// The entry named `name`, decoded.
    pub fn decode(&self, name: &str) -> Option<T> {
        let h = name_hash(name);
        let first = self.index.partition_point(|e| e.0 < h);
        self.index[first..].iter().take_while(|e| e.0 == h).find_map(|e| match self.at(e.1) {
            Ok((n, v)) if n == name => Some(v),
            _ => None,
        })
    }
    pub fn contains(&self, name: &str) -> bool {
        let h = name_hash(name);
        let first = self.index.partition_point(|e| e.0 < h);
        self.index[first..].iter().take_while(|e| e.0 == h).any(|e| {
            Reader::raw(&self.bytes, e.1 as usize).str().is_ok_and(|n| n == name)
        })
    }
    /// Every entry in turn (for the load-time walks), decoded one at a time.
    pub fn for_each(&self, mut f: impl FnMut(&str, &T)) {
        for e in &self.index {
            if let Ok((n, v)) = self.at(e.1) {
                f(&n, &v);
            }
        }
    }
    /// Reads `count` entries (name, then the value) from `r` into this store; with `keep`, also returns them decoded.
    fn read(&mut self, r: &mut Reader, bytes: &[u8], count: u32, keep: bool) -> Result<BTreeMap<String, T>, String> {
        let mut out = BTreeMap::new();
        let start = r.position();
        for _ in 0..count {
            let offset = (r.position() - start) as u32;
            let name = r.str()?;
            let value = (self.get)(r)?;
            if keep {
                out.insert(name, value);
            } else {
                self.index.push((name_hash(&name), offset));
            }
        }
        if !keep {
            self.bytes = bytes[start..r.position()].to_vec();
            self.index.sort_unstable();
        }
        Ok(out)
    }
}

impl skate_core::career::graph::GraphSource for Packed<Graph> {
    fn graph(&self, name: &str) -> Option<std::borrow::Cow<'_, Graph>> {
        self.decode(name).map(std::borrow::Cow::Owned)
    }
}

/// skate_vita (Phase 5 C5): the parts of `progression.bin` the Vita keeps encoded (`Loaded`'s matching maps are
/// empty): the graphs, the challenge rewards (read when a result pays) and the reward texts (read when a reward screen
/// opens).
#[derive(Clone, Debug)]
pub struct PackedProgression {
    pub graphs: Packed<Graph>,
    pub challenge_rewards: Packed<ChallengeRewards>,
    pub reward_text: Packed<RewardText>,
}

impl PackedProgression {
    pub fn heap_bytes(&self) -> usize {
        self.graphs.heap_bytes() + self.challenge_rewards.heap_bytes() + self.reward_text.heap_bytes()
    }
}

fn get_challenge_rewards(r: &mut Reader) -> Result<ChallengeRewards, String> {
    Ok(ChallengeRewards { owned: get_reward(r)?, killed: get_reward(r)? })
}

fn get_reward_text(r: &mut Reader) -> Result<RewardText, String> {
    Ok(RewardText { title: r.str()?, image: r.str()?, description: r.str()? })
}

fn decode_progression_with(bytes: &[u8], pack: bool) -> Result<(Loaded, PackedProgression), String> {
    let mut packed = PackedProgression { graphs: Packed::new(get_graph), challenge_rewards: Packed::new(get_challenge_rewards),
        reward_text: Packed::new(get_reward_text) };
    let mut r = Reader::new(bytes, PROGRESSION_KIND)?;
    let mut actions = BTreeMap::new();
    for _ in 0..r.u32()? {
        let key = r.str()?;
        let id = r.str()?;
        let parent = get_opt(&mut r)?;
        let n = r.u32()? as usize;
        let conditions = (0..n).map(|_| get_condition(&mut r)).collect::<Result<Vec<_>, _>>()?;
        let graph = get_opt(&mut r)?;
        let record_fired = get_bool(&mut r)?;
        actions.insert(key, Action { id, parent, conditions, graph, record_fired });
    }
    let mut groups = BTreeMap::new();
    for _ in 0..r.u32()? {
        let key = r.str()?;
        groups.insert(key, get_strs(&mut r)?);
    }
    let count = r.u32()?;
    let challenge_rewards = packed.challenge_rewards.read(&mut r, bytes, count, !pack)?;
    let killable: BTreeSet<String> = get_strs(&mut r)?.into_iter().collect();
    let config = CareerConfig { milestone_parent: r.str()?, crossbar_gates: get_strs(&mut r)? };
    let count = r.u32()?;
    let graphs = packed.graphs.read(&mut r, bytes, count, !pack)?;
    let mut rewards = BTreeMap::new();
    for _ in 0..r.u32()? {
        let key = r.str()?;
        rewards.insert(key, (r.u32()?, r.str()?));
    }
    let count = r.u32()?;
    let reward_text = packed.reward_text.read(&mut r, bytes, count, !pack)?;
    r.done()?;
    Ok((Loaded { progression: Progression { actions, groups, challenge_rewards, killable, config }, graphs, rewards, reward_text }, packed))
}

// ---------------------------------------------------------------------------------------------------- index

pub const INDEX: &str = "private/career/index.bin";
const INDEX_KIND: &[u8; 4] = b"CIDX";

/// The family arrays of `challenges.json`, in the order of [`Family`].
pub const FAMILIES: [&str; 11] = ["challenges", "tutorials", "races", "contests", "follow_the_leaders", "own_the_lots", "films", "photos", "hall_of_meats", "one_ups",
    "otl_activities"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    OwnTheSpot,
    Tutorial,
    Race,
    Contest,
    FollowTheLeader,
    OwnTheLot,
    /// Films and anywhere films (Phase 5 CF).
    Film,
    /// Photos and anywhere photos (CF).
    Photo,
    HallOfMeat,
    OneUp,
    /// An own the lot activity (Phase 5 CL).
    LotActivity,
}

impl Family {
    pub const ALL: [Family; 11] = [Family::OwnTheSpot, Family::Tutorial, Family::Race, Family::Contest, Family::FollowTheLeader, Family::OwnTheLot,
        Family::Film, Family::Photo, Family::HallOfMeat, Family::OneUp, Family::LotActivity];
    /// Its array in `challenges.json`.
    pub fn array(self) -> &'static str {
        FAMILIES[self as usize]
    }
}

/// A span of [`CareerIndex::text`] (empty: none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub at: u32,
    pub len: u32,
}

/// What the game needs about a challenge before its row is read: where it signs up, how it shows, what it pays.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexEntry {
    pub id: Text,
    pub family: Family,
    /// The map, lowercase as the export spells most of them (own the spots write `DownTown`): compare ignoring case.
    pub map: Text,
    pub district: Text,
    /// `disc`, or the DLC package (`dlc:<big>`) the row came from; empty where the export does not say.
    pub source: Text,
    pub title_id: Text,
    pub description_id: Text,
    /// The row's `challenge_type`, if any.
    pub challenge_type: Option<i32>,
    /// The sign-up point (the row's `location`), if any.
    pub location: Option<[[f32; 4]; 4]>,
    pub sign_up_radius: f32,
    pub discovery_radius: f32,
    /// Has a killed it goal (progression `killable`).
    pub killable: bool,
}

/// `career/index.bin`: the entries sorted by id, every text in one buffer (two allocations resident).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CareerIndex {
    pub text: String,
    pub entries: Vec<IndexEntry>,
}

impl CareerIndex {
    pub fn str(&self, t: Text) -> &str {
        self.text.get(t.at as usize..(t.at + t.len) as usize).unwrap_or("")
    }
    pub fn find(&self, id: &str) -> Option<&IndexEntry> {
        self.entries.binary_search_by(|e| self.str(e.id).cmp(id)).ok().map(|i| &self.entries[i])
    }

    /// The index of `challenges.json` (`doc`), `killable` from the progression.
    pub fn build(doc: &serde_json::Value, killable: &BTreeSet<String>) -> Result<Self, String> {
        let mut rows: Vec<(String, Family, &serde_json::Value)> = Vec::new();
        for family in Family::ALL {
            for r in doc[family.array()].as_array().into_iter().flatten() {
                rows.push((r["id"].as_str().ok_or("a row without an id")?.to_owned(), family, r));
            }
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(w) = rows.windows(2).find(|w| w[0].0 == w[1].0) {
            return Err(format!("two rows with the id {}", w[0].0));
        }
        let mut index = CareerIndex::default();
        for (id, family, r) in rows {
            let opt = |k: &str| r.get(k).and_then(serde_json::Value::as_str).unwrap_or("");
            let map = opt("map").to_lowercase();
            let location = match r.get("location").filter(|l| !l.is_null()) {
                Some(l) => Some(matrix_of(l.get("matrix").ok_or("location without a matrix")?)?),
                None => None,
            };
            let radius = |k: &str| r.get(k).and_then(serde_json::Value::as_f64).map_or(0.0, |x| x as f32);
            let entry = IndexEntry {
                id: index.push(&id),
                family,
                map: index.push(&map),
                district: index.push(opt("district")),
                source: index.push(opt("source")),
                title_id: index.push(opt("title_id")),
                description_id: index.push(opt("description_id")),
                challenge_type: r.get("challenge_type").and_then(serde_json::Value::as_i64).map(|t| t as i32),
                location,
                sign_up_radius: radius("sign_up_radius"),
                discovery_radius: radius("discovery_radius"),
                killable: killable.contains(&id),
            };
            index.entries.push(entry);
        }
        index.text.shrink_to_fit();
        Ok(index)
    }

    fn push(&mut self, s: &str) -> Text {
        let t = Text { at: self.text.len() as u32, len: s.len() as u32 };
        self.text.push_str(s);
        t
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new(INDEX_KIND);
        w.str(&self.text);
        w.u32(self.entries.len() as u32);
        let text = |w: &mut Writer, t: Text| {
            w.u32(t.at);
            w.u32(t.len);
        };
        for e in &self.entries {
            text(&mut w, e.id);
            w.u32(e.family as u32);
            for t in [e.map, e.district, e.source, e.title_id, e.description_id] {
                text(&mut w, t);
            }
            match e.challenge_type {
                Some(t) => {
                    w.u32(1);
                    w.u32(t as u32);
                }
                None => w.u32(0),
            }
            match &e.location {
                Some(m) => {
                    w.u32(1);
                    m.iter().flatten().for_each(|x| w.u32(x.to_bits()));
                }
                None => w.u32(0),
            }
            w.u32(e.sign_up_radius.to_bits());
            w.u32(e.discovery_radius.to_bits());
            put_bool(&mut w, e.killable);
        }
        w.bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader::new(bytes, INDEX_KIND)?;
        let text = r.str()?;
        let n = r.u32()? as usize;
        let mut entries = Vec::with_capacity(n);
        let span = |r: &mut Reader| -> Result<Text, String> {
            let t = Text { at: r.u32()?, len: r.u32()? };
            if (t.at + t.len) as usize > text.len() {
                return Err("index text out of range".into());
            }
            Ok(t)
        };
        for _ in 0..n {
            let id = span(&mut r)?;
            let family = *Family::ALL.get(r.u32()? as usize).ok_or("bad family")?;
            let [map, district, source, title_id, description_id] = [span(&mut r)?, span(&mut r)?, span(&mut r)?, span(&mut r)?, span(&mut r)?];
            let challenge_type = if get_bool(&mut r)? { Some(r.u32()? as i32) } else { None };
            let location = if get_bool(&mut r)? {
                let mut m = [[0.0f32; 4]; 4];
                for x in m.iter_mut().flatten() {
                    *x = f32::from_bits(r.u32()?);
                }
                Some(m)
            } else {
                None
            };
            entries.push(IndexEntry {
                id,
                family,
                map,
                district,
                source,
                title_id,
                description_id,
                challenge_type,
                location,
                sign_up_radius: f32::from_bits(r.u32()?),
                discovery_radius: f32::from_bits(r.u32()?),
                killable: get_bool(&mut r)?,
            });
        }
        r.done()?;
        Ok(CareerIndex { text, entries })
    }
}

fn matrix_of(v: &serde_json::Value) -> Result<[[f32; 4]; 4], String> {
    let rows = v.as_array().filter(|a| a.len() == 4).ok_or("not a 4x4 matrix")?;
    let mut m = [[0.0; 4]; 4];
    for (i, row) in rows.iter().enumerate() {
        let row = row.as_array().filter(|a| a.len() == 4).ok_or("not a 4x4 matrix")?;
        for (j, x) in row.iter().enumerate() {
            m[i][j] = x.as_f64().ok_or("not a number")? as f32;
        }
    }
    Ok(m)
}

// ---------------------------------------------------------------------------------------------------- tables

pub const TABLES: &str = "private/career/tables.bin";
/// The districts' career photo billboards (`vita-bake billboards`): district -> [{texture, width, height, tier, challenge, slot}].
pub const BILLBOARDS: &str = "private/career/billboards.json";
/// The challenge trick groups (`objective_program::trick_groups`: group key to member trick keys), for the objectives'
/// DidSpecificTrickGroup reads (tutorials, contests).
pub const TRICK_GROUPS: &str = "private/career/trick_groups.bin";

pub type TrickGroupMap = std::collections::BTreeMap<u64, std::collections::BTreeSet<u64>>;

pub fn encode_trick_groups(groups: &TrickGroupMap) -> Vec<u8> {
    postcard::to_allocvec(groups).expect("trick groups encode")
}

pub fn decode_trick_groups(bytes: &[u8]) -> Result<TrickGroupMap, String> {
    postcard::from_bytes(bytes).map_err(|e| format!("trick groups: {e}"))
}

/// The challenges' free skate icons ([`crate::career_rows::encode_icons`]).
pub const ICONS: &str = "icons.bin";
/// The sign-up cards' cameras (tools/signup_cameras.py), `career_rows::encode_cameras`.
pub const CAMERAS: &str = "cameras.bin";
/// The places the career's graphs send the player to (tools/career_start_rows.py), `career_rows::encode_spots`.
pub const SPOTS: &str = "spots.bin";

/// A challenge's markers shown while it runs, for the families whose rows hold none ([`crate::career_rows::encode_markers`]).
pub fn markers_path(id: &str) -> String {
    format!("mk/{id}")
}

/// One challenge's row in the pack.
pub fn row_path(id: &str) -> String {
    format!("private/career/ch/{id}.bin")
}
/// A challenge AI line set in the pack (upstream reads `private/living_world/challenge_paths/<set>.bin`).
pub fn paths_path(set: &str) -> String {
    format!("private/career/paths/{set}.bin")
}
/// CTB2: the team tiers carry their challenge photo row (Phase 5 pin a9acadf6).
const TABLES_KIND: &[u8; 4] = b"CTB2";

/// The skater-collection rows the career reads at run time upstream (`career.rs`, `career_summary.rs`,
/// `teammate_presets.rs`, `challenge_objectives.rs`, the race host's map icons), so the Vita never loads the 10 MB
/// collections for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CareerTables {
    pub summary: Vec<SummaryRow>,
    pub reward_tabs: Vec<RewardTab>,
    pub tiers: BTreeMap<String, TierRow>,
    pub achievements: BTreeMap<String, AchievementRow>,
    pub presets: Vec<PresetRow>,
    pub morph_order: Vec<String>,
    pub trick_groups: BTreeMap<u64, BTreeSet<u64>>,
    pub map_icons: BTreeMap<String, MapIcon>,
}

/// The tier and achievement names the graphs use (upstream `career.rs` `graph_names`: the four team photo tiers, every
/// BrandTier and GrantAchievement op), sorted and unique.
pub fn graph_names(graphs: &BTreeMap<String, Graph>) -> (Vec<String>, Vec<String>) {
    fn walk(ops: &[Op], tiers: &mut Vec<String>, achievements: &mut Vec<String>) {
        for op in ops {
            match op {
                Op::BrandTier(t) => tiers.push(t.clone()),
                Op::GrantAchievement(a) => achievements.push(a.clone()),
                Op::If { then, otherwise, .. } => {
                    walk(then, tiers, achievements);
                    walk(otherwise, tiers, achievements);
                }
                _ => {}
            }
        }
    }
    let (mut tiers, mut achievements): (Vec<String>, Vec<String>) = ((1..5).map(|i| format!("040{i}_team_photo_teammate_{i}")).collect(), Vec::new());
    for state in graphs.values().flat_map(|g| g.states.values()) {
        state.on.values().for_each(|ops| walk(ops, &mut tiers, &mut achievements));
    }
    tiers.sort();
    tiers.dedup();
    achievements.sort();
    achievements.dedup();
    (tiers, achievements)
}

impl CareerTables {
    pub fn build(c: &crate::collections::Collections, graphs: &BTreeMap<String, Graph>) -> Self {
        let (tiers, achievements) = graph_names(graphs);
        CareerTables {
            summary: crate::career_summary::summary_rows(c),
            reward_tabs: crate::career_summary::reward_tabs(c),
            tiers: crate::career_summary::tier_rows(c, &tiers),
            achievements: crate::career_summary::achievement_rows(c, &achievements),
            presets: crate::teammate_presets::preset_rows(c),
            morph_order: crate::teammate_presets::morph_order(c),
            trick_groups: crate::objective_program::trick_groups(c),
            map_icons: crate::challenge_map::map_icons(c),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new(TABLES_KIND);
        w.u32(self.summary.len() as u32);
        for r in &self.summary {
            w.str(&r.key);
            put_bool(&mut w, r.milestone);
            w.str(&r.title);
            w.str(&r.icon);
            w.u32(r.order as u16 as u32);
            put_opt(&mut w, &r.action);
            put_strs(&mut w, r.groups.iter());
            match r.unlock {
                Some([k, n]) => {
                    w.u32(1);
                    w.u32(k);
                    w.u32(n);
                }
                None => w.u32(0),
            }
            r.flags.iter().for_each(|&f| put_bool(&mut w, f));
        }
        w.u32(self.reward_tabs.len() as u32);
        for t in &self.reward_tabs {
            w.str(&t.key);
            w.str(&t.title);
            put_bool(&mut w, t.list);
            w.u32(t.order as u16 as u32);
            w.u32(t.kinds.len() as u32);
            t.kinds.iter().for_each(|&k| w.u32(k));
        }
        w.u32(self.tiers.len() as u32);
        for (k, t) in &self.tiers {
            w.str(k);
            w.u32(t.bit);
            w.u32(t.kind);
            put_bool(&mut w, t.default_unlocked);
            w.u64(t.challenge.unwrap_or(0));
        }
        w.u32(self.achievements.len() as u32);
        for (k, a) in &self.achievements {
            w.str(k);
            w.u32(a.id);
            put_bool(&mut w, a.enabled);
        }
        w.u32(self.presets.len() as u32);
        for p in &self.presets {
            w.str(&p.key);
            w.u32(p.id);
            w.str(&p.name_text);
        }
        put_strs(&mut w, self.morph_order.iter());
        w.u32(self.trick_groups.len() as u32);
        for (g, members) in &self.trick_groups {
            w.u64(*g);
            w.u32(members.len() as u32);
            members.iter().for_each(|&m| w.u64(m));
        }
        w.u32(self.map_icons.len() as u32);
        for (k, m) in &self.map_icons {
            w.str(k);
            w.str(&m.texture);
            w.u32(m.max_distance.to_bits());
        }
        w.bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader::new(bytes, TABLES_KIND)?;
        let mut t = CareerTables::default();
        for _ in 0..r.u32()? {
            let key = r.str()?;
            let milestone = get_bool(&mut r)?;
            let title = r.str()?;
            let icon = r.str()?;
            let order = r.u32()? as u16 as i16;
            let action = get_opt(&mut r)?;
            let groups = get_strs(&mut r)?;
            let unlock = if get_bool(&mut r)? { Some([r.u32()?, r.u32()?]) } else { None };
            let flags = [get_bool(&mut r)?, get_bool(&mut r)?, get_bool(&mut r)?];
            t.summary.push(SummaryRow { key, milestone, title, icon, order, action, groups, unlock, flags });
        }
        for _ in 0..r.u32()? {
            let key = r.str()?;
            let title = r.str()?;
            let list = get_bool(&mut r)?;
            let order = r.u32()? as u16 as i16;
            let n = r.u32()? as usize;
            let kinds = (0..n).map(|_| r.u32()).collect::<Result<_, _>>()?;
            t.reward_tabs.push(RewardTab { key, title, list, order, kinds });
        }
        for _ in 0..r.u32()? {
            let k = r.str()?;
            t.tiers.insert(k, TierRow { bit: r.u32()?, kind: r.u32()?, default_unlocked: get_bool(&mut r)?, challenge: Some(r.u64()?).filter(|&k| k != 0) });
        }
        for _ in 0..r.u32()? {
            let k = r.str()?;
            t.achievements.insert(k, AchievementRow { id: r.u32()?, enabled: get_bool(&mut r)? });
        }
        for _ in 0..r.u32()? {
            t.presets.push(PresetRow { key: r.str()?, id: r.u32()?, name_text: r.str()? });
        }
        t.morph_order = get_strs(&mut r)?;
        for _ in 0..r.u32()? {
            let g = r.u64()?;
            let n = r.u32()? as usize;
            t.trick_groups.insert(g, (0..n).map(|_| r.u64()).collect::<Result<_, _>>()?);
        }
        for _ in 0..r.u32()? {
            let k = r.str()?;
            t.map_icons.insert(k, MapIcon { texture: r.str()?, max_distance: f32::from_bits(r.u32()?) });
        }
        r.done()?;
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SKATE3_ASSET_ROOT=<install>/assets`: the index and the tables of a real install survive their binary forms.
    #[test]
    #[ignore = "needs an install (challenges.json, progression.json, the skater collections)"]
    fn the_real_index_and_tables_round_trip() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("private/challenges.json")).unwrap()).unwrap();
        let l = crate::progression::parse(&std::fs::read_to_string(root.join("private/progression.json")).unwrap()).unwrap();
        let index = CareerIndex::build(&doc, &l.progression.killable).unwrap();
        let bytes = index.encode();
        assert_eq!(CareerIndex::decode(&bytes).unwrap(), index);
        assert!(index.find("tut_sksc_01").is_some_and(|e| e.family == Family::Tutorial));
        eprintln!("index.bin: {} entries, {} KiB", index.entries.len(), bytes.len() / 1024);
        let c = crate::collections::Collections::load(&root).unwrap();
        let tables = CareerTables::build(&c, &l.graphs);
        let bytes = tables.encode();
        assert_eq!(CareerTables::decode(&bytes).unwrap(), tables);
        eprintln!("tables.bin: {} KiB ({} summary rows, {} tabs, {} tiers, {} achievements, {} presets, {} trick groups, {} map icons)",
            bytes.len() / 1024, tables.summary.len(), tables.reward_tabs.len(), tables.tiers.len(), tables.achievements.len(),
            tables.presets.len(), tables.trick_groups.len(), tables.map_icons.len());
    }

    /// Every op, condition and target kind survives the round trip.
    #[test]
    fn progression_round_trips() {
        let named = |s: &str| s.to_owned();
        let ops = vec![
            Op::ChangeState { state: named("complete"), events: EventMode::Defer },
            Op::ArmAction(named("a")),
            Op::UnlockReward { reward: named("r"), big: true },
            Op::ActivateChallenge(named("c")),
            Op::DeactivateChallenge(named("c")),
            Op::ActivateGroup(named("g")),
            Op::BrandTier(named("t")),
            Op::GrantAchievement(named("x")),
            Op::SkateFeed(named("f")),
            Op::AutoSignUp(Target::Picked),
            Op::UnlockTeammate,
            Op::MilestoneEarned,
            Op::AllowDiscovery,
            Op::SetDiscovery { challenge: named("c"), status: named("s") },
            Op::HideScreen,
            Op::UnhideScreen,
            Op::Show101 { title: named("t"), description: named("d") },
            Op::ShowYesNo { title: named("t"), description: named("d") },
            Op::LoadCareerPhoto { challenge: named("c") },
            Op::UnloadCareerPhoto(named("c")),
            Op::Teleport { locator: named("l"), district: named("d") },
            Op::TeleportToChallenge(Target::Named(named("c"))),
            Op::SetFlag { name: named("f"), value: false },
            Op::Pick(named("p")),
            Op::If {
                cond: Cond::CompletionIs { challenge: named("c"), level: Completion::Killed },
                then: vec![Op::If { cond: Cond::FlagFalse(named("f")), then: vec![], otherwise: vec![Op::HideScreen] }],
                otherwise: vec![Op::If { cond: Cond::ReplyMatches, then: vec![], otherwise: vec![] }, Op::If { cond: Cond::PickedNone, then: vec![], otherwise: vec![] }],
            },
        ];
        let state = State {
            events: vec![Event { kind: named("NIS"), args: [Some(named("tut")), None], mask: 3 }],
            on: BTreeMap::from([(named("stateenter"), ops)]),
        };
        let mut l = Loaded::default();
        l.graphs.insert(named("g"), Graph { states: BTreeMap::from([(named("initial"), state)]) });
        l.progression.actions.insert(named("a"), Action {
            id: named("a"),
            parent: Some(named("p")),
            conditions: vec![
                Condition::BoardSales(5),
                Condition::GroupDone { group: named("g"), at_least: 2 },
                Condition::ChallengeDone(named("c")),
                Condition::Never,
                Condition::MoneyEarned(7),
                Condition::Money(8),
                Condition::Ignored(9),
            ],
            graph: Some(named("g")),
            record_fired: true,
        });
        l.progression.groups.insert(named("g"), vec![named("c")]);
        l.progression.challenge_rewards.insert(named("c"), ChallengeRewards {
            owned: Reward { money: 1, sales: 2, rewards: vec![named("r")] },
            killed: Reward::default(),
        });
        l.progression.killable.insert(named("c"));
        l.progression.config = CareerConfig { milestone_parent: named("m"), crossbar_gates: vec![named("x")] };
        l.rewards.insert(named("r"), (3, named("deck")));
        l.reward_text.insert(named("r"), RewardText { title: named("t"), image: named("i"), description: named("d") });
        assert_eq!(decode_progression(&encode_progression(&l)).unwrap(), l);
    }

    /// `SKATE3_ASSET_ROOT=<DLC install>/assets` with `progression-dlc-names.json`: after the renaming every graph has
    /// an `initial` state, and a new career runs the disc's starting graph (the first tutorial) once the DLC graphs
    /// before it have finished.
    #[test]
    #[ignore = "needs a DLC install with tools/career_dlc_names.py run"]
    fn a_new_career_with_dlc_reaches_the_first_tutorial() {
        use skate_core::career::graph::Request;
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let mut l = crate::progression::parse(&std::fs::read_to_string(root.join("private/progression.json")).unwrap()).unwrap();
        let names = parse_dlc_names(&std::fs::read(root.join(DLC_NAMES)).unwrap()).unwrap();
        let renamed = apply_dlc_names(&mut l, &names);
        eprintln!("renamed {renamed} names");
        let missing: Vec<&String> = l.graphs.iter().filter(|(_, g)| !g.states.contains_key("initial")).map(|(k, _)| k).collect();
        assert!(missing.is_empty(), "graphs without initial: {missing:?}");
        let mut career = skate_core::career::Career::default();
        let mut requests = career.start(&l.progression, &l.graphs);
        for _ in 0..16 {
            requests.extend(career.update(&l.progression, &l.graphs));
        }
        let started: Vec<&Request> = requests.iter().filter(|r| matches!(r, Request::GraphStarted(_))).collect();
        eprintln!("graphs started: {started:?}");
        assert!(requests.contains(&Request::ActivateChallenge("tut_sksc_01".into())), "{requests:?}");
        assert!(requests.contains(&Request::GraphStarted("starting_stategraph".into())));
    }

    /// `SKATE_PROGRESSION_JSON=<export>`: the real export survives the round trip unchanged.
    #[test]
    #[ignore = "needs a progression.json from setup"]
    fn the_real_progression_round_trips() {
        let path = std::env::var("SKATE_PROGRESSION_JSON").expect("SKATE_PROGRESSION_JSON");
        let l = crate::progression::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        let bytes = encode_progression(&l);
        eprintln!("progression.bin: {} KiB", bytes.len() / 1024);
        assert_eq!(decode_progression(&bytes).unwrap(), l);
    }
}
