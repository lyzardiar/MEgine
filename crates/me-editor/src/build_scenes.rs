use crate::{kit, state::{ActiveModal, EditorState, SettingsCategory}, theme_ext::pk};
use me_app::App;
use me_project::{Project, ProjectSceneEntry as Entry, scene_short_name};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;
use winit::keyboard::KeyCode;

mod availability;

const PAGE_ROWS: usize = 3;

#[derive(Default)]
pub(crate) struct Draft {
    source: Vec<u8>,
    rows: Vec<Entry>,
    original: Vec<Entry>,
    choices: Vec<Entry>,
    issues: Vec<(String, &'static str)>,
    relocated: Vec<String>,
    undo: Vec<Vec<Entry>>,
    redo: Vec<Vec<Entry>>,
    selected: usize,
    focused: bool,
    legacy: bool,
    web_startup_issue: Option<String>,
    picker: Option<usize>,
    scene_probe: std::cell::RefCell<Option<availability::SceneProbe>>,
    notice: String,
}

impl Draft {
    fn load(root: &Path) -> Result<Self, String> {
        let (project, source) = Project::open_with_manifest_source(root).map_err(|e| e.to_string())?;
        let list = project.scene_list().map_err(|e| e.to_string())?;
        let mut draft = Self { source, legacy: project.manifest.scenes.is_none(), ..Self::default() };
        draft.rows = project.manifest.scenes.clone().unwrap_or_else(|| list.catalog.enabled().iter().map(|s| Entry { path: s.path.clone(), guid: s.guid, enabled: true }).collect());
        draft.original = draft.rows.clone();
        draft.choices = project.scene_choices().map_err(|e| e.to_string())?;
        for row in &mut draft.rows {
            if let Some(found) = draft.choices.iter().find(|s| s.guid == row.guid) && !root.join(&row.path).is_file() {
                row.path.clone_from(&found.path);
                draft.relocated.push(row.path.clone());
            }
            let path = root.join(&row.path);
            let issue = if !path.is_file() { "SceneFileMissing" }
                else if crate::scene_document::is_scene_document(&path) && !availability::readable(&path) { "SceneCorruptOrUnsupported" }
                else { continue };
            draft.issues.push((row.path.clone(), issue));
        }
        draft.refresh_web_startup_issue(root);
        Ok(draft)
    }

    pub(crate) fn first(&self) -> Option<&Entry> { self.rows.iter().find(|r| r.enabled) }
    pub(crate) fn saved_build_inputs(&self) -> (Vec<u8>, Vec<Entry>) {
        (self.source.clone(), self.rows.iter().filter(|row| row.enabled).cloned().collect())
    }

    pub(crate) fn web_startup_issue(&self) -> Option<&str> { self.web_startup_issue.as_deref() }

    fn refresh_web_startup_issue(&mut self, root: &Path) {
        self.web_startup_issue = self.first()
            .filter(|row| row.path.ends_with(".mscene"))
            .and_then(|row| availability::validate_web_startup(root, row).err());
    }

    fn valid(&self) -> bool { self.first().is_some() && self.rows.iter().all(|r| !r.enabled || self.issue(r).is_none()) }
    fn issue(&self, row: &Entry) -> Option<&'static str> { self.issues.iter().find(|(path, _)| path == &row.path).map(|(_, code)| *code) }

    fn save(&mut self, root: &Path) -> Result<(), String> {
        self.source = Project::save_build_scene_list(root, &self.source, &self.rows).map_err(|e| e.to_string())?;
        self.original.clone_from(&self.rows);
        self.legacy = false;
        self.relocated.clear();
        self.refresh_web_startup_issue(root);
        Ok(())
    }

    fn edit(&mut self, change: impl FnOnce(&mut Vec<Entry>)) {
        let before = self.rows.clone();
        change(&mut self.rows);
        if self.rows != before {
            self.undo.push(before);
            self.redo.clear();
            self.notice.clear();
        }
        self.normalize();
    }

    fn normalize(&mut self) {
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.picker = None;
    }

    fn page(&mut self, forward: bool) {
        let start = self.selected / PAGE_ROWS * PAGE_ROWS;
        self.selected = if forward { start.saturating_add(PAGE_ROWS) } else { start.saturating_sub(PAGE_ROWS) };
        self.focused = true;
        self.normalize();
    }

