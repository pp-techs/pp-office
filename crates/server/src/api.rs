//! The HTTP API: what agents, scripts and the host application call.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use pp_office_core::a1;
use pp_office_core::ops::{CellWrite, Op};
use pp_office_core::{Doc, Rect, SubmitError};
use pp_office_text::TextDoc;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{Access, AuthConfig, Identity};
use crate::rooms::{Content, RoomState, Rooms};
use crate::store::{Kind, Store};

#[derive(Clone)]
pub struct App {
    pub rooms: Arc<Rooms>,
    pub auth: AuthConfig,
}

pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

fn bad(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}
fn internal(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, msg.into())
}
fn room_err(msg: String) -> ApiError {
    if msg == "not found" {
        ApiError(StatusCode::NOT_FOUND, "document not found".into())
    } else {
        internal(msg)
    }
}

type Q = Query<HashMap<String, String>>;

impl App {
    pub fn who(&self, headers: &HeaderMap, q: &HashMap<String, String>) -> ApiResult<Identity> {
        self.auth
            .identify(headers, q.get("token").map(String::as_str), q.get("user").map(String::as_str))
            .map_err(|e| ApiError(StatusCode::UNAUTHORIZED, e))
    }
    fn reader(&self, headers: &HeaderMap, q: &HashMap<String, String>, doc: &str) -> ApiResult<Identity> {
        let who = self.who(headers, q)?;
        if !who.may_read(doc) {
            return Err(ApiError(StatusCode::FORBIDDEN, "no access to this workbook".into()));
        }
        Ok(who)
    }
    fn writer(&self, headers: &HeaderMap, q: &HashMap<String, String>, doc: &str) -> ApiResult<Identity> {
        let who = self.who(headers, q)?;
        if !who.may_write(doc) {
            return Err(ApiError(StatusCode::FORBIDDEN, "no write access to this workbook".into()));
        }
        Ok(who)
    }
    fn commenter(&self, headers: &HeaderMap, q: &HashMap<String, String>, doc: &str) -> ApiResult<Identity> {
        let who = self.who(headers, q)?;
        if !who.may_comment(doc) {
            return Err(ApiError(StatusCode::FORBIDDEN, "no access to comment on this document".into()));
        }
        Ok(who)
    }
    fn admin(&self, headers: &HeaderMap, q: &HashMap<String, String>) -> ApiResult<Identity> {
        let who = self.who(headers, q)?;
        if !who.admin {
            return Err(ApiError(StatusCode::FORBIDDEN, "not allowed".into()));
        }
        Ok(who)
    }
    fn store(&self) -> &Store {
        self.rooms.store()
    }
}

// ---- workbooks ----

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..20].to_string()
}

/// Stores a new document from its first snapshot.
pub fn create_doc(app: &App, name: &str, kind: Kind, snapshot: &[u8]) -> Result<Value, String> {
    let id = new_id();
    app.store().create(&id, kind, name, snapshot)?;
    Ok(json!(app.store().meta(&id)?))
}

pub fn create_sheet(app: &App, name: &str, doc: Doc) -> Result<Value, String> {
    create_doc(app, name, Kind::Sheet, &doc.snapshot())
}

pub async fn health() -> Json<Value> {
    Json(json!({"ok": true, "version": env!("CARGO_PKG_VERSION")}))
}

pub async fn list_docs(State(app): State<App>, headers: HeaderMap, Query(q): Q) -> ApiResult<Json<Value>> {
    app.admin(&headers, &q)?;
    Ok(Json(json!({"docs": app.store().list().map_err(internal)?})))
}

#[derive(Deserialize, Default)]
pub struct CreateBody {
    name: Option<String>,
    /// `sheet` (the default) or `text`.
    kind: Option<String>,
    /// First content of a text document.
    markdown: Option<String>,
}

