//! skate_vita addition: the live simulation session for the game loop.
//!
//! `Session::step` is one fixed tick in skate-game's system order, the same body as
//! the parity oracle's tick loop (tools/sim-oracle/harness/oracle_harness.rs `run`):
//! customiser preferences (PreUpdate), input publication, `controls::sample`, then
//! `frame::advance` unless the simulation has failed. `sim-oracle run-live` replays
//! the scenario corpus through this type and must give bit-identical dumps.
//! The caller owns the clock: it runs one step per `period()` (stock `clock.rs`).
use super::{frame, GamePhysics, PlayerControls, SkaterRuntime};
use skate_core::input::xbox::XboxState;
use std::path::Path;
use std::time::Duration;

/// Render-side presentation: the copied skate-game `presentation.rs` snapshots,
/// its `blend`, and the copied Bevy `Transform` they are made of.
pub use crate::presentation::{Snapshot, blend};
pub use crate::transform::Transform;

pub struct Session {
    graphs: crate::graph_runtime::StockGraphs,
    pub(crate) physics: GamePhysics,
    skater: SkaterRuntime,
    controls: PlayerControls,
    camera: crate::camera::CameraRuntime,
    input: crate::input::ControllerInput,
    /// The real pad for the session marker (Phase 5 C11, device 28 Nov): a pin zeroes the gameplay pad, but retail's marker
    /// (the TeleportManager) reads the pad on its own; Sessioning pins the player while it asks for a marker.
    marker_input: crate::input::ControllerInput,
    profile: serde_json::Value,
    ticks: u64,
    error: Option<String>,
    /// Presentation history, captured after every tick as skate-game's capture
    /// system does (render-only; it reads the simulation and never feeds back).
    presentation: crate::presentation::Presentation,
    /// skate_vita: the skater's audio publication (the reference's
    /// `game_audio::skate_events::observe`, run after every tick) and its memory.
    audio_cues: crate::audio_events::Cues,
    audio_seen: crate::audio_events::Seen,
    /// The world's spawn (ground anchor, heading), for `respawn`.
    spawn: ([f32; 3], f32),
    /// Manual session markers (off unless `set_session_markers(true)`: the oracle
    /// corpus never holds LB, but the dumps must not depend on this code).
    markers: Option<crate::session_marker::SessionMarker>,
    asset_root: std::path::PathBuf,
    /// Decoded stock animation keys are trimmed to this many bytes once a second;
    /// the bytes left after the last trim.
    animation_budget: usize,
    animation_bytes: usize,
    /// The placed props' streaming census (skate-game's `stream_dmos`, run after each tick).
    dmo_settings: crate::living_world::dmo_stream::DmoStreamGameSettings,
    dmo: crate::living_world::dmo_stream::DmoStreamState,
    /// Each prop's template range (MOBJ `first_index`, `index_count`), by id.
    prop_templates: std::collections::HashMap<u32, (u32, u32)>,
    /// The loaded world's name and its living world (population and traffic; off unless
    /// `start_living_world`: the oracle corpus runs without it).
    map_name: Option<String>,
    pub(crate) living: Option<crate::living_world::LivingWorldState>,
    /// The local player's career stats (off unless `start_career_stats`: the oracle corpus runs without them).
    career: Option<crate::career_stats::CareerStatsTracker>,
    /// skate_vita: the Object Dropper (made when it first opens; its scene stays with the world).
    pub(crate) dropper: Option<crate::object_dropper::world::Dropper>,
    /// skate_vita (CS): the running challenge's setup the session made (`Director::world_setup`'s key) and its movable
    /// objects: (GUID, scene id).
    film_setup: Option<((String, usize), Vec<(u64, u32)>)>,
    /// The objects under the player, while a challenge asks (DMOs.IsOverDMO, DidAchievement).
    contextual: crate::challenges::contextual::Contextual,
    /// The director's restart count when the film's objects were last placed.
    film_restarts: u32,
    /// A run's teleport the skater could not take yet (another was in flight): tried again every tick.
    run_teleport: Option<([[f32; 4]; 4], bool)>,
    /// A running film's catalogue filter (ObjectDropper.SetCatalogFilter: catalogue ids), cleared when it ends.
    dropper_filter: Option<Vec<String>>,
    /// The "All objects" setting (ours): the catalogue lists every item anywhere.
    dropper_all: bool,
    /// The "Free camera" setting (ours): the open world's dropper camera follows the cursor instead of standing still.
    dropper_free_camera: bool,
    /// The measuring limits (D6d; the Vita's debug overlay).
    dropper_measure: bool,
    /// The editor asked for, waiting for the skater to stop: ticks waited.
    dropper_pending: Option<u32>,
    /// Where the skater stood when the editor opened (a teleport matrix): leaving the editor returns there.
    editor_return: Option<[[f32; 4]; 4]>,
    /// skate_vita (Phase 5 C4): the challenge host slot (armed volumes, the per-tick facts).
    challenges: crate::challenges::ChallengeSlot,
    /// Phase 5 C7: discovery, sign-up and the own the spot run (None until a host installs one).
    director: Option<crate::challenges::director::Director>,
    /// A challenge pins the player (retail AI.PinAI / cMsgPinPlayer): the pad drives nothing and the force-brake bit is
    /// set (upstream `input.rs` `player_pinned`, `GamePhysics::set_pinned`).
    pinned: bool,
    /// A lesson holds the skater (force brake) with the pad left to its restriction mask.
    held: bool,
    /// A presentation's PauseSim holds the world: the tick runs the challenge slot and the director only.
    world_paused: bool,
    /// The presentation's session marker blocks (set, use), kept for a marker made later.
    marker_blocks: (bool, bool),
    /// A presentation's DisableObjectDropper: the editor may not open.
    dropper_blocked: bool,
    /// A presentation's SetSimRate: the timestep requested every tick while set (upstream posts it each frame).
    sim_rate: Option<f32>,
}

/// A placed prop streamed in, as the renderer draws it: its template range in the props
/// render and its pose (origin, basis columns).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropPose {
    /// The prop body's stable id (the replay recorder's key).
    pub id: u32,
    pub first_index: u32,
    pub index_count: u32,
    pub origin: [f32; 3],
    pub basis: [[f32; 3]; 3],
    /// The instance's per-axis scale (1 for most props).
    pub scale: [f32; 3],
}

/// A shared view of the static collision world ([`Session::camera_world`]).
pub struct CameraWorld(std::sync::Arc<skate_core::physics::board_world::BoardWorld>);

impl CameraWorld {
    /// The gameplay camera's fat line (`camera::world_query::line`) from `from` to `to` with `radius`: the first hit's
    /// fraction along the segment and the hit normal.
    pub fn sweep(&self, from: glam::Vec3, to: glam::Vec3, radius: f32) -> Option<(f32, glam::Vec3)> {
        let lanes = |v: glam::Vec3| [v.x, v.y, v.z, 0.0];
        let hit = crate::camera::world_query::line(&self.0, lanes(from), lanes(to), radius).ok()?;
        (hit.hit != 0).then(|| (hit.fraction, glam::Vec3::new(hit.normal[0], hit.normal[1], hit.normal[2])))
    }
}

/// Default bound of the decoded stock animation keys (M7).
pub const ANIMATION_BUDGET: usize = 24 << 20;

pub use crate::scoring_runtime::HudFeed;

/// See `Session::manual_view`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ManualView {
    pub active: bool,
    pub value: f32,
}

/// The score module's state for a HUD (M7): what skate-game's removed `hud_input`
/// published to its scoring movie.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Score {
    /// The trick being scored (localization id, e.g. `ID_TRICK_FLIP_KICKFLIP`).
    pub trick: String,
    pub stance: [bool; 3],
    /// Points of the current sequence (with the multiplier).
    pub sequence: f32,
    /// Points of the current line, and the line timer in seconds.
    pub line: f32,
    pub line_time: f32,
    pub multiplier: f32,
    /// Banked total of the session.
    pub total: f32,
    pub clean: bool,
    pub sketchy: bool,
}

/// A trick the score module recognized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trick {
    /// Localization id, e.g. `ID_TRICK_FLIP_KICKFLIP`.
    pub label: String,
    pub switch: bool,
    pub fakie: bool,
    pub nollie: bool,
}

/// What a step produced, for the caller's display or logging.
#[derive(Clone, Debug, Default)]
pub struct StepReport {
    /// The trick the score module recognized this tick (`new_trick`).
    pub new_trick: Option<Trick>,
    /// The tick's simulation error; the session stays failed afterwards.
    pub error: Option<String>,
    /// Native audio ids of this tick's session marker events (`AUDIO_*`).
    pub marker_audio: Vec<u64>,
    /// The Object Dropper's events this tick (while it is open).
    pub editor: Vec<crate::object_dropper::Event>,
}

/// skate-game's `LivingWorldPlugin` switches (PR #52 `618e824`): prop grab (Move Object on
/// the authored grab records) and skitching are always on in the game (process-wide; the oracle
/// corpus and the unit tests keep them off, as upstream's tests do).
pub fn enable_game_switches() {
    crate::physics::prop_dynamics::set_prop_grab_enabled(true);
    crate::physics::set_skitch_enabled(true);
}

/// The asked-for editor's wait (retail `8270A5F0`): at most 4 s (`0x82257308`), the skater taken as stopped below
/// 0.2 m/s once the brake has had a quarter second; B held meanwhile (the skater's brake).
const DROPPER_WAIT: u32 = 240;
const DROPPER_SETTLE: u32 = 15;
const DROPPER_STOPPED: f32 = 0.2;
const DROPPER_BRAKE: u16 = 0x2000;

impl Session {
    /// The production load in skate-game's order (manifest, graphs, physics, skater,
    /// controls, camera). `difficulty` is `easy`, `normal` or `hardcore`.
    pub fn load(asset_root: &Path, difficulty: &str) -> Result<Self, String> {
        Self::load_map(asset_root, difficulty, None)
    }

