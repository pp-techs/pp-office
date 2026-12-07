//! Charts: an Excel chart part read into a sheet's `chart` object, and written
//! back as one. The page draws a chart from one rectangle of its own sheet:
//! one series per column (per row with `byRow`), the names on the first row
//! (`headerRow`) and the labels in the first column (`labelCol`); with `byRow`
//! the rectangle is read across, so names are in the first column and labels on
//! the first row. A chart whose series do not fit that is left out on import,
//! silently, as the import has no report.

use ironcalc_base::cell::CellValue;
use roxmltree::{Document, Node};
use serde_json::{json, Value};

use super::{child, deep_text, escape, rect_of, text, Zip, DECLARATION, REL};
use crate::a1::{cell_name, parse_ref};
use crate::doc::Doc;
use crate::ops::{Rect, SheetId};

const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// The `r:id` of the chart a drawing anchor holds. Charts of Excel 2016
/// (waterfall, funnel, sunburst...) are another kind of part and are not found.
pub(super) fn link<'a>(anchor: Node<'a, '_>) -> Option<&'a str> {
    let chart = anchor.descendants().find(|n| n.tag_name().name() == "chart" && n.tag_name().namespace() == Some(CHART))?;
    chart.attributes().find(|a| a.name() == "id" && a.namespace() == Some(REL)).map(|a| a.value())
}

fn transpose(r: Rect) -> Rect {
    Rect { r1: r.c1, c1: r.r1, r2: r.c2, c2: r.r2 }
}

/// One series as the file gives it: where its name, labels and values are.
struct Series {
    order: i64,
    name: Option<Rect>,
    /// A name typed into the chart rather than taken from a cell.
    typed: Option<String>,
    labels: Option<Rect>,
    values: Rect,
}

/// A cell reference under `node` (`strRef`, `numRef`), which must be on `sheet`.
fn reference(node: Option<Node>, sheet: &str) -> Result<Option<Rect>, &'static str> {
    let Some(node) = node else { return Ok(None) };
    let Some(source) = node.children().find(Node::is_element) else { return Ok(None) };
    match source.tag_name().name() {
        "strRef" | "numRef" => {}
        // Several columns of labels, or values typed into the chart.
        _ => return Err("labels or values that are not one range of cells"),
    }
    let formula = child(source, "f").map(deep_text).unwrap_or_default();
    // Several areas, `(A1:A3,A5:A7)`, do not parse.
    let (name, rect) = parse_ref(formula.trim().trim_start_matches('=')).ok_or("a reference that is not one range")?;
    if name.is_some_and(|n| n.to_lowercase() != sheet.to_lowercase()) {
        return Err("data on another sheet");
    }
    Ok(Some(rect))
}

fn series(node: Node, sheet: &str, scatter: bool) -> Result<Series, &'static str> {
    let (labels, values) = if scatter { ("xVal", "yVal") } else { ("cat", "val") };
    let tx = child(node, "tx");
    let (name, typed) = match tx.and_then(|t| child(t, "strRef")) {
        Some(_) => (reference(tx, sheet)?, None),
        None => (None, tx.and_then(|t| child(t, "v")).map(deep_text)),
    };
    Ok(Series {
        order: child(node, "order").and_then(|o| o.attribute("val")?.parse().ok()).unwrap_or(0),
        name,
        typed,
        labels: reference(child(node, labels), sheet)?,
        values: reference(child(node, values), sheet)?.ok_or("a series without values")?,
    })
}

/// `(rect, headerRow, labelCol, byRow)` when the series lie as the page reads
/// them: side by side, each name just before its values, the labels just
/// before the first series.
fn layout(list: &[Series], scatter: bool) -> Option<(Rect, bool, bool, bool)> {
    [false, true].into_iter().find_map(|by_row| {
        // Worked out as if the series ran down columns.
        let turn = |r: Rect| if by_row { transpose(r) } else { r };
        let first = turn(list.first()?.values);
        let n = list.len() as i32;
        let side_by_side = list.iter().enumerate().all(|(k, s)| {
            let v = turn(s.values);
            v.width() == 1 && v.r1 == first.r1 && v.r2 == first.r2 && v.c1 == first.c1 + k as i32
        });
        if !side_by_side {
            return None;
        }
        let before = Rect { r1: first.r1, c1: first.c1 - 1, r2: first.r2, c2: first.c1 - 1 };
        let labels = match list[0].labels {
            None if list.iter().all(|s| s.labels.is_none()) => false,
            Some(l) if turn(l) == before && list.iter().all(|s| s.labels == Some(l)) => true,
            _ => return None,
        };
        // The page takes the first column as x.
        if scatter && !labels {
            return None;
        }
        let header = if list.iter().all(|s| s.name.is_none()) {
            false
        } else if list.iter().enumerate().all(|(k, s)| s.name.map(turn) == Some(Rect::cell(first.r1 - 1, first.c1 + k as i32))) {
            true
        } else {
            return None;
        };
        let rect = Rect { r1: first.r1 - i32::from(header), c1: first.c1 - i32::from(labels), r2: first.r2, c2: first.c1 + n - 1 };
        Some((turn(rect), header, labels && !scatter, by_row)).filter(|(r, ..)| r.is_valid())
    })
}

