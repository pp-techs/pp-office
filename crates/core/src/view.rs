//! Reading a workbook: what a screen draws and what an agent asks for.

use std::collections::HashMap;

use ironcalc_base::types::{BorderItem, CellType, Color, HorizontalAlignment, SheetState, Style, VerticalAlignment};
use serde_json::{json, Map, Value};

use crate::a1;
use crate::doc::Doc;
use crate::ops::{Rect, SheetId, MAX_COL, MAX_ROW};

pub const DEFAULT_COL_WIDTH: f64 = 100.0;
pub const DEFAULT_ROW_HEIGHT: f64 = 21.0;
/// What the web client draws a cell without a font in; new workbooks start in
/// it, older ones name `Inter` and stay so.
pub const DEFAULT_FONT: &str = "Arial";
/// The font size of a new sheet, in points: Google Sheets' and Excel's 10.
pub const DEFAULT_FONT_SIZE: i32 = 10;

impl Doc {
    fn color(&self, c: &Color) -> Option<String> {
        match c {
            Color::None => None,
            c => {
                let s = self.user_model().resolve_color(c);
                (!s.is_empty()).then_some(s)
            }
        }
    }

    /// A style as the renderer wants it: only what differs from the default.
    fn render_style(&self, s: &Style) -> Value {
        let mut m = Map::new();
        if s.font.b {
            m.insert("b".into(), json!(1));
        }
        if s.font.i {
            m.insert("i".into(), json!(1));
        }
        if s.font.u {
            m.insert("u".into(), json!(1));
        }
        if s.font.strike {
            m.insert("st".into(), json!(1));
        }
        if s.font.sz != DEFAULT_FONT_SIZE {
            m.insert("sz".into(), json!(s.font.sz));
        }
        if !s.font.name.is_empty() && s.font.name != DEFAULT_FONT {
            m.insert("fn".into(), json!(s.font.name));
        }
        if let Some(c) = self.color(&s.font.color) {
            if c != "#000000" {
                m.insert("fc".into(), json!(c));
            }
        }
        if let Some(c) = self.color(&s.fill.color) {
            m.insert("bg".into(), json!(c));
        }
        if let Some(a) = &s.alignment {
            let h = match a.horizontal {
                HorizontalAlignment::Left => Some("l"),
                HorizontalAlignment::Center | HorizontalAlignment::CenterContinuous => Some("c"),
                HorizontalAlignment::Right => Some("r"),
                _ => None,
            };
            if let Some(h) = h {
                m.insert("ha".into(), json!(h));
            }
            let v = match a.vertical {
                VerticalAlignment::Top => Some("t"),
                VerticalAlignment::Center => Some("m"),
                _ => None,
            };
            if let Some(v) = v {
                m.insert("va".into(), json!(v));
            }
            if a.wrap_text {
                m.insert("wr".into(), json!(1));
            }
        }
        let border = |b: &Option<BorderItem>| -> Option<Value> {
            let b = b.as_ref()?;
            Some(json!([b.style.to_string(), self.color(&b.color).unwrap_or_else(|| "#000000".into())]))
        };
        for (key, item) in [("bt", &s.border.top), ("br", &s.border.right), ("bb", &s.border.bottom), ("bl", &s.border.left)] {
            if let Some(v) = border(item) {
                m.insert(key.into(), v);
            }
        }
        if s.num_fmt != "general" && !s.num_fmt.is_empty() {
            m.insert("nf".into(), json!(s.num_fmt));
        }
        Value::Object(m)
    }

    /// The sheets in tab order.
    pub fn sheets_json(&self) -> Value {
        let model = self.model();
        let list: Vec<Value> = model
            .workbook
            .worksheets
            .iter()
            .enumerate()
            .map(|(i, ws)| {
                let dim = ws.dimension();
                json!({
                    "id": ws.sheet_id,
                    "index": i,
                    "name": ws.name,
                    "hidden": !matches!(ws.state, SheetState::Visible),
                    "color": self.color(&ws.color),
                    "frozenRows": ws.frozen_rows,
                    "frozenCols": ws.frozen_columns,
                    "gridlines": ws.show_grid_lines,
                    "maxRow": dim.max_row,
                    "maxCol": dim.max_column,
                })
            })
            .collect();
        json!({ "name": self.name(), "sheets": list })
    }

