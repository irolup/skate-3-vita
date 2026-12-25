//! The new career's welcome screens, FE 9 WelcomeFlow and FE 10 (its team page): the movie's natives while one is open
//! (`TeamManagement.GetNewTeamState`, 825C3D08, and the `Game.OnMenu*` callbacks of its difficulty menu). The rules
//! are `skate_core::career::welcome`; this answers the movie and carries the screen's request and result between the
//! game's boot flow and the menu stage. Details: docs/phase5-results/C11.md (C11f).
use crate::fe::apt_vm::{to_integer, Value};
use skate_core::career::welcome::Welcome;

/// The welcome screen between the boot flow and the menu stage: the flow opens it, the stage shows it and takes its
/// keys, the flow takes the result.
#[derive(Default)]
pub struct WelcomeScreen {
    /// The boot flow wants it open (the stage opens and closes the movie to match).
    pub open: bool,
    pub logic: Welcome,
    /// Difficulty (0 Easy, 1 Normal, 2 Hardcore) and camera (0 Low, 1 High) once FE 9 closed; FE 10 closes with
    /// `closed` alone.
    pub done: Option<(u8, u8)>,
    /// The screen closed since the flow started it (FE 9 or FE 10).
    pub closed: bool,
    /// The stage has the movie (its template registered and the movie in the set); without it the flow skips the
    /// screen.
    pub available: bool,
    /// Counts the starts: a start while the movie is still open from the one before (FE 9 into FE 10 on the same
    /// frame) makes the stage close the old instance, wait for its outro and open a new one.
    pub generation: u64,
}

impl WelcomeScreen {
    /// FE 9: the difficulty menu, then the camera pages.
    pub fn start(&mut self) {
        *self = Self { open: true, available: self.available, generation: self.generation + 1, ..Self::default() };
    }

    /// FE 10: the same movie on its team page.
    pub fn start_team_prompt(&mut self) {
        *self = Self { open: true, logic: Welcome::team_prompt(), available: self.available, generation: self.generation + 1, ..Self::default() };
    }

    /// The screen's close (the logic's `close`), for the stage to apply: the result goes to the boot flow.
    pub fn finish(&mut self) {
        self.done = self.logic.difficulty.zip(self.logic.camera);
        self.closed = true;
        self.open = false;
    }
}

/// FE 11 Coach Frank's question (`bootflow/coachfrank`, research b1010): its Yes / No picker reaches us through
/// `Game.OnMenuSelect` (8260A288); the boot flow takes the row and travels to that start.
#[derive(Default)]
pub struct CoachFrankScreen {
    pub open: bool,
    /// The picked row once answered (0 = Yes); the screen closes with it.
    pub answer: Option<i64>,
    /// The stage has the movie.
    pub available: bool,
    /// Counts the starts (as [`WelcomeScreen::generation`]).
    pub generation: u64,
}

impl CoachFrankScreen {
    pub fn start(&mut self) {
        *self = Self { open: true, available: self.available, generation: self.generation + 1, ..Self::default() };
    }
}

/// FE 67 FirstTeamMember, "Start your team!" (research b1004): the boot flow opens it with the team, the profile name
/// and the team's logo row the movie shows; the stage hands back each picked row (the boot flow applies 82650EC0's
/// rules and closes it).
#[derive(Default)]
pub struct FirstTeamMemberScreen {
    pub open: bool,
    pub team_name: String,
    pub profile_name: String,
    /// The team's logo row key (the header shows its picture).
    pub logo: Option<String>,
    /// A row picked on the movie, not taken yet.
    pub picked: Option<i64>,
    /// The stage has the movie.
    pub available: bool,
    pub generation: u64,
}

impl FirstTeamMemberScreen {
    pub fn start(&mut self, team_name: String, profile_name: String, logo: Option<String>) {
        *self = Self { open: true, team_name, profile_name, logo, available: self.available, generation: self.generation + 1, ..Self::default() };
    }
}

