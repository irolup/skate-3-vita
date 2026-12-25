//! Phase 5 C11g: the NIS player, retail's in-engine cutscenes as the lessons use them (the Skate School demos: Benny
//! Fairfax does the lesson's move). Upstream `skate-game/src/nis_player.rs` (PR #68, with `ba3527c0`'s scene frame),
//! without Bevy: the scene of the table, its first actor posed with the scene's clip in the scene frame, the camera on
//! the take the cut list names, the end after the scene's length. The files are `nis.pak` (vita-bake `nis`).
//! CN2: a scene's cast is the player (their own look and rig) and up to three roster models (`Scene::cast`); crowds,
//! AI skaters and peds drop (Vita memory cut). The scene's objects (`zprop_*`) come after the people.
//! NOT RETAIL YET: no depth of field; no speech inside the scene (as
//! upstream); the scene table's own "can skip" answer is not read.
use crate::trick_demo::{native_matrix, pose_compact_into, pose_parents, Reader};
use glam::{Mat4, Quat, Vec3};
use skate_core::camera_track::CameraTrack;
use skate_data::scene_clip_compact::Compact;
use skate_data::scene_table::Scene;
use skate_sim::challenges::teams::CastSlot;
use skate_sim::live::{Snapshot, Transform};

/// The pack's folder, relative to the asset root.
pub const ROOT: &str = "nis";
/// Reads up to `len` bytes of a file of the pack from `offset` (fewer at the file's end): a cutscene's clips are read a
/// window of frames at a time, so that no block of its own is bigger than 100 KB (the heap has no room for more).
pub type RangeReader<'a> = &'a dyn Fn(&str, usize, usize) -> Result<Vec<u8>, String>;
/// Record kinds whose skip also waits for a minimum clip time (82820068: 0x0C, 0x0F, 0x12; upstream research b1028).
const TIMED_SKIP_KINDS: [u32; 3] = [0x0C, 0x0F, 0x12];
/// That minimum (float 82060C50 = 2.0).
const SKIP_MIN_SECONDS: f32 = 2.0;

/// The scene frame in the map: the record's origin and facing ((0, 0, -1) = unturned). The lesson demos sit at the
/// origin; the clip is authored in this frame, the camera keys are map space (upstream `ba3527c0`).
fn scene_frame(scene: &Scene) -> Mat4 {
    let at = Vec3::new(scene.floats[0], scene.floats[1], scene.floats[2]);
    let facing = Vec3::new(scene.floats[3], scene.floats[4], scene.floats[5]);
    let turn = if facing.length_squared() > 1e-6 { Quat::from_rotation_arc(Vec3::NEG_Z, facing.normalize()) } else { Quat::IDENTITY };
    Mat4::from_rotation_translation(turn, at)
}

/// A located outro's frame (retail's look-at frame 825316E8, upstream b1078): scene -Z along the facing (pitch
/// kept), X level. [inferred: up = world Y.]
fn located_frame(at: Vec3, facing: Vec3) -> Mat4 {
    if facing.length_squared() <= 1e-6 || facing.normalize().cross(Vec3::Y).length_squared() <= 1e-6 {
        return Mat4::from_translation(at);
    }
    Mat4::look_to_rh(at, facing, Vec3::Y).inverse()
}

/// The frame of a scene that stands on the ground (828230A8): the facing without its height ((0, 0, -1) when nothing is
/// left), laid on the ground whose normal is `up`.
fn ground_frame(at: Vec3, up: Vec3, facing: Vec3) -> Mat4 {
    let level = facing.with_y(0.0);
    let level = if level == Vec3::ZERO { Vec3::NEG_Z } else { level };
    let along = level - up * up.dot(level);
    Mat4::look_to_rh(at, along.normalize_or(Vec3::NEG_Z), up).inverse()
}

/// What a scene shows this frame: each cast member's bones (map space, in `bone_names`' order) and the camera (world
/// transform, vertical field of view).
#[derive(Default)]
pub struct View {
    pub snapshots: Vec<Snapshot>,
    pub camera: Mat4,
    pub fov: f32,
}