    /// Row heights and column widths that are not the default, hidden rows
    /// and columns, merged cells: what a screen needs to lay a sheet out.
    pub fn layout_json(&self, sheet: SheetId) -> Value {
        let Some(idx) = self.sheet_index(sheet) else { return Value::Null };
        let model = self.model();
        let Ok(ws) = model.workbook.worksheet(idx) else { return Value::Null };
        let mut cols = Vec::new();
        // Runs of columns with the same width, whatever way the engine
        // happens to hold them.
        let last_col = ws.cols.iter().filter(|c| c.min <= c.max).map(|c| c.max).max().unwrap_or(0).min(MAX_COL);
        let mut run: Option<(i32, i32, f64, bool)> = None;
        for c in 1..=last_col.min(4096) {
            let hidden = model.is_column_hidden(idx, c).unwrap_or(false);
            let width = if hidden { 0.0 } else { model.get_column_width(idx, c).unwrap_or(DEFAULT_COL_WIDTH) };
            let plain = !hidden && (width - DEFAULT_COL_WIDTH).abs() < 0.01;
            match &mut run {
                Some(r) if !plain && r.2 == width && r.3 == hidden && r.1 == c - 1 => r.1 = c,
                _ => {
                    if let Some(r) = run.take() {
                        cols.push(json!([r.0, r.1, r.2, r.3]));
                    }
                    if !plain {
                        run = Some((c, c, width, hidden));
                    }
                }
            }
        }
        if let Some(r) = run.take() {
            cols.push(json!([r.0, r.1, r.2, r.3]));
        }
        let mut rows = Vec::new();
        let mut seen = std::collections::BTreeMap::new();
        for row in &ws.rows {
            let height = if row.hidden { 0.0 } else { model.get_row_height(idx, row.r).unwrap_or(DEFAULT_ROW_HEIGHT) };
            if row.hidden || (height - DEFAULT_ROW_HEIGHT).abs() > 0.01 {
                seen.insert(row.r, json!([row.r, height, row.hidden]));
            }
        }
        rows.extend(seen.into_values());
        let merges: Vec<Value> = self.merges(idx).iter().map(|m| json!([m.r1, m.c1, m.r2, m.c2])).collect();
        let dim = ws.dimension();
        json!({
            "cols": cols,
            "rows": rows,
            "merges": merges,
            "frozenRows": ws.frozen_rows,
            "frozenCols": ws.frozen_columns,
            "gridlines": ws.show_grid_lines,
            "maxRow": dim.max_row,
            "maxCol": dim.max_column,
            "defaultColWidth": DEFAULT_COL_WIDTH,
            "defaultRowHeight": DEFAULT_ROW_HEIGHT,
        })
    }

