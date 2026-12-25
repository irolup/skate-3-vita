//! Presentation speech on the Vita (Phase 5 C8): the tutorials' NIS lines from the optional `speech.pak`
//! (`vita-bake speech`: 24 kHz mono IMA ADPCM, low quality on purpose). One line plays at a time, as retail's single speech
//! stream does (the presenter drops a request while one plays). A line is read from the card and decoded to PCM16 on a
//! small thread when it starts (about 0.5 MB for 10 s, freed when it ends); the audio thread mixes it into the output at
//! the game's volume, doubling the rate with a linear step. Without the pack the tutorials run silent.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::packs::ROOT;

pub const PACK: &str = "ux0:data/SKATEVITA/speech.pak";
const DIR: &str = "private/audio/speech";

/// A line kept as ADPCM and decoded a block of 64 samples at a time as it plays (a scene's 30 s would be 1.4 MB of PCM,
/// a block the heap may not have).
struct Line {
    adpcm: skate_audio::adpcm::Adpcm,
    rate: u32,
    /// Position in source samples, with the fraction in 1/65536.
    at: u64,
    gain: f32,
    block: usize,
    buf: [i16; skate_audio::adpcm::BLOCK_FRAMES],
}

impl Line {
    fn sample(&mut self, i: usize) -> Option<i16> {
        use skate_audio::adpcm::{BLOCK_BYTES, BLOCK_FRAMES};
        if i >= self.adpcm.frames {
            return None;
        }
        let b = i / BLOCK_FRAMES;
        if b != self.block {
            let bytes = self.adpcm.blocks().get(b * BLOCK_BYTES..(b + 1) * BLOCK_BYTES)?;
            skate_audio::adpcm::decode_block_pcm16(bytes, &mut self.buf);
            self.block = b;
        }
        Some(self.buf[i % BLOCK_FRAMES])
    }
}

/// A scene's own audio plays (a cutscene's dialogue and music): the game's music and ambience are turned down meanwhile.
static SCENE_AUDIO: AtomicBool = AtomicBool::new(false);
/// The scene's audio is a win outro's: every other sound stops meanwhile.
static SCENE_ALONE: AtomicBool = AtomicBool::new(false);

pub fn scene_audio() -> bool {
    SCENE_AUDIO.load(Ordering::Relaxed)
}

pub fn scene_alone() -> bool {
    scene_audio() && SCENE_ALONE.load(Ordering::Relaxed)
}

static PLAYING: Mutex<Option<Line>> = Mutex::new(None);
/// A take is read from the card and plays next.
static LOADING: AtomicBool = AtomicBool::new(false);
/// The contests' commentator (None: a pack without one).
static BOOTH: Mutex<Option<crate::commentary::Booth>> = Mutex::new(None);
/// The commentator's line plays: the game's other sounds are turned down (retail: Announcer.in0 ducks the mix).
static COMMENTARY: AtomicBool = AtomicBool::new(false);

pub fn commentary() -> bool {
    COMMENTARY.load(Ordering::Relaxed)
}

/// Seconds since the game started (the speech manager's clock).
fn now() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

/// A contest starts: the commentator's timers begin.
pub fn open_booth() {
    if let Some(b) = BOOTH.lock().unwrap().as_mut() {
        b.open(now());
    }
}

/// Lines of a contest: the commentator's through its rules, a pro host's in their own voice.
pub fn announce(calls: &[skate_sim::challenges::contest_speech::Call]) {
    if let Some(b) = BOOTH.lock().unwrap().as_mut() {
        b.ask(calls, now());
    }
    for c in calls.iter().filter(|c| !skate_sim::challenges::contest_speech::ANNOUNCERS.contains(&c.character)) {
        play_voice(c.character, c.line);
    }
}

/// Once a tick: the commentator's next clip when the last one ended.
pub fn update() {
    let Ok(mut booth) = BOOTH.try_lock() else { return };
    let Some(b) = booth.as_mut() else { return };
    let busy = LOADING.load(Ordering::Relaxed) || PLAYING.try_lock().map_or(true, |p| p.is_some());
    if let Some((file, gain)) = b.next(now(), busy).filter(|_| !scene_audio()) {
        start(format!("{DIR}/{file}.ima"), false, gain);
    }
    COMMENTARY.store(b.talking(), Ordering::Relaxed);
}

static MOUNTED: AtomicBool = AtomicBool::new(false);
static TRIED: AtomicBool = AtomicBool::new(false);

