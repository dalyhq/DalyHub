//! Место на дисках и здоровье дома. Диски сервисов приходят в их манифестах, свой Хаб смотрит сам.

use std::time::{Duration, Instant};

use axum::{Json, extract::State};
use chrono::{DateTime, Utc};
use dalyhub_protocol::bridge::Disk;
use serde::Serialize;
use serde_json::{Map, Value, json};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    accounts::{set_setting, setting},
    auth::Admin,
    error::AppResult,
    services::Service,
    state::AppState,
};

/// Занято больше — пора думать о месте
const FULL: f64 = 0.85;
const HISTORY: usize = 60;

#[derive(Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub id: String,
    pub name: String,
    pub path: Option<String>,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub parts: Vec<DiskPart>,
    pub warn: bool,
    /// На сколько недель хватит при нынешнем темпе. Нет — место не убывает или данных мало
    pub weeks_left: Option<u32>,
}
#[derive(Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiskPart {
    /// Нет — это сам Хаб
    pub service_id: Option<Uuid>,
    /// `cinema`, `wave`, `photos`, `hub`
    pub kind: String,
    pub name: String,
    pub bytes: u64,
}

fn own_disk(st: &AppState) -> Option<Disk> {
    let dir = st.config.data_dir.canonicalize().ok()?;
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    // Самая длинная точка подключения, внутри которой лежит папка Хаба
    let disk = disks.iter().filter(|d| dir.starts_with(d.mount_point())).max_by_key(|d| d.mount_point().as_os_str().len())?;
    Some(Disk {
        name: String::new(),
        path: Some(disk.mount_point().display().to_string()),
        volume: None,
        total_bytes: disk.total_space(),
        free_bytes: disk.available_space(),
        own_bytes: folder_size(&dir),
    })
}
/// Папка Хаба невелика: портреты и копии баз.
fn folder_size(dir: &std::path::Path) -> Option<u64> {
    let mut size = 0;
    let mut queue = vec![dir.to_path_buf()];
    while let Some(dir) = queue.pop() {
        for f in std::fs::read_dir(dir).ok()?.flatten() {
            match f.metadata() {
                Ok(m) if m.is_dir() => queue.push(f.path()),
                Ok(m) => size += m.len(),
                Err(_) => {}
            }
        }
    }
    Some(size)
}
/// Один и тот же диск двумя сервисами назван по-разному: узнаём его по номеру тома или по размеру и свободному месту.
fn same(a: &DiskInfo, volume: Option<&str>, d: &Disk) -> bool {
    let near = a.free_bytes.abs_diff(d.free_bytes) < d.total_bytes / 100;
    volume.is_some_and(|v| a.id == v) || (a.total_bytes == d.total_bytes && near)
}
fn merge(all: impl IntoIterator<Item = (Option<Uuid>, String, Disk)>) -> Vec<DiskInfo> {
    let mut out: Vec<DiskInfo> = Vec::new();
    for (service_id, kind, d) in all {
        if d.total_bytes == 0 {
            continue;
        }
        let part = d.own_bytes.filter(|b| *b > 0).map(|bytes| DiskPart { service_id, kind, name: d.name.clone(), bytes });
        match out.iter_mut().find(|x| same(x, d.volume.as_deref(), &d)) {
            Some(x) => x.parts.extend(part),
            None => out.push(DiskInfo {
                id: d.volume.clone().unwrap_or_else(|| format!("{}:{}", d.path.as_deref().unwrap_or_default(), d.total_bytes)),
                name: d.name,
                path: d.path,
                total_bytes: d.total_bytes,
                free_bytes: d.free_bytes.min(d.total_bytes),
                parts: part.into_iter().collect(),
                warn: 1.0 - d.free_bytes as f64 / d.total_bytes as f64 > FULL,
                weeks_left: None,
            }),
        }
    }
    out
}
async fn disks(st: &AppState) -> AppResult<Vec<DiskInfo>> {
    let services = Service::all(&st.db).await?;
    let theirs = services.iter().flat_map(|s| {
        let list = s.manifest.as_ref().map(|m| m.0.disks.clone()).unwrap_or_default();
        list.into_iter().map(|d| (Some(s.id), s.kind().slug().to_string(), d))
    });
    let own = {
        let st = st.clone();
        tokio::task::spawn_blocking(move || own_disk(&st)).await.map_err(anyhow::Error::from)?
    };
    let mut all = merge(theirs.chain(own.map(|d| (None, "hub".to_string(), d))));
    let history = setting(&st.db, "disks").await?.unwrap_or_default();
    for d in &mut all {
        d.weeks_left = weeks(&history[&d.id], d.free_bytes);
    }
    Ok(all)
}
fn weeks(history: &Value, free: u64) -> Option<u32> {
    let first = history.as_array()?.first()?;
    let (day, was) = (first[0].as_i64()?, first[1].as_f64()?);
    let days = (today() - day) as f64;
    let rate = (was - free as f64) / days;
    // Меньше недели наблюдений — это ещё не темп; больше года — не повод тревожиться
    let weeks = free as f64 / rate / 7.0;
    (days >= 7.0 && rate > 0.0 && weeks < 52.0).then_some(weeks as u32)
}
fn today() -> i64 {
    Utc::now().timestamp() / 86_400
}
/// Раз в день запоминаем свободное место: по нему видно, на сколько его хватит.
pub async fn remember(st: &AppState) -> AppResult<()> {
    let mut history =
        setting(&st.db, "disks").await?.and_then(|v| if let Value::Object(m) = v { Some(m) } else { None }).unwrap_or_else(Map::new);
    let mut changed = false;
    for d in disks(st).await? {
        let days = history.entry(d.id).or_insert_with(|| json!([]));
        if let Some(list) = days.as_array_mut()
            && list.last().and_then(|l| l[0].as_i64()) != Some(today())
        {
            list.push(json!([today(), d.free_bytes]));
            let extra = list.len().saturating_sub(HISTORY);
            list.drain(..extra);
            changed = true;
        }
    }
    if changed {
        set_setting(&mut *st.db.acquire().await?, "disks", &Value::Object(history)).await?;
    }
    Ok(())
}

