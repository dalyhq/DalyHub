//! Вход через Google, Apple, Discord, Twitch и Telegram. Адрес возврата у всех один: `<адрес Хаба>/api/auth/providers/<id>/callback`.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::Context;
use axum::{Form, extract::State, response::Redirect};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    accounts::{self, Newcomer, Ticket, clean_lang},
    auth::{self, Client, Me},
    config::{AppleApp, Config, OAuthApp},
    crypto::{b64_decode, jwt, pkce_challenge, random_token, read_pem},
    error::{AppError, AppResult, Path, Query},
    invites,
    live::What,
    oidc::{encode, with_params},
    ratelimit::HOUR,
    state::{AppState, ClientIp},
};

const COOKIE: &str = "dh_oauth";
const PATH: &str = "/api/auth/providers";
const TTL: Duration = Duration::from_secs(10 * 60);
const TELEGRAM: &str = "https://oauth.telegram.org";
const APPLE: &str = "https://appleid.apple.com";
/// Twitch отдаёт почту и портрет, только если попросить их явно
const TWITCH_CLAIMS: &str = r#"{"userinfo":{"email":null,"email_verified":null,"picture":null,"preferred_username":null}}"#;

struct Spec {
    id: &'static str,
    authorize: &'static str,
    token: &'static str,
    scope: &'static str,
    /// PKCE — тем, кто его понимает
    pkce: bool,
    /// Секрет в заголовке, а не в теле
    basic: bool,
}
const SPECS: [Spec; 5] = [
    Spec {
        id: "google",
        authorize: "https://accounts.google.com/o/oauth2/v2/auth",
        token: "https://oauth2.googleapis.com/token",
        scope: "openid email profile",
        pkce: true,
        basic: false,
    },
    Spec {
        id: "apple",
        authorize: "https://appleid.apple.com/auth/authorize",
        token: "https://appleid.apple.com/auth/token",
        scope: "name email",
        pkce: false,
        basic: false,
    },
    Spec {
        id: "discord",
        authorize: "https://discord.com/oauth2/authorize",
        token: "https://discord.com/api/oauth2/token",
        scope: "identify email",
        pkce: false,
        basic: false,
    },
    Spec {
        id: "telegram",
        authorize: "https://oauth.telegram.org/auth",
        token: "https://oauth.telegram.org/token",
        scope: "openid profile",
        pkce: true,
        basic: true,
    },
    Spec {
        id: "twitch",
        authorize: "https://id.twitch.tv/oauth2/authorize",
        token: "https://id.twitch.tv/oauth2/token",
        scope: "openid user:read:email",
        pkce: false,
        basic: false,
    },
];

fn app(config: &Config, id: &str) -> anyhow::Result<Option<OAuthApp>> {
    let p = &config.providers;
    Ok(match id {
        "google" => p.google.clone(),
        "discord" => p.discord.clone(),
        "twitch" => p.twitch.clone(),
        "telegram" => p.telegram.clone(),
        "apple" => p.apple.as_ref().map(apple_app).transpose()?,
        _ => None,
    })
}
/// У Apple нет постоянного секрета: вместо него — подпись своим ключом, хватает на пять минут.
fn apple_app(a: &AppleApp) -> anyhow::Result<OAuthApp> {
    let now = chrono::Utc::now().timestamp();
    let claims = json!({"iss": a.key.team_id, "iat": now, "exp": now + 300, "aud": APPLE, "sub": a.client_id});
    let head = json!({"alg": "ES256", "kid": a.key.key_id});
    Ok(OAuthApp { client_id: a.client_id.clone(), client_secret: jwt(&read_pem(&a.key.pem)?, &head, &claims)? })
}
/// Какие кнопки показывать на странице входа.
pub fn enabled(config: &Config) -> Vec<&'static str> {
    SPECS.iter().map(|s| s.id).filter(|id| app(config, id).is_ok_and(|a| a.is_some())).collect()
}

// ─── Начатые входы ───

