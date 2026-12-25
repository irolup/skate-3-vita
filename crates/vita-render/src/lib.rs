//! skate vita renderer on vitaGL. vitaGL owns the display; there is
//! no SDL. The pure parts (projection, the Course mesh) build and are tested on the
//! desktop; the GL parts are Vita-only.
pub mod cast;
pub mod course;
pub mod math;
pub mod ripple;
pub mod spans;
#[cfg(target_os = "vita")]
pub mod apt;
#[cfg(target_os = "vita")]
pub mod district;
#[cfg(target_os = "vita")]
pub mod focus;
#[cfg(target_os = "vita")]
mod gl;
#[cfg(target_os = "vita")]
pub mod scene;
#[cfg(target_os = "vita")]
mod shadow;
#[cfg(target_os = "vita")]
pub mod ui;
#[cfg(target_os = "vita")]
pub mod vgl;
#[cfg(target_os = "vita")]
pub mod video;
#[cfg(target_os = "vita")]
mod water;

/// MAIN memory vitaGL leaves free for everything else. 16 MiB left 10-14 MiB that nothing took (kernel's free size in
/// DownTown, loading and playing): 6 went to the heap, which leaves 4-8.
#[cfg(target_os = "vita")]
const RAM_THRESHOLD: i32 = 10 * 1024 * 1024;

/// vitaGL has tried the two ur0: places by now; some consoles keep the shader compiler in ux0:data. Does nothing when it is loaded. After vitaGL's init, not before: vitaShaRK
/// takes its allocators at the first load, and vitaGL's fall back to the GPU pools when the heap is full.
#[cfg(target_os = "vita")]
fn find_shader_compiler() {
    let result = unsafe { vgl::shark_init(c"ux0:data/libshacccg.suprx".as_ptr()) };
    if result < 0 {
        println!("shader compiler: libshacccg.suprx not loaded from ur0:data, ur0:data/external or ux0:data ({result:#010x})");
    } else {
        println!("shader compiler: loaded");
    }
}

/// Initializes vitaGL (960 × 544, no MSAA, vsync on). Call once before anything else.
#[cfg(target_os = "vita")]
pub fn init() {
    use vgl::*;
    unsafe {
        // Not a success flag: GL_TRUE means a smaller framebuffer than requested.
        if vglInitExtended(0, math::WIDTH, math::HEIGHT, RAM_THRESHOLD, SCE_GXM_MULTISAMPLE_NONE) != GL_FALSE {
            println!("vglInitExtended: fell back to a smaller framebuffer than {}x{}", math::WIDTH, math::HEIGHT);
        }
        find_shader_compiler();
        vglWaitVblankStart(GL_TRUE);
        glViewport(0, 0, math::WIDTH, math::HEIGHT);
    }
}

/// vitaGL's `SCE_KERNEL_MAX_MAIN_CDIALOG_MEM_SIZE` (source/utils/mem_utils.h): the common dialogs' whole memory.
#[cfg(target_os = "vita")]
const CDIALOG_MEM_SIZE: i32 = 0x8C6000;

/// [`init`] with `phycont_bytes` of physically contiguous memory left free (vitaGL otherwise takes all of it): what the
/// hardware video decoder's blocks come from (Phase 5 C11f).
#[cfg(target_os = "vita")]
pub fn init_leaving_phycont(phycont_bytes: i32) {
    use vgl::*;
    unsafe {
        // The common dialogs' memory (the system keyboard) stays the system's, as `vglInitExtended` leaves it: a threshold of
        // 0 there made vitaGL take it all and every keyboard failed with 0x800204c4 (device, 27 Nov).
        if vglInitWithCustomThreshold(0, math::WIDTH, math::HEIGHT, RAM_THRESHOLD, 0, phycont_bytes, CDIALOG_MEM_SIZE, SCE_GXM_MULTISAMPLE_NONE) != GL_FALSE {
            println!("vglInitWithCustomThreshold: fell back to a smaller framebuffer than {}x{}", math::WIDTH, math::HEIGHT);
        }
        find_shader_compiler();
        vglWaitVblankStart(GL_TRUE);
        glViewport(0, 0, math::WIDTH, math::HEIGHT);
    }
}

/// Shows the frame (waits for vblank); `dialog`: a system dialog (the keyboard) runs and draws over it.
#[cfg(target_os = "vita")]
pub fn swap(dialog: bool) {
    unsafe { vgl::vglSwapBuffers(if dialog { vgl::GL_TRUE } else { vgl::GL_FALSE }) };
}

#[cfg(target_os = "vita")]
/// The frame buffer as RGBA8, opaque (alpha 255), bottom row first (GL's order): `WIDTH` x `HEIGHT`, into `rgba`, which
/// keeps its capacity. False when it has too little and the heap has no block that large: the callers can go without,
/// and aborting is not worth a picture.
pub fn read_rgba(rgba: &mut Vec<u8>) -> bool {
    use vgl::*;
    let (w, h) = (math::WIDTH as usize, math::HEIGHT as usize);
    rgba.clear();
    if rgba.try_reserve_exact(w * h * 4).is_err() {
        return false;
    }
    rgba.resize(w * h * 4, 0u8);
    unsafe { glReadPixels(0, 0, w as GLsizei, h as GLsizei, GL_RGBA, GL_UNSIGNED_BYTE, rgba.as_mut_ptr().cast()) };
    for px in rgba.chunks_exact_mut(4) {
        px[3] = 255;
    }
    true
}

#[cfg(target_os = "vita")]
/// The frame buffer as a 24-bit BMP (what is on screen after the last draw, 960 x 544). Rows are
/// kept in the order GL returns them (bottom row first), which is a BMP's own order.
pub fn screenshot_bmp() -> Vec<u8> {
    use vgl::*;
    let (w, h) = (math::WIDTH as usize, math::HEIGHT as usize);
    let mut rgba = vec![0u8; w * h * 4];
    unsafe { glReadPixels(0, 0, w as GLsizei, h as GLsizei, GL_RGBA, GL_UNSIGNED_BYTE, rgba.as_mut_ptr().cast()) };
    let row = (w * 3 + 3) & !3;
    let size = 54 + row * h;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for y in 0..h {
        let line = &rgba[y * w * 4..(y + 1) * w * 4];
        for px in line.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        out.resize(54 + (y + 1) * row, 0);
    }
    out
}
