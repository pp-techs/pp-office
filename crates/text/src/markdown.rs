//! Markdown in and out: how agents read and write text documents.
//!
//! Output is CommonMark with GitHub tables, strikethrough and task lists.
//! Underline, highlight, superscript and subscript have no Markdown, so they
//! are written as `<u>`, `<mark>`, `<sup>`, `<sub>` and read back the same way;
//! a page break is `<!-- page break -->` and a table of contents
//! `<!-- table of contents -->`. Colours, fonts, alignment, spacing,
//! image sizes and comments are not carried.

use std::collections::VecDeque;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::model::{normalize, Block, Cell, Inline, Item, ListKind, Marks};

// ---- writing ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Delim {
    Link,
    Bold,
    Italic,
    Strike,
    Underline,
    Highlight,
    Sup,
    Sub,
    Code,
}

fn wanted(m: &Marks) -> Vec<Delim> {
    let mut v = Vec::new();
    if m.link.is_some() {
        v.push(Delim::Link);
    }
    if m.bold {
        v.push(Delim::Bold);
    }
    if m.italic {
        v.push(Delim::Italic);
    }
    if m.strike {
        v.push(Delim::Strike);
    }
    if m.underline {
        v.push(Delim::Underline);
    }
    if m.highlight.is_some() || m.highlight_plain {
        v.push(Delim::Highlight);
    }
    if m.superscript {
        v.push(Delim::Sup);
    }
    if m.subscript {
        v.push(Delim::Sub);
    }
    if m.code {
        v.push(Delim::Code);
    }
    v
}

fn open(d: Delim) -> &'static str {
    match d {
        Delim::Link => "[",
        Delim::Bold => "**",
        Delim::Italic => "*",
        Delim::Strike => "~~",
        Delim::Underline => "<u>",
        Delim::Highlight => "<mark>",
        Delim::Sup => "<sup>",
        Delim::Sub => "<sub>",
        Delim::Code => "`",
    }
}

fn close(d: Delim, link: &Option<String>) -> String {
    match d {
        Delim::Link => format!("]({})", link_target(link.as_deref().unwrap_or(""))),
        Delim::Bold => "**".into(),
        Delim::Italic => "*".into(),
        Delim::Strike => "~~".into(),
        Delim::Underline => "</u>".into(),
        Delim::Highlight => "</mark>".into(),
        Delim::Sup => "</sup>".into(),
        Delim::Sub => "</sub>".into(),
        Delim::Code => "`".into(),
    }
}

fn link_target(href: &str) -> String {
    if href.contains([' ', '(', ')', '<', '>']) {
        format!("<{}>", href.replace('<', "%3C").replace('>', "%3E"))
    } else {
        href.to_string()
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '~' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Text that would start a block construct at the start of a line is escaped.
fn escape_line_start(line: String) -> String {
    let t = line.trim_start();
    let starts_block = t.starts_with('#')
        || t.starts_with("- ")
        || t.starts_with("+ ")
        || t == "-"
        || t.starts_with("---")
        || t.starts_with("===")
        || {
            let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
            digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
        };
    if !starts_block {
        return line;
    }
    let lead = line.len() - t.len();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        format!("{}{}\\{}", &line[..lead], &t[..digits], &t[digits..])
    } else {
        format!("{}\\{}", &line[..lead], t)
    }
}

/// Inline content as Markdown. `br` is what a line break becomes.
pub fn inlines_md(inlines: &[Inline], br: &str) -> String {
    // Spaces at the edges of a formatted run go outside its delimiters.
    // The flag marks a run written as it is (an image).
    let mut runs: Vec<(String, Marks, bool)> = Vec::new();
    for i in inlines {
        match i {
            Inline::Break => runs.push(("\n".into(), Marks::default(), false)),
            // Only headers and footers have one; Markdown has neither.
            Inline::PageNumber | Inline::PageCount => {}
            Inline::Image { src, alt, .. } => runs.push((image_md(src, alt, &None), Marks::default(), true)),
            Inline::Text(t, m) => {
                let m = Marks { comment: None, color: None, ..m.clone() };
                if m.code || m.is_plain() {
                    runs.push((t.clone(), m, false));
                    continue;
                }
                let core = t.trim();
                let lead = &t[..t.len() - t.trim_start().len()];
                let trail = &t[t.trim_end().len()..];
                let edge = Marks { link: m.link.clone(), ..Marks::default() };
                if !lead.is_empty() {
                    runs.push((lead.into(), edge.clone(), false));
                }
                if !core.is_empty() {
                    runs.push((core.into(), m, false));
                }
                if !trail.is_empty() {
                    runs.push((trail.into(), edge, false));
                }
            }
        }
    }
    let mut out = String::new();
    let mut stack: Vec<Delim> = Vec::new();
    let mut link: Option<String> = None;
    for (text, marks, raw) in &runs {
        if text == "\n" && marks.is_plain() {
            while let Some(d) = stack.pop() {
                out.push_str(&close(d, &link));
            }
            out.push_str(br);
            continue;
        }
        let want = wanted(marks);
        // Keep the longest prefix of open delimiters that is still wanted.
        let mut keep = 0;
        while keep < stack.len() && keep < want.len() && stack[keep] == want[keep] && !(stack[keep] == Delim::Link && link != marks.link) {
            keep += 1;
        }
        while stack.len() > keep {
            let d = stack.pop().unwrap();
            out.push_str(&close(d, &link));
        }
        for d in &want[keep..] {
            out.push_str(open(*d));
            stack.push(*d);
        }
        link = marks.link.clone();
        if *raw {
            out.push_str(text);
        } else if marks.code {
            out.push_str(&text.replace('`', "'"));
        } else {
            out.push_str(&escape(text));
        }
    }
    while let Some(d) = stack.pop() {
        out.push_str(&close(d, &link));
    }
    out
}

fn indent(text: &str, first: &str, rest: &str) -> String {
    let mut out = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if line.is_empty() {
            continue;
        }
        out.push_str(if i == 0 { first } else { rest });
        out.push_str(line);
    }
    if text.is_empty() {
        out.push_str(first.trim_end());
    }
    out
}

