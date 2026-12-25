//! Free Play (retail's mode word `0x830B7AE8` = 3): the player rides as the skater picked on FE 62 (You, a teammate, an
//! unlocked pro or other skater) and the career rests: no challenge is open, the Challenge Map has only its Locations.
//! A pick sets the mode (message 0x89: 82706938, 82706B40); Resume Career sets 1 and brings You back (82708390). Both
//! change the skater under the front end's fader. The mode is not saved: the game starts in the career.
//!
//! The pros' models are the roster's (`nis/looks/<key>.skater` in nis.pak), one in memory at a time, in the player's
//! place. FE 62's highlighted skater is shown on the customisation's set (retail: message 0x8D, its marquee viewer).
//! NOT RETAIL YET: the viewer's own camera and set are not read; the fade's length is ours.
use skate_core::spawn_skater::Skater;
use skate_core::unlocks::{UnlockKind, UnlockStore};
use skate_ui::fe::spawn_skater_host::Playable;

/// Seconds of the fade each way.
const FADE: f32 = 0.25;
/// Seconds a row stays highlighted before its model is read (scrolling reads none).
const SETTLE: f32 = 0.3;

/// The model file of a character.
pub fn model(key: &str) -> String {
    format!("nis/looks/{key}.skater")
}

/// The slot (1 to 4) of a teammate's row.
pub fn teammate(skater: &Skater) -> Option<usize> {
    match skater {
        Skater::Character(key) => key.strip_prefix("teammate_0")?.parse().ok().filter(|n| (1..=4).contains(n)),
        Skater::Own => None,
    }
}

/// The skaters FE 62 lists (8264D6C8): unlocked under their record's name (kind 1), content packs included, and with a
/// model here.
pub fn unlocked(all: &[Playable], unlocks: &UnlockStore, all_open: bool, has_model: impl Fn(&str) -> bool) -> Vec<Playable> {
    all.iter().filter(|p| (all_open || unlocks.has(UnlockKind::Characters, &p.record, true)) && has_model(&p.key)).cloned().collect()
}

struct Swap {
    to: Skater,
    on: bool,
    seconds: f32,
    done: bool,
}

pub struct FreePlay {
    /// The mode: Free Play, else the career.
    pub on: bool,
    /// Who the player rides as.
    pub skater: Skater,
    /// Whose model is in the player's place (the picker shows others there).
    shown: Skater,
    waiting: Option<(Skater, f32)>,
    swap: Option<Swap>,
}

impl Default for FreePlay {
    fn default() -> Self {
        Self { on: false, skater: Skater::Own, shown: Skater::Own, waiting: None, swap: None }
    }
}

impl FreePlay {
    /// A skater was picked (`on`: Free Play), or the career resumed: the fade starts.
    pub fn start(&mut self, to: Skater, on: bool) {
        self.waiting = None;
        self.swap = Some(Swap { to, on, seconds: 0.0, done: false });
    }

    /// The change is running: the pad reads nothing.
    pub fn changing(&self) -> bool {
        self.swap.is_some()
    }

    /// The black over the game, 0 to 1.
    pub fn fade(&self) -> f32 {
        self.swap.as_ref().map_or(0.0, |s| if s.done { 1.0 - s.seconds / FADE } else { s.seconds / FADE }).clamp(0.0, 1.0)
    }

    /// One frame of the fade: the skater to change to, once, when the screen is black. The mode changes with it.
    pub fn step(&mut self, dt: f32) -> Option<Skater> {
        let s = self.swap.as_mut()?;
        // The frame that read the model was long: it does not count.
        s.seconds += dt.min(0.05);
        if s.seconds < FADE {
            return None;
        }
        if s.done {
            self.swap = None;
            return None;
        }
        (s.done, s.seconds) = (true, 0.0);
        self.on = s.on;
        self.skater = s.to.clone();
        Some(self.skater.clone())
    }

    /// The model to load for the picker: `highlight` once it has settled, and the played skater's back when the picker
    /// has closed without a pick.
    pub fn preview(&mut self, picker: bool, highlight: Option<&Skater>, dt: f32) -> Option<Skater> {
        if self.swap.is_some() {
            return None;
        }
        if !picker {
            self.waiting = None;
            return (self.shown != self.skater).then(|| self.skater.clone());
        }
        let wanted = highlight?;
        if *wanted == self.shown {
            self.waiting = None;
            return None;
        }
        let waited = match &mut self.waiting {
            Some((w, t)) if w == wanted => {
                *t += dt;
                *t
            }
            _ => {
                self.waiting = Some((wanted.clone(), 0.0));
                0.0
            }
        };
        (waited >= SETTLE).then(|| {
            self.waiting = None;
            wanted.clone()
        })
    }

    /// `skater`'s model is in the player's place, or could not be loaded (it is not tried again until another is).
    pub fn shown(&mut self, skater: Skater) {
        self.shown = skater;
    }

