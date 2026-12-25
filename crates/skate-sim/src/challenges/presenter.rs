//! The presentation event handlers by type name (Phase 5 C8; upstream `presentation_run.rs`, research b964) for
//! skate-core's `presentation::Manager`: one `Presenter` with the fade, the tutorial callout, the sim rate, the
//! achievement grants and speech. Without Bevy: no mod overrides, and the speech lines come from the speech pack's index
//! (`SpeechLines::from_index`) with their seconds baked in (upstream read WAV headers when a line started).
#![allow(dead_code)]
macro_rules! info {
    ($($t:tt)*) => {{ let _ = format_args!($($t)*); }};
}
use skate_core::presentation::{Event, Handlers, Manager, Out, EVENT_TYPES};
use skate_core::challenges::callout::{Instruction, Panel};
use skate_core::presentation_fade::{Fade, FadeMode, FadeMsg};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The game's one presentation manager (retail's PresentationManager singleton) with its handlers and the hosts
/// they share. One resource for every owner (tutorials, the career, mods); updated once a frame.
pub struct Presenter {
    pub manager: Manager,
    pub handlers: Registry,
    pub fade: Arc<Mutex<FadeHost>>,
    pub callout: Arc<Mutex<CalloutHost>>,
    pub sim: Arc<Mutex<SimControl>>,
    /// Achievement names the GrantAchievement events asked for, for the career to grant.
    pub grants: Arc<Mutex<Vec<String>>>,
    /// The presentation speech lines (nis.big export) and the speaker names, loaded at startup.
    pub speech: Arc<Mutex<SpeechLines>>,
    /// The NIS scenes' host (Phase 5 C11g).
    pub nis: Arc<Mutex<NisHost>>,
    /// Lines the Speech events started, for the audio side to play.
    pub speech_out: Arc<Mutex<Vec<SpeechPlay>>>,
    /// Cast lines the Speech events asked for (ids under 5000), for the world speech's main cast to play.
    pub cast_out: Arc<Mutex<Vec<CastSpeech>>>,
    /// `fe` record names the SFX events asked for.
    pub sfx: Arc<Mutex<Vec<String>>>,
    /// The TeleportLocalPlayer request and its end report.
    pub teleport: Arc<Mutex<TeleportHost>>,
    /// The pin, the session marker blocks and the central messages.
    pub player: Arc<Mutex<PlayerHost>>,
    /// The trick display parts the minimal scoring HUD hides.
    pub trick_display: Arc<Mutex<TrickDisplayParts>>,
    /// Groups that finished or were removed (`presentationeventgroupfinished`), for owners that wait on a group
    /// (the career's Execute); the newest 64 kept.
    finished: Vec<String>,
    /// A tutorial already ran the update this frame (with its zero-time passes).
    driven: bool,
}

impl Default for Presenter {
    fn default() -> Self {
        let fade = Arc::new(Mutex::new(FadeHost::default()));
        let mut handlers = Registry::default();
        handlers.set_engine("FadeIn", Box::new(FadeHandler { host: fade.clone(), mode: FadeMode::In }));
        handlers.set_engine("FadeOut", Box::new(FadeHandler { host: fade.clone(), mode: FadeMode::Out }));
        let callout = Arc::new(Mutex::new(CalloutHost::default()));
        handlers.set_engine("ShowTutorialCalloutHUD", Box::new(CalloutHandler { host: callout.clone(), show: true }));
        handlers.set_engine("HideTutorialCalloutHUD", Box::new(CalloutHandler { host: callout.clone(), show: false }));
        let sim = Arc::new(Mutex::new(SimControl::default()));
        handlers.set_engine("SetSimRate", Box::new(SimRateHandler { host: sim.clone(), set: true }));
        handlers.set_engine("RestoreSimRate", Box::new(SimRateHandler { host: sim.clone(), set: false }));
        for (kind, op) in [("FixSkaterInAir", SimOp::Fix), ("UnfixSkaterInAir", SimOp::Unfix), ("EvaluateObjectivesWhileSimPaused", SimOp::Eval),
            ("StopEvaluatingObjectivesWhileSimPaused", SimOp::StopEval), ("PauseSim", SimOp::Pause), ("UnpauseSim", SimOp::Unpause),
            ("EnableInputRestriction", SimOp::Restrict), ("ClearInputRestrictions", SimOp::ClearRestrict)] {
            handlers.set_engine(kind, Box::new(SimStateHandler { host: sim.clone(), op }));
        }
        let player = Arc::new(Mutex::new(PlayerHost::default()));
        handlers.set_engine("PinLocalPlayer", Box::new(PinHandler { host: player.clone(), pin: true }));
        handlers.set_engine("UnpinLocalPlayer", Box::new(PinHandler { host: player.clone(), pin: false }));
        for (kind, use_list, block) in [("EnableSetSessionMarker", false, false), ("DisableSetSessionMarker", false, true),
            ("EnableUseSessionMarker", true, false), ("DisableUseSessionMarker", true, true)] {
            handlers.set_engine(kind, Box::new(SessionMarkerHandler { host: player.clone(), use_list, block }));
        }
        for (kind, block) in [("DisableObjectDropper", true), ("EnableObjectDropper", false)] {
            handlers.set_engine(kind, Box::new(DropperBlockHandler { host: player.clone(), block }));
        }
        for kind in ["AddAllObjectDropperInputFilters", "RemoveObjectDropperInputFilter"] {
            handlers.set_engine(kind, Box::new(DropperFilterHandler { host: player.clone(), add_all: kind.starts_with("Add") }));
        }
        // The dropper's own screen is not ours to hide (its HUD is the game's); the event is done at once.
        handlers.set_engine("HideObjectDropperUI", Box::new(DoneHandler));
        handlers.set_engine("ClearDMOsWithinVolume", Box::new(ClearDmosHandler { host: player.clone() }));
        handlers.set_engine("CentralMessage", Box::new(CentralHandler { host: player.clone() }));
        let sfx = Arc::new(Mutex::new(Vec::new()));
        handlers.set_engine("SFX", Box::new(SfxHandler { out: sfx.clone() }));
        let teleport = Arc::new(Mutex::new(TeleportHost::default()));
        handlers.set_engine("TeleportLocalPlayer", Box::new(TeleportHandler { host: teleport.clone() }));
        let trick_display = Arc::new(Mutex::new(TrickDisplayParts::default()));
        for (kind, minimal) in [("ActivateMinimalScoringHUD", true), ("DeactivateMinimalScoringHUD", false)] {
            handlers.set_engine(kind, Box::new(MinimalScoringHandler { host: trick_display.clone(), minimal }));
        }
        let nis = Arc::new(Mutex::new(NisHost::default()));
        handlers.set_engine("NIS", Box::new(NisHandler { host: nis.clone() }));
        let grants = Arc::new(Mutex::new(Vec::new()));
        handlers.set_engine("GrantAchievement", Box::new(GrantHandler { grants: grants.clone() }));
        let speech = Arc::new(Mutex::new(SpeechLines::default()));
        let speech_out = Arc::new(Mutex::new(Vec::new()));
        let cast_out = Arc::new(Mutex::new(Vec::new()));
        for (kind, wait) in [("Speech", true), ("SpeechNoWait", false)] {
            handlers.set_engine(kind, Box::new(SpeechHandler { lines: speech.clone(), out: speech_out.clone(), cast: cast_out.clone(), wait, left: 0.0 }));
        }
        Self { manager: Manager::default(), handlers, fade, callout, sim, grants, speech, nis, speech_out, cast_out, sfx, teleport, player, trick_display,
            finished: Vec::new(), driven: false }
    }
}

