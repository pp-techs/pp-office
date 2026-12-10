//! What a person or an agent can do with documents. Each operation checks who
//! is asking, then what the document is, then does it; HTTP (`api`) and MCP
//! (`mcp`) only translate what comes in and what goes out.

use pp_office_core::ops::{CellWrite, Op};
use pp_office_core::{a1, Doc, Rect};
use pp_office_text::{Edit, TextDoc};
use serde_json::{json, Value};

use crate::api::App;
use crate::auth::{Access, Identity};
use crate::rooms::{Refusal, RoomState};
use crate::store::{Kind, Store};

/// Why an operation did not happen.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    Forbidden(&'static str),
    NotFound,
    /// The request cannot be carried out as it stands.
    Bad(String),
    /// An edit that was understood and turned down.
    Refused(Refusal),
    Internal(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failure::Forbidden(m) => f.write_str(m),
            Failure::NotFound => f.write_str("document not found"),
            Failure::Bad(m) | Failure::Internal(m) => f.write_str(m),
            Failure::Refused(r) => r.fmt(f),
        }
    }
}

impl From<Refusal> for Failure {
    fn from(r: Refusal) -> Failure {
        Failure::Refused(r)
    }
}

pub type Outcome<T> = Result<T, Failure>;

fn invalid(m: impl Into<String>) -> Failure {
    Failure::Refused(Refusal::Invalid(m.into()))
}

/// Refuses somebody who has less than `needs` on this document.
pub fn permit(who: &Identity, id: &str, needs: Access) -> Outcome<()> {
    let (may, no) = match needs {
        Access::Read => (who.may_read(id), "no access to this document"),
        Access::Comment => (who.may_comment(id), "no access to comment on this document"),
        Access::Write => (who.may_write(id), "no write access to this document"),
    };
    if may {
        Ok(())
    } else {
        Err(Failure::Forbidden(no))
    }
}

pub fn permit_admin(who: &Identity) -> Outcome<()> {
    if who.admin {
        Ok(())
    } else {
        Err(Failure::Forbidden("not allowed"))
    }
}

/// Refuses somebody who may not take this document away as a file. They can
/// still read it, so this is not a way to keep its content from them.
pub fn permit_download(who: &Identity, id: &str) -> Outcome<()> {
    permit(who, id, Access::Read)?;
    if who.download {
        Ok(())
    } else {
        Err(Failure::Forbidden("downloading is not allowed"))
    }
}

/// Refuses a document that is missing or of another kind, before opening it.
pub fn expect_kind(app: &App, id: &str, kind: Kind) -> Outcome<()> {
    let meta = app.rooms.store().meta(id).map_err(Failure::Internal)?.ok_or(Failure::NotFound)?;
    match kind {
        _ if meta.kind == kind => Ok(()),
        Kind::Text => Err(Failure::Bad("this document is not a text document".into())),
        Kind::Sheet => Err(Failure::Bad("this document is not a spreadsheet".into())),
    }
}

/// Runs `f` in the document's room.
pub async fn in_room<T: Send + 'static>(app: &App, id: &str, f: impl FnOnce(&mut RoomState) -> Outcome<T> + Send + 'static) -> Outcome<T> {
    app.rooms.with(id, f).await.map_err(|e| if e == "not found" { Failure::NotFound } else { Failure::Internal(e) })?
}

// ---- documents ----

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..20].to_string()
}

/// Stores a new document from its first snapshot. The caller has been permitted.
pub fn store_new(store: &Store, id: &str, kind: Kind, name: &str, snapshot: &[u8]) -> Outcome<Value> {
    store.create(id, kind, name, snapshot).map_err(Failure::Internal)?;
    Ok(json!(store.meta(id).map_err(Failure::Internal)?))
}

pub fn list(app: &App, who: &Identity, kind: Option<Kind>) -> Outcome<Value> {
    permit_admin(who)?;
    let docs: Vec<_> = app.rooms.store().list().map_err(Failure::Internal)?.into_iter().filter(|d| kind.map_or(true, |k| d.kind == k)).collect();
    Ok(json!(docs))
}