/// The text of a cell of `sheet`.
fn cell_text(book: &Doc, sheet: SheetId, row: i32, col: i32) -> String {
    let Some(idx) = book.sheet_index(sheet) else { return String::new() };
    book.model().get_formatted_cell_value(idx, row, col).unwrap_or_default()
}

/// Paragraphs of rich text, joined: the page's title is one line.
fn rich_text(node: Node) -> String {
    let lines: Vec<String> = node
        .descendants()
        .filter(|n| n.tag_name().name() == "p" && n.tag_name().namespace() == Some(DRAWING))
        .map(|p| p.descendants().filter(|n| n.tag_name().name() == "t").map(deep_text).collect::<String>())
        .filter(|l| !l.trim().is_empty())
        .collect();
    lines.join(" ").trim().to_string()
}

/// The title Excel shows: its own text, a cell, or, left to Excel, the name
/// of the only series.
fn title(chart: Node, list: &[Series], book: &Doc, sheet: SheetId) -> String {
    let only = || match list {
        [s] => s.name.map(|r| cell_text(book, sheet, r.r1, r.c1)).or_else(|| s.typed.clone()).unwrap_or_default(),
        _ => String::new(),
    };
    let Some(title) = child(chart, "title") else {
        let deleted = matches!(child(chart, "autoTitleDeleted").and_then(|n| n.attribute("val")), Some("1" | "true"));
        return if deleted { String::new() } else { only() };
    };
    let Some(tx) = child(title, "tx") else { return only() };
    if let Some(rich) = child(tx, "rich") {
        return rich_text(rich);
    }
    // A cell, on any sheet; else what the file last showed.
    let formula = child(tx, "strRef").and_then(|r| child(r, "f")).map(deep_text).unwrap_or_default();
    let cell = parse_ref(formula.trim().trim_start_matches('=')).and_then(|(name, r)| {
        let at = match name {
            Some(n) => book.sheet_id_by_name(&n)?,
            None => sheet,
        };
        Some(cell_text(book, at, r.r1, r.c1))
    });
    cell.unwrap_or_else(|| tx.descendants().filter(|n| n.tag_name().name() == "v").map(deep_text).collect())
}

/// A chart part as the page's chart, without where it is; `Err` says why it
/// cannot be carried.
pub(super) fn read(zip: &mut Zip, part: &str, book: &Doc, sheet: SheetId) -> Result<Value, &'static str> {
    let name = book
        .sheet_index(sheet)
        .and_then(|idx| book.model().workbook.worksheet(idx).ok().map(|ws| ws.name.clone()))
        .ok_or("no sheet")?;
    let xml = text(zip, part).ok_or("an unreadable part")?;
    let parsed = Document::parse(&xml).map_err(|_| "an unreadable part")?;
    let chart = child(parsed.root_element(), "chart").ok_or("no chart")?;
    let plot = child(chart, "plotArea").ok_or("no plot area")?;
    let groups: Vec<Node> = plot.children().filter(|n| n.is_element() && n.tag_name().name().ends_with("Chart")).collect();
    // A combo chart, or a second axis.
    let [group] = groups[..] else { return Err("several chart types or axes") };
    let val = |name: &str| child(group, name).and_then(|n| n.attribute("val"));
    let kind = match group.tag_name().name() {
        "barChart" | "bar3DChart" if val("barDir") == Some("bar") => "bar",
        "barChart" | "bar3DChart" => "column",
        "lineChart" | "line3DChart" => "line",
        "areaChart" | "area3DChart" => "area",
        "pieChart" | "pie3DChart" => "pie",
        "doughnutChart" => "doughnut",
        "scatterChart" => "scatter",
        // Radar, bubble, stock, surface, bar of pie.
        _ => return Err("a type the page does not draw"),
    };
    let scatter = kind == "scatter";
    let mut list = group
        .children()
        .filter(|n| n.tag_name().name() == "ser")
        .map(|s| series(s, &name, scatter))
        .collect::<Result<Vec<Series>, _>>()?;
    list.sort_by_key(|s| s.order);
    let (rect, header, labels, by_row) = layout(&list, scatter).ok_or("series that are not side by side in one range")?;
    // Percentages are drawn as plain stacks.
    let stacked = matches!(val("grouping"), Some("stacked" | "percentStacked"));
    let mut value = json!({
        "type": kind,
        "rect": rect,
        "title": title(chart, &list, book, sheet),
        "headerRow": header,
        "labelCol": labels,
        "stacked": stacked,
    });
    if by_row {
        value["byRow"] = json!(true);
    }
    Ok(value)
}

