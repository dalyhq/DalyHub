//! Домашний агент: одно соединение на компьютер, один работающий компьютер на человека.
//!
//! Приложения Daly держат к Хабу WebSocket, а сервисы отдают сюда запросы, которым нужно выйти в интернет из дома.
//! Трафик получает только основной компьютер. Он не на связи — запрос честно отвечает `offline`: молча пустить его через
//! ноутбук в поездке нельзя.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    Json,
    body::Body,
    extract::{
        State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use dalyhub_protocol::{
    agent::{
        self as wire, Ask, CHUNK, Computer, Down, Fault, Fetch, HEAD, Head, MAX_MESSAGE, PING, Ready, Register, Registered, Role, Up,
        close, pack, unpack,
    },
    token as prefix,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::{Admin, Me},
    crypto::{b64, random_token, sha256},
    error::{AppError, AppResult, Input, Path, Query, bad, bearer},
    live::{To, What},
    ratelimit::HOUR,
    services::Caller,
    state::AppState,
};

/// Больше запросов сразу одному компьютеру не отдаём, сколько бы он ни просил
const AT_ONCE: usize = 64;
/// Сколько кусков ответа ждут сервис: медленный сервис придерживает агента, а не копит ответ в памяти
const BUFFER: usize = 16;
const BODY_LIMIT: usize = 16 << 20;
const HELLO: Duration = Duration::from_secs(10);

enum Out {
    Down(Down),
    Body(Bytes),
    Close(u16, &'static str),
}
type Reply = Result<Head, Fault>;
struct Waiting {
    head: Option<oneshot::Sender<Reply>>,
    body: mpsc::Sender<Result<Bytes, Fault>>,
    left: usize,
}

/// Живое соединение одного компьютера.
pub struct Link {
    machine: Uuid,
    owner: Uuid,
    /// Отличает новое соединение от вытесненного того же компьютера
    serial: u32,
    out: mpsc::Sender<Out>,
    waiting: Mutex<HashMap<u32, Waiting>>,
    next: AtomicU32,
    room: Arc<Semaphore>,
    about: Mutex<About>,
    /// Последняя задержка, мс; −1 — ещё не мерили
    ping: AtomicI64,
}
#[derive(Clone, Default)]
struct About {
    host_app: String,
    followers: Vec<String>,
    version: String,
}
#[derive(Default)]
pub struct Agents {
    links: Mutex<HashMap<Uuid, Arc<Link>>>,
    serial: AtomicU32,
}
impl Agents {
    fn get(&self, machine: Uuid) -> Option<Arc<Link>> {
        self.links.lock().unwrap_or_else(|e| e.into_inner()).get(&machine).cloned()
    }
    fn of(&self, owner: Uuid) -> Vec<Arc<Link>> {
        self.links.lock().unwrap_or_else(|e| e.into_inner()).values().filter(|l| l.owner == owner).cloned().collect()
    }
    /// Новое соединение того же компьютера вытесняет прежнее: двух агентов на одном компьютере не бывает.
    fn join(&self, link: &Arc<Link>) -> Option<Arc<Link>> {
        self.links.lock().unwrap_or_else(|e| e.into_inner()).insert(link.machine, link.clone())
    }
    fn leave(&self, link: &Link) -> bool {
        let mut links = self.links.lock().unwrap_or_else(|e| e.into_inner());
        let same = links.get(&link.machine).is_some_and(|l| l.serial == link.serial);
        if same {
            links.remove(&link.machine);
        }
        same
    }
    /// Компьютер отвязали или человека выключили.
    pub fn revoke(&self, machine: Uuid) {
        if let Some(l) = self.get(machine) {
            l.close(close::REVOKED, "revoked");
        }
    }
    pub fn revoke_all(&self, owner: Uuid) {
        for l in self.of(owner) {
            l.close(close::REVOKED, "revoked");
        }
    }
}
impl Link {
    fn close(&self, code: u16, why: &'static str) {
        let _ = self.out.try_send(Out::Close(code, why));
        self.fail_all();
    }
    fn fail_all(&self) {
        for (_, mut w) in self.waiting.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            let fault = || Fault::Broken { cause: "агент отключился".into() };
            match w.head.take() {
                Some(head) => {
                    let _ = head.send(Err(fault()));
                }
                None => {
                    let _ = w.body.try_send(Err(fault()));
                }
            }
        }
    }
    fn drop_request(&self, id: u32) {
        if self.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id).is_some() {
            let _ = self.out.try_send(Out::Down(Down::Stop { id }));
        }
    }
}

