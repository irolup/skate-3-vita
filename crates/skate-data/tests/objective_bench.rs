//! Phase 5 C2 (P4): the objective evaluator ticked at 60 Hz on the exported groups, with a counting allocator.
//! Data-gated: `SKATE3_ASSET_ROOT=<install>/assets` (its `private/challenges.json`).
//!
//! The host here is a stand-in for the game's (upstream `challenge_objectives.rs` `Eval`), written so it allocates
//! nothing after the first tick: every allocation counted per tick is the core's (`Group::handle_with`, the
//! interpreter, the API). Each group runs a fixed script (skater facts, volume enters and exits, banked sequences,
//! tricks) and every event is folded into a hash, so an optimised evaluator can be proven to give the same results
//! (`OBJECTIVE_BENCH_EXPECT`). `BENCH_BY_NAME=1` dispatches API calls by name (upstream's way), `BENCH_NOOP_API=1`
//! answers them all false (timing only), `BENCH_TRACE=1` prints the messages that allocate, `BENCH_TICKS` sets the length.
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value as Json;
use skate_core::challenges::api::{FlowCommand, Func, ObjectiveApi, Resolved, SkaterFacts};
use skate_core::challenges::objectives::{Activation, Conditions, Context, Definition, Event, Group, Message, Objective, State, MASK_BYTES};
use skate_core::challenges::predicate::{condition, Program, Value};
use skate_data::objective_program::{program, Names};

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
/// Times the bench host restarted a group after AllComplete (each restart gives fresh record lists).
static RESTARTS: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

/// One group as the game holds it: the group, its programs (read-only) and the conditions' state.
struct Data {
    group: Group,
    programs: Programs,
    state: CondState,
}

struct Programs {
    rows: Vec<(Program, Option<Program>)>,
    failures: Vec<Vec<Option<Program>>>,
    hints: Vec<Vec<Option<Program>>>,
    names: Names,
    /// The API names resolved once (`BENCH_BY_NAME=1` dispatches by name instead, upstream's way).
    funcs: Vec<Option<Func>>,
    volumes: Vec<(String, u64)>,
}

struct CondState {
    vars: Vec<Vec<Value>>,
    globals: Vec<Value>,
}

fn activation(mode: u64) -> Activation {
    match mode {
        4 => Activation::Wipeout,
        5 => Activation::Sequence,
        _ => Activation::Immediate,
    }
}

fn rows_of(list: Option<&Json>, names: &mut Names) -> Result<Vec<Option<Program>>, String> {
    list.and_then(Json::as_array).map_or(Ok(Vec::new()), |rows| {
        rows.iter().map(|r| r.get("condition").filter(|c| !c.is_null()).map(|c| program(c, names)).transpose()).collect()
    })
}

/// Every `DISTRICT|name` literal in the rows, as the challenge's volumes (ids from 1).
fn volumes_in(json: &Json, out: &mut Vec<(String, u64)>) {
    match json {
        Json::String(s) if s.contains('|') => {
            let name = s.rsplit('|').next().unwrap_or(s).to_owned();
            if !out.iter().any(|(n, _)| *n == name) {
                let id = out.len() as u64 + 1;
                out.push((name, id));
            }
        }
        Json::Array(a) => a.iter().for_each(|v| volumes_in(v, out)),
        Json::Object(o) => o.values().for_each(|v| volumes_in(v, out)),
        _ => {}
    }
}

/// `BENCH_FROM_PACK=1`: the groups are built from the career pack's rows (`career_rows::build`: programs compiled at
/// bake time, one name table per challenge) instead of compiling the JSON here.
fn from_pack() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("BENCH_FROM_PACK").is_ok())
}

