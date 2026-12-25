//! skate_vita (Phase 5 C4): the challenge host slot of the simulation. `Session::step` steps it after the living world
//! (upstream runs its challenge systems after `SimulationSet::Physics`). In this chunk it holds no host: it tracks the
//! player against the armed trigger volumes and gathers, once per tick, the facts a challenge host reads (upstream
//! `challenges.rs` `update_challenges`, `tutorial_run.rs` `Inputs`): volumes entered and exited, banked sequences,
//! tricks announced and done, the session marker placed or returned, pushes, the physical state and the pad.
//!
//! Nothing runs while no volume is armed and no challenge is active: free skate pays nothing.
pub mod contest;
pub mod contextual;
pub mod contest_speech;
pub mod director;
pub mod ftl;
pub mod hom;
pub mod objectives;
pub mod one_up;
pub mod otl;
pub mod ots;
pub mod presenter;
pub mod race;
pub mod reel;
pub mod rider_lines;
pub mod teams;
pub mod tutorial;
use crate::physics::SkaterRuntime;
use skate_core::triggers::{overlaps, Cylinder, OrientedBox, QueryShape};

/// A trigger volume a challenge armed: its id (the export's, as `u64`) and its oriented box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmedVolume {
    pub id: u64,
    pub shape: OrientedBox,
    /// The shape's bounds, for the broad test.
    min: [f32; 3],
    max: [f32; 3],
}

impl ArmedVolume {
    pub fn new(id: u64, shape: OrientedBox) -> Self {
        let (min, max) = shape.aabb();
        Self { id, shape, min, max }
    }

    /// A `career.pak` row's volume.
    pub fn from_row(v: &skate_data::career_rows::Volume) -> Self {
        Self::new(v.id, OrientedBox { center: v.center, axes: v.axes, half_extents: v.half_extents, fatness: v.fatness })
    }
}

/// One volume transition of the player (retail `cMsgTriggerEnterCollision` / `cMsgTriggerExitCollision`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolumeEvent {
    pub volume: u64,
    pub entered: bool,
}

/// The player's trigger bookkeeping: `skate_core::triggers::Tracker` for one body (enters in volume order first, then
/// exits in last tick's order; a volume no longer armed is forgotten without an exit), without allocating per tick.
#[derive(Clone, Debug, Default)]
pub struct PlayerTracker {
    /// Indices into the armed list the player was inside after the last update.
    inside: Vec<u32>,
    now: Vec<u32>,
}

impl PlayerTracker {
    pub fn clear(&mut self) {
        self.inside.clear();
    }

    /// The armed volumes the player is in, as ids.
    pub fn inside<'a>(&'a self, volumes: &'a [ArmedVolume]) -> impl Iterator<Item = u64> + 'a {
        self.inside.iter().map(move |&i| volumes[i as usize].id)
    }

    /// One update against `volumes` (the player's cylinder, or None while untracked: then every volume is exited).
    pub fn update(&mut self, query: Option<&Cylinder>, volumes: &[ArmedVolume], out: &mut Vec<VolumeEvent>) {
        self.now.clear();
        if let Some(q) = query {
            let (qmin, qmax) = q.aabb();
            for (i, v) in volumes.iter().enumerate() {
                let near = (0..3).all(|k| qmax[k] >= v.min[k] && qmin[k] <= v.max[k]);
                if near && overlaps(q, &v.shape) {
                    self.now.push(i as u32);
                }
            }
        }
        for &i in &self.now {
            if !self.inside.contains(&i) {
                out.push(VolumeEvent { volume: volumes[i as usize].id, entered: true });
            }
        }
        for &i in &self.inside {
            if !self.now.contains(&i) {
                out.push(VolumeEvent { volume: volumes[i as usize].id, entered: false });
            }
        }
        std::mem::swap(&mut self.inside, &mut self.now);
    }
}

/// A banked sequence (upstream `scoring_runtime::BankedSequence`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Banked {
    pub score: i32,
    pub wiped_out: bool,
    /// Completed tricks by trick category.
    pub tricks: [u16; crate::scoring_runtime::SEQUENCE_CATEGORIES],
    pub flipped: bool,
}

/// The movable objects a challenge watches, as the session saw them this tick (CS: film_univ_09's dumpsters).
#[derive(Clone, Debug, Default)]
pub struct DmoSight {
    /// The player holds a movable object (DMOs.IsGrabbingDMO).
    pub grabbing: bool,
    /// The EEntityTypes of the objects under the skater in the air (DMOs.IsOverDMO).
    pub over: Vec<u32>,
    /// What the last finished air did with the objects ([`contextual`]).
    pub last_air: Vec<skate_core::challenges::objectives::Achievement>,
    /// The EEntityType of the dropped object the skater rides (a rail ground: DMOs.IsOnDMO).
    pub on: Option<u32>,
    /// The challenge's spawned objects: (retail GUID, position).
    pub positions: Vec<(u64, [f32; 3])>,
    /// The Object Dropper (ObjectDropper.*).
    pub dropper: DropperSight,
}

