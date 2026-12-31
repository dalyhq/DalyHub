//! Сервисы, которые Хаб поставил сам: установка, обновление, перезапуск и копии.

use std::path::PathBuf;

use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, TimeDelta, Timelike, Utc};
use dalyhub_docker::{Engine, Stack, Step, Traefik, env, stack};
use dalyhub_protocol::Kind;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::types::Json as Db;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::{home_name, set_setting},
    auth::Admin,
    config::{DockerConfig, origin},
    crypto::random_code,
    error::{AppError, AppResult, Input, Path, bad},
    jobs::{self, Done, Trouble},
    live::{To, What},
    notify,
    services::{self, NewService, Service, ServiceInfo, Task},
    state::AppState,
    updates,
};

pub type Spec = dalyhub_docker::Install;

pub struct Docker(DockerConfig);
impl Docker {
    pub fn new(config: &DockerConfig) -> Self {
        Self(config.clone())
    }
    pub fn enabled(&self) -> bool {
        self.0.enabled
    }
    /// Соединяется заново каждый раз: Docker могли перезапустить.
    async fn engine(&self) -> AppResult<Engine> {
        if !self.0.enabled {
            return Err(AppError::Unavailable(
                "docker_off",
                "Хабу не дали доступ к Docker: DALYHUB_DOCKER=true и сокет в его контейнере".into(),
            ));
        }
        let traefik = self.0.traefik.clone().map(|(network, resolver)| Traefik { network, resolver });
        Ok(Engine::connect(self.0.socket.as_deref(), self.0.network.clone(), traefik).await?)
    }
}
fn dir(st: &AppState) -> PathBuf {
    st.config.data_dir.join("services")
}
fn backups(st: &AppState, slug: &str) -> PathBuf {
    st.config.data_dir.join("backups").join(slug)
}
fn read_stack(st: &AppState, s: &Service) -> AppResult<Stack> {
    let spec = &s.docker_spec.as_ref().ok_or_else(|| bad("not_managed", "этот сервис поставил не Хаб"))?.0;
    let env = env::read(&env::path(&dir(st), &s.slug))
        .map_err(|e| AppError::Unavailable("no_env", format!("файл настроек сервиса не читается: {e}")))?;
    Stack::new(spec, &env).ok_or_else(|| bad("not_released", "этот сервис ещё не вышел"))
}

// ─── Установка ───

