use std::collections::VecDeque;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use skate_data::movie_pack::{self as pack, Header, Record};
use vitasdk_sys::*;

const MIB: usize = 1024 * 1024;
/// Decoded access units kept ahead, and seconds of PCM kept ahead.
const VIDEO_AHEAD: usize = 24;
const PCM_AHEAD_FRAMES: usize = 48_000 * 2;
/// Audio frames per output buffer.
const GRAIN: usize = 1024;
/// The bytes read from the card at a time.
const READ: usize = 256 * 1024;

/// What the player measured (the spike's numbers, for the log).
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub shown: u32,
    pub dropped: u32,
    pub failed: u32,
    pub decode_sum_ms: f64,
    pub decode_worst_ms: f64,
    pub decoded: u32,
    /// Frames the clock wanted that the reader had not delivered yet.
    pub starved: u32,
}

struct Feed {
    video: Mutex<VecDeque<Vec<u8>>>,
    /// Interleaved stereo PCM16.
    pcm: Mutex<VecDeque<i16>>,
    eof: AtomicBool,
    stop: AtomicBool,
    /// Audio frames played.
    played: AtomicU64,
    audio_done: AtomicBool,
    /// The port's volume, 0 to `SCE_AUDIO_VOLUME_0DB` (the movie row's volume).
    volume: std::sync::atomic::AtomicU32,
}

struct Block {
    uid: SceUID,
    base: *mut u8,
    size: usize,
}

fn block(name: &std::ffi::CStr, bytes: usize) -> Result<Block, String> {
    let size = bytes.div_ceil(MIB) * MIB;
    unsafe {
        let uid = sceKernelAllocMemBlock(name.as_ptr(), SCE_KERNEL_MEMBLOCK_TYPE_USER_MAIN_PHYCONT_NC_RW, size as SceSize, core::ptr::null_mut());
        if uid < 0 {
            return Err(format!("{name:?}: {size} bytes of physically contiguous memory: {uid:#x}"));
        }
        let mut base = core::ptr::null_mut();
        let r = sceKernelGetMemBlockBase(uid, &mut base);
        if r < 0 {
            sceKernelFreeMemBlock(uid);
            return Err(format!("{name:?}: base {r:#x}"));
        }
        Ok(Block { uid, base: base.cast(), size })
    }
}

pub struct Player {
    header: Header,
    feed: Arc<Feed>,
    threads: Vec<std::thread::JoinHandle<()>>,
    ctrl: SceAvcdecCtrl,
    frames_mem: Block,
    es: Block,
    out: [Block; 2],
    texture: *mut core::ffi::c_void,
    started: Instant,
    next: usize,
    which: usize,
    last_decoded: Option<usize>,
    done_at: Option<Instant>,
    audio_done_at: Option<Instant>,
    pub stats: Stats,
}

impl Player {
    /// Opens `path` and starts the decoder, the reader and the sound. `texture` is the `SceGxmTexture` of
    /// `vita_render::video::VideoScreen::gxm_texture`.
    pub fn open(path: &str, texture: *mut core::ffi::c_void) -> Result<Self, String> {
        Self::open_with_volume(path, texture, 1.0)
    }

