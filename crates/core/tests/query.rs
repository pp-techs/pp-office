//! Google Sheets' QUERY: a small SQL over a range.

use pp_office_core::{Doc, Op};
use serde_json::json;

/// Sales in A1:C6; what the rows from A10 down show after typing `formula` there.
fn query(formula: &str) -> Vec<String> {
    let data = [
        ["Vùng", "Người", "Doanh số"],
        ["Bắc", "An", "5"],
        ["Nam", "Bình", "10"],
        ["Bắc", "Chi", "7"],
        ["Nam", "Dũng", "2"],
        ["Trung", "Én", ""],
    ];
    let mut cells: Vec<_> = data
        .iter()
        .enumerate()
        .flat_map(|(r, row)| row.iter().enumerate().map(move |(c, v)| json!([r + 1, c + 1, v])))
        .collect();
    cells.push(json!([10, 1, formula]));
    let mut doc = Doc::new("t").unwrap();
    let sheet = doc.sheet_ids()[0];
    let op: Op = serde_json::from_value(json!({"t": "input", "sheet": sheet, "cells": cells})).unwrap();
    doc.apply(&[op]).unwrap();
    doc.csv(sheet).lines().skip(9).map(|l| l.trim_end_matches(',').to_string()).collect()
}

#[test]
fn select_picks_columns_by_their_letter_under_the_header() {
    assert_eq!(query(r#"=QUERY(A1:C3, "select B, A")"#), ["Người,Vùng", "An,Bắc", "Bình,Nam"]);
    assert_eq!(query(r#"=QUERY(A1:C2, "select *")"#), ["Vùng,Người,Doanh số", "Bắc,An,5"]);
    assert_eq!(query(r#"=QUERY(FILTER(A2:C6, C2:C6 > 6), "select Col2", 0)"#), ["Bình", "Chi"]);
}

#[test]
fn where_filters_rows() {
    assert_eq!(query(r#"=QUERY(A1:C6, "select B where C > 4 and not A = 'Nam'")"#), ["Người", "An", "Chi"]);
    assert_eq!(query(r#"=QUERY(A1:C6, "SELECT B WHERE (A = 'Nam' or C is null) AND B != 'Dũng'")"#), ["Người", "Bình", "Én"]);
    assert_eq!(query(r#"=QUERY(A1:C6, "select B where B contains 'ìn' or B starts with 'C' or B ends with 'n'")"#), ["Người", "An", "Bình", "Chi", "Én"]);
}

#[test]
fn order_by_limit_offset_and_label() {
    assert_eq!(
        query(r#"=QUERY(A1:C6, "select B, C where C is not null order by C desc limit 2 offset 1 label C 'Số'")"#),
        ["Người,Số", "Chi,7", "An,5"]
    );
}

#[test]
fn group_by_aggregates_each_group() {
    assert_eq!(
        query(r#"=QUERY(A1:C6, "select A, sum(C), count(B), max(C) group by A order by max(C) desc")"#),
        ["Vùng,sum Doanh số,count Người,max Doanh số", "Nam,12,2,10", "Bắc,12,2,7", "Trung,,1"]
    );
    assert_eq!(query(r#"=QUERY(A1:C6, "select avg(C), min(C) label avg(C) '', min(C) ''")"#), ["6,2"]);
}

#[test]
fn what_is_not_understood_is_an_error() {
    assert_eq!(query(r#"=QUERY(A1:C6, "select Z")"#), ["#VALUE!"]);
    assert_eq!(query(r#"=QUERY(A1:C6, "select A pivot B")"#), ["#VALUE!"]);
    assert_eq!(query(r#"=QUERY(A1:C6, "select A, sum(C)")"#), ["#VALUE!"]);
}

#[test]
fn like_and_matches_compare_against_patterns() {
    // `%` is any run of letters, `_` exactly one.
    assert_eq!(query(r#"=QUERY(A1:C6, "select B where B like 'B%' or B like '_n'")"#), ["Người", "An", "Bình", "Én"]);
    // The pattern has to cover the whole value.
    assert_eq!(query(r#"=QUERY(A1:C6, "select B where B matches 'A.|C'")"#), ["Người", "An"]);
}

#[test]
fn a_date_literal_compares_with_dates() {
    assert_eq!(query(r#"=QUERY(MAKEARRAY(2, 1, LAMBDA(r, c, DATE(2026, r * 2 - 1, 5))), "select count(Col1) where Col1 > date '2026-02-01' label count(Col1) ''")"#), ["1"]);
}

#[test]
fn columns_can_be_calculated_with() {
    assert_eq!(query(r#"=QUERY(A1:C3, "select B, C * 2, (C+1)-C/5 label C * 2 'Gấp đôi', (C+1)-C/5 'Khác'")"#), ["Người,Gấp đôi,Khác", "An,10,5", "Bình,20,9"]);
    assert_eq!(query(r#"=QUERY(A1:C6, "select B where C * 2 > 12 order by C * -1")"#), ["Người", "Bình", "Chi"]);
    assert_eq!(query(r#"=QUERY(A1:C6, "select sum(C) / count(C) label sum(C) / count(C) ''")"#), ["6"]);
}
