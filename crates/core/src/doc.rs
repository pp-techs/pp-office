//! A workbook and the application of ops to it.
//!
//! [`Doc`] owns the spreadsheet engine and the extras the engine does not
//! model. The same code applies an op on the server, in a browser tab (as
//! WebAssembly) and in a command-line tool, so every replica that applies the
//! same ops in the same order holds the same workbook.

use std::collections::BTreeMap;

use ironcalc_base::expressions::types::Area;
use ironcalc_base::types::{Cell, Color, MergedCell};
use ironcalc_base::{BorderArea, Model, UserModel};
#[cfg(feature = "xlsx")]
use ironcalc_base::ROW_HEIGHT_FACTOR;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ops::*;
use crate::transform::Shift;
use crate::view::{DEFAULT_FONT, DEFAULT_FONT_SIZE};

const MAGIC: &[u8; 4] = b"PPO1";

/// Where the workbook keeps how numbers are written: an extra on sheet 0
/// whose value is a locale id. Absent means `en`.
pub const SETTINGS_KIND: &str = "settings";
pub const NUMBER_LOCALE_ID: &str = "numberLocale";
/// The locales numbers can be written in: `en` 1,234.5 and `vi` 1.234,5.
/// Formulas are always written in `en`.
pub const NUMBER_LOCALES: [&str; 2] = ["en", "vi"];

/// Objects attached to a workbook that the engine does not know about.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Extras {
    /// Keyed by `"<sheet id>/<kind>/<id>"`.
    pub items: BTreeMap<String, ExtraItem>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ExtraItem {
    pub sheet: SheetId,
    pub kind: String,
    pub id: String,
    pub value: Value,
}

#[cfg(feature = "xlsx")]
/// Lines a paragraph takes in `width` ems, wrapped between words.
fn wrapped_lines(text: &str, width: f64) -> usize {
    let em = |c: char| match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | ' ' => 0.27,
        'f' | 't' | 'r' | '(' | ')' | '-' | '/' => 0.37,
        'm' | 'w' | 'M' | 'W' | '@' => 0.85,
        c if c.is_uppercase() => 0.66,
        c if c.is_ascii_digit() => 0.6,
        _ => 0.54,
    };
    let (mut lines, mut used) = (1, 0.0);
    for word in text.split_inclusive(char::is_whitespace) {
        let size: f64 = word.chars().map(em).sum();
        let seen: f64 = word.trim_end().chars().map(em).sum();
        if used > 0.0 && used + seen > width {
            lines += 1;
            used = 0.0;
        }
        used += size;
        // A word longer than the line is broken where it must be.
        while used > width && width > 1.0 && seen > width {
            lines += 1;
            used -= width;
        }
    }
    lines
}

fn extra_key(sheet: SheetId, kind: &str, id: &str) -> String {
    format!("{sheet}/{kind}/{id}")
}

impl Extras {
    pub fn get(&self, sheet: SheetId, kind: &str, id: &str) -> Option<&Value> {
        self.items.get(&extra_key(sheet, kind, id)).map(|i| &i.value)
    }

    pub(crate) fn set(&mut self, sheet: SheetId, kind: &str, id: &str, value: Option<Value>) {
        let key = extra_key(sheet, kind, id);
        match value {
            Some(value) => {
                self.items.insert(
                    key,
                    ExtraItem { sheet, kind: kind.to_string(), id: id.to_string(), value },
                );
            }
            None => {
                self.items.remove(&key);
            }
        }
    }

    /// Moves every `rect` and `anchor` on `sheet` with the cells. An object
    /// whose cells are all removed goes with them.
    fn shift(&mut self, sheet: SheetId, shift: &Shift) -> bool {
        let mut changed = false;
        let mut gone = Vec::new();
        for (key, item) in self.items.iter_mut() {
            if item.sheet != sheet {
                continue;
            }
            let Some(obj) = item.value.as_object_mut() else { continue };
            if let Some(rect) = obj.get("rect").and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok()) {
                match shift.rect(&rect) {
                    Some(r) if r != rect => {
                        obj.insert("rect".into(), json!(r));
                        changed = true;
                    }
                    Some(_) => {}
                    None => gone.push(key.clone()),
                }
            }
            if let Some((r, c)) = obj.get("anchor").and_then(|a| Some((a.get("r")?.as_i64()? as i32, a.get("c")?.as_i64()? as i32))) {
                match shift.cell(r, c) {
                    Some((nr, nc)) if (nr, nc) != (r, c) => {
                        obj.insert("anchor".into(), json!({"r": nr, "c": nc}));
                        changed = true;
                    }
                    Some(_) => {}
                    None => gone.push(key.clone()),
                }
            }
        }
        for key in gone {
            changed |= self.items.remove(&key).is_some();
        }
        changed
    }
}

/// What it takes to take a transaction back out of a [`Doc`].
#[derive(Default)]
pub struct Receipt {
    steps: Vec<Step>,
}

enum Step {
    /// Engine diffs, reverted by the engine.
    Diffs(Vec<u8>),
    /// `Restore` ops that put back what the op replaced.
    Raw(Vec<Op>),
    Extras(Extras),
    /// What every formula said before rows, columns or a sheet went away.
    /// The engine's own undo does not bring all of them back.
    Formulas(Vec<(SheetId, i32, i32, String)>),
}

impl Receipt {
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

pub struct Doc {
    um: UserModel<'static>,
    pub extras: Extras,
}

fn area(idx: u32, r: &Rect) -> Area {
    Area { sheet: idx, row: r.r1, column: r.c1, width: r.width(), height: r.height() }
}

fn invalid<T>(msg: impl Into<String>) -> Result<T, OpError> {
    Err(OpError::Invalid(msg.into()))
}

impl Doc {
    pub fn new(name: &str) -> Result<Doc, String> {
        let name: &'static str = Box::leak(name.to_string().into_boxed_str());
        let mut model = Model::new_empty(name, "en", "UTC", "en")?;
        // Google Sheets' default, where the engine's is Inter 12.
        for font in &mut model.workbook.styles.fonts {
            font.name = DEFAULT_FONT.to_string();
            font.sz = DEFAULT_FONT_SIZE;
        }
        Ok(Doc { um: UserModel::from_model(model), extras: Extras::default() })
    }

    #[cfg(feature = "xlsx")]
    /// Grows rows whose text takes more lines than the file's height shows.
    /// Files written by Google Sheets give every row a fixed height, and
    /// Google fits them again on opening. There are no font metrics here, so
    /// widths are estimated. Merged cells are left alone.
    pub(crate) fn fit_wrapped_rows(&mut self) {
        for sheet in self.sheet_ids() {
            let Some(idx) = self.sheet_index(sheet) else { continue };
            let merges = self.merges(idx);
            let mut heights: BTreeMap<i32, f64> = BTreeMap::new();
            {
                let model = self.model();
                let Ok(ws) = model.workbook.worksheet(idx) else { continue };
                // Hidden rows too: they are to fit once shown.
                for row in ws.sheet_data.rows() {
                    for col in ws.sheet_data.columns_in_row(row) {
                        if merges.iter().any(|m| m.contains(row, col)) {
                            continue;
                        }
                        let text = model.get_formatted_cell_value(idx, row, col).unwrap_or_default();
                        if text.is_empty() {
                            continue;
                        }
                        let Ok(style) = model.get_style_for_cell(idx, row, col) else { continue };
                        let wrap = style.alignment.as_ref().is_some_and(|a| a.wrap_text);
                        // The page's sizes: see `fontOf` and the row fitting in the web client.
                        let px = f64::from(style.font.sz) * 4.0 / 3.0;
                        let width = model.get_column_width(idx, col).unwrap_or(0.0) - 6.0;
                        if width <= 0.0 {
                            continue;
                        }
                        let lines: usize = text.split('\n').map(|p| if wrap { wrapped_lines(p, width / px) } else { 1 }).sum();
                        if lines < 2 {
                            continue;
                        }
                        let height = (lines as f64 * (px * 1.2).round() + 6.0).min(400.0);
                        let best = heights.entry(row).or_insert(0.0);
                        *best = best.max(height);
                    }
                }
                // The file's own height, which a hidden row also has.
                let own = |row: i32| ws.rows.iter().find(|r| r.r == row).map_or(0.0, |r| r.height * ROW_HEIGHT_FACTOR);
                heights.retain(|&row, h| *h > own(row).max(model.get_row_height(idx, row).unwrap_or(0.0)));
            }
            for (row, height) in heights {
                // A row the engine refuses keeps the file's height.
                let _ = self.um.set_rows_height(idx, row, row, height);
            }
        }
    }

