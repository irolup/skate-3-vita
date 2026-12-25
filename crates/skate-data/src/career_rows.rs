//! skate_vita (Phase 5 C3): one challenge's row as the Vita reads it (`career/ch/<id>.bin`), built on the desktop from
//! setup's `challenges.json` row. The fields are the ones PR #68's hosts read (upstream `challenges.rs`,
//! `tutorial_run.rs`, `race_host.rs`, `contest_host.rs`, `ftl_host.rs`, `challenge_objectives.rs` at `06f27a5c`), as
//! plain types encoded with `postcard`: no JSON on the device, and no `serde(flatten)` / `serde(untagged)` (a
//! non-self-describing format cannot read them; the builders here read setup's shapes instead).
//!
//! Two changes from upstream's rows, both for memory: a volume is a packed box ([`Volume`]: ids parsed, no full
//! name, stream or arena strings), and an objective's conditions are compiled programs
//! (`skate_core::challenges::predicate::Program`) with one name table per challenge ([`ChallengeFile::names`]), where
//! upstream keeps the JSON trees (2.5 MB for `tut_sksc_07`) and compiles them when the challenge starts.
use crate::objective_program::{program, Names};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use skate_core::challenges::predicate::{ArithOp, CmpOp, Expr, Program, Stmt, Value};

/// 2: the tutorial rows carry their TeleportLocalPlayer locators (Phase 5 pin 91e1d53e). 3: the follow the leader rows
/// carry their objective volumes and central message texts (C10). 4: the tutorial rows carry their hull's volumes (C11). 5: the objectives carry their HUD target (C11).
/// 6: the objectives carry their "completes the list" flag (C11). 7: the objectives carry their markers (C11). 8: films, photos, Hall of Meat, 1-Ups (CF). 9: every family's objectives carry markers (CM1). 10: and the challenge its own (CM2). 11: own the lot activities (CL). 12: the accumulation's target score and every family's counters (targets).
/// 13: a film's park layout (the career start chain's StartPark films, CS). 14: and its hull's movable objects (CS). 15: a tutorial's park layout (the park lessons, CS).
/// 21: the contests' and races' team setup and team intro scene. 22: the win scenes stand on the ground. 23: the contests'
/// announcer lines, out of bounds text and path end volumes. 24: every family's mission hull objects ([`HullObjects`]).
pub const VERSION: u32 = 24;

/// A trigger volume: an oriented box (retail's narrow phase), its retail bounds and ids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub name: String,
    /// The volume's id (16 hex digits in the export).
    pub id: u64,
    /// Retail instance id and link GUID (0 when absent).
    pub instance: u64,
    pub link: u64,
    /// 0 challenge, 1 stairs, 2 camera.
    pub group: u8,
    pub center: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub half_extents: [f32; 3],
    pub fatness: f32,
    /// Retail bounds (min, max), when the export has them.
    pub aabb: Option<[[f32; 3]; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub locator: String,
    pub matrix: [[f32; 4]; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EventRow {
    pub kind: String,
    pub args: [Option<String>; 2],
    pub mask: u32,
}

/// A presentation list: the events, or only their count (upstream's untagged `EventList`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventList {
    Count(u32),
    Events(Vec<EventRow>),
}

impl EventList {
    pub fn len(&self) -> usize {
        match self {
            Self::Count(n) => *n as usize,
            Self::Events(e) => e.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The events for the presentation manager (none from a count-only export).
    pub fn events(&self) -> Vec<skate_core::presentation::Event> {
        match self {
            Self::Count(_) => Vec::new(),
            Self::Events(e) => e.iter().map(|r| skate_core::presentation::Event { kind: r.kind.clone(), args: r.args.clone(), mask: r.mask }).collect(),
        }
    }
}

impl Default for EventList {
    fn default() -> Self {
        EventList::Count(0)
    }
}

/// A failure or hint row: its condition (None: the row never fires) and presentation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SideRow {
    pub key: String,
    #[serde(with = "program_opt")]
    pub condition: Option<Program>,
    pub presentation: EventList,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InlineFailure {
    #[serde(with = "program_opt")]
    pub condition: Option<Program>,
    pub text: Option<String>,
}

/// One objective row (upstream `ObjectiveData`) with its programs compiled against [`ChallengeFile::names`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Objective {
    pub key: String,
    #[serde(with = "program_one")]
    pub condition: Program,
    #[serde(with = "program_opt")]
    pub points_valid: Option<Program>,
    pub triggers: Vec<bool>,
    pub activation: u32,
    pub failures: Vec<SideRow>,
    pub failures_inline: Vec<InlineFailure>,
    pub failure_first: bool,
    pub hints: Vec<SideRow>,
    /// The objective's HUD / poster title (tObjectiveDefinition words 3 / 4: a text id and its argument, b947) and
    /// DisplayInHUD (upstream 91e1d53e export).
    pub title_id: Option<String>,
    pub title_arg: Option<String>,
    pub display_in_hud: bool,
    /// The definition's HUD target (Hash_2B245EC6D20A64AA, tools/tutorial_volumes.py): above 1 the HUD row is an "n/d"
    /// counter (82C726E8 sets the row type 0 for it, else the checkbox type 1); 0 when unknown.
    pub target: u16,
    /// The definition's Hash_BC7D59ECBB20868D (tools/tutorial_volumes.py): completing it completes the whole list
    /// (82C6E4B0), as the tutorials' finish lines do.
    pub completes_all: bool,
    /// The group's points objective (`global_points_objective`): outside the flow window, activated after the rows.
    pub master: bool,
    /// The blue ribbons shown while the objective is armed or active (Hash_7AE8FEF77A54BB91, tools/tutorial_volumes.py).
    pub markers: Vec<Marker>,
    /// Its tHighlightDefinition (the window kept when it completes and the NIS scene that shows it; photos and films).
    pub highlight: Option<HighlightRow>,
}

/// An objective's `tHighlightDefinition` (skate-core `highlights::HighlightDefinition`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HighlightRow {
    pub pre: f32,
    pub post: f32,
    /// The objective's AllowAutoHighlightTiming (`auto_highlight_timing`): the graph passes its own window and the
    /// sequence's start (photo_skate2 / objectives_shared objectivecomplete).
    pub auto_timing: bool,
    pub owned: SceneRow,
    pub killed: SceneRow,
}

/// One half of a highlight definition: the NIS scene and, when located, its place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneRow {
    pub scene: String,
    pub located: bool,
    pub position: [f32; 3],
    pub direction: [f32; 3],
}

impl HighlightRow {
    pub fn definition(&self) -> skate_core::challenges::highlights::HighlightDefinition {
        let scene = |s: &SceneRow| skate_core::challenges::highlights::SceneDef { scene: s.scene.clone(), located: s.located, position: s.position, direction: s.direction };
        skate_core::challenges::highlights::HighlightDefinition { pre: self.pre, post: self.post, owned: scene(&self.owned), killed: scene(&self.killed) }
    }

    fn from_json(v: &Json) -> Option<Self> {
        let scene = |s: &Json| -> Option<SceneRow> {
            let v3 = |k: &str| -> [f32; 3] {
                let a: Vec<f32> = s[k].as_array().into_iter().flatten().filter_map(Json::as_f64).map(|x| x as f32).collect();
                [a.first().copied().unwrap_or(0.0), a.get(1).copied().unwrap_or(0.0), a.get(2).copied().unwrap_or(0.0)]
            };
            Some(SceneRow { scene: s["scene"].as_str()?.to_owned(), located: s["located"].as_bool().unwrap_or(false), position: v3("position"), direction: v3("direction") })
        };
        Some(Self { pre: v["pre"].as_f64()? as f32, post: v["post"].as_f64()? as f32, auto_timing: false, owned: scene(&v["owned"])?, killed: scene(&v["killed"]).unwrap_or_default() })
    }
}

/// A photo row's page: its layout kind (MagazinePromo's state: 0..2 single page, 3 two pages, 5 billboard; None: no page),
/// its career slot (0: not saved) and the effect layers that compose the taken photo (skate-core `photo_effects`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PhotoPage {
    pub layout: Option<String>,
    pub kind: Option<u8>,
    pub slot: u32,
    pub layers: Vec<PhotoLayer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PhotoLayer {
    pub op: String,
    pub font: u32,
    pub align: u32,
    pub rect: [f32; 4],
    pub color: [f32; 4],
    pub texture: String,
    pub value: f32,
}

impl PhotoLayer {
    pub fn layer(&self) -> skate_core::challenges::photo_effects::Layer {
        skate_core::challenges::photo_effects::Layer { op: self.op.clone(), font: self.font, align: self.align, rect: self.rect, color: self.color,
            texture: self.texture.clone(), value: self.value }
    }
}

impl PhotoPage {
    fn from_json(v: &Json) -> Option<Self> {
        let slot = v["photo_slot"].as_u64()? as u32;
        let four = |x: &Json| -> [f32; 4] {
            let a: Vec<f32> = x.as_array().into_iter().flatten().filter_map(Json::as_f64).map(|f| f as f32).collect();
            std::array::from_fn(|i| a.get(i).copied().unwrap_or(0.0))
        };
        let layers = v["photo_effects"].as_array().into_iter().flatten().map(|l| PhotoLayer {
            op: l["op"].as_str().unwrap_or_default().to_owned(), font: l["font"].as_u64().unwrap_or(0) as u32, align: l["align"].as_u64().unwrap_or(0) as u32,
            rect: four(&l["rect"]), color: four(&l["color"]), texture: l["texture"].as_str().unwrap_or_default().to_owned(), value: l["value"].as_f64().unwrap_or(0.0) as f32,
        }).collect();
        Some(Self { layout: v["photo_layout"].as_str().map(str::to_owned), kind: v["photo_layout_kind"].as_u64().map(|k| k as u8), slot, layers })
    }
}

