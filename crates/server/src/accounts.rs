//! Люди: кто это, как появляется, чем входит и что меняет в своём профиле.

use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::CookieJar;
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection, PgPool, types::Json as Db};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::{self, Client, Me},
    crypto::{check_password, hash_password, random_token, secrets_match, sha256},
    error::{AppError, AppResult, Input, Path, bad},
    invites, jobs,
    live::{To, What},
    push::Quiet,
    ratelimit::HOUR,
    state::{AppState, ClientIp},
};

pub const LANGS: [&str; 3] = ["ru", "uk", "en"];
const QUARTER: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// Нажатая «Приватная сессия» без срока: до тех пор, пока человек её не выключит
pub const FOREVER: TimeDelta = TimeDelta::days(3650);

#[derive(Clone, Debug, FromRow)]
pub struct User {
    pub id: Uuid,
    pub handle: String,
    pub display_name: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub avatar_key: Option<String>,
    pub role: String,
    pub max_age_rating: Option<i16>,
    pub private_session_until: Option<DateTime<Utc>>,
    pub quiet_hours: Option<Db<Quiet>>,
    pub notify_off: Vec<String>,
    pub lang: String,
    pub has_password: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
macro_rules! user_cols {
    () => {
        "id, handle, display_name, email, email_verified, avatar_key, role, max_age_rating, private_session_until, quiet_hours, notify_off,
         lang, password_hash IS NOT NULL AS has_password, created_at, updated_at"
    };
}

impl User {
    pub async fn active(db: &PgPool, id: Uuid) -> AppResult<Option<Self>> {
        let sql = concat!("SELECT ", user_cols!(), " FROM users WHERE id = $1 AND disabled_at IS NULL");
        Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
    }
    pub fn admin(&self) -> bool {
        self.role == "admin"
    }
    pub fn private(&self) -> bool {
        self.private_session_until.is_some_and(|t| t > Utc::now())
    }
    pub fn info(&self) -> MeInfo {
        MeInfo {
            id: self.id,
            handle: self.handle.clone(),
            name: self.display_name.clone(),
            email: self.email.clone(),
            email_verified: self.email_verified,
            avatar_url: avatar(self.avatar_key.as_deref()),
            role: self.role.clone(),
            max_age_rating: self.max_age_rating,
            private_until: self.private_session_until.filter(|t| *t > Utc::now()),
            quiet_hours: self.quiet_hours.clone().map(|q| q.0),
            notify_off: self.notify_off.clone(),
            lang: self.lang.clone(),
            has_password: self.has_password,
            created_at: self.created_at,
        }
    }
}
pub fn avatar(key: Option<&str>) -> Option<String> {
    key.map(|k| format!("/api/avatars/{k}.jpg"))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MeInfo {
    pub id: Uuid,
    pub handle: String,
    pub name: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub avatar_url: Option<String>,
    pub role: String,
    pub max_age_rating: Option<i16>,
    pub private_until: Option<DateTime<Utc>>,
    pub quiet_hours: Option<Quiet>,
    pub notify_off: Vec<String>,
    pub lang: String,
    pub has_password: bool,
    pub created_at: DateTime<Utc>,
}

// ─── Проверка полей ───

pub fn clean_name(name: &str) -> AppResult<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(bad("bad_name", "имя — от 1 до 60 знаков"));
    }
    Ok(name)
}
pub fn clean_handle(handle: &str) -> AppResult<String> {
    let h = handle.trim().trim_start_matches('@').to_lowercase();
    let ok = (2..=32).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b));
    // Ник не должен совпасть с чьей-то почтой: по обоим входят
    if ok && h.bytes().any(|b| b.is_ascii_alphanumeric()) {
        Ok(h)
    } else {
        Err(bad("bad_handle", "ник — от 2 до 32 латинских букв, цифр и знаков . _ -"))
    }
}
pub fn clean_email(email: &str) -> AppResult<String> {
    let e = email.trim().to_lowercase();
    let ok = e.len() <= 254
        && !e.contains(char::is_whitespace)
        && e.split_once('@')
            .is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.contains('@') && !b.starts_with('.') && !b.ends_with('.'));
    if ok { Ok(e) } else { Err(bad("bad_email", "это не похоже на почту")) }
}
pub fn clean_password(password: &str) -> AppResult<()> {
    // Верхний предел — чтобы Argon2 не считал мегабайты текста
    if (8..=200).contains(&password.chars().count()) {
        Ok(())
    } else {
        Err(bad("weak_password", "пароль — от 8 до 200 знаков"))
    }
}
pub fn clean_lang(lang: Option<&str>) -> &'static str {
    LANGS.into_iter().find(|l| Some(*l) == lang).unwrap_or("ru")
}
/// Понятный ответ на занятый ник или почту.
pub fn taken(e: sqlx::Error) -> AppError {
    match e.as_database_error().and_then(|d| d.constraint()) {
        Some("users_handle") => AppError::Conflict("handle_taken", "этот ник уже занят".into()),
        Some("users_email") => AppError::Conflict("email_taken", "эта почта уже занята".into()),
        _ => e.into(),
    }
}

