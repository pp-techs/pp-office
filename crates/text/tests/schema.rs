//! The server's side of the schema check: against what the editor's schema
//! really holds (`fixtures/schema.json`, written by `web/scripts/schema.ts`).

use std::collections::{BTreeMap, BTreeSet};

use pp_office_text::model::{Block, Cell, Inline, Item, Layout, ListKind, Marks, TableLook};
use pp_office_text::TextDoc;
use yrs::types::text::YChange;
use yrs::{Any, Out, ReadTxn, Text, Transact, Xml, XmlFragment, XmlOut};

type Names = BTreeMap<String, BTreeSet<String>>;

/// What the editor keeps and the server deliberately does not.
const NOT_CARRIED: [(&str, &str); 8] = [
    // Word and Google Docs give a picture in the line no title.
    ("inlineImage", "title"),
    ("orderedList", "type"),
    ("tableCell", "align"),
    ("tableHeader", "align"),
    ("link", "class"),
    ("link", "rel"),
    ("link", "target"),
    ("link", "title"),
];

/// One of everything the server writes, with every attribute set.
fn everything() -> Vec<Block> {
    let all = Marks {
        bold: true,
        italic: true,
        underline: true,
        strike: true,
        code: true,
        link: Some("https://example.com".into()),
        color: Some("#112233".into()),
        highlight: Some("#ffee00".into()),
        highlight_plain: false,
        comment: Some("c1".into()),
        font_family: Some("Arial".into()),
        font_size: Some(14),
        font_weight: Some(300),
        superscript: true,
        subscript: true,
    };
    let picture = Inline::Image { src: "asset:ab".into(), alt: Some("a".into()), width: Some(10), height: Some(20) };
    let inlines = vec![Inline::Text("a".into(), all), Inline::Break, Inline::PageNumber, Inline::PageCount, picture];
    let layout = Layout { line_height: Some(1.5), space_before: Some(6.0), space_after: Some(8.0), indent: Some(36.0), first_line: Some(-18.0), indent_right: Some(12.0) };
    let align = Some("center".to_string());
    let text = || vec![Block::paragraph(vec![Inline::Text("t".into(), Marks::default())])];
    let item = |checked| vec![Item { checked, blocks: text() }];
    let cell = |header| Cell { header, colspan: 2, rowspan: 1, width: vec![40, 50], background: Some("#aabbcc".into()), valign: Some("middle".into()), blocks: text() };
    vec![
        Block::Paragraph { align: align.clone(), layout: layout.clone(), inlines: inlines.clone() },
        Block::Heading { level: 2, align, layout, inlines },
        Block::List { kind: ListKind::Bullet, items: item(false) },
        Block::List { kind: ListKind::Ordered(3), items: item(false) },
        Block::List { kind: ListKind::Task, items: item(true) },
        Block::Quote(text()),
        Block::Code { language: Some("rust".into()), text: "x".into() },
        Block::Rule,
        Block::Image { src: "asset:ab".into(), alt: Some("a".into()), title: Some("t".into()), width: Some(10), height: Some(20) },
        Block::Table { rows: vec![vec![cell(true)], vec![cell(false)]], look: TableLook { borderless: true, border_color: Some("#000000".into()), border_width: Some(2.0) } },
        Block::PageBreak,
        Block::Toc,
    ]
}

fn collect<T: ReadTxn>(txn: &T, node: XmlOut, nodes: &mut Names, marks: &mut Names) {
    match node {
        XmlOut::Element(el) => {
            nodes.entry(el.tag().to_string()).or_default().extend(el.attributes(txn).map(|(k, _)| k.to_string()));
            for child in el.children(txn) {
                collect(txn, child, nodes, marks);
            }
        }
        XmlOut::Text(text) => {
            nodes.entry("text".into()).or_default();
            for run in text.diff(txn, YChange::identity) {
                for (name, value) in run.attributes.iter().flat_map(|a| a.iter()) {
                    if let Any::Map(m) = value {
                        marks.entry(name.to_string()).or_default().extend(m.keys().cloned());
                    }
                }
                debug_assert!(matches!(run.insert, Out::Any(_)));
            }
        }
        XmlOut::Fragment(_) => {}
    }
}

#[test]
fn the_server_writes_every_node_mark_and_attribute_of_the_editor() {
    let doc = TextDoc::from_blocks(everything());
    let (mut nodes, mut marks) = (Names::new(), Names::new());
    {
        let txn = doc.yrs().transact();
        let fragment = txn.get_xml_fragment(pp_office_text::FIELD).unwrap();
        for child in fragment.children(&txn) {
            collect(&txn, child, &mut nodes, &mut marks);
        }
    }
    // The document itself is the fragment, not an element in it.
    nodes.insert("doc".into(), BTreeSet::new());
    for (owner, attr) in NOT_CARRIED {
        for names in [&mut nodes, &mut marks] {
            if let Some(set) = names.get_mut(owner) {
                assert!(set.insert(attr.into()), "{owner}.{attr} is carried now: take it off the list");
            }
        }
    }
    let schema: BTreeMap<String, Names> = serde_json::from_str(include_str!("fixtures/schema.json")).unwrap();
    assert_eq!(nodes, schema["nodes"], "nodes: server (left) and editor (right)");
    assert_eq!(marks, schema["marks"], "marks: server (left) and editor (right)");
}

#[test]
fn every_attribute_is_read_back_as_written() {
    let written = everything();
    assert_eq!(TextDoc::from_blocks(written.clone()).blocks(), written);
}

#[cfg(feature = "docx")]
#[test]
fn the_import_report_says_only_what_the_editor_has_words_for() {
    let mut said: Vec<&str> = pp_office_text::docx::Left::ALL.iter().map(|l| l.words()).collect();
    said.sort_unstable();
    let listed: Vec<&str> = serde_json::from_str(include_str!("fixtures/report.json")).unwrap();
    assert_eq!(said, listed);
}
