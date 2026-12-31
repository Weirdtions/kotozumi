//! Shared application state managed by Tauri.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::db::{self, Repository};
use crate::error::AppResult;
use crate::integrations::jiten::{JitenClient, DEFAULT_BASE_URL};
use crate::integrations::secrets::SecretStore;
use crate::platform::{self, PlatformRuntime};
use crate::telemetry::TelemetryCoordinator;
use crate::texthook::TexthookManager;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub covers_dir: PathBuf,
    pub backups_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            db_path: data_dir.join("kotozumi.db"),
            covers_dir: data_dir.join("covers"),
            backups_dir: data_dir.join("backups"),
            data_dir,
        }
    }
}

/// A game process currently tracked by the launcher.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningGame {
    pub vn_id: i64,
    pub session_id: i64,
    pub pid: Option<u32>,
    pub started_at: DateTime<Utc>,
}

/// In-memory registry of running games (one process per VN).
#[derive(Debug, Default)]
pub struct SessionTracker {
    running: Mutex<HashMap<i64, RunningGame>>,
}

impl SessionTracker {
    fn with<R>(&self, f: impl FnOnce(&mut HashMap<i64, RunningGame>) -> R) -> R {
        f(&mut self.running.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn is_running(&self, vn_id: i64) -> bool {
        self.with(|m| m.contains_key(&vn_id))
    }

    pub fn get(&self, vn_id: i64) -> Option<RunningGame> {
        self.with(|m| m.get(&vn_id).cloned())
    }

    pub fn first(&self) -> Option<RunningGame> {
        self.with(|m| m.values().next().cloned())
    }

    pub fn insert(&self, game: RunningGame) {
        self.with(|m| m.insert(game.vn_id, game));
    }

    pub fn remove(&self, vn_id: i64) -> Option<RunningGame> {
        self.with(|m| m.remove(&vn_id))
    }

    pub fn snapshot(&self) -> Vec<RunningGame> {
        self.with(|m| m.values().cloned().collect())
    }
}

pub struct AppState {
    pub ocr: crate::commands::ocr::Controller,
    pub recorder: crate::audio::Recorder,
    pub mining: Mutex<crate::mining::Settings>,
    pub mine_lock: tokio::sync::Mutex<()>,
    pub repo: Repository,
    pub jiten: JitenClient,
    pub secrets: SecretStore,
    pub platform: Arc<dyn PlatformRuntime>,
    pub sessions: SessionTracker,
    pub texthook: TexthookManager,
    pub telemetry: TelemetryCoordinator,
    pub paths: AppPaths,
    /// Stable per-device UUID persisted in SQLite for cross-device session attribution.
    pub device_id: String,
    /// Serialises launches so double-clicks can't start a VN twice.
    pub launch_lock: tokio::sync::Mutex<()>,
    /// Serialises dictionary and frequency imports.
    pub import_lock: tokio::sync::Mutex<()>,
    /// Prevents overlapping library-wide Jiten refreshes.
    pub refresh_lock: tokio::sync::Mutex<()>,
    /// Prevents overlapping sync or portable backup import operations.
    pub sync_lock: tokio::sync::Mutex<()>,
}

impl AppState {
    pub async fn initialize(data_dir: PathBuf) -> AppResult<Self> {
        let paths = AppPaths::new(data_dir);
        tokio::fs::create_dir_all(&paths.covers_dir).await?;
        tokio::fs::create_dir_all(&paths.backups_dir).await?;
        let pool = db::connect_with_backups(&paths.db_path, &paths.backups_dir).await?;
        crate::dictionary::bundled::seed(&pool).await?;
        let repo = Repository::new(pool);

        let closed = repo.close_dangling_sessions().await?;
        if closed > 0 {
            tracing::warn!(
                closed,
                "closed reading sessions left open by a previous run"
            );
        }

        let device_id = repo.ensure_sync_identities().await?;
        let settings = repo.get_settings().await?;
        let texthook = TexthookManager::new(settings.texthook_ws_url, settings.texthook_dedup_ms);
        let telemetry = TelemetryCoordinator::new(settings.afk_timeout_secs);

        Ok(Self {
            ocr: Default::default(),
            recorder: Default::default(),
            mining: Mutex::new(repo.mining_settings().await?),
            mine_lock: Default::default(),
            repo,
            jiten: JitenClient::new(DEFAULT_BASE_URL)?,
            secrets: SecretStore::new(),
            platform: platform::current(),
            sessions: SessionTracker::default(),
            texthook,
            telemetry,
            paths,
            device_id,
            launch_lock: tokio::sync::Mutex::new(()),
            import_lock: tokio::sync::Mutex::new(()),
            refresh_lock: tokio::sync::Mutex::new(()),
            sync_lock: tokio::sync::Mutex::new(()),
        })
    }

    /// Jiten API key from the keyring. Keyring failures degrade to anonymous access.
    pub async fn jiten_api_key(&self) -> Option<String> {
        match self.secrets.jiten_api_key().await {
            Ok(key) => key,
            Err(err) => {
                tracing::warn!(%err, "keyring unavailable; using anonymous Jiten access");
                None
            }
        }
    }
}
