//! A new career's boot flow on the Vita (Phase 5 C11f; retail 82704038..827052C0, upstream `run_boot_flow`): the ordered
//! steps of `skate_core::career::boot_flow` run one at a time over the game, which is held and black behind them. The
//! screens are the stage's (the welcome movie for FE 9 and FE 10, the system keyboard for the team name, the team
//! screen's forced logo pick); this owns the order, what each step's result changes, and when the first challenge may
//! be queued (after the flow). The retail flow runs before the world loads; the Vita has the world loaded already, so
//! it is held (`covers`) instead.
use crate::career::Career;
use crate::fe_menus::FeMenus;
use crate::settings::{Difficulty, Settings};
use skate_core::career::boot_flow::{BootFlow as Flow, StartLocations, Step, COACH_FRANK, FIRST_TEAM_MEMBER, PROGRESS_FIRST_TEAM_MEMBER, TEAM_LOGO, TEXT_ENTRY};
use skate_core::career::first_team_member::{self as ftm_rules, Choice, Next, PROGRESS_PROFILE_NAMED};
use skate_core::career::welcome::{FE_SCREEN, FE_TEAM_PROMPT};

/// The team name keyboard's callback (FE 46).
const TEAM_NAME_BOOT: &str = "boot.team_name";
/// FE 67's profile name keyboard's callback.
const PROFILE_NAME_BOOT: &str = "boot.profile_name";

/// What the flow waits for after the step it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Waiting {
    #[default]
    Nothing,
    /// FE 9 or FE 10 on the stage.
    Welcome,
    /// The team name keyboard.
    TeamName,
    /// FE 63's logo grid.
    TeamLogo,
    /// The logo is picked and the screen plays its outro: the game stays held until it is gone.
    TeamLogoClosing,
    /// FE 67 is up: a row.
    FirstTeamMember,
    /// FE 67's first pick asked for the profile name: the keyboard, then the choice.
    ProfileName(Choice),
    /// FE 11 is up: its Yes / No.
    CoachFrank,
    /// FE 67's Customize: the customisation is asked for (the game opens it), then up; the step is done when it closes.
    Customizer,
    /// FE 67's Presets: the preset list (FE 68) on the player's slot; the step is done when it is gone.
    Presets,
    /// A movie row is asked for (the game plays it); the step is done when it ends or is skipped.
    Movie,
}

#[derive(Default)]
pub struct BootFlow {
    flow: Flow,
    decided: bool,
    /// The step to start next (None: the flow is over, or never ran).
    next: Option<usize>,
    waiting: Waiting,
    /// The challenge screens (the welcome movie) cannot load in this install: those steps are skipped.
    screens_failed: bool,
    /// Where Coach Frank's answer starts the career (data, retail defaults).
    starts: StartLocations,
    /// The start travel for the game to make (world, locator): Coach Frank's answer.
    travel: Option<(String, [[f32; 4]; 4])>,
    /// FE 67's Customize asked the game for the customisation (taken by `take_customizer_request`).
    customizer_request: bool,
    /// The customisation is up (the game shows the world's preview: the flow does not cover it).
    customizer_open: bool,
    /// A movie row for the game to play (taken by `take_movie_request`).
    movie_request: Option<String>,
}

impl BootFlow {
    /// The flow is running: the game is held and black behind its screens.
    pub fn covers(&self) -> bool {
        self.running() && !self.customizer_open
    }

    /// The flow has steps left or waits on one (the customisation included, which it does not cover).
    fn running(&self) -> bool {
        self.next.is_some() || self.waiting != Waiting::Nothing
    }

    /// A movie row to play, once: the game plays it (`movie_done` when it ends, is skipped or cannot play).
    pub fn take_movie_request(&mut self) -> Option<String> {
        self.movie_request.take()
    }

    /// The movie is over (or could not play): the next step.
    pub fn movie_done(&mut self) {
        if self.waiting == Waiting::Movie {
            self.waiting = Waiting::Nothing;
        }
    }

    /// FE 67's Customize wants the customisation, once: the game opens it (`customizer_opened` with the outcome).
    pub fn take_customizer_request(&mut self) -> bool {
        std::mem::take(&mut self.customizer_request)
    }

