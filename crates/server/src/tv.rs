//! Телевизор: шесть цифр на экране — и вход сразу во все сервисы дома.
//!
//! Обычный Device Authorization Grant (RFC 8628) с одним дополнением: вместе с токеном устройства телевизор получает по
//! коду на каждый сервис, куда человека пускают. Код меняет сам сервис, телевизор лишь передаёт его со своим
//! `code_verifier`, поэтому секретов сервисов телевизор не видит.

use std::collections::HashMap;

use axum::{
    Form, Json,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, TimeDelta, Utc};
use dalyhub_protocol::{
    Kind,
    tv::{INTERVAL_SECS, ServiceCode, Started, TTL_SECS},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    auth::{self, Client, Me, NewSession},
    crypto::{random_code, random_token, sha256, valid_pkce},
    error::{AppError, AppResult, Input, Path, bad},
    oidc::{device_code, oauth_error, service_role},
    ratelimit::{HOUR, MINUTE},
    state::{AppState, ClientIp},
};

fn short(s: Option<&String>, max: usize) -> Option<String> {
    let s: String = s?.trim().chars().filter(|c| !c.is_control()).take(max).collect();
    (!s.is_empty()).then_some(s)
}

/// Телевизор просит код. Поля формы: `device_name`, `platform`, `code_challenge`.
pub async fn start(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    client: Client,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    if !st.limiter.allows("tv-start", ip, 60, HOUR) {
        return oauth_error(StatusCode::TOO_MANY_REQUESTS, "slow_down", "too many requests");
    }
    let challenge = form.get("code_challenge").map(String::as_str);
    if challenge.is_some_and(|c| !valid_pkce(c)) {
        return oauth_error(StatusCode::BAD_REQUEST, "invalid_request", "code_challenge must be S256");
    }
    let result = async {
        sqlx::query("DELETE FROM tv_device_codes WHERE expires_at < now()").execute(&st.db).await?;
        let device = random_token()?;
        for _ in 0..20 {
            let code = random_code(b"0123456789", 6)?;
            let done = sqlx::query(
                "INSERT INTO tv_device_codes (device_hash, user_code, device_name, platform, ip_hint, code_challenge, expires_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (user_code) DO NOTHING",
            )
            .bind(&sha256(&device)[..])
            .bind(&code)
            .bind(short(form.get("device_name"), 60).unwrap_or_else(|| "TV".into()))
            .bind(short(form.get("platform"), 40))
            .bind(&client.ip)
            .bind(challenge)
            .bind(Utc::now() + TimeDelta::seconds(TTL_SECS))
            .execute(&st.db)
            .await?;
            if done.rows_affected() == 1 {
                return Ok(Started {
                    device_code: device,
                    verification_uri: st.config.url("/tv"),
                    verification_uri_complete: st.config.url(&format!("/tv?code={code}")),
                    user_code: code,
                    expires_in: TTL_SECS,
                    interval: INTERVAL_SECS,
                });
            }
        }
        Err(AppError::TooMany)
    };
    match result.await {
        Ok(started) => ([(header::CACHE_CONTROL, "no-store")], Json(started)).into_response(),
        Err(e) => {
            tracing::error!(error = ?e, "cannot start a TV sign-in");
            oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "internal server error")
        }
    }
}

#[derive(FromRow)]
struct Row {
    device_name: String,
    platform: Option<String>,
    ip_hint: Option<String>,
    code_challenge: Option<String>,
    status: String,
    user_id: Option<Uuid>,
    auth_time: Option<DateTime<Utc>>,
    hurry: bool,
}
/// Телевизор спрашивает, подтвердил ли человек.
pub async fn token(st: &AppState, form: &HashMap<String, String>) -> AppResult<Response> {
    let hash = sha256(form.get("device_code").map_or("", String::as_str));
    let fail = |error: &str, why: &str| Ok(oauth_error(StatusCode::BAD_REQUEST, error, why));
    let row: Option<Row> = sqlx::query_as(
        "UPDATE tv_device_codes t SET polled_at = now() FROM (SELECT device_hash, polled_at FROM tv_device_codes WHERE device_hash = $1 FOR UPDATE) o
         WHERE t.device_hash = o.device_hash AND t.expires_at > now()
         RETURNING t.device_name, t.platform, t.ip_hint, t.code_challenge, t.status, t.user_id, t.auth_time,
                   COALESCE(o.polled_at > now() - make_interval(secs => $2), false) AS hurry",
    )
    .bind(&hash[..])
    .bind((INTERVAL_SECS - 1) as f64)
    .fetch_optional(&st.db)
    .await?;
    let Some(row) = row else { return fail("expired_token", "the code has expired") };
    let (Some(user), Some(auth_time), "approved") = (row.user_id, row.auth_time, row.status.as_str()) else {
        return match row.status.as_str() {
            "denied" => fail("access_denied", "the user declined"),
            _ if row.hurry => fail("slow_down", "poll less often"),
            _ => fail("authorization_pending", "the user has not entered the code yet"),
        };
    };
    // Код одноразовый: второй такой же запрос увидит, что его уже нет
    if sqlx::query("DELETE FROM tv_device_codes WHERE device_hash = $1").bind(&hash[..]).execute(&st.db).await?.rows_affected() == 0 {
        return fail("expired_token", "the code has expired");
    }
    let client = Client { device: Some(row.device_name), platform: row.platform, ip: row.ip_hint };
    let token = auth::create(&st.db, user, NewSession { kind: "tv", method: "tv", client }).await?;
    let services = match &row.code_challenge {
        Some(challenge) => codes(st, user, challenge, auth_time).await?,
        None => Vec::new(),
    };
    let body = json!({"access_token": token, "token_type": "Bearer", "expires_in": 365 * 24 * 3600, "services": services});
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response())
}

