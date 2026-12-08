//! Files other programs write open as those programs show them.
#![cfg(feature = "xlsx")]

use std::io::{Cursor, Read, Write};

use pp_office_core::{xlsx, Doc, Op};
use serde_json::json;

/// The same file with one part changed.
fn rewrite(bytes: &[u8], part: &str, change: impl Fn(String) -> String) -> Vec<u8> {
    let mut from = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut to = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..from.len() {
        let mut entry = from.by_index(i).unwrap();
        let name = entry.name().unwrap().to_string();
        let mut text = Vec::new();
        entry.read_to_end(&mut text).unwrap();
        if name == part {
            text = change(String::from_utf8(text).unwrap()).into_bytes();
        }
        to.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        to.write_all(&text).unwrap();
    }
    to.finish().unwrap().into_inner()
}

fn workbook(cells: serde_json::Value) -> Vec<u8> {
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let op: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": cells})).unwrap();
    doc.apply(&[op]).unwrap();
    xlsx::export(&doc).unwrap()
}

fn shown(doc: &Doc, row: i32, column: i32) -> String {
    doc.model().get_formatted_cell_value(0, row, column).unwrap()
}

fn between(text: &str, open: &str, close: &str) -> (usize, usize) {
    let start = text.find(open).unwrap();
    let end = text[start..].find(close).unwrap() + start + close.len();
    (start, end)
}

#[test]
fn styles_without_cell_styles_open() {
    // Some generators leave out <cellStyleXfs> and <cellStyles>; both are optional.
    let file = rewrite(&workbook(json!([[1, 1, "giữ"], [2, 1, "2"]])), "xl/styles.xml", |mut xml| {
        for tag in ["cellStyleXfs", "cellStyles"] {
            let (start, end) = between(&xml, &format!("<{tag}"), &format!("</{tag}>"));
            xml.replace_range(start..end, "");
        }
        xml
    });
    let doc = xlsx::import(&file, "t").unwrap();
    assert_eq!(shown(&doc, 1, 1), "giữ");
    assert_eq!(shown(&doc, 2, 1), "2");
    xlsx::export(&doc).unwrap();
}

#[test]
fn google_array_results_keep_their_values() {
    // Google Sheets writes an array formula as its first cell plus one
    // "COMPUTED_VALUE" fragment per other cell, each holding its result.
    let data = r#"<sheetData>
<row r="1"><c r="A1" t="str"><f>IFERROR(__xludf.DUMMYFUNCTION("FILTER(Data!A:B,Data!B:B&gt;0)"),"Tên")</f><v>Tên</v></c><c r="B1" t="str"><f>"COMPUTED_VALUE"</f><v>Số</v></c></row>
<row r="2"><c r="A2" t="str"><f>"COMPUTED_VALUE"</f><v>An</v></c><c r="B2"><f>"COMPUTED_VALUE"</f><v>42</v></c><c r="C2"><f>B2*2</f><v>84</v></c></row>
<row r="3"><c r="A3" t="b"><f>"COMPUTED_VALUE"</f><v>1</v></c><c r="B3" t="e"><f>"COMPUTED_VALUE"</f><v>#N/A</v></c></row>
</sheetData>"#;
    let file = rewrite(&workbook(json!([[1, 1, "x"]])), "xl/worksheets/sheet1.xml", |mut xml| {
        let (start, end) = between(&xml, "<sheetData", "</sheetData>");
        xml.replace_range(start..end, data);
        xml
    });
    let doc = xlsx::import(&file, "t").unwrap();
    let model = doc.model();
    assert_eq!(shown(&doc, 1, 1), "Tên");
    assert!(model.get_cell_formula(0, 1, 1).unwrap().is_some(), "the first cell stays a formula");
    assert_eq!(shown(&doc, 1, 2), "Số");
    assert_eq!(shown(&doc, 2, 1), "An");
    assert_eq!(shown(&doc, 2, 2), "42");
    assert_eq!(model.get_cell_formula(0, 2, 2).unwrap(), None);
    assert_eq!(shown(&doc, 2, 3), "84", "formulas reading the results see the values");
    assert_eq!(shown(&doc, 3, 1), "TRUE");
    assert_eq!(shown(&doc, 3, 2), "#N/A");

    let back = xlsx::import(&xlsx::export(&doc).unwrap(), "t").unwrap();
    assert_eq!(shown(&back, 2, 1), "An");
    assert_eq!(shown(&back, 2, 3), "84");
}

