//! Saved settings: `ux0:data/SKATEVITA/settings.bin`, a small versioned
//! little-endian record. Unknown or damaged files fall back to the defaults.
use vita_platform::controls::{self, StickGain};

pub const PATH: &str = "ux0:data/SKATEVITA/settings.bin";
const MAGIC: &[u8; 8] = b"SKVSET19";
/// Version 18: no skater shadow byte (it comes last, after the gains).
const MAGIC_V18: &[u8; 8] = b"SKVSET18";
/// Version 17: no music fields.
const MAGIC_V17: &[u8; 8] = b"SKVSET17";
/// Version 16: no "all challenges open" byte.
const MAGIC_V16: &[u8; 8] = b"SKVSET16";
/// Version 15 (before the Camera Angle setting): the same record without its byte.
const MAGIC_V15: &[u8; 8] = b"SKVSET15";
const MAGIC_V14: &[u8; 8] = b"SKVSET14";
/// Version 13 (before the customisation's unlock-all setting): the same record without its byte.
const MAGIC_V13: &[u8; 8] = b"SKVSET13";
/// Version 12 (before the Object Dropper's "Free camera" setting): the same record without its byte.
const MAGIC_V12: &[u8; 8] = b"SKVSET12";
/// Version 11 (before the Object Dropper's "All objects" setting): the same record without its byte.
const MAGIC_V11: &[u8; 8] = b"SKVSET11";
/// Version 10 (before the units setting): the same record without its byte.
const MAGIC_V10: &[u8; 8] = b"SKVSET10";
/// Version 9 (before the minimap setting): the same record without its byte.
const MAGIC_V9: &[u8; 8] = b"SKVSET09";
/// Version 8: the same record; its pedestrians byte read as the new default (Off), since version 8
/// defaulted to Low, which DownTown's memory cannot hold beside traffic and NPC skaters.
const MAGIC_V8: &[u8; 8] = b"SKVSET08";
/// Version 7 (before the pedestrians setting): the same record without its byte.
const MAGIC_V7: &[u8; 8] = b"SKVSET07";
/// Version 6 (before the AI skaters setting): the same record without its byte.
const MAGIC_V6: &[u8; 8] = b"SKVSET06";
/// Version 5 (before the traffic setting): the same record without the traffic byte.
const MAGIC_V5: &[u8; 8] = b"SKVSET05";
/// Version 4 (before the audio setting): the same record without the audio byte.
const MAGIC_V4: &[u8; 8] = b"SKVSET04";
const MAGIC_V3: &[u8; 8] = b"SKVSET03";
/// Version 2 (before the manual meter): the same record without the meter byte.
const MAGIC_V2: &[u8; 8] = b"SKVSET02";
/// Version 1 (before the retail menus): the same record without the menu-style byte.
const MAGIC_V1: &[u8; 8] = b"SKVSET01";

/// The "My music" setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MyMusic {
    /// The player's songs with the soundtrack.
    #[default]
    Mixed,
    Only,
    Off,
}

