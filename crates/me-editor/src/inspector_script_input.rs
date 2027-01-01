//! Script picker, menu commands and keyboard focus routing.

use super::{script_actions as actions, script_assets as assets, script_console, script_ui::{self, FieldTarget, Picker}};
use crate::{kit, menu_engine::{MenuEntry, item_ex, menu_popover}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_script::SourceLocation;
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::path::PathBuf;
use winit::keyboard::KeyCode;

#[cfg(test)]
#[path = "script_context_guard.rs"]
mod script_context_guard;

enum Choice { Empty, Create, None, Asset(PathBuf), Data(me_base::AssetGuid, String), Entity(Entity), Component(Entity), TypeScript(usize) }

struct Row {
    id: String,
    text: String,
    detail: String,
    choice: Choice,
}

impl Row {
    fn component_entity(&self) -> Option<Entity> {
        if let Choice::Component(entity) = self.choice { Some(entity) } else { None }
    }
}

const POPUP_ROWS: usize = 9;

pub(crate) fn menu_entry(state: &EditorState, app: &App) -> MenuEntry {
    let target = state.component_menu_target().filter(|&entity| app.world.get_entity(entity).is_ok());
    let authored = target.is_some_and(|entity| actions::scene_owner(app, entity));
    let message = if target.is_none() { "Select a GameObject first" }
        else if !authored { actions::SCENE_SCRIPT_READ_ONLY }
        else if state.is_playing { "Stop Play Mode to modify script slot structure" }
        else { "▸" };
    item_ex("ScriptAddMenu", Some(ic::FILE_CODE_2), "Scripts", message, authored && !state.is_playing, false)
}

pub(crate) fn open_typescript(state: &mut EditorState, output: &str, anchor: &str, owner: Option<(Entity, u32)>) {
    use super::script::creator_source::{self, dependencies::Index};
    if !creator_source::lookup(state, output).is_some_and(|source| source.available()) {
        state.status_message = "TypeScript source mapping is no longer available.".into();
        return;
    }
    let modules = match Index::load(&state.project_root, output) {
        Ok(index) => index,
        Err(message) => { state.status_message = message.into(); return; }
    };
    close(state);
    let (entity, slot) = owner.unwrap_or((Entity::PLACEHOLDER, 0));
    state.open_menu = OpenMenu::ScriptAssetPick;
    state.script_ui.popup = Some(script_ui::Popup {
        picker: Picker::TypeScript, data: None, modules: Some(modules), anchor: anchor.into(), entity, slot,
        field: None, shared_field: None, query: String::new(), scroll: 0, selected: 0, keyboard_entity: Default::default(),
    });
    state.focused_input = FocusedInput::ScriptMenuSearch;
}

fn choices(state: &EditorState, app: &mut App) -> Vec<Row> {
    let Some(popup) = &state.script_ui.popup else { return Vec::new() };
    let query = popup.query.trim().to_lowercase();
    let picker = popup.picker;
    if picker == Picker::TypeScript {
        let Some(index) = &popup.modules else { return Vec::new() };
        if let Some((id, line, col)) = index.player_frame(&popup.query) {
            let entry = &index.rows[id];
            let suffix = if col == 0 { line.to_string() } else { format!("{line}:{col}") };
            return vec![Row {
                id: format!("ScriptPick_TypeScript_{id}"), text: entry.name.clone(),
                detail: format!("JS {suffix}  ·  Last compile"), choice: Choice::TypeScript(id),
            }];
        }
        return index.rows.iter().enumerate().filter(|(_, entry)| entry.matches(&query))
            .map(|(id, entry)| Row {
                id: format!("ScriptPick_TypeScript_{id}"), text: entry.name.clone(),
                detail: entry.detail.clone(), choice: Choice::TypeScript(id),
            }).collect();
    }
    let shared = match &popup.shared_field {
        Some(target) => match actions::shared::editable_target(state, app, target) {
            Some(field) => Some(field),
            None => return Vec::new(),
        },
        None => None,
    };
    let mut out = Vec::new();
    let matches = |text: &str, detail: &str| query.is_empty() || text.to_lowercase().contains(&query) || detail.to_lowercase().contains(&query);
    if picker == Picker::Add {
        if matches("Empty Script Slot", "") { out.push(Row { id: "AddScript_Empty".into(), text: "Empty Script Slot".into(), detail: String::new(), choice: Choice::Empty }); }
    } else if matches("None", "") {
        out.push(Row { id: "ScriptPick_None".into(), text: "None".into(), detail: String::new(), choice: Choice::None });
    }
    if let Some(data) = &popup.data {
        for (guid, path) in &data.rows {
            let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
            if matches(name, path) {
                out.push(Row { id: format!("ScriptPick_Data_{guid}"), text: name.into(), detail: dir.into(), choice: Choice::Data(*guid, path.clone()) });
            }
        }
    } else if picker == Picker::Entity {
        let component = if let Some(field) = &shared { field.declared.component_type } else {
            let Some((declared, value)) = popup.field.as_ref().and_then(|target| actions::field(state, app, target)) else { return out };
            if !matches!(value, me_script::ScriptFieldValue::EntityRef(_)) { return out; }
            declared.component_type
        };
        let mut entities: Vec<_> = app.world.query::<(Entity, &me_scene::SceneName)>().iter(&app.world)
            .filter(|&(entity, _)| actions::scene_owner(app, entity) && component.is_none_or(|component| actions::has_component(app, entity, component)))
            .map(|(entity, name)| (entity, name.0.clone(), me_scene::record_id(&app.world, entity))).collect();
        entities.sort_by(|(a, an, ai), (b, bn, bi)| an.cmp(bn).then(ai.cmp(bi)).then(a.to_bits().cmp(&b.to_bits())));
        for (entity, name, stable_id) in entities {
            let detail = format!("#{stable_id}");
            if matches(&name, &detail) {
                let choice = if component.is_some() { Choice::Component(entity) } else { Choice::Entity(entity) };
                out.push(Row { id: format!("ScriptPick_Entity_{}", entity.to_bits()), text: name, detail, choice });
            }
        }
    } else {
        let mut entries: Vec<_> = state.asset_index.iter().enumerate().filter(|(_, entry)| {
            !entry.is_dir && (picker == Picker::Asset || assets::attachable(&entry.path))
        }).collect();
        entries.sort_by(|(_, left), (_, right)| left.path.cmp(&right.path));
        for (index, entry) in entries {
            let relative = state.rel_path(&entry.path);
            let dir = relative.rsplit_once('/').map_or("", |(dir, _)| dir);
            if matches(&entry.name, &relative) {
                let id = if shared.is_some() { format!("ScriptPick_Asset_{relative}") }
                    else { format!("{}{index}", if picker == Picker::Add { "AddScript_Asset_" } else { "ScriptPick_Asset_" }) };
                out.push(Row { id, text: entry.name.clone(), detail: dir.into(), choice: Choice::Asset(entry.path.clone()) });
            }
        }
    }
    if picker == Picker::Add {
        out.push(Row { id: "AddScript_CreateAndAttach".into(), text: "+ New JS Script…".into(), detail: String::new(), choice: Choice::Create });
    }
    if popup.shared_field.is_some() {
        for row in &mut out { row.id.push_str(&format!("@{}", popup.anchor)); }
    }
    out
}

fn apply_choice(state: &mut EditorState, app: &mut App, choice: Choice, copy_location: bool) {
    let Some(popup) = state.script_ui.popup.take() else { return };
    close(state);
    if popup.picker == Picker::TypeScript {
        let (Some(modules), Choice::TypeScript(id)) = (popup.modules, choice) else { return };
        match modules.resolve_query(&state.project_root, id, &popup.query) {
            Ok(location) if copy_location => {
                let mut label = format!("{}:{}", location.script_path, location.line);
                if location.col > 0 && modules.player_frame(&popup.query).is_some() {
                    label.push_str(&format!(":{}", location.col));
                }
                if script_console::copy_clipboard(&label) {
                    state.status_message = format!("Copied {label}");
                    state.clipboard_text = label;
                } else { state.status_message = "System clipboard unavailable".into(); }
            }
            Ok(location) => crate::script_debug_ui::open_source(state, &location),
            Err(message) => state.status_message = message.into(),
        }
        return;
    }
    if let Some(target) = &popup.shared_field {
        let Some(field) = actions::shared::editable_target(state, app, target) else { return; };
        if actions::shared::reference_picker(field.kind) != Some(popup.picker)
            || field.declared.data_schema.as_ref() != popup.data.as_ref().map(|data| &data.schema) { return; }
        let value = match (popup.picker, choice) {
            (Picker::Entity, Choice::Entity(entity) | Choice::Component(entity)) => assets::entity_value(app, Some(entity)),
            (Picker::Entity, Choice::None) => assets::entity_value(app, None),
            (Picker::Asset, Choice::Data(guid, path)) => Some(me_script::ScriptFieldValue::AssetRef { guid: Some(guid), path }),
            (Picker::Asset, Choice::Asset(path)) => assets::asset_value(state, Some(&path)),
            (Picker::Asset, Choice::None) => assets::asset_value(state, None),
            _ => None,
        };
        if let Some(value) = value { actions::shared::commit(state, app, field, value); }
        return;
    }
    if !actions::require_scene_owner(state, app, popup.entity) { return; }
    if matches!(popup.picker, Picker::Entity | Picker::Asset) && state.inspected_entity() != Some(popup.entity) { return; }
    if popup.picker == Picker::Asset {
        let Some((declared, _)) = popup.field.as_ref().and_then(|target| actions::field(state, app, target)) else { return };
        if declared.data_schema.as_ref() != popup.data.as_ref().map(|data| &data.schema) { return; }
    }
    if matches!(popup.picker, Picker::Add | Picker::Script)
        && !crate::inspector_actions::components::edit_lock(state, popup.entity).is_empty() { return; }
    match (popup.picker, choice) {
        (Picker::Add, Choice::Empty) => actions::add_slot(state, app, popup.entity, Default::default()),
        (Picker::Add, Choice::Create) if !state.is_playing => if let Some(path) = assets::create(state, true) { assets::attach(state, app, popup.entity, None, &path); },
        (Picker::Add, Choice::Asset(path)) => assets::attach(state, app, popup.entity, None, &path),
        (Picker::Script, Choice::Asset(path)) => assets::attach(state, app, popup.entity, Some(popup.slot), &path),
        (Picker::Script, Choice::None) => actions::swap_script(state, app, popup.entity, popup.slot, None, String::new()),
        (Picker::Entity, Choice::Entity(entity)) => if let Some(target) = popup.field { assets::assign_entity(state, app, &target, Some(entity)); },
        (Picker::Entity, Choice::Component(entity)) => if let Some(target) = popup.field
            && actions::field(state, app, &target).is_some_and(|(field, _)| field.component_type.is_some()) {
            assets::assign_entity(state, app, &target, Some(entity));
        },
        (Picker::Entity, Choice::None) => if let Some(target) = popup.field { assets::assign_entity(state, app, &target, None); },
        (Picker::Asset, Choice::Data(guid, path)) => if let Some(target) = popup.field {
            actions::set_field(state, app, &target, Some(me_script::ScriptFieldValue::AssetRef { guid: Some(guid), path }), "set_script_field");
        },
        (Picker::Asset, Choice::Asset(path)) => if let Some(target) = popup.field { assets::assign_asset(state, app, &target, Some(&path)); },
        (Picker::Asset, Choice::None) => if let Some(target) = popup.field { assets::assign_asset(state, app, &target, None); },
        _ => {}
    }
}

pub(crate) fn close(state: &mut EditorState) {
    state.close_menus();
    state.script_ui.popup = None;
    if state.focused_input == FocusedInput::ScriptMenuSearch { state.focused_input = FocusedInput::None; state.ime_preedit.clear(); }
}

pub(crate) fn attach_popup(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &mut App, win: [f32; 2]) {
    if state.open_menu == OpenMenu::ScriptSlotMenu {
        let Some((entity, id)) = state.script_ui.context else { return };
        if state.inspected_entity() != Some(entity) { return; }
        let Some(slot) = actions::slot(app, entity, id) else { return };
        let slots = &app.world.get::<me_script::ScriptComponents>(entity).unwrap().slots;
        let index = slots.iter().position(|slot| slot.slot_id == id).unwrap_or(0);
        let path = assets::slot_path(state, slot);
        let source = super::script::creator_source::lookup(state, path.as_deref().unwrap_or(&slot.script_path));
        let file = path.is_some();
        let edit = crate::inspector_actions::components::edit_lock(state, entity).is_empty() && actions::scene_owner(app, entity);
        let copied = state.script_ui.copied.is_some() && edit;
        let entries = [
            ("Reset", "Reset Fields to Script Defaults", actions::schema(state, slot).is_some() && edit),
            ("MoveUp", "Move Up (Alt+Up)", index > 0 && edit),
            ("MoveDown", "Move Down (Alt+Down)", index + 1 < slots.len() && edit),
            ("Locate", if source.is_some() { "Preview Generated JavaScript" } else { "Locate Script in Project" }, file),
            ("OpenCode", "Open in Code Editor", file && source.is_none()),
            if let Some(source) = &source { ("EditTs", "Edit TypeScript Source", source.available()) }
                else { ("OpenExt", "Open Script in External Editor", file) },
            ("Copy", "Copy Script Slot", true),
            ("PasteValues", "Paste Field Values", copied),
            ("PasteNew", "Paste as New Slot", copied),
            ("Remove", "Remove Script Slot (Del)", edit),
        ].map(|(key, label, enabled)| item_ex(format!("ScriptCtx_{key}"), None, label, "", enabled, false));
        let entries = crate::inspector_panel::prefab::augment_component_entries(app, state, entries.into());
        let rect = crate::workspace::find_rect(tree, &format!("ScriptMenu_{id}")).unwrap_or_default();
        menu_popover(tree, state, root, [rect.x, rect.y, rect.width, rect.height], win, entries, None);
        return;
    }
    let Some(popup) = &state.script_ui.popup else { return };
    let rows = choices(state, app);
    let offset = popup.scroll.min(rows.len().saturating_sub(POPUP_ROWS));
    let shown = rows.len().saturating_sub(offset).min(POPUP_ROWS).max(1);
    let typescript = popup.picker == Picker::TypeScript;
    let w = (win[0] - 12.0).clamp(128.0, if typescript { 538.0 } else { 316.0 });
    let h = (if typescript { 60.0 } else { 36.0 }) + 25.0 * shown as f32;
    let anchor = crate::workspace::find_rect(tree, &popup.anchor);
    let [x, y] = anchor.map_or(state.context_pos, |rect| [rect.x, rect.y + rect.height + 2.0]);
    let x = x.clamp(6.0, (win[0] - w - 6.0).max(6.0));
    let y = y.clamp(6.0, (win[1] - h - 6.0).max(6.0));
    let panel = tree.spawn("ScriptPickerPopup", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(h), direction: FlexDir::Column, gap: 1.0, padding: 5.0,
        fill_color: pk::TITLE, border_width: 1.0, border_color: pk::INPUT_BORDER, clip_children: true, popup: true, ..Default::default()
    });
    tree.add_child(root, panel);
    let header = kit::row(tree, "ScriptPickerPopup::search", 26.0, 0.0, [0.0; 2]);
    let hint = match popup.picker {
        Picker::TypeScript => "TypeScript file, member, :line:column or Player error",
        Picker::Entity => "Search GameObjects",
        Picker::Asset if popup.data.is_some() => &popup.data.as_ref().unwrap().schema,
        _ => "Search assets",
    };
    let search = kit::search_box(tree, "ScriptMenuSearchInput", &popup.query, hint, true, &state.ime_preedit);
    tree.add_child(header, search);
    tree.add_child(panel, header);
    if popup.keyboard_entity.get().is_none() && (offset..offset + shown).contains(&popup.selected) {
        popup.keyboard_entity.set(rows.get(popup.selected).and_then(Row::component_entity));
    }
    for (index, row) in rows.iter().enumerate().skip(offset).take(POPUP_ROWS) {
        let control = kit::row(tree, &row.id, 24.0, 4.0, [6.0; 2]);
        let style = tree.get(control).unwrap().style;
        let selected = popup.keyboard_entity.get().map_or(popup.selected == index, |entity| row.component_entity() == Some(entity));
        tree.set_style(control, UiStyle { fill_color: if state.hovered == row.id || selected { pk::HOVER } else { pk::CLEAR }, border_color: pk::INPUT_BORDER, border_width: if matches!(row.choice, Choice::Create) { 1.0 } else { 0.0 }, ..style });
        let title = kit::text_grow(tree, format!("{}::label", row.id), &row.text, 12.0, pk::HI, me_ui::FontKind::Sans);
        let detail = kit::text(tree, format!("{}::path", row.id), &row.detail, 10.0, pk::MUTED, me_ui::FontKind::Sans, Some((w * 0.4).min(if typescript { 214.0 } else { 120.0 })));
        tree.add_child(control, title);
        tree.add_child(control, detail);
        tree.add_child(panel, control);
    }
    if rows.is_empty() {
        let empty = kit::text(tree, "ScriptPickerPopup::empty", "No matches", 11.0, pk::MUTED, me_ui::FontKind::Sans, None);
        tree.add_child(panel, empty);
    }
    if typescript {
        let noun = if rows.len() == 1 { "result" } else { "results" };
        let footer = format!("{} {noun}    ·    Last compile    ·    Enter to edit    ·    Ctrl+Enter to copy location", rows.len());
        let node = kit::text(tree, "ScriptPickerPopup::hint", &footer, 11.0, pk::MUTED, me_ui::FontKind::Sans, None);
        tree.add_child(panel, node);
    }
}

