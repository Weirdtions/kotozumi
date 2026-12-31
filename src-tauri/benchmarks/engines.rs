//! Feature-only probes of the internal engines, independent of the Tauri UI.
use crate::dictionary::{hiragana, lookup, morphology, ruby};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::{hint::black_box, time::Instant};
#[path = "stateful.rs"]
mod stateful;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn timed<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let t = Instant::now();
    let output = black_box(f());
    (output, t.elapsed().as_nanos() as u64)
}

pub async fn measure(engine: &str, db: &SqlitePool, out: &mut Vec<Value>) -> Result<()> {
    if engine == "all" || engine == "asakura" || engine == "tsukasa" {
        for row in include_str!("japanese.tsv").lines() {
            let fields: Vec<_> = row.split('\t').collect();
            let [id, _, text, offset, surface, lemma, group] = fields[..] else {
                panic!("invalid annotation")
            };
            let start = offset.parse::<usize>()?;
            let end = start + surface.chars().count();
            if engine != "tsukasa" {
                let (tokens, ns) = timed(|| morphology::tokenize(text));
                let tokens = tokens.ok_or("Sudachi unavailable")?;
                let found = tokens.iter().find(|s| s.start < end && s.end >= end);
                out.push(json!({"metric":"segment","id":id,"group":group,"ns":ns,"want":[start,end,lemma],
                    "got":found.map(|s|(s.start,s.end,&s.lemma))}));
            }
            if engine != "asakura" {
                // Oracle lemma isolates dictionary retrieval from segmentation.
                let t = Instant::now();
                let matches = lookup::lookup(db, lemma, 0).await?;
                let ns = t.elapsed().as_nanos() as u64;
                out.push(
                    json!({"metric":"dictionary","id":id,"group":group,"ns":ns,"want":lemma,
                    "got":matches.first().map(|m|&m.expression),
                    "hit":matches.iter().any(|m|m.expression==lemma && !m.glosses.is_empty())}),
                );
            }
        }
    }
    if engine == "all" || engine == "tsukasa" {
        for (id, row) in include_str!("ruby.tsv").lines().enumerate() {
            let mut fields = row.split('\t');
            let term = fields.next().unwrap();
            let reading = fields.next().unwrap();
            let want = fields.next().unwrap();
            let (_, ns) = timed(|| {
                for _ in 0..64 {
                    black_box(ruby::split(black_box(term), reading));
                }
            });
            let got = ruby::split(term, reading)
                .into_iter()
                .map(|(base, r)| format!("{base}:{r}"))
                .collect::<Vec<_>>()
                .join("|");
            out.push(
                json!({"metric":"ruby_split","id":id,"term":term,"ns":ns/64,"want":want,"got":got}),
            );
        }
    }
    if engine == "all" || engine == "miyuki" {
        miyuki(out);
    }
    if engine == "all" || engine == "haruhi" {
        haruhi(db, out).await?;
    }
    if engine == "all" || engine == "kyon" {
        stateful::kyon(out);
    }
    if engine == "all" || engine == "kagami" {
        stateful::kagami(out)?;
    }
    Ok(())
}

fn miyuki(out: &mut Vec<Value>) {
    for (id, row) in include_str!("correction.tsv").lines().enumerate() {
        let cols: Vec<_> = row.split('\t').collect();
        let [group, text, weak, alt, want] = cols[..] else {
            panic!("invalid correction")
        };
        let index = text.chars().position(|c| weak.starts_with(c)).unwrap();
        for vertical in [false, true] {
            let score = if group == "strong" { 0.95 } else { 0.48 };
            let (got, ns) = timed(|| {
                crate::commands::ocr::replay(
                    text,
                    index,
                    alt.chars().next().unwrap(),
                    score,
                    vertical,
                )
            });
            out.push(json!({"metric":"correction","id":id,"group":group,"vertical":vertical,"input":text,"ns":ns,"want":want,"got":got}));
        }
    }
}

