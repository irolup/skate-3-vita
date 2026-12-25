//! Own the spot on the simulation thread (Phase 5 C7; upstream `challenges.rs`, doc 42): the run drives
//! `skate_core::challenges::ots` with the player's trigger events, the banked sequences and one 60 Hz timer tick per
//! simulation tick, and hands back what the game must carry out ([`RunOutput`]): the teleport, the HUD commands, the
//! timer, the record changes and the result. Points follow retail (research b841): a landed, non-bail sequence that
//! passed through the spot volume adds its score; otherwise nothing counts, and every sequence clears the spot.
//!
//! The main thread owns everything the player sees (HUD, central messages, the poster, the career); this module owns
//! what happens at 60 Hz. [`Listing`]s (from the index and the rows) are what discovery and the sign-up prompt read.
use super::objectives::{DataObjectives, TrickGroups};
use super::presenter::Presenter;
use super::{ArmedVolume, ChallengeFacts};
use skate_core::challenges::objectives::Message;
use skate_core::challenges::ots::{Command, Event, Ots, Params};
use skate_core::challenges::Completion;
use skate_data::career_pack::{CareerIndex, Family, IndexEntry};
use skate_data::career_rows::{ChallengeFile, OwnTheSpot, Row};

/// eChallengeTypes of own the spot, and of create-a-spot (listed last in the sign-up order).
pub const OWN_THE_SPOT_TYPE: i32 = 9;
pub const CREATE_A_SPOT_TYPE: i32 = 35;

/// The framework vault's `default` row (research b847), for a row without its own parameters.
const OUT_OF_BOUNDS_TIME: i32 = 5;
const OWNED_DISPLAY_TIME: f32 = 3.1;
const KILLED_DISPLAY_TIME: f32 = 3.3;
/// The central message shown on leaving the challenge boundary when the row names none.
pub const RETURN_TO_AREA: &str = "ID_CHALLENGE_CENTRAL_MESSAGE_OBJECTIVE_RETURNTOCHAL";

/// One own the spot as discovery and the sign-up prompt see it: the index entry's texts, location and radii, and the
/// row's boundary and points. Cheap to keep for every spot of a map.
#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub id: String,
    pub title_id: String,
    pub description_id: String,
    pub description_arg: i64,
    pub objectives_enabled: bool,
    pub challenge_type: Option<i32>,
    /// The challenge locator: centre of the sign-up and discovery spheres (research b842 / b843).
    pub location: [[f32; 4]; 4],
    pub sign_up_radius: f32,
    pub discovery_radius: f32,
    pub owned_points: i32,
    pub killed_points: i32,
    pub killable: bool,
    /// The boundary volume, armed for discovery on every map (entering it marks the challenge discovered).
    pub boundary: ArmedVolume,
    /// A tutorial (Phase 5 C8): signed up from its sphere, never discovered (no boundary).
    pub tutorial: bool,
    /// A race (Phase 5 C9): signed up from its sphere, never discovered.
    pub race: bool,
    /// A contest or demo (Phase 5 C10): signed up from its sphere, never discovered.
    pub contest: bool,
    /// A follow the leader (Phase 5 C10): signed up from its sphere, never discovered.
    pub ftl: bool,
    /// A Hall of Meat (Phase 5 CH).
    pub hom: bool,
    /// A 1-Up (Phase 5 CU).
    pub one_up: bool,
    /// An anywhere film or photo (CF): no sphere, no map; the Challenge Map starts it where the player stands.
    pub anywhere: bool,
    /// An own the lot activity (Phase 5 CL).
    pub otl: bool,
    /// A team challenge: the members the player's team needs, the player included (the sign-up gate 825EE7A8).
    pub team_size: Option<usize>,
}

