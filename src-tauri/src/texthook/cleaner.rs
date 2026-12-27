//! Text extraction, normalisation, burst deduplication and Japanese reading-character counting.

use std::collections::VecDeque;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;

pub const DEFAULT_DEDUP_MS: u64 = 200;
const MAX_RECENT_ENTRIES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanedLine {
    pub content: String,
    pub char_count: usize,
}

/// Extracts text from either a plain string or a JSON wrapper used by texthookers
/// (LunaTranslator, Textractor WebSocket extensions, Agent, etc.).
///
/// Non-text JSON control frames (e.g. `{"type":"ping"}`) yield `None`.
pub fn extract_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.starts_with('{') || trimmed.starts_with('"') {
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            return extract_from_json(&value);
        }
    }

    Some(raw.to_owned())
}

fn extract_from_json(value: &Value) -> Option<String> {
    const KEYS: &[&str] = &["sentence", "text", "line", "content", "message", "data"];
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Object(map) => {
            for key in KEYS {
                if let Some(field) = map.get(*key) {
                    match field {
                        Value::String(s) => return Some(s.clone()),
                        Value::Object(_) => {
                            if let Some(nested) = extract_from_json(field) {
                                return Some(nested);
                            }
                        }
                        _ => {}
                    }
                }
            }
            None
        }
        _ => None,
    }
}

/// Strips control/zero-width characters and collapses redundant whitespace & blank lines
/// while keeping dialogue readable.
pub fn normalize_text(raw: &str) -> String {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();

    for line in unified.split('\n') {
        let mut cleaned = String::with_capacity(line.len());
        let mut prev_ascii_space = false;

        for c in line.chars() {
            if is_invisible_or_control(c) {
                continue;
            }
            if c == '\t' || c == ' ' {
                if !prev_ascii_space {
                    cleaned.push(' ');
                    prev_ascii_space = true;
                }
                continue;
            }
            prev_ascii_space = false;
            cleaned.push(c);
        }

        let trimmed = cleaned.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_owned());
        }
    }

    lines.join("\n")
}

fn is_invisible_or_control(c: char) -> bool {
    (c.is_control() && c != '\t' && c != '\n')
        || matches!(
            c,
            '\u{00AD}' // soft hyphen
                | '\u{200B}' // zero-width space
                | '\u{200C}' // ZWNJ
                | '\u{200D}' // ZWJ
                | '\u{2060}' // word joiner
                | '\u{FEFF}' // BOM
        )
}

/// Returns `true` for substantive Japanese/Latin reading characters:
/// Kanji, Hiragana, Katakana (including `ー` prolonged sound mark), and
/// ASCII/fullwidth alphanumerics. Excludes whitespace, punctuation (`「」『』、。！？…―・`)
/// and decorative brackets/symbols.
pub fn is_reading_char(c: char) -> bool {
    matches!(
        c,
        // Hiragana (excluding standalone combining marks)
        '\u{3041}'..='\u{3096}'
            | '\u{309D}'..='\u{309F}'
            // Katakana (excluding U+30FB middle dot '・', keeping U+30FC 'ー')
            | '\u{30A1}'..='\u{30FA}'
            | '\u{30FC}'..='\u{30FF}'
            // Katakana Phonetic Extensions
            | '\u{31F0}'..='\u{31FF}'
            // Halfwidth Katakana (excluding U+FF61..U+FF65 punctuation & middle dot)
            | '\u{FF66}'..='\u{FF9F}'
            // Kanji (CJK Unified Ideographs + Ext A + Compat + Ext B..G) & 々〆〇
            | '\u{3005}'..='\u{3007}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{323AF}'
            // Fullwidth Japanese alphanumerics (０-９, Ａ-Ｚ, ａ-ｚ)
            | '\u{FF10}'..='\u{FF19}'
            | '\u{FF21}'..='\u{FF3A}'
            | '\u{FF41}'..='\u{FF5A}'
    ) || c.is_ascii_alphanumeric()
}

/// Counts substantive reading characters in `text`.
pub fn count_reading_chars(text: &str) -> usize {
    text.chars().filter(|&c| is_reading_char(c)).count()
}

/// Drops empty payloads, exact consecutive repeats, and duplicate lines arriving within
/// the configured deduplication window (burst protection across overlapping hooks).
#[derive(Debug)]
pub struct LineDeduplicator {
    window: Duration,
    last_text: Option<String>,
    recent: VecDeque<(String, DateTime<Utc>)>,
}

impl LineDeduplicator {
    pub fn new(window_ms: u64) -> Self {
        Self {
            window: Duration::from_millis(window_ms),
            last_text: None,
            recent: VecDeque::new(),
        }
    }

    pub fn set_window_ms(&mut self, window_ms: u64) {
        self.window = Duration::from_millis(window_ms);
    }

    pub fn reset(&mut self) {
        self.last_text = None;
        self.recent.clear();
    }

