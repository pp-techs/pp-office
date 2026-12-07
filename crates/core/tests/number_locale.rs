//! How numbers are written (1,234.5 or 1.234,5) is a setting of the workbook,
//! apart from formula syntax, which stays English.

use ironcalc_base::{Model, UserModel};
use pp_office_core::doc::{NUMBER_LOCALE_ID, SETTINGS_KIND};
use pp_office_core::{Doc, Op, OpError};
use serde_json::{json, Value};

fn number_locale(value: Option<&str>) -> Op {
    Op::Extra { sheet: 0, kind: SETTINGS_KIND.into(), id: NUMBER_LOCALE_ID.into(), value: value.map(|v| json!(v)) }
}

/// A workbook with `cells` typed into the first rows of column A.
fn book(cells: &[&str]) -> Doc {
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let cells: Vec<Value> = cells.iter().enumerate().map(|(i, c)| json!([i + 1, 1, c])).collect();
    let op: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": cells})).unwrap();
    doc.apply(&[op]).unwrap();
    doc
}

/// What A`row` shows, what its editor holds and its formula.
fn cell(doc: &Doc, row: i32) -> (String, String, Option<String>) {
    let v = doc.cell_json(doc.sheet_ids()[0], row, 1);
    let s = |k: &str| v[k].as_str().map(str::to_string);
    (s("text").unwrap_or_default(), s("input").unwrap_or_default(), s("formula"))
}

fn text(doc: &Doc, row: i32) -> String {
    cell(doc, row).0
}

#[test]
fn text_groups_thousands_as_the_locale_does() {
    let mut doc = book(&["50700", "=TEXT(A1*5%,\"#,##0\")", "=TEXT(1234.5,\"#,##0.00\")"]);
    assert_eq!(text(&doc, 2), "2,535");
    assert_eq!(text(&doc, 3), "1,234.50");
    doc.apply(&[number_locale(Some("vi"))]).unwrap();
    assert_eq!(doc.number_locale(), "vi");
    assert_eq!(text(&doc, 2), "2.535");
    assert_eq!(text(&doc, 3), "1.234,50");
}

#[test]
fn dates_are_named_in_vietnamese() {
    let mut doc = book(&["=TEXT(DATE(2025,12,15),\"dddd d mmmm\")", "=TEXT(DATE(2025,12,14),\"ddd d mmm\")"]);
    doc.apply(&[number_locale(Some("vi"))]).unwrap();
    assert_eq!(text(&doc, 1), "Thứ Hai 15 tháng 12");
    assert_eq!(text(&doc, 2), "CN 14 thg 12");
}

#[test]
fn text_with_a_decimal_comma_reads_as_a_number() {
    let formula = "=IF(ISNUMBER(SEARCH(\"k\",A1)),SUBSTITUTE(A1,\"k\",\"\")*1000,A1)";
    let mut doc = book(&["3,3k", formula, "=\"3,3\"*1000", "=VALUE(\"1.234,5\")", "=\"1.5\"*2"]);
    // In English "3,3" is not a number.
    assert_eq!(text(&doc, 2), "#VALUE!");
    assert_eq!(text(&doc, 3), "#VALUE!");
    assert_eq!(text(&doc, 4), "#VALUE!");
    assert_eq!(text(&doc, 5), "3");
    doc.apply(&[number_locale(Some("vi"))]).unwrap();
    assert_eq!(text(&doc, 2), "3300");
    assert_eq!(text(&doc, 3), "3300");
    assert_eq!(text(&doc, 4), "1234,5");
    // What reads only in English still reads.
    assert_eq!(text(&doc, 5), "3");
}

#[test]
fn criteria_read_numbers_in_the_locale() {
    let mut doc = book(&["1.5", "2.5", "3.5", "=COUNTIF(A1:A3,\">2,5\")"]);
    doc.apply(&[number_locale(Some("vi"))]).unwrap();
    assert_eq!(text(&doc, 4), "1");
}