#[test]
fn only_excel_errors_are_written() {
    // A circular reference is #CIRC! inside IronCalc; Excel knows no such error.
    let file = workbook(json!([[1, 1, "=A1+1"], [2, 1, "=1/0"]]));
    let mut sheet = String::new();
    zip::ZipArchive::new(Cursor::new(&file)).unwrap().by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut sheet).unwrap();
    assert!(!sheet.contains("#CIRC!"), "{sheet}");
    assert!(sheet.contains("<v>#REF!</v>"), "{sheet}");
    assert!(sheet.contains("<v>#DIV/0!</v>"), "{sheet}");
}

#[test]
fn inline_strings_without_text_are_empty() {
    // Some generators style every cell of a form as `<c t="inlineStr"/>`.
    let data = r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Lịch sử giao dịch dài</t></is></c><c r="B1" s="0" t="inlineStr"></c><c r="C1" t="inlineStr"><is><t></t></is></c></row></sheetData>"#;
    let file = rewrite(&workbook(json!([[1, 1, "x"]])), "xl/worksheets/sheet1.xml", |mut xml| {
        let (start, end) = between(&xml, "<sheetData", "</sheetData>");
        xml.replace_range(start..end, data);
        xml
    });
    let doc = xlsx::import(&file, "t").unwrap();
    let model = doc.model();
    assert_eq!(shown(&doc, 1, 1), "Lịch sử giao dịch dài");
    assert!(model.is_empty_cell(0, 1, 2).unwrap(), "no <is>: nothing in the cell");
    assert!(!model.is_empty_cell(0, 1, 3).unwrap(), "an empty <t> is an empty string");
}

