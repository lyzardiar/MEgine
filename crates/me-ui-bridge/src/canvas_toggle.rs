//! Toggle group arbitration, input activation, and frame-only visual overrides.

use crate::CanvasFrame;
use bevy_ecs::{prelude::*, system::SystemState};
use me_ecs::{ParentEntity, SceneHierarchy, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_scene::{RuntimeCanvasEntityBinding, UiCanvas, UiImage, UiToggle, UiToggleGroup, normalize_state_color};
use me_ui::SelectableVisualState;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleGroupError {
    Missing,
    DifferentCanvas,
    MissingComponent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidToggleGroup {
    pub toggle: Entity,
    pub token: u64,
    pub reason: ToggleGroupError,
}

/// Check current topology for an Inspector pick, including targets awaiting a group component.
pub fn validate_toggle_group_target(world: &World, toggle: Entity, group: Entity) -> Result<(), ToggleGroupError> {
    if world.get_entity(group).is_err() { return Err(ToggleGroupError::Missing); }
    if !same_canvas(world, toggle, group) { return Err(ToggleGroupError::DifferentCanvas); }
    if world.get::<UiToggleGroup>(group).is_none() { return Err(ToggleGroupError::MissingComponent); }
    Ok(())
}

/// Resolve a structurally valid binding. Disabled and inactive groups still resolve.
pub fn resolve_toggle_group(world: &World, toggle: Entity) -> Result<Option<Entity>, InvalidToggleGroup> {
    match world.get::<UiToggle>(toggle).map(|toggle| toggle.group).unwrap_or_default() {
        RuntimeCanvasEntityBinding::Unassigned => Ok(None),
        RuntimeCanvasEntityBinding::Missing(token) => Err(InvalidToggleGroup { toggle, token, reason: ToggleGroupError::Missing }),
        RuntimeCanvasEntityBinding::Entity { entity, stable_id } => validate_toggle_group_target(world, toggle, entity)
            .map(|()| Some(entity)).map_err(|reason| InvalidToggleGroup { toggle, token: stable_id, reason }),
    }
}

#[derive(Default)]
pub struct ToggleGroupDiagnostics {
    reported: HashMap<Entity, HashSet<u64>>,
}

impl ToggleGroupDiagnostics {
    pub fn clear(&mut self) { self.reported.clear(); }

    /// Refresh once on load and after world edits. Keep authored bindings available for repair.
    pub fn refresh(&mut self, world: &mut World) -> Vec<InvalidToggleGroup> {
        let mut current = HashSet::new();
        let mut new = Vec::new();
        for toggle in world.query_filtered::<Entity, With<UiToggle>>().iter(world) {
            let Err(issue) = resolve_toggle_group(world, toggle) else { continue };
            current.insert(toggle);
            if self.reported.entry(toggle).or_default().insert(issue.token) { new.push(issue); }
        }
        self.reported.retain(|toggle, _| current.contains(toggle));
        new.sort_unstable_by_key(|issue| (issue.toggle.to_bits(), issue.token));
        for issue in &new {
            tracing::warn!(toggle = issue.toggle.to_bits(), token = issue.token, reason = ?issue.reason, "InvalidToggleGroup");
        }
        new
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleGroupMember {
    pub entity: Entity,
    pub is_on: bool,
    pub active: bool,
}

/// List all same-Canvas bindings in live hierarchy preorder, including inactive members for the Inspector.
pub fn toggle_group_members(world: &mut World, group: Entity) -> Vec<ToggleGroupMember> {
    if world.get::<UiToggleGroup>(group).is_none() { return Vec::new(); }
    let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
    let mut toggles = world.query::<(Entity, &UiToggle)>();
    let hierarchy = hierarchy.get(world).expect("SceneHierarchy only reads optional components");
    let mut members: Vec<_> = toggles.iter(world).filter_map(|(entity, toggle)| {
        (toggle.group.target() == Some(group) && same_canvas(world, entity, group))
            .then(|| ToggleGroupMember { entity, is_on: toggle.is_on, active: hierarchy.is_active(entity) })
    }).collect();
    sort_members(world, &mut members);
    members
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleChange {
    pub entity: Entity,
    pub is_on: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ToggleValuePlan {
    Unchanged,
    RequiresSelection,
    Changes(Vec<ToggleChange>),
}

/// Plan a script or Inspector write, with all changed old selections before a new selection.
pub fn plan_toggle_value(world: &mut World, entity: Entity, is_on: bool) -> ToggleValuePlan {
    let Some(toggle) = world.get::<UiToggle>(entity) else { return ToggleValuePlan::Unchanged };
    let old_on = toggle.is_on;
    if old_on == is_on { return ToggleValuePlan::Unchanged; }
    let change = ToggleChange { entity, is_on };
    let Some((group, settings)) = resolve_toggle_group(world, entity).ok().flatten().and_then(|group| effective_group(world, group)) else {
        return ToggleValuePlan::Changes(vec![change]);
    };
    if !is_active(world, entity) { return ToggleValuePlan::Changes(vec![change]); }
    let members = toggle_group_members(world, group);
    let selected = || members.iter().filter(|member| member.active && member.is_on);
    // On explicit deselection, keep the first other selection if a stale group already had multiple.
    let keep = if is_on { None } else { selected().find(|member| member.entity != entity) };
    if !is_on && !settings.allow_switch_off && keep.is_none() { return ToggleValuePlan::RequiresSelection; }
    let mut changes: Vec<_> = selected().filter(|member| Some(*member) != keep)
        .map(|member| ToggleChange { entity: member.entity, is_on: false }).collect();
    if is_on { changes.push(change); }
    ToggleValuePlan::Changes(changes)
}

/// Write the whole group under one World borrow before returning the notification batch.
pub fn set_toggle_on(world: &mut World, entity: Entity, is_on: bool, notify: bool) -> Vec<ToggleChange> {
    let ToggleValuePlan::Changes(changes) = plan_toggle_value(world, entity, is_on) else { return Vec::new() };
    apply_changes(world, &changes);
    if notify { changes } else { Vec::new() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleActivation {
    /// Shared pointer routing has validated capture, release hit, and drag threshold.
    PointerRelease,
    /// Shared keyboard/gamepad routing supplies a focused owner and the physical submit edge.
    Confirm { just_pressed: bool },
}

pub fn activate_toggle(world: &mut World, entity: Entity, activation: ToggleActivation) -> Vec<ToggleChange> {
    if activation == (ToggleActivation::Confirm { just_pressed: false }) { return Vec::new(); }
    let Some(toggle) = world.get::<UiToggle>(entity).filter(|toggle| toggle.interactable) else { return Vec::new() };
    let is_on = !toggle.is_on;
    if !is_active(world, entity) { return Vec::new(); }
    set_toggle_on(world, entity, is_on, true)
}

/// Plan silent normalization with proposed group settings for a single Inspector transaction.
pub fn plan_toggle_group_reconcile(world: &mut World, group: Entity, settings: UiToggleGroup) -> Vec<ToggleChange> {
    if !settings.enabled || !is_active(world, group) { return Vec::new(); }
    let members = toggle_group_members(world, group);
    normalization_changes(settings, members.into_iter().filter(|member| member.active))
}

/// Run at play start and after live activation, membership or group settings change. No callbacks.
pub fn reconcile_toggle_groups(world: &mut World) -> bool {
    let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
    let mut toggles = world.query::<(Entity, &UiToggle)>();
    let hierarchy = hierarchy.get(world).expect("SceneHierarchy only reads optional components");
    let mut groups: HashMap<Entity, (UiToggleGroup, Vec<ToggleGroupMember>)> = HashMap::new();
    for (entity, toggle) in toggles.iter(world) {
        if !hierarchy.is_active(entity) { continue; }
        let Ok(Some(group)) = resolve_toggle_group(world, entity) else { continue };
        let settings = *world.get::<UiToggleGroup>(group).expect("resolved group component");
        if !settings.enabled || !hierarchy.is_active(group) { continue; }
        groups.entry(group).or_insert_with(|| (settings, Vec::new())).1.push(ToggleGroupMember { entity, is_on: toggle.is_on, active: true });
    }
    let mut changes = Vec::new();
    for (settings, mut members) in groups.into_values() {
        sort_members(world, &mut members);
        changes.extend(normalization_changes(settings, members.into_iter()));
    }
    apply_changes(world, &changes);
    !changes.is_empty()
}

fn normalization_changes(settings: UiToggleGroup, members: impl Iterator<Item = ToggleGroupMember> + Clone) -> Vec<ToggleChange> {
    let selected = members.clone().find(|member| member.is_on).or_else(|| {
        if settings.allow_switch_off { None } else { members.clone().next() }
    });
    members.filter_map(|member| {
        let is_on = selected.is_some_and(|selected| selected.entity == member.entity);
        (is_on != member.is_on).then_some(ToggleChange { entity: member.entity, is_on })
    }).collect()
}

fn apply_changes(world: &mut World, changes: &[ToggleChange]) {
    for &ToggleChange { entity, is_on } in changes {
        world.get_mut::<UiToggle>(entity).expect("planned against the same World").is_on = is_on;
    }
}

fn effective_group(world: &mut World, group: Entity) -> Option<(Entity, UiToggleGroup)> {
    let settings = *world.get::<UiToggleGroup>(group)?;
    (settings.enabled && is_active(world, group)).then_some((group, settings))
}

fn is_active(world: &mut World, entity: Entity) -> bool {
    SystemState::<SceneHierarchy>::new(world).get(world).expect("SceneHierarchy only reads optional components").is_active(entity)
}

fn sort_members(world: &World, members: &mut [ToggleGroupMember]) {
    // A lexicographic path of sibling keys is the live DFS order, even before cached orders update.
    members.sort_by_cached_key(|member| {
        let mut path = Vec::new();
        find_ancestor(world, member.entity, |entity| {
            path.push(sibling_sort_key(entity, world.get::<SiblingIndex>(entity), world.get::<SiblingOrdinal>(entity)));
            false
        });
        path.reverse();
        (path, member.entity.to_bits())
    });
}

fn same_canvas(world: &World, a: Entity, b: Entity) -> bool {
    let canvas = |entity| find_ancestor(world, entity, |ancestor| world.get::<UiCanvas>(ancestor).is_some());
    canvas(a).is_some_and(|root| canvas(b) == Some(root))
}

fn find_ancestor(world: &World, mut entity: Entity, mut matches: impl FnMut(Entity) -> bool) -> Option<Entity> {
    for _ in 0..world.entities().len() {
        if matches(entity) { return Some(entity); }
        entity = world.get::<ParentEntity>(entity)?.0;
    }
    None
}

#[derive(Default)]
pub struct ToggleVisuals {
    suppressed: HashSet<Entity>,
    tints: HashMap<Entity, [f32; 4]>,
}

impl ToggleVisuals {
    /// Collect only frame-local suppression and tint. The router supplies shared hover/press/focus state.
    pub fn collect(world: &World, frame: &CanvasFrame, mut visual_state: impl FnMut(Entity) -> SelectableVisualState) -> Self {
        let mut overrides = Self::default();
        for node in &frame.nodes {
            let Some(toggle) = world.get::<UiToggle>(node.entity) else { continue };
            if !frame.active_in_world(world, node.entity, node.canvas) { continue; }
            let state = if toggle.interactable { visual_state(node.entity) } else { SelectableVisualState::Disabled };
            let tint = toggle_state_tint(toggle, state);
            let graphic = visual_target(world, frame, node.entity, node.canvas, toggle.graphic);
            if let Some(graphic) = graphic {
                if !toggle.is_on { overrides.suppressed.insert(graphic); }
                else if state == SelectableVisualState::Disabled { overrides.tints.insert(graphic, tint); }
            }
            if let Some(target) = visual_target(world, frame, node.entity, node.canvas, toggle.target_graphic)
                && world.get::<UiImage>(target).is_some() {
                overrides.tints.insert(target, tint);
            }
        }
        overrides
    }

    pub fn is_suppressed(&self, entity: Entity) -> bool { self.suppressed.contains(&entity) }

    pub fn color_multiplier(&self, entity: Entity) -> [f32; 4] { self.tints.get(&entity).copied().unwrap_or([1.0; 4]) }
}

fn visual_target(world: &World, frame: &CanvasFrame, owner: Entity, canvas: Entity, binding: RuntimeCanvasEntityBinding) -> Option<Entity> {
    let target = binding.resolve(world)?;
    (frame.active_in_world(world, target, canvas) && find_ancestor(world, owner, |ancestor| ancestor == target).is_none()).then_some(target)
}

pub fn toggle_state_tint(toggle: &UiToggle, state: SelectableVisualState) -> [f32; 4] {
    let defaults = UiToggle::default();
    let state = if toggle.interactable { state } else { SelectableVisualState::Disabled };
    let (color, fallback) = match state {
        SelectableVisualState::Disabled => (toggle.disabled_color, defaults.disabled_color),
        SelectableVisualState::Pressed => (toggle.pressed_color, defaults.pressed_color),
        SelectableVisualState::Focused => (toggle.focused_color, defaults.focused_color),
        SelectableVisualState::Hovered => (toggle.hovered_color, defaults.hovered_color),
        SelectableVisualState::Normal => (toggle.normal_color, defaults.normal_color),
    };
    normalize_state_color(color, fallback)
}

#[cfg(test)]
#[path = "canvas_toggle_tests.rs"]
mod tests;
