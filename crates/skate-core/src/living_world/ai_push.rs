//! The AI skater's push: PathController push intents while slower than its line (b341, 8246BAA8 / 8246B4C8).
//! Retail mechanism, foot choice (b347) and brake: docs/hails-additions/26e-living-world-skater-ai.md#ai-skater-push

use super::replay::{node_events, node_flags, ReplayLine};
use super::Vec3;

/// Retail values (data-driven, mod-tunable through `npc_push` in the world tuning).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PushSettings {
    /// AI skaters push at all (ours; retail always does).
    pub enabled: bool,
    /// Base factor of the target speed below which the skater pushes (`0x8208F68C`, 0.97).
    pub factor: f32,
    /// The reduced factor and the multiplier of each reducing condition (`0x820D06C0`, 0.3).
    pub reduce: f32,
    /// A start-trick node this close ahead, in recorded frames, reduces the factor (`pc+0x308` < 40)...
    pub trick_frames: u32,
    /// ...when the skater is faster than this, m/s (`0x82060C50`, 2.0).
    pub trick_min_speed: f32,
    /// An off-board node this close ahead, in recorded frames, reduces the factor (`pc+0x354` < 60).
    pub off_board_frames: u32,
    /// The look-aheads only count within this distance of the line, m (`sub_824690B0` / `sub_824691A0`, 3.0).
    pub look_ahead_distance: f32,
    /// A line slope (rise over run) below this reduces the factor (`0x822572AC`, -0.22).
    pub downhill_slope: f32,
    /// Faster than this reduces the factor, m/s (`0x82257278`, 11.0).
    pub fast_speed: f32,
    /// No push with a heading error this large or larger, radians (tunable `86923C10`, 40 degrees).
    pub max_heading_error: f32,
    /// Off the line by more than this (m, tunable `A8027415`, 2.0) the target is at least `min_target` (m/s,
    /// tunable `8213474C`, 4.0).
    pub off_line_distance: f32,
    pub min_target: f32,
    /// A fixed foot for every push (mod override: `Some(true)` = `RightPush`); `None` = retail's stance rule.
    pub right_foot: Option<bool>,
    /// OURS, opt-in (off = retail): NPC skaters pump down slopes through the player's auto pump intents
    /// ([`super::autopilot_brain::pump_magnitude`]); retail AI never posts them (research npc-auto-pump). The player
    /// autopilot always pumps.
    pub auto_pump: bool,
}

impl Default for PushSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            factor: 0.97,
            reduce: 0.3,
            trick_frames: 40,
            trick_min_speed: 2.0,
            off_board_frames: 60,
            look_ahead_distance: 3.0,
            downhill_slope: -0.22,
            fast_speed: 11.0,
            max_heading_error: 40f32.to_radians(),
            off_line_distance: 2.0,
            min_target: 4.0,
            right_foot: None,
            auto_pump: false,
        }
    }
}

/// The trick categories that never push (`sub_8246B4C8`).
pub const NO_PUSH_CATEGORIES: [u8; 4] = [4, 7, 10, 12];
/// The stuck stage that never pushes (`pc+0x238`).
pub const NO_PUSH_STUCK_STAGE: u8 = 4;

/// What the push writer sees this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PushInput {
    /// The skater's speed, m/s (`pc+808`).
    pub speed: f32,
    /// The shaped target speed, m/s ([`target_speed`], then the avoider's shaping).
    pub target: f32,
    /// The trick slot's category (`pc+0x340`).
    pub category: u8,
    /// The stuck tracker's stage (`pc+0x238`).
    pub stuck_stage: u8,
    /// The line direction points against the board's forward.
    pub against_forward: bool,
    /// Angle between the skater's facing and the line, radians (`pc+0x338`).
    pub heading_error: f32,
    /// Recorded frames to the next start-trick / off-board node, when within the look-ahead ([`frames_to`]).
    pub trick_frames: Option<u32>,
    pub off_board_frames: Option<u32>,
    /// The line slope at the cursor ([`slope`]).
    pub slope: f32,
    /// The skater's stance-mirror and riding-fakie bits (`SkaterAnimation::stance()`), which pick the foot.
    pub mirrored: bool,
    pub fakie: bool,
}

/// The recorded step's speed (x 60), floored when the skater is far off the line (`sub_8246BAA8`); the avoider
/// shapes it after this.
pub fn target_speed(step: Vec3, off_line: f32, s: &PushSettings) -> f32 {
    let v = step.map(|x| x * super::ai_record::FRAMES_PER_SECOND);
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if off_line > s.off_line_distance { speed.max(s.min_target) } else { speed }
}

