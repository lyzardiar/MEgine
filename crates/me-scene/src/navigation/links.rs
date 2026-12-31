use std::{collections::HashMap, sync::Arc};

use bevy_ecs::prelude::Component;
use me_base::{Affine3A, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SceneRecordId, World, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

use super::{NavLinkDirection3D, NavLinkEdge3D, NavMesh3D, NavMeshRegistry3D, NavProjection3D};

pub const NAV_LINK_QUERY_EXTENTS_3D: [f32; 3] = [0.25, 0.50, 0.25];
pub(super) const LINK_POSITION_EPSILON: f32 = 1e-5;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NavMeshLink3D {
    pub enabled: bool,
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub bidirectional: bool,
    pub cost_multiplier: f32,
}

impl Default for NavMeshLink3D {
    fn default() -> Self { Self { enabled: true, start: [0.0; 3], end: [0.0, 0.0, -1.0], bidirectional: true, cost_multiplier: 1.0 } }
}

pub type SerializedNavMeshLink3D = NavMeshLink3D;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NavMeshLinkStatus3D { Inactive, MeshUnavailable, InvalidCost, InvalidStartEndpoint, InvalidEndEndpoint, SameIsland, DegenerateSpan, Ready }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavMeshLinkDiagnostic3D {
    pub link_id: Option<u64>,
    pub enabled: bool,
    pub hierarchy_active: bool,
    pub bidirectional: bool,
    pub start_world: Option<Vec3>,
    pub end_world: Option<Vec3>,
    pub start_projection: Option<NavProjection3D>,
    pub end_projection: Option<NavProjection3D>,
    pub status: NavMeshLinkStatus3D,
}

/// Resolves committed author values or a transient draft without modifying the published graph.
pub fn resolve_navmesh_link_3d(world: &World, entity: Entity, draft: Option<NavMeshLink3D>) -> Option<NavMeshLinkDiagnostic3D> {
    let link = draft.or_else(|| world.get::<NavMeshLink3D>(entity).copied())?;
    let input = LinkInput::read(world, entity, link)?;
    let registry = world.get_resource::<NavMeshRegistry3D>();
    let mesh = registry.and_then(|registry| registry.loaded_mesh.as_ref());
    if let Some(registry) = registry.filter(|registry| registry.links.uses_mesh(mesh)) {
        if let Some((_, diagnostic)) = registry.links.cache.get(&entity).filter(|(previous, _)| *previous == input) {
            return Some(*diagnostic);
        }
    }
    Some(input.resolve(mesh.map(Arc::as_ref)))
}

/// Reads the last published diagnostic, including the immutable snapshot used in Play.
pub fn published_navmesh_link_diagnostic_3d(world: &World, entity: Entity) -> Option<NavMeshLinkDiagnostic3D> {
    if let Some(published) = world.get_resource::<super::registry::PublishedNavigation3D>() {
        return published.diagnostics.get(&entity).copied();
    }
    world.get_resource::<NavMeshRegistry3D>()?.links.cache.get(&entity).map(|(_, diagnostic)| *diagnostic)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SurfaceIdentity { Record(u64), Entity(Entity) }

#[derive(Clone, Copy, PartialEq)]
struct LinkInput {
    id: Option<u64>,
    enabled: bool,
    hierarchy_active: bool,
    bidirectional: bool,
    start: Option<Vec3>,
    end: Option<Vec3>,
    cost_bits: u32,
    local_endpoints: [[u32; 3]; 2],
    world_transform: Option<[u32; 12]>,
}

pub(super) fn live_hierarchy_pose(world: &World, entity: Entity) -> (Option<Affine3A>, bool) {
    let mut affine = world.get::<LocalTransform>(entity).map_or(Affine3A::IDENTITY, LocalTransform::to_affine);
    let mut hierarchy_active = true;
    let mut cursor = Some(entity);
    let mut remaining = world.entities().len();
    let world_transform = loop {
        let Some(node) = cursor else { break Some(affine) };
        if world.get_entity(node).is_err() { break Some(affine); }
        let Some(left) = remaining.checked_sub(1) else { hierarchy_active = false; break None };
        remaining = left;
        hierarchy_active &= world.get::<SceneActive>(node).is_none_or(|active| active.0);
        if node != entity {
            if let Some(local) = world.get::<LocalTransform>(node) { affine = local.to_affine() * affine; }
        }
        cursor = world.get::<ParentEntity>(node).map(|parent| parent.0);
    };
    (world_transform, hierarchy_active)
}

impl LinkInput {
    fn read(world: &World, entity: Entity, link: NavMeshLink3D) -> Option<Self> {
        world.get_entity(entity).ok()?;
        let (world_transform, hierarchy_active) = live_hierarchy_pose(world, entity);
        let transform_point = |local| {
            let point = Vec3::from_array(local);
            if !point.is_finite() { return None; }
            let world = world_transform?.transform_point3(point);
            world.is_finite().then_some(world)
        };
        Some(Self { id: world.get::<SceneRecordId>(entity).map(|id| id.0), enabled: link.enabled, hierarchy_active,
            bidirectional: link.bidirectional, start: transform_point(link.start), end: transform_point(link.end),
            cost_bits: link.cost_multiplier.to_bits(), local_endpoints: [link.start, link.end].map(|point| point.map(f32::to_bits)),
            world_transform: world_transform.map(|affine| affine.to_cols_array().map(f32::to_bits)) })
    }

    fn resolve(self, mesh: Option<&NavMesh3D>) -> NavMeshLinkDiagnostic3D {
        use NavMeshLinkStatus3D::*;
        let mut diagnostic = NavMeshLinkDiagnostic3D { link_id: self.id, enabled: self.enabled, hierarchy_active: self.hierarchy_active,
            bidirectional: self.bidirectional, start_world: self.start, end_world: self.end, start_projection: None, end_projection: None, status: Inactive };
        let mut resolve = || {
            if !self.enabled || !self.hierarchy_active { return Inactive; }
            let Some(mesh) = mesh.filter(|mesh| !mesh.is_empty()) else { return MeshUnavailable; };
            if !(0.01..=100.0).contains(&f32::from_bits(self.cost_bits)) { return InvalidCost; }
            let project = |point: Option<Vec3>| mesh.project_point(point?, NAV_LINK_QUERY_EXTENTS_3D);
            diagnostic.start_projection = project(self.start);
            let Some(start) = diagnostic.start_projection else { return InvalidStartEndpoint; };
            diagnostic.end_projection = project(self.end);
            let Some(end) = diagnostic.end_projection else { return InvalidEndEndpoint; };
            if start.island_id == end.island_id { return SameIsland; }
            if start.position.as_dvec3().distance(end.position.as_dvec3()) <= f64::from(LINK_POSITION_EPSILON) { return DegenerateSpan; }
            Ready
        };
        diagnostic.status = resolve();
        diagnostic
    }
}

#[derive(Clone, Default)]
pub(super) struct LinkRegistry {
    cache: HashMap<Entity, (LinkInput, NavMeshLinkDiagnostic3D)>,
    pub diagnostics: Arc<HashMap<Entity, NavMeshLinkDiagnostic3D>>,
    pub edges: Arc<[NavLinkEdge3D]>,
    pub surface: Option<SurfaceIdentity>,
    geometry: Option<Arc<me_nav::BakedNavMesh3D>>,
}

impl LinkRegistry {
    // Links project onto all areas. Caching the mesh would force a copy on every area edit.
    fn uses_mesh(&self, mesh: Option<&Arc<NavMesh3D>>) -> bool {
        match (&self.geometry, mesh) { (Some(a), Some(b)) => Arc::ptr_eq(a, b.shared_baked()), (a, b) => a.is_none() && b.is_none() }
    }

    pub fn refresh(&mut self, world: &mut World, mesh: Option<&Arc<NavMesh3D>>, active_surface: Option<Entity>) -> bool {
        let surface = active_surface.map(|entity| world.get::<SceneRecordId>(entity).map_or(SurfaceIdentity::Entity(entity), |id| SurfaceIdentity::Record(id.0)));
        let mesh_changed = !self.uses_mesh(mesh);
        let surface_changed = self.surface != surface;
        let mut changed = mesh_changed || surface_changed;
        let mut query = world.query::<(Entity, &NavMeshLink3D)>();
        let previous_len = self.cache.len();
        self.cache.retain(|&entity, _| world.get::<NavMeshLink3D>(entity).is_some());
        changed |= previous_len != self.cache.len();
        for (entity, link) in query.iter(world) {
            let Some(input) = LinkInput::read(world, entity, *link) else { continue; };
            if !mesh_changed && !surface_changed && self.cache.get(&entity).is_some_and(|(previous, _)| *previous == input) { continue; }
            changed = true;
            self.cache.insert(entity, (input, input.resolve(mesh.map(Arc::as_ref))));
        }
        self.surface = surface;
        if mesh_changed { self.geometry = mesh.map(|mesh| mesh.shared_baked().clone()); }
        if !changed { return false; }
        self.diagnostics = Arc::new(self.cache.iter().map(|(&entity, &(_, diagnostic))| (entity, diagnostic)).collect());
        let mut edges = Vec::new();
        for (input, diagnostic) in self.cache.values() {
            let (Some(link_id), Some(entry), Some(exit), NavMeshLinkStatus3D::Ready) =
                (diagnostic.link_id, diagnostic.start_projection, diagnostic.end_projection, diagnostic.status) else { continue; };
            let cost_multiplier = f32::from_bits(input.cost_bits);
            edges.push(NavLinkEdge3D { link_id, direction: NavLinkDirection3D::StartToEnd, entry, exit, cost_multiplier });
            if diagnostic.bidirectional { edges.push(NavLinkEdge3D { link_id, direction: NavLinkDirection3D::EndToStart, entry: exit, exit: entry, cost_multiplier }); }
        }
        me_base::sort::sort_unstable_by_key(&mut edges, |edge| (edge.link_id, edge.direction));
        let edges_changed = self.edges.as_ref() != edges;
        if edges_changed { self.edges = edges.into(); }
        mesh_changed || surface_changed || edges_changed
    }
}
