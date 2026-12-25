//! The teleporters' floating icons (skate-game `visual_indicators.rs`, PR #52 `74c124a`; research b532 to b539): retail's
//! challenge visual indicator over each armed teleporter, a ribbon glyph built from the `teleport` spline, drawn in two
//! textured passes (`vita_render::scene::IconInstance`, from [`Icon`]).
//!
//! Retail, as upstream ported it: the icon stands at the anchor locator + the `ribbon_indicator` row's Offset in the
//! anchor's frame; the style row (`smallarrow`) gives the ribbon width (half width 0.25 x (A + B)), the samples per
//! segment (at most 10), three crossed strips, the fade window on view depth (in from x0 to x1, out from x2 to x3,
//! hidden past x3 on camera distance; x3 x10 on park maps) and the passes' intensity; the nearest 22 within 400 m of
//! the player are kept; a spline of kind bit 0 billboards about its own up along the camera's flattened view axis.
//!
//! Ours: one ribbon (every disc teleporter names the same `teleport` row; another row's icons are skipped), the bake's
//! slim `visual-indicators.json` and its two textures in ui.pak (`vita-bake ui`).
//!
//! The called skater's trail (upstream `36018e19`, research b566 / b567) shares the textures and the strips: its
//! `trail_follow` style row ([`Icons::trail_mesh`], [`Icons::trail_factors`]).
use glam::{Mat3, Mat4, Vec3};
use serde::Deserialize;
use std::collections::BTreeMap;

/// One icon to draw: its model matrix and the pass factors (front rgb = I.x x fade; background rgb = I.y, alpha =
/// sqrt(I.y x fade)), as `vita_render::scene::IconInstance` takes them.
#[derive(Clone, Copy, Debug)]
pub struct Icon {
    pub model: Mat4,
    pub front: f32,
    pub background: [f32; 2],
}

const PATH: &str = "private/visual-indicators.json";
/// Retail caps the samples per spline segment at 10 (`827B0BA8`, b534).
const MAX_SAMPLES: usize = 10;
/// Drawn only within 400 m of the player (`82D4F8A8`), at most 22 (`82D5D478`), nearest first (b538).
const DRAW_DISTANCE: f32 = 400.0;
const MAX_DRAWN: usize = 22;
/// Gate and marker ribbons drawn at once: a challenge's chevron runs pass the icons' 22.
const MAX_RIBBONS_DRAWN: usize = 40;

#[derive(Clone, Debug, Deserialize)]
struct Style {
    width: [f32; 2],
    samples: usize,
    three_strips: bool,
    fade: [f32; 4],
    #[serde(default = "intensity")]
    intensity: [f32; 2],
}

fn intensity() -> [f32; 2] {
    [1.0, 0.7]
}

impl Style {
    /// Opacity at view depth `distance` (`827B1B70`'s fade window, linear; a zero-length ramp is a step).
    fn alpha(&self, distance: f32) -> f32 {
        let [x0, x1, x2, x3] = self.fade;
        if distance > x3 {
            return 0.0;
        }
        let ramp = |from: f32, to: f32| if to > from { ((distance - from) / (to - from)).clamp(0.0, 1.0) } else if distance >= from { 1.0 } else { 0.0 };
        ramp(x0, x1).min(1.0 - if x3 > x2 { ramp(x2, x3) } else { 0.0 })
    }
}

#[derive(Clone, Debug, Deserialize)]
struct Spline {
    /// Power-basis cubics, rows c3, c2, c1, c0.
    segments: Vec<[[f32; 3]; 4]>,
    #[serde(default)]
    kind: u32,
}

#[derive(Clone, Debug, Deserialize)]
struct Indicator {
    offset: [f32; 3],
    #[serde(default)]
    spline: Option<String>,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    style: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct Colour {
    front: String,
    background: String,
}

#[derive(Deserialize)]
struct File {
    format: String,
    version: u32,
    splines: BTreeMap<String, Spline>,
    indicators: BTreeMap<String, Indicator>,
    #[serde(default)]
    styles: BTreeMap<String, Style>,
    #[serde(default)]
    colours: BTreeMap<String, Colour>,
    #[serde(default)]
    textures: Option<String>,
    #[serde(default)]
    park_maps: Vec<String>,
    #[serde(default = "park_fade_scale")]
    park_fade_scale: f32,
}

fn park_fade_scale() -> f32 {
    10.0
}

/// A loaded icon: the ribbon (x, y, z, u, v; indices), its textures (width, height, RGBA8) and how it is placed.
pub struct Icons {
    /// The `ribbon_indicator` row the ribbon is for.
    pub key: String,
    pub vertices: Vec<[f32; 5]>,
    pub indices: Vec<u16>,
    pub front: (u32, u32, Vec<u8>),
    pub background: (u32, u32, Vec<u8>),
    offset: [f32; 3],
    billboard: bool,
    style: Style,
    park_maps: Vec<String>,
    park_fade_scale: f32,
    /// The called skater's trail style (`trail_follow`, exported under its vault hash 0x8330C6CBB7402726); None: no
    /// trail.
    trail: Option<Style>,
}

/// A PNG as (width, height, RGBA8).
pub fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    png(bytes)
}

