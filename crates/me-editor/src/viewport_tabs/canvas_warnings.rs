use crate::{menu_engine::{MenuEntry, item_ex}, state::{EditorState, OpenMenu}};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneName, UiCanvas};
use me_ui_bridge::{CanvasDiagnostic, CanvasIssue, CanvasRuntime};
use std::{cell::Cell, collections::HashSet};

pub(crate) const BADGE: &str = "GameCanvasDiagBtn";
const PICK: &str = "GameCanvasWarnPick_";
const PAGE: &str = "GameCanvasWarnPage_";

#[derive(Clone, Copy, PartialEq, Eq)]
struct SceneRevision {
    playing: bool,
    switched: Option<u64>,
}

fn revision(app: &App, state: &EditorState) -> SceneRevision {
    SceneRevision {
        playing: state.is_playing,
        switched: app.world.get_resource::<me_script::SceneSwitchQueue>().map(|queue| queue.revision),
    }
}

#[derive(Clone, Copy)]
struct PresentedBadge {
    scene: SceneRevision,
    only: Option<Entity>,
}

#[derive(Default)]
pub(crate) struct WarningMenu {
    badge: Cell<Option<PresentedBadge>>,
    scene: Option<SceneRevision>,
    page: usize,
}

fn diagnostics(app: &App) -> impl Iterator<Item = &CanvasDiagnostic> {
    let mut seen = HashSet::new();
    app.world.get_resource::<CanvasRuntime>().into_iter().flat_map(|runtime| runtime.frame().diagnostics()).filter(move |d| {
        d.view_id == 2 && d.canvas == d.entity && !d.reason.is_image_mask()
            && app.world.get::<UiCanvas>(d.canvas).is_some_and(|canvas| {
                canvas.render_mode == d.mode && canvas.camera_binding == d.binding
            })
            && EditorState::is_entity_active(app, d.canvas)
            && seen.insert(d.canvas)
    })
}

#[cfg(test)]
pub(super) fn count(app: &App) -> usize { diagnostics(app).count() }

pub(super) fn present_badge(app: &App, state: &EditorState) -> usize {
    let mut warnings = diagnostics(app);
    let first = warnings.next().map(|warning| warning.canvas);
    let count = usize::from(first.is_some()) + warnings.count();
    state.game_canvas_warnings.badge.set(first.map(|entity| PresentedBadge {
        scene: revision(app, state),
        only: (count == 1).then_some(entity),
    }));
    count
}

fn reason(issue: CanvasIssue) -> &'static str {
    match issue {
        CanvasIssue::NoPresentedSceneCamera => "No scene camera",
        CanvasIssue::CameraRequired => "Camera required",
        CanvasIssue::CameraMissing => "Camera missing",
        CanvasIssue::CameraComponentMissing => "No Camera component",
        CanvasIssue::CameraInactive => "Camera inactive",
        CanvasIssue::CameraNotPresented => "Camera outside Game output",
        CanvasIssue::InvalidProjection => "Invalid projection",
        CanvasIssue::InvalidCanvasTransform => "Invalid transform",
        CanvasIssue::InvalidPlaneDistance => "Invalid plane distance",
        _ => "Canvas unavailable",
    }
}

fn name<'a>(app: &'a App, d: &'a CanvasDiagnostic) -> &'a str {
    app.world.get::<SceneName>(d.canvas).map(|name| name.0.as_str())
        .filter(|name| !name.trim().is_empty()).unwrap_or_else(|| {
            if d.name.trim().is_empty() { "Canvas" } else { &d.name }
        })
}

pub(crate) fn entries(app: &App, state: &EditorState, height: f32) -> Vec<MenuEntry> {
    if state.game_canvas_warnings.scene != Some(revision(app, state)) {
        return vec![item_ex("GameCanvasWarningsStale", None, "Game scene changed", "", false, false)];
    }
    let mut warnings: Vec<_> = diagnostics(app).collect();
    if warnings.is_empty() {
        return vec![item_ex("GameCanvasWarningsEmpty", None, "No hidden Canvases", "", false, false)];
    }
    warnings.sort_unstable_by(|a, b| name(app, a).cmp(name(app, b))
        .then_with(|| a.canvas.to_bits().cmp(&b.canvas.to_bits())));
    // One summary and up to two paging controls. Keep each card on-screen.
    let rows = (((height - 22.0) / 25.0) as usize).saturating_sub(3).clamp(1, 8);
    let len = warnings.len();
    let pages = len.div_ceil(rows);
    let page = state.game_canvas_warnings.page.min(pages - 1);
    let first = page * rows;
    let last = (first + rows).min(len);
    let summary = format!("Hidden Canvases {}–{} of {len}", first + 1, last);
    let mut entries = vec![item_ex("GameCanvasWarningsRange", None, summary, "", false, false)];
    if page > 0 {
        entries.push(item_ex(format!("{PAGE}{}", page - 1), None, "Previous", "", true, false));
    }
    for d in &warnings[first..last] {
        let label = format!("#{} {} · {}", d.canvas.index(), name(app, d), reason(d.reason));
        entries.push(item_ex(format!("{PICK}{}", d.canvas.to_bits()), None, label, "", true, state.selected == Some(d.canvas)));
    }
    if page + 1 < pages {
        entries.push(item_ex(format!("{PAGE}{}", page + 1), None, "Next", "", true, false));
    }
    entries
}

pub(crate) fn routes_in_menu(id: &str) -> bool {
    id == BADGE || id.starts_with(PICK) || page_command(id)
}

pub(crate) fn page_command(id: &str) -> bool { id.starts_with(PAGE) }

fn locate(state: &mut EditorState, app: &App, entity: Entity) {
    if !diagnostics(app).any(|warning| warning.canvas == entity) {
        state.status_message = "That Canvas is no longer hidden in Game.".into();
        return;
    }
    state.open_dock_panel("inspector", "Inspector", &["lighting", "copilot"]);
    state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
    if !state.inspector_locked || state.inspected_entity() == Some(entity) {
        state.canvas_fields_folded.remove("Fold_Canvas");
    }
    crate::canvas_binding_ui::select_in_hierarchy(state, app, entity);
    state.script_ui.reveal_hierarchy.set(Some(entity));
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &App) -> bool {
    if id == BADGE {
        if state.open_menu == OpenMenu::GameCanvasWarnings {
            state.close_menus();
            return true;
        }
        let Some(badge) = state.game_canvas_warnings.badge.get()
            .filter(|badge| badge.scene == revision(app, state)) else { return true };
        if let Some(entity) = badge.only {
            locate(state, app, entity);
        } else {
            state.close_menus();
            state.game_canvas_warnings.page = 0;
            state.game_canvas_warnings.scene = Some(badge.scene);
            state.open_menu = OpenMenu::GameCanvasWarnings;
        }
        return true;
    }

    if !id.starts_with(PICK) && !page_command(id) { return false; }
    if state.open_menu != OpenMenu::GameCanvasWarnings { return true; }
    if state.game_canvas_warnings.scene != Some(revision(app, state)) {
        state.close_menus();
        state.status_message = "Game scene changed. Open the Canvas warnings again.".into();
        return true;
    }
    if let Some(index) = id.strip_prefix(PAGE).and_then(|value| value.parse().ok()) {
        state.game_canvas_warnings.page = index;
        state.menu_navigation.reset();
    } else if let Some(entity) = id.strip_prefix(PICK).and_then(|value| value.parse().ok()).and_then(Entity::try_from_bits) {
        state.close_menus();
        locate(state, app, entity);
    }
    true
}

#[cfg(test)]
mod tests;
