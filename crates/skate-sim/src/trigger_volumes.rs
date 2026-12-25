//! The player's trigger query points (upstream `skate-game/src/trigger_volumes.rs` `player_points` at `06f27a5c`;
//! the rest of that module, the Bevy volume registry and its messages, is replaced by `challenges::ChallengeSlot`).

/// The tracked entity's points the trigger manager reads (retail vtable +12 / +16 / +20, notes
/// `triggers-volumes-re.md`): the feet (the animation root on the ground), the head and the hips.
pub(crate) fn player_points(skater: &crate::physics::SkaterRuntime) -> [[f32; 3]; 3] {
    const HEAD: usize = 1;
    const HIPS: usize = 23;
    let parts = skater.skeleton.part_transforms();
    let p = |i: usize| -> [f32; 3] {
        let t = parts[i][3];
        [t[0], t[1], t[2]]
    };
    let root = skater.animated_skeleton.roots.animation_to_world[3];
    [[root[0], root[1], root[2]], p(HEAD), p(HIPS)]
}
