//! Canvas control Inspector commands, validation and atomic scene operations.

use crate::canvas_ops::{canvas_ancestor, edit_op, input_text_area, input_text_node, scroll_content};
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, ParentEntity, World};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasEntityTarget, CanvasSpawnParent as Parent};
use crate::inspector_standard_control_actions as standard;
use crate::inspector_drag_drop_actions as drag_drop;
use crate::inspector_2d::overlays;
use me_scene::{CanvasBindingError, CanvasBindingSlot as Slot, InputContentType, InputLineType, InputTextBinding, RectMask2D, RectTransform, SceneName, SceneOp, ScrollMovementType, ScrollRect, TransactionBatch, UiInputField, UiText};
use me_ui::icons::lucide as ic;
use me_ui::rect_layout::CanvasRect;
use me_ui::scroll_math::{ScrollBounds, ScrollMovement};
use me_ui_bridge::CanvasFrame;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Control { Mask, Scroll, Input }
impl Control {
    pub const ALL: [Self; 3] = [Self::Mask, Self::Scroll, Self::Input];
    pub fn title(self) -> &'static str { match self { Self::Mask => "Rect Mask 2D", Self::Scroll => "Scroll Rect", Self::Input => "Input Field" } }
    pub fn key(self) -> &'static str { match self { Self::Mask => "RectMask2D", Self::Scroll => "ScrollRect", Self::Input => "UiInputField" } }
    pub fn fold_id(self) -> &'static str { match self { Self::Mask => "Fold_RectMask2D", Self::Scroll => "Fold_ScrollRect", Self::Input => "Fold_UiInputField" } }
    pub(crate) fn menu_id(self) -> &'static str {
        match self { Self::Mask => "Menu_RectMask2D", Self::Scroll => "Menu_ScrollRect", Self::Input => "Menu_UiInputField" }
    }
    pub(crate) fn from_menu(id: &str) -> Option<Self> { Self::ALL.into_iter().find(|kind| kind.menu_id() == id) }
    pub fn add_id(self) -> &'static str { match self { Self::Mask => "AddComp_RectMask2D", Self::Scroll => "AddComp_ScrollRect", Self::Input => "AddComp_UiInputField" } }
    pub fn icon(self) -> char { match self { Self::Mask => ic::SQUARE_DASHED, Self::Scroll => ic::LAYOUT_GRID, Self::Input => ic::FILE_TEXT } }
    pub fn present(self, world: &World, e: Entity) -> bool {
        match self { Self::Mask => world.get::<RectMask2D>(e).is_some(), Self::Scroll => world.get::<ScrollRect>(e).is_some(), Self::Input => world.get::<UiInputField>(e).is_some() }
    }
    fn edit(self, world: &World, e: Entity, remove: bool) -> Edit {
        match self {
            Self::Mask => Edit::RectMask2D((!remove).then(RectMask2D::default)),
            Self::Scroll => Edit::ScrollRect((!remove).then(|| {
                let mut value = ScrollRect::default();
                if let Some(old) = world.get::<ScrollRect>(e) { value.viewport = old.viewport; value.content = old.content; }
                value
            })),
            Self::Input => Edit::InputField((!remove).then(|| {
                let mut value = crate::canvas_ops::input_field_defaults();
                if let Some(old) = world.get::<UiInputField>(e) { value.text_entity = old.text_entity; value.placeholder_entity = old.placeholder_entity; }
                value
            })),
        }
    }
}

pub(crate) const PADDING: [&str; 4] = ["Input_MaskPadLeft", "Input_MaskPadBottom", "Input_MaskPadRight", "Input_MaskPadTop"];
pub(crate) const SOFTNESS: [&str; 2] = ["Input_MaskSoftnessX", "Input_MaskSoftnessY"];
pub(crate) const NORM: [&str; 2] = ["Input_ScrollNormX", "Input_ScrollNormY"];
pub(crate) const CHECKS: [&str; 6] = ["Chk_RectMaskEnabled", "Chk_ScrollEnabled", "Chk_ScrollHorizontal", "Chk_ScrollVertical", "Chk_InputInteractable", "Chk_InputReadOnly"];
pub(crate) fn is_check(id: &str) -> bool { overlays::is_check(id) || CHECKS.contains(&id) || id == "Chk_ScrollInertia" || drag_drop::is_check(id) || standard::is_check(id) || crate::inspector_canvas_group_actions::is_check(id) }

