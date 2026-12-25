//! The challenge director (Phase 5 C7): what `Session` runs between and during own the spot runs. Outside a run it keeps
//! every unlocked spot's boundary armed for discovery (entering a boundary marks the challenge discovered, retail
//! 8255BEB8 / b843) and watches the sign-up spheres (b851); on a sign-up it builds an [`OtsRun`] from the row's bytes,
//! arms the run's volumes, starts gathering the challenge facts, and carries the run's teleport out. Everything the main
//! thread shows or saves leaves as [`Event`]s ([`Director::take_events`]); the profile's records come in as [`Records`].
use super::objectives::TrickGroups;
use super::ots::{in_sign_up, Listing, OtsRun, RunOutput};
use super::presenter::{CastSpeech, Presenter, SpeechPlay};
use super::contest::{Board, ContestHost, ContestOut, DialogOut};
use super::ftl::{Central, EndOptions, FtlHost, FtlLike, FtlOut, MeterOut, ObjectiveHudRow as FtlRow};
use super::race::{LeaderRow, RaceActions, RaceHost, RaceInputs, RaceOut};
use super::tutorial::{Action as TutorialAction, Extras, TutorialRun};
use super::{ArmedVolume, ChallengeFacts};
use skate_core::challenges::ots::Command;
use skate_core::challenges::{Completion, Record};
use skate_core::living_world::LivingWorldId;
use std::collections::{BTreeMap, BTreeSet};

pub const DISCOVERED: u32 = 1;
pub const SEEN_INTRO: u32 = 2;

/// What the profile knows, handed in by the main thread whenever it changes.
#[derive(Clone, Debug, Default)]
pub struct Records {
    /// Best race times in seconds.
    pub best_times: BTreeMap<String, f32>,
    /// Per challenge the profile's discovery status: 1 discovered, 2 the intro seen (retail `SetDiscoveryStatus`).
    pub discovery: BTreeMap<String, u32>,
    pub records: BTreeMap<String, Record>,
    /// The challenges the career has opened (None: all are, the test scripts).
    pub open: Option<BTreeSet<String>>,
    /// The career lets the player find own the spots: riding into one's boundary opens it. Retail's discovery list takes
    /// nothing but own the spots (8255B5B8: type 9), on the disc's districts once a graph has called AllowDiscovery.
    pub discoverable: bool,
    /// The player's team (team contests and races).
    pub team: super::teams::TeamFacts,
}

impl Records {
    fn discovered(&self, id: &str) -> bool {
        self.discovery.get(id).is_some_and(|&d| d >= DISCOVERED)
    }

    fn intro_seen(&self, id: &str) -> bool {
        self.discovery.get(id).is_some_and(|&d| d >= SEEN_INTRO)
    }

    fn is_open(&self, id: &str) -> bool {
        self.open.as_ref().map_or(true, |o| o.contains(id))
    }
}

/// What the director tells the main thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A boundary was entered for the first time.
    Discovered(String),
    /// The spots whose sign-up sphere holds the player, in the prompt's order (empty: none).
    Near(Vec<String>),
    /// A run began (the HUD and screens it needs load now).
    Started(String),
    /// HUD commands of the run, in order.
    Hud(Vec<Command>),
    /// The out-of-bounds countdown in ticks (None: stopped).
    Timer(Option<i32>),
    /// A central message (text id).
    Message(String),
    IntroSeen(String),
    /// The run ended.
    /// `reactivate`: CompleteChallenge's re-activate flag (own the spot true, a tutorial its Persistent field).
    Finished { id: String, completion: Completion, high_score: Option<i32>, reactivate: bool },
    /// A tutorial's end dialog opens (passed; Continue / Retry answer through `Director::end_choice`).
    EndDialog { id: String },
    /// A tutorial HUD component shows or hides (the objective HUD, the owned it banner).
    TutorialHud(skate_core::challenges::tutorial::Hud, bool),
    /// The tutorial callout changed: its instruction and the states the component was sent.
    Callout { key: String, text: String, text_only: bool, goofy: bool, states: Vec<i32> },
    /// Speech lines the presentation started (the pack's files), cast lines for the main cast, achievements to grant.
    Speech(Vec<SpeechPlay>),
    CastSpeech(Vec<CastSpeech>),
    Grants(Vec<String>),
    /// CentralMessage text ids for the central HUD's first slot (a presentation, upstream 91e1d53e).
    Central(Vec<String>),
    /// `fe` record names the SFX events asked for.
    Sfx(Vec<String>),
    /// The trick display's parts (multiplier, unused, score) shown or hidden (the minimal scoring HUD), when changed.
    TrickDisplay([bool; 3]),
    /// The tutorial's objective HUD rows, when changed.
    TutorialObjectives(Vec<super::tutorial::ObjectiveHudRow>),
    /// A NIS scene to show (Phase 5 C11g), or None to drop the one showing; its end is `Director::nis_finished`.
    Nis(Option<String>),
    /// A win's outro scene; its end is `Director::nis_finished` too.
    Outro(skate_data::career_rows::OutroScene),
    /// A team challenge's intro, both teams in place; its end is `Director::nis_finished` too.
    TeamIntro(super::teams::Intro),
    /// The team contest's "You are on ..." banner.
    TeamBanner(super::contest::TeamBanner),
    /// A line for the session log.
    Log(String),
    /// A race's HUD commands (timer, DPOs, banners, leaderboard open / close, messages) in order, and the player's place
    /// when a pass timer update asked for it.
    RaceHud { commands: Vec<skate_core::challenges::race_run::Command>, place: Option<u32> },
    /// The race timer's ticks and the countdown's whole seconds (0 = GO) while they show; None hides.
    RaceTimer(Option<i32>),
    RaceCountdown(Option<i32>),
    /// The leaderboard's racers (id, name), when it opens; its rows once a second.
    RaceRoster(Vec<(u32, String)>, Option<super::contest::TeamBoard>),
    RaceLeaderboard(Vec<LeaderRow>),
    /// The gates now shown: the leg and how many the player passed (None: removed).
    RaceGates { leg: Option<usize>, passed: usize },
    /// The minimap's gate icons (replaces the group; empty removes it).
    RaceGateIcons(Vec<super::race::GateIcon>),
    /// The running challenge's own marker ribbons, beside the gates' (replaces the set; empty removes them).
    OwnRibbons(Vec<super::race::GatePlacement>),
    /// The free skate icons over the open challenges (replaces the set; empty removes them).
    WorldIcons(Vec<super::race::GatePlacement>),
    /// The gate ribbons (replaces the set; empty removes them).
    RaceRibbons(Vec<super::race::GatePlacement>),
    /// The race ended: the results table for the end dialog (Continue / Retry answer through `end_choice`).
    /// The contest's leaderboard opened or changed (`Some(None)`: it closes).
    ContestBoard(Option<Board>),
    ContestTimer(Option<i32>),
    /// A photo challenge's photo NIS (the session plays it and answers [`Director::photo_reel_shown`]).
    PhotoReel(super::ftl::PhotoReel),
    /// The highlight reel (or a dropped photo NIS) is over.
    ReelOver,
    /// The shot picker opens over the held photo NIS (the session answers [`Director::photo_taken`]).
    PhotoPicker,
    /// A line a challenge's pro says (PlaySkaterSpeech): its voice and speech id.
    ProSpeech { voice: u32, id: u32 },
    /// Lines of a contest's commentator (or its pro host).
    Announcer(Vec<super::contest_speech::Call>),
    /// A 1-Up's score display.
    ContestDpo(super::ftl::DpoOut),
    ContestCountdown(Option<i32>),
    /// A contest's round results or final standings for the end dialog.
    ContestDialog { id: String, dialog: DialogOut },
    /// The wrong trick type warning (the variant's modifier for the central message text).
    ContestWrongType(u32),
    /// Follow the leader: ShowHud commands, the timer (the FTL window), the objective rows, the distance meter, the trail's
    /// competitors, central messages and the end options.
    FtlHud(Vec<(skate_core::challenges::film_run::HudComponent, bool)>),
    FtlTimer(Option<i32>),
    FtlObjectives(Vec<FtlRow>),
    /// The Hall of Meat popup's numbers (`None`: it closes).
    FtlPopup(Option<skate_core::career_stats::HomPopup>),
    FtlMeter(MeterOut),
    FtlFollow(Vec<u32>),
    FtlCentral(Vec<Central>),
    FtlEnd { id: String, options: EndOptions },
    RaceResults { id: String, view: skate_core::challenges::results::ResultsView, passed: bool, killed: bool, teams: Option<Box<skate_core::challenges::results::TeamResultsView>> },
    BestTime { id: String, seconds: f32 },
    /// The audio's mission music triggers.
    Music(Vec<u8>),
    /// The run could not start.
    Failed { id: String, why: String },
}

/// What a running challenge brings into the world ([`Director::world_setup`]).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldSetup {
    /// The challenge and, when its rounds differ, the round (0 otherwise).
    pub key: (String, usize),
    /// The skate.Park layout it runs under.
    pub park_layout: Option<String>,
    pub dmos: Vec<skate_data::career_rows::HullDmo>,
    pub scenery: Vec<u64>,
}