/// One actor of the cast with its clip.
pub struct Member {
    /// The roster model (`benny_fairfax`); empty for the player (their own mesh).
    pub model: String,
    /// A rider of a team intro: it wears this look of the living world's skaters instead of a model.
    pub look: Option<u32>,
    /// The clip's file in the pack.
    path: String,
    clip: Compact,
    /// The hierarchy the clip composes with, and the buffers of a frame (reused: no per-frame blocks).
    parents: Vec<i32>,
    globals: Vec<skate_core::animation::output::NativeMatrix>,
    matrices: Vec<Mat4>,
}

pub struct Playing {
    pub name: String,
    /// Empty: a camera-only scene (the film, photo, Hall of Meat and 1-Up intros fly the camera over the world, Phase 5 CN1).
    /// The player first when the scene has them (model empty), then the models.
    pub cast: Vec<Member>,
    scene: Scene,
    time: f32,
    /// The scene frame: the record's origin, or a located outro's place.
    frame: Mat4,
    /// Camera keys of space 3 sit in the frame (828F36B0).
    located: bool,
    tracks: Vec<CameraTrack>,
    /// The scene's cut list (scene time, take).
    cuts: Vec<(f32, usize)>,
}

impl Playing {
    /// Loads `name`'s scene from the pack. An error means the scene is not shown (the caller reports it finished).
    /// `outro`: a win's scene, placed where it says; its first actor is the player (research b1082). `team`: a team intro's
    /// people by actor slot, in the same place.
    pub fn load(name: &str, outro: Option<&skate_data::career_rows::OutroScene>, team: Option<&[CastSlot]>, read: Reader, range: RangeReader, has_model: &dyn Fn(&str) -> bool) -> Result<Self, String> {
        let table = skate_data::scene_table::parse(&read(&format!("{ROOT}/scene_000.bin"))?)?;
        let scene = table.into_iter().find(|s| s.name == name).ok_or("not in the scene table")?;
        let mut cast = Vec::new();
        // Each actor with who wears it: the player's own mesh, a skater's look, or (neither) the actor's model.
        let mut actors: Vec<(&skate_data::scene_table::SceneActor, bool, Option<u32>)> = Vec::new();
        if let Some(team) = team {
            for (actor, slot) in scene.team_cast().into_iter().zip(team) {
                match slot {
                    CastSlot::Empty => {}
                    // the player comes first (their mesh is the cast's first member)
                    CastSlot::Player => actors.insert(0, (actor, true, None)),
                    CastSlot::Rider(look) => actors.push((actor, false, Some(*look))),
                }
            }
        } else {
            let (cast, winner) = if outro.is_some() { scene.win_cast(has_model) } else { (scene.cast(has_model), false) };
            actors.extend(cast.into_iter().enumerate().map(|(n, a)| (a, a.is_player() || (winner && n == 0), None)));
        }
        for (actor, player, look) in actors {
            let file = actor.clip.rsplit('/').next().unwrap_or_default();
            // A clip the pack lacks drops its actor (the lesson demos keep their one).
            let path = format!("{ROOT}/anim/{file}.ncl");
            let Ok(head) = range(&path, 0, 8192) else { continue };
            let model = if player || look.is_some() { String::new() } else { actor.model_key().to_owned() };
            let mut clip = Compact::open(&head)?;
            clip.prepare(0.0, &|o, l| range(&path, o, l))?;
            cast.push(Member { model, look, path, parents: pose_parents(&clip.parents), clip, globals: Vec::new(), matrices: Vec::new() });
        }
        let ice = read(&format!("{ROOT}/ice_000.bin"))?;
        // No camera block: the gameplay camera stays.
        let tracks = skate_data::ice_camera::scene_tracks(&ice, scene.hash).unwrap_or_default();
        let cuts = skate_data::ice_camera::scene_cuts(&ice, scene.hash).unwrap_or_default();
        let located = outro.filter(|o| o.located);
        let frame = located.map_or_else(|| scene_frame(&scene), |o| {
            let (at, facing) = (Vec3::from_array(o.position), Vec3::from_array(o.direction));
            if scene.on_ground() {
                ground_frame(at, o.up.map_or(Vec3::Y, Vec3::from_array), facing)
            } else {
                located_frame(at, facing)
            }
        });
        Ok(Self { name: name.to_owned(), cast, scene, time: 0.0, frame, located: located.is_some(), tracks, cuts })
    }

