//! The end dialog's results table (a race's RACE_TIMES): rows, the table natives' data block and the race standings.
//! Research: `.local/research/race-results-rows.md` (race_shared build_results / end_heat, natives 8265E950 /
//! 8265DDF8, b925); docs/hails-additions/42-challenges.md "Race results".

use super::dpo::time_text;

/// eResultsLBType.DeathRace (82063B08 = 3.0): the layout a race's results use (rank, name, time).
pub const LAYOUT_DEATH_RACE: u32 = 3;
/// eResultsLBType BestTrickNonElimFloat / BestTrickNonElimInt: a contest without elimination (place, name, score).
pub const LAYOUT_BEST_TRICK_NON_ELIM_FLOAT: u32 = 4;
pub const LAYOUT_BEST_TRICK_NON_ELIM_INT: u32 = 5;
/// eResultGroupType (Results_SetActiveResultsMenu 825ECDB0; Next 825F1768 picks 0, Previous 825F17C0 picks 1).
pub const MENU_FINAL_RESULTS: u32 = 0;
pub const MENU_ROUND_RESULTS: u32 = 1;
/// eResultsLBType TeamChallengeResults / TeamChallengeInt / TeamChallengeFloat (b1093 2.2).
pub const LAYOUT_TEAM_RESULTS: u32 = 8;
pub const LAYOUT_TEAM_INT: u32 = 10;
pub const LAYOUT_TEAM_FLOAT: u32 = 11;
/// eResultsLBType PlaceNameScoreTime: the race's team tables (b1093 2.3).
pub const LAYOUT_PLACE_NAME_SCORE_TIME: u32 = 6;
/// eResultsLBType Name (endchallenge_teams enum value 13): the contest end options' member tables.
pub const LAYOUT_NAME: u32 = 13;

/// The race's texts and rules (retail values; data, so a mod can change them).
#[derive(Clone, Debug, PartialEq)]
pub struct ResultsRules {
    pub title: String,
    pub layout: u32,
    /// Column titles of the layout (single player).
    pub columns: Vec<String>,
    pub dnf: String,
    pub status_pass: String,
    pub status_won: String,
    pub status_lose: String,
}

impl Default for ResultsRules {
    fn default() -> Self {
        Self {
            title: "ID_CHALLENGE_COMMON_RACE_TIMES".into(),
            layout: LAYOUT_DEATH_RACE,
            columns: vec!["ID_LEADERBOARD_HEADER_RANK".into(), "ID_LEADERBOARD_NAME_HEADER".into(), "ID_LEADERBOARD_HEADER_TIME".into()],
            dnf: "ID_RACE_DNF".into(),
            status_pass: "ID_CHALLENG_RESULT_STATUS_PASS".into(),
            status_won: "ID_CHALLENG_RESULT_STATUS_WON".into(),
            status_lose: "ID_CHALLENG_RESULT_STATUS_LOSE".into(),
        }
    }
}

/// One row (a results record: place, time, status, name; keyed by the racer's stable id).
#[derive(Clone, Debug, PartialEq)]
pub struct ResultRow {
    pub id: u32,
    pub place: u32,
    pub name: String,
    /// Seconds; below 0 = did not finish (the DNF text).
    pub time: f32,
    pub status: String,
    pub local: bool,
    /// Results_SetPlayerData's int score (rec +0x04, the score text); None for races.
    pub score: Option<i32>,
    /// Its float (rec +0x0C).
    pub value: f32,
}

/// What the end dialog's results table shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ResultsView {
    pub title: String,
    pub layout: u32,
    pub columns: Vec<String>,
    pub rows: Vec<ResultRow>,
    pub dnf: String,
    /// Results_SetActiveResultsMenu (Results_GetLeaderboardType).
    pub active_menu: u32,
}

/// One item of the table's data block.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Number(f32),
    Text(String),
    Bool(bool),
    /// An AptArray item (the team block's row lists).
    Array(Vec<Cell>),
}

impl ResultsView {
    /// The rows in place order (8266BA50 with comparator 8265E930: place ascending).
    pub fn sorted(&self) -> Vec<&ResultRow> {
        let mut rows: Vec<&ResultRow> = self.rows.iter().collect();
        rows.sort_by_key(|r| r.place);
        rows
    }

