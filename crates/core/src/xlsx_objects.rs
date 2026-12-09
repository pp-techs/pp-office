//! What an `.xlsx` holds beside cells, which the library neither reads into the
//! workbook nor writes back: pictures, charts, comments, data validation, the
//! filter, tables. Also the formatting of parts of a cell's text. In a workbook
//! these are the `image`, `chart`, `comment`, `validation`, `filter`, `table`
//! and `rich` objects of a sheet.

mod charts;

use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read, Write};

use base64::Engine;
use roxmltree::{Document, Node};
use serde_json::{json, Value};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::a1::{cell_name, col_name, parse_rect};
use crate::doc::Doc;
use crate::ops::{Rect, SheetId, MAX_COL, MAX_ROW};

/// How deep elements may nest in a part we read. Word and Excel nest a table
/// or a group a few levels, never a hundred. `roxmltree` recurses once per
/// level, so a file nesting thousands runs a server thread out of stack, which
/// aborts the whole process; a part nested deeper than this is not read.
const MAX_DEPTH: usize = 128;

/// The deepest nesting of start tags in `xml`, counted without building a tree.
fn nesting(xml: &str) -> usize {
    let b = xml.as_bytes();
    let (mut i, mut depth, mut deepest) = (0, 0usize, 0usize);
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &xml[i..];
        // Comments, CDATA and instructions may hold a `<` or `>`; skip them whole.
        let skip = if rest.starts_with("<!--") {
            rest.find("-->").map(|n| n + 3)
        } else if rest.starts_with("<![CDATA[") {
            rest.find("]]>").map(|n| n + 3)
        } else if rest.starts_with("<?") {
            rest.find("?>").map(|n| n + 2)
        } else {
            None
        };
        if let Some(n) = skip {
            i += n;
            continue;
        }
        // A tag ends at the first `>` outside the quotes of its attributes.
        let mut quote = 0u8;
        let mut j = i + 1;
        while j < b.len() {
            match (quote, b[j]) {
                (0, b'"' | b'\'') => quote = b[j],
                (0, b'>') => break,
                (q, c) if q != 0 && c == q => quote = 0,
                _ => {}
            }
            j += 1;
        }
        if rest.starts_with("</") {
            depth = depth.saturating_sub(1);
        } else if !rest.starts_with("<!") && !(j > 0 && b.get(j - 1) == Some(&b'/')) {
            depth += 1;
            deepest = deepest.max(depth);
        }
        i = j + 1;
    }
    deepest
}

/// `Document::parse`, refusing a part nested too deeply to read safely.
pub(crate) fn parse_shallow(xml: &str) -> Option<Document<'_>> {
    if nesting(xml) > MAX_DEPTH {
        return None;
    }
    Document::parse(xml).ok()
}


/// English Metric Units per screen pixel at 96 dpi.
const EMU: f64 = 9525.0;
/// Pictures are kept inside the workbook, so each one and their sum are bounded.
const MAX_IMAGE: u64 = 8 << 20;
const MAX_ALL: u64 = 40 << 20;
const MAX_XML: u64 = 32 << 20;
/// A page reads every object on each change, so a file cannot bring any number.
const MAX_OBJECTS: usize = 5000;
/// What Excel takes between the quotes of a typed-out list.
const MAX_INLINE_LIST: usize = 255;
/// Excel's day number of 1970-01-01.
const UNIX_EPOCH_SERIAL: i64 = 25569;

type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;

fn read(zip: &mut Zip, path: &str, limit: u64) -> Option<Vec<u8>> {
    let file = zip.by_name(path).ok()?;
    let mut out = Vec::new();
    // The size an archive claims is not trusted: the read itself is bounded.
    file.take(limit + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= limit).then_some(out)
}

fn text(zip: &mut Zip, path: &str) -> Option<String> {
    String::from_utf8(read(zip, path, MAX_XML)?).ok()
}

/// A relationship target, relative to the part that names it.
fn resolve(part: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_string();
    }
    let mut path: Vec<&str> = part.split('/').collect();
    path.pop();
    for piece in target.split('/') {
        match piece {
            ".." => {
                path.pop();
            }
            "." | "" => {}
            p => path.push(p),
        }
    }
    path.join("/")
}

/// `id -> (type, target path)` for one part.
fn relationships(zip: &mut Zip, part: &str) -> HashMap<String, (String, String)> {
    let (dir, name) = part.rsplit_once('/').unwrap_or(("", part));
    let Some(xml) = text(zip, &format!("{dir}/_rels/{name}.rels")) else { return HashMap::new() };
    let Some(doc) = parse_shallow(&xml) else { return HashMap::new() };
    doc.descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
        .filter(|n| n.attribute("TargetMode") != Some("External"))
        .filter_map(|n| {
            let target = resolve(part, n.attribute("Target")?);
            Some((n.attribute("Id")?.to_string(), (n.attribute("Type")?.to_string(), target)))
        })
        .collect()
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| c.tag_name().name() == name)
}

fn number(node: Option<Node>, name: &str) -> f64 {
    node.and_then(|n| child(n, name)).and_then(|n| n.text()).and_then(|t| t.trim().parse().ok()).unwrap_or(0.0)
}

fn attr(node: Option<Node>, name: &str) -> f64 {
    node.and_then(|n| n.attribute(name)).and_then(|t| t.parse().ok()).unwrap_or(0.0)
}

/// `<from>`/`<to>`: a 0-based cell and an offset into it, as 1-based and pixels.
fn marker(node: Option<Node>) -> (i32, i32, f64, f64) {
    (
        number(node, "row") as i32 + 1,
        number(node, "col") as i32 + 1,
        number(node, "colOff") / EMU,
        number(node, "rowOff") / EMU,
    )
}

fn mime(path: &str, bytes: &[u8]) -> Option<&'static str> {
    // What a browser can show. EMF, WMF and TIFF are not among them.
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else if path.ends_with(".svg") {
        Some("image/svg+xml")
    } else {
        None
    }
}

/// `(sheet name, part path)` for each worksheet.
fn sheets(zip: &mut Zip) -> Vec<(String, String)> {
    let rels = relationships(zip, "xl/workbook.xml");
    let Some(xml) = text(zip, "xl/workbook.xml") else { return Vec::new() };
    let Some(doc) = parse_shallow(&xml) else { return Vec::new() };
    doc.descendants()
        .filter(|n| n.tag_name().name() == "sheet")
        .filter_map(|n| {
            let rid = n.attributes().find(|a| a.name() == "id" && a.namespace().is_some())?.value();
            Some((n.attribute("name")?.to_string(), rels.get(rid)?.1.clone()))
        })
        .collect()
}

/// Reads the objects of every sheet into `book`. One that cannot be read is
/// left out rather than failing the whole file.
pub(crate) fn import(bytes: &[u8], book: &mut Doc) {
    let Ok(mut zip) = ZipArchive::new(Cursor::new(bytes)) else { return };
    let mut found = Found { total: 0, count: 0 };
    let persons = persons(&mut zip);
    let strings = rich_strings(&mut zip);
    for (name, part) in sheets(&mut zip) {
        let Some(sheet) = book.sheet_id_by_name(&name) else { continue };
        let rels = relationships(&mut zip, &part);
        let targets = |suffix: &str| -> Vec<String> {
            let mut list: Vec<String> = rels.values().filter(|(kind, _)| kind.ends_with(suffix)).map(|(_, t)| t.clone()).collect();
            list.sort();
            list
        };
        for drawing in targets("/drawing") {
            import_drawing(&mut zip, &drawing, book, sheet, &mut found);
        }
        let mut threaded = BTreeSet::new();
        for part in targets("/threadedComment") {
            if let Some(xml) = text(&mut zip, &part) {
                import_threads(&xml, &persons, book, sheet, &mut found, &mut threaded);
            }
        }
        // A note on a cell with a thread is that thread, for older programs.
        for comments in targets("/comments") {
            if let Some(xml) = text(&mut zip, &comments) {
                import_comments(&xml, book, sheet, &mut found, &threaded);
            }
        }
        for table in targets("/table") {
            if let Some(xml) = text(&mut zip, &table) {
                import_table(&xml, book, sheet, &mut found);
            }
        }
        let Some(xml) = text(&mut zip, &part) else { continue };
        import_rich(&xml, &strings, book, sheet, &mut found);
        // Most sheets have neither, and their XML can be large.
        if !xml.contains("dataValidation") && !xml.contains("autoFilter") {
            continue;
        }
        let Some(parsed) = parse_shallow(&xml) else { continue };
        import_validations(&parsed, book, sheet, &mut found);
        import_filter(&parsed, book, sheet, &mut found);
    }
}

