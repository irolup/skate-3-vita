//! Team contests and team races (upstream `contest_host.rs` / `race_host.rs` at `3a099ce9`, its doc 42 "Team contests"):
//! who rides for which team, the teams' names and logos, their results tables and the scene both teams stand in before
//! the start. Competitors 0 .. n/2 are the player's team (`ContestRun::team_of`, `RaceRun::team_of`).
use skate_core::challenges::results::TeamHeader;
use skate_core::challenges::teams::{intro_cast, names, NameTexts, TeamName};
use skate_data::career_rows::{Competitor, OutroScene, Teams};

/// What the profile says about the player's team.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamFacts {
    pub name: String,
    /// The career logo's row id (`logo_mongo`).
    pub logo: Option<String>,
    /// The joined teammates' names, in slot order.
    pub teammates: Vec<String>,
}

/// 825A5B20's logos for a team without one. NOT RETAIL YET (upstream): element 0 of its eight stands in.
const DEFAULT_LOGOS: [&str; 2] = ["logo_object_team_logo_team_red_7_mat", "logo_object_team_logo_team_blue_3_mat"];
/// Mates and opponents who ride at most two slots without a joined teammate (8256D4F0's second table).
const FILL_INS: [&str; 2] = ["Teammate 1", "Teammate 2"];

/// A character row's display name (`reynolds_race` shows as `#Reynolds`; the characters table is not on the Vita; NOT
/// RETAIL YET).
pub fn display_name(row: &str) -> String {
    let words: Vec<String> = row
        .split('_')
        .filter(|w| !matches!(*w, "race" | "races" | "general" | "contest" | "contests"))
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect();
    format!("#{}", words.join(" "))
}

/// The AI riders' display names on a team row, competitor 1 first: the player's teammates (one less than the listed
/// competitors), then the other team. Goofy vs Regular: the other stance's list is the opponents, the player's own
/// stance's list, shuffled, gives the teammates.
pub fn riders(teams: &Teams, listed: &[Competitor], facts: &TeamFacts, goofy: bool, rng: &mut dyn FnMut() -> u32) -> Vec<String> {
    let row = |c: &Competitor| display_name(&c.character);
    let mates = listed.len().saturating_sub(1);
    let (against, own) = if goofy { (&teams.against_goofy, &teams.against_regular) } else { (&teams.against_regular, &teams.against_goofy) };
    if teams.gvr && !against.is_empty() && !own.is_empty() {
        let mut order: Vec<usize> = (0..own.len()).collect();
        skate_core::career_stats::shuffle(&mut order, rng);
        return order.iter().take(mates).map(|&i| row(&own[i])).chain(against.iter().map(row)).collect();
    }
    let mate = |k: usize| facts.teammates.get(k).map_or_else(|| format!("#{}", FILL_INS[k % FILL_INS.len()]), |n| format!("#{n}"));
    (0..mates).map(mate).chain(listed.iter().map(row)).collect()
}

/// Which competitors ride when only `most` can: one teammate, then the other team, then the rest of the team. The
/// others still score (contests).
pub fn riding(ai: usize, most: usize) -> Vec<u32> {
    let first_opponent = (ai as u32 + 1) / 2;
    let mut ids: Vec<u32> = (1..first_opponent).take(1).chain(first_opponent..=ai as u32).chain(2..first_opponent).take(most).collect();
    ids.sort_unstable();
    ids
}

/// The two teams' names, texts (`ID_...`) or `#literal`s. Ours: the texts keep their first character (retail's graph
/// drops it, its texts start with a mark ours do not have).
pub fn team_names(teams: &Teams, facts: &TeamFacts, goofy: bool, pick: usize) -> [String; 2] {
    names(teams.gvr, !goofy, &teams.names, pick, &NameTexts::default()).map(|n| match n {
        TeamName::Text(id) => id,
        TeamName::PlayerTeam => format!("#{}", facts.name),
        TeamName::Literal(s) => s,
    })
}

/// The two teams' logo textures in the menu set; empty: none. The Goofy vs Regular list is [goofy, regular].
pub fn team_logos(teams: &Teams, facts: &TeamFacts, goofy: bool) -> [String; 2] {
    let swap = teams.gvr && !goofy;
    [0, 1].map(|t| match teams.logos.get(if swap { 1 - t } else { t }).map(String::as_str) {
        Some("current" | "current_singleplayer") => facts.logo.as_ref().map(|k| format!("logo_object_team_{k}_mat")).unwrap_or_default(),
        Some(asset) => asset.to_owned(),
        None => DEFAULT_LOGOS[t].to_owned(),
    })
}

/// The teams' result rows: the leader first, both second when level.
pub fn headers(names: &[String; 2], leader: Option<usize>, scores: [i32; 2], rounds_won: [i32; 2]) -> [TeamHeader; 2] {
    [0, 1].map(|t| TeamHeader { name: names[t].clone(), place: if leader == Some(t) { 1 } else { 2 }, score: scores[t], rounds_won: rounds_won[t] })
}

/// The team ahead of the other, none when level.
pub fn ahead<T: PartialOrd>([a, b]: [T; 2]) -> Option<usize> {
    if a > b { Some(0) } else if b > a { Some(1) } else { None }
}

/// Who stands in one of the intro scene's actor slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastSlot {
    Empty,
    Player,
    /// A rider, by its look number (`npc_skaters::look_of` its character).
    Rider(u32),
}