pub(crate) const SLOTS: [(Slot, &str, &str, &str); 4] = [
    (Slot::ScrollViewport, "Slot_ScrollViewport", "Btn_ScrollPickViewport", "Btn_ScrollClearViewport"),
    (Slot::ScrollContent, "Slot_ScrollContent", "Btn_ScrollPickContent", "Btn_ScrollClearContent"),
    (Slot::InputText, "Slot_InputTextEntity", "Btn_InputPickText", "Btn_InputClearText"),
    (Slot::InputPlaceholder, "Slot_InputPlaceholderEntity", "Btn_InputPickPlaceholder", "Btn_InputClearPlaceholder"),
];
const LINES: [InputLineType; 3] = [InputLineType::SingleLine, InputLineType::MultiLineSubmit, InputLineType::MultiLineNewline];
const TYPES: [InputContentType; 4] = [InputContentType::Standard, InputContentType::IntegerNumber, InputContentType::DecimalNumber, InputContentType::Password];
pub(crate) const ENUMS: [(&str, &[&str]); 6] = [
    ("Drop_ScrollMovementType", &["Clamped", "Unrestricted", "Elastic"]), ("Drop_FieldLineType", &["Single Line", "MultiLine Submit", "MultiLine Newline"]),
    ("Drop_FieldContentType", &["Standard", "Integer Number", "Decimal Number", "Password"]),
    ("List_InputOnValueChanged", &["None", "Sync Text", "Script Callback"]), ("List_InputOnSubmit", &["None", "Sync Text", "Script Callback"]),
    ("List_InputOnEndEdit", &["None", "Sync Text", "Script Callback"]),
];

pub(crate) fn normalized_text(input: &UiInputField, text: &str) -> String {
    text_options(input).normalize(text)
}

pub(crate) fn text_options(input: &UiInputField) -> me_ui::text_edit::TextEditOptions {
    use me_ui::text_edit::{InputContentType as Content, InputLineType as Line, TextEditOptions};
    TextEditOptions { character_limit: input.character_limit, read_only: false,
        line_type: match input.line_type { InputLineType::SingleLine => Line::SingleLine, InputLineType::MultiLineSubmit => Line::MultiLineSubmit, InputLineType::MultiLineNewline => Line::MultiLineNewline },
        content_type: match input.content_type { InputContentType::Standard => Content::Standard, InputContentType::IntegerNumber => Content::IntegerNumber, InputContentType::DecimalNumber => Content::DecimalNumber, InputContentType::Password => Content::Password },
    }
}

pub(crate) fn frame(app: &mut App) -> CanvasFrame {
    let view = app.world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|runtime| runtime.frame().view())
        .unwrap_or_else(|| me_ui_bridge::CanvasView::new(0, crate::game_input::canvas_viewport([1920.0, 1080.0], [1920, 1080]), None));
    me_ui_bridge::layout_frame(&mut app.world, view)
}

pub(crate) struct Geometry { pub viewport: Entity, pub content: Entity, pub view: CanvasRect, pub bounds: CanvasRect, pub parent_from_view: me_base::Mat3 }
impl Geometry {
    pub fn measure(frame: &CanvasFrame, world: &World, owner: Entity) -> Option<Self> {
        let viewport = Slot::ScrollViewport.resolve(world, owner).ok()?;
        let content = Slot::ScrollContent.resolve(world, owner).ok()?;
        let v = frame.node(viewport)?;
        let c = frame.node(content)?;
        let view_from_content = v.plane_from_local.try_inverse()? * c.plane_from_local;
        let points = crate::rect_tool_projection::corners(c.local_rect).map(|p| view_from_content.transform_point2(p.into()));
        let bounds = CanvasRect { min: points.into_iter().reduce(Vec2::min)?.to_array(), max: points.into_iter().reduce(Vec2::max)?.to_array() };
        Some(Self { viewport, content, view: v.local_rect, bounds, parent_from_view: c.plane_from_parent.try_inverse()? * v.plane_from_local })
    }
    pub fn math(&self, axes: [bool; 2], mode: ScrollMovementType) -> ScrollBounds {
        let movement = match mode {
            ScrollMovementType::Clamped | ScrollMovementType::Elastic => ScrollMovement::Clamped,
            ScrollMovementType::Unrestricted => ScrollMovement::Unrestricted,
        };
        ScrollBounds::new(self.view, self.bounds, axes, movement)
    }
}

pub(crate) mod scroll;
use scroll::ScrollMove;