#[derive(Clone)]
struct Started {
    provider: &'static str,
    verifier: String,
    nonce: String,
    purpose: Purpose,
}
#[derive(Clone)]
enum Purpose {
    Login {
        ticket: Option<Ticket>,
        request: Option<Uuid>,
        next: String,
        lang: &'static str,
    },
    /// Добавить способ входа к своему аккаунту
    Link(Uuid),
}
#[derive(Default)]
pub struct Pending(Mutex<HashMap<String, (Instant, Started)>>);
impl Pending {
    fn put(&self, state: String, started: Started) {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, (at, _)| at.elapsed() < TTL);
        map.insert(state, (Instant::now(), started));
    }
    fn take(&self, state: &str) -> Option<Started> {
        let found = self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(state);
        found.filter(|(at, _)| at.elapsed() < TTL).map(|(_, s)| s)
    }
}

/// Только путь внутри Хаба: иначе после входа можно было бы увести на чужой сайт.
pub fn local_path(next: Option<&str>) -> String {
    let ok = |p: &&str| p.starts_with('/') && !p.starts_with("//") && !p.contains(['\\', '\r', '\n', '\t']) && !p.starts_with("/api/");
    next.filter(ok).unwrap_or("/").to_string()
}
impl Purpose {
    fn fail(&self, code: &str) -> Redirect {
        let to = match self {
            Self::Link(_) => format!("/profile?error={code}"),
            Self::Login { ticket: Some(Ticket::Invite(i)), .. } => format!("/i/{}?error={code}", encode(i)),
            Self::Login { ticket: Some(Ticket::Setup { .. }), .. } => format!("/setup?error={code}"),
            Self::Login { request: Some(id), .. } => format!("/login?error={code}&request={id}"),
            Self::Login { next, .. } => format!("/login?error={code}&next={}", encode(next)),
        };
        Redirect::to(&to)
    }
}

#[derive(Deserialize)]
pub struct Start {
    #[serde(default)]
    link: Option<String>,
    invite: Option<String>,
    setup: Option<String>,
    home: Option<String>,
    request: Option<Uuid>,
    next: Option<String>,
    lang: Option<String>,
}
pub async fn start(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    me: Option<Me>,
    jar: CookieJar,
    Path(provider): Path<String>,
    Query(q): Query<Start>,
) -> AppResult<(CookieJar, Redirect)> {
    let spec = SPECS.iter().find(|s| s.id == provider).ok_or(AppError::NotFound)?;
    let app = app(&st.config, spec.id)?.ok_or(AppError::NotFound)?;
    st.limiter.check("oauth", ip, 60, HOUR)?;
    let purpose = if q.link.is_some() {
        Purpose::Link(me.ok_or(AppError::Unauthorized)?.user.id)
    } else {
        let ticket = match (q.setup, q.invite) {
            (Some(code), _) => Some(Ticket::Setup { code: Some(code).filter(|c| !c.is_empty()), home: q.home }),
            (None, Some(code)) => Some(Ticket::Invite(code)),
            (None, None) => st.config.open_registration.then_some(Ticket::Open),
        };
        // Первого хозяина ждёт продолжение настройки
        let next = if matches!(ticket, Some(Ticket::Setup { .. })) { "/welcome".into() } else { local_path(q.next.as_deref()) };
        Purpose::Login { ticket, request: q.request, next, lang: clean_lang(q.lang.as_deref()) }
    };
    let (state, verifier, nonce) = (random_token()?, random_token()?, random_token()?);
    let redirect = redirect_uri(&st, spec.id);
    let challenge = pkce_challenge(&verifier);
    let mut params = vec![
        ("response_type", "code"),
        ("client_id", &app.client_id),
        ("redirect_uri", &redirect),
        ("scope", spec.scope),
        ("state", &state),
    ];
    if spec.pkce {
        params.extend([("code_challenge", challenge.as_str()), ("code_challenge_method", "S256")]);
    }
    match spec.id {
        "google" => params.push(("prompt", "select_account")),
        // Второй раз разрешения не спрашивать
        "discord" => params.push(("prompt", "none")),
        "twitch" => params.push(("claims", TWITCH_CLAIMS)),
        // Имя и почту Apple отдаёт только формой
        "apple" => params.extend([("response_mode", "form_post"), ("nonce", &nonce)]),
        _ => {}
    }
    let url = with_params(spec.authorize, &params);
    st.logins.put(state.clone(), Started { provider: spec.id, verifier, nonce, purpose });
    let cookie = Cookie::build((COOKIE, state))
        .path(PATH)
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(st.config.https())
        .max_age(time::Duration::minutes(10))
        .build();
    Ok((jar.add(cookie), Redirect::to(&url)))
}
fn redirect_uri(st: &AppState, provider: &str) -> String {
    st.config.url(&format!("{PATH}/{provider}/callback"))
}