    /// The cells of a rectangle as a screen draws them. Each cell is
    /// `[row, col, text, kind, styleIndex, extra?]` with kind `n`umber,
    /// `s`tring, `b`oolean or `e`rror, and `styles` holds the distinct styles.
    pub fn viewport_json(&self, sheet: SheetId, rect: &Rect) -> Value {
        let Some(idx) = self.sheet_index(sheet) else { return Value::Null };
        let model = self.model();
        let um = self.user_model();
        let Ok(ws) = model.workbook.worksheet(idx) else { return Value::Null };
        let mut styles: Vec<Value> = vec![json!({})];
        let mut style_ids: HashMap<String, usize> = HashMap::new();
        style_ids.insert("{}".into(), 0);
        let mut intern = |v: Value| -> usize {
            let key = v.to_string();
            if let Some(i) = style_ids.get(&key) {
                return *i;
            }
            styles.push(v);
            style_ids.insert(key, styles.len() - 1);
            styles.len() - 1
        };
        let has_cf = !ws.conditional_formatting.is_empty();
        let mut cells = Vec::new();
        for row in rect.r1..=rect.r2 {
            for (col, _cell) in ws.sheet_data.cells_in_row_between(row, rect.c1, rect.c2) {
                let text = um.get_formatted_cell_value(idx, row, col).unwrap_or_default();
                let kind = match um.get_cell_type(idx, row, col) {
                    Ok(CellType::Number) => "n",
                    Ok(CellType::LogicalValue) => "b",
                    Ok(CellType::ErrorValue) => "e",
                    _ => "s",
                };
                let mut extra = Map::new();
                let style = if has_cf {
                    match um.get_extended_cell_style(idx, row, col) {
                        Ok(ext) => {
                            if let Some(bar) = &ext.data_bar {
                                extra.insert(
                                    "bar".into(),
                                    json!({"v": bar.value, "axis": bar.axis_position, "color": self.color(&bar.positive_color), "neg": self.color(&bar.negative_color), "show": bar.show_value}),
                                );
                            }
                            if let Some(icon) = &ext.icon {
                                extra.insert(
                                    "icon".into(),
                                    json!({"icon": serde_json::to_value(&icon.icon).unwrap_or(Value::Null), "color": self.color(&icon.color), "show": icon.show_value}),
                                );
                            }
                            ext.style
                        }
                        Err(_) => continue,
                    }
                } else {
                    match um.get_cell_style(idx, row, col) {
                        Ok(s) => s,
                        Err(_) => continue,
                    }
                };
                let sid = intern(self.render_style(&style));
                if text.is_empty() && sid == 0 && extra.is_empty() {
                    continue;
                }
                if extra.is_empty() {
                    cells.push(json!([row, col, text, kind, sid]));
                } else {
                    cells.push(json!([row, col, text, kind, sid, extra]));
                }
            }
        }
        // Styles a whole row or column carries show in its empty cells too.
        let mut col_styles = Vec::new();
        for col in &ws.cols {
            if col.max < rect.c1 || col.min > rect.c2 || col.style.is_none() {
                continue;
            }
            if let Ok(Some(s)) = model.get_column_style(idx, col.min) {
                let sid = intern(self.render_style(&s));
                if sid != 0 {
                    col_styles.push(json!([col.min, col.max, sid]));
                }
            }
        }
        let mut row_styles = Vec::new();
        for row in &ws.rows {
            if row.r < rect.r1 || row.r > rect.r2 || !row.custom_format {
                continue;
            }
            if let Ok(Some(s)) = model.get_row_style(idx, row.r) {
                let sid = intern(self.render_style(&s));
                if sid != 0 {
                    row_styles.push(json!([row.r, sid]));
                }
            }
        }
        let links: Vec<Value> = um
            .get_links_list(idx)
            .map(|l| {
                l.iter()
                    .filter(|v| rect.contains(v.row, v.column))
                    .map(|v| json!([v.row, v.column]))
                    .collect()
            })
            .unwrap_or_default();
        json!({ "cells": cells, "styles": styles, "colStyles": col_styles, "rowStyles": row_styles, "links": links })
    }

    /// Everything about one cell: what an editor and a toolbar show.
    pub fn cell_json(&self, sheet: SheetId, row: i32, col: i32) -> Value {
        let Some(idx) = self.sheet_index(sheet) else { return Value::Null };
        let um = self.user_model();
        let model = self.model();
        let style = model.get_style_for_cell(idx, row, col).ok();
        let merge = model
            .workbook
            .worksheet(idx)
            .ok()
            .and_then(|ws| ws.merged_cell_containing(row, col).copied())
            .map(|m| json!([m.row, m.column, m.last_row(), m.last_column()]));
        json!({
            "input": um.get_cell_content(idx, row, col).unwrap_or_default(),
            "text": um.get_formatted_cell_value(idx, row, col).unwrap_or_default(),
            "formula": model.get_cell_formula(idx, row, col).ok().flatten(),
            "style": style.as_ref().map(|s| self.render_style(s)),
            "numFmt": style.as_ref().map(|s| s.num_fmt.clone()),
            "link": um.get_cell_link(idx, row, col).ok().flatten(),
            "merge": merge,
        })
    }

    /// A range for a program: for each cell its value, its formula if it has
    /// one, and the text a person sees. Rows past the data are left out.
    pub fn range_json(&self, sheet: SheetId, rect: &Rect, with_format: bool) -> Value {
        use ironcalc_base::cell::CellValue;
        let Some(idx) = self.sheet_index(sheet) else { return Value::Null };
        let model = self.model();
        let Ok(ws) = model.workbook.worksheet(idx) else { return Value::Null };
        let dim = ws.dimension();
        let r2 = rect.r2.min(dim.max_row.max(rect.r1));
        let c2 = rect.c2.min(dim.max_column.max(rect.c1));
        let mut values = Vec::new();
        let mut formulas = Map::new();
        let mut texts = Vec::new();
        for row in rect.r1..=r2 {
            let mut vrow = Vec::new();
            let mut trow = Vec::new();
            for col in rect.c1..=c2 {
                let v = match model.get_cell_value_by_index(idx, row, col) {
                    Ok(CellValue::Number(n)) => json!(n),
                    Ok(CellValue::String(s)) => json!(s),
                    Ok(CellValue::Boolean(b)) => json!(b),
                    _ => Value::Null,
                };
                vrow.push(v);
                if let Ok(Some(f)) = model.get_cell_formula(idx, row, col) {
                    formulas.insert(a1::cell_name(row, col), json!(f));
                }
                if with_format {
                    trow.push(json!(model.get_formatted_cell_value(idx, row, col).unwrap_or_default()));
                }
            }
            values.push(Value::Array(vrow));
            if with_format {
                texts.push(Value::Array(trow));
            }
        }
        let mut out = json!({
            "sheet": ws.name,
            "range": a1::rect_name(&Rect { r1: rect.r1, c1: rect.c1, r2, c2 }),
            "values": values,
            "formulas": formulas,
        });
        if with_format {
            out["text"] = Value::Array(texts);
        }
        out
    }

