//! The document as plain Rust values: what the Yjs content, Markdown, HTML and
//! `.docx` are converted to and from.
//!
//! It follows the editor's schema (see `web/src/text/extensions.ts`). Anything
//! written into the Yjs document must satisfy that schema, or the editor drops
//! it: [`normalize`] makes a tree valid before it is written.

/// Families that come in more than normal and bold, as the web client's
/// catalog (`web/src/fonts-catalog.ts`) has them. Word has no weights: such
/// text is written with the face's own name, `Roboto Medium`.
pub const WEIGHTED_FONTS: &[&str] = &[
    "Be Vietnam Pro", "Barlow", "Comfortaa", "Dancing Script", "EB Garamond", "Fira Sans", "IBM Plex Mono", "IBM Plex Sans", "Inconsolata", "Inter",
    "Josefin Sans", "Lora", "Merriweather", "Montserrat", "Mulish", "Noto Sans", "Noto Serif", "Nunito", "Open Sans", "Oswald", "Playfair Display",
    "Quicksand", "Raleway", "Roboto", "Roboto Mono", "Source Sans 3", "Source Serif 4", "Work Sans",
];

pub const WEIGHT_NAMES: &[(u32, &str)] = &[(300, "Light"), (500, "Medium"), (600, "SemiBold"), (800, "ExtraBold")];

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
    /// A weight within the family (300, 500), when neither normal nor bold.
    pub font_weight: Option<u32>,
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
    /// Left indent: where the lines after the first start.
    pub indent: Option<f64>,
    /// Where the first line starts, from the left indent: positive indents
    /// it, negative hangs it out (as Word's `firstLine` and `hanging`).
    pub first_line: Option<f64>,
    /// Right indent.
    pub indent_right: Option<f64>,
}

impl Layout {
    pub fn is_empty(&self) -> bool {
        *self == Layout::default()
    }
}

/// Paper, margins and page colour for printing and export. Lengths in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSetup {
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
    /// `#rrggbb`; none is white.
    pub color: Option<String>,
    /// What every page shows above and below its text.
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
    /// Whether the first page shows the two below instead.
    pub first_page: bool,
    pub first_header: Vec<Block>,
    pub first_footer: Vec<Block>,
    /// Whether even pages show the two below instead.
    pub even_pages: bool,
    pub even_header: Vec<Block>,
    pub even_footer: Vec<Block>,
}

impl Default for PageSetup {
    /// A4 with one-inch margins, as Google Docs starts.
    fn default() -> Self {
        PageSetup { width: 210.0, height: 297.0, top: 25.4, right: 25.4, bottom: 25.4, left: 25.4, color: None, header: vec![], footer: vec![], first_page: false, first_header: vec![], first_footer: vec![], even_pages: false, even_header: vec![], even_footer: vec![] }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String, Marks),
    Break,
    /// The number of the page it is printed on (headers and footers).
    PageNumber,
    /// How many pages there are (headers and footers).
    PageCount,
    /// A picture that sits in the line, as Word and Google Docs place one
    /// beside text or other pictures. `width` and `height` in CSS pixels.
    Image { src: String, alt: Option<String>, width: Option<u32>, height: Option<u32> },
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
    /// Width in CSS pixels of each column the cell spans, when set.
    pub width: Vec<u32>,
    /// Background colour, `#rrggbb`.
    pub background: Option<String>,
    /// `middle` or `bottom`; top when absent.
    pub valign: Option<String>,
    pub blocks: Vec<Block>,
}

impl Cell {
    pub fn new(header: bool, blocks: Vec<Block>) -> Cell {
        Cell { header, colspan: 1, rowspan: 1, width: vec![], background: None, valign: None, blocks }
    }
}

/// How a table's lines look. Absent fields mean the editor's default
/// (1pt black, as in Google Docs).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableLook {
    pub borderless: bool,
    /// `#rrggbb`.
    pub border_color: Option<String>,
    /// Points.
    pub border_width: Option<f64>,
}

/// A colour as `#rrggbb` (lower case), or nothing if it is not one.
pub fn hex_color(s: &str) -> Option<String> {
    let h = s.trim().trim_start_matches('#');
    let h = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => h.to_string(),
        _ => return None,
    };
    h.chars().all(|c| c.is_ascii_hexdigit()).then(|| format!("#{}", h.to_ascii_lowercase()))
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
    Table { rows: Vec<Vec<Cell>>, look: TableLook },
    /// The next block starts a new page when printed or exported.
    PageBreak,
    /// A table of contents: the document's headings, worked out where it is
    /// shown or exported.
    Toc,
    /// A node this code does not know, by its name. Read, never written.
    Other(String),
}

impl Block {
    pub fn paragraph(inlines: Vec<Inline>) -> Block {
        Block::Paragraph { align: None, layout: Layout::default(), inlines }
    }

    pub fn table(rows: Vec<Vec<Cell>>) -> Block {
        Block::Table { rows, look: TableLook::default() }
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
            Block::Toc => "tableOfContents",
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
            Inline::PageNumber | Inline::PageCount => out.push('#'),
            Inline::Image { .. } => {}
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
            Block::Rule | Block::PageBreak | Block::Toc | Block::Other(_) => {}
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
            (_, Inline::Image { src, .. }) if src.is_empty() => {}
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
        Block::Table { rows, look } => {
            let rows: Vec<Vec<Cell>> = rows
                .into_iter()
                .filter(|r| !r.is_empty())
                .map(|row| {
                    row.into_iter()
                        .map(|cell| {
                            let mut blocks: Vec<Block> = normalize(cell.blocks).into_iter().filter(|b| !matches!(b, Block::Table { .. } | Block::PageBreak | Block::Toc)).collect();
                            if blocks.is_empty() {
                                blocks.push(Block::paragraph(vec![]));
                            }
                            let colspan = cell.colspan.max(1);
                            // One width per spanned column, or none.
                            let width = if cell.width.len() == colspan as usize && cell.width.iter().all(|w| *w > 0) { cell.width } else { vec![] };
                            let background = cell.background.as_deref().and_then(hex_color);
                            let valign = cell.valign.filter(|v| v == "middle" || v == "bottom");
                            Cell { header: cell.header, colspan, rowspan: cell.rowspan.max(1), width, background, valign, blocks }
                        })
                        .collect()
                })
                .collect();
            if rows.is_empty() {
                return None;
            }
            let look = TableLook {
                borderless: look.borderless,
                border_color: look.border_color.as_deref().and_then(hex_color),
                border_width: look.border_width.filter(|w| w.is_finite() && *w > 0.0 && *w <= 12.0),
            };
            Block::Table { rows, look }
        }
        Block::Image { src, alt, title, width, height } => {
            if src.is_empty() {
                return None;
            }
            Block::Image { src, alt, title, width, height }
        }
        Block::Other(_) => return None,
        b @ (Block::Code { .. } | Block::Rule | Block::PageBreak | Block::Toc) => b,
    })
}

/// The top-level headings a table of contents lists: level and text.
pub fn headings(blocks: &[Block]) -> Vec<(u8, String)> {
    blocks
        .iter()
        .filter_map(|b| match b {
            Block::Heading { level, inlines, .. } => Some((*level, plain(inlines).replace('\n', " "))),
            _ => None,
        })
        .filter(|(_, t)| !t.trim().is_empty())
        .collect()
}
