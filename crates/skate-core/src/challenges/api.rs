//! The objective API the translated conditions call (research b840, b841, b864), for one objective's evaluation.
//! Functions are matched by their last name segment (the data mixes `ObjectivePoints.X` and bare `X`). Functions not
//! ported yet return an error, so the condition gives its default, as a failing call does in retail.
use super::objectives::{Context, Objective, State};
use super::predicate::{Api, Error, Value};

pub struct ObjectiveApi<'a> {
    /// The interned API names (index = the program's function index).
    pub names: &'a [String],
    pub objective: &'a Objective,
    pub ctx: Context,
    /// A volume's id from its `DISTRICT|name` string (the game's trigger volumes).
    pub volume: &'a dyn Fn(&str) -> Option<u64>,
    /// The volumes the player is in now (IsInVolume).
    pub inside: &'a [u64],
    /// Every objective's state when the message arrived (Flow.GetObjectiveStatus, GetTotalNumCompletedObjectives).
    pub statuses: &'a [State],
    /// Flow changes the condition asked for, applied to the group after the message's passes [inferred timing].
    pub flow: &'a mut Vec<FlowCommand>,
    pub skater: SkaterFacts,
    /// Tricks completed (landed, announced) this frame (the ThisFrame variants; retail's ended list, b865 §1), as
    /// trick keys.
    pub tricks_this_frame: &'a [u64],
    /// Tricks announced this frame (BeganTrick / BeganTrickGroup; retail's began list, b865 §2).
    pub tricks_began: &'a [u64],
    /// Trick group key -> member trick keys (descendants joined, b863).
    pub trick_groups: &'a std::collections::BTreeMap<u64, std::collections::BTreeSet<u64>>,
    /// A trick or group name to its key (the Attrib hash the data uses).
    pub key: &'a dyn Fn(&str) -> u64,
    /// The movable objects (DMOs) the challenge watches (DMOs.*).
    pub dmos: &'a DmoFacts,
}

/// What the DMOs.* calls read (registration 82323BD4, CS step 2): the player grabbing one, the object types under the
/// skater, and the challenge's movable objects with the challenge volumes each is in this tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DmoFacts {
    /// DMOs.IsGrabbingDMO (82C64960: the player's skater +0x48, byte +0x130).
    pub grabbing: bool,
    /// DMOs.IsOverDMO (82C64EB8 looks for the type in the skater's list at +0x36EC while byte +0x392C is 1): the
    /// EEntityTypes (registration 82C6A9E0: Dumpster 25) of the objects under the skater in the air.
    pub over: Vec<u32>,
    /// DMOs.IsOnDMO: the EEntityType of the dropped object the player skates on (a rail they grind), if any.
    pub on: Option<u32>,
    /// The objects a volume tester can watch, by retail GUID (the mission hull's DMO instance ids).
    pub watched: Vec<WatchedDmo>,
    /// The Object Dropper as the ObjectDropper.* calls read it (film_skpk_univ_01).
    pub dropper: DropperFacts,
}

/// What the ObjectDropper.* calls read (registration 823237E4: each a method of the one dropper object, upvalue 2; its
/// class is not found, so ours answers from our Object Dropper by the names [inferred]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropperFacts {
    /// IsInDropper (+4): the editor is open.
    pub open: bool,
    /// IsInCatalogMode (+8): its catalogue is up.
    pub catalog: bool,
    /// The catalogue id of the item in hand (IsHoldingItemOfModelID, +0x30: the decimal model id is the catalogue id).
    pub held_item: Option<u64>,
    /// GetNumberOfItemsSelected (+0x28): the items in hand (a held group counts each).
    pub selected: u32,
    /// The held item's position, for IsLocatorHeightSimilarToSelectedItem (+0x40).
    pub held_at: Option<[f32; 3]>,
    /// GetSelectedItemTerrainID: the terrain id of the item in hand (a new item has the id it will be placed under), 0
    /// without one.
    pub held_id: u32,
    /// The editor's mode (the lessons ask which screen the player is on): IsInManipulateMode, IsInFreeCamMode,
    /// IsInGroupSelectMode, IsInQuickMenu (the Quick Menu's main page), IsInVisualCustomization (its Style and Colour pages).
    pub manipulate: bool,
    pub free_cam: bool,
    pub group_select: bool,
    pub quick_menu: bool,
    pub visual: bool,
    /// The items under the cursor (free camera: the one highlighted; group select: the group) as (terrain id, catalogue id).
    pub highlighted: Vec<(u32, u64)>,
    /// The terrain pieces a lesson watches: every dropped or spawned item and the one in hand.
    pub pieces: Vec<PieceFact>,
    /// The challenge's named locators (position), for the height test.
    pub locators: Vec<(String, [f32; 3])>,
    /// The angle (degrees) between the turn of the item in hand and each named locator (IsOrientationSimilarToSelectedItem).
    pub locator_turns: Vec<(String, f32)>,
}

/// One terrain piece a lesson watches: its terrain id, the challenge volumes its middle is in and its colour (a
/// `Tuning::colours` index, 0 white).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PieceFact {
    pub id: u32,
    pub inside: Vec<u64>,
    pub tint: u8,
}

/// IsOrientationSimilarToSelectedItem's tolerance (degrees). Retail (`825CD248`): the item's two axes each have a dot product
/// above 0.999 with the locator's [code], an angle of acos(0.999) = 2.56 degrees; ours compares the turn about the vertical.
pub const ORIENTATION_TOLERANCE: f32 = 2.57;
/// IsLocatorHeightSimilarToSelectedItem's tolerance when the script gives none (NOT RETAIL: retail's default is not
/// read).
pub const LOCATOR_HEIGHT_TOLERANCE: f32 = 0.5;

/// The terrain id Terrain.Spawn answers for a spawn point: the locator's name hashed into 2,000,000..8,000,000 (exact in
/// a Lua number; the editor's dropped items are 1,000,000 and up, the layout's pieces their own ids below).
pub fn spawn_terrain_id(locator: &str) -> u32 {
    let hash = locator.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    2_000_000 + hash % 6_000_000
}

/// One movable object of the challenge and the challenge volumes its position is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchedDmo {
    pub guid: u64,
    pub inside: Vec<u64>,
}

/// No movable objects (most challenges).
pub static NO_DMOS: DmoFacts = DmoFacts {
    grabbing: false,
    over: Vec::new(),
    watched: Vec::new(),
    dropper: DropperFacts {
        open: false, catalog: false, held_item: None, selected: 0, held_at: None, held_id: 0, manipulate: false, free_cam: false,
        group_select: false, quick_menu: false, visual: false, highlighted: Vec::new(), pieces: Vec::new(), locators: Vec::new(),
        locator_turns: Vec::new(),
    },
    on: None,
};

/// DMOs.InvalidTesterID (82C649F0 pushes -1).
pub const INVALID_TESTER: f32 = -1.0;

