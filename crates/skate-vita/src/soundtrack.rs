//! The music on the Vita (Phase 5 C12; upstream `game_audio/music.rs` and `music_zones.rs`).
//!
//! * **Songs** (slice M1): the songs of the optional `music.pak` (`vita-bake music`). A song streams from the card with
//!   the ambience's read-ahead (`skate_audio::stream`, about 2 s per channel resident); a small thread opens the next.
//! * **The player's own songs**: the MP3 files of [`OWN_FOLDER`], decoded as they play (`vita_music`), listed before the
//!   soundtrack's. New ones play first, once.
//! * **Pieces** (slice M2): the DJ world music and the race music of the optional `music_live.pak`
//!   (`vita-bake music-live`). The graph picks each piece of about 2 s; a loader thread reads and decodes it, a few
//!   seconds ahead, and they play back to back.
//! * **Who chooses:** in the Music Player's Playlist mode, every song of its list, shuffled. In its Interactive mode (a
//!   new profile's), with `music_live.pak`: the music zones and the races (`skate_audio::music::environment`); where no
//!   zone has spoken (a park from a cold start) nothing plays, as upstream. Without `music_live.pak` the Interactive
//!   mode plays the songs shuffled.
//!
//! The audio thread resamples to 48 kHz and adds the music to the output after the game's sounds.
//! NOT RETAIL YET: the level is upstream's (0.35 under the Music Volume); no screen's own music (Create-a-Skater,
//! credits); no fades.
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use skate_audio::dsp::resample::{ratio, Resampler};
use skate_audio::mixer::Pcm;
use skate_audio::music::environment::{Environment, EnumIds, Interactive, MusicRequest, MusicZonesData, Playlist, RaceTuning, Track, Zone, Zones};
use skate_audio::music::pathfinder::format::Graph;
use skate_audio::music::pathfinder::stream::Stream;
use vita_music::library::{Known, Library, scan};

use crate::packs::ROOT;
use crate::settings::MyMusic;

pub const PACK: &str = "ux0:data/SKATEVITA/music.pak";
pub const LIVE_PACK: &str = "ux0:data/SKATEVITA/music_live.pak";
/// Where the player puts MP3 files (made at the first start), and what the game remembers of them.
pub const OWN_FOLDER: &str = "ux0:data/SKATEVITA/music";
const OWN_LIST: &str = "ux0:data/SKATEVITA/music-list.txt";
/// The player's own songs are the tracks above this one.
const OWN: u32 = 1000;
const LEVEL: f32 = 0.35;
/// Seconds of pieces kept decoded ahead.
const AHEAD: f32 = 4.0;
/// The contests' playlist on the disc (all 26 name it): every soundtrack song.
const CONTEST_PLAYLIST: &str = "614B4D4D82510720";

enum Source {
    /// `music.pak`'s.
    Pack {
        pcm: Pcm,
        frames: u64,
        /// The replay excerpt (`music/ipod.txt`: retail's `$replay` section of the song), in frames.
        excerpt: (u64, u64),
    },
    /// The player's own.
    Own(Arc<vita_music::stream::Stream>),
}

struct Song {
    source: Source,
    resampler: Resampler,
}

impl Drop for Song {
    fn drop(&mut self) {
        if let Source::Own(s) = &self.source {
            s.close();
        }
    }
}

/// A loaded piece, kept IMA ADPCM and decoded as it plays: the longer ones are 20 s, 1.9 MB as raw samples, which a
/// challenge's heap does not have.
struct Piece {
    pcm: Pcm,
}

impl Piece {
    fn frames(&self) -> u64 {
        self.pcm.channels.first().map_or(0, |c| c.len() as u64)
    }

    /// The side's samples from `first` into `window` at the offsets they fall, the piece starting at `start`.
    fn read(&self, side: usize, start: u64, first: u64, window: &mut [f32]) {
        let Some(channel) = self.pcm.channels.get(side.min(self.pcm.channels.len().saturating_sub(1))) else { return };
        let mut reader = channel.reader();
        let to = (first + window.len() as u64).min(start + channel.len() as u64);
        for i in first.max(start)..to {
            window[(i - first) as usize] = reader.get((i - start) as usize).unwrap_or(0.0) * 32767.0;
        }
    }
}

/// The pieces queued back to back as one stream.
#[derive(Default)]
struct Pieces {
    queue: VecDeque<(u64, Piece)>,
    /// Frames queued so far (the next piece's start).
    end: u64,
    resampler: Resampler,
}

impl Pieces {
    fn push(&mut self, piece: Piece) {
        if self.queue.is_empty() && self.resampler.position >= self.end {
            *self = Self::default();
        }
        let frames = piece.frames();
        self.queue.push_back((self.end, piece));
        self.end += frames;
    }

    fn seconds(&self) -> f32 {
        let rate = self.queue.front().map_or(0, |q| q.1.pcm.rate);
        if rate == 0 { 0.0 } else { self.end.saturating_sub(self.resampler.position) as f32 / rate as f32 }
    }
}