    /// [`Self::open`] at a volume (the `fe_movie` row's, 0 to 1: Coach Frank's intro plays at 0.6).
    pub fn open_with_volume(path: &str, texture: *mut core::ffi::c_void, volume: f32) -> Result<Self, String> {
        let mut file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let mut head = [0u8; pack::HEADER_BYTES];
        file.read_exact(&mut head).map_err(|e| format!("{path}: {e}"))?;
        let header = Header::decode(&head).map_err(|e| format!("{path}: {e}"))?;
        let (w, h, refs) = (header.width, header.height, header.refs.max(1));
        let init = SceVideodecQueryInitInfoHwAvcdec { size: size_of::<SceVideodecQueryInitInfoHwAvcdec>() as u32, horizontal: w, vertical: h, numOfRefFrames: refs, numOfStreams: 1 };
        let r = unsafe { sceVideodecInitLibrary(SCE_VIDEODEC_TYPE_HW_AVCDEC, &init) };
        if r < 0 {
            return Err(format!("sceVideodecInitLibrary {r:#x}"));
        }
        let fail = |e: String| {
            unsafe { sceVideodecTermLibrary(SCE_VIDEODEC_TYPE_HW_AVCDEC) };
            e
        };
        let query = SceAvcdecQueryDecoderInfo { horizontal: w, vertical: h, numOfRefFrames: refs };
        let mut info = SceAvcdecDecoderInfo { frameMemSize: 0 };
        let r = unsafe { sceAvcdecQueryDecoderMemSize(SCE_VIDEODEC_TYPE_HW_AVCDEC, &query, &mut info) };
        if r < 0 {
            return Err(fail(format!("sceAvcdecQueryDecoderMemSize {r:#x}")));
        }
        let frames_mem = block(c"movie_frames", info.frameMemSize as usize).map_err(&fail)?;
        let es = block(c"movie_es", 512 * 1024).map_err(|e| {
            unsafe { sceKernelFreeMemBlock(frames_mem.uid) };
            fail(e)
        })?;
        let out_bytes = (w * h * 4) as usize;
        let out0 = block(c"movie_out0", out_bytes);
        let out1 = block(c"movie_out1", out_bytes);
        let (out0, out1) = match (out0, out1) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                let e = a.as_ref().err().or(b.as_ref().err()).cloned().unwrap_or_default();
                for blk in [Some(&frames_mem), Some(&es), a.as_ref().ok(), b.as_ref().ok()].into_iter().flatten() {
                    unsafe { sceKernelFreeMemBlock(blk.uid) };
                }
                return Err(fail(e));
            }
        };
        let out = [out0, out1];
        for b in &out {
            let r = unsafe { sceGxmMapMemory(b.base.cast(), b.size as SceSize, SCE_GXM_MEMORY_ATTRIB_READ) };
            if r < 0 {
                println!("MOVIE sceGxmMapMemory {r:#x}");
            }
        }
        let mut ctrl = SceAvcdecCtrl { handle: 0, frameBuf: SceAvcdecBuf { pBuf: frames_mem.base.cast(), size: frames_mem.size as u32 } };
        let r = unsafe { sceAvcdecCreateDecoder(SCE_VIDEODEC_TYPE_HW_AVCDEC, &mut ctrl, &query) };
        let mut player = Self {
            header,
            feed: Arc::new(Feed {
                video: Mutex::new(VecDeque::new()),
                pcm: Mutex::new(VecDeque::new()),
                eof: AtomicBool::new(false),
                stop: AtomicBool::new(false),
                played: AtomicU64::new(0),
                audio_done: AtomicBool::new(false),
                volume: std::sync::atomic::AtomicU32::new((volume.clamp(0.0, 1.0) * SCE_AUDIO_VOLUME_0DB as f32) as u32),
            }),
            threads: Vec::new(),
            ctrl,
            frames_mem,
            es,
            out,
            texture,
            started: Instant::now(),
            next: 0,
            which: 0,
            last_decoded: None,
            done_at: None,
            audio_done_at: None,
            stats: Stats::default(),
        };
        if r < 0 {
            // Drop frees everything (the decoder was never created: delete tolerates that).
            return Err(format!("sceAvcdecCreateDecoder {r:#x}"));
        }
        let feed = player.feed.clone();
        player.threads.push(std::thread::Builder::new().name("movie-read".into()).spawn(move || read_loop(file, &feed)).map_err(|e| e.to_string())?);
        // A silent movie (the camera previews) opens no audio port: the game's own sound is not disturbed.
        if player.header.audio_blocks > 0 {
            let feed = player.feed.clone();
            player.threads.push(std::thread::Builder::new().name("movie-audio".into()).stack_size(256 * 1024).spawn(move || audio_loop(&feed)).map_err(|e| e.to_string())?);
        }
        player.started = Instant::now();
        Ok(player)
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Seconds of the movie played: the audio's clock once it runs (it waits at 0 until the first buffer is ready), the
    /// wall clock for a movie without sound or when the port failed, and the audio's end plus the wall time since once
    /// the sound is over.
    pub fn seconds(&mut self) -> f64 {
        let played = self.feed.played.load(Ordering::Relaxed);
        let rate = f64::from(self.header.audio_rate.max(1));
        let done = self.feed.audio_done.load(Ordering::Relaxed);
        if self.header.audio_blocks == 0 || (done && played == 0) {
            return self.started.elapsed().as_secs_f64();
        }
        if played == 0 {
            return 0.0;
        }
        // The two buffers the port holds are queued, not heard yet.
        let heard = (played as f64 - 2.0 * GRAIN as f64).max(0.0) / rate;
        if done {
            let at = *self.audio_done_at.get_or_insert_with(Instant::now);
            return played as f64 / rate + at.elapsed().as_secs_f64();
        }
        heard
    }

    /// Decodes every frame due (the P frames need them all); true when a new picture is ready to draw (the GPU texture
    /// points at it).
    pub fn update(&mut self) -> bool {
        let due = crate::due_frame(self.seconds(), self.header.fps()).min(self.header.frames as usize - 1);
        let mut shown = false;
        while self.next <= due && self.next < self.header.frames as usize {
            let Some(au) = self.feed.video.lock().unwrap().pop_front() else {
                if !self.feed.eof.load(Ordering::Relaxed) {
                    self.stats.starved += 1;
                }
                break;
            };
            let late = self.next < due;
            self.decode(&au);
            if late {
                self.stats.dropped += 1;
            }
            self.next += 1;
            shown = true;
        }
        if shown && self.last_decoded == Some(self.next - 1) {
            let b = &self.out[self.which];
            unsafe { sceGxmTextureInitLinear(self.texture.cast(), b.base.cast(), SCE_GXM_TEXTURE_FORMAT_U8U8U8U8_ABGR, self.header.width, self.header.height, 0) };
            self.which ^= 1;
            self.stats.shown += 1;
            return true;
        }
        false
    }

    fn decode(&mut self, au_bytes: &[u8]) {
        let (w, h) = (self.header.width, self.header.height);
        let t = Instant::now();
        unsafe { core::ptr::copy_nonoverlapping(au_bytes.as_ptr(), self.es.base, au_bytes.len().min(self.es.size)) };
        let au = SceAvcdecAu {
            pts: SceVideodecTimeStamp { upper: 0xffff_ffff, lower: 0xffff_ffff },
            dts: SceVideodecTimeStamp { upper: 0xffff_ffff, lower: 0xffff_ffff },
            es: SceAvcdecBuf { pBuf: self.es.base.cast(), size: au_bytes.len() as u32 },
        };
        let mut picture: SceAvcdecPicture = unsafe { core::mem::zeroed() };
        picture.size = size_of::<SceAvcdecPicture>() as u32;
        picture.frame.pixelType = SCE_AVCDEC_PIXELFORMAT_RGBA8888 as u32;
        picture.frame.framePitch = w;
        picture.frame.frameWidth = w;
        picture.frame.frameHeight = h;
        picture.frame.pPicture[0] = self.out[self.which].base.cast();
        unsafe { picture.frame.opt.rgba.alpha = 255 };
        let mut list = [&mut picture as *mut SceAvcdecPicture];
        let mut array = SceAvcdecArrayPicture { numOfOutput: 0, numOfElm: 1, pPicture: list.as_mut_ptr() };
        let r = unsafe { sceAvcdecDecode(&self.ctrl, &au, &mut array) };
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        self.stats.decoded += 1;
        self.stats.decode_sum_ms += ms;
        self.stats.decode_worst_ms = self.stats.decode_worst_ms.max(ms);
        if r < 0 {
            self.stats.failed += 1;
            if self.stats.failed <= 3 {
                println!("MOVIE decode frame {}: {r:#x}", self.next);
            }
        } else if array.numOfOutput > 0 {
            self.last_decoded = Some(self.next);
        }
    }

    /// Every frame decoded and the sound over (or a second past the end): the movie is done.
    pub fn finished(&mut self) -> bool {
        if self.next < self.header.frames as usize {
            return false;
        }
        if self.header.audio_blocks == 0 {
            return true;
        }
        let at = *self.done_at.get_or_insert_with(Instant::now);
        self.feed.audio_done.load(Ordering::Relaxed) || at.elapsed() > Duration::from_secs(1)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.feed.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        unsafe {
            sceAvcdecDeleteDecoder(&mut self.ctrl);
            sceVideodecTermLibrary(SCE_VIDEODEC_TYPE_HW_AVCDEC);
            for b in &self.out {
                sceGxmUnmapMemory(b.base.cast());
            }
            for b in [&self.frames_mem, &self.es, &self.out[0], &self.out[1]] {
                sceKernelFreeMemBlock(b.uid);
            }
        }
    }
}