impl Presenter {
    /// One update: the fade object steps its 60 Hz ticks first (the owner's update 825523E0), then the manager.
    pub fn update(&mut self, dt: f32) -> Vec<Out> {
        if let Ok(mut f) = self.fade.lock() {
            f.advance(dt);
        }
        if let Ok(mut s) = self.speech.lock() {
            s.playing = (s.playing - dt).max(0.0);
        }
        let out = self.manager.update(dt, &mut self.handlers);
        self.driven = true;
        for o in &out {
            let (Out::GroupFinished(id) | Out::GroupRemoved(id)) = o;
            self.finished.push(id.clone());
        }
        let over = self.finished.len().saturating_sub(64);
        self.finished.drain(..over);
        if let Ok(mut c) = self.callout.lock() {
            c.update(dt);
        }
        out
    }

    /// Whether `group` finished or was removed since the last ask (each id is reported once).
    pub fn take_finished(&mut self, group: &str) -> bool {
        let found = self.finished.iter().position(|g| g == group);
        found.map(|i| self.finished.remove(i)).is_some()
    }

    pub fn take_grants(&self) -> Vec<String> {
        self.grants.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
    }

    /// The sim controller's timestep while a SetSimRate holds (posted every frame), else None.
    pub fn sim_timestep(&self) -> Option<f32> {
        self.sim.lock().ok().and_then(|s| (s.timestep > 0.0).then_some(s.timestep))
    }

    /// Controller reset (8256E460, the challenge's cleanup): the rate goes back to normal.
    /// Controller reset (8256E460, the challenge's cleanup): rate back to normal, unfixed, restrictions cleared (not
    /// the pause or the evaluation flag). Ours (as upstream's) also drops a PauseSim the tutorial left (its groups are
    /// removed without the undo that would unpause), so an abandoned lesson never leaves the world frozen.
    pub fn reset_sim(&mut self) {
        if let Ok(mut s) = self.sim.lock() {
            s.restore();
            s.fix_in_air = false;
            s.input_mask = 0;
            if s.paused {
                s.pause_ops.push(false);
            }
        }
        if let Ok(mut p) = self.player.lock() {
            p.pinned = false;
        }
    }

    /// skate_vita (Phase 5 C11): ends a lesson's hold: the pin and the restriction mask.
    pub fn release_hold(&mut self) {
        if let Ok(mut s) = self.sim.lock() {
            s.input_mask = 0;
        }
        if let Ok(mut p) = self.player.lock() {
            p.pinned = false;
        }
    }

    /// A pinned local player (PinLocalPlayer).
    pub fn player_pinned(&self) -> bool {
        self.player.lock().is_ok_and(|p| p.pinned)
    }

    /// The session marker blocks (set, use) for the local player.
    /// DisableObjectDropper holds.
    pub fn dropper_blocked(&self) -> bool {
        self.player.lock().is_ok_and(|p| p.dropper_blocked)
    }

    /// The editor actions the lesson still allows (None: all).
    pub fn dropper_filter(&self) -> Option<std::collections::BTreeSet<String>> {
        self.player.lock().ok().and_then(|p| p.dropper_filter.clone())
    }

    /// A run ended: the editor's actions are all allowed again.
    pub fn clear_dropper_filter(&mut self) {
        if let Ok(mut p) = self.player.lock() {
            p.dropper_filter = None;
        }
    }

    pub fn marker_blocks(&self) -> (bool, bool) {
        self.player.lock().map(|p| (p.set_marker_blocked, p.use_marker_blocked)).unwrap_or((false, false))
    }

    /// Objectives are evaluated: the world steps, or EvaluateObjectivesWhileSimPaused holds.
    pub fn objectives_evaluate(&self) -> bool {
        self.sim.lock().is_ok_and(|s| !s.world_paused || s.eval_while_paused)
    }

