use super::*;
use crate::challenges::{Banked, VolumeEvent};
use skate_core::challenges::ots::{HudComponent, State, TargetText};
use skate_data::career_rows::{Objective, ObjectiveSet, Start, Volume};
use skate_data::objective_program::{program, Names};

pub(crate) const BOUNDARY: u64 = 0x0008_B0CD_03E3_8706;
const SCORING: u64 = 0x0008_B0CD_03E3_8707;
pub(crate) const SPOT: u64 = 0x0008_B0CD_03E3_8708;

#[test]
fn only_a_landed_line_through_the_spot_counts() {
    let mut o = Objectives { requirement: 1000, evaluating: true, ..Default::default() };
    assert_eq!(o.bank(5000, false), None);
    o.spot_entered = true;
    assert_eq!(o.bank(5000, true), None);
    assert!(!o.spot_entered);
    o.spot_entered = true;
    assert_eq!(o.bank(400, false), Some(Event::NotEnoughPoints { points: 400 }));
    o.reset();
    o.spot_entered = true;
    assert_eq!(o.bank(1200, false), Some(Event::AllObjectivesComplete { points: 1200 }));
}

#[test]
fn nothing_counts_while_scoring_is_off() {
    let mut o = Objectives { requirement: 1000, spot_entered: true, ..Default::default() };
    assert_eq!(o.bank(5000, false), None);
}

fn listing(id: &str, x: f32, radius: f32) -> Listing {
    let m = |x: f32| [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [x, 0., 0., 1.]];
    Listing {
        id: id.into(),
        title_id: String::new(),
        description_id: String::new(),
        description_arg: 0,
        objectives_enabled: false,
        challenge_type: Some(OWN_THE_SPOT_TYPE),
        location: m(x),
        sign_up_radius: radius,
        discovery_radius: 100.0,
        owned_points: 1000,
        killed_points: 1500,
        killable: true,
        boundary: ArmedVolume::from_row(&Volume::default()),
        tutorial: false,
        race: false,
        contest: false,
        ftl: false,
        hom: false,
        one_up: false,
        anywhere: false,
        otl: false,
        team_size: None,
    }
}

#[test]
fn own_the_spot_signs_up_in_the_ots_overlay_state() {
    let mut c = listing("a", 0., 10.);
    assert_eq!(c.sign_up_state(), 5);
    c.challenge_type = Some(3);
    assert_eq!(c.sign_up_state(), 1);
    c.challenge_type = None;
    assert_eq!(c.sign_up_state(), 5, "family fallback");
}

#[test]
fn every_sign_up_sphere_holding_the_skater_lists_in_retail_order() {
    let mut spot = listing("s", 6., 10.);
    spot.challenge_type = Some(CREATE_A_SPOT_TYPE);
    let list = [listing("a", 0., 10.), spot, listing("b", 12., 10.), listing("c", 40., 10.)];
    let ids = |p: [f32; 3]| in_sign_up(list.iter(), p).into_iter().map(|c| c.id.as_str()).collect::<Vec<_>>();
    assert_eq!(ids([9., 0., 0.]), ["b", "a", "s"], "others reversed, create-a-spot last (b851)");
    assert_eq!(ids([20., 0., 0.]), ["b"]);
    assert!(ids([25., 0., 0.]).is_empty());
}

/// The shape of retail's own the spot rows (b840): the spot (mode 5, byte 1, EnteredVolume, PointsValid
/// IsSequenceNewlyCompletePoints) and the points objective (bytes 1 and 4, group points >= requirement).
fn rows(names: &mut Names) -> ObjectiveSet {
    let mut spot_triggers = vec![false; 14];
    spot_triggers[1] = true;
    let mut points_triggers = spot_triggers.clone();
    points_triggers[4] = true;
    let json = |v: serde_json::Value, names: &mut Names| program(&v, names).unwrap();
    ObjectiveSet {
        flow: [0, 1],
        requirement: 0,
        rows: vec![
            Objective {
                key: "ots_a_0".into(),
                condition: json(serde_json::json!({"locals": 0, "body": [{"return": {"api": "ObjectiveTrigger.EnteredVolume",
                    "args": [{"lit": "1"}, {"lit": "DIST_DownTown|ots_a_spotvolume_01"}]}}]}), names),
                points_valid: Some(json(serde_json::json!({"locals": 0, "body": [{"return": {"api": "ObjectivePoints.IsSequenceNewlyCompletePoints", "args": []}}]}), names)),
                triggers: spot_triggers,
                activation: 5,
                failures: Vec::new(),
                failures_inline: Vec::new(),
                failure_first: false,
                hints: Vec::new(),
                title_id: None,
                title_arg: None,
                display_in_hud: true, target: 0, completes_all: false, master: false, markers: Vec::new(), highlight: None,
            },
            Objective {
                key: "global_points_objective".into(),
                condition: json(serde_json::json!({"locals": 0, "body": [{"return": {"cmp": "ge", "args": [
                    {"api": "GetGroupAccumulatedPoints", "args": []}, {"api": "GetGroupPointsRequirement", "args": []}]}}]}), names),
                points_valid: None,
                triggers: points_triggers,
                activation: 0,
                failures: Vec::new(),
                failures_inline: Vec::new(),
                failure_first: false,
                hints: Vec::new(),
                master: true,
                title_id: None,
                title_arg: None,
                display_in_hud: true, target: 0, completes_all: false, markers: Vec::new(), highlight: None,
            },
        ],
        unported: Vec::new(),
    }
}

