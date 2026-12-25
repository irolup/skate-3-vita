//! The retail HUD and menus: draws the batches of the original APT movies
//! (`skate_ui::fe::apt_scene::draw`): triangles with texture coordinates in the movie's
//! 1280 × 720 stage space, each batch with a multiply/add colour transform. The stage is
//! scaled to the 960 × 544 screen (0.75, centred vertically). Plain alpha blending onto
//! the frame equals the reference's offscreen target plus premultiplied composite
//! ("over" is associative); only the blend space differs (the Vita's framebuffer is not
//! sRGB, so soft glow edges are blended in gamma space).
use core::ffi::{CStr, c_void};
use std::collections::BTreeMap;

/// One batch of [`Apt::draw`]: a draw of the APT runtime (`skate_ui::fe`: the HUD, the meters, the front end).
pub trait Batch {
    /// The uploaded texture's key.
    fn texture(&self) -> &str;
    /// (position, uv) per vertex, in stage space.
    fn vertices(&self) -> impl Iterator<Item = ([f32; 2], [f32; 2])>;
    fn vertex_count(&self) -> usize;
    fn multiply(&self) -> [f32; 4];
    fn add(&self) -> [f32; 4];
}

impl Batch for skate_ui::fe::apt_scene::Draw {
    /// A solid fill has no texture key: the white texture (upstream's `white` image).
    fn texture(&self) -> &str {
        if self.texture.is_empty() { "white" } else { &self.texture }
    }
    fn vertices(&self) -> impl Iterator<Item = ([f32; 2], [f32; 2])> {
        self.vertices.iter().map(|v| (v.position, v.uv))
    }
    fn vertex_count(&self) -> usize {
        self.vertices.len()
    }
    fn multiply(&self) -> [f32; 4] {
        self.multiply
    }
    fn add(&self) -> [f32; 4] {
        self.add
    }
}

use crate::math::{HEIGHT, WIDTH};
use crate::vgl::*;

const VERT_SRC: &CStr = cstr(concat!(include_str!("../../../shaders/apt.vert.cg"), "\0"));
const FRAG_SRC: &CStr = cstr(concat!(include_str!("../../../shaders/apt.frag.cg"), "\0"));

const fn cstr(s: &str) -> &CStr {
    match CStr::from_bytes_with_nul(s.as_bytes()) {
        Ok(c) => c,
        Err(_) => panic!("shader source must not contain NUL"),
    }
}

/// The movie's stage.
const STAGE: (f32, f32) = (1280.0, 720.0);
/// x, y, u, v, multiply (4), add (4)
const FLOATS: usize = 12;

pub struct Apt {
    program: crate::gl::Program,
    vbo: GLuint,
    textures: BTreeMap<String, GLuint>,
    verts: Vec<f32>,
    /// Diagnostics since the last [`Self::take_stats`]: calls, batches, vertices, and microseconds building, uploading and drawing.
    stats: [u64; 6],
}

impl Apt {
    /// Call after [`crate::init`].
    pub fn new() -> Self {
        let program = crate::gl::Program::new("apt", VERT_SRC, FRAG_SRC, &[c"aPosition", c"aTexcoord", c"aMultiply", c"aAdd"]);
        unsafe {
            glUseProgram(program.id);
            let scale = WIDTH as f32 / STAGE.0;
            glUniform3f(program.uniform(c"stage"), scale, 0.0, (HEIGHT as f32 - STAGE.1 * scale) / 2.0);
            glUniform2f(program.uniform(c"screen"), WIDTH as f32, HEIGHT as f32);
            glUniform1i(program.uniform(c"atlas"), 0);
            let mut vbo = 0;
            glGenBuffers(1, &mut vbo);
            let mut apt = Self { program, vbo, textures: BTreeMap::new(), verts: Vec::with_capacity(16 * 1024), stats: [0; 6] };
            // Untextured fills of the movies (an empty texture key).
            apt.add_texture("white", 1, 1, &[255; 4]);
            apt
        }
    }