#[derive(Deserialize, Serialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    /// Apple присылает имя один раз, при самом первом входе
    user: Option<String>,
}
/// Форма от Apple приходит с чужого сайта, и cookie с ней нет. Обычный переход на тот же адрес их вернёт.
pub async fn callback_form(Path(provider): Path<String>, Form(q): Form<Callback>) -> Redirect {
    let query = serde_urlencoded_pairs(&q);
    let pairs: Vec<(&str, &str)> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut text = url::form_urlencoded::Serializer::new(String::new());
    text.extend_pairs(pairs);
    Redirect::to(&format!("{PATH}/{}/callback?{}", encode(&provider), text.finish()))
}
fn serde_urlencoded_pairs(q: &Callback) -> Vec<(&'static str, String)> {
    [("code", &q.code), ("state", &q.state), ("error", &q.error), ("user", &q.user)]
        .into_iter()
        .filter_map(|(k, v)| v.clone().map(|v| (k, v)))
        .collect()
}

/// Возврат от провайдера. Любая беда заканчивается своей страницей с кодом причины.
pub async fn callback(
    State(st): State<AppState>,
    me: Option<Me>,
    client: Client,
    jar: CookieJar,
    Path(provider): Path<String>,
    Query(q): Query<Callback>,
) -> (CookieJar, Redirect) {
    let own = jar.get(COOKIE).map(|c| c.value().to_string());
    let jar = jar.remove(Cookie::build((COOKIE, "")).path(PATH));
    // state в адресе должен совпасть с cookie этого же браузера: чужую ссылку возврата не подсунуть
    let started =
        q.state.as_deref().filter(|s| own.as_deref() == Some(*s)).and_then(|s| st.logins.take(s)).filter(|s| s.provider == provider);
    let Some(started) = started else { return (jar, Redirect::to("/login?error=expired")) };
    let purpose = started.purpose.clone();
    match finish(&st, started, me, &q).await {
        Ok(None) => (jar, Redirect::to(&format!("/profile?linked={provider}"))),
        Ok(Some(id)) => match auth::sign_in(&st, jar.clone(), id, &provider, client).await {
            Ok(jar) => {
                let to = match purpose {
                    Purpose::Login { request: Some(id), .. } => format!("/oauth/continue/{id}"),
                    Purpose::Login { next, .. } => next,
                    Purpose::Link(_) => "/profile".into(),
                };
                (jar, Redirect::to(&to))
            }
            Err(e) => {
                tracing::error!(error = %e, "cannot start a session");
                (jar, purpose.fail("failed"))
            }
        },
        Err(e) => {
            if matches!(e, AppError::Internal(_)) {
                tracing::warn!(error = ?e, provider, "sign-in through a provider failed");
            }
            let code = if matches!(e, AppError::Internal(_)) { "failed" } else { e.code() };
            (jar, purpose.fail(code))
        }
    }
}

