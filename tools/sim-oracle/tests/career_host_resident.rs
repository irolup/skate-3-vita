//! Phase 5 C5: the career host's resident memory (what the Vita keeps after `career::load`: the progression with its
//! packed parts, the tables, the career state), and after 60 results. Data-gated: `CAREER_PAK=<folder with career.pak>`.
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

#[test]
#[ignore = "diagnostic; requires CAREER_PAK=<folder with career.pak>"]
fn career_host_resident_memory() {
    use skate_data::career_pack;
    use skate_ui::career_host::{CareerHost, World};
    let dir = std::path::PathBuf::from(std::env::var_os("CAREER_PAK").expect("CAREER_PAK"));
    let pack = std::fs::read(dir.join("career.pak")).unwrap();
    let files: std::collections::HashMap<String, std::sync::Arc<[u8]>> = vita_pack::files::from_pack(&pack).unwrap().into_iter().collect();
    drop(pack);
    let (progression, tables) = (files[career_pack::PROGRESSION].to_vec(), files[career_pack::TABLES].to_vec());
    drop(files);
    let mut unlocks = skate_core::unlocks::UnlockStore::fresh_profile();
    let mut brand = skate_core::team_brand::TeamBrand::default();
    let mut stats = skate_core::career_stats::CareerStats::default();
    let (b0, n0) = (BYTES.load(Ordering::Relaxed), BLOCKS.load(Ordering::Relaxed));
    PEAK.store(b0, Ordering::Relaxed);
    let mut w = World { unlocks: &mut unlocks, brand: &mut brand, stats: &mut stats };
    let mut host = CareerHost::load(&progression, &tables, None, None, "", &mut w).unwrap();
    host.log.clear();
    host.log.shrink_to_fit();
    let report = |label: &str| {
        let (b, n, p) = (BYTES.load(Ordering::Relaxed) - b0, BLOCKS.load(Ordering::Relaxed) - n0, PEAK.load(Ordering::Relaxed) - b0);
        eprintln!("CAREER_HOST_RESIDENT {label}: live {:.1} KiB in {n} blocks, peak {:.1} KiB", b as f64 / 1024.0, p as f64 / 1024.0);
        b
    };
    let loaded = report("after load");
    assert!(loaded < 512 * 1024, "resident over the 0.5 MB budget");
    host.skip_start(&mut w);
    for id in host.rewarded_challenges().into_iter().take(60) {
        host.result(&mut w, &id, skate_core::challenges::Completion::Owned, false);
        host.update(&mut w, true, &mut Default::default());
    }
    host.log.clear();
    host.log.shrink_to_fit();
    let _ = host.take_save(w.brand);
    report("after 60 results and a save");
    drop(host);
}
