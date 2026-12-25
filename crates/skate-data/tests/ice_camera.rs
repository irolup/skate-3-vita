//! Data-gated: `SKATE3_ICE` = the disc's `data/scene/ice_000.bin` (default: the setup export).
use skate_data::ice_camera::{scene_tracks, VIEW_SCENE};
use std::path::PathBuf;

fn ice() -> Option<Vec<u8>> {
    let path = std::env::var_os("SKATE3_ICE").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/private/hud/scene/ice_000.bin")
    });
    std::fs::read(path).ok()
}

#[test]
#[ignore = "needs the disc's ice_000.bin (SKATE3_ICE)"]
fn view_scene_has_the_21_trick_guide_tracks() {
    let Some(bytes) = ice() else { panic!("set SKATE3_ICE") };
    let tracks = scene_tracks(&bytes, VIEW_SCENE).unwrap();
    assert_eq!(tracks.len(), 21);
    let lengths = [4.433, 3.25, 2.395, 3.6, 2.3, 3.053, 3.033, 2.381, 4.342, 3.841, 3.033, 3.020, 3.039, 3.019, 3.483,
        3.008, 3.973, 2.407, 4.367, 4.6, 5.517];
    for (track, length) in tracks.iter().zip(lengths) {
        assert!((track.length - length).abs() < 1e-3, "{} vs {length}", track.length);
        assert!(!track.keys.is_empty());
        assert!(track.keys.windows(2).all(|w| w[0].time <= w[1].time));
        assert!(track.keys.iter().all(|k| (10.0..=500.0).contains(&k.lens_mm)));
    }
    // Track 0 (trickguide_default): constant low side view of the torso, 58.8 mm.
    let k = tracks[0].keys[0];
    assert!((k.eye[0] + 1.619).abs() < 1e-3 && (k.eye[1] - 4.465).abs() < 1e-3 && (k.eye[2] - 0.241).abs() < 1e-3);
    assert!((k.look[2] - 1.054).abs() < 1e-3);
    assert!((k.lens_mm - 58.8).abs() < 0.1);
    // Track 3 (trickguide_airs): one interior key at 32782/65535 of 3.6 s.
    assert_eq!(tracks[3].keys.len(), 3);
    assert!((tracks[3].keys[1].time - 1.8008).abs() < 1e-3);
    // Per-segment space settings, as the recomp's camera player held them (elements 88..92, 2026-10-12 trace):
    // (track, CUBIC_LOOK, SPACE_EYE, SPACE_LOOK, AVATAR_EYE, AVATAR_LOOK).
    for (t, cubic_look, space_eye, space_look, avatar_eye, avatar_look) in
        [(0, true, 2, 2, 5, 5), (1, true, 2, 2, 5, 5), (3, true, 1, 2, 7, 7), (18, true, 2, 2, 5, 5),
         (19, true, 1, 1, 0, 0), (20, true, 2, 2, 5, 5)]
    {
        assert_eq!(tracks[t].segments.len(), tracks[t].keys.len() - 1, "track {t}");
        for g in &tracks[t].segments {
            assert!(g.cubic_eye, "track {t}");
            assert_eq!((g.cubic_look, g.eye_space.mode, g.look_space.mode, g.eye_space.avatar, g.look_space.avatar),
                (cubic_look, space_eye, space_look, avatar_eye, avatar_look), "track {t}");
        }
    }
    // Every sample stays finite over each track.
    for track in &tracks {
        for i in 0..=20 {
            let s = track.sample(track.length * i as f32 / 20.0).unwrap();
            assert!(s.eye.iter().chain(&s.look).all(|v| v.is_finite()));
        }
    }
}

#[test]
fn an_edit_shot_plays_its_take_from_its_source_time() {
    use skate_data::ice_camera::{edit_at, Shot};
    let shots = [Shot { start: 0.0, source: 0.5, take: 2 }, Shot { start: 4.0, source: 12.0, take: 0 }];
    assert_eq!(edit_at(&shots, 1.0), Some((2, 1.5)));
    assert_eq!(edit_at(&shots, 4.0), Some((0, 12.0)), "the cut jumps the scene time");
    assert_eq!(edit_at(&shots, 5.5), Some((0, 13.5)));
    assert_eq!(edit_at(&[], 1.0), None);
}

