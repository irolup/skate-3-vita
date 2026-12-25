//! Follow the leader in play (Phase 5 C10; upstream `ftl_host.rs`, research b1006): a row from `career.pak` runs through
//! `skate_core::challenges::film_run` (`Kind::Follow`), its owned (and killed it) objectives from the exported rows, the
//! leader (competitor 1) a line puppet riding the challenge's lines (`ch_<id>`) with the follower band: it slows when the
//! player falls behind and speeds up when the player is ahead. `Session` carries out the world actions (`RaceActions`).
//! One call per sim tick.
//!
//! Films, anywhere films, photos and anywhere photos (Phase 5 CF; upstream's same `ftl_host.rs`) run on this host too:
//! the row's family picks the machine's `Kind`. Partial upstream, partial here: no killed it row exists in the data and the
//! killed it group's band sign is inferred (b969). A film ends with its highlight reel (`reel.rs`), a photo with its photo
//! NIS, shot picker and magazine page. The autopilot's test aids are not ported. The follow trail
//! over the leader is reported (`follow_indicators`), not drawn. An anywhere row starts where the player stands
//! (identity facing: the game gives no heading).
use super::presenter::Presenter;
use super::race::{ClockUpdate, PlaceRacer, RaceActions, RaceInputs};
use super::ChallengeFacts;
use super::objectives::DataObjectives;
use skate_core::challenges::distance_meter::{DistanceMeter, MeterTuning};
use skate_core::challenges::film_run::{Command, Event, FilmRun, HudComponent, Kind, Message, Params, State};
use skate_data::career_rows::FilmFamily;
use skate_core::challenges::objectives::{Event as GroupEvent, Message as GroupMessage};
use skate_core::challenges::race_ai::{follower_band, shaped_speed, BandTuning, FollowerBand};
use skate_core::challenges::timers::TICKS_PER_SECOND;
use skate_core::challenges::{Completion, Flow};
use skate_core::living_world::LivingWorldId;
use skate_data::career_rows::{ChallengeFile, Row};

/// Ticks the check for the leader waits for the session to place it.
const SPAWN_WAIT_TICKS: u32 = 60;
const FAILURE_TEXT: &str = "ID_CHALLENGE_FTL_FAILURE";

/// One objective HUD row of the run.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectiveHudRow {
    pub state: i32,
    pub kind: i32,
    pub value: String,
    pub title: String,
    pub title_arg: Option<String>,
}

/// A central message the run asks for: the text id and whether it is the modified (second slot) variant.
#[derive(Clone, Debug, PartialEq)]
pub struct Central {
    pub text: String,
    pub modified: bool,
    /// The text's arguments, comma-separated (the 1-Up's names and scores).
    pub args: Option<String>,
}

/// The score display (DPO) of a 1-Up run: the runner's best line and the score to beat.
#[derive(Clone, Debug, PartialEq)]
pub struct DpoOut {
    pub score: i32,
    pub target: Option<i32>,
    /// A name (`#`-prefixed literal) or a text id.
    pub title: String,
    pub visible: bool,
}

/// The end options dialog (OpenContinueRetry).
#[derive(Clone, Debug, PartialEq)]
pub struct EndOptions {
    pub won: bool,
    pub killed: bool,
}

/// The distance meter as the HUD shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterOut {
    pub metres: f32,
    pub flag: i32,
}

/// The photo NIS a photo challenge asks for (photo_skate2 display_photo): the replay window of the kept highlight, shown
/// through the scene's camera take (placed when located; a placed anywhere photographer's spot replaces it).
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoReel {
    /// Sim ticks (60 Hz, the replay's frames).
    pub start: u64,
    pub end: u64,
    pub scene: String,
    /// Position and direction of a located scene.
    pub place: Option<([f32; 3], [f32; 3])>,
    /// The placed photographer (its matrix): the clip plays `photo_anywhere_located` from there (82BCE0D8).
    pub photographer: Option<[[f32; 4]; 4]>,
    /// The challenge and its photo page (magazine layout kind, career slot, effect layers).
    pub challenge: String,
    pub page: Option<skate_data::career_rows::PhotoPage>,
    /// A highlight reel's clip (`reel.rs`): it is entered through white, takes no picker and A skips the reel.
    pub clip: bool,
    /// Which of the scene's camera takes shows it (they wrap).
    pub take: usize,
}

/// What a run asks of the presentation each tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Staging {
    /// The skater the camera follows (None: the player).
    pub watch: Option<skate_core::living_world::LivingWorldId>,
    /// The black overlay's alpha.
    pub fade: f32,
}

/// What a tick of the run tells the game besides the world actions.
#[derive(Default, Debug)]
pub struct FtlOut {
    /// ShowHud commands, in order.
    pub hud: Vec<(HudComponent, bool)>,
    pub teleport: Option<[[f32; 4]; 4]>,
    pub dialog: Option<EndOptions>,
    pub finished: Option<Completion>,
    pub central: Vec<Central>,
    /// The timer's ticks while it shows (the FTL window after the leader finishes).
    pub timer_ticks: Option<i32>,
    /// The objective HUD rows, when they changed.
    pub objectives: Option<Vec<ObjectiveHudRow>>,
    /// The distance meter, when it changed.
    pub meter: Option<MeterOut>,
    /// The competitors followed by a trail (Leader.AddFollowIndicator), when they changed.
    pub follow_indicators: Option<Vec<u32>>,
    /// ObjectDropper.SetCatalogFilter / SetCachedOrientation, for the session.
    pub dropper_requests: Vec<skate_core::challenges::api::FlowCommand>,
    /// A lot whose sign-up scenes were shown (SetDiscoveryStatus SeenIntro).
    pub lot_seen: Option<String>,
    /// A photo NIS or a highlight clip to play, or their end.
    pub reel: super::reel::ReelOut,
    /// The shot picker opens (FrontEnd.OpenPhotoSelection); the session answers [`FtlLike::photo_taken`].
    pub open_picker: bool,
    /// How much of the screen the out of bounds static covers, 0 to 1.
    pub static_amount: f32,
    /// Lines the pro says this tick (its voice, the speech id).
    pub speech: Vec<(u32, u32)>,
    /// The score display, when it changed (the 1-Up's).
    pub dpo: Option<DpoOut>,
    /// A leaderboard that opened or changed (`Some(None)`: it closes): the 1-Up's letters.
    pub board: Option<Option<super::contest::Board>>,
    /// The Hall of Meat popup, when it changed (`Some(None)`: the bail ended).
    pub popup: Option<Option<skate_core::career_stats::HomPopup>>,
    pub log: Vec<String>,
}

struct Leader {
    id: u32,
    character: String,
    slot: u32,
    npc: Option<LivingWorldId>,
    moving: bool,
    last_at: Option<[f32; 3]>,
    forward: [f32; 3],
}

/// The `ribbon_indicator` row the phone adds at the placed photographer (826682B0: `anywhere_photo`, kept under its hash).
pub const PHOTOGRAPHER_INDICATOR: &str = "Hash_A4603BEC53481746";

/// The objective feed (upstream `ObjectiveFeed`): the skater facts and the frame's messages for objective groups, shared by
/// the follow the leader / film host and the Hall of Meat host.
#[derive(Default)]
pub struct ObjectiveFeed {
    last_state: u32,
    line: super::objectives::Line,
    was_off_board: bool,
    air_half_turns: u32,
    air_flips: u32,
    manual_distance: f32,
    /// The rail of the grind in progress or last ground, for its GrindCompleted ids.
    last_rail: Option<[u64; 2]>,
    /// The player's distance to the placed anywhere photographer (None: not placed), set by the host before the step.
    pub photographer: Option<f32>,
    /// The challenge's movable objects this tick (set by a host whose row has some, before [`Self::step`]).
    pub dmos: skate_core::challenges::api::DmoFacts,
}

impl ObjectiveFeed {
    /// The physical state the last step saw (a bail opened when it turns 300).
    pub fn last_state(&self) -> u32 {
        self.last_state
    }

