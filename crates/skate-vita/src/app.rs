//! The game on the main thread (core 0): menus over the world, the 3D
//! view of the live simulation with the HUD, the pause menu and stick calibration, at
//! 60 fps.
//!
//! The simulation thread (`lab.rs`, core 1) owns the session: it loads the selected
//! world, steps it with the fixed-step accumulator while no menu is open, and publishes
//! each tick's presentation pair, score and sound cues. Interpolation: a
//! frame at time `t` shows virtual time `v = t - 1.5 periods` (display delay: the pair
//! it blends is complete as long as a tick takes at most 1.5 periods, 25 ms) with
//! skate-game's overstep blend `alpha = (v - due) / period`. If the simulation has not
//! published the next pair in time, the frame holds the last one at `alpha = 1` and
//! counts a hold.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use glam::{Mat4, Vec3};
use skate_sim::live::{self, Snapshot};
use vita_pack::skater::Skater;
use vita_platform::controls::sce;
use vita_platform::vita;
use vita_render::scene::{Frame, Scene};
use vita_render::ui::*;
use vita_render::{course, math};

use crate::hud::{self, Names};
use crate::lab::{self, Shared};
use crate::menu::{self, Menu, Row};
use crate::packs::WORLDS;
use crate::settings::Settings;
use crate::skin::{self, Binding};
use skate_ui::fe::menu_stage::Photo;

const SKATER_PACK: &str = "ux0:data/SKATEVITA/skater.pak";
/// Scripted builds (benchmark replay, soak) start in play and ignore Start.
const AUTOPLAY: bool = cfg!(any(feature = "replay", feature = "soak", feature = "stream-bench"));
const TRICK_NAMES: &str = "vfs:/assets/private/hud/trick-names.txt";
/// The APT texture holding the world behind the pause menu, and the paused frames drawn before it is captured. It is
/// made once at the start and refilled: after a while in a district no 2 MB block is left in vitaGL's pools, and the
/// menu then took 4 s to open over garbage (vitaGL waits a second per retry; device, 23 Dec).
const FROZEN_WORLD: &str = "frozen-world";
const FREEZE_AFTER_FRAMES: u32 = 4;
/// Frames without drawing it before it is refilled (vitaGL moves a texture a recent frame used to new memory).
const FROZEN_REST: u32 = 8;
/// The customisation rebuilds a held slider's skater at most this often.
const MORPH_REBUILD: Duration = Duration::from_millis(150);
/// The APT texture of the loading screen's background, and how long the loading screen waits at most.
const LOADING_BACKGROUND: &str = "loading-background";
/// Physically contiguous memory vitaGL leaves for the video decoder (the spike: 18 MiB held the 640x368 intro; its real
/// setup needs 20).
const MOVIE_PHYCONT: i32 = 20 * 1024 * 1024;
const LOADING_LIMIT: Duration = Duration::from_secs(180);
/// The Trick Guide's 3D demo (vita-bake `trickguide`): read from the card when the guide opens.
const TRICK_GUIDE_PACK: &str = "ux0:data/SKATEVITA/trickguide.pak";

/// Mounts `trickguide.pak` from the card (its `.idx`, written by vita-bake, lists the files); false without it.
fn mount_trick_guide() -> bool {
    let started = Instant::now();
    match crate::packs::mount_on_card(TRICK_GUIDE_PACK, crate::packs::ROOT) {
        Ok(n) => {
            println!("trickguide.pak: {n} files on the card in {:.0} ms", started.elapsed().as_secs_f32() * 1000.0);
            true
        }
        Err(e) => {
            println!("{TRICK_GUIDE_PACK}: {e}; the Trick Guide has no demo");
            false
        }
    }
}

/// The loading screen's background: the LiveArea picture (`static/sce_sys/pic0.png`, 960 x 544), as opaque RGBA
/// with the bottom row first.
fn loading_background() -> Result<Vec<u8>, String> {
    let mut decoder = png::Decoder::new(&include_bytes!("../../../static/sce_sys/pic0.png")[..]);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    if (w, h) != (math::WIDTH as usize, math::HEIGHT as usize) {
        return Err(format!("pic0.png is {w} x {h}, not the screen's size"));
    }
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => return Err(format!("pic0.png: unexpected colour type {other:?}")),
    };
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in (0..h).rev() {
        for px in buf[y * w * channels..(y + 1) * w * channels].chunks_exact(channels) {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    Ok(rgba)
}

/// The loading circle at the bottom right: a ring whose bright head turns once a second, its tail fading.
/// The whole screen black (under the retail loading screen), in the menus' stage space.
fn draw_black(apt: &mut vita_render::apt::Apt) {
    draw_fade(apt, 1.0);
}

/// The screen darkened by `alpha`.
fn draw_fade(apt: &mut vita_render::apt::Apt, alpha: f32) {
    use skate_ui::fe::apt_scene::{Draw, Fill, Vertex};
    let v = |x: f32, y: f32| Vertex { position: [x, y], uv: [0.0, 0.0] };
    let (x0, y0, x1, y1) = (-1280.0, -720.0, 2560.0, 1440.0);
    apt.draw(&[Draw { texture: String::new(), vertices: vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y0), v(x1, y1), v(x0, y1)], multiply: [0.0, 0.0, 0.0, alpha.clamp(0.0, 1.0)], add: [0.0; 4], fill: Fill::Solid }]);
}

