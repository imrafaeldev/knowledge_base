use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use sha2::{Digest, Sha256};

const COOKIE: &str = "kg_auth";

#[derive(Clone)]
pub(crate) struct Config {
    pub(crate) user: String,
    password: String,
}

impl Config {
    pub(crate) fn from_env() -> Option<Self> {
        let user = std::env::var("KG_AUTH_USER")
            .ok()
            .filter(|v| !v.is_empty())?;
        let password = std::env::var("KG_AUTH_PASSWORD")
            .ok()
            .filter(|v| !v.is_empty())?;
        Some(Self { user, password })
    }

    pub(crate) fn valid_credentials(&self, user: &str, password: &str) -> bool {
        same_secret(user, &self.user) && same_secret(password, &self.password)
    }

    fn token(&self) -> String {
        let mut digest = Sha256::new();
        digest.update(self.user.as_bytes());
        digest.update([0]);
        digest.update(self.password.as_bytes());
        format!("{:x}", digest.finalize())
    }

    pub(crate) fn valid_cookie(&self, request: &Request) -> bool {
        let expected = self.token();
        request
            .headers()
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok())
            .and_then(|cookies| {
                cookies
                    .split(';')
                    .find_map(|part| part.trim().strip_prefix(&format!("{COOKIE}=")))
            })
            .is_some_and(|value| same_secret(value, &expected))
    }
}

fn same_secret(given: &str, expected: &str) -> bool {
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (*a.get(i).unwrap_or(&0) ^ *b.get(i).unwrap_or(&0)) as usize;
    }
    diff == 0
}

pub(crate) async fn guard(config: Option<Config>, request: Request, next: Next) -> Response {
    let Some(config) = config else {
        return next.run(request).await;
    };
    let path = request.uri().path();
    let public = matches!(
        path,
        "/api/auth/login" | "/api/auth/session" | "/api/health"
    ) || (!path.starts_with("/api/")
        && !path.starts_with("/live/")
        && !path.starts_with("/snapshot/")
        && path != "/projetos.json");
    if public || config.valid_cookie(&request) {
        next.run(request).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            [(header::CONTENT_TYPE, "application/json")],
            Body::from(
                json!({"error": {"code": "AUTH_REQUIRED", "message": "autenticação necessária"}})
                    .to_string(),
            ),
        )
            .into_response()
    }
}

pub(crate) fn login(config: &Config) -> Response {
    let mut response = axum::Json(json!({"authenticated": true, "account": config.user})).into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/",
            config.token()
        ))
        .expect("authentication cookie is valid"),
    );
    response
}

pub(crate) fn logout() -> Response {
    let mut response = axum::Json(json!({"authenticated": false})).into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("kg_auth=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_credentials_without_putting_password_in_cookie() {
        let config = Config {
            user: "RAFAEL".into(),
            password: "123@testeRafael".into(),
        };
        assert!(config.valid_credentials("RAFAEL", "123@testeRafael"));
        assert!(!config.valid_credentials("RAFAEL", "wrong"));
        assert!(!config.token().contains("123@testeRafael"));
    }
}
