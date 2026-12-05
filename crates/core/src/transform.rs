//! Carrying an op over an edit it was not written against.
//!
//! Two people edit at once; the server puts their transactions in one order.
//! The later one was written against a workbook that did not yet have the
//! earlier one's rows and columns inserted or removed, so its coordinates are
//! moved to mean the same cells. Only inserting and removing rows and columns
//! moves anything: every other pair of ops simply applies in order.

use crate::ops::*;

/// The effect of a structural op on coordinates of its sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub axis: Axis,
    pub at: i32,
    /// Positive: `n` inserted before `at`. Negative: `-n` removed from `at`.
    pub n: i32,
    /// A move: the `n` from `at` go before what is index `to`.
    pub to: Option<i32>,
}

impl Shift {
    pub fn of(op: &Op) -> Option<Shift> {
        match op {
            Op::InsertRows { at, n, .. } => Some(Shift { axis: Axis::Rows, at: *at, n: *n, to: None }),
            Op::DeleteRows { at, n, .. } => Some(Shift { axis: Axis::Rows, at: *at, n: -*n, to: None }),
            Op::InsertCols { at, n, .. } => Some(Shift { axis: Axis::Cols, at: *at, n: *n, to: None }),
            Op::DeleteCols { at, n, .. } => Some(Shift { axis: Axis::Cols, at: *at, n: -*n, to: None }),
            Op::MoveRows { at, n, to, .. } => Some(Shift { axis: Axis::Rows, at: *at, n: *n, to: Some(*to) }),
            Op::MoveCols { at, n, to, .. } => Some(Shift { axis: Axis::Cols, at: *at, n: *n, to: Some(*to) }),
            _ => None,
        }
    }

    fn max(&self) -> i32 {
        if self.axis == Axis::Rows { MAX_ROW } else { MAX_COL }
    }

    /// Where index `i` ends up; `None` if it was removed or pushed off the sheet.
    pub fn index(&self, i: i32) -> Option<i32> {
        if let Some(to) = self.to {
            let (at, n) = (self.at, self.n);
            return Some(if (at..at + n).contains(&i) {
                i - at + if to > at { to - n } else { to }
            } else if (at + n..to).contains(&i) {
                i - n
            } else if (to..at).contains(&i) {
                i + n
            } else {
                i
            });
        }
        if self.n > 0 {
            let j = if i >= self.at { i + self.n } else { i };
            (j <= self.max()).then_some(j)
        } else {
            let end = self.at - self.n; // first index after the removed band
            if i < self.at {
                Some(i)
            } else if i < end {
                None
            } else {
                Some(i + self.n)
            }
        }
    }

    /// Where the span `a..=b` ends up: it grows around an insertion inside it
    /// and shrinks around a removal. `None` if nothing of it is left.
    pub fn span(&self, a: i32, b: i32) -> Option<(i32, i32)> {
        if self.to.is_some() {
            let (x, y) = (self.index(a)?, self.index(b)?);
            return Some((x.min(y), x.max(y)));
        }
        if self.n > 0 {
            let na = if a >= self.at { a + self.n } else { a };
            let nb = if b >= self.at { b + self.n } else { b };
            let nb = nb.min(self.max());
            (na <= nb).then_some((na, nb))
        } else {
            let end = self.at - self.n;
            let na = if a < self.at { a } else if a < end { self.at } else { a + self.n };
            let nb = if b < self.at { b } else if b < end { self.at - 1 } else { b + self.n };
            (na <= nb).then_some((na, nb))
        }
    }

    /// The pieces of `a..=b` a move leaves unbroken, as they were before it.
    fn pieces(&self, a: i32, b: i32) -> Vec<(i32, i32)> {
        let mut edges = vec![a, b + 1];
        edges.extend([self.at, self.at + self.n, self.to.unwrap_or(self.at)].into_iter().filter(|&e| a < e && e <= b));
        edges.sort_unstable();
        edges.dedup();
        edges.windows(2).map(|w| (w[0], w[1] - 1)).collect()
    }

    pub fn cell(&self, r: i32, c: i32) -> Option<(i32, i32)> {
        match self.axis {
            Axis::Rows => Some((self.index(r)?, c)),
            Axis::Cols => Some((r, self.index(c)?)),
        }
    }

