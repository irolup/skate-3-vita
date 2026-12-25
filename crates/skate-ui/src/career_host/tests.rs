//! Phase 5 C5: the career host on synthetic data, and (data-gated) the baked `career.pak` against the PR's JSON path.
use super::*;
use skate_core::career::graph::{Event, Graph, Op, State};
use skate_core::career::{Action, CareerConfig, ChallengeRewards, Condition, Progression, Reward};
use std::collections::BTreeMap;

struct Game {
    unlocks: UnlockStore,
    brand: TeamBrand,
    stats: CareerStats,
}

impl Game {
    fn new() -> Self {
        Self { unlocks: UnlockStore::fresh_profile(), brand: TeamBrand::default(), stats: CareerStats::default() }
    }
    fn world(&mut self) -> World<'_> {
        World { unlocks: &mut self.unlocks, brand: &mut self.brand, stats: &mut self.stats }
    }
}

fn action(id: &str, conditions: Vec<Condition>, graph: Option<&str>, record_fired: bool) -> (String, Action) {
    (id.to_owned(), Action { id: id.to_owned(), parent: None, conditions, graph: graph.map(str::to_owned), record_fired })
}

fn state(ops: Vec<Op>, events: Vec<Event>) -> State {
    State { events, on: BTreeMap::from([("stateenter".to_owned(), ops)]) }
}

fn graph(states: Vec<(&str, State)>) -> Graph {
    let mut states: BTreeMap<String, State> = states.into_iter().map(|(n, s)| (n.to_owned(), s)).collect();
    states.entry("complete".into()).or_default();
    Graph { states }
}

fn change(to: &str, events: EventMode) -> Op {
    Op::ChangeState { state: to.into(), events }
}

/// A small career: `starting_action` (auto) runs a graph that activates `ots_a` and arms `spot_done`; owning `ots_a`
/// pays 10,000 sales and $500 and the `deck` reward; `spot_done` runs a graph whose `show` state plays an Execute
/// group (one achievement event) before it unlocks the `gvr` location; `milestone_01` at 15,000 sales.
fn data() -> Loaded {
    let mut progression = Progression {
        actions: BTreeMap::from([
            action("starting_action", vec![], Some("start_graph"), true),
            action("spot_done", vec![Condition::ChallengeDone("ots_a".into())], Some("spot_graph"), false),
            action("milestone_01", vec![Condition::BoardSales(15_000)], None, false),
        ]),
        config: CareerConfig { milestone_parent: "milestone_actions".into(), crossbar_gates: vec![] },
        ..Default::default()
    };
    progression.actions.get_mut("milestone_01").unwrap().parent = Some("milestone_actions".into());
    progression.actions.insert("milestone_actions".into(), Action { id: "milestone_actions".into(), ..Default::default() });
    progression.challenge_rewards.insert("ots_a".into(), ChallengeRewards {
        owned: Reward { money: 500, sales: 10_000, rewards: vec!["deck".into()] },
        killed: Reward { money: 0, sales: 2_500, rewards: vec![] },
    });
    progression.killable.insert("ots_a".into());
    let graphs = BTreeMap::from([
        ("start_graph".to_owned(), graph(vec![("initial", state(vec![Op::ActivateChallenge("ots_a".into()),
            Op::ArmAction("spot_done".into()), Op::ArmAction("milestone_01".into()), change("complete", EventMode::None)], vec![]))])),
        ("spot_graph".to_owned(), graph(vec![
            ("initial", state(vec![change("show", EventMode::None)], vec![])),
            ("show", state(vec![change("unlock", EventMode::Execute)],
                vec![Event { kind: "GrantAchievement".into(), args: [Some("first_spot".into()), None], mask: 0 }])),
            ("unlock", state(vec![Op::UnlockReward { reward: "gvr_unlock".into(), big: true }, change("complete", EventMode::None)], vec![])),
        ])),
    ]);
    let rewards = BTreeMap::from([
        ("deck".to_owned(), (5u32, "deck_item".to_owned())),
        ("gvr_unlock".to_owned(), (0u32, "dist_gvr".to_owned())),
    ]);
    Loaded { progression, graphs, rewards, reward_text: BTreeMap::new() }
}