/// One objective marker: the ribbon row ([`Marker::hull`]'s authored shape, or a `ribbon_indicator` row), its colour
/// row (None: the default) and its frame (rows right, up, forward, position).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub key: String,
    pub colour: Option<String>,
    pub matrix: [[f32; 4]; 4],
}

impl Marker {
    /// The ribbon row name of a tutorial hull's own shape, as `vita-bake ui` writes it: "hull:<tutorial>:<spline id>".
    pub fn hull(tutorial: &str, spline: &str) -> String {
        format!("hull:{tutorial}:{spline}")
    }

    /// From the tool's entry (`{"spline"}` or `{"indicator", "colour"}`, both with `matrix`).
    fn from_json(tutorial: &str, v: &Json) -> Option<Self> {
        let key = v["spline"].as_str().map(|s| Self::hull(tutorial, s)).or_else(|| v["indicator"].as_str().map(str::to_owned))?;
        let matrix = serde_json::from_value(v["matrix"].clone()).ok()?;
        Some(Self { key, colour: v["colour"].as_str().map(str::to_owned), matrix })
    }
}

/// An objective set and the API functions its programs call that are not ported (the game refuses the set: an
/// erroring completion would default to true).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveSet {
    pub rows: Vec<Objective>,
    /// The challenge row's ObjectiveFlow (mode, window; 82C60700) and its owned or killed points (the group's
    /// PointRequirement).
    pub flow: [u32; 2],
    pub requirement: i32,
    pub unported: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Competitor {
    pub character: String,
    pub kind: u32,
}

/// A round's or heat's AI line choice (upstream `RoundPathsJson`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RoundPaths {
    Full { names: Vec<String>, all_paths: bool, param: u32 },
    Names(Vec<String>),
}

impl RoundPaths {
    /// The row's paths as the line filter reads them (upstream `RoundPathsJson::paths`).
    pub fn paths(&self) -> skate_core::challenges::path_filter::RoundPaths {
        use skate_core::challenges::path_filter::RoundPaths as P;
        match self {
            Self::Full { names, all_paths, param } => P { names: names.clone(), all_paths: *all_paths, param: *param },
            Self::Names(names) => P { names: names.clone(), all_paths: names.is_empty(), param: 0 },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnTheSpot {
    pub description_arg: i64,
    pub objectives_enabled: bool,
    pub boundary: Volume,
    pub scoring: Volume,
    pub spot: Volume,
    pub start: Start,
    pub location: Start,
    pub owned_points: i32,
    pub killed_points: i32,
    pub out_of_bounds_time: Option<i32>,
    pub owned_display_time: Option<f32>,
    pub killed_display_time: Option<f32>,
    pub return_to_area_message: Option<String>,
    pub owned: Option<ObjectiveSet>,
    pub killed: Option<ObjectiveSet>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tutorial {
    /// skate_vita (CS): the movable objects the lesson's mission script spawns (tut_skpk_02's pylons and barrier).
    pub dmos: Vec<HullDmo>,
    pub start: Start,
    pub location: Start,
    pub spawn_offboard: bool,
    pub persistent: bool,
    pub ignore_initial_reposition: Option<bool>,
    pub intro: EventList,
    pub outro: EventList,
    pub restart: EventList,
    pub objectives: ObjectiveSet,
    /// The TeleportLocalPlayer events' locators by name (setup resolves them in the tutorial's map), sorted by name.
    pub locators: Vec<(String, [[f32; 4]; 4])>,
    /// The volumes of the tutorial's hull its objectives name (gates, hint areas): they are not among the map's trigger
    /// volumes, so the run arms them.
    pub volumes: Vec<Volume>,
    /// The park layout the lesson runs under (the career start chain's skate.Park lessons, CS); None in the Skate School.
    pub park_layout: Option<String>,
}

impl Tutorial {
    /// A TeleportLocalPlayer locator by name.
    pub fn locator(&self, name: &str) -> Option<[[f32; 4]; 4]> {
        self.locators.binary_search_by(|(n, _)| n.as_str().cmp(name)).ok().map(|i| self.locators[i].1)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ribbon {
    pub indicator: String,
    pub colour: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub volume: Volume,
    pub ribbon: Option<Ribbon>,
    pub indicator: i32,
    pub time_bonus: i32,
    pub audio: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub end_time_bonus: i32,
    pub splits: Vec<Volume>,
    pub gates: Vec<Gate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heat {
    pub start: Start,
    pub slots: Vec<[[f32; 4]; 4]>,
    pub time_limit: Option<i32>,
    pub time_limit_warning: Option<i32>,
    pub killed_it_time: Option<f32>,
    pub ai_path_index_override: i32,
    pub legs: Vec<Leg>,
    pub ai_paths: RoundPaths,
}

/// The scene a single player win plays (C.OutroNIS / a heat's NISOutroDefinition), at `position` facing
/// `direction` when `located`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutroScene {
    pub scene: String,
    pub located: bool,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    /// The ground's normal where the scene stands: `position` is on the ground then (the bake's ray, vita-bake
    /// `scene_ground`). None: the bake found no ground, or the scene is not one that stands on it.
    pub up: Option<[f32; 3]>,
}

/// A team contest's or team race's setup (upstream `3a099ce9`, its doc 42 "Team contests").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Teams {
    /// IsGVR, the Goofy vs Regular row: the teams follow the stances.
    pub gvr: bool,
    /// TeamNames, text ids the other team's name is drawn from.
    pub names: Vec<String>,
    /// Each team's logo texture in the menu set (`current_singleplayer` / `current`: the player's career logo).
    pub logos: Vec<String>,
    /// The Goofy vs Regular riders (retail 8256D970 / 8256D4F0): the player's opponents by the player's stance setting; the
    /// other list gives the teammates.
    pub against_regular: Vec<Competitor>,
    pub against_goofy: Vec<Competitor>,
    /// CentralMessageHALIDTeamIndication: the first countdown's "You are on ..." banner (contests).
    pub indication: Option<String>,
    /// C.IntroNIS: the scene both teams stand in before the start.
    pub intro_nis: Option<OutroScene>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Race {
    pub heats: Vec<Heat>,
    pub competitors: Vec<Competitor>,
    /// The first heat's.
    pub outro_nis: Option<OutroScene>,
    pub teams: Option<Teams>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub run_type: i32,
    pub variant: i32,
    pub round_time: i32,
    pub ai_adjustment: f32,
    pub cumulative: bool,
    pub cumulative_min: i32,
    pub solo_runs: i32,
    pub solo_ai_min: i32,
    pub solo_ai_max: i32,
    pub demo_target: Option<i32>,
    pub start: Option<String>,
    pub start_matrix: Option<[[f32; 4]; 4]>,
    pub start_slots: Vec<[[f32; 4]; 4]>,
    pub result_columns: Vec<String>,
    pub ai_paths: RoundPaths,
    pub boundary_volume: Option<Volume>,
    pub spot_volume_shapes: Vec<Volume>,
    /// Where a timed run ends (`PathEndVolume`).
    pub path_end_volume: Option<Volume>,
    pub speech: RoundSpeech,
}

/// A script speech line: who speaks (a voice; 35 and 36 are the announcers) and the line id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechInfo {
    pub character: u32,
    pub line: u32,
}

/// A contest round's announcer lines and their timings (`CurRound.Audio*`; seconds, points).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoundSpeech {
    pub new_leader: Option<SpeechInfo>,
    pub lead_late: Option<SpeechInfo>,
    pub lead_early: Option<SpeechInfo>,
    pub round_start: Option<SpeechInfo>,
    pub round_start_history: Option<SpeechInfo>,
    pub round_end: Option<SpeechInfo>,
    pub round_end_warning: Option<SpeechInfo>,
    pub out_of_bounds_warning: Option<SpeechInfo>,
    pub run_complete: Option<SpeechInfo>,
    pub results: Option<SpeechInfo>,
    pub results_win: Option<SpeechInfo>,
    pub results_lose: Option<SpeechInfo>,
    pub new_leader_points: i32,
    pub new_leader_time: i32,
    pub lead_late_time: i32,
    pub lead_early_time: i32,
    pub round_end_warning_time: Option<i32>,
    pub out_of_bounds_warning_time: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contest {
    pub demo: bool,
    pub competitors: Vec<Competitor>,
    pub music_playlist: Option<String>,
    pub music_type: Option<i64>,
    pub rounds: Vec<Round>,
    pub outro_nis: Option<OutroScene>,
    pub teams: Option<Teams>,
    /// The commentator (voice 35 or 36).
    pub announcer: Option<u32>,
    /// CentralMessageHALIDReturnToChallengeArea.
    pub return_to_area: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FollowTheLeader {
    pub start: Start,
    pub slots: Vec<[[f32; 4]; 4]>,
    pub end_volume: Option<Volume>,
    pub boundary: Option<Volume>,
    pub max_follow_distance: Option<f32>,
    pub countdown_delay: Option<f32>,
    pub allow_player_bail: bool,
    pub allow_objective_failure: bool,
    pub spawn_offboard: bool,
    pub ai_paths: RoundPaths,
    pub competitors: Vec<Competitor>,
    pub owned: ObjectiveSet,
    pub killed: ObjectiveSet,
    /// The volumes the objectives test (IsInVolume / EnteredVolume), from the challenge's hull: they are not among the map's
    /// trigger volumes, so the run arms them.
    pub objective_volumes: Vec<Volume>,
    /// The row's central texts (`C.CentralMessageHALID*` / `ModifiedCentralMessageHALID*`): return_to_area,
    /// challenge_failed, line_timer_expired, out_of_bounds, scored_low, time_up; sorted by key.
    pub central_messages: Vec<(String, String)>,
    /// The challenge's own markers (retail's `VisualIndicators` on the challenge: shown for the whole run), Phase 5 CM2.
    pub markers: Vec<Marker>,
}

/// Which retail challenge type a [`Film`] row is (`films`, `anywhere_films`, `photos`, `anywhere_photos`, `hall_of_meats`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilmFamily {
    Film,
    AnywhereFilm,
    Photo,
    AnywherePhoto,
    HallOfMeat,
    /// An own the lot activity (Phase 5 CL): gap, tag, accumulation, trick list, simultaneous trick, survival.
    LotActivity,
}

impl FilmFamily {
    pub fn of(family: &str) -> Option<Self> {
        Some(match family {
            "films" => Self::Film,
            "anywhere_films" => Self::AnywhereFilm,
            "photos" => Self::Photo,
            "anywhere_photos" => Self::AnywherePhoto,
            "hall_of_meats" => Self::HallOfMeat,
            "otl" => Self::LotActivity,
            _ => return None,
        })
    }
    /// Rows without a start or a map: they begin where the player stands.
    pub fn anywhere(self) -> bool {
        matches!(self, Self::AnywhereFilm | Self::AnywherePhoto)
    }
}

/// The free skate icons as the pack's bytes: (challenge id, `ribbon_indicator` row), sorted by id.
/// A sign-up card's camera per challenge id: position, view direction, field of view (degrees).
pub fn encode_cameras(cameras: &std::collections::BTreeMap<String, [f32; 7]>) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(&cameras.iter().collect::<Vec<_>>()).map_err(|e| e.to_string())
}

pub fn decode_cameras(bytes: &[u8]) -> Result<Vec<(String, [f32; 7])>, String> {
    postcard::from_bytes(bytes).map_err(|e| e.to_string())
}

/// Locator name to its matrix (rows right, up, forward, position).
pub type Spots = std::collections::BTreeMap<String, [[f32; 4]; 4]>;

pub fn encode_spots(spots: &Spots) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(spots).map_err(|e| e.to_string())
}

pub fn decode_spots(bytes: &[u8]) -> Result<Spots, String> {
    postcard::from_bytes(bytes).map_err(|e| e.to_string())
}

pub fn encode_icons(icons: &std::collections::BTreeMap<String, String>) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(&icons.iter().collect::<Vec<_>>()).map_err(|e| e.to_string())
}

pub fn decode_icons(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
    postcard::from_bytes(bytes).map_err(|e| e.to_string())
}

/// A run's marker list from the export's JSON, as the pack's bytes.
pub fn encode_markers(id: &str, list: &serde_json::Value) -> Result<Vec<u8>, String> {
    let markers: Vec<Marker> = list.as_array().into_iter().flatten().filter_map(|m| Marker::from_json(id, m)).collect();
    postcard::to_allocvec(&markers).map_err(|e| e.to_string())
}

pub fn decode_markers(bytes: &[u8]) -> Result<Vec<Marker>, String> {
    postcard::from_bytes(bytes).map_err(|e| e.to_string())
}

/// Films, photos and Hall of Meat (Phase 5 CF and CH; upstream `FtlData`): the follow the leader shape (the objectives,
/// the volumes, the start) plus the film timings. An anywhere row has no start (`base.start` is the identity).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Film {
    pub family: FilmFamily,
    pub base: FollowTheLeader,
    pub prefilm_time: Option<f32>,
    pub total_film_time: Option<f32>,
    pub film_low_limit: Option<i32>,
    pub out_of_bounds_time: Option<f32>,
    pub owned_display_time: Option<f32>,
    pub killed_display_time: Option<f32>,
    /// Hall of Meat: TimeLimit (s), DisableTimeLimitForSinglePlayer, DisableHOM.
    pub time_limit: Option<f32>,
    pub disable_time_limit_for_single_player: bool,
    pub disable_hom: bool,
    /// `C.IntroPresentationEvents`: the film's or pro's intro NIS.
    pub intro: EventList,
    /// A lot activity's eFreeskateType (0 accumulation, 1 gap, 2 tag, 3 simultaneous, 4 survival, 5 trick list).
    pub activity_type: Option<u32>,
    /// An accumulation's target score (the group's point requirement).
    pub target_score: Option<i32>,
    /// skate_vita (CS): the skate.Park layout the park runs under (`startpark_progression` for the career start chain's
    /// films; tools/career_start_rows.py).
    pub park_layout: Option<String>,
    /// skate_vita (CS): the movable objects (DMO locators) the film's mission hull streams in, which its objectives watch
    /// by GUID (film_univ_09's dumpsters).
    pub dmos: Vec<HullDmo>,
    /// Photos: the taken photo's page and career slot.
    pub photo: Option<PhotoPage>,
    /// The row's own `C.HighlightDefinition` (Hall of Meat's best bail, a lot activity's finish).
    pub highlight: Option<HighlightRow>,
    /// A lot activity: its lot, and the lot's sign-up scenes (Hash_96A46E5F831631C6, 8255CB68), played once.
    pub lot: Option<String>,
    pub sign_up_events: EventList,
}

/// One movable object of a mission hull: its retail GUID (the locator's instance id), its prop template, its pose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HullDmo {
    pub name: String,
    pub guid: u64,
    pub template: u64,
    pub matrix: [[f32; 4]; 4],
}

