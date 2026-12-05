//! The edit vocabulary of a workbook.
//!
//! An [`Op`] is one edit, a transaction is a `Vec<Op>` applied atomically.
//! Everything that changes a workbook — a person typing, an agent calling the
//! API, an undo — is a transaction of these ops, ordered by the server.
//!
//! Coordinates are 1-based, as in a spreadsheet. Sheets are named by their
//! stable id, never by position, so reordering sheets cannot redirect an op.

use ironcalc_base::cf_types::CfRuleInput;
use ironcalc_base::types::{Link, Style};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type SheetId = u32;

pub const MAX_ROW: i32 = 1_048_576;
pub const MAX_COL: i32 = 16_384;

/// An inclusive rectangle of cells.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub r1: i32,
    pub c1: i32,
    pub r2: i32,
    pub c2: i32,
}

impl Rect {
    pub fn new(r1: i32, c1: i32, r2: i32, c2: i32) -> Rect {
        Rect {
            r1: r1.min(r2),
            c1: c1.min(c2),
            r2: r1.max(r2),
            c2: c1.max(c2),
        }
    }
    pub fn cell(r: i32, c: i32) -> Rect {
        Rect { r1: r, c1: c, r2: r, c2: c }
    }
    pub fn height(&self) -> i32 {
        self.r2 - self.r1 + 1
    }
    pub fn width(&self) -> i32 {
        self.c2 - self.c1 + 1
    }
    pub fn contains(&self, r: i32, c: i32) -> bool {
        r >= self.r1 && r <= self.r2 && c >= self.c1 && c <= self.c2
    }
    pub fn is_valid(&self) -> bool {
        self.r1 >= 1 && self.c1 >= 1 && self.r2 <= MAX_ROW && self.c2 <= MAX_COL && self.r1 <= self.r2 && self.c1 <= self.c2
    }
    pub fn full_columns(&self) -> bool {
        self.r1 == 1 && self.r2 == MAX_ROW
    }
    pub fn full_rows(&self) -> bool {
        self.c1 == 1 && self.c2 == MAX_COL
    }
}