async fn haruhi(db: &SqlitePool, out: &mut Vec<Value>) -> Result<()> {
    for (id, row) in include_str!("senses.tsv").lines().enumerate() {
        let fields: Vec<_> = row.split('\t').collect();
        let [left, word, reading, fragment] = fields[..] else {
            panic!("invalid sense")
        };
        let text = format!("{left}{word}。");
        let start = left.chars().count();
        let spans = morphology::tokenize(&text).ok_or("no spans")?;
        let idx = spans.iter().position(|s| s.start == start);
        let mut sel = lookup::Selection {
            start,
            matches: lookup::lookup(db, word, 0).await?,
        };
        sel.matches
            .retain(|m| m.expression == word && m.matched_text == word);
        let correct = |s: &lookup::Selection| {
            s.matches.first().is_some_and(|m| {
                if reading == "-" {
                    m.context_cue.is_none()
                } else {
                    hiragana(&m.reading) == reading
                        && m.glosses
                            .first()
                            .is_some_and(|g| g.to_lowercase().contains(fragment))
                }
            })
        };
        let before = correct(&sel);
        let initial = serde_json::to_value(&sel)?;
        let t = Instant::now();
        crate::haruhi::rank(&text, &mut sel);
        if let Some(idx) = idx {
            crate::haruhi::noun_hint(db, &spans, idx, &mut sel).await;
        }
        let ns = t.elapsed().as_nanos() as u64;
        let hit = correct(&sel) && (reading != "-" || serde_json::to_value(&sel)? == initial);
        out.push(
            json!({"metric":"sense","id":id,"group":if reading=="-"{"neutral"}else{"cue"},
            "text":text,"ns":ns,"before":before,"hit":hit,"want":[reading,fragment],
            "got":sel.matches.first().map(|m|(&m.reading,m.glosses.first(),&m.context_cue))}),
        );
    }
    sqlx::raw_sql("INSERT INTO vns(id,title,exe_path) VALUES(2,'Study','');
      INSERT INTO reading_sessions(id,vn_id,started_at) VALUES(2,2,'2026');
      DELETE FROM known_words WHERE lemma IN ('猫','犬','見る');
      WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<300)
      INSERT INTO text_lines(session_id,vn_id,content,captured_at)
      SELECT 2,2,CASE WHEN n%2=0 THEN 'リリスは猫と犬を見た。' ELSE '犬と猫を見る。' END,printf('%04d',n) FROM seq;").execute(db).await?;
    for group in ["fresh", "queued", "learned"] {
        match group {
            "queued" => {
                sqlx::query(
                    "INSERT INTO app_settings(key,value) VALUES('mining.pending.example',?)",
                )
                .bind(json!({"entry":{"expression":"犬"}}).to_string())
                .execute(db)
                .await?;
            }
            "learned" => {
                sqlx::raw_sql("INSERT INTO known_words(lemma,state,source,updated_at) VALUES ('猫','mature','jiten','1'),('見る','blacklisted','manual','1')").execute(db).await?;
            }
            _ => {}
        }
        for id in 0..10 {
            let t = Instant::now();
            let report = crate::haruhi::report(db, 2).await?;
            let ns = t.elapsed().as_nanos() as u64;
            let v = serde_json::to_value(report)?;
            let mut got: Vec<_> = v["suggestions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["entry"]["expression"].as_str().unwrap())
                .collect();
            got.sort();
            let want = match group {
                "fresh" => vec!["犬", "猫", "見る"],
                "queued" => vec!["猫", "見る"],
                _ => vec![],
            };
            let names = v["names"].as_array().unwrap();
            let hit = got == want
                && v["lines"] == 300
                && names.len() == 1
                && names[0]["spelling"] == "リリス"
                && names[0]["count"] == 150;
            out.push(json!({"metric":"study","id":id,"group":group,"ns":ns,"want":want,"got":got,"hit":hit,"names":names}));
        }
    }
    Ok(())
}