/// A 1-Up (Phase 5 CU; upstream `OneUpData`): the pro rides its lines on its turns, everyone waits at the wait spot between.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OneUp {
    pub starts: Vec<Start>,
    pub waits: Vec<Start>,
    pub competitors: Vec<Competitor>,
    pub time_limit: f32,
    pub cumulative: bool,
    pub pro_goes_first: bool,
    pub allow_player_bail: bool,
    pub thresholds: [f32; 4],
    pub multipliers: [f32; 5],
    pub central_messages: Vec<(String, String)>,
    pub intro: EventList,
    /// `C.HighlightDefinition`: the player's best line in the reel.
    pub highlight: Option<HighlightRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LotChild {
    pub id: String,
    pub activity_type: u32,
    pub title_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnTheLot {
    pub children: Vec<LotChild>,
}

/// The family part of a challenge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Row {
    OwnTheSpot(OwnTheSpot),
    Tutorial(Tutorial),
    Race(Race),
    Contest(Contest),
    FollowTheLeader(FollowTheLeader),
    OwnTheLot(OwnTheLot),
    Film(Film),
    OneUp(OneUp),
}

/// `career/ch/<id>.bin`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChallengeFile {
    pub version: u32,
    pub id: String,
    /// The API functions, `vars` fields and globals the programs name (indices into these).
    pub api: Vec<String>,
    pub vars: Vec<String>,
    pub globals: Vec<String>,
    /// What the challenge's mission hulls bring into the world (tools/mission_objects.py): entry 0 for the whole run,
    /// entry n for a contest's round n. Empty when they bring nothing.
    pub objects: Vec<HullObjects>,
    pub row: Row,
}

/// The objects of the mission hulls a run or a round requires.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HullObjects {
    /// Movable objects.
    pub dmos: Vec<HullDmo>,
    /// Static scenery: catalogue templates in world space.
    pub scenery: Vec<u64>,
}

impl HullObjects {
    pub fn is_empty(&self) -> bool {
        self.dmos.is_empty() && self.scenery.is_empty()
    }
}

