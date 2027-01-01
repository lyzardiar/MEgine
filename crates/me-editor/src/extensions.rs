//! User-installed editor commands. An open project owns its grants, never its installation.
mod package;
mod ui;
pub(crate) mod v2_host;
#[cfg(test)]
mod tests;

use crate::state::{ActiveModal, EditorState};
use me_app::App;
use package::{Package, Registry};
use std::{collections::HashSet, path::{Path, PathBuf}};
use winit::{keyboard::KeyCode, window::Window};
pub(crate) use ui::{build, height};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm { Enable, Remove, Rollback }

#[derive(Clone, Copy)]
enum Picker { Install, Upgrade }

pub(crate) struct Manager {
    pub(super) project: PathBuf,
    directory: Option<PathBuf>,
    registry: Option<Registry>,
    grants: HashSet<String>,
    pub(super) v2_cache: std::cell::RefCell<v2_host::V2Cache>,
    index: usize,
    confirm: Option<Confirm>,
    details: Option<ui::Details>,
    picker: Option<Picker>,
    message: String,
    error: bool,
}

fn user_directory() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().map(|dir| dir.join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::home_dir().map(|dir| dir.join(".local/share")));
    base.filter(|dir| dir.is_absolute()).map(|dir| dir.join("MEgine"))
}

impl Manager {
    fn load(project: &Path, directory: Option<PathBuf>) -> Self {
        let result = directory.as_deref().ok_or_else(|| "No absolute user data folder is available.".to_owned()).and_then(|dir| Registry::load(dir, project));
        let (registry, message) = match result { Ok(registry) => (Some(registry), String::new()), Err(error) => (None, diagnostic(error)) };
        Self { project: project.into(), directory, error: registry.is_none(), registry, grants: HashSet::new(), v2_cache: Default::default(), index: 0, confirm: None, details: None, picker: None, message }
    }

    fn ready(&self) -> bool { self.registry.is_some() }
    fn len(&self) -> usize { self.registry.as_ref().map_or(0, |r| r.items().len()) }
    fn current(&self) -> Option<&Package> { self.registry.as_ref()?.items().get(self.index) }
    fn previous(&self) -> Option<&Package> { self.registry.as_ref()?.previous(self.index) }
    fn enabled(&self) -> bool {
        self.current().is_some_and(|p| self.is_granted(&p.manifest.id))
    }
    fn is_granted(&self, id: &str) -> bool {
        self.grants.contains(id) && !self.v2_cache.borrow().is_failed(id)
    }
    fn package_by_id(&self, id: &str) -> Option<&Package> { self.registry.as_ref()?.items().iter().find(|p| p.manifest.id == id) }
    fn granted_packages(&self) -> impl Iterator<Item = &Package> {
        self.registry.as_ref().into_iter().flat_map(|r| r.items().iter())
            .filter(|p| self.grants.contains(&p.manifest.id) && !self.v2_cache.borrow().is_failed(&p.manifest.id))
    }
    fn v2_revision(&self) -> u64 {
        let reg_rev = self.registry.as_ref().map_or(0, Registry::revision);
        reg_rev.wrapping_shl(16) ^ self.v2_cache.borrow().action_revision
    }
    fn revoke_grant(&mut self, id: &str, err: String) {
        self.grants.remove(id);
        self.v2_cache.borrow_mut().record_failure(id, err);
    }

    fn report(&mut self, result: Result<String, String>) {
        self.error = result.is_err();
        self.message = result.unwrap_or_else(diagnostic);
    }

    fn check(&mut self) -> Result<(), String> {
        let Some(registry) = &self.registry else { return Err(self.message.clone()); };
        if let Err(error) = registry.check() {
            self.registry = None;
            self.grants.clear();
            self.confirm = None;
            self.picker = None;
            return Err(error);
        }
        Ok(())
    }

    fn install(&mut self, directory: Option<PathBuf>) -> Result<String, String> {
        let Some(path) = directory else { return Ok("Installation canceled.".into()); };
        self.check()?;
        self.index = self.registry.as_mut().unwrap().install(&path)?;
        Ok("Installed. Review permissions before enabling.".into())
    }

    fn upgrade(&mut self, directory: Option<PathBuf>) -> Result<String, String> {
        let Some(path) = directory else { return Ok("Upgrade canceled.".into()); };
        self.check()?;
        let id = self.current().ok_or("No extension selected.")?.manifest.id.clone();
        self.registry.as_mut().unwrap().upgrade(self.index, &path)?;
        self.grants.remove(&id);
        self.v2_cache.borrow_mut().clear_extension(&id);
        Ok("Upgraded. Review permissions before enabling.".into())
    }

