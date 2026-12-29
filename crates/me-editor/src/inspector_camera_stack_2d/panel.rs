//! Inspector layout, shared-plan status and drag feedback.

use super::*;
use crate::{canvas_binding_ui::wrapped_label, kit, theme_ext::pk};
use me_render::CameraStackRole2D;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiRect, UiStyle, WidgetKind, icons::lucide as ic};

const CONTROL: f32 = 24.0;

pub(super) fn summary(mask: u32) -> String {
    match mask {
        0 => "Nothing".into(),
        u32::MAX => "Everything".into(),
        mask => format!("{} / 32 layers", mask.count_ones()),
    }
}

pub(super) fn button(tree: &mut UiTree, state: &EditorState, id: &str, label: &str, glyph: Option<char>, width: f32, enabled: bool) -> UiNodeId {
    let focused = enabled && state.focus_panel == FocusPanel::Inspector && state.camera_stack.focus.as_deref() == Some(id);
    let color = if enabled { pk::TEXT } else { pk::MUTED };
    let node = if width == CONTROL && let Some(glyph) = glyph {
        kit::icon_btn(tree, state, id, glyph, width, 14.0, focused, color)
    } else {
        kit::text_btn(tree, state, id, glyph, label, false, CONTROL, true, focused, color)
    };
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { width: Some(width), border_width: if focused { 1.5 } else { style.border_width },
        border_color: if focused { pk::PINK } else { style.border_color }, fill_color: if enabled { style.fill_color } else { pk::CLEAR }, ..style });
    if enabled { state.camera_stack.order.borrow_mut().push(id.into()); }
    else { tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
    node
}

