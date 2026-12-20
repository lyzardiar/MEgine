//! Native hosts opt in to the engine's Creator compatibility compiler through a project setting.
use crate::{ProjectError, Result, cache_paths::{is_reparse_or_symlink, to_display_path}};
use std::{env, ffi::OsStr, fs, io::ErrorKind, path::{Path, PathBuf}, process::{Command, Stdio}};

pub const SETTINGS_PATH: &str = "ProjectSettings/CreatorScripts.json";
pub const SOURCE_DIR: &str = "CreatorScripts";
pub const RESOURCE_MAP_PATH: &str = "ProjectSettings/CreatorResources.json";
/// Imported projects created before the resource map became an authoring setting.
pub const LEGACY_RESOURCE_MAP_PATH: &str = "Migration/script-resources.json";
const CLI_PATH: &str = "tools/creator-compat/cli.mjs";

/// An absent configuration is the ordinary native workflow, with no Node dependency.
pub fn enabled(project: &Path) -> Result<bool> {
    let path = project.join(SETTINGS_PATH);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(ProjectError::at("CreatorScriptsSettingsUnreadable", &path, error)),
    };
    let parent = path.parent().expect("Creator script settings directory");
    let settings_dir = fs::symlink_metadata(parent)
        .map_err(|error| ProjectError::at("CreatorScriptsSettingsUnreadable", parent, error))?;
    if !metadata.is_file() || is_reparse_or_symlink(&metadata) || !settings_dir.is_dir() || is_reparse_or_symlink(&settings_dir) {
        return Err(ProjectError::at("CreatorScriptsSettingsUnreadable", &path, "expected a regular project-local settings file"));
    }
    Ok(true)
}

/// Compile an opted-in development project before opening a script loader or packaging assets.
/// Always run the engine-owned CLI; never use a project's command, local Node or package scripts.
pub fn compile_if_enabled(project: &Path) -> Result<bool> {
    if !enabled(project)? { return Ok(false); }
    let project = project.canonicalize().map_err(|error| ProjectError::at("CreatorScriptsProjectUnreadable", project, error))?;
    let executable = env::current_exe().and_then(|path| path.canonicalize())
        .map_err(|error| ProjectError::new("CreatorScriptsCompilerUnavailable", error.to_string()))?;
    let source_workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().ok();
    let cli = resolve_cli(&executable, source_workspace.as_deref(), &project).ok_or_else(|| ProjectError::new(
        "CreatorScriptsCompilerUnavailable", "Find tools/creator-compat/cli.mjs in the installed engine or MEngine source workspace."))?;
    let node = env::var_os("PATH").and_then(|path| resolve_node(&project, &path)).ok_or_else(|| ProjectError::new(
        "CreatorScriptsNodeUnavailable", "Install Node.js 18.17 or later and add its trusted installation directory to PATH."))?;
    let output = compiler_command(&node, &cli, &project).output()
        .map_err(|error| ProjectError::at("CreatorScriptsCompilerUnavailable", &node, error))?;
    if !output.status.success() {
        return Err(ProjectError::at("CreatorScriptsCompileFailed", &project,
            format!("{}\n{}", output.status, diagnostic(&output.stdout, &output.stderr))));
    }
    Ok(true)
}

/// A published Player and the legacy demo can run without Node or the original source directory.
pub fn compile_development_player(project: &Path) -> Result<bool> {
    if !project.join(crate::PROJECT_FILE).is_file() || project.join("build-manifest.ron").is_file() { return Ok(false); }
    compile_if_enabled(project)
}

fn resolve_cli(executable: &Path, source_workspace: Option<&Path>, project: &Path) -> Option<PathBuf> {
    executable.ancestors().skip(1).chain(source_workspace).find_map(|root| {
        // A development project may be nested under the engine workspace. It cannot supply the tool.
        if root.starts_with(project) || !(root.join("crates/me-project/Cargo.toml").is_file() || root.join(crate::ENGINE_FILE).is_file()) { return None; }
        let expected = root.join(CLI_PATH);
        let cli = expected.canonicalize().ok()?;
        (cli == expected && cli.is_file() && !cli.starts_with(project)).then_some(cli)
    })
}

