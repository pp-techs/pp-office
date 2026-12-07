//! `.xlsx` in and out. A file is something a workbook is made from or written
//! to; it is never what is edited.

use std::collections::HashMap;
use std::io::Cursor;

use ironcalc_base::expressions::token::Error;
use ironcalc_base::types::{Cell, FormulaValue, Workbook};
use ironcalc_base::Model;

use crate::doc::Doc;

pub fn import(bytes: &[u8], name: &str) -> Result<Doc, String> {
    let mut workbook = ironcalc::import::load_from_xlsx_bytes(bytes, name, "en", "UTC").map_err(|e| e.to_string())?;
    keep_google_results(&mut workbook);
    let cached = cached_results(&workbook);
    let model = Model::from_workbook(workbook, "en")?;
    let mut doc = Doc::from_model(model);
    choose_number_locale(&mut doc, cached);
    // The library reads cells and formats; the rest is read here.
    crate::xlsx_objects::import(bytes, &mut doc);
    // After the objects: a picture's size is measured against the file's rows.
    doc.fit_wrapped_rows();
    Ok(doc)
}

pub fn export(doc: &Doc) -> Result<Vec<u8>, String> {
    let cursor = ironcalc::export::save_xlsx_to_writer(doc.model(), Cursor::new(Vec::new())).map_err(|e| e.to_string())?;
    crate::xlsx_objects::export(doc, cursor.into_inner())
}

/// Google Sheets writes each cell of an array result (IMPORTRANGE, FILTER…)
/// as a fragment such as `"COMPUTED_VALUE""),"text`, with the real value as
/// the cell's saved result. Such a cell is that value, as Google and Excel show
/// it; evaluated, the fragment is only the text of its quotes. The first cell,
/// `IFERROR(__xludf.DUMMYFUNCTION("…"),value)`, stays a formula.
fn keep_google_results(workbook: &mut Workbook) {
    let mut strings: Option<HashMap<String, i32>> = None;
    for sheet in workbook.worksheets.iter_mut() {
        let marked: Vec<bool> = sheet.shared_formulas.iter().map(|f| f.contains("COMPUTED_VALUE")).collect();
        if !marked.contains(&true) {
            continue;
        }
        let found: Vec<(i32, i32, i32, FormulaValue)> = sheet
            .sheet_data
            .cells()
            .filter_map(|(row, column, cell)| match cell.as_ref() {
                Cell::CellFormula { f, s, v } if marked.get(*f as usize) == Some(&true) => Some((row, column, *s, v.clone())),
                _ => None,
            })
            .collect();
        for (row, column, s, v) in found {
            let cell = match v {
                FormulaValue::Number(v) => Cell::NumberCell { v, s },
                FormulaValue::Boolean(v) => Cell::BooleanCell { v, s },
                FormulaValue::Error { ei, .. } => Cell::ErrorCell { ei, s },
                FormulaValue::Text(text) => {
                    let index = strings.get_or_insert_with(|| workbook.shared_strings.iter().enumerate().map(|(i, t)| (t.clone(), i as i32)).collect());
                    let si = *index.entry(text.clone()).or_insert_with(|| {
                        workbook.shared_strings.push(text);
                        workbook.shared_strings.len() as i32 - 1
                    });
                    Cell::SharedString { si, s }
                }
                FormulaValue::Unevaluated => Cell::EmptyCell { s },
            };
            sheet.sheet_data.set_cell(row, column, cell);
        }
    }
}

/// A formula cell and the result the program that wrote the file stored.
struct Cached {
    sheet: u32,
    row: i32,
    col: i32,
    value: FormulaValue,
}

fn cached_results(workbook: &Workbook) -> Vec<Cached> {
    let mut list = Vec::new();
    for (sheet, ws) in workbook.worksheets.iter().enumerate() {
        for row in ws.sheet_data.rows() {
            for col in ws.sheet_data.columns_in_row(row) {
                if let Some(Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. }) = ws.cell(row, col).as_deref() {
                    list.push(Cached { sheet: sheet as u32, row, col, value: v.clone() });
                }
            }
        }
    }
    list
}

