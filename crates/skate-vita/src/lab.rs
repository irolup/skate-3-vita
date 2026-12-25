//! The live simulation thread and the stick calibration screen
//! (the input lab): raw and converted sticks, each stick's converted magnitude
//! per direction, touch zones, the Xbox buttons the mapping sends, and the tricks the
//! score module recognizes, with counters for the 20/20 acceptance test.
//!
//! The simulation runs on core 1 in its own thread with a fixed-step
//! accumulator (stock `clock.rs` period, at most 1 + 2 ticks per wake-up, then time
//! is dropped and counted). It polls the controls once per tick and publishes each
//! tick's presentation snapshots for the renderer. The main thread (`app.rs`)
//! draws the 3D view or this screen at 60 fps.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use skate_core::input::xbox::{XboxState, convert};
use skate_sim::live::{Session, Snapshot, Trick};
use vita_platform::controls::{self, Settings, xbox};
use vita_platform::vita::{self, Input, Sample};

use vita_render::ui::*;

/// Input recordings (sim-oracle `.input` format) of sessions that failed.
const RECORDINGS: &str = "ux0:data/SKATEVITA/recordings";
const SECTORS: usize = 32;
/// A gap this long between wake-ups means the app was suspended: restart the clock
/// instead of catching up.
const SUSPEND_GAP: Duration = Duration::from_millis(250);

/// The six tricks of the input lab's acceptance test.
const TARGETS: [&str; 6] = ["Ollie", "Kickflip", "Heelflip", "360 Flip", "Hardflip", "Nollie Flip"];

fn target(trick: &Trick) -> Option<usize> {
    let label = trick.label.as_str();
    match label {
        "ID_TRICK_FLIP_OLLIE" if !trick.nollie => Some(0),
        "ID_TRICK_FLIP_KICKFLIP" if !trick.nollie => Some(1),
        "ID_TRICK_FLIP_HEELFLIP" if !trick.nollie => Some(2),
        "ID_TRICK_FLIP_360_FLIP" if !trick.nollie => Some(3),
        "ID_TRICK_FLIP_HARDFLIP" if !trick.nollie => Some(4),
        "ID_TRICK_FLIP_NOLLIE_KICKFLIP" => Some(5),
        "ID_TRICK_FLIP_KICKFLIP" if trick.nollie => Some(5),
        _ => None,
    }
}

fn display(trick: &Trick) -> String {
    let name = trick.label.strip_prefix("ID_TRICK_").unwrap_or(&trick.label);
    let stance = [(trick.switch, "S"), (trick.fakie, "F"), (trick.nollie, "N")]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, s)| *s)
        .collect::<String>();
    if stance.is_empty() {
        name.to_owned()
    } else {
        format!("{name} [{stance}]")
    }
}

#[derive(Clone, Copy)]
struct StickStats {
    /// Largest converted magnitude seen per direction sector.
    sector_max: [f32; SECTORS],
    raw_min: [u8; 2],
    raw_max: [u8; 2],
}
impl Default for StickStats {
    fn default() -> Self {
        Self {
            sector_max: [0.0; SECTORS],
            raw_min: [255; 2],
            raw_max: [0; 2],
        }
    }
}
impl StickStats {
    fn add(&mut self, raw: [u8; 2], converted: [f32; 2]) {
        for i in 0..2 {
            self.raw_min[i] = self.raw_min[i].min(raw[i]);
            self.raw_max[i] = self.raw_max[i].max(raw[i]);
        }
        let magnitude = (converted[0] * converted[0] + converted[1] * converted[1]).sqrt();
        if magnitude > 0.0 {
            let angle = converted[1].atan2(converted[0]).rem_euclid(core::f32::consts::TAU);
            let sector = ((angle / core::f32::consts::TAU * SECTORS as f32) as usize).min(SECTORS - 1);
            self.sector_max[sector] = self.sector_max[sector].max(magnitude);
        }
    }
    fn weakest(&self) -> f32 {
        self.sector_max.iter().copied().fold(f32::INFINITY, f32::min)
    }
}

/// One tick's presentation pair, due at `due` (when the tick ran), shown for the
/// following `period` (interpolation).
pub(crate) struct Published {
    pub due: Instant,
    pub period: Duration,
    pub previous: Snapshot,
    pub current: Snapshot,
    /// The traffic cars of the same tick (their previous and current poses).
    pub cars: Vec<skate_sim::CarPose>,
    /// The NPC skaters of the same tick (their previous and current poses, opacity).
    pub npcs: Vec<skate_sim::NpcPose>,
    /// The peds in view of the same tick.
    pub peds: Vec<skate_sim::PedPose>,
    /// The released hand props of the same tick.
    pub hand_props: Vec<skate_sim::HandPropPose>,
}
/// Published ticks kept for the renderer.
const RING: usize = 4;