// ─── Какой компьютер работает ───

#[derive(FromRow)]
struct Machine {
    id: Uuid,
    owner_user_id: Uuid,
    name: String,
}
async fn primary(db: &PgPool, owner: Uuid) -> AppResult<Option<Machine>> {
    Ok(sqlx::query_as("SELECT id, owner_user_id, name FROM agent_machines WHERE owner_user_id = $1 AND is_preferred_primary")
        .bind(owner)
        .fetch_optional(db)
        .await?)
}
/// Основной компьютер человека; без человека — общий агент сервера.
async fn worker(db: &PgPool, sub: Option<Uuid>) -> AppResult<Option<Uuid>> {
    Ok(match sub {
        Some(sub) => primary(db, sub).await?.map(|m| m.id),
        None => sqlx::query_scalar("SELECT id FROM agent_machines WHERE is_shared_server_agent").fetch_optional(db).await?,
    })
}
/// Роль этого компьютера. Общий агент сервера работает, даже если у хозяина основной — другой.
async fn role(db: &PgPool, machine: Uuid, owner: Uuid) -> AppResult<(Role, Option<String>)> {
    let shared = worker(db, None).await? == Some(machine);
    let main = primary(db, owner).await?;
    Ok(match main {
        _ if shared => (Role::Active, None),
        Some(m) if m.id != machine => (Role::Standby, Some(m.name)),
        _ => (Role::Active, None),
    })
}
async fn tell_roles(st: &AppState, owner: Uuid) -> AppResult<()> {
    for l in st.agents.of(owner) {
        let (role, primary_machine_name) = role(&st.db, l.machine, owner).await?;
        let _ = l.out.try_send(Out::Down(Down::Role { role, primary_machine_name }));
    }
    st.live.one(owner, What::Agent);
    Ok(())
}

// ─── Туннель ───

pub async fn tunnel(State(st): State<AppState>, headers: HeaderMap, ws: WebSocketUpgrade) -> AppResult<Response> {
    let token = bearer(&headers).filter(|t| t.starts_with(prefix::MACHINE)).ok_or(AppError::Unauthorized)?;
    let m: Option<Machine> = sqlx::query_as(
        "SELECT m.id, m.owner_user_id, m.name FROM agent_machines m JOIN users u ON u.id = m.owner_user_id WHERE m.token_hash = $1 AND u.disabled_at IS NULL",
    )
    .bind(&sha256(token)[..])
    .fetch_optional(&st.db)
    .await?;
    let m = m.ok_or(AppError::Unauthorized)?;
    Ok(ws.max_message_size(MAX_MESSAGE).max_frame_size(MAX_MESSAGE).on_upgrade(async move |socket| {
        let id = m.id;
        if let Err(e) = serve(&st, m, socket).await {
            tracing::debug!(machine = %id, error = format!("{e:#}"), "agent tunnel closed");
        }
    }))
}

