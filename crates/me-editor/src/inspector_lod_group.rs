//! LOD Group Inspector and author edits.

mod input;
mod context;
pub(crate) use context::{MENU, REMOVE, RESET, command, entries, target};
#[cfg(test)]
mod number_tests;
pub(crate) use input::{same_group, attach_component, before_press, blur_number, key, pointer, reveal, text};

use crate::{canvas_binding_ui::wrapped_label, insp_widgets, inspector_style, kit, state::{EditorState, FocusPanel}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, World};
use me_render::{LodFadeMode, LodGroup, LodMemberRef, MeshRenderer, builtin_mesh_aabb};
use me_scene::{SceneName, lod_member_binding, lod_member_issue, valid_lod_thresholds};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::cell::{RefCell, Cell};
use crate::lod_viewport::{LodScenePreviewMode, LOD_VIEW_IDS, status_lines};

pub(crate) const ADD_COMPONENT: &str = "AddComp_LodGroup";
pub(crate) const HEADER: &str = "LodGroup_Header";
const PREFIX: &str = "LodGroup_";
const ADD_LEVEL: &str = "LodGroup_AddLevel";
const RECALCULATE: &str = "LodGroup_RecalculateBounds";
pub(crate) const PREVIEW: &str = "LodGroup_ScenePreview";
pub(crate) const FADE_MODE: &str = "LodGroup_FadeModeBtn";
const ROW: f32 = 24.0;
const INLINE_WIDTH: f32 = 260.0;
const INLINE_GAP: f32 = 4.0;
const LEVEL_COLORS: [[f32; 4]; 4] = [[0.19, 0.39, 0.57, 1.0], [0.22, 0.42, 0.39, 1.0], [0.37, 0.33, 0.51, 1.0], [0.46, 0.36, 0.23, 1.0]];

#[derive(Default)]
pub(crate) struct State {
    owner: Option<Entity>,
    focus: Option<String>,
    layout_owner: Cell<Option<Entity>>,
    header_owner: Cell<Option<Entity>>,
    layout_groups: RefCell<Vec<(Entity, LodGroup)>>,
    layout_2d: Cell<bool>,
    chooser_before: Option<(LodGroup, bool)>,
    menu: Option<(Entity, LodGroup, bool)>,
    order: RefCell<Vec<String>>,
    reveal: Cell<bool>,
    draft: Option<input::Draft>,
    chooser: Option<Chooser>,
    error: Option<(String, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chooser { Member(usize), Preview }

impl State {
    pub(crate) fn clear_layout(&self) {
        self.layout_owner.set(None);
        self.header_owner.set(None);
        self.layout_groups.borrow_mut().clear();
        self.order.borrow_mut().clear();
    }
    pub(crate) fn menu_matches(&self, owner: Option<Entity>, in_2d: bool) -> bool {
        self.menu.as_ref().is_some_and(|(entity, _, mode)| Some(*entity) == owner && in_2d == *mode)
    }

    pub(crate) fn has_focus(&self) -> bool { self.focus.is_some() }
    pub(crate) fn is_active(&self) -> bool { self.draft.is_some() || self.error.is_some() || self.chooser.is_some() || self.focus.is_some() }
    pub(crate) fn cancel(&mut self) { *self = Self::default(); }
}

fn editable(state: &EditorState, owner: Entity) -> bool {
    state.inspected_entities().len() == 1 && state.inspected_entity() == Some(owner) && read_only(state, std::slice::from_ref(&owner)).is_none()
}

fn read_only(state: &EditorState, targets: &[Entity]) -> Option<&'static str> {
    if state.is_playing || state.is_paused { return Some("Read-only while playing"); }
    if state.code.debugger.paused.is_some() { return Some("Read-only while the debugger is paused"); }
    targets.iter().any(|owner| state.locked_entities.contains(&owner.to_bits())).then_some("A GameObject is locked")
}

fn mesh_bounds(state: &EditorState, mesh: u32) -> Option<([f32; 3], [f32; 3])> {
    state.mesh_registry_snapshot.iter().find(|meta| meta.mesh_id == mesh && meta.vertex_count > 0)
        .map(|meta| (meta.aabb_min, meta.aabb_max)).or_else(|| (mesh <= 5).then(|| builtin_mesh_aabb(mesh)))
}

fn next_threshold(group: &LodGroup) -> Result<f32, &'static str> {
    if group.levels.len() >= 8 { return Err("Maximum 8 levels"); }
    if !valid_lod_thresholds(group) { return Err("Fix the threshold order before adding a level"); }
    let previous = group.levels.last().unwrap().min_screen_height;
    let next = previous * 0.5;
    if !next.is_finite() || next <= 0.0 || next >= previous { return Err("No smaller positive threshold can be represented"); }
    Ok(next)
}

