//! `.docx` import and export. The native document is the source of truth;
//! this is interchange, and fidelity with Word is not the goal. Whatever is
//! not carried is counted in a [`Report`] instead of vanishing silently.

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};

use roxmltree::{Document, Node};
use zip::write::SimpleFileOptions;

use crate::docx_comments;
use crate::edit::Thread;
use crate::model::{hex_color, normalize, Block, Cell, Inline, Item, Layout, ListKind, Marks, PageSetup, TableLook, WEIGHTED_FONTS, WEIGHT_NAMES};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const REL_LINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";

/// Limits for reading a package someone uploaded.
const MAX_PART: u64 = 32 << 20;
const MAX_IMAGE: u64 = 8 << 20;
const MAX_IMAGES_TOTAL: u64 = 40 << 20;
const MAX_ENTRIES: usize = 5000;

macro_rules! left {
    ($($name:ident => $words:literal,)*) => {
        /// What an import or export can leave out. The editor words each one
        /// (`web/src/text/report.ts`), checked through `tests/fixtures/report.json`.
        #[derive(Debug, Clone, Copy)]
        pub enum Left {
            $($name,)*
        }

        impl Left {
            pub const ALL: &'static [Left] = &[$(Left::$name,)*];

            pub fn words(self) -> &'static str {
                match self {
                    $(Left::$name => $words,)*
                }
            }
        }
    };
}

left! {
    LostComment => "comments on text that is gone",
    CommentWithoutText => "comments over no text of their own (kept without it)",
    WebpImage => "images in a format .docx does not take (WebP)",
    RemoteImage => "images from other sites (kept as links)",
    Footnote => "footnotes",
    Endnote => "endnotes",
    ColumnBreak => "column breaks",
    Equation => "equations",
    TextBox => "text boxes",
    Drawing => "drawings and shapes",
    TrackedDeletion => "tracked deletions (left out)",
    TrackedInsertion => "tracked insertions (kept as ordinary text)",
    NestedTable => "tables inside tables (kept as text)",
    UnshownImage => "images in a format the editor does not show (EMF, WMF, TIFF)",
    ImagesTooLarge => "images over the 40 MB total",
    UnreadImage => "images that could not be read",
    UnstoredImage => "images that could not be stored",
    PageCount => "total page counts (kept as text)",
}

/// What a conversion did not carry, by kind, with counts.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Report(pub BTreeMap<String, usize>);

impl Report {
    pub fn add(&mut self, what: Left) {
        self.count(what.words().to_string());
    }
    /// An element of a `.docx` there is no name for here.
    fn add_unsupported(&mut self, element: &str) {
        self.count(format!("unsupported content ({element})"));
    }
    fn count(&mut self, what: String) {
        *self.0.entry(what).or_default() += 1;
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// An image the document refers to, as bytes.
pub struct Image {
    pub mime: String,
    pub bytes: Vec<u8>,
}

// =====================================================================
// Export
// =====================================================================

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Pixel size from the image header (PNG, JPEG, GIF).
fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() > 24 && bytes.starts_with(b"\x89PNG") {
        let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some((w, h));
    }
    if bytes.len() > 10 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Some((u16::from_le_bytes([bytes[6], bytes[7]]) as u32, u16::from_le_bytes([bytes[8], bytes[9]]) as u32));
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xff {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            // Start-of-frame markers carry the size.
            if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Some((w, h));
            }
            i += 2 + len;
        }
    }
    None
}

struct Writer<'a> {
    body: String,
    rels: Vec<(String, String, String, bool)>, // id, type, target, external
    media: Vec<(String, Vec<u8>)>,
    /// Numbering instances: (abstract id, start).
    nums: Vec<(u32, Option<u32>)>,
    image: &'a dyn Fn(&str) -> Option<Image>,
    report: Report,
    next_pic: u32,
    /// Page width inside the margins, in EMU.
    text_width: u64,
    /// The headings a table of contents lists.
    toc: Vec<(u8, String)>,
}

const EMU_PER_MM: f64 = 36_000.0;
const TWIPS_PER_MM: f64 = 56.692_913;

/// Paragraph properties in the order the schema wants them.
fn ppr(style: Option<&str>, num: Option<(u32, usize)>, layout: &Layout, indent: u32, align: &Option<String>) -> String {
    let mut p = String::new();
    if let Some(s) = style {
        p.push_str(&format!("<w:pStyle w:val=\"{s}\"/>"));
    }
    if let Some((level, id)) = num {
        p.push_str(&format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{id}\"/></w:numPr>"));
    }
    let mut spacing = String::new();
    if let Some(v) = layout.space_before {
        spacing.push_str(&format!(" w:before=\"{}\"", (v * 20.0).round() as i64));
    }
    if let Some(v) = layout.space_after {
        spacing.push_str(&format!(" w:after=\"{}\"", (v * 20.0).round() as i64));
    }
    if let Some(v) = layout.line_height {
        spacing.push_str(&format!(" w:line=\"{}\" w:lineRule=\"auto\"", (v * 240.0).round() as i64));
    }
    if !spacing.is_empty() {
        p.push_str(&format!("<w:spacing{spacing}/>"));
    }
    let tw = |v: f64| (v * 20.0).round() as i64;
    let left = indent as i64 + layout.indent.map(tw).unwrap_or(0);
    let mut ind = String::new();
    if left > 0 {
        ind.push_str(&format!(" w:left=\"{left}\""));
    }
    if let Some(v) = layout.indent_right {
        ind.push_str(&format!(" w:right=\"{}\"", tw(v)));
    }
    match layout.first_line.map(tw) {
        Some(v) if v > 0 => ind.push_str(&format!(" w:firstLine=\"{v}\"")),
        Some(v) if v < 0 => ind.push_str(&format!(" w:hanging=\"{}\"", -v)),
        _ => {}
    }
    if !ind.is_empty() {
        p.push_str(&format!("<w:ind{ind}/>"));
    }
    p.push_str(&Writer::jc(align));
    p
}

impl<'a> Writer<'a> {
    fn rel(&mut self, kind: &str, target: &str, external: bool) -> String {
        let id = format!("rId{}", self.rels.len() + 10);
        self.rels.push((id.clone(), kind.to_string(), target.to_string(), external));
        id
    }

