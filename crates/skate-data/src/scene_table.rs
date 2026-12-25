//! The NIS scene table `data/scene/scene_000.bin` (miscboot.big; doc 43 "NIS scenes"): one record per in-engine
//! cutscene (lesson demos, story scenes) with its actors. Big-endian: a 16-byte header {tag, version, record count,
//! actor count}, 104-byte records, then 180-byte actors.

const RECORD: usize = 104;
const ACTOR: usize = 180;

/// The scene id retail keys the ICE camera block by (h = 0xFFFFFFFF; h = h * 33 + byte, case-sensitive).
pub fn scene_hash(name: &str) -> u32 {
    name.bytes().fold(0xFFFF_FFFF, |h: u32, c| h.wrapping_mul(33).wrapping_add(c as u32))
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneActor {
    /// The character key (`benny_fairfax`, `current_player`, `male_adult_1`).
    pub character: String,
    /// The character's source (`marquee`, `livingworld`).
    pub kind: String,
    /// The actor's clip, `scene/anim/<name>.abin`.
    pub clip: String,
}

impl SceneActor {
    /// The player's own character: drawn with the player's look.
    pub fn is_player(&self) -> bool {
        self.character == "current_player"
    }

    /// An object of the scene (a dumpster, the winners' podium): the living world's model, moved by its clip's hips.
    pub fn is_object(&self) -> bool {
        self.character.starts_with("zprop_")
    }

    /// A pro standing in a scene's background (`x_prop`; left out after the scene's first actor on the Vita, memory).
    pub fn is_background(&self) -> bool {
        self.character.ends_with("_prop")
    }

    /// The roster model this actor wears: the character's key.
    pub fn model_key(&self) -> &str {
        match self.character.strip_suffix("_prop").unwrap_or(&self.character) {
            // The one character whose roster key is not its recipe's name.
            "giovanni_reda" => "reda",
            key => key,
        }
    }
}

/// Phase 5 CN2 (Vita cut): at most this many actors besides the player are shown in a scene.
pub const MAX_CAST: usize = 3;

/// The record kind of the career's story scenes (`02_Reda_Passes_Baton`, `03_Reda_Leaves_Shingo`, `04_Meet_Photographers`).
const STORY_KIND: u32 = 0x12;

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    pub hash: u32,
    pub kind: u32,
    /// Record floats +8..+32; the last is the scene's length in seconds (tut_sksc_01: 22.3).
    pub floats: [f32; 7],
    pub actors: Vec<SceneActor>,
}

impl Scene {
    /// The actors the Vita shows: the player first (when the scene has them), then the first actor the
    /// roster has a model for and up to [`MAX_CAST`] - 1 others the
    /// roster has a model for (`has_model`), in the scene's order. Crowds, AI skaters and the pros standing in the
    /// background (`x_prop`) drop. The scene's objects come last.
    pub fn cast(&self, has_model: impl Fn(&str) -> bool) -> Vec<&SceneActor> {
        let mut cast: Vec<&SceneActor> = self.actors.iter().filter(|a| a.is_player()).take(1).collect();
        // The scene's first pro is its subject (Reynolds is `andrew_reynolds_prop` in his own intro); the later `x_prop`
        // actors stand in the background.
        let mut others = self.actors.iter().filter(|a| !a.is_player() && !a.is_object() && has_model(a.model_key()));
        cast.extend(others.next());
        // In the career's story scenes a `x_prop` is one of the talkers (Shingo in `02_Reda_Passes_Baton`).
        let story = self.kind >> 24 == STORY_KIND;
        cast.extend(others.filter(|a| story || !a.is_background()).take(MAX_CAST - 1));
        cast.extend(self.objects(&has_model));
        cast
    }

    /// The scene's objects the packs have a model for (`04_Meet_Photographers`: a dumpster, a garbage can, a picnic
    /// table and a rail that fall into the plaza).
    fn objects(&self, has_model: impl Fn(&str) -> bool) -> Vec<&SceneActor> {
        self.actors.iter().filter(|a| a.is_object() && has_model(a.model_key())).collect()
    }

