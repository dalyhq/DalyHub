//! Друзья: договор, который уже знают DalyCinema и DalyWave, и чем они заняты.

mod common;

use common::*;
use dalyhub_server::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;

#[sqlx::test(migrator = "MIGRATOR")]
async fn friends_endpoint_keeps_the_old_contract(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let fake = fake("dalycinema", "cinema.lesnaya.example").await;
    let c = app.pair(&mira, &fake).await;
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[c.id]).await;
    let taya = app.guest(&mira, "Тая Венгер", "taya", &[c.id]).await;
    let at = |who: &Person, tail: &str| format!("/oauth/friends/{}{tail}", who.id);
    let app_ = c.client();

    // Без секрета — 401, без согласия человека на друзей — 403
    assert_eq!(app.get(&Who::client(&c.client_id, "чужой"), &at(&lev, "")).await.status, 401);
    let res = app.get(&app_, &at(&lev, "")).await;
    assert_eq!((res.status.as_u16(), &res.json()["error"]), (403, &json!("insufficient_scope")));
    for p in [&mira, &lev, &taya] {
        app.sign_in(&p.who, &c, "openid profile friends").await;
    }
    let both = |v: Value| -> Vec<(String, usize)> {
        v.as_object().unwrap().iter().map(|(k, l)| (k.clone(), l.as_array().unwrap().len())).collect()
    };

    // Приглашение уже подружило каждого с Мирой. Лев зовёт Таю, она отвечает взаимностью
    let r = app.call(&app_, "PUT", &at(&lev, &format!("/{}", taya.id)), json!({})).await.ok().json();
    assert_eq!(r["relation"], "outgoing");
    let hers = app.get(&app_, &at(&taya, "")).await.ok().json();
    assert_eq!(hers["incoming"][0]["name"], "Лев Орлов");
    assert_eq!(hers["incoming"][0].get("presence"), None, "у запросов занятости нет");
    let r = app.call(&app_, "PUT", &at(&taya, &format!("/{}", lev.id)), json!({})).await.ok().json();
    assert_eq!(r["relation"], "friend");
    let his = app.get(&app_, &at(&lev, "")).await.ok().json();
    assert_eq!(both(his.clone()).iter().map(|(_, n)| n).sum::<usize>(), 2);
    let friend = his["friends"].as_array().unwrap().iter().find(|f| f["sub"] == json!(taya.id)).unwrap();
    assert_eq!(friend.get("presence"), Some(&Value::Null));
    assert!(friend["since"].is_string() && friend.get("picture").is_some());

    // Отказ отправителю не виден, повторный запрос человека не тревожит
    app.send(&app_, "DELETE", &at(&lev, &format!("/{}", taya.id)), "", String::new()).await.ok();
    app.call(&app_, "PUT", &at(&lev, &format!("/{}", taya.id)), json!({})).await.ok();
    app.send(&app_, "DELETE", &at(&taya, &format!("/{}", lev.id)), "", String::new()).await.ok();
    assert_eq!(app.get(&app_, &at(&lev, "")).await.ok().json()["outgoing"][0]["sub"], json!(taya.id));
    app.call(&app_, "PUT", &at(&lev, &format!("/{}", taya.id)), json!({})).await.ok();
    assert_eq!(app.get(&app_, &at(&taya, "")).await.ok().json()["incoming"], json!([]));

    // Ссылка постоянная, замена гасит прежнюю
    let link = app.get(&app_, &at(&lev, "/link")).await.ok().json();
    let code = link["code"].as_str().unwrap().to_string();
    assert_eq!(link["url"], format!("{HUB}/friends/{code}"));
    app.post(&taya.who, &format!("/api/friends/links/{code}"), json!({})).await.ok();
    assert_eq!(app.get(&app_, &at(&taya, "")).await.ok().json()["friends"].as_array().unwrap().len(), 2);
    app.post(&lev.who, "/api/friends/link", json!({})).await.ok();
    assert_eq!(app.get(&Who::default(), &format!("/api/friends/links/{code}")).await.status, 404);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn private_session_hides_what_a_person_does(db: PgPool) {
    let app = app(db).await;
    let mira = app.mira().await;
    let fake = fake("dalycinema", "cinema.lesnaya.example").await;
    let c = app.pair(&mira, &fake).await;
    let lev = app.guest(&mira, "Лев Орлов", "lev", &[c.id]).await;
    app.sign_in(&mira.who, &c, "openid profile friends").await;

    let doing = json!({"sub": lev.id, "activity": {"label": "Смотрит «Пустыню Аш»", "roomUrl": "https://cinema.lesnaya.example/watch/ash?room=1",
        "appUrl": "https://zlo.example"}});
    app.post(&c.bridge(), "/api/bridge/presence", doing).await.ok();
    let seen = async || app.get(&mira.who, "/api/friends").await.ok().json()["friends"][0].clone();
    let wire = async || app.get(&c.client(), &format!("/oauth/friends/{}", mira.id)).await.ok().json()["friends"][0]["presence"].clone();
    let p = seen().await;
    assert_eq!((&p["presence"]["label"], &p["presence"]["appUrl"]), (&json!("Смотрит «Пустыню Аш»"), &Value::Null));
    assert_eq!(
        wire().await,
        json!({"service": "cinema", "label": "Смотрит «Пустыню Аш»", "roomUrl": "https://cinema.lesnaya.example/watch/ash?room=1"})
    );

    app.call(&lev.who, "PUT", "/api/me/private", json!({"on": true})).await.ok();
    assert_eq!((seen().await.get("presence"), wire().await), (None, Value::Null));
    // Об этом узнаёт и сервис: пока идёт приватная сессия, он не пишет историю
    app.work().await;
    assert_eq!(fake.asked("people").last().unwrap()["privateSession"], json!(true));

    app.post(&c.bridge(), "/api/bridge/private", json!({"sub": lev.id, "on": false})).await.ok();
    assert_eq!(wire().await["service"], "cinema");
    app.post(&c.bridge(), "/api/bridge/presence", json!({"sub": lev.id, "activity": null})).await.ok();
    assert_eq!(wire().await, Value::Null);
    // О чужих сервис рассказать не может
    let taya = app.guest(&mira, "Тая Венгер", "taya", &[]).await;
    assert_eq!(app.post(&c.bridge(), "/api/bridge/presence", json!({"sub": taya.id, "activity": null})).await.status, 404);
}