/// Что предложить в форме: работает ли Docker, какая папка и какие порты свободны.
pub async fn about(State(st): State<AppState>, _: Admin) -> AppResult<Json<Value>> {
    let trouble = able(&st).await.err().map(|e| json!({"code": e.code(), "message": e.to_string()}));
    let url = url::Url::parse(&st.config.public_url).map_err(anyhow::Error::from)?;
    let host = url.host_str().unwrap_or_default();
    // hub.lesnaya.example → lesnaya.example: адреса сервисов обычно рядом. Без https домена, скорее всего, нет вовсе
    let near = host.split_once('.').map(|(_, d)| d).filter(|d| d.contains('.')).unwrap_or(host);
    let domain = (url.scheme() == "https").then_some(near);
    Ok(Json(json!({"ready": trouble.is_none(), "trouble": trouble, "mediaDir": st.docker.0.media_dir, "domain": domain, "host": host})))
}
/// Получится ли поставить сервис. Для контейнера `localhost` — он сам: до Хаба по такому адресу он не дойдёт и никого не впустит.
async fn able(st: &AppState) -> AppResult<()> {
    if !alone(&st.config.public_url) {
        return st.docker.engine().await.map(|_| ());
    }
    Err(bad("local_address", "Хаб открыт как localhost: сервисы из контейнеров его не увидят"))
}
fn alone(url: &str) -> bool {
    match url::Url::parse(url).ok().as_ref().and_then(url::Url::host) {
        Some(url::Host::Domain(d)) => d == "localhost" || d.ends_with(".localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => true,
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    #[schema(value_type = String)]
    pub kind: Kind,
    /// Адрес для людей. Спрашивается один раз и записывается в `.env` сервиса
    pub public_url: String,
    /// Папка с фильмами или музыкой на этом сервере
    pub media_dir: String,
    pub port: Option<u16>,
    /// Анализ звука DalyWave: полтора гигабайта памяти
    pub analysis: Option<bool>,
}
pub async fn install(State(st): State<AppState>, _: Admin, Input(i): Input<Install>) -> AppResult<(StatusCode, Json<Value>)> {
    if !i.kind.is_daly() {
        return Err(bad("bad_kind", "ставить можно только сервисы Daly"));
    }
    let url = origin(&i.public_url).ok_or_else(|| bad("bad_address", "адрес — вида https://cinema.example.com"))?;
    let folder = i.media_dir.trim().to_string();
    if !folder.starts_with('/') || folder.contains(['\0', '\n', ':']) || folder.split('/').any(|p| p == "..") || folder == "/" {
        return Err(bad("bad_folder", "нужен полный путь к папке, например /srv/media"));
    }
    if i.kind == Kind::Photos {
        let wish = json!({"publicUrl": url, "mediaDir": folder, "at": Utc::now()});
        set_setting(&mut *st.db.acquire().await?, "slot:photos", &wish).await?;
        st.live.send(To::Admins, What::Services);
        return Ok((StatusCode::ACCEPTED, Json(json!({"slot": true}))));
    }
    // Docker проверяем до записи: сервис, который негде ставить, в списке не нужен
    able(&st).await?;
    let id = prepare(&st, i.kind, &url, &folder, i.port, i.analysis.unwrap_or(true)).await?;
    Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}
async fn prepare(st: &AppState, kind: Kind, url: &str, folder: &str, port: Option<u16>, analysis: bool) -> AppResult<Uuid> {
    let home = home_name(&st.db).await?.unwrap_or_else(|| "DalyHub".into());
    let mut tx = st.db.begin().await?;
    if sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM services WHERE public_url = $1)").bind(url).fetch_one(&mut *tx).await? {
        return Err(AppError::Conflict("address_taken", "по этому адресу уже есть сервис".into()));
    }
    let (id, slug) =
        services::insert(&mut tx, &NewService { kind, mode: "managed", title: kind.title(), public_url: url, health: "installing" })
            .await?;
    let taken: Vec<i32> =
        sqlx::query_scalar("SELECT (docker_spec->>'port')::int FROM services WHERE docker_spec IS NOT NULL").fetch_all(&mut *tx).await?;
    let first = if kind == Kind::Cinema { 8500 } else { 8400 };
    let port = match port.or_else(|| own_port(url)) {
        Some(p) if p < 1024 || taken.contains(&p.into()) => return Err(bad("bad_port", "порт занят или меньше 1024")),
        Some(p) => p,
        None => (first..first + 100).find(|p| !taken.contains(&i32::from(*p))).unwrap_or(first),
    };
    let spec = Spec {
        kind,
        slug: slug.clone(),
        public_url: url.into(),
        media_dir: folder.into(),
        port,
        tag: "latest".into(),
        owner: "1000:1000".into(),
        analysis,
    };
    let redirects = stack::redirect_uris(kind, url);
    let keys = services::issue_keys(st, &mut tx, id, kind, kind.title(), url, &redirects).await?;
    let links = dalyhub_docker::Links {
        issuer: st.config.public_url.clone(),
        client_id: keys.client_id,
        client_secret: keys.client_secret,
        hub_name: home,
        bridge_token: keys.bridge_token,
    };
    // Настройки прошлой установки не затираем: там пароль базы, которая могла остаться в томе
    let file = env::path(&dir(st), &slug);
    let old = env::read(&file).unwrap_or_default();
    // Отказ генератора — поломка окружения, а не повод выдать слабый пароль
    random_code(b"ab", 1)?;
    let random = |letters: &[u8], n| random_code(letters, n).unwrap_or_default();
    let keep = |k: &str| old.iter().any(|(o, _)| o == k) && (k == "POSTGRES_PASSWORD" || k.ends_with("_SECRET_KEY"));
    let fresh: Vec<(String, String)> = stack::first_env(&spec, &links, random).into_iter().filter(|(k, _)| !keep(k)).collect();
    env::write(&file, &fresh).map_err(|e| AppError::Unavailable("no_env", format!("не записался файл настроек: {e}")))?;
    let task = Task { kind: "install".into(), started_at: Some(Utc::now()), ..Task::default() };
    sqlx::query("UPDATE services SET docker_spec = $2, task = $3 WHERE id = $1")
        .bind(id)
        .bind(Db(&spec))
        .bind(Db(task))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    enqueue(st, id, "install").await?;
    Ok(id)
}
/// Порт из адреса вида `http://192.168.1.10:8500`: люди придут прямо на него, поэтому другой не подойдёт.
fn own_port(url: &str) -> Option<u16> {
    url::Url::parse(url).ok().filter(|u| u.scheme() == "http").and_then(|u| u.port())
}
async fn enqueue(st: &AppState, id: Uuid, action: &str) -> AppResult<()> {
    let job = jobs::NewJob::new("service", json!({"service": id, "action": action})).key(format!("service:{id}")).tries(1);
    jobs::add(&st.db, job).await?;
    st.live.send(To::Admins, What::Services);
    Ok(())
}

