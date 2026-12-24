//! Localization bindings and translation diagnostics for the Canvas Inspector.

use crate::{kit, localization_actions as actions, state::{EditorState, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_asset::string_table::{self, StringTableEntry, StringTableSource};
use me_ecs::{Entity, World};
use me_scene::{CanvasBindingSlot as Slot, LocalizedParamValue as Param, LocalizedTextBinding as Binding, UiDropdown, UiText};
use me_script::localization_api::Resolution;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::collections::BTreeSet;
use winit::keyboard::KeyCode;

pub(crate) const CYAN: [f32; 4] = pk::IC_CANVAS;
const SEARCH: &str = "LocKeyPickerSearchInput";
const PAGE: usize = 8;

pub(crate) fn column(tree: &mut UiTree, parent: UiNodeId, id: &str, color: [f32; 4]) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 3.0, pad: Some([4.0; 4]), fill_color: color,
        flex_shrink: 0.0, clip_children: true, ..Default::default() });
    tree.add_child(parent, node);
    node
}

pub(crate) fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) -> UiNodeId {
    let node = kit::text_grow(tree, id, text, 11.0, color, FontKind::Sans);
    if tree.get(parent).unwrap().style.direction == FlexDir::Column {
        let style = tree.get(node).unwrap().style;
        tree.set_style(node, UiStyle { width: None, flex_grow: 0.0, flex_shrink: 0.0, ..style });
    }
    tree.add_child(parent, node);
    node
}

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], enabled: bool) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, text, false, 23.0, true, false, if enabled { color } else { pk::MUTED });
    let style = tree.get(node).unwrap().style;
    let in_row = tree.get(parent).unwrap().style.direction == FlexDir::Row;
    tree.set_style(node, UiStyle { width: in_row.then_some(0.0), flex_grow: if in_row { 1.0 } else { 0.0 }, flex_shrink: 0.0, clip_children: true,
        border_width: if state.hovered == id && enabled { 1.5 } else { 1.0 }, border_color: if state.hovered == id && enabled { pk::PINK } else { pk::INPUT_BORDER }, ..style });
    if !enabled { tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
    tree.add_child(parent, node);
    node
}

pub(crate) fn input(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, value: &str, placeholder: &str, invalid: bool, enabled: bool) -> UiNodeId {
    let (value, focused) = actions::field_value(state, id, value);
    if !enabled { return label(tree, parent, &format!("{id}::readonly"), if value.is_empty() { placeholder } else { value }, pk::MUTED); }
    let node = kit::search_box(tree, id, value, placeholder, focused, &state.ime_preedit);
    let style = tree.get(node).unwrap().style;
    let in_row = tree.get(parent).unwrap().style.direction == FlexDir::Row;
    tree.set_style(node, UiStyle { width: in_row.then_some(0.0), flex_grow: if in_row { 1.0 } else { 0.0 }, flex_shrink: 0.0,
        border_width: if focused { 1.5 } else { 1.0 }, border_color: if invalid { pk::ERR } else { style.border_color }, ..style });
    tree.add_child(parent, node);
    node
}

pub(crate) fn literal_visible(state: &EditorState, world: &World, entity: Entity, value: &UiText, tree: &mut UiTree, parent: UiNodeId) -> bool {
    if !world.get::<Binding>(entity).is_some_and(|binding| binding.enabled) { return true; }
    button(tree, state, parent, "Fold_UiTextAuthorLiteral", &format!("Author Literal: {}", value.text), pk::MUTED, true);
    state.localization_authoring.literal_open
}

pub(crate) fn resolution(world: &World, owner: Entity) -> Option<Resolution> {
    let binding = world.get::<Binding>(owner).filter(|binding| binding.enabled)?;
    let literal = &world.get::<UiText>(owner)?.text;
    Some(me_ui_bridge::canvas_localization::resolve_binding(actions::catalog(world)?, actions::locale(world), binding, literal))
}

fn resolved_entry(world: &World, owner: Entity) -> Option<(&StringTableSource, &StringTableEntry)> {
    let binding = world.get::<Binding>(owner)?;
    actions::catalog(world)?.entry(binding.table.as_ref(), binding.entry_id, &binding.key)
}