    /// A sheet as CSV: what a person sees in each cell.
    pub fn csv(&self, sheet: SheetId) -> String {
        let Some(idx) = self.sheet_index(sheet) else { return String::new() };
        let model = self.model();
        let Ok(ws) = model.workbook.worksheet(idx) else { return String::new() };
        let dim = ws.dimension();
        let mut out = String::new();
        if ws.sheet_data.is_empty() {
            return out;
        }
        for row in 1..=dim.max_row.min(MAX_ROW) {
            let mut line: Vec<String> = Vec::new();
            for col in 1..=dim.max_column.min(MAX_COL) {
                let text = model.get_formatted_cell_value(idx, row, col).unwrap_or_default();
                if text.contains([',', '"', '\n', '\r']) {
                    line.push(format!("\"{}\"", text.replace('"', "\"\"")));
                } else {
                    line.push(text);
                }
            }
            out.push_str(&line.join(","));
            out.push('\n');
        }
        out
    }

    /// The objects the engine does not model, for a sheet (0: the workbook).
    pub fn extras_json(&self, sheet: Option<SheetId>) -> Value {
        let items: Vec<Value> = self
            .extras
            .items
            .values()
            .filter(|i| sheet.map_or(true, |s| i.sheet == s))
            .map(|i| json!({"sheet": i.sheet, "kind": i.kind, "id": i.id, "value": i.value}))
            .collect();
        Value::Array(items)
    }

    pub fn names_json(&self) -> Value {
        let list: Vec<Value> = self
            .user_model()
            .get_defined_name_list()
            .into_iter()
            .map(|(name, scope, formula)| json!({"name": name, "scope": scope.and_then(|i| self.sheet_id_at(i)), "formula": formula}))
            .collect();
        Value::Array(list)
    }

    pub fn cf_json(&self, sheet: SheetId) -> Value {
        let Some(idx) = self.sheet_index(sheet) else { return Value::Null };
        let um = self.user_model();
        let list = um.get_conditional_formatting_list(idx).unwrap_or_default();
        Value::Array(
            list.iter()
                .map(|v| {
                    let dxf = um.get_dxf_for_conditional_formatting(idx, v.index as u32).ok().flatten();
                    json!({"index": v.index, "range": v.range, "rule": v.cf_rule, "priority": v.priority, "format": dxf})
                })
                .collect(),
        )
    }
}

impl Doc {
    /// Everything a replica holds, in one comparable value: two replicas that
    /// applied the same transactions in the same order give the same dump.
    pub fn dump(&self) -> Value {
        let model = self.model();
        let mut sheets = Vec::new();
        for (i, ws) in model.workbook.worksheets.iter().enumerate() {
            let idx = i as u32;
            let mut cells = Vec::new();
            let mut coords: Vec<(i32, i32)> = ws.sheet_data.cells().map(|(r, c, _)| (r, c)).collect();
            coords.sort();
            for (r, c) in coords {
                let text = model.get_formatted_cell_value(idx, r, c).unwrap_or_default();
                let content = model.get_localized_cell_content(idx, r, c).unwrap_or_default();
                let style = model.get_style_for_cell(idx, r, c).ok().map(|s| self.render_style(&s));
                let empty_style = style.as_ref().map_or(true, |s| s.as_object().map_or(true, |o| o.is_empty()));
                if text.is_empty() && content.is_empty() && empty_style {
                    continue;
                }
                cells.push(json!([r, c, content, text, style]));
            }
            sheets.push(json!({
                "id": ws.sheet_id,
                "name": ws.name,
                "cells": cells,
                "layout": self.layout_json(ws.sheet_id),
                "cf": self.cf_json(ws.sheet_id),
            }));
        }
        json!({ "name": self.name(), "sheets": sheets, "extras": self.extras_json(None), "names": self.names_json() })
    }
}