/// Rise over horizontal run of the recorded step (`sub_8246B9C0`: 0 when the run is under 0.001). Retail takes the
/// recorded position (`pc+0x1E0`) and a second point; the step (`pc+0x1F0`) as that difference is inferred.
pub fn slope(step: Vec3) -> f32 {
    let run = step[0].hypot(step[2]);
    if run < 0.001 { 0.0 } else { step[1] / run }
}

/// Recorded frames from (`node`, `into`) to the first later node `pred` accepts, if it is under `limit` frames away
/// (the walk of `sub_82456550`, as [`super::ai_signals::upcoming_start`]).
pub fn frames_to(line: &ReplayLine, node: u32, into: u32, limit: u32, pred: impl Fn(&super::replay::ReplayNode) -> bool) -> Option<u32> {
    let mut ahead = -i64::from(into);
    for n in line.nodes.iter().skip(node as usize + 1) {
        ahead += i64::from(n.frames);
        if ahead >= i64::from(limit) {
            return None;
        }
        if pred(n) {
            return Some(ahead.max(0) as u32);
        }
    }
    None
}

/// The next start-trick node's distance in frames (for [`PushInput::trick_frames`]).
pub fn trick_frames(line: &ReplayLine, node: u32, into: u32, s: &PushSettings) -> Option<u32> {
    frames_to(line, node, into, s.trick_frames, |n| n.event == node_events::START_TRICK)
}

/// The next off-board node's distance in frames (for [`PushInput::off_board_frames`]).
pub fn off_board_frames(line: &ReplayLine, node: u32, into: u32, s: &PushSettings) -> Option<u32> {
    frames_to(line, node, into, s.off_board_frames, |n| n.flags & node_flags::OFF_BOARD != 0)
}

/// `sub_8246B4C8`'s direction gate: the line against the facing of `sub_82468FC0`, the effective forward negated while
/// riding fakie.
pub fn against_line(forward: Vec3, fakie: bool, along: Vec3) -> bool {
    let sign = if fakie { -1.0 } else { 1.0 };
    (forward[0] * along[0] + forward[1] * along[1] + forward[2] * along[2]) * sign < 0.0
}

/// The push intents of this tick, or `None` (`sub_8246B4C8`). The caller runs it only on the ground, on the board,
/// outside a hold, and below the target (at or above it retail brakes instead).
pub fn push(input: &PushInput, s: &PushSettings) -> Option<[(&'static str, f32); 3]> {
    if !s.enabled || input.speed >= input.target {
        return None;
    }
    if NO_PUSH_CATEGORIES.contains(&input.category) || input.stuck_stage == NO_PUSH_STUCK_STAGE || input.against_forward {
        return None;
    }
    let trick_near = input.trick_frames.is_some_and(|f| f < s.trick_frames) && input.speed > s.trick_min_speed;
    let mut k = if trick_near { s.reduce } else { s.factor };
    if input.off_board_frames.is_some_and(|f| f < s.off_board_frames) {
        k *= s.reduce;
    }
    if input.slope < s.downhill_slope {
        k *= s.reduce;
    }
    if input.speed > s.fast_speed {
        k *= s.reduce;
    }
    if k * input.target <= input.speed || input.heading_error.abs() >= s.max_heading_error {
        return None;
    }
    let right = s.right_foot.unwrap_or(input.mirrored != input.fakie);
    Some([(if right { "RightPush" } else { "LeftPush" }, 1.0), ("NewPush", 1.0), ("Pushing", 1.0)])
}

/// Why [`push`] gave no push for `input` (for logs), or `None` when it pushes.
pub fn no_push_reason(input: &PushInput, s: &PushSettings) -> Option<&'static str> {
    if push(input, s).is_some() {
        return None;
    }
    Some(if !s.enabled {
        "disabled"
    } else if input.speed >= input.target {
        "at target"
    } else if NO_PUSH_CATEGORIES.contains(&input.category) {
        "trick category"
    } else if input.stuck_stage == NO_PUSH_STUCK_STAGE {
        "stuck"
    } else if input.against_forward {
        "against the line"
    } else if input.heading_error.abs() >= s.max_heading_error {
        "heading"
    } else {
        "reduced factor"
    })
}

