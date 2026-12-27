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
    tx.commit().await?;
    Ok(count)
}