    fn run_props(m: &Marks) -> String {
        let mut p = String::new();
        if m.link.is_some() {
            p.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
        }
        let font = if m.code { Some("Consolas") } else { m.font_family.as_deref() };
        if let Some(f) = font {
            let mut f = f.trim_matches(['"', '\'']).to_string();
            if !m.bold && WEIGHTED_FONTS.contains(&f.as_str()) {
                if let Some((_, face)) = WEIGHT_NAMES.iter().find(|(w, _)| Some(*w) == m.font_weight) {
                    f = format!("{f} {face}");
                }
            }
            let f = esc(&f);
            p.push_str(&format!("<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\" w:cs=\"{f}\"/>"));
        }
        if m.bold {
            p.push_str("<w:b/>");
        }
        if m.italic {
            p.push_str("<w:i/>");
        }
        if m.strike {
            p.push_str("<w:strike/>");
        }
        if let Some(c) = m.color.as_deref().and_then(hex) {
            p.push_str(&format!("<w:color w:val=\"{c}\"/>"));
        }
        if let Some(pt) = m.font_size {
            p.push_str(&format!("<w:sz w:val=\"{}\"/><w:szCs w:val=\"{}\"/>", pt * 2, pt * 2));
        }
        if m.underline {
            p.push_str("<w:u w:val=\"single\"/>");
        }
        if let Some(c) = m.highlight.as_deref().and_then(hex) {
            p.push_str(&format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c}\"/>"));
        } else if m.highlight_plain {
            p.push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FFF2CC\"/>");
        }
        if m.superscript {
            p.push_str("<w:vertAlign w:val=\"superscript\"/>");
        } else if m.subscript {
            p.push_str("<w:vertAlign w:val=\"subscript\"/>");
        }
        if p.is_empty() {
            p
        } else {
            format!("<w:rPr>{p}</w:rPr>")
        }
    }

    fn text_run(props: &str, text: &str) -> String {
        let mut out = String::new();
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                out.push_str(&format!("<w:r>{props}<w:br/></w:r>"));
            }
            for (j, part) in line.split('\t').enumerate() {
                if j > 0 {
                    out.push_str(&format!("<w:r>{props}<w:tab/></w:r>"));
                }
                if !part.is_empty() {
                    out.push_str(&format!("<w:r>{props}<w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(part)));
                }
            }
        }
        out
    }

    fn inlines(&mut self, inlines: &[Inline]) -> String {
        let mut out = String::new();
        for i in inlines {
            match i {
                Inline::Break => out.push_str("<w:r><w:br/></w:r>"),
                // Word fills the field in on every page; the 1 is what shows before it does.
                Inline::PageNumber => out.push_str("<w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple>"),
                Inline::PageCount => out.push_str("<w:fldSimple w:instr=\" NUMPAGES \"><w:r><w:t>1</w:t></w:r></w:fldSimple>"),
                Inline::Image { src, alt, width, height } => match self.drawing(src, alt, (*width, *height)) {
                    Ok(drawing) => out.push_str(&drawing),
                    Err(instead) => out.push_str(&self.inlines(&[*instead])),
                },
                Inline::Text(t, m) => {
                    let mut runs = Self::text_run(&Self::run_props(m), t);
                    if let Some(thread) = &m.comment {
                        runs = docx_comments::wrap(thread, &runs);
                    }
                    match m.link.as_deref() {
                        Some(href) if href.starts_with('#') => out.push_str(&runs),
                        Some(href) => {
                            let id = self.rel(REL_LINK, href, true);
                            out.push_str(&format!("<w:hyperlink r:id=\"{id}\">{runs}</w:hyperlink>"));
                        }
                        None => out.push_str(&runs),
                    }
                }
            }
        }
        out
    }

    fn para(&mut self, props: &str, inlines: &[Inline]) {
        let content = self.inlines(inlines);
        let props = if props.is_empty() { String::new() } else { format!("<w:pPr>{props}</w:pPr>") };
        self.body.push_str(&format!("<w:p>{props}{content}</w:p>"));
    }

    fn jc(align: &Option<String>) -> String {
        match align.as_deref() {
            Some("center") => "<w:jc w:val=\"center\"/>".into(),
            Some("right") => "<w:jc w:val=\"right\"/>".into(),
            Some("justify") => "<w:jc w:val=\"both\"/>".into(),
            _ => String::new(),
        }
    }

    fn image(&mut self, src: &str, alt: &Option<String>, size: (Option<u32>, Option<u32>), prefix: &str) {
        match self.drawing(src, alt, size) {
            Ok(drawing) => {
                let props = if prefix.is_empty() { String::new() } else { format!("<w:pPr>{prefix}</w:pPr>") };
                self.body.push_str(&format!("<w:p>{props}{drawing}</w:p>"));
            }
            Err(instead) => self.para(prefix, &[*instead]),
        }
    }

    /// A picture as a run, or what stands for it when `.docx` cannot take it.
    fn drawing(&mut self, src: &str, alt: &Option<String>, size: (Option<u32>, Option<u32>)) -> Result<String, Box<Inline>> {
        let found = (self.image)(src);
        let Some(img) = found.filter(|i| matches!(i.mime.as_str(), "image/png" | "image/jpeg" | "image/gif")) else {
            self.report.add(if src.starts_with("asset:") { Left::WebpImage } else { Left::RemoteImage });
            let text = alt.clone().filter(|a| !a.is_empty()).unwrap_or_else(|| src.to_string());
            let link = (!src.starts_with("asset:")).then(|| src.to_string());
            return Err(Box::new(Inline::Text(text, Marks { link, ..Marks::default() })));
        };
        let (nw, nh) = image_size(&img.bytes).unwrap_or((600, 400));
        // The size it was given in the editor, else its own; height follows the width.
        let (w, h) = match size {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, (nh as u64 * w as u64 / nw.max(1) as u64) as u32),
            _ => (nw, nh),
        };
        let mut cx = w.max(1) as u64 * 9525;
        let mut cy = h.max(1) as u64 * 9525;
        if cx > self.text_width {
            cy = cy * self.text_width / cx;
            cx = self.text_width;
        }
        self.next_pic += 1;
        let n = self.next_pic;
        let ext = match img.mime.as_str() {
            "image/png" => "png",
            "image/jpeg" => "jpeg",
            _ => "gif",
        };
        let name = format!("image{n}.{ext}");
        self.media.push((name.clone(), img.bytes));
        let rid = self.rel(REL_IMAGE, &format!("media/{name}"), false);
        let descr = esc(alt.as_deref().unwrap_or(""));
        let drawing = format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\" descr=\"{descr}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"{name}\" descr=\"{descr}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
        );
        Ok(drawing)
    }

    fn list(&mut self, kind: ListKind, items: &[Item], depth: u32) {
        let depth = depth.min(8);
        // One numbering instance per list, so each counts from its own start.
        // A task list has no marker of its own: the box is the first character.
        self.nums.push(match kind {
            ListKind::Bullet => (0, None),
            ListKind::Ordered(start) => (1, Some(start)),
            ListKind::Task => (2, None),
        });
        let num = self.nums.len();
        let indent = 720 * (depth + 1);
        for item in items {
            for (j, b) in item.blocks.iter().enumerate() {
                match b {
                    Block::Paragraph { align, layout, inlines } if j == 0 => {
                        // The numbering places the item; its own indent does not apply.
                        let layout = Layout { indent: None, ..layout.clone() };
                        let props = ppr(Some("ListParagraph"), Some((depth, num)), &layout, 0, align);
                        let mut content = inlines.clone();
                        if kind == ListKind::Task {
                            content.insert(0, Inline::Text(if item.checked { "☑ " } else { "☐ " }.into(), Marks::default()));
                        }
                        self.para(&props, &content);
                    }
                    Block::List { kind, items } => self.list(*kind, items, depth + 1),
                    other => self.block(other, indent, depth + 1),
                }
            }
        }
    }

    fn table(&mut self, rows: &[Vec<Cell>], look: &TableLook) {
        // Grid positions, with cells covered by a row span from above.
        let width = rows.iter().map(|r| r.iter().map(|c| c.colspan.max(1)).sum::<u32>()).max().unwrap_or(1).max(1);
        let col = self.text_width / 635 / width as u64; // twentieths of a point
        // Column widths the editor set (CSS pixels, 15 twips each), from the first row that has them.
        let mut cols: Vec<Option<u64>> = vec![None; width as usize];
        for row in rows {
            let mut g = 0usize;
            for c in row {
                for (j, w) in c.width.iter().enumerate() {
                    if let Some(slot) = cols.get_mut(g + j) {
                        slot.get_or_insert(*w as u64 * 15);
                    }
                }
                g += c.colspan.max(1) as usize;
            }
        }
        let fixed = cols.iter().all(Option::is_some);
        let grid: Vec<u64> = cols.iter().map(|c| c.unwrap_or(col)).collect();
        let mut covered: HashMap<(usize, u32), u32> = HashMap::new(); // (row, gridcol) -> colspan of the merged cell
        let line = |val: &str, sz: u32, color: &str| ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|side| format!("<w:{side} w:val=\"{val}\" w:sz=\"{sz}\" w:space=\"0\" w:color=\"{color}\"/>")).collect::<String>();
        let borders = if look.borderless {
            format!("<w:tblBorders>{}</w:tblBorders>", line("nil", 0, "auto"))
        } else if look.border_color.is_some() || look.border_width.is_some() {
            let sz = (look.border_width.unwrap_or(1.0) * 8.0).round().clamp(2.0, 96.0) as u32;
            let color = look.border_color.as_deref().map(|c| c.trim_start_matches('#').to_ascii_uppercase()).unwrap_or_else(|| "000000".into());
            format!("<w:tblBorders>{}</w:tblBorders>", line("single", sz, &color))
        } else {
            String::new()
        };
        let (tblw, layout) = if fixed { (format!("<w:tblW w:w=\"{}\" w:type=\"dxa\"/>", grid.iter().sum::<u64>()), "<w:tblLayout w:type=\"fixed\"/>") } else { ("<w:tblW w:w=\"5000\" w:type=\"pct\"/>".to_string(), "") };
        let mut out = format!("<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/>{tblw}{borders}{layout}<w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>");
        for w in &grid {
            out.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
        }
        out.push_str("</w:tblGrid>");
        self.body.push_str(&std::mem::take(&mut out));
        for (r, row) in rows.iter().enumerate() {
            let header = !row.is_empty() && row.iter().all(|c| c.header);
            self.body.push_str(if header { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" });
            let mut g = 0u32;
            let mut cells = row.iter().peekable();
            while g < width {
                if let Some(span) = covered.get(&(r, g)).copied() {
                    let gs = if span > 1 { format!("<w:gridSpan w:val=\"{span}\"/>") } else { String::new() };
                    self.body.push_str(&format!("<w:tc><w:tcPr>{gs}<w:vMerge/></w:tcPr><w:p/></w:tc>"));
                    g += span;
                    continue;
                }
                let Some(cell) = cells.next() else {
                    self.body.push_str("<w:tc><w:p/></w:tc>");
                    g += 1;
                    continue;
                };
                let span = cell.colspan.max(1).min(width - g);
                let mut props = String::new();
                if fixed {
                    props.push_str(&format!("<w:tcW w:w=\"{}\" w:type=\"dxa\"/>", grid[g as usize..(g + span) as usize].iter().sum::<u64>()));
                }
                if span > 1 {
                    props.push_str(&format!("<w:gridSpan w:val=\"{span}\"/>"));
                }
                if cell.rowspan > 1 {
                    props.push_str("<w:vMerge w:val=\"restart\"/>");
                    for below in 1..cell.rowspan as usize {
                        covered.insert((r + below, g), span);
                    }
                }
                match (&cell.background, cell.header) {
                    (Some(bg), _) => props.push_str(&format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", bg.trim_start_matches('#').to_ascii_uppercase())),
                    (None, true) => props.push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F1F3F2\"/>"),
                    _ => {}
                }
                match cell.valign.as_deref() {
                    Some("middle") => props.push_str("<w:vAlign w:val=\"center\"/>"),
                    Some("bottom") => props.push_str("<w:vAlign w:val=\"bottom\"/>"),
                    _ => {}
                }
                self.body.push_str(&format!("<w:tc>{}", if props.is_empty() { String::new() } else { format!("<w:tcPr>{props}</w:tcPr>") }));
                let start = self.body.len();
                for b in &cell.blocks {
                    self.block(b, 0, 0);
                }
                // A cell must end with a paragraph.
                if !self.body[start..].ends_with("</w:p>") {
                    self.body.push_str("<w:p/>");
                }
                self.body.push_str("</w:tc>");
                g += span;
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
    }

    /// A TOC field Word can update, showing the headings as they are now
    /// (levels 1 to 3, as Word's own table of contents takes).
    fn toc(&mut self) {
        let mut out = String::from("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>");
        let begin = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> TOC \o "1-3" \h \z \u </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#;
        let entries: Vec<&(u8, String)> = self.toc.iter().filter(|(l, _)| *l <= 3).collect();
        if entries.is_empty() {
            out.push_str(&format!("<w:p>{begin}<w:r><w:t>Không có tiêu đề</w:t></w:r></w:p>"));
        }
        for (i, (level, text)) in entries.iter().enumerate() {
            let ind = (*level as u32 - 1) * 220;
            let field = if i == 0 { begin } else { "" };
            out.push_str(&format!("<w:p><w:pPr><w:ind w:left=\"{ind}\"/></w:pPr>{field}<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", esc(text)));
        }
        out.push_str("<w:p><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:sdtContent></w:sdt>");
        self.body.push_str(&out);
    }

    /// `indent` is the left indent the context adds (a list item's), in twips.
    fn block(&mut self, block: &Block, indent: u32, depth: u32) {
        let none = Layout::default();
        match block {
            Block::Paragraph { align, layout, inlines } => self.para(&ppr(None, None, layout, indent, align), inlines),
            Block::Heading { level, align, layout, inlines } => self.para(&ppr(Some(&format!("Heading{level}")), None, layout, indent, align), inlines),
            Block::List { kind, items } => self.list(*kind, items, depth),
            Block::Quote(inner) => {
                for b in inner {
                    match b {
                        Block::Paragraph { align, layout, inlines } => self.para(&ppr(Some("Quote"), None, layout, indent, align), inlines),
                        other => self.block(other, indent, depth),
                    }
                }
            }
            Block::Code { text, .. } => self.para(&ppr(Some("Code"), None, &none, indent, &None), &[Inline::Text(text.clone(), Marks::default())]),
            Block::Rule => self.body.push_str("<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"BFBFBF\"/></w:pBdr></w:pPr></w:p>"),
            Block::PageBreak => self.body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"),
            Block::Toc => self.toc(),
            Block::Image { src, alt, width, height, .. } => self.image(src, alt, (*width, *height), &ppr(None, None, &none, indent, &None)),
            Block::Table { rows, look } => {
                // Two tables in a row would merge into one.
                if self.body.ends_with("</w:tbl>") {
                    self.body.push_str("<w:p/>");
                }
                self.table(rows, look);
            }
            Block::Other(_) => {}
        }
    }
}

fn hex(c: &str) -> Option<String> {
    let h = c.trim().trim_start_matches('#');
    match h.len() {
        6 if h.chars().all(|c| c.is_ascii_hexdigit()) => Some(h.to_ascii_uppercase()),
        3 if h.chars().all(|c| c.is_ascii_hexdigit()) => Some(h.chars().flat_map(|c| [c, c]).collect::<String>().to_ascii_uppercase()),
        _ => None,
    }
}

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="Arial" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="vi-VN"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="400" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:sz w:val="40"/><w:szCs w:val="40"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360" w:after="120"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="320" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:color w:val="434343"/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="280" w:after="80"/><w:outlineLvl w:val="3"/></w:pPr><w:rPr><w:color w:val="666666"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="4"/></w:pPr><w:rPr><w:color w:val="666666"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading6"><w:name w:val="heading 6"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="5"/></w:pPr><w:rPr><w:i/><w:color w:val="666666"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="0"/><w:contextualSpacing/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="C6CBC8"/></w:pBdr><w:ind w:left="284"/></w:pPr><w:rPr><w:color w:val="4A4F4D"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F4F6F5"/><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="20"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="1F56AD"/><w:u w:val="single"/></w:rPr></w:style>
<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:left w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:right w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:insideV w:val="single" w:sz="8" w:space="0" w:color="000000"/></w:tblBorders><w:tblCellMar><w:left w:w="108" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>
</w:styles>"#;

fn numbering(nums: &[(u32, Option<u32>)]) -> String {
    let mut out = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#);
    let bullets = ["•", "◦", "▪"];
    for (abs, fmt) in [(0, "bullet"), (1, "decimal"), (2, "none")] {
        out.push_str(&format!("<w:abstractNum w:abstractNumId=\"{abs}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"));
        for lvl in 0..9 {
            let (fmt, text) = match fmt {
                "bullet" => ("bullet", bullets[lvl % 3].to_string()),
                "none" => ("none", String::new()),
                _ => (["decimal", "lowerLetter", "lowerRoman"][lvl % 3], format!("%{}.", lvl + 1)),
            };
            let left = 720 * (lvl + 1);
            out.push_str(&format!("<w:lvl w:ilvl=\"{lvl}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{fmt}\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"360\"/></w:pPr></w:lvl>", esc(&text)));
        }
        out.push_str("</w:abstractNum>");
    }
    for (i, (abs, start)) in nums.iter().enumerate() {
        out.push_str(&format!("<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{abs}\"/>", i + 1));
        if *abs == 1 {
            // Every numbered list counts from its own start.
            out.push_str(&format!("<w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"{}\"/></w:lvlOverride>", start.unwrap_or(1)));
        }
        out.push_str("</w:num>");
    }
    out.push_str("</w:numbering>");
    out
}

/// A `.docx` package holding `blocks`. `image` gives the bytes behind a
/// stored image's `src`.
pub fn export(title: &str, blocks: &[Block], setup: &PageSetup, image: &dyn Fn(&str) -> Option<Image>) -> Result<(Vec<u8>, Report), String> {
    export_with_comments(title, blocks, setup, &[], image)
}

/// [`export`], with the comment threads anchored to the text they are about.
pub fn export_with_comments(title: &str, blocks: &[Block], setup: &PageSetup, threads: &[Thread], image: &dyn Fn(&str) -> Option<Image>) -> Result<(Vec<u8>, Report), String> {
    let text_width = ((setup.width - setup.left - setup.right).max(20.0) * EMU_PER_MM) as u64;
    let mut w = Writer { body: String::new(), rels: vec![], media: vec![], nums: vec![], image, report: Report::default(), next_pic: 0, text_width, toc: crate::model::headings(blocks) };
    // The header and footer are parts of their own, with their own links.
    let mut parts = vec![];
    let every = [("header", "hdr", "default", 1, "rId4", &setup.header), ("footer", "ftr", "default", 1, "rId5", &setup.footer)];
    // An empty part of a first page is simply not referred to, and shows blank.
    let first = [("header", "hdr", "first", 2, "rId8", &setup.first_header), ("footer", "ftr", "first", 2, "rId9", &setup.first_footer)];
    let even = [("header", "hdr", "even", 3, "rId10", &setup.even_header), ("footer", "ftr", "even", 3, "rId11", &setup.even_footer)];
    for (kind, tag, shown_on, number, id, blocks) in every.into_iter().chain(first).chain(even) {
        if blocks.is_empty() || (shown_on == "first" && !setup.first_page) || (shown_on == "even" && !setup.even_pages) {
            continue;
        }
        for b in blocks {
            w.block(b, 0, 0);
        }
        let body = docx_comments::write(std::mem::take(&mut w.body), &[]).body;
        let rels = std::mem::take(&mut w.rels);
        parts.push((Part { kind, shown_on, number, id }, format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{tag} xmlns:w="{W}" xmlns:r="{R}" xmlns:wp="{WP}" xmlns:a="{A}" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">{body}</w:{tag}>"#), part_rels(&rels)));
    }
    for b in blocks {
        w.block(b, 0, 0);
    }
    let comments = docx_comments::write(std::mem::take(&mut w.body), threads);
    w.body = comments.body;
    for _ in 0..comments.orphans {
        w.report.add(Left::LostComment);
    }
    let tw = |mm: f64| (mm * TWIPS_PER_MM).round() as i64;
    let references: String = parts.iter().map(|(p, _, _)| format!("<w:{}Reference w:type=\"{}\" r:id=\"{}\"/>", p.kind, p.shown_on, p.id)).collect();
    let title_page = if setup.first_page { "<w:titlePg/>" } else { "" };
    let orient = if setup.width > setup.height { " w:orient=\"landscape\"" } else { "" };
    let sect = format!(
        "<w:sectPr>{references}<w:pgSz w:w=\"{}\" w:h=\"{}\"{orient}/><w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>{title_page}</w:sectPr>",
        tw(setup.width),
        tw(setup.height),
        tw(setup.top),
        tw(setup.right),
        tw(setup.bottom),
        tw(setup.left)
    );
    // Word shows a page colour only when its settings say to.
    let background = setup.color.as_deref().map(|c| format!("<w:background w:color=\"{}\"/>", c.trim_start_matches('#').to_ascii_uppercase())).unwrap_or_default();
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:wp="{WP}" xmlns:a="{A}" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">{background}<w:body>{}{sect}</w:body></w:document>"#,
        w.body
    );
    let settings = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W}">{}</w:settings>"#, format!("{}{}", if setup.color.is_some() { "<w:displayBackgroundShape/>" } else { "" }, if setup.even_pages { "<w:evenAndOddHeaders/>" } else { "" }));
    let mut rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#
    );
    for (Part { kind, number, id, .. }, _, _) in &parts {
        rels.push_str(&format!("<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{kind}{number}.xml\"/>"));
    }
    rels.push_str(&relationships(&w.rels));
    if comments.files.is_some() {
        rels.push_str(&format!("<Relationship Id=\"rId6\" Type=\"{}\" Target=\"comments.xml\"/><Relationship Id=\"rId7\" Type=\"{}\" Target=\"commentsExtended.xml\"/>", docx_comments::REL_COMMENTS, docx_comments::REL_EXTENDED));
    }
    rels.push_str("</Relationships>");
    let core = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
        esc(title)
    );
    let overrides: String = parts.iter().map(|(Part { kind, number, .. }, _, _)| format!("<Override PartName=\"/word/{kind}{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>")).collect();
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#.to_string() + &overrides + &comments.files.as_ref().map_or(String::new(), |_| format!("<Override PartName=\"/word/comments.xml\" ContentType=\"{}\"/><Override PartName=\"/word/commentsExtended.xml\" ContentType=\"{}\"/>", docx_comments::TYPE_COMMENTS, docx_comments::TYPE_EXTENDED)) + "</Types>";
    let package_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())
    };
    put("[Content_Types].xml", content_types.as_bytes())?;
    put("_rels/.rels", package_rels.as_bytes())?;
    put("docProps/core.xml", core.as_bytes())?;
    put("word/document.xml", document.as_bytes())?;
    put("word/styles.xml", STYLES.as_bytes())?;
    put("word/numbering.xml", numbering(&w.nums).as_bytes())?;
    put("word/settings.xml", settings.as_bytes())?;
    put("word/_rels/document.xml.rels", rels.as_bytes())?;
    if let Some((list, extended)) = &comments.files {
        put("word/comments.xml", list.as_bytes())?;
        put("word/commentsExtended.xml", extended.as_bytes())?;
    }
    for (Part { kind, number, .. }, xml, rels) in &parts {
        put(&format!("word/{kind}{number}.xml"), xml.as_bytes())?;
        if let Some(rels) = rels {
            put(&format!("word/_rels/{kind}{number}.xml.rels"), rels.as_bytes())?;
        }
    }
    for (name, bytes) in &w.media {
        put(&format!("word/media/{name}"), bytes)?;
    }
    let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
    Ok((bytes, w.report))
}