static SONG: Mutex<Option<Song>> = Mutex::new(None);
static PIECES: Mutex<Option<Pieces>> = Mutex::new(None);
static STING: Mutex<Option<(Piece, Resampler, f32)>> = Mutex::new(None);
/// The song played to its end (or the card failed it).
static ENDED: AtomicBool = AtomicBool::new(true);
static OPENING: AtomicBool = AtomicBool::new(false);
/// Raised when the song is stopped: one still being opened is then dropped.
static SONG_GENERATION: AtomicU32 = AtomicU32::new(0);
/// Tracks that could not be opened: not picked again.
static BROKEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// Blocks an own song was silent for because its decoder was late, over the songs played to their end.
static OWN_LATE: AtomicU32 = AtomicU32::new(0);
/// What the folder holds and what was remembered of it, from the thread that looked.
static FOUND: Mutex<Option<(Library, Known)>> = Mutex::new(None);
static HELD: AtomicBool = AtomicBool::new(true);
/// A replay runs: songs play their excerpt.
static REPLAY: AtomicBool = AtomicBool::new(false);
/// The music's own gain (f32 bits), under the master volume.
static GAIN: AtomicU32 = AtomicU32::new(0);
/// Pieces asked of the loader and not yet answered.
static LOADING: AtomicUsize = AtomicUsize::new(0);
/// Raised to drop what the loader still has for an earlier queue.
static GENERATION: AtomicU32 = AtomicU32::new(0);

enum Job {
    Piece { set: usize, segment: u32, generation: u32 },
    Sting { gain: f32 },
}

/// A retail set of `music_live.pak`.
struct Set {
    graph: Graph,
    /// The blob's place on the card: file, offset.
    blob: (Arc<std::path::PathBuf>, u64),
    table: Vec<(u32, u32)>,
}

/// What `music_live.pak` holds.
struct Live {
    /// `game`, then `world`.
    sets: [Arc<Set>; 2],
    data: MusicZonesData,
    ids: EnumIds,
    tuning: Option<RaceTuning>,
    sting_gain: f32,
    zones: BTreeMap<String, Vec<Zone>>,
    jobs: Sender<Job>,
}

/// What the game tells the music each frame (the zones' inputs).
pub struct Riding<'a> {
    /// The loaded world's name.
    pub world: &'a str,
    /// The listener (the camera).
    pub ear: [f32; 3],
    /// m/s.
    pub speed: f32,
    /// Off the board or bailing.
    pub unridden: bool,
    pub multiplier: f32,
    pub score: f32,
}

/// A song of the player's.
struct Own {
    key: String,
    path: std::path::PathBuf,
    on: bool,
    /// Not there the last time the game ran, and not played yet.
    fresh: bool,
}

/// A song's names for the Music Player: [artist, title, album] of its tags, and from its file name.
pub type OwnName = (Option<[String; 3]>, [String; 3]);

#[derive(Default)]
pub struct Soundtrack {
    own: Vec<Own>,
    looked: bool,
    my_music: MyMusic,
    /// The pack was looked for: its songs' (frames, excerpt start, excerpt end) by track (1-based).
    songs: Option<Vec<(u64, u64, u64)>>,
    live: Option<Option<Live>>,
    /// The shuffled order left to play (song numbers).
    order: Vec<u32>,
    rng: u32,
    current: u32,
    /// The songs played before the current one, newest last.
    history: Vec<u32>,
    /// The songs turned off, as last given to `frame`.
    off: u64,
    /// The music may sound.
    audible: bool,
    /// The Interactive mode with its data.
    interactive: bool,
    environment: Environment,
    zones: Zones,
    zones_world: String,
    /// The Interactive mode's queue, its place, and whether it stops at its end.
    queue: Vec<Track>,
    at: usize,
    once: bool,
    /// The playing graph piece's stream and its set.
    stream: Option<(usize, Box<Stream>)>,
    /// A race or contest music trigger from the challenge: (code, contest).
    triggers: VecDeque<(u8, bool)>,
}

/// Songs kept for Previous Track.
const HISTORY: usize = 50;

fn read(p: &str) -> Result<Vec<u8>, String> {
    skate_data::vfs::read(&std::path::Path::new(ROOT).join(p)).map_err(|e| format!("{p}: {e}"))
}

fn location(p: &str) -> Result<(Arc<std::path::PathBuf>, u64, usize), String> {
    skate_data::vfs::disk_location(&std::path::Path::new(ROOT).join(p)).ok_or_else(|| format!("{p}: not in a pack"))
}

/// `len` bytes from `fill`, or an error where the heap has no room (the piece is then left out, not the game).
fn load(len: usize, fill: impl FnOnce(&mut [u8]) -> Result<(), String>) -> Result<Piece, String> {
    let room = || -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len).map_err(|_| format!("no memory for {len} bytes"))?;
        Ok(bytes)
    };
    let mut bytes = room()?;
    bytes.resize(len, 0);
    fill(&mut bytes)?;
    // The shared form is a second allocation of the same size, which cannot report failure: ask first.
    drop(room()?);
    skate_audio::adpcm::pcm_from_ima(&bytes).map(|pcm| Piece { pcm })
}

/// The race sting, read as the pieces are.
fn sting() -> Result<Piece, String> {
    use std::io::{Read, Seek, SeekFrom};
    let (blob, offset, len) = location("live/overlays/race.ima")?;
    load(len, |bytes| {
        let mut file = std::fs::File::open(&*blob).map_err(|e| e.to_string())?;
        file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        file.read_exact(bytes).map_err(|e| e.to_string())
    })
}

