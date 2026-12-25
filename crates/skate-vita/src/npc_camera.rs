//! The camera on an NPC skater (the 1-Up's pro on its turn, retail Online.SwitchCamera). NOT RETAIL: retail shows that
//! skater's own gameplay camera, which needs a simulated skater; this follows behind the puppet. It does not avoid walls.
use glam::{Mat4, Vec3};

const BACK: f32 = 3.5;
const UP: f32 = 1.6;
const LOOK_UP: f32 = 0.9;

#[derive(Default)]
pub struct Follow {
    /// The eye and the travel direction, smoothed; None until it follows someone.
    state: Option<(Vec3, Vec3)>,
}

impl Follow {
    pub fn reset(&mut self) {
        self.state = None;
    }

    /// The view matrix and eye for a skater at `root` that moved `step` over the last tick. `facing` is used until it
    /// moves (the player's camera).
    pub fn view(&mut self, root: Vec3, step: Vec3, facing: Vec3, dt: f32) -> (Mat4, Vec3) {
        let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
        let travel = Some(flat(step)).filter(|s| s.length() > 0.01).map(|s| s.normalize());
        let turn = 1.0 - (-4.0 * dt).exp();
        let (eye, dir) = match self.state {
            // A jump (the pro placed at a start spot) is cut to, not flown to.
            Some((eye, dir)) if eye.distance(root) < BACK + 5.0 => {
                let dir = travel.map_or(dir, |t| dir.lerp(t, turn).normalize_or(t));
                let wanted = root - dir * BACK + Vec3::Y * UP;
                (eye.lerp(wanted, 1.0 - (-8.0 * dt).exp()), dir)
            }
            _ => {
                let dir = travel.or_else(|| Some(flat(facing)).filter(|f| f.length() > 0.01).map(|f| f.normalize())).unwrap_or(Vec3::NEG_Z);
                (root - dir * BACK + Vec3::Y * UP, dir)
            }
        };
        self.state = Some((eye, dir));
        (Mat4::look_at_rh(eye, root + Vec3::Y * LOOK_UP, Vec3::Y), eye)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_behind_the_skater_and_cuts_to_a_new_spot() {
        let mut f = Follow::default();
        let (_, eye) = f.view(Vec3::ZERO, Vec3::ZERO, Vec3::X, 1.0 / 60.0);
        assert_eq!(eye, Vec3::new(-BACK, UP, 0.0));
        let mut root = Vec3::ZERO;
        let mut eye = eye;
        for _ in 0..240 {
            root.z += 0.1;
            eye = f.view(root, Vec3::new(0.0, 0.0, 0.1), Vec3::X, 1.0 / 60.0).1;
        }
        assert!(eye.z < root.z - BACK * 0.9 && eye.x.abs() < 0.2, "{eye} {root}");
        let (_, eye) = f.view(Vec3::new(100.0, 0.0, 0.0), Vec3::ZERO, Vec3::X, 1.0 / 60.0);
        assert_eq!(eye, Vec3::new(100.0 - BACK, UP, 0.0));
    }
}