/// A header or footer part: `word/{kind}{number}.xml`.
struct Part {
    kind: &'static str,
    /// `default` or `first`, as its reference says.
    shown_on: &'static str,
    number: u8,
    id: &'static str,
}

fn relationships(rels: &[(String, String, String, bool)]) -> String {
    let mut out = String::new();
    for (id, kind, target, external) in rels {
        let mode = if *external { " TargetMode=\"External\"" } else { "" };
        out.push_str(&format!("<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{}\"{mode}/>", esc(target)));
    }
    out
}

/// The relationships file of a header or footer part, when it links anywhere.
fn part_rels(rels: &[(String, String, String, bool)]) -> Option<String> {
    (!rels.is_empty()).then(|| format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#, relationships(rels)))
}

// =====================================================================
// Import
// =====================================================================

struct Package {
    zip: zip::ZipArchive<Cursor<Vec<u8>>>,
    images_read: u64,
}

impl Package {
    fn part(&mut self, name: &str, limit: u64) -> Result<Option<Vec<u8>>, String> {
        let mut file = match self.zip.by_name(name) {
            Ok(f) => f,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        if file.size() > limit {
            return Err(format!("{name} is larger than {} MB", limit >> 20));
        }
        let mut out = Vec::with_capacity(file.size() as usize);
        file.by_ref().take(limit + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
        if out.len() as u64 > limit {
            return Err(format!("{name} is larger than {} MB", limit >> 20));
        }
        Ok(Some(out))
    }

    fn text(&mut self, name: &str) -> Result<Option<String>, String> {
        Ok(self.part(name, MAX_PART)?.map(|b| String::from_utf8_lossy(&b).into_owned()))
    }
}

fn wattr<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attribute((W, name))
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(W) && c.tag_name().name() == name)
}

fn is_w(n: &Node, name: &str) -> bool {
    n.is_element() && n.tag_name().namespace() == Some(W) && n.tag_name().name() == name
}

fn is_mc(n: &Node, name: &str) -> bool {
    n.is_element() && n.tag_name().namespace() == Some(MC) && n.tag_name().name() == name
}

/// A switch like `<w:b/>` or `<w:b w:val="0"/>`.
fn on(rpr: Option<Node>, name: &str) -> bool {
    match rpr.and_then(|r| child(r, name)) {
        Some(n) => !matches!(wattr(n, "val"), Some("0" | "false" | "off" | "none")),
        None => false,
    }
}

#[derive(Default, Clone)]
struct StyleInfo {
    name: String,
    based_on: Option<String>,
    outline: Option<u8>,
    bold: bool,
    italic: bool,
    /// Numbering the style gives its paragraphs (Word's "List Bullet").
    num: Option<(String, Option<u32>)>,
    /// Paragraph spacing the style sets.
    spacing: Spacing,
    /// For a table style: whether its borders show, when it sets them.
    borders: Option<bool>,
    /// For a table style: the colour and size (eighths of a point) of its first line.
    border_line: Option<(Option<String>, Option<f64>)>,
    /// The font and size (points) the style gives its text.
    font: Option<String>,
    size: Option<u32>,
    /// The text colour the style gives (`#rrggbb`).
    color: Option<String>,
}

/// `Roboto Medium` as its family and weight, for the families we know to have
/// weights; `Arial Black` and the like stay names of their own.
fn weighted_face(name: &str) -> Option<(&'static str, u32)> {
    WEIGHT_NAMES.iter().find_map(|(weight, face)| {
        let family = name.strip_suffix(face)?.strip_suffix(' ')?;
        WEIGHTED_FONTS.iter().find(|f| **f == family).map(|f| (*f, *weight))
    })
}

/// The theme's body and heading fonts, which `asciiTheme` points at.
#[derive(Default)]
struct ThemeFonts {
    minor: Option<String>,
    major: Option<String>,
}

impl ThemeFonts {
    fn read(xml: &str) -> ThemeFonts {
        let Some(doc) = parse_shallow(xml) else { return ThemeFonts::default() };
        let latin = |name: &str| {
            doc.descendants()
                .find(|n| n.tag_name().name() == name)
                .and_then(|f| f.children().find(|c| c.tag_name().name() == "latin"))
                .and_then(|l| l.attribute("typeface"))
                .filter(|t| !t.is_empty())
                .map(str::to_string)
        };
        ThemeFonts { minor: latin("minorFont"), major: latin("majorFont") }
    }

    /// The font an `rFonts` element names for Latin text.
    fn font(&self, rpr: Option<Node>) -> Option<String> {
        let f = rpr.and_then(|r| child(r, "rFonts"))?;
        if let Some(name) = wattr(f, "ascii").or(wattr(f, "hAnsi")).filter(|n| !n.is_empty()) {
            return Some(name.to_string());
        }
        match wattr(f, "asciiTheme").or(wattr(f, "hAnsiTheme")) {
            Some(t) if t.starts_with("major") => self.major.clone(),
            Some(_) => self.minor.clone(),
            None => None,
        }
    }
}

/// A run's size in points.
fn size_of(rpr: Option<Node>) -> Option<u32> {
    let sz = rpr.and_then(|r| child(r, "sz")).and_then(|s| wattr(s, "val")).and_then(|v| v.parse::<f64>().ok())?;
    (sz > 0.0).then(|| (sz / 2.0).round() as u32)
}

const MONOSPACE: [&str; 5] = ["consolas", "courier new", "courier", "menlo", "monaco"];

/// Paragraph spacing in points; the line as a multiple.
#[derive(Default, Clone, Copy)]
struct Spacing {
    before: Option<f64>,
    after: Option<f64>,
    line: Option<f64>,
}

impl Spacing {
    fn read(ppr: Option<Node>) -> Spacing {
        let Some(sp) = ppr.and_then(|p| child(p, "spacing")) else { return Spacing::default() };
        let twips = |name: &str| wattr(sp, name).and_then(|v| v.parse::<f64>().ok()).map(|v| v / 20.0);
        // Only proportional spacing has an equal in the editor.
        let line = match wattr(sp, "lineRule") {
            None | Some("auto") => wattr(sp, "line").and_then(|v| v.parse::<f64>().ok()).map(|v| (v / 240.0 * 100.0).round() / 100.0),
            _ => None,
        };
        let auto = |name: &str| matches!(wattr(sp, name), Some("1" | "true" | "on"));
        Spacing {
            before: if auto("beforeAutospacing") { Some(14.0) } else { twips("before") },
            after: if auto("afterAutospacing") { Some(14.0) } else { twips("after") },
            line,
        }
    }

    /// `self`, with what it leaves open taken from `base`.
    fn or(self, base: Spacing) -> Spacing {
        Spacing { before: self.before.or(base.before), after: self.after.or(base.after), line: self.line.or(base.line) }
    }
}

/// Whether a set of borders (`tblBorders`, `tcBorders`) draws anything.
fn borders_show(b: Node) -> bool {
    b.children().filter(|c| c.is_element()).any(|e| {
        let val = wattr(e, "val").unwrap_or("single");
        let color = wattr(e, "color").unwrap_or("auto");
        !matches!(val, "nil" | "none") && !color.eq_ignore_ascii_case("ffffff")
    })
}

#[derive(Clone, Copy, PartialEq)]
enum ParaKind {
    Normal,
    Heading(u8),
    Quote,
    Code,
}

struct Reader<'a> {
    rels: HashMap<String, (String, String)>, // id -> (type, target)
    styles: HashMap<String, StyleInfo>,
    default_para: Option<String>,
    /// numId -> level -> (bullet?, start)
    numbering: HashMap<String, HashMap<u32, (bool, u32)>>,
    pkg: &'a mut Package,
    store: &'a mut dyn FnMut(Vec<u8>) -> Result<String, String>,
    report: Report,
    /// Spacing every paragraph has unless its style or itself says otherwise.
    defaults: Spacing,
    /// The paper, from the last section.
    page: Option<PageSetup>,
    theme: ThemeFonts,
    /// The font and size of text that says nothing (the document's defaults).
    base_font: Option<String>,
    base_size: Option<u32>,
    /// The instruction of the field being read, until its result starts.
    instr: Option<String>,
    /// The field's shown result is left out: the field itself was kept.
    skip_result: bool,
    comments: docx_comments::Read,
    /// Threads whose range is open, the innermost last: `(comment id, thread)`.
    commented: Vec<(String, usize)>,
    /// Comments on a point of the paragraph being read, no text of their
    /// own: `(thread, inlines before it)`.
    points: Vec<(usize, usize)>,
    /// Such comments in a paragraph with no text, waiting for the next one's.
    carried: Vec<usize>,
}

