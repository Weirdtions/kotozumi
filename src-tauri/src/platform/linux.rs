//! Linux runtime: Windows executables run through Wine, Proton or umu-launcher
//! with a Japanese locale forced so Shift-JIS VNs render correctly.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use tokio::process::Command;

use super::{working_dir, LaunchSpec, PlatformError, PlatformInfo, PlatformRuntime, RunnerOption};

pub const DEFAULT_RUNNER: &str = "wine";
const JA_LOCALE: &str = "ja_JP.UTF-8";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunnerKind {
    Wine,
    /// Valve's `proton` script: `proton run game.exe`, prefix via `STEAM_COMPAT_DATA_PATH`.
    Proton,
    /// umu-launcher: `umu-run game.exe`, prefix via `WINEPREFIX`.
    Umu,
}

impl RunnerKind {
    pub(crate) fn detect(runner: &str) -> Self {
        let name = Path::new(runner)
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or(runner)
            .to_ascii_lowercase();
        if name.starts_with("umu") {
            RunnerKind::Umu
        } else if name == "proton" || name.starts_with("proton") {
            RunnerKind::Proton
        } else {
            RunnerKind::Wine
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxRuntime;

fn is_windows_binary(exe: &Path) -> bool {
    exe.extension().and_then(OsStr::to_str).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "exe" | "bat" | "msi" | "lnk"
        )
    })
}

fn which(program: &str) -> Option<PathBuf> {
    let candidate = Path::new(program);
    if candidate.components().count() > 1 {
        return candidate.is_file().then(|| candidate.to_path_buf());
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
}

/// Proton builds installed through Steam or compatibilitytools.d.
fn discover_proton_builds() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let roots = [
        home.join(".steam/steam/steamapps/common"),
        home.join(".local/share/Steam/steamapps/common"),
        home.join(".steam/root/compatibilitytools.d"),
        home.join(".local/share/Steam/compatibilitytools.d"),
    ];
    let mut found: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| std::fs::read_dir(root).ok())
        .flat_map(|entries| entries.filter_map(Result::ok))
        .map(|entry| entry.path().join("proton"))
        .filter(|p| p.is_file())
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    found.sort();
    found.dedup();
    found
}

