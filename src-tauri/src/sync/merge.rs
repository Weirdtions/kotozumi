//! Pure deterministic local-first merge engine for two [`PortableProfileSnapshot`]s.
//!
//! Merge semantics:
//! - **Reading sessions:** set union by immutable `session_id` (UUID). Offline sessions read
//!   on different devices are never overwritten or dropped.
//! - **Known words:** set union by `(lemma, reading)`; conflicts between active updates and
//!   deletions resolve via Last-Write-Wins (LWW) on `max(updated_at, deleted_at)` tombstones.
//! - **Visual novels & portable preferences:** LWW by UTC ISO-8601 timestamp with tombstones
//!   for VN deletions. Local-only fields (`exe_path`, `wine_prefix`, etc.) never enter snapshots
//!   and are preserved by [`crate::db::Repository::apply_portable_snapshot`].

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::snapshot::{
    PortableKnownWord, PortablePreferences, PortableProfileSnapshot, PortableSession, PortableVn,
    SNAPSHOT_SCHEMA_VERSION,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeStats {
    pub vns_total: usize,
    pub vns_added_from_remote: usize,
    pub vns_updated_from_remote: usize,
    pub sessions_total: usize,
    pub sessions_added_from_remote: usize,
    pub known_words_total: usize,
    pub known_words_changed_from_remote: usize,
    pub preferences_from_remote: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MergeOutput {
    pub snapshot: PortableProfileSnapshot,
    pub stats: MergeStats,
    /// `true` when the merged state differs from `remote` and needs to be pushed back.
    pub differs_from_remote: bool,
}

/// Deterministically merges `local` and `remote` snapshots without mutating either input.
pub fn merge_snapshots(
    local: &PortableProfileSnapshot,
    remote: &PortableProfileSnapshot,
    now: DateTime<Utc>,
) -> MergeOutput {
    let mut stats = MergeStats::default();

    // 1. Reconcile visual novels by canonical key, vn_uuid, vndb_id or jiten_deck_id.
    let mut merged_vns: Vec<PortableVn> = local.vns.clone();
    let mut key_remap: HashMap<String, String> = HashMap::new();

    for v in &merged_vns {
        let canon = v.canonical_key();
        key_remap.insert(v.key.clone(), canon.clone());
        key_remap.insert(format!("uuid:{}", v.vn_uuid), canon);
    }

    for r_vn in &remote.vns {
        if let Some(idx) = find_matching_vn(&merged_vns, r_vn) {
            let l_vn = merged_vns[idx].clone();
            let (winner, remote_won) = resolve_vn_conflict(&l_vn, r_vn);
            let canon = winner.canonical_key();
            key_remap.insert(l_vn.key.clone(), canon.clone());
            key_remap.insert(format!("uuid:{}", l_vn.vn_uuid), canon.clone());
            key_remap.insert(r_vn.key.clone(), canon.clone());
            key_remap.insert(format!("uuid:{}", r_vn.vn_uuid), canon.clone());
            if remote_won {
                stats.vns_updated_from_remote += 1;
            }
            merged_vns[idx] = winner;
        } else {
            let mut added = r_vn.clone();
            let canon = added.canonical_key();
            key_remap.insert(added.key.clone(), canon.clone());
            key_remap.insert(format!("uuid:{}", added.vn_uuid), canon.clone());
            added.key = canon;
            merged_vns.push(added);
            stats.vns_added_from_remote += 1;
        }
    }

    // Re-normalize canonical keys and sort deterministically.
    for vn in &mut merged_vns {
        let canon = vn.canonical_key();
        key_remap.insert(vn.key.clone(), canon.clone());
        key_remap.insert(format!("uuid:{}", vn.vn_uuid), canon.clone());
        vn.key = canon;
    }
    merged_vns.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.vn_uuid.cmp(&b.vn_uuid)));
    stats.vns_total = merged_vns.len();

    // Build uuid lookup for remapping sessions onto the surviving vn_uuid.
    let key_to_uuid: HashMap<String, String> = merged_vns
        .iter()
        .map(|v| (v.key.clone(), v.vn_uuid.clone()))
        .collect();

    // 2. Reading sessions: set union by immutable `session_id` (UUID).
    let mut session_map: BTreeMap<String, PortableSession> = BTreeMap::new();
    for s in &local.sessions {
        let mut norm = s.clone();
        remap_session(&mut norm, &key_remap, &key_to_uuid);
        session_map.insert(norm.session_id.clone(), norm);
    }
    for s in &remote.sessions {
        let mut norm = s.clone();
        remap_session(&mut norm, &key_remap, &key_to_uuid);
        if let Some(existing) = session_map.get_mut(&norm.session_id) {
            merge_same_session(existing, &norm);
        } else {
            session_map.insert(norm.session_id.clone(), norm);
            stats.sessions_added_from_remote += 1;
        }
    }
    let mut merged_sessions: Vec<PortableSession> = session_map.into_values().collect();
    merged_sessions.sort_by(|a, b| {
        a.started_at
            .cmp(&b.started_at)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    stats.sessions_total = merged_sessions.len();

    // 3. Known words: set union by (lemma, reading) with LWW + tombstones.
    let mut word_map: BTreeMap<(String, String), PortableKnownWord> = BTreeMap::new();
    for w in &local.known_words {
        word_map.insert((w.lemma.clone(), w.reading.clone()), w.clone());
    }
    for rw in &remote.known_words {
        let key = (rw.lemma.clone(), rw.reading.clone());
        match word_map.get(&key) {
            Some(lw) => {
                if remote_word_wins(lw, rw) {
                    word_map.insert(key, rw.clone());
                    stats.known_words_changed_from_remote += 1;
                }
            }
            None => {
                word_map.insert(key, rw.clone());
                stats.known_words_changed_from_remote += 1;
            }
        }
    }
    let merged_words: Vec<PortableKnownWord> = word_map.into_values().collect();
    stats.known_words_total = merged_words.len();

    // 4. Portable preferences: LWW by UTC timestamp.
    let (merged_prefs, prefs_from_remote) =
        merge_preferences(&local.preferences, &remote.preferences);
    stats.preferences_from_remote = prefs_from_remote;

    // Determine whether the merged state differs semantically from the remote snapshot.
    let differs_from_remote = !semantically_equal_to_remote(
        &merged_vns,
        &merged_sessions,
        &merged_words,
        &merged_prefs,
        remote,
    );

    let next_revision = if differs_from_remote {
        local.revision.max(remote.revision).saturating_add(1)
    } else {
        remote.revision
    };

    let snapshot = PortableProfileSnapshot {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        revision: next_revision,
        exported_at: now,
        device_id: local.device_id.clone(),
        vns: merged_vns,
        sessions: merged_sessions,
        known_words: merged_words,
        preferences: merged_prefs,
    };

    MergeOutput {
        snapshot,
        stats,
        differs_from_remote,
    }
}

fn find_matching_vn(list: &[PortableVn], candidate: &PortableVn) -> Option<usize> {
    let cand_vndb = candidate
        .vndb_id
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    list.iter().position(|v| {
        if v.key == candidate.key || v.vn_uuid == candidate.vn_uuid {
            return true;
        }
        if let (Some(a), Some(b)) = (v.jiten_deck_id, candidate.jiten_deck_id) {
            if a == b {
                return true;
            }
        }
        if let (Some(a), Some(b)) = (
            v.vndb_id
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty()),
            cand_vndb.as_deref(),
        ) {
            if a == b {
                return true;
            }
        }
        false
    })
}

/// Resolves a VN conflict with LWW on `effective_timestamp()`.
/// Returns `(merged_vn, remote_won)`.
fn resolve_vn_conflict(local: &PortableVn, remote: &PortableVn) -> (PortableVn, bool) {
    let l_ts = local.effective_timestamp();
    let r_ts = remote.effective_timestamp();

    // Deterministic tie-breaker when timestamps are equal:
    // deleted beats active only if timestamps are identical? No, prefer deterministic ordering
    // on (effective_ts, deleted_at.is_some(), updated_at, vn_uuid) so merge(A, B) == merge(B, A).
    let l_rank = (l_ts, local.deleted_at.is_some(), local.updated_at, &local.vn_uuid);
    let r_rank = (r_ts, remote.deleted_at.is_some(), remote.updated_at, &remote.vn_uuid);

    let (primary, secondary, remote_won) = if r_rank > l_rank {
        (remote, local, true)
    } else {
        (local, remote, false)
    };

    let mut merged = primary.clone();
    // Always preserve earliest creation time and latest played timestamp across devices.
    merged.created_at = local.created_at.min(remote.created_at);
    merged.last_played_at = match (local.last_played_at, remote.last_played_at) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    };
    // Backfill optional metadata that only one device fetched (e.g. Jiten sync on one device).
    if merged.deleted_at.is_none() {
        if merged.original_title.is_none() {
            merged.original_title = secondary.original_title.clone();
        }
        if merged.vndb_id.is_none() {
            merged.vndb_id = secondary.vndb_id.clone();
        }
        if merged.jiten_deck_id.is_none() {
            merged.jiten_deck_id = secondary.jiten_deck_id;
        }
        if merged.cover_remote_url.is_none() {
            merged.cover_remote_url = secondary.cover_remote_url.clone();
        }
        if merged.total_chars_jiten.is_none() {
            merged.total_chars_jiten = secondary.total_chars_jiten;
        }
        if merged.difficulty_score.is_none() {
            merged.difficulty_score = secondary.difficulty_score;
        }
        if merged.coverage_pct.is_none() {
            merged.coverage_pct = secondary.coverage_pct;
        }
        if merged.unique_coverage_pct.is_none() {
            merged.unique_coverage_pct = secondary.unique_coverage_pct;
        }
        if merged.last_jiten_sync_at.is_none() {
            merged.last_jiten_sync_at = secondary.last_jiten_sync_at;
        }
        if merged.notes.is_none() {
            merged.notes = secondary.notes.clone();
        }
    }
    merged.key = merged.canonical_key();
    (merged, remote_won)
}