    pub(crate) fn blocked(&self) -> Option<&str> {
        if self.source.is_empty() { return Some("Open a valid MEngine project to enable building."); }
        if self.rows.is_empty() { return Some("Save a scene and add it to the build list."); }
        if self.first().is_none() { return Some("Enable at least one startup scene."); }
        if let Some(issue) = self.rows.iter().filter(|s| s.enabled).find_map(|s| self.issue(s)) {
            return Some(if issue == "SceneFileMissing" { "Relink or disable the missing scene." }
                else { "Repair or disable the unreadable scene." });
        }
        (self.rows != self.original).then_some("Save the modified scene list before building.")
    }
}

pub(crate) fn open(state: &mut EditorState, modal: ActiveModal) {
    state.active_modal = modal;
    if state.build_scenes.rows == state.build_scenes.original {
        state.build_scenes = match Draft::load(&state.project_root) {
            Ok(draft) => draft,
            Err(error) => {
                let missing = !state.project_root.join(me_project::PROJECT_FILE).is_file();
                let notice = if missing { "This folder has no meproject.ron. Open a project to choose its scenes." }
                    else { "Could not read the project scene list. Check meproject.ron and the Console." };
                state.log("WARN", format!("{notice} {error}"));
                Draft { notice: notice.into(), ..Default::default() }
            }
        };
    }
}

fn active(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::BuildSettings || state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Scenes
}

pub(crate) fn key(state: &mut EditorState, code: KeyCode, ctrl: bool, alt: bool, shift: bool) -> bool {
    if !active(state) { return false; }
    let d = &mut state.build_scenes;
    let i = d.selected;
    match code {
        KeyCode::KeyS if ctrl && d.source.is_empty() => {}
        KeyCode::PageDown | KeyCode::PageUp if !d.rows.is_empty() => d.page(code == KeyCode::PageDown),
        KeyCode::KeyS if ctrl && state.player_build.running() => d.notice = "Wait for the current build before saving the scene list.".into(),
        KeyCode::KeyS if ctrl => d.notice = d.save(&state.project_root).err().unwrap_or_default(),
        KeyCode::KeyZ if ctrl => if let Some(old) = d.undo.pop() { d.redo.push(std::mem::replace(&mut d.rows, old)); d.normalize(); },
        KeyCode::KeyY if ctrl => if let Some(next) = d.redo.pop() { d.undo.push(std::mem::replace(&mut d.rows, next)); d.normalize(); },
        KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp if !d.rows.is_empty() => {
            let next = if code == KeyCode::Tab && !d.focused { i }
                else if code == KeyCode::ArrowUp || code == KeyCode::Tab && shift { i.saturating_sub(1) }
                else { (i + 1).min(d.rows.len() - 1) };
            if alt && code != KeyCode::Tab { d.edit(|rows| rows.swap(i, next)); }
            d.selected = next;
            d.focused = true;
        }
        KeyCode::Space if i < d.rows.len() => d.edit(|rows| rows[i].enabled ^= true),
        KeyCode::Delete if i < d.rows.len() => d.edit(|rows| { rows.remove(i); }),
        _ => return false,
    }
    true
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    if id == "SettingsCat_Scenes" {
        state.settings_category = SettingsCategory::Scenes;
        open(state, ActiveModal::ProjectSettings);
        return true;
    }
    if !active(state) { return false; }
    let d = &mut state.build_scenes;
    match id {
        "Btn_BuildOpenProject" if d.source.is_empty() && !state.player_build.running() => {
            state.active_modal = ActiveModal::None;
            crate::external_project_ui::command(crate::external_project_ui::OPEN_NATIVE, state, app);
        }
        "Btn_BuildRetry" if d.source.is_empty() => {
            let modal = state.active_modal;
            open(state, modal);
        }
        "Btn_BuildPrevPage" | "Btn_BuildNextPage" if !d.rows.is_empty() => d.page(id == "Btn_BuildNextPage"),
        "Btn_BuildSaveManifest" if state.player_build.running() => d.notice = "Wait for the current build before saving the scene list.".into(),
        "Btn_BuildSaveManifest" => d.notice = d.save(&state.project_root).err().unwrap_or_default(),
        "Btn_BuildEnableFirst" if !d.rows.is_empty() => d.edit(|rows| rows[0].enabled = true),
        "Btn_BuildAddOpenScene" => match availability::current(state, true).cloned() {
            Ok(row) => {
                state.build_scenes.edit(|rows| rows.push(row));
                state.build_scenes.selected = state.build_scenes.rows.len() - 1;
                state.build_scenes.focused = true;
            }
            Err(reason) => state.build_scenes.notice = reason.into(),
        },
        "Btn_PlayFromStartup" => {
            if state.is_playing { d.notice = "Stop Play first".into(); }
            else if d.valid() && d.original == d.rows && let Some(row) = d.first() {
                let path = state.project_root.join(&row.path);
                crate::scene_leave::request(crate::scene_leave::Action::Startup(path), state, app, None);
            }
        }
        _ => {
            let Some((prefix, n)) = id.rsplit_once('_') else { return false; };
            let Ok(i) = n.parse::<usize>() else { return false; };
            if prefix == "SceneChoice" {
                if let Some(index) = d.picker.filter(|&index| index < d.rows.len())
                    && let Some(row) = d.choices.get(i).filter(|row| availability::Relink::new(d).allows(&d.rows[index], row)).cloned()
                {
                    if let Err(reason) = availability::validate(&state.project_root, &row) { d.notice = reason.into(); }
                    else { d.edit(|rows| { let enabled = rows[index].enabled; rows[index] = Entry { enabled, ..row }; }); }
                }
                return true;
            }
            if i >= d.rows.len() { return false; }
            match prefix {
                "BuildSceneRow" | "PreflightItem" => { d.selected = i; d.focused = true; }
                "Chk_BuildScene" => d.edit(|rows| rows[i].enabled ^= true),
                "Btn_BuildRemove" => d.edit(|rows| { rows.remove(i); }),
                "Btn_BuildRelink" => {
                    let relink = availability::Relink::new(d);
                    if d.choices.iter().any(|row| relink.allows(&d.rows[i], row)) {
                        d.picker = (d.picker != Some(i)).then_some(i);
                    } else {
                        d.picker = None;
                        d.notice = "No other scene is available to relink.".into();
                    }
                }
                _ => return false,
            }
        }
    }
    true
}

fn button(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: Option<f32>, focus: bool) {
    let node = tree.spawn(id, WidgetKind::Button { label: text.into(), hovered: false, pressed: false }, UiStyle {
        width, flex_grow: if width.is_none() { 1.0 } else { 0.0 }, height: Some(25.0), font_size: 11.5,
        border_width: if focus { 1.5 } else { 1.0 }, border_color: if focus { pk::PINK } else { pk::LINE },
        fill_color: if focus { pk::SEL } else { pk::INPUT }, text_color: pk::HI, corner_radius: 4.0, clip_children: true, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(crate) fn play_startup(state: &mut EditorState, app: &mut App, path: &Path, renderer: Option<&mut me_render::SceneRenderer>) {
    match state.open_scene_document(path, app) {
        Ok(()) => {
            let abs_scene = state.active_scene_path.clone().unwrap_or_else(|| path.to_path_buf());
            state.apply_project_environment_for_scene(&abs_scene, renderer);
            state.active_modal = ActiveModal::None;
            state.enter_play_mode(app);
        }
        Err(error) => state.build_scenes.notice = error,
    }
}

pub(crate) fn ready(state: &EditorState) -> bool {
    let d = &state.build_scenes;
    d.valid() && d.original == d.rows
}

pub(crate) fn draw(tree: &mut UiTree, pane: UiNodeId, state: &EditorState) {
    let d = &state.build_scenes;
    if d.source.is_empty() {
        let banner = kit::text(tree, "StartupBanner", &d.notice, 12.0, pk::WARN, FontKind::Sans, None);
        tree.add_child(pane, banner);
        let buttons = kit::row(tree, "BuildProjectTools", 26.0, 6.0, [0.0, 0.0]);
        tree.add_child(pane, buttons);
        availability::action(tree, buttons, "Btn_BuildOpenProject", "Open Project", Some(120.0),
            state.player_build.running().then_some("Build running"));
        button(tree, buttons, "Btn_BuildRetry", "Retry", Some(72.0), false);
        return;
    }
    let startup = d.first().map_or("NoEnabledStartupScene", |s| scene_short_name(&s.path));
    let kind = if d.legacy { "Legacy Implicit List" } else if d.rows != d.original { "Startup *" } else { "Startup" };
    let title = format!("{kind}: {startup}    {}", d.notice);
    let heading = kit::row(tree, "BuildSceneHeading", 26.0, 4.0, [0.0, 0.0]);
    tree.add_child(pane, heading);
    let banner = kit::text_grow(tree, "StartupBanner", &title, 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(heading, banner);
    let start = d.selected / PAGE_ROWS * PAGE_ROWS;
    if d.rows.len() > PAGE_ROWS {
        if start > 0 { button(tree, heading, "Btn_BuildPrevPage", "Prev", Some(50.0), false); }
        let range = format!("{}–{} / {}", start + 1, (start + PAGE_ROWS).min(d.rows.len()), d.rows.len());
        let status = kit::text(tree, "BuildSceneRange", &range, 11.0, pk::MUTED, FontKind::Mono, None);
        tree.add_child(heading, status);
        if start + PAGE_ROWS < d.rows.len() { button(tree, heading, "Btn_BuildNextPage", "Next", Some(50.0), false); }
    }
    let list = tree.spawn("BuildScenesScroll", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, height: Some(90.0), gap: 3.0, clip_children: true, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(pane, list);
    let relink = availability::Relink::new(d);
    for (i, row) in d.rows.iter().enumerate().skip(start).take(PAGE_ROWS) {
        let line = kit::row(tree, format!("SceneLine_{i}"), 26.0, 4.0, [0.0, 0.0]);
        tree.add_child(list, line);
        let code = match d.issue(row) {
            Some("SceneFileMissing") => "Missing",
            Some(_) => "Corrupt",
            None if d.relocated.contains(&row.path) => "Relocated",
            _ => "",
        };
        let number = if row.enabled { d.rows[..i].iter().filter(|r| r.enabled).count().to_string() } else { "Excluded".into() };
        button(tree, line, &format!("Chk_BuildScene_{i}"), if row.enabled { "On" } else { "Off" }, Some(38.0), false);
        button(tree, line, &format!("BuildSceneRow_{i}"), &format!("{number}   {}   {code}", scene_short_name(&row.path)), None, d.focused && i == d.selected);
        let id = format!("Btn_BuildRelink_{i}");
        if d.choices.iter().any(|candidate| relink.allows(row, candidate)) { button(tree, line, &id, "Relink", Some(58.0), d.picker == Some(i)); }
        else { availability::disabled(tree, line, &id, "Relink", Some(58.0)); }
        button(tree, line, &format!("Btn_BuildRemove_{i}"), "Remove", Some(66.0), false);
    }
    let tools = kit::row(tree, "BuildSceneTools", 26.0, 4.0, [0.0, 0.0]);
    tree.add_child(pane, tools);
    availability::action(tree, tools, "Btn_BuildAddOpenScene", "Add Open Scene", None, availability::current(state, false).err());
    availability::action(tree, tools, "Btn_BuildSaveManifest", "Save List", Some(80.0),
        state.player_build.running().then_some("Building"));
    if d.first().is_none() && !d.rows.is_empty() { button(tree, tools, "Btn_BuildEnableFirst", "Enable First", Some(92.0), false); }
    let blocked = if state.is_playing { Some("Stop Play first") } else { (!ready(state)).then_some("Play Startup") };
    availability::action(tree, tools, "Btn_PlayFromStartup", "Play Startup", Some(100.0), blocked);
    if let Some(target) = d.picker.and_then(|index| d.rows.get(index)) {
        let picks = kit::row(tree, "RelinkChoices", 26.0, 4.0, [0.0, 0.0]);
        tree.add_child(pane, picks);
        for (i, row) in d.choices.iter().enumerate().filter(|(_, s)| relink.allows(target, s)) {
            button(tree, picks, &format!("SceneChoice_{i}"), row.path.rsplit('/').next().unwrap_or(&row.path), None, false);
        }
    } else if let Some((i, code)) = d.rows.iter().enumerate().find_map(|(i, r)| d.issue(r).map(|code| (i, code))) {
        button(tree, pane, &format!("PreflightItem_{i}"), &format!("{code}  {}", d.rows[i].path), None, false);
    } else {
        let hint = kit::text(tree, "SceneKeys", "Arrows: select    Alt + arrows: move    Space: enable    Ctrl + S: save", 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(pane, hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_pages_reach_last_scene_and_keep_errors_distinct() {
        let mut d = Draft::default();
        assert!(d.blocked().unwrap().contains("project"));
        d.source.push(1);
        assert!(d.blocked().unwrap().contains("add it"));
        for i in 0..8 {
            let path = format!("assets/scenes/Level{i}.mscene.ron");
            d.rows.push(Entry { guid: me_base::AssetGuid::from_hash(path.as_bytes()), path, enabled: false });
        }
        d.page(true);
        assert_eq!(d.selected, 3);
        d.page(true);
        assert_eq!(d.selected, 6);
        d.page(false);
        assert_eq!(d.selected, 3);
        assert!(d.blocked().unwrap().contains("Enable"));
        d.rows[6].enabled = true;
        assert!(d.blocked().unwrap().contains("Save"));
        d.original.clone_from(&d.rows);
        assert_eq!(d.blocked(), None);
        d.issues.push((d.rows[6].path.clone(), "SceneFileMissing"));
        assert!(d.blocked().unwrap().contains("Relink"));
        d.issues[0].1 = "SceneCorruptOrUnsupported";
        assert!(d.blocked().unwrap().contains("Repair"));
    }
}
