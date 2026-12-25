//! Profile preferences from skate-game `customiser.rs` (`cb79689`): `apply_preferences`
//! and its `scalar` helper, unchanged. The customiser UI is not copied. skate-game ran
//! `apply_preferences` every frame (PreUpdate) with the current profile, so the
//! simulation always saw these values; the game loop does the same.
use serde_json::Value;

fn scalar(profile: &Value, key: &str, initial: f64) -> f64 {
    profile
        .pointer(&format!("/{}", key.replace('.', "/")))
        .and_then(Value::as_f64)
        .unwrap_or(initial)
}

/// The simulation profile of a character played in Free Play (skate_vita): its record's natural stance and its own
/// animation style (GetCACSettings 82590B50). NOT RETAIL YET: the record's trucks, wheels, posture and gestures are not
/// exported; a new skater's stand in.
pub fn character_profile(key: &str, record: &str) -> Value {
    use skate_core::living_world::stance;
    let natural = stance::resolve(crate::living_world::npc_skaters::stance_table(), &Default::default(), record);
    let style = crate::skater_animation::PRO_STYLES.iter().position(|(k, _)| *k == key).map_or(3, |i| i + 4);
    serde_json::json!({ "truck": 0.7, "wheel": 0.7, "stance": natural.natural_stance(), "style": style, "posture": 0 })
}

pub(crate) fn apply_preferences(
    profile: &Value,
    physics: &mut crate::physics::GamePhysics,
    animation: &mut crate::skater_animation::SkaterAnimation,
) {
    physics.set_equipment_preferences(
        scalar(profile, "truck", 0.7) as f32,
        scalar(profile, "wheel", 0.7) as f32,
    );
    physics.set_gesture_preferences(profile["gestures"].as_object().map(|g| {
        // ResetGestureSet824FA730 marks all 37 entries available and selects
        // the first four in table order for Up,Down,Left,Right.
        std::array::from_fn(|i| {
            g.get(&i.to_string())
                .and_then(Value::as_u64)
                .unwrap_or(i as u64) as u32
        })
    }));
    animation.set_customisation(
        scalar(profile, "stance", 1.) as u32,
        scalar(profile, "style", 0.) as u32,
    );
    animation
        .motion
        .animation
        .posture
        .set_profile(scalar(profile, "posture", 0.) as u32);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_character_rides_its_own_stance_and_style() {
        let p = super::character_profile("chris_cole", "chris_cole");
        assert_eq!((p["stance"].as_u64(), p["style"].as_u64()), (Some(0), Some(3)), "regular, Aggressive");
        let p = super::character_profile("rob_dyrdek", "rob_dyrdek");
        assert_eq!((p["stance"].as_u64(), p["style"].as_u64()), (Some(1), Some(9)), "goofy, his own");
        assert_eq!(super::character_profile("deerman", "deerman_of_darkwoods")["stance"].as_u64(), Some(1));
    }
}