/// FE 68 ImportSkater, the preset list (retail 82654270, 826536D0): opened by the teammate card's Preset row (slot =
/// the teammate, mode 1; 82650318) or by FE 67's Presets row (slot 0, mode 2). Yes on a preset leaves its slot and
/// recipe id in `applied` for the game, and the screen closes.
#[derive(Default)]
pub struct ImportSkaterScreen {
    pub open: bool,
    pub logic: skate_core::career::import_skater::ImportSkater,
    /// The presets (recipe id, name text id) in retail's order, set once by the game.
    pub presets: Vec<(u32, String)>,
    pub applied: Option<(usize, u32)>,
    /// The highlighted preset (its photo is taken next, 82653750).
    pub highlight: Option<u32>,
    /// The stage has the movie and the presets.
    pub available: bool,
    pub generation: u64,
}

impl ImportSkaterScreen {
    pub fn start(&mut self, slot: usize, mode: u32) {
        self.open = true;
        self.logic = skate_core::career::import_skater::ImportSkater::new(slot, mode);
        self.applied = None;
        self.highlight = None;
        self.generation += 1;
    }

    /// The list's groups: the presets alone (no community skaters on the Vita).
    pub fn groups(&self) -> Vec<skate_core::career::import_skater::Group> {
        vec![skate_core::career::import_skater::Group {
            title: "ID_PRESET_LISTING_TITLE".into(),
            rows: self.presets.iter().map(|(_, name)| (name.clone(), true)).collect(),
        }]
    }

    /// The confirm popup's answer (82654EA8): Yes takes the picked preset and closes; a header row has nothing to load.
    pub fn answer(&mut self, choice: i64) {
        if !self.logic.answer(choice) {
            return;
        }
        let row = self.logic.pick.and_then(|i| skate_core::career::import_skater::locate(&self.groups(), i)).map(|(_, row)| row);
        match row.and_then(|r| self.presets.get(r)) {
            Some((id, _)) => {
                self.applied = Some((self.logic.slot, *id));
                self.logic.applied();
                self.open = false;
            }
            None => self.logic = skate_core::career::import_skater::ImportSkater::new(self.logic.slot, self.logic.mode),
        }
    }
}

/// The open movie's side of the natives, between updates.
#[derive(Clone, Debug, Default)]
pub struct WelcomeHost {
    pub open: bool,
    /// `TeamManagement.GetNewTeamState`: 10 on FE 10's team page, else 0.
    pub team_state: i32,
    /// Rows picked on the difficulty menu this update (`Game.OnMenuSelect`).
    pub picks: Vec<i64>,
    /// Rows highlighted this update (`Game.OnMenuHilight`).
    pub hilights: Vec<i64>,
    /// FE 67 is open: its team name, profile name and the team logo's asset name.
    pub first_team_member: Option<(String, String, String)>,
    /// FE 68 is open: the list `ImportSkaters.GetSkaters` gives (text, header).
    pub import_rows: Option<Vec<(String, bool)>>,
    /// FE 68's preview photos by list row: None = not taken yet, else the asset's name ("" = none, a header).
    pub import_photos: Vec<Option<String>>,
}