fn resolve_node(project: &Path, path: &OsStr) -> Option<PathBuf> {
    let name = if cfg!(windows) { "node.exe" } else { "node" };
    let display_project = to_display_path(project);
    env::split_paths(path).filter(|directory| directory.is_absolute()).find_map(|directory| {
        if to_display_path(&directory).starts_with(&display_project) || directory.canonicalize().ok()?.starts_with(project) { return None; }
        let node = directory.join(name).canonicalize().ok()?;
        (node.is_file() && !node.starts_with(project)).then_some(node)
    })
}

fn compiler_command(node: &Path, cli: &Path, project: &Path) -> Command {
    let mut command = Command::new(node);
    command.current_dir(cli.parent().expect("Creator compiler parent"))
        .arg(to_display_path(cli)).arg("--project").arg(to_display_path(project))
        .env_remove("NODE_OPTIONS").env_remove("NODE_PATH")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

fn diagnostic(stdout: &[u8], stderr: &[u8]) -> String {
    let stdout = String::from_utf8_lossy(stdout);
    let stderr = String::from_utf8_lossy(stderr);
    let message: String = [stderr.trim(), stdout.trim()].into_iter().filter(|part| !part.is_empty())
        .collect::<Vec<_>>().join("\n").chars().take(4000).collect();
    if message.is_empty() { "The Creator script compiler returned no diagnostics.".into() } else { message }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> crate::StagingDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/creator-compiler-tests");
        fs::create_dir_all(&base).unwrap();
        crate::StagingDir::new(&base.canonicalize().unwrap()).unwrap()
    }

    #[test]
    fn creator_compiler_skips_unconfigured_and_published_players() {
        let fixture = fixture();
        let root = fixture.path();
        assert!(!compile_if_enabled(root).unwrap());
        fs::create_dir_all(root.join("ProjectSettings")).unwrap();
        // An invalid opt-in must not affect a demo or a completed package.
        fs::create_dir(root.join(SETTINGS_PATH)).unwrap();
        assert!(!compile_development_player(root).unwrap());
        fs::write(root.join(crate::PROJECT_FILE), b"development").unwrap();
        assert_eq!(compile_development_player(root).unwrap_err().code, "CreatorScriptsSettingsUnreadable");
        fs::write(root.join("build-manifest.ron"), b"published").unwrap();
        assert!(!compile_development_player(root).unwrap());
    }

    #[test]
    fn creator_compiler_resolves_only_engine_tool_and_external_absolute_node() {
        let fixture = fixture();
        let engine = fixture.path().join("engine with space");
        let project = engine.join("tmp/开发 project");
        let trusted = fixture.path().join("Trusted Node");
        let executable = engine.join("target/debug/me-editor.exe");
        let cli = engine.join(CLI_PATH);
        let node_name = if cfg!(windows) { "node.exe" } else { "node" };
        for path in [engine.join("crates/me-project/Cargo.toml"), cli.clone(), project.join(CLI_PATH),
            project.join(crate::ENGINE_FILE), project.join("tools").join(node_name), trusted.join(node_name)] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"fixture, never execute").unwrap();
        }
        let project = project.canonicalize().unwrap();
        let cli = cli.canonicalize().unwrap();
        assert_eq!(resolve_cli(&executable, None, &project), Some(cli.clone()));
        let project_exe = project.join("bin/me-player.exe");
        assert_eq!(resolve_cli(&project_exe, None, &project), Some(cli.clone()));
        let path = env::join_paths([PathBuf::from("."), project.join("tools"), trusted.clone()]).unwrap();
        let node = resolve_node(&project, &path).unwrap();
        assert_eq!(node, trusted.join(node_name).canonicalize().unwrap());
        let command = compiler_command(&node, &cli, &project);
        assert_eq!(command.get_program(), node.as_os_str());
        assert_eq!(command.get_current_dir(), cli.parent());
        assert_eq!(command.get_args().collect::<Vec<_>>(), [to_display_path(&cli).as_os_str(), OsStr::new("--project"), to_display_path(&project).as_os_str()]);
        for variable in ["NODE_OPTIONS", "NODE_PATH"] {
            assert!(command.get_envs().any(|(key, value)| key == variable && value.is_none()));
        }
    }

    #[test]
    fn creator_compiler_reports_unicode_diagnostics_and_handles_empty_output() {
        assert!(diagnostic(b"output", "脚本编译失败".as_bytes()).contains("脚本编译失败\noutput"));
        assert!(diagnostic(&[], &[]).contains("no diagnostics"));
    }
}