pub(crate) fn route_wheel(tree: &UiTree, state: &mut EditorState, app: &mut App, [x, y]: [f32; 2], lines: f32) -> bool {
    let region = crate::controls_ctx::region_at(tree, x, y, &["ScriptPickerPopup", "ConsoleDetailPane", "InspectorBody", "HierarchySection", "ProjectMain"]);
    match region.as_deref() {
        Some("ScriptPickerPopup") => { scroll(state, app, if lines > 0.0 { -3 } else { 3 }); return true; }
        Some("ConsoleDetailPane") => { crate::console_panel::scroll_detail(state, lines); return true; }
        Some("InspectorBody") => {
            state.script_ui.reveal.set(None);
            if let Some(scroll) = state.script_ui.reveal_scroll.take() { state.insp_scroll = scroll; }
        }
        Some("HierarchySection") => {
            state.script_ui.reveal_hierarchy.set(None);
            if let Some(scroll) = state.script_ui.hierarchy_scroll.take() { state.hier_scroll = scroll; }
        }
        Some("ProjectMain") => {
            if let Some(scroll) = state.script_ui.project_scroll.take() { state.project_scroll = scroll; }
        }
        _ => {}
    }
    false
}

fn scroll(state: &mut EditorState, app: &mut App, delta: isize) {
    let maximum = choices(state, app).len().saturating_sub(POPUP_ROWS);
    if let Some(popup) = state.script_ui.popup.as_mut() { popup.scroll = popup.scroll.saturating_add_signed(delta).min(maximum); }
}