fn remap_session(
    session: &mut PortableSession,
    key_remap: &HashMap<String, String>,
    key_to_uuid: &HashMap<String, String>,
) {
    if let Some(new_key) = key_remap.get(&session.vn_key) {
        session.vn_key = new_key.clone();
    } else if !session.vn_uuid.is_empty() {
        let uuid_key = format!("uuid:{}", session.vn_uuid);
        if let Some(new_key) = key_remap.get(&uuid_key) {
            session.vn_key = new_key.clone();
        }
    }
    if let Some(canonical_uuid) = key_to_uuid.get(&session.vn_key) {
        session.vn_uuid = canonical_uuid.clone();
    }
}

fn merge_same_session(target: &mut PortableSession, incoming: &PortableSession) {
    target.started_at = target.started_at.min(incoming.started_at);
    target.ended_at = match (target.ended_at, incoming.ended_at) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    };
    target.chars_read = target.chars_read.max(incoming.chars_read);
    target.active_seconds = target.active_seconds.max(incoming.active_seconds);
    target.lines_read = target.lines_read.max(incoming.lines_read);
}

fn state_rank(state: &str) -> u8 {
    match state {
        "new" => 0,
        "young" => 1,
        "mature" => 2,
        "mastered" => 3,
        "blacklisted" => 4,
        _ => 0,
    }
}

