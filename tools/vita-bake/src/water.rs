//! `vita-bake water INSTALL OUT`: every world's water surfaces and scrolling LED boards (the materials the world bakes
//! leave out) into the small optional `water.pak`. Still water and the sea are cut to a grid, since the shading is per vertex.
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use skate_data::skate_map::SkateMap;
use vita_pack::files::File;
use vita_pack::texture::Format;
use vita_pack::water::{Boards, Chunk, Kind, Surfaces};

/// Chunk size (m), for culling: ponds, and the wide sea.
const CHUNK: f32 = 64.0;
const SEA_CHUNK: f32 = 128.0;
/// The sea is kept this far around the district (m): nothing farther is drawn (`district::RADIUS`).
const SEA_MARGIN: f32 = 250.0;
/// The scrolling LED boards' shader; its texture's longest side stays whole (their text must read).
const BOARD_SHADER: &str = "incandescent.backlituvscroll";
const BOARD_SIDE: u32 = 512;
/// Metres of world one ripple texture covers on still water and on the sea.
const RIPPLE: f32 = 6.0;

/// (x, y, z, u, v)
type V = [f32; 5];

/// The grid step of each kind; flowing water keeps its own mesh.
fn step(kind: Kind, area: f32) -> Option<f32> {
    match kind {
        Kind::Still => Some(8.0),
        Kind::Flowing | Kind::Board => None,
        Kind::Sea if area > 1.0e6 => Some(32.0),
        Kind::Sea => Some(16.0),
    }
}

fn kind(shader: &str) -> Option<Kind> {
    Some(match shader {
        "water.alpha" | "water.default" | "water.skatepark" => Kind::Still,
        "water.flowingalpha" | "water.flowing" => Kind::Flowing,
        "ocean.default" => Kind::Sea,
        BOARD_SHADER => Kind::Board,
        _ => return None,
    })
}

/// The part of a convex polygon with `sign * p[axis] >= sign * at`.
fn clip(polygon: &[V], axis: usize, at: f32, sign: f32) -> Vec<V> {
    let side = |p: &V| sign * (p[axis] - at);
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, a) in polygon.iter().enumerate() {
        let b = &polygon[(i + 1) % polygon.len()];
        let (da, db) = (side(a), side(b));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            let t = da / (da - db);
            let mut p: V = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
            p[axis] = at;
            out.push(p);
        }
    }
    out
}

fn range(polygon: &[V], axis: usize) -> (f32, f32) {
    polygon.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[axis]), hi.max(p[axis])))
}

/// Cuts a polygon along the lines at multiples of `step` in x and z.
fn cut(polygon: Vec<V>, step: f32, out: &mut Vec<Vec<V>>) {
    let slabs = |p: Vec<V>, axis: usize| -> Vec<Vec<V>> {
        let (lo, hi) = range(&p, axis);
        ((lo / step).floor() as i32..(hi / step).ceil().max((lo / step).floor() + 1.0) as i32)
            .map(|i| clip(&clip(&p, axis, i as f32 * step, 1.0), axis, (i + 1) as f32 * step, -1.0))
            .filter(|p| p.len() >= 3)
            .collect()
    };
    for column in slabs(polygon, 0) {
        out.extend(slabs(column, 2));
    }
}

#[derive(Default)]
struct Mesh {
    vertices: Vec<V>,
    indices: Vec<u16>,
    welded: HashMap<[i32; 5], u16>,
}

impl Mesh {
    fn vertex(&mut self, v: V) -> u16 {
        let key = std::array::from_fn(|i| (v[i] * if i < 3 { 100.0 } else { 1000.0 }).round() as i32);
        *self.welded.entry(key).or_insert_with(|| {
            self.vertices.push(v);
            (self.vertices.len() - 1) as u16
        })
    }
}

