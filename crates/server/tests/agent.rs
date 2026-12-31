//! Домашний агент: работает один компьютер человека, остальные ждут.

mod common;

use base64::Engine;
use common::*;
use dalyhub_protocol::agent::{Role, close, pack, unpack};
use dalyhub_server::MIGRATOR;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::time::Duration;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Machine {
    id: String,
    socket: Socket,
    /// Роль из приветствия и имя работающего компьютера
    welcome: Value,
}
async fn serve(app: &App) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap().to_string();
    let service = app.router.clone().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    at
}
async fn token(app: &App, who: &Who, name: &str) -> (String, String) {
    let body = json!({"fingerprint": format!("компьютер-{name}"), "name": name, "os": "macOS 27"});
    let r = app.post(who, "/api/agent/machines", body).await.ok().json();
    (r["machineId"].as_str().unwrap().into(), r["token"].as_str().unwrap().into())
}
async fn connect(at: &str, id: &str, token: &str) -> Machine {
    let mut req = format!("ws://{at}/api/agent/tunnel").into_client_request().unwrap();
    req.headers_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let hello = json!({"type": "hello", "protocol": 1, "version": "0.1.0", "hostApp": "DalyCinema", "followers": ["DalyWave"], "name": "x", "os": "", "atOnce": 8});
    socket.send(Message::text(hello.to_string())).await.unwrap();
    let mut m = Machine { id: id.into(), socket, welcome: Value::Null };
    m.welcome = m.next().await;
    assert_eq!(m.welcome["type"], "welcome");
    m
}
impl Machine {
    async fn message(&mut self) -> Message {
        loop {
            match tokio::time::timeout(Duration::from_secs(5), self.socket.next()).await.expect("the hub is silent").unwrap().unwrap() {
                Message::Ping(_) => {}
                m => return m,
            }
        }
    }
    async fn next(&mut self) -> Value {
        match self.message().await {
            Message::Text(t) => serde_json::from_str(&t).unwrap(),
            m => panic!("{m:?}"),
        }
    }
    async fn closed(&mut self) -> u16 {
        match self.message().await {
            Message::Close(Some(f)) => f.code.into(),
            m => panic!("{m:?}"),
        }
    }
    async fn say(&mut self, v: Value) {
        self.socket.send(Message::text(v.to_string())).await.unwrap();
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn only_one_computer_works(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let at = serve(&app).await;
    let (desk_id, desk) = token(&app, &mira.who, "Стол").await;
    let (note_id, note) = token(&app, &mira.who, "Ноутбук").await;
    let mut desk_pc = connect(&at, &desk_id, &desk).await;
    let mut notebook = connect(&at, &note_id, &note).await;
    assert_eq!(desk_pc.welcome["role"], json!(Role::Active));
    assert_eq!((&notebook.welcome["role"], &notebook.welcome["primaryMachineName"]), (&json!(Role::Standby), &json!("Стол")));

    // Агента подхватило соседнее приложение на том же компьютере: прежнее соединение закрыто
    let mut desk_new = connect(&at, &desk_id, &desk).await;
    assert_eq!(desk_pc.closed().await, close::REPLACED);
    let list = app.get(&mira.who, "/api/agent").await.ok().json();
    let row = &list["machines"][0];
    assert_eq!(
        (&row["name"], &row["online"], &row["hostApp"], &row["followers"]),
        (&json!("Стол"), &json!(true), &json!("DalyCinema"), &json!(["DalyWave"]))
    );

    // Основным становится ноутбук: роли меняются у обоих сразу
    app.post(&mira.who, &format!("/api/agent/machines/{}/primary", notebook.id), json!({})).await.ok();
    assert_eq!(notebook.next().await["role"], json!(Role::Active));
    let told = desk_new.next().await;
    assert_eq!((&told["role"], &told["primaryMachineName"]), (&json!(Role::Standby), &json!("Ноутбук")));

    // Отвязанный отключается, основным становится оставшийся
    app.call(&mira.who, "DELETE", &format!("/api/agent/machines/{}", notebook.id), Value::Null).await.ok();
    assert_eq!(notebook.closed().await, close::REVOKED);
    assert_eq!(desk_new.next().await["role"], json!(Role::Active));
    let mut req = format!("ws://{at}/api/agent/tunnel").into_client_request().unwrap();
    req.headers_mut().insert("authorization", format!("Bearer {note}").parse().unwrap());
    assert!(tokio_tungstenite::connect_async(req).await.is_err());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn service_asks_through_the_working_computer(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let fake = fake("dalycinema", "cinema.lesnaya.example").await;
    let c = app.pair(&mira, &fake).await;
    let at = serve(&app).await;
    let ask = |sub: Value| json!({"sub": sub, "source": "источник «Архив»", "method": "GET", "url": "https://archive.example/list", "max": 1_000_000, "leftMs": 5000});

    // Компьютеров нет: сервис сразу знает почему
    let res = app.post(&c.bridge(), "/api/bridge/agent/fetch", ask(json!(mira.id))).await;
    assert_eq!((res.status.as_u16(), &res.json()["fault"]["kind"]), (502, &json!("offline")));

    // Компьютер привязывает сам сервис от имени человека
    let body = json!({"fingerprint": "компьютер-стол", "name": "Стол", "os": "Windows 11", "sub": mira.id});
    let r = app.post(&c.bridge(), "/api/bridge/agent/machines", body).await.ok().json();
    let status = format!("/api/bridge/agent/status?sub={}", mira.id);
    let ready = app.get(&c.bridge(), &status).await.ok().json();
    assert_eq!((&ready["own"]["online"], &ready["shared"]["name"]), (&json!(false), &json!("Стол")));
    let mut desk = connect(&at, r["machineId"].as_str().unwrap(), r["token"].as_str().unwrap()).await;
    assert_eq!(app.get(&c.bridge(), &status).await.ok().json()["own"], json!({"name": "Стол", "online": true, "homeNetwork": false}));
    // Без человека видно только общий компьютер, а чужому сервис о нём не расскажет
    assert_eq!(app.get(&c.bridge(), "/api/bridge/agent/status").await.ok().json()["own"], Value::Null);
    app.get(&mira.who, "/api/bridge/agent/status").await.fails(401, "unauthorized");

    let answer = async {
        let got = desk.next().await;
        assert_eq!((&got["type"], &got["source"]), (&json!("ask"), &json!("DalyCinema: источник «Архив»")));
        let id = got["id"].as_u64().unwrap() as u32;
        desk.say(json!({"type": "head", "id": id, "status": 200, "headers": [["content-type", "text/plain"]]})).await;
        desk.socket.send(Message::Binary(pack(id, "первая ".as_bytes()))).await.unwrap();
        desk.socket.send(Message::Binary(pack(id, "и вторая".as_bytes()))).await.unwrap();
        desk.say(json!({"type": "end", "id": id})).await;
    };
    // Фоновая задача без человека идёт через общий агент сервера, а это тот же компьютер администратора
    let bridge = c.bridge();
    let (res, ()) = tokio::join!(app.post(&bridge, "/api/bridge/agent/fetch", ask(Value::Null)), answer);
    let res = res.ok();
    assert_eq!(res.text, "первая и вторая");
    let head = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(res.headers["x-daly-agent-head"].to_str().unwrap()).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&head).unwrap()["status"], 200);

    // По сети ответ ещё и сжимается: сжатие спрашивает поток и после конца
    let answer = async {
        let id = desk.next().await["id"].as_u64().unwrap() as u32;
        desk.say(json!({"type": "head", "id": id, "status": 200, "headers": []})).await;
        desk.socket.send(Message::Binary(pack(id, "страница ".repeat(300).as_bytes()))).await.unwrap();
        desk.say(json!({"type": "end", "id": id})).await;
    };
    let live = reqwest::Client::new().post(format!("http://{at}/api/bridge/agent/fetch"));
    let live = live.header("authorization", bridge.auth.as_deref().unwrap()).json(&ask(Value::Null));
    let (res, ()) = tokio::join!(live.send(), answer);
    assert_eq!(res.unwrap().text().await.unwrap(), "страница ".repeat(300));

    // Тело запроса доходит, отказ агента — тоже
    let mut post = ask(json!(mira.id));
    post["body"] = json!(base64::engine::general_purpose::STANDARD.encode("привет"));
    let answer = async {
        let got = desk.next().await;
        assert_eq!(got["body"], json!("привет".len()));
        let Message::Binary(b) = desk.message().await else { panic!("no body") };
        let (id, chunk) = unpack(b).unwrap();
        assert_eq!(&chunk[..], "привет".as_bytes());
        desk.say(json!({"type": "fault", "id": id, "fault": {"kind": "closed"}})).await;
    };
    let (res, ()) = tokio::join!(app.post(&bridge, "/api/bridge/agent/fetch", post), answer);
    assert_eq!((res.status.as_u16(), &res.json()["fault"]["kind"]), (502, &json!("closed")));

    // Ушёл посреди ответа: сервис не ждёт до конца срока
    let gone = async {
        desk.next().await;
        desk.socket.close(None).await.unwrap();
    };
    let start = std::time::Instant::now();
    let (res, ()) = tokio::join!(app.post(&bridge, "/api/bridge/agent/fetch", ask(json!(mira.id))), gone);
    assert_eq!(res.json()["fault"]["kind"], "broken");
    assert!(start.elapsed() < Duration::from_secs(2));
}

/// Настоящий агент из приложения и настоящий Хаб: запрос сервиса доходит до сайта, а после закрытия приложения — через соседнее.
#[sqlx::test(migrator = "MIGRATOR")]
async fn the_real_agent_serves_and_survives(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let c = app.pair(&mira, &fake("dalycinema", "cinema.lesnaya.example").await).await;
    let at = serve(&app).await;
    let site = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/film", site.local_addr().unwrap());
    let page = axum::Router::new().route("/film", axum::routing::get(async || "страница источника"));
    tokio::spawn(async move { axum::serve(site, page).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    let cinema = daly_agent::Agent::start(dir.path().into(), "DalyCinema").unwrap();
    let wave = daly_agent::Agent::start(dir.path().into(), "DalyWave").unwrap();
    let mut me = serde_json::to_value(cinema.register("Стол", "macOS 27").unwrap()).unwrap();
    me["sub"] = json!(mira.id);
    let mut r: daly_agent::Registered =
        serde_json::from_value(app.post(&c.bridge(), "/api/bridge/agent/machines", me).await.ok().json()).unwrap();
    // У тестового Хаба адрес вымышленный: туннель открываем туда, где он слушает на самом деле
    r.tunnel_url = format!("ws://{at}/api/agent/tunnel");
    cinema.link(daly_agent::Link::new(r, Some(mira.id))).unwrap();
    cinema.change(|c| c.this_computer = true).unwrap();
    let works = async |agent: &daly_agent::Agent, here: bool| {
        let mut status = agent.status();
        let ready = status.wait_for(|s| s.state == daly_agent::State::Active && s.here == here && s.this_computer);
        drop(tokio::time::timeout(Duration::from_secs(5), ready).await.expect("not connected").unwrap());
    };
    works(&cinema, true).await;
    works(&wave, false).await;

    let ask = json!({"sub": mira.id, "source": "Архив", "method": "GET", "url": url, "home": true, "max": 1000, "leftMs": 5000});
    let res = app.post(&c.bridge(), "/api/bridge/agent/fetch", ask.clone()).await.ok();
    assert_eq!(res.text, "страница источника");
    let mut outside = ask.clone();
    outside["home"] = json!(false);
    assert_eq!(app.post(&c.bridge(), "/api/bridge/agent/fetch", outside).await.json()["fault"]["kind"], "closed");

    let start = std::time::Instant::now();
    drop(cinema);
    works(&wave, true).await;
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
    assert_eq!(app.post(&c.bridge(), "/api/bridge/agent/fetch", ask).await.ok().text, "страница источника");
    assert_eq!(app.get(&mira.who, "/api/agent").await.ok().json()["machines"][0]["hostApp"], "DalyWave");
}