/// skate_vita, NOT RETAIL: the puppet skaters replay recorded lines (no motion graph, no push intents), so a push is
/// read back from the line: the recorded speed grows more than gravity explains. Retail's no-push gates still apply.
pub const RECORDED_PUSH_GAIN: f32 = 0.6;
/// The recorded frames looked ahead for the speed gain, and the fewest of them that say anything.
const RECORDED_PUSH_WINDOW: u32 = 30;
const RECORDED_PUSH_MIN_WINDOW: u32 = 15;

/// Whether the recorded skater is pushing at (`node`, `into`) ([`RECORDED_PUSH_GAIN`]).
pub fn recorded_push(line: &ReplayLine, node: u32, into: u32, s: &PushSettings) -> bool {
    let ground = |n: &super::replay::ReplayNode| n.flags & (node_flags::AIRBORNE | node_flags::OFF_BOARD) == 0;
    let speed = |step: Vec3| (step[0] * step[0] + step[1] * step[1] + step[2] * step[2]).sqrt() * super::ai_record::FRAMES_PER_SECOND;
    let Some(here) = line.nodes.get(node as usize).filter(|n| ground(n)) else { return false };
    let v = speed(here.step);
    if !s.enabled || v >= s.fast_speed || slope(here.step) < s.downhill_slope {
        return false;
    }
    if (v > s.trick_min_speed && trick_frames(line, node, into, s).is_some()) || off_board_frames(line, node, into, s).is_some() {
        return false;
    }
    let (mut last, mut frames, mut run) = (here, 0u32, 0.0f32);
    for n in line.nodes.iter().skip(node as usize + 1) {
        if frames >= RECORDED_PUSH_WINDOW || !ground(n) {
            break;
        }
        run += speed([0, 1, 2].map(|k| n.position[k] - last.position[k])) / super::ai_record::FRAMES_PER_SECOND;
        frames += u32::from(n.frames);
        last = n;
    }
    if frames < RECORDED_PUSH_MIN_WINDOW || run < 0.1 {
        return false;
    }
    let gain = (speed(last.step) - v) / (frames as f32 / super::ai_record::FRAMES_PER_SECOND);
    gain + 9.81 * (last.position[1] - here.position[1]) / run > RECORDED_PUSH_GAIN
}

/// The brake writer's values (`sub_8246B810`, research b347; data-driven, mod-tunable through `npc_push`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrakeSettings {
    /// AI skaters brake at all (ours; retail always does).
    pub enabled: bool,
    /// Brake when speed x this exceeds the target (`0x820D06C0`, 0.3)...
    pub factor: f32,
    /// ...or x this with an off-board node ahead (`0x822F9418`, 0.12).
    pub off_board_factor: f32,
    /// Uphill steeper than this (`0x820C2070`, 0.22) multiplies the factor by `uphill_factor` (`0x82181B90`, 0.4).
    pub uphill_slope: f32,
    pub uphill_factor: f32,
    /// The magnitude reaches 1 this far (m/s) past the threshold (tunable `7E7024BD`, 0.1).
    pub ramp: f32,
    /// No brake with a heading error this large or larger, radians (tunable `8AC7C833`, 40 degrees).
    pub max_heading_error: f32,
}

impl Default for BrakeSettings {
    fn default() -> Self {
        Self { enabled: true, factor: 0.3, off_board_factor: 0.12, uphill_slope: 0.22, uphill_factor: 0.4, ramp: 0.1, max_heading_error: 40f32.to_radians() }
    }
}

/// The trick category that brakes with `ManualBrake` (a manual).
pub const MANUAL_CATEGORY: u8 = 8;