    pub fn rect(&self, rect: &Rect) -> Option<Rect> {
        match self.axis {
            Axis::Rows => {
                // A whole column stays a whole column.
                if rect.full_columns() {
                    return Some(*rect);
                }
                let (r1, r2) = self.span(rect.r1, rect.r2)?;
                Some(Rect { r1, r2, ..*rect })
            }
            Axis::Cols => {
                if rect.full_rows() {
                    return Some(*rect);
                }
                let (c1, c2) = self.span(rect.c1, rect.c2)?;
                Some(Rect { c1, c2, ..*rect })
            }
        }
    }
}

/// `op` rewritten to apply after `against`, which it was not written against.
/// `against_first` says who wins a tie between two insertions at the same
/// place: when true, `against` keeps the place and `op` goes after it.
///
/// Returns no ops when nothing of `op` is left to do.
pub fn transform(op: &Op, against: &Op, against_first: bool) -> Vec<Op> {
    let Some(shift) = Shift::of(against) else { return vec![op.clone()] };
    if let Op::Formulas { cells } = op {
        let on = against.sheet();
        let cells: Vec<_> = cells
            .iter()
            .filter_map(|(s, r, c, f)| {
                if Some(*s) != on {
                    return Some((*s, *r, *c, f.clone()));
                }
                shift.cell(*r, *c).map(|(r, c)| (*s, r, c, f.clone()))
            })
            .collect();
        return if cells.is_empty() { vec![] } else { vec![Op::Formulas { cells }] };
    }
    if op.sheet() != against.sheet() {
        return vec![op.clone()];
    }
    let rows = shift.axis == Axis::Rows;
    let rect = |r: &Rect| shift.rect(r);
    // A structural op of the same axis against another one.
    let insert_at = |at: i32| -> i32 {
        if shift.to.is_some() {
            return shift.index(at).unwrap_or(at);
        }
        if shift.n > 0 {
            if at > shift.at || (at == shift.at && against_first) { at + shift.n } else { at }
        } else {
            let end = shift.at - shift.n;
            if at <= shift.at { at } else if at < end { shift.at } else { at + shift.n }
        }
    };
    let span = |from: i32, to: i32| shift.span(from, to);
    // A move over an edit of its own axis: where its block and its target are
    // now. It is dropped when the block is no longer in one piece.
    let moved = |at: i32, n: i32, to: i32| -> Option<(i32, i32, i32)> {
        let last = at + n - 1;
        if shift.to.is_some() && shift.pieces(at, last).len() > 1 {
            return None;
        }
        let (a, b) = shift.span(at, last)?;
        let to = insert_at(to);
        (to <= a || to > b).then_some((a, b - a + 1, to))
    };
    match op {
        Op::Input { sheet, cells } => {
            let cells: Vec<_> = cells
                .iter()
                .filter_map(|(r, c, t)| shift.cell(*r, *c).map(|(r, c)| (r, c, t.clone())))
                .collect();
            if cells.is_empty() { vec![] } else { vec![Op::Input { sheet: *sheet, cells }] }
        }
        Op::Cells { sheet, cells } => {
            let cells: Vec<_> = cells
                .iter()
                .filter_map(|w| shift.cell(w.r, w.c).map(|(r, c)| CellWrite { r, c, ..w.clone() }))
                .collect();
            if cells.is_empty() { vec![] } else { vec![Op::Cells { sheet: *sheet, cells }] }
        }
        Op::Restore { sheet, rects, cells, merges, col_styles, row_styles } => {
            let rects: Vec<Rect> = rects.iter().filter_map(rect).collect();
            let cells: Vec<_> = cells
                .iter()
                .filter_map(|w| shift.cell(w.r, w.c).map(|(r, c)| CellWrite { r, c, ..w.clone() }))
                .collect();
            let merges = merges.as_ref().map(|m| m.iter().filter_map(rect).collect());
            let map = |v: &Vec<(i32, Option<ironcalc_base::types::Style>)>, same_axis: bool| -> Vec<_> {
                if !same_axis {
                    return v.clone();
                }
                v.iter().filter_map(|(i, s)| shift.index(*i).map(|i| (i, s.clone()))).collect()
            };
            if rects.is_empty() && cells.is_empty() {
                return vec![];
            }
            vec![Op::Restore {
                sheet: *sheet,
                rects,
                cells,
                merges,
                col_styles: map(col_styles, !rows),
                row_styles: map(row_styles, rows),
            }]
        }
        Op::Clear { sheet, rect: r, what } => rect(r).map(|rect| Op::Clear { sheet: *sheet, rect, what: *what }).into_iter().collect(),
        Op::Style { sheet, rect: r, path, value } => rect(r)
            .map(|rect| Op::Style { sheet: *sheet, rect, path: path.clone(), value: value.clone() })
            .into_iter()
            .collect(),
        Op::Border { sheet, rect: r, kind, style, color } => rect(r)
            .map(|rect| Op::Border { sheet: *sheet, rect, kind: kind.clone(), style: style.clone(), color: color.clone() })
            .into_iter()
            .collect(),
        Op::Merge { sheet, rect: r, mode } => rect(r).map(|rect| Op::Merge { sheet: *sheet, rect, mode: *mode }).into_iter().collect(),
        Op::Unmerge { sheet, rect: r } => rect(r).map(|rect| Op::Unmerge { sheet: *sheet, rect }).into_iter().collect(),
        Op::Sort { sheet, rect: r, keys } => {
            let Some(rect) = rect(r) else { return vec![] };
            let keys: Vec<SortKey> = if rows {
                keys.clone()
            } else {
                keys.iter().filter_map(|k| shift.index(k.col).map(|col| SortKey { col, desc: k.desc })).collect()
            };
            if keys.is_empty() { vec![] } else { vec![Op::Sort { sheet: *sheet, rect, keys }] }
        }
        Op::Autofill { sheet, rect: r, to, axis } => {
            let Some(rect) = rect(r) else { return vec![] };
            let to = if (*axis == Axis::Rows) == rows {
                match shift.index(*to) {
                    Some(t) => t,
                    None => return vec![],
                }
            } else {
                *to
            };
            vec![Op::Autofill { sheet: *sheet, rect, to, axis: *axis }]
        }
        Op::Paste { sheet, rect: r, src_sheet, src_rect, data, cut } => {
            // The copied cells are in `data`; only where they land moves.
            let (r1, c1) = match shift.cell(r.r1, r.c1) {
                Some(p) => p,
                None => return vec![],
            };
            let rect = Rect { r1, c1, r2: r1 + r.height() - 1, c2: c1 + r.width() - 1 };
            if !rect.is_valid() {
                return vec![];
            }
            vec![Op::Paste { sheet: *sheet, rect, src_sheet: *src_sheet, src_rect: *src_rect, data: data.clone(), cut: *cut }]
        }
        Op::Link { sheet, row, col, link, label } => shift
            .cell(*row, *col)
            .map(|(row, col)| Op::Link { sheet: *sheet, row, col, link: link.clone(), label: label.clone() })
            .into_iter()
            .collect(),
        Op::InsertRows { sheet, at, n } if rows => vec![Op::InsertRows { sheet: *sheet, at: insert_at(*at), n: *n }],
        Op::InsertCols { sheet, at, n } if !rows => vec![Op::InsertCols { sheet: *sheet, at: insert_at(*at), n: *n }],
        Op::MoveRows { sheet, at, n, to } if rows => moved(*at, *n, *to)
            .map(|(at, n, to)| Op::MoveRows { sheet: *sheet, at, n, to })
            .into_iter()
            .collect(),
        Op::MoveCols { sheet, at, n, to } if !rows => moved(*at, *n, *to)
            .map(|(at, n, to)| Op::MoveCols { sheet: *sheet, at, n, to })
            .into_iter()
            .collect(),
        Op::DeleteRows { sheet, at, n } if rows => delete_spans(&shift, *at, *n)
            .into_iter()
            .map(|(at, n)| Op::DeleteRows { sheet: *sheet, at, n })
            .collect(),
        Op::DeleteCols { sheet, at, n } if !rows => delete_spans(&shift, *at, *n)
            .into_iter()
            .map(|(at, n)| Op::DeleteCols { sheet: *sheet, at, n })
            .collect(),
        Op::RowHeight { sheet, from, to, height } if rows => span(*from, *to)
            .map(|(from, to)| Op::RowHeight { sheet: *sheet, from, to, height: *height })
            .into_iter()
            .collect(),
        Op::HideRows { sheet, from, to, hidden } if rows => span(*from, *to)
            .map(|(from, to)| Op::HideRows { sheet: *sheet, from, to, hidden: *hidden })
            .into_iter()
            .collect(),
        Op::ColWidth { sheet, from, to, width } if !rows => span(*from, *to)
            .map(|(from, to)| Op::ColWidth { sheet: *sheet, from, to, width: *width })
            .into_iter()
            .collect(),
        Op::HideCols { sheet, from, to, hidden } if !rows => span(*from, *to)
            .map(|(from, to)| Op::HideCols { sheet: *sheet, from, to, hidden: *hidden })
            .into_iter()
            .collect(),
        Op::Extra { sheet, kind, id, value } => {
            // The value's own rect and anchor were written against the old
            // rows and columns too.
            let mut value = value.clone();
            if let Some(obj) = value.as_mut().and_then(|v| v.as_object_mut()) {
                if let Some(r) = obj.get("rect").and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok()) {
                    match shift.rect(&r) {
                        Some(r) => {
                            obj.insert("rect".into(), serde_json::json!(r));
                        }
                        None => return vec![],
                    }
                }
                if let Some((r, c)) = obj
                    .get("anchor")
                    .and_then(|a| Some((a.get("r")?.as_i64()? as i32, a.get("c")?.as_i64()? as i32)))
                {
                    match shift.cell(r, c) {
                        Some((r, c)) => {
                            obj.insert("anchor".into(), serde_json::json!({"r": r, "c": c}));
                        }
                        None => return vec![],
                    }
                }
            }
            vec![Op::Extra { sheet: *sheet, kind: kind.clone(), id: id.clone(), value }]
        }
        _ => vec![op.clone()],
    }
}

