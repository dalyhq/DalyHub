use std::{net::SocketAddr, process::ExitCode, time::Duration};

use anyhow::Context;
use dalyhub_server::{config::Config, connect, import, jobs, managed, router, state::AppState};
use tracing_subscriber::EnvFilter;

const HELP: &str = "DalyHub

  dalyhub                                      запустить сервер
  dalyhub import-people < people.json          перенести людей и друзей с прежнего сайта, см. docs/import.md
  dalyhub healthcheck                          ответить кодом 0, если сервер работает
";

#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();
    let filter = EnvFilter::try_from_env("DALYHUB_LOG").unwrap_or_else(|_| "info,dalyhub_server=info,sqlx=warn".into());
    tracing_subscriber::fmt().with_env_filter(filter).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["serve"] => serve().await,
        ["healthcheck"] => healthcheck().await,
        ["import-people"] => bring().await,
        _ => {
            eprint!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e:#}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    let db = connect(&config.database_url).await?;
    let listen = config.listen;
    let st = AppState::new(db, config).await?;
    managed::recover(&st).await?;
    jobs::start(&st).await?;
    let app = router(&st)?;
    let listener = tokio::net::TcpListener::bind(listen).await.with_context(|| format!("cannot listen on {listen}"))?;
    tracing::info!(%listen, url = st.config.public_url, version = env!("CARGO_PKG_VERSION"), "DalyHub is ready");
    let serve = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(stop());
    // Потоки событий и туннели агентов сами не закончатся: ждём недолго и выходим
    tokio::select! {
        done = serve => done?,
        () = async { stop().await; tokio::time::sleep(Duration::from_secs(5)).await } => {}
    }
    tracing::info!("stopped");
    Ok(())
}
async fn stop() {
    let ctrl_c = async { drop(tokio::signal::ctrl_c().await) };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => drop(s.recv().await),
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { () = ctrl_c => {}, () = terminate => {} }
}

async fn healthcheck() -> anyhow::Result<()> {
    let port = std::env::var("DALYHUB_LISTEN").ok().and_then(|l| l.parse::<SocketAddr>().ok()).map_or(8300, |a| a.port());
    let client = reqwest::Client::builder().timeout(Duration::from_secs(4)).build()?;
    client.get(format!("http://127.0.0.1:{port}/api/health")).send().await?.error_for_status()?;
    Ok(())
}

async fn bring() -> anyhow::Result<()> {
    let people = serde_json::from_reader(std::io::stdin().lock()).context("cannot read people from standard input")?;
    let config = Config::from_env()?;
    let db = connect(&config.database_url).await?;
    let st = AppState::new(db, config).await?;
    let r = import::run(&st, people).await?;
    println!("Люди: {}", r.people);
    println!("Способы входа: {}, ключи доступа: {}", r.identities, r.passkeys);
    println!("Дружбы: {}, запросы: {}, ссылки: {}", r.friendships, r.requests, r.links);
    println!("Доступы к сервисам: {}", r.grants);
    for note in &r.notes {
        println!("— {note}");
    }
    if r.people == 0 && r.identities == 0 {
        println!("Нового нет: всё уже перенесено.");
    }
    Ok(())
}
