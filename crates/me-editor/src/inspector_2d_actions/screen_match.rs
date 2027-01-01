//! Scale mode and screen fit popups bind each row to its opening and inspected scalers.
use super::{App, CanvasScaler, EditorState, Entity, FocusPanel, MenuEntry, OpenMenu, UiCanvas};
use me_scene::{CanvasRenderMode, CanvasScaleMode as Mode};

pub(crate) const SCALE: &str = "CanvasScaleModePickBtn";
pub(crate) const MATCH: &str = "CanvasScreenMatchPickBtn";
const SCALES: &[&str] = &["Scale With Screen Size", "Constant Pixel Size", "Constant Physical Size"];
const MODES: &[&str] = &["Match Width Or Height", "Expand", "Shrink"];

fn options(id: &str, mode: Mode) -> (&'static [&'static str], usize) {
    if id == SCALE {
        let index = match mode {
            Mode::ConstantPixelSize => 1,
            Mode::ConstantPhysicalSize => 2,
            Mode::ScaleWithScreenSize | Mode::Expand | Mode::Shrink => 0,
        };
        return (SCALES, index);
    }
    (
        MODES,
        match mode {
            Mode::Expand => 1,
            Mode::Shrink => 2,
            Mode::ScaleWithScreenSize | Mode::ConstantPixelSize | Mode::ConstantPhysicalSize => 0,
        },
    )
}

pub(crate) fn label(id: &str, mode: Mode) -> &'static str {
    let (names, selected) = options(id, mode);
    names[selected]
}

#[derive(PartialEq)]
struct Target {
    scalers: Vec<(Entity, CanvasScaler)>,
    fit: bool,
    playing: bool,
    paused: bool,
    scene: Option<u64>,
}

impl Target {
    fn selected_index(&self, id: &str) -> Option<usize> {
        let (_, scaler) = self.scalers.first()?;
        let selected = options(id, scaler.scale_mode).1;
        self.scalers.iter().all(|(_, scaler)| options(id, scaler.scale_mode).1 == selected).then_some(selected)
    }
}

#[derive(Default)]
pub(crate) struct Picker {
    owner: Option<Target>,
    serial: u64,
}

fn target(state: &EditorState, app: &App, id: &str) -> Option<Target> {
    let scalers = state.inspected_entities().iter().map(|&entity| {
        let scaler = *app.world.get::<CanvasScaler>(entity)?;
        if (id == MATCH && matches!(scaler.scale_mode, Mode::ConstantPixelSize | Mode::ConstantPhysicalSize))
            || app.world.get::<UiCanvas>(entity).is_some_and(|c| c.render_mode == CanvasRenderMode::WorldSpace)
            || super::object_locked(state, &app.world, entity)
        {
            return None;
        }
        Some((entity, scaler))
    }).collect::<Option<Vec<_>>>()?;
    Some(Target {
        scalers,
        fit: id == MATCH,
        playing: state.is_playing,
        paused: state.is_paused,
        scene: app.world.get_resource::<me_script::SceneSwitchQueue>().map(|queue| queue.revision),
    })
}

fn row(id: &str, serial: u64, index: usize) -> String {
    format!("CanvasPick_{id}_{serial}.{index}")
}

pub(crate) fn open(state: &mut EditorState, app: &App, entity: Entity, id: &str) {
    let Some(owner) = target(state, app, id).filter(|t| t.scalers.last().is_some_and(|(owner, _)| *owner == entity)) else {
        return;
    };
    let serial = state.scaler_picker.serial.wrapping_add(1);
    let selected = owner.selected_index(id);
    state.scaler_picker = Picker {
        owner: Some(owner),
        serial,
    };
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_controls.focus = Some(id.into());
    state.canvas_picker = Some(id.into());
    state.canvas_picker_page = 0;
    state.open_menu = OpenMenu::CanvasPicker;
    state.hovered = selected.map_or_else(String::new, |index| row(id, serial, index));
}

pub(super) fn entries(state: &EditorState, app: &App, id: &str) -> Vec<MenuEntry> {
    let Some(owner) = state
        .scaler_picker
        .owner
        .as_ref()
        .filter(|&owner| Some(owner) == target(state, app, id).as_ref())
    else {
        return Vec::new();
    };
    let names = if id == SCALE { SCALES } else { MODES };
    let selected = owner.selected_index(id);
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
                Some(i) == selected,
            )
        })
        .collect()
}

pub(crate) fn choose_mode(state: &mut EditorState, app: &App, entity: Entity, id: &str, value: &str) -> Option<Mode> {
    let (serial, index) = value.split_once('.')?;
    if serial.parse::<u64>().ok()? != state.scaler_picker.serial {
        return None;
    }
    let owner = state.scaler_picker.owner.take()?;
    if owner.scalers.last().is_none_or(|(owner, _)| *owner != entity) || Some(owner) != target(state, app, id) {
        return None;
    }
    match (id, index) {
        (SCALE | MATCH, "0") => Some(Mode::ScaleWithScreenSize),
        (SCALE, "1") => Some(Mode::ConstantPixelSize),
        (SCALE, "2") => Some(Mode::ConstantPhysicalSize),
        (MATCH, "1") => Some(Mode::Expand),
        (MATCH, "2") => Some(Mode::Shrink),
        _ => None,
    }
}

pub(crate) fn with_mode(scaler: CanvasScaler, id: &str, mode: Mode) -> CanvasScaler {
    if id == SCALE
        && mode == Mode::ScaleWithScreenSize
        && !matches!(scaler.scale_mode, Mode::ConstantPixelSize | Mode::ConstantPhysicalSize)
    {
        return scaler;
    }
    CanvasScaler { scale_mode: mode, ..scaler }
}

pub(super) fn choose(state: &mut EditorState, app: &App, entity: Entity, id: &str, value: &str) -> Option<CanvasScaler> {
    if state.inspected_entities().len() != 1 { return None; }
    let mode = choose_mode(state, app, entity, id, value)?;
    let scaler = *app.world.get::<CanvasScaler>(entity)?;
    let next = with_mode(scaler, id, mode);
    (next != scaler).then_some(next)
}