/// The Object Dropper as the session saw it this tick (ObjectDropper.*, film_skpk_univ_01).
#[derive(Clone, Debug, Default)]
pub struct DropperSight {
    pub open: bool,
    pub catalog: bool,
    /// The catalogue id of the item in hand.
    pub held_item: Option<u64>,
    /// The items in hand.
    pub selected: u32,
    /// Where the item in hand is (its middle on the ground).
    pub held_at: Option<[f32; 3]>,
    /// The terrain id of the item in hand (0 none) and its turn: its right and up axes.
    pub held_id: u32,
    pub held_axes: Option<[[f32; 3]; 2]>,
    /// The editor's mode: manipulate, free camera, group select, the Quick Menu's main page, its Style / Colour pages.
    pub manipulate: bool,
    pub free_cam: bool,
    pub group_select: bool,
    pub quick_menu: bool,
    pub visual: bool,
    /// The items under the cursor (terrain id, catalogue id).
    pub highlighted: Vec<(u32, u64)>,
    /// The terrain pieces a lesson watches: dropped and spawned items and the one in hand.
    pub pieces: Vec<PieceSight>,
}

/// A terrain piece as the session saw it: its terrain id, its middle and its colour index.
#[derive(Clone, Debug, Default)]
pub struct PieceSight {
    pub id: u32,
    /// Its box in the world (the model's bounds as it stands): the middle, the axes, the half sizes.
    pub middle: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub half: [f32; 3],
    pub tint: u8,
}

/// What a challenge host reads about the tick that just ran. The lists are kept between ticks (cleared, not freed).
#[derive(Clone, Debug, Default)]
pub struct ChallengeFacts {
    /// The session's tick count after this tick.
    pub tick: u64,
    /// The running challenge's movable objects (filled by the session while a film has some).
    pub dmos: DmoSight,
    pub volumes: Vec<VolumeEvent>,
    pub banked: Vec<Banked>,
    /// The player's airs that ended landed this tick (the completed-air record) and counted grinds by length
    /// (cMsgAirCompleted / cMsgGrindCompleted; upstream 3973c613).
    pub airs: Vec<skate_core::challenges::contest_run::CompletedAir>,
    pub grinds: Vec<f32>,
    /// Trick keys announced (retail's began list) and completed (the ended list) this tick.
    pub began: Vec<u64>,
    pub done: Vec<u64>,
    /// The session marker this tick: true returned to, false placed.
    pub markers: Vec<bool>,
    pub pushes: u32,
    pub state_id: u32,
    pub in_sequence: bool,
    /// The raw pad: right stick y (up positive) and the triggers (0..1).
    pub right_stick_y: f32,
    pub triggers: [f32; 2],
    pub manual: Option<(bool, f32)>,
    pub pump_acceleration: f32,
    pub pump_user: bool,
    /// The rail being ground: [spline id, type signature].
    pub grind_rail: Option<[u64; 2]>,
    pub time_to_grind: f32,
    pub board_adjust: u32,
    pub teleport_pending: bool,
    /// The live skater and pad values the objective API reads besides the edges (b894 §3 / §4 / §6; upstream
    /// `LiveFacts`): half turns of spin in this air, riding fakie, the bumpers, the sticks' deflection, the raw right
    /// stick X, the speed (m/s) and the running line's score.
    pub spin_half_turns: u32,
    pub fakie: bool,
    /// Riding switch, and the body flips so far in this air.
    pub switch: bool,
    pub body_flips: u32,
    pub bumpers: [bool; 2],
    pub sticks: [f32; 2],
    pub right_stick_x: f32,
    pub speed: f32,
    pub sequence_score: i32,
    /// Wipeout.IsWipeoutOver: the bail pose's over flag (skeleton +599), read while in the bail.
    pub wipeout_over: bool,
    /// The profile's natural stance is goofy (HUDComponents.PlayerStance_IsRegular reads the profile byte, 826635A0,
    /// so switch does not change it).
    pub goofy: bool,
    /// The player's feet, head and hips (the trigger query's points).
    pub points: [[f32; 3]; 3],
    /// The last closed bail (Phase 5 CH: the career stats tracker's; the Hall of Meat reads it): bails closed so far, its
    /// score, the pose it closed in and its summary.
    pub bails_closed: u32,
    pub bail_score: u32,
    pub bail_pose: Option<usize>,
    pub bail: skate_core::hall_of_meat::BailSummary,
    /// The bail running now, for the Hall of Meat popup.
    pub bail_popup: Option<skate_core::career_stats::HomPopup>,
}

