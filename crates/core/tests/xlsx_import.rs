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
