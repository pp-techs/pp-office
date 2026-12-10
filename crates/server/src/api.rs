//! The HTTP API: what agents, scripts and the host application call.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use pp_office_core::ops::Op;
use pp_office_text::TextDoc;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{Access, AuthConfig, Identity};
use crate::documents::{self, Failure};
use crate::rooms::{Content, Refusal, Rooms};
use crate::store::{Kind, Store};
use crate::thumbnails::{self, Thumbnails};

#[derive(Clone)]
pub struct App {
    pub rooms: Arc<Rooms>,
    pub auth: AuthConfig,
    pub thumbnails: Thumbnails,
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
impl From<Failure> for ApiError {
    fn from(f: Failure) -> ApiError {
        let status = match &f {
            Failure::Forbidden(_) => StatusCode::FORBIDDEN,
            Failure::NotFound => StatusCode::NOT_FOUND,
            Failure::Bad(_) => StatusCode::BAD_REQUEST,
            Failure::Refused(Refusal::Stale) => return ApiError(StatusCode::CONFLICT, "base revision is too old; read the workbook again".into()),
            Failure::Refused(Refusal::Storage(m)) => return internal(format!("could not save: {m}")),
            Failure::Refused(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Failure::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiError(status, f.to_string())
    }
}

type Q = Query<HashMap<String, String>>;

impl App {
    pub fn who(&self, headers: &HeaderMap, q: &HashMap<String, String>) -> ApiResult<Identity> {
        let who = self
            .auth
            .identify(headers, q.get("token").map(String::as_str), q.get("user").map(String::as_str))
            .map_err(|e| ApiError(StatusCode::UNAUTHORIZED, e))?;
        // Only tokens expire, and only tokens are revoked.
        if who.expires.is_some() && self.store().is_revoked(&who.user, who.doc.as_deref(), who.issued, crate::store::now_ms() / 1000).map_err(internal)? {
            return Err(ApiError(StatusCode::UNAUTHORIZED, "token revoked".into()));
        }
        Ok(who)
    }
    /// Who is asking, refused when they have less than `needs` on `doc`.
    fn on(&self, headers: &HeaderMap, q: &HashMap<String, String>, doc: &str, needs: Access) -> ApiResult<Identity> {
        let who = self.who(headers, q)?;
        documents::permit(&who, doc, needs)?;
        Ok(who)
    }
    fn admin(&self, headers: &HeaderMap, q: &HashMap<String, String>) -> ApiResult<Identity> {
        let who = self.who(headers, q)?;
        documents::permit_admin(&who)?;
        Ok(who)
    }
    fn store(&self) -> &Store {
        self.rooms.store()
    }
}

pub async fn health() -> Json<Value> {
    Json(json!({"ok": true, "version": env!("CARGO_PKG_VERSION")}))
}

/// What the caller may do beyond one document, for the editor's menus.
pub async fn me(State(app): State<App>, headers: HeaderMap, Query(q): Q) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    Ok(Json(json!({"name": who.name, "admin": who.admin, "download": who.download})))
}

#[derive(Deserialize, Default)]
pub struct CopyBody {
    name: Option<String>,
}

/// A new document with the content and images of this one, without its history.
pub async fn copy_doc(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, body: Option<Json<CopyBody>>) -> ApiResult<Json<Value>> {
    let who = app.admin(&headers, &q)?;
    let meta = app.store().meta(&id).map_err(internal)?.ok_or(ApiError(StatusCode::NOT_FOUND, "document not found".into()))?;
    let name = body.and_then(|b| b.0.name).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| meta.name.clone());
    if name.chars().count() > 200 {
        return Err(bad("a name has 1 to 200 characters"));
    }
    let snapshot = documents::in_room(&app, &id, |s| Ok(s.snapshot())).await?;
    let to = documents::new_id();
    // Images first, so the copy never points at one that is missing.
    app.store().copy_assets(&id, &to).map_err(internal)?;
    let mut made = documents::store_new(app.store(), &to, meta.kind, &name, &snapshot)?;
    // A workbook keeps its name inside the workbook, as an edit.
    if meta.kind == Kind::Sheet && name != meta.name {
        documents::in_room(&app, &to, move |s| documents::apply_in(s, &who, None, vec![Op::WorkbookName { name }]).map(|_| ())).await?;
        made = json!(app.store().meta(&to).map_err(internal)?);
    }
    Ok(Json(made))
}

pub async fn list_docs(State(app): State<App>, headers: HeaderMap, Query(q): Q) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    Ok(Json(json!({"docs": documents::list(&app, &who, None)?})))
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
    let who = app.admin(&headers, &q)?;
    let body = body.map(|b| b.0).unwrap_or_default();
    let kind = match body.kind.as_deref() {
        None => Kind::Sheet,
        Some(k) => Kind::parse(k).ok_or_else(|| bad(format!("unknown kind '{k}'; use 'sheet' or 'text'")))?,
    };
    Ok(Json(documents::create(&app, &who, kind, body.name.as_deref(), body.markdown.as_deref().unwrap_or(""))?))
}

