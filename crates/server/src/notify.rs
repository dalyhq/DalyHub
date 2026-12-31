//! Уведомления: всё попадает в колокольчик, а на устройства — то, чего человек не выключил.

use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, Utc};
use dalyhub_protocol::bridge::Notify;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::User,
    auth::Me,
    error::{AppResult, Input, Path, Query, bad},
    images,
    live::What,
    push,
    say::say,
    services::Service,
    state::AppState,
};

/// Темы самого Хаба. Темы сервисов приходят с их уведомлениями.
pub const OWN_TOPICS: [&str; 2] = ["friends", "services"];

#[derive(Default)]
pub struct New {
    pub topic: String,
    pub title: String,
    pub text: String,
    pub service: Option<Uuid>,
    pub image_url: Option<String>,
    pub app_url: Option<String>,
    /// Свои страницы — путём от корня, страницы сервисов — полным адресом
    pub web_url: Option<String>,
    pub key: Option<String>,
    pub urgent: bool,
}

pub async fn send(st: &AppState, to: Uuid, n: &New) -> AppResult<()> {
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO notifications (user_id, service_id, topic, title, body, image_url, app_url, web_url, dedupe_key, urgent)
         SELECT u.id, $2, $3, $4, $5, $6, $7, $8, $9, $10 FROM users u WHERE u.id = $1 AND u.disabled_at IS NULL
         ON CONFLICT (user_id, dedupe_key) DO NOTHING RETURNING id",
    )
    .bind(to)
    .bind(n.service)
    .bind(&n.topic)
    .bind(&n.title)
    .bind(&n.text)
    .bind(&n.image_url)
    .bind(&n.app_url)
    .bind(&n.web_url)
    .bind(&n.key)
    .bind(n.urgent)
    .fetch_optional(&st.db)
    .await?;
    if let Some(id) = id {
        st.live.one(to, What::Notifications);
        push::spread(st, to, id).await?;
    }
    Ok(())
}

/// О чём пишет сам Хаб.
#[derive(Clone, Copy, Debug)]
pub enum Own {
    FriendRequest,
    FriendAccepted,
}
pub async fn own(st: &AppState, to: Uuid, what: Own, by: Option<Uuid>) -> AppResult<()> {
    let Some(user) = User::active(&st.db, to).await? else { return Ok(()) };
    let actor = match by {
        Some(id) => User::active(&st.db, id).await?,
        None => None,
    };
    let Some(actor) = actor else { return Ok(()) };
    let key = match what {
        Own::FriendRequest => "friend.request",
        Own::FriendAccepted => "friend.accepted",
    };
    let set = [("name", actor.display_name.as_str())];
    let new = New {
        topic: "friends".into(),
        title: say(&user.lang, &format!("{key}.title"), &set),
        text: say(&user.lang, &format!("{key}.text"), &set),
        image_url: crate::accounts::avatar(actor.avatar_key.as_deref()),
        web_url: Some("/friends".into()),
        // Позвал, передумал и позвал снова — второе уведомление в тот же день не нужно
        key: Some(format!("{key}:{}:{}", actor.id, Utc::now().date_naive())),
        ..New::default()
    };
    send(st, to, &new).await
}
/// Всем администраторам, каждому на его языке.
pub async fn admins(st: &AppState, what: &str, service: &Service, set: &[(&str, &str)], key: String) -> AppResult<()> {
    let people: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, lang FROM users WHERE role = 'admin' AND disabled_at IS NULL").fetch_all(&st.db).await?;
    let set: Vec<(&str, &str)> = [("service", service.title.as_str())].into_iter().chain(set.iter().copied()).collect();
    for (id, lang) in people {
        let new = New {
            topic: "services".into(),
            title: say(&lang, &format!("{what}.title"), &set),
            text: say(&lang, &format!("{what}.text"), &set),
            service: Some(service.id),
            web_url: Some("/manage/services".into()),
            key: Some(key.clone()),
            ..New::default()
        };
        send(st, id, &new).await?;
    }
    Ok(())
}

