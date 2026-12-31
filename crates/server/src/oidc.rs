//! OpenID Connect: вход через Хаб для сервисов дома и сторонних сайтов.
//!
//! Authorization code + PKCE (только S256), `id_token` ES256, непрозрачный `access_token` на час, одноразовые токены
//! обновления. Сервисы Daly согласия не спрашивают: доступ человеку уже дал администратор. Сторонние — спрашивают.

use std::{collections::HashMap, sync::RwLock};

use anyhow::Context;
use aws_lc_rs::signature::{EcdsaKeyPair, KeyPair};
use axum::{
    Form, Json,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, TimeDelta, Utc};
use dalyhub_protocol::{
    oidc::{OFFLINE, SCOPES},
    token as prefix, tv,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    accounts::{User, avatar},
    auth::Me,
    crypto::{self, Vault, at_hash, b64, pkce_challenge, random_token, secrets_match, sha256, valid_pkce},
    error::{AppError, AppResult, Input, Path, bearer},
    ratelimit::MINUTE,
    state::{AppState, ClientIp},
};

const CODE_SECS: i64 = 60;
const ACCESS_SECS: i64 = 3600;
const REFRESH_DAYS: i64 = 60;
/// Ответ с новым токеном мог потеряться в сети: повтор в эти секунды — не кража
const RETRY: TimeDelta = TimeDelta::seconds(30);
/// Сколько ждём, пока человек войдёт и согласится
const REQUEST_MIN: i32 = 30;
const PROMPTS: &[&str] = &["none", "login", "consent", "select_account"];

// ─── Ключи подписи ───

struct SigningKey {
    kid: String,
    pair: EcdsaKeyPair,
    created_at: DateTime<Utc>,
}
/// Первый — действующий, остальные проверяют то, что подписано раньше.
pub struct Keys(RwLock<Vec<SigningKey>>);
const KEY_DAYS: i64 = 180;

