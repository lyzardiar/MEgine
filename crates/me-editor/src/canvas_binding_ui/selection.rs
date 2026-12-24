//! Canvas root and scaler fields shared by every inspected entity.
use super::*;
use crate::insp_widgets::property_message;
use crate::inspector_2d::{compact_pair, section, selection::{apply, disable_last, enabled}};
use crate::inspector_2d_actions::screen_match::{self, MATCH, SCALE};
use crate::inspector_actions::transforms::MIXED;
use me_scene::RuntimeCanvasEntityBinding as NavBinding;
use me_ui::icons::lucide as ic;

const CAMERA: &str = "CanvasCameraPickBtn";
const AUTO: &str = "CanvasBindFirstFocusableBtn";
const CLEAR: &str = "CanvasClearFirstSelectedBtn";

fn shared<T: PartialEq>(state: &EditorState, app: &App, read: impl Fn(&UiCanvas) -> T) -> Option<T> {
    common(state, app, |app, e| app.world.get::<UiCanvas>(e).map(&read)).flatten()
}

pub(super) fn mode(state: &EditorState, app: &App) -> Option<Mode> { shared(state, app, |c| c.render_mode) }
pub(super) fn camera(state: &EditorState, app: &App) -> Option<Binding> { shared(state, app, |c| c.camera_binding) }
fn scale_mode(state: &EditorState, app: &App, id: &str) -> Option<CanvasScaleMode> {
    common(state, app, |app, e| app.world.get::<CanvasScaler>(e).map(|s| {
        if id == SCALE && s.scale_mode != CanvasScaleMode::ConstantPixelSize { CanvasScaleMode::ScaleWithScreenSize } else { s.scale_mode }
    })).flatten()
}

pub(crate) fn visible(world: &World, e: Entity, id: &str) -> Option<bool> {
    let mode = || world.get::<UiCanvas>(e).map(|c| c.render_mode);
    Some(match id {
        MODE_PICKER | "CanvasSortOrder" | SEND | AUTO | CLEAR => mode().is_some(),
        CAMERA => matches!(mode(), Some(Mode::ScreenSpaceCamera | Mode::WorldSpace)),
        "PlaneDistance" => mode() == Some(Mode::ScreenSpaceCamera),
        "WorldPpu" => mode() == Some(Mode::WorldSpace),
        PIXEL_TOGGLE => matches!(mode(), Some(Mode::ScreenSpaceOverlay | Mode::ScreenSpaceCamera)),
        SCALE | MATCH | "RefResX" | "RefResY" | "CanvasMatch" | "CanvasFactor" => mode() != Some(Mode::WorldSpace)
            && world.get::<CanvasScaler>(e).is_some_and(|s| match id {
                SCALE => true,
                "CanvasFactor" => s.scale_mode == CanvasScaleMode::ConstantPixelSize,
                "CanvasMatch" => s.scale_mode == CanvasScaleMode::ScaleWithScreenSize,
                _ => s.scale_mode != CanvasScaleMode::ConstantPixelSize,
            }),
        _ => return None,
    })
}

fn numeric(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, id: &str, title: &str) {
    let value = common(state, app, |app, e| crate::inspector_2d_actions::field_edit(&app.world, e, id, None).map(|v| v.0)).flatten();
    let row = field(tree, state, body, id, title, value.as_deref().unwrap_or(MIXED), 24.0);
    if !enabled(state, app, id) { disable_last(tree, row); }
}

