//! Secondary reader window lifecycle, WebSocket texthooker controls and line history.

use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::db::models::{AppSettings, TextLine};
use crate::error::AppResult;
use crate::events::{
    TelemetrySnapshot, TexthookStatusEvent, SETTINGS_UPDATED, TELEMETRY_UPDATED,
};
use crate::state::AppState;
use crate::texthook::normalize_ws_url;

pub const READER_WINDOW_LABEL: &str = "reader";
pub const READER_WINDOW_TITLE: &str = "Kotozumi Reader";
const DEFAULT_HISTORY_LIMIT: i64 = 200;

/// Opens (or focuses) the secondary reader panel window and ensures the texthooker connects.
pub(crate) async fn ensure_reader_window(app: &AppHandle, state: &AppState) -> AppResult<()> {
    let settings = state.repo.get_settings().await?;

    if let Some(window) = app.get_webview_window(READER_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    } else {
        WebviewWindowBuilder::new(
            app,
            READER_WINDOW_LABEL,
            WebviewUrl::App("index.html?window=reader".into()),
        )
        .title(READER_WINDOW_TITLE)
        .inner_size(420.0, 900.0)
        .min_inner_size(320.0, 420.0)
        .always_on_top(settings.reader_always_on_top)
        .build()?;
    }

    if !state.texthook.is_active() {
        let _ = state.texthook.connect(None)?;
    }

    Ok(())
}

#[tauri::command]
pub async fn open_reader_window(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    ensure_reader_window(&app, &state).await
}

#[tauri::command]
pub async fn set_reader_always_on_top(
    app: AppHandle,
    state: State<'_, AppState>,
    always_on_top: bool,
) -> AppResult<AppSettings> {
    let mut settings = state.repo.get_settings().await?;
    settings.reader_always_on_top = always_on_top;
    let saved = state.repo.save_settings(&settings).await?;

    if let Some(window) = app.get_webview_window(READER_WINDOW_LABEL) {
        window.set_always_on_top(always_on_top)?;
    }
    let _ = app.emit(SETTINGS_UPDATED, &saved);
    Ok(saved)
}

#[tauri::command]
pub async fn texthook_connect(
    state: State<'_, AppState>,
    url: Option<String>,
) -> AppResult<TexthookStatusEvent> {
    if let Some(raw_url) = url {
        let clean = normalize_ws_url(&raw_url)?;
        let mut settings = state.repo.get_settings().await?;
        settings.texthook_ws_url = clean.clone();
        state.repo.save_settings(&settings).await?;
        return state.texthook.connect(Some(clean));
    }
    state.texthook.connect(None)
}

#[tauri::command]
pub fn texthook_disconnect(state: State<'_, AppState>) -> TexthookStatusEvent {
    state.texthook.disconnect()
}

#[tauri::command]
pub fn texthook_status(state: State<'_, AppState>) -> TexthookStatusEvent {
    state.texthook.status()
}

#[tauri::command]
pub fn get_telemetry_state(state: State<'_, AppState>) -> TelemetrySnapshot {
    state.telemetry.snapshot()
}

#[tauri::command]
pub async fn bind_reader_session(
    app: AppHandle,
    state: State<'_, AppState>,
    vn_id: Option<i64>,
) -> AppResult<TelemetrySnapshot> {
    let running_sid = vn_id.and_then(|id| state.sessions.get(id).map(|g| g.session_id));
    let snapshot = state
        .telemetry
        .bind_manual_or_running(&state.repo, vn_id, running_sid)
        .await?;
    let _ = app.emit(TELEMETRY_UPDATED, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn list_recent_lines(
    state: State<'_, AppState>,
    vn_id: Option<i64>,
    limit: Option<i64>,
) -> AppResult<Vec<TextLine>> {
    state
        .repo
        .list_recent_lines(vn_id, limit.unwrap_or(DEFAULT_HISTORY_LIMIT))
        .await
}

#[tauri::command]
pub async fn delete_text_line(
    app: AppHandle,
    state: State<'_, AppState>,
    line_id: i64,
) -> AppResult<TextLine> {
    let deleted = state.repo.delete_text_line(line_id).await?;
    if let Some(snapshot) = state.telemetry.on_line_deleted(deleted.session_id, deleted.char_count) {
        let _ = app.emit(TELEMETRY_UPDATED, snapshot);
    }
    Ok(deleted)
}