fn png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..(w * h * 4) as usize].to_vec(),
        png::ColorType::Rgb => buf[..(w * h * 3) as usize].chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        other => return Err(format!("unexpected colour type {other:?}")),
    };
    Ok((w, h, rgba))
}

/// The spline as retail's strips (`827B0BA8` / `827B2200`, b534): per strip the sampled points with a fixed edge offset
/// each side in the icon's frame; u = the spline parameter in segments, v across the strip.
fn ribbon(spline: &Spline, style: &Style) -> (Vec<[f32; 5]>, Vec<u16>) {
    let samples = style.samples.clamp(1, MAX_SAMPLES);
    let mut points: Vec<(Vec3, f32)> = Vec::new();
    for (s, [c3, c2, c1, c0]) in spline.segments.iter().enumerate() {
        for i in 0..=samples {
            let t = i as f32 / samples as f32;
            let p = |k: usize| c3[k] * t * t * t + c2[k] * t * t + c1[k] * t + c0[k];
            let point = Vec3::new(p(0), p(1), p(2));
            if points.last().is_none_or(|(last, _)| last.distance(point) > 1e-4) {
                points.push((point, s as f32 + t));
            }
        }
    }
    strips(&points, style)
}

/// The strips over sampled points (each with its texture u), shared by the icons and the trails (upstream `strips`).
fn strips(points: &[(Vec3, f32)], style: &Style) -> (Vec<[f32; 5]>, Vec<u16>) {
    let h = 0.25 * (style.width[0] + style.width[1]);
    let edges: Vec<(Vec3, Vec3)> = if style.three_strips {
        vec![(Vec3::new(0.0, 0.0, -h), Vec3::new(0.0, 0.0, h)), (Vec3::new(0.0, -h, 0.0), Vec3::new(0.0, h, 0.0)), (Vec3::new(-h, 0.0, 0.0), Vec3::new(h, 0.0, 0.0))]
    } else {
        vec![(Vec3::ZERO, Vec3::new(2.0 * h, 2.0 * h, 0.0))]
    };
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (a, b) in edges {
        let first = vertices.len() as u16;
        for (i, &(p, t)) in points.iter().enumerate() {
            let (pa, pb) = (p + a, p + b);
            vertices.push([pa.x, pa.y, pa.z, t, 0.0]);
            vertices.push([pb.x, pb.y, pb.z, t, 1.0]);
            if i > 0 {
                let v = first + (i as u16) * 2;
                indices.extend_from_slice(&[v - 2, v - 1, v, v - 1, v + 1, v]);
            }
        }
    }
    (vertices, indices)
}

/// An Object Dropper marker's ribbon from the catalogue's marker row (`catalog.json` `markers`: the spline as the
/// visual indicators export writes it, the row's style): the mesh in the marker's frame and the style's pass
/// intensities (front, background) and fade window, moved by `offset` (the bake's: the shape's middle on the footprint's). None when
/// either does not read.
pub fn marker_mesh(spline: &serde_json::Value, style: &serde_json::Value, offset: [f32; 3]) -> Option<(Vec<[f32; 5]>, Vec<u16>, [f32; 2], [f32; 4])> {
    let spline: Spline = serde_json::from_value(spline.clone()).ok()?;
    let style: Style = serde_json::from_value(style.clone()).ok()?;
    let (mut vertices, indices) = ribbon(&spline, &style);
    for v in &mut vertices {
        for k in 0..3 {
            v[k] += offset[k];
        }
    }
    Some((vertices, indices, style.intensity, style.fade))
}

