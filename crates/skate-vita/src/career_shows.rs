//! The career's scenes between challenges, on the Vita's main thread: what `CareerHost::next_show` gives, played one at a
//! time. A cutscene of `nis.pak` runs over the held world, a trip (TeleportLocalPlayer) runs under black until the new
//! place is there. The order is the graphs' (827D1480's groups play first in, first out).
//! NOT RETAIL YET: the career's movies are not in the packs and are passed over; the short black between two events is ours.
use skate_ui::career_host::Show;

/// The black's rise and fall, seconds.
const FADE: f32 = 0.25;
/// A trip is over when its place has been there this long.
const SETTLE: f32 = 0.5;
/// A trip that never settles ends here (loading time counts: a district takes about 30 s).
const TRIP_LIMIT: f32 = 120.0;
/// The same without a load: the tiles of a far corner of the district.
const TILES_LIMIT: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    /// The scene is asked for (`shown`: it has been on screen).
    Scene { shown: bool },
    Trip { seconds: f32, still: f32, here: f32 },
}

/// What the game does this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// Start this cutscene (`Shared::nis`).
    Play(String),
    /// Send the player there.
    Go { locator: String, district: String },
    /// The event is over: `CareerHost::show_done`.
    Done,
}

/// The game this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    /// Free skating on screen: no challenge, card, question or menu.
    pub ready: bool,
    pub loading: bool,
    /// The scene is on screen.
    pub showing: bool,
    /// The scene ended (or could not be shown).
    pub scene_over: bool,
    /// The teleport was taken and the ground around the player is drawn.
    pub arrived: bool,
}

#[derive(Default)]
pub struct CareerShows {
    state: State,
    black: f32,
    /// Something was played and the queue is not known to be empty yet.
    busy: bool,
}

impl CareerShows {
    /// The world is held: a scene is starting or on screen.
    pub fn holds_world(&self) -> bool {
        self.busy && !matches!(self.state, State::Trip { .. })
    }

    /// The pad reads nothing and the gameplay HUD is away.
    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn black(&self) -> f32 {
        self.black
    }

    pub fn frame(&mut self, next: Option<&Show>, now: Now, dt: f32) -> Step {
        let dt = dt.min(0.05);
        match self.state {
            State::Idle => {
                let Some(show) = next else {
                    self.busy = false;
                    self.black = (self.black - dt / FADE).max(0.0);
                    return Step::Nothing;
                };
                if !self.busy && !now.ready {
                    return Step::Nothing;
                }
                self.busy = true;
                self.black = (self.black + dt / FADE).min(1.0);
                if self.black < 1.0 {
                    return Step::Nothing;
                }
                match show {
                    Show::Scene(name) => {
                        self.state = State::Scene { shown: false };
                        Step::Play(name.clone())
                    }
                    Show::Teleport { locator, district } => {
                        self.state = State::Trip { seconds: 0.0, still: 0.0, here: 0.0 };
                        Step::Go { locator: locator.clone(), district: district.clone() }
                    }
                    Show::Movie(name) => {
                        println!("CAREER movie {name}: NOT RETAIL YET, passed over");
                        Step::Done
                    }
                }
            }
            State::Scene { shown } => {
                if now.scene_over {
                    // The next event, or the game, comes up from black.
                    self.black = 1.0;
                    self.state = State::Idle;
                    return Step::Done;
                }
                if now.showing {
                    self.state = State::Scene { shown: true };
                    self.black = (self.black - dt / FADE).max(0.0);
                } else if shown {
                    self.black = 1.0;
                }
                Step::Nothing
            }
            State::Trip { seconds, still, here } => {
                let seconds = seconds + dt;
                let still = if now.arrived && !now.loading { still + dt } else { 0.0 };
                let here = if now.loading { 0.0 } else { here + dt };
                if still >= SETTLE || here >= TILES_LIMIT || seconds >= TRIP_LIMIT {
                    self.state = State::Idle;
                    return Step::Done;
                }
                self.state = State::Trip { seconds, still, here };
                Step::Nothing
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.05;

    fn until(shows: &mut CareerShows, next: Option<&Show>, now: Now) -> Step {
        for _ in 0..400 {
            let step = shows.frame(next, now, DT);
            if step != Step::Nothing {
                return step;
            }
        }
        Step::Nothing
    }

    #[test]
    fn a_scene_waits_for_the_cards_plays_over_the_held_world_and_gives_the_game_back() {
        let (mut shows, scene) = (CareerShows::default(), Show::Scene("03_Leaves".into()));
        assert_eq!(until(&mut shows, Some(&scene), Now::default()), Step::Nothing);
        assert!(!shows.busy() && shows.black() == 0.0, "a card is up: nothing yet");
        let ready = Now { ready: true, ..Default::default() };
        assert_eq!(until(&mut shows, Some(&scene), ready), Step::Play("03_Leaves".into()));
        assert!(shows.holds_world() && shows.black() == 1.0);
        let showing = Now { showing: true, ..Default::default() };
        assert_eq!(until(&mut shows, Some(&scene), showing), Step::Nothing, "it lasts as long as the scene");
        assert!(shows.holds_world() && shows.black() == 0.0);
        assert_eq!(shows.frame(Some(&scene), Now { scene_over: true, ..Default::default() }, DT), Step::Done);
        assert_eq!(shows.black(), 1.0);
        assert_eq!(until(&mut shows, None, ready), Step::Nothing);
        assert!(!shows.busy() && !shows.holds_world() && shows.black() == 0.0);
    }

    #[test]
    fn a_trip_lets_the_world_run_under_black_until_it_has_arrived() {
        let mut shows = CareerShows::default();
        let trip = Show::Teleport { locator: "loc".into(), district: "dist_startpark_progression".into() };
        let ready = Now { ready: true, ..Default::default() };
        assert!(matches!(until(&mut shows, Some(&trip), ready), Step::Go { .. }));
        assert!(shows.busy() && !shows.holds_world(), "the simulation takes the teleport");
        for _ in 0..200 {
            assert_eq!(shows.frame(Some(&trip), Now { loading: true, ..Default::default() }, DT), Step::Nothing, "10 s of loading");
        }
        assert_eq!(shows.black(), 1.0);
        assert_eq!(until(&mut shows, Some(&trip), Now { arrived: true, ..Default::default() }), Step::Done);
        // The scene after it starts without a glimpse of the game.
        assert_eq!(shows.frame(Some(&Show::Scene("intro".into())), Now::default(), DT), Step::Play("intro".into()));
    }

    #[test]
    fn a_trip_that_never_settles_ends_and_a_movie_is_passed_over() {
        let ready = Now { ready: true, ..Default::default() };
        let mut shows = CareerShows::default();
        let trip = Show::Teleport { locator: "loc".into(), district: "dist_university".into() };
        until(&mut shows, Some(&trip), ready);
        assert_eq!(until(&mut shows, Some(&trip), Now::default()), Step::Done);
        assert_eq!(until(&mut CareerShows::default(), Some(&Show::Movie("filmer_end_outro".into())), ready), Step::Done);
    }
}
