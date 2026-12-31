//! Script-slot Inspector layout and script asset schema summary.

use super::{script_actions as actions, script_assets as assets, script_ui::{self, DraftTarget, FieldTarget}};
use crate::{insp_widgets::{checkbox_box, fmt_num, picker_field}, inspector_style, kit, state::{EditorState, FocusedInput}, theme_ext::{hex, pk}};
use me_app::App;
use me_ecs::Entity;
use me_script::{ScriptComponents, ScriptEntityRef, ScriptError, ScriptFault, ScriptFaultKind, ScriptFieldSchema, ScriptFieldType, ScriptFieldValue as Value, ScriptHost, ScriptReloadReceipt, ScriptReloadStage, ScriptReloadState, ScriptSlot};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::path::Path;

#[path = "inspector_script/creator_source.rs"]
pub(crate) mod creator_source;
#[path = "inspector_script/lists.rs"]
mod lists;
#[path = "inspector_script/shared.rs"]
mod shared;
#[path = "inspector_script/field_metadata.rs"]
mod field_metadata;
pub(super) use shared::build_shared;

const FAULT: [f32; 4] = hex(0x2E1A1E);
const DRIFT: [f32; 4] = hex(0x282014);
const ROW_PAD: f32 = 8.0;
const LABEL_W: f32 = 96.0;

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(scripts) = app.world.get::<ScriptComponents>(entity) else { return };
    state.script_ui.list_views.borrow_mut().retain(|(owner, id, _), _| *owner == entity && scripts.slots.iter().any(|slot| slot.slot_id == *id));
    if scripts.slots.is_empty() { return; }
    let body = column(tree, "ScriptComponents", 0.0, 0.0);
    tree.add_child(parent, body);
    if !actions::scene_owner(app, entity) {
        wrapped(tree, body, "ScriptSceneReadOnly", actions::SCENE_SCRIPT_READ_ONLY, pk::MUTED, width);
    }
    if !EditorState::is_entity_active(app, entity) {
        wrapped(tree, body, "ScriptInactive::lbl", "Inactive in Hierarchy · onAwake defers until entity becomes active", pk::MUTED, width);
    }
    for (index, slot) in scripts.slots.iter().enumerate() {
        build_slot(tree, app, state, body, entity, width, slot, index, scripts.slots.len());
    }
    if script_ui::reload_retry_available(state) && scripts.slots.iter().any(|slot| {
        !state.script_ui.folded_slots.contains(&(entity, slot.slot_id))
            && script_ui::reload_for_slot(state, (entity, slot.slot_id)).is_some_and(script_ui::retryable_reload)
    }) {
        button(tree, state, body, script_ui::RELOAD_RETRY, "Retry Hot Reload", None, None, true);
    }
}

