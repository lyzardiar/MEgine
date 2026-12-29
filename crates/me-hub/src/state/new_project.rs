use super::{Modal, State, Update};
use crate::{install::scaffold, templates::TemplatePage};
use me_project::{ProjectError, ProjectTemplate, Result, Role, relative_path, same_directory};
use std::{path::{Path, PathBuf}, thread};

pub struct Draft {
    pub name: String,
    pub parent: String,
    pub(super) picked_parent: Option<PathBuf>,
    pub folder: String,
    pub manual_folder: bool,
    pub template: ProjectTemplate,
    starter_template: ProjectTemplate,
    pub engine: Option<PathBuf>,
    pub engine_menu: bool,
    pub engine_offset: usize,
    pub busy: bool,
}

impl Draft {
    pub fn template_page(&self) -> TemplatePage { TemplatePage::for_template(self.template) }

    pub fn select_template(&mut self, template: ProjectTemplate) {
        self.template = template;
        if self.template_page() == TemplatePage::Starters { self.starter_template = template; }
    }

    pub fn show_template_page(&mut self, page: TemplatePage) {
        self.select_template(match page { TemplatePage::Starters => self.starter_template, TemplatePage::Samples => ProjectTemplate::CavernLantern });
    }

    pub fn pick_parent(&mut self, path: PathBuf) {
        self.parent = path.to_string_lossy().into_owned();
        self.picked_parent = Some(path);
    }

    pub fn parent_path(&self) -> &Path {
        self.picked_parent.as_deref().unwrap_or_else(|| Path::new(self.parent.trim()))
    }

    pub fn target(&self) -> Result<PathBuf> {
        if self.name.trim().is_empty() { return Err(ProjectError::new("InvalidDestination", "enter a project name")); }
        let parent = self.parent_path();
        if !parent.is_absolute() || !parent.is_dir() {
            return Err(ProjectError::new("InvalidDestination", "choose an existing absolute parent folder"));
        }
        let invalid = || ProjectError::new("InvalidDestination", "enter a single, valid folder name");
        let folder = self.folder.trim();
        if folder.contains(['/', '\\']) { return Err(invalid()); }
        let target = parent.join(relative_path(Path::new(folder)).map_err(|_| invalid())?);
        match std::fs::symlink_metadata(&target) {
            Ok(_) => Err(ProjectError::at("DestinationExists", &target, "folder already exists")),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(target),
            Err(err) => Err(ProjectError::at("InvalidDestination", &target, err)),
        }
    }
}

impl State {
    pub fn new_project(&mut self) {
        if self.state_error.is_some() { return; }
        self.add_menu = false;
        self.row_menu = None;
        let mut draft = Draft { name: String::new(), parent: String::new(), picked_parent: None, folder: String::new(),
            manual_folder: false, template: ProjectTemplate::Canvas2D, starter_template: ProjectTemplate::Canvas2D,
            engine: self.snapshot.engines(Role::Cli).first().map(|install| install.root.clone()),
            engine_menu: false, engine_offset: 0, busy: false };
        if let Some(home) = std::env::home_dir() { draft.pick_parent(home); }
        self.modal = Some(Modal::New(draft));
        self.modal_error = None;
        self.set_focus("NewProjNameInput");
    }

    pub fn create(&mut self, open: bool) {
        let Some(Modal::New(draft)) = &mut self.modal else { return; };
        if draft.busy { return; }
        let Ok(target) = draft.target() else { return; };
        let Some(engine) = draft.engine.clone().filter(|root| self.snapshot.engines(Role::Cli).iter().any(|install| same_directory(root, &install.root))) else { return; };
        draft.busy = true;
        self.modal_error = None;
        let (name, template, store, tx) = (draft.name.clone(), draft.template, self.store.clone(), self.tx.clone());
        thread::spawn(move || { let _ = tx.send(Update::Created(scaffold(&store, &target, &name, template, &engine), open.then_some(engine))); });
    }
}