fn remote_word_wins(local: &PortableKnownWord, remote: &PortableKnownWord) -> bool {
    let l_rank = (
        local.effective_timestamp(),
        local.deleted_at.is_some(),
        local.source == "manual",
        state_rank(&local.state),
        &local.source,
    );
    let r_rank = (
        remote.effective_timestamp(),
        remote.deleted_at.is_some(),
        remote.source == "manual",
        state_rank(&remote.state),
        &remote.source,
    );
    r_rank > l_rank
}

fn merge_preferences(
    local: &PortablePreferences,
    remote: &PortablePreferences,
) -> (PortablePreferences, bool) {
    if remote.updated_at > local.updated_at {
        (remote.clone(), true)
    } else {
        (local.clone(), false)
    }
}

fn semantically_equal_to_remote(
    vns: &[PortableVn],
    sessions: &[PortableSession],
    words: &[PortableKnownWord],
    prefs: &PortablePreferences,
    remote: &PortableProfileSnapshot,
) -> bool {
    if vns.len() != remote.vns.len()
        || sessions.len() != remote.sessions.len()
        || words.len() != remote.known_words.len()
        || prefs != &remote.preferences
    {
        return false;
    }
    let mut r_vns = remote.vns.clone();
    r_vns.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.vn_uuid.cmp(&b.vn_uuid)));
    if vns != r_vns.as_slice() {
        return false;
    }

    let mut r_sessions = remote.sessions.clone();
    r_sessions.sort_by(|a, b| {
        a.started_at
            .cmp(&b.started_at)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    if sessions != r_sessions.as_slice() {
        return false;
    }

    let mut r_words = remote.known_words.clone();
    r_words.sort_by(|a, b| a.lemma.cmp(&b.lemma).then_with(|| a.reading.cmp(&b.reading)));
    words == r_words.as_slice()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ts(hour: u32, min: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 26, hour, min, 0).unwrap()
    }

    fn base_prefs(updated_at: DateTime<Utc>, lang: &str) -> PortablePreferences {
        PortablePreferences {
            updated_at,
            ui_language: lang.into(),
            theme: "dark".into(),
            reader_font_size: 20,
            reader_line_height: 1.7,
            reader_font_family: "sans".into(),
            afk_timeout_secs: 60,
            texthook_ws_url: "ws://127.0.0.1:2333".into(),
            texthook_dedup_ms: 200,
            auto_open_reader: true,
            daily_char_goal: Some(10_000),
        }
    }

    fn sample_vn(
        uuid: &str,
        title: &str,
        vndb: Option<&str>,
        jiten: Option<i64>,
        updated_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> PortableVn {
        let mut vn = PortableVn {
            key: String::new(),
            vn_uuid: uuid.into(),
            title: title.into(),
            original_title: None,
            reading_status: "reading".into(),
            jiten_deck_id: jiten,
            vndb_id: vndb.map(str::to_owned),
            total_chars_jiten: Some(500_000),
            difficulty_score: Some(2.5),
            coverage_pct: Some(88.0),
            unique_coverage_pct: Some(74.0),
            cover_remote_url: Some("https://cdn.jiten.moe/1.jpg".into()),
            notes: None,
            last_jiten_sync_at: Some(ts(9, 0)),
            last_played_at: Some(updated_at),
            created_at: ts(8, 0),
            updated_at,
            deleted_at,
        };
        vn.key = vn.canonical_key();
        vn
    }

    #[test]
    fn merges_two_offline_devices_reading_same_vn_preserving_all_sessions_and_words() {
        let vn_a = sample_vn("vn-1", "Steins;Gate", Some("v2002"), Some(100), ts(10, 0), None);
        let vn_b = sample_vn("vn-2", "Steins;Gate", Some("v2002"), Some(100), ts(11, 0), None);

        let local = PortableProfileSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            revision: 2,
            exported_at: ts(12, 0),
            device_id: "device-linux".into(),
            vns: vec![vn_a.clone()],
            sessions: vec![PortableSession {
                session_id: "sess-linux-1".into(),
                vn_key: vn_a.key.clone(),
                vn_uuid: vn_a.vn_uuid.clone(),
                device_id: "device-linux".into(),
                started_at: ts(10, 0),
                ended_at: Some(ts(10, 30)),
                chars_read: 4_500,
                active_seconds: 1_800,
                lines_read: 120,
            }],
            known_words: vec![PortableKnownWord {
                lemma: "運命".into(),
                reading: "うんめい".into(),
                state: "young".into(),
                source: "anki".into(),
                updated_at: ts(10, 15),
                deleted_at: None,
            }],
            preferences: base_prefs(ts(10, 0), "en"),
        };

        let remote = PortableProfileSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            revision: 3,
            exported_at: ts(12, 5),
            device_id: "device-windows".into(),
            vns: vec![vn_b.clone()],
            sessions: vec![PortableSession {
                session_id: "sess-win-1".into(),
                vn_key: vn_b.key.clone(),
                vn_uuid: vn_b.vn_uuid.clone(),
                device_id: "device-windows".into(),
                started_at: ts(11, 0),
                ended_at: Some(ts(11, 45)),
                chars_read: 7_200,
                active_seconds: 2_700,
                lines_read: 190,
            }],
            known_words: vec![
                PortableKnownWord {
                    lemma: "運命".into(),
                    reading: "うんめい".into(),
                    state: "mature".into(),
                    source: "anki".into(),
                    updated_at: ts(11, 30),
                    deleted_at: None,
                },
                PortableKnownWord {
                    lemma: "選択".into(),
                    reading: "せんたく".into(),
                    state: "mastered".into(),
                    source: "jiten".into(),
                    updated_at: ts(11, 40),
                    deleted_at: None,
                },
            ],
            preferences: base_prefs(ts(11, 0), "ja"),
        };

        let merged = merge_snapshots(&local, &remote, ts(12, 10));
        assert_eq!(merged.snapshot.vns.len(), 1);
        assert_eq!(merged.snapshot.vns[0].key, "vndb:v2002");
        assert_eq!(merged.snapshot.sessions.len(), 2);
        assert_eq!(merged.stats.sessions_added_from_remote, 1);

        let ids: Vec<&str> = merged
            .snapshot
            .sessions
            .iter()
            .map(|s| s.session_id.as_str())
            .collect();
        assert_eq!(ids, ["sess-linux-1", "sess-win-1"]);
        // Both sessions point to the same canonical VN key.
        assert!(merged.snapshot.sessions.iter().all(|s| s.vn_key == "vndb:v2002"));

        // Known words unioned and newer state won.
        assert_eq!(merged.snapshot.known_words.len(), 2);
        let unmei = merged
            .snapshot
            .known_words
            .iter()
            .find(|w| w.lemma == "運命")
            .unwrap();
        assert_eq!(unmei.state, "mature");

        // Newer preferences won.
        assert_eq!(merged.snapshot.preferences.ui_language, "ja");
        assert!(merged.stats.preferences_from_remote);
        assert!(merged.differs_from_remote);
        assert_eq!(merged.snapshot.revision, 4);
    }

    #[test]
    fn resolves_lww_and_tombstones_in_both_directions() {
        // Case 1: Remote delete at 12:00 beats local edit at 11:00.
        let local_vn = sample_vn("vn-1", "Edited Old", Some("v1"), None, ts(11, 0), None);
        let remote_deleted_vn = sample_vn("vn-1", "Deleted Newer", Some("v1"), None, ts(11, 0), Some(ts(12, 0)));

        // Case 2: Local resurrection/edit at 13:00 beats remote older delete at 12:00.
        let local_resurrected = sample_vn("vn-2", "Resurrected", Some("v2"), None, ts(13, 0), None);
        let remote_old_delete = sample_vn("vn-2", "Old Delete", Some("v2"), None, ts(11, 0), Some(ts(12, 0)));

        let local = PortableProfileSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            revision: 1,
            exported_at: ts(13, 5),
            device_id: "dev-a".into(),
            vns: vec![local_vn, local_resurrected],
            sessions: vec![],
            known_words: vec![
                // Older active word vs newer remote delete tombstone -> tombstone wins.
                PortableKnownWord {
                    lemma: "削除".into(),
                    reading: "さくじょ".into(),
                    state: "young".into(),
                    source: "manual".into(),
                    updated_at: ts(10, 0),
                    deleted_at: None,
                },
                // Newer active word vs older remote delete tombstone -> active wins.
                PortableKnownWord {
                    lemma: "復活".into(),
                    reading: "ふっかつ".into(),
                    state: "mature".into(),
                    source: "manual".into(),
                    updated_at: ts(14, 0),
                    deleted_at: None,
                },
            ],
            preferences: base_prefs(ts(10, 0), "en"),
        };

        let remote = PortableProfileSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            revision: 1,
            exported_at: ts(13, 5),
            device_id: "dev-b".into(),
            vns: vec![remote_deleted_vn, remote_old_delete],
            sessions: vec![],
            known_words: vec![
                PortableKnownWord {
                    lemma: "削除".into(),
                    reading: "さくじょ".into(),
                    state: "young".into(),
                    source: "manual".into(),
                    updated_at: ts(10, 0),
                    deleted_at: Some(ts(12, 0)),
                },
                PortableKnownWord {
                    lemma: "復活".into(),
                    reading: "ふっかつ".into(),
                    state: "young".into(),
                    source: "manual".into(),
                    updated_at: ts(10, 0),
                    deleted_at: Some(ts(11, 0)),
                },
            ],
            preferences: base_prefs(ts(9, 0), "es"),
        };

        let out = merge_snapshots(&local, &remote, ts(14, 5));

        let v1 = out.snapshot.vns.iter().find(|v| v.key == "vndb:v1").unwrap();
        assert_eq!(v1.deleted_at, Some(ts(12, 0)), "newer tombstone must win");

        let v2 = out.snapshot.vns.iter().find(|v| v.key == "vndb:v2").unwrap();
        assert_eq!(v2.deleted_at, None, "newer edit must beat older tombstone");
        assert_eq!(v2.title, "Resurrected");

        let w_del = out.snapshot.known_words.iter().find(|w| w.lemma == "削除").unwrap();
        assert_eq!(w_del.deleted_at, Some(ts(12, 0)), "newer word deletion must win");

        let w_res = out.snapshot.known_words.iter().find(|w| w.lemma == "復活").unwrap();
        assert_eq!(w_res.deleted_at, None, "newer word update must beat older tombstone");
        assert_eq!(w_res.state, "mature");

        // Local preferences at 10:00 beat remote at 09:00.
        assert_eq!(out.snapshot.preferences.ui_language, "en");
        assert!(!out.stats.preferences_from_remote);
    }
}