fn tables() -> Vec<u8> {
    let mut t = CareerTables::default();
    t.achievements.insert("first_spot".into(), skate_core::career::achievements::AchievementRow { id: 7, enabled: true });
    t.encode()
}

fn host(game: &mut Game, saved: Option<&str>) -> CareerHost {
    CareerHost::load(&career_pack::encode_progression(&data()), &tables(), saved, None, "", &mut game.world()).unwrap()
}

#[test]
fn a_new_career_starts_activates_and_pays_into_the_team_brand_and_the_unlock_store() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    assert!(h.file.boot.pending, "a new career has its first challenge pending");
    assert_eq!(h.career.tracker.fired, ["starting_action"]);
    assert!(h.career.active.contains("ots_a"));
    assert_eq!(h.gate().map(|g| g.len()), Some(1), "gated by default (D1)");
    h.all_open = true;
    assert!(h.gate().is_none());
    h.message(&mut game.world(), CareerMessage::Result { challenge: "ots_a".into(), completion: Completion::Owned, reactivate: true });
    assert_eq!(game.brand.sales, [10_000, 0, 0, 0]);
    assert_eq!((game.brand.cash, game.brand.cash_earned), (500, 500));
    assert_eq!(game.stats.value(skate_core::team_brand::ROW_CASH_EARNED), 500.0, "earnings write career stats row 62");
    assert!(game.unlocks.has(UnlockKind::ClothingUnlock, "deck_item", false), "the paid reward is in our store");
    assert!(game.unlocks.has(UnlockKind::Locations, "dist_gvr", false), "the graph's reward too");
    assert_eq!(h.achievements.granted.keys().collect::<Vec<_>>(), ["first_spot"], "the Execute group played at once");
    assert!(h.career.runner.running.is_none());
    assert!(h.career.active.contains("ots_a"), "own the spot reactivates");
    assert!(h.career.unlocks.granted.is_empty(), "the PR's own store is not used");
}

#[test]
fn cash_spent_outside_the_career_is_what_the_career_sees() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    game.brand.spend(200, &mut game.stats); // a CAC purchase
    assert_eq!(h.take_facts(&game.brand).unwrap()[5], 300.0);
    assert!(h.take_facts(&game.brand).is_none(), "facts publish only on change");
    h.result(&mut game.world(), "ots_a", Completion::Killed, false);
    assert_eq!((game.brand.cash, game.brand.board_sales()), (300, 12_500), "the kill pays sales only; cash kept");
}