// ─── Здоровье ───

/// Срок сертификата по его DER: второе время в поле Validity (RFC 5280, 4.1).
fn not_after(der: &[u8]) -> Option<DateTime<Utc>> {
    /// Тег, содержимое и остаток
    fn item(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
        let (tag, first) = (*b.first()?, usize::from(*b.get(1)?));
        let (len, head) = if first < 0x80 {
            (first, 2)
        } else {
            let n = first & 0x7f;
            let bytes = b.get(2..2 + n).filter(|_| n <= 4)?;
            (bytes.iter().fold(0, |a, x| a << 8 | usize::from(*x)), 2 + n)
        };
        Some((tag, b.get(head..head + len)?, b.get(head + len..)?))
    }
    let (_, certificate, _) = item(der)?;
    let (_, mut rest, _) = item(certificate)?;
    // Номер версии может отсутствовать, дальше: серийный номер, подпись, издатель
    if rest.first() == Some(&0xa0) {
        rest = item(rest)?.2;
    }
    for _ in 0..3 {
        rest = item(rest)?.2;
    }
    let (_, validity, _) = item(rest)?;
    let (tag, text, _) = item(item(validity)?.2)?;
    let text = std::str::from_utf8(text).ok()?;
    let full = if tag == 0x17 { format!("{}{text}", if text.get(..2)? < "50" { "20" } else { "19" }) } else { text.to_string() };
    chrono::NaiveDateTime::parse_from_str(&full, "%Y%m%d%H%M%SZ").ok().map(|t| t.and_utc())
}
async fn certificate_days(st: &AppState) -> Option<i64> {
    let client = reqwest::Client::builder().tls_info(true).timeout(Duration::from_secs(4)).build().ok()?;
    let res = client.get(st.config.url("/api/health")).send().await.ok()?;
    let info = res.extensions().get::<reqwest::tls::TlsInfo>()?;
    Some((not_after(info.peer_certificate()?)? - Utc::now()).num_days())
}
/// Последняя копия базы самого Хаба: её делает соседний контейнер.
fn last_backup(st: &AppState) -> Option<DateTime<Utc>> {
    let list = std::fs::read_dir(st.config.backup_dir.as_ref()?).ok()?;
    list.flatten().filter_map(|f| f.metadata().ok().filter(|m| m.is_file() && m.len() > 0)?.modified().ok()).max().map(Into::into)
}