/// One paragraph as read, before lists and quotes are put together.
struct Para {
    kind: ParaKind,
    align: Option<String>,
    layout: Layout,
    /// A page break before the paragraph, or after its text.
    page_before: bool,
    page_after: bool,
    list: Option<(String, u32)>, // numId, level
    inlines: Vec<Inline>,
    images: Vec<Block>,
    rule: bool,
}

impl Para {
    /// Gives a comment on a point (Word's comment between two letters) the
    /// word before it, or else the one after: the editor and Word keep a
    /// comment with the text it marks, and a point marks none.
    fn comment_point(&mut self, thread: &str, at: usize) -> Option<String> {
        // Spaces it marked are no text of its own and may not last.
        for i in self.inlines.iter_mut() {
            if let Inline::Text(_, m) = i {
                if m.comment.as_deref() == Some(thread) {
                    m.comment = None;
                }
            }
        }
        let free = |i: &Inline| matches!(i, Inline::Text(t, m) if m.comment.is_none() && !t.trim().is_empty());
        let at = at.min(self.inlines.len());
        let (index, last) = match self.inlines[..at].iter().rposition(free) {
            Some(i) => (i, true),
            None => (at + self.inlines[at..].iter().position(free)?, false),
        };
        let Inline::Text(text, marks) = self.inlines[index].clone() else { return None };
        let (start, end) = if last {
            let end = text.trim_end().len();
            (text[..end].rfind(char::is_whitespace).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8)), end)
        } else {
            let start = text.len() - text.trim_start().len();
            (start, text[start..].find(char::is_whitespace).map_or(text.len(), |i| start + i))
        };
        let word = text[start..end].to_string();
        let mut marked = marks.clone();
        marked.comment = Some(thread.to_string());
        let pieces: Vec<Inline> = [(&text[..start], marks.clone()), (&text[start..end], marked), (&text[end..], marks)]
            .into_iter()
            .filter(|(t, _)| !t.is_empty())
            .map(|(t, m)| Inline::Text(t.to_string(), m))
            .collect();
        self.inlines.splice(index..=index, pieces);
        Some(word)
    }

    /// A picture in the line, or one kept below the paragraph.
    fn place(&mut self, img: Block, in_line: bool) {
        match img {
            Block::Image { src, alt, width, height, .. } if in_line => self.inlines.push(Inline::Image { src, alt, width, height }),
            img => self.images.push(img),
        }
    }

    /// A picture alone in its paragraph is a picture block, as before there
    /// were pictures in the line.
    fn lone_picture(&mut self) {
        let mut pictures = self.inlines.iter().filter(|i| matches!(i, Inline::Image { .. }));
        let one = pictures.next().is_some() && pictures.next().is_none();
        let blank = self.inlines.iter().all(|i| matches!(i, Inline::Image { .. }) || matches!(i, Inline::Text(t, _) if t.trim().is_empty()));
        if !(one && blank) {
            return;
        }
        if let Some(Inline::Image { src, alt, width, height }) = std::mem::take(&mut self.inlines).into_iter().find(|i| matches!(i, Inline::Image { .. })) {
            self.images.insert(0, Block::Image { src, alt, title: None, width, height });
        }
    }
}

enum Piece {
    Para(Para),
    /// A table or table of contents: a block as it is.
    Table(Block),
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

impl<'a> Reader<'a> {
    fn style_chain(&self, id: &str) -> Vec<&StyleInfo> {
        let mut out = Vec::new();
        let mut cur = Some(id.to_string());
        while let Some(s) = cur.and_then(|id| self.styles.get(&id)) {
            if out.len() > 10 {
                break;
            }
            out.push(s);
            cur = s.based_on.clone();
        }
        out
    }

    fn para_kind(&self, style: Option<&str>, outline: Option<u8>) -> ParaKind {
        if let Some(level) = outline.filter(|l| *l < 6) {
            return ParaKind::Heading(level + 1);
        }
        let Some(style) = style.or(self.default_para.as_deref()) else { return ParaKind::Normal };
        for s in self.style_chain(style) {
            let name = s.name.to_ascii_lowercase();
            if let Some(n) = name.strip_prefix("heading ").and_then(|n| n.trim().parse::<u8>().ok()) {
                return ParaKind::Heading(n.clamp(1, 6));
            }
            if name == "title" {
                return ParaKind::Heading(1);
            }
            if name == "subtitle" {
                return ParaKind::Heading(2);
            }
            if name.contains("quote") || name == "block text" {
                return ParaKind::Quote;
            }
            if name.contains("code") || name == "html preformatted" || name == "plain text" {
                return ParaKind::Code;
            }
            if let Some(level) = s.outline.filter(|l| *l < 6) {
                return ParaKind::Heading(level + 1);
            }
        }
        ParaKind::Normal
    }

    fn image(&mut self, rid: &str, alt: Option<String>, size: (Option<u32>, Option<u32>)) -> Option<Block> {
        let (kind, target) = self.rels.get(rid)?.clone();
        if kind != REL_IMAGE {
            return None;
        }
        let path = if let Some(t) = target.strip_prefix('/') { t.to_string() } else { format!("word/{target}") };
        let bytes = match self.pkg.part(&path, MAX_IMAGE) {
            Ok(Some(b)) => b,
            _ => {
                self.report.add(Left::UnreadImage);
                return None;
            }
        };
        if image_mime(&bytes).is_none() {
            self.report.add(Left::UnshownImage);
            return None;
        }
        self.pkg.images_read += bytes.len() as u64;
        if self.pkg.images_read > MAX_IMAGES_TOTAL {
            self.report.add(Left::ImagesTooLarge);
            return None;
        }
        match (self.store)(bytes) {
            Ok(src) => Some(Block::Image { src, alt: alt.filter(|a| !a.is_empty()), title: None, width: size.0, height: size.1 }),
            Err(_) => {
                self.report.add(Left::UnstoredImage);
                None
            }
        }
    }