/// The opacity at view depth `distance` of a style's fade window (see [`Style::alpha`]).
pub fn fade_alpha(fade: [f32; 4], distance: f32) -> f32 {
    Style { width: [0.0; 2], samples: 1, three_strips: false, fade, intensity: [1.0; 2] }.alpha(distance)
}

impl Icons {
    /// The icon of `key` from ui.pak (None: no file, or the row has no spline or textures).
    pub fn load(read: &dyn Fn(&str) -> Result<Vec<u8>, String>, key: &str) -> Option<Self> {
        let file: File = match read(PATH).and_then(|b| serde_json::from_slice::<File>(&b).map_err(|e| e.to_string())) {
            Ok(f) if f.format == "skate3rust.visual-indicators" && f.version == 1 => f,
            Ok(f) => {
                println!("teleporter icons: {} v{} not supported", f.format, f.version);
                return None;
            }
            Err(e) => {
                println!("teleporter icons: none ({e})");
                return None;
            }
        };
        let indicator = file.indicators.get(key).filter(|i| i.enabled)?;
        let spline = file.splines.get(indicator.spline.as_deref()?)?;
        let style = file.styles.get(indicator.style.as_deref().unwrap_or("default")).or(file.styles.get("default"))?.clone();
        let colour = file.colours.get("default")?;
        let folder = file.textures.as_deref().unwrap_or("visual-indicators");
        let texture = |name: &str| read(&format!("private/{folder}/{name}.png")).and_then(|b| png(&b));
        let (front, background) = match (texture(&colour.front), texture(&colour.background)) {
            (Ok(f), Ok(b)) => (f, b),
            (f, b) => {
                println!("teleporter icons: textures {:?} {:?}", f.err(), b.err());
                return None;
            }
        };
        let (vertices, indices) = ribbon(spline, &style);
        println!("teleporter icons: {key}, {} vertices, {} triangles", vertices.len(), indices.len() / 3);
        Some(Self {
            key: key.to_owned(),
            vertices,
            indices,
            front,
            background,
            offset: indicator.offset,
            billboard: spline.kind & 1 == 1,
            style,
            park_maps: file.park_maps,
            park_fade_scale: file.park_fade_scale,
            trail: ["trail_follow", "Hash_8330C6CBB7402726"].iter().find_map(|k| file.styles.get(*k)).cloned(),
        })
    }

    /// The called skater's trail can be drawn (its style row is in ui.pak).
    pub fn has_trail(&self) -> bool {
        self.trail.is_some()
    }

    /// A trail's ribbon in world space: retail's B-spline over its points at the style's samples, three strips.
    pub fn trail_mesh(&self, trail: &skate_core::indicator_trail::Trail) -> (Vec<[f32; 5]>, Vec<u16>) {
        let Some(style) = &self.trail else { return Default::default() };
        let points: Vec<(Vec3, f32)> = trail.curve(style.samples.clamp(1, MAX_SAMPLES)).into_iter().map(|(p, u)| (Vec3::from_array(p), u)).collect();
        strips(&points, style)
    }

    /// The trail's pass factors (front, background rgb, background alpha) at the view depth of its skater; None when
    /// hidden (behind the camera, past the fade, fewer than 4 points).
    pub fn trail_factors(&self, trail: &skate_core::indicator_trail::Trail, depth: f32) -> Option<(f32, [f32; 2])> {
        let style = self.trail.as_ref()?;
        let alpha = if depth <= 0.0 || trail.points.len() < 4 { 0.0 } else { style.alpha(depth) };
        let [front, back] = style.intensity;
        (alpha > 0.0).then(|| (front * alpha, [back, (back * alpha).sqrt()]))
    }