pub async fn create(State(app): State<App>, headers: HeaderMap, Query(q): Q, body: Option<Json<CreateBody>>) -> ApiResult<Json<Value>> {
    app.admin(&headers, &q)?;
    let body = body.map(|b| b.0).unwrap_or_default();
    let kind = match body.kind.as_deref() {
        None => Kind::Sheet,
        Some(k) => Kind::parse(k).ok_or_else(|| bad(format!("unknown kind '{k}'; use 'sheet' or 'text'")))?,
    };
    let fallback = match kind {
        Kind::Sheet => "Untitled spreadsheet",
        Kind::Text => "Untitled document",
    };
    let name = body.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| fallback.into());
    let created = match kind {
        Kind::Sheet => create_sheet(&app, &name, Doc::new(&name).map_err(internal)?),
        Kind::Text => create_doc(&app, &name, Kind::Text, &TextDoc::from_markdown(body.markdown.as_deref().unwrap_or("")).snapshot()),
    };
    Ok(Json(created.map_err(internal)?))
}

/// A Word package names its main part in the zip directory, in plain text.
fn looks_like_docx(name: &str, body: &[u8]) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".docx") || (!lower.ends_with(".xlsx") && body.starts_with(b"PK") && body.windows(17).any(|w| w == b"word/document.xml"))
}

pub async fn import(State(app): State<App>, headers: HeaderMap, Query(q): Q, body: Bytes) -> ApiResult<Json<Value>> {
    app.admin(&headers, &q)?;
    let given = q.get("name").cloned().unwrap_or_default();
    if looks_like_docx(&given, &body) {
        return import_docx(app, &given, body).await;
    }
    let name = Some(given).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Imported spreadsheet".into());
    let name = name.trim_end_matches(".xlsx").to_string();
    let n = name.clone();
    // Reading a large file is work for a blocking thread.
    let doc = tokio::task::spawn_blocking(move || pp_office_core::xlsx::import(&body, &n))
        .await
        .map_err(|e| internal(e.to_string()))?
        .map_err(|e| bad(format!("cannot read this file as .xlsx: {e}")))?;
    Ok(Json(create_sheet(&app, &name, doc).map_err(internal)?))
}

/// A text document from a `.docx`. The answer carries what was left out.
async fn import_docx(app: App, given: &str, body: Bytes) -> ApiResult<Json<Value>> {
    let name = given.trim().trim_end_matches(".docx").trim_end_matches(".DOCX").to_string();
    let name = if name.is_empty() { "Imported document".to_string() } else { name };
    let read = tokio::task::spawn_blocking(move || {
        let mut images: Vec<(String, &'static str, Vec<u8>)> = Vec::new();
        let mut keep = |bytes: Vec<u8>| -> Result<String, String> {
            if bytes.len() > MAX_ASSET {
                return Err("too large".into());
            }
            let mime = sniff_image(&bytes).ok_or("not an image")?;
            let hash = asset_hash(&bytes);
            if !images.iter().any(|(h, _, _)| *h == hash) {
                images.push((hash.clone(), mime, bytes));
            }
            Ok(format!("asset:{hash}"))
        };
        let (blocks, setup, threads, report) = pp_office_text::docx::import_with_comments(&body, &mut keep)?;
        let doc = TextDoc::from_blocks(blocks);
        if setup != pp_office_text::model::PageSetup::default() {
            doc.set_page(&setup);
        }
        doc.add_threads(&threads);
        Ok::<_, String>((doc.snapshot(), images, report))
    })
    .await
    .map_err(|e| internal(e.to_string()))?
    .map_err(|e| bad(format!("cannot read this file as .docx: {e}")))?;
    let (snapshot, images, report) = read;
    // Images first, so the document never points at one that is missing.
    let id = new_id();
    for (hash, mime, bytes) in &images {
        app.store().put_asset(&id, hash, mime, bytes).map_err(internal)?;
    }
    app.store().create(&id, Kind::Text, &name, &snapshot).map_err(internal)?;
    let mut out = json!(app.store().meta(&id).map_err(internal)?);
    out["report"] = json!(report);
    Ok(Json(out))
}

pub async fn get_doc(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.reader(&headers, &q, &id)?;
    let meta = app.store().meta(&id).map_err(internal)?.ok_or(ApiError(StatusCode::NOT_FOUND, "document not found".into()))?;
    let info = app.rooms.with(&id, |s| json!({"rev": s.rev(), "workbook": s.sheet().map(|d| d.sheets_json()).ok()})).await.map_err(room_err)?;
    let mut out = json!({"id": meta.id, "kind": meta.kind, "name": meta.name, "createdAt": meta.created_at, "updatedAt": meta.updated_at, "rev": info["rev"]});
    if meta.kind == Kind::Sheet {
        out["sheets"] = info["workbook"]["sheets"].clone();
    }
    Ok(Json(out))
}

pub async fn delete_doc(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.admin(&headers, &q)?;
    let gone = app.store().delete(&id).map_err(internal)?;
    app.rooms.close(&id);
    Ok(Json(json!({"deleted": gone})))
}

pub async fn snapshot(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    let who = app.reader(&headers, &q, &id)?;
    let (rev, kind, bytes) = app.rooms.with(&id, |s| (s.rev(), s.content.kind(), s.snapshot())).await.map_err(room_err)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::HeaderName::from_static("x-rev"), rev.to_string()),
            (header::HeaderName::from_static("x-can-write"), who.may_write(&id).to_string()),
            (header::HeaderName::from_static("x-access"), who.access.as_str().to_string()),
            (header::HeaderName::from_static("x-kind"), kind.as_str().to_string()),
            (header::ACCESS_CONTROL_EXPOSE_HEADERS, "x-rev, x-can-write, x-access, x-kind".to_string()),
        ],
        bytes,
    )
        .into_response())
}