impl ChallengeFile {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        postcard::to_allocvec(self).map_err(|e| e.to_string())
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let file: ChallengeFile = postcard::from_bytes(bytes).map_err(|e| e.to_string())?;
        if file.version != VERSION {
            return Err(format!("challenge row version {}, want {VERSION}", file.version));
        }
        Ok(file)
    }
    /// The trigger volumes the challenge arms while it runs (own the spot: boundary, scoring, spot; a race's splits
    /// and gates; a contest's round boundaries and spots; follow the leader's end and boundary). A volume may be
    /// listed twice (a race's splits are its gates): the slot arms it once.
    pub fn volumes(&self) -> Vec<&Volume> {
        match &self.row {
            Row::OwnTheSpot(o) => vec![&o.boundary, &o.scoring, &o.spot],
            Row::Race(r) => r.heats.iter().flat_map(|h| h.legs.iter()).flat_map(|l| l.splits.iter().chain(l.gates.iter().map(|g| &g.volume))).collect(),
            Row::Contest(c) => c.rounds.iter().flat_map(|r| r.boundary_volume.iter().chain(r.spot_volume_shapes.iter())).collect(),
            Row::FollowTheLeader(f) => f.end_volume.iter().chain(f.boundary.iter()).chain(f.objective_volumes.iter()).collect(),
            Row::Tutorial(t) => t.volumes.iter().collect(),
            Row::Film(f) => f.base.end_volume.iter().chain(f.base.boundary.iter()).chain(f.base.objective_volumes.iter()).collect(),
            Row::OwnTheLot(_) | Row::OneUp(_) => Vec::new(),
        }
    }

    /// Where the player starts (the first heat's or round's start for races and contests) and whether on the board.
    pub fn start(&self) -> Option<([[f32; 4]; 4], bool)> {
        match &self.row {
            Row::OwnTheSpot(o) => Some((o.start.matrix, true)),
            Row::Tutorial(t) => Some((t.start.matrix, !t.spawn_offboard)),
            Row::Race(r) => r.heats.first().map(|h| (h.start.matrix, true)),
            Row::Contest(c) => c.rounds.first().and_then(|r| r.start_matrix.or_else(|| r.start_slots.first().copied())).map(|m| (m, true)),
            Row::FollowTheLeader(f) => Some((f.start.matrix, !f.spawn_offboard)),
            Row::Film(f) => Some((f.base.start.matrix, !f.base.spawn_offboard)).filter(|_| !f.family.anywhere()),
            Row::OneUp(o) => o.starts.first().map(|s| (s.matrix, true)),
            Row::OwnTheLot(_) => None,
        }
    }

    /// Every objective set of the row (own the spot owned / killed, a tutorial's, follow the leader's two).
    pub fn objective_sets(&self) -> Vec<&ObjectiveSet> {
        match &self.row {
            Row::OwnTheSpot(o) => o.owned.iter().chain(o.killed.iter()).collect(),
            Row::Tutorial(t) => vec![&t.objectives],
            Row::FollowTheLeader(f) => vec![&f.owned, &f.killed],
            Row::Film(f) => vec![&f.base.owned, &f.base.killed],
            _ => Vec::new(),
        }
    }
}

// ------------------------------------------------------------------------------------------- building from setup's JSON

fn field<'a>(v: &'a Json, k: &str) -> Result<&'a Json, String> {
    v.get(k).filter(|x| !x.is_null()).ok_or_else(|| format!("missing {k}"))
}

fn s(v: &Json, k: &str) -> Result<String, String> {
    field(v, k)?.as_str().map(str::to_owned).ok_or_else(|| format!("{k}: not text"))
}

fn opt_s(v: &Json, k: &str) -> Option<String> {
    v.get(k).and_then(Json::as_str).map(str::to_owned)
}

fn opt_f(v: &Json, k: &str) -> Option<f32> {
    v.get(k).and_then(Json::as_f64).map(|x| x as f32)
}

fn i(v: &Json, k: &str) -> Result<i64, String> {
    field(v, k)?.as_i64().ok_or_else(|| format!("{k}: not an integer"))
}

fn opt_i(v: &Json, k: &str) -> Option<i64> {
    v.get(k).and_then(Json::as_i64)
}

fn b(v: &Json, k: &str, default: bool) -> bool {
    v.get(k).and_then(Json::as_bool).unwrap_or(default)
}

