//! Общее для тестов: Хаб на своей базе, браузер с cookie и поддельный сервис с мостом.
#![allow(dead_code)]

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    body::Body,
    extract::{ConnectInfo, Query, State},
    http::{HeaderMap, Method, Request, StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use dalyhub_server::{
    config::{Config, DockerConfig, Hosts, Providers},
    crypto::{pkce_challenge, sha256},
    jobs, router,
    state::AppState,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub const HUB: &str = "https://hub.lesnaya.example";
pub const PASSWORD: &str = "Тихая сосна у озера";

pub struct App {
    pub st: AppState,
    pub router: Router,
    pub db: PgPool,
    _dir: tempfile::TempDir,
}
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub text: String,
}
impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|e| panic!("{e}: {} {}", self.status, self.text))
    }
    pub fn location(&self) -> String {
        self.headers[header::LOCATION].to_str().unwrap().to_string()
    }
    pub fn code(&self) -> String {
        self.json()["error"]["code"].as_str().unwrap_or_default().to_string()
    }
    #[track_caller]
    pub fn ok(self) -> Self {
        assert!(self.status.is_success(), "{} {}", self.status, self.text);
        self
    }
    #[track_caller]
    pub fn fails(self, status: u16, code: &str) {
        assert_eq!((self.status.as_u16(), self.code().as_str()), (status, code), "{}", self.text);
    }
}