    fn run_marks(&self, rpr: Option<Node>, style_marks: &Marks) -> Marks {
        let mut m = style_marks.clone();
        if let Some(style) = rpr.and_then(|r| child(r, "rStyle")).and_then(|s| wattr(s, "val")) {
            for s in self.style_chain(style) {
                m.bold |= s.bold;
                m.italic |= s.italic;
                if s.name.to_ascii_lowercase().contains("code") {
                    m.code = true;
                }
            }
        }
        if rpr.and_then(|r| child(r, "b")).is_some() {
            m.bold = on(rpr, "b");
        }
        if rpr.and_then(|r| child(r, "i")).is_some() {
            m.italic = on(rpr, "i");
        }
        m.strike |= on(rpr, "strike") || on(rpr, "dstrike");
        if let Some(u) = rpr.and_then(|r| child(r, "u")) {
            m.underline = !matches!(wattr(u, "val"), Some("none" | "0"));
        }
        if let Some(c) = rpr.and_then(|r| child(r, "color")).and_then(|c| wattr(c, "val")) {
            if c != "auto" && c.len() == 6 && !(m.link.is_some() && c.eq_ignore_ascii_case("0563C1")) {
                m.color = Some(format!("#{}", c.to_ascii_lowercase()));
            }
        }
        if let Some(h) = rpr.and_then(|r| child(r, "highlight")).and_then(|h| wattr(h, "val")) {
            // White on a white page, "none" and names Word does not know mark nothing.
            m.highlight = highlight_hex(h).map(str::to_string);
        } else if let Some(fill) = rpr.and_then(|r| child(r, "shd")).and_then(|s| wattr(s, "fill")) {
            if fill != "auto" && fill.len() == 6 && !fill.eq_ignore_ascii_case("FFFFFF") {
                m.highlight = Some(format!("#{}", fill.to_ascii_lowercase()));
            }
        }
        if let Some(f) = self.theme.font(rpr) {
            if MONOSPACE.contains(&f.to_ascii_lowercase().as_str()) {
                m.code = true;
            } else if let Some((family, weight)) = weighted_face(&f) {
                m.font_family = Some(family.to_string());
                m.font_weight = Some(weight);
            } else {
                m.font_family = Some(f);
            }
        }
        if let Some(pt) = size_of(rpr) {
            m.font_size = Some(pt);
        }
        // What the editor shows anyway is left unsaid.
        if m.code || m.font_family.as_deref().is_some_and(|f| f.eq_ignore_ascii_case("arial")) {
            m.font_family = None;
        }
        match rpr.and_then(|r| child(r, "vertAlign")).and_then(|v| wattr(v, "val")) {
            Some("superscript") => m.superscript = true,
            Some("subscript") => m.subscript = true,
            _ => {}
        }
        m
    }

    /// Follows a comment range as it opens and closes.
    fn range(&mut self, n: Node, out: Option<&Para>) {
        let Some(id) = wattr(n, "id") else { return };
        match n.tag_name().name() {
            "commentRangeStart" => {
                if let Some(thread) = self.comments.of.get(id) {
                    self.commented.push((id.to_string(), *thread));
                }
            }
            "commentRangeEnd" => {
                if let (Some(out), Some(&(_, thread))) = (out, self.commented.iter().find(|(open, _)| open == id)) {
                    if self.comments.threads[thread].quote.trim().is_empty() {
                        self.points.push((thread, out.inlines.len()));
                    }
                }
                self.commented.retain(|(open, _)| open != id);
            }
            _ => {}
        }
    }

    /// Marks text as the open comment's, and keeps it as the thread's quote.
    /// Marks do not overlap here: the innermost range wins.
    fn comment_on(&mut self, marks: &mut Marks, text: Option<&str>) {
        let Some((_, thread)) = self.commented.last() else { return };
        let thread = &mut self.comments.threads[*thread];
        marks.comment = Some(thread.id.clone());
        if let Some(text) = text {
            let left = 500usize.saturating_sub(thread.quote.chars().count());
            thread.quote.extend(text.chars().take(left));
        }
    }

    /// Keeps a field the editor has; true when it did, so the result Word
    /// last showed is not wanted.
    fn field(&mut self, instr: &str, out: &mut Para) -> bool {
        match instr.split_whitespace().next().map(str::to_ascii_uppercase).as_deref() {
            Some("PAGE") => {
                out.inlines.push(Inline::PageNumber);
                true
            }
            Some("NUMPAGES") => {
                out.inlines.push(Inline::PageCount);
                true
            }
            // The pages of one section only: there are no sections here.
            Some("SECTIONPAGES") => {
                self.report.add(Left::PageCount);
                false
            }
            _ => false,
        }
    }

    /// The blocks of a section's header or footer for `shown_on`: `default` or `first`.
    fn part(&mut self, sect: Node, kind: &str, shown_on: &str) -> Result<Vec<Block>, String> {
        let mut target = None;
        for r in sect.children().filter(|c| is_w(c, &format!("{kind}Reference"))) {
            match wattr(r, "type") {
                t if t.unwrap_or("default") == shown_on => target = r.attribute((R, "id")).and_then(|id| self.rels.get(id)).map(|(_, t)| t.clone()),
                _ => {}
            }
        }
        let Some(target) = target else { return Ok(vec![]) };
        let name = match target.strip_prefix('/') {
            Some(abs) => abs.to_string(),
            None => format!("word/{target}"),
        };
        let Some(text) = self.pkg.text(&name)? else { return Ok(vec![]) };
        let rels_name = match name.rsplit_once('/') {
            Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
            None => format!("_rels/{name}.rels"),
        };
        // Its images and links are named in its own relationships.
        let rels = read_rels(&self.pkg.text(&rels_name)?.unwrap_or_default())?;
        let rels = std::mem::replace(&mut self.rels, rels);
        let doc = parse_xml(&text)?;
        let mut pieces = Vec::new();
        self.pieces(doc.root_element(), &mut pieces);
        self.rels = rels;
        Ok(normalize(assemble(pieces, &self.numbering)))
    }

    /// Reads the runs of a paragraph (or of something inside it).
    fn runs(&mut self, n: Node, marks: &Marks, out: &mut Para, in_field: &mut bool) {
        for c in n.children().filter(|c| c.is_element()) {
            let ns = c.tag_name().namespace();
            let name = c.tag_name().name();
            if ns == Some("http://schemas.openxmlformats.org/officeDocument/2006/math") {
                self.report.add(Left::Equation);
                continue;
            }
            if ns != Some(W) {
                continue;
            }
            match name {
                "commentRangeStart" | "commentRangeEnd" => self.range(c, Some(out)),
                "r" => {
                    let mut m = self.run_marks(child(c, "rPr"), marks);
                    let words: String = c.children().filter(|p| is_w(p, "t")).filter_map(|p| p.text()).collect();
                    self.comment_on(&mut m, (!words.is_empty()).then_some(words.as_str()));
                    for part in c.children().filter(|p| p.is_element()) {
                        self.run_part(part, &m, out, in_field);
                    }
                }
                "hyperlink" => {
                    let href = c.attribute((R, "id")).and_then(|id| self.rels.get(id)).filter(|(k, _)| k == REL_LINK).map(|(_, t)| t.clone());
                    let mut m = marks.clone();
                    if let Some(href) = href {
                        m.link = Some(href);
                    }
                    self.runs(c, &m, out, in_field);
                }
                // Tracked insertions count; tracked deletions are gone.
                "fldSimple" => {
                    if !self.field(wattr(c, "instr").unwrap_or(""), out) {
                        self.runs(c, marks, out, in_field);
                    }
                }
                "ins" => {
                    self.report.add(Left::TrackedInsertion);
                    self.runs(c, marks, out, in_field);
                }
                "smartTag" | "customXml" | "dir" | "bdo" => self.runs(c, marks, out, in_field),
                "sdt" => {
                    if let Some(content) = child(c, "sdtContent") {
                        self.runs(content, marks, out, in_field);
                    }
                }
                "del" => self.report.add(Left::TrackedDeletion),
                "moveFrom" => {}
                "moveTo" => self.runs(c, marks, out, in_field),
                _ => {}
            }
        }
    }

    /// One child of a run: text, a break, a field, a picture.
    fn run_part(&mut self, part: Node, m: &Marks, out: &mut Para, in_field: &mut bool) {
        match part.tag_name().name() {
            "t" if !*in_field && !self.skip_result => out.inlines.push(Inline::Text(part.text().unwrap_or("").to_string(), m.clone())),
            "tab" | "ptab" => out.inlines.push(Inline::Text("\t".into(), m.clone())),
            "br" | "cr" => match wattr(part, "type") {
                Some("page") => {
                    if out.inlines.is_empty() {
                        out.page_before = true;
                    } else {
                        out.page_after = true;
                    }
                }
                Some("column") => self.report.add(Left::ColumnBreak),
                _ => out.inlines.push(Inline::Break),
            },
            "noBreakHyphen" => out.inlines.push(Inline::Text("\u{2011}".into(), m.clone())),
            "softHyphen" => {}
            "sym" => {
                if let Some(ch) = wattr(part, "char").and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
                    // Symbol fonts map into the private use area.
                    let ch = if (0xF000..=0xF0FF).contains(&(ch as u32)) { char::from_u32(ch as u32 - 0xF000).unwrap_or(ch) } else { ch };
                    out.inlines.push(Inline::Text(ch.to_string(), m.clone()));
                }
            }
            "instrText" if *in_field => self.instr.get_or_insert_with(String::new).push_str(part.text().unwrap_or("")),
            "fldChar" => match wattr(part, "fldCharType") {
                Some("begin") => {
                    *in_field = true;
                    self.instr = Some(String::new());
                }
                // The field's shown result follows `separate`.
                Some(t @ ("separate" | "end")) => {
                    *in_field = false;
                    if let Some(instr) = self.instr.take() {
                        self.skip_result = self.field(&instr, out) && t == "separate";
                    } else if t == "end" {
                        self.skip_result = false;
                    }
                }
                _ => {}
            },
            "drawing" => {
                let alt = part.descendants().find(|d| d.tag_name().name() == "docPr").and_then(|d| d.attribute("descr").or(d.attribute("title"))).map(str::to_string);
                let blip = part.descendants().find(|d| d.tag_name().namespace() == Some(A) && d.tag_name().name() == "blip");
                // Its size on the page, in EMU, as CSS pixels.
                let extent = part.descendants().find(|d| d.tag_name().namespace() == Some(WP) && d.tag_name().name() == "extent");
                let px = |name: &str| extent.and_then(|e| e.attribute(name)).and_then(|v| v.parse::<u64>().ok()).map(|v| (v / 9525) as u32).filter(|v| *v > 0);
                // In the line, or floating (kept below its paragraph).
                let in_line = part.children().any(|d| d.tag_name().namespace() == Some(WP) && d.tag_name().name() == "inline");
                match blip.and_then(|b| b.attribute((R, "embed"))) {
                    Some(rid) => {
                        if let Some(img) = self.image(rid, alt, (px("cx"), px("cy"))) {
                            out.place(img, in_line);
                        }
                    }
                    None => self.report.add(Left::Drawing),
                }
                if part.descendants().any(|d| d.tag_name().name() == "txbx" || d.tag_name().name() == "txbxContent") {
                    self.report.add(Left::TextBox);
                }
            }
            "pict" | "object" => {
                let rid = part.descendants().find(|d| d.tag_name().name() == "imagedata").and_then(|d| d.attribute((R, "id")));
                let floating = part.descendants().filter_map(|d| d.attribute("style")).any(|st| st.replace(' ', "").contains("position:absolute"));
                match rid.and_then(|r| self.image(r, None, (None, None))) {
                    Some(img) => out.place(img, !floating),
                    None => self.report.add(Left::Drawing),
                }
            }
            "footnoteReference" => self.report.add(Left::Footnote),
            "endnoteReference" => self.report.add(Left::Endnote),
            // Word and Google Docs wrap pictures in a choice of markup: read the
            // newer one, or else the older one it falls back to.
            "AlternateContent" => {
                let branch = part.children().find(|b| is_mc(b, "Choice")).or_else(|| part.children().find(|b| is_mc(b, "Fallback")));
                match branch {
                    Some(b) => {
                        for inner in b.children().filter(|p| p.is_element()) {
                            self.run_part(inner, m, out, in_field);
                        }
                    }
                    None => self.report.add(Left::Drawing),
                }
            }
            _ => {}
        }
    }

