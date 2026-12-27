//! Local/cloud-drive folder sync provider (`kotozumi-sync.json` via atomic temp + rename).
//!
//! Designed for Syncthing, Google Drive, OneDrive, Nextcloud, or any user-synced folder.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use super::snapshot::PortableProfileSnapshot;
use super::{RemoteSnapshot, SyncError, SyncProvider};

pub const FOLDER_SYNC_FILENAME: &str = "kotozumi-sync.json";

#[derive(Debug, Clone)]
pub struct FolderSyncProvider {
    folder: PathBuf,
}

impl FolderSyncProvider {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn sync_file_path(&self) -> PathBuf {
        self.folder.join(FOLDER_SYNC_FILENAME)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// Computes a fast deterministic 64-bit FNV-1a version tag for optimistic concurrency checks.
fn content_version_tag(raw: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in raw {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a:{hash:016x}:{}", raw.len())
}

#[async_trait]
impl SyncProvider for FolderSyncProvider {
    fn kind(&self) -> &'static str {
        "folder"
    }

    async fn pull(&self) -> Result<Option<RemoteSnapshot>, SyncError> {
        let path = self.sync_file_path();
        let bytes = match tokio::fs::read(&path).await {
            Ok(b) => b,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(SyncError::Io(err)),
        };

        let raw = String::from_utf8(bytes.clone())
            .map_err(|err| SyncError::InvalidData(format!("Sync file is not valid UTF-8: {err}")))?;
        let snapshot = PortableProfileSnapshot::from_json_str(&raw)
            .map_err(|err| SyncError::InvalidData(err.to_string()))?;

        Ok(Some(RemoteSnapshot {
            snapshot,
            version: Some(content_version_tag(&bytes)),
        }))
    }

    async fn push(
        &self,
        snapshot: &PortableProfileSnapshot,
        expected_version: Option<&str>,
    ) -> Result<Option<String>, SyncError> {
        if !tokio::fs::try_exists(&self.folder).await.unwrap_or(false) {
            tokio::fs::create_dir_all(&self.folder).await?;
        }

        let target = self.sync_file_path();
        // Optimistic concurrency guard: if the file changed on disk between pull and push
        // (e.g. Syncthing wrote a newer revision), signal Conflict so the coordinator merges again.
        if let Ok(current_bytes) = tokio::fs::read(&target).await {
            let current_tag = content_version_tag(&current_bytes);
            if expected_version != Some(current_tag.as_str()) {
                return Err(SyncError::Conflict);
            }
        } else if expected_version.is_some() {
            // File disappeared while we expected a previous version; still safe to write freshly.
        }

        let json = snapshot
            .to_json_pretty()
            .map_err(|err| SyncError::InvalidData(err.to_string()))?;
        let bytes = json.as_bytes();
        let new_tag = content_version_tag(bytes);

        let tmp_name = format!(".{FOLDER_SYNC_FILENAME}.{}.tmp", Uuid::new_v4());
        let tmp_path = self.folder.join(tmp_name);

        let write_result: Result<(), std::io::Error> = async {
            let mut file = tokio::fs::File::create(&tmp_path).await?;
            file.write_all(bytes).await?;
            file.sync_all().await?;
            Ok(())
        }
        .await;

        if let Err(err) = write_result {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(SyncError::Io(err));
        }

        if let Err(err) = tokio::fs::rename(&tmp_path, &target).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(SyncError::Io(err));
        }

        Ok(Some(new_tag))
    }
}
