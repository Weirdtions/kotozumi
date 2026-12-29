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
                    c.arg("runinprefix");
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
                .stderr(Stdio::piped());
            platform::isolate(cmd);
        }
        Ok(commands)
    }
}

// Drain continuously so verbose Wine output cannot block startup or grow unbounded.
async fn diagnostic_tail(
    mut pipe: tokio::process::ChildStderr,
    tail: std::sync::Arc<std::sync::Mutex<String>>,
) {
    use tokio::io::AsyncReadExt;
    let mut buf = [0; 2048];
    while let Ok(n) = pipe.read(&mut buf).await {
        if n == 0 {
            break;
        }
        let mut text = tail.lock().unwrap_or_else(|e| e.into_inner());
        text.extend(
            String::from_utf8_lossy(&buf[..n])
                .chars()
                .filter(|c| !c.is_control() || *c == '\n'),
        );
        if text.len() > 2048 {
            let mut cut = text.len() - 2048;
            while !text.is_char_boundary(cut) {
                cut += 1;
            }
            text.drain(..cut);
        }
    }
}

pub async fn start(
    commands: Vec<Command>,
    socket: &crate::texthook::TexthookManager,
    url: &str,
    alive: impl Fn() -> bool,
) -> AppResult<Child> {
    use crate::events::TexthookStatus;
    let mut report = vec![url.to_owned()];
    let mut reason = "engineSpawn";
    for mut cmd in commands {
        if !alive() {
            return Err(AppError::NotFound("noGame".into()));
        }
        let program = cmd.as_std().get_program().to_string_lossy().into_owned();
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                report.push(format!("{program} — {e}"));
                continue;
            }
        };
        let tail = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let mut reader = child
            .stderr
            .take()
            .map(|pipe| tokio::spawn(diagnostic_tail(pipe, tail.clone())));
        socket.connect(Some(url.into()))?;
        let mut failure = "timeout (45 s)".to_string();
        reason = "engineTimeout";
        let mut ws_error = None;
        let started = tokio::time::Instant::now();
        while started.elapsed() < Duration::from_secs(45) {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if !alive() {
                platform::stop(&mut child).await;
                return Err(AppError::NotFound("noGame".into()));
            }
            if let Some(status) = child.try_wait()? {
                failure = status.to_string();
                reason = "engineExited";
                break;
            }
            let state = socket.status();
            if state.url != url || state.status == TexthookStatus::Disconnected {
                platform::stop(&mut child).await;
                return Err(AppError::Conflict("engineCancelled".into()));
            }
            if state.status == TexthookStatus::Connected {
                return Ok(child);
            }
            if state.message.is_some() {
                ws_error = state.message;
            }
        }
        platform::stop(&mut child).await;
        if let Some(task) = reader.as_mut() {
            if tokio::time::timeout(Duration::from_millis(300), task)
                .await
                .is_err()
            {
                reader.unwrap().abort();
            }
        }
        let text = tail.lock().unwrap_or_else(|e| e.into_inner());
        report.push(format!(
            "{program} — {failure}\n{}\n{}",
            ws_error.unwrap_or_default(),
            text.trim()
        ));
    }
    Err(AppError::Validation(format!(
        "{reason}\n{}",
        report.join("\n\n")
    )))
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
    assert_eq!(cmds[0].as_std().get_args().next().unwrap(), "runinprefix");
    assert_eq!(cmds[1].as_std().get_program(), "protontricks-launch");
    assert_eq!(
        cmds[1].as_std().get_args().take(2).collect::<Vec<_>>(),
        ["--appid", "123"]
    );
}

#[tokio::test]
async fn startup_keeps_failure_details_across_fallbacks() {
    let url = "ws://127.0.0.1:0/api/ws/text/origin";
    let socket = crate::texthook::TexthookManager::new(url.into(), 200);
    let mut exiting = Command::new(std::env::current_exe().unwrap());
    exiting
        .arg("--invalid-kotozumi-test-option")
        .stderr(Stdio::piped());
    let err = start(
        vec![exiting, Command::new("missing-kotozumi-runner")],
        &socket,
        url,
        || true,
    )
    .await
    .unwrap_err()
    .to_string();
    socket.disconnect();
    assert!(err.starts_with("engineExited\n"));
    assert!(err.contains("invalid-kotozumi-test-option"));
    assert!(err.contains("missing-kotozumi-runner"));
}

#[tokio::test]
async fn startup_requires_a_websocket_handshake() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/api/ws/text/origin", listener.local_addr().unwrap());
    let socket = crate::texthook::TexthookManager::new(url.clone(), 200);
    let mut cmd = platform::test_command();
    platform::isolate(&mut cmd);
    let server = async {
        let (stream, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_millis(450)).await;
        tokio_tungstenite::accept_async(stream).await.unwrap()
    };
    let (result, _ws) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(start(vec![cmd], &socket, &url, || true), server)
    })
    .await
    .unwrap();
    let mut child = result.unwrap();
    assert_eq!(
        socket.status().status,
        crate::events::TexthookStatus::Connected
    );
    socket.disconnect();
    platform::stop(&mut child).await;
}
