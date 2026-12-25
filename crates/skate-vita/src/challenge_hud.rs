//! The challenge HUD components on the Vita (Phase 5 C6): the movies a challenge shows (timer, objectives, DPO, the
//! banners, the countdown, the leaderboard, the distance meter), loaded when the challenge asks for them and dropped when
//! it ends, never all at once. Each movie costs about 0.4 to 0.7 MB (the text tables are the front end's, shared: a
//! component on its own copy of the 13,607-string language table cost 2.3 to 3.8 MB), and its textures sit on the GPU only
//! while it is loaded.
//!
//! The simulation side (a challenge host, `dev-start`) writes [`Feed`] in `lab::Shared`: which components, and the
//! [`ChallengeHudState`] they read, with a generation that moves on every change so the main thread copies the state only
//! then. Loading runs on a thread (one movie at a time: parsing one is a 6 to 10 MB burst); the textures upload two a frame,
//! read from the pack when their turn comes.
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Instant;

use skate_ui::fe::apt_scene::{self, Shapes};
use skate_ui::fe::apt_text::SharedText;
use skate_ui::hud_challenge::{load_component, ChallengeHudState, Component, Runtime};
use vita_render::apt::Apt;

use crate::packs::ROOT;

const HUD: &str = "private/hud";
/// The menu movie set: the libraries a component imports (hudtutorial: gesture_item, button_item2) and their textures,
/// which its `HudLibraries` name relative to the HUD folder.
const MENU_SET: &str = "private/menu-movies";
const UPLOADS_PER_FRAME: usize = 2;

/// What the simulation side asks for: the components to have loaded, and what they show.
#[derive(Default)]
pub struct Feed {
    pub components: Vec<Component>,
    pub state: ChallengeHudState,
    /// Moves on every change of `components` or `state`.
    pub generation: u64,
}

impl Feed {
    /// The components to load (empty: none) and what they show.
    #[cfg_attr(not(feature = "dev-start"), allow(dead_code))] // dev-start now, the challenge hosts from C7
    pub fn set(&mut self, components: Vec<Component>, state: ChallengeHudState) {
        self.components = components;
        self.state = state;
        self.generation += 1;
    }

    /// A change of what the loaded components show.
    #[cfg_attr(not(feature = "dev-start"), allow(dead_code))] // dev-start now, the challenge hosts from C7
    pub fn publish(&mut self, change: impl FnOnce(&mut ChallengeHudState)) {
        change(&mut self.state);
        self.generation += 1;
    }
}

struct Slot {
    component: Component,
    runtime: Runtime,
    shapes: Shapes,
    /// Frames since the component was last shown (it keeps updating through its intro and outro); a component idle for
    /// `IDLE_FRAMES` is neither updated nor drawn until it is shown again (a hidden race countdown cost a frame's share).
    idle: u32,
    active: bool,
    /// Frames since the movie's state last changed (a sync, shown or hidden); settled after `SETTLE_FRAMES`: its intro or
    /// outro is over and nothing moves, so it is neither updated nor rebuilt, and its last draws are submitted again.
    quiet: u32,
    cached: Vec<skate_ui::fe::apt_scene::Draw>,
    was_shown: bool,
    /// This period's update and draw ms: sum, worst.
    acc: [f32; 4],
}

/// Hidden for this long (2 s at 60 Hz) a component is skipped.
const IDLE_FRAMES: u32 = 120;
/// A movie whose state has not changed for this long is settled (3 s at 60 Hz: the longest intro / outro).
const SETTLE_FRAMES: u32 = 180;
/// The leaderboard's rows change text at 1 Hz in a race and animate only briefly: it settles after a third of a second.
const LEADERBOARD_SETTLE_FRAMES: u32 = 20;

fn settle_frames(component: Component) -> u32 {
    if component == Component::Leaderboard { LEADERBOARD_SETTLE_FRAMES } else { SETTLE_FRAMES }
}

struct Loaded {
    slots: Vec<Slot>,
    /// The textures the slots draw (path in the HUD folder, size), fonts included.
    textures: Vec<(String, [u32; 2])>,
}

