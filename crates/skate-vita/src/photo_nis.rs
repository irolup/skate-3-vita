//! The photo NIS on the Vita (photo_skate2 display_photo; upstream `replay::ReelShot` / `step_reel_cursor`): the kept
//! highlight's replay window, played from the session recorder with the scene's camera take, holding at each freeze
//! point (FREEZE_CMD 1 / 3 / 4 / 5 for FREEZE_TIME / 30 s); it stays on its last frame for the shot picker, which shows the
//! n-th photo shot (FREEZE_CMD 4, `NISMan_GetPhotoNISCount` / `guess_NISMan_SeekPhotoShot` 82829C70). A sequence photo
//! (FREEZE_CMD 5, "PhotoShot_FixedFrame") leaves a copy of the skater at each point (8267EDF8) and has no shots to step.
use glam::{Mat4, Quat, Vec3};
use std::collections::VecDeque;

use crate::nis_scene::ROOT;

/// The scene a clip plays while an anywhere photographer is placed (string 820D4860, 82BCE0D8).
pub const PHOTOGRAPHER_SCENE: &str = "photo_anywhere_located";

pub struct PhotoNis {
    pub scene: String,
    /// The replay window, in seconds of the recorder's clock.
    start: f64,
    pub end: f64,
    /// The scene's camera take (None: a clip without one keeps the recorded camera).
    track: Option<skate_core::camera_track::CameraTrack>,
    /// The take's screen colour (a film's clips are black and white).
    colour: skate_data::ice_camera::TakeColour,
    /// The take's depth of field and the picker's edit of it.
    focus: Option<skate_data::ice_camera::TakeFocus>,
    pub dof: f32,
    /// A highlight reel's clip (no picker; A skips the reel).
    pub clip: bool,
    /// A located take's place (position, direction).
    located: Option<(Vec3, Vec3)>,
    holds: VecDeque<(f64, f32, bool)>,
    hold: f32,
    /// The replay time shown.
    pub cursor: f64,
    /// The photo shots' replay times, in take order.
    pub shots: Vec<f64>,
    /// The replay times a sequence photo leaves the skater's copies at.
    copies: Vec<f64>,
    /// The clip reached its end (it stays there).
    pub done: bool,
    /// The picker's avatar turn (yaw, pitch degrees) and lens (degrees added to the field of view, b1063).
    pub avatar: [f32; 2],
    pub lens: f32,
    /// The picker's brightness, contrast and saturation edits (added to the take's colour, research b1063).
    pub edits: [f32; 3],
}

/// One take of a scene.
#[derive(Default)]
struct Take {
    track: Option<skate_core::camera_track::CameraTrack>,
    freezes: Vec<skate_data::ice_camera::FreezePoint>,
    colour: skate_data::ice_camera::TakeColour,
    focus: Option<skate_data::ice_camera::TakeFocus>,
}

impl Take {
    /// Take `n` (they wrap) of `name` from the NIS pack.
    fn load(name: &str, n: usize, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let table = skate_data::scene_table::parse(&read(&format!("{ROOT}/scene_000.bin"))?)?;
        let scene = table.into_iter().find(|s| s.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("{name}: not in the scene table"))?;
        let ice = read(&format!("{ROOT}/ice_000.bin"))?;
        let mut tracks = skate_data::ice_camera::scene_tracks(&ice, scene.hash)?;
        if tracks.is_empty() {
            return Err(format!("{name}: no camera take"));
        }
        let n = n % tracks.len();
        Ok(Self {
            track: Some(tracks.swap_remove(n)),
            freezes: skate_data::ice_camera::freeze_points(&ice, scene.hash).unwrap_or_default().into_iter().nth(n).unwrap_or_default(),
            colour: skate_data::ice_camera::take_colours(&ice, scene.hash).unwrap_or_default().get(n).copied().unwrap_or_default(),
            focus: skate_data::ice_camera::take_focus(&ice, scene.hash).unwrap_or_default().get(n).copied().flatten(),
        })
    }
}