    /// A win outro's cast (research b1082): the first actor, if `dynamic`, is the winner and wears the player's look
    /// (true: `cast[0]` is that actor), then up to `MAX_CAST` roster models.
    pub fn win_cast(&self, has_model: impl Fn(&str) -> bool) -> (Vec<&SceneActor>, bool) {
        match self.actors.first().filter(|a| a.kind == "dynamic" && !a.is_player()) {
            Some(winner) if !self.actors.iter().any(SceneActor::is_player) => {
                let others = self.actors.iter().skip(1).filter(|a| !a.is_object() && has_model(a.model_key())).take(MAX_CAST);
                (std::iter::once(winner).chain(others).chain(self.objects(&has_model)).collect(), true)
            }
            _ => (self.cast(has_model), false),
        }
    }

    /// A team intro's actors: its `dynamic` slots in order (three for the first team, three for the other; the sim says who
    /// stands in each).
    pub fn team_cast(&self) -> Vec<&SceneActor> {
        self.actors.iter().filter(|a| a.kind == "dynamic").collect()
    }

    /// A placed scene that stands on the ground (record byte +5, bit 0; the win and team scenes, the race ends): 8281EF88
    /// drops its place onto the ground before it starts (828600C0: a ray from 1 m above to 500 m below, 828230A8).
    pub fn on_ground(&self) -> bool {
        self.kind >> 16 & 1 != 0
    }

    pub fn length(&self) -> f32 {
        self.floats[6]
    }