/// What the session must do for the director this tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actions {
    pub arm: Option<Vec<ArmedVolume>>,
    pub active: Option<bool>,
    /// The player goes to this matrix, on the board (true) or on foot.
    pub teleport: Option<([[f32; 4]; 4], bool)>,
    /// The sim rate a presentation holds (`Some(None)`: back to normal), only when it changed.
    pub sim_rate: Option<Option<f32>>,
    /// What the racers need from the world (a race is running).
    pub race: Option<RaceActions>,
    /// The player is pinned (the pad ignored) or released: a race from its start to GO and after the finish (upstream
    /// `input::player_pinned`: a run exists and the race is not started).
    pub pin: Option<bool>,
    /// skate_vita (Phase 5 C11): a lesson's pin with a restriction mask: the skater is held (the pin's force brake) and
    /// the mask alone says what the pad may do (Ollie Timing asks for an ollie while pinned). [inferred; upstream
    /// ignores the whole pad]
    pub hold: Option<bool>,
    /// A presentation's PauseSim holds the world (true) or releases it, when changed (the director keeps stepping).
    pub world_paused: Option<bool>,
    /// FixSkaterInAir (actor bit 23, kept while the skater is in the air), when changed.
    pub fix_in_air: Option<bool>,
    /// EnableInputRestriction's mask on the actor (`actor_flags`), when changed.
    pub input_mask: Option<u32>,
    /// The session marker blocks (set, use), when changed.
    pub marker_blocks: Option<(bool, bool)>,
    /// DisableObjectDropper / EnableObjectDropper, when changed.
    pub dropper_blocked: Option<bool>,
    /// The editor actions a lesson still allows (None inside: all), when changed.
    pub dropper_filter: Option<Option<std::collections::BTreeSet<String>>>,
    /// The session marker is placed here (a contest round's start slot; NOT RETAIL).
    pub marker_at: Option<[[f32; 4]; 4]>,
}

/// What the director last told the session of the presentation's controls (sent again only on a change).
#[derive(Default)]
struct PresentationApplied {
    world_paused: bool,
    fix_in_air: bool,
    input_mask: u32,
    marker_blocks: (bool, bool),
    dropper_blocked: bool,
    dropper_filter: Option<std::collections::BTreeSet<String>>,
    pinned: bool,
    held: bool,
    trick_display: Option<[bool; 3]>,
    objective_rows: Vec<super::tutorial::ObjectiveHudRow>,
}

pub struct Director {
    listings: Vec<Listing>,
    read_row: Box<dyn Fn(&str) -> Option<Vec<u8>> + Send>,
    trick_groups: TrickGroups,
    pub records: Records,
    run: Option<OtsRun>,
    out: RunOutput,
    events: Vec<Event>,
    near: Vec<String>,
    request: Option<String>,
    /// A contest restarting: signed up again once the abandoned run is gone.
    restart_after: Option<String>,
    /// How many times Restart Challenge was taken (a running film puts its objects back on each).
    restarts: u32,
    /// The running challenge's mission hull objects, and whether its objectives ask about the objects under the player.
    objects: Vec<skate_data::career_rows::HullObjects>,
    watches_objects: bool,
    /// The running film's ObjectDropper.SetCatalogFilter / SetCachedOrientation calls, for the session.
    dropper_requests: Vec<skate_core::challenges::api::FlowCommand>,
    wait_for_hud: bool,
    armed: bool,
    last_timer: Option<i32>,
    run_volumes: Vec<ArmedVolume>,
    /// The tutorial in play (Phase 5 C8), the presenter its groups play on, and what it needs from the game.
    tutorial: Option<TutorialRun>,
    presenter: Presenter,
    end_choice: Option<skate_core::challenges::end_dialog::Action>,
    /// The results waiting behind a win's outro scene.
    outro: Option<Box<Event>>,
    /// A team challenge's intro is up: the run waits for its end.
    intro: bool,
    /// The next start skips the team intro (Restart Challenge).
    skip_intro: bool,
    /// The player rides goofy, as of the last step.
    goofy: bool,
    map_volumes: Vec<(String, u64)>,
    tick_seconds: f32,
    sim_rate: Option<f32>,
    /// Tutorial actions an abandon produced, carried out by the next step.
    pending: Vec<TutorialAction>,
    /// The race in play (Phase 5 C9) and the looks its racers may wear.
    race: Option<RaceHost>,
    race_out: RaceOut,
    race_characters: Vec<String>,
    /// The characters' speech voices (the 1-Up's pro talks with its own).
    voices: std::collections::BTreeMap<String, u32>,
    player_name: String,
    race_timer: Option<i32>,
    race_countdown: Option<i32>,
    race_seed: u64,
    /// The contest or demo in play (Phase 5 C10).
    contest: Option<ContestHost>,
    contest_out: ContestOut,
    contest_timer: Option<i32>,
    contest_countdown: Option<i32>,
    /// The follow the leader in play (Phase 5 C10).
    ftl: Option<Box<dyn FtlLike>>,
    ftl_out: FtlOut,
    ftl_timer: Option<i32>,
    /// The bails the career stats had closed when the last step ran (a Hall of Meat run counts from its start).
    bails_seen: u32,
    pinned: bool,
    /// The challenge whose own markers are out ([`Event::OwnRibbons`]).
    own_ribbons_of: Option<String>,
    /// icons.bin, read on the first step, and the challenges whose icons are out ([`Event::WorldIcons`]).
    icons: Option<Vec<(String, String)>>,
    icons_shown: Vec<String>,
    applied: PresentationApplied,
}

impl Director {
    pub fn new(listings: Vec<Listing>, read_row: Box<dyn Fn(&str) -> Option<Vec<u8>> + Send>, trick_groups: TrickGroups) -> Self {
        Self {
            listings,
            read_row,
            trick_groups,
            records: Records::default(),
            run: None,
            out: RunOutput::default(),
            events: Vec::new(),
            near: Vec::new(),
            request: None,
            restart_after: None,
            restarts: 0,
            objects: Vec::new(),
            watches_objects: false,
            dropper_requests: Vec::new(),
            wait_for_hud: false,
            armed: false,
            last_timer: None,
            run_volumes: Vec::new(),
            tutorial: None,
            presenter: Presenter::default(),
            end_choice: None,
            outro: None,
            intro: false,
            skip_intro: false,
            goofy: false,
            map_volumes: Vec::new(),
            tick_seconds: 1.0 / 60.0,
            sim_rate: None,
            pending: Vec::new(),
            race: None,
            race_out: RaceOut::default(),
            race_characters: Vec::new(),
            voices: Default::default(),
            player_name: "Skater".into(),
            race_timer: None,
            race_countdown: None,
            race_seed: 0x5EED_0001,
            contest: None,
            contest_out: ContestOut::default(),
            contest_timer: None,
            contest_countdown: None,
            ftl: None,
            ftl_out: FtlOut::default(),
            ftl_timer: None,
            bails_seen: 0,
            pinned: false,
            own_ribbons_of: None,
            icons: None,
            icons_shown: Vec::new(),
            applied: PresentationApplied::default(),
        }
    }

    pub fn listings(&self) -> &[Listing] {
        &self.listings
    }

    pub fn running(&self) -> Option<&str> {
        self.run.as_ref().map(|r| r.id.as_str()).or_else(|| self.tutorial.as_ref().map(|t| t.id.as_str())).or_else(|| self.race.as_ref().map(|r| r.id.as_str()))
            .or_else(|| self.contest.as_ref().map(|c| c.id.as_str()))
            .or_else(|| self.ftl.as_ref().map(|f| f.id()))
    }

    /// The presenter (speech lines from the pack, the callout).
    pub fn presenter(&mut self) -> &mut Presenter {
        &mut self.presenter
    }

    /// The map's trigger volumes as (name, id), for tutorials' `DISTRICT|name` arguments (built once per world).
    pub fn set_map_volumes(&mut self, volumes: Vec<(String, u64)>) {
        self.map_volumes = volumes;
    }

    /// Game seconds one tick advances the presentation (the sim period).
    pub fn set_tick_seconds(&mut self, seconds: f32) {
        self.tick_seconds = seconds;
    }

    /// The looks the racers wear (the living world's characters) and the player's leaderboard name.
    pub fn set_race_cast(&mut self, characters: Vec<String>, player_name: &str) {
        self.race_characters = characters;
        self.player_name = player_name.to_owned();
    }

    /// How much of the screen the out of bounds static covers, 0 to 1.
    pub fn static_amount(&self) -> f32 {
        match (&self.contest, &self.ftl) {
            (Some(_), _) => self.contest_out.static_amount,
            (_, Some(_)) => self.ftl_out.static_amount,
            _ => 0.0,
        }
    }

    /// The characters' speech voices.
    pub fn set_voices(&mut self, voices: std::collections::BTreeMap<String, u32>) {
        self.voices = voices;
    }

    /// The racers that stand in the world (racer id, world id).
    pub fn racers(&self) -> Vec<(u32, LivingWorldId)> {
        let ids = match (&self.race, &self.contest, &self.ftl) {
            (Some(r), _, _) => r.racer_ids(),
            (None, Some(c), _) => c.rider_ids(),
            (None, None, Some(f)) => f.leader_ids(),
            _ => Vec::new(),
        };
        ids.into_iter().filter_map(|(id, npc)| Some((id, npc?))).collect()
    }

