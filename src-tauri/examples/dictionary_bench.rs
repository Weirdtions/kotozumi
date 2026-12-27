//! cargo run --release --example dictionary_bench -- dictionary.zip global.csv vn.csv
//! The benchmark uses an isolated database and never opens the user's library.
use kotozumi_lib::{
    db,
    dictionary::{importer, lookup::lookup},
};
use std::{
    fs::{read, File},
    time::Instant,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [zip, global, vn] = args.as_slice() else {
        return Err("Expected dictionary.zip global.csv vn.csv".into());
    };
    let pool = db::connect_in_memory().await?;
    let start = Instant::now();
    let n = importer::yomitan(&pool, File::open(zip)?, |_, _| {}).await?;
    println!("{n} entries in {:?}", start.elapsed());
    let start = Instant::now();
    let n = importer::frequencies(
        &pool,
        vec![(false, read(global)?), (true, read(vn)?)],
        |_, _| {},
    )
    .await?;
    println!("{n} frequency rows in {:?}", start.elapsed());
    let mut times = vec![];
    for round in 0..=100 {
        for text in [
            "食べさせられなかったんだよね。",
            "行っちゃった",
            "タベテル",
            "見とく",
            "知らなかった",
            "やべえ",
            "あの人は何を言っているんだろう",
            "みる",
            "する",
        ] {
            let start = Instant::now();
            let matches = lookup(&pool, text, 0).await?;
            let elapsed = start.elapsed();
            if round == 0 {
                println!("{text} → {:?}", matches.first().map(|m| &m.expression));
            } else {
                times.push(elapsed);
            }
        }
    }
    times.sort_unstable();
    let n = times.len();
    println!(
        "{n} warm queries: median {:?}, p95 {:?}, max {:?}",
        times[n / 2],
        times[n * 95 / 100],
        times[n - 1]
    );
    Ok(())
}