struct Found {
    /// Bytes of pictures taken so far.
    total: u64,
    /// Objects added so far; also what names them.
    count: usize,
}

impl Found {
    fn add(&mut self, book: &mut Doc, sheet: SheetId, kind: &str, value: Value) {
        if self.count < MAX_OBJECTS {
            self.count += 1;
            book.extras.set(sheet, kind, &format!("xlsx{}", self.count), Some(value));
        }
    }
}

/// Pictures and charts of one drawing part.
fn import_drawing(zip: &mut Zip, drawing: &str, book: &mut Doc, sheet: u32, found: &mut Found) {
    let links = relationships(zip, drawing);
    let Some(xml) = text(zip, drawing) else { return };
    let Some(parsed) = parse_shallow(&xml) else { return };
    for anchor in parsed.root_element().children() {
        if !matches!(anchor.tag_name().name(), "oneCellAnchor" | "twoCellAnchor" | "absoluteAnchor") {
            continue;
        }
        let picture = anchor
            .descendants()
            .find(|n| n.tag_name().name() == "blip")
            .and_then(|b| b.attributes().find(|a| a.name() == "embed"))
            .map(|a| a.value());
        let (kind, mut value) = if let Some(rid) = picture {
            let Some((_, media)) = links.get(rid) else { continue };
            let Some(data) = read(zip, media, MAX_IMAGE) else { continue };
            let Some(mime) = mime(media, &data) else { continue };
            if found.total + data.len() as u64 > MAX_ALL {
                continue;
            }
            found.total += data.len() as u64;
            ("image", json!({"src": format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&data))}))
        } else if let Some((_, part)) = charts::link(anchor).and_then(|rid| links.get(rid)) {
            // One the page cannot draw as Excel did is left out; see `charts`.
            let Ok(chart) = charts::read(zip, part, book, sheet) else { continue };
            ("chart", chart)
        } else {
            continue;
        };
        let (row, col, mut dx, mut dy, mut w, mut h) = place(anchor, book, sheet);
        if kind == "image" {
            (dx, dy, w, h) = fill_rect(anchor, (dx, dy, w, h));
        }
        value["anchor"] = json!({"r": row, "c": col});
        for (key, n) in [("dx", dx), ("dy", dy), ("w", w), ("h", h)] {
            value[key] = json!(n.round());
        }
        found.add(book, sheet, kind, value);
    }
}

/// A picture drawn inside its anchor's box, as `<a:stretch><a:fillRect l t r b/>`
/// says: each side moved in by thousandths of a percent of the box (out when
/// negative). Generators keep a logo's shape this way in a box of cells.
fn fill_rect(anchor: Node, (dx, dy, w, h): (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let Some(rect) = anchor.descendants().find(|n| n.tag_name().name() == "fillRect") else { return (dx, dy, w, h) };
    let side = |name: &str| rect.attribute(name).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 100_000.0;
    let (l, t, r, b) = (side("l"), side("t"), side("r"), side("b"));
    let (nw, nh) = (w * (1.0 - l - r), h * (1.0 - t - b));
    if nw < 1.0 || nh < 1.0 {
        return (dx, dy, w, h);
    }
    (dx + w * l, dy + h * t, nw, nh)
}

/// Where an anchor puts what it holds: the cell, the offset into it and the
/// size, in pixels.
fn place(anchor: Node, book: &Doc, sheet: u32) -> (i32, i32, f64, f64, f64, f64) {
    let (row, col, dx, dy) = marker(child(anchor, "from"));
    // The object's own size, used when the anchor gives none.
    let own = anchor
        .descendants()
        .find(|n| n.tag_name().name() == "xfrm")
        .and_then(|x| child(x, "ext"));
    let (row, col, dx, dy, w, h) = match anchor.tag_name().name() {
        "twoCellAnchor" => {
            let (row2, col2, dx2, dy2) = marker(child(anchor, "to"));
            let (w, h) = span(book, sheet, (row, col, dx, dy), (row2, col2, dx2, dy2));
            (row, col, dx, dy, w, h)
        }
        "oneCellAnchor" => {
            let ext = child(anchor, "ext");
            (row, col, dx, dy, attr(ext, "cx") / EMU, attr(ext, "cy") / EMU)
        }
        _ => {
            let pos = child(anchor, "pos");
            let ext = child(anchor, "ext");
            (1, 1, attr(pos, "x") / EMU, attr(pos, "y") / EMU, attr(ext, "cx") / EMU, attr(ext, "cy") / EMU)
        }
    };
    let w = if w >= 1.0 { w } else { (attr(own, "cx") / EMU).max(100.0) };
    let h = if h >= 1.0 { h } else { (attr(own, "cy") / EMU).max(100.0) };
    (row, col, dx, dy, w, h)
}

/// The size in pixels between two markers, from the sheet's own rows and columns.
fn span(book: &Doc, sheet: u32, from: (i32, i32, f64, f64), to: (i32, i32, f64, f64)) -> (f64, f64) {
    let Some(idx) = book.sheet_index(sheet) else { return (0.0, 0.0) };
    let model = book.model();
    let w: f64 = (from.1..to.1.min(from.1 + 2000)).map(|c| model.get_column_width(idx, c).unwrap_or(0.0)).sum();
    let h: f64 = (from.0..to.0.min(from.0 + 20000)).map(|r| model.get_row_height(idx, r).unwrap_or(0.0)).sum();
    (w - from.2 + to.2, h - from.3 + to.3)
}

// ---- comments ----

/// All the text under a node, runs joined.
fn deep_text(node: Node) -> String {
    node.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect()
}

/// `id -> name` of the people threaded comments are written by.
fn persons(zip: &mut Zip) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let parts: Vec<String> = relationships(zip, "xl/workbook.xml").into_values().filter(|(kind, _)| kind.ends_with("/person")).map(|(_, t)| t).collect();
    for part in parts {
        let Some(xml) = text(zip, &part) else { continue };
        let Some(parsed) = parse_shallow(&xml) else { continue };
        for p in parsed.descendants().filter(|n| n.tag_name().name() == "person") {
            if let (Some(id), Some(name)) = (p.attribute("id"), p.attribute("displayName")) {
                out.insert(id.to_string(), name.to_string());
            }
        }
    }
    out
}

/// Threaded comments: a message without `parentId` starts a thread.
fn import_threads(xml: &str, persons: &HashMap<String, String>, book: &mut Doc, sheet: SheetId, found: &mut Found, cells: &mut BTreeSet<(i32, i32)>) {
    let Some(parsed) = parse_shallow(xml) else { return };
    // `(id, cell, messages, resolved)` in the order the threads start.
    let mut threads: Vec<(&str, (i32, i32), Vec<Value>, bool)> = Vec::new();
    for c in parsed.descendants().filter(|n| n.tag_name().name() == "threadedComment").take(MAX_OBJECTS) {
        let words = child(c, "text").map(deep_text).unwrap_or_default().replace("\r\n", "\n");
        let author = c.attribute("personId").and_then(|p| persons.get(p)).map(String::as_str).unwrap_or("");
        let item = json!({"author": author, "text": words.trim(), "ts": c.attribute("dT").map_or(0, millis)});
        match c.attribute("parentId") {
            Some(parent) => {
                if let Some(thread) = threads.iter_mut().find(|t| t.0 == parent) {
                    thread.2.push(item);
                }
            }
            None => {
                let (Some(id), Some(at)) = (c.attribute("id"), c.attribute("ref").and_then(parse_rect)) else { continue };
                threads.push((id, (at.r1, at.c1), vec![item], c.attribute("done") == Some("1")));
            }
        }
    }
    for (_, (r, c), items, resolved) in threads {
        cells.insert((r, c));
        let mut value = json!({"anchor": {"r": r, "c": c}, "items": items});
        if resolved {
            value["resolved"] = json!(true);
        }
        found.add(book, sheet, "comment", value);
    }
}