/// The reader: the file from the card in chunks, parsed into access units and decoded PCM, a bounded way ahead.
fn read_loop(mut file: std::fs::File, feed: &Feed) {
    let mut buf: Vec<u8> = Vec::with_capacity(READ * 2);
    let mut chunk = vec![0u8; READ];
    let mut pos = 0usize;
    loop {
        if feed.stop.load(Ordering::Relaxed) {
            return;
        }
        // Parse what is buffered.
        loop {
            match pack::next_record(&buf[pos..]) {
                Ok(Some((record, n))) => {
                    // Throttle before queueing more than is wanted.
                    while !feed.stop.load(Ordering::Relaxed)
                        && (feed.video.lock().unwrap().len() >= VIDEO_AHEAD || feed.pcm.lock().unwrap().len() >= PCM_AHEAD_FRAMES * 2)
                    {
                        std::thread::sleep(Duration::from_millis(4));
                    }
                    match record {
                        Record::Video(au) => feed.video.lock().unwrap().push_back(au.to_vec()),
                        Record::Audio(l, r) => {
                            let (mut a, mut b) = ([0i16; pack::BLOCK_FRAMES], [0i16; pack::BLOCK_FRAMES]);
                            let mut pcm = feed.pcm.lock().unwrap();
                            for (lb, rb) in l.chunks_exact(pack::BLOCK_BYTES).zip(r.chunks_exact(pack::BLOCK_BYTES)) {
                                skate_audio::adpcm::decode_block_pcm16(lb, &mut a);
                                skate_audio::adpcm::decode_block_pcm16(rb, &mut b);
                                for k in 0..pack::BLOCK_FRAMES {
                                    pcm.push_back(a[k]);
                                    pcm.push_back(b[k]);
                                }
                            }
                        }
                    }
                    pos += n;
                }
                Ok(None) => break,
                Err(e) => {
                    println!("MOVIE reader: {e}");
                    feed.eof.store(true, Ordering::Relaxed);
                    return;
                }
            }
        }
        buf.drain(..pos);
        pos = 0;
        match file.read(&mut chunk) {
            Ok(0) => {
                feed.eof.store(true, Ordering::Relaxed);
                return;
            }
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) => {
                println!("MOVIE reader: {e}");
                feed.eof.store(true, Ordering::Relaxed);
                return;
            }
        }
    }
}

