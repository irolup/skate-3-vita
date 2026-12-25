//! The challenge sign-up on the main thread (Phase 5 C7): the prompt over a spot whose sign-up sphere holds the player,
//! D-pad Up (the teleporters' key) asking, the pick popup with several spots in range, the poster, and the challenge
//! screens' lifetime (loaded at the sign-up, kept through the run and the reward screens, dropped when idle). The
//! simulation thread (`challenge_flow.rs`) owns the run; this raises the request it takes.
use skate_core::challenges::poster::{Outcome, Poster};
use skate_core::fe_popup::PopupRequest;
use vita_render::apt::Apt;

use crate::challenge_flow::{ListingInfo, Request};
use crate::fe_menus::FeMenus;
use crate::lab::Shared;

pub const PICK_POPUP: &str = "engine:challenge.pick";
/// The overlay text and the pick popup's title with several challenges in range (82665DA0 / 826660F0, b851).
const MULTIPLE_CHALLENGES: &str = "ID_SIGNUP_MULTIPLIESIGNUP_SIGNUPHUD";
/// At most this many challenges in the pick popup (826660F0).
const PICK_MAX: usize = 4;
/// A press counts only once the prompt has shown this long (retail: 15 component ticks at 30 a second, b854).
const REPRESS_DELAY_SECONDS: f32 = 15.0 / 30.0;
/// Frames the screens stay loaded after the last thing that needed them (a run's reward screens come a moment after
/// its result).
const IDLE_FRAMES: u32 = 360;

#[derive(Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    /// The pick popup is up for these spots.
    Picking(Vec<String>),
    /// The poster of this spot waits for the screens (then shows).
    Posting(String),
    Posted(String),
    /// A challenge offered without a spot (the career's first): its card waits for the screens, then shows; Start
    /// signs up through the Challenge Map's path (it travels to the challenge when needed).
    Offering(String),
    Offered(String),
    /// A lot's activity list waits for the screens (then shows as a poster does).
    Listing(String),
}

/// What the host gives the game this frame.
#[derive(Default)]
pub struct Output {
    /// The prompt's text id and overlay state (None: no spot in range).
    pub prompt: Option<(String, i32)>,
    pub popup: Option<PopupRequest>,
    /// A modal screen is up: the game's pad reads nothing.
    pub modal: bool,
}

#[derive(Default)]
pub struct ChallengeHost {
    phase: Phase,
    /// The end options' More Activities: this lot's list opens once the run is gone (825EE270).
    reopen_lot: Option<String>,
    prompt_age: f32,
    idle: u32,
}

impl ChallengeHost {
    /// The challenge whose sign-up card is on screen.
    pub fn card(&self) -> Option<&str> {
        match &self.phase {
            Phase::Posted(id) | Phase::Offered(id) => Some(id),
            _ => None,
        }
    }

