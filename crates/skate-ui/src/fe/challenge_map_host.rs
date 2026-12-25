// skate_vita: skate-game `challenge_map_host.rs` (PR #52 `fad5aae`) in skate-ui `fe` (`crate::fe::apt_vm`).
//! The Challenge Map screen's natives (FE screen 17): FEChallengeMap (registrar sub_8264A8A8, 24 getters, research
//! b255) and the movie's picker callbacks (Game.OnMenuHilight / OnMenuSelect, b256). The navigation is
//! `skate_core::challenge_map`; this host answers the movie from it and queues the screen states the C++ posts
//! (`SetState(n)`, applied by `retail_menu_stage` after the call returns) and the leaf a select picked (dispatched
//! through the menu registry, whose handler decides: a teleport, a mod).
use crate::fe::apt_vm::{to_integer, Value, Vm};
use skate_core::challenge_map::{Action, ChallengeMapState};
use skate_core::menus::{EntryKind, EntryRef, MenuContext, MenuRegistry};

#[derive(Clone, Default)]
pub struct ChallengeMapHost {
    /// The map markers to draw (icon, map pixels from the centre, highlighted), refreshed after each update while open.
    pub markers: Vec<(String, [f32; 2], bool)>,
    /// The map clip's translation on screen (MapRenderComponent's origin, retail `0x830B8600` = row 3 of the matrix
    /// the render callback `825D4390` writes; b282), set while drawing: markers and the cursor sit at origin + point.
    pub origin: [f32; 2],
    pub state: ChallengeMapState,
    /// The screen is on top of the stack (the picker callbacks are ours).
    pub open: bool,
    /// Screen states to post to the movie, in order.
    pub states: Vec<i32>,
    /// A leaf the player selected, for the stage to dispatch.
    pub selected: Option<EntryRef>,
    /// B at the root asked to close the screen.
    pub close: bool,
    /// Phase 5 CM4: the challenge info component's options of the challenge picked (`ID_COMMON_SIGNUP`, `ID_COMMON_TELEPORT`; the
    /// map's own `GetChallengeComponentNumOptions` / `GetChallengeComponentOption`), empty while none is up, and the option
    /// the player took (the component's picker reports its row with `Game.OnMenuSelect`).
    pub options: Vec<String>,
    pub option_pick: Option<usize>,
    /// Phase 5 CM4: what the info component shows of the challenge picked (the sign-up poster's view: description,
    /// objectives, owned / killed, board sales), given by the game for the challenge `info_wanted` names.
    pub view: Option<skate_core::challenges::poster::PosterView>,
    pub info_wanted: Option<String>,
    /// An own the lot's activity list in the info component (its mode 6, `SignUpPoster.GetOTLActivitiesChunk`, 825C19A8):
    /// the rows sorted by type with their headers, the row the picker is on (`SetSortedOTLActivityIndex`, 825C1928 stores
    /// it at +0x4C) and the activity the player took.
    pub lot: Option<Vec<LotRow>>,
    pub lot_index: usize,
    pub lot_pick: Option<String>,
}

/// One row of a lot's activity list: the text (a type header's id or the activity's title id), its state (825C19A8: 2 a
/// header, 1 a played activity, 0 not yet) and the activity (None on a header).
#[derive(Clone, Debug, PartialEq)]
pub struct LotRow {
    pub text: String,
    pub state: u8,
    pub id: Option<String>,
}

impl ChallengeMapHost {
    /// Screen init (`sub_826457E0`) on the mode root (`progression` offline).
    pub fn open(&mut self, registry: &MenuRegistry, ctx: &MenuContext, root: &str) {
        let (state, states) = ChallengeMapState::open(registry, ctx, root);
        *self = Self { state, open: true, states, ..Default::default() };
    }

