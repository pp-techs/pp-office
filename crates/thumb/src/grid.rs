//! The top left corner of a workbook's first visible sheet, drawn the way the
//! editor's grid draws it (`web/src/grid/render.ts`), without row and column
//! headers.

use std::collections::{HashMap, HashSet};

use pp_office_core::view::{DEFAULT_COL_WIDTH, DEFAULT_FONT, DEFAULT_FONT_SIZE, DEFAULT_ROW_HEIGHT};
use pp_office_core::{Doc, Rect};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::canvas::{color, Canvas, Rgb, WHITE};
use crate::fonts::{self, Family, Font};

/// How much of the sheet is shown, in CSS pixels: about five columns and
/// eighteen rows, at half size.
const WIDTH: f32 = 512.0;
const HEIGHT: f32 = 384.0;
const GRID: Rgb = Rgb(0xe1, 0xe3, 0xe6);
const TEXT: Rgb = Rgb(0x1f, 0x1f, 0x1f);
const LINK: Rgb = Rgb(0x11, 0x55, 0xcc);
const PAD: f32 = 3.0;
const LINE_HEIGHT: f32 = 1.2;
/// Lines looked at to fill the view, however many of them are hidden or thin.
const MAX_LINES: i32 = 2000;
/// A cell holds up to 32 thousand characters; the view fits a few hundred.
const MAX_TEXT: usize = 600;

/// Where the rows or the columns in view start, and how large each is.
struct Axis {
    /// `(start, size)` of lines 1, 2, …
    lines: Vec<(f32, f32)>,
}

impl Axis {
    fn new(extent: f32, size: impl Fn(i32) -> f32) -> Axis {
        let mut lines = Vec::new();
        let mut at = 0.0;
        for n in 1..=MAX_LINES {
            if at >= extent {
                break;
            }
            let s = size(n).clamp(0.0, 4000.0);
            lines.push((at, s));
            at += s;
        }
        Axis { lines }
    }
    fn last(&self) -> i32 {
        self.lines.len() as i32
    }
    /// Start and size of the lines `from..=to`; those past the view add nothing.
    fn span(&self, from: i32, to: i32) -> Option<(f32, f32)> {
        let start = self.lines.get(usize::try_from(from - 1).ok()?)?.0;
        let end = self.lines[(to.min(self.last()) - 1).max(0) as usize];
        Some((start, end.0 + end.1 - start))
    }
}

struct Cell<'a> {
    r: i32,
    c: i32,
    text: &'a str,
    kind: &'a str,
    style: &'a Value,
    extra: &'a Value,
}

fn int(v: &Value) -> i32 {
    v.as_i64().unwrap_or(0).clamp(0, i32::MAX as i64) as i32
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn paint(v: &Value) -> Option<Rgb> {
    v.as_str().and_then(color)
}

fn font_of(st: &Value) -> (Font, f32) {
    let name = st["fn"].as_str().unwrap_or(DEFAULT_FONT);
    let size = st["sz"].as_f64().unwrap_or(DEFAULT_FONT_SIZE as f64) as f32;
    let font = Font { family: Family::of(name), bold: st["b"] == 1, italic: st["i"] == 1 };
    (font, size.clamp(1.0, 200.0) * 4.0 / 3.0)
}

fn wrap(text: &str, font: Font, px: f32, width: f32, most: usize) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut used = 0.0;
        for word in para.split_inclusive(' ') {
            let w = fonts::width(font, word, px);
            if used + fonts::width(font, word.trim_end(), px) > width && !line.is_empty() {
                out.push(line.trim_end().to_string());
                line = String::new();
                used = 0.0;
            }
            if w <= width {
                line.push_str(word);
                used += w;
                continue;
            }
            // A word longer than the cell is broken where it must be.
            for ch in word.chars() {
                let step = fonts::advance(font, ch, px);
                if used + step > width && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    used = 0.0;
                }
                line.push(ch);
                used += step;
            }
        }
        out.push(line.trim_end().to_string());
        if out.len() >= most {
            break;
        }
    }
    out.truncate(most);
    out
}

