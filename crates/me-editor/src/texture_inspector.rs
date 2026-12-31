//! Import settings for ordinary texture assets.
use crate::inspector_panel::asset_lock;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::sprite_draft_feedback::FileStamp;
use crate::state::{EditorState, OpenMenu};
use me_app::App;
use me_asset::{AssetMeta, DesktopTextureFormat, ImporterKind, SpriteFilterMode, TextureImportSettings, meta::TextureWrapMode};
use me_ui::{UiNodeId, UiTree};
use std::{cell::RefCell, collections::BTreeMap, path::{Path, PathBuf}};

mod source;
mod view;
#[cfg(test)]
mod tests;

const PREFIX: &str = "TextureImport_";
const SIZES: [u32; 8] = [128, 256, 512, 1024, 2048, 4096, 8192, u32::MAX];
const DESKTOP_FORMATS: [(&str, DesktopTextureFormat); 2] = [("DesktopFormatAuto", DesktopTextureFormat::Auto), ("DesktopFormatRgba8", DesktopTextureFormat::Rgba8)];
const RAW_IMAGE_FILTERS: [(&str, &str, SpriteFilterMode); 2] = [
    ("RawImagePoint", "Point", SpriteFilterMode::Nearest),
    ("RawImageBilinear", "Bilinear", SpriteFilterMode::Linear),
];
const WRAP_MODES: [(&str, &str, TextureWrapMode); 3] = [
    ("Repeat", "Repeat", TextureWrapMode::Repeat),
    ("Clamp", "Clamp", TextureWrapMode::Clamp),
    ("Mirror", "Mirror", TextureWrapMode::Mirror),
];
const ANISOTROPY_LEVELS: [(&str, &str, u8); 6] = [
    ("Aniso0", "Auto", 0),
    ("Aniso1", "1x", 1),
    ("Aniso2", "2x", 2),
    ("Aniso4", "4x", 4),
    ("Aniso8", "8x", 8),
    ("Aniso16", "16x", 16),
];
const CONFLICT: &str = "Texture source or sidecar changed on disk. Revert to load the current files.";

fn wrap_command(name: &str, axis: &str) -> Option<TextureWrapMode> {
    let suffix = name.strip_prefix(axis)?;
    WRAP_MODES.iter().find(|(id, _, _)| *id == suffix).map(|(_, _, mode)| *mode)
}

#[derive(Default)]
pub(crate) struct State(RefCell<Session>);

#[derive(Default)]
struct Session {
    project: PathBuf,
    drafts: BTreeMap<PathBuf, Draft>,
    override_mode: Option<(PathBuf, Surface)>,
    active: Option<Active>,
    next_token: u64,
    visible: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface { Texture, Sprite }

struct Active { path: PathBuf, surface: Surface, token: u64 }

struct Draft {
    snapshot: Result<source::Snapshot, String>,
    stamps: [FileStamp; 2],
    settings: TextureImportSettings,
    needs_sidecar: bool,
    conflict: bool,
    error: Option<String>,
}

impl Draft {
    fn read(root: &Path, path: &Path, stamps: [FileStamp; 2]) -> Self {
        let snapshot = source::Snapshot::read(root, path);
        let settings = snapshot.as_ref().map_or(TextureImportSettings::default(), |snapshot| snapshot.meta.texture);
        let needs_sidecar = snapshot.as_ref().is_ok_and(|value| value.meta_bytes.as_deref().is_none_or(|bytes| AssetMeta::parse_bytes(bytes).is_err()));
        Self { snapshot, stamps, settings, needs_sidecar, conflict: false, error: None }
    }

    fn dirty(&self) -> bool {
        self.snapshot.as_ref().is_ok_and(|snapshot| snapshot.meta.texture.effective() != self.settings.effective())
    }

    fn ordinary(&self) -> bool {
        self.snapshot.as_ref().is_ok_and(|snapshot| matches!(snapshot.meta.importer, ImporterKind::TextureColor | ImporterKind::TextureNormal))
    }

    fn refresh(&mut self, root: &Path, path: &Path) {
        let current = source::stamps(path);
        if self.stamps == current { return; }
        if self.dirty() { self.conflict = true; }
        else { *self = Self::read(root, path, current); }
    }