pub(crate) fn text_binding(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let world = &app.world;
    let binding = world.get::<Binding>(entity).cloned().unwrap_or_default();
    let active = binding.enabled;
    let editable = !state.is_playing;
    button(tree, state, parent, "Chk_UiTextLocalize", if active { "✓ Localize Text" } else { "Localize Text" }, if active { CYAN } else { pk::TEXT }, editable);
    if !active { return; }
    let narrow = crate::insp_widgets::inspector_available_width(tree, parent) < 260.0;
    let group = column(tree, parent, "UiTextLocGroup", pk::INPUT);
    let style = tree.get(group).unwrap().style;
    tree.set_style(group, UiStyle { pad: Some(if narrow { [0.0, 4.0, 0.0, 4.0] } else { [8.0, 4.0, 4.0, 4.0] }), ..style });
    let bar = tree.spawn("UiTextLocGroup::BindBar", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(3.0), height: Some(24.0), corner_radius: 0.0, fill_color: CYAN, ..Default::default() });
    tree.add_child(group, bar);
    // Keep the picker inset for the accent bar and give the narrow parameter rows the full section width.
    let picker = if narrow {
        let picker = column(tree, group, "UiTextLocGroup::picker", pk::CLEAR);
        let style = tree.get(picker).unwrap().style;
        tree.set_style(picker, UiStyle { pad: Some([8.0, 0.0, 4.0, 0.0]), ..style });
        picker
    } else { group };
    let table = resolved_entry(world, entity).map(|(source, _)| source.table.table_name.as_str()).or_else(|| binding.table.as_ref().map(|reference| reference.path.as_str()));
    button(tree, state, picker, "Pick_UiTextLocTable", &format!("Table · {}", table.unwrap_or("Auto (Project Tables Order)")), CYAN, editable);
    let key = resolved_entry(world, entity).map_or(binding.key.as_str(), |(_, entry)| entry.key.as_str());
    let entry = binding.entry_id.map_or_else(|| if key.is_empty() { "Pick an entry".into() } else { format!("{key} (by key)") }, |id| format!("{key} (#{id})"));
    button(tree, state, picker, "Pick_UiTextLocKey", &entry, CYAN, editable);
    let row = kit::row(tree, "UiTextLocGroup::actions", 23.0, 2.0, [0.0; 2]);
    tree.add_child(picker, row);
    button(tree, state, row, "Btn_UiTextPingLocTable", "Locate", pk::TEXT, table.is_some());
    button(tree, state, row, "Btn_UiTextLocateLocEntry", "Entry", pk::TEXT, resolved_entry(world, entity).is_some());
    button(tree, state, row, "Btn_UiTextLocClear", "Clear", pk::TEXT, editable);
    let result = resolution(world, entity);
    params(tree, state, group, world, entity, &binding, result.as_ref());
    if let Some(result) = &result {
        trace(tree, state, group, world, &binding, result);
        if result.level == 5 { missing_key_card(tree, state, parent, world, &binding, result); }
    }
}

pub(crate) fn param_text(value: &Param) -> String {
    match value { Param::Text(text) => text.clone(), Param::Int(value) => value.to_string(), Param::Float { value, precision } => format!("{:.precision$}", if *value == 0.0 { 0.0 } else { *value }, precision = (*precision).min(6) as usize) }
}