fn build_slot(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32, slot: &ScriptSlot, index: usize, count: usize) {
    let id = slot.slot_id;
    let key = (entity, id);
    let authored = actions::scene_owner(app, entity);
    let structure_editable = authored && !state.is_playing;
    let open = !state.script_ui.folded_slots.contains(&key);
    let assigned = slot.script_guid.is_some() || !slot.script_path.is_empty();
    let reload = script_ui::reload_for_slot(state, key);
    // During Play, the runtime owns Console diagnostics for the saved revision.
    let read = assigned.then(|| state.script_ui.read_schema(&state.project_root, slot.script_guid, &slot.script_path, Some((key, actions::entity_name(app, entity))), !state.is_playing));
    let schema = read.as_ref().and_then(|read| read.result.as_ref().ok());
    let compile = read.as_ref().and_then(|read| read.result.as_ref().err()).filter(|_| reload.is_none());
    let missing = matches!(compile, Some(ScriptError::Fault(fault)) if matches!(fault.kind, ScriptFaultKind::ScriptAssetMissing | ScriptFaultKind::InvalidScriptPath));
    let runtime = state.is_playing.then(|| app.world.get_non_send::<ScriptHost>()?.slot_status(entity, id)).flatten();
    let fault = runtime.and_then(|runtime| runtime.fault.as_ref());
    let drift = schema.map_or(0, |schema| slot.fields.iter().filter(|saved| !schema.fields.iter().any(|field| field.name == saved.name && field.field_type == ScriptFieldType::of(&saved.value))).count());
    let resolved = schema.map(|schema| schema.module_specifier.as_str()).unwrap_or(&slot.script_path);
    let resolved = if let Some(ScriptError::Fault(fault)) = compile { fault.script_path.as_str() } else { resolved };
    let creator = creator_source::lookup(state, resolved);
    let file = Path::new(resolved).file_name().and_then(|name| name.to_str()).unwrap_or("Script");
    let name = Path::new(file).file_stem().and_then(|name| name.to_str()).unwrap_or(file);
    let compact = width < 240.0;
    let title = if missing { format!("Missing ({file})") }
        else if let Some(ScriptError::Fault(fault)) = compile && file.to_ascii_lowercase().ends_with(".ts") { fault.location.as_ref().map_or("TS Compile Error".into(), |at| format!("TS Compile Error (:{})", at.line)) }
        else if compile.is_some() { "Compile Error".into() } else if !assigned { "Script (Unassigned)".into() }
        else if creator.is_some() { format!("{name} (TypeScript)") }
        else if compact { name.to_owned() } else { format!("{name} (Script)") };
    let active = runtime.filter(|runtime| runtime.currently_enabled);
    let status = if fault.is_some() { format!("FAULTED · #{id}") }
        else if let Some(runtime) = active {
            format!("ACTIVE · {}E{}", if runtime.awake_called { "A·" } else { "" }, if runtime.start_called { "·S" } else { "" })
        } else if drift != 0 { format!("Slot #{id} · {drift} Drift") }
        else if slot.enabled { format!("Slot #{id} · {index}") }
        else { format!("Slot #{id} · Disabled") };
    let error = fault.is_some() || compile.is_some();
    let tint = if error { pk::ERR }
        else if drift != 0 { pk::WARN }
        else if active.is_some() { pk::OK }
        else { pk::MUTED };
    let badge = if compact && !error && drift == 0 && active.is_none() && slot.enabled { format!("#{id}") } else { status.clone() };
    let badge_width = kit::measure(&badge, 10.5, FontKind::Sans) + 3.0;
    let gap = if compact { 2.0 } else { 4.0 };
    let padding = [3.0, 4.0];
    let action_width = 22.0;
    // Reserve the fold arrow, enable switch and action targets before measuring the title.
    let caption_width = width - padding.iter().sum::<f32>() - 16.0 - 22.0 - action_width - 3.0 * gap;
    let caption_width = (caption_width - if compact { 0.0 } else { 17.0 + 2.0 * action_width + 3.0 * gap }).max(1.0);
    let stacked = kit::measure(&title, 12.0, FontKind::SansSemibold) + 2.0 + badge_width + gap > caption_width;
    let header_id = format!("Fold_Script_{id}");
    let top = kit::hline(tree, format!("{header_id}::top"));
    tree.get_mut(top).unwrap().style.fill_color = inspector_style::EDGE;
    tree.add_child(parent, top);
    let header = kit::row(tree, &header_id, if stacked { 38.0 } else { inspector_style::HEADER_H }, gap, padding);
    let header_style = tree.get(header).unwrap().style;
    let flashing = state.script_ui.flashing(&header_id);
    let kb_focused = state.script_ui.keyboard.as_deref() == Some(&header_id);
    tree.set_style(header, UiStyle {
        fill_color: if error { FAULT } else if state.hovered == header_id { inspector_style::HEADER_HOVER } else { inspector_style::HEADER },
        border_color: if flashing { pk::ERR } else if kb_focused { pk::PINK } else { inspector_style::EDGE },
        border_width: if flashing || kb_focused { 1.0 } else { 0.0 }, ..header_style
    });
    let reference_path = if resolved.is_empty() { slot.script_path.as_str() } else { resolved };
    let reference = if reference_path.is_empty() { slot.script_guid.map(|guid| format!("Script GUID {guid}")) } else { Some(reference_path.to_owned()) };
    tree.get_mut(header).unwrap().accessible_label = Some(reference.as_ref().map_or_else(|| title.clone(), |path| format!("{title}\n{path}")));
    focus(tree, state, header, true);
    let fold = kit::icon(tree, format!("{header_id}::chev"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, tint);
    tree.add_child(header, fold);
    toggle(tree, state, header, &format!("ScriptEnable_{id}"), slot.enabled, if compact { 14.0 } else { 16.0 }, authored);
    if !compact {
        let icon = kit::icon(tree, format!("{header_id}::icon"), ic::FILE_CODE_2, 13.0, if slot.enabled { pk::OK } else { pk::DIM });
        tree.add_child(header, icon);
    }
    let title_color = if error { pk::ERR } else if slot.enabled { pk::HI } else { pk::MUTED };
    let title_id = format!("{header_id}::lbl");
    let (caption, label) = if stacked {
        let caption = column(tree, &format!("{header_id}::caption"), 0.0, 0.0);
        tree.get_mut(caption).unwrap().style.width = Some(caption_width);
        tree.add_child(header, caption);
        (caption, kit::text(tree, title_id, &title, 12.0, title_color, FontKind::SansSemibold, Some(caption_width)))
    } else {
        (header, kit::text_grow(tree, title_id, &title, 12.0, title_color, FontKind::SansSemibold))
    };
    tree.get_mut(label).unwrap().accessible_label = Some(title);
    tree.add_child(caption, label);
    let badge = kit::text(tree, format!("{header_id}::badge"), &badge, 10.5, tint, FontKind::Sans, Some(if stacked { caption_width } else { badge_width }));
    tree.get_mut(badge).unwrap().accessible_label = Some(status);
    tree.add_child(caption, badge);
    for (command, glyph, name, enabled) in [
        ("MoveUp", ic::CHEVRON_UP, "Move Script Up", index > 0 && structure_editable),
        ("MoveDown", ic::CHEVRON_DOWN, "Move Script Down", index + 1 < count && structure_editable),
        ("Menu", ic::MORE_VERTICAL, "Script Component Actions", true),
    ].into_iter().skip(if compact { 2 } else { 0 }) {
        let action = kit::icon_btn(tree, state, &format!("Script{command}_{id}"), glyph, action_width, 13.0, false, if enabled { pk::HI } else { pk::DIM });
        tree.get_mut(action).unwrap().accessible_label = Some(name.into());
        tree.add_child(header, action);
        focus(tree, state, action, enabled);
    }
    tree.add_child(parent, header);
    if !open { return; }

    let body = column(tree, &format!("ScriptSlot_{id}::body"), 2.0, ROW_PAD);
    tree.add_child(parent, body);
    if let Some(receipt) = reload { reload_card(tree, app, state, body, width, id, receipt); }
    let narrow = width < 260.0;
    let row = property(tree, body, &format!("ScriptAsset_{id}"), if creator.is_some() { "Generated JS" } else { "Script" }, "asset", narrow, false, 24.0);
    let asset_id = format!("ScriptAssetPick_{id}");
    let asset = picker(tree, state, row, &asset_id, if assigned { file } else { "None" }, missing, structure_editable, Some(ic::FILE_CODE_2));
    tree.get_mut(asset).unwrap().accessible_label = Some(reference.map_or_else(
        || if structure_editable { "No script assigned. Pick or drop a script asset." } else { "No script assigned." }.into(),
        |path| format!("Script Asset\n{path}"),
    ));
    let has_file = assigned && !missing && assets::safe_asset(state, resolved).is_some();
    if let Some(source) = &creator {
        button(tree, state, row, &format!("ScriptLocate_{id}"), "Preview JS", None, None, has_file);
        source_controls(tree, state, body, source, [
            &format!("ScriptEditTs_{}_{id}", entity.to_bits()),
            &format!("ScriptCopyTs_{}_{id}", entity.to_bits()),
            &format!("ScriptFindTs_{}_{id}", entity.to_bits()),
        ], width);
    } else {
        let icon_only = width < 400.0;
        button(tree, state, row, &format!("ScriptLocate_{id}"), if icon_only { "" } else { "Locate" }, Some(ic::SEARCH), icon_only.then_some(22.0), has_file);
        button(tree, state, row, &format!("ScriptOpen_{id}"), if icon_only { "" } else if file.to_ascii_lowercase().ends_with(".ts") { "VS Code" } else { "Open" }, Some(ic::LINK), icon_only.then_some(22.0), has_file);
    }
    let priority = DraftTarget::ExecutionPriority(entity, id);
    let row = property(tree, body, &format!("ScriptPriority_{id}"), "Execution Priority", "i32", narrow, false, 24.0);
    input_box(tree, state, row, priority, &slot.execution_priority.to_string(), None, false, structure_editable);
    wrapped(tree, body, &format!("ScriptPriorityHint_{id}"), "0 uses Project Settings → Player → Scripts. Lower values run first. Ties use hierarchy and slot order.", pk::MUTED, width - 2.0 * ROW_PAD);
    if !state.is_playing && state.script_ui.priority_error == Some(key) {
        wrapped(tree, body, &format!("ScriptPriorityError_{id}"), actions::PRIORITY_RANGE, pk::ERR, width - 2.0 * ROW_PAD);
    }
    if !assigned {
        wrapped(tree, body, &format!("ScriptUnassigned_{id}::lbl"), "Unassigned slot is skipped silently during Play Mode.", pk::MUTED, width - 2.0 * ROW_PAD);
    } else if resolved != slot.script_path && has_file {
        wrapped(tree, body, &format!("ScriptMoved_{id}::lbl"), &format!("Moved → {resolved} (updates on Save)"), pk::INFO, width - 2.0 * ROW_PAD);
    }

    if missing {
        let card = card(tree, body, &format!("ScriptMissing_{id}"), FAULT, pk::ERR);
        let identity = format!("Missing Script · {}\nGUID: {}", slot.script_path, slot.script_guid.map_or_else(|| "None".into(), |guid| guid.to_string()));
        wrapped(tree, card, "ScriptMissing::identity", &identity, pk::ERR, width - 32.0);
        let row = kit::row(tree, "ScriptMissing::actions", 24.0, 4.0, [0.0; 2]);
        tree.add_child(card, row);
        button(tree, state, row, &format!("ScriptRebind_{id}"), "Rebind Script…", None, None, structure_editable);
        button(tree, state, row, &format!("ScriptRemove_{id}"), "Remove Slot", None, None, structure_editable);
    }
    if let Some(schema) = schema {
        let mut groups = std::collections::HashMap::new();
        for field in &schema.fields {
            let parent = field.inspector.group.as_deref().map_or(body, |name| {
                *groups.entry(name).or_insert_with(|| {
                    let group = column(tree, &format!("ScriptFieldGroup_{id}_{}", field.name), 4.0, 0.0);
                    tree.add_child(body, group);
                    wrapped(tree, group, &format!("ScriptFieldGroupTitle_{id}_{}", field.name), name, pk::HI, (width - 2.0 * ROW_PAD).max(24.0));
                    group
                })
            });
            build_field(tree, app, state, parent, width, entity, slot, field);
        }
    } else {
        for saved in &slot.fields {
            let text = format!("{} · {} = {}", saved.name, ScriptFieldType::of(&saved.value).as_str(), describe(&saved.value));
            let row = card(tree, body, "ScriptProtectedField", hex(0x222222), hex(0x303030));
            wrapped(tree, row, "ScriptProtectedField::lbl", &text, pk::MUTED, width - 32.0);
        }
    }

    if let Some(fault) = fault {
        let log = state.script_ui.fault_logs.get(&key);
        diagnostic(tree, state, body, width, id, fault, log.map(|log| &log.origin), true);
    } else if !missing && let Some(ScriptError::Fault(fault)) = compile {
        diagnostic(tree, state, body, width, id, fault, None, false);
    }
    if let Some(schema) = schema {
        let orphans: Vec<_> = slot.fields.iter().filter(|saved| !schema.fields.iter().any(|field| field.name == saved.name)).collect();
        if orphans.is_empty() { return; }
        let container = card(tree, body, &format!("ScriptOrphans_{id}"), hex(0x2B2316), pk::WARN);
        let expanded = state.script_ui.orphans.get(&key).copied().unwrap_or(orphans.len() <= 4);
        let row = kit::row(tree, "ScriptOrphans::head", 24.0, 4.0, [0.0; 2]);
        tree.add_child(container, row);
        button(tree, state, row, &format!("Fold_ScriptOrphans_{id}"), &format!("Orphaned Saved Fields ({})", orphans.len()), Some(if expanded { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }), None, true);
        let prune_row = if narrow { container } else { row };
        button(tree, state, prune_row, &format!("ScriptOrphanPrune_{id}"), "Prune All", None, None, structure_editable);
        if expanded {
            for saved in orphans {
                wrapped(tree, container, "ScriptOrphan::value", &format!("{} · {} = {}", saved.name, ScriptFieldType::of(&saved.value).as_str(), describe(&saved.value)), pk::MUTED, width - 32.0);
                button(tree, state, container, &format!("ScriptOrphanDel_{id}_{}", saved.name), "Remove", None, None, structure_editable);
            }
        }
    }
}

fn reload_card(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, id: u32, receipt: &ScriptReloadReceipt) {
    let (fill, tint) = match &receipt.state {
        ScriptReloadState::Pending(_) => (DRIFT, pk::WARN),
        ScriptReloadState::Applied { .. } => (hex(0x1B2E24), pk::OK),
        ScriptReloadState::Rejected(failure) if failure.stage == ScriptReloadStage::SharedGlobal => (DRIFT, pk::WARN),
        ScriptReloadState::Rejected(_) => (FAULT, pk::ERR),
    };
    let card = card(tree, parent, &format!("ScriptReloadStatus_{id}"), fill, tint);
    let width = (width - 32.0).max(24.0);
    wrapped(tree, card, "ScriptReloadStatus::state", &script_ui::reload_label(receipt), tint, width);
    let slots = script_ui::reload_slots(app, receipt);
    if !slots.is_empty() { wrapped(tree, card, "ScriptReloadStatus::slots", &slots, pk::TEXT, width); }
    if let ScriptReloadState::Rejected(failure) = &receipt.state {
        let fault = &failure.fault;
        let source = fault.location.as_ref().map_or_else(|| fault.script_path.clone(), |loc| {
            if loc.col == 0 { format!("{}:{}", loc.script_path, loc.line) } else { format!("{}:{}:{}", loc.script_path, loc.line, loc.col) }
        });
        wrapped(tree, card, "ScriptReloadStatus::source", &source, pk::TEXT, width);
        wrapped(tree, card, "ScriptReloadStatus::message", &fault.message, pk::TEXT, width);
        if let Some(loc) = &fault.location && loc.line > 0 {
            button(tree, state, card, &format!("ScriptReloadSource_{id}"), "Open Source", Some(ic::FILE_CODE_2), None, true);
        }
    }
}

fn build_field(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, entity: Entity, slot: &ScriptSlot, field: &ScriptFieldSchema) {
    let id = slot.slot_id;
    let name = &field.name;
    let old = actions::saved(slot, name);
    let mismatch = old.is_some_and(|value| ScriptFieldType::of(value) != field.field_type);
    let value = if mismatch { &field.default } else { old.unwrap_or(&field.default) };
    let changed = value != &field.default;
    let parent = if let Some(old) = old.filter(|_| mismatch) {
        let card = card(tree, parent, "ScriptTypeMismatch", DRIFT, pk::WARN);
        wrapped(tree, card, "ScriptTypeMismatch::heading", &format!("{} · Type Changed (Declared: {})", field.inspector_label(), field.field_type.as_str()), pk::WARN, width - 32.0);
        wrapped(tree, card, "ScriptTypeMismatch::value", &format!("Saved: {} ({}) → Runtime uses default: {}", ScriptFieldType::of(old).as_str(), describe(old), describe(&field.default)), pk::TEXT, width - 32.0);
        card
    } else { parent };
    let kind = field.data_schema.as_deref().or_else(|| field.component_type.map(|component| component.as_str())).unwrap_or(field.field_type.as_str());
    let target = FieldTarget { entity, slot: id, name: name.clone(), axis: None, element: None };
    let authored = !field.inspector.read_only && actions::scene_owner(app, entity) && !(state.is_playing && field.data_schema.is_some());
    let editable = authored && (!state.is_playing || !mismatch);
    if let Some(len) = value.list_len() {
        lists::build(tree, app, state, parent, width, slot, field, &target, value, len, changed, editable);
    } else {
        let narrow = width < 260.0;
        let row = property(tree, parent, &format!("ScriptProperty_{id}_{name}"), field.inspector_label(), kind, narrow, changed, value_height(value, narrow));
        build_value(tree, app, state, row, width, narrow, field, target, value, editable);
        button(tree, state, row, &format!("ScriptFieldReset_{id}_{name}"), "", Some(ic::ROTATE_CCW), Some(22.0), authored && changed);
    }
    if mismatch { button(tree, state, parent, &format!("ScriptFieldAdopt_{id}_{name}"), "Adopt Default", None, None, authored && !state.is_playing); }
    field_metadata::hints(tree, parent, width, id, field, value);
}

fn value_axes(value: &Value) -> &[f32] {
    match value { Value::Vec2(values) => values, Value::Vec3(values) => values, _ => &[] }
}

fn value_height(value: &Value, narrow: bool) -> f32 {
    let axes = value_axes(value).len();
    if narrow && axes > 0 { 22.0 * axes as f32 + (axes - 1) as f32 * 2.0 } else { 24.0 }
}

fn build_value(tree: &mut UiTree, app: &App, state: &EditorState, row: UiNodeId, width: f32, narrow: bool, field: &ScriptFieldSchema, target: FieldTarget, value: &Value, editable: bool) {
    let input = target.id();
    let suffix = target.suffix();
    let axes = value_axes(value);
    if !axes.is_empty() {
        let group = tree.spawn(format!("{input}::axes"), WidgetKind::Panel, UiStyle { direction: if narrow { FlexDir::Column } else { FlexDir::Row }, width: Some(0.0), flex_grow: 1.0, gap: 2.0, ..Default::default() });
        tree.add_child(row, group);
        for (axis, value) in axes.iter().enumerate() {
            let target = FieldTarget { axis: Some(axis), ..target.clone() };
            input_box(tree, state, group, DraftTarget::Field(target), &fmt_num(*value), Some(axis), false, editable);
        }
    } else {
        let locate = |tree: &mut UiTree, enabled| {
            let compact = width < 320.0;
            button(tree, state, row, &format!("ScriptFieldPing_{suffix}"), if compact { "" } else { "Locate" }, Some(ic::SEARCH), compact.then_some(22.0), enabled);
        };
        match value {
            Value::Vec2(_) | Value::Vec3(_) => unreachable!(),
            Value::Bool(value) => toggle(tree, state, row, &input, *value, 16.0, editable || !field.inspector.read_only && target.element.is_none() && actions::scene_owner(app, target.entity)),
            Value::I32(value) => {
                input_box(tree, state, row, DraftTarget::Field(target), &value.to_string(), None, false, editable);
                button(tree, state, row, &format!("ScriptDec_{suffix}"), "", Some(ic::MINUS), Some(22.0), editable);
                button(tree, state, row, &format!("ScriptInc_{suffix}"), "", Some(ic::PLUS), Some(22.0), editable);
            }
            Value::F32(value) => input_box(tree, state, row, DraftTarget::Field(target), &fmt_num(*value), None, false, editable),
            Value::Str(value) => input_box(tree, state, row, DraftTarget::Field(target), value, None, true, editable),
            Value::Color(color) => {
                let swatch = crate::insp_widgets::color_swatch_btn(tree, state, &input, *color);
                let style = tree.get(swatch).unwrap().style;
                tree.set_style(swatch, UiStyle { direction: FlexDir::Row, gap: 4.0, align_items: Some(Align::Center), ..style });
                let rgba = color.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
                let hex = format!("#{:02X}{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2], rgba[3]);
                let label = kit::text(tree, format!("{input}::hex"), &hex, 10.0, pk::HI, FontKind::Mono, Some(58.0));
                tree.add_child(swatch, label);
                tree.add_child(row, swatch);
                focus(tree, state, swatch, editable);
            }
            Value::EntityRef(reference) => {
                let entity = actions::entity_ref(app, *reference);
                let stable = match reference { ScriptEntityRef::Unassigned => None, ScriptEntityRef::Entity(id) | ScriptEntityRef::Missing(id) | ScriptEntityRef::Bound { stable_id: id, .. } => Some(*id) };
                let missing_component = entity.is_some_and(|entity| field.component_type.is_some_and(|component| !actions::has_component(app, entity, component)));
                let kind = field.component_type.map_or("Entity", |component| component.as_str());
                let text = match (entity, stable) {
                    (Some(_), Some(id)) if missing_component => format!("Missing Component ({kind}, stable #{id})"),
                    (Some(entity), Some(id)) if field.component_type.is_some() => format!("{} (#{id}) · {kind}", actions::entity_name(app, entity)),
                    (Some(entity), _) => format!("{} (#{})", actions::entity_name(app, entity), me_scene::record_id(&app.world, entity)),
                    (_, Some(id)) => format!("Missing Entity (stable #{id})"),
                    _ => format!("None ({kind})"),
                };
                if editable && !state.locked_entities.contains(&target.entity.to_bits()) {
                    tree.get_mut(row).unwrap().name = assets::entity_drop_marker(target.entity);
                }
                picker(tree, state, row, &format!("ScriptField_Entity_{suffix}"), &text, missing_component || stable.is_some() && entity.is_none(), editable, Some(ic::CROSSHAIR));
                locate(tree, entity.is_some());
            }
            Value::AssetRef { guid, path } => {
                let resolved = super::script_data::resolve(state, field.data_schema.as_deref(), *guid, path);
                let filename = Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path);
                let broken = resolved.is_none() && (guid.is_some() || !path.is_empty());
                let kind = field.data_schema.as_deref().unwrap_or("Asset");
                let text = if broken { format!("Missing {kind} ({filename})") } else { resolved.as_deref().and_then(Path::file_name).map_or_else(|| format!("None ({kind})"), |name| name.to_string_lossy().into_owned()) };
                if editable && !state.locked_entities.contains(&target.entity.to_bits()) {
                    tree.get_mut(row).unwrap().name = assets::asset_drop_marker(target.entity);
                }
                picker(tree, state, row, &format!("ScriptField_Asset_{suffix}"), &text, broken, editable, None);
                locate(tree, resolved.is_some());
            }
            _ => unreachable!("script list items are scalar"),
        }
    }
}

fn property(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, kind: &str, narrow: bool, changed: bool, input_h: f32) -> UiNodeId {
    let group = column(tree, &format!("{id}::group"), 2.0, 0.0);
    tree.add_child(parent, group);
    let controls = kit::row(tree, format!("{id}::inputs"), input_h, 4.0, [5.0, 0.0]);
    let text = if narrow { format!("{label}  ·  {kind}") } else { label.to_owned() };
    let label_tint = if changed { pk::HI } else { pk::MUTED };
    if narrow {
        let labels = kit::row(tree, format!("{id}::labels"), 16.0, 0.0, [5.0, 0.0]);
        let label = kit::text_grow(tree, format!("{id}::lbl"), &text, 11.0, label_tint, FontKind::Sans);
        tree.add_child(labels, label);
        tree.add_child(group, labels);
    } else {
        let label = kit::text(tree, format!("{id}::lbl"), &text, 11.5, label_tint, FontKind::Sans, Some(LABEL_W));
        tree.add_child(controls, label);
    }
    tree.add_child(group, controls);
    if changed {
        let marker = tree.spawn(format!("{id}::override"), WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(3.0), height: Some(input_h + if narrow { 18.0 } else { 0.0 }), fill_color: pk::PINK, ..Default::default() });
        tree.add_child(group, marker);
    }
    controls
}

