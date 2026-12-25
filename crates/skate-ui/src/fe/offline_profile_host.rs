//! The Skate Profile screen's natives (skate-game `offline_profile_host.rs`, PR #52 `b110bab`; doc 31 "Skate Profile",
//! research b308): the Progression object (registrar 0x825AFBA8) and the Stats object (registrar 0x825AB630) the movie
//! `profile/offline_skateProfile` reads its pages from. The tabs are `skate_core::offline_profile`; this host answers
//! the movie's calls from the page data and queues the screen states the C++ posts back (applied by the menu stage
//! after the call returns).
//!
//! skate_vita: no mods, so upstream's `ProfileMods` layers are not taken. The progression page is the career's (Phase
//! 5 C5: `career_host::CareerHost::profile` fills `data`); the arms below are PR #68's (`06f27a5c`).
use crate::fe::apt_vm::{Value, Vm};
use skate_core::offline_profile::{OfflineProfile, ProfileData, ProfileOverall, ProfileRules, StatRow, StatValue};

#[derive(Clone, Default)]
pub struct OfflineProfileHost {
    pub screen: OfflineProfile,
    pub rules: ProfileRules,
    pub data: ProfileData,
    /// Screen states to post to the movie, in order (held until the movie loaded).
    pub states: Vec<i32>,
    /// The movie reported OnScreenLoaded.
    pub loaded: bool,
    /// The members the movie called (tests).
    #[cfg(test)]
    pub asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl OfflineProfileHost {
    /// Init 0x8264C530: tab 0 and its page.
    pub fn open(&mut self) {
        let (screen, states) = OfflineProfile::open(&self.rules);
        self.screen = screen;
        self.states = states;
        self.loaded = false;
    }

    /// A Progression / Stats member call; None for anything else.
    pub fn call(&self, vm: &mut Vm, object: &str, method: &str) -> Result<Option<Value>, String> {
        #[cfg(test)]
        if object == "Progression" || object == "Stats" {
            self.asked.lock().unwrap().push(format!("{object}.{method}"));
        }
        Ok(Some(match (object, method) {
            // 0x825AC888: the FE 61 screen's tab index (+0x3C).
            ("Stats", "GetCareerProfileSelectedTab") => Value::Number(self.screen.tab as f64),
            ("Stats", "GetStatsChunk") => rows(vm, &self.data.stats)?,
            ("Stats", "GetPersonalBestChunk") => rows(vm, &self.data.personal_bests)?,
            ("Progression", "GetOverallCareerData") => overall(vm, &self.data.career, false)?,
            ("Progression", "GetOverallChallengeData") => overall(vm, &self.data.challenges, true)?,
            // Dots: [percent (DOT_DATA_PERCENT 0), boards (DOT_DATA_BOARDS 1)]; summary groups: [milestones
            // (SUMMARY_GROUP_MILESTONES 0), challenges (_CHALLENGES 1)] (b895 §A).
            ("Progression", "GetMilestoneDotData") => {
                let mut dots = Vec::with_capacity(self.data.dots.len());
                for &(percent, boards) in &self.data.dots {
                    dots.push(Value::Object(vm.array(vec![Value::Number(percent), Value::Number(boards)])?));
                }
                Value::Object(vm.array(dots)?)
            }
            ("Progression", "GetSummaryGroupData") => {
                let mut milestones = Vec::with_capacity(self.data.milestone_rows.len());
                for r in &self.data.milestone_rows {
                    let [skater, park, challenge] = r.flags.map(Value::Bool);
                    milestones.push(Value::Object(vm.array(vec![Value::Text(r.title.clone()), Value::Text(r.icon.clone()),
                        Value::Number(r.sales), Value::Number(r.threshold), skater, park, challenge, Value::Bool(r.locked)])?));
                }
                let mut challenges = Vec::with_capacity(self.data.challenge_rows.len());
                for r in &self.data.challenge_rows {
                    challenges.push(Value::Object(vm.array(vec![Value::Text(r.title.clone()), Value::Text(r.icon.clone()),
                        Value::Number(r.total), Value::Number(r.done), Value::Number(r.killable), Value::Number(r.killed)])?));
                }
                let groups = vec![Value::Object(vm.array(milestones)?), Value::Object(vm.array(challenges)?)];
                Value::Object(vm.array(groups)?)
            }
            _ => return Ok(None),
        }))
    }
}

/// Career [title, icon, current, total]; challenges [title, icon, total, current] (b895 §A).
fn overall(vm: &mut Vm, o: &ProfileOverall, total_first: bool) -> Result<Value, String> {
    let (a, b) = if total_first { (o.total, o.current) } else { (o.current, o.total) };
    let items = vec![Value::Text(o.title.clone()), Value::Text(o.icon.clone()), Value::Number(a), Value::Number(b)];
    Ok(Value::Object(vm.array(items)?))
}

/// One [label, value] array per row.
fn rows(vm: &mut Vm, rows: &[StatRow]) -> Result<Value, String> {
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let value = match &r.value {
            StatValue::Number(n) => Value::Number(*n),
            StatValue::Text(t) => Value::Text(t.clone()),
        };
        out.push(Value::Object(vm.array(vec![Value::Text(r.label.clone()), value])?));
    }
    Ok(Value::Object(vm.array(out)?))
}