// ---- writing ----

/// `'Sheet'!$A$1:$A$5`.
fn absolute(sheet: &str, r: Rect) -> String {
    let at = |row: i32, col: i32| {
        let name = cell_name(row, col);
        let split = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
        format!("${}${}", &name[..split], &name[split..])
    };
    let range = if r.r1 == r.r2 && r.c1 == r.c2 { at(r.r1, r.c1) } else { format!("{}:{}", at(r.r1, r.c1), at(r.r2, r.c2)) };
    format!("'{}'!{range}", sheet.replace('\'', "''"))
}

/// The cells of `r`, one row or column, in order.
fn cells(r: Rect) -> impl Iterator<Item = (i32, i32)> {
    (r.r1..=r.r2).flat_map(move |row| (r.c1..=r.c2).map(move |col| (row, col)))
}

/// A reference with the values it last showed, which some programs need.
fn text_ref(book: &Doc, sheet: SheetId, name: &str, r: Rect) -> String {
    let points: String = cells(r)
        .enumerate()
        .map(|(i, (row, col))| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", escape(&cell_text(book, sheet, row, col))))
        .collect();
    let count = cells(r).count();
    format!("<c:strRef><c:f>{}</c:f><c:strCache><c:ptCount val=\"{count}\"/>{points}</c:strCache></c:strRef>", escape(&absolute(name, r)))
}

fn number_ref(book: &Doc, idx: u32, name: &str, r: Rect) -> String {
    let model = book.model();
    let points: String = cells(r)
        .enumerate()
        .filter_map(|(i, (row, col))| match model.get_cell_value_by_index(idx, row, col) {
            Ok(CellValue::Number(n)) if n.is_finite() => Some(format!("<c:pt idx=\"{i}\"><c:v>{n}</c:v></c:pt>")),
            _ => None,
        })
        .collect();
    let count = cells(r).count();
    format!(
        "<c:numRef><c:f>{}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{count}\"/>{points}</c:numCache></c:numRef>",
        escape(&absolute(name, r))
    )
}

fn axis_ids() -> &'static str {
    "<c:axId val=\"500000001\"/><c:axId val=\"500000002\"/>"
}

/// The axes of a chart that has them: categories (or x) and values.
fn axes(kind: &str) -> String {
    let common = "<c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/>";
    let ticks = "<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/>";
    let (across, up) = if kind == "bar" { ("l", "b") } else { ("b", "l") };
    let first = if kind == "scatter" {
        format!("<c:valAx><c:axId val=\"500000001\"/>{common}<c:axPos val=\"b\"/>{ticks}<c:crossAx val=\"500000002\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"midCat\"/></c:valAx>")
    } else {
        format!(
            "<c:catAx><c:axId val=\"500000001\"/>{common}<c:axPos val=\"{across}\"/>{ticks}<c:crossAx val=\"500000002\"/><c:crosses val=\"autoZero\"/>\
             <c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>"
        )
    };
    let between = if kind == "scatter" { "midCat" } else { "between" };
    format!(
        "{first}<c:valAx><c:axId val=\"500000002\"/>{common}<c:axPos val=\"{up}\"/><c:majorGridlines/>{ticks}<c:crossAx val=\"500000001\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"{between}\"/></c:valAx>"
    )
}