fn status(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, glyph: char, color: [f32; 4], width: f32) {
    let line = tree.spawn(format!("{id}::status"), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, gap: 4.0, align_items: Some(Align::Start), ..Default::default()
    });
    let icon = kit::icon(tree, format!("{id}::ic"), glyph, 12.0, color);
    tree.add_child(line, icon);
    let text = tree.spawn(format!("{id}::text"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, ..Default::default() });
    wrapped_label(tree, text, &format!("{id}::label"), label, color, (width - 18.0).max(1.0));
    tree.add_child(line, text);
    tree.add_child(parent, line);
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, base: Entity, outer_width: f32) {
    let world = &app.world;
    let stack = world.get::<CameraStack2D>(base);
    if stack.is_none() && world.get::<Camera3D>(base).is_none() { return; }
    *state.camera_stack.layout_stack.borrow_mut() = Some((base, stack.cloned()));
    let width = (outer_width - 16.0).max(1.0);
    let section = tree.spawn("CameraStack2D_Section", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(outer_width), padding: 8.0, gap: 4.0, flex_shrink: 0.0, corner_radius: 0.0,
        fill_color: crate::inspector_style::SURFACE, ..Default::default()
    });
    tree.add_child(parent, section);

    let editable = edit_allowed(state, base);
    let read_only_session = state.is_playing || state.is_paused || state.code.debugger.paused.is_some();
    let Some(stack) = stack else {
        let can_add = add_allowed(state, app, base);
        let add = button(tree, state, ADD, "Add Camera Stack 2D", Some(ic::PLUS), width, can_add);
        tree.add_child(section, add);
        if read_only_session { readonly(tree, section, state, width); }
        else if !can_add {
            status(tree, section, "CameraStack2D_AddStatus", if editable { "Requires an orthographic camera" } else { "Selection locked" }, ic::CIRCLE_HELP, pk::MUTED, width);
        }
        return;
    };
    let label = if stack.enabled { "Camera Stack 2D · Enabled" } else { "Camera Stack 2D · Disabled" };
    let enabled = button(tree, state, ENABLED, label, Some(if stack.enabled { ic::CHECK } else { ic::VIDEO }), width, editable);
    tree.add_child(section, enabled);
    if read_only_session { readonly(tree, section, state, width); }

    let game = plan(app);
    let base_issue = game.and_then(|plan| plan.diagnostics().iter().find(|diag| diag.base.entity == base && diag.slot.is_none())).map(|diag| diag.issue)
        .or_else(|| camera_issue(world, base));
    let active = game.is_some_and(|plan| plan.members().iter().any(|member| member.role == CameraStackRole2D::Base && member.entity() == Some(base)));
    let (base_text, glyph, color) = match (stack.enabled, base_issue, active) {
        (false, _, _) => ("Disabled".into(), ic::EYE_OFF, pk::MUTED),
        (_, Some(issue @ (Issue::PixelPerfect | Issue::ThreeDimensionalContent)), _) => (format!("Stack paused · {}", reason(issue)), ic::TRIANGLE_ALERT, pk::WARN),
        (_, Some(issue), _) => (format!("Skipped · {}", reason(issue)), ic::TRIANGLE_ALERT, pk::WARN),
        (_, None, true) => ("Active Base".into(), ic::CHECK, pk::TEXT),
        _ => ("Ready · Game target unavailable".into(), ic::CIRCLE_HELP, pk::MUTED),
    };
    status(tree, section, "CameraStack2D_BaseStatus", &base_text, glyph, color, width);
    if let Some(winner) = winner(app, base) {
        let target = name(world, winner.entity);
        let stable = winner.stable_id.unwrap_or_else(|| stable_id(world, winner.entity));
        status(tree, section, "CameraStack2D_Winner", &format!("Winner · {target} (#{stable})"), ic::VIDEO, pk::TEXT, width);
        let locate = button(tree, state, WINNER, "Locate winner", Some(ic::CROSSHAIR), width, world.get_entity(winner.entity).is_ok());
        tree.add_child(section, locate);
    }
    let mask = button(tree, state, MASK_BASE, &format!("Culling Mask · {}", summary(stack.base_layer_mask)), None, width, editable);
    tree.add_child(section, mask);

    let rows = tree.spawn(ROWS, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 4.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(section, rows);
    if stack.overlays.is_empty() {
        let label = kit::text(tree, "CameraStack2D_Empty", "No overlays", 11.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(rows, label);
    }
    let mut seen = std::collections::HashMap::new();
    for (index, row) in stack.overlays.iter().enumerate() {
        let target = live(world, row.camera);
        let duplicate = id_of(row.camera).and_then(|id| match seen.entry(id) {
            std::collections::hash_map::Entry::Occupied(entry) => Some(*entry.get()),
            std::collections::hash_map::Entry::Vacant(entry) => { entry.insert(index + 1); None }
        });
        let declared = game.and_then(|plan| plan.diagnostics().iter().find(|diag| diag.base.entity == base && diag.slot == Some(index) && diag.reference == row.camera)).map(|diag| diag.issue);
        let row_issue = declared.or_else(|| {
            if duplicate.is_some() { Some(Issue::DuplicateReference) }
            else { target.map_or(Some(Issue::MissingReference), |target| issue(world, base, target)) }
        });
        let presented = active && target.is_some_and(|target| game.is_some_and(|plan| plan.member_index(target).is_some()));
        let dragging = state.camera_stack.drag.borrow().as_ref().is_some_and(|drag| drag.base == base && drag.moved && drag.from == index);
        overlay(tree, state, rows, row, index, stack.overlays.len(), target.map(|entity| name(world, entity)), row_issue, duplicate, presented, dragging, editable, width);
    }
    let add = button(tree, state, ADD_OVERLAY, "Add Overlay", Some(ic::PLUS), width, editable);
    tree.add_child(section, add);
    let dependency = rig_dependency(world, base);
    let remove = button(tree, state, &format!("{REMOVE_STACK}{}", base.to_bits()), "Remove Camera Stack 2D", Some(ic::TRASH_2), width, editable && dependency.is_none());
    tree.add_child(section, remove);
    if let Some(reason) = dependency { status(tree, section, "CameraStack2D_RigDependency", reason, ic::CIRCLE_HELP, pk::MUTED, width); }
}

fn readonly(tree: &mut UiTree, section: UiNodeId, state: &EditorState, width: f32) {
    let paused = state.is_paused || state.code.debugger.paused.is_some();
    status(tree, section, "CameraStack2D_ReadOnly", if paused { "Read only · Paused" } else { "Read only · Play" }, ic::LOCK, pk::MUTED, width);
}

fn overlay(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, row: &CameraStackOverlay2D, index: usize, len: usize,
    target: Option<&str>, issue: Option<Issue>, duplicate: Option<usize>, presented: bool, dragging: bool, editable: bool, width: f32)
{
    let card = tree.spawn(format!("{ROW}{index}"), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, gap: 4.0, flex_shrink: 0.0, fill_color: if dragging { pk::HOVER } else { pk::CLEAR },
        border_width: f32::from(dragging), border_color: pk::PINK, ..Default::default()
    });
    let top = kit::row(tree, format!("{ROW}{index}::top"), CONTROL, 4.0, [0.0; 2]);
    let wide = width >= 352.0;
    let mask_width = if wide { 158.0 } else { width };
    let id_width = id_of(row.camera).map_or(0.0, |id| kit::measure(&format!("#{id}"), 10.0, FontKind::Sans) + 8.0);
    let number = format!("#{}", index + 1);
    let number_width = kit::measure(&number, 11.0, FontKind::Sans) + 4.0;
    let handle = button(tree, state, &format!("{DRAG}{index}"), "", Some(ic::MORE_VERTICAL), CONTROL, editable);
    tree.add_child(top, handle);
    let order = kit::text(tree, format!("{ROW}{index}::number"), &number, 11.0, pk::MUTED, FontKind::Sans, Some(number_width));
    tree.add_child(top, order);
    let title_width = (width - CONTROL - number_width - if wide { mask_width + 12.0 } else { 8.0 }).max(1.0);
    let id = format!("{REF}{index}");
    let reference = tree.spawn(id.clone(), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, width: Some(title_width), height: Some(CONTROL), align_items: Some(Align::Center), gap: 2.0,
        border_width: if state.camera_stack.focus.as_deref() == Some(id.as_str()) { 1.5 } else { 0.0 }, border_color: pk::PINK, ..Default::default()
    });
    state.camera_stack.order.borrow_mut().push(id.clone());
    let label = kit::text_grow(tree, format!("{id}::name"), target.unwrap_or("Missing"), 11.0, if target.is_some() { pk::TEXT } else { pk::WARN }, FontKind::Sans);
    tree.add_child(reference, label);
    if let Some(stable) = id_of(row.camera) {
        let label = kit::text(tree, format!("{id}::stable"), &format!("#{stable}"), 10.0, pk::MUTED, FontKind::Sans, Some(id_width.min(title_width)));
        tree.add_child(reference, label);
    }
    tree.add_child(top, reference);
    let mask = button(tree, state, &format!("{MASK}{index}"), &format!("Culling Mask · {}", summary(row.layer_mask)), None, mask_width, editable);
    if wide { tree.add_child(top, mask); }
    tree.add_child(card, top);
    if !wide { tree.add_child(card, mask); }
    let actions = kit::row(tree, format!("{ROW}{index}::actions"), CONTROL, 4.0, [0.0; 2]);
    for (prefix, glyph, enabled) in [
        (UP, ic::CHEVRON_UP, editable && index > 0), (DOWN, ic::CHEVRON_DOWN, editable && index + 1 < len),
        (LOCATE, ic::CROSSHAIR, target.is_some()), (REPLACE, ic::REFRESH_CW, editable), (REMOVE, ic::TRASH_2, editable),
    ] {
        let node = button(tree, state, &format!("{prefix}{index}"), "", Some(glyph), CONTROL, enabled);
        tree.add_child(actions, node);
    }
    tree.add_child(card, actions);
    let (label, glyph, color) = match issue {
        Some(Issue::DuplicateReference) if duplicate.is_some() => (format!("Skipped · Duplicate · first row {}", duplicate.unwrap()), ic::TRIANGLE_ALERT, pk::WARN),
        Some(issue) => (format!("Skipped · {}", reason(issue)), ic::TRIANGLE_ALERT, pk::WARN),
        None if presented => ("Presented".into(), ic::CHECK, pk::TEXT),
        None => ("Ready".into(), ic::CHECK, pk::MUTED),
    };
    status(tree, card, &format!("CameraStack2D_RowStatus_{index}"), &label, glyph, color, width);
    tree.add_child(parent, card);
}

