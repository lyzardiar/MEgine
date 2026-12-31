//! Authoring controls for Canvas Safe Area and Tooltip Trigger.

use crate::canvas_ops::{self, edit_op};
use crate::insp_widgets::{self, component_header_checkable, picker_field, section_body};
use crate::inspector_canvas_control_actions::commit;
use crate::inspector_canvas_controls::Form;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{RectTransform, SceneOp, TooltipAnchorMode, TooltipPlacementSide, TransactionBatch, UiCanvas, UiSafeArea, UiTooltipTrigger};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawnParent as Parent};
use me_ui::{UiNodeId, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) const CREATE: &str = "Menu_CreateUiSafeArea";
const SAFE: &str = "Add2D_SafeArea";
const TOOLTIP: &str = "Add2D_TooltipTrigger";
const FOLD_SAFE: &str = "Fold_UiSafeArea";
const FOLD_TOOLTIP: &str = "Fold_UiTooltipTrigger";
const ENABLE_SAFE: &str = "Chk_SafeAreaEnabled";
const ENABLE_TOOLTIP: &str = "Chk_TooltipEnabled";
const DELAY_OVERRIDE: &str = "Chk_TooltipCustomDelay";
const FOLLOW: &str = "Chk_TooltipFollowCursor";
const DISABLED: &str = "Chk_TooltipShowDisabled";
const SIDES: [(&str, &str); 4] = [("Chk_SafeAreaLeft", "Left"), ("Chk_SafeAreaRight", "Right"), ("Chk_SafeAreaTop", "Top"), ("Chk_SafeAreaBottom", "Bottom")];
const TEXT: &str = "Input_TooltipText";
const WIDTH: &str = "Input_TooltipWidth";
const DELAY: &str = "Input_TooltipDelayMs";
const X: &str = "Input_TooltipOffsetX";
const Y: &str = "Input_TooltipOffsetY";
const ANCHOR: &str = "Pick_TooltipAnchorMode";
const SIDE: &str = "Pick_TooltipPreferredSide";
const SAFE_MENU: &str = "Menu_SafeArea";
const TOOLTIP_MENU: &str = "Menu_TooltipTrigger";
const SAFE_RESET: &str = "Reset2D_SafeArea";
const SAFE_REMOVE: &str = "Remove2D_SafeArea";
const TOOLTIP_RESET: &str = "Reset2D_TooltipTrigger";
const TOOLTIP_REMOVE: &str = "Remove2D_TooltipTrigger";
const ANCHORS: [&str; 2] = ["Cursor Offset", "Target Edge"];
const PLACEMENTS: [&str; 4] = ["Bottom", "Top", "Right", "Left"];

fn editable(state: &EditorState, world: &World, entity: Entity) -> bool {
    !state.is_playing && !crate::inspector_2d_actions::object_locked(state, world, entity) && world.get_entity(entity).is_ok()
}

fn add_reason(state: &EditorState, world: &World, owner: Option<Entity>, safe: bool) -> &'static str {
    let Some(entity) = owner else { return "Select a UI element"; };
    if !editable(state, world, entity) { return "Read-only"; }
    if world.get::<UiCanvas>(entity).is_some() { return "Attach to a child UI element"; }
    if if safe { world.get::<UiSafeArea>(entity).is_some() } else { world.get::<UiTooltipTrigger>(entity).is_some() } { return "Already added"; }
    ""
}