fn draw_spinner(g: &mut Gfx, seconds: f32) {
    const SEGMENTS: usize = 24;
    let (centre, radius) = ([912.0, 496.0], 16.0);
    let head = seconds * core::f32::consts::TAU;
    for i in 0..SEGMENTS {
        let a = head - i as f32 / SEGMENTS as f32 * core::f32::consts::TAU;
        let b = a - core::f32::consts::TAU / SEGMENTS as f32;
        let fade = 1.0 - i as f32 / SEGMENTS as f32;
        g.line(
            [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()],
            [centre[0] + radius * b.cos(), centre[1] + radius * b.sin()],
            4.0,
            [1.0, 1.0, 1.0, 0.15 + 0.85 * fade * fade],
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    /// The loading screen at startup: the world and every UI loader, then straight into the game.
    Loading,
    Main,
    Pause,
    Playing,
    /// Sub-screens remember whether they were opened from the pause menu.
    Settings { paused: bool },
    Controls { paused: bool },
    Calibration { paused: bool },
    /// Replay of the recorded ticks; the simulation is held.
    Replay,
}

impl Screen {
    fn name(self) -> &'static str {
        match self {
            Screen::Loading => "loading",
            Screen::Main => "main menu",
            Screen::Pause => "pause menu",
            Screen::Playing => "playing",
            Screen::Settings { .. } => "settings",
            Screen::Controls { .. } => "controls",
            Screen::Calibration { .. } => "calibration",
            Screen::Replay => "replay",
        }
    }
    /// Where Back leads.
    fn parent(self) -> Screen {
        match self {
            Screen::Settings { paused } | Screen::Controls { paused } | Screen::Calibration { paused } => {
                if paused { Screen::Pause } else { Screen::Main }
            }
            Screen::Pause => Screen::Playing,
            Screen::Replay => Screen::Pause,
            other => other,
        }
    }
    /// The simulation steps on these screens.
    fn live(self) -> bool {
        matches!(self, Screen::Playing | Screen::Calibration { .. })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Skate,
    Resume,
    Respawn,
    Park,
    Difficulty,
    Physics,
    Traffic,
    AiSkaters,
    Pedestrians,
    Controls,
    Calibration,
    Settings,
    MainMenu,
    Quit,
    RearTouch,
    DpadBumpers,
    FrontTouch,
    Volume,
    DebugHud,
    Audio,
    PropSounds,
    Shadow,
    Camera,
    ManualMeter,
    TrickAnalyzer,
    MenuStyle,
    Replay,
    Back,
}

/// The Replay Editor choice of the plain pause menu (its row label reads it).
static REPLAY_CHOICE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Menu state kept across frames.
struct Menus {
    /// Cursor per menu: main, pause, settings.
    cursors: [usize; 3],
    /// The park selected in the menus (loaded on Skate / Park).
    world: usize,
    /// The Replay Editor choice of the plain pause menu, and a choice to open (0 the instant
    /// replay, k the k-th saved replay).
    replay: usize,
    replay_request: Option<usize>,
}

pub fn run() -> ! {
    let clocks = vita::set_clocks();
    println!("skate vita {}; clocks {clocks:?} MHz", env!("CARGO_PKG_VERSION"));
    // Before anything fragments the heap: the streamed districts' collision buffers.
    crate::alloc::tag_thread("main");
    crate::alloc::stage("boot");
    crate::alloc::in_window_area(|| skate_sim::collision_window::reserve_buffers(crate::packs::WINDOW_BUFFERS.0, crate::packs::WINDOW_BUFFERS.1));
    crate::alloc::SCRATCH.lock().unwrap().reserve_exact(crate::alloc::SCRATCH_BYTES);
    crate::session_replay::reserve();
    crate::alloc::stage("window buffers reserved");
    let mut settings = Settings::load();
    let mut world = usize::from(settings.world).min(WORLDS.len() - 1);
    // A saved world that is not available (a DLC map whose pack was taken off the card, or Hawaiian Dream, which is held back
    // until it is streamed) would load at start-up and end the game: University is the fallback.
    if !crate::packs::on_card(WORLDS[world]) {
        println!("the saved world {} is not available: University", WORLDS[world]);
        world = WORLDS.iter().position(|w| *w == "University").unwrap_or(0);
        settings.world = world as u8;
    }
    println!("settings: {settings:?}");
    let shared = Arc::new(Mutex::new(Shared::default()));
    {
        let mut s = shared.lock().unwrap();
        (s.world, s.world_loaded) = (world, world);
        #[cfg(feature = "stream-bench")]
        {
            s.world = crate::stream_bench::first_world();
        }
        s.difficulty = settings.difficulty;
        s.camera_high = settings.camera_high;
        s.solver_iterations = settings.solver_iterations();
        s.dropper_all = settings.dropper_all;
        s.dropper_free_camera = settings.dropper_free_camera;
        s.dropper_measure = settings.debug_hud;
        s.living = settings.living();
        s.settings = settings.controls;
        s.paused = !AUTOPLAY;
        s.career = crate::career_stats_file::load();
        s.progression = crate::progression::load();
        s.skaters = crate::skaters::load();
    }
    // The career (Phase 5 C5): before the simulation thread, so its resident blocks come early in the heap.
    let mut career = {
        let mut guard = shared.lock().unwrap();
        let s = &mut *guard;
        crate::career::load(&mut s.progression, &mut s.career)
    };
    let mut career_menus_ready = false;
    // The challenge HUD components (Phase 5 C6): loaded for the time a challenge asks for them.
    let mut challenge_hud = crate::challenge_hud::ChallengeHud::default();
    // The sign-up prompt, poster and the challenge screens' lifetime (Phase 5 C7).
    let mut challenge_host = crate::challenge_host::ChallengeHost::default();
    let mut career_saved = Instant::now();
    {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("sim".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || lab::sim_thread(&shared))
            .expect("spawn the simulation thread");
    }
    // The render thread above the collision-window builder (150) and the loaders: a window build no longer preempts a
    // frame. Threads spawned from here set their own priorities.
    // Pinned to core 0: unpinned at 140 it ran on the simulation's core (1) and starved it (30 to 80 ms a tick).
    let _ = vita_platform::vita::pin_current_thread(0);
    vita_platform::vita::set_current_thread_priority(140);
    // Physically contiguous memory is left free for the hardware video decoder (the camera previews, the intro movies);
    // vitaGL would take all of it (Phase 5 C11f: a movie's decoder needs 12 to 17 MiB, the game itself about 1).
    vita_render::init_leaving_phycont(MOVIE_PHYCONT);
    println!("KERNEL free user {} KiB after the renderer's start", vita_platform::vita::free_memory().0 >> 10);
    let mut gfx = Gfx::new();
    let mut apt = vita_render::apt::Apt::new();
    apt.add_texture(FROZEN_WORLD, math::WIDTH as u32, math::HEIGHT as u32, &vec![0; (math::WIDTH * math::HEIGHT * 4) as usize]);
    // The frozen world's picture is this pause's, and the frames since it was last drawn.
    let (mut frozen_ready, mut frozen_rest) = (false, FROZEN_REST);
    // The Vita's button icons for the retail screens' glyph slots (64 x 64 each).
    for icon in crate::button_icons::Icon::ALL {
        apt.add_texture(icon.key(), crate::button_icons::SIZE, crate::button_icons::SIZE, &crate::button_icons::pixels(icon));
    }
    let mut retail = crate::retail_hud::Hud::Idle;
    let mut marker: Option<crate::retail_hud::Marker> = None;
    let mut marker_tried = false;
    let mut meter: Option<crate::retail_hud::Meter> = None;
    // The HUD minimap (retail_hud::Minimap) and this frame's player, camera forward and called skaters for it.
    let mut minimap: Option<crate::retail_hud::Minimap> = None;
    let mut minimap_view: Option<(Vec3, Vec3)> = None;
    let mut called_positions: Vec<Vec3> = Vec::new();
    let mut gate_icons: Vec<skate_core::minimap::Icon> = Vec::new();
    // Frames since the minimap's icon list was built, and whether a challenge ran then.
    let (mut icons_age, mut icons_running) = (ICONS_REBUILD, false);
    let mut analyzer: Option<crate::retail_hud::Analyzer> = None;
    // R2: the retail front end on upstream's runtime, the main and pause menu (the plain menus without it).
    let mut fe_menus = crate::fe_menus::FeMenus::Idle;
    // The screen of the previous frame: entering the pause screen opens the front end.
    let mut fe_prev_screen = Screen::Main;
    // The world behind the pause menu, captured once it stands still (frames shown on the pause screen so far).
    let mut paused_frames = 0u32;
    // The pause screen asked for the front end before it was ready: it opens once it is.
    let mut fe_waiting = false;
    let mut fe_input: Option<vita::Input> = None;
    // Retail teleporters (ui.pak), and the game's buttons last frame (D-pad Up asks).
    let mut teleporters = crate::teleporters::Teleporters::default();
    let mut teleporters_loaded = false;
    // Their floating icons (teleporter_icons.rs): loaded with them, uploaded to the scene once; this frame's anchors and
    // icons.
    let mut teleporter_icons: Option<crate::teleporter_icons::Icons> = None;
    let (mut icon_anchors, mut icons, mut icon_instances) = (Vec::new(), Vec::new(), Vec::<vita_render::scene::IconInstance>::new());
    let mut icon_world: Option<usize> = None;
    // The zombie cheat's colour grade (colour_grade.rs), loaded the first time the cheat is on.
    let mut zombie_grade: Option<Option<vita_render::scene::Grade>> = None;
    let mut teleporter_buttons: u16 = 0;
    let started = Instant::now();
    let mut scene = Scene::new(&course::mesh(&live::course_surfaces()));
    let mut streamer = crate::district_stream::Streamer::default();
    // The scene draw's passes, logged every 10 s.
    let mut scene_log = Instant::now();
    #[cfg(feature = "stream-bench")]
    let mut bench = crate::stream_bench::Bench::default();
    // The skater: the created look when the customisation pack is there, else the stock mesh.
    let look = {
        let skaters = shared.lock().unwrap().skaters.clone();
        crate::cas_look::load(&skaters).map_err(|e| println!("CAC look not loaded: {e}; the stock skater is drawn")).ok()
    };
    // The customisation rebuilds the player with the same builder (its parts and textures stay read).
    let mut look_builder: Option<crate::cas_look::Builder> = None;
    let mut cac_data: Option<std::sync::Arc<skate_core::cac::CacData>> = None;
    // The customisation's preview: its set in the demo slot, its stand.
    let mut cac_set_loaded = false;
    let mut cac_set_tried: Option<()> = None;
    let mut cac_stage = crate::cac_preview::Stage::default();
    // A change of the skater waiting for its build, and when the last build was.
    // The skater record the customisation edits: 0 the player, 1 to 4 a teammate.
    let mut cac_slot = 0;
    // The preset list's photos drawn so far (dropped with the list).
    let mut preset_photos: Vec<u32> = Vec::new();
    let mut cac_pending: Option<(skate_core::skater_record::SkaterRecord, skate_core::cac::LookChange)> = None;
    let mut cac_built = Instant::now();
    let loaded = match look {
        Some((look, record, builder, npc_looks)) => {
            match builder.screen_data(&crate::cas_look::read) {
                Ok(data) => cac_data = Some(std::sync::Arc::new(data)),
                Err(e) => println!("CAC screen data not loaded: {e}; Back Alley Pete's stays shut"),
            }
            if let Some(sh) = builder.ambient() {
                scene.set_character_ambient(sh);
            }
            look_builder = Some(builder);
            scene.load_look(&look.skater, &look.uv1, &look.opacity, &look.lighting, &look.decals);
            scene.set_decal_rows(skate_core::cac::decal_rows_of(&record));
            // The NPC skaters' looks (the disc's saved characters), so they do not wear the player's.
            scene.load_npc_looks(&npc_looks);
            let mut s = shared.lock().unwrap();
            s.skater_profile = Some(crate::skaters::sim_profile(&record));
            s.skater_profile_new = true;
            s.player = Some(record);
            drop(s);
            Ok(look.skater)
        }
        None => std::fs::read(SKATER_PACK).map_err(|e| format!("{SKATER_PACK}: {e}")).and_then(|bytes| Skater::from_pack(&bytes)).inspect(|skater| scene.load_skater(skater)),
    };
    // `joints`: those of the model in the player's place (Free Play changes it); `own_joints`: the created skaters'.
    let (mut joints, pack_error) = match loaded {
        Ok(skater) => (Some(skater.joints), None),
        Err(e) => {
            println!("skater pack not loaded: {e}");
            (None, Some(e))
        }
    };
    let own_joints = joints.clone();
    let mut free_play = crate::free_play::FreePlay::default();
    // Every challenge open: `dev-start` scripts only.
    #[cfg_attr(not(feature = "dev-start"), allow(unused_mut))]
    let mut dev_all_open = false;
    crate::audio::FEED.lock().unwrap().params.volume = volume(&settings);
    // The soak proves the retail audio over every world, whatever the saved setting says.
    #[cfg(feature = "soak")]
    {
        settings.retail_audio = true;
    }
    crate::audio::start(settings.retail_audio);
    game_audio::set_prop_sounds(settings.prop_sounds);
    println!("renderer ready in {:.1} s", started.elapsed().as_secs_f32());
    crate::alloc::stage("renderer ready, audio started");

    let mut screen = if AUTOPLAY { Screen::Playing } else { Screen::Loading };
    // The loading screen's background, rows bottom first like a frame read back (`Apt::draw_screen`).
    match loading_background() {
        Ok(rgba) => apt.add_texture(LOADING_BACKGROUND, math::WIDTH as u32, math::HEIGHT as u32, &rgba),
        Err(e) => println!("loading screen background: {e}"),
    }
    let mut menus = Menus { cursors: [0; 3], world, replay: 0, replay_request: None };
    let mut buttons = menu::Buttons::default();
    let mut names: Option<Names> = None;
    let mut binding: Option<Binding> = None;
    // The simulation rig's bone names (the Trick Guide demo's clips are matched to them).
    let mut rig_names: Vec<String> = Vec::new();
    // The Trick Guide's 3D demo while its screen is open (its set in the scene's demo slot), its skin palette, and
    // whether trickguide.pak is mounted (None: not tried, Some(false): missing).
    let mut trick_demo: Option<crate::trick_demo::Demo> = None;
    // Phase 5 C11g: the lesson demos (nis.pak).
    let mut nis = crate::nis_host::Nis::default();
    // The career's scenes and trips between challenges.
    let mut shows = crate::career_shows::CareerShows::default();
    // Phase 5 C12: the soundtrack (music.pak).
    let mut soundtrack = crate::soundtrack::Soundtrack::default();
    // The player's own songs' names, and what the Music Player's list was last made of (None: make it).
    let mut own_songs: Vec<crate::soundtrack::OwnName> = Vec::new();
    let mut music_listed: Option<Vec<u32>> = None;
    let mut demo_palette: Vec<Mat4> = Vec::new();
    let mut demo_pack: Option<bool> = None;
    let mut binding_error: Option<String> = None;
    let (mut a, mut b) = (empty_snapshot(), empty_snapshot());
    let mut palette = Vec::new();
    // The props streamed in and their templates in the props render.
    let mut prop_poses: Vec<skate_sim::live::PropPose> = Vec::new();
    let mut prop_instances: Vec<vita_render::scene::PropInstance> = Vec::new();
    let mut prop_templates: std::collections::HashMap<(u32, u32), u16> = std::collections::HashMap::new();
    let mut props_logged = true;
    // The Object Dropper: the park's pieces' spans (by piece id), the catalogue renders loaded, this frame's items
    // and hidden spans, the last frame from the sim thread.
    let mut piece_spans: std::collections::HashMap<u32, Vec<[u32; 3]>> = std::collections::HashMap::new();
    let mut catalog_draws = crate::dropper::CatalogDraws::default();
    let mut marker_instances: Vec<vita_render::scene::MarkerInstance> = Vec::new();
    // A race's gate ribbons (Phase 5 C9d) and a lesson's markers: the loaded rows, and this frame's placements.
    let (mut gate_ribbons, mut gate_tried) = (None::<crate::teleporter_icons::GateRibbons>, false);
    let mut gate_keys = std::collections::BTreeSet::<String>::new();
    let mut first_world_icon = 0;
    const WORLD_ICON_RANGE: f32 = 30.0;
    // What the scene's one marker set holds: (the dropper's shapes, the gate rows' group when they are in).
    let mut marker_set: (bool, Option<Option<String>>) = (false, None);
    let mut gate_instances: Vec<vita_render::scene::MarkerInstance> = Vec::new();
    // The tutorial hull whose shapes the loaded rows hold.
    let mut gate_group = None::<String>;
    let mut gate_placements: Vec<(String, Option<String>, [[f32; 4]; 4], [f32; 3])> = Vec::new();
    // The play camera the placed teleporters' markers fade from.
    let mut marker_camera = Mat4::IDENTITY;
    // Save Park: the name typed last (retail keeps the park's name, `+0x3A`: the keyboard opens with it).
    let mut park_name = String::new();
    // ... and its picture (`parks::picture` of the frame the pause menu froze).
    let mut park_picture: Option<Vec<u8>> = None;
    // My Parks: the saved parks the browser shows (its indices) and the one waiting for the load question's Yes.
    let mut my_parks: Vec<crate::parks::Entry> = Vec::new();
    let mut park_to_load: Option<usize> = None;
    // New Park: Park Setup's lots, and the template waiting for the dirty question's Yes.
    let mut park_lots: Vec<crate::parks::Lot> = Vec::new();
    let mut template_to_load: Option<crate::parks::Template> = None;
    // My Parks: the park waiting for the delete question's Yes. The save wheel: park writes running, and the wheel kept
    // up at least until then (a write that fast would only flash it).
    let mut park_to_delete: Option<usize> = None;
    let park_writes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut save_tag_until: Option<Instant> = None;
    // A park is being written (last frame's): the pad reads neutral for the game and the menus while the wheel spins.
    let mut saving = false;
    let (mut catalog_instances, mut hidden_spans) = (Vec::new(), Vec::new());
    let mut dropper_frame: Option<skate_sim::object_dropper::world::DropperFrame> = None;
    // The traffic cars of the shown tick and what the scene draws.
    let mut car_poses: Vec<skate_sim::CarPose> = Vec::new();
    let mut car_instances: Vec<vita_render::scene::CarInstance> = Vec::new();
    // The NPC skaters of the shown tick and their palettes.
    // A challenge's camera on an NPC (the 1-Up's pro) and its black overlay.
    let mut staging: (Option<u32>, f32) = (None, 0.0);
    // A photo challenge's photo NIS (photo_nis.rs): played from the recorder, held for the shot picker.
    let mut photo_nis: Option<crate::photo_nis::PhotoNis> = None;
    // A highlight clip waiting for the full white, and the white: rising (true) or clearing, seconds into it.
    let mut reel_pending: Option<crate::photo_nis::PhotoNis> = None;
    let mut reel_white: Option<(bool, f32)> = None;
    let mut bloom_heard = 0.0f32;
    // A sequence photo's copies of the skater: palette and place, one per point the clip went past.
    let mut photo_copies: Vec<(Vec<Mat4>, Vec3)> = Vec::new();
    // Its challenge and page, the picker opened, a capture wanted at the next world draw, the composed page and the
    // finish waiting for a store.
    let mut photo_page: Option<(String, Option<skate_data::career_rows::PhotoPage>)> = None;
    let mut photo_picker_opened = false;
    let mut photo_capture: Option<PhotoCapture> = None;
    // Frames left with the menus hidden before the capture reads the screen (0: none asked).
    let mut photo_clean: u8 = 0;
    let mut photo_composed: Option<skate_core::challenges::photo_effects::Rgba> = None;
    let mut photo_finish: Option<skate_core::challenges::photo_select::FinishMode> = None;
    // The page's texts: the team's logo row, the team name and the skater's (the profile's).
    let mut photo_texts: (Option<String>, String, String) = (None, String::new(), String::new());
    // The career photo billboards applied for (world, photos stored): set again on a new district or a new photo.
    let mut billboards_for: Option<(usize, u32)> = None;
    let mut photos_stored: u32 = 0;
    let mut world_now: usize = 0;
    let mut follow = crate::npc_camera::Follow::default();
    let mut npc_poses: Vec<skate_sim::NpcPose> = Vec::new();
    // The called skaters' trails (called_trails.rs): their NPC serials as of the last tick, the trails to draw and the
    // seconds of play this frame.
    let mut called_trails = crate::called_trails::CalledTrails::default();
    // A world load was showing last frame (the retail loading screen starts on a load's first frame only).
    let mut was_loading = false;
    let (mut called_serials, mut trail_instances, mut trail_dt) = (Vec::<u32>::new(), Vec::<vita_render::scene::TrailInstance>::new(), 0.0);
    // The trails' actors: the called skaters and a follow the leader's leader (the leader gets no minimap icon).
    let mut trail_serials = Vec::<u32>::new();
    let mut npc_palettes: Vec<(Vec<Mat4>, f32, Vec3, Option<u8>)> = Vec::new();
    // The peds of the shown tick, each model's binding to the ped rig, their palettes.
    let mut ped_poses: Vec<skate_sim::PedPose> = Vec::new();
    let mut ped_bindings: Vec<Option<skin::PedBinding>> = Vec::new();
    let mut ped_palettes: Vec<Vec<Mat4>> = Vec::new();
    // The released hand props of the shown tick, the rig's hand bone, this frame's prop frames.
    let mut hand_poses: Vec<skate_sim::HandPropPose> = Vec::new();
    let mut hand_bone: Option<usize> = None;
    let mut hand_frames: Vec<(u16, Mat4, f32)> = Vec::new();
    let mut playback: Option<crate::session_replay::Playback> = None;
    let mut replay_note = String::new();
    let mut replay_glyphs: Vec<(String, [f32; 4])> = Vec::new();
    let mut help_open = false;
    // The retail replay screen on the menu stage (FE 12 / FE 13) takes the replay (else P1's own screens), and the
    // help's page turns asked since the replay opened.
    let mut retail_replay = false;
    // The Create pack's look of the replay clip on screen (a colour matrix for the grade; None: none).
    let mut replay_look: Option<[[f32; 4]; 3]> = None;
    let mut help_turns: u32 = 0;
    // The Finished menu is up as the menu stage's popup (it takes the pad; the replay gets none).
    let mut finish_popup = false;
    // Phase 5 C11b: a career graph's Yes / No question is up (the game waits for the answer).
    let mut career_asking = false;
    // Phase 5 C11f: a new career's boot flow (welcome, team name, logo...) runs over the held, black game.
    let mut boot_flow = crate::boot_flow::BootFlow::default();
    let mut camera_preview = crate::camera_preview::CameraPreview::default();
    let mut boot_movie = crate::boot_movie::BootMovie::default();
    // The replay camera's last accepted position (retail's constraint state), and the seek count it belongs to.
    let mut camera_guard: Option<(glam::Vec3, u64, Option<crate::replay_camera::Kind>)> = None;
    let mut replay_origin = Screen::Playing;
    let mut pending_replay: Option<(String, usize)> = None;
    let mut replay_input: Option<vita::Input> = None;
    let mut replay_prev: u16 = u16::MAX;
    let mut replay_finish: Option<usize> = None;
    let mut replay_band: Option<(f32, f32, bool)> = None;
    let mut replay_zones: Vec<(f32, f32, crate::replay_camera::Kind, bool)> = Vec::new();
    let mut photo_note: Option<(String, Instant)> = None;
    let mut replay_markers: (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
    let mut stats = Stats::default();
    let mut line_peak = 0.0f32;
    let mut quit = false;
    let mut last_frame = Instant::now();
    // The world whose textures are still uploading: (world, since, upload time so far).
    let mut uploading: Option<(usize, Instant, Duration)> = None;
    while !quit {
        vita::keep_awake();
        let frame_start = Instant::now();
        streamer.poll_stop(&mut scene);
        if frame_start - last_frame > Duration::from_millis(250) {
            println!("SUSPEND main thread: {} ms gap on the {} screen", (frame_start - last_frame).as_millis(), screen.name());
        }
        let prev_frame = last_frame;
        last_frame = frame_start;
        // The career stats, written outside the shared lock (the simulation keeps running).
        if career_saved.elapsed() >= Duration::from_secs(crate::career_stats_file::SAVE_SECONDS) {
            career_saved = frame_start;
            let (changed, progression, skaters) = {
                let mut s = shared.lock().unwrap();
                (
                    std::mem::take(&mut s.career_changed).then(|| s.career.clone()),
                    std::mem::take(&mut s.progression_changed).then(|| s.progression.clone()),
                    std::mem::take(&mut s.skaters_changed).then(|| s.skaters.clone()),
                )
            };
            if let Some(stats) = changed {
                crate::career_stats_file::save(&stats);
            }
            if let Some(p) = progression {
                crate::progression::save(&p);
            }
            if let Some(c) = career.as_mut() {
                let brand = shared.lock().unwrap().progression.brand;
                c.save(&brand);
            }
            if let Some(list) = skaters {
                crate::skaters::save(&list);
            }
        }
        // The career: the simulation thread's results, queued graphs, the menus' facts and profile page.
        if let Some(c) = career.as_mut() {
            let mut guard = shared.lock().unwrap();
            let s = &mut *guard;
            #[cfg(feature = "dev-start")]
            for command in std::mem::take(&mut s.career_commands) {
                if command == "open" {
                    dev_all_open = true;
                    println!("CAREER dev-start: all challenges open");
                    continue;
                }
                let mut w = skate_ui::career_host::World { unlocks: &mut s.progression.unlocks, brand: &mut s.progression.brand, stats: &mut s.career };
                crate::career::run_command(c, &mut w, &command);
                s.progression_changed = true;
                s.career_changed = true;
            }
            c.free_play = free_play.on;
            let loading = fe_menus.challenge_screens_loading();
            let mut no_rewards = skate_ui::career_host::RewardScreens::default();
            let rewards = fe_menus.rewards().unwrap_or(&mut no_rewards);
            if c.step(s, dev_all_open, rewards, loading) {
                s.progression_changed = true;
                s.career_changed = true;
            }
            let ready = matches!(fe_menus, crate::fe_menus::FeMenus::Ready(_));
            c.publish(&mut fe_menus, &s.progression.unlocks, &s.progression.brand, settings.cac_unlock_all, ready && !career_menus_ready);
            career_menus_ready = ready;
            c.sync_map(&mut fe_menus, dev_all_open, s.challenge_running.is_some());
            c.sync_teammates(&mut fe_menus, &s.progression.player_name);
        }
        #[cfg(feature = "dev-start")]
        {
            let commands = std::mem::take(&mut shared.lock().unwrap().screen_commands);
            for command in commands {
                crate::dev_start::screens(&command, &mut fe_menus, &mut apt);
            }
            crate::dev_start::watch_screens(&mut fe_menus, &mut apt);
        }
        let pad = vita::pad();
        let pressed = buttons.pressed(pad.buttons);
        let frame_dt = (frame_start - prev_frame).as_secs_f32().min(0.1);
        // The district streamer's time this frame (uploads and drops), and when the world's drawing started, its
        // scene draw started and ended, for the RENDER line's split of the main thread's frame.
        let mut stream_us = 0u64;
        let mut world_at: Option<Instant> = None;
        let mut draw_at: Option<(Instant, Instant)> = None;
        // The streaming benchmark's camera (None: the game's).
        #[cfg(feature = "stream-bench")]
        let bench_camera;
        #[cfg(not(feature = "stream-bench"))]
        let bench_camera: Option<Mat4> = None;
        let mut view: Option<f32> = None;
        let mut photo_request = false;
        let marker_view;
        let oob_static;
        let in_skate_park;
        let photographer_armed;
        let manual_view;
        let score_view;
        let boot_note;
        let loading_view;
        let hud_note;
        let pending_park;
        let pending_props;
        let pending_cars;
        let pending_peds;
        let pending_hand_props;
        let info;
        {
            let mut s = shared.lock().unwrap();
            if s.quit {
                break;
            }
            pending_park = s.park_render.take();
            // No trails in a replay (its NPCs are the recording's); they stand still while paused.
            called_serials.clear();
            trail_serials.clear();
            staging = (None, 0.0);
            if screen != Screen::Replay {
                called_serials.extend_from_slice(&s.called_serials);
                staging = s.staging;
                world_now = s.world_loaded;
                // The reel over (played out, skipped, or its run gone): the game's own view; a clearing white goes on.
                if std::mem::take(&mut s.reel_over) || s.loading || s.reload {
                    if photo_picker_opened && photo_nis.is_some() {
                        fe_menus.close_photo_picker();
                    }
                    if photo_nis.take().is_some_and(|n| n.clip) {
                        crate::retail_audio::set_replaying(false);
                    }
                    (reel_pending, photo_page, photo_composed, photo_capture, photo_finish) = (None, None, None, None, None);
                    reel_white = reel_white.filter(|(rising, _)| !rising);
                }
                if let Some(reel) = s.photo_reel.take_if(|r| r.clip) {
                    let period = f64::from(crate::session_replay::RECORDER.lock().unwrap().period);
                    let read = |p: &str| skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(p)).map_err(|e| format!("{p}: {e}"));
                    photo_picker_opened = false;
                    match crate::photo_nis::PhotoNis::load(&reel, period, &read) {
                        Ok(nis) => (reel_pending, reel_white) = (Some(nis), Some((true, 0.0))),
                        Err(e) => {
                            println!("REEL clip not shown: {e}");
                            s.photo_reel_shown = true;
                        }
                    }
                }
                if let Some(reel) = s.photo_reel.take() {
                    photo_page = Some((reel.challenge.clone(), reel.page.clone()));
                    // NOT RETAIL YET: the challenge's skater byte (0AF3: 0 the profile, n teammate n) is not exported; the profile's name.
                    photo_texts = (career.as_ref().and_then(|c| c.host.team_logo()), s.progression.team_name.clone(), s.progression.player_name.clone());
                    (photo_picker_opened, photo_capture, photo_composed, photo_finish, photo_clean) = (false, None, None, None, 0);
                    let period = f64::from(crate::session_replay::RECORDER.lock().unwrap().period);
                    let read = |p: &str| skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(p)).map_err(|e| format!("{p}: {e}"));
                    match crate::photo_nis::PhotoNis::load(&reel, period, &read) {
                        Ok(nis) => {
                            println!("PHOTO NIS {} {} shots", nis.scene, nis.shots.len());
                            photo_nis = Some(nis);
                        }
                        // Not shown: the run goes on as before (the shot taken at once).
                        Err(e) => {
                            println!("PHOTO NIS not shown: {e}");
                            s.photo_reel_shown = true;
                        }
                    }
                }
                // The shot picker (FrontEnd.OpenPhotoSelection) over the held photo NIS; without its movie the shot is taken
                // as it is.
                if s.photo_picker && !photo_picker_opened {
                    photo_picker_opened = true;
                    let shots = photo_nis.as_ref().map_or(0, |n| n.shots.len() as u32).max(1);
                    let kind = photo_page.as_ref().and_then(|(_, p)| p.as_ref()).and_then(|p| p.kind);
                    if !fe_menus.open_photo_picker(shots, kind) {
                        println!("PHOTO picker not in the set: the shot is taken as it is");
                        photo_finish = Some(skate_core::challenges::photo_select::FinishMode::Normal);
                    }
                }
                for out in fe_menus.take_photo_outs() {
                    use skate_core::challenges::photo_select::Out;
                    match out {
                        Out::Select(n) => {
                            if let Some(nis) = photo_nis.as_mut() {
                                nis.show_shot(n);
                            }
                        }
                        // A new take after Edit: the page again from the shot as it is now.
                        Out::OpenMagazinePromo => (photo_capture, photo_composed, photo_clean) = (Some(PhotoCapture::Magazine), None, 0),
                        Out::Store if photo_composed.is_some() => photo_capture = Some(PhotoCapture::Store),
                        Out::Store => photo_capture = Some(PhotoCapture::Store),
                        Out::Finish(mode) => photo_finish = Some(mode),
                        // The edits colour the held shot (the world's grade), so the photo read back carries them.
                        Out::Brightness(v) => photo_nis.iter_mut().for_each(|n| n.edits[0] = v),
                        Out::Contrast(v) => photo_nis.iter_mut().for_each(|n| n.edits[1] = v),
                        Out::Saturation(v) => photo_nis.iter_mut().for_each(|n| n.edits[2] = v),
                        Out::Reset => photo_nis.iter_mut().for_each(|n| (n.edits, n.avatar, n.lens, n.dof) = ([0.0; 3], [0.0; 2], 0.0, 0.0)),
                        Out::DepthOfField(v) => photo_nis.iter_mut().for_each(|n| n.dof = v),
                        other => println!("PHOTO {other:?}"),
                    }
                }
                // The finish once a store has its picture: the picker closes and the run goes on.
                if let Some(mode) = photo_finish.filter(|_| photo_capture.is_none()) {
                    photo_finish = None;
                    println!("PHOTO finished {mode:?}");
                    s.photo_taken = Some(mode);
                    fe_menus.close_photo_picker();
                    apt.remove_texture_key(&photo_key(skate_ui::fe::photo_host::MAGAZINE_PHOTO_ASSET));
                    (photo_nis, photo_page, photo_composed) = (None, None, None);
                }
                trail_serials.extend_from_slice(&s.called_serials);
                trail_serials.extend_from_slice(&s.follow_serials);
            }
            trail_dt = if screen == Screen::Playing && !s.paused { frame_dt } else { 0.0 };
            pending_props = s.props_render.take();
            pending_cars = s.cars_render.take();
            pending_peds = s.peds_render.take();
            pending_hand_props = s.hand_props_render.take();
            prop_poses.clear();
            prop_poses.extend_from_slice(&s.props);
            if let Some(pieces) = s.park_pieces.take() {
                piece_spans = pieces.into_iter().map(|p| (p.id, p.spans)).collect();
            }
            dropper_frame.clone_from(&s.dropper);
            // The UI loaders run one after another, and only once the first park has loaded:
            // they allocate heavily and slow each other and the park load many times over
            // when they overlap (device log: the park load took 45 s instead of 8 s). The
            // trick display, the marker overlay, the replay screens, then the retail front end (`fe_menus`, the main
            // and pause menu; the plain menus stand in when it is missing).
            if crate::packs::MOUNTED.load(std::sync::atomic::Ordering::Relaxed) && s.bone_names.is_some() && !s.loading {
                retail.start();
                // The marker overlay needs ui.pak too (mounted by now).
                if !marker_tried && !retail.booting() && crate::packs::UI.load(std::sync::atomic::Ordering::Relaxed) {
                    marker_tried = true;
                    match crate::retail_hud::Marker::load(&mut apt) {
                        Ok(m) => marker = Some(m),
                        Err(e) => println!("session marker overlay off: {e}"),
                    }
                    if crate::retail_hud::screen_present(crate::retail_hud::Meter::FILE) {
                        match crate::retail_hud::Meter::load(&mut apt) {
                            Ok(m) => meter = Some(m),
                            Err(e) => println!("manual meter off: {e}"),
                        }
                    }
                    if crate::retail_hud::screen_present(crate::retail_hud::Minimap::FILE) {
                        match crate::retail_hud::Minimap::load(&mut apt) {
                            Ok(m) => minimap = Some(m),
                            Err(e) => println!("minimap off: {e}"),
                        }
                    }
                    if crate::retail_hud::screen_present(crate::retail_hud::Analyzer::FILE) {
                        match crate::retail_hud::Analyzer::load(&mut apt) {
                            Ok(a) => analyzer = Some(a),
                            Err(e) => println!("trick analyzer off: {e}"),
                        }
                    }
                }
            }
            if names.is_none() && s.bone_names.is_some() {
                // sim.pak is mounted once the first session has loaded.
                let loaded = Names::parse(&skate_data::vfs::read_to_string(std::path::Path::new(TRICK_NAMES)).unwrap_or_default());
                println!("trick names: {}", loaded.len());
                names = Some(loaded);
            }
            if binding.is_none() && binding_error.is_none() {
                if let (Some(joints), Some(bone_names)) = (&joints, &s.bone_names) {
                    match Binding::new(joints, bone_names) {
                        Ok(bound) => {
                            println!("skater bound: {} joints to the stock rig", bound.len());
                            binding = Some(bound);
                            rig_names = bone_names.clone();
                        }
                        Err(e) => {
                            println!("skater binding failed: {e}");
                            binding_error = Some(e);
                        }
                    }
                }
            }

            // Soak: the pause menu for 3 s of every 2 minutes.
            #[cfg(feature = "soak")]
            {
                screen = match (crate::soak::pause_now(started.elapsed()), screen) {
                    (true, Screen::Playing) => Screen::Pause,
                    (false, Screen::Pause) => Screen::Playing,
                    (_, other) => other,
                };
                let recorded = crate::session_replay::RECORDER.lock().unwrap().len() > 1;
                screen = match (crate::soak::replay_now(started.elapsed()), screen) {
                    (true, Screen::Playing) if recorded => Screen::Replay,
                    (false, Screen::Replay) => Screen::Playing,
                    (_, other) => other,
                };
            }
            // Playing from the main menu waits until the UI loaders are done.
            let boot = retail.booting() || (!marker_tried && crate::packs::UI.load(std::sync::atomic::Ordering::Relaxed));
            let screen_before = screen;
            // While the R2 front end is open it takes the pad (below); Triangle alone in the pause menu opens it.
            let fe_screen = |screen: Screen| matches!(screen, Screen::Main | Screen::Pause);
            let fe_shown = fe_screen(screen) && fe_menus.shown();
            s.dropper_screen_loaded = fe_menus.object_dropper_loaded();
            let mut changed = if fe_shown || boot_flow.covers() { false } else { handle_input(&mut screen, &mut menus, &mut settings, &mut s, pad.buttons, pressed, &mut quit, boot, fe_menus.fade_alpha()) };
            // Entering the pause screen (from playing, the controls page, the replay...) opens the front end, which
            // waits with a note while it loads; the plain menus style keeps the plain pause menu.
            if fe_screen(screen) && fe_prev_screen != screen && settings.retail_menus && !AUTOPLAY {
                fe_waiting = fe_menus.loading() || fe_menus.ready();
            }
            fe_prev_screen = screen;
            // Leaving the menus (or the front end failing) cancels the wait.
            fe_waiting &= fe_screen(screen) && (fe_menus.loading() || fe_menus.ready());
            if fe_waiting && fe_menus.ready() {
                fe_waiting = false;
                fe_menus.set_menu_facts(vec![(crate::vita_menus::CHALLENGE_RUNNING.to_owned(), f64::from(u8::from(s.challenge_running.is_some())))]);
                fe_menus.open(&settings, &crate::session_replay::choices(), screen == Screen::Main, s.in_skate_park, free_play.on);
                fe_menus.sync_playable(&s.progression.unlocks, settings.cac_unlock_all);
            }
            if fe_screen(screen) && fe_menus.shown() && !settings.retail_menus {
                fe_menus.close_now();
            }
            if fe_screen(screen) && fe_menus.shown() {
                let paused = screen == Screen::Pause;
                let input = fe_input.get_or_insert_with(vita::Input::new);
                let sample = input.poll();
                let mut mapping = settings.controls;
                (mapping.rear_touch_bumpers, mapping.front_touch_thumbs, mapping.dpad_bumpers) = (true, true, false);
                let values = if saving { [0.0; 24] } else { skate_core::input::xbox::convert(&input.xbox(&sample, &mapping), 0) };
                let update = fe_menus.update(&values, frame_dt, &mut settings, &s.called_skaters);
                changed |= update.settings_changed;
                s.skater_calls.extend(update.skater_calls);
                // Free Play's pick (message 0x89): the menus close, the skater changes under the fade.
                if let Some(skater) = update.set_player {
                    println!("FREE PLAY pick {skater:?}");
                    free_play.start(skater, true);
                }
                let list_changed = update.settings_changed || !update.unlocks.is_empty();
                // The customisation's skater changed: built at once (clean materials, as retail's shop), the screen's keys
                // wait for it; a held slider's weights are built at most every `MORPH_REBUILD` (a build takes about
                // 50 ms). Leaving, the skater is built again as in the game.
                if let Some((record, change)) = fe_menus.cac_look() {
                    cac_pending = Some((record, change));
                }
                let due = match &cac_pending {
                    Some((_, skate_core::cac::LookChange::Morphs)) => cac_built.elapsed() >= MORPH_REBUILD,
                    Some(_) => true,
                    None => false,
                };
                let rebuild = if due { cac_pending.take().map(|(record, _)| (record, false)) } else { None };
                // Leaving a teammate's: the player's own skater is built again.
                let rebuild = rebuild.or_else(|| update.cac.clone().map(|r| (if cac_slot == 0 { r } else { s.player.clone().unwrap_or(r) }, true)));
                if update.cac.is_some() {
                    cac_pending = None;
                }
                // The tattoos move with the placement page without a rebuild: two rows a slot.
                if let Some(rows) = fe_menus.cac_decal_rows() {
                    scene.set_decal_rows(rows);
                }
                if let (Some((record, in_game)), Some(builder)) = (rebuild, look_builder.as_mut()) {
                    cac_built = Instant::now();
                    let started = Instant::now();
                    match builder.assemble(&crate::cas_look::read, &record, in_game) {
                        Ok(look) => {
                            scene.load_look(&look.skater, &look.uv1, &look.opacity, &look.lighting, &look.decals);
                            scene.set_decal_rows(skate_core::cac::decal_rows_of(&record));
                            println!("CAC look rebuilt: {} vertices in {} ms", look.skater.vertex_count(), started.elapsed().as_millis());
                        }
                        Err(e) => println!("CAC look not rebuilt: {e}"),
                    }
                    fe_menus.cac_look_done();
                }
                if let Some(record) = update.cac {
                    // Closing the customisation clears the clothing unlocks' new marks (82603358, kinds 5 and 6).
                    s.progression.unlocks.clear_new(skate_core::unlocks::UnlockKind::ClothingUnlock);
                    s.progression.unlocks.clear_new(skate_core::unlocks::UnlockKind::ClothingSponsor);
                    s.progression_changed = true;
                    if cac_slot == 0 {
                        s.skater_profile = Some(crate::skaters::sim_profile(&record));
                        s.skater_profile_new = true;
                        s.player = Some(record.clone());
                    }
                    s.skaters[cac_slot] = Some(record);
                    fe_menus.photo_forget(Photo::Teammate(cac_slot));
                    s.skaters_changed = true;
                    cac_slot = 0;
                }
                // The team screen's asks: Edit Skater opens the customisation over it, the names open the keyboard.
                for effect in update.team {
                    use skate_core::team::Effect;
                    match effect {
                        Effect::EditSkater(member) => {
                            // The debug unlock-all is retail's unlock-all byte (+0x24, not saved).
                            s.progression.unlocks.unlock_all = settings.cac_unlock_all;
                            let slot = if member < s.skaters.len() { member } else { 0 };
                            let record = slot_record(&s, slot);
                            let cash = s.progression.brand.cash;
                            let screen = record.clone().map(|r| skate_core::cac::Cac::open(r, &s.progression.unlocks, cac_data.clone()));
                            if !screen.is_some_and(|screen| fe_menus.open_cac(screen, cash)) {
                                println!("customisation not available");
                            } else {
                                cac_slot = slot;
                                if let Some(r) = record.filter(|_| slot != 0) {
                                    show_look(&mut scene, &mut look_builder, &r, false);
                                }
                            }
                        }
                        Effect::RenameTeam => fe_menus.ask_text(crate::fe_menus::TEAM_NAME, "ID_TEAM_MANAGEMENT_ENTER_NEW_TEAM_NAME", &s.progression.team_name, skate_core::team::NAME_LENGTH),
                        Effect::RenameMember(m) => {
                            let current = career.as_ref().and_then(|c| c.host.team_members(&s.progression.player_name).get(m).cloned()).unwrap_or_else(|| s.progression.player_name.clone());
                            fe_menus.ask_text(&format!("{}{m}", crate::fe_menus::MEMBER_NAME), "ID_TEAM_MANAGEMENT_ENTER_NEW_TEAMMATE_NAME", &current, skate_core::team::NAME_LENGTH)
                        }
                        Effect::Import(_) => println!("team screen: Import Skater is not ported"),
                        Effect::SetLogo(key) => {
                            if let Some(c) = career.as_mut() {
                                c.host.set_team_logo(&key);
                            }
                        }
                        Effect::EmptyTeamName => {}
                    }
                }
                s.objects_reset |= update.objects_reset;
                for (kind, name) in update.unlocks {
                    let granted = s.progression.unlocks.grant(kind, &name);
                    println!("UNLOCK {} {name}: {}", kind.name(), if granted { "granted" } else { "already had" });
                    s.progression_changed |= granted;
                }
                // An unlock code or the unlock-all setting changes who Free Play lists.
                if list_changed {
                    fe_menus.sync_playable(&s.progression.unlocks, settings.cac_unlock_all);
                }
                // Extras codes' challenge grants: retail activates them in the career (progression manager vt+0x14).
                for challenge in update.challenges {
                    s.career_messages.push(skate_ui::career_host::CareerMessage::Activate { challenge });
                }
                let mut left = false;
                for choice in update.choices {
                    use crate::vita_menus::Choice;
                    left = true;
                    match choice {
                        Choice::Skate => {
                            fe_menus.close();
                            changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                        }
                        Choice::Respawn => {
                            s.respawn = true;
                            fe_menus.close();
                            screen = Screen::Playing;
                        }
                        Choice::World(w) => {
                            menus.world = w.min(WORLDS.len() - 1);
                            fe_menus.close();
                            changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                        }
                        Choice::MainMenu => {
                            fe_menus.close_now();
                            screen = Screen::Main;
                        }
                        Choice::Quit => quit = true,
                        Choice::Controls => {
                            fe_menus.close_now();
                            screen = Screen::Controls { paused };
                        }
                        Choice::Calibration => {
                            fe_menus.close_now();
                            screen = Screen::Calibration { paused };
                        }
                        Choice::Replay(k) => {
                            fe_menus.close_now();
                            menus.replay_request = Some(k);
                        }
                        // Save Park: the keyboard for the name, over the menu (retail flow message 0x78).
                        Choice::RestartChallenge | Choice::QuitChallenge => {
                            let quit_it = matches!(choice, Choice::QuitChallenge);
                            println!("CHALLENGE {} from the pause menu", if quit_it { "quit" } else { "restart" });
                            s.challenge_request = Some(if quit_it { crate::challenge_flow::Request::Abandon } else { crate::challenge_flow::Request::Restart });
                            left = true;
                            fe_menus.close();
                            changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                        }
                        Choice::ResumeCareer => {
                            println!("FREE PLAY over: the career resumes");
                            free_play.start(skate_core::spawn_skater::Skater::Own, false);
                            fe_menus.close();
                            changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                        }
                        Choice::NewCareer => {
                            fe_menus.ask_new_career();
                            left = false;
                        }
                        Choice::SavePark => {
                            fe_menus.ask_park_name(&park_name);
                            left = false;
                        }
                        // My Parks: retail's browser with the saved parks and their pictures.
                        Choice::MyParks => {
                            my_parks = crate::parks::list();
                            let items = park_items(&mut apt, &my_parks);
                            println!("my parks: {} saved", my_parks.len());
                            if !fe_menus.open_parks(items) {
                                println!("my parks: no browser movie in this install");
                            }
                            left = false;
                        }
                        // Park Setup comes with step S5.
                        // New Park: retail's Park Setup (lot and template); the Vita's lots are all open.
                        // My Career Team: the team screen on the career team (the player alone until teammates join).
                        Choice::Team => {
                            let members = career.as_ref().map_or_else(|| vec![s.progression.player_name.clone()], |c| c.host.team_members(&s.progression.player_name));
                            let logo = career.as_ref().and_then(|c| c.host.team_logo());
                            let team = skate_core::team::Team::open(s.progression.team_name.clone(), members).with_logos(Vec::new(), logo);
                            if !fe_menus.open_team(team) {
                                // Without the team movie: the customisation directly (the 3 Nov stand-in).
                                println!("team screen not available; the customisation opens directly");
                                // The debug unlock-all is retail's unlock-all byte (+0x24, not saved).
                            s.progression.unlocks.unlock_all = settings.cac_unlock_all;
                            let screen = s.player.clone().map(|record| skate_core::cac::Cac::open(record, &s.progression.unlocks, cac_data.clone()));
                                let cash = s.progression.brand.cash;
                                if !screen.is_some_and(|screen| fe_menus.open_cac(screen, cash)) {
                                    println!("customisation not available");
                                }
                            }
                            left = false;
                        }
                        Choice::NewPark => {
                            park_lots = crate::parks::lots();
                            let lots = park_lots
                                .iter()
                                .map(|l| skate_ui::fe::park_setup_host::ParkSetupLot {
                                    name: l.name.clone(),
                                    unlocked: true,
                                    templates: l.templates.iter().map(|t| (t.name.clone(), t.thumb.clone())).collect(),
                                })
                                .collect();
                            println!("new park: {} lots", park_lots.len());
                            if !fe_menus.open_park_setup(lots) {
                                println!("new park: no Park Setup movie in this install");
                            }
                            left = false;
                        }
                        Choice::TrickAnalyzer | Choice::ManualMeter => {
                            if choice == Choice::TrickAnalyzer {
                                settings.trick_analyzer = !settings.trick_analyzer;
                            } else {
                                settings.manual_meter = !settings.manual_meter;
                            }
                            fe_menus.set_facts(&settings);
                            changed = true;
                            left = false;
                        }
                    }
                }
                // Save Park's name typed: a taken one asks to overwrite (Yes saves over it, No types again), a new one saves.
                for (callback, text) in update.texts {
                    if callback == crate::fe_menus::TEAM_NAME {
                        s.progression.team_name = text.chars().take(skate_core::team::NAME_LENGTH).collect();
                        s.progression_changed = true;
                        if let Some(c) = career.as_mut() {
                            c.set_team_name(&s.progression.team_name);
                        }
                        fe_menus.team_named(None, &text);
                        continue;
                    }
                    if let Some(member) = callback.strip_prefix(crate::fe_menus::MEMBER_NAME).and_then(|m| m.parse::<usize>().ok()) {
                        if member == 0 {
                            s.progression.player_name = text.chars().take(skate_core::team::NAME_LENGTH).collect();
                            s.progression_changed = true;
                        } else if let Some(c) = career.as_mut() {
                            c.host.set_teammate_name(member, &text);
                        }
                        fe_menus.team_named(Some(member), &text);
                        continue;
                    }
                    if callback == crate::fe_menus::PARK_NAME {
                        if crate::parks::exists(&text) {
                            fe_menus.ask_park_overwrite();
                        } else {
                            s.park_save = Some(text.clone());
                        }
                        park_name = text;
                    }
                }
                // My Parks: a park selected loads (asking first over unsaved edits, retail 8262A570); one deleted goes.
                for event in update.browser {
                    use skate_ui::fe::browser_host::BrowserEvent;
                    match event {
                        BrowserEvent::Select(i) if s.park_unsaved && s.in_skate_park => {
                            park_to_load = Some(i);
                            fe_menus.ask_park_load();
                        }
                        BrowserEvent::Select(i) => {
                            if let Some(e) = my_parks.get(i).cloned() {
                                left |= load_park(&e, &mut s, &mut menus, &mut screen, &mut settings, &mut fe_menus, &mut changed);
                            }
                        }
                        // Retail asks first (82523BC0).
                        BrowserEvent::Delete(i) => {
                            park_to_delete = Some(i);
                            fe_menus.ask_park_delete();
                        }
                    }
                }
                // New Park: a template taken lays it on its lot (asking first over unsaved edits, retail 825D2588).
                for c in update.park_setup {
                    let Some(t) = park_lots.get(c.lot).and_then(|l| l.templates.get(c.template)).cloned() else { continue };
                    if s.park_unsaved && s.in_skate_park {
                        template_to_load = Some(t);
                        fe_menus.ask_park_dirty();
                    } else {
                        left |= load_template(&t, &mut s, &mut menus, &mut screen, &mut settings, &mut fe_menus, &mut changed);
                    }
                }
                for (callback, choice) in update.answers {
                    // F4: Yes on the New Career warning clears the career; the boot flow runs again over the game.
                    if callback == crate::fe_menus::NEW_CAREER {
                        if choice == 1 {
                            if let Some(c) = career.as_mut() {
                                println!("CAREER new career from the menu");
                                c.new_career(&mut s);
                                (0..s.skaters.len()).for_each(|slot| fe_menus.photo_forget(Photo::Teammate(slot)));
                                // The teammates' looks go, the player's skater is the stock one again (a fresh profile's).
                                s.skaters[1..].fill(None);
                                s.skaters_changed = true;
                                match crate::cas_look::default_record() {
                                    Ok(record) => {
                                        s.skater_profile = Some(crate::skaters::sim_profile(&record));
                                        s.skater_profile_new = true;
                                        // As a Free Play skater the change back below loads the look.
                                        if free_play.is_shown(&skate_core::spawn_skater::Skater::Own) {
                                            show_look(&mut scene, &mut look_builder, &record, true);
                                        }
                                        s.skaters[0] = Some(record.clone());
                                        s.player = Some(record);
                                    }
                                    Err(e) => println!("CAREER new career: no stock skater ({e}); the skater stays"),
                                }
                                if free_play.on {
                                    free_play.start(skate_core::spawn_skater::Skater::Own, false);
                                }
                                fe_menus.sync_playable(&s.progression.unlocks, settings.cac_unlock_all);
                                // The career photos, and the ads back on the billboards that showed them.
                                match crate::photo_nis::forget_career_photos(std::path::Path::new(CAREER_PHOTOS)) {
                                    Ok(n) => println!("CAREER new career: {n} career photos removed"),
                                    Err(e) => println!("CAREER new career: career photos not removed: {e}"),
                                }
                                photos_stored += 1;
                                // Written on the next frame: a game closed right after the reset must not keep the old career.
                                career_saved = career_saved.checked_sub(Duration::from_secs(crate::career_stats_file::SAVE_SECONDS)).unwrap_or(career_saved);
                                boot_flow.restart();
                                left = true;
                                fe_menus.close();
                                changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                            }
                        }
                        continue;
                    }
                    if callback == crate::fe_menus::PARK_DELETE {
                        if let Some(e) = park_to_delete.take().filter(|_| choice == 1).and_then(|i| my_parks.get(i).cloned()) {
                            match crate::parks::delete(&e.name) {
                                Ok(()) => println!("park deleted: {}", e.name),
                                Err(err) => println!("park delete: {err}"),
                            }
                            save_tag_until = Some(Instant::now() + SAVE_TAG_AT_LEAST);
                            my_parks = crate::parks::list();
                            let items = park_items(&mut apt, &my_parks);
                            fe_menus.set_parks(items);
                        }
                    }
                    if callback == crate::fe_menus::PARK_DIRTY {
                        if let Some(t) = template_to_load.take().filter(|_| choice == 1) {
                            left |= load_template(&t, &mut s, &mut menus, &mut screen, &mut settings, &mut fe_menus, &mut changed);
                        }
                    }
                    if callback == crate::fe_menus::PARK_LOAD {
                        if let Some(e) = park_to_load.take().filter(|_| choice == 0).and_then(|i| my_parks.get(i).cloned()) {
                            left |= load_park(&e, &mut s, &mut menus, &mut screen, &mut settings, &mut fe_menus, &mut changed);
                        }
                    }
                    if callback == crate::fe_menus::PARK_OVERWRITE {
                        if choice == 0 {
                            s.park_save = Some(park_name.clone());
                        } else {
                            fe_menus.ask_park_name(&park_name);
                        }
                    }
                }
                // Phase 5 C11: a Challenge Map Sign Up: to the challenge's sign-up spot on foot (another world loads
                // first), then the challenge starts there; the anywhere types start in place.
                // Sign Up (true) and Teleport (false, Phase 5 CM4: only the travel) of the Challenge Map's two options.
                let picks: Vec<(String, Option<(String, [[f32; 4]; 4])>, bool)> = update.sign_ups.into_iter().map(|(i, s)| (i, s, true))
                    .chain(update.challenge_teleports.into_iter().map(|(i, s)| (i, s, false))).collect();
                for (id, spot, sign_up) in picks {
                    // An own the lot: its next activity (retail's lot list is not built yet); a finished lot only travels there.
                    let (id, spot) = match career.as_ref().filter(|_| sign_up).and_then(|c| c.next_activity(&id)) {
                        Some(activity) => {
                            let spot = fe_menus.sign_up_spot(&activity).or(spot);
                            (activity, spot)
                        }
                        None => (id, spot),
                    };
                    let world = match &spot {
                        Some((map, _)) => WORLDS.iter().position(|w| w.eq_ignore_ascii_case(map)),
                        None => Some(s.world_loaded),
                    };
                    let Some(w) = world else {
                        println!("challenge map: {id}: its world is not on the Vita");
                        continue;
                    };
                    left = true;
                    fe_menus.close();
                    // An own the lot only takes the player to its spot: there is nothing to start (its activities have their own).
                    if sign_up && !career.as_ref().is_some_and(|c| c.is_lot(&id)) {
                        s.challenge_map_sign_up = Some(id);
                    }
                    if let Some((_, matrix)) = spot {
                        s.teleport = Some(matrix);
                        s.teleport_on_foot = true;
                    }
                    menus.world = w;
                    changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                }
                // A Challenge Map location: here, or once its world has loaded (the sim thread waits for the load). A
                // skate.park's location starts the skater at the park's spawner instead (its locator is the empty park's
                // ground, inside the layout's pieces; owner's retail check).
                for (key, map, matrix) in update.teleports {
                    // A skate.Park row is a layout: taken on the map it is on, the layout changes (the map need not
                    // load, and the skater only going back to the spawner kept the park as it was). Over unsaved edits
                    // it asks first, as New Park does. A Fullpark is what a freshly loaded park already is.
                    if let Some(row) = SKATE_PARKS.contains(&map.as_str()).then(|| crate::parks::stock_row(&key, &map)).flatten() {
                        if s.park_unsaved && s.in_skate_park {
                            template_to_load = Some(row);
                            fe_menus.ask_park_dirty();
                            continue;
                        }
                        if WORLDS[s.world_loaded] == map || !key.ends_with("_full") {
                            left |= load_template(&row, &mut s, &mut menus, &mut screen, &mut settings, &mut fe_menus, &mut changed);
                            continue;
                        }
                    }
                    left = true;
                    fe_menus.close();
                    match WORLDS.iter().position(|w| *w == map) {
                        Some(w) => {
                            if SKATE_PARKS.contains(&map.as_str()) {
                                s.respawn = w == s.world_loaded;
                            } else {
                                s.teleport = Some(matrix);
                                s.teleport_on_foot = false;
                            }
                            // A location picked over a sign-up still waiting: the sign-up is dropped.
                            s.challenge_map_sign_up = None;
                            menus.world = w;
                            changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                        }
                        None => println!("challenge map: no world {map} on the Vita"),
                    }
                }
                if !update.open && !left {
                    menus.world = s.world_loaded;
                    screen = Screen::Playing;
                }
                fe_prev_screen = screen;
            }
            // Save Park: the park's bytes from the simulation, written off this thread (a card write would stall the
            // frame), whether the menu is still open or not.
            if let Some((name, bytes)) = s.park_saved.take() {
                let map = WORLDS[s.world_loaded].to_owned();
                match bytes {
                    Some(bytes) => {
                        let picture = park_picture.clone();
                        let writes = std::sync::Arc::clone(&park_writes);
                        writes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        save_tag_until = Some(Instant::now() + SAVE_TAG_AT_LEAST);
                        std::thread::spawn(move || {
                            match crate::parks::save(&name, &bytes, &map, picture.as_deref()) {
                                Ok(e) => println!("park saved: {} as {} ({} bytes, {map})", e.name, e.file, bytes.len()),
                                Err(e) => println!("park save failed: {e}"),
                            }
                            writes.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                        });
                    }
                    None => println!("park save: not in a skate.park"),
                }
            }
            // The save wheel while a park is written or deleted (owner, on retail: it shows until done).
            let writing = park_writes.load(std::sync::atomic::Ordering::SeqCst) > 0;
            if save_tag_until.is_some_and(|t| Instant::now() >= t) {
                save_tag_until = None;
            }
            saving = writing || save_tag_until.is_some();
            fe_menus.set_saving(saving);
            // Free Play: the pick or Resume Career under its fade, and the skater the open list shows.
            let picked = free_play.step(frame_dt);
            // The mini skaters and hoverboard codes end with Free Play (8278E270).
            if !free_play.on {
                settings.body_cheats = Default::default();
            }
            let picker = fe_menus.free_play_picker();
            let wanted = picked.clone().or_else(|| free_play.preview(picker.is_some(), picker.as_ref().and_then(Option::as_ref), frame_dt));
            if let Some(skater) = wanted {
                let slot = crate::free_play::teammate(&skater);
                let record = match &skater {
                    skate_core::spawn_skater::Skater::Own => s.player.clone(),
                    _ => slot.and_then(|n| s.skaters.get(n).cloned().flatten().or_else(|| crate::cas_look::preset_record(n as u32 % 10).ok())),
                };
                let started = Instant::now();
                let worn = if free_play.is_shown(&skater) {
                    Ok(())
                } else if let Some(record) = &record {
                    show_look(&mut scene, &mut look_builder, record, true);
                    joints.clone_from(&own_joints);
                    Ok(())
                } else if let skate_core::spawn_skater::Skater::Character(key) = &skater {
                    crate::cas_look::read(&crate::free_play::model(key)).and_then(|b| Skater::from_pack(&b)).map(|model| {
                        scene.load_skater(&model);
                        joints = Some(model.joints);
                    })
                } else {
                    Err("no record of the player".to_owned())
                };
                match worn {
                    Ok(()) => println!("FREE PLAY {skater:?} {} in {} ms", if picked.is_some() { "rides" } else { "shown" }, started.elapsed().as_millis()),
                    Err(e) => println!("FREE PLAY {skater:?} not loaded: {e}"),
                }
                // Bound again: a roster model has its own joints.
                if let (Some(joints), false) = (&joints, rig_names.is_empty()) {
                    match Binding::new(joints, &rig_names) {
                        Ok(bound) => binding = Some(bound),
                        Err(e) => println!("FREE PLAY {skater:?} not bound: {e}"),
                    }
                }
                if picked.is_some() {
                    let profile = match (&record, &skater) {
                        (Some(record), _) => Some(crate::skaters::sim_profile(record)),
                        (None, skate_core::spawn_skater::Skater::Character(key)) => {
                            Some(skate_sim::character_profile(key, &fe_menus.character_record(key).unwrap_or_else(|| key.clone())))
                        }
                        _ => None,
                    };
                    if profile.is_some() {
                        s.skater_profile = profile;
                        s.skater_profile_new = true;
                    }
                    icons_age = ICONS_REBUILD;
                }
                free_play.shown(skater);
            }
            s.input_frozen = saving || free_play.changing();
            // Retail teleporters (teleporters.rs): inside a volume the action overlay prompts, D-pad Up (not with LB, the
            // session marker's) asks to confirm, Yes moves the skater (here, or once its world has loaded).
            if !teleporters_loaded && crate::packs::UI.load(std::sync::atomic::Ordering::Relaxed) {
                teleporters_loaded = true;
                let read = |p: &str| skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(p)).map_err(|e| e.to_string());
                teleporters = crate::teleporters::Teleporters::load(&read);
                teleporter_icons = teleporters.icon_key().and_then(|key| crate::teleporter_icons::Icons::load(&read, key));
                if let Some(i) = &teleporter_icons {
                    let texture = |(w, h, rgba): &(u32, u32, Vec<u8>)| vita_pack::texture::Texture {
                        width: *w as u16,
                        height: *h as u16,
                        format: vita_pack::texture::Format::Rgba8,
                        mips: vec![rgba.clone()],
                    };
                    scene.load_icons(&i.vertices, &i.indices, &texture(&i.front), &texture(&i.background));
                }
            }
            {
                let input = fe_input.get_or_insert_with(vita::Input::new);
                let sample = input.poll();
                let x = input.xbox(&sample, &settings.controls);
                let values = if saving { [0.0; 24] } else { skate_core::input::xbox::convert(&x, 0) };
                use vita_platform::controls::xbox;
                let up = x.buttons & !teleporter_buttons & xbox::DPAD_UP != 0 && x.buttons & xbox::LEFT_SHOULDER == 0;
                teleporter_buttons = x.buttons;
                let playing = screen == Screen::Playing && !AUTOPLAY;
                let world = (playing && !s.loading && !s.reload).then(|| WORLDS[s.world_loaded]);
                icon_world = (!s.loading && !s.reload).then_some(s.world_loaded);
                teleporters.set_park(WORLDS[s.world_loaded], &s.park_teleporters);
                if let Some(e) = s.frames.back() {
                    teleporters.track(world, e.current.root.translation.to_array());
                }
                if !playing && teleporters.asking() {
                    teleporters.cancel();
                }
                // Not over a challenge card (device 28 Nov: "Back to the top" showed over the end panel and the cards).
                let card_up = fe_menus.rewards().is_some_and(|r| r.open.is_some())
                    || fe_menus.end_dialog().is_some_and(|d| d.open)
                    || fe_menus.poster().is_some_and(|p| p.poster.is_some())
                    || shows.busy();
                // Nor while a challenge runs: retail's teleporters are career challenges themselves (tele_sksc_01,
                // tele_school_to_world), so none is offered during another one (owner 28 Nov: "Back to the top" in lessons).
                let tele_prompt = teleporters.prompt().filter(|_| playing && !card_up && s.challenge_running.is_none()).map(str::to_owned);
                let tele_busy = tele_prompt.is_some() || teleporters.asking();
                let asked = playing && up && fe_menus.has_signup();
                let popup = (asked && s.challenge_running.is_none()).then(|| teleporters.ask()).flatten();
                // A spot's sign-up prompt when no teleporter owns the press (the overlay state follows the prompt).
                s.imperial = settings.imperial;
                // Phase 5 C11f: the boot flow (it holds the first challenge and the challenge screens until it is over).
                if let Some(c) = career.as_mut() {
                    c.boot_holds = !boot_flow.settled();
                }
                // Not while the HUD movie builds: its builder thread and the challenge screens' loader (both 4 MiB stacks) together
                // exhaust the physical memory partition (device, 27 Nov).
                let world_in = playing && !s.loading && !s.reload && !retail.booting() && !retail.building();
                changed |= boot_flow.step(career.as_mut(), &mut fe_menus, &mut settings, &mut s, world_in);
                // FE 68: the preset picked goes into its slot (0 the player, 1 to 4 the teammates) and is saved; the player's
                // look is built again.
                if let Some((slot, id)) = fe_menus.import_skater().and_then(|i| i.applied.take()) {
                    match crate::cas_look::preset_record(id) {
                        Ok(record) if slot < s.skaters.len() => {
                            println!("CAREER preset SavedRecipe{id} on slot {slot}");
                            if slot == 0 {
                                show_look(&mut scene, &mut look_builder, &record, true);
                                s.skater_profile = Some(crate::skaters::sim_profile(&record));
                                s.skater_profile_new = true;
                                s.player = Some(record.clone());
                            }
                            s.skaters[slot] = Some(record);
                            s.skaters_changed = true;
                            fe_menus.photo_forget(Photo::Teammate(slot));
                        }
                        Ok(_) => println!("CAREER preset {id}: no slot {slot}"),
                        Err(e) => println!("CAREER preset {id} not read: {e}"),
                    }
                }
                // The teammate card: its name keyboard (82650398 names the teammate) and its Create row (8264FC70: the
                // customisation on that teammate's slot, the card back when it closes).
                if let Some(teammate) = fe_menus.rewards().filter(|r| r.ask_name).map(|r| {
                    r.ask_name = false;
                    r.teammate
                }) {
                    if !fe_menus.ask_boot_text(TEAMMATE_NAME, "ID_TEAM_MANAGEMENT_ENTER_NEW_TEAMMATE_NAME", "", skate_core::team::NAME_LENGTH) {
                        println!("CAREER teammate {teammate}: no keyboard, the name stays");
                        if let Some(r) = fe_menus.rewards() {
                            r.name_answer = Some(true);
                        }
                    }
                }
                if let Some(answer) = fe_menus.take_boot_text_for(TEAMMATE_NAME) {
                    let ok = answer.is_some();
                    let name = answer.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
                    if let Some(r) = fe_menus.rewards() {
                        r.name_answer = Some(ok);
                        if let (Some(name), Some(c)) = (name, career.as_mut()) {
                            println!("CAREER teammate {} named {name:?}", r.teammate);
                            c.host.set_teammate_name(r.teammate, &name);
                            s.career_changed = true;
                        }
                    }
                }
                if let Some(slot) = fe_menus.rewards().and_then(|r| r.create.take()).filter(|slot| *slot < s.skaters.len()) {
                    s.progression.unlocks.unlock_all = settings.cac_unlock_all;
                    let cash = s.progression.brand.cash;
                    let record = slot_record(&s, slot);
                    let opened = record.clone()
                        .map(|r| skate_core::cac::Cac::open(r, &s.progression.unlocks, cac_data.clone()))
                        .is_some_and(|c| fe_menus.open_cac_alone(c, cash));
                    println!("CAREER teammate {slot}: customisation {}", if opened { "open" } else { "not available" });
                    if opened {
                        cac_slot = slot;
                        if let Some(r) = record {
                            show_look(&mut scene, &mut look_builder, &r, false);
                        }
                        screen = Screen::Pause;
                        fe_prev_screen = Screen::Pause;
                    }
                }
                // The teammate card's and the preset list's photos (82650170: a slot without a look shows a preset).
                if cac_slot == 0 && fe_menus.cac_preview().is_none() {
                    // All the wanted ones in one go (the team screen's cards), the player's look put back once.
                    let mut drawn = false;
                    while let Some(photo) = fe_menus.photo_wanted() {
                        let record = match photo {
                            Photo::Teammate(0) => s.player.clone(),
                            Photo::Teammate(n) => s.skaters.get(n).cloned().flatten().or_else(|| crate::cas_look::preset_record(n as u32 % 10).ok()),
                            Photo::Preset(id) => crate::cas_look::preset_record(id).ok(),
                        };
                        let started = Instant::now();
                        if let (Some(record), Some(data), Some(binding)) = (record, cac_data.as_ref(), binding.as_mut()) {
                            take_photo(&mut apt, &mut scene, &mut look_builder, binding, &rig_names, data, &record, &photo.name());
                            drawn = true;
                            println!("CAREER photo {} in {} ms", photo.name(), started.elapsed().as_millis());
                        }
                        // Taken even when it could not be drawn (the screen shows none).
                        fe_menus.photo_taken(photo);
                        if let Photo::Preset(id) = photo {
                            preset_photos.push(id);
                        }
                    }
                    if let Some(player) = s.player.as_ref().filter(|_| drawn) {
                        show_look(&mut scene, &mut look_builder, player, true);
                    }
                }
                if !preset_photos.is_empty() && !fe_menus.import_skater_alive() {
                    for id in preset_photos.drain(..) {
                        apt.remove_texture_key(&photo_key(&Photo::Preset(id).name()));
                        fe_menus.photo_forget(Photo::Preset(id));
                    }
                }
                camera_preview.frame(&mut apt, &mut fe_menus);
                // The flow's movies (intro, Coach Frank): played full screen over the held game, skippable as retail.
                // Only once the camera previews have let the decoder go (they leave a frame after their page).
                if let Some(key) = camera_preview.idle().then(|| boot_flow.take_movie_request()).flatten() {
                    if !boot_movie.start(&key) {
                        boot_flow.movie_done();
                    }
                }
                if boot_movie.frame(x.buttons, &mut fe_menus) {
                    boot_flow.movie_done();
                }
                // FE 67's Customize: the customisation on its own, on the pause screen (its preview, look rebuilds and save
                // run as from the team screen); the menus close by themselves when it is left, and play resumes.
                if boot_flow.take_customizer_request() {
                    s.progression.unlocks.unlock_all = settings.cac_unlock_all;
                    let cash = s.progression.brand.cash;
                    let opened = s.player.clone()
                        .map(|record| skate_core::cac::Cac::open(record, &s.progression.unlocks, cac_data.clone()))
                        .is_some_and(|c| fe_menus.open_cac_alone(c, cash));
                    if opened {
                        screen = Screen::Pause;
                        // Not an entry into the pause screen (that would open the pause menu under it).
                        fe_prev_screen = Screen::Pause;
                    }
                    boot_flow.customizer_opened(opened);
                }
                // Coach Frank's answer: the start, as a Challenge Map location (a teleport, or a world load first).
                if let Some((map, matrix)) = boot_flow.take_travel() {
                    match WORLDS.iter().position(|w| *w == map) {
                        Some(w) => {
                            s.teleport = Some(matrix);
                            s.teleport_on_foot = false;
                            menus.world = w;
                            changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                        }
                        None => println!("BOOT_FLOW: no world {map} on the Vita"),
                    }
                }
                s.input_frozen |= boot_flow.covers() || fe_menus.boot_keyboard_open();
                let sign_up = challenge_host.frame(&mut fe_menus, &mut apt, &mut s, career.as_ref(), playing && !shows.busy(), asked, tele_busy, frame_dt);
                s.input_frozen |= sign_up.modal;
                // A starting challenge holds the player until its HUD (objective, Coach Frank's box) is up: retail starts
                // it behind its loading screen (OpenLoadingScreen .. CloseLoadingScreen once running); ours answered the
                // HUD at once for tutorials and FTL and the player rode off before the tips showed (owner, 28 Nov).
                // Owner, 1 Dec: not for races, contests, follow the leader, films, photos, Hall of Meat and 1-Ups (the wait only
                // cost time there): they start as the sim starts them.
                let holds = s.challenge_running.as_ref().is_some_and(|id| {
                    s.challenge_listings.iter().find(|l| &l.id == id).is_none_or(|l| l.tutorial || !l.hosted())
                });
                s.input_frozen |= holds && !s.challenge_hud_ready;
                // Phase 5 C11g: a lesson's demo (the sim holds the world meanwhile).
                let nis_live = playing && !s.loading && !s.reload && !fe_menus.loading_screen();
                if let Some(c) = career.as_mut() {
                    use crate::career_shows::{Now, Step};
                    let now = Now {
                        ready: nis_live && !card_up && !sign_up.modal && !career_asking && !boot_flow.covers() && !s.input_frozen
                            && s.challenge_running.is_none() && s.challenge_request.is_none() && s.challenge_map_sign_up.is_none() && s.teleport.is_none()
                            && photo_nis.is_none() && reel_pending.is_none() && !s.photo_picker && !free_play.on && !free_play.changing(),
                        loading: s.loading || s.reload || fe_menus.loading_screen(),
                        showing: s.nis_career && nis.showing(),
                        scene_over: s.nis_career && s.nis_done,
                        arrived: s.teleport.is_none() && streamer.settled(),
                    };
                    match shows.frame(c.host.next_show(), now, frame_dt) {
                        Step::Nothing => {}
                        Step::Play(name) => {
                            println!("CAREER scene {name}");
                            if name.starts_with("billboard") {
                                billboards_for = None; // it shows the photo just taken
                            }
                            s.nis_serial = s.nis_serial.wrapping_add(1);
                            // Without the pack it is over at once.
                            (s.nis, s.nis_career, s.nis_done) = (Some(name), true, !s.nis_available);
                            (s.nis_failed, s.nis_outro, s.nis_cast) = (false, None, None);
                        }
                        Step::Go { locator, district } => match graph_exit(c, &teleporters, &locator, &district) {
                            Some((w, matrix)) => {
                                s.teleport = Some(matrix);
                                s.teleport_on_foot = false;
                                s.park_template = (district == PROGRESSION_PARK).then_some(district);
                                menus.world = w;
                                changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                            }
                            None => println!("CAREER trip to {locator} in {district}: no place known, passed over"),
                        },
                        Step::Done => {
                            (s.nis, s.nis_career, s.nis_done, s.nis_failed) = (None, false, false, false);
                            let sh = &mut *s;
                            let mut w = skate_ui::career_host::World { unlocks: &mut sh.progression.unlocks, brand: &mut sh.progression.brand, stats: &mut sh.career };
                            c.host.show_done(&mut w);
                            crate::career::print_log(&mut c.host);
                            sh.progression_changed = true;
                            sh.career_changed = true;
                        }
                    }
                }
                s.input_frozen |= shows.busy();
                nis.frame(&mut scene, &mut s, &rig_names, nis_live, pressed & sce::CROSS != 0, frame_dt);
                s.input_frozen |= nis.showing();
                // Phase 5 C11c: the game's pad reads nothing under a reward card (the A that accepts it must not ollie);
                // the world itself is paused with the other holds (`s.paused`).
                s.input_frozen |= fe_menus.rewards().is_some_and(|r| r.open.is_some());
                let popup = popup.or(sign_up.popup);
                fe_menus.set_signup_state(match (&tele_prompt, &sign_up.prompt) {
                    (None, Some((_, state))) => *state,
                    _ => 2,
                });
                let prompt = tele_prompt.or(sign_up.prompt.map(|(text, _)| text));
                // Phase 5 C11b: what the career graphs ask of the game: a question, a sign-up (the tutorials chain
                // into the next lesson), a teleport. They wait here while the game is not playing.
                if let Some(c) = career.as_mut().filter(|_| !career_asking) {
                    for request in c.host.take_game_requests() {
                        use skate_ui::career_host::GameRequest;
                        match request {
                            GameRequest::Ask { title, description } => {
                                if fe_menus.ask_career(&title, &description) {
                                    career_asking = true;
                                } else {
                                    c.host.game_requests.push(GameRequest::Ask { title, description });
                                }
                            }
                            GameRequest::SignUp { id, teleport } => {
                                let spot = if teleport { fe_menus.sign_up_spot(&id) } else { None };
                                let world = match &spot {
                                    Some((map, _)) => WORLDS.iter().position(|w| w.eq_ignore_ascii_case(map)),
                                    None => Some(s.world_loaded),
                                };
                                match world {
                                    Some(w) => {
                                        println!("CAREER graph: sign up {id}{}", if teleport { " (teleport first)" } else { "" });
                                        s.challenge_map_sign_up = Some(id);
                                        if let Some((_, matrix)) = spot {
                                            s.teleport = Some(matrix);
                                            s.teleport_on_foot = true;
                                        }
                                        menus.world = w;
                                        changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                                    }
                                    None => println!("CAREER graph: {id}: its world is not on the Vita"),
                                }
                            }
                            GameRequest::Teleport { locator, district } => {
                                match graph_exit(c, &teleporters, &locator, &district) {
                                    Some((w, matrix)) => {
                                        s.teleport = Some(matrix);
                                        s.teleport_on_foot = false;
                                        menus.world = w;
                                        changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                                    }
                                    None => println!("CAREER graph: teleport {locator} in {district}: no exit known"),
                                }
                            }
                        }
                    }
                }
                s.input_frozen |= career_asking;
                if career_asking {
                    if let Some(choice) = fe_menus.take_career_answer() {
                        career_asking = false;
                        if let Some(c) = career.as_mut() {
                            let sh = &mut *s;
                            let mut w = skate_ui::career_host::World { unlocks: &mut sh.progression.unlocks, brand: &mut sh.progression.brand, stats: &mut sh.career };
                            c.host.answer(&mut w, choice == 1);
                            crate::career::print_log(&mut c.host);
                            sh.progression_changed = true;
                            sh.career_changed = true;
                        }
                    }
                }
                if let Some(choice) = fe_menus.hud(prompt, popup, frame_dt, &values) {
                    if let Some(exit) = teleporters.choose(choice) {
                        println!("teleporter: to {} ({})", exit.map, exit.locator);
                        match WORLDS.iter().position(|w| w.eq_ignore_ascii_case(&exit.map)) {
                            Some(w) => {
                                s.teleport = Some(exit.matrix);
                                menus.world = w;
                                changed |= start_playing(&mut screen, &menus, &mut settings, &mut s);
                            }
                            None => println!("teleporter: no world {} on the Vita", exit.map),
                        }
                    }
                }
                // The Object Dropper's retail screen while the editor is open, and the open world's reset question
                // (Yes is option 0).
                let posts = std::mem::take(&mut s.dropper_posts);
                let quick_posts = std::mem::take(&mut s.dropper_quick_posts);
                let ask = std::mem::take(&mut s.dropper_ask_reset);
                let feed = s.dropper_screen.clone().filter(|_| playing);
                if let Some(choice) = fe_menus.object_dropper(feed, &posts, &quick_posts, ask, frame_dt, &values) {
                    s.dropper_reset = Some(choice == 0);
                }
                s.dropper_list.extend(fe_menus.take_dropper_list());
            }
            // The pause menu's Replay Editor: the instant replay, or a saved replay (its park loads first).
            if let Some(choice) = menus.replay_request.take() {
                if choice == 0 {
                    if crate::session_replay::RECORDER.lock().unwrap().len() > 1 {
                        screen = Screen::Replay;
                    }
                } else if let Some(saved) = crate::session_replay::SAVED.lock().unwrap().get(choice - 1) {
                    match WORLDS.iter().position(|w| *w == saved.world) {
                        Some(w) => {
                            if w != s.world_loaded {
                                (s.world, s.reload, menus.world, settings.world) = (w, true, w, w as u8);
                            }
                            pending_replay = Some((saved.name.clone(), w));
                        }
                        None => println!("replay {}: unknown world {}", saved.name, saved.world),
                    }
                }
            }
            if let Some((name, w)) = &pending_replay {
                // Once the park is loaded and its session runs (it empties the recorder first).
                if s.world_loaded == *w && !s.loading && !s.reload && !s.frames.is_empty() {
                    match crate::session_replay::load(name) {
                        Ok((_, markers, clips)) => {
                            playback = crate::session_replay::Playback::loaded(&crate::session_replay::RECORDER.lock().unwrap(), markers, clips);
                            if playback.is_some() {
                                screen = Screen::Replay;
                                crate::retail_audio::set_replaying(true);
                                replay_prev = u16::MAX;
                            }
                        }
                        Err(e) => {
                            println!("replay {name}: {e}");
                            *crate::session_replay::SAVE_STATUS.lock().unwrap() = format!("{name}: {e}");
                        }
                    }
                    pending_replay = None;
                }
            }
            // After the input (it can change the screen or the style): which menu shows now,
            // and the crossbar opens in the same frame the screen appears.
            if screen == Screen::Replay && screen_before != Screen::Replay {
                replay_origin = screen_before;
            }
            if screen == Screen::Replay && playback.is_none() {
                playback = crate::session_replay::Playback::new(&crate::session_replay::RECORDER.lock().unwrap());
                println!("replay: {} recorded ticks", crate::session_replay::RECORDER.lock().unwrap().len());
                match playback {
                    Some(_) => {
                        crate::retail_audio::set_replaying(true);
                        replay_prev = u16::MAX;
                    }
                    None => screen = Screen::Pause,
                }
            } else if screen != Screen::Replay && playback.is_some() {
                playback = None;
                crate::retail_audio::set_replaying(false);
            }
            let in_menu = matches!(screen, Screen::Main | Screen::Pause);
            if changed {
                s.settings = settings.controls;
                s.difficulty = settings.difficulty;
                s.camera_high = settings.camera_high;
                s.solver_iterations = settings.solver_iterations();
                s.dropper_all = settings.dropper_all;
                s.dropper_free_camera = settings.dropper_free_camera;
                s.dropper_measure = settings.debug_hud;
                let living = settings.living();
                if living != s.living {
                    s.living = living;
                    s.living_changed = true;
                }
                crate::audio::FEED.lock().unwrap().params.volume = volume(&settings);
                crate::audio::set_retail(settings.retail_audio);
                game_audio::set_prop_sounds(settings.prop_sounds);
                settings.save();
            }
            // The music: in a loaded world, the pause menu included; not under the boot flow's screens and movies.
            let music_on = !matches!(screen, Screen::Main | Screen::Loading) && !s.loading && !boot_flow.covers() && !boot_movie.playing();
            let music_off = if settings.music_mode == 2 { settings.music_off } else { 0 };
            for (code, contest) in std::mem::take(&mut s.music_triggers) {
                soundtrack.trigger(code, contest);
            }
            // The zones listen from the camera, while the game is on screen.
            let riding = (screen == Screen::Playing && !s.loading).then(crate::retail_audio::riding).flatten().map(|(speed, unridden)| {
                crate::soundtrack::Riding { world: WORLDS[s.world_loaded], ear: marker_camera.w_axis.truncate().to_array(), speed, unridden,
                    multiplier: s.score.multiplier.max(1.0), score: s.score.sequence }
            });
            soundtrack.find_own();
            if let Some((names, new)) = soundtrack.take_found() {
                own_songs = names;
                music_listed = None;
                // Songs just added are heard at once: the Playlist mode plays them (the Interactive mode is the zones').
                if new && settings.my_music != 2 && settings.music_mode != 2 {
                    println!("MUSIC new songs: the Playlist mode");
                    settings.music_mode = 2;
                    settings.save();
                }
            }
            soundtrack.set_my_music(crate::settings::MyMusic::from_index(settings.my_music));
            soundtrack.set_replay(screen == Screen::Replay);
            soundtrack.frame(music_on, settings.music_volume, settings.music_mode, music_off, riding, frame_dt);
            // The Music Player (FE 26): it shows the settings' playlist (every song but the turned-off ones), the mode,
            // the volume and the song playing; its changes apply at once and are saved when it closes with a change.
            if screen == Screen::Pause {
                use skate_core::music_player::MusicMode;
                // The screen's song `id` is the list's track `id - 1`: the player's own songs, then the soundtrack's.
                let tracks = soundtrack.tracks();
                let own = tracks.iter().filter(|&&t| soundtrack.own_on(t).is_some()).count();
                let (actions, playlist) = fe_menus.take_music_actions();
                let track_of = |id: u32| tracks.get((id as usize).wrapping_sub(1)).copied().unwrap_or(0);
                let listed_on = |t: u32| tracks.iter().position(|&x| x == t).is_some_and(|i| playlist.contains(&(i as u32 + 1)));
                for action in actions {
                    use skate_ui::fe::music_player_host::MusicPlayerAction as Action;
                    println!("MUSIC player {action:?}");
                    match action {
                        Action::Volume(v) => settings.music_volume = (v * 10.0).round().clamp(0.0, 10.0) as u8,
                        Action::Mode(m) => settings.music_mode = m.code() as u8,
                        Action::PlaySong(id) => soundtrack.play(track_of(id)),
                        Action::Next => soundtrack.next(),
                        Action::Previous => soundtrack.previous(),
                        Action::Close { save } => {
                            if save {
                                // Songs that are not listed keep their choice.
                                for &t in tracks.iter().filter(|&&t| soundtrack.own_on(t).is_none()) {
                                    let bit = 1u64 << (t - 1).min(63);
                                    settings.music_off = if listed_on(t) { settings.music_off & !bit } else { settings.music_off | bit };
                                }
                                soundtrack.set_own_on(&tracks, listed_on);
                                settings.save();
                            }
                        }
                    }
                }
                // For the next time it opens (read after the actions: the playlist above was the screen's own).
                if music_listed.as_ref() != Some(&tracks) && fe_menus.set_music_list(&own_songs[..own.min(own_songs.len())], tracks.len() - own) {
                    music_listed = Some(tracks.clone());
                }
                let playlist: Vec<u32> = (1u32..).zip(&tracks)
                    .filter(|&(_, &t)| soundtrack.own_on(t).unwrap_or_else(|| settings.music_off & (1u64 << (t - 1).min(63)) == 0))
                    .map(|(id, _)| id).collect();
                let playing = soundtrack.playing().and_then(|t| tracks.iter().position(|&x| x == t)).map(|i| i as u32 + 1);
                let mode = MusicMode::from_code(i64::from(settings.music_mode)).unwrap_or_default();
                fe_menus.set_music(playlist, mode, f32::from(settings.music_volume) / 10.0, playing);
            }
            retail.frame(&mut apt, &mut s, screen == Screen::Playing);
            challenge_hud.frame(&mut apt, &s.challenge_hud, fe_menus.language_table(), screen == Screen::Playing);
            // The run waits for its HUD to be up (a HUD that failed to load starts it without).
            s.challenge_hud_ready = !s.challenge_hud.components.is_empty() && (challenge_hud.ready() || challenge_hud.failure().is_some());
            // The Trick Guide's demo pack (its index only: the files stay on the card), mounted while the loading screen
            // shows so the guide opens without a wait.
            if demo_pack.is_none() && screen == Screen::Loading && crate::packs::MOUNTED.load(std::sync::atomic::Ordering::Relaxed) {
                demo_pack = Some(mount_trick_guide());
                s.nis_available = nis.mount();
            }
            // The R2 front end loads last (the loaders slow each other down when they overlap).
            if fe_menus.idle() && marker_tried {
                fe_menus.start(settings, menu_worlds());
            }
            fe_menus.frame(&mut apt, frame_dt);
            // The simulation is held while the HUD movie of a new session is built.
            let hud_wait = screen == Screen::Playing && retail.building() && !AUTOPLAY;
            // Phase 5 C11c: retail's world is frozen behind the reward cards (owner, 26 Nov); a graph's question holds it too.
            // Device 28 Nov (owner): every challenge card holds the world, the end panel and the sign-up card included.
            let cards_up = fe_menus.rewards().is_some_and(|r| r.open.is_some())
                || fe_menus.end_dialog().is_some_and(|d| d.open)
                || fe_menus.poster().is_some_and(|p| p.poster.is_some());
            // The retail loading screen's close (fade out, close, fade in) runs before play resumes.
            s.paused = !screen.live() || hud_wait || teleporters.asking() || career_asking || cards_up || fe_menus.loading_screen() || boot_flow.covers() || shows.holds_world();
            s.want_camera_world = screen == Screen::Replay;
            boot_note = in_menu && retail.booting();
            // The loading screen: until the world and every UI loader are ready (the pause menu included), then
            // straight into the game. A world that failed (or a load past the limit) shows the main menu and its
            // message instead.
            if screen == Screen::Loading {
                let world_ready = !s.loading && !s.reload && s.bone_names.is_some() && !s.frames.is_empty() && uploading.is_none();
                let ui_ready = !retail.booting() && marker_tried && !fe_menus.loading();
                if world_ready && ui_ready {
                    println!("loading screen: ready in {:.1} s", started.elapsed().as_secs_f32());
                    screen = Screen::Playing;
                } else if (s.error.is_some() && !s.loading) || started.elapsed() > LOADING_LIMIT {
                    println!("loading screen: gave up after {:.1} s (error {:?})", started.elapsed().as_secs_f32(), s.error);
                    screen = Screen::Main;
                }
            }
            // A world loading (startup, or another park or district) shows the loading screen.
            loading_view = screen == Screen::Loading || (screen == Screen::Playing && (s.loading || s.reload) && !AUTOPLAY);
            #[cfg(feature = "stream-bench")]
            {
                bench_camera = bench.update(&mut s, frame_dt);
            }
            if loading_view && !was_loading {
                fe_menus.set_career_stats(&s.career, settings.imperial);
            }
            fe_menus.set_loading(loading_view, loading_view && !was_loading);
            was_loading = loading_view;
            hud_note = hud_wait;
            marker_view = s.marker;
            oob_static = s.oob_static;
            // The phone (LB held): D-pad Right the next song, Left the one before (retail's phone flags +0x686 / +0x685).
            // With the D-pad as LB / RB those buttons are the phone itself.
            if screen == Screen::Playing && marker_view.visible && !settings.controls.dpad_bumpers && soundtrack.audible() {
                if pressed & sce::RIGHT != 0 {
                    soundtrack.next();
                } else if pressed & sce::LEFT != 0 {
                    soundtrack.previous();
                }
            }
            in_skate_park = s.in_skate_park;
            photographer_armed = s.photographer_armed;
            manual_view = s.manual;
            score_view = s.score.clone();

            // The way into a highlight clip: the white rises on the view before it, the clip starts at its peak.
            if let Some((rising, t)) = reel_white.as_mut().filter(|_| screen == Screen::Playing) {
                *t += frame_dt;
                if *t >= crate::photo_nis::TRANSITION_SECONDS {
                    if *rising {
                        if let Some(clip) = reel_pending.take() {
                            println!("REEL clip {} at {:.2} s", clip.scene, clip.cursor);
                            photo_nis = Some(clip);
                            crate::retail_audio::set_replaying(true);
                        }
                        reel_white = Some((false, 0.0));
                    } else {
                        reel_white = None;
                    }
                }
            }
            if matches!(screen, Screen::Calibration { .. }) {
                lab::draw(&mut gfx, &s);
            } else if let Some(nis) = photo_nis.as_mut().filter(|_| screen == Screen::Playing) {
                // The photo NIS: the recorded window through the scene's camera; at its end the picker opens over it.
                let rec = crate::session_replay::RECORDER.lock().unwrap();
                if rec.len() > 0 {
                    // The picker's sticks turn and zoom the held shot.
                    if photo_picker_opened {
                        let axis = |v: u8| (f32::from(v) - 128.0) / 127.0;
                        nis.sticks([axis(pad.lx), axis(pad.ly)], axis(pad.ry));
                    }
                    // A skips the whole reel, but not while the white rises (82820068).
                    if nis.clip && !nis.done && pressed & sce::CROSS != 0 && !reel_white.is_some_and(|w| w.0) {
                        println!("REEL skipped");
                        (nis.done, s.reel_skipped) = (true, true);
                    }
                    let before = nis.cursor;
                    if nis.step(f64::from(frame_dt)) {
                        println!("{} at its end", if nis.clip { "REEL clip" } else { "PHOTO NIS" });
                        s.photo_reel_shown = true;
                    }
                    if nis.clip {
                        // The clip's sound, as the replay's.
                        let frame = rec.frame_at(nis.cursor);
                        let period = f64::from(rec.period.max(1e-6));
                        let steps = ((nis.cursor / period) as u64).saturating_sub((before / period) as u64) as u32;
                        crate::retail_audio::publish_replay(frame.riding, steps, frame.camera, frame.cuts, nis.done);
                    }
                    let log_now = PHOTO_LOG_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 30 == 0;
                    let (alpha, world_time) = rec.view_at(nis.cursor, &mut a, &mut b);
                    view = Some(alpha);
                    if let Some(time) = world_time {
                        crate::world_replay::fill(time, &mut car_poses, &mut npc_poses, &mut ped_poses, &mut hand_poses, &mut prop_poses);
                    }
                    let root_at = a.root.translation.lerp(b.root.translation, alpha);
                    let root_turn = a.root.rotation.slerp(b.root.rotation, alpha);
                    let hips = rig_names.iter().position(|n| n == "HIPS");
                    let hips_at = hips.filter(|&h| h < a.bones.len() && h < b.bones.len()).map_or(root_at, |h| {
                        let at = |s: &Snapshot| s.root.to_matrix().transform_point3(s.bones[h].w_axis.truncate());
                        at(&a).lerp(at(&b), alpha)
                    });
                    if let Some((camera, fov)) = nis.camera(root_at, hips_at, root_turn) {
                        if log_now {
                            let eye = camera.w_axis.truncate();
                            let ahead = -camera.z_axis.truncate();
                            let to = root_at - eye;
                            println!("PHOTO NIS cursor {:.2} of {:.2} (done {}): eye {eye:.1} skater {root_at:.1} hips {hips_at:.1}, {:.1} m away, {:.0} deg off the view, fov {:.0} deg",
                                nis.cursor, nis.end, nis.done, to.length(), to.normalize_or_zero().dot(ahead).clamp(-1.0, 1.0).acos().to_degrees(), fov.to_degrees());
                        }
                        let t = skate_sim::live::Transform::from_matrix(camera);
                        (a.camera, b.camera, a.fov, b.fov) = (t, t, fov, fov);
                    }
                }
            } else if let (Screen::Replay, Some(pb)) = (screen, playback.as_mut()) {
                let rec = crate::session_replay::RECORDER.lock().unwrap();
                // Skate 3's Xbox layout through the game's own mapping: LT and RT are L and R, LB and RB the
                // rear touch halves, L3 the front touch's left half (the D-pad stays a D-pad).
                let input = replay_input.get_or_insert_with(vita::Input::new);
                let sample = input.poll();
                let mut mapping = settings.controls;
                (mapping.rear_touch_bumpers, mapping.front_touch_thumbs, mapping.dpad_bumpers) = (true, true, false);
                let x = input.xbox(&sample, &mapping);
                let xpressed = x.buttons & !replay_prev;
                replay_prev = x.buttons;
                let axis = |v: i16| f32::from(v) / 32767.0;
                let controls = crate::session_replay::Controls {
                    held: x.buttons,
                    pressed: xpressed,
                    lt: x.triggers[0] > 128,
                    rt: x.triggers[1] > 128,
                    left: [axis(x.left[0]), axis(x.left[1])],
                    right: [axis(x.right[0]), axis(x.right[1])],
                };
                // The menu stage's pad (the Finished popup), in the same Xbox layout.
                let fe_pad = skate_core::input::xbox::convert(&x, 0);
                let (controls, dt) = if retail_replay && pb.finish.is_some() {
                    // The Finished popup has the pad; the replay holds still under it.
                    (crate::session_replay::Controls { held: 0, pressed: 0, lt: false, rt: false, left: [0.0; 2], right: [0.0; 2] }, 0.0)
                } else if help_open {
                    if xpressed & vita_platform::controls::xbox::A != 0 {
                        help_turns += 1;
                    }
                    if xpressed & (vita_platform::controls::xbox::B | vita_platform::controls::xbox::START) != 0 {
                        help_open = false;
                    }
                    // The replay holds still under the help pages.
                    (crate::session_replay::Controls { held: 0, pressed: 0, lt: false, rt: false, left: [0.0; 2], right: [0.0; 2] }, 0.0)
                } else {
                    // The help pages are the retail screen's (FE 13); without it there is no help.
                    if xpressed & vita_platform::controls::xbox::START != 0 && retail_replay {
                        help_open = true;
                    }
                    (controls, frame_dt)
                };
                match pb.update(&rec, dt, &controls) {
                    // Back to where the replay was opened from (the game, not the pause menu, after a tap of Select).
                    crate::session_replay::Outcome::Exit => screen = replay_origin,
                    crate::session_replay::Outcome::Save => {
                        let world = WORLDS[s.world_loaded];
                        if let Err(e) = crate::session_replay::save(&rec, pb, world) {
                            *crate::session_replay::SAVE_STATUS.lock().unwrap() = format!("Save failed: {e}");
                        }
                        // Saving keeps the menu open, with the outcome under it.
                    }
                    crate::session_replay::Outcome::Frame(step) => {
                        view = Some(rec.pair(pb.pos, &mut a, &mut b));
                        // The world as recorded at the same time (a loaded replay has none: the world stays frozen).
                        if let Some(time) = rec.world_time(pb.pos) {
                            crate::world_replay::fill(time, &mut car_poses, &mut npc_poses, &mut ped_poses, &mut hand_poses, &mut prop_poses);
                        }
                        pb.channels = fe_menus.replay_channels();
                        replay_look = pb.look_matrix();
                        pb.apply_camera(&rec, &mut a, &mut b);
                        // Retail's replay camera constraint (b449): the shown camera out of walls, where the paused
                        // session lends its collision world (a district's: only its loaded window).
                        match (pb.constrained_kind(), view, s.camera_world.as_ref()) {
                            (Some(kind), Some(alpha), Some(world)) => {
                                use crate::replay_camera::{constrain, CameraCollision, Hit};
                                let eye = a.camera.translation.lerp(b.camera.translation, alpha);
                                // The line of sight starts at the body, not the feet (a sweep from the ground hits it).
                                let anchor = a.root.translation.lerp(b.root.translation, alpha) + glam::Vec3::Y;
                                // A seek, a new camera or a jump of over a metre is a cut: no last position.
                                let old = camera_guard
                                    .filter(|(p, seeks, k)| *seeks == pb.seeks && *k == Some(kind) && p.distance(eye) < 1.0)
                                    .map(|(p, ..)| p);
                                let free = kind == crate::replay_camera::Kind::Free;
                                let c = constrain(old, eye, anchor, free, &CameraCollision::default(), |from, to, r| {
                                    world.sweep(from, to, r).map(|(fraction, normal)| Hit { fraction, normal })
                                });
                                for snap in [&mut a, &mut b] {
                                    snap.camera.translation = c.position;
                                    if c.relook {
                                        snap.camera.rotation = glam::Mat4::look_at_rh(c.position, anchor, glam::Vec3::Y).inverse().to_scale_rotation_translation().1;
                                    }
                                }
                                camera_guard = Some((c.position, pb.seeks, Some(kind)));
                            }
                            _ => camera_guard = None,
                        }
                        let frame = rec.frame(pb.pos as usize);
                        crate::retail_audio::publish_replay(frame.riding, step.steps, frame.camera, frame.cuts.wrapping_add(pb.seeks << 40), step.silenced);
                        retail_replay = fe_menus.replay(Some(pb.screen_feed(&rec, help_open, help_turns)), frame_dt, &fe_pad);
                        if retail_replay {
                            // The Finished menu (B): Upload Video (not on the Vita), Save Replay, Exit; B closes it.
                            // Upload and Save keep it open with the outcome under it, as P1.
                            if pb.finish.is_some() && !finish_popup {
                                fe_menus.replay_popup(&crate::session_replay::FINISH_ITEMS);
                                finish_popup = true;
                            }
                            if let Some(choice) = fe_menus.take_replay_choice() {
                                finish_popup = false;
                                match choice {
                                    0 => *crate::session_replay::SAVE_STATUS.lock().unwrap() = "Uploading is not available on the Vita.".into(),
                                    1 => {
                                        let world = WORLDS[s.world_loaded];
                                        if let Err(e) = crate::session_replay::save(&rec, pb, world) {
                                            *crate::session_replay::SAVE_STATUS.lock().unwrap() = format!("Save failed: {e}");
                                        }
                                    }
                                    2 => screen = replay_origin,
                                    _ => pb.finish = None,
                                }
                            }
                        }
                        replay_finish = pb.finish;
                        replay_zones = pb.zones(&rec);
                        photo_request = std::mem::take(&mut pb.photo);
                        let [_, start, end] = pb.fractions(&rec);
                        replay_band = (!retail_replay && !pb.hidden && !help_open && pb.finish.is_none() && matches!(pb.mode, crate::session_replay::Mode::Scrub | crate::session_replay::Mode::Main)).then_some((start, end, pb.mode == crate::session_replay::Mode::Main));
                        replay_markers = if !retail_replay && pb.mode == crate::session_replay::Mode::Main && !pb.hidden && !help_open && pb.finish.is_none() { pb.marker_fractions(&rec) } else { (Vec::new(), Vec::new()) };
                        replay_note = if retail_replay {
                            String::new()
                        } else {
                            format!(
                                "Replay {:.1} / {:.1} s{}   RB pause  LT/RT wind  A edit  B finish",
                                pb.pos * rec.period,
                                (rec.len() - 1) as f32 * rec.period,
                                if pb.paused { " (paused)" } else { "" },
                            )
                        };
                    }
                }
            } else if let Some((index, alpha, hold)) = pick(&s.frames, Instant::now()) {
                let entry = &s.frames[index];
                lab::copy_snapshot(&mut a, &entry.previous);
                lab::copy_snapshot(&mut b, &entry.current);
                car_poses.clear();
                car_poses.extend_from_slice(&entry.cars);
                lab::copy_peds(&mut ped_poses, &entry.peds);
                hand_poses.clone_from(&entry.hand_props);
                npc_poses.truncate(entry.npcs.len());
                for (i, n) in entry.npcs.iter().enumerate() {
                    match npc_poses.get_mut(i) {
                        Some(d) => {
                            d.serial = n.serial;
                            d.alpha = n.alpha;
                            d.look = n.look;
                            lab::copy_snapshot(&mut d.previous, &n.previous);
                            lab::copy_snapshot(&mut d.current, &n.current);
                        }
                        None => npc_poses.push(n.clone()),
                    }
                }
                view = Some(alpha);
                if hold && !s.loading && !s.paused {
                    stats.holds += 1;
                    stats.holds_total += 1;
                }
            }
            // The replay ended (Exit, or the screen changed under it): the retail replay screen closes now, before
            // anything draws, so it never shows over the pause menu.
            if screen != Screen::Replay && fe_menus.replay_open() {
                fe_menus.replay(None, frame_dt, &[0.0; 24]);
                retail_replay = false;
                help_turns = 0;
                finish_popup = false;
            }
            if s.score.line <= 0.0 {
                line_peak = 0.0;
            }
            line_peak = line_peak.max(s.score.line_time);
            info = Info {
                world: WORLDS[s.world_loaded],
                state: s.state.clone(),
                speed: s.speed,
                tick_ms: s.tick_us as f32 / 1000.0,
                tick_max_ms: s.tick_us_max as f32 / 1000.0,
                dropped: s.dropped,
                animation_bytes: s.animation_bytes,
            };
            if !matches!(screen, Screen::Calibration { .. }) {
                let overlay = Overlay { screen, menus: &menus, settings: &settings, names: names.as_ref(), line_peak, info: &info, stats: &stats, retail_hud: retail.active(), fe_menu: matches!(screen, Screen::Main | Screen::Pause) && (fe_menus.shown() || (settings.retail_menus && (fe_menus.ready() || fe_menus.loading()))), fe_waiting, loading_view, boot: boot_note, hud_wait: hud_note, replay: &replay_note };
                overlay.draw(&mut gfx, &s);
                draw_glyphs(&mut gfx, &replay_glyphs);
                if screen == Screen::Replay {
                    draw_timeline(&mut gfx, replay_band, &replay_zones, &replay_markers.0, &replay_markers.1);
                    if let Some((text, at)) = &photo_note {
                        if at.elapsed() < Duration::from_millis(2500) {
                            shadow(&mut gfx, 330.0, 470.0, 1.0, WHITE, text);
                        }
                    }
                    if let Some(item) = replay_finish {
                        if retail_replay {
                            // The retail popup is drawn; the outcome of a save goes under it.
                            let status = crate::session_replay::SAVE_STATUS.lock().unwrap().clone();
                            shadow(&mut gfx, 480.0 - width(&status, 1.0) / 2.0, 372.0, 1.0, WHITE, &status);
                        } else {
                            draw_finish_menu(&mut gfx, item);
                        }
                    }
                }
            }
        }

        // A new world's render data, uploaded outside the lock.
        // The world's movable props (template meshes), and the lookup of their templates.
        if let Some(models) = pending_hand_props {
            scene.load_hand_props(&models);
        }
        if let Some((models, rig)) = pending_peds {
            hand_bone = rig.as_ref().and_then(|(names, ..)| names.iter().position(|n| n.eq_ignore_ascii_case("RIGHTHANDPROP")));
            let started = Instant::now();
            ped_bindings = match &rig {
                Some((names, parents, animated)) => models.iter().map(|m| m.as_ref().map(|m| skin::PedBinding::new(&m.joints, names, parents, animated))).collect(),
                None => Vec::new(),
            };
            scene.load_peds(&models);
            if !models.is_empty() {
                println!("peds render: {} models in {:.0} ms", models.iter().flatten().count(), started.elapsed().as_secs_f32() * 1000.0);
            }
        }
        if let Some(cars) = pending_cars {
            let started = Instant::now();
            scene.load_cars(&cars);
            if !cars.is_empty() {
                println!("cars render: {} models in {:.0} ms", cars.iter().flatten().count(), started.elapsed().as_secs_f32() * 1000.0);
            }
        }
        if let Some(props) = pending_props {
            prop_templates.clear();
            match props {
                Some(props) => {
                    for (i, t) in props.templates.iter().enumerate() {
                        prop_templates.insert((t.first_index, t.index_count), i as u16);
                    }
                    let started = Instant::now();
                    let textures = props.render.textures.len();
                    scene.load_props(props);
                    println!("props render: {} templates, {} textures in {:.0} ms", prop_templates.len(), textures, started.elapsed().as_secs_f32() * 1000.0);
                    props_logged = false;
                }
                None => scene.unload_props(),
            }
        }
        if let Some((w, render)) = pending_park {
            called_trails.clear(&mut scene);
            if let Some(m) = &mut minimap {
                m.reset();
            }
            let started = Instant::now();
            match render {
                Some(render) => scene.load_park(render),
                None => scene.unload_park(),
            }
            // The water surfaces (optional: without water.pak a world has none).
            let water = skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(format!("private/water/{}.bin", WORLDS[w])))
                .ok()
                .and_then(|b| vita_pack::water::decode(&b).map_err(|e| println!("{e}")).ok())
                .unwrap_or_default();
            scene.load_water(&water);
            if !water.chunks.is_empty() {
                println!("world {}: {} water surfaces, LED boards {}", WORLDS[w], water.chunks.len(), water.boards.is_some());
            }
            catalog_draws.clear(&mut scene);
            println!("world {}: buffers ready in {:.0} ms, textures upload over the next frames", WORLDS[w], started.elapsed().as_secs_f32() * 1000.0);
            uploading = Some((w, Instant::now(), started.elapsed()));
        }
        // Park textures: a few ms per frame instead of one long frame.
        if let Some((w, since, spent)) = uploading {
            let step = Instant::now();
            let left = scene.upload_pending(Duration::from_millis(3));
            uploading = Some((w, since, spent + step.elapsed()));
            if left == 0 {
                println!("world {}: textures ready after {:.1} s ({:.0} ms of upload work)", WORLDS[w], since.elapsed().as_secs_f32(), (spent + step.elapsed()).as_secs_f32() * 1000.0);
                uploading = None;
            }
        }
        if matches!(screen, Screen::Calibration { .. }) {
            gfx.present();
        } else {
            // The world stands still behind the pause menu (the simulation is held): after a few frames (the shown
            // pair settles at alpha 1) it is captured once and the capture is drawn instead of the scene (DownTown's
            // scene took about 15 ms of every paused frame).
            // While the customisation draws its preview the capture is kept, not drawn (and none is taken: it would be of
            // its set); its screens closing would otherwise be captured with the world behind the next one.
            let paused_screen = matches!(screen, Screen::Pause | Screen::Main) && !AUTOPLAY;
            let picker_open = fe_menus.free_play_picker().is_some();
            let freeze = paused_screen && fe_menus.cac_preview().is_none() && !picker_open;
            paused_frames = if freeze { paused_frames.saturating_add(1) } else { 0 };
            frozen_ready &= paused_screen;
            let frozen = freeze && frozen_ready;
            frozen_rest = if frozen { 0 } else { frozen_rest.saturating_add(1) };
            // The Trick Guide's demo: its set loads when the guide opens (the screen is black then) and goes with it.
            let demo_wanted = if matches!(screen, Screen::Pause | Screen::Main) { fe_menus.trick_guide_demo() } else { None };
            let read = |p: &str| skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(p)).map_err(|e| format!("{p}: {e}"));
            if demo_wanted.is_some() && trick_demo.is_none() && demo_pack != Some(false) {
                if *demo_pack.get_or_insert_with(mount_trick_guide) {
                    let started = Instant::now();
                    let loaded = read(&format!("{}/TrickGuide.map", crate::trick_demo::ROOT))
                        .and_then(|b| vita_pack::map::Map::from_pack(&b))
                        .and_then(|set| crate::trick_demo::Demo::load(&read).map(|demo| (set, demo)));
                    match loaded {
                        Ok((set, demo)) => {
                            scene.load_demo(set.render);
                            trick_demo = Some(demo);
                            println!("trick guide demo: set loaded in {:.0} ms", started.elapsed().as_secs_f32() * 1000.0);
                        }
                        Err(e) => {
                            println!("trick guide demo off: {e}");
                            demo_pack = Some(false);
                        }
                    }
                }
            } else if demo_wanted.is_none() && trick_demo.is_some() {
                trick_demo = None;
                scene.unload_demo();
                demo_palette = Vec::new();
            }
            // The customisation's set: loaded into the demo slot while the screen is open (the Trick Guide's demo is
            // not open then), gone with it.
            // Free Play's skater list shows its skater on the same set.
            let cac_preview = if !matches!(screen, Screen::Pause | Screen::Main) {
                None
            } else if picker_open {
                cac_data.as_ref().and_then(|d| d.full_body(0, skate_core::skater_record::Gender::Male))
            } else {
                fe_menus.cac_preview()
            };
            if cac_preview.is_some() && !cac_set_loaded && trick_demo.is_none() && cac_set_tried.is_none() {
                let started = Instant::now();
                let loaded = crate::cas_look::read(crate::cac_preview::SET).and_then(|b| vita_pack::map::Map::from_pack(&b));
                match loaded {
                    Ok(set) => {
                        scene.load_demo(set.render);
                        cac_set_loaded = true;
                        println!("CAC preview: set loaded in {:.0} ms", started.elapsed().as_secs_f32() * 1000.0);
                    }
                    Err(e) => println!("CAC preview: no set ({e}); the skater is drawn alone"),
                }
                cac_set_tried = Some(());
            } else if cac_preview.is_none() && (cac_set_loaded || cac_set_tried.is_some()) {
                if cac_set_loaded && trick_demo.is_none() {
                    scene.unload_demo();
                }
                cac_set_loaded = false;
                cac_set_tried = None;
                cac_stage = crate::cac_preview::Stage::default();
            }
            // The skaters of the world only: a menu's preview and the career's photos keep their bodies. NOT RETAIL
            // YET: whether retail's previews change is not traced.
            if let Some(binding) = binding.as_mut() {
                binding.cheats = if cac_preview.is_some() || trick_demo.is_some() { Default::default() } else { settings.body_cheats };
            }
            let demo_view = match (&demo_wanted, &mut trick_demo) {
                (Some((clip, track)), Some(demo)) => {
                    demo.update(clip, *track, frame_dt, &read);
                    demo.view(&rig_names)
                }
                _ => None,
            };
            if fe_menus.loading_covered() || boot_flow.covers() {
                // The retail loading screen (FE 52) is up, or the fader black around it, or the boot flow's screens:
                // black under the menus.
                draw_black(&mut apt);
            } else if loading_view {
                apt.draw_screen(LOADING_BACKGROUND);
                if !fe_menus.loading_screen() {
                    draw_spinner(&mut gfx, started.elapsed().as_secs_f32());
                }
            } else if let (Some(v), Some(binding)) = (&demo_view, &mut binding) {
                binding.palette(&v.snapshot, &v.snapshot, 1.0, &mut demo_palette);
                let view_proj = math::projection_far(v.fov.unwrap_or(1.0), 100.0) * math::view(v.camera);
                let eye = v.camera.w_axis.truncate();
                scene.draw_demo(&Frame { view_proj, eye, palette: &demo_palette, props: &[], cars: &[], npcs: &[], peds: &[], hand_props: &[], icons: &[], trails: &[], catalog: &[], markers: &[], hidden: &[] });
            } else if let (Some(preview), Some(binding)) = (cac_preview.as_ref(), &mut binding) {
                // The customisation's preview: retail's set, the skater playing its stand on it, the page's camera.
                cac_stage.update(preview, frame_dt, &crate::cas_look::read);
                if let Some(v) = cac_stage.view(preview, &rig_names) {
                    binding.palette(&v.snapshot, &v.snapshot, 1.0, &mut palette);
                    let view_proj = math::projection_far(v.fov.unwrap_or(1.0), 100.0) * math::view(v.camera);
                    let eye = v.camera.w_axis.truncate();
                    let frame = Frame { view_proj, eye, palette: &palette, props: &[], cars: &[], npcs: &[], peds: &[], hand_props: &[], icons: &[], trails: &[], catalog: &[], markers: &[], hidden: &[] };
                    if scene.demo_loaded() {
                        scene.draw_demo(&frame);
                    } else {
                        scene.draw_skater_only(&frame, [0.08, 0.08, 0.1]);
                    }
                } else {
                    draw_black(&mut apt);
                }
            } else if frozen {
                apt.draw_screen(FROZEN_WORLD);
            } else {
            world_at = Some(Instant::now());
            let mut eye = Vec3::ZERO;
            let mut stream_eye = Vec3::ZERO;
            let mut view_proj = math::projection(1.0) * math::view(Mat4::from_translation(Vec3::new(0.0, 4.0, 14.0)));
            icon_instances.clear();
            trail_instances.clear();
            minimap_view = None;
            if let Some(alpha) = view {
                let (camera, fov) = skin::camera(&a, &b, alpha);
                let camera = bench_camera.unwrap_or(camera);
                eye = camera.w_axis.truncate();
                stream_eye = eye;
                marker_camera = camera;
                // The teleporter icons of the loaded world, from the player and this camera.
                if let (Some(i), Some(w)) = (teleporter_icons.as_ref(), icon_world) {
                    let world = WORLDS[w];
                    teleporters.icon_anchors(world, &i.key, &mut icon_anchors);
                    let player = a.root.translation.lerp(b.root.translation, alpha);
                    i.instances(world, &icon_anchors, player, &camera, &mut icons);
                    icon_instances.extend(icons.iter().map(|c| vita_render::scene::IconInstance { model: c.model, front: c.front, background: c.background }));
                }
                // The minimap's centre and heading inputs, and its called skaters' icons.
                minimap_view = Some((a.root.translation.lerp(b.root.translation, alpha), -camera.z_axis.truncate()));
                called_positions.clear();
                called_positions.extend(npc_poses.iter().filter(|n| called_serials.contains(&n.serial)).map(|n| n.previous.root.translation.lerp(n.current.root.translation, alpha)));
                if let Some(i) = teleporter_icons.as_ref().filter(|i| i.has_trail()) {
                    called_trails.update(i, &trail_serials, &npc_poses, alpha, trail_dt, &rig_names, &camera, &mut scene, &mut trail_instances);
                }
                // A district draws to 250 m; its tiles stream in around the camera.
                let far = if streamer.active() { 260.0 } else { math::FAR };
                view_proj = math::projection_far(fov, far) * math::view(camera);
                // The Object Dropper's camera while it is open. NOT RETAIL YET: a 60 degree field of view.
                if let Some(v) = dropper_frame.as_ref().and_then(|d| d.view) {
                    let camera = crate::dropper::camera(v);
                    eye = camera.w_axis.truncate();
                    stream_eye = eye;
                    view_proj = math::projection_far(60f32.to_radians(), far) * math::view(camera);
                }
                if let Some(binding) = &mut binding {
                    binding.palette(&a, &b, alpha, &mut palette);
                }
                // A challenge watching one of its skaters.
                if let Some(n) = staging.0.and_then(|serial| npc_poses.iter().find(|n| n.serial == serial)) {
                    let root = n.previous.root.translation.lerp(n.current.root.translation, alpha);
                    let step = n.current.root.translation - n.previous.root.translation;
                    let (look, at) = follow.view(root, step, -camera.z_axis.truncate(), frame_dt);
                    eye = at;
                    stream_eye = at;
                    marker_camera = look.inverse();
                    view_proj = math::projection_far(fov, far) * look;
                } else {
                    follow.reset();
                }
                // The sign-up card's own shot (retail 825EDCE8). Only near the player: the tiles stay those of the player's eye.
                // The field of view is read as vertical, as the cutscenes' is.
                if let Some((position, direction, fov)) = challenge_host.card().and_then(|id| career.as_ref()?.signup_camera(id)) {
                    if position.distance(eye) < CARD_CAMERA_RANGE {
                        let view = Mat4::look_to_rh(position, direction.normalize(), Vec3::Y);
                        eye = position;
                        view_proj = math::projection_far(fov.to_radians(), far) * view;
                    }
                }
                // A cutscene's camera flies over the map: the tiles stay those of the player's eye (the scenes start where the
                // player stands; streaming around the camera fragmented the heap and filled it, Phase 5 CN2).
                // A lesson's demo: its actor in the player's place, under the scene's camera.
                if let Some((camera, fov)) = nis.view(&rig_names, binding.as_mut(), &mut palette) {
                    eye = camera.w_axis.truncate();
                    marker_camera = camera;
                    view_proj = math::projection_far(fov, far) * math::view(camera);
                    icon_instances.clear();
                    trail_instances.clear();
                }
            }
            let skinned = view.is_some() && binding.is_some();
            #[cfg(feature = "stream-bench")]
            {
                streamer.lean = bench.lean();
                if bench.take_restart() {
                    streamer.restart();
                }
            }
            let stream_started = Instant::now();
            streamer.frame(&mut scene, stream_eye, view.is_some());
            stream_us = stream_started.elapsed().as_micros() as u64;
            #[cfg(feature = "stream-bench")]
            bench.measure((frame_start - prev_frame).as_secs_f32(), streamer.coverage());
            prop_instances.clear();
            prop_instances.extend(prop_poses.iter().filter_map(|p| {
                let template = *prop_templates.get(&(p.first_index, p.index_count))?;
                let [x, y, z] = p.basis;
                let [sx, sy, sz] = p.scale;
                let model = Mat4::from_cols((Vec3::from_array(x) * sx).extend(0.0), (Vec3::from_array(y) * sy).extend(0.0), (Vec3::from_array(z) * sz).extend(0.0), Vec3::from_array(p.origin).extend(1.0));
                Some(vita_render::scene::PropInstance { template, model })
            }));
            if !props_logged && !prop_poses.is_empty() {
                props_logged = true;
                let p = &prop_poses[0];
                println!("props: {} poses, {} with a template; first at {:?} basis {:?}", prop_poses.len(), prop_instances.len(), p.origin, p.basis);
            }
            // The cars between their two tick poses (upstream `present_car_pose`: lerp / slerp,
            // the wheel angle forward from the previous one).
            car_instances.clear();
            if let Some(alpha) = view {
                car_instances.extend(car_poses.iter().filter(|c| c.model != u16::MAX).map(|c| {
                    let translation = Vec3::from_array(c.prev.0).lerp(Vec3::from_array(c.curr.0), alpha);
                    let rotation = glam::Quat::from_array(c.prev.1).slerp(glam::Quat::from_array(c.curr.1), alpha);
                    let mut d = c.wheel - c.wheel_prev;
                    if d < 0.0 {
                        d += std::f32::consts::TAU;
                    }
                    let gain = |p: [f32; 4]| [p[0] * c.paint_gain, p[1] * c.paint_gain, p[2] * c.paint_gain, p[3]];
                    vita_render::scene::CarInstance {
                        model: c.model,
                        transform: Mat4::from_rotation_translation(rotation, translation),
                        wheel: c.wheel_prev + d * alpha,
                        chassis: gain(c.chassis),
                        secondary: gain(c.secondary),
                    }
                }));
            }
            // Each NPC skater's palette from its two step poses (the player's binding).
            npc_palettes.truncate(npc_poses.len());
            if let (Some(alpha), Some(binding)) = (view, binding.as_mut()) {
                for (i, n) in npc_poses.iter().enumerate() {
                    if npc_palettes.len() <= i {
                        npc_palettes.push((Vec::new(), 1.0, Vec3::ZERO, None));
                    }
                    let slot = &mut npc_palettes[i];
                    binding.palette(&n.previous, &n.current, alpha, &mut slot.0);
                    slot.1 = n.alpha;
                    slot.2 = n.previous.root.translation.lerp(n.current.root.translation, alpha);
                    // Its look among the NPC looks (none loaded: the player's mesh, as before).
                    let looks = scene.npc_looks();
                    slot.3 = (looks > 0).then(|| (n.look % looks as u32) as u8);
                }
            } else {
                npc_palettes.clear();
            }
            let mut npcs: Vec<vita_render::scene::SkinInstance> = npc_palettes.iter().map(|(p, a, c, l)| vita_render::scene::SkinInstance { palette: p, alpha: *a, center: *c, look: *l }).collect();
            // A sequence photo's copies of the player, posed once from the recording.
            let copies = photo_nis.as_ref().map_or(&[][..], |n| n.copies());
            photo_copies.truncate(copies.len());
            if let Some(binding) = binding.as_mut().filter(|_| photo_copies.len() < copies.len()) {
                let rec = crate::session_replay::RECORDER.lock().unwrap();
                let (mut from, mut to) = (a.clone(), b.clone());
                for &at in &copies[photo_copies.len()..] {
                    if rec.len() > 0 {
                        let (alpha, _) = rec.view_at(at, &mut from, &mut to);
                        let mut palette = Vec::new();
                        binding.palette(&from, &to, alpha, &mut palette);
                        photo_copies.push((palette, from.root.translation.lerp(to.root.translation, alpha)));
                    }
                }
            }
            npcs.extend(photo_copies.iter().map(|(p, c)| vita_render::scene::SkinInstance { palette: p, alpha: 1.0, center: *c, look: None }));
            // A scene's other cast members (Phase 5 CN2).
            npcs.extend(nis.extras().map(|(p, look, c)| vita_render::scene::SkinInstance { palette: p, alpha: 1.0, center: c, look: Some(look) }));
            // Each ped's palette from its model's binding and its two step poses.
            ped_palettes.resize_with(ped_poses.len(), Vec::new);
            let mut peds: Vec<vita_render::scene::PedInstance> = Vec::with_capacity(ped_poses.len());
            if let Some(alpha) = view {
                for (p, slot) in ped_poses.iter().zip(ped_palettes.iter_mut()) {
                    let Some(Some(binding)) = ped_bindings.get_mut(usize::from(p.model)) else { continue };
                    binding.palette(p, alpha, slot);
                    peds.push(vita_render::scene::PedInstance { model: p.model, palette: slot, center: p.previous.0.lerp(p.current.0, alpha), tint_a: p.tint_a, tint_b: p.tint_b, alpha: p.alpha, lod: p.lod });
                }
            }
            // The hand props: held ones at their ped's blended hand bone (the ped's opacity), released
            // ones between their two body frames.
            hand_frames.clear();
            if let Some(alpha) = view {
                for p in &ped_poses {
                    let (Some((model, local)), Some(bone)) = (p.hand, hand_bone) else { continue };
                    let Some(Some(binding)) = ped_bindings.get(usize::from(p.model)) else { continue };
                    if let Some(m) = binding.hand_world(p, alpha, bone, local) {
                        hand_frames.push((model, m, p.alpha));
                    }
                }
                for h in &hand_poses {
                    hand_frames.push((h.model, h.previous * (1.0 - alpha) + h.current * alpha, 1.0));
                }
            }
            let hand_instances: Vec<vita_render::scene::PedInstance> = hand_frames
                .iter()
                .map(|(model, m, a)| vita_render::scene::PedInstance { model: *model, palette: std::slice::from_ref(m), center: m.w_axis.truncate() - glam::Vec3::Y, tint_a: [0.0; 4], tint_b: [0.0; 4], alpha: *a, lod: 0 })
                .collect();
            let grade = if settings.zombie {
                *zombie_grade.get_or_insert_with(|| crate::colour_grade::zombie(std::path::Path::new(crate::packs::ROOT)))
            } else {
                None
            };
            // The career photos on the district's billboards (TeamBrandPresentation_BindAsset 827C9BE8: an unlocked photo
            // tier shows its challenge's career photo; else the ad stays). Once per district and per stored photo.
            if let Some(c) = career.as_ref().filter(|_| billboards_for != Some((world_now, photos_stored))) {
                let world = crate::packs::WORLDS[world_now];
                let mut applied = true;
                for b in crate::career::billboards(world) {
                    let photo = c.tier_unlocked(&b.tier).then(|| crate::photo_nis::load_career_photo(std::path::Path::new(CAREER_PHOTOS), b.slot)).flatten();
                    let shown = photo.is_some();
                    applied &= scene.district_texture_override(b.texture, photo.map(|p| crate::photo_nis::billboard_texture(&p, b.width, b.height)));
                    println!("PHOTO billboard {world} texture {} ({}, slot {}): {}", b.texture, b.challenge, b.slot, if shown { "career photo" } else { "the ad" });
                }
                if applied {
                    billboards_for = Some((world_now, photos_stored));
                }
            }
            let mut grade = grade.unwrap_or(vita_render::scene::Grade::IDENTITY);
            if let Some(matrix) = replay_look.filter(|_| playback.is_some()) {
                (grade.near, grade.far) = (matrix, matrix);
            }
            if let Some((near, far)) = photo_nis.as_ref().and_then(|n| n.grade()) {
                (grade.near, grade.far) = (near, far);
            }
            let white = reel_white.map_or(0.0, |(rising, t)| if rising { t } else { 1.0 - t } / crate::photo_nis::TRANSITION_SECONDS);
            // The whoosh: retail's bloom object takes the larger of the white and the presentation's screen fade.
            let bloom = if screen == Screen::Playing { white.max(staging.1) } else { 0.0 };
            if bloom != bloom_heard {
                crate::retail_audio::set_bloom(bloom);
                bloom_heard = bloom;
            }
            if reel_white.is_some() {
                let x = white;
                (grade.near, grade.far) = (crate::photo_nis::bloom(&grade.near, x), crate::photo_nis::bloom(&grade.far, x));
            }
            scene.set_grade(grade);
            let draw_started = Instant::now();
            match &dropper_frame {
                Some(d) => {
                    catalog_draws.instances(&mut scene, d, &mut catalog_instances);
                    catalog_draws.markers(d, &marker_camera, &mut marker_instances);
                    crate::dropper::hidden_spans(&piece_spans, &d.hidden, &mut hidden_spans);
                }
                None => {
                    catalog_instances.clear();
                    marker_instances.clear();
                    hidden_spans.clear();
                }
            }
            // The challenge's ribbons (a race's gates, a lesson's markers), with or without the Object Dropper.
            gate_placements.clear();
            {
                let s = shared.lock().unwrap();
                gate_placements.extend(s.challenge_ribbons.iter().chain(&s.challenge_own_ribbons).cloned());
                first_world_icon = gate_placements.len();
                gate_placements.extend_from_slice(&s.challenge_world_icons);
            }
            if !gate_placements.is_empty() {
                let group = crate::teleporter_icons::GateRibbons::group(&gate_placements);
                // Only the shapes on screen are meshed: reload when a placement needs one that is not.
                let keys: std::collections::BTreeSet<&str> = gate_placements.iter().map(|p| p.0.as_str()).collect();
                if !gate_tried || group.is_some_and(|g| gate_group.as_deref() != Some(g)) || keys.iter().any(|k| !gate_keys.contains(*k)) {
                    gate_keys = keys.iter().map(|k| (*k).to_owned()).collect();
                    gate_tried = true;
                    gate_group = group.map(str::to_owned);
                    let read = |p: &str| skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(p)).map_err(|e| e.to_string());
                    gate_ribbons = crate::teleporter_icons::GateRibbons::load(&read, group, &keys);
                    marker_set.1 = None;
                }
            }
            // The scene holds one marker set: the dropper's shapes first, the ribbons' after them.
            let editor = catalog_draws.marker_shapes();
            let gates = gate_ribbons.as_ref().filter(|_| !gate_placements.is_empty());
            let wanted = (editor.is_some(), gates.map(|_| gate_group.clone()));
            if wanted != marker_set {
                let mut meshes = editor.map_or_else(Vec::new, |e| e.meshes.clone());
                let mut colours = editor.map_or_else(Vec::new, |e| e.colours.clone());
                meshes.extend(gates.into_iter().flat_map(|g| g.meshes.iter().cloned()));
                colours.extend(gates.into_iter().flat_map(|g| g.colours.iter().cloned()));
                if meshes.is_empty() {
                    scene.unload_markers();
                } else {
                    scene.load_markers(&meshes, &colours);
                }
                marker_set = wanted;
            }
            if let (Some(g), Some((player, _))) = (gates, minimap_view) {
                // The free skate icons draw near the player only (the owner: not to cost frames). Their meshes stay
                // loaded, so walking in and out of range reloads nothing.
                let mut i = 0;
                gate_placements.retain(|p| {
                    i += 1;
                    i <= first_world_icon || player.distance(glam::Vec3::new(p.2[3][0], p.2[3][1], p.2[3][2])) < WORLD_ICON_RANGE
                });
                g.instances(&gate_placements, player, &marker_camera, &mut gate_instances);
                let (mesh, colour) = editor.map_or((0, 0), |e| (e.meshes.len(), e.colours.len()));
                marker_instances.extend(gate_instances.drain(..).map(|mut i| {
                    i.mesh += mesh;
                    i.colour += colour;
                    i
                }));
            }
            // A photo shows the world only: no spot markers, teleporter icons or called skaters' trails.
            if photo_nis.is_some() {
                marker_instances.clear();
                icon_instances.clear();
                trail_instances.clear();
            }
            // The park editor hides the player skater while it is open.
            let skater_shown = skinned && !dropper_frame.as_ref().is_some_and(|d| d.hide_skater);
            // The photo picker's Depth of Field.
            let blur = photo_nis.as_ref().and_then(|n| n.blur()).map(|(start, falloff, strength)| vita_render::focus::Blur { start, falloff, strength });
            scene.set_sun(settings.shadow.then(|| vita_render::cast::sun(crate::packs::WORLDS[world_now])));
            scene.draw_focused(&Frame { view_proj, eye, palette: if skater_shown { &palette } else { &[] }, props: &prop_instances, cars: &car_instances, npcs: &npcs, peds: &peds, hand_props: &hand_instances, icons: &icon_instances, trails: &trail_instances, catalog: &catalog_instances, markers: &marker_instances, hidden: &hidden_spans }, blur);
            // The photo: the held shot as drawn, before any HUD or screen, on its page (CP2 steps 3 to 5).
            // vitaGL's read gives the frame last shown, not this one: the menus and the picker are left out for a few
            // frames first, so the shot read back is the world alone (the owner saw the picker in the magazine photo).
            if photo_capture.is_some() && photo_composed.is_none() && photo_clean != 1 {
                photo_clean = if photo_clean == 0 { PHOTO_CLEAN_FRAMES } else { photo_clean - 1 };
            }
            let photo_ready = photo_composed.is_some() || photo_clean == 1;
            if let (Some(want), Some(_), true) = (photo_capture, photo_nis.as_ref(), photo_ready) {
                (photo_capture, photo_clean) = (None, 0);
                let started = Instant::now();
                if photo_composed.is_none() {
                    let mut rgba = Vec::new();
                    if vita_render::read_rgba(&mut rgba) {
                        let shot = crate::photo_nis::upright(rgba, math::WIDTH as u32, math::HEIGHT as u32);
                        let logo = photo_texts.0.as_deref().and_then(|k| fe_menus.team_logo_asset(k));
                        let sources = PageSources { fe: &fe_menus, logo, team: photo_texts.1.clone(), skater: photo_texts.2.clone() };
                        photo_composed = Some(match photo_page.as_ref().and_then(|(_, p)| p.as_ref()) {
                            Some(page) => crate::photo_nis::compose_page(&shot, page, &sources),
                            None => shot,
                        });
                    }
                }
                if let Some(photo) = photo_composed.as_ref() {
                    match want {
                        PhotoCapture::Magazine => {
                            apt.add_texture(&photo_key(skate_ui::fe::photo_host::MAGAZINE_PHOTO_ASSET), photo.width, photo.height, &photo.data);
                            fe_menus.show_magazine();
                        }
                        PhotoCapture::Store => {
                            let (challenge, slot) = photo_page.as_ref().map_or((String::new(), 0), |(c, p)| (c.clone(), p.as_ref().map_or(0, |p| p.slot)));
                            match crate::photo_nis::save_career_photo(std::path::Path::new(CAREER_PHOTOS), slot, &challenge, photo) {
                                Ok(Some(file)) => {
                                    println!("PHOTO career photo {}", file.display());
                                    photos_stored += 1;
                                }
                                Ok(None) => println!("PHOTO {challenge}: slot 0, not stored"),
                                Err(e) => println!("PHOTO career photo not stored: {e}"),
                            }
                        }
                    }
                    println!("PHOTO {want:?} {} x {} in {} ms", photo.width, photo.height, started.elapsed().as_millis());
                }
            }
            if staging.1.max(shows.black()) > 0.0 {
                draw_fade(&mut apt, staging.1.max(shows.black()));
            }
            draw_at = Some((draw_started, Instant::now()));
            if scene_log.elapsed() >= Duration::from_secs(10) {
                scene_log = Instant::now();
                let extra = scene.take_extra_times();
                if let Some(p) = scene.take_pass_times() {
                    println!(
                        "SCENE ms/frame (draws): world {:.2} ({:.0}), props {:.2} ({:.0}), cars {:.2} ({:.0}), peds {:.2} ({:.0}), skaters and the rest {:.2} ({:.0})",
                        p[0].0, p[0].1, p[1].0, p[1].1, p[2].0, p[2].1, p[3].0, p[3].1, p[4].0, p[4].1
                    );
                    let (calls, batches, verts, build, upload, drawn) = apt.take_stats();
                    println!("APT_DRAW over 10 s: {calls} calls, {batches} batches, {verts} vertices; build {build:.0} ms, upload {upload:.0} ms, GL calls {drawn:.0} ms");
                    println!("SCENE_EXTRA ms/frame: npc skaters {:.2}, icons {:.2}, markers (ribbons) {:.2}", extra[0], extra[1], extra[2]);
                }
            }
            // Without room for the capture the scene goes on being drawn behind the menu; tried again every 2 s.
            if freeze && !frozen_ready && frozen_rest >= FROZEN_REST && paused_frames >= FREEZE_AFTER_FRAMES {
                let started = Instant::now();
                let mut screen = crate::alloc::SCRATCH.lock().unwrap();
                if vita_render::read_rgba(&mut screen) {
                    // Save Park's picture: the park as the pause menu froze it.
                    park_picture = Some(crate::parks::picture(&screen, math::WIDTH as usize, math::HEIGHT as usize));
                    frozen_ready = apt.refill_texture(FROZEN_WORLD, math::WIDTH as u32, math::HEIGHT as u32, &screen);
                    let free = [0, 1, 2, 3].map(|pool| unsafe { vita_render::vgl::vglMemFree(pool) } >> 10);
                    println!("pause: world captured in {:.1} ms; GPU memory free KiB: vram {}, ram {}, slow {}, budget {}", started.elapsed().as_secs_f32() * 1000.0, free[0], free[1], free[2], free[3]);
                } else {
                    println!("pause: no room to capture the world");
                    // Tried again some frames later.
                    paused_frames = 0;
                    frozen_rest = 0;
                }
            }
            }
            if photo_request {
                // The picture without the editor's panels.
                let text = match crate::session_replay::save_photo(vita_render::screenshot_bmp()) {
                    Ok(name) => format!("Photo saved: {name}"),
                    Err(e) => format!("Photo failed: {e}"),
                };
                photo_note = Some((text, Instant::now()));
            }
            stats.draws = scene.last_draws;
            if let Some(m) = &mut marker {
                m.advance();
            }
            // A boot flow movie, full screen under the menus' layer (its skip prompt is the menus' fmv_popup).
            boot_movie.draw();
            // Open over the pause menu, or its outro over the game; the controller glyphs its prompts leave to us.
            let fe_glyphs = if photo_clean > 0 { Vec::new() } else { fe_menus.draw(&mut apt) };
            if free_play.changing() {
                draw_fade(&mut apt, free_play.fade());
            }
            let icons: Vec<_> = fe_glyphs
                .iter()
                .filter_map(|(name, [x, y, w, h])| crate::button_icons::Icon::of(name).map(|icon| crate::button_icons::draw(icon, *x, *y, w.min(*h))))
                .collect();
            apt.draw(&icons);
            replay_glyphs = Vec::new();
            // The menus' plates (L, R, the touch zones, the D-pad...) are drawn with the replay screens' (next overlay).
            replay_glyphs.extend(fe_glyphs);
            if screen == Screen::Replay && retail_replay {
                // The retail screen, its help and the Finished popup drew with the menus (their glyphs came with them).
                let icons: Vec<_> = replay_glyphs
                    .iter()
                    .filter_map(|(name, [x, y, w, h])| crate::button_icons::Icon::of(name).map(|icon| crate::button_icons::draw(icon, *x, *y, w.min(*h))))
                    .collect();
                apt.draw(&icons);
            } else if screen != Screen::Replay {
                help_open = false;
            }
            if screen != Screen::Replay {
                // The retail replay screen closes with the replay; the next one starts with the first help page.
                if retail_replay {
                    fe_menus.replay(None, frame_dt, &[0.0; 24]);
                }
                retail_replay = false;
                help_turns = 0;
                finish_popup = false;
            }
            // The gameplay HUD (score, trick line, meter, minimap) is not drawn while the Object Dropper is open, nor under the
            // boot flow's screens. A running challenge's HUD stays: the park lessons' hints are read in the dropper.
            let dropper_open = dropper_frame.as_ref().is_some_and(|d| d.view.is_some());
            // Nor under the photo NIS and its picker (display_photo hides the HUD).
            if screen == Screen::Playing && !fe_menus.loading_screen() && !boot_flow.covers() && !nis.showing() && !shows.busy() && photo_nis.is_none() && reel_pending.is_none() {
                if !dropper_open {
                    if let Some(m) = &mut marker {
                        // Retail adds the two (827EDE58): the marker's return and the out of bounds static, 1 at most.
                        m.draw_dissolve((marker_view.progress + oob_static).min(1.0));
                    }
                    retail.draw(&mut apt);
                }
                // Coach Frank's hints name buttons: the Vita's icons over their slots, as the menus' prompts.
                let mut hint_prompts = Vec::new();
                challenge_hud.draw(&mut apt, &mut hint_prompts);
                for (name, rect) in &mut hint_prompts {
                    *name = crate::fe_menus::glyph_name(name);
                    if let Some(icon) = crate::button_icons::Icon::of(name) {
                        apt.draw(&[crate::button_icons::draw(icon, rect[0], rect[1], rect[2].min(rect[3]))]);
                    }
                }
                // The plates and the stick letters go with the next overlay, as the menus' do.
                replay_glyphs.extend(hint_prompts);
                if let Some(m) = meter.as_mut().filter(|_| !dropper_open) {
                    if m.frame(&if settings.manual_meter { manual_view } else { Default::default() }) {
                        m.draw(&mut apt);
                    } else {
                        println!("manual meter off: script error");
                        meter = None;
                    }
                }
                if let (Some(m), Some((player, forward))) = (minimap.as_mut().filter(|_| !dropper_open), minimap_view) {
                    // The list is rebuilt twice a second, not every frame (a string and a career lookup per challenge); a
                    // race's gates change as they are passed, so it is built every frame while they show.
                    let (gates, running) = {
                        let sh = shared.lock().unwrap();
                        (!sh.challenge_gate_icons.is_empty(), sh.challenge_running.is_some())
                    };
                    icons_age += 1;
                    if gates || running != icons_running || icons_age >= ICONS_REBUILD {
                        (icons_age, icons_running) = (0, running);
                        gate_icons.clear();
                        // A race's gate icons: the career's `race_gate` / `race_spotgate` records name the textures.
                        if let Some(c) = career.as_ref() {
                            let records = &c.host.tables.map_icons;
                            for g in shared.lock().unwrap().challenge_gate_icons.iter() {
                                let rules = skate_core::challenges::race::GateIcons::default();
                                let record = if g.finish { &rules.checkpoint } else { &rules.gate };
                                if let Some(r) = skate_data::challenge_map::map_icon(records, record) {
                                    gate_icons.push(skate_core::minimap::Icon { id: g.id.clone(), texture: r.texture.clone(), position: g.position, angle: 0.0,
                                        scale: 1.0, fade: true, max_distance: r.max_distance, colour: [1.0; 4] });
                                }
                            }
                        }
                        // Phase 5 CM3a: the world's challenges the career has open (retail's MiniMapManager holds one icon per challenge of its list).
                        // Hidden while one runs (a race shows its gates). The type to icon table is inferred from the icon names.
                        {
                            let sh = shared.lock().unwrap();
                            if sh.challenge_running.is_none() && !free_play.on {
                                for l in sh.challenge_listings.iter() {
                                    let Some(position) = l.position.filter(|_| career.as_ref().is_some_and(|c| c.on_minimap(&l.id, l.otl))) else { continue };
                                    let status = career.as_ref().and_then(|c| c.host.challenge_record(&l.id).0);
                                    let Some(texture) = challenge_icon(l, status) else { continue };
                                    gate_icons.push(skate_core::minimap::Icon { id: format!("challenge:{}", l.id), texture: texture.to_owned(), position,
                                        angle: 0.0, scale: 1.0, fade: true, max_distance: 110.0, colour: [1.0; 4] });
                                }
                            }
                        }
                    }
                    if m.frame(frame_dt, settings.minimap, player, forward, &called_positions, &gate_icons) {
                        m.draw(&mut apt);
                    } else {
                        println!("minimap off: script error");
                        minimap = None;
                    }
                }
                if settings.trick_analyzer && !dropper_open {
                    if let Some(a) = &mut analyzer {
                        if a.frame(&score_view) {
                            a.draw(&mut apt);
                        } else {
                            println!("trick analyzer off: script error");
                            analyzer = None;
                        }
                    }
                }
                if let Some(m) = marker.as_mut().filter(|_| !dropper_open) {
                    // The phone's music rows: while a song plays (retail `GetPhoneListCanShowMusicOption`, 8249C078).
                    let music = soundtrack.audible() && !settings.controls.dpad_bumpers;
                    if marker_view.visible {
                        m.lay_rows(fe_menus.phone_text(), in_skate_park, music, photographer_armed);
                    }
                    m.draw_panel(&mut apt, &marker_view, in_skate_park, music, photographer_armed);
                }
            }
            // The Object Dropper's status line when its retail screen is not in this install.
            if let Some(d) = dropper_frame.as_ref().filter(|d| d.view.is_some() && !fe_menus.object_dropper_open()) {
                let m = d.meter;
                gfx.text(12.0, 500.0, 1.0, if m.warning { YELLOW } else { WHITE }, &format!(
                    "OBJECT DROPPER {:?}  terrain {:.0}%+{:.0}%  props {:.0}%+{:.0}%",
                    d.mode, m.terrain[0] * 100.0, m.terrain[1] * 100.0, m.props[0] * 100.0, m.props[1] * 100.0
                ));
            }
            let damaged = crate::packs::DAMAGED.lock().unwrap().clone();
            if let Some(problem) = damaged.or_else(|| pack_error.clone()).or_else(|| binding_error.clone()).or_else(|| retail.failure().map(|e| format!("retail HUD off: {e}")))
                .or_else(|| fe_menus.failure().map(|e| format!("retail menus off: {e}"))) {
                gfx.text(12.0, 530.0, 1.0, RED, &lab::truncate(&problem, 110));
            }
            // The text and the button plates too: they are a frame behind the menus, so the first clean frame still had the
            // picker's (the owner saw rL, rR and the D-pads in the magazine photo; the read gives the frame three back).
            if photo_clean > 0 {
                gfx.clear();
            }
            gfx.draw();
            let cpu_us = frame_start.elapsed().as_micros() as u64;
            stats.cpu_us_sum += cpu_us;
            let mut frame_parts = None;
            if let (Some(world), Some((draw_start, draw_end))) = (world_at, draw_at) {
                let us = |d: Duration| d.as_micros() as u64;
                let parts = [
                    us(world - frame_start),
                    us(draw_start - world).saturating_sub(stream_us),
                    stream_us,
                    us(draw_end - draw_start),
                    us(draw_end.elapsed()),
                ];
                for (sum, part) in stats.parts_us.iter_mut().zip(parts) {
                    *sum += part;
                }
                stats.parts_frames += 1;
                frame_parts = Some(parts);
                if cpu_us > 45_000 {
                    println!("SLOW_FRAME {:.1} ms: before the world {:.1}, world prep {:.1}, streamer {:.1}, scene draw {:.1}, after {:.1}",
                        cpu_us as f32 / 1000.0, parts[0] as f32 / 1000.0, parts[1] as f32 / 1000.0, parts[2] as f32 / 1000.0, parts[3] as f32 / 1000.0, parts[4] as f32 / 1000.0);
                }
            }
            if cpu_us > stats.cpu_max_us {
                (stats.cpu_max_us, stats.stream_at_max_us) = (cpu_us, stream_us);
            }
            // A late frame is the one before this: its interval, parts and swap wait go to the LATE line.
            let interval = frame_start - prev_frame;
            if interval > Duration::from_millis(20) {
                stats.gaps += 1;
                if let Some((parts, cpu, swap)) = stats.last_frame.filter(|_| interval < Duration::from_millis(100)) {
                    let interval = interval.as_micros() as u64;
                    let times = [interval, parts[0], parts[1], parts[2], parts[3], parts[4], swap, interval.saturating_sub(cpu + swap)];
                    for (sum, t) in stats.late_us.iter_mut().zip(times) {
                        *sum += t;
                    }
                    stats.late_frames += 1;
                }
            }
            let swap_started = Instant::now();
            vita_render::swap(fe_menus.keyboard_running());
            let swap_us = swap_started.elapsed().as_micros() as u64;
            stats.swap_us += swap_us;
            stats.last_frame = frame_parts.map(|parts| (parts, cpu_us, swap_us));
        }
        stats.frame(&info);
    }
    settings.save();
    crate::career_stats_file::save(&shared.lock().unwrap().career);
    crate::progression::save(&shared.lock().unwrap().progression);
    if let Some(c) = career.as_mut() {
        let brand = shared.lock().unwrap().progression.brand;
        c.save(&brand);
    }
    {
        let s = shared.lock().unwrap();
        if s.skaters_changed {
            crate::skaters::save(&s.skaters);
        }
    }
    stats.log_heap(0);
    println!("quit, exiting");
    // Let PrincessLog send the last line before the process goes away.
    std::thread::sleep(Duration::from_millis(300));
    unsafe { vitasdk_sys::sceKernelExitProcess(0) };
    unreachable!()
}

