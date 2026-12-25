//! The skater's shadow on the GPU: the skater and board drawn from the sun into a small picture before the frame
//! ([`crate::cast`] has the geometry), and the world programs that read it, for the draws the shadow reaches only.
use core::ffi::{CStr, c_void};

use glam::{Mat4, Vec3};
use vita_pack::skater;

use crate::cast::{Cast, TEXELS};
use crate::gl::Program;
use crate::math::{HEIGHT, WIDTH};
use crate::scene::{MAX_JOINTS, ParkProgram, attributes, cstr};
use crate::vgl::*;

const VERT: &CStr = cstr(concat!(include_str!("../../../shaders/cast.vert.cg"), "\0"));
const FRAG: &CStr = cstr(concat!(include_str!("../../../shaders/cast.frag.cg"), "\0"));
const PARK_VERT: &CStr = cstr(concat!("#define SHADOW\n", include_str!("../../../shaders/park.vert.cg"), "\0"));
const PROP_VERT: &CStr = cstr(concat!("#define SHADOW\n", include_str!("../../../shaders/prop.vert.cg"), "\0"));
const PARK_FRAG: &CStr = cstr(concat!("#define SHADOW\n", include_str!("../../../shaders/park.frag.cg"), "\0"));
const PARK_MASK_FRAG: &CStr = cstr(concat!("#define SHADOW\n", include_str!("../../../shaders/park_mask.frag.cg"), "\0"));
/// The texture unit of the picture (0 the albedo, 1 the lightmap).
const UNIT: GLint = 2;

/// What of a skater mesh the picture needs.
pub(crate) struct Caster {
    /// The joints' centres in the bind pose ([`crate::cast::joint_centres`]).
    centres: Vec<(usize, Vec3)>,
    /// Index ranges (first, count).
    ranges: Vec<(u32, u32)>,
}

impl Caster {
    pub fn new(vertex_data: &[u8], ranges: Vec<(u32, u32)>) -> Self {
        let vertices = vertex_data.chunks_exact(skater::STRIDE).map(|v| {
            let f = |at: usize| f32::from_le_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]]);
            let four = |at: usize| [v[at], v[at + 1], v[at + 2], v[at + 3]];
            (Vec3::new(f(skater::POSITION), f(skater::POSITION + 4), f(skater::POSITION + 8)), four(skater::JOINTS), four(skater::WEIGHTS))
        });
        Self { centres: crate::cast::joint_centres(vertices), ranges: crate::cast::joined(ranges) }
    }
}

pub(crate) struct Shadow {
    program: Program,
    sun_view: GLint,
    bones: GLint,
    image: GLuint,
    target: GLuint,
    /// The world's programs with the shadow: `[opaque, masked]`, in world space and placed by a model matrix.
    pub park: [ParkProgram; 2],
    pub prop: [ParkProgram; 2],
    /// The posed centres (kept for its capacity).
    points: Vec<Vec3>,
}