/// The chart part for a page's chart; `None` when it has nothing to draw.
pub(super) fn write(book: &Doc, sheet: SheetId, value: &Value) -> Option<String> {
    let idx = book.sheet_index(sheet)?;
    let ws = book.model().workbook.worksheet(idx).ok()?;
    let name = ws.name.clone();
    let dim = ws.dimension();
    let flag = |key: &str| value.get(key).and_then(Value::as_bool).unwrap_or(false);
    let kind = value.get("type").and_then(Value::as_str)?;
    let (header, labels, stacked, by_row) = (flag("headerRow"), flag("labelCol"), flag("stacked"), flag("byRow"));
    let scatter = kind == "scatter";
    // As far as the page draws: up to the sheet's last row and column.
    let mut rect = rect_of(value)?;
    rect.r2 = rect.r2.min(dim.max_row.max(rect.r1));
    rect.c2 = rect.c2.min(dim.max_column.max(rect.c1));
    // Worked out as if the series ran down columns, turned back to write.
    let turn = |r: Rect| if by_row { transpose(r) } else { r };
    let r = turn(rect);
    let first = r.r1 + i32::from(header);
    let data = r.c1 + i32::from(labels || scatter);
    if first > r.r2 || data > r.c2 {
        return None;
    }
    let label_range = turn(Rect { r1: first, c1: r.c1, r2: r.r2, c2: r.c1 });
    let mut list = String::new();
    for (k, col) in (data..=r.c2).enumerate() {
        let tx = if header { format!("<c:tx>{}</c:tx>", text_ref(book, sheet, &name, turn(Rect::cell(r.r1, col)))) } else { String::new() };
        let values = number_ref(book, idx, &name, turn(Rect { r1: first, c1: col, r2: r.r2, c2: col }));
        let body = if scatter {
            // Points only, as the page draws them; x as numbers unless some are text.
            let numeric = cells(label_range).all(|(row, c)| !matches!(book.model().get_cell_value_by_index(idx, row, c), Ok(CellValue::String(_))));
            let xs = if numeric { number_ref(book, idx, &name, label_range) } else { text_ref(book, sheet, &name, label_range) };
            format!("<c:spPr><a:ln w=\"19050\"><a:noFill/></a:ln></c:spPr><c:xVal>{xs}</c:xVal><c:yVal>{values}</c:yVal><c:smooth val=\"0\"/>")
        } else {
            let cat = if labels { format!("<c:cat>{}</c:cat>", text_ref(book, sheet, &name, label_range)) } else { String::new() };
            let smooth = if kind == "line" { "<c:smooth val=\"0\"/>" } else { "" };
            format!("{cat}<c:val>{values}</c:val>{smooth}")
        };
        list.push_str(&format!("<c:ser><c:idx val=\"{k}\"/><c:order val=\"{k}\"/>{tx}{body}</c:ser>"));
    }
    let grouping = |plain: &str| if stacked { "stacked".to_string() } else { plain.to_string() };
    let group = match kind {
        "column" | "bar" => {
            let dir = if kind == "bar" { "bar" } else { "col" };
            let overlap = if stacked { "<c:overlap val=\"100\"/>" } else { "" };
            format!(
                "<c:barChart><c:barDir val=\"{dir}\"/><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>{list}<c:gapWidth val=\"150\"/>{overlap}{}</c:barChart>",
                grouping("clustered"),
                axis_ids()
            )
        }
        "line" => format!("<c:lineChart><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>{list}<c:marker val=\"1\"/>{}</c:lineChart>", grouping("standard"), axis_ids()),
        "area" => format!("<c:areaChart><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>{list}{}</c:areaChart>", grouping("standard"), axis_ids()),
        "pie" => format!("<c:pieChart><c:varyColors val=\"1\"/>{list}<c:firstSliceAng val=\"0\"/></c:pieChart>"),
        "doughnut" => format!("<c:doughnutChart><c:varyColors val=\"1\"/>{list}<c:firstSliceAng val=\"0\"/><c:holeSize val=\"50\"/></c:doughnutChart>"),
        "scatter" => format!("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>{list}{}</c:scatterChart>", axis_ids()),
        _ => return None,
    };
    let round = matches!(kind, "pie" | "doughnut");
    let axes = if round { String::new() } else { axes(kind) };
    let words = value.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let title = if words.is_empty() {
        "<c:autoTitleDeleted val=\"1\"/>".to_string()
    } else {
        format!(
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr><a:r><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>",
            escape(words)
        )
    };
    // Where the page puts its legend, and when.
    let several = r.c2 > data || header;
    let legend = match (round, several) {
        (true, _) => "<c:legend><c:legendPos val=\"r\"/><c:overlay val=\"0\"/></c:legend>",
        (false, true) => "<c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/></c:legend>",
        (false, false) => "",
    };
    Some(format!(
        "{DECLARATION}<c:chartSpace xmlns:c=\"{CHART}\" xmlns:a=\"{DRAWING}\" xmlns:r=\"{REL}\"><c:roundedCorners val=\"0\"/>\
         <c:chart>{title}<c:plotArea><c:layout/>{group}{axes}</c:plotArea>{legend}<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_absolute_and_quoted() {
        assert_eq!(absolute("It's", Rect { r1: 2, c1: 1, r2: 5, c2: 1 }), "'It''s'!$A$2:$A$5");
        assert_eq!(absolute("S", Rect::cell(1, 28)), "'S'!$AB$1");
    }
}