pub(crate) fn add_entries(state: &EditorState, world: &World, owner: Option<Entity>, enabled: bool) -> [MenuEntry; 2] {
    [(true, SAFE, "Safe Area", ic::MAXIMIZE_2), (false, TOOLTIP, "Tooltip Trigger", ic::INFO)].map(|(safe, id, title, icon)| {
        let reason = add_reason(state, world, owner, safe);
        item_ex(id, Some(icon), title, reason, enabled && reason.is_empty(), false)
    })
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, e: Entity) {
    let safe = app.world.get::<UiSafeArea>(e);
    let tooltip = app.world.get::<UiTooltipTrigger>(e);
    let editable = editable(state, &app.world, e);
    let width = insp_widgets::inspector_available_width(tree, parent);
    let width = if width.is_finite() { width } else { 300.0 };
    for (on, fold, toggle, title, icon, menu) in [
        (safe.map(|value| value.enabled), FOLD_SAFE, ENABLE_SAFE, "Safe Area", ic::MAXIMIZE_2, SAFE_MENU),
        (tooltip.map(|value| value.enabled), FOLD_TOOLTIP, ENABLE_TOOLTIP, "Tooltip Trigger", ic::INFO, TOOLTIP_MENU),
    ] {
        let Some(on) = on else { continue; };
        let open = !state.canvas_fields_folded.contains(fold);
        let check = component_header_checkable(tree, state, parent, fold, toggle, on, Some((icon, pk::IC_CANVAS)), title, open, if editable { menu } else { "" });
        if !editable { tree.get_mut(check).unwrap().kind = WidgetKind::Panel; }
        if !open { continue; }
        let body = section_body(tree, &format!("{fold}::Body"));
        tree.add_child(parent, body);
        insp_widgets::compact_inspector_section(tree, body, width);
        let mut form = Form { tree, app, state, e, body, width };
        if fold == FOLD_SAFE {
            let value = safe.unwrap();
            for ((id, label), checked) in SIDES.into_iter().zip([value.apply_left, value.apply_right, value.apply_top, value.apply_bottom]) {
                check_row(&mut form, id, label, checked);
            }
        } else {
            let value = tooltip.unwrap();
            form.field(TEXT, "Text");
            check_row(&mut form, DELAY_OVERRIDE, "Custom Delay", value.delay_ms.is_some());
            if value.delay_ms.is_some() { form.field(DELAY, "Delay (ms)"); }
            else { form.caption("TooltipInheritedDelay", "500 ms", pk::MUTED); }
            pick_row(&mut form, ANCHOR, "Anchor Mode", ANCHORS[value.anchor_mode as usize]);
            if value.anchor_mode == TooltipAnchorMode::CursorOffset {
                form.field(X, "Offset X");
                form.field(Y, "Offset Y");
                check_row(&mut form, FOLLOW, "Follow Cursor", value.follow_cursor);
            } else {
                pick_row(&mut form, SIDE, "Preferred Side", PLACEMENTS[value.preferred_side as usize]);
                form.field(X, "Edge Gap");
            }
            form.field(WIDTH, "Max Width");
            check_row(&mut form, DISABLED, "Show When Disabled", value.show_when_disabled);
        }
        if !editable { read_only(form.tree, body); }
    }
}

fn read_only(tree: &mut UiTree, id: UiNodeId) {
    let Some(node) = tree.get_mut(id) else { return; };
    if matches!(node.kind, WidgetKind::Button { .. }) { node.kind = WidgetKind::Panel; }
    for child in node.children.clone() { read_only(tree, child); }
}

fn check_row(form: &mut Form<'_>, id: &str, label: &str, checked: bool) {
    let row = form.row(id, label, 24.0, false);
    form.check(row, id, "", checked);
}

fn pick_row(form: &mut Form<'_>, id: &str, label: &str, value: &str) {
    let row = form.row(id, label, 24.0, form.narrow());
    let open = form.state.open_menu == OpenMenu::CanvasPicker && form.state.canvas_picker.as_deref() == Some(id);
    let picker = picker_field(form.tree, form.state, id, None, value, open);
    form.tree.add_child(row, picker);
}

fn component(safe: bool, remove: bool) -> Edit {
    if safe { Edit::SafeArea((!remove).then(UiSafeArea::default)) } else { Edit::Tooltip((!remove).then(UiTooltipTrigger::default)) }
}

pub(crate) fn menu_entries(state: &EditorState, app: &App, id: &str) -> Option<Vec<MenuEntry>> {
    let entity = state.inspected_entity()?;
    let safe = || app.world.get::<UiSafeArea>(entity);
    let tooltip = || app.world.get::<UiTooltipTrigger>(entity);
    let can_edit = editable(state, &app.world, entity);
    let choice = |values: &[&str], current: usize| values.iter().enumerate().map(|(index, &value)| item_ex(
        &format!("CanvasOverlayChoice_{id}_{index}"), None, value, "", can_edit, index == current,
    )).collect();
    let context = |reset, remove, changed| vec![item_ex(reset, None, "Reset", "", can_edit && changed, false), item_ex(remove, None, "Remove Component", "", can_edit, false)];
    Some(match id {
        ANCHOR => choice(&ANCHORS, tooltip()?.anchor_mode as usize),
        SIDE => choice(&PLACEMENTS, tooltip()?.preferred_side as usize),
        SAFE_MENU => context(SAFE_RESET, SAFE_REMOVE, *safe()? != UiSafeArea::default()),
        TOOLTIP_MENU => context(TOOLTIP_RESET, TOOLTIP_REMOVE, *tooltip()? != UiTooltipTrigger::default()),
        _ => return None,
    })
}