pub(crate) fn update_search(state: &mut EditorState, text: &str) {
    if let Some(popup) = state.script_ui.popup.as_mut() {
        popup.query.push_str(text);
        popup.selected = 0;
        popup.scroll = 0;
        popup.keyboard_entity.set(None);
    }
}

pub(crate) fn cancel(state: &mut EditorState, app: &mut App) -> bool {
    if actions::finish_preview(state, app, true) {
        state.color_target = None;
        close(state);
        return true;
    }
    if state.script_ui.draft.take().is_some() {
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
        return true;
    }
    if state.script_ui.open_dropdown.take().is_some() { return true; }
    if matches!(state.open_menu, OpenMenu::ScriptAssetPick | OpenMenu::ScriptEntityPick | OpenMenu::ScriptSlotMenu) { close(state); return true; }
    false
}

pub(crate) fn blur(state: &mut EditorState, app: &mut App) {
    press(state, app, "", [0.0; 2], false);
    crate::keyboard::finish_text_focus(state, app);
}

pub(crate) fn press(state: &mut EditorState, app: &mut App, id: &str, cursor: [f32; 2], double: bool) -> bool {
    press_with_rect(state, app, id, None, cursor, double)
}

pub(crate) fn press_with_rect(state: &mut EditorState, app: &mut App, id: &str, rect: Option<me_ui::UiRect>, cursor: [f32; 2], double: bool) -> bool {
    let is_opt = id.starts_with("ScriptOptBtn_") || id.starts_with("ScriptOptPick_");
    if !is_opt { state.script_ui.open_dropdown = None; }
    if state.open_menu == OpenMenu::ColorPicker && matches!(state.color_target, Some(crate::state::ColorTarget::ScriptField { .. }))
        && !id.starts_with("Slider_Color") && !id.starts_with("Color") && !id.starts_with("Cp")
    {
        actions::finish_preview(state, app, false);
        state.color_target = None;
        close(state);
    }
    if state.script_ui.popup.is_some() {
        if matches!(id, "ScriptMenuSearchInput" | "ScriptPickerPopup") { return true; }
        if let Some(row) = choices(state, app).into_iter().find(|row| row.id == id) {
            apply_choice(state, app, row.choice, false);
            return true;
        }
        close(state);
    }
    if script_console::command(state, app, id, double) { return true; }
    if id == script_ui::RELOAD_RETRY { script_ui::reload_retry(state, app); return true; }
    if id == "ScriptAddMenu" { state.context_pos = cursor; }
    if let Some(action) = id.strip_prefix("ScriptCtx_") {
        if state.open_menu != OpenMenu::ScriptSlotMenu { return true; }
        if let Some((entity, slot)) = state.script_ui.context.filter(|(owner, _)| Some(*owner) == state.inspected_entity())
            && (matches!(action, "Copy" | "Locate" | "OpenExt" | "EditTs") || crate::inspector_actions::components::edit_lock(state, entity).is_empty())
            && !assets::asset_command(state, app, id) {
            actions::slot_action(state, app, entity, slot, action);
        }
        close(state);
        return true;
    }
    if assets::asset_command(state, app, id) { return true; }
    if id.starts_with("ScriptShared_") {
        if state.script_ui.focus_order.borrow().iter().any(|control| control == id)
            && !state.script_ui.draft.as_ref().is_some_and(|draft| draft.target.id() == id) {
            actions::focus(state, id);
            close(state);
            actions::shared::activate(state, app, id);
        }
        return true;
    }
    let Some(entity) = state.inspected_entity() else { return false };
    if id == "OpenAddCompBtn" { actions::focus(state, id); }
    if !(id.starts_with("Script") || id.starts_with("Fold_Script")) { return false; }
    if !state.script_ui.focus_order.borrow().iter().any(|control| control == id) { return true; }
    actions::focus(state, id);
    let saved_dropdown = is_opt.then(|| state.script_ui.open_dropdown.take()).flatten();
    close(state);
    if is_opt { state.script_ui.open_dropdown = saved_dropdown; }
    if let Some(rect) = rect && actions::begin_slider(state, app, id, rect, cursor[0]) { return true; }
    if actions::begin_scrub(state, app, id, cursor[0]) { return true; }
    activate(state, app, entity, id);
    true
}

