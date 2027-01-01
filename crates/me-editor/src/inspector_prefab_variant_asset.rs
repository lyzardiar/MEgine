//! Inspect a Prefab Variant, its resolved base chain and its own patch scopes.

use super::{apply, button, confirm, fields, focus, prefab_ops};
use crate::{asset_db::is_prefab_asset, kit, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_scene::{prefab_diff::{PrefabFieldId, read_prefab_field}, prefab_instance::RegisteredPrefabVariant, prefab_variant::PrefabVariantOp, transaction::PrefabApplyScope};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{collections::BTreeSet, path::Path};
use winit::keyboard::KeyCode;

#[cfg(test)]
#[path = "inspector_prefab_variant_asset_tests.rs"]
mod tests;

pub(crate) const ANCHOR: &str = "InspPrefabVariantAsset";
const PREFIX: &str = "PrefabVariantAsset";
const ALL: &str = "PrefabVariantAssetRevertAll";
const FIELD: &str = "PrefabVariantAssetField_";
const COMPONENT: &str = "PrefabVariantAssetComponent_";
const LOCATE: &str = "PrefabVariantAssetLocateBase";
const RESCAN: &str = "PrefabVariantAssetRescan";

pub(crate) fn selected(state: &EditorState) -> Option<&Path> {
    if state.inspector_locked || state.code.debugger.paused.is_some()
        || !(matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets) || state.focus_panel == FocusPanel::Inspector && state.prefab_asset_focus)
    { return None; }
    state.selected_asset.as_deref().filter(|path| is_prefab_asset(path))
}

pub(crate) fn shell(tree: &mut UiTree, state: &EditorState, anchor: &str, width: f32, height: f32) -> (UiNodeId, UiNodeId, UiNodeId) {
    state.prefab_ui.tab_order.borrow_mut().clear();
    let outer = tree.spawn("InspectorOuter", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), height: Some(height), fill_color: pk::SIDE, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default()
    });
    let header = tree.spawn(anchor, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(28.0), fill_color: pk::TITLE_BOX, pad: Some([5.0, 4.0, 5.0, 4.0]), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(outer, header);
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some((height - 28.0).max(1.0)), clip_children: true, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(outer, body);
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, absolute_pos: Some([0.0, -state.prefab_ui.reveal_scroll.get().unwrap_or(state.insp_scroll).max(0.0)]),
        width: Some(width), gap: 3.0, pad: Some([10.0, 6.0, 10.0, 6.0]), corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(body, content);
    (outer, header, content)
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, width: f32, height: f32) -> Option<UiNodeId> {
    let inspected = state.inspect_prefab_asset(path);
    let entry = inspected.entry.as_ref()?;
    let variant = entry.variant.as_ref();
    let (direct_path, base_path) = if let Some(variant) = variant { (variant.source.relative.as_str(), variant.base.relative.as_str()) }
        else { let issue = entry.variant_issue.as_ref()?; (issue.variant.path.as_str(), issue.base.path.as_str()) };
    let (outer, header, content) = shell(tree, state, ANCHOR, width, height);
    confirm::text(tree, header, "InspPrefabVariantAsset::title", "Prefab Variant", pk::HI, (width - 10.0).max(1.0));
    let inner = (width - 20.0).max(1.0);
    let mut panel = Panel { tree, state, content, width: inner };
    panel.lines("VariantPathLabel", "Variant", pk::PREFAB_BLUE);
    panel.lines("VariantPath", direct_path, pk::HI);
    panel.lines("BasePathLabel", "Base", pk::MUTED);
    panel.lines("BasePath", if base_path.is_empty() { "Unavailable" } else { base_path }, pk::HI);

    if let Some(variant) = variant {
        let source = me_scene::PrefabSourceRef::from(&variant.source);
        panel.action(LOCATE, "Locate Base", true);
        for (index, base) in variant.base_chain.iter().enumerate().skip(1) {
            panel.lines(&format!("Ancestor{index}"), &format!("Base {} · {}", index + 1, base.path), pk::MUTED);
        }
        if let Some(message) = apply::source_success(state, &source) { panel.lines("Saved", message, pk::HI); }
        if let Some(reason) = apply::source_pending_reason(state, &source) {
            panel.lines("Pending", "Variant saved. Scene refresh failed.", pk::WARN);
            panel.lines("PendingReason", reason, pk::WARN);
            panel.action(RESCAN, "Re-scan", !state.is_playing && !apply::writing(state));
        }
        let reason = disabled(state, variant);
        if let Some(reason) = reason { panel.lines("ReadOnly", reason, pk::WARN); }
        let count: usize = variant.document.patches.iter().map(|patch| patch.fields.len()).sum();
        if count == 0 {
            panel.lines("NoPatches", "All values inherit from Base", pk::MUTED);
        } else {
            panel.lines("OverrideCount", &format!("{count} Variant overrides"), pk::PREFAB_BLUE);
            panel.action(ALL, "Revert All to Base…", reason.is_none());
            panel.patches(variant, reason.is_none());
        }
    } else if let Some(issue) = &entry.variant_issue {
        panel.action(LOCATE, "Locate Base", inspected.recovery_base.is_some());
        let text = inspected.stored_patches.map_or("Stored overrides unavailable".into(), |count| format!("Stored ({count})"));
        panel.lines("Stored", &text, pk::WARN);
        panel.lines("Issue", &issue.failure.to_string(), pk::WARN);
        panel.action(RESCAN, "Re-scan", true);
    }
    Some(outer)
}

