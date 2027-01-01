//! Prefab source banner and Inspector override decoration.

#[path = "inspector_prefab_popup.rs"]
pub(crate) mod inspector_prefab_popup;
#[path = "prefab_apply.rs"]
pub(crate) mod apply;
#[path = "inspector_prefab_confirm.rs"]
mod confirm;
#[path = "prefab_ops.rs"]
pub(crate) mod prefab_ops;
#[path = "inspector_prefab_fields.rs"]
mod fields;
#[path = "inspector_prefab_variant_asset.rs"]
pub(crate) mod variant_asset;
#[cfg(test)]
#[path = "inspector_prefab_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "inspector_prefab_locate_tests.rs"]
mod locate_tests;

pub(crate) use prefab_ops::PrefabUi;
use fields::{component_fold, field_controls};
use prefab_ops::{linked, resolved, revertible};
use crate::{kit, state::{CompKind, EditorState, FocusPanel, OpenMenu}, theme_ext::{pk, with_alpha}};
use me_app::App;
use me_ecs::{Entity, HierarchyOrder, ParentEntity};
use me_scene::{EntityRecord, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SceneName, prefab_diff::PrefabFieldId, prefab_instance::{PrefabVariantSourceFailure, RegisteredPrefabSource, RegisteredPrefabVariant}};
use me_scene::prefab_instance::nested::{NestedPrefabFailure, NestedPrefabHop, scene_position};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_ui::icons::lucide as ic;
use std::path::{Component, Path, PathBuf};

pub(crate) const FIELD_REVERT_WIDTH: f32 = 18.0;
pub(crate) const TOP_LOCK: &str = "Cannot delete or reparent Prefab child directly — Uncheck Active to hide, or Unpack Prefab first.";

pub(crate) fn field_overridden(world: &me_ecs::World, entity: Entity, key: &str) -> bool {
    world.get::<PrefabInstanceNode>(entity).is_some_and(|node| node.overridden_fields.contains(key))
}

#[cfg(test)]
pub(crate) fn field_controls_for_test(key: &str, entity: Entity) -> Vec<String> {
    field_controls(key, entity)
}

#[cfg(test)]
pub(crate) fn marks_control_directly_for_test(key: &str) -> bool {
    fields::marks_control_directly_for_test(key)
}

#[cfg(test)]
pub(crate) fn supports_list_apply_for_test(key: &str) -> bool {
    fields::supports_list_apply(key)
}

#[cfg(test)]
pub(crate) fn component_scope_for_test(app: &App, state: &EditorState, entity: Entity, key: &str) -> Option<PrefabApplyScope> {
    component_scope(app, state, entity, key)
}

pub(crate) fn hierarchy_mark(app: &App, entity: Entity) -> Option<(char, [f32; 4], [f32; 4], f32)> {
    let node = linked(app, entity)?;
    if entity != node.instance_root { return Some((ic::CORNER_DOWN_RIGHT, pk::PREFAB_BLUE, with_alpha(pk::PREFAB_BLUE, 0.88), 11.0)); }
    let color = match node.source_state {
        PrefabSourceState::MissingAsset | PrefabSourceState::UnsupportedVersion { .. } => pk::WARN,
        PrefabSourceState::InvalidAsset { .. } => pk::ERR,
        _ => pk::PREFAB_BLUE,
    };
    Some((ic::PACKAGE, color, pk::PREFAB_BLUE, 13.5))
}

fn hierarchy_label(app: &App, entity: Entity) -> String {
    app.world.get::<SceneName>(entity).map_or_else(|| format!("Entity #{}", stable_id(app, entity)), |name| name.0.clone())
}

fn stable_id(app: &App, entity: Entity) -> u64 {
    me_scene::scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits())
}

fn registered_source<'a>(app: &'a App, node: &PrefabInstanceNode) -> Option<&'a RegisteredPrefabSource> {
    app.world.get_resource::<PrefabSourceRegistry>()?.get(&node.source)
}

fn has_nested_source(app: &App, node: &PrefabInstanceNode) -> bool {
    registered_source(app, node).is_some_and(|source| source.variant.is_none() && source.variant_issue.is_none() && (source.nested.is_some() || source.nested_issue.is_some()))
}

pub(crate) fn editable_instance_source(state: &EditorState, app: &App, entity: Entity) -> Option<(PathBuf, me_base::AssetGuid)> {
    let node = linked(app, entity)?;
    let entry = registered_source(app, node)?;
    if !revertible(state, entity, node) || entry.template.is_none() || entry.variant.is_some()
        || entry.variant_issue.is_some() || entry.nested.is_some() || entry.nested_issue.is_some() {
        return None;
    }
    let guid = node.source_state.resolved_source()?.guid?;
    if node.source.guid.is_some_and(|expected| expected != guid) { return None; }
    Some((prefab_ops::source_path(state, node)?, guid))
}

fn source_record<'a>(app: &'a App, node: &PrefabInstanceNode) -> Option<&'a EntityRecord> {
    registered_source(app, node)?.template.as_ref()?.entities.iter().find(|record| record.stable_id == node.source_entity_id)
}

fn base_record<'a>(variant: &'a RegisteredPrefabVariant, node: &PrefabInstanceNode) -> Option<&'a EntityRecord> {
    variant.base_template.entities.iter().find(|record| record.stable_id == node.source_entity_id)
}

/// The effective source for a member key, including stored values during source failure.
pub(crate) fn origin_label(app: &App, entity: Entity, key: &str) -> &'static str {
    let Some(node) = linked(app, entity) else { return "Instance"; };
    let Ok(field) = key.parse::<PrefabFieldId>() else { return "Instance"; };
    if field.is_root_placement(entity == node.instance_root) { return "Instance"; }
    let component = field.component_key();
    if node.overridden_fields.contains(key) || component.is_some_and(|key| node.overridden_fields.contains(key)) { return "Instance"; }
    template_origin_label(app, node, &field)
}