impl Shadow {
    pub fn new() -> Self {
        let program = Program::new("cast", VERT, FRAG, &[c"aPosition", c"aJoints", c"aWeights"]);
        let (mut image, mut target) = (0, 0);
        unsafe {
            glGenTextures(1, &mut image);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, image);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA as GLint, TEXELS, TEXELS, 0, GL_RGBA, GL_UNSIGNED_BYTE, core::ptr::null());
            glGenFramebuffers(1, &mut target);
            glBindFramebuffer(GL_FRAMEBUFFER, target);
            // No depth buffer of ours: vitaGL gives the target its own.
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, image, 0);
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
        }
        let receiver = |name: &str, vertex: &CStr, fragment: &CStr, masked: bool, placed: bool| {
            let mut p = ParkProgram::with_vertex(name, vertex, fragment, masked, placed);
            p.cast = Some(p.program.uniform(c"castAt"));
            unsafe {
                glUseProgram(p.program.id);
                glUniform1i(p.program.uniform(c"castMap"), UNIT);
            }
            p
        };
        let s = Self {
            sun_view: program.uniform(c"sunView"),
            bones: program.uniform(c"bones"),
            program,
            image,
            target,
            park: [receiver("park_cast", PARK_VERT, PARK_FRAG, false, false), receiver("park_mask_cast", PARK_VERT, PARK_MASK_FRAG, true, false)],
            prop: [receiver("prop_cast", PROP_VERT, PARK_FRAG, false, true), receiver("prop_mask_cast", PROP_VERT, PARK_MASK_FRAG, true, true)],
            points: Vec::new(),
        };
        println!("shadow: on, {TEXELS} x {TEXELS}");
        s
    }

    /// The programs the world's grade goes to.
    pub fn programs(&self) -> impl Iterator<Item = &Program> {
        self.park.iter().chain(&self.prop).map(|p| &p.program)
    }

    /// Draws the picture of the skater in its pose, and binds it for the frame. None: no shadow this frame.
    pub fn draw(&mut self, sun: Vec3, caster: &Caster, vbo: GLuint, ibo: GLuint, palette: &[Mat4]) -> Option<Cast> {
        self.points.clear();
        self.points.extend(caster.centres.iter().filter_map(|&(joint, at)| Some(palette.get(joint)?.transform_point3(at))));
        let cast = Cast::new(sun, &self.points)?;
        let mut bones = [0f32; 16 * MAX_JOINTS];
        for (slot, m) in bones.chunks_mut(16).zip(palette) {
            slot.copy_from_slice(&m.to_cols_array());
        }
        unsafe {
            glBindFramebuffer(GL_FRAMEBUFFER, self.target);
            glViewport(0, 0, TEXELS, TEXELS);
            glClearColor(0.0, 0.0, 0.0, 1.0);
            glClear(GL_COLOR_BUFFER_BIT);
            glDisable(GL_DEPTH_TEST);
            glDisable(GL_CULL_FACE);
            glDisable(GL_BLEND);
            glUseProgram(self.program.id);
            glUniformMatrix4fv(self.sun_view, 1, GL_FALSE, cast.clip.to_cols_array().as_ptr());
            glUniformMatrix4fv(self.bones, MAX_JOINTS as GLsizei, GL_FALSE, bones.as_ptr());
            glBindBuffer(GL_ARRAY_BUFFER, vbo);
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo);
            attributes(&[
                (3, GL_FLOAT, GL_FALSE, skater::POSITION),
                (4, GL_UNSIGNED_BYTE, GL_FALSE, skater::JOINTS),
                (4, GL_UNSIGNED_BYTE, GL_TRUE, skater::WEIGHTS),
            ], skater::STRIDE);
            for &(first, count) in &caster.ranges {
                glDrawElements(GL_TRIANGLES, count as GLsizei, GL_UNSIGNED_SHORT, (first as usize * 2) as *const c_void);
            }
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
            glEnable(GL_DEPTH_TEST);
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glViewport(0, 0, WIDTH, HEIGHT);
            glActiveTexture(GL_TEXTURE2);
            glBindTexture(GL_TEXTURE_2D, self.image);
            glActiveTexture(GL_TEXTURE0);
        }
        Some(cast)
    }
}

/// The world programs of a pass: the plain ones, and with a shadow those that read it.
pub(crate) struct Receivers<'a> {
    pub plain: [&'a ParkProgram; 2],
    pub shadowed: Option<(&'a [ParkProgram; 2], &'a Cast)>,
}

impl<'a> Receivers<'a> {
    pub fn plain(opaque: &'a ParkProgram, masked: &'a ParkProgram) -> Self {
        Self { plain: [opaque, masked], shadowed: None }
    }

    /// Whether the shadow can fall in the box.
    pub fn reached(&self, min: Vec3, max: Vec3) -> bool {
        self.shadowed.is_some_and(|(_, cast)| cast.touches(min, max))
    }

    /// The program of a draw, and the shadow's matrix to give it when it starts being used.
    pub fn program(&self, masked: bool, reached: bool) -> &'a ParkProgram {
        match self.shadowed {
            Some((programs, _)) if reached => &programs[usize::from(masked)],
            _ => self.plain[usize::from(masked)],
        }
    }

    /// After `glUseProgram`: the shadow's matrix.
    pub fn start(&self, p: &ParkProgram) {
        if let (Some(at), Some((_, cast))) = (p.cast, self.shadowed) {
            unsafe { glUniformMatrix4fv(at, 1, GL_FALSE, cast.map.to_cols_array().as_ptr()) };
        }
    }
}