fn params(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, world: &World, owner: Entity, binding: &Binding, result: Option<&Resolution>) {
    let body = column(tree, parent, "UiTextLocParamsList", pk::CLEAR);
    let narrow = crate::insp_widgets::inspector_available_width(tree, body) < 260.0;
    if narrow {
        let style = tree.get(body).unwrap().style;
        tree.set_style(body, UiStyle { pad: Some([0.0, 4.0, 0.0, 4.0]), ..style });
    }
    let editable = !state.is_playing;
    let mut keys: BTreeSet<String> = binding.params.keys().cloned().collect();
    let mut active = BTreeSet::new();
    if let Some((_, entry)) = resolved_entry(world, owner) {
        for (locale, template) in &entry.translations {
            let _ = string_table::visit_template(template, |_| {}, |param| { keys.insert(param.to_owned()); if result.is_some_and(|result| result.locale.as_ref() == Some(locale)) { active.insert(param.to_owned()); } });
        }
    }
    let missing = result.map_or(0, |value| value.missing_params.len());
    label(tree, body, "UiTextLocParamsList::heading", &format!("Parameters ({} bound · {missing} missing)", binding.params.len()), pk::HI);
    if let Some(result) = result.filter(|result| !result.missing_params.is_empty()) {
        button(tree, state, body, "Btn_LocParamFillAll", "[+ Bind All Missing]", pk::WARN, editable);
        let caption = "[+ Bind]";
        let bind_width = kit::text_btn_width(caption, false, false);
        for name in result.missing_params.iter().collect::<BTreeSet<_>>() {
            let id = format!("LocMissingParamRow_{name}");
            let row = tree.spawn(&id, WidgetKind::Panel, UiStyle { direction: if narrow { FlexDir::Column } else { FlexDir::Row },
                gap: 4.0, pad: Some([6.0, 4.0, 4.0, 4.0]), align_items: (!narrow).then_some(me_ui::Align::Center), flex_shrink: 0.0, ..Default::default() });
            tree.add_child(body, row);
            let bar = tree.spawn(format!("{id}::bar"), WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(2.0), height: Some(24.0), corner_radius: 0.0, fill_color: pk::WARN, ..Default::default() });
            tree.add_child(row, bar);
            let message = tree.spawn(format!("{id}::notice"), WidgetKind::Panel, UiStyle { width: (!narrow).then_some(0.0), flex_grow: if narrow { 0.0 } else { 1.0 }, gap: 0.0, ..Default::default() });
            tree.add_child(row, message);
            let inner = crate::sprite_authoring_ui::inner_width(tree, row);
            let message_width = if narrow { inner } else { inner - bind_width - 4.0 };
            // The shared label adds two pixels to its measured text width.
            let message_width = (message_width - 2.0).max(1.0);
            crate::canvas_binding_ui::wrapped_label(tree, message, &format!("{id}::message"), &format!("⚠ {{{name}}} — Unbound (renders literal \"{{{name}}}\")"), pk::WARN, message_width);
            let actions = if narrow {
                let actions = tree.spawn(format!("{id}::actions"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, justify: Some(me_ui::Align::End), ..Default::default() });
                tree.add_child(row, actions);
                actions
            } else { row };
            let bind = button(tree, state, actions, &format!("Btn_LocParamBind_{name}"), caption, pk::WARN, editable);
            let style = tree.get(bind).unwrap().style;
            tree.set_style(bind, UiStyle { width: Some(bind_width), flex_grow: 0.0, ..style });
        }
    }
    for name in keys {
        if result.is_some_and(|result| result.missing_params.contains(&name)) { continue; }
        let row = kit::row(tree, format!("UiTextLocParam_{name}::row"), 23.0, 2.0, [0.0; 2]);
        tree.add_child(body, row);
        label(tree, row, &format!("UiTextLocParam_{name}::name"), &format!("{{{name}}}"), if active.contains(&name) { CYAN } else { pk::MUTED });
        if let Some(value) = binding.params.get(&name) {
            let kind = match value { Param::Text(_) => "Text", Param::Int(_) => "Int", Param::Float { .. } => "Float" };
            button(tree, state, row, &format!("Drop_LocParamType_{name}"), kind, pk::TEXT, editable);
            button(tree, state, row, &format!("Btn_LocParamDel_{name}"), "✕", pk::TEXT, editable);
            let field = format!("Input_LocParamVal_{name}");
            if let Param::Float { precision, .. } = value {
                let values = kit::row(tree, format!("UiTextLocParam_{name}::values"), 24.0, 4.0, [0.0; 2]);
                tree.add_child(body, values);
                input(tree, state, values, &field, &param_text(value), "Value", false, editable);
                let precision_parent = if narrow {
                    let slot = kit::row(tree, format!("UiTextLocParam_{name}::precision"), 24.0, 0.0, [0.0; 2]);
                    let style = tree.get(slot).unwrap().style;
                    tree.set_style(slot, UiStyle { width: Some(56.0), ..style });
                    tree.add_child(values, slot);
                    slot
                } else { values };
                let id = format!("Input_LocParamPrec_{name}");
                let node = input(tree, state, precision_parent, &id, &precision.to_string(), "", false, editable);
                let caption = kit::text(tree, format!("{id}::caption"), "Prec", 11.0, pk::MUTED, FontKind::Sans, None);
                let caption_style = tree.get(caption).unwrap().style;
                let left = 6.0 + caption_style.width.unwrap_or_default() + 3.0;
                tree.set_style(caption, UiStyle { absolute_pos: Some([6.0, 0.0]), height: Some(24.0), hit_test_transparent: true, ..caption_style });
                let style = tree.get(node).unwrap().style;
                tree.set_style(node, UiStyle { height: Some(24.0), pad: Some([left, 0.0, 4.0, 0.0]), clip_children: true, ..style });
                tree.add_child(node, caption);
            } else { input(tree, state, body, &field, &param_text(value), "Value", false, editable); }
            if matches!(value, Param::Text(text) if text.contains(['{', '}'])) {
                label(tree, body, &format!("UiTextLocParam_{name}::literal"), "Literal (1-pass, no recursion)", CYAN);
            }
        } else {
            button(tree, state, row, &format!("Btn_LocParamBind_{name}"), "Bind", pk::WARN, editable);
        }
    }
    let (_, open) = actions::field_value(state, "Input_LocParamNewName", "");
    if open { input(tree, state, body, "Input_LocParamNewName", "", "Parameter name", false, editable); }
    else { button(tree, state, body, "Btn_LocParamAddCustom", "+ Add Param", pk::TEXT, editable); }
}