    /// The volumes the player goes into and out of, for the groups' list of the ones held: kept on every tick, whether or not
    /// the objectives evaluate (the player is put inside the volume before the run starts).
    pub fn watch(&self, groups: &mut [(bool, DataObjectives)], facts: &ChallengeFacts) {
        for (_, g) in groups.iter_mut() {
            for e in facts.volumes.iter().filter(|e| !e.entered).chain(facts.volumes.iter().filter(|e| e.entered)) {
                g.note_volume(if e.entered { GroupMessage::TriggerEnter { volume: e.volume } } else { GroupMessage::TriggerExit { volume: e.volume } });
            }
        }
    }

    /// A tick of a run whose objectives are not up yet (Own The Lot's placing and count): the volumes and the line only.
    pub fn idle(&mut self, groups: &mut [(bool, DataObjectives)], facts: &ChallengeFacts) {
        self.watch(groups, facts);
        let _ = self.line.step(facts.in_sequence, &facts.banked);
    }

    /// The groups' skater facts and the frame's messages: volumes, air, bail, pushes, tricks, markers and banked lines,
    /// then one evaluation per challenge tick. Events tagged with their group's index.
    pub fn step(&mut self, groups: &mut [(bool, DataObjectives)], facts: &ChallengeFacts, distances: [Option<f32>; 4], evaluating: bool) -> Vec<(usize, GroupEvent)> {
        let state = facts.state_id;
        let off = super::tutorial::off_board(state);
        let in_air = |s: u32| (200..=202).contains(&s);
        let air_completed = in_air(self.last_state) && !in_air(state) && state != 300;
        let bail_opened = state == 300 && self.last_state != 300;
        let bail_closed = state != 300 && self.last_state == 300;
        self.last_state = state;
        if in_air(state) {
            // The scoring zeroes its count as the landing begins, still in an air state: keep the air's highest.
            self.air_half_turns = self.air_half_turns.max(facts.spin_half_turns);
            self.air_flips = self.air_flips.max(facts.body_flips);
        }
        self.manual_distance = if facts.manual.is_some() { self.manual_distance + facts.speed / 60.0 } else { 0.0 };
        let skater = skate_core::challenges::api::SkaterFacts {
            in_sequence: facts.in_sequence,
            sequence_completed: facts.banked.iter().any(|b| !b.wiped_out),
            wiping_out: state == 300,
            wipeout_over: state == 300 && facts.wipeout_over,
            off_board: off,
            went_off_board: off && !self.was_off_board,
            went_on_board: !off && self.was_off_board,
            grinding: (400..=405).contains(&state),
            on_board: !off && state != 300 && state < 700,
            on_ground: (100..=105).contains(&state),
            air_completed,
            in_air: in_air(state),
            right_stick_y: facts.right_stick_y,
            triggers: facts.triggers,
            manual: facts.manual,
            pump_acceleration: facts.pump_acceleration,
            last_pump_user: facts.pump_user,
            grind_rail: facts.grind_rail,
            time_to_grind: facts.time_to_grind,
            board_adjust: facts.board_adjust,
            competitor_distances: distances,
            spin_half_turns: facts.spin_half_turns,
            fakie: facts.fakie,
            switch: facts.switch,
            regular: !facts.goofy,
            bumpers: facts.bumpers,
            sticks: facts.sticks,
            right_stick_x: facts.right_stick_x,
            speed: facts.speed,
            manual_distance: self.manual_distance,
            sequence_score: facts.sequence_score,
            bail_pose: facts.bail_pose,
            bail_score: facts.bail_score,
            bail: facts.bail,
            photographer_placed: self.photographer.is_some(),
            photographer_distance: self.photographer.unwrap_or(skate_core::challenges::photographer::NOT_PLACED),
            finished_sequence_score: facts.banked.iter().find(|b| !b.wiped_out).map_or(0, |b| b.score),
            ..Default::default()
        };
        self.was_off_board = off;
        for (_, g) in groups.iter_mut() {
            g.skater = skater;
            g.dmos.clone_from(&self.dmos);
            g.tricks_this_frame.clone_from(&facts.done);
            g.tricks_began.clone_from(&facts.began);
        }
        let mut events = Vec::new();
        self.watch(groups, facts);
        // A line's begin comes before what the tick records into the objectives it activates (the air's spin, the grinds).
        let (begin, line) = self.line.step(facts.in_sequence, &facts.banked);
        if let Some(m) = begin.filter(|_| evaluating) {
            for (i, (_, g)) in groups.iter_mut().enumerate() {
                events.extend(g.handle(m).into_iter().map(|e| (i, e)));
            }
        }
        let mut messages = Vec::new();
        messages.extend(facts.volumes.iter().filter(|e| !e.entered).map(|e| GroupMessage::TriggerExit { volume: e.volume }));
        messages.extend(facts.volumes.iter().filter(|e| e.entered).map(|e| GroupMessage::TriggerEnter { volume: e.volume }));
        if air_completed {
            // 82C74738: a clean air's spin into every active objective (obj+0x470) before the message's evaluation.
            for (_, g) in groups.iter_mut() {
                g.record_air(self.air_half_turns * 180, self.air_flips, &facts.dmos.last_air);
            }
            self.air_half_turns = 0;
            self.air_flips = 0;
            messages.push(GroupMessage::AirCompleted);
        }
        if facts.grind_rail.is_some() {
            self.last_rail = facts.grind_rail;
        }
        for &length in &facts.grinds {
            for (_, g) in groups.iter_mut() {
                g.record_grind(length, self.last_rail);
            }
            messages.push(GroupMessage::GrindCompleted);
        }
        if bail_opened {
            messages.push(GroupMessage::Wipeout);
        }
        if bail_closed {
            // The score counts only in a group with wipeout points (Hall of Meat).
            messages.push(GroupMessage::WipeoutOver { score: facts.bail_score as i32 });
        }
        messages.extend((0..facts.pushes).map(|_| GroupMessage::SkaterPushed));
        messages.extend(facts.done.iter().map(|&key| GroupMessage::TrickDone { key }));
        messages.extend(facts.markers.iter().map(|&used| if used { GroupMessage::MarkerUsed } else { GroupMessage::MarkerSet }));
        messages.extend(line);
        // One evaluation per 60 Hz challenge tick (a row's own counters keep their time) [inferred: retail's rate is open].
        messages.push(GroupMessage::Tick { gated: false });
        if evaluating {
            for m in messages {
                for (i, (_, g)) in groups.iter_mut().enumerate() {
                    events.extend(g.handle(m).into_iter().map(|e| (i, e)));
                }
            }
        }
        events
    }


}

/// Starts a challenge's intro presentation (its NIS scene, Phase 5 CN1) and returns the group to wait for; None: nothing to wait for
/// (no events, or the queue refused it).
pub fn start_intro(presenter: &mut Presenter, owner: &str, list: &skate_data::career_rows::EventList, log: &mut Vec<String>) -> Option<String> {
    use skate_core::presentation::{Group, Started};
    let events = list.events();
    if events.is_empty() {
        return None;
    }
    let id = format!("{owner}/intro");
    let started = presenter.manager.start(Group { id: id.clone(), owner: owner.to_owned(), events });
    log.push(format!("{owner} presentation {id} {started:?}"));
    (started != Started::Dropped).then_some(id)
}