#[test]
fn starting_actions_arm_in_vault_hash_order() {
    let mut d = data();
    d.progression.actions.get_mut("starting_action").unwrap().graph = None;
    for id in ["dlc_sanitariumdlc_starting_action", "mmcn_starting_action", "dwmc_starting_action"] {
        let (k, a) = action(id, vec![Condition::Never], None, true);
        d.progression.actions.insert(k, a);
    }
    let mut game = Game::new();
    let h = CareerHost::load(&career_pack::encode_progression(&d), &tables(), None, None, "", &mut game.world()).unwrap();
    let start = h.log.iter().find(|l| l.starts_with("CAREER start")).unwrap();
    // lookup8: starting_action AEF8..., dwmc B872..., dlc_sanitariumdlc DF66..., mmcn E8AE...
    assert!(start.contains(r#"["starting_action", "dwmc_starting_action", "dlc_sanitariumdlc_starting_action", "mmcn_starting_action"]"#), "{start}");
}

#[test]
fn the_save_round_trips_and_keeps_counters_and_unlocks_out_of_its_authority() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    h.result(&mut game.world(), "ots_a", Completion::Killed, false);
    h.set_team_name("Shred Co");
    let text = h.take_save(&game.brand).unwrap();
    assert!(h.take_save(&game.brand).is_none(), "written only when changed");
    let mut again = host(&mut game, Some(&text));
    assert!(again.file.boot.pending, "still pending: the first world load queues the first challenge (C11)");
    assert_eq!(again.career.status, h.career.status);
    assert_eq!((again.career.tracker.armed.clone(), again.career.tracker.fired.clone()), (h.career.tracker.armed.clone(), h.career.tracker.fired.clone()));
    assert_eq!(again.career.active, h.career.active);
    assert_eq!(again.career.team.name, "Shred Co");
    assert!(!again.log.iter().any(|l| l.starts_with("CAREER start")), "fired starting actions do not run again");
    // The file's counters are a copy; the game's brand is the truth.
    let mut other = Game::new();
    other.brand.cash = 42;
    let o = CareerHost::load(&career_pack::encode_progression(&data()), &tables(), Some(&text), None, "", &mut other.world()).unwrap();
    assert_eq!(o.facts_now()[5], 42.0, "the game's brand, not the file's copy");
    let _ = again.take_save(&game.brand);
}

#[test]
fn a_quit_while_a_graph_waits_for_its_execute_group_resumes_after_loading() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    h.hold_execute = true;
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    let run = h.career.runner.running.clone().expect("the graph waits for its group");
    assert_eq!((run.graph.as_str(), run.state.as_str(), run.waiting.as_deref()), ("spot_graph", "show", Some("unlock")));
    assert!(!game.unlocks.has(UnlockKind::Locations, "dist_gvr", false));
    let text = h.take_save(&game.brand).unwrap(); // quit here
    let again = host(&mut game, Some(&text));
    assert!(again.career.runner.running.is_none(), "the resumed graph finished");
    assert!(game.unlocks.has(UnlockKind::Locations, "dist_gvr", false), "and granted its reward");
    // The held path itself: the game reports the group finished.
    let mut game2 = Game::new();
    let mut h2 = host(&mut game2, None);
    h2.hold_execute = true;
    h2.result(&mut game2.world(), "ots_a", Completion::Owned, false);
    h2.execute_finished(&mut game2.world());
    assert!(h2.career.runner.running.is_none() && game2.unlocks.has(UnlockKind::Locations, "dist_gvr", false));
}

#[test]
fn discovery_and_extras_grants_activate_and_a_new_career_resets_the_brand() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    h.message(&mut game.world(), CareerMessage::Discovered { challenge: "race_b".into() });
    h.message(&mut game.world(), CareerMessage::Activate { challenge: "Hash_E464A929BC793D07".into() });
    assert!(h.career.active.contains("race_b") && h.career.active.contains("Hash_E464A929BC793D07"));
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    game.unlocks.grant(UnlockKind::ClothingUnlock, "deck_item");
    assert!(game.unlocks.granted.len() > UnlockStore::fresh_profile().granted.len());
    h.new_career(&mut game.world());
    assert_eq!(game.brand, TeamBrand::default());
    assert!(h.career.status.is_empty() && h.file.boot.pending);
    assert_eq!(h.career.team.name, "MyTeamName", "retail's fresh team name (827CACF8)");
    assert_eq!(game.unlocks, UnlockStore::fresh_profile(), "clothes, places and skaters are locked again");
    assert_eq!(h.achievements.granted.len(), 1, "achievements stay");
}