    /// The same load on a retail map instead of the Course: `validate_runtime`, then
    /// the map's collision, rails and spawn, as skate-game's map startup does. The
    /// decoded map is dropped once the world is built.
    pub fn load_map(
        asset_root: &Path,
        difficulty: &str,
        map: Option<skate_data::skate_map::SkateMap>,
    ) -> Result<Self, String> {
        let difficulty = crate::difficulty::Difficulty::parse(difficulty)?;
        if let Some(map) = &map {
            crate::skate_world::validate_runtime(map)?;
        }
        let spawn = map.as_ref().map_or(([0.0, super::ground::HEIGHT, 0.0], 0.0), |m| (m.spawn, m.heading));
        let manifest = skate_data::GameAssets::load(asset_root).map_err(|e| format!("{e:?}"))?;
        let graphs = crate::graph_runtime::StockGraphs::load(asset_root, &manifest)?;
        let physics = GamePhysics::load_with_difficulty(asset_root, map.as_ref(), difficulty)?;
        // The props' templates for drawing them (only when the world has props).
        let prop_templates = match (&map, physics.prop_dynamics()) {
            (Some(map), Some(_)) => crate::skate_world::prop_template_ranges(asset_root, &map.name),
            _ => Default::default(),
        };
        let map_name = map.as_ref().map(|m| m.name.clone());
        drop(map);
        let skater = SkaterRuntime::load(asset_root, &graphs, &physics, difficulty.key())?;
        let controls = PlayerControls::load(asset_root)?;
        let camera = crate::camera::CameraRuntime::load(asset_root)?;
        let mut session = Self {
            graphs,
            physics,
            skater,
            controls,
            camera,
            input: crate::input::ControllerInput::default(),
            marker_input: crate::input::ControllerInput::default(),
            profile: serde_json::json!({}),
            ticks: 0,
            error: None,
            presentation: Default::default(),
            audio_cues: Default::default(),
            audio_seen: Default::default(),
            spawn,
            animation_budget: ANIMATION_BUDGET,
            animation_bytes: 0,
            dmo_settings: Default::default(),
            dmo: Default::default(),
            prop_templates,
            map_name,
            living: None,
            career: None,
            dropper: None,
            film_setup: None,
            contextual: Default::default(),
            film_restarts: 0,
            run_teleport: None,
            dropper_filter: None,
            dropper_all: false,
            dropper_free_camera: false,
            dropper_measure: false,
            dropper_pending: None,
            editor_return: None,
            challenges: Default::default(),
            director: None,
            pinned: false, held: false,
            world_paused: false,
            marker_blocks: (false, false),
            dropper_blocked: false,
            sim_rate: None,
            markers: None,
            asset_root: asset_root.to_path_buf(),
        };
        // The census's first pass parks the props far from the spawn while the session
        // loads (a district's hundreds of props: 1.3 s on the Vita when it ran on the first tick),
        // then the props left streamed in get their collision.
        if session.physics.prop_dynamics().is_some() {
            let observers: Vec<_> = crate::living_world::local_observer(&session.physics, &session.skater).into_iter().collect();
            crate::living_world::dmo_stream::stream(session.dmo_settings, &session.asset_root, 0, &observers, None, &mut session.physics, &mut session.dmo);
            session.physics.prepare_props();
        }
        Ok(session)
    }

    /// Starts the living world of the loaded world (its population and traffic) with
    /// `settings`; false when the world has no living-world data (parks, the Course).
    /// Starts the career stats from these totals (the game's saved ones); they count from the next tick.
    pub fn start_career_stats(&mut self, stats: skate_core::career_stats::CareerStats) {
        self.career = Some(crate::career_stats::CareerStatsTracker::new(stats));
    }

    /// The career stats totals when they changed since the last call (the game saves them).
    pub fn changed_career_stats(&mut self) -> Option<&skate_core::career_stats::CareerStats> {
        let career = self.career.as_mut().filter(|c| c.dirty)?;
        career.dirty = false;
        Some(&career.stats)
    }

    pub fn start_living_world(&mut self, settings: crate::living_world::LivingWorldSettings) -> bool {
        self.living = self.map_name.as_deref().and_then(|map| crate::living_world::LivingWorldState::load(&self.asset_root, map, settings));
        if let Some(living) = &mut self.living {
            living.npcs.scores = crate::living_world::npc_skaters::NpcScoreClips(crate::graph_host::motion::stock_score_clips(&self.graphs.motion.source));
        }
        self.living.is_some()
    }
    /// Phase 5 C11d: the save skater slots (1..4) whose teammate may join the free-roam pool and be called
    /// (`SkaterWorld::eligible`); applied to the loaded district, so the game sets it again after each world load.
    pub fn set_teammate_slots(&mut self, slots: &std::collections::BTreeSet<u32>) {
        if let Some(skaters) = self.living.as_mut().and_then(|l| l.population.skaters.as_mut()) {
            skaters.filled_slots.clone_from(slots);
        }
    }
    /// Changes the living world's settings (the menu); in effect from the next tick.
    pub fn set_living_settings(&mut self, settings: crate::living_world::LivingWorldSettings) {
        if let Some(living) = &mut self.living {
            living.settings = settings;
        }
    }
    /// The GLB paths of the living world's car models (`CarPose::model` indexes them; the
    /// bake stores each drawable at the path with `.car` for `.glb`).
    pub fn car_models(&self) -> Vec<String> {
        self.living.as_ref().map_or_else(Vec::new, |l| l.car_models().to_vec())
    }
    /// The traffic cars as the renderer draws them (empty without a living world).
    pub fn car_poses(&self, out: &mut Vec<crate::living_world::CarPose>) {
        match &self.living {
            Some(living) => living.car_poses(out),
            None => out.clear(),
        }
    }
    /// The NPC skaters as the renderer draws them (empty without a living world).
    pub fn npc_poses(&self, out: &mut Vec<crate::living_world::npc_skaters::NpcPose>) {
        match &self.living {
            Some(living) => living.npc_poses(out),
            None => out.clear(),
        }
    }
    /// The ped model recipes (`PedPose::model` indexes them).
    pub fn ped_models(&self) -> Vec<String> {
        self.living.as_ref().map_or_else(Vec::new, |l| l.ped_models())
    }
    /// The peds in view as the renderer draws them (`models` = `ped_models()`).
    pub fn ped_poses(&self, models: &[String], out: &mut Vec<crate::living_world::peds::PedPose>) {
        match &self.living {
            Some(living) => living.ped_poses(models, out),
            None => out.clear(),
        }
    }
    /// The hand prop models (asset paths of the baked `.hprop` files).
    pub fn hand_prop_models(&self) -> Vec<String> {
        self.living.as_ref().map_or_else(Vec::new, |l| l.hand_prop_models())
    }
    /// The released hand props as the renderer draws them.
    pub fn hand_prop_poses(&self, out: &mut Vec<crate::living_world::peds::HandPropPose>) {
        match &self.living {
            Some(living) => living.hand_prop_poses(&self.physics, out),
            None => out.clear(),
        }
    }
    /// The ped rig (bone names, parents, animated flags).
    pub fn ped_rig(&self) -> Option<(Vec<String>, Vec<i32>, Vec<bool>)> {
        self.living.as_ref().map(|l| l.ped_rig())
    }
    /// The population counts (skaters, peds, cars) for diagnostics.
    /// Call a skater by character key (FE 62 Call Skater): the living world places it next (None: no living world).
    pub fn call_skater(&mut self, key: &str) -> Option<skate_core::living_world::CallOutcome> {
        self.living.as_mut().map(|l| l.population.world.call_skater(key))
    }
    /// Dismiss a called skater: its slot frees, a spawned one rides on as an ambient skater. True when it was called.
    pub fn dismiss_skater(&mut self, key: &str) -> bool {
        self.living.as_mut().is_some_and(|l| l.population.world.dismiss_skater(key))
    }
    /// The called skaters' NPC serials (the ones riding now), oldest first.
    pub fn called_serials(&self) -> Vec<u32> {
        self.living.as_ref().map_or_else(Vec::new, |l| l.population.world.companions().iter().filter_map(|c| c.serial).collect())
    }
    /// The actors with a follow indicator (a follow the leader's leader): the trail is drawn over them.
    pub fn follow_serials(&self) -> Vec<u32> {
        self.director.as_ref().map_or_else(Vec::new, |d| d.follow_serials())
    }
    /// The called skaters' character keys, oldest first.
    pub fn called_skaters(&self) -> Vec<String> {
        self.living.as_ref().map_or_else(Vec::new, |l| l.population.world.companions().iter().map(|c| c.key.clone()).collect())
    }
    pub fn living_counts(&self) -> Option<[usize; 3]> {
        use skate_core::living_world::Kind;
        self.living.as_ref().map(|l| [Kind::Skater, Kind::Pedestrian, Kind::Vehicle].map(|k| l.population.world.count(k)))
    }

    /// The peds' behaviour at a glance (diagnostics): how many peds are in each AI graph state, the
    /// live conversations and chase groups. Empty without peds or their graph.
    pub fn ped_brain_summary(&self) -> String {
        let Some(l) = self.living.as_ref() else { return String::new() };
        let Some(graph) = l.peds.data.graph.as_deref() else { return String::new() };
        let mut states = std::collections::BTreeMap::<&str, usize>::new();
        for e in l.peds.index.values() {
            *states.entry(e.mind.state_name(graph)).or_default() += 1;
        }
        let states: Vec<String> = states.iter().map(|(k, n)| format!("{k}:{n}")).collect();
        format!("states [{}] conversations {} chases {}", states.join(" "), l.peds.conversations.map.len(), l.peds.chase_groups.0.len())
    }

