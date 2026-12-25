//! A contest's commentary and its out of bounds rules (retail `contest_shared`; upstream `contest_host.rs` at `3a099ce9`,
//! its doc 42 "Lead lines", "Round lines", "Results lines"): what the announcer says when the lead changes, a round starts,
//! ends or shows its results, and what happens to a player who leaves the round's boundary. The rows name every line; the
//! speech player picks the clips. The out of bounds times are the graph's own (`triggerexitcollision` @13-44, `timerexpired`
//! @229-248 and @478-501): the line and the static after `AudioOutOfBoundsWarningTime`, the player back on the start slot
//! 3 s after that.
//!
//! Not here: the "new lead" message (no contest of the disc sets its texts) and the eliminated line (no elimination contest).
use skate_data::career_rows::{RoundSpeech, SpeechInfo};

const TPS: f32 = 60.0;
/// The two commentators.
pub const ANNOUNCERS: [u32; 2] = [35, 36];
/// `PlayAnnouncerSpeech(307, n)`: a line of the wrong trick type.
const TYPE_WRONG: u32 = 307;
/// `PlayAnnouncerSpeech(483)`: a new lead in a solo run round.
const GLORY_RUN: u32 = 483;
/// `Effects.StartEffect(OOB, 5.0)`: the seconds the static takes to cover the screen.
pub const STATIC_SECONDS: f32 = 5.0;
/// The competitor's timer runs `AudioOutOfBoundsWarningTime` + 3 s.
const PUT_BACK_SECONDS: f32 = 3.0;
/// The request's words: the round's or variant's number as a bit.
const WORD_ROUND: usize = 7;
const WORD_VARIANT: usize = 17;

/// Who a line is about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum About {
    #[default]
    Nobody,
    Player,
    /// The competitor's row name (`dway_contests`).
    Rider(String),
}

/// A line the contest asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Call {
    /// 35 or 36: a commentator; else a pro's own voice.
    pub character: u32,
    pub line: u32,
    pub about: About,
    /// One word of the request's block (index, value).
    pub word: Option<(usize, u32)>,
}

fn bit(n: u32) -> u32 {
    n.checked_sub(1).map_or(0, |b| 1u32.checked_shl(b).unwrap_or(0))
}

fn secs(s: f32) -> i32 {
    (s * TPS).round() as i32
}

/// The lead of a round, for [`Commentary::score`].
#[derive(Clone, Copy, Debug)]
pub struct Lead {
    pub competitor: usize,
    pub took: bool,
    pub teams: bool,
    pub solo: bool,
    pub elapsed: f32,
    pub left: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Commentary {
    /// The contest's commentator.
    announcer: Option<u32>,
    /// The round standings' first place, kept into the next round's countdown.
    leader: usize,
    /// Each earlier round's winner (None: a team lost one).
    winners: Vec<Option<usize>>,
    points_this_round: bool,
    new_leader: Option<i32>,
    end_warning: Option<i32>,
    /// Ticks to the out of bounds line and the static, and to the start slot.
    warning: Option<i32>,
    put_back: Option<i32>,
    /// Ticks since the static started.
    since_static: Option<i32>,
    pub calls: Vec<Call>,
}

fn expired(timer: &mut Option<i32>) -> bool {
    let Some(left) = timer.as_mut() else { return false };
    *left -= 1;
    if *left > 0 {
        return false;
    }
    *timer = None;
    true
}

/// UpdateScore's TookTheLead: the scorer passes a competitor only with a strictly higher round score, and passing into first
/// place takes the lead; so do the round's first points.
pub fn took_the_lead(before: &[f32], after: &[f32], scorer: usize, first_points: bool) -> bool {
    let others = |s: &[f32]| s.iter().enumerate().filter(|(i, _)| *i != scorer).map(|(_, v)| *v).fold(f32::MIN, f32::max);
    let of = |s: &[f32]| s.get(scorer).copied().unwrap_or(0.0);
    first_points || (of(before) <= others(before) && of(after) > others(after))
}

/// The NewLeaderTimerID's competitor: the first, when it leads the second by at least `min_points`.
fn clear_leader(scores: &[f32], min_points: i32) -> Option<usize> {
    let mut order: Vec<usize> = (0..scores.len()).collect();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]).then(a.cmp(b)));
    let first = *order.first()?;
    let second = order.get(1).map_or(0.0, |&i| scores[i]);
    (min_points as f32 <= scores[first] - second).then_some(first)
}