/// One objective set of a pack row as the bench's group (the row's file-wide names).
fn load_pack(file: &skate_data::career_rows::ChallengeFile, set: &skate_data::career_rows::ObjectiveSet, json_rows: &[Json]) -> Result<Data, String> {
    if !set.unported.is_empty() {
        return Err(format!("unported API {:?}", set.unported));
    }
    let names = Names { api: file.api.clone(), vars: file.vars.clone(), globals: file.globals.clone() };
    let mut volumes = Vec::new();
    let mut definitions = Vec::new();
    let (mut programs, mut failures, mut hints) = (Vec::new(), Vec::new(), Vec::new());
    for o in &set.rows {
        let mut mask = [false; MASK_BYTES];
        for (i, on) in o.triggers.iter().take(MASK_BYTES).enumerate() {
            mask[i] = *on;
        }
        definitions.push(Definition { activation: activation(u64::from(o.activation)), mask, failure_first: o.failure_first, completes_group: o.completes_all });
        programs.push((o.condition.clone(), o.points_valid.clone()));
        let mut f: Vec<Option<Program>> = o.failures.iter().map(|r| r.condition.clone()).collect();
        f.extend(o.failures_inline.iter().map(|r| r.condition.clone()));
        failures.push(f);
        hints.push(o.hints.iter().map(|r| r.condition.clone()).collect());
    }
    // The volumes numbered as the JSON mode numbers them (the bench script enters them by index).
    for r in json_rows {
        volumes_in(r, &mut volumes);
    }
    let vars = vec![vec![Value::Nil; names.vars.len()]; set.rows.len()];
    let globals = vec![Value::Nil; names.globals.len()];
    Ok(Data {
        group: Group::new(definitions),
        programs: Programs { rows: programs, failures, hints, funcs: names.api.iter().map(|n| Func::of(n)).collect(), names, volumes },
        state: CondState { vars, globals },
    })
}

/// The group of `rows`, or why the game would refuse it (a row that does not load, an unported API).
fn load(rows: &[Json]) -> Result<Data, String> {
    let mut names = Names::default();
    let mut programs = Vec::new();
    let (mut failures, mut hints) = (Vec::new(), Vec::new());
    let mut definitions = Vec::new();
    let mut volumes = Vec::new();
    for r in rows {
        let c = program(r.get("condition").ok_or("no condition")?, &mut names)?;
        let p = r.get("points_valid").filter(|p| !p.is_null()).map(|p| program(p, &mut names)).transpose()?;
        programs.push((c, p));
        let mut f = rows_of(r.get("failures"), &mut names)?;
        f.extend(rows_of(r.get("failures_inline"), &mut names)?);
        failures.push(f);
        hints.push(rows_of(r.get("hints"), &mut names)?);
        let mut mask = [false; MASK_BYTES];
        for (i, on) in r.get("triggers").and_then(Json::as_array).into_iter().flatten().take(MASK_BYTES).enumerate() {
            mask[i] = on.as_bool().unwrap_or(false);
        }
        definitions.push(Definition {
            activation: activation(r.get("activation").and_then(Json::as_u64).unwrap_or(0)),
            mask,
            failure_first: r.get("failure_first").and_then(Json::as_bool).unwrap_or(false),
            completes_group: false,
        });
        volumes_in(r, &mut volumes);
    }
    let unported: Vec<&String> = names.api.iter().filter(|n| !skate_core::challenges::api::ported(n)).collect();
    if !unported.is_empty() {
        return Err(format!("unported API {unported:?}"));
    }
    let vars = vec![vec![Value::Nil; names.vars.len()]; rows.len()];
    let globals = vec![Value::Nil; names.globals.len()];
    Ok(Data {
        group: Group::new(definitions),
        programs: Programs { rows: programs, failures, hints, funcs: names.api.iter().map(|n| Func::of(n)).collect(), names, volumes },
        state: CondState { vars, globals },
    })
}

/// `BENCH_NOOP_API=1`: every API call answers false (timing only: the interpreter and the group without the API).
fn noop_api() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("BENCH_NOOP_API").is_ok())
}

fn by_name() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("BENCH_BY_NAME").is_ok())
}

struct Noop;
impl skate_core::challenges::predicate::Api for Noop {
    fn call(&mut self, _func: u16, _args: &[Value]) -> Result<Value, skate_core::challenges::predicate::Error> {
        Ok(Value::Bool(false))
    }
}

fn trick_key(name: &str) -> u64 {
    skate_data::attrib_hash::hash(name)
}

/// The host's per-message state, kept between messages so it allocates nothing after the first tick.
#[derive(Default)]
struct Scratch {
    statuses: Vec<State>,
    flow: Vec<FlowCommand>,
    inside: Vec<u64>,
    tricks_this_frame: Vec<u64>,
    tricks_began: Vec<u64>,
    events: Vec<Event>,
}

struct Eval<'a> {
    p: &'a Programs,
    c: &'a mut CondState,
    s: &'a mut Scratch,
    skater: SkaterFacts,
    groups: &'a BTreeMap<u64, BTreeSet<u64>>,
}

