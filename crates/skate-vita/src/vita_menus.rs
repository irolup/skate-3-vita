//! R2c: the Vita's pause menu on the retail front end. Retail's free skate menu (mode `FreePlay`) keeps its four
//! tabs and their retail rows (the ones the Vita cannot run yet, such as Resume Career, stay greyed; online and music
//! leave it); the Vita's own rows join them: controls and stick calibration in Learn, quit at the end of
//! Options, and the Replay Editor lists the instant replay and the saved replays. The parks, districts and Skate
//! School are reached through the Challenge Map (the Vita's main menu keeps its own world lists). Game Settings keeps
//! retail's screens (Difficulty and the effects volume are the Vita's; the rows with no Vita equivalent stay greyed,
//! as the registry leaves rows without a binding) and gains three screens for the Vita's own settings: its controls,
//! the living world and the system.
use skate_core::menu_values::{number, ValueRule};
use skate_core::menus::SettingValue;
use skate_core::menus::{Rule, Condition, Cmp, 
    EntryRef, Handler, Icon, Item, Link, MenuContext, MenuRegistry, Owner, Setting, Tab, ValueHook, Widget,
};
use skate_ui::fe::crossbar_host::{sub_option_facts, SubOptionRow};
use skate_ui::fe::menu_stage::Customize;

use crate::settings::{Difficulty, Settings, PEDESTRIANS, TRAFFIC};

/// The registry owner of everything this module adds.
const OWNER: &str = "vita";
/// Retail's career pause menu (mode word `0x830B7AE8` 1) and its free skate one (3), picked by 8261B1F0; each has a
/// variant for a skate.park (its Create tab has Save Park).
const CAREER_MODE: &str = "Career";
const CAREER_PARK_MODE: &str = "CareerPark";
const MODE: &str = "FreePlay";
const PARK_MODE: &str = "FreePlayPark";
/// The Vita's main menu: a mode of the same crossbar.
const MAIN_MODE: &str = "VitaMain";

/// Sub-option lists of the Vita's items (after retail's kinds).
pub const PARKS_KIND: usize = 40;
pub const DISTRICTS_KIND: usize = 41;
pub const TRAINING_KIND: usize = 42;
pub const REPLAY_KIND: usize = 43;
/// The crossbar's sub-option column has six rows (`crossbar_host::MAX_SUB_OPTIONS`).
const COLUMN: usize = 6;

const SKATE: &str = "VitaSkate";
const RESPAWN: &str = "VitaRespawn";
const PARKS: &str = "VitaParks";
const DISTRICTS: &str = "VitaDistricts";
const TRAINING: &str = "VitaTraining";
const MAIN_MENU: &str = "VitaMainMenu";
const QUIT: &str = "VitaQuit";
/// Phase 5 C11f F4 (owner's ask, not retail: retail starts a career over with a new profile): clears the career and runs
/// the boot flow again, after a warning.
const NEW_CAREER: &str = "VitaNewCareer";
const CONTROLS: &str = "VitaControls";
const CALIBRATION: &str = "VitaCalibration";
const REPLAY: &str = "ReplayEditor";
/// Retail's Save Park (crossbar item 0x12, flow message 0x78): the keyboard for the name, then the park saved.
const SAVE_PARK: &str = "SavePark";
/// Retail's skate.Park (item 5, sub option kind 0): New Park, My Parks, Community Parks (the tutorial row hidden,
/// `sub_option_counts`).
const ENTER_SKATE_PARK: &str = "EnterSkatePark";
const ON_SCREEN_HELP: &str = "OnScreenHelp";
/// Retail's items: the stage gives them their engine handlers when their data and movies are there (greyed
/// otherwise).
const TRICK_GUIDE: &str = "TrickGuide";
const CHALLENGE_MAP: &str = "ChallengeMap";
const GAME_SETTINGS: &str = "GameSettings";
const EXTRAS: &str = "Extras";
/// Retail's Music Player (FE 26), after Game Settings as retail has it; greyed without the movie or the song names.
const MUSIC_PLAYER: &str = "MusicPlayer";
const SKATE_PROFILE: &str = "SkateProfileOffline";
/// Free Play's way back to the career (82708308).
const RESUME_CAREER: &str = "ResumeCareer";
/// Retail's pause items of a running challenge (its tables name them; the game places them at run time).
const RESTART_CHALLENGE: &str = "RestartChallenge";
const QUIT_CHALLENGE: &str = "QuitChallenge";
/// 1 while a challenge runs.
pub const CHALLENGE_RUNNING: &str = "challenge_running";
/// The career menu's Free Play row, and the Free Play menu's (both open the skater list, FE 62).
const FREE_PLAY: &str = "SoloFreeskate";
const FREE_PLAY_OPTIONS: &str = "SoloFreeskateOptions";
const SKATE_WITH: &str = "SkateWith";
/// Retail's row of the career's team screens (the only way to the customisation): here it opens FE 15 directly.
const MY_CAREER_TEAM: &str = "MyCareerTeam";

const DIFFICULTY: &str = "ID_GAMESETTINGS_DIFFICULTY_OPTIONS";
const SFX_VOLUME: &str = "ID_GAMESETTINGS_SFXVOLUME";
const MUSIC_VOLUME: &str = "ID_GAMESETTINGS_MUSICVOLUME";
/// Retail's Minimap row (settings +158, default on): the HUD minimap (retail_hud.rs).
const MINIMAP: &str = "ID_GAMESETTINGS_MINIMAP_TOGGLE";
/// Retail's Units row (default metric): the loading screen's Stats panel distances.
const UNITS: &str = "ID_GAMESETTINGS_UNITS_TOGGLE";
/// Retail's Camera Angle row (settings +0xBC: 0 Low, 1 High; new profile Low, `824FFAB0`).
const CAMERA: &str = "ID_GAMESETTINGS_CAMERA_ANGLE_TOGGLE";
/// The player's own songs, under the Music Volume (ours).
const MY_MUSIC: &str = "VITA_MY_MUSIC";
const REAR_TOUCH: &str = "VITA_REAR_TOUCH";
const DPAD_BUMPERS: &str = "VITA_DPAD_BUMPERS";
const FRONT_TOUCH: &str = "VITA_FRONT_TOUCH";
const TRAFFIC_ROW: &str = "VITA_TRAFFIC";
const PEDESTRIANS_ROW: &str = "VITA_PEDESTRIANS";
const AI_SKATERS: &str = "VITA_AI_SKATERS";
/// The Object Dropper's "All objects": every catalogue item anywhere (ours, owner 2026-10-29).
const DROPPER_ALL: &str = "VITA_DROPPER_ALL";
const CAC_UNLOCK_ALL: &str = "VITA_CAC_UNLOCK_ALL";
/// The Object Dropper's "Free camera": the open world's camera moves with the cursor (ours, owner 2026-11-01).
const DROPPER_FREE_CAMERA: &str = "VITA_DROPPER_FREE_CAMERA";
const PHYSICS: &str = "VITA_PHYSICS";
const AUDIO: &str = "VITA_AUDIO";
const PROP_SOUNDS: &str = "VITA_PROP_SOUNDS";
const SHADOW: &str = "VITA_SHADOW";
const DEBUG_HUD: &str = "VITA_DEBUG_HUD";
const MENU_STYLE: &str = "VITA_MENU_STYLE";

