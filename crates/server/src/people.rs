//! Люди дома глазами администратора: роли, возраст и матрица доступа.

use std::collections::HashMap;

use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::{self, avatar, clean_name, home_name, set_setting, some},
    auth::Admin,
    error::{AppError, AppResult, Input, Path, bad},
    jobs,
    live::{To, What},
    oidc,
    state::AppState,
};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonInfo {
    pub id: Uuid,
    pub name: String,
    pub handle: String,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub role: String,
    pub max_age_rating: Option<i16>,
    pub disabled: bool,
    /// Сервис → `member` или `admin`. Администратору Хаба открыто всё, его записей здесь нет
    pub grants: HashMap<Uuid, String>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}
#[derive(FromRow)]
struct Row {
    id: Uuid,
    display_name: String,
    handle: String,
    email: Option<String>,
    avatar_key: Option<String>,
    role: String,
    max_age_rating: Option<i16>,
    disabled: bool,
    last_seen_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}
pub async fn list(State(st): State<AppState>, _: Admin) -> AppResult<Json<Value>> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, display_name, handle, email, avatar_key, role, max_age_rating, disabled_at IS NOT NULL AS disabled, last_seen_at, created_at
         FROM users ORDER BY disabled_at IS NOT NULL, role <> 'admin', role = 'kid', display_name",
    )
    .fetch_all(&st.db)
    .await?;
    let mut grants: HashMap<Uuid, HashMap<Uuid, String>> = HashMap::new();
    let all: Vec<(Uuid, Uuid, String)> =
        sqlx::query_as("SELECT user_id, service_id, service_role FROM service_grants").fetch_all(&st.db).await?;
    for (user, service, role) in all {
        grants.entry(user).or_default().insert(service, role);
    }
    let person = |r: Row| PersonInfo {
        grants: grants.remove(&r.id).unwrap_or_default(),
        id: r.id,
        name: r.display_name,
        handle: r.handle,
        email: r.email,
        avatar_url: avatar(r.avatar_key.as_deref()),
        role: r.role,
        max_age_rating: r.max_age_rating,
        disabled: r.disabled,
        last_seen_at: r.last_seen_at,
        created_at: r.created_at,
    };
    Ok(Json(json!({"items": rows.into_iter().map(person).collect::<Vec<_>>()})))
}