/// What the director needs of a run that reports through [`FtlOut`] (follow the leader, films, photos, Hall of Meat, 1-Ups).
pub trait FtlLike {
    fn id(&self) -> &str;
    fn volumes(&self) -> Vec<&skate_data::career_rows::Volume>;
    fn log_start(&self, out: &mut FtlOut);
    fn player_pinned(&self) -> bool;
    fn follow_ids(&self) -> &[u32];
    fn leader_ids(&self) -> Vec<(u32, Option<LivingWorldId>)>;
    fn leaders_placed(&mut self, spawned: &[(u32, Option<LivingWorldId>)]);
    fn take_actions(&mut self) -> RaceActions;
    fn end_choice(&mut self, choice: skate_core::challenges::end_dialog::Action);
    fn restart(&mut self);
    fn abandon(&mut self);
    fn step(&mut self, facts: &ChallengeFacts, inputs: &RaceInputs, presenter: &mut Presenter, out: &mut FtlOut);
    fn result(&self) -> Flow;
    /// What the presentation shows of the run.
    fn staging(&self) -> Staging {
        Staging::default()
    }
    /// An anywhere photo runs: the phone offers to place the photographer (b1057).
    fn photographer_armed(&self) -> bool {
        false
    }
    /// The phone's Place Photographer: the photographer stands at `at` (the player's root). False when not armed.
    fn place_photographer(&mut self, _at: &[[f32; 4]; 4]) -> bool {
        false
    }
    /// The ribbons of the armed and active objectives, when they changed since the last call (Phase 5 CM1).
    fn take_markers(&mut self) -> Option<Vec<super::race::GatePlacement>> {
        None
    }
    /// skate_vita (CS): the park layout the run needs and the mission hull's movable objects (a film of the career start
    /// chain), for the session to lay and spawn while the run lasts.
    fn film_setup(&self) -> Option<FilmSetup<'_>> {
        None
    }
    /// The photo NIS stopped at its shots (cMsgNISChallengeNotify): the shot picker opens.
    fn reel_shown(&mut self) {}
    /// A skipped the highlight reel.
    fn reel_skipped(&mut self) {}
    /// The highlights' windows (ticks), which the recorder keeps.
    fn highlight_windows(&self) -> Vec<(u64, u64)> {
        Vec::new()
    }
    /// The photo was taken (the picker's finish, cMsgNISComplete) in `mode`: MagazinePromo's Continue and Retry answer
    /// the end options at once (cMsgHUDContinue / cMsgHUDRetry, research b1067).
    fn photo_taken(&mut self, _mode: skate_core::challenges::photo_select::FinishMode) {}
}

/// What a film needs from the world besides its volumes (CS): the skate.Park layout it runs under and its hull's DMOs.
#[derive(Clone, Copy, Debug)]
pub struct FilmSetup<'a> {
    pub id: &'a str,
    /// The film's start locator (name, matrix): ObjectDropper.SetCachedOrientation names it.
    pub start: (&'a str, [[f32; 4]; 4]),
    pub park_layout: Option<&'a str>,
    pub dmos: &'a [skate_data::career_rows::HullDmo],
}

/// Whether a piece's box reaches into a volume (Terrain.IsInVolume). The data asks for it: tut_skpk_02's target is two
/// small boxes on the back face of the quarter pipe's place, 2.4 m apart, so no single point of a piece is in both.
/// NOT RETAIL [inferred]: retail's test is not traced; ours is the model's bounds, shrunk a little so that a neighbour
/// which only touches does not count.
fn overlaps(piece: &super::PieceSight, volume: &skate_core::triggers::OrientedBox) -> bool {
    const TOUCH: f32 = 0.05;
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let between: [f32; 3] = std::array::from_fn(|k| volume.center[k] - piece.middle[k]);
    let apart = |axis: [f32; 3]| {
        let length = dot(axis, axis).sqrt();
        if length < 1e-4 {
            return false;
        }
        let a: f32 = (0..3).map(|i| dot(piece.axes[i], axis).abs() * (piece.half[i] - TOUCH).max(0.0)).sum();
        let b: f32 = (0..3).map(|i| dot(volume.axes[i], axis).abs() * volume.half_extents[i]).sum();
        dot(between, axis).abs() > a + b + volume.fatness * length
    };
    // The separating axes of two boxes: each one's faces, and the edges against each other.
    !(piece.axes.iter().chain(&volume.axes).any(|&a| apart(a))
        || piece.axes.iter().any(|&a| volume.axes.iter().any(|&b| apart(cross(a, b)))))
}

/// The challenge volumes each watched object's position is in (DMOs.IsDMOInVolume), from the objects' positions the
/// session reports by GUID.
/// The Object Dropper's facts too (ObjectDropper.*): the volumes the item in hand is in, and the film's locators.
pub fn dmo_facts(facts: &ChallengeFacts, volumes: &[&skate_data::career_rows::Volume], locators: &[(String, [[f32; 4]; 4])]) -> skate_core::challenges::api::DmoFacts {
    use skate_core::challenges::api::{DmoFacts, DropperFacts, PieceFact, WatchedDmo};
    let shapes: Vec<super::ArmedVolume> = volumes.iter().map(|v| super::ArmedVolume::from_row(v)).collect();
    let inside = |at: [f32; 3]| shapes.iter().filter(|v| v.shape.contains_point(at)).map(|v| v.id).collect::<Vec<u64>>();
    let d = &facts.dmos.dropper;
    // How far the item's turn is from a locator's (`825CD248`): the larger of the angles between their right axes and
    // between their up axes, so a piece on its side is not similar to an upright one.
    let off = |held: &[[f32; 3]; 2], m: &[[f32; 4]; 4]| {
        let angle = |a: [f32; 3], b: [f32; 4]| (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0).acos();
        angle(held[0], m[0]).max(angle(held[1], m[1])).to_degrees()
    };
    DmoFacts {
        grabbing: facts.dmos.grabbing,
        over: facts.dmos.over.clone(),
        on: facts.dmos.on,
        watched: facts.dmos.positions.iter().map(|&(guid, at)| WatchedDmo { guid, inside: inside(at) }).collect(),
        dropper: DropperFacts {
            open: d.open,
            catalog: d.catalog,
            held_item: d.held_item,
            selected: d.selected,
            held_at: d.held_at,
            held_id: d.held_id,
            manipulate: d.manipulate,
            free_cam: d.free_cam,
            group_select: d.group_select,
            quick_menu: d.quick_menu,
            visual: d.visual,
            highlighted: d.highlighted.clone(),
            pieces: d.pieces.iter().map(|p| PieceFact { id: p.id, inside: shapes.iter().filter(|v| overlaps(p, &v.shape)).map(|v| v.id).collect(), tint: p.tint }).collect(),
            locators: locators.iter().map(|(n, m)| (n.clone(), [m[3][0], m[3][1], m[3][2]])).collect(),
            locator_turns: d.held_axes.map(|held| locators.iter().map(|(n, m)| (n.clone(), off(&held, m))).collect()).unwrap_or_default(),
        },
    }
}

/// The markers of the objectives that are armed or active (82C73FC8: added in states 2 and 4, removed in every other), as ribbons;
/// `shown` remembers the states of the last call and the result is None while they are the same.
pub fn objective_markers(sets: &[(&skate_data::career_rows::ObjectiveSet, &DataObjectives)], always: &[skate_data::career_rows::Marker],
    shown: &mut Option<Vec<bool>>) -> Option<Vec<super::race::GatePlacement>> {
    use skate_core::challenges::objectives::State as S;
    let flags: Vec<bool> = sets.iter().flat_map(|(_, g)| g.states()).map(|s| matches!(s, S::Armed | S::Active)).collect();
    if shown.as_ref() == Some(&flags) {
        return None;
    }
    let rows = sets.iter().flat_map(|(set, _)| set.rows.iter());
    let markers = rows.zip(&flags).filter(|(_, on)| **on).flat_map(|(row, _)| &row.markers).chain(always)
        // No box (`half` zero): the ribbon at the marker's own frame and size.
        .map(|m| super::race::GatePlacement { key: m.key.clone(), colour: m.colour.clone(), matrix: m.matrix, half: [0.0; 3] })
        .collect();
    *shown = Some(flags);
    Some(markers)
}

