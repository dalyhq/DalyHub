//! Сервисы просят друг у друга через Хаб: что ещё есть у человека и его музыка из DalyWave.
//!
//! Напрямую сервисы не связаны: доступ каждого человека знает Хаб, он и проверяет его на каждом запросе.

use axum::{Json, extract::State};
use dalyhub_protocol::{
    bridge::{Items, Neighbour, ability},
    music::{self, Shelf, Song, Sound},
};
use serde::{Deserialize, de::DeserializeOwned};
use uuid::Uuid;

use crate::{
    bridge::{self, Trouble},
    error::{AppError, AppResult, Query},
    oidc,
    services::{Caller, Service},
    state::AppState,
};

const SONGS: u32 = 30;
const MOST: u32 = 50;

/// Остальные сервисы этого человека. О том, кого сам спрашивающий не знает, не рассказываем.
async fn around(st: &AppState, caller: &Service, sub: Uuid) -> AppResult<Vec<Service>> {
    if oidc::service_role(st, sub, caller.id).await?.is_none() {
        return Ok(vec![]);
    }
    Ok(Service::mine(&st.db, sub).await?.into_iter().filter(|s| s.id != caller.id).collect())
}
fn abilities(s: &Service) -> &[String] {
    s.manifest.as_ref().map_or(&[], |m| &m.0.abilities)
}

#[derive(Deserialize)]
pub struct Whose {
    sub: Uuid,
}
/// `GET /api/bridge/services`
pub async fn list(State(st): State<AppState>, Caller(s): Caller, Query(q): Query<Whose>) -> AppResult<Json<Items<Neighbour>>> {
    let mut items = Vec::new();
    for n in around(&st, &s, q.sub).await? {
        items.push(Neighbour {
            admin: oidc::service_role(&st, q.sub, n.id).await?.as_deref() == Some("admin"),
            online: matches!(n.health_status.as_str(), "ok" | "warn"),
            abilities: abilities(&n).to_vec(),
            kind: n.kind().as_str().into(),
            id: n.id,
            title: n.title,
            url: n.public_url,
        });
    }
    Ok(Json(Items { items }))
}

// ─── Музыка ───

#[derive(Deserialize)]
pub struct Pick {
    sub: Uuid,
    /// Какой из DalyWave, если их несколько
    service: Option<Uuid>,
    lang: Option<String>,
    q: Option<String>,
    limit: Option<u32>,
}
#[derive(Deserialize)]
pub struct One {
    sub: Uuid,
    service: Option<Uuid>,
    id: String,
    #[serde(default)]
    aac: bool,
}

async fn player(st: &AppState, caller: &Service, sub: Uuid, service: Option<Uuid>) -> AppResult<Service> {
    let all = around(st, caller, sub).await?;
    all.into_iter()
        .find(|s| service.is_none_or(|id| id == s.id) && abilities(s).iter().any(|a| a == ability::MUSIC))
        .ok_or(AppError::Forbidden("no_music", "у этого человека нет музыки в DalyWave"))
}
async fn ask<T: DeserializeOwned>(st: &AppState, wave: &Service, path: &str, query: &[(&str, &str)]) -> AppResult<T> {
    let silent = |e: Trouble| AppError::Unavailable("music_silent", format!("DalyWave: {e}"));
    if bridge::asleep(wave) {
        return Err(silent(Trouble::Silent));
    }
    bridge::ask(st, wave, path, query).await.map_err(silent)
}
/// Обложку и страницу открывает устройство человека, поэтому адреса — полные и только этого сервиса.
fn cover(wave: &Service, url: Option<String>) -> Option<String> {
    let url = url?;
    if url.starts_with('/') && !url.starts_with("//") {
        return Some(format!("{}{url}", wave.public_url));
    }
    wave.owns(&url).then_some(url)
}
fn tidy(wave: &Service, mut song: Song) -> Song {
    song.cover_url = cover(wave, song.cover_url);
    song.open = crate::living::links(wave, song.open);
    song
}

/// `GET /api/bridge/music`
pub async fn shelf(State(st): State<AppState>, Caller(s): Caller, Query(p): Query<Pick>) -> AppResult<Json<Shelf>> {
    let wave = player(&st, &s, p.sub, p.service).await?;
    let (sub, limit) = (p.sub.to_string(), p.limit.unwrap_or(SONGS).clamp(1, MOST).to_string());
    let text: String = p.q.as_deref().unwrap_or_default().trim().chars().take(200).collect();
    let mut query = vec![("sub", sub.as_str()), ("limit", &limit), ("lang", p.lang.as_deref().unwrap_or("ru"))];
    if !text.is_empty() {
        query.push(("q", &text));
    }
    let mut found: Shelf = ask(&st, &wave, music::PATH, &query).await?;
    found.songs = found.songs.into_iter().map(|x| tidy(&wave, x)).collect();
    for l in &mut found.lists {
        l.cover_url = cover(&wave, l.cover_url.take());
    }
    Ok(Json(found))
}
/// `GET /api/bridge/music/list`
pub async fn songs(State(st): State<AppState>, Caller(s): Caller, Query(o): Query<One>) -> AppResult<Json<Items<Song>>> {
    let wave = player(&st, &s, o.sub, o.service).await?;
    let found: Items<Song> = ask(&st, &wave, music::PATH_LIST, &[("sub", &o.sub.to_string()), ("id", &o.id)]).await?;
    Ok(Json(Items { items: found.items.into_iter().map(|x| tidy(&wave, x)).collect() }))
}
/// `GET /api/bridge/music/song`
pub async fn sound(State(st): State<AppState>, Caller(s): Caller, Query(o): Query<One>) -> AppResult<Json<Sound>> {
    let wave = player(&st, &s, o.sub, o.service).await?;
    let aac = if o.aac { "true" } else { "false" };
    let mut found: Sound = ask(&st, &wave, music::PATH_SONG, &[("sub", &o.sub.to_string()), ("id", &o.id), ("aac", aac)]).await?;
    if let Sound::Ready(play) = &mut found {
        // Звук лежит в хранилище DalyWave, и адрес у него свой: проверить можно только то, что это ссылка на сайт
        if !url::Url::parse(&play.url).is_ok_and(|u| matches!(u.scheme(), "https" | "http")) {
            return Err(AppError::Unavailable("music_silent", "DalyWave прислал непонятную ссылку".into()));
        }
        play.song = tidy(&wave, play.song.clone());
    }
    Ok(Json(found))
}