impl SigningKey {
    /// `kid` — отпечаток ключа по RFC 7638.
    fn new(pair: EcdsaKeyPair, created_at: DateTime<Utc>) -> Self {
        let (x, y) = point(&pair);
        let kid = b64(sha256(format!(r#"{{"crv":"P-256","kty":"EC","x":"{x}","y":"{y}"}}"#)));
        Self { kid, pair, created_at }
    }
    async fn create(db: &PgPool, vault: &Vault) -> anyhow::Result<Self> {
        let key = Self::new(crypto::new_pair()?, Utc::now());
        let der = key.pair.to_pkcs8v1().map_err(|_| anyhow::anyhow!("cannot store the signing key"))?;
        sqlx::query("INSERT INTO server_keys (name, kid, sealed) VALUES ('oidc', $1, $2)")
            .bind(&key.kid)
            .bind(vault.seal("oidc", der.as_ref())?)
            .execute(db)
            .await?;
        Ok(key)
    }
}
fn point(pair: &EcdsaKeyPair) -> (String, String) {
    let raw = pair.public_key().as_ref();
    // Несжатая точка: 0x04, затем по 32 байта X и Y
    let half = |from: usize| b64(raw.get(from..from + 32).unwrap_or_default());
    (half(1), half(33))
}
impl Keys {
    pub async fn load(db: &PgPool, vault: &Vault) -> anyhow::Result<Self> {
        let rows: Vec<(String, DateTime<Utc>)> =
            sqlx::query_as("SELECT sealed, created_at FROM server_keys WHERE name = 'oidc' ORDER BY created_at DESC").fetch_all(db).await?;
        let read = |(sealed, at): (String, DateTime<Utc>)| Some(SigningKey::new(crypto::read_pair(&vault.open("oidc", &sealed)?)?, at));
        let total = rows.len();
        let mut keys: Vec<SigningKey> = rows.into_iter().filter_map(read).collect();
        if keys.len() < total {
            tracing::warn!("some signing keys cannot be opened: DALYHUB_SECRET_KEY has changed");
        }
        if keys.is_empty() {
            keys.push(SigningKey::create(db, vault).await?);
        }
        Ok(Self(RwLock::new(keys)))
    }
    pub fn jwks(&self) -> Value {
        let keys = self.0.read().unwrap_or_else(|e| e.into_inner());
        let jwk = |k: &SigningKey| {
            let (x, y) = point(&k.pair);
            json!({"kty": "EC", "crv": "P-256", "alg": "ES256", "use": "sig", "kid": k.kid, "x": x, "y": y})
        };
        json!({"keys": keys.iter().map(jwk).collect::<Vec<_>>()})
    }
    pub fn sign(&self, claims: &Value) -> anyhow::Result<String> {
        let keys = self.0.read().unwrap_or_else(|e| e.into_inner());
        let key = keys.first().context("no signing key")?;
        crypto::jwt(&key.pair, &json!({"alg": "ES256", "typ": "JWT", "kid": key.kid}), claims)
    }
    /// Раз в полгода ключ меняется. Прежний ещё неделю проверяет то, что подписал.
    pub async fn rotate(&self, db: &PgPool, vault: &Vault) -> anyhow::Result<()> {
        let newest = self.0.read().unwrap_or_else(|e| e.into_inner()).first().map(|k| k.created_at);
        let old = |at: DateTime<Utc>, days| at < Utc::now() - TimeDelta::days(days);
        if newest.is_none_or(|at| old(at, KEY_DAYS)) {
            let key = SigningKey::create(db, vault).await?;
            self.0.write().unwrap_or_else(|e| e.into_inner()).insert(0, key);
        } else if newest.is_some_and(|at| old(at, 7)) {
            self.0.write().unwrap_or_else(|e| e.into_inner()).truncate(1);
            sqlx::query("DELETE FROM server_keys WHERE name = 'oidc' AND created_at < $1").bind(newest).execute(db).await?;
        }
        Ok(())
    }
}

// ─── Что умеет сервер ───

pub async fn discovery(State(st): State<AppState>) -> Response {
    let iss = &st.config.public_url;
    let doc = json!({
        "issuer": iss,
        "authorization_endpoint": format!("{iss}/oauth/authorize"),
        "token_endpoint": format!("{iss}/oauth/token"),
        "userinfo_endpoint": format!("{iss}/oauth/userinfo"),
        "revocation_endpoint": format!("{iss}/oauth/revoke"),
        "device_authorization_endpoint": format!("{iss}/oauth/device"),
        "jwks_uri": format!("{iss}/oauth/jwks"),
        // Своё расширение: общие друзья. Сервис просит scope friends, только увидев это поле
        "friends_endpoint": format!("{iss}/oauth/friends"),
        "scopes_supported": SCOPES,
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token", tv::GRANT],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["ES256"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post"],
        "code_challenge_methods_supported": ["S256"],
        "claims_supported": [
            "sub", "iss", "aud", "exp", "iat", "auth_time", "nonce", "at_hash", "azp", "name", "preferred_username", "picture", "updated_at",
            "email", "email_verified", "roles", "service_role", "max_age_rating", "private_session",
        ],
        "prompt_values_supported": PROMPTS,
        "ui_locales_supported": crate::accounts::LANGS,
        "claims_parameter_supported": false,
        "request_parameter_supported": false,
        "request_uri_parameter_supported": false,
        "authorization_response_iss_parameter_supported": true,
    });
    ([(header::CACHE_CONTROL, "public, max-age=3600"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(doc)).into_response()
}
pub async fn jwks(State(st): State<AppState>) -> Response {
    ([(header::CACHE_CONTROL, "public, max-age=600"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(st.keys.jwks())).into_response()
}

// ─── Приложения и доступ к ним ───

#[derive(Clone, FromRow)]
pub struct ClientRow {
    pub id: Uuid,
    pub client_id: String,
    pub service_id: Uuid,
    pub name: String,
    pub homepage: Option<String>,
    pub redirect_uris: Vec<String>,
    pub first_party: bool,
    pub kind: String,
    secret_hash: Vec<u8>,
}
macro_rules! client_sql {
    ($tail:literal) => {
        concat!(
            "SELECT c.id, c.client_id, c.service_id, c.name, c.homepage, c.redirect_uris, c.first_party, c.secret_hash, s.kind
             FROM oauth_clients c JOIN services s ON s.id = c.service_id ",
            $tail
        )
    };
}
async fn client_by_id(db: &PgPool, id: Uuid) -> AppResult<Option<ClientRow>> {
    Ok(sqlx::query_as(client_sql!("WHERE c.id = $1")).bind(id).fetch_optional(db).await?)
}

/// `admin`, `member` или ничего. Администратор Хаба — администратор везде. В сторонние приложения пускают всех, кто есть
/// в доме: там решает само приложение, а человек соглашается сам.
pub async fn service_role(st: &AppState, user: Uuid, service: Uuid) -> AppResult<Option<String>> {
    let role: Option<Option<String>> = sqlx::query_scalar(
        "SELECT CASE WHEN u.role = 'admin' THEN 'admin' WHEN s.kind = 'oidc_only' THEN 'member' ELSE g.service_role END
         FROM users u CROSS JOIN services s LEFT JOIN service_grants g ON g.user_id = u.id AND g.service_id = s.id
         WHERE u.id = $1 AND s.id = $2 AND u.disabled_at IS NULL",
    )
    .bind(user)
    .bind(service)
    .fetch_optional(&st.db)
    .await?;
    Ok(role.flatten())
}

/// `client_secret_basic`. По RFC 6749 2.3.1 обе части перед base64 кодируются как форма.
fn basic(headers: &HeaderMap) -> Option<(String, String)> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Basic ")?;
    let text = String::from_utf8(STANDARD.decode(raw.trim()).ok()?).ok()?;
    let (id, secret) = text.split_once(':')?;
    let plain = |s: &str| url::form_urlencoded::parse(format!("v={s}").as_bytes()).next().map(|(_, v)| v.into_owned());
    Some((plain(id)?, plain(secret)?))
}
/// Приложение по заголовку, а где есть форма — и по ней. Внутренний `Err` — почему не пустили.
pub async fn client(
    st: &AppState,
    headers: &HeaderMap,
    form: Option<&HashMap<String, String>>,
) -> AppResult<Result<ClientRow, &'static str>> {
    let posted = || Some((form?.get("client_id")?.clone(), form?.get("client_secret")?.clone()));
    let Some((id, secret)) = basic(headers).or_else(posted) else { return Ok(Err("client authentication is required")) };
    let row: Option<ClientRow> = sqlx::query_as(client_sql!("WHERE c.client_id = $1")).bind(id).fetch_optional(&st.db).await?;
    Ok(row.filter(|c| secrets_match(&b64(sha256(&secret)), &b64(&c.secret_hash))).ok_or("unknown client or wrong secret"))
}

// ─── Начало входа ───

macro_rules! request_cols {
    () => {
        "id, client_id, redirect_uri, scopes, state, nonce, code_challenge, prompt, max_age, created_at"
    };
}
#[derive(FromRow)]
struct RequestRow {
    id: Uuid,
    client_id: Uuid,
    redirect_uri: String,
    scopes: Vec<String>,
    state: Option<String>,
    nonce: Option<String>,
    code_challenge: String,
    prompt: String,
    max_age: Option<i32>,
    created_at: DateTime<Utc>,
}
impl RequestRow {
    fn prompts(&self, value: &str) -> bool {
        self.prompt.split_whitespace().any(|p| p == value)
    }
    /// Нужен ли свежий вход: `prompt=login` или истёкший `max_age`.
    fn needs_login(&self, me: &Me) -> bool {
        let again = (self.prompts("login") || self.prompts("select_account")) && me.auth_time < self.created_at;
        again || self.max_age.is_some_and(|m| (Utc::now() - me.auth_time).num_seconds() > i64::from(m))
    }
}
async fn load(st: &AppState, id: Uuid) -> AppResult<Option<RequestRow>> {
    let sql = concat!("SELECT ", request_cols!(), " FROM oauth_requests WHERE id = $1 AND expires_at > now()");
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(&st.db).await?)
}
async fn forget(st: &AppState, id: Uuid) -> AppResult<()> {
    sqlx::query("DELETE FROM oauth_requests WHERE id = $1").bind(id).execute(&st.db).await?;
    Ok(())
}

pub fn encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}
pub fn with_params(base: &str, params: &[(&str, &str)]) -> String {
    match url::Url::parse(base) {
        Ok(mut url) => {
            url.query_pairs_mut().extend_pairs(params);
            url.into()
        }
        Err(_) => base.to_string(),
    }
}
/// После этих ошибок в приложение вернуть нельзя: показываем их у себя.
fn error_page(code: &str) -> Redirect {
    Redirect::to(&format!("/error?code={code}"))
}
/// Ошибка в приложение, RFC 6749 4.1.2.1.
fn error_url(st: &AppState, redirect_uri: &str, state: Option<&str>, error: &str, description: &str) -> String {
    let mut params = vec![("error", error), ("error_description", description)];
    params.extend(state.map(|s| ("state", s)));
    params.push(("iss", &st.config.public_url));
    with_params(redirect_uri, &params)
}

#[derive(Deserialize)]
pub struct Authorize {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    scope: Option<String>,
    state: Option<String>,
    nonce: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    prompt: Option<String>,
    max_age: Option<String>,
    response_mode: Option<String>,
    request: Option<String>,
    request_uri: Option<String>,
}
pub async fn authorize(State(st): State<AppState>, ClientIp(ip): ClientIp, me: Option<Me>, Query(q): Query<Authorize>) -> Redirect {
    // Каждый запрос оставляет строку в базе ещё до входа, поэтому частота ограничена
    if !st.limiter.allows("authorize", ip, 60, MINUTE) {
        return error_page("too_many_requests");
    }
    begin(&st, me, q).await.unwrap_or_else(|e| {
        tracing::error!(error = ?e, "authorize failed");
        error_page("server_error")
    })
}

async fn begin(st: &AppState, me: Option<Me>, q: Authorize) -> AppResult<Redirect> {
    let client: Option<ClientRow> = match &q.client_id {
        Some(id) => sqlx::query_as(client_sql!("WHERE c.client_id = $1")).bind(id).fetch_optional(&st.db).await?,
        None => None,
    };
    let Some(client) = client else { return Ok(error_page("invalid_client")) };
    // На чужой адрес не уйдёт даже ошибка: иначе это открытая переадресация
    let Some(redirect_uri) = q.redirect_uri.filter(|u| client.redirect_uris.contains(u)) else {
        return Ok(error_page("invalid_redirect_uri"));
    };
    let state = q.state.as_deref();
    let fail = |error: &str, why: &str| Ok(Redirect::to(&error_url(st, &redirect_uri, state, error, why)));
    if q.request.is_some() {
        return fail("request_not_supported", "request objects are not supported");
    }
    if q.request_uri.is_some() {
        return fail("request_uri_not_supported", "request_uri is not supported");
    }
    if q.response_type.as_deref() != Some("code") {
        return fail("unsupported_response_type", "only response_type=code is supported");
    }
    if q.response_mode.as_deref().is_some_and(|m| m != "query") {
        return fail("invalid_request", "only response_mode=query is supported");
    }
    let asked: Vec<&str> = q.scope.as_deref().unwrap_or("").split_whitespace().collect();
    if !asked.contains(&"openid") {
        return fail("invalid_scope", "scope must include openid");
    }
    // Незнакомые scope отбрасываются молча, как велит OIDC Core 3.1.2.1
    let scopes: Vec<String> = SCOPES.iter().filter(|s| asked.contains(s)).map(|s| (*s).to_string()).collect();
    let challenge = q.code_challenge.as_deref().unwrap_or("");
    if q.code_challenge_method.as_deref() != Some("S256") || !valid_pkce(challenge) {
        return fail("invalid_request", "PKCE is required: code_challenge with code_challenge_method=S256");
    }
    let prompt: Vec<&str> = q.prompt.as_deref().unwrap_or("").split_whitespace().collect();
    if prompt.iter().any(|p| !PROMPTS.contains(p)) || (prompt.contains(&"none") && prompt.len() > 1) {
        return fail("invalid_request", "unsupported prompt value");
    }
    let max_age = match q.max_age.as_deref().map(str::parse::<i32>) {
        None => None,
        Some(Ok(v)) if v >= 0 => Some(v),
        Some(_) => return fail("invalid_request", "max_age must be a non-negative integer"),
    };
    if state.is_some_and(|s| s.len() > 1024) || q.nonce.as_deref().is_some_and(|n| n.len() > 512) {
        return fail("invalid_request", "state or nonce is too long");
    }
    let sql = concat!(
        "INSERT INTO oauth_requests (client_id, redirect_uri, scopes, state, nonce, code_challenge, prompt, max_age, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now() + make_interval(mins => $9)) RETURNING ",
        request_cols!()
    );
    let req: RequestRow = sqlx::query_as(sql)
        .bind(client.id)
        .bind(&redirect_uri)
        .bind(&scopes)
        .bind(state)
        .bind(&q.nonce)
        .bind(challenge)
        .bind(prompt.join(" "))
        .bind(max_age)
        .bind(REQUEST_MIN)
        .fetch_one(&st.db)
        .await?;
    resume(st, me, req, &client).await
}

/// Следующий шаг: вход, согласие или сразу код в приложение.
async fn resume(st: &AppState, me: Option<Me>, req: RequestRow, client: &ClientRow) -> AppResult<Redirect> {
    let silent = req.prompts("none");
    let refuse = async |error: &str, why: &str| {
        forget(st, req.id).await?;
        Ok(Redirect::to(&error_url(st, &req.redirect_uri, req.state.as_deref(), error, why)))
    };
    let me = match me {
        Some(me) if !req.needs_login(&me) => me,
        _ if silent => return refuse("login_required", "the user is not signed in").await,
        _ => return Ok(Redirect::to(&format!("/login?request={}", req.id))),
    };
    if service_role(st, me.user.id, client.service_id).await?.is_none() {
        if silent {
            return refuse("access_denied", "the user has no access to this service").await;
        }
        forget(st, req.id).await?;
        return Ok(Redirect::to(&format!("/waiting?app={}", encode(&client.name))));
    }
    if !client.first_party {
        let given: Option<Vec<String>> = sqlx::query_scalar("SELECT scopes FROM oauth_consents WHERE user_id = $1 AND client_id = $2")
            .bind(me.user.id)
            .bind(client.id)
            .fetch_optional(&st.db)
            .await?;
        let covered = given.is_some_and(|g| req.scopes.iter().all(|s| g.contains(s)));
        if !covered || req.prompts("consent") {
            if silent {
                return refuse("consent_required", "the user has not approved this application yet").await;
            }
            return Ok(Redirect::to(&format!("/consent?request={}", req.id)));
        }
    }
    Ok(Redirect::to(&answer(st, &req, &me).await?))
}

/// Код уходит в приложение, запрос закрыт.
async fn answer(st: &AppState, req: &RequestRow, me: &Me) -> AppResult<String> {
    consent(&st.db, me.user.id, req.client_id, &req.scopes).await?;
    let code = issue_code(
        &st.db,
        &NewCode {
            client: req.client_id,
            user: me.user.id,
            redirect_uri: &req.redirect_uri,
            scopes: &req.scopes,
            nonce: req.nonce.as_deref(),
            challenge: &req.code_challenge,
            auth_time: me.auth_time,
            secs: CODE_SECS,
        },
    )
    .await?;
    forget(st, req.id).await?;
    let mut params = vec![("code", code.as_str())];
    params.extend(req.state.as_deref().map(|s| ("state", s)));
    params.push(("iss", &st.config.public_url));
    Ok(with_params(&req.redirect_uri, &params))
}
async fn consent(db: &PgPool, user: Uuid, client: Uuid, scopes: &[String]) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO oauth_consents (user_id, client_id, scopes) VALUES ($1, $2, $3) ON CONFLICT (user_id, client_id) DO UPDATE
         SET scopes = ARRAY(SELECT DISTINCT unnest(oauth_consents.scopes || EXCLUDED.scopes)), last_used_at = now()",
    )
    .bind(user)
    .bind(client)
    .bind(scopes)
    .execute(db)
    .await?;
    Ok(())
}

