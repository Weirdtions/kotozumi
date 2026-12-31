use super::{
    deinflector::{candidates, compatible, Candidate},
    hiragana, invalid,
    morphology::Span,
};
use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryMatch {
    #[serde(default)]
    pub context_cue: Option<String>,
    #[serde(default)]
    pub ruby: Vec<(String, String)>,
    #[serde(default)]
    pub morphemes: Vec<String>,
    pub matched_text: String,
    pub match_len: usize,
    pub expression: String,
    pub reading: String,
    #[serde(skip_deserializing)]
    pub deinflection_chain: Vec<&'static str>,
    pub pos_tags: Vec<String>,
    pub glosses: Vec<String>,
    pub jiten_global_rank: Option<i64>,
    pub jiten_vn_rank: Option<i64>,
    pub known_state: String,
    #[serde(default)]
    pub in_anki: bool,
}

// CROSS JOIN fixes the small prefix set as the outer loop, including before ANALYZE.
const QUERY:&str="SELECT i.term,e.*,f.global_rank,f.vn_rank,
 (coalesce(k.source='anki',0) OR coalesce(w.source='anki',0)) AS in_anki,
 CASE WHEN k.source='manual' THEN k.state WHEN w.source='manual' THEN w.state
 WHEN instr('new young mature mastered blacklisted',coalesce(k.state,'new')) > instr('new young mature mastered blacklisted',coalesce(w.state,'new')) THEN k.state ELSE coalesce(w.state,'new') END AS known
 FROM json_each(?) p CROSS JOIN dict_lookup_index i ON i.term=p.value
 JOIN dict_entries e ON e.id=i.entry_id
 LEFT JOIN jiten_frequencies f ON f.word=e.expression AND f.reading=coalesce(e.reading_key,nullif(e.reading,''),e.expression)
 LEFT JOIN known_words k ON k.lemma=e.expression AND k.reading=coalesce(e.reading_key,e.reading) AND k.deleted_at IS NULL
 LEFT JOIN known_words w ON w.lemma=e.expression AND w.reading='' AND w.deleted_at IS NULL";

pub async fn lookup(
    pool: &SqlitePool,
    text: &str,
    offset: usize,
) -> AppResult<Vec<DictionaryMatch>> {
    search(pool, text, offset, false).await
}

// With an established word boundary, shorter prefixes would be discarded
// after the query. Skip their deinflection and dictionary joins altogether.
async fn search(
    pool: &SqlitePool,
    text: &str,
    offset: usize,
    whole: bool,
) -> AppResult<Vec<DictionaryMatch>> {
    let window: String = text
        .chars()
        .skip(offset)
        .take(16)
        .take_while(|c| !c.is_whitespace())
        .collect();
    let mut terms: HashMap<String, Vec<(&str, usize, Candidate)>> = HashMap::new();
    for (idx, (start, c)) in window
        .char_indices()
        .enumerate()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .take(if whole { 1 } else { 16 })
    {
        let prefix = &window[..start + c.len_utf8()];
        for candidate in candidates(&hiragana(prefix)) {
            terms
                .entry(candidate.term.clone())
                .or_default()
                .push((prefix, idx + 1, candidate));
        }
    }
    if terms.is_empty() {
        return Ok(vec![]);
    }
    let keys = serde_json::to_string(&terms.keys().collect::<Vec<_>>()).map_err(invalid)?;
    let rows = sqlx::query(QUERY).bind(keys).fetch_all(pool).await?;
    let mut results = vec![];
    for row in rows {
        let tags: Vec<String> = serde_json::from_str(row.try_get("pos_tags")?).map_err(invalid)?;
        let Some((matched, len, c)) = terms[row.try_get::<&str, _>("term")?]
            .iter()
            .find(|(_, _, c)| compatible(c.pos, &tags))
        else {
            continue;
        };
        let m = DictionaryMatch {
            context_cue: None,
            ruby: vec![],
            morphemes: vec![],
            matched_text: matched.to_string(),
            match_len: *len,
            expression: row.try_get("expression")?,
            reading: row.try_get("reading")?,
            deinflection_chain: c.chain.clone(),
            pos_tags: tags,
            glosses: serde_json::from_str(row.try_get("glosses")?).map_err(invalid)?,
            jiten_global_rank: row.try_get("global_rank")?,
            jiten_vn_rank: row.try_get("vn_rank")?,
            known_state: row.try_get("known")?,
            in_anki: row.try_get("in_anki")?,
        };
        let exact = m.expression == *matched || m.reading == *matched;
        let score: i64 = row.try_get("score")?;
        let id: i64 = row.try_get("id")?;
        results.push((
            (
                16 - len,
                !exact,
                !c.chain.is_empty(),
                m.jiten_vn_rank.unwrap_or(i64::MAX),
                m.jiten_global_rank.unwrap_or(i64::MAX),
                std::cmp::Reverse(score),
                id,
            ),
            m,
        ));
    }
    results.sort_unstable_by_key(|r| r.0);
    let mut seen = HashSet::new();
    Ok(results
        .into_iter()
        .filter(|(key, _)| seen.insert(key.6))
        .map(|(_, mut m)| {
            m.ruby = super::ruby::split(&m.expression, &m.reading);
            m
        })
        .collect())
}