pub(crate) fn shift_scroll(tree: &mut UiTree, state: &EditorState, delta: f32, body: UiRect) -> bool {
    let Some((id, node)) = tree.iter().find(|(_, node)| node.name == "InspectorContent") else { return false; };
    let old = (body.y - node.computed_rect.y).max(0.0);
    let new = (old + delta).clamp(0.0, (node.computed_rect.height - body.height + 16.0).max(0.0));
    if (old - new).abs() < 0.5 { return false; }
    let style = node.style;
    state.prefab_ui.reveal_scroll.set(None);
    state.script_ui.reveal_scroll.set(Some(new));
    tree.set_style(id, UiStyle { absolute_pos: Some([0.0, -new]), ..style });
    true
}

pub(crate) fn reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    let Some(body) = find_rect(tree, "InspectorBody") else { return false; };
    if let Some(id) = state.camera_stack.reveal.take() && let Some(field) = find_rect(tree, &id) {
        let delta = if field.y < body.y { field.y - body.y } else { (field.y + field.height - body.y - body.height).max(0.0) };
        return shift_scroll(tree, state, delta, body);
    }
    let mut active = state.camera_stack.drag.borrow_mut();
    let Some(drag) = active.as_mut().filter(|drag| drag.moved) else { return false; };
    let [x, y] = drag.cursor;
    let bottom = body.y + body.height;
    if !body.contains(x, y) || find_rect(tree, ROWS).is_none_or(|list| !list.contains(x, y)) { return false; }
    let direction = if y < body.y + CONTROL { -1.0 } else if y > bottom - CONTROL { 1.0 } else { 0.0 };
    let elapsed = drag.scrolled_at.elapsed().as_secs_f32().min(0.08);
    drag.scrolled_at = Instant::now();
    shift_scroll(tree, state, direction * 440.0 * elapsed, body)
}

