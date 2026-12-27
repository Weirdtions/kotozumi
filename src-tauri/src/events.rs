//! Backend → frontend event names and payloads.

use chrono::{DateTime, Utc};
use serde::Serialize;

pub const VN_SESSION_UPDATED: &str = "vn-session-updated";
pub const JITEN_REFRESH_PROGRESS: &str = "jiten-refresh-progress";
pub const TEXTHOOK_STATUS_CHANGED: &str = "texthook-status-changed";
pub const READER_LINE_RECEIVED: &str = "reader-line-received";
pub const TELEMETRY_UPDATED: &str = "telemetry-updated";
pub const SETTINGS_UPDATED: &str = "settings-updated";
pub const OPEN_ONBOARDING: &str = "open-onboarding";
pub const SYNC_STATUS_UPDATED: &str = "sync-status-updated";

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionStatus {
    Started,
    Ended,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    pub vn_id: i64,
    pub session_id: i64,
    pub status: SessionStatus,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub active_seconds: i64,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshProgress {
    pub current: usize,
    pub total: usize,
    pub vn_id: Option<i64>,
    pub title: Option<String>,
    pub error: Option<String>,
    pub done: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TexthookStatus {
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TexthookStatusEvent {
    pub status: TexthookStatus,
    pub url: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderLineEvent {
    /// Positive SQLite row id when persisted to an active session; `0` when unbound/ephemeral.
    pub id: i64,
    pub vn_id: Option<i64>,
    pub session_id: Option<i64>,
    pub content: String,
    pub char_count: i64,
    pub captured_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TelemetrySource {
    None,
    Launcher,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub vn_id: Option<i64>,
    pub session_id: Option<i64>,
    pub source: TelemetrySource,
    pub chars_read: i64,
    pub lines_read: i64,
    pub active_seconds: i64,
    pub cpm: f64,
    pub cph: f64,
    pub paused_afk: bool,
    pub afk_timeout_secs: u64,
    pub last_activity_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOnboardingEvent {
    pub step: u8,
}