fn percent_text(ratio: f32) -> String {
    let percent = f64::from(ratio) * 100.0;
    if percent.is_finite() {
        for digits in 0..=7 {
            let formatted = format!("{percent:.digits$}");
            if formatted.parse::<f64>().is_ok_and(|value| (value / 100.0) as f32 == ratio) { return formatted; }
        }
    }
    format!("{percent:e}")
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    wrapped_label(tree, parent, &format!("{id}::label"), text, color, width);
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, arrow: bool, enabled: bool) -> UiNodeId {
    let focused = enabled && state.focus_panel == FocusPanel::Inspector && state.lod_inspector.focus.as_deref() == Some(id);
    let name = if enabled { id.to_owned() } else { format!("{id}::disabled") };
    let node = kit::text_btn(tree, state, &name, None, text, arrow, ROW, true, focused, if enabled { pk::TEXT } else { pk::MUTED });
    let style = tree.get(node).unwrap().style;
    let fill_color = if !enabled { pk::CLEAR } else if arrow && state.hovered != id { inspector_style::PICKER } else { style.fill_color };
    tree.set_style(node, UiStyle { width: None, corner_radius: 2.0, border_color: if focused { pk::PINK } else { inspector_style::OUTLINE },
        hit_test_transparent: !enabled, fill_color, ..style });
    if enabled { state.lod_inspector.order.borrow_mut().push(id.to_owned()); }
    else {
        let disabled = tree.get_mut(node).unwrap();
        disabled.kind = WidgetKind::Panel;
        for child in disabled.children.clone() {
            if let Some(child) = tree.get_mut(child) { child.style.hit_test_transparent = true; }
        }
    }
    tree.add_child(parent, node);
    node
}

fn numeric(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, caption: &str, value: String, enabled: bool, width: f32) {
    let caption_width = inspector_style::label_width(insp_widgets::inspector_available_width(tree, parent)).max(kit::measure(caption, 11.0, FontKind::Sans) + 2.0);
    let field_width = width - INLINE_GAP - caption_width;
    let controls = if width >= INLINE_WIDTH && field_width >= 120.0_f32.max(kit::measure(&value, 12.5, FontKind::Sans) + 18.0) {
        let row = kit::row(tree, format!("{id}::row"), ROW, INLINE_GAP, [0.0; 2]);
        let caption = kit::text(tree, format!("{id}::label"), caption, 11.0, pk::TEXT, FontKind::Sans, Some(caption_width));
        tree.add_child(parent, row);
        tree.add_child(row, caption);
        row
    } else {
        label(tree, parent, id, caption, pk::TEXT, width);
        parent
    };
    let draft = state.lod_inspector.draft.as_ref().filter(|draft| enabled && state.lod_inspector.owner == state.active_inspected_entity() && draft.id == id);
    let field = if let Some(draft) = draft {
        let node = kit::search_box(tree, id, &draft.text, "", true, "");
        let style = tree.get(node).unwrap().style;
        tree.set_style(node, UiStyle { width: None, height: Some(ROW), flex_grow: 0.0, flex_shrink: 0.0, ..style });
        state.lod_inspector.order.borrow_mut().push(id.to_owned());
        tree.add_child(controls, node);
        node
    } else {
        button(tree, state, controls, id, &value, false, enabled)
    };
    let style = &mut tree.get_mut(field).unwrap().style;
    if controls != parent { style.width = Some(field_width); }
    if enabled {
        style.fill_color = inspector_style::INPUT;
        if state.hovered == id && style.border_color != pk::PINK { style.border_color = pk::MUTED; }
    }
    feedback(tree, state, parent, id, width);
}