// ─── Новый человек ───

#[derive(Clone, Debug)]
pub struct Newcomer {
    pub name: String,
    /// Нет — подберём по имени
    pub handle: Option<String>,
    pub email: Option<(String, bool)>,
    pub password_hash: Option<String>,
    pub lang: &'static str,
}
/// Право появиться в этом доме.
#[derive(Clone, Debug)]
pub enum Ticket {
    /// Самый первый человек, он же администратор
    Setup {
        code: Option<String>,
        home: Option<String>,
    },
    Invite(String),
    /// Регистрация открыта для всех: доступ к сервисам потом даёт администратор
    Open,
}

/// Латиница из имени: «Мира Ланская» → `mira.lanskaya`.
fn latin(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        let s = match c {
            'a'..='z' | '0'..='9' => {
                out.push(c);
                continue;
            }
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' | 'ґ' => "g",
            'д' => "d",
            'е' | 'ё' | 'э' | 'є' => "e",
            'ж' => "zh",
            'з' => "z",
            'и' | 'і' | 'ї' | 'й' | 'ы' => "i",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "c",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "sch",
            'ю' => "yu",
            'я' => "ya",
            ' ' | '_' | '.' | '-' if !out.is_empty() && !out.ends_with('.') => ".",
            _ => "",
        };
        out.push_str(s);
    }
    out.truncate(24);
    out.trim_matches('.').to_string()
}
pub async fn free_handle(tx: &mut PgConnection, wish: &str) -> AppResult<String> {
    let base = latin(wish);
    let base = if base.len() < 2 { "guest".to_string() } else { base };
    let busy: Vec<String> =
        sqlx::query_scalar("SELECT lower(handle) FROM users WHERE lower(handle) = $1 OR lower(handle) ~ ('^' || $2 || '[0-9]+$')")
            .bind(&base)
            .bind(base.replace('.', "\\."))
            .fetch_all(tx)
            .await?;
    let numbered = (2..).map(|n| format!("{base}{n}"));
    Ok(std::iter::once(base.clone()).chain(numbered).find(|h| !busy.contains(h)).unwrap_or(base))
}

pub async fn nobody_yet(db: &PgPool) -> AppResult<bool> {
    Ok(!sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM users)").fetch_one(db).await?)
}
fn check_setup_code(st: &AppState, code: Option<&str>) -> AppResult<()> {
    let ok = match &st.config.setup_code {
        Some(right) => code.is_some_and(|c| secrets_match(c.trim(), right)),
        // Без кода первым может стать любой, кто откроет страницу, поэтому только на этом компьютере
        None => st.config.local(),
    };
    if ok {
        Ok(())
    } else {
        Err(AppError::Forbidden("bad_setup_code", "код установки не подошёл: он в файле .env сервера, DALYHUB_SETUP_CODE"))
    }
}