    pub fn modal(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Once a frame. `up`: D-pad Up newly pressed (without LB); `blocked`: another prompt (a teleporter) owns the press.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, fe: &mut FeMenus, apt: &mut Apt, s: &mut Shared, career: Option<&crate::career::Career>, playing: bool, up: bool,
                 blocked: bool, dt: f32) -> Output {
        let mut out = Output::default();
        self.tutorial_screens(fe, s, career);
        // The Challenge Map's info component (CM4) shows the picked challenge as its sign-up card would; a row the listings
        // lack shows the options alone.
        if let Some(id) = fe.challenge_info_wanted() {
            // An own the lot lists its activities instead (retail's mode 6).
            if let Some(rows) = career.and_then(|c| c.lot_rows(&id)) {
                fe.set_lot_activities(rows);
            } else {
                let other_world = s.challenge_listings.iter().all(|l| l.id != id).then(|| crate::challenge_flow::listing_anywhere(&id)).flatten();
                let view = match (s.challenge_listings.iter().find(|l| l.id == id).or(other_world.as_ref()), career) {
                    (Some(l), Some(c)) => c.poster_view(l),
                    _ => skate_core::challenges::poster::PosterView { challenge_id: id, ..Default::default() },
                };
                fe.set_challenge_info(view);
            }
        }
        let running = s.challenge_running.is_some();
        if !playing || running {
            if self.phase != Phase::Idle {
                if let Some(p) = fe.poster() {
                    p.poster = None;
                    p.outcome = None;
                }
            }
            self.phase = Phase::Idle;
            self.prompt_age = 0.0;
            // Not while an intro scene plays: their load (5 MB, 17 MB of small blocks while it parses) with the scene filled the heap.
            self.keep_or_drop_screens(fe, apt, career, running, s.challenge_hud_ready && !(s.nis.is_some() && !s.nis_done));
            return out;
        }
        let near: Vec<&ListingInfo> = s.challenge_near.iter().filter_map(|id| s.challenge_listings.iter().find(|l| &l.id == id)).collect();
        if self.phase == Phase::Idle {
            if let Some(id) = s.challenge_offer.take() {
                println!("CHALLENGE offered {id}: its card first");
                self.phase = Phase::Offering(id);
            }
        }
        // After the run's own reward screens.
        if self.phase == Phase::Idle && fe.rewards().is_none_or(|r| r.open.is_none()) && !career.is_some_and(|c| c.summary_waiting()) {
            if let Some(lot) = self.reopen_lot.take() {
                self.phase = Phase::Listing(lot);
            }
        }
        match std::mem::take(&mut self.phase) {
            Phase::Listing(lot) => {
                if fe.challenge_screens_ready() {
                    let listing = |id: &str| s.challenge_listings.iter().find(|l| l.id == id).cloned();
                    if let (Some(list), Some(p)) = (career.and_then(|c| c.lot_list(&lot, listing)), fe.poster()) {
                        println!("CHALLENGE more activities of {lot}: {} rows", list.rows.len());
                        p.poster = Some(Poster::lot(list));
                        self.phase = Phase::Posted(lot);
                    }
                } else if fe.challenge_screens_loaded() || fe.load_challenge_screens() {
                    self.phase = Phase::Listing(lot);
                }
            }
            Phase::Offering(id) => {
                if fe.challenge_screens_ready() {
                    match (s.challenge_listings.iter().find(|l| l.id == id), career, fe.poster()) {
                        (Some(l), Some(c), Some(p)) => {
                            p.poster = Some(Poster::new(c.poster_view(l)));
                            self.phase = Phase::Offered(id);
                        }
                        _ => {
                            println!("CHALLENGE offered {id}: no card to show, signing up at once");
                            s.challenge_map_sign_up = Some(id);
                        }
                    }
                } else if fe.challenge_screens_loaded() || fe.load_challenge_screens() {
                    self.phase = Phase::Offering(id);
                } else {
                    println!("CHALLENGE offered {id}: no poster, signing up at once");
                    s.challenge_map_sign_up = Some(id);
                }
            }
            Phase::Offered(id) => match fe.poster().map(|p| (p.outcome.take(), p.poster.is_some())) {
                Some((Some(Outcome::Start(_)), _)) => {
                    println!("CHALLENGE offered card: Start {id}");
                    s.challenge_map_sign_up = Some(id);
                }
                // B: the player is free; the challenge stays on the map.
                Some((Some(_), _)) | Some((None, false)) | None => self.prompt_age = 0.0,
                Some((None, true)) => self.phase = Phase::Offered(id),
            },
            Phase::Idle => {
                if near.is_empty() || blocked {
                    self.prompt_age = 0.0;
                } else {
                    self.prompt_age += dt;
                    let state = near[0].state;
                    let text = if near.len() == 1 { near[0].title_id.clone() } else { MULTIPLE_CHALLENGES.to_owned() };
                    out.prompt = Some((text, state));
                    if up && self.prompt_age >= REPRESS_DELAY_SECONDS {
                        if near.len() == 1 {
                            self.phase = Phase::Posting(near[0].id.clone());
                        } else {
                            let ids: Vec<String> = near.iter().take(PICK_MAX).map(|l| l.id.clone()).collect();
                            out.popup = Some(PopupRequest {
                                title: MULTIPLE_CHALLENGES.into(),
                                description: "#".into(),
                                options: near.iter().take(PICK_MAX).map(|l| l.title_id.clone()).collect(),
                                cancelable: true,
                                callback: PICK_POPUP.into(),
                                ..PopupRequest::default()
                            });
                            self.phase = Phase::Picking(ids);
                        }
                    }
                }
            }
            Phase::Picking(ids) => {
                match fe.take_challenge_pick() {
                    Some(choice) => match usize::try_from(choice).ok().and_then(|i| ids.get(i)) {
                        Some(id) => self.phase = Phase::Posting(id.clone()),
                        None => self.prompt_age = 0.0,
                    },
                    None => self.phase = Phase::Picking(ids),
                }
            }
            Phase::Posting(id) => {
                if fe.challenge_screens_ready() {
                    match (s.challenge_listings.iter().find(|l| l.id == id), career, fe.poster()) {
                        (Some(l), Some(c), Some(p)) => {
                            p.poster = Some(Poster::new(c.poster_view(l)));
                            self.phase = Phase::Posted(id);
                        }
                        _ => {
                            println!("CHALLENGE poster for {id}: nothing to show; signing up at once");
                            s.challenge_request = Some(Request::SignUp(id));
                        }
                    }
                } else if fe.challenge_screens_loaded() || fe.load_challenge_screens() {
                    // Loaded, its textures going up over the next frames.
                    self.phase = Phase::Posting(id);
                } else {
                    // The front end has no poster (or is not up): the sign-up starts at once (the poster's switch off).
                    println!("CHALLENGE no poster: signing up to {id} at once");
                    s.challenge_request = Some(Request::SignUp(id));
                }
            }
            Phase::Posted(id) => match fe.poster().map(|p| (p.outcome.take(), p.poster.is_some())) {
                // The poster's own challenge, or the activity picked in a lot's list.
                Some((Some(Outcome::Start(id)), _)) => {
                    println!("CHALLENGE poster: Start {id}");
                    s.challenge_request = Some(Request::SignUp(id));
                }
                Some((Some(_), _)) => self.prompt_age = 0.0,
                // Closed without an answer (the stage went away): do not hold the pad.
                Some((None, false)) | None => self.prompt_age = 0.0,
                Some((None, true)) => self.phase = Phase::Posted(id),
            },
        }
        out.modal = self.modal();
        // Not while an intro scene plays: their load (5 MB, 17 MB of small blocks while it parses) with the scene filled the heap.
            self.keep_or_drop_screens(fe, apt, career, running, s.challenge_hud_ready && !(s.nis.is_some() && !s.nis_done));
        out
    }

