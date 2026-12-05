//! Reading `.csv` and `.tsv` files.

use crate::{Doc, Op};

/// The separator the first line uses most, outside quotes.
fn delimiter(text: &str) -> char {
    let mut counts = [(';', 0usize), (',', 0), ('\t', 0)];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted => break,
            _ if !quoted => counts.iter_mut().filter(|(d, _)| *d == c).for_each(|(_, n)| *n += 1),
            _ => {}
        }
    }
    if counts.iter().all(|(_, n)| *n == 0) {
        return ',';
    }
    // On a tie the later wins: a tab is the least likely to be part of a value.
    counts.iter().max_by_key(|(_, n)| *n).map_or(',', |(d, _)| *d)
}

fn rows(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let (mut row, mut field, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.next_if_eq(&'"').is_some() => field.push('"'),
                '"' => quoted = false,
                '\r' if chars.peek() == Some(&'\n') => {}
                _ => field.push(c),
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == delimiter {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if !(c == '\r' && chars.peek() == Some(&'\n')) {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

impl Doc {
    /// A workbook with one sheet holding the file, each field read as typed.
    pub fn from_csv(name: &str, bytes: &[u8]) -> Result<Doc, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text".to_string())?;
        if text.contains('\0') {
            return Err("the file is not text".to_string());
        }
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut cells = Vec::new();
        for (r, row) in rows(text, delimiter(text)).into_iter().enumerate() {
            for (c, field) in row.into_iter().enumerate() {
                if !field.is_empty() {
                    cells.push((r as i32 + 1, c as i32 + 1, field));
                }
            }
        }
        let mut doc = Doc::new(name)?;
        let sheet = doc.sheet_ids()[0];
        if !cells.is_empty() {
            doc.apply(&[Op::Input { sheet, cells }]).map_err(|e| e.to_string())?;
        }
        Ok(doc)
    }
}
