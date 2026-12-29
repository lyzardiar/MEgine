use crate::state::BuildTarget;
use std::{path::Path, process::Command};

pub(super) const PLAYER: &str = "me-player";
pub(super) const MAC_PLAYER: &str = "Contents/MacOS/me-player";
pub(super) const MAC_RESOURCES: &str = "Contents/Resources";

pub(super) fn output_name(target: BuildTarget) -> &'static str {
    if target == BuildTarget::MacOs { "Player.app" } else { "Player" }
}

pub(super) fn require_executable(path: &Path) -> Result<(), String> {
    let file = me_project::open_plain_file(path, false, false).map_err(|error| format!("{}: {error}", path.display()))?;
    let metadata = file.metadata().map_err(|error| format!("{}: {error}", path.display()))?;
    if metadata.len() == 0 { return Err(format!("Empty executable: {}", path.display())); }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 { return Err(format!("Missing executable permission: {}", path.display())); }
    }
    Ok(())
}

pub(super) fn launch_command(target: BuildTarget, path: &Path) -> Option<Command> {
    let parent = path.parent()?;
    match target {
        BuildTarget::Linux => {
            let mut command = Command::new(path);
            command.current_dir(parent);
            Some(command)
        }
        BuildTarget::MacOs => {
            let mut command = Command::new("/usr/bin/open");
            command.arg("-n").arg(path).current_dir(parent);
            Some(command)
        }
        _ => None,
    }
}
