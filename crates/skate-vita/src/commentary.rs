//! The contests' commentator on the Vita: which clips a contest's line plays, and when. The rules are the game's own
//! (`skate_audio::world`: the event table, the takes' histories, the per event timers) on the `announcer` section of the
//! speech index (`vita-bake speech`); `speech_play` plays the files one after the other.
//!
//! NOT RETAIL: one stream (retail's channel has two): a line that may not interrupt waits for the one playing, as long as its
//! event's queue timeout allows. A round start with a history line plays the history line alone (it opens with the start's
//! own first clip).
use std::collections::{BTreeMap, HashMap, VecDeque};

use serde_json::Value;
use skate_audio::world::announcer::{AnnouncerLevel, Block, Context, BLOCK};
use skate_audio::world::speech_manager::{EventTuning, GateInputs, SpeechManager};
use skate_audio::world::speech_rules::{ClipHeader, ClipRef, Event, EventTable, Library, Record};
use skate_audio::world::Lcg;
use skate_sim::challenges::contest_speech::{About, Call, ANNOUNCERS};

/// The script lines about who leads: they also take the player's word.
const LEAD_LINES: [&str; 2] = ["411", "413"];
const START_LINE: u32 = 403;
const HISTORY_LINES: [u32; 3] = [436, 481, 482];
/// The queue timeouts count the game's visual ticks.
const TICKS_PER_SECOND: f64 = 60.0;

/// A line with its clips' files, in order.
#[derive(Clone, Debug, Default)]
struct Said {
    priority: i32,
    queue_priority: u16,
    gain: f32,
    files: VecDeque<String>,
}

pub struct Booth {
    table: EventTable,
    library: Library,
    manager: SpeechManager,
    /// Clip id to its takes' files.
    clips: HashMap<u16, Vec<String>>,
    /// Voice (35, 36) to its word; a rider's row name to theirs.
    voices: BTreeMap<u32, u32>,
    pros: BTreeMap<String, u32>,
    rng: Lcg,
    /// When the contest started (the manager's clock).
    since: f64,
    playing: Option<Said>,
    waiting: Option<(Said, f64)>,
    /// The new line stops the one playing.
    cut: bool,
}

fn tuning(v: &Value) -> EventTuning {
    let f = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
    let flag = |k: &str, i: usize| v[k][i].as_u64().unwrap_or(0) != 0;
    EventTuning {
        gap: f("gap"),
        priority: v["priority"].as_i64().unwrap_or(50) as i32,
        interrupt: flag("flags_12", 1),
        interrupt_when_full: flag("flags_12", 2),
        probability: v["probability"].as_f64().unwrap_or(100.0) as f32,
        repeat: f("repeat"),
        timer_40: f("timer_40"),
        timer_44: f("timer_44"),
        not_follow: v["not_follow"].as_array().into_iter().flatten()
            .filter_map(|p| Some((p[0].as_u64()? as u16, p[1].as_f64()? as f32))).collect(),
        ..EventTuning::default()
    }
}

impl Booth {
    /// The index's `announcer` section; None: a pack without one.
    pub fn from_json(v: &Value) -> Option<Self> {
        let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
        let words = |v: &Value| -> BTreeMap<String, u32> { v.as_object().into_iter().flatten().filter_map(|(k, w)| Some((k.clone(), w.as_u64()? as u32))).collect() };
        let events = v["events"].as_array()?.iter().map(|e| Event {
            id: n(e, "id") as u16,
            name: e["name"].as_str().unwrap_or("").to_owned(),
            queue_timeout: n(e, "queue_timeout") as u16,
            priority: n(e, "priority") as u16,
            conditions: n(e, "conditions") as u8,
            flags: n(e, "flags") as u8,
            probability: n(e, "probability") as u8,
            flags2: n(e, "flags2") as u8,
            fields: e["fields"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|f| f as u8).collect(),
            records: e["records"].as_array().into_iter().flatten().map(|r| Record {
                weight_code: n(r, "weight") as u8,
                probability: n(r, "probability") as u8,
                mode: n(r, "mode") as u8,
                locals: n(r, "locals") as u8,
                values: r["values"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|x| x as u32).collect(),
                clips: r["clips"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|id| ClipRef { id: id as u16, lookup: 0, params: 0 }).collect(),
            }).collect(),
        }).collect();
        let mut clips = HashMap::new();
        let mut headers = Vec::new();
        for c in v["clips"].as_array()? {
            let files: Vec<String> = c["takes"].as_array()?.iter().filter_map(|t| t["file"].as_str().map(str::to_owned)).collect();
            headers.push(ClipHeader { id: n(c, "id") as u16, takes: files.len() as u8, history: (n(c, "history") as usize).min(files.len()) as u8, flags: 0 });
            clips.insert(n(c, "id") as u16, files);
        }
        let tuned = v["tuning"].as_object().into_iter().flatten().filter_map(|(k, t)| Some((k.parse().ok()?, tuning(t)))).collect();
        Some(Self {
            table: EventTable { bank: 3, sub_bank: 0, events },
            library: Library::new(headers),
            manager: SpeechManager::new(tuned),
            clips,
            voices: words(&v["voices"]).into_iter().filter_map(|(k, w)| Some((k.parse().ok()?, w))).collect(),
            pros: words(&v["pros"]),
            rng: Lcg(1),
            since: 0.0,
            playing: None,
            waiting: None,
            cut: false,
        })
    }