fn fade_mode_label(groups: &[(Entity, LodGroup)]) -> &'static str {
    let mut iter = groups.iter().map(|(_, group)| group.fade_mode);
    let Some(first) = iter.next() else { return "None"; };
    if iter.all(|mode| mode == first) {
        match first {
            LodFadeMode::None => "None",
            LodFadeMode::CrossFade => "CrossFade",
        }
    } else {
        "Mixed"
    }
}

fn next_fade_mode(groups: &[(Entity, LodGroup)]) -> LodFadeMode {
    let all_cross_fade = !groups.is_empty() && groups.iter().all(|(_, group)| group.fade_mode == LodFadeMode::CrossFade);
    if all_cross_fade { LodFadeMode::None } else { LodFadeMode::CrossFade }
}

fn fade_mode_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, groups: &[(Entity, LodGroup)], enabled: bool, width: f32) {
    let caption = "Fade Mode";
    let value = fade_mode_label(groups);
    let caption_width = inspector_style::label_width(insp_widgets::inspector_available_width(tree, parent)).max(kit::measure(caption, 11.0, FontKind::Sans) + 2.0);
    let field_width = width - INLINE_GAP - caption_width;
    let controls = if width >= INLINE_WIDTH && field_width >= 120.0_f32.max(kit::measure(value, 12.5, FontKind::Sans) + 18.0) {
        let row = kit::row(tree, format!("{FADE_MODE}::row"), ROW, INLINE_GAP, [0.0; 2]);
        let caption_node = kit::text(tree, format!("{FADE_MODE}::label"), caption, 11.0, pk::TEXT, FontKind::Sans, Some(caption_width));
        tree.add_child(parent, row);
        tree.add_child(row, caption_node);
        row
    } else {
        label(tree, parent, FADE_MODE, caption, pk::TEXT, width);
        parent
    };
    let field = button(tree, state, controls, FADE_MODE, value, false, enabled);
    if controls != parent { tree.get_mut(field).unwrap().style.width = Some(field_width); }
    feedback(tree, state, parent, FADE_MODE, width);
}

fn feedback(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, width: f32) {
    if state.lod_inspector.owner == state.active_inspected_entity()
        && let Some((_, error)) = state.lod_inspector.error.as_ref().filter(|(field, _)| field == id) {
        label(tree, parent, &format!("{id}::error"), error, pk::WARN, width);
    }
}