/// The highlighted span and the Anki sentence must start at the same
/// character, even when the pointer is over an inflection.
#[derive(Serialize)]
pub struct Selection {
    pub start: usize,
    pub matches: Vec<DictionaryMatch>,
}

/// Prefer lexical boundaries from the whole sentence, even over a suffix
/// that is a valid standalone dictionary expression.
pub async fn at_cursor(pool: &SqlitePool, text: &str, at: usize) -> AppResult<Selection> {
    if text
        .chars()
        .nth(at)
        .is_some_and(crate::texthook::cleaner::is_reading_char)
    {
        if let Some(spans) = super::morphology::analyze(text).await {
            if let Some(idx) = spans.iter().position(|s| s.start <= at && at < s.end) {
                if let Some(mut selection) = from_analysis(pool, text, &spans, idx).await? {
                    crate::haruhi::rank(text, &mut selection);
                    crate::haruhi::noun_hint(pool, &spans, idx, &mut selection).await;
                    return Ok(selection);
                }
            }
        }
    }
    let mut selection = rule_selection(pool, text, at).await?;
    crate::haruhi::rank(text, &mut selection);
    Ok(selection)
}

// A dictionary expression may span multiple Sudachi units. Match only whole
// units and require an explicit expression tag, never a suffix of a verb.
async fn expression(
    pool: &SqlitePool,
    chars: &[char],
    spans: &[Span],
    idx: usize,
) -> AppResult<Option<Selection>> {
    let mut phrases = Vec::new();
    for left in idx.saturating_sub(4)..=idx {
        let start = spans[left].start;
        for right in spans.iter().take(left + 5).skip(idx.max(left + 1)) {
            let end = right.end;
            if end > chars.len()
                || end - start > 16
                || !chars[start..end]
                    .iter()
                    .copied()
                    .all(crate::texthook::cleaner::is_reading_char)
            {
                break;
            }
            phrases.push((chars[start..end].iter().collect::<String>(), start));
        }
    }
    if phrases.is_empty() {
        return Ok(None);
    }
    let found: Option<(String, i64)> = sqlx::query_as(
        "SELECT e.expression,json_extract(p.value,'$[1]') FROM json_each(?) p
        CROSS JOIN dict_lookup_index i ON i.term=json_extract(p.value,'$[0]')
        JOIN dict_entries e ON e.id=i.entry_id AND e.expression=i.term
        WHERE EXISTS (SELECT 1 FROM json_each(e.pos_tags) WHERE value='exp')
        ORDER BY length(e.expression) DESC, e.score DESC, e.id LIMIT 1",
    )
    .bind(serde_json::to_string(&phrases).map_err(invalid)?)
    .fetch_optional(pool)
    .await?;
    if let Some((phrase, start)) = found {
        let mut matches = search(pool, &phrase, 0, true).await?;
        matches.retain(|m| m.matched_text == phrase);
        if !matches.is_empty() {
            return Ok(Some(Selection {
                start: start as usize,
                matches,
            }));
        }
    }
    Ok(None)
}