#[derive(Default)]
pub struct ChallengeHud {
    /// The components being loaded, and the loader's answer.
    loading: Option<(Vec<Component>, Receiver<Result<Loaded, String>>)>,
    slots: Vec<Slot>,
    /// Textures still to upload, and the ones this set put on the GPU (taken off when it unloads; a texture already
    /// there, the trick display's fonts, is left alone).
    pending: Vec<(String, [u32; 2])>,
    uploaded: Vec<String>,
    /// The `Feed::generation` the slots have seen.
    seen: u64,
    /// The components asked for last (a change unloads and loads).
    wanted: Vec<Component>,
    failed: Option<String>,
    /// `Audio.PlaySound` names the movies asked for (FE sounds are not played on the Vita yet; the menus' are not either).
    pub sounds: Vec<String>,
    /// Phase 5 C9: milliseconds per frame spent syncing, updating and drawing the movies (summed over `STATS_FRAMES`),
    /// printed as `CHALLENGE_HUD_COST` with the worst frame of each.
    stats: Stats,
}

const STATS_FRAMES: u32 = 180;

#[derive(Default)]
struct Stats {
    frames: u32,
    sync: [f32; 2],
    update: [f32; 2],
    draw: [f32; 2],
    syncs: u32,
}

impl Stats {
    fn add(slot: &mut [f32; 2], ms: f32) {
        slot[0] += ms;
        slot[1] = slot[1].max(ms);
    }
}

