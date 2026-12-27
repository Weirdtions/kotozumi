mod config;
mod installer;
mod launcher;

use crate::{
    db::models::{AppSettings, Vn},
    error::{AppError, AppResult},
    games::{self, steam::Game},
    platform::LaunchSpec,
    state::AppState,
};
use launcher::{HookerRuntime, LunaTranslator};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct HookerManager {
    operation: tokio::sync::Mutex<()>,
    active: tokio::sync::Mutex<Option<(i64, tokio::process::Child)>>,
}
impl HookerManager {
    pub async fn stop(&self, session_id: i64) {
        let mut active = self.active.lock().await;
        if active
            .as_ref()
            .is_some_and(|(owner, _)| *owner == session_id)
        {
            if let Some((_, mut child)) = active.take() {
                crate::platform::stop(&mut child).await
            }
        }
    }
}

#[derive(Serialize)]
pub struct Status {
    x64: bool,
    x86: bool,
    enabled: bool,
    port: u16,
}
fn dir(s: &AppState, arch: &str) -> AppResult<PathBuf> {
    if !matches!(arch, "x86" | "x64") {
        return Err(AppError::Validation("Invalid architecture".into()));
    }
    Ok(s.paths.data_dir.join("runtime/lunatranslator").join(arch))
}
async fn status(s: &AppState) -> AppResult<Status> {
    Ok(Status {
        x64: dir(s, "x64")?.join("LunaTranslator.exe").is_file(),
        x86: dir(s, "x86")?.join("LunaTranslator.exe").is_file(),
        enabled: s.repo.get_setting("hooker.enabled").await?.as_deref() != Some("false"),
        port: s
            .repo
            .get_setting("hooker.port")
            .await?
            .and_then(|p| p.parse().ok())
            .unwrap_or(2333),
    })
}
pub async fn enabled(s: &AppState, vn: &Vn) -> AppResult<bool> {
    let st = status(s).await?;
    Ok(vn.auto_hook && st.enabled && (st.x64 || st.x86))
}
#[tauri::command]
pub async fn hooker_status(state: State<'_, AppState>) -> AppResult<Status> {
    status(&state).await
}
#[tauri::command]
pub async fn set_vn_auto_hook(state: State<'_, AppState>, id: i64, enabled: bool) -> AppResult<()> {
    sqlx::query("UPDATE vns SET auto_hook=? WHERE id=? AND deleted_at IS NULL")
        .bind(enabled)
        .bind(id)
        .execute(state.repo.pool())
        .await?;
    Ok(())
}

#[tauri::command]
pub async fn scan_steam(state: State<'_, AppState>) -> AppResult<Vec<Game>> {
    games::discover(state.platform.clone(), None).await
}
#[tauri::command]
pub async fn detect_pe(path: String) -> String {
    games::pe::detect(path).into()
}
#[tauri::command]
pub fn open_hooker_folder(state: State<'_, AppState>, arch: String) -> AppResult<()> {
    Ok(crate::platform::open_folder(&dir(&state, &arch)?)?)
}

pub async fn prepare_reader(app: &AppHandle, state: &AppState) -> AppResult<()> {
    let port = status(state).await?.port;
    if tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_ok()
    {
        return Err(AppError::Conflict("portBusy".into()));
    }
    preset(app, state, port).await?;
    Ok(())
}

async fn preset(app: &AppHandle, s: &AppState, port: u16) -> AppResult<String> {
    let url = format!("ws://127.0.0.1:{port}/api/ws/text/origin");
    s.repo
        .set_setting(AppSettings::KEY_TEXTHOOK_WS_URL, Some(&url))
        .await?;
    let settings = s.repo.get_settings().await?;
    s.texthook.update_config(&url, settings.texthook_dedup_ms)?;
    app.emit(crate::events::SETTINGS_UPDATED, settings)?;
    Ok(url)
}
#[tauri::command]
pub async fn configure_hooker(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
    port: u16,
) -> AppResult<()> {
    if port == 0 {
        return Err(AppError::Validation("Invalid port".into()));
    }
    state
        .repo
        .set_setting(
            "hooker.enabled",
            Some(if enabled { "true" } else { "false" }),
        )
        .await?;
    state
        .repo
        .set_setting("hooker.port", Some(&port.to_string()))
        .await?;
    if enabled {
        preset(&app, &state, port).await?;
    }
    app.emit("hooker:changed", ())?;
    Ok(())
}
async fn download(app: &AppHandle, s: &AppState, arch: &str, port: u16) -> AppResult<()> {
    let path = dir(s, arch)?;
    app.emit("hooker:install-progress", (arch, 0))?;
    let result = installer::install(app, &path, arch, port).await;
    app.emit(
        "hooker:install-progress",
        (arch, if result.is_ok() { 100 } else { -1 }),
    )?;
    result?;
    app.emit("hooker:changed", ())?;
    Ok(())
}
#[tauri::command]
pub async fn install_hooker(
    app: AppHandle,
    state: State<'_, AppState>,
    arch: String,
) -> AppResult<()> {
    let _guard = state
        .hooker
        .operation
        .try_lock()
        .map_err(|_| AppError::Conflict("engineBusy".into()))?;
    let mut active = state.hooker.active.lock().await;
    if let Some((_, child)) = active.as_mut() {
        if child.try_wait()?.is_none() {
            return Err(AppError::Conflict("engineBusy".into()));
        }
        *active = None;
    }
    drop(active);
    let st = status(&state).await?;
    download(&app, &state, &arch, st.port).await?;
    if st.enabled {
        preset(&app, &state, st.port).await?;
    }
    Ok(())
}

