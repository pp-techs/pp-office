#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;

#[test]
fn test_vlookup_range_sorted() {
    let mut model = new_empty_model();
    // First column is the (sorted) search column, second column holds the results.
    model._set("A1", "10");
    model._set("A2", "20");
    model._set("A3", "30");
    model._set("B1", "a");
    model._set("B2", "b");
    model._set("B3", "c");
    model._set("D1", "=VLOOKUP(20,A1:B3,2)");
    model.evaluate();
    assert_eq!(model._get_text("D1"), "b");
}

#[test]
fn test_vlookup_range_exact() {
    let mut model = new_empty_model();
    model._set("A1", "banana");
    model._set("A2", "apple");
    model._set("A3", "cherry");
    model._set("B1", "1");
    model._set("B2", "2");
    model._set("B3", "3");
    model._set("D1", r#"=VLOOKUP("apple",A1:B3,2,FALSE)"#);
    model.evaluate();
    assert_eq!(model._get_text("D1"), "2");
}

#[test]
fn test_vlookup_array_sorted() {
    let mut model = new_empty_model();
    model._set("A1", "=VLOOKUP(20,{10,\"a\";20,\"b\";30,\"c\"},2)");
    model.evaluate();
    assert_eq!(model._get_text("A1"), "b");
}

#[test]
fn test_vlookup_array_exact() {
    let mut model = new_empty_model();
    model._set(
        "A1",
        r#"=VLOOKUP("banana",{"apple",1;"banana",2;"cherry",3},2,FALSE)"#,
    );
    model.evaluate();
    assert_eq!(model._get_text("A1"), "2");
}

#[test]
fn test_vlookup_array_wildcard() {
    let mut model = new_empty_model();
    model._set(
        "A1",
        r#"=VLOOKUP("ban*",{"apple",1;"banana",2;"cherry",3},2,FALSE)"#,
    );
    model.evaluate();
    assert_eq!(model._get_text("A1"), "2");
}

#[test]
fn test_vlookup_array_not_found() {
    let mut model = new_empty_model();
    model._set("A1", "=VLOOKUP(99,{10,\"a\";20,\"b\";30,\"c\"},2,FALSE)");
    model.evaluate();
    assert_eq!(model._get_text("A1"), "#N/A");
}

#[test]
fn test_vlookup_array_column_index_out_of_range() {
    let mut model = new_empty_model();
    model._set("A1", "=VLOOKUP(20,{10,\"a\";20,\"b\";30,\"c\"},3)");
    model.evaluate();
    assert_eq!(model._get_text("A1"), "#REF!");
}

#[test]
fn test_vlookup_array_sorted_largest_smaller() {
    let mut model = new_empty_model();
    // 25 is not present, sorted search returns the largest value <= 25, i.e. 20.
    model._set("A1", "=VLOOKUP(25,{10,\"a\";20,\"b\";30,\"c\"},2)");
    model.evaluate();
    assert_eq!(model._get_text("A1"), "b");
}

// pp-office: a whole-column table is read as far as the sheet goes, not to the
// millionth row, and finds what it did before.
#[test]
fn test_vlookup_whole_columns() {
    let mut model = new_empty_model();
    for (row, (key, value)) in [("10", "a"), ("20", "b"), ("30", "c")].iter().enumerate() {
        model._set(&format!("A{}", row + 1), key);
        model._set(&format!("B{}", row + 1), value);
    }
    model._set("D1", "=VLOOKUP(20,A:B,2,FALSE)");
    model._set("D2", "=VLOOKUP(25,A:B,2)"); // sorted: the largest not above
    model._set("D3", "=VLOOKUP(99,A:B,2)"); // past the end: the last
    model._set("D4", "=VLOOKUP(5,A:B,2)"); // before the first
    model._set("D5", "=VLOOKUP(21,A:B,2,FALSE)");
    model._set("D6", "=VLOOKUP(20,A:A,1,FALSE)");
    model._set("D7", "=VLOOKUP(20,A:A,2,FALSE)");
    model.evaluate();
    assert_eq!(model._get_text("D1"), "b");
    assert_eq!(model._get_text("D2"), "b");
    assert_eq!(model._get_text("D3"), "c");
    assert_eq!(model._get_text("D4"), "#N/A");
    assert_eq!(model._get_text("D5"), "#N/A");
    assert_eq!(model._get_text("D6"), "20");
    assert_eq!(model._get_text("D7"), "#REF!");
}

#[test]
fn test_hlookup_whole_rows() {
    let mut model = new_empty_model();
    model._set("A1", "x");
    model._set("B1", "y");
    model._set("A2", "1");
    model._set("B2", "2");
    model._set("D4", r#"=HLOOKUP("y",1:2,2,FALSE)"#);
    model._set("D5", r#"=HLOOKUP("z",1:2,2,FALSE)"#);
    model.evaluate();
    assert_eq!(model._get_text("D4"), "2");
    assert_eq!(model._get_text("D5"), "#N/A");
}

#[test]
fn test_many_whole_column_lookups_are_quick() {
    let mut model = new_empty_model();
    for row in 1..=300 {
        model._set(&format!("A{row}"), &row.to_string());
        model._set(&format!("B{row}"), &(row * 2).to_string());
        model._set(&format!("D{row}"), &format!("=VLOOKUP(A{row},$A:$B,2,0)"));
    }
    let started = std::time::Instant::now();
    model.evaluate();
    assert_eq!(model._get_text("D300"), "600");
    // Reading a million rows for each of the 300 took over 10 s.
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}
