//! The challenge HUD components (`hud2/hudtimer`, `hud2/dpo`, `hud2/hudobjective2`) and the own the spot banners
//! (`challenge/ownthespot`, `challenge/killedit`), each on its own APT VM next to the central message HUD.
//! The movies only read: their `HUDComponents.*` natives answer from [`ChallengeHudState`], which the challenge
//! runtime (challenges.rs) or a mod writes. Research b844 / b845; docs/hails-additions/42-challenges.md, "the
//! challenge HUD in play".
use crate::fe::{
    apt_movie::Movie,
    apt_vm::{Host, ObjectKind, Value, Vm},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The components a challenge HUD shows, in draw order (retail eHUDComponent names).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Component {
    Timer,
    Objective,
    Dpo,
    OwnedIt,
    KilledIt,
    /// The 3-2-1-GO before a race (`hud2/hudcountdown`, b995 item 4).
    Countdown,
    /// The race standings (`hud2/leaderboardhud`, b995 item 1).
    Leaderboard,
    /// The tutorial callout, "Coach Frank Says" (`hud2/hudtutorial`, b866 Â§1, b945 Â§2).
    Tutorial,
    /// Follow the leader's distance to the leader (`hud2/huddistance`, template 45, research b1006 item 8).
    DistanceMeter,
    /// Hall of Meat's "Thrasher" bail score popup (`hud2/homscoring`).
    Thrasher,
    /// The centre message and the team banner (`hud2/hudcentral`, b852, b1097).
    Central,
}

impl Component {
    pub const ALL: [Component; 11] = [Component::Timer, Component::Objective, Component::Dpo, Component::OwnedIt, Component::KilledIt,
        Component::Countdown, Component::Leaderboard, Component::Tutorial, Component::DistanceMeter, Component::Thrasher, Component::Central];

    /// The converted movie (`private/hud/runtime/<file>`, tools/prepare_hud.py).
    pub fn file(self) -> &'static str {
        match self {
            Component::Timer => "hudtimer.json",
            Component::Objective => "hudobjective2.json",
            Component::Dpo => "dpo.json",
            Component::OwnedIt => "ownthespot.json",
            Component::KilledIt => "killedit.json",
            Component::Countdown => "hudcountdown.json",
            Component::Leaderboard => "leaderboardhud.json",
            Component::Tutorial => "hudtutorial.json",
            Component::DistanceMeter => "huddistance.json",
            Component::Thrasher => "homscoring.json",
            Component::Central => "hudcentral.json",
        }
    }

    /// The movie's refresh state while shown (b844: timer 3 `UpdateTimerHUD`, dpo 3 `Update`, objective 3
    /// `SetupObjectives`, distance 3 from its refresh 826647E8, homscoring 3 `UpdateScoring`); the banners have none.
    fn refresh_state(self) -> Option<f64> {
        match self {
            Component::Timer | Component::Dpo | Component::Objective | Component::DistanceMeter | Component::Thrasher => Some(3.0),
            Component::OwnedIt | Component::KilledIt | Component::Countdown | Component::Leaderboard | Component::Tutorial | Component::Central => None,
        }
    }
}

/// The challenge families, for the components a family usually shows (Phase 5 C6). The challenge's own scripted HUD
/// commands decide what it shows (C7 to C10 pass the exact list); these are the sets to measure and to test with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    OwnTheSpot,
    Race,
    Contest,
    FollowTheLeader,
}

impl Family {
    pub const ALL: [Family; 4] = [Family::OwnTheSpot, Family::Race, Family::Contest, Family::FollowTheLeader];

    pub fn components(self) -> &'static [Component] {
        match self {
            Family::OwnTheSpot => &[Component::Timer, Component::Objective, Component::OwnedIt, Component::KilledIt],
            Family::Race => &[Component::Timer, Component::Dpo, Component::Countdown, Component::Leaderboard],
            Family::Contest => &[Component::Timer, Component::Dpo, Component::Leaderboard, Component::Countdown, Component::Central],
            Family::FollowTheLeader => &[Component::Timer, Component::DistanceMeter],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Family::OwnTheSpot => "ots",
            Family::Race => "race",
            Family::Contest => "contest",
            Family::FollowTheLeader => "ftl",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }
}

impl ChallengeHudState {
    /// A state that shows every component of `components` with plausible values (the device test script's
    /// `hud <family>`; not a challenge's own).
    pub fn demo(components: &[Component]) -> Self {
        let mut s = Self::default();
        s.timer_text = "1:23.45".into();
        s.timer_flag = 1;
        s.dpo[0] = DpoSlot { numerator: "2,500".into(), denominator: "10,000".into(), title: "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT".into(), highlight: 1, ..Default::default() };
        s.objectives = vec![
            ObjectiveRow { state: 3, kind: 0, title: "#Land a grind".into(), value: String::new(), title_arg: None, retired: false },
            ObjectiveRow { state: 1, kind: 0, title: "#Do a flip".into(), value: String::new(), title_arg: None, retired: false },
        ];
        s.countdown = 3;
        s.leaderboard = LeaderboardHud {
            layout: LEADERBOARD_RANK_NAME_TIME,
            title: "#Race".into(),
            variant: LEADERBOARD_NO_VARIANT.into(),
            rows: vec![
                LeaderboardRow { id: 0, rank: 1, score: 10.0, score_text: "0:10.00".into(), name: "#Player".into(), highlight: true },
                LeaderboardRow { id: 1, rank: 2, score: 12.5, score_text: "0:12.50".into(), name: "#Rival One".into(), highlight: false },
                LeaderboardRow { id: 2, rank: 3, score: 14.0, score_text: "0:14.00".into(), name: "#Rival Two".into(), highlight: false },
            ],
            teams: None,
        };
        s.distance = DistanceHud { metres: 25.0, imperial: false, flag: 1 };
        for c in components {
            s.show(*c, true);
        }
        s
    }
}

/// The front-end sound of each new second under 10 s on the challenge timer.
pub const LOW_TIME_SOUND: &str = "timer_end";

/// One DPO (the score / target box): the numbers as shown and the title text id (retail `DPOSetParams` /
/// `DPOSetTitle`, `DPO_GetParams` items 0, 1, 2 and 4).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DpoSlot {
    pub numerator: String,
    pub denominator: String,
    pub title: String,
    pub highlight: i32,
    /// `DPOSetIcon` (item 3, eDPOIcon; the movie does not draw it, b997 section 1).
    #[serde(default)]
    pub icon: u8,
    /// `DPOSetFormatType` + `DPOSetParams`: when set, the texts come from these values (formatter 8266AF68) instead of
    /// `numerator` / `denominator`.
    #[serde(default)]
    pub value: Option<DpoValue>,
}

/// A DPO's format (eDPOFormat value) and its two numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DpoValue {
    pub format: u8,
    pub numerator: f32,
    pub denominator: f32,
}

/// The rows the objective movie holds.
const OBJECTIVE_ROWS: usize = 4;

/// The rows the HUD reads, in order: a list longer than the movie holds drops its done ones (`retired`, set a moment
/// after they turn green) so the ones left to do come into view (the owner, from the real game). A list that fits keeps
/// them, ticked.
fn visible_objectives(rows: &[ObjectiveRow]) -> impl Iterator<Item = &ObjectiveRow> {
    let long = rows.len() > OBJECTIVE_ROWS && rows.iter().any(|r| !r.retired);
    rows.iter().filter(move |r| !long || !r.retired)
}

/// One objective row (`Objective_GetObjective*`): state 0 fail, 1 success, 2 inactive, 3 active, 4 disabled; kind
/// 0 = a state row, otherwise a fraction row showing `value`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveRow {
    pub state: i32,
    pub kind: i32,
    pub title: String,
    pub value: String,
    /// The title's argument (tObjectiveDefinition word 4): retail formats the title with it once, in the objective
    /// constructor (82C726E8 through the typed formatter 8290C9A0, research b1020; upstream 91e1d53e).
    #[serde(default)]
    pub title_arg: Option<String>,
    /// Done long enough to have shown its tick: it may leave a list too long for the movie.
    #[serde(default)]
    pub retired: bool,
}

/// What the challenge HUD shows (retail's HUD elements `timer`, `dpo`, `objective` and the banner flags).
/// Serializable: the authority's run writes it, peers and replays show the same.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChallengeHudState {
    pub shown: Vec<Component>,
    pub timer_text: String,
    /// `Timer_GetData` item 1: the movie draws the time red when it is 0.
    pub timer_flag: i32,
    pub dpo: [DpoSlot; 2],
    pub two_dpos: bool,
    pub objectives: Vec<ObjectiveRow>,
    /// The objective HUD's activity name line (a text id the movie localizes): the tutorial's title ("Riding On 4
    /// Wheels" in the PS3 recording) and the other challenges' titles.
    #[serde(default)]
    pub activity_title: Option<String>,
    /// Whole seconds left on the race countdown (`Countdown_GetCountdownTime` "#%d"; 0 draws GO).
    #[serde(default)]
    pub countdown: i32,
    #[serde(default)]
    pub leaderboard: LeaderboardHud,
    #[serde(default)]
    pub callout: CalloutHud,
    #[serde(default)]
    pub distance: DistanceHud,
    #[serde(default)]
    pub central: CentralHud,
    /// The second, lower and smaller message (ShowModifiedCentralMessage 82850770): beside the first, on its own time.
    pub lower: CentralHud,
    /// The running bail for the Thrasher popup (kept after it ends: the outro plays with its numbers).
    #[serde(skip)]
    pub hom: Option<skate_core::career_stats::HomPopup>,
    /// Game Settings > Units (the popup's speed and drop texts).
    #[serde(default)]
    pub imperial: bool,
}

/// A message in the middle of the screen, while [`Component::Central`] shows and `up`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CentralHud {
    /// A text id, or a `#literal`.
    pub text: String,
    /// Fills the text's `{n:type}` in order, comma-separated: text ids, `#literal`s, numbers. A team banner's is one name.
    pub arg: Option<String>,
    /// The team banner of this team (0 red, 1 blue; ShowTeamCentralMessage 82850AF0).
    pub team: Option<i32>,
    pub up: bool,
    /// Counts the messages: the same text again shows again.
    pub serial: u32,
}

impl CentralHud {
    /// The movie's screen events that show and hide it (4 / 5, the lower slot 10 / 11, the team banner 13 / 14).
    fn states(&self, lower: bool) -> (f64, f64) {
        if lower {
            (10.0, 11.0)
        } else if self.team.is_some() {
            (13.0, 14.0)
        } else {
            (4.0, 5.0)
        }
    }