impl MyMusic {
    pub const LABELS: [&'static str; 3] = ["With the game's songs", "Only my music", "Off"];
    #[cfg_attr(not(target_os = "vita"), allow(dead_code))]
    pub fn from_index(i: u8) -> Self {
        [Self::Mixed, Self::Only, Self::Off][usize::from(i.min(2))]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hardcore,
}
impl Difficulty {
    /// The stock physics mode key (skate-sim `difficulty.rs`).
    pub fn key(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Normal => "normal",
            Difficulty::Hardcore => "hardcore",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Normal => "Normal",
            Difficulty::Hardcore => "Hardcore",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Difficulty::Easy => Difficulty::Normal,
            Difficulty::Normal => Difficulty::Hardcore,
            Difficulty::Hardcore => Difficulty::Easy,
        }
    }
    fn code(self) -> u8 {
        self as u8
    }
    fn from_code(c: u8) -> Self {
        match c {
            0 => Difficulty::Easy,
            2 => Difficulty::Hardcore,
            _ => Difficulty::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub difficulty: Difficulty,
    pub controls: controls::Settings,
    /// Master volume 0..=10.
    pub volume: u8,
    /// Retail's Music Volume row, 0..=10 (Phase 5 C12; under the master volume).
    pub music_volume: u8,
    /// The Music Player's mode (`skate_core::music_player::MusicMode` code): a new profile's is 1, the interactive
    /// music. NOT PORTED YET: the zones (slice M2): until then it plays every song, shuffled.
    pub music_mode: u8,
    /// The soundtrack songs turned off in the Music Player, bit `id - 1` (0: every song on).
    pub music_off: u64,
    /// The player's own songs ([`MyMusic`]): 0 with the game's, 1 only them, 2 off.
    pub my_music: u8,
    /// FPS / tick-time overlay.
    pub debug_hud: bool,
    /// Last selected world (index into `packs::WORLDS`).
    pub world: u8,
    /// The retail crossbar for the main and pause menus (the plain menus when off or when
    /// the retail UI is unavailable); toggled with Select + Triangle on any menu.
    pub retail_menus: bool,
    /// The retail manual meter (the game's own crossbar has "Manual meter: On/Off"; off by default).
    pub manual_meter: bool,
    /// The retail trick analyzer (Learn > On Screen Help > Enable Trick Analyzer).
    pub trick_analyzer: bool,
    /// "Fast" physics: 25 solver iterations instead of retail's 50 (the Vita cannot run
    /// 50 within the 60 Hz tick everywhere; see `Session::set_solver_iterations`).
    pub fast_physics: bool,
    /// The retail board audio (sound.pak) instead of the procedural sounds. Without sound.pak
    /// the procedural sounds play whatever this says.
    pub retail_audio: bool,
    /// The traffic density, an index into `TRAFFIC` (Off, Low, Medium, Retail).
    pub traffic: u8,
    /// The ambient NPC skaters (retail three).
    pub ai_skaters: bool,
    /// The pedestrian density, an index into `PEDESTRIANS` (Off, Low, Medium, Retail).
    pub pedestrians: u8,
    /// The HUD minimap (Game Settings > Minimap; retail's default on, owner 2026-10-24).
    pub minimap: bool,
    /// Game Settings > Units: imperial (feet) instead of metric on the loading screen's Stats panel (retail's default
    /// metric).
    pub imperial: bool,
    /// Game Settings > Camera Angle: High instead of Low (retail settings +0xBC, 1 = High). A new settings file starts
    /// on Low like a new retail profile (`824FFAB0`); files from before the row keep High, the camera they always had.
    pub camera_high: bool,
    /// The Object Dropper's "All objects" (World > All objects): the catalogue lists every item anywhere, beyond retail's
    /// list for the world (owner 2026-10-29; off by default).
    pub dropper_all: bool,
    /// The Object Dropper's "Free camera" (World > Object Dropper: free camera): in the open world the camera moves with
    /// the cursor as in the park editor, instead of retail's camera that stands where it opens (owner 2026-11-01; off
    /// by default).
    pub dropper_free_camera: bool,
    /// The customisation's debug "unlock all" (Vita > Customisation: unlock all): retail's unlock-all byte of the unlock
    /// store (+0x24), every lock open and nothing new (owner decision 2 Nov: retail locks with a debug unlock-all; off
    /// by default).
    pub cac_unlock_all: bool,
    /// The dynamic props' sounds (impacts, rolling and sliding loops; Vita system settings > Prop sounds): on by
    /// default, off frees their voices and keeps their banks from loading.
    pub prop_sounds: bool,
    /// The skater's shadow on the ground (Vita system settings > Skater shadow): on by default.
    pub shadow: bool,
    /// The zombie cheat (Extras > Enter Cheat Code `zombie`): for the session only, never saved (retail keeps it on
    /// the simulation, not in the profile, b304).
    pub zombie: bool,
    /// The mini skaters and hoverboard codes: for the session, and off when Free Play ends (8278E270).
    pub body_cheats: crate::skin::BodyCheats,
}

/// The Pedestrians setting's choices: (label, density), retail's Free Play scale semantics
/// (the census area's cap x density; retail allows 31 peds).
pub const PEDESTRIANS: [(&str, f32); 4] = [("Off", 0.0), ("Low", 0.25), ("Medium", 0.5), ("Retail", 1.0)];
/// Off on the Vita: peds cost about 0.5 ms a tick each and 25-30 MB of data, and DownTown with
/// traffic and NPC skaters ran out of heap with them on the device; switchable in WORLD.
const PEDESTRIANS_DEFAULT: u8 = 0;
/// The peds at most under the zombie cheat (retail's pool is 31). NOT RETAIL: the Vita's frame time with angry peds
/// (device-tuned).
const ZOMBIE_PEDS: u32 = 8;
/// The called skaters (Call Skater) at most at once: retail allows 3, each one more NPC skater at about 1.4 ms a tick
/// in DownTown (owner, 2026-10-24).
pub const CALLED_SKATERS: u32 = 1;

/// The Traffic setting's choices: (label, density). The density scales each census area's
/// car cap as retail's Free Play traffic scale does (DownTown's is 30; at most 15 cars live).
pub const TRAFFIC: [(&str, f32); 4] = [("Off", 0.0), ("Low", 0.2), ("Medium", 0.4), ("Retail", 1.0)];
/// Medium: the Vita's tick is at its budget with 10-15 cars in DownTown.
const TRAFFIC_DEFAULT: u8 = 2;

impl Settings {
    /// The solve's constraint iterations for the physics setting.
    pub fn solver_iterations(&self) -> u32 {
        if self.fast_physics { 25 } else { 50 }
    }

    /// The Free Play options (FE 34) shown for these settings: the levels' densities.
    pub fn free_play(&self) -> skate_core::living_world::FreePlay {
        let level = |levels: &[(&str, f32)], i: u8| levels[usize::from(i).min(levels.len() - 1)].1;
        skate_core::living_world::FreePlay { traffic: level(&TRAFFIC, self.traffic), pedestrians: level(&PEDESTRIANS, self.pedestrians), ai_skaters: self.ai_skaters }
    }

    /// FE 34's values back: each density to the nearest of the Vita's levels (a tie to the lower: the levels are its
    /// budget). True when something changed.
    pub fn set_free_play(&mut self, values: skate_core::living_world::FreePlay) -> bool {
        let nearest = |levels: &[(&str, f32)], v: f32| {
            (0..levels.len()).fold(0, |best, i| if (levels[i].1 - v).abs() < (levels[best].1 - v).abs() - 1e-4 { i } else { best }) as u8
        };
        let before = (self.traffic, self.pedestrians, self.ai_skaters);
        self.traffic = nearest(&TRAFFIC, values.traffic);
        self.pedestrians = nearest(&PEDESTRIANS, values.pedestrians);
        self.ai_skaters = values.ai_skaters;
        before != (self.traffic, self.pedestrians, self.ai_skaters)
    }

    /// The cheat codes in effect.
    pub fn cheats_on(&self) -> Vec<&'static str> {
        use skate_core::cheats;
        [(self.zombie, cheats::ZOMBIE), (self.body_cheats.mini, cheats::MINISKATERS), (self.body_cheats.hover, cheats::MCFLY)]
            .into_iter()
            .filter_map(|(on, id)| on.then_some(id))
            .collect()
    }

    /// The living world's settings from the menu (traffic on with its density; peds and NPC
    /// skaters are not ported yet).
    pub fn living(&self) -> skate_sim::LivingWorldSettings {
        let (_, density) = TRAFFIC[usize::from(self.traffic).min(TRAFFIC.len() - 1)];
        let mut living = skate_sim::LivingWorldSettings::default();
        living.vehicles = skate_sim::KindSetting { enabled: density > 0.0, density };
        living.skaters.enabled = self.ai_skaters;
        let (_, peds) = PEDESTRIANS[usize::from(self.pedestrians).min(PEDESTRIANS.len() - 1)];
        living.pedestrians = skate_sim::KindSetting { enabled: peds > 0.0, density: peds };
        living.companion_slots = Some(CALLED_SKATERS);
        // The zombie cheat: peds whatever the setting (retail ignores the density then), bounded by the Vita's pool;
        // the sim drops the traffic and the NPC skaters itself.
        if self.zombie {
            living.zombie = true;
            living.pedestrians.enabled = true;
            living.ped_pool = Some(ZOMBIE_PEDS);
        }
        living
    }

    pub fn pedestrians_label(&self) -> &'static str {
        PEDESTRIANS[usize::from(self.pedestrians).min(PEDESTRIANS.len() - 1)].0
    }

    pub fn traffic_label(&self) -> &'static str {
        TRAFFIC[usize::from(self.traffic).min(TRAFFIC.len() - 1)].0
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Normal,
            controls: controls::Settings::default(),
            volume: 8,
            music_volume: 10,
            music_mode: 1,
            music_off: 0,
            my_music: 0,
            debug_hud: false,
            world: 3, // BlackBoxPark
            retail_menus: true,
            manual_meter: false,
            trick_analyzer: false,
            fast_physics: true,
            retail_audio: true,
            traffic: TRAFFIC_DEFAULT,
            ai_skaters: true,
            pedestrians: PEDESTRIANS_DEFAULT,
            minimap: true,
            imperial: false,
            camera_high: false,
            dropper_all: false,
            dropper_free_camera: false,
            cac_unlock_all: false,
            prop_sounds: true,
            shadow: true,
            zombie: false,
            body_cheats: Default::default(),
        }
    }
}