fn array<'a>(v: &'a Json, k: &str) -> &'a [Json] {
    v.get(k).and_then(Json::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn vec3(v: &Json) -> Result<[f32; 3], String> {
    let a = v.as_array().filter(|a| a.len() == 3).ok_or("not 3 numbers")?;
    let n = |i: usize| a[i].as_f64().map(|x| x as f32).ok_or("not a number");
    Ok([n(0)?, n(1)?, n(2)?])
}

fn hull_dmo(v: &Json) -> Result<HullDmo, String> {
    let hex = |k: &str| v.get(k).and_then(Json::as_str).and_then(|t| u64::from_str_radix(t, 16).ok()).ok_or_else(|| format!("hull DMO: no {k}"));
    Ok(HullDmo { name: v.get("name").and_then(Json::as_str).unwrap_or_default().to_owned(), guid: hex("guid")?, template: hex("template")?, matrix: matrix(v.get("matrix").unwrap_or(&Json::Null))? })
}

fn matrix(v: &Json) -> Result<[[f32; 4]; 4], String> {
    let rows = v.as_array().filter(|a| a.len() == 4).ok_or("not a 4x4 matrix")?;
    let mut m = [[0.0; 4]; 4];
    for (r, row) in rows.iter().enumerate() {
        let row = row.as_array().filter(|a| a.len() == 4).ok_or("not a 4x4 matrix")?;
        for (c, x) in row.iter().enumerate() {
            m[r][c] = x.as_f64().ok_or("not a number")? as f32;
        }
    }
    Ok(m)
}

fn hex(v: Option<&Json>) -> u64 {
    v.and_then(Json::as_str).and_then(|h| u64::from_str_radix(h, 16).ok()).unwrap_or(0)
}

/// A setup volume record (`{id, name, shape: {kind: box, ...}, aabb, ...}`) as a packed box.
pub fn volume_record(v: &Json) -> Result<Volume, String> {
    let shape = field(v, "shape")?;
    if shape.get("kind").and_then(Json::as_str) != Some("box") {
        return Err("volume shape is not a box".into());
    }
    let axes = match shape.get("axes") {
        Some(a) if !a.is_null() => {
            let a = a.as_array().filter(|a| a.len() == 3).ok_or("axes: not 3 rows")?;
            [vec3(&a[0])?, vec3(&a[1])?, vec3(&a[2])?]
        }
        _ => [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    };
    let aabb = match v.get("aabb") {
        Some(a) if !a.is_null() => Some([vec3(field(a, "min")?)?, vec3(field(a, "max")?)?]),
        _ => None,
    };
    let group = match v.get("group").and_then(Json::as_str).unwrap_or("challenge") {
        "challenge" => 0,
        "stairs" => 1,
        "camera" => 2,
        g => return Err(format!("volume group {g}")),
    };
    Ok(Volume {
        name: s(v, "name")?,
        id: hex(v.get("id")),
        instance: hex(v.get("instance_id")),
        link: hex(v.get("link_guid")),
        group,
        center: vec3(field(shape, "center")?)?,
        axes,
        half_extents: vec3(field(shape, "half_extents")?)?,
        fatness: opt_f(shape, "fatness").unwrap_or(0.0),
        aabb,
    })
}

/// A challenge's named volume (`{name, id, volume: record}`): the record, named as the row names it.
fn named_volume(v: &Json) -> Result<Volume, String> {
    let mut vol = volume_record(field(v, "volume")?)?;
    // The park lessons' hull volumes are keyed by their id: the objectives name them by the record's own name.
    let outer = s(v, "name")?;
    let is_id = outer.len() == 16 && outer.bytes().all(|b| b.is_ascii_hexdigit());
    if !(is_id && !vol.name.is_empty()) {
        vol.name = outer;
    }
    if let Some(id) = v.get("id").filter(|x| x.is_string()) {
        vol.id = hex(Some(id));
    }
    Ok(vol)
}

fn opt_volume(v: &Json, k: &str) -> Result<Option<Volume>, String> {
    match v.get(k) {
        Some(x) if !x.is_null() => Ok(Some(if x.get("volume").is_some() { named_volume(x)? } else { volume_record(x)? })),
        _ => Ok(None),
    }
}

fn start(v: &Json) -> Result<Start, String> {
    Ok(Start { locator: s(v, "locator")?, matrix: matrix(field(v, "matrix")?)? })
}

fn slots(v: &Json) -> Result<Vec<[[f32; 4]; 4]>, String> {
    array(v, "slots").iter().map(matrix).collect()
}

fn events(v: Option<&Json>) -> Result<EventList, String> {
    Ok(match v {
        None | Some(Json::Null) => EventList::Count(0),
        Some(Json::Number(n)) => EventList::Count(n.as_u64().ok_or("event count")? as u32),
        Some(Json::Array(list)) => EventList::Events(
            list.iter()
                .map(|e| {
                    let arg = |i: usize| e.get("args").and_then(|a| a.get(i)).and_then(Json::as_str).map(str::to_owned);
                    Ok(EventRow { kind: s(e, "type")?, args: [arg(0), arg(1)], mask: opt_i(e, "mask").unwrap_or(0) as u32 })
                })
                .collect::<Result<_, String>>()?,
        ),
        Some(_) => return Err("presentation: not a count or a list".into()),
    })
}

fn competitors(v: &Json) -> Result<Vec<Competitor>, String> {
    competitor_list(v, "competitors")
}

fn competitor_list(v: &Json, key: &str) -> Result<Vec<Competitor>, String> {
    array(v, key).iter().map(|c| Ok(Competitor { character: s(c, "character")?, kind: opt_i(c, "kind").unwrap_or(0) as u32 })).collect()
}

fn round_paths(v: &Json) -> Result<RoundPaths, String> {
    let strings = |a: &Json| -> Result<Vec<String>, String> {
        a.as_array().ok_or("ai_paths names")?.iter().map(|n| n.as_str().map(str::to_owned).ok_or_else(|| "ai_paths name".to_string())).collect()
    };
    Ok(match v {
        Json::Array(_) => RoundPaths::Names(strings(v)?),
        Json::Object(_) => RoundPaths::Full {
            names: strings(field(v, "names")?)?,
            all_paths: b(v, "all_paths", true),
            param: opt_i(v, "param").unwrap_or(0) as u32,
        },
        _ => return Err("ai_paths: not names or {names, all_paths, param}".into()),
    })
}

fn compile(v: Option<&Json>, names: &mut Names) -> Result<Option<Program>, String> {
    v.filter(|x| !x.is_null()).map(|x| program(x, names)).transpose()
}

fn side_rows(v: &Json, k: &str, names: &mut Names) -> Result<Vec<SideRow>, String> {
    array(v, k)
        .iter()
        .map(|r| Ok(SideRow { key: s(r, "key")?, condition: compile(r.get("condition"), names)?, presentation: events(r.get("presentation"))? }))
        .collect()
}

/// One objective set, compiled against the challenge's names; `unported` lists the calls of this set the API lacks.
fn objective_set(rows: &[Json], names: &mut Names) -> Result<ObjectiveSet, String> {
    let mut out = Vec::new();
    let mut called = std::collections::BTreeSet::new();
    for r in rows {
        let condition = program(field(r, "condition")?, names)?;
        let o = Objective {
            key: s(r, "key")?,
            condition,
            points_valid: compile(r.get("points_valid"), names)?,
            triggers: array(r, "triggers").iter().map(|t| t.as_bool().unwrap_or(false)).collect(),
            activation: opt_i(r, "activation").unwrap_or(0) as u32,
            failures: side_rows(r, "failures", names)?,
            failures_inline: array(r, "failures_inline")
                .iter()
                .map(|f| Ok(InlineFailure { condition: compile(f.get("condition"), names)?, text: opt_s(f, "text") }))
                .collect::<Result<_, String>>()?,
            failure_first: b(r, "failure_first", false),
            hints: side_rows(r, "hints", names)?,
            title_id: opt_s(r, "title_id"),
            title_arg: opt_s(r, "title_arg"),
            target: r.get("target").and_then(Json::as_u64).unwrap_or(0) as u16,
            completes_all: b(r, "completes_all", false) || b(r, "completes_group", false),
            master: b(r, "master", false),
            markers: r.get("markers").and_then(Json::as_array).into_iter().flatten()
                .filter_map(|m| Marker::from_json(m["tutorial"].as_str().unwrap_or_default(), m)).collect(),
            display_in_hud: b(r, "display_in_hud", true),
            highlight: r.get("highlight").and_then(HighlightRow::from_json)
                .map(|h| HighlightRow { auto_timing: b(r, "auto_highlight_timing", false), ..h }),
        };
        collect_calls(&o, &mut called);
        out.push(o);
    }
    let unported = called.iter().map(|&i| names.api[i as usize].clone()).filter(|n| !skate_core::challenges::api::ported(n)).collect();
    Ok(ObjectiveSet { rows: out, unported, flow: [0, 1], requirement: 0 })
}

fn collect_calls(o: &Objective, out: &mut std::collections::BTreeSet<u16>) {
    let programs = std::iter::once(&o.condition)
        .chain(o.points_valid.iter())
        .chain(o.failures.iter().chain(&o.hints).filter_map(|r| r.condition.as_ref()))
        .chain(o.failures_inline.iter().filter_map(|r| r.condition.as_ref()));
    for p in programs {
        for s in &p.body {
            stmt_calls(s, out);
        }
    }
}

fn stmt_calls(s: &Stmt, out: &mut std::collections::BTreeSet<u16>) {
    match s {
        Stmt::SetLocal(_, e) | Stmt::SetVar(_, e) | Stmt::SetGlobal(_, e) | Stmt::InitVar(_, e) | Stmt::Call(e) | Stmt::Return(e) => expr_calls(e, out),
        Stmt::If { arms, otherwise } => {
            for (t, body) in arms {
                expr_calls(t, out);
                body.iter().for_each(|s| stmt_calls(s, out));
            }
            otherwise.iter().for_each(|s| stmt_calls(s, out));
        }
        Stmt::For { start, limit, step, body, .. } => {
            [start, limit, step].into_iter().for_each(|e| expr_calls(e, out));
            body.iter().for_each(|s| stmt_calls(s, out));
        }
    }
}

fn expr_calls(e: &Expr, out: &mut std::collections::BTreeSet<u16>) {
    match e {
        Expr::Api { func, args } => {
            out.insert(*func);
            args.iter().for_each(|a| expr_calls(a, out));
        }
        Expr::Not(a) | Expr::Neg(a) => expr_calls(a, out),
        Expr::And(a, b) | Expr::Or(a, b) | Expr::Cmp(_, a, b) | Expr::Arith(_, a, b) | Expr::Index(a, b) => {
            expr_calls(a, out);
            expr_calls(b, out);
        }
        Expr::Table(items) => items.iter().for_each(|a| expr_calls(a, out)),
        Expr::Lit(_) | Expr::Local(_) | Expr::Var(_) | Expr::Global(_) | Expr::Missing => {}
    }
}

fn central_messages(v: &Json) -> Vec<(String, String)> {
    let mut m: Vec<(String, String)> = v.get("central_messages").and_then(Json::as_object).into_iter().flatten()
        .filter_map(|(k, t)| Some((k.clone(), t.as_str()?.to_owned()))).collect();
    m.sort();
    m
}

/// The follow the leader shape every film family shares. An anywhere row has no `start`: the identity.
fn ftl_row(v: &Json, names: &mut Names) -> Result<FollowTheLeader, String> {
    let objectives = v.get("objectives").cloned().unwrap_or(Json::Null);
    let st = v.get("start").filter(|s| !s.is_null());
    Ok(FollowTheLeader {
        start: match st {
            Some(st) => start(st)?,
            None => Start { locator: String::new(), matrix: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] },
        },
        slots: st.map(slots).transpose()?.unwrap_or_default(),
        end_volume: opt_volume(v, "end_volume")?,
        boundary: opt_volume(v, "boundary")?,
        max_follow_distance: opt_f(v, "max_follow_distance"),
        countdown_delay: opt_f(v, "countdown_delay"),
        allow_player_bail: b(v, "allow_player_bail", true),
        allow_objective_failure: b(v, "allow_objective_failure", false),
        spawn_offboard: b(v, "spawn_offboard", false),
        ai_paths: round_paths(field(v, "ai_paths")?)?,
        competitors: competitors(v)?,
        owned: objective_set(array(&objectives, "owned"), names)?,
        killed: objective_set(array(&objectives, "killed"), names)?,
        objective_volumes: array(v, "objective_volumes").iter().map(|x| if x.get("volume").is_some() { named_volume(x) } else { volume_record(x) }).collect::<Result<_, _>>()?,
        central_messages: central_messages(v),
        markers: v.get("markers").and_then(Json::as_array).into_iter().flatten()
            .filter_map(|m| Marker::from_json(m["tutorial"].as_str().unwrap_or_default(), m)).collect(),
    })
}

fn outro_scene(v: Option<&Json>) -> Result<Option<OutroScene>, String> {
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(None) };
    let vec3 = |key: &str| -> Result<[f32; 3], String> {
        let a = v.get(key).and_then(Json::as_array).filter(|a| a.len() == 3).ok_or_else(|| format!("outro_nis {key}"))?;
        Ok(std::array::from_fn(|n| a[n].as_f64().unwrap_or(0.0) as f32))
    };
    let scene = s(v, "scene")?;
    Ok((!scene.is_empty()).then_some(OutroScene { scene, located: b(v, "located", false), position: vec3("position")?, direction: vec3("direction")?, up: v.get("up").map(|_| vec3("up")).transpose()? }))
}

/// The row's team setup: None without Teams (or with a setup older than `3a099ce9`, which exports a race's flag alone).
fn teams(v: &Json) -> Result<Option<Teams>, String> {
    let Some(t) = v.get("teams").filter(|t| b(t, "enabled", false)) else { return Ok(None) };
    let strings = |key: &str| array(t, key).iter().map(|n| n.as_str().unwrap_or_default().to_owned()).collect();
    Ok(Some(Teams {
        gvr: b(t, "gvr", false),
        names: strings("names"),
        logos: strings("logos"),
        against_regular: competitor_list(t, "competitors_regular")?,
        against_goofy: competitor_list(t, "competitors_goofy")?,
        indication: opt_s(v, "team_indication"),
        intro_nis: outro_scene(v.get("intro_nis"))?,
    }))
}

/// A round's `speech` record; a line without an id, or of nobody (104), is none.
fn round_speech(v: &Json) -> RoundSpeech {
    let line = |k: &str| {
        let l = v.get(k)?;
        let info = SpeechInfo { character: opt_i(l, "character")? as u32, line: opt_i(l, "line")? as u32 };
        (info.line != 0 && info.character != 104).then_some(info)
    };
    let n = |k: &str| opt_i(v, k).map(|x| x as i32);
    RoundSpeech {
        new_leader: line("new_leader"),
        lead_late: line("lead_late"),
        lead_early: line("lead_early"),
        round_start: line("round_start"),
        round_start_history: line("round_start_history"),
        round_end: line("round_end"),
        round_end_warning: line("round_end_warning"),
        out_of_bounds_warning: line("out_of_bounds_warning"),
        run_complete: line("run_complete"),
        results: line("results"),
        results_win: line("results_win"),
        results_lose: line("results_lose"),
        new_leader_points: n("new_leader_points").unwrap_or(0),
        new_leader_time: n("new_leader_time").unwrap_or(0),
        lead_late_time: n("lead_late_time").unwrap_or(0),
        lead_early_time: n("lead_early_time").unwrap_or(0),
        round_end_warning_time: n("round_end_warning_time"),
        out_of_bounds_warning_time: n("out_of_bounds_warning_time"),
    }
}