    /// Turns the manual session markers on or off (LB held shows the prompt;
    /// LB + D-pad down places a marker, LB + D-pad up held returns to it).
    /// Opens the Object Dropper at the skater (the phone's dropper row): its catalogue and tuning come from the baked
    /// catalogue (`object_dropper::world::CATALOG`).
    pub fn open_editor(&mut self) -> Result<(), String> {
        if self.dropper.is_none() {
            self.dropper = Some(crate::object_dropper::world::Dropper::load(&self.asset_root, &self.physics, self.map_name.as_deref())?);
        }
        let (at, _) = self.board();
        let yaw = self.camera_yaw();
        // The skater faces where the camera looks (the camera yaw is the heading turned half a circle).
        let (s, c) = (yaw + std::f32::consts::PI).sin_cos();
        self.editor_return = Some([[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [at[0], at[1], at[2], 1.0]]);
        // Edit Park (FE 0x35) in a skate.Park, the phone's Object Dropper (FE 0x37) in the open world.
        let variant = if self.physics.is_park() { crate::object_dropper::Variant::Park } else { crate::object_dropper::Variant::World };
        let listing = self.dropper_listing(self.dropper_all).unwrap_or_default();
        let limits = if self.dropper_measure { crate::object_dropper::Limits::measure() } else { crate::object_dropper::Limits::default() };
        if let Some(dropper) = &mut self.dropper {
            dropper.open(glam::Vec3::from_array(at), yaw, variant, listing, self.dropper_free_camera);
            dropper.set_limits(limits);
        }
        Ok(())
    }

    /// The loaded world is a skate.Park (the phone's Edit Park and Reset All Props rows), not the open world.
    pub fn in_skate_park(&self) -> bool {
        self.physics.is_park()
    }

    /// The Object Dropper's measure line (D6d, the budgets set from device measurements): what the world holds against
    /// the limits, None before the editor first opened. `used` counts the world's items; the frame and sim times are
    /// in the same log.
    pub fn dropper_usage_line(&self) -> Option<String> {
        let editor = self.dropper.as_ref()?.editor()?;
        let used = editor.scene.usage(&editor.catalog);
        let l = &editor.limits;
        let m = editor.meter();
        let catalogue_items = editor.scene.items.iter().filter(|p| p.origin == crate::object_dropper::Origin::Dropped || p.tint != 0).count();
        let awake = self.physics.prop_dynamics().map_or(0, |d| d.awake_runtime());
        Some(format!(
            "DROPPER usage: memory {:.1}/{:.1} MiB, terrain {} pieces / {} of {} triangles, props {}/{} ({awake} awake), catalogue-drawn items {}, meter terrain {:.2} props {:.2}",
            used.memory as f64 / 1048576.0,
            l.memory as f64 / 1048576.0,
            used.terrain_pieces,
            used.terrain_cost,
            l.terrain_cost,
            used.props_dropped,
            l.props_dropped,
            catalogue_items,
            m.terrain[0],
            m.props[0],
        ))
    }

    /// The measuring limits (`Limits::measure`), taken at the next opening.
    pub fn set_dropper_measure(&mut self, on: bool) {
        self.dropper_measure = on;
    }

    /// The camera graph's `IsCameraTypeActive` value: 0 Low, 1 High (retail settings +0xBC). A session starts on the
    /// reference's new-profile Low.
    pub fn set_camera_type(&mut self, value: u32) {
        self.camera.set_camera_type(value);
    }

    /// The "All objects" setting: the catalogue lists every item anywhere (taken at the next opening).
    pub fn set_dropper_all(&mut self, all: bool) {
        self.dropper_all = all;
    }

    /// The "Free camera" setting: the open world's dropper camera moves with the cursor (taken at the next opening).
    pub fn set_dropper_free_camera(&mut self, free: bool) {
        self.dropper_free_camera = free;
    }

    /// The open editor, for its screen.
    pub fn dropper_editor(&self) -> Option<&crate::object_dropper::Editor> {
        self.dropper.as_ref()?.editor()
    }

    /// The Quick Menu's Style / Branding list (the movie's `Game.OnMenuHilight` / `OnMenuSelect`): row `index`
    /// highlighted or selected.
    pub fn dropper_quick_list(&mut self, index: usize, select: bool) {
        if let Some(dropper) = &mut self.dropper {
            dropper.quick_list(index, select, &mut self.physics, &self.asset_root);
        }
    }

    /// The Quick Menu's screen modes posted since the last call (`object_dropper::quick::screen`).
    pub fn take_dropper_quick_posts(&mut self) -> Vec<u8> {
        self.dropper.as_mut().map(|d| d.take_quick_posts()).unwrap_or_default()
    }

    /// The screen modes the editor posted since the last call (`object_dropper::screen`).
    pub fn take_dropper_posts(&mut self) -> Vec<u8> {
        self.dropper.as_mut().map(|d| d.take_posts()).unwrap_or_default()
    }

    /// The phone's Object Dropper row: the editor opens once the skater has stopped (`8270A5F0`; the skater brakes
    /// meanwhile).
    pub fn request_editor(&mut self) {
        if !self.editor_open() && self.dropper_pending.is_none() && !self.dropper_blocked {
            self.dropper_pending = Some(0);
        }
    }

    /// The editor is asked for and waits for the skater to stop.
    pub fn editor_pending(&self) -> bool {
        self.dropper_pending.is_some()
    }

    pub fn editor_open(&self) -> bool {
        self.dropper.as_ref().is_some_and(|d| d.is_open())
    }

    pub fn close_editor(&mut self) {
        if let Some(dropper) = &mut self.dropper {
            dropper.close(&mut self.physics, &self.asset_root);
        }
        self.leave_editor();
    }

    /// Leaving the editor puts the skater back where the editor opened (a loaded park goes to the spawner).
    fn leave_editor(&mut self) {
        match self.editor_return.take() {
            Some(pose) => {
                if let Err(error) = self.skater.travel_to(pose) {
                    tracing::warn!("SKATE_DROPPER: back to where the editor opened: {error}");
                }
            }
            None => self.to_spawner(),
        }
    }

    /// Closing the park editor puts the skater at the park's spawner (retail `825CB440`); the open world's dropper
    /// leaves the skater where it was.
    fn to_spawner(&mut self) {
        let Some(pose) = self.dropper.as_ref().filter(|_| self.physics.is_park()).and_then(|d| d.spawner_pose()) else { return };
        if let Err(error) = self.skater.travel_to(pose) {
            tracing::warn!("SKATE_DROPPER: to the spawner: {error}");
        }
    }

    /// The world's Object Dropper edits as a save file's bytes, when they changed since the last call (the caller
    /// writes them, off the simulation thread).
    pub fn take_dropper_save(&mut self) -> Option<Vec<u8>> {
        self.dropper.as_mut()?.take_save().map(|s| s.to_bytes())
    }

    /// Replays a world's saved edits (`take_dropper_save`'s bytes) after the world loaded.
    pub fn restore_dropper(&mut self, bytes: &[u8]) -> Result<(), String> {
        let saved = crate::object_dropper::save::Saved::from_bytes(bytes)?;
        if self.dropper.is_none() {
            self.dropper = Some(crate::object_dropper::world::Dropper::load(&self.asset_root, &self.physics, self.map_name.as_deref())?);
        }
        if let Some(dropper) = &mut self.dropper {
            dropper.restore(&saved, &mut self.physics, &self.asset_root);
        }
        Ok(())
    }

    /// Every Object Dropper edit undone: the park back to its layout, the dropped items gone (the save follows), and
    /// the world's props moved by play back on their spawn pose (retail's reset question in the open world,
    /// `825C6638` -> `82884100` on the DMO manager). An open editor stays open.
    pub fn reset_dropper(&mut self) {
        if let Some(dropper) = &mut self.dropper {
            dropper.reset_all(&mut self.physics, &self.asset_root);
        }
        let props = self.physics.reset_moved_props();
        tracing::info!("SKATE_DROPPER: reset all, {} props back", props.len());
        // During a film the park goes back to the film's layout and its objects (the reset undid both). NOT RETAIL
        // YET: whether retail offers Reset All Props during a film is not traced.
        if self.film_setup.take().is_some() {
            self.relay_film_setup("reset all");
        }
    }

    /// The street sweeper code (82510850): every moved object back to its place; a player's drops stay.
    pub fn reset_moved_objects(&mut self) {
        let props = self.physics.reset_moved_props();
        tracing::info!("CHEAT street sweeper: {} props back", props.len());
        // A film's objects go back to where the film puts them.
        if self.film_setup.take().is_some() {
            self.relay_film_setup("street sweeper");
        }
    }

    /// The running film's layout laid again and its objects put back where the film puts them (Restart Challenge,
    /// Reset All Props during a film).
    fn relay_film_setup(&mut self, why: &str) {
        let Some(setup) = self.director.as_ref().and_then(|d| d.world_setup()) else { return };
        if let Some(d) = self.dropper.as_mut() {
            d.remove_challenge_props(&mut self.physics, &self.asset_root);
        }
        let mut log = Vec::new();
        self.lay_film_setup(setup, &mut log);
        if let Some(d) = self.director.as_mut() {
            for line in log {
                d.log_error(format!("{line} ({why})"));
            }
        }
    }

    /// The catalogue's choice: an item id of `dropper_catalog()`.
    pub fn editor_choose(&mut self, item: &str) -> Vec<crate::object_dropper::Event> {
        self.dropper.as_mut().map(|d| d.choose(item)).unwrap_or_default()
    }

    /// What the catalogue lists in this world (`Catalog::listing`): a park everything, the open world the props of
    /// the DMO banks it loads; `all` (the "All objects" setting) everything anywhere.
    pub fn dropper_listing(&self, all: bool) -> Option<Vec<(String, Vec<(String, Vec<String>)>)>> {
        let catalog = self.dropper.as_ref()?.catalog();
        if let Some(ids) = &self.dropper_filter {
            return Some(catalog.listing_of(ids));
        }
        Some(catalog.listing(self.physics.is_park(), self.map_name.as_deref().unwrap_or_default(), all))
    }

    pub fn dropper_catalog(&self) -> Option<&crate::object_dropper::Catalog> {
        self.dropper.as_ref().map(|d| d.catalog())
    }

    /// The skate.park being skated as a retail `.park` file's bytes (Save Park), None outside a park; the Object
    /// Dropper's catalogue loads if it has not yet.
    pub fn park_file(&mut self) -> Option<Vec<u8>> {
        if !self.physics.is_park() {
            return None;
        }
        if self.dropper.is_none() {
            match crate::object_dropper::world::Dropper::load(&self.asset_root, &self.physics, self.map_name.as_deref()) {
                Ok(d) => self.dropper = Some(d),
                Err(error) => {
                    tracing::warn!("SKATE_PARK: {error}");
                    return None;
                }
            }
        }
        let asset_root = self.asset_root.clone();
        self.dropper.as_mut().map(|d| d.park_bytes(&asset_root))
    }

    /// The skate.park has Object Dropper edits not saved yet.
    pub fn park_unsaved(&self) -> bool {
        self.dropper.as_ref().is_some_and(|d| d.unsaved())
    }

    /// Lays a saved skate.park (`.park` bytes, My Parks) over the park being skated (the editor closes first); the
    /// skater goes to its spawner. Returns the pieces kept, dropped and refused (over the budgets).
    pub fn load_park(&mut self, bytes: &[u8]) -> Result<(usize, usize, usize), String> {
        if !self.physics.is_park() {
            return Err("not in a skate.park".into());
        }
        if self.dropper.is_none() {
            self.dropper = Some(crate::object_dropper::world::Dropper::load(&self.asset_root, &self.physics, self.map_name.as_deref())?);
        }
        let Some(dropper) = self.dropper.as_mut() else { return Err("no dropper".into()) };
        let counts = dropper.load_park(bytes, self.map_name.as_deref(), &mut self.physics, &self.asset_root)?;
        self.to_spawner();
        Ok(counts)
    }

    /// Park Setup's lots and templates (none before the dropper first loaded).
    pub fn park_lots(&self) -> Vec<crate::object_dropper::world::ParkLot> {
        self.dropper.as_ref().map(|d| d.lots().to_vec()).unwrap_or_default()
    }

    /// Lays a Park Setup template (New Park: `world`, the template row's key, on this park's map) over the park being
    /// skated, as [`Self::load_park`]; it counts as saved.
    pub fn load_template(&mut self, world: &str) -> Result<(usize, usize, usize), String> {
        if self.dropper.is_none() {
            self.dropper = Some(crate::object_dropper::world::Dropper::load(&self.asset_root, &self.physics, self.map_name.as_deref())?);
        }
        let bytes = self.dropper.as_ref().ok_or("no dropper")?.template_park(world, &self.asset_root)?;
        self.load_park(&bytes)
    }

    /// The park teleporters the player placed (none before the editor first opened).
    pub fn dropper_teleporters(&self) -> Vec<crate::object_dropper::world::ParkTeleporter> {
        self.dropper.as_ref().map(|d| d.teleporters()).unwrap_or_default()
    }

    /// What the renderer draws of the editor and of the world's edits (none before the editor first opened).
    pub fn dropper_frame(&self) -> Option<crate::object_dropper::world::DropperFrame> {
        self.dropper.as_ref().map(|d| d.frame(&self.physics))
    }

    /// The camera's heading around the skater (yaw about +y; 0 looks down -z), for opening the editor behind them.
    fn camera_yaw(&self) -> f32 {
        self.presentation
            .pair()
            .map(|(_, current)| {
                // The camera looks down its -z (a Bevy transform).
                let f = current.camera.rotation * glam::Vec3::NEG_Z;
                (-f.x).atan2(-f.z)
            })
            .unwrap_or(0.0)
    }

    /// The serial of the skater a challenge's camera follows, and its black overlay's alpha.
    pub fn challenge_staging(&self) -> (Option<u32>, f32) {
        let staging = self.director.as_ref().map_or_else(Default::default, |d| d.staging());
        (staging.watch.map(|id| id.serial), staging.fade)
    }

    pub fn set_session_markers(&mut self, on: bool) -> Result<(), String> {
        self.markers = if on { Some(crate::session_marker::SessionMarker::new(&self.asset_root)?) } else { None };
        if let Some(m) = self.markers.as_mut() {
            m.blocks = self.marker_blocks;
        }
        Ok(())
    }
    /// What the marker overlay shows.
    /// The manual's state for the on-screen meter (a read-only tap): `value` is the measured
    /// deck tilt as a fraction of the maximum tilt (-1 tail .. 1 nose), `active` while a
    /// manual is held.
    pub fn manual_view(&self) -> ManualView {
        let m = &self.skater.ground.manual;
        let max = self.skater.ground_settings.manual_max_tilt();
        let value = if max > 0.0 && m.measured_angle.is_finite() { (m.measured_angle / max).clamp(-1.0, 1.0) } else { 0.0 };
        ManualView { active: m.elapsed != 0.0, value }
    }
    /// Streamed collision diagnostics (see `GamePhysics::window_stats`).
    pub fn window_stats(&self) -> Option<(u32, f32, f32, usize)> {
        self.physics.window_stats()
    }
    /// An anywhere photo runs: the phone's third row places the photographer.
    pub fn photographer_armed(&self) -> bool {
        self.director.as_ref().is_some_and(|d| d.photographer_armed())
    }

    /// The phone's Place Photographer: at the player's root (retail 826682B0).
    pub fn place_photographer(&mut self) -> bool {
        let at = self.skater.animated_skeleton.roots.animation_to_world;
        self.director.as_mut().is_some_and(|d| d.place_photographer(&at))
    }

    pub fn marker_view(&self) -> crate::session_marker::MarkerView {
        self.markers.as_ref().map_or_else(Default::default, |m| m.view)
    }
    /// Gameplay resumes after a menu: nothing happens until LB is released.
    pub fn suspend_session_markers(&mut self) {
        if let Some(m) = &mut self.markers {
            m.suspend();
        }
    }

    /// Changes the decoded-animation bound (bytes; see `ANIMATION_BUDGET`).
    pub fn set_animation_budget(&mut self, bytes: usize) {
        self.animation_budget = bytes;
    }
    /// Decoded stock animation bytes after the last trim.
    pub fn animation_bytes(&self) -> usize {
        self.animation_bytes
    }

    /// The challenge slot and the director after the living world (upstream's challenge systems run after the physics
    /// set). Also run alone while a presentation's PauseSim holds the world (the director and its presenter keep going).
    /// CS: the running film's world (a film of the career start chain): its park layout laid once, its mission hull's
    /// movable objects placed while it runs and taken away after. Follows the director's last tick.
    fn follow_film_setup(&mut self) {
        let want = self.director.as_ref().and_then(|d| d.world_setup_key());
        let restarts = self.director.as_ref().map_or(0, |d| d.restarts());
        if self.film_setup.as_ref().map(|((id, round), _)| (id.as_str(), *round)) == want {
            // Restart Challenge: the film's objects go back where the film put them (the owner's report; NOT RETAIL
            // YET: retail's restart path for the hull's DMOs is not traced).
            if restarts != self.film_restarts {
                self.film_restarts = restarts;
                self.relay_film_setup("restart");
            }
            return;
        }
        self.film_restarts = restarts;
        if self.film_setup.take().is_some() {
            if let Some(d) = self.dropper.as_mut() {
                d.remove_challenge_props(&mut self.physics, &self.asset_root);
            }
            self.clear_dropper_requests();
        }
        let Some(setup) = self.director.as_ref().and_then(|d| d.world_setup()) else { return };
        let mut log = Vec::new();
        self.lay_film_setup(setup, &mut log);
        if let Some(d) = self.director.as_mut() {
            for line in log {
                d.log_error(line);
            }
        }
    }

    fn lay_film_setup(&mut self, setup: crate::challenges::director::WorldSetup, log: &mut Vec<String>) {
        let id = setup.key.0.clone();
        // A park layout needs a skate.Park; a challenge's own objects (a Hall of Meat's) stand in any world.
        if setup.park_layout.is_some() && !self.physics.is_park() {
            log.push(format!("film setup {id}: not in a skate.Park"));
            self.film_setup = Some((setup.key, Vec::new()));
            return;
        }
        if self.dropper.is_none() {
            match crate::object_dropper::world::Dropper::load(&self.asset_root, &self.physics, self.map_name.as_deref()) {
                Ok(d) => self.dropper = Some(d),
                Err(e) => log.push(format!("film setup {id}: no dropper: {e}")),
            }
        }
        let Some(dropper) = self.dropper.as_mut() else {
            self.film_setup = Some((setup.key, Vec::new()));
            return;
        };
        // The layout the film runs under (retail's career park is that layout; ours lays it over the park being skated,
        // as New Park does, and the skater stays where the film puts them). Laid every time: a park with the layout's
        // origin may have been reset or edited since (a reset made a second sign-up skip it and start on the floor).
        if let Some(layout) = &setup.park_layout {
            let path = self.asset_root.join(crate::object_dropper::world::PARKS).join(format!("{layout}.park"));
            match skate_data::vfs::read(&path).map_err(|e| e.to_string()).and_then(|b| crate::park_file::ParkFile::parse(&b).map(|f| (b, f))) {
                Ok((bytes, _)) => match dropper.load_park(&bytes, self.map_name.as_deref(), &mut self.physics, &self.asset_root) {
                    Ok((kept, dropped, refused)) => log.push(format!("film setup {id}: {layout}: {kept} kept, {dropped} dropped, {refused} refused")),
                    Err(e) => log.push(format!("film setup {id}: {layout}: {e}")),
                },
                Err(e) => log.push(format!("film setup {id}: {layout}: {e}")),
            }
        }
        // The hulls' scenery, then their movable objects where the hulls put them.
        let scenery = dropper.place_challenge_scenery(&setup.scenery, &mut self.physics, &self.asset_root);
        let props: Vec<(String, glam::Vec3, glam::Quat)> = setup
            .dmos
            .iter()
            .map(|d| {
                let m = d.matrix;
                let basis = glam::Mat3::from_cols(glam::Vec3::new(m[0][0], m[0][1], m[0][2]), glam::Vec3::new(m[1][0], m[1][1], m[1][2]), glam::Vec3::new(m[2][0], m[2][1], m[2][2]));
                (format!("{:016X}", d.template), glam::Vec3::new(m[3][0], m[3][1], m[3][2]), glam::Quat::from_mat3(&basis).normalize())
            })
            .collect();
        let ids = dropper.place_challenge_props(&props, &mut self.physics, &self.asset_root);
        let objects: Vec<(u64, u32)> = setup.dmos.iter().zip(ids).filter_map(|(d, id)| Some((d.guid, id?))).collect();
        log.push(format!("film setup {id} round {}: {} of {} objects and {scenery} of {} sceneries placed", setup.key.1, objects.len(), setup.dmos.len(), setup.scenery.len()));
        self.film_setup = Some((setup.key, objects));
    }

    /// A running film's Object Dropper requests (SetCatalogFilter, SetCachedOrientation) applied to the dropper.
    fn follow_dropper_requests(&mut self) {
        use skate_core::challenges::api::FlowCommand;
        let Some(director) = self.director.as_mut() else { return };
        let requests = director.take_dropper_requests();
        if requests.is_empty() {
            return;
        }
        // The film's start locator or the lesson's locators, and the lesson's volumes: what the requests name.
        let (volumes, locators) = director.lesson_world();
        let basis = |m: &[[f32; 4]; 4]| glam::Quat::from_mat3(&glam::Mat3::from_cols(glam::Vec3::new(m[0][0], m[0][1], m[0][2]), glam::Vec3::new(m[1][0], m[1][1], m[1][2]), glam::Vec3::new(m[2][0], m[2][1], m[2][2]))).normalize();
        let volume_of = |id: u64| volumes.iter().find(|v| v.id == id).map(|v| v.shape);
        let mut log = Vec::new();
        for request in requests {
            match request {
                FlowCommand::CatalogFilter(ids) => {
                    // A script's model id names its item (a terrain piece's model is its item's with another class).
                    let ids: Vec<String> = ids
                        .iter()
                        .map(|&id| self.dropper.as_ref().and_then(|d| d.catalog().item_for_model(id)).map_or_else(|| format!("{id:016X}"), |i| i.id.clone()))
                        .collect();
                    if self.dropper_filter.as_ref() != Some(&ids) {
                        self.dropper_filter = Some(ids);
                        let listing = self.dropper_listing(self.dropper_all).unwrap_or_default();
                        if let Some(d) = self.dropper.as_mut() {
                            d.set_listing(listing);
                        }
                    }
                }
                // The locator the script names; its turn (the axes as columns, as the film's objects are placed).
                FlowCommand::CachedOrientation(name) => {
                    let rotation = locators.iter().find(|(n, _)| *n == name).map(|(_, m)| basis(m));
                    if let Some(d) = self.dropper.as_mut() {
                        d.set_cached_rotation(rotation);
                    }
                }
                FlowCommand::Spawn { id, model, locator } => {
                    let Some((_, m)) = locators.iter().find(|(n, _)| *n == locator) else {
                        log.push(format!("lesson spawn {locator}: no such locator"));
                        continue;
                    };
                    let at = glam::Vec3::new(m[3][0], m[3][1], m[3][2]);
                    if !self.dropper.as_mut().is_some_and(|d| d.spawn_piece(id, model, at, basis(m), &mut self.physics, &self.asset_root)) {
                        log.push(format!("lesson spawn {locator}: model {model:016X} not spawned"));
                    }
                }
                FlowCommand::LockPiece { id, lock } => {
                    if let Some(d) = self.dropper.as_mut() {
                        d.lock_pieces(&[id], lock);
                    }
                }
                FlowCommand::LockVolume { volume, lock } => match (volume_of(volume), self.dropper.as_mut()) {
                    (Some(shape), Some(d)) => d.lock_where(lock, &|p| shape.contains_point(p.to_array())),
                    _ => log.push(format!("lesson lock {volume:016X}: no such volume")),
                },
                FlowCommand::UnlockAll => {
                    if let Some(d) = self.dropper.as_mut() {
                        d.unlock_all();
                    }
                }
                FlowCommand::Cull { volume } => match (volume_of(volume), self.dropper.as_mut()) {
                    (Some(shape), Some(d)) => d.cull_where(&|p| shape.contains_point(p.to_array()), &mut self.physics, &self.asset_root),
                    _ => log.push(format!("lesson cull {volume:016X}: no such volume")),
                },
                FlowCommand::ClearProps { volume } => match (volume_of(volume), self.dropper.as_mut()) {
                    (Some(shape), Some(d)) => d.cull_props_where(&|p| shape.contains_point(p.to_array()), &mut self.physics, &self.asset_root),
                    _ => log.push(format!("lesson clear props {volume:016X}: no such volume")),
                },
                _ => {}
            }
        }
        if let Some(d) = self.director.as_mut() {
            for line in log {
                d.log_error(line);
            }
        }
    }

    /// A film ended: the catalogue lists everything again and new items start unturned.
    fn clear_dropper_requests(&mut self) {
        self.dropper_blocked = false;
        if let Some(d) = self.director.as_mut() {
            d.forget_dropper_filter();
        }
        if let Some(d) = self.dropper.as_mut() {
            d.set_filter(None);
        }
        let filtered = self.dropper_filter.take().is_some();
        let listing = filtered.then(|| self.dropper_listing(self.dropper_all).unwrap_or_default());
        if let Some(d) = self.dropper.as_mut() {
            d.set_cached_rotation(None);
            if let Some(listing) = listing {
                d.set_listing(listing);
            }
        }
    }

    /// The off-board edge distance the mount graph reads (`DistToEdge`; 1e10: no edge).
    #[cfg(test)]
    pub(crate) fn edge_distance(&self) -> f32 {
        self.skater.player_input.physical.off_board.distance_116
    }

    /// Diagnostics (sim-oracle): the deck's middle.
    pub fn deck_position(&self) -> [f32; 3] {
        let deck = self.physics.board.bodies()[6].rates.position;
        [deck.x, deck.y, deck.z]
    }

    /// Diagnostics (sim-oracle): the EEntityTypes under `point`, the ground height there, and the challenge's objects.
    pub fn objects_below(&self, point: [f32; 3]) -> (Vec<u32>, Option<f32>, usize) {
        let mut seen = Vec::new();
        if let Some(props) = self.physics.prop_dynamics() {
            props.types_below(point, &mut seen);
        }
        (seen.into_iter().map(|s| s.1).collect(), self.physics.ground_below(point[0], point[2], point[1]), self.film_setup.as_ref().map_or(0, |f| f.1.len()))
    }

    /// The heights of the static ground and of the props' collision under a point (measuring).
    pub fn ground_heights(&self, x: f32, z: f32, from: f32) -> (Option<f32>, Option<f32>) {
        let (start, end) = ([x, from, z, 0.0], [x, from - 3.0, z, 0.0]);
        let line = |world: &skate_core::physics::board_world::BoardWorld| crate::camera::world_query::line(world, start, end, 0.0).ok().filter(|h| h.hit != 0).map(|h| from - 3.0 * h.fraction);
        (line(&self.physics.world), self.physics.prop_layer.as_ref().and_then(|l| line(l.world())))
    }

    /// The step onto each prop of the world near `centres` (measuring, `sim-oracle objects`): from 6 m out towards the
    /// object along its four sides, the first place its collision is met: (direction, step above the static ground,
    /// rise over the next 10 cm, the ground's own height there, where).
    pub fn object_lips(&self, centre: [f32; 3], axis: [f32; 2]) -> Vec<([f32; 2], f32, f32, f32, [f32; 2])> {
        let Some(layer) = self.physics.prop_layer.as_ref() else { return Vec::new() };
        let mut found = Vec::new();
        // From the middle of the object's box, not its origin (a wedge's is at a corner).
        let boxes = self.physics.prop_dynamics().map(|p| p.obstacle_boxes()).unwrap_or_default();
        let near = |id: u32| self.physics.prop_dynamics().and_then(|p| p.origin_of(id)).map_or(f32::MAX, |o| (o.x - centre[0]).abs() + (o.y - centre[1]).abs() + (o.z - centre[2]).abs());
        let centre = boxes.iter().min_by(|a, b| near(a.0).total_cmp(&near(b.0))).filter(|b| near(b.0) < 0.2).map_or(centre, |b| [b.1.x, b.1.y, b.1.z]);
        let line = |world: &skate_core::physics::board_world::BoardWorld, x: f32, z: f32| {
            let (start, end) = ([x, centre[1] + 4.0, z, 0.0], [x, centre[1] - 3.0, z, 0.0]);
            crate::camera::world_query::line(world, start, end, 0.0).ok().filter(|h| h.hit != 0).map(|h| centre[1] + 4.0 - 7.0 * h.fraction)
        };
        for d in [axis, [-axis[0], -axis[1]], [axis[1], -axis[0]], [-axis[1], axis[0]]] {
            for i in 0..600 {
                let r = 6.0 - i as f32 * 0.01;
                let at = |r: f32| (centre[0] + d[0] * r, centre[2] + d[1] * r);
                let (x, z) = at(r);
                let Some(top) = line(layer.world(), x, z) else { continue };
                let ground = line(&self.physics.world, x, z).unwrap_or(f32::NAN);
                let (nx, nz) = at(r - 0.1);
                let next = line(layer.world(), nx, nz).unwrap_or(f32::NAN);
                if ground > top {
                    continue;
                }
                found.push((d, top - ground, next - top, ground, [x, z]));
                break;
            }
        }
        found
    }

    /// The running challenge's objects for its DMOs.* calls: their positions, the ones under the player, and whether the
    /// player holds a movable object.
    fn see_film_objects(&mut self) {
        let sight = &mut self.challenges.facts.dmos;
        sight.positions.clear();
        sight.over.clear();
        sight.last_air.clear();
        sight.grabbing = self.physics.prop_carry.held().is_some();
        // A skate.Park piece's rail (Grind.IsGrindingGUID): the static grind world has no ids for it; the piece's
        // catalogue item does (film_skpk_univ_01 grinds the square rail, type signature 2C70170700030023).
        if self.challenges.facts.grind_rail.is_none() && (400..=405).contains(&self.challenges.facts.state_id) {
            let owner = self.skater.player_input.grind.rail_owner.filter(|o| o & (crate::grind_world::props::PIECE_OWNER_TAG | crate::grind_world::props::PROP_OWNER_TAG) == crate::grind_world::props::PIECE_OWNER_TAG);
            if let (Some(owner), Some(dropper)) = (owner, self.dropper.as_mut()) {
                let (piece, rail) = (((owner >> 16) & 0xFFFF_FFFF) as u32, (owner & 0xFFFF) as usize);
                self.challenges.facts.grind_rail = dropper.piece_rail_guids(piece, rail, &self.asset_root);
            }
        }
        let sight = &mut self.challenges.facts.dmos;
        // The Object Dropper for ObjectDropper.* and the lessons' Terrain.* calls.
        sight.dropper = self.dropper.as_ref().map(|d| d.lesson_sight()).unwrap_or_default();
        // DMOs.IsOnDMO: a rail of a dropped item or park piece being ground (a lesson's rail is a dropped item).
        sight.on = self.skater.player_input.grind.rail_owner.filter(|o| {
            (400..=405).contains(&self.challenges.facts.state_id) && o & (crate::grind_world::props::PIECE_OWNER_TAG | crate::grind_world::props::PROP_OWNER_TAG) != 0
        }).map(|_| 35);
        // The objects under the player (retail's list at +0x36EC, every prop of the world that has a type): from the deck
        // on the board, from the player on foot.
        if self.director.as_ref().is_some_and(|d| d.watches_objects()) {
            let state = self.challenges.facts.state_id;
            let in_air = (200..=202).contains(&state);
            let deck = self.physics.board.bodies()[6].rates.position;
            let from = if state < 700 && state != 300 { [deck.x, deck.y, deck.z] } else { self.challenges.facts.points[0] };
            self.contextual.now.clear();
            let mut grinding = None;
            if let Some(props) = self.physics.prop_dynamics() {
                props.types_below(from, &mut self.contextual.now);
                grinding = self.skater.player_input.grind.rail_owner.filter(|_| (400..=405).contains(&state))
                    .and_then(crate::grind_world::props::prop_of_owner).and_then(|id| Some((id, props.entity_of(id)?)));
            }
            self.contextual.step(self.challenges.facts.tick, in_air, grinding);
            if in_air {
                sight.over.extend(self.contextual.now.iter().map(|&(_, entity)| entity));
            }
            sight.last_air.extend_from_slice(&self.contextual.last_air);
        } else {
            self.contextual.clear();
        }
        let (Some((_, objects)), Some(dropper)) = (self.film_setup.as_ref(), self.dropper.as_ref()) else { return };
        for &(guid, id) in objects {
            // A deleted object stays watched, outside every volume (its tester still answers).
            let Some(at) = dropper.challenge_prop_position(id, &self.physics) else {
                sight.positions.push((guid, [f32::MAX; 3]));
                continue;
            };
            sight.positions.push((guid, at.to_array()));
        }
    }

    fn step_challenges(&mut self, marker_audio: &[u64]) {
        let _scope = skate_core::profile::scope("z_challenges");
        self.follow_film_setup();
        self.challenges.step(self.ticks + 1, &self.physics, &mut self.skater, &self.input, marker_audio);
        self.see_film_objects();
        self.follow_dropper_requests();
        if let Some(director) = &mut self.director {
            // The racers' positions and the world's tick (a race is running; none otherwise).
            let mut inputs = crate::challenges::race::RaceInputs::default();
            if let Some(living) = self.living.as_ref() {
                let racers = director.racers();
                for &(racer, npc) in &racers {
                    if let Some(p) = living.racer_position(npc) {
                        inputs.positions.insert(racer, p);
                    }
                }
                // Their tricks this tick, valued by the player's scoring table (contests and the 1-Up score them).
                for (npc, trick) in living.npc_tricks() {
                    let Some(&(rider, _)) = racers.iter().find(|(_, n)| *n == npc) else { continue };
                    if let Some(d) = self.skater.scoring.data.definitions.iter().find(|d| d.metadata.id == trick) {
                        inputs.tricks.push(crate::challenges::rider_lines::RiderTrick { rider, points: d.points as f32, category: d.metadata.score_type });
                    }
                }
                inputs.world_tick = living.world_tick();
            }
            if let Some(career) = &self.career {
                let f = &mut self.challenges.facts;
                f.bails_closed = career.bails_closed;
                f.bail_popup.clone_from(&career.popup);
                f.bail_score = career.last_score.map_or(0, |s| s.total);
                f.bail_pose = career.last_pose;
                f.bail = career.last_summary;
            }
            let mut actions = director.step_with(&self.challenges.facts, &inputs);
            if let Some(living) = self.living.as_mut() {
                living.settings.challenge_quiet = director.running().is_some();
                // Follow the leader kept half the pedestrians on 24 Nov 2026 and the sim ran at 82 ms a tick (the ped step took 60 ms with
                // one pedestrian in the world): none, until that is understood (`challenge_peds` stays for it).
                living.settings.challenge_peds = if director.ftl_running() { crate::living_world::FTL_PEDS_SHARE.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0 } else { 0.0 };
            }
            if let (Some(race), Some(living)) = (actions.race.take(), self.living.as_mut()) {
                if let Some(lines) = race.scripted_lines {
                    living.set_scripted_lines(lines);
                }
                if let Some((pack, keep)) = race.merge {
                    if let Err(e) = living.merge_challenge_lines(&pack, keep) {
                        director.log_error(format!("the race's lines: {e}"));
                    }
                }
                for npc in race.despawn {
                    living.despawn_scripted(npc);
                }
                if let Some(list) = race.reposition {
                    let valid = living.scripted_lines_now();
                    let spawned = living.reposition_racers(&list, valid.as_deref());
                    director.log_error(format!("riders moved {spawned:?}"));
                    director.racers_placed(&spawned);
                }
                if let Some(place) = race.place {
                    let valid = living.scripted_lines_now();
                    let list: Vec<(u32, String, [[f32; 4]; 4])> = place.into_iter().map(|p| (p.id, p.character, p.slot)).collect();
                    let spawned = living.place_racers(&list, valid.as_deref());
                    director.log_error(format!("racers placed {spawned:?}"));
                    director.racers_placed(&spawned);
                }
                for c in race.clocks {
                    if let Some(clock) = living.race_clock(c.npc) {
                        clock.held += c.held;
                        clock.extra += c.extra;
                        (clock.moving, clock.scale) = (c.moving, c.scale);
                    }
                }
            }
            if let Some(volumes) = actions.arm {
                self.challenges.arm(volumes);
            }
            if let Some(active) = actions.active {
                self.challenges.set_active(active, &mut self.skater);
            }
            if let Some(pinned) = actions.pin {
                self.pinned = pinned;
            }
            if let Some(held) = actions.hold {
                self.held = held;
                if !held {
                    self.physics.set_pinned(self.pinned);
                }
            }
            if let Some(rate) = actions.sim_rate {
                self.sim_rate = rate;
            }
            // The presentation sim controller (upstream 91e1d53e `apply_sim_control`).
            if let Some(paused) = actions.world_paused {
                self.world_paused = paused;
            }
            if let Some(fixed) = actions.fix_in_air {
                self.physics.set_fixed_in_air(fixed);
            }
            if let Some(mask) = actions.input_mask {
                self.controls.actor_flags = mask;
            }
            if let Some(filter) = actions.dropper_filter.take() {
                if let Some(d) = self.dropper.as_mut() {
                    d.set_filter(filter);
                }
            }
            if let Some(blocked) = actions.dropper_blocked {
                self.dropper_blocked = blocked;
            }
            if let Some(blocks) = actions.marker_blocks {
                self.marker_blocks = blocks;
                if let Some(m) = self.markers.as_mut() {
                    m.blocks = blocks;
                }
            }
            if let Some(matrix) = actions.marker_at {
                let foot_forward = self.skater.animation.foot_forward();
                if let Some(m) = self.markers.as_mut() {
                    m.place_at(matrix, true, foot_forward);
                    director.log_error("session marker placed at the round's start".into());
                }
            }
            // The run's newest teleport wins; one that finds another in flight waits for it (a Hall of Meat bail at rest
            // asks while the start's is still arriving: refused outright, the skater got up where it fell).
            if let Some(request) = actions.teleport {
                self.run_teleport = Some(request);
            }
            if let Some((matrix, on_board)) = self.run_teleport {
                if !self.skater.teleport_pending() {
                    self.run_teleport = None;
                    // skate_vita (owner, 21 Dec): a pinned player arrives at rest; it kept the speed it rode with and
                    // glided off the start while the pad was ignored.
                    let velocity = self.pinned.then_some([0.0; 3]);
                    if let Err(e) = self.skater.travel_ex(matrix, velocity, on_board) {
                        director.log_error(format!("the run's teleport failed: {e}"));
                    }
                }
            }
        }
    }

    /// One fixed tick with this pad state.
    pub fn step(&mut self, state: XboxState) -> StepReport {
        let _tick = skate_core::profile::scope("z_tick");
        // A slow tick names the phase that took the time (always on: the profiled builds never showed the 75 ms tick
        // of 11 Nov 2026). `lap` is the time since the last call, in ms.
        let mut mark = std::time::Instant::now();
        let started = mark;
        let mut laps = [0.0f32; 8];
        let mut lap = |slot: usize| {
            let now = std::time::Instant::now();
            laps[slot] = (now - mark).as_secs_f32() * 1000.0;
            mark = now;
        };
        // skate_vita (Object Dropper): an asked-for editor waits for the skater to stop (retail's flow `8270A5F0`:
        // input locked, the editor opens once the skater no longer moves, at most 4 s); meanwhile the skater holds the
        // brake (B: brake, then off the board). NOT RETAIL YET: retail's lock message (`0x7949dac1`) is not decoded.
        let state = match self.dropper_pending {
            Some(ticks) => {
                let (_, speed) = self.board();
                if (ticks >= DROPPER_SETTLE && speed < DROPPER_STOPPED) || ticks >= DROPPER_WAIT {
                    self.dropper_pending = None;
                    if let Err(error) = self.open_editor() {
                        tracing::warn!("SKATE_DROPPER: {error}");
                    }
                    XboxState::default()
                } else {
                    self.dropper_pending = Some(ticks + 1);
                    XboxState { buttons: DROPPER_BRAKE, ..XboxState::default() }
                }
            }
            None => state,
        };
        // The pieces placed since are welded to what they touch before the skater meets them.
        if let Some(dropper) = self.dropper.as_mut().filter(|d| d.needs_weld()) {
            dropper.weld(&mut self.physics, &self.asset_root);
        }
        // While the editor is open it takes the pad and the skater gets a neutral one.
        let mut editor_events = Vec::new();
        let state = match self.dropper.as_mut().filter(|d| d.is_open()) {
            Some(dropper) => {
                let slots = skate_core::input::xbox::convert(&state, 0);
                editor_events = dropper.update(&slots, &mut self.physics, &self.asset_root);
                let exit = editor_events.contains(&crate::object_dropper::Event::Exit);
                if exit {
                    dropper.close(&mut self.physics, &self.asset_root);
                    self.leave_editor();
                }
                XboxState::default()
            }
            None => state,
        };
        lap(0);
        // A presentation's PauseSim (tutorial 10): the world does not step (no input, physics, presentation capture
        // or population); the challenge slot and the director keep going, the objectives only while
        // EvaluateObjectivesWhileSimPaused holds (upstream 91e1d53e: pause manager mode 5, `world_steps`).
        if self.world_paused {
            let report = StepReport { editor: editor_events, ..StepReport::default() };
            self.step_challenges(&[]);
            return report;
        }
        // 1. PreUpdate customiser preferences.
        crate::customiser::apply_preferences(&self.profile, &mut self.physics, &mut self.skater.animation);
        // 2. Input (a pinned player's pad is neutral: upstream zeroes the gameplay actions while pinned).
        let _ = crate::input::live_input::publish(&mut self.marker_input, state);
        let state = if self.pinned { XboxState::default() } else { state };
        let published = crate::input::live_input::publish(&mut self.input, state);
        // 2b. Session markers: after the input, before the controls (the reference's
        // `SimulationSet::Input` → marker `update` → `SimulationSet::Controls`).
        let mut report = StepReport { editor: editor_events, ..StepReport::default() };
        if let Some(markers) = &mut self.markers {
            report.marker_audio = markers.update(self.physics.period().as_secs_f64(), &self.marker_input, &self.physics, &mut self.skater);
        }
        // 3. Controls: body of controls::sample.
        let mut map = published.0.actions();
        if let Err(error) =
            self.controls
                .update_for_physics(&mut map, &self.physics, &self.skater, &self.camera)
        {
            // The game panics here ("Offboard controller publication"); keep the
            // message and stop the simulation instead.
            report.error = Some(format!("Offboard controller publication: {error}"));
            self.physics.failed = true;
        }
        self.controls.publish_gestures(
            self.physics.animation_profile.physics_mode,
            self.skater.player_input.physical.state.state_16,
        );
        lap(1);
        // 4. Physics: body of the advance system (vehicles are never occupied here).
        // Streamed collision follows the deck (a no-op for whole worlds).
        if let Err(error) = self.physics.follow_window(&self.skater) {
            self.physics.failed = true;
            report.error = Some(error);
        }
        lap(2);
        // The car proxies and grab splines between the controls and the physics (skate-game
        // runs `multiplayer::prepare`, `push_vehicle_proxies` and `push_vehicle_grab_splines` there).
        if let Some(living) = &mut self.living {
            living.before_physics(&mut self.physics, &self.skater);
        }
        lap(3);
        if self.pinned || self.held || self.physics.animation_profile.force_braking {
            self.physics.set_pinned(self.pinned || self.held);
        }
        // skate_vita (owner, 21 Dec): a pinned skater standing on the ground stays put. Retail's force brake only holds
        // below 0.1 m/s, and a skater settling at a start spot (or on a slope) is above it, so it crept and rolled away
        // while the pad was ignored. The horizontal speed of a slow, grounded, pinned skater is taken off.
        if self.pinned && self.skater.physical_state_id() == 100 {
            hold_pinned(&mut self.physics);
        }
        if let Some(timestep) = self.sim_rate {
            self.camera.presentation_rate_requests.push(skate_core::camera::SimulationRateRequest { timestep, ticks: 1 });
        }
        if !self.physics.failed {
            let mut actions = published.0.actions();
            let input_available = published.0.controller_available();
            if let Err(error) = frame::advance(
                &mut self.physics,
                &mut self.skater,
                &mut self.controls,
                &self.graphs,
                &mut actions,
                input_available,
                &mut self.camera,
            ) {
                self.physics.failed = true;
                report.error = Some(error);
            }
        }
        lap(4);
        // 5. Presentation capture (skate-game runs it after the fixed tick, with the
        // period as it stands after the tick).
        crate::presentation::capture(&self.skater, &self.camera, self.physics.period(), &mut self.presentation);
        // The props near the player wake, the others are parked (skate-game runs the
        // census in Update, after the fixed tick); a world without props skips it.
        if report.error.is_none() && self.physics.prop_dynamics().is_some() {
            let observers: Vec<_> = crate::living_world::local_observer(&self.physics, &self.skater).into_iter().collect();
            let camera = self.presentation.pair().map(|(_, now)| (now.camera.translation.to_array(), (now.camera.rotation * glam::Vec3::NEG_Z).to_array()));
            let _dmo = skate_core::profile::scope("z_dmo_stream");
            crate::living_world::dmo_stream::stream(self.dmo_settings, &self.asset_root, 0, &observers, camera, &mut self.physics, &mut self.dmo);
        }
        lap(5);
        // The population and the traffic after the fixed tick (skate-game's `FixedUpdate`
        // systems after `SimulationSet::Physics`).
        if report.error.is_none() {
            if let Some(living) = &mut self.living {
                let _scope = skate_core::profile::scope("z_living_world");
                let camera = self.presentation.pair().map(|(_, now)| now.camera.translation);
                // The NPC skaters behind the camera or past the fog are not posed (they cannot be seen).
                living.npcs.view = self.presentation.pair().map(|(_, now)| (now.camera.translation, now.camera.rotation * glam::Vec3::NEG_Z));
                // A watched skater is posed wherever it is.
                living.npcs.watched = self.director.as_ref().and_then(|d| d.staging().watch);
                let period = self.physics.period().as_secs_f64();
                living.after_physics(&mut self.physics, &mut self.skater, period, camera);
            }
        }
        // The challenge slot after the living world (upstream's challenge systems run after the physics set).
        if report.error.is_none() {
            self.step_challenges(&report.marker_audio);
        }
        lap(6);
        // The career stats after the population (skate-game's `track` after `SimulationSet::Physics`; the ped hits are
        // the ones `advance_peds` reported this tick).
        if report.error.is_none() {
            if let Some(career) = &mut self.career {
                career.track(&self.physics, &mut self.skater, self.physics.period().as_secs_f32());
                if let Some(living) = &self.living {
                    for entity in living.player_ped_hits() {
                        career.ped_hit(entity);
                    }
                }
            }
        }
        // The audio publication after the tick (the reference's `observe` system runs after
        // Physics). It consumes the animation's latched audio events, which physics never reads.
        if report.error.is_none() {
            crate::audio_events::observe(&self.physics, &mut self.skater, &mut self.audio_cues, &mut self.audio_seen, self.physics.period().as_secs_f32());
        }
        if let Some(error) = &report.error {
            self.error.get_or_insert_with(|| error.clone());
        }
        if self.skater.scoring.new_trick {
            let [switch, fakie, _, nollie] = self.skater.scoring.trick_stance();
            report.new_trick = Some(Trick {
                label: self.skater.scoring.trick_label().to_owned(),
                switch,
                fakie,
                nollie,
            });
        }
        self.ticks += 1;
        // Bound the lazily decoded animation keys. After the tick, so nothing
        // borrowed from them is alive; a released key decodes to the same words.
        if self.ticks % 60 == 0 {
            self.animation_bytes = self.skater.animation.evaluator.frames.trim_decoded(self.animation_budget);
        }
        lap(7);
        let total = (std::time::Instant::now() - started).as_secs_f32() * 1000.0;
        {
            // Per-phase average and worst over 600 ticks (10 s), with a race on or not.
            static ACC: std::sync::Mutex<([f32; 9], [f32; 9], u32)> = std::sync::Mutex::new(([0.0; 9], [0.0; 9], 0));
            if let Ok(mut a) = ACC.lock() {
                for (i, v) in laps.iter().chain(std::iter::once(&total)).enumerate() {
                    a.0[i] += v;
                    a.1[i] = a.1[i].max(*v);
                }
                a.2 += 1;
                if a.2 >= 600 {
                    let n = a.2 as f32;
                    let avg: Vec<String> = a.0.iter().zip(&a.1).map(|(s, m)| format!("{:.1}/{:.1}", s / n, m)).collect();
                    println!("SIM_PHASES avg/max ms over {} ticks (dropper, input, window, before, physics, props, living, rest, total): {}; director {}",
                        a.2, avg.join(" "), self.director.is_some());
                    *a = ([0.0; 9], [0.0; 9], 0);
                }
            }
        }
        if total > 40.0 {
            static SLOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            if SLOW.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 20 == 0 {
                println!(
                    "SLOW_TICK {total:.1} ms (tick {}): dropper and customiser {:.1}, input and controls {:.1}, window {:.1}, before-physics {:.1}, physics {:.1}, props census {:.1}, living world {:.1}, rest and animation trim {:.1}; state {:?}",
                    self.ticks, laps[0], laps[1], laps[2], laps[3], laps[4], laps[5], laps[6], laps[7], self.state_name()
                );
            }
        }
        report
    }

    /// The skater's audio publication of the last tick and the ticks published since the last
    /// call (`skate_audio`'s native player reads it; the reference's `Cues`).
    /// The presentation's snaps so far (teleports, camera cuts): the audio host's cut signal.
    pub fn presentation_cuts(&self) -> u64 {
        self.presentation.cuts
    }

    /// The awake props' audio entries since the last call (impacts keep their strongest contact), for the audio host.
    pub fn take_prop_audio(&mut self, out: &mut Vec<crate::PropAudioSample>) {
        match self.physics.prop_dynamics_mut() {
            Some(dynamics) => dynamics.take_audio_samples(out),
            None => out.clear(),
        }
    }

    pub fn take_audio(&mut self) -> (crate::AudioRiding, u32) {
        (self.audio_cues.riding, std::mem::take(&mut self.audio_cues.steps))
    }

    /// Current physical state id (skate-core `PhysicalStateId`: 100 PhysicsGround, 101
    /// SlideGround, 2xx air, 300 WipeoutGround, 40x grinds, 5xx off board, 702
    /// Teleporting, ...).
    pub fn state_id(&self) -> u32 {
        self.skater.player_state.current() as u32
    }

    /// The score module's state for the HUD.
    pub fn score(&self) -> Score {
        let s = &self.skater.scoring;
        let (sequence, clean, sketchy) = s.hud_sequence();
        let [switch, fakie, _, nollie] = s.trick_stance();
        let drain = s.data.line_drain;
        Score {
            trick: s.trick_label().to_owned(),
            stance: [switch, fakie, nollie],
            sequence,
            line: s.session.holder.snapshot.line,
            line_time: if drain > 0.0 { s.session.line.points / drain } else { 0.0 },
            multiplier: s.session.combo.multiplier,
            total: s.session.holder.snapshot.completed_lines,
            clean,
            sketchy,
        }
    }

    /// This tick's input for the original HUD movie (see `HudFeed`).
    pub fn hud_feed(&self) -> HudFeed {
        self.skater.scoring.hud_feed()
    }

    /// Changes the difficulty live, as skate-game's menu does (`set_difficulty`): the
    /// next tick's input selects the new physics mode.
    pub fn set_difficulty(&mut self, difficulty: &str) -> Result<(), String> {
        let d = crate::difficulty::Difficulty::parse(difficulty)?;
        self.physics.set_difficulty(d);
        Ok(())
    }

    /// Constraint iterations of the board/skater solve: 50 is retail (the default), 25 the
    /// Vita's "Fast" physics (`GamePhysics::set_solver_iterations`).
    /// The profile the customiser's preferences come from (`customiser::apply_preferences`, every tick).
    pub fn set_profile(&mut self, profile: serde_json::Value) {
        self.profile = profile;
    }

    pub fn set_solver_iterations(&mut self, iterations: u32) {
        self.physics.set_solver_iterations(iterations);
    }

    /// Teleports the skater to the world's spawn, as skate-game's pause-menu teleport
    /// does (`SkaterRuntime::travel_to`, a manual teleport through the stock state).
    pub fn respawn(&mut self) -> Result<(), String> {
        // In a park the spawner, once the editor has placed it (it may have been moved).
        if let Some(pose) = self.dropper.as_ref().filter(|_| self.physics.is_park()).and_then(|d| d.spawner_pose()) {
            return self.skater.travel_to(pose);
        }
        let ([x, y, z], heading) = self.spawn;
        let (s, c) = heading.sin_cos();
        // teleports.json layout: rows right, up, forward, translation.
        self.skater.travel_to([[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [x, y, z, 1.0]])
    }

    /// skate_vita (Phase 5 C4): arms a challenge's trigger volumes (replacing the armed set).
    pub fn arm_volumes(&mut self, volumes: Vec<crate::challenges::ArmedVolume>) {
        self.challenges.arm(volumes);
    }

    /// Installs the challenge director (the map's own the spots); its boundaries are armed on the next tick.
    pub fn set_director(&mut self, director: Option<crate::challenges::director::Director>) {
        self.challenges.reset();
        self.challenges.set_active(false, &mut self.skater);
        self.challenges.track_player = director.is_some();
        self.pinned = false;
        // The presentation's controls go with the director (a left pause would freeze the world).
        self.world_paused = false;
        self.held = false;
        self.physics.set_fixed_in_air(false);
        self.controls.actor_flags = 0;
        self.marker_blocks = (false, false);
        self.dropper_blocked = false;
        if let Some(m) = self.markers.as_mut() {
            m.blocks = (false, false);
        }
        self.director = director;
    }

    /// The windows (ticks) of the highlights the challenge in play keeps.
    pub fn highlight_windows(&self) -> Vec<(u64, u64)> {
        self.director.as_ref().map(|d| d.highlight_windows()).unwrap_or_default()
    }

    pub fn director_mut(&mut self) -> Option<&mut crate::challenges::director::Director> {
        self.director.as_mut()
    }

    /// Starts or stops gathering the challenge facts each tick ([`Self::challenge_facts`]).
    pub fn set_challenge_active(&mut self, active: bool) {
        self.challenges.set_active(active, &mut self.skater);
    }

    /// What the last tick gave a challenge host (volumes entered and exited, banked sequences, tricks, markers, ...).
    pub fn challenge_facts(&self) -> &crate::challenges::ChallengeFacts {
        &self.challenges.facts
    }

    /// The challenge slot's cost: the last tick and the worst since the last call, ms.
    pub fn take_challenge_cost(&mut self) -> (f32, f32) {
        let cost = (self.challenges.tick_ms, self.challenges.max_ms);
        self.challenges.max_ms = 0.0;
        cost
    }

    /// A challenge AI skater (AI.SpawnAI) on `line` at `position` (living world only); ambient skaters stop spawning
    /// while one rides.
    pub fn spawn_scripted_skater(&mut self, line: [u8; 16], character: &str, slot: u8, position: [f32; 3], heading: f32) -> Option<skate_core::living_world::LivingWorldId> {
        self.living.as_mut()?.spawn_scripted(line, character, slot, position, heading)
    }

    /// The lines the scripted skaters spawned from now on may take (None: no filter); sorted here.
    pub fn set_scripted_lines(&mut self, lines: Option<Vec<[u8; 16]>>) {
        if let Some(l) = self.living.as_mut() {
            l.set_scripted_lines(lines);
        }
    }

    /// A scripted skater's race clock (Phase 5 C9): frames held and the band's extra frames, `moving` once released.
    pub fn racer_clock(&mut self, id: skate_core::living_world::LivingWorldId) -> Option<&mut crate::living_world::NpcRaceClock> {
        self.living.as_mut()?.race_clock(id)
    }

    /// A scripted skater's deck position now.
    pub fn racer_position(&self, id: skate_core::living_world::LivingWorldId) -> Option<[f32; 3]> {
        self.living.as_ref()?.racer_position(id)
    }

    /// AI.UnspawnAI.
    pub fn despawn_scripted_skater(&mut self, id: skate_core::living_world::LivingWorldId) {
        if let Some(l) = self.living.as_mut() {
            l.despawn_scripted(id);
        }
    }

    /// A challenge's AI line set added to (`keep`) or dropped from the NPC skaters' lines; its line ids.
    pub fn merge_challenge_lines(&mut self, pack: &[u8], keep: bool) -> Result<Vec<[u8; 16]>, String> {
        self.living.as_mut().ok_or("no living world")?.merge_challenge_lines(pack, keep)
    }

    /// An NPC line's first point.
    pub fn npc_line_start(&self, line: &[u8; 16]) -> Option<[f32; 3]> {
        self.living.as_ref()?.line_start(line)
    }

    /// The loaded world's NPC skater characters (keys).
    /// The living world's characters' speech voices (`skater_profiles.json` `characters.*.voice`).
    pub fn skater_voices(&self) -> std::collections::BTreeMap<String, u32> {
        self.living.as_ref().map_or_else(Default::default, |l| l.population.npc.voices.clone())
    }

    pub fn skater_characters(&self) -> Vec<String> {
        self.living.as_ref().and_then(|l| l.population.skaters.as_ref()).map_or_else(Vec::new, |s| s.characters.iter().map(|c| c.key.clone()).collect())
    }

    /// Whether the pad is ignored now (a challenge pinned the player).
    pub fn player_pinned(&self) -> bool {
        self.pinned
    }

    /// Pins the player (retail AI.PinAI): the pad drives nothing and a nearly stopped skater brakes.
    pub fn set_player_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    /// A presentation's SetSimRate (`Some(timestep)` every tick until `None`).
    pub fn set_sim_rate(&mut self, timestep: Option<f32>) {
        self.sim_rate = timestep;
    }

    /// A teleport landing on the board or on foot (a challenge start: `spawn_offboard`).
    pub fn teleport_ex(&mut self, matrix: [[f32; 4]; 4], on_board: bool) -> Result<(), String> {
        self.skater.travel_ex(matrix, None, on_board)
    }

    /// A teleport on the board with its arrival speed.
    #[cfg(test)]
    pub(crate) fn teleport_at_speed(&mut self, matrix: [[f32; 4]; 4], velocity: [f32; 3]) -> Result<(), String> {
        self.skater.travel_ex(matrix, Some(velocity), true)
    }

    /// Teleports the skater to a locator (the Challenge Map's locations: `teleports.json` rows right, up, forward,
    /// translation), as `respawn` does for the spawn.
    pub fn teleport(&mut self, matrix: [[f32; 4]; 4]) -> Result<(), String> {
        self.skater.travel_to(matrix)
    }

    /// The fixed timestep for the next tick (stock `clock.rs`; 1/60 s unless the
    /// camera requested slow motion).
    pub fn period(&self) -> Duration {
        self.physics.period()
    }
    /// The poses of the props streamed in (not parked), into `out` (cleared first).
    pub fn prop_poses(&self, out: &mut Vec<PropPose>) {
        out.clear();
        let Some(dynamics) = self.physics.prop_dynamics() else { return };
        for (id, origin, basis, scale) in dynamics.streamed_poses() {
            let Some(&(first_index, index_count)) = self.prop_templates.get(&id) else { continue };
            out.push(PropPose { id, first_index, index_count, origin: [origin.x, origin.y, origin.z], basis: basis.columns, scale: [scale.x, scale.y, scale.z] });
        }
    }

    /// The static collision world for sweeps outside the step (the replay cameras while the session is paused).
    /// Drop it before the next `step`: the step changes the world in place and needs it unshared.
    pub fn camera_world(&self) -> CameraWorld {
        CameraWorld(self.physics.world_geometry())
    }

    /// The world's placed props and how many are streamed in (not parked); `None` without props.
    pub fn prop_counts(&self) -> Option<(usize, usize)> {
        let dynamics = self.physics.prop_dynamics()?;
        let placements = dynamics.dmo_placements();
        let awake = placements.iter().filter(|p| !dynamics.is_dormant(p.id)).count();
        Some((placements.len(), awake))
    }

    pub fn ticks(&self) -> u64 {
        self.ticks
    }
    /// The first simulation error, if the session has failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    /// Current physical state, e.g. `PhysicsGround`.
    pub fn state_name(&self) -> String {
        format!("{:?}", self.skater.player_state.current())
    }
    /// Current motion-graph animation, e.g. `B_OLLIE_N_0`.
    pub fn animation_name(&self) -> Option<&str> {
        self.skater.animation.motion.animation.current_name.as_deref()
    }
    /// The score module's last recognized trick label.
    pub fn trick_label(&self) -> &str {
        self.skater.scoring.trick_label()
    }
    /// Deck position (m) and speed (m/s).
    pub fn board(&self) -> ([f32; 3], f32) {
        let deck = &self.physics.board.bodies()[6].rates;
        let v = deck.linear_velocity;
        (
            [deck.position.x, deck.position.y, deck.position.z],
            (v.x * v.x + v.y * v.y + v.z * v.z).sqrt(),
        )
    }

    /// The last two presentation snapshots (previous, current) of completed ticks,
    /// blended by the renderer as skate-game's `present` does. On a camera cut or a
    /// cadence change both are the current tick (no blend across the cut).
    pub fn presentation(&self) -> Option<(&Snapshot, &Snapshot)> {
        self.presentation.pair()
    }
    /// Stock rig bone names; `Snapshot::bones` is indexed the same way. The skater
    /// GLB's skin joints are matched to them by name, case-insensitively.
    pub fn bone_names(&self) -> &[String] {
        &self.skater.animation.evaluator.frames.bone_names
    }
    /// Each stock rig bone's parent (-1: a root), in [`Self::bone_names`] order.
    pub fn bone_parents(&self) -> &[i32] {
        &self.skater.animation.evaluator.frames.parents
    }

    /// Oracle dump of this session (feature `oracle`): the harness header and one
    /// record per tick, so `sim-oracle run-live` can compare against `run`.
    #[cfg(feature = "oracle")]
    pub fn write_header(&self, out: &mut dyn std::io::Write) -> std::io::Result<()> {
        super::oracle_harness::write_header(out, &self.physics, &self.skater)
    }
    #[cfg(feature = "oracle")]
    pub fn write_tick(&self, out: &mut dyn std::io::Write, failed: bool) -> std::io::Result<()> {
        super::oracle_harness::write_tick(
            out,
            (self.ticks - 1) as u32,
            failed,
            &self.physics,
            &self.skater,
            &self.camera,
        )
    }
}

/// The procedural Course's quads by surface group (0 floor, 1 platform/ramp/rails,
/// 2 half pipe, 3 climbing block), the same quads the collision is built from. Each
/// quad's triangles are (0, 2, 1) and (0, 3, 2), front faces counter-clockwise.
pub fn course_surfaces() -> [Vec<[[f32; 3]; 4]>; 4] {
    super::ground::surfaces().map(|group| {
        group
            .into_iter()
            .map(|quad| quad.map(|v| [v.x, v.y, v.z]))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_has_the_authored_quads() {
        let groups = course_surfaces();
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [1, 100, 66, 5]);
    }

    #[test]
    #[ignore = "requires the user's converted assets (SKATE3_ASSET_ROOT)"]
    fn presentation_snapshots_follow_the_stock_rig() {
        let root = std::env::var_os("SKATE3_ASSET_ROOT").expect("Set SKATE3_ASSET_ROOT");
        let mut session = Session::load(Path::new(&root), "normal").unwrap();
        assert!(session.presentation().is_none());
        let idle = || XboxState { buttons: 0, triggers: [0, 0], left: [0, 0], right: [0, 0] };
        for _ in 0..3 {
            assert!(session.step(idle()).error.is_none());
        }
        let (previous, current) = session.presentation().expect("snapshots after a tick");
        assert_eq!(current.bones.len(), session.bone_names().len());
        assert_eq!(session.bone_names().len(), 36);
        assert_eq!(previous.bones.len(), 36);
        assert!(current.root.translation.is_finite() && current.camera.translation.is_finite());
        assert!(current.fov > 0.1 && current.fov < 2.0, "{}", current.fov);
    }

    #[test]
    #[ignore = "requires the user's converted assets (SKATE3_ASSET_ROOT)"]
    fn respawn_returns_the_skater_to_the_spawn() {
        let root = std::env::var_os("SKATE3_ASSET_ROOT").expect("Set SKATE3_ASSET_ROOT");
        let mut session = Session::load(Path::new(&root), "normal").unwrap();
        let pad = |buttons: u16| XboxState { buttons, triggers: [0, 0], left: [0, 0], right: [0, 0] };
        // Push (A) a few times and roll away.
        for tick in 0..240 {
            assert!(session.step(pad(if tick % 40 < 10 { 0x1000 } else { 0 })).error.is_none());
        }
        let (away, _) = session.board();
        assert!(away[0].abs() + away[2].abs() > 1.0, "the skater moved: {away:?}");
        session.respawn().unwrap();
        let mut teleported = false;
        for _ in 0..120 {
            assert!(session.step(pad(0)).error.is_none());
            teleported |= session.state_id() == 702;
        }
        let (back, _) = session.board();
        assert!(teleported, "went through the Teleporting state");
        assert!(back[0].abs() < 0.5 && back[2].abs() < 0.5, "back at the spawn: {back:?}");
        let score = session.score();
        assert_eq!(score.multiplier >= 1.0, true);
        session.set_difficulty("hardcore").unwrap();
        assert!(session.step(pad(0)).error.is_none());
    }

    #[test]
    #[ignore = "requires the user's converted assets (SKATE3_ASSET_ROOT)"]
    fn a_session_marker_is_placed_and_returned_to() {
        use crate::{AUDIO_DENIED, AUDIO_RETURN, AUDIO_SET};
        const LB: u16 = 0x0100;
        const DOWN: u16 = 0x0002;
        const UP: u16 = 0x0001;
        let root = std::env::var_os("SKATE3_ASSET_ROOT").expect("Set SKATE3_ASSET_ROOT");
        let mut session = Session::load(Path::new(&root), "normal").unwrap();
        session.set_session_markers(true).unwrap();
        let pad = |buttons: u16| XboxState { buttons, triggers: [0, 0], left: [0, 0], right: [0, 0] };
        let mut audio = Vec::new();
        let mut run = |session: &mut Session, buttons: u16, ticks: usize, audio: &mut Vec<u64>| {
            for _ in 0..ticks {
                let report = session.step(pad(buttons));
                assert!(report.error.is_none());
                audio.extend(report.marker_audio);
            }
        };
        // LB alone shows the prompt (after the initial block is released).
        run(&mut session, 0, 90, &mut audio);
        run(&mut session, LB, 10, &mut audio);
        assert!(session.marker_view().visible);
        assert!(session.marker_view().can_place, "the spawn accepts a marker");
        assert!(!session.marker_view().can_return, "nothing placed yet");
        // LB + D-pad down places it.
        run(&mut session, LB | DOWN, 3, &mut audio);
        run(&mut session, 0, 10, &mut audio);
        assert_eq!(audio, vec![AUDIO_SET]);
        let (placed, _) = session.board();
        // Roll away.
        for tick in 0..300 {
            run(&mut session, if tick % 40 < 10 { 0x1000 } else { 0 }, 1, &mut audio);
        }
        let (away, _) = session.board();
        assert!((away[0] - placed[0]).hypot(away[2] - placed[2]) > 1.0, "moved: {away:?} from {placed:?}");
        // LB + D-pad up held returns to it.
        run(&mut session, LB | UP, 90, &mut audio);
        assert!(audio.contains(&AUDIO_RETURN), "the return fired: {audio:x?}");
        assert!(!audio.contains(&AUDIO_DENIED));
        run(&mut session, 0, 150, &mut audio);
        let (back, _) = session.board();
        assert!((back[0] - placed[0]).hypot(back[2] - placed[2]) < 0.5, "back at the marker: {back:?} vs {placed:?}");
        // After a menu the hold is cancelled until LB is released.
        session.suspend_session_markers();
        run(&mut session, LB | UP, 30, &mut audio);
        assert!(!session.marker_view().visible);
    }
}

/// A pinned skater on the ground slower than this (m/s) is held still.
const PIN_HOLD_BELOW: f32 = 2.5;

fn hold_pinned(physics: &mut crate::physics::GamePhysics) {
    use skate_core::physics::board::BodyId;
    let deck = physics.board.bodies_mut()[BodyId::Deck.index()].rates.linear_velocity;
    if deck.x.hypot(deck.z) >= PIN_HOLD_BELOW {
        return;
    }
    for body in physics.board.bodies_mut() {
        body.rates.linear_velocity.x = 0.0;
        body.rates.linear_velocity.z = 0.0;
    }
}
