//! Database row models and their frontend-facing DTOs.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::texthook::{DEFAULT_DEDUP_MS, DEFAULT_WS_URL};

pub const DEFAULT_UI_LANGUAGE: &str = "en";
pub const DEFAULT_AFK_TIMEOUT_SECS: u64 = 60;
pub const DEFAULT_READER_FONT_SIZE: u16 = 20;
pub const DEFAULT_READER_LINE_HEIGHT: f32 = 1.7;
pub const DEFAULT_READER_FONT_FAMILY: &str = "sans";
pub const CURRENT_ONBOARDING_VERSION: u32 = 1;
pub const DEFAULT_READING_STATUS: &str = "reading";
pub const DEFAULT_SYNC_MODE: &str = "local";

/// Normalizes a VN reading status into one of the supported values.
pub fn normalize_reading_status(raw: Option<&str>) -> String {
    match raw.map(str::trim).unwrap_or_default().to_ascii_lowercase().as_str() {
        "planned" => "planned".to_owned(),
        "completed" => "completed".to_owned(),
        "paused" => "paused".to_owned(),
        "dropped" => "dropped".to_owned(),
        _ => DEFAULT_READING_STATUS.to_owned(),
    }
}

/// Normalizes a sync mode into `local`, `folder`, or `github`.
pub fn normalize_sync_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "folder" => "folder".to_owned(),
        "github" => "github".to_owned(),
        _ => DEFAULT_SYNC_MODE.to_owned(),
    }
}

/// A visual novel in the library (row of `vns` plus aggregated play time).
#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Vn {
    pub id: i64,
    pub vn_uuid: Option<String>,
    pub title: String,
    pub original_title: Option<String>,
    pub reading_status: String,
    pub exe_path: String,
    pub steam_app_id: Option<i64>,
    pub launch_mode: String,
    pub architecture: String,
    pub auto_hook: bool,
    pub launch_args: Option<String>,
    pub wine_prefix: Option<String>,
    pub wine_binary: Option<String>,
    pub cover_local_path: Option<String>,
    pub cover_remote_url: Option<String>,
    pub notes: Option<String>,
    pub jiten_deck_id: Option<i64>,
    pub vndb_id: Option<String>,
    pub total_chars_jiten: Option<i64>,
    pub difficulty_score: Option<f64>,
    pub coverage_pct: Option<f64>,
    pub unique_coverage_pct: Option<f64>,
    pub last_jiten_sync_at: Option<DateTime<Utc>>,
    pub last_played_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    /// Sum of `reading_sessions.active_seconds` (computed).
    pub total_active_seconds: i64,
}

/// User-editable fields when creating / updating a VN.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VnInput {
    pub steam_app_id: Option<i64>,
    pub auto_hook: Option<bool>,
    pub title: String,
    pub original_title: Option<String>,
    pub reading_status: Option<String>,
    pub exe_path: String,
    pub launch_args: Option<String>,
    pub wine_prefix: Option<String>,
    pub wine_binary: Option<String>,
    pub cover_remote_url: Option<String>,
    pub notes: Option<String>,
    pub jiten_deck_id: Option<i64>,
    pub vndb_id: Option<String>,
}

impl VnInput {
    /// Trims strings, turns blanks into `None` and validates required fields (including executable path).
    pub fn normalized(self) -> Result<Self, String> {
        self.normalize_inner(false)
    }

    /// Normalizes fields while allowing an empty `exe_path` (used when editing a synced VN
    /// that has not been linked to a local executable on this device yet).
    pub fn normalized_allow_unlinked(self) -> Result<Self, String> {
        self.normalize_inner(true)
    }

    fn normalize_inner(self, allow_empty_exe: bool) -> Result<Self, String> {
        fn opt(v: Option<String>) -> Option<String> {
            v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        }
        let title = self.title.trim().to_owned();
        let exe_path = self.exe_path.trim().to_owned();
        if title.is_empty() {
            return Err("Title is required".into());
        }
        if !allow_empty_exe && exe_path.is_empty() {
            return Err("Executable path is required".into());
        }
        Ok(Self {
            title,
            exe_path,
            steam_app_id: self.steam_app_id.filter(|n| (1..=u32::MAX as i64).contains(n)),
            auto_hook: self.auto_hook,
            original_title: opt(self.original_title),
            reading_status: Some(normalize_reading_status(self.reading_status.as_deref())),
            launch_args: opt(self.launch_args),
            wine_prefix: opt(self.wine_prefix),
            wine_binary: opt(self.wine_binary),
            cover_remote_url: opt(self.cover_remote_url),
            notes: opt(self.notes),
            jiten_deck_id: self.jiten_deck_id,
            vndb_id: opt(self.vndb_id),
        })
    }
}