fn input_box(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, target: DraftTarget, value: &str, axis: Option<usize>, string: bool, enabled: bool) {
    let id = target.id();
    let draft = state.script_ui.draft.as_ref().filter(|draft| enabled && draft.target == target && state.focused_input == FocusedInput::InspectorScript);
    let priority_error = matches!(target, DraftTarget::ExecutionPriority(entity, slot) if enabled && state.script_ui.priority_error == Some((entity, slot)));
    let input = kit::search_box(tree, &id, draft.map_or(value, |draft| &draft.text), "", draft.is_some(), &state.ime_preedit);
    let style = tree.get(input).unwrap().style;
    tree.set_style(input, UiStyle {
        height: Some(if axis.is_some() { 22.0 } else { 24.0 }),
        border_width: if draft.is_some() { 1.5 } else { 1.0 },
        border_color: if priority_error || state.script_ui.flashing(&id) { pk::ERR } else if draft.is_some() { pk::PINK } else if state.hovered == id { pk::MUTED } else { pk::INPUT_BORDER },
        text_color: if !enabled && matches!(target, DraftTarget::ExecutionPriority(..)) { pk::MUTED } else if draft.is_some() { pk::WHITE } else { pk::HI },
        ..style
    });
    if let Some(axis) = axis {
        let label = kit::text(tree, format!("{id}::axis"), ["X", "Y", "Z"][axis], 10.5, [pk::ERR, pk::OK, pk::INFO][axis], FontKind::Mono, Some(12.0));
        tree.add_child(input, label);
        let style = tree.get(input).unwrap().style;
        let width = if tree.get(parent).unwrap().style.direction == FlexDir::Column { None } else { style.width };
        tree.set_style(input, UiStyle { width, pad: Some([19.0, 0.0, 4.0, 0.0]), ..style });
        let s = tree.get(label).unwrap().style;
        tree.set_style(label, UiStyle { absolute_pos: Some([4.0, 3.0]), ..s });
    }
    tree.add_child(parent, input);
    focus(tree, state, input, enabled);
    if priority_error { tree.set_style(input, UiStyle { border_color: pk::ERR, ..tree.get(input).unwrap().style }); }
    if string && let Some(draft) = draft {
        let counter = kit::text(tree, format!("{id}::bytes"), &format!("{}/16384B", draft.text.len()), 9.0, pk::MUTED, FontKind::Mono, Some(64.0));
        tree.add_child(parent, counter);
    }
}

