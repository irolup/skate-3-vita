//! FE 67's natives (the `TeamManagement` object, registrar 825C3498, and the `Game.OnMenu*` calls) while it is on top;
//! docs/customization-survey.md. The screen's logic is `skate_core::team`: this answers the movie.
use crate::fe::apt_vm::{to_integer, Value, Vm};
use skate_core::team::Team;

#[derive(Clone, Default)]
pub struct TeamHost {
    pub screen: Option<Team>,
    pub shown: bool,
    /// The movie's asks for the team's data (`TeamManagement` reaches the movie only as a listed native object).
    pub asked: usize,
    /// B closed it: its close ends it. A screen opened over it (the customisation) closes it too, and the stack
    /// opens it again after: then it keeps its team.
    pub leaving: bool,
    /// The teammate unlock card (FE 66) on screen: what its movie asks.
    pub unlock: Option<UnlockCard>,
    /// The members' photo assets by number, empty until taken (the screen's cards).
    pub photos: Vec<String>,
}

/// FE 66's data: the joined teammate's number (1 to 4), the member count and the team's name and logo asset.
#[derive(Clone, Default)]
pub struct UnlockCard {
    pub teammate: usize,
    pub members: usize,
    pub team: String,
    pub logo: String,
    /// The row picked, not taken yet.
    pub picked: Option<i32>,
    /// The preset list (FE 68) can open.
    pub presets: bool,
    /// The customisation (FE 15) can open.
    pub create: bool,
    /// The members' photo assets by number, empty until taken.
    pub photos: Vec<String>,
}

/// The card's rows (8264F750): 0 create a teammate, 1 the preset list, 2 Continue.
pub const UNLOCK_CREATE: i32 = 0;
pub const UNLOCK_PRESETS: i32 = 1;
pub const UNLOCK_CONTINUE: i32 = 2;

impl TeamHost {
    fn unlock_call(&mut self, vm: &mut Vm, object: &str, method: &str, args: &[Value]) -> Option<Result<Value, String>> {
        let c = self.unlock.as_mut()?;
        let int = |i: usize| to_integer(args.get(i).unwrap_or(&Value::Undefined));
        let number = |n: usize| Value::Number(n as f64);
        Some(Ok(match (object, method) {
            ("TeamManagement", "GetTeamData") => {
                let mut items = vec![number(c.members), Value::Text(c.team.clone()), Value::Text(c.logo.clone())];
                items.extend((0..c.members).map(|i| Value::Text(c.photos.get(i).cloned().unwrap_or_default())));
                return Some(vm.array(items).map(Value::Object));
            }
            ("TeamManagement", "Unlock_GetTeammateToEdit") => number(c.teammate),
            ("TeamManagement", "GetIsUnlockScreenInTransition") => Value::Bool(false),
            ("Game", "OnMenuGetItemEnabled") => Value::Bool(match int(1) as i32 {
                UNLOCK_CREATE => c.create,
                UNLOCK_PRESETS => c.presets,
                row => row == UNLOCK_CONTINUE,
            }),
            ("Game", "OnMenuHilight") => Value::Undefined,
            ("Game", "OnMenuSelect") => {
                c.picked = Some(int(1) as i32);
                Value::Undefined
            }
            _ => return None,
        }))
    }

    pub fn call(&mut self, vm: &mut Vm, object: &str, method: &str, args: &[Value]) -> Option<Result<Value, String>> {
        if self.unlock.is_some() {
            return self.unlock_call(vm, object, method, args);
        }
        let t = self.screen.as_mut()?;
        let int = |i: usize| to_integer(args.get(i).unwrap_or(&Value::Undefined));
        let text = |s: &str| Value::Text(s.to_owned());
        let number = |n: usize| Value::Number(n as f64);
        let value = match (object, method) {
            // [members, team name, logo, a photo per member] (825C36B0). The logo and the photos are asset names the
            // image renderer loads; the game draws the photos (an empty name draws nothing).
            ("TeamManagement", "GetTeamData") => {
                self.asked += 1;
                let t = self.screen.as_ref()?;
                let (members, name) = t.team_data();
                let mut items = vec![number(members), text(name), text(&t.logo_asset())];
                items.extend((0..members).map(|i| Value::Text(self.photos.get(i).cloned().unwrap_or_default())));
                return Some(vm.array(items).map(Value::Object));
            }
            ("TeamManagement", "GetSelectedTeammateData") => {
                let (selected, name) = t.selected_data();
                return Some(vm.array(vec![number(selected), text(name)]).map(Value::Object));
            }
            ("TeamManagement", "GetEditSkaterOptions") => {
                let options = t.options();
                let mut items = vec![number(options.len())];
                items.extend(options.iter().map(|o| text(o)));
                return Some(vm.array(items).map(Value::Object));
            }
            ("TeamManagement", "GetNumTeamLogos") => number(t.logos.len()),
            ("TeamManagement", "GetLogoAssetID") => text(&t.logo_asset_at(i64::from(int(0)))),
            ("TeamManagement", "SelectLogo") => {
                t.select_logo(i64::from(int(0)), matches!(args.get(1), Some(Value::Bool(true))));
                Value::Undefined
            }
            ("TeamManagement", "Unlock_GetTeammateToEdit") => number(t.selected),
            // 825C3D08: 10 after a new career's logo, else 0.
            ("TeamManagement", "GetNewTeamState") => number(t.new_team_state()),
            ("TeamManagement", "GetIsUnlockScreenInTransition") => Value::Bool(false),
            ("Game", "OnMenuHilight") => {
                t.highlight(int(0), int(1));
                Value::Undefined
            }
            ("Game", "OnMenuSelect") => {
                t.select(int(1));
                Value::Undefined
            }
            ("Game", "OnMenuGetItemEnabled") => Value::Bool(true),
            _ => return None,
        };
        Some(Ok(value))
    }
}