/// The slot `Session` owns.
#[derive(Default)]
pub struct ChallengeSlot {
    volumes: Vec<ArmedVolume>,
    tracker: PlayerTracker,
    /// A host is running (or a test asked for facts): the facts are gathered each tick.
    active: bool,
    /// The player's points are kept each tick even with nothing armed and no run (a director watching the sign-up
    /// spheres: a map with tutorials only has no volume to arm).
    pub track_player: bool,
    pub facts: ChallengeFacts,
    /// Per-tick cost of the slot, for the CHALLENGE log line: the last tick and the worst since the last take, ms.
    pub tick_ms: f32,
    pub max_ms: f32,
}

impl ChallengeSlot {
    /// Arms `volumes` (replacing the armed set: volumes left out are forgotten without exits, as retail removes them).
    /// A volume listed twice is armed once (a race's splits are its gates).
    pub fn arm(&mut self, mut volumes: Vec<ArmedVolume>) {
        let mut seen = std::collections::BTreeSet::new();
        volumes.retain(|v| seen.insert(v.id));
        let kept: Vec<u64> = self.tracker.inside(&self.volumes).collect();
        self.volumes = volumes;
        self.tracker.inside.clear();
        for id in kept {
            if let Some(i) = self.volumes.iter().position(|v| v.id == id) {
                self.tracker.inside.push(i as u32);
            }
        }
    }

    pub fn armed(&self) -> &[ArmedVolume] {
        &self.volumes
    }