    /// This frame's icons for the anchors (locator matrices, rows right, up, forward, translation) on `map`, with the
    /// player at `player` and the camera at `camera` (its world matrix: forward = -z).
    pub fn instances(&self, map: &str, anchors: &[[[f32; 4]; 4]], player: Vec3, camera: &Mat4, out: &mut Vec<Icon>) {
        out.clear();
        let mut style = self.style.clone();
        if self.park_maps.iter().any(|m| m.eq_ignore_ascii_case(map)) {
            style.fade[3] *= self.park_fade_scale;
        }
        let eye = camera.w_axis.truncate();
        let forward = -camera.z_axis.truncate().normalize_or_zero();
        let mut near: Vec<(f32, Vec3, Mat3)> = anchors
            .iter()
            .map(|m| {
                let row = |i: usize| Vec3::new(m[i][0], m[i][1], m[i][2]);
                let at = row(3) + row(0) * self.offset[0] + row(1) * self.offset[1] + row(2) * self.offset[2];
                let basis = Mat3::from_cols(row(0).normalize_or_zero(), row(1).normalize_or_zero(), row(2).normalize_or_zero());
                (at.distance(player), at, basis)
            })
            .filter(|(d, ..)| *d < DRAW_DISTANCE)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, at, basis) in near.into_iter().take(MAX_DRAWN) {
            let to = at - eye;
            let depth = to.dot(forward);
            if depth <= 0.0 || to.length() > style.fade[3] {
                continue;
            }
            let alpha = style.alpha(depth);
            if alpha <= 0.0 {
                continue;
            }
            // `827B1A00`: up kept, forward = the camera's view axis reversed, flattened against up.
            let mut rotation = basis;
            if self.billboard {
                let up = basis.y_axis;
                let back = -forward;
                if let Some(f) = (back - up * back.dot(up)).try_normalize() {
                    rotation = Mat3::from_cols(up.cross(f), up, f);
                }
            }
            let model = Mat4::from_cols(rotation.x_axis.extend(0.0), rotation.y_axis.extend(0.0), rotation.z_axis.extend(0.0), at.extend(1.0));
            let [front, back] = style.intensity;
            out.push(Icon { model, front: front * alpha, background: [back, (back * alpha).max(0.0).sqrt()] });
        }
    }
}

/// The spline's extent (max - min of its curve) per axis, and its middle.
fn spline_bounds(spline: &Spline) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for [c3, c2, c1, c0] in &spline.segments {
        for k in 0..=16 {
            let t = k as f32 / 16.0;
            let p = Vec3::from(*c3) * t * t * t + Vec3::from(*c2) * t * t + Vec3::from(*c1) * t + Vec3::from(*c0);
            (lo, hi) = (lo.min(p), hi.max(p));
        }
    }
    if lo.x > hi.x { (Vec3::ZERO, Vec3::ZERO) } else { (hi - lo, (hi + lo) * 0.5) }
}

/// `827AF330`: the scale that fits a spline of `size` to a box of `half` extents (2 he / size per axis; a flat spline,
/// size z 0, takes the x scale for z). Research race-gate-ribbon-anchor.md section 2.
pub fn fit_scale(size: Vec3, half: [f32; 3]) -> Vec3 {
    let axis = |h: f32, s: f32| if s > 1e-6 { 2.0 * h / s } else { 1.0 };
    let x = axis(half[0], size.x);
    Vec3::new(x, axis(half[1], size.y), if size.z > 1e-6 { 2.0 * half[2] / size.z } else { x })
}

/// The race gates' ribbons (Phase 5 C9d, upstream `visual_indicators` with `RaceIndicators`): one mesh per indicator row,
/// one colour pair per colour row, drawn through the scene's marker set.
pub struct GateRibbons {
    pub meshes: Vec<(Vec<[f32; 5]>, Vec<u16>)>,
    pub colours: Vec<(vita_pack::texture::Texture, vita_pack::texture::Texture)>,
    /// Per indicator row name: its mesh, the spline's size and middle, whether it billboards, its offset, its style.
    rows: BTreeMap<String, (usize, Vec3, Vec3, bool, Vec3, Style)>,
    colour_names: Vec<String>,
}

const DEFAULT_COLOUR: &str = "default";

impl GateRibbons {
    /// A tutorial hull's shapes are rows named "hull:<tutorial>:<id>" (`Marker::hull`): this is "hull:<tutorial>:" of a
    /// placement that needs them.
    pub fn group(placements: &[(String, Option<String>, [[f32; 4]; 4], [f32; 3])]) -> Option<&str> {
        placements.iter().find(|p| p.0.starts_with("hull:")).and_then(|p| p.0.rfind(':').map(|i| &p.0[..=i]))
    }

