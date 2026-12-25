//! 8289B928 actor eligibility and 82BFBC18 checkpoint geometry checks.

use skate_core::{math::Vector3, physics::board_world::BoardWorld};
use skate_data::collections::Collections;


pub(super) struct Validation {
    slope: f32,
    max_drop: f32,
    clearance_length: f32,
    clearance_radius: f32,
}
impl Validation {
    pub fn load(root: &std::path::Path) -> Result<Self, String> {
        let c = Collections::load(root)?;
        let f = |name| c.float("Hash_12B64C0E804B0853", "default", name);
        Ok(Self {
            slope: f("Hash_ADD032CACF6A1C15")?,
            max_drop: f("Hash_8ABE098D3806D273")?,
            clearance_length: f("Hash_C0526C883AF0ECCA")?,
            clearance_radius: f("Hash_CEB092E418A5B001")?,
        })
    }
    /// `props`: the prop collision layer (dropped items, moved park pieces, DMOs), which retail's one collision world
    /// holds with the rest; the ground is the nearest hit of the two and the clearance must be free in both.
    pub fn check(&self, world: &BoardWorld, props: Option<&BoardWorld>, position: [f32; 4]) -> bool {
        if !position.iter().all(|v| v.is_finite()) {
            return false;
        }
        let start = Vector3::new(position[0], position[1] + 0.1, position[2]);
        let end = Vector3::new(start.x, start.y - 10., start.z);
        let hits = [Some(world), props].into_iter().flatten().filter_map(|w| w.query_thin_line(start, end).ok().flatten());
        let Some(hit) = hits.max_by(|a, b| a.geometry.position.y.total_cmp(&b.geometry.position.y)) else {
            return false;
        };
        //82BFBE30: CTR jump chain, including the zero-case fallthrough.
        let surface = (hit.tag >> 7) & 31;
        if hit.geometry.normal.y < self.slope
            || start.y - hit.geometry.position.y > self.max_drop
            || matches!(surface, 5 | 6 | 9 | 12 | 13)
        {
            return false;
        }
        let lower = Vector3::new(start.x, start.y + self.clearance_radius, start.z);
        let upper = Vector3::new(lower.x, lower.y + self.clearance_length, lower.z);
        [Some(world), props].into_iter().flatten().all(|w| matches!(w.query_swept_line(lower, upper, self.clearance_radius), Ok(None)))
    }
}

#[cfg(test)]
mod tests {
    /// film_univ_09's start under startpark_progression stands on decks the layout moved (prop layer): a marker may be
    /// set there, which the static world alone refuses (its line finds the floor 2 m below). Data-gated:
    /// `SKATE3_ASSET_ROOT` and `SKATE3_CATALOG_PAK`.
    #[test]
    #[ignore = "needs the private install data and a baked catalogue"]
    fn a_marker_can_be_set_on_a_moved_park_piece() {
        let assets = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        crate::physics::dropped::mount_catalog(std::path::Path::new(&std::env::var_os("SKATE3_CATALOG_PAK").expect("SKATE3_CATALOG_PAK")), &assets);
        let mut map = skate_data::skate_map::SkateMap::load(&assets.join("../maps/StartPark.skate")).unwrap();
        map.extensions.push(crate::park_bake::bake(&assets, "Starter_Fullpark").unwrap().0);
        let mut session = crate::live::Session::load_map(&assets, "Normal", Some(map)).unwrap();
        let neutral = skate_core::input::xbox::XboxState::default();
        for _ in 0..30 {
            session.step(neutral);
        }
        session.dropper = Some(crate::object_dropper::world::Dropper::load(&assets, &session.physics, Some("StartPark")).unwrap());
        let progression = skate_data::vfs::read(&assets.join(crate::object_dropper::world::PARKS).join("startpark_progression.park")).unwrap();
        session.dropper.as_mut().unwrap().load_park(&progression, Some("StartPark"), &mut session.physics, &assets).unwrap();
        let top = session.physics.ground_below(-23.3, 7.13, 3.8).unwrap();
        let validation = super::Validation::load(&assets).unwrap();
        let at = [-23.3, top, 7.13, 1.0];
        assert!(!validation.check(session.physics.world(), None, at), "the static world alone sees the floor below");
        assert!(validation.check(session.physics.world(), session.physics.prop_world(), at), "on the decks' top ({top})");
    }
}