fn unlocked(state: &EditorState, ops: &[SceneOp]) -> bool {
    !ops.iter().any(|op| match op {
        SceneOp::SetCanvasComponent { entity_bits, .. } | SceneOp::SetParent { entity_bits, .. } => state.locked_entities.contains(entity_bits),
        SceneOp::BindCanvasControl { owner: CanvasEntityTarget::Existing(e), .. } => state.locked_entities.contains(&e.to_bits()),
        _ => false,
    })
}

fn sync_input_text(world: &World, target: Entity, input: &UiInputField) -> Option<SceneOp> {
    let mut text = world.get::<UiText>(target)?.clone();
    if input.content_type == InputContentType::Password || text.text == input.text {
        return None;
    }
    text.text.clone_from(&input.text);
    Some(edit_op(target, Edit::Text(Some(text))))
}

fn clear_input_text_mirror(world: &World, target: Entity, value: &str) -> Option<SceneOp> {
    let mut text = world.get::<UiText>(target)?.clone();
    if value.is_empty() || text.text != value {
        return None;
    }
    text.text.clear();
    Some(edit_op(target, Edit::Text(Some(text))))
}

fn clear_password_text_mirror(world: &World, input: &UiInputField) -> Option<SceneOp> {
    if input.content_type != InputContentType::Password {
        return None;
    }
    let target = input.text_entity.resolve(world)?;
    clear_input_text_mirror(world, target, &input.text)
}

pub(crate) fn writable(state: &EditorState, ops: &[SceneOp]) -> bool {
    !state.is_playing && !state.is_paused && unlocked(state, ops)
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, label: &str, ops: Vec<SceneOp>) -> bool {
    if state.is_playing || state.is_paused { return false; }
    submit(state, app, label, ops)
}

fn submit(state: &mut EditorState, app: &mut App, label: &str, ops: Vec<SceneOp>) -> bool {
    if ops.is_empty() { return false; }
    if !unlocked(state, &ops) {
        state.status_message = "A control or linked object is locked".into();
        return false;
    }
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_none() { return false; }
    state.status_message = label.into();
    true
}

fn can_adjust(state: &EditorState, e: Entity, control: Control) -> bool {
    state.inspected_entities() == [e] && !state.is_paused && !state.canvas_fields_folded.contains(control.fold_id()) && !state.locked_entities.contains(&e.to_bits())
}

fn apply(state: &mut EditorState, app: &mut App, e: Entity, label: &str, edit: Edit, movement: Option<ScrollMove>) {
    let mut edits = ControlEdits::default();
    let adjustment = match (&edit, movement) {
        (_, Some(ScrollMove::Axis(_))) => Some(Control::Scroll),
        (Edit::RectMask2D(Some(mask)), _) if app.world.get::<RectMask2D>(e).is_some_and(|old| old.enabled == mask.enabled && old.softness == mask.softness) => Some(Control::Mask),
        _ => None,
    };
    if adjustment.is_some_and(|control| !can_adjust(state, e, control)) { return; }
    if edits.push(state, app, e, edit, movement).is_none() { return; }
    if adjustment.is_some() { submit(state, app, label, edits.ops); }
    else { commit(state, app, label, edits.ops); }
}

#[derive(Default)]
struct ControlEdits {
    ops: Vec<SceneOp>,
    layout: Option<CanvasFrame>,
    sync_text: bool,
    linked: std::collections::HashSet<Entity>,
}