/// Кнопки на карточке: `install` (повторить), `update`, `restart`, `backup`.
pub async fn act(State(st): State<AppState>, _: Admin, Path((id, action)): Path<(Uuid, String)>) -> AppResult<Json<ServiceInfo>> {
    if !["install", "update", "restart", "backup", "start", "stop"].contains(&action.as_str()) {
        return Err(AppError::NotFound);
    }
    let mut tx = st.db.begin().await?;
    let (mode, task): (String, Option<Db<Task>>) =
        sqlx::query_as("SELECT mode, task FROM services WHERE id = $1 FOR UPDATE").bind(id).fetch_one(&mut *tx).await?;
    if mode != "managed" {
        return Err(bad("not_managed", "этот сервис поставил не Хаб: сделайте это на том сервере, где он работает"));
    }
    if task.is_some_and(|t| !t.0.done && t.0.error.is_none()) {
        return Err(AppError::Conflict("busy", "сервис уже занят: дождитесь конца".into()));
    }
    let task = Task { kind: action.clone(), started_at: Some(Utc::now()), ..Task::default() };
    sqlx::query("UPDATE services SET task = $2 WHERE id = $1").bind(id).bind(Db(task)).execute(&mut *tx).await?;
    tx.commit().await?;
    enqueue(&st, id, &action).await?;
    Ok(Json(services::info(&st, &Service::find(&st.db, id).await?).await?))
}
/// Что сейчас с контейнерами: спрашивается, когда карточку раскрыли.
pub async fn containers(State(st): State<AppState>, _: Admin, Path(id): Path<Uuid>) -> AppResult<Json<dalyhub_docker::Status>> {
    let s = Service::find(&st.db, id).await?;
    let stack = read_stack(&st, &s)?;
    Ok(Json(st.docker.engine().await?.status(&stack).await?))
}

// ─── Работа ───