    pub fn from_model(model: Model<'static>) -> Doc {
        let mut um = UserModel::from_model(model);
        um.evaluate();
        Doc { um, extras: Extras::default() }
    }

    /// Loads what [`Doc::snapshot`] wrote.
    pub fn from_snapshot(bytes: &[u8]) -> Result<Doc, String> {
        if bytes.len() < 8 || &bytes[0..4] != MAGIC {
            return Err("not a pp-office snapshot".into());
        }
        let n = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        if bytes.len() < 8 + n {
            return Err("truncated snapshot".into());
        }
        let extras: Extras = serde_json::from_slice(&bytes[8..8 + n]).map_err(|e| e.to_string())?;
        let um = UserModel::from_bytes(&bytes[8 + n..], "en")?;
        let mut doc = Doc { um, extras };
        doc.sync_number_locale();
        doc.um.evaluate();
        Ok(doc)
    }

    /// The whole workbook as bytes: the state every replica starts from.
    pub fn snapshot(&self) -> Vec<u8> {
        let extras = serde_json::to_vec(&self.extras).unwrap_or_else(|_| b"{\"items\":{}}".to_vec());
        let model = self.um.to_bytes();
        let mut out = Vec::with_capacity(8 + extras.len() + model.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(extras.len() as u32).to_le_bytes());
        out.extend_from_slice(&extras);
        out.extend_from_slice(&model);
        out
    }

    pub fn model(&self) -> &Model<'_> {
        self.um.get_model()
    }

