//! Phase 5 C11g: the lesson demos on the Vita's main thread. The sim asks for a scene (`Shared::nis`) and holds the
//! world; this loads it from `nis.pak` (read from the card a file at a time), draws its actor in the player's place with
//! the scene's camera, and reports the end (`Shared::nis_done`). Cross skips, with no prompt, as retail (825EFF98).
//! Without the pack the sim's NIS events are done at once.
use crate::lab::Shared;
use crate::nis_scene::{Playing, ROOT};
use glam::Mat4;
use skate_data::career_rows::OutroScene;
use vita_render::scene::Scene;

const PACK: &str = "nis.pak";

#[derive(Default)]
pub struct Nis {
    /// The pack was looked for: whether it is there.
    mounted: Option<bool>,
    /// The serial of the request taken last.
    serial: u32,
    playing: Option<Active>,
}

/// The scene on screen and what its cast needs.
struct Active {
    playing: Playing,
    /// The cast's first member is a model drawn in the player's place (the lessons): its binding. None: the player's
    /// own mesh (the player's binding comes from the caller) or a camera-only scene.
    main: Option<crate::skin::Binding>,
    /// The other members: cast index, binding (None: the player's, which the living world's looks share), look index among
    /// the scene's NPC looks.
    extras: Vec<(usize, Option<crate::skin::Binding>, u8)>,
    /// Their palettes this frame, by `extras` order.
    palettes: Vec<Vec<Mat4>>,
    /// Where each stands (map space), for the culling.
    centers: Vec<glam::Vec3>,
    /// This frame's view, its buffers reused.
    view: crate::nis_scene::View,
    /// How many NPC looks the scene found loaded (its own come after).
    looks_base: usize,
}

fn read(p: &str) -> Result<Vec<u8>, String> {
    skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(p)).map_err(|e| format!("{p}: {e}"))
}

/// A range of a pack file straight from the card (the clips' windows); a file in memory is sliced.
fn range(p: &str, offset: usize, len: usize) -> Result<Vec<u8>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let path = std::path::Path::new(crate::packs::ROOT).join(p);
    let Some((pack, base, total)) = skate_data::vfs::disk_location(&path) else {
        let all = skate_data::vfs::read(&path).map_err(|e| format!("{p}: {e}"))?;
        return Ok(all[offset.min(all.len())..][..len.min(all.len().saturating_sub(offset))].to_vec());
    };
    let len = len.min(total.saturating_sub(offset));
    let mut file = std::fs::File::open(&*pack).map_err(|e| format!("{}: {e}", pack.display()))?;
    file.seek(SeekFrom::Start(base + offset as u64)).map_err(|e| e.to_string())?;
    let mut bytes = vec![0u8; len];
    file.read_exact(&mut bytes).map_err(|e| format!("{p}: {e}"))?;
    Ok(bytes)
}

impl Nis {
    /// Once, on a loading screen: mounts the pack's index.
    pub fn mount(&mut self) -> bool {
        *self.mounted.get_or_insert_with(|| {
            match crate::packs::mount_on_card(&format!("{}/{PACK}", crate::packs::DIR), crate::packs::ROOT) {
                Ok(n) => {
                    println!("NIS: {PACK}, {n} files on the card");
                    true
                }
                Err(e) => {
                    println!("NIS: {PACK}: {e}; lessons start without their demos");
                    false
                }
            }
        })
    }

    /// A scene is on screen (the gameplay HUD hides meanwhile).
    pub fn showing(&self) -> bool {
        self.playing.is_some()
    }

    fn end(&mut self, scene: &mut Scene, why: &str) {
        if let Some(a) = self.playing.take() {
            println!("NIS {} {why} at {:.2} s", a.playing.name, a.playing.time());
            scene.unload_actor();
            scene.truncate_npc_looks(a.looks_base);
            if crate::speech_play::scene_audio() {
                crate::speech_play::stop();
            }
            Self::heap("after end");
        }
    }

    /// A `NIS heap` line: what the scene holds (CN2 memory check).
    fn heap(label: &str) {
        let (large, peak) = crate::alloc::large_blocks();
        println!("NIS heap {label}: large {} KiB (peak {}), small {} KiB, largest free {} MiB", large >> 10, peak >> 10, crate::alloc::small_blocks() >> 10, crate::alloc::largest_free_mib());
        crate::alloc::stage(&format!("NIS {label}"));
    }