fn volume(id: u64, name: &str) -> Volume {
    Volume { name: name.into(), id, half_extents: [5.0, 5.0, 5.0], axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], ..Default::default() }
}

pub(crate) fn file(with_rows: bool) -> ChallengeFile {
    let mut names = Names::default();
    let owned = with_rows.then(|| rows(&mut names));
    let m = |x: f32| [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [x, 0., 0., 1.]];
    ChallengeFile {
        version: skate_data::career_rows::VERSION,
        id: "ots_a".into(),
        objects: Vec::new(),
        api: names.api,
        vars: names.vars,
        globals: names.globals,
        row: Row::OwnTheSpot(OwnTheSpot {
            description_arg: 0,
            objectives_enabled: false,
            boundary: volume(BOUNDARY, "ots_a_boundary"),
            scoring: volume(SCORING, "ots_a_scoring"),
            spot: volume(SPOT, "ots_a_spotvolume_01"),
            start: Start { locator: "start".into(), matrix: m(0.) },
            location: Start { locator: "loc".into(), matrix: m(0.) },
            owned_points: 1000,
            killed_points: 1500,
            out_of_bounds_time: Some(10),
            owned_display_time: Some(3.0),
            killed_display_time: Some(5.0),
            return_to_area_message: None,
            owned,
            killed: None,
        }),
    }
}

pub(crate) fn banked(score: i32, wiped_out: bool) -> Banked {
    Banked { score, wiped_out, tricks: [0; crate::scoring_runtime::SEQUENCE_CATEGORIES], flipped: false }
}

pub(crate) fn facts(volumes: &[(u64, bool)], lines: &[Banked]) -> ChallengeFacts {
    ChallengeFacts {
        volumes: volumes.iter().map(|&(volume, entered)| VolumeEvent { volume, entered }).collect(),
        banked: lines.to_vec(),
        ..Default::default()
    }
}

fn started(with_rows: bool) -> (OtsRun, RunOutput) {
    let (mut run, armed) = OtsRun::new(&file(with_rows), 100.0, 0, true, Default::default()).unwrap();
    assert_eq!(armed.iter().map(|v| v.id).collect::<Vec<_>>(), [BOUNDARY, SCORING, SPOT]);
    let mut out = RunOutput::default();
    run.step(&ChallengeFacts::default(), &mut Presenter::default(), &mut out);
    assert_eq!(run.state(), State::ChallengeRunning, "{:?}", out.log);
    assert_eq!(out.teleport, Some(run.start_matrix()), "the run teleports the player to the start");
    (run, out)
}

fn run_seconds(run: &mut OtsRun, seconds: f32, out: &mut RunOutput) {
    for _ in 0..(seconds * 60.0) as u32 {
        run.step(&ChallengeFacts::default(), &mut Presenter::default(), out);
    }
}

#[test]
fn data_objectives_follow_the_rows_like_the_native_check() {
    for with_rows in [true, false] {
        let (mut run, mut out) = started(with_rows);
        out.clear();
        run.step(&facts(&[], &[banked(5000, false)]), &mut Presenter::default(), &mut out);
        assert_eq!(run.points(), 0, "a line outside the spot counts for nothing ({with_rows})");
        run.step(&facts(&[(SPOT, true)], &[]), &mut Presenter::default(), &mut out);
        run.step(&facts(&[], &[banked(600, false)]), &mut Presenter::default(), &mut out);
        assert!(out.hud.contains(&Command::UpdateHud { score: 600, target: 1000, personal_best: 0, text: TargetText::BeatOwnSpot })
            || run.points() == 600, "{with_rows}: {:?}", out.hud);
        run.step(&facts(&[(SPOT, true)], &[banked(1500, true)]), &mut Presenter::default(), &mut out);
        assert_eq!(out.finished, None, "a bail through the spot is not a line ({with_rows})");
    }
}

#[test]
fn a_run_from_the_sign_up_to_owned_follows_the_state_graph() {
    let (mut run, mut out) = started(true);
    out.clear();
    run.step(&facts(&[(BOUNDARY, true), (SPOT, true)], &[banked(1200, false)]), &mut Presenter::default(), &mut out);
    assert!(out.hud.contains(&Command::ShowHud(HudComponent::OwnedIt, true)), "{:?}", out.hud);
    assert_eq!(out.finished, None, "the reel and the treatment come first");
    run_seconds(&mut run, 3.6, &mut out);
    assert_eq!(out.finished, Some(Completion::Owned), "{:?} {:?}", out.log, run.state());
    assert_eq!(out.high_score, Some(1200));
}

