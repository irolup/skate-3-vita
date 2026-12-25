//! The skater's shadow: where the sun lays it (host-testable). The skater and board are drawn from the sun into a small
//! picture ([`crate::shadow`]); the world near them reads it back through [`Cast::map`] and mixes it with the baked
//! light as retail does (`min(lightmap^2, visibility + floor)`, park.frag.cg).
use glam::{Mat4, Vec3, Vec4};

/// The picture's side in texels, and half the metres it covers. NOT RETAIL: retail keeps cascades around the camera for
/// every moving thing; the Vita's has the player alone, so a small picture is as sharp.
pub const TEXELS: i32 = 256;
pub const HALF: f32 = 1.6;
/// Metres along the light, from the skater, where the shadow is gone (it fades over the last 4: park.frag.cg). NOT
/// RETAIL: without the world in the picture, a shadow would show again under a bridge.
pub const REACH: f32 = 12.0;
/// A mesh stands out this far from its joints' centres (towards the light: nothing nearer is shaded).
const MARGIN: f32 = 0.25;
/// Points farther than this from the skater's middle do not move the picture (a board that flew off in a bail).
const STRAY: f32 = 1.5;

/// The sun's direction of a world (towards it): its sky's `environment.sun_direction`, which has two values on the disc
/// and in the DLC (`native-skies/<map>.json`; the packs do not carry it).
pub fn sun(world: &str) -> Vec3 {
    match world {
        "University" | "SkateSchool" => Vec3::new(-0.603_859_6, 0.730_987_97, 0.317_820_87),
        _ => Vec3::new(-0.478_698_75, 0.735_999_33, 0.478_698_75),
    }
}

/// Per joint that leads some vertices, the middle of those vertices in the bind pose: `(position, joint, weight)` of
/// every vertex's heaviest joint.
pub fn joint_centres(vertices: impl Iterator<Item = (Vec3, [u8; 4], [u8; 4])>) -> Vec<(usize, Vec3)> {
    let mut sums = vec![(Vec3::ZERO, 0u32); 256];
    for (position, joints, weights) in vertices {
        let lead = (0..4).max_by_key(|&i| (weights[i], std::cmp::Reverse(i))).unwrap_or(0);
        let slot = &mut sums[usize::from(joints[lead])];
        *slot = (slot.0 + position, slot.1 + 1);
    }
    sums.into_iter().enumerate().filter(|(_, s)| s.1 > 0).map(|(j, (sum, n))| (j, sum / n as f32)).collect()
}

/// Index ranges `(first, count)` with the touching ones joined: the picture needs no materials.
pub fn joined(mut ranges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    ranges.sort_unstable();
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (first, count) in ranges {
        match out.last_mut() {
            Some(last) if last.0 + last.1 == first => last.1 += count,
            _ => out.push((first, count)),
        }
    }
    out
}

/// One frame's shadow.
#[derive(Clone, Copy, Debug)]
pub struct Cast {
    /// World to the picture's texture coordinates (x, y in 0..1) and the metres along the light (z) from just before
    /// the skater.
    pub map: Mat4,
    /// World to clip space for drawing the picture (flat: z is 0).
    pub clip: Mat4,
    /// The world box around everything the shadow can fall on.
    min: Vec3,
    max: Vec3,
}

impl Cast {
    /// The skater's `points` (its joints' centres, posed) under `sun` (towards it, unit). None without points.
    pub fn new(sun: Vec3, points: &[Vec3]) -> Option<Self> {
        if points.is_empty() || !points.iter().all(|p| p.is_finite()) {
            return None;
        }
        let middle = |axis: usize| {
            let mut v: Vec<f32> = points.iter().map(|p| p[axis]).collect();
            v.sort_unstable_by(f32::total_cmp);
            v[v.len() / 2]
        };
        let median = Vec3::new(middle(0), middle(1), middle(2));
        let forward = -sun.normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in points.iter().filter(|p| p.distance(median) <= STRAY) {
            let l = Vec3::new(p.dot(right), p.dot(up), p.dot(forward));
            (lo, hi) = (lo.min(l), hi.max(l));
        }
        if lo.x > hi.x {
            return None;
        }
        // Whole texels: the picture does not crawl over the ground as the skater moves.
        let texel = 2.0 * HALF / TEXELS as f32;
        let snap = |v: f32| (v / texel).round() * texel;
        let (x, y, z) = (snap((lo.x + hi.x) * 0.5), snap((lo.y + hi.y) * 0.5), lo.z - MARGIN);
        let scale = 0.5 / HALF;
        let row = |axis: Vec3, scale: f32, offset: f32| (axis * scale).extend(offset);
        let rows = [row(right, scale, 0.5 - x * scale), row(up, scale, 0.5 - y * scale), row(forward, 1.0, -z), Vec4::W];
        let map = Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose();
        let clip = Mat4::from_cols(Vec4::X * 2.0, Vec4::Y * 2.0, Vec4::ZERO, Vec4::new(-1.0, -1.0, 0.0, 1.0)) * map;
        let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for corner in 0..8 {
            let side = |bit: usize, a: f32| if corner & bit == 0 { a - HALF } else { a + HALF };
            let p = right * side(1, x) + up * side(2, y) + forward * if corner & 4 == 0 { z } else { z + REACH };
            (min, max) = (min.min(p), max.max(p));
        }
        Some(Self { map, clip, min, max })
    }