fn template_origin_label(app: &App, node: &PrefabInstanceNode, field: &PrefabFieldId) -> &'static str {
    if !resolved(node) { return "Stored"; }
    let source = registered_source(app, node);
    if let Some(variant) = source.and_then(|source| source.variant.as_ref()) {
        let effective = variant.effective_keys.get(&node.source_entity_id);
        return if effective.is_some_and(|keys| keys.contains(field) || field.component_key().and_then(|key| key.parse().ok()).is_some_and(|key| keys.contains(&key))) { "Variant" } else { "Base" };
    }
    if let Some(link) = source.and_then(|source| source.nested.as_ref())
        .and_then(|nested| nested.authored.entities.iter().find(|record| record.stable_id == node.source_entity_id))
        .and_then(|record| record.prefab_link.as_ref()) {
        if node.source_entity_id == link.instance_root_id && field.is_root_placement(true)
            || link.overridden_fields.contains(field.as_str())
            || field.component_key().is_some_and(|key| link.overridden_fields.contains(key)) { return "P"; }
        return "C";
    }
    "Base"
}

fn revert_target(app: &App, entity: Entity, node: &PrefabInstanceNode) -> String {
    if prefab_ops::variant_base(app, node).is_some() { return "Variant".into(); }
    if let Some(position) = scene_position(&app.world, entity) { return format!("P / {}", position.name); }
    "Prefab".into()
}

pub(super) fn base_path(app: &App, state: &EditorState, node: &PrefabInstanceNode) -> Option<PathBuf> {
    if !resolved(node) { return None; }
    let base = &registered_source(app, node)?.variant.as_ref()?.base;
    let relative = Path::new(&base.relative);
    if !relative.components().all(|part| matches!(part, Component::Normal(_))) { return None; }
    let path = state.project_root.join(relative);
    (path.starts_with(&state.assets_root) && path.is_file()).then_some(path)
}

use std::cell::RefCell;
#[cfg(test)]
use std::cell::Cell;

const MAX_MEMBER_CACHE: usize = 8;

struct MemberCacheEntry {
    world_id: me_ecs::bevy_ecs::world::WorldId,
    root: Entity,
    arch_gen: me_ecs::bevy_ecs::archetype::ArchetypeGeneration,
    prefab_count: usize,
    change_tick: u32,
    members: Vec<Entity>,
}

thread_local! {
    static MEMBER_CACHE: RefCell<Vec<MemberCacheEntry>> = const { RefCell::new(Vec::new()) };
    #[cfg(test)]
    static MEMBER_SCAN_COUNT: Cell<usize> = const { Cell::new(0) };
}

fn prefab_entity_count(world: &me_ecs::World) -> usize {
    let Some(prefab_id) = world.component_id::<PrefabInstanceNode>() else { return 0; };
    world.archetypes().iter().filter(|a| a.contains(prefab_id)).map(|a| a.entities().len()).sum()
}

fn members(app: &App, root: Entity) -> Vec<Entity> {
    let world_id = app.world.id();
    let arch_gen = app.world.archetypes().generation();
    let prefab_count = prefab_entity_count(&app.world);
    let change_tick = app.world.read_change_tick().get();

    if let Some(cached) = MEMBER_CACHE.with(|cache| {
        let mut entries = cache.borrow_mut();
        if entries.first().is_some_and(|e| e.world_id != world_id) {
            entries.clear();
            return None;
        }
        entries.iter().find(|e| {
            e.root == root
                && e.arch_gen == arch_gen
                && e.prefab_count == prefab_count
                && e.change_tick == change_tick
                && e.members.iter().all(|&m| m == root || linked(app, m).is_some_and(|n| n.instance_root == root))
        }).map(|e| e.members.clone())
    }) {
        return cached;
    }

    #[cfg(test)]
    MEMBER_SCAN_COUNT.with(|c| c.set(c.get() + 1));

    let mut children = std::collections::HashMap::<_, Vec<_>>::new();
    if let Some(prefab_id) = app.world.component_id::<PrefabInstanceNode>() {
        for archetype in app.world.archetypes().iter().filter(|a| a.contains(prefab_id)) {
            for entity in archetype.entities() {
                let e = entity.id();
                if e == root || !linked(app, e).is_some_and(|node| node.instance_root == root) { continue; }
                let parent = app.world.get::<ParentEntity>(e).map_or(root, |p| p.0);
                children.entry(parent).or_default().push(e);
            }
        }
    }
    for group in children.values_mut() {
        group.sort_by_key(|&e| (app.world.get::<HierarchyOrder>(e).map_or(u32::MAX, |order| order.0), stable_id(app, e)));
    }
    let mut result = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        result.push(entity);
        if let Some(group) = children.remove(&entity) { stack.extend(group.into_iter().rev()); }
    }
    MEMBER_CACHE.with(|cache| {
        let mut entries = cache.borrow_mut();
        entries.retain(|e| e.root != root);
        if entries.len() >= MAX_MEMBER_CACHE {
            entries.remove(0);
        }
        entries.push(MemberCacheEntry { world_id, root, arch_gen, prefab_count, change_tick, members: result.clone() });
    });
    result
}

fn overrides(app: &App, entity: Entity) -> Vec<&str> {
    let Some(node) = linked(app, entity) else { return Vec::new(); };
    node.overridden_fields.iter().map(String::as_str).filter(|key| !me_scene::prefab_diff::is_override_metadata(key))
        .filter(|key| entity != node.instance_root || !me_scene::prefab_diff::ROOT_PLACEMENT_KEYS.contains(key)).collect()
}

fn count(app: &App, root: Entity) -> usize {
    members(app, root).into_iter().map(|entity| overrides(app, entity).len()).sum()
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    kit::text_grow_in(tree, parent, id, text, 11.0, color, FontKind::Sans);
}