#[derive(Default)]
pub(crate) struct Shared {
    // Controls (written by the sim thread every tick).
    pub sample: Option<Sample>,
    buttons: u16,
    triggers: [u8; 2],
    converted: [[f32; 2]; 2],
    sticks: [StickStats; 2],
    front_area: Option<controls::Area>,
    rear_area: Option<controls::Area>,
    pub settings: Settings,
    // Simulation.
    pub loading: bool,
    pub error: Option<String>,
    pub state: String,
    animation: String,
    pub speed: f32,
    pub ticks: u64,
    pub tick_us: u32,
    pub tick_us_max: u32,
    pub dropped: u64,
    pub pauses: u64,
    fpscr: u32,
    counts: [u32; TARGETS.len()],
    other: u32,
    log: std::collections::VecDeque<String>,
    /// Last saved recording of a failed session.
    saved: Option<String>,
    // Rendering.
    pub frames: std::collections::VecDeque<Published>,
    pub bone_names: Option<Vec<String>>,
    pub last_trick: Option<String>,
    // Worlds: the selected entry of `packs::WORLDS`, the loaded one, and a park's
    // render data handed to the main thread (None = the Course).
    pub world: usize,
    pub world_loaded: usize,
    pub park_render: Option<(usize, Option<vita_pack::map::Render>)>,
    /// The loaded world's movable props render (`props.pak`), for the main thread; `Some(None)`: none.
    pub props_render: Option<Option<vita_pack::map::PropRender>>,
    /// The props streamed in, at the last tick's poses.
    pub props: Vec<skate_sim::live::PropPose>,
    /// The loaded park's pieces' spans in its render (Object Dropper), handed over with `park_render`.
    pub park_pieces: Option<Vec<vita_pack::map::PieceDraws>>,
    /// The Object Dropper's frame (None until it first opens in this world).
    pub dropper: Option<skate_sim::object_dropper::world::DropperFrame>,
    /// Its retail screen while the editor is open (`dropper::screen_feed`) and the screen modes posted since the main
    /// thread last took them.
    pub dropper_screen: Option<skate_ui::fe::object_dropper_host::ObjectDropperFeed>,
    pub dropper_posts: Vec<u8>,
    pub dropper_quick_posts: Vec<u8>,
    /// The Quick Menu's Style / Branding list callbacks from the movie, for the editor: (row, selected).
    pub dropper_list: Vec<(usize, bool)>,
    /// The open world's reset question: raised by the editor (the main thread shows it), answered by the main thread
    /// (Yes: true).
    pub dropper_ask_reset: bool,
    pub dropper_reset: Option<bool>,
    /// The street sweeper code: the moved objects go back.
    pub objects_reset: bool,
    /// Start in a park editor: the main thread asks the editor to close before the pause menu opens (retail
    /// `825CB440`), and keeps whether its screen is still on the menu stage (the pause waits for both, else the pause
    /// menu's captured frame shows the editor's screen under it).
    pub dropper_close: bool,
    pub dropper_screen_loaded: bool,
    /// The loaded world is a skate.Park (the phone's rows: Edit Park, Reset All Props).
    pub in_skate_park: bool,
    /// An anywhere photo runs: the phone's third row places the photographer.
    pub photographer_armed: bool,
    /// The park teleporters the player placed with the Object Dropper (`Session::dropper_teleporters`).
    pub park_teleporters: Vec<skate_sim::object_dropper::world::ParkTeleporter>,
    /// The loaded world's car models for the main thread (`Session::car_models` order; an
    /// empty list: no traffic).
    pub cars_render: Option<Vec<Option<vita_pack::skater::Skater>>>,
    /// The loaded world's ped models (`Session::ped_models` order) and the ped rig (bone names,
    /// parents, animated flags) for the main thread; an empty list: no peds.
    pub peds_render: Option<(Vec<Option<vita_pack::skater::Skater>>, Option<(Vec<String>, Vec<i32>, Vec<bool>)>)>,
    /// The hand prop models (by `Session::hand_prop_models` index) for the renderer.
    pub hand_props_render: Option<Vec<Option<vita_pack::skater::Skater>>>,
    /// The living world's settings (traffic, density, NPC draw distance), applied at the
    /// next load and live when `living_changed` is set.
    pub living: skate_sim::LivingWorldSettings,
    pub living_changed: bool,
    /// Population counts (skaters, peds, cars) for the log.
    pub living_counts: Option<[usize; 3]>,
    // Game.
    /// The difficulty to load with (and to apply live when it changes).
    pub difficulty: crate::settings::Difficulty,
    /// Game Settings > Camera Angle High (applied to the session live).
    pub camera_high: bool,
    /// The solve's constraint iterations (the Physics setting: 25 Fast, 50 Retail).
    pub solver_iterations: u32,
    /// The Object Dropper's "All objects" setting (taken when the editor next opens), and its measuring limits (the
    /// debug overlay on, D6d).
    pub dropper_all: bool,
    pub dropper_measure: bool,
    /// The Object Dropper's "Free camera" setting (taken when the editor next opens).
    pub dropper_free_camera: bool,
    /// No stepping while set (menus); the clock restarts on resume.
    pub paused: bool,
    /// The replay asks for the collision world (its cameras' sweeps); the paused sim thread lends it and takes it
    /// back before any tick (a tick changes the world in place and needs it unshared).
    pub want_camera_world: bool,
    pub camera_world: Option<skate_sim::live::CameraWorld>,
    /// Request: teleport the skater to the world's spawn.
    pub respawn: bool,
    /// Request (Save Park): the skate.park's `.park` bytes under this name; answered in `park_saved` (None outside a
    /// park).
    pub park_save: Option<String>,
    pub park_saved: Option<(String, Option<Vec<u8>>)>,
    /// A park is being written: the player's pad reads neutral, so nothing can be done while the save wheel spins.
    pub input_frozen: bool,
    /// Request (My Parks): lay this saved park (`.park` bytes) over the park, once its world has loaded.
    pub park_load: Option<Vec<u8>>,
    /// Request (New Park): lay this Park Setup template (its world row) over the park, once its world has loaded.
    pub park_template: Option<String>,
    /// The skate.park has Object Dropper edits not saved yet.
    pub park_unsaved: bool,
    /// Requests from Call Skater (FE 62): a character key to call (true) or dismiss (false), in order.
    pub skater_calls: Vec<(String, bool)>,
    /// Phase 5 C11d: the save skater slots of the joined teammates (1..4), from the career; `teammate_slots_changed`
    /// sends them to the loaded district's pool.
    pub teammate_slots: std::collections::BTreeSet<u32>,
    pub teammate_slots_changed: bool,
    /// The called skaters (character keys, oldest first) and the NPC serials of those riding, as of the last tick.
    pub called_skaters: Vec<String>,
    pub called_serials: Vec<u32>,
    /// A challenge's camera: the NPC it follows (serial) and the black overlay's alpha.
    pub staging: (Option<u32>, f32),
    /// A photo challenge's photo NIS for the main thread to play, and the shot picker open over it.
    pub photo_reel: Option<skate_sim::challenges::ftl::PhotoReel>,
    pub photo_picker: bool,
    /// The main thread's answers: the photo NIS is up at its shots; the photo was taken.
    pub photo_reel_shown: bool,
    /// A highlight clip was skipped (A); the reel, or a dropped photo NIS, is over (from the sim thread).
    pub reel_skipped: bool,
    pub reel_over: bool,
    pub photo_taken: Option<skate_core::challenges::photo_select::FinishMode>,
    /// The actors with a follow indicator (their trail is drawn; no minimap icon).
    pub follow_serials: Vec<u32>,
    /// Request: teleport the skater to a locator (a Challenge Map location); it waits while a world loads, then
    /// applies to the new session.
    pub teleport: Option<[[f32; 4]; 4]>,
    /// The pending `teleport` lands on foot (a Challenge Map sign-up, upstream `plan_sign_up`).
    pub teleport_on_foot: bool,
    /// Phase 5 C11: a challenge signed up from the Challenge Map, started once its world and the teleport are done.
    pub challenge_map_sign_up: Option<String>,
    /// Phase 5 C11f: a challenge offered without a sign-up spot (the career's queued first challenge): its sign-up
    /// card opens first, and Start signs up through the Challenge Map's path (upstream `ChallengeOffer`).
    pub challenge_offer: Option<String>,
    /// A new challenge director was installed: the career's records are wanted again.
    pub challenge_records_wanted: bool,
    pub score: skate_sim::live::Score,
    /// The career stats totals (loaded by the main thread at boot; the sim thread copies the session's when they
    /// change, the main thread writes them when `career_changed`).
    pub career: skate_core::career_stats::CareerStats,
    pub career_changed: bool,
    /// A new career reset the totals: the session starts its own again from them.
    pub career_restart: bool,
    /// The unlock store and the team brand (loaded by the main thread at boot; written by it when
    /// `progression_changed`).
    pub progression: crate::progression::Progression,
    pub progression_changed: bool,
    /// Messages for the career on the main thread (challenge results, discoveries), oldest first (Phase 5 C5).
    pub career_messages: Vec<skate_ui::career_host::CareerMessage>,
    /// Phase 5 C6: the challenge HUD components asked for and what they show (`challenge_hud::Feed`), and `dev-start`'s
    /// commands for the challenge screens (`screens poster`, `screens end pass`, ...), for the main thread.
    pub challenge_hud: crate::challenge_hud::Feed,
    /// Phase 5 C7 (`challenge_flow.rs`): the world's spots, the ones whose sign-up sphere holds the player, the run
    /// (sim thread), and the main thread's requests, records and "the HUD is loaded".
    pub challenge_listings: Vec<crate::challenge_flow::ListingInfo>,
    pub challenge_near: Vec<String>,
    pub challenge_running: Option<String>,
    pub challenge_request: Option<crate::challenge_flow::Request>,
    pub challenge_records: Option<Box<skate_sim::challenges::director::Records>>,
    pub challenge_hud_ready: bool,
    /// Phase 5 C11g (lesson demos): `nis.pak` is there (main thread), the scene asked for and its serial (sim
    /// thread: a new serial restarts), and the main thread's report that it ended.
    pub nis_available: bool,
    pub nis: Option<String>,
    pub nis_serial: u32,
    pub nis_done: bool,
    /// The scene is the career's own, between challenges (career_shows.rs): no challenge runs, and the main thread takes its end.
    pub nis_career: bool,
    /// How much of the screen the out of bounds static covers, 0 to 1.
    pub oob_static: f32,
    /// With `nis_done`: the scene could not be shown.
    pub nis_failed: bool,
    /// The requested scene is a win's outro: where it plays; its first actor is the player.
    pub nis_outro: Option<skate_data::career_rows::OutroScene>,
    /// A team challenge's intro: who stands in each of the scene's actor slots.
    pub nis_cast: Option<Vec<skate_sim::challenges::teams::CastSlot>>,
    /// Game Settings > Units (the distance meter's feet), set by the main thread each frame.
    pub imperial: bool,
    /// A race's minimap gate icons (sim thread), drawn by the minimap with the career's icon records.
    /// Phase 5 C12 M2: a challenge's music triggers (code, contest), for the main thread's music.
    pub music_triggers: Vec<(u8, bool)>,
    pub challenge_gate_icons: Vec<skate_sim::challenges::race::GateIcon>,
    /// A race's gate ribbons: indicator row, colour row, box frame (rows right, up, forward, centre), half extents.
    pub challenge_ribbons: Vec<(String, Option<String>, [[f32; 4]; 4], [f32; 3])>,
    /// The running challenge's own marker ribbons (races, contests, own the spot, 1-Ups), beside the gates'.
    /// The free skate icons over the open challenges.
    pub challenge_world_icons: Vec<(String, Option<String>, [[f32; 4]; 4], [f32; 3])>,
    pub challenge_own_ribbons: Vec<(String, Option<String>, [[f32; 4]; 4], [f32; 3])>,
    /// Tutorials (Phase 5 C8): callout changes and an end dialog to open (sim thread), its pick (main thread).
    pub challenge_callouts: Vec<crate::challenge_flow::CalloutCommand>,
    pub challenge_end_dialog: Option<crate::challenge_flow::EndRequest>,
    pub challenge_end_choice: Option<skate_core::challenges::end_dialog::Action>,
    #[cfg(feature = "dev-start")]
    pub screen_commands: Vec<String>,
    /// `dev-start`'s career commands for the main thread (`career new`, `career skip`, `grant all`).
    #[cfg(feature = "dev-start")]
    pub career_commands: Vec<String>,
    /// The created skaters (loaded by the main thread at boot; written by it when `skaters_changed`).
    pub skaters: crate::skaters::Skaters,
    pub skaters_changed: bool,
    /// The player's record, as the main thread built the look from it and the customisation edits it.
    pub player: Option<skate_core::skater_record::SkaterRecord>,
    /// The record's values for the simulation (`skaters::sim_profile`), taken by each session; new when
    /// `skater_profile_new`.
    pub skater_profile: Option<serde_json::Value>,
    pub skater_profile_new: bool,
    pub state_id: u32,
    /// The session marker overlay's state.
    pub marker: skate_sim::MarkerView,
    /// The manual meter's input.
    pub manual: skate_sim::ManualView,
    /// The original HUD movie's input, one entry per simulation tick; the main
    /// thread plays them in order. `hud_generation` changes when the session (re)loads.
    pub hud_feeds: std::collections::VecDeque<skate_sim::live::HudFeed>,
    pub hud_latest: skate_sim::live::HudFeed,
    pub hud_generation: u64,
    /// Decoded stock animation bytes (bounded by `live::ANIMATION_BUDGET`).
    pub animation_bytes: usize,
    /// Set while a failed session reloads.
    pub recovering: bool,
    // Requests from the main thread.
    pub reset: bool,
    pub reload: bool,
    /// Request to the main thread: exit the app (autoplay finished).
    pub quit: bool,
}

