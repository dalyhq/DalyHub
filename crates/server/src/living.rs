//! «Гостиная» и поиск: полки всех сервисов человека в одном ответе.

use std::collections::HashMap;

use axum::{Json, extract::State};
use chrono::{DateTime, Utc};
use dalyhub_protocol::{
    Kind,
    bridge::{Card, CardKind, Hit, Links, Room},
};
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::Me,
    bridge,
    error::{AppResult, Query},
    friends, images,
    ost::{self, Film, FilmOf, Ost},
    ratelimit::MINUTE,
    services::Service,
    state::AppState,
};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Home {
    pub resume: Vec<ResumeCard>,
    pub rooms: Vec<RoomCard>,
    pub friends: Vec<friends::Friend>,
    pub services: Vec<Tile>,
}
/// Сервис в шапке и на полке «Дома».
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tile {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub accent: String,
    pub url: String,
    /// `ok`, `warn`, `down`, `stopped`, `unknown`
    pub status: String,
    pub news: Option<String>,
    /// Не ответил вовремя: на полке то, что было раньше
    pub late: bool,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResumeCard {
    pub service_id: Uuid,
    #[serde(flatten)]
    #[schema(inline)]
    pub card: Card,
    pub ost: Option<Ost>,
    pub film: Option<FilmLink>,
}
/// Фильм, к которому относится альбом: и адрес, где его открыть.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FilmLink {
    pub service_id: Uuid,
    pub title: String,
    #[serde(flatten)]
    #[schema(inline)]
    pub open: Links,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomCard {
    pub service_id: Uuid,
    pub id: String,
    pub title: String,
    pub state: Option<String>,
    pub people: Vec<Face>,
    /// Те, кого человек не знает, и гости без аккаунта
    pub others: u32,
    pub cover_url: Option<String>,
    pub still_url: Option<String>,
    #[serde(flatten)]
    #[schema(inline)]
    pub open: Links,
}
#[derive(Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Face {
    pub id: Uuid,
    pub name: String,
    pub avatar_url: Option<String>,
}

/// Ссылки сервиса: приложение — только его, сайт — только его.
pub fn links(s: &Service, l: Links) -> Links {
    Links { app_url: l.app_url.filter(|u| s.app_link(u)), web_url: if s.owns(&l.web_url) { l.web_url } else { s.public_url.clone() } }
}
fn film_link(s: &Service, f: FilmOf) -> FilmLink {
    let id = crate::oidc::encode(&f.title_id);
    let app = s.kind().app_scheme().map(|scheme| format!("{scheme}://title/{id}?server={}", crate::oidc::encode(&s.public_url)));
    FilmLink { service_id: s.id, title: f.title, open: Links { app_url: app, web_url: format!("{}/title/{id}", s.public_url) } }
}

pub async fn home(State(st): State<AppState>, me: Me) -> AppResult<Json<Home>> {
    let mine = Service::mine(&st.db, me.user.id).await?;
    let ask = mine.iter().map(async |s| tokio::join!(bridge::feed(&st, s, &me.user), bridge::rooms(&st, s, &me.user)));
    let (answers, friends) = tokio::join!(join_all(ask), friends::mine(&st, me.user.id));
    let friends = friends?.friends;
    let mut faces: HashMap<Uuid, Face> =
        friends.iter().map(|f| (f.id, Face { id: f.id, name: f.name.clone(), avatar_url: f.avatar_url.clone() })).collect();
    faces.insert(me.user.id, Face { id: me.user.id, name: me.user.display_name.clone(), avatar_url: me.user.info().avatar_url });

    let (mut resume, mut rooms, mut services) = (Vec::new(), Vec::new(), Vec::new());
    for (s, (feed, open)) in mine.iter().zip(answers) {
        for card in feed.value.iter().flat_map(|f| f.items.iter()).take(dalyhub_protocol::bridge::FEED) {
            resume.push(resume_card(&st, &mine, s, card.clone()).await?);
        }
        rooms.extend(open.value.iter().flat_map(|v| v.iter()).filter_map(|r| room(&st, s, r.clone(), &faces)));
        services.push(Tile {
            id: s.id,
            kind: s.kind().as_str().into(),
            title: s.title.clone(),
            accent: s.accent_hex.clone(),
            url: s.public_url.clone(),
            status: s.health_status.clone(),
            news: feed.value.as_ref().and_then(|f| f.news.clone()),
            late: feed.late,
        });
    }
    resume.sort_by_key(|c| std::cmp::Reverse(c.card.updated_at));
    Ok(Json(Home { resume, rooms, friends, services }))
}