fn strip(tree: &mut UiTree, parent: UiNodeId, id: &str, x: f32, height: f32) -> UiNodeId {
    let child = tree.spawn(format!("{id}::ovr_bar"), WidgetKind::Panel, UiStyle {
        width: Some(3.0), height: Some(height), absolute_pos: Some([x, 0.0]), corner_radius: 0.0, fill_color: pk::PREFAB_BLUE, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, child);
    child
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, icon: Option<char>, size: [f32; 2], enabled: bool, active: bool) -> UiNodeId {
    let focused = state.focus_panel == FocusPanel::Inspector && state.prefab_ui.keyboard.as_deref() == Some(id);
    let fill = if enabled && active { pk::PREFAB_BG } else if enabled && state.hovered == id { pk::HOVER } else { pk::INPUT };
    let color = if enabled && active { pk::PREFAB_BLUE } else if enabled { pk::HI } else { pk::MUTED };
    let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, width: Some(size[0]), height: Some(size[1]), gap: 3.0,
        fill_color: fill, border_width: 1.0, border_color: if focused { pk::PINK } else { pk::INPUT_BORDER },
        corner_radius: 3.0, flex_shrink: 0.0, justify: Some(Align::Center), align_items: Some(Align::Center), ..Default::default()
    });
    if let Some(glyph) = icon {
        let icon = kit::icon(tree, format!("{id}::ic"), glyph, 11.0, color);
        tree.add_child(node, icon);
    }
    if !text.is_empty() {
        let text = kit::text(tree, format!("{id}::lbl"), text, 10.5, color, FontKind::Sans, Some(size[0] - 4.0));
        let style = tree.get(text).unwrap().style;
        tree.set_style(text, UiStyle { text_align: me_ui::TextAlign::Center, ..style });
        tree.add_child(node, text);
    }
    tree.add_child(parent, node);
    node
}

pub(crate) fn focus(state: &mut EditorState, id: String) {
    state.prefab_ui.focus_fallbacks.clear();
    state.prefab_ui.keyboard = Some(id);
    state.prefab_ui.reveal.set(true);
}

