//! Сервисы дома: что подключено, как подключить ещё и как сменить адрес.

use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{StatusCode, request::Parts},
};
use chrono::{DateTime, TimeDelta, Utc};
use dalyhub_docker::stack;
use dalyhub_protocol::{
    Kind,
    bridge::{self as wire, Manifest},
    pair::{self, ALPHABET},
    token as prefix,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection, PgPool, types::Json as Db};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::{home_name, some},
    auth::Admin,
    config::origin,
    crypto::{random_bytes, random_code, random_token, sha256},
    error::{AppError, AppResult, Input, Path, bad, bearer},
    jobs::{self, Done},
    live::{To, What},
    managed::Spec,
    notify,
    ratelimit::MINUTE,
    state::{AppState, ClientIp},
};

#[derive(Clone, Debug, FromRow)]
pub struct Service {
    pub id: Uuid,
    pub slug: String,
    kind: String,
    pub mode: String,
    pub title: String,
    pub accent_hex: String,
    pub public_url: String,
    pub pending_url: Option<String>,
    pub internal_url: Option<String>,
    pub bridge_salt: Option<Vec<u8>>,
    pub docker_spec: Option<Db<Spec>>,
    pub auto_update: bool,
    pub task: Option<Db<Task>>,
    pub version: Option<String>,
    pub latest_version: Option<String>,
    pub release_note: Option<String>,
    pub health_status: String,
    pub manifest: Option<Db<Manifest>>,
    pub last_backup_at: Option<DateTime<Utc>>,
    pub last_backup_bytes: Option<i64>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}
/// Чем занят сервис: установка, обновление или первая проверка после подключения.
#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Task {
    /// `install`, `update`, `restart`, `backup`, `pair`
    pub kind: String,
    /// Шаг, который идёт сейчас
    pub step: Option<String>,
    /// Код неудачи: `download_failed`, `unhealthy`…
    pub error: Option<String>,
    pub message: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub done: bool,
}

macro_rules! service_sql {
    ($tail:literal) => {
        concat!(
            "SELECT id, slug, kind, mode, title, accent_hex, public_url, pending_url, internal_url, bridge_salt, docker_spec, auto_update, task,
                    version, latest_version, release_note, health_status, manifest, last_backup_at, last_backup_bytes, last_seen_at, created_at
             FROM services ",
            $tail
        )
    };
}

impl Service {
    pub fn kind(&self) -> Kind {
        Kind::parse(&self.kind).unwrap_or(Kind::OidcOnly)
    }
    pub fn daly(&self) -> bool {
        self.kind().is_daly()
    }
    /// Куда Хаб обращается сам.
    pub fn base(&self) -> &str {
        self.internal_url.as_deref().unwrap_or(&self.public_url)
    }
    /// Адрес на сайте этого сервиса.
    pub fn owns(&self, url: &str) -> bool {
        url.strip_prefix(&self.public_url).is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
    }
    /// Ссылка, которая откроет приложение именно этого сервиса.
    pub fn app_link(&self, url: &str) -> bool {
        self.kind().app_scheme().is_some_and(|s| url.strip_prefix(s).is_some_and(|rest| rest.starts_with("://")))
    }
    pub fn token(&self, st: &AppState) -> Option<String> {
        self.bridge_salt.as_deref().map(|salt| bridge_token(st, self.id, salt))
    }
    pub async fn find(db: &PgPool, id: Uuid) -> AppResult<Self> {
        Ok(sqlx::query_as(service_sql!("WHERE id = $1")).bind(id).fetch_one(db).await?)
    }
    pub async fn all(db: &PgPool) -> sqlx::Result<Vec<Self>> {
        sqlx::query_as(service_sql!(
            "ORDER BY array_position(ARRAY['dalycinema', 'dalywave', 'dalyphotos', 'oidc_only'], kind), created_at"
        ))
        .fetch_all(db)
        .await
    }
    /// Сервисы экосистемы, куда человека пускают. Те, что ещё ставятся, не в счёт: открывать пока нечего.
    pub async fn mine(db: &PgPool, user: Uuid) -> AppResult<Vec<Self>> {
        Ok(sqlx::query_as(service_sql!(
            "s WHERE kind <> 'oidc_only' AND health_status <> 'installing' AND EXISTS (
                 SELECT 1 FROM users u LEFT JOIN service_grants g ON g.user_id = u.id AND g.service_id = s.id
                 WHERE u.id = $1 AND u.disabled_at IS NULL AND (u.role = 'admin' OR g.user_id IS NOT NULL))
             ORDER BY array_position(ARRAY['dalycinema', 'dalywave', 'dalyphotos'], kind), created_at"
        ))
        .bind(user)
        .fetch_all(db)
        .await?)
    }
}
fn bridge_token(st: &AppState, id: Uuid, salt: &[u8]) -> String {
    format!("{}{}", prefix::BRIDGE, st.vault.sign("bridge", &[id.as_bytes(), salt].concat()))
}

