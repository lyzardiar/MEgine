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
};

#[derive(Default)]
pub(crate) struct DisplayRevision(RefCell<Option<Display>>);

struct Display {
    generation: u64,
    index: u64,
    folder: PathBuf,
    results: Option<Weak<[DiskAssetEntry]>>,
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
        let generation = display
            .as_ref()
            .map_or(0, |old| old.generation.wrapping_add(1));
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
    Folder(super::pathnav::Request),
    Asset { path: PathBuf, navigate: bool },
    Slice { path: PathBuf, key: SpriteKey },
    Empty,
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
            Target::Asset { path, .. } | Target::Slice { path, .. } => Some(path),
            Target::Empty | Target::Folder(_) => None,
        }
    }

    pub(crate) fn open(self, state: &mut EditorState, app: &mut App) {
        if match &self.target {
            Target::Asset { path, .. } => !path.exists(),
            Target::Slice { path, key } => !state.project_slice_is_current(path, *key),
            Target::Folder(request) => !request.available(state),
            Target::Empty => false,
        } {
            return;
        }

        // A context click inside the set acts on that set. It must not replace
        // the Inspector asset (including a potentially unsaved import draft).
        if self.open_context && super::selection::is_multi(state) {
            let member = match &self.target {
                Target::Asset { path, .. } => super::selection::highlighted(state, &super::rows::Cursor::Asset(path.clone())),
                Target::Slice { path, key } => super::selection::highlighted(state, &super::rows::Cursor::Slice { path: path.clone(), key: *key }),
                Target::Empty | Target::Folder(_) => false,
            };
            if member {
                state.focus_panel = FocusPanel::Project;
                state.context_pos = self.position;
                state.open_menu = OpenMenu::ProjectContext;
                return;
            }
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
            return;
        }

        super::selection::clear(state);
        match self.target {
            Target::Asset { path, navigate } => {
                audio::importer::inspect(state, app, &path);
                if navigate && path.is_dir() {
                    state.open_folder(path.clone());
                    state.selected_asset = None;
                    state.project_sprite_slice = 0;
                } else {
                    inspect_asset(state, path);
                }
            }
            Target::Slice { path, key } => {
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
        if self.open_context {
            state.project_keyboard_cursor = None;
            state.context_pos = self.position;
            state.open_menu = OpenMenu::ProjectContext;
        }
    }

    pub(crate) fn select(mut self, state: &mut EditorState, app: &mut App) {
        self.open_context = false;
        self.open(state, app);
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
                    let Some((prefix, _)) = name.rsplit_once('_') else {
                        return;
                    };
                    let same_asset = |entry: &DiskAssetEntry| {
                        entry.path == asset.path && entry.is_dir == asset.is_dir
                    };
                    let index = if prefix == "ProjItem" {
                        let results = state.project_matches();
                        results
                            .as_deref()
                            .unwrap_or(&state.disk_entries)
                            .iter()
                            .position(same_asset)
                    } else {
                        state.asset_index.iter().position(same_asset)
                    };
                    let Some(index) = index else { return };
                    name = format!("{prefix}_{index}");
                }
                crate::control_actions::route_dynamic_click(&name, double, state, app, renderer);
            }
        }
    }
}

#[cfg(test)]
mod tests;