pub(crate) fn build_banner(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, width: f32) {
    let Some(node) = linked(app, entity) else { return; };
    let narrow = width < 230.0;
    let compact = width < 280.0;
    let pad = if narrow { 6.0 } else if compact { 8.0 } else { 10.0 };
    let banner = tree.spawn("InspPrefabBanner", WidgetKind::Panel, UiStyle { gap: 3.0, fill_color: pk::TITLE_BOX, corner_radius: 0.0, pad: Some([0.0, 3.0, 0.0, 0.0]), flex_shrink: 0.0, ..Default::default() });
    tree.add_child(content, banner);
    if node.instance_root != entity {
        let row = kit::row_in(tree, banner, "PrefabMemberRow", if narrow { 20.0 } else { 22.0 }, 4.0, [pad; 2]);
        let root = hierarchy_label(app, node.instance_root);
        let text = if narrow { format!("↳ {root}") } else { format!("↳ Member of '{root}' (#{})", node.instance_root_id) };
        label(tree, row, "PrefabMemberRow::lbl", &text, pk::MUTED);
        button(tree, state, row, "PrefabSelectRootBtn", "Root ↗", None, [48.0, 18.0], true, false);
    }

    let path = node.source_state.resolved_source().map_or_else(|| node.source.path.clone(), |source| source.path);
    let file = path.rsplit(['/', '\\']).next().unwrap_or(&path);
    let entry = registered_source(app, node);
    let position = scene_position(&app.world, entity);
    let nested_issue = entry.and_then(|source| source.nested_issue.as_ref());
    let variant = entry.and_then(|source| source.variant.as_ref());
    let issue = entry.and_then(|source| source.variant_issue.as_ref());
    let is_variant = variant.is_some() || issue.is_some();
    let (title, tint, upgraded) = match &node.source_state {
        _ if nested_issue.is_some() => (file.into(), pk::ERR, None),
        PrefabSourceState::Resolved { .. } if is_variant => ("Prefab Variant".into(), pk::PREFAB_BLUE, None),
        _ if issue.is_some() => ("Prefab Variant Unavailable".into(), pk::ERR, None),
        PrefabSourceState::Resolved { source_schema_version, .. } => {
            let current = me_scene::format::SCENE_SCHEMA_VERSION;
            let title = if narrow { file.into() } else if node.instance_root == entity { format!("Prefab: {file}") }
                else { format!("Source: {file} · {}", source_record(app, node).map_or_else(|| hierarchy_label(app, entity), |record| record.name.clone())) };
            (title, pk::PREFAB_BLUE, (*source_schema_version < current).then(|| format!("v{source_schema_version} → v{current} mem")))
        }
        PrefabSourceState::MissingAsset => (format!("Missing Prefab: {file}"), pk::WARN, None),
        PrefabSourceState::InvalidAsset { .. } => (format!("Corrupt Prefab: {file}"), pk::ERR, None),
        PrefabSourceState::UnsupportedVersion { found_version, max_supported } => (format!("Newer Schema (v{found_version} > v{max_supported})"), pk::WARN, None),
    };
    if nested_issue.is_some() {
        wrapped_notice(tree, banner, "PrefabNestedUnavailable", "Nested dependency unavailable", pk::ERR, width, pad);
    }
    let source = kit::row_in(tree, banner, "PrefabSourceRow", 22.0, 4.0, [pad; 2]);
    let icon = kit::icon(tree, "PrefabSourceRow::ic", if resolved(node) { ic::PACKAGE } else { ic::TRIANGLE_ALERT }, 13.0, tint);
    tree.add_child(source, icon);
    label(tree, source, "PrefabSourceRow::lbl", &title, tint);
    let nested_parent = has_nested_source(app, node);
    let (select, icon, select_width) = if nested_parent { ("Select P", None, 53.0) }
        else if narrow { ("", Some(ic::LINK), 22.0) } else { ("Select", None, 48.0) };
    button(tree, state, source, "PrefabSelectAssetBtn", select, icon, [select_width, 20.0], prefab_ops::source_path(state, node).is_some(), false);
    if editable_instance_source(state, app, entity).is_some() {
        if compact {
            wide_button(tree, state, banner, "OpenInstancePrefabBtn", "Open Prefab", width, pad, true);
        } else {
            button(tree, state, source, "OpenInstancePrefabBtn", "Open Prefab", None, [76.0, 20.0], true, false);
        }
    }
    if let Some(text) = upgraded { notice(tree, banner, "InspPrefabBanner::upgraded", &text, pk::MUTED, pad); }
    if !resolved(node) {
        let text = "Stored scene values · Revert & Apply disabled";
        if nested_issue.is_some() {
            wrapped_notice(tree, banner, "InspPrefabBanner::stored", "Stored scene values · Revert & Apply disabled while the nested dependency is unavailable", pk::MUTED, width, pad);
        } else if is_variant { wrapped_notice(tree, banner, "InspPrefabBanner::stored", text, pk::MUTED, width, pad); }
        else { notice(tree, banner, "InspPrefabBanner::stored", text, pk::MUTED, pad); }
    }
    if !is_variant && nested_issue.is_none() && let PrefabSourceState::InvalidAsset { reason } = &node.source_state {
        let max = ((width - pad * 2.0) / 5.8) as usize;
        let mut chars = reason.chars();
        for line in 0..2 {
            let text: String = chars.by_ref().take(max).collect();
            if !text.is_empty() { notice(tree, banner, &format!("InspPrefabBanner::reason{line}"), &text, pk::ERR, pad); }
        }
    }
    if state.is_playing { notice(tree, banner, "InspPrefabBanner::play", "Prefab revert/apply disabled in Play Mode", pk::MUTED, pad); }

    let row = kit::row_in(tree, banner, "PrefabBannerActions", 22.0, 0.0, [pad; 2]);
    let total = count(app, node.instance_root);
    let confirming = state.prefab_ui.apply.session.is_some();
    let can_revert = prefab_ops::can_revert_instance(state, app, node);
    let toggle = if !resolved(node) { format!("Stored ({total})") } else if narrow { format!("Ovr ({total})") }
        else if compact { format!("Overrides ({total})") } else { format!("Overrides ({total}) ▾") };
    let widths = if narrow { [48.0, 54.0, 18.0, 56.0] } else if compact { [84.0, 52.0, 18.0, 48.0] } else { [105.0, 68.0, 18.0, 58.0] };
    let stored_width = if is_variant || nested_parent { (kit::measure(&toggle, 10.5, FontKind::Sans) + 6.0).max(60.0) } else { 60.0 };
    let toggle = button(tree, state, row, "PrefabOverridesBtn", &toggle, None, [if resolved(node) { widths[0] } else { stored_width }, 20.0], true, state.open_menu == OpenMenu::PrefabOverrides);
    if total == 0 && state.open_menu != OpenMenu::PrefabOverrides {
        let id = tree.get(toggle).unwrap().children[0];
        tree.set_style(id, UiStyle { text_color: pk::MUTED, ..tree.get(id).unwrap().style });
    }
    space(tree, row, "PrefabBannerActions::gap1", if resolved(node) { 4.0 } else { 6.0 });
    if resolved(node) {
        let revert_text = if position.is_some() && !is_variant { "Revert P" } else if compact { "Revert" } else { "Revert All" };
        button(tree, state, row, "PrefabRevertAllBtn", revert_text, None, [widths[1], 20.0], can_revert, false);
        space(tree, row, "PrefabBannerActions::gap2", 2.0);
        button(tree, state, row, "PrefabRevertMenuBtn", "", Some(ic::CHEVRON_DOWN), [widths[2], 20.0], can_revert, state.open_menu == OpenMenu::PrefabRevertAll);
        space(tree, row, "PrefabBannerActions::gap3", 4.0);
    } else if !is_variant && !nested_parent && !confirming && !matches!(node.source_state, PrefabSourceState::UnsupportedVersion { .. }) {
        button(tree, state, row, "PrefabRescanSourceBtn", "Re-scan", None, [62.0, 20.0], !state.is_playing, false);
        space(tree, row, "PrefabBannerActions::gap3", 6.0);
    }
    button(tree, state, row, "PrefabUnpackBtn", "Unpack", None, [if resolved(node) { widths[3] } else { 54.0 }, 20.0], prefab_ops::can_unpack(state, app, node), false);
    if (is_variant || nested_parent) && !resolved(node) && !confirming { wide_button(tree, state, banner, apply::RESCAN, "Re-scan", width, pad, !state.is_playing); }
    if let Some(issue) = nested_issue {
        wrapped_notice(tree, banner, "PrefabNestedIssue", &format!("Position #{} · {}", issue.position, nested_failure_label(&issue.failure)), pk::ERR, width, pad);
        let descendant_issue = issue.parent.path != path;
        if descendant_issue {
            wrapped_notice(tree, banner, "PrefabNestedIssueParent", &format!("Owning Prefab: {}", issue.parent.path), pk::MUTED, width, pad);
        }
        let label = if descendant_issue { "Child" } else { "C" };
        wrapped_notice(tree, banner, "PrefabNestedIssueChild", &format!("{label}: {}", issue.child.path), pk::MUTED, width, pad);
    }
    if is_variant {
        wrapped_notice(tree, banner, "PrefabVariantPath", &format!("Variant: {path}"), pk::MUTED, width, pad);
        let base = issue.map(|issue| issue.base.clone()).or_else(|| variant.map(|variant| PrefabSourceRef::from(&variant.base)));
        if let Some(base) = base {
            let path = if base.path.is_empty() { "Unknown" } else { &base.path };
            wrapped_notice(tree, banner, "PrefabBasePath", &format!("Base: {path}"), pk::MUTED, width, pad);
            if issue.is_some() && let Some(guid) = base.guid {
                wrapped_notice(tree, banner, "PrefabBaseGuid", &format!("Base GUID: {guid}"), pk::MUTED, width, pad);
            }
        }
        if let Some(issue) = issue {
            wrapped_notice(tree, banner, "PrefabVariantIssue", &variant_reason(&issue.failure), pk::ERR, width, pad);
        } else {
            wide_button(tree, state, banner, "PrefabSelectBaseBtn", "Select Base", width, pad, base_path(app, state, node).is_some());
        }
    }
    if state.prefab_ui.lock_notice.is_some_and(|(target, time)| target == entity && time.elapsed().as_millis() < 2400) {
        for (i, text) in ["Cannot delete or reparent Prefab child directly", "Uncheck Active to hide, or Unpack Prefab first."].into_iter().enumerate() {
            notice(tree, banner, &format!("InspPrefabBanner::lock{i}"), text, pk::WARN, pad);
        }
    }
    if !confirming && apply::pending_reason(state, node).is_some() {
        let pending = kit::row_in(tree, banner, "PrefabApplyPendingRow", 24.0, 4.0, [pad; 2]);
        label(tree, pending, "PrefabApplyPendingRow::label", "Saved · refresh pending", pk::WARN);
        // The unresolved source banner already has a Re-scan action.
        if resolved(node) || !is_variant && !nested_parent && matches!(node.source_state, PrefabSourceState::UnsupportedVersion { .. }) {
            button(tree, state, pending, apply::RESCAN, "Re-scan", None, [62.0, 24.0], !state.is_playing, false);
        }
    } else if let Some(message) = apply::success(state, node) {
        for (index, line) in confirm::wrap(message, width - pad * 2.0).iter().enumerate() {
            notice(tree, banner, &format!("InspPrefabBanner::applied{index}"), line, pk::HI, pad);
        }
    }
    if let Some(position) = position {
        wrapped_notice(tree, banner, "PrefabNestedPosition", &format!("{} · Position #{}", position.name, position.position_id), pk::HI, width, pad);
        let target = if is_variant { "Base → Variant → Scene" } else { "P → Scene" };
        let parent = if is_variant { "Variant" } else { "P" };
        if position.ancestry.len() < 2 {
            if position.ancestry.len() == 1 { wrapped_notice(tree, banner, "PrefabNestedOrigin", &nested_origin(1, target), pk::PREFAB_BLUE, width, pad); }
            wrapped_notice(tree, banner, "PrefabNestedParentPath", &format!("{parent}: {}", position.parent.path), pk::MUTED, width, pad);
            wrapped_notice(tree, banner, "PrefabNestedChildPath", &format!("C: {}", position.child.path), pk::MUTED, width, pad);
        } else {
            let origin = nested_origin(position.ancestry.len(), target);
            wrapped_notice(tree, banner, "PrefabNestedOrigin", &origin, pk::PREFAB_BLUE, width, pad);
        }
        wide_button(tree, state, banner, "PrefabSelectNestedChildBtn", "Select C", width, pad, prefab_ops::nested_child_path(state, &position).is_some());
        wide_button(tree, state, banner, "PrefabRevertNestedPositionBtn", &format!("Revert Position Overrides to {parent}"), width, pad, prefab_ops::can_revert_position(state, app, node, &position));
        if position.ancestry.len() > 1 {
            wrapped_notice(tree, banner, "PrefabNestedParentPath", &format!("{parent}: {}", position.parent.path), pk::MUTED, width, pad);
            for (index, hop) in position.ancestry.iter().enumerate() {
                wrapped_notice(tree, banner, &format!("PrefabNestedHop{index}"), &nested_hop(index, hop), pk::MUTED, width, pad);
            }
        }
        wrapped_notice(tree, banner, "PrefabNestedLock", "Scene structure and position root placement are locked", pk::MUTED, width, pad);
    } else if nested_parent {
        wrapped_notice(tree, banner, "PrefabNestedParentPath", &format!("P: {path}"), pk::MUTED, width, pad);
    }
    kit::hline_in(tree, banner, "InspPrefabBanner::divider");
}