/// Проверяет право и создаёт человека. `id` задаёт ключ доступа: он помнит, чей он.
pub async fn join(st: &AppState, id: Option<Uuid>, ticket: &Ticket, who: Newcomer) -> AppResult<Uuid> {
    let name = clean_name(&who.name)?;
    let mut tx = st.db.begin().await?;
    let (role, age, invite) = match ticket {
        Ticket::Setup { code, home } => {
            check_setup_code(st, code.as_deref())?;
            // Двое первых одновременно не получатся: второй подождёт и увидит первого
            sqlx::query("LOCK TABLE users IN EXCLUSIVE MODE").execute(&mut *tx).await?;
            if sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM users)").fetch_one(&mut *tx).await? {
                return Err(AppError::Conflict("already_set_up", "этот Хаб уже настроен".into()));
            }
            if let Some(home) = home.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
                set_setting(&mut tx, "home", &json!(home.chars().take(40).collect::<String>())).await?;
            }
            ("admin".to_string(), None, None)
        }
        Ticket::Invite(code) => {
            let i = invites::take(&mut tx, code).await?;
            (i.assign_role.clone(), i.max_age_rating, Some(i))
        }
        Ticket::Open if st.config.open_registration => ("member".into(), None, None),
        Ticket::Open => return Err(AppError::Forbidden("no_account", "такого человека здесь нет, попросите приглашение")),
    };
    let handle = match &who.handle {
        Some(h) => clean_handle(h)?,
        None => free_handle(&mut tx, &name).await?,
    };
    let (email, verified) = who.email.map_or((None, false), |(e, v)| (Some(e), v));
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (id, handle, display_name, email, email_verified, password_hash, role, max_age_rating, lang)
         VALUES (COALESCE($1, uuidv7()), $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(id)
    .bind(handle)
    .bind(name)
    .bind(email)
    .bind(verified)
    .bind(who.password_hash)
    .bind(role)
    .bind(age)
    .bind(who.lang)
    .fetch_one(&mut *tx)
    .await
    .map_err(taken)?;
    if let Some(i) = &invite {
        invites::apply(&mut tx, i, id).await?;
    }
    tx.commit().await?;
    st.live.send(To::Admins, What::People);
    if let Some(i) = &invite {
        st.live.one(i.created_by, What::Friends);
    }
    jobs::push_person(st, id).await?;
    Ok(id)
}

pub async fn setting(db: &PgPool, key: &str) -> AppResult<Option<Value>> {
    Ok(sqlx::query_scalar("SELECT value FROM settings WHERE key = $1").bind(key).fetch_optional(db).await?)
}
pub async fn set_setting(db: &mut PgConnection, key: &str, value: &Value) -> AppResult<()> {
    sqlx::query("INSERT INTO settings (key, value) VALUES ($1, $2) ON CONFLICT (key) DO UPDATE SET value = $2, updated_at = now()")
        .bind(key)
        .bind(value)
        .execute(db)
        .await?;
    Ok(())
}
pub async fn home_name(db: &PgPool) -> AppResult<Option<String>> {
    Ok(setting(db, "home").await?.and_then(|v| v.as_str().map(str::to_string)))
}

// ─── Регистрация и вход по паролю ───

