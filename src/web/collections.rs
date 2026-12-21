//! Collection management (docs/design.md §7, §9).

use super::ApiId;
use super::{ApiError, ApiJson, AppState};
use crate::public;
use crate::store;
use crate::store::collections::{self as col, Collection, PublicZh, Settings, ShowContent, TrFields, TrMode};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::Connection;
use serde::Deserialize;

const TITLE_CHARS: usize = 200;
const DESCRIPTION_CHARS: usize = 1000;
const MAX_MEMBERS: usize = 5000;

pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<Collection>>, ApiError> {
    Ok(Json(state.inner.store.read(col::list).await?))
}

pub async fn get(State(state): State<AppState>, ApiId(id): ApiId) -> Result<Json<Collection>, ApiError> {
    state.inner.store.read(move |c| col::get(c, id)).await?.map(Json).ok_or_else(ApiError::not_found)
}

/// Create and update share one body; on create, absent fields take defaults.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    title: Option<String>,
    #[serde(default, deserialize_with = "store::double_option")]
    description: Option<Option<String>>,
    enabled: Option<bool>,
    show_content: Option<ShowContent>,
    hide_source_urls: Option<bool>,
    noindex: Option<bool>,
    publish_opml: Option<bool>,
    publish_feeds: Option<bool>,
    max_items: Option<i64>,
    zh_convert: Option<PublicZh>,
    translate_page: Option<TrMode>,
    translate_feeds: Option<TrMode>,
    translate_fields: Option<TrFields>,
    /// A custom slug; on update, replaces the current one.
    slug: Option<String>,
    /// Update only: replace the slug with a new random one.
    #[serde(default)]
    rotate_slug: bool,
    feed_ids: Option<Vec<i64>>,
    folder_ids: Option<Vec<i64>>,
}

impl Body {
    /// `base` with this body's fields applied, validated.
    fn settings(&self, mut s: Settings) -> Result<Settings, ApiError> {
        if let Some(t) = &self.title {
            let t = t.trim();
            if t.is_empty() || t.chars().count() > TITLE_CHARS {
                return Err(ApiError::invalid("invalid_title", "the title must be 1-200 characters long"));
            }
            t.clone_into(&mut s.title);
        }
        if let Some(d) = &self.description {
            let d = d.as_deref().map(str::trim).filter(|d| !d.is_empty());
            if d.is_some_and(|d| d.chars().count() > DESCRIPTION_CHARS) {
                return Err(ApiError::invalid("invalid_description", "the description is too long"));
            }
            s.description = d.map(str::to_owned);
        }
        if let Some(n) = self.max_items {
            if !(1..=500).contains(&n) {
                return Err(ApiError::invalid("invalid_max_items", "max_items must be between 1 and 500"));
            }
            s.max_items = n;
        }
        s.enabled = self.enabled.unwrap_or(s.enabled);
        s.show_content = self.show_content.unwrap_or(s.show_content);
        s.hide_source_urls = self.hide_source_urls.unwrap_or(s.hide_source_urls);
        s.noindex = self.noindex.unwrap_or(s.noindex);
        s.publish_opml = self.publish_opml.unwrap_or(s.publish_opml);
        s.publish_feeds = self.publish_feeds.unwrap_or(s.publish_feeds);
        s.zh_convert = self.zh_convert.unwrap_or(s.zh_convert);
        s.translate_page = self.translate_page.unwrap_or(s.translate_page);
        s.translate_feeds = self.translate_feeds.unwrap_or(s.translate_feeds);
        s.translate_fields = self.translate_fields.unwrap_or(s.translate_fields);
        Ok(s)
    }

    fn check_members(&self) -> Result<(), ApiError> {
        let many = |v: &Option<Vec<i64>>| v.as_ref().is_some_and(|v| v.len() > MAX_MEMBERS);
        if many(&self.feed_ids) || many(&self.folder_ids) {
            return Err(ApiError::invalid("too_many_members", "too many feeds or folders"));
        }
        Ok(())
    }
}

/// Defaults for a new collection (the safe choices, see the schema).
fn defaults() -> Settings {
    Settings {
        title: String::new(),
        description: None,
        enabled: false,
        show_content: ShowContent::Summary,
        hide_source_urls: true,
        noindex: true,
        publish_opml: false,
        publish_feeds: true,
        max_items: 50,
        zh_convert: PublicZh::Off,
        translate_page: TrMode::Off,
        translate_feeds: TrMode::Off,
        translate_fields: TrFields::Both,
    }
}

fn check_slug(slug: &str) -> Result<String, ApiError> {
    let slug = slug.trim().to_ascii_lowercase();
    match public::slug_problem(&slug) {
        Some(p) => Err(ApiError::invalid("invalid_slug", p)),
        None => Ok(slug),
    }
}

