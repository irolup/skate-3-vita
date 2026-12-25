//! The lines of the AI skaters in a contest or a 1-Up, from the tricks their puppets start. NOT RETAIL: retail's riders
//! are simulated skaters whose own scoring banks their lines (upstream runs them too); the Vita has no simulated tier.
//! Ours: each trick a rider starts counts its catalog points (the player's scoring table) and its category; a line is
//! its points times its trick count (at most [`MAX_MULTIPLIER`]) and is banked after [`LINE_GAP`] ticks without a trick.
use std::collections::BTreeMap;

/// Ticks without a new trick that end a rider's line.
pub const LINE_GAP: u64 = 120;
/// The line's multiplier stops at this many tricks.
pub const MAX_MULTIPLIER: u32 = 5;
/// The categories a line counts (as the scoring runtime's banked lines).
pub const CATEGORIES: usize = crate::scoring_runtime::SEQUENCE_CATEGORIES;

/// A trick an AI rider started this tick: its competitor id, catalog points and category (`score_type`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiderTrick {
    pub rider: u32,
    pub points: f32,
    pub category: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub points: f32,
    pub count: u32,
    pub tricks: [u16; CATEGORIES],
    last: u64,
}

impl Line {
    pub fn score(&self) -> f32 {
        self.points * self.count.min(MAX_MULTIPLIER) as f32
    }
}

#[derive(Clone, Debug, Default)]
pub struct RiderLines {
    open: BTreeMap<u32, Line>,
}

impl RiderLines {
    /// Adds the trick to its rider's line; true when it opened the line.
    pub fn add(&mut self, t: RiderTrick, tick: u64) -> bool {
        let opened = !self.open.contains_key(&t.rider);
        let line = self.open.entry(t.rider).or_default();
        line.points += t.points;
        line.count += 1;
        if let Some(c) = line.tricks.get_mut(t.category) {
            *c += 1;
        }
        line.last = tick;
        opened
    }

    /// The rider's line in progress.
    pub fn running(&self, rider: u32) -> Option<&Line> {
        self.open.get(&rider)
    }

    /// The lines that ended by `tick` (no trick for [`LINE_GAP`] ticks), in rider order.
    pub fn ended(&mut self, tick: u64) -> Vec<(u32, Line)> {
        let done: Vec<u32> = self.open.iter().filter(|(_, l)| tick.saturating_sub(l.last) >= LINE_GAP).map(|(r, _)| *r).collect();
        done.into_iter().filter_map(|r| self.open.remove(&r).map(|l| (r, l))).collect()
    }

    pub fn clear(&mut self) {
        self.open.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_multiplies_by_its_tricks_and_ends_after_a_gap() {
        let mut lines = RiderLines::default();
        let t = |points| RiderTrick { rider: 1, points, category: 3 };
        assert!(lines.add(t(100.0), 10));
        assert!(!lines.add(t(200.0), 50));
        assert_eq!(lines.running(1).map(Line::score), Some(600.0));
        assert!(lines.ended(50 + LINE_GAP - 1).is_empty());
        let ended = lines.ended(50 + LINE_GAP);
        assert_eq!((ended.len(), ended[0].1.score(), ended[0].1.tricks[3]), (1, 600.0, 2));
        for _ in 0..7 {
            lines.add(t(100.0), 400);
        }
        assert_eq!(lines.running(1).map(Line::score), Some(700.0 * MAX_MULTIPLIER as f32));
    }
}