pub async fn run(
    app: &AppHandle,
    s: &AppState,
    vn: &Vn,
    spec: &LaunchSpec,
    steam: Option<&Game>,
) -> AppResult<()> {
    let _guard = s.hooker.operation.lock().await;
    let mut active = s.hooker.active.lock().await;
    let running = s
        .sessions
        .get(vn.id)
        .ok_or_else(|| AppError::NotFound("noGame".into()))?;
    if let Some((owner, child)) = active.as_mut() {
        if *owner != running.session_id && child.try_wait()?.is_none() {
            return Err(AppError::Conflict("engineBusy".into()));
        }
        crate::platform::stop(child).await;
        *active = None;
    }
    drop(active);
    let port = status(s).await?.port;
    if tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_ok()
    {
        return Err(AppError::Conflict("portBusy".into()));
    }
    let detected = games::pe::detect(&spec.exe_path);
    if detected != vn.architecture {
        sqlx::query("UPDATE vns SET architecture=? WHERE id=?")
            .bind(detected)
            .bind(vn.id)
            .execute(s.repo.pool())
            .await?;
    }
    let arch = if detected == "x86" { "x86" } else { "x64" };
    let root = dir(s, arch)?;
    let exe = root.join("LunaTranslator.exe");
    if !exe.exists() {
        download(app, s, arch, port).await?
    }
    config::configure(&root, port)?;
    let commands = LunaTranslator.commands(s.platform.as_ref(), spec, steam, &exe, running.pid)?;
    if s.sessions
        .get(vn.id)
        .is_none_or(|g| g.session_id != running.session_id)
    {
        return Err(AppError::NotFound("noGame".into()));
    }
    let url = preset(app, s, port).await?;
    s.texthook.connect(Some(url))?;
    let mut child = launcher::start(commands, port, || {
        s.sessions
            .get(vn.id)
            .is_some_and(|g| g.session_id == running.session_id)
    })
    .await?;
    let mut active = s.hooker.active.lock().await;
    if s.sessions
        .get(vn.id)
        .is_none_or(|g| g.session_id != running.session_id)
    {
        crate::platform::stop(&mut child).await;
        return Ok(());
    }
    *active = Some((running.session_id, child));
    s.texthook.connect(None)?;
    Ok(())
}

#[tauri::command]
pub async fn restart_hooker(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let vn = state.repo.require_vn(id).await?;
    let spec =
        crate::commands::launcher::resolve_launch_spec(&vn, &state.repo.get_settings().await?)?;
    let steam = steam_for(&state, &vn).await?;
    run(&app, &state, &vn, &spec, steam.as_ref()).await
}
pub async fn steam_for(s: &AppState, vn: &Vn) -> AppResult<Option<Game>> {
    let Some(id) = vn.steam_app_id else {
        return Ok(None);
    };
    games::discover(s.platform.clone(), Some(id as u32))
        .await?
        .pop()
        .map(Some)
        .ok_or_else(|| AppError::NotFound("steamMissing".into()))
}

#[tokio::test]
async fn close_only_the_owned_session() {
    let manager = HookerManager::default();
    let child = crate::platform::test_child();
    let mut external = crate::platform::test_child();
    *manager.active.lock().await = Some((8, child));
    manager.stop(7).await;
    assert!(manager
        .active
        .lock()
        .await
        .as_mut()
        .unwrap()
        .1
        .try_wait()
        .unwrap()
        .is_none());
    manager.stop(8).await;
    assert!(manager.active.lock().await.is_none());
    assert!(external.try_wait().unwrap().is_none());
    external.kill().await.unwrap();
}
