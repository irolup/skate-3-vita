//! A challenge's highlight reel (retail cHighlightGroup, PlayHighlightReel 82BCDDE8; research b1050): the kept windows
//! play one after the other as replay NIS clips, on the main thread (`PhotoReel` with `clip`), while the world holds
//! still. The main thread answers each clip with [`Reel::shown`] (played out) or [`Reel::skip`] (A: the whole reel ends).
use std::collections::VecDeque;

use skate_core::challenges::highlights::{Highlight, HighlightDefinition, Highlights};

use super::ftl::PhotoReel;
use super::presenter::Presenter;

/// The clip's scene and, when it is located, its place. NOT RETAIL: film_indu_06's sixth objective has a located scene
/// without a place (all zeros), whose camera would stand at the world's origin: no scene, the recorded camera shows it.
pub fn stage(scene: &skate_core::challenges::highlights::SceneDef) -> (String, Option<([f32; 3], [f32; 3])>) {
    match (scene.located, scene.position != [0.0; 3]) {
        (true, false) => (String::new(), None),
        (located, _) => (scene.scene.clone(), located.then_some((scene.position, scene.direction))),
    }
}

/// What the reel does after a clip.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// No reel plays.
    Idle,
    Clip(PhotoReel),
    /// The last clip is over (HighlightReelComplete).
    Complete,
}

/// What a run tells the game of its reel this tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReelOut {
    /// A clip (or a photo NIS) to play (the session answers [`super::ftl::FtlLike::reel_shown`]).
    pub clip: Option<PhotoReel>,
    /// The reel, or the photo NIS of a run that ended, is over: the view is the game's again.
    pub over: bool,
}