#[test]
fn a_takes_focus_band_becomes_the_cameras_dof_inputs() {
    // 826765C0: focus = (near + far) * 0.5, range = far - near, falloff * 2, clamp(intensity + photo edit, 0, 1) * 3.
    let take = skate_data::ice_camera::TakeFocus { near: 2.0, far: 6.0, falloff: 0.25, intensity: 0.5, relative: false };
    let c = take.camera(0.0);
    assert_eq!((c.focus, c.range, c.falloff, c.blur), (4.0, 4.0, 0.5, 1.5));
    assert_eq!(take.camera(0.8).blur, 3.0, "the photo edit adds before the clamp");
    assert_eq!(take.camera(-1.0).blur, 0.0);
}

#[test]
#[ignore = "needs the disc's ice_000.bin (SKATE3_ICE)"]
fn the_trick_guide_takes_read_their_focus_lanes() {
    let Some(bytes) = ice() else { panic!("set SKATE3_ICE") };
    let focus = skate_data::ice_camera::take_focus(&bytes, VIEW_SCENE).unwrap();
    assert_eq!(focus.len(), 21);
    println!("takes with RAWFOCUS_OVERRIDE: {:?}", focus.iter().enumerate().filter_map(|(i, f)| f.map(|f| (i, f))).collect::<Vec<_>>());
}

#[test]
#[ignore = "needs the disc's scene_000.bin and ice_000.bin (SKATE3_ICE beside the scene table)"]
fn tut_sksc_01_takes_against_the_scene_length() {
    let Some(bytes) = ice() else { panic!("set SKATE3_ICE") };
    let ice_path = PathBuf::from(std::env::var_os("SKATE3_ICE").unwrap());
    let table = std::fs::read(ice_path.with_file_name("scene_000.bin")).expect("scene_000.bin beside ice_000.bin");
    let scene = skate_data::scene_table::parse(&table).unwrap().into_iter().find(|s| s.name == "tut_sksc_01").unwrap();
    println!("scene length {} floats {:?}", scene.floats[6], scene.floats);
    println!("cuts {:?}", skate_data::ice_camera::scene_cuts(&bytes, scene.hash).unwrap());
    for (i, t) in scene_tracks(&bytes, scene.hash).unwrap().iter().enumerate() {
        let times: Vec<f32> = t.keys.iter().map(|k| k.time).collect();
        let spaces: Vec<_> = t.segments.iter().map(|s| (s.eye_space.mode, s.eye_space.avatar, s.look_space.mode, s.look_space.avatar)).collect();
        println!("take {i}: length {} keys {} times {times:?} spaces {spaces:?}", t.length, t.keys.len());
        println!("  bounds {:?} records {:?}", t.bounds, t.records);
        for s in [10.0, 12.0, 14.0, 16.0, 16.5, 17.0, 18.0, 18.16, 19.0, 20.0] {
            if let Some(x) = t.sample(s) {
                println!("  t {s}: eye {:?} look {:?} lens {:.1} mm fov {:.1} deg", x.eye, x.look, x.lens_mm, x.fov_radians().to_degrees());
            }
        }
        if let (Some(a), Some(b)) = (t.keys.first(), t.keys.last()) {
            println!("  first eye {:?} look {:?} / last eye {:?} look {:?}", a.eye, a.look, b.eye, b.look);
        }
    }
}

