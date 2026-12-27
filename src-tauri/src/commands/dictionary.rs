use crate::{
    dictionary::{
        importer, invalid,
        lookup::{self, DictionaryMatch},
        vocabulary::{merge, Level, Word},
    },
    error::AppResult,
    integrations::anki::{Anki, Preferences},
    state::AppState,
};
use serde_json::{json, Value};
use std::{collections::HashMap, fs::File};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn lookup_term(
    state: State<'_, AppState>,
    text: String,
    char_offset: usize,
) -> AppResult<Vec<DictionaryMatch>> {
    lookup::lookup(state.repo.pool(), &text, char_offset).await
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
    tokio::task::spawn_blocking(move || {
        tokio::runtime::Handle::current().block_on(importer::frequencies(&pool, files, |i, n| {
            let _ = app.emit("dict-import-progress", 100 * i / n);
        }))
    })
    .await
    .map_err(invalid)?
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
    let counts: Vec<(String, i64)> =
        sqlx::query_as("SELECT state,count(*) FROM known_words WHERE deleted_at IS NULL GROUP BY state")
            .fetch_all(pool)
            .await?;
    Ok(
        json!({"sources":sources,"ranks":ranks,"counts":counts.into_iter().collect::<HashMap<_,_>>()}),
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
pub async fn sync_known_words_from_anki(state: State<'_, AppState>) -> AppResult<u64> {
    let prefs = dictionary_preferences(state.clone()).await?;
    let words = Anki::new(&prefs.url)?.words(&prefs).await?;
    merge(state.repo.pool(), words, "anki").await
}
#[tauri::command]
pub async fn sync_known_words_from_jiten(state: State<'_, AppState>) -> AppResult<u64> {
    let key = state
        .secrets
        .jiten_api_key()
        .await?
        .ok_or_else(|| invalid("Configura la API key de Jiten"))?;
    let words = state.jiten.vocabulary(&key).await?;
    merge(state.repo.pool(), words, "jiten").await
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