/// Functions whose result changes with time or chance: no evidence.
const VOLATILE: [&str; 5] = ["TODAY(", "NOW(", "RAND(", "RANDBETWEEN(", "RANDARRAY("];

/// Keeps the cells that are evidence: a stored result, no volatile function.
fn keep_evidence(doc: &Doc, cached: &mut Vec<Cached>) {
    let model = doc.model();
    cached.retain(|c| {
        let formula = model.get_cell_formula(c.sheet, c.row, c.col).ok().flatten().unwrap_or_default().to_uppercase();
        !matches!(c.value, FormulaValue::Unevaluated) && !VOLATILE.iter().any(|f| formula.contains(f))
    });
}

/// For each cell, whether its computed result is what the file stored.
fn matching(doc: &Doc, cached: &[Cached]) -> Vec<bool> {
    let model = doc.model();
    cached
        .iter()
        .map(|c| {
            let Ok(ws) = model.workbook.worksheet(c.sheet) else { return false };
            match ws.cell(c.row, c.col).as_deref() {
                Some(Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. }) => same_result(&c.value, v),
                _ => false,
            }
        })
        .collect()
}

fn same_result(stored: &FormulaValue, now: &FormulaValue) -> bool {
    match (stored, now) {
        (FormulaValue::Number(a), FormulaValue::Number(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
        (FormulaValue::Text(a), FormulaValue::Text(b)) => a == b,
        (FormulaValue::Boolean(a), FormulaValue::Boolean(b)) => a == b,
        (FormulaValue::Error { ei: a, .. }, FormulaValue::Error { ei: b, .. }) => a == b,
        // Google Sheets writes errors as text.
        (FormulaValue::Text(a), FormulaValue::Error { ei, .. }) => *a == ei.to_string(),
        _ => false,
    }
}

/// Picks the number locale the file was computed in: `vi` (1.234,5) when the
/// stored results agree with it on clearly more cells than with `en`, and on
/// none fewer. Only tried when `en` leaves cells that disagree in a way the
/// number locale could explain.
fn choose_number_locale(doc: &mut Doc, mut cached: Vec<Cached>) {
    keep_evidence(doc, &mut cached);
    let en = matching(doc, &cached);
    if !cached.iter().zip(&en).any(|(c, m)| !m && locale_could_explain(doc, c)) {
        return;
    }
    doc.use_number_locale("vi");
    let vi = matching(doc, &cached);
    let gained = en.iter().zip(&vi).filter(|(e, v)| !**e && **v).count();
    let lost = en.iter().zip(&vi).filter(|(e, v)| **e && !**v).count();
    if !prefers_vi(gained, lost) {
        doc.use_number_locale("en");
    }
}

/// Whether reading numbers another way could give the stored result: text
/// with digits (`TEXT`, joined numbers) or `#VALUE!` (text read as a number). Another
/// number or `#DIV/0!` where the file has a number is most often a date from
/// `TODAY()`, and computing a large workbook twice more for it costs seconds.
fn locale_could_explain(doc: &Doc, c: &Cached) -> bool {
    let Ok(ws) = doc.model().workbook.worksheet(c.sheet) else { return false };
    let now = match ws.cell(c.row, c.col).as_deref() {
        Some(Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. }) => v.clone(),
        _ => return false,
    };
    match (&c.value, &now) {
        // Only text with digits in it can be a number written another way.
        (FormulaValue::Text(text), _) => text.bytes().any(|b| b.is_ascii_digit()),
        (_, FormulaValue::Error { ei: Error::VALUE, .. }) => true,
        _ => false,
    }
}

/// At least two cells more, and every cell that agreed with `en` still agrees.
fn prefers_vi(gained: usize, lost: usize) -> bool {
    gained >= 2 && lost == 0
}
