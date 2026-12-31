//! Offline release measurements. Run through benchmarks/run.py.
use kotozumi_lib::{
    commands::ocr::benchmark_dialogue,
    db::{self, Repository},
    dictionary::{bundled, deinflector, hiragana, lookup, morphology, vocabulary},
};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::{hint::black_box, path::PathBuf, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn nanos(t: Instant) -> u64 {
    t.elapsed().as_nanos() as u64
}

async fn prepare(pool: &SqlitePool) -> Result<()> {
    bundled::seed(pool).await?;
    sqlx::raw_sql(include_str!("../benchmarks/seed.sql"))
        .execute(pool)
        .await?;
    let size: i64 = sqlx::query_scalar("SELECT count(*) FROM known_words")
        .fetch_one(pool)
        .await?;
    assert_eq!(size, 50000);
    Ok(())
}

async fn language(
    pool: &SqlitePool,
    rows: &mut Vec<Value>,
    cursor: bool,
    rules: bool,
) -> Result<()> {
    let mut count = 0;
    for line in include_str!("../benchmarks/japanese.tsv").lines() {
        let cols: Vec<_> = line.split('\t').collect();
        let [id, _, text, pos, surface, lemma, group] = cols[..] else {
            panic!("bad fixture")
        };
        let start: usize = pos.parse()?;
        let len = surface.chars().count();
        assert_eq!(
            text.chars().skip(start).take(len).collect::<String>(),
            surface
        );
        count += 1;
        if cursor {
            let at = start + len - 1;
            let t = Instant::now();
            let sel = lookup::at_cursor(pool, text, at).await?;
            let ns = nanos(t);
            let top = sel.matches.first();
            rows.push(json!({"metric":"lookup","group":group,"id":id,"ns":ns,"want":lemma,
            "got":top.map(|m| &m.expression),"span":sel.start==start && top.is_some_and(|m|m.match_len==len),
            "surface":top.map(|m| &m.matched_text)}));
        }
        if !rules {
            continue;
        }
        // Batch the much smaller rule engine to amortize clock overhead.
        let t = Instant::now();
        for _ in 0..32 {
            black_box(deinflector::candidates(&hiragana(black_box(surface))));
        }
        let ns = nanos(t) / 32;
        let hits = deinflector::candidates(&hiragana(surface));
        rows.push(json!({"metric":"rules","group":group,"id":id,"ns":ns,
            "hit":hits.iter().any(|m|m.term==hiragana(lemma))}));
    }
    assert_eq!(count, 300);
    Ok(())
}

async fn storage(pool: &SqlitePool, rows: &mut Vec<Value>) -> Result<()> {
    let repo = Repository::new(pool.clone());
    let text = include_str!("../benchmarks/japanese.tsv")
        .lines()
        .take(24)
        .map(|r| r.split('\t').nth(2).unwrap())
        .collect::<String>();
    for i in 0..=30 {
        let t = Instant::now();
        let coverage: (i64, i64, i64, i64) =
            sqlx::query_as(include_str!("../benchmarks/coverage.sql"))
                .fetch_one(pool)
                .await?;
        let c = nanos(t);
        assert_eq!(coverage, (5000, 10000, 59989, 120000));
        let t = Instant::now();
        let counts: Vec<(String, i64)> = sqlx::query_as(
            "SELECT state,count(*) FROM known_words WHERE deleted_at IS NULL GROUP BY state ORDER BY state",
        )
        .fetch_all(pool)
        .await?;
        let k = nanos(t);
        assert_eq!(counts.len(), 5);
        assert!(counts.iter().all(|(_, n)| *n == 10_000));
        let t = Instant::now();
        let history = repo.list_recent_lines(None, 200).await?;
        let h = nanos(t);
        assert_eq!(history.len(), 200);
        let t = Instant::now();
        let ranges = vocabulary::unknown(pool, &text).await?;
        let u = nanos(t);
        if i != 0 {
            for (metric, ns, value) in [
                ("coverage", c, json!(coverage)),
                ("states", k, json!(counts)),
                (
                    "history",
                    h,
                    json!(history.iter().map(|r| r.id).collect::<Vec<_>>()),
                ),
                ("unknown", u, json!(ranges)),
            ] {
                rows.push(json!({"metric":metric,"ns":ns,"value":value}));
            }
        }
    }
    Ok(())
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    if cfg!(debug_assertions) {
        return Err("use --release".into());
    }
    let engine = std::env::args().nth(2).unwrap_or_else(|| "all".into());
    let root = PathBuf::from(std::env::args_os().nth(1).expect("frame directory"));
    let frames: Vec<(String, String, String)> =
        serde_json::from_slice(&std::fs::read(root.join("frames.json"))?)?;
    let tmp = tempfile::tempdir()?;
    let pool = db::connect(&tmp.path().join("bench.db")).await?;
    let mut rows = vec![];
    if matches!(
        engine.as_str(),
        "all" | "tsukasa" | "haruhi" | "integration"
    ) {
        prepare(&pool).await?;
    }
    if !matches!(engine.as_str(), "kyon" | "kagami") {
        morphology::analyze("日本語")
            .await
            .ok_or("Sudachi unavailable")?;
    }
    if matches!(engine.as_str(), "all" | "integration") {
        for _ in 0..8 {
            lookup::at_cursor(&pool, "本を開いた。", 2).await?;
        }
        storage(&pool, &mut rows).await?;
    }
    if matches!(engine.as_str(), "all" | "integration" | "asakura") {
        language(
            &pool,
            &mut rows,
            engine != "asakura",
            engine != "integration",
        )
        .await?;
    }
    kotozumi_lib::engine_bench::measure(&engine, &pool, &mut rows).await?;
    pool.close().await;
    if !frames.is_empty() {
        eprintln!("Measuring Nagato CPU");
    }
    for (i, (file, style, want)) in frames.into_iter().enumerate() {
        let img = image::open(root.join(&file))?;
        if i < 4 {
            benchmark_dialogue(img.clone()).await?;
        }
        let t = Instant::now();
        let got = benchmark_dialogue(img).await?;
        let ns = nanos(t);
        let metric = file.split_once('/').map_or("ocr", |p| p.0);
        rows.push(json!({"metric":metric,"id":file,"group":style,"want":want,"got":got,"ns":ns}));
    }
    println!("{}", serde_json::to_string(&rows)?);
    Ok(())
}
