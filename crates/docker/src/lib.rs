//! Сервисы, которые Хаб поставил сам: контейнеры, `.env`, обновления и копии базы.
//!
//! Хаб трогает только своё: всё, что он создал, помечено [`OWNER`] и названо `daly-<сервис>-…`. Настройки сервиса лежат
//! в `<папка>/<сервис>/.env` с правами 600, в базе Хаба секретов нет. В этот же файл человек может дописать свои настройки:
//! при следующем обновлении контейнеры получат и их.

mod engine;
pub mod env;
pub mod stack;

pub use engine::{Engine, Part as PartStatus, Status, Step, Traefik};
pub use stack::{Install, Links, Stack};

/// Метка на всём, что создал Хаб
pub const OWNER: &str = "rest.daly.hub.service";
pub const ROLE: &str = "rest.daly.hub.role";

#[derive(Debug, thiserror::Error)]
pub enum Trouble {
    #[error("Docker не отвечает: проверьте, что у Хаба есть доступ к его сокету")]
    NoDocker,
    #[error("не получилось скачать образ {image}: {cause}")]
    Image { image: String, cause: String },
    #[error("порт {0} уже занят другой программой")]
    PortTaken(u16),
    #[error("папка {0} не открывается: проверьте путь и общий доступ Docker")]
    Folder(String),
    #[error("часть «{role}» не запустилась")]
    Unhealthy { role: String, log: String },
    #[error("не получилось сделать копию базы: {0}")]
    Dump(String),
    #[error("сервис уже установлен")]
    Exists,
    #[error("Docker: {0}")]
    Docker(#[from] bollard::errors::Error),
    #[error("файл настроек: {0}")]
    File(#[from] std::io::Error),
}

pub type Result<T, E = Trouble> = std::result::Result<T, E>;