    /// The local racer's place (Results_GetSelfRank), 0 when none.
    pub fn self_rank(&self) -> u32 {
        self.rows.iter().find(|r| r.local).map_or(0, |r| r.place)
    }

    /// The time cell's text: h:m:s.hh, or the DNF text (8265DDF8 path of 8265E950 item 4).
    pub fn time_text(&self, time: f32) -> String {
        if time >= 0.0 { time_text(time) } else { self.dnf.clone() }
    }

    /// Results_GetLeaderboardDataBlock (8265E950): 8 items per row in place order: place, score text, score value,
    /// status, time text, is local, row index, name. Races write score 0 (not shown by the DeathRace layout).
    pub fn data_block(&self) -> Vec<Cell> {
        self.sorted()
            .into_iter()
            .enumerate()
            .flat_map(|(i, r)| {
                [
                    Cell::Number(r.place as f32),
                    Cell::Text(r.score.map(|s| s.to_string()).unwrap_or_default()),
                    Cell::Number(r.value),
                    Cell::Text(r.status.clone()),
                    Cell::Text(self.time_text(r.time)),
                    Cell::Bool(r.local),
                    Cell::Number(i as f32),
                    Cell::Text(r.name.clone()),
                ]
            })
            .collect()
    }
}

/// A contest competitor's score for one results table.
#[derive(Clone, Debug, PartialEq)]
pub struct ContestScore {
    pub id: u32,
    pub name: String,
    pub local: bool,
    pub score: f32,
}

/// results_screen without elimination (contest_shared results_screen.stateenter@220-776, single player): the rows in
/// score order (descending, ties in competitor order), place = position; int layouts write the score as the int,
/// float layouts -1 and the score as the float. `columns` are the round's ResultsScreenHALIDCol1..3.
pub fn contest_results(scores: &[ContestScore], int: bool, title: &str, columns: &[String], active_menu: u32) -> ResultsView {
    let mut sorted: Vec<&ContestScore> = scores.iter().collect();
    sorted.sort_by(|a, b| b.score.total_cmp(&a.score));
    let rows = sorted.iter().enumerate().map(|(i, s)| ResultRow {
        id: s.id, place: i as u32 + 1, name: s.name.clone(), time: -1.0, status: String::new(), local: s.local,
        score: Some(if int { s.score as i32 } else { -1 }), value: s.score,
    }).collect();
    ResultsView {
        title: title.into(),
        layout: if int { LAYOUT_BEST_TRICK_NON_ELIM_INT } else { LAYOUT_BEST_TRICK_NON_ELIM_FLOAT },
        columns: columns.to_vec(),
        rows,
        dnf: String::new(),
        active_menu,
    }
}

/// One row of a team's round table (Results_SetPlayerData / Results_SetSecondLBPlayerData, rows of 0x4C).
#[derive(Clone, Debug, PartialEq)]
pub struct TeamRow {
    pub name: String,
    /// The int score (+0x04) and the float (+0x0C).
    pub score: i32,
    pub value: f32,
    pub local: bool,
    /// Results_SetPlayerTime (+0x3C): a race racer's time, negative for no finish; None where nothing sets it.
    pub time: Option<f32>,
}

/// A team's FinalResults row (R+0x13B8 + t*0x4C): place, int score, the 7th argument (rounds won).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TeamHeader {
    pub name: String,
    pub place: u32,
    pub score: i32,
    pub rounds_won: i32,
}

/// What endchallenge_teams shows (Mission.GetTeamResultsDataBlock 825BD5A8, research b1097 section 3).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TeamResultsView {
    pub title: String,
    /// R+0x1D7C (Results_SetIsFinalResults).
    pub final_results: bool,
    /// The local player's team (0-based).
    pub local_team: usize,
    /// The active table's menu type (+0x994).
    pub layout: u32,
    pub teams: [TeamHeader; 2],
    /// The round tables: team 1 (R+0x3C) and team 2 (R+0x40).
    pub tables: [Vec<TeamRow>; 2],
    /// The teams' logo textures (image_renderer LoadTeamLogo by team index; empty = none).
    pub logos: [String; 2],
}

impl TeamResultsView {
    fn float(&self) -> bool {
        self.layout == LAYOUT_TEAM_FLOAT
    }