async fn resume_card(st: &AppState, mine: &[Service], s: &Service, mut card: Card) -> AppResult<ResumeCard> {
    let picture = |u: Option<String>| u.as_deref().and_then(|u| images::link(st, s, u));
    (card.cover_url, card.still_url) = (picture(card.cover_url), picture(card.still_url));
    card.open = links(s, card.open);
    let (mut album, mut film) = (None, None);
    if let Some(id) = &card.title_id {
        if s.kind() == Kind::Cinema {
            album = ost::known(st, mine, s.id, id).await?;
            if album.is_none() {
                ost::want(st, s.id, id, Film { title: card.title.clone(), ..Film::default() }).await?;
            }
        } else if let Some(f) = ost::film_of(st, mine, s.id, id).await? {
            film = mine.iter().find(|x| x.id == f.service_id).map(|x| film_link(x, f));
        }
    }
    Ok(ResumeCard { service_id: s.id, card, ost: album, film })
}
fn room(st: &AppState, s: &Service, r: Room, faces: &HashMap<Uuid, Face>) -> Option<RoomCard> {
    let picture = |u: Option<String>| u.as_deref().and_then(|u| images::link(st, s, u));
    let people: Vec<Face> = r.people.iter().filter_map(|id| faces.get(id).cloned()).collect();
    // Комната без знакомых — не «Сейчас вместе»
    (!people.is_empty()).then(|| RoomCard {
        service_id: s.id,
        id: r.id,
        title: r.title,
        state: r.state,
        others: r.guests + (r.people.len() - people.len()) as u32,
        people,
        cover_url: picture(r.cover_url),
        still_url: picture(r.still_url),
        open: links(s, r.open),
    })
}

// ─── Поиск ───

#[derive(Deserialize)]
pub struct Ask {
    q: String,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub services: Vec<FoundIn>,
    /// Фильм и его саундтрек рядом, если нашлись оба
    pub duet: Option<Duet>,
    /// Кто не успел: страница спросит ещё раз
    pub late: Vec<Uuid>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FoundIn {
    pub service_id: Uuid,
    pub kind: String,
    pub title: String,
    pub items: Vec<Hit>,
}
#[derive(Serialize, ToSchema)]
pub struct Duet {
    pub film: FilmHit,
    pub ost: Ost,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FilmHit {
    pub service_id: Uuid,
    #[serde(flatten)]
    #[schema(inline)]
    pub hit: Hit,
}
pub async fn search(State(st): State<AppState>, me: Me, Query(a): Query<Ask>) -> AppResult<Json<Found>> {
    st.limiter.check("search", me.user.id, 240, MINUTE)?;
    let q = a.q.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let q: String = q.chars().take(100).collect();
    if q.is_empty() {
        return Ok(Json(Found { services: Vec::new(), duet: None, late: Vec::new() }));
    }
    let mine = Service::mine(&st.db, me.user.id).await?;
    let answers = join_all(mine.iter().map(|s| bridge::search(&st, s, &me.user, &q))).await;
    let (mut services, mut late) = (Vec::new(), Vec::new());
    for (s, got) in mine.iter().zip(answers) {
        if got.late {
            late.push(s.id);
        }
        let items: Vec<Hit> = got.value.iter().flat_map(|v| v.iter()).take(6).map(|h| hit(&st, s, h.clone())).collect();
        if !items.is_empty() {
            services.push(FoundIn { service_id: s.id, kind: s.kind().as_str().into(), title: s.title.clone(), items });
        }
    }
    // Пара — для первого фильма в выдаче: остальные покажут свою на странице фильма
    let first = services.iter().filter(|f| f.kind == Kind::Cinema.as_str()).find_map(|f| {
        let hit = f.items.iter().find(|h| h.about.title_id.is_some() && !matches!(h.kind, CardKind::Episode))?;
        Some((f.service_id, hit.clone()))
    });
    let mut duet = None;
    if let Some((cinema, hit)) = first
        && let Some(title_id) = hit.about.title_id.clone()
    {
        let found = ost::soon(&st, &mine, cinema, &title_id, Film::new(&hit.title, &hit.about)).await?;
        duet = found.map(|ost| Duet { film: FilmHit { service_id: cinema, hit }, ost });
    }
    Ok(Json(Found { services, duet, late }))
}
fn hit(st: &AppState, s: &Service, mut h: Hit) -> Hit {
    let picture = |u: Option<String>| u.as_deref().and_then(|u| images::link(st, s, u));
    (h.cover_url, h.still_url) = (picture(h.cover_url), picture(h.still_url));
    h.open = links(s, h.open);
    h
}

// ─── Приложения ───

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Apps {
    pub services: Vec<AppsOf>,
    pub updated_at: DateTime<Utc>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AppsOf {
    pub service_id: Uuid,
    pub kind: String,
    pub title: String,
    pub accent: String,
    pub url: String,
    pub builds: Vec<dalyhub_protocol::bridge::Build>,
}
/// Сборки всех сервисов, куда человека пускают. Ссылки — только обычные https.
pub async fn apps(State(st): State<AppState>, me: Me) -> AppResult<Json<Apps>> {
    let one = |s: Service| AppsOf {
        service_id: s.id,
        kind: s.kind().as_str().into(),
        title: s.title.clone(),
        accent: s.accent_hex.clone(),
        builds: s
            .manifest
            .as_ref()
            .map(|m| m.0.builds.iter().filter(|b| b.url.starts_with("https://") || s.owns(&b.url)).cloned().collect())
            .unwrap_or_default(),
        url: s.public_url,
    };
    Ok(Json(Apps { services: Service::mine(&st.db, me.user.id).await?.into_iter().map(one).collect(), updated_at: Utc::now() }))
}
