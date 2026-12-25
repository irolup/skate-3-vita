//! `music_live.pak` (Phase 5 C12, slice M2): the interactive music. The disc's `world` (DJ pieces) and `game` (race and
//! chase) PathFinder sets as 24 kHz IMA ADPCM, one `.ima` per segment (about 2 s each) in one blob per set with a table
//! (`live/<set>.bin`, `live/<set>.tab`: count, then (offset, length) u32 pairs), their graphs (`live/<set>.mpf`), the
//! race stings (`live/overlays/<name>.ima`) and `live/zones.json`: the playlists, DJ tuning, race tuning, the id tables
//! and each district's music zones (upstream `audio_export` and the map's `music_*` emitters, `eVolumeType` 4).
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use skate_audio::music::pathfinder::format::Graph;
use vita_pack::files::File;

const RATE: u32 = 24_000;
/// Subsongs per vgmstream process.
const RANGE: usize = 200;
/// The race overlay's settings record, its names field and gain field (upstream `race_overlay`).
const OVERLAY_RECORD: &str = "C37B3862A94AFF2E";
const OVERLAY_NAMES: &str = "2834CACED3DB5A4E";
const OVERLAY_GAIN: &str = "BD415D2388E07070";

/// To 24 kHz (the disc's pieces are 44.1 kHz, a few 48 kHz), a windowed sinc low pass at 11.4 kHz; the edges hold the
/// first and last sample (each segment stands alone: which one follows is the graph's choice).
fn resample(x: &[i16], from: u32) -> Vec<i16> {
    const TAPS: i64 = 16;
    let step = f64::from(from) / f64::from(RATE);
    let cutoff = 0.95 / step;
    let n = x.len() as i64;
    let out = (x.len() as u64 * u64::from(RATE) / u64::from(from)) as usize;
    (0..out)
        .map(|i| {
            let at = i as f64 * step;
            let centre = at.floor() as i64;
            let (mut sum, mut weight) = (0.0f64, 0.0f64);
            for k in centre - TAPS + 1..=centre + TAPS {
                let d = at - k as f64;
                let window = 0.5 + 0.5 * (std::f64::consts::PI * d / TAPS as f64).cos();
                let a = std::f64::consts::PI * d * cutoff;
                let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                let w = sinc * window;
                sum += w * f64::from(x[k.clamp(0, n - 1) as usize]);
                weight += w;
            }
            (sum / weight).round().clamp(-32768.0, 32767.0) as i16
        })
        .collect()
}

