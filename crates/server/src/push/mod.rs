//! Уведомления на устройства: браузер (Web Push), Telegram и приложения Apple (APNs).
//!
//! Всё, что попало в колокольчик, встаёт в очередь по одной задаче на устройство. Можно ли слать — прочитано ли, включена
//! ли тема, не тихие ли часы, — решается перед самой отправкой.

pub mod apple;
pub mod telegram;
pub mod web;

use std::time::Duration;

use aws_lc_rs::signature::EcdsaKeyPair;
use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use reqwest::header::{self, HeaderMap};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::User,
    auth::Me,
    config::Config,
    crypto::{Vault, new_pair, read_pair, sha256},
    error::{AppError, AppResult, Input, Path, bad},
    jobs::{self, Done, Trouble},
    ratelimit::MINUTE,
    say::say,
    state::AppState,
};

const TIMEOUT: Duration = Duration::from_secs(10);
const DAY: Duration = Duration::from_secs(24 * 3600);
/// Приглашение в комнату через полчаса никому не нужно
const URGENT: Duration = Duration::from_secs(30 * 60);

// ─── Тихие часы ───

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Quiet {
    /// «23:00»
    pub from: String,
    pub to: String,
    /// Часовой пояс человека: «Europe/Kyiv»
    #[serde(default)]
    pub zone: String,
    /// Минут к востоку от Гринвича: на случай, если такого пояса база не знает
    #[serde(default)]
    pub offset: i32,
}
fn clock(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").ok()
}
impl Quiet {
    pub fn check(&self) -> AppResult<()> {
        if clock(&self.from).is_none() || clock(&self.to).is_none() {
            return Err(bad("bad_time", "время — как 23:00"));
        }
        let zone = self.zone.len() <= 60 && self.zone.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_+-".contains(&b));
        if zone && self.offset.abs() <= 14 * 60 { Ok(()) } else { Err(bad("bad_zone", "неизвестный часовой пояс")) }
    }
    /// Сколько ещё молчать, если на часах человека `now`.
    fn left(&self, now: NaiveTime) -> Option<TimeDelta> {
        let (from, to) = (clock(&self.from)?, clock(&self.to)?);
        let inside = if from <= to { from <= now && now < to } else { now >= from || now < to };
        // Разность времён суток chrono считает по кругу
        inside.then(|| to.signed_duration_since(now)).map(|d| if d < TimeDelta::zero() { d + TimeDelta::days(1) } else { d })
    }
    async fn now(&self, db: &PgPool) -> NaiveTime {
        // Пояса и перевод часов знает Postgres
        let known = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::time").bind(&self.zone).fetch_one(db).await;
        known.unwrap_or_else(|_| (Utc::now() + TimeDelta::minutes(self.offset.into())).time())
    }
}
async fn quiet_until(st: &AppState, user: &User) -> Option<DateTime<Utc>> {
    let q = &user.quiet_hours.as_ref()?.0;
    q.left(q.now(&st.db).await).map(|left| Utc::now() + left)
}

// ─── Ключ сервера ───

pub struct Push {
    /// По нему браузер узнаёт этот Хаб
    own: EcdsaKeyPair,
    pub signature: apple::Signature,
    pub telegram: telegram::Bot,
}
impl Push {
    pub async fn new(db: &PgPool, vault: &Vault, config: &Config) -> anyhow::Result<Self> {
        let kept: Option<String> = sqlx::query_scalar("SELECT sealed FROM server_keys WHERE name = 'vapid'").fetch_optional(db).await?;
        let own = match kept.and_then(|s| read_pair(&vault.open("vapid", &s)?)) {
            Some(key) => key,
            None => {
                let key = new_pair()?;
                let der = key.to_pkcs8v1().map_err(|_| anyhow::anyhow!("cannot store the push key"))?;
                sqlx::query("INSERT INTO server_keys (name, kid, sealed) VALUES ('vapid', '1', $1) ON CONFLICT (name, kid) DO UPDATE SET sealed = $1, created_at = now()")
                    .bind(vault.seal("vapid", der.as_ref())?)
                    .execute(db)
                    .await?;
                // Прежние подписки связаны с прежним ключом, да и адреса их уже не расшифровать
                sqlx::query("DELETE FROM push_subscriptions").execute(db).await?;
                key
            }
        };
        Ok(Self { own, signature: apple::Signature::default(), telegram: telegram::Bot::new(config.telegram_bot.as_deref()) })
    }
}

