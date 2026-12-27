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

/// A visual novel in the library (row of `vns` plus aggregated play time).
#[derive(Debug, Clone, PartialEq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Vn {
    pub id: i64,
    pub title: String,
    pub original_title: Option<String>,
    pub exe_path: String,
    pub launch_args: Option<String>,
    pub wine_prefix: Option<String>,
    pub wine_binary: Option<String>,
    pub cover_local_path: Option<String>,
    pub jiten_deck_id: Option<i64>,
    pub vndb_id: Option<String>,
    pub total_chars_jiten: Option<i64>,
    pub difficulty_score: Option<f64>,
    pub coverage_pct: Option<f64>,
    pub unique_coverage_pct: Option<f64>,
    pub last_jiten_sync_at: Option<DateTime<Utc>>,
    pub last_played_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// Sum of `reading_sessions.active_seconds` (computed).
    pub total_active_seconds: i64,
}

/// User-editable fields when creating / updating a VN.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VnInput {
    pub title: String,
    pub original_title: Option<String>,
    pub exe_path: String,
    pub launch_args: Option<String>,
    pub wine_prefix: Option<String>,
    pub wine_binary: Option<String>,
    pub jiten_deck_id: Option<i64>,
    pub vndb_id: Option<String>,
}

impl VnInput {
    /// Trims strings, turns blanks into `None` and validates required fields.
    pub fn normalized(self) -> Result<Self, String> {
        fn opt(v: Option<String>) -> Option<String> {
            v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        }
        let title = self.title.trim().to_owned();
        let exe_path = self.exe_path.trim().to_owned();
        if title.is_empty() {
            return Err("El título es obligatorio".into());
        }
        if exe_path.is_empty() {
            return Err("La ruta del ejecutable es obligatoria".into());
        }
        Ok(Self {
            title,
            exe_path,
            original_title: opt(self.original_title),
            launch_args: opt(self.launch_args),
            wine_prefix: opt(self.wine_prefix),
            wine_binary: opt(self.wine_binary),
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
}