impl ControlEdits {
    fn push(&mut self, state: &EditorState, app: &mut App, e: Entity, mut edit: Edit, movement: Option<ScrollMove>) -> Option<()> {
        match &mut edit {
            Edit::InputField(Some(input)) => {
                let world = &app.world;
                let before = world.get::<UiInputField>(e)?;
                if input.content_type == InputContentType::Password {
                    if let Some(target) = before.text_entity.resolve(world)
                        && let Some(op) = clear_input_text_mirror(world, target, &before.text)
                            .or_else(|| clear_input_text_mirror(world, target, &input.text))
                        && self.linked.insert(target)
                    {
                        self.ops.push(op);
                    }
                } else if (self.sync_text || before.text != input.text) && let Ok(target) = Slot::InputText.resolve(world, e)
                    && let Some(op) = sync_input_text(world, target, input)
                {
                    if !self.linked.insert(target) { return None; }
                    self.ops.push(op);
                }
                if before == input { return Some(()); }
            }
            Edit::InputField(None) => {
                if let Some(previous) = app.world.get::<UiInputField>(e) {
                    self.ops.extend(clear_password_text_mirror(&app.world, previous));
                }
            }
            Edit::ScrollRect(Some(scroll)) => {
                if let Some(movement) = movement { scroll::move_content(self, state, app, e, scroll, movement)?; }
                if app.world.get::<ScrollRect>(e) == Some(scroll) { return Some(()); }
            }
            _ => {}
        }
        self.ops.push(edit_op(e, edit));
        Some(())
    }
}
pub(crate) fn is_field(id: &str) -> bool {
    overlays::is_field(id) || drag_drop::is_field(id) || standard::is_field(id) || PADDING.contains(&id) || SOFTNESS.contains(&id) || NORM.contains(&id) || matches!(id, "Input_ScrollSensitivity" | "Input_ScrollDragThreshold" | "Input_ScrollElasticity" | "Input_ScrollDecelerationRate" | "Input_FieldInitialText" | "Input_FieldCharLimit" | "Input_FieldBlinkInterval" | "Input_FieldCaretWidth") || id.starts_with("Input_InputEvent")
}
fn blink_interval(text: &str) -> Option<u32> {
    text.trim().parse::<u32>().ok().filter(|value| *value <= me_scene::InputFieldEditStyle::MAX_CARET_BLINK_INTERVAL_MS)
}
fn caret_width(text: &str) -> Option<u32> {
    text.trim().parse::<u32>().ok().filter(|value| (me_scene::InputFieldEditStyle::MIN_CARET_WIDTH..=me_scene::InputFieldEditStyle::MAX_CARET_WIDTH).contains(value))
}
fn number(text: &str) -> Option<f32> { text.trim().parse::<f32>().ok().filter(|n| n.is_finite()) }
fn softness_number(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() { return None; }
    let value = digits.bytes().try_fold(0_u32, |value, digit| {
        digit.is_ascii_digit().then(|| (value * 10 + u32::from(digit - b'0')).min(1024))
    })?;
    Some(if text.starts_with('-') { 0 } else { value })
}

pub(crate) fn valid_draft(id: &str, text: &str) -> bool {
    if overlays::is_field(id) { return overlays::valid_draft(id, text); }
    if drag_drop::is_field(id) { return drag_drop::valid_draft(id, text); }
    if standard::is_field(id) { return standard::valid_draft(id, text); }
    if SOFTNESS.contains(&id) { return softness_number(text).is_some(); }
    if id == "Input_FieldBlinkInterval" { return blink_interval(text).is_some(); }
    if id == "Input_FieldCaretWidth" { return caret_width(text).is_some(); }
    !is_field(id) || id == "Input_FieldInitialText" || id.starts_with("Input_InputEvent")
        || if id == "Input_FieldCharLimit" { text.trim().parse::<i64>().is_ok() } else { number(text).is_some() }
}
pub(crate) fn step(id: &str) -> Option<f32> {
    if id == "Input_FieldBlinkInterval" { Some(10.0) }
    else if PADDING.contains(&id) || SOFTNESS.contains(&id) || matches!(id, "Input_FieldCharLimit" | "Input_ScrollSensitivity" | "Input_FieldCaretWidth") { Some(1.0) }
    else if id == "Input_ScrollDragThreshold" { Some(0.5) } else if NORM.contains(&id) { Some(0.01) } else { None }
}
pub(crate) fn value(world: &World, e: Entity, id: &str) -> Option<String> {
    if overlays::is_field(id) { return overlays::value(world, e, id); }
    if drag_drop::is_field(id) { return drag_drop::value(world, e, id); }
    if standard::is_field(id) { return standard::value(world, e, id); }
    if let Some(i) = PADDING.iter().position(|&key| key == id) { return Some(format!("{:.1}", world.get::<RectMask2D>(e)?.padding[i])); }
    if let Some(i) = SOFTNESS.iter().position(|&key| key == id) { return Some(world.get::<RectMask2D>(e)?.softness[i].to_string()); }
    if let Some(i) = NORM.iter().position(|&key| key == id) {
        return Some(scroll::position(world, e)?[i].to_string());
    }
    Some(match id {
        "Input_ScrollSensitivity" => world.get::<ScrollRect>(e)?.scroll_sensitivity.to_string(),
        "Input_ScrollDragThreshold" => world.get::<ScrollRect>(e)?.drag_threshold_px.to_string(),
        "Input_ScrollElasticity" => world.get::<ScrollRect>(e)?.elasticity.to_string(),
        "Input_ScrollDecelerationRate" => world.get::<ScrollRect>(e)?.deceleration_rate.to_string(),
        "Input_FieldInitialText" => world.get::<UiInputField>(e)?.text.clone(),
        "Input_FieldCharLimit" => world.get::<UiInputField>(e)?.character_limit.to_string(),
        "Input_FieldBlinkInterval" => world.get::<UiInputField>(e)?.effective_edit_style().caret_blink_interval_ms.to_string(),
        "Input_FieldCaretWidth" => world.get::<UiInputField>(e)?.effective_edit_style().caret_width.to_string(),
        _ => {
            let (binding, part) = event_field(world.get::<UiInputField>(e)?, id)?;
            match binding { InputTextBinding::SyncText { target_name, prefix } => if part == "Prefix" { prefix.clone() } else { target_name.clone() },
                InputTextBinding::ScriptCallback { fn_name } => fn_name.clone(), InputTextBinding::None => return None }
        }
    })
}
fn event_field<'i, 's>(input: &'i UiInputField, id: &'s str) -> Option<(&'i InputTextBinding, &'s str)> {
    let (event, part) = id.strip_prefix("Input_InputEvent")?.split_once('_')?;
    let binding = match event {
        "Changed" => &input.on_value_changed,
        "Submit" => &input.on_submit,
        "EndEdit" => &input.on_end_edit,
        _ => return None,
    };
    match (binding, part) {
        (InputTextBinding::SyncText { .. }, "Target" | "Prefix") | (InputTextBinding::ScriptCallback { .. }, "Function") => Some((binding, part)),
        _ => None,
    }
}