impl Commentary {
    pub fn new(announcer: Option<u32>) -> Self {
        Self { announcer: announcer.filter(|a| ANNOUNCERS.contains(a)), ..Self::default() }
    }

    fn say(&mut self, info: Option<SpeechInfo>, about: About, word: Option<(usize, u32)>) {
        let Some(info) = info else { return };
        // A commentator's line is said by the contest's own commentator (system +1036); without one nobody says it.
        let character = if ANNOUNCERS.contains(&info.character) { self.announcer } else { Some(info.character) };
        if let Some(character) = character {
            self.calls.push(Call { character, line: info.line, about, word });
        }
    }

    fn announce(&mut self, line: u32, word: Option<(usize, u32)>) {
        if let Some(character) = self.announcer {
            self.calls.push(Call { character, line, about: About::Nobody, word });
        }
    }

    /// The competitors' first points of the round, before [`Self::score`].
    pub fn first_points(&mut self, points: f32) -> bool {
        let first = !self.points_this_round && points > 0.0;
        self.points_this_round |= points > 0.0;
        first
    }

    /// countdown.stateenter: the round's number (word 7), and from round 2 the history line when the player won every
    /// earlier one. `team_wins`: the rounds the player's team won (None without teams).
    pub fn countdown(&mut self, speech: &RoundSpeech, round: usize, team_wins: Option<u32>) {
        if round <= 1 {
            self.winners.clear();
        } else if self.winners.len() < round - 1 {
            self.winners.push(match team_wins {
                Some(wins) => (wins as usize == round - 1).then_some(0),
                None => Some(self.leader),
            });
        }
        self.say(speech.round_start, About::Nobody, Some((WORD_ROUND, bit(round as u32))));
        if round > 1 && self.winners.iter().all(|w| *w == Some(0)) {
            self.say(speech.round_start_history, About::Nobody, None);
        }
    }

    /// run_round.stateenter.
    pub fn round_start(&mut self, speech: &RoundSpeech, round_time: i32) {
        self.points_this_round = false;
        self.new_leader = None;
        self.in_bounds();
        self.end_warning = speech.round_end_warning_time.map(|w| secs((round_time - w) as f32));
    }

    /// The round's timers stop (end_round, or the contest is left).
    pub fn round_stop(&mut self) {
        self.new_leader = None;
        self.end_warning = None;
        self.in_bounds();
    }

    /// AudioRoundEnd, at RoundTime - 3 s.
    pub fn round_end(&mut self, speech: &RoundSpeech) {
        self.say(speech.round_end, About::Nobody, None);
    }

    /// The round scores changed: a competitor passes the leader only with a strictly higher score.
    pub fn standings(&mut self, scores: &[f32]) {
        for (c, s) in scores.iter().enumerate() {
            if *s > scores.get(self.leader).copied().unwrap_or(f32::MIN) {
                self.leader = c;
            }
        }
    }

    /// results_screen.stateenter: the results line with the round's number, then the win or lose line.
    pub fn results(&mut self, speech: &RoundSpeech, round: usize) {
        self.say(speech.results, About::Nobody, Some((WORD_ROUND, bit(round as u32))));
        self.say(if self.leader == 0 { speech.results_win } else { speech.results_lose }, About::Nobody, None);
    }

    pub fn wrong_type(&mut self, modifier: u32) {
        self.announce(TYPE_WRONG, Some((WORD_VARIANT, bit(modifier))));
    }