/// Where a component's file is: in the HUD folder, or in the menu set for an imported texture.
fn file(path: &str) -> std::path::PathBuf {
    match path.strip_prefix("../menu-movies/") {
        Some(rest) => Path::new(ROOT).join(MENU_SET).join(rest),
        None => Path::new(ROOT).join(HUD).join(path),
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    skate_data::vfs::read(&file(path)).map_err(|e| format!("{path}: {e}"))
}

/// The visible `prompt/` quads of a movie's draws (the renderer has no texture of that name and skips them).
fn collect_prompts(draws: &[apt_scene::Draw], out: &mut Vec<(String, [f32; 4])>) {
    for d in draws.iter().filter(|d| d.multiply[3] > 0.0) {
        let Some(name) = d.texture.strip_prefix("prompt/") else { continue };
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for v in &d.vertices {
            for i in 0..2 {
                lo[i] = lo[i].min(v.position[i]);
                hi[i] = hi[i].max(v.position[i]);
            }
        }
        // A slot off the stage (a panel sliding in) gets no icon.
        if lo[0] <= hi[0] && hi[0] >= 0.0 && lo[0] <= 1280.0 && hi[1] >= 0.0 && lo[1] <= 720.0 {
            out.push((name.to_owned(), [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[0] - lo[0], hi[1] - lo[1]]));
        }
    }
}

/// The set's movies, built one at a time with the shared text (the front end's language table).
fn load(components: Vec<Component>, language: Arc<BTreeMap<String, String>>) -> Result<Loaded, String> {
    let started = Instant::now();
    let mut shared = SharedText::with_language(language);
    let mut slots = Vec::new();
    let mut textures: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    for component in components {
        let bytes = read(&format!("runtime/{}", component.file()))?;
        let (runtime, shapes) = load_component(component, bytes, &mut shared, &|p: &str| read(&format!("../menu-movies/{p}")))?;
        for t in shapes.values().flatten().filter_map(|s| s.texture.as_ref()) {
            textures.insert(t.rgba.clone(), [t.width, t.height]);
        }
        for font in runtime.bindings.movie.text_assets.fonts.values() {
            textures.insert(font.texture.clone(), font.size);
        }
        slots.push(Slot { component, runtime, shapes, idle: 0, active: true, quiet: 0, cached: Vec::new(), was_shown: false, acc: [0.0; 4] });
    }
    println!("CHALLENGE_HUD loaded {} movies in {:.0} ms, {} textures", slots.len(), started.elapsed().as_secs_f32() * 1000.0, textures.len());
    Ok(Loaded { slots, textures: textures.into_iter().collect() })
}

impl ChallengeHud {
    /// Components loaded or loading (the HUD wants the stage's heap and the loader's core).
    #[allow(dead_code)] // the challenge hosts (C7 on)
    pub fn active(&self) -> bool {
        !self.slots.is_empty() || self.loading.is_some()
    }

    /// Everything asked for is loaded and its textures are on the GPU.
    #[allow(dead_code)] // the challenge hosts (C7 on)
    pub fn ready(&self) -> bool {
        self.loading.is_none() && self.pending.is_empty() && self.slots.len() == self.wanted.len()
    }

    #[allow(dead_code)] // the challenge hosts (C7 on)
    pub fn failure(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// The components loaded now.
    #[allow(dead_code)] // the challenge hosts (C7 on)
    pub fn loaded(&self) -> Vec<Component> {
        self.slots.iter().map(|s| s.component).collect()
    }

    /// Drops the movies and takes this set's textures off the GPU.
    fn unload(&mut self, apt: &mut Apt) {
        self.slots.clear();
        self.pending.clear();
        for key in self.uploaded.drain(..) {
            apt.remove_texture(&key);
        }
        self.seen = 0;
    }

    /// Once per frame: loads or drops what `feed` asks for, uploads textures, syncs the movies to the state, and (`play`)
    /// advances their timelines. `language` is the front end's table (None until it is loaded: nothing starts before).
    pub fn frame(&mut self, apt: &mut Apt, feed: &Feed, language: Option<Arc<BTreeMap<String, String>>>, play: bool) {
        if self.failed.is_some() {
            return;
        }
        if feed.components != self.wanted {
            self.unload(apt);
            self.loading = None;
            self.wanted = feed.components.clone();
            if let (false, Some(language)) = (self.wanted.is_empty(), language) {
                let (tx, rx) = std::sync::mpsc::channel();
                let components = self.wanted.clone();
                let for_thread = components.clone();
                let spawned = std::thread::Builder::new()
                    .name("chal-hud".into())
                    .stack_size(crate::LOADER_STACK)
                    .spawn(move || {
                        crate::alloc::tag_thread("load");
                        let _ = vita_platform::vita::pin_current_thread(2);
                        // Loaders yield to the window builder (150) and the render thread (140).
                        vita_platform::vita::set_current_thread_priority(175);
                        let _ = tx.send(load(for_thread, language));
                    });
                // No memory for its stack: asked again next frame.
                match spawned {
                    Ok(_) => self.loading = Some((components, rx)),
                    Err(e) => {
                        println!("CHALLENGE_HUD loader not started: {e}");
                        self.wanted.clear();
                    }
                }
            } else if !self.wanted.is_empty() {
                // The front end is not up: ask again next frame.
                self.wanted.clear();
            }
        }
        if let Some((_, rx)) = &self.loading {
            match rx.try_recv() {
                Ok(Ok(loaded)) => {
                    self.slots = loaded.slots;
                    self.pending = loaded.textures;
                    self.loading = None;
                    self.seen = 0;
                }
                Ok(Err(e)) => {
                    println!("CHALLENGE_HUD stopped: {e}");
                    self.failed = Some(e);
                    self.loading = None;
                    return;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.failed = Some("the challenge HUD loader stopped".into());
                    self.loading = None;
                    return;
                }
            }
        }
        for _ in 0..UPLOADS_PER_FRAME {
            let Some((key, [w, h])) = self.pending.pop() else { break };
            if apt.has_texture(&key) {
                continue;
            }
            let mut bytes = crate::alloc::SCRATCH.lock().unwrap();
            match skate_data::vfs::read_into(&file(&key), &mut bytes) {
                Ok(()) if bytes.len() == w as usize * h as usize * 4 => {
                    apt.add_texture(&key, w, h, &bytes);
                    self.uploaded.push(key);
                }
                Ok(()) => println!("CHALLENGE_HUD texture {key}: {} bytes, the movie says {w} x {h}", bytes.len()),
                Err(e) => println!("CHALLENGE_HUD texture {key}: {e}"),
            }
        }
        if self.slots.is_empty() || !self.pending.is_empty() {
            return;
        }
        let changed = feed.generation != self.seen;
        self.seen = feed.generation;
        let mut result = Ok(());
        for slot in &mut self.slots {
            if changed {
                let t = Instant::now();
                result = result.and_then(|()| slot.runtime.sync(&feed.state).map_err(|e| format!("{:?}: {e}", slot.component)));
                Stats::add(&mut self.stats.sync, t.elapsed().as_secs_f32() * 1000.0);
                self.stats.syncs += 1;
            }
            // The tutorial callout shows and hides by the states it is sent, not by the HUD's shown list.
            let shown = feed.state.is_shown(slot.component) || (slot.component == Component::Tutorial && slot.runtime.shown());
            slot.idle = if shown { 0 } else { slot.idle.saturating_add(1) };
            slot.active = slot.idle < IDLE_FRAMES;
            if changed || shown != slot.was_shown {
                slot.quiet = 0;
                slot.cached.clear();
            } else {
                slot.quiet = slot.quiet.saturating_add(1);
            }
            slot.was_shown = shown;
            if play && slot.active && slot.quiet < settle_frames(slot.component) {
                let t = Instant::now();
                result = result.and_then(|()| slot.runtime.update().map_err(|e| format!("{:?}: {e}", slot.component)));
                let ms = t.elapsed().as_secs_f32() * 1000.0;
                Stats::add(&mut self.stats.update, ms);
                slot.acc[0] += ms;
                slot.acc[1] = slot.acc[1].max(ms);
            }
            self.sounds.append(&mut slot.runtime.bindings.sounds);
        }
        if let Err(e) = result {
            println!("CHALLENGE_HUD stopped: {e}");
            self.failed = Some(e);
        }
        self.stats.frames += 1;
        if self.stats.frames >= STATS_FRAMES {
            let (st, n) = (&self.stats, self.stats.frames as f32);
            println!("CHALLENGE_HUD_COST {} movies over {} frames: sync {:.2} ms avg (worst {:.2}, {} syncs), update {:.2} avg (worst {:.2}), draw {:.2} avg (worst {:.2})",
                self.slots.len(), st.frames, st.sync[0] / n, st.sync[1], st.syncs, st.update[0] / n, st.update[1], st.draw[0] / n, st.draw[1]);
            let per: Vec<String> = self.slots.iter_mut().map(|s| {
                let text = format!("{:?}{} u {:.2}/{:.1} d {:.2}/{:.1}", s.component, if s.active { "" } else { " (skipped)" }, s.acc[0] / n, s.acc[1], s.acc[2] / n, s.acc[3]);
                s.acc = [0.0; 4];
                text
            }).collect();
            println!("CHALLENGE_HUD_COST_EACH {}", per.join("; "));
            self.stats = Stats::default();
        }
    }

    /// Draws the loaded movies, in the components' draw order. `prompts` receives the button slots they leave to the
    /// host (`prompt/<retail button>`, the hints' inline buttons): the retail name and the slot in the 1280 x 720
    /// stage, centre and size.
    pub fn draw(&mut self, apt: &mut Apt, prompts: &mut Vec<(String, [f32; 4])>) {
        if self.failed.is_some() || !self.pending.is_empty() {
            return;
        }
        let started = Instant::now();
        let mut order: Vec<usize> = (0..self.slots.len()).collect();
        order.sort_by_key(|&i| Component::ALL.iter().position(|c| *c == self.slots[i].component));
        for i in order {
            if !self.slots[i].active {
                continue;
            }
            let t = Instant::now();
            // A settled movie submits what it drew last (its draws are cached on the frame before it settles).
            if self.slots[i].quiet >= settle_frames(self.slots[i].component) && !self.slots[i].cached.is_empty() {
                apt.draw(&self.slots[i].cached);
                collect_prompts(&self.slots[i].cached, prompts);
                let ms = t.elapsed().as_secs_f32() * 1000.0;
                let slot = &mut self.slots[i];
                slot.acc[2] += ms;
                slot.acc[3] = slot.acc[3].max(ms);
                continue;
            }
            let slot = &self.slots[i];
            match apt_scene::draw(&slot.runtime.bindings.movie, &slot.runtime.vm, &slot.shapes) {
                Ok(draws) => {
                    apt.draw(&draws);
                    collect_prompts(&draws, prompts);
                    if self.slots[i].quiet + 1 == settle_frames(self.slots[i].component) {
                        self.slots[i].cached = draws.clone();
                    }
                    let ms = t.elapsed().as_secs_f32() * 1000.0;
                    let slot = &mut self.slots[i];
                    slot.acc[2] += ms;
                    slot.acc[3] = slot.acc[3].max(ms);
                }
                Err(e) => {
                    println!("CHALLENGE_HUD {:?} geometry: {e}", slot.component);
                    self.failed = Some(e);
                    return;
                }
            }
        }
        Stats::add(&mut self.stats.draw, started.elapsed().as_secs_f32() * 1000.0);
    }

    /// Takes the movies and textures away at once (a world change, quit).
    #[allow(dead_code)] // the challenge hosts (C7 on)
    pub fn clear(&mut self, apt: &mut Apt) {
        self.unload(apt);
        self.loading = None;
        self.wanted.clear();
        self.failed = None;
    }
}