/// Сервис, который обратился по своему токену моста.
pub struct Caller(pub Service);
impl FromRequestParts<AppState> for Caller {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> AppResult<Self> {
        let token = bearer(&parts.headers).filter(|t| t.starts_with(prefix::BRIDGE)).ok_or(AppError::Unauthorized)?;
        let found = sqlx::query_as(service_sql!("WHERE bridge_token_hash = $1")).bind(&sha256(token)[..]).fetch_optional(&st.db).await?;
        found.map(Self).ok_or(AppError::Unauthorized)
    }
}

// ─── Ключи сервиса ───

/// Новый клиент OIDC, токен моста или и то и другое. Секрет виден один раз.
pub struct Keys {
    pub client_id: String,
    pub client_secret: String,
    pub bridge_token: String,
}
pub async fn issue_keys(
    st: &AppState,
    tx: &mut PgConnection,
    id: Uuid,
    kind: Kind,
    name: &str,
    home: &str,
    redirects: &[String],
) -> AppResult<Keys> {
    let client_secret = format!("{}{}", prefix::CLIENT, random_token()?);
    let new_id = format!("{}-{}", if kind.is_daly() { kind.as_str() } else { "app" }, random_code(b"abcdefghjkmnpqrstvwxyz23456789", 8)?);
    // Имя клиента у подключённого заново сервиса прежнее: согласия и токены людей остаются в силе
    let client_id: String = sqlx::query_scalar(
        "INSERT INTO oauth_clients (client_id, secret_hash, service_id, name, homepage, redirect_uris, first_party) VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (service_id) DO UPDATE SET secret_hash = $2, name = $4, homepage = $5, redirect_uris = $6 RETURNING client_id",
    )
    .bind(new_id)
    .bind(&sha256(&client_secret)[..])
    .bind(id)
    .bind(name)
    .bind(home)
    .bind(redirects)
    .bind(kind.is_daly())
    .fetch_one(&mut *tx)
    .await?;
    let salt = random_bytes::<16>()?;
    let bridge_token = bridge_token(st, id, &salt);
    if kind.is_daly() {
        sqlx::query("UPDATE services SET bridge_salt = $2, bridge_token_hash = $3 WHERE id = $1")
            .bind(id)
            .bind(&salt[..])
            .bind(&sha256(&bridge_token)[..])
            .execute(tx)
            .await?;
    }
    Ok(Keys { client_id, client_secret, bridge_token })
}

