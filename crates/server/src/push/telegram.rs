//! Бот Telegram: `DALYHUB_TELEGRAM_BOT_TOKEN`. Человек открывает ссылку из профиля, и бот узнаёт его по коду.
//!
//! Обновления Хаб спрашивает сам (`getUpdates`): входящий адрес домашнему серверу не нужен.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::Context;
use axum::{Json, extract::State};
use serde_json::{Value, json};
use tokio::sync::OnceCell;
use uuid::Uuid;

use super::{Address, Letter, Sent, TIMEOUT, join};
use crate::{
    accounts::{User, home_name},
    auth::Me,
    crypto::random_token,
    error::{AppError, AppResult},
    live::What,
    ratelimit::HOUR,
    say::say,
    state::AppState,
};

const CODE_TTL: Duration = Duration::from_secs(15 * 60);
const WAIT: u64 = 50;

pub struct Bot {
    token: Option<String>,
    name: OnceCell<String>,
    /// Кто сейчас привязывает бота
    codes: Mutex<HashMap<String, (Instant, Uuid)>>,
}
impl Bot {
    pub fn new(token: Option<&str>) -> Self {
        Self { token: token.map(str::to_string), name: OnceCell::new(), codes: Mutex::default() }
    }
    pub fn enabled(&self) -> bool {
        self.token.is_some()
    }
    fn code(&self, user: Uuid) -> anyhow::Result<String> {
        let code = random_token().map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut codes = self.codes.lock().unwrap_or_else(|e| e.into_inner());
        codes.retain(|_, (at, _)| at.elapsed() < CODE_TTL);
        codes.insert(code.clone(), (Instant::now(), user));
        Ok(code)
    }
    fn owner(&self, code: &str) -> Option<Uuid> {
        let found = self.codes.lock().unwrap_or_else(|e| e.into_inner()).remove(code)?;
        (found.0.elapsed() < CODE_TTL).then_some(found.1)
    }
}

/// Ошибка не показывает адрес: в нём токен бота.
async fn call(st: &AppState, method: &str, body: &Value, timeout: Duration) -> anyhow::Result<(reqwest::StatusCode, Value)> {
    let token = st.push.telegram.token.as_deref().context("no bot token")?;
    let url = format!("{}/bot{token}/{method}", st.config.hosts.telegram);
    let res = st.http.post(url).timeout(timeout).json(body).send().await.map_err(reqwest::Error::without_url)?;
    let status = res.status();
    Ok((status, res.json().await.map_err(reqwest::Error::without_url)?))
}