pub(super) fn nested_origin(depth: usize, target: &str) -> String {
    (0..depth).rev().map(nested_layer).chain(std::iter::once(target.to_owned())).collect::<Vec<_>>().join(" → ")
}

fn nested_layer(index: usize) -> String {
    if index == 0 { "C".into() } else { format!("C{}", index + 1) }
}

pub(super) fn nested_hop(index: usize, hop: &NestedPrefabHop) -> String {
    format!("{} · Position #{} · Member #{}\n{}", nested_layer(index), hop.position_id, hop.child_member, hop.child.path)
}

fn nested_failure_label(failure: &NestedPrefabFailure) -> &'static str {
    match failure {
        NestedPrefabFailure::Missing => "Child Prefab missing",
        NestedPrefabFailure::Cycle(_) => "Dependency cycle",
        NestedPrefabFailure::Depth => "Nesting depth exceeded",
        NestedPrefabFailure::UnsupportedType => "Unsupported Prefab type",
        NestedPrefabFailure::GuidConflict(_) => "Child GUID conflict",
        NestedPrefabFailure::InvalidPath(_) => "Invalid child path",
        NestedPrefabFailure::Corrupt(_) => "Child Prefab is corrupt",
        NestedPrefabFailure::UnsupportedVersion(_) => "Unsupported child schema",
        NestedPrefabFailure::Mapping(_) => "Invalid member mapping",
        NestedPrefabFailure::Topology(_) => "Nested topology mismatch",
        NestedPrefabFailure::Reference(_) => "Invalid nested reference",
    }
}

pub(crate) fn hover_status(app: &App, state: &EditorState) -> Option<String> {
    let entity = state.inspected_entity()?;
    let node = linked(app, entity)?;
    if matches!(state.hovered.as_str(), "PrefabSourceRow" | "PrefabSelectAssetBtn") {
        let source = node.source_state.resolved_source().unwrap_or_else(|| node.source.clone());
        return Some(source.guid.map_or_else(|| source.path.clone(), |guid| format!("{} · GUID {guid}", source.path)));
    }
    if state.hovered == "PrefabSelectBaseBtn" {
        let base = &registered_source(app, node)?.variant.as_ref()?.base;
        return Some(base.guid.map_or_else(|| base.relative.clone(), |guid| format!("{} · GUID {guid}", base.relative)));
    }
    if state.hovered == "PrefabSelectNestedChildBtn" {
        let source = scene_position(&app.world, entity)?.child;
        return Some(source.guid.map_or_else(|| source.path.clone(), |guid| format!("{} · GUID {guid}", source.path)));
    }
    if let Some(key) = state.hovered.strip_prefix("PrefabOrigin_") { return fields::origin_status(app, entity, node, key); }
    let key = state.hovered.strip_prefix("RevertField_")?.parse().ok()?;
    if !revertible(state, entity, node) { return None; }
    let target = revert_target(app, entity, node);
    if state.hovered == "RevertField_tilemap.cells" { return Some(format!("Revert Painted Cells to {target}")); }
    let value = me_scene::prefab_diff::read_prefab_field(source_record(app, node)?, &key).ok()??;
    let preview = value.as_ron().chars().take(60).collect::<String>();
    Some(format!("Revert to {target} ({preview})"))
}