/// A PCM16 WAV's channels and rate.
fn wav(path: &Path) -> Result<(u32, Vec<Vec<i16>>), String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bad = || format!("{}: not a PCM16 WAV", path.display());
    if b.get(..4) != Some(b"RIFF") {
        return Err(bad());
    }
    let (mut at, mut format) = (12, None);
    while let Some(head) = b.get(at..at + 8) {
        let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        let body = b.get(at + 8..at + 8 + len).ok_or_else(bad)?;
        match &head[..4] {
            b"fmt " if body.len() >= 16 && body[14..16] == [16, 0] => {
                format = Some((u32::from_le_bytes(body[4..8].try_into().unwrap()), usize::from(u16::from_le_bytes([body[2], body[3]]))));
            }
            b"data" => {
                let (rate, count) = format.ok_or_else(bad)?;
                let mut channels = vec![Vec::new(); count.max(1)];
                for frame in body.chunks_exact(2 * count.max(1)) {
                    for (c, s) in frame.chunks_exact(2).enumerate() {
                        channels[c].push(i16::from_le_bytes([s[0], s[1]]));
                    }
                }
                return Ok((rate, channels));
            }
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    Err(bad())
}

/// One set: its graph, blob and table.
fn set(name: &str, music: &Path, vgmstream: &Path, work: &Path, files: &mut Vec<File>) -> Result<(), String> {
    let mpf = music.join(format!("{name}.mpf"));
    let bytes = std::fs::read(&mpf).map_err(|e| format!("{}: {e}", mpf.display()))?;
    let count = Graph::parse(&bytes)?.durations.len();
    let mpf = std::fs::canonicalize(&mpf).map_err(|e| e.to_string())?;
    let (mut blob, mut table) = (Vec::new(), (count as u32).to_le_bytes().to_vec());
    for first in (1..=count).step_by(RANGE) {
        let last = (first + RANGE - 1).min(count);
        let status = Command::new(vgmstream)
            .args(["-i", "-s", &first.to_string(), "-S", &last.to_string(), "-o", "?s.wav"])
            .arg(&mpf)
            .current_dir(work)
            .stdout(Stdio::null())
            .status()
            .map_err(|e| format!("{}: {e}", vgmstream.display()))?;
        if !status.success() {
            return Err(format!("{name}: vgmstream failed on subsongs {first}..{last}"));
        }
        let paths: Vec<_> = (first..=last).map(|n| work.join(format!("{n}.wav"))).collect();
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
        let encoded: Vec<Result<Vec<u8>, String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = paths
                .chunks(paths.len().div_ceil(workers).max(1))
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|p| {
                                let (rate, channels) = wav(p)?;
                                if rate < RATE {
                                    return Err(format!("{}: {rate} Hz", p.display()));
                                }
                                let out: Vec<Vec<i16>> = channels.iter().map(|c| resample(c, rate)).collect();
                                Ok(skate_audio::adpcm::to_ima(RATE, &out))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        for segment in encoded {
            let segment = segment?;
            table.extend((blob.len() as u32).to_le_bytes());
            table.extend((segment.len() as u32).to_le_bytes());
            blob.extend(segment);
        }
        for p in &paths {
            std::fs::remove_file(p).map_err(|e| e.to_string())?;
        }
        println!("  {name}: {last} of {count}");
    }
    println!("  {name}: {count} segments, {} KiB", blob.len() / 1024);
    files.push(File { path: format!("live/{name}.mpf"), bytes });
    files.push(File { path: format!("live/{name}.tab"), bytes: table });
    files.push(File { path: format!("live/{name}.bin"), bytes: blob });
    Ok(())
}

/// `zones.json` from the audio export's manifest and the menu tables.
fn zones(assets: &Path, files: &mut Vec<File>) -> Result<(), String> {
    let read = |p: &str| -> Result<Value, String> {
        let path = assets.join(p);
        serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| format!("{}: {e}", path.display()))
    };
    let manifest = read("private/audio/audio_manifest.json")?;
    let tables = read("private/menu-tables.json")?;
    for key in ["music_zones", "race_music", "music_settings", "music_overlays", "emitters"] {
        if manifest[key].is_null() {
            return Err(format!("the audio manifest has no `{key}`: run the audio export of a newer pin"));
        }
    }
    if tables["ipod_ids"].as_array().is_none_or(Vec::is_empty) {
        return Err("menu-tables.json has no `ipod_ids`: rebuild it with the newer extractor".into());
    }
    let mut districts = serde_json::Map::new();
    for map in ["DownTown", "University", "Industrial"] {
        let file = format!("music_{}", map.to_lowercase());
        let records: Vec<Value> = manifest["emitters"][&file]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["kind"] == 4 && r["flags"] == 0 && r["playlist"].is_string())
            .map(|r| json!({"position": r["position"], "extent": r["extent"], "core": r["scalars"][0],
                "forward": [r["scalars"][1], r["scalars"][2], r["scalars"][3]], "attribute": r["sound_id"], "playlist": r["playlist"]}))
            .collect();
        println!("  {map}: {} music zones", records.len());
        districts.insert(map.into(), Value::Array(records));
    }
    // The race stings, and the default one (retail's record names them by race slot; every slot names the same).
    let record = &manifest["music_settings"][OVERLAY_RECORD]["fields"];
    let name = record[OVERLAY_NAMES][0].as_str().unwrap_or_default();
    let gain = record[OVERLAY_GAIN].as_f64().unwrap_or(1.0);
    let overlay = manifest["music_overlays"][name]["file"].as_str().ok_or("no race overlay in the manifest")?;
    let (rate, channels) = wav(&assets.join("private/audio").join(overlay))?;
    files.push(File { path: "live/overlays/race.ima".into(), bytes: skate_audio::adpcm::to_ima(rate, &channels) });
    println!("  race sting: {name} at gain {gain}");
    let json = json!({"playlists": manifest["music_zones"]["playlists"], "interactive": manifest["music_zones"]["interactive"],
        "race_music": manifest["race_music"], "overlay_gain": gain, "ipod_ids": tables["ipod_ids"], "dj_ids": tables["dj_ids"],
        "zones": districts});
    files.push(File { path: "live/zones.json".into(), bytes: serde_json::to_vec(&json).map_err(|e| e.to_string())? });
    Ok(())
}

pub fn bake(music: &Path, vgmstream: &Path, assets: &Path, out: &Path) -> Result<(), String> {
    let started = std::time::Instant::now();
    let vgmstream = std::fs::canonicalize(vgmstream).map_err(|e| format!("{}: {e}", vgmstream.display()))?;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let work = out.join("live-work");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    zones(assets, &mut files)?;
    for name in ["game", "world"] {
        set(name, music, &vgmstream, &work, &mut files)?;
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())?;
    let pack = vita_pack::files::to_pack(&files);
    let path = out.join("music_live.pak");
    std::fs::write(&path, &pack).map_err(|e| e.to_string())?;
    let entries = vita_pack::files::index_of(&pack)?;
    std::fs::write(out.join("music_live.pak.idx"), vita_pack::files::encode_index(&pack[24..56], &entries)).map_err(|e| e.to_string())?;
    println!("{}: {} KiB [{:.0} s]", path.display(), pack.len() / 1024, started.elapsed().as_secs_f32());
    Ok(())
}