    /// A tutorial's callout changes (gestures from the Trick Guide data) and its end dialog (Continue / Retry answer back).
    fn tutorial_screens(&mut self, fe: &mut FeMenus, s: &mut Shared, career: Option<&crate::career::Career>) {
        use skate_core::challenges::end_dialog::EndDialog;
        for c in std::mem::take(&mut s.challenge_callouts) {
            let gestures = if c.text_only { Vec::new() } else { fe.callout_gestures(&c.key, c.regular) };
            s.challenge_hud.publish(|st| {
                let callout = &mut st.callout;
                callout.text = c.text.clone();
                callout.regular = c.regular;
                callout.gestures = gestures;
                callout.sent = callout.sent.wrapping_add(c.states.len() as u32);
                callout.states.extend(c.states.iter().copied());
                let over = callout.states.len().saturating_sub(16);
                callout.states.drain(..over);
            });
        }
        if let Some(req) = s.challenge_end_dialog.take() {
            let available = fe.end_dialog().is_some_and(|d| d.available);
            let loading = !available && (fe.challenge_screens_loaded() || fe.load_challenge_screens());
            match fe.end_dialog().filter(|_| available) {
                Some(d) => {
                    use skate_core::challenges::end_dialog::{CHANGE_DIFFICULTY, CONTINUE_RETRY, NONE, RETRY_QUIT};
                    d.dialog = EndDialog { passed: req.passed, killed: req.killed, ..Default::default() };
                    if let Some(slots) = req.slots {
                        // A contest: its own slots, and the other results block behind Next / Previous.
                        d.dialog.slots = slots;
                        // end_options: More Activities before Change Difficulty while the activity's lot is not owned.
                        let lot = s.challenge_running.as_deref().and_then(|id| career?.open_lot_of(id, req.passed));
                        if lot.is_some() {
                            d.dialog.slots = [slots[0], slots[1], skate_core::challenges::end_dialog::MORE_ACTIVITIES, slots[2]];
                        }
                    } else if req.results.is_some() {
                        // A race: Continue / Retry, Retry / Quit, Change Difficulty after a loss (build_results).
                        d.dialog.slots = [CONTINUE_RETRY, RETRY_QUIT, if req.passed { NONE } else { CHANGE_DIFFICULTY }, NONE];
                    }
                    d.other = req.other;
                    // The dialog can still be open from the last pick (same movie, no reopen this frame): refill it.
                    d.refill = true;
                    d.results = req.results;
                    d.team_results = req.team_results;
                    d.title = Some(req.title).filter(|t| !t.is_empty());
                    d.choice = None;
                    d.open = true;
                }
                // The screens are still loading (a challenge started without its card loads them meanwhile): the panel waits
                // for them (device 28 Nov: a tutorial's Continue / Retry card never showed, the run went on at once).
                None if loading => s.challenge_end_dialog = Some(req),
                // No end dialog movie: Continue, as upstream does.
                None => s.challenge_end_choice = Some(skate_core::challenges::end_dialog::Action::Continue),
            }
        }
        if let Some(choice) = fe.end_dialog().and_then(|d| d.choice.take()) {
            if choice == skate_core::challenges::end_dialog::Action::MoreActivities {
                self.reopen_lot = s.challenge_running.as_deref().and_then(|id| career?.open_lot_of(id, false)).map(str::to_owned);
            }
            s.challenge_end_choice = Some(choice);
        }
    }

    /// The screens stay while anything may use them and go `IDLE_FRAMES` after the last use.
    fn keep_or_drop_screens(&mut self, fe: &mut FeMenus, apt: &mut Apt, career: Option<&crate::career::Career>, running: bool, hud_ready: bool) {
        let rewards_open = fe.rewards().is_some_and(|r| r.open.is_some());
        let busy = running || self.phase != Phase::Idle || rewards_open || career.is_some_and(|c| c.busy() || c.summary_waiting());
        // A running challenge has its end panel ready (it may have started without its card: the tutorial chain, the
        // career's sign-ups), loaded on a worker as the card's are; only once the challenge HUD is built: the two loader
        // threads' stacks at once exhausted the physical memory partition (device 28 Nov, at the lesson's start).
        fe.set_gameplay_uploads(running);
        // A result that came before them (a short run) loads them for its summary.
        let summary = !running && career.is_some_and(|c| c.summary_waiting());
        if (running && hud_ready || summary) && !fe.challenge_screens_loaded() {
            fe.load_challenge_screens();
        }
        if busy {
            self.idle = 0;
        } else if self.idle < IDLE_FRAMES {
            self.idle += 1;
        } else {
            let _ = fe.unload_challenge_screens(apt);
        }
    }
}
