//! Library CRUD.

use std::path::Path;

use serde::Serialize;
use tauri::State;

use super::jiten::sync_vn;
use crate::db::models::{ReadingSession, Vn, VnFilter, VnInput};
use crate::error::{AppError, AppResult};
use crate::integrations::covers;
use crate::state::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveVnResult {
    pub vn: Vn,
    /// Non-fatal problem (e.g. Jiten offline) — the VN itself was saved.
    pub warning: Option<String>,
}

/// Syncs Jiten metadata after a save; failures become a warning instead of an error.
async fn save_with_sync(state: &AppState, vn: Vn, needs_sync: bool) -> AppResult<SaveVnResult> {
    if !needs_sync {
        return Ok(SaveVnResult { vn, warning: None });
    }
    match sync_vn(state, vn.id, true).await {
        Ok(vn) => Ok(SaveVnResult { vn, warning: None }),
        Err(err) => Ok(SaveVnResult {
            vn: state.repo.require_vn(vn.id).await?,
            warning: Some(format!("VN guardada, pero no se pudo sincronizar con Jiten: {err}")),
        }),
    }
}

#[tauri::command]
pub async fn list_vns(state: State<'_, AppState>, filter: Option<VnFilter>) -> AppResult<Vec<Vn>> {
    state.repo.list_vns(&filter.unwrap_or_default()).await
}

#[tauri::command]
pub async fn get_vn(state: State<'_, AppState>, id: i64) -> AppResult<Vn> {
    state.repo.require_vn(id).await
}

#[tauri::command]
pub async fn create_vn(state: State<'_, AppState>, input: VnInput) -> AppResult<SaveVnResult> {
    let input = input.normalized().map_err(AppError::Validation)?;
    let vn = state.repo.create_vn(&input).await?;
    let needs_sync = vn.jiten_deck_id.is_some();
    save_with_sync(&state, vn, needs_sync).await
}

#[tauri::command]
pub async fn update_vn(state: State<'_, AppState>, id: i64, input: VnInput) -> AppResult<SaveVnResult> {
    let before = state.repo.require_vn(id).await?;
    let allow_unlinked = before.exe_path.trim().is_empty();
    let input = if allow_unlinked {
        input.normalized_allow_unlinked()
    } else {
        input.normalized()
    }
    .map_err(AppError::Validation)?;
    let vn = state.repo.update_vn(id, &input).await?;

    let deck_changed = before.jiten_deck_id != vn.jiten_deck_id;
    let vn = if deck_changed {
        // The old cover belongs to the previous deck.
        covers::remove_covers(&state.paths.covers_dir, id).await?;
        state.repo.set_cover_path(id, None).await?;
        state.repo.require_vn(id).await?
    } else {
        vn
    };
    let needs_sync = vn.jiten_deck_id.is_some() && (deck_changed || vn.last_jiten_sync_at.is_none());
    save_with_sync(&state, vn, needs_sync).await
}

#[tauri::command]
pub async fn link_vn_executable(
    state: State<'_, AppState>,
    id: i64,
    exe_path: String,
) -> AppResult<Vn> {
    state.repo.link_vn_executable(id, &exe_path).await
}

#[tauri::command]
pub async fn delete_vn(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    if state.sessions.is_running(id) {
        return Err(AppError::Conflict("No se puede eliminar una VN mientras se está jugando".into()));
    }
    state.repo.delete_vn(id).await?;
    if let Err(err) = covers::remove_covers(&state.paths.covers_dir, id).await {
        tracing::warn!(id, %err, "could not remove cover files");
    }
    Ok(())
}

#[tauri::command]
pub async fn list_sessions(state: State<'_, AppState>, vn_id: i64) -> AppResult<Vec<ReadingSession>> {
    state.repo.sessions_for_vn(vn_id).await
}

/// Suggests a title from an executable path (`.../RIDDLE JOKER/RiddleJoker.exe`).
#[tauri::command]
pub fn suggest_title(exe_path: String) -> String {
    suggest_title_from_path(&exe_path)
}

/// Executable stems that say nothing about the game (engines, launchers).
const GENERIC_STEMS: &[&str] = &[
    "game", "start", "launcher", "launch", "play", "main", "run", "setup", "config", "app", "bgi",
    "siglusengine", "reallive", "advhd", "cs2", "malie", "nscripter", "krkr", "tvp", "data", "exe",
];

pub fn suggest_title_from_path(exe_path: &str) -> String {
    let path = Path::new(exe_path.trim());
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let lower = stem.to_lowercase();
    let generic = stem.chars().filter(|c| c.is_alphabetic()).count() < 3
        || GENERIC_STEMS.iter().any(|g| lower == *g || lower.starts_with(&format!("{g}_")));
    let raw = if generic && !folder.is_empty() { folder } else { stem };
    clean_title(&raw)
}

/// Strips `[tags]` / `(tags)`, separators and redundant whitespace.
fn clean_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for c in raw.chars() {
        match c {
            '[' | '【' | '(' => depth += 1,
            ']' | '】' | ')' => depth = depth.saturating_sub(1),
            '_' if depth == 0 => out.push(' '),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        raw.trim().to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::suggest_title_from_path;

    #[test]
    fn suggests_titles() {
        assert_eq!(suggest_title_from_path("/vn/[180126][Yuzusoft] RIDDLE JOKER/RiddleJoker.exe"), "RiddleJoker");
        assert_eq!(suggest_title_from_path("/vn/[Yuzusoft] RIDDLE JOKER (v1.1)/SiglusEngine.exe"), "RIDDLE JOKER");
        assert_eq!(suggest_title_from_path("/vn/サクラノ詩/game.exe"), "サクラノ詩");
        assert_eq!(suggest_title_from_path("/vn/x/Sakura_no_Uta.exe"), "Sakura no Uta");
        assert_eq!(suggest_title_from_path("/vn/Steins Gate/BGI.exe"), "Steins Gate");
    }
}