impl PhotoNis {
    /// The reel's scene take from the NIS pack (`read`: a pack file). `period`: seconds of a recorder tick.
    pub fn load(reel: &skate_sim::challenges::ftl::PhotoReel, period: f64, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let (scene_name, located) = match reel.photographer {
            Some(m) => (PHOTOGRAPHER_SCENE.to_owned(), Some((Vec3::new(m[3][0], m[3][1], m[3][2]), Vec3::new(m[2][0], m[2][1], m[2][2])))),
            None => (reel.scene.clone(), reel.place.map(|(p, d)| (Vec3::from_array(p), Vec3::from_array(d)))),
        };
        let take = match Take::load(&scene_name, reel.take, read) {
            Ok(take) => take,
            // A clip without a camera take keeps the recorded game camera (`highlight_film_killed` is not on the disc).
            Err(e) if reel.clip => {
                println!("REEL {e}: the recorded camera");
                Take::default()
            }
            Err(e) => return Err(e),
        };
        let Take { track, freezes, colour, focus } = take;
        let (start, end) = (reel.start as f64 * period, reel.end.max(reel.start + 1) as f64 * period);
        let span = end - start;
        let holds: VecDeque<(f64, f32, bool)> = freezes.iter().filter_map(|p| Some((start + f64::from(p.at.clamp(0.0, 1.0)) * span, p.hold_seconds()?,
            p.command == skate_data::ice_camera::PHOTO_FREEZE))).collect();
        let shots = holds.iter().filter(|h| h.2).map(|h| h.0).collect();
        let copies = freezes.iter().filter(|p| p.command == skate_data::ice_camera::SEQUENCE_FREEZE).map(|p| start + f64::from(p.at.clamp(0.0, 1.0)) * span).collect();
        Ok(Self { scene: scene_name, start, end, track, colour, focus, dof: 0.0, clip: reel.clip, located, holds, hold: 0.0, cursor: start, shots, copies, done: false, avatar: [0.0; 2], lens: 0.0, edits: [0.0; 3] })
    }

    /// One frame of `dt` seconds (upstream `step_reel_cursor`); true when the clip reached its end this step.
    pub fn step(&mut self, dt: f64) -> bool {
        if self.done {
            return false;
        }
        let mut left = dt;
        loop {
            if self.hold > 0.0 {
                let used = left.min(f64::from(self.hold));
                self.hold -= used as f32;
                left -= used;
                if self.hold <= 1e-6 {
                    self.hold = 0.0;
                }
                if self.hold > 0.0 || left <= 0.0 {
                    return false;
                }
            }
            match self.holds.front().copied() {
                Some((at, seconds, _)) if at <= (self.cursor + left).min(self.end) => {
                    left -= (at - self.cursor).max(0.0);
                    self.cursor = at.max(self.cursor);
                    self.holds.pop_front();
                    self.hold = seconds;
                }
                _ => {
                    self.cursor = (self.cursor + left).min(self.end);
                    self.done = self.cursor >= self.end;
                    return self.done;
                }
            }
        }
    }

    /// The copies of the skater standing now: those the clip went past. [Retail leaves none, and does not hold, at a point
    /// where the skater is out of view (82809AB8); ours holds, and the renderer culls the copy.]
    pub fn copies(&self) -> &[f64] {
        &self.copies[..self.copies.iter().filter(|&&at| at < self.cursor).count()]
    }

    /// The picker shows shot `n` (wraps; without shots, the last frame).
    pub fn show_shot(&mut self, n: u32) {
        if let Some(&at) = self.shots.get(n as usize % self.shots.len().max(1)) {
            self.cursor = at;
        }
    }

    /// The camera (world transform) and vertical field of view for the skater at `root` (upstream
    /// `ReelShot::camera_turned`): the take's time follows the replay window; SPACE 2 adds to the avatar, 0 turns with
    /// the skater, 3 sits in the located frame. AVATAR 0 is the skater's root on the ground (82674CE0); 4 the hips and 6
    /// the hips turned by the picker's avatar move (82673560 through 8277EB40, the bone 8278D100 keeps). [inferred: 1 is
    /// the hips too; only two takes of `highlight_generic` use it, and from the ground they would film the feet from
    /// 0.33 m below it.]
    pub fn camera(&self, root_at: Vec3, hips_at: Vec3, root_turn: Quat) -> Option<(Mat4, f32)> {
        let span = (self.end - self.start).max(1e-3);
        let track = self.track.as_ref()?;
        let time = (((self.cursor - self.start) / span).clamp(0.0, 1.0) as f32) * track.length;
        let sample = track.sample(time)?;
        let located = |point: Vec3| self.located.map(|(at, dir)| at + located_frame(dir) * point);
        let on = |avatar: u8| if matches!(avatar, 1 | 4 | 6) { hips_at } else { root_at };
        let base = |[x, y, z]: [f32; 3], mode: u32, at: Vec3| {
            let point = Vec3::new(y, z, x);
            match mode {
                2 => at + point,
                0 => at + root_turn * point,
                3 => located(point).unwrap_or(at + root_turn * point),
                _ => point,
            }
        };
        let [yaw, pitch] = self.avatar;
        let mut tuned = hips_at;
        if yaw != 0.0 || pitch != 0.0 {
            let pivot = base(sample.eye, sample.eye_space.mode as u32, on(sample.eye_space.avatar));
            let v = tuned - pivot;
            let across = v.normalize_or(Vec3::X).cross(Vec3::Y).normalize_or(Vec3::X);
            tuned = pivot + Quat::from_axis_angle(Vec3::Y, yaw.to_radians()) * (Quat::from_axis_angle(across, pitch.to_radians()) * v);
        }
        let place = |p: [f32; 3], space: skate_core::camera_track::CameraSpace| {
            base(p, space.mode as u32, if space.avatar == 6 { tuned } else { on(space.avatar) })
        };
        let (eye, look) = (place(sample.eye, sample.eye_space), place(sample.look, sample.look_space));
        let forward = (look - eye).normalize_or(Vec3::Z);
        let up = Quat::from_axis_angle(forward, sample.dutch) * Vec3::Y;
        Some((Mat4::look_at_rh(eye, look, up).inverse(), (sample.fov_radians() + self.lens.to_radians()).max(0.05)))
    }