#[derive(FromRow)]
struct Service {
    id: Uuid,
    kind: String,
    title: String,
    public_url: String,
    client: Uuid,
    client_id: String,
}
async fn services(db: &PgPool) -> AppResult<Vec<Service>> {
    Ok(sqlx::query_as(
        "SELECT s.id, s.kind, s.title, s.public_url, c.id AS client, c.client_id FROM services s JOIN oauth_clients c ON c.service_id = s.id
         WHERE c.first_party ORDER BY s.created_at",
    )
    .fetch_all(db)
    .await?)
}
async fn codes(st: &AppState, user: Uuid, challenge: &str, auth_time: DateTime<Utc>) -> AppResult<Vec<ServiceCode>> {
    let mut out = Vec::new();
    for s in services(&st.db).await? {
        let (Some(kind), Some(_)) = (Kind::parse(&s.kind), service_role(st, user, s.id).await?) else { continue };
        let code = device_code(&st.db, user, s.client, challenge, auth_time).await?;
        out.push(ServiceCode { service_id: s.id, kind, name: s.title, url: s.public_url, client_id: s.client_id, code, expires_in: 300 });
    }
    Ok(out)
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoreCodes {
    code_challenge: String,
}
/// Устройство уже вошло, а сервис появился позже или попросил войти заново.
pub async fn more_codes(State(st): State<AppState>, me: Me, Input(i): Input<MoreCodes>) -> AppResult<Json<Value>> {
    if me.kind == "web" {
        return Err(AppError::Forbidden("not_a_device", "это только для приложений и телевизоров"));
    }
    if !valid_pkce(&i.code_challenge) {
        return Err(bad("bad_challenge", "нужен code_challenge по S256"));
    }
    st.limiter.check("device-codes", me.user.id, 60, HOUR)?;
    Ok(Json(json!({"services": codes(&st, me.user.id, &i.code_challenge, me.auth_time).await?})))
}

// ─── Телефон или компьютер, где вводят код ───

fn digits(code: &str) -> String {
    code.chars().filter(char::is_ascii_digit).collect()
}
fn wrong() -> AppError {
    bad("bad_code", "код не подошёл или устарел")
}
/// Чей это экран: показать до подтверждения, чтобы не впустить чужой телевизор.
pub async fn look(State(st): State<AppState>, me: Me, Path(code): Path<String>) -> AppResult<Json<Value>> {
    // Миллион кодов и десять попыток в минуту: не угадать
    st.limiter.check("tv-code", me.user.id, 10, MINUTE)?;
    let row: Option<(String, Option<String>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT device_name, platform, ip_hint, expires_at FROM tv_device_codes WHERE user_code = $1 AND status = 'pending' AND expires_at > now()",
    )
    .bind(digits(&code))
    .fetch_optional(&st.db)
    .await?;
    let (name, platform, ip, expires) = row.ok_or_else(wrong)?;
    let mut open = Vec::new();
    for s in services(&st.db).await? {
        if service_role(&st, me.user.id, s.id).await?.is_some() {
            open.push(json!({"id": s.id, "kind": s.kind, "title": s.title}));
        }
    }
    Ok(Json(json!({"deviceName": name, "platform": platform, "ipHint": ip, "expiresAt": expires, "services": open})))
}
#[derive(Deserialize, utoipa::ToSchema)]
#[schema(as = TvDecision)]
pub struct Decision {
    approve: bool,
}
pub async fn decide(State(st): State<AppState>, me: Me, Path(code): Path<String>, Input(d): Input<Decision>) -> AppResult<StatusCode> {
    st.limiter.check("tv-code", me.user.id, 10, MINUTE)?;
    let done = sqlx::query(
        "UPDATE tv_device_codes SET status = $2, user_id = $3, auth_time = $4 WHERE user_code = $1 AND status = 'pending' AND expires_at > now()",
    )
    .bind(digits(&code))
    .bind(if d.approve { "approved" } else { "denied" })
    .bind(me.user.id)
    .bind(me.auth_time)
    .execute(&st.db)
    .await?;
    if done.rows_affected() == 0 { Err(wrong()) } else { Ok(StatusCode::NO_CONTENT) }
}