#[test]
fn a_graph_allows_discovery_and_the_save_keeps_it_until_a_new_career() {
    let mut d = data();
    d.graphs.insert("spot_graph".into(), graph(vec![("initial", state(vec![Op::AllowDiscovery, change("complete", EventMode::None)], vec![]))]));
    let bytes = career_pack::encode_progression(&d);
    let mut game = Game::new();
    let mut h = CareerHost::load(&bytes, &tables(), None, None, "", &mut game.world()).unwrap();
    assert!(!h.discovery_allowed());
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    assert!(h.discovery_allowed());
    let saved = h.take_save(&game.brand).unwrap();
    let mut h = CareerHost::load(&bytes, &tables(), Some(&saved), None, "", &mut game.world()).unwrap();
    assert!(h.discovery_allowed());
    h.new_career(&mut game.world());
    assert!(!h.discovery_allowed());
    // A career saved before it was kept: the first billboard is done.
    h.result(&mut game.world(), "photo_anyw_11", Completion::Owned, false);
    assert!(h.discovery_allowed());
}

#[test]
fn a_question_waits_for_the_answer_and_the_graph_asks_the_game_to_sign_up_and_teleport() {
    use skate_core::career::graph::Target;
    let mut d = data();
    let exit = Graph { states: BTreeMap::from([
        ("initial".to_owned(), State { events: vec![], on: BTreeMap::from([
            ("stateenter".to_owned(), vec![Op::ShowYesNo { title: "T".into(), description: "D".into() }]),
            ("hudyes".to_owned(), vec![Op::Teleport { locator: "loc".into(), district: "dist_university".into() },
                Op::TeleportToChallenge(Target::Named("ftl_b".into())), Op::AutoSignUp(Target::Named("ftl_b".into())),
                change("complete", EventMode::None)]),
            ("hudno".to_owned(), vec![change("complete", EventMode::None)]),
        ]) }),
        ("complete".to_owned(), State::default()),
    ]) };
    d.graphs.insert("spot_graph".into(), exit);
    let mut game = Game::new();
    let mut h = CareerHost::load(&career_pack::encode_progression(&d), &tables(), None, None, "", &mut game.world()).unwrap();
    h.prompts_at_once = false;
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    assert_eq!(h.take_game_requests(), [GameRequest::Ask { title: "T".into(), description: "D".into() }]);
    assert!(h.career.runner.running.is_some(), "the graph waits for the answer");
    h.answer(&mut game.world(), true);
    assert_eq!(h.take_game_requests(), [GameRequest::Teleport { locator: "loc".into(), district: "dist_university".into() },
        GameRequest::SignUp { id: "ftl_b".into(), teleport: true }], "the teleport and the sign-up for one challenge are one request");
    assert!(h.career.runner.running.is_none());
}

/// `ftl_univ_03`'s shape: the sign-up is asked for first, the scene, the trip and the second scene are deferred.
#[test]
fn deferred_scenes_play_in_order_after_the_reward_cards_and_the_sign_up_waits_for_them() {
    use skate_core::career::graph::Target;
    let event = |kind: &str, a: &str, b: Option<&str>| Event { kind: kind.into(), args: [Some(a.into()), b.map(str::to_owned)], mask: 0 };
    let mut d = data();
    d.graphs.insert("spot_graph".into(), graph(vec![
        ("initial", state(vec![Op::AutoSignUp(Target::Named("film_b".into())), change("leave", EventMode::None)], vec![])),
        ("leave", state(vec![change("park", EventMode::Defer)],
            vec![event("NIS", "03_Leaves", None), event("GrantAchievement", "first_spot", None), event("TeleportLocalPlayer", "loc", Some("dist_startpark_progression"))])),
        ("park", state(vec![change("complete", EventMode::Defer)], vec![event("NIS", "park_intro", None)])),
    ]));
    let mut game = Game::new();
    let mut h = CareerHost::load(&career_pack::encode_progression(&d), &tables(), None, None, "", &mut game.world()).unwrap();
    h.plays_shows = true;
    let mut screens = RewardScreens { available: true, ..Default::default() };
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    assert!(h.next_show().is_none() && h.take_game_requests().is_empty(), "both wait behind the reward cards");
    h.update(&mut game.world(), true, &mut screens);
    assert!(screens.open.is_some() && h.next_show().is_none());
    while screens.open.is_some() {
        screens.accepted = true;
        h.update(&mut game.world(), true, &mut screens);
    }
    assert_eq!(h.next_show(), Some(&Show::Scene("03_Leaves".into())));
    assert!(h.take_game_requests().is_empty() && h.achievements.granted.is_empty(), "nothing overtakes the scene");
    h.show_done(&mut game.world());
    assert_eq!(h.achievements.granted.len(), 1);
    assert_eq!(h.next_show(), Some(&Show::Teleport { locator: "loc".into(), district: "dist_startpark_progression".into() }));
    h.show_done(&mut game.world());
    assert_eq!(h.next_show(), Some(&Show::Scene("park_intro".into())));
    assert!(h.take_game_requests().is_empty());
    h.show_done(&mut game.world());
    assert!(h.next_show().is_none());
    assert_eq!(h.take_game_requests(), [GameRequest::SignUp { id: "film_b".into(), teleport: false }]);
}

