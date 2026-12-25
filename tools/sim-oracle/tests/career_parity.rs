//! Phase 5 C5: the career host on the baked `career.pak` against the upstream way of running the PR's career (its JSON
//! loader, the whole graph map, presentation answered at once): a scripted list of results must give the same
//! statuses, tracker lists, active list, tiers, flags, counters and unlocks.
//!
//! Data-gated: `CAREER_PAK=<folder with career.pak>`, `PROGRESSION_JSON=<install>/assets/private/progression.json`
//! (the same install), and for a DLC install `CAREER_DLC_NAMES=<install>/assets/private/progression-dlc-names.json`.
use skate_core::career::graph::{EventMode, Request};
use skate_core::career::{Career, Effect};
use skate_core::career_stats::CareerStats;
use skate_core::challenges::Completion;
use skate_core::team_brand::TeamBrand;
use skate_core::unlocks::{UnlockKind, UnlockStore};
use skate_data::career_pack;
use skate_data::progression::Loaded;
use skate_ui::career_host::{CareerHost, World};
use std::collections::{BTreeMap, BTreeSet};

fn grant(data: &Loaded, granted: &mut BTreeSet<(u32, String)>, reward: &str) {
    if let Some((k, n)) = data.rewards.get(reward).filter(|(_, n)| !n.is_empty()) {
        granted.insert((*k, n.clone()));
    }
}

fn settle(c: &mut Career, data: &Loaded, granted: &mut BTreeSet<(u32, String)>, mut requests: Vec<Request>) {
    let (p, g) = (&data.progression, &data.graphs);
    for _ in 0..256 {
        if requests.is_empty() {
            break;
        }
        let mut next = Vec::new();
        let mut execute = false;
        for r in requests {
            if let Request::UnlockReward { reward, .. } = &r {
                grant(data, granted, reward);
            }
            if let Request::Events { mode: EventMode::Execute, graph, state, .. } = &r {
                execute |= g.get(graph).and_then(|x| x.states.get(state)).is_some_and(|s| !s.events.is_empty());
            }
            let reply = match &r {
                Request::Show101 { .. } => Some(("hudcomplete", None)),
                Request::ShowYesNo { .. } => Some(("hudyes", None)),
                Request::LoadCareerPhoto { request, .. } => Some(("challengeteambrandimagecomplete", Some(*request))),
                _ => None,
            };
            if let Some((m, req)) = reply {
                next.extend(c.deliver(m, req, p, g));
            }
        }
        next.extend(c.update(p, g));
        if execute {
            next.extend(c.events_finished(p, g));
        }
        requests = next;
    }
}

fn upstream_reference(data: &Loaded, tiers: &BTreeMap<String, skate_core::career::team::TierRow>, results: &[(String, Completion)])
    -> (Career, BTreeSet<(u32, String)>) {
    let (p, g) = (&data.progression, &data.graphs);
    let mut c = Career::default();
    c.team.apply_defaults(tiers); // upstream `apply`
    let mut granted = BTreeSet::new();
    let parents: BTreeSet<&str> = p.actions.values().filter_map(|a| a.parent.as_deref()).collect();
    let mut auto: Vec<&String> = p.actions.iter().filter(|(k, a)| a.record_fired && !parents.contains(k.as_str())).map(|(k, _)| k).collect();
    auto.sort_by_key(|id| skate_data::attrib_hash::numeric_key(id));
    let effects: Vec<Effect> = auto.into_iter().flat_map(|id| c.arm(id, p)).collect();
    let r = c.drive(effects, p, g);
    settle(&mut c, data, &mut granted, r);
    for (id, completion) in results {
        // As upstream `skip_start`: the actions waiting for a gate are armed first.
        if p.config.crossbar_gates.contains(id) {
            let waiting: Vec<String> = p.actions.iter()
                .filter(|(k, a)| a.conditions.iter().any(|x| matches!(x, skate_core::career::Condition::ChallengeDone(gg) if gg == id))
                    && !c.tracker.armed.contains(*k) && !c.tracker.fired.contains(*k))
                .map(|(k, _)| k.clone()).collect();
            for k in &waiting {
                let e = c.arm(k, p);
                let r = c.drive(e, p, g);
                settle(&mut c, data, &mut granted, r);
            }
        }
        let effects = c.challenge_result(id, *completion, p);
        c.settle_active(id, *completion, false);
        for e in &effects {
            if let Effect::Paid { rewards, .. } = e {
                rewards.iter().for_each(|r| grant(data, &mut granted, r));
            }
        }
        let r = c.drive(effects, p, g);
        settle(&mut c, data, &mut granted, r);
    }
    (c, granted)
}