/// The keyboard's callback for a teammate's name.
const TEAMMATE_NAME: &str = "teammate.name";

/// The record the customisation edits on `slot`: the player's, or the teammate's (the stock skater until it has one).
fn slot_record(s: &Shared, slot: usize) -> Option<skate_core::skater_record::SkaterRecord> {
    if slot == 0 {
        return s.player.clone();
    }
    s.skaters.get(slot).cloned().flatten().or_else(|| crate::cas_look::default_record().map_err(|e| println!("CAREER no stock skater: {e}")).ok())
}

/// The skater drawn as `record` (`in_game`: the game's materials, else the shop's clean ones).
fn show_look(scene: &mut vita_render::scene::Scene, builder: &mut Option<crate::cas_look::Builder>, record: &skate_core::skater_record::SkaterRecord, in_game: bool) {
    let Some(builder) = builder.as_mut() else { return };
    match builder.assemble(&crate::cas_look::read, record, in_game) {
        Ok(look) => {
            scene.load_look(&look.skater, &look.uv1, &look.opacity, &look.lighting, &look.decals);
            scene.set_decal_rows(skate_core::cac::decal_rows_of(record));
        }
        Err(e) => println!("CAC look not built: {e}"),
    }
}

/// Frames of the photo NIS, for its once-a-second log line.
/// The frames drawn without the menus before a photo capture reads the screen.
const PHOTO_CLEAN_FRAMES: u8 = 5;
static PHOTO_LOG_FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// What the next world draw is read back for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PhotoCapture {
    Magazine,
    Store,
}