    /// The picker's sticks for one 60 Hz update (82617100): past the 0.2 dead zone the right stick's up / down adds
    /// axis x -0.2 degrees to the lens within +-10, either left stick axis turns the avatar by axis x -0.4 within +-30
    /// [the sticks from the retail prompts "L Rotate camera" / "R Zoom camera", inferred].
    pub fn sticks(&mut self, left: [f32; 2], right_y: f32) {
        if right_y.abs() > 0.2 {
            self.lens = (self.lens + right_y * -0.2).clamp(-10.0, 10.0);
        }
        if left[0].abs() > 0.2 || left[1].abs() > 0.2 {
            self.avatar = [(self.avatar[0] + left[0] * -0.4).clamp(-30.0, 30.0), (self.avatar[1] + left[1] * -0.4).clamp(-30.0, 30.0)];
        }
    }

    /// The held photo's background blur: where it begins (metres from the camera), how far it takes to reach its
    /// strength, and that strength 0..1. The take's in-focus band ends at `far` and the picker's edit adds to its blur
    /// (826765C0, research b1071). None: sharp.
    pub fn blur(&self) -> Option<(f32, f32, f32)> {
        let c = self.focus.filter(|_| !self.clip)?.camera(self.dof);
        (c.blur > 0.01 && c.range > 0.01).then(|| (c.focus + 0.5 * c.range, c.falloff, (c.blur / 3.0).min(1.0)))
    }

    /// The world's colour grade while the shot is held: the base record with the picker's edits (upstream
    /// `with_photo_edits`: brightness added to both bands' add, contrast to their contrast, saturation to the near
    /// value both use). A clip takes its take's lanes (a film's reel: saturation -1, black and white).
    pub fn grade(&self) -> Option<([[f32; 4]; 3], [[f32; 4]; 3])> {
        if self.clip {
            let t = &self.colour;
            if *t == Default::default() {
                return None;
            }
            let (b, s) = (t.brightness.unwrap_or_default(), t.saturation.unwrap_or(0.0));
            let (c, m) = t.contrast.unwrap_or(([1.0; 2], [0.5; 2]));
            let band = |i: usize| {
                skate_core::colour_matrix::build(&skate_core::colour_matrix::ColourBand {
                    add: [b[i]; 3], contrast: c[i], contrast_midpoint: m[i], saturation: 1.0 + s, ..Default::default()
                })
            };
            return Some((band(0), band(1)));
        }
        let [b, c, s] = self.edits;
        if b == 0.0 && c == 0.0 && s == 0.0 {
            return None;
        }
        let band = skate_core::colour_matrix::ColourBand { add: [b; 3], contrast: 1.0 + c, saturation: 1.0 + s, ..Default::default() };
        let m = skate_core::colour_matrix::build(&band);
        Some((m, m))
    }
}

/// A highlight clip's way in (REPLAYNISLOADSCREEN, 8285EC08 / 8281EF88): the view before it turns white over a second,
/// the clip starts at full white, and the white clears over a second while it plays.
pub const TRANSITION_SECONDS: f32 = 1.0;

/// The world's colour matrices under the transition's bloom at `x` (0..1): retail's visualFX pass does
/// `col += w (luma (0.3, 0.5, 0.2) x (1, 1.5, 2) - col)` with w = 2x before the colour matrices, which is a matrix itself.
pub fn bloom(m: &[[f32; 4]; 3], x: f32) -> [[f32; 4]; 3] {
    const LUMA: [f32; 3] = [0.3, 0.5, 0.2];
    const COLOUR: [f32; 3] = [1.0, 1.5, 2.0];
    let w = 2.0 * x.clamp(0.0, 1.0);
    let step = |r: usize, c: usize| if r == c { 1.0 - w } else { 0.0 } + w * COLOUR[r] * LUMA[c];
    std::array::from_fn(|i| {
        let mut row = [0.0, 0.0, 0.0, m[i][3]];
        for (c, v) in row.iter_mut().take(3).enumerate() {
            *v = (0..3).map(|r| m[i][r] * step(r, c)).sum();
        }
        row
    })
}

/// A located scene's axes (82672A08, from its direction and up): back is minus the direction (a zero one is +Z, 82BCE0D8),
/// right is up x back, so a camera looking down its take's -X looks along the direction. [Upstream turns +Z onto the
/// direction: its fixed cameras look the other way.]
fn located_frame(direction: Vec3) -> glam::Mat3 {
    let back = -direction.normalize_or(Vec3::Z);
    let right = Vec3::Y.cross(back).normalize_or(Vec3::X);
    glam::Mat3::from_cols(right, back.cross(right), back)
}

