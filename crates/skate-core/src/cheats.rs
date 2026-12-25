//! Cheat codes (doc 31 "Extras and cheat codes", research b304): the text from the Extras cheat row's entry goes to
//! the matcher `sub_82656080`, which walks the cheat table (0x83025F00, `{code, id, title, enabled text, disabled
//! text}`) with a plain case-sensitive strcmp (`sub_82AE89B0`) over the first 32 characters (callback 0x82655F98).
//! - no match: dialog ID_VALIDATE_CODE_TITLE / ID_UNLOCK_CODE_FAILED / ID_COMMON_CONTINUE;
//! - a mode-gated code (zombie, id 5) outside its modes: ID_INVALID_CODE_TITLE / the row's refusal text / ID_COMMON_OK,
//!   nothing changes;
//! - else the cheat TOGGLES (entering it again turns it off), unlocks something or acts once, and the dialog is the
//!   row's title with its enabled or disabled text / ID_COMMON_OK.
//!
//! The table is data (`CheatRules`), retail's rows as defaults, so a mod can add codes (its own ids) and the engine
//! keeps the on / off state ([`CheatState`]) as host state the cheat event changes.

use crate::unlocks::UnlockKind;

/// The ids the game acts on.
pub const STREETSWEEPER: &str = "streetsweeper";
pub const ZOMBIE: &str = "zombie";
pub const MINISKATERS: &str = "miniskaters";
pub const MCFLY: &str = "mcfly";