pub async fn socket(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, ws: WebSocketUpgrade) -> ApiResult<Response> {
    let who = app.reader(&headers, &q, &id)?;
    let since = q.get("since").and_then(|s| s.parse().ok()).unwrap_or(0);
    let rooms = app.rooms.clone();
    Ok(ws.max_message_size(16 << 20).on_upgrade(move |socket| crate::ws::serve(socket, rooms, id, who, since)))
}

#[derive(Deserialize)]
pub struct RenameBody {
    name: String,
}

pub async fn rename(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<RenameBody>) -> ApiResult<Json<Value>> {
    let who = app.writer(&headers, &q, &id)?;
    let name = body.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(bad("a name has 1 to 200 characters"));
    }
    let store = app.store().clone();
    app.rooms
        .with(&id, move |s| match s.content.kind() {
            // A workbook keeps its name inside the workbook, as an edit.
            Kind::Sheet => apply_ops(s, &who.name, None, vec![Op::WorkbookName { name }]).map(|_| ()).map_err(|e| e.to_string()),
            Kind::Text => {
                store.rename(&s.id, &name)?;
                s.notify(json!({"t": "renamed", "name": name}).to_string());
                Ok(())
            }
        })
        .await
        .map_err(room_err)?
        .map_err(bad)?;
    Ok(Json(json!(app.store().meta(&id).map_err(internal)?)))
}

// ---- text documents: reading and editing as Markdown ----

fn text_only(app: &App, id: &str) -> ApiResult<()> {
    let meta = app.store().meta(id).map_err(internal)?.ok_or(ApiError(StatusCode::NOT_FOUND, "document not found".into()))?;
    if meta.kind != Kind::Text {
        return Err(bad("this document is not a text document"));
    }
    Ok(())
}

/// A text document for agents: Markdown, or top-level blocks with ids to edit by.
pub fn text_content(s: &RoomState, format: &str) -> Result<Value, String> {
    let doc = s.text()?;
    let comments = doc.threads();
    Ok(match format {
        "markdown" | "md" => json!({"rev": s.rev(), "markdown": doc.markdown(), "comments": comments}),
        "blocks" => {
            let blocks: Vec<Value> = doc
                .blocks_with_ids()
                .into_iter()
                .map(|(id, b)| json!({"id": id, "type": b.kind(), "markdown": pp_office_text::markdown::block_md(&b)}))
                .collect();
            json!({"rev": s.rev(), "blocks": blocks, "comments": comments})
        }
        other => return Err(format!("unknown format '{other}'; use 'markdown' or 'blocks'")),
    })
}