/// The worlds the menu offers: (index into `packs::WORLDS`, label), per list.
#[derive(Clone, Debug, Default)]
pub struct Worlds {
    pub parks: Vec<(usize, &'static str)>,
    pub districts: Vec<(usize, &'static str)>,
    pub training: Vec<(usize, &'static str)>,
}

/// What a choice in the menu asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Main menu: skate the selected world.
    Skate,
    Respawn,
    /// Load and skate a world (index into `packs::WORLDS`).
    World(usize),
    MainMenu,
    Quit,
    Controls,
    Calibration,
    /// The instant replay (0) or the k-th saved replay.
    Replay(usize),
    TrickAnalyzer,
    ManualMeter,
    /// The running challenge: start it over, or leave it.
    RestartChallenge,
    QuitChallenge,
    /// Save the skate.park (Save Park).
    SavePark,
    /// skate.Park's rows: Park Setup, the saved parks.
    NewPark,
    /// My Career Team: the character customisation.
    /// My Career Team: the team screen (FE 67), whose Edit Skater opens the customisation.
    Team,
    MyParks,
    /// Resume Career: out of Free Play, as You.
    ResumeCareer,
    /// New Career (F4): the warning first, then the career cleared and the boot flow again.
    NewCareer,
}

fn row(labels: &[&str], helpers: &[&str]) -> SubOptionRow {
    SubOptionRow { labels: labels.iter().map(|l| (*l).to_owned()).collect(), helpers: helpers.iter().map(|h| (*h).to_owned()).collect() }
}

fn world_row(list: &[(usize, &str)], help: &str) -> SubOptionRow {
    let labels: Vec<&str> = list.iter().take(COLUMN).map(|(_, l)| *l).collect();
    row(&labels, &vec![help; labels.len()])
}

/// The menu structure: items, tabs, sub-option lists and the Vita's settings screens (before the registry).
pub fn customize(c: Customize, worlds: &Worlds) {
    let item = |id: &str, label: &str, icon: &str, help: &str, kind: i32| Item {
        id: id.into(),
        label: label.into(),
        icon: Icon::Retail(icon.into()),
        help: help.into(),
        sub_option_kind: kind,
    };
    c.data.items.extend([
        item(SKATE, "Skate", "freeskate", "Start skating.", -1),
        item(RESPAWN, "Respawn", "restart", "Back to this world's spawn point.", -1),
        item(PARKS, "Parks", "skatepark", "Load a skate park.", PARKS_KIND as i32),
        item(DISTRICTS, "Districts", "skatepark", "A campaign district, loaded in pieces while you skate.", DISTRICTS_KIND as i32),
        item(TRAINING, "Training", "skatepark", "Skate School, or the test course.", TRAINING_KIND as i32),
        item(MAIN_MENU, "Main menu", "quitsession", "Back to the main menu.", -1),
        item(QUIT, "Quit", "quit", "Leave the game.", -1),
        item(NEW_CAREER, "New Career", "restart", "Start over from the beginning. Your progress and unlocked items are lost.", -1),
        item(CONTROLS, "Controls", "trickguide", "Which button does what on the Vita.", -1),
        item(CALIBRATION, "Stick calibration", "onscreenhelp", "Check that both sticks reach every direction.", -1),
    ]);
    if let Some(replay) = c.data.items.iter_mut().find(|i| i.id == REPLAY) {
        replay.sub_option_kind = REPLAY_KIND as i32;
    }
    // Retail's tabs, with the Vita's rows (the others leave this mode).
    if let Some(mode) = c.data.modes.iter_mut().find(|m| m.key == MODE) {
        let rows = |category: &str, career: bool| -> Vec<String> {
            match category {
                // Retail's rows (the parks, districts and Skate School are Challenge Map locations; the session marker
                // stands in for Respawn), quit at the end of Options (user 2026-10-23; the start-up menu is not reached
                // from here: the Challenge Map has every world).
                "SinglePlayer" if career => vec![RESTART_CHALLENGE, QUIT_CHALLENGE, CHALLENGE_MAP, MY_CAREER_TEAM, SKATE_PROFILE, SKATE_WITH, FREE_PLAY],
                "SinglePlayer" => vec![CHALLENGE_MAP, RESUME_CAREER, FREE_PLAY_OPTIONS, SKATE_WITH, SKATE_PROFILE],
                "Create" => vec![REPLAY, ENTER_SKATE_PARK],
                "Learn" => vec![TRICK_GUIDE, ON_SCREEN_HELP, CONTROLS, CALIBRATION],
                "Options" if career => vec![GAME_SETTINGS, MUSIC_PLAYER, EXTRAS, NEW_CAREER, QUIT],
                "Options" => vec![GAME_SETTINGS, MUSIC_PLAYER, EXTRAS, QUIT],
                _ => vec![],
            }
            .into_iter()
            .map(String::from)
            .collect()
        };
        let tabs = |career: bool| -> Vec<Tab> {
            mode.tabs.iter().map(|t| Tab { category: t.category.clone(), items: rows(&t.category, career) }).filter(|t| !t.items.is_empty()).collect()
        };
        let (career_tabs, free_tabs) = (tabs(true), tabs(false));
        mode.tabs = free_tabs;
        // In a skate.park (retail FreePlayPark): the same tabs, Save Park first in Create.
        let park_tabs = |tabs: &[Tab]| -> Vec<Tab> { tabs
            .iter()
            .map(|t| {
                let mut items = t.items.clone();
                if t.category == "Create" {
                    // Retail FreePlayPark's order: Save Park, skate.Park, then the replay.
                    items = vec![SAVE_PARK.to_owned(), ENTER_SKATE_PARK.to_owned(), REPLAY.to_owned()];
                }
                Tab { category: t.category.clone(), items }
            })
            .collect() };
        let new_mode = |key: &str, title: &str, tabs: Vec<Tab>| skate_core::menus::Mode { key: key.into(), title: title.into(), slots: mode.slots, tabs };
        const CAREER_TITLE: &str = "ID_CROSSBAR_SINGLE_PLAYER_MODE_TITLE";
        let others = [
            new_mode(PARK_MODE, &mode.title, park_tabs(&mode.tabs)),
            new_mode(CAREER_PARK_MODE, CAREER_TITLE, park_tabs(&career_tabs)),
            new_mode(CAREER_MODE, CAREER_TITLE, career_tabs.clone()),
        ];
        // The main menu: the same tabs without what needs a session (respawn, the replay, the main menu itself).
        let main_rows = |category: &str| -> Vec<String> {
            match category {
                "SinglePlayer" => vec![SKATE, CHALLENGE_MAP, PARKS, DISTRICTS, TRAINING, QUIT],
                "Learn" => vec![TRICK_GUIDE, CONTROLS, CALIBRATION],
                "Options" => vec![GAME_SETTINGS],
                _ => vec![],
            }
            .into_iter()
            .map(String::from)
            .collect()
        };
        let main = skate_core::menus::Mode {
            key: MAIN_MODE.into(),
            title: "Skate Vita".into(),
            slots: mode.slots,
            tabs: mode.tabs.iter().map(|t| Tab { category: t.category.clone(), items: main_rows(&t.category) }).filter(|t| !t.items.is_empty()).collect(),
        };
        c.data.modes.push(main);
        c.data.modes.retain(|m| others.iter().all(|o| o.key != m.key));
        c.data.modes.extend(others);
    }
    let sub = &mut *c.sub_options;
    if sub.len() <= REPLAY_KIND {
        sub.resize_with(REPLAY_KIND + 1, || row(&[], &[]));
    }
    sub[PARKS_KIND] = world_row(&worlds.parks, "Loads the park and starts skating.");
    sub[DISTRICTS_KIND] = world_row(&worlds.districts, "Loads the district and starts skating.");
    sub[TRAINING_KIND] = world_row(&worlds.training, "Loads it and starts skating.");
    sub[REPLAY_KIND] = row(&["Instant replay"], &["The last minute of skating."]);
    // Game Settings: three screens for the Vita's own settings, linked from the main list (screens 0 and 1).
    let setting = |id: &str, label: &str, widget: Widget| Setting { id: id.into(), label: label.into(), widget, link: None };
    let screens: [(&str, &str, Vec<Setting>); 3] = [
        (
            "VITA_CONTROL_SETTINGS",
            "Vita controls",
            vec![
                setting(REAR_TOUCH, "Rear touch as LB / RB", Widget::Selector),
                setting(DPAD_BUMPERS, "D-pad left / right as LB / RB", Widget::Selector),
                setting(FRONT_TOUCH, "Front touch as L3 / R3", Widget::Selector),
            ],
        ),
        (
            "VITA_WORLD_SETTINGS",
            "World",
            vec![
                setting(TRAFFIC_ROW, "Traffic", Widget::Selector),
                setting(PEDESTRIANS_ROW, "Pedestrians", Widget::Selector),
                setting(AI_SKATERS, "AI skaters", Widget::Selector),
                setting(PHYSICS, "Physics", Widget::Selector),
                setting(DROPPER_ALL, "Object Dropper: all objects", Widget::Selector),
                setting(DROPPER_FREE_CAMERA, "Object Dropper: free camera", Widget::Selector),
                setting(CAC_UNLOCK_ALL, "Customisation: unlock all", Widget::Selector),
            ],
        ),
        (
            "VITA_SYSTEM_SETTINGS",
            "Vita system",
            vec![
                setting(AUDIO, "Board sounds", Widget::Selector),
                setting(PROP_SOUNDS, "Prop sounds", Widget::Selector),
                setting(SHADOW, "Skater shadow", Widget::Selector),
                setting(DEBUG_HUD, "Debug overlay", Widget::Selector),
                setting(MENU_STYLE, "Menu style", Widget::Selector),
            ],
        ),
    ];
    // My music goes right under the Music Volume (retail's Audio screen).
    if c.data.screens.iter().any(|s| s.iter().any(|r| r == MUSIC_VOLUME)) {
        c.data.settings.push(setting(MY_MUSIC, "My music", Widget::Selector));
        for screen in c.data.screens.iter_mut() {
            if let Some(at) = screen.iter().position(|r| r == MUSIC_VOLUME) {
                screen.insert(at + 1, MY_MUSIC.into());
            }
        }
    }
    for (link, title, rows) in screens {
        let screen = c.data.screens.len();
        c.data.screens.push(rows.iter().map(|r| r.id.clone()).collect());
        c.data.settings.extend(rows);
        c.data.settings.push(Setting { id: link.into(), label: title.into(), widget: Widget::Option, link: Some(Link::Screen(screen)) });
        for main in c.data.screens.iter_mut().take(2) {
            main.push(link.into());
        }
        if c.settings_titles.len() < screen {
            let filler = c.settings_titles.last().cloned().unwrap_or_default();
            c.settings_titles.resize(screen, filler);
        }
        c.settings_titles.push(title.into());
    }
}

fn owner() -> Owner {
    Owner::Engine(OWNER.into())
}

fn toggle() -> ValueRule {
    ValueRule::Toggle { labels: ["ID_COMMON_OFF".into(), "ID_COMMON_ON".into()] }
}

fn cycle(labels: &[&str]) -> ValueRule {
    ValueRule::Cycle { count: labels.len() as i64, labels: labels.iter().map(|l| (*l).to_owned()).collect() }
}

/// The registry side: handlers for the Vita's items, rules and values for its settings rows.
pub fn register(registry: &mut MenuRegistry, settings: &Settings) {
    // Only while a challenge runs. NOT RETAIL YET: where retail's challenge pause menu puts them is not read.
    for id in [RESTART_CHALLENGE, QUIT_CHALLENGE] {
        registry.set_visible(EntryRef::item(id), owner(), Condition::Rule(Rule::fact(CHALLENGE_RUNNING, Cmp::Ne, 0.0)));
    }
    // A new career only in free play (a running challenge would be cut off).
    registry.set_visible(EntryRef::item(NEW_CAREER), owner(), Condition::Rule(Rule::fact(CHALLENGE_RUNNING, Cmp::Eq, 0.0)));
    // Nor Free Play: retail's menu of a running challenge has no such row.
    registry.set_visible(EntryRef::item(FREE_PLAY), owner(), Condition::Rule(Rule::fact(CHALLENGE_RUNNING, Cmp::Eq, 0.0)));
    for id in [RESUME_CAREER, RESTART_CHALLENGE, QUIT_CHALLENGE, MY_CAREER_TEAM, SKATE, RESPAWN, PARKS, DISTRICTS, TRAINING, MAIN_MENU, QUIT, NEW_CAREER, CONTROLS, CALIBRATION, REPLAY, ON_SCREEN_HELP, SAVE_PARK, ENTER_SKATE_PARK] {
        if registry.data().item(id).is_some() {
            registry.register_handler(EntryRef::item(id), Handler { owner: owner(), select: true, highlight: false, callback: None });
        }
    }
    let traffic: Vec<&str> = TRAFFIC.iter().map(|t| t.0).collect();
    let pedestrians: Vec<&str> = PEDESTRIANS.iter().map(|t| t.0).collect();
    let difficulty: Vec<String> = ["EASY", "NORMAL", "HARDCORE"].iter().map(|l| format!("ID_GAMESETTINGS_DIFFICULTY_{l}")).collect();
    let units = skate_core::menu_values::retail_rule(UNITS).unwrap_or_else(toggle);
    let camera = skate_core::menu_values::retail_rule(CAMERA).unwrap_or_else(toggle);
    let rules: [(&str, ValueRule); 22] = [
        (MUSIC_VOLUME, ValueRule::retail_slider()),
        (MY_MUSIC, cycle(&crate::settings::MyMusic::LABELS)),
        (CAMERA, camera),
        (DIFFICULTY, cycle(&difficulty.iter().map(String::as_str).collect::<Vec<_>>())),
        (SFX_VOLUME, ValueRule::retail_slider()),
        (MINIMAP, toggle()),
        (UNITS, units),
        (REAR_TOUCH, toggle()),
        (DPAD_BUMPERS, toggle()),
        (FRONT_TOUCH, toggle()),
        (TRAFFIC_ROW, cycle(&traffic)),
        (PEDESTRIANS_ROW, cycle(&pedestrians)),
        (AI_SKATERS, toggle()),
        (DROPPER_ALL, toggle()),
        (DROPPER_FREE_CAMERA, toggle()),
        (CAC_UNLOCK_ALL, toggle()),
        (PHYSICS, cycle(&["Fast", "Retail"])),
        (AUDIO, cycle(&["Retail", "Synth"])),
        (PROP_SOUNDS, toggle()),
        (SHADOW, toggle()),
        (DEBUG_HUD, toggle()),
        (MENU_STYLE, cycle(&["Retail", "Plain"])),
    ];
    for (id, rule) in rules {
        if registry.data().setting(id).is_some() {
            registry.set_rule(EntryRef::setting(id), owner(), rule);
            registry.bind_value(EntryRef::setting(id), owner(), ValueHook::Stored(SettingValue::Int(0)));
        }
    }
    write_settings(registry, settings);
}

/// The settings rows' values from the game's settings (on open: something else may have changed them).
pub fn write_settings(registry: &mut MenuRegistry, s: &Settings) {
    let c = &s.controls;
    let int = |v: u8| SettingValue::Int(i64::from(v));
    let flag = |b: bool| SettingValue::Int(i64::from(b));
    let difficulty = match s.difficulty {
        Difficulty::Easy => 0,
        Difficulty::Normal => 1,
        Difficulty::Hardcore => 2,
    };
    let values = [
        (DIFFICULTY, int(difficulty)),
        (SFX_VOLUME, SettingValue::Float(f64::from(s.volume.min(10)) / 10.0)),
        (MUSIC_VOLUME, SettingValue::Float(f64::from(s.music_volume.min(10)) / 10.0)),
        (MY_MUSIC, int(s.my_music)),
        (MINIMAP, flag(s.minimap)),
        (UNITS, flag(s.imperial)),
        (CAMERA, flag(s.camera_high)),
        (REAR_TOUCH, flag(c.rear_touch_bumpers)),
        (DPAD_BUMPERS, flag(c.dpad_bumpers)),
        (FRONT_TOUCH, flag(c.front_touch_thumbs)),
        (TRAFFIC_ROW, int(s.traffic)),
        (PEDESTRIANS_ROW, int(s.pedestrians)),
        (AI_SKATERS, flag(s.ai_skaters)),
        (DROPPER_ALL, flag(s.dropper_all)),
        (DROPPER_FREE_CAMERA, flag(s.dropper_free_camera)),
        (CAC_UNLOCK_ALL, flag(s.cac_unlock_all)),
        (PHYSICS, flag(!s.fast_physics)),
        (AUDIO, flag(!s.retail_audio)),
        (PROP_SOUNDS, flag(s.prop_sounds)),
        (SHADOW, flag(s.shadow)),
        (DEBUG_HUD, flag(s.debug_hud)),
        (MENU_STYLE, flag(!s.retail_menus)),
    ];
    for (id, value) in values {
        if registry.data().setting(id).is_some() {
            registry.set_owner_value(&EntryRef::setting(id), &owner(), value);
        }
    }
}

/// A settings row the player changed: the game's settings follow it. True when something changed.
pub fn read_setting(registry: &MenuRegistry, id: &str, s: &mut Settings) -> bool {
    let Some(value) = registry.value(&EntryRef::setting(id)) else { return false };
    let v = number(&value);
    let index = |count: usize| (v.max(0.0) as usize).min(count - 1) as u8;
    let on = v != 0.0;
    let before = s.clone();
    match id {
        DIFFICULTY => s.difficulty = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hardcore][index(3) as usize],
        SFX_VOLUME => s.volume = (v * 10.0).round().clamp(0.0, 10.0) as u8,
        MUSIC_VOLUME => s.music_volume = (v * 10.0).round().clamp(0.0, 10.0) as u8,
        MY_MUSIC => {
            s.my_music = index(crate::settings::MyMusic::LABELS.len());
            // They play in the Music Player's Playlist mode.
            if s.my_music != 2 {
                s.music_mode = 2;
            }
        }
        MINIMAP => s.minimap = on,
        UNITS => s.imperial = on,
        CAMERA => s.camera_high = on,
        REAR_TOUCH => s.controls.rear_touch_bumpers = on,
        DPAD_BUMPERS => s.controls.dpad_bumpers = on,
        FRONT_TOUCH => s.controls.front_touch_thumbs = on,
        TRAFFIC_ROW => s.traffic = index(TRAFFIC.len()),
        PEDESTRIANS_ROW => s.pedestrians = index(PEDESTRIANS.len()),
        AI_SKATERS => s.ai_skaters = on,
        DROPPER_ALL => s.dropper_all = on,
        DROPPER_FREE_CAMERA => s.dropper_free_camera = on,
        CAC_UNLOCK_ALL => s.cac_unlock_all = on,
        PHYSICS => s.fast_physics = !on,
        AUDIO => s.retail_audio = !on,
        PROP_SOUNDS => s.prop_sounds = on,
        SHADOW => s.shadow = on,
        DEBUG_HUD => s.debug_hud = on,
        MENU_STYLE => s.retail_menus = !on,
        _ => return false,
    }
    *s != before
}

/// The crossbar's mode: the main menu (it stays: Back and Start do not close it) or the pause menu, in a skate.park
/// (`park`) retail's park one.
pub fn set_main_menu(context: &mut MenuContext, main: bool, park: bool, free_play: bool) {
    // Retail's mode word: 3 hides the Challenge Map's challenge tabs, only Locations is left.
    context.facts.insert(skate_core::menus::facts::GAME_MODE.into(), if free_play && !main { 3.0 } else { 1.0 });
    // Save Park is selectable in a park (retail IsItemEnabled 8261FB18 reads the park's state; every park here).
    context.facts.insert(skate_core::menus::facts::PARK_SAVEABLE.into(), f64::from(u8::from(park && !main)));
    // Career / Free Play are off in a world flagged as a skate park (`82511168`, b673): the park worlds here. The San Van
    // party pack (DLC `CCF000C`) is not owned (PartyPlay greyed, as retail without it), and no career progression holds the
    // skate.Park locked yet.
    context.facts.insert(skate_core::menus::facts::WORLD_IS_SKATE_PARK.into(), f64::from(u8::from(park)));
    context.facts.insert(skate_core::menus::facts::PARTY_PACK_OWNED.into(), 0.0);
    context.facts.insert(skate_core::menus::facts::SKATE_PARK_LOCKED.into(), 0.0);
    context.mode = if main {
        MAIN_MODE
    } else {
        match (free_play, park) {
            (true, false) => MODE,
            (true, true) => PARK_MODE,
            (false, false) => CAREER_MODE,
            (false, true) => CAREER_PARK_MODE,
        }
    }
    .into();
}

/// The facts the crossbar reads: the on-screen help rows offer "off" for what is on.
pub fn set_facts(context: &mut MenuContext, s: &Settings) {
    context.facts.insert(sub_option_facts::TRICK_ANALYZER.into(), f64::from(u8::from(s.trick_analyzer)));
    context.facts.insert(sub_option_facts::MANUAL_METER.into(), f64::from(u8::from(s.manual_meter)));
}

/// The Replay Editor's list: the instant replay, then the saved replays (as many as the column holds).
pub fn replay_row(choices: &[String]) -> SubOptionRow {
    let labels: Vec<&str> = choices.iter().take(COLUMN).map(String::as_str).collect();
    row(&labels, &vec!["Watch and edit it."; labels.len()])
}

/// What an item (or one of its sub-option rows) asks of the game.
pub fn choice(item: &str, sub: Option<usize>, worlds: &Worlds) -> Option<Choice> {
    let world = |list: &[(usize, &str)]| sub.and_then(|k| list.get(k)).map(|(w, _)| Choice::World(*w));
    match (item, sub) {
        (SAVE_PARK, _) => Some(Choice::SavePark),
        (RESTART_CHALLENGE, _) => Some(Choice::RestartChallenge),
        (QUIT_CHALLENGE, _) => Some(Choice::QuitChallenge),
        (MY_CAREER_TEAM, _) => Some(Choice::Team),
        (ENTER_SKATE_PARK, Some(0)) => Some(Choice::NewPark),
        (ENTER_SKATE_PARK, Some(1)) => Some(Choice::MyParks),
        (SKATE, _) => Some(Choice::Skate),
        (RESPAWN, _) => Some(Choice::Respawn),
        (PARKS, _) => world(&worlds.parks),
        (DISTRICTS, _) => world(&worlds.districts),
        (TRAINING, _) => world(&worlds.training),
        (MAIN_MENU, _) => Some(Choice::MainMenu),
        (QUIT, _) => Some(Choice::Quit),
        (NEW_CAREER, _) => Some(Choice::NewCareer),
        (RESUME_CAREER, _) => Some(Choice::ResumeCareer),
        (CONTROLS, _) => Some(Choice::Controls),
        (CALIBRATION, _) => Some(Choice::Calibration),
        (REPLAY, Some(k)) => Some(Choice::Replay(k)),
        (ON_SCREEN_HELP, Some(0)) => Some(Choice::TrickAnalyzer),
        (ON_SCREEN_HELP, Some(1)) => Some(Choice::ManualMeter),
        _ => None,
    }
}

/// The settings rows the registry knows (tests).
#[cfg(test)]
fn rows_of(data: &skate_core::menus::MenuData, screen: usize) -> Vec<String> {
    data.screens.get(screen).cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::menu_values::Direction;
    use skate_core::menus::{MenuAction, MenuData, Mode};

    fn worlds() -> Worlds {
        Worlds {
            parks: vec![(1, "Start Park"), (2, "Mega Park")],
            districts: vec![(8, "Industrial")],
            training: vec![(7, "Skate School"), (0, "Course")],
        }
    }

    fn data() -> MenuData {
        let tab = |c: &str, items: &[&str]| Tab { category: c.into(), items: items.iter().map(|i| (*i).to_owned()).collect() };
        let item = |id: &str| Item { id: id.into(), label: id.into(), icon: Icon::Retail("x".into()), help: String::new(), sub_option_kind: -1 };
        MenuData {
            items: [REPLAY, ON_SCREEN_HELP, GAME_SETTINGS, "ChallengeMap", "TrickGuide", SAVE_PARK, ENTER_SKATE_PARK, RESTART_CHALLENGE, QUIT_CHALLENGE].map(item).to_vec(),
            settings: [DIFFICULTY, MUSIC_VOLUME].map(|id| Setting { id: id.into(), label: "d".into(), widget: Widget::Selector, link: None }).to_vec(),
            screens: vec![vec![], vec![], vec![DIFFICULTY.into(), MUSIC_VOLUME.into()]],
            modes: vec![Mode {
                key: MODE.into(),
                title: "t".into(),
                slots: 8,
                tabs: vec![
                    tab("SinglePlayer", &["ChallengeMap"]),
                    tab("Create", &[REPLAY]),
                    tab("Learn", &["TrickGuide", ON_SCREEN_HELP]),
                    tab("Options", &[GAME_SETTINGS]),
                ],
            }],
            ..Default::default()
        }
    }

    #[test]
    fn the_vita_layout_and_settings_round_trip() {
        let mut data = data();
        let (mut sub, mut titles) = (Vec::new(), vec!["T".to_owned(); 3]);
        customize(Customize { data: &mut data, sub_options: &mut sub, settings_titles: &mut titles }, &worlds());
        let mode = data.mode(MODE).unwrap();
        assert_eq!(mode.tabs[0].items, [CHALLENGE_MAP, RESUME_CAREER, FREE_PLAY_OPTIONS, SKATE_WITH, SKATE_PROFILE], "retail's FreePlay");
        assert_eq!(mode.tabs[3].items, [GAME_SETTINGS, MUSIC_PLAYER, EXTRAS, QUIT]);
        let career = data.mode(CAREER_MODE).unwrap();
        assert_eq!(career.tabs[0].items, [RESTART_CHALLENGE, QUIT_CHALLENGE, CHALLENGE_MAP, MY_CAREER_TEAM, SKATE_PROFILE, SKATE_WITH, FREE_PLAY]);
        assert_eq!(career.tabs[3].items, [GAME_SETTINGS, MUSIC_PLAYER, EXTRAS, NEW_CAREER, QUIT]);
        assert_eq!(data.mode(CAREER_PARK_MODE).unwrap().tabs[1].items[0], SAVE_PARK);
        assert_eq!(choice(RESUME_CAREER, None, &worlds()), Some(Choice::ResumeCareer));
        assert_eq!(mode.tabs[2].items, [TRICK_GUIDE, ON_SCREEN_HELP, CONTROLS, CALIBRATION]);
        // In a skate.park: Save Park first in Create (retail FreePlayPark).
        let park = data.mode(PARK_MODE).unwrap();
        let create = park.tabs.iter().find(|t| t.category == "Create").unwrap();
        assert_eq!(create.items[0], SAVE_PARK);
        assert_eq!(choice(SAVE_PARK, None, &worlds()), Some(Choice::SavePark));
        assert_eq!(choice(MY_CAREER_TEAM, None, &worlds()), Some(Choice::Team));
        assert_eq!(sub[TRAINING_KIND].labels, ["Skate School", "Course"]);
        assert_eq!(titles.len(), 6, "three Vita screens after retail's");
        assert_eq!(rows_of(&data, 2), [DIFFICULTY, MUSIC_VOLUME, MY_MUSIC]);
        assert_eq!(rows_of(&data, 3), [REAR_TOUCH, DPAD_BUMPERS, FRONT_TOUCH]);
        assert!(rows_of(&data, 0).contains(&"VITA_WORLD_SETTINGS".to_owned()));
        let mut registry = MenuRegistry::new(data);
        let mut settings = Settings::default();
        register(&mut registry, &settings);
        let context = MenuContext::new(MODE);
        assert!(registry.enabled(&EntryRef::item(PARKS), &context));
        // Restart and Quit show only while a challenge runs.
        let quit = EntryRef::item(QUIT_CHALLENGE);
        assert!(!registry.visible(&quit, &context));
        assert!(registry.visible(&quit, &MenuContext::new(MODE).with(CHALLENGE_RUNNING, 1.0)));
        assert!(registry.enabled(&quit, &MenuContext::new(MODE).with(CHALLENGE_RUNNING, 1.0)), "selectable");
        assert_eq!(choice(QUIT_CHALLENGE, None, &worlds()), Some(Choice::QuitChallenge));
        let mut in_park = MenuContext::new(MODE);
        for (free, park, key, word) in [(false, false, CAREER_MODE, 1.0), (true, false, MODE, 3.0), (false, true, CAREER_PARK_MODE, 1.0), (true, true, PARK_MODE, 3.0)] {
            set_main_menu(&mut in_park, false, park, free);
            assert_eq!((in_park.mode.as_str(), in_park.facts[skate_core::menus::facts::GAME_MODE]), (key, word));
        }
        assert!(registry.enabled(&EntryRef::item(SAVE_PARK), &in_park), "Save Park selectable in a park");
        assert!(registry.enabled(&EntryRef::item(ENTER_SKATE_PARK), &context));
        assert_eq!(choice(ENTER_SKATE_PARK, Some(1), &worlds()), Some(Choice::MyParks));
        assert!(registry.enabled(&EntryRef::setting(REAR_TOUCH), &context));
        // Right on Traffic steps the stored value; the settings follow.
        let before = settings.traffic;
        registry.dispatch(MenuAction::Step { entry: EntryRef::setting(TRAFFIC_ROW), direction: Direction::Right }, &context);
        assert!(read_setting(&registry, TRAFFIC_ROW, &mut settings));
        assert_eq!(settings.traffic, (before + 1) % TRAFFIC.len() as u8);
        registry.dispatch(MenuAction::Step { entry: EntryRef::setting(REAR_TOUCH), direction: Direction::Left }, &context);
        assert!(read_setting(&registry, REAR_TOUCH, &mut settings));
        assert_eq!(settings.controls.rear_touch_bumpers, !Settings::default().controls.rear_touch_bumpers);
        // My music: only the player's songs, in the mode that plays them.
        settings.my_music = 1;
        settings.music_mode = 1;
        write_settings(&mut registry, &settings);
        registry.dispatch(MenuAction::Step { entry: EntryRef::setting(MY_MUSIC), direction: Direction::Left }, &context);
        assert!(read_setting(&registry, MY_MUSIC, &mut settings));
        assert_eq!((settings.my_music, settings.music_mode), (0, 2));
        assert_eq!(choice(TRAINING, Some(1), &worlds()), Some(Choice::World(0)));
        assert_eq!(choice(ON_SCREEN_HELP, Some(1), &worlds()), Some(Choice::ManualMeter));
    }
}

/// The Vita's menu on the retail data and movies: Parks' second row loads that park; Game Settings lists the Vita
/// screens and Rear touch steps. Data-gated: `SKATE3_MENU_MOVIES=<set>`, `SKATE3_MAIN_CHECKOUT=<install>`.
#[cfg(test)]
mod retail_tests {
    use super::*;
    use skate_ui::fe::menu_stage::{MenuStage, APT_NEXT, APT_PREVIOUS, APT_RIGHT, APT_START, PAUSE_ROOTS};
    use skate_ui::fe::retail_menu_movies::RetailMenuMovies;