/// A new document; `markdown` is the first content of a text document.
pub fn create(app: &App, who: &Identity, kind: Kind, name: Option<&str>, markdown: &str) -> Outcome<Value> {
    permit_admin(who)?;
    let fallback = match kind {
        Kind::Sheet => "Untitled spreadsheet",
        Kind::Text => "Untitled document",
    };
    let name = name.filter(|n| !n.trim().is_empty()).unwrap_or(fallback);
    let snapshot = match kind {
        Kind::Sheet => Doc::new(name).map_err(Failure::Internal)?.snapshot(),
        Kind::Text => TextDoc::from_markdown(markdown).snapshot(),
    };
    store_new(app.rooms.store(), &new_id(), kind, name, &snapshot)
}

// ---- workbooks ----

/// A workbook's name, sheets and current revision.
pub async fn workbook(app: &App, who: &Identity, id: &str) -> Outcome<Value> {
    permit(who, id, Access::Read)?;
    in_room(app, id, |s| {
        let d = s.sheet().map_err(Failure::Bad)?;
        Ok(json!({"rev": s.rev(), "name": d.name(), "sheets": d.sheets_json()["sheets"]}))
    })
    .await
}

fn sheet_named(doc: &Doc, name: Option<&str>) -> Result<u32, String> {
    match name {
        Some(name) => doc.sheet_id_by_name(name).ok_or_else(|| format!("no sheet named '{name}'")),
        None => doc.sheet_id_at(0).ok_or_else(|| "the workbook has no sheet".into()),
    }
}

/// Resolves `Sheet!A1:B2` (or `A1:B2` with a default sheet) to a sheet id and
/// a rectangle.
fn resolve(doc: &Doc, reference: &str, sheet: Option<&str>) -> Result<(u32, Rect), String> {
    let (named, rect) = a1::parse_ref(reference).ok_or_else(|| format!("cannot read '{reference}' as a range"))?;
    Ok((sheet_named(doc, named.as_deref().or(sheet))?, rect))
}

pub async fn read_range(app: &App, who: &Identity, id: &str, reference: String, sheet: Option<String>, formatted: bool) -> Outcome<Value> {
    permit(who, id, Access::Read)?;
    in_room(app, id, move |s| {
        let doc = s.sheet().map_err(Failure::Bad)?;
        let (sid, rect) = resolve(doc, &reference, sheet.as_deref()).map_err(Failure::Bad)?;
        let mut v = doc.range_json(sid, &rect, formatted);
        v["rev"] = json!(s.rev());
        Ok(v)
    })
    .await
}

/// A sheet (the first when not named) as CSV.
pub async fn export_csv(app: &App, who: &Identity, id: &str, sheet: Option<String>) -> Outcome<String> {
    permit_download(who, id)?;
    in_room(app, id, move |s| {
        let doc = s.sheet().map_err(Failure::Bad)?;
        Ok(doc.csv(sheet_named(doc, sheet.as_deref()).map_err(Failure::Bad)?))
    })
    .await
}

/// Applies a transaction to the workbook in hand.
pub fn apply_in(room: &mut RoomState, who: &Identity, base: Option<u64>, ops: Vec<Op>) -> Outcome<Value> {
    let seq = room.edit_ops(who.author(), None, None, base, ops)?;
    Ok(json!({"rev": seq.rev, "ops": seq.tx}))
}

pub async fn apply_ops(app: &App, who: &Identity, id: &str, base: Option<u64>, ops: Vec<Op>) -> Outcome<Value> {
    permit(who, id, Access::Comment)?;
    if ops.is_empty() {
        return Err(Failure::Bad("no ops".into()));
    }
    let who = who.clone();
    in_room(app, id, move |s| apply_in(s, &who, base, ops)).await
}

/// Turns a block of values into ops that write it at `range`.
fn values_to_ops(doc: &Doc, range: &str, sheet: Option<&str>, values: &[Vec<Value>], parse: bool) -> Result<Vec<Op>, String> {
    let (sid, rect) = resolve(doc, range, sheet)?;
    let mut typed: Vec<CellWrite> = Vec::new();
    let mut typed_in: Vec<(i32, i32, String)> = Vec::new();
    for (i, row) in values.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            let (r, c) = (rect.r1 + i as i32, rect.c1 + j as i32);
            match v {
                Value::String(s) if s.starts_with('=') && s.len() > 1 => typed.push(CellWrite { r, c, f: Some(s.clone()), ..Default::default() }),
                Value::String(s) if parse => typed_in.push((r, c, s.clone())),
                Value::Null | Value::String(_) | Value::Number(_) | Value::Bool(_) => typed.push(CellWrite { r, c, v: Some(v.clone()), ..Default::default() }),
                _ => return Err(format!("the value at row {}, column {} is not a string, a number, a boolean or null", i + 1, j + 1)),
            }
        }
    }
    let mut ops = Vec::new();
    if !typed.is_empty() {
        ops.push(Op::Cells { sheet: sid, cells: typed });
    }
    if !typed_in.is_empty() {
        ops.push(Op::Input { sheet: sid, cells: typed_in });
    }
    Ok(ops)
}