struct NewCode<'a> {
    client: Uuid,
    user: Uuid,
    redirect_uri: &'a str,
    scopes: &'a [String],
    nonce: Option<&'a str>,
    challenge: &'a str,
    auth_time: DateTime<Utc>,
    secs: i64,
}
async fn issue_code(db: &PgPool, c: &NewCode<'_>) -> AppResult<String> {
    let code = random_token()?;
    sqlx::query(
        "INSERT INTO oauth_codes (code_hash, client_id, user_id, redirect_uri, scopes, nonce, code_challenge, auth_time, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(&sha256(&code)[..])
    .bind(c.client)
    .bind(c.user)
    .bind(c.redirect_uri)
    .bind(c.scopes)
    .bind(c.nonce)
    .bind(c.challenge)
    .bind(c.auth_time)
    .bind(Utc::now() + TimeDelta::seconds(c.secs))
    .execute(db)
    .await?;
    Ok(code)
}
/// Код для телевизора: он вошёл в Хаб и теперь входит в сервис. Обменяет код сам сервис.
pub async fn device_code(db: &PgPool, user: Uuid, client: Uuid, challenge: &str, auth_time: DateTime<Utc>) -> AppResult<String> {
    let scopes: Vec<String> = SCOPES.iter().map(|s| (*s).to_string()).collect();
    consent(db, user, client, &scopes).await?;
    let code = NewCode { client, user, redirect_uri: tv::REDIRECT, scopes: &scopes, nonce: None, challenge, auth_time, secs: 300 };
    issue_code(db, &code).await
}

// ─── Страницы входа и согласия ───

/// Сюда ведёт страница входа, когда человек вошёл.
pub async fn proceed(State(st): State<AppState>, me: Option<Me>, Path(id): Path<Uuid>) -> Redirect {
    let next = async {
        let Some(req) = load(&st, id).await? else { return Ok(error_page("expired")) };
        let Some(client) = client_by_id(&st.db, req.client_id).await? else { return Ok(error_page("invalid_client")) };
        resume(&st, me, req, &client).await
    };
    next.await.unwrap_or_else(|e: AppError| {
        tracing::error!(error = ?e, "cannot continue the sign-in");
        error_page("server_error")
    })
}
pub async fn request_info(State(st): State<AppState>, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let req = load(&st, id).await?.ok_or(AppError::NotFound)?;
    let client = client_by_id(&st.db, req.client_id).await?.ok_or(AppError::NotFound)?;
    Ok(Json(json!({"id": req.id, "app": client.name, "kind": client.kind, "homepage": client.homepage, "scopes": req.scopes})))
}
#[derive(Deserialize, utoipa::ToSchema)]
pub struct Answer {
    approve: bool,
}
/// Ответ на странице согласия. Возвращает, куда браузеру идти дальше.
pub async fn decide(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>, Input(a): Input<Answer>) -> AppResult<Json<Value>> {
    let req = load(&st, id).await?.ok_or(AppError::NotFound)?;
    let client = client_by_id(&st.db, req.client_id).await?.ok_or(AppError::NotFound)?;
    let to = if !a.approve || service_role(&st, me.user.id, client.service_id).await?.is_none() {
        forget(&st, req.id).await?;
        error_url(&st, &req.redirect_uri, req.state.as_deref(), "access_denied", "the user declined the request")
    } else if req.needs_login(&me) {
        format!("/login?request={}", req.id)
    } else {
        answer(&st, &req, &me).await?
    };
    Ok(Json(json!({"redirect": to})))
}

// ─── Токены ───

/// Ошибка по RFC 6749 5.2.
pub fn oauth_error(status: StatusCode, error: &str, description: &str) -> Response {
    let body = Json(json!({"error": error, "error_description": description}));
    let mut res = (status, [(header::CACHE_CONTROL, "no-store"), (header::PRAGMA, "no-cache")], body).into_response();
    if status == StatusCode::UNAUTHORIZED {
        res.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"oauth\""));
    }
    res
}
fn invalid(why: &str) -> Response {
    oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", why)
}

