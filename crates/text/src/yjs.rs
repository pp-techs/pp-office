//! Reading and writing the Yjs content the way the editor's binding
//! (`@tiptap/y-tiptap`) stores it:
//!
//! - a node is an `XmlElement` named after the node, its attributes stored as
//!   they are (numbers stay numbers);
//! - a run of text is an `XmlText`, each mark a formatting attribute holding the
//!   mark's attributes (`bold: {}`, `link: {href}`); marks that may overlap get
//!   a `--<hash>` suffix, ignored here;
//! - an inline node such as `hardBreak` is an element between text nodes.

use std::collections::HashMap;
use std::sync::Arc;

use yrs::types::text::YChange;
use yrs::types::Attrs;
use yrs::{Any, Out, ReadTxn, Text, TransactionMut, Xml, XmlElementPrelim, XmlElementRef, XmlFragment, XmlOut, XmlTextPrelim, XmlTextRef};

use crate::model::{tidy, Block, Cell, Inline, Item, Layout, ListKind, Marks, TableLook};

/// A stable id for a top-level element: the Yjs id of the item that created it.
pub fn element_id(el: &XmlElementRef) -> String {
    match <XmlElementRef as AsRef<yrs::branch::Branch>>::as_ref(el).id() {
        yrs::branch::BranchID::Nested(id) => format!("{}-{}", id.client.get(), id.clock),
        yrs::branch::BranchID::Root(name) => name.to_string(),
    }
}

/// Every mark of the editor.
const MARKS: [&str; 11] = ["bold", "italic", "underline", "strike", "code", "link", "textStyle", "highlight", "comment", "superscript", "subscript"];

type Slot = fn(&mut Layout) -> &mut Option<f64>;

/// A paragraph's or heading's lengths: the attribute, where [`Layout`] keeps
/// it, and which values mean something.
const LAYOUT: [(&str, Slot, fn(f64) -> bool); 6] = [
    ("lineHeight", |l| &mut l.line_height, |v| v > 0.0),
    ("spaceBefore", |l| &mut l.space_before, |v| v >= 0.0),
    ("spaceAfter", |l| &mut l.space_after, |v| v >= 0.0),
    ("indent", |l| &mut l.indent, |v| v > 0.0),
    ("firstLine", |l| &mut l.first_line, |v| v != 0.0 && v.abs() <= 1000.0),
    ("indentRight", |l| &mut l.indent_right, |v| v > 0.0),
];

// ---- reading ----