    /// The game's answer to the request: opened (the step waits for it to close), or not (the flow goes on as Play).
    pub fn customizer_opened(&mut self, opened: bool) {
        if opened {
            self.customizer_open = true;
        } else {
            println!("BOOT_FLOW customizer not available, going on as Play");
            self.waiting = Waiting::Nothing;
        }
    }

    /// A new career (F4's New Career): the flow is decided again (the career's new-career flag is set), from the top.
    pub fn restart(&mut self) {
        *self = Self { screens_failed: self.screens_failed, ..Self::default() };
    }

    /// The start travel the game makes (Coach Frank's answer), once.
    pub fn take_travel(&mut self) -> Option<(String, [[f32; 4]; 4])> {
        self.travel.take()
    }

    /// The flow has been decided and has nothing left: the first challenge may be queued.
    pub fn settled(&self) -> bool {
        self.decided && !self.running()
    }

    /// One main-thread step. `ready`: the game is playing with its world in. True when the settings changed.
    pub fn step(&mut self, career: Option<&mut Career>, fe: &mut FeMenus, settings: &mut Settings, s: &mut crate::lab::Shared, ready: bool) -> bool {
        let Some(career) = career else {
            self.decided = true;
            return false;
        };
        if !self.decided {
            if !ready || !fe.ready() {
                return false;
            }
            self.decided = true;
            #[cfg(not(feature = "dev-start"))]
            if career.host.file.boot.pending {
                let start = self.flow.start(career.host.file.boot.progress);
                println!("BOOT_FLOW from step {start} of {}", self.flow.steps.len());
                self.next = Some(start);
            }
            return false;
        }
        if !self.running() {
            return false;
        }
        // The welcome movie lives with the challenge screens: they load once, for the whole flow.
        skate_ui::fe::menu_stage::MenuStage::set_welcome_screens(true);
        if !self.screens_failed && !fe.challenge_screens_ready() && !fe.load_challenge_screens() {
            println!("BOOT_FLOW: the welcome movie cannot load, its steps are skipped");
            self.screens_failed = true;
        }
        let mut changed = false;
        match self.waiting {
            Waiting::Welcome => {
                let Some(w) = fe.welcome() else { return false };
                if !w.closed {
                    return false;
                }
                w.closed = false;
                if let Some((difficulty, camera)) = w.done.take() {
                    println!("BOOT_FLOW welcome: difficulty {difficulty} camera {camera}");
                    settings.difficulty = match difficulty {
                        0 => Difficulty::Easy,
                        2 => Difficulty::Hardcore,
                        _ => Difficulty::Normal,
                    };
                    settings.camera_high = camera == 1;
                    fe.set_facts(settings);
                    changed = true;
                }
                self.waiting = Waiting::Nothing;
            }
            Waiting::TeamName => {
                let Some((callback, text)) = fe.take_boot_text().filter(|(c, _)| c == TEAM_NAME_BOOT) else {
                    // Closed without answering (the keyboard failed to open): the default name.
                    if !fe.boot_keyboard_open() {
                        self.set_team_name(career, fe, s, None);
                        self.waiting = Waiting::Nothing;
                    }
                    return false;
                };
                let _ = callback;
                self.set_team_name(career, fe, s, text);
                self.waiting = Waiting::Nothing;
            }
            Waiting::TeamLogo => {
                for effect in fe.take_team_effects() {
                    if let skate_core::team::Effect::SetLogo(key) = effect {
                        println!("BOOT_FLOW team logo {key}");
                        career.host.set_team_logo(&key);
                        self.waiting = Waiting::TeamLogoClosing;
                    }
                }
                if self.waiting == Waiting::TeamLogo {
                    return false;
                }
            }
            Waiting::TeamLogoClosing => {
                if fe.team_screen_alive() {
                    return false;
                }
                self.waiting = Waiting::Nothing;
            }
            Waiting::FirstTeamMember => {
                let Some(f) = fe.first_team_member() else { return false };
                let Some(row) = f.picked.take() else { return false };
                // 82650EC0: the first pick of a profile without a name asks for it; unknown rows do nothing.
                match ftm_rules::select(row, career.host.file.boot.progress) {
                    Some(Next::AskProfileName(choice)) => {
                        let default = s.progression.player_name.clone();
                        let default = if default.is_empty() || default == crate::progression::PLAYER { fe.text(ftm_rules::PROFILE_NAME_DEFAULT) } else { default };
                        println!("BOOT_FLOW first team member row {row}: the profile name first");
                        if fe.ask_boot_text(PROFILE_NAME_BOOT, ftm_rules::PROFILE_NAME_TITLE, &default, skate_core::team::NAME_LENGTH) {
                            self.waiting = Waiting::ProfileName(choice);
                        } else {
                            // No keyboard: the name as it is, and the choice.
                            career.host.add_boot_progress(PROGRESS_PROFILE_NAMED);
                            self.run_choice(choice, fe);
                        }
                    }
                    Some(Next::Run(choice)) => self.run_choice(choice, fe),
                    None => {}
                }
                if self.waiting != Waiting::Nothing {
                    return false;
                }
            }
            Waiting::ProfileName(choice) => {
                let Some((_, text)) = fe.take_boot_text().filter(|(c, _)| c == PROFILE_NAME_BOOT) else {
                    if !fe.boot_keyboard_open() {
                        // The keyboard went without an answer: back to FE 67's rows.
                        self.waiting = Waiting::FirstTeamMember;
                    }
                    return false;
                };
                // 82650FE0: OK with a name sets it and bit 2, then the picked row runs; cancel or empty stays on FE 67.
                match text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
                    Some(name) => {
                        let name: String = name.chars().take(skate_core::team::NAME_LENGTH).collect();
                        println!("BOOT_FLOW profile name {name:?}");
                        s.progression.player_name = name;
                        s.progression_changed = true;
                        career.host.add_boot_progress(PROGRESS_PROFILE_NAMED);
                        self.run_choice(choice, fe);
                    }
                    None => self.waiting = Waiting::FirstTeamMember,
                }
                if self.waiting != Waiting::Nothing {
                    return false;
                }
            }
            Waiting::CoachFrank => {
                let Some(c) = fe.coach_frank() else { return false };
                if c.open {
                    return false;
                }
                let row = c.answer.take().unwrap_or(1);
                // 8260A288: row 0 (Yes) starts at the school, anything else at the library; the world loads there.
                let destination = self.starts.pick(row).to_owned();
                match fe.location(&destination) {
                    Some((map, matrix)) => {
                        println!("BOOT_FLOW Coach Frank row {row}: start at {destination} ({map})");
                        self.travel = Some((map, matrix));
                    }
                    None => println!("BOOT_FLOW Coach Frank row {row}: no location {destination} on the Vita, staying here"),
                }
                self.waiting = Waiting::Nothing;
            }
            Waiting::Movie => return false,
            Waiting::Customizer => {
                // Retail re-opens FE 67 after the customizer, which closes itself at once; the step is done.
                if self.customizer_request || (self.customizer_open && fe.shown()) {
                    return false;
                }
                println!("BOOT_FLOW customizer closed");
                self.customizer_open = false;
                self.waiting = Waiting::Nothing;
            }
            Waiting::Presets => {
                if fe.import_skater_alive() {
                    return false;
                }
                println!("BOOT_FLOW preset list closed");
                self.waiting = Waiting::Nothing;
            }
            Waiting::Nothing => {}
        }
        // Not while the flow's screen is still closing, nor before the loaders it needs are in.
        let Some(i) = self.next else { return changed };
        if self.waiting != Waiting::Nothing {
            return changed;
        }
        let Some(step) = self.flow.steps.get(i).cloned() else {
            println!("BOOT_FLOW done");
            skate_ui::fe::menu_stage::MenuStage::set_welcome_screens(false);
            self.next = None;
            return changed;
        };
        self.next = Some(i + 1);
        match step {
            Step::Screen(FE_SCREEN | FE_TEAM_PROMPT) => {
                let team_page = step == Step::Screen(FE_TEAM_PROMPT);
                if !self.screens_failed && !fe.challenge_screens_ready() {
                    // The movie is still loading: this step again next frame.
                    self.next = Some(i);
                    return changed;
                }
                match fe.welcome().filter(|w| w.available) {
                    Some(w) => {
                        println!("BOOT_FLOW screen FE {}", if team_page { 10 } else { 9 });
                        if team_page {
                            w.start_team_prompt();
                        } else {
                            w.start();
                        }
                        self.waiting = Waiting::Welcome;
                    }
                    None => println!("BOOT_FLOW screen FE {}: no welcome movie in this install, skipped", if team_page { 10 } else { 9 }),
                }
            }
            Step::Screen(TEXT_ENTRY) => {
                let default = fe.text(skate_core::text_entry::TEAM_NAME_DEFAULT);
                let title = skate_core::text_entry::TEAM_NAME_TITLE;
                println!("BOOT_FLOW screen FE 46 (team name)");
                if fe.ask_boot_text(TEAM_NAME_BOOT, title, &default, skate_core::team::NAME_LENGTH) {
                    self.waiting = Waiting::TeamName;
                } else {
                    self.set_team_name(career, fe, s, None);
                }
            }
            Step::Screen(TEAM_LOGO) => {
                let members = career.host.team_members(&s.progression.player_name);
                println!("BOOT_FLOW screen FE 63 (team logo)");
                if fe.open_forced_logo(s.progression.team_name.clone(), members) {
                    self.waiting = Waiting::TeamLogo;
                } else {
                    println!("BOOT_FLOW screen FE 63: no team movie in this install, skipped");
                }
            }
            Step::Screen(FIRST_TEAM_MEMBER) => {
                // Entering it sets bit 1: a career quit after it resumes here (82704FD8).
                career.host.add_boot_progress(PROGRESS_FIRST_TEAM_MEMBER);
                if !self.screens_failed && !fe.challenge_screens_ready() {
                    self.next = Some(i);
                    return changed;
                }
                let (team, profile, logo) = (s.progression.team_name.clone(), s.progression.player_name.clone(), career.host.team_logo());
                match fe.first_team_member().filter(|f| f.available) {
                    Some(f) => {
                        println!("BOOT_FLOW screen FE 67 (first team member)");
                        f.start(team, profile, logo);
                        self.waiting = Waiting::FirstTeamMember;
                    }
                    None => println!("BOOT_FLOW screen FE 67: no movie in this install, skipped"),
                }
            }
            Step::Screen(COACH_FRANK) => {
                if !self.screens_failed && !fe.challenge_screens_ready() {
                    self.next = Some(i);
                    return changed;
                }
                match fe.coach_frank().filter(|c| c.available) {
                    Some(c) => {
                        println!("BOOT_FLOW screen FE 11 (Coach Frank)");
                        c.start();
                        self.waiting = Waiting::CoachFrank;
                    }
                    None => println!("BOOT_FLOW screen FE 11: no movie in this install, skipped"),
                }
            }
            Step::Screen(id) => println!("BOOT_FLOW screen FE {id} NOT RETAIL YET (not ported, skipped)"),
            Step::Movie(key) => {
                println!("BOOT_FLOW movie {key}");
                self.movie_request = Some(key);
                self.waiting = Waiting::Movie;
            }
        }
        changed
    }

    /// One FE 67 row (826513E8); the screen closes either way. Play keeps the skater; Presets opens the preset list
    /// on the player's slot (without its movie it goes on as Play); Customize opens the customizer.
    fn run_choice(&mut self, choice: Choice, fe: &mut FeMenus) {
        println!("BOOT_FLOW first team member: {choice:?}");
        if let Some(f) = fe.first_team_member() {
            f.open = false;
        }
        self.waiting = Waiting::Nothing;
        match choice {
            // FE 15 on slot 0 (the player): the game opens our customisation over the held world.
            Choice::Customize => {
                self.customizer_request = true;
                self.waiting = Waiting::Customizer;
            }
            // FE 68 on slot 0, mode 2; the game puts the picked preset on the player.
            Choice::Presets => match fe.import_skater().filter(|i| i.available) {
                Some(i) => {
                    i.start(0, skate_core::career::import_skater::MODE_FIRST_TEAM_MEMBER);
                    self.waiting = Waiting::Presets;
                }
                None => println!("BOOT_FLOW preset list: no movie or no presets, going on as Play"),
            },
            Choice::Play => {}
        }
    }

    /// The team's name (82705470 / 82705528): the typed text, or the default when cancelled or empty.
    fn set_team_name(&self, career: &mut Career, fe: &FeMenus, s: &mut crate::lab::Shared, text: Option<String>) {
        let default = fe.text(skate_core::text_entry::TEAM_NAME_DEFAULT);
        let name = text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).unwrap_or(default);
        let name = skate_core::career::team::clip_name(if name.trim().is_empty() { "New Team" } else { &name });
        println!("BOOT_FLOW team name {name:?}");
        s.progression.team_name = name.clone();
        s.progression_changed = true;
        career.set_team_name(&name);
    }
}