async fn from_analysis(
    pool: &SqlitePool,
    text: &str,
    spans: &[Span],
    idx: usize,
) -> AppResult<Option<Selection>> {
    let span = &spans[idx];
    let chars: Vec<_> = text.chars().collect();
    let Some(slice) = chars.get(span.start..span.end) else {
        return Ok(None);
    };
    let surface: String = slice.iter().collect();
    let len = slice.len();
    if !span.proper {
        if let Some(selection) = expression(pool, &chars, spans, idx).await? {
            return Ok(Some(selection));
        }
    }
    let mut matches = search(pool, &surface, 0, true).await?;
    matches.retain(|m| m.match_len == len);
    if span.proper && !matches.iter().any(|m| m.expression == surface) {
        let mut name = kana_entry(pool, surface.clone(), len, Some(&span.reading)).await?;
        name.pos_tags = vec!["固有名詞".into()];
        matches.insert(0, name);
    } else if span.pos == "助詞" {
        if let Some(i) = matches
            .iter()
            .position(|m| m.pos_tags.iter().any(|t| t == "prt"))
        {
            matches.swap(0, i);
            if matches[0].expression != surface {
                let mut particle = kana_entry(pool, surface.clone(), len, None).await?;
                particle.pos_tags = vec!["prt".into()];
                particle.glosses = std::mem::take(&mut matches[0].glosses);
                matches[0] = particle;
            }
            if surface == "の" {
                let question = matches!(chars.get(span.end), Some('?' | '？'));
                matches[0]
                    .glosses
                    .sort_by_key(|g| !g.contains(if question { "question" } else { "emphasis" }));
            }
        }
    } else {
        // Sudachi supplies lemmas even for inflections outside the rule
        // graph. Keep its match anchored to the original OCR characters.
        if span.lemma != surface
            && !span.lemma.is_empty()
            && !matches.iter().any(|m| m.expression == span.lemma)
        {
            let mut base = search(pool, &span.lemma, 0, true).await?;
            base.retain(|m| {
                m.matched_text == span.lemma
                    && (m.expression == span.lemma || m.reading == span.lemma)
            });
            for m in &mut base {
                m.matched_text = surface.clone();
                m.match_len = len;
            }
            matches.extend(base);
        }
        matches.sort_by_key(|m| {
            let pos = m.pos_tags.iter().any(|t| match span.pos.as_str() {
                "動詞" => t.starts_with('v'),
                "形容詞" => t.starts_with("adj-i"),
                "副詞" => t == "adv",
                "名詞" => t == "n",
                _ => true,
            });
            (
                !pos,
                m.expression != span.lemma,
                hiragana(&m.reading) != span.reading,
            )
        });
    }
    if matches.is_empty() {
        return Ok(None);
    }
    for m in &mut matches {
        if span.parts.len() > 1 {
            m.morphemes = span.parts.clone();
        }
    }
    Ok(Some(Selection {
        start: span.start,
        matches,
    }))
}

