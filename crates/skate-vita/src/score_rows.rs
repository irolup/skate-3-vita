//! The score challenges of Own The Lot (activity type 0 with a target) played on their real rows
//! (`SKATE3_CAREER_PACK`): the player stands in the volume from the start and the target must be reached by tricking there.
use skate_data::career_rows::{ChallengeFile, Row};
use skate_sim::challenges::{ftl::{FtlLike, FtlOut}, otl::OtlHost, presenter::Presenter, race::RaceInputs, Banked, ChallengeFacts, VolumeEvent};

struct Play {
    host: OtlHost,
    presenter: Presenter,
    log: Vec<String>,
    tick: u64,
}

impl Play {
    fn step(&mut self, mut facts: ChallengeFacts) {
        self.tick += 1;
        facts.tick = self.tick;
        let mut out = FtlOut::default();
        self.host.step(&facts, &RaceInputs::default(), &mut self.presenter, &mut out);
        self.log.append(&mut out.log);
    }

    /// One line: opened, ground for a moment with every trick of the groups done, banked for `score`.
    fn line(&mut self, keys: &[u64], score: i32) {
        self.step(ChallengeFacts { in_sequence: true, state_id: 100, ..Default::default() });
        self.step(ChallengeFacts { in_sequence: true, state_id: 400, ..Default::default() });
        for key in keys {
            self.step(ChallengeFacts { in_sequence: true, state_id: 100, done: vec![*key], ..Default::default() });
        }
        self.step(ChallengeFacts { state_id: 100, banked: vec![Banked { score, wiped_out: false, tricks: Default::default(), flipped: false }], ..Default::default() });
        self.step(ChallengeFacts { state_id: 100, ..Default::default() });
    }

    fn scored(&self) -> usize {
        self.log.iter().filter(|l| l.contains(" accumulated ")).count()
    }
}

#[test]
fn every_score_challenge_counts_the_lines_done_inside_its_volume() {
    let Some(path) = std::env::var_os("SKATE3_CAREER_PACK") else {
        eprintln!("SKATE3_CAREER_PACK not set: skipped");
        return;
    };
    let pack = std::fs::read(path).unwrap();
    let index = vita_pack::files::index_of(&pack).unwrap();
    let groups = index.iter().find(|e| e.0 == skate_data::career_pack::TRICK_GROUPS).expect("the trick groups");
    let groups = skate_data::career_pack::decode_trick_groups(&pack[groups.1 as usize..][..groups.2 as usize]).unwrap();
    // One trick of every group: enough for the rows that ask for a kind of trick.
    let keys: Vec<u64> = groups.values().filter_map(|g| g.iter().next().copied()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let (mut played, mut wrong) = (0, Vec::new());
    for (name, at, len) in index.iter().filter(|e| e.0.contains("career/ch/")) {
        let file = ChallengeFile::decode(&pack[*at as usize..][..*len as usize]).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let Row::Film(f) = &file.row else { continue };
        let Some(target) = f.target_score.filter(|_| f.activity_type == Some(0)) else { continue };
        let host = OtlHost::new(&file, Vec::new(), groups.clone().into(), f.base.start.matrix, None, true).unwrap();
        let ids: Vec<u64> = host.volumes().iter().map(|v| v.id).collect();
        let go = |entered| ChallengeFacts { volumes: ids.iter().map(|&volume| VolumeEvent { volume, entered }).collect(), ..Default::default() };
        let mut p = Play { host, presenter: Presenter::default(), log: Vec::new(), tick: 0 };
        // Put in the volumes by the start's teleport, then the count.
        p.step(ChallengeFacts::default());
        p.step(go(true));
        for _ in 0..1200 {
            if p.log.iter().any(|l| l.contains(" run: ")) {
                break;
            }
            p.step(ChallengeFacts::default());
        }
        played += 1;
        // Two lines never leaving, then one after riding out: the last must not count.
        p.line(&keys, 1);
        p.line(&keys, 1);
        let inside = p.scored();
        p.step(go(false));
        p.line(&keys, 1);
        let outside = p.scored() - inside;
        p.step(go(true));
        p.line(&keys, target);
        let won = p.log.iter().any(|l| l.contains(" finished with "));
        if (inside, outside, won) != (2, 0, true) {
            wrong.push(format!("{}: {inside} of 2 lines inside, {outside} outside, target reached {won}: {:?}", file.id, p.log));
        }
    }
    eprintln!("{played} score challenges played");
    assert!(played >= 18 && wrong.is_empty(), "{played} played\n{}", wrong.join("\n"));
}
