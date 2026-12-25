#[cfg(target_os = "vita")]
mod app;
#[cfg(all(target_os = "vita", feature = "replay"))]
mod autoplay;
#[cfg(all(target_os = "vita", feature = "soak"))]
mod soak;
#[cfg(feature = "dev-start")]
mod dev_start;
#[cfg(all(target_os = "vita", feature = "stream-bench"))]
mod stream_bench;
#[cfg(target_os = "vita")]
mod lab;
#[cfg(target_os = "vita")]
mod packs;
#[cfg(target_os = "vita")]
mod boot_flow;
#[cfg(target_os = "vita")]
mod boot_movie;
#[cfg(target_os = "vita")]
mod camera_preview;
#[cfg(target_os = "vita")]
mod career;
mod career_shows;
#[cfg(target_os = "vita")]
mod challenge_flow;
#[cfg(target_os = "vita")]
mod speech_play;
#[cfg(any(target_os = "vita", test))]
mod commentary;
#[cfg(test)]
mod score_rows;
#[cfg(target_os = "vita")]
mod challenge_hud;
#[cfg(target_os = "vita")]
mod challenge_host;
mod dropper;
#[cfg(target_os = "vita")]
mod parks;
#[cfg(target_os = "vita")]
mod fe_menus;
#[cfg(target_os = "vita")]
mod retail_hud;
mod alloc;
mod audio;
#[cfg(target_os = "vita")]
mod retail_audio;
#[cfg(target_os = "vita")]
mod district_stream;
mod memory_budget;
mod hud;
mod menu;
mod button_icons;
mod replay_camera;
mod session_replay;
mod world_replay;
mod free_play;
mod teleporters;
mod teleporter_icons;
#[cfg(target_os = "vita")]
mod called_trails;
#[cfg(target_os = "vita")]
mod colour_grade;
mod settings;
mod career_stats_file;
mod progression;
mod skaters;
mod cac_preview;
mod cas_look;
mod vita_menus;
#[cfg(target_os = "vita")]
mod nis_host;
mod photo_nis;
mod npc_camera;
mod nis_scene;
#[cfg(target_os = "vita")]
mod soundtrack;
mod trick_demo;
mod skin;
#[cfg(feature = "stage-profile")]
mod span_profile;

/// The stack of the one-off loader threads (HUD, menus, challenge screens). The Vita's thread stacks come from the
/// little memory left after the renderer takes its share (10 MiB): at 4 MiB each, two loaders and the lasting threads did
/// not fit and the game crashed at boot. Measured on the device (29 Nov 2026): the menu loader used 116 KiB, the others
/// about 10 KiB.
#[cfg(target_os = "vita")]
pub const LOADER_STACK: usize = 512 * 1024;

/// Small blocks are cached per thread: no lock on the hot path (see `alloc.rs`).
#[cfg(target_os = "vita")]
#[global_allocator]
static ALLOC: alloc::Cached = alloc::Cached;

#[cfg(target_os = "vita")]
use vita_newlib_shims as _;

// Memory layout. Stack, newlib heap and sceLibc heap all live in MAIN.
#[cfg(target_os = "vita")]
#[used]
#[unsafe(export_name = "sceUserMainThreadStackSize")]
pub static STACK: u32 = 2 * 1024 * 1024;
#[cfg(target_os = "vita")]
#[used]
#[unsafe(export_name = "_newlib_heap_size_user")]
pub static HEAP: u32 = 310 * 1024 * 1024;
#[cfg(target_os = "vita")]
#[used]
#[unsafe(export_name = "sceLibcHeapSize")]
pub static LIBC: u32 = 8 * 1024 * 1024;

#[cfg(target_os = "vita")]
fn main() {
    // The 3D view of the live simulation, with the input lab one chord away,
    // and the game loop.
    #[cfg(feature = "stage-profile")]
    span_profile::install();
    app::run();
}

#[cfg(not(target_os = "vita"))]
fn main() {
    println!(
        "skate vita {}: this binary runs on the PS Vita; build it with `cargo vita build vpk -- --release`",
        env!("CARGO_PKG_VERSION")
    );
}
