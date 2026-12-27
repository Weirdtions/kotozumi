use super::{hiragana, invalid};
use crate::error::AppResult;
use serde_json::Value;
use sqlx::SqlitePool;
use std::io::{Cursor, Read, Seek};
use zip::ZipArchive;

fn flatten<'a>(value: &'a Value, text: &mut String, tags: &mut Vec<&'a str>) {
    match value {
        Value::String(s) => text.push_str(s),
        Value::Array(items) => {
            for item in items {
                flatten(item, text, tags)
            }
        }
        Value::Object(obj) => {
            if let Some(data) = obj.get("data") {
                match data["content"].as_str() {
                    Some("part-of-speech-info") => {
                        if let Some(code) = data["code"].as_str() {
                            tags.push(code)
                        }
                        return;
                    }
                    Some(
                        "attribution" | "extra-info" | "misc-info" | "xref" | "example-sentence",
                    ) => return,
                    _ => {}
                }
            }
            let tag = obj.get("tag").and_then(Value::as_str).unwrap_or("");
            if matches!(tag, "li" | "br" | "div" | "p" | "tr" | "ul" | "ol") {
                text.push('\n');
            }
            if let Some(content) = obj.get("content") {
                flatten(content, text, tags)
            }
            if matches!(tag, "li" | "div" | "p" | "tr" | "ul" | "ol") {
                text.push('\n');
            }
        }
        _ => {}
    }
}
struct Entry {
    expression: String,
    reading: String,
    tags: String,
    score: i64,
    glosses: String,
    terms: Vec<String>,
    reading_key: String,
}

fn parse_bank(bytes: Vec<u8>) -> AppResult<Vec<Entry>> {
    let rows: Vec<Value> = serde_json::from_slice(&bytes).map_err(invalid)?;
    rows.iter().map(entry).collect()
}

fn entry(row: &Value) -> AppResult<Entry> {
    let expression = row[0]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Entrada Yomitan sin expresión"))?;
    let reading = row[1].as_str().unwrap_or_default();
    let reading = if reading == expression { "" } else { reading };
    let mut tags: Vec<_> = [&row[2], &row[3]]
        .into_iter()
        .filter_map(Value::as_str)
        .flat_map(|s| s.split([' ', ',', ';']))
        .filter(|s| !s.is_empty())
        .collect();

    let mut glosses = vec![];
    for gloss in row[5]
        .as_array()
        .ok_or_else(|| invalid("Definiciones Yomitan inválidas"))?
    {
        let mut text = String::new();
        flatten(gloss, &mut text, &mut tags);
        let text = text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if !text.is_empty() {
            glosses.push(text);
        }
    }
    // Some dictionaries add display badges (stars, usage notes) here.
    tags.retain(|s| s.is_ascii() && s.starts_with(|c: char| c.is_ascii_alphabetic()));
    tags.sort_unstable();
    tags.dedup();
    let mut terms = vec![expression.to_owned(), hiragana(expression)];
    if !reading.is_empty() {
        terms.extend([reading.to_owned(), hiragana(reading)]);
    }
    terms.sort_unstable();
    terms.dedup();
    Ok(Entry {
        expression: expression.to_owned(),
        reading: reading.to_owned(),
        tags: serde_json::to_string(&tags).map_err(invalid)?,
        score: row[4].as_i64().unwrap_or_default(),
        glosses: serde_json::to_string(&glosses).map_err(invalid)?,
        terms,
        reading_key: hiragana(if reading.is_empty() {
            expression
        } else {
            reading
        }),
    })
}

fn read_member<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> AppResult<Vec<u8>> {
    let file = zip.by_name(name).map_err(invalid)?;
    let mut bytes = vec![];
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("Archivo descomprimido demasiado grande"));
    }
    Ok(bytes)
}