    /// The tutorial ended: the callout hides (its instruction goes back to the reset state, 82D29B18).
    pub fn reset_callout(&mut self) {
        if let Ok(mut c) = self.callout.lock() {
            c.instruction.hide();
            c.update(0.0);
            let visible = c.instruction.visible;
            c.instruction = Instruction { revision: c.instruction.revision.wrapping_add(1), visible, ..Instruction::default() };
        }
    }

    /// The fade overlay alpha (0 clear, 1 covered). Not drawn yet: the look is open (research b904).
    pub fn fade_alpha(&self) -> f32 {
        self.fade.lock().map(|f| f.alpha).unwrap_or(0.0)
    }
}

/// The fade object on the game clock: whole 60 Hz ticks from the frame time, the last alpha, the finishes seen.
#[derive(Default)]
pub struct FadeHost {
    pub fade: Fade,
    pub alpha: f32,
    finished: [bool; 4],
    carry: f32,
}

impl FadeHost {
    fn take(&mut self, msgs: Vec<FadeMsg>) {
        for m in msgs {
            match m {
                FadeMsg::Alpha(a) => self.alpha = a,
                FadeMsg::Other(_) => {}
                FadeMsg::Finished(mode) => self.finished[mode as usize] = true,
            }
        }
    }

    pub fn advance(&mut self, dt: f32) {
        self.carry += dt.max(0.0);
        let step = self.fade.params.step.max(1e-4);
        let mut n = 0;
        while self.carry >= step && n < 60 {
            self.carry -= step;
            let msgs = self.fade.tick();
            self.take(msgs);
            n += 1;
        }
        if n == 60 {
            self.carry = 0.0;
        }
    }
}

/// FadeIn (0) / FadeOut (1), 8257B040: arg1 seconds (lenient float); done on the fade's finish message for its own
/// mode; undo cancels every slot (82D5C010, overlay off at once); stop does nothing.
pub struct FadeHandler {
    host: Arc<Mutex<FadeHost>>,
    mode: FadeMode,
}

impl Handler for FadeHandler {
    fn start(&mut self, event: &Event) {
        let seconds = event.args[0].as_deref().map(lenient_float).unwrap_or(0.0);
        if let Ok(mut h) = self.host.lock() {
            h.finished[self.mode as usize] = false;
            let msgs = h.fade.start(self.mode, seconds);
            h.take(msgs);
        }
        info!("PRESENTATION {} {seconds} s (fade alpha only, not drawn: NOT RETAIL YET)", event.kind);
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.host.lock().map(|h| h.finished[self.mode as usize]).unwrap_or(true)
    }
    fn undo(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.fade.cancel_all();
        }
    }
}

/// One recorded take of a speech line: its file in the speech pack and its length.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub file: String,
    pub seconds: f32,
}

/// The speech lines by (character, speech id) and the eSk8Characters speaker names (`menu-tables.json` speakers). Built
/// from the speech pack's index; empty without the pack (the tutorials then run silent).
#[derive(Default)]
pub struct SpeechLines {
    pub speakers: Vec<String>,
    /// A line's takes in nisresident.big's file-table order (824A5A08).
    pub lines: BTreeMap<(u32, u32), Vec<Take>>,
    /// Per line: the take order this pass and the cursor (82482130).
    picks: BTreeMap<(u32, u32), (Vec<usize>, usize)>,
    /// The shuffle's random source (retail: the global PRNG 82A8AF10; ours seeded, so runs repeat).
    rng: u32,
    /// Seconds left of the line playing now (one stream: a request meanwhile does not play, b1014).
    pub playing: f32,
}

impl SpeechLines {
    pub fn from_index(speakers: Vec<String>, lines: BTreeMap<(u32, u32), Vec<Take>>) -> Self {
        Self { speakers, lines, picks: BTreeMap::new(), rng: 0x9E37_79B9, playing: 0.0 }
    }

    fn random(&mut self) -> u32 {
        if self.rng == 0 {
            self.rng = 0x9E37_79B9;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    /// 82482130: takes play round-robin; at the start of each pass a line with more than 2 takes is shuffled with
    /// count / 2 swaps of random pairs (824821C0), so 2 takes alternate in file order.
    pub fn pick(&mut self, line: (u32, u32)) -> Option<Take> {
        let count = self.lines.get(&line)?.len();
        if count == 0 {
            return None;
        }
        let (mut order, cursor) = self.picks.remove(&line).unwrap_or_else(|| ((0..count).collect(), 0));
        if cursor == 0 && count > 2 {
            for _ in 0..count / 2 {
                let (a, b) = (self.random() as usize % count, self.random() as usize % count);
                order.swap(a, b);
            }
        }
        let take = order[cursor];
        self.picks.insert(line, (order, (cursor + 1) % count));
        self.lines.get(&line).map(|t| t[take].clone())
    }

    /// 8257C308: the speaker name's eSk8Characters id (exact name).
    pub fn character(&self, speaker: &str) -> Option<u32> {
        self.speakers.iter().position(|s| s == speaker).map(|i| i as u32)
    }
}

/// A line a Speech event started.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechPlay {
    pub file: String,
    pub character: u32,
    pub id: u32,
    pub seconds: f32,
}

/// Speech (2) / SpeechNoWait (3), 8257C308 (b874): arg1 the speaker (eSk8Characters name), arg2 the speech id (atoi).
/// Speech holds its group until the line ends or 10.0 s (821963E4), SpeechNoWait finishes at once.
/// The take: `SpeechLines::pick` (b1014). NOT RETAIL YET: the Unknown speaker's AudioCharacterOverride attribute;
/// Coach Frank's quit line (31 / 5706) queued after the current line.
pub struct SpeechHandler {
    lines: Arc<Mutex<SpeechLines>>,
    out: Arc<Mutex<Vec<SpeechPlay>>>,
    cast: Arc<Mutex<Vec<CastSpeech>>>,
    wait: bool,
    left: f32,
}

/// A cast line a Speech event asked for: the speaker's character (the eSk8Characters index, also its main-cast
/// voice) and the main-cast event of the speech id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastSpeech {
    pub character: u32,
    pub event: u16,
    pub id: u32,
}

