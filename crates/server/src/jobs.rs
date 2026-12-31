//! Очередь фоновых задач в Postgres и всё, что происходит по часам.
//!
//! Задачу берёт один исполнитель (`FOR UPDATE SKIP LOCKED`), неудачная повторяется всё реже. Хаб — один процесс, поэтому
//! всё, что числится начатым при запуске, осталось от прошлого раза и начинается заново.

use std::{sync::Arc, time::Duration};

use chrono::{DateTime, TimeDelta, Utc};
use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};
use tokio::{sync::Semaphore, time::MissedTickBehavior};
use uuid::Uuid;

use crate::{bridge, managed, oidc, ost, push, services, state::AppState, storage, updates};

const AT_ONCE: usize = 16;
/// Дольше обычная задача не идёт; установка сервиса держит своё место сама
const LOCK_MIN: i32 = 60;

#[derive(FromRow)]
struct Job {
    id: Uuid,
    kind: String,
    payload: Value,
    attempts: i32,
    max_attempts: i32,
}
/// Чем кончилась попытка.
pub enum Trouble {
    /// Повторить, если задана — не раньше этого времени
    Later(String, Option<Duration>),
    /// Повторять бесполезно
    Never(String),
}
impl<E: Into<anyhow::Error>> From<E> for Trouble {
    fn from(e: E) -> Self {
        Self::Later(format!("{:#}", e.into()), None)
    }
}
pub type Done = Result<(), Trouble>;

pub struct NewJob<'a> {
    pub kind: &'a str,
    pub payload: Value,
    /// Пока такая же ждёт, вторая не нужна
    pub key: Option<String>,
    pub at: Option<DateTime<Utc>>,
    pub tries: i32,
}
impl<'a> NewJob<'a> {
    pub fn new(kind: &'a str, payload: Value) -> Self {
        Self { kind, payload, key: None, at: None, tries: 5 }
    }
    pub fn key(mut self, key: String) -> Self {
        self.key = Some(key);
        self
    }
    pub fn at(mut self, at: Option<DateTime<Utc>>) -> Self {
        self.at = at;
        self
    }
    pub fn tries(mut self, n: i32) -> Self {
        self.tries = n;
        self
    }
}
pub async fn add(db: &PgPool, j: NewJob<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO jobs (kind, payload, dedupe_key, run_at, max_attempts) VALUES ($1, $2, $3, COALESCE($4, now()), $5)
         ON CONFLICT (dedupe_key) WHERE status = 'queued' AND dedupe_key IS NOT NULL
         DO UPDATE SET payload = EXCLUDED.payload, run_at = LEAST(jobs.run_at, EXCLUDED.run_at)",
    )
    .bind(j.kind)
    .bind(j.payload)
    .bind(j.key)
    .bind(j.at)
    .bind(j.tries)
    .execute(db)
    .await?;
    Ok(())
}

/// У человека поменялись доступ, возраст или приватная сессия: сказать всем его сервисам.
pub async fn push_person(st: &AppState, id: Uuid) -> crate::error::AppResult<()> {
    let services: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM services WHERE bridge_token_hash IS NOT NULL").fetch_all(&st.db).await?;
    for service in services {
        let job = NewJob::new("person", json!({"service": service, "person": id})).key(format!("person:{service}:{id}")).tries(8);
        add(&st.db, job).await?;
    }
    Ok(())
}

fn read<T: DeserializeOwned>(v: &Value) -> Result<T, Trouble> {
    serde_json::from_value(v.clone()).map_err(|e| Trouble::Never(format!("broken payload: {e}")))
}
fn run<'a>(st: &'a AppState, j: &'a Job) -> BoxFuture<'a, Done> {
    match j.kind.as_str() {
        "person" => Box::pin(async { bridge::tell_person(st, read(&j.payload)?).await }),
        "push" => Box::pin(async { push::deliver(st, read(&j.payload)?).await }),
        "ost" => Box::pin(async { ost::resolve(st, read(&j.payload)?).await }),
        "pair-check" => Box::pin(async { services::check_pair(st, read(&j.payload)?).await }),
        "service" => Box::pin(async { managed::work(st, read(&j.payload)?).await }),
        other => Box::pin(std::future::ready(Err(Trouble::Never(format!("unknown job {other}"))))),
    }
}
async fn finish(st: &AppState, j: Job, result: Done) -> sqlx::Result<()> {
    let (error, wait) = match result {
        Ok(()) => {
            sqlx::query("UPDATE jobs SET status = 'done', finished_at = now(), last_error = NULL WHERE id = $1")
                .bind(j.id)
                .execute(&st.db)
                .await?;
            return Ok(());
        }
        Err(Trouble::Never(e)) => (e, None),
        Err(Trouble::Later(e, _)) if j.attempts >= j.max_attempts => (e, None),
        // 10 секунд, 40 секунд, 3 минуты, 11 минут, 43 минуты…
        Err(Trouble::Later(e, wait)) => {
            let pause = Duration::from_secs(10 * 4u64.pow(j.attempts.clamp(1, 6) as u32 - 1));
            (e, Some(wait.unwrap_or(pause)))
        }
    };
    tracing::warn!(job = j.kind, attempt = j.attempts, error, retry = wait.is_some(), "job failed");
    let again = wait.map(|w| Utc::now() + TimeDelta::from_std(w).unwrap_or(TimeDelta::hours(1)));
    // Пока эта не удавалась, могли поставить такую же новую: тогда повторять незачем
    sqlx::query(
        "UPDATE jobs j SET last_error = $2, run_at = COALESCE($3, run_at), finished_at = CASE WHEN $3 IS NULL THEN now() END,
             status = CASE WHEN $3 IS NULL THEN 'failed'
                 WHEN EXISTS (SELECT 1 FROM jobs o WHERE o.dedupe_key = j.dedupe_key AND o.status = 'queued' AND o.id <> j.id) THEN 'failed'
                 ELSE 'queued' END
         WHERE id = $1",
    )
    .bind(j.id)
    .bind(error.chars().take(500).collect::<String>())
    .bind(again)
    .execute(&st.db)
    .await?;
    Ok(())
}

