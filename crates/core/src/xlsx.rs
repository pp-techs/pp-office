//! `.xlsx` in and out. A file is something a workbook is made from or written
//! to; it is never what is edited.

use std::io::Cursor;

use ironcalc_base::Model;

use crate::doc::Doc;

pub fn import(bytes: &[u8], name: &str) -> Result<Doc, String> {
    let workbook = ironcalc::import::load_from_xlsx_bytes(bytes, name, "en", "UTC").map_err(|e| e.to_string())?;
    let model = Model::from_workbook(workbook, "en")?;
    let mut doc = Doc::from_model(model);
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