// Read ZIP members on the blocking pool, without extracting them to disk.
pub async fn yomitan<R: Read + Seek>(
    pool: &SqlitePool,
    reader: R,
    progress: impl Fn(usize, usize),
) -> AppResult<i64> {
    let mut zip = ZipArchive::new(reader).map_err(invalid)?;
    let index = zip
        .file_names()
        .find(|n| n.rsplit('/').next() == Some("index.json"))
        .ok_or_else(|| invalid("Falta index.json"))?
        .to_owned();
    let meta: Value =
        serde_json::from_slice(&read_member(&mut zip, &index, 1 << 20)?).map_err(invalid)?;
    let title = meta["title"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid("Falta el título"))?;
    // Jitendex includes the release date in the display name.
    let title = if title.starts_with("Jitendex.org [") {
        "Jitendex.org"
    } else {
        title
    };
    let prefix = format!("{}term_bank_", index.trim_end_matches("index.json"));
    let mut banks: Vec<_> = zip
        .file_names()
        .filter(|n| n.starts_with(&prefix) && n.ends_with(".json"))
        .map(str::to_owned)
        .collect();
    banks.sort();
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM dict_sources WHERE name=?")
        .bind(title)
        .execute(&mut *tx)
        .await?;
    let source =
        sqlx::query("INSERT INTO dict_sources(name,format,revision) VALUES(?,'yomitan',?)")
            .bind(title)
            .bind(meta["revision"].as_str().unwrap_or_default())
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
    let first: i64 = sqlx::query_scalar("SELECT coalesce(max(id),0) FROM dict_entries")
        .fetch_one(&mut *tx)
        .await?;
    // Keep a bounded queue of decoded banks ahead of the single SQLite
    // writer. Commit in archive order so equal-score ties remain stable.
    let mut count = 0i64;
    let mut queue = std::collections::VecDeque::new();
    let mut names = banks.iter();
    let mut completed = 0;
    if first == 0 {
        sqlx::query("DROP INDEX idx_dict_lookup_term")
            .execute(&mut *tx)
            .await?;
    }
    loop {
        while queue.len() < 4 {
            let Some(name) = names.next() else { break };
            let bytes = read_member(&mut zip, name, 128 << 20)?;
            queue.push_back(tokio::task::spawn_blocking(move || parse_bank(bytes)));
        }
        let Some(task) = queue.pop_front() else { break };
        let rows = task.await.map_err(invalid)??;
        for chunk in rows.chunks(500) {
            let mut entries=sqlx::QueryBuilder::new("INSERT INTO dict_entries(id,source_id,expression,reading,pos_tags,score,glosses,reading_key) ");
            let mut keys = Vec::with_capacity(chunk.len() * 2);
            entries.push_values(chunk, |mut bind, row| {
                count += 1;
                let id = first + count;
                bind.push_bind(id)
                    .push_bind(source)
                    .push_bind(&row.expression)
                    .push_bind(&row.reading)
                    .push_bind(&row.tags)
                    .push_bind(row.score)
                    .push_bind(&row.glosses)
                    .push_bind(&row.reading_key);
                keys.extend(row.terms.iter().map(|term| (term, id)));
            });
            entries.build().execute(&mut *tx).await?;
            let mut index =
                sqlx::QueryBuilder::new("INSERT INTO dict_lookup_index(term,entry_id) ");
            index.push_values(keys, |mut bind, (term, id)| {
                bind.push_bind(term).push_bind(id);
            });
            index.build().execute(&mut *tx).await?;
        }
        completed += 1;
        progress(completed, banks.len() + 1);
    }
    if first == 0 {
        sqlx::query("CREATE INDEX idx_dict_lookup_term ON dict_lookup_index(term)")
            .execute(&mut *tx)
            .await?;
    }
    if count == 0 {
        return Err(invalid("No se encontraron términos Yomitan"));
    }
    sqlx::query("UPDATE dict_sources SET entry_count=? WHERE id=?")
        .bind(count)
        .bind(source)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    progress(banks.len() + 1, banks.len() + 1);
    Ok(count)
}

pub fn csv_bytes(data: Vec<u8>) -> AppResult<Vec<u8>> {
    if !data.starts_with(b"PK") {
        return Ok(data);
    }
    let mut zip = ZipArchive::new(Cursor::new(data)).map_err(invalid)?;
    let mut names = zip
        .file_names()
        .filter(|n| n.to_lowercase().ends_with(".csv") && !n.starts_with("__MACOSX"));
    let name = names
        .next()
        .ok_or_else(|| invalid("El ZIP no contiene un CSV"))?
        .to_owned();
    if names.next().is_some() {
        return Err(invalid("Selecciona un ZIP con un solo CSV"));
    }
    drop(names);
    read_member(&mut zip, &name, 128 << 20)
}

pub async fn frequencies(
    pool: &SqlitePool,
    files: Vec<(bool, Vec<u8>)>,
    progress: impl Fn(usize, usize),
) -> AppResult<i64> {
    let mut tx = pool.begin().await?;
    let total = files.iter().map(|(_, d)| d.len()).sum();
    let mut done = 0;
    let mut count = 0;
    for (vn, data) in files {
        let col = if vn { "vn_rank" } else { "global_rank" };
        let mut csv = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_reader(data.as_slice());
        let headers = csv.headers().map_err(invalid)?;
        let column = |opts: &[&str]| {
            headers
                .iter()
                .position(|s| opts.iter().any(|k| s.eq_ignore_ascii_case(k)))
                .ok_or_else(|| invalid(format!("Falta columna {}", opts[0])))
        };
        let (word, form, rank) = (
            column(&["Word", "expression"])?,
            column(&["Form", "reading"])?,
            column(&["Rank", "frequency"])?,
        );
        sqlx::query(&format!(
            "UPDATE jiten_frequencies SET {col}=NULL WHERE {col} IS NOT NULL"
        ))
        .execute(&mut *tx)
        .await?;
        // Jiten orders by rank. Sorting by the composite primary key avoids
        // random writes across hundreds of thousands of SQLite pages.
        let mut rows = Vec::new();
        for record in csv.records() {
            let r = record.map_err(invalid)?;
            let n = r[rank].parse::<i64>().map_err(invalid)?;
            if n <= 0 || r[word].is_empty() {
                return Err(invalid("Frecuencia inválida"));
            }
            let reading = if r[form].is_empty() {
                &r[word]
            } else {
                &r[form]
            };
            rows.push((r[word].to_owned(), hiragana(reading), n));
        }
        if rows.is_empty() {
            return Err(invalid("CSV vacío"));
        }
        rows.sort_unstable();
        count += rows.len() as i64;
        for (i, chunk) in rows.chunks(1000).enumerate() {
            let mut query = sqlx::QueryBuilder::new(format!(
                "INSERT INTO jiten_frequencies(word,reading,{col}) "
            ));
            query.push_values(chunk, |mut bind, (word, reading, n)| {
                bind.push_bind(word).push_bind(reading).push_bind(*n);
            });
            query.push(format!(" ON CONFLICT(word,reading) DO UPDATE SET {col}=min(coalesce({col},excluded.{col}),excluded.{col})"));
            query.build().execute(&mut *tx).await?;
            if i % 4 == 0 {
                progress(
                    done + data.len() * (i * 1000 + chunk.len()) / rows.len(),
                    total,
                );
            }
        }
        done += data.len();
    }
    sqlx::query("DELETE FROM jiten_frequencies WHERE global_rank IS NULL AND vn_rank IS NULL")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    progress(total, total);
    Ok(count)
}
