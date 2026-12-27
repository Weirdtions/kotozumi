//! Multi-device synchronization, GitHub Device Flow auth and portable backup commands.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::reader::READER_WINDOW_LABEL;
use crate::db::models::AppSettings;
use crate::error::{AppError, AppResult};
use crate::events::{SETTINGS_UPDATED, SYNC_STATUS_UPDATED, TELEMETRY_UPDATED};
use crate::state::AppState;
use crate::sync::{
    self, compile_time_client_id, DeviceFlowPoll, DeviceFlowStart, FolderSyncProvider,
    GitHubAuthClient, GitHubGistSyncProvider, ImportMode, ImportOutcome, SyncOutcome,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub mode: String,
    pub device_id: String,
    pub last_sync_at: Option<String>,
    pub auto_enabled: bool,
    pub folder_path: Option<String>,
    pub github_user: Option<String>,
    pub github_connected: bool,
    pub github_client_id_configured: bool,
    pub has_compile_time_client_id: bool,
    pub custom_github_client_id: Option<String>,
    pub backups_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubAuthPollResult {
    /// One of: `pending`, `slowDown`, `authorized`, `expired`, `denied`.
    pub status: &'static str,
    pub username: Option<String>,
    pub interval: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableExportSummary {
    pub path: String,
    pub vn_count: usize,
    pub session_count: usize,
    pub known_word_count: usize,
    pub schema_version: u32,
}

fn effective_github_client_id(
    override_id: Option<&str>,
    settings: &AppSettings,
) -> Option<String> {
    override_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            settings
                .sync_github_client_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .or_else(|| compile_time_client_id().map(str::to_owned))
}

async fn build_sync_status(state: &AppState) -> AppResult<SyncStatus> {
    let settings = state.repo.get_settings().await?;
    let has_token = state
        .secrets
        .github_sync_token()
        .await
        .ok()
        .flatten()
        .is_some();
    let has_compile = compile_time_client_id().is_some();
    let has_client_id = effective_github_client_id(None, &settings).is_some();

    Ok(SyncStatus {
        mode: settings.sync_mode,
        device_id: state.device_id.clone(),
        last_sync_at: settings.sync_last_at,
        auto_enabled: settings.sync_auto_enabled,
        folder_path: settings.sync_folder_path,
        github_user: settings.sync_github_user,
        github_connected: has_token,
        github_client_id_configured: has_client_id,
        has_compile_time_client_id: has_compile,
        custom_github_client_id: settings.sync_github_client_id,
        backups_dir: state.paths.backups_dir.clone(),
    })
}

async fn apply_live_settings_after_sync(app: &AppHandle, state: &AppState) -> AppResult<AppSettings> {
    let settings = state.repo.get_settings().await?;
    let _ = state
        .texthook
        .update_config(&settings.texthook_ws_url, settings.texthook_dedup_ms);
    let snap = state.telemetry.set_afk_timeout_secs(settings.afk_timeout_secs);
    let _ = app.emit(TELEMETRY_UPDATED, snap);
    if let Some(window) = app.get_webview_window(READER_WINDOW_LABEL) {
        let _ = window.set_always_on_top(settings.reader_always_on_top);
    }
    let _ = app.emit(SETTINGS_UPDATED, &settings);
    Ok(settings)
}

async fn run_active_sync(app: &AppHandle, state: &AppState) -> AppResult<SyncOutcome> {
    let _guard = state
        .sync_lock
        .try_lock()
        .map_err(|_| AppError::Conflict("A sync operation is already running.".into()))?;

    let settings = state.repo.get_settings().await?;
    let outcome = match settings.sync_mode.as_str() {
        "folder" => {
            let folder = settings
                .sync_folder_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::Validation("Select a local sync folder first.".into())
                })?;
            let provider = FolderSyncProvider::new(PathBuf::from(folder));
            sync::sync_with_provider(&state.repo, &provider, &state.device_id).await?
        }
        "github" => {
            let token = state
                .secrets
                .github_sync_token()
                .await?
                .ok_or_else(|| {
                    AppError::Validation("Sign in to GitHub before running cloud sync.".into())
                })?;
            let provider = GitHubGistSyncProvider::new(token, settings.sync_github_gist_id.clone())?;
            let outcome =
                sync::sync_with_provider(&state.repo, &provider, &state.device_id).await?;
            if let Some(gist_id) = provider.current_gist_id() {
                state
                    .repo
                    .set_setting(AppSettings::KEY_SYNC_GITHUB_GIST_ID, Some(&gist_id))
                    .await?;
            }
            outcome
        }
        _ => {
            return Err(AppError::Validation(
                "Sync is currently set to Local only. Configure GitHub or a Sync Folder first."
                    .into(),
            ));
        }
    };

    state
        .repo
        .set_setting(
            AppSettings::KEY_SYNC_LAST_AT,
            Some(&outcome.synced_at.to_rfc3339()),
        )
        .await?;

    let _ = apply_live_settings_after_sync(app, state).await;
    if let Ok(status) = build_sync_status(state).await {
        let _ = app.emit(SYNC_STATUS_UPDATED, &status);
    }

    Ok(outcome)
}