impl Eval<'_> {
    fn run(&mut self, program: &Program, i: usize, o: &Objective, ctx: Context, default: bool) -> bool {
        let volumes = &self.p.volumes;
        let lookup = move |arg: &str| {
            let name = arg.rsplit('|').next().unwrap_or(arg);
            volumes.iter().find(|(n, _)| n == name).map(|(_, id)| *id)
        };
        let mut api = ObjectiveApi {
            names: &self.p.names.api,
            objective: o,
            ctx,
            volume: &lookup,
            inside: &self.s.inside,
            statuses: &self.s.statuses,
            flow: &mut self.s.flow,
            skater: self.skater,
            tricks_this_frame: &self.s.tricks_this_frame,
            tricks_began: &self.s.tricks_began,
            trick_groups: self.groups,
            key: &trick_key,
            dmos: &skate_core::challenges::api::NO_DMOS,
        };
        if noop_api() {
            return condition(program, &mut Noop, &mut self.c.vars[i], &mut self.c.globals, default);
        }
        if by_name() {
            return condition(program, &mut api, &mut self.c.vars[i], &mut self.c.globals, default);
        }
        condition(program, &mut Resolved { api: &mut api, funcs: &self.p.funcs }, &mut self.c.vars[i], &mut self.c.globals, default)
    }

    fn first_row(&mut self, rows: &[Option<Program>], i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        rows.iter().enumerate().find_map(|(row, p)| p.as_ref().filter(|p| self.run(p, i, o, ctx, false)).map(|_| row))
    }
}

impl Conditions for Eval<'_> {
    fn completion(&mut self, i: usize, o: &Objective, ctx: Context) -> bool {
        let p = self.p;
        self.run(&p.rows[i].0, i, o, ctx, true)
    }
    fn points_valid(&mut self, i: usize, o: &Objective, ctx: Context) -> bool {
        let p = self.p;
        p.rows[i].1.as_ref().is_some_and(|program| self.run(program, i, o, ctx, false))
    }
    fn failure(&mut self, i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        let p = self.p;
        self.first_row(p.failures.get(i)?, i, o, ctx)
    }
    fn hint(&mut self, i: usize, o: &Objective, ctx: Context) -> Option<usize> {
        let p = self.p;
        self.first_row(p.hints.get(i)?, i, o, ctx)
    }
}

fn fold(h: &mut u64, v: u64) {
    *h = (*h ^ v).wrapping_mul(0x100000001B3);
}

fn event_code(e: &Event) -> u64 {
    match *e {
        Event::Activated(i) => 1 << 32 | i as u64,
        Event::Completed(i) => 2 << 32 | i as u64,
        Event::Failed(i) => 3 << 32 | i as u64,
        Event::FailureCondition { objective, row } => 4 << 32 | (objective as u64) << 16 | row as u64,
        Event::Hint { objective, row } => 5 << 32 | (objective as u64) << 16 | row as u64,
        Event::LeftScoringBoundary(i) => 6 << 32 | i as u64,
        Event::AllComplete => 7 << 32,
    }
}

/// The host's `handle`: records first, then the group, then the flow commands the conditions asked for.
fn handle(d: &mut Data, s: &mut Scratch, skater: SkaterFacts, groups: &BTreeMap<u64, BTreeSet<u64>>, message: Message, h: &mut u64, count: &mut u64) {
    let before = ALLOCS.load(Ordering::Relaxed);
    handle_inner(d, s, skater, groups, message, h, count);
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *TRACE.get_or_init(|| std::env::var_os("BENCH_TRACE").is_some()) {
        let n = ALLOCS.load(Ordering::Relaxed) - before;
        if n > 0 {
            eprintln!("BENCH_TRACE {message:?}: {n} allocations");
        }
    }
}