    /// An action from a callback or a key: its states, its leaf, its close.
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::Refresh(states) => self.states.extend(states),
            Action::Select(entry) => self.selected = Some(entry),
            Action::Close => self.close = true,
        }
    }

    /// One native call; None = not ours.
    pub fn call(
        &mut self,
        vm: &mut Vm,
        registry: &MenuRegistry,
        ctx: &MenuContext,
        language: &std::collections::BTreeMap<String, String>,
        numbers: &crate::fe::fe_language::NumberFormat,
        object: &str,
        method: &str,
        args: &[Value],
    ) -> Result<Option<Value>, String> {
        let text = |id: &str| Value::Text(language.get(id).cloned().unwrap_or_else(|| id.to_owned()));
        let index = |i: usize| args.get(i).map_or(0, to_integer).max(0) as usize;
        if let (true, Some(rows)) = (self.open, self.lot.as_ref()) {
            match (object, method) {
                ("SignUpPoster", "GetOTLActivitiesChunk") => {
                    let texts = rows.iter().map(|r| text(&r.text)).collect();
                    let states = rows.iter().map(|r| Value::Number(f64::from(r.state))).collect();
                    let (texts, states) = (vm.array(texts)?, vm.array(states)?);
                    return Ok(Some(Value::Object(vm.array(vec![Value::Object(texts), Value::Object(states)])?)));
                }
                ("SignUpPoster", "SetSortedOTLActivityIndex") => {
                    self.lot_index = index(0);
                    return Ok(Some(Value::Undefined));
                }
                // NOT RETAIL YET: the A press's native is not found; the component's picker reports the row as the
                // options' does (a header row takes nothing).
                ("Game", "OnMenuSelect") => {
                    self.lot_pick = rows.get(index(1)).and_then(|r| r.id.clone());
                    return Ok(Some(Value::Undefined));
                }
                ("Game", "OnMenuHilight") => return Ok(Some(Value::Undefined)),
                ("Game", "OnMenuGetItemEnabled") => return Ok(Some(Value::Bool(rows.get(index(1)).is_some_and(|r| r.id.is_some())))),
                _ => {}
            }
        }
        if object == "Game" && self.open {
            return Ok(match method {
                // The challenge info component's picker (options up): its rows are the options, not the map's list.
                "OnMenuHilight" if !self.options.is_empty() => Some(Value::Undefined),
                "OnMenuSelect" if !self.options.is_empty() => {
                    self.option_pick = Some(index(1));
                    Some(Value::Undefined)
                }
                "OnMenuGetItemEnabled" if !self.options.is_empty() => Some(Value::Bool(index(1) < self.options.len())),
                "OnMenuHilight" => {
                    let states = self.state.hilight(registry, ctx, index(1));
                    self.states.extend(states);
                    Some(Value::Undefined)
                }
                "OnMenuSelect" => {
                    let action = self.state.select(registry, ctx, index(1));
                    self.apply(action);
                    Some(Value::Undefined)
                }
                // The picker asks per row (menu, row): our greyed rule (no handler, greyed; folders by their children).
                "OnMenuGetItemEnabled" => Some(Value::Bool(self.state.rows(registry, ctx).get(index(1)).is_some_and(|r| r.enabled))),
                _ => None,
            });
        }
        // The info component (`controls/challenge_info` in the map's mode 3, `SetMode` b; CM4): the challenge's view. Its
        // Mission.* natives take `isInMapScreen` = true and answer as the poster's; CIC.* are the map's own.
        if let (true, Some(view)) = (self.open, self.view.as_ref()) {
            use crate::fe::poster_host as ph;
            match (object, method) {
                ("Mission", _) => {
                    let mut host = ph::PosterHost { poster: skate_core::challenges::poster::Poster::new(view.clone()), teammates: Vec::new() };
                    if let Some(v) = host.call(vm, language, numbers, object, method, args)? {
                        return Ok(Some(v));
                    }
                }
                ("CIC", "RefreshData") => return Ok(Some(Value::Undefined)),
                // NOT RETAIL YET: the challenge's picture (CIC.GetImage, an RX2 texture) is not exported.
                ("CIC", "IsImageEnabled") => return Ok(Some(Value::Bool(false))),
                ("CIC", "GetImage") => return Ok(Some(Value::Text(String::new()))),
                ("CIC", "IsDescriptionEnabled") => return Ok(Some(Value::Bool(view.description.as_ref().is_some_and(|d| !d.id.is_empty())))),
                ("CIC", "GetDescription") => return Ok(Some(ph::description(view.description.as_ref(), language, numbers, &[]))),
                ("FEChallengeMap", "GetChallengeNumObjectives") => {
                    let list = if ph::flag(args, 0) { &view.objectives_killed } else { &view.objectives_owned };
                    return Ok(Some(Value::Number(list.len() as f64)));
                }
                ("FEChallengeMap", "GetChallengeObjectiveTitle") => {
                    let list = if ph::flag(args, 1) { &view.objectives_killed } else { &view.objectives_owned };
                    return Ok(Some(match list.get(index(0)) {
                        Some(t) => ph::title(Some(t), language, numbers),
                        None => Value::Text("#OBJECTIVE NOT VALID!".into()),
                    }));
                }
                _ => {}
            }
        }
        if object != "FEChallengeMap" {
            return Ok(None);
        }
        let s = &self.state;
        Ok(Some(match method {
            // 8264AF28: [count, selected, labels, header, icon 1, icon 2]; an empty folder gives one `false` per list.
            // List 3 is `!(child vt+0x28)`, not the greying: the movie adds a `true` row as a picker header
            // (AddSpecificItem(mHeaderItem)) that the picker skips, so only `map_category` labels are true; greyed rows
            // come from OnMenuGetItemEnabled.
            "GetStuffMenuItems" => {
                let rows = s.rows(registry, ctx);
                let lists: [Vec<Value>; 4] = if rows.is_empty() {
                    std::array::from_fn(|_| vec![Value::Bool(false)])
                } else {
                    [
                        // A folder's row shows its location count, "Downtown (14)" (upstream `74c124a`).
                        rows.iter().map(|r| match (text(&r.label), r.count) {
                            (Value::Text(t), Some(n)) => Value::Text(format!("{t} ({n})")),
                            (v, _) => v,
                        }).collect(),
                        rows.iter().map(|r| Value::Bool(r.entry.kind == EntryKind::MapCategory)).collect(),
                        rows.iter().map(|_| Value::Text("none".into())).collect(),
                        rows.iter().map(|_| Value::Text("none".into())).collect(),
                    ]
                };
                let mut values = vec![Value::Number(rows.len() as f64), Value::Number(s.hilight as f64)];
                for list in lists {
                    values.push(Value::Object(vm.array(list)?));
                }
                Value::Object(vm.array(values)?)
            }
            "GetStuffTitleText" | "GetChallengeTitle" => text(&s.title(registry, ctx)),
            // 8264C208: the tabs' names; 8264C3F0 the current tab.
            "GetSuperCategories" => {
                let tabs = s.tabs(registry, ctx).iter().map(|t| text(&registry.data().map_node(t).map_or(t.id.clone(), |n| n.label.clone()))).collect();
                Value::Object(vm.array(tabs)?)
            }
            "GetCurrentSuperCategoryIndex" => Value::Number(s.tab as f64),
            // 8264B658: false only on an empty filter folder.
            "IsSelectAvailable" => Value::Bool(s.rows(registry, ctx).get(s.hilight).is_none_or(|r| {
                !r.entry.kind.is_map_folder() || !registry.data().map_children(&r.entry).is_empty()
            })),
            // The map picture (b255 / b256: 8264B488, 8264B4A8, 8264B4B8): the highlighted location's `world` map, else
            // the default. GetMapTexture = [name or "map_missing", +0xF0 (1 unless the park screenshot), +0xF1 (the
            // record flag sub_824FB718, not read: 0)]. NOT RETAIL YET: the park screenshot.
            "IsUsingDefaultMap" => Value::Bool(s.picture.is_none()),
            "GetDefaultMapTexture" => Value::Text("map1024".into()),
            "GetMapTexture" => Value::Object(vm.array(vec![
                Value::Text(s.picture.clone().unwrap_or_else(|| "map_missing".into())),
                Value::Bool(true),
                Value::Bool(false),
            ])?),
            // 8264B570 / 8264B588 (b256 section 2): the cursor sits on the highlighted marker (+0xF2, +0x100 / +0x104,
            // whole pixels); no highlighted marker hides it. The coordinates include the map clip's origin (b282: the
            // movie sets mCursor._x / _y on the root with no offset).
            "IsCursorVisible" => Value::Bool(s.markers(registry, ctx).iter().any(|(.., h)| *h)),
            "GetCursorCoordinates" => {
                let at = s.markers(registry, ctx).into_iter().find(|(.., h)| *h).map_or([0.0; 2], |(_, p, _)| p);
                let o = self.origin;
                Value::Object(vm.array(vec![Value::Number((at[0] + o[0]).trunc() as f64), Value::Number((at[1] + o[1]).trunc() as f64)])?)
            }
            // Retail stubs / constants (b255).
            "GetStuffMenuChallengeFilterType" => Value::Bool(true),
            "GetMapDistrictText" => Value::Text("#GetMapDistrictText".into()),
            "GetPropertyPriceOrPaid" => Value::Text("#GetPropertyPriceOrPaid".into()),
            "IsPropertyOwned" | "IsChallengeTeamChallenge" | "HasOnlineDifficultySelector" => Value::Bool(false),
            "GetMapHelperInfoString" => Value::Text("#".into()),
            // Challenge details: no challenge system yet (the challenge rows stay greyed).
            "GetChallengeObjectiveTitle" => Value::Text("#OBJECTIVE NOT VALID!".into()),
            "GetChallengeNumObjectives" => Value::Number(0.0),
            "GetChallengeComponentNumOptions" => Value::Number(self.options.len() as f64),
            "GetChallengeComponentOption" => self.options.get(index(0)).map_or_else(|| Value::Text("#Undefined Option".into()), |id| text(id)),
            "GetCurrentOnlineDifficultyName" => Value::Text(String::new()),
            // Xbox Live friends (online): empty.
            "GetChallengeFriendsLeaderboardData" => Value::Object(vm.array(vec![
                Value::Number(0.0),
                Value::Bool(false),
                Value::Number(-1.0),
                Value::Bool(false),
                Value::Bool(false),
            ])?),
            _ => return Ok(None),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::challenges::poster::{PosterView, Title};

    /// Phase 5 CM4: the info component's natives answer from the picked challenge's view while the map is open.
    #[test]
    fn the_info_component_reads_the_picked_challenge() {
        let registry = MenuRegistry::new(Default::default());
        let ctx = MenuContext::default();
        let language = std::collections::BTreeMap::from([("ID_OBJECTIVE_BEAT_SCORE".to_string(), "Beat {0:i}".to_string()),
            ("ID_DESC".to_string(), "Ride the rail".to_string())]);
        let numbers = crate::fe::fe_language::NumberFormat::default();
        let mut vm = Vm::new();
        let mut host = ChallengeMapHost { open: true, ..Default::default() };
        let mut call = |host: &mut ChallengeMapHost, o: &str, m: &str, args: &[Value]| {
            host.call(&mut vm, &registry, &ctx, &language, &numbers, o, m, args).unwrap()
        };
        // No challenge picked: the retail stubs.
        assert_eq!(call(&mut host, "FEChallengeMap", "GetChallengeNumObjectives", &[Value::Bool(false)]), Some(Value::Number(0.0)));
        assert_eq!(call(&mut host, "Mission", "IsChallengeOwned", &[Value::Bool(true)]), None);
        host.view = Some(PosterView {
            challenge_id: "ots_dwtn_01".into(),
            description: Some(Title { id: "ID_DESC".into(), arg: None }),
            objectives_enabled: true,
            objectives_owned: vec![Title { id: "ID_OBJECTIVE_BEAT_SCORE".into(), arg: Some(1000) }],
            objectives_killed: vec![Title { id: "ID_OBJECTIVE_BEAT_SCORE".into(), arg: Some(5000) }],
            killable: true,
            owned: true,
            rewards: (100, 250, 0),
            rewards_shown: true,
            ..Default::default()
        });
        host.options = vec!["ID_COMMON_SIGNUP".into(), "ID_COMMON_TELEPORT".into()];
        assert_eq!(call(&mut host, "FEChallengeMap", "GetChallengeNumObjectives", &[Value::Bool(false)]), Some(Value::Number(1.0)));
        assert_eq!(call(&mut host, "FEChallengeMap", "GetChallengeObjectiveTitle", &[Value::Number(0.0), Value::Bool(true)]),
            Some(Value::Text("#Beat 5000".into())));
        assert_eq!(call(&mut host, "CIC", "IsDescriptionEnabled", &[]), Some(Value::Bool(true)));
        assert_eq!(call(&mut host, "CIC", "GetDescription", &[]), Some(Value::Text("#Ride the rail".into())));
        assert_eq!(call(&mut host, "Mission", "IsObjectivesEnabled", &[Value::Bool(true)]), Some(Value::Bool(true)));
        assert_eq!(call(&mut host, "Mission", "IsChallengeOwned", &[Value::Bool(true)]), Some(Value::Bool(true)));
        assert_eq!(call(&mut host, "Mission", "GetBoardSalesReward", &[Value::Bool(true), Value::Bool(true)]), Some(Value::Number(250.0)));
        assert_eq!(call(&mut host, "FEChallengeMap", "GetChallengeComponentNumOptions", &[]), Some(Value::Number(2.0)));
        // The options' picker reports the row taken.
        assert_eq!(call(&mut host, "Game", "OnMenuSelect", &[Value::Number(0.0), Value::Number(1.0)]), Some(Value::Undefined));
        assert_eq!(host.option_pick, Some(1));
    }

    /// An own the lot's list: the chunk's texts and states (2 header, 1 played, 0 open), the picker's row, the pick.
    #[test]
    fn a_lots_activity_list_and_its_pick() {
        let registry = MenuRegistry::new(Default::default());
        let ctx = MenuContext::default();
        let language = std::collections::BTreeMap::from([("ID_CHALLENGE_TYPE_GAP".to_string(), "Gaps".to_string())]);
        let numbers = crate::fe::fe_language::NumberFormat::default();
        let mut vm = Vm::new();
        let mut host = ChallengeMapHost { open: true, ..Default::default() };
        host.lot = Some(vec![
            LotRow { text: "ID_CHALLENGE_TYPE_GAP".into(), state: 2, id: None },
            LotRow { text: "ID_GAP_1".into(), state: 1, id: Some("otl_dwtn_01_gap_01".into()) },
            LotRow { text: "ID_GAP_2".into(), state: 0, id: Some("otl_dwtn_01_gap_02".into()) },
        ]);
        let chunk = host.call(&mut vm, &registry, &ctx, &language, &numbers, "SignUpPoster", "GetOTLActivitiesChunk", &[]).unwrap().unwrap();
        let Value::Object(chunk) = chunk else { panic!("{chunk:?}") };
        let lists: Vec<Value> = (0..2).map(|i| vm.get(chunk, &i.to_string())).collect();
        let Value::Object(texts) = lists[0] else { panic!() };
        let Value::Object(states) = lists[1] else { panic!() };
        assert_eq!(vm.get(texts, "0"), Value::Text("Gaps".into()));
        assert_eq!((0..3).map(|i| vm.get(states, &i.to_string())).collect::<Vec<_>>(), [Value::Number(2.0), Value::Number(1.0), Value::Number(0.0)]);
        let mut call = |host: &mut ChallengeMapHost, o: &str, m: &str, args: &[Value]| {
            host.call(&mut vm, &registry, &ctx, &language, &numbers, o, m, args).unwrap()
        };
        call(&mut host, "SignUpPoster", "SetSortedOTLActivityIndex", &[Value::Number(2.0)]);
        assert_eq!(host.lot_index, 2);
        assert_eq!(call(&mut host, "Game", "OnMenuGetItemEnabled", &[Value::Number(0.0), Value::Number(0.0)]), Some(Value::Bool(false)), "a header");
        call(&mut host, "Game", "OnMenuSelect", &[Value::Number(0.0), Value::Number(0.0)]);
        assert_eq!(host.lot_pick, None, "a header takes nothing");
        call(&mut host, "Game", "OnMenuSelect", &[Value::Number(0.0), Value::Number(2.0)]);
        assert_eq!(host.lot_pick.as_deref(), Some("otl_dwtn_01_gap_02"));
    }
}
