//! The water surfaces (`vita_pack::water`) on the GPU: one small ripple texture made here, two scrolling layers. The
//! scrolling LED boards come with them.
use core::ffi::{CStr, c_void};

use glam::{Mat4, Vec3};
use vita_pack::texture::{Format, Texture};
use vita_pack::water::{Boards, Kind, STRIDE, Surfaces};

use crate::district::{FOG, RADIUS};
use crate::gl::Program;
use crate::scene::{attributes, buffer, cstr, frustum, upload_texture, visible};
use crate::vgl::*;

const VERT: &CStr = cstr(concat!(include_str!("../../../shaders/water.vert.cg"), "\0"));
const FRAG: &CStr = cstr(concat!(include_str!("../../../shaders/water.frag.cg"), "\0"));
const BOARD: &CStr = cstr(concat!(include_str!("../../../shaders/board.frag.cg"), "\0"));
/// The retail water's colour texture (32 x 32, one colour).
const DEEP: [f32; 3] = [0.0, 12.0 / 255.0, 24.0 / 255.0];

struct ChunkGpu {
    kind: Kind,
    vbo: GLuint,
    ibo: GLuint,
    count: GLsizei,
    min: Vec3,
    max: Vec3,
}

/// The LED boards: the water's vertex program with their own texture.
struct BoardGpu {
    program: Program,
    viewproj: GLint,
    eye: GLint,
    fog: GLint,
    scroll: GLint,
    scale: GLint,
    horizon: GLint,
    texture: GLuint,
    speed: [f32; 2],
    brightness: f32,
}

impl BoardGpu {
    fn new(b: &Boards) -> Self {
        let program = Program::new("board", VERT, BOARD, &[c"aPosition", c"aUv"]);
        let texture = upload_texture(&b.texture);
        unsafe {
            glUseProgram(program.id);
            glUniform1i(program.uniform(c"albedo"), 0);
            glUniform4f(program.uniform(c"scales"), 1.0, 1.0, 1.0, 1.0);
        }
        Self {
            viewproj: program.uniform(c"viewproj"),
            eye: program.uniform(c"eye"),
            fog: program.uniform(c"fog"),
            scroll: program.uniform(c"scroll"),
            scale: program.uniform(c"scale"),
            horizon: program.uniform(c"horizon"),
            program,
            texture,
            speed: b.speed,
            brightness: b.brightness,
        }
    }
}

pub(crate) struct WaterGpu {
    program: Program,
    viewproj: GLint,
    eye: GLint,
    fog: GLint,
    scales: GLint,
    scroll: GLint,
    opacity: GLint,
    horizon: GLint,
    ripple: GLuint,
    chunks: Vec<ChunkGpu>,
    boards: Option<BoardGpu>,
    started: std::time::Instant,
}

