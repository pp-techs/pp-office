//! The first page of a text document. Sizes follow the editor's stylesheet
//! (`.doc-body` in `web/src/styles.css`); line breaking is simpler than a
//! browser's.

use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;

use image::DynamicImage;
use pp_office_text::model::{self, Block, Cell, Inline, Item, Layout, ListKind, Marks, PageSetup, TableLook};
use unicode_normalization::UnicodeNormalization;

use crate::canvas::{color, Canvas, Rgb, BLACK};
use crate::fonts::{self, Family, Font};

/// CSS pixels for a millimetre and for a point.
const MM: f32 = 96.0 / 25.4;
const PT: f32 = 4.0 / 3.0;
/// The editor's "1.15 lines": 1.15 of the font's own line, about 1.15 em.
const LINE_FACTOR: f32 = 1.15;
const LINK: Rgb = Rgb(0x11, 0x55, 0xcc);
const MUTED: Rgb = Rgb(0x6b, 0x72, 0x70);
const LINE: Rgb = Rgb(0xc4, 0xca, 0xc7);

/// Quotes, lists and tables inside each other are followed this far.
const MAX_DEPTH: usize = 12;
const MAX_COLUMNS: usize = 63;
const MAX_ROWS: usize = 400;
/// Tables inside tables are measured again at every level, so they stop sooner.
const MAX_TABLE_DEPTH: usize = 4;
/// Pictures decoded for one page, and how large each may be.
const MAX_PICTURES: usize = 12;
const MAX_PICTURE_SIDE: u32 = 12_000;
const MAX_PICTURE_MEMORY: u64 = 160 << 20;
/// What is kept of a decoded picture: no more than a thumbnail can show.
const KEPT_SIDE: u32 = 512;

/// A decoded picture: its own size, and its pixels shrunk.
pub(crate) struct Picture {
    width: f32,
    height: f32,
    pub(crate) pixels: DynamicImage,
}

/// How text looks before its own marks.
#[derive(Clone, Copy)]
struct Base {
    /// CSS pixels.
    size: f32,
    color: Rgb,
    bold: bool,
    italic: bool,
    strike: bool,
    family: Family,
    /// How many lists this is inside.
    list: usize,
}

const BODY: Base = Base { size: 11.0 * PT, color: BLACK, bold: false, italic: false, strike: false, family: Family::Sans, list: 0 };

/// A column of the page.
#[derive(Clone, Copy)]
struct Area {
    x: f32,
    w: f32,
    /// Nothing is drawn below this.
    bottom: f32,
}

#[derive(Clone, Copy)]
struct Look {
    font: Font,
    size: f32,
    color: Rgb,
    underline: bool,
    strike: bool,
    background: Option<Rgb>,
    /// How far above the baseline (super and subscript).
    rise: f32,
}

enum Piece {
    Word(String, Look),
    Space(String, Look),
    Picture(Option<Rc<Picture>>, f32, f32),
    Break,
}

impl Piece {
    fn width(&self) -> f32 {
        match self {
            Piece::Word(t, l) | Piece::Space(t, l) => fonts::width(l.font, t, l.size),
            Piece::Picture(_, w, _) => *w,
            Piece::Break => 0.0,
        }
    }
}

struct Page<'a> {
    canvas: Canvas,
    load: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    pictures: HashMap<String, Option<Rc<Picture>>>,
    headings: Vec<(u8, String)>,
}