    /// A contest starts: `now` in seconds since the game started.
    pub fn open(&mut self, now: f64) {
        self.rng = Lcg((now * 1000.0) as u32 | 1);
        self.since = now;
        self.clear();
    }

    pub fn clear(&mut self) {
        (self.playing, self.waiting, self.cut) = (None, None, false);
    }

    /// A line is being said (or its next clip is loading).
    pub fn talking(&self) -> bool {
        self.playing.is_some()
    }

    fn line(&mut self, call: &Call, now: f64) -> Result<(Said, f64), String> {
        let (id, name, timeout, queue_priority) = {
            let e = self.table.events.iter().find(|e| e.name.split('_').next() == Some(call.line.to_string().as_str())).ok_or("no such event")?;
            (e.id, e.name.clone(), e.queue_timeout, e.priority)
        };
        let mut block: Block = [0; BLOCK];
        if let Some((i, value)) = call.word {
            if let Some(w) = block.get_mut(i) {
                *w = value;
            }
        }
        match &call.about {
            About::Nobody => {}
            // The player's own model has no pro word; its lead line goes by word 11 (SPCH3Type_ip_id_Ann = 1).
            About::Player => block[11] = u32::from(LEAD_LINES.iter().any(|l| name.starts_with(l))),
            About::Rider(row) => block[2] = self.pros.get(row).copied().unwrap_or(0),
        }
        let context = Context { character: Some(call.character), character_word: self.voices.get(&call.character).copied().unwrap_or(0), ..Context::default() };
        let inputs = GateInputs { now, timer_a: (now - self.since) as f32, ..GateInputs::default() };
        let line = self.manager.request_announcer(&mut self.library, &self.table, id, &context, &block, &inputs, &mut self.rng).map_err(|e| format!("{e:?}"))?;
        let files = line.picks.iter().filter_map(|p| self.clips.get(&p.clip)?.get(usize::from(p.take)).cloned()).collect();
        let priority = self.manager.tuning.get(&id).map_or(50, |t| t.priority);
        Ok((Said { priority, queue_priority, gain: AnnouncerLevel::default().scale(call.character, false), files }, f64::from(timeout) / TICKS_PER_SECOND))
    }

    /// A tick's lines of a contest's commentator.
    pub fn ask(&mut self, calls: &[Call], now: f64) {
        let history = calls.iter().any(|c| HISTORY_LINES.contains(&c.line));
        for call in calls.iter().filter(|c| ANNOUNCERS.contains(&c.character) && !(history && c.line == START_LINE)) {
            match self.line(call, now) {
                Ok((said, timeout)) => {
                    println!("SPEECH announcer {} {:?}: {}", call.line, call.about, said.files.iter().cloned().collect::<Vec<_>>().join(" + "));
                    let interrupts = self.table.events.iter().find(|e| e.name.split('_').next() == Some(call.line.to_string().as_str()))
                        .and_then(|e| self.manager.tuning.get(&e.id)).is_some_and(|t| t.interrupt || t.interrupt_when_full);
                    if interrupts && self.playing.as_ref().is_some_and(|p| p.priority < said.priority) {
                        (self.playing, self.cut) = (Some(said), true);
                    } else if self.waiting.as_ref().is_none_or(|(w, _)| w.queue_priority <= said.queue_priority) {
                        self.waiting = Some((said, now + timeout));
                    }
                }
                Err(why) => println!("SPEECH announcer {} {:?}: nothing ({why})", call.line, call.about),
            }
        }
    }

