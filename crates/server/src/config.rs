//! Настройки из окружения. Пустое значение — то же, что незаданное.

use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, bail, ensure};
use url::Url;

#[derive(Clone)]
pub struct OAuthApp {
    pub client_id: String,
    pub client_secret: String,
}
/// «Вход с Apple»: вместо секрета — ключ, которым каждый раз подписывается новый.
#[derive(Clone)]
pub struct AppleApp {
    /// Services ID
    pub client_id: String,
    pub key: AppleKey,
}
#[derive(Clone)]
pub struct AppleKey {
    pub pem: String,
    pub key_id: String,
    pub team_id: String,
}
#[derive(Clone, Default)]
pub struct Providers {
    pub google: Option<OAuthApp>,
    pub discord: Option<OAuthApp>,
    pub twitch: Option<OAuthApp>,
    pub telegram: Option<OAuthApp>,
    pub apple: Option<AppleApp>,
}
#[derive(Clone, Default)]
pub struct DockerConfig {
    pub enabled: bool,
    pub socket: Option<String>,
    /// Сеть, в которой живёт контейнер Хаба
    pub network: Option<String>,
    pub traefik: Option<(String, String)>,
    /// Папка сервера, которую предлагать для медиатеки
    pub media_dir: Option<String>,
}

/// Чужие службы. Меняются только в тестах.
#[derive(Clone)]
pub struct Hosts {
    pub telegram: String,
    pub apns: [String; 2],
    pub github: String,
    /// Слать уведомления и на адреса домашней сети
    pub inside: bool,
}
impl Default for Hosts {
    fn default() -> Self {
        Self {
            telegram: "https://api.telegram.org".into(),
            apns: ["https://api.push.apple.com".into(), "https://api.sandbox.push.apple.com".into()],
            github: "https://api.github.com".into(),
            inside: false,
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub listen: SocketAddr,
    /// Без черты в конце. Он же issuer
    pub public_url: String,
    pub secret_key: Vec<u8>,
    pub data_dir: PathBuf,
    /// Куда соседний контейнер складывает копии базы Хаба: только чтобы показать, когда была последняя
    pub backup_dir: Option<PathBuf>,
    pub static_dir: Option<PathBuf>,
    /// Без него нельзя создать первого администратора, если Хаб виден не только с этого компьютера
    pub setup_code: Option<String>,
    /// Пускать всех, кто вошёл через провайдера: без приглашения человек появится, но доступа к сервисам не получит
    pub open_registration: bool,
    /// Заголовок с адресом клиента от своего прокси: `x-forwarded-for`, `cf-connecting-ip`
    pub client_ip_header: Option<String>,
    /// Домен ключей доступа. Ключи с example.com работают и на hub.example.com, если здесь `example.com`
    pub rp_id: String,
    pub providers: Providers,
    pub docker: DockerConfig,
    pub apns: Option<AppleKey>,
    pub telegram_bot: Option<String>,
    pub check_updates: bool,
    pub hosts: Hosts,
}

fn var(name: &str) -> Option<String> {
    std::env::var(format!("DALYHUB_{name}")).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}
fn flag(name: &str, default: bool) -> anyhow::Result<bool> {
    match var(name).as_deref() {
        None => Ok(default),
        Some("true" | "1" | "yes" | "on") => Ok(true),
        Some("false" | "0" | "no" | "off") => Ok(false),
        Some(other) => bail!("DALYHUB_{name}={other}: use true or false"),
    }
}
fn oauth(id: &str) -> anyhow::Result<Option<OAuthApp>> {
    match (var(&format!("{id}_CLIENT_ID")), var(&format!("{id}_CLIENT_SECRET"))) {
        (Some(client_id), Some(client_secret)) => Ok(Some(OAuthApp { client_id, client_secret })),
        (None, None) => Ok(None),
        _ => bail!("set both DALYHUB_{id}_CLIENT_ID and DALYHUB_{id}_CLIENT_SECRET"),
    }
}
/// Ключ Apple: сам текст или путь к файлу `.p8`.
fn apple_key(prefix: &str) -> anyhow::Result<Option<AppleKey>> {
    let Some(key) = var(&format!("{prefix}_KEY")) else { return Ok(None) };
    let pem = if key.contains("PRIVATE KEY") {
        key
    } else {
        std::fs::read_to_string(&key).with_context(|| format!("DALYHUB_{prefix}_KEY: {key}"))?
    };
    crate::crypto::read_pem(&pem).with_context(|| format!("DALYHUB_{prefix}_KEY"))?;
    let need = |name: &str| var(&format!("{prefix}_{name}")).with_context(|| format!("set DALYHUB_{prefix}_{name}"));
    Ok(Some(AppleKey { pem, key_id: need("KEY_ID")?, team_id: need("TEAM_ID")? }))
}

/// Адрес человека или сервиса: `https://hub.example`, без пути и лишнего.
pub fn origin(url: &str) -> Option<String> {
    let url = Url::parse(url.trim()).ok()?;
    let plain = matches!(url.scheme(), "http" | "https") && url.has_host() && url.username().is_empty() && url.password().is_none();
    (plain && url.path() == "/" && url.query().is_none() && url.fragment().is_none()).then(|| url.origin().ascii_serialization())
}

impl Config {
    pub fn database_url() -> anyhow::Result<String> {
        var("DATABASE_URL").context("set DALYHUB_DATABASE_URL")
    }
    pub fn from_env() -> anyhow::Result<Self> {
        let public_url = var("PUBLIC_URL").unwrap_or_else(|| "http://localhost:3300".into());
        let public_url =
            origin(&public_url).with_context(|| format!("DALYHUB_PUBLIC_URL={public_url}: expected https://hub.example.com"))?;
        let host = Url::parse(&public_url)?.host_str().unwrap_or_default().to_string();
        let rp_id = var("RP_ID").unwrap_or_else(|| host.clone());
        ensure!(host == rp_id || host.ends_with(&format!(".{rp_id}")), "DALYHUB_RP_ID={rp_id} must be {host} or its parent domain");
        let secret = var("SECRET_KEY").context("set DALYHUB_SECRET_KEY: openssl rand -hex 32")?;
        ensure!(secret.len() >= 32, "DALYHUB_SECRET_KEY is too short: openssl rand -hex 32");
        let traefik = var("TRAEFIK_NETWORK").map(|n| (n, var("TRAEFIK_RESOLVER").unwrap_or_else(|| "myresolver".into())));
        let apple = match (var("APPLE_CLIENT_ID"), apple_key("APPLE")?) {
            (Some(client_id), Some(key)) => Some(AppleApp { client_id, key }),
            (None, None) => None,
            _ => bail!("set both DALYHUB_APPLE_CLIENT_ID and DALYHUB_APPLE_KEY"),
        };
        Ok(Self {
            database_url: Self::database_url()?,
            listen: var("LISTEN").unwrap_or_else(|| "127.0.0.1:8300".into()).parse().context("DALYHUB_LISTEN")?,
            public_url,
            secret_key: secret.into_bytes(),
            data_dir: var("DATA_DIR").unwrap_or_else(|| "data".into()).into(),
            backup_dir: var("BACKUP_DIR").map(Into::into),
            static_dir: var("STATIC_DIR").map(Into::into),
            setup_code: var("SETUP_CODE"),
            open_registration: flag("OPEN_REGISTRATION", false)?,
            client_ip_header: var("CLIENT_IP_HEADER").map(|h| h.to_ascii_lowercase()),
            rp_id,
            providers: Providers {
                google: oauth("GOOGLE")?,
                discord: oauth("DISCORD")?,
                twitch: oauth("TWITCH")?,
                telegram: oauth("TELEGRAM")?,
                apple,
            },
            docker: DockerConfig {
                enabled: flag("DOCKER", false)?,
                socket: var("DOCKER_SOCKET"),
                network: var("DOCKER_NETWORK"),
                traefik,
                media_dir: var("MEDIA_DIR"),
            },
            apns: apple_key("APNS")?,
            telegram_bot: var("TELEGRAM_BOT_TOKEN"),
            check_updates: flag("CHECK_UPDATES", true)?,
            hosts: Hosts::default(),
        })
    }
    pub fn https(&self) -> bool {
        self.public_url.starts_with("https://")
    }
    /// Адрес, который открывается только на этом же компьютере.
    pub fn local(&self) -> bool {
        let host = Url::parse(&self.public_url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
        host == "localhost" || host == "127.0.0.1" || host.ends_with(".localhost")
    }
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.public_url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_is_only_an_origin() {
        assert_eq!(origin("https://Hub.Example/").as_deref(), Some("https://hub.example"));
        assert_eq!(origin("http://192.168.1.20:8300").as_deref(), Some("http://192.168.1.20:8300"));
        for wrong in ["hub.example", "ftp://hub.example", "https://a:b@hub.example", "https://hub.example/x", "https://hub.example/?a=1"] {
            assert_eq!(origin(wrong), None, "{wrong}");
        }
    }
}
