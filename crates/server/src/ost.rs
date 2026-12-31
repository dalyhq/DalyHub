//! Связка «фильм — саундтрек»: DalyCinema знает фильм, DalyWave — музыку, а Хаб помнит, что к чему.

use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, TimeDelta, Utc};
use dalyhub_protocol::{
    Kind,
    bridge::{Soundtrack, Work},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool, types::Json as Db};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::Admin,
    bridge,
    error::{AppResult, Input, Path},
    images,
    jobs::{self, Done, Trouble},
    live::{To, What},
    services::Service,
    state::AppState,
};

/// Ниже этого DalyWave сам не уверен: лучше не показать ничего, чем чужой альбом
const SURE: f32 = 0.6;

/// По чему ищут: название и всё, что о фильме известно.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Film {
    pub title: String,
    #[serde(deserialize_with = "number")]
    pub year: Option<i32>,
    pub original_title: Option<String>,
    pub composer: Option<String>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<String>,
    pub shikimori_id: Option<String>,
}
/// В строке запроса год приходит текстом, в JSON — числом.
fn number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i32>, D::Error> {
    Ok(match Option::<Value>::deserialize(d)? {
        Some(Value::Number(n)) => n.as_i64().and_then(|n| n.try_into().ok()),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    })
}
impl Film {
    pub fn new(title: &str, w: &Work) -> Self {
        Self {
            title: title.into(),
            year: w.year,
            original_title: w.original_title.clone(),
            composer: w.composer.clone(),
            imdb_id: w.imdb_id.clone(),
            tmdb_id: w.tmdb_id.clone(),
            shikimori_id: w.shikimori_id.clone(),
        }
    }
}

#[derive(FromRow)]
struct Row {
    soundtrack: Option<Db<Soundtrack>>,
    wave_service_id: Option<Uuid>,
    pinned_by_admin: bool,
    checked_at: DateTime<Utc>,
}
async fn row(db: &PgPool, cinema: Uuid, title: &str) -> AppResult<Option<Row>> {
    Ok(sqlx::query_as("SELECT soundtrack, wave_service_id, pinned_by_admin, checked_at FROM ost_links WHERE cinema_service_id = $1 AND cinema_title_id = $2")
        .bind(cinema)
        .bind(title)
        .fetch_optional(db)
        .await?)
}
impl Row {
    /// Ненайденное ищем снова через неделю: альбом могли добавить.
    fn old(&self) -> bool {
        let days = if self.soundtrack.is_some() { 30 } else { 7 };
        !self.pinned_by_admin && Utc::now() - self.checked_at > TimeDelta::days(days)
    }
}

/// Саундтрек, каким его видит человек: картинка уже через Хаб.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Ost {
    pub service_id: Uuid,
    pub pinned: bool,
    #[serde(flatten)]
    #[schema(inline)]
    pub album: Soundtrack,
}
fn show(st: &AppState, wave: &Service, pinned: bool, mut album: Soundtrack) -> Ost {
    album.cover_url = album.cover_url.as_deref().and_then(|u| images::link(st, wave, u));
    album.open.app_url = album.open.app_url.filter(|u| wave.app_link(u));
    if !wave.owns(&album.open.web_url) {
        album.open.web_url = wave.public_url.clone();
    }
    Ost { service_id: wave.id, pinned, album }
}
/// Уже известная связка. `None` — не искали или не нашли. `mine` — сервисы, куда человека пускают.
pub async fn known(st: &AppState, mine: &[Service], cinema: Uuid, title: &str) -> AppResult<Option<Ost>> {
    let Some(r) = row(&st.db, cinema, title).await? else { return Ok(None) };
    let wave = mine.iter().find(|s| Some(s.id) == r.wave_service_id);
    Ok(wave.zip(r.soundtrack).map(|(w, a)| show(st, w, r.pinned_by_admin, a.0)))
}
/// Фильм, к которому относится альбом.
#[derive(Clone, Debug, Serialize, FromRow, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FilmOf {
    pub service_id: Uuid,
    pub title_id: String,
    pub title: String,
}
pub async fn film_of(st: &AppState, mine: &[Service], wave: Uuid, album: &str) -> AppResult<Option<FilmOf>> {
    let cinemas: Vec<Uuid> = mine.iter().filter(|s| s.kind() == Kind::Cinema).map(|s| s.id).collect();
    Ok(sqlx::query_as(
        "SELECT cinema_service_id AS service_id, cinema_title_id AS title_id, title FROM ost_links
         WHERE wave_service_id = $1 AND (wave_album_id = $2 OR wave_playlist_id = $2) AND cinema_service_id = ANY($3) LIMIT 1",
    )
    .bind(wave)
    .bind(album)
    .bind(&cinemas)
    .fetch_optional(&st.db)
    .await?)
}

