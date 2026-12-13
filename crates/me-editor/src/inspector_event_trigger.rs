//! Authoring UI for Canvas EventTrigger bindings.

#[path = "inspector_event_trigger/actions.rs"]
mod actions;

pub(crate) use actions::{add_entry, command, picker_entries, picker_marker, picker_open, picker_row};

use crate::{insp_widgets as widgets, kit, state::{EditorState, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasEntityBinding, CanvasTriggerKind, UiEventTriggerBinding, UiEventTrigger};
use me_script::{ScriptComponents, ScriptHost, ScriptSlot};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(super) const FOLD: &str = "Fold_EventTrigger";
pub(super) const FOCUS: &str = "EventTriggerFocus";
pub(super) const REMOVE: &str = "EventTriggerRemove";
pub(super) const GROUPS: [(&str, &str); 5] = [
    ("EventTriggerGroupEnter", "Pointer Enter"),
    ("EventTriggerGroupExit", "Pointer Exit"),
    ("EventTriggerGroupClick", "Pointer Click"),
    ("EventTriggerGroupGained", "Focus Gained"),
    ("EventTriggerGroupLost", "Focus Lost"),
];

pub(super) fn slot(world: &World, target: Entity, id: u32) -> Option<&ScriptSlot> {
    world.get::<ScriptComponents>(target)?.slots.iter().find(|slot| slot.slot_id == id)
}

pub(super) fn methods(state: &EditorState, slot: &ScriptSlot) -> Option<std::sync::Arc<[String]>> {
    state.script_ui.event_methods(&state.project_root, slot.script_guid, &slot.script_path).ok()
}

fn status(app: &App, state: &EditorState, binding: &UiEventTriggerBinding) -> &'static str {
    let Some(target) = binding.target.resolve(&app.world) else {
        return if matches!(binding.target.status(&app.world), CanvasEntityBinding::Missing(_)) { "Missing entity" } else { "Unassigned" };
    };
    let Some(id) = binding.slot_id else { return "Unassigned"; };
    let Some(slot) = slot(&app.world, target, id) else { return "Missing slot"; };
    if !slot.enabled || !EditorState::is_entity_active(app, target) { return "Disabled"; }
    if state.is_playing && app.world.get_non_send::<ScriptHost>().and_then(|host| host.slot_status(target, id)).is_some_and(|status| status.fault.is_some()) {
        return "Faulted";
    }
    if binding.method.is_empty() { return "Unassigned"; }
    match methods(state, slot) {
        Some(names) if names.contains(&binding.method) => "Available",
        Some(_) => "Missing method",
        None => "Script unavailable",
    }
}

fn field_value(world: &World, binding: &UiEventTriggerBinding, field: &str) -> String {
    let target = binding.target.resolve(world);
    match field {
        "Target" => match binding.target.status(world) {
            CanvasEntityBinding::Missing(id) => format!("Missing entity #{id}"),
            _ => target.map_or_else(|| "None".into(), |target| crate::inspector_canvas_control_actions::path(world, target)),
        },
        "Slot" => binding.slot_id.map_or_else(|| "None".into(), |id| {
            target.and_then(|target| slot(world, target, id)).map_or_else(|| format!("#{id}"), |slot| slot_label(slot))
        }),
        _ if binding.method.is_empty() => "None".into(),
        _ => binding.method.clone(),
    }
}

pub(super) fn slot_label(slot: &ScriptSlot) -> String { format!("#{} {}", slot.slot_id, slot.script_path) }

pub(super) fn row_id(group: usize, row: usize, action: &str) -> String { format!("EventTriggerRow_{group}_{row}_{action}") }

pub(super) fn parse_row(name: &str) -> Option<(usize, usize, &str)> {
    let (group, rest) = name.strip_prefix("EventTriggerRow_")?.split_once('_')?;
    let (row, action) = rest.split_once('_')?;
    Some((group.parse().ok()?, row.parse().ok()?, action))
}

pub(crate) fn is_control(id: &str) -> bool { id.starts_with("EventTrigger") }
pub(crate) fn tab_control(id: &str) -> bool {
    id == FOLD || id == FOCUS || id == REMOVE || id.starts_with("EventTriggerAdd_") || GROUPS.iter().any(|(fold, _)| id == *fold)
        || parse_row(id).is_some_and(|(_, _, field)| matches!(field, "Target" | "Slot" | "Method" | "Up" | "Down" | "Delete"))
}