/// Where the career photos are kept.
const CAREER_PHOTOS: &str = "ux0:data/SKATEVITA/career-photos";

/// The magazine page's pictures, logo, texts and font from the menu set (photo_compose's sources, upstream).
struct PageSources<'a> {
    fe: &'a crate::fe_menus::FeMenus,
    logo: Option<String>,
    team: String,
    skater: String,
}

impl skate_core::challenges::photo_effects::Sources for PageSources<'_> {
    fn texture(&self, name: &str) -> Option<skate_core::challenges::photo_effects::Rgba> {
        self.fe.asset_rgba(name)
    }
    fn team_logo(&self) -> Option<skate_core::challenges::photo_effects::Rgba> {
        self.logo.as_deref().and_then(|a| self.fe.asset_rgba(a))
    }
    fn text(&self, op: &str) -> Option<String> {
        match op {
            "brand_team" => Some(self.team.clone()),
            "brand_teammate" => Some(self.skater.clone()),
            _ => None,
        }
    }
    // NOT RETAIL YET: futuraoverprint (font 2) and debug (3) draw in futuraheavy.
    fn font(&self, _name: &str) -> Option<skate_core::challenges::photo_effects::BitmapFont> {
        self.fe.page_font()
    }
}

fn photo_key(name: &str) -> String {
    format!("{}{name}", skate_ui::fe::image_renderer_host::ASSET_TEXTURE_PREFIX)
}