#[derive(Serialize, Deserialize)]
pub struct Task {
    cinema: Uuid,
    title_id: String,
    film: Film,
}
/// Поискать, когда будет время: главная страница этого не ждёт.
pub async fn want(st: &AppState, cinema: Uuid, title_id: &str, film: Film) -> AppResult<()> {
    if row(&st.db, cinema, title_id).await?.is_some_and(|r| !r.old()) {
        return Ok(());
    }
    let task = Task { cinema, title_id: title_id.into(), film };
    let job = jobs::NewJob::new("ost", serde_json::to_value(task)?).key(format!("ost:{cinema}:{title_id}")).tries(3);
    Ok(jobs::add(&st.db, job).await?)
}
pub async fn resolve(st: &AppState, t: Task) -> Done {
    find(st, t.cinema, &t.title_id, &t.film).await.map_err(|e| Trouble::Later(e.to_string(), None))?;
    st.live.send(To::All, What::Home);
    Ok(())
}

/// Спрашивает DalyWave и запоминает ответ, в том числе «такого нет».
async fn find(st: &AppState, cinema: Uuid, title_id: &str, film: &Film) -> AppResult<()> {
    let waves: Vec<Service> = Service::all(&st.db).await?.into_iter().filter(|s| s.kind() == Kind::Wave).collect();
    let year = film.year.map(|y| y.to_string());
    let mut query = vec![("title", film.title.as_str())];
    let more = [
        ("originalTitle", &film.original_title),
        ("composer", &film.composer),
        ("imdbId", &film.imdb_id),
        ("tmdbId", &film.tmdb_id),
        ("shikimoriId", &film.shikimori_id),
        ("year", &year),
    ];
    query.extend(more.iter().filter_map(|(k, v)| Some((*k, v.as_deref()?))));
    let mut best: Option<(Uuid, Soundtrack)> = None;
    for w in &waves {
        match bridge::soundtrack(st, w, &query).await {
            Ok(Some(a)) if a.confidence >= SURE && best.as_ref().is_none_or(|(_, b)| a.confidence > b.confidence) => best = Some((w.id, a)),
            Ok(_) | Err(bridge::Trouble::Missing) => {}
            // Молчащий сервис — не «альбома нет»: спросим ещё раз
            Err(e) => return Err(crate::error::AppError::Unavailable("bridge_silent", e.to_string())),
        }
    }
    save(st, cinema, title_id, film, best, false).await
}
async fn save(st: &AppState, cinema: Uuid, title_id: &str, film: &Film, best: Option<(Uuid, Soundtrack)>, pinned: bool) -> AppResult<()> {
    let (wave, album) = best.unzip();
    let id = |playlist: bool| album.as_ref().filter(|a| a.playlist == playlist).map(|a| a.id.clone());
    sqlx::query(
        "INSERT INTO ost_links (cinema_service_id, cinema_title_id, title, imdb_id, tmdb_id, shikimori_id, wave_service_id, wave_album_id,
             wave_playlist_id, soundtrack, confidence, pinned_by_admin)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT (cinema_service_id, cinema_title_id) DO UPDATE SET title = COALESCE(NULLIF($3, ''), ost_links.title), wave_service_id = $7,
             wave_album_id = $8, wave_playlist_id = $9, soundtrack = $10, confidence = $11, pinned_by_admin = $12, checked_at = now()
         WHERE $12 OR NOT ost_links.pinned_by_admin",
    )
    .bind(cinema)
    .bind(title_id)
    .bind(&film.title)
    .bind(&film.imdb_id)
    .bind(&film.tmdb_id)
    .bind(&film.shikimori_id)
    .bind(wave)
    .bind(id(false))
    .bind(id(true))
    .bind(album.as_ref().map(Db))
    .bind(album.as_ref().map_or(0.0, |a| a.confidence))
    .bind(pinned)
    .execute(&st.db)
    .await?;
    Ok(())
}