fn trace(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, world: &World, binding: &Binding, result: &Resolution) {
    let (stage, color, background) = match result.level {
        1 => ("L1 Exact Match", pk::OK, [0.086, 0.173, 0.133, 1.0]),
        2 => ("L2 Fallback Chain", pk::INFO, [0.086, 0.141, 0.212, 1.0]),
        3 => ("L3 Parent Tag", pk::INFO, [0.086, 0.141, 0.212, 1.0]),
        4 => ("L4 Default Locale", pk::INFO, [0.086, 0.141, 0.212, 1.0]),
        5 => ("L5 Missing Key or Table", pk::ERR, [0.165, 0.086, 0.098, 1.0]),
        _ => ("Author Literal", pk::TEXT, pk::INPUT),
    };
    let body = column(tree, parent, "UiTextLocTraceCard", background);
    label(tree, body, "UiTextLocTraceCard::stage", &format!("{stage} · {}", result.locale.as_deref().unwrap_or_else(|| actions::locale(world))), color);
    for (index, (level, locale)) in result.attempts.iter().enumerate() {
        label(tree, body, &format!("UiTextLocTraceCard::step{index}"), &format!("L{level} {locale} {}", if result.locale.as_ref() == Some(locale) { "✓" } else { "∅" }), pk::MUTED);
    }
    label(tree, body, "UiTextLocTraceCard::resolved", &result.text, pk::HI);
    if result.level == 1 { button(tree, state, body, "Btn_LocTraceOpenEntry", "Locate Entry", pk::TEXT, true); }
    if (2..=4).contains(&result.level) {
        let action = if result.level == 3 { "Add & Translate" } else { "Translate" };
        button(tree, state, body, "Btn_LocTraceFillLocale", &format!("{action} {}…", actions::locale(world)), CYAN, !state.is_playing);
        if result.level == 2 { button(tree, state, body, "Btn_LocTraceOpenSettings", "Chain Settings", pk::TEXT, true); }
    }
}

