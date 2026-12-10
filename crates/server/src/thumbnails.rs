//! The thumbnail of each document, drawn here from what the server holds when it
//! is asked for after the document changed. Nobody uploads one, so documents
//! made by imports and agents have one too.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Duration;

use pp_office_text::model::{Block, PageSetup};
use tokio::sync::Semaphore;

use crate::api::App;
use crate::documents::{Failure, Outcome};
use crate::rooms::Content;
use crate::store::{Store, Thumbnail};

/// How long a request for a changed document waits for the new picture before
/// it is given the old one. Drawing mostly takes milliseconds.
const PATIENCE: Duration = Duration::from_secs(2);
/// Pictures drawn at once, so that a screen full of new files does not take
/// every core from people editing.
const AT_ONCE: usize = 2;

#[derive(Clone)]
pub struct Thumbnails {
    turns: Arc<Semaphore>,
}

impl Default for Thumbnails {
    fn default() -> Self {
        Thumbnails { turns: Arc::new(Semaphore::new(AT_ONCE)) }
    }
}

fn current(t: &Thumbnail, rev: u64) -> bool {
    t.renderer == pp_office_thumb::VERSION && t.rev >= rev
}

/// The thumbnail of a document: of its latest revision when that can be had in
/// good time, otherwise the one drawn before. `None` when there is none at all
/// because the document cannot be drawn.
pub async fn get(app: &App, id: &str) -> Outcome<Option<Thumbnail>> {
    let store = app.rooms.store();
    let meta = store.meta(id).map_err(Failure::Internal)?.ok_or(Failure::NotFound)?;
    let stored = store.thumbnail(id).map_err(Failure::Internal)?;
    if stored.as_ref().is_some_and(|t| current(t, meta.rev)) {
        return Ok(stored);
    }
    // A task of its own: the picture is finished and kept even when this
    // request stops waiting for it.
    let drawing = tokio::spawn(redraw(app.clone(), id.to_string()));
    let drawn = match &stored {
        None => drawing.await.ok(),
        Some(_) => tokio::time::timeout(PATIENCE, drawing).await.ok().and_then(Result::ok),
    };
    Ok(drawn.flatten().or(stored))
}

/// Draws a document and keeps the picture.
async fn redraw(app: App, id: String) -> Option<Thumbnail> {
    let _turn = app.thumbnails.turns.acquire().await.ok()?;
    let store = app.rooms.store();
    let meta = store.meta(&id).ok()??;
    // Whoever had the turn before may have drawn this one.
    if let Some(t) = store.thumbnail(&id).ok()?.filter(|t| current(t, meta.rev)) {
        return Some(t);
    }
    let drawn = draw(&app, &id).await.and_then(|t| store.put_thumbnail(&id, &t).map(|_| t));
    drawn.map_err(|e| tracing::warn!(doc = %id, "no thumbnail: {e}")).ok()
}

/// What was read out of a document: a workbook is drawn straight from the
/// engine, a text document from a copy of its content.
enum Read {
    Drawn(Result<Vec<u8>, String>),
    Text(Vec<Block>, PageSetup),
}

fn read(content: &Content) -> (u64, Read) {
    let read = match content {
        // This can run on the room's own thread, which a panic would take down.
        Content::Sheet(room) => Read::Drawn(catch_unwind(AssertUnwindSafe(|| pp_office_thumb::workbook(&room.doc))).unwrap_or_else(|_| Err("drawing failed".into()))),
        Content::Text(room) => Read::Text(room.doc.blocks(), room.doc.page()),
    };
    (content.rev(), read)
}

/// The document from disk, without opening a room that would stay open.
fn load(store: &Store, id: &str) -> Result<Content, String> {
    let meta = store.meta(id)?.ok_or("document not found")?;
    let (rev, bytes) = store.snapshot(id, None)?.ok_or("document has no snapshot")?;
    Content::load(meta.kind, store, id, rev, &bytes, u64::MAX)
}

