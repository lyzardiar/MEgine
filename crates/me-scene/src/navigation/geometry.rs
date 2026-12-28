use crate::{SceneName, SceneStatic};
use bevy_ecs::system::SystemState;
use me_base::{Mat4, Vec3};
use me_ecs::{Entity, HierarchyOrder, Query, SceneHierarchy, SceneRecordId, SiblingIndex, SiblingOrdinal, World, WorldTransform};
use me_nav::{NavBakeSettings3D, NavGeometryContribution3D, NavGeometryTopology3D, NavTriangle3D, compute_source_geometry_blake3};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D, MIN_COLLIDER_SIZE_3D};
use me_render::{MeshRenderer, ShadowCastingMode, gizmo::PickMeshData, primitives::*};
use std::{collections::HashSet, sync::OnceLock};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum NavGeometryWarningKind {
    NonFiniteWorldTransform,
    MissingMeshData,
    InvalidStaticColliderShape,
    OutOfBoundsMeshIndex,
    NonFiniteWorldVertex,
}

#[derive(Debug, PartialEq, Eq)]
pub struct NavGeometryWarning {
    pub kind: NavGeometryWarningKind,
    pub entity_id: u64,
    pub name: String,
}

pub struct StaticNavGeometry3D {
    pub triangles: Vec<NavTriangle3D>,
    pub mesh_triangle_count: usize,
    pub collider_triangle_count: usize,
    pub source_geometry_blake3: [u8; 32],
    pub warnings: Vec<NavGeometryWarning>,
}

struct Source<'a> {
    mesh: &'a PickMeshData,
    matrix: Mat4,
    contribution: NavGeometryContribution3D,
}

type StaticSources = Query<'static, 'static, (
    Entity, &'static SceneStatic, &'static WorldTransform, Option<&'static RigidBody3D>, Option<&'static MeshRenderer>,
    Option<&'static Collider3D>, Option<&'static HierarchyOrder>, Option<&'static SiblingIndex>, Option<&'static SiblingOrdinal>,
    Option<&'static SceneRecordId>, Option<&'static SceneName>,
)>;

/// The caller synchronizes hierarchy order and propagates world transforms before collecting.
pub fn collect_static_nav_geometry_3d<'a>(world: &mut World, settings: NavBakeSettings3D,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>) -> StaticNavGeometry3D {
    collect(world, settings, cooked, true)
}

pub(super) fn collect<'a>(world: &mut World, settings: NavBakeSettings3D,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>, build_triangles: bool) -> StaticNavGeometry3D {
    collect_filtered(world, settings, cooked, build_triangles, |_| true)
}

pub fn collect_visible_nav_geometry_3d<'a>(world: &mut World, settings: NavBakeSettings3D,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>, visible: impl Fn(Entity) -> bool) -> StaticNavGeometry3D {
    collect_filtered(world, settings, cooked, true, visible)
}

