//! Приглашения в дом: ссылка `/i/<код>` создаёт человека сразу с доступом к выбранным сервисам.

use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, TimeDelta, Utc};
use dalyhub_protocol::{Kind, pair::ALPHABET};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::avatar,
    auth::{Admin, Me},
    crypto::random_code,
    error::{AppError, AppResult, Input, Path, bad},
    friends, jobs,
    live::What,
    ratelimit::HOUR,
    state::{AppState, ClientIp},
};

#[derive(Clone, FromRow)]
pub struct Invite {
    pub id: Uuid,
    pub created_by: Uuid,
    pub assign_role: String,
    pub max_age_rating: Option<i16>,
    pub allowed_services: Vec<Uuid>,
    pub auto_befriend: bool,
}
macro_rules! alive {
    () => {
        "code = $1 AND used_count < max_uses AND (expires_at IS NULL OR expires_at > now())
         AND EXISTS (SELECT 1 FROM users u WHERE u.id = created_by AND u.disabled_at IS NULL)"
    };
}
macro_rules! invite_cols {
    () => {
        "id, created_by, assign_role, max_age_rating, allowed_services, auto_befriend"
    };
}
fn gone() -> AppError {
    bad("bad_invite", "приглашение уже использовано или устарело, попросите новое")
}
/// Человек мог набрать код руками.
fn clean(code: &str) -> String {
    code.trim().to_lowercase()
}