    /// The next file to play and its gain; `busy`: a sound of the speech stream still plays or loads.
    pub fn next(&mut self, now: f64, busy: bool) -> Option<(String, f32)> {
        if busy && !std::mem::take(&mut self.cut) {
            return None;
        }
        self.cut = false;
        if self.playing.as_ref().is_none_or(|p| p.files.is_empty()) {
            self.playing = self.waiting.take().filter(|(_, until)| now <= *until).map(|(said, _)| said);
        }
        let p = self.playing.as_mut()?;
        Some((p.files.pop_front()?, p.gain))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(line: u32, about: About) -> Call {
        Call { character: 36, line, about, word: None }
    }

    /// Two commentators' events as the bake writes them: a start of two clips, a lead line per pro and one for the player, a
    /// late lead that interrupts.
    fn booth() -> Booth {
        let record = |values: Value, clips: Value| serde_json::json!({"weight": 57, "probability": 100, "mode": 0, "locals": 0, "values": values, "clips": clips});
        let event = |id: u32, name: &str, fields: Value, flags: u32, records: Value| serde_json::json!({"id": id, "name": name, "queue_timeout": 120, "priority": 500,
            "conditions": 0, "flags": flags, "probability": 100, "flags2": 0, "fields": fields, "records": records});
        let clip = |id: u32, takes: usize| serde_json::json!({"id": id, "voice": 36, "history": 10, "takes": (0..takes).map(|t| serde_json::json!({"file": format!("c{id}_{t}"), "seconds": 1.0})).collect::<Vec<_>>()});
        Booth::from_json(&serde_json::json!({
            "events": [
                event(24576, "403_start", serde_json::json!([1, 2]), 32, serde_json::json!([record(serde_json::json!([2, 1]), serde_json::json!([1, 2]))])),
                event(24580, "411_new_lead", serde_json::json!([1, 2, 3, 4]), 64, serde_json::json!([
                    record(serde_json::json!([2, 8, 0, 0]), serde_json::json!([3])), record(serde_json::json!([2, 0, 0, 1]), serde_json::json!([4]))])),
                event(24626, "413_Leadlate", serde_json::json!([1]), 16, serde_json::json!([record(serde_json::json!([2]), serde_json::json!([5]))])),
                event(24714, "481_start_history", serde_json::json!([1]), 16, serde_json::json!([record(serde_json::json!([2]), serde_json::json!([1, 6]))])),
            ],
            "clips": [clip(1, 1), clip(2, 1), clip(3, 2), clip(4, 1), clip(5, 1), clip(6, 1)],
            "tuning": {"24580": {"priority": 95, "probability": 100.0, "repeat": 15.0, "timer_40": 9.0}, "24626": {"priority": 99, "probability": 100.0, "flags_12": [0, 1, 1, 0]}},
            "voices": {"35": 1, "36": 2}, "pros": {"dway_contests": 8, "cole_contests": 2},
        })).unwrap()
    }

    #[test]
    fn a_line_s_clips_play_in_order() {
        let mut b = booth();
        b.open(100.0);
        b.ask(&[Call { word: Some((7, 1)), ..call(403, About::Nobody) }], 100.0);
        assert_eq!(b.next(100.0, false).unwrap().0, "c1_0");
        assert_eq!(b.next(100.1, true), None, "the first clip plays");
        assert_eq!(b.next(101.0, false).unwrap(), ("c2_0".into(), 1.25));
        assert!(b.talking() && b.next(101.5, true).is_none());
        assert_eq!(b.next(102.0, false), None);
        assert!(!b.talking());
        // Round 2's start has no record here; with the history line only that one is said.
        b.ask(&[Call { word: Some((7, 2)), ..call(403, About::Nobody) }], 103.0);
        assert_eq!(b.next(103.0, false), None);
        b.ask(&[Call { word: Some((7, 1)), ..call(403, About::Nobody) }, call(481, About::Nobody)], 104.0);
        assert_eq!((b.next(104.0, false).unwrap().0, b.next(105.0, false).unwrap().0), ("c1_0".into(), "c6_0".into()));
    }

    #[test]
    fn a_lead_line_names_the_pro_or_the_player_and_keeps_its_time() {
        let mut b = booth();
        b.open(100.0);
        let way = || call(411, About::Rider("dway_contests".into()));
        b.ask(&[way()], 105.0);
        assert_eq!(b.next(105.0, false), None, "not in the contest's first 9 s");
        b.ask(&[way()], 110.0);
        assert!(b.next(110.0, false).unwrap().0.starts_with("c3_"));
        assert_eq!(b.next(112.0, false), None);
        b.ask(&[call(411, About::Player)], 120.0);
        assert_eq!(b.next(120.0, false), None, "15 s between two");
        b.ask(&[call(411, About::Player)], 126.0);
        assert_eq!(b.next(126.0, false).unwrap().0, "c4_0");
        b.ask(&[call(411, About::Rider("cole_contests".into()))], 160.0);
        b.ask(&[call(411, About::Nobody)], 160.0);
        assert_eq!(b.next(160.0, false), None, "a rider without a clip, and nobody: silent");
    }

    #[test]
    fn a_late_lead_interrupts_and_a_waiting_line_expires() {
        let mut b = booth();
        b.open(100.0);
        b.ask(&[call(411, About::Player)], 120.0);
        b.next(120.0, false).unwrap();
        b.ask(&[call(413, About::Player)], 121.0);
        assert_eq!(b.next(121.0, true).unwrap().0, "c5_0", "at once");
        assert_eq!(b.next(121.1, true), None);
        // The start waits 2 s (120 ticks) for the line playing, no longer.
        b.ask(&[Call { word: Some((7, 1)), ..call(403, About::Nobody) }], 122.0);
        assert_eq!(b.next(125.0, false), None);
    }

    /// `SKATE3_CAREER_PACK`: every contest round puts the player back (its first start slot) inside its own boundary, else the
    /// out of bounds warning would come again at once.
    #[test]
    fn every_contest_start_is_inside_its_boundary() {
        use skate_core::triggers::{overlaps, QueryShape};
        let Some(path) = std::env::var_os("SKATE3_CAREER_PACK") else {
            eprintln!("SKATE3_CAREER_PACK not set: skipped");
            return;
        };
        let pack = std::fs::read(path).unwrap();
        let (mut rounds, mut wrong) = (0, Vec::new());
        for (name, at, len) in vita_pack::files::index_of(&pack).unwrap().iter().filter(|e| e.0.contains("career/ch/")) {
            let file = skate_data::career_rows::ChallengeFile::decode(&pack[*at as usize..][..*len as usize]).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let skate_data::career_rows::Row::Contest(c) = &file.row else { continue };
            // A debug only row the disc left unfinished (no title; its third round's volumes are elsewhere in DownTown).
            if file.id == "street_dwtn_04" {
                continue;
            }
            for (i, r) in c.rounds.iter().enumerate() {
                let (Some(b), Some(m)) = (&r.boundary_volume, r.start_slots.first().copied().or(r.start_matrix)) else { continue };
                rounds += 1;
                let [x, y, z, _] = m[3];
                let body = QueryShape::RETAIL.cylinder([x, y, z], [x, y + 1.62, z], [x, y + 0.98, z]).unwrap();
                let shape = skate_sim::challenges::ArmedVolume::from_row(b).shape;
                if !overlaps(&body, &shape) {
                    wrong.push(format!("{} round {} at {x:.1} {y:.1} {z:.1}", file.id, i + 1));
                }
            }
        }
        eprintln!("{rounds} rounds with a boundary and a start");
        assert!(rounds > 20 && wrong.is_empty(), "{wrong:#?}");
    }

    /// The baked index (`SKATE3_SPEECH_PACK` = a speech.pak): every line a contest can ask for finds clips.
    #[test]
    fn the_baked_index_answers_every_contest_line() {
        let Some(path) = std::env::var_os("SKATE3_SPEECH_PACK") else {
            eprintln!("SKATE3_SPEECH_PACK not set: skipped");
            return;
        };
        let pack = std::fs::read(path).unwrap();
        let index = vita_pack::files::index_of(&pack).unwrap();
        let (_, at, len) = index.iter().find(|e| e.0.ends_with("speech/index.json")).unwrap();
        let json: Value = serde_json::from_slice(&pack[*at as usize..][..*len as usize]).unwrap();
        let mut b = Booth::from_json(&json["announcer"]).unwrap();
        assert!(b.pros.len() >= 30, "{}", b.pros.len());
        for (take, missing) in b.clips.values().flatten().map(|f| (f, format!("speech/{f}.ima"))) {
            assert!(index.iter().any(|e| e.0.ends_with(&missing)), "{take}");
        }
        for character in ANNOUNCERS {
            let mut now = 1000.0;
            b.open(now);
            let word = |n: u32| Some((7, 1 << (n - 1)));
            let mut lines: Vec<Call> = [307, 408, 413, 415, 424, 436, 481, 482, 483].iter().map(|l| Call { character, ..call(*l, About::Nobody) }).collect();
            lines.extend((1..=3).flat_map(|n| [Call { character, word: word(n), ..call(403, About::Nobody) }, Call { character, word: word(n), ..call(425, About::Nobody) }]));
            lines.push(Call { character, ..call(411, About::Player) });
            lines.push(Call { character, ..call(411, About::Rider("cole_contests".into())) });
            for c in lines {
                now += 100.0;
                b.ask(std::slice::from_ref(&c), now);
                let first = b.next(now, false);
                assert!(first.is_some(), "{c:?} is silent");
                eprintln!("{} {:?} {:?}: {first:?} + {}", c.character, c.line, c.about, b.playing.as_ref().map_or(0, |p| p.files.len()));
                while b.next(now, false).is_some() {}
            }
        }
    }
}