/// A GUID argument: CreateGuid's value (ours: the decimal text it was made from; retail a uint64 userdata) or the text.
fn guid_arg(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Str(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

/// The skater flags ObjectiveLocomotion / Wipeout read this frame (b864 §2.2 / §2.3), from the engine's state, and
/// the player's raw pad values (Input.*: 82C637B8, 82C63310 / 82C63430).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkaterFacts {
    pub in_air: bool,
    pub right_stick_y: f32,
    /// Left, right trigger, 0..1.
    pub triggers: [f32; 2],
    /// The manual held now: (tail, seconds) (Manual.*: 82C646B0 reads the time while the manual flag is set).
    pub manual: Option<(bool, f32)>,
    /// The pump controller's acceleration and whether the last pump was the player's (GetPumpingAcceleration
    /// 82C69588 reads objective +0x4C4, IsLastPumpUserControlled 82C695F0 the scoring state's +0x20+0x144).
    pub pump_acceleration: f32,
    pub last_pump_user: bool,
    /// The rail being ground now: its [spline id, type signature] (Grind.IsGrindingGUID 82C65D88 compares the
    /// argument with grind +0x40 / +0x48).
    pub grind_rail: Option<[u64; 2]>,
    pub in_sequence: bool,
    /// A sequence ended this frame with a clean landing (a banked, not wiped out line).
    pub sequence_completed: bool,
    pub wiping_out: bool,
    /// Wipeout.IsWipeoutOver (82C64890, b967 §1.2): in the bail and the pose output's over flag (+599) set, or the
    /// wipeout's auto-reset started (+0x44 / +0x45, b1026); the game side computes it (`challenge_objectives::wipeout_over`).
    pub wipeout_over: bool,
    /// The body tweak pose the last bail closed in (Hall of Meat P+0x3540; ObjectiveHOM.DidSpecificBodyTweakThisFrame
    /// 82C68880 compares its argument with it).
    pub bail_pose: Option<usize>,
    /// The last closed bail's Hall of Meat total (ObjectiveHOM.GetScore reads the record's P+0x34DC).
    pub bail_score: u32,
    /// The last closed bail's record for the other ObjectiveHOM getters.
    pub bail: crate::hall_of_meat::BailSummary,
    pub off_board: bool,
    pub went_off_board: bool,
    pub went_on_board: bool,
    /// In a grind or slide state (Grind.IsGrinding).
    pub grinding: bool,
    pub on_board: bool,
    /// Wheels on the ground (ground states, not air / grind / on foot).
    pub on_ground: bool,
    /// An air ended this frame without a wipeout (ObjectiveAir.AirCompleted; also the group's AirCompleted message).
    pub air_completed: bool,
    /// ObjectiveAir.GetTimeToGrind (82C65E70, b1013): while a grind is predicted on the center trajectory (air output
    /// +0x1BB), predicted contact time minus time in the air (+0xB4 - +0xB0), else [`NO_GRIND_TIME`].
    pub time_to_grind: f32,
    /// The board adjust now (82BE1AE8 copies the animation attribute packet's value: 1 left, 2 right, 3 up, 4 down,
    /// [`BOARD_ADJUST_UP`] ...), 0 for none (ObjectiveAir.IsDoingSpecificBoardAdjust 82C65FD0).
    pub board_adjust: u32,
    /// Follow the leader (b1006): the player's distance to each AI competitor (competitor 1 first), m; None = not there.
    pub competitor_distances: [Option<f32>; 4],
    /// Half turns of spin so far in this air (score state +0x3018; GetCurrentDegreesOfSpin 82C662E0, b894 §3).
    pub spin_half_turns: u32,
    /// Riding fakie now (Stance.IsFakie 82C63CB0 reads sk.T+0x9B, b894 §6).
    pub fakie: bool,
    /// Riding switch (Stance.IsSwitch, live sk.T+0x9D).
    pub switch: bool,
    /// The skater's stance setting is regular (Stance.IsRegular; IsGoofy is its opposite).
    pub regular: bool,
    /// An online session (ObjectiveGameInfo.IsOnlineGame); false in single player.
    pub online_game: bool,
    /// Left, right bumper held (Input.IsLeft / RightBumperHeld 82C63550 / 82C63628).
    pub bumpers: [bool; 2],
    /// Left, right stick deflection 0..1 (Input.IsLeft / RightStickHeld 82C639E0 / 82C63B48 compare it with the
    /// argument) and the raw right stick X (GetRawRightStickXValue 82C63700).
    pub sticks: [f32; 2],
    pub right_stick_x: f32,
    /// The skater's speed, m/s (ObjectiveLocomotion.GetSpeed) [inferred: the center of mass speed].
    pub speed: f32,
    /// The current manual's distance, m (Manual.ManualDistance 82C64368 reads sk.P+0x3C) [inferred: ours integrates
    /// the speed while the manual is held].
    pub manual_distance: f32,
    /// The running line's score (sk.P+0x6C) and the line that ended clean this frame, 0 otherwise
    /// (GetFinishedSequenceScore 82C65060 reads +0x6C while the SequenceCompleted flag is set).
    pub sequence_score: i32,
    pub finished_sequence_score: i32,
    /// AnywherePhoto.HasUserPlacedPhotographer / GetDistanceToPhotographer (82C61C58 / 82C61CC0, b1057): placed, and
    /// the player's root distance to the spot ([`super::photographer::NOT_PLACED`] when not placed).
    pub photographer_placed: bool,
    pub photographer_distance: f32,
    /// ObjectiveHOM.DidPushOffThisFrame / GetPushOffScore (82C68F60 / 82C68FF0, b1059): a push-off this evaluation
    /// (pose output +605) and its score (+588, read live).
    pub push_off: bool,
    pub push_off_score: f32,
    /// Gesture.IsGesturing (hom_indu_03): the skater record's gesture index (+0xBC) is not 37, "none" (doc 42).
    pub gesturing: bool,
}

impl Default for SkaterFacts {
    fn default() -> Self {
        Self {
            in_air: false, right_stick_y: 0.0, triggers: [0.0; 2], manual: None, pump_acceleration: 0.0, last_pump_user: false,
            grind_rail: None, in_sequence: false, sequence_completed: false, wiping_out: false, wipeout_over: false, bail_pose: None, bail_score: 0, bail: crate::hall_of_meat::BailSummary::default(), off_board: false,
            went_off_board: false, went_on_board: false, grinding: false, on_board: false, on_ground: false,
            air_completed: false, time_to_grind: NO_GRIND_TIME, board_adjust: 0, competitor_distances: [None; 4],
            spin_half_turns: 0, fakie: false, switch: false, regular: true, online_game: false, bumpers: [false; 2], sticks: [0.0; 2], right_stick_x: 0.0, speed: 0.0,
            manual_distance: 0.0, sequence_score: 0, finished_sequence_score: 0, photographer_placed: false,
            photographer_distance: super::photographer::NOT_PLACED, push_off: false, push_off_score: 0.0,
            gesturing: false,
        }
    }
}

/// GetTimeToGrind without a predicted grind (DAT_8206D108 = FLT_MAX, b1013 / b277).
pub const NO_GRIND_TIME: f32 = f32::MAX;
pub const BOARD_ADJUST_LEFT: u32 = 1;
pub const BOARD_ADJUST_RIGHT: u32 = 2;
pub const BOARD_ADJUST_UP: u32 = 3;
pub const BOARD_ADJUST_DOWN: u32 = 4;

/// Flow.ActivateObjective / DeactivateObjective / ResetObjective by 0-based objective index (b864 §2.5).
#[derive(Clone, Debug, PartialEq)]
pub enum FlowCommand {
    Activate(usize),
    Deactivate(usize),
    Reset(usize),
    /// Reset.ResetAllObjectives (82C63FC0 -> 82C6F430): every objective fully reset and inactive.
    ResetAll,
    /// Reset.FailAllObjectives (82C64030, b864): every objective not inactive becomes failed (0x10).
    FailAll,
    /// ObjectivePoints.AwardSequencePointsImmediately (82C653D0 sets obj+0xF88): after the evaluation the objective
    /// gains the running line's score once (82C752A8, b894 §4).
    AwardImmediately { score: i32 },
    /// ObjectiveGameInfo.SetFractionValue (82C69418): the current objective's HUD counter (+0x508), one argument rounded
    /// to an int (default 0); the total is the objective's FractionTotal.
    Fraction(i32),
    /// Leader.AddFollowIndicator / RemoveFollowIndicator: the trail over the leader (b1006 / b566 style trail_follow).
    /// Retail adds {competitor, kind 0, active} to the indicator manager's actor list (82D4F470 via 82C6CC00), which the
    /// render side draws as a `trail_skatewith` ribbon (82D4FAD0, 827AEC80).
    FollowIndicator { competitor: u32, on: bool },
    /// ObjectDropper.SetCatalogFilter(list of model ids) (+0x20): the catalogue lists only those items.
    CatalogFilter(Vec<u64>),
    /// ObjectDropper.SetCachedOrientation(locator) (+0x24): an item taken from the catalogue faces the locator's way.
    CachedOrientation(String),
    /// Terrain.Spawn(model, locator) (the id it answered): a park piece of that catalogue item at the locator.
    Spawn { id: u32, model: u64, locator: String },
    /// Terrain.Lock / Unlock(id): the piece can (not) be picked up in the editor.
    LockPiece { id: u32, lock: bool },
    /// Terrain.LockTerrainPiecesInVolume(volume[, lock]): the park pieces standing in the volume.
    LockVolume { volume: u64, lock: bool },
    /// Terrain.UnlockTerrain: every piece free again.
    UnlockAll,
    /// Terrain.CullTerrainPiecesInVolume(volume): the park pieces standing in the volume are removed.
    Cull { volume: u64 },
    /// The presentation's ClearDMOsWithinVolume(volume): the dynamic props standing in the volume are removed.
    ClearProps { volume: u64 },
}

/// The functions this API answers (last name segment). A group whose programs call anything else does not run:
/// an unported call errors, and an erroring completion condition defaults to true (retail), so it would complete
/// at once.
pub const PORTED: &[&str] = &["IsGesturing", "GetBoneState", "DidPushOffThisFrame", "GetPushOffScore", "HasUserPlacedPhotographer", "GetDistanceToPhotographer", "NumUniqueTrickDone", "GetCurrentDegreesOfSpin", "GetDegreesOfSpin", "IsFakie", "GetNumBodyFlips", "IsSwitch", "IsRegular", "IsGoofy", "IsOnlineGame", "FailAllObjectives", "IsLeftBumperHeld", "IsRightBumperHeld", "IsLeftStickHeld", "IsRightStickHeld", "GetRawRightStickXValue", "GetSpeed", "ManualDistance", "GetSequencePoints", "GetFinishedSequenceScore", "AwardSequencePointsImmediately", "print", "GetNumDMOsHit", "IsWipeoutOver", "ResetAllObjectives", "DidSpecificBodyTweakThisFrame", "GetScore", "GetWipeoutDuration", "GetNumVehiclesHit", "GetNumPedestriansHit", "GetNumBonesAtDamageLevel", "GetNumBonesGTOEDamageLevel", "GetDistanceToNearestAISkater", "GetDistanceToSkater", "AddFollowIndicator", "RemoveFollowIndicator","BeganTrick", "BeganTrickGroup", "GetTimeToGrind", "IsDoingSpecificBoardAdjust", "EnteredVolume", "IsInVolume", "IsSequenceNewlyCompletePoints", "GetGroupAccumulatedPoints",
    "GetGroupPointsRequirement", "GetAccumulatedPoints", "ActivateObjective", "DeactivateObjective", "ResetObjective",
    "GetObjectiveStatus", "GetTotalNumCompletedObjectives", "IsInSequence", "SequenceCompleted", "IsWipingOut",
    "IsOffBoard", "WentOffBoard", "WentOnBoard", "JustUsedSessionMarker", "JustSetSessionMarker", "SetFractionValue",
    "DidSpecificTrick", "DidSpecificTrickGroup", "DidSpecificTrickThisFrame", "DidSpecificTrickGroupThisFrame",
    "GetNumTricksDoneInTrickGroup", "IsGrinding", "IsOnBoard", "IsOnGround", "AirCompleted", "IsInAir",
    "GetRawRightStickYValue", "IsLeftTriggerHeld", "IsRightTriggerHeld", "TailManualTime", "NoseManualTime",
    "ManualTime", "IsManualing", "IsNoseManualing", "IsTailManualing", "GetNumPushes", "GetPumpingAcceleration", "IsLastPumpUserControlled", "IsGrindingGUID",
    "CreateGuid", "InvalidTesterID", "AddDMOVolumeTester", "ReleaseDMOVolumeTester", "IsDMOTesterReady", "IsDMOInVolume", "IsGrabbingDMO",
    "IsOverDMO", "IsInDropper", "IsInCatalogMode", "SetCatalogFilter", "SetCachedOrientation", "GetNumberOfItemsSelected",
    "IsHoldingItemOfModelID", "IsLocatorHeightSimilarToSelectedItem", "GetSelectedItemTerrainID",
    "IsHighlightingItemOfModelID", "GetHighlightedItemTerrainID", "GetNumberOfItemsHighlighted", "IsInManipulateMode", "IsInGroupSelectMode",
    "IsInQuickMenu", "IsInVisualCustomization", "IsInFreeCamMode", "IsOrientationSimilarToSelectedItem", "GetSelectedItemObjectID",
    "CullTerrainPiecesInVolume", "GetTintColour", "Lock", "Unlock", "LockTerrainPiecesInVolume", "Spawn", "UnlockTerrain",
    "IsOnDMO", "IsTemporaryDMOInVolume", "GetGuid", "GetSharedVars",
    "GetLastGrindLength", "GetTotalGrindLength", "GetMaxGrindLengthInSequence", "GetTotalGrindLengthInSequence", "DidSpecificGrind", "DidAchievement"];

/// A terrain id argument (a Lua number).
fn terrain_id(v: Option<&Value>) -> Option<u32> {
    match v {
        Some(Value::Num(n)) if *n >= 0.0 => Some(*n as u32),
        _ => None,
    }
}

/// A volume argument: its name (looked up) or its id as decimal text or a number.
fn volume_arg(v: Option<&Value>, lookup: &dyn Fn(&str) -> Option<u64>) -> Option<u64> {
    match v {
        Some(Value::Str(v)) => lookup(v).or_else(|| v.trim().parse().ok()),
        Some(Value::Num(n)) => Some(*n as u64),
        _ => None,
    }
}

/// Two catalogue ids of one model: the id itself or its template's (`2C70_1703_…` the item, `2C70_1707_…` the model).
pub fn same_model(item: u64, model: u64) -> bool {
    item == model || (item >> 32 == 0x2C70_1703 && model >> 32 == 0x2C70_1707 && item & 0xFFFF_FFFF == model & 0xFFFF_FFFF)
}

/// A model id argument: the decimal text of the catalogue id (`"523590938363651"` is `0001DC3403E38703`).
fn model_id(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Str(s)) => s.trim().parse().ok(),
        Some(Value::Num(n)) if *n >= 0.0 => Some(*n as u64),
        _ => None,
    }
}