pub async fn content(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.reader(&headers, &q, &id)?;
    text_only(&app, &id)?;
    let format = q.get("format").cloned().unwrap_or_else(|| "markdown".into());
    Ok(Json(app.rooms.with(&id, move |s| text_content(s, &format)).await.map_err(room_err)?.map_err(bad)?))
}

#[derive(Deserialize)]
pub struct EditBody {
    edits: Vec<pp_office_text::Edit>,
    /// Makes a retried request harmless: a key already applied is not applied again.
    key: Option<String>,
}

/// Applies agent edits to a text document as one update through the room.
pub fn apply_text_edits(s: &mut RoomState, author: &str, access: Access, edits: &[pp_office_text::Edit], key: Option<&str>) -> Result<Value, String> {
    if edits.is_empty() {
        return Err("no edits".into());
    }
    let cid = key.map(|k| format!("api:{k}"));
    if let Some(cid) = &cid {
        if cid.len() > 200 {
            return Err("key is longer than 190 characters".into());
        }
        if let Some(rev) = s.rev_of(cid)? {
            return Ok(json!({"rev": rev, "repeated": true}));
        }
    }
    let now = crate::store::now_ms();
    let mut new_id = || format!("c{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let update = pp_office_text::edit::update_for(s.text()?, edits, author, now, &mut new_id)?;
    let Some(update) = update else { return Ok(json!({"rev": s.rev(), "changed": false})) };
    s.permit_update(access, author, &update).map_err(|e| e.to_string())?;
    let rev = s.submit_text(author, None, cid.as_deref(), &update).map_err(|e| e.to_string())?;
    Ok(json!({"rev": rev, "changed": true}))
}

pub async fn edit_text(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<EditBody>) -> ApiResult<Json<Value>> {
    let who = app.commenter(&headers, &q, &id)?;
    text_only(&app, &id)?;
    let out = app
        .rooms
        .with(&id, move |s| apply_text_edits(s, &who.name, who.access, &body.edits, body.key.as_deref()))
        .await
        .map_err(room_err)?
        .map_err(|e| ApiError(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    Ok(Json(out))
}

fn file_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    if n.trim().is_empty() {
        "document".into()
    } else {
        n
    }
}

fn attachment(mime: &str, name: &str, ext: &str, bytes: Vec<u8>) -> Response {
    let file = file_name(name);
    // ASCII fallback plus the UTF-8 name, so Vietnamese names survive.
    let ascii: String = file.chars().map(|c| if c.is_ascii() { c } else { '_' }).collect();
    let encoded: String = file.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    (
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{ascii}.{ext}\"; filename*=UTF-8''{encoded}.{ext}")),
        ],
        bytes,
    )
        .into_response()
}

pub async fn export_md(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    app.reader(&headers, &q, &id)?;
    text_only(&app, &id)?;
    let name = app.store().meta(&id).map_err(internal)?.map(|m| m.name).unwrap_or_default();
    let md = app.rooms.with(&id, |s| s.text().map(|d| d.markdown())).await.map_err(room_err)?.map_err(bad)?;
    Ok(attachment("text/markdown; charset=utf-8", &name, "md", (md + "\n").into_bytes()))
}

/// Stored images as data URIs, so an exported page stands alone.
fn inline_image(store: &Store, id: &str, src: &str) -> String {
    use base64::Engine;
    match src.strip_prefix("asset:").and_then(|h| store.asset(id, h).ok().flatten()) {
        Some((mime, bytes)) => format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)),
        None => src.to_string(),
    }
}

pub async fn export_html(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    app.reader(&headers, &q, &id)?;
    text_only(&app, &id)?;
    let name = app.store().meta(&id).map_err(internal)?.map(|m| m.name).unwrap_or_default();
    let (blocks, setup) = app.rooms.with(&id, |s| s.text().map(|d| (d.blocks(), d.page()))).await.map_err(room_err)?.map_err(bad)?;
    let store = app.store().clone();
    let page = pp_office_text::html::page(&name, &blocks, &setup, &|src| inline_image(&store, &id, src));
    Ok(attachment("text/html; charset=utf-8", &name, "html", page.into_bytes()))
}

