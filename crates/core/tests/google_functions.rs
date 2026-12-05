//! Functions people bring over from Google Sheets.

use pp_office_core::{Doc, Op};
use serde_json::json;

/// What the first row shows after typing `formula` in A1.
fn shows(formula: &str) -> String {
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let op: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": [[1, 1, formula]]})).unwrap();
    doc.apply(&[op]).unwrap();
    doc.csv(sheet).lines().next().unwrap_or_default().to_string()
}

#[test]
fn rounding_needs_no_digit_count() {
    assert_eq!(shows("=ROUNDUP(1.2)"), "2");
    assert_eq!(shows("=ROUNDDOWN(1.8)"), "1");
    assert_eq!(shows("=ROUND(2.5)"), "3");
}

#[test]
fn split_spills_the_pieces_into_the_row() {
    // Each character of the delimiter cuts, and empty pieces are dropped.
    assert_eq!(shows(r#"=SPLIT("a, b,c", ", ")"#), "a,b,c");
    // The whole delimiter at once, keeping what is empty.
    assert_eq!(shows(r#"=SPLIT("a--b----c", "--", FALSE, FALSE)"#), "a,b,,c");
    // Pieces that read as numbers are numbers.
    assert_eq!(shows(r#"=SUM(SPLIT("1;2;3", ";"))"#), "6");
}

#[test]
fn join_glues_everything_including_arrays() {
    assert_eq!(shows(r#"=JOIN("-", {"a","b"}, "c", 4)"#), "a-b-c-4");
}

#[test]
fn flatten_stacks_every_argument_into_one_column() {
    assert_eq!(shows(r#"=JOIN(",", FLATTEN({1,2;3,4}, 5))"#), "\"1,2,3,4,5\"");
}

#[test]
fn countunique_counts_each_value_once() {
    assert_eq!(shows(r#"=COUNTUNIQUE({1,2,2,"a","a"}, 1, "A")"#), "4");
}

#[test]
fn regexmatch_says_whether_the_pattern_is_found() {
    assert_eq!(shows(r#"=REGEXMATCH("order-42", "\d+$")"#), "TRUE");
    assert_eq!(shows(r#"=REGEXMATCH("order", "\d")"#), "FALSE");
}

#[test]
fn isemail_knows_an_address() {
    assert_eq!(shows(r#"=ISEMAIL("an.nguyen@example.com")"#), "TRUE");
    assert_eq!(shows(r#"=ISEMAIL("an@nowhere")"#), "FALSE");
    assert_eq!(shows(r#"=ISEMAIL("hai người@example.com")"#), "FALSE");
}

#[test]
fn arrayformula_spills_what_it_wraps() {
    assert_eq!(shows("=ARRAYFORMULA({1,2,3}*2)"), "2,4,6");
}
