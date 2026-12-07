//! The workbook in a browser tab: the same core as the server, as WebAssembly.
//!
//! JSON goes in and comes out as strings; the page parses it. A tab holds one
//! [`Workbook`]: a replica that shows the server's workbook plus the edits
//! made here that the server has not ordered yet.

use pp_office_core::ops::{Axis, Op};
use pp_office_core::transform::Shift;
use pp_office_core::{Doc, Rect, Session};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub struct Workbook {
    session: Session,
    client: String,
    /// Rows and columns other people inserted or removed in the frame being
    /// taken: the page moves its selection and the cell being typed with them.
    shifts: Vec<Value>,
}

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
impl Workbook {
    /// A replica from the server's snapshot at `rev`. `client` names this tab
    /// in the ids of the transactions it sends.
    #[wasm_bindgen(constructor)]
    pub fn new(snapshot: &[u8], rev: f64, client: String) -> Result<Workbook, JsError> {
        let doc = Doc::from_snapshot(snapshot).map_err(err)?;
        Ok(Workbook { session: Session::new(doc, rev as u64), client, shifts: Vec::new() })
    }

    pub fn rev(&self) -> f64 {
        self.session.rev() as f64
    }

    pub fn pending(&self) -> u32 {
        self.session.pending_count() as u32
    }

    /// The edits not yet confirmed by the server, as a JSON array of transactions.
    /// A page that has to load the workbook again applies them to the new copy.
    #[wasm_bindgen(js_name = pendingOps)]
    pub fn pending_ops(&self) -> String {
        serde_json::to_string(&self.session.pending_txs()).unwrap_or_else(|_| "[]".into())
    }

    /// The same as `[{id, tx}]`, oldest first: what a tab keeps on disk so
    /// that its edits survive it, under the ids the server may already know.
    #[wasm_bindgen(js_name = pendingEntries)]
    pub fn pending_entries(&self) -> String {
        let entries: Vec<Value> = self.session.pending_entries().into_iter().map(|(id, tx)| json!({"id": id, "tx": tx})).collect();
        Value::Array(entries).to_string()
    }

    /// The id the next edit made here will get.
    #[wasm_bindgen(js_name = nextId)]
    pub fn next_id(&self) -> f64 {
        self.session.next_id() as f64
    }

    /// An edit another replica of this tab's `client` made and did not get
    /// confirmed, taken over under its own `id` (ids must come in order).
    pub fn restore(&mut self, id: f64, tx: &str) -> Result<(), JsError> {
        self.session.skip_to(id as u64);
        self.local(tx)
    }

    /// Ids of edits made from now on start at `id` or later.
    #[wasm_bindgen(js_name = skipTo)]
    pub fn skip_to(&mut self, id: f64) {
        self.session.skip_to(id as u64);
    }

    // ---- reading ----

    pub fn sheets(&self) -> String {
        self.session.doc().sheets_json().to_string()
    }

    pub fn layout(&self, sheet: u32) -> String {
        self.session.doc().layout_json(sheet).to_string()
    }

    pub fn viewport(&self, sheet: u32, r1: i32, c1: i32, r2: i32, c2: i32) -> String {
        self.session.doc().viewport_json(sheet, &Rect { r1, c1, r2, c2 }).to_string()
    }

    pub fn cell(&self, sheet: u32, row: i32, col: i32) -> String {
        self.session.doc().cell_json(sheet, row, col).to_string()
    }

    pub fn range(&self, sheet: u32, r1: i32, c1: i32, r2: i32, c2: i32, formatted: bool) -> String {
        self.session.doc().range_json(sheet, &Rect { r1, c1, r2, c2 }, formatted).to_string()
    }

    pub fn extras(&self) -> String {
        self.session.doc().extras_json(None).to_string()
    }

    pub fn names(&self) -> String {
        self.session.doc().names_json().to_string()
    }

    pub fn cf(&self, sheet: u32) -> String {
        self.session.doc().cf_json(sheet).to_string()
    }

    pub fn csv(&self, sheet: u32) -> String {
        self.session.doc().csv(sheet)
    }

    /// What copying the range puts on the clipboard: `{csv, data, sheet, range}`.
    pub fn copy(&mut self, sheet: u32, r1: i32, c1: i32, r2: i32, c2: i32) -> Result<String, JsError> {
        self.session.doc_mut().clipboard(sheet, &Rect { r1, c1, r2, c2 }).map(|v| v.to_string()).map_err(err)
    }

    /// Summary numbers for a selection: the status bar's sum, average, count.
    pub fn stats(&self, sheet: u32, r1: i32, c1: i32, r2: i32, c2: i32) -> String {
        self.session.doc().stats_json(sheet, &Rect { r1, c1, r2, c2 }).to_string()
    }

    /// Cells whose text contains `query`, as `[[sheet, row, col], …]`.
    pub fn find(&self, query: &str, sheet: Option<u32>, match_case: bool, whole: bool, formulas: bool, regex: bool) -> String {
        self.session.doc().find_json(query, sheet, match_case, whole, formulas, regex).to_string()
    }

    /// The distinct displayed values of a column span: a filter's checklist.
    pub fn distinct(&self, sheet: u32, col: i32, r1: i32, r2: i32) -> String {
        self.session.doc().distinct_json(sheet, col, r1, r2).to_string()
    }

    // ---- editing ----