/// What a code does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheatEffect {
    /// On, and off when entered again.
    Toggle,
    /// Something done at once, every time.
    Once,
    /// Grants to the unlock store (they never turn off).
    Unlock(Vec<(UnlockKind, String)>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheatRow {
    /// The code as typed (case-sensitive).
    pub code: String,
    /// Stable id the engine acts on (`zombie`; retail id 5).
    pub id: String,
    pub title: String,
    pub enabled_text: String,
    pub disabled_text: String,
    /// Modes the code may be entered in (`MenuContext::mode`); empty = any. Refused elsewhere with `refused_text`.
    pub modes: Vec<String>,
    pub refused_text: String,
    pub effect: CheatEffect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub title: String,
    pub text: String,
    pub button: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheatRules {
    pub rows: Vec<CheatRow>,
    /// Characters the matcher keeps (the callback copies at most 32).
    pub max_chars: usize,
    pub no_match: Dialog,
    pub refused_title: String,
    pub ok_button: String,
}

/// Retail's typed codes (0x83025F00; effects 82656198). Entries 0 and 1 (the throwback pack) have no text to type, and
/// the matcher never returns ids 1 to 3.
impl Default for CheatRules {
    fn default() -> Self {
        // Free Play only: 82656080 allows ids 5 to 7 when the mode word 0x830B7AE8 is 0, 3 or 4 (1 is the career).
        let free_play = || vec!["FreePlay".to_owned(), "FreePlayPark".to_owned()];
        let row = |code: &str, enabled: &str, disabled: &str, effect: CheatEffect| CheatRow {
            code: code.into(),
            id: code.into(),
            title: "ID_VALID_CODE_TITLE".into(),
            enabled_text: enabled.into(),
            disabled_text: disabled.into(),
            modes: Vec::new(),
            refused_text: String::new(),
            effect,
        };
        let mode = |code: &str, enabled: &str, disabled: &str, refused: &str| CheatRow {
            modes: free_play(),
            refused_text: refused.into(),
            ..row(code, enabled, disabled, CheatEffect::Toggle)
        };
        Self {
            rows: vec![
                // Id 4 (82510850): every moved object back to its place.
                row(STREETSWEEPER, "ID_VALID_CODE_CHEAT_STREETSWEEPER", "ID_VALID_CODE_CHEAT_STREETSWEEPER", CheatEffect::Once),
                mode(ZOMBIE, "ID_VALID_CODE_CHEAT_ZOMBIEMODE", "ID_VALID_CODE_CHEAT_ZOMBIEMODE_DISABLED", "ID_INVALID_CODE_CHEAT_ZOMBIEMODE"),
                // Ids 6 and 7 act on every skater's pose (8278E270), which also turns them off outside Free Play.
                mode(MINISKATERS, "ID_VALID_CODE_CHEAT_MINISKATERS", "ID_VALID_CODE_CHEAT_MINISKATERS_DISABLED", "ID_INVALID_CODE_CHEAT_MUST_BE_IN_FREESKATE"),
                mode(MCFLY, "ID_VALID_CODE_CHEAT_HOVERBOARDS", "ID_VALID_CODE_CHEAT_HOVERBOARDS_DISABLED", "ID_INVALID_CODE_CHEAT_MUST_BE_IN_FREESKATE"),
                // Id 8: Isaac (the character record `z_legend`).
                row("deadspacetoo", "ID_VALID_CODE_CHEAT_DEADSPACETOO", "ID_VALID_CODE_CHEAT_DEADSPACETOO", CheatEffect::Unlock(vec![(UnlockKind::Characters, "z_legend".into())])),
                // Id 9: the Miracle Whip objects and clothes (the retail discs carry no such clothes). NOT RETAIL: the
                // text. Retail's row has the placeholder "#Shouldn't see this!"; this is Extras' own answer to a code.
                row(
                    "dontbesomayo",
                    "ID_UNLOCK_CODE_ACCEPTED",
                    "ID_UNLOCK_CODE_ACCEPTED",
                    CheatEffect::Unlock(vec![
                        (UnlockKind::SkateparkSet, "skatepark_unlock_miraclewhip_dlc".into()),
                        (UnlockKind::ClothingUnlock, "cac_dlc_unlock_clothing_miraclewhip".into()),
                    ]),
                ),
            ],
            max_chars: 32,
            no_match: Dialog { title: "ID_VALIDATE_CODE_TITLE".into(), text: "ID_UNLOCK_CODE_FAILED".into(), button: "ID_COMMON_CONTINUE".into() },
            refused_title: "ID_INVALID_CODE_TITLE".into(),
            ok_button: "ID_COMMON_OK".into(),
        }
    }
}

/// Which cheats are on (host state).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheatState {
    pub on: std::collections::BTreeSet<String>,
}

impl CheatState {
    pub fn is_on(&self, id: &str) -> bool {
        self.on.contains(id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheatOutcome {
    NoMatch,
    Refused { id: String },
    /// The cheat's new state.
    Toggled { id: String, on: bool },
    /// The code acts once.
    Once { id: String },
    /// The code's grants.
    Unlocked { id: String, unlocks: Vec<(UnlockKind, String)> },
}

/// The matcher: what happened and the dialog to show.
pub fn enter(text: &str, rules: &CheatRules, mode: &str, state: &mut CheatState) -> (CheatOutcome, Dialog) {
    let text: String = text.chars().take(rules.max_chars).collect();
    let Some(row) = rules.rows.iter().find(|r| r.code == text) else {
        return (CheatOutcome::NoMatch, rules.no_match.clone());
    };
    if !row.modes.is_empty() && !row.modes.iter().any(|m| m == mode) {
        let dialog = Dialog { title: rules.refused_title.clone(), text: row.refused_text.clone(), button: rules.ok_button.clone() };
        return (CheatOutcome::Refused { id: row.id.clone() }, dialog);
    }
    let at_once = match &row.effect {
        CheatEffect::Toggle => None,
        CheatEffect::Once => Some(CheatOutcome::Once { id: row.id.clone() }),
        CheatEffect::Unlock(unlocks) => Some(CheatOutcome::Unlocked { id: row.id.clone(), unlocks: unlocks.clone() }),
    };
    if let Some(outcome) = at_once {
        return (outcome, Dialog { title: row.title.clone(), text: row.enabled_text.clone(), button: rules.ok_button.clone() });
    }
    let on = !state.on.remove(&row.id);
    if on {
        state.on.insert(row.id.clone());
    }
    let text = if on { &row.enabled_text } else { &row.disabled_text };
    let dialog = Dialog { title: row.title.clone(), text: text.clone(), button: rules.ok_button.clone() };
    (CheatOutcome::Toggled { id: row.id.clone(), on }, dialog)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zombie_toggles_and_shows_its_dialogs() {
        let rules = CheatRules::default();
        let mut state = CheatState::default();
        let (out, dialog) = enter("zombie", &rules, "FreePlay", &mut state);
        assert_eq!(out, CheatOutcome::Toggled { id: "zombie".into(), on: true });
        assert_eq!((dialog.title.as_str(), dialog.text.as_str(), dialog.button.as_str()), ("ID_VALID_CODE_TITLE", "ID_VALID_CODE_CHEAT_ZOMBIEMODE", "ID_COMMON_OK"));
        assert!(state.is_on("zombie"));
        let (out, dialog) = enter("zombie", &rules, "FreePlay", &mut state);
        assert_eq!(out, CheatOutcome::Toggled { id: "zombie".into(), on: false }, "entering it again turns it off");
        assert_eq!(dialog.text, "ID_VALID_CODE_CHEAT_ZOMBIEMODE_DISABLED");
    }

    #[test]
    fn the_dead_space_code_unlocks_isaac_in_any_mode_and_never_turns_off() {
        let (rules, mut state) = (CheatRules::default(), CheatState::default());
        for mode in ["Career", "FreePlay", "FreePlay"] {
            let (out, dialog) = enter("deadspacetoo", &rules, mode, &mut state);
            assert_eq!(out, CheatOutcome::Unlocked { id: "deadspacetoo".into(), unlocks: vec![(UnlockKind::Characters, "z_legend".into())] });
            assert_eq!(dialog.text, "ID_VALID_CODE_CHEAT_DEADSPACETOO");
        }
        assert!(state.on.is_empty());
    }

    #[test]
    fn mini_skaters_and_hoverboards_toggle_in_free_play_only() {
        let rules = CheatRules::default();
        for (code, text) in [(MINISKATERS, "ID_VALID_CODE_CHEAT_MINISKATERS"), (MCFLY, "ID_VALID_CODE_CHEAT_HOVERBOARDS")] {
            let mut state = CheatState::default();
            for mode in ["Career", "CareerPark"] {
                let (out, dialog) = enter(code, &rules, mode, &mut state);
                assert_eq!(out, CheatOutcome::Refused { id: code.into() });
                assert_eq!(dialog.text, "ID_INVALID_CODE_CHEAT_MUST_BE_IN_FREESKATE");
            }
            let (out, dialog) = enter(code, &rules, "FreePlay", &mut state);
            assert_eq!((out, dialog.text), (CheatOutcome::Toggled { id: code.into(), on: true }, text.to_owned()));
            let (out, dialog) = enter(code, &rules, "FreePlayPark", &mut state);
            assert_eq!((out, dialog.text), (CheatOutcome::Toggled { id: code.into(), on: false }, format!("{text}_DISABLED")));
        }
    }

    #[test]
    fn the_street_sweeper_acts_each_time_and_mayo_grants_two_unlocks_in_the_career() {
        let (rules, mut state) = (CheatRules::default(), CheatState::default());
        for _ in 0..2 {
            let (out, dialog) = enter(STREETSWEEPER, &rules, "Career", &mut state);
            assert_eq!((out, dialog.text.as_str()), (CheatOutcome::Once { id: STREETSWEEPER.into() }, "ID_VALID_CODE_CHEAT_STREETSWEEPER"));
        }
        let CheatOutcome::Unlocked { unlocks, .. } = enter("dontbesomayo", &rules, "Career", &mut state).0 else { panic!("no unlock") };
        assert_eq!(unlocks.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [UnlockKind::SkateparkSet, UnlockKind::ClothingUnlock]);
        assert!(state.on.is_empty());
    }

    #[test]
    fn the_match_is_case_sensitive_and_unknown_codes_fail() {
        let rules = CheatRules::default();
        let mut state = CheatState::default();
        let (out, dialog) = enter("Zombie", &rules, "FreePlay", &mut state);
        assert_eq!(out, CheatOutcome::NoMatch);
        assert_eq!(dialog.text, "ID_UNLOCK_CODE_FAILED");
        assert_eq!(enter("", &rules, "FreePlay", &mut state).0, CheatOutcome::NoMatch);
        assert!(state.on.is_empty());
    }

    #[test]
    fn a_gated_code_is_refused_outside_its_modes() {
        let rules = CheatRules::default();
        let mut state = CheatState::default();
        let (out, dialog) = enter("zombie", &rules, "Career", &mut state);
        assert_eq!(out, CheatOutcome::Refused { id: "zombie".into() });
        assert_eq!((dialog.title.as_str(), dialog.text.as_str()), ("ID_INVALID_CODE_TITLE", "ID_INVALID_CODE_CHEAT_ZOMBIEMODE"));
        assert!(state.on.is_empty(), "nothing changes");
    }

    #[test]
    fn only_the_first_32_characters_count() {
        let mut rules = CheatRules::default();
        rules.rows[1].code = "a".repeat(32);
        let mut state = CheatState::default();
        assert!(matches!(enter(&"a".repeat(40), &rules, "FreePlay", &mut state).0, CheatOutcome::Toggled { .. }));
    }
}
