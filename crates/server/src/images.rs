//! Картинки сервисов отдаёт сам Хаб: странице хватает одного адреса, а сервис может быть виден только ему.
//! Подпись в ссылке не даёт просить через Хаб что угодно: забрать можно только то, что прислал сервис.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use futures_util::TryStreamExt;
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    auth::Me,
    bridge,
    error::{AppError, AppResult, Path, Query},
    services::Service,
    state::AppState,
};

const LIMIT: u64 = 20 << 20;

/// Ссылка на картинку через Хаб. Чужие адреса не принимаются.
pub fn link(st: &AppState, s: &Service, url: &str) -> Option<String> {
    let path = match url.strip_prefix(&s.public_url).or_else(|| url.strip_prefix(s.base())) {
        Some(rest) if rest.starts_with('/') => rest,
        _ if url.starts_with('/') && !url.starts_with("//") => url,
        _ => return None,
    };
    let signature = st.vault.sign("image", format!("{}|{path}", s.id).as_bytes());
    Some(format!("/api/images/{}/{}?path={}", s.id, &signature[..22], crate::oidc::encode(path)))
}

#[derive(Deserialize)]
pub struct Which {
    path: String,
}
pub async fn get(
    State(st): State<AppState>,
    _: Me,
    Path((service, signature)): Path<(Uuid, String)>,
    Query(q): Query<Which>,
) -> AppResult<Response> {
    let right = st.vault.sign("image", format!("{service}|{}", q.path).as_bytes());
    if signature.len() != 22 || !crate::crypto::secrets_match(&right[..22], &signature) {
        return Err(AppError::NotFound);
    }
    let s = Service::find(&st.db, service).await?;
    let res = bridge::picture(&st, &s, &format!("{}{}", s.base(), q.path)).await.map_err(|_| AppError::NotFound)?;
    let kind = res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    // SVG мог бы принести скрипт на адрес Хаба
    let picture = kind.starts_with("image/") && !kind.contains("svg");
    if !picture || res.content_length().unwrap_or(0) > LIMIT {
        return Err(AppError::NotFound);
    }
    let kind = HeaderValue::from_str(&kind).map_err(|_| AppError::NotFound)?;
    let length = res.headers().get(header::CONTENT_LENGTH).cloned();
    let mut left = LIMIT;
    let stream = res.bytes_stream().map_err(std::io::Error::other).and_then(move |chunk| {
        let fits = left.checked_sub(chunk.len() as u64);
        left = fits.unwrap_or(0);
        std::future::ready(if fits.is_some() { Ok(chunk) } else { Err(std::io::Error::other("the picture is too large")) })
    });
    let mut out = Body::from_stream(stream).into_response();
    out.headers_mut().insert(header::CONTENT_TYPE, kind);
    out.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=604800"));
    if let Some(length) = length {
        out.headers_mut().insert(header::CONTENT_LENGTH, length);
    }
    Ok(out)
}