fn any_str(v: &Any) -> Option<String> {
    match v {
        Any::String(s) => Some(s.to_string()),
        Any::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn any_num(v: &Any) -> Option<f64> {
    match v {
        Any::Number(n) => n.as_f64(),
        Any::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn attr<T: ReadTxn>(txn: &T, el: &XmlElementRef, name: &str) -> Option<Any> {
    match el.get_attribute(txn, name)? {
        Out::Any(Any::Null | Any::Undefined) => None,
        Out::Any(a) => Some(a),
        _ => None,
    }
}

fn attr_str<T: ReadTxn>(txn: &T, el: &XmlElementRef, name: &str) -> Option<String> {
    attr(txn, el, name).as_ref().and_then(any_str).filter(|s| !s.is_empty())
}

fn attr_num<T: ReadTxn>(txn: &T, el: &XmlElementRef, name: &str) -> Option<f64> {
    attr(txn, el, name).as_ref().and_then(any_num)
}

fn field(v: &Any, key: &str) -> Option<String> {
    match v {
        Any::Map(m) => m.get(key).and_then(any_str).filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// `textStyle.fontWeight`: a number from the editor, or its digits.
fn weight(value: &Any) -> Option<u32> {
    let Any::Map(m) = value else { return None };
    let n = match m.get("fontWeight")? {
        Any::Number(n) => n.as_f64()?,
        Any::String(s) => s.parse().ok()?,
        _ => return None,
    };
    (n >= 100.0 && n <= 900.0 && n != 400.0).then_some(n as u32)
}

/// A CSS font size (`14pt`, `14px`, `14`) in whole points.
fn points(s: &str) -> Option<u32> {
    let s = s.trim();
    let (n, scale) = if let Some(n) = s.strip_suffix("pt") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix("px") {
        (n, 0.75)
    } else {
        (s, 1.0)
    };
    let v = n.trim().parse::<f64>().ok()? * scale;
    (v > 0.0 && v < 1000.0).then(|| v.round() as u32)
}

fn marks_of(attrs: Option<&Attrs>) -> Marks {
    let mut m = Marks::default();
    let Some(attrs) = attrs else { return m };
    for (key, value) in attrs.iter() {
        if matches!(value, Any::Null | Any::Undefined) {
            continue;
        }
        // Overlapping marks are stored as `name--hash`.
        let name = key.split("--").next().unwrap_or(key);
        match name {
            "bold" => m.bold = true,
            "italic" => m.italic = true,
            "underline" => m.underline = true,
            "strike" => m.strike = true,
            "code" => m.code = true,
            "link" => m.link = field(value, "href"),
            "textStyle" => {
                m.color = field(value, "color");
                m.font_family = field(value, "fontFamily");
                m.font_size = field(value, "fontSize").and_then(|s| points(&s));
                m.font_weight = weight(value);
            }
            "superscript" => m.superscript = true,
            "subscript" => m.subscript = true,
            "highlight" => match field(value, "color") {
                Some(c) => m.highlight = Some(c),
                None => m.highlight_plain = true,
            },
            "comment" => m.comment = field(value, "id"),
            _ => {}
        }
    }
    m
}

fn read_text<T: ReadTxn>(txn: &T, text: &XmlTextRef, out: &mut Vec<Inline>) {
    for d in text.diff(txn, YChange::identity) {
        if let Out::Any(Any::String(s)) = &d.insert {
            out.push(Inline::Text(s.to_string(), marks_of(d.attributes.as_deref())));
        }
    }
}

fn read_inlines<T: ReadTxn>(txn: &T, el: &XmlElementRef) -> Vec<Inline> {
    let mut out = Vec::new();
    for child in el.children(txn) {
        match child {
            XmlOut::Text(t) => read_text(txn, &t, &mut out),
            XmlOut::Element(e) if e.tag().as_ref() == "hardBreak" => out.push(Inline::Break),
            XmlOut::Element(e) if e.tag().as_ref() == "pageNumber" => out.push(Inline::PageNumber),
            XmlOut::Element(e) if e.tag().as_ref() == "pageCount" => out.push(Inline::PageCount),
            XmlOut::Element(e) if e.tag().as_ref() == "inlineImage" => out.push(Inline::Image {
                src: attr_str(txn, &e, "src").unwrap_or_default(),
                alt: attr_str(txn, &e, "alt"),
                width: attr_num(txn, &e, "width").filter(|v| *v >= 1.0).map(|v| v.round() as u32),
                height: attr_num(txn, &e, "height").filter(|v| *v >= 1.0).map(|v| v.round() as u32),
            }),
            _ => {}
        }
    }
    tidy(out)
}

fn read_code<T: ReadTxn>(txn: &T, el: &XmlElementRef) -> String {
    plain_text(txn, el)
}

fn plain_text<T: ReadTxn>(txn: &T, el: &XmlElementRef) -> String {
    let mut out = Vec::new();
    for child in el.children(txn) {
        if let XmlOut::Text(t) = child {
            read_text(txn, &t, &mut out);
        }
    }
    crate::model::plain(&out)
}

fn read_blocks<T: ReadTxn, F: XmlFragment>(txn: &T, parent: &F) -> Vec<Block> {
    parent
        .children(txn)
        .filter_map(|c| match c {
            XmlOut::Element(e) => Some(read_block(txn, &e)),
            _ => None,
        })
        .collect()
}

fn child_elements<T: ReadTxn>(txn: &T, el: &XmlElementRef) -> Vec<XmlElementRef> {
    el.children(txn)
        .filter_map(|c| match c {
            XmlOut::Element(e) => Some(e),
            _ => None,
        })
        .collect()
}

pub fn read_block<T: ReadTxn>(txn: &T, el: &XmlElementRef) -> Block {
    let tag = el.tag().to_string();
    let align = || attr_str(txn, el, "textAlign").filter(|a| a != "left");
    let layout = || {
        let mut layout = Layout::default();
        for (name, slot, valid) in LAYOUT {
            *slot(&mut layout) = attr_num(txn, el, name).filter(|v| valid(*v));
        }
        layout
    };
    match tag.as_str() {
        "paragraph" => Block::Paragraph { align: align(), layout: layout(), inlines: read_inlines(txn, el) },
        "heading" => Block::Heading { level: attr_num(txn, el, "level").unwrap_or(1.0).clamp(1.0, 6.0) as u8, align: align(), layout: layout(), inlines: read_inlines(txn, el) },
        "bulletList" | "orderedList" | "taskList" => {
            let kind = match tag.as_str() {
                "bulletList" => ListKind::Bullet,
                "orderedList" => ListKind::Ordered(attr_num(txn, el, "start").unwrap_or(1.0).max(0.0) as u32),
                _ => ListKind::Task,
            };
            let items = child_elements(txn, el)
                .into_iter()
                .map(|item| Item {
                    checked: matches!(attr(txn, &item, "checked"), Some(Any::Bool(true))),
                    blocks: read_blocks(txn, &item),
                })
                .collect();
            Block::List { kind, items }
        }
        "blockquote" => Block::Quote(read_blocks(txn, el)),
        "codeBlock" => Block::Code { language: attr_str(txn, el, "language"), text: read_code(txn, el) },
        "horizontalRule" => Block::Rule,
        "pageBreak" => Block::PageBreak,
        "tableOfContents" => Block::Toc,
        "image" => Block::Image {
            src: attr_str(txn, el, "src").unwrap_or_default(),
            alt: attr_str(txn, el, "alt"),
            title: attr_str(txn, el, "title"),
            width: attr_num(txn, el, "width").filter(|v| *v >= 1.0).map(|v| v.round() as u32),
            height: attr_num(txn, el, "height").filter(|v| *v >= 1.0).map(|v| v.round() as u32),
        },
        "table" => Block::Table {
            look: TableLook {
                borderless: matches!(attr(txn, el, "borderless"), Some(Any::Bool(true))),
                border_color: attr_str(txn, el, "borderColor"),
                border_width: attr_num(txn, el, "borderWidth"),
            },
            rows: child_elements(txn, el)
                .into_iter()
                .map(|row| {
                    child_elements(txn, &row)
                        .into_iter()
                        .map(|cell| Cell {
                            header: cell.tag().as_ref() == "tableHeader",
                            colspan: attr_num(txn, &cell, "colspan").unwrap_or(1.0).max(1.0) as u32,
                            rowspan: attr_num(txn, &cell, "rowspan").unwrap_or(1.0).max(1.0) as u32,
                            width: match attr(txn, &cell, "colwidth") {
                                Some(Any::Array(ws)) => ws.iter().map(|w| if let Any::Number(n) = w { n.as_f64().unwrap_or(0.0).round().max(0.0) as u32 } else { 0 }).collect(),
                                _ => vec![],
                            },
                            background: attr_str(txn, &cell, "background"),
                            valign: attr_str(txn, &cell, "verticalAlign"),
                            blocks: read_blocks(txn, &cell),
                        })
                        .collect()
                })
                .collect(),
        },
        _ => Block::Other(tag),
    }
}

/// The top-level blocks with their ids.
pub fn read<T: ReadTxn, F: XmlFragment>(txn: &T, fragment: &F) -> Vec<(String, Block)> {
    fragment
        .children(txn)
        .filter_map(|c| match c {
            XmlOut::Element(e) => Some((element_id(&e), read_block(txn, &e))),
            _ => None,
        })
        .collect()
}

// ---- writing ----

fn map(entries: &[(&str, Any)]) -> Any {
    let m: HashMap<String, Any> = entries.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    Any::Map(Arc::new(m))
}

fn empty() -> Any {
    map(&[])
}

fn int(v: i64) -> Any {
    Any::Number(yrs::Number::Int(v))
}

/// A number as JavaScript would keep it: whole numbers stay integers.
fn num(v: f64) -> Any {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        int(v as i64)
    } else {
        Any::Number(yrs::Number::Float(v))
    }
}

fn s(v: &str) -> Any {
    Any::String(v.into())
}

pub fn attrs_of(m: &Marks) -> Attrs {
    let mut a = Attrs::new();
    if m.bold {
        a.insert("bold".into(), empty());
    }
    if m.italic {
        a.insert("italic".into(), empty());
    }
    if m.underline {
        a.insert("underline".into(), empty());
    }
    if m.strike {
        a.insert("strike".into(), empty());
    }
    if m.code {
        a.insert("code".into(), empty());
    }
    if let Some(href) = &m.link {
        a.insert("link".into(), map(&[("href", s(href))]));
    }
    let mut style = Vec::new();
    if let Some(c) = &m.color {
        style.push(("color", s(c)));
    }
    if let Some(f) = &m.font_family {
        style.push(("fontFamily", s(f)));
    }
    if let Some(w) = m.font_weight {
        style.push(("fontWeight", Any::Number(f64::from(w).into())));
    }
    if let Some(pt) = m.font_size {
        style.push(("fontSize", s(&format!("{pt}pt"))));
    }
    if !style.is_empty() {
        a.insert("textStyle".into(), map(&style));
    }
    if m.superscript {
        a.insert("superscript".into(), empty());
    }
    if m.subscript {
        a.insert("subscript".into(), empty());
    }
    if let Some(c) = &m.highlight {
        a.insert("highlight".into(), map(&[("color", s(c))]));
    } else if m.highlight_plain {
        a.insert("highlight".into(), empty());
    }
    if let Some(id) = &m.comment {
        a.insert("comment".into(), map(&[("id", s(id))]));
    }
    a
}

/// Every mark the editor knows, set to null: inserting with these attributes
/// stops formatting from the text before carrying over.
fn cleared(a: Attrs) -> Attrs {
    let mut out = Attrs::new();
    for key in MARKS {
        out.insert(key.into(), Any::Null);
    }
    out.extend(a);
    out
}

fn write_inlines(txn: &mut TransactionMut, el: &XmlElementRef, inlines: &[Inline]) {
    let mut index = 0u32;
    let mut text: Option<(XmlTextRef, u32)> = None;
    for inline in inlines {
        match inline {
            Inline::Text(t, marks) if !t.is_empty() => {
                let (node, len) = text.get_or_insert_with(|| {
                    let node = el.insert(txn, index, XmlTextPrelim::new(""));
                    index += 1;
                    (node, 0)
                });
                node.insert_with_attributes(txn, *len, t, cleared(attrs_of(marks)));
                *len += t.len() as u32;
            }
            Inline::Text(..) => {}
            Inline::Break | Inline::PageNumber | Inline::PageCount => {
                let tag = match inline {
                    Inline::Break => "hardBreak",
                    Inline::PageCount => "pageCount",
                    _ => "pageNumber",
                };
                el.insert(txn, index, XmlElementPrelim::empty(tag));
                index += 1;
                text = None;
            }
            Inline::Image { src, alt, width, height } => {
                element(txn, el, index, "inlineImage", &image_attrs(src, alt, &None, width, height));
                index += 1;
                text = None;
            }
        }
    }
}

fn image_attrs(src: &str, alt: &Option<String>, title: &Option<String>, width: &Option<u32>, height: &Option<u32>) -> Vec<(&'static str, Any)> {
    let mut attrs = vec![("src", s(src))];
    if let Some(w) = width {
        attrs.push(("width", int(*w as i64)));
    }
    if let Some(h) = height {
        attrs.push(("height", int(*h as i64)));
    }
    if let Some(a) = alt {
        attrs.push(("alt", s(a)));
    }
    if let Some(t) = title {
        attrs.push(("title", s(t)));
    }
    attrs
}

fn element<F: XmlFragment>(txn: &mut TransactionMut, parent: &F, index: u32, tag: &str, attrs: &[(&str, Any)]) -> XmlElementRef {
    let el = parent.insert(txn, index, XmlElementPrelim::empty(tag));
    for (k, v) in attrs {
        el.insert_attribute(txn, *k, v.clone());
    }
    el
}

fn write_children(txn: &mut TransactionMut, parent: &XmlElementRef, blocks: &[Block]) {
    for (i, b) in blocks.iter().enumerate() {
        write_block(txn, parent, i as u32, b);
    }
}

/// Writes one block at `index` of `parent`. The block must be normalized.
pub fn write_block<F: XmlFragment>(txn: &mut TransactionMut, parent: &F, index: u32, block: &Block) {
    let para = |a: &Option<String>, l: &Layout| {
        let mut out: Vec<(&str, Any)> = a.as_ref().map(|a| vec![("textAlign", s(a))]).unwrap_or_default();
        let mut l = l.clone();
        for (name, slot, _) in LAYOUT {
            if let Some(v) = *slot(&mut l) {
                out.push((name, num(v)));
            }
        }
        out
    };
    match block {
        Block::Paragraph { align: a, layout, inlines } => {
            let el = element(txn, parent, index, "paragraph", &para(a, layout));
            write_inlines(txn, &el, inlines);
        }
        Block::Heading { level, align: a, layout, inlines } => {
            let mut attrs = vec![("level", int(*level as i64))];
            attrs.extend(para(a, layout));
            let el = element(txn, parent, index, "heading", &attrs);
            write_inlines(txn, &el, inlines);
        }
        Block::List { kind, items } => {
            let (tag, item_tag, attrs) = match kind {
                ListKind::Bullet => ("bulletList", "listItem", vec![]),
                ListKind::Ordered(start) => ("orderedList", "listItem", vec![("start", int(*start as i64))]),
                ListKind::Task => ("taskList", "taskItem", vec![]),
            };
            let list = element(txn, parent, index, tag, &attrs);
            for (i, item) in items.iter().enumerate() {
                let attrs = if *kind == ListKind::Task { vec![("checked", Any::Bool(item.checked))] } else { vec![] };
                let el = element(txn, &list, i as u32, item_tag, &attrs);
                write_children(txn, &el, &item.blocks);
            }
        }
        Block::Quote(inner) => {
            let el = element(txn, parent, index, "blockquote", &[]);
            write_children(txn, &el, inner);
        }
        Block::Code { language, text } => {
            let attrs = language.as_ref().map(|l| vec![("language", s(l))]).unwrap_or_default();
            let el = element(txn, parent, index, "codeBlock", &attrs);
            if !text.is_empty() {
                el.insert(txn, 0, XmlTextPrelim::new(text.as_str()));
            }
        }
        Block::Rule => {
            element(txn, parent, index, "horizontalRule", &[]);
        }
        Block::PageBreak => {
            element(txn, parent, index, "pageBreak", &[]);
        }
        Block::Toc => {
            element(txn, parent, index, "tableOfContents", &[]);
        }
        Block::Image { src, alt, title, width, height } => {
            element(txn, parent, index, "image", &image_attrs(src, alt, title, width, height));
        }
        Block::Table { rows, look } => {
            let mut attrs = vec![];
            if look.borderless {
                attrs.push(("borderless", Any::Bool(true)));
            }
            if let Some(c) = &look.border_color {
                attrs.push(("borderColor", s(c)));
            }
            if let Some(w) = look.border_width {
                attrs.push(("borderWidth", num(w)));
            }
            let table = element(txn, parent, index, "table", &attrs);
            for (r, row) in rows.iter().enumerate() {
                let tr = element(txn, &table, r as u32, "tableRow", &[]);
                for (c, cell) in row.iter().enumerate() {
                    let tag = if cell.header { "tableHeader" } else { "tableCell" };
                    let mut attrs = vec![("colspan", int(cell.colspan as i64)), ("rowspan", int(cell.rowspan as i64))];
                    if !cell.width.is_empty() {
                        attrs.push(("colwidth", Any::Array(cell.width.iter().map(|w| int(*w as i64)).collect::<Vec<_>>().into())));
                    }
                    if let Some(b) = &cell.background {
                        attrs.push(("background", s(b)));
                    }
                    if let Some(v) = &cell.valign {
                        attrs.push(("verticalAlign", s(v)));
                    }
                    let td = element(txn, &tr, c as u32, tag, &attrs);
                    write_children(txn, &td, &cell.blocks);
                }
            }
        }
        Block::Other(_) => {}
    }
}

/// Writes blocks at `index` of the document; they are normalized first.
/// Returns how many top-level blocks were written.
pub fn write<F: XmlFragment>(txn: &mut TransactionMut, fragment: &F, index: u32, blocks: Vec<Block>) -> u32 {
    let blocks = crate::model::normalize(blocks);
    for (i, b) in blocks.iter().enumerate() {
        write_block(txn, fragment, index + i as u32, b);
    }
    blocks.len() as u32
}