    /// Starts or stops gathering the facts. Starting drops what the scoring kept from before (the lists fill while
    /// nobody reads them, up to their caps).
    pub fn set_active(&mut self, active: bool, skater: &mut SkaterRuntime) {
        if active && !self.active {
            skater.scoring.discard_challenge_lists();
            skater.animation_input.take_pushes();
        }
        self.active = active;
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// A world change: no volume, no state.
    pub fn reset(&mut self) {
        self.volumes.clear();
        self.tracker.clear();
        self.facts.volumes.clear();
    }

    /// One tick, after the living world. `marker_audio` = the session marker's sounds this tick.
    pub(crate) fn step(&mut self, ticks: u64, physics: &crate::physics::GamePhysics, skater: &mut SkaterRuntime, input: &crate::input::ControllerInput, marker_audio: &[u64]) {
        if !self.active && self.volumes.is_empty() && !self.track_player {
            return;
        }
        let started = std::time::Instant::now();
        let f = &mut self.facts;
        f.tick = ticks;
        f.volumes.clear();
        f.points = crate::trigger_volumes::player_points(skater);
        f.teleport_pending = skater.teleport_pending();
        f.wipeout_over = skater.player_input.physical.skeleton.over_599 != 0;
        // Retail moves the entity within the frame; ours a tick or two later: while a teleport is in flight the old
        // spot is not checked (upstream `trigger_volumes::update`).
        if !self.volumes.is_empty() && !f.teleport_pending {
            let [feet, head, hips] = f.points;
            let query = QueryShape::RETAIL.cylinder(feet, head, hips);
            self.tracker.update(query.as_ref(), &self.volumes, &mut f.volumes);
        }
        if self.active {
            f.banked.clear();
            f.began.clear();
            f.done.clear();
            f.airs.clear();
            f.grinds.clear();
            skater.scoring.drain_challenge_lists(&mut f.banked, &mut f.began, &mut f.done, &mut f.airs, &mut f.grinds);
            f.markers.clear();
            for &a in marker_audio {
                if a == crate::session_marker::AUDIO_SET {
                    f.markers.push(false);
                } else if a == crate::session_marker::AUDIO_RETURN {
                    f.markers.push(true);
                }
            }
            f.pushes = skater.animation_input.take_pushes();
            f.goofy = !skater.animation.regular_stance();
            f.state_id = skater.physical_state_id();
            f.in_sequence = skater.scoring.sequence_active();
            let raw = input.raw_input();
            f.right_stick_y = raw.right[1];
            f.triggers = raw.triggers;
            f.manual = skater.scoring.manual();
            f.pump_acceleration = skater.ground.pumping.pump_acceleration;
            f.pump_user = skater.ground.pumping.intentional_pumping != 0;
            f.grind_rail = (400..=405).contains(&f.state_id).then_some(skater.player_input.grind.rail_owner).flatten().and_then(|owner| physics.rail_guids(owner));
            let air = &skater.player_input.physical.air;
            f.time_to_grind = if air.flag_443 != 0 { air.collision_time_180 - air.time_in_state_176 } else { skate_core::challenges::api::NO_GRIND_TIME };
            f.board_adjust = skater.animation_input.fields.board_adjust;
            let length = |a: [f32; 2]| (a[0] * a[0] + a[1] * a[1]).sqrt().min(1.0);
            let v = skater.centre_of_mass_output.velocity;
            f.spin_half_turns = skater.scoring.half_turns();
            f.fakie = skater.animation.packet.riding_fakie;
            f.switch = skater.animation.packet.riding_switch;
            f.body_flips = skater.scoring.body_flips();
            f.bumpers = [raw.buttons & 0x0100 != 0, raw.buttons & 0x0200 != 0];
            f.sticks = [length(raw.left), length(raw.right)];
            f.right_stick_x = raw.right[0];
            f.speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            f.sequence_score = skater.scoring.sequence_score() as i32;
        }
        self.tick_ms = started.elapsed().as_secs_f32() * 1000.0;
        self.max_ms = self.max_ms.max(self.tick_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::triggers::Tracker;

    fn cyl(x: f32, z: f32) -> Cylinder {
        QueryShape::RETAIL.cylinder([x, 0., z], [x, 1.62, z], [x, 0.98, z]).unwrap()
    }

    /// The player tracker gives the core tracker's events, tick for tick, on a random walk through overlapping boxes,
    /// a volume set that changes on the way, and untracked ticks.
    #[test]
    fn the_player_tracker_matches_the_core_tracker() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rand = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f32 / (1u64 << 53) as f32
        };
        let boxes: Vec<ArmedVolume> = (0..12)
            .map(|i| {
                let c = [rand() * 20.0 - 10.0, 0.5, rand() * 20.0 - 10.0];
                let h = [0.5 + rand() * 3.0, 1.0, 0.5 + rand() * 3.0];
                ArmedVolume::new(100 + i, OrientedBox::axis_aligned([c[0] - h[0], c[1] - h[1], c[2] - h[2]], [c[0] + h[0], c[1] + h[1], c[2] + h[2]]))
            })
            .collect();
        let mut core: Tracker<u8, u64> = Tracker::default();
        let mut ours = PlayerTracker::default();
        let mut slot = ChallengeSlot::default();
        let (mut x, mut z) = (0.0f32, 0.0f32);
        let mut out = Vec::new();
        let mut total = 0;
        for tick in 0..20_000 {
            x = (x + rand() - 0.5).clamp(-12.0, 12.0);
            z = (z + rand() - 0.5).clamp(-12.0, 12.0);
            // Every 500 ticks a different subset is armed (dropped volumes are forgotten without exits).
            let armed: Vec<ArmedVolume> = boxes.iter().copied().filter(|v| (v.id + tick / 500) % 3 != 0).collect();
            if tick % 500 == 0 {
                slot.volumes = std::mem::take(&mut ours_volumes(&mut ours, &slot.volumes, &armed));
                slot.volumes = armed.clone();
            }
            let tracked = tick % 997 > 5;
            let query = tracked.then(|| cyl(x, z));
            let list: Vec<(u64, OrientedBox)> = slot.volumes.iter().map(|v| (v.id, v.shape)).collect();
            let bodies: Vec<(u8, Cylinder)> = query.iter().map(|q| (0u8, *q)).collect();
            let expected: Vec<VolumeEvent> = core
                .update(&bodies, &list)
                .into_iter()
                .map(|e| VolumeEvent { volume: e.volume, entered: e.transition == skate_core::triggers::Transition::Entered })
                .collect();
            out.clear();
            ours.update(query.as_ref(), &slot.volumes, &mut out);
            assert_eq!(out, expected, "tick {tick}");
            total += out.len();
        }
        assert!(total > 200, "the walk crossed volumes ({total} events)");
    }

    /// Keeps the tracker's indices pointing at the same volumes when the armed list changes (as `ChallengeSlot::arm`).
    fn ours_volumes(tracker: &mut PlayerTracker, old: &[ArmedVolume], new: &[ArmedVolume]) -> Vec<ArmedVolume> {
        let kept: Vec<u64> = tracker.inside(old).collect();
        tracker.inside.clear();
        for id in kept {
            if let Some(i) = new.iter().position(|v| v.id == id) {
                tracker.inside.push(i as u32);
            }
        }
        new.to_vec()
    }
}