/// Общая часть регистрации по паролю и по ключу.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Join {
    /// Код приглашения. Нет ни его, ни `setup` — открытая регистрация
    pub invite: Option<String>,
    pub setup: Option<Setup>,
    pub name: String,
    pub handle: String,
    pub email: Option<String>,
    pub password: Option<String>,
    pub lang: Option<String>,
}
#[derive(Deserialize, ToSchema)]
pub struct Setup {
    pub code: Option<String>,
    /// «Дом на Лесной»
    pub home: Option<String>,
}
impl Join {
    pub fn parts(self) -> AppResult<(Ticket, Newcomer)> {
        let ticket = match (self.setup, self.invite) {
            (Some(s), _) => Ticket::Setup { code: s.code, home: s.home },
            (None, Some(code)) => Ticket::Invite(code),
            (None, None) => Ticket::Open,
        };
        let email = self.email.as_deref().filter(|e| !e.trim().is_empty()).map(clean_email).transpose()?;
        let lang = clean_lang(self.lang.as_deref());
        let (name, handle) = (clean_name(&self.name)?, Some(clean_handle(&self.handle)?));
        Ok((ticket, Newcomer { name, handle, email: email.map(|e| (e, false)), password_hash: None, lang }))
    }
}
/// Билет проверяется до дорогих шагов, чтобы человек не зря заполнял форму и прикладывал палец.
pub async fn check_ticket(st: &AppState, ticket: &Ticket) -> AppResult<()> {
    match ticket {
        Ticket::Setup { code, .. } => {
            check_setup_code(st, code.as_deref())?;
            if nobody_yet(&st.db).await? {
                Ok(())
            } else {
                Err(AppError::Conflict("already_set_up", "этот Хаб уже настроен".into()))
            }
        }
        Ticket::Invite(code) => invites::peek(&st.db, code).await.map(|_| ()),
        Ticket::Open if st.config.open_registration => Ok(()),
        Ticket::Open => Err(AppError::Forbidden("no_account", "такого человека здесь нет, попросите приглашение")),
    }
}

pub async fn register(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    client: Client,
    jar: CookieJar,
    Input(input): Input<Join>,
) -> AppResult<(CookieJar, StatusCode)> {
    st.limiter.check("register", ip, 20, HOUR)?;
    let password = input.password.clone().unwrap_or_default();
    clean_password(&password)?;
    let (ticket, mut who) = input.parts()?;
    check_ticket(&st, &ticket).await?;
    who.password_hash = Some(hash_password(password).await?);
    let id = join(&st, None, &ticket, who).await?;
    Ok((auth::sign_in(&st, jar, id, "password", client).await?, StatusCode::CREATED))
}

#[derive(Deserialize, ToSchema)]
pub struct Login {
    /// Почта или ник
    pub login: String,
    pub password: String,
}
pub async fn login(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    client: Client,
    jar: CookieJar,
    Input(input): Input<Login>,
) -> AppResult<(CookieJar, StatusCode)> {
    let login = input.login.trim().trim_start_matches('@').to_lowercase();
    // И с одного адреса, и к одному человеку с разных
    st.limiter.check("login-ip", ip, 30, QUARTER)?;
    st.limiter.check("login-name", name_id(&login), 15, QUARTER)?;
    let found: Option<(Uuid, Option<String>, bool)> = sqlx::query_as(
        "SELECT id, password_hash, disabled_at IS NOT NULL FROM users WHERE lower(handle) = $1 OR lower(email) = $1 LIMIT 1",
    )
    .bind(&login)
    .fetch_optional(&st.db)
    .await?;
    let (id, stored, disabled) = found.map_or((None, None, false), |(id, p, d)| (Some(id), p, d));
    let right = input.password.chars().count() <= 200 && check_password(input.password, stored).await?;
    let (true, Some(id)) = (right, id) else {
        return Err(AppError::Refused("wrong_password", "почта, ник или пароль не подходят"));
    };
    if disabled {
        return Err(AppError::Forbidden("disabled", "этот аккаунт выключен"));
    }
    Ok((auth::sign_in(&st, jar, id, "password", client).await?, StatusCode::NO_CONTENT))
}
/// Предел попыток считается по человеку, а не по строке в памяти: имя может быть любым.
fn name_id(login: &str) -> Uuid {
    let mut id = [0; 16];
    id.copy_from_slice(&sha256(login)[..16]);
    Uuid::from_bytes(id)
}

// ─── Новый пароль по ссылке администратора ───

