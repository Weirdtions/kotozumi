pub mod pe;
pub mod steam;
use crate::{
    error::{AppError, AppResult},
    platform::PlatformRuntime,
};
use std::{path::Path, sync::Arc, time::Duration};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub async fn discover(
    platform: Arc<dyn PlatformRuntime>,
    id: Option<u32>,
) -> AppResult<Vec<steam::Game>> {
    tokio::task::spawn_blocking(move || {
        steam::scan(
            platform.steam_roots(),
            platform.info().uses_compat_layer,
            id,
        )
    })
    .await
    .map_err(|e| AppError::Validation(e.to_string()))
}

pub enum GameProcess {
    Direct(Box<tokio::process::Child>),
    Steam(Pid, u64),
}
impl GameProcess {
    pub fn pid(&self) -> Option<u32> {
        match self {
            Self::Direct(child) => child.id(),
            Self::Steam(pid, _) => Some(pid.as_u32()),
        }
    }
    pub async fn wait(&mut self) -> std::io::Result<Option<i32>> {
        match self {
            Self::Direct(child) => Ok(child.wait().await?.code()),
            Self::Steam(pid, start) => {
                let mut system = System::new();
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    system.refresh_processes_specifics(
                        ProcessesToUpdate::Some(&[*pid]),
                        true,
                        ProcessRefreshKind::nothing(),
                    );
                    if !system
                        .process(*pid)
                        .is_some_and(|p| p.start_time() == *start)
                    {
                        return Ok(None);
                    }
                }
            }
        }
    }
}

fn find(system: &mut System, exe: &Path) -> Option<(Pid, u64)> {
    let target = exe.to_string_lossy().replace('\\', "/").to_lowercase();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always)
            .with_cwd(UpdateKind::Always),
    );
    system.processes().iter().find_map(|(&pid, p)| {
        let actual = p
            .exe()
            .unwrap_or(Path::new(""))
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase();
        if actual == target {
            return Some((pid, p.start_time()));
        }
        let argv0 = p
            .cmd()
            .first()?
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase();
        let wine = argv0.trim_start_matches("z:") == target
            || (p.cwd() == exe.parent() && argv0.rsplit('/').next() == target.rsplit('/').next());
        wine.then_some((pid, p.start_time()))
    })
}

pub async fn launch(game: &steam::Game, exe: &Path, args: &[String]) -> AppResult<GameProcess> {
    let mut system = System::new();
    if find(&mut system, exe).is_some() {
        return Err(AppError::Conflict("steamRunning".into()));
    }
    let mut child = crate::platform::steam_command(game).args(args).spawn()?;
    for _ in 0..180 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if let Some((pid, start)) = find(&mut system, exe) {
            return Ok(GameProcess::Steam(pid, start));
        }
        if child.try_wait()?.is_some_and(|s| !s.success()) {
            break;
        }
    }
    Err(AppError::NotFound("steamTimeout".into()))
}