    /// A follow the leader runs (the ambient world keeps a few pedestrians then).
    pub fn ftl_running(&self) -> bool {
        self.ftl.is_some()
    }

    /// The film's Object Dropper requests since the last call (SetCatalogFilter, SetCachedOrientation).
    pub fn take_dropper_requests(&mut self) -> Vec<skate_core::challenges::api::FlowCommand> {
        std::mem::take(&mut self.dropper_requests)
    }

    /// A lesson ended: the editor allows every action again (the presenter's list and the one sent are forgotten).
    pub fn forget_dropper_filter(&mut self) {
        self.presenter.clear_dropper_filter();
        self.applied.dropper_filter = None;
    }

    /// How many times Restart Challenge was taken; a change while a film runs puts the film's objects back.
    pub fn restarts(&self) -> u32 {
        self.restarts
    }

    /// The running film's park layout and hull objects (CS), None for any other run.
    pub fn film_setup(&self) -> Option<super::ftl::FilmSetup<'_>> {
        self.ftl.as_ref().and_then(|f| f.film_setup()).or_else(|| self.tutorial.as_ref()?.film_setup())
    }

    /// What the running challenge brings into the world: a film's or lesson's park layout and objects, and its mission
    /// hulls' objects and scenery (a contest's round's with them; contest_shared loads a round's hulls at its setup and
    /// unloads the last round's). None when it brings nothing.
    pub fn world_setup(&self) -> Option<WorldSetup> {
        let (id, shown) = self.world_setup_key()?;
        let film = self.film_setup();
        let round = self.contest.as_ref().map_or(0, |c| c.round());
        let sets = || self.objects.first().into_iter().chain(self.objects.get(round).filter(|_| round > 0));
        Some(WorldSetup {
            key: (id.to_owned(), shown),
            park_layout: film.and_then(|f| f.park_layout).map(str::to_owned),
            dmos: film.map(|f| f.dmos).unwrap_or_default().iter().chain(sets().flat_map(|o| &o.dmos)).cloned().collect(),
            scenery: sets().flat_map(|o| o.scenery.iter().copied()).collect(),
        })
    }

    /// The key of [`Self::world_setup`], without building it (asked every tick).
    pub fn world_setup_key(&self) -> Option<(&str, usize)> {
        let id = self.running()?;
        let round = self.contest.as_ref().map_or(0, |c| c.round());
        let rounds = self.objects.iter().skip(1).any(|o| !o.is_empty());
        let any = self.film_setup().is_some() || self.objects.first().is_some_and(|o| !o.is_empty()) || self.objects.get(round).is_some_and(|o| !o.is_empty());
        any.then_some((id, if rounds { round } else { 0 }))
    }

    /// The running challenge's objectives ask what is under the player (DMOs.IsOverDMO, DidAchievement).
    pub fn watches_objects(&self) -> bool {
        self.watches_objects && self.running().is_some()
    }

    /// A running park lesson's volumes and locators (Terrain.* requests name them); the film's start locator for a film.
    pub fn lesson_world(&self) -> (Vec<ArmedVolume>, Vec<(String, [[f32; 4]; 4])>) {
        match (&self.tutorial, &self.ftl) {
            (Some(t), _) => t.lesson_world(),
            (None, Some(f)) => (f.volumes().into_iter().map(ArmedVolume::from_row).collect(), f.film_setup().map(|s| vec![(s.start.0.to_owned(), s.start.1)]).unwrap_or_default()),
            _ => Default::default(),
        }
    }

    /// The photo NIS stopped at its shots: the run opens the shot picker.
    pub fn photo_reel_shown(&mut self) {
        if let Some(f) = self.ftl.as_mut() {
            f.reel_shown();
        } else if let Some(run) = self.run.as_mut() {
            run.reel().shown();
        }
    }

    /// A during a highlight clip: the whole reel is over.
    pub fn reel_skipped(&mut self) {
        if let Some(f) = self.ftl.as_mut() {
            f.reel_skipped();
        } else if let Some(run) = self.run.as_mut() {
            run.reel().skip();
        }
    }

    /// The kept highlights' windows (ticks) of the run in play: the replay recorder keeps their frames.
    pub fn highlight_windows(&self) -> Vec<(u64, u64)> {
        match (&self.ftl, &self.run) {
            (Some(f), _) => f.highlight_windows(),
            (None, Some(r)) => r.highlight_windows(),
            _ => Vec::new(),
        }
    }

    /// The shot picker took the photo: the run goes on to its end options.
    pub fn photo_taken(&mut self, mode: skate_core::challenges::photo_select::FinishMode) {
        if let Some(f) = self.ftl.as_mut() {
            f.photo_taken(mode);
        }
    }

    /// The camera and fade of the run in progress.
    pub fn staging(&self) -> super::ftl::Staging {
        self.ftl.as_ref().map_or_else(Default::default, |f| f.staging())
    }

    /// The living-world serials of the actors with a follow indicator (follow the leader's trail over the leader).
    pub fn follow_serials(&self) -> Vec<u32> {
        let Some(f) = self.ftl.as_ref() else { return Vec::new() };
        let on = f.follow_ids();
        f.leader_ids().into_iter().filter(|(id, _)| on.contains(id)).filter_map(|(_, npc)| npc.map(|n| n.serial)).collect()
    }

    /// The session stood these racers in the world.
    pub fn racers_placed(&mut self, spawned: &[(u32, Option<LivingWorldId>)]) {
        if let Some(r) = self.race.as_mut() {
            r.racers_placed(spawned);
        }
        if let Some(c) = self.contest.as_mut() {
            c.riders_placed(spawned);
        }
        if let Some(f) = self.ftl.as_mut() {
            f.leaders_placed(spawned);
        }
    }

    /// Whether the game shows NIS scenes (without, their events are done at once).
    pub fn set_nis_available(&mut self, available: bool) {
        if let Ok(mut h) = self.presenter.nis.lock() {
            h.available = available;
        }
    }

    /// The scene shown has ended or was skipped. After a win's outro, played out or skipped alike, the challenge
    /// completes without the results (NISMan_Complete -> cMsgNISChallengeNotify; upstream 3973c613, research b1084).
    /// `failed`: the scene could not be shown, so the results open as without one.
    pub fn nis_finished(&mut self, failed: bool) {
        if let Ok(mut h) = self.presenter.nis.lock() {
            h.finished();
        }
        if std::mem::take(&mut self.intro) {
            return; // the run starts now
        }
        if let Some(held) = self.outro.take() {
            if failed {
                self.events.push(*held);
            } else {
                // The run waits in its end options: Continue goes on to cleanup.
                self.end_choice = Some(skate_core::challenges::end_dialog::Action::Continue);
            }
        }
    }

    /// Shows a team challenge's intro before its run starts; without a host that shows scenes the run starts at once.
    fn team_intro(&mut self, intro: Option<super::teams::Intro>) {
        let skip = std::mem::take(&mut self.skip_intro);
        let Some(intro) = intro.filter(|_| !skip) else { return };
        let Ok(mut h) = self.presenter.nis.lock() else { return };
        if h.available {
            h.running = true;
            drop(h);
            self.intro = true;
            self.events.push(Event::TeamIntro(intro));
        }
    }

    /// The run goes on (or away) without its intro.
    fn drop_intro(&mut self) {
        if std::mem::take(&mut self.intro) {
            if let Ok(mut h) = self.presenter.nis.lock() {
                h.finished();
            }
            self.events.push(Event::Nis(None));
        }
    }

    /// Plays a win's outro, keeping `results` for a skip; without a scene (or a host that shows them) `results`
    /// goes out at once.
    fn win_outro(&mut self, scene: Option<skate_data::career_rows::OutroScene>, results: Event) {
        let shown = scene.filter(|_| {
            self.presenter.nis.lock().is_ok_and(|mut h| {
                if h.available {
                    h.running = true;
                }
                h.available
            })
        });
        match shown {
            Some(scene) => {
                self.outro = Some(Box::new(results));
                self.events.push(Event::Outro(scene));
            }
            None => self.events.push(results),
        }
    }

    /// An anywhere photo runs: the phone's third row places the photographer.
    pub fn photographer_armed(&self) -> bool {
        self.ftl.as_ref().is_some_and(|f| f.photographer_armed())
    }

    pub fn place_photographer(&mut self, at: &[[f32; 4]; 4]) -> bool {
        self.ftl.as_mut().is_some_and(|f| f.place_photographer(at))
    }

    pub fn end_choice(&mut self, choice: skate_core::challenges::end_dialog::Action) {
        self.end_choice = Some(choice);
    }

    pub(crate) fn log_error(&mut self, line: String) {
        self.events.push(Event::Log(line));
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        if let Ok(mut h) = self.presenter.nis.lock() {
            if std::mem::take(&mut h.stopped) {
                self.events.push(Event::Nis(None));
            }
            if let Some(name) = h.request.take() {
                self.events.push(Event::Nis(Some(name)));
            }
        }
        std::mem::take(&mut self.events)
    }

    /// The HUD movies answer `CreateHud` themselves when this is on (the Vita); off, a run starts at once.
    pub fn wait_for_hud(&mut self, on: bool) {
        self.wait_for_hud = on;
    }

    pub fn hud_loaded(&mut self) {
        if let Some(host) = &mut self.race {
            host.hold_run = false;
        }
        if let Some(host) = &mut self.contest {
            host.hold_run = false;
        }
        if let Some(run) = &mut self.run {
            run.hud_loaded();
        }
    }

    /// The player signs up to `id` (a request: the next step starts it).
    pub fn sign_up(&mut self, id: &str) {
        self.request = Some(id.to_owned());
    }

    pub fn abandon(&mut self) {
        self.drop_intro();
        if let Some(run) = &mut self.run {
            run.abandon();
        }
        if let Some(t) = &mut self.tutorial {
            let actions = t.abandon(&mut self.presenter);
            self.pending.extend(actions);
        }
        if let Some(r) = &mut self.race {
            r.abandon(&mut self.race_out);
        }
        if let Some(c) = &mut self.contest {
            c.abandon(&mut self.contest_out);
        }
        if let Some(f) = &mut self.ftl {
            f.abandon();
        }
    }

    /// skate_vita (Phase 5 C11): the pause menu's Restart Challenge. The hosts with a restart state take retail's
    /// restart message; a contest has none: it is abandoned and signed up again once gone.
    pub fn restart(&mut self) {
        self.end_choice = None;
        self.outro = None;
        self.drop_intro();
        self.restarts = self.restarts.wrapping_add(1);
        if let Some(run) = &mut self.run {
            run.restart();
        }
        if let Some(t) = &mut self.tutorial {
            t.restart();
        }
        if let Some(r) = &mut self.race {
            r.restart(&mut self.race_out);
        }
        if let Some(f) = &mut self.ftl {
            f.restart();
        }
        if let Some(id) = self.running().map(str::to_owned).filter(|_| self.contest.is_some()) {
            self.restart_after = Some(id);
            self.skip_intro = true;
            self.abandon();
        }
    }

    /// The boundaries of every spot that is open or can be found (discovery), plus the run's volumes.
    fn volumes(&self) -> Vec<ArmedVolume> {
        let watched = |id: &str| self.records.discoverable || self.records.is_open(id);
        let mut v: Vec<ArmedVolume> = self.listings.iter().filter(|l| !l.hosted() && watched(&l.id)).map(|l| l.boundary).collect();
        v.extend(self.run_volumes.iter().copied());
        v
    }
}

