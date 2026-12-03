//! Browsers send `Origin` on cross-site requests and on every socket. A page
//! from somewhere else must not drive this server through its visitor's
//! browser, above all when the server is open. Agents and services send no
//! `Origin` and are not affected.

use axum::extract::Request;
use axum::http::{header, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

fn allowed(origin: Option<&str>, host: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(origin) => origin.split_once("://").is_some_and(|(_, from)| Some(from) == host),
    }
}

pub async fn same_origin(req: Request, next: Next) -> Response {
    let ok = {
        let text = |name| req.headers().get(name).map(|v| v.to_str().unwrap_or(""));
        allowed(text(header::ORIGIN), text(header::HOST))
    };
    if !ok {
        return (StatusCode::FORBIDDEN, axum::Json(serde_json::json!({"error": "cross-origin request refused"}))).into_response();
    }
    next.run(req).await
}

/// With `PP_OFFICE_EMBED_ORIGINS` set, only those pages (and this server's
/// own) may put the editor in a frame.
pub fn frame_ancestors(origins: &str) -> Option<axum::http::HeaderValue> {
    let list: Vec<&str> = origins.split([' ', ',']).filter(|o| !o.is_empty()).collect();
    if list.is_empty() {
        return None;
    }
    format!("frame-ancestors 'self' {}", list.join(" ")).parse().ok()
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_the_servers_own_pages() {
        let host = Some("127.0.0.1:8787");
        assert!(allowed(None, host));
        assert!(allowed(Some("http://127.0.0.1:8787"), host));
        assert!(!allowed(Some("http://evil.example"), host));
        assert!(!allowed(Some("http://127.0.0.1:3000"), host));
        assert!(!allowed(Some("null"), host));
    }
}
