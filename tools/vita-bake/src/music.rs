//! `music.pak` (Phase 5 C12, slice M1): the disc's soundtrack (`data/audio/music/ipod.mpf` and its stream), one
//! `music/ipod/<NN>.ima` per song (32 kHz IMA ADPCM, stereo; the Vita keeps the pack on the card and streams a song at
//! a time) and `music/ipod.txt`: per line `track frames replay_start replay_end` (the song's `$replay` excerpt, a
//! sub-range of it, in frames). A song's segments are what upstream plays for it (`music.rs` `Sequencer::start`):
//! the graph's variable `ipod` = the track, event 0x16D750, then the segments until the stream stops. vgmstream
//! decodes them (each a subsong, EA-XMA) and ffmpeg resamples 44.1 kHz to 32 kHz.
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use skate_audio::music::pathfinder::format::Graph;
use skate_audio::music::pathfinder::stream::Stream;
use vita_pack::files::File;

const RATE: u32 = 32_000;
const SOURCE_RATE: u32 = 44_100;
/// The soundtrack's play event and its replay section's (upstream `SOUNDTRACK_PLAY` / `SOUNDTRACK_REPLAY`).
const PLAY: u32 = 0x16D750;
const REPLAY: u32 = 0x37F4CB;

/// The segments of `track` under `event`, which picks its entry by the variable `var` (the song's event reads `ipod`,
/// the replay excerpt's `replay`; upstream sets `ipod` for both, so its excerpt never starts).
fn segments(graph: &Graph, var: &str, track: i32, event: u32) -> Result<Vec<u32>, String> {
    let mut stream = Stream::new(graph, 1);
    if !stream.set_var(graph, var, track) || !stream.post(graph, event) {
        return Err(format!("ipod.mpf has no variable `{var}` or event {event:#x}"));
    }
    let out: Vec<u32> = std::iter::from_fn(|| stream.next_segment(graph)).take(1000).collect();
    if out.is_empty() || out.len() >= 1000 {
        return Err(format!("track {track}: {} segments", out.len()));
    }
    Ok(out)
}

