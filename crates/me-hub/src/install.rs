//! Installed engine discovery, executable verification, and template creation.

use crate::catalog::Store;
use me_project::{ENGINE_FILE, EngineInfo, EngineManifest, Project, ProjectError, ProjectTemplate, Result, Role, SCHEMA_VERSION, contained_file, same_directory};
use std::{fs, path::{Path, PathBuf}, process::{Command, Stdio}, thread, time::{Duration, Instant}};

pub const ROLES: [Role; 3] = [Role::Editor, Role::Cli, Role::Player];

#[derive(Clone)]
pub struct Install {
    pub root: PathBuf,
    pub manifest: EngineManifest,
}

impl Install {
    pub fn load(dir: &Path) -> Result<Self> {
        let unavailable = |err| ProjectError::at("EngineUnavailable", dir, err);
        let root = dir.canonicalize().map_err(unavailable)?;
        let path = root.join(ENGINE_FILE);
        let source = fs::read_to_string(&path).map_err(|err| ProjectError::at("EngineUnavailable", &path, err))?;
        let manifest: EngineManifest = ron::from_str(&source).map_err(|err| ProjectError::at("EngineIdentityMismatch", &path, err))?;
        if manifest.schema_version != SCHEMA_VERSION || semver::Version::parse(&manifest.engine_version).is_err() || manifest.build_id.trim().is_empty() {
            return Err(ProjectError::at("EngineIdentityMismatch", &path, "invalid engine schema, version or build ID"));
        }
        if manifest.host_os != std::env::consts::OS || manifest.host_arch != std::env::consts::ARCH {
            return Err(ProjectError::at("EngineUnavailable", &path, format!("installed for {}-{}", manifest.host_os, manifest.host_arch)));
        }
        Ok(Self { root, manifest })
    }

    pub fn verify(&self, role: Role) -> Result<PathBuf> {
        let path = self.manifest.executable(role).ok_or_else(|| ProjectError::at("EngineUnavailable", &self.root, format!("missing {} executable", role.flag())))?;
        let executable = contained_file(&self.root, path, "EngineUnavailable")
            .map_err(|err| ProjectError::at("EngineUnavailable", &self.root, err))?;
        let mut command = Command::new(&executable);
        hide_console(&mut command);
        let mut child = command.arg("--engine-info").current_dir(&self.root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
            .map_err(|err| ProjectError::at("EngineUnavailable", &executable, err))?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let verification = loop {
            match child.try_wait() {
                Ok(Some(_)) => break child.wait_with_output().map_err(|err| ProjectError::at("EngineUnavailable", &executable, err))?,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ProjectError::at("EngineUnavailable", &executable, "--engine-info did not complete"));
                }
            }
        };
        let info: Option<EngineInfo> = std::str::from_utf8(&verification.stdout).ok().and_then(|text| ron::from_str(text).ok());
        let expected = self.manifest.expected_info(role);
        if !verification.status.success() || info.as_ref() != Some(&expected) {
            return Err(ProjectError::at("EngineIdentityMismatch", &executable, format!("expected {expected:?}, reported {info:?} ({})", verification.status)));
        }
        Ok(executable)
    }

    pub fn verify_registration(&self) -> Result<()> {
        for role in ROLES {
            if self.manifest.executable(role).is_some() {
                self.verify(role)?;
            }
        }
        Ok(())
    }

    pub fn matches(&self, project: &Project) -> bool {
        project.manifest.matches(&self.manifest.engine_version, &self.manifest.build_id)
    }
}

pub fn roots(store: &Store) -> Result<Vec<PathBuf>> {
    let mut roots = store.load()?.engines;
    if let Ok(exe) = std::env::current_exe() && let Some(root) = exe.parent()
        && root.join(ENGINE_FILE).is_file() && !roots.iter().any(|known| same_directory(known, root))
    {
        roots.push(root.to_owned());
    }
    Ok(roots)
}

