use super::{importer::*, lookup::lookup, vocabulary::*};
use crate::db::connect_in_memory;
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, ZipWriter};
fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for (name, body) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
#[tokio::test]
async fn imports_banks_ranks_and_reverses_kana() {
    let db = connect_in_memory().await.unwrap();
    let meta = r#"{"title":"JMdict","revision":"1"}"#;
    let data = zip(&[
        ("index.json", meta),
        (
            "term_bank_1.json",
            r#"[
        ["食べる","たべる","v1","v1",1,[{"type":"structured-content","content":{"tag":"li","content":["to ",{"tag":"span","content":"eat"}]}}],1,""],
        ["食","しょく","n","",40,["food"],2,""],
        ["食べる","たべる","n","",40,["false positive"],3,""]]"#,
        ),
        (
            "term_bank_2.json",
            r#"[["見る","みる","","v1",0,["see"]],["観る","みる","","v1",100,["watch"]]]"#,
        ),
    ]);
    for _ in 0..2 {
        assert_eq!(
            yomitan(&db, Cursor::new(&data), |_, _| {}).await.unwrap(),
            5
        );
    }
    let broken = zip(&[("index.json", meta), ("term_bank_1.json", "[[]]")]);
    assert!(yomitan(&db, Cursor::new(broken), |_, _| {}).await.is_err());
    let csv = csv_bytes(zip(&[(
        "vn.csv",
        "Word,Form,Rank\n見る,みる,7\n観る,みる,99\n食べる,たべる,23",
    )]))
    .unwrap();
    frequencies(
        &db,
        vec![
            (true, csv),
            (false, "Word,Reading,Rank\n観る,みる,1".as_bytes().to_vec()),
        ],
        |_, _| {},
    )
    .await
    .unwrap();
    let result = lookup(&db, "🌸食べさせられなかった。", 1).await.unwrap();
    assert_eq!(result[0].matched_text, "食べさせられなかった");
    assert_eq!(result[0].glosses, ["to eat"]);
    assert_eq!(result[0].jiten_vn_rank, Some(23));
    assert_eq!(result[1].expression, "食");
    assert_eq!(
        lookup(&db, "タベテル", 0).await.unwrap()[0].expression,
        "食べる"
    );
    let result = lookup(&db, "みる", 0).await.unwrap();
    assert_eq!(result[0].expression, "見る");
    assert_eq!(result[1].jiten_global_rank, Some(1));
}
#[tokio::test]
async fn manual_wins_even_when_reset_and_sync_never_downgrades() {
    let db = connect_in_memory().await.unwrap();
    for (source, state, expected) in [
        ("anki", Level::Young, "young"),
        ("jiten", Level::Mastered, "mastered"),
        ("anki", Level::Mature, "mastered"),
        ("manual", Level::New, "new"),
        ("jiten", Level::Blacklisted, "new"),
    ] {
        merge(&db, vec![Word("猫".into(), "ネコ".into(), state)], source)
            .await
            .unwrap();
        let actual: String =
            sqlx::query_scalar("SELECT state FROM known_words WHERE lemma='猫' AND reading='ねこ'")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(actual, expected);
    }
}

#[tokio::test]
async fn failed_second_csv_rolls_back_both_lists() {
    let db = connect_in_memory().await.unwrap();
    let file = |rank: &str| format!("Word,Form,Rank\n猫,ねこ,{rank}\n").into_bytes();
    frequencies(
        &db,
        vec![(false, file("10")), (true, file("20"))],
        |_, _| {},
    )
    .await
    .unwrap();
    assert!(frequencies(
        &db,
        vec![(false, file("30")), (true, file("bad"))],
        |_, _| {}
    )
    .await
    .is_err());
    let ranks: (i64, i64) =
        sqlx::query_as("SELECT global_rank,vn_rank FROM jiten_frequencies WHERE word='猫'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(ranks, (10, 20));
}

#[tokio::test]
async fn structured_pos_and_reading_specific_overrides() {
    let db = connect_in_memory().await.unwrap();
    let data = zip(&[
        (
            "index.json",
            r#"{"title":"Jitendex.org [2026-11-23]","revision":"1"}"#,
        ),
        (
            "term_bank_1.json",
            r#"[["学生","ガクセイ","","",0,[{"type":"structured-content","content":[{"data":{"content":"part-of-speech-info","code":"n"},"content":"noun"},{"tag":"li","content":"student"}]}]]]"#,
        ),
    ]);
    yomitan(&db, Cursor::new(data), |_, _| {}).await.unwrap();
    for (source, reading, state, expected) in [
        ("anki", "がくせい", Level::Young, "young"),
        ("jiten", "", Level::Mastered, "mastered"),
        ("manual", "ガクセイ", Level::New, "new"),
    ] {
        merge(
            &db,
            vec![Word("学生".into(), reading.into(), state)],
            source,
        )
        .await
        .unwrap();
        let results = lookup(&db, "学生じゃない", 0).await.unwrap();
        assert_eq!(results[0].known_state, expected);
        assert_eq!(results[0].glosses, ["student"]);
        assert_eq!(results[0].match_len, 6);
    }
}