pub fn draw(doc: &Doc) -> Result<Canvas, String> {
    let mut canvas = Canvas::new(WIDTH, HEIGHT)?;
    let sheets = doc.sheets_json();
    let sheets = list(&sheets["sheets"]);
    let sheet = sheets.iter().find(|s| s["hidden"] != true).or(sheets.first()).ok_or("the workbook has no sheet")?;
    let id = sheet["id"].as_u64().ok_or("the sheet has no id")? as u32;
    let layout = doc.layout_json(id);

    let col_runs = list(&layout["cols"]);
    let cols = Axis::new(WIDTH, |c| match col_runs.iter().find(|r| int(&r[0]) <= c && c <= int(&r[1])) {
        Some(r) if r[3] == true => 0.0,
        Some(r) => r[2].as_f64().unwrap_or(DEFAULT_COL_WIDTH) as f32,
        None => DEFAULT_COL_WIDTH as f32,
    });
    let row_sizes: HashMap<i32, f32> = list(&layout["rows"])
        .iter()
        .map(|r| (int(&r[0]), if r[2] == true { 0.0 } else { r[1].as_f64().unwrap_or(DEFAULT_ROW_HEIGHT) as f32 }))
        .collect();
    let rows = Axis::new(HEIGHT, |r| row_sizes.get(&r).copied().unwrap_or(DEFAULT_ROW_HEIGHT as f32));
    let (last_row, last_col) = (rows.last(), cols.last());

    let view = doc.viewport_json(id, &Rect { r1: 1, c1: 1, r2: last_row, c2: last_col });
    let styles = list(&view["styles"]);
    let none = Value::Null;
    let style = |sid: &Value| styles.get(int(sid) as usize).unwrap_or(&none);
    let cells: Vec<Cell> = list(&view["cells"])
        .iter()
        .map(|v| Cell { r: int(&v[0]), c: int(&v[1]), text: v[2].as_str().unwrap_or(""), kind: v[3].as_str().unwrap_or("s"), style: style(&v[4]), extra: &v[5] })
        .collect();

    // Merged areas that reach into the view, and every cell in view they cover.
    let mut covered: HashMap<(i32, i32), [i32; 4]> = HashMap::new();
    let mut merges: Vec<[i32; 4]> = Vec::new();
    for m in list(&layout["merges"]) {
        let m = [int(&m[0]), int(&m[1]), int(&m[2]), int(&m[3])];
        if m[0] > last_row || m[1] > last_col || m[0] < 1 || m[1] < 1 {
            continue;
        }
        merges.push(m);
        for r in m[0]..=m[2].min(last_row) {
            for c in m[1]..=m[3].min(last_col) {
                covered.insert((r, c), m);
            }
        }
    }
    let box_of = |r: i32, c: i32| -> Option<(f32, f32, f32, f32)> {
        let [r1, c1, r2, c2] = covered.get(&(r, c)).copied().unwrap_or([r, c, r, c]);
        let (x, w) = cols.span(c1, c2)?;
        let (y, h) = rows.span(r1, r2)?;
        (w > 0.0 && h > 0.0).then_some((x, y, w, h))
    };
    // The cells under a merge that are not its first show nothing.
    let hidden = |r: i32, c: i32| covered.get(&(r, c)).is_some_and(|m| (m[0], m[1]) != (r, c));

    // Fills of whole columns and rows.
    for run in list(&view["colStyles"]) {
        if let (Some(bg), Some((x, w))) = (paint(&style(&run[2])["bg"]), cols.span(int(&run[0]).max(1), int(&run[1]))) {
            canvas.rect(x, 0.0, w, HEIGHT, bg);
        }
    }
    for run in list(&view["rowStyles"]) {
        if let (Some(bg), Some((y, h))) = (paint(&style(&run[1])["bg"]), rows.span(int(&run[0]), int(&run[0]))) {
            canvas.rect(0.0, y, WIDTH, h, bg);
        }
    }
    let gridlines = layout["gridlines"] != false;
    if gridlines {
        for (x, w) in cols.lines.iter().filter(|l| l.1 > 0.0) {
            canvas.rule((x + w, 0.0), (x + w, HEIGHT), 1.0, GRID);
        }
        for (y, h) in rows.lines.iter().filter(|l| l.1 > 0.0) {
            canvas.rule((0.0, y + h), (WIDTH, y + h), 1.0, GRID);
        }
    }
    for m in &merges {
        if let Some((x, y, w, h)) = box_of(m[0], m[1]) {
            canvas.rect(x, y, w - 2.0, h - 2.0, WHITE);
        }
    }
    for cell in cells.iter().filter(|c| !hidden(c.r, c.c)) {
        if let (Some(bg), Some((x, y, w, h))) = (paint(&cell.style["bg"]), box_of(cell.r, cell.c)) {
            canvas.rect(x, y, w, h, bg);
        }
    }

    let checkboxes: Vec<[i32; 4]> = list(&doc.extras_json(Some(id)))
        .iter()
        .filter(|e| e["kind"] == "validation" && e["value"]["type"] == "checkbox")
        .map(|e| {
            let r = &e["value"]["rect"];
            [int(&r["r1"]), int(&r["c1"]), int(&r["r2"]), int(&r["c2"])]
        })
        .collect();
    let links: HashSet<(i32, i32)> = list(&view["links"]).iter().map(|l| (int(&l[0]), int(&l[1]))).collect();
    let filled: HashSet<(i32, i32)> = cells.iter().filter(|c| !c.text.is_empty()).map(|c| (c.r, c.c)).collect();
    let free = |r: i32, c: i32| !filled.contains(&(r, c)) && !covered.contains_key(&(r, c));

    for cell in cells.iter().filter(|c| !hidden(c.r, c.c)) {
        let Some((x, y, w, h)) = box_of(cell.r, cell.c) else { continue };
        let st = cell.style;
        let bar = &cell.extra["bar"];
        if bar.is_object() {
            let inner = w - 4.0;
            let axis = x + 2.0 + inner * bar["axis"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            let value = bar["v"].as_f64().unwrap_or(0.0).clamp(-1.0, 1.0) as f32;
            let len = inner * value;
            let tint = paint(&bar[if value < 0.0 { "neg" } else { "color" }]).unwrap_or(Rgb(0x63, 0xa4, 0xf7));
            canvas.rect_alpha(if len >= 0.0 { axis } else { axis + len }, y + 2.0, len.abs(), h - 5.0, tint, 0.55);
            if bar["show"] == false {
                continue;
            }
        }
        if checkboxes.iter().any(|b| cell.r >= b[0] && cell.c >= b[1] && cell.r <= b[2] && cell.c <= b[3]) && (cell.kind == "b" || cell.text.is_empty()) {
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            if cell.text.eq_ignore_ascii_case("true") {
                canvas.rect(cx - 7.0, cy - 7.0, 14.0, 14.0, Rgb(0x18, 0x80, 0x38));
            } else {
                canvas.frame(cx - 7.0, cy - 7.0, 14.0, 14.0, 2.0, Rgb(0x5f, 0x63, 0x68));
            }
            continue;
        }
        let icon = &cell.extra["icon"];
        if icon.is_object() {
            canvas.circle(x + PAD + 6.0, y + h / 2.0, 5.0, paint(&icon["color"]).unwrap_or(Rgb(0x5f, 0x63, 0x68)), false);
            if icon["show"] == false {
                continue;
            }
        }
        if cell.text.is_empty() {
            continue;
        }

        let (font, px) = font_of(st);
        let line_height = (px * LINE_HEIGHT).round();
        let link = links.contains(&(cell.r, cell.c));
        let ink = paint(&st["fc"]).unwrap_or(if link { LINK } else { TEXT });
        let mut align = st["ha"].as_str().unwrap_or(match cell.kind {
            "n" => "r",
            "s" => "l",
            _ => "c",
        });
        let left = PAD + if icon.is_object() { 16.0 } else { 0.0 };
        let room = w - left - PAD;
        let text: String = cell.text.nfc().take(MAX_TEXT).collect();
        let most = (h / line_height).ceil().max(1.0) as usize;
        let mut clip = (x, x + w);
        let mut lines: Vec<String>;
        if st["wr"] == 1 {
            lines = wrap(&text, font, px, room.max(8.0), most);
        } else {
            lines = text.split('\n').take(most).map(str::to_string).collect();
            let wide = lines.iter().map(|l| fonts::width(font, l, px)).fold(0.0, f32::max);
            if wide > room {
                if cell.kind == "n" {
                    // A number that does not fit is never shown cut.
                    let n = (room / fonts::advance(font, '#', px)).floor().max(1.0) as usize;
                    lines = vec!["#".repeat(n)];
                    align = "l";
                } else if cell.kind == "s" && !covered.contains_key(&(cell.r, cell.c)) && !icon.is_object() {
                    // Text runs over the empty cells beside it.
                    let need = wide - room;
                    let (to_left, to_right) = match align {
                        "l" => (0.0, need),
                        "r" => (need, 0.0),
                        _ => (need / 2.0, need / 2.0),
                    };
                    let (mut c, mut got) = (cell.c, 0.0);
                    while got < to_right && c < last_col && free(cell.r, c + 1) {
                        c += 1;
                        got += cols.lines[(c - 1) as usize].1;
                    }
                    clip.1 += got;
                    let (mut c, mut got) = (cell.c, 0.0);
                    while got < to_left && c > 1 && free(cell.r, c - 1) {
                        c -= 1;
                        got += cols.lines[(c - 1) as usize].1;
                    }
                    clip.0 -= got;
                    // The gridlines the text crosses are taken out.
                    let bg = paint(&st["bg"]).unwrap_or(WHITE);
                    if clip.0 < x {
                        canvas.rect(clip.0, y, x - clip.0, h - 2.0, bg);
                    }
                    if clip.1 > x + w {
                        canvas.rect(x + w - 2.0, y, clip.1 - x - w, h - 2.0, bg);
                    }
                }
            }
        }

        let total = lines.len() as f32 * line_height;
        let top = match st["va"].as_str() {
            _ if total > h => y + 1.0,
            Some("t") => y + 2.0,
            Some("m") => y + (h - total) / 2.0,
            _ => y + h - total - 2.0,
        };
        for (i, line) in lines.iter().enumerate() {
            let middle = top + i as f32 * line_height + line_height / 2.0;
            if middle > y + h {
                break;
            }
            let lw = fonts::width(font, line, px);
            let tx = match align {
                "l" => x + left,
                "r" => x + w - PAD - lw,
                _ => x + left + (room - lw) / 2.0,
            };
            canvas.text(tx, middle + px * 0.36, line, font, px, ink, Some(clip));
            let (from, to) = (tx.max(clip.0), (tx + lw).min(clip.1));
            let thick = (px / 14.0).max(1.0);
            if st["u"] == 1 || link {
                canvas.rect(from, middle + px * 0.5, to - from, thick, ink);
            }
            if st["st"] == 1 {
                canvas.rect(from, middle, to - from, thick, ink);
            }
        }
    }

    // Borders last, over text and gridlines.
    for cell in &cells {
        let st = cell.style;
        let Some((x, w)) = cols.span(cell.c, cell.c) else { continue };
        let Some((y, h)) = rows.span(cell.r, cell.r) else { continue };
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        // Inside a merged area only the edges on its outline are drawn.
        let m = covered.get(&(cell.r, cell.c)).copied().unwrap_or([cell.r, cell.c, cell.r, cell.c]);
        for (key, on_outline, from, to) in [
            ("bt", cell.r == m[0], (x, y), (x + w, y)),
            ("bb", cell.r == m[2], (x, y + h), (x + w, y + h)),
            ("bl", cell.c == m[1], (x, y), (x, y + h)),
            ("br", cell.c == m[3], (x + w, y), (x + w, y + h)),
        ] {
            let spec = &st[key];
            if !on_outline || !spec.is_array() {
                continue;
            }
            let weight = match spec[0].as_str() {
                Some("thick") => 2.0,
                _ => 1.0,
            };
            canvas.rule(from, to, weight, paint(&spec[1]).unwrap_or(Rgb(0, 0, 0)));
        }
    }
    Ok(canvas)
}
