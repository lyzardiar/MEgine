use crate::{CanvasFrame, CanvasRuntime};
use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;
use me_ecs::{ParentEntity, SiblingIndex, sibling_sort_key};
use me_scene::*;
use me_ui::virtual_list_identity::{ActiveVirtualRow, reconcile_virtual_rows};
use me_ui::virtual_list_math::{VirtualListMetrics, VirtualListPadding};
use std::{collections::{HashMap, HashSet}, ops::Range};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasVirtualRowIdentity {
    pub list_entity: Entity,
    pub row_entity: Entity,
    pub key: VirtualRowKey,
    pub index: usize,
    pub generation: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasVirtualListState {
    pub content_height: f32,
    pub scroll_offset_y: f32,
    pub normalized_y: f32,
    pub core_visible: Range<usize>,
    pub instantiated: Range<usize>,
    pub visible_keys: Vec<VirtualRowKey>,
    pub active_count: usize,
    pub pooled_inactive_count: usize,
    pub total_row_instances: usize,
    pub max_total_instances: usize,
    pub click_count: u64,
    pub cancel_count: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasVirtualListAlign { #[default] Nearest, Start, Center, End }

#[derive(Clone, Debug, PartialEq)]
pub enum CanvasVirtualListScroll {
    Offset(f32),
    Index(usize, CanvasVirtualListAlign),
    Key(VirtualRowKey, CanvasVirtualListAlign),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CanvasVirtualListEvent {
    Bind { row: CanvasVirtualRowIdentity, record: VirtualRowRecord },
    Recycle(CanvasVirtualRowIdentity),
    Click { row: CanvasVirtualRowIdentity, control_entity: Entity, control_name: String, click_count: u32 },
    ValueChanged { row: CanvasVirtualRowIdentity, control_entity: Entity, control_name: String, value: CanvasVirtualRowControlValue },
}

#[derive(Clone, Debug, PartialEq)]
pub enum CanvasVirtualRowControlValue {
    Toggle(bool),
    Slider(f32),
    Dropdown { index: i32, option_text: String },
    InputText(String),
}

#[derive(Clone)]
pub(crate) struct VirtualListBinding {
    owner: Entity,
    scroll: Entity,
    viewport: Entity,
    content: Entity,
    template: Entity,
    config: UiVirtualList,
    metrics: VirtualListMetrics,
}

#[derive(Default)]
struct ListPool {
    template: Option<Entity>,
    snapshot: Option<VirtualListTemplateSnapshot>,
    content: Option<Entity>,
    scroll: Option<Entity>,
    active: Vec<Entity>,
    free: Vec<Entity>,
    slots: HashMap<Entity, Vec<Entity>>,
    payloads: HashMap<Entity, u64>,
    next_serial: u32,
    committed: HashMap<(VirtualRowKey, usize), String>,
    state: CanvasVirtualListState,
}

#[derive(Default)]
pub(crate) struct VirtualLists {
    world: Option<WorldId>,
    pools: HashMap<Entity, ListPool>,
    requests: HashMap<Entity, Vec<CanvasVirtualListScroll>>,
    events: Vec<CanvasVirtualListEvent>,
    recycle_scripted: bool,
    causes: HashMap<Entity, me_script::virtual_list_api::VirtualListCallbackCause>,
    diagnostics: VirtualListDiagnostics,
    cancels: HashMap<Entity, u64>,
}

pub(crate) fn ancestors(world: &World, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
    let mut visited = HashSet::new();
    std::iter::successors(Some(entity), |&entity| world.get::<ParentEntity>(entity).map(|parent| parent.0))
        .take_while(move |&entity| visited.insert(entity))
}

fn count(world: &World, binding: &VirtualListBinding) -> usize {
    world.get::<VirtualListRuntimeData>(binding.owner).map_or(binding.config.item_count as usize, |data| data.items.len())
        .min(me_ui::virtual_list_math::MAX_VIRTUAL_LIST_ITEMS)
}

fn record(world: &World, owner: Entity, index: usize) -> VirtualRowRecord {
    world.get::<VirtualListRuntimeData>(owner).map_or_else(
        || VirtualRowRecord { key: VirtualRowKey::for_index(index), interactable: true, fields: Default::default() },
        |data| data.items[index].clone(),
    )
}

fn identity(world: &World, row_entity: Entity) -> Option<CanvasVirtualRowIdentity> {
    let row = world.get::<VirtualListRowInstance>(row_entity)?;
    Some(CanvasVirtualRowIdentity { list_entity: row.list_owner, row_entity, key: row.bound_key.clone()?, index: row.bound_index?, generation: row.generation })
}

impl CanvasFrame {
    pub fn virtual_row_identity(&self, world: &World, target: Entity) -> Option<CanvasVirtualRowIdentity> {
        identity(world, *self.row_owners.get(&target)?)
    }
}

impl CanvasRuntime {
    pub fn virtual_list_state(&self, owner: Entity) -> Option<&CanvasVirtualListState> {
        Some(&self.virtual_lists.pools.get(&owner)?.state)
    }

    pub fn request_virtual_list_scroll(&mut self, owner: Entity, request: CanvasVirtualListScroll) {
        self.virtual_lists.requests.entry(owner).or_default().push(request);
    }

    pub fn reset_virtual_lists(&mut self, world: &mut World) {
        let pools = std::mem::take(&mut self.virtual_lists.pools);
        for pool in pools.into_values() {
            if let Some(scroll) = pool.scroll { self.frame.fitted_scrolls.remove_fitted(scroll); }
            if self.virtual_lists.world == Some(world.id()) { self.destroy_virtual_pool(world, pool); }
        }
        self.virtual_lists = VirtualLists::default();
        self.virtual_focus_pending = None;
        self.virtual_submit = None;
        self.frame.virtual_contents.clear();
        self.frame.row_owners.clear();
        if let Some(mut queue) = world.get_resource_mut::<me_script::virtual_list_api::VirtualListScriptQueue>() {
            *queue = Default::default();
        }
    }

    pub(crate) fn prepare_virtual_lists(&mut self, world: &mut World) -> Vec<VirtualListBinding> {
        if self.virtual_lists.world.is_some_and(|id| id != world.id()) {
            for scroll in self.virtual_lists.pools.values().filter_map(|pool| pool.scroll) { self.frame.fitted_scrolls.remove_fitted(scroll); }
            self.virtual_lists = VirtualLists::default();
            self.virtual_focus_pending = None;
            self.virtual_submit = None;
        }
        self.virtual_lists.world = Some(world.id());
        self.collect_virtual_script_requests(world);
        if self.virtual_lists.pools.is_empty() && world.query::<&UiVirtualList>().iter(world).next().is_none() {
            self.frame.virtual_contents.clear();
            self.virtual_lists.requests.clear();
            self.virtual_lists.causes.clear();
            return Vec::new();
        }
        let hierarchy = crate::canvas::CanvasHierarchy::extract(world);
        let owners: Vec<_> = hierarchy.active_preorder.iter().copied().filter(|&owner| world.get::<UiVirtualList>(owner).is_some_and(|config| config.enabled)).collect();
        self.virtual_lists.diagnostics.refresh(world, owners.iter().copied());
        if let Some(mut queue) = world.get_resource_mut::<me_script::virtual_list_api::VirtualListScriptQueue>() {
            for &owner in &owners {
                if let Some(cause) = queue.take_data_cause(owner) { self.virtual_lists.causes.insert(owner, cause); }
            }
        }
        let mut bindings = Vec::new();
        let mut claimed = HashSet::new();
        for owner in owners {
            let Some(config) = world.get::<UiVirtualList>(owner).filter(|config| config.enabled).cloned() else { continue; };
            if let Some(binding) = validate(world, &hierarchy, owner, config)
                && claimed.insert(binding.content)
            {
                bindings.push(binding);
            }
        }
        let live: HashMap<_, _> = bindings.iter().map(|binding| (binding.owner, binding)).collect();
        self.virtual_lists.requests.retain(|owner, _| live.contains_key(owner));
        let stale: Vec<_> = self.virtual_lists.pools.iter().filter_map(|(&owner, pool)| {
            live.get(&owner).is_none_or(|binding| pool.template != Some(binding.template) || pool.content != Some(binding.content)
                || pool.slots.values().flatten().any(|&entity| world.get_entity(entity).is_err())).then_some(owner)
        }).collect();
        for owner in stale {
            let pool = self.virtual_lists.pools.remove(&owner).unwrap();
            self.destroy_virtual_pool(world, pool);
        }
        remove_foreign_rows(world, &self.virtual_lists.pools, &live);
        self.frame.virtual_contents = bindings.iter().map(|binding| (binding.content, (binding.scroll, binding.metrics.content_height()))).collect();
        bindings
    }

    pub(crate) fn update_virtual_lists(&mut self, world: &mut World, bindings: &[VirtualListBinding]) -> bool {
        let mut changed = false;
        for binding in bindings {
            let Some(viewport) = self.frame.node(binding.viewport) else { continue; };
            let Some(scroll) = self.frame.fitted_scrolls.get(binding.scroll, binding.viewport, binding.content) else { continue; };
            let height = viewport.local_rect.size().y;
            let mut offset = scroll.offset[1];
            let mut pool = self.virtual_lists.pools.remove(&binding.owner).unwrap_or_else(|| ListPool {
                template: Some(binding.template), content: Some(binding.content), scroll: Some(binding.scroll), ..Default::default()
            });
            let focus = self.virtual_focus_replacement(world, binding.owner, count(world, binding), &pool.slots);
            let requests = self.virtual_lists.requests.remove(&binding.owner).unwrap_or_else(|| {
                focus.map(|(index, _)| CanvasVirtualListScroll::Index(index, CanvasVirtualListAlign::Nearest)).into_iter().collect()
            });
            for request in requests {
                if let Some(target) = requested_offset(world, binding, request, height, offset)
                    && self.frame.fitted_scrolls.set_axis_offset(binding.scroll, 1, target)
                {
                    self.cancel_virtual_list_presses(binding.owner, crate::CanvasCancelReason::Wheel);
                    offset = target;
                    changed = true;
                }
            }
            changed |= self.reconcile_virtual_list(world, binding, &mut pool, height, offset);
            if let Some((index, slot)) = focus
                && let Some(entity) = pool.active.iter().find(|&&row| identity(world, row).is_some_and(|row| row.index == index))
                    .and_then(|row| pool.slots[row].get(slot)).copied()
            { self.virtual_focus_pending = Some(entity); }
            self.virtual_lists.pools.insert(binding.owner, pool);
        }
        changed
    }

    fn reconcile_virtual_list(&mut self, world: &mut World, binding: &VirtualListBinding, pool: &mut ListPool, height: f32, offset: f32) -> bool {
        let instantiated = binding.metrics.overscan_range(height, offset);
        let core_visible = binding.metrics.visible_range(height, offset);
        let targets: Vec<_> = instantiated.clone().map(|index| (index, record(world, binding.owner, index))).collect();
        let active: Vec<_> = pool.active.iter().filter_map(|&entity| {
            let row = world.get::<VirtualListRowInstance>(entity)?;
            Some(ActiveVirtualRow { index: row.bound_index?, key: row.bound_key.as_ref()?, slot: entity })
        }).collect();
        let plan = reconcile_virtual_rows(&active, &pool.free, targets.iter().map(|(index, data)| (*index, &data.key)), binding.config.max_pool_extra as usize);
        let mut changed = !(plan.released.is_empty() && plan.bindings.is_empty());
        for row in plan.released { self.recycle_virtual_row(world, pool, row); }
        pool.active.clear();
        for (index, slot, reused) in plan.retained.into_iter().map(|(index, row)| (index, Some(row), true))
            .chain(plan.bindings.into_iter().map(|(index, slot)| (index, slot, false)))
        {
            let row = if let Some(row) = slot { row } else {
                if pool.snapshot.is_none() { pool.snapshot = VirtualListTemplateSnapshot::capture(world, binding.template).ok(); }
                let instance = VirtualListRowInstance { list_owner: binding.owner, bound_key: None, bound_index: None, generation: 0, slot_serial: pool.next_serial };
                let Some(nodes) = pool.snapshot.as_ref().and_then(|snapshot| snapshot.spawn_row(world, binding.content, instance).ok()) else { continue; };
                let row = nodes[0];
                pool.next_serial = pool.next_serial.wrapping_add(1);
                pool.slots.insert(row, nodes);
                row
            };
            let data = &targets[index - instantiated.start].1;
            let payload = world.get::<VirtualListRuntimeData>(binding.owner).and_then(|data_source| data_source.payload_revisions.get(&data.key)).copied().unwrap_or_default();
            let mut instance = world.get_mut::<VirtualListRowInstance>(row).unwrap();
            let moved = instance.bound_index != Some(index);
            if !reused { instance.generation = instance.generation.wrapping_add(1); instance.bound_key = Some(data.key.clone()); }
            if moved { instance.bound_index = Some(index); }
            let rect = RectTransform { anchor_min: [0.0, 1.0], anchor_max: [1.0, 1.0], pivot: [0.0, 1.0],
                anchored_position: [binding.config.padding.left, -binding.metrics.row_top_offset(index).unwrap_or_default()],
                size_delta: [-binding.config.padding.left - binding.config.padding.right, binding.config.row_height], rotation_degrees: 0.0 };
            if moved || world.get::<RectTransform>(row) != Some(&rect) {
                world.entity_mut(row).insert((rect, SiblingIndex(index as u32), SceneActive(true)));
                changed = true;
            }
            if !reused { restore_text(world, pool, row, &data.key); }
            if world.get::<VirtualRowInteractable>(row).is_none_or(|value| value.0 != data.interactable) {
                world.entity_mut(row).insert(VirtualRowInteractable(data.interactable));
                changed = true;
            }
            let declaration = &binding.config.on_bind_row;
            let indexed = matches!(declaration, VirtualListRowBinding::FormatChildText { template, .. } if template.contains("{index}") || template.contains("{number}"));
            let bind = pool.payloads.insert(row, payload) != Some(payload);
            if bind || moved && indexed {
                if let VirtualListRowBinding::FormatChildText { child_name, template } = declaration
                    && let Some(target) = pool.slots[&row].iter().copied().find(|&entity| world.get::<UiText>(entity).is_some() && world.get::<SceneName>(entity).is_some_and(|name| name.0 == *child_name))
                {
                    let text = template.replace("{index}", &index.to_string()).replace("{number}", &(index + 1).to_string()).replace("{key}", &data.key.0);
                    changed |= me_scene::localization::set_literal_text(world, target, text);
                }
                self.virtual_lists.events.push(CanvasVirtualListEvent::Bind { row: identity(world, row).unwrap(), record: data.clone() });
            }
            pool.active.push(row);
        }
        for row in plan.trimmed {
            if let Some(nodes) = pool.slots.remove(&row) {
                for entity in nodes.into_iter().rev() { world.despawn(entity); }
            }
        }
        pool.free = plan.free_pool;
        let active_count = pool.active.len();
        let pooled_inactive_count = pool.free.len();
        let total_row_instances = active_count + pooled_inactive_count;
        pool.state = CanvasVirtualListState {
            content_height: binding.metrics.content_height(), scroll_offset_y: offset,
            normalized_y: binding.metrics.normalized_vertical(height, offset, movement(world, binding.scroll)),
            visible_keys: core_visible.clone().filter_map(|index| targets.get(index.checked_sub(instantiated.start)?).map(|(_, data)| data.key.clone())).collect(),
            core_visible, instantiated, active_count, pooled_inactive_count, total_row_instances,
            max_total_instances: pool.state.max_total_instances.max(total_row_instances),
            cancel_count: self.virtual_lists.cancels.get(&binding.owner).copied().unwrap_or_default(), ..pool.state.clone()
        };
        changed
    }

    fn recycle_virtual_row(&mut self, world: &mut World, pool: &mut ListPool, row: Entity) {
        if let Some(old) = identity(world, row) {
            save_text(world, pool, &old);
            self.virtual_lists.recycle_scripted |= self.dispatch_virtual_event(world, CanvasVirtualListEvent::Recycle(old));
        }
        self.release_virtual_row(world, row);
        if let Some(nodes) = pool.slots.get(&row) { for entity in nodes { self.forget_virtual_control(*entity); } }
        if let Some(mut instance) = world.get_mut::<VirtualListRowInstance>(row) {
            instance.bound_key = None;
            instance.bound_index = None;
            world.entity_mut(row).insert(SceneActive(false));
        }
        pool.payloads.remove(&row);
    }

    fn destroy_virtual_pool(&mut self, world: &mut World, mut pool: ListPool) {
        for row in std::mem::take(&mut pool.active) { self.recycle_virtual_row(world, &mut pool, row); }
        for nodes in pool.slots.into_values() { for entity in nodes.into_iter().rev() { world.despawn(entity); } }
    }
}

fn validate(world: &World, hierarchy: &crate::canvas::CanvasHierarchy, owner: Entity, mut config: UiVirtualList) -> Option<VirtualListBinding> {
    let VirtualListTopology { scroll_rect: scroll, viewport, content, row_template: template } = resolve_virtual_list(world, owner).ok()?;
    let scroll_config = world.get::<ScrollRect>(scroll)?;
    if !scroll_config.enabled || !scroll_config.vertical || [scroll, viewport, content].into_iter().any(|entity| !hierarchy.is_active(entity)) { return None; }
    config.normalize_values();
    let items = world.get::<VirtualListRuntimeData>(owner).map_or(config.item_count as usize, |data| data.items.len());
    let LayoutPadding { left, right, top, bottom } = config.padding;
    let metrics = VirtualListMetrics::new(items, config.row_height, config.row_spacing, VirtualListPadding { left, right, top, bottom }, config.overscan_rows, config.max_pool_extra);
    Some(VirtualListBinding { owner, scroll, viewport, content, template, config, metrics })
}

fn movement(world: &World, scroll: Entity) -> me_ui::scroll_math::ScrollMovement {
    if world.get::<ScrollRect>(scroll).is_some_and(|scroll| scroll.movement_type == ScrollMovementType::Unrestricted) {
        me_ui::scroll_math::ScrollMovement::Unrestricted
    } else { me_ui::scroll_math::ScrollMovement::Clamped }
}

fn requested_offset(world: &World, binding: &VirtualListBinding, request: CanvasVirtualListScroll, height: f32, offset: f32) -> Option<f32> {
    let (index, align) = match request {
        CanvasVirtualListScroll::Offset(offset) => return offset.is_finite().then(|| binding.metrics.clamp_scroll_offset(height, Some(offset), 1.0, movement(world, binding.scroll))),
        CanvasVirtualListScroll::Index(index, align) => (index.min(count(world, binding).saturating_sub(1)), align),
        CanvasVirtualListScroll::Key(key, align) => {
            let index = if let Some(data) = world.get::<VirtualListRuntimeData>(binding.owner) { *data.key_to_index.get(&key)? }
                else { key.0.strip_prefix("row_")?.parse::<usize>().ok().filter(|&index| VirtualRowKey::for_index(index) == key)? };
            (index, align)
        }
    };
    let start = binding.metrics.row_top_offset(index)?;
    let target = match align {
        CanvasVirtualListAlign::Nearest => binding.metrics.ensure_row_visible(height, offset, index),
        CanvasVirtualListAlign::Start => start,
        CanvasVirtualListAlign::Center => start - (height - binding.config.row_height) * 0.5,
        CanvasVirtualListAlign::End => start + binding.config.row_height - height,
    };
    Some(binding.metrics.clamp_scroll_offset(height, Some(target), 1.0, movement(world, binding.scroll)))
}

pub(crate) fn find_row_target<C: Component>(world: &World, control: Entity, name: &str) -> Option<Entity> {
    let root = ancestors(world, control).find(|&entity| world.get::<VirtualListRowInstance>(entity).is_some())?;
    let mut query = world.try_query_filtered::<(Entity, &ParentEntity), With<TransientSceneEntity>>()?;
    let mut children: HashMap<Entity, Vec<_>> = HashMap::new();
    for (entity, parent) in query.iter(world) { children.entry(parent.0).or_default().push(entity); }
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if entity != root && world.get::<C>(entity).is_some() && world.get::<SceneName>(entity).is_some_and(|candidate| candidate.0 == name) { return Some(entity); }
        if let Some(children) = children.get_mut(&entity) {
            children.sort_by_key(|&entity| sibling_sort_key(entity, world.get(entity), world.get(entity)));
            stack.extend(children.iter().rev().copied());
        }
    }
    None
}

pub(crate) fn find_external_row_target<C: Component>(world: &mut World, name: &str) -> Option<Entity> {
    let templates: HashSet<_> = world.query::<&UiVirtualList>().iter(world).filter_map(|list| list.row_template.resolve(world)).collect();
    world.query_filtered::<(Entity, &SceneName), (With<C>, Without<TransientSceneEntity>)>().iter(world)
        .filter(|&(entity, candidate)| candidate.0 == name && ancestors(world, entity).all(|ancestor| {
            !templates.contains(&ancestor) && world.get::<SceneActive>(ancestor).is_none_or(|active| active.0)
        }))
        .map(|(entity, _)| entity).min_by_key(|&entity| sibling_sort_key(entity, world.get(entity), world.get(entity)))
}

pub(crate) fn is_virtual_row_control(world: &World, entity: Entity) -> bool {
    world.get::<TransientSceneEntity>(entity).is_some()
        && ancestors(world, entity).any(|ancestor| world.get::<VirtualListRowInstance>(ancestor).is_some())
}

#[derive(Component)]
struct VirtualAuthoredText(String);

#[derive(Component)]
pub(crate) struct VirtualRowInteractable(pub bool);

fn save_text(world: &World, pool: &mut ListPool, row: &CanvasVirtualRowIdentity) {
    let Some(nodes) = pool.slots.get(&row.row_entity) else { return; };
    for (slot, &entity) in nodes.iter().enumerate() {
        let Some(field) = world.get::<UiInputField>(entity) else { continue; };
        let key = (row.key.clone(), slot);
        if world.get::<VirtualAuthoredText>(entity).is_some_and(|text| text.0 != field.text) {
            pool.committed.insert(key, field.text.clone());
        } else { pool.committed.remove(&key); }
    }
}

fn restore_text(world: &mut World, pool: &ListPool, row: Entity, key: &VirtualRowKey) {
    for (slot, &entity) in pool.slots[&row].iter().enumerate() {
        let Some(field) = world.get::<UiInputField>(entity) else { continue; };
        let authored = if let Some(text) = world.get::<VirtualAuthoredText>(entity) { text.0.clone() }
            else {
                let text = field.text.clone();
                world.entity_mut(entity).insert(VirtualAuthoredText(text.clone()));
                text
            };
        world.get_mut::<UiInputField>(entity).unwrap().text = pool.committed.get(&(key.clone(), slot)).cloned().unwrap_or(authored);
    }
}

pub(crate) fn hide_virtual_templates(world: &mut World) {
    let templates: Vec<_> = world.query::<&UiVirtualList>().iter(world).filter_map(|list| list.row_template.resolve(world)).collect();
    for template in templates { world.entity_mut(template).insert(SceneActive(false)); }
}

impl CanvasRuntime {
    pub(crate) fn virtual_slot(&self, row: &CanvasVirtualRowIdentity, control: Entity) -> Option<usize> {
        self.virtual_lists.pools.get(&row.list_entity)?.slots.get(&row.row_entity)?.iter().position(|&entity| entity == control)
    }

    pub(crate) fn virtual_control_at(&self, world: &World, owner: Entity, index: usize, slot: usize) -> Option<Entity> {
        let pool = self.virtual_lists.pools.get(&owner)?;
        let row = pool.active.iter().find(|&&row| world.get::<VirtualListRowInstance>(row).is_some_and(|row| row.bound_index == Some(index)))?;
        pool.slots.get(row)?.get(slot).copied()
    }

    pub(crate) fn virtual_list_owner_for_scroll(&self, scroll: Entity) -> Option<Entity> {
        self.virtual_lists.pools.iter().find_map(|(&owner, pool)| (pool.scroll == Some(scroll)).then_some(owner))
    }

    pub(crate) fn record_virtual_cancel(&mut self, owner: Entity) {
        let count = self.virtual_lists.cancels.entry(owner).or_default();
        *count = count.saturating_add(1);
        if let Some(pool) = self.virtual_lists.pools.get_mut(&owner) { pool.state.cancel_count = *count; }
    }

    pub(crate) fn record_virtual_click(&mut self, world: &mut World, control: Entity, click_count: u32) -> bool {
        let Some(row) = self.frame.virtual_row_identity(world, control) else { return false; };
        if let Some(pool) = self.virtual_lists.pools.get_mut(&row.list_entity) { pool.state.click_count = pool.state.click_count.saturating_add(1); }
        self.dispatch_virtual_event(world, CanvasVirtualListEvent::Click { row, control_entity: control, control_name: control_name(world, control), click_count })
    }

    pub(crate) fn record_virtual_value(&mut self, world: &mut World, control: Entity, value: CanvasVirtualRowControlValue) {
        let Some(row) = self.frame.virtual_row_identity(world, control) else { return; };
        self.dispatch_virtual_event(world, CanvasVirtualListEvent::ValueChanged { row, control_entity: control, control_name: control_name(world, control), value });
    }
}

fn control_name(world: &World, entity: Entity) -> String {
    world.get::<SceneName>(entity).map_or_else(String::new, |name| name.0.clone())
}
impl CanvasRuntime {
    pub(crate) fn record_virtual_script_request(&mut self, owner: Entity, target: CanvasVirtualListScroll, cause: me_script::virtual_list_api::VirtualListCallbackCause) {
        self.request_virtual_list_scroll(owner, target);
        self.virtual_lists.causes.insert(owner, cause);
    }

    pub(crate) fn virtual_script_cause(&self, owner: Entity) -> Option<&me_script::virtual_list_api::VirtualListCallbackCause> {
        self.virtual_lists.causes.get(&owner)
    }

    pub(crate) fn rebuild_virtual_frame(&mut self, world: &mut World, view: crate::CanvasView) {
        if !self.visual_subpass && (view.world_preview.is_some() || view.overlay_preview.is_some())
            && let Some(primary) = world.get_resource::<CanvasRuntime>()
            && !primary.frame.virtual_contents.is_empty()
        {
            self.frame.virtual_contents.clone_from(&primary.frame.virtual_contents);
            self.frame.fitted_scrolls.clone_from(&primary.frame.fitted_scrolls);
            self.frame.rebuild(world, view, Some(&self.inputs));
            return;
        }
        if self.visual_subpass {
            self.frame.rebuild(world, view, Some(&self.inputs));
            return;
        }
        for _ in 0..=me_script::MAX_UI_CALLBACK_DEPTH {
            let bindings = self.prepare_virtual_lists(world);
            self.frame.rebuild(world, view, Some(&self.inputs));
            let changed = self.update_virtual_lists(world, &bindings);
            let mut scripted = std::mem::take(&mut self.virtual_lists.recycle_scripted);
            for event in std::mem::take(&mut self.virtual_lists.events) {
                scripted |= self.dispatch_virtual_event(world, event);
            }
            self.virtual_lists.causes.clear();
            if changed { self.frame.rebuild(world, view, Some(&self.inputs)); }
            if !scripted {
                break;
            }
        }
    }
}
fn remove_foreign_rows(world: &mut World, pools: &HashMap<Entity, ListPool>, bindings: &HashMap<Entity, &VirtualListBinding>) {
    let rows: HashSet<_> = world.query::<(Entity, &VirtualListRowInstance)>().iter(world).filter_map(|(row, instance)| {
        (bindings.contains_key(&instance.list_owner) && pools.get(&instance.list_owner).is_none_or(|pool| !pool.slots.contains_key(&row))).then_some(row)
    }).collect();
    if rows.is_empty() { return; }
    let descendants: Vec<_> = world.query_filtered::<Entity, With<TransientSceneEntity>>().iter(world)
        .filter(|&entity| ancestors(world, entity).any(|ancestor| rows.contains(&ancestor))).collect();
    for entity in descendants.into_iter().rev() { world.despawn(entity); }
}