/// Без администратора домом некому управлять: последнего ни понизить, ни выключить, ни удалить.
async fn keep_admin(tx: &mut PgConnection) -> AppResult<()> {
    let left: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE role = 'admin' AND disabled_at IS NULL)").fetch_one(tx).await?;
    if left {
        Ok(())
    } else {
        Err(AppError::Conflict("last_admin", "это последний администратор, сначала назначьте другого".into()))
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditPerson {
    pub name: Option<String>,
    /// `admin`, `member`, `kid`
    pub role: Option<String>,
    #[serde(default, deserialize_with = "some")]
    #[schema(value_type = Option<i16>)]
    pub max_age_rating: Option<Option<i16>>,
    pub disabled: Option<bool>,
}
pub async fn edit(State(st): State<AppState>, me: Admin, Path(id): Path<Uuid>, Input(e): Input<EditPerson>) -> AppResult<StatusCode> {
    let name = e.name.as_deref().map(clean_name).transpose()?;
    if e.role.as_deref().is_some_and(|r| !["admin", "member", "kid"].contains(&r)) {
        return Err(bad("bad_role", "роль — admin, member или kid"));
    }
    if e.max_age_rating.flatten().is_some_and(|a| !(0..=21).contains(&a)) {
        return Err(bad("bad_age", "возраст — от 0 до 21"));
    }
    if id == me.0.user.id && e.disabled == Some(true) {
        return Err(bad("yourself", "себя выключить нельзя"));
    }
    let mut tx = st.db.begin().await?;
    // Двое администраторов не должны одновременно разжаловать друг друга
    sqlx::query("SELECT 1 FROM users WHERE role = 'admin' FOR UPDATE").execute(&mut *tx).await?;
    let done = sqlx::query(
        "UPDATE users SET display_name = COALESCE($2, display_name), role = COALESCE($3, role),
             max_age_rating = CASE WHEN $4 THEN $5 ELSE max_age_rating END,
             disabled_at = CASE WHEN $6 IS NULL THEN disabled_at WHEN $6 THEN COALESCE(disabled_at, now()) END, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(name)
    .bind(e.role)
    .bind(e.max_age_rating.is_some())
    .bind(e.max_age_rating.flatten())
    .bind(e.disabled)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    keep_admin(&mut tx).await?;
    tx.commit().await?;
    if e.disabled == Some(true) {
        shut_out(&st, id).await?;
    }
    after(&st, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Закрывает всё, что у человека открыто.
async fn shut_out(st: &AppState, id: Uuid) -> AppResult<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(id).execute(&st.db).await?;
    oidc::revoke_access(&st.db, id, None).await?;
    st.agents.revoke_all(id);
    Ok(())
}
async fn after(st: &AppState, id: Uuid) -> AppResult<()> {
    jobs::push_person(st, id).await?;
    st.live.send(To::Admins, What::People);
    st.live.one(id, What::Me);
    st.live.one(id, What::Home);
    Ok(())
}

#[derive(Deserialize, ToSchema)]
pub struct Grant {
    /// `member`, `admin` или `null` — закрыть доступ
    pub role: Option<String>,
}
pub async fn grant(
    State(st): State<AppState>,
    _: Admin,
    Path((id, service)): Path<(Uuid, Uuid)>,
    Input(g): Input<Grant>,
) -> AppResult<StatusCode> {
    let role = g.role.filter(|r| r != "none");
    if role.as_deref().is_some_and(|r| !["member", "admin"].contains(&r)) {
        return Err(bad("bad_role", "роль в сервисе — member или admin"));
    }
    let known: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1) AND EXISTS (SELECT 1 FROM services WHERE id = $2)")
            .bind(id)
            .bind(service)
            .fetch_one(&st.db)
            .await?;
    if !known {
        return Err(AppError::NotFound);
    }
    match role {
        Some(role) => {
            sqlx::query("INSERT INTO service_grants (user_id, service_id, service_role) VALUES ($1, $2, $3) ON CONFLICT (user_id, service_id) DO UPDATE SET service_role = $3")
                .bind(id)
                .bind(service)
                .bind(role)
                .execute(&st.db)
                .await?;
        }
        None => {
            sqlx::query("DELETE FROM service_grants WHERE user_id = $1 AND service_id = $2").bind(id).bind(service).execute(&st.db).await?;
            if oidc::service_role(&st, id, service).await?.is_none() {
                oidc::revoke_access(&st.db, id, Some(service)).await?;
            }
        }
    }
    after(&st, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Ссылка, по которой человек задаст новый пароль. Почты у Хаба нет: администратор передаёт её сам.
pub async fn reset_link(State(st): State<AppState>, _: Admin, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let token = accounts::reset_token(&st, id).await?;
    Ok(Json(json!({"url": st.config.url(&format!("/reset/{token}"))})))
}
pub async fn remove(State(st): State<AppState>, me: Admin, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    if id == me.0.user.id {
        return Err(bad("yourself", "себя удалить нельзя"));
    }
    // Сервисы должны узнать об этом до того, как человека не станет
    shut_out(&st, id).await?;
    let mut tx = st.db.begin().await?;
    sqlx::query("SELECT 1 FROM users WHERE role = 'admin' FOR UPDATE").execute(&mut *tx).await?;
    let gone: Option<Option<String>> =
        sqlx::query_scalar("DELETE FROM users WHERE id = $1 RETURNING avatar_key").bind(id).fetch_optional(&mut *tx).await?;
    let key = gone.ok_or(AppError::NotFound)?;
    keep_admin(&mut tx).await?;
    tx.commit().await?;
    if let Some(key) = key {
        let _ = tokio::fs::remove_file(st.config.data_dir.join("avatars").join(format!("{key}.jpg"))).await;
    }
    after(&st, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct EditHome {
    /// «Дом на Лесной»
    pub name: String,
}
pub async fn rename_home(State(st): State<AppState>, _: Admin, Input(h): Input<EditHome>) -> AppResult<Json<Value>> {
    let name: String = clean_name(&h.name)?.chars().take(40).collect();
    set_setting(&mut *st.db.acquire().await?, "home", &json!(name)).await?;
    st.live.send(To::All, What::Me);
    Ok(Json(json!({"name": home_name(&st.db).await?})))
}