fn disabled(state: &EditorState, variant: &RegisteredPrefabVariant) -> Option<&'static str> {
    if state.is_playing { return Some("Read-only while playing"); }
    if apply::writing(state) { return Some("Prefab is being saved"); }
    if apply::source_pending_reason(state, &me_scene::PrefabSourceRef::from(&variant.source)).is_some() { return Some("Re-scan before reverting"); }
    if std::fs::metadata(&variant.source.path).is_ok_and(|meta| meta.permissions().readonly()) { return Some("Variant asset is read-only"); }
    None
}

struct Panel<'a> { tree: &'a mut UiTree, state: &'a EditorState, content: UiNodeId, width: f32 }

impl Panel<'_> {
    fn lines(&mut self, id: &str, value: &str, color: [f32; 4]) {
        for (index, line) in confirm::wrap(value, self.width).into_iter().enumerate() {
            confirm::text(self.tree, self.content, &format!("{PREFIX}::{id}::{index}"), &line, color, self.width);
        }
    }

    fn action(&mut self, id: &str, name: &str, enabled: bool) {
        button(self.tree, self.state, self.content, id, name, None, [self.width, 24.0], enabled, false);
        if enabled { self.state.prefab_ui.tab_order.borrow_mut().push(id.into()); }
    }

    fn patches(&mut self, variant: &RegisteredPrefabVariant, enabled: bool) {
        for patch in &variant.document.patches {
            let member = patch.source_entity_id;
            let base = variant.base_template.entities.iter().find(|record| record.stable_id == member);
            let title = base.map_or_else(|| format!("Member #{member} · Missing from Base"), |base| format!("{} · #{member}", base.name));
            let divider = kit::hline(self.tree, format!("{PREFIX}::MemberDivider::{member}"));
            self.tree.add_child(self.content, divider);
            self.lines(&format!("Member{member}"), &title, pk::HI);
            let mut components = BTreeSet::new();
            for field in &patch.fields {
                let Ok(key) = field.key.parse::<PrefabFieldId>() else { continue; };
                let component = key.inspector_component().and_then(|host| host.parse::<PrefabFieldId>().ok()).filter(|host| host.component_key() == Some(host.as_str()));
                let is_component = component.as_ref() == Some(&key);
                let row = format!("Member{member}::{}", key.as_str());
                let origin = if variant.orphan_keys.get(&member).is_some_and(|keys| keys.contains(&key)) { "Variant · Missing member" }
                    else if variant.dormant_keys.get(&member).is_some_and(|keys| keys.contains(&key)) { "Variant · Pending component" }
                    else { "Variant" };
                self.lines(&row, &fields::title(key.as_str()), pk::HI);
                if is_component {
                    let value = match field.op { PrefabVariantOp::Remove => "Remove component", PrefabVariantOp::Set(_) => "Set component" };
                    self.lines(&format!("{row}::Variant"), &format!("{origin} · {value}"), pk::PREFAB_BLUE);
                } else {
                    let value = base.and_then(|record| read_prefab_field(record, &key).ok().flatten());
                    self.lines(&format!("{row}::Base"), &format!("Base · {}", value.as_ref().map_or_else(|| "—".into(), |value| display_value(value.as_ron()))), pk::MUTED);
                    let value = match &field.op { PrefabVariantOp::Remove => "Remove".into(), PrefabVariantOp::Set(raw) => display_value(raw.get_ron()) };
                    self.lines(&format!("{row}::Variant"), &format!("{origin} · {value}"), pk::PREFAB_BLUE);
                    self.action(&format!("{FIELD}{member}/{}", key.as_str()), "Revert Field to Base…", enabled);
                }
                if let Some(component) = component { components.insert(component); }
            }
            for component in components {
                self.lines(&format!("Member{member}::Component::{}", component.as_str()), &fields::title(component.as_str()), pk::MUTED);
                self.action(&format!("{COMPONENT}{member}/{}", component.as_str()), "Revert Component to Base…", enabled);
            }
        }
    }
}