impl Listing {
    /// The listing of an own the spot row; None for any other family.
    pub fn new(index: &CareerIndex, entry: &IndexEntry, file: &ChallengeFile) -> Option<Self> {
        if let Row::Tutorial(t) = &file.row {
            return Some(Self {
                id: file.id.clone(),
                title_id: index.str(entry.title_id).to_owned(),
                description_id: index.str(entry.description_id).to_owned(),
                description_arg: 0,
                objectives_enabled: false,
                challenge_type: entry.challenge_type,
                location: entry.location.unwrap_or(t.location.matrix),
                sign_up_radius: entry.sign_up_radius,
                discovery_radius: entry.discovery_radius,
                owned_points: 0,
                killed_points: 0,
                killable: false,
                boundary: ArmedVolume::from_row(&skate_data::career_rows::Volume::default()),
                tutorial: true,
                race: false,
                contest: false,
                ftl: false,
                hom: false,
                one_up: false,
                anywhere: false,
                otl: false,
                team_size: None,
            });
        }
        if let Row::Race(r) = &file.row {
            let start = r.heats.first().map_or([[0.0; 4]; 4], |h| h.start.matrix);
            return Some(Self {
                id: file.id.clone(),
                title_id: index.str(entry.title_id).to_owned(),
                description_id: index.str(entry.description_id).to_owned(),
                description_arg: 0,
                objectives_enabled: false,
                challenge_type: entry.challenge_type,
                location: entry.location.unwrap_or(start),
                sign_up_radius: entry.sign_up_radius,
                discovery_radius: entry.discovery_radius,
                owned_points: 0,
                killed_points: 0,
                killable: entry.killable,
                boundary: ArmedVolume::from_row(&skate_data::career_rows::Volume::default()),
                tutorial: false,
                race: true,
                contest: false,
                ftl: false,
                hom: false,
                one_up: false,
                anywhere: false,
                otl: false,
                team_size: r.teams.as_ref().map(|_| r.competitors.iter().filter(|c| c.kind == 0).count()),
            });
        }
        if let Row::Contest(c) = &file.row {
            let start = c.rounds.first().and_then(|r| r.start_matrix.or_else(|| r.start_slots.first().copied())).unwrap_or([[0.0; 4]; 4]);
            return Some(Self {
                id: file.id.clone(),
                title_id: index.str(entry.title_id).to_owned(),
                description_id: index.str(entry.description_id).to_owned(),
                description_arg: 0,
                objectives_enabled: false,
                challenge_type: entry.challenge_type,
                location: entry.location.unwrap_or(start),
                sign_up_radius: entry.sign_up_radius,
                discovery_radius: entry.discovery_radius,
                owned_points: 0,
                killed_points: 0,
                killable: entry.killable,
                boundary: ArmedVolume::from_row(&skate_data::career_rows::Volume::default()),
                tutorial: false,
                race: false,
                contest: true,
                ftl: false,
                hom: false,
                one_up: false,
                anywhere: false,
                otl: false,
                team_size: c.teams.as_ref().filter(|_| !c.demo).map(|_| c.competitors.len()),
            });
        }
        if let Row::Film(f) = &file.row {
            let anywhere = f.family.anywhere();
            let hom = f.family == skate_data::career_rows::FilmFamily::HallOfMeat;
            let otl = f.family == skate_data::career_rows::FilmFamily::LotActivity;
            return Some(Self {
                id: file.id.clone(),
                title_id: index.str(entry.title_id).to_owned(),
                description_id: index.str(entry.description_id).to_owned(),
                description_arg: 0,
                objectives_enabled: false,
                challenge_type: entry.challenge_type,
                location: entry.location.unwrap_or(f.base.start.matrix),
                sign_up_radius: entry.sign_up_radius,
                discovery_radius: entry.discovery_radius,
                owned_points: 0,
                killed_points: 0,
                killable: entry.killable,
                boundary: ArmedVolume::from_row(&skate_data::career_rows::Volume::default()),
                tutorial: false,
                race: false,
                contest: false,
                ftl: !hom && !otl,
                hom,
                one_up: false,
                anywhere,
                otl,
                team_size: None,
            });
        }
        if let Row::OneUp(o) = &file.row {
            // a 1-Up without a pro is not run (upstream)
            if !super::one_up::runs(file) {
                return None;
            }
            return Some(Self {
                id: file.id.clone(),
                title_id: index.str(entry.title_id).to_owned(),
                description_id: index.str(entry.description_id).to_owned(),
                description_arg: 0,
                objectives_enabled: false,
                challenge_type: entry.challenge_type,
                location: entry.location.or_else(|| o.starts.first().map(|s| s.matrix)).unwrap_or([[0.0; 4]; 4]),
                sign_up_radius: entry.sign_up_radius,
                discovery_radius: entry.discovery_radius,
                owned_points: 0,
                killed_points: 0,
                killable: entry.killable,
                boundary: ArmedVolume::from_row(&skate_data::career_rows::Volume::default()),
                tutorial: false,
                race: false,
                contest: false,
                ftl: false,
                hom: false,
                one_up: true,
                anywhere: false,
                otl: false,
                team_size: None,
            });
        }
        if let Row::FollowTheLeader(f) = &file.row {
            return Some(Self {
                id: file.id.clone(),
                title_id: index.str(entry.title_id).to_owned(),
                description_id: index.str(entry.description_id).to_owned(),
                description_arg: 0,
                objectives_enabled: false,
                challenge_type: entry.challenge_type,
                location: entry.location.unwrap_or(f.start.matrix),
                sign_up_radius: entry.sign_up_radius,
                discovery_radius: entry.discovery_radius,
                owned_points: 0,
                killed_points: 0,
                killable: entry.killable,
                boundary: ArmedVolume::from_row(&skate_data::career_rows::Volume::default()),
                tutorial: false,
                race: false,
                contest: false,
                ftl: true,
                hom: false,
                one_up: false,
                anywhere: false,
                otl: false,
                team_size: None,
            });
        }
        let Row::OwnTheSpot(o) = &file.row else { return None };
        Some(Self {
            id: file.id.clone(),
            title_id: index.str(entry.title_id).to_owned(),
            description_id: index.str(entry.description_id).to_owned(),
            description_arg: o.description_arg,
            objectives_enabled: o.objectives_enabled,
            challenge_type: entry.challenge_type,
            location: entry.location.unwrap_or(o.location.matrix),
            sign_up_radius: entry.sign_up_radius,
            discovery_radius: entry.discovery_radius,
            owned_points: o.owned_points,
            killed_points: o.killed_points,
            killable: entry.killable,
            boundary: ArmedVolume::from_row(&o.boundary),
            tutorial: false,
            race: false,
            contest: false,
            ftl: false,
            hom: false,
            one_up: false,
            anywhere: false,
            otl: false,
            team_size: None,
        })
    }