/// Кто спрашивает: браузер с cookie, приложение с токеном или сервис с секретом.
#[derive(Clone, Default)]
pub struct Who {
    pub cookie: Option<String>,
    pub auth: Option<String>,
}
impl Who {
    pub fn bearer(token: &str) -> Self {
        Self { auth: Some(format!("Bearer {token}")), ..Self::default() }
    }
    pub fn client(id: &str, secret: &str) -> Self {
        use base64::Engine;
        Self {
            auth: Some(format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{id}:{secret}")))),
            ..Self::default()
        }
    }
}

pub fn config(dir: &std::path::Path) -> Config {
    Config {
        database_url: String::new(),
        listen: "127.0.0.1:0".parse().unwrap(),
        public_url: HUB.into(),
        secret_key: b"tests-only-secret-key-0123456789abcdef".to_vec(),
        data_dir: dir.into(),
        backup_dir: None,
        static_dir: None,
        setup_code: Some("сосна-1024".into()),
        open_registration: false,
        client_ip_header: Some("x-real-ip".into()),
        rp_id: "hub.lesnaya.example".into(),
        providers: Providers { google: None, discord: None, twitch: None, telegram: None, apple: None },
        docker: DockerConfig { enabled: false, socket: None, network: None, traefik: None, media_dir: None },
        apns: None,
        telegram_bot: None,
        check_updates: false,
        hosts: Hosts { inside: true, ..Hosts::default() },
    }
}
pub async fn app(db: PgPool) -> App {
    app_with(db, |_| {}).await
}
pub async fn app_with(db: PgPool, change: impl FnOnce(&mut Config)) -> App {
    let dir = tempfile::tempdir().unwrap();
    let mut config = config(dir.path());
    change(&mut config);
    let st = AppState::new(db.clone(), config).await.unwrap();
    App { router: router(&st).unwrap(), st, db, _dir: dir }
}

impl App {
    pub async fn send(&self, who: &Who, method: &str, path: &str, kind: &str, body: String) -> Answer {
        let mut req = Request::builder().method(Method::from_bytes(method.as_bytes()).unwrap()).uri(path).header(header::ORIGIN, HUB);
        if let Some(c) = &who.cookie {
            req = req.header(header::COOKIE, c);
        }
        if let Some(a) = &who.auth {
            req = req.header(header::AUTHORIZATION, a);
        }
        if !kind.is_empty() {
            req = req.header(header::CONTENT_TYPE, kind);
        }
        let mut req = req.body(Body::from(body)).unwrap();
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 5000))));
        let res = self.router.clone().oneshot(req).await.unwrap();
        let (parts, body) = res.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Answer { status: parts.status, headers: parts.headers, text: String::from_utf8_lossy(&bytes).into_owned() }
    }
    pub async fn get(&self, who: &Who, path: &str) -> Answer {
        self.send(who, "GET", path, "", String::new()).await
    }
    pub async fn call(&self, who: &Who, method: &str, path: &str, body: Value) -> Answer {
        self.send(who, method, path, "application/json", body.to_string()).await
    }
    pub async fn post(&self, who: &Who, path: &str, body: Value) -> Answer {
        self.call(who, "POST", path, body).await
    }
    pub async fn form(&self, who: &Who, path: &str, fields: &[(&str, &str)]) -> Answer {
        let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
        self.send(who, "POST", path, "application/x-www-form-urlencoded", body).await
    }
    /// Регистрация или вход: возвращает браузер с cookie.
    pub async fn browser(&self, path: &str, body: Value) -> Who {
        let res = self.post(&Who::default(), path, body).await.ok();
        let cookie = res.headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("Secure") && cookie.contains("SameSite=Lax"), "{cookie}");
        Who { cookie: cookie.split(';').next().map(str::to_string), auth: None }
    }
    /// Первый администратор.
    pub async fn mira(&self) -> Person {
        let who = self
            .browser(
                "/api/auth/register",
                json!({"setup": {"code": "сосна-1024", "home": "Дом на Лесной"}, "name": "Мира Ланская", "handle": "mira", "password": PASSWORD,
                    "email": "mira@lesnaya.example"}),
            )
            .await;
        self.person(who).await
    }
    /// Человек по приглашению администратора.
    pub async fn guest(&self, admin: &Person, name: &str, handle: &str, services: &[Uuid]) -> Person {
        let invite = self.post(&admin.who, "/api/admin/invites", json!({"services": services})).await.ok().json();
        let body = json!({"invite": invite["code"], "name": name, "handle": handle, "password": PASSWORD});
        let who = self.browser("/api/auth/register", body).await;
        self.person(who).await
    }
    async fn person(&self, who: Who) -> Person {
        let me = self.get(&who, "/api/me").await.ok().json();
        Person { id: me["id"].as_str().unwrap().parse().unwrap(), who }
    }
    /// Выполняет всё, что стоит в очереди.
    pub async fn work(&self) {
        jobs::drain(&self.st).await.unwrap();
    }
    /// Подключает поддельный сервис по коду, как это делает сам сервис.
    pub async fn pair(&self, admin: &Person, fake: &Fake) -> Paired {
        let code = self.post(&admin.who, "/api/admin/services/pair-codes", json!({"kind": fake.kind})).await.ok().json();
        let body = json!({"code": code["code"], "manifest": fake.manifest(), "internalUrl": null});
        let r = self.post(&Who::default(), "/api/services/pair", body).await.ok().json();
        let text = |k: &str| r[k].as_str().unwrap().to_string();
        let id: Uuid = text("serviceId").parse().unwrap();
        // Поддельный сервис живёт на localhost, а люди видят его по домену
        self.call(&admin.who, "PATCH", &format!("/api/admin/services/{id}"), json!({"internalUrl": fake.url})).await.ok();
        *fake.token.lock().unwrap() = text("bridgeToken");
        Paired {
            id,
            client_id: text("oidcClientId"),
            secret: text("oidcClientSecret"),
            token: text("bridgeToken"),
            redirect: format!("{}{}", fake.public, fake.callback()),
        }
    }
    /// Вход человека в сервис: код, обмен и ответ с токенами.
    pub async fn sign_in(&self, who: &Who, p: &Paired, scope: &str) -> Value {
        let code = self.code(who, p, scope).await;
        self.exchange(p, &code, VERIFIER).await.ok().json()
    }
    pub async fn code(&self, who: &Who, p: &Paired, scope: &str) -> String {
        let to = self.get(who, &p.authorize(scope, "")).await.location();
        param(&to, "code").unwrap_or_else(|| panic!("no code in {to}"))
    }
    pub async fn exchange(&self, p: &Paired, code: &str, verifier: &str) -> Answer {
        let fields = [("grant_type", "authorization_code"), ("code", code), ("redirect_uri", &p.redirect), ("code_verifier", verifier)];
        self.form(&p.client(), "/oauth/token", &fields).await
    }
}
pub struct Person {
    pub id: Uuid,
    pub who: Who,
}

pub const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
pub struct Paired {
    pub id: Uuid,
    pub client_id: String,
    pub secret: String,
    pub token: String,
    pub redirect: String,
}
impl Paired {
    pub fn client(&self) -> Who {
        Who::client(&self.client_id, &self.secret)
    }
    pub fn bridge(&self) -> Who {
        Who::bearer(&self.token)
    }
    pub fn authorize(&self, scope: &str, more: &str) -> String {
        let q = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("response_type", "code"),
                ("client_id", &self.client_id),
                ("redirect_uri", &self.redirect),
                ("scope", scope),
                ("state", "из сервиса"),
                ("nonce", "n-1"),
                ("code_challenge", &pkce_challenge(VERIFIER)),
                ("code_challenge_method", "S256"),
            ])
            .finish();
        format!("/oauth/authorize?{q}{more}")
    }
}
pub fn param(url: &str, name: &str) -> Option<String> {
    let url = url::Url::parse(HUB).unwrap().join(url).unwrap();
    url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned())
}
/// Проверяет подпись `id_token` по открытым ключам Хаба и возвращает его содержимое.
pub fn verify(token: &str, jwks: &Value) -> Value {
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
    let parts: Vec<&str> = token.split('.').collect();
    let read = |s: &str| -> Value { serde_json::from_slice(&B64.decode(s).unwrap()).unwrap() };
    let head = read(parts[0]);
    assert_eq!(head["alg"], "ES256");
    let key = jwks["keys"].as_array().unwrap().iter().find(|k| k["kid"] == head["kid"]).expect("kid is in jwks");
    let mut point = vec![4];
    for c in ["x", "y"] {
        point.extend(B64.decode(key[c].as_str().unwrap()).unwrap());
    }
    let signed = format!("{}.{}", parts[0], parts[1]);
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point).verify(signed.as_bytes(), &B64.decode(parts[2]).unwrap()).expect("signature");
    read(parts[1])
}
pub fn fingerprint(s: &str) -> Vec<u8> {
    sha256(s).to_vec()
}

