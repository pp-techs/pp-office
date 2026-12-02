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

use crate::model::{tidy, Block, Cell, Inline, Item, ListKind, Marks};

/// A stable id for a top-level element: the Yjs id of the item that created it.
pub fn element_id(el: &XmlElementRef) -> String {
    match <XmlElementRef as AsRef<yrs::branch::Branch>>::as_ref(el).id() {
        yrs::branch::BranchID::Nested(id) => format!("{}-{}", id.client.get(), id.clock),
        yrs::branch::BranchID::Root(name) => name.to_string(),
    }
}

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
            "textStyle" => m.color = field(value, "color"),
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
    match tag.as_str() {
        "paragraph" => Block::Paragraph { align: align(), inlines: read_inlines(txn, el) },
        "heading" => Block::Heading { level: attr_num(txn, el, "level").unwrap_or(1.0).clamp(1.0, 6.0) as u8, align: align(), inlines: read_inlines(txn, el) },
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
        "image" => Block::Image { src: attr_str(txn, el, "src").unwrap_or_default(), alt: attr_str(txn, el, "alt"), title: attr_str(txn, el, "title") },
        "table" => Block::Table(
            child_elements(txn, el)
                .into_iter()
                .map(|row| {
                    child_elements(txn, &row)
                        .into_iter()
                        .map(|cell| Cell {
                            header: cell.tag().as_ref() == "tableHeader",
                            colspan: attr_num(txn, &cell, "colspan").unwrap_or(1.0).max(1.0) as u32,
                            rowspan: attr_num(txn, &cell, "rowspan").unwrap_or(1.0).max(1.0) as u32,
                            blocks: read_blocks(txn, &cell),
                        })
                        .collect()
                })
                .collect(),
        ),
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
    if let Some(c) = &m.color {
        a.insert("textStyle".into(), map(&[("color", s(c))]));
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
    for key in ["bold", "italic", "underline", "strike", "code", "link", "textStyle", "highlight", "comment"] {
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
            Inline::Break => {
                el.insert(txn, index, XmlElementPrelim::empty("hardBreak"));
                index += 1;
                text = None;
            }
        }
    }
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
    let align = |a: &Option<String>| a.as_ref().map(|a| vec![("textAlign", s(a))]).unwrap_or_default();
    match block {
        Block::Paragraph { align: a, inlines } => {
            let el = element(txn, parent, index, "paragraph", &align(a));
            write_inlines(txn, &el, inlines);
        }
        Block::Heading { level, align: a, inlines } => {
            let mut attrs = vec![("level", int(*level as i64))];
            attrs.extend(align(a));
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
        Block::Image { src, alt, title } => {
            let mut attrs = vec![("src", s(src))];
            if let Some(a) = alt {
                attrs.push(("alt", s(a)));
            }
            if let Some(t) = title {
                attrs.push(("title", s(t)));
            }
            element(txn, parent, index, "image", &attrs);
        }
        Block::Table(rows) => {
            let table = element(txn, parent, index, "table", &[]);
            for (r, row) in rows.iter().enumerate() {
                let tr = element(txn, &table, r as u32, "tableRow", &[]);
                for (c, cell) in row.iter().enumerate() {
                    let tag = if cell.header { "tableHeader" } else { "tableCell" };
                    let td = element(txn, &tr, c as u32, tag, &[("colspan", int(cell.colspan as i64)), ("rowspan", int(cell.rowspan as i64))]);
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
