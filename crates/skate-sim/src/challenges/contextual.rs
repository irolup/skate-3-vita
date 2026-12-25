//! The movable objects under the player (Phase 5, Flat Blaster), as retail keeps them for its objective calls
//! (skater +0x36EC, rebuilt every tick by `82DA7888` / `82DA6F58`): an object with an EEntityType counts while the
//! segment from the skater straight down meets its box below the skater (`82DA6DB8`), or while one of its rails is
//! ground. `DMOs.IsOverDMO` reads the list itself; a finished air compares three of them (`82C74738`): what the player
//! took off from, what was there during the air and what they landed on.
use skate_core::challenges::objectives::Achievement;
use skate_core::math::{Basis3, Vector3};

/// How far down the segment goes (`82DA6DB8`: 10 m), and how far below the skater the hit must be.
pub const REACH: f32 = 10.0;
const BELOW: f32 = 0.001;
/// The objects ground in the last ticks before an air belong to its takeoff (`82DA7888` keeps 8 lists).
const GRIND_TICKS: u64 = 8;

/// An object of the list: its body and its EEntityType.
pub type Seen = (u32, u32);

/// The segment from `point` straight down meets the box (middle, axes, half sizes) below the point.
pub fn below(point: [f32; 3], middle: Vector3, basis: &Basis3, half: Vector3) -> bool {
    let from = [point[0] - middle.x, point[1] - middle.y, point[2] - middle.z];
    let (mut near, mut far) = (0.0f32, REACH);
    for (axis, half) in basis.columns.iter().zip([half.x, half.y, half.z]) {
        let at = from[0] * axis[0] + from[1] * axis[1] + from[2] * axis[2];
        let down = -axis[1];
        if down.abs() < 1e-6 {
            if at.abs() > half {
                return false;
            }
            continue;
        }
        let (a, b) = ((-half - at) / down, (half - at) / down);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return false;
        }
    }
    near > BELOW
}

/// The player's airs over objects while a challenge asks for them.
#[derive(Clone, Debug, Default)]
pub struct Contextual {
    /// The list of this tick.
    pub now: Vec<Seen>,
    in_air: bool,
    takeoff: Vec<Seen>,
    during: Vec<Seen>,
    ground: Vec<(u64, Seen)>,
    /// What the last finished air did (replaced by the next one's end).
    pub last_air: Vec<Achievement>,
}

fn add(list: &mut Vec<Seen>, seen: Seen) {
    if !list.contains(&seen) {
        list.push(seen);
    }
}

impl Contextual {
    /// One tick: the list in `self.now` (the caller filled it), the object whose rail is ground, and whether the
    /// player is in the air.
    pub fn step(&mut self, tick: u64, in_air: bool, grinding: Option<Seen>) {
        self.ground.retain(|(t, _)| t + GRIND_TICKS > tick && *t <= tick);
        if let Some(g) = grinding {
            add(&mut self.now, g);
            self.ground.push((tick, g));
        }
        match (self.in_air, in_air) {
            (false, true) => {
                // The list the player left with is the last tick's (`takeoff`, kept below while on the ground).
                for i in 0..self.ground.len() {
                    add(&mut self.takeoff, self.ground[i].1);
                }
                self.during.clear();
                self.during.extend_from_slice(&self.now);
            }
            (true, true) => {
                for i in 0..self.now.len() {
                    add(&mut self.during, self.now[i]);
                }
            }
            (true, false) => {
                use skate_core::challenges::objectives::Contextual as Kind;
                self.last_air.clear();
                let (takeoff, landing) = (&self.takeoff, &self.now);
                let mut done = |kind, from: &[Seen], without: [&[Seen]; 2]| {
                    self.last_air.extend(from.iter().filter(|s| !without.iter().any(|w| w.contains(s))).map(|&(object, entity)| Achievement { kind, entity, object }));
                };
                done(Kind::AirOff, takeoff, [landing, &[]]);
                done(Kind::AirOnto, landing, [takeoff, &[]]);
                done(Kind::AirOver, &self.during, [takeoff, landing]);
            }
            (false, false) => {}
        }
        if !in_air {
            self.takeoff.clear();
            self.takeoff.extend_from_slice(&self.now);
        }
        self.in_air = in_air;
    }

    /// No challenge asks any more.
    pub fn clear(&mut self) {
        self.now.clear();
        self.in_air = false;
        self.takeoff.clear();
        self.during.clear();
        self.ground.clear();
        self.last_air.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::challenges::objectives::Contextual as Kind;

    const DUMPSTER: Seen = (7, 25);
    const RAMP: Seen = (8, 36);

    fn tick(c: &mut Contextual, t: u64, air: bool, under: &[Seen]) {
        c.now.clear();
        c.now.extend_from_slice(under);
        c.step(t, air, None);
    }

    #[test]
    fn a_jump_over_an_object_is_air_over() {
        let mut c = Contextual::default();
        tick(&mut c, 1, false, &[RAMP]);
        tick(&mut c, 2, true, &[]);
        tick(&mut c, 3, true, &[DUMPSTER]);
        tick(&mut c, 4, true, &[]);
        assert!(c.last_air.is_empty(), "the air is not over");
        tick(&mut c, 5, false, &[]);
        assert_eq!(c.last_air, vec![Achievement { kind: Kind::AirOff, entity: 36, object: 8 }, Achievement { kind: Kind::AirOver, entity: 25, object: 7 }]);
    }

    #[test]
    fn landing_on_the_object_is_onto_not_over() {
        let mut c = Contextual::default();
        tick(&mut c, 1, false, &[]);
        tick(&mut c, 2, true, &[DUMPSTER]);
        tick(&mut c, 3, false, &[DUMPSTER]);
        assert_eq!(c.last_air, vec![Achievement { kind: Kind::AirOnto, entity: 25, object: 7 }]);
        // and off it again
        tick(&mut c, 4, true, &[DUMPSTER]);
        tick(&mut c, 5, false, &[]);
        assert_eq!(c.last_air, vec![Achievement { kind: Kind::AirOff, entity: 25, object: 7 }]);
    }

    #[test]
    fn the_segment_down_meets_a_turned_box_below_only() {
        // a box 2 m wide, 1 m deep, turned 45 degrees about the vertical
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let basis = Basis3 { columns: [[h, 0.0, h], [0.0, 1.0, 0.0], [-h, 0.0, h]] };
        let (middle, half) = (Vector3::new(10.0, 1.0, 5.0), Vector3::new(1.0, 0.5, 0.5));
        assert!(below([10.0, 3.0, 5.0], middle, &basis, half));
        assert!(below([10.6, 3.0, 5.6], middle, &basis, half), "along its length");
        assert!(!below([10.6, 3.0, 4.4], middle, &basis, half), "across it");
        assert!(!below([10.0, 0.2, 5.0], middle, &basis, half), "under it");
        assert!(!below([10.0, 1.2, 5.0], middle, &basis, half), "inside it");
        assert!(!below([10.0, 12.0, 5.0], middle, &basis, half), "more than 10 m up");
    }
}
