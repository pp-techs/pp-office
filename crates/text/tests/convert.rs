//! Markdown, the Yjs layout and server-side edits.

use pp_office_text::model::{Block, Inline, Layout, ListKind, Marks};
use pp_office_text::{Edit, TextDoc, TextRoom};

const SAMPLE: &str = "# Kế hoạch quý

Mục tiêu **quan trọng** nhất là *giữ* khách, xem [trang](https://example.com) và `mã`.\\
Dòng sau ngắt dòng, ~~bỏ~~ <u>gạch chân</u> <mark>tô sáng</mark>.

- Việc một
- Việc hai
  - Việc con

3. Ba
4. Bốn

- [ ] Chưa làm
- [x] Đã làm

> Trích dẫn
>
> Đoạn hai

```rust
fn main() {}
```

---

![Biểu đồ](asset:abc123 \"Tiêu đề\")

| Tên | Số |
| --- | --- |
| An | 1 |
| Bình | 2 |";

#[test]
fn markdown_survives_the_yjs_document() {
    let doc = TextDoc::from_markdown(SAMPLE);
    let out = doc.markdown();
    assert_eq!(out, SAMPLE, "\n--- got ---\n{out}\n");
    // And again from what came out.
    assert_eq!(TextDoc::from_markdown(&out).markdown(), out);
    let xml = doc.xml();
    assert!(xml.contains("<heading level=\"1\">"), "{xml}");
    assert!(xml.contains("<taskItem checked=\"true\">") || xml.contains("checked=\"true\""), "{xml}");
}

#[test]
fn neighbouring_lists_stay_apart() {
    let blocks = vec![
        Block::List { kind: ListKind::Bullet, items: vec![pp_office_text::model::Item { checked: false, blocks: vec![Block::paragraph(vec![Inline::Text("a".into(), Marks::default())])] }] },
        Block::List { kind: ListKind::Task, items: vec![pp_office_text::model::Item { checked: true, blocks: vec![Block::paragraph(vec![Inline::Text("b".into(), Marks::default())])] }] },
        Block::List { kind: ListKind::Bullet, items: vec![pp_office_text::model::Item { checked: false, blocks: vec![Block::paragraph(vec![Inline::Text("c".into(), Marks::default())])] }] },
        Block::List { kind: ListKind::Ordered(1), items: vec![pp_office_text::model::Item { checked: false, blocks: vec![Block::paragraph(vec![Inline::Text("d".into(), Marks::default())])] }] },
        Block::List { kind: ListKind::Ordered(1), items: vec![pp_office_text::model::Item { checked: false, blocks: vec![Block::paragraph(vec![Inline::Text("e".into(), Marks::default())])] }] },
    ];
    let md = pp_office_text::markdown::blocks_md(&blocks);
    assert_eq!(md, "- a\n\n* [x] b\n\n- c\n\n1. d\n\n1) e");
    assert_eq!(pp_office_text::markdown::parse(&md), blocks);
}

#[test]
fn formatting_does_not_spill_into_the_next_run() {
    let doc = TextDoc::from_markdown("a **b** c");
    let blocks = doc.blocks();
    let Block::Paragraph { inlines, .. } = &blocks[0] else { panic!("{blocks:?}") };
    assert_eq!(
        inlines,
        &vec![
            Inline::Text("a ".into(), Marks::default()),
            Inline::Text("b".into(), Marks { bold: true, ..Marks::default() }),
            Inline::Text(" c".into(), Marks::default()),
        ]
    );
}

#[test]
fn invalid_shapes_are_made_valid() {
    // A list item that starts with an image and an empty quote.
    let doc = TextDoc::from_markdown("- ![x](asset:1)\n\n>\n");
    let blocks = doc.blocks();
    let Block::List { kind: ListKind::Bullet, items } = &blocks[0] else { panic!("{blocks:?}") };
    assert!(matches!(items[0].blocks[0], Block::Paragraph { .. }), "{blocks:?}");
    assert!(matches!(&blocks[1], Block::Quote(inner) if !inner.is_empty()), "{blocks:?}");
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("c{n}")
    }
}

fn edit(room: &mut TextRoom, edits: Vec<Edit>) -> Result<Option<u64>, String> {
    let update = pp_office_text::edit::update_for(&room.doc, &edits, "Trợ lý", 1_700_000_000_000, &mut ids())?;
    match update {
        Some(u) => room.submit(&u).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

#[test]
fn agent_edits() {
    let mut room = TextRoom::new(TextDoc::from_markdown("# Tiêu đề\n\nĐoạn một.\n\nĐoạn hai."), 0);
    let ids0: Vec<String> = room.doc.blocks_with_ids().into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids0.len(), 3);

    edit(&mut room, vec![Edit::Append { markdown: "Cuối **cùng**.".into() }]).unwrap();
    edit(&mut room, vec![Edit::Insert { after: Some(ids0[0].clone()), markdown: "> Chèn".into() }]).unwrap();
    edit(&mut room, vec![Edit::Replace { block: ids0[2].clone(), markdown: "- a\n- b".into() }]).unwrap();
    edit(&mut room, vec![Edit::ReplaceText { find: "Đoạn".into(), replace: "Phần".into(), all: true }]).unwrap();
    assert_eq!(room.doc.markdown(), "# Tiêu đề\n\n> Chèn\n\nPhần một.\n\n- a\n- b\n\nCuối **cùng**.");

    // Ids of untouched blocks stay; a replaced block's id is gone.
    let now: Vec<String> = room.doc.blocks_with_ids().into_iter().map(|(id, _)| id).collect();
    assert_eq!(now[0], ids0[0]);
    assert_eq!(now[2], ids0[1]);
    let err = edit(&mut room, vec![Edit::Delete { block: ids0[2].clone() }]).unwrap_err();
    assert!(err.contains("no block"), "{err}");

    // A failing edit leaves the others undone too.
    let rev = room.rev;
    let err = edit(&mut room, vec![Edit::Delete { block: now[0].clone() }, Edit::ReplaceText { find: "không có".into(), replace: "x".into(), all: false }]).unwrap_err();
    assert!(err.starts_with("edit 2:"), "{err}");
    assert_eq!(room.rev, rev);
    assert!(room.doc.markdown().starts_with("# Tiêu đề"));

    // Formatting kept by a replacement inside a bold run.
    edit(&mut room, vec![Edit::ReplaceText { find: "cùng".into(), replace: "hết".into(), all: false }]).unwrap();
    assert!(room.doc.markdown().ends_with("Cuối **hết**."), "{}", room.doc.markdown());
    edit(&mut room, vec![Edit::Delete { block: now[0].clone() }]).unwrap();
    assert!(!room.doc.markdown().contains("Tiêu đề"));
}

#[test]
fn agent_comments() {
    let mut room = TextRoom::new(TextDoc::from_markdown("Doanh thu tăng mạnh trong quý."), 0);
    edit(&mut room, vec![Edit::Comment { find: "tăng mạnh".into(), text: "Nguồn số liệu?".into() }]).unwrap();
    let threads = room.doc.threads();
    assert_eq!(threads.len(), 1);
    let t = &threads[0];
    assert_eq!((t.quote.as_str(), t.author.as_str(), t.resolved), ("tăng mạnh", "Trợ lý", false));
    assert_eq!(t.messages[0].text, "Nguồn số liệu?");
    let Block::Paragraph { inlines, .. } = &room.doc.blocks()[0] else { panic!() };
    assert!(inlines.iter().any(|i| matches!(i, Inline::Text(s, m) if s == "tăng mạnh" && m.comment.as_deref() == Some(t.id.as_str()))), "{inlines:?}");

    edit(&mut room, vec![Edit::Reply { thread: t.id.clone(), text: "Báo cáo tháng 9".into() }, Edit::Resolve { thread: t.id.clone(), resolved: true }]).unwrap();
    let t = &room.doc.threads()[0];
    assert_eq!(t.messages.len(), 2);
    assert!(t.resolved);
    // Comments do not show in Markdown.
    assert_eq!(room.doc.markdown(), "Doanh thu tăng mạnh trong quý.");
}

#[test]
fn html_export_escapes_and_drops_script_links() {
    let doc = TextDoc::from_markdown("<script>x</script>\n\n[a](javascript:alert(1)) **b**\n\n![i](asset:h)");
    let html = pp_office_text::html::page("T <1>", &doc.blocks(), &Default::default(), &|src| src.replace("asset:", "data:image/png;base64,"));
    assert!(!html.contains("<script>"), "{html}");
    assert!(!html.contains("href=\"javascript"), "{html}");
    assert!(html.contains("&lt;script&gt;"), "{html}");
    assert!(html.contains("<strong>b</strong>"));
    assert!(html.contains("src=\"data:image/png;base64,h\""));
    assert!(html.contains("<title>T &lt;1&gt;</title>"));
}

/// New formatting lives in the Yjs document; Markdown keeps the words only.
#[test]
fn formatting_survives_the_yjs_document() {
    use pp_office_text::model::{Cell, PageSetup, TableLook};
    let styled = Marks { font_family: Some("Georgia".into()), font_size: Some(14), color: Some("#ff0000".into()), subscript: true, ..Marks::default() };
    let blocks = vec![
        Block::Heading { level: 2, align: None, layout: Layout { space_before: Some(0.0), ..Layout::default() }, inlines: vec![Inline::Text("T".into(), Marks::default())] },
        Block::Paragraph { align: None, layout: Layout { line_height: Some(2.0), space_before: None, space_after: Some(10.5), indent: Some(72.0), ..Layout::default() }, inlines: vec![Inline::Text("x".into(), styled)] },
        Block::PageBreak,
        Block::Image { src: "asset:h".into(), alt: None, title: None, width: Some(300), height: Some(200) },
        Block::Table { rows: vec![vec![Cell::new(false, vec![Block::paragraph(vec![Inline::Text("c".into(), Marks::default())])])]], look: TableLook { borderless: true, ..TableLook::default() } },
        Block::paragraph(vec![]),
    ];
    let doc = TextDoc::from_blocks(blocks.clone());
    assert_eq!(doc.blocks(), blocks);
    let setup = PageSetup { width: 216.0, height: 279.0, color: Some("#fff2cc".into()), ..PageSetup::default() };
    doc.set_page(&setup);
    assert_eq!(TextDoc::from_snapshot(&doc.snapshot()).unwrap().page(), setup);
    assert_eq!(TextDoc::new().page(), PageSetup::default());
    let html = pp_office_text::html::page("t", &doc.blocks(), &doc.page(), &|s| s.to_string());
    assert!(html.contains("html{background:#fff2cc;") && html.contains("size:216mm 279mm"), "{html}");
    let md = doc.markdown();
    assert!(md.contains("<!-- page break -->") && md.contains("<sub>x</sub>"), "{md}");
    assert_eq!(TextDoc::from_markdown(&md).blocks()[2], Block::PageBreak);
}

/// A new, empty document has a paragraph already, so undoing the first words
/// typed into it leaves one empty paragraph rather than none.
#[test]
fn an_empty_document_has_a_paragraph() {
    let doc = TextDoc::from_markdown("");
    assert_eq!(doc.blocks(), vec![Block::paragraph(vec![])]);
    assert_eq!(doc.markdown(), "");
}

/// Column widths, cell colours, vertical alignment and table lines live in
/// the Yjs document.
#[test]
fn table_look_survives_the_yjs_document() {
    use pp_office_text::model::{Cell, TableLook};
    let mut a = Cell::new(false, vec![Block::paragraph(vec![Inline::Text("a".into(), Marks::default())])]);
    a.width = vec![120, 80];
    a.colspan = 2;
    a.background = Some("#FFF2CC".into());
    a.valign = Some("middle".into());
    let b = Cell::new(false, vec![Block::paragraph(vec![])]);
    let table = Block::Table { rows: vec![vec![a], vec![b.clone(), b]], look: TableLook { borderless: false, border_color: Some("#1155cc".into()), border_width: Some(2.0) } };
    let back = TextDoc::from_blocks(vec![table]).blocks();
    let Block::Table { rows, look } = &back[0] else { panic!("{back:?}") };
    assert_eq!((look.border_color.as_deref(), look.border_width), (Some("#1155cc"), Some(2.0)));
    assert_eq!((rows[0][0].width.clone(), rows[0][0].background.as_deref(), rows[0][0].valign.as_deref()), (vec![120, 80], Some("#fff2cc"), Some("middle")));
    assert!(rows[1][0].width.is_empty() && rows[1][0].background.is_none());
}

/// Indents are kept in the Yjs document and shown in the HTML export.
#[test]
fn indents_survive_the_yjs_document() {
    let blocks = vec![Block::Paragraph {
        align: None,
        layout: Layout { indent: Some(36.0), first_line: Some(-18.0), indent_right: Some(72.0), ..Layout::default() },
        inlines: vec![Inline::Text("Điều 1".into(), Marks::default())],
    }];
    let doc = TextDoc::from_blocks(blocks.clone());
    let back = TextDoc::from_snapshot(&doc.snapshot()).unwrap();
    assert_eq!(back.blocks(), blocks);
    let html = pp_office_text::html::page("t", &back.blocks(), &back.page(), &|s| s.to_string());
    assert!(html.contains("<p style=\"margin-left:36pt;text-indent:-18pt;margin-right:72pt;\">"), "{html}");
}

/// A table of contents is a block of its own: the headings it lists are
/// worked out when it is shown.
#[test]
fn a_table_of_contents_survives() {
    let md = "# Mở đầu\n\n<!-- table of contents -->\n\n# Chi tiết\n\n## Phụ lục";
    let doc = TextDoc::from_markdown(md);
    assert_eq!(doc.blocks()[1], Block::Toc);
    assert_eq!(doc.markdown(), md);
    let back = TextDoc::from_snapshot(&doc.snapshot()).unwrap();
    assert_eq!(back.blocks(), doc.blocks());
    let html = pp_office_text::html::page("t", &back.blocks(), &back.page(), &|s| s.to_string());
    assert!(html.contains("<h1 id=\"h1\">Mở đầu</h1>") && html.contains("<h2 id=\"h3\">Phụ lục</h2>"), "{html}");
    assert!(
        html.contains("<nav class=\"toc\"><p class=\"toc-1\"><a href=\"#h1\">Mở đầu</a></p><p class=\"toc-1\"><a href=\"#h2\">Chi tiết</a></p><p class=\"toc-2\"><a href=\"#h3\">Phụ lục</a></p></nav>"),
        "{html}"
    );
}

/// Headers and footers are kept with the page setup; a page number is an
/// inline of its own. Printed, they go in the page's margin boxes.
#[test]
fn headers_and_footers_survive_the_yjs_document() {
    use pp_office_text::model::PageSetup;
    let para = |align: &str, inlines| Block::Paragraph { align: Some(align.into()), layout: Layout::default(), inlines };
    let setup = PageSetup {
        header: vec![para("right", vec![Inline::Text("Hợp đồng \"lao động\"".into(), Marks::default())])],
        footer: vec![para("center", vec![Inline::Text("Trang ".into(), Marks::default()), Inline::PageNumber])],
        ..PageSetup::default()
    };
    let doc = TextDoc::from_markdown("Nội dung");
    doc.set_page(&setup);
    let back = TextDoc::from_snapshot(&doc.snapshot()).unwrap();
    assert_eq!(back.page(), setup);
    // The body does not change.
    assert_eq!(back.markdown(), "Nội dung");
    let html = pp_office_text::html::page("t", &back.blocks(), &back.page(), &|s| s.to_string());
    assert!(html.contains(r#"@top-right{content:"Hợp đồng \"lao động\""}"#), "{html}");
    assert!(html.contains(r#"@bottom-center{content:"Trang " counter(page)}"#), "{html}");
}

#[test]
fn a_header_is_read_without_a_page_setup() {
    // The editor writes the header fragment; the page map may never exist.
    let doc = TextDoc::from_markdown("Nội dung");
    let fragment = doc.yrs().get_or_insert_xml_fragment(pp_office_text::HEADER);
    pp_office_text::yjs::write(&mut yrs::Transact::transact_mut(doc.yrs()), &fragment, 0, vec![Block::paragraph(vec![Inline::Text("Công ty".into(), Marks::default())])]);
    let page = doc.page();
    assert_eq!(page.header, vec![Block::paragraph(vec![Inline::Text("Công ty".into(), Marks::default())])]);
    assert_eq!((page.width, page.height), (pp_office_text::model::PageSetup::default().width, pp_office_text::model::PageSetup::default().height));
}

/// Pictures beside text or each other stay in the line; one alone is a block.
#[test]
fn pictures_in_the_line_survive_markdown_and_yjs() {
    let md = "Ảnh 2 ![a](asset:aa) ![b](asset:bb)\n\n![c](asset:cc)";
    let doc = TextDoc::from_markdown(md);
    let blocks = doc.blocks();
    let Block::Paragraph { inlines, .. } = &blocks[0] else { panic!("{blocks:?}") };
    let pictures: Vec<&str> = inlines.iter().filter_map(|i| if let Inline::Image { src, .. } = i { Some(src.as_str()) } else { None }).collect();
    assert_eq!(pictures, ["asset:aa", "asset:bb"]);
    assert!(matches!(&blocks[1], Block::Image { src, .. } if src == "asset:cc"), "{blocks:?}");
    assert_eq!(doc.markdown(), md);
    assert!(doc.xml().contains("<inlineImage"), "{}", doc.xml());
    // Through a snapshot, with sizes.
    let sized = vec![Block::paragraph(vec![
        Inline::Image { src: "asset:aa".into(), alt: Some("a".into()), width: Some(120), height: Some(260) },
        Inline::Text(" ".into(), Marks::default()),
        Inline::Image { src: "asset:bb".into(), alt: None, width: None, height: None },
    ])];
    let back = TextDoc::from_snapshot(&TextDoc::from_blocks(sized.clone()).snapshot()).unwrap().blocks();
    assert_eq!(back, sized);
}