pub(crate) fn sim_thread(shared: &Mutex<Shared>) {
    crate::alloc::tag_thread("sim");
    let pinned = vita::pin_current_thread(1);
    let input = Input::new();
    {
        let mut s = shared.lock().unwrap();
        s.fpscr = vita::fpscr();
        s.front_area = Some(input.front_area);
        s.rear_area = Some(input.rear_area);
    }
    println!("sim thread: core 1 ({pinned:#x}), fpscr {:#010x}, panels {:?} / {:?}", vita::fpscr(), input.front_area, input.rear_area);
    let assets = std::path::Path::new(crate::packs::mount());
    skate_sim::live::enable_game_switches();
    // What lasts the whole game comes before any world, so that it stands at the start of the heap and not among a
    // world's blocks: the sound, then the animation banks (15 MB, two 10.8 MB blocks while they are read, and 20 MB of
    // small blocks) and the collections. They stay: read again before each load, 10.8 MB was refused.
    crate::retail_audio::wait_for_host();
    if let Err(e) = skate_data::animation_banks::AnimationBanks::load(assets) {
        println!("animation banks at boot: {e}");
    }
    if let Err(e) = skate_data::collections::Collections::load(assets) {
        println!("collections at boot: {e}");
    }
    #[cfg(feature = "replay")]
    crate::autoplay::run(shared, assets);
    loop {
        {
            let mut s = shared.lock().unwrap();
            s.loading = true;
            s.reload = false;
        }
        // The last world's recordings go before the next world loads (they are of no use in it): the instant
        // replay's keys are tens of MB of small blocks spread through the heap, and with them still held a district's
        // 7.4 MB index found no free piece that large (DownTown to Industrial, streaming benchmark).
        // Everything of the last world stops and goes before anything of the next one is asked for (the session itself
        // went at the end of the last pass of this loop). The audio host acts on its next frame.
        crate::retail_audio::leave_map();
        crate::session_replay::clear();
        crate::world_replay::clear();
        crate::packs::stop_district();
        crate::alloc::chunk_census("at the change");
        crate::alloc::release_reserve();
        crate::alloc::flush_every_thread();
        std::thread::sleep(Duration::from_millis(100));
        {
            let world = shared.lock().unwrap().world;
            crate::packs::prepare_window_buffers(crate::packs::WORLDS[world]);
        }
        crate::alloc::flush_thread_cache();
        let started = Instant::now();
        let (world, difficulty) = {
            let s = shared.lock().unwrap();
            (s.world, s.difficulty.key())
        };
        let name = crate::packs::WORLDS[world];
        crate::alloc::take_biggest_asked();
        println!("LOAD {name}: largest free block {} MiB, large blocks {:.1} MB, small {:.1} MB", crate::alloc::largest_free_mib(), crate::alloc::large_blocks().0 as f64 / 1e6, crate::alloc::small_blocks() as f64 / 1e6);
        crate::alloc::chunk_census("every thread's cache given back");
        crate::alloc::heap_map(&format!("before loading {name}"));
        let session = if world == 0 {
            crate::packs::clear_district();
            shared.lock().unwrap().park_render = Some((0, None));
            Session::load(assets, difficulty)
        } else {
            match crate::packs::load_park(name) {
                Ok((sim, render, pieces)) => {
                    let mut s = shared.lock().unwrap();
                    s.park_render = Some((world, Some(render)));
                    s.park_pieces = Some(pieces);
                    drop(s);
                    Session::load_map(assets, difficulty, Some(sim))
                }
                Err(e) => Err(e),
            }
        };
        // The world's movable props render, when props.pak has it.
        let props_render = (world != 0)
            .then(|| skate_data::vfs::read(&std::path::Path::new(assets).join(format!("private/native-props/{name}.render"))).ok())
            .flatten()
            .and_then(|bytes| match vita_pack::map::PropRender::from_pack(&bytes) {
                Ok(r) => Some(r),
                Err(e) => {
                    println!("props render {name}: {e}");
                    None
                }
            });
        shared.lock().unwrap().props_render = Some(props_render);
        let mut session = match session {
            Ok(mut session) => {
                crate::alloc::stage(&format!("{name}: session loaded (before the living world)"));
                // Game Settings > Camera Angle (the session starts on Low, a new retail profile's).
                session.set_camera_type(u32::from(shared.lock().unwrap().camera_high));
                if let Some(profile) = shared.lock().unwrap().skater_profile.clone() {
                    session.set_profile(profile);
                }
                if let Some((props, awake)) = session.prop_counts() {
                    println!("props: {props} placed, {awake} streamed in");
                }
                // The living world (districts) and its car models for the renderer.
                let settings = shared.lock().unwrap().living.clone();
                let cars = if session.start_living_world(settings) {
                    session.set_teammate_slots(&shared.lock().unwrap().teammate_slots);
                    let models: Vec<Option<vita_pack::skater::Skater>> = session
                        .car_models()
                        .iter()
                        .map(|glb| {
                            let path = std::path::Path::new(assets).join(glb.strip_suffix(".glb").unwrap_or(glb)).with_extension("car");
                            match skate_data::vfs::read(&path).map_err(|e| e.to_string()).and_then(|b| vita_pack::skater::Skater::from_pack(&b)) {
                                Ok(m) => Some(m),
                                Err(e) => {
                                    println!("car model {}: {e}", path.display());
                                    None
                                }
                            }
                        })
                        .collect();
                    println!("living world: {} car models", models.iter().flatten().count());
                    models
                } else {
                    Vec::new()
                };
                // The ped models.
                let ped_models = session.ped_models();
                let peds: Vec<Option<vita_pack::skater::Skater>> = ped_models
                    .iter()
                    .map(|recipe| {
                        let path = std::path::Path::new(assets).join(format!("private/living_world/models/{recipe}.ped"));
                        skate_data::vfs::read(&path).ok().and_then(|b| vita_pack::skater::Skater::from_pack(&b).map_err(|e| println!("ped model {recipe}: {e}")).ok())
                    })
                    .collect();
                if !ped_models.is_empty() {
                    println!("living world: {} ped models of {}", peds.iter().flatten().count(), ped_models.len());
                }
                // The hand prop models.
                let hand_models = session.hand_prop_models();
                let hands: Vec<Option<vita_pack::skater::Skater>> = hand_models
                    .iter()
                    .map(|path| skate_data::vfs::read(&std::path::Path::new(assets).join(path)).ok().and_then(|b| vita_pack::skater::Skater::from_pack(&b).map_err(|e| println!("hand prop model {path}: {e}")).ok()))
                    .collect();
                {
                    // The guard ends here: the lines below lock the shared state again.
                    let mut s = shared.lock().unwrap();
                    s.cars_render = Some(cars);
                    s.peds_render = Some((peds, session.ped_rig()));
                    s.hand_props_render = Some(hands);
                }
                println!("session loaded in {:.1} s: {name}", started.elapsed().as_secs_f32());
                println!("LOAD {name}: biggest block asked {:.1} MB, largest free block now {} MiB", crate::alloc::take_biggest_asked() as f64 / 1e6, crate::alloc::largest_free_mib());
                crate::alloc::stage(&format!("{name}: living world and its models loaded"));
                static LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                crate::retail_audio::set_map(name, LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1);
                shared.lock().unwrap().world_loaded = world;
                session
            }
            Err(error) => {
                println!("session load failed: {error}");
                let mut s = shared.lock().unwrap();
                s.loading = false;
                s.error = Some(format!("load: {error}"));
                drop(s);
                wait_for_reload(shared, &input);
                continue;
            }
        };
        {
            let mut s = shared.lock().unwrap();
            s.loading = false;
            s.recovering = false;
            s.error = None;
            s.frames.clear();
            s.bone_names = Some(session.bone_names().to_vec());
            s.respawn = false;
            s.hud_feeds.clear();
            s.hud_latest = session.hud_feed();
            s.hud_generation += 1;
        }
        // Manual session markers: LB shows the prompt, LB + D-pad down places, LB +
        // D-pad up held returns (not in the scripted soak, whose pad is a recording).
        // The career stats count from the saved totals (not in the scripted soak, whose pad is a recording).
        #[cfg(not(feature = "soak"))]
        session.start_career_stats(shared.lock().unwrap().career.clone());
        #[cfg(not(feature = "soak"))]
        if let Err(e) = session.set_session_markers(true) {
            println!("session markers unavailable: {e}");
        }
        run_session(shared, &input, &mut session, difficulty, name);
    }
}

