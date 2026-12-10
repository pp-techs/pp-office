//! Who is asking, and what they may do.
//!
//! pp-office does not keep users. The application that embeds it signs a
//! short-lived token for each person (HS256 JWT with the shared secret) saying
//! who they are and which workbook they may read or edit. Server-side callers
//! (agents, the host application itself) use the API key.

use axum::http::HeaderMap;
use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::Sha256;

/// What somebody may do with a document. Each level includes the ones before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Read,
    /// Reads, and starts, answers and resolves comment threads.
    Comment,
    Write,
}

impl Access {
    /// The `mode` of a token. Anything unknown, or nothing, only reads.
    fn from_mode(mode: Option<&str>) -> Access {
        match mode {
            Some("write" | "rw") => Access::Write,
            Some("comment") => Access::Comment,
            _ => Access::Read,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Access::Read => "read",
            Access::Comment => "comment",
            Access::Write => "write",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Identity {
    pub user: String,
    pub name: String,
    /// The one workbook the token is for; `None` for all of them.
    pub doc: Option<String>,
    pub access: Access,
    /// May take the document away as a file. Withheld only by `download: false`.
    pub download: bool,
    /// May create, list and delete workbooks.
    pub admin: bool,
    /// When the token stops counting, in seconds since 1970; `None` for the API key.
    pub expires: Option<i64>,
    /// The token's `iat`, in seconds; what revocation goes by.
    pub issued: Option<i64>,
}

impl Identity {
    /// As the author of an edit.
    pub fn author(&self) -> crate::rooms::Author<'_> {
        crate::rooms::Author { name: &self.name, access: self.access }
    }
    pub fn may_read(&self, doc: &str) -> bool {
        self.doc.as_deref().map_or(true, |d| d == doc)
    }
    pub fn may_comment(&self, doc: &str) -> bool {
        self.access >= Access::Comment && self.may_read(doc)
    }
    pub fn may_write(&self, doc: &str) -> bool {
        self.access == Access::Write && self.may_read(doc)
    }
}

/// Who a server-side caller says it acts for. Read as UTF-8: names are not
/// always ASCII.
fn x_user(headers: &HeaderMap) -> Option<String> {
    let value = std::str::from_utf8(headers.get("x-user")?.as_bytes()).ok()?;
    Some(value.to_string()).filter(|n| !n.trim().is_empty())
}

#[derive(Clone, Default)]
pub struct AuthConfig {
    pub secret: Option<String>,
    pub api_key: Option<String>,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    name: Option<String>,
    doc: Option<String>,
    mode: Option<String>,
    exp: Option<i64>,
    iat: Option<i64>,
    admin: Option<bool>,
    download: Option<bool>,
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl AuthConfig {
    /// Open when neither a secret nor a key is set: for development only.
    pub fn is_open(&self) -> bool {
        self.secret.is_none() && self.api_key.is_none()
    }

    fn verify_jwt(&self, token: &str) -> Result<Identity, String> {
        let secret = self.secret.as_ref().ok_or("tokens are not enabled")?;
        let mut parts = token.split('.');
        let (Some(h), Some(p), Some(s), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
            return Err("malformed token".into());
        };
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let header: serde_json::Value = serde_json::from_slice(&b64.decode(h).map_err(|_| "malformed token")?).map_err(|_| "malformed token")?;
        if header.get("alg").and_then(|a| a.as_str()) != Some("HS256") {
            return Err("unsupported token algorithm".into());
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|_| "bad secret")?;
        mac.update(format!("{h}.{p}").as_bytes());
        let sig = b64.decode(s).map_err(|_| "malformed token")?;
        mac.verify_slice(&sig).map_err(|_| "bad token signature")?;
        let claims: Claims = serde_json::from_slice(&b64.decode(p).map_err(|_| "malformed token")?).map_err(|_| "malformed token claims")?;
        let now = crate::store::now_ms() / 1000;
        match claims.exp {
            Some(exp) if exp > now => {}
            Some(_) => return Err("token expired".into()),
            None => return Err("token without expiry".into()),
        }
        Ok(Identity {
            name: claims.name.unwrap_or_else(|| claims.sub.clone()),
            user: claims.sub,
            doc: claims.doc.filter(|d| d != "*"),
            access: Access::from_mode(claims.mode.as_deref()),
            // Creating and deleting are writes: a reader's token never does them.
            admin: claims.admin.unwrap_or(false) && Access::from_mode(claims.mode.as_deref()) == Access::Write,
            expires: claims.exp,
            issued: claims.iat,
            download: claims.download.unwrap_or(true),
        })
    }

    /// Works out who a request is from. `token` is the `?token=` of the URL,
    /// `user` the `?user=` (only honoured when the server is open).
    pub fn identify(&self, headers: &HeaderMap, token: Option<&str>, user: Option<&str>) -> Result<Identity, String> {
        let bearer = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
            .map(str::trim);
        let given = bearer.or(token).filter(|t| !t.is_empty());
        if self.is_open() {
            let name = user
                .map(str::to_string)
                .or_else(|| x_user(headers))
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "anonymous".to_string());
            return Ok(Identity { user: name.clone(), name, doc: None, access: Access::Write, admin: true, expires: None, issued: None, download: true });
        }
        let Some(given) = given else { return Err("missing credentials".into()) };
        if let Some(key) = &self.api_key {
            if constant_eq(key.as_bytes(), given.as_bytes()) {
                let name = x_user(headers).unwrap_or_else(|| "api".to_string());
                return Ok(Identity { user: name.clone(), name, doc: None, access: Access::Write, admin: true, expires: None, issued: None, download: true });
            }
        }
        self.verify_jwt(given)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sign(secret: &str, claims: serde_json::Value) -> String {
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let h = b64.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let p = b64.encode(claims.to_string());
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{h}.{p}").as_bytes());
        format!("{h}.{p}.{}", b64.encode(mac.finalize().into_bytes()))
    }

    #[test]
    fn tokens() {
        let cfg = AuthConfig { secret: Some("s3cret".into()), api_key: Some("key".into()) };
        let exp = crate::store::now_ms() / 1000 + 60;
        let t = sign("s3cret", serde_json::json!({"sub": "u1", "name": "An", "doc": "d1", "mode": "ro", "exp": exp}));
        let id = cfg.identify(&HeaderMap::new(), Some(&t), None).unwrap();
        assert_eq!((id.user.as_str(), id.name.as_str()), ("u1", "An"));
        assert!(id.may_read("d1") && !id.may_read("d2") && !id.may_write("d1") && !id.admin);
        for (mode, access) in [(Some("write"), Access::Write), (Some("rw"), Access::Write), (Some("comment"), Access::Comment), (Some("ro"), Access::Read), (Some("RW"), Access::Read), (None, Access::Read)] {
            let t = sign("s3cret", serde_json::json!({"sub": "u1", "mode": mode, "exp": exp}));
            assert_eq!(cfg.identify(&HeaderMap::new(), Some(&t), None).unwrap().access, access, "{mode:?}");
        }
        assert!(cfg.identify(&HeaderMap::new(), Some(&sign("other", serde_json::json!({"sub": "u1", "exp": exp}))), None).is_err());
        assert!(cfg.identify(&HeaderMap::new(), Some(&sign("s3cret", serde_json::json!({"sub": "u1", "exp": 5}))), None).is_err());
        assert!(cfg.identify(&HeaderMap::new(), None, Some("mallory")).is_err());
        assert!(cfg.identify(&HeaderMap::new(), Some("key"), None).unwrap().admin);
        for (claim, may) in [(serde_json::json!(false), false), (serde_json::json!(true), true), (serde_json::Value::Null, true)] {
            let t = sign("s3cret", serde_json::json!({"sub": "u1", "download": claim, "exp": exp}));
            assert_eq!(cfg.identify(&HeaderMap::new(), Some(&t), None).unwrap().download, may, "{claim}");
        }
        for (mode, admin) in [("write", true), ("comment", false), ("read", false)] {
            let t = sign("s3cret", serde_json::json!({"sub": "u1", "mode": mode, "admin": true, "exp": exp}));
            assert_eq!(cfg.identify(&HeaderMap::new(), Some(&t), None).unwrap().admin, admin, "{mode}");
        }
        let mut headers = HeaderMap::new();
        headers.insert("x-user", axum::http::HeaderValue::from_bytes("Nguyễn An".as_bytes()).unwrap());
        assert_eq!(cfg.identify(&headers, Some("key"), None).unwrap().name, "Nguyễn An");
        assert!(AuthConfig::default().identify(&HeaderMap::new(), None, Some("dev")).unwrap().admin);
    }
}