fn activate(state: &mut EditorState, app: &mut App, entity: Entity, id: &str) {
    if id == script_ui::RELOAD_RETRY { script_ui::reload_retry(state, app); return; }
    if let Some(target) = FieldTarget::parse(entity, id, "ScriptOrphanDel_") { actions::prune(state, app, entity, target.slot, Some(&target.name)); return; }
    if let Some((prefix, slot)) = id.rsplit_once('_').and_then(|(p, s)| Some((p, s.parse::<u32>().ok()?))) {
        let key = (entity, slot);
        if let Some((action @ ("ScriptEditTs" | "ScriptCopyTs" | "ScriptFindTs"), owner)) = prefix.split_once('_') {
            if owner.parse::<u64>() == Ok(entity.to_bits()) && let Some(data) = actions::slot(app, entity, slot) {
                if action == "ScriptFindTs" { let path = assets::slot_path(state, data).unwrap_or_else(|| data.script_path.clone()); open_typescript(state, &path, id, Some((entity, slot))); }
                else { assets::creator_slot_action(state, data, action == "ScriptCopyTs"); }
            }
            return;
        }
        match prefix {
            "Fold_Script" => {
                if !state.script_ui.folded_slots.remove(&key) {
                    state.script_ui.folded_slots.insert(key);
                }
                state.inspector_pro.bump_fold();
                return;
            }
            "Fold_ScriptOrphans" => {
                let initial = actions::slot(app, entity, slot).and_then(|s| actions::schema(state, s).map(|sc| s.fields.iter().filter(|f| !sc.fields.iter().any(|d| d.name == f.name)).count() <= 4)).unwrap_or(false);
                let expanded = state.script_ui.orphans.entry(key).or_insert(initial);
                *expanded = !*expanded;
                return;
            }
            "ScriptAssetPick" | "ScriptRebind" => { if !state.is_playing { actions::open_picker(state, app, Picker::Script, id, entity, slot, None); } return; }
            "ScriptExecutionPriority" => { actions::begin_execution_priority(state, app, entity, slot); return; }
            "ScriptMenu" => { state.script_ui.context = Some(key); state.context_comp = Some(crate::state::CompKind::ScriptSlot(slot)); state.open_menu = OpenMenu::ScriptSlotMenu; return; }
            "ScriptOrphanPrune" => { actions::prune(state, app, entity, slot, None); return; }
            "ScriptJumpConsole" => { script_console::jump_to_console(state, app, entity, slot); return; }
            "ScriptReloadSource" => { open_reload_source(state, entity, slot, assets::open_diagnostic); return; }
            "ScriptOpenIde" => {
                if let Some(loc) = actions::slot(app, entity, slot).and_then(|s| match state.script_ui.schema(&state.project_root, s.script_guid, &s.script_path, None).result.err()? {
                    me_script::ScriptError::Fault(fault) => fault.location, _ => None,
                }) { assets::open_diagnostic(state, &loc); }
                return;
            }
            _ => {}
        }
        if let Some(action) = prefix.strip_prefix("Script").filter(|a| matches!(*a, "Enable" | "MoveUp" | "MoveDown" | "Locate" | "Open" | "Remove" | "Reload")) {
            actions::slot_action(state, app, entity, slot, action);
            return;
        }
    }
    actions::trigger_field(state, app, entity, id);
}