pub(crate) fn event_editable(state: &EditorState, e: Entity) -> bool {
    state.inspected_entities().contains(&e) && !state.inspected_entities().iter().any(|target| state.locked_entities.contains(&target.to_bits()))
        && !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
}

pub(crate) fn caret_width_editable(state: &EditorState, world: &World, e: Entity) -> bool {
    state.inspected_entity() == Some(e) && event_editable(state, e) && !crate::inspector_2d_actions::object_locked(state, world, e)
        && world.get::<UiInputField>(e).is_some()
}
mod input;

pub(crate) fn leave(state: &mut EditorState) {
    state.canvas_controls.show_password = None;
    if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref().is_some_and(|id|
        ENUMS.iter().any(|s| s.0 == id) || SLOTS.iter().any(|s| s.2 == id)) { state.close_menus(); }
    if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().and_then(selection::field_kind).is_some() {
        state.numeric_field = None;
        state.numeric_draft.clear();
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
        state.focused_input = FocusedInput::None;
    }
}
pub(crate) fn edit_field(state: &mut EditorState, app: &mut App, e: Entity, id: &str, text: &str) -> bool {
    if !is_field(id) { return false; }
    if overlays::is_field(id) { overlays::edit_field(state, app, e, id, text); return true; }
    if state.inspected_entities().len() > 1 {
        if let Some(batch) = selection::field_ops(state, app, id, |_, _| Some(text.into())) { commit(state, app, &batch.label, batch.ops); }
        return true;
    }
    if drag_drop::edit_field(state, app, e, id, text) || standard::edit_field(state, app, e, id, text) { return true; }
    if id.starts_with("Input_InputEvent") && !event_editable(state, e) { return true; }
    if id == "Input_FieldCaretWidth" && !caret_width_editable(state, &app.world, e) { return true; }
    if (PADDING.contains(&id) || SOFTNESS.contains(&id)) && !axis_editable(state, &app.world, e, id) { return true; }
    if !valid_draft(id, text) {
        if !SOFTNESS.contains(&id) { state.canvas_controls.flash = Some((e, id.into(), std::time::Instant::now())); }
        return true;
    }
    if let Some((label, edit, movement)) = field_change(&app.world, e, id, text) {
        if id.starts_with("Input_InputEvent") {
            // A listener edit must not synchronize an unrelated child text draft.
            commit(state, app, "Edit Input Field Event", vec![edit_op(e, edit)]);
        } else {
            apply(state, app, e, label, edit, movement);
        }
    }
    true
}

