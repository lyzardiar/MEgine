//! Canvas Image gradient Inspector and isolated color editing.

use crate::{kit, menu_engine::{MenuEntry, item_ex}, state::{ColorTarget, EditorState, FocusPanel, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::{DetectChangesMut, Entity, World};
use me_scene::{CanvasComponentEdit, PrefabInstanceNode, SceneOp, TransactionBatch, UiImage, UiImageGradientDirection as Direction, UiImageLinearGradient as Gradient};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

mod ui;
pub(crate) use ui::{build, picker_channel, picker_footer};
#[path = "gradient_probe.rs"]
pub(crate) mod probe;

pub(crate) const KEY: &str = me_scene::UI_IMAGE_LINEAR_GRADIENT_KEY;
pub(crate) const MENU: &str = "CompMenu_UiImage";
pub(crate) const ENABLE: &str = "UiImageGradientEnabled";
pub(crate) const DIRECTION: &str = "UiImageGradientDirection";
pub(crate) const REVERSE: &str = "UiImageGradientReverse";
pub(crate) const START: &str = "UiImageGradientStart";
pub(crate) const END: &str = "UiImageGradientEnd";
const HORIZONTAL: &str = "UiImageGradientHorizontal";
const VERTICAL: &str = "UiImageGradientVertical";
const RESET: &str = "UiImageGradientReset";
const REVERT: &str = "UiImageGradientRevert";
const CONFIRM: &str = "UiImageGradientConfirm";
const CANCEL: &str = "UiImageGradientCancel";
const STRIP: &str = "UiImageGradientPreview";
const CHANNELS: [&str; 4] = ["UiImageGradientR", "UiImageGradientG", "UiImageGradientB", "UiImageGradientA"];
const TRACKS: [&str; 4] = ["Slider_ColorR", "Slider_ColorG", "Slider_ColorB", "Slider_ColorA"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Endpoint { Start, End }

impl Endpoint {
    pub(crate) fn id(self) -> &'static str { match self { Self::Start => START, Self::End => END } }
    pub(crate) fn title(self) -> &'static str { match self { Self::Start => "Start Color", Self::End => "End Color" } }
    fn get(self, gradient: &Gradient) -> [f32; 4] { match self { Self::Start => gradient.start_color, Self::End => gradient.end_color } }
    fn put(self, gradient: &mut Gradient, value: [f32; 4]) { match self { Self::Start => gradient.start_color = value, Self::End => gradient.end_color = value } }
}

pub(crate) struct Draft {
    owner: Entity,
    endpoint: Endpoint,
    value: Gradient,
    focus: usize,
    text: [Option<crate::inspector_graphic_effects::InspectorDraftText>; 4],
    rejected: bool,
    drag: Option<(usize, UiRect)>,
}

impl Draft {
    fn invalid(&self) -> bool { self.rejected || self.text.iter().flatten().any(|text| parse_channel(&text.value).is_none()) }
}

fn parse_channel(text: &str) -> Option<f32> { text.trim().parse::<f32>().ok().filter(|value| valid(*value)) }

fn valid(value: f32) -> bool { value.is_finite() && (0.0..=1.0).contains(&value) }

pub(crate) fn tab_control(id: &str) -> bool { matches!(id, MENU | ENABLE | DIRECTION | REVERSE | START | END) }

fn popup_target(state: &EditorState) -> Option<&'static str> {
    if state.open_menu != OpenMenu::CanvasPicker { return None; }
    let items = match state.canvas_picker.as_deref()? {
        DIRECTION => [HORIZONTAL, VERTICAL],
        MENU => [RESET, REVERT],
        _ => return None,
    };
    items.get(state.canvas_picker_page).copied()
}

pub(crate) fn popup_focused(state: &EditorState, id: &str) -> bool { popup_target(state) == Some(id) }

pub(crate) fn cancel(state: &mut EditorState) -> bool {
    let Some(draft) = state.image_gradient_draft.take() else { return false; };
    state.color_target = None;
    state.open_menu = OpenMenu::None;
    state.canvas_controls.focus = Some(draft.endpoint.id().into());
    true
}

fn editable(state: &EditorState, owner: Entity) -> bool {
    !state.is_playing && !state.locked_entities.contains(&owner.to_bits())
}

fn discard_locked_draft(state: &mut EditorState) -> bool {
    if state.image_gradient_draft.as_ref().is_some_and(|draft| !editable(state, draft.owner)) {
        return cancel(state);
    }
    false
}

fn discard_locked_owner(state: &mut EditorState, world: &World) -> bool {
    if state.image_gradient_draft.as_ref().is_some_and(|draft| crate::inspector_2d_actions::object_locked(state, world, draft.owner)) { return cancel(state); }
    discard_locked_draft(state)
}

fn active(state: &EditorState, draft: &Draft) -> bool {
    editable(state, draft.owner) && state.inspected_entity() == Some(draft.owner)
        && state.open_menu == OpenMenu::ColorPicker && state.color_target == Some(ColorTarget::ImageGradient(draft.endpoint))
}

fn preview(state: &EditorState, owner: Entity) -> Option<&Gradient> {
    state.image_gradient_draft.as_ref().filter(|draft| draft.owner == owner && active(state, draft)).map(|draft| &draft.value)
}

pub(crate) fn picker_color(state: &EditorState, endpoint: Endpoint) -> [f32; 4] {
    state.image_gradient_draft.as_ref().filter(|draft| active(state, draft)).map_or([1.0; 4], |draft| endpoint.get(&draft.value))
}

fn commit(state: &mut EditorState, app: &mut App, owner: Entity, value: Option<Gradient>, label: &str) {
    if !editable(state, owner) || crate::inspector_2d_actions::object_locked(state, &app.world, owner) { return; }
    let value = match value {
        Some(value) => {
            let Some(value) = value.normalized_for_authoring() else { return; };
            Some(value)
        }
        None => None,
    };
    let Some(mut image) = app.world.get::<UiImage>(owner).cloned() else { return; };
    if image.linear_gradient == value { return; }
    image.linear_gradient = value;
    crate::canvas_ops::edit_components(state, app, owner, label, [CanvasComponentEdit::Image(Some(image))]);
}

pub(crate) fn stage(state: &mut EditorState, color: [f32; 4]) {
    if discard_locked_draft(state) { return; }
    let Some(draft) = state.image_gradient_draft.as_ref().filter(|draft| active(state, draft)) else { return; };
    let endpoint = draft.endpoint;
    let draft = state.image_gradient_draft.as_mut().unwrap();
    draft.rejected = !color.into_iter().all(valid);
    if !draft.rejected {
        draft.text = [const { None }; 4];
        endpoint.put(&mut draft.value, color.map(|value| if value == 0.0 { 0.0 } else { value }));
        let focus = draft.focus;
        focus_picker(draft, focus);
    }
}

fn update_text(draft: &mut Draft) {
    let Some(text) = draft.text.get(draft.focus).and_then(Option::as_ref) else { return; };
    let value = parse_channel(&text.value);
    if let Some(value) = value {
        draft.rejected = false;
        let mut color = draft.endpoint.get(&draft.value);
        color[draft.focus] = if value == 0.0 { 0.0 } else { value };
        draft.endpoint.put(&mut draft.value, color);
    }
}

pub(crate) fn insert_text(state: &mut EditorState, value: &str) -> bool {
    if discard_locked_draft(state) { return true; }
    let Some(draft) = state.image_gradient_draft.as_mut() else { return false; };
    if let Some(text) = draft.text.get_mut(draft.focus).and_then(Option::as_mut) { text.insert(value); update_text(draft); }
    true
}

fn focus_picker(draft: &mut Draft, focus: usize) {
    draft.focus = focus;
    if let Some(text) = draft.text.get_mut(focus) && text.is_none() {
        *text = Some(crate::inspector_graphic_effects::InspectorDraftText::new(draft.endpoint.get(&draft.value)[focus]));
    }
}

fn can_revert(state: &EditorState, app: &App, owner: Entity) -> bool {
    editable(state, owner) && !crate::inspector_2d_actions::object_locked(state, &app.world, owner) && app.world.get::<PrefabInstanceNode>(owner).is_some_and(|node| node.overridden_fields.contains(KEY)
        && crate::inspector_panel::prefab::prefab_ops::revertible(state, node))
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    let owner = state.inspected_entity();
    let value = owner.and_then(|owner| app.world.get::<UiImage>(owner)).and_then(|image| image.linear_gradient.as_ref());
    let can_edit = owner.is_some_and(|owner| editable(state, owner) && !crate::inspector_2d_actions::object_locked(state, &app.world, owner));
    let enabled = can_edit && value.is_some();
    match id {
        MENU => Some(vec![
            item_ex(RESET, None, "Reset Linear Gradient", "", can_edit, false),
            item_ex(REVERT, None, "Revert Linear Gradient to Prefab", "", owner.is_some_and(|owner| can_revert(state, app, owner)), false),
        ]),
        DIRECTION => Some(vec![
            item_ex(HORIZONTAL, None, "Horizontal", "", enabled, value.is_some_and(|value| value.direction == Direction::Horizontal)),
            item_ex(VERTICAL, None, "Vertical", "", enabled, value.is_some_and(|value| value.direction == Direction::Vertical)),
        ]),
        _ => None,
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !tab_control(id) && !matches!(id, HORIZONTAL | VERTICAL | RESET | REVERT | CONFIRM | CANCEL) { return false; }
    let anchor = match id {
        HORIZONTAL | VERTICAL => Some(DIRECTION),
        RESET | REVERT => Some(MENU),
        _ => None,
    };
    if let Some(anchor) = anchor
        && (state.canvas_picker.as_deref() != Some(anchor)
            || crate::inspector_actions::components::current_owner(state, app).is_none()) { return true; }
    if discard_locked_owner(state, &app.world) { return true; }
    if id == CANCEL { return cancel(state); }
    if id == CONFIRM {
        if let Some(draft) = state.image_gradient_draft.as_ref().filter(|draft| active(state, draft) && !draft.invalid()) {
            let (owner, value) = (draft.owner, draft.value.clone());
            cancel(state);
            commit(state, app, owner, Some(value), "Edit Image Gradient Color");
        }
        return true;
    }
    let Some(owner) = state.inspected_entity() else { return true; };
    let Some(image) = app.world.get::<UiImage>(owner) else { return true; };
    let mut value = image.linear_gradient.clone();
    if !editable(state, owner) || crate::inspector_2d_actions::object_locked(state, &app.world, owner) { return true; }
    if tab_control(id) {
        state.focus_panel = FocusPanel::Inspector;
        crate::keyboard::finish_text_focus(state, app);
        state.canvas_controls.focus = Some(id.into());
        if app.world.get::<PrefabInstanceNode>(owner).is_some() {
            state.prefab_ui.focus_fallbacks.clear();
            state.prefab_ui.keyboard = Some(id.into());
        }
    }
    match id {
        MENU | DIRECTION => {
            if id == DIRECTION && value.is_none() { return true; }
            let same = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
            state.close_menus();
            if !same {
                let anchor = if id == DIRECTION { DIRECTION } else { MENU };
                crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, anchor);
                state.canvas_picker_page = usize::from(id == DIRECTION && value.is_some_and(|value| value.direction == Direction::Vertical));
            }
        }
        START | END => {
            let Some(value) = value.filter(|value| value.is_valid()) else { return true; };
            state.close_menus();
            let endpoint = if id == START { Endpoint::Start } else { Endpoint::End };
            let mut draft = Draft { owner, endpoint, value, focus: 0, text: [const { None }; 4], rejected: false, drag: None };
            focus_picker(&mut draft, 0);
            state.image_gradient_draft = Some(draft);
            state.color_target = Some(ColorTarget::ImageGradient(endpoint));
            state.open_menu = OpenMenu::ColorPicker;
        }
        ENABLE => commit(state, app, owner, value.is_none().then(Gradient::default), "Toggle Linear Gradient"),
        HORIZONTAL | VERTICAL | REVERSE => {
            if id != REVERSE { state.close_menus(); }
            let Some(mut value) = value.take() else { return true; };
            if id == REVERSE { value.reverse = !value.reverse; }
            else { value.direction = if id == HORIZONTAL { Direction::Horizontal } else { Direction::Vertical }; }
            commit(state, app, owner, Some(value), "Edit Linear Gradient");
        }
        RESET => {
            state.close_menus();
            commit(state, app, owner, Some(Gradient::default()), "Reset Linear Gradient");
        }
        REVERT => {
            state.close_menus();
            if can_revert(state, app, owner) {
                state.commit_tx(app, TransactionBatch { label: "Revert Linear Gradient".into(),
                    ops: vec![SceneOp::RevertPrefabField { entity_bits: owner.to_bits(), field_key: KEY.into() }] });
            }
        }
        _ => {}
    }
    true
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if discard_locked_owner(state, &app.world) { return true; }
    if let Some(draft) = state.image_gradient_draft.as_mut() {
        if let Some(text) = draft.text.get_mut(draft.focus).and_then(Option::as_mut) && text.key(code, ctrl, shift) { update_text(draft); return true; }
        if ctrl || alt { return false; }
        return match code {
            KeyCode::Tab => {
                let focus = (draft.focus + if shift { 5 } else { 1 }) % 6;
                focus_picker(draft, focus);
                true
            }
            KeyCode::Escape => cancel(state),
            KeyCode::Enter if draft.focus == 5 => cancel(state),
            KeyCode::Enter => command(CONFIRM, state, app),
            KeyCode::Space if draft.focus >= 4 => command(if draft.focus == 4 { CONFIRM } else { CANCEL }, state, app),
            _ => false,
        };
    }
    if ctrl || alt || shift || state.focus_panel != FocusPanel::Inspector || state.focused_input != crate::state::FocusedInput::None { return false; }
    if let Some(id) = popup_target(state) {
        return match code {
            KeyCode::Escape => { state.close_menus(); true }
            KeyCode::ArrowDown | KeyCode::ArrowUp => {
                if id != RESET || state.inspected_entity().is_some_and(|owner| can_revert(state, app, owner)) { state.canvas_picker_page ^= 1; }
                true
            }
            KeyCode::Enter | KeyCode::Space => command(id, state, app),
            _ => false,
        };
    }
    if matches!(code, KeyCode::Enter | KeyCode::Space) && state.open_menu == OpenMenu::None {
        let focus = if state.inspected_entity().is_some_and(|owner| app.world.get::<PrefabInstanceNode>(owner).is_some()) {
            crate::inspector_panel::prefab::prefab_ops::keyboard_target(state)
        } else { state.canvas_controls.focus.clone() };
        if let Some(id) = focus.filter(|id| tab_control(id)) { return command(&id, state, app); }
    }
    false
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, phase: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if button != MouseButton::Left { return false; }
    if discard_locked_owner(state, &app.world) { return true; }
    if !phase.is_pressed() {
        return state.image_gradient_draft.as_mut().is_some_and(|draft| draft.drag.take().is_some());
    }
    let id = crate::controls_ctx::hover_name(tree, point[0], point[1]);
    if let Some(draft) = state.image_gradient_draft.as_mut() {
        if let Some(channel) = CHANNELS.iter().position(|name| *name == id) { focus_picker(draft, channel); return true; }
        if let Some(channel) = TRACKS.iter().position(|name| *name == id)
            && let Some(rect) = crate::workspace::find_rect(tree, &id) {
            focus_picker(draft, channel);
            draft.drag = Some((channel, rect));
            return motion(state, point[0]);
        }
        if let Some(index) = id.strip_prefix("ColorSwatch_").and_then(|index| index.parse::<usize>().ok())
            && let Some(color) = crate::color_picker::SWATCHES.get(index) { stage(state, *color); return true; }
        if matches!(id.as_str(), CONFIRM | CANCEL) { return command(&id, state, app); }
        if crate::controls_ctx::region_at(tree, point[0], point[1], &["ColorPickerPopover"]).is_some() { return true; }
        cancel(state);
    }
    if matches!(id.as_str(), HORIZONTAL | VERTICAL | RESET | REVERT)
        && !crate::inspector_actions::components::pointer_menu_current(tree, state) { return true; }
    if tab_control(&id) || matches!(id.as_str(), HORIZONTAL | VERTICAL | RESET | REVERT) { return command(&id, state, app); }
    false
}

pub(crate) fn motion(state: &mut EditorState, x: f32) -> bool {
    if discard_locked_draft(state) { return true; }
    let Some(draft) = state.image_gradient_draft.as_mut() else { return false; };
    let Some((channel, rect)) = draft.drag else { return false; };
    let mut color = draft.endpoint.get(&draft.value);
    color[channel] = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
    draft.endpoint.put(&mut draft.value, color);
    draft.rejected = false;
    draft.text[channel] = None;
    focus_picker(draft, channel);
    true
}

/// Temporarily supplies only the Scene Canvas draw with the current draft.
/// Bypassing change detection also keeps authoring dirty/reconciliation systems out of this draw.
pub(crate) fn with_scene_preview<R>(state: &EditorState, world: &mut World, draw: impl FnOnce(&mut World) -> R) -> R {
    let restore = state.image_gradient_draft.as_ref().filter(|draft| active(state, draft) && !crate::inspector_2d_actions::object_locked(state, world, draft.owner)).and_then(|draft| {
        let mut image = world.get_mut::<UiImage>(draft.owner)?;
        let saved = image.bypass_change_detection().linear_gradient.replace(draft.value.clone());
        Some((draft.owner, saved))
    });
    let result = draw(world);
    if let Some((owner, saved)) = restore && let Some(mut image) = world.get_mut::<UiImage>(owner) {
        image.bypass_change_detection().linear_gradient = saved;
    }
    result
}
