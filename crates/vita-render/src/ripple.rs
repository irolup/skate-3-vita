//! The water's ripple texture: two tiling height fields (red, green), made of a few sines.

const SIZE: usize = 64;

/// 64 x 64 RGBA8 and its smaller levels.
pub fn mips() -> Vec<Vec<u8>> {
    // Whole waves across the texture, so that it tiles: (x waves, y waves, phase).
    const FIELDS: [[(i32, i32, f32); 5]; 2] = [
        [(1, 3, 0.0), (4, -1, 1.3), (3, 5, 2.1), (-6, 4, 0.7), (7, 6, 4.0)],
        [(3, 1, 0.5), (-2, 4, 2.6), (5, -3, 1.1), (4, 7, 3.3), (-8, 2, 5.2)],
    ];
    let field = |waves: &[(i32, i32, f32); 5], x: usize, y: usize| {
        let turn = core::f32::consts::TAU / SIZE as f32;
        // The later waves bend with the first ones, so the pattern does not read as a lattice.
        let bend = ((x as f32 * turn).sin() + (y as f32 * 2.0 * turn).cos()) * 0.8;
        let sum: f32 = waves.iter().enumerate().map(|(i, &(a, b, p))| ((a * x as i32 + b * y as i32) as f32 * turn + p + bend).sin() / (1.0 + 0.35 * i as f32)).sum();
        // Sharp crests, wide troughs.
        let h = (sum / 3.2 * 0.5 + 0.5).clamp(0.0, 1.0);
        (h * h * (3.0 - 2.0 * h) * 255.0) as u8
    };
    let mut level: Vec<u8> = (0..SIZE * SIZE).flat_map(|i| [field(&FIELDS[0], i % SIZE, i / SIZE), field(&FIELDS[1], i % SIZE, i / SIZE), 0, 255]).collect();
    let mut out = Vec::new();
    let mut size = SIZE;
    loop {
        let next: Vec<u8> = (0..(size / 2) * (size / 2) * 4)
            .map(|i| {
                let (p, c) = (i / 4, i % 4);
                let (x, y) = (p % (size / 2) * 2, p / (size / 2) * 2);
                let at = |x: usize, y: usize| u32::from(level[(y * size + x) * 4 + c]);
                ((at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) / 4) as u8
            })
            .collect();
        out.push(std::mem::replace(&mut level, next));
        if size == 1 {
            return out;
        }
        size /= 2;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_ripples_have_every_level_and_tile() {
        let m = super::mips();
        assert_eq!(m.iter().map(Vec::len).collect::<Vec<_>>(), [16384, 4096, 1024, 256, 64, 16, 4]);
        // The step over the seam is no larger than the largest step inside.
        let at = |x: usize, y: usize| i32::from(m[0][(y * 64 + x) * 4]);
        let inside = (0..64).flat_map(|y| (0..63).map(move |x| (at(x, y) - at(x + 1, y)).abs())).max().unwrap();
        assert!((0..64).all(|y| (at(63, y) - at(0, y)).abs() <= inside + 2));
        assert!((100..156).contains(&at_mean(&m[6])));
    }
    fn at_mean(last: &[u8]) -> i32 {
        i32::from(last[0])
    }
}
