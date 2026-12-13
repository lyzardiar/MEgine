use crate::{
    control_actions::inspect_asset,
    controls_ctx::region_at,
    state::{DiskAssetEntry, EditorState, FocusPanel, OpenMenu, audio},
};
use me_app::App;
use me_asset::SpriteKey;
use me_ui::UiTree;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Default)]
pub(crate) struct DisplayRevision(RefCell<Option<Display>>);

struct Display {
    generation: u64,
    index: u64,
    folder: PathBuf,
    results: Option<Weak<[usize]>>,
}

impl DisplayRevision {
    pub(super) fn generation(&self, state: &EditorState) -> u64 {
        let results = state.project_matches();
        let mut display = self.0.borrow_mut();
        if let Some(previous) = display.as_ref()
            && previous.index == state.asset_index_revision
            && previous.folder == state.current_dir
            && match (&previous.results, &results) {
                (Some(painted), Some(current)) => painted
                    .upgrade()
                    .is_some_and(|painted| Rc::ptr_eq(&painted, current)),
                (None, None) => true,
                _ => false,
            }
        {
            return previous.generation;
        }
        // The last painted tree may belong to a previous EditorState.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        *display = Some(Display {
            generation,
            index: state.asset_index_revision,
            folder: state.current_dir.clone(),
            results: results.as_ref().map(Rc::downgrade),
        });
        generation
    }
}

