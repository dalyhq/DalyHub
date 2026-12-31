//! Сервисы: подключение по коду, мост, гостиная, поиск, саундтреки, адреса и доступ.

mod common;

use std::time::Duration;

use common::*;
use dalyhub_server::{MIGRATOR, bridge, services::Service};
use serde_json::{Value, json};
use sqlx::PgPool;

fn saito() -> Value {
    json!({"id": "saito-207", "kind": "episode", "title": "Станция Сайто", "line": "2 сезон, 7 серия", "subtitle": "Обратный поезд",
        "coverUrl": "/images/saito.webp", "stillUrl": "https://cinema.lesnaya.example/images/saito.webp", "progress": 0.62, "remainingMs": 1_080_000,
        "updatedAt": "2026-12-30T20:14:00Z", "appUrl": "dalycinema://play/saito?episode=207", "webUrl": "https://cinema.lesnaya.example/watch/saito?e=207",
        "titleId": "saito"})
}
fn album() -> Value {
    json!({"id": "ost-saito", "title": "Станция Сайто: музыка из сериала", "artist": "Юки Танабэ", "trackCount": 18, "coverUrl": "/images/saito.webp",
        "tracks": [{"title": "Платформа девять"}], "confidence": 0.96, "appUrl": "dalywave://play?type=album&id=ost-saito",
        "webUrl": "https://wave.lesnaya.example/album/ost-saito"})
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn code_connects_a_service_once(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let cinema = fake("dalycinema", "cinema.lesnaya.example").await;
    let nobody = Who::default();

    let made = app.post(&mira.who, "/api/admin/services/pair-codes", json!({"kind": "dalywave"})).await.ok().json();
    let code = made["code"].as_str().unwrap();
    assert!(code.starts_with("PAIR-") && code.len() == 14, "{code}");
    let ask = |code: &str, manifest: Value| json!({"code": code, "manifest": manifest});
    app.post(&nobody, "/api/services/pair", ask("PAIR-2222-2222", cinema.manifest())).await.fails(400, "bad_code");
    app.post(&nobody, "/api/services/pair", ask(code, cinema.manifest())).await.fails(400, "other_kind");

    // Код человек набирает как придётся, а срабатывает он один раз
    let made = app.post(&mira.who, "/api/admin/services/pair-codes", json!({})).await.ok().json();
    let code = made["code"].as_str().unwrap();
    let typed = code.replace('-', " ").to_lowercase();
    let r = app.post(&nobody, "/api/services/pair", ask(&typed, cinema.manifest())).await.ok().json();
    assert_eq!((&r["hubName"], &r["oidcIssuer"]), (&json!("Дом на Лесной"), &json!(HUB)));
    assert!(r["bridgeToken"].as_str().unwrap().starts_with("dhb_"));
    app.post(&nobody, "/api/services/pair", ask(code, cinema.manifest())).await.fails(400, "bad_code");
    let state = app.get(&mira.who, &format!("/api/admin/services/pair-codes/{code}")).await.ok().json();
    assert_eq!(state["service"]["title"], "DalyCinema");

    // Секретов в базе нет: только отпечатки
    let row: (Vec<u8>, Vec<u8>) =
        sqlx::query_as("SELECT c.secret_hash, s.bridge_token_hash FROM oauth_clients c JOIN services s ON s.id = c.service_id")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(row, (fingerprint(r["oidcClientSecret"].as_str().unwrap()), fingerprint(r["bridgeToken"].as_str().unwrap())));

    // Подключили тот же сервис заново: карточка та же, старые ключи не действуют
    let again = app.pair(&mira, &cinema).await;
    assert_eq!(json!(again.id), r["serviceId"]);
    let old = Who::bearer(r["bridgeToken"].as_str().unwrap());
    assert_eq!(app.post(&old, "/api/bridge/changed", json!({"what": ["feed"]})).await.status, 401);
    app.post(&again.bridge(), "/api/bridge/changed", json!({"what": ["feed", "что-то новое"]})).await.ok();
    let items = app.get(&mira.who, "/api/admin/services").await.ok().json()["items"].clone();
    assert_eq!(items.as_array().unwrap().len(), 1);

    // Свой адрес для Хаба прислал сам сервис; о Хабе ему по-прежнему говорят то, что видят люди
    assert_eq!(items[0]["internalUrl"], json!(cinema.url));
    let made = app.post(&mira.who, "/api/admin/services/pair-codes", json!({})).await.ok().json();
    let mut inside = ask(made["code"].as_str().unwrap(), cinema.manifest());
    inside["internalUrl"] = json!("cinema:8500");
    app.post(&nobody, "/api/services/pair", inside.clone()).await.fails(400, "bad_address");
    inside["internalUrl"] = json!("http://cinema:8500");
    assert_eq!(app.post(&nobody, "/api/services/pair", inside).await.ok().json()["hubUrl"], HUB);
    let card = app.call(&mira.who, "PATCH", &format!("/api/admin/services/{}", again.id), json!({"internalUrl": null})).await.ok().json();
    assert_eq!(card["internalUrl"], Value::Null);
}

/// Прежних людей сервис переводит на Хаб, только если Хаб их уже знает.
#[sqlx::test(migrator = "MIGRATOR")]
async fn service_learns_who_has_moved(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let c = app.pair(&mira, &fake("dalycinema", "cinema.lesnaya.example").await).await;
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[]).await;
    let ask = json!({"subs": [mira.id, uuid::Uuid::now_v7(), lev.id]});
    let known = app.post(&c.bridge(), "/api/bridge/people/known", ask.clone()).await.ok().json();
    let mut subs: Vec<&str> = known["subs"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let mut both = [mira.id.to_string(), lev.id.to_string()];
    subs.sort_unstable();
    both.sort_unstable();
    assert_eq!(subs, both);
    app.post(&mira.who, "/api/bridge/people/known", ask).await.fails(401, "unauthorized");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn home_gathers_shelves_and_waits_for_no_one(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let (cinema, wave) = (fake("dalycinema", "cinema.lesnaya.example").await, fake("dalywave", "wave.lesnaya.example").await);
    let (c, w) = (app.pair(&mira, &cinema).await, app.pair(&mira, &wave).await);
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[c.id]).await;
    app.post(
        &lev.who,
        &format!("/api/friends/links/{}", app.get(&mira.who, "/api/friends/link").await.ok().json()["code"].as_str().unwrap()),
        json!({}),
    )
    .await
    .ok();

    cinema.set("feed", json!({"items": [saito()], "news": "Вышла 8-я серия"}));
    cinema.set(
        "rooms",
        json!({"items": [{"id": "r1", "title": "Последний вагон", "people": [lev.id, uuid::Uuid::now_v7()], "guests": 1,
        "appUrl": "javascript:alert(1)", "webUrl": "https://zlo.example/"}]}),
    );
    wave.set(
        "feed",
        json!({"items": [{"id": "ost-saito", "kind": "album", "title": "Станция Сайто: музыка из сериала", "titleId": "ost-saito",
        "updatedAt": "2026-12-31T08:00:00Z", "webUrl": "https://wave.lesnaya.example/album/ost-saito"}]}),
    );
    wave.set("ost-lookup", album());

    let home = app.get(&mira.who, "/api/home").await.ok().json();
    let resume = home["resume"].as_array().unwrap();
    assert_eq!(resume.iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["ost-saito", "saito-207"]);
    // Чужие адреса Хаб не раздаёт: приложение пропало, а сайт заменён на адрес самого сервиса
    let room = &home["rooms"][0];
    assert_eq!((&room["appUrl"], &room["webUrl"]), (&Value::Null, &json!("https://cinema.lesnaya.example")));
    assert_eq!((&room["people"][0]["name"], &room["others"]), (&json!("Лев Орлов"), &json!(2)));
    assert_eq!((&cinema.asked("feed")[0]["sub"], &cinema.asked("feed")[0]["lang"]), (&json!(mira.id), &json!("ru")));
    assert_eq!(home["services"][0]["news"], "Вышла 8-я серия");

    // Картинку Хаб отдаёт сам и только подписанную
    let cover = resume[1]["coverUrl"].as_str().unwrap();
    assert!(cover.starts_with("/api/images/"), "{cover}");
    let picture = app.get(&mira.who, cover).await.ok();
    assert_eq!((picture.headers["content-type"].to_str().unwrap(), picture.text.as_str()), ("image/webp", "картинка"));
    assert_eq!(app.get(&mira.who, &cover.replace("saito.webp", "page.webp")).await.status, 404);
    assert_eq!(app.get(&Who::default(), cover).await.status, 401);

    // Саундтрек нашёлся в фоне: у фильма есть альбом, у альбома — фильм
    app.work().await;
    let home = app.get(&mira.who, "/api/home").await.ok().json();
    assert_eq!(home["resume"][1]["ost"]["title"], "Станция Сайто: музыка из сериала");
    assert_eq!(home["resume"][0]["film"]["title"], "Станция Сайто");
    // Льву музыка закрыта: о ней он не узнаёт
    let his = app.get(&lev.who, "/api/home").await.ok().json();
    assert_eq!((his["services"].as_array().unwrap().len(), &his["resume"][0]["ost"]), (1, &Value::Null));

    // Сервис задумался: через 400 мс человек видит прежнее
    cinema.slow(Duration::from_secs(3));
    app.post(&c.bridge(), "/api/bridge/changed", json!({"what": ["feed", "rooms"]})).await.ok();
    let start = std::time::Instant::now();
    let home = app.get(&mira.who, "/api/home").await.ok().json();
    assert!(start.elapsed() < Duration::from_millis(900), "{:?}", start.elapsed());
    assert_eq!(home["resume"].as_array().unwrap().len(), 2);
    let late: Vec<bool> = home["services"].as_array().unwrap().iter().map(|s| s["late"].as_bool().unwrap()).collect();
    assert_eq!(late, [true, false], "{}", w.id);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn search_puts_the_film_next_to_its_soundtrack(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let (cinema, wave) = (fake("dalycinema", "cinema.lesnaya.example").await, fake("dalywave", "wave.lesnaya.example").await);
    let (c, w) = (app.pair(&mira, &cinema).await, app.pair(&mira, &wave).await);
    cinema.set("search", json!({"items": [{"id": "saito", "kind": "series", "title": "Станция Сайто", "titleId": "saito", "year": 2024, "composer": "Юки Танабэ",
        "webUrl": "https://cinema.lesnaya.example/title/saito"}]}));
    wave.set("ost-lookup", album());
    let found = app.get(&mira.who, "/api/search?q=%D1%81%D0%B0%D0%B9%D1%82%D0%BE").await.ok().json();
    assert_eq!((&found["duet"]["film"]["title"], &found["duet"]["ost"]["artist"]), (&json!("Станция Сайто"), &json!("Юки Танабэ")));
    let asked = &wave.asked("ost-lookup")[0];
    assert_eq!((&asked["title"], &asked["year"], &asked["composer"]), (&json!("Станция Сайто"), &json!("2024"), &json!("Юки Танабэ")));

    // Сам DalyCinema спрашивает тот же саундтрек для страницы фильма
    let own = app.get(&c.bridge(), "/api/bridge/ost?titleId=saito&title=%D0%A1&year=2024").await.ok().json();
    assert_eq!(own["soundtrack"]["id"], "ost-saito");

    // Администратор говорит «саундтрека нет», и поиск его больше не предлагает
    let at = format!("/api/admin/ost/{}/saito", c.id);
    app.call(&mira.who, "PUT", &at, json!({"title": "Станция Сайто", "soundtrack": null})).await.ok();
    assert_eq!(app.get(&mira.who, "/api/search?q=%D1%81%D0%B0%D0%B9%D1%82%D0%BE").await.ok().json()["duet"], Value::Null);
    let by_hand = json!({"title": "Станция Сайто", "soundtrack": {"serviceId": w.id, "id": "ost-saito", "title": "Станция Сайто"}});
    app.call(&mira.who, "PUT", &at, by_hand).await.ok();
    assert_eq!(app.get(&mira.who, "/api/admin/ost").await.ok().json()["items"][0]["pinned"], json!(true));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn new_address_waits_for_the_admin(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let cinema = fake("dalycinema", "cinema.lesnaya.example").await;
    let c = app.pair(&mira, &cinema).await;
    let mut manifest = cinema.manifest();
    manifest["publicUrl"] = json!("https://kino.lesnaya.example");
    cinema.set("manifest", manifest);
    let s = Service::find(&app.db, c.id).await.unwrap();
    bridge::poll(&app.st, &s).await.unwrap();

    let list = async || app.get(&mira.who, "/api/admin/services").await.ok().json()["items"][0].clone();
    let seen = list().await;
    assert_eq!((&seen["url"], &seen["pendingUrl"]), (&json!("https://cinema.lesnaya.example"), &json!("https://kino.lesnaya.example")));
    assert_eq!(app.get(&mira.who, "/api/notifications").await.ok().json()["items"][0]["topic"], "services");
    // Пока не подтверждено, вход идёт по старому адресу
    assert!(param(&app.get(&mira.who, &c.authorize("openid", "")).await.location(), "code").is_some());

    app.post(&mira.who, &format!("/api/admin/services/{}/address", c.id), json!({"approve": true})).await.ok();
    let seen = list().await;
    assert_eq!((&seen["url"], &seen["pendingUrl"]), (&json!("https://kino.lesnaya.example"), &Value::Null));
    // Вместе с адресом переехал и вход: по прежнему адресу код больше не выдают
    assert_eq!(app.get(&mira.who, &c.authorize("openid", "")).await.location(), "/error?code=invalid_redirect_uri");
    let moved = Paired { redirect: "https://kino.lesnaya.example/api/auth/oidc/callback".into(), ..c };
    assert!(param(&app.get(&mira.who, &moved.authorize("openid", "")).await.location(), "code").is_some());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn silent_service_goes_red_and_the_admin_learns(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let cinema = fake("dalycinema", "cinema.lesnaya.example").await;
    let c = app.pair(&mira, &cinema).await;
    *cinema.token.lock().unwrap() = "другой".into();
    sqlx::query("UPDATE services SET last_seen_at = now() - interval '20 minutes'").execute(&app.db).await.unwrap();
    bridge::poll(&app.st, &Service::find(&app.db, c.id).await.unwrap()).await.unwrap_err();
    let list = app.get(&mira.who, "/api/admin/services").await.ok().json();
    assert_eq!(list["items"][0]["status"], "down");
    assert_eq!(app.get(&mira.who, "/api/notifications").await.ok().json()["items"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn access_is_taken_away_at_once(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let cinema = fake("dalycinema", "cinema.lesnaya.example").await;
    let c = app.pair(&mira, &cinema).await;
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[c.id]).await;
    app.work().await;
    let t = app.sign_in(&lev.who, &c, "openid profile offline_access").await;
    let access = Who::bearer(t["access_token"].as_str().unwrap());
    app.get(&access, "/oauth/userinfo").await.ok();

    app.call(&mira.who, "PUT", &format!("/api/admin/people/{}/grants/{}", lev.id, c.id), json!({"role": null})).await.ok();
    assert_eq!(app.get(&access, "/oauth/userinfo").await.status, 401);
    app.work().await;
    let told = cinema.asked("people");
    let last = told.iter().rfind(|p| p["sub"] == json!(lev.id)).unwrap();
    assert_eq!((&last["access"], &last["admin"]), (&json!(false), &json!(false)));

    // Последнего администратора не снять, себя не удалить
    let own = format!("/api/admin/people/{}", mira.id);
    app.call(&mira.who, "PATCH", &own, json!({"role": "member"})).await.fails(409, "last_admin");
    app.call(&mira.who, "DELETE", &own, Value::Null).await.fails(400, "yourself");
    app.call(&mira.who, "PATCH", &format!("/api/admin/people/{}", lev.id), json!({"disabled": true})).await.ok();
    assert_eq!(app.get(&lev.who, "/api/me").await.status, 401);
    app.call(&mira.who, "DELETE", &format!("/api/admin/people/{}", lev.id), Value::Null).await.ok();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn notices_reach_only_those_who_may_see_them(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let wave = fake("dalywave", "wave.lesnaya.example").await;
    let w = app.pair(&mira, &wave).await;
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[]).await;
    let note = json!({"to": [mira.id, lev.id], "topic": "release", "title": "Вышел альбом «Тихие комнаты»", "text": "Идрис Вале", "key": "album-1",
        "appUrl": "dalywave://album/1", "webUrl": "https://wave.lesnaya.example/album/1"});
    assert_eq!(app.post(&w.bridge(), "/api/bridge/notify", note.clone()).await.ok().json()["sent"], 1);
    app.post(&w.bridge(), "/api/bridge/notify", note).await.ok();
    let list = app.get(&mira.who, "/api/notifications").await.ok().json();
    let items: Vec<&Value> = list["items"].as_array().unwrap().iter().filter(|n| n["topic"] == "release").collect();
    assert_eq!((items.len(), &items[0]["appUrl"]), (1, &json!("dalywave://album/1")));
    let before = app.get(&mira.who, "/api/bootstrap").await.ok().json()["unread"].as_i64().unwrap();
    app.post(&mira.who, "/api/notifications/read", json!({"ids": [items[0]["id"]]})).await.ok();
    assert_eq!(app.get(&mira.who, "/api/bootstrap").await.ok().json()["unread"], json!(before - 1));
    assert!(app.get(&lev.who, "/api/notifications").await.ok().json()["items"].as_array().unwrap().iter().all(|n| n["topic"] != "release"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn every_route_is_described(db: PgPool) {
    let app = app(db).await;
    let doc = app.get(&Who::default(), "/api/openapi.json").await.ok().json();
    let source = include_str!("../src/lib.rs");
    let missing: Vec<&str> = source
        .split(".route(\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .filter(|path| path.starts_with("/api/") && *path != "/api/openapi.json" && doc["paths"].get(path).is_none())
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
}

/// Сервис видит только то, что есть у этого человека, и музыку получает только он.
#[sqlx::test(migrator = "MIGRATOR")]
async fn neighbours_and_music_follow_access(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let (photos, wave) = (fake("dalyphotos", "photos.lesnaya.example").await, fake("dalywave", "wave.lesnaya.example").await);
    let p = app.pair(&mira, &photos).await;
    let services =
        async |sub: uuid::Uuid| app.get(&p.bridge(), &format!("/api/bridge/services?sub={sub}")).await.ok().json()["items"].clone();
    let music = async |sub: uuid::Uuid, more: &str| app.get(&p.bridge(), &format!("/api/bridge/music{more}sub={sub}")).await;
    assert_eq!(services(mira.id).await, json!([]));
    music(mira.id, "?").await.fails(403, "no_music");

    // Прежняя версия DalyWave об умениях молчит: сосед есть, а музыки от него не ждут
    let old = app.pair(&mira, &wave).await;
    assert_eq!(services(mira.id).await[0]["abilities"], json!([]));
    music(mira.id, "?").await.fails(403, "no_music");
    let mut manifest = wave.manifest();
    manifest["abilities"] = json!(["music", "что-то новое"]);
    wave.set("manifest", manifest);
    app.post(&old.bridge(), "/api/bridge/changed", json!({"what": ["manifest"]})).await.ok();
    let seen = services(mira.id).await;
    assert_eq!(
        seen,
        json!([{"id": old.id, "kind": "dalywave", "title": "DalyWave", "url": "https://wave.lesnaya.example", "admin": true, "online": true,
            "abilities": ["music", "что-то новое"]}])
    );

    let song = |cover: &str| {
        json!({"id": "s1", "title": "Медный чайник", "artist": "Идрис Вале", "durationMs": 184_000, "ready": true, "coverUrl": cover,
            "appUrl": "dalywave://track/s1", "webUrl": "https://zlo.example/"})
    };
    let list = json!({"id": "liked", "kind": "liked", "title": "", "coverUrl": "https://zlo.example/1.jpg", "count": 3});
    wave.set("music", json!({"known": true, "songs": [song("/api/images/albums/1/500.jpg")], "lists": [list]}));
    wave.set("music/list", json!({"items": [song("//zlo.example/1.jpg")]}));
    let ready = |url: &str| json!({"status": "ready", "song": song("/c.jpg"), "url": url, "expiresAt": "2026-12-31T23:10:00Z", "mimeType": "audio/mpeg"});
    wave.set("music/song", ready("https://store.example/a?sig=1"));

    let shelf = music(mira.id, "?q=%D1%87%D0%B0%D0%B9%26x&limit=900&").await.ok().json();
    let got = &shelf["songs"][0];
    assert_eq!(got["coverUrl"], "https://wave.lesnaya.example/api/images/albums/1/500.jpg");
    assert_eq!((&got["webUrl"], &shelf["lists"][0]["coverUrl"]), (&json!("https://wave.lesnaya.example"), &Value::Null));
    let asked = &wave.asked("music")[0];
    assert_eq!((&asked["q"], &asked["limit"], &asked["sub"]), (&json!("чай&x"), &json!("50"), &json!(mira.id)));
    let songs = music(mira.id, "/list?id=liked&").await.ok().json();
    assert_eq!((&songs["items"][0]["id"], &songs["items"][0]["coverUrl"]), (&json!("s1"), &Value::Null));
    let sound = music(mira.id, "/song?id=s1&aac=true&").await.ok().json();
    assert_eq!((&sound["status"], &sound["url"]), (&json!("ready"), &json!("https://store.example/a?sig=1")));
    assert_eq!(wave.asked("music/song")[0]["aac"], "true");
    wave.set("music/song", ready("javascript:alert(1)"));
    music(mira.id, "/song?id=s1&").await.fails(503, "music_silent");
    wave.set("music/song", json!({"status": "waiting", "retryAfterMs": 3000}));
    assert_eq!(music(mira.id, "/song?id=s1&").await.ok().json(), json!({"status": "waiting", "retryAfterMs": 3000}));

    // Обычный человек: музыка появляется вместе с доступом и пропадает вместе с ним
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[p.id]).await;
    let grant = async |role: Value| {
        app.call(&mira.who, "PUT", &format!("/api/admin/people/{}/grants/{}", lev.id, old.id), json!({"role": role})).await.ok();
    };
    assert_eq!(services(lev.id).await, json!([]));
    music(lev.id, "?").await.fails(403, "no_music");
    grant(json!("member")).await;
    assert_eq!(services(lev.id).await[0]["admin"], false);
    music(lev.id, "?").await.ok();
    music(lev.id, &format!("?service={}&", p.id)).await.fails(403, "no_music");
    grant(Value::Null).await;
    music(lev.id, "/song?id=s1&").await.fails(403, "no_music");

    // О том, кого сам сервис не знает, он ничего не узнает; человеку этот маршрут закрыт
    let taya = app.guest(&mira, "Тая Вольная", "taya", &[old.id]).await;
    assert_eq!(services(taya.id).await, json!([]));
    music(taya.id, "?").await.fails(403, "no_music");
    app.get(&mira.who, &format!("/api/bridge/services?sub={}", mira.id)).await.fails(401, "unauthorized");
}

/// Кнопка саундтрека — только тому, кто сможет его открыть.
#[sqlx::test(migrator = "MIGRATOR")]
async fn soundtrack_needs_access_to_the_music(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let (cinema, wave) = (fake("dalycinema", "cinema.lesnaya.example").await, fake("dalywave", "wave.lesnaya.example").await);
    let (c, w) = (app.pair(&mira, &cinema).await, app.pair(&mira, &wave).await);
    wave.set("ost-lookup", album());
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[c.id]).await;
    let ost = async |more: String| {
        app.get(&c.bridge(), &format!("/api/bridge/ost?titleId=saito&title=Saito{more}")).await.ok().json()["soundtrack"]["id"].clone()
    };
    assert_eq!(ost(format!("&sub={}", lev.id)).await, Value::Null);
    assert_eq!(ost(format!("&sub={}", mira.id)).await, "ost-saito");
    assert_eq!(ost(format!("&sub={}", lev.id)).await, Value::Null);
    // Прежняя версия DalyCinema человека не называет
    assert_eq!(ost(String::new()).await, "ost-saito");
    app.call(&mira.who, "PUT", &format!("/api/admin/people/{}/grants/{}", lev.id, w.id), json!({"role": "member"})).await.ok();
    assert_eq!(ost(format!("&sub={}", lev.id)).await, "ost-saito");
}
