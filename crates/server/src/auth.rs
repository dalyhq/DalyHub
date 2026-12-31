//! Сессии: cookie браузера `dh_session` и токены устройств `dhd_…`.

use std::net::IpAddr;

use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts, Request, State},
    http::{HeaderMap, Method, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{DateTime, Utc};
use dalyhub_protocol::token;
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    accounts::User,
    crypto::{random_token, sha256},
    error::{AppError, AppResult, bearer},
    state::{AppState, ClientIp, client_ip},
};

pub const COOKIE: &str = "dh_session";
/// Сессия живёт, пока ею пользуются: каждое посещение отодвигает конец
const WEB_DAYS: i32 = 60;
const DEVICE_DAYS: i32 = 365;

/// Кто пришёл и по какой сессии.
#[derive(Clone)]
pub struct Me {
    pub session: Uuid,
    pub kind: String,
    /// Когда человек входил по-настоящему
    pub auth_time: DateTime<Utc>,
    pub user: User,
}
/// То же, но только администратор.
pub struct Admin(pub Me);

#[derive(FromRow)]
struct SessionRow {
    id: Uuid,
    kind: String,
    auth_time: DateTime<Utc>,
    user_id: Uuid,
    stale: bool,
}

/// Токен из cookie или заголовка. Телевизоры и приложения ходят с заголовком.
fn token_of(headers: &HeaderMap) -> Option<String> {
    if let Some(t) = bearer(headers) {
        return t.starts_with(token::DEVICE).then(|| t.to_string());
    }
    CookieJar::from_headers(headers).get(COOKIE).map(|c| c.value().to_string())
}

pub async fn find(st: &AppState, headers: &HeaderMap) -> AppResult<Option<Me>> {
    let Some(token) = token_of(headers).filter(|t| t.len() < 100) else { return Ok(None) };
    let row: Option<SessionRow> = sqlx::query_as(
        "SELECT id, kind, auth_time, user_id, last_seen_at < now() - interval '5 minutes' AS stale
         FROM sessions WHERE token_hash = $1 AND expires_at > now()",
    )
    .bind(&sha256(&token)[..])
    .fetch_optional(&st.db)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let Some(user) = User::active(&st.db, row.user_id).await? else { return Ok(None) };
    if row.stale {
        let days = if row.kind == "web" { WEB_DAYS } else { DEVICE_DAYS };
        sqlx::query("UPDATE sessions SET last_seen_at = now(), expires_at = now() + make_interval(days => $2) WHERE id = $1")
            .bind(row.id)
            .bind(days)
            .execute(&st.db)
            .await?;
        seen(&st.db, row.user_id).await?;
    }
    Ok(Some(Me { session: row.id, kind: row.kind, auth_time: row.auth_time, user }))
}
/// «Был час назад» друзья видят, поэтому в приватной сессии отметка не двигается.
pub async fn seen(db: &PgPool, user: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE users SET last_seen_at = now() WHERE id = $1 AND (private_session_until IS NULL OR private_session_until < now())")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

impl FromRequestParts<AppState> for Me {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> AppResult<Self> {
        find(st, &parts.headers).await?.ok_or(AppError::Unauthorized)
    }
}
impl OptionalFromRequestParts<AppState> for Me {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> AppResult<Option<Self>> {
        find(st, &parts.headers).await
    }
}
impl FromRequestParts<AppState> for Admin {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> AppResult<Self> {
        let me = <Me as FromRequestParts<AppState>>::from_request_parts(parts, st).await?;
        if me.user.admin() {
            Ok(Self(me))
        } else {
            Err(AppError::Forbidden("not_admin", "это может только администратор"))
        }
    }
}

/// Откуда вошли: для списка устройств в профиле.
#[derive(Clone, Default)]
pub struct Client {
    pub device: Option<String>,
    pub platform: Option<String>,
    pub ip: Option<String>,
}
impl Client {
    pub fn new(headers: &HeaderMap, ip: IpAddr) -> Self {
        let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default();
        let (device, platform) = describe(ua);
        Self { device, platform, ip: Some(hint(ip)) }
    }
}
impl FromRequestParts<AppState> for Client {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let ClientIp(ip) = ClientIp::from_request_parts(parts, st).await?;
        Ok(Self::new(&parts.headers, ip))
    }
}
/// Адрес без последней части: узнать свой дом можно, а точный адрес в базе не нужен.
fn hint(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            format!("{a}.{b}.{c}.•")
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            format!("{:x}:{:x}:{:x}:•", s[0], s[1], s[2])
        }
    }
}
/// Браузер и система из User-Agent. Точность не нужна: по этой строке человек узнаёт свой ноутбук.
fn describe(ua: &str) -> (Option<String>, Option<String>) {
    let first = |list: &[(&str, &str)]| list.iter().find(|(mark, _)| ua.contains(mark)).map(|(_, name)| (*name).to_string());
    let browser = first(&[
        ("DalyCinema", "DalyCinema"),
        ("DalyWave", "DalyWave"),
        ("Edg/", "Edge"),
        ("OPR/", "Opera"),
        ("YaBrowser", "Yandex Browser"),
        ("Firefox/", "Firefox"),
        ("FxiOS", "Firefox"),
        ("CriOS", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]);
    let system = first(&[
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Windows", "Windows"),
        ("Mac OS X", "macOS"),
        ("Linux", "Linux"),
    ]);
    (browser, system)
}

pub struct NewSession<'a> {
    pub kind: &'a str,
    /// password, passkey, google…
    pub method: &'a str,
    pub client: Client,
}
/// Создаёт сессию и возвращает её токен: в базе остаётся только хеш.
pub async fn create(db: &PgPool, user: Uuid, s: NewSession<'_>) -> AppResult<String> {
    let secret = random_token()?;
    let token = if s.kind == "web" { secret } else { format!("{}{secret}", token::DEVICE) };
    sqlx::query(
        "INSERT INTO sessions (user_id, token_hash, kind, device_name, platform, ip_hint, auth_method, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, now() + make_interval(days => $8))",
    )
    .bind(user)
    .bind(&sha256(&token)[..])
    .bind(s.kind)
    .bind(s.client.device)
    .bind(s.client.platform)
    .bind(s.client.ip)
    .bind(s.method)
    .bind(if s.kind == "web" { WEB_DAYS } else { DEVICE_DAYS })
    .execute(db)
    .await?;
    seen(db, user).await?;
    Ok(token)
}

