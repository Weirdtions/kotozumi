//! Rebuild per-novel memory from saved lines on demand. No second store of
//! private dialogue, stale records after deletion, or extra work on hover.
use crate::{
    dictionary::{invalid, lookup, morphology},
    error::AppResult,
};
use serde::Serialize;
use sqlx::SqlitePool;
use std::collections::{BTreeMap, HashSet};

#[derive(Serialize)]
pub(crate) struct Report {
    lines: usize,
    names: Vec<Name>,
    suggestions: Vec<Suggestion>,
}
#[derive(Serialize)]
struct Name {
    spelling: String,
    reading: String,
    count: usize,
    example: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Suggestion {
    line_id: i64,
    offset: usize,
    count: usize,
    example: String,
    entry: lookup::DictionaryMatch,
}
#[derive(Default)]
struct Evidence {
    count: usize,
    row: usize,
    offset: usize,
    name: bool,
}
type Index = BTreeMap<String, Evidence>;

fn index(lines: &[(i64, String)]) -> AppResult<(Index, Vec<Name>)> {
    let mut terms = Index::new();
    let mut names = BTreeMap::new();
    for (row, (_, line)) in lines.iter().enumerate() {
        let spans = morphology::tokenize(line).ok_or_else(|| invalid("Asakura unavailable"))?;
        let mut seen = HashSet::new();
        for (i, span) in spans.iter().enumerate() {
            let word = &span.lemma;
            if !word
                .chars()
                .any(|c| matches!(c,'ァ'..='ヺ'|'ぁ'..='ん'|'一'..='龯'))
            {
                continue;
            }
            let honorific = spans.get(i + 1).is_some_and(|s| {
                s.start == span.end
                    && matches!(
                        s.lemma.as_str(),
                        "さん" | "様" | "ちゃん" | "くん" | "君" | "先輩" | "先生"
                    )
            });
            let name = span.proper || (span.pos == "名詞" && honorific);
            if !name
                && !matches!(
                    span.pos.as_str(),
                    "動詞" | "名詞" | "形容詞" | "形状詞" | "副詞"
                )
            {
                continue;
            }
            if matches!(
                word.as_str(),
                "する"
                    | "いる"
                    | "ある"
                    | "なる"
                    | "こと"
                    | "もの"
                    | "よう"
                    | "これ"
                    | "それ"
                    | "ため"
                    | "さん"
                    | "ちゃん"
            ) {
                continue;
            }
            let e = terms.entry(word.clone()).or_insert_with(|| Evidence {
                row,
                offset: span.start,
                ..Default::default()
            });
            if seen.insert(word) {
                e.count += 1;
            }
            if name {
                e.name = true;
                names.entry(word.clone()).or_insert_with(|| Name {
                    spelling: word.clone(),
                    reading: span.reading.clone(),
                    count: 0,
                    example: line.clone(),
                });
            }
        }
    }
    let mut names: Vec<_> = names.into_values().collect();
    for n in &mut names {
        n.count = terms[&n.spelling].count;
    }
    names.sort_by_key(|n| std::cmp::Reverse(n.count));
    names.truncate(20);
    terms.retain(|_, e| !e.name && e.count >= 2);
    Ok((terms, names))
}

pub(crate) async fn report(pool: &SqlitePool, vn_id: i64) -> AppResult<Report> {
    let lines: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id,content FROM text_lines WHERE vn_id=? AND length(CAST(content AS BLOB))<=8192
         ORDER BY captured_at DESC,id DESC LIMIT 300",
    )
    .bind(vn_id)
    .fetch_all(pool)
    .await?;
    let (lines, terms, names) = tokio::task::spawn_blocking(move || {
        index(&lines).map(|(terms, names)| (lines, terms, names))
    })
    .await
    .map_err(invalid)??;
    // Prefer repeated encounters, then common VN vocabulary. A missing
    // frequency list still permits suggestions from the bundled dictionary.
    let counts: Vec<_> = terms.iter().map(|(word, e)| (word, e.count)).collect();
    let ranked: Vec<String> = sqlx::query_scalar(
        "WITH candidates AS (SELECT value->>0 AS word,value->>1 AS n FROM json_each(?)),
         ranked AS (SELECT word,n,(SELECT min(coalesce(f.vn_rank,f.global_rank))
         FROM jiten_frequencies f WHERE f.word=c.word) AS rank FROM candidates c
         WHERE NOT EXISTS (SELECT 1 FROM known_words k WHERE k.lemma=c.word
         AND k.deleted_at IS NULL AND (k.state!='new' OR k.source='anki'))
         AND c.word NOT IN (SELECT json_extract(value,'$.entry.expression') FROM app_settings
         WHERE key GLOB 'mining.pending.*' AND json_valid(value)
         AND json_extract(value,'$.entry.expression') IS NOT NULL))
         SELECT word FROM ranked ORDER BY min(n,12)*2 +
         CASE WHEN rank<=2000 THEN 4 WHEN rank<=10000 THEN 2 ELSE 0 END DESC,
         rank IS NULL,rank,n DESC,word LIMIT 40",
    )
    .bind(serde_json::to_string(&counts).map_err(invalid)?)
    .fetch_all(pool)
    .await?;
    let mut suggestions = Vec::new();
    for word in ranked {
        let evidence = &terms[&word];
        let (line_id, text) = &lines[evidence.row];
        let selection = lookup::at_cursor(pool, text, evidence.offset).await?;
        let Some(entry) = selection.matches.into_iter().next() else {
            continue;
        };
        if entry.expression != word
            || entry.in_anki
            || entry.known_state != "new"
            || entry.glosses.is_empty()
        {
            continue;
        }
        suggestions.push(Suggestion {
            line_id: *line_id,
            offset: selection.start,
            count: evidence.count,
            example: text.clone(),
            entry,
        });
        if suggestions.len() == 8 {
            break;
        }
    }
    Ok(Report {
        lines: lines.len(),
        names,
        suggestions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::bundled;
    #[test]
    fn counts_distinct_lines_and_keeps_proper_names_separate() {
        let (terms, names) = index(&[
            (1, "リリス、リリス。猫を見た。".into()),
            (2, "リリスは猫が好き。".into()),
        ])
        .unwrap();
        assert_eq!(terms["猫"].count, 2);
        assert!(!terms.contains_key("リリス"));
        let n = names.iter().find(|n| n.spelling == "リリス").unwrap();
        assert_eq!((&*n.reading, n.count), ("りりす", 2));
    }

    #[tokio::test]
    async fn real_dictionary_context_and_per_novel_recommendations() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::connect(&dir.path().join("study.db"))
            .await
            .unwrap();
        bundled::seed(&db).await.unwrap();
        for (text, cue, reading, fragment) in [
            ("🌸ドアが開いた。", "ドアが", "あく", "open"),
            ("切符を切った。", "切符を", "きる", "ticket"),
            ("カードを引いた。", "カードを", "ひく", "card"),
            ("本を開いた。", "本を", "ひらく", "open"),
            ("会議を開く。", "会議を", "ひらく", "meeting"),
            ("先生に聞いた。", "先生に", "きく", "to ask"),
            ("音楽を聞く。", "音楽を", "きく", "listen"),
            ("ピアノを弾く。", "ピアノを", "ひく", "to play"),
            ("別れは辛い。", "別れは", "つらい", "painful"),
            ("カレーは辛い。", "カレーは", "からい", "spicy"),
        ] {
            let at = text.trim_end_matches('。').chars().count() - 1;
            let sel = lookup::at_cursor(&db, text, at).await.unwrap();
            let m = &sel.matches[0];
            assert_eq!(m.context_cue.as_deref(), Some(cue), "{text} {m:?}");
            assert_eq!(m.reading, reading, "{text}");
            assert!(m.glosses[0].contains(fragment), "{text} {m:?}");
            assert_eq!(
                text.chars()
                    .skip(sel.start)
                    .take(m.match_len)
                    .collect::<String>(),
                m.matched_text
            );
        }
        let phrase = lookup::at_cursor(&db, "切符を切る。", 4).await.unwrap();
        assert_eq!(phrase.matches[0].expression, "切符を切る");
        assert!(phrase.matches[0].context_cue.is_none());
        let neutral = lookup::at_cursor(&db, "音楽を。聞く", 4).await.unwrap();
        assert!(neutral.matches[0].context_cue.is_none());
        sqlx::raw_sql("INSERT INTO vns(id,title,exe_path) VALUES (1,'A',''),(2,'B','');
          INSERT INTO reading_sessions(id,vn_id,started_at) VALUES(1,1,'2026'),(2,2,'2026');
          INSERT INTO text_lines(session_id,vn_id,content,captured_at) VALUES
          (1,1,'リリスは猫と犬を見た。','01'),(1,1,'猫と犬を見る。','02'),(2,2,'リリスは猫と犬を見た。','03');
          INSERT INTO jiten_frequencies(word,reading,vn_rank) VALUES ('犬','いぬ',10);").execute(&db).await.unwrap();
        assert!(report(&db, 2).await.unwrap().suggestions.is_empty());
        let first = report(&db, 1).await.unwrap();
        assert_eq!(
            first
                .names
                .iter()
                .find(|n| n.spelling == "リリス")
                .unwrap()
                .count,
            1
        );
        assert_eq!(first.suggestions[0].entry.expression, "犬");
        assert!(first
            .suggestions
            .iter()
            .any(|s| s.entry.expression == "見る" && s.count == 2));
        sqlx::query("INSERT INTO app_settings(key,value) VALUES ('mining.pending.test',?)")
            .bind(serde_json::json!({"entry":first.suggestions[0].entry}).to_string())
            .execute(&db)
            .await
            .unwrap();
        assert!(!report(&db, 1)
            .await
            .unwrap()
            .suggestions
            .iter()
            .any(|s| s.entry.expression == "犬"));
        sqlx::query("DELETE FROM app_settings WHERE key='mining.pending.test'")
            .execute(&db)
            .await
            .unwrap();
        sqlx::raw_sql("INSERT INTO known_words(lemma,reading,state,source,updated_at) VALUES ('猫','','mature','jiten','1'),('犬','いぬ','young','anki','1'),('見る','','blacklisted','manual','1')").execute(&db).await.unwrap();
        assert!(report(&db, 1).await.unwrap().suggestions.is_empty());
        sqlx::query("DELETE FROM text_lines WHERE vn_id=1")
            .execute(&db)
            .await
            .unwrap();
        assert!(report(&db, 1).await.unwrap().names.is_empty());
        db.close().await;
    }
}