    /// The action overlay state of the sign-up (82665E88, research b849): one own the spot (eChallengeTypes 9) shows
    /// the OTS state 5 ("Activate Spot"), any other challenge the Challenge state 1.
    pub fn sign_up_state(&self) -> i32 {
        if !self.hosted() && self.challenge_type.map_or(true, |t| t == OWN_THE_SPOT_TYPE) { 5 } else { 1 }
    }

    /// Hosted by a run of its own (not an own the spot's spot).
    pub fn hosted(&self) -> bool {
        self.tutorial || self.race || self.contest || self.ftl || self.hom || self.one_up || self.otl
    }

    /// Distance from `point` to the challenge locator (never near for an anywhere row).
    pub fn distance(&self, point: [f32; 3]) -> f32 {
        if self.anywhere {
            return f32::MAX;
        }
        let l = self.location[3];
        ((point[0] - l[0]).powi(2) + (point[1] - l[1]).powi(2) + (point[2] - l[2]).powi(2)).sqrt()
    }
}

/// The own the spots of `map` (compared ignoring case), their rows read through `read_row` (`career/ch/<id>.bin`).
/// A row that does not read or decode is left out (the caller logs the count).
pub fn catalog(index: &CareerIndex, map: &str, read_row: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<Listing> {
    index
        .entries
        .iter()
        .filter(|e| match e.family {
            Family::OwnTheSpot | Family::Tutorial | Family::Race | Family::Contest | Family::FollowTheLeader | Family::Film | Family::Photo | Family::HallOfMeat | Family::OneUp
            | Family::LotActivity => {
                // the anywhere films and photos have no map: every map lists them (the Challenge Map starts them)
                index.str(e.map).eq_ignore_ascii_case(map) || (matches!(e.family, Family::Film | Family::Photo) && index.str(e.map).is_empty())
            }
            _ => false,
        })
        .filter_map(|e| {
            let id = index.str(e.id);
            let bytes = read_row(&skate_data::career_pack::row_path(id))?;
            Listing::new(index, e, &ChallengeFile::decode(&bytes).ok()?)
        })
        .collect()
}

/// Every listing whose sign-up sphere holds `point`, in retail's list order (82D29C38, b851): create-a-spot ones last in
/// query order, the others before them in reverse query order.
pub fn in_sign_up<'a>(candidates: impl Iterator<Item = &'a Listing>, point: [f32; 3]) -> Vec<&'a Listing> {
    let found: Vec<&Listing> = candidates.filter(|c| c.distance(point) <= c.sign_up_radius).collect();
    let spot = |c: &&Listing| c.challenge_type == Some(CREATE_A_SPOT_TYPE);
    found.iter().rev().filter(|c| !spot(c)).chain(found.iter().filter(|c| spot(c))).copied().collect()
}