    /// The scene's place in the map: floats 0..3 the origin, 3..6 its facing ((0, 0, -1) = unturned). The lesson
    /// demos are authored in map space (origin 0); 04_ProChallenge_ChrisCole sits at (-169.5, 30.6, 271.7).
    pub fn origin(&self) -> ([f32; 3], [f32; 3]) {
        ([self.floats[0], self.floats[1], self.floats[2]], [self.floats[3], self.floats[4], self.floats[5]])
    }
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn text(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    b[..end].iter().map(|&c| c as char).collect()
}

pub fn parse(b: &[u8]) -> Result<Vec<Scene>, String> {
    if b.len() < 16 {
        return Err("scene table: no header".into());
    }
    let (records, actors) = (u32_at(b, 8) as usize, u32_at(b, 12) as usize);
    let base = 16 + records * RECORD;
    if base + actors * ACTOR != b.len() {
        return Err(format!("scene table: {} bytes for {records} records and {actors} actors", b.len()));
    }
    let actor = |i: usize| {
        let a = &b[base + i * ACTOR..base + (i + 1) * ACTOR];
        SceneActor { character: text(&a[0..32]), kind: text(&a[32..48]), clip: text(&a[48..112]) }
    };
    (0..records).map(|r| {
        let o = 16 + r * RECORD;
        let name = text(&b[o + 40..o + RECORD]);
        let hash = u32_at(b, o);
        if hash != scene_hash(&name) {
            return Err(format!("scene table record {r} ({name}): hash {hash:#010x} is not the name's"));
        }
        let mut floats = [0.0; 7];
        for (i, f) in floats.iter_mut().enumerate() {
            *f = f32::from_bits(u32_at(b, o + 8 + i * 4));
        }
        let count = u16::from_be_bytes([b[o + 36], b[o + 37]]) as usize;
        let first = u16::from_be_bytes([b[o + 38], b[o + 39]]) as usize;
        if first + count > actors {
            return Err(format!("scene table record {r} ({name}): actors {first}+{count} past {actors}"));
        }
        Ok(Scene { name, hash, kind: u32_at(b, o + 4), floats, actors: (first..first + count).map(actor).collect() })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, length: f32, first: u16, count: u16) -> Vec<u8> {
        let mut r = Vec::new();
        r.extend(scene_hash(name).to_be_bytes());
        r.extend(0x1300_0000u32.to_be_bytes());
        for f in [0.0, 0.0, 0.0, 0.0, 0.0, -1.0, length] {
            r.extend(f32::to_bits(f).to_be_bytes());
        }
        r.extend(count.to_be_bytes());
        r.extend(first.to_be_bytes());
        let mut n = name.as_bytes().to_vec();
        n.resize(64, 0);
        r.extend(n);
        r
    }

    fn field(s: &str, len: usize) -> Vec<u8> {
        let mut v = s.as_bytes().to_vec();
        v.resize(len, 0);
        v
    }

    #[test]
    fn scene_hash_matches_the_ice_ids() {
        // Laptop job 3 (2026-11-06): tut_sksc_01's ICE block and the ViewScene block.
        assert_eq!(scene_hash("tut_sksc_01"), 0x210E_780F);
        assert_eq!(scene_hash("tut_sksc_02"), 0x210E_7810);
    }

    /// Data-gated: `SKATE3_SCENE_DIR=<install>/assets/private/hud/scene` (scene_000.bin, ice_000.bin, anim/).
    /// The highlight reel's scenes (research b1050): no actors, camera takes the reel places around the replayed
    /// skater. Data-gated like the test below.
    #[test]
    fn the_replay_scenes_carry_their_camera_takes() {
        let Some(dir) = std::env::var_os("SKATE3_SCENE_DIR").map(std::path::PathBuf::from) else { return };
        let scenes = parse(&std::fs::read(dir.join("scene_000.bin")).unwrap()).unwrap();
        let ice = std::fs::read(dir.join("ice_000.bin")).unwrap();
        let takes = |name: &str| {
            let s = scenes.iter().find(|s| s.name.eq_ignore_ascii_case(name)).unwrap();
            assert!(s.actors.is_empty(), "{name}");
            crate::ice_camera::scene_tracks(&ice, s.hash).unwrap()
        };
        let space = |t: &skate_core::camera_track::CameraTrack| (t.segments[0].eye_space.mode, t.segments[0].eye_space.avatar);
        let film = takes("film_generic");
        assert_eq!((film.len(), space(&film[0])), (1, (2, 4)), "at the skater's position");
        let generic = takes("highlight_generic");
        assert_eq!(generic.iter().map(space).collect::<Vec<_>>(), [(2, 4), (0, 1), (0, 1)], "three takes, two in the player's frame");
        assert_eq!(space(&takes("Replay_Film_Generic_Med")[0]).0, 3, "a located scene");
    }
    /// The photo NIS's shots (82849738 / 8285F220 count the take's FREEZE_CMD == 4 segments). Data-gated.
    #[test]
    fn the_photo_scenes_freeze_on_their_shots() {
        let Some(dir) = std::env::var_os("SKATE3_SCENE_DIR").map(std::path::PathBuf::from) else { return };
        let scenes = parse(&std::fs::read(dir.join("scene_000.bin")).unwrap()).unwrap();
        let ice = std::fs::read(dir.join("ice_000.bin")).unwrap();
        let shots = |name: &str| {
            let s = scenes.iter().find(|s| s.name == name).unwrap();
            crate::ice_camera::photo_shots(&ice, s.hash, s.length()).unwrap()
        };
        let mid = shots("photo_generic_mid");
        assert_eq!(mid.iter().map(Vec::len).collect::<Vec<_>>(), [8], "one take, eight shots");
        // Every point reads its own key time (82C87B28), the last too: eight shots about 1/3 s apart.
        assert!((mid[0][0] - 1.34).abs() < 0.01 && (mid[0][7] - 3.67).abs() < 0.01, "{mid:?}");
        assert!(mid[0].windows(2).all(|w| w[0] < w[1]));
        assert_eq!(shots("photo_generic_wide")[0].len(), 8);
        assert_eq!(shots("photo_anywhere")[0].len(), 7);
        assert_eq!(shots("photo_generic_seq_mid")[0].len(), 0, "the sequence scenes freeze with command 5");
        assert!(shots("photo_dwtn_05").iter().all(Vec::is_empty), "a photo intro has no shots");
        let s = scenes.iter().find(|s| s.name == "photo_generic_mid").unwrap();
        let points = crate::ice_camera::freeze_points(&ice, s.hash).unwrap();
        assert!(points[0].iter().all(|p| p.command == 4 && p.frames == 10 && p.hold_seconds() == Some(1.0 / 3.0)), "{points:?}");
        let colour = crate::ice_camera::take_colours(&ice, s.hash).unwrap();
        let c = colour[0];
        assert!(c.brightness.is_some_and(|[n, f]| n.abs() < 0.01 && f.abs() < 0.01), "{c:?}");
        assert!(c.contrast.is_some_and(|([n, _], _)| (n - 1.0).abs() < 0.01), "{c:?}");
        assert!(c.saturation.is_some_and(|s| s.abs() < 0.02), "the photo takes are neutral (within half a step of 11 / 256): {c:?}");
        if std::env::var_os("SKATE3_SCENE_DUMP").is_some() {
            for name in ["photo_generic_mid", "photo_anywhere", "photo_anywhere_located"] {
                let s = scenes.iter().find(|s| s.name == name).unwrap();
                for (i, t) in crate::ice_camera::scene_tracks(&ice, s.hash).unwrap().iter().enumerate() {
                    eprintln!("{name} take {i}: length {:.2}, spaces {:?}", t.length,
                        t.segments.iter().map(|g| (g.eye_space.mode, g.eye_space.avatar, g.look_space.mode, g.look_space.avatar)).collect::<Vec<_>>());
                    for k in t.keys.iter().step_by(4) {
                        eprintln!("   t {:.2} eye {:?} look {:?} lens {:.1}", k.time, k.eye, k.look, k.lens_mm);
                    }
                }
                for e in ["AVOID_STATIC_OBJECTS", "AVOID_DYNAMIC_OBJECTS", "PLAYER_SPACE_LOCK_TO_RENDER_OBJECT", "AVATAR_ORBIT", "BRIGHTNESS_OVERRIDE", "CONTRAST_OVERRIDE", "SATURATE_OVERRIDE", "RAWFOCUS_OVERRIDE", "LENS_OVERRIDE",
                    "BRIGHTNESS_NEAR", "CONTRAST_NEAR", "SATURATE_NEAR", "BLUR_INTENSITY"] {
                    let v = crate::ice_camera::raw_element(&ice, s.hash, e).unwrap();
                    eprintln!("{name} {e}: {:?}", v.iter().map(|t| &t.2).collect::<Vec<_>>());
                }
            }
        }
    }

    #[test]
    fn the_disc_table_parses() {
        let Some(dir) = std::env::var_os("SKATE3_SCENE_DIR").map(std::path::PathBuf::from) else { return };
        let scenes = parse(&std::fs::read(dir.join("scene_000.bin")).unwrap()).unwrap();
        assert_eq!(scenes.len(), 503);
        let tut = scenes.iter().find(|s| s.name == "tut_sksc_01").unwrap();
        assert_eq!(tut.actors[0].character, "benny_fairfax");
        assert_eq!(tut.actors[0].clip, "scene/anim/tut_sksc_011.abin");
        assert!((tut.length() - 22.3).abs() < 1e-3);
        // Its camera block and clip decode with the Trick Guide's readers.
        let tracks = crate::ice_camera::scene_tracks(&std::fs::read(dir.join("ice_000.bin")).unwrap(), tut.hash).unwrap();
        assert_eq!(tracks.len(), 5);
        let ice = std::fs::read(dir.join("ice_000.bin")).unwrap();
        let cuts = crate::ice_camera::scene_cuts(&ice, tut.hash).unwrap();
        assert_eq!(cuts.iter().map(|c| c.1).collect::<Vec<_>>(), [2, 3, 0, 0, 1]);
        assert!((cuts[0].0 - 0.56).abs() < 0.01 && (cuts[4].0 - 18.79).abs() < 0.01, "{cuts:?}");
        assert_eq!(crate::ice_camera::take_at(&cuts, 0.0), Some(2));
        assert_eq!(crate::ice_camera::take_at(&cuts, 20.0), Some(1));
        // The retail intro (RPCS3 footage 2026-11-16 11-13-28, 11:16.5 .. 11:29): five shots in ~11.4 s.
        let (shots, end) = crate::ice_camera::scene_edit(&ice, tut.hash).unwrap().unwrap();
        assert_eq!(shots.iter().map(|s| s.take).collect::<Vec<_>>(), [2, 3, 0, 0, 1]);
        let starts = [0.0, 4.857, 7.039, 8.723, 9.781];
        for (s, at) in shots.iter().zip(starts) {
            assert!((s.start - at).abs() < 0.01, "{shots:?}");
        }
        assert!((shots[4].source - 18.79).abs() < 0.01 && (end - 11.37).abs() < 0.01, "{shots:?} {end}");
        let clip = crate::scene_clip::SceneClip::parse(std::fs::read(dir.join("anim/tut_sksc_011.abin")).unwrap()).unwrap();
        eprintln!("tut_sksc_01: {} bones, {:.2} s at {} fps; tracks {:?}", clip.bone_names.len(), clip.duration(), clip.fps,
            tracks.iter().map(|t| t.length).collect::<Vec<_>>());
        if std::env::var_os("SKATE3_SCENE_DUMP").is_some() {
            let ice = std::fs::read(dir.join("ice_000.bin")).unwrap();
            for name in ["TAKE_START", "TAKE_NUMBER", "CONTAINS_SUBTAKE", "FISHEYE_HORIZONTAL", "FISHEYE_VERTICAL", "FISHEYE_MULTIPLIER", "FISHEYE_OVERRIDE"] {
                for (i, (pair, times, values)) in crate::ice_camera::raw_element(&ice, tut.hash, name).unwrap().into_iter().enumerate() {
                    eprintln!("{name} track {i}: group {pair:?} times {times:?} values {values:?}");
                }
            }
            for (i, t) in tracks.iter().enumerate() {
                eprintln!("track {i}: {} keys, spaces {:?}", t.keys.len(),
                    t.segments.iter().map(|s| (s.eye_space.mode, s.eye_space.avatar, s.look_space.mode, s.look_space.avatar)).collect::<Vec<_>>());
                for k in t.keys.iter().take(3) {
                    eprintln!("   t {:.2} eye {:?} look {:?} lens {:.1} dutch {:.3}", k.time, k.eye, k.look, k.lens_mm, k.dutch);
                }
            }
        }
    }

    #[test]
    fn records_and_actors_parse() {
        let mut b = Vec::new();
        for v in [u32::from_be_bytes(*b"scen"), 1, 2, 1] {
            b.extend(v.to_be_bytes());
        }
        b.extend(record("tut_sksc_01", 22.3, 0, 1));
        b.extend(record("tut_sksc_04", 13.0, 1, 0));
        b.extend(field("benny_fairfax", 32));
        b.extend(field("marquee", 16));
        b.extend(field("scene/anim/tut_sksc_011.abin", 64));
        b.extend(field("tut_sksc_01", 64));
        b.extend([0; 4]);
        let scenes = parse(&b).unwrap();
        assert_eq!(scenes.len(), 2);
        assert_eq!(scenes[0].name, "tut_sksc_01");
        assert!((scenes[0].length() - 22.3).abs() < 1e-5);
        assert_eq!(scenes[0].actors, [SceneActor { character: "benny_fairfax".into(), kind: "marquee".into(),
            clip: "scene/anim/tut_sksc_011.abin".into() }]);
        assert!(scenes[1].actors.is_empty());
        b.pop();
        assert!(parse(&b).is_err());
    }
}