/// Metadata pulled from Jiten that is cached on the `vns` row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JitenMetadata {
    pub deck_id: i64,
    pub original_title: Option<String>,
    pub vndb_id: Option<String>,
    pub cover_url: Option<String>,
    pub total_chars: Option<i64>,
    pub difficulty: Option<f64>,
    pub coverage: Option<f64>,
    pub unique_coverage: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VnSort {
    #[default]
    CoverageDesc,
    DifficultyAsc,
    DifficultyDesc,
    LastPlayed,
    Title,
}

impl VnSort {
    pub(crate) fn order_by(self) -> &'static str {
        match self {
            VnSort::CoverageDesc => "v.coverage_pct IS NULL, v.coverage_pct DESC, v.title COLLATE NOCASE",
            VnSort::DifficultyAsc => "v.difficulty_score IS NULL, v.difficulty_score ASC, v.title COLLATE NOCASE",
            VnSort::DifficultyDesc => "v.difficulty_score IS NULL, v.difficulty_score DESC, v.title COLLATE NOCASE",
            VnSort::LastPlayed => "v.last_played_at IS NULL, v.last_played_at DESC, v.created_at DESC",
            VnSort::Title => "v.title COLLATE NOCASE ASC",
        }
    }
}

/// Library query: free-text search, numeric ranges and ordering.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VnFilter {
    pub search: Option<String>,
    pub min_difficulty: Option<f64>,
    pub max_difficulty: Option<f64>,
    pub min_coverage: Option<f64>,
    pub max_coverage: Option<f64>,
    pub sort: VnSort,
}

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ReadingSession {
    pub id: i64,
    pub vn_id: i64,
    pub session_uuid: Option<String>,
    pub device_id: Option<String>,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub active_seconds: i64,
    pub chars_read: i64,
    pub lines_read: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TextLine {
    pub id: i64,
    pub session_id: i64,
    pub vn_id: i64,
    pub content: String,
    pub char_count: i64,
    pub captured_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Statistics DTOs (Phase 2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSummary {
    pub total_chars: i64,
    pub total_active_seconds: i64,
    pub total_lines: i64,
    pub average_cph: f64,
    pub current_streak_days: u32,
    pub longest_streak_days: u32,
    pub active_days: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyActivity {
    /// Local calendar date (`YYYY-MM-DD`).
    pub date: String,
    pub chars_read: i64,
    pub active_seconds: i64,
    pub lines_read: i64,
    pub cph: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VnProgress {
    pub vn_id: i64,
    pub title: String,
    pub original_title: Option<String>,
    pub cover_local_path: Option<String>,
    pub cover_remote_url: Option<String>,
    pub last_jiten_sync_at: Option<DateTime<Utc>>,
    pub chars_read: i64,
    pub active_seconds: i64,
    pub lines_read: i64,
    pub total_chars_jiten: Option<i64>,
    pub average_cph: f64,
    pub progress_pct: Option<f64>,
    pub estimated_remaining_hours: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsOverview {
    pub summary: StatsSummary,
    /// Daily activity over the last 365 local calendar days (non-empty days).
    pub daily: Vec<DailyActivity>,
    pub vn_progress: Vec<VnProgress>,
}

// ---------------------------------------------------------------------------
// Application settings
// ---------------------------------------------------------------------------

/// Typed view over the `app_settings` key-value table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// Linux only: runner used when a VN has no per-game override (`wine`, `umu-run`, path to `proton`…).
    pub default_wine_binary: Option<String>,
    /// Linux only: prefix used when a VN has no per-game override.
    pub default_wine_prefix: Option<String>,
    /// Arguments appended to every launch.
    pub global_launch_args: Option<String>,

    // UI & localization
    pub ui_language: String,

    // Phase 2: Texthooker, telemetry & reader window preferences
    pub texthook_ws_url: String,
    pub texthook_dedup_ms: u64,
    pub afk_timeout_secs: u64,
    pub auto_open_reader: bool,
    pub reader_font_size: u16,
    pub reader_line_height: f32,
    pub reader_font_family: String,
    pub reader_always_on_top: bool,

    // v1.1.0: Onboarding & reading goals
    pub onboarding_completed: bool,
    pub onboarding_version: u32,
    pub daily_char_goal: Option<i64>,

    // v1.1.0: Multi-device sync settings (tokens stay strictly in the OS keyring)
    pub sync_mode: String,
    pub sync_folder_path: Option<String>,
    pub sync_auto_enabled: bool,
    pub sync_last_at: Option<String>,
    pub sync_github_user: Option<String>,
    pub sync_github_gist_id: Option<String>,
    pub sync_github_client_id: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_wine_binary: None,
            default_wine_prefix: None,
            global_launch_args: None,
            ui_language: DEFAULT_UI_LANGUAGE.to_owned(),
            texthook_ws_url: DEFAULT_WS_URL.to_owned(),
            texthook_dedup_ms: DEFAULT_DEDUP_MS,
            afk_timeout_secs: DEFAULT_AFK_TIMEOUT_SECS,
            auto_open_reader: true,
            reader_font_size: DEFAULT_READER_FONT_SIZE,
            reader_line_height: DEFAULT_READER_LINE_HEIGHT,
            reader_font_family: DEFAULT_READER_FONT_FAMILY.to_owned(),
            reader_always_on_top: false,
            onboarding_completed: false,
            onboarding_version: 0,
            daily_char_goal: None,
            sync_mode: DEFAULT_SYNC_MODE.to_owned(),
            sync_folder_path: None,
            sync_auto_enabled: false,
            sync_last_at: None,
            sync_github_user: None,
            sync_github_gist_id: None,
            sync_github_client_id: None,
        }
    }
}

impl AppSettings {
    pub const KEY_WINE_BINARY: &'static str = "linux.default_wine_binary";
    pub const KEY_WINE_PREFIX: &'static str = "linux.default_wine_prefix";
    pub const KEY_GLOBAL_ARGS: &'static str = "launch.global_args";
    pub const KEY_UI_LANGUAGE: &'static str = "app.ui_language";

    pub const KEY_TEXTHOOK_WS_URL: &'static str = "texthook.ws_url";
    pub const KEY_TEXTHOOK_DEDUP_MS: &'static str = "texthook.dedup_ms";
    pub const KEY_AFK_TIMEOUT_SECS: &'static str = "telemetry.afk_timeout_secs";
    pub const KEY_AUTO_OPEN_READER: &'static str = "reader.auto_open";
    pub const KEY_READER_FONT_SIZE: &'static str = "reader.font_size";
    pub const KEY_READER_LINE_HEIGHT: &'static str = "reader.line_height";
    pub const KEY_READER_FONT_FAMILY: &'static str = "reader.font_family";
    pub const KEY_READER_ALWAYS_ON_TOP: &'static str = "reader.always_on_top";

    pub const KEY_ONBOARDING_COMPLETED: &'static str = "onboarding.completed";
    pub const KEY_ONBOARDING_VERSION: &'static str = "onboarding.version";
    pub const KEY_DAILY_CHAR_GOAL: &'static str = "goals.daily_char_goal";

    pub const KEY_SYNC_MODE: &'static str = "sync.mode";
    pub const KEY_SYNC_FOLDER_PATH: &'static str = "sync.folder_path";
    pub const KEY_SYNC_AUTO_ENABLED: &'static str = "sync.auto_enabled";
    pub const KEY_SYNC_LAST_AT: &'static str = "sync.last_at";
    pub const KEY_SYNC_GITHUB_USER: &'static str = "sync.github_user";
    pub const KEY_SYNC_GITHUB_GIST_ID: &'static str = "sync.github_gist_id";
    pub const KEY_SYNC_GITHUB_CLIENT_ID: &'static str = "sync.github_client_id";
    pub const KEY_SYNC_DEVICE_ID: &'static str = "sync.device_id";
    pub const KEY_SYNC_REVISION: &'static str = "sync.revision";
    pub const KEY_PREFERENCES_UPDATED_AT: &'static str = "sync.preferences_updated_at";
}