/// The head shot of `record` into the texture `asset/<name>`: its look is loaded and drawn off screen with the
/// customisation's head camera. The caller puts the player's look back.
#[allow(clippy::too_many_arguments)]
fn take_photo(apt: &mut vita_render::apt::Apt, scene: &mut Scene, builder: &mut Option<crate::cas_look::Builder>, binding: &mut Binding, rig_names: &[String], data: &skate_core::cac::CacData,
              record: &skate_core::skater_record::SkaterRecord, name: &str) {
    const SIZE: u32 = 256;
    let Some(preview) = data.portrait(record) else { return };
    let mut stage = crate::cac_preview::Stage::default();
    stage.update(&preview, 0.0, &crate::cas_look::read);
    let Some(v) = stage.view(&preview, rig_names) else { return };
    let mut palette = Vec::new();
    binding.cheats = Default::default();
    binding.palette(&v.snapshot, &v.snapshot, 1.0, &mut palette);
    // Square, and mirrored vertically (a texture's first drawn row is its bottom).
    let flip = Mat4::from_scale(Vec3::new(math::WIDTH as f32 / math::HEIGHT as f32, -1.0, 1.0));
    let view_proj = flip * math::projection_far(v.fov.unwrap_or(1.0), 100.0) * math::view(v.camera);
    let frame = Frame { view_proj, eye: v.camera.w_axis.truncate(), palette: &palette, props: &[], cars: &[], npcs: &[], peds: &[], hand_props: &[], icons: &[], trails: &[], catalog: &[], markers: &[], hidden: &[] };
    show_look(scene, builder, record, false);
    apt.render_texture(&photo_key(name), SIZE, SIZE, || scene.draw_skater_mirrored(&frame, [0.16, 0.17, 0.2]));
}

