//! Новые версии сервисов: раз в сутки спрашиваем GitHub. Выключается `DALYHUB_CHECK_UPDATES=false`.

use anyhow::Context;
use chrono::{DateTime, TimeDelta, Utc};
use dalyhub_protocol::Kind;
use serde_json::{Value, json};

use crate::{
    accounts::{set_setting, setting},
    live::{To, What},
    notify,
    services::Service,
    state::AppState,
};

fn repo(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Cinema => Some("dalyhq/DalyCinema"),
        Kind::Wave => Some("dalyhq/dalywave"),
        Kind::Photos | Kind::OidcOnly => None,
    }
}
fn numbers(v: &str) -> Option<[u32; 3]> {
    let v = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = v.split('.').map(|p| p.parse().ok());
    Some([parts.next()??, parts.next().unwrap_or(Some(0))?, parts.next().unwrap_or(Some(0))?])
}
/// Новее ли `latest` того, что стоит. Непонятную версию не сравниваем.
pub fn newer(latest: &str, current: Option<&str>) -> bool {
    current.and_then(numbers).zip(numbers(latest)).is_some_and(|(c, l)| l > c)
}
/// Первая содержательная строка заметки к выпуску, без разметки.
fn note(body: &str) -> String {
    let line = body
        .lines()
        .map(|l| l.trim().trim_start_matches(['-', '*', ' ']))
        .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("<!--"));
    line.unwrap_or_default().replace("**", "").replace('`', "").chars().take(240).collect()
}

pub async fn check(st: &AppState) -> anyhow::Result<()> {
    if !st.config.check_updates {
        return Ok(());
    }
    let last = setting(&st.db, "updates").await?.and_then(|v| v.as_str()?.parse::<DateTime<Utc>>().ok());
    if last.is_some_and(|t| Utc::now() - t < TimeDelta::hours(20)) {
        return Ok(());
    }
    let services = Service::all(&st.db).await?;
    for kind in Kind::DALY {
        let ours: Vec<&Service> = services.iter().filter(|s| s.kind() == kind).collect();
        let Some(repo) = repo(kind).filter(|_| !ours.is_empty()) else { continue };
        let res = st
            .http
            .get(format!("{}/repos/{repo}/releases/latest", st.config.hosts.github))
            .header("accept", "application/vnd.github+json")
            .send()
            .await?;
        let v: Value = res.error_for_status()?.json().await?;
        let version = v["tag_name"].as_str().context("no tag_name")?.trim_start_matches('v').to_string();
        let note = note(v["body"].as_str().unwrap_or_default());
        for s in ours {
            sqlx::query("UPDATE services SET latest_version = $2, release_note = $3 WHERE id = $1")
                .bind(s.id)
                .bind(&version)
                .bind(&note)
                .execute(&st.db)
                .await?;
            if newer(&version, s.version.as_deref()) && !s.auto_update {
                notify::admins(st, "service.update", s, &[("version", &version)], format!("update:{}:{version}", s.id)).await?;
            }
        }
    }
    set_setting(&mut *st.db.acquire().await?, "updates", &json!(Utc::now())).await?;
    st.live.send(To::Admins, What::Services);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_numbers() {
        assert!(newer("v1.10.0", Some("1.9.3")) && newer("2.0", Some("1.99.99")));
        assert!(
            !newer("1.2.0", Some("1.2.0"))
                && !newer("1.2.0", Some("1.3.0-beta.1"))
                && !newer("nightly", Some("1.0.0"))
                && !newer("1.0.0", None)
        );
    }

    #[test]
    fn note_is_one_plain_line() {
        assert_eq!(note("## Новое\n\n- **Быстрее** открывает `большие` медиатеки\n- второе"), "Быстрее открывает большие медиатеки");
    }
}
