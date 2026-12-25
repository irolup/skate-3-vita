//! The photo effect layers (research b1074): a photo layout's PhotoEffectLayer list composes the taken photo for the
//! MagazinePromo page and the saved career photo (`guess_PhotoEffects_ComposeLayers` 827E2020). Layers draw in the
//! 1280x720 frame space scaled to the photo; op 1 picks the output rect, op 8 the output size.

/// Retail's frame space for the layer rects (the constants 827E2020 scales by the surface size).
pub const FRAME: [f32; 2] = [1280.0, 720.0];

/// One layer (the export: `challenges.py` `photo_effects`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layer {
    /// crop, texture, rect, text, team_logo, brand_team, brand_teammate, output_size.
    pub op: String,
    pub font: u32,
    pub align: u32,
    /// x, y, w, h on the 1280x720 frame.
    pub rect: [f32; 4],
    pub color: [f32; 4],
    /// The texture name (op texture), e.g. `magazine_photo_univ_04`.
    pub texture: String,
    pub value: f32,
}

/// An RGBA8 image.
#[derive(Clone, Debug, PartialEq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Rgba {
    fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }
    fn blend(&mut self, x: u32, y: u32, src: [f32; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        let a = src[3].clamp(0.0, 1.0);
        for c in 0..3 {
            let d = f32::from(self.data[i + c]) / 255.0;
            self.data[i + c] = ((src[c] * a + d * (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// One glyph of a bitmap font: its box in font units and its atlas rect in pixels (left, top, right, bottom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphBox {
    pub x_offset: f32,
    pub y_offset: f32,
    pub width: f32,
    pub height: f32,
    pub x_advance: f32,
    pub atlas: [f32; 4],
}

/// A native bitmap font (the menu set's font atlas), for the text layers.
#[derive(Clone, Debug, PartialEq)]
pub struct BitmapFont {
    pub atlas: Rgba,
    pub glyphs: std::collections::BTreeMap<u32, GlyphBox>,
    pub scale: [f32; 2],
    pub offset: [f32; 2],
    pub ascent: f32,
}

/// The text layers (827E2020): op 6 the team name (TeamBrandPresentation +0x3000, cMsgPresTeamBrandName), op 7 the
/// photo's skater (+0x3024, cMsgPresTeamBrandTeammate: the profile name, or teammate n by the challenge's byte 0AF3),
/// op 4 the layer's own text. Exports before 2026-12-03 named ops 6 / 7 "player_name" / "team_name".
pub const TEXT_OPS: [&str; 3] = ["text", "brand_team", "brand_teammate"];

/// The font a text layer's font value picks (827E41C0): 2 futuraoverprint, 3 debug, else futuraheavy.
pub fn font_name(font: u32) -> &'static str {
    match font {
        2 => "futuraoverprint",
        3 => "debug",
        _ => "futuraheavy",
    }
}

/// What a layer needs from outside: the texture by name, the team logo, the text layers' strings and fonts.
pub trait Sources {
    fn texture(&self, name: &str) -> Option<Rgba>;
    fn team_logo(&self) -> Option<Rgba>;
    /// The string of a text op (`TEXT_OPS`); None or empty = nothing drawn (retail skips an empty string).
    fn text(&self, _op: &str) -> Option<String> {
        None
    }
    fn font(&self, _name: &str) -> Option<BitmapFont> {
        None
    }
}

/// Bilinear atlas sample (straight RGBA, 0..1).
fn sample(image: &Rgba, u: f32, v: f32) -> [f32; 4] {
    let x = (u - 0.5).clamp(0.0, (image.width - 1) as f32);
    let y = (v - 0.5).clamp(0.0, (image.height - 1) as f32);
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(image.width - 1), (y0 + 1).min(image.height - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let [a, b, c, d] = [image.px(x0, y0), image.px(x1, y0), image.px(x0, y1), image.px(x1, y1)];
    std::array::from_fn(|i| {
        let top = f32::from(a[i]) * (1.0 - fx) + f32::from(b[i]) * fx;
        let bottom = f32::from(c[i]) * (1.0 - fx) + f32::from(d[i]) * fx;
        (top * (1.0 - fy) + bottom * fy) / 255.0
    })
}

/// Draws `text` at the layer's origin, `height` frame pixels tall, tinted by the layer color. Align (827E41C0): 2 the
/// text ends at x (82807348: x - width), 3 it is centered on x (82806EA8: x - width / 2), else it starts at x. Glyph placement as
/// the APT text (apt_scene). The +0x34 value turns the text by that many degrees about its origin, y down
/// [inferred: the pivot and the direction; -90 runs the text upward].
fn draw_text(canvas: &mut Rgba, font: &BitmapFont, text: &str, layer: &Layer, scale: [f32; 2]) {
    if font.atlas.width == 0 || font.atlas.height == 0 {
        return;
    }
    let height = layer.rect[3];
    let (sx, sy) = (font.scale[0] * height, font.scale[1] * height);
    let glyph = |c: char| font.glyphs.get(&(c as u32)).or_else(|| font.glyphs.get(&65535));
    let width: f32 = text.chars().filter_map(glyph).map(|g| g.x_advance * sx).sum();
    let mut x = layer.rect[0] + font.offset[0] * sx - match layer.align {
        2 => width,
        3 => width * 0.5,
        _ => 0.0,
    };
    let y = layer.rect[1] + font.offset[1] * sy;
    let pivot = [layer.rect[0], layer.rect[1]];
    let (sin, cos) = layer.value.to_radians().sin_cos();
    let turn = |[px, py]: [f32; 2], sin: f32| {
        let [dx, dy] = [px - pivot[0], py - pivot[1]];
        [pivot[0] + dx * cos - dy * sin, pivot[1] + dx * sin + dy * cos]
    };
    for g in text.chars().filter_map(glyph) {
        let [x0, y0] = [x + g.x_offset * sx, y + (font.ascent - g.y_offset) * sy];
        let [x1, y1] = [x0 + g.width * sx, y0 + g.height * sy];
        x += g.x_advance * sx;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|c| turn(c, sin));
        let bound = |i: usize, s: f32, limit: u32, max: bool| {
            let v = corners.iter().map(|c| c[i]).fold(if max { f32::MIN } else { f32::MAX }, |a, b| if max { a.max(b) } else { a.min(b) });
            ((if max { v.ceil() } else { v.floor() }) * s).clamp(0.0, limit as f32) as u32
        };
        let [u0, v0, u1, v1] = g.atlas;
        for cy in bound(1, scale[1], canvas.height, false)..bound(1, scale[1], canvas.height, true) {
            for cx in bound(0, scale[0], canvas.width, false)..bound(0, scale[0], canvas.width, true) {
                let [fx, fy] = turn([(cx as f32 + 0.5) / scale[0], (cy as f32 + 0.5) / scale[1]], -sin);
                let (s, t) = ((fx - x0) / (x1 - x0), (fy - y0) / (y1 - y0));
                if !(0.0..1.0).contains(&s) || !(0.0..1.0).contains(&t) {
                    continue;
                }
                let p = sample(&font.atlas, u0 + (u1 - u0) * s, v0 + (v1 - v0) * t);
                canvas.blend(cx, cy, std::array::from_fn(|i| p[i] * layer.color[i]));
            }
        }
    }
}

/// The result and the layers it could not draw (for the log).
pub struct Composed {
    pub image: Rgba,
    pub skipped: Vec<String>,
}

fn pixel_rect(rect: [f32; 4], scale: [f32; 2], limit: [u32; 2]) -> [u32; 4] {
    let x0 = (rect[0] * scale[0]).round().clamp(0.0, limit[0] as f32) as u32;
    let y0 = (rect[1] * scale[1]).round().clamp(0.0, limit[1] as f32) as u32;
    let x1 = ((rect[0] + rect[2]) * scale[0]).round().clamp(0.0, limit[0] as f32) as u32;
    let y1 = ((rect[1] + rect[3]) * scale[1]).round().clamp(0.0, limit[1] as f32) as u32;
    [x0, y0, x1, y1]
}

/// skate_vita: a rect past the frame is cut, not squashed (a two page's art is 1080 x 1080 from the top of the 720 high
/// frame: its lower third runs off).
fn draw_image(canvas: &mut Rgba, image: &Rgba, rect: [f32; 4], scale: [f32; 2], tint: [f32; 4]) {
    let [x0, y0, x1, y1] = pixel_rect(rect, scale, [canvas.width, canvas.height]);
    let (left, top) = (rect[0] * scale[0], rect[1] * scale[1]);
    let (width, height) = (rect[2] * scale[0], rect[3] * scale[1]);
    if x1 <= x0 || y1 <= y0 || image.width == 0 || image.height == 0 {
        return;
    }
    let texel = |at: u32, from: f32, size: f32, texels: u32| (((at as f32 + 0.5 - from) / size * texels as f32).max(0.0) as u32).min(texels - 1);
    for y in y0..y1 {
        let v = texel(y, top, height, image.height);
        for x in x0..x1 {
            let p = image.px(texel(x, left, width, image.width), v);
            let src = std::array::from_fn(|c| f32::from(p[c]) / 255.0 * tint[c]);
            canvas.blend(x, y, src);
        }
    }
}

/// Composes `photo` with `layers` in order (827E2020): crop records the output rect, texture / team_logo draw an
/// image over their rect, rect fills its color, output_size sets the final size; then the output rect is cut out and
/// scaled to the output size (its own size without one).
pub fn compose(photo: &Rgba, layers: &[Layer], sources: &dyn Sources) -> Composed {
    let mut canvas = photo.clone();
    let limit = [photo.width, photo.height];
    let scale = [photo.width as f32 / FRAME[0], photo.height as f32 / FRAME[1]];
    let mut out_rect = [0, 0, photo.width, photo.height];
    let mut out_size = None;
    let mut skipped = Vec::new();
    for layer in layers {
        let at = pixel_rect(layer.rect, scale, limit);
        match layer.op.as_str() {
            "crop" => out_rect = at,
            "texture" => match sources.texture(&layer.texture) {
                Some(image) => draw_image(&mut canvas, &image, layer.rect, scale, layer.color),
                None => skipped.push(format!("texture {}", layer.texture)),
            },
            "team_logo" => match sources.team_logo() {
                Some(image) => draw_image(&mut canvas, &image, layer.rect, scale, layer.color),
                None => skipped.push("team_logo".into()),
            },
            "rect" => {
                for y in at[1]..at[3] {
                    for x in at[0]..at[2] {
                        canvas.blend(x, y, layer.color);
                    }
                }
            }
            op if TEXT_OPS.contains(&op) => {
                let text = sources.text(op).filter(|t| !t.is_empty());
                match (text, sources.font(font_name(layer.font))) {
                    (Some(text), Some(font)) => draw_text(&mut canvas, &font, &text, layer, scale),
                    (None, _) => skipped.push(format!("{op} (no text)")),
                    (_, None) => skipped.push(format!("{op} (font {})", font_name(layer.font))),
                }
            }
            "output_size" => out_size = Some([layer.rect[2].max(1.0) as u32, layer.rect[3].max(1.0) as u32]),
            other => skipped.push(other.to_string()),
        }
    }
    let [x0, y0, x1, y1] = out_rect;
    let (cw, ch) = (x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
    let [w, h] = out_size.unwrap_or([cw, ch]);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let sy = (y0 + y * ch / h).min(photo.height.saturating_sub(1));
        for x in 0..w {
            let sx = (x0 + x * cw / w).min(photo.width.saturating_sub(1));
            data.extend_from_slice(&canvas.px(sx, sy));
        }
    }
    Composed { image: Rgba { width: w, height: h, data }, skipped }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Option<Rgba>);
    impl Sources for Fixed {
        fn texture(&self, _: &str) -> Option<Rgba> {
            self.0.clone()
        }
        fn team_logo(&self) -> Option<Rgba> {
            None
        }
    }
    fn layer(op: &str, rect: [f32; 4], color: [f32; 4]) -> Layer {
        Layer { op: op.into(), rect, color, ..Default::default() }
    }
    fn solid(width: u32, height: u32, p: [u8; 4]) -> Rgba {
        Rgba { width, height, data: p.repeat((width * height) as usize) }
    }

    #[test]
    fn a_single_page_crops_to_its_window_and_draws_its_page_over_it() {
        // magazine_singlepage_*: op 1 crop 360,0 560x720, op 2 the page art over the same rect.
        let photo = solid(1280, 720, [10, 20, 30, 255]);
        let mut page = solid(2, 2, [0, 0, 0, 0]);
        page.data[0..4].copy_from_slice(&[255, 0, 0, 255]); // top-left opaque red, the rest see-through
        let got = compose(&photo, &[layer("crop", [360., 0., 560., 720.], [0.; 4]),
            layer("texture", [360., 0., 560., 720.], [1.; 4])], &Fixed(Some(page)));
        assert_eq!((got.image.width, got.image.height), (560, 720));
        assert_eq!(got.image.px(0, 0), [255, 0, 0, 255], "the page's opaque part covers the photo");
        assert_eq!(got.image.px(559, 719), [10, 20, 30, 255], "the window shows the photo");
        assert!(got.skipped.is_empty());
    }

    #[test]
    fn page_art_past_the_frame_is_cut_not_squashed() {
        // photo_dwtn_01: the two page art 100,0 1080x1080. Its rows: red, green, blue thirds; the frame ends after green.
        let art = Rgba { width: 1, height: 3, data: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255] };
        let got = compose(&solid(1280, 720, [9, 9, 9, 255]), &[layer("texture", [100., 0., 1080., 1080.], [1.; 4])], &Fixed(Some(art)));
        assert_eq!(got.image.px(600, 350), [255, 0, 0, 255]);
        assert_eq!(got.image.px(600, 370), [0, 255, 0, 255]);
        assert_eq!(got.image.px(600, 719), [0, 255, 0, 255]);
        assert_eq!(got.image.px(50, 719), [9, 9, 9, 255]);
    }

    #[test]
    fn rects_scale_with_the_photo_and_fill_their_color() {
        // billboard: op 3 white strip 0,553 1280x105 on a 640x360 photo lands at y 276..329.
        let photo = solid(640, 360, [0, 0, 0, 255]);
        let got = compose(&photo, &[layer("rect", [0., 553., 1280., 105.], [1., 1., 1., 1.])], &Fixed(None));
        assert_eq!(got.image.px(10, 300), [255, 255, 255, 255]);
        assert_eq!(got.image.px(10, 200), [0, 0, 0, 255]);
    }

    #[test]
    fn missing_sources_and_text_layers_are_reported_not_drawn() {
        let photo = solid(4, 4, [1, 2, 3, 255]);
        let got = compose(&photo, &[layer("texture", [0., 0., 1280., 720.], [1.; 4]),
            layer("brand_team", [0., 0., 10., 10.], [1.; 4]), layer("output_size", [0., 0., 2., 2.], [0.; 4])], &Fixed(None));
        assert_eq!(got.skipped.len(), 2);
        assert_eq!((got.image.width, got.image.height), (2, 2));
        assert_eq!(got.image.px(1, 1), [1, 2, 3, 255]);
    }

    struct Texts(BitmapFont);
    impl Sources for Texts {
        fn texture(&self, _: &str) -> Option<Rgba> {
            None
        }
        fn team_logo(&self) -> Option<Rgba> {
            None
        }
        fn text(&self, op: &str) -> Option<String> {
            Some(if op == "brand_team" { "II".into() } else { String::new() })
        }
        fn font(&self, name: &str) -> Option<BitmapFont> {
            (name == "futuraheavy").then(|| self.0.clone())
        }
    }

    #[test]
    fn a_text_layer_draws_its_string_in_its_color_from_the_left_edge_and_an_empty_one_draws_nothing() {
        // One white 4x4 glyph 'I', one font unit square, advancing two units.
        let g = GlyphBox { x_offset: 0.0, y_offset: 1.0, width: 1.0, height: 1.0, x_advance: 2.0, atlas: [0.0, 0.0, 4.0, 4.0] };
        let font = BitmapFont { atlas: solid(4, 4, [255; 4]), glyphs: [('I' as u32, g)].into(), scale: [1.0, 1.0],
            offset: [0.0, 0.0], ascent: 1.0 };
        let photo = solid(1280, 720, [0, 0, 0, 255]);
        let red = [1.0, 0.0, 0.0, 1.0];
        let mut team = layer("brand_team", [100., 200., 10., 10.], red);
        team.font = 1;
        let got = compose(&photo, &[team, layer("brand_teammate", [0., 0., 10., 10.], red)], &Texts(font));
        // Glyphs at x 100..110 and 120..130 (advance 20), y 200..210.
        assert_eq!(got.image.px(105, 205), [255, 0, 0, 255]);
        assert_eq!(got.image.px(125, 205), [255, 0, 0, 255]);
        assert_eq!(got.image.px(115, 205), [0, 0, 0, 255]);
        assert_eq!(got.image.px(105, 215), [0, 0, 0, 255]);
        assert_eq!(got.skipped, ["brand_teammate (no text)"]);
        // Turned -90 degrees about its origin, the same text runs upward from (100, 200): x 100..110, glyphs at
        // y 190..200 and 170..180.
        let mut up = layer("brand_team", [100., 200., 10., 10.], red);
        up.value = -90.0;
        let got = compose(&photo, &[up], &Texts(got_font()));
        assert_eq!(got.image.px(105, 195), [255, 0, 0, 255]);
        assert_eq!(got.image.px(105, 175), [255, 0, 0, 255]);
        assert_eq!(got.image.px(105, 185), [0, 0, 0, 255]);
        assert_eq!(got.image.px(105, 205), [0, 0, 0, 255]);
    }

    fn got_font() -> BitmapFont {
        let g = GlyphBox { x_offset: 0.0, y_offset: 1.0, width: 1.0, height: 1.0, x_advance: 2.0, atlas: [0.0, 0.0, 4.0, 4.0] };
        BitmapFont { atlas: solid(4, 4, [255; 4]), glyphs: [('I' as u32, g)].into(), scale: [1.0, 1.0], offset: [0.0, 0.0], ascent: 1.0 }
    }

    #[test]
    fn the_font_value_picks_retails_three_fonts() {
        assert_eq!([font_name(0), font_name(1), font_name(2), font_name(3)], ["futuraheavy", "futuraheavy", "futuraoverprint", "debug"]);
    }
}
