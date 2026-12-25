//! Compact scene clips (Phase 5 CN2, a Vita memory cut): a parsed [`SceneClip`] keeps 40 bytes per bone per frame (a
//! 30 s clip with 133 bones is 4.8 MB, and a cast has several). This keeps 20: the rotation as four i16 (unit
//! quaternion), the translation as three f32, the scale only for the few bones whose scale ever leaves 1 (three f32 more per frame for each), and every `stride`th
//! frame (the player interpolates between keys, as for any clip).
//! Layout, little endian: `NCL1`, fps f32 (of the kept frames), frames u32, bones u32, bones x parent i32, bones x
//! (name length u8, name), scaled count u32 and their bone indices u32, then per frame bones x (4 x i16, 3 x f32) and
//! the scaled bones' scales (3 x f32 each).
use crate::animation_frames::SampleWords;
use crate::scene_clip::SceneClip;

const MAGIC: &[u8; 4] = b"NCL1";
const BYTES: usize = 20;

/// The frames held at a time when a clip is read from its file ([`Compact::prepare`]): about this many bytes.
const WINDOW_BYTES: usize = 96 << 10;

pub struct Compact {
    pub fps: f32,
    pub bone_names: Vec<String>,
    pub parents: Vec<i32>,
    frames: usize,
    /// Bones with a stored scale (their index), and where each frame starts.
    scaled: Vec<usize>,
    frame_bytes: usize,
    /// Where the frames start in the file, and the window of them held: its first frame and its bytes.
    data_at: usize,
    window_first: usize,
    data: Vec<u8>,
}

/// The file for `clip` keeping every `stride`th frame.
pub fn encode(clip: &SceneClip, stride: usize) -> Vec<u8> {
    let stride = stride.max(1);
    let kept: Vec<usize> = (0..clip.frames.len()).step_by(stride).collect();
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(clip.fps / stride as f32).to_le_bytes());
    out.extend_from_slice(&(kept.len() as u32).to_le_bytes());
    out.extend_from_slice(&(clip.bone_names.len() as u32).to_le_bytes());
    for p in &clip.parents {
        out.extend_from_slice(&p.to_le_bytes());
    }
    for n in &clip.bone_names {
        out.push(n.len() as u8);
        out.extend_from_slice(n.as_bytes());
    }
    let scaled: Vec<usize> = (0..clip.bone_names.len())
        .filter(|&b| kept.iter().any(|&f| clip.frames[f][b][..3].iter().any(|&w| (f32::from_bits(w) - 1.0).abs() > 1e-4)))
        .collect();
    out.extend_from_slice(&(scaled.len() as u32).to_le_bytes());
    for &b in &scaled {
        out.extend_from_slice(&(b as u32).to_le_bytes());
    }
    for &f in &kept {
        for w in &clip.frames[f] {
            let [_, _, _, x, y, z, qw, tx, ty, tz] = w.map(f32::from_bits);
            let len = (x * x + y * y + z * z + qw * qw).sqrt().max(1e-9);
            for q in [x, y, z, qw] {
                out.extend_from_slice(&((q / len * 32767.0).round() as i16).to_le_bytes());
            }
            for t in [tx, ty, tz] {
                out.extend_from_slice(&t.to_le_bytes());
            }
        }
        for &b in &scaled {
            for w in &clip.frames[f][b][..3] {
                out.extend_from_slice(&f32::from_bits(*w).to_le_bytes());
            }
        }
    }
    out
}

impl Compact {
    /// Reads the header at the start of `b` (the first few KiB of the file are enough); no frames are held yet
    /// ([`Self::prepare`] reads them). A whole file works too: [`Self::parse`].
    pub fn open(b: &[u8]) -> Result<Self, String> {
        let u32_at = |o: usize| b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or("compact clip: truncated header");
        if b.get(..4) != Some(MAGIC) {
            return Err("compact clip: bad magic".into());
        }
        let fps = f32::from_bits(u32_at(4)?);
        let (frames, bones) = (u32_at(8)? as usize, u32_at(12)? as usize);
        let mut at = 16;
        let mut parents = Vec::with_capacity(bones);
        for _ in 0..bones {
            parents.push(u32_at(at)? as i32);
            at += 4;
        }
        let mut bone_names = Vec::with_capacity(bones);
        for _ in 0..bones {
            let len = *b.get(at).ok_or("compact clip: truncated header")? as usize;
            let name = b.get(at + 1..at + 1 + len).ok_or("compact clip: truncated header")?;
            bone_names.push(String::from_utf8_lossy(name).into_owned());
            at += 1 + len;
        }
        let count = u32_at(at)? as usize;
        at += 4;
        let mut scaled = Vec::with_capacity(count);
        for _ in 0..count {
            scaled.push(u32_at(at)? as usize);
            at += 4;
        }
        let frame_bytes = bones * BYTES + count * 12;
        Ok(Self { fps, bone_names, parents, frames, scaled, frame_bytes, data_at: at, window_first: 0, data: Vec::new() })
    }