/// Milliseconds since 1970 of `2026-12-03T10:00:00.00`; 0 when unreadable.
fn millis(text: &str) -> i64 {
    let part = |from: usize, to: usize| text.get(from..to).and_then(|p| p.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (part(0, 4), part(5, 7), part(8, 10)) else { return 0 };
    let time = part(11, 13).unwrap_or(0) * 3600 + part(14, 16).unwrap_or(0) * 60 + part(17, 19).unwrap_or(0);
    (days(y, m, d) * 86400 + time) * 1000
}

fn date_time(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (y, m, d) = civil(secs.div_euclid(86400));
    let rest = secs.rem_euclid(86400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.00", rest / 3600, rest % 3600 / 60, rest % 60)
}

fn import_comments(xml: &str, book: &mut Doc, sheet: SheetId, found: &mut Found, threaded: &BTreeSet<(i32, i32)>) {
    let Some(parsed) = parse_shallow(xml) else { return };
    let authors: Vec<String> = parsed.descendants().filter(|n| n.tag_name().name() == "author").map(deep_text).collect();
    for comment in parsed.descendants().filter(|n| n.tag_name().name() == "comment") {
        let Some(at) = comment.attribute("ref").and_then(parse_rect) else { continue };
        let Some(body) = child(comment, "text") else { continue };
        let words: String = body.descendants().filter(|n| n.tag_name().name() == "t").map(deep_text).collect();
        let words = words.replace("_x000D_", "").replace("\r\n", "\n");
        let words = words.trim();
        if words.is_empty() || threaded.contains(&(at.r1, at.c1)) {
            continue;
        }
        let author = comment
            .attribute("authorId")
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| authors.get(i))
            .map(String::as_str)
            .unwrap_or("");
        // The file does not say when it was written.
        found.add(book, sheet, "comment", json!({"anchor": {"r": at.r1, "c": at.c1}, "items": [{"author": author, "text": words, "ts": 0}]}));
    }
}

// ---- formatting inside a cell ----

/// One run of a rich string: its text and its font as the file gives it.
struct Run {
    text: String,
    b: bool,
    i: bool,
    u: bool,
    st: bool,
    fc: Option<String>,
    sz: Option<f64>,
    name: Option<String>,
}

fn run(node: Node) -> Run {
    let props = child(node, "rPr");
    let prop = |name: &str| props.and_then(|p| child(p, name));
    let on = |name: &str| prop(name).is_some_and(|n| !matches!(n.attribute("val"), Some("0" | "false" | "none")));
    let text = child(node, "t").map(deep_text).unwrap_or_default().replace("_x000D_", "").replace("\r\n", "\n");
    // Theme and indexed colours are left to the cell's own colour.
    let fc = prop("color")
        .and_then(|c| c.attribute("rgb"))
        .filter(|c| c.len() == 8 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|c| format!("#{}", c[2..].to_ascii_uppercase()));
    Run {
        text,
        b: on("b"),
        i: on("i"),
        u: on("u"),
        st: on("strike"),
        fc,
        sz: prop("sz").and_then(|n| n.attribute("val")?.parse().ok()),
        name: prop("rFont").and_then(|n| n.attribute("val")).map(str::to_string),
    }
}

/// The shared strings formatted in parts, by their index.
fn rich_strings(zip: &mut Zip) -> HashMap<usize, Vec<Run>> {
    let Some(xml) = text(zip, "xl/sharedStrings.xml") else { return HashMap::new() };
    if !xml.contains("rPr") {
        return HashMap::new();
    }
    let Some(parsed) = parse_shallow(&xml) else { return HashMap::new() };
    parsed
        .root_element()
        .children()
        .filter(|n| n.tag_name().name() == "si")
        .enumerate()
        .filter_map(|(index, si)| Some((index, parts(si)?)))
        .collect()
}

/// The runs of a string (`<si>`, or a cell's inline `<is>`) when they look
/// different; one look throughout is the cell's style, not formatting of a part.
fn parts(string: Node) -> Option<Vec<Run>> {
    let runs: Vec<Run> = string.children().filter(|n| n.tag_name().name() == "r").map(run).filter(|r| !r.text.is_empty()).collect();
    let look = |r: &Run| (r.b, r.i, r.u, r.st, r.fc.clone(), r.sz.map(f64::to_bits), r.name.clone());
    runs.windows(2).any(|w| look(&w[0]) != look(&w[1])).then_some(runs)
}

/// Keeps, for each such cell, what each run says differently from the cell, so
/// formatting the whole cell later still shows where the runs are silent. The
/// object holds the text it belongs to; once the cell says something else it
/// no longer applies.
fn import_rich(xml: &str, strings: &HashMap<usize, Vec<Run>>, book: &mut Doc, sheet: SheetId, found: &mut Found) {
    // Strings in the sheet itself (`inlineStr`), as some generators write them.
    if strings.is_empty() && !(xml.contains("inlineStr") && xml.contains("rPr")) {
        return;
    }
    let Some(parsed) = parse_shallow(xml) else { return };
    let Some(idx) = book.sheet_index(sheet) else { return };
    for cell in parsed.descendants().filter(|n| n.tag_name().name() == "c") {
        let inline;
        let runs = match cell.attribute("t") {
            Some("s") => child(cell, "v").and_then(|v| v.text()?.trim().parse::<usize>().ok()).and_then(|i| strings.get(&i)),
            Some("inlineStr") => {
                inline = child(cell, "is").and_then(parts);
                inline.as_ref()
            }
            _ => None,
        };
        let Some(runs) = runs else { continue };
        let Some(at) = cell.attribute("r").and_then(parse_rect) else { continue };
        let Ok(style) = book.model().get_style_for_cell(idx, at.r1, at.c1) else { continue };
        let font = style.font;
        let list: Vec<Value> = runs
            .iter()
            .map(|r| {
                let mut v = json!({"t": r.text});
                for (key, run, cell) in [("b", r.b, font.b), ("i", r.i, font.i), ("u", r.u, font.u), ("st", r.st, font.strike)] {
                    if run != cell {
                        v[key] = json!(run);
                    }
                }
                if let Some(fc) = &r.fc {
                    v["fc"] = json!(fc);
                }
                if let Some(sz) = r.sz.filter(|sz| (1.0..=409.0).contains(sz) && *sz != f64::from(font.sz)) {
                    v["sz"] = json!(sz);
                }
                if let Some(name) = r.name.as_ref().filter(|n| **n != font.name) {
                    v["fn"] = json!(name);
                }
                v
            })
            .collect();
        let words: String = runs.iter().map(|r| r.text.as_str()).collect();
        found.add(book, sheet, "rich", json!({"rect": Rect::cell(at.r1, at.c1), "text": words, "runs": list}));
    }
}

/// The rich strings to add after the `first` shared strings the library wrote.
struct Rich {
    first: usize,
    added: Vec<String>,
}

/// Points those cells at rich strings, where they still hold the text their
/// runs were made for.
fn write_rich(book: &Doc, sheet: SheetId, xml: &mut String, strings: &mut Rich) {
    let Some(idx) = book.sheet_index(sheet) else { return };
    let model = book.model();
    let mut cells: HashMap<String, (Rect, &Vec<Value>)> = HashMap::new();
    for value in objects(book, sheet, "rich") {
        let (Some(rect), Some(words), Some(runs)) = (rect_of(value), value.get("text").and_then(Value::as_str), value.get("runs").and_then(Value::as_array)) else { continue };
        if model.get_formatted_cell_value(idx, rect.r1, rect.c1).ok().as_deref() == Some(words) {
            cells.insert(cell_name(rect.r1, rect.c1), (rect, runs));
        }
    }
    if cells.is_empty() {
        return;
    }
    let Some(parsed) = parse_shallow(xml) else { return };
    let mut edits = Vec::new();
    for node in parsed.descendants().filter(|n| n.tag_name().name() == "c") {
        let Some((name, (rect, runs))) = node.attribute("r").and_then(|r| Some((r, cells.get(r)?))) else { continue };
        if child(node, "f").is_some() || node.attribute("t") != Some("s") {
            continue;
        }
        let Ok(style) = model.get_style_for_cell(idx, rect.r1, rect.c1) else { continue };
        let font = style.font;
        let mut out = String::new();
        for r in runs.iter() {
            let flag = |key: &str, cell: bool| r.get(key).and_then(Value::as_bool).unwrap_or(cell);
            let mut props = String::new();
            for (key, tag, cell) in [("b", "b", font.b), ("i", "i", font.i), ("st", "strike", font.strike), ("u", "u", font.u)] {
                if flag(key, cell) {
                    props.push_str(&format!("<{tag}/>"));
                }
            }
            if let Some(c) = r.get("fc").and_then(Value::as_str).and_then(|c| c.strip_prefix('#')) {
                props.push_str(&format!("<color rgb=\"FF{}\"/>", escape(c)));
            }
            let sz = r.get("sz").and_then(Value::as_f64).unwrap_or(f64::from(font.sz));
            let face = r.get("fn").and_then(Value::as_str).unwrap_or(&font.name);
            props.push_str(&format!("<sz val=\"{sz}\"/><rFont val=\"{}\"/>", escape(face)));
            let words = escape(r.get("t").and_then(Value::as_str).unwrap_or("")).replace("&#10;", "\n");
            out.push_str(&format!("<r><rPr>{props}</rPr><t xml:space=\"preserve\">{words}</t></r>"));
        }
        let s = node.attribute("s").map(|s| format!(" s=\"{}\"", escape(s))).unwrap_or_default();
        edits.push((node.range(), format!("<c r=\"{name}\"{s} t=\"s\"><v>{}</v></c>", strings.first + strings.added.len())));
        strings.added.push(format!("<si>{out}</si>"));
    }
    // From the end, so earlier ranges stay where they are.
    for (range, cell) in edits.into_iter().rev() {
        xml.replace_range(range, &cell);
    }
}

// ---- data validation ----

/// `(year, month, day)` of a day counted from 1970-01-01, and back.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn ymd(parts: &[&str]) -> Option<(i64, i64, i64)> {
    let [y, m, d] = parts else { return None };
    let (y, m, d) = (y.trim().parse().ok()?, m.trim().parse().ok()?, d.trim().parse().ok()?);
    ((1900..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

/// A bound of a rule as the page writes it; `None` for a formula that is not
/// a constant.
fn bound(formula: &str, date: bool) -> Option<String> {
    let formula = formula.trim();
    if date {
        let day = match formula.strip_prefix("DATE(").and_then(|f| f.strip_suffix(')')) {
            Some(args) => {
                let (y, m, d) = ymd(&args.split(',').collect::<Vec<_>>())?;
                days(y, m, d)
            }
            None => formula.parse::<f64>().ok().filter(|v| (0.0..3_000_000.0).contains(v))? as i64 - UNIX_EPOCH_SERIAL,
        };
        let (y, m, d) = civil(day);
        Some(format!("{y:04}-{m:02}-{d:02}"))
    } else {
        formula.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.to_string())
    }
}

/// Excel's comparison names and the page's.
const COMPARISONS: [(&str, &str); 8] = [
    ("between", "between"),
    ("notBetween", "notBetween"),
    ("greaterThan", "gt"),
    ("greaterThanOrEqual", "gte"),
    ("lessThan", "lt"),
    ("lessThanOrEqual", "lte"),
    ("equal", "eq"),
    ("notEqual", "neq"),
];

/// A reference a list takes its values from, without its sheet.
fn reference(formula: &str) -> Option<(Option<&str>, &str)> {
    let (sheet, range) = match formula.rsplit_once('!') {
        Some((s, r)) => (Some(s), r),
        None => (None, formula),
    };
    parse_rect(range)?;
    Some((sheet, range))
}

/// The rule of one `<dataValidation>`, without where it applies. `None` for
/// what the page has no rule for: input messages alone, custom formulas, times,
/// bounds or lists that depend on the cell.
fn rule(node: Node, single_cell: bool) -> Option<Value> {
    let kind = node.attribute("type")?;
    let formula = |name: &str| child(node, name).map(deep_text).unwrap_or_default();
    let first = formula("formula1");
    let first = first.trim();
    let flag = |name: &str| matches!(node.attribute(name), Some("1" | "true"));
    let strict = flag("showErrorMessage") && matches!(node.attribute("errorStyle"), None | Some("stop"));
    match kind {
        "list" => {
            if let Some(inline) = first.strip_prefix('"').and_then(|f| f.strip_suffix('"')) {
                let values: Vec<String> =
                    inline.replace("\"\"", "\"").split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
                if values.len() == 2 && values[0].eq_ignore_ascii_case("true") && values[1].eq_ignore_ascii_case("false") {
                    return Some(json!({"type": "checkbox", "strict": strict}));
                }
                return (!values.is_empty()).then(|| json!({"type": "list", "values": values, "strict": strict}));
            }
            let (_, range) = reference(first)?;
            (single_cell || range.contains('$')).then(|| json!({"type": "range", "source": first, "strict": strict}))
        }
        "whole" | "decimal" | "textLength" | "date" => {
            let name = node.attribute("operator").unwrap_or("between");
            let op = COMPARISONS.iter().find(|(excel, _)| *excel == name)?.1;
            let date = kind == "date";
            let a = bound(first, date)?;
            let ours = match kind {
                "textLength" => "textLength",
                "date" => "date",
                _ => "number",
            };
            let mut value = json!({"type": ours, "op": op, "a": a, "strict": strict});
            if op == "between" || op == "notBetween" {
                value["b"] = json!(bound(&formula("formula2"), date)?);
            }
            if kind == "whole" {
                value["integer"] = json!(true);
            }
            Some(value)
        }
        _ => None,
    }
}

fn import_validations(parsed: &Document, book: &mut Doc, sheet: SheetId, found: &mut Found) {
    for node in parsed.descendants().filter(|n| n.tag_name().name() == "dataValidation") {
        // Newer files may say where in a child rather than an attribute.
        let sqref = node.attribute("sqref").map(str::to_string).or_else(|| child(node, "sqref").map(deep_text)).unwrap_or_default();
        for rect in sqref.split_whitespace().filter_map(parse_rect) {
            let Some(mut value) = rule(node, rect.width() == 1 && rect.height() == 1) else { continue };
            value["rect"] = json!(rect);
            found.add(book, sheet, "validation", value);
        }
    }
}

// ---- tables ----

/// A table as an object, so that it moves with its cells. The library also
/// reads tables, for formulas, but its copy does not follow edits.
fn import_table(xml: &str, book: &mut Doc, sheet: SheetId, found: &mut Found) {
    let Some(parsed) = parse_shallow(xml) else { return };
    let table = parsed.root_element();
    let Some(rect) = table.attribute("ref").and_then(parse_rect) else { return };
    let Some(name) = table.attribute("displayName").or_else(|| table.attribute("name")) else { return };
    let count = |name: &str, default: i64| table.attribute(name).and_then(|v| v.parse::<i64>().ok()).unwrap_or(default).clamp(0, 1);
    let flag = |node: Node, name: &str, default: bool| node.attribute(name).map_or(default, |v| v == "1" || v == "true");
    let columns: Vec<Value> = child(table, "tableColumns")
        .into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.tag_name().name() == "tableColumn")
        .map(|n| {
            let mut column = json!({"name": n.attribute("name").unwrap_or("")});
            // A custom total is a formula of its own, which is in the cell.
            if let Some(function) = n.attribute("totalsRowFunction").filter(|f| !matches!(*f, "none" | "custom")) {
                column["fn"] = json!(function);
            }
            if let Some(label) = n.attribute("totalsRowLabel") {
                column["label"] = json!(label);
            }
            column
        })
        .collect();
    let style = child(table, "tableStyleInfo").map(|s| {
        json!({
            "name": s.attribute("name"),
            "firstColumn": flag(s, "showFirstColumn", false),
            "lastColumn": flag(s, "showLastColumn", false),
            "rowStripes": flag(s, "showRowStripes", false),
            "columnStripes": flag(s, "showColumnStripes", false),
        })
    });
    let value = json!({
        "rect": rect,
        "name": name,
        "header": count("headerRowCount", 1),
        "totals": count("totalsRowCount", 0),
        "totalsShown": flag(table, "totalsRowShown", true),
        "columns": columns,
        "style": style,
        "filter": child(table, "autoFilter").is_some(),
    });
    found.add(book, sheet, "table", value);
}

// ---- filter ----

/// The displayed values of rows `first..=last` of a column.
fn column_values(book: &Doc, sheet: SheetId, col: i32, first: i32, last: i32) -> Vec<String> {
    let list = book.distinct_json(sheet, col, first, last);
    list.as_array().into_iter().flatten().filter_map(|pair| Some(pair.get(0)?.as_str()?.to_string())).collect()
}

/// The values of a column that some visible row shows.
fn visible_values(book: &Doc, sheet: SheetId, col: i32, first: i32, last: i32) -> BTreeSet<String> {
    let Some(idx) = book.sheet_index(sheet) else { return BTreeSet::new() };
    let model = book.model();
    let Ok(ws) = model.workbook.worksheet(idx) else { return BTreeSet::new() };
    let hidden: BTreeSet<i32> = ws.rows.iter().filter(|r| r.hidden).map(|r| r.r).collect();
    (first..=last.min(ws.dimension().max_row))
        .filter(|row| !hidden.contains(row))
        .map(|row| model.get_formatted_cell_value(idx, row, col).unwrap_or_default())
        .collect()
}

/// The page keeps what a filter hides; the file lists what it shows. Which rows
/// are hidden is already part of the sheet.
fn import_filter(parsed: &Document, book: &mut Doc, sheet: SheetId, found: &mut Found) {
    // Only the sheet's own: a saved view has its filter further down.
    let Some(filter) = child(parsed.root_element(), "autoFilter") else { return };
    let Some(rect) = filter.attribute("ref").and_then(parse_rect) else { return };
    let mut cols = serde_json::Map::new();
    for column in filter.children().filter(|n| n.tag_name().name() == "filterColumn") {
        let Some(offset) = column.attribute("colId").and_then(|v| v.parse::<i32>().ok()) else { continue };
        // Conditions (custom, colour, top ten, date groups) are not lists of values.
        let Some(filters) = child(column, "filters") else { continue };
        if filters.children().any(|n| n.tag_name().name() == "dateGroupItem") {
            continue;
        }
        let mut shown: BTreeSet<String> =
            filters.children().filter(|n| n.tag_name().name() == "filter").filter_map(|n| n.attribute("val")).map(str::to_string).collect();
        if matches!(filters.attribute("blank"), Some("1" | "true")) {
            shown.insert(String::new());
        }
        if !(0..rect.width()).contains(&offset) {
            continue;
        }
        let col = rect.c1 + offset;
        // A value on a visible row is shown however the file spelled it.
        let visible = visible_values(book, sheet, col, rect.r1 + 1, rect.r2);
        let hidden: Vec<String> = column_values(book, sheet, col, rect.r1 + 1, rect.r2)
            .into_iter()
            .filter(|v| !shown.contains(v) && !visible.contains(v))
            .collect();
        if !hidden.is_empty() {
            cols.insert(offset.to_string(), json!(hidden));
        }
    }
    found.add(book, sheet, "filter", json!({"rect": rect, "cols": cols}));
}

// ---- writing ----

/// Text as XML holds it, in content or in a quoted attribute.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push_str(&format!("&#{};", ch as u32)),
            c if c < ' ' || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn relationship(id: &str, kind: &str, target: &str) -> String {
    format!("<Relationship Id=\"{id}\" Type=\"{REL}/{kind}\" Target=\"{target}\"/>")
}

fn relationships_part(list: &str) -> String {
    format!("{DECLARATION}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{list}</Relationships>")
}

/// The order a worksheet's children come in.
const ORDER: [&str; 12] = [
    "sheetData",
    "autoFilter",
    "mergeCells",
    "conditionalFormatting",
    "dataValidations",
    "hyperlinks",
    "pageMargins",
    "pageSetup",
    "drawing",
    "legacyDrawing",
    "tableParts",
    "extLst",
];

/// Puts `element`, a `name`, where a worksheet may have it.
fn insert(xml: &mut String, name: &str, element: &str) {
    let rank = |n: &str| ORDER.iter().position(|o| *o == n);
    let at = parse_shallow(xml)
        .and_then(|doc| doc.root_element().children().find(|c| c.is_element() && rank(c.tag_name().name()) > rank(name)).map(|c| c.range().start))
        .or_else(|| xml.rfind("</worksheet>"));
    if let Some(at) = at {
        xml.insert_str(at, element);
    }
}

/// What a sheet gains: XML to put in it, what it links to, and new parts.
#[derive(Default)]
struct Additions {
    elements: Vec<(&'static str, String)>,
    rels: String,
    /// The sheet, when some of its cells are formatted in parts.
    rich: Option<SheetId>,
}

#[derive(Default)]
struct Package {
    /// Names of those who wrote threaded comments, and how many messages.
    persons: Vec<String>,
    messages: usize,
    parts: Vec<(String, Vec<u8>)>,
    /// `(part, content type)` for `[Content_Types].xml`.
    overrides: Vec<(String, &'static str)>,
    /// `(extension, content type)`.
    defaults: BTreeSet<(&'static str, &'static str)>,
    media: usize,
    charts: usize,
    shapes: usize,
    tables: usize,
    /// Names taken in the workbook, in lower case: tables and defined names.
    names: BTreeSet<String>,
}

fn objects<'a>(book: &'a Doc, sheet: SheetId, kind: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
    book.extras.items.values().filter(move |i| i.sheet == sheet && i.kind == kind).map(|i| &i.value)
}

fn rect_of(value: &Value) -> Option<Rect> {
    let rect: Rect = serde_json::from_value(value.get("rect")?.clone()).ok()?;
    rect.is_valid().then_some(rect)
}

fn anchor_of(value: &Value) -> Option<(i32, i32)> {
    let at = value.get("anchor")?;
    let (r, c) = (at.get("r")?.as_i64()?, at.get("c")?.as_i64()?);
    ((1..=MAX_ROW as i64).contains(&r) && (1..=MAX_COL as i64).contains(&c)).then_some((r as i32, c as i32))
}

/// `A1:B2`, written out even for whole rows and columns.
fn area(r: &Rect) -> String {
    format!("{}:{}", cell_name(r.r1, r.c1), cell_name(r.r2, r.c2))
}

/// A reference that stays put in every cell the rule covers.
fn absolute(source: &str) -> Option<String> {
    let (sheet, range) = reference(source.trim().trim_start_matches('='))?;
    let rect = parse_rect(range)?;
    let range = if rect.full_columns() {
        format!("${}:${}", col_name(rect.c1), col_name(rect.c2))
    } else if rect.full_rows() {
        format!("${}:${}", rect.r1, rect.r2)
    } else {
        format!("${}${}:${}${}", col_name(rect.c1), rect.r1, col_name(rect.c2), rect.r2)
    };
    Some(match sheet {
        Some(s) => format!("{s}!{range}"),
        None => range,
    })
}

/// The formula of a bound the page holds as text.
fn constant(text: &str, date: bool) -> Option<String> {
    if date {
        let (y, m, d) = ymd(&text.trim().split('-').collect::<Vec<_>>())?;
        Some((days(y, m, d) + UNIX_EPOCH_SERIAL).to_string())
    } else {
        text.replace(',', "").trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.to_string())
    }
}

/// One `<dataValidation>`; `None` for a rule a file cannot hold (a list too
/// long or with commas in it, a bound that is not a number or a date).
fn validation(value: &Value) -> Option<String> {
    let rect = rect_of(value)?;
    let text = |name: &str| value.get(name).and_then(Value::as_str).unwrap_or("");
    let strict = value.get("strict").and_then(Value::as_bool).unwrap_or(false);
    let mut second = None;
    let (kind, operator, first) = match text("type") {
        "checkbox" => ("list", None, "\"TRUE,FALSE\"".to_string()),
        "list" => {
            let values: Vec<&str> = value.get("values")?.as_array()?.iter().filter_map(Value::as_str).collect();
            let joined = values.join(",").replace('"', "\"\"");
            if values.is_empty() || values.iter().any(|v| v.contains(',')) || joined.encode_utf16().count() > MAX_INLINE_LIST {
                return None;
            }
            ("list", None, format!("\"{joined}\""))
        }
        "range" => ("list", None, absolute(text("source"))?),
        ours @ ("number" | "textLength" | "date") => {
            let kind = match ours {
                "number" if value.get("integer").and_then(Value::as_bool) == Some(true) => "whole",
                "number" => "decimal",
                other => other,
            };
            let name = if text("op").is_empty() { "between" } else { text("op") };
            let operator = COMPARISONS.iter().find(|(_, page)| *page == name)?.0;
            let date = ours == "date";
            if name == "between" || name == "notBetween" {
                second = Some(constant(text("b"), date)?);
            }
            (kind, Some(operator), constant(text("a"), date)?)
        }
        _ => return None,
    };
    let operator = operator.map(|o| format!(" operator=\"{o}\"")).unwrap_or_default();
    let style = if strict { "stop" } else { "warning" };
    let second = second.map(|f| format!("<formula2>{}</formula2>", escape(&f))).unwrap_or_default();
    Some(format!(
        "<dataValidation type=\"{kind}\"{operator} errorStyle=\"{style}\" allowBlank=\"1\" showErrorMessage=\"1\" sqref=\"{}\"><formula1>{}</formula1>{second}</dataValidation>",
        area(&rect),
        escape(&first),
    ))
}

fn filter_element(book: &Doc, sheet: SheetId, value: &Value) -> Option<String> {
    let mut rect = rect_of(value)?;
    // A filter over whole columns ends where the sheet's content does.
    if rect.r2 == MAX_ROW {
        let ws = book.model().workbook.worksheet(book.sheet_index(sheet)?).ok()?;
        rect.r2 = ws.dimension().max_row.max(rect.r1);
    }
    let mut columns = String::new();
    let mut offsets: Vec<(i32, &Value)> =
        value.get("cols").and_then(Value::as_object).into_iter().flatten().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect();
    offsets.sort_by_key(|(offset, _)| *offset);
    for (offset, hidden) in offsets {
        let hidden: BTreeSet<&str> = hidden.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if hidden.is_empty() || !(0..rect.width()).contains(&offset) {
            continue;
        }
        let shown: Vec<String> = column_values(book, sheet, rect.c1 + offset, rect.r1 + 1, rect.r2)
            .into_iter()
            .filter(|v| !hidden.contains(v.as_str()))
            .collect();
        let blank = if shown.iter().any(String::is_empty) { " blank=\"1\"" } else { "" };
        let list: String = shown.iter().filter(|v| !v.is_empty()).map(|v| format!("<filter val=\"{}\"/>", escape(v))).collect();
        columns.push_str(&format!("<filterColumn colId=\"{offset}\"><filters{blank}>{list}</filters></filterColumn>"));
    }
    Some(format!("<autoFilter ref=\"{}\">{columns}</autoFilter>", area(&rect)))
}

/// Moves whole columns or rows out of an offset, so it lies inside its cell.
fn settle(mut at: i32, mut offset: f64, max: i32, size: impl Fn(i32) -> f64) -> (i32, f64) {
    for _ in 0..2000 {
        if offset < 0.0 && at > 1 {
            at -= 1;
            offset += size(at);
        } else if at < max && size(at) > 0.0 && offset >= size(at) {
            offset -= size(at);
            at += 1;
        } else {
            break;
        }
    }
    (at, offset.max(0.0))
}

fn data_url(src: &str) -> Option<(&'static str, &'static str, Vec<u8>)> {
    let (mime, data) = src.strip_prefix("data:")?.split_once(";base64,")?;
    // The kinds spreadsheet programs show.
    let (extension, mime) = match mime {
        "image/png" => ("png", "image/png"),
        "image/jpeg" => ("jpeg", "image/jpeg"),
        "image/gif" => ("gif", "image/gif"),
        "image/bmp" => ("bmp", "image/bmp"),
        "image/webp" => ("webp", "image/webp"),
        _ => return None,
    };
    Some((extension, mime, base64::engine::general_purpose::STANDARD.decode(data).ok()?))
}

/// A one-cell anchor's `<xdr:from>` and `<xdr:ext>`, and the size in EMU.
fn one_cell(book: &Doc, idx: u32, value: &Value) -> Option<(String, i64, i64)> {
    let model = book.model();
    let (row, col) = anchor_of(value)?;
    let size = |name: &str| value.get(name).and_then(Value::as_f64).unwrap_or(0.0);
    let (col, dx) = settle(col, size("dx"), MAX_COL, |c| model.get_column_width(idx, c).unwrap_or(0.0));
    let (row, dy) = settle(row, size("dy"), MAX_ROW, |r| model.get_row_height(idx, r).unwrap_or(0.0));
    let emu = |px: f64| (px.max(0.0) * EMU).round() as i64;
    let (w, h) = (emu(size("w").max(1.0)), emu(size("h").max(1.0)));
    let from = format!(
        "<xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{w}\" cy=\"{h}\"/>",
        col - 1,
        emu(dx),
        row - 1,
        emu(dy),
    );
    Some((from, w, h))
}

/// The sheet's pictures and charts, in one drawing part.
fn write_drawing(book: &Doc, sheet: SheetId, number: usize, package: &mut Package, adds: &mut Additions) {
    let Some(idx) = book.sheet_index(sheet) else { return };
    let (mut anchors, mut rels, mut count) = (String::new(), String::new(), 0);
    for value in objects(book, sheet, "image") {
        let Some((extension, mime, data)) = value.get("src").and_then(Value::as_str).and_then(data_url) else { continue };
        let Some((from, w, h)) = one_cell(book, idx, value) else { continue };
        count += 1;
        package.media += 1;
        let file = format!("image{}.{extension}", package.media);
        package.parts.push((format!("xl/media/{file}"), data));
        package.defaults.insert((extension, mime));
        rels.push_str(&relationship(&format!("rId{count}"), "image", &format!("../media/{file}")));
        anchors.push_str(&format!(
            "<xdr:oneCellAnchor>{from}\
             <xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{count}\" name=\"Picture {count}\"/><xdr:cNvPicPr/></xdr:nvPicPr>\
             <xdr:blipFill><a:blip r:embed=\"rId{count}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>\
             <xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>",
        ));
    }
    for value in objects(book, sheet, "chart") {
        let Some((from, w, h)) = one_cell(book, idx, value) else { continue };
        let Some(chart) = charts::write(book, sheet, value) else { continue };
        count += 1;
        package.charts += 1;
        let path = format!("xl/charts/chart{}.xml", package.charts);
        package.overrides.push((path.clone(), "application/vnd.openxmlformats-officedocument.drawingml.chart+xml"));
        package.parts.push((path, chart.into_bytes()));
        rels.push_str(&relationship(&format!("rId{count}"), "chart", &format!("../charts/chart{}.xml", package.charts)));
        anchors.push_str(&format!(
            "<xdr:oneCellAnchor>{from}\
             <xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{count}\" name=\"Chart {count}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>\
             <xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></xdr:xfrm>\
             <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
             <c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"rId{count}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor>",
        ));
    }
    if count == 0 {
        return;
    }
    let drawing = format!(
        "{DECLARATION}<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{REL}\">{anchors}</xdr:wsDr>"
    );
    let path = format!("xl/drawings/drawing{number}.xml");
    package.overrides.push((path.clone(), "application/vnd.openxmlformats-officedocument.drawing+xml"));
    package.parts.push((path, drawing.into_bytes()));
    package.parts.push((format!("xl/drawings/_rels/drawing{number}.xml.rels"), relationships_part(&rels).into_bytes()));
    adds.rels.push_str(&relationship("rIdPpDrawing", "drawing", &format!("../drawings/drawing{number}.xml")));
    adds.elements.push(("drawing", "<drawing r:id=\"rIdPpDrawing\"/>".to_string()));
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.r1 <= b.r2 && b.r1 <= a.r2 && a.c1 <= b.c2 && b.c1 <= a.c2
}

/// `name`, or `name_2`, `name_3`… when a name like it, in any case, is taken.
fn unique(name: &str, taken: &mut BTreeSet<String>) -> String {
    let mut out = name.to_string();
    let mut n = 1;
    while !taken.insert(out.to_lowercase()) {
        n += 1;
        out = format!("{name}_{n}");
    }
    out
}

/// A name a formula can use: letters, digits, `_`, `.` and `\`, not starting
/// with a digit or a dot, and not read as a cell.
fn table_name(name: &str) -> String {
    let mut out: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '_' | '.' | '\\') { c } else { '_' }).collect();
    let cell = (out.contains(|c: char| c.is_ascii_digit()) && parse_rect(&out).is_some()) || matches!(out.to_lowercase().as_str(), "r" | "c");
    if out.is_empty() || cell || out.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        out.insert(0, '_');
    }
    if out == "_" {
        out = "Table".to_string();
    }
    out
}

