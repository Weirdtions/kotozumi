//! Seed only empty profiles. The archive is built by scripts/build-dictionary.py.
use super::invalid;
use crate::error::AppResult;
use sqlx::SqlitePool;
use std::io::Cursor;

pub async fn seed(pool: &SqlitePool) -> AppResult<()> {
    if sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM dict_sources)")
        .fetch_one(pool)
        .await?
    {
        return Ok(());
    }
    let temp = tokio::task::spawn_blocking(|| -> AppResult<_> {
        let mut file = tempfile::NamedTempFile::new()?;
        let mut archive =
            zip::ZipArchive::new(Cursor::new(include_bytes!("../../resources/jmdict.zip")))
                .map_err(invalid)?;
        std::io::copy(
            &mut archive.by_name("jmdict.sqlite").map_err(invalid)?,
            &mut file,
        )?;
        Ok(file.into_temp_path())
    })
    .await
    .map_err(invalid)??;
    let mut conn = pool.acquire().await?;
    // Never return a connection with an attached temporary database to the pool.
    conn.close_on_drop();
    sqlx::query("ATTACH DATABASE ? AS bundled")
        .bind(temp.to_string_lossy().as_ref())
        .execute(&mut *conn)
        .await?;
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    let inserted=sqlx::query("INSERT INTO main.dict_sources (id,name,format,revision,entry_count) SELECT id,name,format,revision,entry_count FROM bundled.dict_sources WHERE NOT EXISTS(SELECT 1 FROM main.dict_sources)").execute(&mut *tx).await?;
    if inserted.rows_affected() > 0 {
        sqlx::query("INSERT INTO main.dict_entries (id,source_id,expression,reading,reading_key,pos_tags,score,glosses) SELECT id,source_id,expression,reading,reading_key,pos_tags,score,glosses FROM bundled.dict_entries").execute(&mut *tx).await?;
        sqlx::query("INSERT INTO main.dict_lookup_index(term,entry_id) SELECT term,entry_id FROM bundled.dict_lookup_index").execute(&mut *tx).await?;
    }
    tx.commit().await?;
    sqlx::query("DETACH DATABASE bundled")
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[tokio::test]
async fn installs_once_and_resolves_inflected_japanese() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.db");
    let pool = crate::db::connect(&file).await.unwrap();
    seed(&pool).await.unwrap();
    seed(&pool).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM dict_sources")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    let hits = super::lookup::lookup(&pool, "忘れたの", 0).await.unwrap();
    assert!(hits.iter().any(|hit| hit.expression == "忘れる"));
    for (text, offset, start, lemma, matched) in [
        ("……リリス……?", 2, 2, "リリス", "リリス"),
        ("リリスよ。", 1, 0, "リリス", "リリス"),
        ("リリス", 2, 0, "リリス", "リリス"),
        ("ううん……誰……?", 0, 0, "ううん", "ううん"),
        ("ううん……誰……?", 1, 0, "ううん", "ううん"),
        ("ううん……誰……?", 2, 0, "ううん", "ううん"),
        ("ううん……誰……?", 5, 5, "誰", "誰"),
        ("もう忘れたの?", 2, 2, "忘れる", "忘れた"),
        ("もう忘れたの?", 3, 2, "忘れる", "忘れた"),
        ("もう忘れたの?", 4, 2, "忘れる", "忘れた"),
        ("もう忘れたの?", 5, 5, "の", "の"),
        ("食べたの？", 2, 0, "食べる", "食べた"),
        ("食べたの？", 3, 3, "の", "の"),
        ("見たの？", 1, 0, "見る", "見た"),
        ("忘れたの", 3, 3, "の", "の"),
        (
            "食べさせられなかった",
            6,
            0,
            "食べる",
            "食べさせられなかった",
        ),
        ("行っちゃった", 3, 0, "行く", "行っちゃった"),
        ("見とく", 2, 0, "見る", "見とく"),
        ("走っています", 4, 0, "走る", "走っています"),
        ("気になる", 1, 0, "気になる", "気になる"),
        ("仕方がない", 3, 0, "仕方がない", "仕方がない"),
        ("読んでいる", 3, 0, "読む", "読んでいる"),
        ("たの", 0, 0, "たの", "たの"),
    ] {
        let sel = super::lookup::at_cursor(&pool, text, offset).await.unwrap();
        let first = sel.matches.first().unwrap();
        assert_eq!(
            (
                sel.start,
                first.expression.as_str(),
                first.matched_text.as_str()
            ),
            (start, lemma, matched),
            "{text}@{offset}"
        );
        if lemma == "の" && text.ends_with(['?', '？']) {
            assert!(first.glosses[0].contains("question"));
        }
        if lemma == "忘れる" {
            assert_eq!(first.deinflection_chain, ["past"]);
            assert_eq!(first.morphemes, ["忘れ", "た"]);
        }
        if lemma == "リリス" {
            assert_eq!(first.pos_tags, ["固有名詞"]);
            assert_eq!(first.reading, "りりす");
        }
    }
    pool.close().await;
    println!("Seeded profile: {} bytes", file.metadata().unwrap().len());
}
