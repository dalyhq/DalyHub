//! Раздача собранного сайта и заголовки, которые защищают его страницы.

use std::path::Path;

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use tower_http::services::{ServeDir, ServeFile};

use crate::{crypto::sha256, error::AppError, state::AppState};

/// Встроенные скрипты сборки разрешаются по отпечатку: `unsafe-inline` открыл бы дорогу чужим.
fn inline_scripts(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<script") {
        rest = &rest[at..];
        let Some(end) = rest.find('>') else { break };
        let (tag, body) = rest.split_at(end + 1);
        let Some(close) = body.find("</script>") else { break };
        if !tag.contains(" src=") && !tag.contains("application/json") {
            out.push(format!("'sha256-{}'", STANDARD.encode(sha256(&body[..close]))));
        }
        rest = &body[close..];
    }
    out
}
fn policy(scripts: &[String]) -> String {
    let scripts = scripts.iter().map(|s| format!(" {s}")).collect::<String>();
    format!(
        "default-src 'self'; script-src 'self'{scripts}; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; \
         connect-src 'self'; worker-src 'self'; manifest-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"
    )
}

pub fn site(router: Router<AppState>, dir: Option<&Path>) -> anyhow::Result<Router<AppState>> {
    let Some(dir) = dir else { return Ok(router.fallback(nothing)) };
    let index = dir.join("index.html");
    let html = std::fs::read_to_string(&index).map_err(|e| anyhow::anyhow!("{}: {e}", index.display()))?;
    let policy = HeaderValue::from_str(&policy(&inline_scripts(&html)))?;
    let files = Router::new().fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index))).layer(axum::middleware::from_fn(
        move |req: Request, next: Next| {
            let policy = policy.clone();
            async move {
                let path = req.uri().path().to_string();
                // Промах мимо API — ошибка API, а не страница сайта
                if ["/api", "/oauth", "/.well-known", "/_nuxt"].iter().any(|p| path.starts_with(p)) && !path.starts_with("/_nuxt/") {
                    return AppError::NotFound.into_response();
                }
                let mut res = next.run(req).await;
                let page = res.headers().get(header::CONTENT_TYPE).is_some_and(|t| t.as_bytes().starts_with(b"text/html"));
                if page && path.starts_with("/_nuxt/") {
                    // Файл прошлой сборки: страница вместо скрипта сломала бы вкладку молча
                    return AppError::NotFound.into_response();
                }
                let cache = if path.starts_with("/_nuxt/") { "public, max-age=31536000, immutable" } else { "no-cache" };
                res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
                if page {
                    res.headers_mut().insert(header::CONTENT_SECURITY_POLICY, policy);
                }
                res
            }
        },
    ));
    Ok(router.fallback_service(files))
}
async fn nothing() -> AppError {
    AppError::NotFound
}

const HEADERS: [(HeaderName, &str); 4] = [
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::X_FRAME_OPTIONS, "DENY"),
    // В адресах бывают коды приглашений и сброса пароля
    (header::REFERRER_POLICY, "same-origin"),
    (HeaderName::from_static("permissions-policy"), "camera=(), microphone=(), geolocation=()"),
];
pub async fn guard(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let api = req.uri().path().starts_with("/api/");
    let mut res = next.run(req).await;
    let headers: &mut HeaderMap = res.headers_mut();
    for (name, value) in HEADERS {
        headers.entry(name).or_insert(HeaderValue::from_static(value));
    }
    if st.config.https() {
        headers.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
    }
    if api {
        // Ответы API — личные: ни браузер, ни прокси их не хранят, если ответ не сказал иного
        headers.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    }
    res
}

/// Жив ли сервер вместе с базой.
pub async fn health(State(st): State<AppState>) -> Response {
    match sqlx::query("SELECT 1").execute(&st.db).await {
        Ok(_) => axum::Json(serde_json::json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")})).into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, axum::Json(serde_json::json!({"status": "down"}))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_inline_scripts_get_a_fingerprint() {
        let html = r#"<head><script type="module" src="/_nuxt/a.js"></script></head><body><script type="application/json" id="d">[1]</script><script>window.a=1</script></body>"#;
        let found = inline_scripts(html);
        assert_eq!(found, [format!("'sha256-{}'", STANDARD.encode(sha256("window.a=1")))]);
        assert!(policy(&found).contains("script-src 'self' 'sha256-") && !policy(&found).contains("script-src 'self' 'unsafe"));
    }
}
