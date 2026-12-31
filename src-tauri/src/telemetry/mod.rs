//! Kyon (`kyon-telemetry`) tracks reading activity and speed.
//! Telemetry coordinator: bridges [`TelemetryEngine`], SQLite persistence and Tauri events.

pub mod engine;

use std::sync::{Mutex, PoisonError};

use chrono::{DateTime, Utc};
use tauri::{AppHandle, Emitter};

use crate::db::Repository;
use crate::error::AppResult;
use crate::events::{
    ReaderLineEvent, TelemetrySnapshot, TelemetrySource, READER_LINE_RECEIVED, TELEMETRY_UPDATED,
};
use crate::texthook::CleanedLine;

pub use engine::TelemetryEngine;

pub struct TelemetryCoordinator {
    engine: Mutex<TelemetryEngine>,
}

impl TelemetryCoordinator {
    pub fn new(afk_timeout_secs: u64) -> Self {
        Self { engine: Mutex::new(TelemetryEngine::new(afk_timeout_secs)) }
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        self.with(|e| e.snapshot())
    }

    pub fn set_afk_timeout_secs(&self, secs: u64) -> TelemetrySnapshot {
        self.with(|e| {
            e.set_afk_timeout_secs(secs);
            e.snapshot()
        })
    }

    /// Binds telemetry to a session started by the launcher. If a manual session was open,
    /// closes that manual session in SQLite first.
    pub async fn bind_launcher_session(
        &self,
        repo: &Repository,
        vn_id: i64,
        session_id: i64,
    ) -> AppResult<TelemetrySnapshot> {
        self.close_manual_session_if_any(repo).await?;
        let existing = repo.get_session(session_id).await?;
        let (chars, lines, active) = existing
            .map(|s| (s.chars_read, s.lines_read, s.active_seconds))
            .unwrap_or((0, 0, 0));

        let snap = self.with(|e| {
            e.bind(vn_id, session_id, TelemetrySource::Launcher, chars, lines, active);
            e.snapshot()
        });
        Ok(snap)
    }

    /// Manually binds the reader to any library VN (or unbinds when `vn_id` is `None`).
    /// If the chosen VN is already running via launcher, reuses its active session.
    pub async fn bind_manual_or_running(
        &self,
        repo: &Repository,
        vn_id: Option<i64>,
        running_session_id: Option<i64>,
    ) -> AppResult<TelemetrySnapshot> {
        // Avoid cycling a session if we are already bound to this exact target.
        let current = self.snapshot();
        if let Some(target_vn) = vn_id {
            if current.vn_id == Some(target_vn)
                && current.session_id.is_some()
                && (running_session_id.is_none() || current.session_id == running_session_id)
            {
                return Ok(current);
            }
        }

        self.close_manual_session_if_any(repo).await?;

        let Some(target_vn) = vn_id else {
            return Ok(self.with(|e| {
                e.unbind();
                e.snapshot()
            }));
        };

        // Ensure VN exists before opening a session.
        repo.require_vn(target_vn).await?;

        if let Some(sid) = running_session_id {
            let existing = repo.get_session(sid).await?;
            let (chars, lines, active) = existing
                .map(|s| (s.chars_read, s.lines_read, s.active_seconds))
                .unwrap_or((0, 0, 0));
            return Ok(self.with(|e| {
                e.bind(target_vn, sid, TelemetrySource::Launcher, chars, lines, active);
                e.snapshot()
            }));
        }

        let session = repo.start_session(target_vn, Utc::now()).await?;
        Ok(self.with(|e| {
            e.bind(target_vn, session.id, TelemetrySource::Manual, 0, 0, 0);
            e.snapshot()
        }))
    }