/// Writes a block of values at `range`. With `parse`, strings are read as a
/// person typing them.
pub async fn write_values(app: &App, who: &Identity, id: &str, range: String, sheet: Option<String>, values: Vec<Vec<Value>>, parse: bool) -> Outcome<Value> {
    permit(who, id, Access::Write)?;
    let who = who.clone();
    in_room(app, id, move |s| {
        let doc = s.sheet().map_err(invalid)?;
        let ops = values_to_ops(doc, &range, sheet.as_deref(), &values, parse).map_err(invalid)?;
        if ops.is_empty() {
            return Err(invalid("no values"));
        }
        apply_in(s, &who, None, ops)
    })
    .await
}

// ---- text documents ----

/// A text document for agents: Markdown, or top-level blocks with ids to edit by.
pub async fn read_text(app: &App, who: &Identity, id: &str, format: String) -> Outcome<Value> {
    permit(who, id, Access::Read)?;
    expect_kind(app, id, Kind::Text)?;
    in_room(app, id, move |s| {
        let doc = s.text().map_err(Failure::Bad)?;
        let comments = doc.threads();
        Ok(match format.as_str() {
            "markdown" | "md" => json!({"rev": s.rev(), "markdown": doc.markdown(), "comments": comments}),
            "blocks" => {
                let blocks: Vec<Value> = doc
                    .blocks_with_ids()
                    .into_iter()
                    .map(|(id, b)| json!({"id": id, "type": b.kind(), "markdown": pp_office_text::markdown::block_md(&b)}))
                    .collect();
                json!({"rev": s.rev(), "blocks": blocks, "comments": comments})
            }
            other => return Err(Failure::Bad(format!("unknown format '{other}'; use 'markdown' or 'blocks'"))),
        })
    })
    .await
}