    /// Whether the shadow can fall in the box: only those draws pay for it.
    pub fn touches(&self, min: Vec3, max: Vec3) -> bool {
        if min.cmpgt(self.max).any() || max.cmplt(self.min).any() {
            return false;
        }
        let centre = self.map.transform_point3((min + max) * 0.5);
        let half = (max - min) * 0.5;
        let extent = self.map.x_axis.truncate().abs() * half.x + self.map.y_axis.truncate().abs() * half.y + self.map.z_axis.truncate().abs() * half.z;
        let (lo, hi) = (centre - extent, centre + extent);
        lo.x < 1.0 && hi.x > 0.0 && lo.y < 1.0 && hi.y > 0.0 && lo.z < REACH && hi.z > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A standing skater at `at`: feet to head, and a board.
    fn standing(at: Vec3) -> Vec<Vec3> {
        [[0.0, 0.1, 0.35], [0.0, 0.1, -0.35], [0.1, 0.5, 0.2], [0.1, 0.5, -0.2], [0.0, 0.95, 0.0], [0.0, 1.3, 0.0], [0.4, 1.2, 0.3], [-0.4, 1.2, -0.3], [0.0, 1.7, 0.0]]
            .into_iter()
            .map(|p| at + Vec3::from(p))
            .collect()
    }

    #[test]
    fn the_shadow_falls_on_the_ground_away_from_the_sun() {
        for world in ["University", "DownTown"] {
            let sun = sun(world);
            assert!((sun.length() - 1.0).abs() < 1e-3);
            let at = Vec3::new(412.0, 23.0, -870.0);
            let cast = Cast::new(sun, &standing(at)).unwrap();
            // The head and where its shadow lands are the same texel; the ground is behind it along the light.
            let head = at + Vec3::Y * 1.7;
            let ground = head - sun * (1.7 / sun.y);
            let (a, b) = (cast.map.transform_point3(head), cast.map.transform_point3(ground));
            assert!((ground.y - at.y).abs() < 1e-3 && (a - b).truncate().length() < 1e-3, "{a} {b}");
            assert!(b.z > a.z + 2.0 && a.z >= 0.0, "{a} {b}");
            assert!((ground - at).dot(Vec3::new(sun.x, 0.0, sun.z)) < 0.0);
            // Everything fits in the picture, and clip space is the picture.
            for p in standing(at) {
                let t = cast.map.transform_point3(p);
                assert!((0.1..0.9).contains(&t.x) && (0.1..0.9).contains(&t.y), "{t}");
                let c = cast.clip.project_point3(p);
                assert!((c.x - (2.0 * t.x - 1.0)).abs() < 1e-3 && (c.y - (2.0 * t.y - 1.0)).abs() < 1e-3 && c.z == 0.0);
            }
        }
    }

    #[test]
    fn only_the_pieces_the_shadow_reaches_are_picked() {
        let at = Vec3::new(10.0, 5.0, 10.0);
        let cast = Cast::new(sun("DownTown"), &standing(at)).unwrap();
        let near = |c: Vec3, half: Vec3| cast.touches(at + c - half, at + c + half);
        assert!(near(Vec3::ZERO, Vec3::new(30.0, 0.05, 30.0)), "the ground under the skater");
        assert!(near(Vec3::new(1.0, 0.5, -1.0), Vec3::splat(0.4)), "a ledge in the shadow");
        assert!(!near(Vec3::new(20.0, 0.0, 20.0), Vec3::new(5.0, 0.1, 5.0)), "ground farther on");
        assert!(!near(Vec3::Y * 6.0, Vec3::new(30.0, 0.1, 30.0)), "a roof over the skater");
        assert!(!near(Vec3::Y * -20.0, Vec3::new(5.0, 0.1, 5.0)), "the street far under a bridge");
        // In the air the ground is still reached.
        let high = Cast::new(sun("DownTown"), &standing(at + Vec3::Y * 4.0)).unwrap();
        assert!(high.touches(at - Vec3::new(30.0, 0.05, 30.0), at + Vec3::new(30.0, 0.05, 30.0)));
    }

    #[test]
    fn a_board_that_flew_off_does_not_move_the_picture() {
        let at = Vec3::new(3.0, 0.0, 4.0);
        let mut points = standing(at);
        let before = Cast::new(sun("DownTown"), &points).unwrap();
        points.push(at + Vec3::new(9.0, 0.0, 9.0));
        let after = Cast::new(sun("DownTown"), &points).unwrap();
        assert!((before.map.transform_point3(at) - after.map.transform_point3(at)).length() < 0.05);
        assert!(Cast::new(sun("DownTown"), &[]).is_none() && Cast::new(sun("DownTown"), &[Vec3::NAN]).is_none());
    }

    #[test]
    fn the_picture_moves_by_whole_texels() {
        let texel = 1.0 / TEXELS as f32;
        let fixed = Vec3::new(40.0, 0.0, 40.0);
        for i in 0..20 {
            let at = fixed + Vec3::new(i as f32 * 0.0037, 0.0, i as f32 * 0.0021);
            let t = Cast::new(sun("University"), &standing(at)).unwrap().map.transform_point3(fixed);
            let first = Cast::new(sun("University"), &standing(fixed)).unwrap().map.transform_point3(fixed);
            for d in [(t.x - first.x) / texel, (t.y - first.y) / texel] {
                assert!((d - d.round()).abs() < 0.05, "{d}");
            }
        }
    }

    #[test]
    fn joints_and_ranges_are_gathered() {
        let v = [(Vec3::X, [3, 1, 0, 0], [200, 55, 0, 0]), (Vec3::X * 3.0, [3, 1, 0, 0], [200, 55, 0, 0]), (Vec3::Y, [7, 0, 0, 0], [255, 0, 0, 0])];
        assert_eq!(joint_centres(v.into_iter()), vec![(3, Vec3::X * 2.0), (7, Vec3::Y)]);
        assert_eq!(joined(vec![(30, 10), (0, 30), (60, 6)]), vec![(0, 40), (60, 6)]);
    }
}
