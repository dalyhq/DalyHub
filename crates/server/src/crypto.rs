//! Случайные токены, хеши, PKCE, пароли и всё, что выводится из `DALYHUB_SECRET_KEY`.

use std::sync::LazyLock;

use anyhow::Context;
use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use aws_lc_rs::{
    aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey},
    hkdf::{HKDF_SHA256, KeyType, Salt},
    hmac,
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub fn b64(data: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(data)
}
pub fn b64_decode(data: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(data.trim_end_matches('=')).ok()
}

/// Случайные байты из системного генератора. Его отказ — поломка окружения: запрос получит 500.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], getrandom::Error> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf)?;
    Ok(buf)
}
/// 256 бит в base64url: коды, state, nonce, verifier и токены.
pub fn random_token() -> Result<String, getrandom::Error> {
    Ok(b64(random_bytes::<32>()?))
}
/// Код, который человек читает и вводит: `n` знаков из `alphabet` без перекоса в начало алфавита.
pub fn random_code(alphabet: &[u8], n: usize) -> Result<String, getrandom::Error> {
    let limit = 256 - 256 % alphabet.len();
    let mut out = String::with_capacity(n);
    while out.len() < n {
        for b in random_bytes::<32>()? {
            if usize::from(b) < limit && out.len() < n {
                out.push(char::from(alphabet[usize::from(b) % alphabet.len()]));
            }
        }
    }
    Ok(out)
}

pub fn sha256(data: impl AsRef<[u8]>) -> [u8; 32] {
    Sha256::digest(data.as_ref()).into()
}
/// PKCE S256: base64url(sha256(verifier)).
pub fn pkce_challenge(verifier: &str) -> String {
    b64(sha256(verifier))
}
/// verifier и challenge по RFC 7636: 43–128 символов из unreserved.
pub fn valid_pkce(value: &str) -> bool {
    (43..=128).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~'))
}
/// at_hash из OIDC Core 3.1.3.6: левая половина sha256 от access_token.
pub fn at_hash(access_token: &str) -> String {
    b64(&sha256(access_token)[..16])
}
/// Сравнение секретов за постоянное время. Хеши выравнивают длину, поэтому не утекает и она.
pub fn secrets_match(a: &str, b: &str) -> bool {
    sha256(a).ct_eq(&sha256(b)).into()
}

// ─── Пароли людей ───

/// Столько советует OWASP: 19 МиБ, два прохода
fn argon() -> anyhow::Result<Argon2<'static>> {
    let params = Params::new(19 * 1024, 2, 1, None).map_err(|e| anyhow::anyhow!("argon2 parameters: {e}"))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}
fn hash(password: &str) -> anyhow::Result<String> {
    let salt = random_bytes::<16>().map_err(|e| anyhow::anyhow!("system random generator failed: {e}"))?;
    let hash = argon()?.hash_password_with_salt(password.as_bytes(), &salt).map_err(|e| anyhow::anyhow!("argon2: {e}"))?;
    Ok(hash.to_string())
}
/// Долгий расчёт, поэтому в отдельном потоке.
pub async fn hash_password(password: String) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || hash(&password)).await?
}
/// `None` вместо хеша — такого человека нет или у него нет пароля. Считаем всё равно: по времени ответа этого не видно.
pub async fn check_password(password: String, stored: Option<String>) -> anyhow::Result<bool> {
    static NOBODY: LazyLock<Option<String>> = LazyLock::new(|| hash("никто").ok());
    tokio::task::spawn_blocking(move || {
        let known = stored.is_some();
        let text = stored.or_else(|| NOBODY.clone()).context("no password hash")?;
        let parsed = PasswordHash::new(&text).map_err(|e| anyhow::anyhow!("broken password hash: {e}"))?;
        Ok(argon()?.verify_password(password.as_bytes(), &parsed).is_ok() && known)
    })
    .await?
}

// ─── Ключ сервера ───

struct Len(usize);
impl KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

/// Шифрует то, что лежит в базе, и выводит токены мостов: украденная копия базы их не раскроет.
/// Со сменой `DALYHUB_SECRET_KEY` сервисы придётся подключить заново.
pub struct Vault {
    seal: LessSafeKey,
    mac: hmac::Key,
}
const SEALED: &str = "v1.";