fn collect_filtered<'a>(world: &mut World, settings: NavBakeSettings3D,
    cooked: impl Fn(u32) -> Option<&'a PickMeshData>, build_triangles: bool, visible: impl Fn(Entity) -> bool) -> StaticNavGeometry3D {
    use NavGeometryWarningKind::*;
    let mut state: SystemState<(StaticSources, SceneHierarchy)> = SystemState::new(world);
    let (query, hierarchy) = state.get(world).expect("navigation source queries");
    let mut rows: Vec<_> = query.iter().filter(|(entity, flag, _, body, ..)| {
        flag.0 && visible(*entity) && hierarchy.is_active(*entity) && !body.is_some_and(|body| body.enabled && matches!(body.kind, BodyKind::Dynamic | BodyKind::KinematicPosition))
    }).collect();
    me_base::sort::sort_by_key(&mut rows, |(_, _, _, _, _, _, order, sibling, ordinal, ..)| {
        (order.map_or(u32::MAX, |order| order.0), sibling.map_or(u32::MAX, |index| index.0), ordinal.map_or(usize::MAX, |ordinal| ordinal.0))
    });
    let mut triangles = Vec::new();
    let (mut mesh_triangle_count, mut collider_triangle_count) = (0, 0);
    let mut contributions = Vec::new();
    let mut warnings = Vec::new();
    for (entity, _, transform, _, render, collider, _, _, _, id, name) in rows {
        let mut seen = HashSet::new();
        let mut warn = |kind| {
            if seen.insert(kind) {
                warnings.push(NavGeometryWarning { kind, entity_id: id.map_or_else(|| entity.to_bits(), |id| id.0), name: name.map_or_else(String::new, |name| name.0.clone()) });
            }
        };
        let render = render.filter(|mesh| mesh.enabled && mesh.cast_shadows != ShadowCastingMode::ShadowsOnly);
        let collider = collider.filter(|collider| settings.include_static_colliders && collider.enabled && !collider.is_sensor);
        if render.is_none() && collider.is_none() { continue; }
        if !transform.matrix.iter().all(|value| value.is_finite()) {
            warn(NonFiniteWorldTransform);
            continue;
        }
        let matrix = transform.to_mat4();
        let mut emit = |source: Source<'_>, warn: &mut dyn FnMut(NavGeometryWarningKind)| {
            let before = triangles.len();
            let mirrored = source.matrix.determinant() < -1e-12;
            let mut admitted = false;
            for indices in source.mesh.indices.chunks_exact(3) {
                let [Some(a), Some(b), Some(c)] = [indices[0], indices[1], indices[2]].map(|i| source.mesh.positions.get(i as usize)) else {
                    warn(OutOfBoundsMeshIndex);
                    continue;
                };
                let mut points = [a, b, c].map(|point| source.matrix.transform_point3(Vec3::from_array(*point)));
                if !points.iter().all(|point| point.is_finite()) {
                    warn(NonFiniteWorldVertex);
                    continue;
                }
                let [a, b, c] = points.map(|point| point.as_dvec3());
                let cross = (b - a).cross(c - a);
                if cross.length_squared() <= 1e-24 { continue; }
                admitted = true;
                if !build_triangles { break; }
                if mirrored { points.swap(1, 2); }
                triangles.push(points.map(|point| point.to_array()));
            }
            if admitted { contributions.push(source.contribution); }
            triangles.len() - before
        };
        if let Some(render) = render {
            let mesh_id = render.mesh_id;
            if let Some(mesh) = builtin(mesh_id).or_else(|| cooked(mesh_id)) {
                let topology = if mesh_id < 6 { NavGeometryTopology3D::BuiltinMesh { mesh_id } }
                    else { NavGeometryTopology3D::CookedMesh { geometry_blake3: mesh.geometry_blake3 } };
                mesh_triangle_count += emit(Source { mesh, matrix, contribution: NavGeometryContribution3D { world_transform: transform.matrix, topology } }, &mut warn);
            } else { warn(MissingMeshData); }
        }
        if let Some(collider) = collider {
            match collider_mesh(collider, matrix) {
                Some((mesh, proxy, topology)) => collider_triangle_count += emit(Source { mesh: &mesh, matrix: proxy,
                    contribution: NavGeometryContribution3D { world_transform: transform.matrix, topology } }, &mut warn),
                None => warn(InvalidStaticColliderShape),
            }
        }
    }
    StaticNavGeometry3D { triangles, mesh_triangle_count, collider_triangle_count, source_geometry_blake3: compute_source_geometry_blake3(settings, &contributions), warnings }
}

fn builtin(mesh_id: u32) -> Option<&'static PickMeshData> {
    static BUILTINS: OnceLock<[PickMeshData; 6]> = OnceLock::new();
    if mesh_id >= 6 { return None; }
    BUILTINS.get_or_init(|| [create_cube_mesh(0.5), create_sphere_mesh(0.5, 24, 32), create_plane_mesh(10.0),
        create_capsule_mesh(0.5, 1.0, 12, 24), create_cylinder_mesh(0.5, 2.0, 24), create_quad_mesh(0.5)]
        .map(|mesh| PickMeshData::from_cooked(&mesh))).get(mesh_id as usize)
}

fn collider_mesh(collider: &Collider3D, matrix: Mat4) -> Option<(PickMeshData, Mat4, NavGeometryTopology3D)> {
    let scale = Vec3::new(matrix.x_axis.truncate().length(), matrix.y_axis.truncate().length(), matrix.z_axis.truncate().length());
    let offset = Vec3::from_array(collider.offset);
    if !collider.shape.is_valid() || !scale.is_finite() || scale.min_element() < MIN_COLLIDER_SIZE_3D || !offset.is_finite() { return None; }
    let center = matrix.transform_point3(offset);
    let (mesh, proxy, topology) = match collider.shape {
        ColliderShape3D::Cuboid { half_extents } => (create_cube_mesh(0.5), matrix * Mat4::from_translation(offset) * Mat4::from_scale(2.0 * half_extents),
            NavGeometryTopology3D::Cuboid { half_extents: half_extents.to_array(), offset: collider.offset }),
        ColliderShape3D::Ball { radius } => (create_sphere_mesh(radius * scale.max_element(), 16, 24), Mat4::from_translation(center),
            NavGeometryTopology3D::Ball { radius, offset: collider.offset }),
        ColliderShape3D::CapsuleY { half_height, radius } => {
            let up = matrix.y_axis.truncate() / scale.y;
            let rotation = me_base::Quat::from_rotation_arc(Vec3::Y, up);
            (create_capsule_mesh(radius * scale.x.max(scale.z), 2.0 * half_height * scale.y, 8, 24), Mat4::from_rotation_translation(rotation, center),
                NavGeometryTopology3D::CapsuleY { half_height, radius, offset: collider.offset })
        }
        _ => return None,
    };
    Some((PickMeshData::from_cooked(&mesh), proxy, topology))
}