async fn rule_selection(pool: &SqlitePool, text: &str, at: usize) -> AppResult<Selection> {
    let chars: Vec<_> = text.chars().collect();
    let mut best = Selection {
        start: at,
        matches: vec![],
    };
    if at >= chars.len() || !crate::texthook::cleaner::is_reading_char(chars[at]) {
        return Ok(best);
    }
    let katakana = |c: char| matches!(c, 'ァ'..='ヺ' | 'ー');
    let mut start = at;
    while start > 0
        && at - start < 15
        && crate::texthook::cleaner::is_reading_char(chars[start - 1])
    {
        start -= 1;
    }
    let question = matches!(chars.get(at + 1), Some('?' | '？'));
    let final_no = chars[at] == 'の'
        && (question
            || chars
                .get(at + 1)
                .is_none_or(|c| !crate::texthook::cleaner::is_reading_char(*c)));
    let mut after_past = false;
    for offset in (start..=at).rev() {
        let mut hits = lookup(pool, text, offset).await?;
        if final_no
            && hits.iter().any(|m| {
                offset + m.match_len == at
                    && m.deinflection_chain.iter().any(|s| s.ends_with("past"))
            })
        {
            after_past = true;
        }
        hits.retain(|m| offset + m.match_len > at);
        if hits.first().is_some_and(|m| {
            best.matches.first().is_none_or(|b| {
                m.match_len > b.match_len
                    || (b.matched_text == "たの"
                        && m.match_len == 2
                        && m.deinflection_chain.contains(&"past"))
            })
        }) {
            best = Selection {
                start: offset,
                matches: hits,
            };
        }
    }
    // A sentence-final question particle cannot also consume the preceding
    // verb's past suffix. Prefer the particle over homophones such as 野.
    if after_past {
        let mut matches = lookup(pool, text, at).await?;
        if let Some(i) = matches
            .iter()
            .position(|m| m.pos_tags.iter().any(|p| p == "prt"))
        {
            matches.swap(0, i);
            let mut particle = kana_entry(pool, "の".into(), 1, None).await?;
            particle.pos_tags = vec!["prt".into()];
            particle.glosses = std::mem::take(&mut matches[0].glosses);
            particle
                .glosses
                .sort_by_key(|g| !g.contains(if question { "question" } else { "emphasis" }));
            matches[0] = particle;
            return Ok(Selection { start: at, matches });
        }
    }
    if katakana(chars[at]) {
        let mut left = at;
        while left > 0 && katakana(chars[left - 1]) {
            left -= 1
        }
        let right = at + chars[at..].iter().take_while(|&&c| katakana(c)).count();
        let len = right - left;
        // Keep an unknown katakana label intact instead of defining a
        // substring of a character name. Real dictionary spans win.
        if (2..=16).contains(&len) && best.matches.first().is_none_or(|m| m.match_len < len) {
            let name: String = chars[left..right].iter().collect();
            return Ok(Selection {
                start: left,
                matches: vec![kana_entry(pool, name, len, None).await?],
            });
        }
    }
    Ok(best)
}

async fn kana_entry(
    pool: &SqlitePool,
    expression: String,
    match_len: usize,
    proper: Option<&str>,
) -> AppResult<DictionaryMatch> {
    let reading = proper
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| hiragana(&expression));
    let row = sqlx::query(
        "SELECT f.global_rank,f.vn_rank,k.state,k.source,
        (SELECT value FROM app_settings WHERE key='app.ui_language') AS lang FROM (SELECT 1)
        LEFT JOIN jiten_frequencies f ON f.word=? AND f.reading IN (?,?,'')
        LEFT JOIN known_words k ON k.lemma=? AND k.reading IN ('',?) AND k.deleted_at IS NULL
        ORDER BY f.reading=? DESC, k.reading='' DESC LIMIT 1",
    )
    .bind(&expression)
    .bind(&reading)
    .bind(&expression)
    .bind(&expression)
    .bind(&reading)
    .bind(&reading)
    .fetch_one(pool)
    .await?;
    let lang = row.try_get::<Option<String>, _>("lang")?;
    let gloss = if proper.is_some() {
        match lang.as_deref() {
            Some("es") => "Nombre propio",
            Some("ja") => "固有名詞",
            _ => "Proper noun",
        }
    } else {
        match lang.as_deref() {
            Some("es") => "Posible nombre o palabra en katakana sin entrada",
            Some("ja") => "人名または辞書にないカタカナ語の可能性があります",
            _ => "Possible name or unlisted katakana word",
        }
    };
    Ok(DictionaryMatch {
        morphemes: vec![],
        context_cue: None,
        ruby: super::ruby::split(&expression, &reading),
        matched_text: expression.clone(),
        match_len,
        expression,
        glosses: vec![format!("{reading} · {gloss}")],
        reading,
        deinflection_chain: vec![],
        pos_tags: vec![],
        jiten_global_rank: row.try_get("global_rank")?,
        jiten_vn_rank: row.try_get("vn_rank")?,
        known_state: row
            .try_get::<Option<String>, _>("state")?
            .unwrap_or_else(|| "new".into()),
        in_anki: row.try_get::<Option<String>, _>("source")?.as_deref() == Some("anki"),
    })
}