impl FtlLike for FtlHost {
    fn reel_shown(&mut self) {
        println!("CHALLENGE {} photo NIS shots up (waiting {})", self.id, self.reel_waiting);
        if std::mem::take(&mut self.reel_waiting) {
            self.queued.extend(self.run.handle(Event::NisChallengeNotify));
        } else {
            self.reel.shown();
        }
    }
    fn reel_skipped(&mut self) {
        self.reel.skip();
    }
    fn highlight_windows(&self) -> Vec<(u64, u64)> {
        self.reel.windows().collect()
    }
    fn photo_taken(&mut self, mode: skate_core::challenges::photo_select::FinishMode) {
        use skate_core::challenges::{end_dialog::Action, photo_select::FinishMode};
        if std::mem::take(&mut self.picker_open) {
            self.auto_end = match mode {
                FinishMode::Normal => None,
                FinishMode::Continue => Some(Action::Continue),
                FinishMode::Retry => Some(Action::Retry { confirm: false }),
            };
            self.queued.extend(self.run.handle(Event::NisComplete));
        }
    }
    fn film_setup(&self) -> Option<FilmSetup<'_>> {
        let f = film(&self.file)?;
        (f.park_layout.is_some() || !f.dmos.is_empty())
            .then(|| FilmSetup { id: &self.id, start: (&f.base.start.locator, f.base.start.matrix), park_layout: f.park_layout.as_deref(), dmos: &f.dmos })
    }
    fn take_markers(&mut self) -> Option<Vec<super::race::GatePlacement>> {
        let f = row(&self.file)?;
        let sets: Vec<_> = self.groups.iter().map(|(killed, g)| (if *killed { &f.killed } else { &f.owned }, g)).collect();
        let mut markers = objective_markers(&sets, &f.markers, &mut self.markers_shown)?;
        if let Some(matrix) = self.photographer_at {
            markers.push(super::race::GatePlacement { key: PHOTOGRAPHER_INDICATOR.into(), colour: None, matrix, half: [0.0; 3] });
        }
        Some(markers)
    }

    fn photographer_armed(&self) -> bool {
        self.photographer.active && !self.ended
    }

    fn place_photographer(&mut self, at: &[[f32; 4]; 4]) -> bool {
        if self.ended || !self.photographer.place(at) {
            return false;
        }
        self.photographer_at = Some(*at);
        // The icons are sent again with the photographer's.
        self.markers_shown = None;
        true
    }

    fn id(&self) -> &str {
        &self.id
    }
    fn volumes(&self) -> Vec<&skate_data::career_rows::Volume> {
        FtlHost::volumes(self)
    }
    fn log_start(&self, out: &mut FtlOut) {
        FtlHost::log_start(self, out)
    }
    fn player_pinned(&self) -> bool {
        FtlHost::player_pinned(self)
    }
    fn follow_ids(&self) -> &[u32] {
        FtlHost::follow_ids(self)
    }
    fn leader_ids(&self) -> Vec<(u32, Option<LivingWorldId>)> {
        FtlHost::leader_ids(self)
    }
    fn leaders_placed(&mut self, spawned: &[(u32, Option<LivingWorldId>)]) {
        FtlHost::leaders_placed(self, spawned)
    }
    fn take_actions(&mut self) -> RaceActions {
        FtlHost::take_actions(self)
    }
    fn end_choice(&mut self, choice: skate_core::challenges::end_dialog::Action) {
        FtlHost::end_choice(self, choice)
    }
    fn restart(&mut self) {
        FtlHost::restart(self)
    }
    fn abandon(&mut self) {
        FtlHost::abandon(self)
    }
    fn step(&mut self, facts: &ChallengeFacts, inputs: &RaceInputs, presenter: &mut Presenter, out: &mut FtlOut) {
        FtlHost::step(self, facts, inputs, presenter, out)
    }
    fn result(&self) -> Flow {
        FtlHost::result(self)
    }
}

pub struct FtlHost {
    pub id: String,
    pub title_id: Option<String>,
    file: ChallengeFile,
    run: FilmRun,
    /// The owned group, then the killed group when the row has one.
    groups: Vec<(bool, DataObjectives)>,
    leaders: Vec<Leader>,
    pack: Option<Vec<u8>>,
    band: Option<FollowerBand>,
    evaluating: bool,
    awaiting_teleport: bool,
    failure_text: Option<String>,
    dialog_open: bool,
    leaders_in_end: Vec<u32>,
    follow_indicators: Vec<u32>,
    meter: Option<DistanceMeter>,
    meter_shown: bool,
    last_meter: Option<MeterOut>,
    last_rows: Vec<ObjectiveHudRow>,
    last_tick: Option<u64>,
    spawn_asked: bool,
    /// Ticks CheckAi has waited for the session to place the leaders.
    spawn_wait: u32,
    queued: Vec<Command>,
    pending: RaceActions,
    ended: bool,
    /// An anywhere row's start: where the player stood when it began (set on the first step).
    here: Option<[[f32; 4]; 4]>,
    feed: ObjectiveFeed,
    markers_shown: Option<Vec<bool>>,
    /// The anywhere photos' photographer (b1057), and where the player placed it (its icon).
    photographer: skate_core::challenges::photographer::Photographer,
    photographer_at: Option<[[f32; 4]; 4]>,
    /// The intro presentation the machine waits for.
    intro_group: Option<String>,
    tick_seconds: f32,
    /// The highlights kept (one for a photo) and the film's reel.
    reel: super::reel::Reel,
    /// A restart or an abandon while a reel or a photo NIS was up: the next step takes it down.
    reel_dropped: bool,
    /// The objectives that completed (tier, row), one per AddHighlight that follows.
    completed: std::collections::VecDeque<(bool, usize)>,
    /// The photo NIS asked for and not shown yet; the picker open.
    reel_waiting: bool,
    picker_open: bool,
    /// MagazinePromo's answer for the end options that follow the photo.
    auto_end: Option<skate_core::challenges::end_dialog::Action>,
}

fn row(file: &ChallengeFile) -> Option<&skate_data::career_rows::FollowTheLeader> {
    match &file.row {
        Row::FollowTheLeader(f) => Some(f),
        Row::Film(f) if f.family != FilmFamily::HallOfMeat => Some(&f.base),
        _ => None,
    }
}

impl FtlHost {
    /// The rows of the owned (or killed) objective group.
    fn objective_rows(&self, killed: bool) -> &[skate_data::career_rows::Objective] {
        match row(&self.file) {
            Some(r) if killed => &r.killed.rows,
            Some(r) => &r.owned.rows,
            None => &[],
        }
    }
}

fn film(file: &ChallengeFile) -> Option<&skate_data::career_rows::Film> {
    match &file.row {
        Row::Film(f) => Some(f),
        _ => None,
    }
}

/// The machine's kind for a row (upstream `kind`).
pub fn kind(file: &ChallengeFile) -> Kind {
    match film(file).map(|f| f.family) {
        Some(FilmFamily::Film) => Kind::Film,
        Some(FilmFamily::AnywhereFilm) => Kind::AnywhereFilm,
        Some(FilmFamily::Photo) => Kind::Photo,
        Some(FilmFamily::AnywherePhoto) => Kind::AnywherePhoto,
        _ => Kind::Follow,
    }
}

fn display(character: &str) -> String {
    let words: Vec<String> = character
        .split('_')
        .filter(|w| !matches!(*w, "race" | "races" | "general" | "contest"))
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect();
    format!("#{}", words.join(" "))
}

/// The row's values over the follow the leader defaults (b1006 §3).
fn params(file: &ChallengeFile) -> Params {
    let kind = kind(file);
    let f = row(file).expect("a follow the leader or film row");
    let base = Params::retail(kind);
    let d = film(file);
    let pick = |own: Option<f32>, default: f32| own.unwrap_or(default);
    Params {
        // follow the leader always has its leader; films ride alone unless the row names riders
        competitors: if kind == Kind::Follow { f.competitors.len().max(1) } else { f.competitors.len() } as u32,
        boundary: f.boundary.as_ref().map(|v| v.id),
        ftl_end_volume: f.end_volume.as_ref().map(|v| v.id),
        countdown_delay: f.countdown_delay.unwrap_or(base.countdown_delay),
        prefilm_time: pick(d.and_then(|d| d.prefilm_time), base.prefilm_time),
        total_film_time: pick(d.and_then(|d| d.total_film_time), base.total_film_time),
        film_low_limit: d.and_then(|d| d.film_low_limit).map_or(base.film_low_limit, |v| v as f32),
        out_of_bounds_time: pick(d.and_then(|d| d.out_of_bounds_time), base.out_of_bounds_time),
        owned_display_time: pick(d.and_then(|d| d.owned_display_time), base.owned_display_time),
        killed_display_time: pick(d.and_then(|d| d.killed_display_time), base.killed_display_time),
        allow_player_bail: f.allow_player_bail,
        allow_objective_failure: f.allow_objective_failure,
        // the row's intro NIS (Phase 5 CN1)
        intro_events: d.is_some_and(|d| !d.intro.is_empty()),
        ..base
    }
}