pub fn select(store: &Store, project: &Project, explicit: Option<&Path>, role: Role) -> Result<(Install, PathBuf)> {
    let mismatch = |installed: String| ProjectError::at("VersionMismatch", &project.root,
        format!("required {} {:?}; installed {installed}", project.manifest.engine_version, project.manifest.engine_build));
    if let Some(dir) = explicit {
        let install = Install::load(dir)?;
        let path = install.verify(role)?;
        if !install.matches(project) {
            return Err(mismatch(format!("{} [{}]", install.manifest.engine_version, install.manifest.build_id)));
        }
        return Ok((install, path));
    }

    let mut matches = Vec::new();
    let mut available = Vec::new();
    let mut error = None;
    for root in roots(store)? {
        let install = match Install::load(&root) {
            Ok(install) => install,
            Err(err) => { error.get_or_insert(err); continue; }
        };
        match install.verify(role) {
            Ok(path) => {
                available.push(format!("{} [{}]", install.manifest.engine_version, install.manifest.build_id));
                if install.matches(project) { matches.push((install, path)); }
            }
            Err(err) if install.matches(project) => { error = Some(err); }
            Err(err) => { error.get_or_insert(err); }
        }
    }
    if matches.len() == 1 { return Ok(matches.remove(0)); }
    if matches.is_empty() {
        if error.as_ref().is_some_and(|err| err.code == "EngineIdentityMismatch") || available.is_empty() {
            return Err(error.unwrap_or_else(|| ProjectError::new("EngineUnavailable", format!("no usable {} installation", role.flag()))));
        }
        return Err(mismatch(available.join(", ")));
    }
    if let Some(selection) = store.load()?.entries.into_iter().find(|entry| same_directory(&entry.root, &project.root)).and_then(|entry| entry.engine)
        && let Some(index) = matches.iter().position(|(install, _)| same_directory(&selection, &install.root))
    {
        return Ok(matches.remove(index));
    }
    Err(ProjectError::new("SelectEngine", format!("choose a matching installation: {}", matches.iter().map(|(install, _)| install.root.display().to_string()).collect::<Vec<_>>().join(", "))))
}

pub fn scaffold(store: &Store, path: &Path, name: &str, template: ProjectTemplate, engine: &Path) -> Result<Project> {
    store.load()?;
    let install = Install::load(engine)?;
    let cli = install.verify(Role::Cli)?;
    let mut command = Command::new(cli);
    hide_console(&mut command);
    let output = command.arg("new").arg(path).args(["--template", template.flag(), "--name", name]).stdin(Stdio::null()).output()
        .map_err(|err| ProjectError::at("ScaffoldFailed", path, err))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        let message = error.trim();
        return Err(scaffold_error(output.status.code(), message, path, template));
    }
    let project = Project::open(path)?;
    if !install.matches(&project) || project.manifest.engine_build.as_deref() != Some(&install.manifest.build_id)
        || project.manifest.template != Some(template) || project.manifest.name != name.trim()
    {
        return Err(ProjectError::at("ScaffoldFailed", path, "created manifest differs from selected build or template"));
    }
    project.scene(None, Role::Editor, true)?;
    store.update(|state| Ok(state.register(&project)))?;
    Ok(project)
}

pub(crate) fn scaffold_error(exit: Option<i32>, message: &str, path: &Path, template: ProjectTemplate) -> ProjectError {
    let (code, detail) = message.split_once(':').unwrap_or(("ScaffoldFailed", message));
    let detail = detail.trim();
    let template_argument = detail.starts_with("expected 2d or 3d,")
        || detail.starts_with("expected 2d|3d,")
        || detail.starts_with("--template ")
        || (["unknown template", "invalid template", "unknown project template", "invalid project template"].iter()
            .any(|prefix| detail.starts_with(prefix)) && detail.contains(template.flag()));
    if exit == Some(2) && code == "InvalidArgument" && matches!(template, ProjectTemplate::Pixel2D | ProjectTemplate::Empty) && template_argument {
        return ProjectError::new("UnsupportedTemplate", format!("The selected engine build does not support the {} template.\nSelect a newer engine or choose Canvas 2D or Basic 3D.", template.display_name()));
    }
    ProjectError::at(code, path, detail)
}

pub fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = command;
}
