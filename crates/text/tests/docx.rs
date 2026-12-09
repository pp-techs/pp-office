//! `.docx` import and export.
#![cfg(feature = "docx")]

use std::io::Write;

use base64::Engine;
use pp_office_text::docx::{self, Image};
use pp_office_text::model::{Block, Cell, Inline, Layout, ListKind, Marks, PageSetup, TableLook};
use pp_office_text::TextDoc;

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

fn png() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(PNG).unwrap()
}

fn images(src: &str) -> Option<Image> {
    (src == "asset:abc123").then(|| Image { mime: "image/png".into(), bytes: png() })
}

fn store() -> impl FnMut(Vec<u8>) -> Result<String, String> {
    |bytes: Vec<u8>| {
        assert_eq!(bytes, png());
        Ok("asset:abc123".to_string())
    }
}

const SAMPLE: &str = "# Kế hoạch quý

Mục tiêu **quan trọng** nhất là *giữ* khách, xem [trang](https://example.com) và `mã`.\\
Dòng sau ngắt dòng, ~~bỏ~~ <u>gạch chân</u> tab\there.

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

```
fn main() {}
```

---

![Biểu đồ](asset:abc123)

| Tên | Số |
| --- | --- |
| An | 1 |
| Bình | 2 |";

#[test]
fn a_document_survives_docx() {
    let blocks = TextDoc::from_markdown(SAMPLE).blocks();
    let (bytes, report) = docx::export("Kế hoạch", &blocks, &PageSetup::default(), &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let (back, _, report) = docx::import(&bytes, &mut store()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let md = TextDoc::from_blocks(back).markdown();
    assert_eq!(md, SAMPLE, "\n--- got ---\n{md}\n");
}

#[test]
fn what_docx_cannot_take_is_reported() {
    let blocks = TextDoc::from_markdown("Một ![x](asset:webp1) và ![y](https://example.com/a.png)\n\n- [ ] việc").blocks();
    let webp = |src: &str| (src == "asset:webp1").then(|| Image { mime: "image/webp".into(), bytes: b"RIFF0000WEBP".to_vec() });
    let (bytes, report) = docx::export("x", &blocks, &PageSetup::default(), &webp).unwrap();
    assert_eq!(report.0.len(), 2, "{report:?}");
    let (back, _, _) = docx::import(&bytes, &mut |_| Err("none".into())).unwrap();
    let md = TextDoc::from_blocks(back).markdown();
    assert!(md.contains("[y](https://example.com/a.png)"), "{md}");
    assert!(md.contains("- [ ] việc"), "{md}");
}

#[test]
fn spans_survive_docx() {
    let mut top = Cell::new(true, vec![Block::paragraph(vec![Inline::Text("Gộp".into(), Marks::default())])]);
    top.colspan = 2;
    let mut tall = Cell::new(false, vec![Block::paragraph(vec![Inline::Text("Cao".into(), Marks::default())])]);
    tall.rowspan = 2;
    let cell = |t: &str| Cell::new(false, vec![Block::paragraph(vec![Inline::Text(t.into(), Marks::default())])]);
    let table = Block::table(vec![vec![top], vec![tall, cell("b")], vec![cell("c")]]);
    let (bytes, _) = docx::export("t", &[table.clone(), table.clone()], &PageSetup::default(), &images).unwrap();
    let (back, _, _) = docx::import(&bytes, &mut store()).unwrap();
    // Word needs a paragraph between two tables, or they become one.
    assert_eq!(back, vec![table.clone(), Block::paragraph(vec![]), table]);
}

fn package(parts: &[(&str, &str)], media: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, text) in parts {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    for (name, bytes) in media {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;

/// What Word itself writes, written by hand: styles by name, numbering, fields,
/// tracked changes, merged cells and things that are left out.
#[test]
fn reads_what_word_writes() {
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document {NS}><w:body>
<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Báo cáo</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="u1"/><w:jc w:val="center"/></w:pPr><w:r><w:t xml:space="preserve">Phần </w:t></w:r><w:r><w:t>một</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:b/><w:i w:val="0"/></w:rPr><w:t xml:space="preserve">Đậm </w:t></w:r><w:r><w:rPr><w:color w:val="FF0000"/><w:highlight w:val="yellow"/></w:rPr><w:t>đỏ</w:t></w:r><w:proofErr w:type="spellStart"/><w:r><w:t xml:space="preserve"> </w:t></w:r><w:hyperlink r:id="rIdL"><w:r><w:rPr><w:rStyle w:val="Hyperlink"/></w:rPr><w:t>liên kết</w:t></w:r></w:hyperlink><w:ins w:id="1"><w:r><w:t xml:space="preserve"> thêm</w:t></w:r></w:ins><w:del w:id="2"><w:r><w:delText>xoá</w:delText></w:r></w:del><w:r><w:t xml:space="preserve"> trang </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Chấm</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Con</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="ListNumber"/></w:pPr><w:r><w:t>Số</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="ListNumber"/></w:pPr><w:r><w:t>Số hai</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t xml:space="preserve">☒ Xong</w:t></w:r></w:p>
<w:sdt><w:sdtContent><w:p><w:r><w:t>Trong khung</w:t></w:r><w:r><w:br w:type="page"/></w:r></w:p></w:sdtContent></w:sdt>
<w:p><w:r><w:drawing><wp:inline><wp:docPr id="1" name="Hình" descr="Ảnh"/><a:graphic><a:graphicData><a:blip r:embed="rIdI"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
<w:p><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:p>
<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Đầu</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Gộp</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr><w:r><w:t>Trích</w:t></w:r></w:p>
<w:sectPr/></w:body></w:document>"#
    );
    let styles = r#"<?xml version="1.0"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/></w:style>
<w:style w:type="paragraph" w:styleId="u1"><w:name w:val="heading 2"/></w:style>
<w:style w:type="paragraph" w:styleId="ListNumber"><w:name w:val="List Number"/><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/></w:style>
</w:styles>"#;
    let numbering = r#"<?xml version="1.0"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#;
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rIdL" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/" TargetMode="External"/>
<Relationship Id="rIdI" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
</Relationships>"#;
    let bytes = package(
        &[("word/document.xml", &document), ("word/styles.xml", styles), ("word/numbering.xml", numbering), ("word/_rels/document.xml.rels", rels), ("word/header1.xml", "<x/>")],
        &[("word/media/image1.png", png())],
    );
    let (blocks, _, report) = docx::import(&bytes, &mut store()).unwrap();
    let md = TextDoc::from_blocks(blocks.clone()).markdown();
    assert_eq!(
        md,
        "# Báo cáo

## Phần một

**Đậm** <mark>đỏ</mark> [liên kết](https://example.com/) thêm trang 

- Chấm
  - Con

1. Số
2. Số hai

- [x] Xong

Trong khung

<!-- page break -->

![Ảnh](asset:abc123)

| Đầu |  |
| --- | --- |
| Gộp | b |
| c |  |

> Trích",
        "\n--- got ---\n{md}\n"
    );
    let Block::Heading { align, .. } = &blocks[1] else { panic!() };
    assert_eq!(align.as_deref(), Some("center"));
    let Block::Paragraph { inlines, .. } = &blocks[2] else { panic!() };
    let Inline::Text(_, red) = &inlines[1] else { panic!() };
    assert_eq!((red.color.as_deref(), red.highlight.as_deref()), (Some("#ff0000"), Some("#ffff00")));
    // The page number field stays a field.
    assert_eq!(inlines.last(), Some(&Inline::PageNumber));
    let Some(Block::Table { rows, .. }) = blocks.iter().find(|b| matches!(b, Block::Table { .. })) else { panic!() };
    assert_eq!((rows[0][0].colspan, rows[1][0].rowspan, rows[2].len()), (2, 2, 1));
    assert!(matches!(&blocks[3], Block::List { kind: ListKind::Bullet, .. }));
    let kinds: Vec<&String> = report.0.keys().collect();
    assert!(blocks.contains(&Block::PageBreak));
    for what in ["footnotes", "equations", "tracked deletions (left out)", "tracked insertions (kept as ordinary text)"] {
        assert!(report.0.contains_key(what), "{what} not in {kinds:?}");
    }
}

#[test]
fn not_a_docx() {
    assert!(docx::import(b"hello", &mut store()).is_err());
    assert!(docx::import(&package(&[("a.txt", "x")], &[]), &mut store()).is_err());
}

/// A file that nests tables (or anything else) thousands deep must be refused,
/// not run the server out of stack.
#[test]
fn deeply_nested_content_is_refused() {
    let n = 5000;
    let tables = format!("{}<w:p/>{}", "<w:tbl><w:tr><w:tc>".repeat(n), "</w:tc></w:tr></w:tbl><w:p/>".repeat(n));
    let sdts = format!("{}<w:p/>{}", "<w:sdt><w:sdtContent>".repeat(n), "</w:sdtContent></w:sdt>".repeat(n));
    for (name, body) in [("tables", tables), ("sdt", sdts)] {
        let document = format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document {NS}><w:body>{body}</w:body></w:document>"#);
        let bytes = package(&[("word/document.xml", &document)], &[]);
        // Run on a thread as small as a server worker's, so a regression fails here and not only in production.
        let result = std::thread::Builder::new().stack_size(2 * 1024 * 1024).spawn(move || docx::import(&bytes, &mut store()).map(|_| ())).unwrap().join().unwrap();
        let err = result.expect_err(name);
        assert!(err.contains("nested too deeply"), "{name}: {err}");
    }
}

/// Real documents nest tables a few levels; they still import.
#[test]
fn ordinary_nesting_still_imports() {
    let n = 12;
    let body = format!("{}<w:p><w:r><w:t>x</w:t></w:r></w:p>{}", "<w:tbl><w:tr><w:tc>".repeat(n), "</w:tc></w:tr></w:tbl><w:p/>".repeat(n));
    let document = format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document {NS}><w:body>{body}</w:body></w:document>"#);
    let (blocks, _, _) = docx::import(&package(&[("word/document.xml", &document)], &[]), &mut store()).unwrap();
    assert!(blocks.iter().any(|b| matches!(b, Block::Table { .. })));
}

/// Writes the sample out for checking with other tools:
/// `PP_DOCX_OUT=/some/dir cargo test -p pp-office-text --features docx --test docx`.
#[test]
fn write_sample_for_other_tools() {
    let Ok(dir) = std::env::var("PP_DOCX_OUT") else { return };
    let blocks = TextDoc::from_markdown(SAMPLE).blocks();
    let (bytes, _) = docx::export("Kế hoạch", &blocks, &PageSetup::default(), &images).unwrap();
    std::fs::write(format!("{dir}/sample.docx"), bytes).unwrap();
}

/// Fonts, sizes, spacing, page breaks, image sizes, borderless tables and the
/// paper all reach Word and come back.
#[test]
fn formatting_survives_docx() {
    let styled = Marks { font_family: Some("Times New Roman".into()), font_size: Some(13), ..Marks::default() };
    let sup = Marks { superscript: true, ..Marks::default() };
    let layout = Layout { line_height: Some(1.5), space_before: Some(6.0), space_after: Some(12.0), indent: Some(36.0), ..Layout::default() };
    let cell = |t: &str| Cell::new(false, vec![Block::paragraph(vec![Inline::Text(t.into(), Marks::default())])]);
    let blocks = vec![
        Block::Paragraph { align: Some("justify".into()), layout: layout.clone(), inlines: vec![Inline::Text("Hợp đồng".into(), styled.clone()), Inline::Text("2".into(), sup.clone())] },
        Block::PageBreak,
        Block::Image { src: "asset:abc123".into(), alt: None, title: None, width: Some(120), height: Some(80) },
        Block::Table { rows: vec![vec![cell("a"), cell("b")]], look: TableLook { borderless: true, ..TableLook::default() } },
        Block::paragraph(vec![Inline::Text("cuối".into(), Marks::default())]),
    ];
    let setup = PageSetup { width: 297.0, height: 210.0, top: 20.0, right: 15.0, bottom: 20.0, left: 30.0, color: Some("#d9ead3".into()), ..PageSetup::default() };
    let (bytes, report) = docx::export("f", &blocks, &setup, &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    if let Ok(dir) = std::env::var("PP_DOCX_OUT") {
        std::fs::write(format!("{dir}/formatting.docx"), &bytes).unwrap();
    }
    let (back, page, _) = docx::import(&bytes, &mut store()).unwrap();
    assert_eq!(page, setup);
    let back: Vec<Block> = back.into_iter().map(|b| match b {
        Block::Image { width, height, .. } => Block::Image { src: "asset:abc123".into(), alt: None, title: None, width, height },
        b => b,
    }).collect();
    assert_eq!(back, blocks);
}

/// What a typical Word file says about its look is kept.
#[test]
fn reads_word_layout() {
    let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblBorders><w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/><w:right w:val="nil"/><w:insideH w:val="nil"/><w:insideV w:val="nil"/></w:tblBorders></w:tblPr>
<w:tr><w:tc><w:p><w:r><w:t>CÔNG TY</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>CỘNG HOÀ</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:pPr><w:spacing w:before="120" w:after="60" w:line="360" w:lineRule="auto"/><w:ind w:left="720"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="26"/><w:vertAlign w:val="subscript"/></w:rPr><w:t>x</w:t></w:r></w:p>
<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>Trang hai</w:t></w:r></w:p>
<w:p><w:r><w:t>Thường</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="850" w:bottom="1134" w:left="1701"/></w:sectPr>
</w:body></w:document>"#;
    let styles = r#"<?xml version="1.0"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4"/></w:tblBorders></w:tblPr></w:style>
</w:styles>"#;
    let bytes = package(&[("word/document.xml", document), ("word/styles.xml", styles)], &[]);
    let (blocks, page, report) = docx::import(&bytes, &mut store()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    assert!(matches!(&blocks[0], Block::Table { look: TableLook { borderless: true, .. }, .. }), "{blocks:?}");
    let Block::Paragraph { layout, inlines, .. } = &blocks[1] else { panic!("{blocks:?}") };
    assert_eq!(layout, &Layout { line_height: Some(1.5), space_before: Some(6.0), space_after: Some(3.0), indent: Some(36.0), ..Layout::default() });
    let Inline::Text(_, m) = &inlines[0] else { panic!() };
    assert_eq!((m.font_family.as_deref(), m.font_size, m.subscript), (Some("Times New Roman"), Some(13), true));
    assert_eq!(blocks[2], Block::PageBreak);
    // The document's defaults reach paragraphs that say nothing.
    let Block::Paragraph { layout, .. } = &blocks[4] else { panic!("{blocks:?}") };
    assert_eq!(layout, &Layout { line_height: Some(1.08), space_after: Some(8.0), ..Layout::default() });
    assert_eq!((page.width, page.height, page.top, page.left), (210.0, 297.0, 20.0, 30.0));
}

/// A document whose text is Times New Roman 13pt by its styles (common in
/// Vietnamese paperwork) shows that way, not in the editor's Arial 11pt.
#[test]
fn reads_fonts_from_styles_and_theme() {
    let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>thường</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Arial"/><w:sz w:val="22"/></w:rPr><w:t>arial</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Đầu</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Note"/></w:pPr><w:r><w:t>ghi chú</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Heading2"/><w:spacing w:before="240" w:after="0"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val="22"/><w:highlight w:val="white"/></w:rPr><w:t>ĐIỀU 1</w:t></w:r></w:p>
</w:body></w:document>"#;
    let styles = r#"<?xml version="1.0"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:rPr><w:sz w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Note"><w:name w:val="Note"/></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:rPr><w:i/><w:color w:val="1F3864"/></w:rPr></w:style>
</w:styles>"#;
    let theme = r#"<?xml version="1.0"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:fontScheme><a:majorFont><a:latin typeface="Cambria"/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>"#;
    let bytes = package(&[("word/document.xml", document), ("word/styles.xml", styles), ("word/theme/theme1.xml", theme)], &[]);
    let (blocks, _, _) = docx::import(&bytes, &mut store()).unwrap();
    let marks = |b: &Block| match b {
        Block::Paragraph { inlines, .. } | Block::Heading { inlines, .. } => inlines.iter().map(|i| match i {
            Inline::Text(_, m) => (m.font_family.clone(), m.font_size),
            _ => (None, None),
        }).collect::<Vec<_>>(),
        _ => panic!("{b:?}"),
    };
    let times = (Some("Times New Roman".to_string()), Some(13));
    assert_eq!(marks(&blocks[0]), vec![times.clone(), (None, None)]);
    // A heading looks as its Word style says, as in Google Docs.
    assert_eq!(marks(&blocks[1]), vec![(Some("Times New Roman".to_string()), Some(16))]);
    // A style that says nothing falls back to the document's defaults: the theme's body font.
    assert_eq!(marks(&blocks[2]), vec![(Some("Calibri".to_string()), Some(12))]);
    // A small heading stays small; white highlight is none; no space after stays none.
    let Block::Heading { level: 2, layout, inlines, .. } = &blocks[3] else { panic!("{blocks:?}") };
    let Inline::Text(_, m) = &inlines[0] else { panic!() };
    assert_eq!((m.font_size, m.bold, m.italic, m.highlight.as_deref(), m.color.as_deref()), (Some(11), true, true, None, Some("#1f3864")));
    assert_eq!((layout.space_before, layout.space_after), (Some(12.0), Some(0.0)));
}

/// Column widths, cell colours, vertical alignment and table lines reach Word and come back.
#[test]
fn table_look_survives_docx() {
    let cell = |t: &str, w: u32| {
        let mut c = Cell::new(false, vec![Block::paragraph(vec![Inline::Text(t.into(), Marks::default())])]);
        c.width = vec![w];
        c
    };
    let mut a = cell("a", 200);
    a.background = Some("#fff2cc".into());
    a.valign = Some("bottom".into());
    let table = Block::Table { rows: vec![vec![a, cell("b", 100)], vec![cell("c", 200), cell("d", 100)]], look: TableLook { borderless: false, border_color: Some("#1155cc".into()), border_width: Some(2.0) } };
    let (bytes, _) = docx::export("t", &[table.clone()], &PageSetup::default(), &images).unwrap();
    if let Ok(dir) = std::env::var("PP_DOCX_OUT") {
        std::fs::write(format!("{dir}/table.docx"), &bytes).unwrap();
    }
    let (back, _, _) = docx::import(&bytes, &mut store()).unwrap();
    assert_eq!(back, vec![table]);
}

/// First-line, hanging and right indents, as Word keeps them: the left indent
/// is where the lines after the first start.
#[test]
fn indents_survive_docx() {
    let para = |indent, first_line, indent_right| Block::Paragraph {
        align: None,
        layout: Layout { indent, first_line, indent_right, ..Layout::default() },
        inlines: vec![Inline::Text("Điều 1".into(), Marks::default())],
    };
    let blocks = vec![para(Some(36.0), Some(-18.0), Some(72.0)), para(None, Some(36.0), None)];
    let (bytes, _) = docx::export("f", &blocks, &PageSetup::default(), &images).unwrap();
    if let Ok(dir) = std::env::var("PP_DOCX_OUT") {
        std::fs::write(format!("{dir}/indents.docx"), &bytes).unwrap();
    }
    let (back, _, _) = docx::import(&bytes, &mut store()).unwrap();
    assert_eq!(back, blocks);

    // What Word writes: hanging, firstLine, right and its newer start/end names.
    let document = format!(
        r#"<?xml version="1.0"?><w:document {NS}><w:body>
<w:p><w:pPr><w:ind w:left="720" w:hanging="360" w:right="1440"/></w:pPr><w:r><w:t>a</w:t></w:r></w:p>
<w:p><w:pPr><w:ind w:firstLine="720"/></w:pPr><w:r><w:t>b</w:t></w:r></w:p>
<w:p><w:pPr><w:ind w:start="360" w:end="200"/></w:pPr><w:r><w:t>c</w:t></w:r></w:p>
</w:body></w:document>"#
    );
    let (blocks, _, _) = docx::import(&package(&[("word/document.xml", &document)], &[]), &mut store()).unwrap();
    // Without styles, Word's own single lines apply.
    let layouts: Vec<Layout> = blocks.iter().map(|b| match b {
        Block::Paragraph { layout, .. } => Layout { line_height: None, ..layout.clone() },
        b => panic!("{b:?}"),
    }).collect();
    assert_eq!(layouts, vec![
        Layout { indent: Some(36.0), first_line: Some(-18.0), indent_right: Some(72.0), ..Layout::default() },
        Layout { first_line: Some(36.0), ..Layout::default() },
        Layout { indent: Some(18.0), indent_right: Some(10.0), ..Layout::default() },
    ]);
}

/// Word gets a TOC field it can update, with the headings as they are now;
/// a table of contents from Word comes back as one.
#[test]
fn a_table_of_contents_survives_docx() {
    let heading = |level, text: &str| Block::Heading { level, align: None, layout: Layout::default(), inlines: vec![Inline::Text(text.into(), Marks::default())] };
    let blocks = vec![Block::Toc, heading(1, "Mở đầu"), heading(2, "Chi tiết")];
    let (bytes, report) = docx::export("f", &blocks, &PageSetup::default(), &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    if let Ok(dir) = std::env::var("PP_DOCX_OUT") {
        std::fs::write(format!("{dir}/toc.docx"), &bytes).unwrap();
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    assert!(xml.contains(r#"TOC \o "1-3" \h \z \u"#), "{xml}");
    assert!(xml.contains("<w:docPartGallery w:val=\"Table of Contents\"/>"), "{xml}");
    let (back, _, report) = docx::import(&bytes, &mut store()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    // The headings come back with their Word style's spacing; the entries are not text.
    assert_eq!(back[0], Block::Toc);
    assert_eq!(pp_office_text::model::headings(&back), vec![(1, "Mở đầu".to_string()), (2, "Chi tiết".to_string())]);
    assert_eq!(back.len(), 3);
}

/// Headers and footers go to Word with a PAGE field for the page number, and
/// come back from it.
#[test]
fn headers_and_footers_survive_docx() {
    let para = |align: &str, inlines| Block::Paragraph { align: Some(align.into()), layout: Layout::default(), inlines };
    let setup = PageSetup {
        header: vec![para("right", vec![Inline::Text("Công ty PP".into(), Marks { bold: true, ..Marks::default() })])],
        footer: vec![para("center", vec![Inline::Text("Trang ".into(), Marks::default()), Inline::PageNumber])],
        ..PageSetup::default()
    };
    let blocks = vec![Block::paragraph(vec![Inline::Text("Nội dung".into(), Marks::default())])];
    let (bytes, report) = docx::export("f", &blocks, &setup, &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    if let Ok(dir) = std::env::var("PP_DOCX_OUT") {
        std::fs::write(format!("{dir}/header.docx"), &bytes).unwrap();
    }
    let (back, page, report) = docx::import(&bytes, &mut store()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    assert_eq!(back, blocks);
    assert_eq!((page.header, page.footer), (setup.header, setup.footer));

    // What Word writes: a complex PAGE field in the footer, a first-page header it does not show on others.
    let document = format!(
        r#"<?xml version="1.0"?><w:document {NS}><w:body><w:p><w:r><w:t>x</w:t></w:r></w:p>
<w:sectPr><w:headerReference w:type="first" r:id="rId8"/><w:footerReference w:type="default" r:id="rId9"/><w:titlePg/></w:sectPr></w:body></w:document>"#
    );
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header2.xml"/>
<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/></Relationships>"#;
    let footer = format!(
        r#"<?xml version="1.0"?><w:ftr {NS}><w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t xml:space="preserve">Trang </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE \* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>2</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t xml:space="preserve"> / </w:t></w:r><w:fldSimple w:instr=" NUMPAGES "><w:r><w:t>9</w:t></w:r></w:fldSimple></w:p></w:ftr>"#
    );
    let header = format!(r#"<?xml version="1.0"?><w:hdr {NS}><w:p><w:r><w:t>Bìa</w:t></w:r></w:p></w:hdr>"#);
    let bytes = package(&[("word/document.xml", &document), ("word/_rels/document.xml.rels", rels), ("word/footer1.xml", &footer), ("word/header2.xml", &header)], &[]);
    let (_, page, report) = docx::import(&bytes, &mut store()).unwrap();
    let Block::Paragraph { align, inlines, .. } = &page.footer[0] else { panic!("{:?}", page.footer) };
    assert_eq!(align.as_deref(), Some("right"));
    assert_eq!(inlines, &vec![Inline::Text("Trang ".into(), Marks::default()), Inline::PageNumber, Inline::Text(" / ".into(), Marks::default()), Inline::PageCount]);
    assert!(page.header.is_empty());
    assert!(report.is_empty(), "{report:?}");
    assert!(page.first_page);
    let Block::Paragraph { inlines, .. } = &page.first_header[0] else { panic!("{:?}", page.first_header) };
    assert_eq!(inlines, &vec![Inline::Text("Bìa".into(), Marks::default())]);
    assert!(page.first_footer.is_empty());
}

#[test]
fn a_first_page_of_its_own_goes_out_and_comes_back() {
    let text = |s: &str| vec![Block::paragraph(vec![Inline::Text(s.into(), Marks::default())])];
    let setup = PageSetup { header: text("Mọi trang"), first_page: true, first_header: text("Bìa"), first_footer: text("Chân bìa"), ..PageSetup::default() };
    let (bytes, report) = docx::export("f", &text("x"), &setup, &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let (_, page, report) = docx::import(&bytes, &mut store()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    assert_eq!(page, setup);
    // The editor keeps it the same way.
    let doc = TextDoc::from_blocks(text("x"));
    doc.set_page(&setup);
    assert_eq!(doc.page(), setup);
    // Printed, the first page does not repeat what the others have.
    let html = pp_office_text::html::page("f", &text("x"), &setup, &|s| s.to_string());
    assert!(html.contains("@page:first{@top-left{content:none}@top-left{content:\"Bìa\"}@bottom-left{content:\"Chân bìa\"}}"), "{html}");
}

#[test]
fn comment_threads_go_out_and_come_back() {
    use pp_office_text::{Message, Thread};
    let doc = pp_office_text::TextDoc::from_markdown("Giá bán là **100** nghìn.\n\nĐoạn thứ hai.");
    let mut n = 0;
    let mut id = || {
        n += 1;
        format!("c{n}")
    };
    let edits: Vec<pp_office_text::Edit> = serde_json::from_str(r#"[{"op":"comment","find":"100","text":"Xem lại <giá> & thuế\ndòng hai"},{"op":"comment","find":"thứ hai","text":"ổn"}]"#).unwrap();
    let update = pp_office_text::edit::update_for(&doc, &edits, "An", 1_796_292_000_000, &mut id).unwrap().unwrap();
    let mut room = pp_office_text::TextRoom::new(doc, 0);
    room.submit(&update).unwrap();
    let mut threads = room.doc.threads();
    threads[0].messages.push(Message { id: "r".into(), author: "Bình".into(), ts: 1_796_292_060_000, text: "Đã sửa".into() });
    threads[1].resolved = true;
    threads.push(Thread { id: "gone".into(), quote: "mất".into(), author: "An".into(), ts: 0, resolved: false, messages: vec![Message { id: "g".into(), author: "An".into(), ts: 0, text: "?".into() }] });

    let (bytes, report) = pp_office_text::docx::export_with_comments("t", &room.doc.blocks(), &room.doc.page(), &threads, &|_| None).unwrap();
    assert_eq!(report.0.get("comments on text that is gone"), Some(&1));
    let (blocks, _, back, report) = pp_office_text::docx::import_with_comments(&bytes, &mut |_| Err("no images".into())).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let shown = |t: &[Thread]| t.iter().map(|t| (t.quote.clone(), t.resolved, t.messages.iter().map(|m| (m.author.clone(), m.text.clone(), m.ts)).collect::<Vec<_>>())).collect::<Vec<_>>();
    assert_eq!(shown(&back), shown(&threads[..2]));
    // The marks are on the same words.
    let marked: Vec<(String, String)> = blocks
        .iter()
        .flat_map(|b| match b {
            pp_office_text::Block::Paragraph { inlines, .. } => inlines.clone(),
            _ => vec![],
        })
        .filter_map(|i| match i {
            pp_office_text::model::Inline::Text(t, m) => m.comment.map(|c| (t, c)),
            _ => None,
        })
        .collect();
    assert_eq!(marked, vec![("100".to_string(), back[0].id.clone()), ("thứ hai".to_string(), back[1].id.clone())]);
}

#[test]
fn a_weight_survives_docx_in_the_face_name() {
    let run = |family: &str, weight| Inline::Text(family.into(), Marks { font_family: Some(family.into()), font_weight: weight, ..Marks::default() });
    // `Arial Black` is a font of its own, not a weight of Arial.
    let blocks = vec![Block::paragraph(vec![run("Roboto", Some(300)), run("Open Sans", Some(600)), run("Arial Black", None)])];
    let (bytes, _) = docx::export("f", &blocks, &PageSetup::default(), &images).unwrap();
    let (back, _, _) = docx::import(&bytes, &mut store()).unwrap();
    assert_eq!(back, blocks);
    // And through the shared document.
    assert_eq!(TextDoc::from_blocks(blocks.clone()).blocks(), blocks);
}

#[test]
fn even_pages_of_their_own_go_out_and_come_back() {
    let text = |s: &str| vec![Block::paragraph(vec![Inline::Text(s.into(), Marks::default())])];
    let setup = PageSetup { header: text("Lẻ"), even_pages: true, even_header: text("Chẵn"), even_footer: text("Chân chẵn"), ..PageSetup::default() };
    let (bytes, report) = docx::export("f", &text("x"), &setup, &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let (_, page, report) = docx::import(&bytes, &mut store()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    assert_eq!(page, setup);
    let doc = TextDoc::from_blocks(text("x"));
    doc.set_page(&setup);
    assert_eq!(doc.page(), setup);
    // Even pages are the left-hand ones of a printed book.
    let html = pp_office_text::html::page("f", &text("x"), &setup, &|s| s.to_string());
    assert!(html.contains("@page:left{@top-left{content:none}@top-left{content:\"Chẵn\"}@bottom-left{content:\"Chân chẵn\"}}"), "{html}");
}

/// A table wider than the text fits it, its columns in proportion.
#[test]
fn a_table_wider_than_the_text_is_narrowed_to_it() {
    // The text is 11906 - 1134 - 851 twips wide: 661 CSS pixels.
    let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:tbl><w:tblPr><w:tblW w:w="10646" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4200"/><w:gridCol w:w="6446"/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="851" w:right="851" w:bottom="851" w:left="1134" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>
</w:body></w:document>"#;
    let bytes = package(&[("word/document.xml", document)], &[]);
    let (blocks, _, _) = docx::import(&bytes, &mut store()).unwrap();
    let Block::Table { rows, .. } = &blocks[0] else { panic!("{blocks:?}") };
    let widths: Vec<u32> = rows[0].iter().map(|c| c.width[0]).collect();
    assert!(widths.iter().sum::<u32>().abs_diff(659) <= 2, "{widths:?}");
    assert!(widths[1] > widths[0] && widths[1] < widths[0] * 2, "{widths:?}");
}

/// A border that says `none` is no line: Google Docs writes one on every paragraph.
#[test]
fn a_paragraph_border_of_none_is_not_a_rule() {
    let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:pPr><w:pBdr><w:bottom w:val="none" w:sz="4" w:space="0" w:color="000000"/></w:pBdr></w:pPr></w:p>
<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="BFBFBF"/></w:pBdr></w:pPr></w:p>
<w:p><w:r><w:t>chữ</w:t></w:r></w:p>
</w:body></w:document>"#;
    let bytes = package(&[("word/document.xml", document)], &[]);
    let (blocks, _, _) = docx::import(&bytes, &mut store()).unwrap();
    let rules = blocks.iter().filter(|b| matches!(b, Block::Rule)).count();
    assert_eq!(rules, 1, "{blocks:?}");
}

/// A picture inside a choice of markup is read, not counted as a lost drawing:
/// Google Docs and Word write each one with a VML fallback.
#[test]
fn a_picture_in_alternate_content_is_read() {
    let document = format!(
        r#"<?xml version="1.0"?><w:document {NS} xmlns:v="urn:schemas-microsoft-com:vml"><w:body>
<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wpg"><w:drawing><wp:inline><wp:extent cx="952500" cy="1905000"/><wp:docPr id="1" name="image1.png"/><a:graphic><a:graphicData><a:blip r:embed="rIdI"/></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape><v:imagedata r:id="rIdI"/></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>
<w:p><w:r><mc:AlternateContent><mc:Fallback><w:pict><v:shape><v:imagedata r:id="rIdI"/></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>
<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor><a:graphic><a:graphicData/></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:rect/></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>
</w:body></w:document>"#
    );
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rIdI" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
</Relationships>"#;
    let bytes = package(&[("word/document.xml", &document), ("word/_rels/document.xml.rels", rels)], &[("word/media/image1.png", png())]);
    let (blocks, _, report) = docx::import(&bytes, &mut store()).unwrap();
    let pictures: Vec<_> = blocks.iter().filter_map(|b| if let Block::Image { width, height, .. } = b { Some((*width, *height)) } else { None }).collect();
    // The choice is read once, with its size; a fallback alone is read too.
    assert_eq!(pictures, [(Some(100), Some(200)), (None, None)], "{blocks:?}");
    // A shape with no picture is still counted.
    assert_eq!(report.0.get("drawings and shapes"), Some(&1), "{report:?}");
}

/// Pictures side by side in one Word paragraph stay side by side, and go
/// back out in one paragraph.
#[test]
fn pictures_in_the_line_survive_docx() {
    let document = format!(
        r#"<?xml version="1.0"?><w:document {NS}><w:body>
<w:p><w:r><w:drawing><wp:inline><wp:extent cx="952500" cy="1905000"/><wp:docPr id="1" name="a"/><a:graphic><a:graphicData><a:blip r:embed="rIdI"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r><w:r><w:t xml:space="preserve">   </w:t></w:r><w:r><w:drawing><wp:inline><wp:docPr id="2" name="b"/><a:graphic><a:graphicData><a:blip r:embed="rIdI"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Xem </w:t></w:r><w:r><w:drawing><wp:anchor><wp:docPr id="3" name="c"/><a:graphic><a:graphicData><a:blip r:embed="rIdI"/></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>
</w:body></w:document>"#
    );
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rIdI" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
</Relationships>"#;
    let bytes = package(&[("word/document.xml", &document), ("word/_rels/document.xml.rels", rels)], &[("word/media/image1.png", png())]);
    let (blocks, _, _) = docx::import(&bytes, &mut store()).unwrap();
    let pic = |w: Option<u32>, h: Option<u32>| Inline::Image { src: "asset:abc123".into(), alt: None, width: w, height: h };
    let row = Block::paragraph(vec![pic(Some(100), Some(200)), Inline::Text("   ".into(), Marks::default()), pic(None, None)]);
    // A floating picture is kept below its paragraph.
    let floating = Block::Image { src: "asset:abc123".into(), alt: None, title: None, width: None, height: None };
    let content = |b: &Block| match b {
        Block::Paragraph { inlines, .. } => Block::paragraph(inlines.clone()),
        other => other.clone(),
    };
    let got: Vec<Block> = blocks.iter().map(content).collect();
    assert_eq!(got, [row.clone(), Block::paragraph(vec![Inline::Text("Xem ".into(), Marks::default())]), floating], "{blocks:?}");

    let (bytes, report) = docx::export("f", std::slice::from_ref(&row), &PageSetup::default(), &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let (back, _, _) = docx::import(&bytes, &mut store()).unwrap();
    let Block::Paragraph { inlines, .. } = &back[0] else { panic!("{back:?}") };
    assert_eq!(inlines.iter().filter(|i| matches!(i, Inline::Image { .. })).count(), 2, "{back:?}");
}

/// Word can comment on a point between two letters, or on a space; the
/// comment takes the word beside it, so it has text to go back out with.
#[test]
fn comments_on_a_point_keep_a_word() {
    let w = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
    let document = format!(
        r#"<?xml version="1.0"?><w:document {w}><w:body>
<w:p><w:commentRangeStart w:id="0"/><w:ins w:id="9"><w:r></w:r></w:ins><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t>Đầu dòng</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Thanh toán nhanh </w:t></w:r><w:commentRangeStart w:id="1"/><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r><w:r><w:t>qua ví</w:t></w:r></w:p>
<w:p><w:r></w:r><w:commentRangeStart w:id="3"/><w:commentRangeEnd w:id="3"/><w:r><w:commentReference w:id="3"/></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">ứng dụng </w:t></w:r><w:commentRangeStart w:id="2"/><w:r><w:t xml:space="preserve"> </w:t></w:r><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r></w:p>
<w:sectPr/></w:body></w:document>"#
    );
    let comments = format!(r#"<?xml version="1.0"?><w:comments {w}><w:comment w:id="0" w:author="An"><w:p><w:r><w:t>một</w:t></w:r></w:p></w:comment><w:comment w:id="1" w:author="An"><w:p><w:r><w:t>hai</w:t></w:r></w:p></w:comment><w:comment w:id="2" w:author="An"><w:p><w:r><w:t>ba</w:t></w:r></w:p></w:comment><w:comment w:id="3" w:author="An"><w:p><w:r><w:t>bốn</w:t></w:r></w:p></w:comment></w:comments>"#);
    let bytes = package(&[("word/document.xml", &document), ("word/comments.xml", &comments)], &[]);
    let (blocks, page, threads, report) = docx::import_with_comments(&bytes, &mut store()).unwrap();
    assert_eq!(report.0.get("comments over no text of their own (kept without it)"), None, "{report:?}");
    let quotes: Vec<&str> = threads.iter().map(|t| t.quote.as_str()).collect();
    // On an empty line, the next line's first word.
    assert_eq!(quotes, ["Đầu", "nhanh", "dụng", "ứng"]);

    let (bytes, report) = docx::export_with_comments("t", &blocks, &page, &threads, &images).unwrap();
    assert_eq!(report.0.get("comments on text that is gone"), None, "{report:?}");
    let (back, _, again, _) = docx::import_with_comments(&bytes, &mut store()).unwrap();
    assert_eq!(again.iter().map(|t| (t.quote.as_str(), t.messages[0].text.as_str())).collect::<Vec<_>>(), [("Đầu", "một"), ("nhanh", "hai"), ("dụng", "ba"), ("ứng", "bốn")]);
    assert_eq!(back, blocks);
}