    /// Called when a launcher-owned process finishes. Returns the AFK-tracked active seconds
    /// if any hooked lines were recorded for that session, and unbinds (or switches to another
    /// still-running VN).
    pub async fn finish_launcher_session(
        &self,
        repo: &Repository,
        ended_session_id: i64,
        fallback_running: Option<(i64, i64)>,
    ) -> AppResult<(Option<i64>, Option<TelemetrySnapshot>)> {
        let tracked_active = self.with(|e| {
            if e.session_id() == Some(ended_session_id) && e.lines_read() > 0 {
                Some(e.active_seconds())
            } else {
                None
            }
        });

        let was_bound = self.with(|e| e.session_id() == Some(ended_session_id));
        if !was_bound {
            return Ok((tracked_active, None));
        }

        let next_snap = match fallback_running {
            Some((next_vn, next_sid)) => {
                let existing = repo.get_session(next_sid).await?;
                let (chars, lines, active) = existing
                    .map(|s| (s.chars_read, s.lines_read, s.active_seconds))
                    .unwrap_or((0, 0, 0));
                self.with(|e| {
                    e.bind(next_vn, next_sid, TelemetrySource::Launcher, chars, lines, active);
                    e.snapshot()
                })
            }
            None => self.with(|e| {
                e.unbind();
                e.snapshot()
            }),
        };

        Ok((tracked_active, Some(next_snap)))
    }

    /// Handles a cleaned line from the texthooker: persists to SQLite when bound to a session,
    /// updates AFK telemetry and emits `reader-line-received` + `telemetry-updated`.
    pub async fn ingest_line(
        &self,
        repo: &Repository,
        app: &AppHandle,
        line: CleanedLine,
        captured_at: DateTime<Utc>,
        expected_session: Option<i64>,
    ) -> Result<(), String> {
        let char_count = line.char_count as i64;
        let bound = self.with(|e| match (e.vn_id(), e.session_id()) {
            (Some(vn_id), Some(session_id)) if expected_session.is_none_or(|id| id == session_id) => Some((vn_id, session_id, e.record_line(char_count, captured_at))),
            _ => None,
        });

        match bound {
            Some((vn_id, session_id, snapshot)) => {
                match repo
                    .insert_text_line(
                        session_id,
                        vn_id,
                        &line.content,
                        char_count,
                        captured_at,
                        snapshot.active_seconds,
                    )
                    .await
                {
                    Ok(saved) => {
                        let _ = app.emit(
                            READER_LINE_RECEIVED,
                            ReaderLineEvent {
                                id: saved.id,
                                vn_id: Some(saved.vn_id),
                                session_id: Some(saved.session_id),
                                content: saved.content,
                                char_count: saved.char_count,
                                captured_at: saved.captured_at,
                            },
                        );
                        let _ = app.emit(TELEMETRY_UPDATED, snapshot);
                    }
                    Err(err) => {
                        return Err(err.to_string());
                    }
                }
            }
            None if expected_session.is_some() => return Err("session".into()),
            None => {
                // Unbound preview: still stream live lines to the reader without touching SQLite.
                let _ = app.emit(
                    READER_LINE_RECEIVED,
                    ReaderLineEvent {
                        id: 0,
                        vn_id: None,
                        session_id: None,
                        content: line.content,
                        char_count,
                        captured_at,
                    },
                );
            }
        }
        Ok(())
    }

    /// Periodic AFK check invoked by the background timer. Emits `telemetry-updated` on transition.
    pub fn tick_afk(&self, app: &AppHandle) {
        let transitioned = self.with(|e| e.check_afk(Utc::now()).then(|| e.snapshot()));
        if let Some(snap) = transitioned {
            let _ = app.emit(TELEMETRY_UPDATED, snap);
        }
    }

    /// Syncs in-memory counters when a line is deleted from the active session.
    pub fn on_line_deleted(&self, session_id: i64, char_count: i64) -> Option<TelemetrySnapshot> {
        self.with(|e| e.remove_line(session_id, char_count).then(|| e.snapshot()))
    }

    async fn close_manual_session_if_any(&self, repo: &Repository) -> AppResult<()> {
        let manual = self.with(|e| {
            if e.source() == TelemetrySource::Manual {
                e.session_id().map(|sid| (sid, e.lines_read() > 0, e.active_seconds()))
            } else {
                None
            }
        });
        if let Some((sid, has_lines, active_secs)) = manual {
            let final_active = if has_lines { Some(active_secs) } else { Some(0) };
            repo.end_session_with_telemetry(sid, Utc::now(), final_active).await?;
        }
        Ok(())
    }

    fn with<R>(&self, f: impl FnOnce(&mut TelemetryEngine) -> R) -> R {
        f(&mut self.engine.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