/// Excel's own table styles. A style the file defined itself is not carried,
/// and a table naming a style the file lacks is broken.
fn built_in_style(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("TableStyle") else { return false };
    let (number, last) = if let Some(n) = rest.strip_prefix("Light") {
        (n, 21)
    } else if let Some(n) = rest.strip_prefix("Medium") {
        (n, 28)
    } else if let Some(n) = rest.strip_prefix("Dark") {
        (n, 11)
    } else {
        return false;
    };
    number.parse::<u32>().is_ok_and(|n| (1..=last).contains(&n))
}

/// Writes the sheet's tables and returns where they are. A table that no longer
/// fits, with no row of data or sharing cells with a merge or another table, is
/// left out: Excel would not open the file.
fn write_tables(book: &Doc, sheet: SheetId, package: &mut Package, adds: &mut Additions) -> Vec<Rect> {
    let Some(idx) = book.sheet_index(sheet) else { return Vec::new() };
    let model = book.model();
    let merges = book.merges(idx);
    let (mut written, mut parts) = (Vec::new(), String::new());
    for value in objects(book, sheet, "table") {
        let Some(rect) = rect_of(value) else { continue };
        let count = |name: &str| value.get(name).and_then(Value::as_i64).unwrap_or(0).clamp(0, 1) as i32;
        let (header, totals) = (count("header"), count("totals"));
        if rect.full_columns() || rect.full_rows() || rect.height() <= header + totals {
            continue;
        }
        if written.iter().chain(&merges).any(|r| overlaps(r, &rect)) {
            continue;
        }
        let name = unique(&table_name(value.get("name").and_then(Value::as_str).unwrap_or("")), &mut package.names);
        // Excel names a column by its header cell; totals follow columns only
        // while none was added or removed.
        let stored: &[Value] = value.get("columns").and_then(Value::as_array).map_or(&[], Vec::as_slice);
        let same = stored.len() == rect.width() as usize;
        let (mut columns, mut seen) = (String::new(), BTreeSet::new());
        for i in 0..rect.width() {
            let kept = stored.get(i as usize);
            let cell = if header == 1 { model.get_formatted_cell_value(idx, rect.r1, rect.c1 + i).unwrap_or_default() } else { String::new() };
            let column = match kept.and_then(|c| c.get("name")).and_then(Value::as_str) {
                _ if !cell.is_empty() => cell,
                Some(n) if !n.is_empty() => n.to_string(),
                _ => format!("Column{}", i + 1),
            };
            let column = unique(&column, &mut seen);
            let mut total = String::new();
            if let Some(c) = kept.filter(|_| same) {
                if let Some(f) = c.get("fn").and_then(Value::as_str) {
                    total.push_str(&format!(" totalsRowFunction=\"{}\"", escape(f)));
                }
                if let Some(l) = c.get("label").and_then(Value::as_str) {
                    total.push_str(&format!(" totalsRowLabel=\"{}\"", escape(l)));
                }
            }
            columns.push_str(&format!("<tableColumn id=\"{}\" name=\"{}\"{total}/>", i + 1, escape(&column)));
        }
        let mut attrs = String::new();
        if header == 0 {
            attrs.push_str(" headerRowCount=\"0\"");
        }
        if totals == 1 {
            attrs.push_str(" totalsRowCount=\"1\"");
        } else if value.get("totalsShown").and_then(Value::as_bool) == Some(false) {
            attrs.push_str(" totalsRowShown=\"0\"");
        }
        // Filter buttons sit on the header row, so a table without one has none.
        let filter = if header == 1 && value.get("filter").and_then(Value::as_bool) == Some(true) {
            format!("<autoFilter ref=\"{}\"/>", area(&Rect { r2: rect.r2 - totals, ..rect }))
        } else {
            String::new()
        };
        let style = value.get("style").filter(|s| s.is_object()).map_or(String::new(), |s| {
            let flag = |name: &str| if s.get(name).and_then(Value::as_bool) == Some(true) { 1 } else { 0 };
            let named = s.get("name").and_then(Value::as_str).filter(|n| built_in_style(n)).map_or(String::new(), |n| format!(" name=\"{n}\""));
            format!(
                "<tableStyleInfo{named} showFirstColumn=\"{}\" showLastColumn=\"{}\" showRowStripes=\"{}\" showColumnStripes=\"{}\"/>",
                flag("firstColumn"),
                flag("lastColumn"),
                flag("rowStripes"),
                flag("columnStripes"),
            )
        });
        package.tables += 1;
        let n = package.tables;
        let xml = format!(
            "{DECLARATION}<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"{n}\" name=\"{name}\" displayName=\"{name}\" ref=\"{}\"{attrs}>{filter}<tableColumns count=\"{}\">{columns}</tableColumns>{style}</table>",
            area(&rect),
            rect.width(),
            name = escape(&name),
        );
        let path = format!("xl/tables/table{n}.xml");
        package.overrides.push((path.clone(), "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"));
        package.parts.push((path, xml.into_bytes()));
        adds.rels.push_str(&relationship(&format!("rIdPpTable{n}"), "table", &format!("../tables/table{n}.xml")));
        parts.push_str(&format!("<tablePart r:id=\"rIdPpTable{n}\"/>"));
        written.push(rect);
    }
    if !written.is_empty() {
        adds.elements.push(("tableParts", format!("<tableParts count=\"{}\">{parts}</tableParts>", written.len())));
    }
    written
}