impl WaterGpu {
    pub fn new(surfaces: &Surfaces) -> Self {
        let program = Program::new("water", VERT, FRAG, &[c"aPosition", c"aUv"]);
        let ripple = upload_texture(&Texture { width: 64, height: 64, format: Format::Rgba8, mips: crate::ripple::mips() });
        unsafe {
            glUseProgram(program.id);
            glUniform1i(program.uniform(c"ripple"), 0);
            glUniform3f(program.uniform(c"deep"), DEEP[0], DEEP[1], DEEP[2]);
        }
        let boards = surfaces.boards.as_ref().map(BoardGpu::new);
        let chunks = surfaces
            .chunks
            .iter()
            .map(|c| {
                let (min, max) = c.bounds();
                let vertices: Vec<u8> = c.vertices.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
                let indices: Vec<u8> = c.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                let (vbo, ibo) = unsafe { (buffer(GL_ARRAY_BUFFER, &vertices), buffer(GL_ELEMENT_ARRAY_BUFFER, &indices)) };
                ChunkGpu { kind: c.kind, vbo, ibo, count: c.indices.len() as GLsizei, min: min.into(), max: max.into() }
            })
            .collect();
        unsafe { glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0) };
        Self {
            viewproj: program.uniform(c"viewproj"),
            eye: program.uniform(c"eye"),
            fog: program.uniform(c"fog"),
            scales: program.uniform(c"scales"),
            scroll: program.uniform(c"scroll"),
            opacity: program.uniform(c"opacity"),
            horizon: program.uniform(c"horizon"),
            program,
            ripple,
            chunks,
            boards,
            started: std::time::Instant::now(),
        }
    }

    /// The programs the colour grade goes to.
    pub fn programs(&self) -> impl Iterator<Item = &Program> {
        std::iter::once(&self.program).chain(self.boards.as_ref().map(|b| &b.program))
    }

    /// The LED boards, opaque. `exposure` is the world's. Returns the draws submitted.
    pub fn draw_boards(&self, view_proj: &Mat4, eye: Vec3, horizon: [f32; 3], exposure: f32) -> u32 {
        let Some(b) = &self.boards else { return 0 };
        let planes = frustum(view_proj);
        let mut drawn = 0;
        for c in self.chunks.iter().filter(|c| c.kind == Kind::Board && eye.distance(eye.clamp(c.min, c.max)) < RADIUS && visible(&planes, c.min, c.max)) {
            unsafe {
                if drawn == 0 {
                    glUseProgram(b.program.id);
                    glUniformMatrix4fv(b.viewproj, 1, GL_FALSE, view_proj.to_cols_array().as_ptr());
                    glUniform3f(b.eye, eye.x, eye.y, eye.z);
                    glUniform2f(b.fog, FOG[0], FOG[1]);
                    glUniform3f(b.horizon, horizon[0], horizon[1], horizon[2]);
                    glUniform1f(b.scale, b.brightness * exposure);
                    let t = self.started.elapsed().as_secs_f64();
                    let [u, v] = b.speed.map(|s| (t * f64::from(s)).fract() as f32);
                    glUniform4f(b.scroll, u, v, 0.0, 0.0);
                    glActiveTexture(GL_TEXTURE0);
                    glBindTexture(GL_TEXTURE_2D, b.texture);
                    glDisable(GL_CULL_FACE);
                }
                glBindBuffer(GL_ARRAY_BUFFER, c.vbo);
                glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, c.ibo);
                attributes(&[(3, GL_FLOAT, GL_FALSE, 0), (2, GL_FLOAT, GL_FALSE, 12)], STRIDE);
                glDrawElements(GL_TRIANGLES, c.count, GL_UNSIGNED_SHORT, core::ptr::null::<c_void>());
            }
            drawn += 1;
        }
        if drawn > 0 {
            unsafe { glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0) };
        }
        drawn
    }

    /// Blended over the opaque world, without depth write. Returns the draws submitted.
    pub fn draw(&self, view_proj: &Mat4, eye: Vec3, horizon: [f32; 3]) -> u32 {
        let planes = frustum(view_proj);
        let near = |c: &&ChunkGpu| c.kind != Kind::Board && eye.distance(eye.clamp(c.min, c.max)) < RADIUS && visible(&planes, c.min, c.max);
        let mut drawn = 0;
        let mut last = None;
        for c in self.chunks.iter().filter(near) {
            unsafe {
                if drawn == 0 {
                    glUseProgram(self.program.id);
                    glUniformMatrix4fv(self.viewproj, 1, GL_FALSE, view_proj.to_cols_array().as_ptr());
                    glUniform3f(self.eye, eye.x, eye.y, eye.z);
                    glUniform2f(self.fog, FOG[0], FOG[1]);
                    glUniform3f(self.horizon, horizon[0], horizon[1], horizon[2]);
                    glActiveTexture(GL_TEXTURE0);
                    glBindTexture(GL_TEXTURE_2D, self.ripple);
                    glDisable(GL_CULL_FACE);
                    glDepthMask(GL_FALSE);
                    glEnable(GL_BLEND);
                    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
                }
                if last != Some(c.kind) {
                    last = Some(c.kind);
                    // Retail's scales and speeds for the falls (0.2 x 0.7 and 0.3 x 0.8, down at 0.2 and 0.1 a second)
                    // and still water's slow drift (0.01 a second).
                    let ([a, b, c_, d], v, opacity) = match c.kind {
                        Kind::Flowing => ([0.2, 0.7, 0.3, 0.8], [0.0, -0.2, 0.0, -0.1], 0.5),
                        Kind::Still => ([2.0, 2.0, 3.3, 3.3], [0.02, 0.02, -0.026, 0.014], 0.5),
                        Kind::Sea => ([1.0, 1.0, 1.9, 1.9], [0.01, 0.01, -0.013, 0.007], 1.0),
                        Kind::Board => continue,
                    };
                    glUniform4f(self.scales, a, b, c_, d);
                    // Wrapped to whole textures, so the offsets stay small in a long session.
                    let t = self.started.elapsed().as_secs_f64();
                    let [x, y, z, w] = v.map(|v: f64| (t * v).fract() as f32);
                    glUniform4f(self.scroll, x, y, z, w);
                    glUniform1f(self.opacity, opacity);
                }
                glBindBuffer(GL_ARRAY_BUFFER, c.vbo);
                glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, c.ibo);
                attributes(&[(3, GL_FLOAT, GL_FALSE, 0), (2, GL_FLOAT, GL_FALSE, 12)], STRIDE);
                glDrawElements(GL_TRIANGLES, c.count, GL_UNSIGNED_SHORT, core::ptr::null::<c_void>());
            }
            drawn += 1;
        }
        if drawn > 0 {
            unsafe {
                glDisable(GL_BLEND);
                glDepthMask(GL_TRUE);
                glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
            }
        }
        drawn
    }

    pub fn free(self) {
        unsafe {
            for c in &self.chunks {
                glDeleteBuffers(1, &c.vbo);
                glDeleteBuffers(1, &c.ibo);
            }
            glDeleteTextures(1, &self.ripple);
            if let Some(b) = &self.boards {
                glDeleteTextures(1, &b.texture);
            }
        }
    }
}