/// A Word package names its main part in the zip directory, in plain text.
fn looks_like_docx(name: &str, body: &[u8]) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".docx") || (!lower.ends_with(".xlsx") && body.starts_with(b"PK") && body.windows(17).any(|w| w == b"word/document.xml"))
}

/// The signature of an OLE compound file: Office 97-2003 files (`.doc`, `.xls`)
/// and every Office file protected by a password.
fn is_ole(body: &[u8]) -> bool {
    body.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])
}

pub async fn import(State(app): State<App>, headers: HeaderMap, Query(q): Q, body: Bytes) -> ApiResult<Json<Value>> {
    app.admin(&headers, &q)?;
    let given = q.get("name").cloned().unwrap_or_default();
    if is_ole(&body) {
        return Err(bad("cannot read this file: it is protected by a password, or saved in the old Office format (.doc, .xls). Remove the password or save it as .docx or .xlsx, then import it again"));
    }
    if looks_like_docx(&given, &body) {
        return import_docx(app, &given, body).await;
    }
    if let Some(name) = [".csv", ".tsv"].iter().find_map(|ext| {
        let cut = given.len().checked_sub(ext.len())?;
        given.get(cut..)?.eq_ignore_ascii_case(ext).then(|| given[..cut].trim().to_string())
    }) {
        return import_csv(app, name, body).await;
    }
    let name = Some(given).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Imported spreadsheet".into());
    let name = name.trim_end_matches(".xlsx").to_string();
    let n = name.clone();
    // Reading a large file is work for a blocking thread.
    let doc = tokio::task::spawn_blocking(move || pp_office_core::xlsx::import(&body, &n))
        .await
        .map_err(|e| internal(e.to_string()))?
        .map_err(|e| bad(format!("cannot read this file as .xlsx: {e}")))?;
    Ok(Json(documents::store_new(app.store(), &documents::new_id(), Kind::Sheet, &name, &doc.snapshot())?))
}

/// A spreadsheet from a `.csv` or `.tsv`.
async fn import_csv(app: App, name: String, body: Bytes) -> ApiResult<Json<Value>> {
    let name = if name.is_empty() { "Imported spreadsheet".to_string() } else { name };
    let n = name.clone();
    let doc = tokio::task::spawn_blocking(move || pp_office_core::Doc::from_csv(&n, &body))
        .await
        .map_err(|e| internal(e.to_string()))?
        .map_err(|e| bad(format!("cannot read this file as .csv: {e}")))?;
    Ok(Json(documents::store_new(app.store(), &documents::new_id(), Kind::Sheet, &name, &doc.snapshot())?))
}