fn diagnostic(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, id: u32, fault: &ScriptFault, origin: Option<&me_script::ScriptLogOrigin>, runtime: bool) {
    let color = pk::ERR;
    let card = card(tree, parent, &format!("ScriptDiagnostic_{id}"), if runtime { FAULT } else { hex(0x2E1A1E) }, color);
    let at = fault.location.as_ref().map_or_else(|| fault.script_path.clone(), |at| format!("{}:{}:{}", at.script_path, at.line, at.col));
    wrapped(tree, card, "ScriptDiagnostic::location", &format!("{:?} at {at}", fault.kind), color, width - 32.0);
    let message = origin.map_or_else(|| fault.message.clone(), |origin| format!("{} · frame {}\n{}", origin.hook, origin.frame, fault.message));
    wrapped(tree, card, "ScriptDiagnostic::message", &message, pk::TEXT, width - 32.0);
    if runtime {
        wrapped(tree, card, "ScriptDiagnostic::rollback", "Uncommitted writes rolled back · Halted until Stop", pk::MUTED, width - 32.0);
    }
    button(tree, state, card, &format!("ScriptJumpConsole_{id}"), "Jump to Console", None, None, true);
    if !runtime {
        if let Some(loc) = &fault.location {
            let path = state.rel_path(Path::new(&loc.script_path));
            let source = creator_source::lookup(state, &path);
            let label = if source.is_some() { "Edit TypeScript".to_owned() }
                else if width < 260.0 { format!("VS Code :{}:{}", loc.line, loc.col) } else { format!("Open in VS Code :{}:{}", loc.line, loc.col) };
            button(tree, state, card, &format!("ScriptOpenIde_{id}"), &label, Some(ic::FILE_CODE_2), None, source.is_none_or(|source| source.available()));
        }
        button(tree, state, card, &format!("ScriptReload_{id}"), "Reload Schema", None, None, true);
    }
}

