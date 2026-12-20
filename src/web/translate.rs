//! Translation on request and its service settings (docs/design.md §5.9, §9).

use super::reading::detail;
use super::{ApiError, ApiId, ApiJson, AppState};
use crate::store::reading::EntryDetail;
use crate::store::settings::Settings;
use crate::store::translations;
use crate::translate::{Body, Failure, Provider, Status, TestResult};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

fn failure(f: Failure) -> ApiError {
    match f.code {
        "translation_unreachable" => ApiError::new(StatusCode::BAD_GATEWAY, f.code, f.message),
        _ if f.is_conflict() => ApiError::conflict(f.code, f.message),
        _ => ApiError::invalid(f.code, f.message),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslateBody {
    /// The body the reader shows.
    #[serde(default)]
    body: Body,
    /// Translate again even when what is kept still fits (another model, a poor answer).
    #[serde(default)]
    force: bool,
}

/// Translate the entry (or return what is kept, when it still fits) and return the entry with it.
pub async fn translate(
    State(state): State<AppState>,
    ApiId(id): ApiId,
    ApiJson(req): ApiJson<TranslateBody>,
) -> Result<Json<EntryDetail>, ApiError> {
    let translator = state.inner.translator.clone();
    // In a task of its own: a reader who moves on before the answer still gets it kept (it was paid for).
    let done = tokio::spawn(async move { translator.translate(id, req.body, req.force).await })
        .await
        .map_err(anyhow::Error::from)??;
    match done {
        None => return Err(ApiError::not_found()),
        Some(Err(f)) => return Err(failure(f)),
        Some(Ok(())) => {}
    }
    let entry = state.inner.store.read(move |c| detail(c, id)).await?;
    entry.map(Json).ok_or_else(ApiError::not_found)
}

/// Forget the entry's translation for the configured target and service.
pub async fn discard(State(state): State<AppState>, ApiId(id): ApiId) -> Result<StatusCode, ApiError> {
    state
        .inner
        .store
        .write(move |tx| {
            let s = Settings::load(tx)?;
            if s.translate_provider != Provider::Off {
                translations::delete(tx, id, &s.translate_target, s.translate_provider)?;
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn status(State(state): State<AppState>) -> Result<Json<Status>, ApiError> {
    Ok(Json(state.inner.translator.status().await?))
}

fn provider(raw: &str) -> Result<Provider, ApiError> {
    match Provider::parse(raw) {
        Provider::Off => Err(ApiError::not_found()),
        p => Ok(p),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyBody {
    key: String,
}

/// Keep a service's API key, sealed; it is never returned, only its last four characters.
pub async fn put_key(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<KeyBody>,
) -> Result<Json<Status>, ApiError> {
    let p = provider(&raw)?;
    let t = &state.inner.translator;
    t.set_key(p, Zeroizing::new(body.key)).await?.map_err(failure)?;
    Ok(Json(t.status().await?))
}

pub async fn delete_key(State(state): State<AppState>, Path(raw): Path<String>) -> Result<Json<Status>, ApiError> {
    let p = provider(&raw)?;
    let t = &state.inner.translator;
    t.delete_key(p).await?;
    Ok(Json(t.status().await?))
}

/// Translate a short text with the saved settings and key.
pub async fn test(State(state): State<AppState>) -> Result<Json<TestResult>, ApiError> {
    Ok(Json(state.inner.translator.test().await?.map_err(failure)?))
}

#[derive(Serialize)]
pub struct Cleared {
    cleared: usize,
}

/// Forget every kept translation.
pub async fn clear(State(state): State<AppState>) -> Result<Json<Cleared>, ApiError> {
    let cleared = state.inner.store.write(|tx| translations::clear(tx)).await?;
    Ok(Json(Cleared { cleared }))
}
