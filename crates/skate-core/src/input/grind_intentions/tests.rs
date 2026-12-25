use super::*;

fn values(x: f32, rx: f32, ry: f32) -> Vec<(&'static str, f32)> {
    let mut words = [0; 26];
    words[7] = x.to_bits();
    words[9] = rx.to_bits();
    words[10] = ry.to_bits();
    produce(&DerivedControllerInput::from_words(words))
        .into_iter()
        .map(|i| (i.name, i.value))
        .collect()
}
#[test]
fn all_four_s3_emissions_preserve_order_and_sign() {
    assert_eq!(
        values(0.25, 0.5, -0.75),
        vec![
            ("GrindBalanceX", -0.25),
            ("PhysGrindTranslation", 0.75),
            ("PhysGrindStabilityNudge", 0.25),
            ("PhysGrindUpDown", -0.75),
        ]
    );
}
#[test]
fn translation_saturates_both_directions_and_cancellation_omits_only_it() {
    assert_eq!(values(0.75, 0.75, 0.0)[1], ("PhysGrindTranslation", 1.0));
    assert_eq!(values(-0.75, -0.75, 0.0)[1], ("PhysGrindTranslation", -1.0));
    assert_eq!(
        values(0.5, -0.5, 0.0),
        vec![("GrindBalanceX", -0.5), ("PhysGrindStabilityNudge", 0.5),]
    );
    assert!(values(0.0, -0.0, 0.0).is_empty());
}
#[test]
fn left_only_translation_distinguishes_s3_from_s2() {
    assert_eq!(values(0.5, 0.0, 0.0)[1], ("PhysGrindTranslation", 0.5));
}
/// A fresh press of X, A or B leaves the grind; a held one, or RB, does not.
#[test]
fn a_fresh_face_button_press_is_the_grind_exit() {
    let exit = |previous: u32, current: u32| {
        let mut words = [0; 26];
        words[6] = previous;
        words[13] = current;
        produce(&DerivedControllerInput::from_words(words)).iter().any(|i| i.name == "ExitGrind" && i.value == 1.0)
    };
    for bit in [20, 21, 23] {
        assert!(exit(0, 1 << bit), "bit {bit}");
        assert!(!exit(1 << bit, 1 << bit), "held bit {bit}");
        assert!(!exit(1 << bit, 0), "released bit {bit}");
    }
    assert!(exit(1 << 21, 1 << 21 | 1 << 23), "a second button while the first is held");
    assert!(!exit(0, 1 << 28));
}