const THREADS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";

fn guid(group: &str, n: usize) -> String {
    format!("{{{group}0000000-0000-4000-8000-{n:012X}}}")
}

/// A cell has one thread in a file: its open threads joined, or else the last
/// resolved one. The thread is written as Excel 365 reads it, and again as a
/// note for programs that know nothing of threads.
fn write_comments(book: &Doc, sheet: SheetId, number: usize, package: &mut Package, adds: &mut Additions) {
    // `(row, column) -> (resolved, [(author, text, ts)])`.
    let mut cells: std::collections::BTreeMap<(i32, i32), (bool, Vec<(String, String, i64)>)> = Default::default();
    for value in objects(book, sheet, "comment") {
        let resolved = value.get("resolved").and_then(Value::as_bool) == Some(true);
        let Some(at) = anchor_of(value) else { continue };
        let items: Vec<(String, String, i64)> = value
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| {
                let part = |name: &str| item.get(name).and_then(Value::as_str).unwrap_or("").trim().to_string();
                let ts = item.get("ts").and_then(Value::as_i64).unwrap_or(0);
                (!part("text").is_empty()).then(|| (part("author"), part("text"), ts))
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        let cell = cells.entry(at).or_insert((true, Vec::new()));
        match (cell.0, resolved) {
            (true, _) => *cell = (resolved, items),
            (false, false) => cell.1.extend(items),
            (false, true) => {}
        }
    }
    if cells.is_empty() {
        return;
    }
    let mut authors: Vec<String> = Vec::new();
    let (mut list, mut shapes, mut blocks, mut threads) = (String::new(), String::new(), BTreeSet::new(), String::new());
    for ((row, col), (resolved, items)) in &cells {
        let mut root = String::new();
        for (author, text, ts) in items {
            package.messages += 1;
            let message = guid("1", package.messages);
            let person = package.persons.iter().position(|p| p == author).unwrap_or_else(|| {
                package.persons.push(author.clone());
                package.persons.len() - 1
            });
            let link = if root.is_empty() {
                root.clone_from(&message);
                if *resolved { " done=\"1\"".to_string() } else { String::new() }
            } else {
                format!(" parentId=\"{root}\"")
            };
            let when = if *ts > 0 { format!(" dT=\"{}\"", date_time(*ts)) } else { String::new() };
            threads.push_str(&format!(
                "<threadedComment ref=\"{}\"{when} personId=\"{}\" id=\"{message}\"{link}><text>{}</text></threadedComment>",
                cell_name(*row, *col),
                guid("2", person + 1),
                escape(text).replace("&#10;", "\n"),
            ));
        }
        // The note's author is how Excel pairs it with its thread.
        authors.push(format!("tc={root}"));
        let id = authors.len() - 1;
        let body = items.iter().map(|(a, t, _)| if a.is_empty() { t.clone() } else { format!("{a}: {t}") }).collect::<Vec<_>>().join("\n\n");
        list.push_str(&format!(
            "<comment ref=\"{}\" authorId=\"{id}\"><text><t xml:space=\"preserve\">{}</t></text></comment>",
            cell_name(*row, *col),
            // Line breaks in content are written as they are.
            escape(&body).replace("&#10;", "\n"),
        ));
        package.shapes += 1;
        let shape = 1024 + package.shapes;
        blocks.insert(shape / 1024);
        shapes.push_str(&format!(
            "<v:shape id=\"_x0000_s{shape}\" type=\"#_x0000_t202\" style=\"position:absolute;width:160pt;height:80pt;visibility:hidden\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\">\
             <v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox/>\
             <x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:AutoFill>False</x:AutoFill><x:Row>{}</x:Row><x:Column>{}</x:Column></x:ClientData></v:shape>",
            row - 1,
            col - 1,
        ));
    }
    let authors: String = authors.iter().map(|a| format!("<author>{}</author>", escape(a))).collect();
    let comments = format!(
        "{DECLARATION}<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>{authors}</authors><commentList>{list}</commentList></comments>"
    );
    let blocks: Vec<String> = blocks.iter().map(usize::to_string).collect();
    let vml = format!(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">\
         <o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout>\
         <v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>\
         {shapes}</xml>",
        blocks.join(",")
    );
    let path = format!("xl/comments{number}.xml");
    package.overrides.push((path.clone(), "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"));
    package.parts.push((path, comments.into_bytes()));
    package.parts.push((format!("xl/drawings/vmlDrawing{number}.vml"), vml.into_bytes()));
    package.defaults.insert(("vml", "application/vnd.openxmlformats-officedocument.vmlDrawing"));
    adds.rels.push_str(&relationship("rIdPpComments", "comments", &format!("../comments{number}.xml")));
    let path = format!("xl/threadedComments/threadedComment{number}.xml");
    package.overrides.push((path.clone(), "application/vnd.ms-excel.threadedcomments+xml"));
    package.parts.push((path, format!("{DECLARATION}<ThreadedComments xmlns=\"{THREADS}\">{threads}</ThreadedComments>").into_bytes()));
    adds.rels.push_str(&format!("<Relationship Id=\"rIdPpThreads\" Type=\"http://schemas.microsoft.com/office/2017/10/relationships/threadedComment\" Target=\"../threadedComments/threadedComment{number}.xml\"/>"));
    adds.rels.push_str(&relationship("rIdPpVml", "vmlDrawing", &format!("../drawings/vmlDrawing{number}.vml")));
    adds.elements.push(("legacyDrawing", "<legacyDrawing r:id=\"rIdPpVml\"/>".to_string()));
}

/// Adds the sheets' objects to the file the library wrote, whose
/// `sheet{n}.xml` is the n-th sheet.
pub(crate) fn export(book: &Doc, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    // A table may not take the name of a defined name.
    let names = book.model().workbook.defined_names.iter().map(|d| d.name.to_lowercase()).collect();
    let mut package = Package { names, ..Package::default() };
    let mut sheets: HashMap<String, Additions> = HashMap::new();
    for (index, sheet) in book.sheet_ids().into_iter().enumerate() {
        let number = index + 1;
        let mut adds = Additions::default();
        let tables = write_tables(book, sheet, &mut package, &mut adds);
        // A table has a filter of its own, and the sheet's may not cover it.
        let apart = |v: &&Value| rect_of(v).is_some_and(|r| !tables.iter().any(|t| overlaps(t, &r)));
        if let Some(element) = objects(book, sheet, "filter").filter(apart).find_map(|v| filter_element(book, sheet, v)) {
            adds.elements.push(("autoFilter", element));
        }
        let rules: Vec<String> = objects(book, sheet, "validation").filter_map(validation).collect();
        if !rules.is_empty() {
            let element = format!("<dataValidations count=\"{}\">{}</dataValidations>", rules.len(), rules.concat());
            adds.elements.push(("dataValidations", element));
        }
        write_drawing(book, sheet, number, &mut package, &mut adds);
        write_comments(book, sheet, number, &mut package, &mut adds);
        adds.rich = objects(book, sheet, "rich").next().map(|_| sheet);
        if !adds.elements.is_empty() || adds.rich.is_some() {
            sheets.insert(format!("xl/worksheets/sheet{number}.xml"), adds);
        }
    }
    if sheets.is_empty() {
        return Ok(bytes);
    }

    let mut people = String::new();
    for (i, name) in package.persons.iter().enumerate() {
        people.push_str(&format!("<person displayName=\"{}\" id=\"{}\" userId=\"{}\" providerId=\"None\"/>", escape(name), guid("2", i + 1), escape(name)));
    }
    if !people.is_empty() {
        let path = "xl/persons/person.xml".to_string();
        package.overrides.push((path.clone(), "application/vnd.ms-excel.person+xml"));
        package.parts.push((path, format!("{DECLARATION}<personList xmlns=\"{THREADS}\">{people}</personList>").into_bytes()));
    }

    let fail = |e: zip::result::ZipError| e.to_string();
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(fail)?;
    // A sheet that already links to something gets the new links beside it.
    let mut rels: HashMap<String, String> = HashMap::new();
    for (part, adds) in &sheets {
        if adds.rels.is_empty() {
            continue;
        }
        let path = format!("{}.rels", part.replace("worksheets/", "worksheets/_rels/"));
        let merged = match text(&mut zip, &path) {
            Some(old) => old.replace("</Relationships>", &format!("{}</Relationships>", adds.rels)),
            None => relationships_part(&adds.rels),
        };
        rels.insert(path, merged);
    }

    if !people.is_empty() {
        let path = "xl/_rels/workbook.xml.rels";
        let old = text(&mut zip, path).ok_or("the workbook has no relationships")?;
        let link = "<Relationship Id=\"rIdPpPersons\" Type=\"http://schemas.microsoft.com/office/2017/10/relationships/person\" Target=\"persons/person.xml\"/>";
        rels.insert(path.to_string(), old.replace("</Relationships>", &format!("{link}</Relationships>")));
    }

    // Sheets with rich cells are edited first: what they add goes into the
    // shared strings, wherever that part comes in the file.
    let first = text(&mut zip, "xl/sharedStrings.xml").map_or(0, |x| x.matches("<si>").count());
    let mut strings = Rich { first, added: Vec::new() };
    let mut written: HashMap<String, String> = HashMap::new();
    for (part, adds) in &sheets {
        if let Some(sheet) = adds.rich {
            let mut xml = String::new();
            zip.by_name(part).map_err(fail)?.read_to_string(&mut xml).map_err(|e| e.to_string())?;
            write_rich(book, sheet, &mut xml, &mut strings);
            written.insert(part.clone(), xml);
        }
    }

    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    let put = |out: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, data: &[u8]| -> Result<(), String> {
        out.start_file(name, options).map_err(fail)?;
        out.write_all(data).map_err(|e| e.to_string())
    };
    for i in 0..zip.len() {
        let name = zip.by_index_raw(i).map_err(fail)?.name().map_err(fail)?.into_owned();
        if rels.contains_key(&name) {
            continue;
        }
        let edited = if let Some(adds) = sheets.get(&name) {
            let mut xml = String::new();
            match written.remove(&name) {
                Some(done) => xml = done,
                None => {
                    zip.by_index(i).map_err(fail)?.read_to_string(&mut xml).map_err(|e| e.to_string())?;
                }
            }
            for (element, content) in &adds.elements {
                insert(&mut xml, element, content);
            }
            Some(xml)
        } else if name == "xl/sharedStrings.xml" && !strings.added.is_empty() {
            let mut xml = String::new();
            zip.by_index(i).map_err(fail)?.read_to_string(&mut xml).map_err(|e| e.to_string())?;
            let total = strings.first + strings.added.len();
            for count in ["count", "uniqueCount"] {
                let old = format!(" {count}=\"{}\"", strings.first);
                xml = xml.replacen(&old, &format!(" {count}=\"{total}\""), 1);
            }
            Some(xml.replace("</sst>", &format!("{}</sst>", strings.added.concat())))
        } else if name == "[Content_Types].xml" {
            let mut xml = String::new();
            zip.by_index(i).map_err(fail)?.read_to_string(&mut xml).map_err(|e| e.to_string())?;
            let mut types = String::new();
            for (extension, mime) in &package.defaults {
                types.push_str(&format!("<Default Extension=\"{extension}\" ContentType=\"{mime}\"/>"));
            }
            for (part, mime) in &package.overrides {
                types.push_str(&format!("<Override PartName=\"/{part}\" ContentType=\"{mime}\"/>"));
            }
            Some(xml.replace("</Types>", &format!("{types}</Types>")))
        } else {
            None
        };
        match edited {
            Some(xml) => put(&mut out, &name, xml.as_bytes())?,
            None => out.raw_copy_file(zip.by_index_raw(i).map_err(fail)?).map_err(fail)?,
        }
    }
    for (name, data) in &rels {
        put(&mut out, name, data.as_bytes())?;
    }
    for (name, data) in &package.parts {
        put(&mut out, name, data)?;
    }
    Ok(out.finish().map_err(fail)?.into_inner())
}

#[cfg(test)]
mod nesting_tests {
    use super::nesting;

    #[test]
    fn counts_start_tags_only() {
        assert_eq!(nesting("<a><b/><c></c></a>"), 2);
        assert_eq!(nesting("<?xml version=\"1.0\"?><a><b><c/></b></a>"), 2);
        // A `>` in an attribute, a `<` in a comment or CDATA, and a DOCTYPE do not count.
        assert_eq!(nesting("<a x=\"1>2\" y='<b>'><!-- <c><d> --><![CDATA[<e><f>]]></a>"), 1);
        assert_eq!(nesting("<!DOCTYPE a><a/>"), 0);
        assert_eq!(nesting(""), 0);
        assert_eq!(nesting("<a><b>"), 2);
    }
}