/// A `challenges.json` row of `family` (its array name: `challenges`, `tutorials`, `races`, `contests`,
/// `follow_the_leaders`, `own_the_lots`) as its `career/ch/<id>.bin`.
pub fn build(family: &str, v: &Json) -> Result<ChallengeFile, String> {
    let mut names = Names::default();
    let row = match family {
        "challenges" => {
            let objectives = v.get("objectives").filter(|o| !o.is_null());
            let set = |k: &str, names: &mut Names| -> Result<Option<ObjectiveSet>, String> {
                objectives.and_then(|o| o.get(k)).and_then(Json::as_array).map(|rows| objective_set(rows, names)).transpose()
            };
            let owned = set("owned", &mut names)?;
            let killed = set("killed", &mut names)?;
            Row::OwnTheSpot(OwnTheSpot {
                description_arg: opt_i(v, "description_arg").unwrap_or(0),
                objectives_enabled: b(v, "objectives_enabled", false),
                boundary: named_volume(field(v, "boundary")?)?,
                scoring: named_volume(field(v, "scoring")?)?,
                spot: named_volume(field(v, "spot")?)?,
                start: start(field(v, "start")?)?,
                location: start(field(v, "location")?)?,
                owned_points: i(v, "owned_points")? as i32,
                killed_points: i(v, "killed_points")? as i32,
                out_of_bounds_time: opt_i(v, "out_of_bounds_time").map(|x| x as i32),
                owned_display_time: opt_f(v, "owned_display_time"),
                killed_display_time: opt_f(v, "killed_display_time"),
                return_to_area_message: opt_s(v, "return_to_area_message"),
                owned,
                killed,
            })
        }
        "tutorials" => {
            let p = v.get("presentation").cloned().unwrap_or(Json::Null);
            Row::Tutorial(Tutorial {
                start: start(field(v, "start")?)?,
                location: start(field(v, "location")?)?,
                spawn_offboard: b(v, "spawn_offboard", false),
                persistent: b(v, "persistent", false),
                ignore_initial_reposition: v.get("ignore_initial_reposition").and_then(Json::as_bool),
                intro: events(p.get("intro"))?,
                outro: events(p.get("outro"))?,
                restart: events(p.get("restart"))?,
                objectives: objective_set(array(v, "objectives"), &mut names)?,
                locators: {
                    let mut l = Vec::new();
                    for (name, m) in v.get("locators").and_then(Json::as_object).into_iter().flatten() {
                        l.push((name.clone(), matrix(m)?));
                    }
                    l.sort_by(|a, b| a.0.cmp(&b.0));
                    l
                },
                volumes: array(v, "objective_volumes").iter().map(|x| if x.get("volume").is_some() { named_volume(x) } else { volume_record(x) }).collect::<Result<_, _>>()?,
                park_layout: v.get("park_layout").and_then(Json::as_str).map(str::to_owned),
                dmos: v.get("dmos").and_then(Json::as_array).into_iter().flatten().map(hull_dmo).collect::<Result<_, _>>()?,
            })
        }
        "races" => Row::Race(Race {
            heats: array(v, "heats")
                .iter()
                .map(|h| {
                    let st = field(h, "start")?;
                    Ok(Heat {
                        start: start(st)?,
                        slots: slots(st)?,
                        time_limit: opt_i(h, "time_limit").map(|x| x as i32),
                        time_limit_warning: opt_i(h, "time_limit_warning").map(|x| x as i32),
                        killed_it_time: opt_f(h, "killed_it_time"),
                        ai_path_index_override: opt_i(h, "ai_path_index_override").unwrap_or(-1) as i32,
                        legs: array(h, "legs")
                            .iter()
                            .map(|l| {
                                Ok(Leg {
                                    end_time_bonus: opt_i(l, "end_time_bonus").unwrap_or(0) as i32,
                                    splits: array(l, "splits").iter().map(named_volume).collect::<Result<_, _>>()?,
                                    gates: array(l, "gates")
                                        .iter()
                                        .map(|g| {
                                            Ok(Gate {
                                                volume: named_volume(g)?,
                                                ribbon: g.get("ribbon").filter(|r| !r.is_null()).map(|r| Ok::<_, String>(Ribbon { indicator: s(r, "indicator")?, colour: opt_s(r, "colour") })).transpose()?,
                                                indicator: opt_i(g, "indicator").unwrap_or(0) as i32,
                                                time_bonus: opt_i(g, "time_bonus").unwrap_or(0) as i32,
                                                audio: opt_i(g, "audio").unwrap_or(0) as i32,
                                            })
                                        })
                                        .collect::<Result<_, String>>()?,
                                })
                            })
                            .collect::<Result<_, String>>()?,
                        ai_paths: round_paths(field(h, "ai_paths")?)?,
                    })
                })
                .collect::<Result<_, String>>()?,
            competitors: competitors(v)?,
            outro_nis: outro_scene(array(v, "heats").first().and_then(|h| h.get("outro_nis")))?,
            teams: teams(v)?,
        }),
        "contests" => Row::Contest(Contest {
            demo: b(v, "demo", false),
            competitors: competitors(v)?,
            music_playlist: opt_s(v, "music_playlist"),
            music_type: opt_i(v, "music_type"),
            outro_nis: outro_scene(v.get("outro_nis"))?,
            teams: teams(v)?,
            announcer: opt_i(v, "announcer").map(|x| x as u32),
            return_to_area: opt_s(v, "return_to_area"),
            rounds: array(v, "rounds")
                .iter()
                .map(|r| {
                    Ok(Round {
                        run_type: i(r, "run_type")? as i32,
                        variant: opt_i(r, "variant").unwrap_or(0) as i32,
                        round_time: opt_i(r, "round_time").unwrap_or(0) as i32,
                        ai_adjustment: opt_f(r, "ai_adjustment").unwrap_or(1.0),
                        cumulative: b(r, "cumulative", false),
                        cumulative_min: opt_i(r, "cumulative_min").unwrap_or(0) as i32,
                        solo_runs: opt_i(r, "solo_runs").unwrap_or(1) as i32,
                        solo_ai_min: opt_i(r, "solo_ai_min").unwrap_or(0) as i32,
                        solo_ai_max: opt_i(r, "solo_ai_max").unwrap_or(0) as i32,
                        demo_target: opt_i(r, "demo_target").map(|x| x as i32),
                        start: opt_s(r, "start"),
                        start_matrix: r.get("start_matrix").filter(|m| !m.is_null()).map(matrix).transpose()?,
                        start_slots: array(r, "start_slots").iter().map(matrix).collect::<Result<_, _>>()?,
                        result_columns: array(r, "result_columns").iter().filter_map(|c| c.as_str().map(str::to_owned)).collect(),
                        ai_paths: round_paths(field(r, "ai_paths")?)?,
                        boundary_volume: opt_volume(r, "boundary_volume")?,
                        spot_volume_shapes: array(r, "spot_volume_shapes").iter().map(|x| if x.get("volume").is_some() { named_volume(x) } else { volume_record(x) }).collect::<Result<_, _>>()?,
                        path_end_volume: opt_volume(r, "path_end_volume")?,
                        speech: r.get("speech").map(round_speech).unwrap_or_default(),
                    })
                })
                .collect::<Result<_, String>>()?,
        }),
        "follow_the_leaders" => Row::FollowTheLeader(ftl_row(v, &mut names)?),
        "films" | "anywhere_films" | "photos" | "anywhere_photos" | "hall_of_meats" | "otl_activities" => {
            let family = FilmFamily::of(v.get("family").and_then(Json::as_str).unwrap_or(family)).ok_or("film family")?;
            Row::Film(Film {
                family,
                base: ftl_row(v, &mut names)?,
                prefilm_time: opt_f(v, "prefilm_time"),
                total_film_time: opt_f(v, "total_film_time"),
                film_low_limit: opt_i(v, "film_low_limit").map(|x| x as i32),
                out_of_bounds_time: opt_f(v, "out_of_bounds_time"),
                owned_display_time: opt_f(v, "owned_display_time"),
                killed_display_time: opt_f(v, "killed_display_time"),
                time_limit: opt_f(v, "time_limit"),
                disable_time_limit_for_single_player: b(v, "disable_time_limit_for_single_player", false),
                disable_hom: b(v, "disable_hom", false),
                intro: events(v.get("intro"))?,
                activity_type: opt_i(v, "activity_type").map(|x| x as u32),
                target_score: opt_i(v, "target_score").map(|x| x as i32).filter(|x| *x > 0),
                park_layout: v.get("park_layout").and_then(Json::as_str).map(str::to_owned),
                dmos: v.get("dmos").and_then(Json::as_array).into_iter().flatten().map(hull_dmo).collect::<Result<_, _>>()?,
                photo: PhotoPage::from_json(v),
                highlight: v.get("highlight").and_then(HighlightRow::from_json),
                lot: opt_s(v, "lot"),
                sign_up_events: events(v.get("sign_up_events"))?,
            })
        }
        "one_ups" => {
            let spots = |k: &str| -> Result<Vec<Start>, String> { array(v, k).iter().map(start).collect() };
            let arr = |k: &str, n: usize| -> Result<Vec<f32>, String> {
                let a: Vec<f32> = array(v, k).iter().filter_map(Json::as_f64).map(|x| x as f32).collect();
                if a.len() == n { Ok(a) } else { Err(format!("{k}: {} numbers, want {n}", a.len())) }
            };
            Row::OneUp(OneUp {
                starts: spots("starts")?,
                waits: spots("waits")?,
                competitors: competitors(v)?,
                time_limit: opt_f(v, "time_limit").ok_or("missing time_limit")?,
                cumulative: b(v, "cumulative", false),
                pro_goes_first: b(v, "pro_goes_first", false),
                allow_player_bail: b(v, "allow_player_bail", true),
                thresholds: arr("thresholds", 4)?.try_into().map_err(|_| "thresholds")?,
                multipliers: arr("multipliers", 5)?.try_into().map_err(|_| "multipliers")?,
                central_messages: central_messages(v),
                intro: events(v.get("intro"))?,
                highlight: v.get("highlight").and_then(HighlightRow::from_json),
            })
        }
        "own_the_lots" => Row::OwnTheLot(OwnTheLot {
            children: array(v, "children")
                .iter()
                .map(|c| Ok(LotChild { id: s(c, "id")?, activity_type: opt_i(c, "activity_type").unwrap_or(0) as u32, title_id: opt_s(c, "title_id") }))
                .collect::<Result<_, String>>()?,
        }),
        f => return Err(format!("unknown family {f}")),
    };
    let mut row = row;
    let flow = v.get("objective_flow").and_then(Json::as_array).and_then(|a| Some([a.first()?.as_u64()? as u32, a.get(1)?.as_u64()? as u32]));
    let points = |k: &str| opt_i(v, k).unwrap_or(0) as i32;
    let (owned, killed): (Option<&mut ObjectiveSet>, Option<&mut ObjectiveSet>) = match &mut row {
        Row::OwnTheSpot(o) => (o.owned.as_mut(), o.killed.as_mut()),
        Row::Tutorial(t) => (Some(&mut t.objectives), None),
        Row::FollowTheLeader(f) => (Some(&mut f.owned), Some(&mut f.killed)),
        Row::Film(f) => (Some(&mut f.base.owned), Some(&mut f.base.killed)),
        _ => (None, None),
    };
    for (set, name) in [(owned, "owned_points"), (killed, "killed_points")] {
        if let Some(set) = set {
            set.flow = flow.unwrap_or([0, 1]);
            set.requirement = points(name);
        }
    }
    let objects = array(v, "objects").iter().map(|o| {
        let scenery = array(o, "scenery").iter().map(|t| t.as_str().and_then(|t| u64::from_str_radix(t, 16).ok()).ok_or("scenery: not a template id"));
        Ok(HullObjects { dmos: array(o, "dmos").iter().map(hull_dmo).collect::<Result<_, _>>()?, scenery: scenery.collect::<Result<_, _>>()? })
    }).collect::<Result<_, String>>()?;
    Ok(ChallengeFile { version: VERSION, id: s(v, "id")?, api: names.api, vars: names.vars, globals: names.globals, objects, row })
}