pub fn draw(blocks: &[Block], setup: &PageSetup, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Canvas, String> {
    let (width, height) = (setup.width as f32 * MM, setup.height as f32 * MM);
    let mut canvas = Canvas::new(width, height)?;
    if let Some(c) = setup.color.as_deref().and_then(color) {
        canvas.fill(c);
    }
    let mut page = Page { canvas, load, pictures: HashMap::new(), headings: model::headings(blocks) };

    let margin = |mm: f64, of: f32| (mm as f32 * MM).clamp(0.0, of * 0.45);
    let (left, right) = (margin(setup.left, width), margin(setup.right, width));
    let (top, bottom) = (margin(setup.top, height), margin(setup.bottom, height));
    let area = Area { x: left, w: (width - left - right).max(1.0), bottom: height - bottom };
    page.flow(blocks, area, top, BODY, 0);

    let (header, footer) = if setup.first_page { (&setup.first_header, &setup.first_footer) } else { (&setup.header, &setup.footer) };
    page.flow(header, Area { bottom: height / 3.0, ..area }, (top * 0.5).min(48.0), BODY, 0);
    if !footer.is_empty() {
        let tall = page.measure(footer, Area { bottom: height / 3.0, ..area }, BODY, 0);
        let y = height - (bottom * 0.5).min(48.0) - tall;
        page.flow(footer, Area { bottom: height, ..area }, y, BODY, 0);
    }
    Ok(page.canvas)
}

fn heading_base(level: u8, base: Base) -> (Base, f32, f32) {
    let (size, before, after, shade) = match level {
        1 => (20.0, 20.0, 6.0, None),
        2 => (16.0, 18.0, 6.0, None),
        3 => (14.0, 16.0, 4.0, Some(Rgb(0x43, 0x43, 0x43))),
        4 => (12.0, 14.0, 4.0, Some(Rgb(0x66, 0x66, 0x66))),
        _ => (11.0, 12.0, 4.0, Some(Rgb(0x66, 0x66, 0x66))),
    };
    let out = Base { size: size * PT, color: shade.unwrap_or(base.color), italic: base.italic || level >= 6, ..base };
    (out, before * PT, after * PT)
}

impl Page<'_> {
    /// Lays blocks out from `y` down and returns where they end; `area.bottom`
    /// when the page is full.
    fn flow(&mut self, blocks: &[Block], area: Area, mut y: f32, base: Base, depth: usize) -> f32 {
        if depth > MAX_DEPTH {
            return y;
        }
        // The space between two blocks is the larger of what each asks for.
        let mut after = 0.0f32;
        for (i, block) in blocks.iter().enumerate() {
            let (before, next) = self.margins(block, base);
            let before = if i == 0 && matches!(block, Block::Heading { level: 1..=3, .. }) { 0.0 } else { before };
            y += after.max(before);
            after = next;
            if y >= area.bottom {
                return area.bottom;
            }
            match block {
                Block::Paragraph { align, layout, inlines } => y = self.paragraph(inlines, align.as_deref(), layout, area, y, base),
                Block::Heading { level, align, layout, inlines } => y = self.paragraph(inlines, align.as_deref(), layout, area, y, heading_base(*level, base).0),
                Block::List { kind, items } => y = self.list(*kind, items, area, y, base, depth),
                Block::Quote(inner) => {
                    let inside = Area { x: area.x + 17.0, w: (area.w - 17.0).max(1.0), ..area };
                    let end = self.flow(inner, inside, y, Base { color: Rgb(0x4a, 0x4f, 0x4d), ..base }, depth + 1);
                    self.canvas.rect(area.x, y, 3.0, end - y, LINE);
                    y = end;
                }
                Block::Code { text, .. } => y = self.code(text, area, y, base),
                Block::Rule => {
                    self.canvas.rect(area.x, y, area.w, 1.5, LINE);
                    y += 1.5;
                }
                Block::Image { src, width, height, .. } => {
                    let (picture, w, h) = self.picture(src, *width, *height, area.w);
                    // One that does not fit goes to the next page, unless no
                    // page could hold it.
                    if y + h > area.bottom && i > 0 && h < area.bottom * 0.8 {
                        return area.bottom;
                    }
                    self.show(picture.as_deref(), area.x, y, w, h.min(area.bottom - y), h);
                    y += h;
                }
                Block::Table { rows, look } if depth < MAX_TABLE_DEPTH => y = self.table(rows, look, area, y, base, depth),
                Block::Table { .. } => {}
                Block::PageBreak => return area.bottom,
                Block::Toc => y = self.contents(area, y, base),
                Block::Other(_) => {}
            }
        }
        (y + after).min(area.bottom)
    }

    fn margins(&self, block: &Block, base: Base) -> (f32, f32) {
        let own = |layout: &Layout, before: f32, after: f32| (layout.space_before.map_or(before, |v| v as f32 * PT), layout.space_after.map_or(after, |v| v as f32 * PT));
        match block {
            Block::Paragraph { layout, .. } => own(layout, 0.0, 0.0),
            Block::Heading { level, layout, .. } => {
                let (_, before, after) = heading_base(*level, base);
                own(layout, before, after)
            }
            Block::Quote(_) => (base.size * 0.6, base.size * 0.6),
            Block::Code { .. } => (base.size, base.size),
            Block::Rule => (base.size * 1.2, base.size * 1.2),
            Block::Image { .. } => (base.size * 0.4, base.size * 0.4),
            _ => (0.0, 0.0),
        }
    }

    /// How tall blocks would be.
    fn measure(&mut self, blocks: &[Block], area: Area, base: Base, depth: usize) -> f32 {
        let was = std::mem::replace(&mut self.canvas.muted, true);
        let end = self.flow(blocks, area, 0.0, base, depth);
        self.canvas.muted = was;
        end
    }

    fn look(marks: &Marks, base: Base) -> Look {
        let family = if marks.code { Family::Mono } else { marks.font_family.as_deref().map_or(base.family, Family::of) };
        let mut size = marks.font_size.map_or(base.size, |pt| pt.clamp(4, 200) as f32 * PT);
        let mut rise = 0.0;
        if marks.superscript || marks.subscript {
            rise = size * if marks.superscript { 0.35 } else { -0.15 };
            size *= 0.7;
        } else if marks.code {
            size *= 0.88;
        }
        let bold = marks.bold || marks.font_weight.map_or(base.bold, |w| w >= 600);
        let linked = marks.link.is_some();
        let highlight = marks.highlight.as_deref().and_then(color).or(marks.highlight_plain.then_some(Rgb(0xff, 0xf1, 0x76)));
        Look {
            font: Font { family, bold, italic: marks.italic || base.italic },
            size,
            color: marks.color.as_deref().and_then(color).unwrap_or(if linked { LINK } else { base.color }),
            underline: marks.underline || linked,
            strike: marks.strike || base.strike,
            background: highlight.or(marks.code.then_some(Rgb(0xf1, 0xf3, 0xf2))),
            rise,
        }
    }

    fn paragraph(&mut self, inlines: &[Inline], align: Option<&str>, layout: &Layout, area: Area, mut y: f32, base: Base) -> f32 {
        let pt = |v: Option<f64>| (v.unwrap_or(0.0) as f32 * PT).clamp(-area.w, area.w);
        let left = area.x + pt(layout.indent).max(0.0);
        let width = (area.x + area.w - left - pt(layout.indent_right).max(0.0)).max(20.0);
        let first = pt(layout.first_line);
        let spacing = layout.line_height.map_or(LINE_FACTOR, |v| (v as f32).clamp(0.5, 5.0)) * LINE_FACTOR;

        let mut line: Vec<Piece> = Vec::new();
        let mut used = 0.0f32;
        let mut indent = first;
        macro_rules! finish {
            ($last:expr) => {{
                y = self.line(&mut line, Area { x: left + indent, w: width - indent, ..area }, y, align, $last, base.size, spacing);
                #[allow(unused_assignments)]
                {
                    used = 0.0;
                    indent = 0.0;
                }
                if y >= area.bottom {
                    return area.bottom;
                }
            }};
        }
        for inline in inlines {
            let pieces = match inline {
                Inline::Text(text, marks) => words(text, Self::look(marks, base)),
                Inline::Break => vec![Piece::Break],
                // Only the first page is drawn, and how many there are is not worked out.
                Inline::PageNumber | Inline::PageCount => vec![Piece::Word("1".into(), Self::look(&Marks::default(), base))],
                Inline::Image { src, width: w, height: h, .. } => {
                    let (picture, w, h) = self.picture(src, *w, *h, width);
                    vec![Piece::Picture(picture, w, h)]
                }
            };
            for piece in pieces {
                if matches!(piece, Piece::Break) {
                    finish!(true);
                    continue;
                }
                let w = piece.width();
                let room = (width - indent).max(1.0);
                if matches!(piece, Piece::Space(..)) || used + w <= room {
                    used += w;
                    line.push(piece);
                    continue;
                }
                if !line.is_empty() {
                    finish!(false);
                }
                let room = (width - indent).max(1.0);
                match piece {
                    // A word longer than the line is cut where it must be.
                    Piece::Word(text, look) if w > room => {
                        let mut part = String::new();
                        let mut part_w = 0.0;
                        for ch in text.chars() {
                            let step = fonts::advance(look.font, ch, look.size);
                            if part_w + step > room && !part.is_empty() {
                                line.push(Piece::Word(std::mem::take(&mut part), look));
                                finish!(false);
                                part_w = 0.0;
                            }
                            part.push(ch);
                            part_w += step;
                        }
                        used = part_w;
                        line.push(Piece::Word(part, look));
                    }
                    piece => {
                        used = w;
                        line.push(piece);
                    }
                }
            }
        }
        finish!(true);
        y
    }

    /// Draws one line and empties it; returns where the next one starts.
    fn line(&mut self, line: &mut Vec<Piece>, area: Area, y: f32, align: Option<&str>, last: bool, size: f32, spacing: f32) -> f32 {
        let pieces = std::mem::take(line);
        let mut text_size = 0.0f32;
        let mut picture = 0.0f32;
        for p in &pieces {
            match p {
                Piece::Word(_, l) | Piece::Space(_, l) => text_size = text_size.max(l.size),
                Piece::Picture(_, _, h) => picture = picture.max(*h),
                Piece::Break => {}
            }
        }
        if text_size == 0.0 {
            text_size = size;
        }
        let height = (text_size * spacing).max(picture);
        if y + height > area.bottom + 1.0 && picture < area.bottom * 0.8 {
            return area.bottom;
        }
        // Arial's ascent and descent, with the spare room split above and below.
        let baseline = if picture > text_size * spacing { y + height - text_size * 0.25 } else { y + (height - text_size * 1.117) / 2.0 + text_size * 0.905 };

        let end = pieces.iter().rposition(|p| !matches!(p, Piece::Space(..))).map_or(0, |i| i + 1);
        let used: f32 = pieces[..end].iter().map(Piece::width).sum();
        let spare = (area.w - used).max(0.0);
        let mut x = area.x;
        let mut stretch = 0.0;
        match align {
            Some("center") => x += spare / 2.0,
            Some("right") => x += spare,
            Some("justify") if !last => {
                let gaps = pieces[..end].iter().filter(|p| matches!(p, Piece::Space(..))).count();
                if gaps > 0 {
                    stretch = spare / gaps as f32;
                }
            }
            _ => {}
        }
        for (i, p) in pieces.iter().enumerate() {
            let mut w = p.width();
            match p {
                Piece::Word(t, l) | Piece::Space(t, l) if i < end => {
                    if matches!(p, Piece::Space(..)) {
                        w += stretch;
                    }
                    if let Some(bg) = l.background {
                        self.canvas.rect(x, baseline - l.size * 0.9, w, l.size * 1.15, bg);
                    }
                    self.canvas.text(x, baseline - l.rise, t, l.font, l.size, l.color, None);
                    let thick = (l.size / 12.0).max(1.0);
                    if l.underline {
                        self.canvas.rect(x, baseline + l.size * 0.12, w, thick, l.color);
                    }
                    if l.strike {
                        self.canvas.rect(x, baseline - l.size * 0.28, w, thick, l.color);
                    }
                }
                Piece::Picture(picture, w, h) => self.show(picture.as_deref(), x, y + height - h, *w, *h, *h),
                _ => {}
            }
            x += w;
        }
        y + height
    }

    fn list(&mut self, kind: ListKind, items: &[Item], area: Area, mut y: f32, base: Base, depth: usize) -> f32 {
        let task = kind == ListKind::Task;
        let step = if task { 24.0 } else { 48.0 };
        for (i, item) in items.iter().enumerate() {
            let line = base.size * LINE_FACTOR * LINE_FACTOR;
            if y + line > area.bottom {
                return area.bottom;
            }
            let middle = y + line / 2.0;
            let marker_x = area.x + step - 20.0;
            let mut inside = Base { list: base.list + 1, ..base };
            match kind {
                ListKind::Bullet => match base.list % 3 {
                    0 => self.canvas.circle(marker_x, middle, base.size * 0.18, base.color, false),
                    1 => self.canvas.circle(marker_x, middle, base.size * 0.16, base.color, true),
                    _ => self.canvas.rect(marker_x - base.size * 0.17, middle - base.size * 0.17, base.size * 0.34, base.size * 0.34, base.color),
                },
                ListKind::Ordered(start) => {
                    let label = number(start.saturating_add(i as u32), base.list);
                    let font = Font { family: base.family, bold: base.bold, italic: base.italic };
                    self.canvas.text(area.x + step - 24.0, middle + base.size * 0.35, &label, font, base.size, base.color, None);
                }
                ListKind::Task => {
                    let side = base.size * 0.8;
                    let (bx, by) = (area.x + 3.0, middle - side / 2.0);
                    if item.checked {
                        self.canvas.rect(bx, by, side, side, LINK);
                        inside = Base { color: MUTED, strike: true, ..inside };
                    } else {
                        self.canvas.frame(bx, by, side, side, 1.5, MUTED);
                    }
                }
            }
            let column = Area { x: area.x + step, w: (area.w - step).max(1.0), ..area };
            y = self.flow(&item.blocks, column, y, inside, depth + 1);
        }
        y
    }

    fn code(&mut self, text: &str, area: Area, y: f32, base: Base) -> f32 {
        let size = base.size * 0.88;
        let font = Font { family: Family::Mono, bold: false, italic: false };
        let step = size * 1.35;
        let columns = (((area.w - 28.0) / fonts::advance(font, 'm', size)) as usize).max(1);
        let room = ((area.bottom - y - 20.0) / step).max(0.0) as usize;
        let mut lines: Vec<String> = Vec::new();
        for line in text.split('\n') {
            if lines.len() >= room {
                break;
            }
            let chars: Vec<char> = line.nfc().take(columns * room).collect();
            if chars.is_empty() {
                lines.push(String::new());
            }
            lines.extend(chars.chunks(columns).map(|c| c.iter().collect()));
        }
        lines.truncate(room);
        let height = (lines.len() as f32 * step + 20.0).min(area.bottom - y);
        self.canvas.rect(area.x, y, area.w, height, Rgb(0xf4, 0xf6, 0xf5));
        self.canvas.frame(area.x, y, area.w, height, 1.0, LINE);
        for (i, line) in lines.iter().enumerate() {
            self.canvas.text(area.x + 14.0, y + 10.0 + i as f32 * step + size, line, font, size, base.color, None);
        }
        y + height
    }

    fn contents(&mut self, area: Area, mut y: f32, base: Base) -> f32 {
        for (level, title) in self.headings.clone() {
            let indent = 24.0 * (level.clamp(1, 4) - 1) as f32;
            let inlines = [Inline::Text(title, Marks::default())];
            y = self.paragraph(&inlines, None, &Layout::default(), Area { x: area.x + indent, w: (area.w - indent).max(1.0), ..area }, y, base);
            if y >= area.bottom {
                break;
            }
        }
        y
    }

    fn table(&mut self, rows: &[Vec<Cell>], look: &TableLook, area: Area, y: f32, base: Base, depth: usize) -> f32 {
        // Where each cell sits, given the ones that reach down from above.
        let mut placed: Vec<(usize, usize, usize, usize, &Cell)> = Vec::new();
        let mut taken: Vec<usize> = vec![0; MAX_COLUMNS];
        let rows = &rows[..rows.len().min(MAX_ROWS)];
        let mut columns = 0;
        for (r, row) in rows.iter().enumerate() {
            let mut c = 0;
            for cell in row {
                while c < MAX_COLUMNS && taken[c] > r {
                    c += 1;
                }
                if c >= MAX_COLUMNS {
                    break;
                }
                let across = (cell.colspan.max(1) as usize).min(MAX_COLUMNS - c);
                let down = (cell.rowspan.max(1) as usize).min(rows.len() - r);
                taken[c..c + across].fill(r + down);
                placed.push((r, c, across, down, cell));
                c += across;
                columns = columns.max(c);
            }
        }
        if columns == 0 {
            return y;
        }

        let mut widths: Vec<Option<f32>> = vec![None; columns];
        for (_, c, across, _, cell) in &placed {
            if cell.width.len() == *across {
                for (k, w) in cell.width.iter().enumerate() {
                    widths[c + k] = Some((*w as f32).min(area.w));
                }
            }
        }
        let known: f32 = widths.iter().flatten().sum();
        let unknown = widths.iter().filter(|w| w.is_none()).count();
        let share = if unknown > 0 { ((area.w - known) / unknown as f32).max(24.0) } else { 0.0 };
        let mut widths: Vec<f32> = widths.into_iter().map(|w| w.unwrap_or(share)).collect();
        let total: f32 = widths.iter().sum();
        if total > area.w {
            widths.iter_mut().for_each(|w| *w *= area.w / total);
        }
        let lefts: Vec<f32> = widths.iter().scan(area.x, |x, w| Some(std::mem::replace(x, *x + w))).collect();

        let pad = 5.0 * PT;
        let inner = |c: usize, across: usize, bottom: f32| Area { x: lefts[c] + pad, w: (widths[c..c + across].iter().sum::<f32>() - 2.0 * pad).max(1.0), bottom };
        let cell_base = |cell: &Cell| Base { bold: base.bold || cell.header, ..base };

        // Row heights, as far down as the page goes.
        let empty = base.size * LINE_FACTOR * LINE_FACTOR + 2.0 * pad;
        let mut tops = vec![y];
        for r in 0..rows.len() {
            let top = tops[r];
            if top >= area.bottom {
                break;
            }
            let mut height = empty;
            for (_, c, across, _, cell) in placed.iter().filter(|p| p.0 == r && p.3 == 1) {
                let tall = self.measure(&cell.blocks, inner(*c, *across, area.bottom - top), cell_base(cell), depth + 1);
                height = height.max(tall + 2.0 * pad);
            }
            tops.push(top + height);
        }
        let shown = tops.len() - 1;

        let border = look.border_width.map_or(1.0, |w| w as f32) * PT;
        let line = look.border_color.as_deref().and_then(color).unwrap_or(BLACK);
        for (r, c, across, down, cell) in placed {
            if r >= shown {
                continue;
            }
            let (top, end) = (tops[r], tops[(r + down).min(shown)].min(area.bottom));
            let x = lefts[c];
            let w: f32 = widths[c..c + across].iter().sum();
            if let Some(bg) = cell.background.as_deref().and_then(color) {
                self.canvas.rect(x, top, w, end - top, bg);
            }
            if !look.borderless {
                self.canvas.frame(x, top, w + border, end - top + border, border, line);
            }
            let column = inner(c, across, end);
            let room = end - top - 2.0 * pad;
            let offset = match cell.valign.as_deref() {
                Some(v @ ("middle" | "bottom")) => {
                    let spare = (room - self.measure(&cell.blocks, Area { bottom: room, ..column }, cell_base(cell), depth + 1)).max(0.0);
                    if v == "middle" { spare / 2.0 } else { spare }
                }
                _ => 0.0,
            };
            self.flow(&cell.blocks, column, top + pad + offset, cell_base(cell), depth + 1);
        }
        tops[shown].min(area.bottom)
    }

    /// A picture and the size it is shown at: its own or the one set in the
    /// document, never wider than the column.
    fn picture(&mut self, src: &str, width: Option<u32>, height: Option<u32>, column: f32) -> (Option<Rc<Picture>>, f32, f32) {
        let picture = match self.pictures.get(src) {
            Some(p) => p.clone(),
            None if self.pictures.len() < MAX_PICTURES => {
                let p = (self.load)(src).and_then(decode).map(Rc::new);
                self.pictures.insert(src.to_string(), p.clone());
                p
            }
            None => None,
        };
        let natural = picture.as_ref().map(|p| (p.width, p.height));
        let (w, h) = match (width.map(|w| w as f32), height.map(|h| h as f32), natural) {
            (Some(w), Some(h), _) => (w, h),
            (Some(w), None, Some((nw, nh))) => (w, w * nh / nw),
            (None, Some(h), Some((nw, nh))) => (h * nw / nh, h),
            (None, None, Some(size)) => size,
            (w, h, None) => (w.unwrap_or(240.0), h.unwrap_or(160.0)),
        };
        let (w, h) = (w.clamp(1.0, 20_000.0), h.clamp(1.0, 20_000.0));
        let fit = (column / w).min(1.0);
        (picture, w * fit, h * fit)
    }

    /// Draws a picture, or a pale box for one that cannot be read. `visible`
    /// is how much of its height is on the page.
    fn show(&mut self, picture: Option<&Picture>, x: f32, y: f32, w: f32, visible: f32, h: f32) {
        match picture.map(|p| &p.pixels) {
            Some(p) if visible >= h - 0.5 => self.canvas.image(p, x, y, w, h),
            Some(p) => {
                let rows = ((p.height() as f32 * visible / h) as u32).clamp(1, p.height());
                self.canvas.image(&p.crop_imm(0, 0, p.width(), rows), x, y, w, visible);
            }
            None => self.canvas.rect(x, y, w, visible, Rgb(0xe8, 0xea, 0xed)),
        }
    }
}