    fn run(&mut self, state: &mut EditorState, app: &App) -> Result<String, String> {
        self.check()?;
        let package = self.current().ok_or("No extension selected.")?;
        let id = package.manifest.id.clone();
        if !self.is_granted(&id) { return Err("Enable this extension first.".into()); }
        let allows = |name| package.manifest.permissions.iter().any(|permission| permission == name);
        let result = if package.manifest.api >= 2 {
            let ctx = v2_host::v2_context(state, app, package, serde_json::json!({}));
            let mut host = v2_host::host_for(state, package);
            me_script::editor_extension::call_entry_with_host(
                &package.source,
                "run",
                &ctx,
                me_script::editor_extension::V2_RESULT_LIMIT,
                &mut host,
            )
        } else {
            let context = context(state, app, allows("selection.read"));
            me_script::editor_extension::run(&package.source, &context)
        };
        match result {
            Ok(output) => {
                let text = single_line(&output);
                if allows("console.write") { state.log("INFO", format!("[{id}] {text}")); }
                Ok(if text.trim().is_empty() { "Command finished.".into() } else { text })
            }
            Err(error) => {
                let msg = single_line(&error);
                self.revoke_grant(&id, msg.clone());
                Err(format!("Disabled after error. {msg}"))
            }
        }
    }

    fn confirm(&mut self, confirm: Confirm) -> Result<String, String> {
        self.confirm = None;
        self.check()?;
        let id = self.current().ok_or("No extension selected.")?.manifest.id.clone();
        if confirm == Confirm::Enable {
            self.v2_cache.borrow_mut().clear_extension(&id);
            self.grants.insert(id);
            return Ok("Enabled for this session. Run the command when ready.".into());
        }
        if confirm == Confirm::Rollback {
            self.registry.as_mut().unwrap().rollback(self.index)?;
            self.grants.remove(&id);
            self.v2_cache.borrow_mut().clear_extension(&id);
            return Ok("Restored the previous version. Review permissions before enabling.".into());
        }
        self.grants.remove(&id);
        self.v2_cache.borrow_mut().clear_extension(&id);
        self.registry.as_mut().unwrap().remove(self.index)?;
        self.index = self.index.min(self.len().saturating_sub(1));
        Ok(format!("Removed {id}. The original folder is unchanged."))
    }

    fn action(&mut self, action: &str, state: &mut EditorState, app: &App) {
        if let Some(confirm) = self.confirm {
            match action {
                "ExtensionCancel" => self.confirm = None,
                "ExtensionConfirm" => {
                    let result = self.confirm(confirm);
                    self.report(result);
                }
                _ => {}
            }
            return;
        }
        match action {
            "ExtensionPrev" if self.index > 0 => self.index -= 1,
            "ExtensionNext" if self.index + 1 < self.len() => self.index += 1,
            "ExtensionInstall" if self.ready() => self.picker = Some(Picker::Install),
            "ExtensionUpgrade" if self.current().is_some() => self.picker = Some(Picker::Upgrade),
            "ExtensionRollback" if self.previous().is_some() => self.confirm = Some(Confirm::Rollback),
            "ExtensionEnable" if self.current().is_some() && !self.enabled() => self.confirm = Some(Confirm::Enable),
            "ExtensionRemove" if self.current().is_some() => self.confirm = Some(Confirm::Remove),
            "ExtensionDisable" if self.enabled() => {
                let id = self.current().unwrap().manifest.id.clone();
                self.grants.remove(&id);
                self.v2_cache.borrow_mut().clear_extension(&id);
                return self.report(Ok("Disabled.".into()));
            }
            "ExtensionRun" if self.enabled() => {
                let result = self.run(state, app);
                return self.report(result);
            }
            _ => return,
        }
        self.message.clear();
        self.error = false;
    }
}

fn diagnostic(mut error: String) -> String {
    if error.len() > 4096 {
        error.truncate(error.floor_char_boundary(4093));
        error.push('…');
    }
    single_line(&error)
}

