//! Menu set images on the Vita: the magazine pages' pictures (`fe/source/images/magazine/`, 1024 x 1024 RGBA, 4 MB
//! each, 97 MB for the set) are halved until neither side passes [`MAGAZINE_MAX`] (1 MB each on the card, one in memory
//! while its page shows).

/// The magazine pictures' folder in the menu set and their largest side on the Vita.
pub const MAGAZINE_DIR: &str = "fe/source/images/magazine/";
pub const MAGAZINE_MAX: u32 = 512;

/// `rgba` (width x height, 4 bytes a pixel) halved by 2 x 2 averages until both sides are at most `max`.
pub fn shrink_rgba(rgba: &[u8], mut width: u32, mut height: u32, max: u32) -> (Vec<u8>, u32, u32) {
    let mut data = rgba.to_vec();
    while (width > max || height > max) && width >= 2 && height >= 2 {
        let (w, h) = (width / 2, height / 2);
        let mut out = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                for c in 0..4 {
                    let at = |dx: u32, dy: u32| u32::from(data[(((2 * y + dy) * width + 2 * x + dx) * 4 + c) as usize]);
                    out[((y * w + x) * 4 + c) as usize] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8;
                }
            }
        }
        (data, width, height) = (out, w, h);
    }
    (data, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_halves_until_it_fits() {
        let rgba: Vec<u8> = (0..8 * 4 * 4).map(|i| if (i / 4) % 2 == 0 { 0 } else { 200 }).collect();
        let (out, w, h) = shrink_rgba(&rgba, 8, 4, 2);
        assert_eq!((w, h, out.len()), (2, 1, 8));
        assert_eq!(out[0], 100, "averaged");
        assert_eq!(shrink_rgba(&rgba, 8, 4, 8).1, 8, "already fits");
    }
}