const RESET: &str = "password reset";
/// Ссылка живёт сутки и умирает после первого использования: в подпись входит прежний хеш.
pub async fn reset_token(st: &AppState, id: Uuid) -> AppResult<String> {
    let old = old_hash(&st.db, id).await?;
    let till = (Utc::now() + TimeDelta::days(1)).timestamp();
    let signature = st.vault.sign(RESET, format!("{id}|{till}|{old}").as_bytes());
    Ok(format!("{}.{till}.{signature}", id.simple()))
}
async fn old_hash(db: &PgPool, id: Uuid) -> AppResult<String> {
    Ok(sqlx::query_scalar("SELECT COALESCE(password_hash, '') FROM users WHERE id = $1 AND disabled_at IS NULL")
        .bind(id)
        .fetch_one(db)
        .await?)
}
async fn read_reset(st: &AppState, token: &str) -> AppResult<User> {
    let gone = || bad("bad_link", "ссылка устарела, попросите новую");
    let mut parts = token.splitn(3, '.');
    let (Some(id), Some(till), Some(signature)) = (parts.next(), parts.next(), parts.next()) else { return Err(gone()) };
    let (Ok(id), Ok(time)) = (id.parse::<Uuid>(), till.parse::<i64>()) else { return Err(gone()) };
    let old = old_hash(&st.db, id).await.map_err(|_| gone())?;
    if time < Utc::now().timestamp() || !st.vault.verify(RESET, format!("{id}|{till}|{old}").as_bytes(), signature) {
        return Err(gone());
    }
    User::active(&st.db, id).await?.ok_or_else(gone)
}
pub async fn reset_info(State(st): State<AppState>, ClientIp(ip): ClientIp, Path(token): Path<String>) -> AppResult<Json<Value>> {
    st.limiter.check("reset", ip, 30, HOUR)?;
    let user = read_reset(&st, &token).await?;
    Ok(Json(json!({"name": user.display_name, "handle": user.handle, "avatarUrl": avatar(user.avatar_key.as_deref())})))
}
#[derive(Deserialize, ToSchema)]
pub struct NewPassword {
    /// Прежний, если он был
    pub current: Option<String>,
    pub password: String,
}
pub async fn reset(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    client: Client,
    jar: CookieJar,
    Path(token): Path<String>,
    Input(input): Input<NewPassword>,
) -> AppResult<(CookieJar, StatusCode)> {
    st.limiter.check("reset", ip, 30, HOUR)?;
    clean_password(&input.password)?;
    let user = read_reset(&st, &token).await?;
    let hash = hash_password(input.password).await?;
    // Пароль забыт или украден: прежние входы закрываются
    sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(user.id).execute(&st.db).await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1").bind(user.id).bind(hash).execute(&st.db).await?;
    Ok((auth::sign_in(&st, jar, user.id, "password", client).await?, StatusCode::NO_CONTENT))
}

// ─── Свой профиль ───

pub async fn me(me: Me) -> Json<MeInfo> {
    Json(me.user.info())
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditMe {
    pub name: Option<String>,
    pub handle: Option<String>,
    /// Пустая строка убирает почту
    pub email: Option<String>,
    pub lang: Option<String>,
    /// `null` выключает тихие часы, отсутствие поля их не трогает
    #[serde(default, deserialize_with = "some")]
    #[schema(value_type = Option<Quiet>)]
    pub quiet_hours: Option<Option<Quiet>>,
    pub notify_off: Option<Vec<String>>,
}
/// Отличает `null` от отсутствия поля.
pub fn some<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(d).map(Some)
}