pub(crate) fn open_reload_source(state: &mut EditorState, entity: Entity, slot: u32, open: impl FnOnce(&mut EditorState, &SourceLocation)) {
    if let Some(receipt) = script_ui::reload_for_slot(state, (entity, slot))
        && let me_script::ScriptReloadState::Rejected(failure) = &receipt.state
        && let Some(location) = failure.fault.location.clone() { open(state, &location); }
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: KeyCode, ctrl: bool, shift: bool, alt: bool) -> bool {
    if state.focused_input == FocusedInput::ScriptMenuSearch {
        match code {
            KeyCode::KeyV if ctrl && !alt => {
                let text = script_console::paste_text().unwrap_or_else(|| state.clipboard_text.clone());
                let line = text.lines().find(|s| !s.trim().is_empty()).unwrap_or("");
                if line.len() <= 4096 { update_search(state, line.trim()); }
                else { state.status_message = "Paste a single script location or a shorter log line.".into(); }
            }
            KeyCode::Backspace => if let Some(popup) = state.script_ui.popup.as_mut() { popup.query.pop(); popup.selected = 0; popup.scroll = 0; popup.keyboard_entity.set(None); },
            KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Tab => {
                let rows = choices(state, app);
                if let Some(popup) = state.script_ui.popup.as_mut() {
                    let backwards = code == KeyCode::ArrowUp || code == KeyCode::Tab && shift;
                    let selected = popup.keyboard_entity.get().and_then(|entity| rows.iter().position(|row| row.component_entity() == Some(entity))).unwrap_or(popup.selected);
                    popup.selected = selected.saturating_add_signed(if backwards { -1 } else { 1 }).min(rows.len().saturating_sub(1));
                    popup.scroll = popup.scroll.max(popup.selected.saturating_sub(POPUP_ROWS - 1)).min(popup.selected);
                    popup.keyboard_entity.set(rows.get(popup.selected).and_then(Row::component_entity));
                }
            }
            KeyCode::Enter => {
                if let Some(popup) = state.script_ui.popup.as_ref() {
                    let index = popup.selected;
                    if let Some(entity) = popup.keyboard_entity.get() { apply_choice(state, app, Choice::Component(entity), ctrl); }
                    else if let Some(row) = choices(state, app).into_iter().nth(index) { apply_choice(state, app, row.choice, ctrl); }
                }
            }
            _ => return false,
        }
        return true;
    }
    if state.focused_input == FocusedInput::InspectorScript {
        match code {
            KeyCode::KeyA if ctrl => if let Some(draft) = state.script_ui.draft.as_mut() { draft.replace = true; },
            KeyCode::KeyV if ctrl => {
                let text = script_console::paste_text().unwrap_or_else(|| state.clipboard_text.clone());
                actions::input_text(state, &text);
            }
            KeyCode::Backspace | KeyCode::Delete => if let Some(draft) = state.script_ui.draft.as_mut() {
                if std::mem::take(&mut draft.replace) { draft.text.clear(); }
                else if code == KeyCode::Backspace { draft.text.pop(); }
            },
            KeyCode::Enter if shift && !ctrl && !alt && is_multiline_draft(state, app) => actions::input_text(state, "\n"),
            KeyCode::Enter => actions::finish_draft(state, app, true),
            KeyCode::Tab if !ctrl && !alt => { actions::finish_draft(state, app, true); tab_focus(state, shift); }
            _ => return false,
        }
        return true;
    }
    if state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None || ctrl { return false; }
    if state.inspected_entities().len() > 1 {
        if code == KeyCode::Tab && !alt && state.open_menu == OpenMenu::None { return tab_focus(state, shift); }
        if !alt && matches!(code, KeyCode::Enter | KeyCode::Space)
            && let Some(target) = state.script_ui.keyboard.clone().filter(|target| target.starts_with("ScriptShared_"))
        {
            actions::shared::activate(state, app, &target);
            return true;
        }
        return false;
    }
    let Some(entity) = state.inspected_entity() else { return false };
    if code == KeyCode::Tab && !alt && state.open_menu == OpenMenu::None { return tab_focus(state, shift); }
    let Some(target) = state.script_ui.keyboard.clone() else { return false };
    let slot = if target.starts_with("ScriptEditTs_") || target.starts_with("ScriptCopyTs_") || target.starts_with("ScriptFindTs_") {
        target.rsplit('_').next().and_then(|part| part.parse::<u32>().ok())
    } else { target.split('_').skip(1).find_map(|part| part.parse::<u32>().ok()) };
    if alt && matches!(code, KeyCode::ArrowUp | KeyCode::ArrowDown) && let Some(slot) = slot {
        actions::move_slot(state, app, entity, slot, if code == KeyCode::ArrowUp { -1 } else { 1 });
        return true;
    }
    if !alt && code == KeyCode::Delete && target.starts_with("Fold_Script_") && let Some(slot) = slot {
        actions::slot_action(state, app, entity, slot, "Remove");
        return true;
    }
    if !alt && matches!(code, KeyCode::Enter | KeyCode::Space) {
        if target == "OpenAddCompBtn" {
            if !state.is_playing { actions::open_picker(state, app, Picker::Add, &target, entity, 0, None); }
        } else if target.starts_with("Script") || target.starts_with("Fold_Script") {
            activate(state, app, entity, &target);
        } else {
            match target.as_str() {
                "InspTagPick" => state.open_menu = OpenMenu::TagPick,
                "InspLayerPick" => state.open_menu = OpenMenu::LayerPick,
                _ => return crate::control_actions::handle_unity_command(&target, state, app, None),
            }
        }
        return true;
    }
    false
}

