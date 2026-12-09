//! What sits beside the cells survives a trip through `.xlsx`.
#![cfg(feature = "xlsx")]

use std::collections::BTreeMap;
use std::io::{Read, Write};

use pp_office_core::{xlsx, Doc, Op};
use serde_json::{json, Value};

const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn of(doc: &Doc, sheet: u32, kind: &str) -> Vec<Value> {
    let mut list: Vec<Value> =
        doc.extras.items.values().filter(|i| i.sheet == sheet && i.kind == kind).map(|i| i.value.clone()).collect();
    list.sort_by_key(|v| v.to_string());
    list
}

#[test]
fn objects_round_trip() {
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let rect = |c: i32| json!({"r1": 2, "c1": c, "r2": 9, "c2": c});
    let rules = [
        json!({"rect": rect(1), "type": "list", "values": ["a & b", "\"c\"", "<d>"], "strict": true}),
        json!({"rect": rect(2), "type": "range", "source": "Sheet1!$H$1:$H$3", "strict": false}),
        json!({"rect": rect(3), "type": "checkbox", "strict": true}),
        json!({"rect": rect(4), "type": "number", "op": "between", "a": "1", "b": "10.5", "strict": true}),
        json!({"rect": rect(5), "type": "number", "op": "gt", "a": "3", "integer": true, "strict": true}),
        json!({"rect": rect(6), "type": "date", "op": "gte", "a": "2026-02-28", "strict": false}),
        json!({"rect": rect(7), "type": "textLength", "op": "lte", "a": "20", "strict": true}),
    ];
    let image = json!({"anchor": {"r": 3, "c": 2}, "dx": 5.0, "dy": 4.0, "w": 120.0, "h": 80.0, "src": PIXEL});
    let comment = json!({"anchor": {"r": 2, "c": 2}, "items": [{"author": "An", "text": "Dòng 1\nDòng 2 <&>", "ts": 0}, {"author": "Bình \"B\"", "text": "trả lời", "ts": 1_796_292_000_000i64}]});
    let filter = json!({"rect": {"r1": 1, "c1": 1, "r2": 4, "c2": 2}, "cols": {"0": ["bỏ"]}});

    let mut ops: Vec<Op> = Vec::new();
    let mut extra = |kind: &str, id: &str, value: &Value| {
        ops.push(Op::Extra { sheet, kind: kind.into(), id: id.into(), value: Some(value.clone()) });
    };
    for (i, rule) in rules.iter().enumerate() {
        extra("validation", &format!("v{i}"), rule);
    }
    extra("image", "i", &image);
    extra("comment", "c", &comment);
    extra("comment", "done", &json!({"anchor": {"r": 8, "c": 8}, "resolved": true, "items": [{"author": "An", "text": "xong", "ts": 1000}]}));
    extra("filter", "f", &filter);
    let cells = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": [[1, 1, "Tên"], [2, 1, "giữ"], [3, 1, "bỏ"], [4, 1, "giữ"]]})).unwrap();
    let hide = serde_json::from_value(json!({"t": "hideRows", "sheet": sheet, "from": 3, "to": 3, "hidden": true})).unwrap();
    ops.extend([cells, hide]);
    doc.apply(&ops).unwrap();

    // Twice, so what was read back writes the same file.
    let once = xlsx::import(&xlsx::export(&doc).unwrap(), "t").unwrap();
    let back = xlsx::import(&xlsx::export(&once).unwrap(), "t").unwrap();
    let sheet2 = back.sheet_ids()[0];

    let mut want = rules.to_vec();
    want.sort_by_key(|v| v.to_string());
    assert_eq!(of(&back, sheet2, "validation"), want);
    let mut threads = vec![comment, json!({"anchor": {"r": 8, "c": 8}, "resolved": true, "items": [{"author": "An", "text": "xong", "ts": 1000}]})];
    threads.sort_by_key(|v| v.to_string());
    assert_eq!(of(&back, sheet2, "comment"), threads);
    assert_eq!(of(&back, sheet2, "image"), vec![image]);
    assert_eq!(of(&back, sheet2, "filter"), vec![filter]);
    if let Ok(path) = std::env::var("PP_XLSX_SAMPLE") {
        std::fs::write(path, xlsx::export(&back).unwrap()).unwrap();
    }
}