    fn can_edit(&self) -> bool { self.ordinary() && !self.conflict }
    fn can_revert(&self) -> bool { self.dirty() || self.conflict || self.error.is_some() || self.snapshot.is_err() }

    fn diagnostic(&self) -> Option<&str> {
        self.conflict.then_some(CONFLICT).or(self.error.as_deref()).or_else(|| self.snapshot.as_ref().err().map(String::as_str))
    }
}

impl State {
    pub(crate) fn begin_layout(&self) {
        let mut session = self.0.borrow_mut();
        if !std::mem::take(&mut session.visible) { session.active = None; }
    }

    pub(crate) fn invalidate_changed_target(&self, state: &EditorState) {
        let mut session = self.0.borrow_mut();
        if session.active.as_ref().is_some_and(|active| target(state) != Some(active.path.as_path())) {
            session.active = None;
            session.visible = false;
        }
    }
}

impl Session {
    fn project(&mut self, root: &Path) {
        if self.project == root { return; }
        *self = Self { project: root.to_owned(), next_token: self.next_token, ..Self::default() };
    }

    fn draft(&mut self, path: &Path) -> &mut Draft {
        self.drafts.retain(|other, draft| other == path || draft.dirty());
        let draft = self.drafts.entry(path.to_owned()).or_insert_with(|| Draft::read(&self.project, path, source::stamps(path)));
        draft.refresh(&self.project, path);
        draft
    }

    fn show(&mut self, path: &Path, surface: Surface) -> u64 {
        self.visible = true;
        if let Some(active) = &self.active && active.path == path && active.surface == surface { return active.token; }
        self.next_token += 1;
        self.active = Some(Active { path: path.to_owned(), surface, token: self.next_token });
        self.next_token
    }