    /// The gate rows of ui.pak's file, with the hull shapes of one `group` only (every tutorial's at once would be
    /// megabytes of vertices). None: no file, or no row to draw.
    pub fn load(read: &dyn Fn(&str) -> Result<Vec<u8>, String>, group: Option<&str>, wanted: &std::collections::BTreeSet<&str>) -> Option<Self> {
        let file: File = serde_json::from_slice(&read(PATH).ok()?).ok().filter(|f: &File| f.format == "skate3rust.visual-indicators" && f.version == 1)?;
        let folder = file.textures.as_deref().unwrap_or("visual-indicators");
        let (mut meshes, mut rows) = (Vec::new(), BTreeMap::new());
        for (key, indicator) in &file.indicators {
            if key.starts_with("hull:") && !group.is_some_and(|g| key.starts_with(g)) {
                continue;
            }
            // Meshes for the wanted names only (a placement names its row or the row's hash).
            let hash = skate_data::attrib_hash::hash(key);
            if !wanted.iter().any(|w| *w == key || w.strip_prefix("Hash_").and_then(|h| u64::from_str_radix(h, 16).ok()) == Some(hash)) {
                continue;
            }
            let Some(spline) = indicator.spline.as_deref().and_then(|s| file.splines.get(s)) else { continue };
            let style = file.styles.get(indicator.style.as_deref().unwrap_or("default")).or(file.styles.get("default")).cloned()?;
            let (size, middle) = spline_bounds(spline);
            rows.insert(key.clone(), (meshes.len(), size, middle, spline.kind & 1 == 1, Vec3::from(indicator.offset), style.clone()));
            meshes.push(ribbon(spline, &style));
        }
        let (mut colours, mut colour_names) = (Vec::new(), Vec::new());
        for (name, c) in &file.colours {
            let texture = |n: &str| {
                let (w, h, rgba) = read(&format!("private/{folder}/{n}.png")).and_then(|b| png(&b)).ok()?;
                Some(vita_pack::texture::Texture { width: w as u16, height: h as u16, format: vita_pack::texture::Format::Rgba8, mips: vec![rgba] })
            };
            if let (Some(f), Some(b)) = (texture(&c.front), texture(&c.background)) {
                colour_names.push(name.clone());
                colours.push((f, b));
            }
        }
        println!("gate ribbons: {} rows, {} colours", rows.len(), colours.len());
        (!rows.is_empty() && !colours.is_empty()).then_some(Self { meshes, colours, rows, colour_names })
    }

