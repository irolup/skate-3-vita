//! An MP3 file decoded frame by frame with minimp3. Tags and damaged parts are skipped (the decoder looks for the next
//! frame); mono comes out on both sides.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use minimp3_sys::{mp3dec_decode_frame, mp3dec_frame_info_t, mp3dec_init, mp3dec_t};

/// Samples per channel of the longest frame.
pub const FRAME: usize = 1152;
const BUFFER: usize = 16 * 1024;
/// Refilled below this: the decoder checks the frames that follow before it trusts a sync word.
const LOW: usize = 8 * 1024;
/// The loudness songs are brought down to, as RMS of full scale: the game's own songs are around -12 LUFS, today's
/// records around -6 (measured 24 Dec 2026), which would cover the board's sounds.
const TARGET_RMS: f32 = 0.2;

pub struct Mp3 {
    path: PathBuf,
    file: File,
    /// Where the next read starts in the file.
    at: u64,
    len: u64,
    state: Box<mp3dec_t>,
    buffer: Vec<u8>,
    start: usize,
    pub rate: u32,
}

/// The bytes an ID3v2 tag takes at the front of a file (0 without one).
pub fn tag_size(head: &[u8]) -> u64 {
    match head {
        [b'I', b'D', b'3', _, _, flags, a, b, c, d, ..] if (a | b | c | d) & 0x80 == 0 => {
            let size = [a, b, c, d].iter().fold(0u64, |n, x| n << 7 | u64::from(**x));
            10 + size + if flags & 0x10 != 0 { 10 } else { 0 }
        }
        _ => 0,
    }
}

impl Mp3 {
    /// Opens the file at its first frame; an error when no frame is found.
    pub fn open(path: &Path) -> Result<Self, String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut file = File::open(path).map_err(err)?;
        let len = file.metadata().map_err(err)?.len();
        let mut head = [0u8; 10];
        let at = if file.read_exact(&mut head).is_ok() { tag_size(&head) } else { 0 };
        let at = if at < len { at } else { 0 };
        file.seek(SeekFrom::Start(at)).map_err(err)?;
        let mut state = Box::new(unsafe { std::mem::zeroed::<mp3dec_t>() });
        unsafe { mp3dec_init(&mut *state) };
        let mut mp3 = Self { path: path.to_owned(), file, at, len, state, buffer: Vec::with_capacity(BUFFER), start: 0, rate: 0 };
        let mut pcm = [0i16; FRAME * 2];
        mp3.next_frame(&mut pcm)?.ok_or_else(|| format!("{}: no MP3 sound in it", path.display()))?;
        // From the first frame again: nothing of the song is lost.
        mp3.seek(at)?;
        Ok(mp3)
    }

    fn seek(&mut self, at: u64) -> Result<(), String> {
        self.file.seek(SeekFrom::Start(at)).map_err(|e| format!("{}: {e}", self.path.display()))?;
        self.at = at;
        self.buffer.clear();
        self.start = 0;
        unsafe { mp3dec_init(&mut *self.state) };
        Ok(())
    }

    fn fill(&mut self) -> Result<(), String> {
        if self.buffer.len() - self.start >= LOW || self.at >= self.len {
            return Ok(());
        }
        self.buffer.drain(..self.start);
        self.start = 0;
        let have = self.buffer.len();
        self.buffer.resize(BUFFER, 0);
        let mut got = self.file.read(&mut self.buffer[have..]);
        if got.is_err() {
            // The console slept: its open files are gone. The same place of a new one.
            got = File::open(&self.path).and_then(|mut f| {
                f.seek(SeekFrom::Start(self.at))?;
                self.file = f;
                self.file.read(&mut self.buffer[have..])
            });
        }
        match got {
            Ok(n) => {
                self.buffer.truncate(have + n);
                self.at = if n == 0 { self.len } else { self.at + n as u64 };
                Ok(())
            }
            Err(e) => {
                self.buffer.truncate(have);
                Err(format!("{}: {e}", self.path.display()))
            }
        }
    }

    /// The next frame into `pcm` as interleaved stereo: how many samples per side, None at the end of the song.
    pub fn next_frame(&mut self, pcm: &mut [i16; FRAME * 2]) -> Result<Option<usize>, String> {
        loop {
            self.fill()?;
            let data = &self.buffer[self.start..];
            if data.is_empty() {
                return Ok(None);
            }
            let mut info = unsafe { std::mem::zeroed::<mp3dec_frame_info_t>() };
            // `pcm` holds the decoder's largest frame (MINIMP3_MAX_SAMPLES_PER_FRAME); it reads `data` only.
            let samples = unsafe { mp3dec_decode_frame(&mut *self.state, data.as_ptr(), data.len() as i32, pcm.as_mut_ptr(), &mut info) };
            let used = (info.frame_bytes.max(0) as usize).min(data.len());
            if used == 0 {
                // No frame in what is left: at the end of the file that is the end of the song.
                if self.at >= self.len {
                    return Ok(None);
                }
                self.start = self.buffer.len();
                continue;
            }
            self.start += used;
            let samples = (samples.max(0) as usize).min(FRAME);
            if samples == 0 {
                continue;
            }
            self.rate = info.hz.max(0) as u32;
            if info.channels == 1 {
                for i in (0..samples).rev() {
                    (pcm[2 * i], pcm[2 * i + 1]) = (pcm[i], pcm[i]);
                }
            }
            return Ok(Some(samples));
        }
    }

    /// The gain that brings a loud song down to the game's (never above 1): from a few short looks along the file. The
    /// song is at its start again after.
    pub fn level(&mut self) -> Result<f32, String> {
        const LOOKS: u64 = 6;
        let first = self.at - (self.buffer.len() as u64);
        let (mut sum, mut count) = (0.0f64, 0u64);
        let mut pcm = [0i16; FRAME * 2];
        for k in 1..=LOOKS {
            self.seek(first + (self.len - first) * k / (LOOKS + 1))?;
            for n in 0..8 {
                let Some(samples) = self.next_frame(&mut pcm)? else { break };
                // The first frames after a jump miss the data they share with the ones before.
                if n >= 3 {
                    sum += pcm[..samples * 2].iter().map(|&s| (f64::from(s) / 32768.0).powi(2)).sum::<f64>();
                    count += samples as u64 * 2;
                }
            }
        }
        self.seek(first)?;
        let rms = if count == 0 { 0.0 } else { (sum / count as f64).sqrt() as f32 };
        Ok(if rms > TARGET_RMS { TARGET_RMS / rms } else { 1.0 })
    }
}
