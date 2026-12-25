//! `vita-bake movie IN.vp6 OUT.skm2 [WxH = 960x544] [refs = 3] [bitrate = 2M] [LANG = EN]` (Phase 5 C11f, F1): a disc
//! movie (EA MV container, VP6 video, EA-XA audio) into the Vita's movie file (`skate_data::movie_pack`).
//! Video: ffmpeg decodes the VP6 and x264 writes H.264 (main profile, no B-frames, an access unit delimiter per frame,
//! the hardware decoder's input), split here into access units. Audio: the language's EA-XA blocks are decoded (the
//! reference's decoder, below), folded to stereo with retail's output table (Lo = 0.707 L + 0.5 C + 0.5 Ls, Ro
//! mirrored, LFE dropped; the movie's channel order is L, C, R, Ls, Rs, LFE) and stored as skate-audio IMA blocks.
//! The audio is laid in the file ahead of the picture by `LEAD` video frames.
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use skate_data::movie_pack as pack;

/// Video frames of audio laid ahead of the picture.
const LEAD: u32 = 8;

pub fn bake(args: &[&str]) -> Result<(), String> {
    // `--beside OTHER.vp6`: the two movies side by side in one picture (the camera previews, one decoder for both).
    let beside = args.iter().position(|a| *a == "--beside").and_then(|i| args.get(i + 1)).copied();
    let args: Vec<&str> = match args.iter().position(|a| *a == "--beside") {
        Some(i) => args.iter().enumerate().filter(|(k, _)| *k != i && *k != i + 1).map(|(_, a)| *a).collect(),
        None => args.to_vec(),
    };
    let [input, output, rest @ ..] = args.as_slice() else { return Err("usage: movie IN.vp6 OUT.skm2 [WxH] [refs] [bitrate] [LANG] [--beside OTHER.vp6]".into()) };
    let size = rest.first().copied().unwrap_or("960x544");
    let (w, h) = size.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))).ok_or("size is WxH")?;
    let refs = rest.get(1).copied().unwrap_or("3");
    let bitrate = rest.get(2).copied().unwrap_or("2M");
    let lang = rest.get(3).copied().unwrap_or("EN").as_bytes();
    let lang: [u8; 2] = lang.try_into().map_err(|_| "LANG is two letters")?;
    let file = std::fs::File::open(input).map_err(|e| format!("{input}: {e}"))?;
    let mut reader = container::Reader::new(std::io::BufReader::new(file)).map_err(|e| format!("{input}: {e:?}"))?;
    let head = reader.header;
    println!("movie {input}: {}x{} {:.3} fps {} frames", head.width, head.height, head.fps(), head.frames);

    // Audio: every block of the language, six channels, then stereo.
    let mut state = [audio::XaChannel::default(); 6];
    let mut stereo: [Vec<i16>; 2] = [Vec::new(), Vec::new()];
    while let Some(chunk) = reader.next_chunk().map_err(|e| format!("{input}: {e:?}"))? {
        if let container::Chunk::Audio { language, data } = chunk {
            if language == lang {
                let six = audio::decode_block(&data, &mut state).ok_or("a cut audio block")?;
                fold(&six, &mut stereo);
            }
        }
    }
    // A silent movie (the camera previews) is allowed with `--beside`; any other must have its language's audio.
    if stereo[0].is_empty() && beside.is_none() {
        return Err(format!("no audio for language {}", String::from_utf8_lossy(&lang)));
    }
    println!("audio: {} samples ({:.1} s) at 48 kHz", stereo[0].len(), stereo[0].len() as f64 / 48_000.0);
    let encoded = [skate_audio::adpcm::Adpcm::encode(&stereo[0]), skate_audio::adpcm::Adpcm::encode(&stereo[1])];
    let blocks = [encoded[0].blocks(), encoded[1].blocks()];
    let total_blocks = blocks[0].len() / pack::BLOCK_BYTES;

    // Video: H.264 access units.
    let scale = format!("scale={w}:{h}");
    let graph = format!("[0:v][1:v]hstack=inputs=2,{scale}[v]");
    let inputs: Vec<&str> = match beside {
        Some(other) => vec!["-i", input, "-i", other, "-filter_complex", &graph, "-map", "[v]"],
        None => vec!["-i", input, "-vf", &scale],
    };
    let mut ff = Command::new("ffmpeg")
        .args(["-v", "error"]).args(&inputs)
        .args(["-pix_fmt", "yuv420p", "-c:v", "libx264", "-profile:v", "main", "-level", "3.1",
            "-bf", "0", "-refs", refs, "-b:v", bitrate, "-maxrate", bitrate, "-bufsize", "4M", "-g", "60", "-x264-params", "aud=1:repeat-headers=1",
            "-an", "-f", "h264", "-"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let mut raw = Vec::new();
    ff.stdout.take().unwrap().read_to_end(&mut raw).map_err(|e| e.to_string())?;
    if !ff.wait().map_err(|e| e.to_string())?.success() {
        return Err("ffmpeg failed".into());
    }
    let units = access_units(&raw);
    println!("video: {} access units, {} KiB", units.len(), raw.len() / 1024);

    let header = pack::Header { width: w, height: h, fps_num: head.rate, fps_den: head.scale, frames: units.len() as u32, audio_rate: 48_000,
        audio_blocks: total_blocks as u32, lead_frames: LEAD, refs: refs.parse().map_err(|_| "refs is a number")? };
    let mut out = header.encode().to_vec();
    let mut sent = 0usize;
    let fps = header.fps();
    for (i, au) in units.iter().enumerate() {
        let want = ((((i as u32 + LEAD) as f64 / fps) * 48_000.0) / pack::BLOCK_FRAMES as f64).ceil() as usize;
        let want = want.min(total_blocks);
        if want > sent {
            let (a, b) = (sent * pack::BLOCK_BYTES, want * pack::BLOCK_BYTES);
            pack::audio_record(&blocks[0][a..b], &blocks[1][a..b], &mut out);
            sent = want;
        }
        pack::video_record(au, &mut out);
    }
    if sent < total_blocks {
        let a = sent * pack::BLOCK_BYTES;
        pack::audio_record(&blocks[0][a..], &blocks[1][a..], &mut out);
    }
    std::fs::write(Path::new(output), &out).map_err(|e| format!("{output}: {e}"))?;
    println!("{output}: {} KiB (video {} KiB, audio {} KiB)", out.len() / 1024, raw.len() / 1024, total_blocks * pack::BLOCK_BYTES * 2 / 1024);
    Ok(())
}

/// The boot flow's movies (by `fe_movie` row) the Vita plays.
const BOOT_MOVIES: [&str; 2] = ["intro_movie", "coach_frank_intro"];

/// `vita-bake movies ASSETS OUT` (Phase 5 C11f): the movies the Vita plays, into `OUT` (the card's
/// `ux0:data/SKATEVITA/movies/`): the boot flow's rows (`<row>.skm2`, 960x544, 3 references, 2 Mb/s), the welcome
/// screen's camera previews side by side (`camera_preview.skm2`), and `movies.json` with each row's file, volume and
/// skip rules (read from the install's `fe_movie` rows). A movie already in `OUT` is kept (the intro takes minutes).
pub fn bake_set(assets: &str, out: &str) -> Result<(), String> {
    let root = Path::new(assets);
    let out_dir = Path::new(out);
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{out}: {e}"))?;
    let collections = skate_data::collections::Collections::load(root)?;
    let rows = skate_data::movie_rows::movie_rows(&collections);
    let movies = root.join("private/stock/data");
    let mut listed = Vec::new();
    for key in BOOT_MOVIES {
        let row = rows.iter().find(|r| r.key == key).ok_or_else(|| format!("no movie row {key}"))?;
        let input = movies.join(&row.folder).join(format!("{}_english_ntsc.vp6", row.file));
        let file = format!("{key}.skm2");
        let output = out_dir.join(&file);
        if output.exists() {
            println!("{file}: kept");
        } else {
            bake(&[&input.to_string_lossy(), &output.to_string_lossy()])?;
        }
        listed.push(serde_json::json!({
            "key": key, "file": file, "volume": row.volume, "skippable": row.skippable,
            "skip_after_ms": row.skip_after_ms, "back_exits": row.back_exits,
        }));
    }
    let preview = out_dir.join("camera_preview.skm2");
    if preview.exists() {
        println!("camera_preview.skm2: kept");
    } else {
        let low = movies.join("movies/cameraLow_english_ntsc.vp6");
        let high = movies.join("movies/cameraHigh_english_ntsc.vp6");
        bake(&[&low.to_string_lossy(), &preview.to_string_lossy(), "512x144", "1", "1500k", "EN", "--beside", &high.to_string_lossy()])?;
    }
    let doc = serde_json::json!({ "rows": listed });
    let path = out_dir.join("movies.json");
    std::fs::write(&path, serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{}: {} rows", path.display(), BOOT_MOVIES.len());
    Ok(())
}

/// Six interleaved channels (L, C, R, Ls, Rs, LFE) to stereo PCM16 by retail's table (1/32767 scale, clamped).
fn fold(six: &[i16], out: &mut [Vec<i16>; 2]) {
    const G707: f32 = std::f32::consts::FRAC_1_SQRT_2;
    for f in six.chunks_exact(6) {
        let s = |i: usize| f32::from(f[i]) / 32767.0;
        let l = (G707 * s(0) + 0.5 * s(1) + 0.5 * s(3)).clamp(-1.0, 1.0);
        let r = (G707 * s(2) + 0.5 * s(1) + 0.5 * s(4)).clamp(-1.0, 1.0);
        out[0].push((l * 32767.0).round() as i16);
        out[1].push((r * 32767.0).round() as i16);
    }
}

/// Splits an Annex-B stream at its access unit delimiters (NAL type 9).
fn access_units(raw: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while let Some(p) = raw[i..].windows(3).position(|w| w == [0, 0, 1]) {
        let at = i + p;
        if raw.get(at + 3).is_some_and(|b| b & 0x1F == 9) {
            starts.push(if at > 0 && raw[at - 1] == 0 { at - 1 } else { at });
        }
        i = at + 3;
    }
    starts.iter().enumerate().map(|(k, &a)| &raw[a..starts.get(k + 1).copied().unwrap_or(raw.len())]).collect()
}

mod container {
    use std::io::{Read, Seek, SeekFrom};

    /// `MVhd`: `VP60`, width, height, frame count, largest frame, rate / scale (299699 / 10000 = 29.97 fps).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Header {
        pub width: u16,
        pub height: u16,
        pub frames: u32,
        pub largest_frame: u32,
        pub rate: u32,
        pub scale: u32,
    }

    impl Header {
        pub fn fps(&self) -> f64 {
            if self.scale == 0 { 0.0 } else { f64::from(self.rate) / f64::from(self.scale) }
        }

        fn parse(body: &[u8]) -> Option<Self> {
            if body.len() < 24 || &body[..4] != b"VP60" {
                return None;
            }
            let u16le = |o: usize| u16::from_le_bytes([body[o], body[o + 1]]);
            let u32le = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
            Some(Self { width: u16le(4), height: u16le(6), frames: u32le(8), largest_frame: u32le(12), rate: u32le(16), scale: u32le(20) })
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum Chunk {
        /// A video frame (`MV0K` = key frame).
        Video { key: bool, data: Vec<u8> },
        /// An audio block of the language tag (`SD` + two characters, e.g. "EN").
        Audio { language: [u8; 2], data: Vec<u8> },
        /// Any other chunk (`SH??`, `SC??`, unknown tags), skipped by the player.
        Other { tag: [u8; 4] },
    }

    pub struct Reader<R> {
        inner: R,
        pub header: Header,
    }

    #[derive(Debug)]
    pub enum Error {
        Io(std::io::Error),
        /// The file does not start with an `MVhd` chunk holding a `VP60` header.
        NotAMovie,
        /// A chunk's size runs past the end of the file or is below its own header.
        BadChunk { at: u64 },
    }

    impl From<std::io::Error> for Error {
        fn from(e: std::io::Error) -> Self {
            Self::Io(e)
        }
    }

    impl<R: Read + Seek> Reader<R> {
        pub fn new(mut inner: R) -> Result<Self, Error> {
            let (tag, size) = read_head(&mut inner)?.ok_or(Error::NotAMovie)?;
            if &tag != b"MVhd" || size < 8 {
                return Err(Error::NotAMovie);
            }
            let mut body = vec![0; size as usize - 8];
            inner.read_exact(&mut body)?;
            let header = Header::parse(&body).ok_or(Error::NotAMovie)?;
            Ok(Self { inner, header })
        }

        /// The next chunk, `None` at the end of the file.
        pub fn next_chunk(&mut self) -> Result<Option<Chunk>, Error> {
            let at = self.inner.stream_position()?;
            let Some((tag, size)) = read_head(&mut self.inner)? else { return Ok(None) };
            if size < 8 {
                return Err(Error::BadChunk { at });
            }
            let len = size as usize - 8;
            let chunk = match &tag {
                b"MV0K" | b"MV0F" => Chunk::Video { key: &tag == b"MV0K", data: self.body(len, at)? },
                [b'S', b'D', a, b] => Chunk::Audio { language: [*a, *b], data: self.body(len, at)? },
                _ => {
                    self.inner.seek(SeekFrom::Current(len as i64))?;
                    Chunk::Other { tag }
                }
            };
            Ok(Some(chunk))
        }

        /// Back to the first chunk after the header (a looping movie).
        pub fn rewind(&mut self) -> Result<(), Error> {
            self.inner.seek(SeekFrom::Start(0))?;
            let (_, size) = read_head(&mut self.inner)?.ok_or(Error::NotAMovie)?;
            self.inner.seek(SeekFrom::Start(u64::from(size)))?;
            Ok(())
        }

        fn body(&mut self, len: usize, at: u64) -> Result<Vec<u8>, Error> {
            let mut data = vec![0; len];
            self.inner.read_exact(&mut data).map_err(|e| if e.kind() == std::io::ErrorKind::UnexpectedEof { Error::BadChunk { at } } else { Error::Io(e) })?;
            Ok(data)
        }
    }

    /// A chunk head, `None` at a clean end of file.
    fn read_head<R: Read>(r: &mut R) -> Result<Option<([u8; 4], u32)>, Error> {
        let mut head = [0u8; 8];
        let mut got = 0;
        while got < 8 {
            let n = r.read(&mut head[got..])?;
            if n == 0 {
                return if got == 0 { Ok(None) } else { Err(Error::BadChunk { at: 0 }) };
            }
            got += n;
        }
        Ok(Some(([head[0], head[1], head[2], head[3]], u32::from_le_bytes([head[4], head[5], head[6], head[7]]))))
    }
}

mod audio {

    /// vgmstream's EA_XA_TABLE: coefficient 1 at `k`, coefficient 2 at `k + 4` (k = the high nibble).
    const COEF: [i32; 20] = [0, 240, 460, 392, 0, 0, -208, -220, 0, 1, 3, 4, 7, 8, 10, 11, 0, -1, -3, -4];
    const FRAME_SAMPLES: usize = 28;

    /// One channel's decoder state.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct XaChannel {
        h1: i32,
        h2: i32,
    }

    impl XaChannel {
        /// Decodes one frame at the start of `data` into `out` (up to 28 samples); returns the frame's size in bytes.
        fn frame(&mut self, data: &[u8], out: &mut Vec<i16>, samples: usize) -> Option<usize> {
            let info = *data.first()?;
            if info == 0xEE {
                let need = 1 + 4 + FRAME_SAMPLES * 2;
                let d = data.get(..need)?;
                let be = |o: usize| i16::from_be_bytes([d[o], d[o + 1]]);
                self.h1 = i32::from(be(1));
                self.h2 = i32::from(be(3));
                out.extend((0..samples).map(|i| be(5 + 2 * i)));
                return Some(need);
            }
            let d = data.get(..15)?;
            let k = usize::from(info >> 4);
            let (c1, c2) = (COEF[k], COEF[k + 4]);
            let shift = u32::from(info & 0x0F) + 8;
            for i in 0..samples {
                let byte = d[1 + i / 2];
                let nibble = if i % 2 == 0 { byte >> 4 } else { byte & 0x0F };
                let mut s = (i32::from(nibble) << 28) >> shift;
                s = (s + c1 * self.h1 + c2 * self.h2) >> 8;
                let s = s.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
                out.push(s as i16);
                self.h2 = self.h1;
                self.h1 = s;
            }
            Some(15)
        }
    }

    /// Decodes one `SD` block body (after its 8-byte head) for `state.len()` channels; returns the samples interleaved
    /// per frame (`channels` values per sample), or `None` for a cut block.
    pub fn decode_block(body: &[u8], state: &mut [XaChannel]) -> Option<Vec<i16>> {
        let channels = state.len();
        let be32 = |o: usize| body.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let samples = be32(0)?;
        let base = 4 + 4 * channels;
        let mut per: Vec<Vec<i16>> = Vec::with_capacity(channels);
        for (c, ch) in state.iter_mut().enumerate() {
            let mut at = base + be32(4 + 4 * c)?;
            let mut out = Vec::with_capacity(samples);
            while out.len() < samples {
                let n = (samples - out.len()).min(FRAME_SAMPLES);
                at += ch.frame(body.get(at..)?, &mut out, n)?;
            }
            per.push(out);
        }
        let mut mixed = Vec::with_capacity(samples * channels);
        for i in 0..samples {
            mixed.extend(per.iter().map(|p| p[i]));
        }
        Some(mixed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_units_split_at_the_delimiters() {
        let raw = [0, 0, 0, 1, 9, 0xF0, 0, 0, 1, 0x65, 1, 2, 0, 0, 0, 1, 9, 0xF0, 0, 0, 1, 0x41, 3];
        let units = access_units(&raw);
        assert_eq!(units.len(), 2);
        assert_eq!(units[0], &raw[..12]);
        assert_eq!(units[1], &raw[12..]);
    }

    #[test]
    fn the_fold_follows_the_retail_table() {
        let mut out = [Vec::new(), Vec::new()];
        // L, C, R, Ls, Rs, LFE
        fold(&[10_000, 0, 0, 0, 0, 30_000, 0, 10_000, 0, 0, 0, 0], &mut out);
        assert_eq!(out[0][0], (0.707_106_77 * 10_000.0f32).round() as i16, "left takes L");
        assert_eq!(out[1][0], 0, "the LFE is never heard");
        assert_eq!((out[0][1], out[1][1]), (5000, 5000), "the centre is half in each");
    }
}