pub async fn peek(db: &PgPool, code: &str) -> AppResult<Invite> {
    let sql = concat!("SELECT ", invite_cols!(), " FROM invites WHERE ", alive!());
    sqlx::query_as(sql).bind(clean(code)).fetch_optional(db).await?.ok_or_else(gone)
}
/// Тратит одно использование. Откатится вместе с транзакцией, если человек так и не появился.
pub async fn take(tx: &mut PgConnection, code: &str) -> AppResult<Invite> {
    let sql = concat!("UPDATE invites SET used_count = used_count + 1 WHERE ", alive!(), " RETURNING ", invite_cols!());
    sqlx::query_as(sql).bind(clean(code)).fetch_optional(tx).await?.ok_or_else(gone)
}
/// Доступ и дружба. Роль и возраст получает только новый человек: старому приглашение ничего не отнимает.
pub async fn apply(tx: &mut PgConnection, i: &Invite, user: Uuid) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO service_grants (user_id, service_id) SELECT $1, id FROM services WHERE id = ANY($2) AND kind <> 'oidc_only'
         ON CONFLICT DO NOTHING",
    )
    .bind(user)
    .bind(&i.allowed_services)
    .execute(&mut *tx)
    .await?;
    if i.auto_befriend && i.created_by != user && friends::lock_pair(tx, i.created_by, user).await? {
        friends::befriend(tx, i.created_by, user).await?;
    }
    Ok(())
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub name: String,
    pub avatar_url: Option<String>,
    pub role: String,
    pub max_age_rating: Option<i16>,
    pub services: Vec<ServiceName>,
}
#[derive(Serialize, FromRow, ToSchema)]
pub struct ServiceName {
    pub kind: String,
    pub title: String,
}
/// Кто зовёт и куда. Открыто без входа: ссылку дал сам хозяин.
pub async fn preview(State(st): State<AppState>, ClientIp(ip): ClientIp, Path(code): Path<String>) -> AppResult<Json<Preview>> {
    st.limiter.check("invite", ip, 60, HOUR)?;
    let i = peek(&st.db, &code).await?;
    let (name, key): (String, Option<String>) =
        sqlx::query_as("SELECT display_name, avatar_key FROM users WHERE id = $1").bind(i.created_by).fetch_one(&st.db).await?;
    let services = sqlx::query_as("SELECT kind, title FROM services WHERE id = ANY($1) AND kind <> 'oidc_only' ORDER BY created_at")
        .bind(&i.allowed_services)
        .fetch_all(&st.db)
        .await?;
    Ok(Json(Preview { name, avatar_url: avatar(key.as_deref()), role: i.assign_role, max_age_rating: i.max_age_rating, services }))
}
/// По ссылке пришёл тот, у кого аккаунт уже есть.
pub async fn accept(State(st): State<AppState>, me: Me, Path(code): Path<String>) -> AppResult<StatusCode> {
    st.limiter.check("invite-accept", me.user.id, 20, HOUR)?;
    let mut tx = st.db.begin().await?;
    let i = take(&mut tx, &code).await?;
    apply(&mut tx, &i, me.user.id).await?;
    tx.commit().await?;
    for (id, what) in [(me.user.id, What::Home), (me.user.id, What::Friends), (i.created_by, What::Friends)] {
        st.live.one(id, what);
    }
    jobs::push_person(&st, me.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ─── Управление ───

#[derive(Serialize, FromRow, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct InviteInfo {
    pub id: Uuid,
    pub code: String,
    #[sqlx(skip)]
    pub url: String,
    pub assign_role: String,
    pub max_age_rating: Option<i16>,
    pub allowed_services: Vec<Uuid>,
    pub max_uses: i32,
    pub used_count: i32,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}
macro_rules! info_cols {
    () => {
        "id, code, assign_role, max_age_rating, allowed_services, max_uses, used_count, note, created_at, expires_at"
    };
}
impl InviteInfo {
    fn with_url(mut self, st: &AppState) -> Self {
        self.url = st.config.url(&format!("/i/{}", self.code));
        self
    }
}
pub async fn list(State(st): State<AppState>, _: Admin) -> AppResult<Json<serde_json::Value>> {
    let sql = concat!(
        "SELECT ",
        info_cols!(),
        " FROM invites WHERE used_count < max_uses AND (expires_at IS NULL OR expires_at > now()) ORDER BY id DESC"
    );
    let items: Vec<InviteInfo> = sqlx::query_as(sql).fetch_all(&st.db).await?;
    Ok(Json(serde_json::json!({"items": items.into_iter().map(|i| i.with_url(&st)).collect::<Vec<_>>()})))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewInvite {
    /// `member` или `kid`
    pub role: Option<String>,
    pub max_age_rating: Option<i16>,
    /// Нет поля — все сервисы дома
    pub services: Option<Vec<Uuid>>,
    pub max_uses: Option<i32>,
    pub days: Option<i64>,
    pub note: Option<String>,
}
pub async fn create(State(st): State<AppState>, me: Admin, Input(i): Input<NewInvite>) -> AppResult<(StatusCode, Json<InviteInfo>)> {
    let role = i.role.as_deref().unwrap_or("member");
    if !["member", "kid"].contains(&role) {
        return Err(bad("bad_role", "по приглашению можно позвать участника или ребёнка"));
    }
    let services = match i.services {
        Some(list) => list,
        None => {
            sqlx::query_scalar("SELECT id FROM services WHERE kind = ANY($1)")
                .bind(Kind::DALY.map(Kind::as_str).to_vec())
                .fetch_all(&st.db)
                .await?
        }
    };
    let sql = concat!(
        "INSERT INTO invites (code, created_by, assign_role, max_age_rating, allowed_services, max_uses, note, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING ",
        info_cols!()
    );
    // 49 бит и предел попыток: подобрать нельзя, а продиктовать можно
    let row: InviteInfo = sqlx::query_as(sql)
        .bind(random_code(ALPHABET, 10)?.to_lowercase())
        .bind(me.0.user.id)
        .bind(role)
        .bind(i.max_age_rating.map(|a| a.clamp(0, 21)))
        .bind(services)
        .bind(i.max_uses.unwrap_or(1).clamp(1, 100))
        .bind(i.note.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(|n| n.chars().take(80).collect::<String>()))
        .bind(Utc::now() + TimeDelta::days(i.days.unwrap_or(7).clamp(1, 365)))
        .fetch_one(&st.db)
        .await?;
    Ok((StatusCode::CREATED, Json(row.with_url(&st))))
}
pub async fn remove(State(st): State<AppState>, _: Admin, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let done = sqlx::query("DELETE FROM invites WHERE id = $1").bind(id).execute(&st.db).await?;
    if done.rows_affected() == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}