pub struct NewService<'a> {
    pub kind: Kind,
    pub mode: &'a str,
    pub title: &'a str,
    pub public_url: &'a str,
    pub health: &'a str,
}
pub async fn insert(tx: &mut PgConnection, n: &NewService<'_>) -> AppResult<(Uuid, String)> {
    // Два одинаковых имени сразу не выдать: на время вставки очередь
    sqlx::query("LOCK TABLE services IN SHARE ROW EXCLUSIVE MODE").execute(&mut *tx).await?;
    let base = n.kind.slug();
    let busy: Vec<String> = sqlx::query_scalar("SELECT slug FROM services").fetch_all(&mut *tx).await?;
    let slug =
        std::iter::once(base.to_string()).chain((2..).map(|i| format!("{base}-{i}"))).find(|s| !busy.contains(s)).unwrap_or_default();
    let id = sqlx::query_scalar(
        "INSERT INTO services (slug, kind, mode, title, accent_hex, public_url, health_status) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(&slug)
    .bind(n.kind.as_str())
    .bind(n.mode)
    .bind(n.title)
    .bind(n.kind.accent())
    .bind(n.public_url)
    .bind(n.health)
    .fetch_one(tx)
    .await?;
    Ok((id, slug))
}

// ─── Подключение по коду ───

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
pub struct NewCode {
    #[schema(value_type = Option<String>)]
    pub kind: Option<Kind>,
    /// Подключить заново уже известный сервис: ключи сменятся, доступы людей останутся
    pub service_id: Option<Uuid>,
}
pub async fn new_pair_code(State(st): State<AppState>, me: Admin, Input(n): Input<NewCode>) -> AppResult<(StatusCode, Json<Value>)> {
    let kind = match n.service_id {
        Some(id) => {
            let s = Service::find(&st.db, id).await?;
            if s.mode == "managed" || !s.daly() {
                return Err(bad("not_paired", "этот сервис подключён не по коду"));
            }
            Some(s.kind())
        }
        None => n.kind,
    };
    let body = random_code(ALPHABET, 8)?;
    let code = format!("PAIR-{}-{}", &body[..4], &body[4..]);
    let expires = Utc::now() + TimeDelta::seconds(pair::TTL_SECS);
    sqlx::query("INSERT INTO service_pair_codes (code, expected_kind, service_id, created_by, expires_at) VALUES ($1, $2, $3, $4, $5)")
        .bind(&code)
        .bind(kind.map(Kind::as_str))
        .bind(n.service_id)
        .bind(me.0.user.id)
        .bind(expires)
        .execute(&st.db)
        .await?;
    Ok((StatusCode::CREATED, Json(json!({"code": code, "expiresAt": expires, "hubUrl": st.config.public_url}))))
}
/// Диалог «Подключить» спрашивает, дошло ли дело до конца.
pub async fn pair_code(State(st): State<AppState>, _: Admin, Path(code): Path<String>) -> AppResult<Json<Value>> {
    let row: (DateTime<Utc>, Option<Uuid>) =
        sqlx::query_as("SELECT expires_at, used_by FROM service_pair_codes WHERE code = $1").bind(&code).fetch_one(&st.db).await?;
    let service = match row.1 {
        Some(id) => Some(info(&st, &Service::find(&st.db, id).await?).await?),
        None => None,
    };
    Ok(Json(json!({"code": code, "expiresAt": row.0, "expired": row.1.is_none() && row.0 < Utc::now(), "service": service})))
}

/// Сюда приходит сам сервис с кодом, который ввёл в нём администратор.
pub async fn pair(State(st): State<AppState>, ClientIp(ip): ClientIp, Input(r): Input<pair::Request>) -> AppResult<Json<pair::Response>> {
    st.limiter.check("pair", ip, 10, MINUTE)?;
    let wrong = || bad("bad_code", "код не подошёл или устарел");
    let code = pair::normalize(&r.code).ok_or_else(wrong)?;
    let kind = r.manifest.kind;
    if !kind.is_daly() {
        return Err(bad("bad_kind", "по коду подключаются только сервисы Daly"));
    }
    if r.manifest.protocol < wire::VERSION {
        return Err(bad("old_service", "сервис слишком старый: обновите его и попробуйте ещё раз"));
    }
    let url = origin(&r.manifest.public_url)
        .ok_or_else(|| bad("bad_address", "сервис прислал неверный адрес: нужен вид https://cinema.example.com"))?;
    let redirects = if r.redirect_uris.is_empty() { stack::redirect_uris(kind, &url) } else { r.redirect_uris };
    let near = |u: &String| origin_of(u).as_deref() == Some(&url);
    if redirects.len() > 10 || !redirects.iter().all(near) {
        return Err(bad("bad_redirect", "адреса возврата должны вести на сам сервис"));
    }
    let inside = r.internal_url.as_deref().map(|u| origin(u).ok_or_else(|| bad("bad_address", "адрес — вида http://192.168.1.20:8500")));
    let inside = inside.transpose()?;
    let title = title(r.manifest.name.as_deref(), kind);

    let mut tx = st.db.begin().await?;
    let row: Option<(Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT expected_kind, service_id FROM service_pair_codes WHERE code = $1 AND used_at IS NULL AND expires_at > now() FOR UPDATE",
    )
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await?;
    let (expected, again) = row.ok_or_else(wrong)?;
    if expected.is_some_and(|e| e != kind.as_str()) {
        return Err(bad("other_kind", "этот код выдан для другого сервиса"));
    }
    // Тот же сервис подключают второй раз: вторая карточка не нужна
    let known: Option<Uuid> = match again {
        Some(id) => Some(id),
        None => {
            sqlx::query_scalar("SELECT id FROM services WHERE kind = $1 AND public_url = $2 AND mode = 'paired'")
                .bind(kind.as_str())
                .bind(&url)
                .fetch_optional(&mut *tx)
                .await?
        }
    };
    let id = match known {
        Some(id) => id,
        None => insert(&mut tx, &NewService { kind, mode: "paired", title: &title, public_url: &url, health: "unknown" }).await?.0,
    };
    let keys = issue_keys(&st, &mut tx, id, kind, &title, &url, &redirects).await?;
    let task = Task { kind: "pair".into(), step: Some("answered".into()), started_at: Some(Utc::now()), ..Task::default() };
    sqlx::query(
        "UPDATE services SET public_url = $2, pending_url = NULL, version = $3, manifest = $4, title = $5, task = $6, health_status = 'ok', last_seen_at = now(),
             internal_url = COALESCE($7, internal_url) WHERE id = $1",
    )
    .bind(id)
    .bind(&url)
    .bind(&r.manifest.version)
    .bind(Db(&r.manifest))
    .bind(&title)
    .bind(Db(task))
    .bind(inside)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE service_pair_codes SET used_at = now(), used_by = $2 WHERE code = $1")
        .bind(&code)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    st.bridge.forget(id);
    // Сервису нужна секунда, чтобы сохранить ключи и начать отвечать
    let check = jobs::NewJob::new("pair-check", json!({"service": id}))
        .key(format!("pair-check:{id}"))
        .at(Some(Utc::now() + TimeDelta::seconds(2)))
        .tries(4);
    jobs::add(&st.db, check).await?;
    st.live.send(To::All, What::Services);
    tracing::info!(service = kind.as_str(), url, "service paired");

    let hub = st.config.public_url.clone();
    Ok(Json(pair::Response {
        service_id: id,
        hub_name: home_name(&st.db).await?.unwrap_or_else(|| "DalyHub".into()),
        friends_endpoint: format!("{hub}/oauth/friends"),
        hub_url: hub,
        oidc_issuer: st.config.public_url.clone(),
        oidc_client_id: keys.client_id,
        oidc_client_secret: keys.client_secret,
        bridge_token: keys.bridge_token,
    }))
}
fn origin_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.origin().ascii_serialization())
}
fn title(name: Option<&str>, kind: Kind) -> String {
    let name = name.map(str::trim).filter(|n| !n.is_empty()).map(|n| n.chars().take(40).collect());
    name.unwrap_or_else(|| kind.title().to_string())
}