impl WelcomeHost {
    /// The movie's call, or `None` when it is not ours (the team screen answers `GetNewTeamState` itself while it is
    /// open, and it is checked before this host).
    pub fn call(&mut self, vm: &mut crate::fe::apt_vm::Vm, object: &str, method: &str, args: &[Value]) -> Option<Result<Value, String>> {
        if let Some((team, profile, logo)) = &self.first_team_member {
            match (object, method) {
                // 825C36B0: [count, team name, logo asset, member photo assets...]: the player alone; no photo yet.
                ("TeamManagement", "GetTeamData") => {
                    let items = vec![Value::Number(1.0), Value::Text(format!("#{team}")), Value::Text(logo.clone()), Value::Text(String::new())];
                    return Some(vm.array(items).map(Value::Object));
                }
                ("Game", "GetProfileName") => return Some(Ok(Value::Text(format!("#{profile}")))),
                _ => {}
            }
        }
        if let Some(rows) = &self.import_rows {
            match (object, method) {
                // 825C3E20: [count, texts, header flags].
                ("ImportSkaters", "GetSkaters") => {
                    let texts = rows.iter().map(|(t, _)| Value::Text(t.clone())).collect();
                    let headers = rows.iter().map(|(_, h)| Value::Bool(*h)).collect();
                    let count = Value::Number(rows.len() as f64);
                    let list = vm.array(texts).and_then(|t| Ok((t, vm.array(headers)?)));
                    return Some(list.and_then(|(t, h)| vm.array(vec![count, Value::Object(t), Value::Object(h)])).map(Value::Object));
                }
                // 825C4258 / 825C42D0: the row is in the photo map, and its asset ("0" when there is none).
                ("ImportSkaters", "IsPreviewPhotoLoaded") | ("ImportSkaters", "GetPreviewPhotoAssetId") => {
                    let row = args.first().and_then(|v| usize::try_from(to_integer(v)).ok());
                    let photo = row.and_then(|r| self.import_photos.get(r)).map_or(Some(""), |p| p.as_deref());
                    return Some(Ok(if method == "IsPreviewPhotoLoaded" {
                        Value::Bool(photo.is_some())
                    } else {
                        Value::Text(photo.filter(|p| !p.is_empty()).unwrap_or("0").into())
                    }));
                }
                _ => {}
            }
        }
        self.call_menu(object, method, args).map(Ok)
    }

    /// The menu callbacks and `GetNewTeamState` (no VM needed).
    pub fn call_menu(&mut self, object: &str, method: &str, args: &[Value]) -> Option<Value> {
        if !self.open {
            return None;
        }
        let row = |i: usize| args.get(i).map_or(-1, |v| i64::from(to_integer(v)));
        Some(match (object, method) {
            ("TeamManagement", "GetNewTeamState") => Value::Number(f64::from(self.team_state)),
            ("Game", "OnMenuGetItemEnabled") => Value::Bool(true),
            ("Game", "OnMenuHilight") => {
                self.hilights.push(row(1));
                Value::Undefined
            }
            ("Game", "OnMenuSelect") => {
                self.picks.push(row(1));
                Value::Undefined
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_natives_answer_only_while_open_and_a_pick_is_kept() {
        let mut h = WelcomeHost::default();
        assert_eq!(h.call_menu("Game", "OnMenuSelect", &[Value::Number(0.0), Value::Number(1.0)]), None);
        h.open = true;
        h.team_state = 10;
        h.call_menu("Game", "OnMenuSelect", &[Value::Number(0.0), Value::Number(2.0)]);
        h.call_menu("Game", "OnMenuHilight", &[Value::Number(0.0), Value::Number(1.0)]);
        assert_eq!((h.picks.clone(), h.hilights.clone()), (vec![2], vec![1]));
        assert_eq!(h.call_menu("TeamManagement", "GetNewTeamState", &[]), Some(Value::Number(10.0)));
        assert_eq!(h.call_menu("Game", "Unknown", &[]), None);
    }

    #[test]
    fn a_preset_is_taken_on_yes_only() {
        let mut s = ImportSkaterScreen { presets: vec![(7, "ID_A".into()), (2, "ID_B".into())], ..Default::default() };
        s.start(1, 1);
        assert!(s.logic.select(2).is_some());
        s.answer(0);
        assert!(s.open && s.applied.is_none(), "No keeps the list");
        s.logic.select(0);
        s.answer(1);
        assert!(s.open && s.applied.is_none(), "the header loads nothing");
        s.logic.select(2);
        s.answer(1);
        assert!(!s.open);
        assert_eq!(s.applied, Some((1, 2)));
    }

    #[test]
    fn finishing_gives_the_two_choices_and_closes() {
        let mut s = WelcomeScreen { available: true, ..Default::default() };
        s.start();
        assert!(s.open && s.available);
        s.logic.pick(2);
        s.logic.key(skate_core::career::welcome::KEY_RIGHT);
        s.logic.key(skate_core::career::welcome::KEY_A);
        s.finish();
        assert_eq!(s.done, Some((2, 1)));
        assert!(s.closed && !s.open);
        s.start_team_prompt();
        s.finish();
        assert_eq!(s.done, None);
        assert!(s.closed);
    }
}