#[test]
fn leaving_the_boundary_counts_the_out_of_bounds_timer_down_and_returning_stops_it() {
    let (mut run, mut out) = started(true);
    out.clear();
    run.step(&facts(&[(BOUNDARY, true)], &[]), &mut Presenter::default(), &mut out);
    run.step(&facts(&[(BOUNDARY, false)], &[]), &mut Presenter::default(), &mut out);
    assert!(out.hud.contains(&Command::ReturnToAreaMessage) && out.return_to_area_message == RETURN_TO_AREA, "{:?}", out.hud);
    assert!(out.timer_ticks.is_some_and(|t| t > 0));
    run.step(&facts(&[(BOUNDARY, true)], &[]), &mut Presenter::default(), &mut out);
    assert_eq!(out.timer_ticks, None, "back in the area");
}

#[test]
fn a_run_that_waits_for_the_hud_starts_when_it_is_loaded() {
    let (mut run, _) = OtsRun::new(&file(true), 100.0, 0, true, Default::default()).unwrap();
    run.wait_for_hud(true);
    let mut out = RunOutput::default();
    run.step(&ChallengeFacts::default(), &mut Presenter::default(), &mut out);
    assert_eq!(run.state(), State::SetupHud);
    assert!(out.hud.contains(&Command::CreateHud));
    run.hud_loaded();
    run.step(&ChallengeFacts::default(), &mut Presenter::default(), &mut out);
    assert_eq!(run.state(), State::ChallengeRunning);
    assert!(out.teleport.is_some());
}

#[test]
fn abandoning_ends_the_run_abandoned() {
    let (mut run, mut out) = started(true);
    out.clear();
    run.abandon();
    run_seconds(&mut run, 0.5, &mut out);
    assert_eq!(out.finished, Some(Completion::Abandoned), "{:?} {:?}", out.log, run.state());
}

/// The player already in the spot when a line begins: it counts, line after line, with and without the row's data; a
/// spot only ridden through before the line does not.
#[test]
fn a_line_that_begins_in_the_spot_counts() {
    for with_rows in [true, false] {
        let (mut run, mut out) = started(with_rows);
        // The scores the HUD was told after these steps (a line under the target starts the points over).
        let mut play = |run: &mut OtsRun, steps: &[(&[(u64, bool)], bool, &[Banked])]| -> Vec<i32> {
            out.clear();
            for &(volumes, open, lines) in steps {
                run.step(&ChallengeFacts { in_sequence: open, ..facts(volumes, lines) }, &mut Presenter::default(), &mut out);
            }
            assert_eq!(out.finished, None);
            let told = std::mem::take(&mut out.hud);
            // The graph holds the scoring for half a second after a line under the target.
            run_seconds(run, 0.6, &mut out);
            told.iter().filter_map(|c| if let Command::UpdateHud { score, .. } = c { Some(*score) } else { None }).filter(|&s| s > 0).collect()
        };
        let line = |score| [banked(score, false)];
        assert_eq!(play(&mut run, &[(&[(SPOT, true)], false, &[]), (&[], true, &[]), (&[], false, &line(400))]), [400], "{with_rows}");
        assert_eq!(play(&mut run, &[(&[], true, &[]), (&[], false, &line(300))]), [300], "never left the spot ({with_rows})");
        let through = play(&mut run, &[(&[(SPOT, false)], false, &[]), (&[(SPOT, true)], false, &[]), (&[(SPOT, false)], false, &[]),
            (&[], true, &[]), (&[], false, &line(500))]);
        assert!(through.is_empty(), "a spot left before the line ({with_rows}): {through:?}");
    }
}

/// The groups hear one begin per line, when it opens; a line that opens and banks inside one tick has both.
#[test]
fn a_line_begins_when_it_opens() {
    use crate::challenges::objectives::Line;
    let begin = Message::SequenceBegin;
    let complete = |score| Message::SequenceComplete { score, clean: true };
    let mut line = Line::default();
    assert_eq!(line.step(false, &[]), (None, vec![]));
    assert_eq!(line.step(true, &[]), (Some(begin), vec![]));
    assert_eq!(line.step(true, &[]), (None, vec![]));
    assert_eq!(line.step(false, &[banked(5, false)]), (None, vec![complete(5)]), "no begin at the bank");
    assert_eq!(line.step(false, &[banked(6, false)]), (Some(begin), vec![complete(6)]));
    assert_eq!(line.step(true, &[banked(7, false), banked(8, false)]), (Some(begin), vec![complete(7), begin, complete(8), begin]));
    assert_eq!(line.step(false, &[banked(9, false)]), (None, vec![complete(9)]));
}
