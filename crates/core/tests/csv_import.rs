//! A `.csv` or `.tsv` becomes a workbook.

use pp_office_core::Doc;

fn back(text: &[u8]) -> String {
    let doc = Doc::from_csv("t", text).unwrap();
    doc.csv(doc.sheet_ids()[0])
}

#[test]
fn quoted_fields_keep_their_commas_quotes_and_line_breaks() {
    let file = "Tên,Ghi chú\r\n\"Bùi, An\",\"nói \"\"chào\"\"\r\nrồi đi\"\r\n";
    assert_eq!(back(file.as_bytes()), "Tên,Ghi chú\n\"Bùi, An\",\"nói \"\"chào\"\"\nrồi đi\"\n");
}

#[test]
fn fields_are_read_as_if_typed() {
    // The byte order mark Excel writes is not part of the first cell.
    assert_eq!(back("\u{feff}2,3,=A1+B1".as_bytes()), "2,3,5\n");
}

#[test]
fn semicolons_and_tabs_are_recognised_from_the_first_line() {
    assert_eq!(back(b"a;b;c\n1,5;2;3"), "a,b,c\n\"1,5\",2,3\n");
    assert_eq!(back(b"a\tb, c\n1\t2"), "a,\"b, c\"\n1,2\n");
}

#[test]
fn a_file_that_is_not_text_is_refused() {
    assert!(Doc::from_csv("t", &[0xff, 0xfe, 0x00, 0x41]).is_err());
}