fn missing_key_card(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, world: &World, binding: &Binding, result: &Resolution) {
    let searched = actions::catalog(world).map_or_else(Vec::new, |catalog| {
        let specified = binding.table.as_ref();
        let matched = catalog.entry(specified, binding.entry_id, &binding.key).map(|(source, _)| source.path.as_str());
        let mut searched = Vec::new();
        for reference in specified.map_or(catalog.settings.tables.as_slice(), std::slice::from_ref) {
            let source = catalog.tables.resolve(reference);
            searched.push((reference, source));
            if source.is_some_and(|source| Some(source.path.as_str()) == matched) { break; }
        }
        searched
    });
    let broken = binding.table.is_some() && searched.first().is_some_and(|(_, source)| source.is_none());
    let error = column(tree, parent, if broken { "UiTextBrokenTableCard" } else { "UiTextMissingKeyCard" }, [0.165, 0.086, 0.098, 1.0]);
    let style = tree.get(error).unwrap().style;
    tree.set_style(error, UiStyle { pad: Some([6.0; 4]), ..style });
    let bar = tree.spawn("UiTextMissingKeyCard::bar", WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(2.0), height: Some(24.0), corner_radius: 0.0, fill_color: pk::ERR, ..Default::default() });
    tree.add_child(error, bar);
    label(tree, error, "UiTextMissingKeyCard::key", &result.key, pk::ERR);
    let scope = if binding.table.is_some() { "Searched: Specified table" }
        else if searched.is_empty() { "Searched: No project tables" } else { "Searched: Project table order" };
    label(tree, error, "UiTextMissingKeyCard::scope", scope, pk::TEXT);
    for (index, (reference, source)) in searched.iter().enumerate() {
        let name = source.map_or_else(|| {
            if !reference.path.is_empty() { format!("Missing: {}", reference.path) }
            else if let Some(guid) = reference.guid { format!("Missing: {guid}") }
            else { "Missing: Empty table reference".into() }
        }, |source| {
            if source.table.table_name.is_empty() { source.path.clone() } else { source.table.table_name.clone() }
        });
        label(tree, error, &format!("UiTextMissingKeyCard::table{index}"), &format!("{}. {name}", index + 1), pk::MUTED);
    }
    let broken_repairs = [("Btn_LocRelinkTable", "Relink String Table…", pk::ERR, !state.is_playing), ("Btn_LocUseAutoTables", "Use Project Auto Order", pk::TEXT, !state.is_playing)];
    let missing_repairs = [("Btn_LocRelinkExistingKey", "Pick Existing Key…", pk::TEXT, !state.is_playing),
        ("Btn_LocCreateMissingEntry", "Create Missing Entry", pk::ERR, !state.is_playing && string_table::valid_entry_key(&result.key)),
        ("Btn_LocOpenTargetTable", "Open Table", pk::TEXT, true)];
    let repairs = if broken { broken_repairs.as_slice() } else { missing_repairs.as_slice() };
    for &(id, text, color, enabled) in repairs {
        button(tree, state, error, id, text, color, enabled);
        let child = *tree.get(error).unwrap().children.last().unwrap();
        let style = tree.get(child).unwrap().style;
        tree.set_style(child, UiStyle { height: Some(24.0), ..style });
    }
}

fn option_key<'a>(world: &'a World, state: &EditorState, index: usize) -> Option<&'a str> {
    let read = |e| Some(world.get::<UiDropdown>(e)?.options.get(index)?.localization_key.as_str());
    let key = read(state.active_inspected_entity()?)?;
    state.inspected_entities().iter().all(|&e| read(e) == Some(key)).then_some(key)
}

pub(crate) fn dropdown(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, index: usize) {
    let key = option_key(&app.world, state, index);
    let label = match key { Some("") => "Literal (Use Option Text)", Some(key) => key, None => "—" };
    let editable = !state.is_playing && !state.is_paused;
    button(tree, state, parent, &format!("Pick_DropdownOptLocKey_{index}"), label, CYAN, editable);
    if key == Some("") { return; }
    let row = kit::row(tree, format!("DropdownOptRow_{index}::LocActions"), 23.0, 3.0, [0.0; 2]);
    tree.add_child(parent, row);
    let exists = key.and_then(|key| actions::catalog(&app.world)?.entry(None, None, key)).is_some();
    button(tree, state, row, &format!("Btn_DropdownOptLocPing_{index}"), "Locate", pk::TEXT, exists);
    button(tree, state, row, &format!("Btn_DropdownOptLocClear_{index}"), "Clear", pk::TEXT, editable);
}