fn lines_filter(paths: &skate_core::challenges::path_filter::RoundPaths, pack: Option<&[u8]>) -> Option<Vec<[u8; 16]>> {
    let tiles = skate_data::aipath::parse_pack(pack?).ok()?;
    let (found, _) = skate_data::aipath::district_paths(&tiles).ok()?;
    let ids: Vec<[u8; 16]> = found.iter().map(|p| p.path.id.0).collect();
    Some(paths.valid_lines(ids.iter()).unwrap_or(ids))
}

impl FtlHost {
    /// `volumes`: the map's volumes as (name, id) for the objectives' `DISTRICT|name` arguments; `characters`: the living
    /// world's looks the leaders may wear. The row's boundary and end volume (and the objectives' own) are armed by the
    /// director from [`Self::volumes`].
    pub fn new(file: &ChallengeFile, pack: Option<Vec<u8>>, characters: &[String], volumes: Vec<(String, u64)>, trick_groups: super::objectives::TrickGroups,
               title_id: Option<String>, tick_seconds: f32) -> Result<Self, String> {
        let f = row(file).ok_or_else(|| format!("{}: not a follow the leader, film or photo", file.id))?;
        // The objectives' own volumes (the challenge's hull) are not among the map's: the run knows and arms them.
        let mut volumes = volumes;
        volumes.extend(f.objective_volumes.iter().map(|v| (v.name.clone(), v.id)));
        let owned = DataObjectives::new(file, &f.owned, volumes.clone(), trick_groups.clone()).map_err(|e| format!("{}: its owned objectives do not load ({e})", file.id))?;
        let mut groups = vec![(false, owned)];
        if let Ok(killed) = DataObjectives::new(file, &f.killed, volumes, trick_groups) {
            groups.push((true, killed));
        }
        let leaders: Vec<Leader> = if pack.is_none() || characters.is_empty() {
            Vec::new()
        } else {
            f.competitors.iter().enumerate().map(|(i, c)| Leader {
                id: i as u32 + 1,
                character: characters[i % characters.len()].clone(),
                slot: i as u32 + 1,
                npc: None,
                moving: false,
                last_at: None,
                forward: [0.0, 0.0, 1.0],
            }).collect()
        };
        let mut run = FilmRun::new(params(file));
        let queued = run.start();
        let mut host = Self {
            id: file.id.clone(),
            title_id,
            file: file.clone(),
            run,
            groups,
            leaders,
            pack,
            band: Some(FollowerBand::default()),
            evaluating: false,
            awaiting_teleport: false,
            failure_text: None,
            dialog_open: false,
            leaders_in_end: Vec::new(),
            follow_indicators: Vec::new(),
            meter: None,
            meter_shown: false,
            last_meter: None,
            last_rows: Vec::new(),
            last_tick: None,
            spawn_asked: false,
            spawn_wait: 0,
            queued,
            pending: RaceActions::default(),
            ended: false,
            here: None,
            feed: ObjectiveFeed::default(),
            markers_shown: None,
            photographer: Default::default(),
            photographer_at: None,
            intro_group: None,
            tick_seconds,
            reel: Default::default(),
            reel_dropped: false,
            completed: Default::default(),
            reel_waiting: false,
            picker_open: false,
            auto_end: None,
        };
        if kind(&host.file) == Kind::AnywherePhoto {
            host.photographer.start(skate_core::challenges::photographer::ANYWHERE_PHOTO_TYPE);
        }
        host.pending.merge = host.pack.clone().filter(|_| !host.leaders.is_empty()).map(|p| (p, true));
        Ok(host)
    }

    /// Where the run starts: the row's start, or where the player stood for an anywhere row.
    fn start_at(&self, f: &skate_data::career_rows::FollowTheLeader) -> [[f32; 4]; 4] {
        let mut m = self.here.unwrap_or(f.start.matrix);
        // The DIY Skate Park tutorial's locator faces away from its pad (owner, 9 Dec): the skater starts turned round.
        if self.here.is_none() && self.id == "film_skpk_univ_01" {
            for row in [0, 2] {
                m[row][0] = -m[row][0];
                m[row][2] = -m[row][2];
            }
        }
        m
    }

    /// The volumes the run tests besides the map's: the boundary and the end volume (armed as boxes by the director).
    pub fn volumes(&self) -> Vec<&skate_data::career_rows::Volume> {
        row(&self.file).map_or_else(Vec::new, |f| f.boundary.iter().chain(f.end_volume.iter()).chain(f.objective_volumes.iter()).collect())
    }

    pub fn log_start(&self, out: &mut FtlOut) {
        let f = row(&self.file).expect("a follow the leader row");
        out.log.push(format!("{} start: end {:?} max {:?} leaders {:?} groups {} (killed it: {})", self.id, f.end_volume.as_ref().map(|v| v.name.as_str()),
            f.max_follow_distance, self.leaders.iter().map(|l| (l.id, l.character.as_str())).collect::<Vec<_>>(), self.groups.len(), self.groups.iter().any(|g| g.0)));
    }

    /// The player is held from the start until the countdown releases it (PinPlayer / UnpinAI(player)).
    pub fn player_pinned(&self) -> bool {
        matches!(self.run.state(), State::PinPlayer | State::MakeObjectives | State::PrefilmDisplay | State::NisOverview | State::Setup | State::WaitForAssetLoad
            | State::SpawnPlayer | State::CheckAi | State::Wait | State::Countdown)
    }

    /// The competitors with a follow indicator (Leader.AddFollowIndicator).
    pub fn follow_ids(&self) -> &[u32] {
        &self.follow_indicators
    }

    /// The leaders that stand in the world (leader id, world id).
    pub fn leader_ids(&self) -> Vec<(u32, Option<LivingWorldId>)> {
        self.leaders.iter().map(|l| (l.id, l.npc)).collect()
    }

    /// The session spawned these leaders (leader id to its world id).
    pub fn leaders_placed(&mut self, spawned: &[(u32, Option<LivingWorldId>)]) {
        for (id, npc) in spawned {
            if let Some(l) = self.leaders.iter_mut().find(|l| l.id == *id) {
                l.npc = *npc;
            }
        }
    }

    pub fn take_actions(&mut self) -> RaceActions {
        std::mem::take(&mut self.pending)
    }