/// Spawns a best-effort background sync if `sync_auto_enabled` is turned on and a remote/folder
/// provider is configured. Errors are logged and never interrupt reading or shutdown.
pub(crate) fn trigger_auto_sync_background(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Ok(settings) = state.repo.get_settings().await else {
            return;
        };
        if !settings.sync_auto_enabled || settings.sync_mode == "local" {
            return;
        }
        match run_active_sync(&app, &state).await {
            Ok(outcome) => {
                tracing::info!(
                    provider = outcome.provider,
                    revision = outcome.revision,
                    pushed = outcome.pushed,
                    "background auto-sync completed"
                );
            }
            Err(AppError::Conflict(_)) => {
                tracing::debug!("skipping auto-sync because another sync is in progress");
            }
            Err(err) => {
                tracing::warn!(%err, "background auto-sync failed");
            }
        }
    });
}

#[tauri::command]
pub async fn get_sync_status(state: State<'_, AppState>) -> AppResult<SyncStatus> {
    build_sync_status(&state).await
}

#[tauri::command]
pub async fn sync_now(app: AppHandle, state: State<'_, AppState>) -> AppResult<SyncOutcome> {
    run_active_sync(&app, &state).await
}

#[tauri::command]
pub async fn configure_sync_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    path: Option<String>,
) -> AppResult<SyncStatus> {
    let mut settings = state.repo.get_settings().await?;
    let clean = path.map(|p| p.trim().to_owned()).filter(|p| !p.is_empty());
    settings.sync_folder_path = clean.clone();
    if clean.is_some() {
        settings.sync_mode = "folder".into();
    } else if settings.sync_mode == "folder" {
        settings.sync_mode = "local".into();
    }
    let saved = state.repo.save_settings(&settings).await?;
    let _ = app.emit(SETTINGS_UPDATED, &saved);
    let status = build_sync_status(&state).await?;
    let _ = app.emit(SYNC_STATUS_UPDATED, &status);
    Ok(status)
}

#[tauri::command]
pub async fn github_auth_start(
    state: State<'_, AppState>,
    client_id_override: Option<String>,
) -> AppResult<DeviceFlowStart> {
    let settings = state.repo.get_settings().await?;
    let client_id = effective_github_client_id(client_id_override.as_deref(), &settings)
        .ok_or_else(|| {
            AppError::Validation(
                "GitHub cloud sync is unavailable in this build because KOTOZUMI_GITHUB_CLIENT_ID is not configured. See docs/SYNC_SETUP.md or enter your own GitHub OAuth Client ID.".into(),
            )
        })?;

    if let Some(custom) = client_id_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        state
            .repo
            .set_setting(AppSettings::KEY_SYNC_GITHUB_CLIENT_ID, Some(custom))
            .await?;
    }

    GitHubAuthClient::new()?.start_device_flow(&client_id).await
}