pub(crate) fn is_check(id: &str) -> bool {
    matches!(id, ENABLE_SAFE | ENABLE_TOOLTIP | DELAY_OVERRIDE | FOLLOW | DISABLED) || SIDES.iter().any(|&(name, _)| name == id)
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if matches!(id, FOLD_SAFE | FOLD_TOOLTIP) {
        let fold = if id == FOLD_SAFE { FOLD_SAFE } else { FOLD_TOOLTIP };
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if id == CREATE {
        if !state.is_playing { create(state, app); }
        return true;
    }
    if matches!(id, SAFE | TOOLTIP) {
        let owner = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
        state.close_menus();
        let safe = id == SAFE;
        if let Some(entity) = owner.filter(|_| add_reason(state, &app.world, owner, safe).is_empty()) {
            let label = if safe { "Add Safe Area" } else { "Add Tooltip Trigger" };
            let mut ops = Vec::new();
            if safe && app.world.get::<RectTransform>(entity).is_none() { ops.push(edit_op(entity, Edit::Rect(Some(canvas_ops::stretch_rect())))); }
            ops.push(edit_op(entity, component(safe, false)));
            commit(state, app, label, ops);
            state.set_rect_tool(true);
        }
        return true;
    }
    let reset_or_remove = matches!(id, SAFE_RESET | SAFE_REMOVE | TOOLTIP_RESET | TOOLTIP_REMOVE);
    let menu = matches!(id, ANCHOR | SIDE | SAFE_MENU | TOOLTIP_MENU);
    let choice = id.strip_prefix("CanvasOverlayChoice_").and_then(|value| value.rsplit_once('_'));
    if !is_check(id) && !reset_or_remove && !menu && choice.is_none() { return false; }
    let Some(entity) = state.inspected_entity().filter(|&e| editable(state, &app.world, e)) else { return true; };
    if menu {
        if menu_entries(state, app, id).is_some() {
            state.canvas_picker = Some(id.into());
            state.canvas_picker_page = 0;
            state.open_menu = OpenMenu::CanvasPicker;
        }
    } else if reset_or_remove {
        let safe = matches!(id, SAFE_RESET | SAFE_REMOVE);
        let expected = if safe { SAFE_MENU } else { TOOLTIP_MENU };
        if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(expected) && menu_entries(state, app, expected).is_some() {
            let remove = matches!(id, SAFE_REMOVE | TOOLTIP_REMOVE);
            commit(state, app, if remove { "Remove Canvas Component" } else { "Reset Canvas Component" }, vec![edit_op(entity, component(safe, remove))]);
        }
        state.close_menus();
    } else if let Some((picker, index)) = choice {
        if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(picker) {
            edit_tooltip(state, app, entity, |value| {
                match (picker, index) {
                    (ANCHOR, "0") => value.anchor_mode = TooltipAnchorMode::CursorOffset,
                    (ANCHOR, "1") => value.anchor_mode = TooltipAnchorMode::TargetEdge,
                    (SIDE, "0") => value.preferred_side = TooltipPlacementSide::Bottom,
                    (SIDE, "1") => value.preferred_side = TooltipPlacementSide::Top,
                    (SIDE, "2") => value.preferred_side = TooltipPlacementSide::Right,
                    (SIDE, "3") => value.preferred_side = TooltipPlacementSide::Left,
                    _ => {}
                }
            });
            state.close_menus();
        }
    } else if let Some(mut value) = app.world.get::<UiSafeArea>(entity).copied()
        && let Some(flag) = match id {
            ENABLE_SAFE => Some(&mut value.enabled), "Chk_SafeAreaLeft" => Some(&mut value.apply_left),
            "Chk_SafeAreaRight" => Some(&mut value.apply_right), "Chk_SafeAreaTop" => Some(&mut value.apply_top),
            "Chk_SafeAreaBottom" => Some(&mut value.apply_bottom), _ => None,
        }
    {
        *flag = !*flag;
        commit(state, app, "Edit Safe Area", vec![edit_op(entity, Edit::SafeArea(Some(value)))]);
    } else {
        edit_tooltip(state, app, entity, |value| match id {
            ENABLE_TOOLTIP => value.enabled = !value.enabled,
            FOLLOW => value.follow_cursor = !value.follow_cursor,
            DISABLED => value.show_when_disabled = !value.show_when_disabled,
            DELAY_OVERRIDE => value.delay_ms = value.delay_ms.is_none().then_some(me_scene::DEFAULT_TOOLTIP_DELAY_MS),
            _ => {}
        });
    }
    true
}

fn create(state: &mut EditorState, app: &mut App) {
    let world = &app.world;
    let selected = state.selected.filter(|&e| editable(state, world, e) && (world.get::<UiCanvas>(e).is_some() || world.get::<RectTransform>(e).is_some()));
    let parent = selected.filter(|&e| canvas_ops::canvas_ancestor(world, e).is_some()).or_else(|| canvas_ops::active_canvas(app).filter(|&e| editable(state, world, e)));
    let mut records = Vec::new();
    let binding = parent.map_or_else(|| { records.push(canvas_ops::root_canvas(world)); Parent::Earlier(0) }, Parent::Existing);
    let mut area = canvas_ops::control_node("SafeArea", binding, canvas_ops::stretch_rect(), vec![component(true, false)]);
    area.sibling_index = canvas_ops::next_sibling(world, parent);
    records.push(area);
    if let Some(entities) = state.commit_tx(app, TransactionBatch { label: "Create Safe Area".into(), ops: vec![SceneOp::SpawnCanvas(records)] })
        && let Some(&entity) = entities.last()
    {
        if let Some(canvas) = canvas_ops::canvas_ancestor(&app.world, entity) { state.collapsed_nodes.remove(&canvas.to_bits()); }
        state.select_entity(Some(entity), app);
        state.set_rect_tool(true);
    }
}

pub(crate) fn is_field(id: &str) -> bool { matches!(id, TEXT | WIDTH | DELAY | X | Y) }

pub(crate) fn valid_draft(id: &str, value: &str) -> bool {
    match id {
        TEXT => true,
        DELAY => value.trim().parse::<u32>().is_ok(),
        _ => value.trim().parse::<f32>().is_ok_and(f32::is_finite),
    }
}

pub(crate) fn value(world: &World, entity: Entity, id: &str) -> Option<String> {
    let value = world.get::<UiTooltipTrigger>(entity)?;
    Some(match id {
        TEXT => value.text.clone(), WIDTH => value.width().to_string(), DELAY => value.delay_ms().to_string(),
        X => value.offset()[0].to_string(), Y => value.offset()[1].to_string(), _ => return None,
    })
}

pub(crate) fn edit_field(state: &mut EditorState, app: &mut App, entity: Entity, id: &str, text: &str) {
    if !editable(state, &app.world, entity) || !valid_draft(id, text) { return; }
    edit_tooltip(state, app, entity, |value| match id {
        TEXT => value.text = text.into(),
        DELAY if value.delay_ms.is_some() => value.delay_ms = text.trim().parse().ok(),
        WIDTH => value.max_width = text.trim().parse().unwrap(),
        X => value.offset[0] = text.trim().parse().unwrap(),
        Y if value.anchor_mode == TooltipAnchorMode::CursorOffset => value.offset[1] = text.trim().parse().unwrap(),
        _ => {}
    });
}

fn edit_tooltip(state: &mut EditorState, app: &mut App, entity: Entity, update: impl FnOnce(&mut UiTooltipTrigger)) {
    let Some(old) = app.world.get::<UiTooltipTrigger>(entity) else { return; };
    let mut value = old.clone();
    update(&mut value);
    value.normalize();
    if value != *old { commit(state, app, "Edit Tooltip Trigger", vec![edit_op(entity, Edit::Tooltip(Some(value)))]); }
}
