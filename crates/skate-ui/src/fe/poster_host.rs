//! The sign-up poster's natives (FE screen 0x1B page 0, movie state 20; research b932 §2). Rules: skate-core
//! `challenges::poster`. Details: docs/hails-additions/42-challenges.md#change-the-sign-up-poster-challengesposterrs
use crate::fe::apt_vm::{Value, Vm};
use crate::fe::fe_language::{format_string, format_typed, teammate_text, template, Arg, NumberFormat};
use skate_core::challenges::poster::{Outcome, Poster, Title};
use std::collections::BTreeMap;

/// The poster between the sign-up and the menu stage: the sign-up opens it, the stage shows it and takes A / B, the
/// sign-up takes the outcome.
#[derive(Default)]
pub struct PosterScreen {
    pub poster: Option<Poster>,
    pub outcome: Option<Outcome>,
    /// The stage has the poster movie and the screens switch is on; without it the sign-up starts at once.
    pub available: bool,
}

impl PosterScreen {
    /// A face button on the shown poster (2 = A, 3 = B); closes it on Start / Cancel.
    pub fn press(&mut self, key: u8) -> Option<Outcome> {
        let outcome = self.poster.as_mut()?.press(key);
        if outcome == Outcome::Ignored {
            return None;
        }
        // a page switch keeps the screen open (825ED410 posts the state)
        if let Outcome::State(_) = outcome {
            return Some(outcome);
        }
        self.poster = None;
        self.outcome = Some(outcome.clone());
        Some(outcome)
    }
}

/// The open poster; Mission.* natives are answered only by name, so the end dialog's stay its own.
#[derive(Clone, Default)]
pub struct PosterHost {
    pub poster: Poster,
    /// Names for the TEAMMATE text type (`CareerProfile::teammates`).
    pub teammates: Vec<String>,
}

/// The localized text as a literal (`#` + text): the movies show text natives as is (laptop run 2026-11-07 showed `#`
/// + id as the raw id).
pub(crate) fn text(id: Option<&str>, language: &BTreeMap<String, String>) -> Value {
    Value::Text(id.map(|t| format!("#{}", template(language, t))).unwrap_or_default())
}

/// A title localized with its argument, printed with "%d" / "%i" first (825C2018 / 8264D130; the substitution itself is
/// inferred, b947), or the id for the movie to resolve.
pub(crate) fn title(t: Option<&Title>, language: &BTreeMap<String, String>, numbers: &NumberFormat) -> Value {
    match t {
        Some(Title { id, arg: Some(n) }) => Value::Text(format!("#{}", format_string(numbers, template(language, id), &[Arg::Text(n.to_string())]))),
        Some(Title { id, arg: None }) => text(Some(id), language),
        None => Value::Text(String::new()),
    }
}

/// The description through the typed path (825C2018 -> 8290C9A0): its argument names a teammate on the anywhere
/// photo / film challenges (`{N:TEAMMATE}`, b977).
pub(crate) fn description(t: Option<&Title>, language: &BTreeMap<String, String>, numbers: &NumberFormat, teammates: &[String]) -> Value {
    match t {
        Some(Title { id, arg: Some(n) }) => {
            let unknown = template(language, "ID_COMMON_UNKNOWN");
            let typed = |kind: &str, a: &str| (kind == "TEAMMATE").then(|| teammate_text(a, teammates, unknown));
            Value::Text(format!("#{}", format_typed(numbers, template(language, id), &[n.to_string()], typed)))
        }
        other => title(other, language, numbers),
    }
}

fn number(args: &[Value], i: usize) -> Option<f64> {
    match args.get(i) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

pub(crate) fn flag(args: &[Value], i: usize) -> bool {
    match args.get(i) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => *n != 0.0,
        _ => false,
    }
}