// ─── Устройства ───

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Address {
    Web(web::Subscription),
    Apns(apple::Phone),
    Telegram(i64),
}
impl Address {
    fn kind(&self) -> &'static str {
        match self {
            Self::Web(_) => "web",
            Self::Apns(_) => "apns",
            Self::Telegram(_) => "telegram",
        }
    }
    fn hash(&self) -> [u8; 32] {
        match self {
            Self::Web(s) => sha256(&s.endpoint),
            Self::Apns(p) => sha256(&p.token),
            Self::Telegram(chat) => sha256(format!("telegram:{chat}")),
        }
    }
}
const PLACE: &str = "push address";

/// Запоминает устройство. Если на нём раньше вошёл кто-то другой, уведомления достанутся новому.
pub async fn join(st: &AppState, user: Uuid, session: Option<Uuid>, to: &Address, label: Option<String>) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO push_subscriptions (user_id, session_id, kind, address, address_hash, label) VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (address_hash) DO UPDATE SET user_id = $1, session_id = $2, address = $4, label = COALESCE($6, push_subscriptions.label), last_error = NULL",
    )
    .bind(user)
    .bind(session)
    .bind(to.kind())
    .bind(st.vault.seal(PLACE, serde_json::to_vec(to)?)?)
    .bind(&to.hash()[..])
    .bind(label)
    .execute(&st.db)
    .await?;
    Ok(())
}

pub async fn overview(State(st): State<AppState>, me: Me) -> AppResult<Json<Value>> {
    let rows: Vec<(Uuid, String, Option<String>, Option<Uuid>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT p.id, p.kind, COALESCE(p.label, concat_ws(', ', s.device_name, s.platform)), p.session_id, p.last_error, p.created_at
         FROM push_subscriptions p LEFT JOIN sessions s ON s.id = p.session_id WHERE p.user_id = $1 ORDER BY p.id",
    )
    .bind(me.user.id)
    .fetch_all(&st.db)
    .await?;
    let item = |(id, kind, label, session, error, at): (Uuid, String, Option<String>, Option<Uuid>, Option<String>, DateTime<Utc>)| json!({"id": id, "kind": kind, "label": label, "current": session == Some(me.session), "lastError": error, "createdAt": at});
    Ok(Json(json!({
        "vapidKey": web::public(&st.push.own),
        "telegram": st.push.telegram.enabled(),
        "apns": st.config.apns.is_some(),
        "devices": rows.into_iter().map(item).collect::<Vec<_>>(),
    })))
}
pub async fn join_web(State(st): State<AppState>, me: Me, Input(s): Input<web::Subscription>) -> AppResult<StatusCode> {
    s.check(st.config.hosts.inside)?;
    join(&st, me.user.id, Some(me.session), &Address::Web(s), None).await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Своё приложение на iPhone, iPad или Mac присылает адрес устройства само.
pub async fn join_apple(State(st): State<AppState>, me: Me, Input(p): Input<apple::Phone>) -> AppResult<StatusCode> {
    if st.config.apns.is_none() {
        return Err(AppError::Unavailable("no_apns", "на этом Хабе не настроены уведомления Apple".into()));
    }
    p.check()?;
    join(&st, me.user.id, Some(me.session), &Address::Apns(p), None).await?;
    Ok(StatusCode::NO_CONTENT)
}
pub async fn leave(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let done =
        sqlx::query("DELETE FROM push_subscriptions WHERE id = $1 AND user_id = $2").bind(id).bind(me.user.id).execute(&st.db).await?;
    if done.rows_affected() == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}
/// Проба на одном устройстве: сразу, в тихие часы тоже.
pub async fn test(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    st.limiter.check("push-test", me.user.id, 10, MINUTE)?;
    let device = device(&st.db, id).await?.filter(|d| d.user_id == me.user.id).ok_or(AppError::NotFound)?;
    let letter = Letter {
        topic: Uuid::nil(),
        ttl: Duration::from_secs(300),
        urgent: true,
        body: Body {
            id: "test".into(),
            title: say(&me.user.lang, "push.test.title", &[]),
            text: say(&me.user.lang, "push.test.text", &[]),
            href: st.config.url("/profile"),
            ..Body::default()
        },
    };
    match send(&st, &device, &letter).await? {
        Sent::Done => Ok(StatusCode::NO_CONTENT),
        Sent::Gone => Err(bad("push_gone", "подписка устарела: включите уведомления ещё раз")),
        Sent::Refused(e) | Sent::Later(e, _) => Err(AppError::Unavailable("push_failed", e)),
    }
}

// ─── Отправка ───

#[derive(Default, Serialize)]
pub struct Body {
    pub id: String,
    pub topic: String,
    pub title: String,
    pub text: String,
    /// Куда ведёт нажатие: полный адрес
    pub href: String,
    pub image: Option<String>,
}
pub struct Letter {
    /// Повтор заменяет прежнее уведомление, а не встаёт рядом
    topic: Uuid,
    ttl: Duration,
    urgent: bool,
    body: Body,
}
pub enum Sent {
    Done,
    /// Устройства больше нет
    Gone,
    /// Повторять бесполезно
    Refused(String),
    Later(String, Option<Duration>),
}
fn later(status: reqwest::StatusCode, headers: &HeaderMap) -> Sent {
    let wait = headers.get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()?.trim().parse().ok()).map(Duration::from_secs);
    Sent::Later(format!("служба уведомлений ответила {}", status.as_u16()), wait.map(|w| w.min(DAY / 4)))
}
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.into() } else { format!("{}…", s.chars().take(max).collect::<String>().trim_end()) }
}

