//! Phase 5 C3: the career's resident memory, read from a baked `career.pak` the way the Vita reads it (the pack's
//! files, then the binary decoders; no JSON). Data-gated: `CAREER_PAK=<folder with career.pak>`.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counting;
static BYTES: AtomicIsize = AtomicIsize::new(0);
static BLOCKS: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let b = BYTES.fetch_add(layout.size() as isize, Ordering::Relaxed) + layout.size() as isize;
        PEAK.fetch_max(b, Ordering::Relaxed);
        BLOCKS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        BYTES.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        BLOCKS.fetch_sub(1, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

fn measure<T>(label: &str, f: impl FnOnce() -> T) -> (T, isize, isize) {
    let (b0, n0) = (BYTES.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed));
    PEAK.store(b0, Ordering::Relaxed);
    let out = f();
    let (b, n, p) = (BYTES.load(Ordering::Relaxed) - b0, BLOCKS.load(Ordering::Relaxed) - n0, PEAK.load(Ordering::Relaxed) - b0);
    eprintln!("CAREER_RESIDENT {label}: live {:.1} KiB in {n} blocks, peak {:.1} KiB", b as f64 / 1024.0, p as f64 / 1024.0);
    (out, b, n)
}

#[test]
#[ignore = "diagnostic; requires CAREER_PAK=<folder with career.pak>"]
fn career_resident_memory() {
    use skate_data::career_pack::{self, CareerIndex, CareerTables};
    use skate_data::career_rows::ChallengeFile;
    let dir = std::path::PathBuf::from(std::env::var_os("CAREER_PAK").expect("CAREER_PAK"));
    let pack = std::fs::read(dir.join("career.pak")).unwrap();
    let files: std::collections::HashMap<String, std::sync::Arc<[u8]>> = vita_pack::files::from_pack(&pack).unwrap().into_iter().collect();
    drop(pack);
    let file = |p: &str| files.get(p).unwrap_or_else(|| panic!("{p} not in career.pak")).clone();
    let (progression, pb, pn) = measure("progression.bin decoded", || career_pack::decode_progression(&file(career_pack::PROGRESSION)).unwrap());
    let (index, ib, in_) = measure("index.bin decoded", || CareerIndex::decode(&file(career_pack::INDEX)).unwrap());
    let (tables, tb, tn) = measure("tables.bin decoded", || CareerTables::decode(&file(career_pack::TABLES)).unwrap());
    eprintln!("CAREER_RESIDENT total: {:.1} KiB in {} blocks", (pb + ib + tb) as f64 / 1024.0, pn + in_ + tn);
    // C5: what the Vita keeps (graphs, challenge rewards and reward texts encoded), and every packed entry equal to
    // the decoded one.
    let ((loaded, packed), kb, kn) = measure("progression.bin with sections packed", || career_pack::decode_progression_packed(&file(career_pack::PROGRESSION)).unwrap());
    eprintln!("CAREER_RESIDENT total with sections packed: {:.1} KiB in {} blocks (packed {:.1} KiB: {} graphs, {} challenge rewards, {} reward texts)",
        (kb + ib + tb) as f64 / 1024.0, kn + in_ + tn, packed.heap_bytes() as f64 / 1024.0, packed.graphs.len(),
        packed.challenge_rewards.len(), packed.reward_text.len());
    assert_eq!(packed.graphs.len(), progression.graphs.len());
    for (name, g) in &progression.graphs {
        assert_eq!(packed.graphs.decode(name).as_ref(), Some(g), "{name}");
    }
    for (name, c) in &progression.progression.challenge_rewards {
        assert_eq!(packed.challenge_rewards.decode(name).as_ref(), Some(c), "{name}");
    }
    for (name, t) in &progression.reward_text {
        assert_eq!(packed.reward_text.decode(name).as_ref(), Some(t), "{name}");
    }
    assert!(packed.graphs.decode("no_such_graph").is_none() && !packed.graphs.contains("no_such_graph"));
    assert!(loaded.graphs.is_empty() && loaded.reward_text.is_empty() && loaded.progression.challenge_rewards.is_empty());
    assert_eq!((&loaded.progression.actions, &loaded.rewards), (&progression.progression.actions, &progression.rewards));
    let largest = progression.graphs.keys().max_by_key(|k| format!("{:?}", progression.graphs[*k]).len()).unwrap();
    let t = std::time::Instant::now();
    for _ in 0..100 {
        std::hint::black_box(packed.graphs.decode(largest));
    }
    eprintln!("CAREER_RESIDENT largest graph {largest}: decoded in {:.1} us", t.elapsed().as_secs_f64() * 1e4);
    drop((loaded, packed));
    // Every row through the device reader, and the largest of each family decoded.
    let mut largest: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    for e in &index.entries {
        let id = index.str(e.id);
        let bytes = file(&career_pack::row_path(id));
        let row = ChallengeFile::decode(&bytes).unwrap_or_else(|err| panic!("{id}: {err}"));
        assert_eq!(row.id, id);
        let family = format!("{:?}", e.family);
        if largest.get(&family).is_none_or(|l| bytes.len() > l.0) {
            largest.insert(family, (bytes.len(), id.to_owned()));
        }
    }
    for (family, (_, id)) in &largest {
        let bytes = file(&career_pack::row_path(id));
        measure(&format!("largest {family} row ({id}) decoded"), || ChallengeFile::decode(&bytes).unwrap());
    }
    drop((progression, tables));
}