fn name_arg(args: &[Value]) -> Result<&str, Error> {
    match args.first() {
        Some(Value::Str(s)) => Ok(s.as_ref()),
        _ => Err(Error::Type("a trick or group name")),
    }
}

fn index(args: &[Value]) -> Result<usize, Error> {
    match args.first() {
        Some(Value::Num(n)) if *n >= 0.0 => Ok(*n as usize),
        _ => Err(Error::Type("an objective index")),
    }
}

pub fn ported(name: &str) -> bool {
    PORTED.contains(&name.rsplit('.').next().unwrap_or(name))
}

fn num(n: i32) -> Value {
    Value::Num(n as f32)
}

fn num_f(n: f32) -> Value {
    Value::Num(n)
}

/// skate_vita (performance, Phase 5 C2): the ported functions as an enum, so a host can resolve its programs' API
/// names once ([`Func::of`]) and call [`ObjectiveApi::call_func`] without comparing names on every call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    GetNumBodyFlips,
    IsSwitch,
    IsRegular,
    IsGoofy,
    IsOnlineGame,
    FailAllObjectives,
    GetLastGrindLength,
    GetTotalGrindLength,
    GetMaxGrindLengthInSequence,
    GetTotalGrindLengthInSequence,
    DidSpecificGrind,
    DidAchievement,
    GetDistanceToNearestAISkater,
    GetDistanceToSkater,
    NumUniqueTrickDone,
    GetBoneState,
    DidPushOffThisFrame,
    IsGesturing,
    GetPushOffScore,
    HasUserPlacedPhotographer,
    GetDistanceToPhotographer,
    AddFollowIndicator,
    RemoveFollowIndicator,
    BeganTrick,
    BeganTrickGroup,
    GetTimeToGrind,
    IsDoingSpecificBoardAdjust,
    EnteredVolume,
    IsInVolume,
    IsSequenceNewlyCompletePoints,
    GetGroupAccumulatedPoints,
    GetGroupPointsRequirement,
    GetAccumulatedPoints,
    ActivateObjective,
    DeactivateObjective,
    ResetObjective,
    GetObjectiveStatus,
    GetTotalNumCompletedObjectives,
    IsInSequence,
    SequenceCompleted,
    IsWipingOut,
    IsOffBoard,
    WentOffBoard,
    WentOnBoard,
    JustUsedSessionMarker,
    JustSetSessionMarker,
    SetFractionValue,
    DidSpecificTrick,
    DidSpecificTrickGroup,
    DidSpecificTrickThisFrame,
    DidSpecificTrickGroupThisFrame,
    GetNumTricksDoneInTrickGroup,
    IsGrinding,
    IsOnBoard,
    IsOnGround,
    AirCompleted,
    IsInAir,
    GetRawRightStickYValue,
    IsLeftTriggerHeld,
    IsRightTriggerHeld,
    TailManualTime,
    NoseManualTime,
    ManualTime,
    IsManualing,
    IsNoseManualing,
    IsTailManualing,
    GetNumPushes,
    GetPumpingAcceleration,
    IsLastPumpUserControlled,
    IsGrindingGUID,
    // Phase 5 pin 91e1d53e: Hall of Meat and ResetAllObjectives.
    ResetAllObjectives,
    IsWipeoutOver,
    DidSpecificBodyTweakThisFrame,
    /// ObjectiveHOM.GetScore (only under that class: other GetScore calls are not ported).
    HomGetScore,
    GetWipeoutDuration,
    GetNumVehiclesHit,
    GetNumPedestriansHit,
    GetNumDMOsHit,
    GetNumBonesAtDamageLevel,
    GetNumBonesGTOEDamageLevel,
    // Phase 5 pin f850698f: the spin, stance, input, speed and line-score calls.
    GetCurrentDegreesOfSpin,
    GetDegreesOfSpin,
    IsFakie,
    IsLeftBumperHeld,
    IsRightBumperHeld,
    IsLeftStickHeld,
    IsRightStickHeld,
    GetRawRightStickXValue,
    GetSpeed,
    ManualDistance,
    GetSequencePoints,
    GetFinishedSequenceScore,
    AwardSequencePointsImmediately,
    /// Lua print: a debug line in the data, no effect.
    Print,
    // Phase 5 CS: the start chain's moving tutorial (film_univ_09).
    CreateGuid,
    InvalidTesterID,
    AddDMOVolumeTester,
    ReleaseDMOVolumeTester,
    IsDMOTesterReady,
    IsDMOInVolume,
    IsInDropper,
    IsInCatalogMode,
    SetCatalogFilter,
    SetCachedOrientation,
    GetNumberOfItemsSelected,
    IsHoldingItemOfModelID,
    IsLocatorHeightSimilarToSelectedItem,
    GetSelectedItemTerrainID,
    /// Terrain.IsInVolume(terrain id, volume) (+0x2C), not the trigger IsInVolume of the same last name.
    TerrainIsInVolume,
    IsHighlightingItemOfModelID,
    GetHighlightedItemTerrainID,
    GetNumberOfItemsHighlighted,
    IsInManipulateMode,
    IsInGroupSelectMode,
    IsInQuickMenu,
    IsInVisualCustomization,
    IsInFreeCamMode,
    IsOrientationSimilarToSelectedItem,
    GetSelectedItemObjectID,
    CullTerrainPiecesInVolume,
    GetTintColour,
    TerrainLock,
    TerrainUnlock,
    LockTerrainPiecesInVolume,
    TerrainSpawn,
    UnlockTerrain,
    IsOnDMO,
    IsTemporaryDMOInVolume,
    /// Dmo.GetGuid(handle): the handle is the guid.
    DmoGetGuid,
    /// WorldScripting.GetSharedVars(guid): the lesson's hull objects as dmoHandle1, 2, ... (a list indexed by name).
    GetSharedVars,
    IsGrabbingDMO,
    IsOverDMO,
}