// ---------------------------------------------------------------------------------------------- program encoding

/// Programs in their own compact byte form (the core's types have no serde).
mod codec {
    use super::*;
    use std::sync::Arc;

    pub fn program(p: &Program, out: &mut Vec<u8>) {
        u16(p.locals, out);
        stmts(&p.body, out);
    }

    fn u16(v: u16, out: &mut Vec<u8>) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(v: u32, out: &mut Vec<u8>) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn stmts(list: &[Stmt], out: &mut Vec<u8>) {
        u32(list.len() as u32, out);
        list.iter().for_each(|s| stmt(s, out));
    }

    fn stmt(s: &Stmt, out: &mut Vec<u8>) {
        match s {
            Stmt::SetLocal(i, e) => slot_expr(0, *i, e, out),
            Stmt::SetVar(i, e) => slot_expr(1, *i, e, out),
            Stmt::SetGlobal(i, e) => slot_expr(2, *i, e, out),
            Stmt::InitVar(i, e) => slot_expr(3, *i, e, out),
            Stmt::Call(e) => {
                out.push(4);
                expr(e, out);
            }
            Stmt::If { arms, otherwise } => {
                out.push(5);
                u32(arms.len() as u32, out);
                for (t, body) in arms {
                    expr(t, out);
                    stmts(body, out);
                }
                stmts(otherwise, out);
            }
            Stmt::For { local, start, limit, step, body } => {
                out.push(6);
                u16(*local, out);
                expr(start, out);
                expr(limit, out);
                expr(step, out);
                stmts(body, out);
            }
            Stmt::Return(e) => {
                out.push(7);
                expr(e, out);
            }
        }
    }

    fn slot_expr(tag: u8, i: u16, e: &Expr, out: &mut Vec<u8>) {
        out.push(tag);
        u16(i, out);
        expr(e, out);
    }

    fn value(v: &Value, out: &mut Vec<u8>) {
        match v {
            Value::Nil => out.push(0),
            Value::Bool(b) => {
                out.push(1);
                out.push(u8::from(*b));
            }
            Value::Num(n) => {
                out.push(2);
                out.extend_from_slice(&n.to_bits().to_le_bytes());
            }
            Value::Str(s) => {
                out.push(3);
                u32(s.len() as u32, out);
                out.extend_from_slice(s.as_bytes());
            }
            Value::List(items) => {
                out.push(4);
                u32(items.len() as u32, out);
                items.iter().for_each(|v| value(v, out));
            }
        }
    }

    fn expr(e: &Expr, out: &mut Vec<u8>) {
        let two = |tag: u8, a: &Expr, b: &Expr, out: &mut Vec<u8>| {
            out.push(tag);
            expr(a, out);
            expr(b, out);
        };
        match e {
            Expr::Lit(v) => {
                out.push(0);
                value(v, out);
            }
            Expr::Local(i) => {
                out.push(1);
                u16(*i, out);
            }
            Expr::Var(i) => {
                out.push(2);
                u16(*i, out);
            }
            Expr::Global(i) => {
                out.push(3);
                u16(*i, out);
            }
            Expr::Not(a) => {
                out.push(4);
                expr(a, out);
            }
            Expr::And(a, b) => two(5, a, b, out),
            Expr::Or(a, b) => two(6, a, b, out),
            Expr::Cmp(op, a, b) => {
                out.push(7);
                out.push(match op {
                    CmpOp::Eq => 0,
                    CmpOp::Ne => 1,
                    CmpOp::Lt => 2,
                    CmpOp::Le => 3,
                    CmpOp::Gt => 4,
                    CmpOp::Ge => 5,
                });
                expr(a, out);
                expr(b, out);
            }
            Expr::Arith(op, a, b) => {
                out.push(8);
                out.push(u8::from(*op == ArithOp::Sub));
                expr(a, out);
                expr(b, out);
            }
            Expr::Neg(a) => {
                out.push(9);
                expr(a, out);
            }
            Expr::Api { func, args } => {
                out.push(10);
                u16(*func, out);
                u32(args.len() as u32, out);
                args.iter().for_each(|a| expr(a, out));
            }
            Expr::Missing => out.push(11),
            Expr::Index(a, b) => two(12, a, b, out),
            Expr::Table(items) => {
                out.push(13);
                u32(items.len() as u32, out);
                items.iter().for_each(|a| expr(a, out));
            }
        }
    }

