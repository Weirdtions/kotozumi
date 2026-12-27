//! All SQL lives here. Commands talk to the database exclusively through [`Repository`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, Duration, FixedOffset, Local, NaiveDate, NaiveDateTime, Utc};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqlitePool};
use uuid::Uuid;

use super::models::{
    normalize_reading_status, normalize_sync_mode, AppSettings, DailyActivity, JitenMetadata,
    ReadingSession, StatsOverview, StatsSummary, TextLine, Vn, VnFilter, VnInput, VnProgress,
};
use crate::error::{AppError, AppResult};
use crate::sync::snapshot::{
    canonical_vn_key, PortableKnownWord, PortablePreferences, PortableProfileSnapshot,
    PortableSession, PortableVn, SNAPSHOT_SCHEMA_VERSION,
};

const VN_SELECT: &str = "SELECT v.*, \
     COALESCE((SELECT SUM(s.active_seconds) FROM reading_sessions s WHERE s.vn_id = v.id), 0) \
     AS total_active_seconds FROM vns v";

#[derive(Debug, Clone)]
pub struct Repository {
    pool: SqlitePool,
}

#[derive(Debug, FromRow)]
struct SessionStatRow {
    vn_id: i64,
    started_at: DateTime<Utc>,
    active_seconds: i64,
    chars_read: i64,
    lines_read: i64,
}

#[derive(Debug, FromRow)]
struct VnStatMetaRow {
    id: i64,
    title: String,
    original_title: Option<String>,
    cover_local_path: Option<String>,
    cover_remote_url: Option<String>,
    last_jiten_sync_at: Option<DateTime<Utc>>,
    total_chars_jiten: Option<i64>,
}

#[derive(Debug, FromRow)]
struct KnownWordRawRow {
    lemma: String,
    reading: String,
    state: String,
    source: String,
    updated_at: String,
    deleted_at: Option<String>,
}