pub async fn edit(State(st): State<AppState>, me: Me, Input(e): Input<EditMe>) -> AppResult<Json<MeInfo>> {
    let name = e.name.as_deref().map(clean_name).transpose()?;
    let handle = e.handle.as_deref().map(clean_handle).transpose()?;
    let email = match e.email.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(text) => Some(Some(clean_email(text)?)),
    };
    // Прежняя почта остаётся подтверждённой, новую подтвердит только вход через провайдера
    let email = email.filter(|new| *new != me.user.email);
    let lang = e.lang.as_deref().map(|l| clean_lang(Some(l)));
    if let Some(Some(q)) = &e.quiet_hours {
        q.check()?;
    }
    if e.notify_off.as_ref().is_some_and(|l| l.len() > 60 || l.iter().any(|t| t.len() > 40)) {
        return Err(bad("bad_topic", "неизвестный вид уведомлений"));
    }
    sqlx::query(
        "UPDATE users SET display_name = COALESCE($2, display_name), handle = COALESCE($3, handle),
             email = CASE WHEN $4 THEN $5 ELSE email END, email_verified = email_verified AND NOT $4,
             lang = COALESCE($6, lang), quiet_hours = CASE WHEN $7 THEN $8 ELSE quiet_hours END,
             notify_off = COALESCE($9, notify_off), updated_at = now()
         WHERE id = $1",
    )
    .bind(me.user.id)
    .bind(&name)
    .bind(handle)
    .bind(email.is_some())
    .bind(email.flatten())
    .bind(lang)
    .bind(e.quiet_hours.is_some())
    .bind(e.quiet_hours.flatten().map(Db))
    .bind(e.notify_off)
    .execute(&st.db)
    .await
    .map_err(taken)?;
    if lang.is_some_and(|l| l != me.user.lang) {
        st.bridge.forget_person(me.user.id);
    }
    changed(&st, me.user.id).await
}
async fn changed(st: &AppState, id: Uuid) -> AppResult<Json<MeInfo>> {
    st.live.one(id, What::Me);
    let user = User::active(&st.db, id).await?.ok_or(AppError::Unauthorized)?;
    Ok(Json(user.info()))
}

#[derive(Deserialize, ToSchema)]
pub struct PrivateSession {
    pub on: bool,
    /// На сколько часов. Нет — пока не выключат
    pub hours: Option<u16>,
}
pub async fn set_private(State(st): State<AppState>, me: Me, Input(p): Input<PrivateSession>) -> AppResult<Json<MeInfo>> {
    let time = p.hours.map_or(FOREVER, |h| TimeDelta::hours(h.clamp(1, 24 * 30).into()));
    private(&st, me.user.id, p.on.then(|| Utc::now() + time)).await?;
    changed(&st, me.user.id).await
}
/// Включить могли и в DalyWave или DalyCinema: флаг один на всю экосистему.
pub async fn private(st: &AppState, id: Uuid, until: Option<DateTime<Utc>>) -> AppResult<()> {
    let done = sqlx::query("UPDATE users SET private_session_until = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(until)
        .execute(&st.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    st.live.one(id, What::Me);
    st.live.send(To::All, What::Friends);
    jobs::push_person(st, id).await
}

pub async fn set_password(State(st): State<AppState>, me: Me, Input(p): Input<NewPassword>) -> AppResult<StatusCode> {
    clean_password(&p.password)?;
    st.limiter.check("password", me.user.id, 10, QUARTER)?;
    let stored: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1").bind(me.user.id).fetch_one(&st.db).await?;
    if stored.is_some() && !check_password(p.current.unwrap_or_default(), stored).await? {
        return Err(bad("wrong_password", "прежний пароль не подходит"));
    }
    let hash = hash_password(p.password).await?;
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1")
        .bind(me.user.id)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    // Остальные браузеры выходят. Телевизоры и приложения остаются: их убирают по одному
    sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id <> $2 AND kind = 'web'")
        .bind(me.user.id)
        .bind(me.session)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ─── Способы входа и устройства ───

#[derive(Serialize, FromRow, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    pub id: Uuid,
    pub label: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}
#[derive(Serialize, FromRow, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IdentityInfo {
    pub id: Uuid,
    pub provider: String,
    pub name: Option<String>,
    pub created_at: DateTime<Utc>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Security {
    pub has_password: bool,
    pub passkeys: Vec<KeyInfo>,
    pub identities: Vec<IdentityInfo>,
    pub sessions: Vec<auth::SessionInfo>,
}
pub async fn security(State(st): State<AppState>, me: Me) -> AppResult<Json<Security>> {
    let passkeys = sqlx::query_as("SELECT id, label, created_at, last_used_at FROM user_passkeys WHERE user_id = $1 ORDER BY id")
        .bind(me.user.id)
        .fetch_all(&st.db)
        .await?;
    let identities = sqlx::query_as(
        "SELECT id, provider, COALESCE(provider_email, profile->>'username', profile->>'name') AS name, created_at
         FROM user_identities WHERE user_id = $1 ORDER BY id",
    )
    .bind(me.user.id)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(Security { has_password: me.user.has_password, passkeys, identities, sessions: auth::list(&st.db, &me).await? }))
}

/// Последний способ входа не убирается: иначе человек запрёт себя снаружи.
async fn keep_one(tx: &mut PgConnection, user: Uuid) -> AppResult<()> {
    let ways: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM user_passkeys WHERE user_id = $1) + (SELECT count(*) FROM user_identities WHERE user_id = $1)
              + (SELECT count(password_hash) FROM users WHERE id = $1)",
    )
    .bind(user)
    .fetch_one(tx)
    .await?;
    if ways > 0 {
        Ok(())
    } else {
        Err(AppError::Conflict("last_way_in", "это последний способ войти, сначала добавьте другой".into()))
    }
}
macro_rules! remove_way {
    ($name:ident, $sql:literal) => {
        pub async fn $name(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
            let mut tx = st.db.begin().await?;
            // Два удаления сразу не должны оставить человека без входа
            sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE").bind(me.user.id).execute(&mut *tx).await?;
            if sqlx::query($sql).bind(id).bind(me.user.id).execute(&mut *tx).await?.rows_affected() == 0 {
                return Err(AppError::NotFound);
            }
            keep_one(&mut tx, me.user.id).await?;
            tx.commit().await?;
            Ok(StatusCode::NO_CONTENT)
        }
    };
}
remove_way!(remove_passkey, "DELETE FROM user_passkeys WHERE id = $1 AND user_id = $2");
remove_way!(remove_identity, "DELETE FROM user_identities WHERE id = $1 AND user_id = $2");