    pub fn length(&self) -> f32 {
        self.scene.length()
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    /// Advances the scene; false once its length is over.
    pub fn advance(&mut self, seconds: f32) -> bool {
        self.time += seconds;
        self.time < self.scene.length()
    }

    /// Whether a skip press ends the scene now (the lessons, kind 0x13: at any time).
    pub fn may_skip(&self) -> bool {
        !TIMED_SKIP_KINDS.contains(&(self.scene.kind >> 24)) || self.time >= SKIP_MIN_SECONDS
    }

    /// The camera now: the take the cut list shows, sampled on scene time (None: no takes).
    fn camera(&self) -> Option<(Mat4, f32)> {
        let take = skate_data::ice_camera::take_at(&self.cuts, self.time).unwrap_or(0);
        let sample = self.tracks.get(take)?.sample(self.time)?;
        // Track space is Z-up and maps to the map as (y, z, x); the lessons' keys are points fixed in the map.
        let point = |[x, y, z]: [f32; 3]| Vec3::new(y, z, x);
        let placed = |p: [f32; 3], mode: i32| if self.located && mode == 3 { self.frame.transform_point3(point(p)) } else { point(p) };
        // DUTCH is in turns: the camera rolls by -dutch turns about its forward axis.
        let camera = Mat4::look_at_rh(placed(sample.eye, sample.eye_space.mode as i32), placed(sample.look, sample.look_space.mode as i32), Vec3::Y).inverse()
            * Mat4::from_rotation_z(-sample.dutch * std::f32::consts::TAU);
        Some((camera, sample.fov_radians()))
    }

    /// The cast and the camera now into `view`: one snapshot per member, in `cast` order (the snapshots' buffers are
    /// reused). `bone_names`: the simulation rig's bones. False: nothing to show (no camera block, no pose).
    pub fn view(&mut self, bone_names: &[String], view: &mut View, range: RangeReader) -> bool {
        if self.cast.is_empty() {
            // camera only: the take's own view, none (the gameplay camera stays) without a camera block
            let Some((camera, fov)) = self.camera() else { return false };
            view.snapshots.clear();
            (view.camera, view.fov) = (camera, fov);
            return true;
        }
        let frame = self.frame;
        view.snapshots.resize_with(self.cast.len(), || Snapshot { root: Transform::IDENTITY, bones: Vec::new(), camera: Transform::IDENTITY, fov: 1.0 });
        let mut hips_at = Vec3::ZERO;
        for (n, member) in self.cast.iter_mut().enumerate() {
            let time = self.time;
            let path = &member.path;
            if let Err(e) = member.clip.prepare(time, &|o, l| range(path, o, l)) {
                println!("NIS {}: {e}", self.name);
                return false;
            }
            let clip = &member.clip;
            if !pose_compact_into(clip, &member.parents, self.time.min((clip.duration() - 1.0 / clip.fps).max(0.0)), &mut member.globals) {
                return false;
            }
            member.matrices.clear();
            member.matrices.extend(member.globals.iter().copied().map(|g| frame * native_matrix(g)));
            if n == 0 {
                let hips = clip.bone_names.iter().position(|n| n == "HIPS").unwrap_or(0);
                hips_at = member.matrices[hips].w_axis.truncate();
            }
            let bones = &mut view.snapshots[n].bones;
            bones.clear();
            bones.extend(bone_names.iter().map(|name| clip.bone_names.iter().position(|b| b == name).map_or(Mat4::IDENTITY, |i| member.matrices[i])));
        }
        let (camera, fov) = self.camera().unwrap_or_else(|| (Mat4::look_at_rh(hips_at + Vec3::new(3.0, 1.0, 3.0), hips_at, Vec3::Y).inverse(), 1.0));
        (view.camera, view.fov) = (camera, fov);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The baked pack's files unpacked or the pack itself (`SKATE3_NIS_PACK=<nis.pak>`): every lesson scene loads,
    /// the camera stays near the actor for the whole scene, the scene ends at its length.
    #[test]
    fn the_lesson_demos_play_with_the_camera_near_the_actor() {
        let Some(path) = std::env::var_os("SKATE3_NIS_PACK") else {
            eprintln!("skipped: SKATE3_NIS_PACK not set");
            return;
        };
        let pack = std::fs::read(path).unwrap();
        let index = vita_pack::files::index_of(&pack).unwrap();
        let read = |p: &str| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| pack[at as usize..][..len].to_vec()).ok_or_else(|| format!("{p}: not in the pack"));
        let range = |p: &str, o: usize, l: usize| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| pack[at as usize + o.min(len)..][..l.min(len.saturating_sub(o))].to_vec()).ok_or_else(|| format!("{p}: not in the pack"));
        let names: Vec<String> = ["HIPS", "SKATEBOARD_ROOT"].map(String::from).to_vec();
        for n in [1, 2, 3, 5, 6, 7, 8, 10, 11, 12] {
            let mut playing = Playing::load(&format!("tut_sksc_{n:02}"), None, None, &read, &range, &|_| true).unwrap();
            assert_eq!(playing.cast[0].model, "benny_fairfax");
            assert!(playing.may_skip(), "a lesson skips at once");
            // The camera looks at the actor for most of the scene (some shots let them ride out of frame).
            let (mut framed, mut samples) = (0, 0);
            loop {
                let mut view = View::default();
                assert!(playing.view(&names, &mut view, &range));
                assert!(view.camera.is_finite() && view.fov > 0.05 && view.fov < 2.8);
                // The hips or the board (some shots are at the feet).
                let off = view.snapshots[0].bones.iter().map(|b| {
                    (-view.camera.z_axis.truncate()).angle_between(b.w_axis.truncate() - view.camera.w_axis.truncate()).to_degrees()
                }).fold(f32::MAX, f32::min);
                samples += 1;
                framed += usize::from(off < 45.0);
                if !playing.advance(0.25) {
                    break;
                }
            }
            eprintln!("{}: {:.1} s, the actor in front of the camera in {framed} of {samples} samples", playing.name, playing.length());
            // Lesson 11 is a knee-high shot travelling beside the actor, often with neither in the middle half.
            assert!(framed * 2 >= samples, "{}: {framed} of {samples}", playing.name);
        }
    }