/// The loader thread: reads the pieces and the sting.
fn loader(jobs: Receiver<Job>, sets: [Arc<Set>; 2]) {
    use std::io::{Read, Seek, SeekFrom};
    crate::alloc::tag_thread("music");
    let _ = vita_platform::vita::allow_current_thread_on(&[0, 2]);
    vita_platform::vita::set_current_thread_priority(120);
    for job in jobs {
        match job {
            Job::Piece { set, segment, generation } => {
                let loaded = (generation == GENERATION.load(Ordering::Acquire)).then(|| {
                    let s = &sets[set];
                    let &(offset, len) = s.table.get(segment as usize).ok_or("no such piece")?;
                    load(len as usize, |bytes| {
                        let mut file = std::fs::File::open(&*s.blob.0).map_err(|e| e.to_string())?;
                        file.seek(SeekFrom::Start(s.blob.1 + u64::from(offset))).map_err(|e| e.to_string())?;
                        file.read_exact(bytes).map_err(|e| e.to_string())
                    })
                });
                match loaded {
                    Some(Ok(p)) => {
                        if let Ok(mut guard) = PIECES.lock() {
                            if generation == GENERATION.load(Ordering::Acquire) {
                                guard.get_or_insert_with(Pieces::default).push(p);
                            }
                        }
                    }
                    Some(Err(e)) => println!("MUSIC piece {segment}: {e}"),
                    None => {}
                }
                LOADING.fetch_sub(1, Ordering::AcqRel);
            }
            Job::Sting { gain } => match sting() {
                Ok(piece) => {
                    if let Ok(mut s) = STING.lock() {
                        *s = Some((piece, Resampler::default(), gain));
                    }
                }
                Err(e) => println!("MUSIC sting: {e}"),
            },
        }
    }
}