pub(crate) fn placeholder(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Ok(target) = Slot::InputPlaceholder.resolve(&app.world, owner) else { return; };
    let card = column(tree, parent, "InputLocSourceCard", pk::INPUT);
    let key = app.world.get::<Binding>(target).filter(|binding| binding.enabled).map_or("Literal", |binding| binding.key.as_str());
    if crate::insp_widgets::inspector_available_width(tree, parent) >= 300.0 {
        let style = tree.get(card).unwrap().style;
        tree.set_style(card, UiStyle { direction: me_ui::FlexDir::Row, align_items: Some(me_ui::Align::Center), pad: Some([6.0, 2.0, 2.0, 2.0]), ..style });
    }
    label(tree, card, "InputLocSourceCard::text", &format!("Placeholder: {key}"), CYAN);
    button(tree, state, card, "Btn_InputSelectPlaceholder", "Select Placeholder", pk::TEXT, true);
    if Slot::InputText.resolve(&app.world, owner).ok().filter(|text| *text != target).and_then(|text| app.world.get::<Binding>(text)).is_some_and(|binding| binding.enabled) {
        label(tree, card, "InputLocSourceCard::warning", "Input text_entity displays user input; bind localization on Placeholder instead", pk::WARN);
        button(tree, state, card, "Btn_InputMoveLocToPlaceholder", "Move to Placeholder", pk::WARN, !state.is_playing);
    }
}

pub(crate) fn badge_state(world: &World, entity: Entity) -> Option<u8> {
    let status = |result: &Resolution| if result.level == 5 { 2 } else { u8::from(!result.missing_params.is_empty()) };
    let texts = world.get_resource::<me_ui_bridge::canvas_localization::ResolvedCanvasTexts>();
    if let Some(result) = texts.and_then(|texts| texts.get(entity)) { return Some(status(result)); }
    if world.get::<Binding>(entity).is_some_and(|binding| binding.enabled) { return Some(0); }
    world.get::<UiDropdown>(entity)?.options.iter().enumerate().filter(|(_, option)| !option.localization_key.is_empty())
        .map(|(index, _)| texts.and_then(|texts| texts.option(entity, index)).map_or(0, status)).max()
}

pub(crate) fn hierarchy_badge(tree: &mut UiTree, row: UiNodeId, id: &str, world: &World, entity: Entity, narrow: bool) {
    let Some(status) = badge_state(world, entity) else { return; };
    let (text, colors) = match status {
        1 => (if narrow { "!P" } else { "!Param" }, [0x3B2E1A, 0xD29922, 0xF2CC60]),
        2 => (if narrow { "!L" } else { "!Loc" }, [0x3B1D22, 0xF04D58, 0xFF8E96]),
        _ => (if narrow { "L" } else { "Loc" }, [0x162C3D, 0x38BDF8, 0x79C0FF]),
    };
    crate::inspector_canvas_controls::badge(tree, row, id, text, colors);
}

fn choices<'a>(world: &'a World, picker: &actions::Picker, query: &str) -> Vec<(&'a StringTableSource, &'a StringTableEntry)> {
    let Some(catalog) = actions::catalog(world) else { return Vec::new(); };
    let binding = world.get::<Binding>(picker.owner);
    let sources: Vec<_> = if picker.option.is_some() { catalog.settings.tables.iter().filter_map(|reference| catalog.tables.resolve(reference)).collect() }
        else if let Some(reference) = binding.and_then(|binding| binding.table.as_ref()) { catalog.tables.resolve(reference).into_iter().collect() }
        else { catalog.tables.sources().iter().collect() };
    let query = &query.to_lowercase();
    sources.into_iter().flat_map(|source| source.table.entries.iter().filter_map(move |entry| {
        let text = format!("{} #{} {} {}", entry.key, entry.entry_id, entry.translations.get(actions::locale(world)).map_or("", String::as_str),
            entry.translations.get(&catalog.settings.default_locale).map_or("", String::as_str)).to_lowercase();
        query.split_whitespace().all(|term| text.contains(term)).then_some((source, entry))
    })).collect()
}

