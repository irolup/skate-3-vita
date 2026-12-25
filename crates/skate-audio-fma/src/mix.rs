//! skate_vita: the mixer's plain channel loops (add, add at a gain, scale), four samples at a time with ARMv7 NEON.
//!
//! LLVM does not vectorize `f32` loops on ARMv7 (NEON is not IEEE: it flushes denormals), so every one of them ran one
//! sample at a time. `vmla.f32` is an unfused multiply then add, the same two roundings as `d + g * s` here; only a
//! denormal can differ. Elsewhere these are the plain loops.
#[cfg(all(target_arch = "arm", target_feature = "neon", feature = "no-fma"))]
use core::arch::arm::*;

/// Whether the kernels below run in vector lanes.
pub const MIX_VECTOR: bool = cfg!(all(target_arch = "arm", target_feature = "neon", feature = "no-fma"));

/// `dst[k] += src[k]`, over the shorter of the two.
#[inline]
pub fn add(dst: &mut [f32], src: &[f32]) {
    let len = dst.len().min(src.len());
    let mut n = 0;
    #[cfg(all(target_arch = "arm", target_feature = "neon", feature = "no-fma"))]
    // SAFETY: NEON by the cfg; every load and store is inside `..len` (`n + 4 <= len`).
    unsafe {
        while n + 4 <= len {
            let d = dst.as_mut_ptr().add(n);
            vst1q_f32(d, vaddq_f32(vld1q_f32(d), vld1q_f32(src.as_ptr().add(n))));
            n += 4;
        }
    }
    while n < len {
        dst[n] += src[n];
        n += 1;
    }
}

/// `dst[k] += gain * src[k]`, over the shorter of the two.
#[inline]
pub fn mix(dst: &mut [f32], src: &[f32], gain: f32) {
    let len = dst.len().min(src.len());
    let mut n = 0;
    #[cfg(all(target_arch = "arm", target_feature = "neon", feature = "no-fma"))]
    // SAFETY: as in `add`.
    unsafe {
        let g = vdupq_n_f32(gain);
        while n + 4 <= len {
            let d = dst.as_mut_ptr().add(n);
            vst1q_f32(d, vmlaq_f32(vld1q_f32(d), vld1q_f32(src.as_ptr().add(n)), g));
            n += 4;
        }
    }
    while n < len {
        dst[n] += gain * src[n];
        n += 1;
    }
}

/// `dst[k] *= gain`.
#[inline]
pub fn scale(dst: &mut [f32], gain: f32) {
    let len = dst.len();
    let mut n = 0;
    #[cfg(all(target_arch = "arm", target_feature = "neon", feature = "no-fma"))]
    // SAFETY: as in `add`.
    unsafe {
        let g = vdupq_n_f32(gain);
        while n + 4 <= len {
            let d = dst.as_mut_ptr().add(n);
            vst1q_f32(d, vmulq_f32(vld1q_f32(d), g));
            n += 4;
        }
    }
    while n < len {
        dst[n] *= gain;
        n += 1;
    }
}

/// Runs the three kernels against the plain loops on a test pattern (the Vita's start-up check: the host tests only
/// cover the plain loops).
pub fn check() -> bool {
    let src: [f32; 39] = core::array::from_fn(|k| (k as f32 - 17.0) * 0.013_7);
    let start: [f32; 39] = core::array::from_fn(|k| 0.5 - k as f32 * 0.021);
    let same = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits());
    let (mut a, mut b) = (start, start);
    add(&mut a, &src);
    b.iter_mut().zip(&src).for_each(|(d, s)| *d += s);
    let mut ok = same(&a, &b);
    mix(&mut a, &src, 0.707);
    b.iter_mut().zip(&src).for_each(|(d, s)| *d += 0.707 * s);
    ok &= same(&a, &b);
    scale(&mut a, 0.318);
    b.iter_mut().for_each(|d| *d *= 0.318);
    ok && same(&a, &b)
}