fn number(v: &serde_json::Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

fn hex(v: &serde_json::Value) -> u64 {
    v.as_str().and_then(|s| u64::from_str_radix(s, 16).ok()).unwrap_or(0)
}

fn vec3(v: &serde_json::Value) -> [f32; 3] {
    [0, 1, 2].map(|i| number(&v[i]).unwrap_or(0.0))
}

/// `zones.json` (`vita-bake music-live`).
fn parse_zones(json: &serde_json::Value) -> (MusicZonesData, EnumIds, Option<RaceTuning>, f32, BTreeMap<String, Vec<Zone>>) {
    let list = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
    let int = |v: &serde_json::Value| v.as_i64().unwrap_or(0) as i32;
    let mut data = MusicZonesData::default();
    for (key, p) in json["playlists"].as_object().into_iter().flatten() {
        let songs = list(&p["songs"]).iter().map(|s| (s[0].as_u64().unwrap_or(0) as u32, number(&s[1]).unwrap_or(1.0), int(&s[2]))).collect();
        let pieces = list(&p["pieces"]).iter().map(|s| (s[0].as_u64().unwrap_or(0) as u32, number(&s[1]).unwrap_or(1.0), number(&s[2]).unwrap_or(0.0), int(&s[3]))).collect();
        data.playlists.insert(key.clone(), Playlist { mode: int(&p["mode"]), preset: int(&p["preset"]), songs, pieces });
    }
    for (key, r) in json["interactive"].as_object().into_iter().flatten() {
        let f = |name: &str| number(&r[name]);
        let i = |name: &str| r[name].as_i64().map(|x| x as i32);
        data.interactive.insert(key.clone(), Interactive {
            speed_gate: f("speed_gate"), speed_checks: i("speed_checks"), cooldown_short: f("cooldown_short"), cooldown: f("cooldown"),
            override_a: i("override_a"), override_b: i("override_b"), override_hold: f("override_hold"), value_min: i("value_min"),
            value_max: i("value_max"), hold: f("hold"), burst_threshold: i("burst_threshold"), burst_min: i("burst_min"),
            burst_max: i("burst_max"), burst_time: f("burst_time"),
        });
    }
    let ids = |name: &str| list(&json[name]).iter().map(|v| v.as_u64().unwrap_or(0) as u32).collect();
    let tuning = json["race_music"].get("default").map(|t| {
        let f = |name: &str| number(&t[name]).unwrap_or(0.0);
        RaceTuning { delay: f("delay"), start: f("start"), mode: int(&t["mode"]), speed_scale: f("speed_scale"), rise: f("rise"), fall: f("fall"),
            curve_x: list(&t["curve_x"]).iter().filter_map(number).collect(), curve_y: list(&t["curve_y"]).iter().filter_map(number).collect() }
    });
    let zones = json["zones"].as_object().into_iter().flatten().map(|(world, records)| {
        let zones = list(records).iter().map(|z| Zone { position: vec3(&z["position"]), extent: vec3(&z["extent"]), forward: vec3(&z["forward"]),
            core: number(&z["core"]).unwrap_or(0.0), attribute: hex(&z["attribute"]), playlist: hex(&z["playlist"]) }).collect();
        (world.clone(), zones)
    }).collect();
    (data, EnumIds { ipod: ids("ipod_ids"), dj: ids("dj_ids") }, tuning, number(&json["overlay_gain"]).unwrap_or(1.0), zones)
}

fn open_live() -> Result<Live, String> {
    crate::packs::mount_on_card(LIVE_PACK, ROOT)?;
    let set = |name: &str| -> Result<Arc<Set>, String> {
        let graph = Graph::parse(&read(&format!("live/{name}.mpf"))?)?;
        let table = read(&format!("live/{name}.tab"))?.get(4..).unwrap_or_default().chunks_exact(8)
            .map(|c| (u32::from_le_bytes(c[..4].try_into().unwrap()), u32::from_le_bytes(c[4..].try_into().unwrap())))
            .collect();
        let (file, offset, _) = location(&format!("live/{name}.bin"))?;
        Ok(Arc::new(Set { graph, blob: (file, offset), table }))
    };
    let sets = [set("game")?, set("world")?];
    let json: serde_json::Value = serde_json::from_slice(&read("live/zones.json")?).map_err(|e| format!("zones.json: {e}"))?;
    let (data, ids, tuning, sting_gain, zones) = parse_zones(&json);
    let (jobs, rx) = std::sync::mpsc::channel();
    let for_thread = sets.clone();
    std::thread::Builder::new().name("music-live".into()).stack_size(128 * 1024).spawn(move || loader(rx, for_thread))
        .map_err(|e| format!("loader thread: {e}"))?;
    Ok(Live { sets, data, ids, tuning, sting_gain, zones, jobs })
}

impl Soundtrack {
    fn songs(&mut self) -> usize {
        let songs = self.songs.get_or_insert_with(|| {
            skate_audio::stream::set_thread_init(crate::retail_audio::stream_thread_init);
            let loaded = crate::packs::mount_on_card(PACK, ROOT).and_then(|_| {
                let index = read("music/ipod.txt")?;
                Ok(String::from_utf8_lossy(&index).lines().filter_map(|l| {
                    // `track frames replay_start replay_end`.
                    let v: Vec<u64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
                    (v.len() == 4).then(|| (v[1], v[2], v[3]))
                }).collect::<Vec<_>>())
            });
            match loaded {
                Ok(songs) => {
                    println!("MUSIC music.pak: {} songs", songs.len());
                    songs
                }
                Err(e) => {
                    println!("MUSIC {PACK}: {e}; no soundtrack");
                    Vec::new()
                }
            }
        });
        songs.len()
    }

    fn has_live(&mut self) -> bool {
        self.live.get_or_insert_with(|| match open_live() {
            Ok(live) => {
                println!("MUSIC music_live.pak: {} zones, {} and {} pieces", live.zones.values().map(Vec::len).sum::<usize>(),
                    live.sets[0].table.len(), live.sets[1].table.len());
                Some(live)
            }
            Err(e) => {
                println!("MUSIC {LIVE_PACK}: {e}; no zone or race music");
                None
            }
        }).is_some()
    }

    /// Looks for the player's songs, once (a thread: the tags of every file are read).
    pub fn find_own(&mut self) {
        if std::mem::replace(&mut self.looked, true) {
            return;
        }
        let looked = std::thread::Builder::new().name("music-scan".into()).stack_size(128 * 1024).spawn(|| {
            crate::alloc::tag_thread("music");
            let _ = vita_platform::vita::allow_current_thread_on(&[0, 2]);
            vita_platform::vita::set_current_thread_priority(120);
            let started = std::time::Instant::now();
            if let Err(e) = std::fs::create_dir_all(OWN_FOLDER) {
                println!("MUSIC {OWN_FOLDER}: {e}");
            }
            let library = scan(std::path::Path::new(OWN_FOLDER));
            println!("MUSIC own songs: {} in {} ms", library.songs.len(), started.elapsed().as_millis());
            if !library.other.is_empty() {
                println!("MUSIC not MP3, not played: {}", library.other.join(", "));
            }
            let known = Known::parse(&std::fs::read_to_string(OWN_LIST).unwrap_or_default());
            if let Ok(mut f) = FOUND.lock() {
                *f = Some((library, known));
            }
        });
        if let Err(e) = looked {
            println!("MUSIC own songs not looked for: {e}");
        }
    }

    /// The player's songs, when the look has just ended: their names in list order, and whether one of them is new.
    pub fn take_found(&mut self) -> Option<(Vec<OwnName>, bool)> {
        let (library, known) = FOUND.try_lock().ok()?.take()?;
        let row = |n: &vita_music::library::Name| [n.artist.clone(), n.title.clone(), n.album.clone()];
        let names = library.songs.iter().map(|s| (s.tags.as_ref().map(row), row(&s.file))).collect();
        self.own = library.songs.into_iter().map(|s| {
            let was = known.on(&s.key);
            Own { key: s.key, path: s.path, on: was.unwrap_or(true), fresh: was.is_none() }
        }).collect();
        self.order.clear();
        if self.list() != known {
            self.save_list();
        }
        Some((names, self.own.iter().any(|o| o.fresh)))
    }

    fn list(&self) -> Known {
        Known(self.own.iter().map(|o| (o.key.clone(), o.on)).collect())
    }

    fn save_list(&self) {
        if let Err(e) = std::fs::write(OWN_LIST, self.list().text()) {
            println!("MUSIC {OWN_LIST}: {e}");
        }
    }

    /// The "My music" setting; a song it leaves out stops.
    pub fn set_my_music(&mut self, my_music: MyMusic) {
        if self.my_music == my_music {
            return;
        }
        self.my_music = my_music;
        self.order.clear();
        self.history.clear();
        if !self.interactive && self.current != 0 && !self.tracks().contains(&self.current) {
            self.stop();
        }
    }

    /// The tracks there are to play, in the Music Player's order: the player's own, then the soundtrack's.
    pub fn tracks(&mut self) -> Vec<u32> {
        let soundtrack = self.songs() as u32;
        let own = if self.my_music == MyMusic::Off { 0 } else { self.own.len() as u32 };
        let soundtrack = if self.my_music == MyMusic::Only && own > 0 { 0 } else { soundtrack };
        (1..=own).map(|k| OWN + k).chain(1..=soundtrack).collect()
    }

    /// Whether a track of the player's is on (None: a track of the soundtrack).
    pub fn own_on(&self, track: u32) -> Option<bool> {
        let i = track.checked_sub(OWN + 1)?;
        Some(self.own.get(i as usize).is_some_and(|o| o.on))
    }

    /// The Music Player closed with these of the listed tracks on.
    pub fn set_own_on(&mut self, listed: &[u32], on: impl Fn(u32) -> bool) {
        for &t in listed {
            if let Some(o) = t.checked_sub(OWN + 1).and_then(|i| self.own.get_mut(i as usize)) {
                o.on = on(t);
            }
        }
        self.save_list();
    }

    fn random(&mut self) -> u32 {
        if self.rng == 0 {
            self.rng = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32) | 1;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    /// The next song of the shuffled order, skipping songs turned off (`off`: bit `song - 1`).
    fn next_song(&mut self, off: u64) -> Option<u32> {
        let broken = BROKEN.lock().map(|b| b.clone()).unwrap_or_default();
        let mut tracks = self.tracks();
        tracks.retain(|t| !broken.contains(t));
        if tracks.is_empty() {
            return None;
        }
        let count = tracks.len();
        let on = |s: &Self, t: u32| s.own_on(t).unwrap_or_else(|| off & (1u64 << (t - 1).min(63)) == 0);
        // With every song off, all of them play.
        let any = tracks.iter().any(|&t| on(self, t));
        loop {
            if self.order.is_empty() {
                self.order = tracks.clone();
                for i in (1..self.order.len()).rev() {
                    let j = self.random() as usize % (i + 1);
                    self.order.swap(i, j);
                }
                // Not the same song twice across the reshuffle.
                if self.order.last() == Some(&self.current) && count > 1 {
                    let last = self.order.len() - 1;
                    self.order.swap(0, last);
                }
                // Songs just added come first (the order is taken from its end).
                let own = &self.own;
                self.order.sort_by_key(|t| t.checked_sub(OWN + 1).and_then(|i| own.get(i as usize)).is_some_and(|o| o.fresh));
            }
            let track = self.order.pop()?;
            if !broken.contains(&track) && (!any || on(self, track)) {
                return Some(track);
            }
        }
    }

    /// Drops the pieces queued and being loaded.
    fn drop_pieces(&mut self) {
        GENERATION.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut p) = PIECES.lock() {
            *p = None;
        }
    }

    fn stop(&mut self) {
        self.stream = None;
        self.queue.clear();
        self.at = 0;
        self.current = 0;
        self.drop_pieces();
        SONG_GENERATION.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut s) = SONG.lock() {
            *s = None;
        }
        ENDED.store(true, Ordering::Release);
    }

    /// Starts the queue's next track (the Interactive mode).
    fn next_in_queue(&mut self) {
        self.stream = None;
        if self.at >= self.queue.len() {
            if self.once || self.queue.is_empty() {
                self.queue.clear();
                self.at = 0;
                self.current = 0;
                return;
            }
            self.at = 0;
        }
        let Track::Graph { set, var, value, play } = self.queue[self.at].clone();
        self.at += 1;
        if set == "ipod" {
            self.drop_pieces();
            self.start_song(value.max(0) as u32);
            return;
        }
        if let Ok(mut s) = SONG.lock() {
            *s = None;
        }
        ENDED.store(true, Ordering::Release);
        self.current = 0;
        let index = usize::from(set == "world");
        let Some(Some(live)) = &self.live else { return };
        let graph = &live.sets[index].graph;
        let mut stream = Stream::new(graph, self.rng.wrapping_add(value as u32) | 1);
        if !stream.set_var(graph, var, value) || !stream.post(graph, play) {
            println!("MUSIC {set} {var} = {value}, event {play:#x}: not in the graph");
            return;
        }
        println!("MUSIC {set} {var} = {value}");
        self.stream = Some((index, Box::new(stream)));
    }

    /// Whether the queued music has played out.
    fn done(&self) -> bool {
        let pieces = PIECES.lock().ok().is_some_and(|p| p.as_ref().is_some_and(|p| p.resampler.position < p.end));
        self.stream.is_none() && !pieces && LOADING.load(Ordering::Acquire) == 0 && ENDED.load(Ordering::Acquire) && !OPENING.load(Ordering::Acquire)
    }

    /// Keeps the playing graph's pieces a few seconds ahead.
    fn fill(&mut self) {
        let generation = GENERATION.load(Ordering::Acquire);
        let Some(Some(live)) = &self.live else { return };
        let Some((set, stream)) = &mut self.stream else { return };
        let queued = PIECES.lock().ok().and_then(|p| p.as_ref().map(Pieces::seconds)).unwrap_or(0.0);
        // About 2 s each; the ones being loaded count too.
        if queued + LOADING.load(Ordering::Acquire) as f32 * 2.0 >= AHEAD {
            return;
        }
        match stream.next_segment(&live.sets[*set].graph) {
            Some(segment) => {
                LOADING.fetch_add(1, Ordering::AcqRel);
                if live.jobs.send(Job::Piece { set: *set, segment, generation }).is_err() {
                    LOADING.fetch_sub(1, Ordering::AcqRel);
                }
            }
            // The graph stopped: what is queued plays out.
            None => self.stream = None,
        }
    }

    fn apply(&mut self, request: MusicRequest) {
        if !matches!(request, MusicRequest::Control(_)) {
            println!("MUSIC {request:?}");
        }
        match request {
            MusicRequest::Stop => self.stop(),
            MusicRequest::Queue { tracks, once } => {
                self.stop();
                self.queue = tracks;
                self.once = once;
                self.next_in_queue();
            }
            MusicRequest::Control(value) => {
                if let Some((_, stream)) = &mut self.stream {
                    stream.control = value.clamp(0, 127);
                }
            }
            MusicRequest::Post { event } => {
                let Some(Some(live)) = &self.live else { return };
                let Some((set, stream)) = &mut self.stream else { return };
                stream.post(&live.sets[*set].graph, event);
                // A cut: what was queued ahead is dropped, the next piece follows the event at once.
                if std::mem::take(&mut stream.cut) {
                    self.drop_pieces();
                }
            }
            MusicRequest::Overlay => {
                if let Some(Some(live)) = &self.live {
                    let _ = live.jobs.send(Job::Sting { gain: live.sting_gain });
                }
            }
        }
    }

    /// A challenge's mission music trigger.
    pub fn trigger(&mut self, code: u8, contest: bool) {
        self.triggers.push_back((code, contest));
    }

    /// Once a frame. `play`: the music may sound now (held, it keeps its place); `volume`: the Music Volume 0..=10;
    /// `mode`: the Music Player's mode code (2: the playlist); `off`: the songs turned off in that mode; `riding`: the
    /// skater, while one rides in a loaded world.
    pub fn frame(&mut self, play: bool, volume: u8, mode: u8, off: u64, riding: Option<Riding>, dt: f32) {
        GAIN.store((f32::from(volume.min(10)) / 10.0 * LEVEL).to_bits(), Ordering::Relaxed);
        let play = play && volume > 0;
        HELD.store(!play, Ordering::Relaxed);
        self.audible = play;
        self.off = off;
        if !play {
            return;
        }
        let interactive = mode != 2 && self.has_live();
        if interactive != self.interactive {
            self.interactive = interactive;
            self.environment = Environment::default();
            self.zones = Zones::default();
            self.zones_world.clear();
            self.stop();
        }
        if !interactive {
            self.triggers.clear();
            if ENDED.load(Ordering::Acquire) && !OPENING.load(Ordering::Acquire) {
                if let Some(track) = self.next_song(off) {
                    self.played();
                    self.start_song(track);
                }
            }
            return;
        }
        let mut requests = Vec::new();
        let done = self.done();
        if let Some(Some(live)) = &self.live {
            if self.rng == 0 {
                self.rng = 1;
            }
            if let Some(r) = &riding {
                if self.zones_world != r.world {
                    self.zones_world = r.world.to_owned();
                    self.zones = Zones::new(live.zones.get(r.world).cloned().unwrap_or_default());
                }
            }
            while let Some((code, contest)) = self.triggers.pop_front() {
                let out = if contest {
                    self.environment.contest_trigger(code, live.data.playlists.get(CONTEST_PLAYLIST), &live.ids)
                } else {
                    self.environment.race_trigger(code, done, true, live.tuning.clone())
                };
                println!("MUSIC {} trigger {code}", if contest { "contest" } else { "race" });
                requests.extend(out);
            }
            if let Some(r) = &riding {
                let winner = self.zones.update(r.ear);
                requests.extend(self.environment.frame(&live.data, &live.ids, winner.as_ref(), r.speed, r.unridden, r.multiplier, r.score, done, dt));
            }
        }
        for request in requests {
            self.apply(request);
        }
        // The queue goes on: the next track once the song ended, or the graph stopped and its pieces played out.
        if self.stream.is_none() && !self.queue.is_empty() && self.done() {
            self.next_in_queue();
        }
        self.fill();
    }

    /// A replay starts or ends (retail `8249F718`): the song moves to its excerpt, and back to its start after.
    pub fn set_replay(&mut self, on: bool) {
        if REPLAY.swap(on, Ordering::Relaxed) == on {
            return;
        }
        if let Ok(mut guard) = SONG.lock() {
            if let Some(song) = guard.as_mut() {
                // The player's own songs have no excerpt: they play on.
                let Source::Pack { excerpt, .. } = &song.source else { return };
                let at = song.resampler.position;
                if on && !(excerpt.0..excerpt.1).contains(&at) {
                    song.resampler.position = excerpt.0;
                } else if !on {
                    song.resampler = Resampler::default();
                }
            }
        }
    }

    /// The current track, when a song plays.
    pub fn playing(&self) -> Option<u32> {
        (self.current != 0).then_some(self.current)
    }

    /// Music plays and can be changed (the phone shows its track rows).
    pub fn audible(&self) -> bool {
        self.audible && (self.current != 0 || self.stream.is_some())
    }

    fn played(&mut self) {
        if self.current != 0 {
            if self.history.len() >= HISTORY {
                self.history.remove(0);
            }
            self.history.push(self.current);
        }
    }

    /// The Music Player's pick: this song now.
    pub fn play(&mut self, track: u32) {
        if !OPENING.load(Ordering::Acquire) && self.tracks().contains(&track) {
            self.played();
            self.stream = None;
            self.drop_pieces();
            self.start_song(track);
        }
    }

    /// The phone's Next Track.
    pub fn next(&mut self) {
        if OPENING.load(Ordering::Acquire) {
            return;
        }
        if self.interactive {
            // NOT RETAIL YET: retail's next in the interactive music (`8249C168`, state 4) is not decoded; the queue
            // moves on (a licensed zone's next song; a DJ piece or a race's music stays).
            if self.queue.len() > 1 {
                self.drop_pieces();
                self.next_in_queue();
            }
        } else if let Some(track) = self.next_song(self.off) {
            self.played();
            self.start_song(track);
        }
    }

    /// The phone's Previous Track: the song played before (the current one comes next again); with none, the current
    /// song starts over. NOT RETAIL YET: what retail picks is not decoded (`8249C558` mode 3); nothing in the
    /// interactive music.
    pub fn previous(&mut self) {
        if OPENING.load(Ordering::Acquire) || self.interactive {
            return;
        }
        match self.history.pop() {
            Some(before) => {
                self.order.push(self.current);
                self.start_song(before);
            }
            None => self.start_song(self.current),
        }
    }

    fn start_song(&mut self, track: u32) {
        self.songs();
        let own = track.checked_sub(OWN + 1).and_then(|i| self.own.get_mut(i as usize));
        let own = own.map(|o| {
            o.fresh = false;
            o.path.clone()
        });
        let pack = self.songs.as_ref().and_then(|s| s.get((track as usize).wrapping_sub(1))).copied();
        if own.is_none() && pack.is_none() {
            return;
        }
        self.current = track;
        let generation = SONG_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        // The old song goes now (its read-ahead with it).
        if let Ok(mut playing) = SONG.lock() {
            *playing = None;
        }
        OPENING.store(true, Ordering::Release);
        ENDED.store(false, Ordering::Release);
        let spawned = std::thread::Builder::new().name("music-open".into()).stack_size(96 * 1024).spawn(move || {
            crate::alloc::tag_thread("music");
            let started = std::time::Instant::now();
            let opened = match (&own, pack) {
                (Some(path), _) => {
                    crate::retail_audio::stream_thread_init();
                    vita_music::stream::Stream::open(path).map(|(stream, decoder)| {
                        println!("MUSIC own song {}: {} Hz, level {:.2}, opened in {} ms (late blocks so far: {})", track - OWN, stream.rate, stream.gain,
                            started.elapsed().as_millis(), OWN_LATE.load(Ordering::Relaxed));
                        (Song { source: Source::Own(stream), resampler: Resampler::default() }, Some(decoder))
                    })
                }
                (None, Some((frames, from, to))) => location(&format!("music/ipod/{track:02}.ima"))
                    .and_then(|(pack, offset, len)| skate_audio::stream::pcm_from_ima_file(&pack, offset, len))
                    .map(|pcm| {
                        println!("MUSIC song {track}: {:.0} s, opened in {} ms", frames as f32 / pcm.rate as f32, started.elapsed().as_millis());
                        let mut resampler = Resampler::default();
                        if REPLAY.load(Ordering::Relaxed) {
                            resampler.position = from;
                        }
                        (Song { source: Source::Pack { pcm, frames, excerpt: (from, to) }, resampler }, None)
                    }),
                (None, None) => Err("no such song".into()),
            };
            let mut decoder = None;
            match opened {
                Ok((song, d)) => {
                    if let Ok(mut playing) = SONG.lock() {
                        // Stopped while it was opened: dropped (its decoder then ends at once).
                        if generation == SONG_GENERATION.load(Ordering::Acquire) {
                            *playing = Some(song);
                        }
                    }
                    decoder = d;
                }
                Err(e) => {
                    println!("MUSIC song {track}: {e}");
                    if let Ok(mut b) = BROKEN.lock() {
                        b.push(track);
                    }
                    ENDED.store(true, Ordering::Release);
                }
            }
            OPENING.store(false, Ordering::Release);
            // An own song's thread stays: it decodes ahead until the song ends or is replaced.
            if let Some(Err(e)) = decoder.map(vita_music::stream::Decoder::run) {
                println!("MUSIC song {track}: {e}");
            }
        });
        if spawned.is_err() {
            OPENING.store(false, Ordering::Release);
            ENDED.store(true, Ordering::Release);
        }
    }
}