#[derive(FromRow)]
struct Device {
    id: Uuid,
    user_id: Uuid,
    address: String,
}
async fn device(db: &PgPool, id: Uuid) -> sqlx::Result<Option<Device>> {
    sqlx::query_as(
        "SELECT p.id, p.user_id, p.address FROM push_subscriptions p LEFT JOIN sessions s ON s.id = p.session_id
         WHERE p.id = $1 AND (p.session_id IS NULL OR s.expires_at > now())",
    )
    .bind(id)
    .fetch_optional(db)
    .await
}
async fn send(st: &AppState, d: &Device, letter: &Letter) -> anyhow::Result<Sent> {
    let address = st.vault.open(PLACE, &d.address).and_then(|a| serde_json::from_slice::<Address>(&a).ok());
    let sent = match address {
        None => Sent::Gone,
        Some(Address::Web(s)) => web::send(st, &s, letter).await?,
        Some(Address::Telegram(chat)) => telegram::send(st, chat, letter).await?,
        Some(Address::Apns(mut phone)) => {
            let before = phone.clone();
            let sent = apple::send(st, &mut phone, letter).await?;
            // Сборка разработчика живёт на другом адресе Apple: нашли — запомнили
            if phone != before {
                let new = st.vault.seal(PLACE, serde_json::to_vec(&Address::Apns(phone))?)?;
                sqlx::query("UPDATE push_subscriptions SET address = $2 WHERE id = $1").bind(d.id).bind(new).execute(&st.db).await?;
            }
            sent
        }
    };
    let error = match &sent {
        Sent::Gone => {
            // Адрес за это время могли обновить
            sqlx::query("DELETE FROM push_subscriptions WHERE id = $1 AND address = $2")
                .bind(d.id)
                .bind(&d.address)
                .execute(&st.db)
                .await?;
            return Ok(sent);
        }
        Sent::Done => None,
        Sent::Refused(e) | Sent::Later(e, _) => Some(e),
    };
    sqlx::query("UPDATE push_subscriptions SET last_error = $2 WHERE id = $1 AND last_error IS DISTINCT FROM $2")
        .bind(d.id)
        .bind(error)
        .execute(&st.db)
        .await?;
    Ok(sent)
}