pub(crate) fn column(tree: &mut UiTree, id: &str, gap: f32, pad: f32) -> UiNodeId {
    tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap, padding: pad, flex_shrink: 0.0, ..Default::default() })
}

fn card(tree: &mut UiTree, parent: UiNodeId, id: &str, fill: [f32; 4], border: [f32; 4]) -> UiNodeId {
    let card = column(tree, &format!("{id}::card"), 3.0, 5.0);
    let s = tree.get(card).unwrap().style;
    tree.set_style(card, UiStyle { fill_color: fill, border_color: border, border_width: 1.0, corner_radius: 3.0, ..s });
    tree.add_child(parent, card);
    card
}

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, icon: Option<char>, width: Option<f32>, enabled: bool) {
    let tint = if enabled { pk::HI } else { pk::DIM };
    let button = kit::text_btn(tree, state, id, icon, text, false, 22.0, true, false, tint);
    let style = tree.get(button).unwrap().style;
    tree.set_style(button, UiStyle { width: width.or(style.width), padding: 0.0, pad: width.map(|_| [2.0, 0.0, 2.0, 0.0]).or(style.pad), flex_shrink: 1.0, clip_children: true, ..style });
    tree.add_child(parent, button);
    focus(tree, state, button, enabled);
}

fn toggle(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, checked: bool, size: f32, enabled: bool) {
    let box_id = format!("{id}::box");
    let toggle = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle { width: Some(22.0), height: Some(24.0), align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() });
    tree.get_mut(toggle).unwrap().accessible_label = Some(if checked { "Disable Script" } else { "Enable Script" }.into());
    let checkbox = checkbox_box(tree, &box_id, checked);
    let s = tree.get(checkbox).unwrap().style;
    tree.set_style(checkbox, UiStyle { width: Some(size), height: Some(size), ..s });
    tree.add_child(toggle, checkbox);
    tree.add_child(parent, toggle);
    focus(tree, state, toggle, enabled);
}