fn variant_reason(failure: &PrefabVariantSourceFailure) -> String {
    let (layer, state) = match failure {
        PrefabVariantSourceFailure::PrefabVariantCycle => return "PrefabVariantCycle · The base reference forms a cycle".into(),
        PrefabVariantSourceFailure::PrefabVariantParentNotBase => return "PrefabVariantParentNotBase · The requested base is a variant".into(),
        PrefabVariantSourceFailure::Base(state) => ("Base", state),
        PrefabVariantSourceFailure::Direct(state) => ("Variant", state),
    };
    match state {
        PrefabSourceState::MissingAsset => format!("{layer} Prefab is missing"),
        PrefabSourceState::InvalidAsset { reason } => format!("{layer} Prefab: {reason}"),
        PrefabSourceState::UnsupportedVersion { found_version, max_supported } => format!("{layer} Prefab schema v{found_version} exceeds v{max_supported}"),
        PrefabSourceState::Resolved { .. } => format!("{layer} Prefab is unavailable"),
    }
}

fn wrapped_notice(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32, pad: f32) {
    for (index, line) in confirm::wrap(text, width - pad * 2.0).iter().enumerate() {
        notice(tree, parent, &format!("{id}::{index}"), line, color, pad);
    }
}

fn wide_button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, width: f32, pad: f32, enabled: bool) {
    let row = kit::row_in(tree, parent, format!("{id}::row"), 24.0, 0.0, [pad; 2]);
    button(tree, state, row, id, text, None, [width - pad * 2.0, 24.0], enabled, false);
}

fn notice(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], pad: f32) {
    let row = kit::row_in(tree, parent, format!("{id}::row"), 16.0, 0.0, [pad; 2]);
    label(tree, row, id, text, color);
}

fn space(tree: &mut UiTree, parent: UiNodeId, id: &str, width: f32) {
    kit::panel_in(tree, parent, id, UiStyle { width: Some(width), corner_radius: 0.0, flex_shrink: 0.0, hit_test_transparent: true, ..Default::default() });
}

pub(crate) fn clear_frame(state: &EditorState) {
    state.prefab_ui.layout_owner.set(None);
    state.prefab_ui.field_hits.borrow_mut().clear();
    state.prefab_ui.menu_hits.borrow_mut().clear();
    state.prefab_ui.tab_order.borrow_mut().clear();
}

pub(crate) fn decorate_header_field(tree: &mut UiTree, app: &App, state: &EditorState, entity: Entity, width: f32, key: &str) {
    if let Some(node) = linked(app, entity) { fields::decorate_field(tree, app, state, node, entity, width, key); }
}

pub(crate) fn decorate(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, width: f32) {
    let Some(node) = linked(app, entity) else { return; };
    state.prefab_ui.layout_owner.set(Some(entity));
    fields::decorate(tree, app, state, content, entity, node, width);
}

use me_scene::{prefab_diff::PrefabMeshSection, transaction::PrefabApplyScope};

fn mesh_menu(section: PrefabMeshSection) -> &'static str {
    match section {
        PrefabMeshSection::Filter => "CompMenu_MeshFilter",
        PrefabMeshSection::Renderer => "CompMenu_MeshRenderer",
        PrefabMeshSection::Material => "CompMenu_Material",
    }
}

fn component_scope(app: &App, state: &EditorState, entity: Entity, key: &str) -> Option<PrefabApplyScope> {
    if matches!(key, "fixed_joint_2d" | "hinge_joint_2d" | "distance_joint_2d" | "spring_joint_2d" | "prismatic_joint_2d" | "fixed_joint_3d" | "hinge_joint_3d" | "distance_joint_3d" | "spring_joint_3d" | "prismatic_joint_3d" | "configurable_joint_3d" | "rigid_body_3d" | "collider_3d" | "nav_agent_3d")
        && matches!(state.open_menu, OpenMenu::CanvasPicker | OpenMenu::CompContext)
        && (crate::inspector_actions::components::current_owner(state, app) != Some(entity)
            || !crate::inspector_actions::components::blocked(state, app, entity).is_empty()) { return None; }
    if key == "lod_group" {
        if !crate::inspector_actions::components::blocked(state, app, entity).is_empty() { return None; }
        if state.open_menu == OpenMenu::CanvasPicker && crate::inspector_lod_group::target(state, app) != Some(entity) { return None; }
    }
    if matches!(key, "dir_light" | "point_light" | "spot_light") {
        if !crate::inspector_actions::components::blocked(state, app, entity).is_empty() { return None; }
        // A stale live menu must not apply a removal. Removed components have a separate popup.
        if state.open_menu == OpenMenu::CompContext {
            match key {
                "dir_light" => { app.world.get::<me_render::DirectionalLight>(entity)?; }
                "point_light" => { app.world.get::<me_render::PointLight>(entity)?; }
                _ => { app.world.get::<me_render::SpotLight>(entity)?; }
            }
        }
    }
    if key != "mesh" { return key.parse().ok().map(PrefabApplyScope::Component); }
    let node = linked(app, entity)?;
    if node.overridden_fields.contains("mesh") {
        // Never promote a stale presence marker to a whole-component write.
        let local = app.world.get::<me_render::MeshRenderer>(entity).is_some();
        let inherited = source_record(app, node)?.mesh.is_some();
        let added = local && !inherited && state.open_menu == OpenMenu::CompContext && state.context_comp == Some(CompKind::MeshRenderer);
        let removed = !local && inherited && state.open_menu == OpenMenu::PrefabComponentContext;
        if !added && !removed { return None; }
        return key.parse().ok().map(PrefabApplyScope::Component);
    }
    if state.open_menu != OpenMenu::CompContext { return None; }
    let section = match state.context_comp? {
        CompKind::MeshFilter if app.world.get::<me_render::SkinnedMesh3D>(entity).is_none() => PrefabMeshSection::Filter,
        CompKind::MeshRenderer => PrefabMeshSection::Renderer,
        CompKind::Material => PrefabMeshSection::Material,
        _ => return None,
    };
    section.fields().iter().any(|&field| node.overridden_fields.contains(field)).then_some(PrefabApplyScope::MeshSection(section))
}