/// The screen as read back (GL rows bottom first) turned upright.
pub fn upright(rgba: Vec<u8>, width: u32, height: u32) -> skate_core::challenges::photo_effects::Rgba {
    let row = width as usize * 4;
    let mut data = Vec::with_capacity(rgba.len());
    for y in (0..height as usize).rev() {
        data.extend_from_slice(&rgba[y * row..(y + 1) * row]);
    }
    skate_core::challenges::photo_effects::Rgba { width, height, data }
}

/// The taken photo on its page (`guess_PhotoEffects_ComposeLayers` 827E2020): the row's layers over the shot. The
/// skipped layers (a texture not in the set, the text without a font) are logged.
pub fn compose_page(shot: &skate_core::challenges::photo_effects::Rgba, page: &skate_data::career_rows::PhotoPage,
    sources: &dyn skate_core::challenges::photo_effects::Sources) -> skate_core::challenges::photo_effects::Rgba {
    let layers: Vec<_> = page.layers.iter().map(|l| l.layer()).collect();
    let composed = skate_core::challenges::photo_effects::compose(shot, &layers, sources);
    if !composed.skipped.is_empty() {
        println!("PHOTO page layers not drawn: {:?}", composed.skipped);
    }
    composed.image
}

/// A saved career photo's largest side (the billboards read it back).
pub const CAREER_PHOTO_MAX: u32 = 512;
/// `career-photos/<slot>.rgba`: this magic, width and height (u32 LE), then the RGBA rows top first.
pub const CAREER_PHOTO_MAGIC: &[u8; 4] = b"SKPH";

