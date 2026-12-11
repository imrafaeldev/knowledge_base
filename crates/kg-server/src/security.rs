//! Browser-facing protections of the HTTP server (decision D6): no permissive CORS and no DNS
//! rebinding.
//!
//! - **CORS.** Only the origins of this machine may read the API from a page: `http(s)` on
//!   `localhost`, `127.0.0.1` or `[::1]` (any port, for the Vite dev server and the app on another
//!   port) and the Tauri webview (`tauri://localhost`, `http(s)://tauri.localhost`). Only `GET`
//!   and `HEAD` are allowed; any other origin gets no `Access-Control-Allow-Origin`.
//! - **`Host` check.** A page on an attacker's domain can be re-pointed at 127.0.0.1 (DNS
//!   rebinding) and then reads the API as same-origin; the browser still sends the attacker's
//!   name in `Host`. Requests whose `Host` is not loopback are refused with 403 unless the name
//!   was allowed explicitly through [`Policy::allowed_hosts`], read from `KG_ALLOWED_HOSTS`
//!   (comma separated: `kg.example.com` for any port, `kg.example.com:8443` for one). A tunnel
//!   in front of the server (Cloudflare, ngrok) must be listed there. A request without a `Host`
//!   header (HTTP/1.0 clients; browsers always send one) is let through.

use axum::Json;
use axum::extract::Request;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use tower_http::cors::{AllowOrigin, CorsLayer};

/// Which `Host` names the server answers to besides loopback.
#[derive(Clone, Debug, Default)]
pub struct Policy {
    /// Lower-case `host` or `host:port` entries.
    pub allowed_hosts: Vec<String>,
}

impl Policy {
    /// Extra hosts from `KG_ALLOWED_HOSTS`.
    pub fn from_env() -> Self {
        Self::from_list(&std::env::var("KG_ALLOWED_HOSTS").unwrap_or_default())
    }

    /// Parses a comma-separated list; blanks are ignored and case does not matter.
    pub fn from_list(list: &str) -> Self {
        Self {
            allowed_hosts: list
                .split(',')
                .map(|h| h.trim().to_ascii_lowercase())
                .filter(|h| !h.is_empty())
                .collect(),
        }
    }

    /// Whether a `Host` header value (`name` or `name:port`) may be served.
    pub fn allows_host(&self, host: &str) -> bool {
        let host = host.trim().to_ascii_lowercase();
        let (name, _) = split_port(&host);
        is_loopback(name)
            || self
                .allowed_hosts
                .iter()
                .any(|allowed| *allowed == host || *allowed == name)
    }
}

/// `name:port` -> (`name`, Some(`port`)); IPv6 literals keep their brackets.
fn split_port(authority: &str) -> (&str, Option<&str>) {
    if let Some(rest) = authority.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((_, after)) => (
                &authority[..authority.len() - after.len()],
                after.strip_prefix(':'),
            ),
            None => (authority, None),
        };
    }
    match authority.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => (name, Some(port)),
        _ => (authority, None),
    }
}

fn is_loopback(name: &str) -> bool {
    matches!(name, "localhost" | "127.0.0.1" | "[::1]")
}

/// Whether a page from `origin` may read the API from the browser.
pub fn is_allowed_origin(origin: &str) -> bool {
    let origin = origin.to_ascii_lowercase();
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    // an origin is scheme://host[:port], nothing else
    if authority.is_empty() || authority.contains(['/', '?', '#', '@']) {
        return false;
    }
    let (name, port) = split_port(authority);
    if port.is_some_and(|p| p.is_empty() || p.len() > 5) {
        return false;
    }
    match scheme {
        "http" | "https" => is_loopback(name) || name == "tauri.localhost",
        "tauri" => name == "localhost",
        _ => false,
    }
}

/// CORS for the local origins, `GET` and `HEAD` only.
pub fn cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin: &HeaderValue, _| {
            origin.to_str().is_ok_and(is_allowed_origin)
        }))
        .allow_methods([Method::GET, Method::HEAD])
}

/// Middleware refusing requests whose `Host` is neither loopback nor allowed (DNS rebinding).
pub async fn check_host(policy: Policy, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .map(|h| h.to_str().unwrap_or("\u{0}").to_string())
        .or_else(|| request.uri().authority().map(|a| a.to_string()));
    match host {
        Some(host) if !policy.allows_host(&host) => (
            StatusCode::FORBIDDEN,
            Json(json!({"error": {
                "code": "HOST_NOT_ALLOWED",
                "message": format!("host not allowed: {}", host.escape_debug()),
                "hint": "serve it from localhost or add the name to KG_ALLOWED_HOSTS",
            }})),
        )
            .into_response(),
        _ => next.run(request).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        for ok in [
            "http://localhost",
            "http://localhost:5173",
            "https://localhost:8443",
            "http://127.0.0.1:7420",
            "http://[::1]:7420",
            "HTTP://LocalHost:3000",
            "tauri://localhost",
            "http://tauri.localhost",
            "https://tauri.localhost",
        ] {
            assert!(is_allowed_origin(ok), "{ok}");
        }
        for no in [
            "https://example.com",
            "http://localhost.evil.com",
            "http://127.0.0.1.evil.com",
            "http://evil.com:7420",
            "http://localhost@evil.com",
            "http://evil.com/localhost",
            "tauri://evil.com",
            "ftp://localhost",
            "null",
            "",
            "http://",
            "http://localhost:",
            "http://0.0.0.0:7420",
            "http://192.168.0.5:7420",
        ] {
            assert!(!is_allowed_origin(no), "{no}");
        }
    }

    #[test]
    fn hosts() {
        let p = Policy::from_list(" Kg.Example.com, other.test:8443 ,,");
        for ok in [
            "localhost",
            "localhost:7420",
            "127.0.0.1:7420",
            "[::1]:7420",
            "kg.example.com",
            "KG.example.com:443",
            "other.test:8443",
        ] {
            assert!(p.allows_host(ok), "{ok}");
        }
        for no in [
            "evil.com",
            "evil.com:7420",
            "localhost.evil.com",
            "other.test",
            "other.test:9",
            "192.168.0.5:7420",
            "0.0.0.0",
        ] {
            assert!(!p.allows_host(no), "{no}");
        }
        assert!(!Policy::default().allows_host("kg.example.com"));
    }
}
