//! Jiten search, metadata sync and cover caching.

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::db::models::{JitenMetadata, Vn};
use crate::error::{AppError, AppResult};
use crate::events::{RefreshProgress, JITEN_REFRESH_PROGRESS};
use crate::integrations::covers;
use crate::integrations::jiten::{normalize_vndb_id, JitenDeck, JitenDeckPreview, JitenError};
use crate::state::AppState;

fn metadata_from_deck(deck: &JitenDeck, authenticated: bool) -> JitenMetadata {
    let preview = deck.preview(authenticated);
    JitenMetadata {
        deck_id: deck.deck_id,
        original_title: deck.original_title.clone().filter(|t| !t.trim().is_empty()),
        vndb_id: preview.vndb_id,
        cover_url: deck.cover_url().map(str::to_owned),
        total_chars: deck.character_count.filter(|c| *c > 0),
        difficulty: preview.difficulty,
        coverage: preview.coverage,
        unique_coverage: preview.unique_coverage,
    }
}

/// Downloads the deck cover into `covers/{vn_id}.{ext}` and records its path.
async fn cache_cover(state: &AppState, vn_id: i64, deck: &JitenDeck) -> AppResult<()> {
    let Some(url) = deck.cover_url() else {
        return Ok(());
    };
    let image = state.jiten.download_image(url).await?;
    if !covers::is_image_content_type(image.content_type.as_deref()) {
        return Err(JitenError::Decode(format!("la carátula no es una imagen ({url})")).into());
    }
    let ext = covers::extension_for(image.content_type.as_deref(), url);
    let path = covers::save_cover(&state.paths.covers_dir, vn_id, &image.bytes, ext).await?;
    state.repo.set_cover_path(vn_id, Some(&path.to_string_lossy())).await
}

fn cover_missing(vn: &Vn) -> bool {
    vn.cover_local_path
        .as_deref()
        .is_none_or(|p| !std::path::Path::new(p).is_file())
}

/// Fetches `/detail` for the VN's deck, caches metadata in SQLite and the cover on disk.
/// Cover failures are logged but never fail the sync.
pub(crate) async fn sync_vn(state: &AppState, vn_id: i64, force_cover: bool) -> AppResult<Vn> {
    let vn = state.repo.require_vn(vn_id).await?;
    let deck_id = vn
        .jiten_deck_id
        .ok_or_else(|| AppError::Validation(format!("«{}» no está vinculada a Jiten", vn.title)))?;

    let api_key = state.jiten_api_key().await;
    let deck = state.jiten.deck_detail(deck_id, api_key.as_deref()).await?;
    let meta = metadata_from_deck(&deck, api_key.is_some());
    let updated = state.repo.apply_jiten_metadata(vn_id, &meta, Utc::now()).await?;

    if force_cover || cover_missing(&updated) {
        if let Err(err) = cache_cover(state, vn_id, &deck).await {
            tracing::warn!(vn_id, %err, "cover download failed");
        }
    }
    state.repo.require_vn(vn_id).await
}

/// Searches Jiten visual novels by title, or resolves a VNDB id / URL (`v2002`).
#[tauri::command]
pub async fn jiten_search(state: State<'_, AppState>, query: String) -> AppResult<Vec<JitenDeckPreview>> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let api_key = state.jiten_api_key().await;
    let key = api_key.as_deref();

    let decks = match normalize_vndb_id(query) {
        Some(vndb_id) => {
            let mut decks = Vec::new();
            for id in state.jiten.deck_ids_by_vndb(&vndb_id, key).await?.into_iter().take(5) {
                match state.jiten.deck_detail(id, key).await {
                    Ok(deck) => decks.push(deck),
                    Err(JitenError::NotFound) => continue,
                    Err(err) => return Err(err.into()),
                }
            }
            decks
        }
        None => state.jiten.search_visual_novels(query, key).await?,
    };
    Ok(decks.iter().map(|d| d.preview(key.is_some())).collect())
}

/// Re-fetches Jiten metadata (and the cover) for a single VN.
#[tauri::command]
pub async fn refresh_vn_metadata(state: State<'_, AppState>, id: i64) -> AppResult<Vn> {
    sync_vn(&state, id, true).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshFailure {
    pub vn_id: i64,
    pub title: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshSummary {
    pub total: usize,
    pub updated: usize,
    pub failed: Vec<RefreshFailure>,
    /// Set when the run stopped early (invalid key / quota exhausted).
    pub aborted: Option<String>,
}

/// Refreshes every Jiten-linked VN sequentially, emitting `jiten-refresh-progress`.
/// Stops early on auth / quota errors to avoid burning the daily deck quota.
#[tauri::command]
pub async fn refresh_library_metadata(app: AppHandle, state: State<'_, AppState>) -> AppResult<RefreshSummary> {
    let _guard = state
        .refresh_lock
        .try_lock()
        .map_err(|_| AppError::Conflict("Ya hay una actualización de Jiten en curso".into()))?;

    let vns = state.repo.list_jiten_linked().await?;
    let total = vns.len();
    let mut summary = RefreshSummary { total, updated: 0, failed: Vec::new(), aborted: None };

    for (index, vn) in vns.iter().enumerate() {
        let result = sync_vn(&state, vn.id, false).await;
        let error = result.as_ref().err().map(ToString::to_string);
        match result {
            Ok(_) => summary.updated += 1,
            Err(err) => {
                let fatal = matches!(
                    err,
                    AppError::Jiten(JitenError::Unauthorized | JitenError::RateLimited)
                );
                summary.failed.push(RefreshFailure { vn_id: vn.id, title: vn.title.clone(), message: err.to_string() });
                if fatal {
                    summary.aborted = Some(err.to_string());
                }
            }
        }
        let _ = app.emit(
            JITEN_REFRESH_PROGRESS,
            RefreshProgress {
                current: index + 1,
                total,
                vn_id: Some(vn.id),
                title: Some(vn.title.clone()),
                error,
                done: false,
            },
        );
        if summary.aborted.is_some() {
            break;
        }
    }

    let _ = app.emit(
        JITEN_REFRESH_PROGRESS,
        RefreshProgress { current: total, total, vn_id: None, title: None, error: summary.aborted.clone(), done: true },
    );
    Ok(summary)
}
