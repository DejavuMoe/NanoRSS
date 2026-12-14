//! GitHub token and repository subscriptions (docs/design.md §6, §9).

use super::feeds::{check_folder, check_proxy};
use super::{ApiError, ApiJson, AppState};
use crate::github::{self, AddError, AddRepo, SourceSpec, TokenError, TokenStatus};
use crate::store::feeds::{FeedInfo, ProxyMode};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;
use zeroize::Zeroizing;

pub async fn get_token(State(state): State<AppState>) -> Result<Json<TokenStatus>, ApiError> {
    Ok(Json(state.inner.github.token_status().await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenBody {
    token: String,
}

/// Validate against GitHub, then store sealed; the token is never returned.
pub async fn put_token(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<TokenBody>,
) -> Result<Json<TokenStatus>, ApiError> {
    let token = Zeroizing::new(body.token);
    match state.inner.github.set_token(token).await? {
        Ok(status) => Ok(Json(status)),
        Err(TokenError::Malformed) => Err(ApiError::invalid("invalid_token", "the token is empty or malformed")),
        Err(TokenError::Rejected) => Err(ApiError::invalid("invalid_token", "GitHub rejected this token")),
        Err(TokenError::Upstream(m)) => Err(ApiError::new(StatusCode::BAD_GATEWAY, "github_unreachable", m)),
    }
}

pub async fn delete_token(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    state.inner.github.delete_token().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoBody {
    repo: String,
    sources: Vec<SourceSpec>,
    folder_id: Option<i64>,
    #[serde(default)]
    proxy_mode: ProxyMode,
    proxy_id: Option<i64>,
}

/// Subscribe to a repository's releases / commits / tags.
pub async fn add_repo(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<RepoBody>,
) -> Result<(StatusCode, Json<Vec<FeedInfo>>), ApiError> {
    let repo = github::parse_repo(&body.repo)
        .ok_or_else(|| ApiError::invalid("invalid_repo", "expected owner/repo or a github.com repository URL"))?;
    github::check_sources(&body.sources).map_err(|m| ApiError::invalid("invalid_sources", m))?;
    let (mode, proxy_id, folder_id) = (body.proxy_mode, body.proxy_id, body.folder_id);
    state
        .inner
        .store
        .read(move |c| match check_proxy(c, mode, proxy_id)? {
            Ok(()) => check_folder(c, folder_id),
            Err(e) => Ok(Err(e)),
        })
        .await??;
    let req = AddRepo { repo, sources: body.sources, folder_id, proxy_mode: mode, proxy_id };
    // In a task of its own: the first fetches and their rollback finish even if the client goes away.
    let github = state.inner.github.clone();
    let added = tokio::spawn(async move { github.add_repo(req).await }).await.map_err(anyhow::Error::from)??;
    match added {
        Ok(feeds) => {
            state.inner.fetcher.wake();
            Ok((StatusCode::CREATED, Json(feeds)))
        }
        Err(AddError::Invalid(code, m)) => Err(ApiError::invalid(code, m)),
        Err(AddError::Duplicate(m)) => Err(ApiError::conflict("duplicate", m)),
        Err(AddError::Failed(m)) => Err(ApiError::invalid("fetch_failed", m)),
    }
}