pub(crate) fn hover_tip(world: &World, state: &EditorState, id: &str) -> Option<String> {
    if id == REMOVE { return Some("Remove EventTrigger".into()); }
    let (group, row, field) = parse_row(id.strip_suffix("::lbl").unwrap_or(id))?;
    let binding = world.get::<UiEventTrigger>(state.inspected_entity()?)?.bindings(*CanvasTriggerKind::ALL.get(group)?).get(row)?;
    Some(match field {
        "Target" | "Slot" | "Method" => field_value(world, binding, field),
        "Up" => "Move listener up".into(),
        "Down" => "Move listener down".into(),
        "Delete" => "Delete listener".into(),
        _ => return None,
    })
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(trigger) = app.world.get::<UiEventTrigger>(owner) else { return; };
    let editable = actions::editable(state, owner);
    let expanded = !state.canvas_fields_folded.contains(FOLD);
    widgets::component_header(tree, state, parent, FOLD, Some((ic::MOUSE_POINTER_2, pk::IC_CANVAS)), "EventTrigger", expanded, editable.then_some((REMOVE, ic::TRASH_2)));
    if !expanded { return; }
    let width = widgets::inspector_available_width(tree, parent);
    let wide = width >= 500.0;
    let narrow_caption_width = ["Target", "Slot", "Method"].into_iter().map(|field| kit::measure(field, 11.0, FontKind::Sans)).fold(0.0_f32, f32::max).ceil() + 6.0;
    let body = widgets::section_body(tree, "EventTriggerBody");
    tree.add_child(parent, body);
    widgets::compact_inspector_section(tree, body, width);
    let focus = kit::row(tree, "EventTriggerFocusLine", 24.0, 6.0, [0.0; 2]);
    let toggle = widgets::checkbox_box(tree, FOCUS, trigger.click_to_focus);
    let ordinary = actions::ordinary(&app.world, owner);
    if !editable || !ordinary { disable(tree, toggle); }
    tree.add_child(focus, toggle);
    let label = kit::text_grow(tree, "EventTriggerFocusLabel", "Click to Focus", 12.0, if ordinary { pk::TEXT } else { pk::MUTED }, FontKind::Sans);
    tree.add_child(focus, label);
    tree.add_child(body, focus);
    if state.is_playing { caption(tree, body, "EventTriggerReadOnly", "Read-only while playing", pk::MUTED); }
    if !ordinary { caption(tree, body, "EventTriggerControlFocus", "Uses control focus", pk::MUTED); }
    for (group, (fold, title)) in GROUPS.into_iter().enumerate() {
        let rows = trigger.bindings(CanvasTriggerKind::ALL[group]);
        let open = !state.canvas_fields_folded.contains(fold);
        widgets::component_header(tree, state, body, fold, None, &format!("{title} ({})", rows.len()), open, None);
        if !open { continue; }
        if wide && !rows.is_empty() {
            let headings = kit::row(tree, format!("{fold}Columns"), 18.0, 5.0, [0.0; 2]);
            tree.add_child(body, headings);
            for field in ["Target", "Slot", "Method"] { caption(tree, headings, &format!("{fold}{field}Column"), field, pk::MUTED); }
            if editable {
                let spacer = kit::text(tree, format!("{fold}ActionsColumn"), "Actions", 11.0, pk::MUTED, FontKind::Sans, Some(76.0));
                tree.add_child(headings, spacer);
            }
        }
        for (index, binding) in rows.iter().enumerate() {
            let row = tree.spawn(row_id(group, index, "Body"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 3.0, flex_shrink: 0.0, ..Default::default() });
            tree.add_child(body, row);
            let fields = if wide { kit::row(tree, row_id(group, index, "Fields"), 24.0, 5.0, [0.0; 2]) } else { row };
            if wide { tree.add_child(row, fields); }
            for field in ["Target", "Slot", "Method"] {
                let id = row_id(group, index, field);
                let field_row = if wide { fields } else {
                    let field_row = kit::row(tree, format!("{id}Line"), 24.0, 5.0, [0.0; 2]);
                    let label = kit::text(tree, format!("{id}Caption"), field, 11.0, pk::MUTED, FontKind::Sans, Some(narrow_caption_width));
                    tree.get_mut(label).unwrap().style.flex_shrink = 0.0;
                    tree.add_child(field_row, label);
                    tree.add_child(fields, field_row);
                    field_row
                };
                let value = field_value(&app.world, binding, field);
                let pick = widgets::picker_field(tree, state, &id, None, &value, state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(&id));
                if !editable { disable(tree, pick); }
                tree.add_child(field_row, pick);
            }
            if editable {
                let tools = kit::row(tree, row_id(group, index, "Tools"), 24.0, 2.0, [0.0; 2]);
                tree.set_style(tools, UiStyle { width: Some(76.0), flex_shrink: 0.0, ..tree.get(tools).unwrap().style });
                tree.add_child(fields, tools);
                for (action, icon, enabled) in [("Up", ic::CHEVRON_UP, index > 0), ("Down", ic::CHEVRON_DOWN, index + 1 < rows.len()), ("Delete", ic::TRASH_2, true)] {
                    let button = kit::icon_btn(tree, state, &row_id(group, index, action), icon, 24.0, 13.0, false, if enabled { pk::TEXT } else { pk::MUTED });
                    if !enabled { disable(tree, button); }
                    tree.add_child(tools, button);
                }
            }
            let status = status(app, state, binding);
            caption(tree, row, &row_id(group, index, "Status"), status, if status == "Available" || status == "Unassigned" { pk::MUTED } else { pk::WARN });
        }
        if editable {
            let add = kit::text_btn(tree, state, &format!("EventTriggerAdd_{group}"), Some(ic::PLUS), "Add Listener", false, 24.0, true, false, pk::TEXT);
            tree.add_child(body, add);
        }
    }
}

fn caption(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let node = if tree.get(parent).unwrap().style.direction == FlexDir::Column {
        kit::text(tree, id, text, 11.0, color, FontKind::Sans, None)
    } else { kit::text_grow(tree, id, text, 11.0, color, FontKind::Sans) };
    tree.add_child(parent, node);
}

fn disable(tree: &mut UiTree, id: UiNodeId) { tree.get_mut(id).unwrap().kind = WidgetKind::Panel; }