/// Mounts the pack once; the index (speakers, takes with their seconds) for the presenter, None without the pack.
pub fn index() -> Option<(Vec<String>, std::collections::BTreeMap<(u32, u32), Vec<skate_sim::challenges::presenter::Take>>)> {
    if !TRIED.swap(true, Ordering::Relaxed) {
        match crate::packs::mount_on_card(PACK, ROOT) {
            Ok(n) => {
                println!("SPEECH speech.pak: {n} files on the card");
                MOUNTED.store(true, Ordering::Relaxed);
            }
            Err(e) => println!("SPEECH {PACK}: {e}; the tutorials are silent"),
        }
    }
    if !MOUNTED.load(Ordering::Relaxed) {
        return None;
    }
    let bytes = skate_data::vfs::read(&std::path::Path::new(ROOT).join(format!("{DIR}/index.json"))).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let speakers: Vec<String> = json["speakers"].as_array()?.iter().map(|s| s.as_str().unwrap_or("").to_owned()).collect();
    let mut lines: std::collections::BTreeMap<(u32, u32), Vec<skate_sim::challenges::presenter::Take>> = Default::default();
    for l in json["lines"].as_array()? {
        let (Some(c), Some(id), Some(file), Some(seconds)) = (l["character"].as_u64(), l["id"].as_u64(), l["file"].as_str(), l["seconds"].as_f64()) else { continue };
        lines.entry((c as u32, id as u32)).or_default().push(skate_sim::challenges::presenter::Take { file: file.to_owned(), seconds: seconds as f32 });
    }
    println!("SPEECH {} lines indexed", lines.len());
    // The main cast's clips (follow the leader's hints): (cast id, voice name, takes).
    let cast: Vec<CastClip> = json["cast"].as_array().map(|a| a.iter().filter_map(|c| {
        let takes: Vec<(String, f32)> = c["takes"].as_array()?.iter().filter_map(|t| Some((t["file"].as_str()?.to_owned(), t["seconds"].as_f64()? as f32))).collect();
        Some(CastClip { id: c["id"].as_u64()? as u32, voice: c["voice"].as_u64()? as u32, voice_name: c["voice_name"].as_str().map(str::to_lowercase), takes })
    }).collect()).unwrap_or_default();
    println!("SPEECH {} cast clips", cast.len());
    let _ = CAST.set(cast);
    let booth = crate::commentary::Booth::from_json(&json["announcer"]);
    println!("SPEECH announcer {}", if booth.is_some() { "in the pack" } else { "not in the pack: the contests have no commentator" });
    *BOOTH.lock().unwrap() = booth;
    let _ = SPEAKERS.set(speakers.clone());
    Some((speakers, lines))
}

/// One main-cast clip of a cast id (308 follow chatter, 309 behind, 310 pass): its voice name (None: the generic voice) and takes.
struct CastClip {
    id: u32,
    voice: u32,
    voice_name: Option<String>,
    takes: Vec<(String, f32)>,
}

/// The generic voice of the main cast's clips (a speaker without a clip of their own: `308_30_follow_chatter`).
const GENERIC_VOICE: u32 = 30;

static CAST: std::sync::OnceLock<Vec<CastClip>> = std::sync::OnceLock::new();
static SPEAKERS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
static CAST_LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// Seconds between two cast lines (the hint rows ask about once a second while their condition holds).
const CAST_GAP_SECS: u64 = 15;

