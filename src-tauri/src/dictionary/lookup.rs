use super::{
    deinflector::{candidates, compatible, Candidate},
    hiragana, invalid,
};
use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryMatch {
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
        .map(|(_, m)| m)
        .collect())
}