fn field_change(world: &World, e: Entity, id: &str, text: &str) -> Option<(&'static str, Edit, Option<ScrollMove>)> {
    if let Some(i) = SOFTNESS.iter().position(|&key| key == id) {
        let mut mask = *world.get::<RectMask2D>(e)?;
        let value = softness_number(text)?;
        if mask.softness[i] == value { return None; }
        mask.softness[i] = value;
        return Some(("Edit Rect Mask 2D", Edit::RectMask2D(Some(mask)), None));
    }
    let float = || number(text).unwrap_or_default();
    let int = |max| text.trim().parse::<i64>().unwrap_or_default().clamp(0, max) as u32;
    if let Some(mut mask) = world.get::<RectMask2D>(e).copied() {
        let old = mask;
        if let Some(i) = PADDING.iter().position(|&key| key == id) { mask.padding[i] = (float().clamp(-10000.0, 10000.0) * 10.0).round() / 10.0; }
        if old != mask { return Some(("Edit Rect Mask 2D", Edit::RectMask2D(Some(mask)), None)); }
    }
    if let Some(mut scroll) = world.get::<ScrollRect>(e).copied() {
        let old = scroll;
        match id {
            "Input_ScrollSensitivity" => scroll.scroll_sensitivity = float().clamp(0.0, 500.0),
            "Input_ScrollDragThreshold" => scroll.drag_threshold_px = float().clamp(1.0, 64.0),
            "Input_ScrollElasticity" => scroll.elasticity = float().clamp(0.0, 2.0),
            "Input_ScrollDecelerationRate" => scroll.deceleration_rate = float().clamp(0.0, 1.0),
            _ => if let Some(i) = NORM.iter().position(|&key| key == id) {
                scroll.normalized_position[i] = number(text)?;
                return Some(("Edit Scroll Rect", Edit::ScrollRect(Some(scroll)), Some(ScrollMove::Axis(i))));
            },
        }
        if scroll != old { return Some(("Edit Scroll Rect", Edit::ScrollRect(Some(scroll)), None)); }
    }
    if let Some(mut input) = world.get::<UiInputField>(e).cloned() {
        let old = input.clone();
        match id {
            "Input_FieldInitialText" => input.text = normalized_text(&input, text),
            "Input_FieldCharLimit" => input.character_limit = int(4096),
            "Input_FieldBlinkInterval" => {
                let mut style = input.effective_edit_style();
                style.caret_blink_interval_ms = blink_interval(text)?;
                input.set_edit_style(style);
            }
            "Input_FieldCaretWidth" => {
                let mut style = input.effective_edit_style();
                style.caret_width = caret_width(text)?;
                input.set_edit_style(style);
            }
            _ => if let Some((_, part)) = event_field(&input, id) {
                let binding = if id.starts_with("Input_InputEventSubmit_") { &mut input.on_submit }
                    else if id.starts_with("Input_InputEventEndEdit_") { &mut input.on_end_edit } else { &mut input.on_value_changed };
                match binding { InputTextBinding::SyncText { target_name, prefix } => *if part == "Prefix" { prefix } else { target_name } = text.into(),
                    InputTextBinding::ScriptCallback { fn_name } => *fn_name = text.into(), InputTextBinding::None => {} }
            },
        }
        if input != old { return Some(("Edit Input Field", Edit::InputField(Some(input)), None)); }
    }
    None
}

pub(crate) fn is_descendant(world: &World, mut e: Entity, root: Entity) -> bool {
    for _ in 0..world.entities().len() {
        if e == root { return true; }
        let Some(parent) = world.get::<ParentEntity>(e) else { break; };
        e = parent.0;
    }
    false
}