#[derive(Deserialize)]
pub struct Check {
    service: Uuid,
}
/// Последний шаг — `shelf`: мост отвечает, полка появится.
async fn pair_step(st: &AppState, id: Uuid, step: &str, error: Option<String>) -> sqlx::Result<()> {
    let code = error.as_ref().map(|_| "bridge_silent".to_string());
    let task = Task {
        kind: "pair".into(),
        step: Some(step.into()),
        done: code.is_none(),
        error: code,
        message: error,
        started_at: Some(Utc::now()),
    };
    sqlx::query("UPDATE services SET task = $2 WHERE id = $1").bind(id).bind(Db(task)).execute(&st.db).await?;
    st.live.send(To::Admins, What::Services);
    Ok(())
}
/// После подключения: отвечает ли мост и приходит ли полка. Шаги видны в диалоге.
pub async fn check_pair(st: &AppState, c: Check) -> Done {
    let service = Service::find(&st.db, c.service).await.map_err(|e| jobs::Trouble::Never(e.to_string()))?;
    if let Err(e) = crate::bridge::poll(st, &service).await {
        pair_step(st, service.id, "login", Some(e.to_string())).await?;
        return Err(jobs::Trouble::Later(e.to_string(), Some(std::time::Duration::from_secs(5))));
    }
    pair_step(st, service.id, "shelf", None).await?;
    let people: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE disabled_at IS NULL").fetch_all(&st.db).await?;
    for person in people {
        let job =
            jobs::NewJob::new("person", json!({"service": service.id, "person": person})).key(format!("person:{}:{person}", service.id));
        jobs::add(&st.db, job).await?;
    }
    st.live.send(To::All, What::Home);
    Ok(())
}