    fn start(&mut self, name: &str, outro: Option<&OutroScene>, team: Option<&[skate_sim::challenges::teams::CastSlot]>, scene: &mut Scene, rig_names: &[String]) -> Result<(), String> {
        let started = std::time::Instant::now();
        Self::heap("before");
        let has_model = |key: &str| skate_data::vfs::is_file(&std::path::Path::new(crate::packs::ROOT).join(format!("{ROOT}/looks/{key}.skater")));
        let playing = Playing::load(name, outro, team, &read, &range, &has_model)?;
        Self::heap("clips");
        let looks_base = scene.npc_looks();
        let (mut main, mut extras) = (None, Vec::new());
        let mut loaded: Vec<(String, u8)> = Vec::new();
        for (n, member) in playing.cast.iter().enumerate() {
            if let Some(look) = member.look {
                // A team mate or opponent, in the look they ride in (as `NpcPose::look`).
                if looks_base > 0 {
                    extras.push((n, None, (look % looks_base as u32) as u8));
                }
                continue;
            }
            if member.model.is_empty() {
                continue; // the player's own mesh
            }
            let skater = vita_pack::skater::Skater::from_pack(&read(&format!("{ROOT}/looks/{}.skater", member.model))?)?;
            let binding = crate::skin::Binding::new(&skater.joints, rig_names)?;
            if n == 0 {
                scene.load_actor(&skater);
                main = Some(binding);
                continue;
            }
            // Two members in one model share the mesh.
            let look = match loaded.iter().find(|(m, _)| *m == member.model) {
                Some(&(_, look)) => look,
                None => {
                    let look = scene.add_npc_skater(&skater);
                    loaded.push((member.model.clone(), look));
                    look
                }
            };
            extras.push((n, Some(binding), look));
        }
        Self::heap("models");
        // The scene's own audio (a pro's dialogue, a filmer's talk): file `nis/audio/<scene>.ima`.
        let audio = format!("{ROOT}/audio/{name}.ima");
        if skate_data::vfs::is_file(&std::path::Path::new(crate::packs::ROOT).join(&audio)) {
            crate::speech_play::play_scene(&audio, outro.is_some());
        }
        let names: Vec<&str> = playing.cast.iter().map(|m| if m.look.is_some() { "rider" } else if m.model.is_empty() { "player" } else { m.model.as_str() }).collect();
        println!("NIS {name}: {:.1} s, {}, loaded in {} ms", playing.length(), if names.is_empty() { "camera only".to_owned() } else { names.join(", ") }, started.elapsed().as_millis());
        let palettes = vec![Vec::new(); extras.len()];
        let centers = vec![glam::Vec3::ZERO; extras.len()];
        self.playing = Some(Active { playing, main, extras, palettes, centers, view: Default::default(), looks_base });
        Ok(())
    }

    /// Once a frame. `live`: the game is on screen (a pause menu or a load holds the scene); `skip`: Cross was just
    /// pressed; `rig_names`: the simulation rig's bones.
    pub fn frame(&mut self, scene: &mut Scene, s: &mut Shared, rig_names: &[String], live: bool, skip: bool, dt: f32) {
        if self.mounted == Some(true) {
            s.nis_available = true;
        }
        // The scene went with its challenge (quit, abandoned, a new world), or the sim dropped it.
        if s.nis.is_none() || (s.challenge_running.is_none() && !s.nis_career) {
            self.end(scene, "stopped");
            if s.nis.is_some() && s.challenge_running.is_none() && !s.nis_done {
                s.nis_done = true;
            }
            return;
        }
        if s.nis_done {
            return;
        }
        if self.serial != s.nis_serial {
            // Behind the challenge's loading: once the game is on screen and the challenge HUD is up.
            if !live || !(s.challenge_hud_ready || s.nis_career) || rig_names.is_empty() {
                return;
            }
            self.serial = s.nis_serial;
            self.end(scene, "replaced");
            let name = s.nis.clone().unwrap_or_default();
            if let Err(e) = self.start(&name, s.nis_outro.as_ref(), s.nis_cast.as_deref(), scene, rig_names) {
                println!("NIS {name}: {e}: done at once");
                // A win's results must still come.
                (s.nis_done, s.nis_failed) = (true, true);
            }
            // The load's own frame time does not count.
            return;
        }
        let Some(Active { playing, .. }) = &mut self.playing else { return };
        if !live {
            return;
        }
        if skip && playing.may_skip() {
            self.end(scene, "skipped");
            s.nis_done = true;
        } else {
            let before = (playing.time() / 3.0) as u32;
            if !playing.advance(dt.min(0.1)) {
                self.end(scene, "ended");
                s.nis_done = true;
            } else if (playing.time() / 3.0) as u32 != before {
                Self::heap(&format!("{:.0} s", playing.time()));
            }
        }
    }

    /// The scene's camera (world transform, vertical field of view), with the first member's skinning matrices in
    /// `palette` (`player`: the player's binding, for a scene that has them in the first place).
    pub fn view(&mut self, rig_names: &[String], mut player: Option<&mut crate::skin::Binding>, palette: &mut Vec<Mat4>) -> Option<(Mat4, f32)> {
        let a = self.playing.as_mut()?;
        if !a.playing.view(rig_names, &mut a.view, &range) {
            return None;
        }
        let view = &a.view;
        if let Some(first) = view.snapshots.first() {
            if let Some(binding) = a.main.as_mut().or(player.as_deref_mut()) {
                binding.palette(first, first, 1.0, palette);
            }
        }
        for (i, (n, binding, _)) in a.extras.iter_mut().enumerate() {
            let snapshot = &view.snapshots[*n];
            let Some(binding) = binding.as_mut().or(player.as_deref_mut()) else { continue };
            binding.palette(snapshot, snapshot, 1.0, &mut a.palettes[i]);
            if let Some(bone) = snapshot.bones.iter().find(|b| **b != Mat4::IDENTITY) {
                a.centers[i] = bone.w_axis.truncate();
            }
        }
        Some((view.camera, view.fov))
    }

    /// The other cast members this frame: palette, look among the NPC looks, and where they stand.
    pub fn extras(&self) -> impl Iterator<Item = (&[Mat4], u8, glam::Vec3)> {
        self.playing.iter().flat_map(|a| a.extras.iter().zip(&a.palettes).zip(&a.centers).map(|(((_, _, look), p), c)| (p.as_slice(), *look, *c)))
    }
}