/// Applies edits to a text document as one update through the room. A `key`
/// already applied is not applied again.
pub async fn edit_text(app: &App, who: &Identity, id: &str, edits: Vec<Edit>, key: Option<String>) -> Outcome<Value> {
    permit(who, id, Access::Comment)?;
    expect_kind(app, id, Kind::Text)?;
    let who = who.clone();
    in_room(app, id, move |s| {
        if edits.is_empty() {
            return Err(invalid("no edits"));
        }
        let cid = key.map(|k| format!("api:{k}"));
        if let Some(cid) = &cid {
            if cid.len() > 200 {
                return Err(invalid("key is longer than 190 characters"));
            }
            if let Some(rev) = s.rev_of(cid).map_err(Failure::Internal)? {
                return Ok(json!({"rev": rev, "repeated": true}));
            }
        }
        let now = crate::store::now_ms();
        let mut new_id = || format!("c{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        let update = pp_office_text::edit::update_for(s.text().map_err(invalid)?, &edits, &who.name, now, &mut new_id).map_err(invalid)?;
        let Some(update) = update else { return Ok(json!({"rev": s.rev(), "changed": false})) };
        let rev = s.edit_update(who.author(), None, cid.as_deref(), &update)?;
        Ok(json!({"rev": rev, "changed": true}))
    })
    .await
}

// ---- images of text documents ----

/// Largest image accepted, as for workbook images.
const MAX_ASSET: usize = 8 << 20;

/// The image type the bytes really are, whatever the request said. SVG is left
/// out: served from this origin it could run script.
fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Checks an image may be stored; returns the name it is stored under and its type.
pub fn check_image(bytes: &[u8]) -> Result<(String, &'static str), String> {
    use sha2::Digest;
    if bytes.len() > MAX_ASSET {
        return Err(format!("an image may be at most {} MB", MAX_ASSET >> 20));
    }
    let mime = sniff_image(bytes).ok_or("only PNG, JPEG, GIF and WebP images are accepted")?;
    let hash = sha2::Sha256::digest(bytes).iter().take(16).map(|b| format!("{b:02x}")).collect();
    Ok((hash, mime))
}

/// Stores an image for a text document and returns the `src` its node uses.
pub fn store_image(app: &App, who: &Identity, id: &str, bytes: &[u8]) -> Outcome<Value> {
    permit(who, id, Access::Write)?;
    expect_kind(app, id, Kind::Text)?;
    let (hash, mime) = check_image(bytes).map_err(Failure::Bad)?;
    app.rooms.store().put_asset(id, &hash, mime, bytes).map_err(Failure::Internal)?;
    Ok(json!({"hash": hash, "src": format!("asset:{hash}"), "mime": mime}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::Rooms;

    fn app() -> App {
        let dir = std::env::temp_dir().join(format!("pp-office-docs-{}", uuid::Uuid::new_v4().simple()));
        App { rooms: Rooms::new(Store::open(&dir.join("t.db"), false).unwrap()), auth: Default::default(), thumbnails: Default::default() }
    }

    fn who(access: Access, admin: bool) -> Identity {
        Identity { user: "u".into(), name: "Binh".into(), doc: None, access, admin, expires: None, issued: None, download: true }
    }

    fn made(app: &App, kind: Kind) -> String {
        create(app, &who(Access::Write, true), kind, None, "hello").unwrap()["id"].as_str().unwrap().to_string()
    }

    #[tokio::test]
    async fn each_operation_asks_for_its_own_access() {
        let app = app();
        let (sheet, text) = (made(&app, Kind::Sheet), made(&app, Kind::Text));
        let (reader, commenter) = (who(Access::Read, false), who(Access::Comment, false));
        let forbidden = |r: Outcome<Value>| matches!(r, Err(Failure::Forbidden(_)));
        assert!(forbidden(list(&app, &reader, None)));
        assert!(forbidden(create(&app, &commenter, Kind::Text, None, "")));
        assert!(read_range(&app, &reader, &sheet, "A1".into(), None, false).await.is_ok());
        assert!(forbidden(apply_ops(&app, &reader, &sheet, None, vec![]).await));
        assert!(forbidden(write_values(&app, &commenter, &sheet, "A1".into(), None, vec![vec![json!(1)]], false).await));
        assert!(forbidden(edit_text(&app, &reader, &text, vec![], None).await));
        let elsewhere = Identity { doc: Some("other".into()), ..who(Access::Write, false) };
        assert!(forbidden(read_text(&app, &elsewhere, &text, "markdown".into()).await));
    }

    #[tokio::test]
    async fn values_are_written_and_read_back() {
        let app = app();
        let (id, writer) = (made(&app, Kind::Sheet), who(Access::Write, false));
        write_values(&app, &writer, &id, "B2".into(), None, vec![vec![json!("12"), json!("=1+1")]], true).await.unwrap();
        let read = read_range(&app, &writer, &id, "B2:C2".into(), None, false).await.unwrap();
        assert_eq!(read["values"], json!([[12.0, 2.0]]));
        assert_eq!(export_csv(&app, &writer, &id, None).await.unwrap().lines().nth(1), Some(",12,2"));
    }

    #[tokio::test]
    async fn a_key_applies_a_text_edit_once() {
        let app = app();
        let (id, writer) = (made(&app, Kind::Text), who(Access::Write, false));
        let edit = || vec![serde_json::from_value(json!({"op": "append", "markdown": "more"})).unwrap()];
        edit_text(&app, &writer, &id, edit(), Some("k".into())).await.unwrap();
        assert_eq!(edit_text(&app, &writer, &id, edit(), Some("k".into())).await.unwrap()["repeated"], true);
        assert_eq!(read_text(&app, &writer, &id, "markdown".into()).await.unwrap()["markdown"], "hello\n\nmore");
    }

    #[tokio::test]
    async fn a_missing_or_wrong_document_says_so() {
        let app = app();
        let (sheet, writer) = (made(&app, Kind::Sheet), who(Access::Write, false));
        assert_eq!(workbook(&app, &writer, "nope").await, Err(Failure::NotFound));
        assert!(matches!(read_text(&app, &writer, &sheet, "markdown".into()).await, Err(Failure::Bad(_))));
        assert!(matches!(store_image(&app, &writer, &sheet, b"x"), Err(Failure::Bad(_))));
    }
}