#[test]
fn formatting_inside_a_cell_round_trips_and_wrapped_rows_grow() {
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let rich = json!({"rect": {"r1": 1, "c1": 1, "r2": 1, "c2": 1}, "text": "thường <đỏ>\nđậm", "runs": [{"t": "thường "}, {"t": "<đỏ>\n", "fc": "#FF0000"}, {"t": "đậm", "b": true}]});
    // Left over from a text the cell no longer holds.
    let stale = json!({"rect": {"r1": 2, "c1": 1, "r2": 2, "c2": 1}, "text": "cũ", "runs": [{"t": "c", "b": true}, {"t": "ũ"}]});
    let extra = |id: &str, value: &Value| Op::Extra { sheet, kind: "rich".into(), id: id.into(), value: Some(value.clone()) };
    let input = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": [[1, 1, "thường <đỏ>\nđậm"], [2, 1, "mới"], [3, 1, "một\nhai\nba\nbốn"]]})).unwrap();
    let hide = serde_json::from_value(json!({"t": "hideRows", "sheet": sheet, "from": 3, "to": 3, "hidden": true})).unwrap();
    doc.apply(&[input, extra("a", &rich), extra("b", &stale), hide]).unwrap();

    let back = xlsx::import(&xlsx::export(&doc).unwrap(), "t").unwrap();
    let sheet2 = back.sheet_ids()[0];
    assert_eq!(of(&back, sheet2, "rich"), vec![rich]);
    let idx = back.sheet_index(sheet2).unwrap();
    assert_eq!(back.model().get_formatted_cell_value(idx, 2, 1).unwrap(), "mới");
    // The hidden row stays hidden, and fits once shown.
    let mut back = back;
    assert_eq!(back.model().get_row_height(idx, 3).unwrap(), 0.0);
    back.apply(&[serde_json::from_value(json!({"t": "hideRows", "sheet": sheet2, "from": 3, "to": 3, "hidden": false})).unwrap()]).unwrap();
    let height = |row| back.model().get_row_height(idx, row).unwrap();
    assert!(height(3) > height(2) * 2.0, "{} {}", height(3), height(2));
}

/// A sheet of sales: names on row 1, quarters in column A.
fn sales() -> (Doc, u32) {
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let cells = json!({"t": "input", "sheet": sheet, "cells": [
        [1, 2, "Bắc"], [1, 3, "Nam"], [1, 4, "Tây"],
        [2, 1, "Q1"], [2, 2, "10"], [2, 3, "20"], [2, 4, "5"],
        [3, 1, "Q2"], [3, 2, "30"], [3, 3, "40"], [3, 4, "15"],
        [4, 1, "Q3"], [4, 2, "50"], [4, 3, "60"], [4, 4, "25"],
    ]});
    doc.apply(&[serde_json::from_value(cells).unwrap()]).unwrap();
    (doc, sheet)
}

fn chart(r: i32, kind: &str, rect: (i32, i32, i32, i32), title: &str, header: bool, labels: bool, stacked: bool) -> Value {
    json!({"anchor": {"r": r, "c": 8}, "dx": 3.0, "dy": 2.0, "w": 480.0, "h": 300.0, "type": kind,
        "rect": {"r1": rect.0, "c1": rect.1, "r2": rect.2, "c2": rect.3}, "title": title, "headerRow": header, "labelCol": labels, "stacked": stacked})
}

fn add(doc: &mut Doc, sheet: u32, kind: &str, list: &[Value]) {
    let ops: Vec<Op> = list
        .iter()
        .enumerate()
        .map(|(i, v)| Op::Extra { sheet, kind: kind.into(), id: format!("{kind}{i}"), value: Some(v.clone()) })
        .collect();
    doc.apply(&ops).unwrap();
}

/// The parts of a package, by name.
fn parts(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        out.insert(file.name().unwrap().into_owned(),String::from_utf8_lossy(&data).into_owned());
    }
    out
}