    /// A whole file in memory (tests, the bake's checks).
    pub fn parse(b: &[u8]) -> Result<Self, String> {
        let mut clip = Self::open(b)?;
        clip.data = b.get(clip.data_at..clip.data_at + clip.frames * clip.frame_bytes).ok_or("compact clip: truncated")?.to_vec();
        clip.window_first = 0;
        Ok(clip)
    }

    /// Makes the frames around `time` available: when they are not in the held window, reads the next window of frames
    /// with `read(offset in the file, length)`. A clip played forward reads a window every few seconds.
    pub fn prepare(&mut self, time: f32, read: &dyn Fn(usize, usize) -> Result<Vec<u8>, String>) -> Result<(), String> {
        let first = ((time * self.fps).max(0.0) as usize).min(self.frames.saturating_sub(1));
        let held = self.data.len() / self.frame_bytes.max(1);
        let covers = |f: usize| f >= self.window_first && f < self.window_first + held;
        if held > 0 && covers(first) && (covers(first + 1) || first + 1 >= self.frames) {
            return Ok(());
        }
        let count = (WINDOW_BYTES / self.frame_bytes.max(1)).max(2).min(self.frames - first);
        let bytes = read(self.data_at + first * self.frame_bytes, count * self.frame_bytes)?;
        if bytes.len() != count * self.frame_bytes {
            return Err("compact clip: short read".into());
        }
        self.data = bytes;
        self.window_first = first;
        Ok(())
    }

    pub fn frame_count(&self) -> usize {
        self.frames
    }

    pub fn duration(&self) -> f32 {
        self.frames as f32 / self.fps
    }

    /// Bone `bone` of kept frame `frame` as sample words (scale 1).
    pub fn get(&self, frame: usize, bone: usize) -> SampleWords {
        // A frame outside the held window gives the nearest held one.
        let held = (self.data.len() / self.frame_bytes.max(1)).max(1);
        let start = frame.saturating_sub(self.window_first).min(held - 1) * self.frame_bytes;
        let o = start + bone * BYTES;
        let d = &self.data[o..o + BYTES];
        let mut scale = [1.0f32; 3];
        if let Some(i) = self.scaled.iter().position(|&b| b == bone) {
            let at = start + self.bone_names.len() * BYTES + i * 12;
            for (k, s) in scale.iter_mut().enumerate() {
                *s = f32::from_le_bytes([self.data[at + k * 4], self.data[at + k * 4 + 1], self.data[at + k * 4 + 2], self.data[at + k * 4 + 3]]);
            }
        }
        let q = |i: usize| i16::from_le_bytes([d[i * 2], d[i * 2 + 1]]) as f32 / 32767.0;
        let t = |i: usize| f32::from_le_bytes([d[8 + i * 4], d[9 + i * 4], d[10 + i * 4], d[11 + i * 4]]);
        let (x, y, z, w) = (q(0), q(1), q(2), q(3));
        let len = (x * x + y * y + z * z + w * w).sqrt().max(1e-9);
        [scale[0], scale[1], scale[2], x / len, y / len, z / len, w / len, t(0), t(1), t(2)].map(f32::to_bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compact_clip_gives_back_its_kept_frames() {
        let q = |a: f32| {
            let (s, c) = (a.sin(), a.cos());
            [1.0f32, 1.0, 1.0, 0.0, s, 0.0, c, 0.5 + a, 1.0, -2.0].map(f32::to_bits)
        };
        let mut scaled = q(0.3);
        scaled[0] = 1.5f32.to_bits();
        let clip = SceneClip {
            name: "t".into(),
            bone_names: vec!["HIPS".into(), "FACE".into()],
            parents: vec![-1, 0],
            fps: 30.0,
            frames: (0..5).map(|f| vec![q(f as f32 * 0.1), scaled]).collect(),
        };
        let c = Compact::parse(&encode(&clip, 2)).unwrap();
        assert_eq!((c.frame_count(), c.fps, c.bone_names.len()), (3, 15.0, 2));
        for (kept, original) in [(0, 0), (1, 2), (2, 4)] {
            for bone in 0..2 {
                let (a, b) = (c.get(kept, bone).map(f32::from_bits), clip.frames[original][bone].map(f32::from_bits));
                for i in 0..10 {
                    assert!((a[i] - b[i]).abs() < 1e-3, "frame {original} bone {bone} word {i}: {} vs {}", a[i], b[i]);
                }
            }
        }
    }
}
