//! Original S3 Fill825999F0; emissions8259ACF0..8259AD94.
//! Derived controller-space values: graph filters own stance/mirror transforms.
use super::{controller::DerivedControllerInput, riding_intentions::RidingIntent};
#[cfg(test)]
mod tests;

pub fn produce(controller: &DerivedControllerInput) -> Vec<RidingIntent> {
    let words = controller.words();
    let left_x = f32::from_bits(words[7]);
    let right_x = f32::from_bits(words[9]);
    let right_y = f32::from_bits(words[10]);
    // S3 adds both X axes. S2 Fill825FB4C8 uses right X alone: do not copy it.
    let sum = left_x + right_x;
    let lower = if -1.0 - sum >= 0.0 { -1.0 } else { sum };
    let translation = if 1.0 - lower >= 0.0 { lower } else { 1.0 };
    // 8259A244..A2D0: a fresh press of X, A or B (packed bits 23, 21, 20) is the grind's exit; no gate here, the grind
    // decides (82D40D90). Emitted through descriptor 830BFD8C.
    let pressed = words[13] & !words[6];
    let exit = pressed & (1 << 23 | 1 << 21 | 1 << 20) != 0;
    [
        ("GrindBalanceX", -left_x),
        ("PhysGrindTranslation", translation),
        ("PhysGrindStabilityNudge", left_x),
        ("PhysGrindUpDown", right_y),
        ("ExitGrind", if exit { 1.0 } else { 0.0 }),
    ]
    .into_iter()
    .filter(|(_, value)| *value != 0.0)
    .map(|(name, value)| RidingIntent { name, value })
    .collect()
}