    /// How long it stays (82664550: 0x78 updates for the banner, 0xB4 for a message, 30 a second).
    pub fn seconds(&self) -> f32 {
        if self.team.is_some() { 120.0 / 30.0 } else { crate::hud_central::DISPLAY_SECONDS }
    }
}

/// What `DistanceMeter_GetData` (8265C978) returns: the shown distance as text (meters, or feet under imperial units)
/// and the color flag (0 red, 1 white).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DistanceHud {
    pub metres: f32,
    pub imperial: bool,
    pub flag: i32,
}

/// The tutorial callout as the movie reads it, and the SetState values the callout component sent (doc 42,
/// "Tutorial callout").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CalloutHud {
    /// GetTutorialHalText: a text id or literal.
    pub text: String,
    /// GetTutorialGesturesButtons: gesture, button, connector per slot.
    pub gestures: Vec<[String; 3]>,
    /// PlayerStance_IsRegular.
    pub regular: bool,
    /// The latest states, oldest first (at most 16), and the running count of every state sent.
    pub states: Vec<i32>,
    pub sent: u32,
}

// skate_vita: `take_callout` (the callout states of the C8 presenter) comes with chunk C8.

/// The variant text id the leaderboard movie treats as "no variant".
pub const LEADERBOARD_NO_VARIANT: &str = "ID_COMMON_UNKNOWN";

/// The leaderboard movie's data (`Leaderboard_Get*Block`, b995 item 1; layouts read from the disc movie 2026-11-08).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LeaderboardHud {
    /// eLeaderBoardHUD layout (the movie's own values: RankNameTime 4 for races).
    pub layout: i32,
    /// `Mission.GetTitle` (a text id or literal).
    pub title: String,
    /// The variant line under the title (setup block item 3, HUD2 SetVariantString); the movie hides it for
    /// [`LEADERBOARD_NO_VARIANT`] ("#Unknown" too).
    pub variant: String,
    /// One row per racer, in data order (stable racer ids).
    pub rows: Vec<LeaderboardRow>,
    /// A team challenge's two team rows (LeaderboardHUDInit teamsEnabled; research b1093 section 1).
    #[serde(default)]
    pub teams: Option<TeamBoard>,
}

/// The leaderboard's team rows: team 0 is the player's, drawn on top (red), team 1 below (blue).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamBoard {
    /// Text ids or `#literal`s.
    pub names: [String; 2],
    pub ranks: [i32; 2],
    pub scores: [f32; 2],
    pub highlight: [bool; 2],
    /// The row ids on team 0; every other row is on team 1.
    pub top: Vec<u32>,
}

impl TeamBoard {
    fn team(&self, id: u32) -> usize {
        usize::from(!self.top.contains(&id))
    }
}

/// One racer row: the 8 data-block items (rank, score, score text, highlight, turn, team, row slot, sort id) and its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LeaderboardRow {
    pub id: u32,
    pub rank: i32,
    /// Below 0 the movie shows "--" instead of `score_text`.
    pub score: f32,
    pub score_text: String,
    /// A text id (localized by the movie's language) or a `#literal`.
    pub name: String,
    /// The local player's row.
    pub highlight: bool,
}

/// The race layout (`eLeaderBoardHUD_RankNameTime`, set to 4 in leaderboardhud's init).
pub const LEADERBOARD_RANK_NAME_TIME: i32 = 4;
/// Contests with integer scores (`eLeaderBoardHUD_RankNameScore`).
pub const LEADERBOARD_RANK_NAME_SCORE: i32 = 3;
/// Contests with float scores (`eLeaderBoardHUD_RankNameFloatscore`).
pub const LEADERBOARD_RANK_NAME_FLOATSCORE: i32 = 6;

impl ChallengeHudState {
    pub fn show(&mut self, component: Component, shown: bool) {
        self.shown.retain(|c| *c != component);
        if shown {
            self.shown.push(component);
        }
    }

    pub fn is_shown(&self, component: Component) -> bool {
        self.shown.contains(&component)
    }
}

/// skate_vita (Phase 5 C6): the part of the state a component read last, to tell whether it needs its refresh state.
/// Upstream formatted it into a `String` per component per call and cloned the whole state into the movie's bindings; this
/// compares fields in place and copies only what changed.
#[derive(Clone, Debug, Default, PartialEq)]
enum Read {
    #[default]
    Nothing,
    Timer(String, i32),
    Dpo([DpoSlot; 2], bool),
    Objective(Vec<ObjectiveRow>),
    Countdown(i32),
    Leaderboard(LeaderboardHud),
    Distance(DistanceHud),
    Thrasher(Option<skate_core::career_stats::HomPopup>),
    Central(Box<[CentralHud; 2]>),
}

impl Read {
    fn of(component: Component, s: &ChallengeHudState) -> Self {
        match component {
            Component::Timer => Read::Timer(s.timer_text.clone(), s.timer_flag),
            Component::Dpo => Read::Dpo(s.dpo.clone(), s.two_dpos),
            Component::Objective => Read::Objective(s.objectives.clone()),
            Component::OwnedIt | Component::KilledIt | Component::Tutorial => Read::Nothing,
            Component::Countdown => Read::Countdown(s.countdown),
            Component::Leaderboard => Read::Leaderboard(s.leaderboard.clone()),
            Component::DistanceMeter => Read::Distance(s.distance.clone()),
            Component::Thrasher => Read::Thrasher(s.hom.clone()),
            Component::Central => Read::Central(Box::new([s.central.clone(), s.lower.clone()])),
        }
    }

    /// Whether `s` reads the same as this, without copying anything.
    fn matches(&self, component: Component, s: &ChallengeHudState) -> bool {
        match (self, component) {
            (Read::Timer(t, f), Component::Timer) => *t == s.timer_text && *f == s.timer_flag,
            (Read::Dpo(d, two), Component::Dpo) => *d == s.dpo && *two == s.two_dpos,
            (Read::Objective(o), Component::Objective) => *o == s.objectives,
            (Read::Countdown(n), Component::Countdown) => *n == s.countdown,
            (Read::Leaderboard(l), Component::Leaderboard) => *l == s.leaderboard,
            (Read::Distance(d), Component::DistanceMeter) => *d == s.distance,
            (Read::Thrasher(h), Component::Thrasher) => *h == s.hom,
            (Read::Central(c), Component::Central) => c[0] == s.central && c[1] == s.lower,
            (Read::Nothing, Component::OwnedIt | Component::KilledIt | Component::Tutorial) => true,
            _ => false,
        }
    }
}

/// A DPO's numerator and denominator text: its values through the retail formatter (skate-core `dpo`, templates
/// localized and filled like FELanguage), else the texts as written.
fn dpo_texts(slot: &DpoSlot, localize: impl Fn(&str) -> String) -> (String, String) {
    use skate_core::challenges::dpo::{self, DpoFormat, DpoText};
    let Some(v) = slot.value else { return (slot.numerator.clone(), slot.denominator.clone()) };
    let format = DpoFormat::from_value(v.format).unwrap_or_default();
    let fill = |t: DpoText| match t {
        DpoText::Plain(s) => s,
        DpoText::Template { id, value } => crate::fe::fe_language::format_string(
            &crate::fe::fe_language::NumberFormat::default(), &localize(id), &[crate::fe::fe_language::Arg::Number(value)]),
    };
    (fill(dpo::numerator(format, v.numerator)), fill(dpo::denominator(format, v.denominator)))
}

pub fn array(vm: &mut Vm, values: impl IntoIterator<Item = Value>) -> Result<Value, String> {
    let object = vm.object(ObjectKind::Plain);
    let mut n = 0;
    for value in values {
        vm.set(object, n.to_string(), value)?;
        n += 1;
    }
    vm.set(object, "length", Value::Number(n as f64))?;
    Ok(Value::Object(object))
}

pub struct Bindings {
    pub movie: Movie,
    state: ChallengeHudState,
    /// `Audio.PlaySound` names the movie asked for since the last update (`fe` record names).
    pub sounds: Vec<String>,
    /// The screen controller the movie registered (`ScreenManager.OnLoaded(movie, controller)`).
    controller: Option<usize>,
    /// The last `Mission.SetKilledItShakeActivation` argument.
    pub shake: bool,
    random: u32,
    /// Object.registerClass bindings: linkage name -> class function.
    classes: BTreeMap<String, usize>,
    /// The Thrasher popup adds up its bonus rows itself: what it was told so far (peds, vehicles, props, tweak
    /// points), and the new scores it has yet to read.
    sent: ([usize; 3], u32),
    fresh: ([Vec<u32>; 3], u32),
    /// hudcentral's image renderer.
    image_slots: crate::fe::image_renderer_host::ImageSlots,
}

impl Bindings {
    /// The centre message's text, localized and filled.
    fn central_text(&self, central: &CentralHud) -> String {
        use crate::fe::fe_language::{format_typed, retail_typed, NumberFormat};
        let text = &self.movie.text_assets;
        let template = text.localize(&central.text);
        let Some(arg) = &central.arg else { return template };
        let shown = |a: &str| text.localize(a).trim_start_matches('#').to_owned();
        if central.team.is_some() {
            return template.replace("{0:s}", &shown(arg));
        }
        let (format, args) = (NumberFormat::default(), arg.split(',').map(shown).collect::<Vec<_>>());
        format_typed(&format, &template, &args, |kind, a| retail_typed(&format, kind, a))
    }
}