/// The speaker's name for a character index of the pack's table.
pub fn speaker(index: u32) -> Option<String> {
    SPEAKERS.get()?.get(index as usize).filter(|s| !s.is_empty()).cloned()
}
static CAST_PICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A cast line (a challenge hint, id under 5000): the clip of the speaker's voice (the clip's voice name starts with the
/// speaker's first four letters) or the generic voice, one of its takes in turn; played at once unless a line plays. NOT
/// RETAIL: retail asks the world speech manager (voice rules, timers); the Vita has no manager, so a request while a line
/// plays is dropped and a cast line waits `CAST_GAP_SECS` after the last.
pub fn play_cast(speaker: &str, id: u32) {
    let Some(clips) = CAST.get() else { return };
    if PLAYING.lock().ok().is_some_and(|p| p.is_some()) {
        return;
    }
    if let Ok(mut last) = CAST_LAST.lock() {
        if last.is_some_and(|t| t.elapsed().as_secs() < CAST_GAP_SECS) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    let key: String = speaker.to_lowercase().chars().take(4).collect();
    let of_id = || clips.iter().filter(|c| c.id == id && !c.takes.is_empty());
    let Some(clip) = of_id().find(|c| c.voice_name.as_deref().is_some_and(|v| v.starts_with(&key))).or_else(|| of_id().find(|c| c.voice == GENERIC_VOICE)).or_else(|| of_id().next()) else {
        println!("SPEECH cast {speaker} {id}: no clip");
        return;
    };
    let n = CAST_PICK.fetch_add(1, Ordering::Relaxed) as usize;
    let (file, seconds) = &clip.takes[n % clip.takes.len()];
    println!("SPEECH cast {speaker} {id}: {file} {seconds:.1} s");
    play(file);
}

/// A pro's line by its voice (the 1-Up's PlaySkaterSpeech): one of that voice's clips of the id, their takes in turn;
/// dropped while a line plays. NOT RETAIL: retail's speech manager picks the clip by the event's parameter.
pub fn play_voice(voice: u32, id: u32) {
    let Some(clips) = CAST.get() else { return };
    if PLAYING.lock().ok().is_some_and(|p| p.is_some()) {
        return;
    }
    let found: Vec<&CastClip> = clips.iter().filter(|c| c.id == id && c.voice == voice && !c.takes.is_empty()).collect();
    if found.is_empty() {
        println!("SPEECH voice {voice} {id}: no clip");
        return;
    }
    let n = CAST_PICK.fetch_add(1, Ordering::Relaxed) as usize;
    let clip = found[n % found.len()];
    let (file, seconds) = &clip.takes[(n / found.len()) % clip.takes.len()];
    println!("SPEECH voice {voice} {id}: {file} {seconds:.1} s");
    play(file);
}

/// Starts a take (a thread reads it; a take already playing is replaced).
pub fn play(file: &str) {
    // A line spoken during a win's outro would cut its sound off.
    if scene_alone() {
        return;
    }
    start(format!("{DIR}/{file}.ima"), false, 1.0);
}

/// Starts a cutscene's audio, a file of `nis.pak` (`nis/audio/<scene>.ima`): the game's music and ambience go down until it
/// ends or [`stop`]; `alone` (a win outro): every other sound stops instead.
pub fn play_scene(path: &str, alone: bool) {
    SCENE_ALONE.store(alone, Ordering::Relaxed);
    start(path.to_owned(), true, 1.0);
}

fn start(path: String, scene: bool, gain: f32) {
    LOADING.store(true, Ordering::Relaxed);
    let spawned = std::thread::Builder::new().name("speech".into()).stack_size(256 * 1024).spawn(move || {
        crate::alloc::tag_thread("speech");
        let loaded = skate_data::vfs::read(&std::path::Path::new(ROOT).join(&path)).map_err(|e| e.to_string()).and_then(|b| skate_audio::adpcm::pcm_from_ima(&b));
        match loaded {
            Ok(pcm) => {
                let Some(skate_audio::adpcm::Samples::Adpcm(adpcm)) = pcm.channels.first().cloned() else {
                    LOADING.store(false, Ordering::Relaxed);
                    return;
                };
                println!("SPEECH playing {path}: {:.1} s", adpcm.frames as f32 / pcm.rate as f32);
                SCENE_AUDIO.store(scene, Ordering::Relaxed);
                *PLAYING.lock().unwrap() = Some(Line { adpcm, rate: pcm.rate, at: 0, gain, block: usize::MAX, buf: [0; skate_audio::adpcm::BLOCK_FRAMES] });
            }
            Err(e) => println!("SPEECH {path}: {e}"),
        }
        LOADING.store(false, Ordering::Relaxed);
    });
    if spawned.is_err() {
        LOADING.store(false, Ordering::Relaxed);
    }
}

pub fn stop() {
    if let Some(b) = BOOTH.lock().unwrap().as_mut() {
        b.clear();
    }
    COMMENTARY.store(false, Ordering::Relaxed);
    *PLAYING.lock().unwrap() = None;
    SCENE_AUDIO.store(false, Ordering::Relaxed);
}

/// Mixes the playing line into `out` (interleaved stereo at 48 kHz) at `volume`.
pub fn mix(out: &mut [i16], volume: f32) {
    let Ok(mut guard) = PLAYING.try_lock() else { return };
    let Some(line) = guard.as_mut() else { return };
    let step = ((u64::from(line.rate) << 16) / 48_000).max(1);
    for frame in out.chunks_exact_mut(2) {
        let i = (line.at >> 16) as usize;
        let Some(a) = line.sample(i) else {
            *guard = None;
            SCENE_AUDIO.store(false, Ordering::Relaxed);
            return;
        };
        let b = line.sample(i + 1).unwrap_or(a);
        let f = (line.at & 0xFFFF) as i32;
        let s = (i32::from(a) + (((i32::from(b) - i32::from(a)) * f) >> 16)) as f32 * volume * line.gain;
        for o in frame {
            *o = (f32::from(*o) + s).clamp(-32768.0, 32767.0) as i16;
        }
        line.at += step;
    }
}