    fn paragraph(&mut self, p: Node) -> Para {
        let ppr = child(p, "pPr");
        let style = ppr.and_then(|x| child(x, "pStyle")).and_then(|s| wattr(s, "val"));
        let outline = ppr.and_then(|x| child(x, "outlineLvl")).and_then(|o| wattr(o, "val")).and_then(|v| v.parse::<u8>().ok());
        let kind = self.para_kind(style, outline);
        let align = match ppr.and_then(|x| child(x, "jc")).and_then(|j| wattr(j, "val")) {
            Some("center") => Some("center".to_string()),
            Some("right" | "end") => Some("right".to_string()),
            Some("both" | "distribute") => Some("justify".to_string()),
            _ => None,
        };
        let numpr = ppr.and_then(|x| child(x, "numPr"));
        let own_id = numpr.and_then(|n| child(n, "numId")).and_then(|i| wattr(i, "val")).map(str::to_string);
        let own_lvl = numpr.and_then(|n| child(n, "ilvl")).and_then(|i| wattr(i, "val")).and_then(|v| v.parse::<u32>().ok());
        let from_style = style.and_then(|st| self.style_chain(st).iter().find_map(|s| s.num.clone()));
        let mut list = match (own_id, from_style) {
            (Some(id), _) => Some((id, own_lvl.unwrap_or(0))),
            (None, Some((id, lvl))) => Some((id, own_lvl.or(lvl).unwrap_or(0))),
            (None, None) => None,
        }
        .filter(|(id, _)| id != "0");
        if let Some((id, _)) = &list {
            if !self.numbering.contains_key(id) {
                list = None;
            }
        }
        // Run formatting the paragraph's style gives, else the document's:
        // a heading looks as it did in Word, not as the editor's headings do,
        // as Google Docs imports it.
        let mut style_marks = Marks::default();
        if kind != ParaKind::Code {
            let chain = style.or(self.default_para.as_deref()).map(|st| self.style_chain(st)).unwrap_or_default();
            for s in &chain {
                style_marks.bold |= s.bold;
                style_marks.italic |= s.italic && kind != ParaKind::Quote;
            }
            style_marks.font_family = chain.iter().find_map(|s| s.font.clone()).or(self.base_font.clone());
            style_marks.font_size = chain.iter().find_map(|s| s.size).or(self.base_size);
            style_marks.color = chain.iter().find_map(|s| s.color.clone());
        }
        let rule = ppr.and_then(|x| child(x, "pBdr")).and_then(|b| child(b, "bottom")).is_some_and(|b| !matches!(wattr(b, "val"), Some("none" | "nil")));
        // Spacing: the paragraph's own, else its style's, else the document's.
        let own = Spacing::read(ppr);
        let from_style = style.or(self.default_para.as_deref()).map(|st| self.style_chain(st).iter().fold(Spacing::default(), |acc, s| acc.or(s.spacing))).unwrap_or_default();
        let spacing = own.or(from_style).or(self.defaults);
        // Indents in points; a list places its items itself.
        let ind = ppr.and_then(|x| child(x, "ind")).filter(|_| list.is_none());
        let pt = |names: &[&str]| ind.and_then(|i| names.iter().find_map(|n| wattr(i, n))).and_then(|v| v.parse::<f64>().ok()).map(|v| v / 20.0);
        let indent = pt(&["left", "start"]).filter(|v| *v > 0.0);
        let indent_right = pt(&["right", "end"]).filter(|v| *v > 0.0);
        let first_line = pt(&["hanging"]).map(|v| -v).or(pt(&["firstLine"])).filter(|v| *v != 0.0);
        // What the editor does anyway is left unsaid. A heading's space is
        // kept even when nothing: the editor's headings have some.
        let heading = matches!(kind, ParaKind::Heading(_));
        let layout = Layout {
            line_height: spacing.line.filter(|v| (v - 1.15).abs() > 0.001),
            space_before: spacing.before.filter(|v| heading || *v != 0.0),
            space_after: spacing.after.filter(|v| heading || *v != 0.0),
            indent,
            first_line,
            indent_right,
        };
        let page_before = ppr.and_then(|x| child(x, "pageBreakBefore")).is_some_and(|n| !matches!(wattr(n, "val"), Some("0" | "false")));
        // A section that starts on a new page ends here.
        let page_after = ppr.and_then(|x| child(x, "sectPr")).is_some_and(|s| !matches!(child(s, "type").and_then(|t| wattr(t, "val")), Some("continuous")));
        let mut out = Para { kind, align, layout, page_before, page_after, list, inlines: vec![], images: vec![], rule };
        let mut in_field = false;
        self.runs(p, &style_marks, &mut out, &mut in_field);
        let carried = std::mem::take(&mut self.carried).into_iter().map(|t| (t, 0));
        for (index, at) in carried.chain(std::mem::take(&mut self.points)) {
            let thread = &mut self.comments.threads[index];
            match out.comment_point(&thread.id, at) {
                Some(word) => thread.quote = word,
                None => self.carried.push(index),
            }
        }
        // The size and colour the editor gives this kind of paragraph anyway
        // are left unsaid.
        let (size, colors): (u32, &[&str]) = match kind {
            ParaKind::Heading(l) => (HEADING_SIZES[(l.clamp(1, 6) - 1) as usize], &[]),
            _ => (11, &["#000000"]),
        };
        for i in out.inlines.iter_mut() {
            if let Inline::Text(_, m) = i {
                if m.font_size == Some(size) {
                    m.font_size = None;
                }
                if m.color.as_deref().is_some_and(|c| colors.contains(&c)) {
                    m.color = None;
                }
            }
        }
        if kind == ParaKind::Code {
            for i in out.inlines.iter_mut() {
                if let Inline::Text(_, m) = i {
                    *m = Marks::default();
                }
            }
        }
        out
    }

    fn pieces(&mut self, parent: Node, out: &mut Vec<Piece>) {
        for c in parent.children().filter(|c| c.is_element()) {
            if is_w(&c, "p") {
                let p = self.paragraph(c);
                out.push(Piece::Para(p));
            } else if is_w(&c, "tbl") {
                out.push(Piece::Table(self.table(c)));
            } else if is_w(&c, "sdt") {
                // Word's table of contents becomes one that keeps itself up to date.
                let gallery = child(c, "sdtPr").and_then(|p| child(p, "docPartObj")).and_then(|o| child(o, "docPartGallery")).and_then(|g| wattr(g, "val"));
                if gallery.is_some_and(|g| g.eq_ignore_ascii_case("Table of Contents")) {
                    out.push(Piece::Table(Block::Toc));
                } else if let Some(content) = child(c, "sdtContent") {
                    self.pieces(content, out);
                }
            } else if is_w(&c, "customXml") {
                self.pieces(c, out);
            } else if is_w(&c, "ins") {
                self.report.add(Left::TrackedInsertion);
                self.pieces(c, out);
            } else if is_w(&c, "commentRangeStart") || is_w(&c, "commentRangeEnd") {
                self.range(c, None);
            } else if is_w(&c, "sectPr") {
                self.page = page_setup(c);
            } else if is_w(&c, "del") || is_w(&c, "moveFrom") {
                self.report.add(Left::TrackedDeletion);
            } else if is_w(&c, "tcPr") || is_w(&c, "bookmarkStart") || is_w(&c, "bookmarkEnd") || is_w(&c, "proofErr") || is_w(&c, "permStart") || is_w(&c, "permEnd") {
            } else {
                self.report.add_unsupported(c.tag_name().name());
            }
        }
    }

    fn table(&mut self, tbl: Node) -> Block {
        // Column widths, as CSS pixels (15 twips each); kept only when every column has one.
        let grid: Vec<u32> = child(tbl, "tblGrid").map(|g| g.children().filter(|c| is_w(c, "gridCol")).map(|c| wattr(c, "w").and_then(|v| v.parse::<f64>().ok()).map(|v| (v / 15.0).round() as u32).unwrap_or(0)).collect()).unwrap_or_default();
        // Equal columns across a table as wide as the page are the editor's own
        // layout: nothing to keep.
        let tblw = child(tbl, "tblPr").and_then(|p| child(p, "tblW")).and_then(|w| wattr(w, "type"));
        let equal = grid.windows(2).all(|w| w[0].abs_diff(w[1]) <= 1);
        let grid = if !grid.is_empty() && grid.iter().all(|w| *w > 0) && !(equal && matches!(tblw, Some("pct") | Some("auto") | None)) { grid } else { vec![] };
        // Grid column where each cell starts, to match vertical merges.
        let mut rows: Vec<Vec<(u32, Cell, Option<&str>)>> = Vec::new();
        for tr in tbl.children().filter(|c| is_w(c, "tr")) {
            let header = child(tr, "trPr").and_then(|p| child(p, "tblHeader")).is_some();
            let mut g = child(tr, "trPr").and_then(|p| child(p, "gridBefore")).and_then(|x| wattr(x, "val")).and_then(|v| v.parse().ok()).unwrap_or(0u32);
            let mut cells = Vec::new();
            for tc in tr.children().filter(|c| is_w(c, "tc") || is_w(c, "sdt")) {
                let tc = if is_w(&tc, "sdt") { child(tc, "sdtContent").and_then(|s| child(s, "tc")).unwrap_or(tc) } else { tc };
                let tcpr = child(tc, "tcPr");
                let span = tcpr.and_then(|p| child(p, "gridSpan")).and_then(|x| wattr(x, "val")).and_then(|v| v.parse().ok()).unwrap_or(1u32).max(1);
                let vmerge = tcpr.and_then(|p| child(p, "vMerge")).map(|v| wattr(v, "val").unwrap_or("continue"));
                let mut pieces = Vec::new();
                self.pieces(tc, &mut pieces);
                let blocks = assemble(pieces, &self.numbering);
                // Tables in table cells become their text.
                let blocks = blocks
                    .into_iter()
                    .flat_map(|b| match b {
                        Block::Table { rows, .. } => {
                            self.report.add(Left::NestedTable);
                            rows.iter().map(|r| Block::paragraph(vec![Inline::Text(r.iter().map(|c| crate::model::plain_blocks(&c.blocks)).collect::<Vec<_>>().join(" | "), Marks::default())])).collect()
                        }
                        b => vec![b],
                    })
                    .collect();
                let mut cell = Cell::new(header, blocks);
                cell.colspan = span;
                if let Some(ws) = grid.get(g as usize..(g + span) as usize) {
                    cell.width = ws.to_vec();
                }
                cell.background = tcpr.and_then(|p| child(p, "shd")).and_then(|s| wattr(s, "fill")).filter(|f| !f.eq_ignore_ascii_case("auto") && !f.eq_ignore_ascii_case("FFFFFF")).and_then(hex_color)
                    // The grey export gives header cells is the editor's own.
                    .filter(|c| !(header && c == "#f1f3f2"));
                cell.valign = match tcpr.and_then(|p| child(p, "vAlign")).and_then(|v| wattr(v, "val")) {
                    Some("center") => Some("middle".into()),
                    Some("bottom") => Some("bottom".into()),
                    _ => None,
                };
                cells.push((g, cell, vmerge));
                g += span;
            }
            rows.push(cells);
        }
        // Vertical merges become row spans on the cell that starts them.
        let mut out: Vec<Vec<Cell>> = Vec::new();
        for r in 0..rows.len() {
            let mut row = Vec::new();
            for i in 0..rows[r].len() {
                let (g, _, vm) = &rows[r][i];
                if matches!(vm, Some("continue")) {
                    continue;
                }
                let mut span = 1;
                if matches!(vm, Some("restart")) {
                    let g = *g;
                    for below in rows.iter().skip(r + 1) {
                        if below.iter().any(|(bg, _, bvm)| *bg == g && matches!(bvm, Some("continue"))) {
                            span += 1;
                        } else {
                            break;
                        }
                    }
                }
                let mut cell = rows[r][i].1.clone();
                cell.rowspan = span;
                row.push(cell);
            }
            out.push(row);
        }
        let borderless = !self.table_borders(tbl);
        let (border_color, border_width) = if borderless { (None, None) } else { self.border_look(tbl) };
        Block::Table { rows: out, look: TableLook { borderless, border_color, border_width } }
    }