    /// Is this skater's model already there?
    pub fn is_shown(&self, skater: &Skater) -> bool {
        self.shown == *skater
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pro(k: &str) -> Skater {
        Skater::Character(k.into())
    }

    #[test]
    fn a_pick_changes_the_skater_and_the_mode_once_under_the_black() {
        let mut f = FreePlay::default();
        f.start(pro("cuz"), true);
        let mut changes = Vec::new();
        let mut frames = 0;
        while f.changing() {
            let before = f.fade();
            if let Some(s) = f.step(1.0 / 30.0) {
                assert!(before > 0.8, "nearly black: {before}");
                assert_eq!(f.fade(), 1.0);
                changes.push(s);
            } else if changes.is_empty() {
                assert!(!f.on);
            }
            frames += 1;
            assert!(frames < 60);
        }
        assert_eq!((changes, f.on, f.fade()), (vec![pro("cuz")], true, 0.0));
        f.start(Skater::Own, false);
        while f.changing() {
            f.step(1.0 / 30.0);
        }
        assert_eq!((f.on, f.skater), (false, Skater::Own));
    }

    #[test]
    fn the_picker_loads_a_settled_row_and_puts_the_player_back() {
        let mut f = FreePlay::default();
        assert_eq!(f.preview(true, Some(&pro("a")), 0.1), None);
        assert_eq!(f.preview(true, Some(&pro("b")), 0.2), None, "another row: the wait starts over");
        assert_eq!(f.preview(true, Some(&pro("b")), 0.2), None);
        assert_eq!(f.preview(true, Some(&pro("b")), 0.2), Some(pro("b")));
        f.shown(pro("b"));
        assert_eq!(f.preview(true, Some(&pro("b")), 1.0), None);
        assert_eq!(f.preview(false, None, 0.0), Some(Skater::Own), "closed without a pick");
        f.shown(Skater::Own);
        assert_eq!(f.preview(false, None, 0.0), None);
        f.shown(pro("b"));
        f.start(pro("b"), true);
        assert_eq!(f.preview(false, None, 0.0), None, "a pick keeps the model");
    }

    #[test]
    fn a_fresh_profile_has_the_three_retail_starters() {
        let p = |key: &str, record: &str, other| Playable { key: key.into(), name_id: String::new(), record: record.into(), other };
        let all = [p("chris_cole", "chris_cole", false), p("cuz", "cuz", true), p("isaak", "z_legend", true), p("seb", "seb", true), p("shingo", "shingo", true), p("steak", "security_03", true)];
        let keys = |u: &UnlockStore, open| unlocked(&all, u, open, |k| k != "seb").into_iter().map(|p| p.key).collect::<Vec<_>>();
        let mut store = UnlockStore::fresh_profile();
        assert_eq!(keys(&store, false), ["cuz", "shingo"], "seb has no model in this test");
        store.grant(UnlockKind::Characters, "z_legend");
        store.grant(UnlockKind::Characters, "security_03");
        assert_eq!(keys(&store, false), ["cuz", "isaak", "shingo", "steak"]);
        assert_eq!(keys(&store, true).len(), 5);
    }

    #[test]
    fn teammates_have_slots() {
        assert_eq!((teammate(&pro("teammate_03")), teammate(&pro("teammate_09")), teammate(&pro("cuz")), teammate(&Skater::Own)), (Some(3), None, None, None));
    }

    /// `SKATE3_NIS_PACK=<nis.pak>`: every roster model reads, has the player rig's joint count and fits the renderer.
    #[test]
    fn every_baked_model_reads() {
        let Some(path) = std::env::var_os("SKATE3_NIS_PACK") else { return };
        let pack = std::fs::read(path).unwrap();
        let index = vita_pack::files::index_of(&pack).unwrap();
        let mut count = 0;
        // Reynolds has skated in the scenes on the device: the others have his bones.
        let mut proven: Option<std::collections::BTreeSet<String>> = None;
        for (p, at, len) in index.iter().filter(|(p, _, _)| p.starts_with("nis/looks/") && !p.starts_with("nis/looks/zprop_")) {
            let s = vita_pack::skater::Skater::from_pack(&pack[*at as usize..*at as usize + len]).unwrap_or_else(|e| panic!("{p}: {e}"));
            assert!(s.joints.len() <= 40, "{p}: {} joints", s.joints.len());
            let names: std::collections::BTreeSet<String> = s.joints.iter().map(|j| j.name.clone()).collect();
            if p.ends_with("/andrew_reynolds.skater") {
                proven = Some(names);
            } else if let Some(proven) = &proven {
                let extra: Vec<_> = names.difference(proven).collect();
                assert!(extra.is_empty(), "{p}: {extra:?}");
            }
            count += 1;
        }
        eprintln!("{count} models");
        assert!(count >= 41);
    }
}