pub(crate) fn register_tab_order(tree: &mut UiTree, state: &EditorState) {
    let mut order = state.script_ui.focus_order.borrow_mut();
    if order.is_empty() { return; }
    let Some((content, _)) = tree.iter().find(|(_, node)| node.name == "InspectorContent") else { return };
    let mut preceding = Vec::new();
    for (_, node) in tree.iter() {
        let id = node.name.as_str();
        if id.starts_with("Fold_Script") || id.contains("::") || !(id.starts_with("Fold_") || matches!(id, "InspActiveToggle" | "InspEntityName" | "InspStaticToggle" | "InspTagPick" | "InspLayerPick")) { continue; }
        let mut parent = node.parent;
        while let Some(ancestor) = parent {
            if ancestor == content { preceding.push((id.to_owned(), node.computed_rect)); break; }
            parent = tree.get(ancestor).and_then(|node| node.parent);
        }
    }
    preceding.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    order.splice(0..0, preceding.into_iter().map(|(id, _)| id));
    if !state.is_playing { order.push("OpenAddCompBtn".into()); }
    if state.focus_panel == FocusPanel::Inspector && let Some(target) = &state.script_ui.keyboard
        && !(target.starts_with("Script") || target.starts_with("Fold_Script")) {
        let matched = tree.iter().find(|(_, node)| node.name == *target).map(|(id, node)| (id, node.style));
        if let Some((id, style)) = matched {
            tree.set_style(id, UiStyle { border_width: 1.0, border_color: if state.script_ui.flashing(target) { pk::ERR } else { pk::PINK }, ..style });
        }
    }
}

fn is_multiline_draft(state: &EditorState, app: &App) -> bool {
    let Some(script_ui::DraftTarget::Field(target)) = state.script_ui.draft.as_ref().map(|d| &d.target) else { return false };
    target.element.is_none() && actions::field(state, app, target).is_some_and(|(d, v)| {
        d.inspector.multiline && matches!(v, me_script::ScriptFieldValue::Str(_)) && d.inspector.options.is_empty()
    })
}

fn tab_focus(state: &mut EditorState, backwards: bool) -> bool {
    let next = {
        let order = state.script_ui.focus_order.borrow();
        if order.is_empty() { return false; }
        let idx = state.script_ui.keyboard.as_ref().and_then(|c| order.iter().position(|id| id == c));
        order[match idx { Some(i) if backwards => (i + order.len() - 1) % order.len(), Some(i) => (i + 1) % order.len(), None if backwards => order.len() - 1, None => 0 }].clone()
    };
    state.script_ui.keyboard = Some(next);
    state.script_ui.reveal.set(None);
    state.script_ui.focus_reveal.set(true);
    true
}
