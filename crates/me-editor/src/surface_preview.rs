use crate::{
    state::{EditorState, FocusPanel},
    theme_ext::pk,
};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) const VIEW_ID: u32 = 319;
const GRID_ID: u32 = 320;
pub(crate) mod graph;
mod grid;
mod inspector_ui;
mod renderer;
pub(crate) use grid::attach_grid_tile;
use inspector_ui::InspectorPreviewMode;
pub(crate) use renderer::{Renderer, bake_compiled};
use renderer::Session;
#[cfg(test)]
use me_asset::surface_shader::validate;
#[cfg(test)]
use me_gpu::OffscreenCaptureTarget;
use renderer::{UvPipeline, with_gpu_errors};
use crate::project_panel::thumbnails::occlusion;
use me_gpu::{GpuDevice, ViewportBlitRenderer, wgpu};
use me_ui::{PaintOutput, UiRect};

pub(crate) fn slot(id: u32) -> bool {
    matches!(id, VIEW_ID | GRID_ID)
}
const PREFIX: &str = "SurfacePreview";
const EDGE: u32 = 144;
const MAX_BYTES: u64 = me_asset::surface_shader::MAX_BYTES as u64;
const RECHECK: Duration = Duration::from_millis(400);

pub(crate) fn is_subgraph_path(path: &Path) -> bool {
    me_asset::surface_shader::is_subgraph(&path.to_string_lossy())
}

pub(crate) fn supports(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("wgsl")
            || ext.eq_ignore_ascii_case("mshader")
            || ext.eq_ignore_ascii_case("sgraph")
    }) || is_subgraph_path(path)
}

fn read(state: &EditorState, path: &Path) -> Result<(String, File), String> {
    let path = crate::inspector_panel::script_assets::safe_asset(state, &state.rel_path(path))
        .ok_or("Expected a WGSL file in this project.")?;
    let mut file =
        me_project::open_plain_file(&path, false, false).map_err(|error| error.to_string())?;
    let mut text = String::new();
    (&mut file)
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("Could not read WGSL: {error}"))?;
    if text.len() as u64 > MAX_BYTES {
        return Err("Shader source exceeds 256 KiB.".into());
    }
    Ok((text, file))
}

#[derive(Default)]
pub(crate) struct Authoring {
    session: Option<Session>,
    grid: Option<grid::Compiled>,
    graph: Option<graph::Document>,
    subgraph_summary: std::cell::RefCell<Option<graph::ext_ui::CachedSubGraphSummary>>,
    shader_summary: std::cell::RefCell<Option<inspector_ui::CachedShaderSummary>>,
    inspector_mode: InspectorPreviewMode,
    inspector_show_wgsl: bool,
}

fn control(action: &str, path: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{PREFIX}{action}_{:016x}", hasher.finish())
}

fn preview_session(state: &mut EditorState, path: PathBuf) -> &mut Session {
    let active = &mut state.surface_preview.session;
    if active.as_ref().is_none_or(|session| {
        session.path != path || session.project != state.project_root || session.mount != state.assets_root
    }) {
        *active = Some(Session::new(path, state.project_root.clone(), state.assets_root.clone()));
    }
    active.as_mut().unwrap()
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut me_app::App) -> bool {
    if !id.starts_with(PREFIX) || id.starts_with("SurfacePreviewViewport") {
        return false;
    }
    let Some(path) = state.selected_asset.clone().filter(|path| supports(path)) else {
        return true;
    };
    if graph::active(state) || state.inspector_locked || state.code.debugger.paused.is_some() {
        return true;
    }
    if id == control("Graph", &path) {
        if let Err(error) = graph::open(state, &path) {
            state.log("WARN", &error);
            preview_session(state, path).error = Some(error);
        }
        return true;
    }
    if id == control("Edit", &path) {
        if state.surface_preview.grid.as_ref().is_some_and(|grid| grid.path == path) {
            state.surface_preview.grid = None;
        }
        state.open_asset(&path, app, None);
        return true;
    }
    if is_subgraph_path(&path) {
        return true;
    }
    if id == control("Material", &path) {
        match inspector_ui::create_material_from_shader(state, &path) {
            Ok(mat_path) => state.selected_asset = Some(mat_path),
            Err(error) => {
                state.log("WARN", &error);
                preview_session(state, path).error = Some(error);
            }
        }
        return true;
    }
    if id == control("InspectWgsl", &path) {
        state.surface_preview.inspector_show_wgsl = !state.surface_preview.inspector_show_wgsl;
        return true;
    }
    if id == control("ModeUv", &path) {
        if state.surface_preview.inspector_mode != InspectorPreviewMode::Uv {
            state.surface_preview.inspector_mode = InspectorPreviewMode::Uv;
            if state.surface_preview.session.as_ref().is_some_and(|s| s.path == path && s.successful) {
                preview_session(state, path).requested = true;
            }
        }
        return true;
    }
    if id == control("ModeLit", &path) {
        if state.surface_preview.inspector_mode != InspectorPreviewMode::LitSphere {
            state.surface_preview.inspector_mode = InspectorPreviewMode::LitSphere;
            preview_session(state, path).requested = true;
        }
        return true;
    }
    let compile = id == control("Compile", &path);
    let live = id == control("Live", &path);
    if !compile && !live {
        return true;
    }
    state.focus_panel = FocusPanel::Project;
    let session = preview_session(state, path);
    if live {
        session.live = !session.live;
    }
    session.requested |= compile;
    true
}

pub(crate) fn build(
    tree: &mut UiTree,
    state: &EditorState,
    path: &Path,
    width: f32,
    height: f32,
) -> UiNodeId {
    let body = tree.spawn(
        "InspectorBody",
        WidgetKind::Panel,
        UiStyle {
            width: Some(width),
            height: Some(height),
            pad: Some([12.0, 8.0, 12.0, 8.0]),
            gap: 5.0,
            clip_children: true,
            fill_color: pk::SIDE,
            ..Default::default()
        },
    );
    let session = state.surface_preview.session.as_ref().filter(|session| {
        session.path == path
            && session.project == state.project_root
            && session.mount == state.assets_root
    });
    let inner = (width - 24.0).max(1.0);
    let content = tree.spawn(
        "SurfacePreview::content",
        WidgetKind::Panel,
        UiStyle {
            width: Some(inner),
            absolute_pos: Some([12.0, 8.0 - state.insp_scroll.max(0.0)]),
            gap: 5.0,
            ..Default::default()
        },
    );
    tree.add_child(body, content);
    inspector_ui::build_shader_inspector(
        tree,
        state,
        path,
        content,
        inner,
        session.is_some_and(|s| s.live),
        session.is_some_and(|s| s.requested),
        session.is_some_and(|s| s.successful),
        session.and_then(|s| s.error.as_deref()),
    );
    body
}

#[cfg(test)]
mod tests;