pub(crate) fn decorate(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, size: [f32; 2]) -> bool {
    if let Some(drag) = state.camera_stack.drag.borrow().as_ref().filter(|drag| drag.moved) {
        if !edit_allowed(state, drag.base) || app.world.get::<CameraStack2D>(drag.base) != Some(&drag.before) { return false; }
        let Some((_, list, y)) = drop_target(tree, drag) else { return false; };
        let Some(body) = find_rect(tree, "InspectorBody") else { return false; };
        let line = tree.spawn("CameraStack2D_InsertLine", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([list.x, y.clamp(body.y, (body.y + body.height - 2.0).max(body.y))]), width: Some(list.width), height: Some(2.0),
            overlay: true, hit_test_transparent: true, corner_radius: 0.0, fill_color: pk::PINK, ..Default::default()
        });
        tree.add_child(root, line);
        return true;
    }
    if state.open_menu != OpenMenu::None { return false; }
    let Some(base) = state.inspected_entity() else { return false; };
    let Some(stack) = app.world.get::<CameraStack2D>(base) else { return false; };
    let tooltip = |id: &str| {
        if let Some(index) = index(id, REF) {
            let row = stack.overlays.get(index)?;
            let title = live(&app.world, row.camera).map_or("Missing", |entity| name(&app.world, entity));
            return Some(id_of(row.camera).map_or_else(|| title.into(), |stable| format!("{title} (#{stable})")));
        }
        [(UP, "Move Up"), (DOWN, "Move Down"), (LOCATE, "Locate"), (REPLACE, "Replace"), (REMOVE, "Remove"), (DRAG, "Drag to reorder")]
            .into_iter().find_map(|(prefix, label)| index(id, prefix).map(|row| {
                if prefix == LOCATE && stack.overlays.get(row).is_some_and(|row| live(&app.world, row.camera).is_none()) { "Locate · Target deleted".into() } else { label.into() }
            }))
    };
    let hovering = tooltip(&state.hovered).map(|text| (state.hovered.as_str(), text));
    let Some((id, text)) = hovering.or_else(|| {
        let id = state.camera_stack.focus.as_deref().filter(|_| state.focus_panel == FocusPanel::Inspector)?;
        tooltip(id).map(|text| (id, text))
    }) else { return false; };
    let Some(anchor) = find_rect(tree, id) else { return false; };
    if find_rect(tree, "InspectorBody").is_none_or(|body| anchor.y < body.y || anchor.y + anchor.height > body.y + body.height) { return false; }
    let width = (kit::measure(&text, 11.0, FontKind::Sans) + 12.0).clamp(60.0, size[0].max(60.0));
    let x = (anchor.x - width - 6.0).clamp(0.0, (size[0] - width).max(0.0));
    let node = kit::text(tree, "CameraStack2D_FocusTip", &text, 11.0, pk::TEXT, FontKind::Sans, Some(width));
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { absolute_pos: Some([x, anchor.y.clamp(0.0, (size[1] - CONTROL).max(0.0))]), height: Some(CONTROL),
        fill_color: pk::POPOVER, padding: 4.0, overlay: true, hit_test_transparent: true, ..style });
    tree.add_child(root, node);
    true
}
