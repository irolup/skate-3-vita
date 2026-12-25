//! A world's water surfaces (`water.pak`, `private/water/<World>.bin`): flat colour meshes in chunks, drawn with
//! one small ripple texture. The motion and the shading's angles are per vertex, so the surfaces are cut to a grid.
//! The world's scrolling LED boards (`incandescent.backlituvscroll`) come with them: the other surfaces that move.
use crate::texture::Texture;
use crate::{Reader, Writer};

const VERSION: u32 = 2;
/// Bytes per vertex: position, uv.
pub const STRIDE: usize = 20;

/// How a surface moves and what shows through it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Ponds and basins, half transparent.
    Still,
    /// Falls and streams: the ripples run along the mesh's own uv, half transparent.
    Flowing,
    /// The sea and the reservoir: opaque.
    Sea,
    /// The LED boards: opaque, their own texture ([`Boards`]) moved along the mesh's uv.
    Board,
}

/// What a world's [`Kind::Board`] chunks show.
#[derive(Clone, Debug, PartialEq)]
pub struct Boards {
    pub texture: Texture,
    /// Textures a second along u and v.
    pub speed: [f32; 2],
    /// The shader's brightness, on the squared texture.
    pub brightness: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surfaces {
    pub chunks: Vec<Chunk>,
    pub boards: Option<Boards>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub kind: Kind,
    pub vertices: Vec<[f32; 5]>,
    pub indices: Vec<u16>,
}

impl Chunk {
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        self.vertices.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), v| (std::array::from_fn(|i| lo[i].min(v[i])), std::array::from_fn(|i| hi[i].max(v[i]))))
    }
}

pub fn encode(Surfaces { chunks, boards }: &Surfaces) -> Vec<u8> {
    let mut w = Writer::default();
    w.u32(VERSION);
    w.u8(u8::from(boards.is_some()));
    if let Some(b) = boards {
        for x in [b.speed[0], b.speed[1], b.brightness] {
            w.f32(x);
        }
        b.texture.write(&mut w);
    }
    w.u32(chunks.len() as u32);
    for c in chunks {
        w.u8(match c.kind {
            Kind::Still => 0,
            Kind::Flowing => 1,
            Kind::Sea => 2,
            Kind::Board => 3,
        });
        w.u32(c.vertices.len() as u32);
        for x in c.vertices.iter().flatten() {
            w.f32(*x);
        }
        w.u32(c.indices.len() as u32);
        for i in &c.indices {
            w.u16(*i);
        }
    }
    w.bytes
}

pub fn decode(bytes: &[u8]) -> Result<Surfaces, String> {
    let mut r = Reader::new(bytes);
    if r.u32()? != VERSION {
        return Err("water: another version".into());
    }
    let boards = match r.u8()? {
        0 => None,
        _ => {
            let (speed, brightness) = ([r.f32()?, r.f32()?], r.f32()?);
            let texture = Texture::read(&mut r)?;
            texture.validate()?;
            Some(Boards { texture, speed, brightness })
        }
    };
    let mut chunks = Vec::new();
    for _ in 0..r.u32()? {
        let kind = match r.u8()? {
            0 => Kind::Still,
            1 => Kind::Flowing,
            2 => Kind::Sea,
            3 if boards.is_some() => Kind::Board,
            k => return Err(format!("water: kind {k}")),
        };
        let mut vertices = Vec::new();
        for _ in 0..r.u32()? {
            vertices.push([r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?]);
        }
        let mut indices = Vec::new();
        for _ in 0..r.u32()? {
            indices.push(r.u16()?);
        }
        if indices.len() % 3 != 0 || indices.iter().any(|&i| usize::from(i) >= vertices.len()) {
            return Err("water: bad indices".into());
        }
        chunks.push(Chunk { kind, vertices, indices });
    }
    r.done()?;
    Ok(Surfaces { chunks, boards })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_survive_the_round_trip() {
        let chunk = |kind| Chunk { kind, vertices: vec![[0.0, 1.0, 2.0, 0.5, 0.25]; 3], indices: vec![0, 1, 2] };
        let texture = Texture { width: 1, height: 1, format: crate::texture::Format::Rgba8, mips: vec![vec![1, 2, 3, 255]] };
        let boards = Boards { texture, speed: [-0.25, 0.0], brightness: 0.25 };
        for s in [Surfaces { chunks: vec![chunk(Kind::Flowing)], boards: None }, Surfaces { chunks: vec![chunk(Kind::Sea), chunk(Kind::Board)], boards: Some(boards) }] {
            let bytes = encode(&s);
            assert_eq!(decode(&bytes).unwrap(), s);
            assert!(decode(&bytes[..bytes.len() - 1]).is_err());
        }
    }
}