fn picker(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, id: &str, title: &str, value: &str) {
    let row = property_row(tree, body, &format!("{id}Row"), title);
    projection_picker(tree, state, body, row, id, None, value);
    if !enabled(state, app, id) { disable_last(tree, row); }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId) {
    let targets = state.inspected_entities();
    let world = &app.world;
    let has_world = targets.iter().any(|&e| world.get::<UiCanvas>(e).is_some_and(|c| c.render_mode == Mode::WorldSpace));
    if targets.iter().all(|&e| world.get::<UiCanvas>(e).is_some())
        && let Some(body) = section(tree, state, parent, "Fold_Canvas", "Canvas", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        let mode = mode(state, app);
        let caption = MODES.iter().find(|(m, _)| Some(*m) == mode).map_or(MIXED, |m| m.1);
        picker(tree, app, state, body, MODE_PICKER, "Render Mode", caption);
        if let Some(mode @ (Mode::ScreenSpaceCamera | Mode::WorldSpace)) = mode {
            let render = mode == Mode::ScreenSpaceCamera;
            let caption = match camera(state, app) {
                None => MIXED.into(),
                Some(Binding::Unassigned) => if render { "None (Required)" } else { "None (Auto)" }.into(),
                Some(Binding::Entity { entity, stable_id }) if world.get_entity(entity).is_ok() => camera_label(world, entity, stable_id),
                Some(Binding::Entity { stable_id, .. } | Binding::Missing(stable_id)) => format!("Missing Camera (ID #{stable_id})"),
            };
            picker(tree, app, state, body, CAMERA, if render { "Render Camera" } else { "Event Camera" }, &caption);
            let (id, label) = if render { ("PlaneDistance", "Plane Distance") } else { ("WorldPpu", "World PPU") };
            numeric(tree, app, state, body, id, label);
        }
        if !has_world { root_toggle(tree, body, PIXEL_TOGGLE, shared(state, app, |c| c.pixel_perfect), enabled(state, app, PIXEL_TOGGLE)); }
        numeric(tree, app, state, body, "CanvasSortOrder", "Sort Order");
        root_toggle(tree, body, SEND, shared(state, app, |c| c.send_navigation_events), enabled(state, app, SEND));
        let caption = match shared(state, app, |c| c.first_selected) {
            None => MIXED.into(),
            Some(NavBinding::Unassigned) => "None (Lazy Wake)".into(),
            Some(binding) => binding.resolve(world).map_or_else(|| "Missing".into(), |e| crate::canvas_nav_actions::target_label(world, e)),
        };
        let row = property_row(tree, body, "CanvasFirstSelectedRow", "First Selected");
        let status = kit::text_grow(tree, "CanvasFirstSelected::value", &caption, 12.0, pk::HI, FontKind::Sans);
        tree.add_child(row, status);
        let row = kit::row(tree, "CanvasFirstSelectedActions", 24.0, 4.0, [0.0; 2]);
        tree.add_child(body, row);
        for (id, title) in [(AUTO, "Auto Assign"), (CLEAR, "Clear")] {
            action(tree, state, row, id, title);
            if !enabled(state, app, id) { disable_last(tree, row); }
        }
    }
    if !targets.iter().all(|&e| world.get::<CanvasScaler>(e).is_some()) { return; }
    let Some(body) = section(tree, state, parent, "Fold_CanvasScaler", "Canvas Scaler", ic::SCALING, pk::IC_CANVAS) else { return };
    if has_world {
        property_message(tree, body, "CanvasScalerIgnored::label", "World Space ignores Canvas Scaler. Select screen canvases to edit scaling.", pk::MUTED);
        return;
    }
    let mode = scale_mode(state, app, SCALE);
    let caption = mode.map_or(MIXED, |m| screen_match::label(SCALE, m));
    picker(tree, app, state, body, SCALE, "UI Scale Mode", caption);
    match mode {
        Some(CanvasScaleMode::ScaleWithScreenSize) => {
            if inspector_available_width(tree, body) < 260.0 {
                numeric(tree, app, state, body, "RefResX", "Ref Resolution X");
                numeric(tree, app, state, body, "RefResY", "Ref Resolution Y");
            } else {
                let ids = ["RefResX", "RefResY"];
                let values = [0, 1].map(|i| common(state, app, |app, e| app.world.get::<CanvasScaler>(e).unwrap().reference_resolution[i]));
                compact_pair(tree, state, body, ids, "Ref Resolution", values, ids.map(|id| enabled(state, app, id)));
            }
            let fit = scale_mode(state, app, MATCH);
            picker(tree, app, state, body, MATCH, "Screen Match Mode", fit.map_or(MIXED, |m| screen_match::label(MATCH, m)));
            if fit == Some(CanvasScaleMode::ScaleWithScreenSize) {
                numeric(tree, app, state, body, "CanvasMatch", "Match W ↔ H");
            }
        }
        Some(CanvasScaleMode::ConstantPixelSize) => numeric(tree, app, state, body, "CanvasFactor", "Scale Factor"),
        _ => {}
    }
}

