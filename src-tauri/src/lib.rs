//! Kotozumi (言積み) — Tauri backend.
//!
//! Module map:
//! * `db`           — SQLite (WAL) pool, migrations, repository & stats queries
//! * `integrations` — Jiten API, AnkiConnect, OS keyring and cover cache
//! * `dictionary` — Yomitan import, offline lookup and vocabulary state
//! * `texthook`     — WebSocket client, cleaner & deduplication
//! * `telemetry`    — AFK-aware reading timer, live CPM/CPH and session binding
//! * `platform`     — `PlatformRuntime` (Wine/Proton on Linux, native on Windows)
//! * `sync`         — deterministic multi-device sync (GitHub Gist + Folder) & portable backups
//! * `commands`     — thin Tauri command handlers per domain

pub mod audio;
pub mod commands;
pub mod db;
pub mod dictionary;
pub mod error;
pub mod events;
pub mod games;
mod haruhi;
pub mod integrations;
pub mod mining;
pub mod platform;
pub mod state;
pub mod sync;
pub mod telemetry;
pub mod texthook;

use std::sync::Arc;
use std::time::Duration;

use tauri::{Emitter, Manager};
use tracing_subscriber::EnvFilter;

use crate::events::TEXTHOOK_STATUS_CHANGED;
use crate::state::AppState;
use crate::texthook::TexthookSignal;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,kotozumi_lib=debug")),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            dictionary::morphology::prepare(data_dir.join("runtime/sudachi"));
            let state = tauri::async_runtime::block_on(AppState::initialize(data_dir))?;
            app.manage(commands::updates::Updates::new(state.platform.installation()));
            tracing::info!(db = %state.paths.db_path.display(), "Kotozumi initialised");

            // Wire texthooker WebSocket signals → Tauri events & sequential non-blocking DB ingestion.
            let (line_tx, mut line_rx) = tokio::sync::mpsc::unbounded_channel();
            let sink_handle = app.handle().clone();
            state
                .texthook
                .set_sink(Arc::new(move |signal| match signal {
                    TexthookSignal::Status(status) => {
                        let _ = sink_handle.emit(TEXTHOOK_STATUS_CHANGED, status);
                    }
                    TexthookSignal::Line { line, captured_at } => {
                        let _ = line_tx.send((line, captured_at));
                    }
                }));

            let ingest_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some((line, captured_at)) = line_rx.recv().await {
                    let st = ingest_handle.state::<AppState>();
                    if st.ocr.active(st.telemetry.snapshot().session_id) {
                        continue;
                    }
                    if let Err(err) = st
                        .telemetry
                        .ingest_line(&st.repo, &ingest_handle, line, captured_at, None)
                        .await
                    {
                        tracing::error!(%err, "failed to persist hooked text line");
                    }
                }
            });

            // Periodic AFK watcher so the reader HUD transitions to paused without waiting for a line.
            let afk_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(2));
                loop {
                    ticker.tick().await;
                    let st = afk_handle.state::<AppState>();
                    st.telemetry.tick_afk(&afk_handle);
                }
            });

            app.manage(state);
            tauri::async_runtime::spawn(commands::ocr::supervise(app.handle().clone()));
            tauri::async_runtime::spawn(audio::supervise(app.handle().clone()));
            commands::sync::trigger_auto_sync_background(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "reader" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.state::<AppState>().ocr.stop();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::library::list_vns,
            commands::library::get_vn,
            commands::library::create_vn,
            commands::library::update_vn,
            commands::library::link_vn_executable,
            commands::library::delete_vn,
            commands::library::list_sessions,
            commands::library::suggest_title,
            commands::jiten::jiten_search,
            commands::jiten::refresh_vn_metadata,
            commands::jiten::refresh_library_metadata,
            commands::games::scan_steam,
            commands::games::detect_pe,
            commands::launcher::launch_vn,
            commands::launcher::get_running_vns,
            commands::reader::open_reader_window,
            commands::reader::set_reader_always_on_top,
            commands::reader::test_texthook_connection,
            commands::reader::open_onboarding_guide,
            commands::reader::texthook_connect,
            commands::reader::texthook_disconnect,
            commands::reader::texthook_status,
            commands::reader::get_telemetry_state,
            commands::reader::bind_reader_session,
            commands::reader::list_recent_lines,
            commands::reader::delete_text_line,
            commands::stats::get_stats_overview,
            commands::sync::get_sync_status,
            commands::sync::sync_now,
            commands::sync::configure_sync_folder,
            commands::sync::github_auth_start,
            commands::sync::github_auth_poll,
            commands::sync::github_auth_logout,
            commands::sync::export_portable_backup,
            commands::sync::import_portable_backup,
            commands::mining::mining_settings,
            commands::mining::save_mining_settings,
            commands::mining::list_capturable_windows,
            commands::mining::set_capture_window,
            commands::ocr::configure_auto_ocr,
            commands::ocr::read_dialogue,
            commands::ocr::accept_dialogue,
            commands::mining::recording_status,
            commands::mining::has_opus,
            commands::mining::preview_mine_media,
            commands::mining::mine_to_anki,
            commands::dictionary::lookup_term,
            commands::dictionary::haruhi_report,
            commands::dictionary::save_suggestion,
            commands::dictionary::unknown_ranges,
            commands::dictionary::mining_queue,
            commands::dictionary::remove_example,
            commands::dictionary::import_dictionary,
            commands::dictionary::import_frequencies,
            commands::dictionary::dictionary_status,
            commands::dictionary::dictionary_preferences,
            commands::dictionary::save_dictionary_preferences,
            commands::dictionary::anki_ping,
            commands::dictionary::anki_list_decks,
            commands::dictionary::anki_list_models,
            commands::dictionary::sync_known_words_from_anki,
            commands::dictionary::sync_known_words_from_jiten,
            commands::dictionary::set_word_known_state,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::get_platform_info,
            commands::settings::get_app_info,
            commands::settings::jiten_key_status,
            commands::settings::set_jiten_key,
            commands::settings::test_jiten_key,
            commands::settings::delete_jiten_key,
            commands::updates::update_info,
            commands::updates::check_update,
            commands::updates::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Kotozumi");
}

#[cfg(feature = "benchmarks")]
#[path = "../benchmarks/engines.rs"]
pub mod engine_bench;