fn single_line(text: &str) -> String {
    text.chars().map(|ch| if ch.is_control() || matches!(ch, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}') { ' ' } else { ch }).collect()
}

fn context(state: &EditorState, app: &App, selection: bool) -> String {
    use serde_json::json;
    if !selection { return r#"{"api":1}"#.into(); }
    let selected = state.selected_entities();
    let objects: Vec<_> = selected.iter().take(32).filter_map(|&entity| {
        let name = app.world.get::<me_scene::SceneName>(entity)?;
        let transform = app.world.get::<me_ecs::LocalTransform>(entity).map(|t| json!({
            "position": t.translation, "rotation": t.rotation, "scale": t.scale
        }));
        Some(json!({ "name": name.0.chars().take(128).collect::<String>(), "local": transform }))
    }).collect();
    json!({ "api": 1, "selectionCount": selected.len(), "selection": objects }).to_string()
}

pub(crate) fn open(state: &mut EditorState, app: &mut App) {
    if state.active_modal != ActiveModal::None { return; }
    crate::scene_leave::finish_scene_text(state, app);
    crate::scene_leave::close_transient_menus(state);
    state.input_actions.suspend_capture();
    state.release_game_input();
    state.flush_game_pointer(app);
    state.ime_preedit.clear();
    if let Some(manager) = &mut state.tools.extensions && manager.project == state.project_root {
        manager.confirm = None;
        manager.details = None;
        manager.picker = None;
        if !manager.ready() { **manager = Manager::load(&state.project_root, manager.directory.take()); }
        else if let Err(error) = manager.check() { manager.report(Err(error)); }
    } else {
        state.tools.extensions = Some(Box::new(Manager::load(&state.project_root, user_directory())));
    }
    state.active_modal = ActiveModal::Extensions;
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &App) {
    if state.active_modal != ActiveModal::Extensions { return; }
    let Some(mut manager) = state.tools.extensions.take() else { return; };
    if manager.project != state.project_root {
        state.active_modal = ActiveModal::None;
        return;
    }
    if matches!(id, "CloseModalBtn" | "ExtensionClose" | "ModalBackdrop") {
        manager.confirm = None;
        manager.details = None;
        manager.picker = None;
        state.active_modal = ActiveModal::None;
    } else if let Some(details) = &mut manager.details {
        if id == "ExtensionBack" { manager.details = None; }
        else { details.navigate(id); }
    } else if id == "ExtensionDetails" && manager.confirm.is_none() && manager.picker.is_none() {
        manager.details = ui::Details::new(&manager);
    } else if id == "ExtensionReload" && !manager.ready() {
        *manager = Manager::load(&state.project_root, manager.directory.take());
    } else if id.starts_with("ExtOpenPanel::") {
        state.tools.extensions = Some(manager);
        if v2_host::handle_v2_command(id, state, app) {
            state.active_modal = ActiveModal::None;
        }
        return;
    } else if manager.picker.is_none() && manager.ready() && id.starts_with("Extension") {
        manager.action(id, state, app);
    }
    state.tools.extensions = Some(manager);
}

pub(crate) fn key(code: KeyCode, state: &mut EditorState, app: &App) {
    let id = match code {
        KeyCode::Escape if state.tools.extensions.as_ref().is_some_and(|m| m.details.is_some()) => "ExtensionBack",
        KeyCode::Escape if state.tools.extensions.as_ref().is_some_and(|m| m.confirm.is_some()) => "ExtensionCancel",
        KeyCode::Escape => "ExtensionClose",
        KeyCode::ArrowLeft | KeyCode::PageUp => "ExtensionPrev",
        KeyCode::ArrowRight | KeyCode::PageDown => "ExtensionNext",
        _ => return,
    };
    command(id, state, app);
}

pub(crate) fn poll(state: &mut EditorState, window: Option<&Window>) {
    poll_with_picker(state, || window.map_or(Ok(None), crate::external_project_ui::browse_directory));
}

#[cfg(test)]
pub(crate) fn use_directory(state: &mut EditorState, directory: PathBuf) {
    state.tools.extensions = Some(Box::new(Manager::load(&state.project_root, Some(directory))));
}

#[cfg(test)]
pub(crate) fn test_install_and_enable(state: &mut EditorState, dir: &Path) -> Result<(), String> {
    let manager = state.tools.extensions.as_deref_mut().ok_or("Extension manager not initialized")?;
    let idx = manager.registry.as_mut().ok_or("Registry unavailable")?.install(dir)?;
    manager.index = idx;
    let id = manager.registry.as_ref().unwrap().items()[idx].manifest.id.clone();
    manager.v2_cache.borrow_mut().clear_extension(&id);
    manager.grants.insert(id);
    Ok(())
}

pub(crate) fn poll_with_picker(state: &mut EditorState, picker: impl FnOnce() -> Result<Option<PathBuf>, String>) {
    let Some(manager) = &mut state.tools.extensions else { return; };
    let Some(action) = manager.picker.take() else { return; };
    if state.active_modal != ActiveModal::Extensions || manager.project != state.project_root { return; }
    let result = picker().and_then(|directory| match action {
        Picker::Install => manager.install(directory),
        Picker::Upgrade => manager.upgrade(directory),
    });
    manager.report(result);
}