impl Director {
    /// The profile's records changed (the open set may have: the boundaries are armed again).
    pub fn set_records(&mut self, records: Records) {
        self.records = records;
        self.armed = false;
    }

    fn start(&mut self, id: &str, a: &mut Actions) {
        let fail = |events: &mut Vec<Event>, why: &str| events.push(Event::Failed { id: id.to_owned(), why: why.to_owned() });
        // Retail's sign-up asks nothing of the career's list (82649710): what may ask is decided where the player picks
        // (the spheres below, the Challenge Map's rows, a graph). A completed challenge is replayed from the map.
        let Some(listing) = self.listings.iter().find(|l| l.id == id) else {
            return fail(&mut self.events, "not a challenge of this map");
        };
        let Some(bytes) = (self.read_row)(&skate_data::career_pack::row_path(id)) else {
            return fail(&mut self.events, "the row does not read");
        };
        let file = match skate_data::career_rows::ChallengeFile::decode(&bytes) {
            Ok(f) => f,
            Err(e) => return fail(&mut self.events, &format!("the row does not decode: {e}")),
        };
        self.objects.clone_from(&file.objects);
        self.watches_objects = file.api.iter().any(|f| f.ends_with(".IsOverDMO") || f.ends_with(".DidAchievement"));
        if listing.tutorial {
            // The tutorial's own volumes (its hull's): named for the objectives, and armed.
            let mut names = self.map_volumes.clone();
            names.extend(file.volumes().iter().map(|v| (v.name.clone(), v.id)));
            let volumes: Vec<ArmedVolume> = file.volumes().into_iter().map(ArmedVolume::from_row).collect();
            // A lesson that pins the player (Ollie Timing) restricts getting back on the board: it starts on it.
            let on_board = file.start().filter(|_| matches!(&file.row, skate_data::career_rows::Row::Tutorial(t)
                if !t.spawn_offboard && t.intro.events().iter().any(|e| e.kind == "PinLocalPlayer")));
            return match TutorialRun::new(file, names, self.trick_groups.clone()) {
                Ok(run) => {
                    self.run_volumes = volumes;
                    if let Some((matrix, _)) = on_board {
                        self.pending.push(TutorialAction::Teleport { matrix, offboard: false });
                    }
                    self.tutorial = Some(run);
                    self.end_choice = None;
                    self.near.clear();
                    a.arm = Some(self.volumes());
                    a.active = Some(true);
                    self.events.push(Event::Near(Vec::new()));
                    self.events.push(Event::Started(id.to_owned()));
                }
                Err(e) => fail(&mut self.events, &e),
            };
        }
        if listing.race {
            let pack = (self.read_row)(&skate_data::career_pack::paths_path(&format!("ch_{id}")));
            let best = self.records.best_times.get(id).copied().unwrap_or(0.0);
            let title = Some(listing.title_id.clone()).filter(|t| !t.is_empty());
            return match RaceHost::new(&file, pack, best, self.race_seed, &self.race_characters, &self.player_name, title, (&self.records.team, self.goofy)) {
                Ok((mut host, volumes)) => {
                    host.hold_run = self.wait_for_hud;
                    self.run_volumes = volumes;
                    self.events.push(Event::RaceRoster(host.roster(), host.team_board()));
                    let intro = host.take_intro();
                    self.race = Some(host);
                    self.end_choice = None;
                    self.race_timer = None;
                    self.race_countdown = None;
                    self.near.clear();
                    a.arm = Some(self.volumes());
                    a.active = Some(true);
                    self.events.push(Event::Near(Vec::new()));
                    self.events.push(Event::Started(id.to_owned()));
                    self.team_intro(intro);
                }
                Err(e) => fail(&mut self.events, &e),
            };
        }
        if listing.one_up {
            let pack = (self.read_row)(&skate_data::career_pack::paths_path(&format!("ch_{id}")));
            return match super::one_up::OneUpHost::new(&file, pack, &self.race_characters, &self.player_name, self.race_seed) {
                Ok(mut host) => {
                    host.title_id = Some(listing.title_id.clone()).filter(|t| !t.is_empty());
                    host.voice = host.pro_character().and_then(|c| self.voices.get(c).copied()).filter(|v| *v > 0);
                    host.log_start(&mut self.ftl_out);
                    self.run_volumes = Vec::new();
                    self.events.extend(self.ftl_out.log.drain(..).map(Event::Log));
                    self.ftl = Some(Box::new(host));
                    self.end_choice = None;
                    self.ftl_timer = None;
                    self.near.clear();
                    a.arm = Some(self.volumes());
                    a.active = Some(true);
                    self.events.push(Event::Near(Vec::new()));
                    self.events.push(Event::Started(id.to_owned()));
                }
                Err(e) => fail(&mut self.events, &e),
            };
        }
        if listing.otl {
            let location = listing.location;
            let description = Some(listing.description_id.clone()).filter(|d| !d.is_empty());
            let lot = match &file.row {
                skate_data::career_rows::Row::Film(f) => f.lot.clone(),
                _ => None,
            };
            let seen = lot.is_none_or(|l| self.records.intro_seen(&l));
            return match super::otl::OtlHost::new(&file, self.map_volumes.clone(), self.trick_groups.clone(), location, description, seen) {
                Ok(host) => {
                    host.log_start(&mut self.ftl_out);
                    self.run_volumes = host.volumes().into_iter().map(ArmedVolume::from_row).collect();
                    self.events.extend(self.ftl_out.log.drain(..).map(Event::Log));
                    self.ftl = Some(Box::new(host));
                    self.end_choice = None;
                    self.ftl_timer = None;
                    self.near.clear();
                    a.arm = Some(self.volumes());
                    a.active = Some(true);
                    self.events.push(Event::Near(Vec::new()));
                    self.events.push(Event::Started(id.to_owned()));
                }
                Err(e) => fail(&mut self.events, &e),
            };
        }
        if listing.hom {
            let location = listing.location;
            let bails = self.bails_seen;
            return match super::hom::HomHost::new(&file, self.map_volumes.clone(), self.trick_groups.clone(), Some(location), bails) {
                Ok(host) => {
                    host.log_start(&mut self.ftl_out);
                    self.run_volumes = host.volumes().into_iter().map(ArmedVolume::from_row).collect();
                    self.events.extend(self.ftl_out.log.drain(..).map(Event::Log));
                    self.ftl = Some(Box::new(host));
                    self.end_choice = None;
                    self.ftl_timer = None;
                    self.near.clear();
                    a.arm = Some(self.volumes());
                    a.active = Some(true);
                    self.events.push(Event::Near(Vec::new()));
                    self.events.push(Event::Started(id.to_owned()));
                }
                Err(e) => fail(&mut self.events, &e),
            };
        }
        if listing.ftl {
            let pack = (self.read_row)(&skate_data::career_pack::paths_path(&format!("ch_{id}")));
            let title = Some(listing.title_id.clone()).filter(|t| !t.is_empty());
            return match FtlHost::new(&file, pack, &self.race_characters, self.map_volumes.clone(), self.trick_groups.clone(), title, self.tick_seconds) {
                Ok(host) => {
                    host.log_start(&mut self.ftl_out);
                    self.run_volumes = host.volumes().into_iter().map(ArmedVolume::from_row).collect();
                    self.events.extend(self.ftl_out.log.drain(..).map(Event::Log));
                    self.ftl = Some(Box::new(host));
                    self.end_choice = None;
                    self.ftl_timer = None;
                    self.near.clear();
                    a.arm = Some(self.volumes());
                    a.active = Some(true);
                    self.events.push(Event::Near(Vec::new()));
                    self.events.push(Event::Started(id.to_owned()));
                }
                Err(e) => fail(&mut self.events, &e),
            };
        }
        if listing.contest {
            let pack = (self.read_row)(&skate_data::career_pack::paths_path(&format!("ch_{id}")));
            let title = Some(listing.title_id.clone()).filter(|t| !t.is_empty());
            return match ContestHost::new(&file, pack, self.race_seed, &self.race_characters, &self.player_name, title, (&self.records.team, self.goofy)) {
                Ok(mut host) => {
                    host.hold_run = self.wait_for_hud;
                    let intro = host.take_intro();
                    self.contest = Some(host);
                    self.end_choice = None;
                    self.contest_timer = None;
                    self.contest_countdown = None;
                    self.near.clear();
                    a.arm = Some(self.volumes());
                    a.active = Some(true);
                    self.events.push(Event::Near(Vec::new()));
                    self.events.push(Event::Started(id.to_owned()));
                    self.team_intro(intro);
                }
                Err(e) => fail(&mut self.events, &e),
            };
        }
        let best = self.records.records.get(id).map_or(0, |r| r.high_score);
        match OtsRun::new(&file, listing.discovery_radius, best, self.records.intro_seen(id), self.trick_groups.clone()) {
            Ok((mut run, volumes)) => {
                run.wait_for_hud(self.wait_for_hud);
                self.run_volumes = volumes;
                self.run = Some(run);
                self.last_timer = None;
                self.near.clear();
                a.arm = Some(self.volumes());
                a.active = Some(true);
                self.events.push(Event::Near(Vec::new()));
                self.events.push(Event::Started(id.to_owned()));
            }
            Err(e) => fail(&mut self.events, &e),
        }
    }