/// Уведомление от сервиса: только тем, у кого есть к нему доступ.
pub async fn from_service(st: &AppState, service: &Service, n: Notify) -> AppResult<usize> {
    let short = |s: &str, max: usize| s.trim().chars().take(max).collect::<String>();
    let title = short(&n.title, 200);
    if title.is_empty() || n.to.len() > 500 || n.topic.len() > 40 {
        return Err(bad("bad_notice", "у уведомления должен быть заголовок и не больше 500 получателей"));
    }
    let link = |url: Option<String>| url.filter(|u| service.owns(u));
    let app = n.app_url.filter(|u| service.app_link(u));
    let people: Vec<Uuid> = sqlx::query_scalar(
        "SELECT u.id FROM users u LEFT JOIN service_grants g ON g.user_id = u.id AND g.service_id = $1
         WHERE u.id = ANY($2) AND u.disabled_at IS NULL AND (u.role = 'admin' OR g.user_id IS NOT NULL)",
    )
    .bind(service.id)
    .bind(&n.to)
    .fetch_all(&st.db)
    .await?;
    let new = New {
        topic: n.topic,
        title,
        text: short(&n.text, 1000),
        service: Some(service.id),
        image_url: n.image_url.as_deref().and_then(|u| images::link(st, service, u)),
        app_url: app,
        web_url: link(n.web_url),
        key: n.key.map(|k| format!("{}:{}", service.id, short(&k, 200))),
        urgent: n.urgent,
    };
    for id in &people {
        send(st, *id, &new).await?;
    }
    Ok(people.len())
}

// ─── Колокольчик ───

#[derive(Serialize, FromRow, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: Uuid,
    pub topic: String,
    pub title: String,
    pub text: String,
    /// Вид сервиса: `dalycinema`… У уведомлений самого Хаба его нет
    pub service: Option<String>,
    pub service_id: Option<Uuid>,
    pub image_url: Option<String>,
    pub app_url: Option<String>,
    pub web_url: Option<String>,
    pub read: bool,
    pub created_at: DateTime<Utc>,
}
#[derive(Deserialize)]
pub struct Page {
    cursor: Option<Uuid>,
}
const PAGE: i64 = 30;
macro_rules! notice_sql {
    ($tail:literal) => {
        concat!(
            "SELECT n.id, n.topic, n.title, n.body AS text, s.kind AS service, n.service_id, n.image_url, n.app_url, n.web_url,
                    n.read_at IS NOT NULL AS read, n.created_at
             FROM notifications n LEFT JOIN services s ON s.id = n.service_id WHERE n.user_id = $1 AND ",
            $tail
        )
    };
}
/// Страница `/open/<id>`, куда ведёт уведомление с телефона.
pub async fn one(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<Json<Notice>> {
    Ok(Json(sqlx::query_as(notice_sql!("n.id = $2")).bind(me.user.id).bind(id).fetch_one(&st.db).await?))
}
pub async fn list(State(st): State<AppState>, me: Me, Query(p): Query<Page>) -> AppResult<Json<Value>> {
    let mut items: Vec<Notice> = sqlx::query_as(notice_sql!("($2::uuid IS NULL OR n.id < $2) ORDER BY n.id DESC LIMIT $3"))
        .bind(me.user.id)
        .bind(p.cursor)
        .bind(PAGE + 1)
        .fetch_all(&st.db)
        .await?;
    let more = items.len() as i64 > PAGE;
    items.truncate(PAGE as usize);
    let next = items.last().filter(|_| more).map(|n| n.id);
    let unread = unread(&st, me.user.id).await?;
    Ok(Json(json!({"items": items, "nextCursor": next, "unread": unread})))
}
pub async fn unread(st: &AppState, user: Uuid) -> AppResult<i64> {
    Ok(sqlx::query_scalar("SELECT count(*) FROM notifications WHERE user_id = $1 AND read_at IS NULL").bind(user).fetch_one(&st.db).await?)
}
/// Темы, о которых человеку вообще приходят уведомления: для переключателей в профиле.
pub async fn topics(State(st): State<AppState>, me: Me) -> AppResult<Json<Value>> {
    let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT DISTINCT n.topic, s.kind, s.title FROM notifications n JOIN services s ON s.id = n.service_id
         WHERE n.user_id = $1 AND n.topic <> 'services' ORDER BY 2, 1",
    )
    .bind(me.user.id)
    .fetch_all(&st.db)
    .await?;
    let own =
        OWN_TOPICS.iter().filter(|t| **t != "services" || me.user.admin()).map(|t| json!({"topic": t, "service": null, "title": null}));
    let theirs = rows.into_iter().map(|(topic, kind, title)| json!({"topic": topic, "service": kind, "title": title}));
    Ok(Json(json!({"items": own.chain(theirs).collect::<Vec<_>>()})))
}
#[derive(Deserialize, ToSchema)]
pub struct Read {
    /// Нет — все сразу
    pub ids: Option<Vec<Uuid>>,
}
pub async fn read(State(st): State<AppState>, me: Me, Input(r): Input<Read>) -> AppResult<StatusCode> {
    sqlx::query("UPDATE notifications SET read_at = now() WHERE user_id = $1 AND read_at IS NULL AND ($2::uuid[] IS NULL OR id = ANY($2))")
        .bind(me.user.id)
        .bind(r.ids)
        .execute(&st.db)
        .await?;
    st.live.one(me.user.id, What::Notifications);
    Ok(StatusCode::NO_CONTENT)
}