fn volume(settings: &Settings) -> f32 {
    f32::from(settings.volume) / 10.0
}

/// Start pressed in a park editor: the pause menu opens once the editor and its screen are gone.
static PAUSE_AFTER_DROPPER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One frame's buttons on the current screen. Returns whether the settings changed.
fn handle_input(
    screen: &mut Screen,
    menus: &mut Menus,
    settings: &mut Settings,
    s: &mut Shared,
    held: u32,
    pressed: u32,
    quit: &mut bool,
    boot: bool,
    fe_fade: f32,
) -> bool {
    // Select + Triangle on any menu: the retail crossbar or the plain menus.
    if matches!(*screen, Screen::Main | Screen::Pause | Screen::Settings { .. }) && held & sce::SELECT != 0 && pressed & sce::TRIANGLE != 0 {
        settings.retail_menus = !settings.retail_menus;
        return true;
    }
    // Select + Square on the pause menu: replay the last minute.
    if *screen == Screen::Pause && held & sce::SELECT != 0 && pressed & sce::SQUARE != 0 && crate::session_replay::RECORDER.lock().unwrap().len() > 1 {
        *screen = Screen::Replay;
        return false;
    }
    match *screen {
        Screen::Loading | Screen::Replay => false,
        Screen::Playing => {
            // Select alone (a tap, no other button during it): the replay, as in the retail game.
            use std::sync::atomic::{AtomicU8, Ordering};
            // 0 up, 1 down and clean, 2 down and used in a chord.
            static SELECT: AtomicU8 = AtomicU8::new(0);
            let state = SELECT.load(Ordering::Relaxed);
            if held & sce::SELECT != 0 {
                let used = pressed & !sce::SELECT != 0 || (state == 0 && held & !sce::SELECT != 0);
                SELECT.store(if used || state == 2 { 2 } else { 1 }, Ordering::Relaxed);
            } else {
                SELECT.store(0, Ordering::Relaxed);
                // In the Object Dropper, Select is the editor's (Properties): no instant replay.
                // Retail `825EB998` also refuses while the front end's fader shows (alpha above 0: `825D5E90` /
                // `825E8A08`; upstream PR #52 `587dcadb`).
                if state == 1 && !AUTOPLAY && s.dropper_screen.is_none() && fe_fade <= 0.0 && crate::session_replay::RECORDER.lock().unwrap().len() > 1 {
                    *screen = Screen::Replay;
                    return false;
                }
            }
            // The open world's Object Dropper (FE 0x37) keeps Start: no pause menu while it is open (owner, checked in
            // retail); in a park Start closes the editor first, then the pause menu opens (`825CB440`).
            let world_dropper = s.dropper_screen.as_ref().is_some_and(|f| f.world);
            // In a park editor Start first closes the editor; the pause menu opens once its screen is gone.
            if pressed & sce::START != 0 && !world_dropper && s.dropper_screen.is_some() && held & sce::SELECT == 0 && !AUTOPLAY {
                s.dropper_close = true;
                PAUSE_AFTER_DROPPER.store(true, Ordering::Relaxed);
                return false;
            }
            if PAUSE_AFTER_DROPPER.load(Ordering::Relaxed) && s.dropper_screen.is_none() && !s.dropper_screen_loaded {
                PAUSE_AFTER_DROPPER.store(false, Ordering::Relaxed);
                *screen = Screen::Pause;
                crate::session_replay::refresh_list();
                menus.cursors[1] = 0;
                menus.world = s.world_loaded;
                return false;
            }
            if pressed & sce::START != 0 && !world_dropper {
                if held & sce::SELECT != 0 {
                    settings.debug_hud = !settings.debug_hud;
                    return true;
                }
                if !AUTOPLAY {
                    *screen = Screen::Pause;
                    crate::session_replay::refresh_list();
                    menus.cursors[1] = 0;
                    menus.world = s.world_loaded;
                }
            }
            false
        }
        Screen::Calibration { .. } => {
            if pressed & sce::START != 0 {
                *screen = screen.parent();
            } else if held & sce::SELECT != 0 && pressed & sce::CIRCLE != 0 {
                s.reset = true;
            }
            false
        }
        Screen::Controls { .. } => {
            if pressed & (sce::START | sce::CIRCLE | sce::CROSS) != 0 {
                *screen = screen.parent();
            }
            false
        }
        Screen::Main | Screen::Pause | Screen::Settings { .. } => {
            let (slot, mut m, actions) = build_menu(*screen, s, settings, menus.world);
            m.cursor = menus.cursors[slot].min(m.rows.len() - 1);
            let input = m.input(pressed);
            menus.cursors[slot] = m.cursor;
            let (action, step) = match input {
                menu::Input::None => return false,
                menu::Input::Back => {
                    if *screen != Screen::Main {
                        *screen = screen.parent();
                    }
                    return false;
                }
                menu::Input::Choose(i) => (actions[i], 1),
                menu::Input::Change(i, step) => (actions[i], step),
            };
            let chosen = matches!(input, menu::Input::Choose(_));
            let paused = *screen != Screen::Main;
            let toggle = |b: &mut bool| *b = !*b;
            match action {
                Action::Skate | Action::Park if chosen && boot && !paused => {}
                Action::Skate | Action::Park if chosen => {
                    // (Re)load when another park is selected or the last load failed.
                    *screen = Screen::Playing;
                    if menus.world != s.world_loaded || s.error.is_some() && !s.loading {
                        s.world = menus.world;
                        s.reload = true;
                        settings.world = menus.world as u8;
                        return true;
                    }
                }
                Action::Park => {
                    menus.world = (menus.world as i32 + step).rem_euclid(WORLDS.len() as i32) as usize;
                }
                Action::Replay if chosen => {
                    menus.replay_request = Some(menus.replay);
                }
                Action::Replay => {
                    let n = crate::session_replay::choices().len() as i32;
                    menus.replay = (menus.replay as i32 + step).rem_euclid(n) as usize;
                    REPLAY_CHOICE.store(menus.replay, std::sync::atomic::Ordering::Relaxed);
                }
                Action::Resume => {
                    menus.world = s.world_loaded;
                    *screen = Screen::Playing;
                }
                Action::Respawn => {
                    s.respawn = true;
                    *screen = Screen::Playing;
                }
                Action::Difficulty => {
                    settings.difficulty = settings.difficulty.next();
                    if step < 0 {
                        settings.difficulty = settings.difficulty.next();
                    }
                    return true;
                }
                Action::Physics => {
                    toggle(&mut settings.fast_physics);
                    return true;
                }
                Action::AiSkaters => {
                    toggle(&mut settings.ai_skaters);
                    return true;
                }
                Action::Pedestrians => {
                    let n = crate::settings::PEDESTRIANS.len() as u8;
                    settings.pedestrians = if step < 0 { (settings.pedestrians + n - 1) % n } else { (settings.pedestrians + 1) % n };
                    return true;
                }
                Action::Traffic => {
                    let n = crate::settings::TRAFFIC.len() as u8;
                    settings.traffic = if step < 0 { (settings.traffic + n - 1) % n } else { (settings.traffic + 1) % n };
                    return true;
                }
                Action::Controls => *screen = Screen::Controls { paused },
                Action::Calibration => *screen = Screen::Calibration { paused },
                Action::Settings => {
                    menus.cursors[2] = 0;
                    *screen = Screen::Settings { paused };
                }
                Action::MainMenu => {
                    menus.cursors[0] = 0;
                    *screen = Screen::Main;
                }
                Action::Quit => *quit = true,
                Action::RearTouch => {
                    toggle(&mut settings.controls.rear_touch_bumpers);
                    return true;
                }
                Action::DpadBumpers => {
                    toggle(&mut settings.controls.dpad_bumpers);
                    return true;
                }
                Action::FrontTouch => {
                    toggle(&mut settings.controls.front_touch_thumbs);
                    return true;
                }
                Action::Volume => {
                    settings.volume = if chosen {
                        (settings.volume + 1) % 11
                    } else {
                        (i32::from(settings.volume) + step).clamp(0, 10) as u8
                    };
                    return true;
                }
                Action::DebugHud => {
                    toggle(&mut settings.debug_hud);
                    return true;
                }
                Action::Audio => {
                    toggle(&mut settings.retail_audio);
                    return true;
                }
                Action::Shadow => {
                    toggle(&mut settings.shadow);
                    return true;
                }
                Action::PropSounds => {
                    toggle(&mut settings.prop_sounds);
                    return true;
                }
                Action::Camera => {
                    toggle(&mut settings.camera_high);
                    return true;
                }
                Action::ManualMeter => {
                    toggle(&mut settings.manual_meter);
                    return true;
                }
                Action::TrickAnalyzer => {
                    toggle(&mut settings.trick_analyzer);
                    return true;
                }
                Action::MenuStyle => {
                    toggle(&mut settings.retail_menus);
                    return true;
                }
                Action::Back => *screen = screen.parent(),
                Action::Skate => {}
            }
            false
        }
    }
}

