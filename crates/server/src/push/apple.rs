//! Уведомления приложений через службу Apple (APNs): работают, если задан `DALYHUB_APNS_KEY`.

use std::{
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use anyhow::Context;
use reqwest::{Client, StatusCode, header};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Letter, Sent, TIMEOUT, later};
use crate::{
    config::AppleKey,
    crypto::{jwt, read_pem},
    error::{AppResult, bad},
    state::AppState,
};

/// Apple просит менять подпись не чаще раза в 20 минут и не реже раза в час
const FRESH: Duration = Duration::from_secs(45 * 60);

/// Приложение на устройстве.
#[derive(Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Phone {
    pub token: String,
    /// Идентификатор приложения: свою сборку подписывают своим
    pub topic: String,
    /// Сборка разработчика живёт на отдельном адресе. Какой нужен, узнаётся с первой отправки
    #[serde(default)]
    sandbox: bool,
}
impl Phone {
    pub fn check(&self) -> AppResult<()> {
        let hex = (32..=200).contains(&self.token.len()) && self.token.bytes().all(|b| b.is_ascii_hexdigit());
        let topic = (3..=155).contains(&self.topic.len()) && self.topic.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b));
        if hex && topic { Ok(()) } else { Err(bad("bad_device", "неверный адрес устройства")) }
    }
}

/// Подпись общая для всех отправок.
#[derive(Default)]
pub struct Signature(Mutex<Option<(Instant, String)>>);
impl Signature {
    fn get(&self, key: &AppleKey) -> anyhow::Result<String> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, s)) = &*kept
            && at.elapsed() < FRESH
        {
            return Ok(s.clone());
        }
        let claims = json!({"iss": key.team_id, "iat": chrono::Utc::now().timestamp()});
        let new = jwt(&read_pem(&key.pem)?, &json!({"alg": "ES256", "kid": key.key_id}), &claims)?;
        *kept = Some((Instant::now(), new.clone()));
        Ok(new)
    }
    fn forget(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Apple отвечает только по HTTP/2.
static HTTP: LazyLock<Option<Client>> = LazyLock::new(|| {
    Client::builder()
        .http2_prior_knowledge()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .build()
        .ok()
});

#[derive(Default, Deserialize)]
struct Answer {
    reason: String,
}

/// Отправляет уведомление. Если сборка оказалась с другого адреса Apple, исправляет `phone.sandbox`.
pub async fn send(st: &AppState, phone: &mut Phone, letter: &Letter) -> anyhow::Result<Sent> {
    let Some(key) = &st.config.apns else { return Ok(Sent::Refused("ключ Apple убрали".into())) };
    let first = post(st, phone, key, letter).await?;
    if !matches!(&first, Sent::Refused(why) if why == "BadDeviceToken") {
        return Ok(first);
    }
    phone.sandbox = !phone.sandbox;
    Ok(match post(st, phone, key, letter).await? {
        // Не знает ни тот адрес, ни другой
        Sent::Refused(why) if why == "BadDeviceToken" => Sent::Gone,
        other => other,
    })
}
async fn post(st: &AppState, phone: &Phone, key: &AppleKey, letter: &Letter) -> anyhow::Result<Sent> {
    let b = &letter.body;
    let body = json!({
        "aps": {"alert": {"title": b.title, "body": b.text}, "sound": "default", "thread-id": b.topic},
        "id": b.id, "topic": b.topic, "href": b.href,
    });
    let expires = chrono::Utc::now().timestamp() + letter.ttl.as_secs() as i64;
    let host = &st.config.hosts.apns[usize::from(phone.sandbox)];
    let answer = HTTP
        .as_ref()
        .context("no HTTP client")?
        .post(format!("{host}/3/device/{}", phone.token))
        .timeout(TIMEOUT)
        .header(header::AUTHORIZATION, format!("bearer {}", st.push.signature.get(key)?))
        .header("apns-topic", &phone.topic)
        .header("apns-push-type", "alert")
        .header("apns-priority", "10")
        .header("apns-expiration", expires)
        .header("apns-collapse-id", letter.topic.simple().to_string())
        .json(&body)
        .send()
        .await;
    let Ok(r) = answer else { return Ok(Sent::Later("служба Apple не ответила".into(), None)) };
    let (status, headers) = (r.status(), r.headers().clone());
    if status.is_success() {
        return Ok(Sent::Done);
    }
    let reason = r.json::<Answer>().await.unwrap_or_default().reason;
    Ok(match status {
        StatusCode::GONE => Sent::Gone,
        StatusCode::FORBIDDEN => {
            st.push.signature.forget();
            Sent::Later(format!("Apple не принимает ключ ({reason})"), Some(Duration::from_secs(3600)))
        }
        s if s == StatusCode::TOO_MANY_REQUESTS || s.is_server_error() => later(s, &headers),
        _ => Sent::Refused(reason),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_address_is_plain() {
        let ok = |token: &str, topic: &str| Phone { token: token.into(), topic: topic.into(), sandbox: false }.check().is_ok();
        assert!(ok(&"ab".repeat(32), "rest.daly.cinema"));
        assert!(!ok("../../x", "rest.daly.cinema") && !ok(&"ab".repeat(32), "a\r\nb"));
    }
}