pub(crate) fn slot_by_id(id: &str) -> Option<Slot> { SLOTS.iter().find(|(_, key, _, _)| *key == id).map(|s| s.0) }
pub(crate) fn validate(world: &World, e: Entity, slot: Slot, target: Entity) -> Result<(), &'static str> {
    if matches!(slot, Slot::ScrollbarHandle | Slot::ScrollbarScrollRect) {
        return slot.validate_target(world, e, target).map_err(|_| "Incompatible Scrollbar reference");
    }
    let root = canvas_ancestor(world, e).ok_or("Host has no Canvas")?;
    if canvas_ancestor(world, target) != Some(root) { return Err("Target is outside this Canvas"); }
    if matches!(slot, Slot::ScrollViewport | Slot::ScrollContent) && world.get::<RectTransform>(target).is_none() { return Err("Target has no RectTransform"); }
    if slot == Slot::ScrollViewport && let Some(content) = Slot::ScrollContent.binding(world, e).and_then(|b| b.resolve(world))
        && target != e && is_descendant(world, target, content) { return Err("Viewport would create a cycle with Content"); }
    if slot.validate_target(world, e, target).is_err() {
        return Err(match slot {
            Slot::ScrollViewport => "Viewport must be the host or a descendant",
            Slot::ScrollContent => "Content must be a strict descendant of effective Viewport",
            Slot::SliderFill | Slot::SliderHandle | Slot::ToggleGraphic => "Target must be a descendant with RectTransform",
            Slot::SliderTargetGraphic | Slot::ToggleTargetGraphic | Slot::DropdownCaptionImage => "Target must be a descendant with Image",
            Slot::DropdownCaptionText => "Target must be a descendant with Text",
            Slot::DropdownTargetGraphic => "Target must be the host or a descendant with Image",
            Slot::ToggleGroup => "Target must have Toggle Group",
            _ => "Target requires a UiText on the host or its descendant",
        });
    }
    let other = match slot { Slot::InputText => Some(Slot::InputPlaceholder), Slot::InputPlaceholder => Some(Slot::InputText), _ => None };
    if other.is_some_and(|other| other.resolve(world, e) == Ok(target)) { return Err("This text is bound to the other input slot"); }
    Ok(())
}
fn bind_op(owner: Entity, slot: Slot, target: Option<CanvasEntityTarget>) -> SceneOp {
    SceneOp::BindCanvasControl { owner: CanvasEntityTarget::Existing(owner), slot, target }
}
pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, hit: &str, target: Entity) -> bool {
    if drag_drop::drop_entity(state, app, hit, target) { return true; }
    if standard::drop_entity(state, app, hit, target) { return true; }
    let Some(slot) = slot_by_id(hit) else { return false };
    if let Some(owner) = state.inspected_entity() { bind(state, app, owner, slot, Some(target)); }
    true
}
fn bind(state: &mut EditorState, app: &mut App, e: Entity, slot: Slot, target: Option<Entity>) {
    if state.inspected_entities() != [e] || state.locked_entities.contains(&e.to_bits()) { return; }
    if let Some(target) = target && let Err(reason) = validate(&app.world, e, slot, target) { state.status_message = reason.into(); return; }
    let prev = slot.binding(&app.world, e);
    if prev.is_none() || prev == Some(me_scene::RuntimeCanvasEntityBinding::Unassigned) && target.is_none()
        || target.is_some() && prev.and_then(|v| v.target()) == target { return; }
    let mut ops = vec![bind_op(e, slot, target.map(CanvasEntityTarget::Existing))];
    if slot == Slot::InputText && let Some(input) = app.world.get::<UiInputField>(e) {
        let world = &app.world;
        ops.extend(clear_password_text_mirror(world, input));
        if let Some(target) = target {
            let update = if input.content_type == InputContentType::Password {
                clear_input_text_mirror(world, target, &input.text)
            } else {
                sync_input_text(world, target, input)
            };
            ops.extend(update);
        }
    }
    commit(state, app, "Updated Canvas binding", ops);
}

pub(crate) fn candidates(world: &World, owner: Entity, slot: Slot) -> Vec<Entity> {
    let mut entities = world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id())
        .filter(|&e| validate(world, owner, slot, e).is_ok()).collect::<Vec<_>>();
    entities.sort_by_key(|&e| crate::canvas_ops::order_key(world, e));
    entities
}
pub(crate) fn reparent_target(world: &World, owner: Entity) -> Option<(Entity, Entity)> {
    let view = Slot::ScrollViewport.resolve(world, owner).ok()?;
    let content = Slot::ScrollContent.binding(world, owner)?.resolve(world)?;
    (world.get::<RectTransform>(content).is_some() && !is_descendant(world, view, content)
        && !is_descendant(world, owner, content) && world.get::<me_scene::UiCanvas>(content).is_none()).then_some((view, content))
}