#[test]
fn font_flags_that_say_off_are_off() {
    // As some generators write every flag of every font, on or off.
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let rect = |c: i32| serde_json::from_value(json!({"r1": 1, "c1": c, "r2": 1, "c2": c})).unwrap();
    let bold = |c: i32| Op::Style { sheet, rect: rect(c), path: "font.b".into(), value: "true".into() };
    let cells: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": [[1, 1, "tắt"], [1, 2, "bật"]]})).unwrap();
    let italic = Op::Style { sheet, rect: rect(2), path: "font.i".into(), value: "true".into() };
    doc.apply(&[cells, bold(1), bold(2), italic]).unwrap();
    let file = rewrite(&xlsx::export(&doc).unwrap(), "xl/styles.xml", |xml| {
        // The bold font says every flag is off; the bold italic one says on.
        let mut out = String::new();
        let mut rest = xml.as_str();
        while let Some(start) = rest.find("<font>") {
            let end = start + rest[start..].find("</font>").unwrap() + "</font>".len();
            let font = &rest[start..end];
            let font = match (font.contains("<b/>"), font.contains("<i/>")) {
                (true, false) => font.replace("<b/>", r#"<b val="false"/><i val="0"/><u val="none"/><strike val="off"/>"#),
                (true, true) => font.replace("<b/>", r#"<b val="true"/><u val="single"/><strike/>"#).replace("<i/>", r#"<i val="1"/>"#),
                _ => font.to_string(),
            };
            out.push_str(&rest[..start]);
            out.push_str(&font);
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    });
    let back = xlsx::import(&file, "t").unwrap();
    let style = |c: i32| back.model().get_style_for_cell(0, 1, c).unwrap().font;
    let off = style(1);
    assert!(!off.b && !off.i && !off.u && !off.strike, "{off:?}");
    let on = style(2);
    assert!(on.b && on.i && on.u && on.strike, "{on:?}");
}

#[test]
fn a_picture_drawn_inside_its_box_keeps_its_shape() {
    // A logo in a box of cells, moved in at the top and bottom (fillRect)
    // so it is not stretched.
    const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let image = json!({"anchor": {"r": 2, "c": 2}, "dx": 0.0, "dy": 0.0, "w": 200.0, "h": 100.0, "src": PIXEL});
    doc.apply(&[Op::Extra { sheet, kind: "image".into(), id: "i".into(), value: Some(image) }]).unwrap();
    let file = rewrite(&xlsx::export(&doc).unwrap(), "xl/drawings/drawing1.xml", |xml| {
        assert!(xml.contains("<a:fillRect/>"), "{xml}");
        xml.replace("<a:fillRect/>", r#"<a:fillRect l="10000" t="12500" r="0" b="12500"/>"#)
    });
    let back = xlsx::import(&file, "t").unwrap();
    let got: Vec<_> = back.extras.items.values().filter(|i| i.kind == "image").map(|i| i.value.clone()).collect();
    assert_eq!(got.len(), 1);
    let v = &got[0];
    assert_eq!((v["dx"].as_f64(), v["dy"].as_f64(), v["w"].as_f64(), v["h"].as_f64()), (Some(20.0), Some(13.0), Some(180.0), Some(75.0)), "{v}");
}

#[test]
fn inline_strings_keep_the_formatting_of_their_parts() {
    // As a bank's statement generator writes them: runs in the sheet itself.
    let data = r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><r><rPr><rFont val="Times"/><b val="true"/></rPr><t xml:space="preserve">Số tài khoản</t></r><r><rPr><rFont val="Times"/><i val="true"/></rPr><t xml:space="preserve">/Account No: </t></r><r><rPr><rFont val="Times"/><b val="true"/></rPr><t xml:space="preserve">0948</t></r></is></c><c r="B1" t="inlineStr"><is><r><rPr><b val="true"/></rPr><t>Một kiểu</t></r></is></c></row></sheetData>"#;
    let file = rewrite(&workbook(json!([[1, 1, "x"]])), "xl/worksheets/sheet1.xml", |mut xml| {
        let (start, end) = between(&xml, "<sheetData", "</sheetData>");
        xml.replace_range(start..end, data);
        xml
    });
    let doc = xlsx::import(&file, "t").unwrap();
    assert_eq!(shown(&doc, 1, 1), "Số tài khoản/Account No: 0948");
    let rich: Vec<_> = doc.extras.items.values().filter(|i| i.kind == "rich").map(|i| i.value.clone()).collect();
    // One look throughout (B1) is not formatting of a part.
    assert_eq!(rich.len(), 1, "{rich:?}");
    let runs = &rich[0]["runs"];
    assert_eq!(runs[0]["t"], "Số tài khoản");
    assert_eq!(runs[0]["b"], true);
    assert_eq!(runs[1]["i"], true);
    assert!(runs[1].get("b").is_none(), "{runs}");
    assert_eq!(runs[2]["b"], true);
    assert_eq!(rich[0]["text"], "Số tài khoản/Account No: 0948");

    // And out again, as rich shared strings.
    let back = xlsx::import(&xlsx::export(&doc).unwrap(), "t").unwrap();
    let again: Vec<_> = back.extras.items.values().filter(|i| i.kind == "rich").map(|i| i.value.clone()).collect();
    assert_eq!(again, rich);
}

#[test]
fn a_font_without_size_or_name_has_the_default_fonts() {
    // Google Sheets writes fonts that only say what differs from the first.
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let cells: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": [[1, 1, "đậm"]]})).unwrap();
    let rect = serde_json::from_value(json!({"r1": 1, "c1": 1, "r2": 1, "c2": 1})).unwrap();
    doc.apply(&[cells, Op::Style { sheet, rect, path: "font.b".into(), value: "true".into() }]).unwrap();
    let drop = |font: &str, tag: &str| -> String {
        let Some(at) = font.find(&format!("<{tag} ")) else { return font.to_string() };
        let end = at + font[at..].find("/>").unwrap() + 2;
        format!("{}{}", &font[..at], &font[end..])
    };
    let file = rewrite(&xlsx::export(&doc).unwrap(), "xl/styles.xml", |xml| {
        let mut out = String::new();
        let mut rest = xml.as_str();
        let mut first = true;
        while let Some(start) = rest.find("<font>") {
            let end = start + rest[start..].find("</font>").unwrap() + "</font>".len();
            let font = if first { r#"<font><sz val="10"/><name val="Arial"/></font>"#.to_string() } else { drop(&drop(&rest[start..end], "sz"), "name") };
            first = false;
            out.push_str(&rest[..start]);
            out.push_str(&font);
            rest = &rest[end..];
        }
        out.push_str(rest);
        assert!(out.contains("<b/>") && !out.contains(r#"<sz val="11"#), "{out}");
        out
    });
    let back = xlsx::import(&file, "t").unwrap();
    let font = back.model().get_style_for_cell(0, 1, 1).unwrap().font;
    assert!(font.b, "{font:?}");
    assert_eq!((font.sz, font.name.as_str()), (10, "Arial"), "{font:?}");
}

#[test]
fn cells_without_a_value_are_empty() {
    // `<c t="n"/>` is a styled empty cell, not 0.
    let data = r#"<sheetData><row r="1"><c r="A1" t="n"></c><c r="B1" t="n"><v></v></c><c r="C1" t="s"/><c r="D1" t="b"/><c r="E1"><v>0</v></c></row></sheetData>"#;
    let file = rewrite(&workbook(json!([[1, 1, "x"]])), "xl/worksheets/sheet1.xml", |mut xml| {
        let (start, end) = between(&xml, "<sheetData", "</sheetData>");
        xml.replace_range(start..end, data);
        xml
    });
    let doc = xlsx::import(&file, "t").unwrap();
    let model = doc.model();
    for column in 1..=4 {
        assert!(model.is_empty_cell(0, 1, column).unwrap(), "column {column} holds {:?}", shown(&doc, 1, column));
    }
    assert_eq!(shown(&doc, 1, 5), "0");
}

#[test]
fn a_font_named_by_no_one_has_the_themes() {
    // Every font says only its scheme: the theme's typeface, Excel's when there
    // is no theme.
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let cells: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": [[1, 1, "a"]]})).unwrap();
    doc.apply(&[cells]).unwrap();
    let unnamed = |xml: String| {
        let mut out = xml.clone();
        while let Some(at) = out.find("<name ") {
            let end = at + out[at..].find("/>").unwrap() + 2;
            out.replace_range(at..end, "");
        }
        out
    };
    let file = rewrite(&xlsx::export(&doc).unwrap(), "xl/styles.xml", unnamed);
    let name = |bytes: &[u8]| xlsx::import(bytes, "t").unwrap().model().get_style_for_cell(0, 1, 1).unwrap().font.name;
    let themed = rewrite(&file, "xl/theme/theme1.xml", |xml| {
        let at = xml.find("<a:minorFont>").unwrap() + "<a:minorFont>".len();
        let end = at + xml[at..].find("/>").unwrap() + 2;
        format!("{}<a:latin typeface=\"Aptos\"/>{}", &xml[..at], &xml[end..])
    });
    assert_eq!(name(&themed), "Aptos");
}

#[test]
fn hair_borders_stay_hair() {
    // Excel's finest line was written back as a thin one.
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let ops: Vec<Op> = serde_json::from_value(json!([
        {"t": "input", "sheet": sheet, "cells": [[1, 1, "a"]]},
        {"t": "border", "sheet": sheet, "rect": {"r1": 1, "c1": 1, "r2": 1, "c2": 1}, "kind": "All", "style": "hair", "color": "#000000"}
    ]))
    .unwrap();
    doc.apply(&ops).unwrap();
    let styles = |bytes: &[u8]| {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        zip.by_name("xl/styles.xml").unwrap().read_to_string(&mut xml).unwrap();
        xml
    };
    let file = xlsx::export(&doc).unwrap();
    assert!(styles(&file).contains("style=\"hair\""));
    let again = xlsx::import(&file, "t").unwrap();
    assert_eq!(again.model().get_style_for_cell(0, 1, 1).unwrap().border.top.unwrap().style.to_string(), "hair");
    let stored = Doc::from_snapshot(&again.snapshot()).unwrap();
    assert!(styles(&xlsx::export(&stored).unwrap()).contains("style=\"hair\""));
}
