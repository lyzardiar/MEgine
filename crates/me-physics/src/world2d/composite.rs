//! Publish static unions at the same synchronization boundary as ordinary colliders.

use super::{ColliderOwner, PhysicsWorld2D};
use crate::{
    BodyKind, Collider2D, ColliderShape2D, CompositeCollider2D, CompositeMember2D, CompositeRing2D, EffectiveCollider2D, PhysicsEvents2D,
    RigidBody2D, RuntimeBodyBinding, SceneLayer, TilemapCollider2D, colliders2d::{ColliderSlot, Surface},
    composite2d_geometry::CompositeGeometry2D,
    transforms2d::{HierarchyTransform, TransformFrame, hierarchy_transform},
};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, SceneRecordId, World};
use rapier2d::prelude::{ActiveHooks, ColliderHandle, Pose};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositeIssue2D {
    Unassigned,
    MissingGroup(u64),
    InactiveGroup,
    DisabledGroup,
    ConflictingGroupComponents,
    Empty,
    InactiveMember,
    MissingCollider,
    TilemapOnly,
    DisabledCollider,
    Sensor,
    MovingBody,
    InvalidCollider,
    OpenEdgeSource,
    BuildFailed(crate::CompositeBuildError2D),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositeMemberStatus2D {
    Consumed { group: Entity },
    Fallback { group: Option<Entity>, issue: CompositeIssue2D },
}

#[derive(Clone, Debug)]
pub struct CompositeSnapshot2D {
    pub generation: u64,
    pub rings: Vec<CompositeRing2D>,
    pub area: f64,
    pub handles: Vec<ColliderHandle>,
}

#[derive(Clone, Debug, PartialEq)]
struct Source {
    member: Entity,
    effective: EffectiveCollider2D,
}

#[derive(Default)]
struct GroupEntry {
    sources: Vec<Source>,
    snapshot: Option<CompositeSnapshot2D>,
    issue: Option<CompositeIssue2D>,
    surface: Option<Surface>,
}

#[derive(Default)]
pub(super) struct CompositeState {
    groups: HashMap<Entity, GroupEntry>,
    members: HashMap<Entity, CompositeMemberStatus2D>,
    next_generation: u64,
    publication: u64,
    // Their query ownership is already gone. Settle overlaps after narrow phase,
    // when a replacement in the same logical entity pair can also be observed.
    pub retired: HashSet<ColliderHandle>,
}

impl CompositeState {
    pub fn consumes(&self, entity: Entity) -> bool { matches!(self.members.get(&entity), Some(CompositeMemberStatus2D::Consumed { .. })) }
    pub fn contains_group(&self, entity: Entity) -> bool { self.groups.contains_key(&entity) }
    pub fn has_consumed_members(&self) -> bool { self.members.values().any(|status| matches!(status, CompositeMemberStatus2D::Consumed { .. })) }
    pub fn is_empty(&self) -> bool { self.groups.is_empty() && self.members.is_empty() }
}

impl PhysicsWorld2D {
    /// Sequence shared by the published rings, member states and group issues of this physics world.
    pub fn composite_publication(&self) -> u64 { self.composites.publication }

    pub fn composite_snapshot(&self, group: Entity) -> Option<&CompositeSnapshot2D> {
        self.composites.groups.get(&group)?.snapshot.as_ref()
    }

    pub fn composite_member_status(&self, member: Entity) -> Option<CompositeMemberStatus2D> {
        self.composites.members.get(&member).copied()
    }

    pub fn composite_members(&self) -> impl Iterator<Item = (Entity, CompositeMemberStatus2D)> + '_ {
        self.composites.members.iter().map(|(&entity, &status)| (entity, status))
    }

    pub fn composite_group_issue(&self, group: Entity) -> Option<CompositeIssue2D> {
        self.composites.groups.get(&group)?.issue
    }

    pub(super) fn composite_member_tilemap_handles(&self) -> HashSet<ColliderHandle> {
        if !self.composites.has_consumed_members() {
            return HashSet::new();
        }
        self.composites.members.iter().filter(|(_, status)| matches!(status, CompositeMemberStatus2D::Consumed { .. }))
            .filter_map(|(member, _)| self.entity_to_colliders.get(member))
            .flat_map(|bindings| bindings.iter().filter_map(|(slot, binding)| matches!(slot, ColliderSlot::Chunk(_)).then_some(binding.handle)))
            .collect()
    }

    /// Geometry and world pose of the actually registered standalone Collider2D slot.
    pub fn independent_collider_2d(&self, entity: Entity) -> Option<EffectiveCollider2D> {
        use crate::colliders2d::Geometry;
        let binding = self.entity_to_colliders.get(&entity)?.get(&ColliderSlot::Single)?;
        let pose = self.collider_set.get(binding.handle)?.position();
        let shape = match &binding.spec.geometry {
            Geometry::Single(shape) => shape.clone(),
            Geometry::Polygon(polygon) => ColliderShape2D::from_polygon_paths(polygon.outline_paths()),
            Geometry::Edge(edge) => ColliderShape2D::Edge { vertices: edge.outline_vertices().collect() },
            Geometry::Chunk { .. } => return None,
        };
        Some(EffectiveCollider2D { shape, center: pose.translation, angle: pose.rotation.angle() })
    }

    pub(super) fn sync_composites(&mut self, world: &mut World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, events: &mut PhysicsEvents2D, repair_bindings: bool) {
        if self.composites.is_empty()
            && !crate::has_live_component::<CompositeCollider2D>(world)
            && !crate::has_live_component::<CompositeMember2D>(world)
        {
            return;
        }
        let mut group_query = world.query::<(Entity, &CompositeCollider2D)>();
        let mut groups: Vec<_> = group_query.iter(world).map(|(entity, config)| (entity, *config, group_issue(world, hierarchy, entity, *config))).collect();
        me_base::sort::sort_by_key(&mut groups, |(entity, _, _)| record_order(world, *entity));
        let mut member_query = world.query::<(Entity, &CompositeMember2D)>();
        let mut members: Vec<_> = member_query.iter(world).map(|(entity, member)| (entity, member.group)).collect();
        me_base::sort::sort_by_key(&mut members, |(entity, _)| record_order(world, *entity));
        let mut group_sources: HashMap<Entity, Vec<Source>> = HashMap::new();
        let mut statuses = HashMap::with_capacity(members.len());
        for (member, binding) in members {
            let group = match binding {
                RuntimeBodyBinding::Unassigned => {
                    statuses.insert(member, fallback(None, CompositeIssue2D::Unassigned));
                    continue;
                }
                RuntimeBodyBinding::Missing(id) => {
                    statuses.insert(member, fallback(None, CompositeIssue2D::MissingGroup(id)));
                    continue;
                }
                RuntimeBodyBinding::Entity { entity, stable_id } => {
                    if world.get::<CompositeCollider2D>(entity).is_none() || world.get::<SceneRecordId>(entity).is_some_and(|id| id.0 != stable_id) {
                        if repair_bindings { world.get_mut::<CompositeMember2D>(member).unwrap().group = RuntimeBodyBinding::Missing(stable_id); }
                        statuses.insert(member, fallback(None, CompositeIssue2D::MissingGroup(stable_id)));
                        continue;
                    }
                    entity
                }
            };
            match self.composite_source(world, hierarchy, member) {
                Ok(effective) => group_sources.entry(group).or_default().push(Source { member, effective }),
                Err(issue) => { statuses.insert(member, fallback(Some(group), issue)); }
            }
        }

        let mut previous = std::mem::take(&mut self.composites.groups);
        for (group, config, issue) in groups {
            self.orders.insert(group, world.get::<HierarchyOrder>(group).map_or(u32::MAX, |order| order.0));
            let sources = group_sources.remove(&group).unwrap_or_default();
            let mut entry = previous.remove(&group).unwrap_or_default();
            let prior_issue = entry.issue;
            let layer = world.get::<SceneLayer>(group).map_or(0, |layer| layer.0.min(31));
            let membership = 1 << layer;
            let layer_mask = world.get_resource::<crate::PhysicsLayerMatrix>().map_or(u32::MAX, |matrix| matrix.layers_2d[usize::from(layer)]);
            let surface = Surface::composite(config, membership).with_layer_mask(layer_mask);
            self.sync_composite_group(world, events, group, &mut entry, &sources, issue, surface, membership);
            for source in sources {
                statuses.insert(source.member, match entry.issue {
                    Some(issue) => fallback(Some(group), issue),
                    None => CompositeMemberStatus2D::Consumed { group },
                });
            }
            if let Some(issue) = entry.issue.filter(|issue| Some(*issue) != prior_issue) {
                tracing::warn!(?group, ?issue, "CompositeCollider2D");
            }
            self.composites.groups.insert(group, entry);
        }
        let mut removed: Vec<_> = previous.into_iter().collect();
        me_base::sort::sort_by_key(&mut removed, |(group, _)| record_order(world, *group));
        for (_, entry) in removed {
            self.retire_composite(world, entry.snapshot, events);
        }
        for (&member, &status) in &statuses {
            if let CompositeMemberStatus2D::Fallback { issue, .. } = status
                && issue != CompositeIssue2D::Unassigned && self.composites.members.get(&member) != Some(&status)
            {
                tracing::warn!(?member, ?status, "CompositeMember2D");
            }
        }
        self.composites.members = statuses;
        self.composites.publication += 1;
    }

    fn composite_source(&mut self, world: &World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, member: Entity) -> Result<EffectiveCollider2D, CompositeIssue2D> {
        use CompositeIssue2D::*;
        let node = hierarchy_transform(world, member, hierarchy);
        if !node.active { return Err(InactiveMember); }
        let collider = world.get::<Collider2D>(member).ok_or(if world.get::<TilemapCollider2D>(member).is_some() { TilemapOnly } else { MissingCollider })?;
        if !collider.enabled { return Err(DisabledCollider); }
        if matches!(collider.shape, ColliderShape2D::Edge { .. }) { return Err(OpenEdgeSource); }
        if collider.is_sensor { return Err(Sensor); }
        if world.get::<RigidBody2D>(member).is_some_and(|body| body.enabled && body.kind != BodyKind::Fixed) { return Err(MovingBody); }
        let frame = TransformFrame::new(node.matrix, world.get::<LocalTransform>(member).ok_or(InvalidCollider)?);
        if !frame.valid_pose() || !frame.valid_scale() { return Err(InvalidCollider); }
        let (shape, offset) = match &collider.shape {
            ColliderShape2D::Polygon { .. } | ColliderShape2D::MultiPolygon { .. } => {
                let (polygon, offset) = self.sync_polygon(member, node.matrix, Some(collider), true).ok_or(InvalidCollider)?;
                (ColliderShape2D::from_polygon_paths(polygon.outline_paths()), offset)
            }
            _ => frame.geometry(collider, node.matrix).ok_or(InvalidCollider)?,
        };
        let pose = frame.with_offset(offset);
        if !pose.translation.is_finite() { return Err(InvalidCollider); }
        Ok(EffectiveCollider2D { shape, center: pose.translation, angle: pose.rotation.angle() })
    }

    fn sync_composite_group(&mut self, world: &World, events: &mut PhysicsEvents2D, group: Entity, entry: &mut GroupEntry,
        sources: &[Source], issue: Option<CompositeIssue2D>, surface: Surface, layer: u32,
    ) {
        if let Some(issue) = issue.or(sources.is_empty().then_some(CompositeIssue2D::Empty)) {
            self.retire_composite(world, entry.snapshot.take(), events);
            entry.sources.clear();
            entry.issue = Some(issue);
            return;
        }
        if sources != entry.sources {
            let effective: Vec<_> = sources.iter().map(|source| source.effective.clone()).collect();
            let result = CompositeGeometry2D::build(&effective);
            self.retire_composite(world, entry.snapshot.take(), events);
            entry.sources = sources.to_vec();
            entry.issue = None;
            match result {
                Ok(geometry) => {
                    let mut collider = surface.build(geometry.shape().clone(), Pose::IDENTITY);
                    if geometry.needs_contact_filter() { collider.set_active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS); }
                    let handle = self.collider_set.insert(collider);
                    self.collider_to_entity.insert(handle, ColliderOwner { entity: group, group: layer, is_sensor: false, slot: ColliderSlot::Single, body_enabled: true, sensor_generation: 0 });
                    self.composites.next_generation += 1;
                    entry.snapshot = Some(CompositeSnapshot2D { generation: self.composites.next_generation, rings: geometry.rings().to_vec(), area: geometry.area(), handles: vec![handle] });
                    self.composite_colliders.insert(handle, geometry);
                    entry.surface = Some(surface);
                }
                Err(issue) => { entry.issue = Some(CompositeIssue2D::BuildFailed(issue)); }
            }
        }
        if entry.surface != Some(surface) && let Some(snapshot) = &entry.snapshot {
            let mut wake = Vec::new();
            for &handle in &snapshot.handles {
                let collider = &mut self.collider_set[handle];
                let groups_dirty = surface.groups() != collider.collision_groups();
                if surface.apply(collider) || groups_dirty { self.collect_contact_wakeups(handle, &mut wake); }
                self.collider_to_entity.get_mut(&handle).unwrap().group = layer;
            }
            me_base::sort::sort_unstable_by_key(&mut wake, |handle| handle.into_raw_parts());
            wake.dedup();
            for body in wake { self.island_manager.wake_up(&mut self.rigid_body_set, body, true); }
            entry.surface = Some(surface);
        }
    }

    fn retire_composite(&mut self, world: &World, old: Option<CompositeSnapshot2D>, events: &mut PhysicsEvents2D) {
        for handle in old.into_iter().flat_map(|snapshot| snapshot.handles) {
            self.remove_collider(world, handle, None, events);
        }
    }
}

fn fallback(group: Option<Entity>, issue: CompositeIssue2D) -> CompositeMemberStatus2D {
    CompositeMemberStatus2D::Fallback { group, issue }
}

fn record_order(world: &World, entity: Entity) -> (u64, u64) {
    (world.get::<SceneRecordId>(entity).map_or(u64::MAX, |id| id.0), entity.to_bits())
}

fn group_issue(world: &World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, entity: Entity, config: CompositeCollider2D) -> Option<CompositeIssue2D> {
    use CompositeIssue2D::*;
    if !config.enabled { Some(DisabledGroup) }
    else if !hierarchy_transform(world, entity, hierarchy).active { Some(InactiveGroup) }
    else if world.get::<RigidBody2D>(entity).is_some() || world.get::<Collider2D>(entity).is_some() || world.get::<TilemapCollider2D>(entity).is_some() { Some(ConflictingGroupComponents) }
    else { None }
}