    /// A row or colour name as given, or `Hash_<16 hex>` matched to its readable key by the attrib hash.
    fn find<'a, V>(rows: impl Iterator<Item = (&'a String, V)>, name: &str) -> Option<V> {
        let wanted = name.strip_prefix("Hash_").and_then(|h| u64::from_str_radix(h, 16).ok());
        rows.into_iter().find(|(k, _)| k.as_str() == name || wanted.is_some_and(|h| skate_data::attrib_hash::hash(k) == h)).map(|(_, v)| v)
    }

    /// This frame's gate instances: each placement fitted to its box, faded on view depth, the nearest 22 within 400 m.
    #[cfg(target_os = "vita")]
    pub fn instances(&self, placements: &[(String, Option<String>, [[f32; 4]; 4], [f32; 3])], player: Vec3, camera: &Mat4, out: &mut Vec<vita_render::scene::MarkerInstance>) {
        out.clear();
        let eye = camera.w_axis.truncate();
        let forward = -camera.z_axis.truncate().normalize_or_zero();
        let mut near: Vec<(f32, &(String, Option<String>, [[f32; 4]; 4], [f32; 3]))> =
            placements.iter().map(|p| (Vec3::new(p.2[3][0], p.2[3][1], p.2[3][2]).distance(player), p)).filter(|(d, _)| *d < DRAW_DISTANCE).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, (key, colour, m, half)) in near.into_iter().take(MAX_RIBBONS_DRAWN) {
            let Some((mesh, size, middle, billboard, offset, style)) = Self::find(self.rows.iter(), key) else {
                static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
                if let Ok(mut said) = SAID.lock() {
                    if !said.contains(key) {
                        println!("gate ribbons: no row for {key}");
                        said.push(key.clone());
                    }
                }
                continue;
            };
            let colour = colour
                .as_deref()
                .and_then(|c| Self::find(self.colour_names.iter().enumerate().map(|(i, n)| (n, i)), c))
                .or_else(|| self.colour_names.iter().position(|n| n == DEFAULT_COLOUR))
                .unwrap_or(0);
            let row = |i: usize| Vec3::new(m[i][0], m[i][1], m[i][2]);
            let at = row(3);
            let to = at - eye;
            let depth = to.dot(forward);
            let alpha = if depth <= 0.0 { 0.0 } else { style.alpha(depth) };
            if alpha <= 0.0 {
                continue;
            }
            let mut basis = Mat3::from_cols(row(0).normalize_or_zero(), row(1).normalize_or_zero(), row(2).normalize_or_zero());
            if *billboard {
                let up = basis.y_axis;
                let back = -forward;
                if let Some(f) = (back - up * back.dot(up)).try_normalize() {
                    basis = Mat3::from_cols(up.cross(f), up, f);
                }
            }
            // No box (a tutorial's marker): the shape at its own size, its origin at the frame moved by the row's offset
            // (rows right, up, forward), as the teleporter icons stand.
            let fitted = *half != [0.0; 3];
            let scale = if fitted { fit_scale(*size, *half) } else { Vec3::ONE };
            // The ribbon's bounds sit on the box (the arch's local origin is at its feet, not its middle: placed at the box
            // centre it floated half a gate too high). [inferred: upstream leaves whether retail recentres open]
            let centred = if fitted {
                at - (basis.x_axis * scale.x * middle.x + basis.y_axis * scale.y * middle.y + basis.z_axis * scale.z * middle.z)
            } else {
                at + basis * *offset
            };
            let model = Mat4::from_cols((basis.x_axis * scale.x).extend(0.0), (basis.y_axis * scale.y).extend(0.0), (basis.z_axis * scale.z).extend(0.0), centred.extend(1.0));
            let [front, back] = style.intensity;
            out.push(vita_render::scene::MarkerInstance { mesh: *mesh, colour, model, front: front * alpha, background: [back, (back * alpha).max(0.0).sqrt()] });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> Style {
        Style { width: [0.2, 0.15], samples: 10, three_strips: true, fade: [4.23, 13.36, 100.0, 100.0], intensity: [1.0, 0.7] }
    }

    /// The smallarrow window: hidden up close, full from 13.4 m, gone past 100 m.
    #[test]
    fn the_fade_window_hides_icons_up_close_and_far() {
        let s = style();
        assert_eq!(s.alpha(2.0), 0.0);
        assert!((s.alpha(8.8) - 0.5).abs() < 0.01);
        assert_eq!(s.alpha(50.0), 1.0);
        assert_eq!(s.alpha(101.0), 0.0);
    }

    /// Three crossed strips over one straight segment: (10 + 1) points x 2 edges per strip.
    #[test]
    fn a_gate_ribbon_fits_its_box() {
        let s = fit_scale(Vec3::new(10.04, 4.41, 0.0), [3.9, 3.5, 1.6]);
        assert!((s.x - 2.0 * 3.9 / 10.04).abs() < 1e-5 && (s.y - 2.0 * 3.5 / 4.41).abs() < 1e-5 && s.z == s.x, "{s:?}");
    }

    #[test]
    fn a_ribbon_has_three_strips() {
        let spline = Spline { segments: vec![[[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]]], kind: 3 };
        let (v, i) = ribbon(&spline, &style());
        assert_eq!(v.len(), 3 * 11 * 2);
        assert_eq!(i.len(), 3 * 10 * 6);
        assert_eq!(v[1][4], 1.0, "v across the strip");
    }

    /// The trail: nothing below 4 points; 5 points are 2 B-spline segments of 10 samples, three strips; hidden behind
    /// the camera and inside the fade-in.
    #[test]
    fn a_trail_is_a_b_spline_ribbon_with_its_fade() {
        let icons = Icons {
            key: String::new(),
            vertices: Vec::new(),
            indices: Vec::new(),
            front: (0, 0, Vec::new()),
            background: (0, 0, Vec::new()),
            offset: [0.0; 3],
            billboard: false,
            style: style(),
            park_maps: Vec::new(),
            park_fade_scale: 10.0,
            trail: Some(Style { width: [0.3, 0.15], samples: 10, three_strips: true, fade: [3.58, 14.5, 100.0, 100.0], intensity: [1.0, 0.5] }),
        };
        let mut trail = skate_core::indicator_trail::Trail::default();
        trail.points = vec![[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        assert!(icons.trail_mesh(&trail).1.is_empty() && icons.trail_factors(&trail, 20.0).is_none());
        trail.points.extend([[3.0, 0.0, 0.0], [4.0, 0.0, 0.0]]);
        let (v, i) = icons.trail_mesh(&trail);
        assert_eq!((v.len(), i.len()), (3 * 20 * 2, 3 * 19 * 6));
        assert_eq!(icons.trail_factors(&trail, 20.0), Some((1.0, [0.5, 0.5f32.sqrt()])));
        assert!(icons.trail_factors(&trail, 2.0).is_none() && icons.trail_factors(&trail, -5.0).is_none());
    }
}