/// A PCM16 stereo WAV's samples, interleaved.
fn wav(path: &Path) -> Result<Vec<u8>, String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bad = || format!("{}: not a stereo 44.1 kHz PCM16 WAV", path.display());
    if b.get(..4) != Some(b"RIFF") {
        return Err(bad());
    }
    let (mut at, mut format) = (12, false);
    while let Some(head) = b.get(at..at + 8) {
        let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        let body = b.get(at + 8..at + 8 + len).ok_or_else(bad)?;
        match &head[..4] {
            b"fmt " => format = body.len() >= 16 && body[..4] == [1, 0, 2, 0] && body[4..8] == SOURCE_RATE.to_le_bytes() && body[14..16] == [16, 0],
            b"data" if format => return Ok(body.to_vec()),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    Err(bad())
}

/// Interleaved stereo 44.1 kHz PCM16 to planar 32 kHz.
fn resample(pcm: &[u8]) -> Result<[Vec<i16>; 2], String> {
    let (from, to) = (SOURCE_RATE.to_string(), RATE.to_string());
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "s16le", "-ar", &from, "-ac", "2", "-i", "-", "-f", "s16le", "-ar", &to, "-ac", "2", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let mut input = child.stdin.take().expect("piped");
    let out = std::thread::scope(|scope| {
        let writer = scope.spawn(move || input.write_all(pcm));
        let out = child.wait_with_output();
        writer.join().expect("writer").map_err(|e| e.to_string())?;
        out.map_err(|e| e.to_string())
    })?;
    if !out.status.success() {
        return Err("ffmpeg failed".into());
    }
    let mut channels = [Vec::with_capacity(out.stdout.len() / 4), Vec::with_capacity(out.stdout.len() / 4)];
    for frame in out.stdout.chunks_exact(4) {
        channels[0].push(i16::from_le_bytes([frame[0], frame[1]]));
        channels[1].push(i16::from_le_bytes([frame[2], frame[3]]));
    }
    Ok(channels)
}

pub fn bake(music: &Path, vgmstream: &Path, out: &Path) -> Result<(), String> {
    let started = std::time::Instant::now();
    let mpf = music.join("ipod.mpf");
    let graph = Graph::parse(&std::fs::read(&mpf).map_err(|e| format!("{}: {e}", mpf.display()))?)?;
    let tracks = graph.entries(1).len();
    let mpf = std::fs::canonicalize(&mpf).map_err(|e| e.to_string())?;
    let vgmstream = std::fs::canonicalize(vgmstream).map_err(|e| format!("{}: {e}", vgmstream.display()))?;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let work = out.join("music-work");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let (mut files, mut index, mut seconds) = (Vec::new(), String::new(), 0.0f64);
    for track in 1..=tracks {
        let list = segments(&graph, "ipod", track as i32, PLAY)?;
        // vgmstream's subsong n is the graph's segment n - 1; one process for the song's run of subsongs.
        let (first, last) = (*list.iter().min().unwrap() + 1, *list.iter().max().unwrap() + 1);
        let status = Command::new(&vgmstream)
            .args(["-i", "-s", &first.to_string(), "-S", &last.to_string(), "-o", "?s.wav"])
            .arg(&mpf)
            .current_dir(&work)
            .stdout(Stdio::null())
            .status()
            .map_err(|e| format!("{}: {e}", vgmstream.display()))?;
        if !status.success() {
            return Err(format!("track {track}: vgmstream failed on subsongs {first}..{last}"));
        }
        let (mut pcm, mut starts) = (Vec::new(), Vec::new());
        for &segment in &list {
            starts.push(pcm.len() / 4);
            pcm.extend(wav(&work.join(format!("{}.wav", segment + 1)))?);
        }
        starts.push(pcm.len() / 4);
        for entry in std::fs::read_dir(&work).map_err(|e| e.to_string())?.flatten() {
            std::fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
        let channels = resample(&pcm)?;
        let frames = channels[0].len();
        // The replay excerpt: the song's own segments from its first to its last.
        let replay = segments(&graph, "replay", track as i32, REPLAY)?;
        let at = list.iter().position(|&s| s == replay[0]);
        let range = at.filter(|&a| list.get(a..a + replay.len()) == Some(&replay[..])).map(|a| (starts[a], starts[a + replay.len()]));
        let (from, to) = match range {
            Some(r) => {
                let scale = |f: usize| (f as u64 * u64::from(RATE) / u64::from(SOURCE_RATE)) as usize;
                (scale(r.0).min(frames), scale(r.1).min(frames))
            }
            None => {
                println!("  track {track}: its replay section is not a run of its segments; the whole song");
                (0, frames)
            }
        };
        index.push_str(&format!("{track} {frames} {from} {to}\n"));
        seconds += frames as f64 / f64::from(RATE);
        println!("  track {track}: {} segments, {:.0} s, replay {:.0} to {:.0} s", list.len(), frames as f32 / RATE as f32, from as f32 / RATE as f32, to as f32 / RATE as f32);
        files.push(File { path: format!("music/ipod/{track:02}.ima"), bytes: skate_audio::adpcm::to_ima(RATE, &channels) });
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())?;
    files.push(File { path: "music/ipod.txt".into(), bytes: index.into_bytes() });
    let pack = vita_pack::files::to_pack(&files);
    let path = out.join("music.pak");
    std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
    let entries = vita_pack::files::index_of(&pack)?;
    std::fs::write(out.join("music.pak.idx"), vita_pack::files::encode_index(&pack[24..56], &entries)).map_err(|e| e.to_string())?;
    println!("{}: {tracks} songs, {:.0} min, {} KiB [{:.0} s]", path.display(), seconds / 60.0, pack.len() / 1024, started.elapsed().as_secs_f32());
    Ok(())
}