fn handle_inner(d: &mut Data, s: &mut Scratch, skater: SkaterFacts, groups: &BTreeMap<u64, BTreeSet<u64>>, message: Message, h: &mut u64, count: &mut u64) {
    match message {
        Message::TriggerEnter { volume } if !s.inside.contains(&volume) => s.inside.push(volume),
        Message::TriggerExit { volume } => s.inside.retain(|&v| v != volume),
        _ => {}
    }
    s.statuses.clear();
    s.statuses.extend(d.group.objectives.iter().map(|o| o.state));
    let mut events = std::mem::take(&mut s.events);
    events.clear();
    {
        let mut eval = Eval { p: &d.programs, c: &mut d.state, s: &mut *s, skater, groups };
        d.group.handle_into(message, &mut eval, &mut events);
    }
    for k in 0..s.flow.len() {
        match s.flow[k] {
            FlowCommand::Activate(i) => d.group.activate(i, &mut events),
            FlowCommand::Deactivate(i) => d.group.deactivate(i),
            FlowCommand::Reset(i) => d.group.reset(i, true),
            _ => {}
        }
    }
    s.flow.clear();
    for e in &events {
        fold(h, event_code(e));
        *count += 1;
    }
    if events.contains(&Event::AllComplete) {
        RESTARTS.fetch_add(1, Ordering::Relaxed);
        d.group.reset_all();
        events.clear();
        d.group.activate_all(&mut events);
    }
    s.events = events;
}

/// The scripted 60 Hz session on one group: (allocations per tick after warm-up, ns per tick, event hash, events).
fn session(d: &mut Data, ticks: u64, groups: &BTreeMap<u64, BTreeSet<u64>>) -> (f64, f64, u64, u64) {
    let mut s = Scratch::default();
    let (mut h, mut events) = (0xcbf29ce484222325u64, 0u64);
    d.group.activate_all(&mut Vec::new());
    let tricks = [trick_key("kickflip"), trick_key("ollie"), trick_key("fiftyfifty"), trick_key("manual")];
    let volume_ids: Vec<u64> = d.programs.volumes.iter().map(|v| v.1).collect();
    let mut warm = (0, std::time::Instant::now());
    for t in 0..ticks {
        if t == 120 {
            warm = (ALLOCS.load(Ordering::Relaxed), std::time::Instant::now());
        }
        let phase = t % 240;
        let skater = SkaterFacts {
            in_air: (t / 30) % 3 == 1,
            grinding: (t / 45) % 4 == 2,
            on_board: (t / 300) % 5 != 4,
            off_board: (t / 300) % 5 == 4,
            on_ground: (t / 30) % 3 != 1,
            in_sequence: phase < 200,
            sequence_completed: phase == 200,
            air_completed: t % 90 == 60,
            manual: (phase < 120).then_some((t % 2 == 0, phase as f32 / 60.0)),
            triggers: [(t % 60) as f32 / 60.0, ((t + 30) % 60) as f32 / 60.0],
            right_stick_y: ((t % 50) as f32 - 25.0) / 25.0,
            ..SkaterFacts::default()
        };
        s.tricks_this_frame.clear();
        s.tricks_began.clear();
        if t % 50 == 25 {
            s.tricks_began.push(tricks[(t / 50) as usize % 4]);
        }
        if t % 50 == 40 {
            s.tricks_this_frame.push(tricks[(t / 50) as usize % 4]);
        }
        if !volume_ids.is_empty() {
            let v = volume_ids[(t / 37) as usize % volume_ids.len()];
            if t % 37 == 0 {
                handle(d, &mut s, skater, groups, Message::TriggerEnter { volume: v }, &mut h, &mut events);
            }
            if t % 37 == 30 {
                handle(d, &mut s, skater, groups, Message::TriggerExit { volume: v }, &mut h, &mut events);
            }
        }
        if t % 50 == 40 {
            handle(d, &mut s, skater, groups, Message::TrickDone { key: tricks[(t / 50) as usize % 4] }, &mut h, &mut events);
        }
        if phase == 200 {
            handle(d, &mut s, skater, groups, Message::SequenceComplete { score: (t % 7000) as i32, clean: t % 3 != 0 }, &mut h, &mut events);
            handle(d, &mut s, skater, groups, Message::SequenceBegin, &mut h, &mut events);
        }
        if t % 90 == 60 {
            handle(d, &mut s, skater, groups, Message::AirCompleted, &mut h, &mut events);
        }
        handle(d, &mut s, skater, groups, Message::Tick { gated: false }, &mut h, &mut events);
    }
    let n = (ticks - 120) as f64;
    ((ALLOCS.load(Ordering::Relaxed) - warm.0) as f64 / n, warm.1.elapsed().as_nanos() as f64 / n, h, events)
}

