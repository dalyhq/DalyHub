//! Из чего состоит каждый сервис: образы, папки, порты. То же, что в `infra/selfhost/docker-compose.yml` самих сервисов.

use dalyhub_protocol::Kind;
use serde::{Deserialize, Serialize};

/// Что решил администратор. Секретов здесь нет: они в `.env`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    pub kind: Kind,
    pub slug: String,
    /// Адрес для людей
    pub public_url: String,
    /// Папка с фильмами или музыкой на компьютере, где работает Docker
    pub media_dir: String,
    /// Порт на этом компьютере
    pub port: u16,
    /// Версия образов: `latest` или номер выпуска
    #[serde(default = "latest")]
    pub tag: String,
    /// Чьи файлы в папке: `1000:1000`
    #[serde(default = "owner")]
    pub owner: String,
    /// Анализ звука DalyWave: полтора гигабайта памяти
    #[serde(default = "yes")]
    pub analysis: bool,
}
fn latest() -> String {
    "latest".into()
}
fn owner() -> String {
    "1000:1000".into()
}
fn yes() -> bool {
    true
}

/// Что Хаб выдаёт сервису при установке: ему не нужно ничего настраивать руками.
#[derive(Clone)]
pub struct Links {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub hub_name: String,
    pub bridge_token: String,
}