pub async fn token(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    // Сервисы ходят с одного адреса за всех своих людей
    if !st.limiter.allows("token", ip, 600, MINUTE) {
        return oauth_error(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many requests");
    }
    let result = match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => by_code(&st, &headers, &form).await,
        Some("refresh_token") => by_refresh(&st, &headers, &form).await,
        Some(tv::GRANT) => crate::tv::token(&st, &form).await,
        _ => Ok(oauth_error(StatusCode::BAD_REQUEST, "unsupported_grant_type", "use authorization_code, refresh_token or device_code")),
    };
    result.unwrap_or_else(|e| {
        tracing::error!(error = ?e, "token endpoint failed");
        oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "internal server error")
    })
}

#[derive(FromRow)]
struct CodeRow {
    client_id: Uuid,
    user_id: Uuid,
    redirect_uri: String,
    scopes: Vec<String>,
    nonce: Option<String>,
    code_challenge: String,
    auth_time: DateTime<Utc>,
    family: Uuid,
    expires_at: DateTime<Utc>,
}
async fn by_code(st: &AppState, headers: &HeaderMap, form: &HashMap<String, String>) -> AppResult<Response> {
    let field = |k: &str| form.get(k).map_or("", String::as_str);
    let client = match client(st, headers, Some(form)).await? {
        Ok(c) => c,
        Err(why) => return Ok(oauth_error(StatusCode::UNAUTHORIZED, "invalid_client", why)),
    };
    let hash = sha256(field("code"));
    let row: Option<CodeRow> = sqlx::query_as(
        "UPDATE oauth_codes SET used_at = now() WHERE code_hash = $1 AND used_at IS NULL AND client_id = $2
         RETURNING client_id, user_id, redirect_uri, scopes, nonce, code_challenge, auth_time, family, expires_at",
    )
    .bind(&hash[..])
    .bind(client.id)
    .fetch_optional(&st.db)
    .await?;
    let Some(row) = row else {
        // Код предъявлен второй раз: всё, что по нему выдано, отзывается (RFC 6749 4.1.2)
        let family: Option<Uuid> = sqlx::query_scalar("SELECT family FROM oauth_codes WHERE code_hash = $1 AND client_id = $2")
            .bind(&hash[..])
            .bind(client.id)
            .fetch_optional(&st.db)
            .await?;
        if let Some(family) = family {
            revoke_family(&st.db, family).await?;
        }
        return Ok(invalid("the code is invalid, expired or already used"));
    };
    if row.expires_at < Utc::now() {
        return Ok(invalid("the code is invalid, expired or already used"));
    }
    if field("redirect_uri") != row.redirect_uri {
        return Ok(invalid("redirect_uri does not match the authorization request"));
    }
    let verifier = field("code_verifier");
    if !valid_pkce(verifier) || pkce_challenge(verifier) != row.code_challenge {
        return Ok(invalid("code_verifier does not match code_challenge"));
    }
    let grant = Grant { client, user: row.user_id, scopes: row.scopes, family: row.family, auth_time: row.auth_time, nonce: row.nonce };
    debug_assert_eq!(row.client_id, grant.client.id);
    issue(st, grant).await
}

