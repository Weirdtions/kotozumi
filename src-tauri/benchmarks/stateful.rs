use super::{timed, Result};
use crate::{
    events::TelemetrySource,
    sync::{merge_snapshots, snapshot::*},
    telemetry::TelemetryEngine,
};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{json, Value};

pub(super) fn kyon(rows: &mut Vec<Value>) {
    for id in 0..120 {
        let limit = [1, 15, 60, 300][id % 4];
        let mut e = TelemetryEngine::new(limit as u64);
        e.bind(1, 2, TelemetrySource::Manual, 0, 0, 0);
        let gaps = [0, limit - 1, limit, limit + 1, 3600, 2, 3, 0];
        let mut now = DateTime::UNIX_EPOCH;
        let mut active = 0;
        let mut chars = 0;
        let mut lines = 0;
        let mut events = vec![];
        for i in 0..1000 {
            let gap = if i == 0 { 0 } else { gaps[(i + id) % 8] };
            now += TimeDelta::seconds(gap);
            let count = ((i * 17 + id) % 53) as i64;
            if gap <= limit {
                active += gap;
            }
            chars += count;
            lines += 1;
            let remove = (i + id) % 23 == 0;
            if remove {
                chars -= count;
                lines -= 1;
            }
            events.push((now, count, remove, gap > limit, chars, lines, active));
        }
        let mut failures = 0;
        let (_, ns) = timed(|| {
            for &(now, count, remove, paused, chars, lines, active) in &events {
                let transition = e.check_afk(now);
                let repeated = e.check_afk(now);
                let s = e.record_line(count, now);
                let wrong = e.remove_line(99, count);
                let removed = remove && e.remove_line(2, count);
                let after = e.snapshot();
                let rate = if active == 0 {
                    0.
                } else {
                    chars as f64 / active as f64
                };
                if transition != paused
                    || repeated
                    || s.paused_afk
                    || wrong
                    || removed != remove
                    || (after.chars_read, after.lines_read, after.active_seconds)
                        != (chars, lines, active)
                    || (after.cpm - rate * 60.).abs() > 1e-7
                    || (after.cph - rate * 3600.).abs() > 1e-7
                {
                    failures += 1;
                }
            }
        });
        rows.push(json!({"metric":"telemetry","id":id,"timeout":limit,"ns":ns,"errors":failures,"events":events.len(),"hit":failures==0}));
    }
}

fn profile(device: &str, time: DateTime<Utc>) -> Result<PortableProfileSnapshot> {
    Ok(serde_json::from_value(
        json!({"schemaVersion":1,"deviceId":device,"exportedAt":time,
        "vns":[{"key":"vndb:v1","vnUuid":"vn1","title":device,"vndbId":"v1","updatedAt":time,"createdAt":DateTime::<Utc>::UNIX_EPOCH}],
        "preferences":{"updatedAt":time,"uiLanguage":device,"readerFontSize":24,"readerLineHeight":1.5,
        "readerFontFamily":"serif","afkTimeoutSecs":60,"texthookWsUrl":"","texthookDedupMs":200,"autoOpenReader":false}}),
    )?)
}

pub(super) fn kagami(rows: &mut Vec<Value>) -> Result<()> {
    let t = DateTime::<Utc>::UNIX_EPOCH;
    let later = t + TimeDelta::seconds(10);
    for n in [100, 10000, 50000] {
        let mut a = profile("ja", t)?;
        let mut b = profile("en", later)?;
        let mut expected = Vec::new();
        for i in 0..n {
            let w = PortableKnownWord {
                lemma: format!("語{i:05}"),
                reading: "".into(),
                state: "young".into(),
                source: "manual".into(),
                updated_at: t,
                deleted_at: None,
            };
            let mut r = PortableKnownWord {
                state: "mature".into(),
                updated_at: later,
                ..w.clone()
            };
            if i % 5 == 2 {
                r.deleted_at = Some(later);
            }
            let mut l = w;
            if i % 5 == 3 {
                l.updated_at = later + TimeDelta::seconds(1);
                r.deleted_at = Some(later);
            }
            if i % 5 != 1 {
                a.known_words.push(l.clone());
            }
            if i % 5 != 0 {
                b.known_words.push(r.clone());
            }
            expected.push(if matches!(i % 5, 0 | 3) { l } else { r });
        }
        let mut sessions = vec![];
        for i in 0..n / 10 {
            let profile = if i % 2 == 0 { &mut a } else { &mut b };
            let session = PortableSession {
                session_id: format!("s{i}"),
                vn_key: "vndb:v1".into(),
                vn_uuid: "vn1".into(),
                device_id: profile.device_id.clone(),
                started_at: t + TimeDelta::seconds(i),
                ended_at: None,
                chars_read: i,
                active_seconds: i,
                lines_read: i,
            };
            profile.sessions.push(session.clone());
            sessions.push(session);
        }
        a.validate()?;
        b.validate()?;
        let merged = merge_snapshots(&a, &b, later).snapshot;
        for id in 0..12 {
            let (left, right) = match id % 3 {
                0 => (&a, &b),
                1 => (&b, &a),
                _ => (&merged, &merged),
            };
            let (result, ns) = timed(|| merge_snapshots(left, right, later));
            let s = result.snapshot;
            s.validate()?;
            let checks = [
                s.known_words == expected,
                s.sessions == sessions,
                s.preferences == b.preferences,
                s.vns == b.vns,
                id % 3 != 2 || !result.differs_from_remote,
            ];
            rows.push(json!({"metric":format!("merge_{n}"),"ns":ns,"id":id,"checks":checks,"hit":checks.iter().all(|x|*x)}));
        }
    }
    Ok(())
}
