//! `.docx` import and export.
#![cfg(feature = "docx")]

use std::io::Write;

use base64::Engine;
use pp_office_text::docx::{self, Image};
use pp_office_text::model::{Block, Cell, Inline, ListKind, Marks};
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
    let (bytes, report) = docx::export("Kế hoạch", &blocks, &images).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let (back, report) = docx::import(&bytes, &mut store()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    let md = TextDoc::from_blocks(back).markdown();
    assert_eq!(md, SAMPLE, "\n--- got ---\n{md}\n");
}

#[test]
fn what_docx_cannot_take_is_reported() {
    let blocks = TextDoc::from_markdown("Một ![x](asset:webp1) và ![y](https://example.com/a.png)\n\n- [ ] việc").blocks();
    let webp = |src: &str| (src == "asset:webp1").then(|| Image { mime: "image/webp".into(), bytes: b"RIFF0000WEBP".to_vec() });
    let (bytes, report) = docx::export("x", &blocks, &webp).unwrap();
    assert_eq!(report.0.len(), 2, "{report:?}");
    let (back, _) = docx::import(&bytes, &mut |_| Err("none".into())).unwrap();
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
    let table = Block::Table(vec![vec![top], vec![tall, cell("b")], vec![cell("c")]]);
    let (bytes, _) = docx::export("t", &[table.clone(), table.clone()], &images).unwrap();
    let (back, _) = docx::import(&bytes, &mut store()).unwrap();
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
    let (blocks, report) = docx::import(&bytes, &mut store()).unwrap();
    let md = TextDoc::from_blocks(blocks.clone()).markdown();
    assert_eq!(
        md,
        "# Báo cáo

## Phần một

**Đậm** <mark>đỏ</mark> [liên kết](https://example.com/) thêm trang 7

- Chấm
  - Con

1. Số
2. Số hai

- [x] Xong

Trong khung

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
    let Some(Block::Table(rows)) = blocks.iter().find(|b| matches!(b, Block::Table(_))) else { panic!() };
    assert_eq!((rows[0][0].colspan, rows[1][0].rowspan, rows[2].len()), (2, 2, 1));
    assert!(matches!(&blocks[3], Block::List { kind: ListKind::Bullet, .. }));
    let kinds: Vec<&String> = report.0.keys().collect();
    for what in ["footnotes", "page breaks", "equations", "page headers", "tracked deletions (left out)"] {
        assert!(report.0.contains_key(what), "{what} not in {kinds:?}");
    }
}

#[test]
fn not_a_docx() {
    assert!(docx::import(b"hello", &mut store()).is_err());
    assert!(docx::import(&package(&[("a.txt", "x")], &[]), &mut store()).is_err());
}

/// Writes the sample out for checking with other tools:
/// `PP_DOCX_OUT=/some/dir cargo test -p pp-office-text --features docx --test docx`.
#[test]
fn write_sample_for_other_tools() {
    let Ok(dir) = std::env::var("PP_DOCX_OUT") else { return };
    let blocks = TextDoc::from_markdown(SAMPLE).blocks();
    let (bytes, _) = docx::export("Kế hoạch", &blocks, &images).unwrap();
    std::fs::write(format!("{dir}/sample.docx"), bytes).unwrap();
}