/// A removal of `n` from `at`, after `shift`: what is left of it to remove.
/// An insertion inside the band splits it, so the new rows are not removed.
fn delete_spans(shift: &Shift, at: i32, n: i32) -> Vec<(i32, i32)> {
    let end = at + n - 1;
    if shift.to.is_some() {
        // Where each unbroken piece went, the lowest on the sheet last so that
        // removing one leaves the others' places alone.
        let mut spans: Vec<(i32, i32)> =
            shift.pieces(at, end).into_iter().filter_map(|(a, b)| Some((shift.index(a)?, b - a + 1))).collect();
        spans.sort_unstable_by(|x, y| y.cmp(x));
        return spans;
    }
    if shift.n > 0 {
        if shift.at <= at {
            vec![(at + shift.n, n)]
        } else if shift.at > end {
            vec![(at, n)]
        } else {
            // Removing the lower part first keeps the upper part's index valid.
            let upper = shift.at - at;
            vec![(shift.at + shift.n, n - upper), (at, upper)]
        }
    } else {
        match shift.span(at, end) {
            Some((a, b)) => vec![(a, b - a + 1)],
            None => vec![],
        }
    }
}

/// Two concurrent transactions carried over each other: `a` to apply after
/// `b`, and `b` to apply after `a`. `b_first` says which one the server put
/// first (it wins ties).
pub fn xform(a: &[Op], b: &[Op], b_first: bool) -> (Vec<Op>, Vec<Op>) {
    if a.is_empty() || b.is_empty() {
        return (a.to_vec(), b.to_vec());
    }
    if a.len() == 1 && b.len() == 1 {
        return (transform(&a[0], &b[0], b_first), transform(&b[0], &a[0], !b_first));
    }
    if a.len() > 1 {
        let (a1, b1) = xform(&a[..1], b, b_first);
        let (a2, b2) = xform(&a[1..], &b1, b_first);
        return ([a1, a2].concat(), b2);
    }
    let (a1, b1) = xform(a, &b[..1], b_first);
    let (a2, b2) = xform(&a1, &b[1..], b_first);
    (a2, [b1, b2].concat())
}

/// A transaction rewritten to apply after `against`, which the server put first.
pub fn transform_tx(tx: &[Op], against: &[Op]) -> Vec<Op> {
    xform(tx, against, true).0
}
