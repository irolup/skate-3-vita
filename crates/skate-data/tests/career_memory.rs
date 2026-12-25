//! Phase 5 C3: what the career data costs in memory once loaded (live bytes and live blocks, a counting allocator).
//! Data-gated: `SKATE3_ASSET_ROOT=<install>/assets`.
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

/// Live bytes and blocks `f`'s result holds, and the peak while building it.
fn measure<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let (b0, n0) = (BYTES.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed));
    PEAK.store(b0, Ordering::Relaxed);
    let out = f();
    let (b, n, p) = (BYTES.load(Ordering::Relaxed) - b0, BLOCKS.load(Ordering::Relaxed) - n0, PEAK.load(Ordering::Relaxed) - b0);
    eprintln!("CAREER_MEMORY {label}: live {:.1} KiB in {n} blocks, peak {:.1} KiB", b as f64 / 1024.0, p as f64 / 1024.0);
    out
}

#[test]
#[ignore = "diagnostic; requires SKATE3_ASSET_ROOT=<install>/assets"]
fn career_data_memory() {
    let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
    let progression = std::fs::read_to_string(root.join("private/progression.json")).unwrap();
    let loaded = measure("progression parsed (the PR's types)", || skate_data::progression::parse(&progression).unwrap());
    eprintln!("  {} actions, {} groups, {} graphs", loaded.progression.actions.len(), loaded.progression.groups.len(), loaded.graphs.len());
    let (b0, n0) = (BYTES.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed));
    let skate_data::progression::Loaded { progression: p, graphs, .. } = loaded;
    drop(graphs);
    eprintln!("CAREER_MEMORY   of which graphs: {:.1} KiB in {} blocks", (b0 - BYTES.load(Ordering::Relaxed)) as f64 / 1024.0, n0 - BLOCKS.load(Ordering::Relaxed));
    let (b0, n0) = (BYTES.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed));
    let skate_core::career::Progression { actions, groups, challenge_rewards, killable, .. } = p;
    for (name, f) in [("actions", Box::new(move || drop(actions)) as Box<dyn FnOnce()>), ("groups", Box::new(move || drop(groups))),
                      ("challenge_rewards", Box::new(move || drop(challenge_rewards))), ("killable", Box::new(move || drop(killable)))] {
        let (b1, n1) = (BYTES.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed));
        f();
        eprintln!("CAREER_MEMORY   of which {name}: {:.1} KiB in {} blocks", (b1 - BYTES.load(Ordering::Relaxed)) as f64 / 1024.0, n1 - BLOCKS.load(Ordering::Relaxed));
    }
    let _ = (b0, n0);
    let challenges = std::fs::read(root.join("private/challenges.json")).unwrap();
    let doc: serde_json::Value = measure("challenges.json as one serde_json::Value", || serde_json::from_slice(&challenges).unwrap());
    let mut rows: Vec<(String, String, usize)> = Vec::new();
    for family in ["challenges", "tutorials", "own_the_lots", "races", "contests", "follow_the_leaders"] {
        for r in doc[family].as_array().into_iter().flatten() {
            rows.push((family.to_owned(), r["id"].as_str().unwrap_or("").to_owned(), serde_json::to_vec(r).unwrap().len()));
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.2));
    for (family, id, len) in rows.iter().take(6) {
        let text = serde_json::to_vec(doc[family.as_str()].as_array().unwrap().iter().find(|r| r["id"] == id.as_str()).unwrap()).unwrap();
        measure(&format!("one row {family}/{id} ({} KiB of JSON) as a Value", len / 1024), || serde_json::from_slice::<serde_json::Value>(&text).unwrap());
    }
    // The same rows as the Vita holds them (career/ch/<id>.bin decoded).
    let mut packed: Vec<(String, Vec<u8>)> = Vec::new();
    for family in ["challenges", "tutorials", "own_the_lots", "races", "contests", "follow_the_leaders"] {
        for r in doc[family].as_array().into_iter().flatten() {
            let file = skate_data::career_rows::build(family, r).unwrap();
            packed.push((format!("{family}/{}", file.id), file.encode().unwrap()));
        }
    }
    packed.sort_by_key(|p| std::cmp::Reverse(p.1.len()));
    for (id, bytes) in packed.iter().take(6) {
        measure(&format!("one row {id} decoded from its {} KiB pack file", bytes.len() / 1024), || skate_data::career_rows::ChallengeFile::decode(bytes).unwrap());
    }
    let per_family = |f: &str| rows.iter().filter(|r| r.0 == f).map(|r| r.2).max().unwrap_or(0);
    for f in ["challenges", "tutorials", "own_the_lots", "races", "contests", "follow_the_leaders"] {
        eprintln!("  largest {f} row: {} KiB of JSON", per_family(f) / 1024);
    }
}
