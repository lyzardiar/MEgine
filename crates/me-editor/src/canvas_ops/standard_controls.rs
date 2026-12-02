//! Authored Canvas standard control templates and component creation commands.

use super::{scrollbar, canvas_ancestor, control_node, edit_op, first_active_canvas, next_sibling, parent_of, root_canvas, stretch_rect};
use crate::state::EditorState;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasEntityTarget::Spawned, CanvasSpawn, CanvasSpawnParent as Parent};
use me_scene::{CanvasBindingSlot as Slot, CanvasRenderMode, DropdownOption, RectTransform, SceneOp, ScrollbarAxis, TransactionBatch, UiDropdown, UiImage, UiScrollbar, UiSlider, UiText, UiToggle, UiToggleGroup};
use me_ui::icons::lucide as ic;

#[cfg(test)]
mod tests;

const BACKGROUND: [f32; 4] = [0.16, 0.19, 0.26, 1.0];
const ACCENT: [f32; 4] = [0.22, 0.58, 0.98, 1.0];
const DEFAULT_OPTIONS: [&str; 3] = ["Option A", "Option B", "Option C"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StandardControl { Slider, Scrollbar, Toggle, ToggleGroup, Dropdown }

impl StandardControl {
    pub(crate) const ALL: [Self; 5] = [Self::Slider, Self::Scrollbar, Self::Toggle, Self::ToggleGroup, Self::Dropdown];

    pub(crate) fn create_id(self) -> Option<&'static str> {
        match self {
            Self::Slider => Some("Menu_CreateUiSlider"),
            Self::Scrollbar => Some(scrollbar::CREATE),
            Self::Toggle => Some("Menu_CreateUiToggle"),
            Self::ToggleGroup => None,
            Self::Dropdown => Some("Menu_CreateUiDropdown"),
        }
    }

    pub(crate) fn add_id(self) -> &'static str {
        match self {
            Self::Slider => "AddComp_UiSlider",
            Self::Scrollbar => scrollbar::ADD,
            Self::Toggle => "AddComp_UiToggle",
            Self::ToggleGroup => "AddComp_UiToggleGroup",
            Self::Dropdown => "AddComp_UiDropdown",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self { Self::Slider => "Slider", Self::Scrollbar => "Scrollbar", Self::Toggle => "Toggle", Self::ToggleGroup => "Toggle Group", Self::Dropdown => "Dropdown" }
    }

    pub(crate) fn icon(self) -> char {
        match self { Self::Slider => ic::SETTINGS, Self::Scrollbar => ic::MOVE, Self::Toggle => ic::CHECK, Self::ToggleGroup => ic::LIST, Self::Dropdown => ic::CHEVRON_DOWN }
    }

    pub(crate) fn present(self, world: &World, entity: Entity) -> bool {
        match self {
            Self::Slider => world.get::<UiSlider>(entity).is_some(),
            Self::Scrollbar => world.get::<UiScrollbar>(entity).is_some(),
            Self::Toggle => world.get::<UiToggle>(entity).is_some(),
            Self::ToggleGroup => world.get::<UiToggleGroup>(entity).is_some(),
            Self::Dropdown => world.get::<UiDropdown>(entity).is_some(),
        }
    }

    fn component(self) -> Edit {
        match self {
            Self::Slider => Edit::Slider(Some(UiSlider::default())),
            Self::Scrollbar => Edit::Scrollbar(Some(UiScrollbar::default())),
            Self::Toggle => Edit::Toggle(Some(UiToggle::default())),
            Self::ToggleGroup => Edit::ToggleGroup(Some(UiToggleGroup::default())),
            Self::Dropdown => Edit::Dropdown(Some(UiDropdown::default())),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum StandardControlPart {
    SliderBackground, SliderFillArea, SliderFill, SliderHandleArea, SliderHandle,
    ScrollbarHandle,
    ToggleBackground, ToggleCheckmark, ToggleLabel,
    DropdownCaptionImage, DropdownCaptionText, DropdownArrow,
}

impl StandardControlPart {
    /// Build one authored part for menu creation or Inspector repair under an existing or batched parent.
    pub(crate) fn record(self, parent: Parent, sibling_index: u32) -> CanvasSpawn {
        use StandardControlPart::*;
        let track = RectTransform { anchor_min: [0.0, 0.25], anchor_max: [1.0, 0.75], ..stretch_rect() };
        let (name, rect, graphic) = match self {
            SliderBackground => ("Background", track, Some(image(BACKGROUND, 7.0, true))),
            SliderFillArea => ("Fill Area", track, None),
            SliderFill => ("Fill", RectTransform { anchor_max: [0.0, 1.0], ..stretch_rect() }, Some(image(ACCENT, 7.0, false))),
            SliderHandleArea => ("Handle Slide Area", RectTransform { size_delta: [-20.0, 0.0], ..stretch_rect() }, None),
            SliderHandle => ("Handle", RectTransform { anchor_max: [0.0, 1.0], size_delta: [20.0, 0.0], ..stretch_rect() }, Some(image([0.94, 0.96, 1.0, 1.0], 10.0, true))),
            ScrollbarHandle => ("Handle", scrollbar::scrollbar_template_rects(ScrollbarAxis::Horizontal).1, Some(image(scrollbar::HANDLE_COLOR, scrollbar::CORNER_RADIUS, false))),
            ToggleBackground => ("Background", edge_rect(0.0, 4.0, [24.0, 24.0]), Some(image(BACKGROUND, 4.0, true))),
            ToggleCheckmark => ("Checkmark", RectTransform { size_delta: [14.0, 14.0], ..Default::default() }, Some(image(ACCENT, 2.0, false))),
            ToggleLabel => ("Label", inset_text_rect(18.0, -36.0), Some(text("Toggle", true))),
            DropdownCaptionImage => ("CaptionImage", edge_rect(0.0, 10.0, [20.0, 20.0]), Some(Edit::Image(Some(UiImage { preserve_aspect: true, raycast_target: false, ..Default::default() })))),
            DropdownCaptionText => ("CaptionText", inset_text_rect(1.0, -70.0), Some(text(DEFAULT_OPTIONS[0], false))),
            DropdownArrow => ("Arrow", edge_rect(1.0, -10.0, [12.0, 8.0]), Some(image([0.78, 0.82, 0.90, 1.0], 2.0, false))),
        };
        let mut record = control_node(name, parent, rect, graphic.into_iter().collect());
        record.sibling_index = sibling_index;
        record
    }
}

fn edge_rect(edge: f32, x: f32, size_delta: [f32; 2]) -> RectTransform {
    let anchor = [edge, 0.5];
    RectTransform { anchor_min: anchor, anchor_max: anchor, pivot: anchor, anchored_position: [x, 0.0], size_delta, ..Default::default() }
}

fn inset_text_rect(x: f32, width: f32) -> RectTransform {
    RectTransform { anchored_position: [x, 0.0], size_delta: [width, 0.0], ..stretch_rect() }
}

fn image(color: [f32; 4], corner_radius: f32, raycast_target: bool) -> Edit {
    Edit::Image(Some(UiImage { color, corner_radius, raycast_target, ..Default::default() }))
}

fn text(text: &str, raycast_target: bool) -> Edit {
    Edit::Text(Some(UiText { text: text.into(), font_size: 18.0, raycast_target, ..Default::default() }))
}

pub(super) fn handle_command(command: &str, state: &mut EditorState, app: &mut App) -> bool {
    for kind in StandardControl::ALL {
        if kind.create_id() == Some(command) {
            if kind == StandardControl::Scrollbar && state.is_playing { return true; }
            state.scene_ctx_point_2d.take();
            create(state, app, kind);
            return true;
        }
        if kind.add_id() == command {
            if let Some(entity) = state.inspected_entity() { add_component(state, app, kind, entity); }
            return true;
        }
    }
    false
}

fn add_component(state: &mut EditorState, app: &mut App, kind: StandardControl, entity: Entity) {
    if app.world.get_entity(entity).is_err() || kind.present(&app.world, entity) { return; }
    let needs_rect = kind != StandardControl::ToggleGroup;
    let mut ops = Vec::new();
    if needs_rect && app.world.get::<RectTransform>(entity).is_none() {
        ops.push(edit_op(entity, Edit::Rect(Some(RectTransform::default()))));
    }
    ops.push(edit_op(entity, kind.component()));
    if state.commit_tx(app, TransactionBatch { label: format!("Add {}", kind.title()), ops }).is_some() && needs_rect {
        state.set_rect_tool(true);
    }
}

fn create(state: &mut EditorState, app: &mut App, kind: StandardControl) {
    use StandardControlPart::*;
    // Child and binding indices are relative to the control root, even if a Canvas is prepended.
    let rect = |size_delta| RectTransform { size_delta, ..Default::default() };
    let (root_rect, parts, bindings): (_, &[_], &[_]) = match kind {
        StandardControl::Slider => (rect([200.0, 28.0]),
            &[(SliderBackground, 0, 0), (SliderFillArea, 0, 1), (SliderFill, 2, 0), (SliderHandleArea, 0, 2), (SliderHandle, 4, 0)],
            &[(Slot::SliderFill, 3), (Slot::SliderHandle, 5), (Slot::SliderTargetGraphic, 5)]),
        StandardControl::Scrollbar => (scrollbar::scrollbar_template_rects(ScrollbarAxis::Horizontal).0,
            &[(ScrollbarHandle, 0, 0)], &[(Slot::ScrollbarHandle, 1)]),
        StandardControl::Toggle => (rect([200.0, 32.0]),
            &[(ToggleBackground, 0, 0), (ToggleCheckmark, 1, 0), (ToggleLabel, 0, 1)],
            &[(Slot::ToggleGraphic, 2), (Slot::ToggleTargetGraphic, 1)]),
        StandardControl::Dropdown => (rect([220.0, 40.0]),
            &[(DropdownCaptionImage, 0, 0), (DropdownCaptionText, 0, 1), (DropdownArrow, 0, 2)],
            &[(Slot::DropdownCaptionImage, 1), (Slot::DropdownCaptionText, 2), (Slot::DropdownTargetGraphic, 0)]),
        StandardControl::ToggleGroup => return,
    };
    let components = if kind == StandardControl::Dropdown {
        let options = DEFAULT_OPTIONS.map(|text| DropdownOption { text: text.into(), ..Default::default() }).into();
        vec![image(BACKGROUND, 6.0, true), Edit::Dropdown(Some(UiDropdown { options, ..Default::default() }))]
    } else if kind == StandardControl::Scrollbar {
        vec![image(scrollbar::TRACK_COLOR, scrollbar::CORNER_RADIUS, true), Edit::Scrollbar(Some(UiScrollbar { axis: ScrollbarAxis::Horizontal, ..Default::default() }))]
    } else {
        vec![kind.component()]
    };
    let world = &app.world;
    let existing_parent = state.selected.filter(|&e| canvas_ancestor(world, e).is_some() && EditorState::is_entity_active(app, e))
        .or_else(|| first_active_canvas(app, |canvas| canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay));
    let mut records = Vec::new();
    let parent = existing_parent.map_or_else(|| {
        records.push(root_canvas(world));
        Parent::Earlier(0)
    }, Parent::Existing);
    let owner = records.len();
    let mut root = control_node(kind.title(), parent, root_rect, components);
    root.sibling_index = existing_parent.map_or(0, |e| next_sibling(world, Some(e)));
    records.push(root);
    records.extend(parts.iter().map(|&(part, parent, sibling)| part.record(Parent::Earlier(owner + parent), sibling)));

    let mut ops = vec![SceneOp::SpawnCanvas(records)];
    ops.extend(bindings.iter().map(|&(slot, target)| SceneOp::BindCanvasControl { owner: Spawned(owner), slot, target: Some(Spawned(owner + target)) }));
    if let Some(entities) = state.commit_tx(app, TransactionBatch { label: format!("Create {}", kind.title()), ops }) {
        let entity = entities[owner];
        let mut ancestor = Some(entity);
        while let Some(e) = ancestor {
            state.collapsed_nodes.remove(&e.to_bits());
            ancestor = parent_of(&app.world, e);
        }
        state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
        state.select_entity(Some(entity), app);
    }
}