impl Func {
    /// The function a program's API name calls (its last name segment, as [`ported`] reads it); None if not ported.
    pub fn of(name: &str) -> Option<Func> {
        match name {
            "Terrain.IsInVolume" => return Some(Func::TerrainIsInVolume),
            "Terrain.Lock" => return Some(Func::TerrainLock),
            "Terrain.Unlock" => return Some(Func::TerrainUnlock),
            "Terrain.Spawn" => return Some(Func::TerrainSpawn),
            _ => {}
        }
        let short = name.rsplit('.').next().unwrap_or(name);
        Some(match short {
            "GetLastGrindLength" => Func::GetLastGrindLength,
            "GetTotalGrindLength" => Func::GetTotalGrindLength,
            "GetMaxGrindLengthInSequence" => Func::GetMaxGrindLengthInSequence,
            "GetTotalGrindLengthInSequence" => Func::GetTotalGrindLengthInSequence,
            "DidSpecificGrind" => Func::DidSpecificGrind,
            "DidAchievement" => Func::DidAchievement,
            "GetDistanceToNearestAISkater" => Func::GetDistanceToNearestAISkater,
            "NumUniqueTrickDone" => Func::NumUniqueTrickDone,
            "GetBoneState" => Func::GetBoneState,
            "DidPushOffThisFrame" => Func::DidPushOffThisFrame,
            "IsGesturing" => Func::IsGesturing,
            "GetPushOffScore" => Func::GetPushOffScore,
            "HasUserPlacedPhotographer" => Func::HasUserPlacedPhotographer,
            "GetDistanceToPhotographer" => Func::GetDistanceToPhotographer,
            "GetDistanceToSkater" => Func::GetDistanceToSkater,
            "AddFollowIndicator" => Func::AddFollowIndicator,
            "RemoveFollowIndicator" => Func::RemoveFollowIndicator,
            "BeganTrick" => Func::BeganTrick,
            "BeganTrickGroup" => Func::BeganTrickGroup,
            "GetTimeToGrind" => Func::GetTimeToGrind,
            "IsDoingSpecificBoardAdjust" => Func::IsDoingSpecificBoardAdjust,
            "EnteredVolume" => Func::EnteredVolume,
            "IsInVolume" => Func::IsInVolume,
            "IsSequenceNewlyCompletePoints" => Func::IsSequenceNewlyCompletePoints,
            "GetGroupAccumulatedPoints" => Func::GetGroupAccumulatedPoints,
            "GetGroupPointsRequirement" => Func::GetGroupPointsRequirement,
            "GetAccumulatedPoints" => Func::GetAccumulatedPoints,
            "ActivateObjective" => Func::ActivateObjective,
            "DeactivateObjective" => Func::DeactivateObjective,
            "ResetObjective" => Func::ResetObjective,
            "GetObjectiveStatus" => Func::GetObjectiveStatus,
            "GetTotalNumCompletedObjectives" => Func::GetTotalNumCompletedObjectives,
            "IsInSequence" => Func::IsInSequence,
            "SequenceCompleted" => Func::SequenceCompleted,
            "IsWipingOut" => Func::IsWipingOut,
            "IsOffBoard" => Func::IsOffBoard,
            "WentOffBoard" => Func::WentOffBoard,
            "WentOnBoard" => Func::WentOnBoard,
            "JustUsedSessionMarker" => Func::JustUsedSessionMarker,
            "JustSetSessionMarker" => Func::JustSetSessionMarker,
            "SetFractionValue" => Func::SetFractionValue,
            "DidSpecificTrick" => Func::DidSpecificTrick,
            "DidSpecificTrickGroup" => Func::DidSpecificTrickGroup,
            "DidSpecificTrickThisFrame" => Func::DidSpecificTrickThisFrame,
            "DidSpecificTrickGroupThisFrame" => Func::DidSpecificTrickGroupThisFrame,
            "GetNumTricksDoneInTrickGroup" => Func::GetNumTricksDoneInTrickGroup,
            "IsGrinding" => Func::IsGrinding,
            "IsOnBoard" => Func::IsOnBoard,
            "IsOnGround" => Func::IsOnGround,
            "AirCompleted" => Func::AirCompleted,
            "IsInAir" => Func::IsInAir,
            "GetRawRightStickYValue" => Func::GetRawRightStickYValue,
            "IsLeftTriggerHeld" => Func::IsLeftTriggerHeld,
            "IsRightTriggerHeld" => Func::IsRightTriggerHeld,
            "TailManualTime" => Func::TailManualTime,
            "NoseManualTime" => Func::NoseManualTime,
            "ManualTime" => Func::ManualTime,
            "IsManualing" => Func::IsManualing,
            "IsNoseManualing" => Func::IsNoseManualing,
            "IsTailManualing" => Func::IsTailManualing,
            "GetNumPushes" => Func::GetNumPushes,
            "GetPumpingAcceleration" => Func::GetPumpingAcceleration,
            "IsLastPumpUserControlled" => Func::IsLastPumpUserControlled,
            "IsGrindingGUID" => Func::IsGrindingGUID,
            "ResetAllObjectives" => Func::ResetAllObjectives,
            "IsWipeoutOver" => Func::IsWipeoutOver,
            "DidSpecificBodyTweakThisFrame" => Func::DidSpecificBodyTweakThisFrame,
            "GetScore" if name.starts_with("ObjectiveHOM.") => Func::HomGetScore,
            "GetWipeoutDuration" => Func::GetWipeoutDuration,
            "GetNumVehiclesHit" => Func::GetNumVehiclesHit,
            "GetNumPedestriansHit" => Func::GetNumPedestriansHit,
            "GetNumDMOsHit" => Func::GetNumDMOsHit,
            "GetNumBonesAtDamageLevel" => Func::GetNumBonesAtDamageLevel,
            "GetNumBonesGTOEDamageLevel" => Func::GetNumBonesGTOEDamageLevel,
            "GetCurrentDegreesOfSpin" => Func::GetCurrentDegreesOfSpin,
            "GetDegreesOfSpin" => Func::GetDegreesOfSpin,
            "IsFakie" => Func::IsFakie,
            "GetNumBodyFlips" => Func::GetNumBodyFlips,
            "IsSwitch" => Func::IsSwitch,
            "IsRegular" => Func::IsRegular,
            "IsGoofy" => Func::IsGoofy,
            "IsOnlineGame" => Func::IsOnlineGame,
            "FailAllObjectives" => Func::FailAllObjectives,
            "IsLeftBumperHeld" => Func::IsLeftBumperHeld,
            "IsRightBumperHeld" => Func::IsRightBumperHeld,
            "IsLeftStickHeld" => Func::IsLeftStickHeld,
            "IsRightStickHeld" => Func::IsRightStickHeld,
            "GetRawRightStickXValue" => Func::GetRawRightStickXValue,
            "GetSpeed" => Func::GetSpeed,
            "ManualDistance" => Func::ManualDistance,
            "GetSequencePoints" => Func::GetSequencePoints,
            "GetFinishedSequenceScore" => Func::GetFinishedSequenceScore,
            "AwardSequencePointsImmediately" => Func::AwardSequencePointsImmediately,
            "print" => Func::Print,
            "CreateGuid" => Func::CreateGuid,
            "InvalidTesterID" => Func::InvalidTesterID,
            "AddDMOVolumeTester" => Func::AddDMOVolumeTester,
            "ReleaseDMOVolumeTester" => Func::ReleaseDMOVolumeTester,
            "IsDMOTesterReady" => Func::IsDMOTesterReady,
            "IsDMOInVolume" => Func::IsDMOInVolume,
            "IsGrabbingDMO" => Func::IsGrabbingDMO,
            "IsOverDMO" => Func::IsOverDMO,
            "IsInDropper" => Func::IsInDropper,
            "IsInCatalogMode" => Func::IsInCatalogMode,
            "SetCatalogFilter" => Func::SetCatalogFilter,
            "SetCachedOrientation" => Func::SetCachedOrientation,
            "GetNumberOfItemsSelected" => Func::GetNumberOfItemsSelected,
            "IsHoldingItemOfModelID" => Func::IsHoldingItemOfModelID,
            "IsLocatorHeightSimilarToSelectedItem" => Func::IsLocatorHeightSimilarToSelectedItem,
            "GetSelectedItemTerrainID" => Func::GetSelectedItemTerrainID,
            "IsHighlightingItemOfModelID" => Func::IsHighlightingItemOfModelID,
            "GetHighlightedItemTerrainID" => Func::GetHighlightedItemTerrainID,
            "GetNumberOfItemsHighlighted" => Func::GetNumberOfItemsHighlighted,
            "IsInManipulateMode" => Func::IsInManipulateMode,
            "IsInGroupSelectMode" => Func::IsInGroupSelectMode,
            "IsInQuickMenu" => Func::IsInQuickMenu,
            "IsInVisualCustomization" => Func::IsInVisualCustomization,
            "IsInFreeCamMode" => Func::IsInFreeCamMode,
            "IsOrientationSimilarToSelectedItem" => Func::IsOrientationSimilarToSelectedItem,
            "GetSelectedItemObjectID" => Func::GetSelectedItemObjectID,
            "CullTerrainPiecesInVolume" => Func::CullTerrainPiecesInVolume,
            "GetTintColour" => Func::GetTintColour,
            "LockTerrainPiecesInVolume" => Func::LockTerrainPiecesInVolume,
            "UnlockTerrain" => Func::UnlockTerrain,
            "IsOnDMO" => Func::IsOnDMO,
            "IsTemporaryDMOInVolume" => Func::IsTemporaryDMOInVolume,
            "GetGuid" => Func::DmoGetGuid,
            "GetSharedVars" => Func::GetSharedVars,
            _ => return None,
        })
    }
}

/// [`ObjectiveApi`] answering by pre-resolved functions (`funcs[i]` for the program's API index i; None = unported,
/// which errors as [`Api::call`] does).
pub struct Resolved<'a, 'b> {
    pub api: &'a mut ObjectiveApi<'b>,
    pub funcs: &'a [Option<Func>],
}

impl Api for Resolved<'_, '_> {
    fn call(&mut self, func: u16, args: &[Value]) -> Result<Value, Error> {
        match self.funcs.get(func as usize).copied().flatten() {
            Some(f) => self.api.call_func(f, args),
            None => self.api.call(func, args),
        }
    }
}

impl Api for ObjectiveApi<'_> {
    fn call(&mut self, func: u16, args: &[Value]) -> Result<Value, Error> {
        let name = self.names.get(func as usize).map(String::as_str).unwrap_or("");
        let Some(resolved) = Func::of(name) else { return Err(Error::Api(format!("{name} is not ported"))) };
        self.call_func(resolved, args)
    }
}