/// The objectives of a running own the spot (retail objective group, research b839 / b841).
#[derive(Clone, Debug, Default)]
pub struct Objectives {
    pub requirement: i32,
    pub points: i32,
    pub spot_entered: bool,
    /// The player is in the spot now: a line that begins there has entered it.
    pub spot_inside: bool,
    pub evaluating: bool,
    /// The objective group from the row; when present it decides instead of the native check.
    pub data: Option<DataObjectives>,
}

impl Objectives {
    /// A line opens: it starts with the spot when the player is in it (82C6DA68).
    pub fn begin_line(&mut self) {
        self.spot_entered = self.spot_inside;
        if let Some(data) = self.data.as_mut() {
            data.begin_line();
        }
    }

    /// A banked sequence: the event it raises, if any. Mode 5: the spot clears after every sequence.
    pub fn bank(&mut self, score: i32, wiped_out: bool) -> Option<Event> {
        if let Some(data) = self.data.as_mut() {
            self.spot_entered = false;
            if !self.evaluating {
                return None;
            }
            let banked = data.bank(score, wiped_out, self.requirement);
            self.points = banked.points;
            // The exported group lists only the spot row; retail's points objective (group points >= requirement,
            // `global_points_objective`, b840) is not in it, so its gate is applied here.
            return if banked.all_complete && banked.points >= self.requirement {
                Some(Event::AllObjectivesComplete { points: banked.points })
            } else if banked.completed {
                Some(Event::NotEnoughPoints { points: banked.points })
            } else {
                None
            };
        }
        let counted = self.evaluating && !wiped_out && self.spot_entered;
        self.spot_entered = false;
        if !counted {
            return None;
        }
        self.points += score;
        Some(if self.points >= self.requirement {
            Event::AllObjectivesComplete { points: self.points }
        } else {
            Event::NotEnoughPoints { points: self.points }
        })
    }

    pub fn reset(&mut self) {
        self.points = 0;
        self.spot_entered = false;
        let requirement = self.requirement;
        if let Some(data) = self.data.as_mut() {
            data.reset(requirement);
        }
    }
}

fn params(o: &OwnTheSpot) -> Params {
    Params {
        boundary: o.boundary.id,
        owned_points: o.owned_points,
        killed_points: o.killed_points,
        out_of_bounds_time: o.out_of_bounds_time.unwrap_or(OUT_OF_BOUNDS_TIME) as f32,
        owned_display_time: o.owned_display_time.unwrap_or(OWNED_DISPLAY_TIME),
        killed_display_time: o.killed_display_time.unwrap_or(KILLED_DISPLAY_TIME),
    }
}

/// What a tick of the run asks the game for. Lists are kept between ticks (cleared by [`OtsRun::step`]'s caller).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunOutput {
    /// The player goes to the challenge's start (on the board).
    pub teleport: Option<[[f32; 4]; 4]>,
    /// HUD commands in order: ShowHud, StartTimerHud, UpdateHud, NewPersonalBestMessage, ReturnToAreaMessage, CreateHud.
    pub hud: Vec<Command>,
    /// The out-of-bounds countdown in ticks while the timer HUD shows (the game formats it).
    pub timer_ticks: Option<i32>,
    /// The central message text id for [`Command::ReturnToAreaMessage`] (the row's, else the default).
    pub return_to_area_message: String,
    /// The profile's changes: the intro seen, a new high score.
    pub intro_seen: bool,
    pub high_score: Option<i32>,
    /// The run ended: the tier to record (it only moves up) and report to the career.
    pub finished: Option<Completion>,
    /// A highlight reel clip to play, or the reel over.
    pub reel: super::reel::ReelOut,
    /// Lines for the session log.
    pub log: Vec<String>,
}