fn picker(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, broken: bool, enabled: bool, icon: Option<char>) -> UiNodeId {
    let node = picker_field(tree, state, id, icon.map(|icon| (icon, if broken { pk::ERR } else { pk::MUTED })), text, false);
    let s = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { height: Some(24.0), border_color: if broken { pk::ERR } else if !enabled { hex(0x303030) } else { s.border_color }, fill_color: if enabled { s.fill_color } else { hex(0x222222) }, clip_children: true, ..s });
    tree.add_child(parent, node);
    focus(tree, state, node, enabled);
    node
}

fn focus(tree: &mut UiTree, state: &EditorState, node: UiNodeId, enabled: bool) {
    let item = tree.get(node).unwrap();
    if enabled && (item.name.starts_with("Script") || item.name.starts_with("Fold_Script")) {
        state.script_ui.focus_order.borrow_mut().push(item.name.clone());
        if state.focus_panel == crate::state::FocusPanel::Inspector && state.script_ui.keyboard.as_deref() == Some(&item.name) {
            let s = item.style;
            tree.set_style(node, UiStyle { border_width: 1.5, border_color: if state.script_ui.flashing(&item.name) { pk::ERR } else { pk::PINK }, ..s });
        }
    }
}

pub(crate) fn wrapped(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    for (index, part) in text.lines().flat_map(|line| wrap_line(line, width)).enumerate() {
        let node = kit::text(tree, format!("{id}::{index}"), &part, 11.0, color, FontKind::Sans, Some(width.max(1.0)));
        tree.add_child(parent, node);
    }
}

