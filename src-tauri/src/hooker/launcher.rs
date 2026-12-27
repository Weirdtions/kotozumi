use crate::{
    error::{AppError, AppResult},
    games::steam::Game,
    platform::{self, LaunchSpec, PlatformRuntime},
};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::process::{Child, Command};

pub trait HookerRuntime {
    fn commands(
        &self,
        platform: &dyn PlatformRuntime,
        game: &LaunchSpec,
        steam: Option<&Game>,
        exe: &Path,
        pid: Option<u32>,
    ) -> AppResult<Vec<Command>>;
}
pub struct LunaTranslator;
impl HookerRuntime for LunaTranslator {
    fn commands(
        &self,
        platform: &dyn PlatformRuntime,
        game: &LaunchSpec,
        steam: Option<&Game>,
        exe: &Path,
        pid: Option<u32>,
    ) -> AppResult<Vec<Command>> {
        let mut commands = vec![];
        if let Some(s) = steam.filter(|s| s.prefix.is_some()) {
            let prefix = s.prefix.as_ref().unwrap();
            if !prefix.is_dir() {
                return Err(AppError::Validation("protonMissing".into()));
            }
            if let Some(proton) = &s.proton {
                // waitforexitandrun would wait for the running game on some Proton builds.
                let dir = proton.parent().unwrap();
                let mut cmd = if let Some(wine) =
                    ["files/bin/wine", "dist/bin/wine", "files/bin/wine64"]
                        .iter()
                        .map(|p| dir.join(p))
                        .find(|p| p.is_file())
                {
                    let mut c = Command::new(wine);
                    c.env("WINEPREFIX", prefix);
                    platform::copy_wine_env(&mut c, pid);
                    c
                } else {
                    let mut c = Command::new(proton);
                    c.arg("waitforexitandrun");
                    c
                };
                cmd.env("STEAM_COMPAT_DATA_PATH", prefix.parent().unwrap())
                    .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", &s.steam_root)
                    .env("SteamAppId", s.app_id.to_string())
                    .arg(exe);
                commands.push(cmd);
            }
            let mut fallback = Command::new("protontricks-launch");
            fallback.arg("--appid").arg(s.app_id.to_string()).arg(exe);
            commands.push(fallback);
        } else {
            let mut spec = game.clone();
            spec.exe_path = exe.into();
            spec.args.clear();
            let mut cmd = platform.build_command(&spec)?;
            if spec.wine_prefix.is_some() && platform.info().uses_compat_layer {
                platform::copy_wine_env(&mut cmd, pid)
            }
            commands.push(cmd)
        }
        for cmd in &mut commands {
            cmd.current_dir(exe.parent().unwrap())
                .kill_on_drop(true)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            platform::isolate(cmd);
        }
        Ok(commands)
    }
}

pub async fn start(
    commands: Vec<Command>,
    port: u16,
    alive: impl Fn() -> bool,
) -> AppResult<Child> {
    let mut last = AppError::Validation("engineFailed".into());
    for mut cmd in commands {
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                last = e.into();
                continue;
            }
        };
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if !alive() {
                platform::stop(&mut child).await;
                return Err(AppError::NotFound("noGame".into()));
            }
            if child.try_wait()?.is_some() {
                break;
            }
            if tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_ok()
            {
                return Ok(child);
            }
        }
        platform::stop(&mut child).await;
    }
    Err(last)
}

#[test]
fn commands_for_all_runners() {
    use platform::{LinuxRuntime, WindowsRuntime};
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("LunaTranslator.exe");
    let spec = LaunchSpec {
        wine_prefix: Some(tmp.path().into()),
        runner: Some("wine64".into()),
        ..Default::default()
    };
    let win = LunaTranslator
        .commands(&WindowsRuntime, &spec, None, &exe, None)
        .unwrap();
    assert_eq!(win[0].as_std().get_program(), exe);
    let wine = LunaTranslator
        .commands(&LinuxRuntime, &spec, None, &exe, None)
        .unwrap();
    assert_eq!(wine[0].as_std().get_program(), "wine64");
    assert!(wine[0]
        .as_std()
        .get_envs()
        .any(|(k, v)| k == "WINEPREFIX" && v == Some(tmp.path().as_os_str())));
    let game = Game {
        app_id: 123,
        name: "VN".into(),
        install_dir: tmp.path().into(),
        executables: vec![],
        steam_root: tmp.path().into(),
        prefix: spec.wine_prefix.clone(),
        prefix_exists: true,
        proton: Some(tmp.path().join("proton")),
    };
    let cmds = LunaTranslator
        .commands(&LinuxRuntime, &spec, Some(&game), &exe, None)
        .unwrap();
    assert_eq!(cmds[0].as_std().get_program(), game.proton.unwrap());
    assert!(cmds[0]
        .as_std()
        .get_envs()
        .any(|(k, _)| k == "STEAM_COMPAT_DATA_PATH"));
    assert_eq!(
        cmds[0].as_std().get_args().next().unwrap(),
        "waitforexitandrun"
    );
    assert_eq!(cmds[1].as_std().get_program(), "protontricks-launch");
    assert_eq!(
        cmds[1].as_std().get_args().take(2).collect::<Vec<_>>(),
        ["--appid", "123"]
    );
}