/// One cell written exactly, with no parsing of what a person might have meant.
///
/// `f` is a formula (with its `=`), `v` a value (`null` empties the cell, a
/// JSON string is text even when it looks like a number), `e` an error literal.
/// `s`, when present, replaces the cell's whole style.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct CellWrite {
    pub r: i32,
    pub c: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s: Option<Style>,
    /// The hyperlink attached to the cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub l: Option<Link>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ClearWhat {
    Contents,
    Formats,
    All,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MergeMode {
    All,
    Center,
    Across,
    Down,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Axis {
    Rows,
    Cols,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SortKey {
    /// Column (absolute, 1-based) to sort by.
    pub col: i32,
    #[serde(default)]
    pub desc: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Op {
    // ---- cell contents ----
    /// What a person typed: the engine decides whether it is a number, a date,
    /// a formula or text.
    Input { sheet: SheetId, cells: Vec<(i32, i32, String)> },
    /// Exact writes, the form agents and undo use.
    Cells { sheet: SheetId, cells: Vec<CellWrite> },
    Clear { sheet: SheetId, rect: Rect, what: ClearWhat },
    /// Puts regions back exactly: every cell of `rects` is emptied, then
    /// `cells` are written. Produced as the inverse of other ops.
    Restore {
        sheet: SheetId,
        rects: Vec<Rect>,
        cells: Vec<CellWrite>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        merges: Option<Vec<Rect>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        col_styles: Vec<(i32, Option<Style>)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        row_styles: Vec<(i32, Option<Style>)>,
    },
    /// Sets formulas where they differ: `(sheet, row, col, formula)`. Puts
    /// back what formulas said before rows, columns or a sheet were removed.
    Formulas { cells: Vec<(SheetId, i32, i32, String)> },
    // ---- formatting ----
    /// One style attribute over a range: `font.b`, `font.i`, `font.u`,
    /// `font.strike`, `font.color`, `font.size`, `font.name`, `fill.color`,
    /// `num_fmt`, `alignment.horizontal`, `alignment.vertical`,
    /// `alignment.wrap_text`.
    Style { sheet: SheetId, rect: Rect, path: String, value: String },
    /// `kind`: All, Inner, Outer, Top, Right, Bottom, Left, CenterH, CenterV, None.
    Border {
        sheet: SheetId,
        rect: Rect,
        kind: String,
        #[serde(default = "default_border_style")]
        style: String,
        #[serde(default = "default_border_color")]
        color: String,
    },
    // ---- structure ----
    InsertRows { sheet: SheetId, at: i32, n: i32 },
    /// The `n` rows from `at` go before what is now row `to`.
    MoveRows { sheet: SheetId, at: i32, n: i32, to: i32 },
    MoveCols { sheet: SheetId, at: i32, n: i32, to: i32 },
    DeleteRows { sheet: SheetId, at: i32, n: i32 },
    InsertCols { sheet: SheetId, at: i32, n: i32 },
    DeleteCols { sheet: SheetId, at: i32, n: i32 },
    RowHeight { sheet: SheetId, from: i32, to: i32, height: f64 },
    ColWidth { sheet: SheetId, from: i32, to: i32, width: f64 },
    HideRows { sheet: SheetId, from: i32, to: i32, hidden: bool },
    HideCols { sheet: SheetId, from: i32, to: i32, hidden: bool },
    Freeze {
        sheet: SheetId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cols: Option<i32>,
    },
    Merge { sheet: SheetId, rect: Rect, mode: MergeMode },
    Unmerge { sheet: SheetId, rect: Rect },
    // ---- sheets ----
    AddSheet {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    DeleteSheet { sheet: SheetId },
    RenameSheet { sheet: SheetId, name: String },
    /// Moves the sheet to position `to` (0-based) among all sheets.
    MoveSheet { sheet: SheetId, to: u32 },
    DupSheet { sheet: SheetId },
    SheetColor { sheet: SheetId, color: Option<String> },
    HideSheet { sheet: SheetId, hidden: bool },
    Gridlines { sheet: SheetId, show: bool },
    // ---- names, conditional formats, links ----
    NameSet {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<SheetId>,
        /// `None` deletes the name.
        formula: Option<String>,
    },
    CfAdd { sheet: SheetId, range: String, rule: CfRuleInput },
    CfUpdate { sheet: SheetId, index: u32, range: String, rule: CfRuleInput },
    CfDelete { sheet: SheetId, index: u32 },
    Link {
        sheet: SheetId,
        row: i32,
        col: i32,
        link: Option<Link>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    // ---- bulk edits ----
    /// Extends `rect` down to row `to` (axis rows) or right to column `to`.
    Autofill { sheet: SheetId, rect: Rect, to: i32, axis: Axis },
    /// A copy made in this workbook pasted at `row`/`col` of `sheet`.
    Paste {
        sheet: SheetId,
        rect: Rect,
        src_sheet: SheetId,
        src_rect: Rect,
        data: Value,
        #[serde(default)]
        cut: bool,
    },
    Sort {
        sheet: SheetId,
        rect: Rect,
        keys: Vec<SortKey>,
    },
    // ---- things the engine does not model ----
    /// A keyed object attached to a sheet (0 = the workbook): a filter, a data
    /// validation, a note, a chart, an image. `value: None` removes it. A
    /// `rect` (`{r1,c1,r2,c2}`) or `anchor` (`{r,c}`) at the top of the value
    /// follows the cells when rows and columns are inserted or removed.
    Extra {
        sheet: SheetId,
        kind: String,
        id: String,
        value: Option<Value>,
    },
    WorkbookName { name: String },
}

fn default_border_style() -> String {
    "thin".into()
}
fn default_border_color() -> String {
    "#000000".into()
}

impl Op {
    /// The sheet an op edits, when it edits one.
    pub fn sheet(&self) -> Option<SheetId> {
        use Op::*;
        match self {
            Input { sheet, .. } | Cells { sheet, .. } | Clear { sheet, .. } | Restore { sheet, .. }
            | Style { sheet, .. } | Border { sheet, .. } | InsertRows { sheet, .. }
            | MoveRows { sheet, .. } | MoveCols { sheet, .. }
            | DeleteRows { sheet, .. } | InsertCols { sheet, .. } | DeleteCols { sheet, .. }
            | RowHeight { sheet, .. } | ColWidth { sheet, .. } | HideRows { sheet, .. }
            | HideCols { sheet, .. } | Freeze { sheet, .. } | Merge { sheet, .. }
            | Unmerge { sheet, .. } | DeleteSheet { sheet } | RenameSheet { sheet, .. }
            | MoveSheet { sheet, .. } | DupSheet { sheet } | SheetColor { sheet, .. }
            | HideSheet { sheet, .. } | Gridlines { sheet, .. } | CfAdd { sheet, .. }
            | CfUpdate { sheet, .. } | CfDelete { sheet, .. } | Link { sheet, .. }
            | Autofill { sheet, .. } | Paste { sheet, .. } | Sort { sheet, .. } => Some(*sheet),
            Extra { sheet, .. } => (*sheet != 0).then_some(*sheet),
            AddSheet { .. } | NameSet { .. } | WorkbookName { .. } | Formulas { .. } => None,
        }
    }

    /// The move that puts back what a move took away.
    pub fn reversed_move(&self) -> Option<Op> {
        // Where the block starts now, and the index it has to land before.
        let back = |at: i32, n: i32, to: i32| if to > at { (to - n, n, at) } else { (to, n, at + n) };
        match *self {
            Op::MoveRows { sheet, at, n, to } => {
                let (at, n, to) = back(at, n, to);
                Some(Op::MoveRows { sheet, at, n, to })
            }
            Op::MoveCols { sheet, at, n, to } => {
                let (at, n, to) = back(at, n, to);
                Some(Op::MoveCols { sheet, at, n, to })
            }
            _ => None,
        }
    }

    /// Whether the op moves cells: later ops and stored positions must follow.
    pub fn is_structural(&self) -> bool {
        matches!(
            self,
            Op::InsertRows { .. } | Op::DeleteRows { .. } | Op::InsertCols { .. } | Op::DeleteCols { .. }
                | Op::MoveRows { .. } | Op::MoveCols { .. }
        )
    }
}

/// Why an op was not applied.
#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum OpError {
    /// The op is malformed or the workbook cannot take it.
    #[error("{0}")]
    Invalid(String),
}

impl From<String> for OpError {
    fn from(s: String) -> Self {
        OpError::Invalid(s)
    }
}