    /// The colour and width of a table's lines, when they differ from the
    /// editor's 1pt black.
    fn border_look(&self, tbl: Node) -> (Option<String>, Option<f64>) {
        let tblpr = child(tbl, "tblPr");
        let own = tblpr.and_then(|p| child(p, "tblBorders"));
        let styled = || {
            let st = tblpr.and_then(|p| child(p, "tblStyle")).and_then(|s| wattr(s, "val"))?;
            self.style_chain(st).iter().find_map(|s| s.border_line.clone())
        };
        let line = own
            .and_then(|b| b.children().filter(|c| c.is_element()).find(|e| !matches!(wattr(*e, "val"), Some("nil" | "none"))))
            .map(|e| (wattr(e, "color").map(str::to_string), wattr(e, "sz").and_then(|v| v.parse::<f64>().ok())))
            .or_else(styled);
        let Some((color, sz)) = line else { return (None, None) };
        let color = color.filter(|c| !c.eq_ignore_ascii_case("auto")).and_then(|c| hex_color(&c)).filter(|c| c != "#000000");
        let width = sz.map(|s| s / 8.0).filter(|w| *w > 0.0 && (*w - 1.0).abs() > 0.01);
        (color, width)
    }

    /// Whether a table draws borders: its own, else its style's; cells that all
    /// hide theirs hide the table's.
    fn table_borders(&self, tbl: Node) -> bool {
        let tblpr = child(tbl, "tblPr");
        let own = tblpr.and_then(|p| child(p, "tblBorders")).filter(|b| b.children().any(|c| c.is_element()));
        let mut shows = match own {
            Some(b) => borders_show(b),
            None => tblpr.and_then(|p| child(p, "tblStyle")).and_then(|s| wattr(s, "val")).and_then(|st| self.style_chain(st).iter().find_map(|s| s.borders)).unwrap_or(false),
        };
        let cells: Vec<Node> = tbl.descendants().filter(|n| is_w(n, "tc")).collect();
        let hidden = |tc: &Node| child(*tc, "tcPr").and_then(|p| child(p, "tcBorders")).is_some_and(|b| b.children().filter(|c| c.is_element()).count() >= 4 && !borders_show(b));
        if !cells.is_empty() && cells.iter().all(hidden) {
            shows = false;
        }
        shows
    }
}

/// The paper and margins of a section.
fn page_setup(sect: Node) -> Option<PageSetup> {
    let mm = |n: Option<Node>, name: &str| n.and_then(|n| wattr(n, name)).and_then(|v| v.parse::<f64>().ok()).map(|v| (v / TWIPS_PER_MM * 10.0).round() / 10.0);
    let size = child(sect, "pgSz");
    let mar = child(sect, "pgMar");
    let d = PageSetup::default();
    let setup = PageSetup {
        width: mm(size, "w").unwrap_or(d.width),
        height: mm(size, "h").unwrap_or(d.height),
        top: mm(mar, "top").map(f64::abs).unwrap_or(d.top),
        right: mm(mar, "right").unwrap_or(d.right),
        bottom: mm(mar, "bottom").map(f64::abs).unwrap_or(d.bottom),
        left: mm(mar, "left").unwrap_or(d.left),
        color: None,
        header: vec![],
        footer: vec![],
        first_page: false,
        first_header: vec![],
        first_footer: vec![],
        even_pages: false,
        even_header: vec![],
        even_footer: vec![],
    };
    (setup.width > 50.0 && setup.height > 50.0).then_some(setup)
}

/// The editor's heading sizes in points, H1 first (`web/src/text/format.ts`).
const HEADING_SIZES: [u32; 6] = [20, 16, 14, 12, 11, 11];

fn highlight_hex(name: &str) -> Option<&'static str> {
    Some(match name {
        "yellow" => "#ffff00",
        "green" => "#00ff00",
        "cyan" => "#00ffff",
        "magenta" => "#ff00ff",
        "blue" => "#0000ff",
        "red" => "#ff0000",
        "darkBlue" => "#000080",
        "darkCyan" => "#008080",
        "darkGreen" => "#008000",
        "darkMagenta" => "#800080",
        "darkRed" => "#800000",
        "darkYellow" => "#808000",
        "darkGray" => "#808080",
        "lightGray" => "#c0c0c0",
        "black" => "#000000",
        _ => return None,
    })
}

const TASK_MARKS: [(&str, bool); 4] = [("☐", false), ("☑", true), ("☒", true), ("✓", true)];

/// Takes a leading checkbox character off a list item: it was a task.
fn task_mark(inlines: &mut Vec<Inline>) -> Option<bool> {
    let Some(Inline::Text(t, _)) = inlines.first_mut() else { return None };
    for (mark, checked) in TASK_MARKS {
        if let Some(rest) = t.strip_prefix(mark) {
            *t = rest.trim_start().to_string();
            return Some(checked);
        }
    }
    None
}

/// Puts paragraphs together into lists, quotes and code blocks.
fn assemble(pieces: Vec<Piece>, numbering: &HashMap<String, HashMap<u32, (bool, u32)>>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    // Open lists, outermost first: (numId, level, kind, items).
    let mut lists: Vec<(String, u32, ListKind, Vec<Item>)> = Vec::new();

    fn close_to(lists: &mut Vec<(String, u32, ListKind, Vec<Item>)>, out: &mut Vec<Block>, depth: usize) {
        while lists.len() > depth {
            let (_, _, kind, items) = lists.pop().unwrap();
            let block = Block::List { kind, items };
            match lists.last_mut().and_then(|l| l.3.last_mut()) {
                Some(item) => item.blocks.push(block),
                None => out.push(block),
            }
        }
    }

    fn push_plain(out: &mut Vec<Block>, b: Block) {
        // Neighbouring quote paragraphs share one quote; code lines one block.
        match (out.last_mut(), b) {
            (Some(Block::Quote(inner)), Block::Quote(more)) => inner.extend(more),
            (Some(Block::Code { text, .. }), Block::Code { text: more, .. }) => {
                text.push('\n');
                text.push_str(&more);
            }
            (_, b) => out.push(b),
        }
    }

    for piece in pieces {
        let p = match piece {
            Piece::Table(t) => {
                close_to(&mut lists, &mut out, 0);
                out.push(t);
                continue;
            }
            Piece::Para(mut p) => {
                p.lone_picture();
                p
            }
        };
        let mut inlines = crate::model::tidy(p.inlines);
        if let Some((num, level)) = p.list.clone() {
            let (bullet, start) = numbering.get(&num).and_then(|l| l.get(&level).copied()).unwrap_or((true, 1));
            let checked = task_mark(&mut inlines);
            let kind = match checked {
                Some(_) => ListKind::Task,
                None if bullet => ListKind::Bullet,
                None => ListKind::Ordered(start),
            };
            // Close deeper lists, or lists of another numbering at this depth.
            let depth = lists.iter().position(|(n, l, k, _)| *l >= level && !(*n == num && *l == level && same_kind(*k, kind))).unwrap_or(lists.len());
            close_to(&mut lists, &mut out, depth);
            if lists.last().map(|(n, l, k, _)| (n.as_str(), *l, *k)) != Some((num.as_str(), level, kind)) && !matches!(lists.last(), Some((n, l, k, _)) if *n == num && *l == level && same_kind(*k, kind)) {
                lists.push((num.clone(), level, kind, Vec::new()));
            }
            let layout = Layout { indent: None, ..p.layout.clone() };
            let mut blocks = vec![Block::Paragraph { align: p.align.clone(), layout, inlines }];
            blocks.extend(p.images);
            lists.last_mut().unwrap().3.push(Item { checked: checked.unwrap_or(false), blocks });
            continue;
        }
        close_to(&mut lists, &mut out, 0);
        if p.page_before {
            out.push(Block::PageBreak);
        }
        let text_empty = inlines.iter().all(|i| matches!(i, Inline::Text(t, _) if t.trim().is_empty()));
        if p.rule && text_empty && p.images.is_empty() {
            out.push(Block::Rule);
        } else {
            // A paragraph that only carried a page break is not kept.
            let only_break = inlines.is_empty() && p.images.is_empty() && (p.page_before || p.page_after);
            if !(text_empty && !p.images.is_empty()) && !only_break {
                let (align, layout) = (p.align.clone(), p.layout.clone());
                let block = match p.kind {
                    ParaKind::Heading(level) => Block::Heading { level, align, layout, inlines },
                    ParaKind::Quote => Block::Quote(vec![Block::Paragraph { align, layout, inlines }]),
                    ParaKind::Code => Block::Code { language: None, text: crate::model::plain(&inlines) },
                    ParaKind::Normal => Block::Paragraph { align, layout, inlines },
                };
                push_plain(&mut out, block);
            }
            out.extend(p.images);
        }
        if p.page_after {
            out.push(Block::PageBreak);
        }
    }
    close_to(&mut lists, &mut out, 0);
    out
}

fn same_kind(a: ListKind, b: ListKind) -> bool {
    matches!((a, b), (ListKind::Bullet, ListKind::Bullet) | (ListKind::Task, ListKind::Task) | (ListKind::Ordered(_), ListKind::Ordered(_)))
}

/// How deep elements may nest in a part we read. Word and Excel nest a table
/// or a group a few levels, never a hundred. `roxmltree` recurses once per
/// level, so a file nesting thousands runs a server thread out of stack, which
/// aborts the whole process; a part nested deeper than this is not read.
const MAX_DEPTH: usize = 128;

/// The deepest nesting of start tags in `xml`, counted without building a tree.
fn nesting(xml: &str) -> usize {
    let b = xml.as_bytes();
    let (mut i, mut depth, mut deepest) = (0, 0usize, 0usize);
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &xml[i..];
        // Comments, CDATA and instructions may hold a `<` or `>`; skip them whole.
        let skip = if rest.starts_with("<!--") {
            rest.find("-->").map(|n| n + 3)
        } else if rest.starts_with("<![CDATA[") {
            rest.find("]]>").map(|n| n + 3)
        } else if rest.starts_with("<?") {
            rest.find("?>").map(|n| n + 2)
        } else {
            None
        };
        if let Some(n) = skip {
            i += n;
            continue;
        }
        // A tag ends at the first `>` outside the quotes of its attributes.
        let mut quote = 0u8;
        let mut j = i + 1;
        while j < b.len() {
            match (quote, b[j]) {
                (0, b'"' | b'\'') => quote = b[j],
                (0, b'>') => break,
                (q, c) if q != 0 && c == q => quote = 0,
                _ => {}
            }
            j += 1;
        }
        if rest.starts_with("</") {
            depth = depth.saturating_sub(1);
        } else if !rest.starts_with("<!") && !(j > 0 && b.get(j - 1) == Some(&b'/')) {
            depth += 1;
            deepest = deepest.max(depth);
        }
        i = j + 1;
    }
    deepest
}