// ─── Сторонний сайт: только вход ───

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewApp {
    pub title: String,
    pub public_url: String,
    pub redirect_uris: Vec<String>,
}
fn check_redirects(list: &[String]) -> AppResult<()> {
    // http — только для своего компьютера: иначе код входа уйдёт открытым текстом
    let ok = |u: &String| {
        url::Url::parse(u).is_ok_and(|p| {
            let host = p.host_str().unwrap_or_default();
            p.fragment().is_none()
                && u.len() <= 500
                && (p.scheme() == "https"
                    || (p.scheme() == "http"
                        && (host == "localhost"
                            || host == "127.0.0.1"
                            || !host.contains('.')
                            || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private()))))
        })
    };
    if !list.is_empty() && list.len() <= 10 && list.iter().all(ok) {
        Ok(())
    } else {
        Err(bad("bad_redirect", "адрес возврата — полный, начинается с https://"))
    }
}
pub async fn add_app(State(st): State<AppState>, _: Admin, Input(n): Input<NewApp>) -> AppResult<(StatusCode, Json<Value>)> {
    let title = crate::accounts::clean_name(&n.title)?;
    let url = origin(&n.public_url).ok_or_else(|| bad("bad_address", "адрес сайта — вида https://blog.example.com"))?;
    check_redirects(&n.redirect_uris)?;
    let mut tx = st.db.begin().await?;
    let (id, _) =
        insert(&mut tx, &NewService { kind: Kind::OidcOnly, mode: "external_oidc", title: &title, public_url: &url, health: "ok" }).await?;
    let keys = issue_keys(&st, &mut tx, id, Kind::OidcOnly, &title, &url, &n.redirect_uris).await?;
    tx.commit().await?;
    st.live.send(To::Admins, What::Services);
    Ok((
        StatusCode::CREATED,
        Json(json!({"id": id, "issuer": st.config.public_url, "clientId": keys.client_id, "clientSecret": keys.client_secret})),
    ))
}
/// Новый секрет стороннего сайта: прежний перестаёт работать сразу.
pub async fn new_secret(State(st): State<AppState>, _: Admin, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let secret = format!("{}{}", prefix::CLIENT, random_token()?);
    let client: String = sqlx::query_scalar(
        "UPDATE oauth_clients c SET secret_hash = $2 FROM services s WHERE s.id = c.service_id AND s.id = $1 AND s.kind = 'oidc_only' RETURNING c.client_id",
    )
    .bind(id)
    .bind(&sha256(&secret)[..])
    .fetch_one(&st.db)
    .await?;
    Ok(Json(json!({"issuer": st.config.public_url, "clientId": client, "clientSecret": secret})))
}