/// Ставит уведомление в очередь на все устройства человека.
pub async fn spread(st: &AppState, user: Uuid, notice: Uuid) -> AppResult<()> {
    let devices: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM push_subscriptions WHERE user_id = $1").bind(user).fetch_all(&st.db).await?;
    for device in devices {
        jobs::add(&st.db, jobs::NewJob::new("push", json!({"device": device, "notice": notice}))).await?;
    }
    Ok(())
}
#[derive(Deserialize)]
pub struct Task {
    device: Uuid,
    notice: Uuid,
}
#[derive(FromRow)]
struct NoticeRow {
    topic: String,
    title: String,
    body: String,
    image_url: Option<String>,
    app_url: Option<String>,
    web_url: Option<String>,
    urgent: bool,
    created_at: DateTime<Utc>,
}
pub async fn deliver(st: &AppState, t: Task) -> Done {
    let Some(d) = device(&st.db, t.device).await? else { return Ok(()) };
    let n: Option<NoticeRow> = sqlx::query_as(
        "SELECT topic, title, body, image_url, app_url, web_url, urgent, created_at FROM notifications WHERE id = $1 AND read_at IS NULL",
    )
    .bind(t.notice)
    .fetch_optional(&st.db)
    .await?;
    // Прочитали в колокольчике — на телефон уже не надо
    let Some(n) = n else { return Ok(()) };
    let user = User::active(&st.db, d.user_id).await.map_err(|e| Trouble::Later(e.to_string(), None))?;
    let Some(user) = user.filter(|u| !u.notify_off.contains(&n.topic)) else { return Ok(()) };
    let ttl = if n.urgent { URGENT } else { DAY };
    if Utc::now() - n.created_at > TimeDelta::from_std(ttl).unwrap_or(TimeDelta::days(1)) {
        return Ok(());
    }
    if !n.urgent
        && let Some(at) = quiet_until(st, &user).await
    {
        // Новая задача, а не повтор: ожидание утра — не неудача
        jobs::add(&st.db, jobs::NewJob::new("push", json!({"device": t.device, "notice": t.notice})).at(Some(at))).await?;
        return Ok(());
    }
    let full = |url: String| if url.starts_with('/') { st.config.url(&url) } else { url };
    let href = match &n.app_url {
        // Схему приложения из уведомления открывают не все: Хаб сам спросит, где открыть
        Some(_) => st.config.url(&format!("/open/{}", t.notice)),
        None => full(n.web_url.unwrap_or_else(|| "/".into())),
    };
    let body = Body {
        id: t.notice.to_string(),
        topic: n.topic,
        title: cut(&n.title, 150),
        text: cut(&n.body, 400),
        href,
        image: n.image_url.map(full),
    };
    match send(st, &d, &Letter { topic: t.notice, ttl, urgent: n.urgent, body }).await? {
        Sent::Done | Sent::Gone => Ok(()),
        Sent::Refused(e) => Err(Trouble::Never(e)),
        Sent::Later(e, wait) => Err(Trouble::Later(e, wait)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_cross_midnight() {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let q = |from: &str, to: &str| Quiet { from: from.into(), to: to.into(), zone: String::new(), offset: 0 };
        let night = q("23:00", "08:00");
        assert_eq!(night.left(at(23, 30)), Some(TimeDelta::minutes(8 * 60 + 30)));
        assert_eq!(night.left(at(7, 59)), Some(TimeDelta::minutes(1)));
        assert_eq!((night.left(at(8, 0)), night.left(at(22, 59))), (None, None));
        assert_eq!(q("13:00", "14:00").left(at(13, 15)), Some(TimeDelta::minutes(45)));
        assert!(night.check().is_ok() && q("25:00", "08:00").check().is_err());
    }
}