/// While nothing runs, keep the controls display alive until a reload is requested.
fn wait_for_reload(shared: &Mutex<Shared>, input: &Input) {
    loop {
        let sample = input.poll();
        let mut s = shared.lock().unwrap();
        s.sample = Some(sample);
        if s.reload {
            return;
        }
        drop(s);
        std::thread::sleep(Duration::from_millis(16));
    }
}

/// The bound of the decoded animation keys on the Vita (see `run_session`).
pub(crate) const ANIMATION_BUDGET: usize = 16 << 20;

fn run_session(shared: &Mutex<Shared>, input: &Input, session: &mut Session, mut difficulty: &'static str, map: &str) {
    let mut next = Instant::now();
    // Phase 5 C7: the challenge director for this world's own the spots (the career's rows, discovery, the run).
    let mut flow = crate::challenge_flow::Flow::default();
    flow.install(session, shared, map);
    let mut cues = crate::audio::Cues::default();
    let mut events = Vec::new();
    let mut last_wake = next;
    let mut camera_high = shared.lock().unwrap().camera_high;
    let mut second = Instant::now();
    let mut max_this_second = 0u32;
    // Every tick's pad state, so a failed session can be replayed on the desktop
    // (the simulation is deterministic): buttons, triggers, left, right.
    let mut recording: Vec<[i32; 7]> = Vec::with_capacity(60 * 60 * 30);
    // This tick's cars, copied into the published ring entry.
    let mut cars: Vec<skate_sim::CarPose> = Vec::new();
    // This tick's NPC skaters.
    let mut npcs: Vec<skate_sim::NpcPose> = Vec::new();
    // This tick's peds in view, and the ped model list `PedPose::model` indexes.
    let mut peds: Vec<skate_sim::PedPose> = Vec::new();
    let ped_models = session.ped_models();
    // The ped rig's parents (the world replay's local joints).
    let ped_parents: Vec<i32> = session.ped_rig().map(|(_, parents, _)| parents).unwrap_or_default();
    // This tick's streamed-in props.
    let mut props: Vec<skate_sim::live::PropPose> = Vec::new();
    // This tick's released hand props.
    let mut hand_props: Vec<skate_sim::HandPropPose> = Vec::new();
    // The Physics setting, applied before the first tick and whenever it changes.
    let mut iterations = shared.lock().unwrap().solver_iterations;
    session.set_solver_iterations(iterations);
    // The decoded animation keys: 16 MiB instead of 24 since the retail audio (the districts
    // are at the heap's limit; a trimmed clip decodes again to the same words).
    session.set_animation_budget(ANIMATION_BUDGET);
    crate::session_replay::clear();
    crate::world_replay::clear();
    let mut budgets = crate::memory_budget::Budgets::new(crate::world_replay::BUDGET, ANIMATION_BUDGET);
    let mut budget_logged = None;
    println!("physics: {iterations} solver iterations");
    let mut paused_since: Option<Instant> = None;
    // The Object Dropper: the last tick's buttons (the phone's LB + B opens it) and the stand-in catalogue list.
    let mut previous_buttons = 0u16;
    // The reset question is up: the editor waits for its answer.
    let mut asking_reset = false;
    shared.lock().unwrap().dropper = None;
    #[cfg(feature = "state-log")]
    let mut last_state = String::new();
    loop {
        // Menus: no stepping, silence. A world that has not ticked yet takes one tick
        // with a neutral pad so it shows behind the menu.
        let mut neutral = false;
        {
            let mut s = shared.lock().unwrap();
            if s.reload {
                publish_career(&mut s, session);
                crate::retail_audio::silence();
                return;
            }
            if s.paused {
                if s.frames.is_empty() && session.ticks() < 8 {
                    neutral = true;
                } else {
                    paused_since.get_or_insert_with(Instant::now);
                    // Save Park from the pause menu: answered at once (the paused world is not ticking), so the save
                    // wheel starts with the save, not when the menu closes.
                    if let Some(name) = s.park_save.take() {
                        s.park_saved = Some((name, session.park_file()));
                    }
                    // Start in the editor leaves it for the pause menu (retail `825CB440`, "to pause"), its edits kept.
                    if session.editor_open() {
                        session.close_editor();
                        s.dropper = session.dropper_frame();
                        s.dropper_screen = None;
                        asking_reset = false;
                        println!("object dropper: closed for the pause menu");
                    }
                    if s.want_camera_world {
                        if s.camera_world.is_none() {
                            s.camera_world = Some(session.camera_world());
                        }
                    } else {
                        s.camera_world = None;
                    }
                    drop(s);
                    crate::retail_audio::silence();
                    let mut feed = crate::audio::FEED.lock().unwrap();
                    (feed.params.rolling, feed.params.grinding, feed.params.sliding) = (0.0, 0.0, 0.0);
                    drop(feed);
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
            }
            // No tick runs while the world is lent out.
            s.camera_world = None;
            // Resume: the clock restarts (no catch-up) and the published ticks move
            // forward by the pause, so the interpolation continues without a hold.
            if let Some(since) = paused_since.take() {
                let gap = since.elapsed();
                for e in s.frames.iter_mut() {
                    e.due += gap;
                }
                next = Instant::now();
                last_wake = next;
                session.suspend_session_markers();
            }
            session.set_dropper_all(s.dropper_all);
            session.set_dropper_free_camera(s.dropper_free_camera);
            session.set_dropper_measure(s.dropper_measure);
            if s.solver_iterations != iterations {
                iterations = s.solver_iterations;
                session.set_solver_iterations(iterations);
                println!("physics: {iterations} solver iterations (live)");
            }
            if std::mem::take(&mut s.skater_profile_new) {
                if let Some(profile) = s.skater_profile.clone() {
                    session.set_profile(profile);
                }
            }
            if std::mem::take(&mut s.teammate_slots_changed) {
                session.set_teammate_slots(&s.teammate_slots);
            }
            if std::mem::take(&mut s.living_changed) {
                session.set_living_settings(s.living.clone());
                println!("living world: {:?} (live)", s.living);
            }
            for (key, call) in std::mem::take(&mut s.skater_calls) {
                if call {
                    println!("LIVING call skater {key}: {:?}", session.call_skater(&key));
                } else {
                    println!("LIVING dismiss skater {key}: {}", if session.dismiss_skater(&key) { "freed" } else { "not called" });
                }
            }
            s.called_skaters = session.called_skaters();
            s.staging = session.challenge_staging();
            s.called_serials = session.called_serials();
            s.follow_serials = session.follow_serials();
            s.living_counts = session.living_counts();
            if let (Some([skaters, peds, cars]), 0) = (s.living_counts, session.ticks() % 600) {
                println!("LIVING skaters={skaters} peds={peds} cars={cars} tick={} {}", session.ticks(), session.ped_brain_summary());
            }
            if s.camera_high != camera_high {
                camera_high = s.camera_high;
                session.set_camera_type(u32::from(camera_high));
            }
            if s.difficulty.key() != difficulty {
                difficulty = s.difficulty.key();
                if let Err(e) = session.set_difficulty(difficulty) {
                    println!("difficulty: {e}");
                }
                println!("difficulty: {difficulty} (live)");
            }
            if let Some(name) = s.park_save.take() {
                s.park_saved = Some((name, session.park_file()));
            }
            if std::mem::take(&mut s.respawn) {
                if let Err(e) = session.respawn() {
                    println!("respawn: {e}");
                }
            }
            if !s.reload && !s.loading {
                if let Some(bytes) = s.park_load.take() {
                    match session.load_park(&bytes) {
                        Ok((kept, dropped, refused)) => println!("park loaded: {kept} pieces kept, {dropped} dropped, {refused} over the budgets"),
                        Err(e) => println!("park load: {e}"),
                    }
                }
                if let Some(world) = s.park_template.take() {
                    match session.load_template(&world) {
                        Ok((kept, dropped, refused)) => println!("park template {world}: {kept} pieces kept, {dropped} dropped, {refused} over the budgets"),
                        Err(e) => println!("park template {world}: {e}"),
                    }
                }
                if let Some(matrix) = s.teleport.take() {
                    let on_board = !std::mem::take(&mut s.teleport_on_foot);
                    match session.teleport_ex(matrix, on_board) {
                        Ok(()) => println!("teleport to ({:.1}, {:.1}, {:.1})", matrix[3][0], matrix[3][1], matrix[3][2]),
                        Err(e) => println!("teleport: {e}"),
                    }
                }
            }
        }
        // The heap refused a block: the caches shrink on this tick, not at the next check.
        if crate::alloc::take_low() {
            budgets.refused();
            crate::world_replay::set_budget(budgets.replay);
            session.set_animation_budget(budgets.animation);
            println!("MEMORY LOW: a block was refused at {:.1} MB held; the replay and the animation keys shrink for a minute", (crate::alloc::large_blocks().0 + crate::alloc::small_blocks()) as f64 / 1e6);
        }
        let now = Instant::now();
        if now - last_wake > SUSPEND_GAP {
            println!("SUSPEND sim thread: {} ms gap, clock restarted", (now - last_wake).as_millis());
            next = now;
            shared.lock().unwrap().pauses += 1;
        }
        last_wake = now;
        let period = session.period();
        let mut due = if neutral {
            next = now;
            1
        } else if now >= next {
            (now - next).as_nanos() / period.as_nanos() + 1
        } else {
            0
        } as u64;
        if due > 3 {
            let dropped = due - 3;
            next += period * dropped as u32;
            shared.lock().unwrap().dropped += dropped;
            due = 3;
        }
        for _ in 0..due {
            #[cfg_attr(feature = "soak", allow(unused_variables))]
            let (mut settings, frozen) = {
                let g = shared.lock().unwrap();
                (g.settings, g.input_frozen)
            };
            // The Object Dropper's menus (the catalogue, the Quick Menu) take Left / Right from the d-pad and use no
            // bumpers: there the d-pad stays a d-pad whatever the "D-pad left / right as LB / RB" setting says.
            use skate_sim::object_dropper::Mode;
            if session.dropper_editor().is_some_and(|e| matches!(e.mode, Mode::Catalog | Mode::Properties)) {
                settings.dpad_bumpers = false;
            }
            let sample = input.poll();
            let mut state = if neutral || frozen {
                XboxState { buttons: 0, triggers: [0, 0], left: [0, 0], right: [0, 0] }
            } else {
                #[cfg(feature = "soak")]
                let scripted = crate::soak::state(shared, session);
                #[cfg(not(feature = "soak"))]
                let scripted = input.xbox(&sample, &settings);
                scripted
            };
            // Phase 5 C4: an unattended challenge script runs every tick and may ride for the player.
            #[cfg(feature = "dev-start")]
            if let Some(pad) = crate::dev_start::tick(shared, session) {
                state = pad;
            }
            let values = convert(&state, 0);
            let converted = [
                [values[16] - values[17], values[18] - values[19]],
                [values[20] - values[21], values[22] - values[23]],
            ];
            let (buttons, triggers) = (state.buttons, state.triggers);
            // The first 30 minutes (preallocated; nothing grows after that).
            if recording.len() < recording.capacity() {
                recording.push([
                    i32::from(state.buttons),
                    i32::from(state.triggers[0]),
                    i32::from(state.triggers[1]),
                    i32::from(state.left[0]),
                    i32::from(state.left[1]),
                    i32::from(state.right[0]),
                    i32::from(state.right[1]),
                ]);
            }
            // The phone's Object Dropper row (LB held, B pressed: retail FE input 0x40) opens the editor.
            let pressed = state.buttons & !previous_buttons;
            previous_buttons = state.buttons;
            // While an anywhere photo runs that row is Place Photographer instead.
            if !session.editor_open() && session.photographer_armed() && state.buttons & crate::dropper::LB != 0 && pressed & crate::dropper::B != 0 {
                if session.place_photographer() {
                    println!("CHALLENGE photographer placed");
                }
            } else if !session.editor_open() && !session.editor_pending() && state.buttons & crate::dropper::LB != 0 && pressed & crate::dropper::B != 0 {
                // The skater brakes first; the editor opens once they have stopped.
                session.request_editor();
                println!("object dropper: asked (the skater brakes)");
            }
            // The phone's Reset All Props row (LB held, Y pressed: retail FE input 0x100, offered in skate.Parks only,
            // gate `826691D0`): every edit undone and the moved props back.
            if !session.editor_open() && session.in_skate_park() && state.buttons & crate::dropper::LB != 0 && pressed & crate::dropper::Y != 0 {
                session.reset_dropper();
                println!("object dropper: reset all props");
            }
            if std::mem::take(&mut shared.lock().unwrap().objects_reset) {
                session.reset_moved_objects();
                println!("cheat: moved objects back");
            }
            // Start in a park editor: closed before the pause menu opens.
            if std::mem::take(&mut shared.lock().unwrap().dropper_close) && session.editor_open() {
                session.close_editor();
                asking_reset = false;
                println!("object dropper: closed for the pause menu");
            }
            // The Quick Menu's Style / Branding list (the movie's highlight and select).
            let list = std::mem::take(&mut shared.lock().unwrap().dropper_list);
            for (row, select) in list {
                session.dropper_quick_list(row, select);
            }
            // The reset question's answer (Yes resets every object; the editor stays open).
            if asking_reset {
                match shared.lock().unwrap().dropper_reset.take() {
                    Some(yes) => {
                        asking_reset = false;
                        println!("object dropper: reset all {}", if yes { "yes" } else { "no" });
                        if yes {
                            session.reset_dropper();
                        }
                    }
                    None => state = XboxState { buttons: 0, triggers: [0, 0], left: [0, 0], right: [0, 0] },
                }
            }
            let tick_start = Instant::now();
            let was_open = session.editor_open();
            let report = session.step(state);
            if !was_open && session.editor_open() {
                println!("object dropper: open");
            }
            if !report.editor.is_empty() {
                println!("object dropper: {:?}", report.editor);
            }
            let mut asking_reset_raised = false;
            if report.editor.contains(&skate_sim::object_dropper::Event::ConfirmReset) {
                asking_reset = true;
                asking_reset_raised = true;
            }
            // The editor closed: its edits to save (written by the main thread).
            #[cfg(feature = "stage-profile")]
            if session.ticks() % 600 == 0 {
                let mut stages = skate_sim::profile_take();
                stages.retain(|s| s.0.starts_with("z_"));
                stages.sort_by(|a, b| b.1.cmp(&a.1));
                // Counters (`_n`) as a mean per tick, timers in ms per tick.
                let line: Vec<String> = stages.iter().map(|(n, v, _)| if n.ends_with("_n") { format!("{n}={:.1}", *v as f64 / 600.0) } else { format!("{n}={:.2}", *v as f64 / 600.0 / 1e6) }).collect();
                println!("STAGES ms/tick over 600 ticks: {} (state {})", line.join(" "), session.state_name());
                let spans: Vec<String> = crate::span_profile::PROFILER.take().iter().take(16).map(|(n, t, _)| format!("{n}={:.2}", t.as_secs_f64() * 1e3 / 600.0)).collect();
                println!("SPANS ms/tick: {}", spans.join(" "));
            }
            if !neutral {
                crate::session_replay::record(session);
            }
            #[cfg(feature = "state-log")]
            {
                let state = session.state_name();
                if state != last_state {
                    println!("STATE tick {} {last_state} -> {state} anim {}", session.ticks(), session.animation_name().unwrap_or("-"));
                    last_state = state;
                }
            }
            let tick_us = tick_start.elapsed().as_micros() as u32;
            max_this_second = max_this_second.max(tick_us);
            let due_at = next;
            next += session.period();

            // Sound cues from this tick.
            let (deck, speed) = session.board();
            let id = session.state_id();
            for id in &report.marker_audio {
                // The retail audio plays the front-end records; the synth keeps its cues until it has them.
                crate::retail_audio::marker_sound(*id);
                events.push(match *id {
                    skate_sim::AUDIO_SET => crate::audio::Event::MarkerSet,
                    skate_sim::AUDIO_RETURN => crate::audio::Event::MarkerReturn,
                    skate_sim::AUDIO_DENIED => crate::audio::Event::MarkerDenied,
                    _ => continue,
                });
            }
            let (rolling, grinding, sliding) = cues.tick(id, deck[1], speed, session.period().as_secs_f32(), &mut events);
            {
                let mut feed = crate::audio::FEED.lock().unwrap();
                feed.params.rolling = rolling;
                feed.params.grinding = grinding;
                feed.params.sliding = sliding;
                // Bounded in case the audio thread is not draining it.
                if feed.events.len() < 64 {
                    feed.events.append(&mut events);
                }
                events.clear();
            }
            if session.presentation().is_some() {
                session.car_poses(&mut cars);
                session.npc_poses(&mut npcs);
                session.ped_poses(&ped_models, &mut peds);
                session.hand_prop_poses(&mut hand_props);
                session.prop_poses(&mut props);
                // Outside the shared lock: the renderer is not held while the tick is recorded.
                if !neutral {
                    crate::world_replay::record(session, &cars, &npcs, &peds, &ped_parents, &hand_props, &props);
                }
            }
            // The editor's frame and screen, built before taking the lock (the main thread waits on it).
            let dropper_frame = session.dropper_frame();
            let dropper_screen = session.dropper_editor().map(crate::dropper::screen_feed);
            let dropper_posts = session.take_dropper_posts();
            let dropper_quick_posts = session.take_dropper_quick_posts();
            // Every ten seconds while the editor is open: what the world holds (D6d measurements).
            if session.editor_open() && session.ticks() % 600 == 0 {
                if let Some(line) = session.dropper_usage_line() {
                    println!("{line}");
                }
            }
            let mut s = shared.lock().unwrap();
            if let Some((previous, current)) = session.presentation() {
                publish(&mut s.frames, due_at, session.period(), previous, current, &cars, &npcs, &peds, &hand_props);
                s.props.clear();
                s.props.extend_from_slice(&props);
            }
            push_hud(&mut s, session.hud_feed());
            flow.pump(session, &mut s);
            s.dropper = dropper_frame;
            s.dropper_screen = dropper_screen;
            s.in_skate_park = session.in_skate_park();
            s.photographer_armed = session.photographer_armed();
            s.park_teleporters = session.dropper_teleporters();
            s.park_unsaved = session.park_unsaved();
            s.dropper_posts.extend(dropper_posts);
            s.dropper_quick_posts.extend(dropper_quick_posts);
            s.dropper_ask_reset |= std::mem::take(&mut asking_reset_raised);
            s.marker = session.marker_view();
            s.manual = session.manual_view();
            s.state_id = id;
            s.speed = speed;
            s.score = session.score();
            s.sample = Some(sample);
            s.buttons = buttons;
            s.triggers = triggers;
            s.converted = converted;
            s.sticks[0].add([sample.pad.lx, sample.pad.ly], converted[0]);
            s.sticks[1].add([sample.pad.rx, sample.pad.ry], converted[1]);
            s.ticks = session.ticks();
            s.tick_us = tick_us;
            if let Some(trick) = report.new_trick {
                match target(&trick) {
                    Some(i) => s.counts[i] += 1,
                    None => s.other += 1,
                }
                let line = format!("{:>6} {}", session.ticks(), display(&trick));
                println!("trick {line}");
                s.last_trick = Some(display(&trick));
                s.log.push_front(line);
                s.log.truncate(14);
            }
            if let Some(error) = report.error {
                println!("simulation error at tick {}: {error}", session.ticks());
                s.error = Some(error);
            }
            if s.reset {
                s.reset = false;
                s.counts = Default::default();
                s.other = 0;
                s.log.clear();
                s.sticks = Default::default();
                s.dropped = 0;
                s.pauses = 0;
                max_this_second = 0;
            }
            if s.reload {
                publish_career(&mut s, session);
                return;
            }
        }
        if due > 0 {
            let riding = crate::retail_audio::publish(session);
            crate::session_replay::record_riding(riding);
            // The park editor hides the skater: its sounds go too (NOT RETAIL YET: the whole game is muted as under the
            // pause menu, the park's ambience included; the editor's own sounds still play).
            if session.editor_open() && session.in_skate_park() {
                crate::retail_audio::silence();
            }
        }
        if second.elapsed() >= Duration::from_secs(1) {
            let mut s = shared.lock().unwrap();
            s.tick_us_max = max_this_second;
            s.animation_bytes = session.animation_bytes();
            s.state = session.state_name();
            s.animation = session.animation_name().unwrap_or("-").to_owned();
            s.speed = session.board().1;
            publish_career(&mut s, session);
            drop(s);
            crate::alloc::keep_reserve();
            let held = crate::alloc::large_blocks().0 + crate::alloc::small_blocks();
            if budgets.update(held, crate::world_replay::bytes(), session.animation_bytes()) {
                crate::world_replay::set_budget(budgets.replay);
                session.set_animation_budget(budgets.animation);
                if budget_logged.is_none_or(|at: Instant| at.elapsed() >= Duration::from_secs(10)) {
                    budget_logged = Some(Instant::now());
                    println!("MEMORY {:.1} MB held, largest free block {} MiB: replay budget {:.1} MB, animation budget {:.1} MB", held as f64 / 1e6, crate::alloc::largest_free_mib(), budgets.replay as f64 / 1e6, budgets.animation as f64 / 1e6);
                }
            }
            max_this_second = 0;
            second = Instant::now();
        } else if due > 0 {
            let mut s = shared.lock().unwrap();
            s.state = session.state_name();
            s.animation = session.animation_name().unwrap_or("-").to_owned();
            s.speed = session.board().1;
        }
        if let Some(error) = session.error() {
            let saved = save_recording(&recording, error, difficulty, map);
            let mut s = shared.lock().unwrap();
            s.error = Some(format!("reloading after tick {}: {}", session.ticks(), truncate(error, 40)));
            s.saved = saved;
            s.recovering = true;
            drop(s);
            crate::retail_audio::silence();
            return; // the sim thread reloads the session
        }
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        }
    }
}

