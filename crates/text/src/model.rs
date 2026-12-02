//! The document as plain Rust values: what the Yjs content, Markdown, HTML and
//! `.docx` are converted to and from.
//!
//! It follows the editor's schema (see `web/src/text/extensions.ts`). Anything
//! written into the Yjs document must satisfy that schema, or the editor drops
//! it: [`normalize`] makes a tree valid before it is written.

/// Inline formatting of a run of text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
    pub color: Option<String>,
    pub highlight: Option<String>,
    /// A `highlight` mark without a colour.
    pub highlight_plain: bool,
    /// The comment thread this text belongs to.
    pub comment: Option<String>,
    /// A font family name, as CSS writes it (`Arial`).
    pub font_family: Option<String>,
    /// A font size in points.
    pub font_size: Option<u32>,
    pub superscript: bool,
    pub subscript: bool,
}

impl Marks {
    pub fn is_plain(&self) -> bool {
        *self == Marks::default()
    }
}

/// How a paragraph or heading sits on the page, beyond its alignment.
/// Lengths are in points.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// Line spacing as a multiple of the font's line (1.15, 2).
    pub line_height: Option<f64>,
    pub space_before: Option<f64>,
    pub space_after: Option<f64>,
    /// Left indent.
    pub indent: Option<f64>,
}

impl Layout {
    pub fn is_empty(&self) -> bool {
        *self == Layout::default()
    }
}