/// Для страницы фильма в DalyCinema: известное сразу, новое — спросив DalyWave. С `sub` — только то, что этот человек
/// сможет открыть.
pub async fn for_title(st: &AppState, cinema: &Service, title_id: &str, film: &Film, sub: Option<Uuid>) -> AppResult<Option<Soundtrack>> {
    let mine = match sub {
        Some(sub) => Some(Service::mine(&st.db, sub).await?),
        None => None,
    };
    if mine.as_ref().is_some_and(|m| m.iter().all(|s| s.kind() != Kind::Wave)) {
        return Ok(None);
    }
    let mut now = row(&st.db, cinema.id, title_id).await?;
    if now.as_ref().is_none_or(Row::old) && !film.title.is_empty() {
        let quick = tokio::time::timeout(std::time::Duration::from_secs(3), find(st, cinema.id, title_id, film)).await;
        if !matches!(quick, Ok(Ok(()))) {
            want(st, cinema.id, title_id, film.clone()).await?;
        }
        now = row(&st.db, cinema.id, title_id).await?;
    }
    let open = |r: &Row| mine.as_ref().is_none_or(|m| m.iter().any(|s| Some(s.id) == r.wave_service_id));
    Ok(now.filter(open).and_then(|r| r.soundtrack).map(|s| s.0))
}
/// Связка для выдачи поиска: ждём не дольше, чем сам поиск.
pub async fn soon(st: &AppState, mine: &[Service], cinema: Uuid, title_id: &str, film: Film) -> AppResult<Option<Ost>> {
    if row(&st.db, cinema, title_id).await?.is_none() {
        let quick = tokio::time::timeout(bridge::PATIENCE, find(st, cinema, title_id, &film)).await;
        if !matches!(quick, Ok(Ok(()))) {
            want(st, cinema, title_id, film).await?;
        }
    }
    known(st, mine, cinema, title_id).await
}

// ─── Рука администратора ───

pub async fn list(State(st): State<AppState>, _: Admin) -> AppResult<Json<Value>> {
    let rows: Vec<(Uuid, String, String, Option<Db<Soundtrack>>, bool, f32)> = sqlx::query_as(
        "SELECT cinema_service_id, cinema_title_id, title, soundtrack, pinned_by_admin, confidence FROM ost_links
         WHERE soundtrack IS NOT NULL OR pinned_by_admin ORDER BY pinned_by_admin DESC, confidence, title LIMIT 500",
    )
    .fetch_all(&st.db)
    .await?;
    let item = |(service, id, title, album, pinned, sure): (Uuid, String, String, Option<Db<Soundtrack>>, bool, f32)| json!({"serviceId": service, "titleId": id, "title": title, "album": album.map(|a| a.0.title), "pinned": pinned, "confidence": sure});
    Ok(Json(json!({"items": rows.into_iter().map(item).collect::<Vec<_>>()})))
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub title: String,
    /// `null` — у этого фильма саундтрека нет, и искать его не надо
    pub soundtrack: Option<PinAlbum>,
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinAlbum {
    pub service_id: Uuid,
    /// Название, по которому DalyWave найдёт этот альбом целиком
    pub title: String,
    pub id: String,
}
pub async fn pin(
    State(st): State<AppState>,
    _: Admin,
    Path((cinema, title_id)): Path<(Uuid, String)>,
    Input(p): Input<Pin>,
) -> AppResult<StatusCode> {
    let film = Film { title: p.title, ..Film::default() };
    let best = match p.soundtrack {
        None => None,
        Some(a) => {
            let wave = Service::find(&st.db, a.service_id).await?;
            let found = bridge::soundtrack(&st, &wave, &[("title", &a.title), ("albumId", &a.id)]).await;
            let found = found.map_err(|e| crate::error::AppError::Unavailable("bridge_silent", e.to_string()))?;
            let mut album = found.ok_or_else(|| crate::error::bad("no_album", "DalyWave не нашёл этот альбом"))?;
            album.confidence = 1.0;
            Some((wave.id, album))
        }
    };
    save(&st, cinema, &title_id, &film, best, true).await?;
    st.live.send(To::All, What::Home);
    Ok(StatusCode::NO_CONTENT)
}
/// Снова искать самому.
pub async fn unpin(State(st): State<AppState>, _: Admin, Path((cinema, title_id)): Path<(Uuid, String)>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM ost_links WHERE cinema_service_id = $1 AND cinema_title_id = $2")
        .bind(cinema)
        .bind(title_id)
        .execute(&st.db)
        .await?;
    st.live.send(To::All, What::Home);
    Ok(StatusCode::NO_CONTENT)
}