pub(crate) fn attach_picker(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, size: [f32; 2]) -> bool {
    let Some(picker) = &state.localization_authoring.picker else { return false; };
    let Some(anchor) = state.canvas_picker.as_deref().and_then(|id| crate::workspace::find_rect(tree, id)) else { return false; };
    let (query, _) = actions::field_value(state, SEARCH, &picker.query);
    let (width, height) = if picker.param.is_some() { (110.0_f32, 82.0_f32) } else { (288.0, 252.0) };
    let width = width.min((size[0] - 8.0).max(1.0));
    let height = height.min(size[1]);
    let x = anchor.x.clamp(0.0, (size[0] - width).max(0.0));
    let y = if anchor.y + anchor.height + height <= size[1] { anchor.y + anchor.height } else { (anchor.y - height).max(0.0) };
    let popup = tree.spawn("EntryKeyPickerPopover", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), absolute_pos: Some([x, y]), popup: true, overlay: true,
        padding: 4.0, gap: 2.0, corner_radius: 4.0, fill_color: pk::SIDE, border_color: CYAN, border_width: 1.0, clip_children: true, ..Default::default() });
    tree.add_child(root, popup);
    let start = picker.index / PAGE * PAGE;
    if picker.param.is_some() {
        for (index, kind) in ["Text", "Int", "Float"].into_iter().enumerate() {
            button(tree, state, popup, &format!("LocPickerParam_{index}"), kind, if picker.index == index { CYAN } else { pk::TEXT }, true);
        }
    } else if picker.selecting_table {
        button(tree, state, popup, "LocPickerTable_Auto", "Auto (Project Tables Order)", CYAN, true);
        if let Some(catalog) = actions::catalog(&app.world) {
            for (index, source) in catalog.tables.sources().iter().enumerate().skip(start).take(PAGE) {
                button(tree, state, popup, &format!("LocPickerTable_{index}"), &source.table.table_name, CYAN, true);
            }
        }
    } else {
        let results = choices(&app.world, picker, query);
        input(tree, state, popup, SEARCH, query, "Search key, #id or translation", false, true);
        for (index, (source, entry)) in results.iter().enumerate().skip(start).take(PAGE) {
            let translation = entry.translations.get(actions::locale(&app.world)).or_else(|| actions::catalog(&app.world).and_then(|catalog| entry.translations.get(&catalog.settings.default_locale)));
            let id = format!("LocPickerChoice_{index}");
            let description = format!("{} #{} · {}", entry.key, entry.entry_id, translation.map_or(source.table.table_name.as_str(), String::as_str));
            button(tree, state, popup, &id, &description, if picker.index == index { CYAN } else { pk::TEXT }, true);
        }
        if picker.option.is_none() && string_table::valid_entry_key(query) && !results.iter().any(|(_, entry)| entry.key == query) {
            button(tree, state, popup, "Btn_LocPickerQuickCreate", &format!("+ Create '{query}' & Bind"), pk::OK, true);
        }
    }
    true
}

pub(crate) fn picker_pointer(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    state.localization_authoring.picker.is_some() && (id == "EntryKeyPickerPopover" || picker_command(id, state, app))
}