async fn serve(st: &AppState, m: Machine, mut socket: WebSocket) -> anyhow::Result<()> {
    // Сначала агент представляется
    let hello = tokio::time::timeout(HELLO, socket.recv()).await?;
    let Some(Ok(Message::Text(text))) = hello else { anyhow::bail!("no hello") };
    // Имя из приветствия не берём: человек мог назвать компьютер в Хабе по-своему
    let Ok(Up::Hello { protocol, version, host_app, followers, name: _, os, home_network, this_computer, at_once }) =
        serde_json::from_str(&text)
    else {
        anyhow::bail!("the first message is not hello")
    };
    if protocol < wire::VERSION {
        let _ = socket.send(Message::Close(Some(CloseFrame { code: close::OLD_AGENT, reason: "old agent".into() }))).await;
        return Ok(());
    }
    sqlx::query(
        "UPDATE agent_machines SET os = COALESCE(NULLIF($2, ''), os), host_app = $3, allow_home_network = $4, allow_this_computer = $5,
             last_connected_at = now() WHERE id = $1",
    )
    .bind(m.id)
    .bind(short(&os))
    .bind(short(&host_app))
    .bind(home_network)
    .bind(this_computer)
    .execute(&st.db)
    .await?;
    let (out, mut outbox) = mpsc::channel::<Out>(256);
    let link = Arc::new(Link {
        machine: m.id,
        owner: m.owner_user_id,
        serial: st.agents.serial.fetch_add(1, Ordering::Relaxed),
        out,
        waiting: Mutex::default(),
        next: AtomicU32::new(1),
        room: Arc::new(Semaphore::new(at_once.clamp(1, AT_ONCE))),
        about: Mutex::new(About { host_app: short(&host_app), followers, version: short(&version) }),
        ping: AtomicI64::new(-1),
    });
    if let Some(old) = st.agents.join(&link) {
        old.close(close::REPLACED, "replaced");
    }
    let (role, primary_machine_name) = role(&st.db, m.id, m.owner_user_id).await?;
    let welcome = Down::Welcome { protocol: wire::VERSION, machine_id: m.id, role, primary_machine_name };
    socket.send(Message::Text(serde_json::to_string(&welcome)?.into())).await?;
    st.live.one(m.owner_user_id, What::Agent);

    let (mut tx, mut rx) = socket.split();
    let mut clock = tokio::time::interval(PING);
    let (mut heard, mut sent_at) = (Instant::now(), Instant::now());
    let result: anyhow::Result<()> = async {
        loop {
            tokio::select! {
                message = outbox.recv() => match message {
                    Some(Out::Down(d)) => tx.send(Message::Text(serde_json::to_string(&d)?.into())).await?,
                    Some(Out::Body(b)) => tx.send(Message::Binary(b)).await?,
                    Some(Out::Close(code, reason)) => {
                        let _ = tx.send(Message::Close(Some(CloseFrame { code, reason: reason.into() }))).await;
                        return Ok(());
                    }
                    None => return Ok(()),
                },
                message = rx.next() => {
                    let Some(message) = message else { return Ok(()) };
                    heard = Instant::now();
                    match message? {
                        Message::Text(t) => said(st, &link, serde_json::from_str(&t).unwrap_or(Up::Other)).await?,
                        Message::Binary(b) => chunk(&link, b).await,
                        Message::Pong(_) => {
                            let first = link.ping.swap(sent_at.elapsed().as_millis() as i64, Ordering::Relaxed) < 0;
                            if first {
                                st.live.one(link.owner, What::Agent);
                            }
                        }
                        Message::Close(_) => return Ok(()),
                        Message::Ping(_) => {}
                    }
                }
                _ = clock.tick() => {
                    anyhow::ensure!(heard.elapsed() < PING * 3, "the agent is silent");
                    sent_at = Instant::now();
                    tx.send(Message::Ping(Bytes::new())).await?;
                }
            }
        }
    }
    .await;
    link.fail_all();
    if st.agents.leave(&link) {
        sqlx::query("UPDATE agent_machines SET last_connected_at = now() WHERE id = $1").bind(link.machine).execute(&st.db).await?;
        st.live.one(link.owner, What::Agent);
    }
    result
}
fn short(s: &str) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(80).collect()
}
async fn said(st: &AppState, link: &Link, up: Up) -> AppResult<()> {
    match up {
        Up::Update { followers, home_network, this_computer } => {
            link.about.lock().unwrap_or_else(|e| e.into_inner()).followers = followers;
            sqlx::query("UPDATE agent_machines SET allow_home_network = $2, allow_this_computer = $3 WHERE id = $1")
                .bind(link.machine)
                .bind(home_network)
                .bind(this_computer)
                .execute(&st.db)
                .await?;
            st.live.one(link.owner, What::Agent);
        }
        Up::Head { id, status, headers } => {
            let head = link.waiting.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&id).and_then(|w| w.head.take());
            if let Some(tx) = head
                && tx.send(Ok(Head { status, headers })).is_err()
            {
                link.drop_request(id);
            }
        }
        // Отправитель тела закрывается вместе с записью: сервис видит конец ответа
        Up::End { id } => drop(link.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id)),
        Up::Fault { id, fault } => {
            let gone = link.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            if let Some(mut w) = gone {
                match w.head.take() {
                    Some(tx) => {
                        let _ = tx.send(Err(fault));
                    }
                    None => {
                        let _ = w.body.send(Err(fault)).await;
                    }
                }
            }
        }
        Up::Hello { .. } | Up::Other => {}
    }
    Ok(())
}
async fn chunk(link: &Link, frame: Bytes) {
    let Some((id, data)) = unpack(frame) else { return };
    let (tx, fits) = {
        let mut all = link.waiting.lock().unwrap_or_else(|e| e.into_inner());
        let Some(w) = all.get_mut(&id) else { return };
        let left = w.left.checked_sub(data.len());
        w.left = left.unwrap_or(0);
        (w.body.clone(), left.is_some())
    };
    let sent = tx.send(if fits { Ok(data) } else { Err(Fault::TooBig) }).await;
    // Сервису больше не нужно или ответ разросся: агент перестаёт качать
    if !fits || sent.is_err() {
        link.drop_request(id);
    }
}

