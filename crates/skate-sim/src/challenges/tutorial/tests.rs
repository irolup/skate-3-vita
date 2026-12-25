use super::*;
use crate::challenges::VolumeEvent;
use skate_core::presentation::Event as PEvent;
use skate_data::career_rows::{EventRow, Objective, ObjectiveSet, Start, Tutorial as Row_};
use skate_data::objective_program::{program, Names};

fn m(x: f32) -> [[f32; 4]; 4] {
    [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [x, 0., 0., 1.]]
}

pub(crate) fn file(intro: EventList) -> ChallengeFile {
    let mut names = Names::default();
    let mut gate = vec![false; 14];
    gate[12] = true;
    let condition = program(
        &serde_json::json!({"locals": 0, "body": [{"return": {"api": "ObjectiveTrigger.IsInVolume",
            "args": [{"lit": "1"}, {"lit": "DIST_SkateSchool|tut_test_gate_01"}]}}]}),
        &mut names,
    )
    .unwrap();
    ChallengeFile {
        version: skate_data::career_rows::VERSION,
        id: "tut_test".into(),
        objects: Vec::new(),
        api: names.api,
        vars: names.vars,
        globals: names.globals,
        row: skate_data::career_rows::Row::Tutorial(Row_ {
            dmos: Vec::new(),
            start: Start { locator: "s".into(), matrix: m(50.) },
            location: Start { locator: "l".into(), matrix: m(50.) },
            spawn_offboard: true,
            persistent: false,
            ignore_initial_reposition: None,
            intro,
            outro: EventList::Count(0),
            restart: EventList::Count(3),
            locators: vec![("loc_a".into(), m(70.))],
            volumes: Vec::new(),
            park_layout: None,
            objectives: ObjectiveSet {
                flow: [0, 1],
                requirement: 0,
                rows: vec![Objective {
                    key: "tut_test_0".into(),
                    condition,
                    points_valid: None,
                    triggers: gate,
                    activation: 1,
                    failures: Vec::new(),
                    failures_inline: Vec::new(),
                    failure_first: false,
                    hints: Vec::new(),
                    title_id: None,
                    title_arg: None,
                    target: 0,
                    completes_all: false, master: false,
                    markers: Vec::new(),
                    highlight: None,
                    display_in_hud: true,
                }],
                unported: Vec::new(),
            },
        }),
    }
}

const GATE: u64 = 9;

fn run(intro: EventList) -> (TutorialRun, Presenter) {
    (TutorialRun::new(file(intro), vec![("tut_test_gate_01".into(), GATE)], Default::default()).unwrap(), Presenter::default())
}

fn extras(distance: f32) -> Extras {
    Extras { distance, end_choice: None, dt: 1.0 / 60.0 }
}

fn step(r: &mut TutorialRun, p: &mut Presenter, facts: &ChallengeFacts, distance: f32) -> Vec<Action> {
    r.step(facts, &extras(distance), p).into_iter().filter(|a| !matches!(a, Action::ShowHud(..))).collect()
}

fn facts(entered: &[u64], pending: bool) -> ChallengeFacts {
    ChallengeFacts {
        state_id: 100,
        teleport_pending: pending,
        volumes: entered.iter().map(|&volume| VolumeEvent { volume, entered: true }).collect(),
        ..Default::default()
    }
}

#[test]
fn a_tutorial_teleports_runs_its_objective_and_finishes_owned() {
    let (mut r, mut p) = run(EventList::Count(2));
    let actions = step(&mut r, &mut p, &facts(&[], false), 30.0);
    assert!(matches!(actions.as_slice(), [Action::Teleport { offboard: true, .. }]), "{actions:?}");
    assert!(step(&mut r, &mut p, &facts(&[], true), 0.0).is_empty(), "waits for the arrival");
    assert!(step(&mut r, &mut p, &facts(&[], false), 0.0).is_empty(), "arrived, objective running");
    let mut done = step(&mut r, &mut p, &facts(&[GATE], false), 0.0);
    for _ in 0..240 {
        done.extend(step(&mut r, &mut p, &facts(&[], false), 0.0));
    }
    assert_eq!(done, [Action::OpenEndDialog], "waits in the end dialog");
    let mut pick = extras(0.0);
    pick.end_choice = Some(skate_core::challenges::end_dialog::Action::Continue);
    let mut done: Vec<Action> = r.step(&facts(&[], false), &pick, &mut p);
    for _ in 0..240 {
        done.extend(step(&mut r, &mut p, &facts(&[], false), 0.0));
    }
    let done: Vec<Action> = done.into_iter().filter(|a| !matches!(a, Action::ShowHud(..))).collect();
    assert_eq!(done, [Action::Finished(Completion::Owned)]);
}

#[test]
fn the_objective_hud_shows_on_arrival_and_the_owned_it_banner_at_the_end() {
    let (mut r, mut p) = run(EventList::Count(2));
    let mut all = r.step(&facts(&[], false), &extras(30.0), &mut p);
    all.extend(r.step(&facts(&[], true), &extras(0.0), &mut p));
    all.extend(r.step(&facts(&[], false), &extras(0.0), &mut p));
    assert!(all.contains(&Action::ShowHud(Hud::Objective, true)), "{all:?}");
    let mut done = r.step(&facts(&[GATE], false), &extras(0.0), &mut p);
    for _ in 0..240 {
        done.extend(r.step(&facts(&[], false), &extras(0.0), &mut p));
    }
    assert!(done.contains(&Action::ShowHud(Hud::OwnedIt, true)), "{done:?}");
}