    pub struct In<'a> {
        pub bytes: &'a [u8],
        pub at: usize,
    }

    impl In<'_> {
        fn take(&mut self, n: usize) -> Result<&[u8], String> {
            let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len()).ok_or("program truncated")?;
            let s = &self.bytes[self.at..end];
            self.at = end;
            Ok(s)
        }
        fn u8(&mut self) -> Result<u8, String> {
            Ok(self.take(1)?[0])
        }
        fn u16(&mut self) -> Result<u16, String> {
            Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
        }
        fn u32(&mut self) -> Result<u32, String> {
            Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
        }
        fn expr_box(&mut self) -> Result<Box<Expr>, String> {
            Ok(Box::new(self.expr()?))
        }
        pub fn program(&mut self) -> Result<Program, String> {
            Ok(Program { locals: self.u16()?, body: self.stmts()? })
        }
        fn stmts(&mut self) -> Result<Vec<Stmt>, String> {
            let n = self.u32()? as usize;
            (0..n).map(|_| self.stmt()).collect()
        }
        fn stmt(&mut self) -> Result<Stmt, String> {
            Ok(match self.u8()? {
                0 => Stmt::SetLocal(self.u16()?, self.expr()?),
                1 => Stmt::SetVar(self.u16()?, self.expr()?),
                2 => Stmt::SetGlobal(self.u16()?, self.expr()?),
                3 => Stmt::InitVar(self.u16()?, self.expr()?),
                4 => Stmt::Call(self.expr()?),
                5 => {
                    let n = self.u32()? as usize;
                    let arms = (0..n).map(|_| Ok((self.expr()?, self.stmts()?))).collect::<Result<_, String>>()?;
                    Stmt::If { arms, otherwise: self.stmts()? }
                }
                6 => Stmt::For { local: self.u16()?, start: self.expr()?, limit: self.expr()?, step: self.expr()?, body: self.stmts()? },
                7 => Stmt::Return(self.expr()?),
                t => return Err(format!("bad statement tag {t}")),
            })
        }
        fn value(&mut self) -> Result<Value, String> {
            Ok(match self.u8()? {
                0 => Value::Nil,
                1 => Value::Bool(self.u8()? != 0),
                2 => Value::Num(f32::from_bits(self.u32()?)),
                3 => {
                    let n = self.u32()? as usize;
                    Value::Str(Arc::from(std::str::from_utf8(self.take(n)?).map_err(|e| e.to_string())?))
                }
                4 => {
                    let n = self.u32()? as usize;
                    Value::List((0..n).map(|_| self.value()).collect::<Result<Vec<_>, _>>()?.into())
                }
                t => return Err(format!("bad value tag {t}")),
            })
        }
        fn expr(&mut self) -> Result<Expr, String> {
            Ok(match self.u8()? {
                0 => Expr::Lit(self.value()?),
                1 => Expr::Local(self.u16()?),
                2 => Expr::Var(self.u16()?),
                3 => Expr::Global(self.u16()?),
                4 => Expr::Not(self.expr_box()?),
                5 => Expr::And(self.expr_box()?, self.expr_box()?),
                6 => Expr::Or(self.expr_box()?, self.expr_box()?),
                7 => {
                    let op = match self.u8()? {
                        0 => CmpOp::Eq,
                        1 => CmpOp::Ne,
                        2 => CmpOp::Lt,
                        3 => CmpOp::Le,
                        4 => CmpOp::Gt,
                        5 => CmpOp::Ge,
                        t => return Err(format!("bad comparison {t}")),
                    };
                    Expr::Cmp(op, self.expr_box()?, self.expr_box()?)
                }
                8 => {
                    let op = if self.u8()? == 1 { ArithOp::Sub } else { ArithOp::Add };
                    Expr::Arith(op, self.expr_box()?, self.expr_box()?)
                }
                9 => Expr::Neg(self.expr_box()?),
                10 => {
                    let func = self.u16()?;
                    let n = self.u32()? as usize;
                    Expr::Api { func, args: (0..n).map(|_| self.expr()).collect::<Result<_, _>>()? }
                }
                11 => Expr::Missing,
                12 => Expr::Index(self.expr_box()?, self.expr_box()?),
                13 => {
                    let n = self.u32()? as usize;
                    Expr::Table((0..n).map(|_| self.expr()).collect::<Result<_, _>>()?)
                }
                t => return Err(format!("bad expression tag {t}")),
            })
        }
    }
}

mod program_one {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(p: &Program, s: S) -> Result<S::Ok, S::Error> {
        let mut out = Vec::new();
        codec::program(p, &mut out);
        s.serialize_bytes(&out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Program, D::Error> {
        let bytes: &[u8] = serde::Deserialize::deserialize(d)?;
        let mut r = codec::In { bytes, at: 0 };
        let p = r.program().map_err(serde::de::Error::custom)?;
        if r.at != bytes.len() {
            return Err(serde::de::Error::custom("bytes after a program"));
        }
        Ok(p)
    }
}

mod program_opt {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(p: &Option<Program>, s: S) -> Result<S::Ok, S::Error> {
        let bytes = p.as_ref().map(|p| {
            let mut out = Vec::new();
            codec::program(p, &mut out);
            out
        });
        serde::Serialize::serialize(&bytes.as_deref().map(serde_bytes_ref), s)
    }

    fn serde_bytes_ref(b: &[u8]) -> Bytes<'_> {
        Bytes(b)
    }

    struct Bytes<'a>(&'a [u8]);
    impl serde::Serialize for Bytes<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_bytes(self.0)
        }
    }

    #[derive(Deserialize)]
    struct Owned<'a>(#[serde(borrow, with = "borrowed")] &'a [u8]);

    mod borrowed {
        use serde::Deserializer;
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<&'de [u8], D::Error> {
            serde::Deserialize::deserialize(d)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Program>, D::Error> {
        let bytes: Option<Owned<'de>> = serde::Deserialize::deserialize(d)?;
        bytes
            .map(|Owned(b)| {
                let mut r = codec::In { bytes: b, at: 0 };
                let p = r.program().map_err(serde::de::Error::custom)?;
                if r.at != b.len() {
                    return Err(serde::de::Error::custom("bytes after a program"));
                }
                Ok(p)
            })
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SKATE3_ASSET_ROOT=<install>/assets`: every exported row builds, survives the binary round trip unchanged, and
    /// its compiled programs are the ones compiling the row's JSON gives.
    #[test]
    #[ignore = "needs challenges.json from setup"]
    fn every_exported_row_round_trips() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let doc: Json = serde_json::from_slice(&std::fs::read(root.join("private/challenges.json")).unwrap()).unwrap();
        let (mut count, mut bytes) = (0, 0);
        for family in ["challenges", "tutorials", "races", "contests", "follow_the_leaders", "own_the_lots"] {
            for v in doc[family].as_array().unwrap() {
                let file = build(family, v).unwrap_or_else(|e| panic!("{}: {e}", v["id"]));
                let encoded = file.encode().unwrap();
                bytes += encoded.len();
                count += 1;
                assert_eq!(ChallengeFile::decode(&encoded).unwrap(), file, "{}", file.id);
            }
        }
        eprintln!("{count} rows, {} KiB", bytes / 1024);
    }

    /// A program with every statement, expression and value kind survives the byte form.
    #[test]
    fn programs_round_trip() {
        let num = |n: f32| Expr::Lit(Value::Num(n));
        let p = Program {
            locals: 2,
            body: vec![
                Stmt::SetLocal(0, Expr::Not(Box::new(Expr::Lit(Value::Nil)))),
                Stmt::SetVar(1, Expr::And(Box::new(Expr::Var(0)), Box::new(Expr::Global(1)))),
                Stmt::SetGlobal(0, Expr::Or(Box::new(Expr::Lit(Value::Bool(true))), Box::new(Expr::Missing))),
                Stmt::InitVar(0, Expr::Table(vec![Expr::Lit(Value::Str("a".into())), Expr::Lit(Value::List(vec![Value::Num(1.5)].into()))])),
                Stmt::Call(Expr::Api { func: 3, args: vec![num(1.0), Expr::Neg(Box::new(num(2.0)))] }),
                Stmt::If {
                    arms: vec![(Expr::Cmp(CmpOp::Ge, Box::new(Expr::Local(0)), Box::new(num(3.0))), vec![Stmt::Return(Expr::Lit(Value::Bool(false)))])],
                    otherwise: vec![Stmt::For { local: 1, start: num(1.0), limit: num(3.0), step: num(1.0), body: vec![Stmt::Call(Expr::Index(Box::new(Expr::Local(1)), Box::new(num(1.0))))] }],
                },
                Stmt::Return(Expr::Arith(ArithOp::Sub, Box::new(Expr::Local(1)), Box::new(num(0.25)))),
            ],
        };
        let mut out = Vec::new();
        codec::program(&p, &mut out);
        let mut r = codec::In { bytes: &out, at: 0 };
        assert_eq!(r.program().unwrap(), p);
        assert_eq!(r.at, out.len());
        let file = ChallengeFile {
            version: VERSION,
            id: "x".into(),
            api: vec!["IsInAir".into()],
            vars: vec![],
            globals: vec![],
            objects: vec![HullObjects { dmos: vec![], scenery: vec![7] }],
            row: Row::Tutorial(Tutorial {
                dmos: Vec::new(),
                start: Start::default(),
                location: Start::default(),
                spawn_offboard: false,
                persistent: true,
                ignore_initial_reposition: None,
                intro: EventList::Events(vec![EventRow { kind: "NIS".into(), args: [Some("t".into()), None], mask: 1 }]),
                outro: EventList::Count(2),
                restart: EventList::default(),
                locators: vec![("a".into(), [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [1.0, 2.0, 3.0, 1.0]])],
                volumes: Vec::new(),
                park_layout: None,
                objectives: ObjectiveSet {
                    rows: vec![Objective {
                        key: "k".into(),
                        condition: p.clone(),
                        points_valid: None,
                        triggers: vec![true, false],
                        activation: 5,
                        failures: vec![SideRow { key: "f".into(), condition: Some(p.clone()), presentation: EventList::Count(1) }],
                        failures_inline: vec![InlineFailure { condition: None, text: Some("t".into()) }],
                        failure_first: true,
                        hints: vec![],
                        title_id: None,
                        title_arg: None,
                        target: 2,
                        completes_all: true,
                        master: true,
                        markers: vec![Marker { key: Marker::hull("tut", "00"), colour: None, matrix: [[1.0; 4]; 4] }],
                        display_in_hud: true,
                        highlight: None,
                    }],
                    unported: vec!["print".into()],
                    flow: [1, 2],
                    requirement: 5,
                },
            }),
        };
        assert_eq!(ChallengeFile::decode(&file.encode().unwrap()).unwrap(), file);
    }
}
