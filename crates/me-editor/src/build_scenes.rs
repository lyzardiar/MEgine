use crate::{kit, state::{ActiveModal, EditorState, SettingsCategory}, theme_ext::pk};
use me_app::App;
use me_project::{Project, ProjectSceneEntry as Entry, scene_short_name};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{fs, path::Path};
use winit::keyboard::KeyCode;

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
    picker: Option<usize>,
    notice: String,
}

impl Draft {
    fn load(root: &Path) -> Result<Self, String> {
        let source = fs::read(root.join("meproject.ron")).map_err(|e| e.to_string())?;
        let project = Project::open(root).map_err(|e| e.to_string())?;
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
                else if row.path.ends_with(".mscene.ron") && me_scene::load_scene_ron(&path).is_err() { "SceneCorruptOrUnsupported" }
                else { continue };
            draft.issues.push((row.path.clone(), issue));
        }
        Ok(draft)
    }

    pub(crate) fn first(&self) -> Option<&Entry> { self.rows.iter().find(|r| r.enabled) }
    pub(crate) fn saved_build_inputs(&self) -> (Vec<u8>, Vec<Entry>) {
        (self.source.clone(), self.rows.iter().filter(|row| row.enabled).cloned().collect())
    }

    fn valid(&self) -> bool { self.first().is_some() && self.rows.iter().all(|r| !r.enabled || self.issue(r).is_none()) }
    fn issue(&self, row: &Entry) -> Option<&'static str> { self.issues.iter().find(|(path, _)| path == &row.path).map(|(_, code)| *code) }

    fn save(&mut self, root: &Path) -> Result<(), String> {
        let file = root.join("meproject.ron");
        if self.source.is_empty() || fs::read(&file).map_err(|e| e.to_string())? != self.source { return Err("Manifest changed on disk. Reopen settings before saving.".into()); }
        let mut project = Project::open(root).map_err(|e| e.to_string())?;
        project.manifest.scenes = Some(self.rows.clone());
        project.manifest.sync_scene_startup();
        project.scene_list().map_err(|e| e.to_string())?;
        let text = ron::ser::to_string_pretty(&project.manifest, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())?;
        me_project::ProjectManifest::from_ron_bytes(text.as_bytes()).map_err(|e| e.to_string())?;
        // Keep the original RON including comments and extension fields absent from the typed manifest.
        let backup = root.join("tmp/docs-artifacts/builds/meproject.ron.bak");
        fs::create_dir_all(backup.parent().unwrap()).map_err(|e| e.to_string())?;
        crate::scene_document::atomic_write(&backup, &self.source).map_err(|e| e.to_string())?;
        crate::scene_document::atomic_write(&file, text.as_bytes()).map_err(|e| e.to_string())?;
        self.source = text.into_bytes();
        self.original.clone_from(&self.rows);
        self.legacy = false;
        self.relocated.clear();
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
}