async fn draw(app: &App, id: &str) -> Result<Thumbnail, String> {
    let (store, doc) = (app.rooms.store().clone(), id.to_string());
    let open = app.rooms.with_open(id, |s| read(&s.content)).await;
    tokio::task::spawn_blocking(move || {
        let (rev, read) = match open {
            Some(read) => read,
            None => read(&load(&store, &doc)?),
        };
        let png = match read {
            Read::Drawn(png) => png?,
            Read::Text(blocks, setup) => {
                let image = |src: &str| store.asset(&doc, src.strip_prefix("asset:")?).ok().flatten().map(|(_, bytes)| bytes);
                pp_office_thumb::text_document(&blocks, &setup, &image)?
            }
        };
        Ok(Thumbnail { rev, renderer: pp_office_thumb::VERSION, png })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use axum::extract::{Path, Query, State};
    use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
    use axum::response::Response;
    use serde_json::json;

    use super::*;
    use crate::api;
    use crate::auth::{Access, AuthConfig, Identity};
    use crate::documents;
    use crate::rooms::Rooms;
    use crate::store::Kind;

    fn app() -> App {
        let dir = std::env::temp_dir().join(format!("pp-office-thumb-{}", uuid::Uuid::new_v4().simple()));
        let auth = AuthConfig { api_key: Some("key".into()), secret: Some("secret".into()) };
        App { rooms: Rooms::new(Store::open(&dir.join("t.db"), false).unwrap()), auth, thumbnails: Default::default() }
    }

    fn writer() -> Identity {
        Identity { user: "u".into(), name: "Binh".into(), doc: None, access: Access::Write, admin: true, expires: None, issued: None, download: true }
    }

    fn made(app: &App, kind: Kind) -> String {
        documents::create(app, &writer(), kind, None, "# Xin chào").unwrap()["id"].as_str().unwrap().to_string()
    }

    async fn edit(app: &App, id: &str, kind: Kind) {
        match kind {
            Kind::Sheet => {
                documents::write_values(app, &writer(), id, "A1".into(), None, vec![vec![json!("Đã sửa")]], false).await.unwrap();
            }
            Kind::Text => {
                let edit = serde_json::from_value(json!({"op": "append", "markdown": "Đã sửa"})).unwrap();
                documents::edit_text(app, &writer(), id, vec![edit], None).await.unwrap();
            }
        }
    }

    /// `GET /docs/{id}/thumbnail.png` with a bearer credential: the status,
    /// the `ETag` and the body.
    async fn fetch(app: &App, id: &str, bearer: &str, if_none_match: Option<&str>) -> (StatusCode, String, Vec<u8>) {
        let mut headers = HeaderMap::new();
        if !bearer.is_empty() {
            headers.insert(header::AUTHORIZATION, HeaderValue::from_str(&format!("Bearer {bearer}")).unwrap());
        }
        if let Some(tag) = if_none_match {
            headers.insert(header::IF_NONE_MATCH, HeaderValue::from_str(tag).unwrap());
        }
        let res: Response = match api::thumbnail(State(app.clone()), headers, Path(id.to_string()), Query(Default::default())).await {
            Ok(res) => res,
            Err(e) => return (e.0, String::new(), vec![]),
        };
        let status = res.status();
        if status == StatusCode::OK {
            assert_eq!(res.headers()[header::CONTENT_TYPE], "image/png");
        }
        assert_eq!(res.headers()[header::CACHE_CONTROL], "private, no-cache");
        let etag = res.headers()[header::ETAG].to_str().unwrap().to_string();
        (status, etag, axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap().to_vec())
    }

    #[tokio::test]
    async fn a_new_document_of_either_kind_has_one_before_anybody_opens_it() {
        let app = app();
        for kind in [Kind::Text, Kind::Sheet] {
            let id = made(&app, kind);
            let (status, etag, png) = fetch(&app, &id, "key", None).await;
            assert_eq!(status, StatusCode::OK, "{kind:?}");
            assert_eq!(etag, format!("\"0-{}\"", pp_office_thumb::VERSION));
            assert!(png.starts_with(b"\x89PNG"));
            assert!(app.rooms.with_open(&id, |_| ()).await.is_none(), "drawing opens no room");
        }
    }

    #[tokio::test]
    async fn the_same_revision_is_not_sent_twice_and_a_new_one_is() {
        let app = app();
        for kind in [Kind::Text, Kind::Sheet] {
            let id = made(&app, kind);
            let (_, first, before) = fetch(&app, &id, "key", None).await;
            for asked in [first.clone(), format!("W/{first}"), format!("\"other\", {first}")] {
                let (status, etag, body) = fetch(&app, &id, "key", Some(&asked)).await;
                assert_eq!((status, etag, body.len()), (StatusCode::NOT_MODIFIED, first.clone(), 0), "{asked}");
            }
            edit(&app, &id, kind).await;
            let (status, second, after) = fetch(&app, &id, "key", Some(&first)).await;
            assert_eq!(status, StatusCode::OK, "{kind:?}");
            assert_eq!(second, format!("\"1-{}\"", pp_office_thumb::VERSION));
            assert_ne!(before, after);
        }
    }

    #[tokio::test]
    async fn the_old_picture_is_given_while_the_new_one_is_not_ready() {
        let app = app();
        let id = made(&app, Kind::Text);
        let (_, first, before) = fetch(&app, &id, "key", None).await;
        edit(&app, &id, Kind::Text).await;
        // Every turn is taken, so nothing can be drawn.
        let busy = app.thumbnails.turns.clone().acquire_many_owned(AT_ONCE as u32).await.unwrap();
        let (status, etag, body) = fetch(&app, &id, "key", None).await;
        assert_eq!((status, etag, body), (StatusCode::OK, first.clone(), before));
        drop(busy);
        let (_, etag, _) = fetch(&app, &id, "key", None).await;
        assert_ne!(etag, first);
    }

    #[tokio::test]
    async fn a_picture_from_an_older_renderer_is_drawn_again() {
        let app = app();
        let id = made(&app, Kind::Text);
        app.rooms.store().put_thumbnail(&id, &Thumbnail { rev: 0, renderer: 0, png: b"old".to_vec() }).unwrap();
        let (_, etag, png) = fetch(&app, &id, "key", None).await;
        assert_eq!(etag, format!("\"0-{}\"", pp_office_thumb::VERSION));
        assert!(png.starts_with(b"\x89PNG"));
    }

    #[tokio::test]
    async fn a_closed_document_is_drawn_from_disk() {
        let app = app();
        let id = made(&app, Kind::Sheet);
        edit(&app, &id, Kind::Sheet).await;
        app.rooms.close(&id);
        let (status, etag, _) = fetch(&app, &id, "key", None).await;
        assert_eq!((status, etag), (StatusCode::OK, format!("\"1-{}\"", pp_office_thumb::VERSION)));
    }

    #[tokio::test]
    async fn only_somebody_who_may_read_the_document_gets_it() {
        let app = app();
        let id = made(&app, Kind::Text);
        assert_eq!(fetch(&app, &id, "", None).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(fetch(&app, &id, "wrong", None).await.0, StatusCode::UNAUTHORIZED);
        let exp = crate::store::now_ms() / 1000 + 60;
        let reader = crate::auth::tests::sign("secret", json!({"sub": "u", "doc": id, "mode": "read", "download": false, "exp": exp}));
        assert_eq!(fetch(&app, &id, &reader, None).await.0, StatusCode::OK);
        let elsewhere = crate::auth::tests::sign("secret", json!({"sub": "u", "doc": "other", "mode": "write", "exp": exp}));
        assert_eq!(fetch(&app, &id, &elsewhere, None).await.0, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn it_goes_with_the_document() {
        let app = app();
        let id = made(&app, Kind::Text);
        let (_, etag, _) = fetch(&app, &id, "key", None).await;
        let drawn = app.rooms.store().thumbnail(&id).unwrap().unwrap();
        assert!(app.rooms.store().delete(&id).unwrap());
        assert!(app.rooms.store().thumbnail(&id).unwrap().is_none());
        assert_eq!(fetch(&app, &id, "key", Some(&etag)).await.0, StatusCode::NOT_FOUND);
        // One finished after the delete is not kept.
        app.rooms.store().put_thumbnail(&id, &drawn).unwrap();
        assert!(app.rooms.store().thumbnail(&id).unwrap().is_none());
        assert_eq!(fetch(&app, "nothing", "key", None).await.0, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn a_picture_of_an_earlier_revision_does_not_replace_a_later_one() {
        let app = app();
        let id = made(&app, Kind::Text);
        let at = |rev| Thumbnail { rev, renderer: 1, png: vec![rev as u8] };
        app.rooms.store().put_thumbnail(&id, &at(5)).unwrap();
        app.rooms.store().put_thumbnail(&id, &at(3)).unwrap();
        assert_eq!(app.rooms.store().thumbnail(&id).unwrap().unwrap().rev, 5);
    }

    #[tokio::test]
    async fn a_copy_has_a_picture_of_its_own() {
        let app = app();
        let id = made(&app, Kind::Text);
        let (_, _, original) = fetch(&app, &id, "key", None).await;
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer key"));
        let copy = api::copy_doc(State(app.clone()), headers, Path(id.clone()), Query(Default::default()), None).await.map_err(|e| e.1).unwrap();
        let copy = copy.0["id"].as_str().unwrap().to_string();
        let (status, _, png) = fetch(&app, &copy, "key", None).await;
        assert_eq!((status, png), (StatusCode::OK, original));
    }
}