impl Host for Bindings {
    fn property_changed(&mut self, vm: &mut Vm, object: usize, key: &str) -> Result<(), String> {
        if key == "text" || key == "autoSize" {
            self.movie.text_changed(vm, object)?;
        }
        if ["_xscale", "_yscale", "_rotation", "_width", "_height"].iter().any(|k| key.eq_ignore_ascii_case(k)) {
            self.movie.transform_changed(vm, object, key)?;
        }
        Ok(())
    }
    fn call(&mut self, vm: &mut Vm, object: usize, method: &str, args: Vec<Value>) -> Result<Value, String> {
        if self.movie.method(vm, object, method, &args)? {
            return Ok(Value::Undefined);
        }
        // MovieClip.attachMovie(linkage, name, depth[, init]) on one of this movie's clips (the gesture item attaches
        // its "g_" + gesture symbol); the new subtree's class constructors run before it returns, as on the menu
        // stage (apt_stage).
        // MovieClip.createEmptyMovieClip(name, depth): an empty sprite in this movie's display tree (gesture_item's
        // holder for the attached gesture).
        if method == "createEmptyMovieClip" && self.movie.instances.contains_key(&object) {
            let name = args.first().map(Value::text).unwrap_or_default();
            let depth = args.get(1).map_or(0, crate::fe::apt_vm::to_integer);
            let id = crate::fe::apt_stage::new_clip(vm, object, &name)?;
            self.movie.adopt_empty(vm, id, object, depth)?;
            return Ok(Value::Object(id));
        }
        if method == "attachMovie" && self.movie.instances.contains_key(&object) {
            let linkage = args.first().map(Value::text).unwrap_or_default();
            let name = args.get(1).map(Value::text).unwrap_or_default();
            let depth = args.get(2).map_or(0, crate::fe::apt_vm::to_integer);
            let init = match args.get(3) {
                Some(Value::Object(o)) => Some(*o),
                _ => None,
            };
            let before = self.movie.immediate.len();
            let Some(child) = self.movie.attach(vm, object, &linkage, &name, depth, init)? else {
                return Ok(Value::Undefined);
            };
            let queued: Vec<crate::fe::apt_movie::Pending> = self.movie.immediate.drain(before.min(self.movie.immediate.len())..).collect();
            let (mut ctors, rest): (Vec<_>, Vec<_>) = queued.into_iter().partition(|p| p.event == crate::fe::apt_movie::CLASS_CONSTRUCTOR);
            self.movie.immediate.extend(rest);
            ctors.sort_by_key(|p| p.object == child);
            let ctors: Vec<(usize, usize)> = ctors
                .iter()
                .filter_map(|p| Some((p.object, *self.movie.classes.get(&self.movie.instances.get(&p.object)?.character)?)))
                .collect();
            for (clip, class) in ctors {
                vm.call_function(class, clip, vec![], self)?;
            }
            return Ok(Value::Object(child));
        }
        let native = match vm.objects.get(object).map(|o| &o.kind) {
            Some(ObjectKind::Native(name)) => name.as_str(),
            _ => "global",
        };
        let row = |i: usize| visible_objectives(&self.state.objectives).nth(args.get(i).map_or(0.0, |v| v.number()) as usize).cloned().unwrap_or_default();
        let s = &self.state;
        match (native, method) {
            ("Math", "floor") => Ok(Value::Number(args.first().ok_or("Math.floor argument")?.number().floor())),
            ("Math", "random") => {
                // Presentation-only random source.
                self.random ^= self.random << 13;
                self.random ^= self.random >> 17;
                self.random ^= self.random << 5;
                Ok(Value::Number(self.random as f64 / 4294967296.0))
            }
            ("global", "ASSetPropFlags") => Ok(Value::Undefined),
            ("Object", "registerClass") => {
                if let (Some(name), Some(Value::Object(class))) = (args.first(), args.get(1)) {
                    self.classes.insert(name.text(), *class);
                    return Ok(Value::Bool(true));
                }
                Ok(Value::Bool(false))
            }
            ("HUDComponents", "Timer_GetData") => array(vm, [Value::Text(s.timer_text.clone()), Value::Number(s.timer_flag as f64)]),
            ("HUDComponents", "DistanceMeter_GetData") => {
                let text = &self.movie.text_assets;
                let float = |x: f64, d: usize| crate::fe::fe_language::NumberFormat::default().float(x, d);
                let shown = skate_core::career_stats::distance_text(s.distance.metres as f64, s.distance.imperial, &float,
                    &text.localize("ID_COMMON_METRIC_DISTANCE"), &text.localize("ID_COMMON_METRIC_NEW_FEET"));
                array(vm, [Value::Text(shown), Value::Number(s.distance.flag as f64)])
            }
            // homscoring (natives 8265FE70 to 826601E8, filled from the bail record by 82774828).
            ("HUDComponents", "HOM_GetScore") => Ok(Value::Number(s.hom.as_ref().map_or(0.0, |h| h.total as f64))),
            // Speed (m/s), drop (m), air (s), time in the bail (s), rotation; then each row's forced-on flag.
            ("HUDComponents", "HOM_GetBonusData") => {
                let h = s.hom.clone().unwrap_or_default();
                let numbers = [h.speed, h.drop_metres, h.air_seconds, h.bail_seconds, 0.0].map(|v| Value::Number(v as f64));
                array(vm, numbers.into_iter().chain((0..5).map(|_| Value::Bool(false))))
            }
            ("HUDComponents", "HOM_GetBonusScores") => {
                let h = s.hom.clone().unwrap_or_default();
                array(vm, [h.speed_score, h.drop_score, h.air_score, h.bail_score, h.rotation_score].map(|v| Value::Number(v as f64)))
            }
            // Only what is new since the last read: cars, props, body tweak, peds, skaters (none offline).
            ("HUDComponents", "HOM_GetBonusCollisionData") => {
                let h = s.hom.clone().unwrap_or_default();
                for (i, list) in [&h.vehicles, &h.objects, &h.peds].into_iter().enumerate() {
                    self.fresh.0[i] = list.get(self.sent.0[i]..).map_or_else(Vec::new, <[u32]>::to_vec);
                    self.sent.0[i] = list.len();
                }
                self.fresh.1 = h.tweak_score.saturating_sub(self.sent.1);
                self.sent.1 = h.tweak_score;
                let n = |i: usize| Value::Number(self.fresh.0[i].len() as f64);
                let values = [n(0), n(1), Value::Bool(self.fresh.1 > 0), n(2), Value::Number(0.0)];
                array(vm, values)
            }
            ("HUDComponents", "HOM_GetBonusCollisionScore") => {
                let mut list = |i: usize| array(vm, self.fresh.0[i].iter().map(|p| Value::Number(*p as f64)));
                let (cars, props, peds) = (list(0)?, list(1)?, list(2)?);
                let skaters = array(vm, [])?;
                array(vm, [cars, props, Value::Number(self.fresh.1 as f64), peds, skaters])
            }
            ("HUDComponents", "DPO_IsUsingTwoDPOs") => Ok(Value::Bool(s.two_dpos)),
            // hudcountdown's ShowCountdown: "#3" / "#2" / "#1" pick the number frame, anything else GO (8265D910 "#%d").
            ("HUDComponents", "Countdown_GetCountdownTime") => Ok(Value::Text(format!("#{}", s.countdown))),
            // The stadium voice set (FE_SOUND_CHALLENGE_STAD_*) is for contests in a stadium; races use COUNT_*.
            ("HUDComponents", "Countdown_IsInStadium") => Ok(Value::Bool(false)),
            // leaderboardhud SetupScreen: [players, top team players, layout, -, is teams, online mission, show players].
            ("HUDComponents", "Leaderboard_GetSetupDataBlock") => {
                let l = &s.leaderboard;
                let top = l.teams.as_ref().map_or(0, |t| t.top.len());
                array(vm, [Value::Number(l.rows.len() as f64), Value::Number(top as f64), Value::Number(l.layout as f64), Value::Text(l.variant.clone()),
                    Value::Bool(l.teams.is_some()), Value::Bool(false), Value::Bool(true)])
            }
            ("HUDComponents", "Leaderboard_GetLeaderboardNameBlock") => {
                // N + 2 with teams: the team names after the rows'. (Ours keep their first character, see `challenges::teams`.)
                let teams = s.leaderboard.teams.iter().flat_map(|t| &t.names);
                let names: Vec<Value> = s.leaderboard.rows.iter().map(|r| &r.name).chain(teams).map(|n| Value::Text(self.movie.text_assets.localize(n))).collect();
                array(vm, names)
            }
            // RefreshAll: per row (playerStructItems 8) rank, score, score text, highlight, turn, team, row slot (the
            // `player_<n>` clip: the row's place in rank order, tied ranks by row id, one clip each), sort id.
            // The score text by layout (8265DFD8): a float score is a distance (`%.1f` into ID_COMMON_DISTANCE, 8265DF38).
            ("HUDComponents", "Leaderboard_GetLeaderboardDataBlock") => {
                let text = &self.movie.text_assets;
                let float = |x: f64, d: usize| crate::fe::fe_language::NumberFormat::default().float(x, d);
                let distance = |n: f64| skate_core::career_stats::distance_text(n.max(0.0), s.imperial, &float,
                    &text.localize("ID_COMMON_METRIC_DISTANCE"), &text.localize("ID_COMMON_METRIC_NEW_FEET"));
                let teams = s.leaderboard.teams.as_ref();
                let mut items: Vec<Value> = s.leaderboard.rows.iter().flat_map(|r| {
                    // With teams each team fills its own slots: team 0 from 0, team 1 after it (b1093 section 1.1).
                    let team = teams.map(|t| t.team(r.id));
                    let above = s.leaderboard.rows.iter().filter(|o| team == teams.map(|t| t.team(o.id)) && (o.rank, o.id) < (r.rank, r.id)).count();
                    let first = if team == Some(1) { teams.map_or(0, |t| t.top.len()) } else { 0 };
                    let slot = (first + above).min(7);
                    let score_text = if s.leaderboard.layout == LEADERBOARD_RANK_NAME_FLOATSCORE {
                        distance(r.score as f64)
                    } else {
                        r.score_text.clone()
                    };
                    [Value::Number(r.rank as f64), Value::Number(r.score as f64), Value::Text(score_text),
                        Value::Bool(r.highlight), Value::Number(0.0), Value::Number(team.map_or(0, |t| t + 1) as f64), Value::Number(slot as f64), Value::Number(r.id as f64)]
                }).collect();
                // The two team rows (teamStructItems 3): score text, rank, highlight.
                if let Some(t) = teams {
                    for k in 0..2 {
                        let score = if s.leaderboard.layout == LEADERBOARD_RANK_NAME_FLOATSCORE { distance(t.scores[k] as f64) } else { crate::fe::fe_language::NumberFormat::default().int(t.scores[k] as i64) };
                        items.extend([Value::Text(score), Value::Number(t.ranks[k] as f64), Value::Bool(t.highlight[k])]);
                    }
                }
                array(vm, items)
            }
            // The centre message: [text, style (0: off-white), ...], each slot from the state's one message.
            ("HUDComponents", "Central_GetMessageData") => {
                let text = self.central_text(&s.central);
                array(vm, [Value::Text(text), Value::Number(0.0)])
            }
            ("HUDComponents", "Central_GetModifiedMessageData") => {
                let text = self.central_text(&s.lower);
                array(vm, [Value::Text(text), Value::Number(0.0), Value::Number(0.0), Value::Number(0.0)])
            }
            ("HUDComponents", "Central_GetTeamMessageData") => {
                let (text, team) = (self.central_text(&s.central), s.central.team.unwrap_or(0));
                array(vm, [Value::Text(text), Value::Number(team as f64)])
            }
            ("HUDComponents", "Central_GetAudioHook") => Ok(Value::Number(0.0)),
            // SetState 13 passes it to ShowTeamMessage, whose body never reads it (b1097).
            ("Mission", "GetTeamInfo") => array(vm, [Value::Text(String::new()), Value::Text(String::new())]),
            ("Audio", "PlayGenCentralMsge") => Ok(Value::Undefined),
            // The banner's logo loader. NOT RETAIL YET (memory): no picture beside the banner's text.
            ("Game", m) if m.starts_with("ImageRenderer_") => Ok(self.image_slots.call("Game", m, &args).unwrap_or(Value::Undefined)),
            ("HUDComponents", "GetTutorialHalText") => Ok(Value::Text(self.movie.text_assets.localize(&s.callout.text))),
            // [count, gesture, button, connector, ...] (82661238).
            ("HUDComponents", "GetTutorialGesturesButtons") => {
                let g = &s.callout.gestures;
                let items: Vec<Value> = std::iter::once(Value::Number(g.len() as f64)).chain(g.iter().flatten().map(|t| Value::Text(t.clone()))).collect();
                array(vm, items)
            }
            ("HUDComponents", "PlayerStance_IsRegular") => Ok(Value::Bool(s.callout.regular)),
            // The tutorial's gesture items draw for the player's stance (`SetUseInGameStance`): their mirror is
            // `!IsStanceTrickGesturesFlipped()`, so a goofy skater's are flipped here (unanswered, every gesture was
            // mirrored the regular way; owner, device 28 Nov). Natural stance only: riding switch is not read.
            ("Tricks", "IsStanceTrickGesturesFlipped") => Ok(Value::Bool(!s.callout.regular)),
            ("Mission", "GetTitle") => Ok(Value::Text(self.movie.text_assets.localize(&s.leaderboard.title))),
            // Voice chat status per row: only read in online missions.
            ("FELeaderboard", "GetVoipStatus") => {
                let n = s.leaderboard.rows.len();
                array(vm, (0..n).map(|_| Value::Number(0.0)))
            }
            ("HUDComponents", "DPO_GetParams") => {
                let slots = if s.two_dpos { &s.dpo[..] } else { &s.dpo[..1] };
                let text = &self.movie.text_assets;
                let items: Vec<Value> = slots
                    .iter()
                    .flat_map(|d| {
                        let (numerator, denominator) = dpo_texts(d, |id| text.localize(id));
                        [Value::Text(numerator), Value::Text(denominator), Value::Text(d.title.clone()),
                            Value::Number(d.icon as f64), Value::Number(d.highlight as f64)]
                    })
                    .collect();
                array(vm, items)
            }
            ("HUDComponents", "Objective_GetMaxNumObjectives") => Ok(Value::Number(OBJECTIVE_ROWS as f64)),
            ("HUDComponents", "Objective_GetNumObjectives") => Ok(Value::Number(visible_objectives(&s.objectives).take(OBJECTIVE_ROWS).count() as f64)),
            ("HUDComponents", "Objective_GetObjectiveState") => Ok(Value::Number(row(0).state as f64)),
            ("HUDComponents", "Objective_GetObjectiveType") => Ok(Value::Number(row(0).kind as f64)),
            ("HUDComponents", "Objective_GetObjectiveTitle") => {
                let r = row(0);
                Ok(Value::Text(match r.title_arg {
                    Some(arg) => {
                        let format = crate::fe::fe_language::NumberFormat::default();
                        let typed = |kind: &str, a: &str| crate::fe::fe_language::retail_typed(&format, kind, a);
                        format!("#{}", crate::fe::fe_language::format_typed(&format, &self.movie.text_assets.localize(&r.title), &[arg], typed))
                    }
                    None => r.title,
                }))
            }
            ("HUDComponents", "Objective_GetObjectiveValue") => Ok(Value::Text(row(0).value)),
            // The challenge's title, and no activity type (PS3 recording; upstream 91e1d53e).
            ("HUDComponents", "Objective_GetActivityTitle") => Ok(Value::Text(s.activity_title.clone().unwrap_or_default())),
            ("HUDComponents", "Objective_GetActivityType") => Ok(Value::Text(String::new())),
            ("HUDComponents", "Objective_GetActivityNameVisibility") => Ok(Value::Bool(s.activity_title.is_some())),
            ("HUDComponents", "Objective_GetActivityTypeVisibility") => Ok(Value::Bool(false)),
            ("FELanguage", "GetLanguage") => Ok(Value::Text("english".into())),
            ("FELanguage", "GetLocalizedFormatStringCustom") => {
                let id = args.first().map(|v| v.text()).unwrap_or_default();
                let template = self.movie.text_assets.localize(&id);
                let typed_text = matches!(id.as_str(), "ID_HOM_SPEED_VALUE" | "ID_COMMON_METRIC_METERS");
                let Some(value) = args.get(1).filter(|_| typed_text).map(Value::number) else { return Ok(Value::Text(template)) };
                let format = crate::fe::fe_language::NumberFormat::default();
                let text = &self.movie.text_assets;
                let typed = |kind: &str, _: &str| match kind {
                    // 824FE968: km/h (x 3.6), or MPH (x 2.25) under imperial units.
                    "speed" => Some(format!("{} {}", format.float(value * if s.imperial { 2.25 } else { 3.6 }, 1),
                        text.localize(if s.imperial { "ID_COMMON_MPH" } else { "ID_COMMON_KMPH" }))),
                    "distance" => Some(skate_core::career_stats::distance_text(value, s.imperial, &|x, d| format.float(x, d),
                        &text.localize("ID_COMMON_METRIC_DISTANCE"), &text.localize("ID_COMMON_METRIC_NEW_FEET"))),
                    _ => None,
                };
                Ok(Value::Text(format!("#{}", crate::fe::fe_language::format_typed(&format, &template, &[value.to_string()], typed))))
            }
            ("FELanguage", "GetLocalizedFormatNumberString") => {
                let n = args.first().map_or(0.0, Value::number);
                Ok(Value::Text(crate::fe::fe_language::NumberFormat::default().int(n as i64)))
            }
            ("FELanguage", "GetLocaleText") => Ok(Value::Text(self.movie.text_assets.localize(&args.first().map(Value::text).unwrap_or_default()))),
            // 825AAC08: seconds and hundredths (the popup appends the unit).
            ("FELanguage", "GetLocalizedTime") => Ok(Value::Text(format!("#{:.2}", args.first().map_or(0.0, Value::number).max(0.0)))),
            ("Mission", "IsInSkateParkTutorial") => Ok(Value::Bool(false)),
            // The killed it banner's camera shake switch; the shake is not ported (doc 42 open questions).
            ("Mission", "SetKilledItShakeActivation") => {
                self.shake = args.first().is_some_and(|v| v.truth());
                Ok(Value::Undefined)
            }
            ("Audio", "PlaySound") => {
                if let Some(Value::Text(name)) = args.first() {
                    self.sounds.push(name.clone());
                }
                Ok(Value::Undefined)
            }
            ("Render", "SetEffect") => Ok(Value::Undefined),
            ("ScreenManager", "OnLoaded") => {
                if let Some(Value::Object(controller)) = args.get(1) {
                    self.controller = Some(*controller);
                }
                Ok(Value::Undefined)
            }
            ("ScreenManager", _) => Ok(Value::Undefined),
            _ => Err(format!("Unimplemented challenge HUD binding {native}.{method}")),
        }
    }
}