fn image_md(src: &str, alt: &Option<String>, title: &Option<String>) -> String {
    let alt = escape(alt.as_deref().unwrap_or(""));
    match title {
        Some(t) => format!("![{alt}]({} \"{}\")", link_target(src), t.replace('"', "'")),
        None => format!("![{alt}]({})", link_target(src)),
    }
}

fn cell_md(cell: &Cell) -> String {
    let parts: Vec<String> = cell
        .blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph { inlines, .. } | Block::Heading { inlines, .. } => inlines_md(inlines, "<br>"),
            Block::Image { src, alt, title, .. } => image_md(src, alt, title),
            other => block_md(other).replace('\n', "<br>"),
        })
        .collect();
    parts.join("<br>").replace('|', "\\|")
}

pub fn block_md(block: &Block) -> String {
    block_md_alt(block, false)
}

/// `alt` writes a list with the other marker (`*`, `)`), so it does not merge
/// with a list just before it.
fn block_md_alt(block: &Block, alt: bool) -> String {
    match block {
        Block::Paragraph { inlines, .. } => escape_line_start(inlines_md(inlines, "\\\n")),
        Block::Heading { level, inlines, .. } => format!("{} {}", "#".repeat(*level as usize), inlines_md(inlines, " ")),
        Block::List { kind, items } => {
            let mut lines = Vec::new();
            for (i, item) in items.iter().enumerate() {
                let bullet = if alt { "*" } else { "-" };
                let marker = match kind {
                    ListKind::Bullet => format!("{bullet} "),
                    ListKind::Ordered(start) => format!("{}{} ", *start as usize + i, if alt { ")" } else { "." }),
                    ListKind::Task => format!("{bullet} [{}] ", if item.checked { "x" } else { " " }),
                };
                let pad = " ".repeat(if *kind == ListKind::Task { 2 } else { marker.len() });
                let mut body = String::new();
                let mut alt_next = false;
                for (j, b) in item.blocks.iter().enumerate() {
                    if j > 0 {
                        body.push_str(if matches!(b, Block::List { .. }) { "\n" } else { "\n\n" });
                        alt_next = merges(&item.blocks[j - 1], b) && !alt_next;
                    }
                    body.push_str(&block_md_alt(b, alt_next));
                }
                lines.push(indent(&body, &marker, &pad));
            }
            lines.join("\n")
        }
        Block::Quote(inner) => {
            let body = blocks_md(inner);
            body.split('\n').map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") }).collect::<Vec<_>>().join("\n")
        }
        Block::Code { language, text } => {
            let mut fence = "```".to_string();
            while text.contains(&fence) {
                fence.push('`');
            }
            format!("{fence}{}\n{text}\n{fence}", language.as_deref().unwrap_or(""))
        }
        Block::Rule => "---".into(),
        Block::Image { src, alt, title, .. } => image_md(src, alt, title),
        Block::PageBreak => PAGE_BREAK.into(),
        Block::Toc => TOC.into(),
        Block::Table { rows, .. } => {
            let width = rows.iter().map(|r| r.len()).max().unwrap_or(0).max(1);
            let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
            let row_cells = |r: &Vec<Cell>| {
                let mut v: Vec<String> = r.iter().map(cell_md).collect();
                v.resize(width, String::new());
                v
            };
            let mut out = vec![line(row_cells(&rows[0])), line(vec!["---".to_string(); width])];
            for r in &rows[1..] {
                out.push(line(row_cells(r)));
            }
            out.join("\n")
        }
        Block::Other(_) => String::new(),
    }
}