pub async fn export_docx(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    app.reader(&headers, &q, &id)?;
    text_only(&app, &id)?;
    let name = app.store().meta(&id).map_err(internal)?.map(|m| m.name).unwrap_or_default();
    let (blocks, setup, threads) = app.rooms.with(&id, |s| s.text().map(|d| (d.blocks(), d.page(), d.threads()))).await.map_err(room_err)?.map_err(bad)?;
    let store = app.store().clone();
    let title = name.clone();
    let (bytes, report) = tokio::task::spawn_blocking(move || {
        let image = |src: &str| {
            let (mime, bytes) = store.asset(&id, src.strip_prefix("asset:")?).ok().flatten()?;
            Some(pp_office_text::docx::Image { mime, bytes })
        };
        pp_office_text::docx::export_with_comments(&title, &blocks, &setup, &threads, &image)
    })
    .await
    .map_err(|e| internal(e.to_string()))?
    .map_err(internal)?;
    let mut res = attachment("application/vnd.openxmlformats-officedocument.wordprocessingml.document", &name, "docx", bytes);
    // What Word will not see, for the editor to tell the person (ASCII JSON).
    if let Ok(v) = header::HeaderValue::from_str(&json!(report).to_string()) {
        res.headers_mut().insert(header::HeaderName::from_static("x-report"), v);
        res.headers_mut().insert(header::ACCESS_CONTROL_EXPOSE_HEADERS, header::HeaderValue::from_static("x-report, content-disposition"));
    }
    Ok(res)
}

// ---- images of text documents ----

/// Largest image accepted, as for workbook images.
const MAX_ASSET: usize = 8 << 20;
/// Types served back as they are. SVG is left out: served from this origin it
/// could run script.
const ASSET_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// The image type the bytes really are, whatever the request said.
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

pub fn asset_hash(bytes: &[u8]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(bytes);
    digest.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Stores an image for a text document and returns the `src` its node uses.
pub fn store_asset(store: &Store, id: &str, bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > MAX_ASSET {
        return Err(format!("an image may be at most {} MB", MAX_ASSET >> 20));
    }
    let mime = sniff_image(bytes).ok_or("only PNG, JPEG, GIF and WebP images are accepted")?;
    debug_assert!(ASSET_TYPES.contains(&mime));
    let hash = asset_hash(bytes);
    store.put_asset(id, &hash, mime, bytes)?;
    Ok(json!({"hash": hash, "src": format!("asset:{hash}"), "mime": mime}))
}

pub async fn upload_asset(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, body: Bytes) -> ApiResult<Json<Value>> {
    app.writer(&headers, &q, &id)?;
    let meta = app.store().meta(&id).map_err(internal)?.ok_or(ApiError(StatusCode::NOT_FOUND, "document not found".into()))?;
    if meta.kind != Kind::Text {
        return Err(bad("images are uploaded to text documents only"));
    }
    Ok(Json(store_asset(app.store(), &id, &body).map_err(bad)?))
}

pub async fn get_asset(State(app): State<App>, headers: HeaderMap, Path((id, hash)): Path<(String, String)>, Query(q): Q) -> ApiResult<Response> {
    app.reader(&headers, &q, &id)?;
    let (mime, bytes) = app.store().asset(&id, &hash).map_err(internal)?.ok_or(ApiError(StatusCode::NOT_FOUND, "image not found".into()))?;
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, max-age=31536000, immutable".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        bytes,
    )
        .into_response())
}

// ---- reading ----

/// Resolves `Sheet!A1:B2` (or `A1:B2` with a default sheet) to a sheet id and
/// a rectangle.
fn resolve(doc: &Doc, reference: &str, sheet: Option<&str>) -> Result<(u32, Rect), String> {
    let (named, rect) = a1::parse_ref(reference).ok_or_else(|| format!("cannot read '{reference}' as a range"))?;
    let id = match named.as_deref().or(sheet) {
        Some(name) => doc.sheet_id_by_name(name).ok_or_else(|| format!("no sheet named '{name}'"))?,
        None => doc.sheet_id_at(0).ok_or("the workbook has no sheet")?,
    };
    Ok((id, rect))
}