#[derive(Deserialize)]
pub struct Work {
    service: Uuid,
    action: String,
}
pub async fn work(st: &AppState, w: Work) -> Done {
    let never = |e: AppError| Trouble::Never(e.to_string());
    let s = Service::find(&st.db, w.service).await.map_err(never)?;
    let result = perform(st, &s, &w.action).await;
    let error = result.as_ref().err();
    if let Some(e) = error {
        tracing::warn!(service = s.slug, action = w.action, error = %e, "service task failed");
    }
    let task = Task {
        kind: w.action.clone(),
        step: None,
        error: error.map(|e| e.code().into()),
        message: error.map(ToString::to_string),
        started_at: s.task.as_ref().and_then(|t| t.0.started_at),
        done: error.is_none(),
    };
    sqlx::query("UPDATE services SET task = $2 WHERE id = $1").bind(s.id).bind(Db(&task)).execute(&st.db).await?;
    if w.action == "update" {
        let (what, version) = match error {
            None => ("service.updated", Service::find(&st.db, s.id).await.map_err(never)?.version.unwrap_or_default()),
            Some(_) => ("service.failed", String::new()),
        };
        notify::admins(st, what, &s, &[("version", &version)], format!("{what}:{}:{}", s.id, Utc::now().timestamp()))
            .await
            .map_err(never)?;
    }
    st.live.send(To::All, What::Services);
    st.live.send(To::All, What::Home);
    result.map_err(never)
}
/// Шаг виден на странице сразу, а записать его можно и чуть позже.
fn steps(st: AppState, id: Uuid, kind: String) -> impl Fn(Step) + Send + Clone + 'static {
    move |step: Step| {
        let (st, kind, step) = (st.clone(), kind.clone(), json!(step).as_str().map(str::to_string));
        tokio::spawn(async move {
            let done = sqlx::query(
                "UPDATE services SET task = task || jsonb_build_object('step', $2::text) WHERE id = $1 AND task->>'kind' = $3 AND NOT (task->>'done')::boolean",
            );
            let _ = done.bind(id).bind(step).bind(kind).execute(&st.db).await;
            st.live.send(To::Admins, What::Services);
        });
    }
}
async fn perform(st: &AppState, s: &Service, action: &str) -> AppResult<()> {
    let engine = st.docker.engine().await?;
    let stack = read_stack(st, s)?;
    let on = steps(st.clone(), s.id, action.to_string());
    match action {
        "install" => {
            let stack = install_on_free_port(st, s, &engine, stack, on).await?;
            sqlx::query("UPDATE services SET internal_url = $2, health_status = 'ok', last_seen_at = now() WHERE id = $1")
                .bind(s.id)
                .bind(stack.internal_url(engine.inside()))
                .execute(&st.db)
                .await?;
            settle(st, s.id).await?;
        }
        "update" => {
            let file = backups(st, &s.slug).join(format!(
                "{}-before-{}.dump",
                Utc::now().format("%Y%m%d-%H%M%S"),
                s.latest_version.as_deref().unwrap_or("update")
            ));
            engine.update(&stack, &file, on).await?;
            keep_backup(st, s.id, &file).await?;
            settle(st, s.id).await?;
        }
        "restart" => {
            on(Step::Restart);
            engine.restart(&stack).await?;
            set_health(st, s.id, "ok").await?;
            settle(st, s.id).await?;
        }
        "start" => {
            engine.start(&stack).await?;
            set_health(st, s.id, "ok").await?;
            settle(st, s.id).await?;
        }
        "stop" => {
            engine.stop(&stack).await?;
            set_health(st, s.id, "stopped").await?;
        }
        _ => {
            on(Step::Backup);
            let file = backups(st, &s.slug).join(format!("{}.dump", Utc::now().format("%Y%m%d-%H%M%S")));
            engine.dump(&stack, &file).await?;
            keep_backup(st, s.id, &file).await?;
        }
    }
    Ok(())
}
/// На сервере может работать и то, о чём Хаб не знает. Порт выбирал он сам, поэтому сам же возьмёт следующий.
async fn install_on_free_port(
    st: &AppState,
    s: &Service,
    engine: &dalyhub_docker::Engine,
    mut stack: Stack,
    on: impl Fn(Step) + Send + Clone + 'static,
) -> AppResult<Stack> {
    for _ in 0..20 {
        match engine.install(&stack, on.clone()).await {
            Err(dalyhub_docker::Trouble::PortTaken(port)) if own_port(&s.public_url).is_none() && port < u16::MAX => {
                stack.port = sqlx::query_scalar::<_, i32>(
                    "SELECT p FROM generate_series($2::int + 1, 65535) p
                     WHERE p NOT IN (SELECT (docker_spec->>'port')::int FROM services WHERE docker_spec IS NOT NULL AND id <> $1) LIMIT 1",
                )
                .bind(s.id)
                .bind(i32::from(port))
                .fetch_one(&st.db)
                .await?
                .try_into()
                .map_err(anyhow::Error::from)?;
                sqlx::query("UPDATE services SET docker_spec = jsonb_set(docker_spec, '{port}', to_jsonb($2::int)) WHERE id = $1")
                    .bind(s.id)
                    .bind(i32::from(stack.port))
                    .execute(&st.db)
                    .await?;
            }
            done => return Ok(done.map(|()| stack)?),
        }
    }
    Err(dalyhub_docker::Trouble::PortTaken(stack.port).into())
}
async fn set_health(st: &AppState, id: Uuid, status: &str) -> AppResult<()> {
    sqlx::query("UPDATE services SET health_status = $2 WHERE id = $1").bind(id).bind(status).execute(&st.db).await?;
    Ok(())
}
/// Сервис только что запустился: узнать версию и рассказать ему о людях.
async fn settle(st: &AppState, id: Uuid) -> AppResult<()> {
    st.bridge.forget(id);
    let s = Service::find(&st.db, id).await?;
    if let Err(e) = crate::bridge::poll(st, &s).await {
        tracing::info!(service = s.slug, error = %e, "the bridge is not answering yet");
    }
    Ok(())
}
async fn keep_backup(st: &AppState, id: Uuid, file: &std::path::Path) -> AppResult<()> {
    let size = tokio::fs::metadata(file).await.map_err(anyhow::Error::from)?.len();
    sqlx::query("UPDATE services SET last_backup_at = now(), last_backup_bytes = $2 WHERE id = $1")
        .bind(id)
        .bind(size as i64)
        .execute(&st.db)
        .await?;
    Ok(())
}
/// Убирает контейнеры. Тома с базой и папка с медиатекой остаются на диске.
pub async fn take_down(st: &AppState, s: &Service) -> AppResult<()> {
    let stack = read_stack(st, s)?;
    Ok(st.docker.engine().await?.uninstall(&stack).await?)
}

// ─── По часам ───

const KEEP: TimeDelta = TimeDelta::days(14);