/// One component movie.
pub struct Runtime {
    pub vm: Vm,
    pub bindings: Bindings,
    pub component: Component,
    controller: usize,
    shown: bool,
    read: Read,
    /// The timer showed a low time (under 10 s) at its last refresh.
    low: bool,
    /// The callout state count already sent to hudtutorial.
    callout_sent: u32,
    /// The screen event that hides the centre message up now.
    /// The two messages up now (upper, lower): the message's serial and the event that hides it.
    central_up: [Option<(u32, f64)>; 2],
}

/// `_global` values one HUD movie writes and another reads. Retail runs every HUD movie on one `_global`; ours each run
/// on their own VM, so these are copied from the writer to the others after each update. The DPO moves up by the
/// leaderboard's height (doc 42, "The leaderboard").
pub const SHARED_GLOBALS: &[(Component, &str)] = &[(Component::Leaderboard, "LeaderboardHUD_Height")];

/// skate_vita (memory): a component from its file's `bytes`, its shapes with it; `read` answers for the menu set the
/// imports come from. The file's tree is gone when this returns.
pub fn load_component(component: Component, bytes: Vec<u8>, shared: &mut crate::fe::apt_text::SharedText,
                      read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<(Runtime, crate::fe::apt_scene::Shapes), String> {
    let crate::hud_imports::MovieFile { rest: json, characters, actions, mut shapes } =
        crate::hud_imports::MovieFile::parse(&bytes).map_err(|e| format!("{}: {e}", component.file()))?;
    drop(bytes);
    let libraries = crate::hud_imports::HudLibraries::load_with(read, &[&json]);
    shared.extend_fonts(&json)?;
    let text = crate::fe::apt_text::TextAssets::with_shared(&json, shared)?;
    let mut movie = Movie::from_parts(&json, characters, actions, text)?;
    libraries.link_into(&format!("hud/{}", component.file()), &json, &mut movie)?;
    drop(json);
    let runtime = Runtime::load_movie(component, movie, &[], &libraries)?;
    shapes.extend(libraries.imported_shapes(&runtime.bindings.movie));
    Ok((runtime, shapes))
}

impl Runtime {
    /// A plain `_global` value (objects belong to this VM and are never shared).
    pub fn shared_global(&self, key: &str) -> Option<Value> {
        self.vm.objects.get(self.vm.global)?.fields.get(key).filter(|v| !matches!(v, Value::Object(_))).cloned()
    }

    pub fn set_shared_global(&mut self, key: &str, value: Value) {
        let global = self.vm.global;
        if let Some(o) = self.vm.objects.get_mut(global) {
            if o.fields.get(key) != Some(&value) {
                o.fields.insert(key.into(), value);
            }
        }
    }

    /// `sounds`: the `fe` record names, registered as `FE_SOUND_<NAME>` like the front end's RegisterAudioEnum.
    #[cfg(test)]
    pub fn load(component: Component, json: &serde_json::Value, sounds: &[String]) -> Result<Self, String> {
        Self::load_linked(component, json, sounds, &crate::hud_imports::HudLibraries::default())
    }

    /// skate_vita (Phase 5 C6, memory): the component with the text tables shared by every component of the session
    /// (`shared` is extended with this movie's fonts first); each movie then costs its own clips and scripts, not a
    /// copy of the 13,607-string language table.
    pub fn load_shared(component: Component, json: &serde_json::Value, sounds: &[String], shared: &mut crate::fe::apt_text::SharedText,
                       libraries: &crate::hud_imports::HudLibraries) -> Result<Self, String> {
        shared.extend_fonts(json)?;
        let mut movie = Movie::load_shared(json, shared)?;
        libraries.link_into(&format!("hud/{}", component.file()), json, &mut movie)?;
        Self::load_movie(component, movie, sounds, libraries)
    }

    /// As `load`, with the movie's imports linked from `libraries` (hudtutorial's gesture / button items).
    pub fn load_linked(component: Component, json: &serde_json::Value, sounds: &[String], libraries: &crate::hud_imports::HudLibraries) -> Result<Self, String> {
        let movie = libraries.link(&format!("hud/{}", component.file()), json)?;
        Self::load_movie(component, movie, sounds, libraries)
    }

    fn load_movie(component: Component, movie: Movie, sounds: &[String], libraries: &crate::hud_imports::HudLibraries) -> Result<Self, String> {
        let mut vm = Vm::new();
        for name in ["MovieClip", "FELanguage", "HUDComponents", "Math", "Audio", "Mission", "ScreenManager", "Render", "FELeaderboard", "Tricks", "Game"] {
            let object = vm.object(ObjectKind::Native(name.into()));
            let prototype = vm.object(ObjectKind::Plain);
            vm.set(object, "prototype", Value::Object(prototype))?;
            vm.set(vm.global, name, Value::Object(object))?;
        }
        let Value::Object(manager) = vm.get(vm.global, "ScreenManager") else {
            return Err("ScreenManager".into());
        };
        for (name, colour) in crate::hud_central::SCREEN_MANAGER_COLOURS {
            vm.set(manager, name, Value::Number(colour))?;
        }
        for name in sounds {
            vm.set(vm.global, format!("FE_SOUND_{}", name.to_ascii_uppercase()), Value::Text(name.clone()))?;
        }
        vm.set(vm.global, "Screen_EdgeOffset", Value::Number(0.0))?;
        // Linked library classes register through Object.registerClass (gesture_item: "Gesture Item").
        if !libraries.is_empty() {
            let object = vm.object(ObjectKind::Native("Object".into()));
            let prototype = vm.object(ObjectKind::Plain);
            vm.set(object, "prototype", Value::Object(prototype))?;
            vm.set(vm.global, "Object", Value::Object(object))?;
        }
        let mut bindings = Bindings {
            movie,
            state: ChallengeHudState::default(),
            sounds: Vec::new(),
            controller: None,
            shake: false,
            random: 0x9e3779b9,
            classes: BTreeMap::new(),
            sent: Default::default(),
            fresh: Default::default(),
            image_slots: Default::default(),
        };
        for code in &libraries.init {
            vm.run(code, &mut bindings)?;
        }
        let initial: Vec<_> = bindings
            .movie
            .characters
            .values()
            .flat_map(|c| &c.frames)
            .flat_map(|f| &f.controls)
            .filter(|c| c.type_name == "do_init_action")
            .map(|c| c.actions_offset)
            .collect();
        for offset in initial {
            let code = bindings.movie.actions[&offset.to_string()].clone();
            vm.run(&code, &mut bindings)?;
        }
        // registerClass binds by linkage name: every clip of that character gets the class (as the menu stage does).
        let movie = &bindings.movie;
        let classes: BTreeMap<i32, usize> = movie.linkage.iter().map(|(name, character)| (*character, name))
            .chain(movie.class_links.iter().map(|(character, name)| (*character, name)))
            .filter_map(|(character, name)| Some((character, *bindings.classes.get(name)?)))
            .collect();
        bindings.movie.classes.extend(classes);
        vm.begin_update();
        bindings.movie.initialize(&mut vm)?;
        let mut runtime = Self { vm, bindings, component, controller: usize::MAX, shown: false, read: Read::Nothing, low: false, callout_sent: 0, central_up: [None; 2] };
        runtime.drain()?;
        runtime.controller = match (runtime.bindings.controller, runtime.vm.get(runtime.bindings.movie.root, "screen")) {
            (Some(c), _) | (None, Value::Object(c)) => c,
            _ => return Err(format!("{component:?} HUD controller was not constructed")),
        };
        if component == Component::Central {
            runtime.vm.call_method(runtime.controller, "Show", vec![Value::Bool(true)], &mut runtime.bindings)?;
            runtime.drain()?;
        }
        Ok(runtime)
    }

    fn drain(&mut self) -> Result<(), String> {
        let mut calls = 0;
        while let Some(crate::fe::apt_movie::Pending { object, offset, event }) = self.bindings.movie.next_action() {
            calls += 1;
            if calls > 4096 {
                return Err(format!("{:?} HUD frame action limit", self.component));
            }
            if event == crate::fe::apt_movie::CLASS_CONSTRUCTOR {
                let movie = &self.bindings.movie;
                if let Some(class) = movie.instances.get(&object).and_then(|i| movie.classes.get(&i.character)).copied() {
                    self.vm.call_function(class, object, vec![], &mut self.bindings)?;
                }
                continue;
            }
            let code = self.bindings.movie.actions.get(&offset.to_string()).ok_or("Missing challenge HUD action block")?.clone();
            self.vm.run_on(object, &code, &mut self.bindings)?;
        }
        Ok(())
    }

    fn set_state(&mut self, state: f64) -> Result<(), String> {
        self.vm.begin_update();
        self.vm.call_method(self.controller, "SetState", vec![Value::Number(state)], &mut self.bindings)?;
        self.drain()
    }

    /// Bring the movie to `state`: showing it plays its intro (SetState 1) then fills it, hiding plays its outro
    /// (SetState 2 for the components; the banners hide on any state but 1), and a change of what it reads while
    /// shown sends its refresh state. b844 section 4: the C++ caller is not decoded, this order is the movies' own.
    pub fn sync(&mut self, state: &ChallengeHudState) -> Result<(), String> {
        let shown = state.is_shown(self.component);
        let changed = !self.read.matches(self.component, state);
        // A new round's leaderboard (another layout, variant line or row count) is set up again: SetupScreen is what
        // reads the setup block (contest setup_round sets the board up every round).
        let resetup = changed && match &self.read {
            Read::Leaderboard(l) => {
                let of = |l: &LeaderboardHud| (l.layout, l.rows.len(), l.teams.is_some());
                (of(l), &l.variant, &l.title) != (of(&state.leaderboard), &state.leaderboard.variant, &state.leaderboard.title)
            }
            _ => false,
        };
        if changed {
            self.read = Read::of(self.component, state);
        }
        // Nothing to do (the common frame): same reads, same visibility, no new callout state. A hidden component whose
        // reads moved only remembers them; the movie takes the state when it shows.
        let callout = self.component == Component::Tutorial && state.callout.sent != self.callout_sent;
        if !callout && (!changed || (!shown && !self.shown)) && shown == self.shown {
            return Ok(());
        }
        self.bindings.state = state.clone();
        // Hiding the popup empties its rows (homscoring `Show(false)`), so the next bail is told everything again.
        if self.component == Component::Thrasher && !shown {
            self.bindings.sent = Default::default();
        }
        // hudcountdown has its own states: 2 = ShowCountdown (one per new second, the number and its sound), 1 =
        // HideCountdown (the movie's SetState, read from the disc movie 2026-11-08).
        // leaderboardhud: 3 = SetupScreen then 1 = Show(true) to show, 4 = RefreshAll on a change, 2 = Show(false).
        if self.component == Component::Leaderboard {
            if shown && !self.shown {
                self.shown = true;
                self.set_state(3.0)?;
                self.set_state(1.0)?;
                self.set_state(4.0)?;
            } else if shown && resetup {
                self.set_state(3.0)?;
                self.set_state(1.0)?;
                self.set_state(4.0)?;
            } else if shown && changed {
                self.set_state(4.0)?;
            } else if !shown && self.shown {
                self.shown = false;
                self.set_state(2.0)?;
            }
            return Ok(());
        }
        // hudtutorial: the states the callout component sent since the last sync, in order.
        if self.component == Component::Tutorial {
            let new = state.callout.sent.wrapping_sub(self.callout_sent) as usize;
            self.callout_sent = state.callout.sent;
            let states = &state.callout.states;
            for s in states[states.len().saturating_sub(new)..].to_vec() {
                use skate_core::challenges::callout as c;
                match s {
                    c::STATE_HIDE | c::STATE_HIDE_TEXT => self.shown = false,
                    c::STATE_SHOW | c::STATE_GESTURES | c::STATE_TEXT | c::STATE_TEXT_FIRST => self.shown = true,
                    _ => {}
                }
                self.set_state(s as f64)?;
            }
            return Ok(());
        }
        if self.component == Component::Central {
            self.shown = shown;
            for (i, slot) in [&state.central, &state.lower].into_iter().enumerate() {
                let (show, hide) = slot.states(i == 1);
                let up = self.central_up[i];
                if shown && slot.up {
                    if up.map(|u| u.0) != Some(slot.serial) {
                        if let Some((_, old)) = up.filter(|u| u.1 != hide) {
                            self.set_state(old)?;
                        }
                        self.set_state(show)?;
                        self.central_up[i] = Some((slot.serial, hide));
                    }
                } else if let Some((_, hide)) = self.central_up[i].take() {
                    self.set_state(hide)?;
                }
            }
            return Ok(());
        }
        if self.component == Component::Countdown {
            if shown && (!self.shown || changed) {
                self.shown = true;
                self.set_state(2.0)?;
            } else if !shown && self.shown {
                self.shown = false;
                self.set_state(1.0)?;
            }
            return Ok(());
        }
        if shown && !self.shown {
            self.shown = true;
            if self.component == Component::Objective {
                self.set_state(100.0)?;
            }
            self.set_state(1.0)?;
            if let Some(refresh) = self.component.refresh_state() {
                self.set_state(refresh)?;
            }
        } else if !shown && self.shown {
            self.shown = false;
            self.set_state(2.0)?;
        } else if shown && changed {
            if let Some(refresh) = self.component.refresh_state() {
                self.set_state(refresh)?;
            }
            // The timer under 10 s flashes on every new second (SetState 4) with the `timer_end` front-end sound
            // (event 0xAABBE111A2855FF0 = hash64("timer_end"), b848) and goes back to normal (5) when the time rises
            // above it again (82663940, b845).
            if self.component == Component::Timer {
                let low = state.timer_flag == 0;
                if low {
                    self.bindings.sounds.push(LOW_TIME_SOUND.into());
                    self.set_state(4.0)?;
                } else if self.low {
                    self.set_state(5.0)?;
                }
                self.low = low;
            }
        }
        Ok(())
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    /// One frame of the movie's timelines.
    pub fn update(&mut self) -> Result<(), String> {
        self.vm.begin_update();
        self.bindings.movie.advance(&mut self.vm)?;
        self.drain()?;
        self.vm.collect(self.bindings.movie.instances.keys().copied())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_objective_list_drops_its_done_rows() {
        let row = |state, title: &str| ObjectiveRow { state, title: title.into(), retired: state == 1, ..Default::default() };
        let titles = |rows: &[ObjectiveRow]| visible_objectives(rows).map(|r| r.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&[row(1, "a"), row(3, "b")]), ["a", "b"]);
        assert_eq!(titles(&[row(1, "a"), row(1, "b"), row(3, "c"), row(3, "d"), row(3, "e")]), ["c", "d", "e"]);
    }

    #[test]
    fn dpo_values_become_the_movie_texts_through_the_language() {
        let language = |id: &str| match id {
            "ID_COMMON_NUMBER" => "{0:d}".to_string(),
            other => other.to_string(),
        };
        let position = DpoSlot { value: Some(DpoValue { format: 0, numerator: 3.0, denominator: 5.0 }), ..Default::default() };
        assert_eq!(dpo_texts(&position, language), ("3".to_string(), "5".to_string()));
        let killed = DpoSlot { value: Some(DpoValue { format: 2, numerator: 0.0, denominator: 65.0 }), ..Default::default() };
        assert_eq!(dpo_texts(&killed, language), (String::new(), "01:05.00".to_string()), "retail writes a zero time as nothing");
        let written = DpoSlot { numerator: "120".into(), denominator: "1000".into(), ..Default::default() };
        assert_eq!(dpo_texts(&written, language), ("120".to_string(), "1000".to_string()), "own the spot writes its texts");
    }

    #[test]
    fn showing_and_hiding_tracks_each_component() {
        let mut s = ChallengeHudState::default();
        s.show(Component::Dpo, true);
        s.show(Component::Dpo, true);
        s.show(Component::Timer, true);
        assert_eq!(s.shown, [Component::Dpo, Component::Timer]);
        s.show(Component::Dpo, false);
        assert!(!s.is_shown(Component::Dpo) && s.is_shown(Component::Timer));
    }

    #[test]
    fn each_component_reads_only_its_own_element() {
        let mut a = ChallengeHudState::default();
        let mut b = a.clone();
        b.timer_text = "0:09".into();
        let matches = |s: &ChallengeHudState, of: &ChallengeHudState, c: Component| Read::of(c, s).matches(c, of);
        assert!(!matches(&a, &b, Component::Timer));
        assert!(matches(&a, &b, Component::Dpo));
        a.dpo[0].numerator = "120".into();
        assert!(!matches(&a, &b, Component::Dpo));
        // The banners read nothing; an unchanged state matches without copying.
        assert!(matches(&a, &b, Component::OwnedIt) && Read::of(Component::Timer, &b).matches(Component::Timer, &b));
    }

    /// The installed movies (SKATE3_ASSET_ROOT=<install>/assets, or the hud export folder in SKATE_SCORING_HUD_ROOT)
    /// load, show, refresh and hide without a binding they do not answer.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_retail_movies_run_through_a_run() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let mut state = ChallengeHudState::default();
        for component in Component::ALL {
            let json: serde_json::Value =
                serde_json::from_slice(&std::fs::read(root.join("runtime").join(component.file())).unwrap()).unwrap();
            let mut hud = Runtime::load(component, &json, &["challenge_ots".to_owned(), "killedit_intro".to_owned()]).unwrap();
            state.show(component, true);
            state.timer_text = "0:10".into();
            state.dpo[0] = DpoSlot { numerator: "0".into(), denominator: "1000".into(), title: "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT".into(), highlight: 1, ..Default::default() };
            state.objectives = vec![ObjectiveRow { state: 3, kind: 0, title: "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT".into(), value: String::new(), title_arg: None, retired: false }];
            hud.sync(&state).unwrap();
            for _ in 0..30 {
                hud.update().unwrap();
            }
            state.timer_text = "0:09".into();
            state.dpo[0].numerator = "450".into();
            hud.sync(&state).unwrap();
            for _ in 0..30 {
                hud.update().unwrap();
            }
            let texts: Vec<String> = hud.vm.objects.iter().filter_map(|o| match o.fields.get("text") {
                Some(Value::Text(t)) if !t.is_empty() => Some(t.clone()),
                _ => None,
            }).collect();
            eprintln!("CHALLENGE_HUD {component:?} texts {texts:?} sounds {:?}", hud.bindings.sounds);
            match component {
                Component::Timer => assert!(texts.iter().any(|t| t.contains("0:09")), "{texts:?}"),
                Component::Dpo => assert!(texts.iter().any(|t| t.contains("450")), "{texts:?}"),
                _ => {}
            }
            state.show(component, false);
            hud.sync(&state).unwrap();
            for _ in 0..30 {
                hud.update().unwrap();
            }
            assert!(!hud.shown());
        }
    }

    /// leaderboardhud in the 1-Up layout (1): the letters drawn from each row's int, the title as the header.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_one_up_leaderboard_shows_letters_and_the_title() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Leaderboard.file())).unwrap()).unwrap();
        let mut hud = Runtime::load(Component::Leaderboard, &json, &[]).unwrap();
        let mut state = ChallengeHudState::default();
        let row = |id: u32, rank: i32, letters: f32, name: &str, highlight: bool| LeaderboardRow {
            id, rank, score: letters, score_text: (letters as i32).to_string(), name: name.into(), highlight };
        state.leaderboard = LeaderboardHud { layout: 1, title: "#One Up Test".into(), variant: LEADERBOARD_NO_VARIANT.into(), rows: vec![
            row(0, 1, 0.0, "#Player", true), row(1, 2, 2.0, "#Chris Cole", false)], teams: None };
        state.show(Component::Leaderboard, true);
        hud.sync(&state).unwrap();
        for _ in 0..30 {
            hud.update().unwrap();
        }
        let texts: Vec<String> = hud.vm.objects.iter().filter_map(|o| match o.fields.get("text") {
            Some(Value::Text(t)) if !t.is_empty() => Some(t.clone()),
            _ => None,
        }).collect();
        eprintln!("ONEUP texts {texts:?}");
        assert!(texts.iter().any(|t| t.contains("One Up Test")), "the header: {texts:?}");
        assert!(texts.iter().any(|t| t.contains("Chris Cole")), "{texts:?}");
    }

    /// leaderboardhud with three race rows: shown, set up and refreshed without an unanswered binding, the ranks, names
    /// and times in its text fields.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_leaderboard_shows_ranks_names_and_times() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Leaderboard.file())).unwrap()).unwrap();
        let mut hud = Runtime::load(Component::Leaderboard, &json, &[]).unwrap();
        let mut state = ChallengeHudState::default();
        let row = |id: u32, rank: i32, score: f32, name: &str, highlight: bool| LeaderboardRow {
            id, rank, score, score_text: skate_core::challenges::dpo::time_text(score), name: name.into(), highlight };
        state.leaderboard = LeaderboardHud { layout: LEADERBOARD_RANK_NAME_TIME, title: String::new(), variant: LEADERBOARD_NO_VARIANT.into(), rows: vec![
            row(0, 2, 1.5, "#Player", true), row(1, 1, 0.0, "ID_COMMON_DANNY_WAY", false), row(2, 3, 4.25, "ID_COMMON_MIKE_CARROLL", false)], teams: None };
        state.show(Component::Leaderboard, true);
        hud.sync(&state).unwrap();
        for _ in 0..30 {
            hud.update().unwrap();
        }
        state.leaderboard.rows[0].score = 2.0;
        state.leaderboard.rows[0].score_text = "0:02.00".into();
        hud.sync(&state).unwrap();
        for _ in 0..10 {
            hud.update().unwrap();
        }
        let texts: Vec<String> = hud.vm.objects.iter().filter_map(|o| match o.fields.get("text") {
            Some(Value::Text(t)) if !t.is_empty() => Some(t.clone()),
            _ => None,
        }).collect();
        eprintln!("LEADERBOARD texts {texts:?}");
        let height = hud.shared_global("LeaderboardHUD_Height");
        eprintln!("LEADERBOARD height {height:?}");
        assert!(height.as_ref().is_some_and(|h| h.number() > 0.0), "the DPO moves up by this: {height:?}");
        assert!(!texts.iter().any(|t| t == "0" || t == LEADERBOARD_NO_VARIANT), "no variant line: {texts:?}");
        for want in ["Player", "0:02.00", "04.25"] {
            assert!(texts.iter().any(|t| t.contains(want)), "{want} in {texts:?}");
        }
        assert!(texts.iter().any(|t| t.contains('2')), "a rank in {texts:?}");
        state.show(Component::Leaderboard, false);
        hud.sync(&state).unwrap();
        assert!(!hud.shown());
    }

    /// A team contest: each team's rows in its own block with the team's name and score, the player's team first; and the
    /// banner that names the player's team, up then gone, without an unanswered binding.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn a_team_contest_shows_both_teams_and_the_player_s_banner() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let read = |c: Component| -> serde_json::Value { serde_json::from_slice(&std::fs::read(root.join("runtime").join(c.file())).unwrap()).unwrap() };
        // The texts a component draws now (the visible clips' text fields, by their draws' font quads).
        let texts = |hud: &Runtime| -> Vec<String> { hud.vm.objects.iter().filter_map(|o| match o.fields.get("text") {
            Some(Value::Text(t)) if !t.is_empty() => Some(t.clone()),
            _ => None,
        }).collect() };
        let mut hud = Runtime::load(Component::Leaderboard, &read(Component::Leaderboard), &[]).unwrap();
        let mut state = ChallengeHudState::default();
        let row = |id: u32, rank: i32, score: f32, name: &str| LeaderboardRow { id, rank, score, score_text: format!("{score:.0}"), name: name.into(), highlight: id == 0 };
        state.leaderboard = LeaderboardHud { layout: LEADERBOARD_RANK_NAME_SCORE, title: String::new(), variant: LEADERBOARD_NO_VARIANT.into(),
            rows: vec![row(0, 2, 500.0, "#Player"), row(1, 4, 0.0, "#Ann"), row(2, 1, 900.0, "#Puig"), row(3, 3, 100.0, "#Cole")],
            teams: Some(TeamBoard { names: ["#New Team".into(), "ID_TEAMNAME_CLICHE".into()], ranks: [2, 1], scores: [500.0, 1000.0], highlight: [false; 2], top: vec![0, 1] }) };
        state.show(Component::Leaderboard, true);
        hud.sync(&state).unwrap();
        for _ in 0..30 {
            hud.update().unwrap();
        }
        let shown = texts(&hud);
        eprintln!("TEAM leaderboard {shown:?}");
        for want in ["New Team", "Clich", "Player", "Ann", "Puig", "Cole", "500", "1,000"] {
            assert!(shown.iter().any(|t| t.contains(want)), "{want} in {shown:?}");
        }
        let order: Vec<usize> = ["Player", "Ann", "Puig", "Cole"].iter().map(|n| shown.iter().position(|t| t.contains(n)).unwrap()).collect();
        assert!(order[0] < order[1] && order[1] < order[2] && order[2] < order[3], "the player's team, then the other: {shown:?}");

        let json = read(Component::Central);
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
        assert!(libraries.failures.is_empty(), "{:?}", libraries.failures);
        let mut hud = Runtime::load_linked(Component::Central, &json, &[], &libraries).unwrap();
        let mut shapes: crate::fe::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        shapes.extend(libraries.imported_shapes(&hud.bindings.movie));
        let visible = |hud: &Runtime| crate::fe::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap().iter().filter(|d| d.multiply[3] > 0.05).count();
        let mut run = |hud: &mut Runtime, state: &ChallengeHudState| {
            hud.sync(state).unwrap();
            for _ in 0..90 {
                hud.update().unwrap();
            }
            visible(hud)
        };
        let mut state = ChallengeHudState::default();
        assert_eq!(run(&mut hud, &state), 0, "nothing at first");
        for (team, name, want) in [(Some(0), "#New Team", "You are on New Team"), (Some(1), "ID_GVR_TEAM_GOOFY", "You are on Goofy"), (None, "", "")] {
            let text = if team.is_some() { "ID_CHALLENGE_CENTRAL_MESSAGE_TEAMINDICATION" } else { "ID_CONTEST_WRONG_TYPE" };
            let message = CentralHud { text: text.into(), arg: team.map(|_| name.into()), team, up: true, serial: state.central.serial + state.lower.serial + 1 };
            *(if team.is_some() { &mut state.central } else { &mut state.lower }) = message.clone();
            state.show(Component::Central, true);
            let up = run(&mut hud, &state);
            let text = hud.bindings.central_text(&message);
            eprintln!("CENTRAL {team:?} {up} draws, text {text:?}");
            assert!(up > 0 && !text.is_empty() && text.contains(want), "{team:?}: {up} draws");
            assert!(texts(&hud).iter().any(|t| t.contains(&text)), "{:?}", texts(&hud));
            (state.central.up, state.lower.up) = (false, false);
            state.show(Component::Central, false);
            assert_eq!(run(&mut hud, &state), 0, "{team:?} gone");
        }
        // Both slots at once, each on its own time; a message with two arguments.
        let message = |text: &str, arg: Option<&str>, serial: u32| CentralHud { text: text.into(), arg: arg.map(Into::into), team: None, up: true, serial };
        state.central = message("ID_CONTEST_CENTRALMESSAGE_RETURNTOCHALLENGEAREA", None, 50);
        state.lower = message("ID_CONTEST_WRONG_TYPE", None, 60);
        state.show(Component::Central, true);
        let both = run(&mut hud, &state);
        state.lower.up = false;
        let one = run(&mut hud, &state);
        assert!(both > one && one > 0, "the lower message goes alone: {both} then {one}");
        let leading = hud.bindings.central_text(&message("ID_CHALLENGE_CENTRAL_MESSAGE_1UP_ISLEADING", Some("Danny Way,12345"), 0));
        eprintln!("CENTRAL two arguments {leading:?}");
        assert!(leading.contains("Danny Way") && leading.contains("12") && !leading.contains('{'), "{leading}");
    }

    /// hudtutorial: a gesture tip (-10 then 10) fills the text and the gesture row, a text tip (11) clears the row,
    /// and the hides (13, -20) leave it invisible.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_tutorial_callout_shows_its_text_and_gestures() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Tutorial.file())).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
        assert!(!libraries.is_empty(), "gesture_item / button_item2 from the menu movie set: {:?}", libraries.failures);
        let mut hud = Runtime::load_linked(Component::Tutorial, &json, &[], &libraries).unwrap();
        // The Vita's path (challenge_hud): shared text, the component's own language table left out by the bake.
        let mut shared = crate::fe::apt_text::SharedText::from_json(&json).unwrap();
        let mut stripped = json.clone();
        stripped.as_object_mut().unwrap().remove("language");
        let vita = Runtime::load_shared(Component::Tutorial, &stripped, &[], &mut shared, &libraries).unwrap();
        assert!(!libraries.imported_shapes(&vita.bindings.movie).is_empty(), "imports link on the shared path");
        assert_eq!(libraries.imported_shapes(&vita.bindings.movie).len(), libraries.imported_shapes(&hud.bindings.movie).len());
        assert!(!libraries.imported_shapes(&hud.bindings.movie).is_empty(), "imported shapes for the gesture row");
        let mut all_shapes: crate::fe::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        all_shapes.extend(libraries.imported_shapes(&hud.bindings.movie));
        let mut state = ChallengeHudState::default();
        let get = |hud: &Runtime, path: &[&str]| {
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            at
        };
        let screen = ["hudtutorial", "mScreen"];
        let label = ["hudtutorial", "mScreen", "mContainer", "mTextAnim", "mText", "label", "text"];
        let gesture = ["hudtutorial", "mScreen", "mContainer", "mGesturesAnim", "mGestures", "mcGestureItem0", "_visible"];
        let send = |hud: &mut Runtime, state: &mut ChallengeHudState, text: &str, gestures: Vec<[String; 3]>, states: &[i32]| {
            state.callout.text = text.into();
            state.callout.gestures = gestures;
            state.callout.regular = true;
            // The object SetState writes: the registered controller's mScreen (not a path through _global).
            // hudtutorial's code reads the class static `hudtutorial.mScreen` (constant 1 = hudtutorial).
            let vis = |hud: &Runtime| format!("{:?} units {}", get(hud, &["hudtutorial", "mScreen", "_visible"]),
                crate::fe::apt_scene::draw(&hud.bindings.movie, &hud.vm, &all_shapes).map(|d| d.len()).unwrap_or(0));
            eprintln!("CALLOUT trace before {states:?}: mScreen visible {:?}", vis(hud));
            // One state per sync, to see which one changes the panel's visibility.
            for &one in states {
                state.callout.states = vec![one];
                state.callout.sent += 1;
                hud.sync(state).unwrap();
                eprintln!("CALLOUT trace after state {one}: mScreen visible {:?}", vis(hud));
            }
            let mut last = vis(hud);
            for n in 0..30 {
                hud.update().unwrap();
                let now = vis(hud);
                if now != last {
                    eprintln!("CALLOUT trace update {n}: mScreen visible {last:?} -> {now:?}");
                    last = now;
                }
            }
        };
        let kickflip = vec![["ollie_kickflip".to_string(), String::new(), String::new()]];
        // A text tip first on its own movie, for comparison (it draws in game).
        let mut text_hud = Runtime::load_linked(Component::Tutorial, &json, &[], &libraries).unwrap();
        send(&mut text_hud, &mut ChallengeHudState::default(), "#3 pushes", Vec::new(), &[-10, 12]);
        send(&mut hud, &mut state, "#Do a kickflip", kickflip, &[-10, 10]);
        eprintln!("CALLOUT gestures: label {:?} gesture0 visible {:?} shown {}", get(&hud, &label), get(&hud, &gesture), hud.shown());
        assert!(hud.shown());
        assert_eq!(get(&hud, &label).text(), "Do a kickflip");
        assert_eq!(get(&hud, &gesture), Value::Bool(true), "the kickflip gesture item shows");
        // It draws from the menu set's gesture_item textures (paths re-rooted at the HUD folder, files present).
        let mut shapes: crate::fe::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        shapes.extend(libraries.imported_shapes(&hud.bindings.movie));
        let drawn: Vec<String> = crate::fe::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap().into_iter().map(|d| d.texture).collect();
        let gestures: Vec<&String> = drawn.iter().filter(|t| t.contains("gesture_item")).collect();
        eprintln!("CALLOUT drawn {} units, gesture textures {gestures:?}", drawn.len());
        // Layout after the gesture state (the in-game gesture tip drew nothing: doc 42 "Tutorial callout").
        let base = ["hudtutorial", "mScreen"];
        for clip in [&[][..], &["mContainer"][..], &["mContainer", "mPanelAnim"][..], &["mContainer", "mPanelAnim", "mPanel"][..],
            &["mContainer", "mTextAnim"][..], &["mContainer", "mTextAnim", "mText"][..], &["mContainer", "mGesturesAnim"][..],
            &["mContainer", "mGesturesAnim", "mGestures"][..], &["mContainer", "mGesturesAnim", "mGestures", "mcGestureItem0"][..]] {
            let path: Vec<&str> = base.iter().chain(clip.iter()).copied().collect();
            let props: Vec<String> = ["_x", "_y", "_width", "_height", "_xscale", "_yscale", "_alpha", "_visible", "_currentframe"].iter()
                .map(|k| { let mut p = path.clone(); p.push(k); format!("{k}={:?}", get(&hud, &p)) }).collect();
            eprintln!("CALLOUT layout {}: {}", clip.join("."), props.join(" "));
        }
        assert!(!gestures.is_empty() && gestures.iter().all(|t| root.join(t.as_str()).is_file()), "gesture textures draw and exist");
        // A hint from the language table with inline buttons: each gets a `prompt/` slot (the host draws the icon).
        send(&mut hud, &mut state, "ID_CHALLENGE_TUT_SCHOOL_HINT_01_SWITCH", Vec::new(), &[11]);
        for _ in 0..30 {
            hud.update().unwrap();
        }
        let slots: Vec<String> = crate::fe::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap().into_iter()
            .map(|d| d.texture).filter(|t| t.starts_with("prompt/")).collect();
        eprintln!("CALLOUT hint: label {:?} slots {slots:?}", get(&hud, &label));
        assert_eq!(slots, ["prompt/X_hud", "prompt/A_hud"]);
        send(&mut hud, &mut state, "#Turn", Vec::new(), &[11]);
        eprintln!("CALLOUT text: label {:?} gesture0 visible {:?}", get(&hud, &label), get(&hud, &gesture));
        assert_eq!(get(&hud, &label).text(), "Turn");
        send(&mut hud, &mut state, "#", Vec::new(), &[13, -20]);
        eprintln!("CALLOUT hidden: screen visible {:?}", get(&hud, &[screen[0], screen[1], "_visible"]));
        assert!(!hud.shown());
    }

    /// The Thrasher popup: the total, a panel per scoring part and a bonus row per kind of hit, each hit told once.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_thrasher_popup_adds_up_the_bail() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Thrasher.file())).unwrap()).unwrap();
        let mut hud = Runtime::load(Component::Thrasher, &json, &[]).unwrap();
        let mut state = ChallengeHudState::default();
        let mut bail = skate_core::career_stats::HomPopup { total: 12345, speed: 10.0, speed_score: 1500, drop_metres: 4.2, drop_score: 700,
            air_seconds: 1.25, air_score: 900, bail_seconds: 3.5, bail_score: 300, rotation_score: 250, tweak_score: 100,
            peds: vec![1000], vehicles: vec![], objects: vec![500] };
        state.hom = Some(bail.clone());
        state.show(Component::Thrasher, true);
        let run = |hud: &mut Runtime, state: &ChallengeHudState| {
            hud.sync(state).unwrap();
            for _ in 0..40 {
                hud.update().unwrap();
            }
            hud.vm.objects.iter().filter_map(|o| match o.fields.get("text") {
                Some(Value::Text(t)) if !t.is_empty() && t != "#" => Some(t.clone()),
                _ => None,
            }).collect::<Vec<_>>()
        };
        let texts = run(&mut hud, &state);
        println!("{texts:?}");
        for wanted in ["12", "36.0", "4.2", "1.25", "3.50", "500"] {
            assert!(texts.iter().any(|t| t.contains(wanted)), "{wanted} missing from {texts:?}");
        }
        bail.objects.push(1500);
        bail.total = 13845;
        state.hom = Some(bail);
        let texts = run(&mut hud, &state);
        println!("{texts:?}");
        assert!(texts.iter().any(|t| t.contains("x2")) && texts.iter().any(|t| t.contains("2") && t.contains("000")), "two props, 2000: {texts:?}");
        state.show(Component::Thrasher, false);
        run(&mut hud, &state);
        assert_eq!(hud.bindings.sent, Default::default());
    }

    /// hudcountdown: each new value shows its number frame ("#3" frame 0, "#2" 10, "#1" 20; GO on the language label)
    /// with its count sound.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_countdown_shows_each_number_frame() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Countdown.file())).unwrap()).unwrap();
        let sounds: Vec<String> = ["3", "2", "1", "go"].iter().map(|n| format!("challenge_count_{n}")).collect();
        let mut hud = Runtime::load(Component::Countdown, &json, &sounds).unwrap();
        let mut state = ChallengeHudState::default();
        state.show(Component::Countdown, true);
        let (mut frames, mut textures) = (Vec::new(), Vec::new());
        for n in [3, 2, 1, 0] {
            state.countdown = n;
            hud.sync(&state).unwrap();
            for _ in 0..6 {
                hud.update().unwrap();
            }
            let path = ["hudcountdown", "mScreen", "mcCountdownText", "mcNumber"];
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            let frame = match at {
                Value::Object(o) => hud.bindings.movie.instances.get(&o).map(|i| i.frame),
                _ => None,
            };
            eprintln!("COUNTDOWN {n}: mcNumber frame {frame:?} sounds {:?}", hud.bindings.sounds);
            // The drawn picture: one texture per number (the install's json and texture files must agree).
            let shapes: crate::fe::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
            let drawn: Vec<String> = crate::fe::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap()
                .into_iter().filter(|d| !d.texture.is_empty()).map(|d| d.texture).collect();
            eprintln!("  DRAW {drawn:?}");
            textures.push(drawn);
            frames.push(frame);
        }
        assert_eq!(&frames[..3], &[Some(0), Some(10), Some(20)], "#3 / #2 / #1 frames");
        assert!(frames[3].is_some_and(|f| f >= 30), "GO on a language frame: {frames:?}");
        for (i, a) in textures.iter().enumerate() {
            assert!(!a.is_empty(), "value {i} draws nothing");
            assert!(textures[i + 1..].iter().all(|b| b != a), "3, 2, 1 and GO draw different pictures: {textures:?}");
        }
    }

    /// Follow the leader's meter: the retail movie shows `DistanceMeter_GetData`'s text, white until flag 0.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_distance_meter_shows_the_distance_and_turns_red() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::DistanceMeter.file())).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
        let mut hud = Runtime::load_linked(Component::DistanceMeter, &json, &[], &libraries).unwrap();
        let get = |hud: &Runtime, path: &[&str]| {
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            at
        };
        let label = ["huddistance", "mScreen", "mcTextTimer", "mcTimer", "labelText"];
        let mut state = ChallengeHudState::default();
        state.show(Component::DistanceMeter, true);
        state.distance = DistanceHud { metres: 12.34, imperial: false, flag: 1 };
        hud.sync(&state).unwrap();
        for _ in 0..60 {
            hud.update().unwrap();
        }
        let text = |hud: &Runtime| match get(hud, &label) {
            Value::Object(o) => (hud.vm.get(o, "text").text(), hud.vm.get(o, "textColor")),
            other => (format!("{other:?}"), Value::Undefined),
        };
        let (white_text, white) = text(&hud);
        assert_eq!(white_text, "12.3 m");
        state.distance = DistanceHud { metres: 70.0, imperial: true, flag: 0 };
        hud.sync(&state).unwrap();
        hud.update().unwrap();
        let (red_text, red) = text(&hud);
        assert_eq!(red_text, "210.0 ft");
        assert_ne!(format!("{white:?}"), format!("{red:?}"), "the color changes with the flag");
        state.show(Component::DistanceMeter, false);
        hud.sync(&state).unwrap();
        assert!(!hud.shown());
    }

    /// Ask 600: the round timer after its show intro, at 33 s left (not low time): composed alpha of what draws.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_timer_is_opaque_after_its_intro() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Timer.file())).unwrap()).unwrap();
        let shapes: crate::fe::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        let mut hud = Runtime::load(Component::Timer, &json, &[]).unwrap();
        let get = |hud: &Runtime, path: &[&str]| {
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            at
        };
        let mut state = ChallengeHudState::default();
        state.show(Component::Timer, true);
        (state.timer_text, state.timer_flag) = ("33".into(), 1);
        hud.sync(&state).unwrap();
        for frame in 0..90 {
            hud.update().unwrap();
            if frame % 10 == 9 {
                state.timer_text = format!("{}", 32 - frame / 60);
                hud.sync(&state).unwrap();
                let alphas: Vec<f32> = crate::fe::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap().iter().map(|d| d.multiply[3]).collect();
                let props: Vec<String> = [&["hudtimer", "mScreen", "_currentframe"][..], &["hudtimer", "mScreen", "mcTextTimer", "_currentframe"][..],
                    &["hudtimer", "mScreen", "mcTextTimer", "_alpha"][..], &["hudtimer", "mScreen", "mcTextTimer", "mcTimer", "_currentframe"][..]]
                    .iter().map(|p| format!("{}={:?}", p.last().unwrap(), get(&hud, p))).collect();
                eprintln!("TIMER frame {frame}: draws alpha {alphas:?} {}", props.join(" "));
            }
        }
        let draws = crate::fe::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap();
        for d in &draws {
            eprintln!("TIMER draw {} multiply {:?} add {:?} vertices {}", d.texture, d.multiply, d.add, d.vertices.len());
        }
        assert!(!draws.is_empty() && draws.iter().all(|d| d.multiply[3] > 0.99), "opaque after the intro");
        // Retail 825D6B68: the Futura Shadow pass in black, then futuraheavy in the text color over it.
        assert!(draws.iter().any(|d| d.texture.contains("futurashadow") && d.multiply[..3].iter().all(|c| *c < 0.01)), "black shadow pass");
        assert!(draws.iter().any(|d| d.texture.contains("futuraheavy") && d.multiply[0] > 0.9), "futuraheavy in the text colour");
    }

    /// Components built with one shared text (the language table once, fonts merged: `Runtime::load_shared`) draw exactly
    /// what each built with its own copy draws.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn shared_text_gives_the_same_draws() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let read = |c: Component| -> serde_json::Value { serde_json::from_slice(&std::fs::read(root.join("runtime").join(c.file())).unwrap()).unwrap() };
        let mut shared = crate::fe::apt_text::SharedText::from_json(&read(Component::Timer)).unwrap();
        let mut state = ChallengeHudState::default();
        state.timer_text = "1:23.45".into();
        state.timer_flag = 1;
        state.countdown = 3;
        state.dpo[0] = DpoSlot { numerator: "0".into(), denominator: "1000".into(), title: "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT".into(), ..Default::default() };
        state.leaderboard.rows = vec![LeaderboardRow { id: 0, rank: 1, score: 1.0, score_text: "0:10.00".into(), name: "#Player".into(), highlight: true }];
        state.leaderboard.layout = LEADERBOARD_RANK_NAME_TIME;
        state.distance = DistanceHud { metres: 12.0, imperial: false, flag: 1 };
        (state.central.text, state.central.up) = ("#Hello".into(), true);
        state.objectives = vec![ObjectiveRow { state: 3, kind: 0, title: "#Do it".into(), value: String::new(), title_arg: None, retired: false }];
        for component in Component::ALL.into_iter().filter(|c| *c != Component::Tutorial) {
            let json = read(component);
            let shapes: crate::fe::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
            let mut own = Runtime::load(component, &json, &[]).unwrap();
            let mut shared_rt = Runtime::load_shared(component, &json, &[], &mut shared, &Default::default()).unwrap();
            state.show(component, true);
            for rt in [&mut own, &mut shared_rt] {
                rt.sync(&state).unwrap();
                for _ in 0..40 {
                    rt.update().unwrap();
                }
            }
            let a = crate::fe::apt_scene::draw(&own.bindings.movie, &own.vm, &shapes).unwrap();
            let b = crate::fe::apt_scene::draw(&shared_rt.bindings.movie, &shared_rt.vm, &shapes).unwrap();
            assert!(!a.is_empty(), "{component:?} draws");
            assert_eq!(a.len(), b.len(), "{component:?}");
            for (x, y) in a.iter().zip(&b) {
                assert_eq!((&x.texture, x.vertices.len(), x.multiply, x.add), (&y.texture, y.vertices.len(), y.multiply, y.add), "{component:?}");
                assert!(x.vertices.iter().zip(&y.vertices).all(|(p, q)| p.position == q.position && p.uv == q.uv), "{component:?}");
            }
        }
    }
}