/// The billboards' shape: the graph waits for its group, and its rewards are on the summary, which opens after it.
#[test]
fn an_executed_scene_plays_before_the_reward_summary_and_then_its_graph_goes_on() {
    let mut d = data();
    d.graphs.get_mut("spot_graph").unwrap().states.get_mut("show").unwrap().events.insert(0, Event { kind: "NIS".into(), args: [Some("billboard_1".into()), None], mask: 0 });
    let mut game = Game::new();
    let mut h = CareerHost::load(&career_pack::encode_progression(&d), &tables(), None, None, "", &mut game.world()).unwrap();
    h.plays_shows = true;
    let mut screens = RewardScreens { available: true, ..Default::default() };
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    h.update(&mut game.world(), true, &mut screens);
    assert_eq!((h.next_show(), screens.open.is_none()), (Some(&Show::Scene("billboard_1".into())), true), "the scene first");
    assert!(!game.unlocks.has(UnlockKind::Locations, "dist_gvr", false));
    h.show_done(&mut game.world());
    assert!(h.next_show().is_none() && h.career.runner.running.is_none());
    assert!(game.unlocks.has(UnlockKind::Locations, "dist_gvr", false), "the graph went on");
    h.update(&mut game.world(), true, &mut screens);
    assert!(screens.open.is_some(), "then the summary");
}

#[test]
fn a_graphs_discovery_status_reaches_the_challenge_record() {
    let mut d = data();
    d.graphs.insert("spot_graph".into(), graph(vec![("initial", state(vec![
        Op::SetDiscovery { challenge: "race_b".into(), status: "Discovered".into() },
        Op::SetDiscovery { challenge: "ots_a".into(), status: "Mystery".into() },
        change("complete", EventMode::None)], vec![]))]));
    let mut game = Game::new();
    let mut h = CareerHost::load(&career_pack::encode_progression(&d), &tables(), None, None, "", &mut game.world()).unwrap();
    h.result(&mut game.world(), "ots_a", Completion::Owned, false);
    assert_eq!(h.challenge_record("race_b").2, 1);
    assert_eq!(h.challenge_record("ots_a").2, 0, "an unknown status changes nothing");
}

#[test]
fn the_team_screen_lists_the_joined_teammates_and_renames_them() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    assert_eq!(h.team_members("Me"), ["Me"]);
    h.career.team.unlock_teammate();
    h.career.team.unlock_teammate();
    assert_eq!(h.team_members("Me"), ["Me", "Teammate", "Teammate"]);
    h.set_teammate_name(2, "Ana");
    h.set_teammate_name(3, "ignored");
    assert_eq!(h.team_members("Me"), ["Me", "Teammate", "Ana"]);
    assert_eq!(h.career.team.teammates[1].name, "Ana");
}