/// Whether Markdown would read two neighbouring lists as one.
fn merges(prev: &Block, next: &Block) -> bool {
    match (prev, next) {
        (Block::List { kind: a, .. }, Block::List { kind: b, .. }) => matches!(a, ListKind::Ordered(_)) == matches!(b, ListKind::Ordered(_)),
        _ => false,
    }
}

pub fn blocks_md(blocks: &[Block]) -> String {
    let mut out = Vec::new();
    let mut alt = false;
    for (i, b) in blocks.iter().enumerate() {
        alt = i > 0 && merges(&blocks[i - 1], b) && !alt;
        let md = block_md_alt(b, alt);
        if !md.is_empty() {
            out.push(md);
        }
    }
    out.join("\n\n")
}

// ---- reading ----

enum Frame {
    /// Collects inlines: a paragraph, a heading or a table cell.
    Inlines(Vec<Inline>),
    Quote(Vec<Block>),
    List { start: Option<u64>, items: Vec<Item>, task: bool },
    Item { checked: Option<bool>, blocks: Vec<Block>, loose: Vec<Inline> },
    Code { language: Option<String>, text: String },
    Table { rows: Vec<Vec<Cell>> },
    Row(Vec<Cell>),
    Image { src: String, title: String, alt: String },
}

struct Reader {
    stack: Vec<Frame>,
    out: Vec<Block>,
    marks: Marks,
    in_head: bool,
    /// Images met inside paragraphs, in order, until the paragraph is split.
    images: VecDeque<Block>,
}

impl Reader {
    fn push_block(&mut self, block: Block) {
        let images = &mut self.images;
        for frame in self.stack.iter_mut().rev() {
            match frame {
                Frame::Quote(blocks) => return blocks.push(block),
                Frame::Item { blocks, loose, .. } => {
                    if !loose.is_empty() {
                        blocks.extend(split_images(std::mem::take(loose), images));
                    }
                    return blocks.push(block);
                }
                Frame::Inlines(_) | Frame::Image { .. } | Frame::Row(_) | Frame::Table { .. } | Frame::List { .. } | Frame::Code { .. } => continue,
            }
        }
        self.out.push(block);
    }

    fn push_inline(&mut self, inline: Inline) {
        match self.stack.last_mut() {
            Some(Frame::Inlines(v)) => v.push(inline),
            Some(Frame::Item { loose, .. }) => loose.push(inline),
            Some(Frame::Image { alt, .. }) => alt.push_str(&crate::model::plain(&[inline])),
            Some(Frame::Code { text, .. }) => text.push_str(&crate::model::plain(&[inline])),
            _ => {
                // Text outside any block: give it a paragraph.
                self.stack.push(Frame::Inlines(vec![inline]));
                let Some(Frame::Inlines(v)) = self.stack.pop() else { unreachable!() };
                self.push_block(Block::paragraph(v));
            }
        }
    }

    fn text(&mut self, t: &str) {
        if let Some(Frame::Code { text, .. }) = self.stack.last_mut() {
            text.push_str(t);
            return;
        }
        self.push_inline(Inline::Text(t.to_string(), self.marks.clone()));
    }

    fn html(&mut self, h: &str) {
        match h.trim().to_ascii_lowercase().as_str() {
            "<u>" => self.marks.underline = true,
            "</u>" => self.marks.underline = false,
            "<mark>" => self.marks.highlight_plain = true,
            "</mark>" => self.marks.highlight_plain = false,
            "<sup>" => self.marks.superscript = true,
            "</sup>" => self.marks.superscript = false,
            "<sub>" => self.marks.subscript = true,
            "</sub>" => self.marks.subscript = false,
            t @ (PAGE_BREAK | TOC) => {
                // Lifted out of its paragraph like an image.
                self.push_inline(Inline::Text(IMAGE_MARK.into(), Marks::default()));
                self.images.push_back(if t == TOC { Block::Toc } else { Block::PageBreak });
            }
            "<br>" | "<br/>" | "<br />" => self.push_inline(Inline::Break),
            _ => self.text(h),
        }
    }