/// Ссылка, по которой бот узнает человека.
pub async fn connect(State(st): State<AppState>, me: Me) -> AppResult<Json<Value>> {
    st.limiter.check("telegram", me.user.id, 20, HOUR)?;
    let bot = &st.push.telegram;
    if !bot.enabled() {
        return Err(AppError::Unavailable("no_bot", "на этом Хабе нет бота Telegram".into()));
    }
    let name = bot
        .name
        .get_or_try_init(|| async {
            let (_, v) = call(&st, "getMe", &json!({}), TIMEOUT).await?;
            v["result"]["username"].as_str().map(str::to_string).context("Telegram does not know this bot")
        })
        .await
        .map_err(|e| {
            tracing::warn!(error = format!("{e:#}"), "Telegram bot");
            AppError::Unavailable("bot_silent", "Telegram не ответил, попробуйте позже".into())
        })?;
    Ok(Json(json!({"url": format!("https://t.me/{name}?start={}", bot.code(me.user.id)?)})))
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
pub async fn send(st: &AppState, chat: i64, letter: &Letter) -> anyhow::Result<Sent> {
    if !st.push.telegram.enabled() {
        return Ok(Sent::Refused("бота Telegram убрали".into()));
    }
    let b = &letter.body;
    let mut text = format!("<b>{}</b>", html(&b.title));
    if !b.text.is_empty() {
        text.push_str(&format!("\n{}", html(&b.text)));
    }
    // Кнопку с адресом домашней сети Telegram не примет
    if st.config.https() && b.href.starts_with("https://") {
        text.push_str(&format!("\n\n{}", html(&b.href)));
    }
    let body = json!({"chat_id": chat, "text": text, "parse_mode": "HTML", "link_preview_options": {"is_disabled": true}});
    let (status, answer) = match call(st, "sendMessage", &body, TIMEOUT).await {
        Ok(a) => a,
        Err(_) => return Ok(Sent::Later("Telegram не ответил".into(), None)),
    };
    let why = answer["description"].as_str().unwrap_or("Telegram отказал").to_string();
    Ok(match status.as_u16() {
        200 => Sent::Done,
        // Бота остановили или чата больше нет
        403 => Sent::Gone,
        400 if why.contains("chat not found") => Sent::Gone,
        429 => Sent::Later(why, answer["parameters"]["retry_after"].as_u64().map(Duration::from_secs)),
        s if s >= 500 => Sent::Later(why, None),
        _ => Sent::Refused(why),
    })
}

/// Ждёт сообщений боту, пока Хаб работает.
pub fn listen(st: &AppState) {
    if !st.push.telegram.enabled() {
        return;
    }
    let st = st.clone();
    tokio::spawn(async move {
        let mut from = 0;
        loop {
            let ask = json!({"offset": from, "timeout": WAIT, "allowed_updates": ["message"]});
            let list = match call(&st, "getUpdates", &ask, Duration::from_secs(WAIT + 15)).await {
                Ok((s, v)) if s.is_success() => v["result"].as_array().cloned().unwrap_or_default(),
                Ok((s, v)) => {
                    tracing::warn!(status = s.as_u16(), why = v["description"].as_str(), "Telegram bot");
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    continue;
                }
                Err(e) => {
                    tracing::debug!(error = format!("{e:#}"), "Telegram bot");
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    continue;
                }
            };
            for update in list {
                from = from.max(update["update_id"].as_i64().unwrap_or(0) + 1);
                if let Err(e) = heard(&st, &update["message"]).await {
                    tracing::warn!(error = %e, "Telegram bot");
                }
            }
        }
    });
}
async fn heard(st: &AppState, message: &Value) -> AppResult<()> {
    let (Some(chat), Some(text)) = (message["chat"]["id"].as_i64(), message["text"].as_str()) else { return Ok(()) };
    // Только личная переписка: в группе уведомления увидели бы все
    if message["chat"]["type"] != "private" {
        return Ok(());
    }
    let their = message["from"]["language_code"].as_str().unwrap_or("ru").get(..2).unwrap_or("ru").to_string();
    let answer = if text.trim() == "/stop" {
        let user: Option<Uuid> = sqlx::query_scalar("DELETE FROM push_subscriptions WHERE address_hash = $1 RETURNING user_id")
            .bind(&Address::Telegram(chat).hash()[..])
            .fetch_optional(&st.db)
            .await?;
        if let Some(user) = user {
            st.live.one(user, What::Me);
        }
        say(&their, "bot.stopped", &[])
    } else {
        let owner = text.strip_prefix("/start").and_then(|c| st.push.telegram.owner(c.trim()));
        let user = match owner {
            Some(id) => User::active(&st.db, id).await?,
            None => None,
        };
        match user {
            Some(u) => {
                let label = message["from"]["username"].as_str().map(|n| format!("@{n}"));
                join(st, u.id, None, &Address::Telegram(chat), label).await?;
                st.live.one(u.id, What::Me);
                let home = home_name(&st.db).await?.unwrap_or_else(|| "DalyHub".into());
                say(&u.lang, "bot.hello", &[("name", &u.display_name), ("home", &home)])
            }
            None => say(&their, "bot.unknown", &[]),
        }
    };
    call(st, "sendMessage", &json!({"chat_id": chat, "text": answer}), TIMEOUT).await?;
    Ok(())
}