impl PlatformRuntime for LinuxRuntime {
    fn installation(&self) -> super::Installation {
        let exe = std::env::current_exe().unwrap_or_default();
        let owner = |tool: &str, flag: &str| {
            std::process::Command::new(tool)
                .arg(flag)
                .arg(&exe)
                .output()
                .ok()
                .filter(|out| out.status.success())
                .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        };
        // AUR and our Arch repo repackage the Debian binary, retaining its
        // embedded Deb marker. An installed file's actual owner takes precedence.
        classify(
            tauri::utils::platform::bundle_type(),
            owner("/usr/bin/pacman", "-Qoq").as_deref(),
            owner("/usr/bin/dpkg-query", "-S").is_some(),
            std::env::var_os("APPIMAGE").is_some_and(|p| Path::new(&p).is_file()),
        )
    }
    fn steam_roots(&self) -> Vec<PathBuf> {
        let Some(home) = std::env::var_os("HOME") else {
            return vec![];
        };
        [
            ".local/share/Steam",
            ".steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ]
        .map(|p| Path::new(&home).join(p))
        .to_vec()
    }
    fn info(&self) -> PlatformInfo {
        let mut runners: Vec<RunnerOption> = ["wine", "umu-run"]
            .into_iter()
            .map(|cmd| RunnerOption {
                label: cmd.to_owned(),
                command: cmd.to_owned(),
                available: which(cmd).is_some(),
            })
            .collect();
        runners.extend(discover_proton_builds().into_iter().map(|path| {
            RunnerOption {
                label: path
                    .parent()
                    .and_then(Path::file_name)
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Proton".into()),
                command: path.to_string_lossy().into_owned(),
                available: true,
            }
        }));
        PlatformInfo {
            os: std::env::consts::OS,
            uses_compat_layer: true,
            default_runner: Some(DEFAULT_RUNNER.into()),
            runners,
        }
    }

    fn build_command(&self, spec: &LaunchSpec) -> Result<Command, PlatformError> {
        let runner = spec
            .runner
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .unwrap_or(DEFAULT_RUNNER);

        let mut cmd = if is_windows_binary(&spec.exe_path) {
            let kind = RunnerKind::detect(runner);
            let mut cmd = Command::new(runner);
            if kind == RunnerKind::Proton {
                cmd.arg("run");
                if std::env::var_os("STEAM_COMPAT_CLIENT_INSTALL_PATH").is_none() {
                    if let Some(home) = std::env::var_os("HOME") {
                        cmd.env(
                            "STEAM_COMPAT_CLIENT_INSTALL_PATH",
                            PathBuf::from(home).join(".steam/steam"),
                        );
                    }
                }
            }
            if kind == RunnerKind::Umu && std::env::var_os("GAMEID").is_none() {
                cmd.env("GAMEID", "umu-default");
            }
            if let Some(prefix) = &spec.wine_prefix {
                let var = if kind == RunnerKind::Proton {
                    "STEAM_COMPAT_DATA_PATH"
                } else {
                    "WINEPREFIX"
                };
                cmd.env(var, prefix);
            }
            cmd.arg(&spec.exe_path);
            cmd
        } else {
            // Native Linux builds / scripts are executed directly.
            Command::new(&spec.exe_path)
        };

        cmd.args(&spec.args)
            .env("LANG", JA_LOCALE)
            .env("LC_ALL", JA_LOCALE);
        if let Some(dir) = working_dir(&spec.exe_path) {
            cmd.current_dir(dir);
        }
        Ok(cmd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn envs(cmd: &Command) -> Vec<(OsString, Option<OsString>)> {
        cmd.as_std()
            .get_envs()
            .map(|(k, v)| (k.to_owned(), v.map(OsStr::to_owned)))
            .collect()
    }

    fn env_of(cmd: &Command, key: &str) -> Option<String> {
        envs(cmd)
            .into_iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v)
            .map(|v| v.to_string_lossy().into_owned())
    }

    fn args(cmd: &Command) -> Vec<String> {
        cmd.as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn wine_launch_sets_locale_prefix_and_cwd() {
        let spec = LaunchSpec {
            exe_path: "/games/Sakura/SakuraNoUta.exe".into(),
            args: vec!["-windowed".into()],
            wine_prefix: Some("/prefixes/vn".into()),
            runner: None,
        };
        let cmd = LinuxRuntime.build_command(&spec).unwrap();
        assert_eq!(cmd.as_std().get_program(), "wine");
        assert_eq!(args(&cmd), ["/games/Sakura/SakuraNoUta.exe", "-windowed"]);
        assert_eq!(env_of(&cmd, "WINEPREFIX").as_deref(), Some("/prefixes/vn"));
        assert_eq!(env_of(&cmd, "LANG").as_deref(), Some("ja_JP.UTF-8"));
        assert_eq!(env_of(&cmd, "LC_ALL").as_deref(), Some("ja_JP.UTF-8"));
        assert_eq!(
            cmd.as_std().get_current_dir(),
            Some(Path::new("/games/Sakura"))
        );
    }

    #[test]
    fn proton_uses_run_verb_and_compat_data_path() {
        let spec = LaunchSpec {
            exe_path: "/games/a/game.exe".into(),
            wine_prefix: Some("/compat/a".into()),
            runner: Some("/steam/common/Proton 9.0/proton".into()),
            ..Default::default()
        };
        let cmd = LinuxRuntime.build_command(&spec).unwrap();
        assert_eq!(args(&cmd), ["run", "/games/a/game.exe"]);
        assert_eq!(
            env_of(&cmd, "STEAM_COMPAT_DATA_PATH").as_deref(),
            Some("/compat/a")
        );
        assert_eq!(env_of(&cmd, "WINEPREFIX"), None);
    }

    #[test]
    fn umu_uses_wineprefix() {
        let spec = LaunchSpec {
            exe_path: "/games/a/game.exe".into(),
            wine_prefix: Some("/pfx".into()),
            runner: Some("umu-run".into()),
            ..Default::default()
        };
        let cmd = LinuxRuntime.build_command(&spec).unwrap();
        assert_eq!(cmd.as_std().get_program(), "umu-run");
        assert_eq!(env_of(&cmd, "WINEPREFIX").as_deref(), Some("/pfx"));
    }

    #[test]
    fn native_binaries_run_directly() {
        let spec = LaunchSpec {
            exe_path: "/games/native/start.sh".into(),
            ..Default::default()
        };
        let cmd = LinuxRuntime.build_command(&spec).unwrap();
        assert_eq!(cmd.as_std().get_program(), "/games/native/start.sh");
        assert_eq!(env_of(&cmd, "LANG").as_deref(), Some("ja_JP.UTF-8"));
    }

    #[test]
    fn detects_runner_kinds() {
        assert_eq!(RunnerKind::detect("wine"), RunnerKind::Wine);
        assert_eq!(RunnerKind::detect("/usr/bin/wine64"), RunnerKind::Wine);
        assert_eq!(RunnerKind::detect("umu-run"), RunnerKind::Umu);
        assert_eq!(
            RunnerKind::detect("/x/GE-Proton9-20/proton"),
            RunnerKind::Proton
        );
    }
}

fn classify(
    bundle: Option<tauri::utils::config::BundleType>,
    pacman: Option<&str>,
    dpkg: bool,
    appimage: bool,
) -> super::Installation {
    use super::Installation as I;
    use tauri::utils::config::BundleType as B;
    if let Some(name) = pacman {
        return if name == "kotozumi-bin" {
            I::Aur
        } else {
            I::Pacman
        };
    }
    if dpkg {
        return I::Deb;
    }
    match bundle {
        Some(B::Deb) => I::Deb,
        Some(B::Pacman) => I::Pacman,
        Some(B::AppImage) if appimage => I::AppImage,
        _ => I::Manual,
    }
}
#[test]
fn package_owner_precedes_bundle_or_inherited_environment() {
    use super::Installation as I;
    use tauri::utils::config::BundleType as B;
    assert_eq!(
        classify(Some(B::Deb), Some("kotozumi"), false, true),
        I::Pacman
    );
    assert_eq!(
        classify(Some(B::Deb), Some("kotozumi-bin"), false, false),
        I::Aur
    );
    assert_eq!(classify(None, None, true, true), I::Deb);
    assert_eq!(classify(Some(B::Deb), None, false, false), I::Deb);
    assert_eq!(classify(Some(B::AppImage), None, false, true), I::AppImage);
    assert_eq!(classify(None, None, false, true), I::Manual);
}