/// Ночью — копии баз и обновления тех, кому это разрешили. Днём перезапуск помешал бы людям.
pub async fn night(st: &AppState) -> AppResult<()> {
    if !st.docker.enabled() {
        return Ok(());
    }
    let hour = Utc::now().hour();
    for s in Service::all(&st.db).await? {
        let busy = s.task.as_ref().is_some_and(|t| !t.0.done && t.0.error.is_none());
        if s.mode != "managed" || busy || matches!(s.health_status.as_str(), "installing" | "stopped") {
            continue;
        }
        let age = Utc::now() - s.last_backup_at.unwrap_or(DateTime::UNIX_EPOCH);
        let time = (1..4).contains(&hour);
        let update = s.auto_update && s.latest_version.as_deref().is_some_and(|l| updates::newer(l, s.version.as_deref()));
        let action = if time && update {
            // Копию обновление делает само
            "update"
        } else if (time && age > TimeDelta::hours(20)) || age > TimeDelta::hours(30) {
            "backup"
        } else {
            continue;
        };
        let task = Task { kind: action.into(), started_at: Some(Utc::now()), ..Task::default() };
        sqlx::query("UPDATE services SET task = $2 WHERE id = $1").bind(s.id).bind(Db(task)).execute(&st.db).await?;
        enqueue(st, s.id, action).await?;
        prune(&backups(st, &s.slug)).await;
    }
    Ok(())
}
/// Копии старше двух недель. Три последние остаются всегда: сервис мог долго стоять выключенным.
async fn prune(dir: &std::path::Path) {
    let Ok(mut list) = tokio::fs::read_dir(dir).await else { return };
    let mut files = Vec::new();
    while let Ok(Some(f)) = list.next_entry().await {
        if f.path().extension().is_some_and(|e| e == "dump")
            && let Ok(m) = f.metadata().await
            && let Ok(at) = m.modified()
        {
            files.push((DateTime::<Utc>::from(at), f.path()));
        }
    }
    files.sort();
    let old = files.len().saturating_sub(3);
    for (_, path) in files.into_iter().take(old).filter(|(at, _)| Utc::now() - *at > KEEP) {
        let _ = tokio::fs::remove_file(path).await;
    }
}

/// При запуске: оборванные дела помечаются неудачей, а отложенная установка DalyPhotos начинается, если он уже вышел.
pub async fn recover(st: &AppState) -> AppResult<()> {
    sqlx::query(
        "UPDATE services SET task = task || '{\"error\": \"interrupted\", \"message\": \"Хаб перезапустился посреди работы, повторите\"}'::jsonb
         WHERE mode = 'managed' AND task IS NOT NULL AND NOT (task->>'done')::boolean AND task->>'error' IS NULL",
    )
    .execute(&st.db)
    .await?;
    sqlx::query("UPDATE jobs SET status = 'failed', finished_at = now(), last_error = 'interrupted' WHERE kind = 'service' AND status IN ('queued', 'running')")
        .execute(&st.db)
        .await?;
    let Some(wish) = crate::accounts::setting(&st.db, "slot:photos").await? else { return Ok(()) };
    let (Some(url), Some(folder)) = (wish["publicUrl"].as_str(), wish["mediaDir"].as_str()) else { return Ok(()) };
    let spec = Spec {
        kind: Kind::Photos,
        slug: "photos".into(),
        public_url: url.into(),
        media_dir: folder.into(),
        port: 8650,
        tag: "latest".into(),
        owner: "1000:1000".into(),
        analysis: false,
    };
    if st.docker.enabled() && Stack::new(&spec, &[]).is_some() {
        prepare(st, Kind::Photos, url, folder, Some(8650), false).await?;
        sqlx::query("DELETE FROM settings WHERE key = 'slot:photos'").execute(&st.db).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{alone, own_port};

    #[test]
    fn containers_cannot_reach_a_hub_on_localhost() {
        assert!(alone("http://localhost:8300") && alone("http://127.0.0.1:8300") && alone("http://[::1]:8300"));
        assert!(!alone("http://192.168.1.10:8300") && !alone("https://hub.lesnaya.example"));
    }

    #[test]
    fn port_is_fixed_only_by_a_direct_address() {
        assert_eq!(own_port("http://192.168.1.10:8590"), Some(8590));
        assert_eq!(own_port("http://cinema.lesnaya.example"), None);
        // За https стоит прокси: его порт Хаб не занимает
        assert_eq!(own_port("https://cinema.lesnaya.example:8443"), None);
    }
}