impl RunOutput {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// One own the spot in play.
#[derive(Clone, Debug)]
pub struct OtsRun {
    pub id: String,
    ots: Ots,
    objectives: Objectives,
    line: super::objectives::Line,
    location: [f32; 3],
    discovery_radius: f32,
    start: [[f32; 4]; 4],
    boundary: u64,
    scoring: u64,
    spot: u64,
    return_to_area: Option<String>,
    /// Inside the discovery sphere last tick (retail 8255BEB8 diffs it per frame); None before the first look.
    in_discovery: Option<bool>,
    /// Commands carried over to the next step (the start's, an abandon's).
    pending: Vec<Command>,
    /// Lines for the first step's log (how the objectives were built).
    notes: Vec<String>,
    /// The game answers `CreateHud` itself with [`Self::hud_loaded`] (the HUD movies take a moment to load);
    /// false: the HUD counts as loaded at once.
    wait_for_hud: bool,
    /// The completed line's highlight: the first owned objective's definition (killed half).
    highlight: Option<skate_core::challenges::highlights::HighlightDefinition>,
    reel: super::reel::Reel,
    reel_dropped: bool,
}

impl OtsRun {
    /// The run of an own the spot row with the profile's personal best and intro flag, and the volumes to arm (boundary,
    /// scoring, spot). Err for any other family or a row without a usable boundary.
    pub fn new(file: &ChallengeFile, discovery_radius: f32, personal_best: i32, intro_seen: bool, trick_groups: TrickGroups)
               -> Result<(Self, Vec<ArmedVolume>), String> {
        let Row::OwnTheSpot(o) = &file.row else { return Err(format!("{}: not an own the spot", file.id)) };
        let mut ots = Ots::new(params(o), personal_best, intro_seen);
        let pending = ots.start();
        // Own the spot runs its owned it rows (the killed it set has the same shape; which group retail swaps in for
        // the kill target is not read [inferred]).
        let volumes = [&o.boundary, &o.scoring, &o.spot].iter().map(|v| (v.name.clone(), v.id)).collect();
        let (data, why) = match o.owned.as_ref() {
            Some(set) => match DataObjectives::new(file, set, volumes, trick_groups) {
                Ok(d) => (Some(d), None),
                Err(e) => (None, Some(e)),
            },
            None => (None, Some("no objective rows".to_owned())),
        };
        let mut run = Self {
            id: file.id.clone(),
            ots,
            objectives: Objectives { data, ..Default::default() },
            location: [o.location.matrix[3][0], o.location.matrix[3][1], o.location.matrix[3][2]],
            discovery_radius,
            start: o.start.matrix,
            boundary: o.boundary.id,
            scoring: o.scoring.id,
            spot: o.spot.id,
            return_to_area: o.return_to_area_message.clone(),
            line: Default::default(),
            in_discovery: None,
            pending,
            notes: Vec::new(),
            wait_for_hud: false,
            highlight: o.owned.as_ref().and_then(|s| s.rows.first()).and_then(|r| r.highlight.as_ref()).map(|h| h.definition()),
            reel: Default::default(),
            reel_dropped: false,
        };
        run.notes.push(match why {
            Some(e) => format!("{} objectives: native check ({e})", file.id),
            None => format!("{} objectives from the row's data", file.id),
        });
        let armed = [&o.boundary, &o.scoring, &o.spot].iter().map(|v| ArmedVolume::from_row(v)).collect();
        Ok((run, armed))
    }

    /// The game answers `CreateHud` itself (see the field); call [`Self::hud_loaded`] once the HUD is up.
    pub fn wait_for_hud(&mut self, on: bool) {
        self.wait_for_hud = on;
    }

    pub fn hud_loaded(&mut self) {
        let commands = self.ots.handle(Event::HudLoaded);
        self.pending.extend(commands);
    }

    pub fn reel(&mut self) -> &mut super::reel::Reel {
        &mut self.reel
    }

    pub fn highlight_windows(&self) -> Vec<(u64, u64)> {
        self.reel.windows().collect()
    }

    pub fn restart(&mut self) {
        self.reel_dropped = self.reel.playing();
        let commands = self.ots.handle(Event::RestartChallenge);
        self.pending.extend(commands);
    }

    /// Abandon the run (a mod, the player leaving, a world change): the state machine ends it as abandoned.
    pub fn abandon(&mut self) {
        self.reel_dropped = self.reel.playing();
        let commands = self.ots.handle(Event::Abandon);
        self.pending.extend(commands);
    }

    pub fn state(&self) -> skate_core::challenges::ots::State {
        self.ots.state()
    }

    pub fn personal_best(&self) -> i32 {
        self.ots.personal_best()
    }

    pub fn points(&self) -> i32 {
        self.objectives.points
    }

    pub fn start_matrix(&self) -> [[f32; 4]; 4] {
        self.start
    }

    /// The volumes (boundary, scoring, spot) by id.
    pub fn volumes(&self) -> [u64; 3] {
        [self.boundary, self.scoring, self.spot]
    }