    /// One tick after the slot's (no racers in the world).
    pub fn step(&mut self, facts: &ChallengeFacts) -> Actions {
        self.step_with(facts, &RaceInputs::default())
    }

    /// The markers of a run whose family keeps none in its rows (`mk/<id>`), out while it runs; a contest's are per round
    /// (`mk/<id>/<round>`).
    fn sync_own_ribbons(&mut self) {
        let running = match &self.contest {
            Some(c) => Some(format!("{}/{}", c.id, c.round())),
            None => self.running().map(str::to_owned),
        };
        if running == self.own_ribbons_of {
            return;
        }
        let list = running
            .as_deref()
            .and_then(|id| (self.read_row)(&skate_data::career_pack::markers_path(id)))
            .and_then(|b| skate_data::career_rows::decode_markers(&b).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|m| super::race::GatePlacement { key: m.key, colour: m.colour, matrix: m.matrix, half: [0.0; 3] })
            .collect();
        self.own_ribbons_of = running;
        self.events.push(Event::OwnRibbons(list));
    }

    /// An icon at the sign-up point of every open challenge while none runs (retail 82D53F70 places them; which
    /// challenges it hides is not read: ours are those that can be signed up for, inferred).
    fn sync_world_icons(&mut self) {
        let icons = self.icons.get_or_insert_with(|| {
            (self.read_row)(skate_data::career_pack::ICONS).and_then(|b| skate_data::career_rows::decode_icons(&b).ok()).unwrap_or_default()
        });
        let running = self.run.is_some() || self.race.is_some() || self.contest.is_some() || self.ftl.is_some() || self.tutorial.is_some();
        let records = &self.records;
        let open: Vec<_> = self.listings.iter()
            .filter(|l| !running && !l.anywhere && records.is_open(&l.id))
            .filter_map(|l| icons.binary_search_by(|(id, _)| id.cmp(&l.id)).ok().map(|i| (l, &icons[i].1)))
            .collect();
        if open.iter().map(|(l, _)| l.id.as_str()).eq(self.icons_shown.iter().map(String::as_str)) {
            return;
        }
        self.icons_shown = open.iter().map(|(l, _)| l.id.clone()).collect();
        let placements = open.iter()
            .map(|(l, key)| super::race::GatePlacement { key: (*key).clone(), colour: None, matrix: l.location, half: [0.0; 3] })
            .collect();
        self.events.push(Event::WorldIcons(placements));
    }

    /// One tick after the slot's: discovery, the sign-up spheres, the run. The session carries `Actions` out.
    pub fn step_with(&mut self, facts: &ChallengeFacts, world: &RaceInputs) -> Actions {
        let actions = self.step_run(facts, world);
        self.sync_own_ribbons();
        self.sync_world_icons();
        actions
    }

    fn step_run(&mut self, facts: &ChallengeFacts, world: &RaceInputs) -> Actions {
        let mut a = Actions::default();
        self.bails_seen = facts.bails_closed;
        self.goofy = facts.goofy;
        if self.restart_after.is_some() && self.running().is_none() {
            self.request = self.restart_after.take();
        }
        if !self.armed {
            a.arm = Some(self.volumes());
            self.armed = true;
        }
        for e in facts.volumes.iter().filter(|e| e.entered) {
            let Some(l) = self.listings.iter().find(|l| !l.hosted() && l.boundary.id == e.volume) else { continue };
            // Found (8255BD38): the career opens it. One found before the career had it open is told again.
            let (open, found) = (self.records.is_open(&l.id), self.records.discovered(&l.id));
            if (open && !found) || (!open && self.records.discoverable) {
                if !found {
                    self.records.discovery.insert(l.id.clone(), DISCOVERED);
                }
                self.events.push(Event::Discovered(l.id.clone()));
            }
        }
        if let Some(id) = self.request.take() {
            if self.run.is_none() && self.tutorial.is_none() && self.race.is_none() && self.contest.is_none() && self.ftl.is_none() {
                self.race_seed = facts.tick ^ 0x9E37_79B9_7F4A_7C15;
                self.start(&id, &mut a);
                return a;
            }
        }
        if self.tutorial.is_some() || !self.pending.is_empty() {
            return self.step_tutorial(facts, a);
        }
        if self.intro {
            // Both teams stand in their scene; the player waits where they signed up.
            if !self.pinned {
                self.pinned = true;
                a.pin = Some(true);
            }
            return a;
        }
        if self.race.is_some() {
            return self.step_race(facts, world, a);
        }
        if self.contest.is_some() {
            return self.step_contest(facts, world, a);
        }
        if self.ftl.is_some() {
            return self.step_ftl(facts, world, a);
        }
        let Some(run) = self.run.as_mut() else {
            if !facts.teleport_pending {
                let open = self.listings.iter().filter(|l| self.records.is_open(&l.id));
                let near: Vec<String> = in_sign_up(open, facts.points[0]).into_iter().map(|l| l.id.clone()).collect();
                if near != self.near {
                    self.events.push(Event::Near(near.clone()));
                    self.near = near;
                }
            }
            return a;
        };
        self.out.clear();
        run.step(facts, &mut self.presenter, &mut self.out);
        let out = &mut self.out;
        if out.reel.over {
            self.events.push(Event::ReelOver);
        }
        if let Some(reel) = out.reel.clip.take() {
            self.events.push(Event::PhotoReel(reel));
        }
        a.teleport = out.teleport.map(|m| (m, true));
        self.events.extend(out.log.drain(..).map(Event::Log));
        if out.hud.contains(&Command::ReturnToAreaMessage) {
            self.events.push(Event::Message(out.return_to_area_message.clone()));
        }
        if !out.hud.is_empty() {
            self.events.push(Event::Hud(std::mem::take(&mut out.hud)));
        }
        if out.timer_ticks != self.last_timer {
            self.last_timer = out.timer_ticks;
            self.events.push(Event::Timer(out.timer_ticks));
        }
        let id = run.id.clone();
        if out.intro_seen && !self.records.intro_seen(&id) {
            self.records.discovery.insert(id.clone(), SEEN_INTRO);
            self.events.push(Event::IntroSeen(id.clone()));
        }
        if let Some(points) = out.high_score {
            let r = self.records.records.entry(id.clone()).or_default();
            r.high_score = r.high_score.max(points);
        }
        if let Some(completion) = out.finished {
            self.records.records.entry(id.clone()).or_default().complete(completion);
            self.events.push(Event::Finished { id, completion, high_score: out.high_score, reactivate: true });
            self.run = None;
            self.run_volumes.clear();
            a.arm = Some(self.volumes());
            a.active = Some(false);
        }
        self.sync_pause(self.run.is_none(), &mut a);
        a
    }

