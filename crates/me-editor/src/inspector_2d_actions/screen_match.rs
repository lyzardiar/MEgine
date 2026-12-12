//! Shared scale mode and screen fit popups. A delayed row must still belong to the
//! same scaler and the same opening of the popup before it can make an edit.
use super::{App, CanvasScaler, EditorState, Entity, FocusPanel, MenuEntry, OpenMenu, UiCanvas};
use me_scene::{CanvasRenderMode, CanvasScaleMode as Mode};

pub(crate) const SCALE: &str = "CanvasScaleModePickBtn";
pub(crate) const MATCH: &str = "CanvasScreenMatchPickBtn";
const SCALES: &[&str] = &["Scale With Screen Size", "Constant Pixel Size"];
const MODES: &[&str] = &["Match Width Or Height", "Expand", "Shrink"];

fn options(id: &str, mode: Mode) -> (&'static [&'static str], usize) {
    if id == SCALE {
        return (SCALES, usize::from(mode == Mode::ConstantPixelSize));
    }
    (
        MODES,
        match mode {
            Mode::Expand => 1,
            Mode::Shrink => 2,
            _ => 0,
        },
    )
}

pub(crate) fn label(id: &str, mode: Mode) -> &'static str {
    let (names, selected) = options(id, mode);
    names[selected]
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    entity: Entity,
    scaler: CanvasScaler,
    fit: bool,
    playing: bool,
    scene: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Picker {
    owner: Option<Target>,
    serial: u64,
}

fn target(state: &EditorState, app: &App, id: &str) -> Option<Target> {
    let entity = state.inspected_entity()?;
    let scaler = *app.world.get::<CanvasScaler>(entity)?;
    if (id == MATCH && scaler.scale_mode == Mode::ConstantPixelSize)
        || app
            .world
            .get::<UiCanvas>(entity)
            .is_some_and(|c| c.render_mode == CanvasRenderMode::WorldSpace)
        || state.locked_entities.contains(&entity.to_bits())
    {
        return None;
    }
    Some(Target {
        entity,
        scaler,
        fit: id == MATCH,
        playing: state.is_playing,
        scene: app
            .world
            .get_resource::<me_script::SceneSwitchQueue>()
            .map(|queue| queue.revision),
    })
}

fn row(id: &str, serial: u64, index: usize) -> String {
    format!("CanvasPick_{id}_{serial}.{index}")
}

pub(super) fn open(state: &mut EditorState, app: &App, entity: Entity, id: &str) {
    let Some(owner) = target(state, app, id).filter(|t| t.entity == entity) else {
        return;
    };
    let serial = state.scaler_picker.serial.wrapping_add(1);
    state.scaler_picker = Picker {
        owner: Some(owner),
        serial,
    };
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_controls.focus = Some(id.into());
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.hovered = row(id, serial, options(id, owner.scaler.scale_mode).1);
}

pub(super) fn entries(state: &EditorState, app: &App, id: &str) -> Vec<MenuEntry> {
    let Some(owner) = state
        .scaler_picker
        .owner
        .filter(|o| Some(*o) == target(state, app, id))
    else {
        return Vec::new();
    };
    let (names, selected) = options(id, owner.scaler.scale_mode);
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            crate::menu_engine::item_ex(
                row(id, state.scaler_picker.serial, i),
                None,
                *name,
                "",
                true,
                i == selected,
            )
        })
        .collect()
}

pub(super) fn choose(
    state: &mut EditorState,
    app: &App,
    entity: Entity,
    id: &str,
    value: &str,
) -> Option<CanvasScaler> {
    let (serial, index) = value.split_once('.')?;
    if serial.parse::<u64>().ok()? != state.scaler_picker.serial {
        return None;
    }
    let owner = state.scaler_picker.owner.take()?;
    if owner.entity != entity || Some(owner) != target(state, app, id) {
        return None;
    }
    let mut scaler = owner.scaler;
    let next = match (id, index) {
        (SCALE, "0") if scaler.scale_mode == Mode::ConstantPixelSize => Mode::ScaleWithScreenSize,
        (SCALE, "1") => Mode::ConstantPixelSize,
        (MATCH, "0") => Mode::ScaleWithScreenSize,
        (MATCH, "1") => Mode::Expand,
        (MATCH, "2") => Mode::Shrink,
        _ => return None,
    };
    if next == scaler.scale_mode {
        return None;
    }
    scaler.scale_mode = next;
    Some(scaler)
}