#[derive(Deserialize, ToSchema)]
pub struct Label {
    pub label: String,
}
pub async fn rename_passkey(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>, Input(l): Input<Label>) -> AppResult<StatusCode> {
    let done = sqlx::query("UPDATE user_passkeys SET label = $3 WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(me.user.id)
        .bind(clean_name(&l.label)?)
        .execute(&st.db)
        .await?;
    if done.rows_affected() == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}
pub async fn close_session(State(st): State<AppState>, me: Me, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    let done = sqlx::query("DELETE FROM sessions WHERE id = $1 AND user_id = $2").bind(id).bind(me.user.id).execute(&st.db).await?;
    if done.rows_affected() == 0 { Err(AppError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}
pub async fn close_others(State(st): State<AppState>, me: Me) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id <> $2").bind(me.user.id).bind(me.session).execute(&st.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ─── Портреты ───

pub const AVATAR_LIMIT: usize = 10 << 20;
const AVATAR_SIDE: u32 = 512;

/// Квадрат из середины, без метаданных: в снимке с телефона бывает место съёмки.
fn square(data: &[u8]) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(12_000), Some(12_000));
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turn = image::ImageDecoder::orientation(&mut decoder).ok();
    let mut img = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turn) = turn {
        img.apply_orientation(turn);
    }
    let small = img.resize_to_fill(AVATAR_SIDE, AVATAR_SIDE, image::imageops::FilterType::Lanczos3).to_rgb8();
    let mut out = Vec::new();
    small.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)).ok()?;
    Some(out)
}
pub async fn save_avatar(st: &AppState, id: Uuid, data: Vec<u8>) -> AppResult<()> {
    let picture = tokio::task::spawn_blocking(move || square(&data)).await.map_err(anyhow::Error::from)?;
    let picture = picture.ok_or_else(|| bad("bad_image", "это не похоже на картинку"))?;
    // Новое имя при каждой замене: старый портрет не застрянет в кэше
    let key = random_token()?;
    let dir = st.config.data_dir.join("avatars");
    tokio::fs::create_dir_all(&dir).await.map_err(anyhow::Error::from)?;
    tokio::fs::write(dir.join(format!("{key}.jpg")), picture).await.map_err(anyhow::Error::from)?;
    set_avatar(st, id, Some(key)).await
}
async fn set_avatar(st: &AppState, id: Uuid, key: Option<String>) -> AppResult<()> {
    let old: Option<String> = sqlx::query_scalar(
        "UPDATE users u SET avatar_key = $2, updated_at = now() FROM (SELECT id, avatar_key FROM users WHERE id = $1 FOR UPDATE) o
         WHERE u.id = o.id RETURNING o.avatar_key",
    )
    .bind(id)
    .bind(key)
    .fetch_one(&st.db)
    .await?;
    if let Some(old) = old {
        let _ = tokio::fs::remove_file(st.config.data_dir.join("avatars").join(format!("{old}.jpg"))).await;
    }
    st.live.send(To::All, What::Friends);
    Ok(())
}
pub async fn put_avatar(State(st): State<AppState>, me: Me, body: Bytes) -> AppResult<Json<MeInfo>> {
    st.limiter.check("avatar", me.user.id, 20, HOUR)?;
    save_avatar(&st, me.user.id, body.to_vec()).await?;
    changed(&st, me.user.id).await
}
pub async fn remove_avatar(State(st): State<AppState>, me: Me) -> AppResult<Json<MeInfo>> {
    set_avatar(&st, me.user.id, None).await?;
    changed(&st, me.user.id).await
}
/// Портреты открыты: их показывают сами сервисы, а имя файла не угадать.
pub async fn get_avatar(State(st): State<AppState>, Path(name): Path<String>) -> AppResult<Response> {
    let key = name.strip_suffix(".jpg").filter(|k| k.len() == 43 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)));
    let path = st.config.data_dir.join("avatars").join(format!("{}.jpg", key.ok_or(AppError::NotFound)?));
    let data = tokio::fs::read(path).await.map_err(|_| AppError::NotFound)?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], data).into_response())
}
/// Портрет от провайдера входа. Не вышло — не беда.
pub fn fetch_avatar(st: &AppState, id: Uuid, url: String) {
    let st = st.clone();
    tokio::spawn(async move {
        let result = async {
            let res = st.http.get(&url).send().await?.error_for_status()?;
            anyhow::ensure!(res.content_length().unwrap_or(0) <= AVATAR_LIMIT as u64, "too large");
            save_avatar(&st, id, res.bytes().await?.to_vec()).await.map_err(|e| anyhow::anyhow!("{e}"))
        };
        if let Err(e) = result.await {
            tracing::debug!(error = %e, "avatar was not imported");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_is_made_from_the_name() {
        assert_eq!(latin("Мира Ланская"), "mira.lanskaya");
        assert_eq!(latin("  Zoë & 田中 "), "zo");
        assert_eq!(latin("Щёголь Юрій"), "schegol.yurii");
    }

    #[test]
    fn fields_are_checked() {
        assert_eq!(clean_handle(" @Mira_L ").unwrap(), "mira_l");
        assert!(["a", "мира", "a b", "a@b.c", "..", &"a".repeat(33)].iter().all(|h| clean_handle(h).is_err()));
        assert_eq!(clean_email(" Mira@Lesnaya.Example ").unwrap(), "mira@lesnaya.example");
        assert!(["mira", "a@b", "a@.b", "a b@c.d", "@c.d"].iter().all(|e| clean_email(e).is_err()));
        assert_eq!(clean_name("  Мира\n Ланская ").unwrap(), "Мира Ланская");
        assert!(clean_name(" ").is_err());
    }

    #[test]
    fn avatar_becomes_a_square() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(640, 300).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let jpg = image::load_from_memory(&square(&png).unwrap()).unwrap();
        assert_eq!((jpg.width(), jpg.height()), (512, 512));
        assert!(square(b"GIF89a, no").is_none());
    }
}