pub(super) fn edit(state: &mut EditorState, app: &mut App, id: &str, change: impl Fn(&mut UiCanvas)) {
    apply(state, app, id, |app, e| {
        let mut canvas = *app.world.get::<UiCanvas>(e)?;
        change(&mut canvas);
        Some(Edit::Canvas(Some(canvas)))
    });
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    let (id, choice) = name.strip_prefix("CanvasPick_").and_then(|s| s.rsplit_once('_')).map_or((name, None), |(id, value)| (id, Some(value)));
    match id {
        SCALE | MATCH => {
            if let Some(value) = choice {
                if let Some(mode) = screen_match::choose_mode(state, app, entity, id, value) {
                    apply(state, app, id, |app, e| {
                        let scaler = *app.world.get::<CanvasScaler>(e)?;
                        Some(Edit::Scaler(Some(screen_match::with_mode(scaler, id, mode))))
                    });
                }
            } else if enabled(state, app, id) {
                screen_match::open(state, app, entity, id);
            }
        }
        MODE_PICKER | CAMERA => {
            if !enabled(state, app, id) || id == CAMERA && mode(state, app).is_none() { return true; }
            let Some(value) = choice else {
                if name == MODE_PICKER && mode(state, app).is_none() {
                    super::command(name, state, app.world.get::<UiCanvas>(entity));
                    state.hovered.clear();
                    return true;
                }
                return false;
            };
            let index = value.parse::<usize>().ok();
            if id == CAMERA { super::apply_picker(state, app, entity, id, value); }
            else if id == MODE_PICKER {
                if let Some(&(mode, _)) = index.and_then(|i| MODES.get(i)) { edit(state, app, id, |c| c.render_mode = mode); }
            }
        }
        PIXEL_TOGGLE => {
            let next = shared(state, app, |c| c.pixel_perfect) != Some(true);
            edit(state, app, id, |c| c.pixel_perfect = next);
        }
        SEND => {
            let next = shared(state, app, |c| c.send_navigation_events) != Some(true);
            edit(state, app, id, |c| c.send_navigation_events = next);
        }
        AUTO => {
            if !enabled(state, app, id) { return true; }
            let first = crate::canvas_nav_actions::first_focusable(app, state.inspected_entities());
            if first.len() != state.inspected_entities().len() {
                state.status_message = "Each Canvas needs a focusable child. First Selected was unchanged.".into();
                return true;
            }
            apply(state, app, id, |app, e| {
                let first_selected = NavBinding::bind_in_world(&app.world, *first.get(&e)?);
                Some(Edit::Canvas(Some(UiCanvas { first_selected, ..*app.world.get::<UiCanvas>(e)? })))
            });
        }
        CLEAR => edit(state, app, id, |c| c.first_selected = NavBinding::Unassigned),
        "CanvasClearCameraBtn" => super::bind_camera(state, app, entity, None),
        crate::canvas_nav_actions::FIRST | "CanvasPingFirstSelectedBtn" | "CanvasBindActiveCamBtn" | "CanvasPingCameraBtn" | "CanvasCreateCam2DBtn"
            | "CanvasClampPlaneBtn" | "CanvasFixWorldSizeBtn" => {}
        _ => return false,
    }
    true
}