/// Берёт готовые задачи. Возвращает, сколько взято: тесты прогоняют очередь этим же.
async fn step(st: &AppState, room: usize, slots: &Arc<Semaphore>) -> sqlx::Result<usize> {
    let jobs: Vec<Job> = sqlx::query_as(
        "UPDATE jobs SET status = 'running', attempts = attempts + 1, locked_until = now() + make_interval(mins => $2)
         WHERE id IN (
             SELECT id FROM jobs WHERE (status = 'queued' AND run_at <= now()) OR (status = 'running' AND locked_until < now())
             ORDER BY run_at LIMIT $1 FOR UPDATE SKIP LOCKED
         ) RETURNING id, kind, payload, attempts, max_attempts",
    )
    .bind(room as i64)
    .bind(LOCK_MIN)
    .fetch_all(&st.db)
    .await?;
    let taken = jobs.len();
    for j in jobs {
        let (st, slots) = (st.clone(), slots.clone());
        tokio::spawn(async move {
            // Мест не меньше, чем взято задач: ждать здесь не приходится
            let _slot = slots.acquire_owned().await;
            let result = run(&st, &j).await;
            if let Err(e) = finish(&st, j, result).await {
                tracing::error!(error = %e, "cannot save the result of a job");
            }
        });
    }
    Ok(taken)
}

/// Всё, что готово, — прямо сейчас, по очереди.
pub async fn drain(st: &AppState) -> sqlx::Result<()> {
    loop {
        let j: Option<Job> = sqlx::query_as(
            "UPDATE jobs SET status = 'running', attempts = attempts + 1, locked_until = now() + interval '1 hour'
             WHERE id = (SELECT id FROM jobs WHERE status = 'queued' AND run_at <= now() ORDER BY run_at, id LIMIT 1 FOR UPDATE SKIP LOCKED)
             RETURNING id, kind, payload, attempts, max_attempts",
        )
        .fetch_optional(&st.db)
        .await?;
        let Some(j) = j else { return Ok(()) };
        let result = run(st, &j).await;
        finish(st, j, result).await?;
    }
}

/// Запускает очередь и часы.
pub async fn start(st: &AppState) -> sqlx::Result<()> {
    sqlx::query("UPDATE jobs SET status = 'queued', locked_until = NULL WHERE status = 'running'").execute(&st.db).await?;
    let queue = st.clone();
    tokio::spawn(async move {
        let slots = Arc::new(Semaphore::new(AT_ONCE));
        loop {
            let room = slots.available_permits();
            let taken = if room == 0 { Ok(0) } else { step(&queue, room, &slots).await };
            if let Err(e) = &taken {
                tracing::error!(error = %e, "the job queue is not answering");
            }
            if taken.unwrap_or(0) == 0 {
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        }
    });
    every(st, Duration::from_secs(30), |st| async move {
        bridge::poll_all(&st).await?;
        st.bridge.forget_old();
        Ok(())
    });
    every(st, Duration::from_secs(600), |st| async move { Ok(managed::night(&st).await?) });
    every(st, Duration::from_secs(3600), |st| async move {
        oidc::sweep(&st.db).await?;
        st.keys.rotate(&st.db, &st.vault).await?;
        storage::remember(&st).await?;
        sqlx::query("DELETE FROM jobs WHERE finished_at < now() - interval '3 days'").execute(&st.db).await?;
        sqlx::query("DELETE FROM notifications WHERE created_at < now() - interval '90 days'").execute(&st.db).await?;
        updates::check(&st).await
    });
    push::telegram::listen(st);
    Ok(())
}
/// Одно и то же дело через равные промежутки. Опоздавшие разы не навёрстываются.
fn every<F, Fut>(st: &AppState, period: Duration, act: F)
where
    F: Fn(AppState) -> Fut + Send + 'static,
    Fut: Future<Output = anyhow::Result<()>> + Send,
{
    let st = st.clone();
    tokio::spawn(async move {
        let mut clock = tokio::time::interval(period);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            clock.tick().await;
            if let Err(e) = act(st.clone()).await {
                tracing::warn!(error = format!("{e:#}"), "a scheduled task failed");
            }
        }
    });
}