/// Validate member ids against the database.
fn check_member_ids(
    c: &Connection,
    feeds: Option<&[i64]>,
    folders_: Option<&[i64]>,
) -> anyhow::Result<Result<(), ApiError>> {
    if let Some(ids) = feeds {
        let (missing, private) = col::check_feeds(c, ids)?;
        if let Some(id) = missing.first() {
            return Ok(Err(ApiError::invalid("invalid_feed", format!("no such feed: {id}"))));
        }
        if let Some(id) = private.first() {
            return Ok(Err(ApiError::invalid(
                "private_feed",
                format!("feed {id} belongs to a repository that is no longer public"),
            )));
        }
    }
    if let Some(ids) = folders_
        && let Some(id) = col::missing_folders(c, ids)?.first()
    {
        return Ok(Err(ApiError::invalid("invalid_folder", format!("no such folder: {id}"))));
    }
    Ok(Ok(()))
}

pub async fn create(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Body>,
) -> Result<(StatusCode, Json<Collection>), ApiError> {
    if body.rotate_slug {
        return Err(ApiError::invalid("invalid_slug", "rotate_slug only applies to existing collections"));
    }
    if body.title.is_none() {
        return Err(ApiError::invalid("invalid_title", "a title is required"));
    }
    let settings = body.settings(defaults())?;
    body.check_members()?;
    let slug = body.slug.as_deref().map(check_slug).transpose()?;
    let now = store::now();
    let created = state
        .inner
        .store
        .write(move |tx| -> anyhow::Result<Result<Collection, ApiError>> {
            if let Err(e) = check_member_ids(tx, body.feed_ids.as_deref(), body.folder_ids.as_deref())? {
                return Ok(Err(e));
            }
            let slug = match slug {
                Some(s) if col::slug_taken(tx, &s, None)? => {
                    return Ok(Err(ApiError::conflict("slug_taken", "this slug is already in use")));
                }
                Some(s) => s,
                None => public::random_slug(),
            };
            let id = col::create(tx, &slug, &settings, now)?;
            let (feeds, dirs) = (body.feed_ids.unwrap_or_default(), body.folder_ids.unwrap_or_default());
            col::set_members(tx, id, &feeds, &dirs, now)?;
            Ok(col::get(tx, id)?.ok_or_else(ApiError::not_found))
        })
        .await??;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn update(
    State(state): State<AppState>,
    ApiId(id): ApiId,
    ApiJson(body): ApiJson<Body>,
) -> Result<Json<Collection>, ApiError> {
    if body.rotate_slug && body.slug.is_some() {
        return Err(ApiError::invalid("invalid_slug", "use either slug or rotate_slug"));
    }
    body.check_members()?;
    let slug = body.slug.as_deref().map(check_slug).transpose()?;
    let now = store::now();
    let updated = state
        .inner
        .store
        .write(move |tx| -> anyhow::Result<Result<Collection, ApiError>> {
            let Some(current) = col::get(tx, id)? else { return Ok(Err(ApiError::not_found())) };
            let settings = match body.settings(current.settings.clone()) {
                Ok(s) => s,
                Err(e) => return Ok(Err(e)),
            };
            if let Err(e) = check_member_ids(tx, body.feed_ids.as_deref(), body.folder_ids.as_deref())? {
                return Ok(Err(e));
            }
            // Every check comes before the first write: an `Ok(Err(_))` commits what was already written.
            let new_slug = match slug {
                Some(s) if s == current.slug => None,
                Some(s) if col::slug_taken(tx, &s, Some(id))? => {
                    return Ok(Err(ApiError::conflict("slug_taken", "this slug is already in use")));
                }
                Some(s) => Some(s),
                None if body.rotate_slug => Some(public::random_slug()),
                None => None,
            };
            if settings != current.settings {
                col::update(tx, id, &settings, now)?;
            }
            if let Some(s) = new_slug {
                col::set_slug(tx, id, &s, now)?;
            }
            if body.feed_ids.is_some() || body.folder_ids.is_some() {
                let feeds = body.feed_ids.unwrap_or(current.feed_ids);
                let dirs = body.folder_ids.unwrap_or(current.folder_ids);
                col::set_members(tx, id, &feeds, &dirs, now)?;
            }
            Ok(col::get(tx, id)?.ok_or_else(ApiError::not_found))
        })
        .await??;
    Ok(Json(updated))
}

pub async fn delete(State(state): State<AppState>, ApiId(id): ApiId) -> Result<StatusCode, ApiError> {
    if state.inner.store.write(move |tx| col::delete(tx, id)).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}
