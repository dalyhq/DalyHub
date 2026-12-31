//! Перенос людей с прежнего сайта.

mod common;

use common::*;
use dalyhub_server::{MIGRATOR, import};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

fn source() -> import::People {
    let at = "2025-03-01T00:00:00Z";
    serde_json::from_value(json!({
        "people": [
            {"id": person(1), "name": "Мира Ланская", "handle": "Mira", "email": "mira@lesnaya.example", "emailVerified": true, "admin": true, "createdAt": at},
            {"id": person(2), "name": "Лев Орлов", "createdAt": at},
            {"id": person(3), "name": "Тая Венгер", "handle": "taya", "createdAt": at},
            {"id": person(4), "name": "Павел Рощин", "handle": "pavel", "createdAt": at, "disabledAt": at},
        ],
        "identities": [
            {"userId": person(1), "provider": "google", "subject": "g-1", "email": "mira@lesnaya.example", "createdAt": at},
            {"userId": person(1), "provider": "discord", "subject": "d-1", "createdAt": at},
            {"userId": person(2), "provider": "telegram", "subject": "t-2", "createdAt": at},
        ],
        "passkeys": [{"userId": person(2), "credentialId": "zz", "name": "Старый ключ", "credential": {}, "createdAt": at}],
        // Дружба может прийти с обеих сторон
        "friends": [{"a": person(1), "b": person(2), "since": at}, {"a": person(2), "b": person(1), "since": at}],
        "requests": [
            {"from": person(3), "to": person(1), "createdAt": at},
            {"from": person(2), "to": person(3), "createdAt": at, "declinedAt": at},
        ],
        "friendLinks": [{"userId": person(1), "code": "старая-ссылка", "createdAt": at}],
        "visits": [{"userId": person(2), "url": "https://cinema.lesnaya.example/api/auth/oidc/callback"}],
    }))
    .unwrap()
}
fn person(n: u8) -> Uuid {
    format!("10000000-0000-4000-8000-00000000000{n}").parse().unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn people_move_and_keep_their_sub(db: PgPool) {
    let app = app(db).await;
    let r = import::run(&app.st, source()).await.unwrap();
    assert_eq!((r.people, r.identities, r.passkeys, r.friendships, r.requests, r.links, r.grants), (4, 3, 0, 1, 2, 1, 0), "{:?}", r.notes);
    assert_eq!(r.notes.len(), 1, "{:?}", r.notes);
    let rows: Vec<(Uuid, String, String, Option<String>, bool)> =
        sqlx::query_as("SELECT id, handle, role, email, disabled_at IS NOT NULL FROM users ORDER BY id").fetch_all(&app.db).await.unwrap();
    assert_eq!(rows[0], (person(1), "mira".into(), "admin".into(), Some("mira@lesnaya.example".into()), false));
    assert_eq!((rows[1].0, rows[1].2.as_str(), rows[3].4), (person(2), "member", true));
    let ties: Vec<(Uuid, Uuid, String)> =
        sqlx::query_as("SELECT user_low, user_high, status FROM friendships ORDER BY user_low, user_high")
            .fetch_all(&app.db)
            .await
            .unwrap();
    let ties: Vec<(Uuid, Uuid, &str)> = ties.iter().map(|(a, b, s)| (*a, *b, s.as_str())).collect();
    assert_eq!(
        ties,
        [(person(1), person(2), "friends"), (person(1), person(3), "pending_high_to_low"), (person(2), person(3), "declined_by_high")]
    );
    assert_eq!(
        app.get(&Who::default(), "/api/friends/links/%D1%81%D1%82%D0%B0%D1%80%D0%B0%D1%8F-%D1%81%D1%81%D1%8B%D0%BB%D0%BA%D0%B0")
            .await
            .ok()
            .json()["name"],
        "Мира Ланская"
    );
    // Люди уже есть, поэтому страница первой настройки закрыта
    assert_eq!(app.get(&Who::default(), "/api/bootstrap").await.ok().json()["setup"], json!(false));

    // Администратор вошёл, подключил кино и повторил перенос: открылся доступ тем, кто в кино уже ходил
    let token = dalyhub_server::accounts::reset_token(&app.st, person(1)).await.unwrap();
    app.post(&Who::default(), &format!("/api/auth/reset/{token}"), json!({"password": PASSWORD})).await.ok();
    let who = app.browser("/api/auth/login", json!({"login": "mira", "password": PASSWORD})).await;
    let mira = Person { id: person(1), who };
    let fake = fake("dalycinema", "cinema.lesnaya.example").await;
    let c = app.pair(&mira, &fake).await;
    let r = import::run(&app.st, source()).await.unwrap();
    assert_eq!((r.people, r.identities, r.friendships, r.requests, r.links, r.grants), (0, 0, 0, 0, 0, 1));
    let open: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT user_id, service_id FROM service_grants").fetch_all(&app.db).await.unwrap();
    assert_eq!(open, [(person(2), c.id)]);
}