    #[test]
    fn the_vita_pause_menu_on_the_retail_movies() {
        let (Some(set), Some(install)) = (std::env::var_os("SKATE3_MENU_MOVIES"), std::env::var_os("SKATE3_MAIN_CHECKOUT")) else {
            eprintln!("skipped: SKATE3_MENU_MOVIES / SKATE3_MAIN_CHECKOUT not set");
            return;
        };
        let set = std::path::PathBuf::from(set);
        let assets = std::path::PathBuf::from(install).join("assets");
        let read_set = |p: &str| std::fs::read(set.join(p)).map_err(|e| e.to_string());
        // The Trick Guide's data is baked into ui.pak (vita-bake); here it is built the same way.
        let read = |p: &str| -> Result<Vec<u8>, String> {
            if p == skate_ui::fe::menu_stage::TRICK_GUIDE_DATA {
                let tables = skate_data::menu_tables::MenuTables::from_json(&std::fs::read_to_string(assets.join("private/menu-tables.json")).map_err(|e| e.to_string())?)?;
                let guide = skate_data::trick_guide::load(&skate_data::collections::Collections::load(&assets)?, &tables.trick_guide);
                return serde_json::to_vec(&skate_data::trick_guide::to_json(&guide)).map_err(|e| e.to_string());
            }
            std::fs::read(assets.join(p)).map_err(|e| e.to_string())
        };
        let worlds = Worlds { parks: vec![(1, "Start Park"), (2, "Mega Park")], districts: vec![(8, "Industrial")], training: vec![(7, "Skate School")] };
        let movies = RetailMenuMovies::read_lean(&read_set, Some(&PAUSE_ROOTS)).unwrap();
        let mut ms = MenuStage::boot_with(movies, &read, &mut |c| customize(c, &worlds)).unwrap();
        let mut settings = Settings::default();
        register(&mut ms.menus.registry, &settings);
        let log = std::cell::RefCell::new(Vec::<String>::new());
        // A D-pad press fires AptDown and AptDDown (17) in one frame, as the pad does.
        let mut run = |ms: &mut MenuStage, key: Option<u32>, frames: usize| {
            let mut out = skate_ui::fe::menu_stage::Frame::default();
            for f in 0..frames {
                let keys = match key.filter(|_| f == 0) {
                    Some(13) => vec![(13, 0), (17, 0)],
                    Some(k) => vec![(k, 0)],
                    None => Vec::new(),
                };
                let mut frame = ms.update_keys(keys, 1.0 / 60.0);
                log.borrow_mut().append(&mut frame.log.clone());
                out.sub_options.append(&mut frame.sub_options);
                out.items.append(&mut frame.items);
                out.settings.append(&mut frame.settings);
            }
            assert!(!ms.failed, "{log:?}");
            out
        };
        run(&mut ms, Some(APT_START), 90);
        assert!(ms.open());
        // (The parks are the main menu's now: `a_columns_highlight_moves_with_down` picks one there.)
        // Options (three tabs right): Game Settings; the main list's last three rows are the Vita's screens.
        for _ in 0..3 {
            run(&mut ms, Some(APT_RIGHT), 15);
        }
        run(&mut ms, Some(APT_NEXT), 120);
        // Enabled rows: Difficulty, Audio, Video, then the Vita's (Controls, Online and Skatefeed are greyed: nothing
        // binds their rows); the movie skips greyed rows.
        run(&mut ms, Some(13), 12);
        // Audio: My music is under the Music Volume.
        run(&mut ms, Some(APT_NEXT), 60);
        run(&mut ms, Some(13), 12);
        run(&mut ms, Some(13), 12);
        let out = run(&mut ms, Some(APT_RIGHT), 30);
        assert_eq!(out.settings.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), [MY_MUSIC], "{log:?}");
        assert!(read_setting(&ms.menus.registry, MY_MUSIC, &mut settings));
        assert_eq!(settings.my_music, 1);
        run(&mut ms, Some(APT_PREVIOUS), 60);
        for _ in 0..3 {
            run(&mut ms, Some(13), 12);
        }
        run(&mut ms, Some(APT_NEXT), 60);
        let out = run(&mut ms, Some(APT_RIGHT), 30);
        let changed: Vec<&String> = out.settings.iter().map(|(id, _)| id).collect();
        assert_eq!(changed, [REAR_TOUCH], "{log:?}");
        assert!(read_setting(&ms.menus.registry, REAR_TOUCH, &mut settings));
        assert_ne!(settings.controls.rear_touch_bumpers, Settings::default().controls.rear_touch_bumpers);
        // Back to the pause menu (it reopens on its first tab), Learn (two tabs right): the Trick Guide opens (after
        // its fade), a category opens its list, Back goes up and Back closes it (fading out).
        run(&mut ms, Some(APT_PREVIOUS), 60);
        run(&mut ms, Some(APT_PREVIOUS), 180);
        assert!(ms.open(), "{log:?}");
        run(&mut ms, Some(APT_RIGHT), 20);
        run(&mut ms, Some(APT_RIGHT), 20);
        run(&mut ms, Some(APT_NEXT), 240);
        assert!(log.borrow().iter().any(|l| l.starts_with("open Trick Guide")), "{log:?}");
        assert!(ms.draw().len() > 20, "the Trick Guide draws");
        run(&mut ms, Some(APT_NEXT), 60);
        run(&mut ms, Some(APT_PREVIOUS), 60);
        run(&mut ms, Some(APT_PREVIOUS), 120);
        assert!(log.borrow().iter().any(|l| l.starts_with("close Trick Guide")), "{log:?}");
        assert!(!ms.failed);
    }
}

