//! The photo picker's depth of field. What lies beyond the sharp range is drawn once more into a half-size image
//! (nothing nearer is in it, so nothing sharp bleeds into the blur), which is then laid over the frame at the blur's
//! depth. Its image exists only while a blur is on.
use core::ffi::CStr;

use glam::Mat4;

use crate::gl::Program;
use crate::math::{HEIGHT, WIDTH, ndc_depth};
use crate::scene::{attributes, buffer, cstr};
use crate::vgl::*;

const VERT: &CStr = cstr(concat!(include_str!("../../../shaders/blur.vert.cg"), "\0"));
const FRAG: &CStr = cstr(concat!(include_str!("../../../shaders/blur.frag.cg"), "\0"));
const SIZE: (GLsizei, GLsizei) = (WIDTH / 2, HEIGHT / 2);
/// Steps the blur comes in with over its falloff.
const LAYERS: u32 = 4;

/// Sharp up to `start` metres, fully blurred `falloff` further, by `strength` (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blur {
    pub start: f32,
    pub falloff: f32,
    pub strength: f32,
}

pub(crate) struct Focus {
    program: Program,
    depth: GLint,
    radius: GLint,
    alpha: GLint,
    vbo: GLuint,
    image: GLuint,
    target: GLuint,
    depth_buffer: GLuint,
}

impl Focus {
    pub fn new() -> Self {
        let program = Program::new("blur", VERT, FRAG, &[c"aPosition"]);
        let corners: [f32; 12] = [-1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0];
        let bytes: Vec<u8> = corners.iter().flat_map(|x| x.to_le_bytes()).collect();
        let (mut image, mut target, mut depth_buffer) = (0, 0, 0);
        unsafe {
            glUseProgram(program.id);
            glUniform1i(program.uniform(c"tex"), 0);
            glGenTextures(1, &mut image);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, image);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, SIZE.0, SIZE.1, 0, GL_RGBA, GL_UNSIGNED_BYTE, core::ptr::null());
            glGenFramebuffers(1, &mut target);
            glBindFramebuffer(GL_FRAMEBUFFER, target);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, image, 0);
            glGenRenderbuffers(1, &mut depth_buffer);
            glBindRenderbuffer(GL_RENDERBUFFER, depth_buffer);
            glRenderbufferStorage(GL_RENDERBUFFER, GL_DEPTH_COMPONENT16, SIZE.0, SIZE.1);
            glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_RENDERBUFFER, depth_buffer);
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
        }
        Self {
            depth: program.uniform(c"depth"),
            radius: program.uniform(c"radius"),
            alpha: program.uniform(c"alpha"),
            vbo: unsafe { buffer(GL_ARRAY_BUFFER, &bytes) },
            program,
            image,
            target,
            depth_buffer,
        }
    }

    /// Runs `draw` into the image.
    pub fn capture(&self, draw: impl FnOnce()) {
        unsafe {
            glBindFramebuffer(GL_FRAMEBUFFER, self.target);
            glViewport(0, 0, SIZE.0, SIZE.1);
            draw();
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glViewport(0, 0, WIDTH, HEIGHT);
        }
    }

    /// Lays the image over everything farther than the blur's start; the frame's depth is as `view_proj` drew it.
    pub fn apply(&self, view_proj: &Mat4, blur: Blur) {
        // A light blur is a small disc fully laid over, rather than a ghost of a large one.
        let cover = (blur.strength * 3.0).min(1.0);
        let radius = 0.75 + 4.0 * blur.strength;
        unsafe {
            glUseProgram(self.program.id);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, self.image);
            glUniform2f(self.radius, radius / SIZE.0 as f32, radius / SIZE.1 as f32);
            glDisable(GL_CULL_FACE);
            glDepthMask(GL_FALSE);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glBindBuffer(GL_ARRAY_BUFFER, self.vbo);
            attributes(&[(2, GL_FLOAT, GL_FALSE, 0)], 8);
            let total = |layers: u32| cover * layers as f32 / LAYERS as f32;
            for i in 0..LAYERS {
                let distance = blur.start + blur.falloff * (i as f32 + 0.5) / LAYERS as f32;
                glUniform1f(self.depth, ndc_depth(view_proj, distance));
                // What this layer adds over the earlier ones, so that i + 1 of them make `total(i + 1)`.
                glUniform1f(self.alpha, 1.0 - (1.0 - total(i + 1)) / (1.0 - total(i)));
                glDrawArrays(GL_TRIANGLES, 0, 6);
            }
            glDisable(GL_BLEND);
            glDepthMask(GL_TRUE);
        }
    }

    pub fn free(self) {
        unsafe {
            glFinish();
            glDeleteFramebuffers(1, &self.target);
            glDeleteRenderbuffers(1, &self.depth_buffer);
            glDeleteTextures(1, &self.image);
            glDeleteBuffers(1, &self.vbo);
        }
    }
}