/// The reel's next step to the game: the clip to show, or the end. True when the reel is complete (the run is told).
pub fn send(next: Next, challenge: &str, out: &mut ReelOut, log: &mut Vec<String>) -> bool {
    match next {
        Next::Idle => false,
        Next::Clip(clip) => {
            log.push(format!("{challenge} highlight clip {} {} frames {}..{}", clip.take, clip.scene, clip.start, clip.end));
            out.clip = Some(clip);
            false
        }
        Next::Complete => {
            out.over = true;
            true
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Reel {
    pub highlights: Highlights,
    clips: VecDeque<Highlight>,
    playing: bool,
    /// Clips played this reel (a scene with several camera takes uses them in turn).
    played: usize,
    /// The main thread's answer, for the next step.
    answer: Option<bool>,
    /// The world pause this reel holds (a film pauses by itself).
    paused: bool,
    /// The tick the current sequence began (SequenceBegin).
    in_sequence: bool,
    pub sequence_begin: Option<u64>,
    /// This tick.
    pub now: u64,
}

impl Reel {
    /// Once per tick: the clock and the sequence's first tick (kept after the line ends: an objective often completes
    /// once the line has landed).
    pub fn track(&mut self, tick: u64, in_sequence: bool) {
        self.now = tick;
        if in_sequence && !self.in_sequence {
            self.sequence_begin = Some(tick);
        }
        self.in_sequence = in_sequence;
    }

    /// AddHighlightUsingDefinition from tick `begin` to now.
    pub fn add(&mut self, def: &HighlightDefinition, second_half: bool, begin: u64, pre: f32, post: f32) -> bool {
        let ahead = ((if pre > 0.0 { pre } else { def.pre }) * self.highlights.rules.frames_per_second) as u64;
        // 82BCDAA8: a window that starts at its end is refused.
        if begin.min(self.now).saturating_sub(ahead) >= self.now {
            return false;
        }
        self.highlights.add(def, false, second_half, begin as u32, self.now as u32, false, pre, post)
    }

    /// The group's only highlight becomes this window (Hall of Meat's best bail, a 1-Up's best line).
    pub fn replace(&mut self, def: &HighlightDefinition, begin: u64) -> bool {
        self.highlights.clear();
        self.add(def, false, begin, 0.0, 0.0)
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    /// PlayHighlightReel over every kept highlight: the first clip, or Complete at once without one. `pause`: hold the
    /// world while it plays (retail's replay NIS pauses it: modes 12 and 8).
    pub fn play(&mut self, challenge: &str, presenter: &mut Presenter, pause: bool) -> Next {
        self.clips = self.highlights.list().to_vec().into();
        (self.played, self.answer) = (0, None);
        let next = self.next(challenge);
        self.playing = matches!(next, Next::Clip(_));
        if self.playing && pause {
            self.pause(presenter, true);
        }
        next
    }

    fn next(&mut self, challenge: &str) -> Next {
        let Some(h) = self.clips.pop_front() else {
            return Next::Complete;
        };
        let take = self.played;
        self.played += 1;
        let (scene, place) = stage(&h.scene);
        Next::Clip(PhotoReel {
            start: u64::from(h.start),
            end: u64::from(h.end),
            place,
            scene,
            photographer: None,
            challenge: challenge.to_owned(),
            page: None,
            clip: true,
            take,
        })
    }

    /// The clip played out.
    pub fn shown(&mut self) {
        self.answer = Some(false);
    }

    /// A: the reel is over.
    pub fn skip(&mut self) {
        self.answer = Some(true);
    }

    /// One tick of a playing reel.
    pub fn step(&mut self, challenge: &str, presenter: &mut Presenter) -> Next {
        let Some(skipped) = self.answer.take().filter(|_| self.playing) else {
            return Next::Idle;
        };
        if skipped {
            self.clips.clear();
        }
        let next = self.next(challenge);
        if next == Next::Complete {
            self.playing = false;
            self.pause(presenter, false);
        }
        next
    }

    /// A restart or an abandon: the clip on screen must go (true when one was up).
    pub fn stop(&mut self, presenter: &mut Presenter) -> bool {
        self.clips.clear();
        self.answer = None;
        self.pause(presenter, false);
        std::mem::take(&mut self.playing)
    }

    fn pause(&mut self, presenter: &mut Presenter, on: bool) {
        if self.paused != on {
            self.paused = on;
            if let Ok(mut s) = presenter.sim.lock() {
                s.pause_ops.push(on);
            }
        }
    }

    /// The kept windows (ticks): the recorder keeps these frames past its own length.
    pub fn windows(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.highlights.list().iter().map(|h| (u64::from(h.start), u64::from(h.end)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::challenges::highlights::SceneDef;

    fn def() -> HighlightDefinition {
        let scene = |s: &str| SceneDef { scene: s.into(), ..Default::default() };
        HighlightDefinition { pre: 1.0, post: 0.5, owned: scene("a"), killed: scene("b") }
    }

    fn paused(p: &Presenter) -> Vec<bool> {
        p.sim.lock().unwrap().pause_ops.clone()
    }

    #[test]
    fn the_clips_play_in_order_and_the_world_waits() {
        let mut p = Presenter::default();
        let mut r = Reel::default();
        assert_eq!(r.play("x", &mut p, true), Next::Complete, "nothing kept: over at once");
        assert!(paused(&p).is_empty());
        r.track(600, true);
        r.track(900, false);
        assert_eq!(r.sequence_begin, Some(600));
        assert!(r.add(&def(), true, 600, 0.0, 0.0));
        assert!(r.add(&def(), false, 800, 0.0, 0.0));
        let Next::Clip(c) = r.play("x", &mut p, true) else { panic!() };
        assert_eq!((c.start, c.end, c.scene.as_str(), c.take, c.clip), (540, 930, "b", 0, true));
        assert_eq!(r.step("x", &mut p), Next::Idle, "still playing");
        r.shown();
        let Next::Clip(c) = r.step("x", &mut p) else { panic!() };
        assert_eq!((c.start, c.scene.as_str(), c.take), (740, "a", 1));
        r.shown();
        assert_eq!(r.step("x", &mut p), Next::Complete);
        assert_eq!(paused(&p), [true, false]);
        assert!(!r.playing());
    }

    #[test]
    fn a_skip_ends_the_reel_and_a_stop_lets_the_world_go() {
        let mut p = Presenter::default();
        let mut r = Reel::default();
        r.track(900, false);
        r.add(&def(), false, 600, 0.0, 0.0);
        r.add(&def(), false, 600, 0.0, 0.0);
        r.play("x", &mut p, true);
        r.skip();
        assert_eq!(r.step("x", &mut p), Next::Complete);
        r.play("x", &mut p, true);
        assert!(r.stop(&mut p) && !r.stop(&mut p));
        assert_eq!(paused(&p), [true, false, true, false]);
        r.shown();
        assert_eq!(r.step("x", &mut p), Next::Idle, "a late answer is nobody's");
    }

    #[test]
    fn an_empty_window_is_not_kept() {
        let mut r = Reel::default();
        r.track(900, false);
        assert!(!r.add(&HighlightDefinition::default(), false, 900, 0.0, 0.0), "82BCDAA8: the start must be before the end");
        assert!(r.replace(&def(), 600) && r.replace(&def(), 700));
        assert_eq!(r.windows().collect::<Vec<_>>(), [(640, 930)]);
    }
}