pub(crate) fn current(tree: &UiTree, [x, y]: [f32; 2], name: &str, state: &EditorState) -> bool {
    if ["ProjItem_", "ProjSlice_", "ProjSliceFold_"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
    {
        return region_at(tree, x, y, &[&super::project_grid_id(state)]).is_some();
    }
    if ["ProjDir_", "Crumb_", "AssetFold_", "ProjectPath"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
        && region_at(tree, x, y, &["ProjectBody"]).is_some()
    {
        let expected = super::project_grid_id(state);
        return tree.iter().any(|(_, node)| node.name == expected);
    }
    true
}

#[derive(Clone)]
pub(crate) struct Context {
    target: Target,
    position: [f32; 2],
    open_context: bool,
}

#[derive(Clone)]
enum Target {
    Scene(SceneLocation),
    Folder(super::pathnav::Request),
    Asset { path: PathBuf, navigate: bool },
    Slice { path: PathBuf, key: SpriteKey },
    Empty,
}

// A draft confirmation can outlive the originating Scene pane. Keep paths
// rather than indices, then recheck the live scene, folder and index on resume.
#[derive(Clone)]
struct SceneLocation {
    scene: PathBuf,
    folder: PathBuf,
    identity: me_project::DirectoryFileId,
    file: bool,
    require_active_scene: bool,
}

impl SceneLocation {
    fn available(&self, state: &EditorState) -> bool {
        (!self.require_active_scene || state.active_scene_path.as_deref().is_some_and(|p| state.absolute_scene_path(p) == self.scene))
            && (self.folder == state.assets_root || state.asset_children.contains_key(&self.folder))
            && super::pathnav::identity(state, &self.folder) == Some(self.identity)
            && (!self.file || state.asset_children.get(&self.folder).is_some_and(|children| {
                children.iter().any(|&index| state.asset_index.get(index)
                    .is_some_and(|entry| !entry.is_dir && entry.path == self.scene))
            }) && self.scene.symlink_metadata().is_ok_and(|meta| {
                meta.is_file() && !me_project::cache_paths::is_reparse_or_symlink(&meta)
            }))
    }

    fn enter(self, state: &mut EditorState, app: &mut App) {
        state.open_dock_panel("project", "Project", &["tile_palette", "console"]);
        state.open_folder(self.folder);
        state.project_search.clear();
        state.project_type_filter = crate::state::AssetTypeFilter::All;
        if self.file {
            audio::importer::inspect(state, app, &self.scene);
            state.insp_scroll = 0.0;
            inspect_asset(state, self.scene.clone());
            let cursor = super::rows::Cursor::Asset(self.scene);
            super::selection::single(state, cursor.clone());
            state.project_keyboard_cursor = Some(cursor);
            // A one-shot reveal follows the new item even if Project was hidden.
            // Keyboard movement and wheel scrolling consume its effective offset.
            state.script_ui.project_reveal.set(true);
        } else {
            audio::importer::invalidate_preview(state, app);
            state.audio.draft = None;
            state.selected_asset = None;
            state.project_sprite_slice = 0;
            state.project_keyboard_cursor = None;
        }
    }
}

pub(crate) fn locate_scene(state: &mut EditorState, app: &mut App, scene: PathBuf, target: &Path) {
    let file = target == scene.as_path();
    let Some(folder) = (if file { target.parent() } else { Some(target) }) else { return };
    let Some(identity) = super::pathnav::identity(state, folder) else {
        state.status_message = "Scene folder unavailable in Project".into();
        return;
    };
    if !scene.starts_with(folder) { return; }
    Context {
        target: Target::Scene(SceneLocation { scene, folder: folder.to_owned(), identity, file, require_active_scene: true }),
        position: [0.0; 2],
        open_context: false,
    }.open(state, app);
}

fn reference_target(state: &EditorState, path: &Path) -> Option<SceneLocation> {
    if !path.starts_with(&state.assets_root) { return None; }
    let file = !path.is_dir();
    let folder = if file { path.parent()? } else { path };
    let identity = super::pathnav::identity(state, folder)?;
    Some(SceneLocation { scene: path.to_owned(), folder: folder.to_owned(), identity, file, require_active_scene: false })
}

pub(crate) fn can_locate_reference(state: &EditorState, path: &Path) -> bool {
    reference_target(state, path).is_some_and(|location| location.available(state))
}

pub(crate) fn locate_reference(state: &mut EditorState, app: &mut App, path: PathBuf) {
    let Some(location) = reference_target(state, &path) else {
        state.status_message = "Asset unavailable. Refresh Project and retry.".into();
        return;
    };
    Context { target: Target::Scene(location), position: [0.0; 2], open_context: false }.open(state, app);
}

impl Context {
    pub(crate) fn asset(path: PathBuf, navigate: bool, position: [f32; 2]) -> Self {
        Self {
            target: Target::Asset { path, navigate },
            position,
            open_context: true,
        }
    }

    pub(crate) fn slice(path: PathBuf, key: SpriteKey, position: [f32; 2]) -> Self {
        Self {
            target: Target::Slice { path, key },
            position,
            open_context: true,
        }
    }

    pub(crate) fn empty(position: [f32; 2]) -> Self {
        Self {
            target: Target::Empty,
            position,
            open_context: true,
        }
    }

    pub(super) fn navigate(request: super::pathnav::Request) -> Self {
        Self { target: Target::Folder(request), position: [0.0; 2], open_context: false }
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        match &self.target {
            Target::Scene(location) => location.file.then_some(location.scene.as_path()),
            Target::Asset { path, .. } | Target::Slice { path, .. } => Some(path),
            Target::Empty | Target::Folder(_) => None,
        }
    }

    fn available(&self, state: &EditorState) -> bool {
        match &self.target {
            Target::Scene(location) => location.available(state),
            Target::Asset { path, .. } => path.exists(),
            Target::Slice { path, key } => state.project_slice_is_current(path, *key),
            Target::Folder(request) => request.available(state),
            Target::Empty => true,
        }
    }

    pub(crate) fn open(self, state: &mut EditorState, app: &mut App) {
        if !self.available(state) {
            if matches!(&self.target, Target::Scene(_)) {
                state.status_message = "Scene path unavailable or changed. Refresh Project and retry.".into();
            }
            return;
        }

        // A context click inside the set acts on that set. It must not replace
        // the Inspector asset (including a potentially unsaved import draft).
        if self.open_context && super::selection::is_multi(state) {
            let member = match &self.target {
                Target::Asset { path, .. } => super::selection::highlighted(state, &super::rows::Cursor::Asset(path.clone())),
                Target::Slice { path, key } => super::selection::highlighted(state, &super::rows::Cursor::Slice { path: path.clone(), key: *key }),
                Target::Empty | Target::Folder(_) | Target::Scene(_) => false,
            };
            if member {
                state.focus_panel = FocusPanel::Project;
                state.context_pos = self.position;
                state.open_menu = OpenMenu::ProjectContext;
                super::favorites::prepare_context(state);
                return;
            }
        }
        let row = !self.open_context && matches!(self.target, Target::Asset { .. } | Target::Slice { .. });
        if row && self.path() != state.selected_asset.as_deref()
            && state.render_texture.draft.as_ref().is_some_and(|d| d.candidate(state).0 != d.applied)
        {
            state.status_message = "Apply or revert the Render Texture before changing selection".into();
            super::selection::clear(state);
            state.project_keyboard_cursor = None;
            return;
        }
        if crate::sprite_draft_leave::guard_context(state, &self)
            || crate::font_importer::guard_project_context(state, &self)
            || crate::localization_table_ui::guard_project_context(state, &self)
            || self.path() != state.selected_asset.as_deref()
                && audio::importer::guard(
                    state,
                    audio::importer::Deferred::ProjectContext(self.clone()),
                )
        {
            // Stay keeps the prior inspection highlighted. A confirmed
            // deferred action will revalidate and select the requested row.
            if row {
                super::selection::clear(state);
                state.project_keyboard_cursor = None;
            }
            return;
        }

        super::selection::clear(state);
        if row { state.project_keyboard_cursor = None; }
        match self.target {
            Target::Scene(location) => location.enter(state, app),
            Target::Asset { path, navigate } => {
                audio::importer::inspect(state, app, &path);
                if navigate && path.is_dir() {
                    state.open_folder(path.clone());
                    state.selected_asset = None;
                    state.project_sprite_slice = 0;
                } else {
                    if row { state.project_keyboard_cursor = Some(super::rows::Cursor::Asset(path.clone())); }
                    inspect_asset(state, path);
                }
            }
            Target::Slice { path, key } => {
                if row { state.project_keyboard_cursor = Some(super::rows::Cursor::Slice { path: path.clone(), key }); }
                audio::importer::inspect(state, app, &path);
                inspect_asset(state, path);
                state.project_sprite_slice = key.slice_id;
            }
            Target::Folder(request) => {
                audio::importer::invalidate_preview(state, app);
                state.audio.draft = None;
                state.selected_asset = None;
                state.project_sprite_slice = 0;
                state.project_keyboard_cursor = None;
                request.enter(state);
            }
            Target::Empty => {
                audio::importer::invalidate_preview(state, app);
                state.audio.draft = None;
                state.selected_asset = None;
                state.project_sprite_slice = 0;
            }
        }
        state.focus_panel = FocusPanel::Project;
        if row && let Some(cursor) = state.project_keyboard_cursor.clone() {
            super::selection::single(state, cursor);
        }
        if self.open_context {
            state.project_keyboard_cursor = None;
            state.context_pos = self.position;
            state.open_menu = OpenMenu::ProjectContext;
            super::favorites::prepare_context(state);
        }
    }

    pub(crate) fn for_selection(mut self) -> Self {
        self.open_context = false;
        self
    }

    pub(crate) fn select(self, state: &mut EditorState, app: &mut App) {
        self.for_selection().open(state, app);
    }

    pub(super) fn select_cursor(state: &mut EditorState, app: &mut App, cursor: super::rows::Cursor, activate: bool) {
        let target = match cursor {
            super::rows::Cursor::Asset(path) => Target::Asset { navigate: activate && path.is_dir(), path },
            super::rows::Cursor::Slice { path, key } => Target::Slice { path, key },
        };
        Self { target, position: [0.0; 2], open_context: false }.select(state, app);
    }
}

#[derive(Clone)]
pub(crate) enum Deferred {
    Dynamic {
        name: String,
        double: bool,
        asset: Option<DiskAssetEntry>,
    },
    Context(Context),
}

impl Deferred {
    pub(crate) fn click(state: &EditorState, name: &str, double: bool) -> Self {
        Self::Dynamic {
            name: name.into(),
            double,
            asset: crate::canvas_ops::project_drag_asset(state, name),
        }
    }

    fn asset_row(state: &EditorState, name: &str, asset: &DiskAssetEntry) -> Option<String> {
        let (prefix, _) = name.rsplit_once('_')?;
        let same_asset = |entry: &DiskAssetEntry| entry.path == asset.path && entry.is_dir == asset.is_dir;
        let index = if prefix == "ProjItem" {
            let results = state.project_matches();
            state.project_view(results.as_deref()).iter().position(same_asset)
        } else {
            state.asset_index.iter().position(same_asset)
        }?;
        Some(format!("{prefix}_{index}"))
    }

    pub(crate) fn available(&self, state: &EditorState, app: &App) -> bool {
        match self {
            Self::Context(context) => context.available(state),
            Self::Dynamic { name, asset: Some(asset), .. } =>
                asset.path.metadata().is_ok_and(|meta| if asset.is_dir { meta.is_dir() } else { meta.is_file() })
                    && Self::asset_row(state, name, asset).is_some(),
            Self::Dynamic { name, .. } if name.starts_with("EntityRow_") =>
                name["EntityRow_".len()..].parse().ok().and_then(me_ecs::Entity::try_from_bits)
                    .is_some_and(|entity| app.world.get_entity(entity).is_ok()),
            Self::Dynamic { .. } => true,
        }
    }

    pub(crate) fn run(
        self,
        state: &mut EditorState,
        app: &mut App,
        renderer: Option<&mut me_render::SceneRenderer>,
    ) {
        match self {
            Self::Context(context) => context.open(state, app),
            Self::Dynamic {
                mut name,
                double,
                asset,
            } => {
                if let Some(asset) = asset {
                    let Some(row) = Self::asset_row(state, &name, &asset) else { return };
                    name = row;
                }
                crate::control_actions::route_dynamic_click(&name, double, state, app, renderer);
            }
        }
    }
}

#[cfg(test)]
mod tests;