/// `Document::parse`, refusing a part nested too deeply to read safely.
pub(crate) fn parse_shallow(xml: &str) -> Option<Document<'_>> {
    if nesting(xml) > MAX_DEPTH {
        return None;
    }
    Document::parse(xml).ok()
}

fn parse_xml(text: &str) -> Result<Document<'_>, String> {
    let depth = nesting(text);
    if depth > MAX_DEPTH {
        return Err(format!("bad XML: elements nested too deeply ({depth} levels, at most {MAX_DEPTH})"));
    }
    roxmltree::Document::parse_with_options(text, roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: 20_000_000 }).map_err(|e| format!("bad XML: {e}"))
}


/// A relationships file: id -> (type, target).
fn read_rels(text: &str) -> Result<HashMap<String, (String, String)>, String> {
    let mut rels = HashMap::new();
    if !text.is_empty() {
        let doc = parse_xml(text)?;
        for r in doc.descendants().filter(|n| n.tag_name().name() == "Relationship") {
            if let (Some(id), Some(kind), Some(target)) = (r.attribute("Id"), r.attribute("Type"), r.attribute("Target")) {
                rels.insert(id.to_string(), (kind.to_string(), target.to_string()));
            }
        }
    }
    Ok(rels)
}

/// A table wider than the text is narrowed to it, its columns in proportion, as
/// Google Docs does. Word lets it run into the margins, which a page here
/// would clip or scroll.
fn fit_tables(blocks: &mut [Block], max: f64) {
    for block in blocks {
        let Block::Table { rows, .. } = block else { continue };
        let Some(first) = rows.first() else { continue };
        let total: u32 = first.iter().filter(|c| c.width.len() == c.colspan as usize).flat_map(|c| c.width.iter()).sum();
        // The table's own borders add a pixel or two to its columns.
        let max = max.floor() - 2.0;
        if f64::from(total) <= max || total == 0 {
            continue;
        }
        let k = max / f64::from(total);
        for cell in rows.iter_mut().flatten() {
            for w in &mut cell.width {
                *w = ((f64::from(*w) * k).round() as u32).max(1);
            }
        }
    }
}

/// Reads a `.docx`. `store` keeps an image's bytes and returns the `src` its
/// node will use.
pub fn import(bytes: &[u8], store: &mut dyn FnMut(Vec<u8>) -> Result<String, String>) -> Result<(Vec<Block>, PageSetup, Report), String> {
    import_with_comments(bytes, store).map(|(blocks, page, _, report)| (blocks, page, report))
}

type Imported = (Vec<Block>, PageSetup, Vec<Thread>, Report);

/// [`import`], with the file's comment threads. The text they are about
/// carries their ids.
pub fn import_with_comments(bytes: &[u8], store: &mut dyn FnMut(Vec<u8>) -> Result<String, String>) -> Result<Imported, String> {
    let zip = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|e| format!("not a .docx package: {e}"))?;
    if zip.len() > MAX_ENTRIES {
        return Err("the package has too many parts".into());
    }
    let mut pkg = Package { zip, images_read: 0 };
    let document = pkg.text("word/document.xml")?.ok_or("not a .docx: word/document.xml is missing")?;
    let rels_text = pkg.text("word/_rels/document.xml.rels")?.unwrap_or_default();
    let styles_text = pkg.text("word/styles.xml")?.unwrap_or_default();
    let numbering_text = pkg.text("word/numbering.xml")?.unwrap_or_default();
    let theme = ThemeFonts::read(&pkg.text("word/theme/theme1.xml")?.unwrap_or_default());
    let (mut base_font, mut base_size) = (None, None);

    let rels = read_rels(&rels_text)?;

    let mut styles = HashMap::new();
    let mut default_para = None;
    // Word's own defaults: single lines, no space around paragraphs.
    let mut defaults = Spacing { before: Some(0.0), after: Some(0.0), line: Some(1.0) };
    if !styles_text.is_empty() {
        let doc = parse_xml(&styles_text)?;
        if let Some(ppr) = doc.descendants().find(|n| is_w(n, "pPrDefault")).and_then(|d| child(d, "pPr")) {
            defaults = Spacing::read(Some(ppr)).or(defaults);
        }
        let rpr = doc.descendants().find(|n| is_w(n, "rPrDefault")).and_then(|d| child(d, "rPr"));
        base_font = theme.font(rpr);
        base_size = size_of(rpr);
        for s in doc.descendants().filter(|n| is_w(n, "style")) {
            let Some(id) = wattr(s, "styleId") else { continue };
            if wattr(s, "type") == Some("paragraph") && matches!(wattr(s, "default"), Some("1" | "true")) {
                default_para = Some(id.to_string());
            }
            let rpr = child(s, "rPr");
            let borders = child(s, "tblPr").and_then(|p| child(p, "tblBorders")).map(borders_show);
            let border_line = child(s, "tblPr")
                .and_then(|p| child(p, "tblBorders"))
                .and_then(|b| b.children().filter(|c| c.is_element()).find(|e| !matches!(wattr(*e, "val"), Some("nil" | "none"))))
                .map(|e| (wattr(e, "color").map(str::to_string), wattr(e, "sz").and_then(|v| v.parse::<f64>().ok())));
            styles.insert(
                id.to_string(),
                StyleInfo {
                    name: child(s, "name").and_then(|n| wattr(n, "val")).unwrap_or(id).to_string(),
                    based_on: child(s, "basedOn").and_then(|n| wattr(n, "val")).map(str::to_string),
                    outline: child(s, "pPr").and_then(|p| child(p, "outlineLvl")).and_then(|o| wattr(o, "val")).and_then(|v| v.parse().ok()),
                    bold: on(rpr, "b"),
                    italic: on(rpr, "i"),
                    num: child(s, "pPr").and_then(|p| child(p, "numPr")).and_then(|n| {
                        let id = child(n, "numId").and_then(|i| wattr(i, "val"))?.to_string();
                        Some((id, child(n, "ilvl").and_then(|i| wattr(i, "val")).and_then(|v| v.parse().ok())))
                    }),
                    spacing: Spacing::read(child(s, "pPr")),
                    borders,
                    border_line,
                    font: theme.font(rpr),
                    color: rpr.and_then(|r| child(r, "color")).and_then(|c| wattr(c, "val")).filter(|c| c.len() == 6 && *c != "auto").map(|c| format!("#{}", c.to_ascii_lowercase())),
                    size: size_of(rpr),
                },
            );
        }
    }

    let mut numbering: HashMap<String, HashMap<u32, (bool, u32)>> = HashMap::new();
    if !numbering_text.is_empty() {
        let doc = parse_xml(&numbering_text)?;
        let mut abstracts: HashMap<String, HashMap<u32, (bool, u32)>> = HashMap::new();
        for a in doc.descendants().filter(|n| is_w(n, "abstractNum")) {
            let Some(id) = wattr(a, "abstractNumId") else { continue };
            let mut levels = HashMap::new();
            for l in a.children().filter(|c| is_w(c, "lvl")) {
                let ilvl = wattr(l, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0);
                let fmt = child(l, "numFmt").and_then(|f| wattr(f, "val")).unwrap_or("decimal");
                let start = child(l, "start").and_then(|f| wattr(f, "val")).and_then(|v| v.parse().ok()).unwrap_or(1);
                levels.insert(ilvl, (matches!(fmt, "bullet" | "none"), start));
            }
            abstracts.insert(id.to_string(), levels);
        }
        for n in doc.descendants().filter(|n| is_w(n, "num")) {
            let Some(id) = wattr(n, "numId") else { continue };
            let Some(abs) = child(n, "abstractNumId").and_then(|a| wattr(a, "val")) else { continue };
            let mut levels = abstracts.get(abs).cloned().unwrap_or_default();
            for o in n.children().filter(|c| is_w(c, "lvlOverride")) {
                let ilvl = wattr(o, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0);
                if let Some(start) = child(o, "startOverride").and_then(|s| wattr(s, "val")).and_then(|v| v.parse().ok()) {
                    levels.entry(ilvl).or_insert((false, 1)).1 = start;
                }
            }
            numbering.insert(id.to_string(), levels);
        }
    }

    let extended = pkg.text("word/commentsExtended.xml")?;
    let comments = match pkg.text("word/comments.xml")? {
        Some(xml) => docx_comments::read(&xml, extended.as_deref(), |i| format!("cdocx{i}")),
        None => Default::default(),
    };
    let doc = parse_xml(&document)?;
    let body = doc.descendants().find(|n| is_w(n, "body")).ok_or("the document has no body")?;
    let mut reader = Reader { rels, styles, default_para, numbering, pkg: &mut pkg, store, report: Report::default(), defaults, page: None, theme, base_font, base_size, instr: None, skip_result: false, comments, commented: vec![], points: vec![], carried: vec![] };
    let mut pieces = Vec::new();
    reader.pieces(body, &mut pieces);
    let mut page = reader.page.clone().unwrap_or_default();
    // A header or footer carries no comments.
    reader.commented.clear();
    reader.carried.clear();
    let threads = std::mem::take(&mut reader.comments).threads;
    // The last section's header and footer are the document's.
    if let Some(sect) = body.children().find(|n| is_w(n, "sectPr")) {
        (page.header, page.footer) = (reader.part(sect, "header", "default")?, reader.part(sect, "footer", "default")?);
        page.first_page = child(sect, "titlePg").is_some_and(|t| !matches!(wattr(t, "val"), Some("0" | "false")));
        if page.first_page {
            (page.first_header, page.first_footer) = (reader.part(sect, "header", "first")?, reader.part(sect, "footer", "first")?);
        }
        // Word uses a section's even parts only when its settings say so.
        let settings = reader.pkg.text("word/settings.xml")?.unwrap_or_default();
        page.even_pages = parse_xml(&settings).is_ok_and(|doc| child(doc.root_element(), "evenAndOddHeaders").is_some_and(|t| !matches!(wattr(t, "val"), Some("0" | "false"))));
        if page.even_pages {
            (page.even_header, page.even_footer) = (reader.part(sect, "header", "even")?, reader.part(sect, "footer", "even")?);
        }
    }
    let numbering = std::mem::take(&mut reader.numbering);
    let mut report = std::mem::take(&mut reader.report);
    for _ in threads.iter().filter(|t| t.quote.is_empty()) {
        report.add(Left::CommentWithoutText);
    }
    page.color = doc.root_element().children().find(|n| is_w(n, "background")).and_then(|b| wattr(b, "color")).filter(|c| !c.eq_ignore_ascii_case("auto")).and_then(hex_color).filter(|c| c != "#ffffff");
    let mut blocks = normalize(assemble(pieces, &numbering));
    fit_tables(&mut blocks, (page.width - page.left - page.right) * 96.0 / 25.4);
    Ok((blocks, page, threads, report))
}

#[cfg(test)]
mod nesting_tests {
    use super::nesting;

    #[test]
    fn counts_start_tags_only() {
        assert_eq!(nesting("<a><b/><c></c></a>"), 2);
        assert_eq!(nesting("<?xml version=\"1.0\"?><a><b><c/></b></a>"), 2);
        // A `>` in an attribute, a `<` in a comment or CDATA, and a DOCTYPE do not count.
        assert_eq!(nesting("<a x=\"1>2\" y='<b>'><!-- <c><d> --><![CDATA[<e><f>]]></a>"), 1);
        assert_eq!(nesting("<!DOCTYPE a><a/>"), 0);
        assert_eq!(nesting(""), 0);
        assert_eq!(nesting("<a><b>"), 2);
    }
}
