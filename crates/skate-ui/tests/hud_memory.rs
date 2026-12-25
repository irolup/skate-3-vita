//! Phase 5 C6 diagnostic: the heap and the GPU textures of each challenge HUD component and of each family's set, as
//! the Vita would hold them (JSON read, movie built, JSON dropped). Data-gated: SKATE_SCORING_HUD_ROOT=<private/hud>.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let live = LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed) + layout.size() as isize;
        PEAK.fetch_max(live, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

use skate_ui::fe::apt_scene::Shapes;
use skate_ui::hud_challenge::{ChallengeHudState, Component, Runtime};

struct Loaded {
    runtime: Runtime,
    shapes: Shapes,
    /// (texture path, bytes) the component draws, fonts included.
    textures: Vec<(String, u64)>,
}

fn load(root: &std::path::Path, component: Component, shared: &mut Option<skate_ui::fe::apt_text::SharedText>) -> Loaded {
    let bytes = std::fs::read(root.join("runtime").join(component.file())).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    drop(bytes);
    // With a shared text the bake leaves the language out of the movie (the front end's table serves).
    if shared.is_some() {
        json.as_object_mut().unwrap().remove("language");
    }
    let shapes: Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
    let runtime = match shared {
        Some(shared) => Runtime::load_shared(component, &json, &[], shared, &Default::default()).unwrap(),
        None => Runtime::load_linked(component, &json, &[], &skate_ui::hud_imports::HudLibraries::default()).unwrap(),
    };
    drop(json);
    let mut textures = std::collections::BTreeMap::new();
    for t in shapes.values().flatten().filter_map(|s| s.texture.as_ref()) {
        textures.insert(t.rgba.clone(), u64::from(t.width) * u64::from(t.height) * 4);
    }
    for font in runtime.bindings.movie.text_assets.fonts.values() {
        textures.insert(font.texture.clone(), u64::from(font.size[0]) * u64::from(font.size[1]) * 4);
    }
    Loaded { runtime, shapes, textures: textures.into_iter().collect() }
}

#[test]
#[ignore = "diagnostic; requires SKATE_SCORING_HUD_ROOT=<install>/assets/private/hud"]
fn challenge_hud_components_live_bytes() {
    let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
    let mut all_textures: std::collections::BTreeMap<String, u64> = Default::default();
    for component in Component::ALL {
        if component == Component::Tutorial {
            continue; // needs the menu libraries (C8)
        }
        let before = LIVE.load(Ordering::Relaxed);
        PEAK.store(before, Ordering::Relaxed);
        let loaded = load(&root, component, &mut None);
        let live = LIVE.load(Ordering::Relaxed) - before;
        let peak = PEAK.load(Ordering::Relaxed) - before;
        let tex: u64 = loaded.textures.iter().map(|t| t.1).sum();
        eprintln!("HUD_MEMORY {component:?}: live {} KiB, peak while loading {} KiB, {} textures {} KiB", live / 1024, peak / 1024, loaded.textures.len(), tex / 1024);
        for (k, v) in &loaded.textures {
            all_textures.insert(k.clone(), *v);
        }
        drop(loaded);
    }
    let families: [(&str, &[Component]); 4] = [
        ("race", &[Component::Timer, Component::Dpo, Component::Countdown, Component::Leaderboard]),
        ("own the spot", &[Component::Timer, Component::Objective, Component::OwnedIt, Component::KilledIt]),
        ("contest", &[Component::Timer, Component::Dpo, Component::Leaderboard, Component::Countdown]),
        ("follow the leader", &[Component::Timer, Component::DistanceMeter]),
    ];
    for (name, set) in families {
        let before = LIVE.load(Ordering::Relaxed);
        PEAK.store(before, Ordering::Relaxed);
        let loaded: Vec<Loaded> = set.iter().map(|c| load(&root, *c, &mut None)).collect();
        let live = LIVE.load(Ordering::Relaxed) - before;
        let peak = PEAK.load(Ordering::Relaxed) - before;
        let mut textures: std::collections::BTreeMap<&str, u64> = Default::default();
        for l in &loaded {
            for (k, v) in &l.textures {
                textures.insert(k, *v);
            }
        }
        eprintln!("HUD_MEMORY family {name} ({} movies): live {} KiB, peak {} KiB, {} distinct textures {} KiB", set.len(), live / 1024,
            peak / 1024, textures.len(), textures.values().sum::<u64>() / 1024);
        drop(loaded);
    }
    // The same families with one shared text per family (the language table once).
    for (name, set) in families {
        let first: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("runtime").join(set[0].file())).unwrap()).unwrap();
        let language = std::sync::Arc::new(serde_json::from_value::<std::collections::BTreeMap<String, String>>(first["language"].clone()).unwrap());
        drop(first);
        // The language table is the front end's (resident anyway): not counted here.
        let before = LIVE.load(Ordering::Relaxed);
        PEAK.store(before, Ordering::Relaxed);
        let mut shared = Some(skate_ui::fe::apt_text::SharedText::with_language(language));
        let loaded: Vec<Loaded> = set.iter().map(|c| load(&root, *c, &mut shared)).collect();
        let live = LIVE.load(Ordering::Relaxed) - before;
        let peak = PEAK.load(Ordering::Relaxed) - before;
        eprintln!("HUD_MEMORY SHARED family {name} ({} movies): live {} KiB, peak {} KiB", set.len(), live / 1024, peak / 1024);
        drop((loaded, shared));
    }
    eprintln!("HUD_MEMORY all component textures: {} distinct, {} KiB", all_textures.len(), all_textures.values().sum::<u64>() / 1024);
    let _ = ChallengeHudState::default();
}