// ─── Поддельный сервис ───

/// Сервис экосистемы, каким его видит Хаб: отвечает по мосту тем, что положили в `answers`.
#[derive(Clone)]
pub struct Fake {
    pub kind: &'static str,
    /// Где он слушает
    pub url: String,
    /// Каким его видят люди
    pub public: String,
    pub token: Arc<Mutex<String>>,
    pub answers: Arc<Mutex<Value>>,
    /// Задержка каждого ответа
    pub delay: Arc<Mutex<Duration>>,
    /// Что Хаб прислал: путь и тело или запрос
    pub got: Arc<Mutex<Vec<(String, Value)>>>,
}
impl Fake {
    pub fn manifest(&self) -> Value {
        self.answers.lock().unwrap()["manifest"].clone()
    }
    pub fn callback(&self) -> &'static str {
        if self.kind == "dalywave" { "/api/auth/oidc/hub/callback" } else { "/api/auth/oidc/callback" }
    }
    pub fn set(&self, what: &str, value: Value) {
        self.answers.lock().unwrap()[what] = value;
    }
    pub fn slow(&self, by: Duration) {
        *self.delay.lock().unwrap() = by;
    }
    pub fn asked(&self, path: &str) -> Vec<Value> {
        self.got.lock().unwrap().iter().filter(|(p, _)| p == path).map(|(_, v)| v.clone()).collect()
    }
}
pub async fn fake(kind: &'static str, host: &str) -> Fake {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let public = format!("https://{host}");
    let manifest = json!({"protocol": 1, "kind": kind, "version": "1.4.0", "publicUrl": public});
    let f = Fake {
        kind,
        url,
        public,
        token: Arc::default(),
        answers: Arc::new(Mutex::new(
            json!({"manifest": manifest, "feed": {"items": []}, "rooms": {"items": []}, "search": {"items": []}, "ost-lookup": null}),
        )),
        delay: Arc::default(),
        got: Arc::default(),
    };
    async fn allowed(f: &Fake, headers: &HeaderMap) -> bool {
        let delay = *f.delay.lock().unwrap();
        tokio::time::sleep(delay).await;
        let token = f.token.lock().unwrap().clone();
        !token.is_empty() && headers.get(header::AUTHORIZATION).is_some_and(|a| a.to_str().unwrap() == format!("Bearer {token}"))
    }
    async fn answer(
        State(f): State<Fake>,
        axum::extract::Path(what): axum::extract::Path<String>,
        Query(q): Query<Value>,
        headers: HeaderMap,
    ) -> axum::response::Response {
        if !allowed(&f, &headers).await {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        f.got.lock().unwrap().push((what.clone(), q));
        let found = f.answers.lock().unwrap().get(&what).cloned();
        found.map_or(StatusCode::NOT_FOUND.into_response(), |v| Json(v).into_response())
    }
    async fn people(State(f): State<Fake>, headers: HeaderMap, Json(v): Json<Value>) -> StatusCode {
        if !allowed(&f, &headers).await {
            return StatusCode::UNAUTHORIZED;
        }
        f.got.lock().unwrap().push(("people".into(), v));
        StatusCode::NO_CONTENT
    }
    async fn picture() -> impl IntoResponse {
        ([(header::CONTENT_TYPE, "image/webp")], "картинка")
    }
    async fn page() -> impl IntoResponse {
        ([(header::CONTENT_TYPE, "text/html")], "<script>alert(1)</script>")
    }
    let router = Router::new()
        .route("/api/hub/v1/people", post(people))
        .route("/api/hub/v1/{what}", get(answer))
        .route("/images/saito.webp", get(picture))
        .route("/images/page.webp", get(page))
        .with_state(f.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    f
}