fn surfaces(map: &SkateMap, sea_bounds: Option<[f32; 4]>, meshes: &mut BTreeMap<(Kind, i32, i32), Vec<Mesh>>) -> Result<(), String> {
    let mut triangles: Vec<(Kind, [V; 3])> = Vec::new();
    for t in map.geometry.indices.chunks_exact(3) {
        let v = [t[0], t[1], t[2]].map(|i| &map.geometry.vertices[i as usize]);
        let Some(material) = (v[0].material as usize).checked_sub(1).and_then(|m| map.materials.get(m)) else { continue };
        let Some(k) = material.retail_definition.as_deref().and_then(crate::map::family).and_then(|(s, _)| kind(&s)) else { continue };
        triangles.push((k, v.map(|v| {
            let [x, y, z] = v.position;
            let uv = if matches!(k, Kind::Flowing | Kind::Board) { v.uv } else { [x / RIPPLE, z / RIPPLE] };
            [x, y, z, uv[0], uv[1]]
        })));
    }
    let area: f32 = triangles.iter().filter(|(k, _)| *k == Kind::Sea).map(|(_, t)| ((t[1][0] - t[0][0]) * (t[2][2] - t[0][2]) - (t[2][0] - t[0][0]) * (t[1][2] - t[0][2])).abs() * 0.5).sum();
    for (k, t) in triangles {
        let mut polygon = t.to_vec();
        if let (Kind::Sea, Some([x0, z0, x1, z1])) = (k, sea_bounds) {
            for (axis, at, sign) in [(0, x0, 1.0), (0, x1, -1.0), (2, z0, 1.0), (2, z1, -1.0)] {
                polygon = clip(&polygon, axis, at, sign);
            }
        }
        if polygon.len() < 3 {
            continue;
        }
        let mut pieces = Vec::new();
        match step(k, area) {
            Some(s) => cut(polygon, s, &mut pieces),
            None => pieces.push(polygon),
        }
        for p in pieces {
            let centre = |axis: usize| p.iter().map(|v| v[axis]).sum::<f32>() / p.len() as f32;
            let chunk = if matches!(k, Kind::Sea | Kind::Board) { SEA_CHUNK } else { CHUNK };
            let key = (k, (centre(0) / chunk).floor() as i32, (centre(2) / chunk).floor() as i32);
            let list = meshes.entry(key).or_default();
            if list.last().is_none_or(|m| m.vertices.len() + p.len() > usize::from(u16::MAX)) {
                list.push(Mesh::default());
            }
            let mesh = list.last_mut().ok_or("no mesh")?;
            let ids: Vec<u16> = p.iter().map(|v| mesh.vertex(*v)).collect();
            for i in 1..ids.len() - 1 {
                let t = [ids[0], ids[i], ids[i + 1]];
                if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                    mesh.indices.extend(t);
                }
            }
        }
    }
    Ok(())
}

/// A one-value parameter of a retail material definition (each stored as its name, a count, then its text).
fn scalar(definition: &[u8], name: &str) -> Option<f32> {
    let at = definition.windows(name.len()).position(|w| w == name.as_bytes())? + name.len() + 4;
    let n = u32::from_le_bytes(definition.get(at..at + 4)?.try_into().ok()?) as usize;
    std::str::from_utf8(definition.get(at + 4..at + 4 + n)?).ok()?.parse().ok().filter(|v: &f32| v.is_finite())
}

/// What the map's LED boards show: one texture and one speed for the whole world (retail's two worlds with boards).
fn boards(map: &SkateMap, brightness: f32) -> Result<Option<Boards>, String> {
    let mut found: Option<(u32, [f32; 2])> = None;
    for m in &map.materials {
        let Some(d) = m.retail_definition.as_deref().filter(|d| crate::map::family(d).is_some_and(|(s, _)| s == BOARD_SHADER)) else { continue };
        // Retail's v runs the other way (`retail_world.wgsl`, family 14).
        let now = (m.textures[0], [scalar(d, "uAnimationSpeed").unwrap_or(0.0), -scalar(d, "vAnimationSpeed").unwrap_or(0.0)]);
        if *found.get_or_insert(now) != now {
            return Err("LED boards with different textures or speeds in one world".into());
        }
    }
    let Some((index, speed)) = found else { return Ok(None) };
    let t = map.textures.get((index as usize).wrapping_sub(1)).ok_or("LED boards without a texture")?;
    let texture = crate::textures::bake_within(&t.rgba, t.width, t.height, Format::Dxt1, BOARD_SIDE)?;
    Ok(Some(Boards { texture, speed, brightness }))
}