fn fnv(draws: &[skate_ui::fe::apt_scene::Draw]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |bytes: &[u8]| {
        for b in bytes {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for d in draws {
        mix(d.texture.as_bytes());
        for v in d.multiply.iter().chain(&d.add) {
            mix(&v.to_bits().to_le_bytes());
        }
        for v in &d.vertices {
            for x in v.position.iter().chain(&v.uv) {
                mix(&x.to_bits().to_le_bytes());
            }
        }
    }
    h
}

/// Each component's draw hash after its intro with the demo state (the same on every run and machine: pin it when a
/// movie or the VM changes on purpose), and the frame cost of the race set with the leaderboard up (sync, 60 frames of
/// timelines, draws; the Vita runs this code about 15 times slower).
#[test]
#[ignore = "diagnostic; requires SKATE_SCORING_HUD_ROOT=<install>/assets/private/hud"]
fn challenge_hud_draw_hashes_and_frame_cost() {
    let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
    let first: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("runtime/hudtimer.json")).unwrap()).unwrap();
    let language = std::sync::Arc::new(serde_json::from_value::<std::collections::BTreeMap<String, String>>(first["language"].clone()).unwrap());
    let mut shared = Some(skate_ui::fe::apt_text::SharedText::with_language(language));
    let mut loaded = Vec::new();
    for component in Component::ALL.into_iter().filter(|c| *c != Component::Tutorial) {
        loaded.push(load(&root, component, &mut shared));
    }
    let components: Vec<Component> = loaded.iter().map(|l| l.runtime.component).collect();
    let state = ChallengeHudState::demo(&components);
    for l in &mut loaded {
        l.runtime.sync(&state).unwrap();
        for _ in 0..60 {
            l.runtime.update().unwrap();
        }
        let draws = skate_ui::fe::apt_scene::draw(&l.runtime.bindings.movie, &l.runtime.vm, &l.shapes).unwrap();
        eprintln!("HUD_DRAW_HASH {:?} {:016x} ({} draws)", l.runtime.component, fnv(&draws), draws.len());
    }
    // The race set, leaderboard shown: the per-frame work.
    let race: Vec<&mut Loaded> = loaded.iter_mut().filter(|l| skate_ui::hud_challenge::Family::Race.components().contains(&l.runtime.component)).collect();
    let mut race = race;
    let started = std::time::Instant::now();
    let frames = 300;
    let mut draws_total = 0;
    for _ in 0..frames {
        for l in race.iter_mut() {
            l.runtime.update().unwrap();
            draws_total += skate_ui::fe::apt_scene::draw(&l.runtime.bindings.movie, &l.runtime.vm, &l.shapes).unwrap().len();
        }
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
    eprintln!("HUD_FRAME race set (timer, dpo, countdown, leaderboard): {ms:.3} ms a frame on the PC, {} draws a frame, about {:.1} ms on the Vita", draws_total / frames as usize, ms * 15.0);
    // A change of what the leaderboard reads (a new standing) per second: sync cost.
    let mut state = state;
    let started = std::time::Instant::now();
    for i in 0..100 {
        state.leaderboard.rows[1].score_text = format!("0:1{}.50", i % 10);
        state.timer_text = format!("1:2{}.45", i % 10);
        for l in race.iter_mut() {
            l.runtime.sync(&state).unwrap();
        }
    }
    eprintln!("HUD_FRAME sync with a leaderboard and timer change: {:.3} ms", started.elapsed().as_secs_f64() * 10.0);
}

/// What the Vita's loader takes and leaves (`challenge_hud::load`: the front end's language table, the libraries of the
/// movies that import some), component by component and for a Follow the Leader's seven movies. The peak is the burst that
/// ran the console's heap out in University.
#[test]
#[ignore = "diagnostic; requires SKATE_SCORING_HUD_ROOT=<install>/assets/private/hud and SKATE3_MENU_MOVIES"]
fn challenge_hud_as_the_vita_loads_it() {
    let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
    let menus = std::path::PathBuf::from(std::env::var_os("SKATE3_MENU_MOVIES").unwrap());
    let first: serde_json::Value = serde_json::from_slice(&std::fs::read(menus.join("shared.json")).unwrap()).unwrap();
    let language = std::sync::Arc::new(serde_json::from_value::<std::collections::BTreeMap<String, String>>(first["language"].clone()).unwrap());
    drop(first);
    let mut shared = skate_ui::fe::apt_text::SharedText::with_language(language);
    for component in Component::ALL {
        // The pack's copies have no language table (the bake leaves it out).
        let mut bytes = std::fs::read(root.join("runtime").join(component.file())).unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        json.as_object_mut().unwrap().remove("language");
        bytes = serde_json::to_vec(&json).unwrap();
        let size = bytes.len();
        let menu = |p: &str| std::fs::read(menus.join(p)).map_err(|e| e.to_string());
        // The whole tree at once, the way upstream loads it: the same drawing after the intro.
        let expected = {
            let libraries = skate_ui::hud_imports::HudLibraries::load_with(&menu, &[&json]);
            let mut runtime = Runtime::load_shared(component, &json, &[], &mut shared, &libraries).unwrap();
            let mut shapes: Shapes = serde_json::from_value(json["shapes"].take()).unwrap();
            shapes.extend(libraries.imported_shapes(&runtime.bindings.movie));
            drawn(&mut runtime, &shapes)
        };
        drop(json);
        // The file itself counts: it is read by the loader.
        let before = LIVE.load(Ordering::Relaxed) - bytes.capacity() as isize;
        PEAK.store(before, Ordering::Relaxed);
        let loaded = skate_ui::hud_challenge::load_component(component, bytes, &mut shared, &menu).unwrap();
        let (live, peak) = (LIVE.load(Ordering::Relaxed) - before, PEAK.load(Ordering::Relaxed) - before);
        eprintln!("HUD_VITA {component:?}: file {} KiB, live {} KiB, peak {} KiB", size / 1024, live / 1024, peak / 1024);
        // On the PC (64-bit) the tree of the same files took up to 17 MB.
        assert!(peak < 6 << 20, "{component:?}: {} KiB", peak / 1024);
        let (mut runtime, shapes) = loaded;
        assert_eq!(drawn(&mut runtime, &shapes), expected, "{component:?}");
    }
}

fn drawn(runtime: &mut Runtime, shapes: &Shapes) -> u64 {
    runtime.sync(&ChallengeHudState::demo(&[runtime.component])).unwrap();
    for _ in 0..60 {
        runtime.update().unwrap();
    }
    fnv(&skate_ui::fe::apt_scene::draw(&runtime.bindings.movie, &runtime.vm, shapes).unwrap())
}