impl Doc {
    /// Sum, average, count, minimum and maximum of a selection.
    pub fn stats_json(&self, sheet: SheetId, rect: &Rect) -> Value {
        use ironcalc_base::cell::CellValue;
        let Some(idx) = self.sheet_index(sheet) else { return Value::Null };
        let model = self.model();
        let Ok(ws) = model.workbook.worksheet(idx) else { return Value::Null };
        let (mut count, mut numbers, mut sum) = (0u64, 0u64, 0f64);
        let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut visit = |row: i32| {
            for (col, _) in ws.sheet_data.cells_in_row_between(row, rect.c1, rect.c2) {
                match model.get_cell_value_by_index(idx, row, col) {
                    Ok(CellValue::Number(n)) => {
                        count += 1;
                        numbers += 1;
                        sum += n;
                        min = min.min(n);
                        max = max.max(n);
                    }
                    Ok(CellValue::String(s)) if !s.is_empty() => count += 1,
                    Ok(CellValue::Boolean(_)) => count += 1,
                    _ => {}
                }
            }
        };
        if rect.height() <= 4096 {
            (rect.r1..=rect.r2).for_each(&mut visit);
        } else {
            ws.sheet_data.rows().into_iter().filter(|r| *r >= rect.r1 && *r <= rect.r2).for_each(&mut visit);
        }
        if numbers == 0 {
            return json!({"count": count, "numbers": 0});
        }
        json!({"count": count, "numbers": numbers, "sum": sum, "avg": sum / numbers as f64, "min": min, "max": max})
    }

    /// Cells whose text contains `query`: `[[sheet, row, col], …]` in reading
    /// order, at most 5000.
    pub fn find_json(&self, query: &str, sheet: Option<SheetId>, match_case: bool, whole: bool, formulas: bool, regex: bool) -> Value {
        let model = self.model();
        let needle = if match_case { query.to_string() } else { query.to_lowercase() };
        let pattern = regex.then(|| {
            let body = if whole { format!("^(?:{query})$") } else { query.to_string() };
            regex_lite::RegexBuilder::new(&body).case_insensitive(!match_case).build()
        });
        let mut out = Vec::new();
        // A pattern still being typed finds nothing.
        if needle.is_empty() || matches!(pattern, Some(Err(_))) {
            return Value::Array(out);
        }
        'sheets: for (i, ws) in model.workbook.worksheets.iter().enumerate() {
            if sheet.map_or(false, |s| s != ws.sheet_id) {
                continue;
            }
            let idx = i as u32;
            let mut rows = ws.sheet_data.rows();
            rows.sort_unstable();
            for row in rows {
                for col in ws.sheet_data.columns_in_row(row) {
                    let text = if formulas {
                        model.get_localized_cell_content(idx, row, col).unwrap_or_default()
                    } else {
                        model.get_formatted_cell_value(idx, row, col).unwrap_or_default()
                    };
                    if text.is_empty() {
                        continue;
                    }
                    let hit = match &pattern {
                        Some(Ok(pattern)) => pattern.is_match(&text),
                        _ => {
                            let hay = if match_case { text } else { text.to_lowercase() };
                            if whole { hay == needle } else { hay.contains(&needle) }
                        }
                    };
                    if hit {
                        out.push(json!([ws.sheet_id, row, col]));
                        if out.len() >= 5000 {
                            break 'sheets;
                        }
                    }
                }
            }
        }
        Value::Array(out)
    }

    /// The distinct displayed values of rows `r1..=r2` of a column, sorted,
    /// with how many cells show each: what a filter lists.
    pub fn distinct_json(&self, sheet: SheetId, col: i32, r1: i32, r2: i32) -> Value {
        let Some(idx) = self.sheet_index(sheet) else { return Value::Null };
        let model = self.model();
        let Ok(ws) = model.workbook.worksheet(idx) else { return Value::Null };
        let last = r2.min(ws.dimension().max_row);
        let mut counts: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        for row in r1..=last {
            let text = model.get_formatted_cell_value(idx, row, col).unwrap_or_default();
            *counts.entry(text).or_default() += 1;
            if counts.len() > 5000 {
                break;
            }
        }
        Value::Array(counts.into_iter().map(|(text, n)| json!([text, n])).collect())
    }
}
