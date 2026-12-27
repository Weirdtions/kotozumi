//! Game launcher: resolves the launch spec, spawns through [`PlatformRuntime`],
//! binds reading telemetry and optionally opens the secondary reader panel.

use std::path::PathBuf;

use chrono::Utc;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::reader::ensure_reader_window;
use crate::db::models::{AppSettings, Vn};
use crate::error::{AppError, AppResult};
use crate::events::{SessionEvent, SessionStatus, TELEMETRY_UPDATED, VN_SESSION_UPDATED};
use crate::platform::{split_args, LaunchSpec};
use crate::state::{AppState, RunningGame};

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

/// Per-game overrides win over global settings; global args are appended.
pub fn resolve_launch_spec(vn: &Vn, settings: &AppSettings) -> AppResult<LaunchSpec> {
    let pick = |own: &Option<String>, global: &Option<String>| {
        let clean = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        clean(own).or_else(|| clean(global))
    };
    let mut args = split_args(vn.launch_args.as_deref().unwrap_or_default())?;
    args.extend(split_args(
        settings.global_launch_args.as_deref().unwrap_or_default(),
    )?);

    Ok(LaunchSpec {
        exe_path: expand_home(vn.exe_path.trim()),
        args,
        wine_prefix: pick(&vn.wine_prefix, &settings.default_wine_prefix).map(|p| expand_home(&p)),
        runner: pick(&vn.wine_binary, &settings.default_wine_binary),
    })
}

#[tauri::command]
pub async fn launch_vn(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> AppResult<RunningGame> {
    let _guard = state.launch_lock.lock().await;
    if state.sessions.is_running(id) {
        return Err(AppError::Conflict("Esta VN ya se está ejecutando".into()));
    }

    let vn = state.repo.require_vn(id).await?;
    if vn.exe_path.trim().is_empty() {
        return Err(AppError::Validation(
            "Link a local executable for this visual novel before launching it.".into(),
        ));
    }
    let settings = state.repo.get_settings().await?;
    let spec = resolve_launch_spec(&vn, &settings)?;
    let managed = crate::hooker::enabled(&state, &vn).await?;
    let steam = crate::hooker::steam_for(&state, &vn).await?;
    if managed
        && steam
            .as_ref()
            .is_some_and(|g| g.prefix.is_some() && !g.prefix_exists)
    {
        return Err(AppError::Validation("protonMissing".into()));
    }
    if managed {
        crate::hooker::prepare_reader(&app, &state).await?;
        ensure_reader_window(&app, &state).await?;
    }
    let mut child = if let Some(game) = steam.as_ref() {
        crate::games::launch(game, &spec.exe_path, &spec.args).await?
    } else {
        crate::games::GameProcess::Direct(Box::new(state.platform.spawn(&spec)?))
    };

    tracing::info!(vn_id = id, exe = %spec.exe_path.display(), runner = ?spec.runner, "launched VN");

    let session = state.repo.start_session(id, Utc::now()).await?;
    let running = RunningGame {
        vn_id: id,
        session_id: session.id,
        pid: child.pid(),
        started_at: session.started_at,
    };
    state.sessions.insert(running.clone());

    // Bind live reading telemetry to this session automatically.
    match state
        .telemetry
        .bind_launcher_session(&state.repo, id, session.id)
        .await
    {
        Ok(snapshot) => {
            let _ = app.emit(TELEMETRY_UPDATED, snapshot);
        }
        Err(err) => tracing::warn!(vn_id = id, %err, "could not bind telemetry to launched VN"),
    }

    if settings.auto_open_reader && !managed {
        if let Err(err) = ensure_reader_window(&app, &state).await {
            tracing::warn!(vn_id = id, %err, "could not auto-open reader window");
        }
    }

    let _ = app.emit(
        VN_SESSION_UPDATED,
        SessionEvent {
            vn_id: id,
            session_id: session.id,
            status: SessionStatus::Started,
            started_at: session.started_at,
            ended_at: None,
            active_seconds: 0,
            exit_code: None,
        },
    );

    if managed {
        let engine_app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = engine_app.state::<AppState>();
            if let Err(err) =
                crate::hooker::run(&engine_app, &state, &vn, &spec, steam.as_ref()).await
            {
                if state.sessions.is_running(id) {
                    let _ = engine_app.emit("hooker:error", err.to_string());
                }
            }
        });
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let exit_code = match child.wait().await {
            Ok(status) => status,
            Err(err) => {
                tracing::warn!(vn_id = id, %err, "failed waiting for game process");
                None
            }
        };
        let state = handle.state::<AppState>();
        state.sessions.remove(id);
        state.hooker.stop(session.id).await;

        let fallback = state.sessions.first().map(|g| (g.vn_id, g.session_id));
        let (tracked_active, next_telemetry) = match state
            .telemetry
            .finish_launcher_session(&state.repo, session.id, fallback)
            .await
        {
            Ok(pair) => pair,
            Err(err) => {
                tracing::warn!(vn_id = id, %err, "failed to finalise telemetry session");
                (None, None)
            }
        };

        if let Some(snap) = next_telemetry {
            let _ = handle.emit(TELEMETRY_UPDATED, snap);
        }

        match state
            .repo
            .end_session_with_telemetry(session.id, Utc::now(), tracked_active)
            .await
        {
            Ok(ended) => {
                tracing::info!(
                    vn_id = id,
                    seconds = ended.active_seconds,
                    ?exit_code,
                    "session ended"
                );
                let _ = handle.emit(
                    VN_SESSION_UPDATED,
                    SessionEvent {
                        vn_id: id,
                        session_id: ended.id,
                        status: SessionStatus::Ended,
                        started_at: ended.started_at,
                        ended_at: ended.ended_at,
                        active_seconds: ended.active_seconds,
                        exit_code,
                    },
                );
                crate::commands::sync::trigger_auto_sync_background(handle.clone());
            }
            Err(err) => tracing::error!(vn_id = id, %err, "could not close reading session"),
        }
    });

    Ok(running)
}