#[test]
fn the_intro_plays_on_the_manager_before_the_teleport_and_cleanup_removes_it() {
    let wait = |s: &str| PEvent { kind: "Wait".into(), args: [Some(s.into()), None], mask: 0 };
    let intro = EventList::Events(vec![EventRow { kind: "Wait".into(), args: [Some("1".into()), None], mask: 0 }]);
    let (mut r, mut p) = run(intro);
    assert!(step(&mut r, &mut p, &facts(&[], false), 30.0).is_empty());
    assert_eq!(p.manager.playing(), Some("tut_test/intro"));
    for _ in 0..50 {
        assert!(step(&mut r, &mut p, &facts(&[], false), 30.0).is_empty(), "the intro holds the start");
    }
    let mut actions = Vec::new();
    for _ in 0..20 {
        actions.extend(step(&mut r, &mut p, &facts(&[], false), 30.0));
    }
    assert!(matches!(actions.as_slice(), [Action::Teleport { .. }]), "{actions:?}");
    assert_eq!(p.manager.playing(), None);
    p.manager.start(Group { id: "tut_test/obj0/hint0".into(), owner: "tut_test".into(), events: vec![wait("9")] });
    r.abandon(&mut p);
    assert_eq!(p.manager.playing(), None, "the tutorial's groups leave with it");
}

fn event(kind: &str, arg: &str) -> EventRow {
    EventRow { kind: kind.into(), args: [Some(arg.into()), None], mask: 0 }
}

#[test]
fn a_presentation_teleport_goes_to_the_rows_locator_and_waits_for_the_arrival() {
    let intro = EventList::Events(vec![event("TeleportLocalPlayer", "loc_a"), event("Wait", "0.05")]);
    let (mut r, mut p) = run(intro);
    let actions = step(&mut r, &mut p, &facts(&[], false), 30.0);
    assert!(matches!(actions.as_slice(), [Action::Teleport { matrix, offboard: true }] if matrix[3][0] == 70.0), "{actions:?}");
    assert_eq!(p.manager.playing(), Some("tut_test/intro"), "the event waits for the move");
    step(&mut r, &mut p, &facts(&[], true), 30.0);
    assert_eq!(p.manager.playing(), Some("tut_test/intro"), "still moving");
    for _ in 0..10 {
        step(&mut r, &mut p, &facts(&[], false), 30.0);
    }
    assert_eq!(p.manager.playing(), None, "arrived: the Wait ran and the intro ended");
}

#[test]
fn a_locator_the_row_does_not_have_is_done_at_once() {
    let intro = EventList::Events(vec![event("TeleportLocalPlayer", "missing")]);
    let (mut r, mut p) = run(intro);
    let actions = step(&mut r, &mut p, &facts(&[], false), 30.0);
    assert!(!actions.iter().any(|a| matches!(a, Action::Teleport { matrix, .. } if matrix[3][0] == 70.0)), "{actions:?}");
    step(&mut r, &mut p, &facts(&[], false), 30.0);
    assert_eq!(p.manager.playing(), None);
}

#[test]
fn pin_pause_and_input_restriction_hold_until_the_cleanup() {
    let intro = EventList::Events(vec![event("PinLocalPlayer", ""), event("PauseSim", ""), event("EnableInputRestriction", "6"),
        event("DisableUseSessionMarker", ""), event("Wait", "5")]);
    let (mut r, mut p) = run(intro);
    step(&mut r, &mut p, &facts(&[], false), 30.0);
    assert!(p.player_pinned());
    assert_eq!(p.marker_blocks(), (false, true));
    {
        let mut s = p.sim.lock().unwrap();
        assert_eq!(s.pause_ops, [true]);
        assert_eq!(s.input_mask, 6);
        // The director applies the requests each tick.
        s.pause_ops.clear();
        s.paused = true;
    }
    r.abandon(&mut p);
    assert!(!p.player_pinned(), "the cleanup unpins");
    let s = p.sim.lock().unwrap();
    assert_eq!(s.input_mask, 0, "and clears the restriction");
    assert_eq!(s.pause_ops.last(), Some(&false), "and drops the pause");
}

#[test]
fn objectives_wait_while_the_world_is_paused_unless_told_to_evaluate() {
    let (mut r, mut p) = run(EventList::Count(2));
    step(&mut r, &mut p, &facts(&[], false), 30.0);
    step(&mut r, &mut p, &facts(&[], true), 0.0);
    step(&mut r, &mut p, &facts(&[], false), 0.0);
    p.sim.lock().unwrap().world_paused = true;
    let mut done = step(&mut r, &mut p, &facts(&[GATE], false), 0.0);
    for _ in 0..240 {
        done.extend(step(&mut r, &mut p, &facts(&[], false), 0.0));
    }
    assert!(done.is_empty(), "paused: the gate is not seen {done:?}");
    p.sim.lock().unwrap().eval_while_paused = true;
    let mut done = step(&mut r, &mut p, &facts(&[GATE], false), 0.0);
    for _ in 0..240 {
        done.extend(step(&mut r, &mut p, &facts(&[], false), 0.0));
    }
    assert_eq!(done, [Action::OpenEndDialog], "EvaluateObjectivesWhileSimPaused lets it complete");
}