/// The first NIS speech id: lower ids are cast / announcer / camera-man lines (824A4EE8: `4999 < id`).
pub const NIS_FIRST_ID: u32 = 5000;

/// Retail's speech id -> main-cast event table (TU3 `8224F1B8`, 73 rows of [event, id], read by 824AC050). Retail
/// values as the default; data a mod or a later setup export can replace.
pub const CAST_SPEECH_EVENTS: [(u16, u32); 73] = [(0, 101), (1, 104), (3, 130), (6, 202), (7, 308), (8, 309), (9, 310), (11, 601), (14, 901), (15, 902), (16, 903), (17, 904), (18, 908), (19, 909), (20, 910), (77, 501), (115, 201), (125, 906), (129, 1706), (131, 1705), (133, 1704), (135, 1703), (136, 1002), (137, 1003), (138, 1006), (141, 1014), (193, 1011), (195, 1010), (213, 1005), (241, 400), (247, 338), (248, 312), (250, 912), (251, 307), (253, 344), (254, 311), (255, 1307), (257, 1232), (258, 1233), (259, 1234), (260, 1235), (261, 1236), (262, 1237), (263, 1238), (264, 1239), (265, 1201), (266, 1203), (267, 1204), (268, 1205), (269, 1206), (270, 1208), (271, 1207), (272, 1209), (273, 1210), (274, 1215), (275, 1216), (276, 1217), (277, 1218), (278, 1221), (279, 1222), (280, 1223), (281, 1225), (282, 1226), (283, 1227), (284, 1230), (285, 1231), (286, 1224), (287, 150), (288, 151), (289, 1707), (290, 911), (292, 1015), (293, 1016)];

/// The main-cast event of a cast speech id (the first row with that id, as 824AC050 scans).
pub fn cast_event(id: u32) -> Option<u16> {
    CAST_SPEECH_EVENTS.iter().find(|r| r.1 == id).map(|r| r.0)
}

/// Speech's own limit (821963E4).
pub const SPEECH_TIMEOUT: f32 = 10.0;

impl Handler for SpeechHandler {
    fn start(&mut self, event: &Event) {
        self.left = 0.0;
        let speaker = event.args[0].as_deref().unwrap_or("");
        let id = event.args[1].as_deref().map(lenient_float).unwrap_or(0.0) as u32;
        let Ok(mut lines) = self.lines.lock() else { return };
        let Some(character) = lines.character(speaker) else {
            info!("PRESENTATION {} {speaker} {id}: unknown speaker (no speaker table?)", event.kind);
            return;
        };
        // Ids under 5000 are cast lines, not NIS (Speech_Play 824A4EE8): the id's main-cast event from retail's table
        // (824AC050), asked of the speaker on the world speech's main cast. The event does not wait on them.
        if id < NIS_FIRST_ID {
            match cast_event(id) {
                Some(cast_event) => {
                    info!("PRESENTATION {} {speaker} ({character}) {id}: main-cast event {cast_event}", event.kind);
                    if let Ok(mut out) = self.cast.lock() {
                        out.push(CastSpeech { character, event: cast_event, id });
                    }
                }
                None => info!("PRESENTATION {} {speaker} ({character}) {id}: no main-cast event for this id", event.kind),
            }
            return;
        }
        // A line already playing: the request ends at once (Started + Ended on the next update, b1014).
        if lines.playing > 0.0 {
            info!("PRESENTATION {} {speaker} ({character}) {id}: a line is playing, not played", event.kind);
            return;
        }
        let Some(file) = lines.pick((character, id)) else {
            info!("PRESENTATION {} {speaker} ({character}) {id}: no line in the export", event.kind);
            return;
        };
        let Take { file, seconds } = file;
        info!("PRESENTATION {} {speaker} ({character}) {id}: {file} {seconds:.2} s", event.kind);
        lines.playing = seconds;
        if self.wait {
            self.left = seconds.min(SPEECH_TIMEOUT);
        }
        if let Ok(mut out) = self.out.lock() {
            out.push(SpeechPlay { file, character, id, seconds });
        }
    }
    fn update(&mut self, _event: &Event, dt: f32) {
        self.left -= dt;
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.left <= 0.0
    }
    fn stop(&mut self, _event: &Event) {
        self.left = 0.0;
    }
}

/// GrantAchievement: the career grants the named achievement (done at once).
pub struct GrantHandler {
    grants: Arc<Mutex<Vec<String>>>,
}

impl Handler for GrantHandler {
    fn start(&mut self, event: &Event) {
        if let (Some(name), Ok(mut g)) = (event.args[0].clone(), self.grants.lock()) {
            g.push(name);
        }
    }
}

/// The presentation sim controller (owner +0x1C8, research b900 §5, b902 §2): its rate as a timestep (0 = not set),
/// the fix in air (+0xC), the input restriction mask (+0x10), objective evaluation while paused (controller +8 ->
/// +0x80) and the PauseSim requests (mode 5 of the pause manager; the Vita's session holds the world itself).
#[derive(Default)]
pub struct SimControl {
    pub timestep: f32,
    pub fix_in_air: bool,
    pub input_mask: u32,
    pub eval_while_paused: bool,
    /// PauseSim (true) and UnpauseSim (false) in order, for the director to apply.
    pub pause_ops: Vec<bool>,
    /// The world is held by a PauseSim (as of the director's last apply).
    pub paused: bool,
    /// The world does not step, as of the director's last apply.
    pub world_paused: bool,
}