    /// The end dialog's pick.
    pub fn end_choice(&mut self, choice: skate_core::challenges::end_dialog::Action) {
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

    pub fn restart(&mut self) {
        self.dialog_open = false;
        self.drop_reel();
        self.queued.extend(self.run.handle(Event::RestartChallenge));
    }

    pub fn abandon(&mut self) {
        self.drop_reel();
        self.queued.extend(self.run.handle(Event::Abandon));
    }

    /// A reel, a photo NIS or its picker on screen goes with the attempt.
    fn drop_reel(&mut self) {
        self.reel_dropped |= self.reel.playing() | std::mem::take(&mut self.reel_waiting) | std::mem::take(&mut self.picker_open);
    }

    fn rows(&self) -> Vec<ObjectiveHudRow> {
        let Some(f) = row(&self.file) else { return Vec::new() };
        objective_rows(&f.owned, &self.groups)
    }
}

/// The owned objectives' HUD rows (retail's default row type, a checkbox) with their states from the owned group.
pub fn objective_rows(owned: &skate_data::career_rows::ObjectiveSet, groups: &[(bool, DataObjectives)]) -> Vec<ObjectiveHudRow> {
    use skate_core::challenges::objectives::State as S;
    let Some((_, g)) = groups.iter().find(|g| !g.0) else { return Vec::new() };
    owned.rows.iter().enumerate().zip(g.states()).filter(|((_, r), _)| r.display_in_hud).map(|((i, r), s)| ObjectiveHudRow {
        // A counter ("3/8") when the objective counts to more than one, else retail's default row type, a checkbox.
        kind: i32::from(r.target <= 1),
        value: if r.target > 1 { format!("#{}/{}", g.numerator(i), r.target) } else { String::new() },
        state: match s {
            S::Failed => 0,
            S::Complete => 1,
            S::Inactive | S::Armed => 2,
            S::Active => 3,
        },
        title: r.title_id.clone().unwrap_or_else(|| "#OBJECTIVE NOT VALID!".into()),
        title_arg: r.title_arg.clone(),
    }).collect()
}

impl FtlHost {
    /// One sim tick: the leaders' positions, the player's volumes, the objectives, the run's tick, the band, the HUD.
    pub fn step(&mut self, facts: &ChallengeFacts, inputs: &RaceInputs, presenter: &mut Presenter, out: &mut FtlOut) {
        if self.ended {
            return;
        }
        let mut commands = std::mem::take(&mut self.queued);
        if let Some(group) = self.intro_group.clone() {
            if presenter.take_finished(&group) {
                self.intro_group = None;
                commands.extend(self.run.handle(Event::PresentationFinished));
            }
        }
        // SequenceBegin: the highlight's start (its window reaches back `pre` seconds from here).
        self.reel.track(facts.tick, facts.in_sequence);
        if std::mem::take(&mut self.reel_dropped) {
            self.reel.stop(presenter);
            out.reel.over = true;
            if let Ok(mut s) = presenter.sim.lock() {
                s.pause_ops.push(false);
            }
        }
        let next = self.reel.step(&self.id, presenter);
        commands.extend(self.reel_next(next, out));
        let player = facts.points[2];
        self.feed.photographer = self.photographer.placed.then(|| self.photographer.distance(Some(facts.points[0])));
        if self.here.is_none() && matches!(kind(&self.file), Kind::AnywhereFilm | Kind::AnywherePhoto) {
            let feet = facts.points[0];
            self.here = Some([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [feet[0], feet[1], feet[2], 1.0]]);
        }
        // The leaders' positions (their bodies) and facing.
        let mut positions: Vec<(u32, Option<[f32; 3]>)> = Vec::new();
        for l in &mut self.leaders {
            let at = inputs.positions.get(&l.id).map(|p| [p[0], p[1] + 1.0, p[2]]);
            if let (Some(now), Some(last)) = (at, l.last_at) {
                let d = [now[0] - last[0], 0.0, now[2] - last[2]];
                let len = (d[0] * d[0] + d[2] * d[2]).sqrt();
                if len > 0.01 {
                    l.forward = [d[0] / len, 0.0, d[2] / len];
                }
            }
            l.last_at = at.or(l.last_at);
            positions.push((l.id, at));
        }
        let mut distances = [None; 4];
        for (n, at) in &positions {
            if let (Some(at), Some(slot)) = (at, distances.get_mut(*n as usize - 1)) {
                *slot = Some(((at[0] - player[0]).powi(2) + (at[1] - player[1]).powi(2) + (at[2] - player[2]).powi(2)).sqrt());
            }
        }
        // The leader's body entering the end volume (triggerentercollision with its competitor index, b1006 §0.6).
        let running = self.run.state() == State::ChallengeRunning;
        if let Some(end) = row(&self.file).and_then(|f| f.end_volume.as_ref()).filter(|_| running) {
            let shape = super::ArmedVolume::from_row(end);
            for (n, at) in &positions {
                let inside = at.is_some_and(|p| shape.shape.contains_point(p));
                if inside && !self.leaders_in_end.contains(n) {
                    self.leaders_in_end.push(*n);
                    out.log.push(format!("{} leader {n} reached the end volume", self.id));
                    commands.extend(self.run.handle(Event::TriggerEnter { volume: end.id, competitor: *n }));
                }
            }
        }
        // The player's volumes: the run (end volume, boundary).
        for e in facts.volumes.iter().filter(|e| !e.entered) {
            commands.extend(self.run.handle(Event::TriggerExit { volume: e.volume }));
        }
        for e in facts.volumes.iter().filter(|e| e.entered) {
            commands.extend(self.run.handle(Event::TriggerEnter { volume: e.volume, competitor: 0 }));
        }
        if facts.state_id == 300 && self.feed.last_state() != 300 {
            commands.extend(self.run.handle(Event::Wipeout));
        }
        let evaluating = self.evaluating && presenter.objectives_evaluate();
        // The career start chain's films (a park layout or hull objects): the DMOs.* and ObjectDropper.* facts.
        if let Some(f) = film(&self.file).filter(|f| f.park_layout.is_some() || !f.dmos.is_empty()) {
            let m = f.base.start.matrix;
            let locators = [(f.base.start.locator.clone(), m)];
            self.feed.dmos = dmo_facts(facts, &self.volumes(), &locators);
        }
        let fed = self.feed.step(&mut self.groups, facts, distances, self.evaluating && evaluating);
        let killed_of: Vec<bool> = self.groups.iter().map(|g| g.0).collect();
        if self.evaluating {
            let all: Vec<bool> = fed.iter().filter(|(_, e)| *e == GroupEvent::AllComplete).map(|(i, _)| killed_of[*i]).collect();
            for (_, g) in &mut self.groups {
                out.dropper_requests.extend(g.dropper_requests.drain(..));
                for (competitor, on) in g.follow_indicator.drain(..) {
                    // retail removes any entry for the id first, so adding twice keeps one (82D4F470)
                    self.follow_indicators.retain(|&c| c != competitor);
                    if on {
                        self.follow_indicators.push(competitor);
                    }
                    out.log.push(format!("{} follow indicator {competitor} {on}", self.id));
                    out.follow_indicators = Some(self.follow_indicators.clone());
                }
            }
            for (i, e) in fed {
                let killed = killed_of[i];
                match e {
                    GroupEvent::Completed(objective) => {
                        out.log.push(format!("{} objective {objective} complete (killed it group: {killed})", self.id));
                        self.completed.push_back((killed, objective));
                        commands.extend(self.run.handle(Event::ObjectiveComplete { killed, last: all.contains(&killed) }));
                    }
                    GroupEvent::AllComplete => {
                        out.log.push(format!("{} all objectives complete (killed it group: {killed})", self.id));
                        commands.extend(self.run.handle(Event::AllObjectivesComplete { killed }));
                    }
                    GroupEvent::FailureCondition { objective, row: failure } => {
                        let f = row(&self.file).expect("row");
                        let set = if killed { &f.killed } else { &f.owned };
                        let text = set.rows.get(objective).and_then(|o| o.failures_inline.get(failure)).and_then(|x| x.text.clone());
                        out.log.push(format!("{} objective {objective} (killed it group: {killed}) failure row {failure} ({text:?}) distances {distances:?}", self.id));
                        self.failure_text = Some(text.unwrap_or_else(|| FAILURE_TEXT.into()));
                        commands.extend(self.run.handle(Event::ObjectiveFailed));
                    }
                    // Photos: leaving the PhotoChallengeBoundary fails the shot (b875 section 1).
                    GroupEvent::LeftScoringBoundary(objective) => {
                        out.log.push(format!("{} left the scoring boundary of objective {objective}", self.id));
                        commands.extend(self.run.handle(Event::LeftScoringBoundary));
                    }
                    // A hint row plays its presentation only (82C755B8, b942): the leader's speech lines and the start tip.
                    GroupEvent::Hint { objective, row: hint } => {
                        let f = row(&self.file).expect("row");
                        let set = if killed { &f.killed } else { &f.owned };
                        let events = set.rows.get(objective).and_then(|o| o.hints.get(hint)).map(|h| h.presentation.events()).unwrap_or_default();
                        if !events.is_empty() {
                            let group = format!("{}/{}obj{objective}/hint{hint}", self.id, if killed { "killed/" } else { "" });
                            let started = presenter.manager.start(skate_core::presentation::Group { id: group.clone(), owner: self.id.clone(), events });
                            out.log.push(format!("{} hint row {hint} of objective {objective}: presentation {group} {started:?}", self.id));
                        }
                    }
                    _ => {}
                }
            }
        }
        if self.awaiting_teleport && !facts.teleport_pending {
            self.awaiting_teleport = false;
            commands.extend(self.run.handle(Event::TeleportFinished));
        }
        // The presentation manager plays the hint rows' groups (the leader's speech): the tutorial steps it, this host did
        // not, so a hint started and never ran (and every repeat was a Skipped).
        let _ = presenter.update(1.0 / 60.0);
        commands.extend(self.run.tick());
        let mut guard = 0;
        loop {
            let mut queue: std::collections::VecDeque<Command> = std::mem::take(&mut commands).into();
            while let Some(c) = queue.pop_front() {
                guard += 1;
                self.command(c, &mut queue, distances, presenter, out);
            }
            // The waits the machine polls: assets (none to load), the leader's existence (spawned at once or never).
            match self.run.state() {
                State::WaitForAssetLoad => commands.extend(self.run.handle(Event::AssetsLoaded)),
                State::CheckAi => {
                    let exists = self.leaders.iter().any(|l| l.npc.is_some());
                    // The session places the leaders after this step: wait for them (a second at most) before giving up.
                    let waiting = !exists && self.spawn_asked && !self.leaders.is_empty() && self.spawn_wait < SPAWN_WAIT_TICKS;
                    if waiting {
                        self.spawn_wait += 1;
                    } else {
                        if !exists {
                            out.log.push(format!("{}: no leader could spawn (lines or look missing); abandoned", self.id));
                        }
                        commands.extend(self.run.handle(if exists { Event::AiExist(true) } else { Event::Abandon }));
                    }
                }
                _ => {}
            }
            if commands.is_empty() || guard > 256 {
                break;
            }
        }
        self.step_leaders(inputs, player, &positions);
        out.timer_ticks = self.run.ftl_ticks();
        let rows = self.rows();
        if rows != self.last_rows {
            self.last_rows = rows.clone();
            out.objectives = Some(rows);
        }
        if let Some(meter) = self.meter.as_mut().filter(|_| self.meter_shown) {
            let tuning = MeterTuning::default();
            meter.advance(self.tick_seconds, distances[0].unwrap_or(meter.shown), &tuning);
            let now = MeterOut { metres: meter.shown, flag: meter.flag(&tuning) };
            if self.last_meter != Some(now) {
                self.last_meter = Some(now);
                out.meter = Some(now);
            }
        }
    }

