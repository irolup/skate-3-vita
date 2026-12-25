//! The sign-up poster (FE screen 0x1B page 0, template 23 SignUp_Poster; research b932, b935, b939): what it lists
//! and what A / B do on it. The lot list (page 1) is the same screen; a chained start (picked from the lot list) never
//! shows the single poster. Details: docs/hails-additions/42-challenges.md#change-the-sign-up-poster-challengesposterrs

/// Movie states (`challenge_signup`): the single poster and the lot list (b935).
pub const STATE_SIGN_UP: i32 = 20;
pub const STATE_LOT_LIST: i32 = 10;

/// The answer of GetCICMenuOptions when the team gate fails (82222090).
pub const NO_OPTION: &str = "#NO OPTION";

/// One CIC menu entry (825EE890 / 825EEA68 / 825EEB50); its index is fixed: 0 start, 1 teammates, 2 co-op.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PosterOption {
    Start,
    PickTeammates,
    SignUpCoop,
}

impl PosterOption {
    pub fn text_id(self) -> &'static str {
        match self {
            Self::Start => "ID_ONLINE_HUB_START_CHALLENGE",
            Self::PickTeammates => "ID_COMMON_PICK_TEAMMATES",
            Self::SignUpCoop => "ID_COMMON_SIGNUP_COOP",
        }
    }
}

/// A text id with its one format argument (the description's "%d", an objective's score).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub id: String,
    pub arg: Option<i64>,
}

/// The own the spot objective title (8264D130, type 9): beat the group's point requirement.
pub const BEAT_SCORE: &str = "ID_OBJECTIVE_BEAT_SCORE";

/// What the poster shows for one challenge; filled from the challenge export and the player's records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PosterView {
    pub challenge_id: String,
    pub title_id: Option<String>,
    /// The Description field with its Int8 argument (825C2018; research b947).
    pub description: Option<Title>,
    /// IsObjectivesEnabled (Bool 0x858D73CD6085C8EC, default false).
    pub objectives_enabled: bool,
    pub killable: bool,
    pub owned: bool,
    pub killed: bool,
    /// Board sales for owning / killing it and the co-op bonus.
    pub rewards: (i32, i32, i32),
    pub rewards_shown: bool,
    pub objectives_owned: Vec<Title>,
    pub objectives_killed: Vec<Title>,
    /// The team gate (825EE7A8); false lists no option and blocks the start.
    pub can_sign_up: bool,
    /// T: career teammates usable for this challenge.
    pub teammates: bool,
    /// C: the challenge can be played co-op.
    pub coop: bool,
}

/// What a key press asks the caller to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Close the poster and start the challenge (825EE188 -> 82D52B60).
    Start(String),
    /// Close the poster and cancel the pending sign-up (82D52C98).
    Cancel,
    /// Nothing (a locked poster, a key it ignores, or an option we do not offer yet).
    Ignored,
    /// The screen stays and switches page: post this movie state (825ED410: 20 for an activity's poster, 10 back to
    /// the lot list).
    State(i32),
}

/// The screen's page (S+0x50): the single poster, the lot list, a lot activity's poster.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Single,
    LotList,
    LotActivity,
}

/// One lot list row (GetOTLActivitiesChunk 825C19A8): its text, its status (2 a type header, 1 the activity has a
/// result, else 0) and, for an activity, its id and its own poster.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LotRow {
    pub text_id: String,
    pub status: u8,
    pub activity: Option<(String, PosterView)>,
}

/// The lot list behind the screen (825EE270 / 825EED48): the lot's own view, the rows and the cursor (S+0x4C).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LotList {
    pub view: PosterView,
    pub rows: Vec<LotRow>,
    pub index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Poster {
    pub view: PosterView,
    index: usize,
    /// Set by the first accepted A or B (S+0x48): later keys are ignored until it closes.
    locked: bool,
    pub page: Page,
    pub lot: Option<LotList>,
}