impl SimControl {
    /// Handler stop 82579B90: unfix, evaluation off, unpause, rate restored, restrictions cleared.
    pub fn stop_all(&mut self) {
        self.fix_in_air = false;
        self.eval_while_paused = false;
        self.pause_ops.push(false);
        self.restore();
        self.input_mask = 0;
    }

    /// vt+0x80: +0x14 = 0, so the controller stops posting and the sim returns to 1/60 about 2 ticks later.
    pub fn restore(&mut self) {
        if self.timestep > 0.0 {
            info!("PRESENTATION RestoreSimRate (timestep {:.4} -> normal)", self.timestep);
        }
        self.timestep = 0.0;
    }
}

/// SetSimRate (47, 8282A2F8 via the handler): timestep 1 / atof(arg1), arg1 a tick rate ("30" = 30 ticks a second,
/// half speed against 60); undo restores. RestoreSimRate (48). Both done at once; the handlers' stop (82579B90)
/// restores the rate.
pub struct SimRateHandler {
    host: Arc<Mutex<SimControl>>,
    set: bool,
}

impl Handler for SimRateHandler {
    fn start(&mut self, event: &Event) {
        let Ok(mut s) = self.host.lock() else { return };
        if !self.set {
            s.restore();
            return;
        }
        let rate = event.args[0].as_deref().map(lenient_float).unwrap_or(0.0);
        if rate > 0.0 {
            s.timestep = 1.0 / rate;
            info!("PRESENTATION SetSimRate {rate} (timestep {:.4})", s.timestep);
        } else {
            info!("PRESENTATION SetSimRate {:?}: not a rate, ignored", event.args[0]);
        }
    }
    fn undo(&mut self, _event: &Event) {
        if self.set {
            if let Ok(mut s) = self.host.lock() {
                s.restore();
            }
        }
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut s) = self.host.lock() {
            s.stop_all();
        }
    }
}

/// The sim controller's other types (b900 §5): all done at once; undo per type; stop resets everything (82579B90).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimOp {
    /// FixSkaterInAir 35 (vt+0x64, 82561D40: +0xC = 1) / UnfixSkaterInAir 36 (vt+0x68).
    Fix,
    Unfix,
    /// EvaluateObjectivesWhileSimPaused 43 / StopEvaluating... 44 (vt+0x84(1 / 0)).
    Eval,
    StopEval,
    /// PauseSim 45 (vt+0x74) / UnpauseSim 46 (vt+0x78).
    Pause,
    Unpause,
    /// EnableInputRestriction 51 (vt+0x6C(atoi(arg1)): mask |= arg) / ClearInputRestrictions 52 (vt+0x70: mask = 0).
    Restrict,
    ClearRestrict,
}

pub struct SimStateHandler {
    host: Arc<Mutex<SimControl>>,
    op: SimOp,
}

impl Handler for SimStateHandler {
    fn start(&mut self, event: &Event) {
        let Ok(mut s) = self.host.lock() else { return };
        match self.op {
            SimOp::Fix => s.fix_in_air = true,
            SimOp::Unfix => s.fix_in_air = false,
            SimOp::Eval => s.eval_while_paused = true,
            SimOp::StopEval => s.eval_while_paused = false,
            SimOp::Pause => s.pause_ops.push(true),
            SimOp::Unpause => s.pause_ops.push(false),
            SimOp::Restrict => s.input_mask |= event.args[0].as_deref().map(atoi).unwrap_or(0) as u32,
            SimOp::ClearRestrict => s.input_mask = 0,
        }
        info!("PRESENTATION {} {:?} (mask {:#x})", event.kind, event.args[0], s.input_mask);
    }
    fn undo(&mut self, _event: &Event) {
        let Ok(mut s) = self.host.lock() else { return };
        match self.op {
            SimOp::Fix => s.fix_in_air = false,
            SimOp::Eval => s.eval_while_paused = false,
            SimOp::Pause => s.pause_ops.push(false),
            SimOp::Restrict => s.input_mask = 0,
            _ => {}
        }
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut s) = self.host.lock() {
            s.stop_all();
        }
    }
}

/// C atoi: leading spaces, a sign, then digits; anything else ends it (0 with no digits).
fn atoi(text: &str) -> i32 {
    let t = text.trim_start();
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let n = rest.bytes().take_while(u8::is_ascii_digit).fold(0i64, |n, d| (n * 10 + i64::from(d - b'0')).min(i64::from(i32::MAX) + 1));
    (if neg { -n } else { n }) as i32
}

/// The local player's presentation state outside the sim controller: the pin (cMsgPinPlayer) and the session
/// marker blocks (the TeleportManager's lists +0x48 set / +0x98 use, 82D55710..82D558B8).
#[derive(Default, Debug)]
pub struct PlayerHost {
    pub pinned: bool,
    pub set_marker_blocked: bool,
    pub use_marker_blocked: bool,
    /// DisableObjectDropper / EnableObjectDropper: the Object Dropper may not open.
    pub dropper_blocked: bool,
    /// AddAllObjectDropperInputFilters / RemoveObjectDropperInputFilter: the editor actions still allowed (None: all).
    pub dropper_filter: Option<std::collections::BTreeSet<String>>,
    /// ClearDMOsWithinVolume: the volumes whose dynamic props are to be removed (taken by the director).
    pub dropper_clears: Vec<u64>,
    /// CentralMessage text ids for the central HUD (slot 1).
    pub central: Vec<String>,
}