/// Source samples gathered for one block: a block of 512 frames reads at most a block's worth (rates up to 48 kHz),
/// with the resampler's neighbours on both sides.
const WINDOW: usize = 600;
const WINDOW_EDGE: usize = 8;

/// Adds `scratch` into one side of `out`.
fn add(out: &mut [i16], side: usize, scratch: &[f32], gain: f32) {
    for (frame, s) in out.chunks_exact_mut(2).zip(scratch) {
        frame[side] = (f32::from(frame[side]) + s * gain).clamp(-32768.0, 32767.0) as i16;
    }
}

/// Adds the music into `out` (interleaved stereo at 48 kHz) under the master `volume`. The audio thread.
pub fn mix(out: &mut [i16], volume: f32, scratch: &mut Vec<f32>) {
    if HELD.load(Ordering::Relaxed) {
        return;
    }
    let gain = f32::from_bits(GAIN.load(Ordering::Relaxed)) * volume;
    let frames = out.len() / 2;
    scratch.resize(frames, 0.0);
    if let Ok(mut guard) = SONG.try_lock() {
        if let Some(song) = guard.as_mut() {
            let (rate, level) = match &song.source {
                Source::Pack { pcm, .. } => (pcm.rate, 1.0),
                Source::Own(s) => (s.rate, s.gain),
            };
            song.resampler.set_ratio(ratio(rate, 1.0));
            // The source samples this block reads, decoded once: the resampler then reads an array.
            let first = song.resampler.position.saturating_sub(WINDOW_EDGE as u64);
            let want = (frames as u64 * u64::from(rate) / 48_000) as usize + 2 * WINDOW_EDGE;
            let want = want.min(WINDOW);
            // An own song whose decoder is late waits, silent.
            let ready = !matches!(&song.source, Source::Own(s) if !s.ready(first, first + want as u64));
            for side in 0..if ready { 2 } else { 0 } {
                let mut window = [0.0f32; WINDOW];
                match &song.source {
                    Source::Pack { pcm, frames: end, .. } => {
                        let Some(channel) = pcm.channels.get(side.min(pcm.channels.len().saturating_sub(1))) else { return };
                        let mut reader = channel.reader();
                        for (k, w) in window[..want].iter_mut().enumerate() {
                            let i = first + k as u64;
                            if i < *end {
                                *w = reader.get(i as usize).unwrap_or(0.0);
                            }
                        }
                    }
                    Source::Own(s) => {
                        let end = s.end().unwrap_or(u64::MAX);
                        for (i, w) in (first..end).zip(window[..want].iter_mut()) {
                            *w = s.get(i, side);
                        }
                    }
                }
                song.resampler.render(scratch, |i| window[(i.saturating_sub(first) as usize).min(want - 1)]);
                add(out, side, scratch, gain * level * 32767.0);
            }
            if ready {
                song.resampler.advance(frames);
            }
            let end = match &song.source {
                Source::Pack { frames, excerpt, .. } if REPLAY.load(Ordering::Relaxed) => excerpt.1.min(*frames),
                Source::Pack { frames, .. } => *frames,
                Source::Own(s) => s.end().unwrap_or(u64::MAX),
            };
            if song.resampler.position >= end {
                if let Source::Own(s) = &song.source {
                    OWN_LATE.fetch_add(s.late.load(Ordering::Relaxed), Ordering::Relaxed);
                }
                *guard = None;
                ENDED.store(true, Ordering::Release);
            }
        }
    }
    if let Ok(mut guard) = PIECES.try_lock() {
        if let Some(pieces) = guard.as_mut().filter(|p| p.resampler.position < p.end && !p.queue.is_empty()) {
            let rate = pieces.queue.front().map_or(0, |q| q.1.pcm.rate);
            pieces.resampler.set_ratio(ratio(rate, 1.0));
            let first = pieces.resampler.position.saturating_sub(WINDOW_EDGE as u64);
            let want = ((frames as u64 * u64::from(rate) / 48_000) as usize + 2 * WINDOW_EDGE).min(WINDOW);
            for side in 0..2 {
                let mut window = [0.0f32; WINDOW];
                for (start, p) in &pieces.queue {
                    p.read(side, *start, first, &mut window[..want]);
                }
                pieces.resampler.render(scratch, |i| window[(i.saturating_sub(first) as usize).min(want - 1)]);
                add(out, side, scratch, gain);
            }
            pieces.resampler.advance(frames);
            // Pieces wholly behind the play position leave.
            while pieces.queue.front().is_some_and(|(start, p)| start + p.frames() + 1 < pieces.resampler.position) {
                pieces.queue.pop_front();
            }
        }
    }
    if let Ok(mut guard) = STING.try_lock() {
        if let Some((sting, resampler, sting_gain)) = guard.as_mut() {
            resampler.set_ratio(ratio(sting.pcm.rate, 1.0));
            let first = resampler.position.saturating_sub(WINDOW_EDGE as u64);
            let want = ((frames as u64 * u64::from(sting.pcm.rate) / 48_000) as usize + 2 * WINDOW_EDGE).min(WINDOW);
            for side in 0..2 {
                let mut window = [0.0f32; WINDOW];
                sting.read(side, 0, first, &mut window[..want]);
                resampler.render(scratch, |i| window[(i.saturating_sub(first) as usize).min(want - 1)]);
                add(out, side, scratch, gain * *sting_gain);
            }
            resampler.advance(frames);
            if resampler.position >= sting.frames() {
                *guard = None;
            }
        }
    }
}
