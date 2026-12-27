//! Portable profile snapshot format for `.kotozumi.json` backups and multi-device sync.
//!
//! Strictly separates **portable data** (synced across machines) from **device-local data**
//! (`exe_path`, `launch_args`, `wine_prefix`, `wine_binary`, `cover_local_path`, capture window,
//! audio device, dictionary `.zip` paths, and OS-keyring credentials like Jiten/GitHub tokens),
//! which are NEVER serialized into [`PortableProfileSnapshot`].

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const SNAPSHOT_SCHEMA_VERSION: u32 = 1;

const VALID_WORD_STATES: &[&str] = &["new", "young", "mature", "mastered", "blacklisted"];
const VALID_WORD_SOURCES: &[&str] = &["anki", "jiten", "manual"];

/// Builds the canonical cross-device identifier for a visual novel.
///
/// Priority: `vndb:<id>` → `jiten:<deck_id>` → `uuid:<vn_uuid>`.
pub fn canonical_vn_key(
    vndb_id: Option<&str>,
    jiten_deck_id: Option<i64>,
    vn_uuid: &str,
) -> String {
    if let Some(vndb) = vndb_id.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("vndb:{}", vndb.to_ascii_lowercase());
    }
    if let Some(deck_id) = jiten_deck_id {
        return format!("jiten:{deck_id}");
    }
    format!("uuid:{}", vn_uuid.trim())
}

fn default_theme() -> String {
    "dark".to_owned()
}

fn default_reading_status() -> String {
    "reading".to_owned()
}

/// Complete portable profile snapshot serialized into `.kotozumi.json` and cloud/folder sync.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableProfileSnapshot {
    pub schema_version: u32,
    #[serde(default)]
    pub revision: u64,
    pub exported_at: DateTime<Utc>,
    pub device_id: String,
    #[serde(default)]
    pub vns: Vec<PortableVn>,
    #[serde(default)]
    pub sessions: Vec<PortableSession>,
    #[serde(default)]
    pub known_words: Vec<PortableKnownWord>,
    pub preferences: PortablePreferences,
}

/// Portable subset of a library visual novel (excludes executable path, Wine settings, local covers).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableVn {
    pub key: String,
    pub vn_uuid: String,
    pub title: String,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default = "default_reading_status")]
    pub reading_status: String,
    #[serde(default)]
    pub jiten_deck_id: Option<i64>,
    #[serde(default)]
    pub vndb_id: Option<String>,
    #[serde(default)]
    pub total_chars_jiten: Option<i64>,
    #[serde(default)]
    pub difficulty_score: Option<f64>,
    #[serde(default)]
    pub coverage_pct: Option<f64>,
    #[serde(default)]
    pub unique_coverage_pct: Option<f64>,
    #[serde(default)]
    pub cover_remote_url: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub last_jiten_sync_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_played_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub deleted_at: Option<DateTime<Utc>>,
}

impl PortableVn {
    /// Effective mutation timestamp used for Last-Write-Wins resolution including tombstones.
    pub fn effective_timestamp(&self) -> DateTime<Utc> {
        self.deleted_at
            .map(|d| d.max(self.updated_at))
            .unwrap_or(self.updated_at)
    }

    /// Recomputes the canonical key from current metadata.
    pub fn canonical_key(&self) -> String {
        canonical_vn_key(self.vndb_id.as_deref(), self.jiten_deck_id, &self.vn_uuid)
    }
}

/// Immutable reading session attributed to a device and visual novel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableSession {
    pub session_id: String,
    pub vn_key: String,
    #[serde(default)]
    pub vn_uuid: String,
    pub device_id: String,
    pub started_at: DateTime<Utc>,
    #[serde(default)]
    pub ended_at: Option<DateTime<Utc>>,
    pub chars_read: i64,
    pub active_seconds: i64,
    #[serde(default)]
    pub lines_read: i64,
}

/// Portable vocabulary knowledge state with tombstone support.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableKnownWord {
    pub lemma: String,
    #[serde(default)]
    pub reading: String,
    pub state: String,
    pub source: String,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub deleted_at: Option<DateTime<Utc>>,
}

impl PortableKnownWord {
    pub fn effective_timestamp(&self) -> DateTime<Utc> {
        self.deleted_at
            .map(|d| d.max(self.updated_at))
            .unwrap_or(self.updated_at)
    }
}

/// Portable user preferences (excludes Linux Wine paths, global launch args, capture/audio hardware).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortablePreferences {
    pub updated_at: DateTime<Utc>,
    pub ui_language: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    pub reader_font_size: u16,
    pub reader_line_height: f32,
    pub reader_font_family: String,
    pub afk_timeout_secs: u64,
    pub texthook_ws_url: String,
    pub texthook_dedup_ms: u64,
    pub auto_open_reader: bool,
    #[serde(default)]
    pub daily_char_goal: Option<i64>,
}