    fn event(&mut self, ev: Event) {
        match ev {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => self.text(&t),
            Event::Code(t) => {
                let marks = Marks { code: true, ..self.marks.clone() };
                self.push_inline(Inline::Text(t.to_string(), marks));
            }
            Event::InlineMath(t) | Event::DisplayMath(t) => self.text(&t),
            Event::Html(h) | Event::InlineHtml(h) => self.html(&h),
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.push_inline(Inline::Break),
            Event::Rule => self.push_block(Block::Rule),
            Event::TaskListMarker(done) => {
                for frame in self.stack.iter_mut().rev() {
                    if let Frame::Item { checked, .. } = frame {
                        *checked = Some(done);
                        break;
                    }
                }
            }
            Event::FootnoteReference(r) => self.text(&format!("[^{r}]")),
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph | Tag::Heading { .. } | Tag::TableCell => self.stack.push(Frame::Inlines(vec![])),
            Tag::BlockQuote(_) => self.stack.push(Frame::Quote(vec![])),
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    CodeBlockKind::Fenced(l) if !l.trim().is_empty() => Some(l.split_whitespace().next().unwrap_or("").to_string()),
                    _ => None,
                };
                self.stack.push(Frame::Code { language, text: String::new() });
            }
            Tag::List(start) => self.stack.push(Frame::List { start, items: vec![], task: false }),
            Tag::Item => self.stack.push(Frame::Item { checked: None, blocks: vec![], loose: vec![] }),
            Tag::Table(_) => self.stack.push(Frame::Table { rows: vec![] }),
            Tag::TableHead => {
                self.in_head = true;
                self.stack.push(Frame::Row(vec![]));
            }
            Tag::TableRow => self.stack.push(Frame::Row(vec![])),
            Tag::Emphasis => self.marks.italic = true,
            Tag::Strong => self.marks.bold = true,
            Tag::Strikethrough => self.marks.strike = true,
            Tag::Link { dest_url, .. } => self.marks.link = Some(dest_url.to_string()),
            Tag::Image { dest_url, title, .. } => self.stack.push(Frame::Image { src: dest_url.to_string(), title: title.to_string(), alt: String::new() }),
            Tag::HtmlBlock => self.stack.push(Frame::Inlines(vec![])),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => {
                if let Some(Frame::Inlines(v)) = self.stack.pop() {
                    for b in split_images(v, &mut self.images) {
                        self.push_block(b);
                    }
                }
            }
            TagEnd::Heading(level) => {
                if let Some(Frame::Inlines(v)) = self.stack.pop() {
                    self.push_block(Block::Heading { level: level as u8, align: None, layout: Default::default(), inlines: v });
                }
            }
            TagEnd::TableCell => {
                if let Some(Frame::Inlines(v)) = self.stack.pop() {
                    let header = self.in_head;
                    if let Some(Frame::Row(cells)) = self.stack.last_mut() {
                        cells.push(Cell::new(header, split_images(v, &mut self.images)));
                    }
                }
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                self.in_head = false;
                if let Some(Frame::Row(cells)) = self.stack.pop() {
                    if let Some(Frame::Table { rows }) = self.stack.last_mut() {
                        rows.push(cells);
                    }
                }
            }
            TagEnd::Table => {
                if let Some(Frame::Table { rows }) = self.stack.pop() {
                    self.push_block(Block::table(rows));
                }
            }
            TagEnd::BlockQuote(_) => {
                if let Some(Frame::Quote(blocks)) = self.stack.pop() {
                    self.push_block(Block::Quote(blocks));
                }
            }
            TagEnd::CodeBlock => {
                if let Some(Frame::Code { language, mut text }) = self.stack.pop() {
                    if text.ends_with('\n') {
                        text.pop();
                    }
                    self.push_block(Block::Code { language, text });
                }
            }
            TagEnd::Item => {
                if let Some(Frame::Item { checked, mut blocks, loose }) = self.stack.pop() {
                    if !loose.is_empty() {
                        blocks.extend(split_images(loose, &mut self.images));
                    }
                    if let Some(Frame::List { items, task, .. }) = self.stack.last_mut() {
                        *task |= checked.is_some();
                        items.push(Item { checked: checked.unwrap_or(false), blocks });
                    }
                }
            }
            TagEnd::List(_) => {
                if let Some(Frame::List { start, items, task }) = self.stack.pop() {
                    let kind = if task {
                        ListKind::Task
                    } else {
                        match start {
                            Some(n) => ListKind::Ordered(n.min(u32::MAX as u64) as u32),
                            None => ListKind::Bullet,
                        }
                    };
                    self.push_block(Block::List { kind, items });
                }
            }
            TagEnd::Emphasis => self.marks.italic = false,
            TagEnd::Strong => self.marks.bold = false,
            TagEnd::Strikethrough => self.marks.strike = false,
            TagEnd::Link => self.marks.link = None,
            TagEnd::Image => {
                if let Some(Frame::Image { src, title, alt }) = self.stack.pop() {
                    let image = Block::Image { src, alt: Some(alt).filter(|a| !a.is_empty()), title: Some(title).filter(|t| !t.is_empty()), width: None, height: None };
                    // Held as a marker inline; lifted out when its paragraph ends.
                    self.push_inline(Inline::Text(IMAGE_MARK.into(), Marks::default()));
                    self.images.push_back(image);
                }
            }
            _ => {}
        }
    }
}

