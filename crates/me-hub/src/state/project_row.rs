use super::{Entry, Project, ProjectError, Result, Role, State};
use me_project::SceneLocation;
use std::borrow::Cow;

pub struct ProjectRow {
    pub entry: Entry,
    pub project: Result<Project>,
    pub script_warning: Option<ProjectError>,
    pub(super) manifest_revision: Option<[u8; 32]>,
    startup: Result<SceneLocation>,
}

impl ProjectRow {
    pub(super) fn read(mut entry: Entry) -> Self {
        let mut manifest_revision = None;
        let project = Project::open_with_manifest_source(&entry.root).map(|(project, source)| {
            manifest_revision = Some(*blake3::hash(&source).as_bytes());
            project
        });
        if let Ok(project) = &project { entry.refresh(project); }
        Self { manifest_revision, ..Self::new(entry, project) }
    }

    pub(crate) fn new(entry: Entry, project: Result<Project>) -> Self {
        // Resolve the scene list (including relocation scans) on snapshot refresh.
        // A row, its details and its tooltip all refer to the same snapshot.
        let startup = project.as_ref().map_err(Clone::clone)
            .and_then(|p| p.scene(None, Role::Editor, false));
        let script_warning = project.as_ref().ok().and_then(Project::script_warning);
        Self { entry, project, startup, script_warning, manifest_revision: None }
    }

    pub(crate) fn scene(&self, state: &State, live: bool) -> Result<Cow<'_, SceneLocation>> {
        let path = (state.selected.as_ref() == Some(&self.entry.root))
            .then(|| state.override_path()).flatten();
        if !live && path.is_none() {
            return self.startup.as_ref().map(Cow::Borrowed).map_err(Clone::clone);
        }
        // One-shot overrides bypass the scene list. Primary actions also need to
        // detect a scene moved or deleted since the last background refresh.
        self.project.as_ref().map_err(Clone::clone)?.scene(path, Role::Editor, false).map(Cow::Owned)
    }
}
