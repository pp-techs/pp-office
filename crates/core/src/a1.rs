//! Spreadsheet addresses: `B7`, `A1:C10`, `Sheet2!A:A`, `'My sheet'!3:5`.

use crate::ops::{Rect, MAX_COL, MAX_ROW};

pub fn col_name(mut col: i32) -> String {
    let mut out = Vec::new();
    while col > 0 {
        let rem = ((col - 1) % 26) as u8;
        out.push(b'A' + rem);
        col = (col - 1) / 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

pub fn col_number(name: &str) -> Option<i32> {
    if name.is_empty() || name.len() > 3 {
        return None;
    }
    let mut n: i32 = 0;
    for ch in name.chars() {
        let ch = ch.to_ascii_uppercase();
        if !ch.is_ascii_uppercase() {
            return None;
        }
        n = n * 26 + (ch as i32 - 'A' as i32 + 1);
    }
    (n >= 1 && n <= MAX_COL).then_some(n)
}

pub fn cell_name(row: i32, col: i32) -> String {
    format!("{}{}", col_name(col), row)
}

pub fn rect_name(r: &Rect) -> String {
    if r.r1 == r.r2 && r.c1 == r.c2 {
        cell_name(r.r1, r.c1)
    } else if r.full_columns() {
        format!("{}:{}", col_name(r.c1), col_name(r.c2))
    } else if r.full_rows() {
        format!("{}:{}", r.r1, r.r2)
    } else {
        format!("{}:{}", cell_name(r.r1, r.c1), cell_name(r.r2, r.c2))
    }
}

/// One end of a range: a cell (`B7`), a column (`B`) or a row (`7`).
fn parse_end(s: &str) -> Option<(Option<i32>, Option<i32>)> {
    let s = s.replace('$', "");
    let letters: String = s.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let digits = &s[letters.len()..];
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let col = if letters.is_empty() { None } else { Some(col_number(&letters)?) };
    let row = if digits.is_empty() {
        None
    } else {
        let r: i32 = digits.parse().ok()?;
        if !(1..=MAX_ROW).contains(&r) {
            return None;
        }
        Some(r)
    };
    if col.is_none() && row.is_none() {
        return None;
    }
    Some((row, col))
}

/// Parses a range without its sheet.
pub fn parse_rect(s: &str) -> Option<Rect> {
    let s = s.trim();
    let (a, b) = match s.split_once(':') {
        Some((a, b)) => (a, b),
        None => (s, s),
    };
    let (ar, ac) = parse_end(a)?;
    let (br, bc) = parse_end(b)?;
    let (r1, r2) = match (ar, br) {
        (Some(x), Some(y)) => (x.min(y), x.max(y)),
        (None, None) => (1, MAX_ROW),
        _ => return None,
    };
    let (c1, c2) = match (ac, bc) {
        (Some(x), Some(y)) => (x.min(y), x.max(y)),
        (None, None) => (1, MAX_COL),
        _ => return None,
    };
    Some(Rect { r1, c1, r2, c2 })
}

/// Splits `Sheet!A1:B2` into the sheet name, if any, and the range.
pub fn parse_ref(s: &str) -> Option<(Option<String>, Rect)> {
    let s = s.trim();
    match s.rfind('!') {
        Some(i) => {
            let name = s[..i].trim();
            let name = name
                .strip_prefix('\'')
                .and_then(|n| n.strip_suffix('\''))
                .map(|n| n.replace("''", "'"))
                .unwrap_or_else(|| name.to_string());
            Some((Some(name), parse_rect(&s[i + 1..])?))
        }
        None => Some((None, parse_rect(s)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(col_name(1), "A");
        assert_eq!(col_name(26), "Z");
        assert_eq!(col_name(27), "AA");
        assert_eq!(col_name(16384), "XFD");
        assert_eq!(col_number("xfd"), Some(16384));
        assert_eq!(col_number("XFE"), None);
        assert_eq!(parse_rect("b2:A1"), Some(Rect { r1: 1, c1: 1, r2: 2, c2: 2 }));
        assert_eq!(parse_rect("C:D").map(|r| rect_name(&r)), Some("C:D".into()));
        assert_eq!(parse_rect("3:5").map(|r| rect_name(&r)), Some("3:5".into()));
        assert_eq!(parse_rect("A1:B"), None);
        let (sheet, r) = parse_ref("'It''s'!$B$7").unwrap();
        assert_eq!(sheet.as_deref(), Some("It's"));
        assert_eq!(rect_name(&r), "B7");
    }
}