/// `None` — способ входа добавлен, `Some` — вошёл этот человек.
async fn finish(st: &AppState, s: Started, me: Option<Me>, q: &Callback) -> AppResult<Option<Uuid>> {
    let (Some(code), None) = (q.code.as_deref(), &q.error) else {
        return Err(AppError::Refused("cancelled", "вход отменён"));
    };
    let spec = SPECS.iter().find(|x| x.id == s.provider).ok_or(AppError::NotFound)?;
    let app = app(&st.config, spec.id)?.ok_or(AppError::NotFound)?;
    let mut who = exchange(st, spec, &app, code, &s).await?;
    if who.provider == "apple" && who.name.is_none() {
        who.name = q.user.as_deref().and_then(apple_name);
    }
    let known: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT i.user_id, u.disabled_at IS NOT NULL FROM user_identities i JOIN users u ON u.id = i.user_id
         WHERE i.provider = $1 AND i.provider_sub = $2",
    )
    .bind(who.provider)
    .bind(&who.subject)
    .fetch_optional(&st.db)
    .await?;
    if known.is_some_and(|(_, disabled)| disabled) {
        return Err(AppError::Forbidden("disabled", "этот аккаунт выключен"));
    }
    let known = known.map(|(id, _)| id);
    match s.purpose {
        Purpose::Link(id) => {
            // Привязывать можно только к аккаунту, который всё ещё открыт в этом браузере
            if me.is_none_or(|m| m.user.id != id) {
                return Err(AppError::Refused("expired", "вход устарел"));
            }
            if known.is_some_and(|k| k != id) {
                return Err(AppError::Conflict("taken", "этот вход уже у другого человека".into()));
            }
            remember(st, id, &who).await?;
            st.live.one(id, What::Me);
            Ok(None)
        }
        Purpose::Login { ticket, lang, .. } => {
            let id = match known {
                Some(id) => Some(id),
                None => by_email(st, &who).await?,
            };
            let id = match (id, ticket) {
                (Some(id), ticket) => {
                    if let Some(Ticket::Invite(code)) = ticket {
                        // Аккаунт уже есть: приглашение просто добавляет доступ
                        let mut tx = st.db.begin().await?;
                        let invite = invites::take(&mut tx, &code).await?;
                        invites::apply(&mut tx, &invite, id).await?;
                        tx.commit().await?;
                        crate::jobs::push_person(st, id).await?;
                    }
                    id
                }
                (None, None) => return Err(AppError::Forbidden("no_account", "такого человека здесь нет, попросите приглашение")),
                (None, Some(ticket)) => {
                    let email = who.email.as_deref().and_then(|e| accounts::clean_email(e).ok());
                    let busy = match &email {
                        Some(e) => {
                            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE lower(email) = $1)")
                                .bind(e)
                                .fetch_one(&st.db)
                                .await?
                        }
                        None => false,
                    };
                    let name = who.name.clone().or_else(|| who.username.clone()).unwrap_or_else(|| "Гость".into());
                    let name = name.chars().take(60).collect::<String>();
                    let person = Newcomer {
                        name: accounts::clean_name(&name).unwrap_or_else(|_| "Гость".into()),
                        handle: None,
                        email: email.filter(|_| !busy).map(|e| (e, who.email_verified)),
                        password_hash: None,
                        lang,
                    };
                    let id = accounts::join(st, None, &ticket, person).await?;
                    if let Some(url) = who.picture.clone() {
                        accounts::fetch_avatar(st, id, url);
                    }
                    id
                }
            };
            remember(st, id, &who).await?;
            Ok(Some(id))
        }
    }
}
/// Тот же человек, если почту подтвердили и здесь, и у провайдера.
async fn by_email(st: &AppState, who: &Identity) -> AppResult<Option<Uuid>> {
    let Some(email) = who.email.as_deref().filter(|_| who.email_verified) else { return Ok(None) };
    Ok(sqlx::query_scalar("SELECT id FROM users WHERE lower(email) = lower($1) AND email_verified AND disabled_at IS NULL")
        .bind(email)
        .fetch_optional(&st.db)
        .await?)
}
async fn remember(st: &AppState, user: Uuid, who: &Identity) -> AppResult<()> {
    let profile = json!({"name": who.name, "username": who.username, "picture": who.picture, "emailVerified": who.email_verified});
    sqlx::query(
        "INSERT INTO user_identities (user_id, provider, provider_sub, provider_email, profile, last_used_at) VALUES ($1, $2, $3, $4, $5, now())
         ON CONFLICT (provider, provider_sub) DO UPDATE
         SET provider_email = COALESCE($4, user_identities.provider_email), profile = $5, last_used_at = now()",
    )
    .bind(user)
    .bind(who.provider)
    .bind(&who.subject)
    .bind(&who.email)
    .bind(profile)
    .execute(&st.db)
    .await?;
    // Своей почты ещё нет или она та же самая: провайдер её подтвердил
    if let Some(email) = who.email.as_deref().filter(|_| who.email_verified) {
        sqlx::query(
            "UPDATE users SET email = lower($2), email_verified = true, updated_at = now()
             WHERE id = $1 AND NOT email_verified AND (email IS NULL OR lower(email) = lower($2))
               AND NOT EXISTS (SELECT 1 FROM users o WHERE o.id <> $1 AND lower(o.email) = lower($2))",
        )
        .bind(user)
        .bind(email)
        .execute(&st.db)
        .await?;
    }
    Ok(())
}