/// A text document from a `.docx`. The answer carries what was left out.
async fn import_docx(app: App, given: &str, body: Bytes) -> ApiResult<Json<Value>> {
    let name = given.trim().trim_end_matches(".docx").trim_end_matches(".DOCX").to_string();
    let name = if name.is_empty() { "Imported document".to_string() } else { name };
    let read = tokio::task::spawn_blocking(move || {
        let mut images: Vec<(String, &'static str, Vec<u8>)> = Vec::new();
        let mut keep = |bytes: Vec<u8>| -> Result<String, String> {
            let (hash, mime) = documents::check_image(&bytes)?;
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
    let id = documents::new_id();
    for (hash, mime, bytes) in &images {
        app.store().put_asset(&id, hash, mime, bytes).map_err(internal)?;
    }
    let mut out = documents::store_new(app.store(), &id, Kind::Text, &name, &snapshot)?;
    out["report"] = json!(report);
    Ok(Json(out))
}

pub async fn get_doc(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.on(&headers, &q, &id, Access::Read)?;
    let meta = app.store().meta(&id).map_err(internal)?.ok_or(ApiError(StatusCode::NOT_FOUND, "document not found".into()))?;
    let info = documents::in_room(&app, &id, |s| Ok(json!({"rev": s.rev(), "workbook": s.sheet().map(|d| d.sheets_json()).ok()}))).await?;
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
    let who = app.on(&headers, &q, &id, Access::Read)?;
    let (rev, kind, bytes) = documents::in_room(&app, &id, |s| Ok((s.rev(), s.content.kind(), s.snapshot()))).await?;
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
    // A browser cannot set headers on a socket, and a token in the address ends
    // up in logs: it may come as a subprotocol, `bearer.<token>`.
    let mut headers = headers;
    let offered = headers.get("sec-websocket-protocol").and_then(|v| v.to_str().ok());
    if let Some(token) = offered.and_then(|v| v.split(',').find_map(|p| p.trim().strip_prefix("bearer."))) {
        if let Ok(value) = format!("Bearer {token}").parse() {
            headers.insert(header::AUTHORIZATION, value);
        }
    }
    let who = app.on(&headers, &q, &id, Access::Read)?;
    let since = q.get("since").and_then(|s| s.parse().ok()).unwrap_or(0);
    let rooms = app.rooms.clone();
    Ok(ws.protocols(["pp-office"]).max_message_size(16 << 20).on_upgrade(move |socket| crate::ws::serve(socket, rooms, id, who, since)))
}

#[derive(Deserialize)]
pub struct RevokeBody {
    /// The `sub` of the tokens to refuse.
    sub: String,
    /// One document; every one when absent.
    doc: Option<String>,
}

/// For the host: somebody has lost access and must not wait for their token to
/// expire.
pub async fn revoke(State(app): State<App>, headers: HeaderMap, Query(q): Q, Json(body): Json<RevokeBody>) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    // The API key only (or an open server): a token cannot lock others out.
    if who.expires.is_some() {
        return Err(ApiError(StatusCode::FORBIDDEN, "needs the API key".into()));
    }
    app.store().revoke(&body.sub, body.doc.as_deref().unwrap_or(""), crate::store::now_ms() / 1000).map_err(internal)?;
    app.rooms.kick(&body.sub, body.doc.as_deref());
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct RenameBody {
    name: String,
}

pub async fn rename(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<RenameBody>) -> ApiResult<Json<Value>> {
    let who = app.on(&headers, &q, &id, Access::Write)?;
    let name = body.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(bad("a name has 1 to 200 characters"));
    }
    let store = app.store().clone();
    documents::in_room(&app, &id, move |s| match s.content.kind() {
        // A workbook keeps its name inside the workbook, as an edit.
        // A name the workbook will not take is a bad request.
        Kind::Sheet => documents::apply_in(s, &who, None, vec![Op::WorkbookName { name }]).map(|_| ()).map_err(|e| match e {
            Failure::Refused(Refusal::Invalid(m)) => Failure::Bad(m),
            e => e,
        }),
        Kind::Text => {
            store.rename(&s.id, &name).map_err(Failure::Internal)?;
            s.notify(json!({"t": "renamed", "name": name}).to_string());
            Ok(())
        }
    })
    .await?;
    Ok(Json(json!(app.store().meta(&id).map_err(internal)?)))
}

// ---- text documents: reading and editing as Markdown ----

/// A reader of a text document, for its exports.
fn text_reader(app: &App, headers: &HeaderMap, q: &HashMap<String, String>, id: &str) -> ApiResult<()> {
    documents::permit_download(&app.who(headers, q)?, id)?;
    Ok(documents::expect_kind(app, id, Kind::Text)?)
}

/// What an export reads out of the open text document.
async fn read_text_room<T: Send + 'static>(app: &App, id: &str, f: impl FnOnce(&TextDoc) -> T + Send + 'static) -> ApiResult<T> {
    Ok(documents::in_room(app, id, |s| s.text().map(f).map_err(Failure::Bad)).await?)
}

pub async fn content(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    let format = q.get("format").cloned().unwrap_or_else(|| "markdown".into());
    Ok(Json(documents::read_text(&app, &who, &id, format).await?))
}

#[derive(Deserialize)]
pub struct EditBody {
    edits: Vec<pp_office_text::Edit>,
    /// Makes a retried request harmless: a key already applied is not applied again.
    key: Option<String>,
}

pub async fn edit_text(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<EditBody>) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    Ok(Json(documents::edit_text(&app, &who, &id, body.edits, body.key).await?))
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
    text_reader(&app, &headers, &q, &id)?;
    let name = app.store().meta(&id).map_err(internal)?.map(|m| m.name).unwrap_or_default();
    let md = read_text_room(&app, &id, |d| d.markdown()).await?;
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
    text_reader(&app, &headers, &q, &id)?;
    let name = app.store().meta(&id).map_err(internal)?.map(|m| m.name).unwrap_or_default();
    let (blocks, setup) = read_text_room(&app, &id, |d| (d.blocks(), d.page())).await?;
    let store = app.store().clone();
    let page = pp_office_text::html::page(&name, &blocks, &setup, &|src| inline_image(&store, &id, src));
    Ok(attachment("text/html; charset=utf-8", &name, "html", page.into_bytes()))
}

pub async fn export_docx(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    text_reader(&app, &headers, &q, &id)?;
    let name = app.store().meta(&id).map_err(internal)?.map(|m| m.name).unwrap_or_default();
    let (blocks, setup, threads) = read_text_room(&app, &id, |d| (d.blocks(), d.page(), d.threads())).await?;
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

pub async fn upload_asset(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, body: Bytes) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    Ok(Json(documents::store_image(&app, &who, &id, &body)?))
}

pub async fn get_asset(State(app): State<App>, headers: HeaderMap, Path((id, hash)): Path<(String, String)>, Query(q): Q) -> ApiResult<Response> {
    app.on(&headers, &q, &id, Access::Read)?;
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

// ---- thumbnails ----

/// Whether the caller's copy, named in `If-None-Match`, is this one.
fn has_it(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .any(|v| v == "*" || v.strip_prefix("W/").unwrap_or(v) == etag)
}

/// The picture a host shows for a document: PNG, long edge 256 pixels. Anyone
/// who may read the document may have it. 404 when there is none to give.
pub async fn thumbnail(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    app.on(&headers, &q, &id, Access::Read)?;
    let picture = thumbnails::get(&app, &id).await?.ok_or(ApiError(StatusCode::NOT_FOUND, "no thumbnail".into()))?;
    let etag = format!("\"{}-{}\"", picture.rev, picture.renderer);
    // The address stays the same when the document changes, so a cache asks
    // every time and is mostly told nothing is new.
    let cached = has_it(&headers, &etag);
    let common = [
        (header::ETAG, etag),
        (header::CACHE_CONTROL, "private, no-cache".to_string()),
        (header::HeaderName::from_static("x-rev"), picture.rev.to_string()),
    ];
    if cached {
        return Ok((StatusCode::NOT_MODIFIED, common).into_response());
    }
    Ok((common, [(header::CONTENT_TYPE, "image/png"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], picture.png).into_response())
}

// ---- reading ----

pub async fn range(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    let who = app.on(&headers, &q, &id, Access::Read)?;
    let reference = q.get("ref").or_else(|| q.get("range")).cloned().ok_or_else(|| bad("missing ?ref=Sheet1!A1:C10"))?;
    let formatted = q.get("format").map_or(false, |v| v != "0");
    Ok(Json(documents::read_range(&app, &who, &id, reference, q.get("sheet").cloned(), formatted).await?))
}

pub async fn export_xlsx(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Response> {
    documents::permit_download(&app.who(&headers, &q)?, &id)?;
    let (name, bytes) = documents::in_room(&app, &id, |s| s.sheet().map(|doc| (doc.name(), pp_office_core::xlsx::export(doc))).map_err(Failure::Bad)).await?;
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
    let who = app.who(&headers, &q)?;
    let csv = documents::export_csv(&app, &who, &id, q.get("sheet").cloned()).await?;
    Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8")], csv).into_response())
}

// ---- writing ----

#[derive(Deserialize)]
pub struct OpsBody {
    ops: Vec<Op>,
    /// The revision the ops were written against; the latest when absent.
    base: Option<u64>,
}

pub async fn ops(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<OpsBody>) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    Ok(Json(documents::apply_ops(&app, &who, &id, body.base, body.ops).await?))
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

pub async fn values(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q, Json(body): Json<ValuesBody>) -> ApiResult<Json<Value>> {
    let who = app.who(&headers, &q)?;
    Ok(Json(documents::write_values(&app, &who, &id, body.range, body.sheet, body.values, body.parse).await?))
}

// ---- history ----

pub async fn history(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>, Query(q): Q) -> ApiResult<Json<Value>> {
    app.on(&headers, &q, &id, Access::Read)?;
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
    app.on(&headers, &q, &id, Access::Write)?;
    let label = body.label.trim().to_string();
    if label.is_empty() {
        return Err(bad("a version needs a name"));
    }
    let store = app.store().clone();
    let doc_id = id.clone();
    let rev = documents::in_room(&app, &id, move |s| {
        let rev = s.rev();
        store.save_snapshot(&doc_id, rev, &s.snapshot(), Some(&label)).map(|_| rev).map_err(Failure::Internal)
    })
    .await?;
    Ok(Json(json!({"rev": rev})))
}

/// The document as it was at a revision: the snapshot before it plus the log.
pub fn doc_at(store: &Store, id: &str, rev: u64) -> Result<Content, String> {
    let meta = store.meta(id)?.ok_or("document not found")?;
    let (snap_rev, bytes) = store.snapshot(id, Some(rev))?.ok_or("document not found")?;
    Content::load(meta.kind, store, id, snap_rev, &bytes, rev)
}

pub async fn version_snapshot(State(app): State<App>, headers: HeaderMap, Path((id, rev)): Path<(String, u64)>, Query(q): Q) -> ApiResult<Response> {
    app.on(&headers, &q, &id, Access::Read)?;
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
    let made = documents::store_new(app.store(), &documents::new_id(), meta.kind, &format!("{} (revision {rev})", meta.name), &content.snapshot())?;
    if let Some(to) = made["id"].as_str() {
        app.store().copy_assets(&from, to).map_err(internal)?;
    }
    Ok(Json(made))
}

#[cfg(test)]
mod tests {
    use super::is_ole;

    #[test]
    fn old_and_protected_office_files_are_told_apart() {
        assert!(is_ole(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0]));
        assert!(!is_ole(b"PK\x03\x04"));
        assert!(!is_ole(b""));
    }
}