#[derive(Debug, Clone)]
struct LocalDeviceVnFields {
    steam_app_id: Option<i64>,
    architecture: String,
    auto_hook: bool,
    exe_path: String,
    launch_args: Option<String>,
    wine_prefix: Option<String>,
    wine_binary: Option<String>,
    cover_local_path: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotApplyStats {
    pub vns_applied: usize,
    pub sessions_applied: usize,
    pub known_words_applied: usize,
}

#[derive(Default)]
struct DayBucket {
    chars_read: i64,
    active_seconds: i64,
    reading_active_seconds: i64,
    lines_read: i64,
}

#[derive(Default)]
struct VnBucket {
    chars_read: i64,
    active_seconds: i64,
    reading_active_seconds: i64,
    lines_read: i64,
}

impl Repository {
    pub async fn mining_settings(&self) -> AppResult<crate::mining::Settings> {
        let settings: crate::mining::Settings = self
            .get_setting("mining")
            .await?
            .map(|s| serde_json::from_str(&s))
            .transpose()
            .map_err(crate::dictionary::invalid)?
            .unwrap_or_default();
        settings.validate()?;
        Ok(settings)
    }
    pub async fn save_mining(&self, settings: &crate::mining::Settings) -> AppResult<()> {
        settings.validate()?;
        sqlx::query("INSERT INTO app_settings(key,value) VALUES('mining',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
            .bind(serde_json::to_string(settings).map_err(crate::dictionary::invalid)?).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn mining_line(&self, id: i64) -> AppResult<(TextLine, Option<DateTime<Utc>>)> {
        let line: TextLine = sqlx::query_as("SELECT * FROM text_lines WHERE id=?")
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        let next = sqlx::query_scalar(
            "SELECT captured_at FROM text_lines WHERE session_id=? AND id>? ORDER BY id LIMIT 1",
        )
        .bind(line.session_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok((line, next))
    }
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    // -----------------------------------------------------------------------
    // VNs
    // -----------------------------------------------------------------------

    pub async fn list_vns(&self, filter: &VnFilter) -> AppResult<Vec<Vn>> {
        let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(VN_SELECT);
        qb.push(" WHERE v.deleted_at IS NULL");

        if let Some(term) = filter
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pattern = format!("%{}%", escape_like(term));
            qb.push(" AND (v.title LIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '\\' OR v.original_title LIKE ")
                .push_bind(pattern)
                .push(" ESCAPE '\\')");
        }
        if let Some(min) = filter.min_difficulty {
            qb.push(" AND v.difficulty_score >= ").push_bind(min);
        }
        if let Some(max) = filter.max_difficulty {
            qb.push(" AND v.difficulty_score <= ").push_bind(max);
        }
        if let Some(min) = filter.min_coverage {
            qb.push(" AND v.coverage_pct >= ").push_bind(min);
        }
        if let Some(max) = filter.max_coverage {
            qb.push(" AND v.coverage_pct <= ").push_bind(max);
        }
        qb.push(" ORDER BY ").push(filter.sort.order_by());

        Ok(qb.build_query_as::<Vn>().fetch_all(&self.pool).await?)
    }

    pub async fn get_vn(&self, id: i64) -> AppResult<Option<Vn>> {
        Ok(
            sqlx::query_as::<_, Vn>(&format!(
                "{VN_SELECT} WHERE v.id = ? AND v.deleted_at IS NULL"
            ))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?,
        )
    }

    pub async fn require_vn(&self, id: i64) -> AppResult<Vn> {
        self.get_vn(id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Visual novel #{id} does not exist")))
    }

    pub async fn list_jiten_linked(&self) -> AppResult<Vec<Vn>> {
        Ok(sqlx::query_as::<_, Vn>(&format!(
            "{VN_SELECT} WHERE v.deleted_at IS NULL AND v.jiten_deck_id IS NOT NULL ORDER BY v.title COLLATE NOCASE"
        ))
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn create_vn(&self, input: &VnInput) -> AppResult<Vn> {
        let now = Utc::now();
        let status = normalize_reading_status(input.reading_status.as_deref());

        // If a tombstoned row holds this exact `jiten_deck_id`, resurrect it cleanly
        // so the UNIQUE constraint does not block re-adding a previously deleted VN.
        if let Some(deck_id) = input.jiten_deck_id {
            let tombstoned_id: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM vns WHERE jiten_deck_id = ? AND deleted_at IS NOT NULL",
            )
            .bind(deck_id)
            .fetch_optional(&self.pool)
            .await?;

            if let Some(existing_id) = tombstoned_id {
                sqlx::query(
                    "UPDATE vns SET \
                       title = ?1, original_title = ?2, reading_status = ?3, exe_path = ?4, \
                       launch_args = ?5, wine_prefix = ?6, wine_binary = ?7, \
                       cover_remote_url = ?8, notes = ?9, vndb_id = ?10, \
                       vn_uuid = COALESCE(vn_uuid, ?11), \
                       updated_at = ?12, deleted_at = NULL, steam_app_id=?14, auto_hook=?15, architecture=?16 \
                     WHERE id = ?13",
                )
                .bind(&input.title)
                .bind(&input.original_title)
                .bind(&status)
                .bind(&input.exe_path)
                .bind(&input.launch_args)
                .bind(&input.wine_prefix)
                .bind(&input.wine_binary)
                .bind(&input.cover_remote_url)
                .bind(&input.notes)
                .bind(&input.vndb_id)
                .bind(Uuid::new_v4().to_string())
                .bind(now)
                .bind(existing_id)
                .bind(input.steam_app_id)
                .bind(input.auto_hook.unwrap_or(true))
                .bind(crate::games::pe::detect(&input.exe_path))
                .execute(&self.pool)
                .await?;
                return self.require_vn(existing_id).await;
            }
        }

        let vn_uuid = Uuid::new_v4().to_string();
        let id = sqlx::query(
            "INSERT INTO vns (vn_uuid, title, original_title, reading_status, exe_path, launch_args, \
             wine_prefix, wine_binary, cover_remote_url, notes, jiten_deck_id, vndb_id, created_at, updated_at, steam_app_id, auto_hook, architecture) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&vn_uuid)
        .bind(&input.title)
        .bind(&input.original_title)
        .bind(&status)
        .bind(&input.exe_path)
        .bind(&input.launch_args)
        .bind(&input.wine_prefix)
        .bind(&input.wine_binary)
        .bind(&input.cover_remote_url)
        .bind(&input.notes)
        .bind(input.jiten_deck_id)
        .bind(&input.vndb_id)
        .bind(now)
        .bind(now)
        .bind(input.steam_app_id)
        .bind(input.auto_hook.unwrap_or(true))
        .bind(crate::games::pe::detect(&input.exe_path))
        .execute(&self.pool)
        .await
        .map_err(map_unique_violation)?
        .last_insert_rowid();
        self.require_vn(id).await
    }

    /// Updates user-editable fields. If the Jiten deck changes, cached Jiten
    /// metadata is invalidated (SQLite evaluates SET expressions on the old row).
    pub async fn update_vn(&self, id: i64, input: &VnInput) -> AppResult<Vn> {
        let now = Utc::now();
        let status = normalize_reading_status(input.reading_status.as_deref());
        let affected = sqlx::query(
            "UPDATE vns SET \
               title = ?1, original_title = ?2, exe_path = ?3, launch_args = ?4, \
               wine_prefix = ?5, wine_binary = ?6, vndb_id = ?8, \
               reading_status = ?9, notes = ?10, \
               cover_remote_url = COALESCE(?11, CASE WHEN jiten_deck_id IS ?7 THEN cover_remote_url ELSE NULL END), \
               total_chars_jiten   = CASE WHEN jiten_deck_id IS ?7 THEN total_chars_jiten   ELSE NULL END, \
               difficulty_score    = CASE WHEN jiten_deck_id IS ?7 THEN difficulty_score    ELSE NULL END, \
               coverage_pct        = CASE WHEN jiten_deck_id IS ?7 THEN coverage_pct        ELSE NULL END, \
               unique_coverage_pct = CASE WHEN jiten_deck_id IS ?7 THEN unique_coverage_pct ELSE NULL END, \
               last_jiten_sync_at  = CASE WHEN jiten_deck_id IS ?7 THEN last_jiten_sync_at  ELSE NULL END, \
               jiten_deck_id = ?7, \
               updated_at = ?12, steam_app_id=?14, auto_hook=?15, architecture=?16 \
             WHERE id = ?13 AND deleted_at IS NULL",
        )
        .bind(&input.title)
        .bind(&input.original_title)
        .bind(&input.exe_path)
        .bind(&input.launch_args)
        .bind(&input.wine_prefix)
        .bind(&input.wine_binary)
        .bind(input.jiten_deck_id)
        .bind(&input.vndb_id)
        .bind(&status)
        .bind(&input.notes)
        .bind(&input.cover_remote_url)
        .bind(now)
        .bind(id)
        .bind(input.steam_app_id)
        .bind(input.auto_hook.unwrap_or(true))
        .bind(crate::games::pe::detect(&input.exe_path))
        .execute(&self.pool)
        .await
        .map_err(map_unique_violation)?
        .rows_affected();
        if affected == 0 {
            return Err(AppError::NotFound(format!("Visual novel #{id} does not exist")));
        }
        self.require_vn(id).await
    }

    /// Links a local executable path onto an existing (possibly synced) VN without altering
    /// portable metadata.
    pub async fn link_vn_executable(&self, id: i64, exe_path: &str) -> AppResult<Vn> {
        let trimmed = exe_path.trim();
        if trimmed.is_empty() {
            return Err(AppError::Validation("Executable path cannot be empty".into()));
        }
        let affected = sqlx::query(
            "UPDATE vns SET exe_path = ?, steam_app_id=NULL, architecture=? WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(trimmed)
        .bind(crate::games::pe::detect(trimmed))
        .bind(id)
        .execute(&self.pool)
        .await?
        .rows_affected();
        if affected == 0 {
            return Err(AppError::NotFound(format!("Visual novel #{id} does not exist")));
        }
        self.require_vn(id).await
    }

    /// Soft-deletes a VN with a tombstone (`deleted_at`) so multi-device sync propagates
    /// the deletion, while clearing local sessions and text lines for clean local stats.
    pub async fn delete_vn(&self, id: i64) -> AppResult<Vn> {
        let vn = self.require_vn(id).await?;
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM text_lines WHERE vn_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM reading_sessions WHERE vn_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE vns SET deleted_at = ?, updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(now)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(vn)
    }

    pub async fn apply_jiten_metadata(
        &self,
        id: i64,
        meta: &JitenMetadata,
        synced_at: DateTime<Utc>,
    ) -> AppResult<Vn> {
        sqlx::query(
            "UPDATE vns SET jiten_deck_id = ?, \
               original_title = COALESCE(original_title, ?), \
               vndb_id = COALESCE(vndb_id, ?), \
               cover_remote_url = COALESCE(?, cover_remote_url), \
               total_chars_jiten = ?, difficulty_score = ?, coverage_pct = ?, \
               unique_coverage_pct = ?, last_jiten_sync_at = ?, updated_at = ? \
             WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(meta.deck_id)
        .bind(&meta.original_title)
        .bind(&meta.vndb_id)
        .bind(&meta.cover_url)
        .bind(meta.total_chars)
        .bind(meta.difficulty)
        .bind(meta.coverage)
        .bind(meta.unique_coverage)
        .bind(synced_at)
        .bind(synced_at)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(map_unique_violation)?;
        self.require_vn(id).await
    }

    pub async fn set_cover_path(&self, id: i64, path: Option<&str>) -> AppResult<()> {
        sqlx::query("UPDATE vns SET cover_local_path = ? WHERE id = ?")
            .bind(path)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Reading sessions
    // -----------------------------------------------------------------------

    /// Opens a session with an immutable UUID and bumps `vns.last_played_at` atomically.
    pub async fn start_session(&self, vn_id: i64, at: DateTime<Utc>) -> AppResult<ReadingSession> {
        let device_id = self.get_or_create_device_id().await?;
        let session_uuid = Uuid::new_v4().to_string();
        let mut tx = self.pool.begin().await?;
        let session = sqlx::query_as::<_, ReadingSession>(
            "INSERT INTO reading_sessions (vn_id, session_uuid, device_id, started_at) VALUES (?, ?, ?, ?) RETURNING *",
        )
        .bind(vn_id)
        .bind(&session_uuid)
        .bind(&device_id)
        .bind(at)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("UPDATE vns SET last_played_at = ?, updated_at = COALESCE(updated_at, ?) WHERE id = ?")
            .bind(at)
            .bind(at)
            .bind(vn_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(session)
    }

    pub async fn get_session(&self, session_id: i64) -> AppResult<Option<ReadingSession>> {
        Ok(
            sqlx::query_as::<_, ReadingSession>("SELECT * FROM reading_sessions WHERE id = ?")
                .bind(session_id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Closes a session. Preserves AFK-tracked `active_seconds` when telemetry recorded lines;
    /// otherwise falls back to wall-clock duration (for sessions played without texthooking).
    pub async fn end_session(
        &self,
        session_id: i64,
        ended_at: DateTime<Utc>,
    ) -> AppResult<ReadingSession> {
        self.end_session_with_telemetry(session_id, ended_at, None)
            .await
    }

    pub async fn end_session_with_telemetry(
        &self,
        session_id: i64,
        ended_at: DateTime<Utc>,
        tracked_active_seconds: Option<i64>,
    ) -> AppResult<ReadingSession> {
        let current = self
            .get_session(session_id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("La sesión #{session_id} no existe")))?;

        let active_seconds = match tracked_active_seconds {
            Some(secs) => secs.max(0),
            None if current.lines_read > 0 => current.active_seconds.max(0),
            None => (ended_at - current.started_at).num_seconds().max(0),
        };

        Ok(sqlx::query_as::<_, ReadingSession>(
            "UPDATE reading_sessions SET ended_at = ?, active_seconds = ? WHERE id = ? RETURNING *",
        )
        .bind(ended_at)
        .bind(active_seconds)
        .bind(session_id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Crash recovery: closes sessions left open by a previous run using the last captured
    /// line timestamp (if any) without erasing accumulated telemetry counters.
    pub async fn close_dangling_sessions(&self) -> AppResult<u64> {
        Ok(sqlx::query(
            "UPDATE reading_sessions \
             SET ended_at = COALESCE((SELECT MAX(captured_at) FROM text_lines WHERE session_id = reading_sessions.id), started_at) \
             WHERE ended_at IS NULL",
        )
        .execute(&self.pool)
        .await?
        .rows_affected())
    }

    pub async fn sessions_for_vn(&self, vn_id: i64) -> AppResult<Vec<ReadingSession>> {
        Ok(sqlx::query_as::<_, ReadingSession>(
            "SELECT * FROM reading_sessions WHERE vn_id = ? ORDER BY started_at DESC",
        )
        .bind(vn_id)
        .fetch_all(&self.pool)
        .await?)
    }

    // -----------------------------------------------------------------------
    // Text lines (Phase 2)
    // -----------------------------------------------------------------------

    /// Inserts a captured line and updates the owning session's counters atomically.
    pub async fn insert_text_line(
        &self,
        session_id: i64,
        vn_id: i64,
        content: &str,
        char_count: i64,
        captured_at: DateTime<Utc>,
        active_seconds: i64,
    ) -> AppResult<TextLine> {
        let mut tx = self.pool.begin().await?;
        let line = sqlx::query_as::<_, TextLine>(
            "INSERT INTO text_lines (session_id, vn_id, content, char_count, captured_at) \
             VALUES (?, ?, ?, ?, ?) RETURNING *",
        )
        .bind(session_id)
        .bind(vn_id)
        .bind(content)
        .bind(char_count.max(0))
        .bind(captured_at)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE reading_sessions \
             SET active_seconds = ?, chars_read = chars_read + ?, lines_read = lines_read + 1 \
             WHERE id = ?",
        )
        .bind(active_seconds.max(0))
        .bind(char_count.max(0))
        .bind(session_id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(line)
    }

    /// Loads the latest `limit` lines (chronological order: oldest → newest).
    pub async fn list_recent_lines(
        &self,
        vn_id: Option<i64>,
        limit: i64,
    ) -> AppResult<Vec<TextLine>> {
        let limit = limit.clamp(1, 1000);
        let mut rows = match vn_id {
            Some(id) => {
                sqlx::query_as::<_, TextLine>(
                    "SELECT * FROM text_lines WHERE vn_id = ? ORDER BY captured_at DESC, id DESC LIMIT ?",
                )
                .bind(id)
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
            None => {
                sqlx::query_as::<_, TextLine>(
                    "SELECT * FROM text_lines ORDER BY captured_at DESC, id DESC LIMIT ?",
                )
                .bind(limit)
                .fetch_all(&self.pool)
                .await?
            }
        };
        rows.reverse();
        Ok(rows)
    }

    /// Deletes a garbage line and subtracts its characters from the owning reading session.
    pub async fn delete_text_line(&self, line_id: i64) -> AppResult<TextLine> {
        let mut tx = self.pool.begin().await?;
        let line = sqlx::query_as::<_, TextLine>("SELECT * FROM text_lines WHERE id = ?")
            .bind(line_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("La línea #{line_id} no existe")))?;

        sqlx::query("DELETE FROM text_lines WHERE id = ?")
            .bind(line_id)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            "UPDATE reading_sessions \
             SET chars_read = MAX(0, chars_read - ?), lines_read = MAX(0, lines_read - 1) \
             WHERE id = ?",
        )
        .bind(line.char_count)
        .bind(line.session_id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(line)
    }

    // -----------------------------------------------------------------------
    // Statistics (Phase 2)
    // -----------------------------------------------------------------------

    pub async fn get_stats_overview(&self) -> AppResult<StatsOverview> {
        let now_local = Local::now();
        self.get_stats_overview_at(*now_local.offset(), now_local.date_naive())
            .await
    }

    /// Computes global KPIs, 365-day local heatmap/trend and per-VN progress using an explicit
    /// timezone offset and reference date (keeps tests deterministic across locales).
    pub async fn get_stats_overview_at(
        &self,
        offset: FixedOffset,
        today: NaiveDate,
    ) -> AppResult<StatsOverview> {
        let sessions = sqlx::query_as::<_, SessionStatRow>(
            "SELECT s.vn_id, s.started_at, s.active_seconds, s.chars_read, s.lines_read \
             FROM reading_sessions s \
             JOIN vns v ON v.id = s.vn_id AND v.deleted_at IS NULL",
        )
        .fetch_all(&self.pool)
        .await?;

        let vns = sqlx::query_as::<_, VnStatMetaRow>(
            "SELECT id, title, original_title, cover_local_path, cover_remote_url, \
                    last_jiten_sync_at, total_chars_jiten \
             FROM vns WHERE deleted_at IS NULL",
        )
        .fetch_all(&self.pool)
        .await?;

        let mut total_chars: i64 = 0;
        let mut total_active_seconds: i64 = 0;
        let mut total_reading_active_seconds: i64 = 0;
        let mut total_lines: i64 = 0;

        let mut by_day: BTreeMap<NaiveDate, DayBucket> = BTreeMap::new();
        let mut reading_days: BTreeSet<NaiveDate> = BTreeSet::new();
        let mut by_vn: HashMap<i64, VnBucket> = HashMap::new();

        for s in sessions {
            total_chars += s.chars_read;
            total_active_seconds += s.active_seconds;
            total_lines += s.lines_read;
            let reading_secs = if s.chars_read > 0 {
                s.active_seconds
            } else {
                0
            };
            total_reading_active_seconds += reading_secs;

            let local_date = s.started_at.with_timezone(&offset).date_naive();
            let day = by_day.entry(local_date).or_default();
            day.chars_read += s.chars_read;
            day.active_seconds += s.active_seconds;
            day.reading_active_seconds += reading_secs;
            day.lines_read += s.lines_read;

            if s.chars_read > 0 {
                reading_days.insert(local_date);
            }

            let vn_bucket = by_vn.entry(s.vn_id).or_default();
            vn_bucket.chars_read += s.chars_read;
            vn_bucket.active_seconds += s.active_seconds;
            vn_bucket.reading_active_seconds += reading_secs;
            vn_bucket.lines_read += s.lines_read;
        }

        let global_cph = compute_cph(total_chars, total_reading_active_seconds);
        let (current_streak_days, longest_streak_days) = compute_streaks(&reading_days, today);

        let window_start = today - Duration::days(364);
        let daily: Vec<DailyActivity> = by_day
            .into_iter()
            .filter(|(date, bucket)| {
                *date >= window_start
                    && *date <= today
                    && (bucket.chars_read > 0 || bucket.active_seconds > 0)
            })
            .map(|(date, bucket)| DailyActivity {
                date: date.format("%Y-%m-%d").to_string(),
                chars_read: bucket.chars_read,
                active_seconds: bucket.active_seconds,
                lines_read: bucket.lines_read,
                cph: compute_cph(bucket.chars_read, bucket.reading_active_seconds),
            })
            .collect();

        let mut vn_progress: Vec<VnProgress> = vns
            .into_iter()
            .filter_map(|vn| {
                let bucket = by_vn.remove(&vn.id).unwrap_or_default();
                if bucket.chars_read == 0
                    && bucket.active_seconds == 0
                    && vn.total_chars_jiten.is_none()
                {
                    return None;
                }
                let average_cph = compute_cph(bucket.chars_read, bucket.reading_active_seconds);
                let total_jiten = vn.total_chars_jiten.filter(|&t| t > 0);
                let progress_pct =
                    total_jiten.map(|t| ((bucket.chars_read as f64 / t as f64) * 100.0).min(100.0));
                let estimated_remaining_hours = total_jiten.and_then(|total| {
                    let remaining = (total - bucket.chars_read).max(0);
                    if remaining == 0 {
                        return Some(0.0);
                    }
                    let rate = if average_cph > 0.0 {
                        average_cph
                    } else {
                        global_cph
                    };
                    if rate > 0.0 {
                        Some(remaining as f64 / rate)
                    } else {
                        None
                    }
                });
                Some(VnProgress {
                    vn_id: vn.id,
                    title: vn.title,
                    original_title: vn.original_title,
                    cover_local_path: vn.cover_local_path,
                    cover_remote_url: vn.cover_remote_url,
                    last_jiten_sync_at: vn.last_jiten_sync_at,
                    chars_read: bucket.chars_read,
                    active_seconds: bucket.active_seconds,
                    lines_read: bucket.lines_read,
                    total_chars_jiten: total_jiten,
                    average_cph,
                    progress_pct,
                    estimated_remaining_hours,
                })
            })
            .collect();

        vn_progress.sort_by(|a, b| {
            b.chars_read
                .cmp(&a.chars_read)
                .then_with(|| b.active_seconds.cmp(&a.active_seconds))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });

        Ok(StatsOverview {
            summary: StatsSummary {
                total_chars,
                total_active_seconds,
                total_lines,
                average_cph: global_cph,
                current_streak_days,
                longest_streak_days,
                active_days: u32::try_from(reading_days.len()).unwrap_or(u32::MAX),
            },
            daily,
            vn_progress,
        })
    }

    // -----------------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------------

    pub async fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        Ok(
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?")
                .bind(key)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn set_setting(&self, key: &str, value: Option<&str>) -> AppResult<()> {
        let now = Utc::now();
        match value.map(str::trim).filter(|v| !v.is_empty()) {
            Some(v) => {
                sqlx::query(
                    "INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?) \
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                )
                .bind(key)
                .bind(v)
                .bind(now)
                .execute(&self.pool)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM app_settings WHERE key = ?")
                    .bind(key)
                    .execute(&self.pool)
                    .await?;
            }
        }
        Ok(())
    }

    /// Returns the stable per-device UUID stored in `app_settings`, creating one if needed.
    pub async fn get_or_create_device_id(&self) -> AppResult<String> {
        if let Some(id) = self.get_setting(AppSettings::KEY_SYNC_DEVICE_ID).await? {
            if !id.trim().is_empty() {
                return Ok(id);
            }
        }
        let generated = Uuid::new_v4().to_string();
        sqlx::query("INSERT OR IGNORE INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)")
            .bind(AppSettings::KEY_SYNC_DEVICE_ID)
            .bind(&generated)
            .bind(Utc::now())
            .execute(&self.pool)
            .await?;
        Ok(self
            .get_setting(AppSettings::KEY_SYNC_DEVICE_ID)
            .await?
            .unwrap_or(generated))
    }

    /// Ensures the device UUID, every VN UUID, every session UUID, and the portable preferences
    /// timestamp are populated (idempotent upgrade backfill for pre-v1.1.0 databases).
    pub async fn ensure_sync_identities(&self) -> AppResult<String> {
        let device_id = self.get_or_create_device_id().await?;
        let now = Utc::now();

        let vn_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM vns WHERE vn_uuid IS NULL")
            .fetch_all(&self.pool)
            .await?;
        if !vn_ids.is_empty() {
            let mut tx = self.pool.begin().await?;
            for id in vn_ids {
                sqlx::query(
                    "UPDATE vns SET vn_uuid = ?, \
                     updated_at = COALESCE(updated_at, last_played_at, last_jiten_sync_at, created_at, ?) \
                     WHERE id = ? AND vn_uuid IS NULL",
                )
                .bind(Uuid::new_v4().to_string())
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
        }

        let session_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM reading_sessions WHERE session_uuid IS NULL OR device_id IS NULL",
        )
        .fetch_all(&self.pool)
        .await?;
        if !session_ids.is_empty() {
            let mut tx = self.pool.begin().await?;
            for id in session_ids {
                sqlx::query(
                    "UPDATE reading_sessions \
                     SET session_uuid = COALESCE(session_uuid, ?), \
                         device_id = COALESCE(device_id, ?) \
                     WHERE id = ?",
                )
                .bind(Uuid::new_v4().to_string())
                .bind(&device_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
        }

        if self
            .get_setting(AppSettings::KEY_PREFERENCES_UPDATED_AT)
            .await?
            .is_none()
        {
            self.set_setting(
                AppSettings::KEY_PREFERENCES_UPDATED_AT,
                Some(&now.to_rfc3339()),
            )
            .await?;
        }

        Ok(device_id)
    }

    pub async fn get_settings(&self) -> AppResult<AppSettings> {
        let defaults = AppSettings::default();
        let parse_bool = |v: Option<String>, fallback: bool| {
            v.and_then(|s| s.parse::<bool>().ok()).unwrap_or(fallback)
        };
        let parse_u64 = |v: Option<String>, fallback: u64| {
            v.and_then(|s| s.parse::<u64>().ok()).unwrap_or(fallback)
        };
        let parse_u32 = |v: Option<String>, fallback: u32| {
            v.and_then(|s| s.parse::<u32>().ok()).unwrap_or(fallback)
        };
        let parse_u16 = |v: Option<String>, fallback: u16| {
            v.and_then(|s| s.parse::<u16>().ok()).unwrap_or(fallback)
        };
        let parse_i64 = |v: Option<String>| v.and_then(|s| s.parse::<i64>().ok()).filter(|&n| n > 0);
        let parse_f32 = |v: Option<String>, fallback: f32| {
            v.and_then(|s| s.parse::<f32>().ok()).unwrap_or(fallback)
        };

        Ok(AppSettings {
            default_wine_binary: self.get_setting(AppSettings::KEY_WINE_BINARY).await?,
            default_wine_prefix: self.get_setting(AppSettings::KEY_WINE_PREFIX).await?,
            global_launch_args: self.get_setting(AppSettings::KEY_GLOBAL_ARGS).await?,
            ui_language: self
                .get_setting(AppSettings::KEY_UI_LANGUAGE)
                .await?
                .map(|s| normalize_ui_language(&s))
                .unwrap_or(defaults.ui_language),
            texthook_ws_url: self
                .get_setting(AppSettings::KEY_TEXTHOOK_WS_URL)
                .await?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.texthook_ws_url),
            texthook_dedup_ms: parse_u64(
                self.get_setting(AppSettings::KEY_TEXTHOOK_DEDUP_MS).await?,
                defaults.texthook_dedup_ms,
            ),
            afk_timeout_secs: parse_u64(
                self.get_setting(AppSettings::KEY_AFK_TIMEOUT_SECS).await?,
                defaults.afk_timeout_secs,
            ),
            auto_open_reader: parse_bool(
                self.get_setting(AppSettings::KEY_AUTO_OPEN_READER).await?,
                defaults.auto_open_reader,
            ),
            reader_font_size: parse_u16(
                self.get_setting(AppSettings::KEY_READER_FONT_SIZE).await?,
                defaults.reader_font_size,
            ),
            reader_line_height: parse_f32(
                self.get_setting(AppSettings::KEY_READER_LINE_HEIGHT)
                    .await?,
                defaults.reader_line_height,
            ),
            reader_font_family: self
                .get_setting(AppSettings::KEY_READER_FONT_FAMILY)
                .await?
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(defaults.reader_font_family),
            reader_always_on_top: parse_bool(
                self.get_setting(AppSettings::KEY_READER_ALWAYS_ON_TOP)
                    .await?,
                defaults.reader_always_on_top,
            ),
            onboarding_completed: parse_bool(
                self.get_setting(AppSettings::KEY_ONBOARDING_COMPLETED)
                    .await?,
                defaults.onboarding_completed,
            ),
            onboarding_version: parse_u32(
                self.get_setting(AppSettings::KEY_ONBOARDING_VERSION).await?,
                defaults.onboarding_version,
            ),
            daily_char_goal: parse_i64(self.get_setting(AppSettings::KEY_DAILY_CHAR_GOAL).await?),
            sync_mode: self
                .get_setting(AppSettings::KEY_SYNC_MODE)
                .await?
                .map(|s| normalize_sync_mode(&s))
                .unwrap_or(defaults.sync_mode),
            sync_folder_path: self.get_setting(AppSettings::KEY_SYNC_FOLDER_PATH).await?,
            sync_auto_enabled: parse_bool(
                self.get_setting(AppSettings::KEY_SYNC_AUTO_ENABLED).await?,
                defaults.sync_auto_enabled,
            ),
            sync_last_at: self.get_setting(AppSettings::KEY_SYNC_LAST_AT).await?,
            sync_github_user: self.get_setting(AppSettings::KEY_SYNC_GITHUB_USER).await?,
            sync_github_gist_id: self
                .get_setting(AppSettings::KEY_SYNC_GITHUB_GIST_ID)
                .await?,
            sync_github_client_id: self
                .get_setting(AppSettings::KEY_SYNC_GITHUB_CLIENT_ID)
                .await?,
        })
    }

    /// Persists settings; blank / `None` optional strings delete their key.
    /// Bumps `sync.preferences_updated_at` whenever portable preferences change.
    pub async fn save_settings(&self, settings: &AppSettings) -> AppResult<AppSettings> {
        let previous = self.get_settings().await?;
        let ui_language = normalize_ui_language(&settings.ui_language);
        let ws_url = settings.texthook_ws_url.trim().to_owned();
        let ws_url = if ws_url.is_empty() {
            AppSettings::default().texthook_ws_url
        } else {
            ws_url
        };
        let dedup_ms = settings.texthook_dedup_ms.min(10_000);
        let afk_secs = settings.afk_timeout_secs.clamp(10, 3600);
        let font_size = settings.reader_font_size.clamp(12, 48);
        let line_height = settings.reader_line_height.clamp(1.1, 2.8);
        let font_family = settings.reader_font_family.trim().to_owned();
        let font_family = if font_family.is_empty() {
            AppSettings::default().reader_font_family
        } else {
            font_family
        };
        let sync_mode = normalize_sync_mode(&settings.sync_mode);
        let daily_char_goal = settings.daily_char_goal.filter(|&g| g > 0);

        let portable_changed = previous.ui_language != ui_language
            || previous.texthook_ws_url != ws_url
            || previous.texthook_dedup_ms != dedup_ms
            || previous.afk_timeout_secs != afk_secs
            || previous.auto_open_reader != settings.auto_open_reader
            || previous.reader_font_size != font_size
            || (previous.reader_line_height - line_height).abs() > 0.005
            || previous.reader_font_family != font_family
            || previous.daily_char_goal != daily_char_goal;

        let now = Utc::now();
        let mut entries: Vec<(&str, Option<String>)> = vec![
            (
                AppSettings::KEY_WINE_BINARY,
                settings.default_wine_binary.clone(),
            ),
            (
                AppSettings::KEY_WINE_PREFIX,
                settings.default_wine_prefix.clone(),
            ),
            (
                AppSettings::KEY_GLOBAL_ARGS,
                settings.global_launch_args.clone(),
            ),
            (AppSettings::KEY_UI_LANGUAGE, Some(ui_language)),
            (AppSettings::KEY_TEXTHOOK_WS_URL, Some(ws_url)),
            (
                AppSettings::KEY_TEXTHOOK_DEDUP_MS,
                Some(dedup_ms.to_string()),
            ),
            (
                AppSettings::KEY_AFK_TIMEOUT_SECS,
                Some(afk_secs.to_string()),
            ),
            (
                AppSettings::KEY_AUTO_OPEN_READER,
                Some(settings.auto_open_reader.to_string()),
            ),
            (
                AppSettings::KEY_READER_FONT_SIZE,
                Some(font_size.to_string()),
            ),
            (
                AppSettings::KEY_READER_LINE_HEIGHT,
                Some(format!("{line_height:.2}")),
            ),
            (AppSettings::KEY_READER_FONT_FAMILY, Some(font_family)),
            (
                AppSettings::KEY_READER_ALWAYS_ON_TOP,
                Some(settings.reader_always_on_top.to_string()),
            ),
            (
                AppSettings::KEY_ONBOARDING_COMPLETED,
                Some(settings.onboarding_completed.to_string()),
            ),
            (
                AppSettings::KEY_ONBOARDING_VERSION,
                Some(settings.onboarding_version.to_string()),
            ),
            (
                AppSettings::KEY_DAILY_CHAR_GOAL,
                daily_char_goal.map(|g| g.to_string()),
            ),
            (AppSettings::KEY_SYNC_MODE, Some(sync_mode)),
            (
                AppSettings::KEY_SYNC_FOLDER_PATH,
                settings.sync_folder_path.clone(),
            ),
            (
                AppSettings::KEY_SYNC_AUTO_ENABLED,
                Some(settings.sync_auto_enabled.to_string()),
            ),
            (AppSettings::KEY_SYNC_LAST_AT, settings.sync_last_at.clone()),
            (
                AppSettings::KEY_SYNC_GITHUB_USER,
                settings.sync_github_user.clone(),
            ),
            (
                AppSettings::KEY_SYNC_GITHUB_GIST_ID,
                settings.sync_github_gist_id.clone(),
            ),
            (
                AppSettings::KEY_SYNC_GITHUB_CLIENT_ID,
                settings.sync_github_client_id.clone(),
            ),
        ];
        if portable_changed {
            entries.push((
                AppSettings::KEY_PREFERENCES_UPDATED_AT,
                Some(now.to_rfc3339()),
            ));
        }

        let mut tx = self.pool.begin().await?;
        for (key, value) in entries {
            match value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                Some(v) => {
                    sqlx::query(
                        "INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?) \
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                    )
                    .bind(key)
                    .bind(v)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }
                None => {
                    sqlx::query("DELETE FROM app_settings WHERE key = ?")
                        .bind(key)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        tx.commit().await?;
        self.get_settings().await
    }

    // -----------------------------------------------------------------------
    // Portable profile snapshots (backup & multi-device sync)
    // -----------------------------------------------------------------------

    /// Exports ONLY portable data (VNs + tombstones, reading sessions, known words + tombstones,
    /// and portable preferences). Local-only paths, Wine settings, capture/audio config, and
    /// keyring credentials are strictly excluded.
    pub async fn export_portable_snapshot(
        &self,
        device_id: &str,
    ) -> AppResult<PortableProfileSnapshot> {
        let ensured_device = self.ensure_sync_identities().await?;
        let effective_device = if device_id.trim().is_empty() {
            ensured_device
        } else {
            device_id.to_owned()
        };

        let all_vns: Vec<Vn> = sqlx::query_as::<_, Vn>(VN_SELECT)
            .fetch_all(&self.pool)
            .await?;

        let mut vn_id_to_meta: HashMap<i64, (String, String, bool)> = HashMap::new();
        let mut portable_vns: Vec<PortableVn> = Vec::with_capacity(all_vns.len());
        for vn in all_vns {
            let vn_uuid = vn
                .vn_uuid
                .unwrap_or_else(|| format!("legacy-vn-{}", vn.id));
            let key = canonical_vn_key(vn.vndb_id.as_deref(), vn.jiten_deck_id, &vn_uuid);
            let is_deleted = vn.deleted_at.is_some();
            vn_id_to_meta.insert(vn.id, (key.clone(), vn_uuid.clone(), is_deleted));
            portable_vns.push(PortableVn {
                key,
                vn_uuid,
                title: vn.title,
                original_title: vn.original_title,
                reading_status: vn.reading_status,
                jiten_deck_id: vn.jiten_deck_id,
                vndb_id: vn.vndb_id,
                total_chars_jiten: vn.total_chars_jiten,
                difficulty_score: vn.difficulty_score,
                coverage_pct: vn.coverage_pct,
                unique_coverage_pct: vn.unique_coverage_pct,
                cover_remote_url: vn.cover_remote_url,
                notes: vn.notes,
                last_jiten_sync_at: vn.last_jiten_sync_at,
                last_played_at: vn.last_played_at,
                created_at: vn.created_at,
                updated_at: vn.updated_at.unwrap_or(vn.created_at),
                deleted_at: vn.deleted_at,
            });
        }
        portable_vns.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.vn_uuid.cmp(&b.vn_uuid)));

        let raw_sessions: Vec<ReadingSession> =
            sqlx::query_as::<_, ReadingSession>("SELECT * FROM reading_sessions ORDER BY started_at ASC")
                .fetch_all(&self.pool)
                .await?;
        let mut portable_sessions: Vec<PortableSession> = Vec::with_capacity(raw_sessions.len());
        for s in raw_sessions {
            let Some((vn_key, vn_uuid, is_deleted)) = vn_id_to_meta.get(&s.vn_id) else {
                continue;
            };
            if *is_deleted {
                continue;
            }
            portable_sessions.push(PortableSession {
                session_id: s
                    .session_uuid
                    .unwrap_or_else(|| format!("legacy-session-{}", s.id)),
                vn_key: vn_key.clone(),
                vn_uuid: vn_uuid.clone(),
                device_id: s.device_id.unwrap_or_else(|| effective_device.clone()),
                started_at: s.started_at,
                ended_at: s.ended_at,
                chars_read: s.chars_read,
                active_seconds: s.active_seconds,
                lines_read: s.lines_read,
            });
        }
        portable_sessions.sort_by(|a, b| {
            a.started_at
                .cmp(&b.started_at)
                .then_with(|| a.session_id.cmp(&b.session_id))
        });

        let raw_words: Vec<KnownWordRawRow> = sqlx::query_as(
            "SELECT lemma, reading, state, source, updated_at, deleted_at FROM known_words \
             ORDER BY lemma ASC, reading ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        let portable_words: Vec<PortableKnownWord> = raw_words
            .into_iter()
            .map(|w| PortableKnownWord {
                lemma: w.lemma,
                reading: w.reading,
                state: w.state,
                source: w.source,
                updated_at: parse_db_timestamp(&w.updated_at),
                deleted_at: w.deleted_at.as_deref().map(parse_db_timestamp),
            })
            .collect();

        let settings = self.get_settings().await?;
        let prefs_updated_at = self
            .get_setting(AppSettings::KEY_PREFERENCES_UPDATED_AT)
            .await?
            .as_deref()
            .map(parse_db_timestamp)
            .unwrap_or_else(Utc::now);
        let revision = self
            .get_setting(AppSettings::KEY_SYNC_REVISION)
            .await?
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);

        Ok(PortableProfileSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            revision,
            exported_at: Utc::now(),
            device_id: effective_device,
            vns: portable_vns,
            sessions: portable_sessions,
            known_words: portable_words,
            preferences: PortablePreferences {
                updated_at: prefs_updated_at,
                ui_language: settings.ui_language,
                theme: "dark".to_owned(),
                reader_font_size: settings.reader_font_size,
                reader_line_height: settings.reader_line_height,
                reader_font_family: settings.reader_font_family,
                afk_timeout_secs: settings.afk_timeout_secs,
                texthook_ws_url: settings.texthook_ws_url,
                texthook_dedup_ms: settings.texthook_dedup_ms,
                auto_open_reader: settings.auto_open_reader,
                daily_char_goal: settings.daily_char_goal,
            },
        })
    }

    /// Applies a validated [`PortableProfileSnapshot`] into SQLite atomically while preserving
    /// every device-local binding (`exe_path`, `launch_args`, `wine_prefix`, `wine_binary`,
    /// `cover_local_path`, and Linux Wine/global launch preferences).
    pub async fn apply_portable_snapshot(
        &self,
        snapshot: &PortableProfileSnapshot,
        replace_mode: bool,
    ) -> AppResult<SnapshotApplyStats> {
        snapshot.validate()?;
        let _ = self.ensure_sync_identities().await?;

        let mut tx = self.pool.begin().await?;
        let existing_vns: Vec<Vn> = sqlx::query_as::<_, Vn>(VN_SELECT)
            .fetch_all(&mut *tx)
            .await?;

        // Snapshot local device fields keyed by uuid/vndb/jiten so even Replace mode keeps
        // local executable paths on matching VNs without forcing re-linking.
        let mut local_by_uuid: HashMap<String, (i64, LocalDeviceVnFields)> = HashMap::new();
        let mut local_by_vndb: HashMap<String, (i64, LocalDeviceVnFields)> = HashMap::new();
        let mut local_by_jiten: HashMap<i64, (i64, LocalDeviceVnFields)> = HashMap::new();

        for ev in &existing_vns {
            let fields = LocalDeviceVnFields {
                steam_app_id: ev.steam_app_id,
                architecture: ev.architecture.clone(),
                auto_hook: ev.auto_hook,
                exe_path: ev.exe_path.clone(),
                launch_args: ev.launch_args.clone(),
                wine_prefix: ev.wine_prefix.clone(),
                wine_binary: ev.wine_binary.clone(),
                cover_local_path: ev.cover_local_path.clone(),
            };
            if let Some(u) = ev.vn_uuid.as_ref().filter(|s| !s.is_empty()) {
                local_by_uuid.insert(u.clone(), (ev.id, fields.clone()));
            }
            if let Some(v) = ev
                .vndb_id
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
            {
                local_by_vndb.insert(v, (ev.id, fields.clone()));
            }
            if let Some(j) = ev.jiten_deck_id {
                local_by_jiten.insert(j, (ev.id, fields));
            }
        }

        if replace_mode {
            sqlx::query("DELETE FROM text_lines").execute(&mut *tx).await?;
            sqlx::query("DELETE FROM reading_sessions")
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM vns").execute(&mut *tx).await?;
            sqlx::query("DELETE FROM known_words")
                .execute(&mut *tx)
                .await?;
        }

        let mut key_to_local_id: HashMap<String, i64> = HashMap::new();
        let mut uuid_to_local_id: HashMap<String, i64> = HashMap::new();
        let mut active_local_ids: BTreeSet<i64> = BTreeSet::new();
        let mut stats = SnapshotApplyStats::default();

        for pvn in &snapshot.vns {
            let vndb_norm = pvn
                .vndb_id
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            let matched = local_by_uuid
                .get(&pvn.vn_uuid)
                .or_else(|| vndb_norm.as_ref().and_then(|v| local_by_vndb.get(v)))
                .or_else(|| pvn.jiten_deck_id.and_then(|j| local_by_jiten.get(&j)))
                .cloned();

            let status = normalize_reading_status(Some(&pvn.reading_status));
            let local_id = if !replace_mode {
                if let Some((existing_id, _)) = matched {
                    // Release jiten_deck_id on any other tombstoned row if needed to prevent UNIQUE clash.
                    if let Some(deck_id) = pvn.jiten_deck_id {
                        sqlx::query(
                            "UPDATE vns SET jiten_deck_id = NULL WHERE jiten_deck_id = ? AND id != ? AND deleted_at IS NOT NULL",
                        )
                        .bind(deck_id)
                        .bind(existing_id)
                        .execute(&mut *tx)
                        .await?;
                    }
                    sqlx::query(
                        "UPDATE vns SET \
                           vn_uuid = ?1, title = ?2, original_title = ?3, reading_status = ?4, \
                           jiten_deck_id = ?5, vndb_id = ?6, total_chars_jiten = ?7, \
                           difficulty_score = ?8, coverage_pct = ?9, unique_coverage_pct = ?10, \
                           cover_remote_url = ?11, notes = ?12, last_jiten_sync_at = ?13, \
                           last_played_at = ?14, created_at = ?15, updated_at = ?16, deleted_at = ?17 \
                         WHERE id = ?18",
                    )
                    .bind(&pvn.vn_uuid)
                    .bind(&pvn.title)
                    .bind(&pvn.original_title)
                    .bind(&status)
                    .bind(pvn.jiten_deck_id)
                    .bind(&pvn.vndb_id)
                    .bind(pvn.total_chars_jiten)
                    .bind(pvn.difficulty_score)
                    .bind(pvn.coverage_pct)
                    .bind(pvn.unique_coverage_pct)
                    .bind(&pvn.cover_remote_url)
                    .bind(&pvn.notes)
                    .bind(pvn.last_jiten_sync_at)
                    .bind(pvn.last_played_at)
                    .bind(pvn.created_at)
                    .bind(pvn.updated_at)
                    .bind(pvn.deleted_at)
                    .bind(existing_id)
                    .execute(&mut *tx)
                    .await?;

                    if pvn.deleted_at.is_some() {
                        sqlx::query("DELETE FROM text_lines WHERE vn_id = ?")
                            .bind(existing_id)
                            .execute(&mut *tx)
                            .await?;
                        sqlx::query("DELETE FROM reading_sessions WHERE vn_id = ?")
                            .bind(existing_id)
                            .execute(&mut *tx)
                            .await?;
                    }
                    existing_id
                } else {
                    sqlx::query(
                        "INSERT INTO vns (vn_uuid, title, original_title, reading_status, exe_path, \
                         jiten_deck_id, vndb_id, total_chars_jiten, difficulty_score, coverage_pct, \
                         unique_coverage_pct, cover_remote_url, notes, last_jiten_sync_at, \
                         last_played_at, created_at, updated_at, deleted_at) \
                         VALUES (?, ?, ?, ?, '', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(&pvn.vn_uuid)
                    .bind(&pvn.title)
                    .bind(&pvn.original_title)
                    .bind(&status)
                    .bind(pvn.jiten_deck_id)
                    .bind(&pvn.vndb_id)
                    .bind(pvn.total_chars_jiten)
                    .bind(pvn.difficulty_score)
                    .bind(pvn.coverage_pct)
                    .bind(pvn.unique_coverage_pct)
                    .bind(&pvn.cover_remote_url)
                    .bind(&pvn.notes)
                    .bind(pvn.last_jiten_sync_at)
                    .bind(pvn.last_played_at)
                    .bind(pvn.created_at)
                    .bind(pvn.updated_at)
                    .bind(pvn.deleted_at)
                    .execute(&mut *tx)
                    .await?
                    .last_insert_rowid()
                }
            } else {
                let local_fields = matched.map(|(_, f)| f);
                sqlx::query(
                    "INSERT INTO vns (vn_uuid, title, original_title, reading_status, exe_path, \
                     steam_app_id, architecture, auto_hook, launch_args, wine_prefix, wine_binary, cover_local_path, \
                     jiten_deck_id, vndb_id, total_chars_jiten, difficulty_score, coverage_pct, \
                     unique_coverage_pct, cover_remote_url, notes, last_jiten_sync_at, \
                     last_played_at, created_at, updated_at, deleted_at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&pvn.vn_uuid)
                .bind(&pvn.title)
                .bind(&pvn.original_title)
                .bind(&status)
                .bind(
                    local_fields
                        .as_ref()
                        .map(|f| f.exe_path.as_str())
                        .unwrap_or(""),
                )
                .bind(local_fields.as_ref().and_then(|f|f.steam_app_id))
                .bind(local_fields.as_ref().map_or("unknown",|f|f.architecture.as_str()))
                .bind(local_fields.as_ref().is_none_or(|f|f.auto_hook))
                .bind(local_fields.as_ref().and_then(|f| f.launch_args.as_deref()))
                .bind(local_fields.as_ref().and_then(|f| f.wine_prefix.as_deref()))
                .bind(local_fields.as_ref().and_then(|f| f.wine_binary.as_deref()))
                .bind(
                    local_fields
                        .as_ref()
                        .and_then(|f| f.cover_local_path.as_deref()),
                )
                .bind(pvn.jiten_deck_id)
                .bind(&pvn.vndb_id)
                .bind(pvn.total_chars_jiten)
                .bind(pvn.difficulty_score)
                .bind(pvn.coverage_pct)
                .bind(pvn.unique_coverage_pct)
                .bind(&pvn.cover_remote_url)
                .bind(&pvn.notes)
                .bind(pvn.last_jiten_sync_at)
                .bind(pvn.last_played_at)
                .bind(pvn.created_at)
                .bind(pvn.updated_at)
                .bind(pvn.deleted_at)
                .execute(&mut *tx)
                .await?
                .last_insert_rowid()
            };

            key_to_local_id.insert(pvn.key.clone(), local_id);
            key_to_local_id.insert(pvn.canonical_key(), local_id);
            uuid_to_local_id.insert(pvn.vn_uuid.clone(), local_id);
            if pvn.deleted_at.is_none() {
                active_local_ids.insert(local_id);
            }
            stats.vns_applied += 1;
        }

        // Upsert reading sessions by immutable `session_uuid`.
        for ps in &snapshot.sessions {
            let Some(&vn_id) = key_to_local_id
                .get(&ps.vn_key)
                .or_else(|| uuid_to_local_id.get(&ps.vn_uuid))
            else {
                continue;
            };
            if !active_local_ids.contains(&vn_id) {
                continue;
            }
            sqlx::query(
                "INSERT INTO reading_sessions \
                   (vn_id, session_uuid, device_id, started_at, ended_at, active_seconds, chars_read, lines_read) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT(session_uuid) WHERE session_uuid IS NOT NULL DO UPDATE SET \
                   vn_id = excluded.vn_id, \
                   ended_at = COALESCE(MAX(reading_sessions.ended_at, excluded.ended_at), excluded.ended_at, reading_sessions.ended_at), \
                   active_seconds = MAX(reading_sessions.active_seconds, excluded.active_seconds), \
                   chars_read = MAX(reading_sessions.chars_read, excluded.chars_read), \
                   lines_read = MAX(reading_sessions.lines_read, excluded.lines_read)",
            )
            .bind(vn_id)
            .bind(&ps.session_id)
            .bind(&ps.device_id)
            .bind(ps.started_at)
            .bind(ps.ended_at)
            .bind(ps.active_seconds.max(0))
            .bind(ps.chars_read.max(0))
            .bind(ps.lines_read.max(0))
            .execute(&mut *tx)
            .await?;
            stats.sessions_applied += 1;
        }

        // Upsert known words (including tombstones).
        for w in &snapshot.known_words {
            sqlx::query(
                "INSERT INTO known_words (lemma, reading, state, source, updated_at, deleted_at) \
                 VALUES (?, ?, ?, ?, ?, ?) \
                 ON CONFLICT(lemma, reading) DO UPDATE SET \
                   state = excluded.state, \
                   source = excluded.source, \
                   updated_at = excluded.updated_at, \
                   deleted_at = excluded.deleted_at",
            )
            .bind(&w.lemma)
            .bind(&w.reading)
            .bind(&w.state)
            .bind(&w.source)
            .bind(w.updated_at.to_rfc3339())
            .bind(w.deleted_at.map(|d| d.to_rfc3339()))
            .execute(&mut *tx)
            .await?;
            stats.known_words_applied += 1;
        }

        // Apply portable preferences ONLY (never touches local Wine/runner/global args).
        let p = &snapshot.preferences;
        let now = Utc::now();
        let pref_entries: [(&str, Option<String>); 11] = [
            (
                AppSettings::KEY_UI_LANGUAGE,
                Some(normalize_ui_language(&p.ui_language)),
            ),
            (
                AppSettings::KEY_READER_FONT_SIZE,
                Some(p.reader_font_size.clamp(12, 48).to_string()),
            ),
            (
                AppSettings::KEY_READER_LINE_HEIGHT,
                Some(format!("{:.2}", p.reader_line_height.clamp(1.1, 2.8))),
            ),
            (
                AppSettings::KEY_READER_FONT_FAMILY,
                Some(if p.reader_font_family.trim().is_empty() {
                    AppSettings::default().reader_font_family
                } else {
                    p.reader_font_family.trim().to_owned()
                }),
            ),
            (
                AppSettings::KEY_AFK_TIMEOUT_SECS,
                Some(p.afk_timeout_secs.clamp(10, 3600).to_string()),
            ),
            (
                AppSettings::KEY_TEXTHOOK_WS_URL,
                Some(if p.texthook_ws_url.trim().is_empty() {
                    AppSettings::default().texthook_ws_url
                } else {
                    p.texthook_ws_url.trim().to_owned()
                }),
            ),
            (
                AppSettings::KEY_TEXTHOOK_DEDUP_MS,
                Some(p.texthook_dedup_ms.min(10_000).to_string()),
            ),
            (
                AppSettings::KEY_AUTO_OPEN_READER,
                Some(p.auto_open_reader.to_string()),
            ),
            (
                AppSettings::KEY_DAILY_CHAR_GOAL,
                p.daily_char_goal.filter(|&g| g > 0).map(|g| g.to_string()),
            ),
            (
                AppSettings::KEY_PREFERENCES_UPDATED_AT,
                Some(p.updated_at.to_rfc3339()),
            ),
            (
                AppSettings::KEY_SYNC_REVISION,
                Some(snapshot.revision.to_string()),
            ),
        ];

        for (key, value) in pref_entries {
            match value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                Some(v) => {
                    sqlx::query(
                        "INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?) \
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                    )
                    .bind(key)
                    .bind(v)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }
                None => {
                    sqlx::query("DELETE FROM app_settings WHERE key = ?")
                        .bind(key)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }

        tx.commit().await?;
        Ok(stats)
    }
}

fn parse_db_timestamp(raw: &str) -> DateTime<Utc> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return dt.with_timezone(&Utc);
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S%.f") {
        return naive.and_utc();
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
        return naive.and_utc();
    }
    DateTime::<Utc>::UNIX_EPOCH
}

fn compute_cph(chars: i64, active_seconds: i64) -> f64 {
    if active_seconds <= 0 || chars <= 0 {
        0.0
    } else {
        (chars as f64) * 3600.0 / (active_seconds as f64)
    }
}

/// Computes `(current_streak_days, longest_streak_days)` from the set of local dates
/// that have reading activity (`chars_read > 0`).
fn compute_streaks(active_days: &BTreeSet<NaiveDate>, today: NaiveDate) -> (u32, u32) {
    if active_days.is_empty() {
        return (0, 0);
    }

    let mut longest = 0u32;
    let mut run = 0u32;
    let mut prev: Option<NaiveDate> = None;
    for &day in active_days {
        if prev.is_some_and(|p| day == p + Duration::days(1)) {
            run += 1;
        } else {
            run = 1;
        }
        longest = longest.max(run);
        prev = Some(day);
    }

    // Current streak stays alive if today OR yesterday has reading activity.
    let anchor = if active_days.contains(&today) {
        Some(today)
    } else {
        let yesterday = today - Duration::days(1);
        active_days.contains(&yesterday).then_some(yesterday)
    };

    let mut current = 0u32;
    if let Some(mut cursor) = anchor {
        while active_days.contains(&cursor) {
            current += 1;
            cursor -= Duration::days(1);
        }
    }

    (current, longest)
}

fn normalize_ui_language(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "es" => "es".to_owned(),
        "ja" => "ja".to_owned(),
        _ => "en".to_owned(),
    }
}

fn escape_like(term: &str) -> String {
    let mut out = String::with_capacity(term.len());
    for c in term.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn map_unique_violation(err: sqlx::Error) -> AppError {
    match &err {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::Conflict(
            "Ese deck de Jiten ya está vinculado a otra VN de la biblioteca".into(),
        ),
        _ => AppError::Database(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;
    use crate::db::models::VnSort;
    use chrono::TimeZone;

    async fn repo() -> Repository {
        Repository::new(connect_in_memory().await.expect("in-memory db"))
    }

    fn input(title: &str, deck: Option<i64>) -> VnInput {
        VnInput {
            title: title.into(),
            exe_path: format!("/games/{title}/game.exe"),
            jiten_deck_id: deck,
            ..Default::default()
        }
    }

    async fn seed_with_meta(
        repo: &Repository,
        title: &str,
        deck: i64,
        difficulty: f64,
        coverage: f64,
    ) -> Vn {
        let vn = repo.create_vn(&input(title, Some(deck))).await.unwrap();
        repo.apply_jiten_metadata(
            vn.id,
            &JitenMetadata {
                deck_id: deck,
                difficulty: Some(difficulty),
                coverage: Some(coverage),
                unique_coverage: Some(coverage - 10.0),
                total_chars: Some(100_000),
                ..Default::default()
            },
            Utc::now(),
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn migrations_create_all_tables() {
        let repo = repo().await;
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '\\_%' ESCAPE '\\' \
             AND name NOT LIKE 'sqlite%' ORDER BY name",
        )
        .fetch_all(repo.pool())
        .await
        .unwrap();
        assert_eq!(
            tables,
            [
                "app_settings",
                "dict_entries",
                "dict_lookup_index",
                "dict_sources",
                "jiten_frequencies",
                "known_words",
                "reading_sessions",
                "text_lines",
                "vns"
            ]
        );
        let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(repo.pool())
            .await
            .unwrap();
        assert_eq!(fk, 1);
    }

    #[tokio::test]
    async fn crud_roundtrip() {
        let repo = repo().await;
        let created = repo.create_vn(&input("Sakura no Uta", None)).await.unwrap();
        assert_eq!(created.title, "Sakura no Uta");
        assert_eq!(created.total_active_seconds, 0);

        let mut edit = input("サクラノ詩", Some(42));
        edit.launch_args = Some("-windowed".into());
        let updated = repo.update_vn(created.id, &edit).await.unwrap();
        assert_eq!(updated.title, "サクラノ詩");
        assert_eq!(updated.jiten_deck_id, Some(42));
        assert_eq!(updated.launch_args.as_deref(), Some("-windowed"));

        repo.set_cover_path(created.id, Some("/covers/1.jpg"))
            .await
            .unwrap();
        assert_eq!(
            repo.require_vn(created.id)
                .await
                .unwrap()
                .cover_local_path
                .as_deref(),
            Some("/covers/1.jpg")
        );

        repo.delete_vn(created.id).await.unwrap();
        assert!(repo.get_vn(created.id).await.unwrap().is_none());
        assert!(matches!(
            repo.delete_vn(created.id).await,
            Err(AppError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn duplicate_jiten_deck_is_a_conflict() {
        let repo = repo().await;
        repo.create_vn(&input("A", Some(7))).await.unwrap();
        let err = repo.create_vn(&input("B", Some(7))).await.unwrap_err();
        assert!(matches!(err, AppError::Conflict(_)));
    }

    #[tokio::test]
    async fn changing_deck_invalidates_cached_metadata() {
        let repo = repo().await;
        let vn = seed_with_meta(&repo, "A", 1, 2.5, 80.0).await;
        let same = repo.update_vn(vn.id, &input("A2", Some(1))).await.unwrap();
        assert_eq!(same.coverage_pct, Some(80.0));
        let changed = repo.update_vn(vn.id, &input("A2", Some(2))).await.unwrap();
        assert_eq!(changed.coverage_pct, None);
        assert_eq!(changed.difficulty_score, None);
        assert_eq!(changed.last_jiten_sync_at, None);
    }

    #[tokio::test]
    async fn filters_and_sorting() {
        let repo = repo().await;
        seed_with_meta(&repo, "Easy Neko", 1, 1.2, 95.0).await;
        seed_with_meta(&repo, "Mid Story", 2, 2.8, 85.0).await;
        seed_with_meta(&repo, "Hard Kanji", 3, 4.5, 70.0).await;
        repo.create_vn(&input("Unlinked", None)).await.unwrap();

        let titles = |v: Vec<Vn>| v.into_iter().map(|v| v.title).collect::<Vec<_>>();

        let by_cov = repo.list_vns(&VnFilter::default()).await.unwrap();
        assert_eq!(
            titles(by_cov),
            ["Easy Neko", "Mid Story", "Hard Kanji", "Unlinked"]
        );

        let by_diff_desc = repo
            .list_vns(&VnFilter {
                sort: VnSort::DifficultyDesc,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            titles(by_diff_desc),
            ["Hard Kanji", "Mid Story", "Easy Neko", "Unlinked"]
        );

        let by_title = repo
            .list_vns(&VnFilter {
                sort: VnSort::Title,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            titles(by_title),
            ["Easy Neko", "Hard Kanji", "Mid Story", "Unlinked"]
        );

        let ranged = repo
            .list_vns(&VnFilter {
                min_difficulty: Some(2.0),
                max_difficulty: Some(5.0),
                min_coverage: Some(80.0),
                sort: VnSort::DifficultyAsc,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(titles(ranged), ["Mid Story"]);

        let searched = repo
            .list_vns(&VnFilter {
                search: Some("neko".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(titles(searched), ["Easy Neko"]);

        // LIKE wildcards in user input are treated literally.
        let literal = repo
            .list_vns(&VnFilter {
                search: Some("%".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(literal.is_empty());
    }

    #[tokio::test]
    async fn sessions_track_time_and_cascade() {
        let repo = repo().await;
        let vn = repo.create_vn(&input("A", None)).await.unwrap();
        let start = Utc::now() - Duration::minutes(30);
        let session = repo.start_session(vn.id, start).await.unwrap();
        assert!(session.ended_at.is_none());
        assert!(repo
            .require_vn(vn.id)
            .await
            .unwrap()
            .last_played_at
            .is_some());

        let ended = repo
            .end_session(session.id, start + Duration::seconds(1800))
            .await
            .unwrap();
        assert_eq!(ended.active_seconds, 1800);
        assert_eq!(
            repo.require_vn(vn.id).await.unwrap().total_active_seconds,
            1800
        );

        repo.start_session(vn.id, Utc::now()).await.unwrap();
        assert_eq!(repo.close_dangling_sessions().await.unwrap(), 1);
        assert_eq!(repo.sessions_for_vn(vn.id).await.unwrap().len(), 2);

        let last_played = repo
            .list_vns(&VnFilter {
                sort: VnSort::LastPlayed,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(last_played[0].id, vn.id);

        repo.delete_vn(vn.id).await.unwrap();
        let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM reading_sessions")
            .fetch_one(repo.pool())
            .await
            .unwrap();
        assert_eq!(remaining, 0);
    }

    #[tokio::test]
    async fn mining_settings_roundtrip_and_validation() {
        let repo = repo().await;
        let mut cfg = repo.mining_settings().await.unwrap();
        assert_eq!(cfg.audio_buffer_secs, 30);
        assert!(!cfg.monitor && !cfg.fallback);
        cfg.model = "Japanese".into();
        cfg.fields.word = "Expression".into();
        cfg.channels = 2;
        repo.save_mining(&cfg).await.unwrap();
        cfg.fields.picture = "Expression".into();
        assert!(repo.save_mining(&cfg).await.is_err());
        let saved = repo.mining_settings().await.unwrap();
        assert_eq!(saved.model, "Japanese");
        assert_eq!(saved.channels, 2);
        assert!(saved.fields.picture.is_empty());
    }

    #[tokio::test]
    async fn text_lines_insert_list_and_delete_updates_session() {
        let repo = repo().await;
        let vn = repo.create_vn(&input("Steins;Gate", None)).await.unwrap();
        let t0 = Utc.with_ymd_and_hms(2026, 12, 20, 12, 0, 0).unwrap();
        let session = repo.start_session(vn.id, t0).await.unwrap();

        let l1 = repo
            .insert_text_line(session.id, vn.id, "一行目", 3, t0, 0)
            .await
            .unwrap();
        let l2 = repo
            .insert_text_line(
                session.id,
                vn.id,
                "ゴミデータ",
                5,
                t0 + Duration::seconds(10),
                10,
            )
            .await
            .unwrap();
        let l3 = repo
            .insert_text_line(
                session.id,
                vn.id,
                "三行目",
                3,
                t0 + Duration::seconds(20),
                20,
            )
            .await
            .unwrap();

        assert_eq!(
            repo.mining_line(l1.id).await.unwrap().1,
            Some(l2.captured_at)
        );
        assert_eq!(repo.mining_line(l3.id).await.unwrap().1, None);
        let recent = repo.list_recent_lines(Some(vn.id), 2).await.unwrap();
        assert_eq!(
            recent.iter().map(|l| l.id).collect::<Vec<_>>(),
            [l2.id, l3.id]
        );

        let s_before = repo.get_session(session.id).await.unwrap().unwrap();
        assert_eq!(s_before.chars_read, 11);
        assert_eq!(s_before.lines_read, 3);
        assert_eq!(s_before.active_seconds, 20);

        // Deleting garbage line subtracts its characters and line count.
        let deleted = repo.delete_text_line(l2.id).await.unwrap();
        assert_eq!(deleted.id, l2.id);

        let s_after = repo.get_session(session.id).await.unwrap().unwrap();
        assert_eq!(s_after.chars_read, 6);
        assert_eq!(s_after.lines_read, 2);

        // Ending a session with hooked lines preserves AFK-tracked active_seconds instead of wall clock.
        let ended = repo
            .end_session(session.id, t0 + Duration::hours(3))
            .await
            .unwrap();
        assert_eq!(ended.active_seconds, 20);
        assert_eq!(
            repo.list_recent_lines(Some(vn.id), 10).await.unwrap().len(),
            2
        );
        assert_eq!(l1.content, "一行目");
    }

    #[tokio::test]
    async fn stats_overview_computes_streaks_heatmap_and_vn_progress() {
        let repo = repo().await;
        let vn1 = seed_with_meta(&repo, "Nekopara", 10, 1.5, 90.0).await; // total_chars_jiten = 100_000
        let vn2 = seed_with_meta(&repo, "Steins;Gate", 20, 3.2, 80.0).await; // total_chars_jiten = 100_000

        let utc = FixedOffset::east_opt(0).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();

        // Helper to insert a completed session on a specific date.
        async fn add_session(
            repo: &Repository,
            vn_id: i64,
            date: NaiveDate,
            chars: i64,
            active_secs: i64,
        ) {
            let dt = Utc.from_utc_datetime(&date.and_hms_opt(15, 0, 0).unwrap());
            let s = repo.start_session(vn_id, dt).await.unwrap();
            repo.insert_text_line(s.id, vn_id, "テスト", chars, dt, active_secs)
                .await
                .unwrap();
            repo.end_session_with_telemetry(
                s.id,
                dt + Duration::seconds(active_secs),
                Some(active_secs),
            )
            .await
            .unwrap();
        }

        // Historical 4-day streak (Dec 10..=13).
        for day in 10..=13 {
            let d = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
            add_session(&repo, vn1.id, d, 5_000, 1800).await; // 10,000 CPH
        }

        // Current 2-day streak (Dec 25 & Dec 26) across two VNs.
        add_session(
            &repo,
            vn1.id,
            NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(),
            5_000,
            1800,
        )
        .await;
        add_session(
            &repo,
            vn2.id,
            NaiveDate::from_ymd_opt(2026, 12, 26).unwrap(),
            10_000,
            3600,
        )
        .await;

        // Session older than 365 days should still count in totals/longest streak, but NOT in 365-day heatmap.
        add_session(
            &repo,
            vn1.id,
            NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(),
            5_000,
            1800,
        )
        .await;

        let stats = repo.get_stats_overview_at(utc, today).await.unwrap();
        assert_eq!(stats.summary.total_chars, 40_000);
        assert_eq!(stats.summary.total_active_seconds, 14_400); // 4 hours
        assert!((stats.summary.average_cph - 10_000.0).abs() < 1e-6);
        assert_eq!(stats.summary.longest_streak_days, 4);
        assert_eq!(stats.summary.current_streak_days, 2);
        assert_eq!(stats.summary.active_days, 7);

        // Heatmap has only the 6 days inside the last 365 days.
        assert_eq!(stats.daily.len(), 6);
        assert_eq!(stats.daily.first().unwrap().date, "2026-12-10");
        assert_eq!(stats.daily.last().unwrap().date, "2026-12-26");

        // Per-VN progress: vn1 has 30,000 / 100,000 (30%, 7.0h left at 10k CPH).
        let p1 = stats
            .vn_progress
            .iter()
            .find(|p| p.vn_id == vn1.id)
            .unwrap();
        assert_eq!(p1.chars_read, 30_000);
        assert!((p1.progress_pct.unwrap() - 30.0).abs() < 1e-6);
        assert!((p1.average_cph - 10_000.0).abs() < 1e-6);
        assert!((p1.estimated_remaining_hours.unwrap() - 7.0).abs() < 1e-6);

        // vn2 has 10,000 / 100,000 (10%, 9.0h left at 10k CPH).
        let p2 = stats
            .vn_progress
            .iter()
            .find(|p| p.vn_id == vn2.id)
            .unwrap();
        assert_eq!(p2.chars_read, 10_000);
        assert!((p2.progress_pct.unwrap() - 10.0).abs() < 1e-6);
        assert!((p2.estimated_remaining_hours.unwrap() - 9.0).abs() < 1e-6);

        // If today is Dec 27 (yesterday Dec 26 had reading), current streak is still 2.
        let tomorrow = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        assert_eq!(
            repo.get_stats_overview_at(utc, tomorrow)
                .await
                .unwrap()
                .summary
                .current_streak_days,
            2
        );
        // If today is Dec 28 (gap of 1 full day), current streak resets to 0.
        let after_gap = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        assert_eq!(
            repo.get_stats_overview_at(utc, after_gap)
                .await
                .unwrap()
                .summary
                .current_streak_days,
            0
        );
    }

    #[tokio::test]
    async fn settings_roundtrip() {
        let repo = repo().await;
        assert_eq!(repo.get_settings().await.unwrap(), AppSettings::default());
        let saved = repo
            .save_settings(&AppSettings {
                default_wine_binary: Some(" umu-run ".into()),
                default_wine_prefix: Some("".into()),
                global_launch_args: None,
                ui_language: "ja".into(),
                texthook_ws_url: "ws://127.0.0.1:6677".into(),
                texthook_dedup_ms: 350,
                afk_timeout_secs: 90,
                auto_open_reader: false,
                reader_font_size: 24,
                reader_line_height: 1.85,
                reader_font_family: "serif".into(),
                reader_always_on_top: true,
                onboarding_completed: true,
                onboarding_version: 1,
                daily_char_goal: Some(15_000),
                sync_mode: "folder".into(),
                sync_folder_path: Some("/tmp/sync".into()),
                sync_auto_enabled: true,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(saved.default_wine_binary.as_deref(), Some("umu-run"));
        assert_eq!(saved.default_wine_prefix, None);
        assert_eq!(saved.ui_language, "ja");
        assert_eq!(saved.texthook_ws_url, "ws://127.0.0.1:6677");
        assert_eq!(saved.texthook_dedup_ms, 350);
        assert_eq!(saved.afk_timeout_secs, 90);
        assert!(!saved.auto_open_reader);
        assert_eq!(saved.reader_font_size, 24);
        assert!((saved.reader_line_height - 1.85).abs() < 1e-2);
        assert_eq!(saved.reader_font_family, "serif");
        assert!(saved.reader_always_on_top);
    }

    #[test]
    fn input_normalization() {
        let ok = VnInput {
            title: "  Title ".into(),
            exe_path: " /a.exe ".into(),
            wine_prefix: Some("  ".into()),
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(ok.title, "Title");
        assert_eq!(ok.wine_prefix, None);
        assert!(VnInput::default().normalized().is_err());
    }
}