/// How a page break is written.
const PAGE_BREAK: &str = "<!-- page break -->";
/// How a table of contents is written: its entries are the headings.
const TOC: &str = "<!-- table of contents -->";

/// Stands for an image (or page break) inside a paragraph until the paragraph is split.
const IMAGE_MARK: &str = "\u{fffc}";

/// Splits inlines at image markers. A picture alone in its paragraph becomes a
/// block; pictures beside text or each other stay in the line, as in Google
/// Docs. Page breaks and tables of contents are always lifted out.
fn split_images(inlines: Vec<Inline>, images: &mut VecDeque<Block>) -> Vec<Block> {
    let marks = inlines.iter().map(|i| if let Inline::Text(t, _) = i { t.matches(IMAGE_MARK).count() } else { 0 }).sum::<usize>();
    let only_pictures = images.iter().take(marks).all(|b| matches!(b, Block::Image { .. }));
    let words = inlines.iter().any(|i| match i {
        Inline::Text(t, _) => !t.replace(IMAGE_MARK, "").trim().is_empty(),
        _ => true,
    });
    if marks > 0 && only_pictures && (marks > 1 || words) {
        let mut out = Vec::new();
        for i in inlines {
            match i {
                Inline::Text(t, m) if t.contains(IMAGE_MARK) => {
                    let mut parts = t.split(IMAGE_MARK).peekable();
                    while let Some(part) = parts.next() {
                        if !part.is_empty() {
                            out.push(Inline::Text(part.to_string(), m.clone()));
                        }
                        if parts.peek().is_some() {
                            if let Some(Block::Image { src, alt, width, height, .. }) = images.pop_front() {
                                out.push(Inline::Image { src, alt, width, height });
                            }
                        }
                    }
                }
                other => out.push(other),
            }
        }
        return vec![Block::paragraph(out)];
    }
    let mut out = Vec::new();
    let mut current = Vec::new();
    for i in inlines {
        match i {
            Inline::Text(t, m) if t.contains(IMAGE_MARK) => {
                let mut parts = t.split(IMAGE_MARK).peekable();
                while let Some(part) = parts.next() {
                    if !part.is_empty() {
                        current.push(Inline::Text(part.to_string(), m.clone()));
                    }
                    if parts.peek().is_some() {
                        if current.iter().any(|i| !matches!(i, Inline::Text(t, _) if t.trim().is_empty())) {
                            out.push(Block::paragraph(std::mem::take(&mut current)));
                        }
                        current.clear();
                        if let Some(img) = images.pop_front() {
                            out.push(img);
                        }
                    }
                }
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() || out.is_empty() {
        out.push(Block::paragraph(current));
    }
    out
}

/// Reads Markdown into blocks that are valid for the editor.
pub fn parse(markdown: &str) -> Vec<Block> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut reader = Reader { stack: Vec::new(), out: Vec::new(), marks: Marks::default(), in_head: false, images: VecDeque::new() };
    for ev in Parser::new_ext(markdown, options) {
        reader.event(ev);
    }
    // Anything left open (malformed input) still counts.
    while let Some(frame) = reader.stack.pop() {
        if let Frame::Inlines(v) = frame {
            for b in split_images(v, &mut reader.images) {
                reader.push_block(b);
            }
        }
    }
    normalize(reader.out)
}
