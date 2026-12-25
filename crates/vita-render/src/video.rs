//! Phase 5 C11f (F1): a full-screen RGBA picture for the movie player. One texture the decoder's frames are copied into
//! and one textured quad, drawn with the UI program (vertex colour times the texture). The texture is made once, at the
//! first upload's size; later uploads of that size replace its pixels in place.
use core::ffi::c_void;

use crate::vgl::*;

const FLOATS: usize = 8;

pub struct VideoScreen {
    program: GLuint,
    texture: GLuint,
    vbo: GLuint,
    size: Option<(usize, usize)>,
}

impl VideoScreen {
    /// Call after [`crate::init`].
    pub fn new() -> Self {
        unsafe {
            let program = crate::gl::Program::new(
                "ui",
                crate::ui::VERT_SRC,
                crate::ui::FRAG_SRC,
                &[c"aPosition", c"aTexcoord", c"aColor"],
            );
            glUseProgram(program.id);
            glUniform2f(program.uniform(c"screen"), crate::math::WIDTH as f32, crate::math::HEIGHT as f32);
            glUniform1i(program.uniform(c"atlas"), 0);
            let (mut texture, mut vbo) = (0, 0);
            glGenTextures(1, &mut texture);
            glGenBuffers(1, &mut vbo);
            Self { program: program.id, texture, vbo, size: None }
        }
    }

    /// Makes the texture a 16 x 16 placeholder and returns its `SceGxmTexture`: the caller points it at the decoder's own
    /// frame memory (`sceGxmMapMemory` the block, then `sceGxmTextureInitLinear` on this pointer), so a frame costs no
    /// copy. The upload path (22 ms for a 960 x 544 frame in the first spike) is for tests only.
    pub fn gxm_texture(&mut self) -> *mut c_void {
        unsafe {
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, self.texture);
            let blank = [0u8; 16 * 16 * 4];
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, 16, 16, 0, GL_RGBA, GL_UNSIGNED_BYTE, blank.as_ptr().cast());
            self.size = Some((16, 16));
            vglGetGxmTexture(GL_TEXTURE_2D)
        }
    }

    /// Replaces the picture with `rgba` (`width` x `height`, rows top first, `pitch` pixels per row).
    pub fn upload(&mut self, rgba: *const u8, width: usize, height: usize) {
        unsafe {
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, self.texture);
            if self.size != Some((width, height)) {
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
                self.size = Some((width, height));
            }
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, width as GLsizei, height as GLsizei, 0, GL_RGBA, GL_UNSIGNED_BYTE, rgba.cast());
        }
    }

    /// Draws the picture over the whole screen (no clear, no swap); the movies are 16:9.
    pub fn draw(&mut self) {
        let (w, h) = (crate::math::WIDTH as f32, crate::math::HEIGHT as f32);
        let corners = [[0.0, 0.0, 0.0, 0.0], [w, 0.0, 1.0, 0.0], [w, h, 1.0, 1.0], [0.0, h, 0.0, 1.0]];
        let mut verts = Vec::with_capacity(6 * FLOATS);
        for i in [0, 1, 2, 0, 2, 3] {
            let c = corners[i];
            verts.extend_from_slice(&[c[0], c[1], c[2], c[3], 1.0, 1.0, 1.0, 1.0]);
        }
        unsafe {
            glDisable(GL_DEPTH_TEST);
            glDisable(GL_CULL_FACE);
            glDisable(GL_BLEND);
            glUseProgram(self.program);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, self.texture);
            glBindBuffer(GL_ARRAY_BUFFER, self.vbo);
            glBufferData(GL_ARRAY_BUFFER, (verts.len() * size_of::<f32>()) as GLsizei, verts.as_ptr().cast(), GL_STREAM_DRAW);
            let stride = (FLOATS * size_of::<f32>()) as GLsizei;
            for index in 0..6 {
                glDisableVertexAttribArray(index);
            }
            for (index, (size, offset)) in [(2, 0), (2, 2), (4, 4)].into_iter().enumerate() {
                glEnableVertexAttribArray(index as GLuint);
                glVertexAttribPointer(index as GLuint, size, GL_FLOAT, GL_FALSE, stride, (offset * size_of::<f32>()) as *const c_void);
            }
            glDrawArrays(GL_TRIANGLES, 0, 6);
        }
    }
}

impl Drop for VideoScreen {
    fn drop(&mut self) {
        unsafe {
            glDeleteTextures(1, &self.texture);
            glDeleteBuffers(1, &self.vbo);
        }
    }
}