/// Одна часть сервиса — один контейнер.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub role: &'static str,
    pub image: String,
    pub command: Vec<String>,
    pub user: Option<String>,
    pub env: Vec<(String, String)>,
    /// Тома Docker: имя и путь внутри
    pub volumes: Vec<(&'static str, &'static str)>,
    /// Папки компьютера: путь снаружи, внутри, только чтение
    pub folders: Vec<(String, &'static str, bool)>,
    /// Порт внутри, который открывается наружу
    pub port: Option<u16>,
    pub health: Option<String>,
    /// Готовая проверка образа здесь не годится
    pub no_health: bool,
    pub shm: Option<i64>,
    pub memory: Option<i64>,
    pub cpus: Option<f64>,
    /// Обновляется вместе с сервисом. База живёт отдельно
    pub ours: bool,
}
impl Part {
    fn new(role: &'static str, image: impl Into<String>) -> Self {
        Self {
            role,
            image: image.into(),
            command: Vec::new(),
            user: None,
            env: Vec::new(),
            volumes: Vec::new(),
            folders: Vec::new(),
            port: None,
            health: None,
            no_health: false,
            shm: None,
            memory: None,
            cpus: None,
            ours: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub slug: String,
    /// В порядке запуска
    pub parts: Vec<Part>,
    /// Пользователь и имя базы, у обоих сервисов одинаковые
    pub database: &'static str,
    /// Порт на компьютере
    pub port: u16,
    /// Открыт ли он наружу: за своим прокси достаточно `127.0.0.1`
    pub open: bool,
    /// Домен, если адрес — https: по нему найдёт сервис Traefik
    pub host: Option<String>,
}

pub const DB: &str = "db";
/// Часть, к которой ходят люди и Хаб
pub const APP: &str = "app";

impl Stack {
    /// `None` — сервис ещё не вышел.
    pub fn new(i: &Install, env: &[(String, String)]) -> Option<Self> {
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
        let password = get("POSTGRES_PASSWORD");
        let own = |prefix: &str| -> Vec<(String, String)> { env.iter().filter(|(k, _)| k.starts_with(prefix)).cloned().collect() };
        let set = |list: &mut Vec<(String, String)>, values: &[(&str, String)]| {
            for (k, v) in values {
                list.retain(|(n, _)| n != k);
                list.push(((*k).into(), v.clone()));
            }
        };
        let base = |name: &'static str| {
            let mut db = Part::new(DB, "pgvector/pgvector:pg18");
            db.env = vec![
                ("POSTGRES_USER".into(), name.into()),
                ("POSTGRES_PASSWORD".into(), password.clone()),
                ("POSTGRES_DB".into(), name.into()),
            ];
            db.volumes = vec![("db", "/var/lib/postgresql")];
            // По сети: пока база создаётся, временный сервер отвечает только через сокет
            db.health = Some(format!("pg_isready -h 127.0.0.1 -U {name}"));
            db.shm = Some(256 << 20);
            db.ours = false;
            db
        };
        let (database, inner, parts) = match i.kind {
            Kind::Cinema => {
                let mut app = Part::new(APP, format!("ghcr.io/dalyhq/dalycinema:{}", i.tag));
                app.env = own("DALYCINEMA_");
                set(
                    &mut app.env,
                    &[
                        ("DALYCINEMA_DATABASE_URL", format!("postgres://dalycinema:{password}@db:5432/dalycinema")),
                        ("DALYCINEMA_LISTEN", "0.0.0.0:8500".into()),
                        ("DALYCINEMA_DATA_DIR", "/data".into()),
                        ("DALYCINEMA_MEDIA_ROOTS", "/media".into()),
                        ("DALYCINEMA_STATIC_DIR", "/srv/web".into()),
                    ],
                );
                app.user = Some(i.owner.clone());
                app.volumes = vec![("data", "/data")];
                app.folders = vec![(i.media_dir.clone(), "/media", false)];
                app.port = Some(8500);
                ("dalycinema", 8500, vec![base("dalycinema"), app])
            }
            Kind::Wave => {
                let mut server = Part::new(APP, format!("ghcr.io/dalyhq/server:{}", i.tag));
                server.env = own("DALYWAVE_");
                set(
                    &mut server.env,
                    &[
                        ("DALYWAVE_DATABASE_URL", format!("postgres://dalywave:{password}@db:5432/dalywave")),
                        ("DALYWAVE_STORAGE_PATH", "/data".into()),
                        ("DALYWAVE_MUSIC_DIRS", "/music".into()),
                        ("DALYWAVE_STORAGE_ML_URL", "http://app:8400".into()),
                        ("DALYWAVE_ML_URL", "http://ml:8403".into()),
                        // Объявления mDNS из сети Docker не выходят
                        ("DALYWAVE_MDNS", "false".into()),
                    ],
                );
                server.volumes = vec![("data", "/data")];
                server.folders = vec![(i.media_dir.clone(), "/music", true)];
                let mut worker = server.clone();
                worker.role = "worker";
                worker.command = vec!["dalywave-worker".into()];
                worker.no_health = true;
                server.port = Some(8400);
                let mut parts = vec![base("dalywave"), server, worker];
                if i.analysis {
                    let mut ml = Part::new("ml", format!("ghcr.io/dalyhq/ml:{}", i.tag));
                    ml.env = vec![("ML_MAX_DURATION_S".into(), "900".into())];
                    ml.volumes = vec![("ml", "/models")];
                    ml.memory = Some(3 << 30);
                    ml.cpus = Some(2.0);
                    // Первый запуск скачивает модели: ждать их незачем, музыка играет и без анализа
                    ml.no_health = true;
                    parts.push(ml);
                }
                ("dalywave", 8400, parts)
            }
            Kind::Photos | Kind::OidcOnly => return None,
        };
        debug_assert!(parts.iter().any(|p| p.port == Some(inner)));
        let https = i.public_url.strip_prefix("https://");
        let host = https.map(|h| h.split(['/', ':']).next().unwrap_or(h).to_string());
        Some(Self { slug: i.slug.clone(), parts, database, port: i.port, open: https.is_none(), host })
    }

    pub fn app(&self) -> Option<&Part> {
        self.parts.iter().find(|p| p.port.is_some())
    }
    pub fn container(&self, role: &str) -> String {
        name(&self.slug, role)
    }
    /// Адрес, по которому к сервису ходит сам Хаб.
    pub fn internal_url(&self, inside_docker: bool) -> String {
        let port = self.app().and_then(|p| p.port).unwrap_or(self.port);
        if inside_docker { format!("http://{}:{port}", self.container(APP)) } else { format!("http://127.0.0.1:{}", self.port) }
    }
}
pub fn name(slug: &str, role: &str) -> String {
    format!("daly-{slug}-{role}")
}

const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
/// Ключ шифрования оба сервиса читают как 32 байта в hex
const HEX: &[u8] = b"0123456789abcdef";

/// Первые настройки сервиса. `random` — источник случайных строк из латинских букв и цифр.
pub fn first_env(i: &Install, l: &Links, random: impl Fn(&[u8], usize) -> String) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![("POSTGRES_PASSWORD".into(), random(LETTERS, 48))];
    let mut add = |k: &str, v: &str| out.push((k.into(), v.into()));
    match i.kind {
        Kind::Cinema => {
            add("DALYCINEMA_PUBLIC_URL", &i.public_url);
            add("DALYCINEMA_SECRET_KEY", &random(HEX, 64));
            add("DALYCINEMA_OIDC_ISSUER", &l.issuer);
            add("DALYCINEMA_OIDC_CLIENT_ID", &l.client_id);
            add("DALYCINEMA_OIDC_CLIENT_SECRET", &l.client_secret);
            add("DALYCINEMA_OIDC_TITLE", &l.hub_name);
            add("DALYCINEMA_HUB_URL", &l.issuer);
            add("DALYCINEMA_HUB_TOKEN", &l.bridge_token);
        }
        Kind::Wave => {
            add("DALYWAVE_PUBLIC_URL", &i.public_url);
            add("DALYWAVE_SECRET_KEY", &random(HEX, 64));
            add("DALYWAVE_STORAGE", "fs");
            add("DALYWAVE_LOCAL_AUTH", "false");
            add("DALYWAVE_OIDC_HUB_ISSUER", &l.issuer);
            add("DALYWAVE_OIDC_HUB_CLIENT_ID", &l.client_id);
            add("DALYWAVE_OIDC_HUB_CLIENT_SECRET", &l.client_secret);
            add("DALYWAVE_OIDC_HUB_NAME", &l.hub_name);
            add("DALYWAVE_OIDC_HUB_ADMIN_CLAIM", "roles");
            add("DALYWAVE_OIDC_HUB_ADMIN_VALUE", "admin");
            add("DALYWAVE_OIDC_HUB_TRUST_EMAIL", "true");
            add("DALYWAVE_HUB_URL", &l.issuer);
            add("DALYWAVE_HUB_TOKEN", &l.bridge_token);
        }
        Kind::Photos | Kind::OidcOnly => {}
    }
    out
}

