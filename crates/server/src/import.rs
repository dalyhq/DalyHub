//! Перенос людей с прежнего сайта со входом: `dalyhub import-people < people.json`.
//!
//! `id` остаются прежними: они же `sub`, и сервисы узнают каждого. Запускать можно сколько угодно раз: перенесённое второй раз
//! не трогается, а новое доезжает. Как собрать файл — docs/import.md.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, types::Json as Db};
use uuid::Uuid;
use webauthn_rs::prelude::Passkey;

use crate::{accounts, state::AppState};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct People {
    people: Vec<Person>,
    #[serde(default)]
    identities: Vec<Identity>,
    #[serde(default)]
    passkeys: Vec<Key>,
    #[serde(default)]
    friends: Vec<Friends>,
    #[serde(default)]
    requests: Vec<Request>,
    #[serde(default)]
    friend_links: Vec<Link>,
    /// Кто какими сайтами уже пользовался
    #[serde(default)]
    visits: Vec<Visit>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Person {
    id: Uuid,
    name: String,
    handle: Option<String>,
    avatar_url: Option<String>,
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
    #[serde(default)]
    admin: bool,
    created_at: DateTime<Utc>,
    last_seen_at: Option<DateTime<Utc>>,
    disabled_at: Option<DateTime<Utc>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Identity {
    user_id: Uuid,
    provider: String,
    subject: String,
    email: Option<String>,
    name: Option<String>,
    username: Option<String>,
    picture: Option<String>,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Key {
    user_id: Uuid,
    /// Номер ключа в hex
    credential_id: String,
    name: String,
    /// Ключ целиком, как его хранит webauthn-rs
    credential: Value,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Friends {
    a: Uuid,
    b: Uuid,
    since: DateTime<Utc>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    from: Uuid,
    to: Uuid,
    created_at: DateTime<Utc>,
    declined_at: Option<DateTime<Utc>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    user_id: Uuid,
    code: String,
    created_at: DateTime<Utc>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Visit {
    user_id: Uuid,
    url: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub people: u64,
    pub identities: u64,
    pub passkeys: u64,
    pub friendships: u64,
    pub requests: u64,
    pub links: u64,
    pub grants: u64,
    /// Что перенести не вышло и почему
    pub notes: Vec<String>,
}

pub async fn run(st: &AppState, from: People) -> anyhow::Result<Report> {
    let People { people, identities, passkeys, friends, requests, friend_links, visits } = from;
    let mut out = Report::default();
    let mut tx = st.db.begin().await?;
    // Пока люди переезжают, новых не заводим: ник или почта могли бы достаться чужому
    sqlx::query("LOCK TABLE users IN SHARE ROW EXCLUSIVE MODE").execute(&mut *tx).await?;
    let mut portraits = Vec::new();
    for p in &people {
        let known: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)").bind(p.id).fetch_one(&mut *tx).await?;
        if known {
            continue;
        }
        let name = accounts::clean_name(&p.name).unwrap_or_else(|_| "Без имени".into());
        let wanted = p.handle.as_deref().and_then(|u| accounts::clean_handle(u).ok());
        let handle = accounts::free_handle(&mut tx, wanted.as_deref().unwrap_or(&name)).await?;
        if wanted.as_ref().is_some_and(|w| *w != handle) {
            out.notes.push(format!("{}: ник {} занят, выдан {handle}", p.id, wanted.unwrap_or_default()));
        }
        let mut email = p.email.as_deref().and_then(|e| accounts::clean_email(e).ok());
        if let Some(e) = &email {
            let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE lower(email) = lower($1))")
                .bind(e)
                .fetch_one(&mut *tx)
                .await?;
            if taken {
                // Адрес в журнал не пишем: он личный
                out.notes.push(format!("{}: такая почта уже есть у другого человека, перенесён без почты", p.id));
                email = None;
            }
        }
        sqlx::query(
            "INSERT INTO users (id, handle, display_name, email, email_verified, role, disabled_at, created_at, last_seen_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(p.id)
        .bind(handle)
        .bind(name)
        .bind(&email)
        .bind(email.is_some() && p.email_verified)
        .bind(if p.admin { "admin" } else { "member" })
        .bind(p.disabled_at)
        .bind(p.created_at)
        .bind(p.last_seen_at)
        .execute(&mut *tx)
        .await?;
        out.people += 1;
        portraits.extend(p.avatar_url.clone().map(|url| (p.id, url)));
    }
    for i in &identities {
        let profile = json!({"name": i.name, "username": i.username, "picture": i.picture});
        let done = sqlx::query(
            "INSERT INTO user_identities (user_id, provider, provider_sub, provider_email, profile, created_at, last_used_at) VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (provider, provider_sub) DO NOTHING",
        )
        .bind(i.user_id)
        .bind(&i.provider)
        .bind(&i.subject)
        .bind(&i.email)
        .bind(profile)
        .bind(i.created_at)
        .bind(i.last_used_at)
        .execute(&mut *tx)
        .await?;
        out.identities += done.rows_affected();
    }
    for k in &passkeys {
        let id = hex::decode(&k.credential_id).ok();
        let key: Option<Passkey> = serde_json::from_value(k.credential.clone()).ok();
        let (Some(id), Some(key)) = (id, key) else {
            out.notes.push(format!("{}: ключ доступа не прочитался, его придётся добавить заново", k.user_id));
            continue;
        };
        let done = sqlx::query(
            "INSERT INTO user_passkeys (user_id, credential_id, label, passkey_json, created_at, last_used_at) VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (credential_id) DO NOTHING",
        )
        .bind(k.user_id)
        .bind(id)
        .bind(&k.name)
        .bind(Db(key))
        .bind(k.created_at)
        .bind(k.last_used_at)
        .execute(&mut *tx)
        .await?;
        out.passkeys += done.rows_affected();
    }
    let mut pairs = HashSet::new();
    let mut pair = async |a: Uuid, b: Uuid, status: &str, at: DateTime<Utc>| {
        let done =
            sqlx::query("INSERT INTO friendships (user_low, user_high, status, updated_at) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
                .bind(a)
                .bind(b)
                .bind(status)
                .bind(at)
                .execute(&mut *tx)
                .await?;
        anyhow::Ok(done.rows_affected())
    };
    for f in friends {
        let (low, high) = (f.a.min(f.b), f.a.max(f.b));
        if low != high && pairs.insert((low, high)) {
            out.friendships += pair(low, high, "friends", f.since).await?;
        }
    }
    // Сначала живые: если один позвал, а другой когда-то отказал, важнее тот запрос, который ещё ждёт
    let (live, declined): (Vec<_>, Vec<_>) = requests.into_iter().partition(|r| r.declined_at.is_none());
    for Request { from, to, created_at: at, declined_at: no } in live.into_iter().chain(declined) {
        let (low, high) = (from.min(to), from.max(to));
        if !pairs.insert((low, high)) {
            continue;
        }
        let status = match (no.is_some(), from == low) {
            (false, true) => "pending_low_to_high",
            (false, false) => "pending_high_to_low",
            (true, true) => "declined_by_high",
            (true, false) => "declined_by_low",
        };
        out.requests += pair(low, high, status, no.unwrap_or(at)).await?;
    }
    for Link { user_id: user, code, created_at: at } in friend_links {
        let done = sqlx::query("INSERT INTO friend_links (user_id, code, created_at) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
            .bind(user)
            .bind(code)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        out.links += done.rows_affected();
    }
    out.grants = grants(&mut tx, visits).await?;
    tx.commit().await?;

    for (id, url) in portraits {
        if let Err(e) = portrait(st, id, &url).await {
            tracing::debug!(user = %id, error = format!("{e:#}"), "avatar was not copied");
            out.notes.push(format!("{id}: портрет не скачался"));
        }
    }
    Ok(out)
}

/// Кто сервисом уже пользовался, тому он и открыт. Сервис узнаём по адресу, поэтому он должен быть уже подключён к Хабу:
/// после подключения команду запускают ещё раз.
async fn grants(tx: &mut PgConnection, visits: Vec<Visit>) -> anyhow::Result<u64> {
    let services: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, public_url FROM services WHERE kind <> 'oidc_only'").fetch_all(&mut *tx).await?;
    let by_url: HashMap<String, Uuid> = services.into_iter().map(|(id, url)| (url, id)).collect();
    let mut added = 0;
    for v in visits {
        let origin = url::Url::parse(&v.url).ok().map(|u| u.origin().ascii_serialization());
        let Some(service) = origin.and_then(|o| by_url.get(&o)) else { continue };
        let done = sqlx::query("INSERT INTO service_grants (user_id, service_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(v.user_id)
            .bind(service)
            .execute(&mut *tx)
            .await?;
        added += done.rows_affected();
    }
    Ok(added)
}
async fn portrait(st: &AppState, id: Uuid, url: &str) -> anyhow::Result<()> {
    let res = st.http.get(url).send().await?.error_for_status()?;
    anyhow::ensure!(res.content_length().unwrap_or(0) <= accounts::AVATAR_LIMIT as u64, "too large");
    accounts::save_avatar(st, id, res.bytes().await?.to_vec()).await.map_err(|e| anyhow::anyhow!("{e}"))
}