pub(crate) fn component_context_key(state: &EditorState) -> Option<String> {
    if state.open_menu == OpenMenu::PrefabComponentContext { return state.prefab_ui.target.clone(); }
    if state.open_menu == OpenMenu::CanvasPicker {
        return Some(match state.canvas_picker.as_deref()? {
            crate::inspector_lod_group::MENU if state.lod_inspector.menu_matches(state.inspected_entity(), state.scene_is_2d) => "lod_group",
            crate::inspector_image_fill::gradient::MENU => "ui_image",
            crate::inspector_2d::inspector_sprite_shape_2d::MENU => "sprite_shape_2d",
            "CompMenu_LayoutGroup" => "layout_group",
            "CompMenu_LayoutElement" => "layout_element",
            "P2FixedMenu" => "fixed_joint_2d",
            "P2HingeMenu" => "hinge_joint_2d",
            "P2DistanceMenu" => "distance_joint_2d",
            "P2SpringMenu" => "spring_joint_2d",
            "P2PrismaticMenu" => "prismatic_joint_2d",
            "Menu_Fj3d" => "fixed_joint_3d",
            "Menu_Hj3d" => "hinge_joint_3d",
            "Menu_Dj3d" => "distance_joint_3d",
            "Menu_Sj3d" => "spring_joint_3d",
            "Menu_Pj3d" => "prismatic_joint_3d",
            "Menu_Cfg3D" => "configurable_joint_3d",
            "CompMenu_SpriteIk2D" => "sprite_ik_2d",
            picker => if let Some((key, _, _)) = fields::authoring_2d::COMPONENTS.iter().find(|(_, _, menu)| *menu == picker) { *key }
                else { return component_kind_key(crate::inspector_actions::comp_from_trigger(picker)?); },
        }.into());
    }
    if state.open_menu == OpenMenu::CompContext && crate::inspector_actions::components::stale_component_menu(state) { return None; }
    component_kind_key(state.context_comp?)
}

fn component_kind_key(kind: CompKind) -> Option<String> {
    Some(match kind {
        CompKind::Sprite => "sprite", CompKind::UiImage => "ui_image", CompKind::UiText => "ui_text", CompKind::UiButton => "ui_button",
        CompKind::UiRawImage => "ui_raw_image", CompKind::UiMask => "ui_mask", CompKind::CanvasGroup => "ui_canvas_group",
        CompKind::UiCanvas => "ui_canvas", CompKind::CanvasScaler => "canvas_scaler",
        CompKind::LayoutGroup => "layout_group", CompKind::LayoutElement => "layout_element",
        CompKind::ContentSizeFitter => "content_size_fitter", CompKind::AspectRatioFitter => "aspect_ratio_fitter",
        CompKind::Standard(kind) => fields::fold_component(kind.header().0)?,
        CompKind::CanvasControl(control) => fields::fold_component(control.fold_id())?,
        CompKind::Transform => "transform", CompKind::MeshFilter | CompKind::MeshRenderer | CompKind::Material => "mesh",
        CompKind::DirectionalLight => "dir_light", CompKind::PointLight => "point_light", CompKind::SpotLight => "spot_light",
        CompKind::Camera => "camera", CompKind::AudioSource => "audio_source", CompKind::AudioListener => "audio_listener",
        CompKind::Timeline => "timeline", CompKind::Animator => "animator",
        CompKind::Decal => "decal_projector",
        CompKind::AdvancedPbr3D => "advanced_pbr_3d",
        CompKind::HumanoidAvatar3D => "humanoid_avatar_3d",
        CompKind::TimelineDirector => "timeline_director",
        CompKind::Tilemap => "tilemap",
        CompKind::SpriteSkin2D => "sprite_skin_2d",
        CompKind::TilemapCollider2D => "tilemap_collider_2d",
        CompKind::AnimationPlayer2D => "animation_player_2d",
        CompKind::Light2D => "light_2d", CompKind::ShadowCaster2D => "shadow_caster_2d",
        CompKind::RigidBody2D => "rigid_body_2d", CompKind::Collider2D => "collider_2d",
        CompKind::RigidBody => "rigid_body_3d", CompKind::Collider => "collider_3d", CompKind::NavAgent3D => "nav_agent_3d",
        CompKind::CharacterController3D => me_scene::physics_3d_inspector::CHARACTER_CONTROLLER_3D.key,
        CompKind::NavSurface3D => "navmesh_surface_3d",
        CompKind::NavLink3D => "navmesh_link_3d",
        CompKind::NavObstacle3D => "navmesh_obstacle_3d",
        CompKind::ScriptSlot(slot) => return Some(format!("scripts.{slot}")),
        CompKind::GraphicEffect(kind) => kind.component(),
        _ => return None,
    }.into())
}

pub(crate) fn augment_component_entries(app: &App, state: &EditorState, entries: Vec<crate::menu_engine::MenuEntry>) -> Vec<crate::menu_engine::MenuEntry> {
    let ([entity], Some(key)) = (state.inspected_entities(), component_context_key(state)) else { return entries; };
    let mut prefab = inspector_prefab_popup::component_entries(app, state, *entity, &key);
    if prefab.is_empty() { return entries; }
    prefab.push(crate::menu_engine::MenuEntry::Separator);
    prefab.extend(entries);
    prefab
}

