//! Ключи доступа (WebAuthn): Touch ID, Face ID, связка ключей, аппаратные ключи. Вход — без ника: ключ сам знает, чей он.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::Context;
use axum::{Json, extract::State, http::StatusCode};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, types::Json as Db};
use utoipa::ToSchema;
use uuid::Uuid;
use webauthn_rs::prelude::*;

use crate::{
    accounts::{self, Join, Newcomer, Ticket, clean_name},
    auth::{self, Client, Me},
    config::Config,
    error::{AppError, AppResult, Input, bad},
    ratelimit::HOUR,
    state::{AppState, ClientIp},
};

const TTL: Duration = Duration::from_secs(5 * 60);

enum Pending {
    /// Аккаунт появится вместе с ключом
    New {
        id: Uuid,
        ticket: Ticket,
        who: Newcomer,
        state: PasskeyRegistration,
    },
    /// Ещё один ключ к своему аккаунту
    Mine {
        id: Uuid,
        state: PasskeyRegistration,
    },
    Login(DiscoverableAuthentication),
}

/// Начатые проверки ждут ответа в памяти: перезапуск их сбросит, человек просто нажмёт ещё раз.
pub struct Passkeys {
    webauthn: Option<Webauthn>,
    pending: Mutex<HashMap<Uuid, (Instant, Pending)>>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    pub challenge_id: Uuid,
    /// То, что браузер передаёт в `navigator.credentials`
    #[schema(value_type = Object)]
    pub options: Value,
}