#[test]
fn a_logo_taken_on_the_team_screen_is_the_careers_and_is_saved() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    assert_eq!(h.team_logo(), None);
    h.set_team_logo("logo_mongo");
    assert_eq!(h.team_logo().as_deref(), Some("logo_mongo"));
    let saved = h.take_save(&game.brand).expect("a logo dirties the save");
    let again = CareerHost::load(&career_pack::encode_progression(&data()), &tables(), Some(&saved), None, "", &mut Game::new().world()).unwrap();
    assert_eq!(again.team_logo().as_deref(), Some("logo_mongo"));
}

#[test]
fn a_new_careers_first_challenge_is_picked_once_by_the_world() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    assert_eq!(h.first_challenge(Some("dist_skateschool")).as_deref(), Some("tut_sksc_01"));
    assert!(!h.file.boot.pending, "the flag clears");
    assert_eq!(h.first_challenge(Some("dist_skateschool")), None, "only the first world load");
    h.new_career(&mut game.world());
    assert_eq!(h.first_challenge(Some("dist_downtown")).as_deref(), Some("ftl_univ_02"));
    h.new_career(&mut game.world());
    assert_eq!(h.first_challenge(None).as_deref(), Some("ftl_univ_02"));
}

#[test]
fn milestone_facts_follow_the_list_computed_at_load() {
    let mut game = Game::new();
    let mut h = host(&mut game, None);
    assert_eq!(h.take_facts(&game.brand).unwrap(), [0.0, 1.0, 0.0, 15_000.0, 0.0, 0.0]);
    h.result(&mut game.world(), "ots_a", Completion::Killed, false);
    game.brand.sales[2] = 3_000; // bonus sales from elsewhere still count
    let facts = h.take_facts(&game.brand).unwrap();
    assert_eq!(facts[4], 15_500.0);
    let mut page = ProfileData::default();
    h.profile(&game.unlocks, &game.brand, &mut page);
    assert_eq!(page.dots.len(), 1);
}

#[test]
fn the_reward_summary_view_always_has_a_milestone_span() {
    // The test career has one milestone at 15,000 sales. After owning the spot (10,000) the summary has a real span; with
    // the milestone gone (more sales than it asks) there is none, and the view hands the bar a finite one.
    for extra in [0u32, 20_000] {
        let mut game = Game::new();
        let mut h = host(&mut game, None);
        game.brand.sales[2] = extra;
        h.result(&mut game.world(), "ots_a", Completion::Owned, false);
        let mut screens = RewardScreens { available: true, ..Default::default() };
        h.update(&mut game.world(), true, &mut screens);
        assert_eq!(screens.open.map(|(_, i)| i), Some(0), "the summary opens");
        let view = &screens.view;
        assert!(view.next_milestone > view.prev_milestone, "{extra}: {} .. {}", view.prev_milestone, view.next_milestone);
        assert!(view.prev_milestone.is_finite() && view.next_milestone.is_finite());
        assert_eq!(view.total_sales, u64::from(extra) + 10_000);
        assert!(!view.tabs.is_empty() || !view.milestones.is_empty() || view.totals.sales_owned == 10_000);
        // A accepts it; with the movies absent it would close at once.
        screens.accepted = true;
        h.update(&mut game.world(), true, &mut screens);
        assert!(screens.open.is_none());
    }
}