pub async fn range(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.reader(&headers, &q, &id)?;
    let reference = q.get("ref").or_else(|| q.get("range")).cloned().ok_or_else(|| bad("missing ?ref=Sheet1!A1:C10"))?;
    let sheet = q.get("sheet").cloned();
    let with_format = q.get("format").map_or(false, |v| v != "0");
    let out = app
        .rooms
        .with(&id, move |s| {
            let doc = s.sheet()?;
            let (sid, rect) = resolve(doc, &reference, sheet.as_deref())?;
            let mut v = doc.range_json(sid, &rect, with_format);
            v["rev"] = json!(s.rev());
            Ok::<Value, String>(v)
        })
        .await
        .map_err(room_err)?
        .map_err(bad)?;
    Ok(Json(out))
}

pub async fn export_xlsx(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    app.reader(&headers, &q, &id)?;
    let (name, bytes) = app
        .rooms
        .with(&id, |s| s.sheet().map(|doc| (doc.name(), pp_office_core::xlsx::export(doc))))
        .await
        .map_err(room_err)?
        .map_err(bad)?;
    let bytes = bytes.map_err(internal)?;
    let file: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    Ok((
        [
            (header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{file}.xlsx\"")),
        ],
        bytes,
    )
        .into_response())
}

pub async fn export_csv(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    app.reader(&headers, &q, &id)?;
    let sheet = q.get("sheet").cloned();
    let csv = app
        .rooms
        .with(&id, move |s| {
            let doc = s.sheet()?;
            let sid = match sheet.as_deref() {
                Some(name) => doc.sheet_id_by_name(name).ok_or_else(|| format!("no sheet named '{name}'"))?,
                None => doc.sheet_id_at(0).ok_or("the workbook has no sheet")?,
            };
            Ok::<String, String>(doc.csv(sid))
        })
        .await
        .map_err(room_err)?
        .map_err(bad)?;
    Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8")], csv).into_response())
}

// ---- writing ----

#[derive(Deserialize)]
pub struct OpsBody {
    ops: Vec<Op>,
    /// The revision the ops were written against; the latest when absent.
    base: Option<u64>,
}

fn submit_error(e: SubmitError) -> ApiError {
    match e {
        SubmitError::Invalid(m) => ApiError(StatusCode::UNPROCESSABLE_ENTITY, m),
        SubmitError::Stale => ApiError(StatusCode::CONFLICT, "base revision is too old; read the workbook again".into()),
        SubmitError::Storage(m) => internal(format!("could not save: {m}")),
    }
}

pub fn apply_ops(state: &mut RoomState, author: &str, base: Option<u64>, ops: Vec<Op>) -> Result<Value, SubmitError> {
    let base = base.unwrap_or(state.rev());
    let seq = state.submit(author, None, None, base, ops)?;
    Ok(json!({"rev": seq.rev, "ops": seq.tx}))
}

/// [`apply_ops`] for a caller who may only be allowed to comment.
pub fn apply_ops_as(state: &mut RoomState, who: &str, access: Access, base: Option<u64>, ops: Vec<Op>) -> Result<Value, SubmitError> {
    state.permit_tx(access, who, base.unwrap_or(state.rev()), &ops)?;
    apply_ops(state, who, base, ops)
}