#[test]
#[ignore = "needs the disc's ice_000.bin (SKATE3_ICE)"]
fn scenes_with_depth_of_field_takes() {
    let Some(bytes) = ice() else { panic!("set SKATE3_ICE") };
    let ice_path = PathBuf::from(std::env::var_os("SKATE3_ICE").unwrap());
    let table = std::fs::read(ice_path.with_file_name("scene_000.bin")).expect("scene_000.bin beside ice_000.bin");
    let scenes = skate_data::scene_table::parse(&table).unwrap();
    let mut with = Vec::new();
    for s in &scenes {
        let Ok(focus) = skate_data::ice_camera::take_focus(&bytes, s.hash) else { continue };
        let on: Vec<_> = focus.iter().enumerate().filter_map(|(i, f)| f.map(|f| (i, f))).collect();
        if !on.is_empty() {
            with.push((s.name.clone(), on));
        }
    }
    println!("{} of {} scenes have DOF takes", with.len(), scenes.len());
    println!("names: {:?}", with.iter().map(|w| w.0.as_str()).collect::<Vec<_>>());
    for (name, takes) in with.iter().take(40) {
        println!("{name}: {:?}", takes.iter().map(|(i, f)| (*i, f.near, f.far, f.falloff, f.intensity, f.relative)).collect::<Vec<_>>());
    }
    assert!(!with.is_empty());
}

#[test]
fn fisheye_strength_follows_the_override_and_the_multiplier() {
    use skate_data::ice_camera::{TakeFisheye, FISHEYE_MULTIPLIER_SCALE};
    // Two segments with a hard key at 1 s (records 0 and 2): on at 0.21 (strength 1), then off.
    let take = TakeFisheye { bounds: vec![0.0, 1.0, 2.0], records: vec![0, 2], on: vec![true, false], multiplier: vec![0.21, 0.21, 0.0, 0.0] };
    assert!((take.strength(0.5).unwrap() - 0.21 * FISHEYE_MULTIPLIER_SCALE).abs() < 1e-6);
    assert!((take.strength(0.5).unwrap() - 1.0).abs() < 1e-5);
    assert_eq!(take.strength(1.5), None);
    // A soft segment blends its two keys; a zero multiplier switches the lens off.
    let take = TakeFisheye { bounds: vec![0.0, 2.0], records: vec![0], on: vec![true], multiplier: vec![0.0, 0.42] };
    assert_eq!(take.strength(0.0), Some(0.0));
    assert!((take.strength(1.0).unwrap() - 1.0).abs() < 1e-5);
    assert_eq!(TakeFisheye::default().strength(0.0), None);
}

#[test]
#[ignore = "needs the disc's scene_000.bin and ice_000.bin (SKATE3_ICE beside the scene table)"]
fn scenes_with_fisheye_keys() {
    let Some(bytes) = ice() else { panic!("set SKATE3_ICE") };
    let ice_path = PathBuf::from(std::env::var_os("SKATE3_ICE").unwrap());
    let table = std::fs::read(ice_path.with_file_name("scene_000.bin")).expect("scene_000.bin beside ice_000.bin");
    let scenes = skate_data::scene_table::parse(&table).unwrap();
    let take = |name: &str| {
        let scene = scenes.iter().find(|s| s.name == name).unwrap();
        skate_data::ice_camera::take_fisheye(&bytes, scene.hash).unwrap()
    };
    let keyed = scenes.iter().filter(|s| skate_data::ice_camera::take_fisheye(&bytes, s.hash)
        .is_ok_and(|t| t.iter().flatten().any(|f| f.on.contains(&true)))).count();
    println!("{keyed} of {} scenes key the fisheye", scenes.len());
    assert_eq!(keyed, 45);
    // The lessons run on the resting lens.
    assert!(take("tut_sksc_01").iter().all(Option::is_none));
    // The film enders switch it off.
    let ender = take("08_Film_Ender_Outro");
    assert_eq!(ender[0].as_ref().unwrap().strength(1.0), Some(0.0));
    // A race start with three takes cut at hard keys: records 0, 2, 4 and raw multipliers 54, 36, 40 of 256.
    let slap = take("Sk3_RaceStarts_2_Slap_02");
    let slap = slap[0].as_ref().unwrap();
    assert_eq!(slap.records, [0, 2, 4]);
    for (k, raw) in [54.0f32, 36.0, 40.0].into_iter().enumerate() {
        let t = 0.5 * (slap.bounds[k] + slap.bounds[k + 1]);
        let want = raw / 256.0 * skate_data::ice_camera::FISHEYE_MULTIPLIER_SCALE;
        assert!((slap.strength(t).unwrap() - want).abs() < 1e-4, "segment {k}: {:?}", slap.strength(t));
    }
}