/// The bench set `id` (`<challenge>` or `<challenge>/<owned|killed>`) from the challenge's pack row.
fn pack_set(c: &Json, id: &str) -> Result<Data, String> {
    use skate_data::career_rows::{build, Row};
    let (challenge, kind) = id.split_once('/').map_or((id, None), |(a, b)| (a, Some(b)));
    let (family, row) = ["tutorials", "follow_the_leaders", "challenges"]
        .iter()
        .find_map(|f| c[*f].as_array()?.iter().find(|r| r["id"] == challenge).map(|r| (*f, r)))
        .ok_or("no row")?;
    let file = build(family, row)?;
    let json_rows: Vec<Json> = match kind {
        None => row["objectives"].as_array().cloned().unwrap_or_default(),
        Some(k) => row["objectives"][k].as_array().cloned().unwrap_or_default(),
    };
    let set = match (&file.row, kind) {
        (Row::Tutorial(t), None) => &t.objectives,
        (Row::FollowTheLeader(f), Some("owned")) => &f.owned,
        (Row::FollowTheLeader(f), Some("killed")) => &f.killed,
        (Row::OwnTheSpot(o), Some("owned")) => o.owned.as_ref().ok_or("no owned set")?,
        (Row::OwnTheSpot(o), Some("killed")) => o.killed.as_ref().ok_or("no killed set")?,
        _ => return Err("no such set".into()),
    };
    load_pack(&file, set, &json_rows)
}

#[test]
#[ignore = "bench; requires SKATE3_ASSET_ROOT=<install>/assets"]
fn objective_evaluator_bench() {
    let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
    let c: Json = serde_json::from_slice(&std::fs::read(root.join("private/challenges.json")).unwrap()).unwrap();
    let groups = BTreeMap::new();
    let ticks: u64 = std::env::var("BENCH_TICKS").ok().and_then(|t| t.parse().ok()).unwrap_or(10_000);
    let mut sets: Vec<(String, Vec<Json>)> = Vec::new();
    for t in c["tutorials"].as_array().unwrap() {
        sets.push((t["id"].as_str().unwrap().to_owned(), t["objectives"].as_array().cloned().unwrap_or_default()));
    }
    for f in c["follow_the_leaders"].as_array().unwrap() {
        for (kind, rows) in f["objectives"].as_object().into_iter().flatten() {
            if let Some(rows) = rows.as_array() {
                sets.push((format!("{}/{kind}", f["id"].as_str().unwrap()), rows.clone()));
            }
        }
    }
    for o in c["challenges"].as_array().unwrap() {
        for kind in ["owned", "killed"] {
            if let Some(rows) = o["objectives"][kind].as_array() {
                sets.push((format!("{}/{kind}", o["id"].as_str().unwrap()), rows.clone()));
            }
        }
    }
    let mut total = 0u64;
    let (mut worst_ns, mut worst_id) = (0.0f64, String::new());
    for (id, rows) in &sets {
        let loaded = if from_pack() { pack_set(&c, id) } else { load(rows) };
        match loaded {
            Ok(mut d) => {
                RESTARTS.store(0, Ordering::Relaxed);
                let (allocs, ns, h, events) = session(&mut d, ticks, &groups);
                let restarts = RESTARTS.load(Ordering::Relaxed);
                fold(&mut total, h);
                if ns > worst_ns {
                    (worst_ns, worst_id) = (ns, id.clone());
                }
                let rows_n: usize = d.programs.failures.iter().chain(&d.programs.hints).map(Vec::len).sum::<usize>() + d.programs.rows.len();
                eprintln!("OBJECTIVE_BENCH {id:24} programs {rows_n:3} | {allocs:7.2} allocs/tick | {ns:8.0} ns/tick | events {events:6} | restarts {restarts:5} | hash {h:016x}");
            }
            Err(e) => eprintln!("OBJECTIVE_BENCH {id:24} refused: {e}"),
        }
    }
    eprintln!("OBJECTIVE_BENCH all groups: hash {total:016x}; heaviest {worst_id} {worst_ns:.0} ns/tick");
    // `OBJECTIVE_BENCH_EXPECT=<hash>`: the hash the PR's own evaluator gave on the same export and ticks (pin 06f27a5c,
    // the no-DLC install, 10,000 ticks: 3afe6b3b2b5def97). The optimised evaluator must give the same events.
    if let Ok(expect) = std::env::var("OBJECTIVE_BENCH_EXPECT") {
        assert_eq!(format!("{total:016x}"), expect.trim(), "the evaluator's events differ from the PR's");
    }
}