/// The store (82618290, research b952): the photo under the row's slot in `dir` (slot 0 stores nothing) and the
/// slot in `index.json` (slot -> file, challenge). Returns the file written.
pub fn save_career_photo(dir: &std::path::Path, slot: u32, challenge: &str, photo: &skate_core::challenges::photo_effects::Rgba) -> Result<Option<std::path::PathBuf>, String> {
    if slot == 0 {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (data, w, h) = skate_data::menu_images::shrink_rgba(&photo.data, photo.width, photo.height, CAREER_PHOTO_MAX);
    let mut bytes = Vec::with_capacity(12 + data.len());
    bytes.extend_from_slice(CAREER_PHOTO_MAGIC);
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    bytes.extend_from_slice(&data);
    let file = dir.join(format!("{slot}.rgba"));
    let part = dir.join(format!("{slot}.rgba.part"));
    std::fs::write(&part, &bytes).and_then(|_| std::fs::rename(&part, &file)).map_err(|e| format!("{}: {e}", file.display()))?;
    let index_path = dir.join("index.json");
    let mut index: serde_json::Map<String, serde_json::Value> = std::fs::read(&index_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    index.insert(slot.to_string(), serde_json::json!({"file": format!("{slot}.rgba"), "challenge": challenge}));
    std::fs::write(&index_path, serde_json::to_vec(&index).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", index_path.display()))?;
    Ok(Some(file))
}

/// Removes the career photos and their index (a new career); anything else in the folder stays. How many photos went.
pub fn forget_career_photos(dir: &std::path::Path) -> Result<usize, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let ours = |name: &str| {
        let stem = name.strip_suffix(".rgba").or_else(|| name.strip_suffix(".rgba.part"));
        name == "index.json" || stem.is_some_and(|s| s.parse::<u32>().is_ok())
    };
    let files: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(ours)).collect();
    for f in &files {
        std::fs::remove_file(f).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    Ok(files.iter().filter(|f| f.extension().is_some_and(|x| x == "rgba")).count())
}

/// A saved career photo (None: no such slot, or not one of ours).
pub fn load_career_photo(dir: &std::path::Path, slot: u32) -> Option<skate_core::challenges::photo_effects::Rgba> {
    let bytes = std::fs::read(dir.join(format!("{slot}.rgba"))).ok()?;
    let (head, data) = bytes.split_at_checked(12)?;
    if &head[..4] != CAREER_PHOTO_MAGIC {
        return None;
    }
    let w = u32::from_le_bytes(head[4..8].try_into().ok()?);
    let h = u32::from_le_bytes(head[8..12].try_into().ok()?);
    (data.len() == (w * h * 4) as usize).then(|| skate_core::challenges::photo_effects::Rgba { width: w, height: h, data: data.to_vec() })
}

/// A career photo as a billboard texture (upstream `team_brand.rs`): resampled to the bound texture's shape (`width` x
/// `height`, at most 256 a side as the district bake caps it), rows bottom first as the map textures are, with its mips.
pub fn billboard_texture(photo: &skate_core::challenges::photo_effects::Rgba, width: u32, height: u32) -> vita_pack::texture::Texture {
    let scale = (256.0 / width.max(height) as f32).min(1.0);
    let (w, h) = (((width as f32 * scale) as u32).max(1), ((height as f32 * scale) as u32).max(1));
    let mut level = Vec::with_capacity((w * h * 4) as usize);
    for y in (0..h).rev() {
        let sy = ((y as f32 + 0.5) * photo.height as f32 / h as f32) as u32;
        for x in 0..w {
            let sx = ((x as f32 + 0.5) * photo.width as f32 / w as f32) as u32;
            let at = ((sy.min(photo.height - 1) * photo.width + sx.min(photo.width - 1)) * 4) as usize;
            level.extend_from_slice(&[photo.data[at], photo.data[at + 1], photo.data[at + 2], 255]);
        }
    }
    let mut mips = vec![level];
    let (mut mw, mut mh) = (w, h);
    while mw > 1 || mh > 1 {
        let last = mips.last().unwrap();
        let (nw, nh) = ((mw / 2).max(1), (mh / 2).max(1));
        let mut next = Vec::with_capacity((nw * nh * 4) as usize);
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let px = |dx: u32, dy: u32| u32::from(last[((((2 * y + dy).min(mh - 1)) * mw + (2 * x + dx).min(mw - 1)) * 4 + c) as usize]);
                    next.push(((px(0, 0) + px(1, 0) + px(0, 1) + px(1, 1) + 2) / 4) as u8);
                }
            }
        }
        mips.push(next);
        (mw, mh) = (nw, nh);
    }
    vita_pack::texture::Texture { width: w as u16, height: h as u16, format: vita_pack::texture::Format::Rgba8, mips }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A standing skater's hips over their root.
    const HIPS: Vec3 = Vec3::new(0.0, 0.95, 0.0);

    /// A highlight's camera stands around the hips, a take of AVATAR 0 around the feet.
    #[test]
    fn the_camera_follows_the_point_its_take_names() {
        use skate_core::camera_track::{CameraKey, CameraSegment, CameraSpace, CameraTrack};
        let camera = |mode: u8, avatar: u8| {
            let space = CameraSpace { mode, avatar };
            let key = CameraKey { eye: [3.6, 0.0, -0.33], look: [0.0, 0.0, 0.0], lens_mm: 24.0, ..Default::default() };
            let track = CameraTrack { length: 1.0, keys: vec![key, CameraKey { time: 1.0, ..key }], segments: vec![CameraSegment { eye_space: space, look_space: space, ..Default::default() }], ..Default::default() };
            let nis = PhotoNis {
                scene: String::new(), start: 0.0, end: 1.0, track: Some(track), colour: Default::default(), focus: None, dof: 0.0, clip: true, located: None,
                holds: VecDeque::new(), hold: 0.0, cursor: 0.0, shots: vec![], copies: vec![], done: false, avatar: [0.0; 2], lens: 0.0, edits: [0.0; 3],
            };
            let at = Vec3::new(5.0, 2.0, 1.0);
            nis.camera(at, at + HIPS, Quat::IDENTITY).unwrap().0.w_axis.truncate() - at
        };
        for (mode, avatar) in [(2, 4), (0, 1), (2, 6)] {
            assert!(camera(mode, avatar).abs_diff_eq(Vec3::new(0.0, 0.62, 3.6), 1e-4), "{mode} {avatar}: {}", camera(mode, avatar));
        }
        assert!(camera(2, 0).abs_diff_eq(Vec3::new(0.0, -0.33, 3.6), 1e-4));
    }

    #[test]
    fn the_clip_holds_at_its_freeze_points_and_stops_at_its_end() {
        let mut nis = PhotoNis {
            scene: String::new(), start: 10.0, end: 12.0, track: None, colour: Default::default(), focus: None, dof: 0.0, clip: false, located: None,
            holds: VecDeque::from([(10.5, 0.25, true), (11.0, 0.25, true)]), hold: 0.0, cursor: 10.0,
            shots: vec![10.5, 11.0], copies: vec![10.5, 11.0], done: false, avatar: [0.0; 2], lens: 0.0, edits: [0.0; 3],
        };
        assert!(!nis.step(0.6));
        assert_eq!(nis.cursor, 10.5, "held at the first shot");
        // 0.1 of the 0.6 went into the 0.25 s hold: 0.15 s left.
        assert!(!nis.step(0.1));
        assert_eq!(nis.cursor, 10.5);
        assert!(nis.copies().is_empty(), "the skater is still there");
        assert!(!nis.step(0.1));
        assert!((nis.cursor - 10.55).abs() < 1e-6);
        assert_eq!(nis.copies(), [10.5]);
        assert!(nis.step(5.0));
        assert_eq!(nis.cursor, 12.0);
        nis.show_shot(3);
        assert_eq!(nis.cursor, 11.0, "shots wrap");
    }

    #[test]
    fn the_bloom_lifts_the_bright_parts_to_white() {
        let base = skate_core::colour_matrix::build(&Default::default());
        let at = |x: f32, c: [f32; 3]| skate_core::colour_matrix::apply(&bloom(&base, x), c);
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(close(at(0.0, [0.2, 0.4, 0.6]), [0.2, 0.4, 0.6]), "none: as it was");
        assert!(at(1.0, [0.7, 0.7, 0.7]).iter().all(|v| *v >= 0.69));
        assert!(close(at(0.5, [0.5, 0.5, 0.5]), [0.5, 0.75, 1.0]), "half way: the luma in the bloom's colour");
    }

    #[test]
    fn a_located_frame_looks_along_its_direction_and_stays_level() {
        // Garage Grind's: the take looks down track -X, which is frame -Z.
        let d = Vec3::new(0.735, 0.678, -0.001).normalize();
        let f = located_frame(d);
        assert!((f * Vec3::NEG_Z - d).length() < 1e-5);
        assert!(f.x_axis.y.abs() < 1e-6 && f.y_axis.y > 0.0, "level, upright");
        assert!((f.determinant() - 1.0).abs() < 1e-5);
        assert!((located_frame(Vec3::ZERO) * Vec3::NEG_Z - Vec3::Z).length() < 1e-6, "no direction: +Z");
    }

    #[test]
    fn a_billboard_texture_has_the_bound_shape_and_its_mips() {
        let photo = skate_core::challenges::photo_effects::Rgba { width: 4, height: 2, data: (0..32).map(|i| i as u8).collect() };
        let t = billboard_texture(&photo, 512, 256);
        assert_eq!((t.width, t.height, t.mips.len()), (256, 128, 9));
        assert_eq!(t.mips.last().unwrap().len(), 4);
    }

    #[test]
    fn a_career_photo_is_saved_under_its_slot_and_read_back() {
        let dir = std::env::temp_dir().join(format!("career-photos-test-{}", std::process::id()));
        let photo = upright((0..1024 * 2 * 4).map(|i| (i % 251) as u8).collect(), 1024, 2);
        assert!(save_career_photo(&dir, 0, "x", &photo).unwrap().is_none(), "slot 0 stores nothing");
        save_career_photo(&dir, 3, "photo_dwtn_03", &photo).unwrap().unwrap();
        let back = load_career_photo(&dir, 3).unwrap();
        assert_eq!((back.width, back.height), (512, 1));
        let index: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("index.json")).unwrap()).unwrap();
        assert_eq!(index["3"]["challenge"], "photo_dwtn_03");
        // A new career: ours go, a file of the player's stays.
        std::fs::write(dir.join("mine.png"), b"x").unwrap();
        assert_eq!(forget_career_photos(&dir), Ok(1));
        assert!(load_career_photo(&dir, 3).is_none() && !dir.join("index.json").exists() && dir.join("mine.png").exists());
        assert_eq!(forget_career_photos(&dir.join("none")), Ok(0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct Pack(Vec<u8>, std::collections::HashMap<String, (usize, usize)>);
    impl Pack {
        fn open(p: std::ffi::OsString) -> Self {
            let bytes = std::fs::read(p).unwrap();
            let index = vita_pack::files::index_of(&bytes).unwrap().into_iter().map(|(n, at, len)| (n.to_string(), (at as usize, len as usize))).collect();
            Self(bytes, index)
        }
        fn read(&self, p: &str) -> Result<Vec<u8>, String> {
            self.1.get(p).map(|&(at, len)| self.0[at..][..len].to_vec()).ok_or_else(|| format!("{p}: not in the pack"))
        }
    }

    /// Every challenge's highlight scenes in the packs: a camera take the clip can play, or the recorded camera for the
    /// scenes that are not on the disc.
    #[test]
    fn every_highlight_scene_plays() {
        let (Some(career), Some(nis)) = (std::env::var_os("SKATE3_CAREER_PACK"), std::env::var_os("SKATE3_NIS_PACK")) else {
            eprintln!("skipped: SKATE3_CAREER_PACK, SKATE3_NIS_PACK not set");
            return;
        };
        let (career, nis) = (Pack::open(career), Pack::open(nis));
        fn walk(v: &serde_json::Value, out: &mut Vec<skate_data::career_rows::HighlightRow>) {
            if let Some(h) = v.get("highlight").filter(|h| !h.is_null()) {
                out.push(serde_json::from_value(h.clone()).unwrap());
            }
            match v {
                serde_json::Value::Object(o) => o.values().for_each(|v| walk(v, out)),
                serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        let (mut scenes, mut wrong) = (std::collections::BTreeMap::<String, (usize, bool, String)>::new(), Vec::new());
        for path in career.1.keys().filter(|k| k.starts_with("private/career/ch/")) {
            let file = skate_data::career_rows::ChallengeFile::decode(&career.read(path).unwrap()).unwrap();
            let kind = file.id.split('_').next().unwrap_or_default().to_owned();
            let mut rows = Vec::new();
            walk(&serde_json::to_value(&file.row).unwrap(), &mut rows);
            if kind == "photo" {
                continue;
            }
            let halves = rows.iter().map(|h| (h, h.definition())).collect::<Vec<_>>();
            for (h, half) in halves.iter().flat_map(|(h, d)| [(h, &d.owned), (h, &d.killed)]) {
                if half.scene.is_empty() || h.pre + h.post <= 0.0 {
                    continue;
                }
                let (scene, place) = skate_sim::challenges::reel::stage(half);
                let reel = skate_sim::challenges::ftl::PhotoReel { start: 600, end: 900, scene, place, photographer: None, challenge: file.id.clone(), page: None, clip: true, take: 1 };
                match PhotoNis::load(&reel, 1.0 / 60.0, &|p| nis.read(p)) {
                    Ok(n) => {
                        if n.track.is_some() && n.camera(Vec3::ZERO, HIPS, Quat::IDENTITY).is_none_or(|(m, fov)| !m.is_finite() || !(0.05..3.0).contains(&fov)) {
                            wrong.push(format!("{}: {} gives no camera", file.id, half.scene));
                        }
                        // Around a skater on flat ground: the camera above it.
                        let around = n.track.as_ref().and_then(|t| t.sample(0.0)).is_some_and(|s| matches!(s.eye_space.mode, 0 | 2));
                        if let Some((m, _)) = n.camera(Vec3::ZERO, HIPS, Quat::IDENTITY).filter(|(m, _)| around && m.w_axis.y < 0.3) {
                            wrong.push(format!("{}: {} films from {:.2} m", file.id, half.scene, m.w_axis.y));
                        }
                        let e = scenes.entry(half.scene.clone()).or_insert((0, n.track.is_some(), kind.clone()));
                        e.0 += 1;
                    }
                    Err(e) => wrong.push(format!("{}: {e}", file.id)),
                }
            }
        }
        for (name, (uses, take, kind)) in &scenes {
            eprintln!("{name}: {uses} uses ({kind}), {}", if *take { "its take" } else { "the recorded camera" });
        }
        assert!(!scenes.is_empty() && wrong.is_empty(), "{wrong:#?}");
    }

    /// Every photo challenge of the career pack with the packs' own cameras, pages, textures and font: a completion of
    /// either tier has shots to pick or is a sequence photo or a single still, its camera has a place to stand, and its
    /// page draws every layer. `SKATE3_CAREER_PACK`, `SKATE3_NIS_PACK`, `SKATE3_UI_PACK`; `PHOTO_PAGES_OUT` (a folder)
    /// keeps the pages as `.rgba`.
    #[test]
    fn every_photo_challenge_has_its_camera_and_its_page() {
        use skate_core::challenges::photo_effects::{BitmapFont, GlyphBox, Rgba, Sources};
        let (Some(career), Some(nis), Some(ui)) = (std::env::var_os("SKATE3_CAREER_PACK"), std::env::var_os("SKATE3_NIS_PACK"), std::env::var_os("SKATE3_UI_PACK")) else {
            eprintln!("skipped: SKATE3_CAREER_PACK, SKATE3_NIS_PACK, SKATE3_UI_PACK not set");
            return;
        };
        let (career, nis, ui) = (Pack::open(career), Pack::open(nis), Pack::open(ui));
        let set = |p: &str| ui.read(&format!("private/menu-movies/{p}"));
        let movies = skate_ui::fe::retail_menu_movies::RetailMenuMovies::read_lean(&set, None).unwrap();
        struct Menu<'a>(&'a skate_ui::fe::retail_menu_movies::RetailMenuMovies, &'a dyn Fn(&str) -> Result<Vec<u8>, String>);
        impl Menu<'_> {
            fn image(&self, key: &str) -> Option<Rgba> {
                let Some(skate_ui::fe::retail_menu_movies::MenuImage::Retail { path, width, height }) = self.0.image(key) else { return None };
                let data = (self.1)(path).ok()?;
                (data.len() == (width * height * 4) as usize).then_some(Rgba { width, height, data })
            }
        }
        impl Sources for Menu<'_> {
            fn texture(&self, name: &str) -> Option<Rgba> {
                self.image(&format!("{}{}", skate_ui::fe::retail_menu_movies::NAMED_IMAGE_PREFIX, self.0.asset_image_key(name)?))
            }
            fn team_logo(&self) -> Option<Rgba> {
                self.texture(&self.0.team_logo_rows().first()?.asset)
            }
            fn text(&self, op: &str) -> Option<String> {
                match op {
                    "brand_team" => Some("Team Vita".into()),
                    "brand_teammate" => Some("Charlie".into()),
                    _ => None,
                }
            }
            fn font(&self, _name: &str) -> Option<BitmapFont> {
                let font = self.0.shadow_font()?.foreground?;
                let atlas = self.image(&font.texture)?;
                let glyphs = font.glyphs.iter().map(|(c, g)| (*c, GlyphBox { x_offset: g.x_offset, y_offset: g.y_offset, width: g.width, height: g.height,
                    x_advance: g.x_advance, atlas: g.atlas_bounds })).collect();
                Some(BitmapFont { atlas, glyphs, scale: font.scale, offset: font.offset, ascent: font.ascent })
            }
        }
        let menu = Menu(&movies, &set);
        // The shot: a sky and ground with a grid, so a stretch or a shift shows.
        let (w, h) = (960u32, 544u32);
        let shot = Rgba { width: w, height: h, data: (0..w * h).flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let line = x % 96 == 0 || y % 68 == 0;
            let disc = (x as i32 - 480).pow(2) + (y as i32 - 272).pow(2) < 90 * 90;
            if disc { [220, 60, 40, 255] } else if line { [255, 255, 255, 255] } else if y < 272 { [90, 150, 220, 255] } else { [120, 120, 110, 255] }
        }).collect() };
        let out = std::env::var_os("PHOTO_PAGES_OUT").map(std::path::PathBuf::from);
        let mut rows: Vec<&String> = career.1.keys().filter(|k| k.starts_with("private/career/ch/photo_")).collect();
        rows.sort();
        let (mut wrong, mut shown) = (Vec::new(), 0);
        for path in rows {
            let id = path.trim_start_matches("private/career/ch/").trim_end_matches(".bin").to_owned();
            let file = skate_data::career_rows::ChallengeFile::decode(&career.read(path).unwrap()).unwrap();
            let skate_data::career_rows::Row::Film(film) = &file.row else {
                wrong.push(format!("{id}: not a film row"));
                continue;
            };
            shown += 1;
            for (tier, objectives) in [("owned", &film.base.owned), ("killed", &film.base.killed)] {
                for (i, o) in objectives.rows.iter().enumerate() {
                    let Some(h) = &o.highlight else {
                        eprintln!("{id} {tier} {i}: no highlight");
                        continue;
                    };
                    let reel = skate_sim::challenges::ftl::PhotoReel { start: 600, end: 900, scene: h.owned.scene.clone(),
                        place: h.owned.located.then_some((h.owned.position, h.owned.direction)), photographer: None, challenge: id.clone(), page: film.photo.clone(), clip: false, take: 0 };
                    match PhotoNis::load(&reel, 1.0 / 60.0, &|p| nis.read(p)) {
                        Ok(n) => {
                            let place = n.camera(Vec3::ZERO, HIPS, Quat::IDENTITY);
                            // A scene set in the world needs its place.
                            let set_in_world = n.track.as_ref().and_then(|t| t.sample(0.0)).is_some_and(|s| s.eye_space.mode as u32 == 3);
                            eprintln!("{id} {tier} {i}: {} auto {} located {} shots {} copies {} camera {}", h.owned.scene, h.auto_timing, h.owned.located, n.shots.len(), n.copies.len(),
                                place.map_or("none".into(), |(m, fov)| format!("{:.0} fov {:.0}", m.w_axis.truncate(), fov.to_degrees())));
                            // The skater at each of the spot's volumes: the camera has them in its picture.
                            for v in film.base.objective_volumes.iter().filter(|v| v.name.contains("spotvolume")) {
                                let at = Vec3::from_array(v.center);
                                let Some((m, fov)) = n.camera(at, at + HIPS, Quat::IDENTITY) else { continue };
                                let to = m.inverse().transform_point3(at);
                                let half = [(fov * 0.5).tan() * 960.0 / 544.0, (fov * 0.5).tan()];
                                let on = [to.x / -to.z / half[0], to.y / -to.z / half[1]];
                                eprintln!("    {}: {:.1} m away, on the picture at {:.2} {:.2}{}", v.name, to.length(), on[0], on[1], if to.z < 0.0 { "" } else { " BEHIND" });
                                if h.owned.located && (to.z >= 0.0 || on.iter().any(|x| x.abs() > 1.0)) {
                                    wrong.push(format!("{id} {tier} {i}: {} not in the picture ({on:.2?}, z {:.1})", v.name, to.z));
                                }
                            }
                            if place.is_none() || (set_in_world && !h.owned.located) {
                                wrong.push(format!("{id} {tier} {i}: {} has no place", h.owned.scene));
                            }
                        }
                        Err(e) => wrong.push(format!("{id} {tier} {i}: {e}")),
                    }
                }
            }
            let Some(page) = &film.photo else {
                wrong.push(format!("{id}: no photo row"));
                continue;
            };
            let layers: Vec<_> = page.layers.iter().map(|l| l.layer()).collect();
            let composed = skate_core::challenges::photo_effects::compose(&shot, &layers, &menu);
            eprintln!("{id}: layout {:?} kind {:?} slot {} layers {} skipped {:?}", page.layout, page.kind, page.slot, layers.len(), composed.skipped);
            wrong.extend(composed.skipped.iter().map(|s| format!("{id}: layer {s:?} not drawn")));
            if let Some(out) = &out {
                std::fs::write(out.join(format!("{id}.{}.{}.rgba", composed.image.width, composed.image.height)), &composed.image.data).unwrap();
            }
        }
        assert_eq!(shown, 32, "photo challenges");
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
