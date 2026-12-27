//! Pure, deterministic AFK-aware reading telemetry state machine.

use chrono::{DateTime, Utc};

use crate::events::{TelemetrySnapshot, TelemetrySource};

#[derive(Debug)]
pub struct TelemetryEngine {
    vn_id: Option<i64>,
    session_id: Option<i64>,
    source: TelemetrySource,
    chars_read: i64,
    lines_read: i64,
    active_seconds: i64,
    last_activity_at: Option<DateTime<Utc>>,
    paused_afk: bool,
    afk_timeout_secs: u64,
}

impl TelemetryEngine {
    pub fn new(afk_timeout_secs: u64) -> Self {
        Self {
            vn_id: None,
            session_id: None,
            source: TelemetrySource::None,
            chars_read: 0,
            lines_read: 0,
            active_seconds: 0,
            last_activity_at: None,
            paused_afk: false,
            afk_timeout_secs: afk_timeout_secs.max(1),
        }
    }

    pub fn set_afk_timeout_secs(&mut self, secs: u64) {
        self.afk_timeout_secs = secs.max(1);
    }

    pub fn afk_timeout_secs(&self) -> u64 {
        self.afk_timeout_secs
    }

    pub fn vn_id(&self) -> Option<i64> {
        self.vn_id
    }

    pub fn session_id(&self) -> Option<i64> {
        self.session_id
    }

    pub fn source(&self) -> TelemetrySource {
        self.source
    }

    pub fn active_seconds(&self) -> i64 {
        self.active_seconds
    }

    pub fn lines_read(&self) -> i64 {
        self.lines_read
    }

    pub fn bind(
        &mut self,
        vn_id: i64,
        session_id: i64,
        source: TelemetrySource,
        chars_read: i64,
        lines_read: i64,
        active_seconds: i64,
    ) {
        self.vn_id = Some(vn_id);
        self.session_id = Some(session_id);
        self.source = source;
        self.chars_read = chars_read.max(0);
        self.lines_read = lines_read.max(0);
        self.active_seconds = active_seconds.max(0);
        self.last_activity_at = None;
        self.paused_afk = false;
    }

    pub fn unbind(&mut self) {
        self.vn_id = None;
        self.session_id = None;
        self.source = TelemetrySource::None;
        self.chars_read = 0;
        self.lines_read = 0;
        self.active_seconds = 0;
        self.last_activity_at = None;
        self.paused_afk = false;
    }

    /// Records a newly hooked line.
    ///
    /// Adds the elapsed delta from the previous line to `active_seconds` **only** when
    /// `delta <= afk_timeout_secs`. If a longer gap occurred, dead time is discarded and
    /// reading resumes cleanly (`paused_afk = false`).
    pub fn record_line(&mut self, char_count: i64, now: DateTime<Utc>) -> TelemetrySnapshot {
        if let Some(prev) = self.last_activity_at {
            let delta = (now - prev).num_seconds().max(0);
            if delta <= self.afk_timeout_secs as i64 {
                self.active_seconds += delta;
            }
        }
        self.chars_read += char_count.max(0);
        self.lines_read += 1;
        self.last_activity_at = Some(now);
        self.paused_afk = false;
        self.snapshot()
    }

    /// Periodic AFK check. Transitions to `paused_afk = true` once inactivity exceeds
    /// `afk_timeout_secs`. Returns `true` only on the transition so callers avoid noisy emits.
    pub fn check_afk(&mut self, now: DateTime<Utc>) -> bool {
        if self.session_id.is_none() || self.paused_afk {
            return false;
        }
        let Some(prev) = self.last_activity_at else {
            return false;
        };
        if (now - prev).num_seconds() > self.afk_timeout_secs as i64 {
            self.paused_afk = true;
            return true;
        }
        false
    }

    /// Adjusts counters when the user deletes a garbage line belonging to the active session.
    pub fn remove_line(&mut self, session_id: i64, char_count: i64) -> bool {
        if self.session_id != Some(session_id) {
            return false;
        }
        self.chars_read = (self.chars_read - char_count.max(0)).max(0);
        self.lines_read = (self.lines_read - 1).max(0);
        true
    }

    pub fn cpm(&self) -> f64 {
        if self.active_seconds <= 0 {
            0.0
        } else {
            (self.chars_read as f64) * 60.0 / (self.active_seconds as f64)
        }
    }