fn rect(tree: &mut UiTree, parent: UiNodeId, name: &str, position: [f32; 2], size: [f32; 2], color: [f32; 4]) {
    let node = tree.spawn(format!("LodGroup_Bar::{name}"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some(position), width: Some(size[0]), height: Some(size[1]), fill_color: color, corner_radius: 0.0,
        hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, node);
}

fn threshold_bar(tree: &mut UiTree, parent: UiNodeId, group: &LodGroup, coverage: Option<f64>, width: f32) {
    label(tree, parent, "LodGroup_BarTitle", "Screen Height   100% to 0%", pk::TEXT, width);
    let coverage_label = coverage.map_or_else(|| "Coverage —".into(), |height| format!("Coverage {:.4}%", height * 100.0));
    label(tree, parent, "LodGroup_Coverage", &coverage_label, pk::TEXT, width);
    let track = tree.spawn("LodGroup_Bar::track", WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(20.0), clip_children: true, flex_shrink: 0.0, hit_test_transparent: true,
        fill_color: pk::INPUT, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, track);
    if valid_lod_thresholds(group) {
        let mut left = 0.0;
        for (index, level) in group.levels.iter().enumerate() {
            let right = (1.0 - level.min_screen_height) * width;
            rect(tree, track, &format!("level{index}"), [left, 4.0], [(right - left).max(0.0), 16.0], LEVEL_COLORS[index % LEVEL_COLORS.len()]);
            rect(tree, track, &format!("edge{index}"), [right.min((width - 1.0).max(0.0)), 4.0], [1.0, 16.0], pk::TEXT);
            left = right;
        }
        for y in (4..20).step_by(2) {
            for x in ((y - 4)..(width - left) as usize).step_by(9) {
                rect(tree, track, &format!("hatch{x}_{y}"), [left + x as f32, y as f32], [2.0_f32.min(width - left - x as f32), 2.0], pk::MUTED);
            }
        }
        label(tree, parent, "LodGroup_CullLabel", "Culled below the last threshold", pk::MUTED, width);
    } else {
        label(tree, parent, "LodGroup_InvalidBar", "Invalid threshold order", pk::WARN, width);
    }
    if let Some(coverage) = coverage {
        let x = ((1.0 - coverage.clamp(0.0, 1.0)) as f32 * width).min((width - 1.0).max(0.0));
        rect(tree, track, "coverage", [x, 0.0], [1.0, 20.0], pk::PINK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appended_level_must_be_representable_and_below_the_previous_threshold() {
        let mut group = LodGroup::default();
        assert_eq!(next_threshold(&group), Ok(0.03125));
        group.levels[2].min_screen_height = f32::from_bits(1);
        assert!(next_threshold(&group).unwrap_err().contains("represented"));
        group.levels[2].min_screen_height = group.levels[1].min_screen_height;
        assert!(next_threshold(&group).unwrap_err().contains("order"));
        group.levels = (1..=8).rev().map(|value| me_render::LodLevel { min_screen_height: value as f32 / 8.0, fade_transition_width: 0.0, members: Vec::new() }).collect();
        assert_eq!(next_threshold(&group), Err("Maximum 8 levels"));
    }
}

fn member_label(world: &World, member: LodMemberRef, issue: Option<&str>) -> String {
    let stable = member.stable_id();
    if let LodMemberRef::Resolved { entity, .. } = member && issue != Some("Missing") {
        let name = world.get::<SceneName>(entity).map_or("GameObject", |name| &name.0);
        return format!("{name} · #{stable}");
    }
    format!("Missing · #{stable}")
}

fn member_options(app: &App, owner: Entity, group: &LodGroup) -> Vec<(Entity, String)> {
    let mut result: Vec<_> = app.world.iter_entities().filter(|entity| entity.contains::<MeshRenderer>()).filter_map(|candidate| {
        let entity = candidate.id();
        let member = lod_member_binding(&app.world, owner, entity).ok()?;
        (!group.levels.iter().flat_map(|level| &level.members).any(|bound| bound.stable_id() == member.stable_id()))
            .then(|| (entity, member_label(&app.world, member, None)))
    }).collect();
    result.sort_by(|(a, name_a), (b, name_b)| name_a.cmp(name_b).then_with(|| a.to_bits().cmp(&b.to_bits())));
    result
}

pub(crate) fn build_shared(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, outer: f32) {
    let targets = state.inspected_entities();
    let Some(owner) = state.active_inspected_entity().filter(|_| targets.len() > 1) else { return; };
    let Some(groups): Option<Vec<_>> = targets.iter().map(|&entity| Some((entity, app.world.get::<LodGroup>(entity)?.clone()))).collect() else { return; };
    let open = !state.canvas_fields_folded.contains(HEADER);
    insp_widgets::component_header(tree, state, parent, HEADER, Some((ic::LAYERS, pk::TEXT)), "LOD Group", open, None);
    if !open { return; }
    state.lod_inspector.layout_owner.set(Some(owner));
    state.lod_inspector.layout_2d.set(state.scene_is_2d);
    let section = insp_widgets::section_body(tree, "LodGroup_Fields");
    insp_widgets::compact_inspector_section(tree, section, outer);
    let [left, _, right, _] = tree.get(section).unwrap().style.padding_sides();
    let width = (outer - left - right).max(1.0);
    tree.add_child(parent, section);
    let reason = read_only(state, targets);
    if let Some(reason) = reason { label(tree, section, "LodGroup_ReadOnly", reason, pk::MUTED, width); }
    let enabled = reason.is_none();
    fade_mode_row(tree, state, section, &groups, enabled, width);
    let fade_enabled = enabled && groups.iter().any(|(_, group)| group.fade_mode == LodFadeMode::CrossFade);
    let count = groups.iter().map(|(_, group)| group.levels.len()).min().unwrap_or_default();
    for index in 0..count {
        let id = format!("LodGroup_Threshold_{index}");
        let value = input::common_number(&groups, &id).unwrap_or_default();
        numeric(tree, state, section, &id, &format!("LOD{index} Min Screen Height (%)"), value, enabled, width);
        let fade_id = format!("LodGroup_FadeWidth_{index}");
        let fade_value = input::common_number(&groups, &fade_id).unwrap_or_default();
        numeric(tree, state, section, &fade_id, &format!("LOD{index} Fade Width (%)"), fade_value, fade_enabled, width);
    }
    label(tree, section, "LodGroup_Sphere", "Reference Sphere", pk::HI, width);
    for (axis, caption) in ["Local Center X", "Local Center Y", "Local Center Z"].into_iter().enumerate() {
        let id = format!("LodGroup_Center_{axis}");
        let value = input::common_number(&groups, &id).unwrap_or_default();
        numeric(tree, state, section, &id, caption, value, enabled, width);
    }
    let id = "LodGroup_Diameter";
    numeric(tree, state, section, id, "Local Diameter", input::common_number(&groups, id).unwrap_or_default(), enabled, width);
    *state.lod_inspector.layout_groups.borrow_mut() = groups;
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity, outer: f32) {
    let Some(group) = app.world.get::<LodGroup>(owner) else { return; };
    let enabled = editable(state, owner);
    let selection = state.lod_view_selection(LOD_VIEW_IDS[0], owner);
    let open = !state.canvas_fields_folded.contains(HEADER);
    crate::insp_widgets::component_header(tree, state, parent, HEADER, Some((ic::LAYERS, pk::TEXT)), "LOD Group", open, Some((MENU, ic::MORE_VERTICAL)));
    state.lod_inspector.header_owner.set(Some(owner));
    state.lod_inspector.layout_2d.set(state.scene_is_2d);
    state.lod_inspector.layout_groups.borrow_mut().push((owner, group.clone()));
    if !open { return; }
    state.lod_inspector.layout_owner.set(Some(owner));
    let section = insp_widgets::section_body(tree, "LodGroup_Fields");
    insp_widgets::compact_inspector_section(tree, section, outer);
    let [left, _, right, _] = tree.get(section).unwrap().style.padding_sides();
    let width = (outer - left - right).max(1.0);
    tree.add_child(parent, section);
    if state.is_playing || state.is_paused { label(tree, section, "LodGroup_ReadOnly", "Read-only while playing", pk::MUTED, width); }
    threshold_bar(tree, section, group, selection.and_then(|selection| selection.coverage), width);
    fade_mode_row(tree, state, section, &[(owner, group.clone())], enabled, width);
    let fade_enabled = enabled && group.fade_mode == LodFadeMode::CrossFade;
    let mut seen = std::collections::HashSet::new();
    for (index, level) in group.levels.iter().enumerate() {
        let status = selection.and_then(|selection| selection.levels.get(index));
        let availability = if level.members.is_empty() { "Empty" } else if let Some(status) = status {
            if status.is_usable() { "Available" } else { "Unavailable" }
        } else { "Awaiting Scene result" };
        label(tree, section, &format!("LodGroup_Level_{index}"), &format!("LOD{index} · {availability}"), pk::HI, width);
        numeric(tree, state, section, &format!("LodGroup_Threshold_{index}"), "Min Screen Height (%)",
            percent_text(level.min_screen_height), enabled, width);
        numeric(tree, state, section, &format!("LodGroup_FadeWidth_{index}"), "Fade Width (%)",
            percent_text(level.fade_transition_width), fade_enabled, width);
        for (slot, &member) in level.members.iter().enumerate() {
            let issue = lod_member_issue(&app.world, owner, member);
            let duplicate = issue.is_none() && !seen.insert(member.stable_id());
            let runtime_issue = status.and_then(|status| status.member_issues.iter().find(|issue| issue.stable_id == member.stable_id()
                && (duplicate || issue.kind != me_render::LodMemberIssueKind::Duplicate)))
                .map(|issue| format!("{:?}", issue.kind));
            label(tree, section, &format!("LodGroup_Member_{index}_{slot}"), &member_label(&app.world, member, issue), pk::TEXT, width);
            if let Some(reason) = issue.or(duplicate.then_some("Duplicate member")).or(runtime_issue.as_deref()) {
                label(tree, section, &format!("LodGroup_MemberIssue_{index}_{slot}"), reason, pk::WARN, width);
            }
            button(tree, state, section, &format!("LodGroup_RemoveMember_{index}_{slot}"), "Remove Member", false, enabled);
        }
        let chooser_open = enabled && state.lod_inspector.owner == Some(owner) && state.lod_inspector.chooser == Some(Chooser::Member(index));
        let action_width = (width - INLINE_GAP) * 0.5;
        let actions = if !chooser_open && width >= INLINE_WIDTH && action_width >= kit::text_btn_width("Select Member", false, true).max(kit::text_btn_width("Remove LOD", false, false)) {
            let row = kit::row(tree, format!("LodGroup_Level_{index}::actions"), ROW, INLINE_GAP, [0.0; 2]);
            tree.add_child(section, row);
            row
        } else { section };
        let pick = button(tree, state, actions, &format!("LodGroup_PickMember_{index}"), "Select Member", true, enabled);
        if chooser_open {
            let options = member_options(app, owner, group);
            if options.is_empty() { label(tree, section, "LodGroup_NoMembers", "No eligible unassigned descendants", pk::MUTED, width); }
            for (entity, name) in options {
                button(tree, state, section, &format!("LodGroup_ChooseMember_{index}_{}", entity.to_bits()), &name, false, true);
            }
            button(tree, state, section, "LodGroup_CancelChoice", "Cancel", false, true);
        }
        let remove = format!("LodGroup_RemoveLevel_{index}");
        let remove_button = button(tree, state, actions, &remove, "Remove LOD", false, enabled && group.levels.len() > 1);
        if actions != section {
            tree.get_mut(pick).unwrap().style.width = Some(action_width);
            tree.get_mut(remove_button).unwrap().style.width = Some(action_width);
        }
        if group.levels.len() == 1 { label(tree, section, &remove, "At least one level is required", pk::MUTED, width); }
    }
    let next = next_threshold(group);
    button(tree, state, section, ADD_LEVEL, "Add LOD", false, enabled && next.is_ok());
    if let Err(reason) = next { label(tree, section, ADD_LEVEL, reason, pk::MUTED, width); }
    label(tree, section, "LodGroup_Sphere", "Reference Sphere", pk::HI, width);
    for (axis, label_text) in ["Local Center X", "Local Center Y", "Local Center Z"].into_iter().enumerate() {
        numeric(tree, state, section, &format!("LodGroup_Center_{axis}"), label_text, group.local_center[axis].to_string(), enabled, width);
    }
    numeric(tree, state, section, "LodGroup_Diameter", "Local Diameter", group.local_diameter.to_string(), enabled, width);
    button(tree, state, section, RECALCULATE, "Recalculate Bounds", false, enabled);
    feedback(tree, state, section, RECALCULATE, width);

    label(tree, section, "LodGroup_PreviewTitle", "Scene Preview", pk::HI, width);
    let preview = state.lod_scene_preview(owner);
    let mode = match preview {
        LodScenePreviewMode::Level(level) => format!("LOD{level}"),
        LodScenePreviewMode::Cull => "Cull".into(),
        LodScenePreviewMode::Auto => "Auto".into(),
    };
    if state.scene_is_2d {
        label(tree, section, "LodGroup_3DOnly", "Switch Scene to 3D for manual LOD preview", pk::MUTED, width);
    }
    let preview_enabled = enabled && !state.scene_is_2d && state.selected == Some(owner);
    button(tree, state, section, PREVIEW, &mode, true, preview_enabled);
    if preview_enabled && state.lod_inspector.owner == Some(owner) && state.lod_inspector.chooser == Some(Chooser::Preview) {
        button(tree, state, section, "LodGroup_PreviewAuto", "Auto", false, true);
        for index in 0..group.levels.len() {
            button(tree, state, section, &format!("LodGroup_PreviewLevel_{index}"), &format!("LOD{index}"), false, true);
        }
        button(tree, state, section, "LodGroup_PreviewCull", "Cull", false, true);
    }
    if preview != LodScenePreviewMode::Auto { label(tree, section, "LodGroup_PreviewOnly", "Scene preview only", pk::WARN, width); }
    if let Some(selection) = selection {
        for (index, line) in status_lines(selection, false).iter().enumerate() {
            if line == "Scene preview only" { continue; }
            label(tree, section, &format!("LodGroup_SceneStatus_{index}"), line, pk::TEXT, width);
        }
    }
    feedback(tree, state, section, "LodGroup_Edit", width);
}
