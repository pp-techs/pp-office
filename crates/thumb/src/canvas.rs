//! A picture being drawn. Coordinates are the editor's CSS pixels; the canvas
//! shrinks them to the size of the thumbnail.

use tiny_skia::{Color, FillRule, IntSize, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};

use crate::fonts::{self, Font};
use crate::EDGE;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const WHITE: Rgb = Rgb(255, 255, 255);
pub const BLACK: Rgb = Rgb(0, 0, 0);

/// A `#rrggbb` or `#rgb` colour.
pub fn color(s: &str) -> Option<Rgb> {
    let hex = pp_office_text::model::hex_color(s)?;
    let n = u32::from_str_radix(&hex[1..], 16).ok()?;
    Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// Glyphs drawn at most: far more than a thumbnail can show, and few enough
/// that a document made to be slow to draw is not.
const MAX_GLYPHS: usize = 40_000;

pub struct Canvas {
    pixmap: Pixmap,
    /// Thumbnail pixels for one CSS pixel.
    pub scale: f32,
    /// While set nothing is drawn: layout is being measured.
    pub muted: bool,
    glyphs: usize,
}

fn paint(c: Rgb, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(c.0, c.1, c.2, (alpha * 255.0) as u8));
    p.anti_alias = true;
    p
}

struct Outline(PathBuilder);

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

impl Canvas {
    /// A white canvas for something `width` by `height` CSS pixels, its long
    /// edge `EDGE` pixels.
    pub fn new(width: f32, height: f32) -> Result<Canvas, String> {
        let scale = EDGE as f32 / width.max(height);
        let side = |v: f32| ((v * scale).round() as u32).clamp(1, EDGE);
        let mut pixmap = Pixmap::new(side(width), side(height)).ok_or("cannot make a picture of this size")?;
        pixmap.fill(Color::WHITE);
        Ok(Canvas { pixmap, scale, muted: false, glyphs: 0 })
    }

    fn transform(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    fn path(&mut self, path: &Path, c: Rgb, alpha: f32) {
        let t = self.transform();
        self.pixmap.fill_path(path, &paint(c, alpha), FillRule::Winding, t, None);
    }

    pub fn fill(&mut self, c: Rgb) {
        if !self.muted {
            self.pixmap.fill(Color::from_rgba8(c.0, c.1, c.2, 255));
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        self.rect_alpha(x, y, w, h, c, 1.0);
    }

    pub fn rect_alpha(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, alpha: f32) {
        if self.muted {
            return;
        }
        let t = self.transform();
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            self.pixmap.fill_rect(r, &paint(c, alpha), t, None);
        }
    }

    /// A line across or down, snapped to whole thumbnail pixels so that thin
    /// rules stay even. `weight` is in thumbnail pixels.
    pub fn rule(&mut self, from: (f32, f32), to: (f32, f32), weight: f32, c: Rgb) {
        if self.muted {
            return;
        }
        let s = self.scale;
        let weight = weight.round().max(1.0);
        let (x1, y1, x2, y2) = ((from.0 * s).round(), (from.1 * s).round(), (to.0 * s).round(), (to.1 * s).round());
        let (w, h) = if y1 == y2 { (x2 - x1, weight) } else { (weight, y2 - y1) };
        // The line at a cell's far edge is its last pixel, not the next one's first.
        if let Some(r) = Rect::from_xywh((x1 - if y1 == y2 { 0.0 } else { 1.0 }).max(0.0), (y1 - if y1 == y2 { 1.0 } else { 0.0 }).max(0.0), w, h) {
            let mut p = paint(c, 1.0);
            p.anti_alias = false;
            self.pixmap.fill_rect(r, &p, Transform::identity(), None);
        }
    }

    /// The outline of a box, `width` CSS pixels wide.
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, width: f32, c: Rgb) {
        self.rect(x, y, w, width, c);
        self.rect(x, y + h - width, w, width, c);
        self.rect(x, y, width, h, c);
        self.rect(x + w - width, y, width, h, c);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, hollow: bool) {
        if self.muted {
            return;
        }
        let Some(path) = PathBuilder::from_circle(cx, cy, r) else { return };
        if hollow {
            let t = self.transform();
            self.pixmap.stroke_path(&path, &paint(c, 1.0), &Stroke { width: r * 0.5, ..Stroke::default() }, t, None);
        } else {
            self.path(&path, c, 1.0);
        }
    }