#[derive(FromRow)]
struct RefreshRow {
    user_id: Uuid,
    scopes: Vec<String>,
    family: Uuid,
    auth_time: DateTime<Utc>,
    used_at: Option<DateTime<Utc>>,
    expires_at: DateTime<Utc>,
}
async fn by_refresh(st: &AppState, headers: &HeaderMap, form: &HashMap<String, String>) -> AppResult<Response> {
    let client = match client(st, headers, Some(form)).await? {
        Ok(c) => c,
        Err(why) => return Ok(oauth_error(StatusCode::UNAUTHORIZED, "invalid_client", why)),
    };
    let row: Option<RefreshRow> = sqlx::query_as(
        "UPDATE oauth_refresh_tokens t SET used_at = COALESCE(t.used_at, now())
         FROM (SELECT token_hash, used_at FROM oauth_refresh_tokens WHERE token_hash = $1 AND client_id = $2 FOR UPDATE) o
         WHERE t.token_hash = o.token_hash RETURNING t.user_id, t.scopes, t.family, t.auth_time, o.used_at, t.expires_at",
    )
    .bind(&sha256(form.get("refresh_token").map_or("", String::as_str))[..])
    .bind(client.id)
    .fetch_optional(&st.db)
    .await?;
    let Some(row) = row.filter(|r| r.expires_at > Utc::now()) else { return Ok(invalid("the refresh token is invalid or expired")) };
    if row.used_at.is_some_and(|at| Utc::now() - at > RETRY) {
        // Одноразовый токен предъявлен снова: им пользуется кто-то ещё
        revoke_family(&st.db, row.family).await?;
        tracing::warn!(client = client.client_id, "a used refresh token came back, the session is revoked");
        return Ok(invalid("the refresh token was already used"));
    }
    // Можно попросить меньше, чем было выдано, но не больше
    let scopes: Vec<String> = match form.get("scope") {
        Some(s) => {
            let asked: Vec<String> = s.split_whitespace().map(str::to_string).collect();
            if asked.iter().any(|s| !row.scopes.contains(s)) {
                return Ok(oauth_error(StatusCode::BAD_REQUEST, "invalid_scope", "the scope exceeds the original grant"));
            }
            asked
        }
        None => row.scopes,
    };
    issue(st, Grant { client, user: row.user_id, scopes, family: row.family, auth_time: row.auth_time, nonce: None }).await
}

