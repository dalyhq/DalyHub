//! Мост к сервисам дома, Hub Bridge v1.
//!
//! Один медленный сервис не держит остальных: Хаб ждёт ответа 400 мс, а дальше отдаёт прежнее и дожидается нового уже без
//! человека. Дошло новое — страница узнаёт об этом и перечитывает.

use std::{
    collections::HashMap,
    fmt,
    hash::Hash,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{Json, extract::State, http::StatusCode};
use dalyhub_protocol::bridge::{
    self as wire, Changed, Feed, Hit, Items, Manifest, Notify, PRESENCE_TTL_SECS, Part, Room, Soundtrack, State as Health,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    accounts::{self, User},
    auth,
    error::{AppError, AppResult, Input, Query},
    friends::Doing,
    jobs::{self, Done},
    live::{To, What},
    notify,
    services::{self, Caller, Service},
    state::AppState,
};

/// Дольше человек сервис не ждёт
pub const PATIENCE: Duration = Duration::from_millis(400);
/// Дольше его не ждёт и сам Хаб
const TIMEOUT: Duration = Duration::from_secs(8);
const FEED: Duration = Duration::from_secs(15);
const ROOMS: Duration = Duration::from_secs(8);
const FOUND: Duration = Duration::from_secs(60);
/// Сервис не ответил: столько его не дёргают снова
const PAUSE: Duration = Duration::from_secs(5);
/// Самый большой ответ сервиса
const MAX: usize = 2 << 20;
const DOWN_AFTER_MIN: i64 = 10;

#[derive(Debug)]
pub enum Trouble {
    /// Не открылось соединение или вышло время
    Silent,
    /// Сервис не принимает токен: его подключили к другому Хабу
    Denied,
    /// Такого маршрута нет: версия старше моста
    Missing,
    Broken(String),
}
impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Silent => f.write_str("сервис не отвечает"),
            Self::Denied => f.write_str("сервис не принимает токен моста"),
            Self::Missing => f.write_str("сервис не знает этого запроса, обновите его"),
            Self::Broken(e) => write!(f, "непонятный ответ: {e}"),
        }
    }
}

type Answer<T> = Result<T, Trouble>;

/// Последний ответ и право спросить новый: одновременно сервис спрашивают об одном и том же один раз.
struct Slot<T> {
    kept: Mutex<Option<(Instant, Arc<T>)>>,
    tried: Mutex<Option<Instant>>,
    asking: tokio::sync::Mutex<()>,
}
impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { kept: Mutex::default(), tried: Mutex::default(), asking: tokio::sync::Mutex::default() }
    }
}
impl<T> Slot<T> {
    fn kept(&self) -> Option<(Instant, Arc<T>)> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn put(&self, value: T) {
        *self.kept.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), Arc::new(value)));
    }
    fn resting(&self) -> bool {
        self.tried.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < PAUSE)
    }
    fn rest(&self, failed: bool) {
        *self.tried.lock().unwrap_or_else(|e| e.into_inner()) = failed.then(Instant::now);
    }
}
type Shelf<K, T> = Mutex<HashMap<K, Arc<Slot<T>>>>;
fn slot<K: Eq + Hash, T>(shelf: &Shelf<K, T>, key: K) -> Arc<Slot<T>> {
    shelf.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_default().clone()
}

/// Что сервис ответил человеку.
pub struct Got<T> {
    pub value: Option<Arc<T>>,
    /// Сервис не успел: это прежний ответ или вовсе никакого
    pub late: bool,
}

type ByPerson = (Uuid, Uuid);
pub struct Bridge {
    http: reqwest::Client,
    feeds: Shelf<ByPerson, Feed>,
    rooms: Shelf<ByPerson, Vec<Room>>,
    found: Shelf<(Uuid, Uuid, String), Vec<Hit>>,
    /// Кто чем занят: человек → сервис → что делает
    doing: Mutex<HashMap<Uuid, HashMap<Uuid, (Instant, Doing)>>>,
}