impl Poster {
    pub fn new(view: PosterView) -> Self {
        Self { view, index: 0, locked: false, page: Page::Single, lot: None }
    }

    /// A running lot's screen: the list first (825ED160 posts 10 for a lot row).
    pub fn lot(lot: LotList) -> Self {
        Self { view: lot.view.clone(), index: 0, locked: false, page: Page::LotList, lot: Some(lot) }
    }

    /// The state the screen opens in (825ED160): the lot list for a lot, else the single poster.
    pub fn first_state(&self) -> i32 {
        if self.lot.is_some() { STATE_LOT_LIST } else { STATE_SIGN_UP }
    }

    /// GetOTLActivitiesChunk: the row texts and statuses.
    pub fn lot_chunk(&self) -> (Vec<String>, Vec<u8>) {
        self.lot.as_ref().map_or_else(Default::default, |l| (l.rows.iter().map(|r| r.text_id.clone()).collect(), l.rows.iter().map(|r| r.status).collect()))
    }

    /// SetSortedOTLActivityIndex (825C1928).
    pub fn set_lot_index(&mut self, i: usize) {
        if let Some(l) = self.lot.as_mut() {
            l.index = i;
        }
    }

    /// The CIC menu entries (825C1E88): start first, then teammates or co-op, co-op third when both.
    pub fn options(&self) -> Vec<PosterOption> {
        if !self.view.can_sign_up {
            return Vec::new();
        }
        let mut out = vec![PosterOption::Start];
        if self.view.teammates {
            out.push(PosterOption::PickTeammates);
        }
        if self.view.coop {
            out.push(PosterOption::SignUpCoop);
        }
        out
    }

    /// GetCICMenuOptions' text ids; `#NO OPTION` alone when nothing is offered.
    pub fn option_texts(&self) -> Vec<String> {
        let options = self.options();
        if options.is_empty() {
            return vec![NO_OPTION.into()];
        }
        options.into_iter().map(|o| o.text_id().into()).collect()
    }

    /// SetCICMenuOptionIndex (825C1E30): entry 1 without teammates is the co-op entry, so it stores 2.
    pub fn set_index(&mut self, i: usize) {
        self.index = if i == 1 && !self.view.teammates { 2 } else { i };
    }

    pub fn index(&self) -> usize {
        self.index
    }

