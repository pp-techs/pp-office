//! Rows and columns move, and everything that pointed at them follows.

use pp_office_core::{Doc, Op};
use serde_json::{json, Value};

fn apply(doc: &mut Doc, op: Value) {
    let op: Op = serde_json::from_value(op).unwrap();
    doc.apply(&[op]).unwrap();
}

fn filled() -> (Doc, u32) {
    let mut doc = Doc::new("t").unwrap();
    let s = doc.sheet_ids()[0];
    apply(&mut doc, json!({"t": "input", "sheet": s, "cells": [[1, 1, "a"], [2, 1, "b"], [3, 1, "c"], [4, 1, "d"], [1, 2, "=A2"]]}));
    (doc, s)
}

#[test]
fn rows_move_down_and_up() {
    let (mut doc, s) = filled();
    // Rows 1..2 go before row 4.
    apply(&mut doc, json!({"t": "moveRows", "sheet": s, "at": 1, "n": 2, "to": 4}));
    assert_eq!(doc.csv(s), "c,\na,b\nb,\nd,\n");
    apply(&mut doc, json!({"t": "moveRows", "sheet": s, "at": 2, "n": 2, "to": 1}));
    assert_eq!(doc.csv(s), "a,b\nb,\nc,\nd,\n");
}

#[test]
fn columns_move_with_their_widths_and_what_is_anchored_in_them() {
    let (mut doc, s) = filled();
    apply(&mut doc, json!({"t": "colWidth", "sheet": s, "from": 1, "to": 1, "width": 200}));
    apply(&mut doc, json!({"t": "extra", "sheet": s, "kind": "comment", "id": "c", "value": {"anchor": {"r": 3, "c": 1}, "items": []}}));
    apply(&mut doc, json!({"t": "moveCols", "sheet": s, "at": 1, "n": 1, "to": 3}));
    assert_eq!(doc.csv(s), "b,a\n,b\n,c\n,d\n");
    assert_eq!(doc.extras.items.values().next().unwrap().value["anchor"], json!({"r": 3, "c": 2}));
    let dump = serde_json::to_string(&doc.dump()).unwrap();
    assert!(dump.contains("200"), "{dump}");
}

#[test]
fn a_move_can_be_taken_back() {
    let (mut doc, s) = filled();
    let before = doc.dump();
    let op: Op = serde_json::from_value(json!({"t": "moveRows", "sheet": s, "at": 3, "n": 2, "to": 1})).unwrap();
    let (_, inverse) = doc.apply_with_inverse(&[op]).unwrap();
    assert_ne!(doc.dump(), before);
    doc.apply(&inverse.unwrap()).unwrap();
    assert_eq!(doc.dump(), before);
}

#[test]
fn moving_into_itself_is_refused() {
    let (mut doc, s) = filled();
    let op: Op = serde_json::from_value(json!({"t": "moveRows", "sheet": s, "at": 1, "n": 3, "to": 2})).unwrap();
    assert!(doc.apply(&[op]).is_err());
}
