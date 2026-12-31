//! Друзья: один список на Хаб и все сервисы дома.
//!
//! Логика одна, входов два: `/oauth/friends/…` для сервисов (Basic `client_id:secret` и scope `friends`) и `/api/friends…`
//! для сайта. По договору `/oauth/friends` работают DalyCinema и DalyWave: формат меняется только вместе с ними.
//! Людей Хаб не перечисляет и не ищет: в друзья зовут ссылкой.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use dalyhub_protocol::oidc::{self as wire, FRIENDS, Shown};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::avatar,
    auth::Me,
    crypto::{b64, random_bytes},
    error::{AppError, AppResult, Path, bad},
    live::What,
    notify, oidc,
    ratelimit::MINUTE,
    state::{AppState, ClientIp},
};

/// Кем человек приходится смотрящему.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Relation {
    Me,
    Friend,
    Incoming,
    Outgoing,
    None,
}

#[derive(FromRow)]
struct Row {
    relation: String,
    id: Uuid,
    handle: String,
    name: String,
    avatar_key: Option<String>,
    since: DateTime<Utc>,
    private: bool,
    last_seen_at: Option<DateTime<Utc>>,
}
/// Выключенные аккаунты не показываются. Отклонённый запрос у звавшего так и выглядит отправленным.
async fn rows(st: &AppState, me: Uuid) -> AppResult<Vec<Row>> {
    Ok(sqlx::query_as(
        "SELECT t.relation, u.id, u.handle, u.display_name AS name, u.avatar_key, t.since,
                COALESCE(u.private_session_until > now(), false) AS private, u.last_seen_at
         FROM (
             SELECT CASE WHEN user_low = $1 THEN user_high ELSE user_low END AS other, updated_at AS since,
                    CASE WHEN status = 'friends' THEN 'friend'
                         WHEN status = CASE WHEN user_low = $1 THEN 'pending_high_to_low' ELSE 'pending_low_to_high' END THEN 'incoming'
                         WHEN status = CASE WHEN user_low = $1 THEN 'declined_by_low' ELSE 'declined_by_high' END THEN 'none'
                         ELSE 'outgoing' END AS relation
             FROM friendships WHERE user_low = $1 OR user_high = $1
         ) t JOIN users u ON u.id = t.other
         WHERE u.disabled_at IS NULL AND t.relation <> 'none'
         ORDER BY CASE WHEN t.relation = 'friend' THEN lower(u.display_name) END, t.since DESC, u.id",
    )
    .bind(me)
    .fetch_all(&st.db)
    .await?)
}
/// Кто друзья этого человека: комнаты и активность показываются только им.
pub async fn ids(st: &AppState, me: Uuid) -> AppResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT CASE WHEN user_low = $1 THEN user_high ELSE user_low END FROM friendships
         WHERE (user_low = $1 OR user_high = $1) AND status = 'friends'",
    )
    .bind(me)
    .fetch_all(&st.db)
    .await?)
}

/// Запирает обоих до конца транзакции, всегда в одном порядке: два встречных запроса сразу дают дружбу, а не два
/// висящих запроса. Возвращает, действуют ли оба аккаунта.
pub async fn lock_pair(conn: &mut PgConnection, a: Uuid, b: Uuid) -> AppResult<bool> {
    let active: Vec<bool> = sqlx::query_scalar("SELECT disabled_at IS NULL FROM users WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE")
        .bind(vec![a, b])
        .fetch_all(conn)
        .await?;
    Ok(active.len() == 2 && active.iter().all(|a| *a))
}
async fn set(conn: &mut PgConnection, a: Uuid, b: Uuid, status: &str) -> AppResult<()> {
    let (low, high) = (a.min(b), a.max(b));
    sqlx::query(
        "INSERT INTO friendships (user_low, user_high, status) VALUES ($1, $2, $3)
         ON CONFLICT (user_low, user_high) DO UPDATE SET status = $3, updated_at = now() WHERE friendships.status <> $3",
    )
    .bind(low)
    .bind(high)
    .bind(status)
    .execute(conn)
    .await?;
    Ok(())
}
/// Дружба. Пара уже заперта [`lock_pair`].
pub async fn befriend(conn: &mut PgConnection, a: Uuid, b: Uuid) -> AppResult<()> {
    set(conn, a, b, "friends").await
}
async fn status(conn: &mut PgConnection, me: Uuid, other: Uuid) -> AppResult<Tie> {
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM friendships WHERE user_low = $1 AND user_high = $2")
        .bind(me.min(other))
        .bind(me.max(other))
        .fetch_optional(conn)
        .await?;
    let low = me < other;
    Ok(match status.as_deref() {
        None => Tie::None,
        Some("friends") => Tie::Friends,
        Some("pending_low_to_high") => {
            if low {
                Tie::Asked
            } else {
                Tie::AskedMe
            }
        }
        Some("pending_high_to_low") => {
            if low {
                Tie::AskedMe
            } else {
                Tie::Asked
            }
        }
        Some("declined_by_low") => {
            if low {
                Tie::Declined
            } else {
                Tie::Asked
            }
        }
        Some(_) => {
            if low {
                Tie::Asked
            } else {
                Tie::Declined
            }
        }
    })
}
/// Что связывает двоих глазами `me`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tie {
    None,
    Friends,
    /// Я звал. Отказ неотличим от ожидания
    Asked,
    AskedMe,
    /// Меня звали, я отказал
    Declined,
}
impl Tie {
    fn relation(self) -> Relation {
        match self {
            Self::Friends => Relation::Friend,
            Self::Asked => Relation::Outgoing,
            Self::AskedMe => Relation::Incoming,
            Self::None | Self::Declined => Relation::None,
        }
    }
}