/// The brake intent of this tick, or `None` (`sub_8246B810`). Runs where the push does not: at or above the target.
/// `on_line` = the line cursor is past its first node (`pc+0x28C` >= 1). Retail brakes only when speed x factor is
/// above the target (about 3.3 x the target on flat ground), so between the target and that it glides.
pub fn brake(input: &PushInput, on_line: bool, s: &BrakeSettings, push: &PushSettings) -> Option<(&'static str, f32)> {
    if !s.enabled || !on_line || input.speed < input.target {
        return None;
    }
    let mut k = if input.off_board_frames.is_some_and(|f| f < push.off_board_frames) { s.off_board_factor } else { s.factor };
    if input.slope > s.uphill_slope {
        k *= s.uphill_factor;
    }
    let over = input.speed * k - input.target;
    if over <= 0.0 || input.heading_error.abs() >= s.max_heading_error {
        return None;
    }
    let magnitude = if s.ramp > 0.0 { (over / s.ramp).min(1.0) } else { 1.0 };
    Some((if input.category == MANUAL_CATEGORY { "ManualBrake" } else { "Brake" }, magnitude))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fakie_skater_travelling_along_the_line_is_not_against_it() {
        let (board, along) = ([0.0, 0.0, -1.0], [0.0, 0.0, 1.0]);
        assert!(against_line(board, false, along), "forward stance, board against the line");
        assert!(!against_line(board, true, along), "fakie: the facing is the board's other end");
        assert!(against_line(along, true, along), "fakie with the board along the line faces away");
        assert!(!against_line(along, false, along));
    }

    fn input(speed: f32, target: f32) -> PushInput {
        PushInput { speed, target, category: 0, stuck_stage: 0, against_forward: false, heading_error: 0.0, trick_frames: None, off_board_frames: None, slope: 0.0, mirrored: true, fakie: false }
    }

    #[test]
    fn pushes_below_the_factor_and_glides_near_the_target() {
        let s = PushSettings::default();
        assert_eq!(push(&input(5.0, 8.0), &s), Some([("RightPush", 1.0), ("NewPush", 1.0), ("Pushing", 1.0)]));
        // Within 3 % of the target: glide.
        assert_eq!(push(&input(7.9, 8.0), &s), None);
        // At or above the target: retail's brake branch, no push.
        assert_eq!(push(&input(8.0, 8.0), &s), None);
        assert_eq!(push(&input(5.0, 8.0), &PushSettings { right_foot: Some(false), ..s }).unwrap()[0].0, "LeftPush");
    }

    #[test]
    fn the_foot_follows_stance_and_fakie_like_retail() {
        // b347: RightPush when the stance-mirror bit differs from the riding-fakie bit.
        let s = PushSettings::default();
        let foot = |mirrored, fakie| push(&PushInput { mirrored, fakie, ..input(5.0, 8.0) }, &s).unwrap()[0].0;
        assert_eq!(foot(true, false), "RightPush", "regular, forward");
        assert_eq!(foot(false, false), "LeftPush", "goofy, forward");
        assert_eq!(foot(true, true), "LeftPush", "regular, fakie");
        assert_eq!(foot(false, true), "RightPush", "goofy, fakie");
        assert_eq!(push(&PushInput { mirrored: false, ..input(5.0, 8.0) }, &PushSettings { right_foot: Some(true), ..s }).unwrap()[0].0, "RightPush", "mod override");
    }

    #[test]
    fn brakes_only_far_above_the_target_with_a_ramp() {
        let (b, p) = (BrakeSettings::default(), PushSettings::default());
        // Flat: 0.3 x speed must beat the target, so 20 m/s brakes against 5 and glides against 7.
        assert_eq!(brake(&input(20.0, 7.0), true, &b, &p), None);
        let (key, m) = brake(&input(20.0, 5.95), true, &b, &p).unwrap();
        assert_eq!(key, "Brake");
        assert!((m - 0.5).abs() < 1e-4, "ramp: 0.05 past the threshold over 0.1 = {m}");
        assert_eq!(brake(&input(20.0, 5.0), true, &b, &p).unwrap().1, 1.0);
        // Below the target the push writer runs instead; off the first node, or turned away, no brake.
        assert_eq!(brake(&input(4.0, 5.0), true, &b, &p), None);
        assert_eq!(brake(&input(20.0, 5.0), false, &b, &p), None);
        assert_eq!(brake(&PushInput { heading_error: 41f32.to_radians(), ..input(20.0, 5.0) }, true, &b, &p), None);
        // Uphill (x 0.4) and an off-board node ahead (0.12) raise the threshold; a manual brakes with ManualBrake.
        assert_eq!(brake(&PushInput { slope: 0.3, ..input(20.0, 5.0) }, true, &b, &p), None);
        assert_eq!(brake(&PushInput { off_board_frames: Some(10), ..input(20.0, 5.0) }, true, &b, &p), None);
        assert_eq!(brake(&PushInput { category: MANUAL_CATEGORY, ..input(20.0, 5.0) }, true, &b, &p).unwrap().0, "ManualBrake");
    }

    #[test]
    fn fast_lines_glide_up_to_the_recorded_speed() {
        // b338's University case: 14 m/s against a 19 m/s line. Above 11 m/s the factor is 0.97 x 0.3 = 0.291.
        let s = PushSettings::default();
        assert_eq!(push(&input(14.0, 19.0), &s), None);
        assert!(push(&input(10.0, 19.0), &s).is_some(), "under 11 m/s the full factor applies");
    }

    #[test]
    fn gates_and_reductions_follow_retail() {
        let s = PushSettings::default();
        for category in NO_PUSH_CATEGORIES {
            assert_eq!(push(&PushInput { category, ..input(2.0, 8.0) }, &s), None);
        }
        assert_eq!(push(&PushInput { stuck_stage: 4, ..input(2.0, 8.0) }, &s), None);
        assert_eq!(push(&PushInput { against_forward: true, ..input(2.0, 8.0) }, &s), None);
        assert_eq!(push(&PushInput { heading_error: 41f32.to_radians(), ..input(2.0, 8.0) }, &s), None);
        // A trick 30 frames ahead above 2 m/s: factor 0.3, so 3 m/s against 8 m/s glides.
        assert_eq!(push(&PushInput { trick_frames: Some(30), ..input(3.0, 8.0) }, &s), None);
        assert!(push(&PushInput { trick_frames: Some(30), ..input(1.5, 8.0) }, &s).is_some(), "at or below 2 m/s the trick does not reduce");
        // Downhill and an off-board node each multiply by 0.3.
        assert_eq!(push(&PushInput { slope: -0.3, ..input(3.0, 8.0) }, &s), None);
        assert_eq!(push(&PushInput { off_board_frames: Some(10), ..input(3.0, 8.0) }, &s), None);
        assert!(push(&PushInput { slope: -0.2, ..input(3.0, 8.0) }, &s).is_some());
        assert_eq!(push(&input(2.0, 8.0), &PushSettings { enabled: false, ..s }), None);
    }

    #[test]
    fn a_recorded_push_is_a_speed_gain_gravity_does_not_explain() {
        use super::super::replay::ReplayNode;
        // Nodes 5 frames apart on a straight line: `speed(i)` m/s, `drop` metres of height lost per node.
        let line = |speed: &dyn Fn(usize) -> f32, drop: f32| {
            let mut x = 0.0;
            let nodes = (0..40)
                .map(|i| {
                    let step = speed(i) / 60.0;
                    let n = ReplayNode { position: [x, -drop * i as f32, 0.0], step: [step, 0.0, 0.0], board: [127; 4], skater: [127; 4], frames: 5, event: 0, flags: 0, jump: None, width: [0; 2] };
                    x += step * 5.0;
                    n
                })
                .collect();
            ReplayLine { id: [0; 16], flags: 0, skill: -1, nodes, jumps: Vec::new(), groups: Vec::new() }
        };
        let s = PushSettings::default();
        let gaining = |i: usize| 3.0 + 0.1 * i as f32; // 1.2 m/s2
        assert!(recorded_push(&line(&gaining, 0.0), 0, 0, &s));
        assert!(!recorded_push(&line(&|_| 5.0, 0.0), 0, 0, &s), "steady speed");
        // The same gain down a slope that gives more than that on its own.
        assert!(!recorded_push(&line(&gaining, 0.06), 0, 0, &s));
        // Steady speed uphill is held by pushing.
        assert!(recorded_push(&line(&|_| 5.0, -0.05), 0, 0, &s));
        assert!(!recorded_push(&line(&|i| 12.0 + 0.1 * i as f32, 0.0), 0, 0, &s), "faster than retail pushes");
        let mut air = line(&gaining, 0.0);
        air.nodes[0].flags = node_flags::AIRBORNE;
        assert!(!recorded_push(&air, 0, 0, &s));
        let mut trick = line(&gaining, 0.0);
        trick.nodes[4].event = node_events::START_TRICK;
        assert!(!recorded_push(&trick, 0, 0, &s), "a trick 20 frames ahead");
        let mut off = line(&gaining, 0.0);
        off.nodes[8].flags = node_flags::OFF_BOARD;
        assert!(!recorded_push(&off, 0, 0, &s));
    }

    #[test]
    fn target_speed_floors_far_off_the_line_and_slope_is_rise_over_run() {
        let s = PushSettings::default();
        let step = [0.05, 0.0, 0.0]; // 3 m/s
        assert!((target_speed(step, 1.0, &s) - 3.0).abs() < 1e-5);
        assert!((target_speed(step, 2.5, &s) - 4.0).abs() < 1e-5);
        assert!((slope([3.0, -1.0, 4.0]) + 0.2).abs() < 1e-6);
        assert_eq!(slope([0.0, 1.0, 0.0]), 0.0);
    }
}
