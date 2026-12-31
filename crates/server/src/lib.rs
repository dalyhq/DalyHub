//! Сервер DalyHub: единый вход, друзья, гостиная и управление сервисами дома.

pub mod accounts;
pub mod agent;
pub mod auth;
pub mod bridge;
pub mod config;
pub mod crypto;
pub mod error;
pub mod friends;
pub mod images;
pub mod import;
pub mod invites;
pub mod jobs;
pub mod live;
pub mod living;
pub mod managed;
pub mod neighbours;
mod net;
pub mod notify;
pub mod oidc;
mod openapi;
pub mod ost;
pub mod passkeys;
pub mod people;
pub mod providers;
pub mod push;
pub mod ratelimit;
mod say;
pub mod services;
pub mod state;
pub mod storage;
pub mod tv;
pub mod updates;
mod web;

use axum::{Json, Router, extract::DefaultBodyLimit, extract::State, middleware};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

use crate::{
    error::AppResult,
    openapi::{Api, admin, app, open, person, service},
    state::AppState,
};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Что нужно странице до первого показа: кто вошёл, чем можно войти и настроен ли Хаб.
async fn bootstrap(State(st): State<AppState>, me: Option<auth::Me>) -> AppResult<Json<Value>> {
    let setup = me.is_none() && accounts::nobody_yet(&st.db).await?;
    let unread = match &me {
        Some(me) => notify::unread(&st, me.user.id).await?,
        None => 0,
    };
    Ok(Json(json!({
        "me": me.map(|m| m.user.info()),
        "home": accounts::home_name(&st.db).await?,
        "setup": setup, "setupCode": setup && st.config.setup_code.is_some(),
        "openRegistration": st.config.open_registration,
        "providers": providers::enabled(&st.config), "passkeys": st.passkeys.enabled(),
        "unread": unread, "url": st.config.public_url, "version": env!("CARGO_PKG_VERSION"),
    })))
}