#[test]
#[ignore = "data-gated; CAREER_PAK and PROGRESSION_JSON"]
fn the_baked_career_plays_like_the_prs_json_path() {
    let (Some(pak), Some(json)) = (std::env::var_os("CAREER_PAK"), std::env::var_os("PROGRESSION_JSON")) else { return };
    let pack = std::fs::read(std::path::Path::new(&pak).join("career.pak")).unwrap();
    let files: BTreeMap<String, std::sync::Arc<[u8]>> = vita_pack::files::from_pack(&pack).unwrap().into_iter().collect();
    let mut reference = skate_data::progression::parse(&std::fs::read_to_string(json).unwrap()).unwrap();
    if let Some(names) = std::env::var_os("CAREER_DLC_NAMES") {
        let names = career_pack::parse_dlc_names(&std::fs::read(names).unwrap()).unwrap();
        career_pack::apply_dlc_names(&mut reference, &names);
    }
    let (mut unlocks, mut brand, mut stats) = (UnlockStore::fresh_profile(), TeamBrand::default(), CareerStats::default());
    let mut w = World { unlocks: &mut unlocks, brand: &mut brand, stats: &mut stats };
    let started = std::time::Instant::now();
    let mut h = CareerHost::load(&files[career_pack::PROGRESSION], &files[career_pack::TABLES], None, None, "", &mut w).unwrap();
    let load_ms = started.elapsed().as_secs_f64() * 1000.0;
    let gates = h.data().progression.config.crossbar_gates.clone();
    let mut results: Vec<(String, Completion)> =
        gates.iter().filter(|g| !h.career.status.contains_key(*g)).map(|g| (g.clone(), Completion::Owned)).collect();
    h.skip_start(&mut w);
    // 60 rewarded challenges in name order, every fourth killed; the presentation runs between results.
    let mut worst = 0.0f64;
    for (i, id) in h.rewarded_challenges().into_iter().filter(|c| !gates.contains(c)).take(60).enumerate() {
        let completion = if i % 4 == 3 { Completion::Killed } else { Completion::Owned };
        let t = std::time::Instant::now();
        h.result(&mut w, &id, completion, false);
        h.update(&mut w, true, &mut Default::default());
        worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
        results.push((id, completion));
    }
    let tables = career_pack::CareerTables::decode(&files[career_pack::TABLES]).unwrap();
    let (reference_career, granted) = upstream_reference(&reference, &tables.tiers, &results);
    assert_eq!(h.career.status, reference_career.status);
    assert_eq!(h.career.tracker, reference_career.tracker);
    assert_eq!(h.career.active, reference_career.active);
    assert_eq!(h.career.team.tiers, reference_career.team.tiers);
    assert_eq!(h.career.runner.flags, reference_career.runner.flags);
    assert_eq!(w.brand.board_sales(), reference_career.counters.board_sales());
    assert_eq!(u64::from(w.brand.cash), reference_career.counters.money);
    for (k, n) in &granted {
        let kind = UnlockKind::from_index(*k).unwrap();
        assert!(w.unlocks.has(kind, n, false), "{} {n}: granted by the reference, not by the host", kind.name());
    }
    // The save round trip on real data.
    let text = h.take_save(w.brand).unwrap();
    let again = CareerHost::load(&files[career_pack::PROGRESSION], &files[career_pack::TABLES], Some(&text), None, "", &mut w).unwrap();
    assert_eq!((&again.career.status, &again.career.tracker, &again.career.active), (&h.career.status, &h.career.tracker, &h.career.active));
    eprintln!("CAREER_PARITY {} results: board sales {}, cash {}, {} armed, {} fired, {} active, {} unlocks, {} achievements, \
               flags {}; load {load_ms:.1} ms, worst result {worst:.2} ms (PC), save {} KiB",
        results.len(), w.brand.board_sales(), w.brand.cash, h.career.tracker.armed.len(), h.career.tracker.fired.len(),
        h.career.active.len(), granted.len(), h.achievements.granted.len(), h.career.runner.flags.len(), text.len() / 1024);
}
