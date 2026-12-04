//! Browsers send `Origin` on cross-site requests and on every socket. A page
//! from somewhere else must not drive this server through its visitor's
//! browser, above all when the server is open. Agents and services send no
//! `Origin` and are not affected.

use axum::extract::{Request, State};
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

fn loopback(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    name.eq_ignore_ascii_case("localhost") || name.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub async fn local_host(State(on): State<bool>, req: Request, next: Next) -> Response {
    if on && !req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).is_none_or(loopback) {
        return (StatusCode::FORBIDDEN, axum::Json(serde_json::json!({"error": "this open server answers to loopback names only"}))).into_response();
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
    use super::{allowed, loopback};

    #[test]
    fn loopback_names() {
        for host in ["127.0.0.1:8787", "localhost", "LocalHost:80", "[::1]:8787"] {
            assert!(loopback(host), "{host}");
        }
        for host in ["evil.example:8787", "10.0.0.2", "localhost.evil.example", "127.0.0.1.nip.io"] {
            assert!(!loopback(host), "{host}");
        }
    }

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