    fn mode(&self, path: &Path) -> Option<Surface> {
        self.override_mode.as_ref().filter(|(target, _)| target == path).map(|(_, mode)| *mode)
    }
}

fn action(token: u64, name: &str) -> String { format!("{PREFIX}{token}_{name}") }

fn preview(state: &EditorState) -> Option<&Path> {
    let path = asset_lock::selected_preview(state)?;
    (state.project_sprite_slice == 0 && path.starts_with(&state.assets_root) && crate::canvas_ops::image_asset(path)).then_some(path)
}

fn target(state: &EditorState) -> Option<&Path> {
    let path = preview(state)?;
    (!state.is_playing && !state.is_paused && state.pending_sprite_leave.is_none() && state.sprite_ui.leave.is_none()
        && !crate::project_panel::selection::has_foreign_target(state)
        && !state.sprite_import.as_ref().is_some_and(|draft| draft.path() == path && draft.dirty())).then_some(path)
}

pub(crate) fn build(tree: &mut UiTree, _app: &App, state: &EditorState, path: &Path, w: f32, h: f32) -> Option<UiNodeId> {
    if preview(state) != Some(path) || state.sprite_import.as_ref().is_some_and(|draft| draft.path() == path && draft.dirty()) { return None; }
    let mut session = state.texture_inspector.0.borrow_mut();
    session.project(&state.project_root);
    let mode = session.mode(path);
    let draft = session.draft(path);
    let missing = draft.snapshot.as_ref().is_ok_and(|snapshot| snapshot.meta_bytes.is_none());
    let show = if draft.conflict && draft.dirty() { true }
        else if draft.snapshot.is_err() { mode != Some(Surface::Sprite) }
        else { draft.ordinary() && mode != Some(Surface::Sprite) && (!missing || mode == Some(Surface::Texture) || draft.dirty()) };
    if !show { return None; }
    let fresh = target(state) == Some(path);
    let token = session.show(path, Surface::Texture);
    let draft = &session.drafts[path];
    Some(view::build(tree, state, path, w, h, token, draft, fresh))
}

pub(crate) fn switch_to_texture(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, path: &Path) {
    if preview(state) != Some(path) { return; }
    let mut session = state.texture_inspector.0.borrow_mut();
    session.project(&state.project_root);
    if !session.draft(path).ordinary() { return; }
    let token = session.show(path, Surface::Sprite);
    crate::sprite_authoring_ui::action_enabled(tree, state, parent, &action(token, "ShowTexture"), "Texture Import Settings…", target(state) == Some(path));
}

pub(crate) fn keep_picker(state: &EditorState, name: &str) -> bool {
    let Some(anchor) = state.canvas_picker.as_deref().filter(|anchor| anchor.starts_with(PREFIX)) else { return false };
    if state.open_menu != OpenMenu::CanvasPicker { return false; }
    anchor.strip_suffix("MaxSize").and_then(|prefix| name.strip_prefix(prefix)).is_some_and(|command| command.starts_with("Size"))
        || anchor.strip_suffix("DesktopFormat").and_then(|prefix| name.strip_prefix(prefix)).is_some_and(|command| DESKTOP_FORMATS.iter().any(|(id, _)| *id == command))
        || anchor.strip_suffix("RawImageFilter").and_then(|prefix| name.strip_prefix(prefix)).is_some_and(|command| RAW_IMAGE_FILTERS.iter().any(|(id, _, _)| *id == command))
        || ["WrapU", "WrapV"].into_iter().any(|axis| anchor.strip_suffix(axis).and_then(|prefix| name.strip_prefix(prefix)).and_then(|c| wrap_command(c, axis)).is_some())
        || anchor.strip_suffix("Anisotropy").and_then(|prefix| name.strip_prefix(prefix)).is_some_and(|command| ANISOTROPY_LEVELS.iter().any(|(id, _, _)| *id == command))
}

pub(crate) fn picker_entries(state: &EditorState, anchor: &str) -> Option<Vec<MenuEntry>> {
    if !anchor.starts_with(PREFIX) { return None; }
    let session = state.texture_inspector.0.borrow();
    let choices = || {
        let active = session.active.as_ref()?;
        if !session.visible || active.surface != Surface::Texture || target(state) != Some(active.path.as_path()) { return None; }
        let draft = session.drafts.get(&active.path)?;
        if !draft.can_edit() || source::sidecar_read_only(&active.path) { return None; }
        if anchor == action(active.token, "DesktopFormat") {
            return Some(DESKTOP_FORMATS.into_iter().map(|(id, format)| {
                item_ex(action(active.token, id), None, view::desktop_format_label(format, draft.settings), "", true, format == draft.settings.desktop_format)
            }).collect());
        }
        if anchor == action(active.token, "RawImageFilter") && !draft.settings.normal_map {
            return Some(RAW_IMAGE_FILTERS.into_iter().map(|(id, label, mode)| {
                item_ex(action(active.token, id), None, label, "", true, mode == draft.settings.raw_image_filter)
            }).collect());
        }
        if let Some((axis, current)) = [("WrapU", draft.settings.wrap_u), ("WrapV", draft.settings.wrap_v)]
            .into_iter().find(|(axis, _)| anchor == action(active.token, axis))
        {
            return Some(WRAP_MODES.into_iter().map(|(id, label, mode)| {
                item_ex(action(active.token, &format!("{axis}{id}")), None, label, "", true, mode == current)
            }).collect());
        }
        if anchor == action(active.token, "Anisotropy") {
            return Some(ANISOTROPY_LEVELS.into_iter().map(|(id, label, level)| {
                item_ex(action(active.token, id), None, label, "", true, level == draft.settings.anisotropy)
            }).collect());
        }
        if anchor != action(active.token, "MaxSize") { return None; }
        let max = draft.settings.max_size;
        let mut sizes = SIZES.to_vec();
        if !sizes.contains(&max) { sizes.push(max); sizes.sort_unstable(); }
        Some(sizes.into_iter().map(|size| {
            item_ex(action(active.token, &format!("Size{size}")), None, view::size_label(size), "", true, size == max)
        }).collect())
    };
    Some(choices().unwrap_or_default())
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(rest) = name.strip_prefix(PREFIX) else { return false };
    let Some((token, name)) = rest.split_once('_') else { return true };
    let Ok(token) = token.parse::<u64>() else { return true };
    let Some(path) = target(state).map(Path::to_owned) else { return true };
    let session = state.texture_inspector.0.get_mut();
    if session.project != state.project_root || !session.visible { return true; }
    let Some(active) = &session.active else { return true };
    if active.token != token || active.path != path { return true; }
    let surface = active.surface;
    let previous = session.drafts.get(&path).map(|draft| draft.stamps);
    let draft = session.draft(&path);
    if previous != Some(draft.stamps) && name != "Revert" {
        session.active = None;
        return true;
    }
    if surface == Surface::Sprite {
        if name == "ShowTexture" && draft.ordinary() {
            session.override_mode = Some((path, Surface::Texture));
            session.active = None;
            state.insp_scroll = 0.0;
            state.close_menus();
        }
        return true;
    }
    if name == "ShowSprite" && !draft.dirty() {
        session.override_mode = Some((path, Surface::Sprite));
        session.active = None;
        state.insp_scroll = 0.0;
        state.close_menus();
        return true;
    }
    if name == "Revert" && draft.can_revert() {
        *draft = Draft::read(&state.project_root, &path, source::stamps(&path));
        state.close_menus();
        return true;
    }
    if !draft.can_edit() || name != "Reimport" && source::sidecar_read_only(&path) { return true; }
    match name {
        "Srgb" if !draft.settings.normal_map => draft.settings.srgb = !draft.settings.srgb,
        "NormalMap" => draft.settings.normal_map = !draft.settings.normal_map,
        "GenerateMips" => draft.settings.generate_mips = !draft.settings.generate_mips,
        "MaxSize" | "DesktopFormat" | "RawImageFilter" | "WrapU" | "WrapV" | "Anisotropy" if name != "RawImageFilter" || !draft.settings.normal_map => {
            state.close_menus();
            state.canvas_picker = Some(action(token, name));
            state.canvas_picker_page = 0;
            state.open_menu = OpenMenu::CanvasPicker;
        }
        "DesktopFormatAuto" | "DesktopFormatRgba8" => {
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(action(token, "DesktopFormat").as_str()) {
                draft.settings.desktop_format = if name == "DesktopFormatAuto" { DesktopTextureFormat::Auto } else { DesktopTextureFormat::Rgba8 };
                state.close_menus();
            }
        }
        "RawImagePoint" | "RawImageBilinear" if !draft.settings.normal_map => {
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(action(token, "RawImageFilter").as_str()) {
                draft.settings.raw_image_filter = if name == "RawImagePoint" { SpriteFilterMode::Nearest } else { SpriteFilterMode::Linear };
                state.close_menus();
            }
        }
        _ if wrap_command(name, "WrapU").is_some() => {
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(action(token, "WrapU").as_str()) {
                draft.settings.wrap_u = wrap_command(name, "WrapU").unwrap();
                state.close_menus();
            }
        }
        _ if wrap_command(name, "WrapV").is_some() => {
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(action(token, "WrapV").as_str()) {
                draft.settings.wrap_v = wrap_command(name, "WrapV").unwrap();
                state.close_menus();
            }
        }
        _ if ANISOTROPY_LEVELS.iter().any(|(id, _, _)| *id == name) => {
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(action(token, "Anisotropy").as_str()) {
                draft.settings.anisotropy = ANISOTROPY_LEVELS.iter().find(|(id, _, _)| *id == name).unwrap().2;
                state.close_menus();
            }
        }
        "Apply" | "Reimport" => {
            let write = name == "Apply";
            if write && !draft.dirty() && !draft.needs_sidecar { return true; }
            let snapshot = draft.snapshot.as_ref().unwrap();
            let settings = if write { draft.settings } else { snapshot.meta.texture };
            if let Err(error) = snapshot.import(&state.project_root, &path, settings, write) {
                draft.error = Some(error);
                return true;
            }
            if write {
                *draft = Draft::read(&state.project_root, &path, source::stamps(&path));
                session.override_mode = None;
            } else { draft.error = None; }
            state.close_menus();
            state.native_sprite_preview.invalidate();
            if state.sprite_import.as_ref().is_some_and(|draft| draft.path() == path && !draft.dirty()) { state.sprite_import = None; }
            state.cancel_asset_refresh();
            state.request_asset_refresh(app);
        }
        _ => {
            let Some(size) = name.strip_prefix("Size").and_then(|value| value.parse::<u32>().ok()) else { return true };
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(action(token, "MaxSize").as_str())
                && (SIZES.contains(&size) || size == draft.settings.max_size) {
                draft.settings.max_size = size;
                state.close_menus();
            }
        }
    }
    true
}