/// The session's career stats totals, when they changed, for the main thread to save. After a new career the session
/// counts from the reset totals instead (its own old ones came back over them; owner, 24 Dec 2026).
fn publish_career(s: &mut Shared, session: &mut Session) {
    if std::mem::take(&mut s.career_restart) {
        session.start_career_stats(s.career.clone());
        return;
    }
    if let Some(stats) = session.changed_career_stats() {
        s.career.take_session(stats);
        s.career_changed = true;
    }
}

/// Queues one tick's HUD input. If the main thread has fallen behind, the oldest entry
/// is merged into the next one (its pulses are kept; the movie sees the newer values).
fn push_hud(s: &mut Shared, feed: skate_sim::live::HudFeed) {
    const LIMIT: usize = 8;
    if s.hud_feeds.len() >= LIMIT {
        if let Some(old) = s.hud_feeds.pop_front() {
            if let Some(next) = s.hud_feeds.front_mut() {
                next.new_trick |= old.new_trick;
                next.modified_trick |= old.modified_trick;
                next.close_tricks |= old.close_tricks;
            }
        }
    }
    s.hud_latest = feed.clone();
    s.hud_feeds.push_back(feed);
}

/// Appends a tick's pair to the ring, reusing the oldest entry's bone buffers.
pub(crate) fn publish(
    ring: &mut std::collections::VecDeque<Published>,
    due: Instant,
    period: Duration,
    previous: &Snapshot,
    current: &Snapshot,
    cars: &[skate_sim::CarPose],
    npcs: &[skate_sim::NpcPose],
    peds: &[skate_sim::PedPose],
    hand_props: &[skate_sim::HandPropPose],
) {
    let entry = if ring.len() >= RING {
        let mut e = ring.pop_front().unwrap();
        e.due = due;
        e.period = period;
        copy_snapshot(&mut e.previous, previous);
        copy_snapshot(&mut e.current, current);
        e.cars.clear();
        e.cars.extend_from_slice(cars);
        // The NPC poses into the entry's own buffers (no allocation once the ring is warm).
        e.npcs.truncate(npcs.len());
        for (i, n) in npcs.iter().enumerate() {
            match e.npcs.get_mut(i) {
                Some(d) => {
                    d.serial = n.serial;
                    d.alpha = n.alpha;
                    d.look = n.look;
                    copy_snapshot(&mut d.previous, &n.previous);
                    copy_snapshot(&mut d.current, &n.current);
                }
                None => e.npcs.push(n.clone()),
            }
        }
        copy_peds(&mut e.peds, peds);
        e.hand_props.clear();
        e.hand_props.extend_from_slice(hand_props);
        e
    } else {
        Published {
            due,
            period,
            previous: previous.clone(),
            current: current.clone(),
            cars: cars.to_vec(),
            npcs: npcs.to_vec(),
            peds: peds.to_vec(),
            hand_props: hand_props.to_vec(),
        }
    };
    ring.push_back(entry);
}

