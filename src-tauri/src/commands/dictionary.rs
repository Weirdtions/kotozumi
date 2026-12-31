use crate::{
    dictionary::{
        importer, invalid, lookup,
        vocabulary::{merge, Level, Word},
    },
    error::AppResult,
    integrations::anki::{Anki, Preferences},
    state::AppState,
};
use serde_json::{json, Value};
use std::{collections::HashMap, fs::File};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub async fn lookup_term(
    state: State<'_, AppState>,
    text: String,
    char_offset: usize,
) -> AppResult<lookup::Selection> {
    lookup::at_cursor(state.repo.pool(), &text, char_offset).await
}
#[tauri::command]
pub async fn import_dictionary(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> AppResult<i64> {
    let _guard = state
        .import_lock
        .try_lock()
        .map_err(|_| invalid("Hay otra importación en curso"))?;
    let pool = state.repo.pool().clone();
    tokio::task::spawn_blocking(move || {
        tokio::runtime::Handle::current().block_on(importer::yomitan(
            &pool,
            File::open(path)?,
            |i, n| {
                let _ = app.emit("dict-import-progress", 100 * i / n);
            },
        ))
    })
    .await
    .map_err(invalid)?
}
#[tauri::command]
pub async fn import_frequencies(
    app: AppHandle,
    state: State<'_, AppState>,
    path: Option<String>,
    vn: bool,
) -> AppResult<i64> {
    let _guard = state
        .import_lock
        .try_lock()
        .map_err(|_| invalid("Hay otra importación en curso"))?;
    let pool = state.repo.pool().clone();
    let files = if let Some(path) = path {
        vec![(
            vn,
            tokio::task::spawn_blocking(move || importer::csv_bytes(std::fs::read(path)?))
                .await
                .map_err(invalid)??,
        )]
    } else {
        let (global, visual) = tokio::try_join!(
            state.jiten.frequency_csv(false),
            state.jiten.frequency_csv(true)
        )?;
        vec![(false, global), (true, visual)]
    };
    let notify = app.clone();
    let count = tokio::task::spawn_blocking(move || {
        tokio::runtime::Handle::current().block_on(importer::frequencies(&pool, files, |i, n| {
            let _ = app.emit("dict-import-progress", 100 * i / n);
        }))
    })
    .await
    .map_err(invalid)??;
    notify.emit("known-words-changed", ())?;
    Ok(count)
}

#[tauri::command]
pub async fn dictionary_status(state: State<'_, AppState>) -> AppResult<Value> {
    let pool = state.repo.pool();
    let sources: Vec<(String, i64, String)> =
        sqlx::query_as("SELECT name,entry_count,imported_at FROM dict_sources ORDER BY name")
            .fetch_all(pool)
            .await?;
    let ranks: (i64, i64) =
        sqlx::query_as("SELECT count(global_rank),count(vn_rank) FROM jiten_frequencies")
            .fetch_one(pool)
            .await?;
    let counts: Vec<(String, i64)> = sqlx::query_as(
        "SELECT state,count(*) FROM known_words WHERE deleted_at IS NULL GROUP BY state",
    )
    .fetch_all(pool)
    .await?;
    Ok(
        json!({"jitenSynced":crate::dictionary::vocabulary::jiten_synced(pool).await?,"sources":sources,"ranks":ranks,"counts":counts.into_iter().collect::<HashMap<_,_>>()}),
    )
}
#[tauri::command]
pub async fn dictionary_preferences(state: State<'_, AppState>) -> AppResult<Preferences> {
    let saved: Option<String> =
        sqlx::query_scalar("SELECT value FROM app_settings WHERE key='dictionary'")
            .fetch_optional(state.repo.pool())
            .await?;
    Ok(saved
        .map(|s| serde_json::from_str(&s))
        .transpose()
        .map_err(invalid)?
        .unwrap_or_default())
}
#[tauri::command]
pub async fn save_dictionary_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    prefs: Preferences,
) -> AppResult<()> {
    Anki::new(&prefs.url)?;
    sqlx::query("INSERT INTO app_settings(key,value) VALUES('dictionary',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
        .bind(serde_json::to_string(&prefs).map_err(invalid)?).execute(state.repo.pool()).await?;
    app.emit("dictionary-hover", prefs.direct_hover)?;
    Ok(())
}
#[tauri::command]
pub async fn anki_ping(url: String) -> AppResult<u32> {
    Anki::new(&url)?.ping().await
}
#[tauri::command]
pub async fn anki_list_decks(url: String) -> AppResult<Vec<String>> {
    Anki::new(&url)?.decks().await
}
#[tauri::command]
pub async fn anki_list_models(url: String) -> AppResult<HashMap<String, Vec<String>>> {
    Anki::new(&url)?.models().await
}
#[tauri::command]
pub async fn sync_known_words_from_anki(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<u64> {
    let prefs = dictionary_preferences(state.clone()).await?;
    let words = Anki::new(&prefs.url)?.words(&prefs).await?;
    let count = merge(state.repo.pool(), words, "anki").await?;
    app.emit("known-words-changed", ())?;
    Ok(count)
}
#[tauri::command]
pub async fn sync_known_words_from_jiten(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<u64> {
    let key = state
        .secrets
        .jiten_api_key()
        .await?
        .ok_or_else(|| invalid("Configura la API key de Jiten"))?;
    let words = state.jiten.vocabulary(&key).await?;
    let count = merge(state.repo.pool(), words, "jiten").await?;
    app.emit("known-words-changed", ())?;
    Ok(count)
}
#[tauri::command]
pub async fn set_word_known_state(
    app: AppHandle,
    app_state: State<'_, AppState>,
    lemma: String,
    reading: String,
    state: Level,
) -> AppResult<()> {
    merge(
        app_state.repo.pool(),
        vec![Word(lemma, reading, state)],
        "manual",
    )
    .await?;
    app.emit("known-words-changed", ())?;
    Ok(())
}

// Device-local, one pending example per spelling and reading. Saving never
// modifies vocabulary or contacts Anki.
pub(crate) async fn save_example(
    app: &AppHandle,
    entry: &lookup::DictionaryMatch,
    text: &str,
    offset: usize,
) -> AppResult<()> {
    let (id, value) = pending_example(entry, text, offset);
    app.state::<AppState>()
        .repo
        .set_setting(&id, Some(&value))
        .await?;
    app.emit("mining-queue-changed", ())?;
    Ok(())
}

fn pending_example(entry: &lookup::DictionaryMatch, text: &str, offset: usize) -> (String, String) {
    use sha2::{Digest, Sha256};
    let id = format!(
        "mining.pending.{:x}",
        Sha256::digest(format!("{}\0{}", entry.expression, entry.reading))
    );
    let value =
        json!({"key":id,"text":text,"offset":offset,"entry":entry,"capturedAt":chrono::Utc::now()});
    (id, value.to_string())
}

#[tauri::command]
pub async fn mining_queue(state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    let rows:Vec<String>=sqlx::query_scalar("SELECT value FROM app_settings WHERE key GLOB 'mining.pending.*' ORDER BY updated_at DESC,key")
        .fetch_all(state.repo.pool()).await?;
    rows.iter()
        .map(|v| serde_json::from_str(v).map_err(invalid))
        .collect()
}

#[tauri::command]
pub async fn remove_example(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> AppResult<()> {
    if !key.starts_with("mining.pending.") {
        return Err(invalid("Invalid mining key"));
    }
    state.repo.set_setting(&key, None).await?;
    app.emit("mining-queue-changed", ())?;
    Ok(())
}

#[tauri::command]
pub async fn unknown_ranges(
    state: State<'_, AppState>,
    text: String,
) -> AppResult<Vec<(usize, usize)>> {
    crate::dictionary::vocabulary::unknown(state.repo.pool(), &text).await
}

#[tauri::command]
pub(crate) async fn haruhi_report(
    state: State<'_, AppState>,
    vn_id: i64,
) -> AppResult<crate::haruhi::Report> {
    crate::haruhi::report(state.repo.pool(), vn_id).await
}

#[tauri::command]
pub async fn save_suggestion(
    app: AppHandle,
    state: State<'_, AppState>,
    vn_id: i64,
    line_id: i64,
    offset: usize,
    expression: String,
    reading: String,
) -> AppResult<()> {
    let pool = state.repo.pool();
    let text: String = sqlx::query_scalar("SELECT content FROM text_lines WHERE id=? AND vn_id=?")
        .bind(line_id)
        .bind(vn_id)
        .fetch_one(pool)
        .await?;
    let selection = lookup::at_cursor(pool, &text, offset).await?;
    let entry = selection
        .matches
        .first()
        .filter(|m| {
            selection.start == offset
                && m.expression == expression
                && m.reading == reading
                && m.known_state == "new"
                && !m.in_anki
        })
        .ok_or_else(|| invalid("Suggestion changed. Refresh Haruhi."))?;
    // Do not replace an example the reader picked while this report was open.
    let (key, value) = pending_example(entry, &text, offset);
    let inserted =
        sqlx::query("INSERT INTO app_settings(key,value) VALUES(?,?) ON CONFLICT(key) DO NOTHING")
            .bind(key)
            .bind(value)
            .execute(pool)
            .await?
            .rows_affected();
    if inserted == 0 {
        return Err(invalid("Example already queued"));
    }
    app.emit("mining-queue-changed", ())?;
    Ok(())
}
