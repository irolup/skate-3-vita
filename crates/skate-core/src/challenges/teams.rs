//! Team row names (contest_shared setup_code @341-431; doc 42 "Team contests"). Every name but the player's team name
//! is a text id whose localized text retail cuts with `string.sub(text, 2)` (its first character dropped).

/// One team's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TeamName {
    /// A text id, shown localized without its first character.
    Text(String),
    /// The player's career team name (Progression.GetTeamName), as is.
    PlayerTeam,
    /// Text shown as is (the graph's missing-data text).
    Literal(String),
}

/// The names of team 0 (the player's) and team 1. A mod can replace the text ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameTexts {
    pub goofy: String,
    pub regular: String,
    pub missing: String,
}

impl Default for NameTexts {
    fn default() -> Self {
        Self { goofy: "ID_GVR_TEAM_GOOFY".into(), regular: "ID_GVR_TEAM_REGULAR".into(), missing: "#Missing TeamNames. Fix Data".into() }
    }
}

/// IsGVR: the player's team takes the player's stance name (AI.GetIfSkaterIsRegularStance), the other team the
/// other one. Otherwise the player's team name, and for the other team `pool[pick % len]` (Random.GetRandomNumber over
/// TeamNames), or the missing text when the pool is empty.
pub fn names(gvr: bool, player_regular: bool, pool: &[String], pick: usize, texts: &NameTexts) -> [TeamName; 2] {
    if gvr {
        let (mine, other) = if player_regular { (&texts.regular, &texts.goofy) } else { (&texts.goofy, &texts.regular) };
        return [TeamName::Text(mine.clone()), TeamName::Text(other.clone())];
    }
    let other = if pool.is_empty() { TeamName::Literal(texts.missing.clone()) } else { TeamName::Text(pool[pick % pool.len()].clone()) };
    [TeamName::PlayerTeam, other]
}

/// `string.sub(text, 2)`: the localized text without its first character.
pub fn cut(text: &str) -> &str {
    text.char_indices().nth(1).map_or("", |(i, _)| &text[i..])
}

/// The team intro's cast (contest nis_with_characters / race dynamic_character_nis, b1080 section 1): every competitor
/// of team `first` in order, -1 up to slot 3, then the other team's. `team_of[c]` is competitor c's team (0 or 1).
pub fn intro_cast(team_of: &[usize], first: usize) -> Vec<i32> {
    let of = |t: usize| team_of.iter().enumerate().filter(move |&(_, &x)| x == t).map(|(c, _)| c as i32);
    let mut cast: Vec<i32> = of(first).collect();
    cast.resize(cast.len().max(3), -1);
    cast.extend(of(1 - first));
    cast
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_names_follow_the_graph() {
        let t = NameTexts::default();
        let gvr = names(true, true, &[], 0, &t);
        assert_eq!(gvr, [TeamName::Text("ID_GVR_TEAM_REGULAR".into()), TeamName::Text("ID_GVR_TEAM_GOOFY".into())]);
        assert_eq!(names(true, false, &[], 0, &t)[0], TeamName::Text("ID_GVR_TEAM_GOOFY".into()));
        let pool = vec!["ID_TEAMNAME_CLICHE".to_string(), "ID_TEAMNAME_HESH".into()];
        assert_eq!(names(false, true, &pool, 3, &t), [TeamName::PlayerTeam, TeamName::Text("ID_TEAMNAME_HESH".into())]);
        assert_eq!(names(false, false, &[], 0, &t)[1], TeamName::Literal("#Missing TeamNames. Fix Data".into()));
        assert_eq!((cut("_Cliche"), cut("a"), cut("")), ("Cliche", "", ""));
    }

    #[test]
    fn intro_cast_pads_the_first_team_to_three_slots() {
        assert_eq!(intro_cast(&[0, 0, 1, 1], 0), vec![0, 1, -1, 2, 3]);
        assert_eq!(intro_cast(&[0, 0, 1, 1], 1), vec![2, 3, -1, 0, 1], "GVR with a regular player: the other team first");
        assert_eq!(intro_cast(&[0, 0, 0, 1, 1, 1], 0), vec![0, 1, 2, 3, 4, 5]);
    }
}