impl Bridge {
    pub fn new() -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(crate::state::AGENT)
            // Токен моста не должен уйти за переадресацией
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(TIMEOUT)
            .build()?;
        Ok(Self { http, feeds: Shelf::default(), rooms: Shelf::default(), found: Shelf::default(), doing: Mutex::default() })
    }
    /// Сервис сменил адрес или ключи: старые ответы не нужны.
    pub fn forget(&self, service: Uuid) {
        self.feeds.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| k.0 != service);
        self.rooms.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| k.0 != service);
        self.found.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| k.0 != service);
    }
    /// Человек сменил язык: подписи на карточках приходят от сервиса уже переведёнными.
    pub fn forget_person(&self, user: Uuid) {
        self.feeds.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| k.1 != user);
        self.rooms.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| k.1 != user);
        self.found.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| k.1 != user);
    }
    fn stale(&self, service: Uuid, what: Part, people: &[Uuid]) {
        let hit = |k: &ByPerson| k.0 == service && (people.is_empty() || people.contains(&k.1));
        // Прежний ответ остаётся на случай, если сервис замолчит, но считается устаревшим
        fn age<T>(shelf: &Shelf<ByPerson, T>, hit: impl Fn(&ByPerson) -> bool) {
            for (_, s) in shelf.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(k, _)| hit(k)) {
                if let Some((at, _)) = s.kept.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    *at = at.checked_sub(FOUND).unwrap_or(*at);
                }
            }
        }
        match what {
            Part::Feed => age(&self.feeds, hit),
            Part::Rooms => age(&self.rooms, hit),
            _ => {}
        }
    }
    pub fn forget_old(&self) {
        fn sweep<K: Eq + Hash, T>(shelf: &Shelf<K, T>, max: Duration) {
            shelf
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|_, s| Arc::strong_count(s) > 1 || s.kept().is_some_and(|(at, _)| at.elapsed() < max));
        }
        sweep(&self.feeds, Duration::from_secs(3600));
        sweep(&self.rooms, Duration::from_secs(3600));
        sweep(&self.found, FOUND);
        let mut doing = self.doing.lock().unwrap_or_else(|e| e.into_inner());
        doing.retain(|_, by| {
            by.retain(|_, (at, _)| at.elapsed().as_secs() < PRESENCE_TTL_SECS);
            !by.is_empty()
        });
    }
    /// Самое свежее занятие человека. Приватную сессию проверяет тот, кто спрашивает.
    pub fn doing(&self, user: Uuid) -> Option<Doing> {
        let all = self.doing.lock().unwrap_or_else(|e| e.into_inner());
        let live = all.get(&user)?.values().filter(|(at, _)| at.elapsed().as_secs() < PRESENCE_TTL_SECS);
        live.max_by_key(|(at, _)| *at).map(|(_, d)| d.clone())
    }
}

// ─── Хаб спрашивает сервис ───