/// Состояние — кодом, слова подбирает страница.
pub async fn overview(State(st): State<AppState>, _: Admin) -> AppResult<Json<Value>> {
    let start = Instant::now();
    sqlx::query("SELECT count(*) FROM users").execute(&st.db).await?;
    let ms = start.elapsed().as_millis() as u64;
    let (disks, certificate) = tokio::join!(disks(&st), async { if st.config.https() { certificate_days(&st).await } else { None } });
    let disks = disks?;
    let services: Vec<Service> = Service::all(&st.db).await?.into_iter().filter(|s| s.daly() && !crate::bridge::asleep(s)).collect();
    let online = services.iter().filter(|s| matches!(s.health_status.as_str(), "ok" | "warn")).count();
    let managed = services.iter().filter(|s| s.mode == "managed").filter_map(|s| s.last_backup_at).min();
    let own = last_backup(&st);
    let backup = own.or(managed);
    let state = |ok: bool, warn: bool| {
        if ok {
            "ok"
        } else if warn {
            "warn"
        } else {
            "down"
        }
    };
    let mut health = vec![json!({"id": "login", "state": state(ms < 500, true), "ms": ms})];
    if !services.is_empty() {
        health
            .push(json!({"id": "bridge", "state": state(online == services.len(), online > 0), "online": online, "total": services.len()}));
    }
    let fresh = backup.is_some_and(|t| Utc::now() - t < chrono::TimeDelta::hours(30));
    health.push(json!({"id": "backup", "state": if backup.is_none() { "off" } else { state(fresh, true) }, "at": backup}));
    if st.config.https() {
        health.push(json!({"id": "cert", "state": certificate.map_or("warn", |d| state(d > 14, d > 3)), "days": certificate}));
    }
    if let Some(d) = disks.iter().max_by(|a, b| used(a).total_cmp(&used(b))) {
        health.push(
            json!({"id": "disk", "state": state(!d.warn, used(d) < 0.97), "used": used(d), "freeBytes": d.free_bytes, "name": d.name}),
        );
    }
    Ok(Json(json!({"disks": disks, "health": health, "version": env!("CARGO_PKG_VERSION")})))
}
fn used(d: &DiskInfo) -> f64 {
    1.0 - d.free_bytes as f64 / d.total_bytes as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(name: &str, volume: Option<&str>, total: u64, free: u64, own: u64) -> Disk {
        Disk { name: name.into(), path: None, volume: volume.map(Into::into), total_bytes: total, free_bytes: free, own_bytes: Some(own) }
    }

    #[test]
    fn one_disk_of_two_services_is_shown_once() {
        let all = merge([
            (None, "cinema".into(), disk("Медиатека", Some("v1"), 16_000, 2_000, 12_000)),
            (None, "wave".into(), disk("Музыка", Some("v1"), 16_000, 1_990, 1_300)),
            (None, "hub".into(), disk("", None, 16_000, 1_995, 5)),
            (None, "wave".into(), disk("База", None, 512, 300, 50)),
        ]);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].parts.len(), all[0].warn, all[1].warn), (3, true, false));
    }

    #[test]
    fn pace_needs_a_week_of_history() {
        let at = |days: i64, was: u64| json!([[today() - days, was]]);
        assert_eq!(weeks(&at(10, 3_000), 2_000), Some(2));
        assert_eq!(weeks(&at(3, 3_000), 2_000), None);
        assert_eq!(weeks(&at(10, 2_000), 2_000), None);
        assert_eq!(weeks(&Value::Null, 2_000), None);
    }
}