    /// 825BCDC8 with 825BCD58 / 825BCD90: a table's rows, the int score (or with layout 0xB the float) descending.
    fn sorted(&self, t: usize) -> Vec<&TeamRow> {
        let mut rows: Vec<&TeamRow> = self.tables[t].iter().collect();
        if self.float() {
            rows.sort_by(|a, b| b.value.total_cmp(&a.value));
        } else {
            rows.sort_by(|a, b| b.score.cmp(&a.score));
        }
        rows
    }

    /// 825BCE90: places across both teams; both sorted lists are walked together, the higher row takes the next
    /// place, a tie gives both rows the place and skips one, the rest of a list counts on.
    pub fn places(&self, t: usize) -> Vec<u32> {
        let (a, b) = (self.sorted(0), self.sorted(1));
        let key = |r: &TeamRow| if self.float() { f64::from(r.value) } else { f64::from(r.score) };
        let (mut i, mut j, mut place) = (0, 0, 1u32);
        let mut out = Vec::new();
        while i < a.len() && j < b.len() {
            let d = key(a[i]) - key(b[j]);
            if d > 0.0 {
                if t == 0 { out.push(place); }
                i += 1;
                place += 1;
            } else if d < 0.0 {
                if t == 1 { out.push(place); }
                j += 1;
                place += 1;
            } else {
                out.push(place);
                i += 1;
                j += 1;
                place += 2;
            }
        }
        let left = if t == 0 { a.len() - i } else { b.len() - j };
        for _ in 0..left {
            out.push(place);
            place += 1;
        }
        out
    }

    /// 825BD398: a team's rows as 4 items: overall place, name, score text, time text (layout 0xE: the float as an int).
    /// The time item is 825BCCB8: 0 and up as the race rows' time text, below 0 "%s" of ID_RACE_DNF (dump 822217BC /
    /// 822217C8, 2026-12-19). NOT RETAIL YET: a row no SetPlayerTime reached (contests) shows a dash (the reset +0x3C
    /// is not read); the float layout's distance text (guess_Text_FormatDistance) is not read; the DNF byte +0x48
    /// (ID_SCORE_NOT_COUNTED via 825BCB08) stays clear.
    fn rows(&self, t: usize) -> Vec<Cell> {
        self.sorted(t).into_iter().zip(self.places(t)).map(|(r, place)| {
            let score = if self.float() { format!("{:.2}", r.value) } else { r.score.to_string() };
            let last = if self.layout == 0xE {
                (r.value as i32).to_string()
            } else {
                match r.time {
                    Some(t) if t >= 0.0 => super::dpo::time_text(t),
                    Some(_) => "ID_RACE_DNF".into(),
                    None => "-".into(),
                }
            };
            Cell::Array(vec![Cell::Text(place.to_string()), Cell::Text(r.name.clone()), Cell::Text(score), Cell::Text(last)])
        }).collect()
    }

    /// 825BD0C8: the local player's position in its team's sorted table, -1 when absent.
    pub fn local_order(&self) -> i32 {
        self.sorted(self.local_team.min(1)).iter().position(|r| r.local).map_or(-1, |p| p as i32)
    }

    /// The 17 items: isOnline, the table's +0x998 (0), title, final flag, the player's team, its row, the layout; then
    /// per team its name, place, score text, rounds won text and its rows.
    pub fn data_block(&self) -> Vec<Cell> {
        let mut out = vec![Cell::Bool(false), Cell::Number(0.0), Cell::Text(self.title.clone()), Cell::Bool(self.final_results),
            Cell::Number(self.local_team as f32), Cell::Number(self.local_order() as f32), Cell::Number(self.layout as f32)];
        for t in 0..2 {
            let h = &self.teams[t];
            out.extend([Cell::Text(h.name.clone()), Cell::Number(h.place as f32), Cell::Text(h.score.to_string()),
                Cell::Text(h.rounds_won.to_string()), Cell::Array(self.rows(t))]);
        }
        out
    }
}

/// A racer at the end of the heat (end_heat's RoundStandings input).
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub id: u32,
    pub name: String,
    pub local: bool,
    /// Its finish time, when it finished.
    pub finish: Option<f32>,
    /// Estimated seconds still to go (Race.GetEstimatedTimeToFinish), for a racer still riding.
    pub eta: f32,
}