pub(crate) fn path(world: &World, mut e: Entity) -> String {
    let id = match me_scene::RuntimeCanvasEntityBinding::bind_in_world(world, e).status(world) {
        me_scene::CanvasEntityBinding::Entity(id) => id, _ => e.to_bits(),
    };
    let mut names = Vec::new();
    for _ in 0..world.entities().len() {
        names.push(world.get::<SceneName>(e).map_or("Object", |n| n.0.as_str()));
        let Some(parent) = world.get::<ParentEntity>(e) else { break; };
        e = parent.0;
    }
    names.reverse();
    format!("{} #{id}", names.join("/"))
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    if let Some(kind) = Control::from_menu(id) {
        return Some(menu::entries(state, app, kind));
    }
    if state.inspected_entity().is_some_and(|e| state.locked_entities.contains(&e.to_bits()))
        && (ENUMS.iter().any(|(key, _)| *key == id) || SLOTS.iter().any(|slot| slot.2 == id))
    {
        return Some(vec![item_ex("CanvasControlPickerLocked", None, "GameObject is locked", "", false, false)]);
    }
    if let Some((_, labels)) = ENUMS.iter().find(|(key, _)| *key == id) {
        let current = selection::choice(state, app, id);
        return Some(labels.iter().enumerate().map(|(i, label)| item_ex(format!("CanvasControlPick_{id}_{i}"), None, *label, "", true, current == Some(i))).collect());
    }
    let slot = SLOTS.iter().find(|(_, _, pick, _)| *pick == id)?.0;
    let owner = state.inspected_entity()?;
    let page = state.canvas_picker_page;
    let list = candidates(&app.world, owner, slot);
    let mut out = list.iter().skip(page * 12).take(12).map(|&e| item(format!("CanvasControlPick_{id}_{}", e.to_bits()), None, path(&app.world, e), "")).collect::<Vec<_>>();
    if out.is_empty() { out.push(item_ex("CanvasControlNoTargets", None, "No valid targets", "", false, false)); }
    if page > 0 { out.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    if list.len() > (page + 1) * 12 { out.push(item("CanvasPickerNext", None, "Next", "")); }
    Some(out)
}

mod command;
mod drag;
pub(crate) mod menu;
pub(crate) mod selection;
pub(crate) use command::{first_content, handle, inspector_key};
pub(crate) use drag::{FieldDrag, ScalarDrag, cancel_range_previews, cancel_scalar_preview};

pub(crate) fn issue(error: CanvasBindingError) -> String {
    match error { CanvasBindingError::Missing(id) => format!("! Missing (Entity #{id})"), CanvasBindingError::Unassigned => "Unassigned".into(), _ => "Invalid binding".into() }
}

pub(crate) fn axis_editable(state: &EditorState, world: &World, e: Entity, id: &str) -> bool {
    if drag_drop::is_field(id) { return state.inspected_entity() == Some(e) && drag_drop::editable(state, e); }
    if id == "Input_FieldCaretWidth" { return caret_width_editable(state, world, e); }
    if let Some(i) = NORM.iter().position(|&field| field == id) {
        return !state.is_paused && (!state.is_playing || state.inspected_entities() == [e])
            && !state.canvas_fields_folded.contains(Control::Scroll.fold_id()) && scroll::blocked(state, world)[i].is_none();
    }
    if state.inspected_entities().len() > 1 {
        return selection::field_kind(id).is_some_and(|kind| selection::editable(state, world, kind) && !state.canvas_fields_folded.contains(kind.fold_id()))
            && (!id.starts_with("Input_InputEvent") || event_editable(state, e) && state.inspected_entities().iter().all(|&target| world.get::<UiInputField>(target).and_then(|input| event_field(input, id)).is_some()));
    }
    if id.starts_with("Input_InputEvent") { return event_editable(state, e); }
    if PADDING.contains(&id) || SOFTNESS.contains(&id) {
        return (!state.is_playing || PADDING.contains(&id)) && can_adjust(state, e, Control::Mask) && world.get::<RectMask2D>(e).is_some();
    }
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&e.to_bits())
}

pub(crate) fn softness_draft(state: &EditorState) -> Option<&str> {
    state.numeric_field.as_deref().filter(|id| state.focused_input == FocusedInput::InspectorCanvas && SOFTNESS.contains(id))
}

pub(crate) fn cancel_softness_draft(state: &mut EditorState) -> bool {
    if softness_draft(state).is_none() { return false; }
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.numeric_draft.clear();
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    true
}

pub(crate) fn start_field(state: &mut EditorState, app: &App, e: Entity, id: &str) {
    if standard::selection::begin(state, app, id) { return; }
    if axis_editable(state, &app.world, e, id) && let Some(value) = value(&app.world, e, id) {
        let multi = state.inspected_entities().len() > 1;
        if !multi && id == crate::inspector_2d::text_edit::INITIAL {
            if crate::inspector_2d_actions::object_locked(state, &app.world, e) { return; }
            let Some(input) = app.world.get::<UiInputField>(e) else { return };
            crate::inspector_2d::text_edit::begin(state, e, &value, Some(text_options(input)));
        }
        state.focus_panel = FocusPanel::Inspector;
        state.focused_input = FocusedInput::InspectorCanvas;
        state.numeric_field = Some(id.into());
        state.numeric_draft = if multi { selection::stored(state, app, id) } else { value };
        state.canvas_replace_draft = multi || step(id).is_some() || standard::copy_on_input(id) || drag_drop::is_field(id);
    }
}

#[cfg(test)]
mod tests;