// ─── Запрос сервиса через агента ───

/// Пока жив, запрос идёт; брошенный — отменяется у агента.
struct Running {
    link: Arc<Link>,
    id: u32,
    _room: OwnedSemaphorePermit,
}
impl Drop for Running {
    fn drop(&mut self) {
        self.link.drop_request(self.id);
    }
}
async fn run(
    st: &AppState,
    sub: Option<Uuid>,
    mut ask: Ask,
    body: Option<Vec<u8>>,
) -> AppResult<Result<(Head, Running, mpsc::Receiver<Result<Bytes, Fault>>), Fault>> {
    let Some(link) = worker(&st.db, sub).await?.and_then(|m| st.agents.get(m)) else { return Ok(Err(Fault::Offline)) };
    let limit = Duration::from_millis(ask.left_ms.clamp(500, 300_000));
    let start = Instant::now();
    let Ok(Ok(room)) = tokio::time::timeout(limit, link.room.clone().acquire_owned()).await else { return Ok(Err(Fault::Busy)) };
    let id = link.next.fetch_add(1, Ordering::Relaxed);
    let (head_tx, head_rx) = oneshot::channel();
    let (body_tx, body_rx) = mpsc::channel(BUFFER);
    let left = ask.max;
    link.waiting.lock().unwrap_or_else(|e| e.into_inner()).insert(id, Waiting { head: Some(head_tx), body: body_tx, left });
    let running = Running { link: link.clone(), id, _room: room };
    ask.id = id;
    ask.body = body.as_ref().map(Vec::len);
    ask.left_ms = limit.saturating_sub(start.elapsed()).as_millis() as u64;
    let gone = || Fault::Broken { cause: "агент отключился".into() };
    if link.out.send(Out::Down(Down::Ask(ask))).await.is_err() {
        return Ok(Err(gone()));
    }
    for part in body.iter().flat_map(|b| b.chunks(CHUNK)) {
        if link.out.send(Out::Body(pack(id, part))).await.is_err() {
            return Ok(Err(gone()));
        }
    }
    Ok(match tokio::time::timeout(limit.saturating_sub(start.elapsed()), head_rx).await {
        Err(_) => Err(Fault::Late),
        Ok(Err(_)) => Err(gone()),
        Ok(Ok(Err(fault))) => Err(fault),
        Ok(Ok(Ok(head))) => Ok((head, running, body_rx)),
    })
}

