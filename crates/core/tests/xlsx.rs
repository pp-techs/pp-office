//! What sits beside the cells survives a trip through `.xlsx`.
#![cfg(feature = "xlsx")]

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
