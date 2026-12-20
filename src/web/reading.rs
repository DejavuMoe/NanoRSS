//! Entries and unread counters (docs/design.md §9).

use super::ApiId;
use super::{ApiError, ApiJson, ApiQuery, AppState};
use crate::store;
use crate::store::reading::{
    self, Counters, Cursor, EntryDetail, EntrySummary, MarkBefore, Scope, ScopeFilter, View, ZhRules,
};
use crate::store::settings::Settings;
use crate::store::translations;
use crate::translate::{self, Provider};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    #[default]
    Desc,
    Asc,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    #[serde(default)]
    view: View,
    feed_id: Option<i64>,
    folder_id: Option<i64>,
    cursor: Option<String>,
    /// Defaults to the `page_size` setting; at most 100.
    limit: Option<i64>,
    #[serde(default)]
    order: Order,
}

#[derive(Serialize)]
pub struct Page {
    items: Vec<EntrySummary>,
    next_cursor: Option<String>,
    /// How far "mark all read" reaches for this load: pass it as `before` to mark-read so entries that arrive
    /// later stay unread.
    newest_cursor: Option<String>,
}

fn cursor(raw: Option<&str>) -> Result<Option<Cursor>, ApiError> {
    raw.filter(|c| !c.is_empty())
        .map(|c| Cursor::decode(c).ok_or_else(|| ApiError::invalid("invalid_cursor", "malformed cursor")))
        .transpose()
}

pub async fn list_entries(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<Json<Page>, ApiError> {
    let after = cursor(q.cursor.as_deref())?;
    let scope = Scope { view: q.view, filter: ScopeFilter::from_ids(q.feed_id, q.folder_id) };
    let ascending = matches!(q.order, Order::Asc);
    let (items, next, mark) = state
        .inner
        .store
        .read(move |c| {
            let settings = Settings::load(c)?;
            let limit = q.limit.unwrap_or(settings.page_size);
            let (mut items, next, mark) = reading::list(c, &scope, after, limit, ascending)?;
            if settings.translate_titles && settings.translate_provider != Provider::Off {
                let ids: Vec<i64> = items.iter().map(|e| e.id).collect();
                let mut titles =
                    translations::titles(c, &ids, &settings.translate_target, settings.translate_provider)?;
                for e in &mut items {
                    e.title_translated = titles.remove(&e.id);
                }
            }
            let zh = ZhRules::load(c, settings.zh_convert)?;
            items.iter_mut().for_each(|e| zh.summary(e));
            Ok((items, next, mark))
        })
        .await?;
    Ok(Json(Page { items, next_cursor: next.map(Cursor::encode), newest_cursor: mark.map(MarkBefore::encode) }))
}

/// One entry as the reader shows it: with its kept translation, and the Chinese conversion that applies to its feed
/// (on the original text only: the translation is checked against what is stored, and is in its own language).
pub(super) fn detail(c: &rusqlite::Connection, id: i64) -> anyhow::Result<Option<EntryDetail>> {
    let Some(mut entry) = reading::get(c, id)? else { return Ok(None) };
    let settings = Settings::load(c)?;
    entry.translation = translate::view(c, &entry, &settings)?;
    ZhRules::load(c, settings.zh_convert)?.detail(&mut entry);
    Ok(Some(entry))
}

pub async fn get_entry(State(state): State<AppState>, ApiId(id): ApiId) -> Result<Json<EntryDetail>, ApiError> {
    let entry = state.inner.store.read(move |c| detail(c, id)).await?;
    entry.map(Json).ok_or_else(ApiError::not_found)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flags {
    read: Option<bool>,
    starred: Option<bool>,
}

/// Fetch the article's own page over the feed's route, keep its readable part next to what the feed sent,
/// and return the entry with it. Nothing readable there (or no page) is 422 `no_fulltext`, with the reason.
pub async fn fetch_fulltext(State(state): State<AppState>, ApiId(id): ApiId) -> Result<Json<EntryDetail>, ApiError> {
    let s = &state.inner;
    match s.fetcher.fulltext(id).await? {
        Ok(false) => return Err(ApiError::not_found()),
        Ok(true) => {}
        Err(crate::fetch::fulltext::Failure(why)) => return Err(ApiError::invalid("no_fulltext", why)),
    }
    let entry = s.store.read(move |c| detail(c, id)).await?;
    entry.map(Json).ok_or_else(ApiError::not_found)
}

pub async fn update_entry(
    State(state): State<AppState>,
    ApiId(id): ApiId,
    ApiJson(flags): ApiJson<Flags>,
) -> Result<StatusCode, ApiError> {
    let found =
        state.inner.store.write(move |tx| reading::set_flags(tx, id, flags.read, flags.starred, store::now())).await?;
    if found { Ok(StatusCode::NO_CONTENT) } else { Err(ApiError::not_found()) }
}

/// Either explicit `ids`, or everything in `scope` at or older than `before`
/// (the first cursor position the client has seen, so newer arrivals stay
/// unread).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkReadBody {
    ids: Option<Vec<i64>>,
    scope: Option<Scope>,
    before: Option<String>,
}

enum MarkRead {
    Ids(Vec<i64>),
    Scope(Scope, Option<MarkBefore>),
}

impl TryFrom<MarkReadBody> for MarkRead {
    type Error = ApiError;
    fn try_from(body: MarkReadBody) -> Result<Self, Self::Error> {
        match (body.ids, body.scope) {
            (Some(ids), None) if body.before.is_none() => {
                if ids.len() > reading::MAX_IDS {
                    return Err(ApiError::invalid("too_many_ids", format!("at most {} ids", reading::MAX_IDS)));
                }
                Ok(Self::Ids(ids))
            }
            (None, Some(scope)) => {
                let up_to = body
                    .before
                    .as_deref()
                    .map(|c| {
                        MarkBefore::decode(c).ok_or_else(|| ApiError::invalid("invalid_cursor", "malformed cursor"))
                    })
                    .transpose()?;
                Ok(Self::Scope(scope, up_to))
            }
            _ => Err(ApiError::invalid("bad_request", "send either `ids` or `scope` (with optional `before`)")),
        }
    }
}

#[derive(Serialize)]
pub struct Marked {
    marked: usize,
}

pub async fn mark_read(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<MarkReadBody>,
) -> Result<Json<Marked>, ApiError> {
    let store = &state.inner.store;
    let now = store::now();
    let request = MarkRead::try_from(body)?;
    let marked = store
        .write(move |tx| match request {
            MarkRead::Ids(ids) => reading::mark_read_ids(tx, &ids, now),
            MarkRead::Scope(scope, before) => reading::mark_read_scope(tx, &scope, before, now),
        })
        .await?;
    Ok(Json(Marked { marked }))
}

pub async fn counters(State(state): State<AppState>) -> Result<Json<Counters>, ApiError> {
    Ok(Json(state.inner.store.read(reading::counters).await?))
}
