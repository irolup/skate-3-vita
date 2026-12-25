//! A song decoded ahead of the audio thread by a thread of its own: about 1.4 s in blocks of 16 KiB. The two sides
//! share counters only, so the audio thread never waits.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use crate::mp3::{FRAME, Mp3};

const BLOCK: usize = 4096;
const BLOCKS: usize = 16;
/// Frames held.
pub const CAPACITY: u64 = (BLOCK * BLOCKS) as u64;

pub struct Stream {
    /// Stereo frames (left in the low half), the frame `i` of the song at `i % CAPACITY`.
    blocks: Vec<Box<[AtomicU32]>>,
    pub rate: u32,
    pub gain: f32,
    /// Frames decoded so far.
    written: AtomicU64,
    /// The reader needs nothing before this frame.
    read: AtomicU64,
    finished: AtomicBool,
    closed: AtomicBool,
    /// Blocks of sound the audio thread asked for too early.
    pub late: AtomicU32,
}

impl Stream {
    fn new(rate: u32, gain: f32) -> Result<Self, String> {
        let mut blocks = Vec::with_capacity(BLOCKS);
        for _ in 0..BLOCKS {
            let mut b: Vec<AtomicU32> = Vec::new();
            b.try_reserve_exact(BLOCK).map_err(|_| "no memory for the song's read-ahead")?;
            b.resize_with(BLOCK, || AtomicU32::new(0));
            blocks.push(b.into_boxed_slice());
        }
        Ok(Self { blocks, rate, gain, written: AtomicU64::new(0), read: AtomicU64::new(0), finished: AtomicBool::new(false),
            closed: AtomicBool::new(false), late: AtomicU32::new(0) })
    }

    /// Opens the song and decodes its first part here; `spawn` runs the rest of the work on a thread.
    pub fn open(path: &Path) -> Result<(Arc<Self>, Decoder), String> {
        let mut mp3 = Mp3::open(path)?;
        // Above 48 kHz there is no MP3.
        let gain = mp3.level()?;
        let stream = Arc::new(Self::new(mp3.rate, gain)?);
        let mut decoder = Decoder { mp3, stream: stream.clone(), pcm: Box::new([0; FRAME * 2]) };
        while stream.written.load(Ordering::Relaxed) < CAPACITY / 4 && decoder.step()? {}
        Ok((stream, decoder))
    }

    /// Frame `i` of the song as full-scale floats, when it is held.
    pub fn get(&self, i: u64, side: usize) -> f32 {
        let i = (i % CAPACITY) as usize;
        let v = self.blocks[i / BLOCK][i % BLOCK].load(Ordering::Relaxed);
        f32::from((v >> (16 * side as u32)) as u16 as i16) / 32768.0
    }

    /// The audio thread is about to read `first..end`: whether that is decoded (or past the song's end).
    pub fn ready(&self, first: u64, end: u64) -> bool {
        self.read.store(first, Ordering::Release);
        let ready = self.finished.load(Ordering::Acquire) || end <= self.written.load(Ordering::Acquire);
        if !ready {
            self.late.fetch_add(1, Ordering::Relaxed);
        }
        ready
    }

    /// The frames of the song, once it is decoded to its end.
    pub fn end(&self) -> Option<u64> {
        self.finished.load(Ordering::Acquire).then(|| self.written.load(Ordering::Acquire))
    }

    /// The song is over or replaced: its thread ends.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
}

pub struct Decoder {
    mp3: Mp3,
    stream: Arc<Stream>,
    pcm: Box<[i16; FRAME * 2]>,
}

impl Decoder {
    /// Decodes one frame; false at the song's end.
    fn step(&mut self) -> Result<bool, String> {
        let Some(samples) = self.mp3.next_frame(&mut self.pcm)? else {
            self.stream.finished.store(true, Ordering::Release);
            return Ok(false);
        };
        let at = self.stream.written.load(Ordering::Relaxed);
        for (k, f) in self.pcm[..samples * 2].chunks_exact(2).enumerate() {
            let i = ((at + k as u64) % CAPACITY) as usize;
            self.stream.blocks[i / BLOCK][i % BLOCK].store(u32::from(f[0] as u16) | u32::from(f[1] as u16) << 16, Ordering::Relaxed);
        }
        self.stream.written.store(at + samples as u64, Ordering::Release);
        Ok(true)
    }

    /// Keeps the song decoded ahead until it ends or is closed. A card error ends the song.
    pub fn run(mut self) -> Result<(), String> {
        while !self.stream.closed.load(Ordering::Acquire) {
            let ahead = self.stream.written.load(Ordering::Relaxed).saturating_sub(self.stream.read.load(Ordering::Acquire));
            if ahead + FRAME as u64 > CAPACITY {
                std::thread::sleep(Duration::from_millis(40));
                continue;
            }
            match self.step() {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(e) => {
                    self.stream.finished.store(true, Ordering::Release);
                    return Err(e);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real song (`VITA_MUSIC_TEST=<file.mp3>`) through the thread and the reader equals the file decoded at once.
    #[test]
    #[ignore = "data-gated: VITA_MUSIC_TEST"]
    fn a_song_streams_as_it_decodes() {
        let path = std::path::PathBuf::from(std::env::var("VITA_MUSIC_TEST").expect("VITA_MUSIC_TEST"));
        let (mut whole, mut mp3, mut pcm) = (Vec::new(), Mp3::open(&path).unwrap(), [0i16; FRAME * 2]);
        let started = std::time::Instant::now();
        while let Some(n) = mp3.next_frame(&mut pcm).unwrap() {
            whole.extend_from_slice(&pcm[..n * 2]);
        }
        println!("{:.1} s at {} Hz decoded in {:?}", whole.len() as f32 / 2.0 / mp3.rate as f32, mp3.rate, started.elapsed());
        let (stream, decoder) = Stream::open(&path).unwrap();
        println!("gain {:.2}", stream.gain);
        let thread = std::thread::spawn(move || decoder.run());
        let mut at = 0u64;
        loop {
            if !stream.ready(at, at + 600) {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            let end = stream.end().unwrap_or(u64::MAX).min(at + 600);
            for i in at..end {
                let want = &whole[i as usize * 2..][..2];
                assert_eq!([0, 1].map(|s| (stream.get(i, s) * 32768.0) as i16), want, "frame {i}");
            }
            if stream.end().is_some_and(|e| at + 600 >= e) {
                break;
            }
            at += 600;
        }
        assert_eq!(stream.end(), Some(whole.len() as u64 / 2));
        thread.join().unwrap().unwrap();
    }
}