    /// What UpdateScore says when a competitor takes the lead (setup_code @504-731), in order.
    pub fn score(&mut self, speech: &RoundSpeech, lead: Lead, about: About) {
        if !lead.took {
            return;
        }
        if lead.teams {
            self.say(speech.new_leader, About::Nobody, None);
            return;
        }
        if lead.solo {
            self.say(speech.new_leader, about.clone(), None);
        } else if lead.elapsed < speech.lead_early_time as f32 {
            self.say(speech.lead_early, about.clone(), None);
        } else {
            self.new_leader = Some(secs(speech.new_leader_time as f32));
        }
        if lead.competitor == 0 && lead.left < speech.lead_late_time as f32 {
            self.say(speech.lead_late, about, None);
        }
        if lead.solo {
            self.announce(GLORY_RUN, None);
        }
    }

    pub fn path_end(&mut self, speech: &RoundSpeech) {
        self.say(speech.run_complete, About::Nobody, None);
    }

    /// The player left the round's boundary.
    pub fn left(&mut self, speech: &RoundSpeech) {
        let warning = speech.out_of_bounds_warning_time.unwrap_or(0) as f32;
        self.warning = speech.out_of_bounds_warning.map(|_| secs(warning));
        self.put_back = Some(secs(warning + PUT_BACK_SECONDS));
    }

    /// The player is in the boundary: no timers, `Effects.ResetEffect(OOB)`.
    pub fn in_bounds(&mut self) {
        (self.warning, self.put_back, self.since_static) = (None, None, None);
    }

    /// How much of the screen the static covers, 0 to 1.
    pub fn static_amount(&self) -> f32 {
        self.since_static.map_or(0.0, |t| (t as f32 / (STATIC_SECONDS * TPS)).min(1.0))
    }

    /// One tick of a running round. True: the player goes back to the start slot now.
    pub fn tick(&mut self, speech: &RoundSpeech, scores: &[f32], about: impl Fn(usize) -> About) -> bool {
        if expired(&mut self.new_leader) {
            if let Some(leader) = clear_leader(scores, speech.new_leader_points) {
                self.say(speech.new_leader, about(leader), None);
            }
        }
        if expired(&mut self.end_warning) {
            self.say(speech.round_end_warning, About::Nobody, None);
        }
        if let Some(t) = self.since_static.as_mut() {
            *t += 1;
        }
        if expired(&mut self.warning) {
            self.say(speech.out_of_bounds_warning, About::Nobody, None);
            self.since_static = Some(0);
        }
        let back = expired(&mut self.put_back);
        if back {
            self.in_bounds();
        }
        back
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: u32) -> Option<SpeechInfo> {
        Some(SpeechInfo { character: 36, line: n })
    }

    fn speech() -> RoundSpeech {
        RoundSpeech {
            new_leader: line(411), lead_late: line(413), round_start: line(403), round_start_history: line(481), round_end: line(424),
            round_end_warning: line(408), out_of_bounds_warning: line(415), results: line(425), new_leader_points: 300, new_leader_time: 2,
            lead_late_time: 20, lead_early_time: 1, round_end_warning_time: Some(11), out_of_bounds_warning_time: Some(1), ..Default::default()
        }
    }

    fn said(c: &mut Commentary) -> Vec<u32> {
        std::mem::take(&mut c.calls).into_iter().map(|c| c.line).collect()
    }

    #[test]
    fn a_player_out_of_bounds_gets_the_line_then_the_static_then_the_start_slot() {
        let (mut c, s) = (Commentary::new(Some(36)), speech());
        c.left(&s);
        let mut back = 0;
        for t in 1..=600 {
            if c.tick(&s, &[0.0; 2], |_| About::Nobody) {
                back = t;
                break;
            }
            assert_eq!(c.static_amount() > 0.0, t > 60, "tick {t}");
        }
        assert_eq!((back, said(&mut c)), (240, vec![415]));
        assert_eq!(c.static_amount(), 0.0, "reset with the teleport");
        // Back in time: nothing happens.
        c.left(&s);
        (0..59).for_each(|_| assert!(!c.tick(&s, &[0.0; 2], |_| About::Nobody)));
        c.in_bounds();
        (0..600).for_each(|_| assert!(!c.tick(&s, &[0.0; 2], |_| About::Nobody)));
        assert!(said(&mut c).is_empty());
    }