// ─── Список и правки ───

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServiceInfo {
    pub id: Uuid,
    pub slug: String,
    pub kind: String,
    pub mode: String,
    pub title: String,
    pub accent: String,
    pub url: String,
    /// Сервис прислал другой адрес и ждёт подтверждения
    pub pending_url: Option<String>,
    pub internal_url: Option<String>,
    pub version: Option<String>,
    /// Заполнено, только если вышла версия новее
    pub latest_version: Option<String>,
    pub release_note: Option<String>,
    pub status: String,
    pub auto_update: bool,
    pub task: Option<Task>,
    pub health: Vec<wire::Health>,
    pub load: Option<wire::Load>,
    pub last_backup_at: Option<DateTime<Utc>>,
    pub last_backup_bytes: Option<i64>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// Только у сторонних сайтов
    pub client_id: Option<String>,
    pub redirect_uris: Vec<String>,
    pub media_dir: Option<String>,
    /// Порт на сервере: он нужен тому, кто поставил свой прокси
    pub port: Option<u16>,
}
pub async fn info(st: &AppState, s: &Service) -> AppResult<ServiceInfo> {
    let client: Option<(String, Vec<String>)> = sqlx::query_as("SELECT client_id, redirect_uris FROM oauth_clients WHERE service_id = $1")
        .bind(s.id)
        .fetch_optional(&st.db)
        .await?;
    let (client_id, redirect_uris) = client.filter(|_| !s.daly()).unzip();
    let m = s.manifest.as_ref().map(|m| &m.0);
    let newer = s.latest_version.clone().filter(|l| crate::updates::newer(l, s.version.as_deref()));
    Ok(ServiceInfo {
        id: s.id,
        slug: s.slug.clone(),
        kind: s.kind.clone(),
        mode: s.mode.clone(),
        title: s.title.clone(),
        accent: s.accent_hex.clone(),
        url: s.public_url.clone(),
        pending_url: s.pending_url.clone(),
        internal_url: s.internal_url.clone(),
        version: s.version.clone(),
        release_note: s.release_note.clone().filter(|_| newer.is_some()),
        latest_version: newer,
        status: s.health_status.clone(),
        auto_update: s.auto_update,
        task: s.task.as_ref().map(|t| t.0.clone()),
        health: m.map(|m| m.health.clone()).unwrap_or_default(),
        load: m.and_then(|m| m.load),
        last_backup_at: s.last_backup_at,
        last_backup_bytes: s.last_backup_bytes,
        last_seen_at: s.last_seen_at,
        created_at: s.created_at,
        client_id,
        redirect_uris: redirect_uris.unwrap_or_default(),
        media_dir: s.docker_spec.as_ref().map(|d| d.0.media_dir.clone()),
        port: s.docker_spec.as_ref().map(|d| d.0.port),
    })
}
pub async fn list(State(st): State<AppState>, _: Admin) -> AppResult<Json<Value>> {
    let mut items = Vec::new();
    for s in Service::all(&st.db).await? {
        items.push(info(&st, &s).await?);
    }
    let slot = crate::accounts::setting(&st.db, "slot:photos").await?;
    Ok(Json(json!({"items": items, "docker": st.docker.enabled(), "photosSlot": slot})))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    pub title: Option<String>,
    pub auto_update: Option<bool>,
    /// Адрес, по которому к сервису ходит сам Хаб, если публичный изнутри дома не открывается. `null` — как у людей
    #[serde(default, deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub internal_url: Option<Option<String>>,
    pub redirect_uris: Option<Vec<String>>,
}
pub async fn edit(State(st): State<AppState>, _: Admin, Path(id): Path<Uuid>, Input(e): Input<Edit>) -> AppResult<Json<ServiceInfo>> {
    let s = Service::find(&st.db, id).await?;
    let title = e.title.as_deref().map(crate::accounts::clean_name).transpose()?;
    let internal = match &e.internal_url {
        Some(Some(u)) if s.mode == "paired" => {
            Some(Some(origin(u).ok_or_else(|| bad("bad_address", "адрес — вида http://192.168.1.20:8500"))?))
        }
        Some(None) if s.mode == "paired" => Some(None),
        Some(_) => return Err(bad("not_paired", "этот адрес меняется только у подключённых по коду")),
        None => None,
    };
    if let Some(list) = &e.redirect_uris {
        if s.daly() {
            return Err(bad("own_redirects", "адреса возврата сервисов Daly Хаб ведёт сам"));
        }
        check_redirects(list)?;
        sqlx::query("UPDATE oauth_clients SET redirect_uris = $2 WHERE service_id = $1").bind(id).bind(list).execute(&st.db).await?;
    }
    sqlx::query(
        "UPDATE services SET title = COALESCE($2, title), auto_update = COALESCE($3, auto_update) AND mode = 'managed',
             internal_url = CASE WHEN $4 THEN $5 ELSE internal_url END WHERE id = $1",
    )
    .bind(id)
    .bind(title)
    .bind(e.auto_update)
    .bind(internal.is_some())
    .bind(internal.flatten())
    .execute(&st.db)
    .await?;
    st.bridge.forget(id);
    st.live.send(To::All, What::Services);
    Ok(Json(info(&st, &Service::find(&st.db, id).await?).await?))
}