    pub fn process(&mut self, raw: &str, now: DateTime<Utc>) -> Option<CleanedLine> {
        let extracted = extract_text(raw)?;
        let content = normalize_text(&extracted);
        if content.is_empty() {
            return None;
        }

        // Prune expired entries outside the dedup window.
        let window_ms = i64::try_from(self.window.as_millis()).unwrap_or(i64::MAX);
        while let Some((_, ts)) = self.recent.front() {
            let age_ms = (now - *ts).num_milliseconds();
            if age_ms > window_ms || age_ms < 0 {
                self.recent.pop_front();
            } else {
                break;
            }
        }

        // Drop exact consecutive duplicate regardless of elapsed time.
        if self.last_text.as_deref() == Some(content.as_str()) {
            return None;
        }

        // Drop burst duplicate seen recently within the configured window.
        if window_ms > 0 && self.recent.iter().any(|(prev, _)| prev == &content) {
            return None;
        }

        self.last_text = Some(content.clone());
        if self.recent.len() >= MAX_RECENT_ENTRIES {
            self.recent.pop_front();
        }
        self.recent.push_back((content.clone(), now));

        let char_count = count_reading_chars(&content);
        Some(CleanedLine { content, char_count })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;

    #[test]
    fn counts_only_substantive_reading_chars() {
        // 「今日はいい天気ですね！」 -> 今日はいい天気ですね = 10 chars (brackets & ! excluded)
        assert_eq!(count_reading_chars("「今日はいい天気ですね！」"), 10);

        // Katakana with prolonged sound mark ー counts, middle dot ・ does not.
        // コーヒー・タイム -> コ ー ヒ ー タ イ ム = 7
        assert_eq!(count_reading_chars("コーヒー・タイム"), 7);

        // Punctuation, ellipsis, dashes, whitespace, decorative brackets all count as 0.
        assert_eq!(count_reading_chars("　 「」『』、。！？…―・【】（）()[]\n\t "), 0);

        // Kanji iteration mark 々 and fullwidth/ASCII alphanumerics count.
        // 日々2026ＡＢ -> 日 々 2 0 2 6 Ａ Ｂ = 8
        assert_eq!(count_reading_chars("日々2026ＡＢ"), 8);

        // Realistic VN dialogue with speaker header and punctuation.
        // 【真由理】「トゥットゥルー♪　オカリン、おはよう！」
        // 真由理(3) + トゥットゥルー(7) + オカリン(4) + おはよう(4) = 18 (♪ excluded)
        assert_eq!(
            count_reading_chars("【真由理】「トゥットゥルー♪　オカリン、おはよう！」"),
            18
        );
    }

    #[test]
    fn extracts_plain_and_json_payloads() {
        assert_eq!(extract_text("こんにちは").as_deref(), Some("こんにちは"));
        assert_eq!(
            extract_text(r#"{"sentence":"おはよう"}"#).as_deref(),
            Some("おはよう")
        );
        assert_eq!(
            extract_text(r#"{"type":"line","data":{"text":"テスト"}}"#).as_deref(),
            Some("テスト")
        );
        assert_eq!(extract_text(r#"{"type":"ping"}"#), None);
        // Dialogue starting with `{` that isn't JSON still passes through.
        assert_eq!(extract_text("{not json} こんにちは").as_deref(), Some("{not json} こんにちは"));
    }

    #[test]
    fn normalizes_control_chars_and_blank_lines() {
        let raw = "\u{FEFF}  一行目\x07\r\n\r\n  二行目\u{200B}   テスト \r\n ";
        assert_eq!(normalize_text(raw), "一行目\n二行目 テスト");
    }

    #[test]
    fn deduplicates_bursts_and_consecutive_repeats() {
        let mut dedup = LineDeduplicator::new(200);
        let t0 = Utc::now();

        // First line accepted.
        let first = dedup.process("「おはよう」", t0).expect("first accepted");
        assert_eq!(first.content, "「おはよう」");
        assert_eq!(first.char_count, 4);

        // Immediate exact duplicate dropped.
        assert!(dedup.process("「おはよう」", t0 + ChronoDuration::milliseconds(40)).is_none());

        // Exact consecutive duplicate even after window dropped.
        assert!(dedup.process("「おはよう」", t0 + ChronoDuration::milliseconds(500)).is_none());

        // Different line accepted.
        assert!(dedup.process("「こんにちは」", t0 + ChronoDuration::milliseconds(550)).is_some());

        // Interleaved burst duplicate within 200ms of previous occurrence dropped.
        let t1 = t0 + ChronoDuration::milliseconds(600);
        assert!(dedup.process("ラインA", t1).is_some());
        assert!(dedup.process("ラインB", t1 + ChronoDuration::milliseconds(50)).is_some());
        assert!(dedup.process("ラインA", t1 + ChronoDuration::milliseconds(120)).is_none());

        // Same non-consecutive line after window expires is accepted.
        assert!(dedup.process("ラインA", t1 + ChronoDuration::milliseconds(300)).is_some());

        // Empty / control-only payloads dropped.
        assert!(dedup.process("   \r\n\u{200B} ", t1 + ChronoDuration::milliseconds(400)).is_none());
    }
}