fn display_value(value: &str) -> String {
    let mut chars = value.chars();
    let mut displayed: String = chars.by_ref().take(160).collect();
    if chars.next().is_some() { displayed.push('…'); }
    displayed
}

fn scope(name: &str) -> Option<(Option<u64>, PrefabApplyScope)> {
    if name == ALL { return Some((None, PrefabApplyScope::Instance)); }
    let (suffix, component) = match name.strip_prefix(COMPONENT) {
        Some(suffix) => (suffix, true),
        None => (name.strip_prefix(FIELD)?, false),
    };
    let (member, key) = suffix.split_once('/')?;
    let member = member.parse().ok()?;
    let key = key.parse().ok()?;
    Some((Some(member), if component { PrefabApplyScope::Component(key) } else { PrefabApplyScope::Field(key) }))
}

pub(crate) fn click(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !name.starts_with(PREFIX) { return false; }
    let Some(path) = selected(state) else { return true; };
    let inspected = state.inspect_prefab_asset(path);
    let entry = inspected.entry.as_ref();
    let variant = entry.and_then(|entry| entry.variant.as_ref());
    if name == LOCATE {
        let path = variant.map(|variant| &variant.base.path).or(inspected.recovery_base.as_ref()).cloned();
        drop(inspected);
        if let Some(path) = path {
            let Some(folder) = path.parent() else { return true; };
            state.open_dock_panel("project", "Project", &["tile_palette", "console"]);
            state.fold_assets = false;
            state.open_folder(folder.to_owned());
            state.project_search.clear();
            state.project_type_filter = Default::default();
            state.focus_panel = FocusPanel::Project;
            crate::control_actions::inspect_asset(state, path.clone());
            // The inspected asset and the Project command target are independent.
            let cursor = crate::project_panel::rows::Cursor::Asset(path);
            crate::project_panel::selection::single(state, cursor.clone());
            state.project_keyboard_cursor = Some(cursor);
            state.script_ui.project_reveal.set(true);
        }
    } else if name == RESCAN && entry.is_some_and(|entry| entry.variant_issue.is_some()) {
        drop(inspected);
        state.refresh_assets();
        state.reload_prefab_sources(app);
    } else if let Some(variant) = variant {
        if name == RESCAN {
            let source = me_scene::PrefabSourceRef::from(&variant.source);
            drop(inspected);
            apply::rescan_variant_source(state, app, &source);
        } else if let Some((member, scope)) = scope(name) && disabled(state, variant).is_none()
            && state.prefab_ui.tab_order.borrow().iter().any(|id| id == name)
        {
            let source = me_scene::PrefabSourceRef::from(&variant.source);
            drop(inspected);
            state.focus_panel = FocusPanel::Inspector;
            state.prefab_asset_focus = true;
            focus(state, name.into());
            apply::open_variant_revert(state, app, source, member, scope);
        }
    }
    true
}

pub(crate) fn key(code: KeyCode, shift: bool, repeat: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::None || state.focused_input != FocusedInput::None || selected(state).is_none() { return false; }
    let order = state.prefab_ui.tab_order.borrow();
    if !order.first().is_some_and(|id| id.starts_with(PREFIX)) { return false; }
    let current = prefab_ops::focus_target(state, &order).and_then(|id| order.iter().position(|entry| entry == id));
    if code == KeyCode::Tab {
        let index = match current {
            Some(index) if shift => index.checked_sub(1).unwrap_or(order.len() - 1),
            Some(index) => (index + 1) % order.len(),
            None if shift => order.len() - 1,
            None => 0,
        };
        let id = order[index].clone();
        drop(order);
        state.focus_panel = FocusPanel::Inspector;
        state.prefab_asset_focus = true;
        focus(state, id);
        return true;
    }
    if matches!(code, KeyCode::Enter | KeyCode::Space) && state.focus_panel == FocusPanel::Inspector && let Some(index) = current {
        let id = order[index].clone();
        drop(order);
        return repeat || click(&id, state, app);
    }
    false
}