pub(crate) fn open(state: &mut EditorState, modal: ActiveModal) {
    state.active_modal = modal;
    if state.build_scenes.rows == state.build_scenes.original {
        state.build_scenes = Draft::load(&state.project_root).unwrap_or_else(|notice| Draft { notice, ..Default::default() });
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

fn current(state: &EditorState) -> Option<&Entry> {
    let path = state.active_scene_path.as_ref()?.strip_prefix(&state.project_root).ok()?;
    state.build_scenes.choices.iter().find(|e| Path::new(&e.path) == path)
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
        "Btn_BuildSaveManifest" if state.player_build.running() => d.notice = "Wait for the current build before saving the scene list.".into(),
        "Btn_BuildSaveManifest" => d.notice = d.save(&state.project_root).err().unwrap_or_default(),
        "Btn_BuildEnableFirst" if !d.rows.is_empty() => d.edit(|rows| rows[0].enabled = true),
        "Btn_BuildAddOpenScene" => if let Some(row) = current(state).cloned() && !state.build_scenes.rows.iter().any(|e| e.guid == row.guid) {
            state.build_scenes.edit(|rows| rows.push(row));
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
                if let Some(index) = d.picker && let Some(row) = d.choices.get(i).cloned() && !d.rows.iter().any(|e| e.guid == row.guid) {
                    d.edit(|rows| { let enabled = rows[index].enabled; rows[index] = Entry { enabled, ..row }; });
                }
                return true;
            }
            if i >= d.rows.len() { return false; }
            match prefix {
                "BuildSceneRow" | "PreflightItem" => { d.selected = i; d.focused = true; }
                "Chk_BuildScene" => d.edit(|rows| rows[i].enabled ^= true),
                "Btn_BuildRemove" => d.edit(|rows| { rows.remove(i); }),
                "Btn_BuildRelink" => d.picker = (d.picker != Some(i)).then_some(i),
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

pub(crate) fn play_startup(state: &mut EditorState, app: &mut App, path: &Path) {
    match state.open_scene_document(path, app) {
        Ok(()) => { state.active_modal = ActiveModal::None; state.enter_play_mode(app); }
        Err(error) => state.build_scenes.notice = error,
    }
}

pub(crate) fn ready(state: &EditorState) -> bool {
    let d = &state.build_scenes;
    d.valid() && d.original == d.rows
}

pub(crate) fn draw(tree: &mut UiTree, pane: UiNodeId, state: &EditorState) {
    let d = &state.build_scenes;
    let startup = d.first().map_or("NoEnabledStartupScene", |s| scene_short_name(&s.path));
    let kind = if d.legacy { "Legacy Implicit List" } else if d.rows != d.original { "Startup *" } else { "Startup" };
    let title = format!("{kind}: {startup}    {}", d.notice);
    let banner = kit::text(tree, "StartupBanner", &title, 12.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(pane, banner);
    let list = tree.spawn("BuildScenesScroll", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, height: Some(90.0), gap: 3.0, clip_children: true, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(pane, list);
    let start = d.selected.saturating_sub(2);
    for (i, row) in d.rows.iter().enumerate().skip(start).take(3) {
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
        button(tree, line, &format!("Btn_BuildRelink_{i}"), "Relink", Some(58.0), d.picker == Some(i));
        button(tree, line, &format!("Btn_BuildRemove_{i}"), "Remove", Some(66.0), false);
    }
    let tools = kit::row(tree, "BuildSceneTools", 26.0, 4.0, [0.0, 0.0]);
    tree.add_child(pane, tools);
    let listed = current(state).is_some_and(|s| d.rows.iter().any(|r| r.guid == s.guid));
    button(tree, tools, "Btn_BuildAddOpenScene", if listed { "In List" } else { "Add Open Scene" }, None, false);
    button(tree, tools, "Btn_BuildSaveManifest", "Save List", Some(80.0), false);
    if d.first().is_none() { button(tree, tools, "Btn_BuildEnableFirst", "Enable First", Some(92.0), false); }
    if ready(state) { button(tree, tools, "Btn_PlayFromStartup", "Play Startup", Some(100.0), false); }
    else {
        let label = kit::text(tree, "Btn_PlayFromStartup", "Play Startup", 11.5, pk::MUTED, FontKind::Sans, Some(100.0));
        if let Some(node) = tree.get_mut(label) { node.style.hit_test_transparent = true; }
        tree.add_child(tools, label);
    }
    if d.picker.is_some() {
        let picks = kit::row(tree, "RelinkChoices", 26.0, 4.0, [0.0, 0.0]);
        tree.add_child(pane, picks);
        for (i, row) in d.choices.iter().enumerate().filter(|(_, s)| !d.rows.iter().any(|r| r.guid == s.guid)) {
            button(tree, picks, &format!("SceneChoice_{i}"), row.path.rsplit('/').next().unwrap_or(&row.path), None, false);
        }
    } else if let Some((i, code)) = d.rows.iter().enumerate().find_map(|(i, r)| d.issue(r).map(|code| (i, code))) {
        button(tree, pane, &format!("PreflightItem_{i}"), &format!("{code}  {}", d.rows[i].path), None, false);
    } else {
        let hint = kit::text(tree, "SceneKeys", "Arrows: select    Alt + arrows: move    Space: enable    Ctrl + S: save", 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(pane, hint);
    }
}