/// The ped poses into an existing list's buffers (no allocation once warm).
pub(crate) fn copy_peds(to: &mut Vec<skate_sim::PedPose>, from: &[skate_sim::PedPose]) {
    to.truncate(from.len());
    for (i, p) in from.iter().enumerate() {
        match to.get_mut(i) {
            Some(d) => {
                (d.serial, d.model, d.tint_a, d.tint_b, d.alpha, d.lod, d.hand) = (p.serial, p.model, p.tint_a, p.tint_b, p.alpha, p.lod, p.hand);
                (d.previous.0, d.previous.1) = (p.previous.0, p.previous.1);
                d.previous.2.clone_from(&p.previous.2);
                (d.current.0, d.current.1) = (p.current.0, p.current.1);
                d.current.2.clone_from(&p.current.2);
            }
            None => to.push(p.clone()),
        }
    }
}

pub(crate) fn copy_snapshot(to: &mut Snapshot, from: &Snapshot) {
    to.root = from.root;
    to.camera = from.camera;
    to.fov = from.fov;
    to.bones.clone_from(&from.bones);
}

/// Writes the session's inputs as a sim-oracle `.input` file; returns its path.
fn save_recording(recording: &[[i32; 7]], error: &str, difficulty: &str, map: &str) -> Option<String> {
    let _ = std::fs::create_dir_all(RECORDINGS);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = format!("{RECORDINGS}/lab-{stamp}.input");
    let mut text = format!(
        "# difficulty={difficulty}\n# map={map}\n# scenario=skate vita session, {} ticks\n# error={}\n",
        recording.len(),
        error.lines().next().unwrap_or("").chars().take(200).collect::<String>()
    );
    for r in recording {
        text += &format!("{} {} {} {} {} {} {}\n", r[0], r[1], r[2], r[3], r[4], r[5], r[6]);
    }
    match std::fs::write(&path, text) {
        Ok(()) => {
            println!("recording saved: {path} ({} ticks)", recording.len());
            Some(path)
        }
        Err(e) => {
            println!("recording not saved ({path}): {e}");
            None
        }
    }
}