    fn command(&mut self, c: Command, queue: &mut std::collections::VecDeque<Command>, distances: [Option<f32>; 4], presenter: &mut Presenter, out: &mut FtlOut) {
        let f = row(&self.file).expect("row").clone();
        match c {
            Command::CreateHud { .. } => queue.extend(self.run.handle(Event::HudLoaded)),
            Command::StartPresentation => {
                let list = film(&self.file).map(|f| f.intro.clone()).unwrap_or(skate_data::career_rows::EventList::Count(0));
                self.intro_group = start_intro(presenter, &self.id, &list, &mut out.log);
                if self.intro_group.is_none() {
                    queue.extend(self.run.handle(Event::PresentationFinished));
                }
            }
            Command::SpawnAi | Command::RespawnAiAtStart => {
                // AI.RepositionAI(id, StartLocation, id): leader n on slot n of the start locator, on the line the path
                // follower takes from there (the session's choice), pinned.
                let place: Vec<PlaceRacer> = self.leaders.iter()
                    .map(|l| PlaceRacer { id: l.id, character: l.character.clone(), slot: f.slots.get(l.slot as usize).copied().unwrap_or(self.start_at(&f)) })
                    .collect();
                self.pending.despawn.extend(self.leaders.iter_mut().filter_map(|l| l.npc.take()));
                self.pending.scripted_lines = Some(lines_filter(&f.ai_paths.paths(), self.pack.as_deref()));
                if !place.is_empty() {
                    self.pending.place = Some(place);
                }
                self.leaders.iter_mut().for_each(|l| l.moving = false);
                self.spawn_asked = true;
                self.spawn_wait = 0;
            }
            Command::PinAi(true) => self.leaders.iter_mut().for_each(|l| l.moving = false),
            Command::PinAi(false) | Command::StartAiPaths => self.leaders.iter_mut().for_each(|l| l.moving = true),
            // PinAI(leader): the leader that reached the end (competitor 1, b1006 §0.6).
            Command::PinLeader => {
                if let Some(l) = self.leaders.first_mut() {
                    l.moving = false;
                }
            }
            Command::RepositionPlayer if self.awaiting_teleport => out.log.push(format!("{} already on the way to the start", self.id)),
            Command::RepositionPlayer => {
                out.teleport = Some(f.slots.first().copied().unwrap_or(self.start_at(&f)));
                self.awaiting_teleport = true;
            }
            Command::Evaluation(on) => self.evaluating = on,
            Command::ActivateStartObjectives => {
                for (killed, g) in &mut self.groups {
                    g.activate_flow();
                    out.log.push(format!("{} objectives start (killed it group: {killed}): {:?}", self.id, g.states()));
                }
            }
            Command::ResetObjectives => {
                // a restart resets and the countdown activates later; a re-arm while running (a bail or an objective
                // failure) starts the objectives over at once
                let running = self.run.state() == State::ChallengeRunning;
                if !running {
                    self.leaders_in_end.clear();
                    self.failure_text = None;
                }
                for (_, g) in &mut self.groups {
                    g.reset_only();
                    if running {
                        g.activate_flow();
                    }
                }
            }
            Command::ShowHud(c, shown) => {
                // Countdown entry: SetupDistanceHUDData(max = the row's FTLMaxFollowDistance, current) with the show.
                // OURS (upstream's): a row without a max gets -1 (never red).
                if matches!(c, HudComponent::DistanceMeter) {
                    self.meter_shown = shown;
                    if shown {
                        let max = f.max_follow_distance.unwrap_or(-1.0);
                        self.meter = Some(DistanceMeter::setup(max, distances[0].unwrap_or(0.0)));
                        self.last_meter = None;
                    }
                }
                out.hud.push((c, shown));
            }
            Command::StartTimerHud { .. } => out.hud.push((HudComponent::Timer, true)),
            Command::CentralMessage(m) => {
                // The row's text ids (C.CentralMessageHALID* in the first slot, ModifiedCentralMessageHALID* in the second,
                // objectives_shared).
                let key = |k: &str| f.central_messages.iter().find(|(n, _)| n == k).map(|(_, t)| t.clone());
                let text = match m {
                    Message::ObjectiveFailure => Some((self.failure_text.clone().unwrap_or_else(|| FAILURE_TEXT.into()), false)),
                    Message::ReturnToArea => Some((key("return_to_area").unwrap_or_else(|| super::ots::RETURN_TO_AREA.into()), false)),
                    Message::ChallengeFailed => key("challenge_failed").map(|t| (t, false)),
                    Message::LineTimerExpired => key("line_timer_expired").map(|t| (t, true)),
                    Message::OutOfBounds => key("out_of_bounds").map(|t| (t, true)),
                    Message::ScoredLow => key("scored_low").map(|t| (t, true)),
                    Message::TimeUp => key("time_up").map(|t| (t, true)),
                };
                if text.is_none() {
                    out.log.push(format!("{} central message {m:?}: no text id in the export (Refresh Game Files)", self.id));
                }
                if let Some((text, modified)) = text {
                    out.central.push(Central { text, modified, args: None });
                }
            }
            Command::SetSessionMarkerHere => out.log.push(format!("{} session marker at the start spot", self.id)),
            Command::TeleportToSessionMarker => {
                out.teleport = Some(self.start_at(&f));
                self.awaiting_teleport = true;
            }
            Command::OpenContinueRetry => {
                let killed = self.run.result() == Flow::Kill;
                let won = killed || self.run.result() == Flow::Win;
                out.log.push(format!("{} end options won={won} killed={killed}", self.id));
                self.dialog_open = true;
                // A photo finished from MagazinePromo answers at once: no dialog.
                match self.auto_end.take() {
                    Some(choice) => self.end_choice(choice),
                    None => out.dialog = Some(EndOptions { won, killed }),
                }
            }
            Command::Complete(c) => {
                out.finished = Some(c);
                presenter.manager.remove_owner(&self.id, &mut presenter.handlers);
                self.ended = true;
                // The leaders leave the world and the lines go (the session does it).
                self.pending.despawn.extend(self.leaders.iter_mut().filter_map(|l| l.npc.take()));
                self.pending.merge = self.pack.clone().filter(|_| !self.leaders.is_empty()).map(|p| (p, false));
                self.pending.scripted_lines = Some(None);
            }
            // AddHighlightUsingDefinition as objectivecomplete calls it (photo_skate2 @345-521, read 22 Dec): with the
            // objective's AllowAutoHighlightTiming, from SequenceBeginTime with the graph's own seconds (photos 0.25 / 0.25,
            // films 0.5 / 0.5); else the definition's seconds from now. The oldest is never dropped (arg 6 false). The
            // calls' killed half (and its longer lead) hangs on V.KilledIt, which photo_skate2 and objectives_shared only
            // ever set false (setup @53): a killed it photo is its killed objective's owned camera, the one with the shots.
            Command::AddHighlight { killed } => {
                let row = self.completed.pop_front().filter(|(k, _)| *k == killed).map(|(_, i)| i);
                let h = row.and_then(|i| self.objective_rows(killed).get(i)).and_then(|o| o.highlight.clone());
                let now = self.reel.now;
                if let Some(h) = h {
                    let def = h.definition();
                    let photo = kind(&self.file).photo();
                    let (begin, pre, post) = match (h.auto_timing, photo) {
                        (false, ..) => (now, 0.0, 0.0),
                        (true, true) => (self.reel.sequence_begin.unwrap_or(now), 0.25, 0.25),
                        (true, false) => (self.reel.sequence_begin.unwrap_or(now), 0.5, 0.5),
                    };
                    self.reel.highlights.add(&def, killed, false, begin as u32, now as u32, false, pre, post);
                    let shown = self.reel.highlights.list().last().map(|l| (l.start, l.end, l.scene.scene.clone()));
                    out.log.push(format!("{} highlight from {begin} to {now}: {shown:?}", self.id));
                }
            }
            Command::RemoveAllHighlights => self.reel.highlights.clear(),
            // The result's tier stays (a photo's single highlight is the one it shows).
            Command::PrepareReel { killed } => {
                if self.run.state() != State::DisplayPhoto {
                    self.reel.highlights.reel(killed);
                }
            }
            // A film's reel: every kept window (`reel.rs`); the film paused the world itself.
            Command::PlayHighlightReel if self.run.state() != State::DisplayPhoto => {
                let next = self.reel.play(&self.id, presenter, false);
                queue.extend(self.reel_next(next, out));
            }
            // display_photo: the photo NIS of the kept highlight; its shots answer NisChallengeNotify (reel_shown). Without
            // one the run goes on at once.
            Command::PlayHighlightReel => {
                let shot = self.reel.highlights.list().last().cloned();
                match shot {
                    Some(h) => {
                        out.log.push(format!("{} photo NIS {} frames {}..{}", self.id, h.scene.scene, h.start, h.end));
                        out.reel.clip = Some(PhotoReel { start: u64::from(h.start), end: u64::from(h.end), scene: h.scene.scene.clone(),
                            place: h.scene.located.then_some((h.scene.position, h.scene.direction)),
                            photographer: self.photographer_at.filter(|_| self.photographer.placed),
                            challenge: self.id.clone(), page: film(&self.file).and_then(|f| f.photo.clone()), clip: false, take: 0 });
                        self.reel_waiting = true;
                    }
                    None => queue.extend(self.run.handle(Event::NisChallengeNotify)),
                }
            }
            // FrontEnd.OpenPhotoSelection: the picker over the held shots; a run without a photo NIS takes it at once.
            Command::OpenPhotoSelection => {
                if self.reel.highlights.list().is_empty() {
                    queue.extend(self.run.handle(Event::NisComplete));
                } else {
                    out.log.push(format!("{} OpenPhotoSelection: the picker", self.id));
                    out.open_picker = true;
                    self.picker_open = true;
                }
            }
            // display_photo's PauseSimulation: the world holds while the photo NIS and the picker show (the presenter's
            // sim controller, as the presentations' PauseSim).
            Command::PauseSimulation(on) => {
                out.log.push(format!("{} PauseSimulation({on})", self.id));
                if let Ok(mut s) = presenter.sim.lock() {
                    s.pause_ops.push(on);
                }
            }
            other => out.log.push(format!("{} {other:?}", self.id)),
        }
    }