impl PosterHost {
    pub fn call(&mut self, vm: &mut Vm, language: &BTreeMap<String, String>, numbers: &NumberFormat, object: &str, method: &str,
        args: &[Value]) -> Result<Option<Value>, String> {
        let view = &self.poster.view;
        let objectives = |killed: bool| if killed { &view.objectives_killed } else { &view.objectives_owned };
        Ok(Some(match (object, method) {
            ("SignUpPoster", "GetSignUpTitle") | ("HUDComponents", "SignUp_GetChallengeTitle") => text(view.title_id.as_deref(), language),
            ("SignUpPoster", "GetSignUpDescription") => description(view.description.as_ref(), language, numbers, &self.teammates),
            ("SignUpPoster", "CanSignUpToChallenge") => Value::Bool(view.can_sign_up),
            ("SignUpPoster", "GetCICMenuOptions") => {
                let items = self.poster.option_texts().into_iter().map(|t| if t.starts_with('#') { Value::Text(t) } else { text(Some(&t), language) }).collect();
                Value::Object(vm.array(items)?)
            }
            ("SignUpPoster", "SetCICMenuOptionIndex") => {
                self.poster.set_index(number(args, 0).filter(|n| *n >= 0.0).unwrap_or(0.0) as usize);
                Value::Undefined
            }
            ("SignUpPoster", "GetCICMenuOptionIndex") => Value::Number(self.poster.index() as f64),
            // The lot list (825C19A8 / 825C1928 / 825C1978, b1089): [texts, statuses] and the cursor.
            ("SignUpPoster", "GetOTLActivitiesChunk") => {
                let (texts, statuses) = self.poster.lot_chunk();
                let texts = texts.iter().map(|t| text(Some(t), language)).collect();
                let statuses = statuses.into_iter().map(|s| Value::Number(s as f64)).collect();
                let (texts, statuses) = (Value::Object(vm.array(texts)?), Value::Object(vm.array(statuses)?));
                Value::Object(vm.array(vec![texts, statuses])?)
            }
            ("SignUpPoster", "SetSortedOTLActivityIndex") => {
                self.poster.set_lot_index(number(args, 0).filter(|n| *n >= 0.0).unwrap_or(0.0) as usize);
                Value::Undefined
            }
            // Screen vt+0x48 825ED218: every row is enabled outside page 3 (the teammate pick, not ported).
            ("Game", "OnMenuGetItemEnabled") => Value::Bool(true),
            ("SignUpPoster", "GetSortedOTLActivityIndex") => Value::Number(self.poster.lot.as_ref().map_or(0, |l| l.index) as f64),
            ("SignUpPoster", "IsCompetitorChallenge") => Value::Bool(false),
            ("SignUpPoster", "GetCompetitors") => Value::Object(vm.array(Vec::new())?),
            // Arg 0 (isInMap) is false on this screen.
            ("Mission", "IsDescriptionEnabled") => Value::Bool(view.description.as_ref().is_some_and(|d| !d.id.is_empty())),
            ("Mission", "IsObjectivesEnabled") => Value::Bool(view.objectives_enabled),
            ("Mission", "IsChallengeKillable") => Value::Bool(view.killable),
            ("Mission", "IsChallengeOwned") => Value::Bool(view.owned),
            ("Mission", "IsChallengeKilled") => Value::Bool(view.killed),
            ("Mission", "GetBoardSalesReward") => Value::Number(if flag(args, 1) { view.rewards.1 } else { view.rewards.0 } as f64),
            ("Mission", "GetCoopBoardSaleBonusReward") => Value::Number(view.rewards.2 as f64),
            ("Mission", "AreRewardsShownForChallenge") => Value::Bool(view.rewards_shown),
            ("Mission", "ShowCareerTeammates") => Value::Bool(view.teammates),
            ("Mission", "IsCompetitorsEnabled") => Value::Bool(false),
            ("Mission", "HasUnlockedEnoughTeammatesForChallenge") => Value::Bool(view.teammates),
            ("HUDComponents", "SignUp_GetNumObjectives") => Value::Number(objectives(flag(args, 0)).len() as f64),
            ("HUDComponents", "SignUp_GetObjectiveTitle") => {
                let i = number(args, 0).filter(|n| *n >= 0.0).map_or(usize::MAX, |n| n as usize);
                title(objectives(flag(args, 1)).get(i), language, numbers)
            }
            _ => return Ok(None),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::challenges::poster::PosterView;

    #[test]
    fn natives_answer_from_the_view() {
        let view = PosterView {
            challenge_id: "photo_dwtn_01".into(),
            title_id: Some("ID_PHOTO_DWTN_01".into()),
            can_sign_up: true,
            coop: true,
            rewards: (100, 250, 50),
            objectives_owned: vec![Title { id: "ID_OBJ_A".into(), arg: None }, Title { id: "ID_OBJECTIVE_BEAT_SCORE".into(), arg: Some(1000) }],
            ..PosterView::default()
        };
        let mut host = PosterHost { poster: Poster::new(view), teammates: Vec::new() };
        let mut vm = Vm::new();
        let language = BTreeMap::from([("ID_OBJECTIVE_BEAT_SCORE".to_string(), "Beat {0:i}".to_string())]);
        let numbers = NumberFormat::default();
        let mut call = |o: &str, m: &str, args: &[Value]| host.call(&mut vm, &language, &numbers, o, m, args).unwrap().unwrap();
        assert_eq!(call("SignUpPoster", "GetSignUpTitle", &[]), Value::Text("#ID_PHOTO_DWTN_01".into()), "an id without text stays the id");
        assert_eq!(call("Mission", "GetBoardSalesReward", &[Value::Bool(false), Value::Bool(true)]), Value::Number(250.0));
        assert_eq!(call("HUDComponents", "SignUp_GetNumObjectives", &[Value::Bool(false)]), Value::Number(2.0));
        assert_eq!(call("HUDComponents", "SignUp_GetObjectiveTitle", &[Value::Number(1.0), Value::Bool(false)]), Value::Text("#Beat 1000".into()));
        assert_eq!(call("HUDComponents", "SignUp_GetObjectiveTitle", &[Value::Number(0.0), Value::Bool(false)]), Value::Text("#ID_OBJ_A".into()));
        call("SignUpPoster", "SetCICMenuOptionIndex", &[Value::Number(1.0)]);
        assert_eq!(call("SignUpPoster", "GetCICMenuOptionIndex", &[]), Value::Number(2.0), "entry 1 without teammates is co-op");
        assert!(host.call(&mut vm, &language, &numbers, "Mission", "GetNumEndMissionOptions", &[]).unwrap().is_none(), "the end dialog's natives stay its own");
    }

    #[test]
    fn the_lot_list_natives_move_the_cursor_and_answer_the_chunk() {
        use skate_core::challenges::poster::{LotList, LotRow};
        let rows = vec![LotRow { text_id: "ID_CHALLENGE_TYPE_GAP".into(), status: 2, activity: None },
            LotRow { text_id: "ID_A".into(), status: 0, activity: Some(("otl_a".into(), PosterView::default())) }];
        let mut host = PosterHost { poster: Poster::lot(LotList { rows, ..LotList::default() }), teammates: Vec::new() };
        let mut vm = Vm::new();
        let (language, numbers) = (BTreeMap::new(), NumberFormat::default());
        let mut call = |o: &str, m: &str, args: &[Value]| host.call(&mut vm, &language, &numbers, o, m, args).unwrap().unwrap();
        assert!(matches!(call("SignUpPoster", "GetOTLActivitiesChunk", &[]), Value::Object(_)));
        call("SignUpPoster", "SetSortedOTLActivityIndex", &[Value::Number(1.0)]);
        assert_eq!(call("SignUpPoster", "GetSortedOTLActivityIndex", &[]), Value::Number(1.0));
        assert_eq!(host.poster.lot.as_ref().map(|l| l.index), Some(1));
        assert_eq!(host.call(&mut vm, &language, &numbers, "Game", "OnMenuGetItemEnabled", &[Value::Number(0.0), Value::Number(0.0)]).unwrap(), Some(Value::Bool(true)));
    }
}