impl PortableProfileSnapshot {
    /// Parses a JSON string and validates schema version and structural integrity.
    pub fn from_json_str(raw: &str) -> AppResult<Self> {
        let snapshot: Self = serde_json::from_str(raw)
            .map_err(|err| AppError::Validation(format!("Invalid backup/sync JSON: {err}")))?;
        snapshot.validate()?;
        Ok(snapshot)
    }

    /// Serializes to deterministic pretty JSON.
    pub fn to_json_pretty(&self) -> AppResult<String> {
        serde_json::to_string_pretty(self)
            .map_err(|err| AppError::Validation(format!("Failed to serialize snapshot: {err}")))
    }

    /// Validates schema version and data invariants before applying or importing.
    pub fn validate(&self) -> AppResult<()> {
        if self.schema_version == 0 || self.schema_version > SNAPSHOT_SCHEMA_VERSION {
            return Err(AppError::Validation(format!(
                "Unsupported backup schema version {} (supported: 1..={SNAPSHOT_SCHEMA_VERSION})",
                self.schema_version
            )));
        }
        if self.device_id.trim().is_empty() {
            return Err(AppError::Validation(
                "Snapshot is missing a valid deviceId".into(),
            ));
        }

        for vn in &self.vns {
            if vn.key.trim().is_empty() || vn.vn_uuid.trim().is_empty() {
                return Err(AppError::Validation(
                    "Snapshot contains a VN with an empty key or vnUuid".into(),
                ));
            }
            if vn.title.trim().is_empty() && vn.deleted_at.is_none() {
                return Err(AppError::Validation(format!(
                    "Snapshot VN '{}' has an empty title",
                    vn.key
                )));
            }
        }

        for session in &self.sessions {
            if session.session_id.trim().is_empty() || session.vn_key.trim().is_empty() {
                return Err(AppError::Validation(
                    "Snapshot contains a reading session with missing sessionId or vnKey".into(),
                ));
            }
            if session.chars_read < 0 || session.active_seconds < 0 || session.lines_read < 0 {
                return Err(AppError::Validation(format!(
                    "Snapshot session '{}' contains negative counters",
                    session.session_id
                )));
            }
        }

        for word in &self.known_words {
            if word.lemma.trim().is_empty() {
                return Err(AppError::Validation(
                    "Snapshot contains a known word with an empty lemma".into(),
                ));
            }
            if !VALID_WORD_STATES.contains(&word.state.as_str()) {
                return Err(AppError::Validation(format!(
                    "Snapshot known word '{}' has invalid state '{}'",
                    word.lemma, word.state
                )));
            }
            if !VALID_WORD_SOURCES.contains(&word.source.as_str()) {
                return Err(AppError::Validation(format!(
                    "Snapshot known word '{}' has invalid source '{}'",
                    word.lemma, word.source
                )));
            }
        }

        let ws = self.preferences.texthook_ws_url.trim();
        if !ws.is_empty() && !ws.starts_with("ws://") {
            return Err(AppError::Validation(format!(
                "Snapshot contains invalid texthookWsUrl '{ws}'"
            )));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_key_follows_vndb_jiten_uuid_priority() {
        assert_eq!(canonical_vn_key(Some("V2002"), Some(42), "u1"), "vndb:v2002");
        assert_eq!(canonical_vn_key(None, Some(42), "u1"), "jiten:42");
        assert_eq!(canonical_vn_key(Some("  "), None, "u1"), "uuid:u1");
    }

    #[test]
    fn rejects_corrupt_or_future_schema_snapshots() {
        assert!(PortableProfileSnapshot::from_json_str("not json").is_err());
        let future = serde_json::json!({
            "schemaVersion": 99,
            "revision": 1,
            "exportedAt": "2026-12-26T00:00:00Z",
            "deviceId": "dev-1",
            "vns": [],
            "sessions": [],
            "knownWords": [],
            "preferences": {
                "updatedAt": "2026-12-26T00:00:00Z",
                "uiLanguage": "en",
                "theme": "dark",
                "readerFontSize": 20,
                "readerLineHeight": 1.7,
                "readerFontFamily": "sans",
                "afkTimeoutSecs": 60,
                "texthookWsUrl": "ws://127.0.0.1:2333",
                "texthookDedupMs": 200,
                "autoOpenReader": true
            }
        });
        assert!(PortableProfileSnapshot::from_json_str(&future.to_string()).is_err());
    }
}