    /// The run's PauseSimulation (a film, its reel, the photo NIS) through the presenter's sim controller, as the
    /// tutorials' PauseSim; `ended`: a finished run lets the world go.
    fn sync_pause(&mut self, ended: bool, a: &mut Actions) {
        if let Ok(mut s) = self.presenter.sim.lock() {
            for push in std::mem::take(&mut s.pause_ops) {
                s.paused = push;
            }
            s.paused &= !ended;
            s.world_paused = s.paused || self.presenter.nis.lock().is_ok_and(|n| n.running);
            if s.world_paused != self.applied.world_paused {
                self.applied.world_paused = s.world_paused;
                a.world_paused = Some(s.world_paused);
            }
        }
    }
}

impl Director {
    /// One tick of a race: the run and the racers, then the HUD state, the world actions and the result.
    fn step_race(&mut self, facts: &ChallengeFacts, world: &RaceInputs, mut a: Actions) -> Actions {
        let Some(host) = self.race.as_mut() else { return a };
        let out = &mut self.race_out;
        if let Some(choice) = self.end_choice.take() {
            host.end_choice(choice, out);
        }
        host.step(facts, world, out);
        let id = host.id.clone();
        a.teleport = out.teleport.take().map(|m| (m, true));
        self.events.extend(out.log.drain(..).map(|l| Event::Log(format!("{l}"))));
        if !out.commands.is_empty() || out.place.is_some() {
            self.events.push(Event::RaceHud { commands: std::mem::take(&mut out.commands), place: out.place.take() });
        }
        if out.timer_ticks != self.race_timer {
            self.race_timer = out.timer_ticks;
            self.events.push(Event::RaceTimer(out.timer_ticks));
        }
        if out.countdown != self.race_countdown {
            self.race_countdown = out.countdown;
            self.events.push(Event::RaceCountdown(out.countdown));
        }
        if let Some(rows) = out.leaderboard.take() {
            self.events.push(Event::RaceLeaderboard(rows));
        }
        if let Some((leg, passed)) = out.gates.take() {
            self.events.push(Event::RaceGates { leg, passed });
        }
        if let Some(ribbons) = out.ribbons.take() {
            self.events.push(Event::RaceRibbons(ribbons));
        }
        if let Some(icons) = out.gate_icons.take() {
            self.events.push(Event::RaceGateIcons(icons));
        }
        if !out.music.is_empty() {
            self.events.push(Event::Music(std::mem::take(&mut out.music)));
        }
        if let Some(seconds) = out.best_time.take() {
            self.records.best_times.insert(id.clone(), seconds);
            self.events.push(Event::BestTime { id: id.clone(), seconds });
        }
        let mut won = None;
        if let Some((view, passed, killed)) = out.results.take() {
            let event = Event::RaceResults { id: id.clone(), view, passed, killed, teams: out.team_results.take() };
            match host.outro().filter(|_| passed) {
                Some(scene) => won = Some((scene.clone(), event)),
                None => self.events.push(event),
            }
        }
        let want_pin = !host.started();
        let actions = host.take_actions();
        let finished = out.finished.take();
        if finished.is_none() && want_pin != self.pinned {
            self.pinned = want_pin;
            a.pin = Some(want_pin);
        }
        if actions != RaceActions::default() {
            a.race = Some(actions);
        }
        if let Some(completion) = finished {
            self.records.records.entry(id.clone()).or_default().complete(completion);
            self.events.push(Event::Finished { id, completion, high_score: None, reactivate: false });
            self.race = None;
            self.run_volumes.clear();
            a.arm = Some(self.volumes());
            a.active = Some(false);
            self.pinned = false;
            a.pin = Some(false);
        }
        if let Some((scene, results)) = won {
            self.win_outro(Some(scene), results);
        }
        a
    }

    /// One tick of a contest: the run, the riders, then the HUD state, the world actions and the result.
    fn step_contest(&mut self, facts: &ChallengeFacts, world: &RaceInputs, mut a: Actions) -> Actions {
        let Some(host) = self.contest.as_mut() else { return a };
        let out = &mut self.contest_out;
        if let Some(choice) = self.end_choice.take() {
            host.end_choice(choice, out);
        }
        host.step(facts, world, out);
        let id = host.id.clone();
        a.teleport = out.teleport.take().map(|m| (m, true));
        a.marker_at = out.marker.take();
        self.events.extend(out.log.drain(..).map(Event::Log));
        if let Some(board) = out.board.take() {
            self.events.push(Event::ContestBoard(board));
        }
        if out.timer_ticks != self.contest_timer {
            self.contest_timer = out.timer_ticks;
            self.events.push(Event::ContestTimer(out.timer_ticks));
        }
        if out.countdown != self.contest_countdown {
            self.contest_countdown = out.countdown;
            self.events.push(Event::ContestCountdown(out.countdown));
        }
        if let Some(banner) = out.team_banner.take() {
            self.events.push(Event::TeamBanner(banner));
        }
        if let Some(modifier) = out.wrong_type.take() {
            self.events.push(Event::ContestWrongType(modifier));
        }
        if !out.central.is_empty() {
            self.events.push(Event::FtlCentral(std::mem::take(&mut out.central)));
        }
        if !out.speech.is_empty() {
            self.events.push(Event::Announcer(std::mem::take(&mut out.speech)));
        }
        if !out.music.is_empty() {
            self.events.push(Event::Music(std::mem::take(&mut out.music)));
        }
        let mut won = None;
        if let Some(dialog) = out.dialog.take() {
            let winner = matches!(dialog.dialog, super::contest::Dialog::End { won: true, .. });
            let event = Event::ContestDialog { id: id.clone(), dialog };
            match host.outro().filter(|_| winner) {
                Some(scene) => won = Some((scene.clone(), event)),
                None => self.events.push(event),
            }
        }
        out.commands.clear();
        let want_pin = host.player_pinned();
        let actions = host.take_actions();
        let finished = out.finished.take();
        if finished.is_none() && want_pin != self.pinned {
            self.pinned = want_pin;
            a.pin = Some(want_pin);
        }
        if actions != RaceActions::default() {
            a.race = Some(actions);
        }
        if let Some(completion) = finished {
            self.records.records.entry(id.clone()).or_default().complete(completion);
            self.events.push(Event::Finished { id, completion, high_score: None, reactivate: false });
            self.contest = None;
            self.contest_out = ContestOut::default();
            a.arm = Some(self.volumes());
            a.active = Some(false);
            self.pinned = false;
            a.pin = Some(false);
        }
        if let Some((scene, results)) = won {
            self.win_outro(Some(scene), results);
        }
        a
    }

    /// One tick of a follow the leader: the run, the leader, then the HUD state, the world actions and the result.
    fn step_ftl(&mut self, facts: &ChallengeFacts, world: &RaceInputs, mut a: Actions) -> Actions {
        let Some(host) = self.ftl.as_mut() else { return a };
        let out = &mut self.ftl_out;
        if let Some(choice) = self.end_choice.take() {
            host.end_choice(choice);
        }
        host.step(facts, world, &mut self.presenter, out);
        // The hint rows' presentation speech (the leader's lines): drained as the tutorial's is. The pin and marker
        // controls stay with the host's own commands.
        let speech = self.presenter.speech_out.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        if !speech.is_empty() {
            self.events.push(Event::Speech(speech));
        }
        let cast = self.presenter.cast_out.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        if !cast.is_empty() {
            self.events.push(Event::CastSpeech(cast));
        }
        let Some(host) = self.ftl.as_mut() else { return a };
        let id = host.id().to_owned();
        a.teleport = out.teleport.take().map(|m| (m, true));
        self.events.extend(out.log.drain(..).map(Event::Log));
        if !out.hud.is_empty() {
            self.events.push(Event::FtlHud(std::mem::take(&mut out.hud)));
        }
        if out.timer_ticks != self.ftl_timer {
            self.ftl_timer = out.timer_ticks;
            self.events.push(Event::FtlTimer(out.timer_ticks));
        }
        if let Some(rows) = out.objectives.take() {
            self.events.push(Event::FtlObjectives(rows));
        }
        if let Some(m) = out.meter.take() {
            self.events.push(Event::FtlMeter(m));
        }
        if let Some(p) = out.popup.take() {
            self.events.push(Event::FtlPopup(p));
        }
        if let Some(f) = out.follow_indicators.take() {
            self.events.push(Event::FtlFollow(f));
        }
        self.dropper_requests.append(&mut out.dropper_requests);
        if !out.central.is_empty() {
            self.events.push(Event::FtlCentral(std::mem::take(&mut out.central)));
        }
        if let Some(lot) = out.lot_seen.take() {
            self.records.discovery.insert(lot.clone(), SEEN_INTRO);
            self.events.push(Event::IntroSeen(lot));
        }
        if std::mem::take(&mut out.reel.over) {
            self.events.push(Event::ReelOver);
        }
        if let Some(reel) = out.reel.clip.take() {
            self.events.push(Event::PhotoReel(reel));
        }
        if std::mem::take(&mut out.open_picker) {
            self.events.push(Event::PhotoPicker);
        }
        for (voice, id) in out.speech.drain(..) {
            self.events.push(Event::ProSpeech { voice, id });
        }
        if let Some(board) = out.board.take() {
            self.events.push(Event::ContestBoard(board));
        }
        if let Some(dpo) = out.dpo.take() {
            self.events.push(Event::ContestDpo(dpo));
        }
        if let Some(options) = out.dialog.take() {
            self.events.push(Event::FtlEnd { id: id.clone(), options });
        }
        if let Some(markers) = host.take_markers() {
            self.events.push(Event::RaceRibbons(markers));
        }
        let want_pin = host.player_pinned();
        let actions = host.take_actions();
        let finished = out.finished.take();
        if finished.is_none() && want_pin != self.pinned {
            self.pinned = want_pin;
            a.pin = Some(want_pin);
        }
        if actions != RaceActions::default() {
            a.race = Some(actions);
        }
        if let Some(completion) = finished {
            // A run that ends by an abandon with a win in hand still counts (upstream: not Abandoned, or a win).
            let won = host.result() == skate_core::challenges::Flow::Win;
            if completion != skate_core::challenges::Completion::Abandoned || won {
                self.records.records.entry(id.clone()).or_default().complete(completion);
            }
            self.events.push(Event::Finished { id, completion, high_score: None, reactivate: false });
            self.ftl = None;
            self.events.push(Event::RaceRibbons(Vec::new()));
            self.ftl_out = FtlOut::default();
            self.run_volumes.clear();
            a.arm = Some(self.volumes());
            a.active = Some(false);
            self.pinned = false;
            a.pin = Some(false);
        }
        // The film graph's PauseSimulation (photo_skate2 display_photo: the world holds under the photo NIS and the
        // picker), through the presenter's sim controller as the tutorials' PauseSim; a finished run lets it go.
        self.sync_pause(self.ftl.is_none(), &mut a);
        a
    }