impl Settings {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = MAGIC.to_vec();
        let c = &self.controls;
        b.extend_from_slice(&[
            self.difficulty.code(),
            u8::from(c.rear_touch_bumpers),
            u8::from(c.dpad_bumpers),
            u8::from(c.front_touch_thumbs),
            self.volume,
            u8::from(self.debug_hud),
            self.world,
            u8::from(self.retail_menus),
            u8::from(self.manual_meter),
            u8::from(self.trick_analyzer),
            u8::from(self.fast_physics),
            u8::from(self.retail_audio),
            self.traffic,
            u8::from(self.ai_skaters),
            self.pedestrians,
            u8::from(self.minimap),
            u8::from(self.imperial),
            u8::from(self.dropper_all),
            u8::from(self.dropper_free_camera),
            u8::from(self.cac_unlock_all),
            u8::from(self.prop_sounds),
            u8::from(self.camera_high),
            // Was "all challenges open", 0 or 1 (removed 24 Dec: the career alone opens challenges); now My music: 0, 2 or 3.
            if self.my_music == 0 { 0 } else { self.my_music.min(2) + 1 },
            self.music_volume,
            self.music_mode,
        ]);
        b.extend_from_slice(&self.music_off.to_le_bytes());
        for g in [c.left_gain.x, c.left_gain.y, c.right_gain.x, c.right_gain.y] {
            b.extend_from_slice(&g.to_le_bytes());
        }
        b.push(u8::from(self.shadow));
        b
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        // Version 2 has one more byte (the menu style) after the seven of version 1, version 3
        // two more (the manual meter, the trick analyzer), version 4 another (fast physics),
        // version 5 another (retail audio), version 6 another (traffic), version 7 (AI skaters), 8 / 9
        // (pedestrians), 10 (minimap), 11 (units), 12 (All objects), 13 (Free camera) 14 (customisation unlock-all), 15 (prop sounds), 16 (Camera Angle) and 17 (all challenges open, removed since: its byte is My music) another each; the gains follow. Older files
        // read as the defaults.
        let v1 = b.len() == 8 + 7 + 16 && &b[..8] == MAGIC_V1;
        let v2 = b.len() == 8 + 8 + 16 && &b[..8] == MAGIC_V2;
        let v3 = b.len() == 8 + 10 + 16 && &b[..8] == MAGIC_V3;
        let v4 = b.len() == 8 + 11 + 16 && &b[..8] == MAGIC_V4;
        let v5 = b.len() == 8 + 12 + 16 && &b[..8] == MAGIC_V5;
        let v6 = b.len() == 8 + 13 + 16 && &b[..8] == MAGIC_V6;
        let v7 = b.len() == 8 + 14 + 16 && &b[..8] == MAGIC_V7;
        let v8 = b.len() == 8 + 15 + 16 && &b[..8] == MAGIC_V8;
        let v9 = b.len() == 8 + 15 + 16 && &b[..8] == MAGIC_V9;
        let v10 = b.len() == 8 + 16 + 16 && &b[..8] == MAGIC_V10;
        let v11 = b.len() == 8 + 17 + 16 && &b[..8] == MAGIC_V11;
        let v12 = b.len() == 8 + 18 + 16 && &b[..8] == MAGIC_V12;
        let v13 = b.len() == 8 + 19 + 16 && &b[..8] == MAGIC_V13;
        let v14 = b.len() == 8 + 20 + 16 && &b[..8] == MAGIC_V14;
        let v15 = b.len() == 8 + 21 + 16 && &b[..8] == MAGIC_V15;
        let v16 = b.len() == 8 + 22 + 16 && &b[..8] == MAGIC_V16;
        let v17 = b.len() == 8 + 23 + 16 && &b[..8] == MAGIC_V17;
        let v19 = b.len() == 8 + 33 + 16 + 1 && &b[..8] == MAGIC;
        // Version 19 only adds the last byte.
        let v18 = v19 || (b.len() == 8 + 33 + 16 && &b[..8] == MAGIC_V18);
        if !v1 && !v2 && !v3 && !v4 && !v5 && !v6 && !v7 && !v8 && !v9 && !v10 && !v11 && !v12 && !v13 && !v14 && !v15 && !v16 && !v17 && !v18 {
            return None;
        }
        let shift = if v1 {
            0
        } else if v2 {
            1
        } else if v3 {
            3
        } else if v4 {
            4
        } else if v5 {
            5
        } else if v6 {
            6
        } else if v7 {
            7
        } else if v8 || v9 {
            8
        } else if v10 {
            9
        } else if v11 {
            10
        } else if v12 {
            11
        } else if v13 {
            12
        } else if v14 {
            13
        } else if v15 {
            14
        } else if v16 {
            15
        } else if v17 {
            16
        } else {
            26
        };
        let f = |at: usize| f32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let gain = |v: f32| if v.is_finite() && (0.5..=2.0).contains(&v) { v } else { 1.0 };
        Some(Self {
            difficulty: Difficulty::from_code(b[8]),
            controls: controls::Settings {
                rear_touch_bumpers: b[9] != 0,
                dpad_bumpers: b[10] != 0,
                front_touch_thumbs: b[11] != 0,
                left_gain: StickGain { x: gain(f(15 + shift)), y: gain(f(19 + shift)) },
                right_gain: StickGain { x: gain(f(23 + shift)), y: gain(f(27 + shift)) },
            },
            volume: b[12].min(10),
            debug_hud: b[13] != 0,
            world: b[14],
            // Version 1 files carry no menu style: the default (retail).
            retail_menus: if v1 { true } else { b[15] != 0 },
            manual_meter: !v1 && !v2 && b[16] != 0,
            trick_analyzer: !v1 && !v2 && b[17] != 0,
            fast_physics: v1 || v2 || v3 || b[18] != 0,
            // Files from before the setting existed read as the default (retail).
            retail_audio: v1 || v2 || v3 || v4 || b[19] != 0,
            traffic: if v1 || v2 || v3 || v4 || v5 { TRAFFIC_DEFAULT } else { b[20].min(TRAFFIC.len() as u8 - 1) },
            ai_skaters: v1 || v2 || v3 || v4 || v5 || v6 || b[21] != 0,
            pedestrians: if v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 { PEDESTRIANS_DEFAULT } else { b[22].min(PEDESTRIANS.len() as u8 - 1) },
            minimap: v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 || v9 || b[23] != 0,
            imperial: !(v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 || v9 || v10) && b[24] != 0,
            dropper_all: !(v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 || v9 || v10 || v11) && b[25] != 0,
            dropper_free_camera: !(v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 || v9 || v10 || v11 || v12) && b[26] != 0,
            cac_unlock_all: !(v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 || v9 || v10 || v11 || v12 || v13) && b[27] != 0,
            prop_sounds: v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 || v9 || v10 || v11 || v12 || v13 || v14 || b[28] != 0,
            camera_high: v1 || v2 || v3 || v4 || v5 || v6 || v7 || v8 || v9 || v10 || v11 || v12 || v13 || v14 || v15 || b[29] != 0,
            music_volume: if v18 { b[31].min(10) } else { 10 },
            music_mode: if v18 { b[32].min(2) } else { 1 },
            music_off: if v18 { u64::from_le_bytes(b[33..41].try_into().unwrap()) } else { 0 },
            my_music: if v18 { b[30].saturating_sub(1).min(2) } else { 0 },
            shadow: !v19 || b[57] != 0,
            zombie: false,
            body_cheats: Default::default(),
        })
    }

    pub fn load() -> Self {
        std::fs::read(PATH).ok().and_then(|b| Self::decode(&b)).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all("ux0:data/SKATEVITA");
        if let Err(e) = std::fs::write(PATH, self.encode()) {
            println!("settings not saved: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_reject_damage() {
        let mut s = Settings::default();
        s.difficulty = Difficulty::Hardcore;
        s.controls.dpad_bumpers = true;
        s.controls.left_gain.y = 1.1;
        s.volume = 3;
        s.music_volume = 4;
        s.music_mode = 2;
        s.music_off = 1 << 45 | 5;
        s.my_music = 2;
        assert_eq!(Settings::decode(&s.encode()), Some(s.clone()));
        // A version 18 file (no shadow byte) loads with the shadow on; version 19 keeps it off.
        s.shadow = false;
        assert_eq!(Settings::decode(&s.encode()), Some(s.clone()));
        let mut v18 = b"SKVSET18".to_vec();
        v18.extend_from_slice(&s.encode()[8..8 + 49]);
        s.shadow = true;
        assert_eq!(Settings::decode(&v18), Some(s.clone()));
        s.my_music = 1;
        s.world = 6;
        s.retail_menus = false;
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 1 file (no menu-style byte) still loads, with the default for it.
        let mut v1 = b"SKVSET01".to_vec();
        v1.extend_from_slice(&s.encode()[8..8 + 7]);
        v1.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v1).unwrap();
        assert!(loaded.retail_menus && !loaded.manual_meter);
        assert_eq!((loaded.volume, loaded.world, loaded.controls.left_gain.y), (3, 6, 1.1));
        // A version 2 file (no meter byte) loads with the meter off.
        let mut v2 = b"SKVSET02".to_vec();
        v2.extend_from_slice(&s.encode()[8..8 + 8]);
        v2.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v2).unwrap();
        assert!(!loaded.retail_menus && !loaded.manual_meter);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        s.manual_meter = true;
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 3 file (no physics byte) loads with fast physics.
        let mut v3 = b"SKVSET03".to_vec();
        v3.extend_from_slice(&s.encode()[8..8 + 10]);
        v3.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v3).unwrap();
        assert!(loaded.fast_physics && loaded.manual_meter);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        s.fast_physics = false;
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 4 file (no audio byte) loads with the default, the retail audio.
        s.retail_audio = false;
        let mut v4 = b"SKVSET04".to_vec();
        v4.extend_from_slice(&s.encode()[8..8 + 11]);
        v4.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v4).unwrap();
        assert!(loaded.retail_audio && !loaded.fast_physics);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        s.retail_audio = true;
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 5 file (no traffic byte) loads with the default density.
        s.traffic = 3;
        let mut v5 = b"SKVSET05".to_vec();
        v5.extend_from_slice(&s.encode()[8..8 + 12]);
        v5.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v5).unwrap();
        assert_eq!((loaded.traffic, loaded.controls.left_gain.y), (TRAFFIC_DEFAULT, 1.1));
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 6 file (no AI skaters byte) loads with them on.
        s.ai_skaters = false;
        let mut v6 = b"SKVSET06".to_vec();
        v6.extend_from_slice(&s.encode()[8..8 + 13]);
        v6.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v6).unwrap();
        assert!(loaded.ai_skaters && loaded.traffic == 3);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 7 file (no pedestrians byte) loads with the default density.
        s.pedestrians = 3;
        let mut v7 = b"SKVSET07".to_vec();
        v7.extend_from_slice(&s.encode()[8..8 + 14]);
        v7.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v7).unwrap();
        assert_eq!(loaded.pedestrians, PEDESTRIANS_DEFAULT);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 9 file (no minimap byte) loads with the minimap on.
        s.minimap = false;
        let mut v9 = b"SKVSET09".to_vec();
        v9.extend_from_slice(&s.encode()[8..8 + 15]);
        v9.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v9).unwrap();
        assert!(loaded.minimap && loaded.pedestrians == 3);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 10 file (no units byte) loads metric.
        s.imperial = true;
        let mut v10 = b"SKVSET10".to_vec();
        v10.extend_from_slice(&s.encode()[8..8 + 16]);
        v10.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v10).unwrap();
        assert!(!loaded.imperial && !loaded.minimap);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 11 file (no All objects byte) loads with it off.
        s.dropper_all = true;
        let mut v11 = b"SKVSET11".to_vec();
        v11.extend_from_slice(&s.encode()[8..8 + 17]);
        v11.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v11).unwrap();
        assert!(loaded.imperial && !loaded.dropper_all);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 12 file (no Free camera byte) loads with it off.
        s.dropper_free_camera = true;
        let mut v12 = b"SKVSET12".to_vec();
        v12.extend_from_slice(&s.encode()[8..8 + 18]);
        v12.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v12).unwrap();
        assert!(loaded.dropper_all && !loaded.dropper_free_camera);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 13 file (no customisation unlock-all byte) loads with it off.
        s.dropper_free_camera = true;
        s.cac_unlock_all = true;
        let mut v13 = b"SKVSET13".to_vec();
        v13.extend_from_slice(&s.encode()[8..8 + 19]);
        v13.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v13).unwrap();
        assert!(loaded.dropper_free_camera && !loaded.cac_unlock_all);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        assert_eq!(Settings::decode(&s.encode()), Some(s));
        // A version 14 file (no prop sounds byte) loads with them on; the setting round-trips.
        s.prop_sounds = false;
        let mut v14 = b"SKVSET14".to_vec();
        v14.extend_from_slice(&s.encode()[8..8 + 20]);
        v14.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v14).unwrap();
        assert!(loaded.prop_sounds && loaded.cac_unlock_all);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        assert!(!Settings::decode(&s.encode()).unwrap().prop_sounds);
        s.prop_sounds = true;
        // A new settings file starts on the Low camera (a new retail profile); a version 15 file (no Camera Angle byte)
        // keeps High, the camera the game had before the row.
        assert!(!Settings::default().camera_high);
        let mut v15 = b"SKVSET15".to_vec();
        v15.extend_from_slice(&s.encode()[8..8 + 21]);
        v15.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v15).unwrap();
        assert!(loaded.camera_high && loaded.prop_sounds);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        s.camera_high = true;
        assert_eq!(Settings::decode(&s.encode()), Some(s.clone()));
        s.camera_high = false;
        assert_eq!(Settings::decode(&s.encode()), Some(s.clone()));
        // A file with the removed "all challenges open" on loads as one that never set My music.
        let mut opened = s.encode();
        opened[30] = 1;
        assert_eq!(Settings::decode(&opened), Some(Settings { my_music: 0, ..s.clone() }));
        // A version 16 file has no such byte.
        let mut v16 = b"SKVSET16".to_vec();
        v16.extend_from_slice(&s.encode()[8..8 + 22]);
        v16.extend_from_slice(&s.encode()[8 + 33..8 + 49]);
        let loaded = Settings::decode(&v16).unwrap();
        assert!(!loaded.camera_high);
        assert_eq!(loaded.controls.left_gain.y, 1.1);
        assert_eq!(Settings::decode(&s.encode()), Some(s.clone()));
        assert_eq!(Settings::decode(b"garbage"), None);
        let mut bad = s.encode();
        bad[31..35].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(Settings::decode(&bad).unwrap().controls.left_gain.x, 1.0);
    }

    /// FE 34 opens on the levels' densities; its tenths go back to the nearest level, a tie to the lower.
    #[test]
    fn free_play_values_map_to_the_nearest_level() {
        let mut s = Settings::default();
        s.traffic = 1;
        let v = s.free_play();
        assert_eq!((v.traffic, v.pedestrians), (TRAFFIC[1].1, PEDESTRIANS[usize::from(s.pedestrians)].1));
        let fp = |traffic, pedestrians| skate_core::living_world::FreePlay { traffic, pedestrians, ai_skaters: false };
        assert!(s.set_free_play(fp(0.3, 0.6)));
        assert_eq!((s.traffic, s.pedestrians, s.ai_skaters), (1, 2, false));
        s.set_free_play(fp(0.7, 0.75));
        assert_eq!((s.traffic, s.pedestrians), (2, 2), "ties go to the lower level");
        s.set_free_play(fp(0.8, 1.0));
        assert_eq!((s.traffic, s.pedestrians), (3, 3));
        assert!(!s.set_free_play(fp(0.9, 1.0)));
    }
}