#[tauri::command]
pub fn get_running_vns(state: State<'_, AppState>) -> Vec<RunningGame> {
    state.sessions.snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vn() -> Vn {
        Vn {
            id: 1,
            steam_app_id: None,
            launch_mode: "direct".into(),
            architecture: "unknown".into(),
            auto_hook: true,
            vn_uuid: Some("vn-uuid-1".into()),
            title: "T".into(),
            original_title: None,
            reading_status: "reading".into(),
            exe_path: "/g/game.exe".into(),
            launch_args: Some("-w \"a b\"".into()),
            wine_prefix: None,
            wine_binary: Some("umu-run".into()),
            cover_local_path: None,
            cover_remote_url: None,
            notes: None,
            jiten_deck_id: None,
            vndb_id: None,
            total_chars_jiten: None,
            difficulty_score: None,
            coverage_pct: None,
            unique_coverage_pct: None,
            last_jiten_sync_at: None,
            last_played_at: None,
            created_at: Utc::now(),
            updated_at: Some(Utc::now()),
            deleted_at: None,
            total_active_seconds: 0,
        }
    }

    #[test]
    fn per_game_overrides_win_and_global_args_append() {
        let settings = AppSettings {
            default_wine_binary: Some("wine".into()),
            default_wine_prefix: Some("/pfx/default".into()),
            global_launch_args: Some("--global".into()),
            ..Default::default()
        };
        let spec = resolve_launch_spec(&vn(), &settings).unwrap();
        assert_eq!(spec.runner.as_deref(), Some("umu-run"));
        assert_eq!(spec.wine_prefix, Some(PathBuf::from("/pfx/default")));
        assert_eq!(spec.args, ["-w", "a b", "--global"]);
    }

    #[test]
    fn falls_back_to_platform_default_runner() {
        let mut v = vn();
        v.wine_binary = Some("  ".into());
        let spec = resolve_launch_spec(&v, &AppSettings::default()).unwrap();
        assert_eq!(spec.runner, None);
        assert_eq!(spec.wine_prefix, None);
    }
}