/// The crossbar's sub-option columns highlight their row (the picker greys every row the focus screen does not call
/// enabled) and the highlight moves with Down: Parks, the Replay Editor's list, On-screen help. Data-gated like
/// `retail_tests`.
#[cfg(test)]
mod column_tests {
    use super::*;
    use skate_ui::fe::menu_stage::{MenuStage, APT_NEXT, APT_RIGHT, APT_START, PAUSE_ROOTS};
    use skate_ui::fe::retail_menu_movies::RetailMenuMovies;

    fn summary(ms: &mut MenuStage) -> Vec<String> {
        ms.draw().iter().map(|d| format!("{:?} {:?} {}", d.vertices.first().map(|v| v.position), d.multiply, d.texture)).collect()
    }

    #[test]
    fn a_columns_highlight_moves_with_down() {
        let (Some(set), Some(install)) = (std::env::var_os("SKATE3_MENU_MOVIES"), std::env::var_os("SKATE3_MAIN_CHECKOUT")) else {
            eprintln!("skipped: SKATE3_MENU_MOVIES / SKATE3_MAIN_CHECKOUT not set");
            return;
        };
        let set = std::path::PathBuf::from(set);
        let assets = std::path::PathBuf::from(install).join("assets");
        let read_set = |p: &str| std::fs::read(set.join(p)).map_err(|e| e.to_string());
        let read = |p: &str| std::fs::read(assets.join(p)).map_err(|e| e.to_string());
        let worlds = Worlds { parks: vec![(1, "Start Park"), (2, "Mega Park")], districts: vec![(8, "Industrial")], training: vec![(7, "Skate School")] };
        for target in [PARKS, REPLAY, ON_SCREEN_HELP] {
            let movies = RetailMenuMovies::read_lean(&read_set, Some(&PAUSE_ROOTS)).unwrap();
            let mut ms = MenuStage::boot_with(movies, &read, &mut |c| customize(c, &worlds)).unwrap();
            register(&mut ms.menus.registry, &Settings::default());
            ms.set_sub_options(REPLAY_KIND, replay_row(&["Instant replay".to_owned(), "Saved one".to_owned()]));
            // The world lists are the main menu's (the pause menu reaches the worlds through the Challenge Map).
            set_main_menu(&mut ms.menus.context, target == PARKS, false, false);
            let run = |ms: &mut MenuStage, keys: Vec<(u32, usize)>, frames: usize| {
                ms.update_keys(keys, 1.0 / 60.0);
                for _ in 1..frames {
                    ms.update_keys(Vec::new(), 1.0 / 60.0);
                }
            };
            run(&mut ms, vec![(APT_START, 0)], 90);
            let view = skate_ui::fe::crossbar_host::FrontEnd::new(&ms.menus.registry, &ms.menus.context, &Default::default()).view;
            let (tab, row) = (0..8).flat_map(|t| (0..16).map(move |r| (t, r))).find(|&(t, r)| view.item(t, r) == Some(target)).expect(target);
            for _ in 0..tab {
                run(&mut ms, vec![(APT_RIGHT, 0)], 20);
            }
            // The first enabled row is where the tab opens (rows before it may be hidden in this mode).
            while ms.crossbar_option() < row as i32 {
                run(&mut ms, vec![(13, 0), (17, 0)], 12);
            }
            run(&mut ms, vec![(APT_NEXT, 0)], 30);
            let open = summary(&mut ms);
            run(&mut ms, vec![(13, 0), (17, 0)], 30);
            assert_ne!(summary(&mut ms), open, "{target}: the column's highlight moves");
            if target == PARKS {
                // The second row is Mega Park: A picks it.
                let frame = ms.update_keys(vec![(APT_NEXT, 0)], 1.0 / 60.0);
                let picked: Vec<Option<Choice>> = frame.sub_options.iter().map(|(item, sub)| choice(item, Some(*sub), &worlds)).collect();
                assert_eq!(picked, [Some(Choice::World(2))], "{:?}", frame.sub_options);
            }
        }
    }
}