fn api() -> Api {
    let api = Api::default()
        .part("Хаб")
        .get("/api/health", web::health, open("Жив ли сервер"))
        .get("/api/bootstrap", bootstrap, open("Кто вошёл и чем можно войти"))
        .get("/api/live", live::stream, person("Поток событий: что на странице устарело"))
        .part("Вход")
        .post("/api/auth/login", accounts::login, open("Войти по нику и паролю").takes::<accounts::Login>())
        .post("/api/auth/register", accounts::register, open("Завести аккаунт по приглашению").takes::<accounts::Join>())
        .post("/api/auth/logout", auth::logout, person("Выйти на этом устройстве"))
        .post(
            "/api/auth/passkey/register",
            passkeys::register_start,
            open("Начать регистрацию ключом").takes::<accounts::Join>().gives::<passkeys::Challenge>(),
        )
        .post(
            "/api/auth/passkey/register/finish",
            passkeys::register_finish,
            open("Закончить регистрацию ключом").takes::<passkeys::FinishNew>(),
        )
        .post("/api/auth/passkey/login", passkeys::login_start, open("Начать вход ключом").gives::<passkeys::Challenge>())
        .post("/api/auth/passkey/login/finish", passkeys::login_finish, open("Закончить вход ключом").takes::<passkeys::FinishLogin>())
        .get("/api/auth/providers/{provider}/start", providers::start, open("Уйти к Google, Discord, Twitch, Telegram или Apple"))
        .get("/api/auth/providers/{provider}/callback", providers::callback, open("Вернуться от провайдера"))
        .post("/api/auth/providers/{provider}/callback", providers::callback_form, open("Возврат от Apple: он приходит формой"))
        .get("/api/auth/reset/{token}", accounts::reset_info, open("Чья это ссылка для нового пароля"))
        .post("/api/auth/reset/{token}", accounts::reset, open("Задать новый пароль").takes::<accounts::NewPassword>())
        .get("/api/invites/{code}", invites::preview, open("Куда зовёт приглашение").gives::<invites::Preview>())
        .post("/api/invites/{code}/accept", invites::accept, person("Принять приглашение в уже своём аккаунте"))
        .part("Профиль")
        .get("/api/me", accounts::me, person("Профиль").gives::<accounts::MeInfo>())
        .patch("/api/me", accounts::edit, person("Изменить профиль").takes::<accounts::EditMe>().gives::<accounts::MeInfo>())
        .put(
            "/api/me/private",
            accounts::set_private,
            person("Приватная сессия").takes::<accounts::PrivateSession>().gives::<accounts::MeInfo>(),
        )
        .put("/api/me/password", accounts::set_password, person("Сменить пароль").takes::<accounts::NewPassword>())
        .delete("/api/me/avatar", accounts::remove_avatar, person("Убрать портрет").gives::<accounts::MeInfo>())
        .get("/api/avatars/{name}", accounts::get_avatar, open("Портрет"))
        .get("/api/me/security", accounts::security, person("Ключи, привязки и устройства").gives::<accounts::Security>())
        .post("/api/me/passkeys", passkeys::add_start, person("Начать добавление ключа").gives::<passkeys::Challenge>())
        .post("/api/me/passkeys/finish", passkeys::add_finish, person("Закончить добавление ключа").takes::<passkeys::FinishNew>())
        .patch("/api/me/passkeys/{id}", accounts::rename_passkey, person("Переименовать ключ").takes::<accounts::Label>())
        .delete("/api/me/passkeys/{id}", accounts::remove_passkey, person("Удалить ключ"))
        .delete("/api/me/identities/{id}", accounts::remove_identity, person("Отвязать способ входа"))
        .delete("/api/me/sessions/{id}", accounts::close_session, person("Выйти на другом устройстве"))
        .delete("/api/me/sessions", accounts::close_others, person("Выйти везде, кроме этого устройства"))
        .get("/api/me/apps", oidc::my_apps, person("Приложения, куда человек вошёл через Хаб"))
        .delete("/api/me/apps/{id}", oidc::forget_app, person("Отозвать доступ приложения"))
        .part("Друзья")
        .get("/api/friends", friends::list, person("Друзья и запросы").gives::<friends::Friends>())
        .put("/api/friends/{id}", friends::accept, person("Позвать или принять"))
        .delete("/api/friends/{id}", friends::unfriend, person("Отказать, отозвать или убрать"))
        .get("/api/friends/link", friends::my_link, person("Своя ссылка для дружбы").gives::<friends::Link>())
        .post("/api/friends/link", friends::new_link, person("Новая ссылка, прежняя перестанет работать").gives::<friends::Link>())
        .get("/api/friends/links/{code}", friends::link_preview, open("Кто зовёт дружить"))
        .post("/api/friends/links/{code}", friends::link_use, person("Подружиться по ссылке"))
        .part("Гостиная")
        .get("/api/home", living::home, person("Полки всех сервисов").gives::<living::Home>())
        .get("/api/search", living::search, person("Поиск сразу везде").gives::<living::Found>())
        .get("/api/apps", living::apps, person("Приложения для всех устройств").gives::<living::Apps>())
        .get("/api/images/{service}/{signature}", images::get, person("Картинка сервиса"))
        .part("Уведомления")
        .get("/api/notifications", notify::list, person("Лента"))
        .get("/api/notifications/{id}", notify::one, person("Одно уведомление").gives::<notify::Notice>())
        .post("/api/notifications/read", notify::read, person("Отметить прочитанными").takes::<notify::Read>())
        .get("/api/notifications/topics", notify::topics, person("Темы, которые можно выключить"))
        .get("/api/push", push::overview, person("Куда приходят уведомления"))
        .put("/api/push/web", push::join_web, person("Присылать в этот браузер").takes::<push::web::Subscription>())
        .put("/api/push/apns", push::join_apple, person("Присылать на iPhone, iPad или Mac").takes::<push::apple::Phone>())
        .post("/api/push/telegram", push::telegram::connect, person("Ссылка на бота"))
        .delete("/api/push/{id}", push::leave, person("Больше не присылать сюда"))
        .post("/api/push/{id}/test", push::test, person("Проверить"))
        .part("Телевизор")
        .get("/api/tv/pair/{code}", tv::look, person("Что за телевизор просит войти"))
        .post("/api/tv/pair/{code}", tv::decide, person("Впустить телевизор или отказать").takes::<tv::Decision>())
        .post("/api/devices/codes", tv::more_codes, person("Вход в новые сервисы дома для этого устройства").takes::<tv::MoreCodes>())
        .part("Домашний агент")
        .get("/api/agent", agent::list, person("Свои компьютеры"))
        .post("/api/agent/machines", agent::add, person("Привязать этот компьютер").takes::<dalyhub_protocol::agent::Register>())
        .patch("/api/agent/machines/{id}", agent::rename, person("Назвать компьютер").takes::<agent::Rename>())
        .delete("/api/agent/machines/{id}", agent::remove, person("Отвязать компьютер"))
        .post("/api/agent/machines/{id}/primary", agent::make_primary, person("Работать через этот компьютер"))
        .post("/api/agent/machines/{id}/shared", agent::make_shared, admin("Отдать фоновые задачи сервера этому компьютеру"))
        .get(dalyhub_protocol::agent::PATH, agent::tunnel, open("WebSocket агента, вход по токену dhm_…"));
    let api = api
        .part("Мост")
        .post(
            dalyhub_protocol::pair::PATH,
            services::pair,
            open("Подключить сервис по коду PAIR-XXXX-XXXX")
                .takes::<dalyhub_protocol::pair::Request>()
                .gives::<dalyhub_protocol::pair::Response>(),
        )
        .post("/api/bridge/presence", bridge::presence, service("Чем человек занят").takes::<dalyhub_protocol::bridge::Presence>())
        .post("/api/bridge/notify", bridge::notify, service("Уведомить людей").takes::<dalyhub_protocol::bridge::Notify>())
        .post("/api/bridge/changed", bridge::changed, service("Полка или комнаты изменились").takes::<dalyhub_protocol::bridge::Changed>())
        .post(
            "/api/bridge/private",
            bridge::private,
            service("Приватную сессию включили в сервисе").takes::<dalyhub_protocol::bridge::Private>(),
        )
        .post("/api/bridge/address", bridge::address, service("Сервис переехал на другой адрес"))
        .get("/api/bridge/ost", bridge::ost, service("Саундтрек к фильму"))
        .get(
            "/api/bridge/services",
            neighbours::list,
            service("Какие ещё сервисы дома есть у человека")
                .gives::<dalyhub_protocol::bridge::Items<dalyhub_protocol::bridge::Neighbour>>(),
        )
        .get(
            dalyhub_protocol::music::HUB,
            neighbours::shelf,
            service("Музыка человека: любимое, плейлисты и поиск").gives::<dalyhub_protocol::music::Shelf>(),
        )
        .get(
            dalyhub_protocol::music::HUB_LIST,
            neighbours::songs,
            service("Песни списка").gives::<dalyhub_protocol::bridge::Items<dalyhub_protocol::music::Song>>(),
        )
        .get(
            dalyhub_protocol::music::HUB_SONG,
            neighbours::sound,
            service("Временная ссылка на звук").gives::<dalyhub_protocol::music::Sound>(),
        )
        .post(
            "/api/bridge/people/known",
            bridge::known,
            service("Кого из этих людей Хаб знает").takes::<dalyhub_protocol::bridge::Subs>().gives::<dalyhub_protocol::bridge::Subs>(),
        )
        .post(
            "/api/bridge/agent/machines",
            agent::add_from_service,
            service("Привязать компьютер, где вошли в сервис").takes::<dalyhub_protocol::agent::Register>(),
        )
        .post(
            "/api/bridge/agent/fetch",
            agent::fetch,
            service("Выполнить запрос с домашнего компьютера").takes::<dalyhub_protocol::agent::Fetch>(),
        )
        .get("/api/bridge/agent/status", agent::status, service("Готов ли домашний компьютер").gives::<dalyhub_protocol::agent::Ready>());
    let api = api
        .part("Управление")
        .get("/api/admin/services", services::list, admin("Сервисы дома"))
        .post("/api/admin/services/pair-codes", services::new_pair_code, admin("Код для подключения").takes::<services::NewCode>())
        .get("/api/admin/services/pair-codes/{code}", services::pair_code, admin("Подключился ли сервис"))
        .post("/api/admin/services/apps", services::add_app, admin("Добавить сторонний сайт").takes::<services::NewApp>())
        .patch(
            "/api/admin/services/{id}",
            services::edit,
            admin("Изменить сервис").takes::<services::Edit>().gives::<services::ServiceInfo>(),
        )
        .delete("/api/admin/services/{id}", services::remove, admin("Отключить сервис"))
        .post("/api/admin/services/{id}/secret", services::new_secret, admin("Новый секрет стороннего сайта"))
        .post(
            "/api/admin/services/{id}/address",
            services::decide_address,
            admin("Принять или отклонить новый адрес").takes::<services::Decision>(),
        )
        .post(
            "/api/admin/services/{id}/actions/{action}",
            managed::act,
            admin("Обновить, перезапустить, скопировать базу").gives::<services::ServiceInfo>(),
        )
        .get("/api/admin/services/{id}/containers", managed::containers, admin("Контейнеры сервиса"))
        .get("/api/admin/docker", managed::about, admin("Можно ли ставить сервисы"))
        .post("/api/admin/docker/install", managed::install, admin("Поставить сервис").takes::<managed::Install>())
        .get("/api/admin/people", people::list, admin("Люди и доступ"))
        .patch("/api/admin/people/{id}", people::edit, admin("Роль, возраст, блокировка").takes::<people::EditPerson>())
        .delete("/api/admin/people/{id}", people::remove, admin("Удалить человека"))
        .put("/api/admin/people/{id}/grants/{service}", people::grant, admin("Открыть или закрыть сервис").takes::<people::Grant>())
        .post("/api/admin/people/{id}/reset", people::reset_link, admin("Ссылка для нового пароля"))
        .get("/api/admin/invites", invites::list, admin("Приглашения"))
        .post("/api/admin/invites", invites::create, admin("Пригласить").takes::<invites::NewInvite>().gives::<invites::InviteInfo>())
        .delete("/api/admin/invites/{id}", invites::remove, admin("Отозвать приглашение"))
        .patch("/api/admin/home", people::rename_home, admin("Назвать дом").takes::<people::EditHome>())
        .get("/api/admin/storage", storage::overview, admin("Диски и здоровье"))
        .get("/api/admin/ost", ost::list, admin("Связки фильмов и саундтреков"))
        .put("/api/admin/ost/{service}/{title}", ost::pin, admin("Закрепить саундтрек").takes::<ost::Pin>())
        .delete("/api/admin/ost/{service}/{title}", ost::unpin, admin("Снова искать самому"));
    api.part("OpenID Connect")
        .get("/.well-known/openid-configuration", oidc::discovery, open("Настройки провайдера"))
        .get("/oauth/jwks", oidc::jwks, open("Ключи подписи"))
        .get("/oauth/authorize", oidc::authorize, open("Начать вход в приложение"))
        .get("/oauth/continue/{id}", oidc::proceed, open("Продолжить начатый вход"))
        .get("/api/oauth/requests/{id}", oidc::request_info, open("Какое приложение просит войти"))
        .post("/api/oauth/requests/{id}", oidc::decide, person("Разрешить или отказать").takes::<oidc::Answer>())
        .post("/oauth/token", oidc::token, app("Обменять код, токен обновления или код телевизора"))
        .get("/oauth/userinfo", oidc::userinfo, open("Профиль по токену доступа"))
        .post("/oauth/userinfo", oidc::userinfo, open("Профиль по токену доступа"))
        .post("/oauth/revoke", oidc::revoke, app("Отозвать токен"))
        .post("/oauth/device", tv::start, open("Код для телевизора"))
        .get("/oauth/friends/{sub}", friends::app_list, app("Друзья человека"))
        .put("/oauth/friends/{sub}/{friend}", friends::app_add, app("Позвать или принять"))
        .delete("/oauth/friends/{sub}/{friend}", friends::app_remove, app("Отказать или убрать"))
        .get("/oauth/friends/{sub}/link", friends::app_link, app("Ссылка для дружбы"))
        .post("/oauth/friends/{sub}/link", friends::app_new_link, app("Новая ссылка"))
}