pub(crate) fn picker_command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let dropdown = id.starts_with("Pick_DropdownOptLocKey_") || id.starts_with("Btn_DropdownOptLoc")
        || (id == SEARCH || id.starts_with("LocPickerChoice_")) && state.localization_authoring.picker.as_ref().is_some_and(|p| p.option.is_some());
    let Some(owner) = (if dropdown { state.active_inspected_entity() } else { state.inspected_entity().filter(|_| state.inspected_entities().len() == 1) }) else { return false; };
    if let Some(name) = id.strip_prefix("Drop_LocParamType_").filter(|_| !state.is_playing) {
        let Some(value) = app.world.get::<Binding>(owner).and_then(|binding| binding.params.get(name)) else { return true; };
        let index = match value { Param::Text(_) => 0, Param::Int(_) => 1, Param::Float { .. } => 2 };
        state.close_menus();
        state.localization_authoring.picker = Some(actions::Picker { owner, option: None, selecting_table: false, query: String::new(), index, param: Some(name.into()) });
        state.canvas_picker = Some(id.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if !state.is_playing && (matches!(id, "Pick_UiTextLocTable" | "Pick_UiTextLocKey" | "Btn_LocRelinkExistingKey" | "Btn_LocRelinkTable") || id.starts_with("Pick_DropdownOptLocKey_")) {
        let option = id.strip_prefix("Pick_DropdownOptLocKey_").and_then(|index| index.parse::<usize>().ok());
        if id.starts_with("Pick_DropdownOptLocKey_") && !option.is_some_and(|i|
            crate::inspector_standard_control_actions::editable_options(state, &app.world, owner).is_some_and(|len| i < len)) { return true; }
        state.close_menus();
        let selecting_table = matches!(id, "Pick_UiTextLocTable" | "Btn_LocRelinkTable");
        state.localization_authoring.picker = Some(actions::Picker { owner, option, selecting_table, query: String::new(), index: 0, param: None });
        state.canvas_picker = Some(id.into());
        state.open_menu = OpenMenu::CanvasPicker;
        if !selecting_table { actions::focus_field(state, SEARCH, String::new()); }
        return true;
    }
    if let Some(index) = id.strip_prefix("Btn_DropdownOptLocClear_").and_then(|index| index.parse().ok()) {
        actions::apply_dropdown(state, app, owner, index, String::new());
        return true;
    }
    if let Some(index) = id.strip_prefix("Btn_DropdownOptLocPing_").and_then(|index| index.parse::<usize>().ok()) {
        if let Some((source, entry)) = option_key(&app.world, state, index).and_then(|key| actions::catalog(&app.world)?.entry(None, None, key)) {
            actions::open_table(state, source, Some(entry.entry_id));
        }
        return true;
    }
    let Some(picker) = &state.localization_authoring.picker else { return false; };
    if picker.owner != owner || picker.option.is_some() && !dropdown { return false; }
    if let Some(kind) = id.strip_prefix("LocPickerParam_").and_then(|index| index.parse().ok()) && let Some(name) = picker.param.clone() {
        actions::param_type(state, app, picker.owner, &name, kind);
        state.close_menus();
        return true;
    }
    let (query, _) = actions::field_value(state, SEARCH, &picker.query);
    if id == SEARCH { actions::focus_field(state, SEARCH, query.to_owned()); return true; }
    if id == "Btn_LocPickerQuickCreate" {
        let (owner, key) = (picker.owner, query.to_owned());
        if let Err(error) = actions::create_and_bind(state, app, owner, &key) { state.log("ERR", error); }
        else { state.close_menus(); }
        return true;
    }
    if let Some(index) = id.strip_prefix("LocPickerChoice_").and_then(|index| index.parse::<usize>().ok()) {
        if let Some((source, entry)) = choices(&app.world, picker, query).get(index) {
            actions::select_entry(state, app, picker.owner, picker.option, Some(source.reference()), entry.entry_id, entry.key.clone());
            state.close_menus();
        }
        return true;
    }
    if let Some(suffix) = id.strip_prefix("LocPickerTable_") {
        let table = suffix.parse::<usize>().ok().and_then(|index| actions::catalog(&app.world)?.tables.sources().get(index)).map(StringTableSource::reference);
        if table.is_some() || suffix == "Auto" {
            let mut binding = app.world.get::<Binding>(picker.owner).cloned().unwrap_or_default();
            if binding.table != table { binding.table = table; binding.entry_id = None; actions::apply_binding(state, app, picker.owner, "Bind UI Text Localization Entry", Some(binding)); }
        }
        state.close_menus();
        return true;
    }
    false
}

pub(crate) fn picker_key(state: &mut EditorState, app: &mut App, code: KeyCode) {
    let Some(picker) = &state.localization_authoring.picker else { return; };
    let (query, _) = actions::field_value(state, SEARCH, &picker.query);
    let length = if picker.param.is_some() { 3 } else if picker.selecting_table { actions::catalog(&app.world).map_or(0, |catalog| catalog.tables.sources().len()) } else { choices(&app.world, picker, query).len() };
    let index = match code {
        KeyCode::ArrowUp => picker.index.saturating_sub(1), KeyCode::ArrowDown => picker.index + 1,
        KeyCode::PageUp => picker.index.saturating_sub(PAGE), KeyCode::PageDown => picker.index + PAGE,
        KeyCode::Enter | KeyCode::NumpadEnter => {
            let id = if picker.param.is_some() { format!("LocPickerParam_{}", picker.index) } else if picker.selecting_table { format!("LocPickerTable_{}", picker.index) } else { format!("LocPickerChoice_{}", picker.index) };
            picker_command(&id, state, app);
            return;
        }
        _ => return,
    };
    state.localization_authoring.picker.as_mut().unwrap().index = index.min(length.saturating_sub(1));
}