/// PinLocalPlayer 6 / UnpinLocalPlayer 7 (8257C938): posts cMsgPinPlayer(type == Pin), the message AI.PinAI posts
/// for the local player (8284ADC8), so the same pin as a contest's or race's; done at once. Undo (8257C9D8): only a
/// Pin unpins. Stop (8257C8B8): always unpins.
pub struct PinHandler {
    host: Arc<Mutex<PlayerHost>>,
    pin: bool,
}

impl Handler for PinHandler {
    fn start(&mut self, event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.pinned = self.pin;
        }
        info!("PRESENTATION {}", event.kind);
    }
    fn undo(&mut self, _event: &Event) {
        if self.pin {
            if let Ok(mut h) = self.host.lock() {
                h.pinned = false;
            }
        }
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.pinned = false;
        }
    }
}

/// Enable / DisableSetSessionMarker 11 / 12 and Enable / DisableUseSessionMarker 13 / 14 (8257A960): Disable adds the
/// local player to the list, Enable removes it; undo does the opposite (8257AA28); done at once.
pub struct SessionMarkerHandler {
    host: Arc<Mutex<PlayerHost>>,
    use_list: bool,
    block: bool,
}

impl SessionMarkerHandler {
    fn set(&self, block: bool) {
        if let Ok(mut h) = self.host.lock() {
            if self.use_list {
                h.use_marker_blocked = block;
            } else {
                h.set_marker_blocked = block;
            }
        }
    }
}

impl Handler for SessionMarkerHandler {
    fn start(&mut self, event: &Event) {
        self.set(self.block);
        info!("PRESENTATION {}", event.kind);
    }
    fn undo(&mut self, _event: &Event) {
        self.set(!self.block);
    }
}

/// DisableObjectDropper / EnableObjectDropper (film_skpk_univ_01): the Object Dropper may not open / may again; done
/// at once, undone by the other (NOT RETAIL YET: the handlers are not read; ours blocks opening the editor).
pub struct DropperBlockHandler {
    host: Arc<Mutex<PlayerHost>>,
    block: bool,
}

impl Handler for DropperBlockHandler {
    fn start(&mut self, event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.dropper_blocked = self.block;
        }
        info!("PRESENTATION {}", event.kind);
    }
    fn undo(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.dropper_blocked = !self.block;
        }
    }
}

/// AddAllObjectDropperInputFilters (every editor action refused) / RemoveObjectDropperInputFilter(name) (that action allowed
/// again), the park lessons' way of teaching one button at a time (NOT RETAIL YET: the handlers are not read; ours gates the
/// editor's actions by the names, `Editor::set_filter`). Done at once.
pub struct DropperFilterHandler {
    host: Arc<Mutex<PlayerHost>>,
    add_all: bool,
}

impl Handler for DropperFilterHandler {
    fn start(&mut self, event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            if self.add_all {
                h.dropper_filter = Some(Default::default());
            } else if let (Some(allowed), Some(name)) = (h.dropper_filter.as_mut(), event.args[0].as_ref()) {
                allowed.insert(name.clone());
            }
        }
    }
}

/// ClearDMOsWithinVolume(volume id): retail (handler 82579B20 -> 8255F3A0) finds the DMO volume by its 64-bit id in the three
/// DMO tables and has the two DMO managers clear what stands in it [code]; ours removes the dropper's dynamic props standing in
/// the volume (the park lessons clear the layout's props from their practice areas). Done at once.
pub struct ClearDmosHandler {
    host: Arc<Mutex<PlayerHost>>,
}

impl Handler for ClearDmosHandler {
    fn start(&mut self, event: &Event) {
        if let (Ok(mut h), Some(volume)) = (self.host.lock(), event.args[0].as_ref().and_then(|a| a.parse::<u64>().ok())) {
            h.dropper_clears.push(volume);
        }
    }
}

/// An event with nothing for the Vita to do: done at once.
pub struct DoneHandler;

impl Handler for DoneHandler {
    fn start(&mut self, _event: &Event) {}
}

/// CentralMessage 23 (HUD group 82578A80): arg1 (null: ID_COMMON_UNKNOWN) into the central HUD's first slot; done
/// at once. Undo / stop: nothing.
pub struct CentralHandler {
    host: Arc<Mutex<PlayerHost>>,
}

impl Handler for CentralHandler {
    fn start(&mut self, event: &Event) {
        let id = event.args[0].clone().filter(|a| !a.is_empty()).unwrap_or_else(|| "ID_COMMON_UNKNOWN".into());
        info!("PRESENTATION CentralMessage {id}");
        if let Ok(mut h) = self.host.lock() {
            h.central.push(id);
        }
    }
}

/// The trickdisplay HUD element's part flags (element +0x8D..+0x8F; all set by its constructor in 8265A7E8).
/// The HUD's update (82666BC0) sends screen events 20 / 22 / 24 for a hidden part and 21 / 23 / 25 for a shown one.
/// The movie's SetState: 20 / 21 = the multiplier, 24 / 25 = the score, and 22 / 23 have no handler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrickDisplayParts {
    pub shown: [bool; 3],
}

impl Default for TrickDisplayParts {
    fn default() -> Self {
        Self { shown: [true; 3] }
    }
}

impl TrickDisplayParts {
    /// The screen events for the parts that differ from `applied`.
    pub fn states(&self, applied: [bool; 3]) -> Vec<u32> {
        (0..3).filter(|&i| self.shown[i] != applied[i]).map(|i| 20 + 2 * i as u32 + self.shown[i] as u32).collect()
    }
}

/// ActivateMinimalScoringHUD (49) hides the three parts and DeactivateMinimalScoringHUD (50) shows them (82578A80).
/// Undo does the opposite (82579478). Stop shows them (825799F8). Both are done at once.
pub struct MinimalScoringHandler {
    host: Arc<Mutex<TrickDisplayParts>>,
    minimal: bool,
}