pub fn cookie(st: &AppState, token: String) -> Cookie<'static> {
    Cookie::build((COOKIE, token))
        .path("/")
        .http_only(true)
        .secure(st.config.https())
        .same_site(SameSite::Lax)
        // Дольше браузеры не хранят. Настоящий срок — в базе
        .max_age(time::Duration::days(400))
        .build()
}
/// Входит в этом браузере. Прежняя сессия закрывается: в одном браузере — один человек.
pub async fn sign_in(st: &AppState, jar: CookieJar, user: Uuid, method: &str, client: Client) -> AppResult<CookieJar> {
    if let Some(old) = jar.get(COOKIE) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1").bind(&sha256(old.value())[..]).execute(&st.db).await?;
    }
    let token = create(&st.db, user, NewSession { kind: "web", method, client }).await?;
    Ok(jar.add(cookie(st, token)))
}
pub async fn logout(State(st): State<AppState>, headers: HeaderMap, jar: CookieJar) -> AppResult<impl IntoResponse> {
    if let Some(token) = token_of(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1").bind(&sha256(&token)[..]).execute(&st.db).await?;
    }
    Ok((jar.remove(Cookie::build((COOKIE, "")).path("/")), axum::http::StatusCode::NO_CONTENT))
}

/// Запрос с cookie, который что-то меняет, принимается только со своей страницы. Приложения и мост ходят с токеном в
/// заголовке, поддельная страница его не подставит.
pub async fn same_origin(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let h = req.headers();
    let harmless = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let by_cookie = !h.contains_key(header::AUTHORIZATION) && CookieJar::from_headers(h).get(COOKIE).is_some();
    if !harmless && by_cookie && !own_origin(&st, h) {
        let ip = client_ip(&st.config, h, req.extensions());
        tracing::warn!(%ip, path = req.uri().path(), "request from a foreign page refused");
        return AppError::Forbidden("foreign_origin", "запрос пришёл с чужой страницы").into_response();
    }
    next.run(req).await
}
pub fn own_origin(st: &AppState, h: &HeaderMap) -> bool {
    let text = |name| h.get(name).and_then(|v: &header::HeaderValue| v.to_str().ok());
    let Some(origin) = text(header::ORIGIN) else { return false };
    let host = origin.split_once("://").map(|(_, h)| h);
    // По локальному адресу в домашней сети страница тоже своя
    origin == st.config.public_url || (host.is_some() && host == text(header::HOST))
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: Uuid,
    pub kind: String,
    pub device_name: Option<String>,
    pub platform: Option<String>,
    pub ip_hint: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub current: bool,
}
pub async fn list(db: &PgPool, me: &Me) -> AppResult<Vec<SessionInfo>> {
    Ok(sqlx::query_as(
        "SELECT id, kind, device_name, platform, ip_hint, created_at, last_seen_at, id = $2 AS current FROM sessions
         WHERE user_id = $1 AND expires_at > now() ORDER BY id = $2 DESC, last_seen_at DESC",
    )
    .bind(me.user.id)
    .bind(me.session)
    .fetch_all(db)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_is_named_by_browser_and_system() {
        let ua = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
        assert_eq!(describe(ua), (Some("Chrome".into()), Some("macOS".into())));
        let phone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Version/18.0 Mobile/15E148 Safari/604.1";
        assert_eq!(describe(phone), (Some("Safari".into()), Some("iPhone".into())));
        assert_eq!(hint("192.168.1.42".parse().unwrap()), "192.168.1.•");
    }
}