    /// An edit made in this tab. `tx` is a JSON array of ops.
    pub fn local(&mut self, tx: &str) -> Result<(), JsError> {
        let tx: Vec<Op> = serde_json::from_str(tx).map_err(err)?;
        self.session.local(tx).map(|_| ()).map_err(err)
    }

    pub fn undo(&mut self) -> Result<bool, JsError> {
        self.session.undo().map(|id| id.is_some()).map_err(err)
    }

    pub fn redo(&mut self) -> Result<bool, JsError> {
        self.session.redo().map(|id| id.is_some()).map_err(err)
    }

    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        self.session.can_undo()
    }

    #[wasm_bindgen(js_name = canRedo)]
    pub fn can_redo(&self) -> bool {
        self.session.can_redo()
    }

    // ---- the wire ----

    /// The next frame to send, if nothing is on its way.
    #[wasm_bindgen(js_name = nextToSend)]
    pub fn next_to_send(&mut self) -> Option<String> {
        let out = self.session.next_to_send()?;
        Some(json!({"t": "op", "id": out.id, "cid": format!("{}:{}", self.client, out.id), "base": out.base, "tx": out.tx}).to_string())
    }

    /// The socket closed: what was on its way is sent again on the next one.
    #[wasm_bindgen(js_name = connectionReset)]
    pub fn connection_reset(&mut self) {
        self.session.connection_reset();
    }

    /// One transaction from the server's log, ours or somebody else's.
    fn entry(&mut self, rev: u64, tx: Vec<Op>, cid: Option<&str>) -> Result<(), String> {
        let mine = cid
            .and_then(|c| c.strip_prefix(self.client.as_str()))
            .and_then(|rest| rest.strip_prefix(':'))
            .and_then(|n| n.parse::<u64>().ok());
        match (mine, self.session.first_pending()) {
            // Ours, ordered while this tab was not listening.
            (Some(id), Some(first)) if id == first => self.session.ack(id, rev, Some(tx)).map_err(|e| e.to_string()),
            _ => {
                for op in &tx {
                    if let (Some(shift), Some(sheet)) = (Shift::of(op), op.sheet()) {
                        let axis = if shift.axis == Axis::Rows { "rows" } else { "cols" };
                        self.shifts.push(json!({"sheet": sheet, "axis": axis, "at": shift.at, "n": shift.n, "to": shift.to}));
                    }
                }
                self.session.remote(rev, &tx).map_err(|e| e.to_string())
            }
        }
    }

    /// Takes a frame from the server. Returns `{"changed":bool,"shifts":[…]}` or, when the
    /// replica can no longer follow, `{"resync":"why"}`: the page then loads
    /// the workbook again.
    pub fn receive(&mut self, frame: &str) -> String {
        let Ok(v) = serde_json::from_str::<Value>(frame) else { return json!({"resync": "bad frame"}).to_string() };
        self.shifts.clear();
        let rev = v.get("rev").and_then(|r| r.as_u64()).unwrap_or(0);
        let tx = |v: &Value| -> Option<Vec<Op>> { v.get("tx").and_then(|t| serde_json::from_value(t.clone()).ok()) };
        let result: Result<bool, String> = match v.get("t").and_then(|t| t.as_str()) {
            Some("welcome") => (|| {
                let mut changed = false;
                for entry in v.get("ops").and_then(|o| o.as_array()).cloned().unwrap_or_default() {
                    let rev = entry.get("rev").and_then(|r| r.as_u64()).ok_or("log entry without revision")?;
                    let ops = tx(&entry).ok_or("log entry without ops")?;
                    self.entry(rev, ops, entry.get("cid").and_then(|c| c.as_str()))?;
                    changed = true;
                }
                if self.session.rev() != rev {
                    return Err(format!("at {} after catching up to {rev}", self.session.rev()));
                }
                Ok(changed)
            })(),
            Some("op") => match tx(&v) {
                Some(ops) => self.entry(rev, ops, v.get("cid").and_then(|c| c.as_str())).map(|_| true),
                None => Err("op without ops".into()),
            },
            Some("ack") => {
                let id = v.get("id").and_then(|i| i.as_u64()).unwrap_or(0);
                let changed = v.get("tx").is_some();
                self.session.ack(id, rev, tx(&v)).map(|_| changed).map_err(|e| e.to_string())
            }
            Some("reject") => {
                let id = v.get("id").and_then(|i| i.as_u64()).unwrap_or(0);
                match v.get("reason").and_then(|r| r.as_str()) {
                    Some("stale") => Err("stale".into()),
                    // The server already has it, at `rev`. Shown here only if
                    // this replica is past that revision; else start again.
                    Some("duplicate") if rev <= self.session.rev() => {
                        self.session.reject(id);
                        Ok(true)
                    }
                    Some("duplicate") => Err(format!("transaction {id} is at {rev}, ahead of this replica")),
                    _ => {
                        self.session.reject(id);
                        Ok(true)
                    }
                }
            }
            _ => Ok(false),
        };
        match result {
            Ok(changed) => json!({"changed": changed, "shifts": std::mem::take(&mut self.shifts)}).to_string(),
            Err(e) => json!({"resync": e}).to_string(),
        }
    }
}

/// Every function a formula can call.
#[wasm_bindgen(js_name = functionNames)]
pub fn function_names() -> Vec<String> {
    pp_office_core::function_names()
}

/// Column letters for a 1-based column number.
#[wasm_bindgen(js_name = colName)]
pub fn col_name(col: i32) -> String {
    pp_office_core::a1::col_name(col)
}