/// The sound: a BGM port at 48 kHz stereo. While less than a buffer is ready it plays silence and does not count (the
/// clock waits for the sound, as retail's does).
fn audio_loop(feed: &Feed) {
    let port = unsafe { sceAudioOutOpenPort(SCE_AUDIO_OUT_PORT_TYPE_BGM, GRAIN as i32, 48_000, SCE_AUDIO_OUT_MODE_STEREO) };
    if port < 0 {
        println!("MOVIE sceAudioOutOpenPort {port:#x}: no sound");
        feed.audio_done.store(true, Ordering::Relaxed);
        return;
    }
    let mut volume = [feed.volume.load(Ordering::Relaxed) as i32; 2];
    unsafe { sceAudioOutSetVolume(port, SCE_AUDIO_VOLUME_FLAG_L_CH | SCE_AUDIO_VOLUME_FLAG_R_CH, volume.as_mut_ptr()) };
    let mut buf = [0i16; GRAIN * 2];
    while !feed.stop.load(Ordering::Relaxed) {
        let got = {
            let mut pcm = feed.pcm.lock().unwrap();
            let have = pcm.len() / 2;
            let eof = feed.eof.load(Ordering::Relaxed);
            if have >= GRAIN || (eof && have > 0) {
                let n = have.min(GRAIN);
                for (i, s) in pcm.drain(..n * 2).enumerate() {
                    buf[i] = s;
                }
                buf[n * 2..].fill(0);
                n
            } else {
                buf.fill(0);
                if eof && have == 0 {
                    feed.audio_done.store(true, Ordering::Relaxed);
                }
                0
            }
        };
        if got > 0 {
            feed.played.fetch_add(got as u64, Ordering::Relaxed);
        }
        unsafe { sceAudioOutOutput(port, buf.as_ptr().cast()) };
    }
    unsafe { sceAudioOutReleasePort(port) };
}