struct Grant {
    client: ClientRow,
    user: Uuid,
    scopes: Vec<String>,
    family: Uuid,
    auth_time: DateTime<Utc>,
    nonce: Option<String>,
}
async fn issue(st: &AppState, g: Grant) -> AppResult<Response> {
    // Доступ могли забрать, пока код или токен лежал у приложения
    let Some(claims) = claims(st, g.user, &g.client, &g.scopes).await? else {
        revoke_family(&st.db, g.family).await?;
        return Ok(invalid("the user has no access to this service"));
    };
    let access = random_token()?;
    let mut tx = st.db.begin().await?;
    sqlx::query(
        "INSERT INTO oauth_access_tokens (token_hash, client_id, user_id, scopes, family, expires_at) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(&sha256(&access)[..])
    .bind(g.client.id)
    .bind(g.user)
    .bind(&g.scopes)
    .bind(g.family)
    .bind(Utc::now() + TimeDelta::seconds(ACCESS_SECS))
    .execute(&mut *tx)
    .await?;
    let refresh = if g.scopes.iter().any(|s| s == OFFLINE) {
        let refresh = format!("{}{}", prefix::REFRESH, random_token()?);
        sqlx::query(
            "INSERT INTO oauth_refresh_tokens (token_hash, client_id, user_id, scopes, family, auth_time, expires_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(&sha256(&refresh)[..])
        .bind(g.client.id)
        .bind(g.user)
        .bind(&g.scopes)
        .bind(g.family)
        .bind(g.auth_time)
        .bind(Utc::now() + TimeDelta::days(REFRESH_DAYS))
        .execute(&mut *tx)
        .await?;
        Some(refresh)
    } else {
        None
    };
    sqlx::query("UPDATE oauth_clients SET last_used_at = now() WHERE id = $1").bind(g.client.id).execute(&mut *tx).await?;
    tx.commit().await?;

    let now = Utc::now().timestamp();
    let mut c = claims;
    let extra = json!({
        "iss": st.config.public_url, "aud": g.client.client_id, "azp": g.client.client_id, "iat": now, "exp": now + ACCESS_SECS,
        "auth_time": g.auth_time.timestamp(), "at_hash": at_hash(&access),
    });
    if let Value::Object(extra) = extra {
        c.extend(extra);
    }
    if let Some(nonce) = g.nonce {
        c.insert("nonce".into(), json!(nonce));
    }
    let mut body = json!({
        "access_token": access, "token_type": "Bearer", "expires_in": ACCESS_SECS, "id_token": st.keys.sign(&Value::Object(c))?,
        "scope": g.scopes.join(" "),
    });
    if let Some(refresh) = refresh {
        body["refresh_token"] = json!(refresh);
    }
    Ok(([(header::CACHE_CONTROL, "no-store"), (header::PRAGMA, "no-cache")], Json(body)).into_response())
}
async fn revoke_family(db: &PgPool, family: Uuid) -> AppResult<()> {
    sqlx::query("DELETE FROM oauth_access_tokens WHERE family = $1").bind(family).execute(db).await?;
    sqlx::query("DELETE FROM oauth_refresh_tokens WHERE family = $1").bind(family).execute(db).await?;
    Ok(())
}

/// Что приложение узнаёт о человеке. `None` — доступа у него нет.
async fn claims(st: &AppState, user: Uuid, client: &ClientRow, scopes: &[String]) -> AppResult<Option<Map<String, Value>>> {
    let Some(role) = service_role(st, user, client.service_id).await? else { return Ok(None) };
    let Some(u) = User::active(&st.db, user).await? else { return Ok(None) };
    let has = |s: &str| scopes.iter().any(|x| x == s);
    let mut c = Map::new();
    let mut set = |k: &str, v: Value| c.insert(k.into(), v);
    set("sub", json!(u.id));
    if has("profile") {
        set("name", json!(u.display_name));
        set("preferred_username", json!(u.handle));
        if let Some(a) = avatar(u.avatar_key.as_deref()) {
            set("picture", json!(st.config.url(&a)));
        }
        set("updated_at", json!(u.updated_at.timestamp()));
        set("locale", json!(u.lang));
        // ["admin"] у администраторов, [] у остальных: сервисы сверяют при каждом входе
        set("roles", if role == "admin" { json!(["admin"]) } else { json!([]) });
        set("service_role", json!(role));
        set("max_age_rating", json!(u.max_age_rating));
        set("private_session", json!(u.private()));
    }
    if has("email")
        && let Some(e) = &u.email
    {
        set("email", json!(e));
        set("email_verified", json!(u.email_verified));
    }
    Ok(Some(c))
}

pub async fn userinfo(State(st): State<AppState>, headers: HeaderMap) -> Response {
    let result = async {
        let row: Option<(Uuid, Vec<String>, Uuid)> =
            sqlx::query_as("SELECT user_id, scopes, client_id FROM oauth_access_tokens WHERE token_hash = $1 AND expires_at > now()")
                .bind(&sha256(bearer(&headers).unwrap_or(""))[..])
                .fetch_optional(&st.db)
                .await?;
        let Some((user, scopes, client)) = row else { return Ok(None) };
        let Some(client) = client_by_id(&st.db, client).await? else { return Ok(None) };
        claims(&st, user, &client, &scopes).await
    };
    match result.await {
        Ok(Some(c)) => ([(header::CACHE_CONTROL, "no-store")], Json(Value::Object(c))).into_response(),
        Ok(None) => {
            let body = Json(json!({"error": "invalid_token", "error_description": "the access token is invalid or expired"}));
            (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer error=\"invalid_token\"")], body).into_response()
        }
        Err(e) => e.into_response(),
    }
}

