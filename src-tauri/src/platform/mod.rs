//! OS abstraction. Everything OS-specific (Wine/Proton, Win32, compositor IPC…)
//! lives behind [`PlatformRuntime`]; this file is the **only** place that
//! selects an implementation with `cfg`.
//!

pub mod capture;
mod linux_capture;
#[cfg(target_os = "windows")]
mod win_capture;
#[cfg(not(target_os = "windows"))]
impl capture::Capture for windows::WindowsRuntime {}
mod linux;
mod windows;

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use serde::Serialize;
use tokio::process::{Child, Command};

pub use linux::LinuxRuntime;
pub use windows::WindowsRuntime;

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("El ejecutable no existe: {0}")]
    ExecutableNotFound(String),
    #[error("El prefijo de Wine no existe: {0}")]
    PrefixNotFound(String),
    #[error("Argumentos de lanzamiento inválidos: {0}")]
    InvalidArgs(String),
    #[error("No se pudo iniciar «{program}»: {source}")]
    Spawn {
        program: String,
        #[source]
        source: io::Error,
    },
}

/// Everything needed to start a game, already resolved against per-game
/// overrides and global settings.
#[derive(Debug, Clone, Default)]
pub struct LaunchSpec {
    pub exe_path: PathBuf,
    pub args: Vec<String>,
    pub wine_prefix: Option<PathBuf>,
    pub runner: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerOption {
    pub label: String,
    pub command: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    /// `linux`, `windows`, `macos`…
    pub os: &'static str,
    /// Whether Windows executables need a compatibility layer (Wine/Proton).
    pub uses_compat_layer: bool,
    pub default_runner: Option<String>,
    pub runners: Vec<RunnerOption>,
}

pub trait PlatformRuntime: capture::Capture + Send + Sync + 'static {
    fn steam_roots(&self) -> Vec<PathBuf>;
    fn info(&self) -> PlatformInfo;

    /// Builds (without spawning) the OS command for a launch spec.
    fn build_command(&self, spec: &LaunchSpec) -> Result<Command, PlatformError>;

    /// Validates paths and spawns the game detached from stdio.
    fn spawn(&self, spec: &LaunchSpec) -> Result<Child, PlatformError> {
        if !spec.exe_path.is_file() {
            return Err(PlatformError::ExecutableNotFound(
                spec.exe_path.display().to_string(),
            ));
        }
        if let Some(prefix) = &spec.wine_prefix {
            if !prefix.is_dir() {
                return Err(PlatformError::PrefixNotFound(prefix.display().to_string()));
            }
        }
        let mut cmd = self.build_command(spec)?;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(false);
        let program = cmd.as_std().get_program().to_string_lossy().into_owned();
        cmd.spawn()
            .map_err(|source| PlatformError::Spawn { program, source })
    }
}

/// Runtime for the OS this binary was compiled for.
pub fn current() -> Arc<dyn PlatformRuntime> {
    #[cfg(target_os = "windows")]
    {
        Arc::new(WindowsRuntime)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Arc::new(LinuxRuntime)
    }
}

/// Working directory for a game: the folder containing its executable.
pub(crate) fn working_dir(exe: &Path) -> Option<&Path> {
    exe.parent().filter(|p| !p.as_os_str().is_empty())
}

/// Splits a launch-argument string, honouring `"double"` / `'single'` quotes.
pub fn split_args(input: &str) -> Result<Vec<String>, PlatformError> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') if matches!(chars.peek(), Some('"') | Some('\\')) => {
                current.push(chars.next().unwrap_or_default());
            }
            (Some(_), c) => current.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_token = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_token {
                    args.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            (None, c) => {
                current.push(c);
                in_token = true;
            }
        }
    }
    if let Some(q) = quote {
        return Err(PlatformError::InvalidArgs(format!(
            "comilla {q} sin cerrar"
        )));
    }
    if in_token {
        args.push(current);
    }
    Ok(args)
}

pub fn steam_command(game: &crate::games::steam::Game) -> Command {
    let mut cmd = if cfg!(windows) {
        Command::new(game.steam_root.join("steam.exe"))
    } else if game
        .steam_root
        .to_string_lossy()
        .contains("com.valvesoftware.Steam")
    {
        let mut c = Command::new("flatpak");
        c.args(["run", "com.valvesoftware.Steam"]);
        c
    } else {
        Command::new("steam")
    };
    cmd.arg("-applaunch").arg(game.app_id.to_string());
    cmd
}
pub fn open_folder(path: &Path) -> io::Result<()> {
    Command::new(if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    })
    .arg(path)
    .spawn()?;
    Ok(())
}
pub fn isolate(cmd: &mut Command) {
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(not(unix))]
    let _ = cmd;
}
pub async fn stop(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(None)) {
        return;
    }
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        // This group was created exclusively for our own managed child.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGTERM);
        }
        if tokio::time::timeout(std::time::Duration::from_secs(2), child.wait())
            .await
            .is_ok()
        {
            return;
        }
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        windows::request_close(pid);
        if tokio::time::timeout(std::time::Duration::from_secs(2), child.wait())
            .await
            .is_ok()
        {
            return;
        }
    }
    let _ = child.kill().await;
}

pub fn copy_wine_env(cmd: &mut Command, pid: Option<u32>) {
    #[cfg(target_os = "linux")]
    if let Some(data) = pid.and_then(|p| std::fs::read(format!("/proc/{p}/environ")).ok()) {
        for pair in String::from_utf8_lossy(&data).split('\0') {
            if let Some((key, val)) = pair.split_once('=') {
                if matches!(key, "WINESERVER" | "WINELOADER" | "WINEFSYNC" | "WINEESYNC") {
                    cmd.env(key, val);
                }
            }
        }
    }
    let _ = (cmd, pid);
}

#[cfg(test)]
pub fn test_command() -> Command {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("ping.exe");
        c.args(["-n", "15", "127.0.0.1"]);
        c
    } else {
        let mut c = Command::new("sleep");
        c.arg("15");
        c
    };
    cmd.stdout(Stdio::null()).kill_on_drop(true);
    cmd
}

#[cfg(test)]
pub fn test_child() -> Child {
    let mut cmd = test_command();
    isolate(&mut cmd);
    cmd.spawn().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_arguments() {
        assert_eq!(split_args("").unwrap(), Vec::<String>::new());
        assert_eq!(split_args("-a  -b").unwrap(), ["-a", "-b"]);
        assert_eq!(
            split_args(r#"--save "C:\Saves\My Game" 'x y' "" "q\"uote""#).unwrap(),
            ["--save", r"C:\Saves\My Game", "x y", "", "q\"uote"]
        );
        assert!(split_args("\"open").is_err());
    }

    #[test]
    fn spawn_rejects_missing_executable() {
        let spec = LaunchSpec {
            exe_path: "/definitely/not/here.exe".into(),
            ..Default::default()
        };
        assert!(matches!(
            current().spawn(&spec),
            Err(PlatformError::ExecutableNotFound(_))
        ));
    }
}