/// Phase 5 C11b: a scripted career on the real graphs. Needs `SKATE_PROGRESSION_JSON=<install>/assets/private/progression.json`.
/// A new career: the first challenge, then every active challenge owned (and killed where it can be) in turn, the game's
/// questions answered Yes, the graphs' requests of the game recorded; saved and reloaded at three points, the reload
/// compared with the live career. Prints the request kinds that fired and those the baked graphs hold but nothing
/// reached.
#[test]
#[ignore = "data-gated: SKATE_PROGRESSION_JSON=<install>/assets/private/progression.json"]
fn a_scripted_career_on_the_real_graphs_fires_the_requests_and_survives_reloads() {
    let path = std::env::var("SKATE_PROGRESSION_JSON").expect("SKATE_PROGRESSION_JSON");
    let loaded = skate_data::progression::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let bytes = career_pack::encode_progression(&loaded);
    let mut game = Game::new();
    let mut h = CareerHost::load(&bytes, &tables(), None, None, "", &mut game.world()).unwrap();
    h.prompts_at_once = false;
    h.all_open = true;
    let mut seen: std::collections::BTreeSet<String> = Default::default();
    let mut game_asked: std::collections::BTreeSet<String> = Default::default();
    let mut shows: std::collections::BTreeSet<String> = Default::default();
    h.plays_shows = true;
    let mut screens = RewardScreens::default();
    assert!(h.file.boot.pending);
    assert_eq!(h.first_challenge(Some("dist_skateschool")).as_deref(), Some("tut_sksc_01"));
    assert!(!h.file.boot.pending);
    let mut reloads = 0;
    // The challenges the graphs sign the player up for: played next, as the game would.
    let mut follow: Vec<String> = Vec::new();
    let mut done: std::collections::BTreeSet<(String, bool)> = Default::default();
    for round in 0..400 {
        h.update(&mut game.world(), true, &mut screens);
        while let Some(show) = h.next_show() {
            shows.insert(format!("{show:?}"));
            h.show_done(&mut game.world());
        }
        for r in h.take_game_requests() {
            match r {
                GameRequest::Ask { .. } => {
                    game_asked.insert("Ask".into());
                    h.answer(&mut game.world(), true);
                }
                GameRequest::SignUp { id, teleport } => {
                    follow.push(id);
                    game_asked.insert(if teleport { "SignUp+teleport" } else { "SignUp" }.into());
                }
                GameRequest::Teleport { .. } => {
                    game_asked.insert("Teleport".into());
                }
            }
        }
        for line in h.log.drain(..) {
            if let Some(rest) = line.strip_prefix("CAREER ") {
                let kind: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
                seen.insert(kind);
            }
        }
        let next = follow.pop().filter(|id| !done.contains(&(id.clone(), false))).map(|id| (id, false)).or_else(|| h.career.active.iter().find_map(|id| {
            let killable = h.data.progression.killable.contains(id);
            let done_owned = done.contains(&(id.clone(), false));
            (!done_owned).then(|| (id.clone(), false)).or_else(|| (killable && !done.contains(&(id.clone(), true))).then(|| (id.clone(), true)))
        }));
        let Some((id, kill)) = next else { break };
        done.insert((id.clone(), kill));
        h.result(&mut game.world(), &id, if kill { Completion::Killed } else { Completion::Owned }, false);
        if matches!(round, 2 | 12 | 40) {
            let saved = h.take_save(&game.brand).expect("a result dirties the save");
            let mut other = Game::new();
            let again = CareerHost::load(&bytes, &tables(), Some(&saved), None, "", &mut other.world()).unwrap();
            assert_eq!(again.career.status, h.career.status, "round {round}: results");
            assert_eq!(again.career.active, h.career.active, "round {round}: the active list");
            assert_eq!(again.career.tracker.fired, h.career.tracker.fired, "round {round}: fired actions");
            assert_eq!(again.career.runner.flags, h.career.runner.flags, "round {round}: graph flags");
            assert!(!again.file.boot.pending, "round {round}: the first challenge stays done");
            reloads += 1;
        }
    }
    assert_eq!(reloads, 3);
    println!("shows: {shows:#?}");
    assert!(h.next_show().is_none() && h.career.deferred.is_empty() && h.career.runner.running.is_none());
    for scene in ["02_Reda_Passes_Baton", "03_Reda_Leaves_Shingo", "Create_start_intro", "04_Meet_Photographers", "billboard_1", "billboard_2", "billboard_3", "billboard_4", "billboard_5"] {
        assert!(shows.contains(&format!("{:?}", Show::Scene(scene.into()))), "{scene} never played");
    }
    assert!(h.discovery_allowed(), "the first billboard allows discovery");
    println!("career proof: {} results, {} requests seen: {seen:?}; asked of the game: {game_asked:?}", done.len(), seen.len());
    for k in ["UnlockReward", "ActivateChallenge", "BrandTier", "GrantAchievement", "MilestoneEarned", "AutoSignUp", "UnlockTeammate", "ShowYesNo", "Teleport", "AllowDiscovery", "HideScreen", "SkateFeed"] {
        assert!(seen.contains(k), "{k} never fired: {seen:?}");
    }
}

