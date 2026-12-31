//! Вход: первый администратор, приглашения, OpenID Connect и телевизор.

mod common;

use common::*;
use dalyhub_server::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;

const SCOPE: &str = "openid profile email friends offline_access";

#[sqlx::test(migrator = "MIGRATOR")]
async fn first_person_becomes_the_admin(db: PgPool) {
    let app = app(db).await;
    let nobody = Who::default();
    let boot = app.get(&nobody, "/api/bootstrap").await.ok().json();
    assert_eq!((&boot["setup"], &boot["setupCode"], &boot["me"]), (&json!(true), &json!(true), &Value::Null));

    let form = |code: &str| json!({"setup": {"code": code}, "name": "Мира", "handle": "mira", "password": PASSWORD});
    app.post(&nobody, "/api/auth/register", form("не тот")).await.fails(403, "bad_setup_code");
    let mira = app.mira().await;
    app.post(&nobody, "/api/auth/register", form("сосна-1024")).await.fails(409, "already_set_up");
    app.post(&nobody, "/api/auth/register", json!({"name": "Чужой", "handle": "stranger", "password": PASSWORD}))
        .await
        .fails(403, "no_account");

    let boot = app.get(&mira.who, "/api/bootstrap").await.ok().json();
    assert_eq!((&boot["home"], &boot["me"]["role"], &boot["setup"]), (&json!("Дом на Лесной"), &json!("admin"), &json!(false)));
    let who = app.browser("/api/auth/login", json!({"login": "MIRA@lesnaya.example", "password": PASSWORD})).await;
    app.post(&nobody, "/api/auth/login", json!({"login": "mira", "password": "не тот пароль"})).await.fails(401, "wrong_password");
    app.post(&who, "/api/auth/logout", json!({})).await.ok();
    assert_eq!(app.get(&who, "/api/me").await.status, 401);
    assert_eq!(app.get(&mira.who, "/api/me").await.status, 200);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn foreign_page_cannot_use_the_cookie(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let req = axum::http::Request::post("/api/friends/link")
        .header("origin", "https://zlo.example")
        .header("host", "hub.lesnaya.example")
        .header("cookie", mira.who.cookie.as_ref().unwrap())
        .body(axum::body::Body::empty())
        .unwrap();
    let res = tower::ServiceExt::oneshot(app.router.clone(), req).await.unwrap();
    assert_eq!(res.status(), 403);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invite_opens_services_and_makes_friends(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let cinema = fake("dalycinema", "cinema.lesnaya.example").await;
    let wave = fake("dalywave", "wave.lesnaya.example").await;
    let (cinema, wave) = (app.pair(&mira, &cinema).await, app.pair(&mira, &wave).await);

    let made =
        app.post(&mira.who, "/api/admin/invites", json!({"role": "kid", "maxAgeRating": 12, "services": [cinema.id]})).await.ok().json();
    let code = made["code"].as_str().unwrap();
    assert_eq!(made["url"], format!("{HUB}/i/{code}"));
    let seen = app.get(&Who::default(), &format!("/api/invites/{code}")).await.ok().json();
    assert_eq!((&seen["name"], seen["services"].as_array().unwrap().len()), (&json!("Мира Ланская"), 1));

    let form = |handle: &str| json!({"invite": code, "name": "Ника Ланская", "handle": handle, "password": PASSWORD});
    let nika = app.browser("/api/auth/register", form("nika")).await;
    app.post(&Who::default(), "/api/auth/register", form("nika2")).await.fails(400, "bad_invite");
    let me = app.get(&nika, "/api/me").await.ok().json();
    assert_eq!((&me["role"], &me["maxAgeRating"]), (&json!("kid"), &json!(12)));
    assert_eq!(app.get(&nika, "/api/friends").await.ok().json()["friends"][0]["name"], "Мира Ланская");

    // Кино открыто, музыка — нет: вместо входа страница «ждём доступа»
    let token = app.sign_in(&nika, &cinema, SCOPE).await;
    assert!(token["id_token"].is_string());
    let to = app.get(&nika, &wave.authorize(SCOPE, "")).await.location();
    assert!(to.starts_with("/waiting?app="), "{to}");
    let to = app.get(&nika, &wave.authorize(SCOPE, "&prompt=none")).await.location();
    assert_eq!(param(&to, "error").as_deref(), Some("access_denied"));
    // Управление ребёнку закрыто
    assert_eq!(app.get(&nika, "/api/admin/people").await.status, 403);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn oidc_flow_gives_a_signed_identity(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let fake = fake("dalycinema", "cinema.lesnaya.example").await;
    let cinema = app.pair(&mira, &fake).await;
    let nobody = Who::default();

    let d = app.get(&nobody, "/.well-known/openid-configuration").await.ok().json();
    assert_eq!((&d["issuer"], &d["friends_endpoint"]), (&json!(HUB), &json!(format!("{HUB}/oauth/friends"))));
    assert!(d["scopes_supported"].as_array().unwrap().contains(&json!("friends")));

    // Не вошёл: тихий вход отказывает, обычный ведёт на страницу входа и потом продолжается с того же места
    let to = app.get(&nobody, &cinema.authorize(SCOPE, "&prompt=none")).await.location();
    assert_eq!((param(&to, "error").as_deref(), param(&to, "state").as_deref()), (Some("login_required"), Some("из сервиса")));
    let to = app.get(&nobody, &cinema.authorize(SCOPE, "")).await.location();
    let request = param(&to, "request").unwrap();
    assert_eq!(app.get(&nobody, &format!("/api/oauth/requests/{request}")).await.ok().json()["kind"], "dalycinema");
    let to = app.get(&mira.who, &format!("/oauth/continue/{request}")).await.location();
    assert!(to.starts_with(&cinema.redirect), "{to}");
    let code = param(&to, "code").unwrap();

    let t = app.exchange(&cinema, &code, VERIFIER).await.ok().json();
    let jwks = app.get(&nobody, "/oauth/jwks").await.ok().json();
    let c = verify(t["id_token"].as_str().unwrap(), &jwks);
    assert_eq!((&c["iss"], &c["aud"], &c["nonce"], &c["sub"]), (&json!(HUB), &json!(cinema.client_id), &json!("n-1"), &json!(mira.id)));
    assert_eq!((&c["roles"], &c["preferred_username"], &c["email"]), (&json!(["admin"]), &json!("mira"), &json!("mira@lesnaya.example")));
    let access = Who::bearer(t["access_token"].as_str().unwrap());
    assert_eq!(app.get(&access, "/oauth/userinfo").await.ok().json()["sub"], json!(mira.id));

    // Обновление меняет токен, а старый, вернувшийся позже, закрывает всю семью
    let refresh =
        async |token: &str| app.form(&cinema.client(), "/oauth/token", &[("grant_type", "refresh_token"), ("refresh_token", token)]).await;
    let first = t["refresh_token"].as_str().unwrap();
    let next = refresh(first).await.ok().json();
    let second = next["refresh_token"].as_str().unwrap();
    assert_ne!(first, second);
    sqlx::query("UPDATE oauth_refresh_tokens SET used_at = used_at - interval '10 minutes' WHERE used_at IS NOT NULL")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(refresh(first).await.json()["error"], "invalid_grant");
    assert_eq!(refresh(second).await.json()["error"], "invalid_grant");
    assert_eq!(app.get(&access, "/oauth/userinfo").await.status, 401);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn oidc_refuses_what_it_should(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let fake = fake("dalycinema", "cinema.lesnaya.example").await;
    let cinema = app.pair(&mira, &fake).await;

    // На чужой адрес не уходит даже ошибка
    let other = cinema.authorize(SCOPE, "").replace("cinema.lesnaya", "zlo.lesnaya");
    assert_eq!(app.get(&mira.who, &other).await.location(), "/error?code=invalid_redirect_uri");
    let plain = cinema.authorize(SCOPE, "").replace("code_challenge_method=S256", "code_challenge_method=plain");
    assert_eq!(param(&app.get(&mira.who, &plain).await.location(), "error").as_deref(), Some("invalid_request"));

    let code = app.code(&mira.who, &cinema, SCOPE).await;
    assert_eq!(app.exchange(&cinema, &code, &VERIFIER.replace('d', "x")).await.json()["error"], "invalid_grant");
    // Неудачная попытка сожгла код
    assert_eq!(app.exchange(&cinema, &code, VERIFIER).await.json()["error"], "invalid_grant");

    let code = app.code(&mira.who, &cinema, SCOPE).await;
    let stranger = Paired { secret: "dhs_чужой".into(), ..app.pair(&mira, &fake).await };
    let res = app.exchange(&stranger, &code, VERIFIER).await;
    assert_eq!((res.status.as_u16(), &res.json()["error"]), (401, &json!("invalid_client")));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn code_used_twice_closes_everything(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let fake = fake("dalycinema", "cinema.lesnaya.example").await;
    let cinema = app.pair(&mira, &fake).await;
    let code = app.code(&mira.who, &cinema, SCOPE).await;
    let t = app.exchange(&cinema, &code, VERIFIER).await.ok().json();
    let access = Who::bearer(t["access_token"].as_str().unwrap());
    app.get(&access, "/oauth/userinfo").await.ok();
    assert_eq!(app.exchange(&cinema, &code, VERIFIER).await.json()["error"], "invalid_grant");
    assert_eq!(app.get(&access, "/oauth/userinfo").await.status, 401);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn foreign_site_asks_for_consent(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let site = json!({"title": "Блог Миры", "publicUrl": "https://blog.lesnaya.example", "redirectUris": ["https://blog.lesnaya.example/callback"]});
    let made = app.post(&mira.who, "/api/admin/services/apps", site).await.ok().json();
    let blog = Paired {
        id: made["id"].as_str().unwrap().parse().unwrap(),
        client_id: made["clientId"].as_str().unwrap().into(),
        secret: made["clientSecret"].as_str().unwrap().into(),
        token: String::new(),
        redirect: "https://blog.lesnaya.example/callback".into(),
    };
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[]).await;
    let to = app.get(&lev.who, &blog.authorize("openid profile", "")).await.location();
    let request = param(&to, "request").unwrap();
    assert!(to.starts_with("/consent"), "{to}");
    let answer = app.post(&lev.who, &format!("/api/oauth/requests/{request}"), json!({"approve": true})).await.ok().json();
    let code = param(answer["redirect"].as_str().unwrap(), "code").unwrap();
    let t = app.exchange(&blog, &code, VERIFIER).await.ok().json();
    // Почту сайт не просил
    let c = verify(t["id_token"].as_str().unwrap(), &app.get(&lev.who, "/oauth/jwks").await.json());
    assert_eq!((&c["roles"], c.get("email")), (&json!([]), None));
    // Второй раз не спрашивает, пока человек не отзовёт
    let to = app.get(&lev.who, &blog.authorize("openid profile", "")).await.location();
    assert!(param(&to, "code").is_some(), "{to}");
    let apps = app.get(&lev.who, "/api/me/apps").await.ok().json();
    app.call(&lev.who, "DELETE", &format!("/api/me/apps/{}", apps["items"][0]["id"].as_str().unwrap()), Value::Null).await.ok();
    assert!(app.get(&lev.who, &blog.authorize("openid profile", "")).await.location().starts_with("/consent"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn six_digits_sign_the_tv_in_everywhere(db: PgPool) {
    use dalyhub_server::crypto::pkce_challenge;
    let app = app(db).await;
    let mira = app.mira().await;
    let (cinema, wave) = (fake("dalycinema", "cinema.lesnaya.example").await, fake("dalywave", "wave.lesnaya.example").await);
    let (cinema, wave) = (app.pair(&mira, &cinema).await, app.pair(&mira, &wave).await);
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[cinema.id]).await;
    let tv = Who::default();

    let start = app
        .form(
            &tv,
            "/oauth/device",
            &[("device_name", "Телевизор в гостиной"), ("platform", "androidtv"), ("code_challenge", &pkce_challenge(VERIFIER))],
        )
        .await
        .ok()
        .json();
    let digits = start["user_code"].as_str().unwrap();
    assert!(digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()));
    let poll = async || {
        let fields =
            [("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", start["device_code"].as_str().unwrap())];
        app.form(&tv, "/oauth/token", &fields).await
    };
    assert_eq!(poll().await.json()["error"], "authorization_pending");
    assert_eq!(poll().await.json()["error"], "slow_down");

    app.get(&lev.who, "/api/tv/pair/000000").await.fails(400, "bad_code");
    let spaced = format!("/api/tv/pair/{}%20{}", &digits[..3], &digits[3..]);
    let seen = app.get(&lev.who, &spaced).await.ok().json();
    assert_eq!((&seen["deviceName"], seen["services"].as_array().unwrap().len()), (&json!("Телевизор в гостиной"), 1));
    app.post(&lev.who, &spaced, json!({"approve": true})).await.ok();
    app.post(&lev.who, &spaced, json!({"approve": true})).await.fails(400, "bad_code");

    let t = poll().await.ok().json();
    assert_eq!(poll().await.json()["error"], "expired_token");
    let device = Who::bearer(t["access_token"].as_str().unwrap());
    assert_eq!(app.get(&device, "/api/me").await.ok().json()["handle"], "lev");
    // Код только в тот сервис, куда Льва пускают; меняет его сам сервис
    let services = t["services"].as_array().unwrap();
    assert_eq!((services.len(), &services[0]["service_id"]), (1, &json!(cinema.id)), "{services:?}");
    let for_tv = Paired { redirect: "urn:dalyhub:device".into(), ..cinema };
    let token = app.exchange(&for_tv, services[0]["code"].as_str().unwrap(), VERIFIER).await.ok().json();
    assert!(token["refresh_token"].is_string());

    // Музыку открыли позже: телевизор берёт код сам, без новых цифр
    app.call(&mira.who, "PUT", &format!("/api/admin/people/{}/grants/{}", lev.id, wave.id), json!({"role": "member"})).await.ok();
    let more = app.post(&device, "/api/devices/codes", json!({"codeChallenge": pkce_challenge(VERIFIER)})).await.ok().json();
    assert_eq!(more["services"].as_array().unwrap().len(), 2);
    app.post(&lev.who, "/api/devices/codes", json!({"codeChallenge": pkce_challenge(VERIFIER)})).await.fails(403, "not_a_device");
}