fn wrap_line(line: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in line.split_whitespace() {
        let next = if current.is_empty() { word.to_owned() } else { format!("{current} {word}") };
        if kit::measure(&next, 11.0, FontKind::Sans) <= width {
            current = next;
        } else {
            if !current.is_empty() { lines.push(std::mem::take(&mut current)); }
            for character in word.chars() {
                current.push(character);
                if current.len() > character.len_utf8() && kit::measure(&current, 11.0, FontKind::Sans) > width {
                    current.pop();
                    lines.push(std::mem::take(&mut current));
                    current.push(character);
                }
            }
        }
    }
    lines.push(current);
    lines
}

fn source_controls(tree: &mut UiTree, state: &EditorState, body: UiNodeId, source: &creator_source::Source, [edit, copy, find]: [&str; 3], width: f32) {
    use creator_source::Source;
    let (message, color) = match source {
        Source::Ready(path) => (path.clone(), pk::TEXT),
        Source::Missing(path) => (format!("Missing or linked TypeScript source: {path}"), pk::WARN),
        Source::Invalid(issue) => (issue.to_string(), pk::WARN),
    };
    wrapped(tree, body, &format!("{edit}::path"), &message, color, width - 2.0 * ROW_PAD);
    if !source.available() { return; }
    let parent = if width < 270.0 { body } else {
        let row = kit::row(tree, format!("{edit}::actions"), 24.0, 4.0, [0.0; 2]);
        tree.add_child(body, row);
        row
    };
    button(tree, state, parent, edit, "Edit TypeScript", Some(ic::FILE_CODE_2), None, true);
    button(tree, state, parent, copy, "Copy Source Path", None, None, true);
    button(tree, state, body, find, "Find TypeScript in Bundle", Some(ic::SEARCH), None, true);
}