#[test]
fn formulas_and_input_stay_english() {
    let mut doc = book(&["3.5", "4", "=SUM(A1,A2)", "=3.5*2", "1,234.5"]);
    doc.apply(&[number_locale(Some("vi"))]).unwrap();
    // Typed after the switch: still English.
    let sheet = doc.sheet_ids()[0];
    let op: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": [[6, 1, "=ROUND(A1/3,2)"], [7, 1, "2.25"]]})).unwrap();
    doc.apply(&[op]).unwrap();
    assert_eq!(cell(&doc, 1), ("3,5".into(), "3.5".into(), None));
    assert_eq!(cell(&doc, 3), ("7,5".into(), "=SUM(A1,A2)".into(), Some("=SUM(A1,A2)".into())));
    assert_eq!(cell(&doc, 4), ("7".into(), "=3.5*2".into(), Some("=3.5*2".into())));
    // Read as English, shown with the format the typing gave.
    assert_eq!(text(&doc, 5), "1.234,50");
    assert_eq!(cell(&doc, 6), ("1,17".into(), "=ROUND(A1/3,2)".into(), Some("=ROUND(A1/3,2)".into())));
    assert_eq!(cell(&doc, 7).1, "2.25");
}

#[test]
fn the_setting_is_kept_undone_and_checked() {
    let mut doc = book(&["1234.5"]);
    let (_, undo) = doc.apply_with_inverse(&[number_locale(Some("vi"))]).unwrap();
    assert_eq!(text(&doc, 1), "1234,5");

    let back = Doc::from_snapshot(&doc.snapshot()).unwrap();
    assert_eq!(back.number_locale(), "vi");
    assert_eq!(text(&back, 1), "1234,5");

    doc.apply(&undo.unwrap()).unwrap();
    assert_eq!(doc.number_locale(), "en");
    assert_eq!(text(&doc, 1), "1234.5");

    assert!(matches!(doc.apply(&[number_locale(Some("xx"))]), Err(OpError::Invalid(_))));
}

#[test]
fn a_snapshot_without_the_setting_is_english() {
    // How every snapshot was written before the setting existed.
    let mut model = Model::new_empty("t", "en", "UTC", "en").unwrap();
    model.set_user_input(0, 1, 1, "1234.5".into()).unwrap();
    model.set_user_input(0, 2, 1, "=TEXT(A1,\"#,##0.0\")".into()).unwrap();
    let model = UserModel::from_model(model).to_bytes();
    let extras = br#"{"items":{}}"#;
    let mut bytes = b"PPO1".to_vec();
    bytes.extend_from_slice(&(extras.len() as u32).to_le_bytes());
    bytes.extend_from_slice(extras);
    bytes.extend_from_slice(&model);

    let doc = Doc::from_snapshot(&bytes).unwrap();
    assert_eq!(doc.number_locale(), "en");
    assert_eq!(text(&doc, 1), "1234.5");
    assert_eq!(text(&doc, 2), "1,234.5");
}

#[cfg(feature = "xlsx")]
mod import {
    use super::*;
    use pp_office_core::xlsx;

    const CELLS: [&str; 5] = ["50700", "3,3k", "=TEXT(A1*5%,\"#,##0\")", "=SUBSTITUTE(A2,\"k\",\"\")*1000", "=A1*2"];

    #[test]
    fn a_file_computed_the_vietnamese_way_reads_as_vi() {
        // The file stores what the formulas gave in `vi`: "2.535" and 3300.
        let mut doc = book(&CELLS);
        doc.apply(&[number_locale(Some("vi"))]).unwrap();
        let back = xlsx::import(&xlsx::export(&doc).unwrap(), "t").unwrap();
        assert_eq!(back.number_locale(), "vi");
        assert_eq!(text(&back, 3), "2.535");
        assert_eq!(text(&back, 4), "3300");
    }

    #[test]
    fn a_file_computed_in_english_stays_en() {
        let doc = book(&CELLS);
        let back = xlsx::import(&xlsx::export(&doc).unwrap(), "t").unwrap();
        assert_eq!(back.number_locale(), "en");
        assert_eq!(text(&back, 3), "2,535");
    }

    #[test]
    fn the_export_does_not_depend_on_the_locale() {
        // Numbers raw, formats and formulas in English; only cached results differ.
        let en = book(&["1234.5", "=A1*2"]);
        let mut vi = book(&["1234.5", "=A1*2"]);
        vi.apply(&[number_locale(Some("vi"))]).unwrap();
        let sheet = |doc: &Doc| {
            let bytes = xlsx::export(doc).unwrap();
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
            let mut xml = String::new();
            std::io::Read::read_to_string(&mut zip.by_name("xl/worksheets/sheet1.xml").unwrap(), &mut xml).unwrap();
            xml
        };
        assert_eq!(sheet(&en), sheet(&vi));
        assert!(sheet(&vi).contains("<v>1234.5</v>"));
    }
}