impl MinimalScoringHandler {
    fn set(&self, shown: bool) {
        if let Ok(mut h) = self.host.lock() {
            h.shown = [shown; 3];
        }
    }
}

impl Handler for MinimalScoringHandler {
    fn start(&mut self, _event: &Event) {
        self.set(!self.minimal);
    }
    fn undo(&mut self, _event: &Event) {
        self.set(self.minimal);
    }
    fn stop(&mut self, _event: &Event) {
        self.set(true);
    }
}

/// SFX (type 65, research b874): hash64(arg1) to the audio object's vt+0x2C(hash, 0), the call Audio_PlayFeSound makes,
/// so it plays the `fe` record named arg1; done at once.
pub struct SfxHandler {
    out: Arc<Mutex<Vec<String>>>,
}

impl Handler for SfxHandler {
    fn start(&mut self, event: &Event) {
        if let (Some(name), Ok(mut out)) = (event.args[0].clone().filter(|n| !n.is_empty()), self.out.lock()) {
            info!("PRESENTATION SFX {name}");
            out.push(name);
        }
    }
}

/// The scene's teleport request and its end report (the tutorial resolves the locator and moves the skater).
#[derive(Default, Debug)]
pub struct TeleportHost {
    /// A locator name the game has not taken yet.
    pub request: Option<String>,
    /// The teleport is done (or could not be made).
    pub finished: bool,
}

/// TeleportLocalPlayer (type 8, start 8257A628, research b874): with arg2 empty, a teleport to locator arg1 with
/// the 0.5 s transition (82D54C90), done when the transition ends (8257A7D8). NOT RETAIL YET: arg2 (a named target
/// through the teleport subsystem's vt+0x24) is logged and done at once; no exported row sets it.
pub struct TeleportHandler {
    host: Arc<Mutex<TeleportHost>>,
}

impl Handler for TeleportHandler {
    fn start(&mut self, event: &Event) {
        let Ok(mut h) = self.host.lock() else { return };
        let target = event.args[0].clone().filter(|n| !n.is_empty());
        if event.args[1].as_deref().is_some_and(|a| !a.is_empty()) || target.is_none() {
            info!("PRESENTATION TeleportLocalPlayer {:?} (not ported: done at once)", event.args);
            h.request = None;
            h.finished = true;
            return;
        }
        info!("PRESENTATION TeleportLocalPlayer {target:?}");
        h.request = target;
        h.finished = false;
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.host.lock().map(|h| h.finished).unwrap_or(true)
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.request = None;
            h.finished = true;
        }
    }
}

/// The tutorial callout's instruction and HUD component (skate-core `challenges::callout`); the states it produced
/// wait in `states` until the challenge HUD takes them.
#[derive(Default)]
pub struct CalloutHost {
    pub instruction: Instruction,
    pub panel: Panel,
    /// PlayerStance_IsRegular is false (the gestures re-place on a change, state 77).
    pub goofy: bool,
    pub states: Vec<i32>,
}

impl CalloutHost {
    pub fn update(&mut self, dt: f32) {
        let states = self.panel.update(&self.instruction, dt, !self.goofy);
        for s in &states {
            info!("PRESENTATION callout state {s} key {} text {}", self.instruction.key, self.instruction.text);
        }
        self.states.extend(states);
    }
}

/// ShowTutorialCalloutHUD (20): arg1 the gesture record key (empty = text only), arg2 the text; HideTutorialCalloutHUD
/// (21). Both done at once.
pub struct CalloutHandler {
    host: Arc<Mutex<CalloutHost>>,
    show: bool,
}

impl Handler for CalloutHandler {
    fn start(&mut self, event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            if self.show {
                h.instruction.show(event.args[0].as_deref(), event.args[1].as_deref().unwrap_or(""));
            } else {
                h.instruction.hide();
            }
        }
    }
}

/// 82AE9028: skips leading characters that cannot start a number, then reads the longest float prefix.
fn lenient_float(s: &str) -> f32 {
    let start = s.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.').unwrap_or(s.len());
    let rest = &s[start..];
    (1..=rest.len()).rev().filter(|&i| rest.is_char_boundary(i)).find_map(|i| rest[..i].parse::<f32>().ok()).unwrap_or(0.0)
}

/// One event type's behavior (retail start / update / done / undo / stop slots; b900).
pub trait Handler: Send + Sync {
    fn start(&mut self, event: &Event);
    fn update(&mut self, _event: &Event, _dt: f32) {}
    /// Instant types are done at once.
    fn is_done(&mut self, _event: &Event) -> bool {
        true
    }
    fn undo(&mut self, _event: &Event) {}
    fn stop(&mut self, _event: &Event) {}
}

/// The NIS scenes (Phase 5 C11g, upstream `NisHandler`): the host that shows them (the Vita's app, when `nis.pak` is
/// on the card) takes the request and reports the end; without one the event is done at once, so no group waits.
#[derive(Default, Debug)]
pub struct NisHost {
    /// A host shows scenes.
    pub available: bool,
    /// A scene to start, until the director takes it.
    pub request: Option<String>,
    /// A scene is asked for or playing.
    pub running: bool,
    /// The running scene was removed (its group): the host drops it.
    pub stopped: bool,
}

impl NisHost {
    /// The host's report: the scene ended or was skipped (or could not be shown).
    pub fn finished(&mut self) {
        self.running = false;
        self.request = None;
    }
}

/// NIS (type 5): holds its group until the scene ends; stop ends the scene.
pub struct NisHandler {
    host: Arc<Mutex<NisHost>>,
}