    /// The reel's next clip to the game, or the run told the reel is complete.
    fn reel_next(&mut self, next: super::reel::Next, out: &mut FtlOut) -> Vec<Command> {
        if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) { self.run.handle(Event::HighlightReelComplete) } else { Vec::new() }
    }

    /// The leaders' clocks: a pinned leader's is held for the world ticks since the last step, a moving one runs at the
    /// follower band's speed (it slows when the player falls behind, b969).
    fn step_leaders(&mut self, inputs: &RaceInputs, player: [f32; 3], positions: &[(u32, Option<[f32; 3]>)]) {
        let ticks = self.last_tick.map_or(0, |t| inputs.world_tick.saturating_sub(t));
        self.last_tick = Some(inputs.world_tick);
        for l in &self.leaders {
            let Some(npc) = l.npc else { continue };
            let at = positions.iter().find(|(n, _)| *n == l.id).and_then(|(_, p)| *p);
            let scale = match (self.band.as_ref(), at) {
                (Some(b), Some(at)) if l.moving => shaped_speed(1.0, 0.0, follower_band(at, l.forward, player, b), &BandTuning::default()),
                _ => 1.0,
            };
            self.pending.clocks.push(ClockUpdate { npc, held: if l.moving { 0 } else { ticks }, extra: 0, moving: l.moving, scale });
        }
    }

    pub fn state(&self) -> State {
        self.run.state()
    }

    pub fn result(&self) -> Flow {
        self.run.result()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leader_names_come_from_their_row_keys() {
        assert_eq!(display("rodney_mullen"), "#Rodney Mullen");
    }

    #[test]
    fn the_tick_constant_is_the_challenge_rate() {
        assert_eq!(TICKS_PER_SECOND, 60.0);
    }
}

#[cfg(test)]
mod overlap_tests {
    use super::overlaps;
    use crate::challenges::PieceSight;

    /// tut_skpk_02's target boxes against a quarter pipe's bounds (6 x 3 x 6 m) on its place, turned a quarter turn.
    #[test]
    fn the_two_target_boxes_hold_only_the_piece_on_its_place() {
        let target = |y: f32, z: f32| skate_core::triggers::OrientedBox::axis_aligned([-76.27, y - 0.1, z - 0.1], [-75.85, y + 0.1, z + 0.1]);
        let (low, high) = (target(0.29, -41.23), target(2.66, -43.72));
        let pipe = |x: f32, z: f32| PieceSight { middle: [x, 1.5, z], axes: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]], half: [3.0, 1.5, 3.0], ..Default::default() };
        let placed = pipe(-73.0, -41.0);
        assert!(overlaps(&placed, &low) && overlaps(&placed, &high));
        for off in [pipe(-72.0, -41.0), pipe(-73.0, -35.0), pipe(-64.0, -40.9)] {
            assert!(!(overlaps(&off, &low) && overlaps(&off, &high)));
        }
    }
}