/// Paper and margins for printing and export. Lengths in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSetup {
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Default for PageSetup {
    /// A4 with one-inch margins, as Google Docs starts.
    fn default() -> Self {
        PageSetup { width: 210.0, height: 297.0, top: 25.4, right: 25.4, bottom: 25.4, left: 25.4 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String, Marks),
    Break,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    /// Numbered, starting at this number.
    Ordered(u32),
    /// Checkboxes.
    Task,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Only meaningful in a task list.
    pub checked: bool,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub header: bool,
    pub colspan: u32,
    pub rowspan: u32,
    pub blocks: Vec<Block>,
}

impl Cell {
    pub fn new(header: bool, blocks: Vec<Block>) -> Cell {
        Cell { header, colspan: 1, rowspan: 1, blocks }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph { align: Option<String>, layout: Layout, inlines: Vec<Inline> },
    Heading { level: u8, align: Option<String>, layout: Layout, inlines: Vec<Inline> },
    List { kind: ListKind, items: Vec<Item> },
    Quote(Vec<Block>),
    Code { language: Option<String>, text: String },
    Rule,
    /// `width` and `height` in CSS pixels, when the image was sized.
    Image { src: String, alt: Option<String>, title: Option<String>, width: Option<u32>, height: Option<u32> },
    Table { rows: Vec<Vec<Cell>>, borderless: bool },
    /// The next block starts a new page when printed or exported.
    PageBreak,
    /// A node this code does not know, by its name. Read, never written.
    Other(String),
}

impl Block {
    pub fn paragraph(inlines: Vec<Inline>) -> Block {
        Block::Paragraph { align: None, layout: Layout::default(), inlines }
    }

    pub fn table(rows: Vec<Vec<Cell>>) -> Block {
        Block::Table { rows, borderless: false }
    }

    pub fn image(src: impl Into<String>, alt: Option<String>) -> Block {
        Block::Image { src: src.into(), alt, title: None, width: None, height: None }
    }

    /// The node name the editor uses for this block.
    pub fn kind(&self) -> &str {
        match self {
            Block::Paragraph { .. } => "paragraph",
            Block::Heading { .. } => "heading",
            Block::List { kind: ListKind::Bullet, .. } => "bulletList",
            Block::List { kind: ListKind::Ordered(_), .. } => "orderedList",
            Block::List { kind: ListKind::Task, .. } => "taskList",
            Block::Quote(_) => "blockquote",
            Block::Code { .. } => "codeBlock",
            Block::Rule => "horizontalRule",
            Block::Image { .. } => "image",
            Block::Table { .. } => "table",
            Block::PageBreak => "pageBreak",
            Block::Other(name) => name,
        }
    }
}

/// The text of some inlines, without formatting.
pub fn plain(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for i in inlines {
        match i {
            Inline::Text(t, _) => out.push_str(t),
            Inline::Break => out.push('\n'),
        }
    }
    out
}

/// The text of blocks, one block per line.
pub fn plain_blocks(blocks: &[Block]) -> String {
    let mut lines = Vec::new();
    for b in blocks {
        match b {
            Block::Paragraph { inlines, .. } | Block::Heading { inlines, .. } => lines.push(plain(inlines)),
            Block::List { items, .. } => items.iter().for_each(|i| lines.push(plain_blocks(&i.blocks))),
            Block::Quote(inner) => lines.push(plain_blocks(inner)),
            Block::Code { text, .. } => lines.push(text.clone()),
            Block::Table { rows, .. } => {
                for row in rows {
                    lines.push(row.iter().map(|c| plain_blocks(&c.blocks)).collect::<Vec<_>>().join("\t"));
                }
            }
            Block::Image { alt, .. } => lines.push(alt.clone().unwrap_or_default()),
            Block::Rule | Block::PageBreak | Block::Other(_) => {}
        }
    }
    lines.join("\n")
}

/// Joins neighbouring runs with the same formatting and drops empty ones.
pub fn tidy(inlines: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(inlines.len());
    for i in inlines {
        match (out.last_mut(), i) {
            (_, Inline::Text(t, _)) if t.is_empty() => {}
            (Some(Inline::Text(prev, pm)), Inline::Text(t, m)) if *pm == m => prev.push_str(&t),
            (_, i) => out.push(i),
        }
    }
    out
}

/// Makes a tree valid for the editor's schema: list items and table cells start
/// with a paragraph or hold at least one block, code has no formatting, nothing
/// is empty that may not be.
pub fn normalize(blocks: Vec<Block>) -> Vec<Block> {
    blocks.into_iter().filter_map(normalize_block).collect()
}

fn normalize_block(block: Block) -> Option<Block> {
    Some(match block {
        Block::Paragraph { align, layout, inlines } => Block::Paragraph { align, layout, inlines: tidy(inlines) },
        Block::Heading { level, align, layout, inlines } => Block::Heading { level: level.clamp(1, 6), align, layout, inlines: tidy(inlines) },
        Block::List { kind, items } => {
            let items: Vec<Item> = items
                .into_iter()
                .map(|item| {
                    let mut blocks = normalize(item.blocks);
                    // A list item's first child must be a paragraph.
                    if !matches!(blocks.first(), Some(Block::Paragraph { .. })) {
                        let first = match blocks.first() {
                            Some(Block::Heading { inlines, .. }) => Some(Block::paragraph(inlines.clone())),
                            _ => None,
                        };
                        match first {
                            Some(p) => blocks[0] = p,
                            None => blocks.insert(0, Block::paragraph(vec![])),
                        }
                    }
                    Item { checked: item.checked, blocks }
                })
                .collect();
            if items.is_empty() {
                return None;
            }
            Block::List { kind, items }
        }
        Block::Quote(inner) => {
            let mut inner = normalize(inner);
            if inner.is_empty() {
                inner.push(Block::paragraph(vec![]));
            }
            Block::Quote(inner)
        }
        Block::Table { rows, borderless } => {
            let rows: Vec<Vec<Cell>> = rows
                .into_iter()
                .filter(|r| !r.is_empty())
                .map(|row| {
                    row.into_iter()
                        .map(|cell| {
                            let mut blocks: Vec<Block> = normalize(cell.blocks).into_iter().filter(|b| !matches!(b, Block::Table { .. } | Block::PageBreak)).collect();
                            if blocks.is_empty() {
                                blocks.push(Block::paragraph(vec![]));
                            }
                            Cell { header: cell.header, colspan: cell.colspan.max(1), rowspan: cell.rowspan.max(1), blocks }
                        })
                        .collect()
                })
                .collect();
            if rows.is_empty() {
                return None;
            }
            Block::Table { rows, borderless }
        }
        Block::Image { src, alt, title, width, height } => {
            if src.is_empty() {
                return None;
            }
            Block::Image { src, alt, title, width, height }
        }
        Block::Other(_) => return None,
        b @ (Block::Code { .. } | Block::Rule | Block::PageBreak) => b,
    })
}