    /// The three team intros (contests and races) load with both teams in place and play to their end.
    #[test]
    fn the_team_intros_play_with_both_teams() {
        let Some(path) = std::env::var_os("SKATE3_NIS_PACK") else {
            eprintln!("skipped: SKATE3_NIS_PACK not set");
            return;
        };
        let pack = std::fs::read(path).unwrap();
        let index = vita_pack::files::index_of(&pack).unwrap();
        let file = |p: &str| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| &pack[at as usize..][..len]).ok_or_else(|| format!("{p}: not in the pack"));
        let read = |p: &str| file(p).map(<[u8]>::to_vec);
        let range = |p: &str, o: usize, l: usize| file(p).map(|b| b[o.min(b.len())..][..l.min(b.len().saturating_sub(o))].to_vec());
        let names: Vec<String> = ["HIPS", "SKATEBOARD_ROOT"].map(String::from).to_vec();
        let at = skate_data::career_rows::OutroScene { scene: String::new(), located: true, position: [100., 5., -30.], direction: [1., -0.4, 0.], up: None };
        use CastSlot::{Empty, Player, Rider};
        for (scene, cast, members) in [("dom_intro", vec![Player, Rider(1), Empty, Rider(2), Rider(3)], 4), ("dom_intro_01", vec![Player, Rider(1), Rider(2), Rider(3), Rider(4), Rider(5)], 6),
            ("Goofy_vs_Regular", vec![Rider(3), Rider(4), Rider(5), Player, Rider(1), Rider(2)], 6)] {
            let mut playing = Playing::load(scene, Some(&at), Some(&cast), &read, &range, &|_| false).unwrap();
            assert_eq!(playing.cast.len(), members, "{scene}");
            assert!(playing.cast[0].look.is_none() && playing.cast[1..].iter().all(|m| m.look.is_some() && m.model.is_empty()), "{scene}: the player first");
            let mut near = 0;
            loop {
                let mut view = View::default();
                assert!(playing.view(&names, &mut view, &range), "{scene}");
                assert!(view.camera.is_finite());
                let hips = view.snapshots.iter().map(|s| s.bones[0].w_axis.truncate()).collect::<Vec<_>>();
                assert!(hips.iter().all(|h| h.distance(Vec3::from_array(at.position)) < 40.0), "{scene}: at its place {hips:?}");
                near += usize::from(hips.iter().any(|h| (-view.camera.z_axis.truncate()).angle_between(*h - view.camera.w_axis.truncate()).to_degrees() < 45.0));
                if !playing.advance(0.5) {
                    break;
                }
            }
            eprintln!("{scene}: {:.1} s, someone in view in {near} samples", playing.length());
            assert!(near as f32 >= playing.length(), "{scene}: {near}");
        }
    }

    /// A measuring aid for `sim-oracle nis-ground`: with `NIS_FEET_OUT=<file>`, each win and team scene's skaters, their
    /// lowest foot bone and hips in the scene's own frame (scene, actor, time, foot, hips), four samples a second.
    #[test]
    fn the_scenes_feet_for_the_ground_check() {
        let (Some(path), Some(out)) = (std::env::var_os("SKATE3_NIS_PACK"), std::env::var_os("NIS_FEET_OUT")) else {
            eprintln!("skipped: SKATE3_NIS_PACK or NIS_FEET_OUT not set");
            return;
        };
        let pack = std::fs::read(path).unwrap();
        let index = vita_pack::files::index_of(&pack).unwrap();
        let read = |p: &str| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| pack[at as usize..][..len].to_vec()).ok_or_else(|| format!("{p}: not in the pack"));
        let table = skate_data::scene_table::parse(&read("nis/scene_000.bin").unwrap()).unwrap();
        let mut text = String::new();
        for scene in table.iter().filter(|s| s.name.contains("Win") || s.name.contains("dom_intro") || s.name.contains("RaceEnd") || s.name == "Goofy_vs_Regular" || s.name == "Online_Celeb_03" || s.name == "TestFlythrough1") {
            for (i, actor) in scene.actors.iter().enumerate().filter(|(_, a)| a.kind == "dynamic") {
                let Ok(bytes) = read(&format!("{ROOT}/anim/{}.ncl", actor.clip.rsplit('/').next().unwrap())) else { continue };
                let mut clip = Compact::open(&bytes[..bytes.len().min(8192)]).unwrap();
                let parents = pose_parents(&clip.parents);
                let (mut time, mut globals) = (0.0, Vec::new());
                while time < scene.length() {
                    clip.prepare(time, &|o, l| Ok(bytes[o.min(bytes.len())..(o + l).min(bytes.len())].to_vec())).unwrap();
                    assert!(pose_compact_into(&clip, &parents, time.min((clip.duration() - 1.0 / clip.fps).max(0.0)), &mut globals));
                    let at = |n: &str| clip.bone_names.iter().position(|b| b == n).map(|b| native_matrix(globals[b]).w_axis.truncate());
                    let hips = at("HIPS").unwrap();
                    // a leg's length from the hips: the clips also have helper bones that stay behind metres away
                    let lowest = clip.bone_names.iter().filter(|n| n.contains("TOE") || n.contains("FOOT") || n.contains("ANKLE")).filter_map(|n| at(n))
                        .filter(|p| p.distance(hips) < 1.3).min_by(|a, b| a.y.total_cmp(&b.y));
                    let foot = lowest.unwrap_or_else(|| panic!("no feet: {:?}", clip.bone_names));
                    if time == 0.0 {
                        let feet: Vec<_> = clip.bone_names.iter().filter(|n| n.contains("TOE") || n.contains("FOOT") || n.contains("ANKLE")).map(|n| format!("{n} {:.2}", at(n).unwrap().distance(hips))).collect();
                        println!("{} {i}: {}", scene.name, feet.join(", "));
                    }
                    text += &format!("{}\t{i}\t{time}\t{}\t{}\t{}\t{}\t{}\t{}\n", scene.name, foot.x, foot.y, foot.z, hips.x, hips.y, hips.z);
                    time += 0.25;
                }
            }
        }
        std::fs::write(out, text).unwrap();
    }

    /// A scene on the ground drops its row's tilt and lies on the slope.
    #[test]
    fn a_scene_on_the_ground_loses_the_tilt_of_its_row() {
        let (at, tilted) = (Vec3::new(3., 1., 2.), Vec3::new(0.59, -0.37, 0.));
        let flat = ground_frame(at, Vec3::Y, tilted);
        assert!(flat.transform_point3(Vec3::new(2., 0., -4.)).abs_diff_eq(Vec3::new(7., 1., 4.), 1e-5), "level, 4 m ahead and 2 m to the right");
        let up = Vec3::new(-0.6, 0.8, 0.);
        let slope = ground_frame(at, up, tilted);
        assert!(slope.transform_point3(Vec3::NEG_Z).abs_diff_eq(at + Vec3::new(0.8, 0.6, 0.), 1e-5), "ahead goes up the slope");
        assert!(slope.transform_vector3(Vec3::Y).abs_diff_eq(up, 1e-5));
        assert!(ground_frame(at, Vec3::Y, Vec3::NEG_Y * 148.0).transform_vector3(Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_Z, 1e-5), "no facing left");
    }

    /// Every race's and contest's placed intro and win in the packs loads, upright on the ground the bake found.
    #[test]
    fn the_placed_scenes_of_the_pack_stand_on_the_ground() {
        let (Some(career), Some(nis)) = (std::env::var_os("SKATE3_CAREER_PACK"), std::env::var_os("SKATE3_NIS_PACK")) else {
            eprintln!("skipped: SKATE3_CAREER_PACK, SKATE3_NIS_PACK not set");
            return;
        };
        let (career, nis) = (std::fs::read(career).unwrap(), std::fs::read(nis).unwrap());
        let index = vita_pack::files::index_of(&nis).unwrap();
        let read = |p: &str| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| nis[at as usize..][..len].to_vec()).ok_or_else(|| format!("{p}: not in the pack"));
        let range = |p: &str, o: usize, l: usize| read(p).map(|b| b[o.min(b.len())..(o + l).min(b.len())].to_vec());
        fn walk(v: &serde_json::Value, out: &mut Vec<skate_data::career_rows::OutroScene>) {
            match v {
                serde_json::Value::Object(o) if o.contains_key("located") && o.contains_key("up") => out.push(serde_json::from_value(v.clone()).unwrap()),
                serde_json::Value::Object(o) => o.values().for_each(|v| walk(v, out)),
                serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        let mut shown = 0;
        for (path, at, len) in vita_pack::files::index_of(&career).unwrap() {
            if !path.starts_with("private/career/ch/") {
                continue;
            }
            let file = skate_data::career_rows::ChallengeFile::decode(&career[at as usize..][..len]).unwrap();
            let mut scenes = Vec::new();
            walk(&serde_json::to_value(&file.row).unwrap(), &mut scenes);
            for o in scenes.iter().filter(|o| o.located) {
                let playing = Playing::load(&o.scene, Some(o), None, &read, &range, &|_| false).unwrap();
                if !playing.scene.on_ground() {
                    assert_eq!(o.scene, "TestFlythrough1", "{}: only the fly-by is not on the ground", file.id);
                    continue;
                }
                // the park DLC's contest has no map to ask
                assert_eq!(o.up.is_none(), file.id == "vert_skp5_01", "{}: {}", file.id, o.scene);
                assert!(playing.frame.y_axis.y > 0.9 && playing.frame.w_axis.truncate().distance(Vec3::from_array(o.position)) < 1e-3, "{}: {}", file.id, o.scene);
                shown += 1;
            }
        }
        println!("{shown} placed scenes");
        assert_eq!(shown, 46, "13 team intros and 33 ends");
    }

    /// The career's own scenes, between challenges (career_shows.rs): each plays from the pack, and those after a trip
    /// play where the trip took the player (the tiles stay around the player).
    #[test]
    fn the_careers_scenes_play_where_its_trips_end() {
        let (Some(career), Some(nis)) = (std::env::var_os("SKATE3_CAREER_PACK"), std::env::var_os("SKATE3_NIS_PACK")) else {
            eprintln!("skipped: SKATE3_CAREER_PACK, SKATE3_NIS_PACK not set");
            return;
        };
        let (career, nis) = (std::fs::read(career).unwrap(), std::fs::read(nis).unwrap());
        let index = vita_pack::files::index_of(&nis).unwrap();
        let has = |p: &str| index.iter().any(|e| e.0 == p);
        let read = |p: &str| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| nis[at as usize..][..len].to_vec()).ok_or_else(|| format!("{p}: not in the pack"));
        let range = |p: &str, o: usize, l: usize| read(p).map(|b| b[o.min(b.len())..(o + l).min(b.len())].to_vec());
        let spots = vita_pack::files::index_of(&career).unwrap().into_iter().find(|e| e.0 == skate_data::career_pack::SPOTS)
            .map(|(_, at, len)| skate_data::career_rows::decode_spots(&career[at as usize..][..len]).unwrap());
        let Some(spots) = spots else {
            eprintln!("skipped: the career pack is from before the spots");
            return;
        };
        let names: Vec<String> = ["HIPS", "SKATEBOARD_ROOT"].map(String::from).to_vec();
        for (scene, spot) in [("02_Reda_Passes_Baton", None), ("03_Reda_Leaves_Shingo", None), ("Create_start_intro", Some("tele_chan_to_start_prog_dest_locator_01")),
            ("04_Meet_Photographers", Some("tele_start_to_chan_dest_locator_01")), ("billboard_1", Some("Z_UN_Billboard_1")), ("billboard_2", Some("Z_DT_Billboard_2")),
            ("billboard_3", Some("Z_IN_Billboard_3")), ("billboard_4", Some("Z_UN_Billboard_4")), ("billboard_5", Some("Z_IN_Billboard_5"))] {
            let mut playing = Playing::load(scene, None, None, &read, &range, &|k| has(&format!("nis/looks/{k}.skater"))).unwrap();
            let cast: Vec<String> = playing.cast.iter().map(|m| if m.model.is_empty() { "the player".into() } else { m.model.clone() }).collect();
            let (mut far, mut first) = (0.0f32, None);
            let at = spot.map(|s| glam::Vec4::from_array(spots[s][3]).truncate());
            loop {
                let mut view = View::default();
                assert!(playing.view(&names, &mut view, &range), "{scene} at {}", playing.time());
                assert!(view.camera.is_finite() && (0.1..2.5).contains(&view.fov), "{scene}: {}", view.fov);
                let eye = view.camera.w_axis.truncate();
                first.get_or_insert((eye, view.snapshots.iter().map(|s| s.bones[0].w_axis.truncate()).collect::<Vec<_>>()));
                far = far.max(at.map_or(0.0, |at| at.distance(eye)));
                if !playing.advance(0.5) {
                    break;
                }
            }
            eprintln!("{scene}: {:.1} s, {cast:?}, audio {}, camera up to {far:.0} m from the player, starts {first:.0?}", playing.length(), has(&format!("nis/audio/{scene}.ima")));
            assert!(playing.length() > 2.0);
            let who: &[&str] = match scene {
                "02_Reda_Passes_Baton" | "03_Reda_Leaves_Shingo" => &["the player", "reda", "shingo"],
                "04_Meet_Photographers" => &["the player", "attiba_jefferson", "skate_ambassador", "michael_burnette", "zprop_dumpster", "zprop_garbage_can", "zprop_picnicTable_wood", "zprop_rail"],
                _ => &[], // camera only
            };
            assert_eq!(cast, who, "{scene}");
            // Its objects fall out of the sky and end where they landed.
            for n in playing.cast.iter().enumerate().filter(|(_, m)| m.model.starts_with("zprop_")).map(|(n, _)| n).collect::<Vec<_>>() {
                let mut again = Playing::load(scene, None, None, &read, &range, &|k| has(&format!("nis/looks/{k}.skater"))).unwrap();
                let mut path = Vec::new();
                loop {
                    let mut view = View::default();
                    assert!(again.view(&names, &mut view, &range));
                    let (at, eye) = (view.snapshots[n].bones[0].w_axis.truncate(), view.camera.w_axis.truncate());
                    let ahead = (-view.camera.z_axis.truncate()).angle_between(at - eye).to_degrees() < 40.0;
                    path.push((again.time(), at, ahead));
                    if !again.advance(0.1) {
                        break;
                    }
                }
                let end = path.last().unwrap().1;
                let top = path.iter().map(|p| p.1.y).fold(f32::MIN, f32::max);
                let landed = path.iter().find(|p| p.1.distance(end) < 0.2).unwrap().0;
                let seen: Vec<f32> = path.iter().filter(|p| p.2).map(|p| p.0).collect();
                eprintln!("    {}: from {:.1} m up, down at {landed:.1} s at {end:.1}, in front of the camera in {} of {} samples ({:?}..)", again.cast[n].model, top - end.y, seen.len(), path.len(), seen.first());
                assert!(top - end.y > 2.0 && !seen.is_empty(), "{}", again.cast[n].model);
            }
        }
    }

    /// Phase 5 CN2: every pro intro loads with the player first and its models after, and plays to its end.
    #[test]
    fn the_pro_intros_play_with_the_player_and_the_pros() {
        let Some(path) = std::env::var_os("SKATE3_NIS_PACK") else {
            eprintln!("skipped: SKATE3_NIS_PACK not set");
            return;
        };
        let pack = std::fs::read(path).unwrap();
        let index = vita_pack::files::index_of(&pack).unwrap();
        let has = |p: &str| index.iter().any(|e| e.0 == p);
        let read = |p: &str| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| pack[at as usize..][..len].to_vec()).ok_or_else(|| format!("{p}: not in the pack"));
        let range = |p: &str, o: usize, l: usize| index.iter().find(|e| e.0 == p).map(|&(_, at, len)| pack[at as usize + o.min(len)..][..l.min(len.saturating_sub(o))].to_vec()).ok_or_else(|| format!("{p}: not in the pack"));
        let names: Vec<String> = ["HIPS", "SKATEBOARD_ROOT"].map(String::from).to_vec();
        let table = skate_data::scene_table::parse(&read("nis/scene_000.bin").unwrap()).unwrap();
        let mut shown = 0;
        for scene in table.iter().filter(|s| s.name.contains("_ProChallenge_")) {
            let mut playing = Playing::load(&scene.name, None, None, &read, &range, &|k| has(&format!("nis/looks/{k}.skater"))).unwrap();
            if playing.cast.is_empty() {
                eprintln!("{}: not in the pack", scene.name);
                continue; // a scene no challenge names is not baked
            }
            assert!(playing.cast.iter().filter(|m| !m.model.starts_with("zprop_")).count() <= 1 + skate_data::scene_table::MAX_CAST);
            let players = playing.cast.iter().filter(|m| m.model.is_empty()).count();
            assert!(players <= 1 && (players == 0 || playing.cast[0].model.is_empty()), "{}: the player comes first", scene.name);
            loop {
                let mut view = View::default();
                assert!(playing.view(&names, &mut view, &range));
                assert_eq!(view.snapshots.len(), playing.cast.len());
                assert!(view.camera.is_finite());
                if !playing.advance(0.5) {
                    break;
                }
            }
            eprintln!("{}: {:.1} s, cast {:?}, clips (frames x bones) {:?}", scene.name, playing.length(), playing.cast.iter().map(|m| m.model.as_str()).collect::<Vec<_>>(),
                playing.cast.iter().map(|m| (m.clip.frame_count(), m.clip.bone_names.len())).collect::<Vec<_>>());
            shown += 1;
        }
        assert!(shown >= 15, "{shown} pro intros");
    }
}
