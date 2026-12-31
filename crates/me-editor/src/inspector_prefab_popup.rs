//! Prefab difference list and local restore menus.

use super::{button, hierarchy_label, label, linked, members, overrides, source_record, stable_id};
use super::fields::{is_whole, marked_component, supports_list_apply, title};
use super::{apply, confirm};
use me_scene::transaction::PrefabApplyScope;
use crate::{kit, menu_engine::{MenuEntry, item_ex, menu_popover}, state::{EditorState, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_scene::{PrefabInstanceNode, PrefabSourceState, RectTransform, prefab_diff::{PrefabFieldId, read_prefab_field}};
use me_ui::{Align, FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_ui::icons::lucide as ic;

const POPUP: &str = "PrefabOverridesPopup";
const NESTED_REVERT_SCOPE: &str = "Clears current scene instance overrides";

pub(super) fn item_id(app: &App, entity: Entity, key: &str) -> String {
    format!("PrefabOvrItem_{}_{key}", stable_id(app, entity))
}

pub(crate) fn component_entries(app: &App, state: &EditorState, entity: Entity, key: &str) -> Vec<MenuEntry> {
    let Some(node) = linked(app, entity) else { return Vec::new(); };
    let Some(added) = marked_component(app, node, key) else { return Vec::new(); };
    let Some(scope) = super::component_scope(app, state, entity, key) else { return Vec::new(); };
    let target = super::revert_target(app, entity, node);
    let title = match &scope {
        PrefabApplyScope::MeshSection(_) => state.context_comp.expect("mesh section menu").label(),
        PrefabApplyScope::Component(_) if key == "mesh" => "Mesh (All Sections)",
        _ => "Component",
    };
    let (id, text) = if added { ("CompCtx_RemoveAddedComp", format!("Revert Added {title}")) }
        else { ("CompCtx_RevertComp", format!("Revert {title} to {target}")) };
    let reason = apply::scope_reason(app, state, entity, &scope);
    vec![item_ex(id, Some(ic::ROTATE_CCW), text, "", super::prefab_ops::can_revert_member(state, entity, node), false),
        item_ex(apply::COMPONENT, None, format!("Apply {title} to {target}…"), reason.unwrap_or_default(), reason.is_none(), false)]
}

pub(super) fn field_entries(app: &App, state: &EditorState, entity: Entity, node: &PrefabInstanceNode, target: &str) -> Vec<MenuEntry> {
    let can_revert = super::prefab_ops::can_revert_member(state, entity, node);
    let placement = target.parse::<PrefabFieldId>().is_ok_and(|field| field.is_root_placement(entity == node.instance_root));
    if super::prefab_ops::nested_placement_locked(app, entity, target) {
        vec![item_ex("FieldCtx_RevertField", Some(ic::MAP_PIN), "Position inherited from P", "Nested placement is locked in the scene", false, false)]
    } else if placement {
        let value = super::prefab_ops::origin_preview(app, entity, node, target);
        let text = value.as_ref().map_or_else(|| "Revert Position to Prefab Origin".into(), |src| format!("Revert Position to Prefab Origin ({src})"));
        vec![item_ex("FieldCtx_RevertRootOrigin", Some(ic::MAP_PIN), text, "", can_revert && value.is_some(), false)]
    } else {
        let text = title(target);
        let direct = super::revert_target(app, entity, node);
        vec![
            item_ex("FieldCtx_RevertField", Some(ic::ROTATE_CCW), format!("Revert '{text}' to {direct}"), "", can_revert && node.overridden_fields.contains(target), false),
            {
                let reason = target.parse().ok().map_or(Some("Unsupported Prefab field"), |key| apply::scope_reason(app, state, entity, &PrefabApplyScope::Field(key)));
                item_ex("FieldCtx_ApplyField", None, format!("Apply '{text}' to {direct}…"), reason.unwrap_or_default(), reason.is_none(), false)
            },
        ]
    }
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, app: &mut App, state: &EditorState, win: [f32; 2]) {
    if state.open_menu == OpenMenu::PrefabOverrides && let Some(session) = &state.prefab_ui.apply.session {
        if !session.visible(state, app) { return; }
        let Some(body) = find_rect(tree, "InspectorBody") else { return; };
        let anchor = if session.is_variant_revert() { find_rect(tree, apply::VARIANT_ASSET).or_else(|| find_rect(tree, "AssetInspHdr")) }
            else { find_rect(tree, "InspPrefabBanner") };
        let (width, x) = popup_position(body, win[0]);
        return confirm::attach(tree, root, app, state, session, width, x, anchor.unwrap_or(me_ui::UiRect { height: 0.0, ..body }), win[1]);
    }
    let Some(entity) = state.inspected_entity().filter(|entity| state.prefab_ui.owner == Some(*entity)) else { return; };
    let Some(node) = linked(app, entity).cloned() else { return; };
    let can_revert = super::prefab_ops::can_revert_instance(state, app, &node);
    let target = state.prefab_ui.target.as_deref().unwrap_or_default();
    let (anchor, entries) = match state.open_menu {
        OpenMenu::PrefabOverrides => return differences(tree, root, app, state, &node, win),
        OpenMenu::PrefabRevertAll => {
            let Some(rect) = find_rect(tree, "PrefabRevertMenuBtn") else { return; };
            let (label, detail) = if super::has_nested_source(app, &node) {
                ("Revert All to P's Effective Values + Reset Outer Root Name & Origin", NESTED_REVERT_SCOPE)
            } else { ("Revert All + Reset Root Name & Origin", "") };
            ([rect.x, rect.y, rect.width, rect.height],
                vec![item_ex("PrefabRevertWithOriginItem", Some(ic::ROTATE_CCW), label, detail, can_revert, false)])
        }
        OpenMenu::PrefabFieldContext => {
            let [x, y] = state.prefab_ui.anchor;
            let entries = field_entries(app, state, entity, &node, target);
            ([x, y, 0.0, 0.0], entries)
        }
        OpenMenu::PrefabComponentContext => {
            let Some(rect) = find_rect(tree, &apply::ghost_menu(target)) else { return; };
            ([rect.x, rect.y, rect.width, rect.height], component_entries(app, state, entity, target))
        }
        _ => return,
    };
    if !entries.is_empty() { menu_popover(tree, state, root, anchor, win, entries, None); }
}

struct Difference {
    entity: Entity,
    key: String,
    id: String,
    enabled: bool,
    can_apply: bool,
    show_origin: bool,
}

fn differences(tree: &mut UiTree, root: UiNodeId, app: &mut App, state: &EditorState, link: &PrefabInstanceNode, win: [f32; 2]) {
    let Some(body) = find_rect(tree, "InspectorBody") else { return; };
    let Some(banner) = find_rect(tree, "InspPrefabBanner") else { return; };
    let wide = body.width >= 280.0;
    let (width, x) = popup_position(body, win[0]);
    let base = super::prefab_ops::variant_base(app, link);
    let mut rows = Vec::new();
    for entity in members(app, link.instance_root) {
        let node = linked(app, entity);
        let enabled = node.is_some_and(|node| super::prefab_ops::can_revert_member(state, entity, node));
        let show_origin = node.and_then(|node| super::registered_source(app, node)).is_some_and(|source| {
            source.variant.is_some() || source.variant_issue.is_some()
                || source.nested.as_ref().is_some_and(|nested| node.is_some_and(|node| nested.position_of(node.source_entity_id).is_some()))
        });
        rows.extend(overrides(app, entity).into_iter().map(|key| Difference { entity, key: key.into(), id: item_id(app, entity, key),
            enabled: enabled && (!matches!(key, "collider_material_3d" | "physics_combine_3d") || app.world.get::<me_physics::Collider3D>(entity).is_some()),
            can_apply: supports_list_apply(key) && (!state.inspector_locked || state.inspected_entity() == Some(entity))
                && key.parse().is_ok_and(|field| apply::popup_field_can_apply(app, state, entity, field)), show_origin }));
    }
    *state.prefab_ui.popup_rows.borrow_mut() = rows.iter().map(|row| (row.id.clone(), row.enabled)).collect();
    *state.prefab_ui.popup_field_apply.borrow_mut() = rows.iter().filter(|row| row.can_apply).map(|row| row.id.clone()).collect();
    let step = |row: &Difference| if row.show_origin || base.is_some() { 55.0 } else if wide { 24.0 } else { 38.0 };
    let placement = root_placement(app, link.instance_root);
    let upgraded = match link.source_state {
        PrefabSourceState::Resolved { source_schema_version, .. } if source_schema_version < me_scene::format::SCENE_SCHEMA_VERSION => Some(source_schema_version),
        _ => None,
    };
    let max_height = (win[1] - 12.0).clamp(100.0, 280.0);
    let reason = apply::scope_reason(app, state, link.instance_root, &PrefabApplyScope::Instance);
    let locate_base = super::base_path(app, state, link).is_some();
    *state.prefab_ui.apply.actions.borrow_mut() = [(reason.is_none(), apply::ALL), (locate_base, "PrefabPopupSelectBaseBtn")]
        .into_iter().filter_map(|(enabled, id)| enabled.then_some(id)).collect();
    let reason_lines = reason.map(|reason| confirm::wrap(reason, width - 12.0)).unwrap_or_default();
    let nested_revert = super::resolved(link) && super::has_nested_source(app, link);
    let revert_lines = if nested_revert {
        confirm::wrap(&format!("Restores P's effective values. {NESTED_REVERT_SCOPE}."), width - 12.0)
    } else { Vec::new() };
    let fixed = 66.0 + if placement.is_some() { 19.0 } else { 0.0 } + if locate_base { 26.0 } else { 0.0 } + 19.0 * (reason_lines.len() + revert_lines.len()) as f32;
    let room = max_height - fixed;
    let capacity = |start: usize| {
        let mut previous = None;
        let mut remaining = room;
        rows[start..].iter().take_while(|row| {
            remaining -= step(row) + if previous == Some(row.entity) { 2.0 } else { 22.0 };
            previous = Some(row.entity);
            remaining >= 0.0
        }).count().max(1)
    };
    let mut offset = state.prefab_ui.list_scroll.get().min(rows.len().saturating_sub(1));
    if let Some(index) = state.prefab_ui.reveal.get().then(|| {
        state.prefab_ui.keyboard.as_deref().and_then(|id| rows.iter().position(|row| row.id == id
            || super::prefab_ops::revert_id(&row.id).as_deref() == Some(id) || super::prefab_ops::row_apply_id(&row.id).as_deref() == Some(id)))
    }).flatten() {
        if index < offset { offset = index; }
        while index >= offset + capacity(offset) { offset += 1; }
    }
    while offset > 0 && offset - 1 + capacity(offset - 1) >= rows.len() { offset -= 1; }
    state.prefab_ui.list_scroll.set(offset);
    state.prefab_ui.reveal.set(false);
    let shown = &rows[offset..(offset + capacity(offset)).min(rows.len())];
    let groups = shown.iter().enumerate().filter(|(index, row)| *index == 0 || shown[index - 1].entity != row.entity).count();
    let height = if rows.is_empty() { fixed + if upgraded.is_some() { 42.0 } else { 23.0 } }
        else { (fixed + shown.iter().map(|row| step(row) + 2.0).sum::<f32>() + groups as f32 * 20.0).min(max_height) };
    let y = (banner.y + banner.height).clamp(4.0, (win[1] - height - 4.0).max(4.0));
    let card = tree.spawn(POPUP, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), absolute_pos: Some([x, y]),
        fill_color: pk::POPOVER, border_color: pk::FLOAT_BORDER, border_width: 1.0, corner_radius: 0.0,
        popup: true, clip_children: true, pad: Some([5.0, 4.0, 5.0, 4.0]), gap: 2.0, ..Default::default()
    });
    tree.add_child(root, card);
    let header = kit::row(tree, "PrefabOverridesPopup::header", 22.0, 4.0, [0.0; 2]);
    tree.add_child(card, header);
    let caption = if super::resolved(link) { "Overrides" } else { "Stored" };
    label(tree, header, "PrefabOverridesPopup::lbl", &format!("{caption} in '{}' ({})", hierarchy_label(app, link.instance_root), rows.len()), pk::HI);
    button(tree, state, header, "PrefabPopupCloseBtn", "", Some(ic::X), [18.0, 18.0], true, false);
    let divider = kit::hline(tree, "PrefabOverridesPopup::divider");
    tree.add_child(card, divider);
    if rows.is_empty() {
        note(tree, card, "PrefabOverridesPopup::empty", if super::resolved(link) { "No property overrides — Instance matches Prefab" } else { "No stored overrides" });
        if let Some(version) = upgraded {
            note(tree, card, "PrefabOverridesPopup::upgraded", &format!("Upgraded in memory: schema v{version} → v{} (disk file unchanged)", me_scene::format::SCENE_SCHEMA_VERSION));
        }
    }
    let mut previous = None;
    for diff in shown {
        if previous != Some(diff.entity) {
            let id = format!("PrefabOvrNode_{}", stable_id(app, diff.entity));
            let member = linked(app, diff.entity).unwrap();
            let kind = if member.instance_root == diff.entity { "Root" } else { "Child" };
            let member_label = if let Some(position) = super::scene_position(&app.world, diff.entity) {
                format!("{} · #{} · {}", position.name, position.position_id, hierarchy_label(app, diff.entity))
            } else {
                format!("{} ({kind} · src #{})", hierarchy_label(app, diff.entity), member.source_entity_id)
            };
            let row = kit::row(tree, &id, 18.0, 4.0, [1.0, 5.0]);
            let icon = kit::icon(tree, format!("{id}::ic"), if kind == "Root" { ic::PACKAGE } else { ic::CORNER_DOWN_RIGHT }, 11.0, pk::PREFAB_BLUE);
            tree.add_child(row, icon);
            label(tree, row, &format!("{id}::lbl"), &member_label, pk::HI);
            tree.add_child(card, row);
            previous = Some(diff.entity);
        }
        let first = shown.first().is_some_and(|row| row.id == diff.id) && state.prefab_ui.keyboard.as_deref() == Some(POPUP);
        difference_row(tree, card, app, state, diff, step(diff), wide && base.is_none() && !diff.show_origin, first);
    }
    if rows.len() > shown.len() {
        let track = (height - fixed).max(1.0);
        let thumb = (track * shown.len() as f32 / rows.len() as f32).max(8.0).min(track);
        let y = 31.0 + (track - thumb) * offset as f32 / (rows.len() - shown.len()).max(1) as f32;
        let scrollbar = tree.spawn("PrefabOverridesPopup::scrollbar", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([width - 4.0, y]), width: Some(3.0), height: Some(thumb), fill_color: pk::MUTED,
            corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(card, scrollbar);
    }
    if let Some(placement) = placement { note(tree, card, "PrefabOvrPlacementNote", &format!("Root Placement {placement} preserved")); }
    for (index, line) in revert_lines.iter().enumerate() {
        confirm::text(tree, card, &format!("PrefabOverridesPopup::revert_scope{index}"), line, pk::MUTED, width - 12.0);
    }
    let footer = kit::row(tree, "PrefabOverridesPopup::footer", 24.0, 6.0, [0.0; 2]);
    tree.add_child(card, footer);
    let size = [((width - 18.0) * 0.5).min(86.0), 20.0];
    button(tree, state, footer, "PrefabPopupRevertAllBtn", if nested_revert { "Revert All to P" } else { "Revert All" }, None, size, super::prefab_ops::can_revert_instance(state, app, link), false);
    button(tree, state, footer, apply::ALL, "Apply All…", None, size, reason.is_none(), false);
    if locate_base {
        button(tree, state, card, "PrefabPopupSelectBaseBtn", "Select Base", Some(ic::LINK), [width - 10.0, 24.0], true, false);
    }
    for (index, line) in reason_lines.iter().enumerate() {
        confirm::text(tree, card, &format!("PrefabOverridesPopup::apply_reason{index}"), line, pk::MUTED, width - 12.0);
    }
}

fn popup_position(body: me_ui::UiRect, window_width: f32) -> (f32, f32) {
    let width = if body.width < 230.0 { body.width - 8.0 } else if body.width >= 280.0 { (body.width - 16.0).min(300.0) } else { body.width - 12.0 };
    let width = width.min(window_width - 8.0).max(1.0);
    let x = (body.x + (body.width - width) * 0.5).clamp(4.0, (window_width - width - 4.0).max(4.0));
    (width, x)
}

fn difference_row(tree: &mut UiTree, card: UiNodeId, app: &mut App, state: &EditorState, diff: &Difference, height: f32, wide: bool, first: bool) {
    let Some(field) = diff.key.parse::<PrefabFieldId>().ok() else { return; };
    let value = if diff.key == "tilemap.cells" { "Painted cells changed".into() } else {
        let member = linked(app, diff.entity);
        let source = member.and_then(|node| source_record(app, node)).and_then(|record| read_prefab_field(record, &field).ok()).flatten();
        let resolved = member.is_some_and(super::resolved);
        let live = me_scene::transaction::read_live_prefab_field(&mut app.world, diff.entity, &field).ok().flatten();
        let preview = |value: Option<&me_scene::prefab_diff::PrefabFieldValue>| {
            let Some(value) = value else { return "—".into(); };
            if (diff.key.ends_with(".color") || diff.key.ends_with("_color")) && let Ok(rgba) = value.decode::<[f32; 4]>() {
                let [r, g, b, a] = rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
                return if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") };
            }
            value.as_ron().chars().take(45).collect::<String>()
        };
        if is_whole(&diff.key) && resolved && source.is_none() { "+ Added Component".into() }
        else if is_whole(&diff.key) && source.is_some() && live.is_none() { "− Removed Component".into() }
        else { format!("{} → {}", preview(source.as_ref()), preview(live.as_ref())) }
    };
    let focused = first || state.prefab_ui.keyboard.as_deref() == Some(diff.id.as_str());
    let row = tree.spawn(&diff.id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        height: Some(height), direction: if wide { FlexDir::Row } else { FlexDir::Column },
        gap: if wide { 4.0 } else { 0.0 }, pad: Some([4.0, 0.0, 5.0, 0.0]), align_items: wide.then_some(Align::Center),
        fill_color: if state.hovered == diff.id { pk::HOVER } else { pk::ZEBRA },
        border_width: f32::from(focused), border_color: pk::PINK, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default()
    });
    let heading = if wide { row } else {
        let heading = kit::row(tree, format!("{}::heading", diff.id), 20.0, 4.0, [0.0; 2]);
        tree.add_child(row, heading);
        heading
    };
    label(tree, heading, &format!("{}::lbl", diff.id), &title(&diff.key), pk::HI);
    if wide { label(tree, heading, &format!("{}::value", diff.id), &value, pk::MUTED); }
    button(tree, state, heading, &super::prefab_ops::revert_id(&diff.id).unwrap(), if wide { "Revert" } else { "" },
        (!wide).then_some(ic::ROTATE_CCW), [if wide { 47.0 } else { 18.0 }, 18.0], diff.enabled, false);
    if supports_list_apply(&diff.key) {
        let id = super::prefab_ops::row_apply_id(&diff.id).unwrap();
        button(tree, state, heading, &id, "Apply", None, [39.0, 18.0], diff.can_apply, false);
    }
    if !wide {
        if diff.show_origin && let Some(node) = linked(app, diff.entity) {
            let source = super::template_origin_label(app, node, &field);
            let current = super::origin_label(app, diff.entity, &diff.key);
            note(tree, row, &format!("{}::origin", diff.id), &format!("{source} → {current}"));
        }
        note(tree, row, &format!("{}::value", diff.id), &value);
    }
    tree.add_child(card, row);
}

fn note(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str) {
    let node = kit::text(tree, id, text, 10.5, pk::MUTED, me_ui::FontKind::Sans, Some(0.0));
    tree.set_style(node, UiStyle { width: None, height: Some(17.0), flex_shrink: 0.0, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
}

fn root_placement(app: &App, root: Entity) -> Option<String> {
    let node = linked(app, root)?;
    let resolved = super::resolved(node);
    let differs = |key, nonzero| {
        if resolved { super::prefab_ops::origin_preview(app, root, node, key).is_some() } else { nonzero }
    };
    if let Some(rect) = app.world.get::<RectTransform>(root) {
        let [x, y] = rect.anchored_position;
        if differs("rect_transform.anchored_position", [x, y] != [0.0; 2]) {
            return Some(format!("({}, {})", crate::insp_widgets::fmt_num(x), crate::insp_widgets::fmt_num(y)));
        }
    }
    let pos = app.world.get::<me_ecs::LocalTransform>(root)?.translation;
    differs("transform.translation", pos != [0.0; 3]).then(|| format!("({}, {}, {})", pos[0], pos[1], pos[2]))
}