    /// Draws text with its baseline at `y`, leaving out what falls outside
    /// `clip` (left and right edges). Returns the width of all of it.
    pub fn text(&mut self, x: f32, y: f32, text: &str, font: Font, px: f32, c: Rgb, clip: Option<(f32, f32)>) -> f32 {
        let mut pen = x;
        for ch in text.chars() {
            let step = fonts::advance(font, ch, px);
            let seen = clip.is_none_or(|(l, r)| pen + step * 0.5 >= l && pen + step * 0.5 <= r);
            let on_canvas = pen < self.pixmap.width() as f32 / self.scale && pen + step > 0.0;
            if !self.muted && seen && on_canvas && !ch.is_whitespace() && !fonts::invisible(ch) && self.glyphs < MAX_GLYPHS {
                self.glyphs += 1;
                self.glyph(pen, y, ch, font, px, c);
            }
            pen += step;
        }
        pen - x
    }

    fn glyph(&mut self, x: f32, y: f32, ch: char, font: Font, px: f32, c: Rgb) {
        let Some((face, id)) = fonts::glyph(font, ch) else {
            let w = fonts::advance(font, ch, px);
            self.rect_alpha(x + w * 0.1, y - px * 0.7, w * 0.8, px * 0.7, c, 0.35);
            return;
        };
        let mut outline = Outline(PathBuilder::new());
        if face.outline_glyph(id, &mut outline).is_none() {
            return;
        }
        let Some(path) = outline.0.finish() else { return };
        let unit = px / face.units_per_em() as f32;
        let slant = if font.italic { 0.2 * unit } else { 0.0 };
        // Font units go up, the page goes down.
        let place = Transform::from_row(unit, 0.0, slant, -unit, x, y);
        let t = place.post_scale(self.scale, self.scale);
        self.pixmap.fill_path(&path, &paint(c, 1.0), FillRule::Winding, t, None);
        // Letters a few pixels tall come out pale: thicken them a little.
        let size = px * self.scale;
        if size < 7.0 {
            if let Some(thick) = path.clone().transform(t) {
                self.pixmap.stroke_path(&thick, &paint(c, 0.6), &Stroke { width: 0.12, ..Stroke::default() }, Transform::identity(), None);
            }
        }
    }

    /// Draws a picture into the box.
    pub fn image(&mut self, picture: &image::DynamicImage, x: f32, y: f32, w: f32, h: f32) {
        if self.muted {
            return;
        }
        let side = |v: f32| ((v * self.scale).round() as u32).clamp(1, EDGE * 2);
        let (pw, ph) = (side(w), side(h));
        // Shrunk first: sampling a large photo at this size would be noise.
        let small = picture.thumbnail_exact(pw, ph).into_rgba8();
        let mut data = small.into_raw();
        for p in data.chunks_exact_mut(4) {
            let a = p[3] as u16;
            for v in &mut p[..3] {
                *v = (*v as u16 * a / 255) as u8;
            }
        }
        let Some(pixmap) = IntSize::from_wh(pw, ph).and_then(|size| Pixmap::from_vec(data, size)) else { return };
        let at = |v: f32| (v * self.scale).round() as i32;
        self.pixmap.draw_pixmap(at(x), at(y), pixmap.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }

    pub fn png(self) -> Result<Vec<u8>, String> {
        self.pixmap.encode_png().map_err(|e| e.to_string())
    }
}
