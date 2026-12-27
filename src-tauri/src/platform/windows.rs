//! Windows runtime: executables run natively with their folder as working directory.

use tokio::process::Command;

use super::{working_dir, LaunchSpec, PlatformError, PlatformInfo, PlatformRuntime};

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsRuntime;

impl PlatformRuntime for WindowsRuntime {
    fn info(&self) -> PlatformInfo {
        PlatformInfo {
            os: std::env::consts::OS,
            uses_compat_layer: false,
            default_runner: None,
            runners: Vec::new(),
        }
    }

    fn build_command(&self, spec: &LaunchSpec) -> Result<Command, PlatformError> {
        let mut cmd = Command::new(&spec.exe_path);
        cmd.args(&spec.args);
        if let Some(dir) = working_dir(&spec.exe_path) {
            cmd.current_dir(dir);
        }
        Ok(cmd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn runs_exe_directly_in_its_folder() {
        let spec = LaunchSpec {
            exe_path: Path::new("games").join("VN").join("game.exe"),
            args: vec!["-w".into()],
            wine_prefix: Some("ignored".into()),
            runner: Some("ignored".into()),
        };
        let cmd = WindowsRuntime.build_command(&spec).unwrap();
        let std = cmd.as_std();
        assert_eq!(std.get_program(), spec.exe_path.as_os_str());
        assert_eq!(std.get_args().collect::<Vec<_>>(), ["-w"]);
        assert_eq!(std.get_current_dir(), Some(Path::new("games").join("VN").as_path()));
        assert_eq!(std.get_envs().count(), 0);
    }
}
