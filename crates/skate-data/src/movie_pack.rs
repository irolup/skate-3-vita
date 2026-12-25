//! Phase 5 C11f (F1): the Vita's movie file (`.skm2`), baked from a disc movie by `vita-bake movie`: H.264 access units
//! (the hardware decoder's input) and stereo IMA ADPCM (skate-audio's 64-sample blocks), interleaved so the file reads
//! front to back from the card.
//!
//! Layout, all little endian: `SKM2`, u32 version (1), u32 width, u32 height, u32 fps numerator, u32 fps denominator,
//! u32 video frames, u32 audio rate, u32 audio blocks per channel in all, u32 audio lead in frames (see below), u32 reference frames
//! the decoder needs, 1 x u32 zero ([`HEADER_BYTES`]); then records:
//! * `1`, u32 size, the access unit (one video frame; decode order is display order, no B-frames);
//! * `2`, u32 n, then n blocks of the left channel and n blocks of the right (`n * BLOCK_BYTES` each).
//!
//! Before video frame `i` the file holds the audio up to `(i + lead) / fps` seconds, so a reader that is a few frames
//! ahead of the picture never starves the sound.

pub const MAGIC: &[u8; 4] = b"SKM2";
pub const VERSION: u32 = 1;
pub const HEADER_BYTES: usize = 48;
pub const RECORD_VIDEO: u8 = 1;
pub const RECORD_AUDIO: u8 = 2;
/// IMA block geometry (skate-audio `adpcm`): 64 samples in 36 bytes.
pub const BLOCK_FRAMES: usize = 64;
pub const BLOCK_BYTES: usize = 36;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub frames: u32,
    pub audio_rate: u32,
    pub audio_blocks: u32,
    pub lead_frames: u32,
    /// `numOfRefFrames` for the decoder (the encoder's `-refs`).
    pub refs: u32,
}

impl Header {
    pub fn fps(&self) -> f64 {
        f64::from(self.fps_num) / f64::from(self.fps_den.max(1))
    }

    pub fn encode(&self) -> [u8; HEADER_BYTES] {
        let mut out = [0u8; HEADER_BYTES];
        out[..4].copy_from_slice(MAGIC);
        for (i, v) in [VERSION, self.width, self.height, self.fps_num, self.fps_den, self.frames, self.audio_rate, self.audio_blocks, self.lead_frames, self.refs]
            .into_iter().enumerate() {
            out[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        out
    }

    pub fn decode(b: &[u8]) -> Result<Self, String> {
        if b.len() < HEADER_BYTES || &b[..4] != MAGIC {
            return Err("not a SKM2 movie".into());
        }
        let w = |i: usize| u32::from_le_bytes([b[4 + i * 4], b[5 + i * 4], b[6 + i * 4], b[7 + i * 4]]);
        if w(0) != VERSION {
            return Err(format!("SKM2 version {}, want {VERSION}", w(0)));
        }
        Ok(Self { width: w(1), height: w(2), fps_num: w(3), fps_den: w(4), frames: w(5), audio_rate: w(6), audio_blocks: w(7), lead_frames: w(8), refs: w(9) })
    }
}

/// One record of the file, borrowed from the buffer it was parsed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record<'a> {
    Video(&'a [u8]),
    /// Left blocks, right blocks.
    Audio(&'a [u8], &'a [u8]),
}

/// The record at the start of `b` and its size in bytes; `Ok(None)` when `b` holds only part of one (read more), an
/// error for a tag that is not a record.
pub fn next_record(b: &[u8]) -> Result<Option<(Record<'_>, usize)>, String> {
    let (Some(&tag), Some(len)) = (b.first(), b.get(1..5)) else { return Ok(None) };
    let n = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
    match tag {
        RECORD_VIDEO => Ok(b.get(5..5 + n).map(|d| (Record::Video(d), 5 + n))),
        RECORD_AUDIO => {
            let each = n * BLOCK_BYTES;
            Ok(b.get(5..5 + 2 * each).map(|d| (Record::Audio(&d[..each], &d[each..]), 5 + 2 * each)))
        }
        t => Err(format!("SKM2 record tag {t}")),
    }
}

pub fn video_record(au: &[u8], out: &mut Vec<u8>) {
    out.push(RECORD_VIDEO);
    out.extend_from_slice(&(au.len() as u32).to_le_bytes());
    out.extend_from_slice(au);
}

pub fn audio_record(left: &[u8], right: &[u8], out: &mut Vec<u8>) {
    debug_assert!(left.len() == right.len() && left.len() % BLOCK_BYTES == 0);
    out.push(RECORD_AUDIO);
    out.extend_from_slice(&((left.len() / BLOCK_BYTES) as u32).to_le_bytes());
    out.extend_from_slice(left);
    out.extend_from_slice(right);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_and_records_round_trip_and_a_cut_record_asks_for_more() {
        let h = Header { width: 960, height: 544, fps_num: 299_699, fps_den: 10_000, frames: 750, audio_rate: 48_000, audio_blocks: 9, lead_frames: 8, refs: 3 };
        assert_eq!(Header::decode(&h.encode()).unwrap(), h);
        assert!((h.fps() - 29.9699).abs() < 1e-4);
        let mut file = Vec::new();
        video_record(&[1, 2, 3], &mut file);
        audio_record(&[7; BLOCK_BYTES], &[8; BLOCK_BYTES], &mut file);
        let (r, n) = next_record(&file).unwrap().unwrap();
        assert_eq!((r, n), (Record::Video(&[1, 2, 3]), 8));
        let (r, m) = next_record(&file[n..]).unwrap().unwrap();
        assert_eq!(r, Record::Audio(&[7; BLOCK_BYTES], &[8; BLOCK_BYTES]));
        assert_eq!(n + m, file.len());
        assert_eq!(next_record(&file[n..file.len() - 1]).unwrap(), None, "a cut record waits for more bytes");
        assert!(next_record(&[9, 0, 0, 0, 0]).is_err());
        assert!(Header::decode(b"SKMV....").is_err());
    }
}