// ─── Смена адреса ───

/// Сервис сообщил адрес, которого Хаб не ждал. Сам Хаб его не примет: иначе украденный токен моста увёл бы вход к себе.
pub async fn address_seen(st: &AppState, s: &Service, url: &str) -> AppResult<()> {
    let Some(new) = origin(url) else { return Ok(()) };
    let pending = (new != s.public_url).then_some(new);
    if pending == s.pending_url {
        return Ok(());
    }
    sqlx::query("UPDATE services SET pending_url = $2 WHERE id = $1").bind(s.id).bind(&pending).execute(&st.db).await?;
    st.live.send(To::Admins, What::Services);
    if let Some(new) = &pending {
        notify::admins(st, "service.address", s, &[("old", &s.public_url), ("new", new)], format!("address:{}:{new}", s.id)).await?;
    }
    Ok(())
}
#[derive(Deserialize, ToSchema)]
pub struct Decision {
    approve: bool,
}
pub async fn decide_address(
    State(st): State<AppState>,
    _: Admin,
    Path(id): Path<Uuid>,
    Input(d): Input<Decision>,
) -> AppResult<Json<ServiceInfo>> {
    let mut tx = st.db.begin().await?;
    let (old, new): (String, Option<String>) =
        sqlx::query_as("SELECT public_url, pending_url FROM services WHERE id = $1 FOR UPDATE").bind(id).fetch_one(&mut *tx).await?;
    let new = new.ok_or_else(|| bad("no_new_address", "сервис не присылал другого адреса"))?;
    if d.approve {
        sqlx::query("UPDATE services SET public_url = $2, pending_url = NULL WHERE id = $1").bind(id).bind(&new).execute(&mut *tx).await?;
        let uris: Vec<String> = sqlx::query_scalar("SELECT unnest(redirect_uris) FROM oauth_clients WHERE service_id = $1")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        let moved: Vec<String> =
            uris.iter().map(|u| u.strip_prefix(&old).map_or_else(|| u.clone(), |rest| format!("{new}{rest}"))).collect();
        sqlx::query("UPDATE oauth_clients SET redirect_uris = $2, homepage = $3 WHERE service_id = $1")
            .bind(id)
            .bind(moved)
            .bind(&new)
            .execute(&mut *tx)
            .await?;
        // У поставленного Хабом адрес лежит ещё и в его описании: по нему собираются контейнеры
        sqlx::query("UPDATE services SET docker_spec = jsonb_set(docker_spec, '{publicUrl}', to_jsonb($2::text)) WHERE id = $1 AND docker_spec IS NOT NULL")
            .bind(id)
            .bind(&new)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query("UPDATE services SET pending_url = NULL WHERE id = $1").bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    st.bridge.forget(id);
    st.live.send(To::All, What::Services);
    Ok(Json(info(&st, &Service::find(&st.db, id).await?).await?))
}

/// Отключает сервис от Хаба. Сам сервис и его данные остаются на месте.
pub async fn remove(State(st): State<AppState>, _: Admin, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    // Отдельной задачей: закрытая вкладка обрывает запрос, а контейнеры без записи о сервисе и наоборот никому не нужны
    tokio::spawn(async move {
        let s = Service::find(&st.db, id).await?;
        if s.mode == "managed" {
            crate::managed::take_down(&st, &s).await?;
        }
        sqlx::query("DELETE FROM services WHERE id = $1").bind(id).execute(&st.db).await?;
        st.bridge.forget(id);
        st.live.send(To::All, What::Services);
        st.live.send(To::All, What::Home);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
    .map_err(anyhow::Error::from)?
}