/// The scene both teams stand in before the start, with who takes each `dynamic` actor.
#[derive(Clone, Debug, PartialEq)]
pub struct Intro {
    pub scene: OutroScene,
    pub cast: Vec<CastSlot>,
}

/// The row's intro: the player's team first, except Goofy vs Regular with a regular player. `looks[c - 1]`: competitor
/// c's look number.
pub fn intro(teams: &Teams, goofy: bool, looks: &[u32]) -> Option<Intro> {
    let scene = teams.intro_nis.clone()?;
    let count = looks.len() + 1;
    let team_of: Vec<usize> = (0..count).map(|c| usize::from(c >= count / 2)).collect();
    let cast = intro_cast(&team_of, usize::from(teams.gvr && !goofy)).into_iter().map(|c| match c {
        0 => CastSlot::Player,
        c => usize::try_from(c - 1).ok().and_then(|i| looks.get(i)).map_or(CastSlot::Empty, |l| CastSlot::Rider(*l)),
    });
    Some(Intro { scene, cast: cast.collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(names: &[&str]) -> Vec<Competitor> {
        names.iter().map(|n| Competitor { character: (*n).into(), kind: 0 }).collect()
    }

    fn facts(mates: &[&str]) -> TeamFacts {
        TeamFacts { name: "New Team".into(), logo: Some("logo_mongo".into()), teammates: mates.iter().map(|m| (*m).to_owned()).collect() }
    }

    #[test]
    fn rider_names_come_from_their_row_keys() {
        assert_eq!(display_name("reynolds_race"), "#Reynolds");
        assert_eq!(display_name("dennis_busenitz"), "#Dennis Busenitz");
        assert_eq!(display_name("koston_contests"), "#Koston");
    }

    #[test]
    fn the_player_s_teammates_ride_before_the_listed_team() {
        let t = Teams::default();
        let listed = rows(&["puig_contests", "chris_cole", "danny_way"]);
        let mut rng = || 0;
        assert_eq!(riders(&t, &listed, &facts(&["Ann"]), false, &mut rng), ["#Ann", "#Teammate 2", "#Puig", "#Chris Cole", "#Danny Way"]);
        let g = Teams { gvr: true, against_regular: rows(&["a", "b", "c"]), against_goofy: rows(&["x", "y", "z"]), ..Default::default() };
        let regular = riders(&g, &listed, &facts(&[]), false, &mut rng);
        assert_eq!(regular[2..], ["#A", "#B", "#C"]);
        assert!(regular[..2].iter().all(|n| ["#X", "#Y", "#Z"].contains(&n.as_str())) && regular[0] != regular[1]);
        assert_eq!(riders(&g, &listed, &facts(&[]), true, &mut rng)[2..], ["#X", "#Y", "#Z"]);
    }

    #[test]
    fn three_riders_are_a_teammate_and_two_opponents() {
        assert_eq!(riding(3, 3), [1, 2, 3], "two a side: everyone");
        assert_eq!(riding(5, 3), [1, 3, 4]);
        assert_eq!(riding(5, 5), [1, 2, 3, 4, 5]);
        assert_eq!(riding(5, 0), [0u32; 0]);
    }

    #[test]
    fn names_and_logos_follow_the_row_and_the_stance() {
        let t = Teams { names: vec!["ID_TEAMNAME_CLICHE".into()], logos: vec!["current_singleplayer".into(), "brand".into()], ..Default::default() };
        assert_eq!(team_names(&t, &facts(&[]), false, 5), ["#New Team", "ID_TEAMNAME_CLICHE"]);
        assert_eq!(team_logos(&t, &facts(&[]), false), ["logo_object_team_logo_mongo_mat", "brand"]);
        assert_eq!(team_logos(&t, &TeamFacts::default(), false)[0], "", "no career logo, no picture");
        assert_eq!(team_logos(&Teams::default(), &facts(&[]), true), DEFAULT_LOGOS);
        let g = Teams { gvr: true, logos: vec!["goofy".into(), "regular".into()], ..Default::default() };
        assert_eq!(team_names(&g, &facts(&[]), true, 0), ["ID_GVR_TEAM_GOOFY", "ID_GVR_TEAM_REGULAR"]);
        assert_eq!((team_logos(&g, &facts(&[]), true)[0].as_str(), team_logos(&g, &facts(&[]), false)[0].as_str()), ("goofy", "regular"));
    }

    #[test]
    fn the_intro_puts_both_teams_in_their_slots() {
        use CastSlot::*;
        let scene = OutroScene { scene: "dom_intro".into(), located: true, position: [0.; 3], direction: [0.; 3], up: None };
        let t = Teams { intro_nis: Some(scene), ..Default::default() };
        assert_eq!(intro(&t, false, &[11, 12, 13]).unwrap().cast, [Player, Rider(11), Empty, Rider(12), Rider(13)]);
        let g = Teams { gvr: true, ..t.clone() };
        assert_eq!(intro(&g, false, &[1, 2, 3, 4, 5]).unwrap().cast, [Rider(3), Rider(4), Rider(5), Player, Rider(1), Rider(2)]);
        assert_eq!(intro(&g, true, &[1, 2, 3, 4, 5]).unwrap().cast[0], Player);
        assert!(intro(&Teams::default(), false, &[1]).is_none());
    }
}
