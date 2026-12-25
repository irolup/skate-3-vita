//! The Vita's movie player (Phase 5 C11f, F1). `vita-bake movie` bakes a disc movie into a `.skm2` file
//! (`skate_data::movie_pack`: H.264 access units and stereo IMA ADPCM, interleaved); [`Player`] plays one: the hardware
//! decoder (`sceAvcdec`) writes RGBA into two blocks the GPU reads in place (no copy: the first spike measured 22 ms
//! for a copy and 0.09 ms for this), a BGM audio port plays the ADPCM and is the clock (retail uses its audio clock
//! when a movie has sound, 82A92DC8; target frame = played seconds x fps, late frames are decoded and not shown).
//!
//! The decoder's blocks are physically contiguous memory, which vitaGL takes whole unless it is told to leave some
//! (`vita_render::init_leaving_phycont`); a movie needs about 12 MiB at 640x368 and 17 at 960x544 while it plays, and
//! gives them all back when it is dropped.
#[cfg(target_os = "vita")]
mod player;
#[cfg(target_os = "vita")]
pub use player::{Player, Stats};

/// The pure part of the clock: the frame due at `seconds` of a movie of `fps`.
pub fn due_frame(seconds: f64, fps: f64) -> usize {
    (seconds.max(0.0) * fps) as usize
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_due_frame_follows_the_clock() {
        assert_eq!(super::due_frame(0.0, 29.97), 0);
        assert_eq!(super::due_frame(1.0, 29.97), 29);
        assert_eq!(super::due_frame(-1.0, 30.0), 0);
    }
}