    #[test]
    fn a_clear_lead_is_named_two_seconds_later() {
        let (mut c, s) = (Commentary::new(Some(36)), speech());
        c.round_start(&s, 90);
        let lead = Lead { competitor: 1, took: true, teams: false, solo: false, elapsed: 30.0, left: 60.0 };
        c.score(&s, lead, About::Rider("dway_contests".into()));
        assert!(said(&mut c).is_empty());
        let who = |c: usize| if c == 0 { About::Player } else { About::Rider("dway_contests".into()) };
        (0..120).for_each(|_| assert!(!c.tick(&s, &[100.0, 900.0], who)));
        assert_eq!(std::mem::take(&mut c.calls), [Call { character: 36, line: 411, about: About::Rider("dway_contests".into()), word: None }]);
        // Under the points it needs: silent.
        c.score(&s, lead, About::Nobody);
        (0..120).for_each(|_| assert!(!c.tick(&s, &[700.0, 900.0], who)));
        assert!(said(&mut c).is_empty());
        // The player's late lead is said at once; a solo run round's lead with the glory run.
        c.score(&s, Lead { competitor: 0, left: 10.0, elapsed: 80.0, ..lead }, About::Player);
        assert_eq!(said(&mut c), [413]);
        c.score(&s, Lead { solo: true, ..lead }, About::Nobody);
        assert_eq!(said(&mut c), [411, 483]);
        c.score(&s, Lead { teams: true, ..lead }, About::Nobody);
        assert_eq!(said(&mut c), [411]);
        c.score(&s, Lead { took: false, ..lead }, About::Nobody);
        assert!(said(&mut c).is_empty());
    }

    #[test]
    fn the_history_line_needs_every_earlier_round() {
        let (mut c, s) = (Commentary::new(Some(35)), speech());
        c.countdown(&s, 1, None);
        assert_eq!(std::mem::take(&mut c.calls), [Call { character: 35, line: 403, about: About::Nobody, word: Some((7, 1)) }], "the contest's own commentator");
        c.standings(&[900.0, 100.0]);
        c.countdown(&s, 2, None);
        assert_eq!(said(&mut c), [403, 481]);
        c.standings(&[0.0, 0.0]);
        assert_eq!(c.leader, 0, "the next round's zeros change nothing");
        c.standings(&[0.0, 5.0]);
        c.countdown(&s, 3, None);
        assert_eq!(said(&mut c), [403]);
        // A retry starts over; with teams the team's wins count.
        c.countdown(&s, 1, Some(0));
        c.countdown(&s, 2, Some(1));
        assert_eq!(said(&mut c), [403, 403, 481]);
        c.results(&s, 2);
        assert_eq!(c.calls[0].word, Some((7, 2)));
    }

    #[test]
    fn the_end_warning_and_a_pro_host() {
        let (mut c, mut s) = (Commentary::new(Some(4)), speech());
        s.round_end_warning = Some(SpeechInfo { character: 4, line: 1232 });
        c.round_start(&s, 12);
        (0..60).for_each(|_| assert!(!c.tick(&s, &[0.0], |_| About::Nobody)));
        assert_eq!(std::mem::take(&mut c.calls), [Call { character: 4, line: 1232, about: About::Nobody, word: None }]);
        c.round_end(&s);
        c.wrong_type(3);
        assert!(c.calls.is_empty(), "no commentator: their lines stay silent");
        let mut c = Commentary::new(Some(36));
        c.wrong_type(3);
        assert_eq!(c.calls[0].word, Some((17, 4)));
    }

    #[test]
    fn passing_into_first_place_takes_the_lead() {
        assert!(took_the_lead(&[0.0, 0.0], &[10.0, 0.0], 0, true));
        assert!(took_the_lead(&[5.0, 10.0], &[15.0, 10.0], 0, false));
        assert!(!took_the_lead(&[5.0, 10.0], &[10.0, 10.0], 0, false), "a tie does not pass");
        assert!(!took_the_lead(&[15.0, 10.0], &[20.0, 10.0], 0, false), "already first");
    }
}