/// A saved career (`SKATE_CAREER_SAVE=<career.json>`, with `SKATE_PROGRESSION_JSON`): each challenge the graphs sign the
/// player up for, or the career chain's next active one, owned in turn until the milestones are armed; prints the steps,
/// the facts and the reward presentation.
#[test]
#[ignore = "data-gated: SKATE_PROGRESSION_JSON and SKATE_CAREER_SAVE"]
fn a_saved_career_reaches_its_milestones_along_the_chain() {
    let path = std::env::var("SKATE_PROGRESSION_JSON").expect("SKATE_PROGRESSION_JSON");
    let loaded = skate_data::progression::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let bytes = career_pack::encode_progression(&loaded);
    let saved = std::fs::read_to_string(std::env::var("SKATE_CAREER_SAVE").unwrap()).unwrap();
    let mut game = Game::new();
    game.brand.sales[0] = 32_500;
    game.brand.sales[1] = 1_875;
    let mut h = CareerHost::load(&bytes, &tables(), Some(&saved), None, "", &mut game.world()).unwrap();
    h.prompts_at_once = true;
    let mut screens = RewardScreens { available: true, ..Default::default() };
    println!("facts at load {:?}", h.take_facts(&game.brand));
    let chain = ["film_univ_09", "film_skpk_univ_01", "tut_skpk_01", "tut_skpk_02", "tut_skpk_03", "tut_skpk_04", "tut_skpk_05", "photo_univ_05"];
    let mut follow: Vec<String> = Vec::new();
    let mut milestone_card = false;
    for round in 0..40 {
        for _ in 0..4 {
            h.update(&mut game.world(), true, &mut screens);
            if let Some((s, i)) = screens.open {
                milestone_card |= s == skate_core::career::presentation::Screen::Milestone;
                if !h.career.status.contains_key("photo_univ_05") {
                    assert_eq!((screens.view.prev_milestone, screens.view.next_milestone), (0.0, 15_000.0), "before the cover");
                }
                println!("  screen {s:?} {i}: prev {} next {} sales {} big {:?}", screens.view.prev_milestone, screens.view.next_milestone,
                    screens.view.total_sales, screens.view.milestones.iter().map(|c| c.title.clone()).collect::<Vec<_>>());
                screens.accepted = true;
            }
        }
        for r in h.take_game_requests() {
            println!("  game request {r:?}");
            if let GameRequest::SignUp { id, .. } = r {
                follow.push(id);
            }
        }
        for line in h.log.drain(..) {
            println!("  {line}");
        }
        let armed = h.career.tracker.armed.iter().any(|a| a == "milestone_01_complete");
        let fired = h.career.tracker.fired.iter().any(|a| a == "milestone_01_complete");
        println!("round {round}: milestone_01 armed {armed} fired {fired}, facts {:?}", h.facts_now());
        let next = follow.pop().or_else(|| chain.iter().find(|c| h.career.active.contains(**c) && !h.career.status.contains_key(**c)).map(|s| s.to_string()));
        let Some(id) = next else { break };
        println!("== result {id} Owned");
        h.result(&mut game.world(), &id, Completion::Owned, false);
    }
    assert!(milestone_card, "the cover arms the milestones and milestone 1 shows its card");
}