/// Starts (or resumes) play; loads another park when one is selected or the last load
/// failed. Returns whether the settings changed (the selected park is saved).
/// The worlds of the retail pause menu's lists (`vita_menus`): the parks, the districts, then Skate School and the
/// course (the crossbar's column holds six rows).
fn menu_worlds() -> crate::vita_menus::Worlds {
    let at = |name: &str| WORLDS.iter().position(|w| *w == name).unwrap_or(0);
    let list = |names: &[(&'static str, &'static str)]| names.iter().map(|(w, label)| (at(w), *label)).collect();
    crate::vita_menus::Worlds {
        parks: list(&[
            ("StartPark", "Start Park"),
            ("MegaPark", "Mega Park"),
            ("BlackBoxPark", "Black Box"),
            ("IndustrialSkatePark", "Industrial Park"),
            ("DownTownSkatePark", "Downtown Park"),
            ("MaloofMoneyCup", "Maloof Cup"),
        ]),
        districts: list(&[("Industrial", "Industrial"), ("University", "University"), ("DownTown", "Downtown")]),
        training: list(&[("SkateSchool", "Skate School"), ("Course", "Course")]),
    }
}

/// The browser's items for the saved parks, their pictures given to the menus' renderer as `memcard/10/<index>`
/// (what `Game.ImageRenderer_MemcardLoad(10, index, slot)` draws).
fn park_items(apt: &mut vita_render::apt::Apt, parks: &[crate::parks::Entry]) -> Vec<skate_ui::fe::browser_host::BrowserItem> {
    let kind = skate_ui::fe::browser_host::PARK_PICTURE;
    parks
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let key = format!("{}{kind}/{i}", skate_ui::fe::image_renderer_host::MEMCARD_TEXTURE_PREFIX);
            apt.remove_texture(&key);
            let picture = crate::parks::read_picture(e).map(|(w, h, rgba)| apt.add_texture(&key, w, h, &rgba)).map(|_| i as u32);
            skate_ui::fe::browser_host::BrowserItem { name: e.name.clone(), date: crate::parks::date_text(e.saved), picture }
        })
        .collect()
}

/// Loads a saved park (My Parks): its world first when another is loaded, then the park laid over it (the simulation
/// waits for the load); the menus close. True when the menus are left.
fn load_park(
    entry: &crate::parks::Entry,
    s: &mut Shared,
    menus: &mut Menus,
    screen: &mut Screen,
    settings: &mut Settings,
    fe_menus: &mut crate::fe_menus::FeMenus,
    changed: &mut bool,
) -> bool {
    let bytes = match crate::parks::read(entry) {
        Ok(b) => b,
        Err(e) => {
            println!("park load: {e}");
            return false;
        }
    };
    let Some(w) = WORLDS.iter().position(|w| w.eq_ignore_ascii_case(&entry.map)) else {
        println!("park load: no world {} on the Vita", entry.map);
        return false;
    };
    println!("park load: {} on {}", entry.name, entry.map);
    s.park_load = Some(bytes);
    menus.world = w;
    fe_menus.close();
    *changed |= start_playing(screen, menus, settings, s);
    true
}

/// New Park: lays a Park Setup template on its lot (its world loads first, then the sim lays it; retail 825D26C8 resets
/// the park and loads the template world, flow message 0x76). The skater starts on the board, no editor (owner, on retail).
fn load_template(
    template: &crate::parks::Template,
    s: &mut Shared,
    menus: &mut Menus,
    screen: &mut Screen,
    settings: &mut Settings,
    fe_menus: &mut crate::fe_menus::FeMenus,
    changed: &mut bool,
) -> bool {
    let Some(w) = WORLDS.iter().position(|w| w.eq_ignore_ascii_case(&template.map)) else {
        println!("new park: no world {} on the Vita", template.map);
        return false;
    };
    println!("new park: {} on {}", template.world, template.map);
    s.park_template = Some(template.world.clone());
    menus.world = w;
    fe_menus.close();
    *changed |= start_playing(screen, menus, settings, s);
    true
}

/// The save wheel stays up at least this long (NOT RETAIL: ours; the Vita's writes take a fraction of retail's).
const SAVE_TAG_AT_LEAST: std::time::Duration = std::time::Duration::from_millis(1500);

/// The parks with a skate.Park layout (Phase 2's Fullparks): they start the skater at their spawner.
const SKATE_PARKS: [&str; 4] = ["StartPark", "MegaPark", "IndustrialSkatePark", "DownTownSkatePark"];

/// The world a career graph's district key names (the Vita's world list); None for a district it does not have.
fn district_map(district: &str) -> Option<&'static str> {
    Some(match district {
        "dist_skateschool" => "SkateSchool",
        "dist_university" => "University",
        "dist_downtown" => "DownTown",
        "dist_industrial" => "Industrial",
        "dist_maloofmoneycup" => "MaloofMoneyCup",
        PROGRESSION_PARK => "StartPark",
        _ => return None,
    })
}

/// The start park as the career's first park films find it: the StartPark under this layout.
const PROGRESSION_PARK: &str = "dist_startpark_progression";

/// Where a career graph's trip ends: the world's index and the place (the pack's; without it a teleporter's exit there).
fn graph_exit(career: &crate::career::Career, teleporters: &crate::teleporters::Teleporters, locator: &str, district: &str) -> Option<(usize, [[f32; 4]; 4])> {
    let map = district_map(district)?;
    let (matrix, from) = match career.spot(locator) {
        Some(m) => (m, locator),
        None => {
            let exit = teleporters.exit_for(locator, map).filter(|e| e.map.eq_ignore_ascii_case(map))?;
            (exit.matrix, exit.locator.as_str())
        }
    };
    println!("CAREER trip to {map} ({from}; asked {locator} in {district})");
    Some((WORLDS.iter().position(|w| w.eq_ignore_ascii_case(map))?, matrix))
}

fn start_playing(screen: &mut Screen, menus: &Menus, settings: &mut Settings, s: &mut Shared) -> bool {
    *screen = Screen::Playing;
    if menus.world != s.world_loaded || s.error.is_some() && !s.loading {
        s.world = menus.world;
        s.reload = true;
        settings.world = menus.world as u8;
        return true;
    }
    false
}

/// A menu screen's rows and their actions, and the index of its remembered cursor.
fn build_menu(screen: Screen, s: &Shared, settings: &Settings, world: usize) -> (usize, Menu, Vec<Action>) {
    let on = |b: bool| if b { "on" } else { "off" };
    let park = || {
        let name = WORLDS[world];
        if world == s.world_loaded && s.error.is_none() { name.to_owned() } else { format!("{name} *") }
    };
    let replay_choice = || {
        let choices = crate::session_replay::choices();
        choices[REPLAY_CHOICE.load(std::sync::atomic::Ordering::Relaxed).min(choices.len() - 1)].clone()
    };
    let (slot, title, rows) = match screen {
        Screen::Main => (0, "Skate Vita", vec![
            (Row::action("Skate"), Action::Skate),
            (Row::choice("Park", park()), Action::Park),
            (Row::choice("Difficulty", settings.difficulty.label()), Action::Difficulty),
            (Row::choice("Physics", if settings.fast_physics { "Fast" } else { "Retail" }), Action::Physics),
            (Row::action("Controls"), Action::Controls),
            (Row::action("Stick calibration"), Action::Calibration),
            (Row::action("Settings"), Action::Settings),
            (Row::action("Quit"), Action::Quit),
        ]),
        Screen::Pause => (1, "Paused", vec![
            (Row::action("Resume"), Action::Resume),
            (Row::action("Respawn"), Action::Respawn),
            (Row::choice("Replay editor", replay_choice()), Action::Replay),
            (Row::choice("Park", park()), Action::Park),
            (Row::choice("Difficulty", settings.difficulty.label()), Action::Difficulty),
            (Row::choice("Physics", if settings.fast_physics { "Fast" } else { "Retail" }), Action::Physics),
            (Row::action("Controls"), Action::Controls),
            (Row::action("Settings"), Action::Settings),
            (Row::action("Main menu"), Action::MainMenu),
            (Row::action("Quit"), Action::Quit),
        ]),
        _ => {
            let c = &settings.controls;
            (2, "Settings", vec![
                (Row::choice("Rear touch = LB/RB", on(c.rear_touch_bumpers)), Action::RearTouch),
                (Row::choice("D-pad L/R = LB/RB", on(c.dpad_bumpers)), Action::DpadBumpers),
                (Row::choice("Front touch = L3/R3", on(c.front_touch_thumbs)), Action::FrontTouch),
                (Row::choice("Volume", settings.volume.to_string()), Action::Volume),
                (Row::choice("Camera angle", if settings.camera_high { "High" } else { "Low" }), Action::Camera),
                (Row::choice("Traffic", settings.traffic_label()), Action::Traffic),
                (Row::choice("AI skaters", on(settings.ai_skaters)), Action::AiSkaters),
                (Row::choice("Pedestrians", settings.pedestrians_label()), Action::Pedestrians),
                (Row::choice("Trick analyzer", on(settings.trick_analyzer)), Action::TrickAnalyzer),
                (Row::choice("Manual meter", on(settings.manual_meter)), Action::ManualMeter),
                (Row::choice("Audio", if settings.retail_audio { "Retail" } else { "Synth" }), Action::Audio),
                (Row::choice("Prop sounds", on(settings.prop_sounds)), Action::PropSounds),
                (Row::choice("Skater shadow", on(settings.shadow)), Action::Shadow),
                (Row::choice("Debug overlay", on(settings.debug_hud)), Action::DebugHud),
                (Row::choice("Menu style", if settings.retail_menus { "Retail" } else { "Plain" }), Action::MenuStyle),
                (Row::action("Back"), Action::Back),
            ])
        }
    };
    let mut menu = Menu::new(title);
    let (rows, actions) = rows.into_iter().unzip();
    menu.rows = rows;
    (slot, menu, actions)
}