/// Описание API: для `/api/openapi.json` и проверки в тестах.
pub fn docs() -> Value {
    api().finish().1
}

pub fn router(st: &AppState) -> anyhow::Result<Router> {
    let (routes, docs) = api().finish();
    let docs = std::sync::Arc::new(docs);
    let routes = routes
        .route("/api/openapi.json", axum::routing::get(move || std::future::ready(Json(docs.as_ref().clone()))))
        .layer(DefaultBodyLimit::max(256 << 10))
        // Фотография с телефона и тело запроса к агенту больше обычного JSON
        .route("/api/me/avatar", axum::routing::put(accounts::put_avatar).layer(DefaultBodyLimit::max(accounts::AVATAR_LIMIT)));
    let site = web::site(routes, st.config.static_dir.as_deref())?;
    Ok(site
        .layer(middleware::from_fn_with_state(st.clone(), auth::same_origin))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn_with_state(st.clone(), web::guard))
        .layer(TraceLayer::new_for_http())
        .with_state(st.clone()))
}

/// Ждёт базу и доводит схему: Postgres в соседнем контейнере поднимается дольше.
pub async fn connect(url: &str) -> anyhow::Result<PgPool> {
    let options = sqlx::postgres::PgPoolOptions::new().max_connections(20).acquire_timeout(std::time::Duration::from_secs(30));
    let db = options.connect(url).await.map_err(|e| anyhow::anyhow!("the database is not available: {e}"))?;
    MIGRATOR.run(&db).await?;
    Ok(db)
}