/// end_heat + build_results (single player): finishers in finish order, then the racers still riding; an unfinished AI
/// racer gets the race time so far plus its estimated time to finish, the unfinished local racer did not finish (DNF);
/// status PASS while heats remain, else WON within `place_to_win` places, else LOSE.
pub fn race_results(standings: &[Standing], elapsed: f32, more_heats: bool, place_to_win: u32, rules: &ResultsRules) -> ResultsView {
    let time = |s: &Standing| match (s.finish, s.local) {
        (Some(t), _) if t > 0.001 => t,
        (_, true) => -2.0,
        _ => elapsed + s.eta.max(0.0),
    };
    // Finish order first (CurrentRaceScore: earlier finishers score higher), then the estimated times.
    let mut order: Vec<&Standing> = standings.iter().collect();
    order.sort_by(|a, b| {
        let key = |s: &Standing| (s.finish.is_none(), if s.finish.is_some() { s.finish.unwrap_or(0.0) } else { time(s).max(0.0) + if s.local { 1e9 } else { 0.0 } });
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
    });
    let rows = order
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let place = i as u32 + 1;
            let status = if more_heats {
                &rules.status_pass
            } else if place <= place_to_win {
                &rules.status_won
            } else {
                &rules.status_lose
            };
            ResultRow { id: s.id, place, name: s.name.clone(), time: time(s), status: status.clone(), local: s.local, score: None, value: 0.0 }
        })
        .collect();
    ResultsView { title: rules.title.clone(), layout: rules.layout, columns: rules.columns.clone(), rows, dnf: rules.dnf.clone(), active_menu: MENU_FINAL_RESULTS }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: u32, local: bool, finish: Option<f32>, eta: f32) -> Standing {
        Standing { id, name: format!("r{id}"), local, finish, eta }
    }

    #[test]
    fn finishers_rank_by_time_then_the_riders_by_estimate_and_an_unfinished_player_is_dnf() {
        let rules = ResultsRules::default();
        let v = race_results(&[s(0, true, Some(90.3), 0.0), s(1, false, Some(71.2), 0.0), s(2, false, None, 12.0), s(3, false, None, 4.0)], 92.0, false, 1, &rules);
        let order: Vec<(u32, u32, f32)> = v.sorted().iter().map(|r| (r.id, r.place, r.time)).collect();
        assert_eq!(order, vec![(1, 1, 71.2), (0, 2, 90.3), (3, 3, 96.0), (2, 4, 104.0)]);
        assert_eq!(v.self_rank(), 2);
        assert_eq!(v.rows.iter().find(|r| r.id == 1).unwrap().status, rules.status_won);
        assert_eq!(v.rows.iter().find(|r| r.id == 0).unwrap().status, rules.status_lose);
        let dnf = race_results(&[s(0, true, None, 30.0), s(1, false, Some(80.0), 0.0)], 150.0, false, 1, &rules);
        assert_eq!(dnf.sorted().last().unwrap().id, 0);
        assert_eq!(dnf.time_text(dnf.sorted()[1].time), "ID_RACE_DNF");
    }

    #[test]
    fn the_data_block_has_eight_items_per_row_in_place_order() {
        let v = race_results(&[s(0, true, Some(70.5), 0.0), s(1, false, Some(75.5), 0.0)], 80.0, false, 1, &ResultsRules::default());
        let b = v.data_block();
        assert_eq!(b.len(), 16);
        assert_eq!(b[0], Cell::Number(1.0));
        assert_eq!(b[4], Cell::Text("01:10.50".into()));
        assert_eq!(b[5], Cell::Bool(true));
        assert_eq!(b[7], Cell::Text("r0".into()));
        assert_eq!(b[14], Cell::Number(1.0));
        assert_eq!(v.layout, LAYOUT_DEATH_RACE);
    }

    #[test]
    fn contest_tables_sort_by_score_and_write_int_or_float() {
        let c = |id, score| ContestScore { id, name: format!("#{id}"), local: id == 0, score };
        let v = contest_results(&[c(0, 500.0), c(1, 900.0), c(2, 500.0)], true, "T", &[], MENU_ROUND_RESULTS);
        assert_eq!(v.rows.iter().map(|r| (r.id, r.place)).collect::<Vec<_>>(), [(1, 1), (0, 2), (2, 3)], "ties in competitor order");
        assert_eq!((v.layout, v.active_menu, v.self_rank()), (LAYOUT_BEST_TRICK_NON_ELIM_INT, MENU_ROUND_RESULTS, 2));
        assert_eq!(v.data_block()[1], Cell::Text("900".into()));
        let f = contest_results(&[c(0, 12.5)], false, "T", &[], MENU_FINAL_RESULTS);
        assert_eq!((f.layout, f.rows[0].score, f.rows[0].value), (LAYOUT_BEST_TRICK_NON_ELIM_FLOAT, Some(-1), 12.5));
    }

    #[test]
    fn team_block_places_rows_across_both_teams() {
        let row = |name: &str, score, local| TeamRow { name: name.into(), score, value: 0.0, local, time: None };
        let v = TeamResultsView {
            title: "T".into(), final_results: false, local_team: 0, layout: LAYOUT_TEAM_INT,
            teams: [TeamHeader { name: "#Red".into(), place: 1, score: 900, rounds_won: 1 }, TeamHeader { name: "#Blue".into(), place: 2, score: 700, rounds_won: 0 }],
            tables: [vec![row("a", 300, false), row("me", 600, true)], vec![row("b", 600, false), row("c", 100, false)]], logos: Default::default(),
        };
        // 825BCE90: 600 / 600 tie at 1, then 3 and 4.
        assert_eq!((v.places(0), v.places(1)), (vec![1, 3], vec![1, 4]));
        assert_eq!(v.local_order(), 0);
        let b = v.data_block();
        assert_eq!(b.len(), 17);
        assert_eq!((&b[4], &b[5], &b[6]), (&Cell::Number(0.0), &Cell::Number(0.0), &Cell::Number(10.0)));
        assert_eq!((&b[7], &b[9], &b[10]), (&Cell::Text("#Red".into()), &Cell::Text("900".into()), &Cell::Text("1".into())));
        let Cell::Array(red) = &b[11] else { panic!() };
        assert_eq!(red[0], Cell::Array(vec![Cell::Text("1".into()), Cell::Text("me".into()), Cell::Text("600".into()), Cell::Text("-".into())]));
    }

    #[test]
    fn race_team_rows_write_the_time_or_the_dnf_text() {
        let row = |name: &str, score, time| TeamRow { name: name.into(), score, value: 0.0, local: false, time: Some(time) };
        let v = TeamResultsView {
            title: "T".into(), final_results: false, local_team: 0, layout: LAYOUT_PLACE_NAME_SCORE_TIME,
            teams: Default::default(),
            tables: [vec![row("a", 3, 65.25), row("b", 0, -1.0)], vec![]], logos: Default::default(),
        };
        let b = v.data_block();
        let Cell::Array(red) = &b[11] else { panic!() };
        assert_eq!(red[0], Cell::Array(vec![Cell::Text("1".into()), Cell::Text("a".into()), Cell::Text("3".into()), Cell::Text("01:05.25".into())]));
        assert_eq!(red[1], Cell::Array(vec![Cell::Text("2".into()), Cell::Text("b".into()), Cell::Text("0".into()), Cell::Text("ID_RACE_DNF".into())]));
    }

    #[test]
    fn end_options_name_tables_keep_member_order() {
        let row = |name: &str, local| TeamRow { name: name.into(), score: 0, value: 0.0, local, time: None };
        let v = TeamResultsView {
            title: "T".into(), final_results: true, local_team: 1, layout: LAYOUT_NAME,
            teams: [TeamHeader { name: "#Red".into(), place: 2, score: 1, rounds_won: 0 }, TeamHeader { name: "#Blue".into(), place: 1, score: 2, rounds_won: 0 }],
            tables: [vec![row("a", false), row("b", false)], vec![row("c", false), row("me", true)]], logos: Default::default(),
        };
        // Every score 0: the 825BCE90 walk ties each pair, so both sides count 1, 3.
        assert_eq!((v.places(0), v.places(1)), (vec![1, 3], vec![1, 3]));
        assert_eq!(v.local_order(), 1);
        let b = v.data_block();
        assert_eq!((&b[3], &b[6]), (&Cell::Bool(true), &Cell::Number(13.0)));
        let Cell::Array(blue) = &b[16] else { panic!() };
        assert_eq!(blue[1], Cell::Array(vec![Cell::Text("3".into()), Cell::Text("me".into()), Cell::Text("0".into()), Cell::Text("-".into())]));
    }
}