    pub fn cph(&self) -> f64 {
        if self.active_seconds <= 0 {
            0.0
        } else {
            (self.chars_read as f64) * 3600.0 / (self.active_seconds as f64)
        }
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        TelemetrySnapshot {
            vn_id: self.vn_id,
            session_id: self.session_id,
            source: self.source,
            chars_read: self.chars_read,
            lines_read: self.lines_read,
            active_seconds: self.active_seconds,
            cpm: self.cpm(),
            cph: self.cph(),
            paused_afk: self.paused_afk,
            afk_timeout_secs: self.afk_timeout_secs,
            last_activity_at: self.last_activity_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn accumulates_active_time_and_computes_exact_cpm_and_cph() {
        let mut engine = TelemetryEngine::new(60);
        engine.bind(1, 10, TelemetrySource::Launcher, 0, 0, 0);

        let t0 = Utc::now();
        // Line 1 at t=0 (100 chars): first line establishes baseline, active_seconds = 0.
        let s1 = engine.record_line(100, t0);
        assert_eq!(s1.chars_read, 100);
        assert_eq!(s1.lines_read, 1);
        assert_eq!(s1.active_seconds, 0);
        assert_eq!(s1.cpm, 0.0);
        assert_eq!(s1.cph, 0.0);

        // Line 2 at t+30s (100 chars): delta 30 <= 60 -> active_seconds = 30.
        let s2 = engine.record_line(100, t0 + Duration::seconds(30));
        assert_eq!(s2.chars_read, 200);
        assert_eq!(s2.active_seconds, 30);
        assert!((s2.cpm - 400.0).abs() < 1e-6);
        assert!((s2.cph - 24_000.0).abs() < 1e-6);

        // Line 3 at t+90s (100 chars): delta 60 == timeout -> still counted -> active_seconds = 90.
        let s3 = engine.record_line(100, t0 + Duration::seconds(90));
        assert_eq!(s3.chars_read, 300);
        assert_eq!(s3.lines_read, 3);
        assert_eq!(s3.active_seconds, 90);
        assert!((s3.cpm - 200.0).abs() < 1e-6);
        assert!((s3.cph - 12_000.0).abs() < 1e-6);
        assert!(!s3.paused_afk);
    }

    #[test]
    fn pauses_on_afk_discards_dead_time_and_resumes_on_next_line() {
        let mut engine = TelemetryEngine::new(60);
        engine.bind(2, 20, TelemetrySource::Manual, 0, 0, 0);

        let t0 = Utc::now();
        engine.record_line(50, t0);
        engine.record_line(50, t0 + Duration::seconds(20)); // active = 20

        // Still active at +59s since last line.
        assert!(!engine.check_afk(t0 + Duration::seconds(79)));
        assert!(!engine.snapshot().paused_afk);

        // Crosses AFK timeout at +61s since last line (t0 + 81s).
        assert!(engine.check_afk(t0 + Duration::seconds(81)));
        assert!(engine.snapshot().paused_afk);
        // Repeated AFK checks do not re-trigger transition.
        assert!(!engine.check_afk(t0 + Duration::seconds(120)));

        // New line arrives 10 minutes later: dead time is NOT added, reading resumes.
        let resumed = engine.record_line(100, t0 + Duration::seconds(620));
        assert!(!resumed.paused_afk);
        assert_eq!(resumed.active_seconds, 20);
        assert_eq!(resumed.chars_read, 200);

        // Following line 40s later adds 40s normally -> active = 60s.
        let after = engine.record_line(100, t0 + Duration::seconds(660));
        assert_eq!(after.active_seconds, 60);
        assert_eq!(after.chars_read, 300);
        assert!((after.cpm - 300.0).abs() < 1e-6);
        assert!((after.cph - 18_000.0).abs() < 1e-6);
    }

    #[test]
    fn removing_deleted_line_decrements_active_session_counters() {
        let mut engine = TelemetryEngine::new(60);
        engine.bind(1, 99, TelemetrySource::Launcher, 0, 0, 0);
        let t0 = Utc::now();
        engine.record_line(40, t0);
        engine.record_line(20, t0 + Duration::seconds(10));

        assert!(!engine.remove_line(123, 20));
        assert!(engine.remove_line(99, 20));
        let snap = engine.snapshot();
        assert_eq!(snap.chars_read, 40);
        assert_eq!(snap.lines_read, 1);
    }
}