pub async fn ask<T: DeserializeOwned>(st: &AppState, s: &Service, path: &str, query: &[(&str, &str)]) -> Answer<T> {
    let token = s.token(st).ok_or(Trouble::Denied)?;
    let mut url = url::Url::parse(&format!("{}{}/{path}", s.base(), wire::PATH)).map_err(|e| Trouble::Broken(e.to_string()))?;
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    let res = st.bridge.http.get(url).bearer_auth(token).send().await.map_err(|_| Trouble::Silent)?;
    let data = body(res).await?;
    serde_json::from_slice(&data).map_err(|e| Trouble::Broken(e.to_string()))
}
async fn body(mut res: reqwest::Response) -> Answer<Vec<u8>> {
    match res.status().as_u16() {
        200..300 => {}
        401 | 403 => return Err(Trouble::Denied),
        404 | 405 => return Err(Trouble::Missing),
        500.. => return Err(Trouble::Silent),
        s => return Err(Trouble::Broken(format!("код {s}"))),
    }
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| Trouble::Silent)? {
        if data.len() + chunk.len() > MAX {
            return Err(Trouble::Broken("ответ слишком большой".into()));
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

/// Свежий ответ из памяти, новый за 400 мс или прежний. Новый, пришедший позже, вызовет `when`.
async fn quick<T, Fut>(
    slot: Arc<Slot<T>>,
    fresh: Duration,
    ask: impl FnOnce() -> Fut + Send + 'static,
    when: impl FnOnce() + Send + 'static,
) -> Got<T>
where
    T: Send + Sync + 'static,
    Fut: Future<Output = Answer<T>> + Send,
{
    let good = move |s: &Slot<T>| s.kept().filter(|(at, _)| at.elapsed() < fresh).map(|(_, v)| v);
    if let Some(v) = good(&slot) {
        return Got { value: Some(v), late: false };
    }
    let old = slot.kept().map(|(_, v)| v);
    if slot.resting() {
        return Got { value: old, late: true };
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let own = slot.clone();
    tokio::spawn(async move {
        let _one = own.asking.lock().await;
        let ok = good(&own).is_some()
            || match ask().await {
                Ok(v) => {
                    own.put(v);
                    own.rest(false);
                    true
                }
                Err(e) => {
                    tracing::debug!(%e, "a service did not answer");
                    own.rest(true);
                    false
                }
            };
        // Человек уже не ждёт: пусть страница перечитает
        if tx.send(ok).is_err() && ok {
            when();
        }
    });
    match tokio::time::timeout(PATIENCE, rx).await {
        Ok(Ok(true)) => Got { value: slot.kept().map(|(_, v)| v), late: false },
        _ => Got { value: old, late: true },
    }
}

/// Спросить можно только работающий сервис: выключенный админом не «не успел», его просто нет.
pub fn asleep(s: &Service) -> bool {
    matches!(s.health_status.as_str(), "stopped" | "installing")
}
pub async fn feed(st: &AppState, s: &Service, me: &User) -> Got<Feed> {
    if asleep(s) {
        return Got { value: None, late: false };
    }
    let (sta, service, later, sub, lang) = (st.clone(), s.clone(), st.clone(), me.id, me.lang.clone());
    let ask = move || async move { ask::<Feed>(&sta, &service, "feed", &[("sub", &sub.to_string()), ("lang", &lang)]).await };
    quick(slot(&st.bridge.feeds, (s.id, sub)), FEED, ask, move || later.live.one(sub, What::Home)).await
}
pub async fn rooms(st: &AppState, s: &Service, me: &User) -> Got<Vec<Room>> {
    if asleep(s) {
        return Got { value: None, late: false };
    }
    let (sta, service, later, sub, lang) = (st.clone(), s.clone(), st.clone(), me.id, me.lang.clone());
    let ask = move || async move {
        ask::<Items<Room>>(&sta, &service, "rooms", &[("sub", &sub.to_string()), ("lang", &lang)]).await.map(|i| i.items)
    };
    quick(slot(&st.bridge.rooms, (s.id, sub)), ROOMS, ask, move || later.live.one(sub, What::Home)).await
}
pub async fn search(st: &AppState, s: &Service, me: &User, q: &str) -> Got<Vec<Hit>> {
    if asleep(s) {
        return Got { value: None, late: false };
    }
    let (sta, service, text, sub, lang) = (st.clone(), s.clone(), q.to_string(), me.id, me.lang.clone());
    let ask = move || async move {
        ask::<Items<Hit>>(&sta, &service, "search", &[("q", &text), ("sub", &sub.to_string()), ("lang", &lang), ("limit", "6")])
            .await
            .map(|i| i.items)
    };
    quick(slot(&st.bridge.found, (s.id, sub, q.to_string())), FOUND, ask, || ()).await
}
/// Саундтрек к фильму: `null`, если такого нет.
pub async fn soundtrack(st: &AppState, s: &Service, query: &[(&str, &str)]) -> Answer<Option<Soundtrack>> {
    ask(st, s, "ost-lookup", query).await
}
/// Картинка сервиса: Хаб забирает её сам, поэтому сервису не нужно быть видимым из браузера.
pub async fn picture(st: &AppState, s: &Service, url: &str) -> Answer<reqwest::Response> {
    let token = s.token(st).ok_or(Trouble::Denied)?;
    let res = st.bridge.http.get(url).bearer_auth(token).timeout(Duration::from_secs(20)).send().await.map_err(|_| Trouble::Silent)?;
    if res.status().is_success() { Ok(res) } else { Err(Trouble::Missing) }
}

// ─── Опрос: версия, здоровье, диски ───

/// Спрашивает манифест и запоминает, что изменилось.
pub async fn poll(st: &AppState, s: &Service) -> AppResult<()> {
    // Здоровье и диски видит только администратор, поэтому и язык — его
    let lang: Option<String> =
        sqlx::query_scalar("SELECT lang FROM users WHERE role = 'admin' AND disabled_at IS NULL ORDER BY created_at LIMIT 1")
            .fetch_optional(&st.db)
            .await?;
    let m: Manifest = match ask(st, s, "manifest", &[("lang", lang.as_deref().unwrap_or("ru"))]).await {
        Ok(m) => m,
        Err(e) => {
            silent(st, s, &e).await?;
            return Err(AppError::Unavailable("bridge_silent", e.to_string()));
        }
    };
    if m.kind != s.kind() {
        return Err(AppError::Unavailable("other_kind", "по этому адресу отвечает другой сервис".into()));
    }
    let bad = |h: Health| m.health.iter().any(|x| x.state == h);
    let status = if bad(Health::Warn) || bad(Health::Down) { "warn" } else { "ok" };
    let done = sqlx::query(
        "UPDATE services SET manifest = $2, version = $3, health_status = $4, last_seen_at = now()
         WHERE id = $1 AND health_status NOT IN ('stopped', 'installing')",
    )
    .bind(s.id)
    .bind(sqlx::types::Json(&m))
    .bind(&m.version)
    .bind(status)
    .execute(&st.db)
    .await?;
    if done.rows_affected() > 0 && (s.health_status != status || s.version.as_deref() != Some(&m.version)) {
        st.live.send(To::All, What::Services);
    }
    services::address_seen(st, s, &m.public_url).await
}
async fn silent(st: &AppState, s: &Service, why: &Trouble) -> AppResult<()> {
    if matches!(why, Trouble::Missing) {
        // Сервис жив, но его версия старше моста: полки от него не будет, а вход и доступ работают
        let done = sqlx::query(
            "UPDATE services SET health_status = 'warn', last_seen_at = now() WHERE id = $1 AND health_status NOT IN ('stopped', 'installing')",
        );
        done.bind(s.id).execute(&st.db).await?;
        return Ok(());
    }
    // Одна потерянная минута — не поломка: сервис мог просто перезапускаться
    let long = s.last_seen_at.is_none_or(|t| chrono::Utc::now() - t > chrono::TimeDelta::minutes(1));
    if !long || asleep(s) {
        return Ok(());
    }
    if s.health_status != "down" {
        tracing::warn!(service = s.slug, %why, "service is not answering");
        sqlx::query("UPDATE services SET health_status = 'down' WHERE id = $1").bind(s.id).execute(&st.db).await?;
        st.live.send(To::All, What::Services);
    }
    if let Some(seen) = s.last_seen_at.filter(|t| chrono::Utc::now() - *t > chrono::TimeDelta::minutes(DOWN_AFTER_MIN)) {
        // Время последнего ответа в ключе: об одной поломке — одно уведомление
        notify::admins(st, "service.down", s, &[], format!("down:{}:{}", s.id, seen.timestamp())).await?;
    }
    Ok(())
}
pub async fn poll_all(st: &AppState) -> AppResult<()> {
    let services = Service::all(&st.db).await?;
    let polls = services.into_iter().filter(|s| s.daly() && !asleep(s)).map(|s| {
        let st = st.clone();
        async move { poll(&st, &s).await }
    });
    for e in futures_util::future::join_all(polls).await.into_iter().filter_map(Result::err) {
        tracing::debug!(error = %e, "poll");
    }
    Ok(())
}

// ─── Хаб сообщает сервису ───

#[derive(Deserialize)]
pub struct Person {
    service: Uuid,
    person: Uuid,
}
pub async fn tell_person(st: &AppState, p: Person) -> Done {
    let never = |e: AppError| jobs::Trouble::Never(e.to_string());
    let s = Service::find(&st.db, p.service).await.map_err(never)?;
    let role = crate::oidc::service_role(st, p.person, s.id).await.map_err(never)?;
    let user = User::active(&st.db, p.person).await.map_err(never)?;
    let body = wire::Person {
        sub: p.person,
        access: role.is_some(),
        admin: role.as_deref() == Some("admin"),
        max_age_rating: user.as_ref().and_then(|u| u.max_age_rating),
        private_session: user.as_ref().is_some_and(User::private),
    };
    let token = s.token(st).ok_or_else(|| jobs::Trouble::Never("no bridge".into()))?;
    let res = st.bridge.http.post(format!("{}{}/people", s.base(), wire::PATH)).bearer_auth(token).json(&body).send().await;
    match res {
        Ok(r) => match self::body(r).await {
            // Прежняя версия сервиса узнает то же самое при следующем входе человека
            Ok(_) | Err(Trouble::Missing) => Ok(()),
            Err(Trouble::Denied) => Err(jobs::Trouble::Never(Trouble::Denied.to_string())),
            Err(e) => Err(jobs::Trouble::Later(e.to_string(), None)),
        },
        Err(_) => Err(jobs::Trouble::Later(Trouble::Silent.to_string(), None)),
    }
}

// ─── Сервис сообщает Хабу ───

pub async fn presence(State(st): State<AppState>, Caller(s): Caller, Input(p): Input<wire::Presence>) -> AppResult<StatusCode> {
    if crate::oidc::service_role(&st, p.sub, s.id).await?.is_none() {
        return Err(AppError::NotFound);
    }
    let changed = {
        let mut all = st.bridge.doing.lock().unwrap_or_else(|e| e.into_inner());
        let by = all.entry(p.sub).or_default();
        let before = by.get(&s.id).filter(|(at, _)| at.elapsed().as_secs() < PRESENCE_TTL_SECS).map(|(_, d)| d.label.clone());
        let after = p.activity.map(|a| Doing {
            service_id: s.id,
            service: s.kind().slug().into(),
            label: a.label.trim().chars().take(140).collect(),
            app_url: a.app_url.filter(|u| s.app_link(u)),
            room_url: a.room_url.filter(|u| s.owns(u)),
        });
        let label = after.as_ref().map(|d| d.label.clone());
        match after {
            Some(d) => by.insert(s.id, (Instant::now(), d)),
            None => by.remove(&s.id),
        };
        before != label
    };
    if changed {
        auth::seen(&st.db, p.sub).await?;
        for friend in crate::friends::ids(&st, p.sub).await? {
            st.live.one(friend, What::Friends);
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
pub async fn notify(State(st): State<AppState>, Caller(s): Caller, Input(n): Input<Notify>) -> AppResult<Json<Value>> {
    Ok(Json(json!({"sent": notify::from_service(&st, &s, n).await?})))
}
pub async fn changed(State(st): State<AppState>, Caller(s): Caller, Input(c): Input<Changed>) -> AppResult<StatusCode> {
    for part in c.what {
        if part == Part::Manifest {
            poll(&st, &s).await?;
        }
        st.bridge.stale(s.id, part, &c.subs);
    }
    if c.subs.is_empty() {
        st.live.send(To::All, What::Home);
    }
    for sub in c.subs {
        st.live.one(sub, What::Home);
    }
    Ok(StatusCode::NO_CONTENT)
}
pub async fn private(State(st): State<AppState>, Caller(s): Caller, Input(p): Input<wire::Private>) -> AppResult<StatusCode> {
    if crate::oidc::service_role(&st, p.sub, s.id).await?.is_none() {
        return Err(AppError::NotFound);
    }
    let user = User::active(&st.db, p.sub).await?.ok_or(AppError::NotFound)?;
    // Повтор того же не должен бегать по кругу между Хабом и сервисами
    if user.private() != p.on {
        accounts::private(&st, p.sub, p.on.then(|| chrono::Utc::now() + accounts::FOREVER)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
/// Кого из этих людей Хаб знает: по ответу сервис переводит своих людей с прежнего центра входа.
/// Доступ здесь ни при чём: человек без доступа к сервису тоже переезжает, иначе позже у него появился бы второй профиль.
pub async fn known(State(st): State<AppState>, Caller(_): Caller, Input(q): Input<wire::Subs>) -> AppResult<Json<wire::Subs>> {
    if q.subs.len() > wire::SUBS {
        return Err(crate::error::bad("too_many", "слишком много людей за один раз"));
    }
    let subs = sqlx::query_scalar("SELECT id FROM users WHERE id = ANY($1)").bind(&q.subs).fetch_all(&st.db).await?;
    Ok(Json(wire::Subs { subs }))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Address {
    public_url: String,
}
pub async fn address(State(st): State<AppState>, Caller(s): Caller, Input(a): Input<Address>) -> AppResult<StatusCode> {
    if crate::config::origin(&a.public_url).is_none() {
        return Err(crate::error::bad("bad_address", "нужен вид https://cinema.example.com"));
    }
    services::address_seen(&st, &s, &a.public_url).await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OstQuery {
    title_id: String,
    /// Для кого спрашивают. Прежние версии DalyCinema этого не присылают
    sub: Option<Uuid>,
    #[serde(flatten)]
    work: crate::ost::Film,
}
/// Кнопка «Саундтрек в DalyWave» на странице фильма.
pub async fn ost(State(st): State<AppState>, Caller(s): Caller, Query(q): Query<OstQuery>) -> AppResult<Json<Value>> {
    Ok(Json(json!({"soundtrack": crate::ost::for_title(&st, &s, &q.title_id, &q.work, q.sub).await?})))
}
