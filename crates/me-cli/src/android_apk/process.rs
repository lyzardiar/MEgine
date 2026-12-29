use super::{AndroidBuildError, Result, signing::RELEASE_ENV};
use std::{env, path::{Path, PathBuf}, process::Command};

pub(super) fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    for name in RELEASE_ENV { command.env_remove(name); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

pub(super) fn run(command: &mut Command, exit: i32, code: &'static str, hint: &str) -> Result<String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let output = command.output().map_err(|error| AndroidBuildError::new(exit, code, format!("{program}: {error}"), hint))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}\n{stderr}");
    if output.status.success() { return Ok(combined); }
    let mut lines: Vec<_> = combined.lines().map(str::trim).filter(|line| !line.is_empty()).rev().take(12).collect();
    lines.reverse();
    let diagnostic: String = lines.join(" | ").chars().take(1800).collect();
    Err(AndroidBuildError::new(exit, code, format!("{program} ({}): {diagnostic}", output.status), hint))
}

pub(super) fn executable(directory: &Path, name: &str) -> PathBuf {
    directory.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() })
}

pub(super) fn launcher(directory: &Path, name: &str) -> PathBuf {
    directory.join(if cfg!(windows) { format!("{name}.bat") } else { name.to_owned() })
}

pub(super) fn path_tool(name: &str, script: bool) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).find_map(|directory| {
        let program = if script { launcher(&directory, name) } else { executable(&directory, name) };
        program.is_file().then(|| absolute(&program))
    })
}

pub(super) fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned())
}

pub(super) fn home() -> Option<PathBuf> {
    env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).filter(|value| !value.is_empty()).map(PathBuf::from)
}