struct Info {
    world: &'static str,
    state: String,
    speed: f32,
    tick_ms: f32,
    tick_max_ms: f32,
    dropped: u64,
    animation_bytes: usize,
}

/// Everything drawn over the 3D view.
struct Overlay<'a> {
    screen: Screen,
    menus: &'a Menus,
    settings: &'a Settings,
    names: Option<&'a Names>,
    line_peak: f32,
    info: &'a Info,
    stats: &'a Stats,
    /// The original HUD movie is drawing: the basic HUD stays off.
    retail_hud: bool,
    /// The R2 front end is open over the pause menu.
    fe_menu: bool,
    /// Triangle asked for the R2 front end, still loading.
    fe_waiting: bool,
    /// The loading screen shows (startup, a world loading).
    loading_view: bool,
    /// The UI loaders are still running: starting play waits.
    boot: bool,
    /// The HUD movie of the new session is being built: the simulation is held.
    hud_wait: bool,
    /// The replay's status line.
    replay: &'a str,
}

const SHADE: Color = [0.0, 0.0, 0.0, 0.7];

/// Text with a drop shadow; returns the x after it.
fn shadow(g: &mut Gfx, x: f32, y: f32, scale: f32, c: Color, text: &str) -> f32 {
    g.text(x + scale, y + scale, scale, SHADE, text);
    g.text(x, y, scale, c, text)
}

fn width(text: &str, scale: f32) -> f32 {
    text.chars().count() as f32 * 8.0 * scale
}

impl Overlay<'_> {
    fn draw(&self, g: &mut Gfx, s: &Shared) {
        // The loading screen is the picture and its circle only.
        if self.loading_view {
            return;
        }
        if self.fe_waiting {
            shadow(g, 40.0, 496.0, 1.0, WHITE, "Loading the retail pause menu... (it opens when ready)");
        }
        match self.screen {
            Screen::Loading => {}
            Screen::Playing if self.retail_hud => {}
            Screen::Playing => self.hud(g, &s.score),
            Screen::Controls { .. } => controls_page(g),
            Screen::Main | Screen::Pause if self.fe_menu => {}
            Screen::Main | Screen::Pause | Screen::Settings { .. } => self.menu(g, s),
            Screen::Replay => {
                shadow(g, 12.0, 516.0, 1.0, WHITE, self.replay);
            }
            Screen::Calibration { .. } => {}
        }
        if self.settings.debug_hud {
            // Large blocks (alloc.rs): `vita::heap()` walks the whole heap under the malloc lock.
            let (used, arena) = crate::alloc::large_blocks();
            let (i, st) = (self.info, self.stats);
            g.text(8.0, 4.0, 1.0, GREY, &format!(
                "{:.0} fps  cpu {:.1} ms  sim {:.1} ms (max {:.1})  dropped {}  holds {}  heap {:.1} MB (peak {:.1})",
                st.fps, st.cpu_ms, i.tick_ms, i.tick_max_ms, i.dropped, st.holds_total,
                used as f32 / 1048576.0, arena as f32 / 1048576.0
            ));
            g.text(8.0, 14.0, 1.0, GREY, &format!(
                "{}  {}  {:.1} m/s  anim cache {:.1} MB",
                i.world, i.state, i.speed, i.animation_bytes as f32 / 1048576.0
            ));
        }
        let status = if s.recovering {
            Some(format!("Recovering, reloading {}...", WORLDS[s.world]))
        } else if s.loading {
            Some(format!("Loading {}...", WORLDS[s.world]))
        } else if self.hud_wait {
            Some("Loading the HUD...".to_owned())
        } else if self.boot && self.screen == Screen::Main {
            Some("Loading the menus and the HUD...".to_owned())
        } else {
            s.error.as_ref().map(|e| lab::truncate(e, 52))
        };
        if let Some(status) = status {
            let w = width(&status, 2.0);
            let x = (480.0 - w / 2.0).max(8.0);
            g.rect(x - 16.0, 448.0, w + 32.0, 40.0, SHADE);
            shadow(g, x, 460.0, 2.0, if s.error.is_some() && !s.loading { RED } else { YELLOW }, &status);
        }
    }

    /// Trick and sequence (top left), line and its timer (top right), total (bottom).
    fn hud(&self, g: &mut Gfx, score: &live::Score) {
        let top = if self.settings.debug_hud { 34.0 } else { 20.0 };
        if let Some(trick) = self.names.and_then(|n| hud::trick_line(n, score)) {
            shadow(g, 24.0, top, 2.0, YELLOW, &lab::truncate(&trick, 34));
        }
        if score.sequence > 0.0 {
            let x = shadow(g, 24.0, top + 22.0, 3.0, WHITE, &hud::points(score.sequence));
            if score.multiplier > 1.0 {
                shadow(g, x + 10.0, top + 30.0, 2.0, CYAN, &format!("x{:.1}", score.multiplier));
            }
            let tag = if score.clean { Some(("CLEAN", GREEN)) } else if score.sketchy { Some(("SKETCHY", GREY)) } else { None };
            if let Some((text, colour)) = tag {
                shadow(g, 24.0, top + 50.0, 1.0, colour, text);
            }
        }
        if score.line > 0.0 {
            let text = format!("LINE {}", hud::points(score.line));
            shadow(g, 936.0 - width(&text, 2.0), top, 2.0, WHITE, &text);
            let left = if self.line_peak > 0.0 { (score.line_time / self.line_peak).clamp(0.0, 1.0) } else { 0.0 };
            g.rect(736.0, top + 22.0, 200.0, 4.0, SHADE);
            g.rect(736.0, top + 22.0, 200.0 * left, 4.0, YELLOW);
        }
        shadow(g, 24.0, 506.0, 2.0, WHITE, &format!("SCORE {}", hud::points(score.total)));
    }

    fn menu(&self, g: &mut Gfx, s: &Shared) {
        let (slot, m, _) = build_menu(self.screen, s, self.settings, self.menus.world);
        let cursor = self.menus.cursors[slot].min(m.rows.len() - 1);
        g.rect(0.0, 0.0, 440.0, 544.0, SHADE);
        shadow(g, 40.0, 40.0, 3.0, WHITE, &m.title);
        // 40 px apart, closer when the rows would reach the hint line (the last row ends above 512).
        let step = (392.0 / (m.rows.len().max(2) - 1) as f32).min(40.0);
        for (i, row) in m.rows.iter().enumerate() {
            let y = 104.0 + i as f32 * step;
            let colour = if i == cursor { YELLOW } else { WHITE };
            if i == cursor {
                g.rect(28.0, y - 8.0, 396.0, 32.0, [1.0, 1.0, 1.0, 0.1]);
            }
            shadow(g, 40.0, y, 2.0, colour, row.label);
            if let Some(v) = &row.value {
                let value = format!("< {v} >");
                let scale = if width(&value, 2.0) > 200.0 { 1.0 } else { 2.0 };
                shadow(g, 412.0 - width(&value, scale), y + 8.0 - 4.0 * scale, scale, colour, &value);
            }
        }
        let hint = if self.screen == Screen::Main {
            "Up/Down move  Left/Right change  Cross choose"
        } else {
            "Up/Down move  Left/Right change  Cross choose  Circle back"
        };
        shadow(g, 40.0, 516.0, 1.0, GREY, hint);
        if m.rows.iter().any(|r| r.value.as_deref().is_some_and(|v| v.ends_with(" *"))) {
            shadow(g, 40.0, 500.0, 1.0, GREY, "* loads when you skate");
        }
    }
}

/// The Vita buttons and what they send (the game's own Xbox 360 layout).
fn controls_page(g: &mut Gfx) {
    g.rect(0.0, 0.0, 960.0, 544.0, [0.0, 0.0, 0.0, 0.8]);
    shadow(g, 48.0, 36.0, 3.0, WHITE, "Controls");
    shadow(g, 48.0, 70.0, 1.0, GREY, "Skate 3's Xbox 360 controls, on the Vita:");
    let lines = [
        ("Left stick", "Left stick", "steer, lean, spin in the air"),
        ("Right stick", "Right stick", "flick-it tricks, manual, grinds"),
        ("Cross", "A", "push; recover after a bail"),
        ("Square", "X", "mongo push; jump off the board"),
        ("Circle", "B", "brake, powerslide; dismount"),
        ("Triangle", "Y", "get off / on the board"),
        ("L / R", "LT / RT", "left / right grab"),
        ("Rear touch left / right", "LB / RB", "modifier / grab the world (setting)"),
        ("D-pad left / right", "LB / RB", "same, instead of the rear touch (setting)"),
        ("Front touch left / right", "L3 / R3", "bail chord (setting)"),
        ("Start", "", "pause menu"),
        ("Select + Start", "", "debug overlay"),
    ];
    for (i, (vita, xbox, action)) in lines.iter().enumerate() {
        let y = 100.0 + i as f32 * 30.0;
        shadow(g, 48.0, y, 2.0, YELLOW, vita);
        shadow(g, 476.0, y, 2.0, WHITE, xbox);
        shadow(g, 640.0, y + 4.0, 1.0, GREY, action);
    }
    shadow(g, 48.0, 516.0, 1.0, GREY, "Circle: back");
}

/// The ring entry to show at `now` and its blend factor: the newest pair whose tick
/// ran at or before `now - 1.5 periods`. `hold` when even the newest pair is overdue.
fn pick(ring: &std::collections::VecDeque<lab::Published>, now: Instant) -> Option<(usize, f32, bool)> {
    let newest = ring.back()?;
    let v = now.checked_sub(newest.period + newest.period / 2)?;
    Some(match ring.iter().rposition(|e| e.due <= v) {
        Some(i) => {
            let e = &ring[i];
            let alpha = (v - e.due).as_secs_f32() / e.period.as_secs_f32();
            (i, alpha.min(1.0), alpha > 1.0 && i + 1 == ring.len())
        }
        None => (0, 0.0, false),
    })
}

fn empty_snapshot() -> Snapshot {
    Snapshot { root: live::Transform::IDENTITY, bones: Vec::new(), camera: live::Transform::IDENTITY, fov: 1.0 }
}

/// Frame statistics, logged once per second; the heap every 10 s (the in-use
/// high-water mark must not grow over a session).
#[derive(Default)]
struct Stats {
    second: Option<Instant>,
    seconds: u64,
    frames: u32,
    cpu_us_sum: u64,
    holds: u32,
    holds_total: u64,
    fps: f32,
    cpu_ms: f32,
    draws: (u32, u32),
    heap_peak: usize,
    /// This second: frames shown more than 20 ms after the last (a visible stutter), the slowest frame's CPU time
    /// and the part of it the district streamer took (uploads and drops).
    gaps: u32,
    cpu_max_us: u64,
    stream_at_max_us: u64,
    /// This second's main thread frames split (sums): before the world (input, shared state, HUD and menus), the
    /// world's preparation (instances, palettes), the streamer, the scene draw, after it (HUD draws, overlays).
    parts_us: [u64; 5],
    parts_frames: u32,
    /// This second's swap waits (the GPU and the display), the last frame's (parts, CPU time, swap), and the late
    /// frames' sums: interval, the five parts, swap, and what is left (between frames).
    swap_us: u64,
    last_frame: Option<([u64; 5], u64, u64)>,
    late_us: [u64; 8],
    late_frames: u32,
}
impl Stats {
    fn frame(&mut self, info: &Info) {
        self.frames += 1;
        let start = *self.second.get_or_insert_with(Instant::now);
        let elapsed = start.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.fps = self.frames as f32 / elapsed.as_secs_f32();
            self.cpu_ms = self.cpu_us_sum as f32 / 1000.0 / self.frames.max(1) as f32;
            println!(
                "RENDER fps={:.1} cpu_ms={:.2} holds={} draws={} culled={} sim_ms={:.1} sim_max_ms={:.1} dropped={} world={} state={} gaps={} cpu_max_ms={:.1} stream_at_max_ms={:.1}",
                self.fps, self.cpu_ms, self.holds, self.draws.0, self.draws.1, info.tick_ms, info.tick_max_ms, info.dropped, info.world, info.state,
                self.gaps, self.cpu_max_us as f32 / 1000.0, self.stream_at_max_us as f32 / 1000.0
            );
            if self.parts_frames > 0 {
                let ms = |i: usize| self.parts_us[i] as f32 / 1000.0 / self.parts_frames as f32;
                println!("MAIN ms/frame: before the world {:.2}, world prep {:.2}, streamer {:.2}, scene draw {:.2}, after {:.2}, swap {:.2}", ms(0), ms(1), ms(2), ms(3), ms(4), self.swap_us as f32 / 1000.0 / self.parts_frames as f32);
            }
            if self.late_frames > 0 {
                let ms = |i: usize| self.late_us[i] as f32 / 1000.0 / self.late_frames as f32;
                println!("LATE {} frames, {:.1} ms each: before the world {:.1}, world prep {:.1}, streamer {:.1}, scene draw {:.1}, after {:.1}, swap {:.1}, between {:.1}; sim tick {:.1}",
                    self.late_frames, ms(0), ms(1), ms(2), ms(3), ms(4), ms(5), ms(6), ms(7), info.tick_ms);
            }
            (self.swap_us, self.late_us, self.late_frames) = (0, [0; 8], 0);
            (self.gaps, self.cpu_max_us, self.stream_at_max_us, self.parts_us, self.parts_frames) = (0, 0, 0, [0; 5], 0);
            self.seconds += 1;
            if self.seconds % 10 == 0 {
                self.log_heap(info.animation_bytes);
            }
            self.frames = 0;
            self.cpu_us_sum = 0;
            self.holds = 0;
            self.second = Some(Instant::now());
        }
    }

    fn log_heap(&mut self, animation_bytes: usize) {
        // Large blocks only (see alloc.rs): `vita::heap()` (mallinfo) walks the heap under the malloc
        // lock, 265 ms of simulation stall every time on a 150 MB heap.
        let (used, peak) = crate::alloc::large_blocks();
        self.heap_peak = peak;
        // Diagnostic (retail-audio memory budget): newlib's own count (walks the heap: a hitch)
        // and vitaGL's pools.
        #[cfg(feature = "mem-log")]
        {
            let (in_use, arena, free, chunks) = vita_platform::vita::heap_detail();
            let pool = |k| unsafe { (vita_render::vgl::vglMemFree(k) >> 20, vita_render::vgl::vglMemTotal(k) >> 20) };
            let (vram, ram, slow, budget) = (pool(0), pool(1), pool(2), pool(3));
            println!(
                "MEM t={}s newlib in_use={} MiB arena={} MiB free={} MiB in {} chunks; vitaGL free/total MiB: vram {}/{} ram {}/{} slow {}/{} budget {}/{}",
                self.seconds, in_use >> 20, arena >> 20, free >> 20, chunks, vram.0, vram.1, ram.0, ram.1, slow.0, slow.1, budget.0, budget.1
            );
            crate::alloc::stage(&format!("t={}s", self.seconds));
            let (user, cdram, phycont) = vita_platform::vita::free_memory();
            println!("KERNEL free MiB: user {}, cdram {}, phycont {}; largest heap block {} MiB; small region {} MiB used ({} chunks, {} taken), game area {:.1} MB, window area {:.1} MB, C area {:.2} MB", user >> 20, cdram >> 20, phycont >> 20, crate::alloc::largest_free_mib(), crate::alloc::small_region_used() >> 20, crate::alloc::small_chunks().0, crate::alloc::small_chunks().1, crate::alloc::game_area_used() as f64 / 1e6, crate::alloc::window_area_used() as f64 / 1e6, crate::alloc::c_area_used().0 as f64 / 1e6);
        }
        println!("KERNEL free user {} KiB (thread stacks)", vita_platform::vita::free_memory().0 >> 10);
        println!(
            "HEAP t={}s in_use={} peak={} small={} returned={} arena=0 anim={}",
            self.seconds,
            used,
            self.heap_peak,
            crate::alloc::small_blocks(),
            crate::alloc::returned_at_exit(),
            animation_bytes
        );
    }
}

/// The controller glyphs the retail screens leave to the host that are not textured icons
/// (`button_icons`): a bordered plate with the button's name for L, R, Start and the touch zones,
/// a D-pad cross with the active arms lit, and the letter on a stick. Everything stays inside the
/// slot, as the retail glyphs do.
fn draw_glyphs(g: &mut Gfx, glyphs: &[(String, [f32; 4])]) {
    const INK: Color = [1.0, 1.0, 1.0, 1.0];
    const RIM: Color = [0.86, 0.88, 0.92, 1.0];
    const PLATE: Color = [0.07, 0.09, 0.13, 0.92];
    for (name, [x, y, w, h]) in glyphs {
        // (x, y) is the slot's centre in the 1280 x 720 stage.
        let (sw, sh) = (w * 0.75, h * 0.75);
        let (cx, cy) = (x * 0.75, y * 0.75 + 1.0);
        let (sx, sy) = (cx - sw / 2.0, cy - sh / 2.0);
        let r = sw.min(sh) / 2.0;
        // Text that fits the slot: 8 px characters, smaller for long names.
        let fitted = |g: &mut Gfx, text: &str, room: f32| {
            let n = text.chars().count() as f32;
            let scale = (room / (8.0 * n)).min(1.0);
            g.text(cx - 4.0 * n * scale, cy - 4.0 * scale, scale, INK, text);
        };
        let plate = |g: &mut Gfx, text: &str| {
            let (pw, ph) = (sw - 2.0, 14.0);
            g.rect(cx - pw / 2.0, cy - ph / 2.0, pw, ph, RIM);
            g.rect(cx - pw / 2.0 + 1.0, cy - ph / 2.0 + 1.0, pw - 2.0, ph - 2.0, PLATE);
            fitted(g, text, pw - 4.0);
        };
        match name.as_str() {
            "Start" => plate(g, "START"),
            "Back" => plate(g, "SELECT"),
            // LT and RT are the Vita's L and R; LB and RB the rear touch halves; L3 the front touch's left half.
            "L_Trigger_hud" => plate(g, "L"),
            "R_Trigger_hud" => plate(g, "R"),
            "L_Bumper_hud" => plate(g, "rL"),
            "R_Bumper_hud" => plate(g, "rR"),
            "L3_Click_hud" => plate(g, "fL"),
            "R3_Click_hud" => plate(g, "fR"),
            "Stick_Left_hud" => fitted(g, "L", sw),
            "Stick_Right_hud" => fitted(g, "R", sw),
            "DPad_Left_hud" | "DPad_Right_hud" | "DPad_Up_hud" | "DPad_Down_hud" | "DPad_UpDown_hud" | "DPad_Arrows_hud" => {
                // A cross of four arms on a dark plate, the pressed ones bright.
                g.rect(sx + 2.0, sy + 2.0, sw - 4.0, sh - 4.0, PLATE);
                let lit = |dx: f32, dy: f32| match name.as_str() {
                    "DPad_Left_hud" => dx < 0.0,
                    "DPad_Right_hud" => dx > 0.0,
                    "DPad_Up_hud" => dy < 0.0,
                    "DPad_Down_hud" => dy > 0.0,
                    "DPad_UpDown_hud" => dy != 0.0,
                    _ => dx != 0.0,
                };
                let dim: Color = [0.42, 0.47, 0.56, 1.0];
                g.rect(cx - 2.5, cy - 2.5, 5.0, 5.0, dim);
                for (dx, dy) in [(-1.0f32, 0.0f32), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    g.rect(cx + dx * r * 0.5 - 2.5, cy + dy * r * 0.5 - 2.5, 5.0, 5.0, if lit(dx, dy) { INK } else { dim });
                }
            }
            _ => {}
        }
    }
}

/// The replay editor's timeline (the retail game draws it natively): in the instant replay a faint
/// yellow strip; in the timeline editor each clip in the colour of its camera, bright under the
/// playhead and dimmer elsewhere, dark outside the In and Out points; the clip markers and the
/// camera keys. The strip is 228 to 1046 in the 1280 x 720 stage, 53 to 83 tall; `band` is
/// (In, Out, editing the timeline).
fn draw_timeline(g: &mut Gfx, band: Option<(f32, f32, bool)>, zones: &[(f32, f32, crate::replay_camera::Kind, bool)], markers: &[f32], keys: &[f32]) {
    use crate::replay_camera::Kind;
    let Some((start, end, editing)) = band else { return };
    let (left, width, top, height) = (228.0 * 0.75, 818.0 * 0.75, 53.0 * 0.75 + 2.0, 30.0 * 0.75);
    if editing {
        g.rect(left, top, width, height, [0.08, 0.14, 0.2, 0.35]);
        for &(a, b, kind, here) in zones {
            let (a, b) = (a.max(start), b.min(end));
            if b <= a {
                continue;
            }
            // Game camera yellow, Follow blue, Tripod grey, Free violet.
            let colour: [f32; 3] = match kind {
                Kind::Game => [0.82, 0.8, 0.14],
                Kind::Follow => [0.36, 0.68, 0.84],
                Kind::Tripod => [0.62, 0.65, 0.68],
                Kind::Free => [0.62, 0.52, 0.86],
            };
            let (shade, alpha) = if here { (1.0, 0.8) } else { (0.5, 0.65) };
            g.rect(left + a * width, top, (b - a) * width, height, [colour[0] * shade, colour[1] * shade, colour[2] * shade, alpha]);
        }
    } else {
        g.rect(left, top, width, height, [0.8, 0.78, 0.18, 0.32]);
    }
    for f in markers {
        g.rect(left + f * width - 1.5, top - 3.0, 3.0, height + 6.0, [1.0, 0.55, 0.1, 1.0]);
    }
    // Camera key markers of the advanced cameras: small dark keys with a light rim.
    for f in keys {
        let x = left + f * width;
        g.rect(x - 4.0, top + height - 9.0, 8.0, 13.0, [0.85, 0.88, 0.92, 1.0]);
        g.rect(x - 3.0, top + height - 8.0, 6.0, 11.0, [0.18, 0.2, 0.24, 1.0]);
    }
}

/// The Finished menu drawn plainly while the retail popup is not loaded: Upload Video (not
/// available), Save Replay, Exit.
fn draw_finish_menu(g: &mut Gfx, item: usize) {
    let (x, y, w, h) = (330.0, 170.0, 300.0, 170.0);
    g.rect(x, y, w, h, [0.05, 0.07, 0.12, 0.92]);
    g.rect(x, y, w, 24.0, [0.2, 0.28, 0.4, 1.0]);
    g.text(x + 12.0, y + 8.0, 1.0, [0.96, 0.96, 0.98, 1.0], "Finished");
    for (i, label) in ["Upload Video", "Save Replay", "Exit"].iter().enumerate() {
        let top = y + 38.0 + i as f32 * 28.0;
        let colour: Color = if i == 0 { [0.45, 0.47, 0.52, 1.0] } else { [0.96, 0.96, 0.98, 1.0] };
        if i == item {
            g.rect(x + 8.0, top - 5.0, w - 16.0, 22.0, [0.25, 0.4, 0.65, 0.9]);
        }
        g.text(x + 20.0, top, 1.0, colour, label);
    }
    let status = crate::session_replay::SAVE_STATUS.lock().unwrap().clone();
    g.text(x + 12.0, y + h - 36.0, 1.0, [0.7, 0.85, 1.0, 1.0], &status);
    g.text(x + 12.0, y + h - 16.0, 1.0, [0.7, 0.72, 0.8, 1.0], "A select   B cancel");
}

/// Frames between two builds of the minimap's challenge icon list.
const ICONS_REBUILD: u32 = 30;
/// A sign-up card's camera is used within this of the player's eye (m): a card offered far from its spot keeps the view.
const CARD_CAMERA_RANGE: f32 = 250.0;

/// The minimap icon of a challenge (Phase 5 CM3a; retail's fe_map_icons rows by their texture names, the type to row table
/// not yet read from the game: inferred). Own the spot shows found, owned or killed; the lot activities the activities icon.
fn challenge_icon(l: &crate::challenge_flow::ListingInfo, status: Option<skate_core::challenges::Completion>) -> Option<&'static str> {
    use skate_core::challenges::Completion;
    Some(if l.tutorial {
        "mini_tutorial"
    } else if l.race {
        "mini_deathrace"
    } else if l.contest {
        if l.id.starts_with("vert") { "mini_vert" } else if l.id.starts_with("demo") { "mini_demo" } else { "mini_street" }
    } else if l.ftl {
        if l.id.starts_with("ftl") { "mini_follow" } else if l.id.starts_with("photo") { "mini_spotphoto" } else { "mini_spotfilm" }
    } else if l.hom {
        "mini_hom"
    } else if l.one_up {
        "mini_1up"
    } else if l.otl {
        "mini_activities"
    } else {
        match status {
            Some(Completion::Killed) => "mini_spotkilled",
            Some(Completion::Owned) => "mini_spotowned",
            _ => "mini_spotfound",
        }
    })
}