    /// Uploads a straight-alpha RGBA8 texture under the movie's key (its file name).
    pub fn add_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) {
        assert_eq!(rgba.len(), width as usize * height as usize * 4);
        unsafe {
            let mut id = 0;
            glGenTextures(1, &mut id);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, id);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, width as GLsizei, height as GLsizei, 0, GL_RGBA, GL_UNSIGNED_BYTE, rgba.as_ptr().cast());
            if let Some(old) = self.textures.insert(key.to_owned(), id) {
                glDeleteTextures(1, &old);
            }
        }
    }

    /// New pixels for the texture under `key` (same size), in its own memory: nothing is allocated when no frame of the
    /// last few drew it. False: no such texture.
    pub fn refill_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> bool {
        assert_eq!(rgba.len(), width as usize * height as usize * 4);
        let Some(&id) = self.textures.get(key) else { return false };
        unsafe {
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, id);
            glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, width as GLsizei, height as GLsizei, GL_RGBA, GL_UNSIGNED_BYTE, rgba.as_ptr().cast());
        }
        true
    }

    /// Makes a placeholder texture under `key` and returns its `SceGxmTexture`, which the movie player points at the
    /// hardware decoder's frame memory (no copy): draws that name `key` then show the live picture (Phase 5 C11f).
    #[cfg(target_os = "vita")]
    pub fn add_video_texture(&mut self, key: &str) -> *mut core::ffi::c_void {
        unsafe {
            let mut id = 0;
            glGenTextures(1, &mut id);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, id);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            let blank = [0u8; 16 * 16 * 4];
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, 16, 16, 0, GL_RGBA, GL_UNSIGNED_BYTE, blank.as_ptr().cast());
            let gxm = vglGetGxmTexture(GL_TEXTURE_2D);
            if let Some(old) = self.textures.insert(key.to_owned(), id) {
                glDeleteTextures(1, &old);
            }
            gxm
        }
    }

    /// Draws a picture into the texture under `key` (replacing it): `draw` renders with the target bound and its
    /// viewport set. GL's rows: the first one drawn is the bottom, so `draw` mirrors vertically.
    #[cfg(target_os = "vita")]
    pub fn render_texture(&mut self, key: &str, width: u32, height: u32, draw: impl FnOnce()) {
        let (w, h) = (width as GLsizei, height as GLsizei);
        unsafe {
            let (mut id, mut target, mut depth) = (0, 0, 0);
            glGenTextures(1, &mut id);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, id);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, std::ptr::null());
            glGenFramebuffers(1, &mut target);
            glBindFramebuffer(GL_FRAMEBUFFER, target);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, id, 0);
            glGenRenderbuffers(1, &mut depth);
            glBindRenderbuffer(GL_RENDERBUFFER, depth);
            glRenderbufferStorage(GL_RENDERBUFFER, GL_DEPTH_COMPONENT16, w, h);
            glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_RENDERBUFFER, depth);
            glViewport(0, 0, w, h);
            draw();
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glViewport(0, 0, WIDTH as GLsizei, HEIGHT as GLsizei);
            // The target's objects go once the GPU is done with them.
            glFinish();
            glDeleteFramebuffers(1, &target);
            glDeleteRenderbuffers(1, &depth);
            if let Some(old) = self.textures.insert(key.to_owned(), id) {
                glDeleteTextures(1, &old);
            }
        }
    }

    /// Takes the texture under `key` down (a video texture whose movie ended).
    pub fn remove_texture_key(&mut self, key: &str) {
        if let Some(id) = self.textures.remove(key) {
            unsafe { glDeleteTextures(1, &id) };
        }
    }

    /// Uploads a DXT1 or DXT5 texture as stored (each level through `glCompressedTexImage2D`) under the movie's key,
    /// clamped like [`Apt::add_texture`]: Slappy's thumbnails stay compressed on the GPU.
    pub fn add_compressed_texture(&mut self, key: &str, t: &vita_pack::texture::Texture) {
        use vita_pack::texture::Format;
        let format = match t.format {
            Format::Dxt1 => GL_COMPRESSED_RGBA_S3TC_DXT1_EXT,
            Format::Dxt5 => GL_COMPRESSED_RGBA_S3TC_DXT5_EXT,
            Format::Rgba8 => {
                if let Some(level) = t.mips.first() {
                    self.add_texture(key, u32::from(t.width), u32::from(t.height), level);
                }
                return;
            }
        };
        unsafe {
            let mut id = 0;
            glGenTextures(1, &mut id);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, id);
            let mipmapped = t.mips.len() > 1;
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, if mipmapped { GL_LINEAR_MIPMAP_LINEAR } else { GL_LINEAR });
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            let (mut w, mut h) = (GLsizei::from(t.width), GLsizei::from(t.height));
            for (level, data) in t.mips.iter().enumerate() {
                glCompressedTexImage2D(GL_TEXTURE_2D, level as GLint, format, w, h, 0, data.len() as GLsizei, data.as_ptr().cast());
                w = (w / 2).max(1);
                h = (h / 2).max(1);
            }
            if let Some(old) = self.textures.insert(key.to_owned(), id) {
                glDeleteTextures(1, &old);
            }
        }
    }

    /// Frees an uploaded texture.
    pub fn remove_texture(&mut self, key: &str) {
        if let Some(id) = self.textures.remove(key) {
            unsafe { glDeleteTextures(1, &id) };
        }
    }

    /// Draws an uploaded `WIDTH` x `HEIGHT` texture over the whole screen (a frame read back with
    /// [`crate::read_rgba`]: bottom row first).
    pub fn draw_screen(&mut self, key: &str) {
        // The stage maps to the screen at `scale` with a vertical offset (see `new`): the screen's edges in stage space.
        let scale = WIDTH as f32 / STAGE.0;
        let offset = (HEIGHT as f32 - STAGE.1 * scale) / 2.0;
        let (x0, x1) = (0.0, WIDTH as f32 / scale);
        let (y0, y1) = (-offset / scale, (HEIGHT as f32 - offset) / scale);
        let v = |x: f32, y: f32, u: f32, w: f32| skate_ui::fe::apt_scene::Vertex { position: [x, y], uv: [u, w] };
        let quad = skate_ui::fe::apt_scene::Draw {
            texture: key.to_owned(),
            vertices: vec![v(x0, y0, 0.0, 1.0), v(x1, y0, 1.0, 1.0), v(x1, y1, 1.0, 0.0), v(x0, y0, 0.0, 1.0), v(x1, y1, 1.0, 0.0), v(x0, y1, 0.0, 0.0)],
            multiply: [1.0; 4],
            add: [0.0; 4],
            fill: skate_ui::fe::apt_scene::Fill::TextureClamped,
        };
        self.draw(std::slice::from_ref(&quad));
    }

    pub fn has_texture(&self, key: &str) -> bool {
        self.textures.contains_key(key)
    }

    /// Draws one frame of the movie over whatever is on screen (no clear, no swap).
    /// Batches whose texture was not uploaded are skipped.
    pub fn draw<D: Batch>(&mut self, draws: &[D]) {
        let t_build = std::time::Instant::now();
        self.verts.clear();
        // (texture, first vertex, vertex count). A draw with the same texture as the one before it (a leaderboard's glyph
        // quads, a row's shapes) joins its batch whatever its colour terms (they are vertex attributes): the vertices are
        // contiguous in draw order, so one call draws both (Phase 5 C9: vitaGL costs about 70 us a draw call; the race
        // leaderboard was 3.7 ms).
        let mut batches: Vec<(GLuint, GLint, GLsizei)> = Vec::with_capacity(draws.len());
        for d in draws {
            let Some(&texture) = self.textures.get(d.texture()) else { continue };
            let first = (self.verts.len() / FLOATS) as GLint;
            let (multiply, add) = (d.multiply(), d.add());
            for (position, uv) in d.vertices() {
                self.verts.extend_from_slice(&[position[0], position[1], uv[0], uv[1]]);
                self.verts.extend_from_slice(&multiply);
                self.verts.extend_from_slice(&add);
            }
            match batches.last_mut() {
                Some(last) if last.0 == texture => last.2 += d.vertex_count() as GLsizei,
                _ => batches.push((texture, first, d.vertex_count() as GLsizei)),
            }
        }
        if batches.is_empty() {
            return;
        }
        let build_us = t_build.elapsed().as_micros() as u64;
        let mut upload_us = 0;
        let t_draw = std::time::Instant::now();
        unsafe {
            glDisable(GL_DEPTH_TEST);
            glDisable(GL_CULL_FACE);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glUseProgram(self.program.id);
            glActiveTexture(GL_TEXTURE0);
            glBindBuffer(GL_ARRAY_BUFFER, self.vbo);
            let t_upload = std::time::Instant::now();
            glBufferData(GL_ARRAY_BUFFER, (self.verts.len() * size_of::<f32>()) as GLsizei, self.verts.as_ptr().cast(), GL_STREAM_DRAW);
            upload_us = t_upload.elapsed().as_micros() as u64;
            let stride = (FLOATS * size_of::<f32>()) as GLsizei;
            for index in 0..6 {
                glDisableVertexAttribArray(index);
            }
            // position and uv (2 floats each), then the multiply and add terms (4 each).
            for (index, (offset, size)) in [(0usize, 2), (2, 2), (4, 4), (8, 4)].into_iter().enumerate() {
                glEnableVertexAttribArray(index as GLuint);
                glVertexAttribPointer(index as GLuint, size, GL_FLOAT, GL_FALSE, stride, (offset * size_of::<f32>()) as *const c_void);
            }
            self.stats[1] += batches.len() as u64;
            for (texture, first, count) in batches {
                glBindTexture(GL_TEXTURE_2D, texture);
                glDrawArrays(GL_TRIANGLES, first, count);
            }
            glDisable(GL_BLEND);
        }
        let total_us = t_draw.elapsed().as_micros() as u64;
        self.stats[0] += 1;
        self.stats[2] += (self.verts.len() / FLOATS) as u64;
        self.stats[3] += build_us;
        self.stats[4] += upload_us;
        self.stats[5] += total_us.saturating_sub(upload_us);
    }

    /// (calls, batches, vertices, build ms, upload ms, draw-call ms) since the last call (diagnostics).
    pub fn take_stats(&mut self) -> (u64, u64, u64, f32, f32, f32) {
        let s = std::mem::take(&mut self.stats);
        (s[0], s[1], s[2], s[3] as f32 / 1000.0, s[4] as f32 / 1000.0, s[5] as f32 / 1000.0)
    }
}

