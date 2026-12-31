use super::{hiragana, invalid};
use crate::error::AppResult;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    New,
    Young,
    Mature,
    Mastered,
    Blacklisted,
}
#[derive(Debug, Serialize)]
pub struct Word(pub String, pub String, pub Level);

pub async fn merge(pool: &SqlitePool, words: Vec<Word>, source: &str) -> AppResult<u64> {
    let mut tx = pool.begin().await?;
    let mut count = 0;
    let now = Utc::now().to_rfc3339();
    for chunk in words.chunks(2000) {
        let rows: Vec<_> = chunk
            .iter()
            .map(|Word(lemma, reading, state)| {
                let lemma = lemma.trim();
                let reading = hiragana(reading.trim());
                (
                    lemma,
                    if reading == hiragana(lemma) {
                        String::new()
                    } else {
                        reading
                    },
                    state,
                )
            })
            .collect();
        count+=sqlx::query("INSERT INTO known_words(lemma,reading,state,source,updated_at,deleted_at)
            SELECT value->>0,value->>1,value->>2,?,?,NULL FROM json_each(?) WHERE value->>0!=''
            ON CONFLICT(lemma,reading) DO UPDATE SET state=excluded.state,source=excluded.source,updated_at=excluded.updated_at,deleted_at=NULL
            WHERE excluded.source='manual' OR known_words.deleted_at IS NOT NULL OR (known_words.source!='manual' AND
              instr('new young mature mastered blacklisted',excluded.state)>instr('new young mature mastered blacklisted',known_words.state))")
            .bind(source).bind(&now).bind(serde_json::to_string(&rows).map_err(invalid)?).execute(&mut *tx).await?.rows_affected();
    }
    if source == "jiten" {
        sqlx::query(
            "INSERT INTO app_settings(key,value) VALUES('jiten.vocabulary.synced','1')
            ON CONFLICT(key) DO UPDATE SET value='1',updated_at=CURRENT_TIMESTAMP",
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(count)
}

pub async fn unknown(
    pool: &sqlx::SqlitePool,
    text: &str,
) -> crate::error::AppResult<Vec<(usize, usize)>> {
    use super::morphology;
    // Before the first successful sync, use local Anki/manual knowledge.
    // The Reader labels this mode explicitly.
    let Some(spans) = morphology::analyze(text).await else {
        return Ok(vec![]);
    };
    let tokens: Vec<_> = spans
        .iter()
        .filter(|s| {
            matches!(
                s.pos.as_str(),
                "動詞" | "名詞" | "形容詞" | "形状詞" | "副詞" | "感動詞" | "代名詞"
            ) && !s.proper
        })
        .map(|s| (s.start, s.end, &s.lemma, &s.reading))
        .collect();
    // Require a Jiten entry. The absence of a frequency rank alone says
    // nothing about whether the reader has learned a word.
    Ok(sqlx::query_as::<_,(i64,i64)>("SELECT t.value->>0,t.value->>1 FROM json_each(?) t
        WHERE EXISTS (SELECT 1 FROM jiten_frequencies f WHERE f.word=t.value->>2)
        AND NOT EXISTS (SELECT 1 FROM known_words k WHERE k.lemma=t.value->>2 AND k.deleted_at IS NULL AND k.state!='new'
        AND (k.reading='' OR k.reading=t.value->>3 OR NOT EXISTS(SELECT 1 FROM jiten_frequencies f WHERE f.word=k.lemma AND f.reading=t.value->>3)))")
        .bind(serde_json::to_string(&tokens).map_err(invalid)?).fetch_all(pool).await?.into_iter().map(|(a,b)|(a as usize,b as usize)).collect())
}

pub async fn jiten_synced(pool: &SqlitePool) -> AppResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM app_settings WHERE key='jiten.vocabulary.synced')
        OR EXISTS(SELECT 1 FROM known_words WHERE source='jiten' AND deleted_at IS NULL)",
    )
    .fetch_one(pool)
    .await?)
}
