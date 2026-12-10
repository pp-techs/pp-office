//! pp-office server: spreadsheets edited live by people and agents.

mod api;
mod auth;
mod comments;
mod documents;
mod mcp;
mod origin;
mod rooms;
mod store;
mod thumbnails;
mod ws;

use std::net::SocketAddr;
use std::path::PathBuf;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::Router;
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let addr: SocketAddr = env("PP_OFFICE_ADDR").unwrap_or_else(|| "127.0.0.1:8787".into()).parse()?;
    let data = PathBuf::from(env("PP_OFFICE_DATA").unwrap_or_else(|| "data".into()));
    let web = PathBuf::from(env("PP_OFFICE_WEB_DIR").unwrap_or_else(|| "web/dist".into()));
    let auth = auth::AuthConfig { secret: env("PP_OFFICE_SECRET"), api_key: env("PP_OFFICE_API_KEY") };
    // `backup <file>`: a consistent copy of the database, safe while a server runs.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["backup", dest] => {
            store::backup(&data.join("pp-office.db"), std::path::Path::new(dest)).map_err(anyhow::Error::msg)?;
            println!("backup written to {dest}");
            return Ok(());
        }
        _ => anyhow::bail!("usage: pp-office-server [backup <file>]"),
    }
    if auth.is_open() {
        if !addr.ip().is_loopback() && env("PP_OFFICE_ALLOW_OPEN").is_none() {
            anyhow::bail!("refusing to listen on {addr} without credentials: set PP_OFFICE_SECRET or PP_OFFICE_API_KEY, or PP_OFFICE_ALLOW_OPEN=1 to let anyone who reaches it read and edit everything");
        }
        tracing::warn!("no PP_OFFICE_SECRET or PP_OFFICE_API_KEY set: anybody who can reach this server can read and edit every workbook");
    }

    // One server per data directory: two writing the same database would each
    // order the edits their own way.
    std::fs::create_dir_all(&data)?;
    let lock = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(data.join("pp-office.lock"))?;
    if let Err(e) = lock.try_lock() {
        anyhow::bail!("another pp-office server is already using {}: {e}", data.display());
    }

    let store = store::Store::open(&data.join("pp-office.db"), env("PP_OFFICE_FULLFSYNC").is_some()).map_err(anyhow::Error::msg)?;
    let rooms = rooms::Rooms::new(store);
    let auth_open = auth.is_open();
    let app = api::App { rooms: rooms.clone(), auth, thumbnails: Default::default() };

    let api = Router::new()
        .route("/health", get(api::health))
        .route("/docs", get(api::list_docs).post(api::create))
        .route("/docs/import", post(api::import))
        .route("/me", get(api::me))
        .route("/revoke", post(api::revoke))
        .route("/docs/{id}/copy", post(api::copy_doc))
        .route("/docs/{id}", get(api::get_doc).delete(api::delete_doc).patch(api::rename))
        .route("/docs/{id}/assets", post(api::upload_asset))
        .route("/docs/{id}/assets/{hash}", get(api::get_asset))
        .route("/docs/{id}/content", get(api::content))
        .route("/docs/{id}/edit", post(api::edit_text))
        .route("/docs/{id}/thumbnail.png", get(api::thumbnail))
        .route("/docs/{id}/export.md", get(api::export_md))
        .route("/docs/{id}/export.html", get(api::export_html))
        .route("/docs/{id}/export.docx", get(api::export_docx))
        .route("/docs/{id}/snapshot", get(api::snapshot))
        .route("/docs/{id}/ws", get(api::socket))
        .route("/docs/{id}/range", get(api::range))
        .route("/docs/{id}/ops", post(api::ops))
        .route("/docs/{id}/values", post(api::values))
        .route("/docs/{id}/export.xlsx", get(api::export_xlsx))
        .route("/docs/{id}/export.csv", get(api::export_csv))
        .route("/docs/{id}/history", get(api::history))
        .route("/docs/{id}/versions", post(api::name_version))
        .route("/docs/{id}/versions/{rev}/snapshot", get(api::version_snapshot))
        .route("/docs/{id}/versions/{rev}/copy", post(api::version_copy));

    // Open and on loopback: only loopback names reach it, so a page cannot
    // point its own domain here (DNS rebinding).
    let local_only = auth_open && env("PP_OFFICE_ALLOW_OPEN").is_none();
    let framing = env("PP_OFFICE_EMBED_ORIGINS").and_then(|o| origin::frame_ancestors(&o));
    let router = Router::new()
        .nest("/api", api)
        .route("/mcp", post(mcp::handle))
        .fallback_service(ServeDir::new(&web).fallback(ServeFile::new(web.join("index.html"))))
        .layer(DefaultBodyLimit::max(64 << 20))
        .layer(CompressionLayer::new())
        .layer(axum::middleware::from_fn(origin::same_origin))
        .layer(axum::middleware::from_fn_with_state(local_only, origin::local_host))
        .layer(axum::middleware::map_response(move |mut res: axum::response::Response| {
            let framing = framing.clone();
            async move {
                if let Some(value) = framing {
                    res.headers_mut().insert(axum::http::header::CONTENT_SECURITY_POLICY, value);
                }
                res
            }
        }))
        .with_state(app);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("pp-office listening on http://{addr} (data: {})", data.display());
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let ctrl_c = tokio::signal::ctrl_c();
            #[cfg(unix)]
            {
                let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
                tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
            }
            #[cfg(not(unix))]
            {
                let _ = ctrl_c.await;
            }
        })
        .await?;
    // Every open workbook is saved before the process leaves.
    tokio::task::spawn_blocking(move || rooms.close_all()).await?;
    drop(lock);
    // Sockets still open are dropped here; the pages reconnect to the next server.
    std::process::exit(0);
}