pub(crate) fn draw(g: &mut Gfx, s: &Shared) {
    g.text(16.0, 10.0, 2.0, WHITE, "Stick calibration");
    // Sticks.
    let raw = s.sample.map(|x| x.pad).unwrap_or_default();
    for (i, (name, rawxy)) in [("LEFT", [raw.lx, raw.ly]), ("RIGHT", [raw.rx, raw.ry])].iter().enumerate() {
        let cx = 120.0 + i as f32 * 230.0;
        let cy = 140.0;
        let r = 90.0;
        g.circle([cx, cy], r, 1.5, GREY);
        g.circle([cx, cy], r * 0.95, 1.0, [0.6, 0.2, 0.2, 1.0]);
        g.circle([cx, cy], r * 0.25, 1.0, DIM);
        let stats = &s.sticks[i];
        for k in 0..SECTORS {
            let a0 = k as f32 / SECTORS as f32 * core::f32::consts::TAU;
            let a1 = (k + 1) as f32 / SECTORS as f32 * core::f32::consts::TAU;
            let m = stats.sector_max[k] * r;
            // Screen y is down; converted y is up.
            g.line([cx + m * a0.cos(), cy - m * a0.sin()], [cx + m * a1.cos(), cy - m * a1.sin()], 2.0, YELLOW);
        }
        let rx = (rawxy[0] as f32 - 128.0) / 128.0 * r;
        let ry = (rawxy[1] as f32 - 128.0) / 128.0 * r;
        g.rect(cx + rx - 3.0, cy + ry - 3.0, 6.0, 6.0, GREY);
        let c = s.converted[i];
        g.rect(cx + c[0] * r - 4.0, cy - c[1] * r - 4.0, 8.0, 8.0, GREEN);
        let weakest = stats.weakest();
        g.text(cx - 90.0, 240.0, 1.0, WHITE, &format!("{name} raw {:3} {:3}", rawxy[0], rawxy[1]));
        g.text(cx - 90.0, 252.0, 1.0, WHITE, &format!("conv {:+.2} {:+.2}", c[0], c[1]));
        g.text(cx - 90.0, 264.0, 1.0, GREY, &format!("x {:3}..{:3} y {:3}..{:3}", stats.raw_min[0], stats.raw_max[0], stats.raw_min[1], stats.raw_max[1]));
        let (label, colour) = if weakest.is_finite() && weakest >= 0.95 {
            ("OK", GREEN)
        } else {
            ("low", RED)
        };
        let weakest = if weakest.is_finite() { weakest } else { 0.0 };
        g.text(cx - 90.0, 276.0, 1.0, colour, &format!("min dir {weakest:.3} {label}"));
    }
    // Touch panels and the mapped buttons.
    let panel = |g: &mut Gfx, x: f32, y: f32, name: &str, area: Option<controls::Area>, touches: &[controls::Touch]| {
        let (w, h) = (192.0, 100.0);
        g.text(x, y - 12.0, 1.0, GREY, name);
        g.rect(x, y, w, h, [0.12, 0.13, 0.16, 1.0]);
        let band = controls::EDGE_DEAD_BAND;
        g.rect(x + w * band, y + h * band, w * (1.0 - 2.0 * band), h * (1.0 - 2.0 * band), [0.17, 0.19, 0.23, 1.0]);
        g.line([x + w * 0.5, y], [x + w * 0.5, y + h], 1.0, DIM);
        if let Some(a) = area {
            for t in touches {
                let u = (f32::from(t.x) - f32::from(a.min_x)) / (f32::from(a.max_x) - f32::from(a.min_x)).max(1.0);
                let v = (f32::from(t.y) - f32::from(a.min_y)) / (f32::from(a.max_y) - f32::from(a.min_y)).max(1.0);
                g.rect(x + u * w - 4.0, y + v * h - 4.0, 8.0, 8.0, CYAN);
            }
        }
    };
    let (front, rear) = s.sample.map_or((Vec::new(), Vec::new()), |x| (x.front().to_vec(), x.rear().to_vec()));
    panel(g, 20.0, 310.0, "front touch: L3 | R3", s.front_area, &front);
    panel(g, 240.0, 310.0, "rear touch: LB | RB", s.rear_area, &rear);
    let names = [
        (xbox::A, "A"), (xbox::B, "B"), (xbox::X, "X"), (xbox::Y, "Y"),
        (xbox::LEFT_SHOULDER, "LB"), (xbox::RIGHT_SHOULDER, "RB"),
        (xbox::LEFT_THUMB, "L3"), (xbox::RIGHT_THUMB, "R3"),
        (xbox::DPAD_UP, "Up"), (xbox::DPAD_DOWN, "Down"), (xbox::DPAD_LEFT, "Left"), (xbox::DPAD_RIGHT, "Right"),
        (xbox::START, "Start"), (xbox::BACK, "Back"),
    ];
    let mut held: Vec<&str> = names.iter().filter(|(bit, _)| s.buttons & bit != 0).map(|(_, n)| *n).collect();
    if s.triggers[0] != 0 {
        held.push("LT");
    }
    if s.triggers[1] != 0 {
        held.push("RT");
    }
    g.text(20.0, 424.0, 1.0, WHITE, &format!("sent: {}", held.join(" ")));
    g.text(20.0, 436.0, 1.0, GREY, &format!(
        "rear touch bumpers {}  d-pad bumpers {}",
        if s.settings.rear_touch_bumpers { "on" } else { "off" },
        if s.settings.dpad_bumpers { "on" } else { "off" }
    ));

    // Simulation and tricks.
    let x = 480.0;
    let status = if s.loading {
        (s.error.as_deref().unwrap_or("loading assets..."), YELLOW)
    } else if let Some(e) = &s.error {
        (e.as_str(), RED)
    } else {
        ("running", GREEN)
    };
    let mut y = 50.0;
    g.text(x, y, 1.0, status.1, &format!("sim: {}", truncate(status.0, 56)));
    y += 14.0;
    g.text(x, y, 1.0, WHITE, &format!("state {}  speed {:.1} m/s", s.state, s.speed));
    y += 12.0;
    g.text(x, y, 1.0, GREY, &format!("anim {}", truncate(&s.animation, 52)));
    y += 12.0;
    g.text(x, y, 1.0, GREY, &format!(
        "tick {}  {:.1} ms (max {:.1})  dropped {}  pauses {}  fpscr {:#x}",
        s.ticks, s.tick_us as f32 / 1000.0, s.tick_us_max as f32 / 1000.0, s.dropped, s.pauses, s.fpscr
    ));
    y += 24.0;
    g.text(x, y, 2.0, WHITE, "recognized");
    y += 22.0;
    for (i, name) in TARGETS.iter().enumerate() {
        let n = s.counts[i];
        let colour = if n >= 20 { GREEN } else { WHITE };
        g.text(x, y, 2.0, colour, &format!("{name:<12}{n:>3}"));
        y += 18.0;
    }
    g.text(x, y, 2.0, GREY, &format!("{:<12}{:>3}", "other", s.other));
    y += 26.0;
    for line in &s.log {
        g.text(x, y, 1.0, GREY, &truncate(line, 58));
        y += 11.0;
    }
    if let Some(path) = &s.saved {
        g.text(16.0, 506.0, 1.0, GREY, &format!("last failure recorded: {path}"));
    }
    g.text(16.0, 520.0, 1.0, DIM, "Turn each stick around its edge: every direction should reach OK.   Select+O reset   Start back");
}

pub(crate) fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
