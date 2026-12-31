//! Ошибки обработчиков. Наружу — `{"error": {"code", "message"}}`: по коду сайт подбирает слова на языке человека,
//! `message` нужен приложениям и тому, кто читает ответ глазами.

use axum::{
    Json,
    extract::rejection::{JsonRejection, PathRejection, QueryRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("нужно войти")]
    Unauthorized,
    /// Вход не удался, и причину можно сказать
    #[error("{1}")]
    Refused(&'static str, &'static str),
    #[error("{1}")]
    Forbidden(&'static str, &'static str),
    #[error("не найдено")]
    NotFound,
    #[error("{message}")]
    Bad { code: &'static str, message: String },
    #[error("{1}")]
    Conflict(&'static str, String),
    #[error("слишком много попыток, попробуйте через минуту")]
    TooMany,
    /// Сервис, Docker или провайдер не ответил: стоит повторить позже
    #[error("{1}")]
    Unavailable(&'static str, String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

pub fn bad(code: &'static str, message: impl Into<String>) -> AppError {
    AppError::Bad { code, message: message.into() }
}

impl AppError {
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unauthorized | Self::Refused(..) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(..) => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Bad { .. } => StatusCode::BAD_REQUEST,
            Self::Conflict(..) => StatusCode::CONFLICT,
            Self::TooMany => StatusCode::TOO_MANY_REQUESTS,
            Self::Unavailable(..) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::Refused(code, _) | Self::Forbidden(code, _) | Self::Conflict(code, _) | Self::Unavailable(code, _) => code,
            Self::Bad { code, .. } => code,
            Self::NotFound => "not_found",
            Self::TooMany => "too_many_requests",
            Self::Internal(_) => "internal",
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let message = match &self {
            Self::Internal(e) => {
                tracing::error!(error = format!("{e:#}"), "request failed");
                "на сервере что-то сломалось, подробности — в его журнале".to_string()
            }
            e => e.to_string(),
        };
        let mut res = (self.status(), Json(json!({"error": {"code": self.code(), "message": message}}))).into_response();
        if matches!(self, Self::TooMany) {
            res.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
        }
        res
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        if matches!(e, sqlx::Error::RowNotFound) { Self::NotFound } else { Self::Internal(e.into()) }
    }
}
impl From<getrandom::Error> for AppError {
    fn from(e: getrandom::Error) -> Self {
        Self::Internal(anyhow::anyhow!("system random generator failed: {e}"))
    }
}
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::Internal(e.into())
    }
}
impl From<JsonRejection> for AppError {
    fn from(e: JsonRejection) -> Self {
        bad("bad_json", format!("неверный запрос: {}", e.body_text()))
    }
}
impl From<QueryRejection> for AppError {
    fn from(e: QueryRejection) -> Self {
        bad("bad_query", format!("неверный запрос: {}", e.body_text()))
    }
}
impl From<PathRejection> for AppError {
    fn from(_: PathRejection) -> Self {
        Self::NotFound
    }
}
impl From<dalyhub_docker::Trouble> for AppError {
    fn from(e: dalyhub_docker::Trouble) -> Self {
        use dalyhub_docker::Trouble;
        let code = match &e {
            Trouble::NoDocker => "no_docker",
            Trouble::Image { .. } => "download_failed",
            Trouble::PortTaken(_) => "port_taken",
            Trouble::Folder(_) => "folder_failed",
            Trouble::Unhealthy { role, log } => {
                // Контейнера уже может не быть: журнал остаётся только здесь
                tracing::warn!(role, "the container did not start:\n{log}");
                "unhealthy"
            }
            Trouble::Dump(_) => "dump_failed",
            Trouble::Exists => return Self::Conflict("already_installed", e.to_string()),
            Trouble::Docker(_) | Trouble::File(_) => "docker_failed",
        };
        Self::Unavailable(code, e.to_string())
    }
}

/// Разбор тела и адреса, ошибки которого выглядят как остальные ошибки API.
#[derive(axum::extract::FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct Input<T>(pub T);
#[derive(axum::extract::FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(AppError))]
pub struct Query<T>(pub T);
#[derive(axum::extract::FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(AppError))]
pub struct Path<T>(pub T);

pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ").map(str::trim)
}