/// Запрос в друзья. Если тот человек уже звал, пусть даже получил отказ, — это согласие: сразу друзья.
/// `answer_only` — только ответить на его запрос.
async fn add(st: &AppState, me: Uuid, other: Uuid, answer_only: bool) -> AppResult<Relation> {
    if me == other {
        return Err(bad("yourself", "с собой дружить нельзя"));
    }
    let mut tx = st.db.begin().await?;
    if !lock_pair(&mut tx, me, other).await? {
        return Err(AppError::NotFound);
    }
    let (relation, news) = match status(&mut tx, me, other).await? {
        Tie::Friends => (Relation::Friend, None),
        Tie::AskedMe | Tie::Declined => {
            befriend(&mut tx, me, other).await?;
            (Relation::Friend, Some(notify::Own::FriendAccepted))
        }
        Tie::None | Tie::Asked if answer_only => return Err(AppError::NotFound),
        // Отклонённый запрос повтором не оживает: человек уже ответил
        Tie::Asked => (Relation::Outgoing, None),
        Tie::None => {
            set(&mut tx, me, other, if me < other { "pending_low_to_high" } else { "pending_high_to_low" }).await?;
            (Relation::Outgoing, Some(notify::Own::FriendRequest))
        }
    };
    tx.commit().await?;
    if let Some(news) = news {
        told(st, me, other);
        notify::own(st, other, news, Some(me)).await?;
    }
    Ok(relation)
}
/// Друзья перестают ими быть, входящий запрос отклоняется, свой отменяется.
async fn remove(st: &AppState, me: Uuid, other: Uuid) -> AppResult<()> {
    let mut tx = st.db.begin().await?;
    lock_pair(&mut tx, me, other).await?;
    match status(&mut tx, me, other).await? {
        Tie::AskedMe => set(&mut tx, me, other, if me < other { "declined_by_low" } else { "declined_by_high" }).await?,
        Tie::Friends | Tie::Asked => {
            sqlx::query("DELETE FROM friendships WHERE user_low = $1 AND user_high = $2")
                .bind(me.min(other))
                .bind(me.max(other))
                .execute(&mut *tx)
                .await?;
        }
        Tie::None | Tie::Declined => return Ok(()),
    }
    tx.commit().await?;
    told(st, me, other);
    Ok(())
}
fn told(st: &AppState, a: Uuid, b: Uuid) {
    st.live.one(a, What::Friends);
    st.live.one(b, What::Friends);
}

#[derive(Serialize, ToSchema)]
pub struct Link {
    pub url: String,
    pub code: String,
}
/// Постоянная ссылка человека: 96 случайных бит. `reset` заменяет её новой.
async fn link(st: &AppState, me: Uuid, reset: bool) -> AppResult<Link> {
    let code: String = sqlx::query_scalar(
        "INSERT INTO friend_links (user_id, code) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE SET code = CASE WHEN $3 THEN EXCLUDED.code ELSE friend_links.code END RETURNING code",
    )
    .bind(me)
    .bind(b64(random_bytes::<12>()?))
    .bind(reset)
    .fetch_one(&st.db)
    .await?;
    Ok(Link { url: st.config.url(&format!("/friends/{code}")), code })
}