    /// 825ED410: 2 = A, 3 = B. On the lot list A opens the row's own poster (page 2, state 20); B there goes back to
    /// the list (page 1, state 10); B on the list closes the screen and ends the lot (82D52C98).
    pub fn press(&mut self, key: u8) -> Outcome {
        if self.locked {
            return Outcome::Ignored;
        }
        match (key, self.page) {
            (2, Page::LotList) => {
                let Some((_, view)) = self.lot.as_ref().and_then(|l| l.rows.get(l.index)).and_then(|r| r.activity.clone()) else {
                    return Outcome::Ignored;
                };
                self.view = view;
                self.index = 0;
                self.page = Page::LotActivity;
                Outcome::State(STATE_SIGN_UP)
            }
            (3, Page::LotActivity) => {
                if let Some(l) = self.lot.as_ref() {
                    self.view = l.view.clone();
                }
                self.index = 0;
                self.page = Page::LotList;
                Outcome::State(STATE_LOT_LIST)
            }
            (2, _) if self.index == 0 && self.view.can_sign_up => {
                self.locked = true;
                Outcome::Start(self.view.challenge_id.clone())
            }
            (3, _) => {
                self.locked = true;
                Outcome::Cancel
            }
            _ => Outcome::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poster(teammates: bool, coop: bool) -> Poster {
        Poster::new(PosterView { challenge_id: "photo_dwtn_01".into(), can_sign_up: true, teammates, coop, ..PosterView::default() })
    }

    #[test]
    fn options_follow_the_team_and_coop_flags() {
        assert_eq!(poster(false, false).option_texts(), ["ID_ONLINE_HUB_START_CHALLENGE"]);
        assert_eq!(poster(true, true).options(), [PosterOption::Start, PosterOption::PickTeammates, PosterOption::SignUpCoop]);
        assert_eq!(poster(false, true).options(), [PosterOption::Start, PosterOption::SignUpCoop]);
        let mut closed = poster(true, true);
        closed.view.can_sign_up = false;
        assert_eq!(closed.option_texts(), [NO_OPTION]);
        assert_eq!(closed.press(2), Outcome::Ignored, "the team gate blocks the start");
    }

    #[test]
    fn entry_one_without_teammates_is_coop() {
        let mut p = poster(false, true);
        p.set_index(1);
        assert_eq!(p.index(), 2);
        assert_eq!(p.press(2), Outcome::Ignored, "co-op is not offered locally");
        let mut p = poster(true, true);
        p.set_index(1);
        assert_eq!(p.index(), 1);
    }

    #[test]
    fn a_starts_b_cancels_and_the_first_press_locks() {
        let mut p = poster(false, false);
        assert_eq!(p.press(5), Outcome::Ignored);
        assert_eq!(p.press(2), Outcome::Start("photo_dwtn_01".into()));
        assert_eq!(p.press(3), Outcome::Ignored, "locked after the accept");
        let mut p = poster(false, false);
        assert_eq!(p.press(3), Outcome::Cancel);
        assert_eq!(p.press(2), Outcome::Ignored);
    }

    fn lot() -> Poster {
        let view = |id: &str| PosterView { challenge_id: id.into(), can_sign_up: true, ..PosterView::default() };
        Poster::lot(LotList {
            view: PosterView { challenge_id: "otl_dwtn_01".into(), can_sign_up: true, ..PosterView::default() },
            rows: vec![
                LotRow { text_id: "ID_CHALLENGE_TYPE_ACCUMULATION".into(), status: 2, activity: None },
                LotRow { text_id: "ID_A".into(), status: 1, activity: Some(("otl_a".into(), view("otl_a"))) },
                LotRow { text_id: "ID_B".into(), status: 0, activity: Some(("otl_b".into(), view("otl_b"))) },
            ],
            index: 0,
        })
    }

    /// 825ED160 / 825C19A8 / 825ED410 (re-read 2026-12-16): the list opens in state 10; A opens the row's poster
    /// (state 20), B goes back (state 10), A on Start starts the activity; B on the list ends the lot.
    #[test]
    fn the_lot_list_pages_follow_the_retail_answers() {
        let mut p = lot();
        assert_eq!(p.first_state(), STATE_LOT_LIST);
        assert_eq!(p.lot_chunk(), (vec!["ID_CHALLENGE_TYPE_ACCUMULATION".into(), "ID_A".into(), "ID_B".into()], vec![2, 1, 0]));
        assert_eq!(p.press(2), Outcome::Ignored, "a header row has no poster");
        p.set_lot_index(2);
        assert_eq!(p.press(2), Outcome::State(STATE_SIGN_UP));
        assert_eq!((p.page, p.view.challenge_id.as_str()), (Page::LotActivity, "otl_b"));
        assert_eq!(p.press(3), Outcome::State(STATE_LOT_LIST));
        assert_eq!((p.page, p.view.challenge_id.as_str()), (Page::LotList, "otl_dwtn_01"));
        p.set_lot_index(1);
        assert_eq!(p.press(2), Outcome::State(STATE_SIGN_UP));
        assert_eq!(p.press(2), Outcome::Start("otl_a".into()));
        assert_eq!(p.press(3), Outcome::Ignored, "locked after the start");
        let mut quit = lot();
        assert_eq!(quit.press(3), Outcome::Cancel);
        assert_eq!(poster(false, false).first_state(), STATE_SIGN_UP);
    }
}