fn package(list: &BTreeMap<String, String>) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in list {
        out.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(data.as_bytes()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn charts_round_trip() {
    let (mut doc, sheet) = sales();
    let mut by_row = chart(60, "bar", (1, 1, 4, 4), "Theo quý", true, true, false);
    by_row["byRow"] = json!(true);
    let charts = vec![
        chart(1, "column", (1, 1, 4, 4), "Doanh số <&> \"2026\"", true, true, true),
        chart(20, "line", (1, 2, 4, 3), "", true, false, false),
        chart(40, "pie", (2, 1, 4, 2), "Bắc", false, true, false),
        by_row,
        chart(80, "scatter", (1, 2, 4, 4), "", true, false, false),
        chart(100, "area", (2, 1, 4, 3), "", false, true, true),
        chart(120, "doughnut", (1, 1, 4, 2), "", true, true, false),
    ];
    add(&mut doc, sheet, "chart", &charts);
    let image = json!({"anchor": {"r": 3, "c": 6}, "dx": 0.0, "dy": 0.0, "w": 20.0, "h": 10.0, "src": PIXEL});
    add(&mut doc, sheet, "image", std::slice::from_ref(&image));

    let file = xlsx::export(&doc).unwrap();
    let list = parts(&file);
    // One drawing for the sheet, holding the picture and the charts.
    let drawings: Vec<&String> = list.keys().filter(|k| k.starts_with("xl/drawings/drawing")).collect();
    assert_eq!(drawings, ["xl/drawings/drawing1.xml"]);
    let drawing = &list["xl/drawings/drawing1.xml"];
    assert_eq!(drawing.matches("<xdr:pic>").count(), 1);
    assert_eq!(drawing.matches("<xdr:graphicFrame").count(), 7);
    assert_eq!(list["xl/drawings/_rels/drawing1.xml.rels"].matches("/chart\"").count(), 7);
    assert_eq!(list["[Content_Types].xml"].matches("drawingml.chart+xml").count(), 7);
    // References, cached values and the stacking of the column chart.
    let column = list.values().find(|x| x.contains("<c:barDir val=\"col\"/>")).unwrap();
    assert!(column.contains("<c:grouping val=\"stacked\"/>"));
    assert!(column.contains("<c:f>'Sheet1'!$B$1</c:f>"), "{column}");
    assert!(column.contains("<c:f>'Sheet1'!$A$2:$A$4</c:f>"));
    assert!(column.contains("<c:f>'Sheet1'!$D$2:$D$4</c:f>"));
    assert!(column.contains("<c:v>Bắc</c:v>") && column.contains("<c:v>60</c:v>"));
    assert!(column.contains("Doanh số &lt;&amp;&gt; &quot;2026&quot;"));

    let once = xlsx::import(&file, "t").unwrap();
    let back = xlsx::import(&xlsx::export(&once).unwrap(), "t").unwrap();
    let mut want = charts.clone();
    want.sort_by_key(|v| v.to_string());
    assert_eq!(of(&once, once.sheet_ids()[0], "chart"), want);
    assert_eq!(of(&back, back.sheet_ids()[0], "chart"), want);
    assert_eq!(of(&back, back.sheet_ids()[0], "image"), vec![image]);
    if let Ok(path) = std::env::var("PP_XLSX_CHARTS") {
        std::fs::write(path, xlsx::export(&back).unwrap()).unwrap();
    }
}

#[test]
fn charts_that_cannot_be_drawn_are_left_out() {
    let (mut doc, sheet) = sales();
    let charts: Vec<Value> = (0..4).map(|i| chart(1 + 20 * i, "column", (1, 1, 4, 3), &format!("c{i}"), true, true, false)).collect();
    add(&mut doc, sheet, "chart", &charts);
    let comment = json!({"anchor": {"r": 2, "c": 2}, "items": [{"author": "An", "text": "giữ", "ts": 0}]});
    add(&mut doc, sheet, "comment", std::slice::from_ref(&comment));
    let mut list = parts(&xlsx::export(&doc).unwrap());
    let mut edit = |title: &str, from: &str, to: &str| {
        let part = list.iter_mut().find(|(k, v)| k.starts_with("xl/charts/") && v.contains(&format!("<a:t>{title}</a:t>"))).unwrap().1;
        assert!(part.contains(from), "{part}");
        *part = part.replacen(from, to, 1);
    };
    // Data on another sheet.
    edit("c0", "'Sheet1'!$B$2:$B$4", "'Other'!$B$2:$B$4");
    // A type the page has no equivalent for.
    edit("c1", "<c:barChart>", "<c:radarChart>");
    edit("c1", "</c:barChart>", "</c:radarChart>");
    // Series that are not side by side.
    edit("c2", "'Sheet1'!$C$2:$C$4", "'Sheet1'!$D$2:$D$4");
    let back = xlsx::import(&package(&list), "t").unwrap();
    let sheet2 = back.sheet_ids()[0];
    assert_eq!(of(&back, sheet2, "chart"), vec![charts[3].clone()]);
    assert_eq!(of(&back, sheet2, "comment"), vec![comment]);
}

#[test]
fn excel_charts_read_as_the_page_draws_them() {
    // As Excel writes a pie of one row: labels above the values, no names, a
    // two-cell anchor, a 3D pie, and a title from a cell.
    let (mut doc, sheet) = sales();
    add(&mut doc, sheet, "chart", &[chart(10, "pie", (1, 2, 2, 4), "x", false, true, false)]);
    let mut list = parts(&xlsx::export(&doc).unwrap());
    let part = list.iter_mut().find(|(k, _)| k.starts_with("xl/charts/")).unwrap().1;
    // Read down columns, the first column holds the labels: B1, B2.
    assert!(part.contains("<c:f>'Sheet1'!$B$1:$B$2</c:f>"), "{part}");
    let mut excel = part.clone();
    let title = excel.find("<c:title>").unwrap()..excel.find("</c:title>").unwrap() + "</c:title>".len();
    excel.replace_range(title, "<c:title><c:tx><c:strRef><c:f>Sheet1!$A$3</c:f></c:strRef></c:tx></c:title>");
    // One series along row 2, its labels along row 1.
    let series = excel.find("<c:ser>").unwrap()..excel.rfind("</c:ser>").unwrap() + "</c:ser>".len();
    excel.replace_range(
        series,
        "<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:cat><c:strRef><c:f>'Sheet1'!$B$1:$D$1</c:f></c:strRef></c:cat>\
         <c:val><c:numRef><c:f>'Sheet1'!$B$2:$D$2</c:f></c:numRef></c:val></c:ser>",
    );
    *part = excel.replace("<c:pieChart>", "<c:pie3DChart>").replace("</c:pieChart>", "</c:pie3DChart>");
    let drawing = list.get_mut("xl/drawings/drawing1.xml").unwrap();
    let ext = drawing.find("<xdr:ext ").unwrap()..drawing.find("<xdr:graphicFrame").unwrap();
    drawing.replace_range(ext, "<xdr:to><xdr:col>12</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>25</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>");
    *drawing = drawing.replace("oneCellAnchor>", "twoCellAnchor>");
    let back = xlsx::import(&package(&list), "t").unwrap();
    let got = of(&back, back.sheet_ids()[0], "chart");
    assert_eq!(got.len(), 1, "{got:?}");
    let got = &got[0];
    assert_eq!(got["type"], "pie");
    assert_eq!(got["title"], "Q2");
    assert_eq!(got["byRow"], true);
    assert_eq!(got["rect"], json!({"r1": 1, "c1": 2, "r2": 2, "c2": 4}));
    assert_eq!((got["headerRow"].as_bool(), got["labelCol"].as_bool()), (Some(false), Some(true)));
    assert!(got["w"].as_f64().unwrap() > 200.0 && got["h"].as_f64().unwrap() > 200.0, "{got}");
}

#[test]
fn tables_round_trip_and_move_with_their_cells() {
    let op = |v: Value| -> Op { serde_json::from_value(v).unwrap() };
    let mut doc = Doc::new("t").unwrap();
    doc.apply(&[op(json!({"t": "addSheet", "name": "Two"}))]).unwrap();
    let (one, two) = (doc.sheet_ids()[0], doc.sheet_ids()[1]);
    let sales = json!({
        "rect": {"r1": 1, "c1": 1, "r2": 4, "c2": 2}, "name": "Sales", "header": 1, "totals": 1, "totalsShown": true,
        "columns": [{"name": "Item", "label": "Total"}, {"name": "Amount", "fn": "sum"}],
        "style": {"name": "TableStyleMedium2", "firstColumn": false, "lastColumn": false, "rowStripes": true, "columnStripes": false},
        "filter": true,
    });
    // Same name in another case, on another sheet, with no header row.
    let other = json!({
        "rect": {"r1": 2, "c1": 2, "r2": 3, "c2": 3}, "name": "SALES", "header": 0, "totals": 0, "totalsShown": false,
        "columns": [{"name": "X"}, {"name": "Y"}], "style": null, "filter": false,
    });
    // A table may not hold merged cells: this one is left out.
    let merged = json!({"rect": {"r1": 1, "c1": 4, "r2": 3, "c2": 5}, "name": "Merged", "header": 1, "totals": 0, "columns": [], "filter": true});
    let extra = |sheet: u32, id: &str, value: &Value| Op::Extra { sheet, kind: "table".into(), id: id.into(), value: Some(value.clone()) };
    let cells = json!([[1, 1, "Item"], [1, 2, "Amount"], [2, 1, "a"], [2, 2, "1"], [3, 1, "b"], [3, 2, "2"], [4, 1, "Total"], [4, 2, "=SUBTOTAL(109,B2:B3)"]]);
    doc.apply(&[
        op(json!({"t": "input", "sheet": one, "cells": cells})),
        op(json!({"t": "merge", "sheet": one, "rect": {"r1": 2, "c1": 4, "r2": 2, "c2": 5}, "mode": "all"})),
        extra(one, "a", &sales),
        extra(one, "b", &merged),
        extra(two, "c", &other),
        extra(two, "d", &json!({"rect": {"r1": 5, "c1": 1, "r2": 6, "c2": 1}, "name": "1 bảng", "header": 0, "totals": 0, "columns": [{"name": "Z"}]})),
    ])
    .unwrap();

    // Once read back, the library knows the table and a formula can name it.
    let mut once = xlsx::import(&xlsx::export(&doc).unwrap(), "t").unwrap();
    let one = once.sheet_ids()[0];
    once.apply(&[op(json!({"t": "input", "sheet": one, "cells": [[6, 1, "=SUM(Sales[Amount])"]]}))]).unwrap();
    let back = xlsx::import(&xlsx::export(&once).unwrap(), "t").unwrap();
    let (one, two) = (back.sheet_ids()[0], back.sheet_ids()[1]);
    assert_eq!(of(&back, one, "table"), vec![sales.clone()]);
    let mut renamed = other.clone();
    renamed["name"] = json!("SALES_2");
    assert_eq!(of(&back, two, "table")[0], renamed);
    // A name a formula could not use is made into one.
    assert_eq!(of(&back, two, "table")[1]["name"], "_1_bảng");
    // The reference is written as the cells it names.
    assert_eq!(back.model().get_cell_formula(0, 6, 1).unwrap().as_deref(), Some("=SUM($B$2:$B$3)"));
    assert_eq!(back.model().get_formatted_cell_value(0, 6, 1).unwrap(), "3");

    // A row above moves the table; a new header names its column.
    let mut back = back;
    let insert = op(json!({"t": "insertRows", "sheet": one, "at": 1, "n": 1}));
    back.apply(&[insert, op(json!({"t": "input", "sheet": one, "cells": [[2, 2, "Price"]]}))]).unwrap();
    let moved = xlsx::import(&xlsx::export(&back).unwrap(), "t").unwrap();
    let table = &of(&moved, moved.sheet_ids()[0], "table")[0];
    assert_eq!(table["rect"], json!({"r1": 2, "c1": 1, "r2": 5, "c2": 2}));
    assert_eq!(table["columns"], json!([{"name": "Item", "label": "Total"}, {"name": "Price", "fn": "sum"}]));
    if let Ok(path) = std::env::var("PP_XLSX_TABLES") {
        std::fs::write(path, xlsx::export(&back).unwrap()).unwrap();
    }
}

/// A part nested thousands deep must be skipped, not run a server thread out of
/// stack (which aborts the whole process); the rest of the workbook still loads.
#[test]
fn a_deeply_nested_part_is_skipped() {
    let (mut doc, sheet) = sales();
    add(&mut doc, sheet, "chart", &[chart(1, "column", (1, 1, 4, 4), "Doanh số", true, true, false)]);
    add(&mut doc, sheet, "image", &[json!({"anchor": {"r": 3, "c": 6}, "dx": 0.0, "dy": 0.0, "w": 20.0, "h": 10.0, "src": PIXEL})]);
    let mut list = parts(&xlsx::export(&doc).unwrap());
    let deep = format!("<?xml version=\"1.0\"?><a>{}{}</a>", "<b>".repeat(5000), "</b>".repeat(5000));
    let names: Vec<String> = list.keys().filter(|k| k.starts_with("xl/drawings/drawing") || k.starts_with("xl/charts/chart") || k.starts_with("xl/comments") || k.starts_with("xl/tables/")).cloned().collect();
    assert!(!names.is_empty());
    for name in names {
        list.insert(name, deep.clone());
    }
    let bytes = package(&list);
    // On a thread as small as a server worker's.
    let result = std::thread::Builder::new().stack_size(2 * 1024 * 1024).spawn(move || xlsx::import(&bytes, "deep").map(|d| d.sheet_ids().len())).unwrap().join().unwrap();
    assert!(result.is_ok(), "{:?}", result.err());
}

/// A workbook as other writers make it. `edit` changes its parts before it is read.
fn read_after(edit: impl FnOnce(&mut BTreeMap<String, String>)) -> Result<(Doc, u32), String> {
    let (doc, _) = sales();
    let mut list = parts(&xlsx::export(&doc).unwrap());
    edit(&mut list);
    let back = xlsx::import(&package(&list), "t")?;
    let sheet = back.sheet_ids()[0];
    Ok((back, sheet))
}

#[test]
fn cells_and_rows_may_leave_out_their_position() {
    // The spec makes `r` optional: a cell is the one after the last in its row, a row the one after the last.
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let cells = json!({"t": "input", "sheet": sheet, "cells": [[1, 1, "a"], [1, 2, "b"], [1, 3, "7"], [2, 1, "c"], [2, 2, "d"], [2, 3, "=C1*2"]]});
    doc.apply(&[serde_json::from_value(cells).unwrap()]).unwrap();
    let mut list = parts(&xlsx::export(&doc).unwrap());
    let bare = regex_lite_strip_r(&list["xl/worksheets/sheet1.xml"]);
    assert!(!bare.contains("<c r=\"") && !bare.contains("<row r=\""), "{bare}");
    list.insert("xl/worksheets/sheet1.xml".into(), bare);
    let back = xlsx::import(&package(&list), "t").unwrap();
    assert_eq!(back.csv(back.sheet_ids()[0]), doc.csv(sheet));
    assert_eq!(doc.csv(sheet), "a,b,7\nc,d,14\n");
}

/// Drops `r="…"` from `<row>` and `<c>` start tags.
fn regex_lite_strip_r(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let end = rest[i..].find('>').map_or(rest.len(), |e| i + e + 1);
        let mut tag = rest[i..end].to_string();
        if tag.starts_with("<row ") || tag.starts_with("<c ") {
            if let Some(at) = tag.find(" r=\"") {
                let close = at + 4 + tag[at + 4..].find('"').unwrap() + 1;
                tag.replace_range(at..close, "");
            }
        }
        out.push_str(&tag);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[test]
fn a_strict_workbook_is_read() {
    let (doc, sheet) = sales();
    let want = doc.csv(sheet);
    let (back, sheet) = read_after(|list| {
        for part in ["xl/workbook.xml", "xl/worksheets/sheet1.xml"] {
            let x = list[part].replace("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "http://purl.oclc.org/ooxml/officeDocument/relationships");
            list.insert(part.into(), x);
        }
    })
    .unwrap();
    assert_eq!(back.csv(sheet), want);
}

#[test]
fn a_sheet_without_its_relationship_is_an_error_not_a_panic() {
    let err = read_after(|list| {
        let rels = list["xl/_rels/workbook.xml.rels"].clone();
        // Keep every relationship except the one that points at the sheet.
        let kept: Vec<&str> = rels.split("<Relationship ").enumerate().filter(|(i, r)| *i == 0 || !r.contains("worksheets/sheet1.xml")).map(|(_, r)| r).collect();
        list.insert("xl/_rels/workbook.xml.rels".into(), kept.join("<Relationship "));
    });
    let Err(err) = err else { panic!("a sheet that is stored nowhere was read") };
    assert!(err.contains("not where it is stored"), "{err}");
}

#[test]
fn styles_in_alternate_content_and_without_names_are_read() {
    let (doc, sheet) = sales();
    let want = doc.csv(sheet);
    let (back, sheet) = read_after(|list| {
        let mut x = list["xl/styles.xml"].clone();
        // Hancom Office wraps a font in `mc:AlternateContent`, and a `cellStyle` may have no `name`.
        let from = x.find("<font>").or_else(|| x.find("<font ")).unwrap();
        let to = from + x[from..].find("</font>").unwrap() + "</font>".len();
        let plain = x[from..to].to_string();
        let wrapped = format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"hs\">{plain}</mc:Choice><mc:Fallback>{plain}</mc:Fallback></mc:AlternateContent>");
        x.replace_range(from..to, &wrapped);
        if let Some(i) = x.find("<cellStyle ") {
            let j = i + x[i..].find(" name=\"").unwrap();
            let k = j + 7 + x[j + 7..].find('"').unwrap() + 1;
            x.replace_range(j..k, "");
        }
        list.insert("xl/styles.xml".into(), x);
    })
    .unwrap();
    assert_eq!(back.csv(sheet), want);
}