    /// One tick of a tutorial: the run, its actions, then what the presentation produced (callout, speech, grants, rate).
    fn step_tutorial(&mut self, facts: &ChallengeFacts, mut a: Actions) -> Actions {
        let mut actions = std::mem::take(&mut self.pending);
        let mut id = String::new();
        let mut persistent = false;
        if let Some(t) = self.tutorial.as_mut() {
            id = t.id.clone();
            persistent = t.persistent();
            let m = t.start_matrix()[3];
            let f = facts.points[0];
            let distance = ((f[0] - m[0]).powi(2) + (f[1] - m[1]).powi(2) + (f[2] - m[2]).powi(2)).sqrt();
            let extras = Extras { distance, end_choice: self.end_choice.take(), dt: self.tick_seconds };
            actions.extend(t.step(facts, &extras, &mut self.presenter));
            self.events.extend(t.log.drain(..).map(Event::Log));
            let rows = t.objective_rows();
            if rows != self.applied.objective_rows {
                self.applied.objective_rows = rows.clone();
                self.events.push(Event::TutorialObjectives(rows));
            }
        }
        if let Some(t) = self.tutorial.as_mut() {
            self.dropper_requests.append(&mut t.take_dropper_requests());
        }
        for action in actions {
            match action {
                TutorialAction::Teleport { matrix, offboard } => a.teleport = Some((matrix, !offboard)),
                TutorialAction::OpenEndDialog => self.events.push(Event::EndDialog { id: id.clone() }),
                TutorialAction::ShowHud(h, on) => self.events.push(Event::TutorialHud(h, on)),
                TutorialAction::Finished(completion) => {
                    self.records.records.entry(id.clone()).or_default().complete(completion);
                    self.events.push(Event::Finished { id: id.clone(), completion, high_score: None, reactivate: persistent });
                    self.tutorial = None;
                    self.applied.objective_rows.clear();
                    self.run_volumes.clear();
                    self.events.push(Event::RaceRibbons(Vec::new()));
                    a.arm = Some(self.volumes());
                    a.active = Some(false);
                }
            }
        }
        if let Some(t) = &mut self.tutorial {
            t.release_practice(&mut self.presenter);
        }
        if let Some(markers) = self.tutorial.as_mut().and_then(TutorialRun::take_markers) {
            self.events.push(Event::RaceRibbons(markers));
        }
        let p = &mut self.presenter;
        if let Ok(mut c) = p.callout.lock() {
            // The callout's gesture drawings are for the player's stance (upstream never sets it). A change re-places
            // them on the next tick (state 77).
            c.goofy = facts.goofy;
            if !c.states.is_empty() {
                let states = std::mem::take(&mut c.states);
                let t = &c.instruction;
                self.events.push(Event::Callout { key: t.key.clone(), text: t.text.clone(), text_only: t.text_only, goofy: c.goofy, states });
            }
        }
        let speech = p.speech_out.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        if !speech.is_empty() {
            self.events.push(Event::Speech(speech));
        }
        let cast = p.cast_out.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        if !cast.is_empty() {
            self.events.push(Event::CastSpeech(cast));
        }
        let grants = p.take_grants();
        if !grants.is_empty() {
            self.events.push(Event::Grants(grants));
        }
        let rate = p.sim_timestep();
        if rate != self.sim_rate {
            self.sim_rate = rate;
            a.sim_rate = Some(rate);
        }
        // The sim controller's per-frame update (8256E4F0, upstream `apply_sim_control`): the PauseSim requests, the
        // restriction mask on the actor, the fix in air (kept while the skater is in the air, state category 200).
        let ap = &mut self.applied;
        if let Ok(mut s) = p.sim.lock() {
            for push in std::mem::take(&mut s.pause_ops) {
                s.paused = push;
            }
            // A NIS scene stops the world step while it plays (basic NIS start 8285E968: pause mode 12).
            s.world_paused = s.paused || p.nis.lock().is_ok_and(|n| n.running);
            if s.world_paused != ap.world_paused {
                ap.world_paused = s.world_paused;
                a.world_paused = Some(s.world_paused);
            }
            if s.input_mask != ap.input_mask {
                ap.input_mask = s.input_mask;
                a.input_mask = Some(s.input_mask);
            }
            if s.fix_in_air != ap.fix_in_air {
                ap.fix_in_air = s.fix_in_air;
                a.fix_in_air = Some(s.fix_in_air);
            }
            if s.fix_in_air {
                s.fix_in_air = (200..=202).contains(&facts.state_id);
            }
        }
        let pinned = p.player_pinned();
        let hold = pinned && ap.input_mask != 0;
        if (pinned && !hold) != ap.pinned {
            ap.pinned = pinned && !hold;
            a.pin = Some(ap.pinned);
        }
        if hold != ap.held {
            ap.held = hold;
            a.hold = Some(hold);
        }
        let blocks = p.marker_blocks();
        if blocks != ap.marker_blocks {
            ap.marker_blocks = blocks;
            a.marker_blocks = Some(blocks);
        }
        let dropper = p.dropper_blocked();
        if dropper != ap.dropper_blocked {
            ap.dropper_blocked = dropper;
            a.dropper_blocked = Some(dropper);
        }
        let filter = p.dropper_filter();
        if filter != ap.dropper_filter {
            ap.dropper_filter = filter.clone();
            a.dropper_filter = Some(filter);
        }
        let clears = p.player.lock().map(|mut h| std::mem::take(&mut h.dropper_clears)).unwrap_or_default();
        self.dropper_requests.extend(clears.into_iter().map(|volume| skate_core::challenges::api::FlowCommand::ClearProps { volume }));
        let central = p.player.lock().map(|mut h| std::mem::take(&mut h.central)).unwrap_or_default();
        if !central.is_empty() {
            self.events.push(Event::Central(central));
        }
        let sfx = p.sfx.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        if !sfx.is_empty() {
            self.events.push(Event::Sfx(sfx));
        }
        if let Ok(t) = p.trick_display.lock() {
            if ap.trick_display != Some(t.shown) {
                ap.trick_display = Some(t.shown);
                self.events.push(Event::TrickDisplay(t.shown));
            }
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::challenges::ots::tests::{banked, facts, file, BOUNDARY, SPOT};
    use crate::challenges::VolumeEvent;

    fn listing(id: &str) -> Listing {
        let m = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
        let mut l = Listing {
            id: id.into(),
            title_id: String::new(),
            description_id: String::new(),
            description_arg: 0,
            objectives_enabled: false,
            challenge_type: Some(super::super::ots::OWN_THE_SPOT_TYPE),
            location: m,
            sign_up_radius: 10.0,
            discovery_radius: 100.0,
            owned_points: 1000,
            killed_points: 1500,
            killable: true,
            boundary: ArmedVolume::from_row(&Default::default()),
            tutorial: false,
            race: false,
            contest: false,
            ftl: false,
            hom: false,
            one_up: false,
            anywhere: false,
            otl: false,
            team_size: None,
        };
        l.boundary.id = BOUNDARY;
        l
    }

    fn director() -> Director {
        let bytes = file(true).encode().unwrap();
        let read = move |p: &str| (p != skate_data::career_pack::ICONS && !p.starts_with("mk/")).then(|| bytes.clone());
        Director::new(vec![listing("ots_a")], Box::new(read), Default::default())
    }

    fn at(x: f32, base: ChallengeFacts) -> ChallengeFacts {
        ChallengeFacts { points: [[x, 0., 0.]; 3], ..base }
    }

    #[test]
    fn a_boundary_entered_is_discovered_once_and_the_sign_up_sphere_lists_the_spot() {
        let mut d = director();
        let a = d.step(&at(50., ChallengeFacts::default()));
        assert_eq!(a.arm.map(|v| v.len()), Some(1), "the boundary is armed for discovery");
        assert_eq!(d.take_events(), [Event::Near(vec![])].into_iter().filter(|_| false).collect::<Vec<_>>());
        d.step(&at(5., facts(&[(BOUNDARY, true)], &[])));
        d.step(&at(5., facts(&[(BOUNDARY, true)], &[])));
        assert_eq!(d.take_events(), [Event::Discovered("ots_a".into()), Event::Near(vec!["ots_a".into()])]);
        d.step(&at(50., ChallengeFacts::default()));
        assert_eq!(d.take_events(), [Event::Near(vec![])]);
    }

    #[test]
    fn a_locked_spot_has_no_sign_up_until_it_is_found() {
        let locked = |discoverable| Records { open: Some(BTreeSet::new()), discoverable, ..Default::default() };
        let mut d = director();
        d.set_records(locked(false));
        assert_eq!(d.step(&at(50., ChallengeFacts::default())).arm.map(|v| v.len()), Some(0), "nothing to find yet");
        d.step(&at(5., facts(&[(BOUNDARY, true)], &[])));
        assert_eq!(d.take_events(), [], "no prompt in a locked challenge's sphere");
        // The career allows discovery: riding in finds it, and the prompt comes once the career has opened it.
        d.set_records(locked(true));
        assert_eq!(d.step(&at(50., ChallengeFacts::default())).arm.map(|v| v.len()), Some(1));
        d.step(&at(5., facts(&[(BOUNDARY, true)], &[])));
        assert_eq!(d.take_events(), [Event::Discovered("ots_a".into())]);
        d.set_records(Records { open: Some(["ots_a".to_owned()].into()), ..locked(true) });
        d.step(&at(5., ChallengeFacts::default()));
        assert_eq!(d.take_events(), [Event::Near(vec!["ots_a".into()])]);
    }

    #[test]
    fn a_win_s_results_wait_behind_its_outro() {
        use skate_core::challenges::end_dialog::Action;
        let scene = || skate_data::career_rows::OutroScene { scene: "Win_med_4".into(), located: false, position: [0.; 3], direction: [0.; 3], up: None };
        let results = || Event::EndDialog { id: "race".into() };
        let mut d = director();
        d.win_outro(Some(scene()), results());
        assert_eq!(d.take_events(), [results()], "no host for scenes: at once");
        d.set_nis_available(true);
        d.win_outro(None, results());
        assert_eq!(d.take_events(), [results()]);
        d.win_outro(Some(scene()), results());
        assert_eq!(d.take_events(), [Event::Outro(scene())]);
        d.nis_finished(true);
        assert_eq!(d.take_events(), [results()], "not shown: the results");
        assert!(d.end_choice.is_none());
        d.win_outro(Some(scene()), results());
        d.take_events();
        d.nis_finished(false);
        assert_eq!(d.take_events(), []);
        assert!(matches!(d.end_choice, Some(Action::Continue)), "played out or skipped: the challenge completes");
    }

    #[test]
    fn a_team_intro_holds_the_run_until_it_ends_and_a_restart_skips_it() {
        let intro = || super::super::teams::Intro {
            scene: skate_data::career_rows::OutroScene { scene: "dom_intro".into(), located: true, position: [0.; 3], direction: [0.; 3], up: None },
            cast: vec![super::super::teams::CastSlot::Player],
        };
        let mut d = director();
        d.team_intro(Some(intro()));
        assert!(!d.intro && d.take_events().is_empty(), "no host for scenes: the run starts at once");
        d.set_nis_available(true);
        d.team_intro(Some(intro()));
        assert_eq!(d.take_events(), [Event::TeamIntro(intro())]);
        assert_eq!(d.step(&at(50., ChallengeFacts::default())).pin, Some(true), "the player waits");
        d.nis_finished(false);
        assert!(!d.intro && d.end_choice.is_none(), "the scene's end starts the run, it does not answer a dialog");
        d.team_intro(Some(intro()));
        d.take_events();
        d.abandon();
        assert_eq!(d.take_events(), [Event::Nis(None)], "quitting drops the scene");
        d.skip_intro = true;
        d.team_intro(Some(intro()));
        assert!(d.take_events().is_empty());
        d.team_intro(Some(intro()));
        assert_eq!(d.take_events().len(), 1, "only the restart skips it");
    }

    #[test]
    fn the_open_spots_have_icons_and_a_run_has_its_own_markers_through_the_games_step() {
        let row = file(true).encode().unwrap();
        let icons = skate_data::career_rows::encode_icons(&[("ots_a".to_owned(), "skate".to_owned())].into()).unwrap();
        let markers = skate_data::career_rows::encode_markers("ots_a", &serde_json::json!([])).unwrap();
        let read = move |p: &str| Some(match p {
            skate_data::career_pack::ICONS => icons.clone(),
            p if p.starts_with("mk/") => markers.clone(),
            _ => row.clone(),
        });
        let mut d = Director::new(vec![listing("ots_a")], Box::new(read), Default::default());
        // the game's entry, not the tests' `step`
        d.step_with(&at(50., ChallengeFacts::default()), &RaceInputs::default());
        assert!(matches!(&d.take_events()[..], [Event::WorldIcons(v)] if v.len() == 1 && v[0].key == "skate"));
        d.sign_up("ots_a");
        d.step_with(&at(5., ChallengeFacts::default()), &RaceInputs::default());
        let events = d.take_events();
        assert!(events.iter().any(|e| matches!(e, Event::OwnRibbons(_))));
        assert!(events.iter().any(|e| matches!(e, Event::WorldIcons(v) if v.is_empty())));
    }

    #[test]
    fn a_locked_spot_is_not_armed_or_listed() {
        let mut d = director();
        d.set_records(Records { open: Some(BTreeSet::new()), ..Default::default() });
        assert_eq!(d.step(&at(5., ChallengeFacts::default())).arm.map(|v| v.len()), Some(0));
        assert!(d.take_events().is_empty());
        // The Challenge Map replays a completed challenge that has left the career's list (82649710 asks nothing of it).
        d.sign_up("ots_a");
        d.step(&at(5., ChallengeFacts::default()));
        assert_eq!(d.running(), Some("ots_a"));
    }

    #[test]
    fn a_sign_up_runs_to_owned_and_records_it() {
        let mut d = director();
        d.step(&at(5., ChallengeFacts::default()));
        d.take_events();
        d.sign_up("ots_a");
        let a = d.step(&at(5., ChallengeFacts::default()));
        assert_eq!((a.active, d.running()), (Some(true), Some("ots_a")));
        assert_eq!(a.arm.map(|v| v.len()), Some(4), "boundary + the run's three");
        let mut teleported = false;
        for _ in 0..4 {
            teleported |= d.step(&at(5., ChallengeFacts::default())).teleport.is_some();
        }
        assert!(teleported);
        d.step(&at(5., facts(&[(BOUNDARY, true), (SPOT, true)], &[banked(1200, false)])));
        let mut last = Actions::default();
        for _ in 0..(3.6 * 60.0) as u32 {
            last = d.step(&at(5., ChallengeFacts::default()));
            if d.running().is_none() {
                break;
            }
        }
        assert_eq!(last.active, Some(false));
        let events = d.take_events();
        assert!(events.contains(&Event::Finished { id: "ots_a".into(), completion: Completion::Owned, high_score: Some(1200), reactivate: true }), "{events:?}");
        assert_eq!(d.records.records["ots_a"].completion, Some(Completion::Owned));
        assert_eq!(d.records.records["ots_a"].high_score, 1200);
        assert!(d.records.intro_seen("ots_a"));
        let _ = VolumeEvent { volume: 0, entered: false };
    }

    #[test]
    fn a_tutorial_starts_from_its_sphere_teleports_and_abandons_with_its_flag() {
        use crate::challenges::tutorial::tests::file as tutorial_file;
        let mut l = listing("tut_test");
        l.tutorial = true;
        let bytes = tutorial_file(skate_data::career_rows::EventList::Count(2)).encode().unwrap();
        let mut d = Director::new(vec![l], Box::new(move |_| Some(bytes.clone())), Default::default());
        let a = d.step(&at(5., ChallengeFacts::default()));
        assert_eq!(a.arm.map(|v| v.len()), Some(0), "a tutorial has no boundary to arm");
        assert_eq!(d.take_events(), [Event::Near(vec!["tut_test".into()])]);
        d.sign_up("tut_test");
        let a = d.step(&at(5., ChallengeFacts::default()));
        assert_eq!((a.active, d.running()), (Some(true), Some("tut_test")));
        let mut teleport = None;
        for _ in 0..3 {
            teleport = teleport.or(d.step(&at(5., ChallengeFacts::default())).teleport);
        }
        assert!(matches!(teleport, Some((_, false))), "spawn_offboard: on foot, {teleport:?}");
        d.abandon();
        let mut last = Actions::default();
        for _ in 0..600 {
            last = d.step(&at(5., ChallengeFacts::default()));
            if d.running().is_none() {
                break;
            }
        }
        assert_eq!(last.active, Some(false));
        let events = d.take_events();
        assert!(events.iter().any(|e| matches!(e, Event::Finished { completion: Completion::Abandoned, reactivate: false, .. })), "{events:?}");
    }
}