pub(crate) fn asset_summary(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, path: &Path, width: f32) {
    let card = column(tree, "ScriptSchemaCard", 3.0, ROW_PAD);
    tree.add_child(parent, card);
    let narrow = (width < 260.0).then_some((width - 2.0 * ROW_PAD).max(22.0));
    let path = state.rel_path(path);
    if let Some(source) = creator_source::lookup(state, &path) {
        wrapped(tree, card, "CreatorGeneratedAsset", "Generated JavaScript · Read-only preview", pk::MUTED, width - 16.0);
        source_controls(tree, state, card, &source, ["AssetEditTypeScript", "AssetCopyTypeScript", "AssetFindTypeScript"], width);
    } else {
        button(tree, state, card, "AssetOpenScriptCodeBtn", "Open in Code Editor", Some(ic::FILE_CODE_2), narrow, true);
        button(tree, state, card, "AssetOpenScriptExternalBtn", "Open in VS Code", Some(ic::MAXIMIZE_2), narrow, true);
    }
    button(tree, state, card, "DbgRebuildCacheBtn", if narrow.is_some() { "Rebuild Cache" } else { "Rebuild Script Cache" }, Some(ic::REFRESH_CW), narrow, !state.is_playing);
    button(tree, state, card, "AssetReloadSchemaBtn", "Reload Schema", Some(ic::ROTATE_CCW), narrow, true);
    match state.script_ui.read_schema(&state.project_root, None, &path, None, !state.is_playing).result {
        Ok(schema) => {
            if schema.fields.is_empty() { wrapped(tree, card, "ScriptSchemaCard::fields", "No exported fields", pk::MUTED, width - 16.0); }
            for field in schema.fields {
                let text = format!("{} · {} = {}", field.name, field.field_type.as_str(), describe(&field.default));
                wrapped(tree, card, "ScriptSchemaCard::field", &text, pk::TEXT, width - 16.0);
            }
        }
        Err(error) => {
            tree.set_style(card, UiStyle { fill_color: hex(0x2E1A1E), ..tree.get(card).unwrap().style });
            wrapped(tree, card, "ScriptSchemaCard::error", &error.to_string(), pk::ERR, width - 16.0);
        }
    }
}

pub(crate) fn describe(value: &Value) -> String {
    if let Some(len) = value.list_len() { return format!("{len} items"); }
    match value {
        Value::Str(string) => format!("{string:?}"),
        Value::Bool(value) => value.to_string(),
        Value::I32(value) => value.to_string(),
        Value::F32(value) => fmt_num(*value),
        Value::Vec2(value) => format!("{value:?}"),
        Value::Vec3(value) => format!("{value:?}"),
        Value::Color(value) => format!("{value:?}"),
        Value::EntityRef(value) => format!("{value:?}"),
        Value::AssetRef { path, .. } => path.clone(),
        _ => unreachable!("script list size is reported above"),
    }
}