impl ObjectiveApi<'_> {
    /// The watched object a tester number names.
    fn tester(&self, v: Option<&Value>) -> Option<&WatchedDmo> {
        match v {
            Some(Value::Num(n)) if *n >= 0.0 => self.dmos.watched.get(*n as usize),
            _ => None,
        }
    }

    /// One API function, already resolved ([`Func::of`]); [`Api::call`] resolves the name first.
    pub fn call_func(&mut self, func: Func, args: &[Value]) -> Result<Value, Error> {
        Ok(match func {
            // EnteredVolume(world id, "DISTRICT|name"), 82C65438: the volumes entered while active or held at the
            // activation (obj+0x6A0). `EnteredVolumeInCurrentSequence` (82C654F8, +0x8D8) is a function of its own that
            // no row calls.
            Func::EnteredVolume => {
                let Some(Value::Str(volume)) = args.get(1) else { return Err(Error::Type("EnteredVolume needs a volume name")) };
                let Some(id) = (self.volume)(volume) else { return Ok(Value::Bool(false)) };
                Value::Bool(self.objective.records.entered.contains(&id))
            }
            // IsInVolume(world id, "DISTRICT|name"): the player is in it now (b864 §4).
            Func::IsInVolume => {
                let Some(Value::Str(volume)) = args.get(1) else { return Err(Error::Type("IsInVolume needs a volume name")) };
                Value::Bool((self.volume)(volume).is_some_and(|id| self.inside.contains(&id)))
            }
            // 82C652A0: context +8 and +9.
            Func::IsSequenceNewlyCompletePoints => Value::Bool(self.ctx.sequence && self.ctx.newly_complete),
            Func::GetGroupAccumulatedPoints => num(self.ctx.group_points),
            Func::GetGroupPointsRequirement => num(self.ctx.requirement),
            Func::GetAccumulatedPoints => num(self.objective.points),
            // 82C69DE8 (b953): the group's committed unique tricks plus the last clean line's candidate.
            Func::NumUniqueTrickDone => num(self.ctx.unique_tricks),
            // 82C68560 (b1059): the bone's damage level (-1 none, 0..5 EDamageLevel) of the bail record; ours: the last
            // closed bail's levels [inferred: retail reads the record live]. An index outside the 25 bones reads -1.
            Func::GetBoneState => num(index(args).ok().and_then(|i| self.skater.bail.levels.get(i)).map_or(-1, |l| i32::from(*l))),
            Func::DidPushOffThisFrame => Value::Bool(self.skater.push_off),
            Func::IsGesturing => Value::Bool(self.skater.gesturing),
            Func::GetPushOffScore => Value::Num(self.skater.push_off_score),
            Func::HasUserPlacedPhotographer => Value::Bool(self.skater.photographer_placed),
            Func::GetDistanceToPhotographer => Value::Num(if self.skater.photographer_placed { self.skater.photographer_distance } else { super::photographer::NOT_PLACED }),
            // 82C630A0: true for an inactive, armed or active objective (an inactive one activates).
            Func::ActivateObjective => {
                let i = index(args)?;
                let ok = matches!(self.statuses.get(i), Some(State::Inactive | State::Armed | State::Active));
                if ok {
                    self.flow.push(FlowCommand::Activate(i));
                }
                Value::Bool(ok)
            }
            Func::DeactivateObjective => {
                self.flow.push(FlowCommand::Deactivate(index(args)?));
                Value::Nil
            }
            Func::ResetObjective => {
                self.flow.push(FlowCommand::Reset(index(args)?));
                Value::Nil
            }
            // Reset.ResetAllObjectives (82C63FC0 -> 82C6F430): every objective fully reset and inactive.
            Func::ResetAllObjectives => {
                self.flow.push(FlowCommand::ResetAll);
                Value::Nil
            }
            Func::FailAllObjectives => {
                self.flow.push(FlowCommand::FailAll);
                Value::Nil
            }
            Func::IsWipeoutOver => Value::Bool(self.skater.wipeout_over),
            Func::DidSpecificBodyTweakThisFrame => Value::Bool(self.skater.bail_pose == Some(index(args)?)),
            Func::HomGetScore => num(self.skater.bail_score as i32),
            // the ObjectiveHOM record getters of the last closed bail (b880 §3)
            Func::GetWipeoutDuration => Value::Num(self.skater.bail.duration),
            Func::GetNumVehiclesHit => num(self.skater.bail.vehicles as i32),
            Func::GetNumPedestriansHit => num(self.skater.bail.peds as i32),
            Func::GetNumDMOsHit => num(self.skater.bail.objects as i32),
            Func::GetNumBonesAtDamageLevel => num(self.skater.bail.bones_at(index(args)? as i8) as i32),
            Func::GetNumBonesGTOEDamageLevel => num(self.skater.bail.bones_at_least(index(args)? as i8) as i32),
            // b894 §3: the live half turns as degrees; the last clean air's spin while active (obj+0x470).
            Func::GetCurrentDegreesOfSpin => num((self.skater.spin_half_turns * 180) as i32),
            Func::GetDegreesOfSpin => num(self.objective.records.air_spin_degrees as i32),
            Func::IsFakie => Value::Bool(self.skater.fakie),
            // b894 §3 / §6: the last clean air's body flips (obj+0x474); riding switch (live sk.T+0x9D); the stance setting
            // (IsRegular / IsGoofy 82C63DD0 / 82C63EA0), not the riding stance.
            Func::GetNumBodyFlips => num(self.objective.records.air_body_flips as i32),
            Func::IsSwitch => Value::Bool(self.skater.switch),
            Func::IsRegular => Value::Bool(self.skater.regular),
            Func::IsGoofy => Value::Bool(!self.skater.regular),
            // ObjectiveGameInfo.IsOnlineGame (82C69390): the session's online flag.
            Func::IsOnlineGame => Value::Bool(self.skater.online_game),
            Func::IsLeftBumperHeld => Value::Bool(self.skater.bumpers[0]),
            Func::IsRightBumperHeld => Value::Bool(self.skater.bumpers[1]),
            Func::IsLeftStickHeld | Func::IsRightStickHeld => {
                let threshold = match args.first() { Some(Value::Num(t)) => *t, _ => 0.0 };
                Value::Bool(self.skater.sticks[usize::from(func == Func::IsRightStickHeld)] >= threshold)
            }
            Func::GetRawRightStickXValue => num_f(self.skater.right_stick_x),
            Func::GetSpeed => num_f(self.skater.speed),
            Func::ManualDistance => num_f(self.skater.manual.map_or(0.0, |_| self.skater.manual_distance)),
            // obj+0x2B8: the last clean line's score while active, 0 from the next line's begin (82C64FE0).
            Func::GetSequencePoints => num(self.objective.records.sequence_points),
            Func::GetFinishedSequenceScore => num(self.skater.finished_sequence_score),
            Func::GetLastGrindLength => num_f(self.objective.records.last_grind_length),
            Func::GetTotalGrindLength => num_f(self.objective.records.total_grind_length),
            Func::GetMaxGrindLengthInSequence => num_f(self.objective.records.max_grind_in_sequence),
            Func::GetTotalGrindLengthInSequence => num_f(self.objective.records.total_grind_in_sequence),
            Func::AwardSequencePointsImmediately => {
                // 82C653D0: obj+0xF88 = OptBoolean(1, false); no argument awards nothing.
                if matches!(args.first(), Some(Value::Bool(true))) {
                    self.flow.push(FlowCommand::AwardImmediately { score: self.skater.sequence_score });
                }
                Value::Nil
            }
            Func::Print => Value::Nil,
            Func::GetObjectiveStatus => self.statuses.get(index(args)?).map_or(Value::Nil, |s| num(*s as i32)),
            Func::GetTotalNumCompletedObjectives => num(self.statuses.iter().filter(|s| **s == State::Complete).count() as i32),
            Func::IsInSequence => Value::Bool(self.skater.in_sequence),
            Func::SequenceCompleted => Value::Bool(self.skater.sequence_completed),
            Func::IsWipingOut => Value::Bool(self.skater.wiping_out),
            Func::IsOffBoard => Value::Bool(self.skater.off_board),
            Func::WentOffBoard => Value::Bool(self.skater.went_off_board),
            Func::WentOnBoard => Value::Bool(self.skater.went_on_board),
            Func::IsGrinding => Value::Bool(self.skater.grinding),
            Func::IsOnBoard => Value::Bool(self.skater.on_board),
            Func::IsOnGround => Value::Bool(self.skater.on_ground),
            Func::AirCompleted => Value::Bool(self.skater.air_completed),
            Func::IsInAir => Value::Bool(self.skater.in_air),
            // The raw value as our pad reports it (up positive); retail's sign is in 8255E010, not read [inferred].
            Func::GetRawRightStickYValue => Value::Num(self.skater.right_stick_y),
            // Seconds the current manual of that kind has been held, 0 otherwise [inferred: retail's per-trick time].
            Func::TailManualTime => num_f(self.skater.manual.filter(|m| m.0).map_or(0.0, |m| m.1)),
            Func::NoseManualTime => num_f(self.skater.manual.filter(|m| !m.0).map_or(0.0, |m| m.1)),
            Func::ManualTime => num_f(self.skater.manual.map_or(0.0, |m| m.1)),
            // 82C64230 / 82C643F0 / 82C645F0 (research b894, b953): the manual distance is above 0, the nose / tail bit
            // picks the side. Ours measures the manual's time, so the first held tick differs [inferred].
            Func::IsManualing => Value::Bool(self.skater.manual.is_some_and(|m| m.1 > 0.0)),
            Func::IsNoseManualing => Value::Bool(self.skater.manual.is_some_and(|m| !m.0 && m.1 > 0.0)),
            Func::IsTailManualing => Value::Bool(self.skater.manual.is_some_and(|m| m.0 && m.1 > 0.0)),
            Func::GetNumPushes => num(self.objective.records.pushes as i32),
            // The current pump controller values [inferred: retail keeps the last pump's per objective].
            Func::GetPumpingAcceleration => num_f(self.skater.pump_acceleration),
            Func::IsLastPumpUserControlled => Value::Bool(self.skater.last_pump_user),
            // The argument is a decimal retail id string (parsed by 82AE8F78, as the volume ids are).
            Func::IsGrindingGUID => {
                let id = name_arg(args)?.trim().parse::<u64>().map_err(|_| Error::Type("a rail id"))?;
                Value::Bool(self.skater.grind_rail.is_some_and(|g| g.contains(&id)))
            }
            // 82C65A68: the argument as a number (anything else 0), compared with each ground id as a double.
            // 82C6C780: (EEntityType, eContextualAchievementType), any entry of the objective's list with both.
            Func::DidAchievement => match (args.first(), args.get(1)) {
                (Some(Value::Num(entity)), Some(Value::Num(kind))) => {
                    Value::Bool(self.objective.records.achievements.iter().any(|a| a.entity as f32 == *entity && a.kind as u32 as f32 == *kind))
                }
                _ => return Err(Error::Type("an EEntityType and an eContextualAchievementType")),
            },
            Func::DidSpecificGrind => {
                let id = match args.first() { Some(Value::Num(n)) => *n as f64, _ => 0.0 };
                Value::Bool(self.objective.records.grinded.iter().any(|&g| g as f64 == id))
            }
            Func::IsLeftTriggerHeld | Func::IsRightTriggerHeld => {
                let threshold = match args.first() { Some(Value::Num(t)) => *t, _ => 0.0 };
                let value = self.skater.triggers[usize::from(func == Func::IsRightTriggerHeld)];
                Value::Bool(threshold <= value)
            }
            // obj +0x48C / +0x48D: the marker used / set since the last group tick (b894).
            Func::JustUsedSessionMarker => Value::Bool(self.objective.records.used_marker),
            Func::JustSetSessionMarker => Value::Bool(self.objective.records.set_marker),
            // b863 §2: the objective's tricks since it activated / was reset (82C66810 / 82C668F0), or this frame's
            // records (82C66DB0 / 82C66ED0); a group matches through its members (an unknown group matches nothing).
            Func::DidSpecificTrick => Value::Bool(self.objective.records.tricks.contains(&(self.key)(name_arg(args)?))),
            Func::DidSpecificTrickThisFrame => Value::Bool(self.tricks_this_frame.contains(&(self.key)(name_arg(args)?))),
            Func::GetTimeToGrind => num_f(self.skater.time_to_grind),
            // 82C65FD0: a number argument equal to the board adjust now (a non-number compares a default and is false).
            Func::IsDoingSpecificBoardAdjust => match args.first() {
                Some(Value::Num(n)) => Value::Bool(*n == self.skater.board_adjust as f32),
                _ => Value::Bool(false),
            },
            // 82C670D8 / 82C671D8: this frame's began records (the announce edge), exact key or group member.
            Func::BeganTrick => Value::Bool(self.tricks_began.contains(&(self.key)(name_arg(args)?))),
            Func::BeganTrickGroup => {
                let key = (self.key)(name_arg(args)?);
                Value::Bool(self.trick_groups.get(&key).is_some_and(|m| self.tricks_began.iter().any(|t| m.contains(t))))
            }
            Func::DidSpecificTrickGroup | Func::DidSpecificTrickGroupThisFrame | Func::GetNumTricksDoneInTrickGroup => {
                let empty = std::collections::BTreeSet::new();
                let members = self.trick_groups.get(&(self.key)(name_arg(args)?)).unwrap_or(&empty);
                let count = if func == Func::DidSpecificTrickGroupThisFrame {
                    self.tricks_this_frame.iter().filter(|t| members.contains(t)).count()
                } else {
                    self.objective.records.tricks.iter().filter(|t| members.contains(t)).count()
                };
                if func == Func::GetNumTricksDoneInTrickGroup { num(count as i32) } else { Value::Bool(count > 0) }
            }
            // Follow the leader (b1006): the nearest AI competitor's distance (FTL rows fail at their max follow
            // distance), or competitor n's (ftl_indu_02 asks for 1). No competitor: 0 [ours: never a failure].
            Func::GetDistanceToNearestAISkater => {
                num_f(self.skater.competitor_distances.iter().flatten().copied().reduce(f32::min).unwrap_or(0.0))
            }
            Func::GetDistanceToSkater => {
                let n = match args.first() { Some(Value::Num(n)) if *n >= 1.0 => *n as usize, _ => return Err(Error::Type("a competitor number")) };
                num_f(self.skater.competitor_distances.get(n - 1).copied().flatten().unwrap_or(0.0))
            }
            Func::AddFollowIndicator | Func::RemoveFollowIndicator => {
                let competitor = match args.first() { Some(Value::Num(n)) if *n >= 0.0 => *n as u32, _ => 0 };
                self.flow.push(FlowCommand::FollowIndicator { competitor, on: func == Func::AddFollowIndicator });
                Value::Nil
            }
            Func::SetFractionValue => {
                let count = match args.first() { Some(Value::Num(v)) => v.round() as i32, _ => 0 };
                self.flow.push(FlowCommand::Fraction(count));
                Value::Nil
            }
            // CreateGuid (82C64F98): the decimal text as a GUID. Ours keeps the text (the VM has no 64-bit numbers).
            Func::CreateGuid => match args.first() {
                Some(v @ Value::Str(_)) if guid_arg(Some(v)).is_some() => v.clone(),
                _ => return Err(Error::Type("a GUID text")),
            },
            Func::InvalidTesterID => num_f(INVALID_TESTER),
            // AddDMOVolumeTester (82C64A20) asks the DMO system for a tester of the object and returns its number. Ours:
            // the object's index among the watched ones (no tester state to keep), -1 for an object the challenge lacks.
            Func::AddDMOVolumeTester => {
                let guid = guid_arg(args.first()).ok_or(Error::Type("a GUID"))?;
                num_f(self.dmos.watched.iter().position(|d| d.guid == guid).map_or(INVALID_TESTER, |i| i as f32))
            }
            // ReleaseDMOVolumeTester (82C64B58) drops the tester; ours has none to drop.
            Func::ReleaseDMOVolumeTester => Value::Nil,
            // IsDMOTesterReady (82C64C18, the DMO system's vtable +0xC): ours is ready while the object is there.
            Func::IsDMOTesterReady => Value::Bool(self.tester(args.first()).is_some()),
            // IsDMOInVolume(tester, volume id, "DISTRICT|name") (82C64CA0, the DMO system's vtable +0x10). Ours: the
            // object's position is in the volume [inferred: retail's tester test is not read].
            Func::IsDMOInVolume => {
                let Some(dmo) = self.tester(args.first()) else { return Ok(Value::Bool(false)) };
                let id = match args.get(2) {
                    Some(Value::Str(name)) => (self.volume)(name),
                    _ => None,
                }
                .or_else(|| guid_arg(args.get(1)));
                Value::Bool(id.is_some_and(|id| dmo.inside.contains(&id)))
            }
            Func::IsGrabbingDMO => Value::Bool(self.dmos.grabbing),
            Func::IsOverDMO => match args.first() {
                Some(Value::Num(t)) => Value::Bool(self.dmos.over.iter().any(|&o| o as f32 == *t)),
                _ => return Err(Error::Type("an EEntityType")),
            },
            Func::IsInDropper => Value::Bool(self.dmos.dropper.open),
            Func::IsInCatalogMode => Value::Bool(self.dmos.dropper.open && self.dmos.dropper.catalog),
            Func::SetCatalogFilter => {
                let ids = match args.first() {
                    Some(Value::List(items)) => items.iter().filter_map(|v| model_id(Some(v))).collect(),
                    _ => return Err(Error::Type("a list of model ids")),
                };
                self.flow.push(FlowCommand::CatalogFilter(ids));
                Value::Nil
            }
            Func::SetCachedOrientation => {
                let Some(Value::Str(locator)) = args.first() else { return Err(Error::Type("a locator name")) };
                self.flow.push(FlowCommand::CachedOrientation(locator.to_string()));
                Value::Nil
            }
            Func::GetNumberOfItemsSelected => num(self.dmos.dropper.selected as i32),
            Func::IsHoldingItemOfModelID => Value::Bool(model_id(args.first()).is_some_and(|m| self.dmos.dropper.held_item.is_some_and(|h| same_model(h, m)))),
            // Ours: the held item's height against the locator's; a locator the data lacks passes (NOT RETAIL: the
            // tutorial's ramp locator is not among the exported ones; the call only shows a hint).
            Func::IsLocatorHeightSimilarToSelectedItem => {
                let Some(at) = self.dmos.dropper.held_at else { return Ok(Value::Bool(false)) };
                let Some(Value::Str(name)) = args.first() else { return Err(Error::Type("a locator name")) };
                let tolerance = match args.get(1) {
                    Some(Value::Num(t)) => *t,
                    _ => LOCATOR_HEIGHT_TOLERANCE,
                };
                let locator = self.dmos.dropper.locators.iter().find(|(n, _)| n.as_str() == name.as_ref());
                Value::Bool(locator.map_or(true, |(_, p)| (p[1] - at[1]).abs() <= tolerance))
            }
            Func::GetSelectedItemTerrainID => num(self.dmos.dropper.held_id as i32),
            // GetSelectedItemObjectID(0): a dropped item's object id is its terrain id (ours).
            Func::GetSelectedItemObjectID => num(self.dmos.dropper.held_id as i32),
            Func::TerrainIsInVolume | Func::IsTemporaryDMOInVolume => {
                let id = terrain_id(args.first());
                let volume = volume_arg(args.get(1), self.volume);
                Value::Bool(id.zip(volume).is_some_and(|(id, v)| self.dmos.dropper.pieces.iter().any(|p| p.id == id && p.inside.contains(&v))))
            }
            Func::IsHighlightingItemOfModelID => {
                let model = model_id(args.first());
                Value::Bool(model.is_some_and(|m| self.dmos.dropper.highlighted.iter().any(|(_, item)| same_model(*item, m))))
            }
            Func::GetHighlightedItemTerrainID => num(self.dmos.dropper.highlighted.first().map_or(-1, |(id, _)| *id as i32)),
            Func::GetNumberOfItemsHighlighted => num(self.dmos.dropper.highlighted.len() as i32),
            Func::IsInManipulateMode => Value::Bool(self.dmos.dropper.open && self.dmos.dropper.manipulate),
            Func::IsInGroupSelectMode => Value::Bool(self.dmos.dropper.open && self.dmos.dropper.group_select),
            Func::IsInQuickMenu => Value::Bool(self.dmos.dropper.open && self.dmos.dropper.quick_menu),
            Func::IsInVisualCustomization => Value::Bool(self.dmos.dropper.open && self.dmos.dropper.visual),
            Func::IsInFreeCamMode => Value::Bool(self.dmos.dropper.open && self.dmos.dropper.free_cam),
            // The item in hand's turn against the locator's (both axes), within retail's tolerance.
            Func::IsOrientationSimilarToSelectedItem => {
                let Some(Value::Str(name)) = args.first() else { return Err(Error::Type("a locator name")) };
                let turn = self.dmos.dropper.locator_turns.iter().find(|(n, _)| n.as_str() == name.as_ref());
                Value::Bool(self.dmos.dropper.held_item.is_some() && turn.is_some_and(|(_, t)| *t <= ORIENTATION_TOLERANCE))
            }
            // Terrain.GetTintColour(id): the piece's colour as a list indexed "r", "g", "b" (the colour's index twice over: the
            // lessons only compare it with an earlier answer).
            Func::GetTintColour => {
                let tint = terrain_id(args.first()).and_then(|id| self.dmos.dropper.pieces.iter().find(|p| p.id == id)).map_or(0, |p| p.tint);
                let c = f32::from(tint);
                Value::List(vec![Value::Num(c), Value::Num(c), Value::Num(c)].into())
            }
            Func::TerrainSpawn => {
                let (Some(model), Some(Value::Str(locator))) = (model_id(args.first()), args.get(1)) else { return Err(Error::Type("a model id and a locator")) };
                let id = spawn_terrain_id(locator);
                self.flow.push(FlowCommand::Spawn { id, model, locator: locator.to_string() });
                num(id as i32)
            }
            Func::TerrainLock | Func::TerrainUnlock => {
                if let Some(id) = terrain_id(args.first()) {
                    self.flow.push(FlowCommand::LockPiece { id, lock: func == Func::TerrainLock });
                }
                Value::Nil
            }
            Func::LockTerrainPiecesInVolume => {
                if let Some(volume) = volume_arg(args.first(), self.volume) {
                    let lock = !matches!(args.get(1), Some(Value::Bool(false)));
                    self.flow.push(FlowCommand::LockVolume { volume, lock });
                }
                Value::Nil
            }
            Func::UnlockTerrain => {
                self.flow.push(FlowCommand::UnlockAll);
                Value::Nil
            }
            Func::CullTerrainPiecesInVolume => {
                if let Some(volume) = volume_arg(args.first(), self.volume) {
                    self.flow.push(FlowCommand::Cull { volume });
                }
                Value::Nil
            }
            Func::IsOnDMO => match args.first() {
                Some(Value::Num(t)) => Value::Bool(self.dmos.on.is_some_and(|o| o as f32 == *t)),
                _ => return Err(Error::Type("an EEntityType")),
            },
            Func::DmoGetGuid => args.first().cloned().unwrap_or(Value::Nil),
            // The lesson's hull objects, as dmoHandle1, 2, ... (a list: the index "dmoHandleN" reads item N).
            Func::GetSharedVars => Value::List(self.dmos.watched.iter().map(|w| Value::Str(w.guid.to_string().into())).collect::<Vec<_>>().into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::challenges::objectives::{Activation, Definition, Records, MASK_BYTES};
    use crate::challenges::predicate::{condition, CmpOp, Expr, Program, Stmt};

    fn spot(entered: &[u64]) -> Objective {
        let records = Records { entered: entered.iter().copied().collect(), ..Default::default() };
        Objective { definition: Definition { activation: Activation::Sequence, mask: [false; MASK_BYTES], failure_first: false, completes_group: false },
            state: State::Active, records, points: 0 }
    }

    #[test]
    fn the_ots_conditions_read_volumes_and_points() {
        let names = ["ObjectiveTrigger.EnteredVolume".to_owned(), "ObjectivePoints.IsSequenceNewlyCompletePoints".to_owned(),
            "GetGroupAccumulatedPoints".to_owned(), "GetGroupPointsRequirement".to_owned()];
        let volume = |n: &str| (n == "DIST_DownTown|ots_a_spotvolume_01").then_some(5u64);
        let entered = Program { locals: 0, body: vec![Stmt::Return(Expr::Api { func: 0, args: vec![
            Expr::Lit(Value::Str("1".into())), Expr::Lit(Value::Str("DIST_DownTown|ots_a_spotvolume_01".into()))] })] };
        let points = Program { locals: 0, body: vec![Stmt::Return(Expr::Cmp(CmpOp::Ge,
            Box::new(Expr::Api { func: 2, args: vec![] }), Box::new(Expr::Api { func: 3, args: vec![] })))] };
        let newly = Program { locals: 0, body: vec![Stmt::Return(Expr::Api { func: 1, args: vec![] })] };
        let ctx = Context { sequence: true, newly_complete: true, group_points: 1200, requirement: 1000, unique_tricks: 0 };
        let run = |p: &Program, o: &Objective, ctx: Context| {
            condition(p, &mut ObjectiveApi { names: &names, objective: o, ctx, volume: &volume, inside: &[], statuses: &[],
                flow: &mut Vec::new(), skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
                key: &|_: &str| 0u64, dmos: &NO_DMOS }, &mut [], &mut [], false)
        };
        assert!(run(&entered, &spot(&[5]), ctx) && !run(&entered, &spot(&[4]), ctx));
        assert!(run(&points, &spot(&[]), ctx));
        assert!(!run(&points, &spot(&[]), Context { group_points: 900, ..ctx }));
        assert!(run(&newly, &spot(&[]), ctx) && !run(&newly, &spot(&[]), Context { newly_complete: false, ..ctx }));
        assert!(ported("ObjectiveTrigger.IsInVolume") && !ported("Tricks.DidSpecificTrickgroup"), "retail's typo stays unported");
    }

    #[test]
    fn trick_calls_match_keys_and_group_members() {
        let names = ["Tricks.DidSpecificTrick".to_owned(), "Tricks.DidSpecificTrickGroup".to_owned(),
            "Tricks.DidSpecificTrickGroupThisFrame".to_owned()];
        let key = |n: &str| -> u64 { match n { "kickflip" => 1, "fliptricks" => 10, "grabs" => 20, _ => 99 } };
        let groups = std::collections::BTreeMap::from([(10u64, [1u64, 2].into()), (20u64, [5u64].into())]);
        let mut o = spot(&[]);
        o.records.tricks.push_back(1);
        let call = |func: u16, arg: &str, o: &Objective, frame: &[u64]| {
            let p = Program { locals: 0, body: vec![Stmt::Return(Expr::Api { func, args: vec![Expr::Lit(Value::Str(arg.into()))] })] };
            condition(&p, &mut ObjectiveApi { names: &names, objective: o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
                statuses: &[], flow: &mut Vec::new(), skater: SkaterFacts::default(), tricks_this_frame: frame, tricks_began: &[],
                trick_groups: &groups, key: &key, dmos: &NO_DMOS }, &mut [], &mut [], false)
        };
        assert!(call(0, "kickflip", &o, &[]) && !call(0, "heelflip", &o, &[]));
        assert!(call(1, "fliptricks", &o, &[]) && !call(1, "grabs", &o, &[]));
        assert!(call(2, "grabs", &o, &[5]) && !call(2, "fliptricks", &o, &[5]));
    }

    /// b894 §3 / §6, b864: body flips of the last clean air, the switch and stance calls, the online flag, and
    /// FailAllObjectives as a flow command.
    #[test]
    fn flips_stance_online_and_fail_all_answer_from_the_facts() {
        let names: Vec<String> = ["ObjectiveAir.GetNumBodyFlips", "Stance.IsSwitch", "Stance.IsRegular", "Stance.IsGoofy",
            "ObjectiveGameInfo.IsOnlineGame", "Reset.FailAllObjectives"].iter().map(|n| n.to_string()).collect();
        let mut o = spot(&[]);
        o.records.air_body_flips = 2;
        let skater = SkaterFacts { switch: true, regular: false, ..Default::default() };
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater, tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
            key: &|_: &str| 0u64, dmos: &NO_DMOS };
        assert_eq!(api.call(0, &[]).unwrap(), Value::Num(2.0));
        assert_eq!(api.call(1, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(2, &[]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(3, &[]).unwrap(), Value::Bool(true), "goofy is the stance setting's other value");
        assert_eq!(api.call(4, &[]).unwrap(), Value::Bool(false), "single player");
        assert_eq!(api.call(5, &[]).unwrap(), Value::Nil);
        assert_eq!(flow, vec![FlowCommand::FailAll]);
        assert!(names.iter().all(|n| ported(n)));
        assert!(SkaterFacts::default().regular, "the profile default is regular");
    }

    /// Flat Blaster (82C6C780): DidAchievement(Dumpster, AirOver) finds the entry with both, and a reset forgets it.
    #[test]
    fn did_achievement_reads_the_objectives_contextual_list() {
        use crate::challenges::objectives::{Achievement, Contextual};
        let names = vec!["ObjectiveContextual.DidAchievement".to_owned()];
        let mut o = spot(&[]);
        o.records.achievements.push(Achievement { kind: Contextual::AirOver, entity: 25, object: 3 });
        let ask = |o: &Objective, entity: f32, kind: f32| ObjectiveApi { names: &names, objective: o, ctx: Context::default(), volume: &|_: &str| None,
            inside: &[], statuses: &[], flow: &mut Vec::new(), skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
            trick_groups: &Default::default(), key: &|_: &str| 0u64, dmos: &NO_DMOS }.call(0, &[Value::Num(entity), Value::Num(kind)]).unwrap();
        assert_eq!(ask(&o, 25.0, 2.0), Value::Bool(true));
        assert_eq!(ask(&o, 25.0, 0.0), Value::Bool(false), "over, not onto");
        assert_eq!(ask(&o, 26.0, 2.0), Value::Bool(false), "another type");
        o.records.clear();
        assert_eq!(ask(&o, 25.0, 2.0), Value::Bool(false));
        assert!(ported("ObjectiveContextual.DidAchievement"));
    }

    #[test]
    fn leader_calls_read_competitor_distances_and_push_the_indicator() {
        let names = ["Leader.GetDistanceToNearestAISkater".to_owned(), "Leader.GetDistanceToSkater".to_owned(),
            "Leader.AddFollowIndicator".to_owned(), "Leader.RemoveFollowIndicator".to_owned()];
        let o = spot(&[]);
        let far = |func: u16, args: Vec<Expr>, limit: f32, d: [Option<f32>; 4], flow: &mut Vec<FlowCommand>| {
            let p = Program { locals: 0, body: vec![Stmt::Return(Expr::Cmp(CmpOp::Ge,
                Box::new(Expr::Api { func, args }), Box::new(Expr::Lit(Value::Num(limit)))))] };
            condition(&p, &mut ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None,
                inside: &[], statuses: &[], flow, skater: SkaterFacts { competitor_distances: d, ..Default::default() },
                tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(), key: &|_: &str| 0u64, dmos: &NO_DMOS },
                &mut [], &mut [], false)
        };
        let mut flow = Vec::new();
        let d = [Some(60.0), Some(30.0), None, None];
        assert!(!far(0, vec![], 40.0, d, &mut flow), "nearest competitor is 30 m away");
        assert!(far(0, vec![], 40.0, [Some(60.0), None, None, None], &mut flow));
        assert!(far(1, vec![Expr::Lit(Value::Num(1.0))], 50.0, d, &mut flow) && !far(1, vec![Expr::Lit(Value::Num(2.0))], 50.0, d, &mut flow));
        assert!(!far(0, vec![], 40.0, [None; 4], &mut flow), "no competitor never fails");
        let call = |func: u16, flow: &mut Vec<FlowCommand>| {
            let p = Program { locals: 0, body: vec![Stmt::Call(Expr::Api { func, args: vec![Expr::Lit(Value::Num(1.0))] }), Stmt::Return(Expr::Lit(Value::Bool(true)))] };
            condition(&p, &mut ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None,
                inside: &[], statuses: &[], flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
                trick_groups: &Default::default(), key: &|_: &str| 0u64, dmos: &NO_DMOS }, &mut [], &mut [], false)
        };
        call(2, &mut flow);
        call(3, &mut flow);
        assert_eq!(flow, vec![FlowCommand::FollowIndicator { competitor: 1, on: true }, FlowCommand::FollowIndicator { competitor: 1, on: false }]);
    }

    #[test]
    fn the_spin_stance_input_and_line_score_calls_read_the_live_facts_and_records() {
        let names: Vec<String> = ["ObjectiveAir.GetCurrentDegreesOfSpin", "ObjectiveAir.GetDegreesOfSpin", "Stance.IsFakie",
            "Input.IsRightBumperHeld", "Input.IsLeftStickHeld", "ObjectivePoints.GetSequencePoints",
            "ObjectivePoints.GetFinishedSequenceScore", "ObjectivePoints.AwardSequencePointsImmediately", "print"]
            .iter().map(|n| n.to_string()).collect();
        let mut o = spot(&[]);
        o.records.air_spin_degrees = 540;
        o.records.sequence_points = 2500;
        let skater = SkaterFacts { spin_half_turns: 2, fakie: true, bumpers: [false, true], sticks: [0.5, 0.0],
            sequence_score: 700, finished_sequence_score: 1800, ..Default::default() };
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater, tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
            key: &|_: &str| 0u64, dmos: &NO_DMOS };
        assert_eq!(api.call(0, &[]).unwrap(), Value::Num(360.0));
        assert_eq!(api.call(1, &[]).unwrap(), Value::Num(540.0));
        assert_eq!(api.call(2, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(3, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(4, &[Value::Num(0.2)]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(4, &[Value::Num(0.9)]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(5, &[]).unwrap(), Value::Num(2500.0));
        assert_eq!(api.call(6, &[]).unwrap(), Value::Num(1800.0));
        assert_eq!(api.call(7, &[Value::Bool(true)]).unwrap(), Value::Nil);
        assert_eq!(api.call(7, &[]).unwrap(), Value::Nil, "no argument = false (82C653D0): no award");
        assert_eq!(api.call(8, &[Value::Str("debug".into())]).unwrap(), Value::Nil);
        assert_eq!(flow, vec![FlowCommand::AwardImmediately { score: 700 }]);
        assert!(names.iter().all(|n| ported(n)));
    }

    /// The park lessons' calls: terrain pieces by id, the editor's mode, the turn against a locator, spawns and locks.
    #[test]
    fn the_park_lessons_read_pieces_and_modes_and_spawn_and_lock() {
        let names: Vec<String> = ["Terrain.Spawn", "Terrain.Lock", "Terrain.Unlock", "Terrain.LockTerrainPiecesInVolume", "Terrain.UnlockTerrain",
            "Terrain.CullTerrainPiecesInVolume", "ObjectDropper.IsInManipulateMode", "ObjectDropper.IsOrientationSimilarToSelectedItem",
            "ObjectDropper.IsHighlightingItemOfModelID", "Terrain.GetTintColour", "Terrain.IsInVolume", "ObjectDropper.GetNumberOfItemsHighlighted"]
            .iter().map(|n| n.to_string()).collect();
        assert_eq!(Func::of("Terrain.Lock"), Some(Func::TerrainLock));
        assert_eq!(Func::of("Terrain.Spawn"), Some(Func::TerrainSpawn));
        let o = spot(&[]);
        let ramp = 0x0001_DC34_03E3_8703u64;
        let ledge_item = 0x2C70_1703_0003_0006u64;
        let dmos = DmoFacts { dropper: DropperFacts { open: true, manipulate: true, held_item: Some(ramp), held_id: 1_000_004, selected: 1,
            pieces: vec![PieceFact { id: 1_000_004, inside: vec![5], tint: 3 }], locator_turns: vec![("a".into(), 2.0), ("b".into(), 90.0), ("d".into(), 4.0)],
            highlighted: vec![(9, ledge_item)], ..Default::default() }, ..DmoFacts::default() };
        let volume = |_: &str| None;
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &volume, inside: &[],
            statuses: &[], flow: &mut flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
            trick_groups: &Default::default(), key: &|_: &str| 0u64, dmos: &dmos };
        let id = api.call(0, &[Value::Str("523590938363651".into()), Value::Str("tut_park_01_ramp2_spawnpoint".into())]).unwrap();
        assert_eq!(id, Value::Num(spawn_terrain_id("tut_park_01_ramp2_spawnpoint") as f32));
        api.call(1, &[id.clone()]).unwrap();
        api.call(2, &[id.clone()]).unwrap();
        api.call(3, &[Value::Str("3202084649600025149".into())]).unwrap();
        api.call(3, &[Value::Str("3202084649600025285".into()), Value::Bool(false)]).unwrap();
        api.call(4, &[]).unwrap();
        api.call(5, &[Value::Str("3202084649600024590".into())]).unwrap();
        assert_eq!(api.call(6, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(7, &[Value::Str("a".into())]).unwrap(), Value::Bool(true), "2 degrees off");
        assert_eq!(api.call(7, &[Value::Str("b".into())]).unwrap(), Value::Bool(false), "90 degrees off");
        assert_eq!(api.call(7, &[Value::Str("d".into())]).unwrap(), Value::Bool(false), "4 degrees off: past retail's 0.999");
        assert_eq!(api.call(7, &[Value::Str("c".into())]).unwrap(), Value::Bool(false), "no such locator");
        assert_eq!(api.call(8, &[Value::Str("3202084636712960006".into())]).unwrap(), Value::Bool(true), "the ledge's model is its item");
        assert_eq!(api.call(8, &[Value::Str("523590938363651".into())]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(11, &[]).unwrap(), Value::Num(1.0));
        assert_eq!(api.call(10, &[Value::Num(1_000_004.0), Value::Str("5".into())]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(10, &[Value::Num(1_000_004.0), Value::Str("6".into())]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(10, &[Value::Num(77.0), Value::Str("5".into())]).unwrap(), Value::Bool(false), "another piece");
        assert_eq!(api.call(9, &[Value::Num(1_000_004.0)]).unwrap(), Value::List(vec![Value::Num(3.0); 3].into()));
        drop(api);
        let spawned = spawn_terrain_id("tut_park_01_ramp2_spawnpoint");
        assert_eq!(flow, vec![
            FlowCommand::Spawn { id: spawned, model: 523590938363651, locator: "tut_park_01_ramp2_spawnpoint".into() },
            FlowCommand::LockPiece { id: spawned, lock: true },
            FlowCommand::LockPiece { id: spawned, lock: false },
            FlowCommand::LockVolume { volume: 3202084649600025149, lock: true },
            FlowCommand::LockVolume { volume: 3202084649600025285, lock: false },
            FlowCommand::UnlockAll,
            FlowCommand::Cull { volume: 3202084649600024590 },
        ]);
        assert!(names.iter().all(|n| ported(n)));
        assert!(same_model(ledge_item, 3202084636712960006) && !same_model(ledge_item, 3202084636712960007));
    }

    /// b1059 / b1057: the bone damage level by EBoneIndex, the push-off pair, the photographer pair.
    #[test]
    fn the_bone_push_off_and_photographer_calls_read_their_facts() {
        let names: Vec<String> = ["ObjectiveHOM.GetBoneState", "ObjectiveHOM.DidPushOffThisFrame", "ObjectiveHOM.GetPushOffScore",
            "AnywherePhoto.HasUserPlacedPhotographer", "AnywherePhoto.GetDistanceToPhotographer"].iter().map(|n| n.to_string()).collect();
        let o = spot(&[]);
        let mut bail = crate::hall_of_meat::BailSummary::default();
        bail.levels = [-1; crate::hall_of_meat::BONES];
        bail.levels[16] = 4;
        let skater = SkaterFacts { bail, push_off: true, push_off_score: 0.55, photographer_placed: true, photographer_distance: 3.5,
            ..Default::default() };
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater, tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
            key: &|_: &str| 0u64, dmos: &NO_DMOS };
        assert_eq!(api.call(0, &[Value::Num(16.0)]).unwrap(), Value::Num(4.0), "LEFTLEG at BreakPart");
        assert_eq!(api.call(0, &[Value::Num(0.0)]).unwrap(), Value::Num(-1.0));
        assert_eq!(api.call(0, &[Value::Num(99.0)]).unwrap(), Value::Num(-1.0), "outside the 25 bones");
        assert_eq!((api.call(1, &[]).unwrap(), api.call(2, &[]).unwrap()), (Value::Bool(true), Value::Num(0.55)));
        assert_eq!((api.call(3, &[]).unwrap(), api.call(4, &[]).unwrap()), (Value::Bool(true), Value::Num(3.5)));
        api.skater.photographer_placed = false;
        assert_eq!(api.call(4, &[]).unwrap(), Value::Num(crate::challenges::photographer::NOT_PLACED));
        assert!(names.iter().all(|n| ported(n)));
    }

    /// hom_indu_03: Gesture.IsGesturing reads whether a gesture plays (record +0xBC != 37).
    #[test]
    fn is_gesturing_reads_the_skaters_gesture() {
        let names = vec!["Gesture.IsGesturing".to_string()];
        let o = spot(&[]);
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
            trick_groups: &Default::default(), key: &|_: &str| 0u64, dmos: &NO_DMOS };
        assert_eq!(api.call(0, &[]).unwrap(), Value::Bool(false));
        api.skater.gesturing = true;
        assert_eq!(api.call(0, &[]).unwrap(), Value::Bool(true));
        assert!(ported("Gesture.IsGesturing"));
    }

    /// film_univ_09 (CS step 2): a tester watches a dumpster by GUID, sees it in a volume, and the skater over it.
    #[test]
    fn the_dmo_calls_watch_the_challenges_objects() {
        let names: Vec<String> = ["DMOs.CreateGuid", "DMOs.AddDMOVolumeTester", "DMOs.IsDMOTesterReady", "DMOs.IsDMOInVolume",
            "DMOs.IsGrabbingDMO", "DMOs.IsOverDMO", "DMOs.ReleaseDMOVolumeTester"].iter().map(|n| n.to_string()).collect();
        let o = spot(&[]);
        let dmos = DmoFacts { grabbing: true, over: vec![25], watched: vec![
            WatchedDmo { guid: 11185762359900079819, inside: vec![] },
            WatchedDmo { guid: 17841700978629720032, inside: vec![0x2c70170600260278] }], dropper: DropperFacts::default(), on: None };
        let volume = |n: &str| (n == "DIST_StartPark|tut_univ_01_target_volume_01").then_some(0x2c70170600260278u64);
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &volume, inside: &[],
            statuses: &[], flow: &mut flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
            trick_groups: &Default::default(), key: &|_: &str| 0u64, dmos: &dmos };
        let guid = api.call(0, &[Value::Str("17841700978629720032".into())]).unwrap();
        let tester = api.call(1, &[guid]).unwrap();
        assert_eq!(tester, Value::Num(1.0));
        assert_eq!(api.call(1, &[Value::Str("11595292205150824941".into())]).unwrap(), Value::Num(INVALID_TESTER), "not in the hull");
        assert_eq!(api.call(2, &[tester.clone()]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(2, &[Value::Num(INVALID_TESTER)]).unwrap(), Value::Bool(false));
        let target = [tester.clone(), Value::Str("3202084649600156280".into()), Value::Str("DIST_StartPark|tut_univ_01_target_volume_01".into())];
        assert_eq!(api.call(3, &target).unwrap(), Value::Bool(true));
        let error = [tester.clone(), Value::Str("3202084649600156285".into()), Value::Str("DIST_StartPark|tut_univ_01_error_volume_01".into())];
        assert_eq!(api.call(3, &error).unwrap(), Value::Bool(false));
        assert_eq!(api.call(3, &[Value::Num(0.0), target[1].clone(), target[2].clone()]).unwrap(), Value::Bool(false), "the other dumpster");
        assert_eq!(api.call(4, &[]).unwrap(), Value::Bool(true));
        assert_eq!((api.call(5, &[Value::Num(25.0)]).unwrap(), api.call(5, &[Value::Num(26.0)]).unwrap()), (Value::Bool(true), Value::Bool(false)));
        assert_eq!(api.call(6, &[tester]).unwrap(), Value::Nil);
        assert!(names.iter().all(|n| ported(n)));
    }

    /// film_skpk_univ_01's ObjectDropper.* calls read the dropper; Terrain.IsInVolume is not the trigger IsInVolume.
    #[test]
    fn the_object_dropper_calls_read_the_editor() {
        let names: Vec<String> = ["ObjectDropper.IsInDropper", "ObjectDropper.IsInCatalogMode", "ObjectDropper.SetCatalogFilter",
            "ObjectDropper.SetCachedOrientation", "ObjectDropper.GetNumberOfItemsSelected", "ObjectDropper.IsHoldingItemOfModelID",
            "ObjectDropper.IsLocatorHeightSimilarToSelectedItem", "ObjectDropper.GetSelectedItemTerrainID", "Terrain.IsInVolume"]
            .iter().map(|n| n.to_string()).collect();
        assert_eq!(Func::of("Terrain.IsInVolume"), Some(Func::TerrainIsInVolume));
        assert_eq!(Func::of("ObjectiveTrigger.IsInVolume"), Some(Func::IsInVolume));
        let o = spot(&[]);
        let ramp = 0x0001_DC34_03E3_8703u64;
        let dmos = DmoFacts { dropper: DropperFacts { open: true, catalog: false, held_item: Some(ramp), selected: 1, held_at: Some([-80.0, 0.5, -4.0]),
            held_id: 7, pieces: vec![PieceFact { id: 7, inside: vec![0x2c7017060024017f], tint: 0 }],
            locators: vec![("tut_skpk_univ_01_ramp_locator".into(), [-80.0, 0.45, -4.0])], ..Default::default() }, ..DmoFacts::default() };
        let volume = |_: &str| None;
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { names: &names, objective: &o, ctx: Context::default(), volume: &volume, inside: &[0x2c7017060024017f],
            statuses: &[], flow: &mut flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
            trick_groups: &Default::default(), key: &|_: &str| 0u64, dmos: &dmos };
        assert_eq!(api.call(0, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(1, &[]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(2, &[Value::List(vec![Value::Str("523590938363651".into())].into())]).unwrap(), Value::Nil);
        assert_eq!(api.call(3, &[Value::Str("tut_skpk_univ_01_challengelocator_01".into())]).unwrap(), Value::Nil);
        assert_eq!(api.call(4, &[]).unwrap(), Value::Num(1.0));
        assert_eq!(api.call(5, &[Value::Str("523590938363651".into())]).unwrap(), Value::Bool(true), "the md ramp");
        assert_eq!(api.call(5, &[Value::Str("0523586643396355".into())]).unwrap(), Value::Bool(false), "the pad");
        assert_eq!(api.call(6, &[Value::Str("tut_skpk_univ_01_ramp_locator".into())]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(6, &[Value::Str("tut_skpk_univ_01_ramp_locator".into()), Value::Num(0.01)]).unwrap(), Value::Bool(false));
        let id = api.call(7, &[]).unwrap();
        assert_eq!(id, Value::Num(7.0));
        assert_eq!(api.call(8, &[id.clone(), Value::Str("3202084649600024959".into())]).unwrap(), Value::Bool(true), "the held ramp in the volume");
        assert_eq!(api.call(8, &[Value::Num(0.0), Value::Str("3202084649600024959".into())]).unwrap(), Value::Bool(false), "nothing held");
        assert_eq!(api.call(8, &[id, Value::Str("3202084649600024960".into())]).unwrap(), Value::Bool(false), "another volume");
        drop(api);
        assert_eq!(flow, vec![FlowCommand::CatalogFilter(vec![ramp]), FlowCommand::CachedOrientation("tut_skpk_univ_01_challengelocator_01".into())]);
        assert!(names.iter().all(|n| ported(n)));
    }
}