impl Handler for NisHandler {
    fn start(&mut self, event: &Event) {
        let Ok(mut h) = self.host.lock() else { return };
        match (&event.args[0], h.available) {
            (Some(name), true) => {
                h.request = Some(name.clone());
                h.running = true;
                h.stopped = false;
                info!("PRESENTATION NIS {name}");
            }
            _ => info!("PRESENTATION NIS {:?}: no scene host, done at once", event.args[0]),
        }
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.host.lock().map(|h| !h.running).unwrap_or(true)
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            if h.running {
                h.finished();
                h.stopped = true;
            }
        }
    }
}

/// A type whose host is not ported yet: logged, done at once (NOT RETAIL YET for the waiting types such as NIS, FMV,
/// Speech, which retail holds until their end message).
pub struct Stub;

impl Handler for Stub {
    fn start(&mut self, event: &Event) {
        info!("PRESENTATION stub {} {:?} (not ported: done at once)", event.kind, event.args);
    }
}

/// Wait (type 4, 8257C820): holds the group for arg1 seconds of game time (atof; an unreadable number waits 0).
#[derive(Default)]
pub struct Wait {
    left: f32,
}

impl Handler for Wait {
    fn start(&mut self, event: &Event) {
        self.left = event.args[0].as_deref().and_then(|a| a.trim().parse::<f32>().ok()).unwrap_or(0.0);
    }
    fn update(&mut self, _event: &Event, dt: f32) {
        self.left -= dt;
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.left <= 0.0
    }
    fn stop(&mut self, _event: &Event) {
        self.left = 0.0;
    }
}

/// Who registered a handler: the engine's own, or a mod (dropped with `remove_mod`, the engine's comes back).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Engine,
    Mod(String),
}

struct Entry {
    handler: Box<dyn Handler>,
    source: Source,
}

/// The handler map (retail's map by type; R11). Unknown names log once per event and finish.
pub struct Registry {
    engine: BTreeMap<String, Box<dyn Handler>>,
    overrides: BTreeMap<String, Entry>,
}

impl Default for Registry {
    /// Every retail type: Wait ported, the rest logged stubs.
    fn default() -> Self {
        let mut engine: BTreeMap<String, Box<dyn Handler>> = EVENT_TYPES.iter().map(|n| (n.to_string(), Box::new(Stub) as Box<dyn Handler>)).collect();
        engine.insert("Wait".into(), Box::new(Wait::default()));
        Self { engine, overrides: BTreeMap::new() }
    }
}

impl Registry {
    /// The engine's handler for a type (a ported host replacing its stub).
    pub fn set_engine(&mut self, kind: &str, handler: Box<dyn Handler>) {
        self.engine.insert(kind.into(), handler);
    }

    /// A mod's handler: a new type, or an override of a retail one while the mod is on.
    pub fn set_mod(&mut self, mod_id: &str, kind: &str, handler: Box<dyn Handler>) {
        self.overrides.insert(kind.into(), Entry { handler, source: Source::Mod(mod_id.into()) });
    }

    /// Mod disable: its handlers go (the manager's `remove_owner` stops its running events first).
    pub fn remove_mod(&mut self, mod_id: &str) {
        self.overrides.retain(|_, e| e.source != Source::Mod(mod_id.into()));
    }

    pub fn source(&self, kind: &str) -> Option<Source> {
        match self.overrides.get(kind) {
            Some(e) => Some(e.source.clone()),
            None => self.engine.contains_key(kind).then_some(Source::Engine),
        }
    }

    fn get(&mut self, kind: &str) -> Option<&mut Box<dyn Handler>> {
        match self.overrides.get_mut(kind) {
            Some(e) => Some(&mut e.handler),
            None => self.engine.get_mut(kind),
        }
    }
}

impl Handlers for Registry {
    fn start(&mut self, event: &Event) {
        match self.get(&event.kind) {
            Some(h) => h.start(event),
            None => info!("PRESENTATION unknown type {} {:?}: done at once", event.kind, event.args),
        }
    }
    fn update(&mut self, event: &Event, dt: f32) {
        if let Some(h) = self.get(&event.kind) {
            h.update(event, dt);
        }
    }
    fn is_done(&mut self, event: &Event) -> bool {
        self.get(&event.kind).is_none_or(|h| h.is_done(event))
    }
    fn undo(&mut self, event: &Event) {
        if let Some(h) = self.get(&event.kind) {
            h.undo(event);
        }
    }
    fn stop(&mut self, event: &Event) {
        if let Some(h) = self.get(&event.kind) {
            h.stop(event);
        }
    }
}


#[cfg(test)]
mod nis_tests {
    use super::*;

    fn play() -> Event {
        Event { kind: "NIS".into(), args: [Some("tut_sksc_01".into()), None], mask: 0 }
    }

    #[test]
    fn a_scene_holds_its_event_only_with_a_host_and_until_its_end_or_removal() {
        let host = Arc::new(Mutex::new(NisHost::default()));
        let mut h = NisHandler { host: host.clone() };
        let event = play();
        // No host (a headless run, no nis.pak): done at once.
        h.start(&event);
        assert!(h.is_done(&event) && host.lock().unwrap().request.is_none());
        host.lock().unwrap().available = true;
        h.start(&event);
        assert_eq!(host.lock().unwrap().request.as_deref(), Some("tut_sksc_01"));
        assert!(!h.is_done(&event));
        host.lock().unwrap().finished();
        assert!(h.is_done(&event) && !host.lock().unwrap().stopped);
        // Removed while playing: the host is told to drop it.
        h.start(&event);
        h.stop(&event);
        let n = host.lock().unwrap();
        assert!(!n.running && n.stopped && n.request.is_none());
    }
}
