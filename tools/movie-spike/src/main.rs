//! Phase 5 C11f F1 spike: can the Vita play a baked movie with its hardware H.264 decoder, and what does it cost?
//!
//! Version 5: the second movie is the whole 384 s intro (streaming from the card); Circle skips, Start quits.
//! Version 4: plays `.skm2` files (video and sound) through `vita_movie::Player`, the player the game will use.
//! Version 2 (after the first run: decode 2.8 ms average, but 22 ms to copy each frame into a texture, and vitaGL took
//! every byte of physically contiguous memory): vitaGL starts first, leaving `PHYCONT_LEFT` for the decoder (as the game
//! must), each file is a full decoder setup and teardown (does the memory come back?), and the picture is shown with no
//! copy (two decoder output blocks, the GPU texture pointed at the one just decoded).
//! Plays `ux0:data/SKATEVITA/spike/coach.skm` (scripts/movie-spike-bake.py: Annex-B access units, 960 x 544, no
//! B-frames) with `sceAvcdec` into RGBA, shows each frame through `vita_render::video::VideoScreen` on retail's frame
//! clock (target frame = elapsed x fps, late frames are decoded and not shown), and logs `MOVIE` lines: the memory the
//! decoder takes, decode / upload / swap ms per frame (average, worst), frames shown and dropped, the real time against
//! the movie's. The decoder's memory is taken BEFORE vitaGL starts (vitaGL keeps the rest of main memory). Start or
//! Circle quits; the movie plays twice.
//! No audio yet: the spike measures the video side (audio comes with the real player).

#[cfg(target_os = "vita")]
use vita_newlib_shims as _;

#[cfg(target_os = "vita")]
#[used]
#[unsafe(export_name = "sceUserMainThreadStackSize")]
pub static STACK: u32 = 1024 * 1024;
#[cfg(target_os = "vita")]
#[used]
#[unsafe(export_name = "_newlib_heap_size_user")]
pub static HEAP: u32 = 48 * 1024 * 1024;
#[cfg(target_os = "vita")]
#[used]
#[unsafe(export_name = "sceLibcHeapSize")]
pub static LIBC: u32 = 4 * 1024 * 1024;

#[cfg(not(target_os = "vita"))]
fn main() {
    println!("movie-spike runs on the Vita only");
}

#[cfg(target_os = "vita")]
fn main() {
    vita::run();
}

#[cfg(target_os = "vita")]
mod vita {
    use std::io::Write;
    use std::time::Instant;
    use vita_render::video::VideoScreen;
    use vitasdk_sys::*;

    /// The files played in order: the first run's size, then a smaller one (the memory the decoder needs shrinks).
    const FILES: [&str; 2] = ["ux0:data/SKATEVITA/spike/coach.skm2", "ux0:data/SKATEVITA/spike/intro.skm2"];
    const LOG: &str = "ux0:data/SKATEVITA/spike/spike.log";
    /// What vitaGL leaves free of the physically contiguous memory (the first run: the decoder took 16 MiB of 26).
    const PHYCONT_LEFT: i32 = 18 * 1024 * 1024;

    macro_rules! log {
        ($($arg:tt)*) => {{
            let line = format!($($arg)*);
            println!("MOVIE {line}");
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(LOG) {
                let _ = writeln!(f, "{line}");
            }
        }};
    }

    /// 1 = Circle (next movie), 2 = Start (quit).
    fn pressed() -> u8 {
        let mut ctrl: SceCtrlData = unsafe { core::mem::zeroed() };
        unsafe { sceCtrlPeekBufferPositive(0, &mut ctrl, 1) };
        if ctrl.buttons & SCE_CTRL_START != 0 { 2 } else { u8::from(ctrl.buttons & SCE_CTRL_CIRCLE != 0) }
    }

    /// (user, phycont, cdram) free in KiB.
    fn free() -> (i32, i32, i32) {
        let mut info: SceKernelFreeMemorySizeInfo = unsafe { core::mem::zeroed() };
        info.size = size_of::<SceKernelFreeMemorySizeInfo>() as i32;
        unsafe { sceKernelGetFreeMemorySize(&mut info) };
        (info.size_user / 1024, info.size_phycont / 1024, info.size_cdram / 1024)
    }

    pub fn run() {
        let _ = std::fs::remove_file(LOG);
        log!("spike v4 start; kernel free (user, phycont, cdram KiB) {:?}", free());
        vita_render::init_leaving_phycont(PHYCONT_LEFT);
        let mut screen = VideoScreen::new();
        let texture = screen.gxm_texture();
        log!("vitaGL up, leaving {} KiB phycont; kernel free {:?}", PHYCONT_LEFT / 1024, free());
        for path in FILES {
            let before = free();
            let mut player = match vita_movie::Player::open(path, texture) {
                Ok(p) => p,
                Err(e) => {
                    log!("{path}: {e}");
                    continue;
                }
            };
            let h = *player.header();
            log!("{path}: {}x{} {:.3} fps {} frames, audio {} blocks, refs {}; kernel free {:?} (was {before:?})", h.width, h.height, h.fps(), h.frames,
                h.audio_blocks, h.refs, free());
            let t0 = Instant::now();
            let mut swap_ms = 0.0f64;
            let mut last_log = 0u32;
            let mut quit = false;
            while !player.finished() {
                match pressed() {
                    2 => {
                        log!("quit");
                        quit = true;
                        break;
                    }
                    1 => {
                        log!("next movie");
                        std::thread::sleep(std::time::Duration::from_millis(400));
                        break;
                    }
                    _ => {}
                }
                if player.update() {
                    unsafe {
                        vita_render::vgl::glClearColor(0.0, 0.0, 0.0, 1.0);
                        vita_render::vgl::glClear(vita_render::vgl::GL_COLOR_BUFFER_BIT);
                    }
                    screen.draw();
                    let t = Instant::now();
                    vita_render::swap(false);
                    swap_ms = swap_ms.max(t.elapsed().as_secs_f64() * 1000.0);
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                if player.stats.shown >= last_log + 150 {
                    last_log = player.stats.shown;
                    let s = player.stats;
                    log!("t {:.1} s (clock {:.2}): shown {} dropped {} starved {} decode {:.2}/{:.2} ms", t0.elapsed().as_secs_f64(), player.seconds(), s.shown, s.dropped,
                        s.starved, s.decode_sum_ms / f64::from(s.decoded.max(1)), s.decode_worst_ms);
                }
            }
            let s = player.stats;
            log!("done: {:.2} s for a {:.2} s movie; shown {} dropped {} failed {} starved {}; decode {:.2}/{:.2} ms", t0.elapsed().as_secs_f64(),
                f64::from(h.frames) / h.fps(), s.shown, s.dropped, s.failed, s.starved, s.decode_sum_ms / f64::from(s.decoded.max(1)), s.decode_worst_ms);
            drop(player);
            log!("torn down; kernel free {:?} (was {before:?})", free());
            if quit {
                return;
            }
        }
        log!("spike done");
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}