/// Куда сервис просит вернуть человека после входа.
pub fn redirect_uris(kind: Kind, public_url: &str) -> Vec<String> {
    let base = public_url.trim_end_matches('/');
    match kind {
        Kind::Cinema => vec![format!("{base}/api/auth/oidc/callback")],
        Kind::Wave => vec![format!("{base}/api/auth/oidc/hub/callback")],
        Kind::Photos => vec![format!("{base}/api/auth/oidc/callback")],
        Kind::OidcOnly => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(kind: Kind) -> Install {
        Install {
            kind,
            slug: kind.slug().into(),
            public_url: format!("https://{}.lesnaya.example", kind.slug()),
            media_dir: "/srv/media".into(),
            port: 8500,
            tag: "1.2.0".into(),
            owner: owner(),
            analysis: true,
        }
    }
    fn links() -> Links {
        Links {
            issuer: "https://hub.lesnaya.example".into(),
            client_id: "cinema".into(),
            client_secret: "dhs_x".into(),
            hub_name: "Дом на Лесной".into(),
            bridge_token: "dhb_x".into(),
        }
    }

    fn random(letters: &[u8], n: usize) -> String {
        char::from(letters[0]).to_string().repeat(n)
    }

    #[test]
    fn service_gets_its_own_settings_and_the_ones_a_person_added() {
        let i = install(Kind::Cinema);
        let mut env = first_env(&i, &links(), random);
        env.push(("DALYCINEMA_TMDB_KEY".into(), "мой".into()));
        env.push(("DALYCINEMA_LISTEN".into(), "0.0.0.0:1".into()));
        let s = Stack::new(&i, &env).unwrap();
        let app = s.app().unwrap();
        let value = |k: &str| app.env.iter().filter(|(n, _)| n == k).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
        assert_eq!(value("DALYCINEMA_TMDB_KEY"), ["мой"]);
        // Внутреннее устройство контейнера из файла не меняется
        assert_eq!(value("DALYCINEMA_LISTEN"), ["0.0.0.0:8500"]);
        assert_eq!(value("DALYCINEMA_DATABASE_URL"), [format!("postgres://dalycinema:{}@db:5432/dalycinema", "A".repeat(48))]);
        assert_eq!(value("DALYCINEMA_SECRET_KEY"), ["0".repeat(64)]);
        assert_eq!(value("POSTGRES_PASSWORD"), Vec::<&str>::new());
        assert_eq!((s.host.as_deref(), s.open), (Some("cinema.lesnaya.example"), false));
        assert_eq!(s.internal_url(true), "http://daly-cinema-app:8500");
    }

    #[test]
    fn wave_has_a_worker_and_reads_music_only() {
        let i = install(Kind::Wave);
        let s = Stack::new(&i, &first_env(&i, &links(), random)).unwrap();
        assert_eq!(s.parts.iter().map(|p| p.role).collect::<Vec<_>>(), ["db", "app", "worker", "ml"]);
        assert!(s.parts.iter().filter(|p| !p.folders.is_empty()).all(|p| p.folders[0].2));
        assert!(Stack::new(&install(Kind::Photos), &[]).is_none());
    }
}