/// `POST /api/bridge/agent/fetch`
pub async fn fetch(State(st): State<AppState>, Caller(s): Caller, Input(f): Input<Fetch>) -> AppResult<Response> {
    if let Some(sub) = f.sub
        && crate::oidc::service_role(&st, sub, s.id).await?.is_none()
    {
        return Err(AppError::NotFound);
    }
    let body = f.body.as_deref().map(|b| STANDARD.decode(b)).transpose().map_err(|_| bad("bad_body", "тело запроса — в base64"))?;
    let url_ok = url::Url::parse(&f.ask.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
    if !url_ok || body.as_ref().is_some_and(|b| b.len() > BODY_LIMIT) {
        return Err(bad("bad_request", "неверный адрес или слишком большое тело"));
    }
    let mut ask = f.ask;
    ask.source = format!("{}: {}", s.title, ask.source);
    match run(&st, f.sub, ask, body).await? {
        Err(fault) => {
            let message = "домашний агент не выполнил запрос";
            Ok((StatusCode::BAD_GATEWAY, Json(json!({"error": {"code": "agent_failed", "message": message}, "fault": fault})))
                .into_response())
        }
        Ok((head, running, rx)) => {
            let stream = futures_util::stream::unfold((running, rx), async |(running, mut rx)| {
                let part = rx.recv().await?;
                let part = part.map_err(|f| std::io::Error::other(serde_json::to_string(&f).unwrap_or_default()));
                Some((part, (running, rx)))
            });
            // Сжатие спрашивает и после конца, а `unfold` на это паникует
            let stream = stream.fuse();
            let head = b64(serde_json::to_vec(&head)?);
            Ok(([(HEAD, head), (header::CONTENT_TYPE.as_str(), "application/octet-stream".into())], Body::from_stream(stream))
                .into_response())
        }
    }
}

#[derive(Deserialize)]
pub struct Whose {
    sub: Option<Uuid>,
}
/// `GET /api/bridge/agent/status`
pub async fn status(State(st): State<AppState>, Caller(s): Caller, Query(q): Query<Whose>) -> AppResult<Json<Ready>> {
    let look = async |sub: Option<Uuid>| -> AppResult<Option<Computer>> {
        let Some(id) = worker(&st.db, sub).await? else { return Ok(None) };
        let row: Option<(String, bool)> =
            sqlx::query_as("SELECT name, allow_home_network FROM agent_machines WHERE id = $1").bind(id).fetch_optional(&st.db).await?;
        Ok(row.map(|(name, home_network)| Computer { name, online: st.agents.get(id).is_some(), home_network }))
    };
    let own = match q.sub {
        Some(sub) if crate::oidc::service_role(&st, sub, s.id).await?.is_some() => look(Some(sub)).await?,
        _ => None,
    };
    Ok(Json(Ready { own, shared: look(None).await? }))
}

// ─── Компьютеры ───

async fn register(st: &AppState, owner: Uuid, r: Register) -> AppResult<Registered> {
    let (name, os, fingerprint) = (short(&r.name), short(&r.os), r.fingerprint.trim().to_string());
    if name.is_empty() || os.is_empty() || !(8..=200).contains(&fingerprint.len()) {
        return Err(bad("bad_machine", "нужны имя, система и постоянный номер компьютера"));
    }
    let token = format!("{}{}", prefix::MACHINE, random_token()?);
    let mut tx = st.db.begin().await?;
    let admin: bool =
        sqlx::query_scalar("SELECT role = 'admin' FROM users WHERE id = $1 FOR UPDATE").bind(owner).fetch_one(&mut *tx).await?;
    // Первый компьютер сразу основной, а первый компьютер администратора ещё и общий: иначе агента пришлось бы включать дважды
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO agent_machines (owner_user_id, machine_fingerprint, name, os, token_hash, is_preferred_primary, is_shared_server_agent)
         VALUES ($1, $2, $3, $4, $5, NOT EXISTS (SELECT 1 FROM agent_machines WHERE owner_user_id = $1 AND is_preferred_primary),
                 $6 AND NOT EXISTS (SELECT 1 FROM agent_machines WHERE is_shared_server_agent))
         ON CONFLICT (owner_user_id, machine_fingerprint) DO UPDATE SET name = $3, os = $4, token_hash = $5 RETURNING id",
    )
    .bind(owner)
    .bind(fingerprint)
    .bind(name)
    .bind(os)
    .bind(&sha256(&token)[..])
    .bind(admin)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    // Прежний токен этого компьютера больше не действует
    st.agents.revoke(id);
    st.live.one(owner, What::Agent);
    let ws = st.config.public_url.replacen("http", "ws", 1);
    Ok(Registered { machine_id: id, token, hub_url: st.config.public_url.clone(), tunnel_url: format!("{ws}{}", wire::PATH) })
}
pub async fn add(State(st): State<AppState>, me: Me, Input(r): Input<Register>) -> AppResult<(StatusCode, Json<Registered>)> {
    st.limiter.check("machine", me.user.id, 30, HOUR)?;
    Ok((StatusCode::CREATED, Json(register(&st, me.user.id, r).await?)))
}
/// То же из приложения, где вошли в сервис, а не в Хаб.
pub async fn add_from_service(
    State(st): State<AppState>,
    Caller(s): Caller,
    Input(r): Input<Register>,
) -> AppResult<(StatusCode, Json<Registered>)> {
    let sub = r.sub.ok_or_else(|| bad("no_sub", "нужно сказать, чей это компьютер"))?;
    if crate::oidc::service_role(&st, sub, s.id).await?.is_none() {
        return Err(AppError::NotFound);
    }
    st.limiter.check("machine", sub, 30, HOUR)?;
    Ok((StatusCode::CREATED, Json(register(&st, sub, r).await?)))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MachineInfo {
    pub id: Uuid,
    pub name: String,
    pub os: String,
    pub primary: bool,
    /// Через него идут и фоновые задачи сервера
    pub shared: bool,
    pub online: bool,
    pub ping_ms: Option<i64>,
    /// Приложение, внутри которого агент сейчас живёт
    pub host_app: Option<String>,
    pub followers: Vec<String>,
    pub version: Option<String>,
    pub home_network: bool,
    pub this_computer: bool,
    pub last_connected_at: Option<DateTime<Utc>>,
}
#[derive(FromRow)]
struct MachineRow {
    id: Uuid,
    name: String,
    os: String,
    is_preferred_primary: bool,
    is_shared_server_agent: bool,
    host_app: Option<String>,
    allow_home_network: bool,
    allow_this_computer: bool,
    last_connected_at: Option<DateTime<Utc>>,
}
pub async fn list(State(st): State<AppState>, me: Me) -> AppResult<Json<Value>> {
    let rows: Vec<MachineRow> = sqlx::query_as(
        "SELECT id, name, os, is_preferred_primary, is_shared_server_agent, host_app, allow_home_network, allow_this_computer, last_connected_at
         FROM agent_machines WHERE owner_user_id = $1 ORDER BY is_preferred_primary DESC, last_connected_at DESC NULLS LAST, id",
    )
    .bind(me.user.id)
    .fetch_all(&st.db)
    .await?;
    let info = |m: MachineRow| {
        let link = st.agents.get(m.id);
        let about = link.as_ref().map(|l| l.about.lock().unwrap_or_else(|e| e.into_inner()).clone());
        MachineInfo {
            id: m.id,
            name: m.name,
            os: m.os,
            primary: m.is_preferred_primary,
            shared: m.is_shared_server_agent,
            online: link.is_some(),
            ping_ms: link.map(|l| l.ping.load(Ordering::Relaxed)).filter(|p| *p >= 0),
            host_app: about.as_ref().map(|a| a.host_app.clone()).or(m.host_app).filter(|a| !a.is_empty()),
            followers: about.as_ref().map(|a| a.followers.clone()).unwrap_or_default(),
            version: about.map(|a| a.version),
            home_network: m.allow_home_network,
            this_computer: m.allow_this_computer,
            last_connected_at: m.last_connected_at,
        }
    };
    let machines: Vec<MachineInfo> = rows.into_iter().map(info).collect();
    // Общий агент может быть и у другого администратора
    let shared: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT m.id, m.name, u.display_name FROM agent_machines m JOIN users u ON u.id = m.owner_user_id WHERE m.is_shared_server_agent",
    )
    .fetch_optional(&st.db)
    .await?;
    let shared = shared
        .filter(|_| me.user.admin())
        .map(|(id, name, owner)| json!({"id": id, "name": name, "owner": owner, "online": st.agents.get(id).is_some()}));
    Ok(Json(json!({"machines": machines, "shared": shared})))
}
/// Меняет работающий компьютер. Прежний сразу переходит в ожидание.
pub async fn make_primary(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let mut tx = st.db.begin().await?;
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE").bind(me.user.id).execute(&mut *tx).await?;
    sqlx::query("UPDATE agent_machines SET is_preferred_primary = false WHERE owner_user_id = $1 AND is_preferred_primary")
        .bind(me.user.id)
        .execute(&mut *tx)
        .await?;
    let done = sqlx::query("UPDATE agent_machines SET is_preferred_primary = true WHERE id = $1 AND owner_user_id = $2")
        .bind(id)
        .bind(me.user.id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    // Общий агент следует за основным компьютером того же администратора
    sqlx::query("UPDATE agent_machines SET is_shared_server_agent = false WHERE owner_user_id = $1 AND is_shared_server_agent")
        .bind(me.user.id)
        .execute(&mut *tx)
        .await?;
    if me.user.admin() {
        sqlx::query("UPDATE agent_machines SET is_shared_server_agent = true WHERE id = $1 AND NOT EXISTS (SELECT 1 FROM agent_machines WHERE is_shared_server_agent)")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    tell_roles(&st, me.user.id).await?;
    st.live.send(To::Admins, What::Agent);
    Ok(StatusCode::NO_CONTENT)
}
/// Через этот компьютер пойдут фоновые задачи сервера: у них нет своего человека.
pub async fn make_shared(State(st): State<AppState>, me: Admin, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let mut tx = st.db.begin().await?;
    let before: Vec<Uuid> =
        sqlx::query_scalar("UPDATE agent_machines SET is_shared_server_agent = false WHERE is_shared_server_agent RETURNING owner_user_id")
            .fetch_all(&mut *tx)
            .await?;
    let done = sqlx::query("UPDATE agent_machines SET is_shared_server_agent = true WHERE id = $1 AND owner_user_id = $2")
        .bind(id)
        .bind(me.0.user.id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    for owner in before {
        tell_roles(&st, owner).await?;
    }
    tell_roles(&st, me.0.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize, ToSchema)]
pub struct Rename {
    pub name: String,
}
pub async fn rename(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>, Input(r): Input<Rename>) -> AppResult<StatusCode> {
    let name = crate::accounts::clean_name(&r.name)?;
    let done = sqlx::query("UPDATE agent_machines SET name = $3 WHERE id = $1 AND owner_user_id = $2")
        .bind(id)
        .bind(me.user.id)
        .bind(name)
        .execute(&st.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tell_roles(&st, me.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Отвязанный компьютер отключается сразу. Был основным — им станет тот, кто подключался последним.
pub async fn remove(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let mut tx = st.db.begin().await?;
    let gone: Option<bool> =
        sqlx::query_scalar("DELETE FROM agent_machines WHERE id = $1 AND owner_user_id = $2 RETURNING is_preferred_primary")
            .bind(id)
            .bind(me.user.id)
            .fetch_optional(&mut *tx)
            .await?;
    if gone.ok_or(AppError::NotFound)? {
        sqlx::query(
            "UPDATE agent_machines SET is_preferred_primary = true
             WHERE id = (SELECT id FROM agent_machines WHERE owner_user_id = $1 ORDER BY last_connected_at DESC NULLS LAST, id LIMIT 1)",
        )
        .bind(me.user.id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    st.agents.revoke(id);
    tell_roles(&st, me.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