/// Register tab order from the current tree and reveal the keyboard target after layout.
pub(crate) fn place_focus(tree: &mut UiTree, app: &App, state: &EditorState) -> bool {
    let asset = crate::workspace::find_rect(tree, variant_asset::ANCHOR).is_some();
    let entity = state.inspected_entity().filter(|entity| linked(app, *entity).is_some());
    if !asset && entity.is_none() { return false; }
    let Some(content) = tree.find_by_name("InspectorContent") else { return false; };
    let Some(body) = crate::workspace::find_rect(tree, "InspectorBody") else { return false; };
    let content_rect = tree.get(content).unwrap().computed_rect;
    let mut nodes = vec![content];
    let mut order = state.prefab_ui.tab_order.borrow_mut();
    if !asset && let Some(entity) = entity {
        order.clear();
        if crate::workspace::find_rect(tree, "InspLockBtn").is_some() { order.push("InspLockBtn".into()); }
        while let Some(id) = nodes.pop() {
            let node = tree.get(id).unwrap();
            let name = node.name.as_str();
            if !name.contains("::") && (matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::Toggle { .. } | WidgetKind::TextInput { .. } | WidgetKind::Slider { .. }) || name.starts_with("Fold_Script_") || fields::panel_target(name))
                && (!crate::inspector_image_fill::gradient::tab_control(name) || !state.is_playing && !node.style.hit_test_transparent)
                && (!crate::inspector_graphic_effects::is_control(name) || crate::inspector_graphic_effects::tab_control(state, name))
                && (!name.starts_with("Prefab") && !name.starts_with("Revert") || fields::enabled(name, app, state, entity)) { order.push(name.into()); }
            nodes.extend(node.children.iter().rev());
        }
        crate::inspector_standard_control_actions::order_scrollbar_header(&mut order, String::as_str);
        use crate::inspector_image_fill_actions::{alpha, slicing};
        for (number_id, revert_id) in [(alpha::NUMBER, alpha::REVERT), (slicing::NUMBER, slicing::MULTIPLIER_REVERT)] {
            if let (Some(number), Some(revert)) = (order.iter().position(|id| id == number_id), order.iter().position(|id| id == revert_id))
                && revert < number {
                let revert = order.remove(revert);
                order.insert(number, revert);
            }
        }
        if let Some(index) = order.iter().position(|id| id == "PrefabRescanSourceBtn") {
            let id = order.remove(index);
            let after_unpack = order.iter().position(|id| id == "PrefabUnpackBtn").map_or(index, |unpack| unpack + 1);
            order.insert(after_unpack, id);
        }
    }
    let target = prefab_ops::focus_target(state, &order);
    let hit = target.and_then(|name| tree.find_by_name(name).and_then(|id| tree.get(id).map(|node| (id, node.computed_rect, node.style))));
    if let Some((id, rect, style)) = hit.filter(|_| state.focus_panel == FocusPanel::Inspector && state.open_menu == OpenMenu::None) {
        tree.set_style(id, UiStyle { border_width: 1.0, border_color: pk::PINK, ..style });
        // On narrow Inspectors the revert button lives in a heading above the input.
        // Reveal the whole property when it fits, keeping the focus ring on the button.
        let rect = tree.get(id).filter(|button| button.name.starts_with("RevertField_"))
            .and_then(|button| tree.get(button.parent?))
            .and_then(|title| {
                let name = title.name.strip_suffix("::title")?;
                let group = tree.get(title.parent?)?;
                (group.name == name && group.computed_rect.height <= body.height
                    && group.children.iter().any(|&child| tree.get(child).is_some_and(|node|
                        node.name.strip_suffix("::controls") == Some(name))))
                    .then_some(group.computed_rect)
            }).unwrap_or(rect);
        let current = (body.y - content_rect.y).max(0.0);
        if state.prefab_ui.reveal.replace(false) && (rect.y < body.y || rect.y + rect.height > body.y + body.height) {
            let scroll = (current + rect.y + rect.height * 0.5 - body.y - body.height * 0.5).clamp(0.0, (content_rect.height - body.height + 16.0).max(0.0));
            state.prefab_ui.reveal_scroll.set(Some(scroll));
            let style = tree.get(content).unwrap().style;
            tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -scroll]), ..style });
            return true;
        }
    }
    false
}

#[cfg(test)]
mod member_cache_tests {
    use super::*;

    fn sample_link(root: Entity, root_id: u64, src_id: u64) -> PrefabInstanceNode {
        PrefabInstanceNode {
            source: PrefabSourceRef { path: "assets/Test.prefab.ron".into(), guid: None },
            instance_root: root,
            instance_root_id: root_id,
            source_entity_id: src_id,
            overridden_fields: Default::default(),
            source_state: PrefabSourceState::MissingAsset,
            audio_tracked: false,
        }
    }

    #[test]
    fn count_caches_members_across_2000_non_prefab_entities_and_invalidates_on_override() {
        let mut app = App::new();
        for i in 0..2000u32 {
            app.world.spawn(SceneName(format!("Noise_{i}")));
        }
        let root = app.world.spawn_empty().id();
        app.world.entity_mut(root).insert(sample_link(root, 1, 1));
        let child = app.world.spawn((ParentEntity(root), sample_link(root, 1, 2))).id();

        MEMBER_CACHE.with(|c| c.borrow_mut().clear());
        MEMBER_SCAN_COUNT.with(|c| c.set(0));
        assert_eq!(count(&app, root), 0);
        assert_eq!(MEMBER_SCAN_COUNT.with(Cell::get), 1);

        // Steady-state calls hit the cache without rescanning archetypes.
        assert_eq!(count(&app, root), 0);
        assert_eq!(count(&app, root), 0);
        assert_eq!(MEMBER_SCAN_COUNT.with(Cell::get), 1);

        // Override changes are reflected immediately even without incrementing change_tick.
        app.world.get_mut::<PrefabInstanceNode>(child).unwrap().overridden_fields.insert("sprite.color".into());
        assert_eq!(count(&app, root), 1);
        assert_eq!(MEMBER_SCAN_COUNT.with(Cell::get), 1);

        app.world.get_mut::<PrefabInstanceNode>(child).unwrap().overridden_fields.remove("sprite.color");
        assert_eq!(count(&app, root), 0);

        // Spawning a new member invalidates the member cache.
        let child2 = app.world.spawn((ParentEntity(root), sample_link(root, 1, 3))).id();
        app.world.get_mut::<PrefabInstanceNode>(child2).unwrap().overridden_fields.insert("tag".into());
        assert_eq!(count(&app, root), 1);
        assert_eq!(MEMBER_SCAN_COUNT.with(Cell::get), 2);
    }
}