/// The Challenge Map on the retail data and movies: it opens from Single Player, draws a world map, and A down the
/// tree picks a location whose teleport the stage gives back. Data-gated like `retail_tests`.
#[cfg(test)]
mod map_tests {
    use super::*;
    use skate_ui::fe::menu_stage::{MenuStage, APT_NEXT, APT_START, PAUSE_ROOTS};
    use skate_ui::fe::retail_menu_movies::RetailMenuMovies;

    #[test]
    fn the_challenge_map_picks_a_location() {
        let (Some(set), Some(install)) = (std::env::var_os("SKATE3_MENU_MOVIES"), std::env::var_os("SKATE3_MAIN_CHECKOUT")) else {
            eprintln!("skipped: SKATE3_MENU_MOVIES / SKATE3_MAIN_CHECKOUT not set");
            return;
        };
        let set = std::path::PathBuf::from(set);
        let assets = std::path::PathBuf::from(install).join("assets");
        let read_set = |p: &str| std::fs::read(set.join(p)).map_err(|e| e.to_string());
        // The map's data is baked into ui.pak (vita-bake); here it is built the same way.
        let read = |p: &str| -> Result<Vec<u8>, String> {
            if p == skate_ui::fe::menu_stage::CHALLENGE_MAP_DATA {
                let collections = skate_data::collections::Collections::load(&assets)?;
                let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(set.join("manifest.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                let world_maps = serde_json::from_value(manifest["world_maps"].clone()).unwrap_or_default();
                let teleports: serde_json::Value = serde_json::from_slice(&std::fs::read(assets.join("private/teleports.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                return serde_json::to_vec(&skate_data::challenge_map::bake(&collections, &world_maps, &teleports, &skate_data::challenge_map::LocationUnlocks::load(&assets)).to_json()).map_err(|e| e.to_string());
            }
            std::fs::read(assets.join(p)).map_err(|e| e.to_string())
        };
        let worlds = Worlds::default();
        let movies = RetailMenuMovies::read_lean(&read_set, Some(&PAUSE_ROOTS)).unwrap();
        let mut ms = MenuStage::boot_with(movies, &read, &mut |c| customize(c, &worlds)).unwrap();
        register(&mut ms.menus.registry, &Settings::default());
        let travel = ms.register_teleports(&|map| ["DownTown", "University", "Industrial", "StartPark"].contains(&map));
        assert!(travel > 0);
        let log = std::cell::RefCell::new(Vec::<String>::new());
        let teleports = std::cell::RefCell::new(Vec::<String>::new());
        let mut run = |ms: &mut MenuStage, key: Option<u32>, frames: usize| {
            for f in 0..frames {
                let keys = match key.filter(|_| f == 0) {
                    Some(13) => vec![(13, 0), (17, 0)],
                    Some(k) => vec![(k, 0)],
                    None => Vec::new(),
                };
                let mut frame = ms.update_keys(keys, 1.0 / 60.0);
                log.borrow_mut().append(&mut frame.log);
                teleports.borrow_mut().append(&mut frame.teleports);
            }
            assert!(!ms.failed, "{log:?}");
        };
        run(&mut ms, Some(APT_START), 90);
        // Single Player's first row (where the menu opens): the Challenge Map.
        let first = ms.menus.registry.tab_rows("SinglePlayer", &ms.menus.context);
        assert_eq!(first.first().map(|r| r.id.as_str()), Some(CHALLENGE_MAP));
        assert!(first[0].enabled, "the map item has its handler");
        run(&mut ms, Some(APT_NEXT), 150);
        assert!(log.borrow().iter().any(|l| l.starts_with("open Challenge Map")), "{log:?}");
        let draws = ms.draw();
        let images: Vec<&str> = draws.iter().map(|d| d.texture.as_str()).filter(|t| t.starts_with("image/")).collect();
        eprintln!("MAP draws {} ({} named images: {:?})", draws.len(), images.len(), &images[..images.len().min(5)]);
        // A down the tree until a location is picked.
        for _ in 0..6 {
            if !teleports.borrow().is_empty() {
                break;
            }
            run(&mut ms, Some(APT_NEXT), 60);
        }
        eprintln!("MAP picked {teleports:?}; log {:?}", log.borrow().iter().filter(|l| l.contains("challenge map")).collect::<Vec<_>>());
        let key = teleports.borrow().first().cloned().expect("a location picked");
        let (map, matrix) = ms.teleport(&key).expect("its teleport");
        assert!(matrix.iter().flatten().all(|v| v.is_finite()) && !map.is_empty());
    }
}