// ─── Сайт ───

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub id: Uuid,
    pub handle: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub since: DateTime<Utc>,
    /// Чем занят. Не в сети и «не показывает» выглядят одинаково
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<Doing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen_at: Option<DateTime<Utc>>,
}
/// Чем человек занят прямо сейчас.
#[derive(Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Doing {
    pub service_id: Uuid,
    /// cinema, wave, photos
    pub service: String,
    pub label: String,
    /// Комната, в которую можно войти: приложение и сайт
    pub app_url: Option<String>,
    pub room_url: Option<String>,
}
#[derive(Serialize, Default, ToSchema)]
pub struct Friends {
    pub friends: Vec<Friend>,
    pub incoming: Vec<Friend>,
    pub outgoing: Vec<Friend>,
}
pub async fn mine(st: &AppState, me: Uuid) -> AppResult<Friends> {
    let mut out = Friends::default();
    for r in rows(st, me).await? {
        let friend = r.relation == "friend";
        let presence = if friend && !r.private { st.bridge.doing(r.id) } else { None };
        let person = Friend {
            id: r.id,
            handle: r.handle,
            name: r.name,
            avatar_url: avatar(r.avatar_key.as_deref()),
            since: r.since,
            last_seen_at: r.last_seen_at.filter(|_| friend && presence.is_none()),
            presence,
        };
        match r.relation.as_str() {
            "friend" => out.friends.push(person),
            "incoming" => out.incoming.push(person),
            _ => out.outgoing.push(person),
        }
    }
    Ok(out)
}
pub async fn list(State(st): State<AppState>, me: Me) -> AppResult<Json<Friends>> {
    Ok(Json(mine(&st, me.user.id).await?))
}
/// Послать запрос с сайта нельзя: людей зовут ссылкой, а здесь только отвечают.
pub async fn accept(State(st): State<AppState>, me: Me, Path(other): Path<Uuid>) -> AppResult<Json<Value>> {
    st.limiter.check("friends", me.user.id, 120, MINUTE)?;
    Ok(Json(json!({"relation": add(&st, me.user.id, other, true).await?})))
}
pub async fn unfriend(State(st): State<AppState>, me: Me, Path(other): Path<Uuid>) -> AppResult<StatusCode> {
    st.limiter.check("friends", me.user.id, 120, MINUTE)?;
    remove(&st, me.user.id, other).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn my_link(State(st): State<AppState>, me: Me) -> AppResult<Json<Link>> {
    Ok(Json(link(&st, me.user.id, false).await?))
}
pub async fn new_link(State(st): State<AppState>, me: Me) -> AppResult<Json<Link>> {
    st.limiter.check("friends", me.user.id, 120, MINUTE)?;
    Ok(Json(link(&st, me.user.id, true).await?))
}

#[derive(FromRow)]
struct Inviter {
    id: Uuid,
    display_name: String,
    avatar_key: Option<String>,
}
impl Inviter {
    /// Заменённая ссылка и ссылка выключенного аккаунта не отличаются от выдуманной.
    async fn find(st: &AppState, code: &str) -> AppResult<Self> {
        let found: Option<Self> = sqlx::query_as(
            "SELECT u.id, u.display_name, u.avatar_key FROM friend_links l JOIN users u ON u.id = l.user_id
             WHERE l.code = $1 AND u.disabled_at IS NULL",
        )
        .bind(code)
        .fetch_optional(&st.db)
        .await?;
        found.ok_or(AppError::NotFound)
    }
    fn card(&self, relation: Option<Relation>) -> Json<Value> {
        Json(json!({"name": self.display_name, "avatarUrl": avatar(self.avatar_key.as_deref()), "relation": relation}))
    }
}
/// Кто зовёт в друзья. Открыто без входа: ссылку человек дал сам.
pub async fn link_preview(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    me: Option<Me>,
    Path(code): Path<String>,
) -> AppResult<Json<Value>> {
    st.limiter.check("friend-link", ip, 60, MINUTE)?;
    let person = Inviter::find(&st, &code).await?;
    let relation = match me {
        Some(me) if me.user.id == person.id => Some(Relation::Me),
        Some(me) => Some(status(&mut *st.db.acquire().await?, me.user.id, person.id).await?.relation()),
        None => None,
    };
    Ok(person.card(relation))
}
/// Ссылку дал сам человек, поэтому сразу друзья.
pub async fn link_use(State(st): State<AppState>, me: Me, Path(code): Path<String>) -> AppResult<Json<Value>> {
    st.limiter.check("friends", me.user.id, 120, MINUTE)?;
    let person = Inviter::find(&st, &code).await?;
    if person.id == me.user.id {
        return Ok(person.card(Some(Relation::Me)));
    }
    let mut tx = st.db.begin().await?;
    if !lock_pair(&mut tx, me.user.id, person.id).await? {
        return Err(AppError::NotFound);
    }
    let new = status(&mut tx, me.user.id, person.id).await? != Tie::Friends;
    befriend(&mut tx, me.user.id, person.id).await?;
    tx.commit().await?;
    if new {
        told(&st, me.user.id, person.id);
        notify::own(&st, person.id, notify::Own::FriendAccepted, Some(me.user.id)).await?;
    }
    Ok(person.card(Some(Relation::Friend)))
}

// ─── Сервисы ───

/// Ошибки — как у остальных `/oauth/*`: `{error, error_description}`.
fn respond(result: AppResult<Response>) -> Response {
    let (status, code, text) = match result {
        Ok(res) => return ([(header::CACHE_CONTROL, "no-store")], res).into_response(),
        Err(AppError::Unauthorized) => (StatusCode::UNAUTHORIZED, "invalid_client", "client authentication failed".to_string()),
        Err(AppError::Forbidden(..)) => {
            (StatusCode::FORBIDDEN, "insufficient_scope", "the user has not granted the friends scope to this application".into())
        }
        Err(AppError::NotFound) => (StatusCode::NOT_FOUND, "not_found", "no such account".into()),
        Err(AppError::Bad { message, .. }) => (StatusCode::BAD_REQUEST, "invalid_request", message),
        Err(AppError::TooMany) => (StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many requests".into()),
        Err(e) => {
            tracing::error!(error = %e, "friends endpoint failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "server_error", "internal server error".into())
        }
    };
    oidc::oauth_error(status, code, &text)
}
fn sub(text: &str) -> AppResult<Uuid> {
    text.parse().map_err(|_| AppError::NotFound)
}
/// Верный секрет, действующий человек с доступом к сервису и согласие со scope `friends`.
async fn access(st: &AppState, headers: &HeaderMap, who: &str) -> AppResult<Uuid> {
    let client = oidc::client(st, headers, None).await?.map_err(|_| AppError::Unauthorized)?;
    st.limiter.check("friends-app", client.id, 1200, MINUTE)?;
    let me = sub(who)?;
    let granted: Option<bool> = sqlx::query_scalar(
        "SELECT COALESCE($3 = ANY(c.scopes), false) FROM users u LEFT JOIN oauth_consents c ON c.user_id = u.id AND c.client_id = $2
         WHERE u.id = $1 AND u.disabled_at IS NULL",
    )
    .bind(me)
    .bind(client.id)
    .bind(FRIENDS)
    .fetch_optional(&st.db)
    .await?;
    if !granted.ok_or(AppError::NotFound)? || oidc::service_role(st, me, client.service_id).await?.is_none() {
        return Err(AppError::Forbidden("insufficient_scope", "нет доступа"));
    }
    st.limiter.check("friends-person", me, 120, MINUTE)?;
    Ok(me)
}

pub async fn app_list(State(st): State<AppState>, headers: HeaderMap, Path(who): Path<String>) -> Response {
    let result = async {
        let me = access(&st, &headers, &who).await?;
        let mut out = wire::Friends::default();
        for r in rows(&st, me).await? {
            let friend = r.relation == "friend";
            // Занятость видна только у друзей. У запросов поля нет вовсе
            let presence = if friend {
                let doing = if r.private { None } else { st.bridge.doing(r.id) };
                Shown::Seen(doing.map(|d| wire::Presence { service: d.service, label: d.label, room_url: d.room_url }))
            } else {
                Shown::Hidden
            };
            let picture = avatar(r.avatar_key.as_deref()).map(|a| st.config.url(&a));
            let person = wire::Person { sub: r.id, name: r.name, picture, since: r.since, presence };
            match r.relation.as_str() {
                "friend" => out.friends.push(person),
                "incoming" => out.incoming.push(person),
                _ => out.outgoing.push(person),
            }
        }
        Ok(Json(out).into_response())
    };
    respond(result.await)
}
pub async fn app_add(State(st): State<AppState>, headers: HeaderMap, Path((who, other)): Path<(String, String)>) -> Response {
    let result = async {
        let me = access(&st, &headers, &who).await?;
        let relation = add(&st, me, sub(&other)?, false).await?;
        Ok(Json(json!({"relation": relation})).into_response())
    };
    respond(result.await)
}
pub async fn app_remove(State(st): State<AppState>, headers: HeaderMap, Path((who, other)): Path<(String, String)>) -> Response {
    let result = async {
        let me = access(&st, &headers, &who).await?;
        remove(&st, me, sub(&other)?).await?;
        Ok(StatusCode::NO_CONTENT.into_response())
    };
    respond(result.await)
}
pub async fn app_link(State(st): State<AppState>, headers: HeaderMap, Path(who): Path<String>) -> Response {
    respond(async { Ok(Json(link(&st, access(&st, &headers, &who).await?, false).await?).into_response()) }.await)
}
pub async fn app_new_link(State(st): State<AppState>, headers: HeaderMap, Path(who): Path<String>) -> Response {
    respond(async { Ok(Json(link(&st, access(&st, &headers, &who).await?, true).await?).into_response()) }.await)
}