impl Passkeys {
    pub fn new(config: &Config) -> anyhow::Result<Self> {
        let origin = Url::parse(&config.public_url)?;
        // По IP-адресу ключи не работают: так устроен сам WebAuthn
        let webauthn = match origin.domain() {
            None => None,
            Some(_) => Some(WebauthnBuilder::new(&config.rp_id, &origin).context("DALYHUB_RP_ID")?.rp_name("DalyHub").build()?),
        };
        Ok(Self { webauthn, pending: Mutex::default() })
    }
    pub fn enabled(&self) -> bool {
        self.webauthn.is_some()
    }
    fn webauthn(&self) -> AppResult<&Webauthn> {
        self.webauthn.as_ref().ok_or_else(|| bad("no_passkeys", "ключи доступа работают только по доменному имени, а не по IP-адресу"))
    }
    fn put(&self, pending: Pending) -> Uuid {
        let id = Uuid::new_v4();
        let mut map = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, (at, _)| at.elapsed() < TTL);
        map.insert(id, (Instant::now(), pending));
        id
    }
    fn take(&self, id: Uuid) -> AppResult<Pending> {
        let found = self.pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        found.filter(|(at, _)| at.elapsed() < TTL).map(|(_, p)| p).ok_or_else(|| bad("expired", "время вышло, попробуйте ещё раз"))
    }
}
fn refused(e: WebauthnError) -> AppError {
    tracing::debug!(error = %e, "passkey refused");
    bad("passkey_failed", "ключ не подошёл, попробуйте ещё раз")
}
/// Нужен именно ключ, который помнит владельца: тогда при входе не спрашивают ник.
fn discoverable(options: CreationChallengeResponse) -> AppResult<Value> {
    let mut v = serde_json::to_value(options)?;
    let choice = &mut v["publicKey"]["authenticatorSelection"];
    if !choice.is_object() {
        *choice = json!({"userVerification": "required"});
    }
    choice["residentKey"] = json!("required");
    choice["requireResidentKey"] = json!(true);
    Ok(v["publicKey"].take())
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FinishNew {
    pub challenge_id: Uuid,
    /// Подпись ключа: «MacBook Миры»
    pub label: String,
    #[schema(value_type = Object)]
    pub credential: RegisterPublicKeyCredential,
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FinishLogin {
    pub challenge_id: Uuid,
    #[schema(value_type = Object)]
    pub credential: PublicKeyCredential,
}

pub async fn register_start(State(st): State<AppState>, ClientIp(ip): ClientIp, Input(input): Input<Join>) -> AppResult<Json<Challenge>> {
    st.limiter.check("register", ip, 20, HOUR)?;
    let (ticket, who) = input.parts()?;
    accounts::check_ticket(&st, &ticket).await?;
    let id = Uuid::now_v7();
    let handle = who.handle.clone().unwrap_or_default();
    let (options, state) = st.passkeys.webauthn()?.start_passkey_registration(id, &handle, &who.name, None).map_err(refused)?;
    let options = discoverable(options)?;
    Ok(Json(Challenge { challenge_id: st.passkeys.put(Pending::New { id, ticket, who, state }), options }))
}
pub async fn register_finish(
    State(st): State<AppState>,
    client: Client,
    jar: CookieJar,
    Input(input): Input<FinishNew>,
) -> AppResult<(CookieJar, StatusCode)> {
    let Pending::New { id, ticket, who, state } = st.passkeys.take(input.challenge_id)? else {
        return Err(bad("expired", "время вышло, попробуйте ещё раз"));
    };
    let label = clean_name(&input.label)?;
    let key = st.passkeys.webauthn()?.finish_passkey_registration(&input.credential, &state).map_err(refused)?;
    accounts::join(&st, Some(id), &ticket, who).await?;
    save(&st, id, &label, &key).await?;
    Ok((auth::sign_in(&st, jar, id, "passkey", client).await?, StatusCode::CREATED))
}

pub async fn add_start(State(st): State<AppState>, me: Me) -> AppResult<Json<Challenge>> {
    let known: Vec<(Vec<u8>,)> =
        sqlx::query_as("SELECT credential_id FROM user_passkeys WHERE user_id = $1").bind(me.user.id).fetch_all(&st.db).await?;
    let known = known.into_iter().map(|(id,)| id).collect();
    let (options, state) = st
        .passkeys
        .webauthn()?
        .start_passkey_registration(me.user.id, &me.user.handle, &me.user.display_name, Some(known))
        .map_err(refused)?;
    let options = discoverable(options)?;
    Ok(Json(Challenge { challenge_id: st.passkeys.put(Pending::Mine { id: me.user.id, state }), options }))
}
pub async fn add_finish(State(st): State<AppState>, me: Me, Input(input): Input<FinishNew>) -> AppResult<StatusCode> {
    match st.passkeys.take(input.challenge_id)? {
        Pending::Mine { id, state } if id == me.user.id => {
            let key = st.passkeys.webauthn()?.finish_passkey_registration(&input.credential, &state).map_err(refused)?;
            save(&st, id, &clean_name(&input.label)?, &key).await?;
            Ok(StatusCode::CREATED)
        }
        _ => Err(bad("expired", "время вышло, попробуйте ещё раз")),
    }
}
async fn save(st: &AppState, user: Uuid, label: &str, key: &Passkey) -> AppResult<()> {
    let id: &[u8] = key.cred_id().as_ref();
    let done = sqlx::query(
        "INSERT INTO user_passkeys (user_id, credential_id, label, passkey_json) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
    )
    .bind(user)
    .bind(id)
    .bind(label)
    .bind(Db(key))
    .execute(&st.db)
    .await?;
    if done.rows_affected() == 0 {
        Err(AppError::Conflict("passkey_known", "этот ключ уже добавлен".into()))
    } else {
        Ok(())
    }
}

pub async fn login_start(State(st): State<AppState>, ClientIp(ip): ClientIp) -> AppResult<Json<Challenge>> {
    st.limiter.check("passkey", ip, 120, HOUR)?;
    let (options, state) = st.passkeys.webauthn()?.start_discoverable_authentication().map_err(refused)?;
    let options = serde_json::to_value(options)?["publicKey"].take();
    Ok(Json(Challenge { challenge_id: st.passkeys.put(Pending::Login(state)), options }))
}
#[derive(FromRow)]
struct KeyRow {
    id: Uuid,
    user_id: Uuid,
    passkey_json: Db<Passkey>,
}
pub async fn login_finish(
    State(st): State<AppState>,
    client: Client,
    jar: CookieJar,
    Input(input): Input<FinishLogin>,
) -> AppResult<(CookieJar, StatusCode)> {
    let unknown = || AppError::Refused("unknown_passkey", "этого ключа здесь не знают");
    let Pending::Login(state) = st.passkeys.take(input.challenge_id)? else { return Err(unknown()) };
    let webauthn = st.passkeys.webauthn()?;
    let (owner, key) = webauthn.identify_discoverable_authentication(&input.credential).map_err(|_| unknown())?;
    let row: Option<KeyRow> = sqlx::query_as(
        "SELECT k.id, k.user_id, k.passkey_json FROM user_passkeys k JOIN users u ON u.id = k.user_id
         WHERE k.credential_id = $1 AND k.user_id = $2 AND u.disabled_at IS NULL",
    )
    .bind(key)
    .bind(owner)
    .fetch_optional(&st.db)
    .await?;
    let row = row.ok_or_else(unknown)?;
    let mut key = row.passkey_json.0;
    let result = webauthn.finish_discoverable_authentication_v2(&input.credential, state, &key).map_err(|_| unknown())?;
    key.update_credential(&result);
    sqlx::query("UPDATE user_passkeys SET passkey_json = $2, last_used_at = now() WHERE id = $1")
        .bind(row.id)
        .bind(Db(&key))
        .execute(&st.db)
        .await?;
    Ok((auth::sign_in(&st, jar, row.user_id, "passkey", client).await?, StatusCode::NO_CONTENT))
}