impl Vault {
    pub fn new(secret: &[u8]) -> anyhow::Result<Self> {
        let main = Salt::new(HKDF_SHA256, b"dalyhub").extract(secret);
        let derive = |what: &[u8]| -> anyhow::Result<[u8; 32]> {
            let mut out = [0; 32];
            let failed = |_| anyhow::anyhow!("cannot derive a key");
            main.expand(&[what], Len(32)).map_err(failed)?.fill(&mut out).map_err(failed)?;
            Ok(out)
        };
        let seal =
            UnboundKey::new(&AES_256_GCM, &derive(b"secrets in the database")?).map_err(|_| anyhow::anyhow!("cannot derive a key"))?;
        Ok(Self { seal: LessSafeKey::new(seal), mac: hmac::Key::new(hmac::HMAC_SHA256, &derive(b"signatures")?) })
    }
    /// `place` — чей это секрет: переставленный в другую строку базы, он не откроется.
    pub fn seal(&self, place: &str, data: impl Into<Vec<u8>>) -> anyhow::Result<String> {
        let nonce = random_bytes::<NONCE_LEN>().map_err(|e| anyhow::anyhow!("system random generator failed: {e}"))?;
        let mut data = data.into();
        self.seal
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(place), &mut data)
            .map_err(|_| anyhow::anyhow!("cannot encrypt a secret"))?;
        Ok(format!("{SEALED}{}", b64([&nonce[..], &data].concat())))
    }
    /// `None` — ключ сменился или запись испорчена.
    pub fn open(&self, place: &str, sealed: &str) -> Option<Vec<u8>> {
        let mut raw = b64_decode(sealed.strip_prefix(SEALED)?)?;
        let (nonce, data) = raw.split_first_chunk_mut::<NONCE_LEN>()?;
        Some(self.seal.open_in_place(Nonce::assume_unique_for_key(*nonce), Aad::from(place), data).ok()?.to_vec())
    }
    /// Подпись того, что сервер раздаёт сам себе: адреса картинок, токены мостов.
    pub fn sign(&self, what: &str, data: &[u8]) -> String {
        let mut ctx = hmac::Context::with_key(&self.mac);
        ctx.update(what.as_bytes());
        ctx.update(&[0]);
        ctx.update(data);
        b64(ctx.sign())
    }
    pub fn verify(&self, what: &str, data: &[u8], signature: &str) -> bool {
        secrets_match(&self.sign(what, data), signature)
    }
}

// ─── ES256 ───

pub fn new_pair() -> anyhow::Result<EcdsaKeyPair> {
    EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).map_err(|_| anyhow::anyhow!("cannot make a key"))
}
pub fn read_pair(pkcs8: &[u8]) -> Option<EcdsaKeyPair> {
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8).ok()
}
/// Ключ из файла `.p8`, который выдаёт Apple.
pub fn read_pem(pem: &str) -> anyhow::Result<EcdsaKeyPair> {
    let body: String = pem.replace("\\n", "\n").lines().map(str::trim).filter(|l| !l.starts_with("-----")).collect();
    let der = base64::engine::general_purpose::STANDARD.decode(body).context("not a PEM file")?;
    EcdsaKeyPair::from_private_key_der(&ECDSA_P256_SHA256_FIXED_SIGNING, &der).map_err(|_| anyhow::anyhow!("not a P-256 key"))
}
/// Compact JWS с alg ES256.
pub fn jwt(key: &EcdsaKeyPair, head: &Value, claims: &Value) -> anyhow::Result<String> {
    let text = format!("{}.{}", b64(head.to_string()), b64(claims.to_string()));
    let signed = key.sign(&SystemRandom::new(), text.as_bytes()).map_err(|_| anyhow::anyhow!("cannot sign"))?;
    Ok(format!("{text}.{}", b64(signed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        assert_eq!(pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(valid_pkce("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk") && !valid_pkce("short") && !valid_pkce(&"+".repeat(43)));
    }

    #[test]
    fn secrets_are_sealed_to_their_place() {
        let vault = Vault::new(&[7; 32]).unwrap();
        let sealed = vault.seal("key:1", "секрет").unwrap();
        assert_ne!(sealed, vault.seal("key:1", "секрет").unwrap());
        assert_eq!(vault.open("key:1", &sealed).as_deref(), Some("секрет".as_bytes()));
        assert_eq!((vault.open("key:2", &sealed), vault.open("key:1", "v1.AAAA")), (None, None));
        assert_eq!(Vault::new(&[8; 32]).unwrap().open("key:1", &sealed), None);
    }

    #[test]
    fn signature_belongs_to_one_purpose() {
        let vault = Vault::new(&[7; 32]).unwrap();
        let s = vault.sign("image", b"/a");
        assert!(vault.verify("image", b"/a", &s) && !vault.verify("image", b"/b", &s) && !vault.verify("bridge", b"/a", &s));
        // Граница между делом и данными однозначна
        assert_ne!(vault.sign("a", b"bc"), vault.sign("ab", b"c"));
    }

    #[test]
    fn codes_use_only_their_alphabet() {
        let code = random_code(b"0123456789", 6).unwrap();
        assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()), "{code}");
    }

    #[tokio::test]
    async fn password_is_checked_even_for_nobody() {
        let stored = hash_password("стеклянный парус".into()).await.unwrap();
        assert!(stored.starts_with("$argon2id$"));
        assert!(check_password("стеклянный парус".into(), Some(stored.clone())).await.unwrap());
        assert!(!check_password("стеклянный Парус".into(), Some(stored)).await.unwrap());
        assert!(!check_password("никто".into(), None).await.unwrap());
    }
}