pub async fn ops(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<OpsBody>) -> ApiResult<Json<Value>> {
    let who = app.commenter(&headers, &q, &id)?;
    if body.ops.is_empty() {
        return Err(bad("no ops"));
    }
    let out = app.rooms.with(&id, move |s| apply_ops_as(s, &who.name, who.access, body.base, body.ops)).await.map_err(room_err)?.map_err(submit_error)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct ValuesBody {
    /// Top-left cell or a range, with or without a sheet: `Sheet1!B2`.
    range: String,
    sheet: Option<String>,
    values: Vec<Vec<Value>>,
    /// Treat strings as a person typing them: "12" is a number, "1/2/2025" a
    /// date. Off by default: a string is text, unless it starts with `=`.
    #[serde(default)]
    parse: bool,
}

/// Turns a block of values into ops that write it at `range`.
pub fn values_to_ops(doc: &Doc, range: &str, sheet: Option<&str>, values: &[Vec<Value>], parse: bool) -> Result<Vec<Op>, String> {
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

pub async fn values(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<ValuesBody>) -> ApiResult<Json<Value>> {
    let who = app.writer(&headers, &q, &id)?;
    let out = app
        .rooms
        .with(&id, move |s| {
            let doc = s.sheet().map_err(SubmitError::Invalid)?;
            let ops = values_to_ops(doc, &body.range, body.sheet.as_deref(), &body.values, body.parse).map_err(SubmitError::Invalid)?;
            if ops.is_empty() {
                return Err(SubmitError::Invalid("no values".into()));
            }
            apply_ops(s, &who.name, None, ops)
        })
        .await
        .map_err(room_err)?
        .map_err(submit_error)?;
    Ok(Json(out))
}

// ---- history ----

pub async fn history(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.reader(&headers, &q, &id)?;
    let before = q.get("before").and_then(|s| s.parse().ok()).unwrap_or(u64::MAX);
    let limit = q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(100u32).min(1000);
    let entries = app.store().history(&id, before, limit).map_err(internal)?;
    let versions: Vec<Value> = app
        .store()
        .labelled_snapshots(&id)
        .map_err(internal)?
        .into_iter()
        .map(|(rev, ts, label)| json!({"rev": rev, "ts": ts, "label": label}))
        .collect();
    Ok(Json(json!({"entries": entries, "versions": versions})))
}

#[derive(Deserialize)]
pub struct VersionBody {
    label: String,
}

pub async fn name_version(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<VersionBody>) -> ApiResult<Json<Value>> {
    app.writer(&headers, &q, &id)?;
    let label = body.label.trim().to_string();
    if label.is_empty() {
        return Err(bad("a version needs a name"));
    }
    let store = app.store().clone();
    let doc_id = id.clone();
    let rev = app
        .rooms
        .with(&id, move |s| {
            let rev = s.rev();
            store.save_snapshot(&doc_id, rev, &s.snapshot(), Some(&label)).map(|_| rev)
        })
        .await
        .map_err(room_err)?
        .map_err(internal)?;
    Ok(Json(json!({"rev": rev})))
}

/// The document as it was at a revision: the snapshot before it plus the log.
pub fn doc_at(store: &Store, id: &str, rev: u64) -> Result<Content, String> {
    let meta = store.meta(id)?.ok_or("document not found")?;
    let (snap_rev, bytes) = store.snapshot(id, Some(rev))?.ok_or("document not found")?;
    Content::load(meta.kind, store, id, snap_rev, &bytes, rev)
}

pub async fn version_snapshot(State(app): State<App>, headers: HeaderMap, Path((id, rev)): Path<(String, u64)>, Query(q): Q) -> ApiResult<Response> {
    app.reader(&headers, &q, &id)?;
    let store = app.store().clone();
    let bytes = tokio::task::spawn_blocking(move || doc_at(&store, &id, rev).map(|d| d.snapshot()))
        .await
        .map_err(|e| internal(e.to_string()))?
        .map_err(internal)?;
    Ok(([(header::CONTENT_TYPE, "application/octet-stream".to_string()), (header::HeaderName::from_static("x-rev"), rev.to_string())], bytes).into_response())
}

/// A new workbook holding what this one held at a revision.
pub async fn version_copy(State(app): State<App>, headers: HeaderMap, Path((id, rev)): Path<(String, u64)>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.admin(&headers, &q)?;
    let meta = app.store().meta(&id).map_err(internal)?.ok_or(ApiError(StatusCode::NOT_FOUND, "document not found".into()))?;
    let store = app.store().clone();
    let from = id.clone();
    let content = tokio::task::spawn_blocking(move || doc_at(&store, &id, rev)).await.map_err(|e| internal(e.to_string()))?.map_err(internal)?;
    let made = create_doc(&app, &format!("{} (revision {rev})", meta.name), meta.kind, &content.snapshot()).map_err(internal)?;
    if let Some(to) = made["id"].as_str() {
        app.store().copy_assets(&from, to).map_err(internal)?;
    }
    Ok(Json(made))
}