/// RFC 7009. О незнакомом токене не сообщает: отвечает так же.
pub async fn revoke(State(st): State<AppState>, headers: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Response {
    let result = async {
        let client = match client(&st, &headers, Some(&form)).await? {
            Ok(c) => c,
            Err(why) => return Ok(oauth_error(StatusCode::UNAUTHORIZED, "invalid_client", why)),
        };
        let family: Option<Uuid> = sqlx::query_scalar(
            "SELECT family FROM oauth_refresh_tokens WHERE token_hash = $1 AND client_id = $2
             UNION ALL SELECT family FROM oauth_access_tokens WHERE token_hash = $1 AND client_id = $2 LIMIT 1",
        )
        .bind(&sha256(form.get("token").map_or("", String::as_str))[..])
        .bind(client.id)
        .fetch_optional(&st.db)
        .await?;
        if let Some(family) = family {
            revoke_family(&st.db, family).await?;
        }
        Ok::<_, AppError>(StatusCode::OK.into_response())
    };
    result.await.unwrap_or_else(|e| {
        tracing::error!(error = ?e, "revocation failed");
        oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "internal server error")
    })
}

// ─── Приложения, которым человек открыл аккаунт ───

pub async fn my_apps(State(st): State<AppState>, me: Me) -> AppResult<Json<Value>> {
    let rows: Vec<(Uuid, String, String, Option<String>, Vec<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT c.id, c.name, s.kind, COALESCE(c.homepage, s.public_url), g.scopes, g.last_used_at
         FROM oauth_consents g JOIN oauth_clients c ON c.id = g.client_id JOIN services s ON s.id = c.service_id
         WHERE g.user_id = $1 AND NOT c.first_party ORDER BY g.last_used_at DESC",
    )
    .bind(me.user.id)
    .fetch_all(&st.db)
    .await?;
    let item =
        |(id, name, kind, url, scopes, at)| json!({"id": id, "name": name, "kind": kind, "url": url, "scopes": scopes, "lastUsedAt": at});
    Ok(Json(json!({"items": rows.into_iter().map(item).collect::<Vec<_>>()})))
}
pub async fn forget_app(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let mut tx = st.db.begin().await?;
    for sql in [
        "DELETE FROM oauth_access_tokens WHERE user_id = $1 AND client_id = $2",
        "DELETE FROM oauth_refresh_tokens WHERE user_id = $1 AND client_id = $2",
        "DELETE FROM oauth_consents WHERE user_id = $1 AND client_id = $2",
    ] {
        sqlx::query(sql).bind(me.user.id).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Отжившее: запросы, коды, токены, сессии.
pub async fn sweep(db: &PgPool) -> AppResult<()> {
    for sql in [
        "DELETE FROM oauth_requests WHERE expires_at < now()",
        // Использованные коды нужны ещё сутки: по ним ловится повтор
        "DELETE FROM oauth_codes WHERE expires_at < now() - interval '1 day'",
        "DELETE FROM oauth_access_tokens WHERE expires_at < now()",
        "DELETE FROM oauth_refresh_tokens WHERE expires_at < now()",
        "DELETE FROM sessions WHERE expires_at < now()",
        "DELETE FROM tv_device_codes WHERE expires_at < now()",
        "DELETE FROM service_pair_codes WHERE expires_at < now() - interval '1 day'",
        "DELETE FROM invites WHERE expires_at < now() - interval '30 days'",
    ] {
        sqlx::query(sql).execute(db).await?;
    }
    Ok(())
}

/// Отозвать всё, что приложению выдано на этого человека: доступ закрыли.
pub async fn revoke_access(db: &PgPool, user: Uuid, service: Option<Uuid>) -> AppResult<()> {
    for sql in [
        "DELETE FROM oauth_access_tokens t USING oauth_clients c WHERE c.id = t.client_id AND t.user_id = $1 AND ($2 IS NULL OR c.service_id = $2)",
        "DELETE FROM oauth_refresh_tokens t USING oauth_clients c WHERE c.id = t.client_id AND t.user_id = $1 AND ($2 IS NULL OR c.service_id = $2)",
        "DELETE FROM oauth_codes t USING oauth_clients c WHERE c.id = t.client_id AND t.user_id = $1 AND ($2 IS NULL OR c.service_id = $2)",
    ] {
        sqlx::query(sql).bind(user).bind(service).execute(db).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_are_appended() {
        assert_eq!(
            with_params("https://app.example/cb?x=1", &[("code", "a b"), ("state", "s")]),
            "https://app.example/cb?x=1&code=a+b&state=s"
        );
    }

    #[test]
    fn basic_auth_is_form_decoded() {
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, HeaderValue::from_str(&format!("Basic {}", STANDARD.encode("my%20app:s%2Bcret"))).unwrap());
        assert_eq!(basic(&h), Some(("my app".into(), "s+cret".into())));
    }

    #[test]
    fn friends_scope_is_advertised() {
        assert!(SCOPES.contains(&dalyhub_protocol::oidc::FRIENDS));
    }
}