#[tauri::command]
pub async fn github_auth_poll(
    app: AppHandle,
    state: State<'_, AppState>,
    device_code: String,
    client_id_override: Option<String>,
) -> AppResult<GitHubAuthPollResult> {
    let settings = state.repo.get_settings().await?;
    let client_id = effective_github_client_id(client_id_override.as_deref(), &settings)
        .ok_or_else(|| {
            AppError::Validation("GitHub OAuth Client ID is not configured.".into())
        })?;

    let client = GitHubAuthClient::new()?;
    match client.poll_device_flow(&client_id, &device_code).await? {
        DeviceFlowPoll::Pending => Ok(GitHubAuthPollResult {
            status: "pending",
            username: None,
            interval: None,
        }),
        DeviceFlowPoll::SlowDown { interval } => Ok(GitHubAuthPollResult {
            status: "slowDown",
            username: None,
            interval: Some(interval),
        }),
        DeviceFlowPoll::Expired => Ok(GitHubAuthPollResult {
            status: "expired",
            username: None,
            interval: None,
        }),
        DeviceFlowPoll::Denied => Ok(GitHubAuthPollResult {
            status: "denied",
            username: None,
            interval: None,
        }),
        DeviceFlowPoll::Authorized { access_token } => {
            let username = client.fetch_username(&access_token).await?;
            // Persist token exclusively in the OS keyring (never SQLite or disk).
            state.secrets.set_github_sync_token(access_token).await?;

            let mut updated = state.repo.get_settings().await?;
            updated.sync_github_user = Some(username.clone());
            updated.sync_mode = "github".into();
            let saved = state.repo.save_settings(&updated).await?;
            let _ = app.emit(SETTINGS_UPDATED, &saved);

            let status = build_sync_status(&state).await?;
            let _ = app.emit(SYNC_STATUS_UPDATED, &status);

            Ok(GitHubAuthPollResult {
                status: "authorized",
                username: Some(username),
                interval: None,
            })
        }
    }
}

#[tauri::command]
pub async fn github_auth_logout(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<SyncStatus> {
    state.secrets.delete_github_sync_token().await?;
    let mut settings = state.repo.get_settings().await?;
    settings.sync_github_user = None;
    settings.sync_github_gist_id = None;
    if settings.sync_mode == "github" {
        settings.sync_mode = if settings.sync_folder_path.is_some() {
            "folder".into()
        } else {
            "local".into()
        };
    }
    let saved = state.repo.save_settings(&settings).await?;
    let _ = app.emit(SETTINGS_UPDATED, &saved);

    let status = build_sync_status(&state).await?;
    let _ = app.emit(SYNC_STATUS_UPDATED, &status);
    Ok(status)
}

#[tauri::command]
pub async fn export_portable_backup(
    state: State<'_, AppState>,
    path: String,
) -> AppResult<PortableExportSummary> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Backup file path cannot be empty.".into()));
    }
    let snapshot =
        sync::export_portable_backup(&state.repo, &state.device_id, PathBuf::from(trimmed).as_path())
            .await?;
    Ok(PortableExportSummary {
        path: trimmed.to_owned(),
        vn_count: snapshot.vns.iter().filter(|v| v.deleted_at.is_none()).count(),
        session_count: snapshot.sessions.len(),
        known_word_count: snapshot
            .known_words
            .iter()
            .filter(|w| w.deleted_at.is_none())
            .count(),
        schema_version: snapshot.schema_version,
    })
}

#[tauri::command]
pub async fn import_portable_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    mode: ImportMode,
) -> AppResult<ImportOutcome> {
    let _guard = state
        .sync_lock
        .try_lock()
        .map_err(|_| AppError::Conflict("A sync or import operation is already running.".into()))?;

    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Backup file path cannot be empty.".into()));
    }
    let outcome = sync::import_portable_backup(
        &state.repo,
        &state.device_id,
        &state.paths.backups_dir,
        PathBuf::from(trimmed).as_path(),
        mode,
    )
    .await?;

    let _ = apply_live_settings_after_sync(&app, &state).await;
    if let Ok(status) = build_sync_status(&state).await {
        let _ = app.emit(SYNC_STATUS_UPDATED, &status);
    }
    Ok(outcome)
}
