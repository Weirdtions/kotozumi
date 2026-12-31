//! Kagami (`kagami-sync`) synchronizes portable profiles between devices.
//! Multi-device synchronization engine and portable `.kotozumi.json` backup manager.

pub mod folder;
pub mod github;
pub mod merge;
pub mod snapshot;

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::db::backup::{create_backup, MAX_MIGRATION_BACKUPS};
use crate::db::repository::SnapshotApplyStats;
use crate::db::Repository;
use crate::error::{AppError, AppResult};

pub use folder::FolderSyncProvider;
pub use github::{
    compile_time_client_id, DeviceFlowPoll, DeviceFlowStart, GitHubAuthClient,
    GitHubGistSyncProvider,
};
pub use merge::{merge_snapshots, MergeStats};
pub use snapshot::{PortableProfileSnapshot, SNAPSHOT_SCHEMA_VERSION};

const MAX_CONFLICT_RETRIES: usize = 3;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("Remote snapshot changed concurrently; retrying merge")]
    Conflict,
    #[error("Sync credentials are missing, invalid, or revoked")]
    Unauthorized,
    #[error("Network error during sync: {0}")]
    Network(String),
    #[error("Remote sync service error: {0}")]
    Remote(String),
    #[error("Invalid sync data: {0}")]
    InvalidData(String),
    #[error("Sync I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<SyncError> for AppError {
    fn from(err: SyncError) -> Self {
        match err {
            SyncError::Io(e) => AppError::Io(e),
            SyncError::Conflict => AppError::Conflict(err.to_string()),
            _ => AppError::Validation(err.to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RemoteSnapshot {
    pub snapshot: PortableProfileSnapshot,
    /// Opaque optimistic concurrency tag (`ETag`, file hash, etc.).
    pub version: Option<String>,
}

/// Pluggable synchronization backend (e.g. GitHub Private Gist or Local Sync Folder).
#[async_trait]
pub trait SyncProvider: Send + Sync {
    fn kind(&self) -> &'static str;
    async fn pull(&self) -> Result<Option<RemoteSnapshot>, SyncError>;
    async fn push(
        &self,
        snapshot: &PortableProfileSnapshot,
        expected_version: Option<&str>,
    ) -> Result<Option<String>, SyncError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportMode {
    Merge,
    Replace,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutcome {
    pub provider: String,
    pub synced_at: DateTime<Utc>,
    pub revision: u64,
    pub pushed: bool,
    pub stats: MergeStats,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub mode: ImportMode,
    pub backup_path: PathBuf,
    pub applied: SnapshotApplyStats,
    pub merge_stats: Option<MergeStats>,
}

/// Executes a full pull → deterministic merge → local apply → optimistic push cycle.
/// Automatically retries up to 3 times if the remote state advances mid-sync.
pub async fn sync_with_provider(
    repo: &Repository,
    provider: &dyn SyncProvider,
    device_id: &str,
) -> AppResult<SyncOutcome> {
    for attempt in 0..MAX_CONFLICT_RETRIES {
        let local = repo.export_portable_snapshot(device_id).await?;
        let remote = provider.pull().await?;
        let now = Utc::now();

        let (merged_snapshot, stats, should_push, expected_version) = match remote {
            Some(rem) => {
                let output = merge_snapshots(&local, &rem.snapshot, now);
                (
                    output.snapshot,
                    output.stats,
                    output.differs_from_remote,
                    rem.version,
                )
            }
            None => {
                let mut initial = local;
                initial.revision = initial.revision.max(1);
                initial.exported_at = now;
                let stats = MergeStats {
                    vns_total: initial.vns.len(),
                    sessions_total: initial.sessions.len(),
                    known_words_total: initial.known_words.len(),
                    ..Default::default()
                };
                (initial, stats, true, None)
            }
        };

        if should_push {
            match provider
                .push(&merged_snapshot, expected_version.as_deref())
                .await
            {
                Ok(_) => {
                    repo.apply_portable_snapshot(&merged_snapshot, false)
                        .await?;
                    return Ok(SyncOutcome {
                        provider: provider.kind().to_owned(),
                        synced_at: now,
                        revision: merged_snapshot.revision,
                        pushed: true,
                        stats,
                    });
                }
                Err(SyncError::Conflict) if attempt + 1 < MAX_CONFLICT_RETRIES => {
                    tracing::info!(
                        provider = provider.kind(),
                        attempt = attempt + 1,
                        "remote sync state changed concurrently; retrying pull + merge"
                    );
                    continue;
                }
                Err(err) => return Err(err.into()),
            }
        } else {
            repo.apply_portable_snapshot(&merged_snapshot, false)
                .await?;
            return Ok(SyncOutcome {
                provider: provider.kind().to_owned(),
                synced_at: now,
                revision: merged_snapshot.revision,
                pushed: false,
                stats,
            });
        }
    }

    Err(AppError::Conflict(
        "Could not complete sync after repeated concurrent remote changes.".into(),
    ))
}

/// Exports the current portable profile to a `.kotozumi.json` file atomically.
pub async fn export_portable_backup(
    repo: &Repository,
    device_id: &str,
    target_path: &Path,
) -> AppResult<PortableProfileSnapshot> {
    let snapshot = repo.export_portable_snapshot(device_id).await?;
    let json = snapshot.to_json_pretty()?;

    if let Some(parent) = target_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await?;
        }
    }

    let tmp_path = target_path.with_extension(format!("tmp.{}", Uuid::new_v4()));
    let write_res: Result<(), std::io::Error> = async {
        let mut f = tokio::fs::File::create(&tmp_path).await?;
        f.write_all(json.as_bytes()).await?;
        f.sync_all().await?;
        Ok(())
    }
    .await;
    if let Err(err) = write_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }
    if let Err(err) = tokio::fs::rename(&tmp_path, target_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }
    Ok(snapshot)
}

/// Validates and imports a `.kotozumi.json` backup in either `Merge` or `Replace` mode.
/// Always creates a safety SQLite backup in `backups_dir` BEFORE mutating the database.
pub async fn import_portable_backup(
    repo: &Repository,
    device_id: &str,
    backups_dir: &Path,
    source_path: &Path,
    mode: ImportMode,
) -> AppResult<ImportOutcome> {
    let raw = tokio::fs::read_to_string(source_path).await?;
    // Validate strictly BEFORE creating backups or touching the DB.
    let incoming = PortableProfileSnapshot::from_json_str(&raw)?;

    let backup_path = create_backup(
        repo.pool(),
        backups_dir,
        "kotozumi-pre-import-",
        MAX_MIGRATION_BACKUPS,
    )
    .await?;

    match mode {
        ImportMode::Merge => {
            let local = repo.export_portable_snapshot(device_id).await?;
            let merged = merge_snapshots(&local, &incoming, Utc::now());
            let applied = repo.apply_portable_snapshot(&merged.snapshot, false).await?;
            Ok(ImportOutcome {
                mode,
                backup_path,
                applied,
                merge_stats: Some(merged.stats),
            })
        }
        ImportMode::Replace => {
            let applied = repo.apply_portable_snapshot(&incoming, true).await?;
            Ok(ImportOutcome {
                mode,
                backup_path,
                applied,
                merge_stats: None,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;
    use crate::db::models::{AppSettings, VnFilter, VnInput};
    use crate::dictionary::vocabulary::{merge as merge_vocab, Level, Word};
    use chrono::Duration;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn test_repo() -> Repository {
        Repository::new(connect_in_memory().await.unwrap())
    }

    #[tokio::test]
    async fn local_only_fields_are_never_serialized_and_are_preserved_on_merge() {
        let repo_a = test_repo().await;
        let device_a = repo_a.ensure_sync_identities().await.unwrap();

        let vn = repo_a
            .create_vn(&VnInput {
                title: "White Album 2".into(),
                steam_app_id: Some(123456),
                auto_hook: Some(false),
                exe_path: "/mnt/games/WA2/WA2.exe".into(),
                launch_args: Some("--secret-local-arg".into()),
                wine_prefix: Some("/home/user/.wine-wa2-prefix".into()),
                wine_binary: Some("/opt/proton-ge/proton".into()),
                vndb_id: Some("v2920".into()),
                jiten_deck_id: Some(777),
                ..Default::default()
            })
            .await
            .unwrap();
        repo_a
            .set_cover_path(vn.id, Some("/home/user/.local/share/kotozumi/covers/1.jpg"))
            .await
            .unwrap();
        repo_a
            .save_settings(&AppSettings {
                default_wine_binary: Some("/usr/bin/umu-run-local".into()),
                default_wine_prefix: Some("/home/user/.local-default-prefix".into()),
                global_launch_args: Some("--local-global-arg".into()),
                ui_language: "en".into(),
                ..Default::default()
            })
            .await
            .unwrap();

        let snap = repo_a.export_portable_snapshot(&device_a).await.unwrap();
        let raw_json = snap.to_json_pretty().unwrap();

        // Guarantee ZERO device-local paths, Wine prefixes, local covers, or API keys leak into snapshot JSON.
        for forbidden in [
            "WA2.exe",
            "secret-local-arg",
            ".wine-wa2-prefix",
            "/opt/proton-ge",
            "covers/1.jpg",
            "umu-run-local",
            "local-default-prefix",
            "local-global-arg",
            "steamAppId", "architecture", "autoHook", "launchMode",
            "exePath",
            "winePrefix",
            "wineBinary",
            "launchArgs",
            "coverLocalPath",
            "jitenApiKey",
            "githubToken",
        ] {
            assert!(
                !raw_json.contains(forbidden),
                "Portable snapshot JSON leaked local-only field/value: {forbidden}"
            );
        }

        // Now simulate a remote device updating the VN's title/notes and adding a new session,
        // and verify merging back into repo_a preserves every local device binding!
        let mut remote = snap.clone();
        remote.device_id = "device-windows".into();
        remote.revision += 1;
        remote.vns[0].title = "White Album 2 — Closing Chapter".into();
        remote.vns[0].notes = Some("Synced from Windows".into());
        remote.vns[0].updated_at = Utc::now() + Duration::seconds(10);
        remote.sessions.push(snapshot::PortableSession {
            session_id: Uuid::new_v4().to_string(),
            vn_key: remote.vns[0].key.clone(),
            vn_uuid: remote.vns[0].vn_uuid.clone(),
            device_id: "device-windows".into(),
            started_at: Utc::now() - Duration::hours(1),
            ended_at: Some(Utc::now() - Duration::minutes(30)),
            chars_read: 6_500,
            active_seconds: 1_800,
            lines_read: 140,
        });
        remote.preferences.ui_language = "ja".into();
        remote.preferences.updated_at = Utc::now() + Duration::seconds(10);

        let merged = merge_snapshots(&snap, &remote, Utc::now());
        repo_a
            .apply_portable_snapshot(&merged.snapshot, false)
            .await
            .unwrap();

        let after_vn = repo_a.require_vn(vn.id).await.unwrap();
        assert_eq!(after_vn.steam_app_id, Some(123456));
        assert_eq!(after_vn.launch_mode, "steam");
        assert!(!after_vn.auto_hook);
        assert_eq!(after_vn.title, "White Album 2 — Closing Chapter");
        assert_eq!(after_vn.notes.as_deref(), Some("Synced from Windows"));
        assert_eq!(after_vn.exe_path, "/mnt/games/WA2/WA2.exe");
        assert_eq!(after_vn.launch_args.as_deref(), Some("--secret-local-arg"));
        assert_eq!(
            after_vn.wine_prefix.as_deref(),
            Some("/home/user/.wine-wa2-prefix")
        );
        assert_eq!(
            after_vn.wine_binary.as_deref(),
            Some("/opt/proton-ge/proton")
        );
        assert_eq!(
            after_vn.cover_local_path.as_deref(),
            Some("/home/user/.local/share/kotozumi/covers/1.jpg")
        );
        assert_eq!(repo_a.sessions_for_vn(vn.id).await.unwrap().len(), 1);

        repo_a.apply_portable_snapshot(&merged.snapshot, true).await.unwrap();
        let restored = repo_a.list_vns(&VnFilter::default()).await.unwrap();
        assert_eq!(restored[0].steam_app_id, Some(123456));
        assert!(!restored[0].auto_hook);

        let after_settings = repo_a.get_settings().await.unwrap();
        assert_eq!(after_settings.ui_language, "ja");
        assert_eq!(
            after_settings.default_wine_binary.as_deref(),
            Some("/usr/bin/umu-run-local")
        );
        assert_eq!(
            after_settings.default_wine_prefix.as_deref(),
            Some("/home/user/.local-default-prefix")
        );
        assert_eq!(
            after_settings.global_launch_args.as_deref(),
            Some("--local-global-arg")
        );
    }

    #[tokio::test]
    async fn folder_sync_and_portable_backup_import_handle_merge_replace_and_corrupt_files() {
        let root = std::env::temp_dir().join(format!("kotozumi-sync-test-{}", Uuid::new_v4()));
        let sync_dir = root.join("folder-sync");
        let backups_dir = root.join("backups");
        let backup_file = root.join("profile.kotozumi.json");
        let corrupt_file = root.join("corrupt.kotozumi.json");
        tokio::fs::create_dir_all(&root).await.unwrap();

        let repo_linux = test_repo().await;
        let dev_linux = repo_linux.ensure_sync_identities().await.unwrap();
        let vn_l = repo_linux
            .create_vn(&VnInput {
                title: "Muramasa".into(),
                exe_path: "/linux/muramasa.exe".into(),
                vndb_id: Some("v2016".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        let s1 = repo_linux
            .start_session(vn_l.id, Utc::now() - Duration::hours(2))
            .await
            .unwrap();
        repo_linux
            .insert_text_line(s1.id, vn_l.id, "一文字", 3, Utc::now() - Duration::hours(2), 600)
            .await
            .unwrap();
        merge_vocab(
            repo_linux.pool(),
            vec![Word("刀".into(), "かたな".into(), Level::Mature)],
            "manual",
        )
        .await
        .unwrap();

        let provider = FolderSyncProvider::new(sync_dir.clone());
        let first_sync = sync_with_provider(&repo_linux, &provider, &dev_linux)
            .await
            .unwrap();
        assert!(first_sync.pushed);
        assert!(provider.sync_file_path().is_file());

        // Second device (on-disk WAL DB) syncs from the same folder: gets Muramasa with empty exe_path (unlinked) + session + word.
        let win_db_path = root.join("win.db");
        let repo_win = Repository::new(
            crate::db::connect_with_backups(&win_db_path, &backups_dir)
                .await
                .unwrap(),
        );
        let dev_win = repo_win.ensure_sync_identities().await.unwrap();
        let win_sync = sync_with_provider(&repo_win, &provider, &dev_win)
            .await
            .unwrap();
        assert_eq!(win_sync.stats.vns_added_from_remote, 1);
        assert_eq!(win_sync.stats.sessions_added_from_remote, 1);

        let win_vns = repo_win.list_vns(&VnFilter::default()).await.unwrap();
        assert_eq!(win_vns.len(), 1);
        assert_eq!(win_vns[0].exe_path, "", "synced VN starts unlinked on new device");
        assert_eq!(win_vns[0].total_active_seconds, 600);

        // Link executable on Windows device.
        let linked = repo_win
            .link_vn_executable(win_vns[0].id, r"C:\Games\Muramasa\game.exe")
            .await
            .unwrap();
        assert_eq!(linked.exe_path, r"C:\Games\Muramasa\game.exe");

        // Export portable backup `.kotozumi.json`.
        export_portable_backup(&repo_linux, &dev_linux, &backup_file)
            .await
            .unwrap();
        assert!(backup_file.is_file());

        // Corrupt JSON import must fail cleanly without creating a backup or mutating DB.
        tokio::fs::write(&corrupt_file, "{ invalid json !!!")
            .await
            .unwrap();
        let err = import_portable_backup(
            &repo_win,
            &dev_win,
            &backups_dir,
            &corrupt_file,
            ImportMode::Replace,
        )
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        assert_eq!(
            repo_win.list_vns(&VnFilter::default()).await.unwrap().len(),
            1
        );

        // Valid import in Replace mode creates a pre-import safety backup and preserves local exe link!
        let outcome = import_portable_backup(
            &repo_win,
            &dev_win,
            &backups_dir,
            &backup_file,
            ImportMode::Replace,
        )
        .await
        .unwrap();
        assert!(outcome.backup_path.is_file());
        let after_replace = repo_win.list_vns(&VnFilter::default()).await.unwrap();
        assert_eq!(after_replace.len(), 1);
        assert_eq!(after_replace[0].exe_path, r"C:\Games\Muramasa\game.exe");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn github_gist_provider_creates_pulls_and_detects_conflicts() {
        let server = MockServer::start().await;
        let repo = test_repo().await;
        let dev = repo.ensure_sync_identities().await.unwrap();
        repo.create_vn(&VnInput {
            title: "Subahibi".into(),
            exe_path: "/subahibi.exe".into(),
            vndb_id: Some("v3144".into()),
            ..Default::default()
        })
        .await
        .unwrap();

        // 1. Discover returns empty list -> POST /gists creates private gist.
        Mock::given(method("GET"))
            .and(path("/gists"))
            .and(header("authorization", "Bearer gho_test_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/gists"))
            .respond_with(
                ResponseTemplate::new(201)
                    .insert_header("etag", "\"etag-v1\"")
                    .set_body_json(serde_json::json!({
                        "id": "gist-123",
                        "public": false,
                        "updated_at": "2026-12-26T12:00:00Z",
                        "files": {}
                    })),
            )
            .expect(1)
            .mount(&server)
            .await;

        let provider = GitHubGistSyncProvider::with_api_base(
            &server.uri(),
            "gho_test_token".into(),
            None,
        )
        .unwrap();
        let outcome = sync_with_provider(&repo, &provider, &dev).await.unwrap();
        assert!(outcome.pushed);
        assert_eq!(provider.current_gist_id().as_deref(), Some("gist-123"));
    }

    #[tokio::test]
    async fn github_gist_provider_retries_merge_on_optimistic_concurrency_conflict() {
        let server = MockServer::start().await;
        let repo = test_repo().await;
        let dev = repo.ensure_sync_identities().await.unwrap();
        repo.create_vn(&VnInput {
            title: "Local VN".into(),
            exe_path: "/local.exe".into(),
            vndb_id: Some("v100".into()),
            ..Default::default()
        })
        .await
        .unwrap();

        let remote_v1 = repo.export_portable_snapshot("device-b").await.unwrap();
        let mut remote_v2 = remote_v1.clone();
        remote_v2.revision = 2;
        remote_v2.vns.push(snapshot::PortableVn {
            key: "vndb:v200".into(),
            vn_uuid: Uuid::new_v4().to_string(),
            title: "Concurrent Remote VN".into(),
            original_title: None,
            reading_status: "reading".into(),
            jiten_deck_id: None,
            vndb_id: Some("v200".into()),
            total_chars_jiten: None,
            difficulty_score: None,
            coverage_pct: None,
            unique_coverage_pct: None,
            cover_remote_url: None,
            notes: None,
            last_jiten_sync_at: None,
            last_played_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            deleted_at: None,
        });

        // 1st pull returns etag-v1.
        Mock::given(method("GET"))
            .and(path("/gists/gist-existing"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", "\"etag-v1\"")
                    .set_body_json(serde_json::json!({
                        "id": "gist-existing",
                        "public": false,
                        "updated_at": "2026-12-26T12:00:00Z",
                        "files": {
                            "kotozumi-sync.json": {
                                "content": remote_v1.to_json_pretty().unwrap(),
                                "truncated": false
                            }
                        }
                    })),
            )
            .up_to_n_times(1)
            .mount(&server)
            .await;

        // Pre-push optimistic check sees etag-v2 -> triggers SyncError::Conflict!
        // Then 2nd pull fetches etag-v2 with Concurrent Remote VN, and pre-push sees 304 Not Modified!
        Mock::given(method("GET"))
            .and(path("/gists/gist-existing"))
            .and(header("if-none-match", "\"etag-v2\""))
            .respond_with(ResponseTemplate::new(304))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/gists/gist-existing"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", "\"etag-v2\"")
                    .set_body_json(serde_json::json!({
                        "id": "gist-existing",
                        "public": false,
                        "updated_at": "2026-12-26T12:05:00Z",
                        "files": {
                            "kotozumi-sync.json": {
                                "content": remote_v2.to_json_pretty().unwrap(),
                                "truncated": false
                            }
                        }
                    })),
            )
            .mount(&server)
            .await;

        Mock::given(method("PATCH"))
            .and(path("/gists/gist-existing"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("etag", "\"etag-v3\"")
                    .set_body_json(serde_json::json!({
                        "id": "gist-existing",
                        "public": false,
                        "updated_at": "2026-12-26T12:06:00Z",
                        "files": {}
                    })),
            )
            .expect(1)
            .mount(&server)
            .await;

        // Add another local VN so attempt 1 differs from remote_v1 and attempts a push.
        repo.create_vn(&VnInput {
            title: "Local Extra VN".into(),
            exe_path: "/local2.exe".into(),
            vndb_id: Some("v300".into()),
            ..Default::default()
        })
        .await
        .unwrap();

        let provider = GitHubGistSyncProvider::with_api_base(
            &server.uri(),
            "gho_test_token".into(),
            Some("gist-existing".into()),
        )
        .unwrap();

        let outcome = sync_with_provider(&repo, &provider, &dev).await.unwrap();
        assert!(outcome.pushed);
        assert_eq!(outcome.stats.vns_total, 3);
        let titles: Vec<String> = repo
            .list_vns(&VnFilter::default())
            .await
            .unwrap()
            .into_iter()
            .map(|v| v.title)
            .collect();
        assert!(titles.contains(&"Concurrent Remote VN".to_owned()));
        assert!(titles.contains(&"Local Extra VN".to_owned()));
    }
}
