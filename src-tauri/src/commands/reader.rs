//! Secondary reader window lifecycle, WebSocket texthooker controls and line history.

use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::db::models::{AppSettings, TextLine};
use crate::error::AppResult;
use crate::events::{
    OpenOnboardingEvent, TelemetrySnapshot, TexthookStatusEvent, OPEN_ONBOARDING, SETTINGS_UPDATED,
    TELEMETRY_UPDATED,
};
use crate::state::AppState;
use crate::texthook::normalize_ws_url;

pub const READER_WINDOW_LABEL: &str = "reader";
pub const READER_WINDOW_TITLE: &str = "Kotozumi Reader";
const DEFAULT_HISTORY_LIMIT: i64 = 200;

/// Automatic opens must leave focus on the game for foreground capture.
pub(crate) async fn ensure_reader_window(
    app: &AppHandle,
    state: &AppState,
    focus: bool,
) -> AppResult<()> {
    let settings = state.repo.get_settings().await?;

    if let Some(window) = app.get_webview_window(READER_WINDOW_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        if focus {
            let _ = window.set_focus();
        }
    } else {
        WebviewWindowBuilder::new(
            app,
            READER_WINDOW_LABEL,
            WebviewUrl::App("index.html?window=reader".into()),
        )
        .title(READER_WINDOW_TITLE)
        .focused(focus)
        .inner_size(420.0, 900.0)
        .min_inner_size(320.0, 420.0)
        .always_on_top(settings.reader_always_on_top)
        .build()?;
    }

    Ok(())
}

#[tauri::command]
pub async fn open_reader_window(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    ensure_reader_window(&app, &state, true).await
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TexthookProbeResult {
    /// One of: `connected`, `refused`, `timeout`, `invalidUrl`, `error`.
    pub status: &'static str,
    pub url: String,
    pub detail: Option<String>,
}

/// Performs a quick, non-persistent WebSocket handshake test against `url` (used by onboarding
/// and settings so the user gets immediate feedback without disrupting the live reader client).
#[tauri::command]
pub async fn test_texthook_connection(url: String) -> TexthookProbeResult {
    let clean = match normalize_ws_url(&url) {
        Ok(u) => u,
        Err(err) => {
            return TexthookProbeResult {
                status: "invalidUrl",
                url: url.trim().to_owned(),
                detail: Some(err.to_string()),
            };
        }
    };

    match tokio::time::timeout(
        Duration::from_millis(2500),
        tokio_tungstenite::connect_async(&clean),
    )
    .await
    {
        Ok(Ok((mut ws, _))) => {
            let _ = ws.close(None).await;
            TexthookProbeResult {
                status: "connected",
                url: clean,
                detail: None,
            }
        }
        Ok(Err(err)) => {
            let detail = err.to_string();
            let lower = detail.to_ascii_lowercase();
            let status = if lower.contains("refused")
                || lower.contains("os error 111")
                || lower.contains("10061")
            {
                "refused"
            } else {
                "error"
            };
            TexthookProbeResult {
                status,
                url: clean,
                detail: Some(detail),
            }
        }
        Err(_) => TexthookProbeResult {
            status: "timeout",
            url: clean,
            detail: Some("Connection timed out after 2.5s".into()),
        },
    }
}

/// Focuses the main window and opens the interactive Onboarding Guide at the requested step (1..=5).
#[tauri::command]
pub fn open_onboarding_guide(app: AppHandle, step: Option<u8>) -> AppResult<()> {
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        let _ = main_win.set_focus();
    }
    let clamped = step.unwrap_or(1).clamp(1, 5);
    app.emit(OPEN_ONBOARDING, OpenOnboardingEvent { step: clamped })?;
    Ok(())
}

#[tauri::command]
pub async fn texthook_connect(
    app: AppHandle,
    state: State<'_, AppState>,
    url: Option<String>,
) -> AppResult<TexthookStatusEvent> {
    if let Some(raw_url) = url {
        let clean = normalize_ws_url(&raw_url)?;
        let mut settings = state.repo.get_settings().await?;
        settings.texthook_ws_url = clean.clone();
        let saved = state.repo.save_settings(&settings).await?;
        let _ = app.emit(SETTINGS_UPDATED, &saved);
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
    let had_manual_activity = {
        let prev = state.telemetry.snapshot();
        prev.source == crate::events::TelemetrySource::Manual
            && prev.lines_read > 0
            && prev.vn_id != vn_id
    };
    let running_sid = vn_id.and_then(|id| state.sessions.get(id).map(|g| g.session_id));
    let snapshot = state
        .telemetry
        .bind_manual_or_running(&state.repo, vn_id, running_sid)
        .await?;
    let _ = app.emit(TELEMETRY_UPDATED, &snapshot);
    if had_manual_activity {
        crate::commands::sync::trigger_auto_sync_background(app);
    }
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
    if let Some(snapshot) = state
        .telemetry
        .on_line_deleted(deleted.session_id, deleted.char_count)
    {
        let _ = app.emit(TELEMETRY_UPDATED, snapshot);
    }
    Ok(deleted)
}