    /// One simulation tick: the player's events in, one timer tick, the commands carried out into `out`.
    pub fn step(&mut self, facts: &ChallengeFacts, presenter: &mut Presenter, out: &mut RunOutput) {
        let mut commands = std::mem::take(&mut self.pending);
        self.reel.track(facts.tick, facts.in_sequence);
        if std::mem::take(&mut self.reel_dropped) {
            out.reel.over |= self.reel.stop(presenter);
        }
        let next = self.reel.step(&self.id, presenter);
        if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) {
            commands.extend(self.ots.handle(Event::HighlightReelComplete));
        }
        out.log.append(&mut self.notes);
        let ours = self.volumes();
        // Exits before entries, as upstream reads them.
        for e in facts.volumes.iter().filter(|e| !e.entered).chain(facts.volumes.iter().filter(|e| e.entered)) {
            if ours.contains(&e.volume) {
                out.log.push(format!("{} {} {:016x}", self.id, if e.entered { "enter" } else { "exit" }, e.volume));
            }
            if e.volume == self.spot {
                self.objectives.spot_inside = e.entered;
                self.objectives.spot_entered |= e.entered;
            }
            if let Some(data) = self.objectives.data.as_mut() {
                data.handle(if e.entered { Message::TriggerEnter { volume: e.volume } } else { Message::TriggerExit { volume: e.volume } });
            }
            commands.extend(self.ots.handle(if e.entered { Event::TriggerEnter { volume: e.volume } } else { Event::TriggerExit { volume: e.volume } }));
        }
        let feet = facts.points[0];
        let distance = ((feet[0] - self.location[0]).powi(2) + (feet[1] - self.location[1]).powi(2) + (feet[2] - self.location[2]).powi(2)).sqrt();
        let inside = distance <= self.discovery_radius;
        if self.in_discovery == Some(true) && !inside {
            out.log.push(format!("{} left the discovery sphere ({distance:.1} m)", self.id));
            commands.extend(self.ots.handle(Event::ExitDiscovery));
        }
        self.in_discovery = Some(inside);
        let (begin, line) = self.line.step(facts.in_sequence, &facts.banked);
        for m in begin.into_iter().chain(line) {
            let Message::SequenceComplete { score, clean } = m else {
                self.objectives.begin_line();
                continue;
            };
            if let Some(e) = self.objectives.bank(score, !clean) {
                out.log.push(format!("{} sequence score={} points={} requirement={}", self.id, score, self.objectives.points, self.objectives.requirement));
                commands.extend(self.ots.handle(e));
            }
        }
        commands.extend(self.ots.tick());
        let mut i = 0;
        while i < commands.len() {
            let command = commands[i].clone();
            i += 1;
            match command {
                Command::Teleport => out.teleport = Some(self.start),
                Command::CreateHud => {
                    if self.wait_for_hud {
                        out.hud.push(Command::CreateHud);
                    } else {
                        commands.extend(self.ots.handle(Event::HudLoaded));
                    }
                }
                // AddHighlightUsingDefinition(group, the first owned objective's definition, true, last frame, SequenceBegin,
                // false, 2.0, 0.25).
                Command::AddHighlight => {
                    if let Some(def) = self.highlight.clone() {
                        let begin = self.reel.sequence_begin.unwrap_or(self.reel.now);
                        let kept = self.reel.add(&def, true, begin, 2.0, 0.25);
                        out.log.push(format!("{} highlight from {begin} to {}: kept {kept}", self.id, self.reel.now));
                    }
                }
                Command::RemoveAllHighlights => self.reel.highlights.clear(),
                Command::PlayHighlightReel => {
                    let next = self.reel.play(&self.id, presenter, true);
                    if super::reel::send(next, &self.id, &mut out.reel, &mut out.log) {
                        commands.extend(self.ots.handle(Event::HighlightReelComplete));
                    }
                }
                Command::Evaluation(on) => self.objectives.evaluating = on,
                Command::ResetObjectives => self.objectives.reset(),
                Command::SetPointRequirement(points) => self.objectives.requirement = points,
                Command::Complete(c) => out.finished = Some(c),
                Command::MarkIntroSeen => out.intro_seen = true,
                Command::SetHighScore(points) => out.high_score = Some(points),
                c @ (Command::ShowHud(..) | Command::StartTimerHud { .. } | Command::UpdateHud { .. } | Command::NewPersonalBestMessage) => {
                    out.hud.push(c);
                }
                Command::ReturnToAreaMessage => {
                    out.return_to_area_message = self.return_to_area.clone().unwrap_or_else(|| RETURN_TO_AREA.into());
                    out.hud.push(Command::ReturnToAreaMessage);
                }
                other => out.log.push(format!("{} {other:?}", self.id)),
            }
        }
        out.timer_ticks = self.ots.out_of_bounds_ticks();
    }
}

#[cfg(test)]
pub(crate) mod tests;