pub(crate) fn decode(bytes: Vec<u8>) -> Option<Picture> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_SIDE);
    limits.max_alloc = Some(MAX_PICTURE_MEMORY);
    reader.limits(limits);
    let full = reader.decode().ok()?;
    let (width, height) = (full.width(), full.height());
    if width == 0 || height == 0 {
        return None;
    }
    let pixels = if width.max(height) > KEPT_SIDE { full.thumbnail(KEPT_SIDE, KEPT_SIDE) } else { full };
    Some(Picture { width: width as f32, height: height as f32, pixels })
}

/// A run of text as words and the spaces between them, in composed form so that
/// Vietnamese typed as letter plus accent finds one glyph.
fn words(text: &str, look: Look) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut space = false;
    let mut push = |word: &mut String, space: bool| {
        if !word.is_empty() {
            let text = std::mem::take(word);
            out.push(if space { Piece::Space(text, look) } else { Piece::Word(text, look) });
        }
    };
    // A no-break space joins; every other white space may end a line.
    for ch in text.nfc() {
        let is_space = ch.is_whitespace() && ch != '\u{a0}';
        if is_space != space {
            push(&mut word, space);
            space = is_space;
        }
        word.push(ch);
    }
    push(&mut word, space);
    out
}

/// A list number as the editor writes it: 1. then a. then i., by level.
fn number(n: u32, level: usize) -> String {
    match level % 3 {
        1 if n >= 1 => {
            let mut n = n;
            let mut letters = Vec::new();
            while n > 0 {
                n -= 1;
                letters.push((b'a' + (n % 26) as u8) as char);
                n /= 26;
            }
            format!("{}.", letters.iter().rev().collect::<String>())
        }
        2 if (1..4000).contains(&n) => {
            let mut n = n;
            let mut out = String::new();
            for (value, mark) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
                while n >= value {
                    out.push_str(mark);
                    n -= value;
                }
            }
            format!("{out}.")
        }
        _ => format!("{n}."),
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn list_numbers_change_shape_by_level() {
        assert_eq!((number(3, 0), number(28, 1), number(14, 2), number(2, 3)), ("3.".into(), "ab.".into(), "xiv.".into(), "2.".into()));
    }
}