const DISSOLVE_VERT: &CStr = cstr(concat!(include_str!("../../../shaders/dissolve.vert.cg"), "\0"));
const DISSOLVE_FRAG: &CStr = cstr(concat!(include_str!("../../../shaders/dissolve.frag.cg"), "\0"));

/// The session-marker return dissolve: a screen-wide noise pass whose
/// alpha is the hold progress. The noise texture is the reference's native generator
/// output (64 x 64 RGBA, repeating).
pub struct Dissolve {
    program: crate::gl::Program,
    vbo: GLuint,
    texture: GLuint,
    scroll: GLint,
    first: GLint,
    second: GLint,
    fade: GLint,
}

impl Dissolve {
    pub fn new(noise_rgba: &[u8]) -> Self {
        assert_eq!(noise_rgba.len(), 64 * 64 * 4);
        let program = crate::gl::Program::new("dissolve", DISSOLVE_VERT, DISSOLVE_FRAG, &[c"aPosition", c"aTexcoord"]);
        unsafe {
            glUseProgram(program.id);
            glUniform1i(program.uniform(c"noise"), 0);
            let mut texture = 0;
            glGenTextures(1, &mut texture);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, texture);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, 64, 64, 0, GL_RGBA, GL_UNSIGNED_BYTE, noise_rgba.as_ptr().cast());
            // x, y, u, v for a full-screen triangle pair.
            let quad: [f32; 24] = [
                -1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
                -1.0, -1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0, 0.0,
            ];
            let mut vbo = 0;
            glGenBuffers(1, &mut vbo);
            glBindBuffer(GL_ARRAY_BUFFER, vbo);
            glBufferData(GL_ARRAY_BUFFER, size_of_val(&quad) as GLsizei, quad.as_ptr().cast(), GL_STATIC_DRAW);
            let (scroll, first, second, fade) = (program.uniform(c"scroll"), program.uniform(c"firstWeights"), program.uniform(c"secondWeights"), program.uniform(c"fade"));
            Self { program, vbo, texture, scroll, first, second, fade }
        }
    }

    /// Draws the pass over the frame with the generator's current parameters.
    pub fn draw(&mut self, scroll: [f32; 4], first: [f32; 4], second: [f32; 4], progress: f32) {
        unsafe {
            glDisable(GL_DEPTH_TEST);
            glDisable(GL_CULL_FACE);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glUseProgram(self.program.id);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, self.texture);
            glUniform4f(self.scroll, scroll[0], scroll[1], scroll[2], scroll[3]);
            glUniform4f(self.first, first[0], first[1], first[2], first[3]);
            glUniform4f(self.second, second[0], second[1], second[2], second[3]);
            glUniform1f(self.fade, progress);
            glBindBuffer(GL_ARRAY_BUFFER, self.vbo);
            for index in 0..6 {
                glDisableVertexAttribArray(index);
            }
            let stride = (4 * size_of::<f32>()) as GLsizei;
            for (index, offset) in [0usize, 2].into_iter().enumerate() {
                glEnableVertexAttribArray(index as GLuint);
                glVertexAttribPointer(index as GLuint, 2, GL_FLOAT, GL_FALSE, stride, (offset * size_of::<f32>()) as *const c_void);
            }
            glDrawArrays(GL_TRIANGLES, 0, 6);
            glDisable(GL_BLEND);
        }
    }
}
