use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    ops::Deref,
    sync::Arc,
    time::Duration,
};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{Extensions, HeaderMap, request::Parts},
};
use sqlx::PgPool;

use crate::{
    agent, bridge, config::Config, crypto::Vault, live::Live, managed::Docker, oidc, passkeys::Passkeys, providers, push::Push,
    ratelimit::RateLimiter,
};

pub struct Inner {
    pub db: PgPool,
    pub config: Config,
    pub vault: Vault,
    pub limiter: RateLimiter,
    /// К провайдерам входа и GitHub
    pub http: reqwest::Client,
    pub passkeys: Passkeys,
    pub keys: oidc::Keys,
    pub logins: providers::Pending,
    pub live: Live,
    pub bridge: bridge::Bridge,
    pub agents: agent::Agents,
    pub docker: Docker,
    pub push: Push,
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

pub const AGENT: &str = concat!("DalyHub/", env!("CARGO_PKG_VERSION"));

impl AppState {
    pub async fn new(db: PgPool, config: Config) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder().user_agent(AGENT).timeout(Duration::from_secs(10)).build()?;
        let vault = Vault::new(&config.secret_key)?;
        std::fs::create_dir_all(&config.data_dir)?;
        Ok(Self(Arc::new(Inner {
            passkeys: Passkeys::new(&config)?,
            docker: Docker::new(&config.docker),
            push: Push::new(&db, &vault, &config).await?,
            keys: oidc::Keys::load(&db, &vault).await?,
            bridge: bridge::Bridge::new()?,
            limiter: RateLimiter::default(),
            logins: providers::Pending::default(),
            live: Live::default(),
            agents: agent::Agents::default(),
            http,
            vault,
            db,
            config,
        })))
    }
}

/// Адрес клиента: из заголовка своего прокси, если он задан, иначе из сокета.
pub struct ClientIp(pub IpAddr);

pub fn client_ip(config: &Config, headers: &HeaderMap, extensions: &Extensions) -> IpAddr {
    // Последний адрес дописал ближайший прокси, остальные клиент мог придумать
    let forwarded = config.client_ip_header.as_deref().and_then(|h| headers.get(h)?.to_str().ok()?.rsplit(',').next()?.trim().parse().ok());
    let socket = || extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_canonical());
    forwarded.or_else(socket).unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        Ok(Self(client_ip(&st.config, &parts.headers, &parts.extensions)))
    }
}
