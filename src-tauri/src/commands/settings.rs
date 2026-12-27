//! Preferences, platform information and Jiten credential management.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::reader::READER_WINDOW_LABEL;
use crate::db::models::AppSettings;
use crate::error::{AppError, AppResult};
use crate::events::{SETTINGS_UPDATED, TELEMETRY_UPDATED};
use crate::integrations::jiten::JitenError;
use crate::integrations::secrets::mask_secret;
use crate::platform::PlatformInfo;
use crate::state::{AppPaths, AppState};
use crate::texthook::normalize_ws_url;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: &'static str,
    pub paths: AppPaths,
}

/// Credential status for the UI. The key itself never leaves the backend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JitenKeyStatus {
    pub configured: bool,
    pub masked: Option<String>,
    /// `Some(true|false)` after a verification round-trip, `None` if not checked / unreachable.
    pub valid: Option<bool>,
    pub message: Option<String>,
}

impl JitenKeyStatus {
    fn from_key(key: Option<&str>) -> Self {
        Self { configured: key.is_some(), masked: key.map(mask_secret), valid: None, message: None }
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    state.repo.get_settings().await
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> AppResult<AppSettings> {
    settings.texthook_ws_url = normalize_ws_url(&settings.texthook_ws_url)?;
    let saved = state.repo.save_settings(&settings).await?;

    state
        .texthook
        .update_config(&saved.texthook_ws_url, saved.texthook_dedup_ms)?;
    let snap = state.telemetry.set_afk_timeout_secs(saved.afk_timeout_secs);
    let _ = app.emit(TELEMETRY_UPDATED, snap);

    if let Some(window) = app.get_webview_window(READER_WINDOW_LABEL) {
        let _ = window.set_always_on_top(saved.reader_always_on_top);
    }
    let _ = app.emit(SETTINGS_UPDATED, &saved);

    Ok(saved)
}

#[tauri::command]
pub fn get_platform_info(state: State<'_, AppState>) -> PlatformInfo {
    state.platform.info()
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo { version: env!("CARGO_PKG_VERSION"), paths: state.paths.clone() }
}

#[tauri::command]
pub async fn jiten_key_status(state: State<'_, AppState>) -> AppResult<JitenKeyStatus> {
    let key = state.secrets.jiten_api_key().await?;
    Ok(JitenKeyStatus::from_key(key.as_deref()))
}

async fn verify(state: &AppState, key: &str) -> JitenKeyStatus {
    let mut status = JitenKeyStatus::from_key(Some(key));
    match state.jiten.verify_api_key(key).await {
        Ok(()) => status.valid = Some(true),
        Err(JitenError::Unauthorized) => {
            status.valid = Some(false);
            status.message = Some(JitenError::Unauthorized.to_string());
        }
        Err(err) => status.message = Some(err.to_string()),
    }
    status
}

/// Verifies and stores the key in the OS keyring. Rejected keys are not stored;
/// if Jiten is unreachable the key is stored unverified.
#[tauri::command]
pub async fn set_jiten_key(state: State<'_, AppState>, key: String) -> AppResult<JitenKeyStatus> {
    let key = key.trim().to_owned();
    if key.is_empty() || key.chars().any(char::is_whitespace) {
        return Err(AppError::Validation("La API key no puede estar vacía ni contener espacios".into()));
    }
    let status = verify(&state, &key).await;
    if status.valid == Some(false) {
        return Err(JitenError::Unauthorized.into());
    }
    state.secrets.set_jiten_api_key(key).await?;
    Ok(status)
}

#[tauri::command]
pub async fn test_jiten_key(state: State<'_, AppState>) -> AppResult<JitenKeyStatus> {
    match state.secrets.jiten_api_key().await? {
        Some(key) => Ok(verify(&state, &key).await),
        None => Ok(JitenKeyStatus::from_key(None)),
    }
}

#[tauri::command]
pub async fn delete_jiten_key(state: State<'_, AppState>) -> AppResult<JitenKeyStatus> {
    state.secrets.delete_jiten_api_key().await?;
    Ok(JitenKeyStatus::from_key(None))
}