pub fn bake(install: &Path, out: &Path) -> Result<(), String> {
    // The board shader's `m_params[0].y`.
    let parameters: serde_json::Value = std::fs::read(install.join("assets/private/render-parameters.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let brightness = parameters[BOARD_SHADER][0][1].as_f64().unwrap_or(0.25) as f32;
    let mut files = Vec::new();
    let maps = std::fs::read_dir(install.join("maps")).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = maps.flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".skate").map(str::to_owned)).collect();
    names.sort();
    for name in names {
        let map = SkateMap::load(&install.join("maps").join(format!("{name}.skate")))?;
        let mut meshes = BTreeMap::new();
        surfaces(&map, None, &mut meshes)?;
        // The backdrop's sea, cut to what can be seen from the world.
        let backdrop = install.join("assets/private/native-backdrops").join(format!("{name}.skate"));
        if backdrop.is_file() {
            let b = map.geometry.vertices.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, v| {
                [b[0].min(v.position[0]), b[1].min(v.position[2]), b[2].max(v.position[0]), b[3].max(v.position[2])]
            });
            let sea = SkateMap::parse_render_only(&std::fs::read(&backdrop).map_err(|e| e.to_string())?)?;
            surfaces(&sea, Some([b[0] - SEA_MARGIN, b[1] - SEA_MARGIN, b[2] + SEA_MARGIN, b[3] + SEA_MARGIN]), &mut meshes)?;
        }
        let chunks: Vec<Chunk> = meshes
            .into_iter()
            .flat_map(|((kind, ..), list)| list.into_iter().map(move |m| Chunk { kind, vertices: m.vertices, indices: m.indices }))
            .filter(|c| !c.indices.is_empty())
            .collect();
        if chunks.is_empty() {
            continue;
        }
        let boards = boards(&map, brightness)?;
        if let Some(b) = &boards {
            println!("{name}: LED boards, {} x {} texture, speed {:?}, brightness {}", b.texture.width, b.texture.height, b.speed, b.brightness);
        }
        let surfaces = Surfaces { chunks, boards };
        let bytes = vita_pack::water::encode(&surfaces);
        let chunks = &surfaces.chunks;
        println!(
            "{name}: {} chunks, {} vertices, {} triangles, {} KiB",
            chunks.len(), chunks.iter().map(|c| c.vertices.len()).sum::<usize>(), chunks.iter().map(|c| c.indices.len() / 3).sum::<usize>(), bytes.len() / 1024
        );
        files.push(File { path: format!("private/water/{name}.bin"), bytes });
    }
    let pack = vita_pack::files::to_pack(&files);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    std::fs::write(out.join("water.pak"), &pack).map_err(|e| e.to_string())?;
    let index = vita_pack::files::index_of(&pack)?;
    std::fs::write(out.join("water.pak.idx"), vita_pack::files::encode_index(&pack[24..56], &index)).map_err(|e| e.to_string())?;
    println!("{}: {} worlds, {} KiB", out.join("water.pak").display(), files.len(), pack.len() / 1024);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[V]) -> f32 {
        (1..p.len() - 1).map(|i| ((p[i][0] - p[0][0]) * (p[i + 1][2] - p[0][2]) - (p[i + 1][0] - p[0][0]) * (p[i][2] - p[0][2])).abs() * 0.5).sum()
    }

    #[test]
    fn cutting_to_the_grid_keeps_the_area_and_stays_in_the_cells() {
        let t = vec![[-20.0, 1.0, -3.0, 0.0, 0.0], [30.0, 1.0, 5.0, 0.0, 0.0], [2.0, 1.0, 41.0, 0.0, 0.0]];
        let whole = area(&t);
        let mut pieces = Vec::new();
        cut(t, 8.0, &mut pieces);
        assert!(pieces.len() > 10);
        assert!((pieces.iter().map(|p| area(p)).sum::<f32>() - whole).abs() < 0.05);
        for p in &pieces {
            for axis in [0, 2] {
                let (lo, hi) = range(p, axis);
                assert!(hi - lo <= 8.0 + 1e-3);
            }
        }
    }
}