// ─── Разговор с провайдером ───

#[derive(Debug, PartialEq)]
struct Identity {
    provider: &'static str,
    subject: String,
    email: Option<String>,
    email_verified: bool,
    name: Option<String>,
    username: Option<String>,
    picture: Option<String>,
}
fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}
fn yes(v: &Value) -> bool {
    // Apple пишет "true" строкой
    v.as_bool().unwrap_or(v == "true")
}

async fn exchange(st: &AppState, spec: &Spec, app: &OAuthApp, code: &str, s: &Started) -> anyhow::Result<Identity> {
    let redirect = redirect_uri(st, spec.id);
    let mut form = vec![("grant_type", "authorization_code"), ("code", code), ("redirect_uri", &redirect), ("client_id", &app.client_id)];
    if !spec.basic {
        form.push(("client_secret", &app.client_secret));
    }
    if spec.pkce {
        form.push(("code_verifier", &s.verifier));
    }
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(form).finish();
    let mut req = st
        .http
        .post(spec.token)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("accept", "application/json")
        .body(body);
    if spec.basic {
        req = req.basic_auth(&app.client_id, Some(&app.client_secret));
    }
    let res = req.send().await?;
    let status = res.status();
    let token: Value = res.json().await?;
    // Сам ответ не пишем: в нём бывают токены
    anyhow::ensure!(status.is_success(), "{} answered {status}: {}", spec.id, token["error"]);
    let now = chrono::Utc::now().timestamp();
    let id_token = || token["id_token"].as_str().context("no id_token");
    match spec.id {
        "telegram" => return telegram(&claims(id_token()?, TELEGRAM, &app.client_id, now)?),
        "apple" => {
            let c = claims(id_token()?, APPLE, &app.client_id, now)?;
            anyhow::ensure!(c["nonce"] == s.nonce.as_str(), "wrong nonce");
            return Ok(Identity {
                provider: "apple",
                subject: text(&c["sub"]).context("no sub")?,
                email: text(&c["email"]),
                email_verified: yes(&c["email_verified"]),
                name: None,
                username: None,
                picture: None,
            });
        }
        _ => {}
    }
    let access = token["access_token"].as_str().context("no access_token")?;
    let url = match spec.id {
        "google" => "https://openidconnect.googleapis.com/v1/userinfo",
        "discord" => "https://discord.com/api/users/@me",
        _ => "https://id.twitch.tv/oauth2/userinfo",
    };
    let u: Value = st.http.get(url).bearer_auth(access).send().await?.error_for_status()?.json().await?;
    profile(spec.id, &u)
}
fn profile(provider: &str, u: &Value) -> anyhow::Result<Identity> {
    Ok(match provider {
        "google" => Identity {
            provider: "google",
            subject: text(&u["sub"]).context("no sub")?,
            email: text(&u["email"]),
            email_verified: yes(&u["email_verified"]),
            name: text(&u["name"]),
            username: None,
            picture: text(&u["picture"]),
        },
        "discord" => {
            let id = text(&u["id"]).context("no id")?;
            Identity {
                provider: "discord",
                email: text(&u["email"]),
                email_verified: yes(&u["verified"]),
                name: text(&u["global_name"]).or_else(|| text(&u["username"])),
                username: text(&u["username"]),
                picture: text(&u["avatar"]).map(|hash| format!("https://cdn.discordapp.com/avatars/{id}/{hash}.png?size=512")),
                subject: id,
            }
        }
        _ => Identity {
            provider: "twitch",
            subject: text(&u["sub"]).context("no sub")?,
            email: text(&u["email"]),
            email_verified: yes(&u["email_verified"]),
            name: text(&u["preferred_username"]),
            username: text(&u["preferred_username"]).map(|s| s.to_lowercase()),
            picture: text(&u["picture"]),
        },
    })
}
/// id_token пришёл прямым запросом к провайдеру по TLS, поэтому подпись по OIDC Core 3.1.3.7 можно не проверять, а
/// издателя, получателя и срок — нужно.
fn claims(id_token: &str, issuer: &str, client_id: &str, now: i64) -> anyhow::Result<Value> {
    let payload = id_token.split('.').nth(1).and_then(b64_decode).context("id_token is not a JWT")?;
    let c: Value = serde_json::from_slice(&payload)?;
    anyhow::ensure!(c["iss"] == issuer, "unexpected issuer {}", c["iss"]);
    let ours = |v: &Value| v == client_id || v.as_i64().is_some_and(|n| n.to_string() == client_id);
    anyhow::ensure!(ours(&c["aud"]) || c["aud"].as_array().is_some_and(|l| l.iter().any(ours)), "id_token is for another client");
    anyhow::ensure!(c["exp"].as_i64().is_some_and(|exp| exp > now), "id_token has expired");
    Ok(c)
}
fn telegram(c: &Value) -> anyhow::Result<Identity> {
    let subject = text(&c["sub"]).or_else(|| c["sub"].as_i64().map(|n| n.to_string())).context("no sub")?;
    let parts = [&c["given_name"], &c["family_name"]].into_iter().filter_map(text).collect::<Vec<_>>().join(" ");
    Ok(Identity {
        provider: "telegram",
        subject,
        email: None,
        email_verified: false,
        name: text(&c["name"]).or(Some(parts).filter(|p| !p.is_empty())),
        username: text(&c["preferred_username"]),
        picture: text(&c["picture"]),
    })
}
fn apple_name(user: &str) -> Option<String> {
    let v: Value = serde_json::from_str(user).ok()?;
    let name = [&v["name"]["firstName"], &v["name"]["lastName"]].into_iter().filter_map(text).collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::b64;

    #[test]
    fn id_token_is_checked() {
        let token = |c: &Value| format!("x.{}.sig", b64(c.to_string()));
        let good = json!({"iss": TELEGRAM, "aud": 123456, "sub": 42, "exp": 2000, "given_name": "Мира", "family_name": "Ланская"});
        let who = telegram(&claims(&token(&good), TELEGRAM, "123456", 1500).unwrap()).unwrap();
        assert_eq!((who.subject.as_str(), who.name.as_deref()), ("42", Some("Мира Ланская")));
        assert!(claims(&token(&good), TELEGRAM, "999", 1500).is_err(), "чужой получатель");
        assert!(claims(&token(&good), TELEGRAM, "123456", 2500).is_err(), "истёк");
        assert!(claims(&token(&good), APPLE, "123456", 1500).is_err(), "чужой издатель");
    }

    #[test]
    fn profiles_are_read() {
        let d = profile(
            "discord",
            &json!({"id": "7", "username": "lev", "global_name": null, "avatar": "abc", "verified": true, "email": "l@x.example"}),
        );
        let d = d.unwrap();
        assert_eq!((d.name.as_deref(), d.email_verified), (Some("lev"), true));
        assert_eq!(d.picture.as_deref(), Some("https://cdn.discordapp.com/avatars/7/abc.png?size=512"));
        assert_eq!(apple_name(r#"{"name":{"firstName":"Ася","lastName":"Чернышёва"}}"#).as_deref(), Some("Ася Чернышёва"));
        assert!(yes(&json!("true")) && !yes(&json!("false")) && !yes(&Value::Null));
    }

    #[test]
    fn next_stays_at_home() {
        assert_eq!(local_path(Some("/apps?x=1")), "/apps?x=1");
        for wrong in ["https://evil.example", "//evil.example", "/\\evil.example", "/a\nb", "/api/auth/logout", ""] {
            assert_eq!(local_path(Some(wrong)), "/", "{wrong}");
        }
    }
}