    pub fn user_model(&self) -> &UserModel<'static> {
        &self.um
    }

    pub fn name(&self) -> String {
        self.um.get_name()
    }

    /// The locale numbers are shown in and read from text in formulas.
    pub fn number_locale(&self) -> &'static str {
        let value = self.extras.get(0, SETTINGS_KIND, NUMBER_LOCALE_ID).and_then(Value::as_str);
        NUMBER_LOCALES.into_iter().find(|l| Some(*l) == value).unwrap_or("en")
    }

    /// Gives the engine the workbook's number locale. True when it changed;
    /// values follow on the next evaluation.
    pub(crate) fn sync_number_locale(&mut self) -> bool {
        let wanted = self.number_locale();
        if self.model().get_number_locale() == wanted {
            return false;
        }
        self.um.model_mut().set_number_locale(wanted).is_ok()
    }

    #[cfg(feature = "xlsx")]
    /// Sets the number locale outside an op (on import) and recomputes.
    pub(crate) fn use_number_locale(&mut self, id: &str) {
        let value = (id != "en").then(|| json!(id));
        self.extras.set(0, SETTINGS_KIND, NUMBER_LOCALE_ID, value);
        if self.sync_number_locale() {
            self.um.evaluate();
        }
    }

    // ---- sheets ----

    pub fn sheet_ids(&self) -> Vec<SheetId> {
        self.model().workbook.worksheets.iter().map(|w| w.sheet_id).collect()
    }

    pub fn sheet_index(&self, sheet: SheetId) -> Option<u32> {
        self.model().workbook.worksheets.iter().position(|w| w.sheet_id == sheet).map(|i| i as u32)
    }

    pub fn sheet_id_at(&self, index: u32) -> Option<SheetId> {
        self.model().workbook.worksheets.get(index as usize).map(|w| w.sheet_id)
    }

    pub fn sheet_id_by_name(&self, name: &str) -> Option<SheetId> {
        let upper = name.to_uppercase();
        self.model().workbook.worksheets.iter().find(|w| w.name.to_uppercase() == upper).map(|w| w.sheet_id)
    }

    /// What copying a range puts on the clipboard: the cells as the `data`
    /// of a `Paste` op, the range actually copied, and the text for other
    /// programs. Does not change the workbook.
    pub fn clipboard(&mut self, sheet: SheetId, rect: &Rect) -> Result<Value, String> {
        let idx = self.sheet_index(sheet).ok_or("no such sheet")?;
        self.um.set_selected_sheet(idx)?;
        self.um.set_selected_cell(rect.r1, rect.c1)?;
        self.um.set_selected_range(rect.r1, rect.c1, rect.r2, rect.c2)?;
        let clip = self.um.copy_to_clipboard()?;
        let _ = self.um.set_selected_sheet(0);
        serde_json::to_value(&clip).map_err(|e| e.to_string())
    }

    // ---- applying ----

    /// Applies a transaction: all of it, or none of it.
    pub fn apply(&mut self, tx: &[Op]) -> Result<Receipt, OpError> {
        self.run(tx, false).map(|(receipt, _)| receipt)
    }

    /// Applies a transaction and also returns the transaction that undoes it.
    /// `None` when part of it cannot be undone (deleting a sheet).
    pub fn apply_with_inverse(&mut self, tx: &[Op]) -> Result<(Receipt, Option<Vec<Op>>), OpError> {
        self.run(tx, true)
    }

    fn run(&mut self, tx: &[Op], want_inverse: bool) -> Result<(Receipt, Option<Vec<Op>>), OpError> {
        self.um.pause_evaluation();
        let mut receipt = Receipt::default();
        let mut inverse: Vec<Vec<Op>> = Vec::new();
        let mut undoable = true;
        let mut failure = None;
        for op in tx {
            match self.apply_one(op, &mut receipt, want_inverse) {
                Ok(Some(inv)) => inverse.push(inv),
                Ok(None) => undoable = false,
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
        if let Some(e) = failure {
            self.revert_steps(receipt);
            self.settle();
            return Err(e);
        }
        self.settle();
        let inverse = (want_inverse && undoable).then(|| inverse.into_iter().rev().flatten().collect());
        Ok((receipt, inverse))
    }

    fn settle(&mut self) {
        self.sync_number_locale();
        self.um.clear_history();
        self.um.resume_evaluation();
        self.um.evaluate();
    }

    /// Takes a transaction back out. Receipts are reverted last-applied first.
    pub fn revert(&mut self, receipt: Receipt) {
        self.um.pause_evaluation();
        self.revert_steps(receipt);
        self.settle();
    }

    fn revert_steps(&mut self, receipt: Receipt) {
        for step in receipt.steps.into_iter().rev() {
            match step {
                Step::Diffs(bytes) => {
                    let _ = self.um.revert_external_diffs(&bytes);
                }
                Step::Raw(ops) => {
                    for op in ops.iter().rev() {
                        let _ = self.apply_restore(op);
                    }
                }
                Step::Extras(extras) => self.extras = extras,
                Step::Formulas(list) => self.fix_formulas(&list),
            }
        }
    }

    /// Sets each formula of the list that does not say what the list says.
    fn fix_formulas(&mut self, list: &[(SheetId, i32, i32, String)]) {
        for (id, r, c, text) in list {
            let Some(idx) = self.sheet_index(*id) else { continue };
            let now = self.model().get_cell_formula(idx, *r, *c).ok().flatten();
            if now.as_deref() == Some(text.as_str()) {
                continue;
            }
            let model = self.um.model_mut();
            // Setting a formula may pick a number format; the cell keeps its own.
            let style = model.workbook.worksheet(idx).ok().and_then(|ws| ws.cell(*r, *c).map(|_| ws.get_style(*r, *c)));
            // A cell under a merge takes no input, but its formula must come
            // back too: the merges step aside while it is written.
            let Ok(merges) = model.workbook.worksheet_mut(idx).map(|ws| std::mem::take(&mut ws.merged_cells)) else { continue };
            let written = model.set_user_input(idx, *r, *c, text.clone()).is_ok();
            if let Ok(ws) = model.workbook.worksheet_mut(idx) {
                ws.merged_cells = merges;
            }
            if written {
                if let Ok(ws) = model.workbook.worksheet_mut(idx) {
                    let _ = ws.set_cell_style(*r, *c, style.unwrap_or(0));
                }
            }
        }
    }

    /// Applies one op. Returns the ops that undo it (empty when not asked
    /// for), or `None` when it cannot be undone. On an error the workbook is
    /// as it was before the op.
    fn apply_one(&mut self, op: &Op, receipt: &mut Receipt, want_inverse: bool) -> Result<Option<Vec<Op>>, OpError> {
        // An op on a sheet that no longer exists does nothing: the sheet was
        // deleted by somebody else in the meantime.
        let idx = match op.sheet() {
            Some(id) => match self.sheet_index(id) {
                Some(i) => i,
                None => return Ok(Some(vec![])),
            },
            None => 0,
        };
        self.validate(op)?;

        // Ops on the extras.
        if let Op::Extra { sheet, kind, id, value } = op {
            let old = self.extras.get(*sheet, kind, id).cloned();
            receipt.steps.push(Step::Extras(self.extras.clone()));
            self.extras.set(*sheet, kind, id, value.clone());
            return Ok(Some(vec![Op::Extra { sheet: *sheet, kind: kind.clone(), id: id.clone(), value: old }]));
        }

        // Ops that rewrite regions of cells: what the regions hold is read
        // first, and putting that back is both the rollback and the undo.
        if let Some(before) = self.preimage(op, idx) {
            let result = self.exec(op, idx);
            let _ = self.um.flush_send_queue();
            if let Err(e) = result {
                for p in before.iter().rev() {
                    let _ = self.apply_restore(p);
                }
                return Err(OpError::Invalid(e));
            }
            receipt.steps.push(Step::Raw(before.clone()));
            return Ok(Some(before));
        }

        // Everything else is the engine's, and reverted by the engine.
        let moves_cells = op.is_structural() || matches!(op, Op::DeleteSheet { .. } | Op::Paste { .. });
        let plan = if want_inverse { self.plan_inverse(op, idx) } else { Plan::Skip };
        let formulas_before = moves_cells.then(|| self.formulas());
        let extras_before = moves_cells.then(|| self.extras.clone());
        let result = self.exec(op, idx);
        let bytes = self.um.flush_send_queue();
        if let Err(e) = result {
            let _ = self.um.revert_external_diffs(&bytes);
            if let Some(f) = &formulas_before {
                self.fix_formulas(f);
            }
            return Err(OpError::Invalid(e));
        }
        if let Some(f) = &formulas_before {
            receipt.steps.push(Step::Formulas(f.clone()));
        }
        receipt.steps.push(Step::Diffs(bytes));
        if let Some(before) = &extras_before {
            match (Shift::of(op), op) {
                (Some(shift), _) => {
                    if let Some(sheet) = op.sheet() {
                        self.extras.shift(sheet, &shift);
                    }
                }
                (None, Op::DeleteSheet { sheet }) => self.extras.items.retain(|_, i| i.sheet != *sheet),
                _ => {}
            }
            if self.extras != *before {
                receipt.steps.push(Step::Extras(before.clone()));
            }
        }
        if !want_inverse {
            return Ok(Some(vec![]));
        }
        Ok(self.finish_inverse(op, plan, formulas_before.unwrap_or_default(), extras_before.unwrap_or_default()))
    }

    /// What `op` is about to replace, for the ops that rewrite regions of
    /// cells; `None` for the others.
    fn preimage(&self, op: &Op, idx: u32) -> Option<Vec<Op>> {
        let sheet = op.sheet();
        let cells_of = |sheet: SheetId, rects: Vec<Rect>| vec![self.capture(sheet, idx, &rects, false)];
        match op {
            Op::Input { sheet, cells } => Some(cells_of(*sheet, cells.iter().map(|(r, c, _)| Rect::cell(*r, *c)).collect())),
            Op::Cells { sheet, cells } => Some(cells_of(*sheet, cells.iter().map(|w| Rect::cell(w.r, w.c)).collect())),
            Op::Restore { sheet, rects, merges, col_styles, row_styles, .. } => {
                let model = self.model();
                // A rebase can leave a written cell outside the cleared rectangles.
                let mut touched = rects.clone();
                if let Op::Restore { cells, .. } = op {
                    let outside = cells.iter().filter(|w| !rects.iter().any(|a| (a.r1..=a.r2).contains(&w.r) && (a.c1..=a.c2).contains(&w.c)));
                    touched.extend(outside.map(|w| Rect::cell(w.r, w.c)));
                }
                let mut before = self.capture(*sheet, idx, &touched, merges.is_some());
                if let Op::Restore { col_styles: cs, row_styles: rs, .. } = &mut before {
                    *cs = col_styles.iter().map(|(c, _)| (*c, model.get_column_style(idx, *c).ok().flatten())).collect();
                    *rs = row_styles.iter().map(|(r, _)| (*r, model.get_row_style(idx, *r).ok().flatten())).collect();
                }
                Some(vec![before])
            }
            Op::Formulas { cells } => {
                let mut by_sheet: BTreeMap<SheetId, Vec<Rect>> = BTreeMap::new();
                for (id, r, c, _) in cells {
                    by_sheet.entry(*id).or_default().push(Rect::cell(*r, *c));
                }
                Some(
                    by_sheet
                        .into_iter()
                        .filter_map(|(id, rects)| Some(self.capture(id, self.sheet_index(id)?, &rects, false)))
                        .collect(),
                )
            }
            Op::Link { sheet, row, col, .. } => Some(cells_of(*sheet, vec![Rect::cell(*row, *col)])),
            Op::Clear { rect, .. } | Op::Style { rect, .. } | Op::Sort { rect, .. } => Some(vec![self.region(sheet?, idx, rect, false)]),
            Op::Border { rect, .. } => {
                // A border is also written on the cells that touch the range.
                let grown = if rect.full_columns() || rect.full_rows() {
                    *rect
                } else {
                    Rect {
                        r1: (rect.r1 - 1).max(1),
                        c1: (rect.c1 - 1).max(1),
                        r2: (rect.r2 + 1).min(MAX_ROW),
                        c2: (rect.c2 + 1).min(MAX_COL),
                    }
                };
                Some(vec![self.region(sheet?, idx, &grown, false)])
            }
            Op::Merge { rect, .. } | Op::Unmerge { rect, .. } => Some(vec![self.region(sheet?, idx, rect, true)]),
            Op::Autofill { rect, to, axis, .. } => {
                let r = match axis {
                    Axis::Rows => Rect::new(rect.r1.min(*to), rect.c1, rect.r2.max(*to), rect.c2),
                    Axis::Cols => Rect::new(rect.r1, rect.c1.min(*to), rect.r2, rect.c2.max(*to)),
                };
                Some(vec![self.region(sheet?, idx, &r, true)])
            }
            _ => None,
        }
    }

    /// A `Restore` for a range. What a whole-row or whole-column range can
    /// hold is bounded by the cells that exist; the rest is the row's or the
    /// column's own style.
    fn region(&self, sheet: SheetId, idx: u32, rect: &Rect, merges: bool) -> Op {
        let model = self.model();
        let mut r = *rect;
        let mut col_styles = vec![];
        let mut row_styles = vec![];
        if let Ok(ws) = model.workbook.worksheet(idx) {
            let dim = ws.dimension();
            if rect.full_columns() {
                let styled = ws.rows.iter().map(|row| row.r).max().unwrap_or(1);
                r.r2 = dim.max_row.max(styled).max(1);
                for c in rect.c1..=rect.c2.min(rect.c1 + 2000) {
                    col_styles.push((c, model.get_column_style(idx, c).ok().flatten()));
                }
            }
            if rect.full_rows() {
                let styled = ws.cols.iter().map(|col| col.max.min(MAX_COL - 1)).max().unwrap_or(1);
                r.c2 = dim.max_column.max(styled).max(1);
                for row in rect.r1..=rect.r2.min(rect.r1 + 2000) {
                    row_styles.push((row, model.get_row_style(idx, row).ok().flatten()));
                }
            }
        }
        let mut op = self.capture(sheet, idx, &[r], merges);
        if let Op::Restore { col_styles: cs, row_styles: rs, .. } = &mut op {
            *cs = col_styles;
            *rs = row_styles;
        }
        op
    }

    /// Runs an op against the engine.
    fn exec(&mut self, op: &Op, idx: u32) -> Result<(), String> {
        let too_large = |rect: &Rect| rect.height() as i64 * rect.width() as i64 > 400_000;
        // The engine keeps a selection of its own, which nothing here uses but
        // which must name a sheet that exists.
        let _ = self.um.set_selected_sheet(0);
        match op {
            Op::Input { cells, .. } => {
                for (r, c, text) in cells {
                    self.um.set_user_input(idx, *r, *c, text)?;
                }
            }
            Op::Cells { cells, .. } => {
                for w in cells {
                    write_cell(self.um.model_mut(), idx, w, true)?;
                }
            }
            Op::Restore { .. } => self.apply_restore(op).map_err(|e| e.to_string())?,
            Op::Formulas { cells } => self.fix_formulas(cells),
            Op::Clear { rect, what, .. } => {
                let a = area(idx, rect);
                match what {
                    ClearWhat::Contents => self.um.range_clear_contents(&a)?,
                    ClearWhat::Formats => self.um.range_clear_formatting(&a)?,
                    ClearWhat::All => self.um.range_clear_all(&a)?,
                }
            }
            Op::Style { rect, path, value, .. } => {
                self.um.update_range_style(&area(idx, rect), path, value)?;
            }
            Op::Border { rect, kind, style, color, .. } => {
                if too_large(rect) {
                    return Err("the range is too large for borders".into());
                }
                let item = if color.is_empty() { json!({"style": style}) } else { json!({"style": style, "color": color}) };
                let border: BorderArea =
                    serde_json::from_value(json!({"item": item, "type": kind})).map_err(|e| format!("invalid border: {e}"))?;
                self.um.set_area_with_border(&area(idx, rect), &border)?;
            }
            Op::InsertRows { at, n, .. } => self.um.insert_rows(idx, *at, *n)?,
            Op::DeleteRows { at, n, .. } => self.um.delete_rows(idx, *at, *n)?,
            Op::MoveRows { at, n, to, .. } => self.um.move_rows_exact(idx, *at, *n, move_delta(*at, *n, *to))?,
            Op::MoveCols { at, n, to, .. } => self.um.move_columns_exact(idx, *at, *n, move_delta(*at, *n, *to))?,
            Op::InsertCols { at, n, .. } => self.um.insert_columns(idx, *at, *n)?,
            Op::DeleteCols { at, n, .. } => self.um.delete_columns(idx, *at, *n)?,
            Op::RowHeight { from, to, height, .. } => self.um.set_rows_height(idx, *from, *to, *height)?,
            Op::ColWidth { from, to, width, .. } => self.um.set_columns_width(idx, *from, *to, *width)?,
            Op::HideRows { from, to, hidden, .. } => self.um.set_rows_hidden(idx, *from, *to, *hidden)?,
            Op::HideCols { from, to, hidden, .. } => self.um.set_columns_hidden(idx, *from, *to, *hidden)?,
            Op::Freeze { rows, cols, .. } => {
                if let Some(rows) = rows {
                    self.um.set_frozen_rows_count(idx, *rows)?;
                }
                if let Some(cols) = cols {
                    self.um.set_frozen_columns_count(idx, *cols)?;
                }
            }
            Op::Merge { rect, mode, .. } => {
                if too_large(rect) {
                    return Err("the range is too large to merge".into());
                }
                let a = area(idx, rect);
                match mode {
                    MergeMode::All => self.um.merge_cells(&a)?,
                    MergeMode::Center => self.um.merge_cells_center(&a)?,
                    MergeMode::Across => self.um.merge_cells_across(&a)?,
                    MergeMode::Down => self.um.merge_cells_down(&a)?,
                }
            }
            Op::Unmerge { rect, .. } => self.um.unmerge_cells(&area(idx, rect))?,
            Op::AddSheet { name } => {
                if let Some(name) = name {
                    if self.sheet_id_by_name(name).is_some() {
                        return Err("a sheet with that name already exists".into());
                    }
                }
                self.um.new_sheet()?;
                if let Some(name) = name {
                    let last = self.model().workbook.worksheets.len() as u32 - 1;
                    self.um.rename_sheet(last, name)?;
                }
            }
            Op::DeleteSheet { .. } => {
                if self.model().workbook.worksheets.len() <= 1 {
                    return Err("a workbook needs at least one sheet".to_string());
                }
                self.um.delete_sheet(idx)?;
            }
            Op::RenameSheet { name, .. } => self.um.rename_sheet(idx, name)?,
            Op::MoveSheet { to, .. } => {
                let last = self.model().workbook.worksheets.len() as u32 - 1;
                self.um.move_sheet(idx, (*to).min(last))?;
            }
            Op::DupSheet { .. } => self.um.duplicate_sheet(idx)?,
            Op::SheetColor { color, .. } => {
                let color = match color {
                    Some(c) => Color::from_param(c)?,
                    None => Color::None,
                };
                self.um.set_sheet_color(idx, &color)?;
            }
            Op::HideSheet { hidden, .. } => {
                if *hidden {
                    self.um.hide_sheet(idx)?
                } else {
                    self.um.unhide_sheet(idx)?
                }
            }
            Op::Gridlines { show, .. } => self.um.set_show_grid_lines(idx, *show)?,
            Op::NameSet { name, scope, formula } => {
                let scope_idx = match scope {
                    Some(id) => match self.sheet_index(*id) {
                        Some(i) => Some(i),
                        None => return Ok(()),
                    },
                    None => None,
                };
                let exists = self
                    .um
                    .get_defined_name_list()
                    .iter()
                    .any(|(n, s, _)| n.eq_ignore_ascii_case(name) && *s == scope_idx);
                match (formula, exists) {
                    (Some(f), true) => self.um.update_defined_name(name, scope_idx, name, scope_idx, f)?,
                    (Some(f), false) => self.um.new_defined_name(name, scope_idx, f)?,
                    (None, true) => self.um.delete_defined_name(name, scope_idx)?,
                    (None, false) => {}
                }
            }
            Op::CfAdd { range, rule, .. } => self.um.add_conditional_formatting(idx, range, rule.clone())?,
            Op::CfUpdate { index, range, rule, .. } => self.um.update_conditional_formatting(idx, *index, range, rule.clone())?,
            Op::CfDelete { index, .. } => self.um.delete_conditional_formatting(idx, *index)?,
            Op::Link { row, col, link, label, .. } => match link {
                Some(link) => self.um.set_cell_link(idx, *row, *col, link.clone(), label.as_deref())?,
                None => self.um.delete_cell_link(idx, *row, *col)?,
            },
            Op::Autofill { rect, to, axis, .. } => {
                if too_large(rect) {
                    return Err("the range is too large to fill".into());
                }
                match axis {
                    Axis::Rows => self.um.auto_fill_rows(&area(idx, rect), *to)?,
                    Axis::Cols => self.um.auto_fill_columns(&area(idx, rect), *to)?,
                }
            }
            Op::Paste { rect, src_sheet, src_rect, data, cut, .. } => {
                let Some(src_idx) = self.sheet_index(*src_sheet) else {
                    return Err("the copied sheet no longer exists".to_string());
                };
                let data: ironcalc_base::ClipboardData =
                    serde_json::from_value(data.clone()).map_err(|e| format!("invalid clipboard: {e}"))?;
                self.um.set_selected_sheet(idx)?;
                self.um.set_selected_cell(rect.r1, rect.c1)?;
                self.um.set_selected_range(rect.r1, rect.c1, rect.r2, rect.c2)?;
                self.um.paste_from_clipboard(src_idx, (src_rect.r1, src_rect.c1, src_rect.r2, src_rect.c2), &data, *cut)?;
            }
            Op::Sort { rect, keys, .. } => {
                let writes = self.sorted_writes(idx, rect, keys)?;
                let model = self.um.model_mut();
                clear_rect(model, idx, rect)?;
                for w in &writes {
                    write_cell(model, idx, w, false)?;
                }
            }
            Op::Extra { .. } => {}
            Op::WorkbookName { name } => self.um.set_name(name),
        }
        Ok(())
    }

    fn validate(&self, op: &Op) -> Result<(), OpError> {
        let rect_ok = |r: &Rect| if r.is_valid() { Ok(()) } else { invalid("range out of bounds") };
        let cell_ok = |r: i32, c: i32| {
            if (1..=MAX_ROW).contains(&r) && (1..=MAX_COL).contains(&c) {
                Ok(())
            } else {
                invalid("cell out of bounds")
            }
        };
        let span_ok = |from: i32, to: i32, max: i32| {
            if from >= 1 && to >= from && to <= max {
                Ok(())
            } else {
                invalid("rows or columns out of bounds")
            }
        };
        match op {
            Op::Input { cells, .. } => cells.iter().try_for_each(|(r, c, _)| cell_ok(*r, *c)),
            Op::Cells { cells, .. } => cells.iter().try_for_each(|w| cell_ok(w.r, w.c)),
            Op::Formulas { cells } => cells.iter().try_for_each(|(_, r, c, f)| {
                if !f.starts_with('=') {
                    return invalid("a formula starts with '='");
                }
                cell_ok(*r, *c)
            }),
            Op::Restore { rects, cells, .. } => {
                rects.iter().try_for_each(rect_ok)?;
                cells.iter().try_for_each(|w| cell_ok(w.r, w.c))
            }
            Op::Clear { rect, .. } | Op::Style { rect, .. } | Op::Border { rect, .. } | Op::Merge { rect, .. }
            | Op::Unmerge { rect, .. } | Op::Sort { rect, .. } => rect_ok(rect),
            Op::Paste { rect, src_rect, .. } => rect_ok(rect).and(rect_ok(src_rect)),
            Op::Autofill { rect, to, axis, .. } => {
                rect_ok(rect)?;
                let max = if *axis == Axis::Rows { MAX_ROW } else { MAX_COL };
                if *to < 1 || *to > max {
                    return invalid("fill target out of bounds");
                }
                Ok(())
            }
            Op::InsertRows { at, n, .. } | Op::DeleteRows { at, n, .. } => {
                if *n < 1 {
                    return invalid("count must be positive");
                }
                span_ok(*at, *at + *n - 1, MAX_ROW)
            }
            Op::InsertCols { at, n, .. } | Op::DeleteCols { at, n, .. } => {
                if *n < 1 {
                    return invalid("count must be positive");
                }
                span_ok(*at, *at + *n - 1, MAX_COL)
            }
            Op::MoveRows { at, n, to, .. } | Op::MoveCols { at, n, to, .. } => {
                let max = if matches!(op, Op::MoveRows { .. }) { MAX_ROW } else { MAX_COL };
                if *n < 1 || (*to > *at && *to < *at + *n) {
                    return invalid("rows or columns cannot move into themselves");
                }
                span_ok(*at, at.saturating_add(*n - 1), max).and(span_ok(*to, *to, max))
            }
            Op::RowHeight { from, to, height, .. } => {
                if !(*height >= 0.0 && *height <= 2000.0) {
                    return invalid("row height out of bounds");
                }
                span_ok(*from, *to, MAX_ROW)
            }
            Op::ColWidth { from, to, width, .. } => {
                if !(*width >= 0.0 && *width <= 5000.0) {
                    return invalid("column width out of bounds");
                }
                span_ok(*from, *to, MAX_COL)
            }
            Op::HideRows { from, to, .. } => span_ok(*from, *to, MAX_ROW),
            Op::HideCols { from, to, .. } => span_ok(*from, *to, MAX_COL),
            Op::Link { row, col, .. } => cell_ok(*row, *col),
            Op::Extra { sheet, kind, id, value } => {
                if kind.is_empty() || id.is_empty() || kind.contains('/') || id.contains('/') {
                    return invalid("invalid extra key");
                }
                if *sheet == 0 && kind == SETTINGS_KIND && id == NUMBER_LOCALE_ID {
                    let known = value.as_ref().is_none_or(|v| v.as_str().is_some_and(|l| NUMBER_LOCALES.contains(&l)));
                    if !known {
                        return invalid("unknown number locale");
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Puts regions back exactly as a `Restore` op says.
    fn apply_restore(&mut self, op: &Op) -> Result<(), OpError> {
        let Op::Restore { sheet, rects, cells, merges, col_styles, row_styles } = op else {
            return invalid("not a restore");
        };
        let Some(idx) = self.sheet_index(*sheet) else { return Ok(()) };
        let model = self.um.model_mut();
        let result: Result<(), String> = (|| {
            for rect in rects {
                clear_rect(model, idx, rect)?;
            }
            for (c, style) in col_styles {
                match style {
                    Some(s) => model.set_column_style(idx, *c, s)?,
                    None => model.delete_column_style(idx, *c)?,
                }
            }
            for (r, style) in row_styles {
                match style {
                    Some(s) => model.set_row_style(idx, *r, s)?,
                    None => model.delete_row_style(idx, *r)?,
                }
            }
            // Written while nothing is merged: a covered cell takes no content.
            if merges.is_some() {
                model.workbook.worksheet_mut(idx)?.merged_cells.clear();
            }
            for w in cells {
                write_cell(model, idx, w, false)?;
            }
            if let Some(merges) = merges {
                // An undo carried over other people's edits can name a merge
                // that would now hide something of theirs: it stays apart.
                let ws = model.workbook.worksheet(idx)?;
                let hides = |r: &Rect| {
                    (r.r1..=r.r2.min(r.r1.saturating_add(4096))).any(|row| {
                        ws.sheet_data.cells_in_row_between(row, r.c1, r.c2).any(|(col, cell)| {
                            (row, col) != (r.r1, r.c1) && !matches!(*cell, Cell::EmptyCell { .. })
                        })
                    })
                };
                let merges: Vec<&Rect> = merges.iter().filter(|r| !hides(r)).collect();
                model.workbook.worksheet_mut(idx)?.merged_cells = merges
                    .iter()
                    .map(|r| MergedCell { row: r.r1, column: r.c1, width: r.width(), height: r.height() })
                    .collect();
            }
            Ok(())
        })();
        result.map_err(OpError::Invalid)
    }

    // ---- reading what an op is about to replace ----

    /// A `Restore` op that puts `rects` of a sheet back as they are now.
    pub fn capture(&self, sheet: SheetId, idx: u32, rects: &[Rect], with_merges: bool) -> Op {
        let model = self.model();
        let mut cells = Vec::new();
        if let Ok(ws) = model.workbook.worksheet(idx) {
            for rect in rects {
                if rect.height() <= 4096 {
                    for row in rect.r1..=rect.r2 {
                        let cols: Vec<i32> = ws.sheet_data.cells_in_row_between(row, rect.c1, rect.c2).map(|(c, _)| c).collect();
                        for col in cols {
                            if let Some(w) = self.capture_cell(idx, row, col) {
                                cells.push(w);
                            }
                        }
                    }
                } else {
                    for row in ws.sheet_data.rows() {
                        if row < rect.r1 || row > rect.r2 {
                            continue;
                        }
                        let cols: Vec<i32> = ws.sheet_data.cells_in_row_between(row, rect.c1, rect.c2).map(|(c, _)| c).collect();
                        for col in cols {
                            if let Some(w) = self.capture_cell(idx, row, col) {
                                cells.push(w);
                            }
                        }
                    }
                }
                // A link can sit on a cell that holds nothing else.
                for (r, c) in ws.links.keys() {
                    if rect.contains(*r, *c) && ws.cell(*r, *c).is_none() {
                        cells.push(CellWrite { r: *r, c: *c, l: ws.links.get(&(*r, *c)).cloned(), ..Default::default() });
                    }
                }
            }
        }
        let merges = with_merges.then(|| self.merges(idx));
        Op::Restore { sheet, rects: rects.to_vec(), cells, merges, col_styles: vec![], row_styles: vec![] }
    }

    pub fn merges(&self, idx: u32) -> Vec<Rect> {
        self.model()
            .workbook
            .worksheet(idx)
            .map(|ws| {
                ws.merged_cells
                    .iter()
                    .map(|m| Rect { r1: m.row, c1: m.column, r2: m.last_row(), c2: m.last_column() })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// One cell exactly as it is: typed content, its own style, its link.
    /// `None` for a cell that does not exist or only shows another cell's spill.
    pub fn capture_cell(&self, idx: u32, row: i32, col: i32) -> Option<CellWrite> {
        let model = self.model();
        let ws = model.workbook.worksheet(idx).ok()?;
        let link = ws.links.get(&(row, col)).cloned();
        let Some(cell) = ws.cell(row, col) else {
            return link.map(|l| CellWrite { r: row, c: col, l: Some(l), ..Default::default() });
        };
        let mut w = CellWrite { r: row, c: col, l: link, ..Default::default() };
        let style_index = match &*cell {
            Cell::EmptyCell { s } => *s,
            Cell::BooleanCell { v, s } => {
                w.v = Some(Value::Bool(*v));
                *s
            }
            Cell::NumberCell { v, s } => {
                w.v = Some(json!(*v));
                *s
            }
            Cell::ErrorCell { ei, s } => {
                w.e = Some(ei.to_string());
                *s
            }
            Cell::SharedString { si, s } => {
                let text = model.workbook.shared_strings.get(*si as usize).cloned().unwrap_or_default();
                w.v = Some(Value::String(text));
                *s
            }
            Cell::CellFormula { s, .. } | Cell::ArrayFormula { s, .. } => {
                w.f = model.get_cell_formula(idx, row, col).ok().flatten();
                *s
            }
            Cell::SpillCell { s, .. } => {
                // Shown by the array that spills into it, not held by the cell.
                if *s == 0 && w.l.is_none() {
                    return None;
                }
                *s
            }
        };
        if style_index != 0 {
            w.s = model.get_cell_style_or_none(idx, row, col).ok().flatten();
        }
        // A cell that exists and holds nothing is still written back: which
        // cells exist is what the sheet's extent is read from.
        Some(w)
    }

    fn sorted_writes(&self, idx: u32, rect: &Rect, keys: &[SortKey]) -> Result<Vec<CellWrite>, String> {
        use ironcalc_base::cell::CellValue;
        let model = self.model();
        if keys.is_empty() {
            return Err("nothing to sort by".into());
        }
        for k in keys {
            if k.col < rect.c1 || k.col > rect.c2 {
                return Err("sort column outside the range".into());
            }
        }
        let ws = model.workbook.worksheet(idx)?;
        if ws.merged_cells.iter().any(|m| {
            m.row <= rect.r2 && m.last_row() >= rect.r1 && m.column <= rect.c2 && m.last_column() >= rect.c1
        }) {
            return Err("cannot sort a range with merged cells".into());
        }
        // Rows past the last one with data need not be sorted.
        let last = ws.sheet_data.rows().into_iter().filter(|r| *r <= rect.r2).max().unwrap_or(rect.r1).max(rect.r1);
        let rows: Vec<i32> = (rect.r1..=last.min(rect.r2)).collect();
        // 0 number, 1 text, 2 boolean, 3 blank: blanks always sort last.
        let rank = |v: &CellValue| match v {
            CellValue::Number(_) => 0,
            CellValue::String(s) if s.is_empty() => 3,
            CellValue::String(_) => 1,
            CellValue::Boolean(_) => 2,
            CellValue::None => 3,
        };
        let mut keyed: Vec<(i32, Vec<CellValue>)> = rows
            .iter()
            .map(|r| {
                let vals = keys
                    .iter()
                    .map(|k| model.get_cell_value_by_index(idx, *r, k.col).unwrap_or(CellValue::None))
                    .collect();
                (*r, vals)
            })
            .collect();
        keyed.sort_by(|a, b| {
            for (i, k) in keys.iter().enumerate() {
                let (x, y) = (&a.1[i], &b.1[i]);
                let (rx, ry) = (rank(x), rank(y));
                if rx == 3 || ry == 3 {
                    if rx != ry {
                        return rx.cmp(&ry);
                    }
                    continue;
                }
                let ord = if rx != ry {
                    rx.cmp(&ry)
                } else {
                    match (x, y) {
                        (CellValue::Number(p), CellValue::Number(q)) => p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal),
                        (CellValue::String(p), CellValue::String(q)) => p.to_lowercase().cmp(&q.to_lowercase()),
                        (CellValue::Boolean(p), CellValue::Boolean(q)) => p.cmp(q),
                        _ => std::cmp::Ordering::Equal,
                    }
                };
                let ord = if k.desc { ord.reverse() } else { ord };
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            std::cmp::Ordering::Equal
        });
        let mut out = Vec::new();
        for (pos, (src_row, _)) in keyed.iter().enumerate() {
            let dst_row = rect.r1 + pos as i32;
            for col in ws.sheet_data.columns_in_row(*src_row) {
                if col < rect.c1 || col > rect.c2 {
                    continue;
                }
                let Some(mut w) = self.capture_cell(idx, *src_row, col) else { continue };
                if w.f.is_some() && dst_row != *src_row {
                    // A formula moves like a copy: what it points at relative
                    // to itself follows it.
                    w.f = Some(model.extend_to(idx, *src_row, col, dst_row, col)?);
                }
                w.r = dst_row;
                out.push(w);
            }
        }
        Ok(out)
    }

    // ---- the inverse of the ops the engine reverts ----

    fn plan_inverse(&self, op: &Op, idx: u32) -> Plan {
        let model = self.model();
        let Some(sheet) = op.sheet() else {
            return match op {
                Op::NameSet { name, scope, .. } => {
                    let scope_idx = scope.and_then(|id| self.sheet_index(id));
                    let old = self
                        .um
                        .get_defined_name_list()
                        .into_iter()
                        .find(|(n, s, _)| n.eq_ignore_ascii_case(name) && *s == scope_idx)
                        .map(|(_, _, f)| f);
                    Plan::Ops(vec![Op::NameSet { name: name.clone(), scope: *scope, formula: old }])
                }
                Op::WorkbookName { .. } => Plan::Ops(vec![Op::WorkbookName { name: self.name() }]),
                Op::AddSheet { .. } => Plan::NewSheet,
                _ => Plan::None,
            };
        };
        let Ok(ws) = model.workbook.worksheet(idx) else { return Plan::None };
        let dim = ws.dimension();
        match op {
            Op::Paste { rect, src_sheet, src_rect, cut, .. } => {
                let target = Rect {
                    r1: rect.r1,
                    c1: rect.c1,
                    r2: rect.r2.max(rect.r1 + src_rect.height() - 1).min(MAX_ROW),
                    c2: rect.c2.max(rect.c1 + src_rect.width() - 1).min(MAX_COL),
                };
                let mut ops = vec![self.capture(sheet, idx, &[target], true)];
                if *cut {
                    if let Some(src_idx) = self.sheet_index(*src_sheet) {
                        ops.push(self.capture(*src_sheet, src_idx, &[*src_rect], true));
                    }
                }
                Plan::Rewrites(ops)
            }
            Op::InsertRows { at, n, .. } => Plan::Ops(vec![Op::DeleteRows { sheet, at: *at, n: *n }]),
            Op::InsertCols { at, n, .. } => Plan::Ops(vec![Op::DeleteCols { sheet, at: *at, n: *n }]),
            Op::MoveRows { .. } | Op::MoveCols { .. } => Plan::Ops(vec![op.reversed_move().expect("a move")]),
            Op::DeleteRows { at, n, .. } => {
                let band = Rect { r1: *at, c1: 1, r2: *at + *n - 1, c2: dim.max_column.max(1) };
                let mut ops = vec![Op::InsertRows { sheet, at: *at, n: *n }, self.capture(sheet, idx, &[band], true)];
                ops.extend(self.row_sizes(sheet, idx, *at, *at + *n - 1));
                Plan::Removal(ops)
            }
            Op::DeleteCols { at, n, .. } => {
                let band = Rect { r1: 1, c1: *at, r2: dim.max_row.max(1), c2: *at + *n - 1 };
                let mut ops = vec![Op::InsertCols { sheet, at: *at, n: *n }, self.capture(sheet, idx, &[band], true)];
                ops.extend(self.col_sizes(sheet, idx, *at, *at + *n - 1));
                Plan::Removal(ops)
            }
            Op::RowHeight { from, to, .. } => Plan::Ops(self.row_sizes(sheet, idx, *from, *to)),
            Op::ColWidth { from, to, .. } => Plan::Ops(self.col_sizes(sheet, idx, *from, *to)),
            Op::HideRows { from, to, .. } => Plan::Ops(
                runs(*from, *to, |r| model.is_row_hidden(idx, r).unwrap_or(false))
                    .into_iter()
                    .map(|(a, b, hidden)| Op::HideRows { sheet, from: a, to: b, hidden })
                    .collect(),
            ),
            Op::HideCols { from, to, .. } => Plan::Ops(
                runs(*from, *to, |c| model.is_column_hidden(idx, c).unwrap_or(false))
                    .into_iter()
                    .map(|(a, b, hidden)| Op::HideCols { sheet, from: a, to: b, hidden })
                    .collect(),
            ),
            Op::Freeze { rows, cols, .. } => Plan::Ops(vec![Op::Freeze {
                sheet,
                rows: rows.map(|_| ws.frozen_rows),
                cols: cols.map(|_| ws.frozen_columns),
            }]),
            Op::RenameSheet { .. } => Plan::Ops(vec![Op::RenameSheet { sheet, name: ws.name.clone() }]),
            Op::MoveSheet { .. } => Plan::Ops(vec![Op::MoveSheet { sheet, to: idx }]),
            Op::DupSheet { .. } => Plan::NewSheet,
            Op::SheetColor { .. } => {
                let color = match &ws.color {
                    Color::None => None,
                    c => Some(self.um.resolve_color(c)),
                };
                Plan::Ops(vec![Op::SheetColor { sheet, color }])
            }
            Op::HideSheet { .. } => Plan::Ops(vec![Op::HideSheet {
                sheet,
                hidden: !matches!(ws.state, ironcalc_base::types::SheetState::Visible),
            }]),
            Op::Gridlines { .. } => Plan::Ops(vec![Op::Gridlines { sheet, show: ws.show_grid_lines }]),
            Op::CfAdd { .. } => Plan::Ops(vec![Op::CfDelete { sheet, index: ws.conditional_formatting.len() as u32 }]),
            Op::CfUpdate { index, .. } => match self.cf_input(idx, *index) {
                Some((range, rule)) => Plan::Ops(vec![Op::CfUpdate { sheet, index: *index, range, rule }]),
                None => Plan::None,
            },
            Op::CfDelete { index, .. } => match self.cf_input(idx, *index) {
                Some((range, rule)) => Plan::Ops(vec![Op::CfAdd { sheet, range, rule }]),
                None => Plan::None,
            },
            Op::Link { row, col, .. } => Plan::Rewrites(vec![self.capture(sheet, idx, &[Rect::cell(*row, *col)], false)]),
            _ => Plan::None,
        }
    }

    fn finish_inverse(
        &mut self,
        op: &Op,
        plan: Plan,
        formulas_before: Vec<(SheetId, i32, i32, String)>,
        extras_before: Extras,
    ) -> Option<Vec<Op>> {
        match plan {
            Plan::None | Plan::Skip => None,
            Plan::Ops(ops) => Some(ops),
            Plan::NewSheet => {
                // A new sheet is appended, a copy lands right after its source.
                let idx = match op {
                    Op::DupSheet { sheet } => self.sheet_index(*sheet)? + 1,
                    _ => self.model().workbook.worksheets.len() as u32 - 1,
                };
                Some(vec![Op::DeleteSheet { sheet: self.sheet_id_at(idx)? }])
            }
            Plan::Rewrites(mut ops) => {
                // A cut also rewrites the formulas that pointed at the cells.
                let changed = self.formulas_that_differ(&formulas_before);
                let covered = |id: SheetId, r: i32, c: i32| {
                    ops.iter().any(|o| matches!(o, Op::Restore { sheet, rects, .. } if *sheet == id && rects.iter().any(|x| x.contains(r, c))))
                };
                let cells: Vec<_> = changed.into_iter().filter(|(id, r, c, _)| !covered(*id, *r, *c)).collect();
                if !cells.is_empty() {
                    ops.push(Op::Formulas { cells });
                }
                Some(ops)
            }
            Plan::Removal(mut ops) => {
                // The objects that went with the rows or columns come back.
                let sheet = op.sheet()?;
                for (key, item) in &extras_before.items {
                    if item.sheet == sheet && !self.extras.items.contains_key(key) {
                        ops.push(Op::Extra { sheet, kind: item.kind.clone(), id: item.id.clone(), value: Some(item.value.clone()) });
                    }
                }
                // Putting rows back does not put back what formulas said about
                // them. The undo is tried here, to see which formulas it must
                // also set, and then taken out again.
                let mut scratch = Receipt::default();
                let ok = ops.iter().all(|o| self.apply_one(o, &mut scratch, false).is_ok());
                let wrong = if ok { self.formulas_that_differ(&formulas_before) } else { vec![] };
                self.revert_steps(scratch);
                if !ok {
                    return None;
                }
                if !wrong.is_empty() {
                    ops.push(Op::Formulas { cells: wrong });
                }
                Some(ops)
            }
        }
    }

    /// Every formula of the workbook: sheet, row, column, text.
    fn formulas(&self) -> Vec<(SheetId, i32, i32, String)> {
        let model = self.model();
        let mut out = Vec::new();
        for (idx, ws) in model.workbook.worksheets.iter().enumerate() {
            for (r, c, cell) in ws.sheet_data.cells() {
                if matches!(&*cell, Cell::CellFormula { .. } | Cell::ArrayFormula { .. }) {
                    if let Ok(Some(text)) = model.get_cell_formula(idx as u32, r, c) {
                        out.push((ws.sheet_id, r, c, text));
                    }
                }
            }
        }
        out
    }

    /// The entries of `list` whose cell does not hold that formula now.
    fn formulas_that_differ(&self, list: &[(SheetId, i32, i32, String)]) -> Vec<(SheetId, i32, i32, String)> {
        let model = self.model();
        list.iter()
            .filter(|(id, r, c, text)| {
                let Some(idx) = self.sheet_index(*id) else { return false };
                model.get_cell_formula(idx, *r, *c).ok().flatten().as_deref() != Some(text.as_str())
            })
            .cloned()
            .collect()
    }

    fn row_sizes(&self, sheet: SheetId, idx: u32, from: i32, to: i32) -> Vec<Op> {
        let model = self.model();
        runs(from, to, |r| model.get_row_height(idx, r).unwrap_or(0.0))
            .into_iter()
            .map(|(a, b, height)| Op::RowHeight { sheet, from: a, to: b, height })
            .collect()
    }

    fn col_sizes(&self, sheet: SheetId, idx: u32, from: i32, to: i32) -> Vec<Op> {
        let model = self.model();
        runs(from, to, |c| model.get_column_width(idx, c).unwrap_or(0.0))
            .into_iter()
            .map(|(a, b, width)| Op::ColWidth { sheet, from: a, to: b, width })
            .collect()
    }

    /// A stored conditional format as the input that would create it again.
    fn cf_input(&self, idx: u32, index: u32) -> Option<(String, ironcalc_base::cf_types::CfRuleInput)> {
        let list = self.um.get_conditional_formatting_list(idx).ok()?;
        let view = list.into_iter().find(|v| v.index == index as usize)?;
        let mut rule = serde_json::to_value(&view.cf_rule).ok()?;
        if let Some(obj) = rule.as_object_mut() {
            if obj.remove("dxf_id").is_some() {
                let dxf = self.um.get_dxf_for_conditional_formatting(idx, index).ok()??;
                obj.insert("format".into(), serde_json::to_value(dxf).ok()?);
            }
        }
        Some((view.range, serde_json::from_value(rule).ok()?))
    }
}

enum Plan {
    /// Not asked for.
    Skip,
    /// Cannot be undone.
    None,
    Ops(Vec<Op>),
    /// Undone by deleting the sheet the op creates.
    NewSheet,
    /// Undone by restoring regions, plus the formulas the op rewrote elsewhere.
    Rewrites(Vec<Op>),
    /// Rows or columns removed: undone by inserting them and filling them in.
    Removal(Vec<Op>),
}

/// Groups `from..=to` into runs of equal values.
fn runs<T: PartialEq + Copy>(from: i32, to: i32, f: impl Fn(i32) -> T) -> Vec<(i32, i32, T)> {
    let mut out: Vec<(i32, i32, T)> = Vec::new();
    // Whole-sheet spans are not walked index by index.
    let to = to.min(from + 20_000);
    for i in from..=to {
        let v = f(i);
        match out.last_mut() {
            Some(last) if last.2 == v => last.1 = i,
            _ => out.push((i, i, v)),
        }
    }
    out
}

/// If the cell anchors a dynamic array, empties the cells it spilled into.
fn drop_spill(model: &mut Model, idx: u32, row: i32, col: i32) -> Result<(), String> {
    let ws = model.workbook.worksheet_mut(idx)?;
    let dims = match ws.cell(row, col).as_deref() {
        Some(Cell::ArrayFormula { r, .. }) => Some(*r),
        _ => None,
    };
    if let Some((w, h)) = dims {
        for r in row..row + h {
            for c in col..col + w {
                if (r, c) != (row, col) && matches!(ws.cell(r, c).as_deref(), Some(Cell::SpillCell { a, .. }) if *a == (row, col)) {
                    ws.sheet_data.remove_cell(r, c);
                }
            }
        }
    }
    Ok(())
}

/// Removes the existing cells of a rectangle: contents, styles and links.
fn clear_rect(model: &mut Model, idx: u32, rect: &Rect) -> Result<(), String> {
    let ws = model.workbook.worksheet(idx)?;
    let mut targets = Vec::new();
    if rect.height() <= 4096 {
        for row in rect.r1..=rect.r2 {
            targets.extend(ws.sheet_data.cells_in_row_between(row, rect.c1, rect.c2).map(|(c, _)| (row, c)));
        }
    } else {
        for row in ws.sheet_data.rows() {
            if row >= rect.r1 && row <= rect.r2 {
                targets.extend(ws.sheet_data.cells_in_row_between(row, rect.c1, rect.c2).map(|(c, _)| (row, c)));
            }
        }
    }
    for (row, col) in targets {
        drop_spill(model, idx, row, col)?;
        model.workbook.worksheet_mut(idx)?.sheet_data.remove_cell(row, col);
    }
    model.workbook.worksheet_mut(idx)?.links.retain(|(r, c), _| !rect.contains(*r, *c));
    Ok(())
}

/// Writes one cell exactly. With `keep`, what the write does not name (the
/// style, the link) is left alone; without, the cell becomes what is written.
fn write_cell(model: &mut Model, idx: u32, w: &CellWrite, keep: bool) -> Result<(), String> {
    let (r, c) = (w.r, w.c);
    let has_content = w.f.is_some() || w.e.is_some() || !matches!(w.v, None | Some(Value::Null));
    if has_content || keep {
        if model.workbook.worksheet(idx)?.is_covered_cell(r, c) {
            return Err("Cannot edit a cell that is part of a merged cell".into());
        }
        drop_spill(model, idx, r, c)?;
        if keep {
            let ws = model.workbook.worksheet_mut(idx)?;
            if ws.cell(r, c).is_some() {
                ws.cell_clear_contents(r, c)?;
            }
        }
    }
    if let Some(f) = &w.f {
        if !f.starts_with('=') {
            return Err("a formula starts with '='".into());
        }
        model.set_user_input(idx, r, c, f.clone())?;
    } else if let Some(e) = &w.e {
        model.set_user_input(idx, r, c, e.clone())?;
    } else {
        match &w.v {
            Some(Value::Number(n)) => {
                let n = n.as_f64().ok_or("invalid number")?;
                model.update_cell_with_number(idx, r, c, n)?;
            }
            Some(Value::Bool(b)) => model.update_cell_with_bool(idx, r, c, *b)?,
            Some(Value::String(s)) if !s.is_empty() => model.update_cell_with_text(idx, r, c, s)?,
            Some(Value::String(_)) | Some(Value::Null) | None => {}
            Some(_) => return Err("a cell value is a number, a boolean, a string or null".into()),
        }
    }
    if let Some(style) = &w.s {
        model.set_cell_style(idx, r, c, style)?;
    } else if !keep {
        // The engine may have picked a number format for what was written;
        // an exact write of a cell without a style leaves it without one.
        let ws = model.workbook.worksheet_mut(idx)?;
        match ws.cell(r, c).map(|cell| cell.get_style()) {
            Some(0) => {}
            Some(_) => ws.set_cell_style(r, c, 0)?,
            None => ws.cell_clear_contents_with_style(r, c, 0)?,
        }
    }
    let ws = model.workbook.worksheet_mut(idx)?;
    match &w.l {
        Some(link) => {
            ws.links.insert((r, c), link.clone());
        }
        None if !keep => {
            ws.links.remove(&(r, c));
        }
        None => {}
    }
    Ok(())
}

/// How far a block moves to land before index `to`.
fn move_delta(at: i32, n: i32, to: i32) -> i32 {
    if to > at {
        (to - at - n).max(0)
    } else {
        to - at
    }
}
