use super::{NavLinkSpan3D, NavPathStatus3D, NavProjection3D, NavQueryOptions3D, agent_link::{LinkTraversal, step_link}, registry::{PublishedNavigation3D, published_navigation}};
use bevy_ecs::{prelude::{Component, Resource}, schedule::SystemSet, system::SystemState};
use me_app::Time;
use me_base::{Affine3A, FieldConstraints, FieldKind, FieldMeta, Quat, ReflectedType, SchemaVersion, TypeMeta, TypeUuid, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, Query, SceneHierarchy, With, World, WorldTransform};
use me_nav::{NavAgentMotionSettings3D, NavAgentStep3D, step_nav_ground_3d};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub use me_nav::AgentState;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NavAgent3D {
    pub enabled: bool,
    pub speed: f32,
    pub acceleration: f32,
    pub angular_speed_deg: f32,
    pub stopping_distance: f32,
    pub auto_braking: bool,
    pub base_offset: f32,
}

pub type SerializedNavAgent3D = NavAgent3D;

impl Default for NavAgent3D {
    fn default() -> Self {
        let settings = NavAgentMotionSettings3D::default();
        Self { enabled: true, speed: settings.speed, acceleration: settings.acceleration, angular_speed_deg: settings.angular_speed_deg,
            stopping_distance: settings.stopping_distance, auto_braking: settings.auto_braking, base_offset: settings.base_offset }
    }
}

impl NavAgent3D {
    pub fn motion_settings(self) -> NavAgentMotionSettings3D {
        NavAgentMotionSettings3D { speed: self.speed, acceleration: self.acceleration, angular_speed_deg: self.angular_speed_deg,
            stopping_distance: self.stopping_distance, auto_braking: self.auto_braking, base_offset: self.base_offset }.sanitize()
    }

    // A legacy value can be repaired independently of the other settings on the same agent.
    pub(crate) fn invalid_edit(self, previous: Option<Self>) -> Option<&'static str> {
        let valid = self.motion_settings();
        macro_rules! check {
            ($($field:ident),*) => { $(if self.$field != valid.$field && !previous.is_some_and(|old| old.$field.to_bits() == self.$field.to_bits()) {
                return Some(concat!("nav_agent_3d.", stringify!($field)));
            })* }
        }
        check!(speed, acceleration, angular_speed_deg, stopping_distance, base_offset);
        None
    }
}

impl ReflectedType for NavAgent3D {
    fn type_meta() -> TypeMeta {
        macro_rules! field {
            ($name:ident, $kind:ident, $ty:ty) => {
                FieldMeta { name: stringify!($name), kind: FieldKind::$kind, offset: std::mem::offset_of!(NavAgent3D, $name),
                    size: size_of::<$ty>(), constraints: FieldConstraints { range: None, step: None, read_only: false } }
            };
        }
        TypeMeta { uuid: TypeUuid::from_name("me.scene.NavAgent3D"), name: "NavAgent3D", version: SchemaVersion(1), size: size_of::<Self>(),
            align: align_of::<Self>(), is_pod: false, fields: &[field!(enabled, Bool, bool), field!(speed, F32, f32), field!(acceleration, F32, f32),
                field!(angular_speed_deg, F32, f32), field!(stopping_distance, F32, f32), field!(auto_braking, Bool, bool), field!(base_offset, F32, f32)] }
    }
}

#[derive(Component, Clone, Debug, Default)]
pub struct NavAgentRuntime3D {
    pub state: AgentState,
    pub last_path_status: Option<NavPathStatus3D>,
    pub last_path_polys: [Option<u32>; 2],
    pub last_query_options: NavQueryOptions3D,
    pub observed_revision: u64,
    pub destination: Option<Vec3>,
    pub waypoints: Vec<Vec3>,
    pub link_spans: Vec<NavLinkSpan3D>,
    pub current_segment: usize,
    pub current_poly: Option<u32>,
    pub current_speed: f32,
    pub velocity: Vec3,
    pub remaining_distance: f32,
    traversal: Option<LinkTraversal>,
}

impl NavAgentRuntime3D {
    pub(super) fn halt(&mut self, state: AgentState) {
        self.state = state;
        self.waypoints.clear();
        self.link_spans.clear();
        self.current_segment = 0;
        self.current_poly = None;
        self.current_speed = 0.0;
        self.velocity = Vec3::ZERO;
        self.remaining_distance = 0.0;
    }

    pub(super) fn query(&mut self, snapshot: &PublishedNavigation3D, foot: Vec3, projection: Option<NavProjection3D>) {
        let Some(goal) = self.destination else { return; };
        let result = snapshot.mesh.as_ref().map_or_else(super::unavailable_path, |mesh| match projection {
            Some(hit) => mesh.find_path_from_projection(hit, goal, self.last_query_options, &snapshot.edges),
            None => mesh.find_path_with_links(foot, goal, self.last_query_options, &snapshot.edges),
        });
        self.last_path_status = Some(result.status);
        self.last_path_polys = [result.start_poly, result.end_poly];
        if matches!(result.status, NavPathStatus3D::Complete | NavPathStatus3D::Partial) && !result.waypoints.is_empty() {
            self.state = AgentState::Moving;
            self.current_segment = 0;
            self.current_poly = result.start_poly;
            let first_target = usize::from(result.link_spans.first().is_none_or(|span| span.entry_index != 0));
            self.remaining_distance = path_distance(foot, result.waypoints.get(first_target..).unwrap_or_default());
            self.waypoints = result.waypoints;
            self.link_spans = result.link_spans;
        } else {
            self.halt(AgentState::Stopped);
        }
    }

    fn stop(&mut self) {
        self.halt(AgentState::Stopped);
        self.destination = None;
        self.traversal = self.traversal.take().filter(|link| link.distance > 0.0).map(LinkTraversal::stopped);
    }
}

pub(super) fn path_distance(foot: Vec3, targets: &[Vec3]) -> f32 {
    targets.first().map_or(0.0, |first| foot.distance(*first) + targets.windows(2).map(|pair| pair[0].distance(pair[1])).sum::<f32>())
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub struct NavAgentFixedUpdate;

#[derive(Resource)]
struct NavigationPlay;

pub(super) fn begin_nav_agents(world: &mut World) {
    world.insert_resource(NavigationPlay);
    let agents: Vec<_> = world.query_filtered::<Entity, With<NavAgent3D>>().iter(world).collect();
    for agent in agents { world.entity_mut(agent).insert(NavAgentRuntime3D::default()); }
}

pub(super) fn end_nav_agents(world: &mut World) {
    world.remove_resource::<NavigationPlay>();
    let agents: Vec<_> = world.query_filtered::<Entity, With<NavAgentRuntime3D>>().iter(world).collect();
    for agent in agents { world.entity_mut(agent).remove::<NavAgentRuntime3D>(); }
}

pub(crate) fn is_navigation_play(world: &World) -> bool { world.contains_resource::<NavigationPlay>() }

pub fn set_agent_destination_3d(world: &mut World, entity: Entity, goal: Vec3, options: NavQueryOptions3D) {
    if !is_navigation_play(world) || !goal.is_finite() || options.query_extents.iter().any(|value| !value.is_finite() || *value < 0.0) { return; }
    let Some(agent) = world.get::<NavAgent3D>(entity).copied() else { return; };
    let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
    let active = hierarchy.get(world).expect("navigation hierarchy").is_active(entity);
    if !agent.enabled || !active { return; }
    let position = world_pose(world, entity).map(|pose| pose.position);
    let snapshot = published_navigation(world);
    if world.get::<NavAgentRuntime3D>(entity).is_none() { world.entity_mut(entity).insert(NavAgentRuntime3D::default()); }
    let mut runtime = world.get_mut::<NavAgentRuntime3D>(entity).expect("initialized agent runtime");
    runtime.destination = Some(goal);
    runtime.last_query_options = options;
    if let Some(link) = runtime.traversal.as_mut() { link.request_replan(); return; }
    runtime.observed_revision = snapshot.revision;
    if let Some(position) = position {
        runtime.query(&snapshot, position - Vec3::Y * agent.motion_settings().base_offset, None);
    } else {
        runtime.halt(AgentState::Stopped);
        runtime.last_path_status = Some(NavPathStatus3D::InvalidStart);
        runtime.last_path_polys = [None; 2];
    }
}

pub fn stop_nav_agent_3d(world: &mut World, entity: Entity) {
    if let Some(mut runtime) = world.get_mut::<NavAgentRuntime3D>(entity) { runtime.stop(); }
}

pub(super) struct WorldPose {
    pub(super) position: Vec3,
    pub(super) rotation: Quat,
    parent_inverse: Affine3A,
    parent_rotation: Quat,
}

pub(super) fn world_pose(world: &World, entity: Entity) -> Option<WorldPose> {
    let local = world.get::<LocalTransform>(entity)?;
    let mut parent = world.get::<ParentEntity>(entity);
    let mut affine = Affine3A::IDENTITY;
    let mut rotation = Quat::IDENTITY;
    let mut remaining = world.entities().len();
    while let Some(parent_entity) = parent {
        remaining = remaining.checked_sub(1)?;
        if let Some(transform) = world.get::<LocalTransform>(parent_entity.0) {
            affine = transform.to_affine() * affine;
            rotation = Quat::from_array(transform.rotation) * rotation;
        }
        parent = world.get::<ParentEntity>(parent_entity.0);
    }
    let determinant = affine.matrix3.determinant();
    let position = affine.transform_point3(Vec3::from_array(local.translation));
    let world_rotation = rotation * Quat::from_array(local.rotation);
    if !determinant.is_finite() || determinant.abs() < 1e-8 || !position.is_finite() || !world_rotation.is_finite() { return None; }
    Some(WorldPose { position, rotation: world_rotation.normalize(), parent_inverse: affine.inverse(), parent_rotation: rotation.normalize() })
}

pub fn step_nav_agents_3d_system(world: &mut World) {
    if !is_navigation_play(world) { return; }
    let dt = world.get_resource::<Time>().map_or(1.0 / 60.0, |time| time.fixed_dt);
    let snapshot = published_navigation(world);
    let mesh = snapshot.mesh.as_deref().filter(|mesh| !mesh.is_empty());
    type Agents = Query<'static, 'static, (Entity, &'static NavAgent3D, Option<&'static HierarchyOrder>)>;
    let mut state: SystemState<(Agents, SceneHierarchy)> = SystemState::new(world);
    let (query, hierarchy) = state.get(world).expect("navigation agent queries");
    let mut agents: Vec<_> = query.iter().map(|(id, agent, order)| (id, *agent, order.copied(), hierarchy.is_active(id))).collect();
    me_base::sort::sort_by_key(&mut agents, |(id, _, order, _)| (order.map_or(u32::MAX, |order| order.0), id.to_bits()));
    for (entity, agent, _, active) in agents {
        let pose = world_pose(world, entity);
        if world.get::<NavAgentRuntime3D>(entity).is_none() { world.entity_mut(entity).insert(NavAgentRuntime3D::default()); }
        let mut runtime = world.get_mut::<NavAgentRuntime3D>(entity).expect("initialized agent runtime");
        if !agent.enabled || !active {
            runtime.stop();
            continue;
        }
        let Some(pose) = pose else {
            runtime.halt(AgentState::Stopped);
            runtime.traversal = runtime.traversal.take().map(LinkTraversal::stopped);
            runtime.last_path_status = Some(if mesh.is_some() { NavPathStatus3D::InvalidStart } else { NavPathStatus3D::NavMeshUnavailable });
            runtime.last_path_polys = [None; 2];
            continue;
        };
        let settings = agent.motion_settings();
        let revision_changed = runtime.observed_revision != snapshot.revision;
        runtime.observed_revision = snapshot.revision;
        if let Some(traversal) = runtime.traversal.take() {
            if runtime.destination.is_none() { runtime.traversal = Some(traversal); continue; }
            let (checkpoint, next_pose) = step_link(&mut runtime, traversal, &snapshot, &pose, settings, dt, revision_changed);
            runtime.traversal = checkpoint;
            if let Some((position, rotation)) = next_pose { write_pose(world, entity, &pose, position, rotation, true); }
            continue;
        }
        let Some(mesh) = mesh else {
            runtime.halt(AgentState::Stopped);
            runtime.last_path_status = Some(NavPathStatus3D::NavMeshUnavailable);
            runtime.last_path_polys = [None; 2];
            continue;
        };
        if revision_changed && runtime.destination.is_some() {
            runtime.halt(AgentState::Stopped);
            runtime.query(&snapshot, pose.position - Vec3::Y * settings.base_offset, None);
            continue;
        }
        if runtime.state != AgentState::Moving { continue; }
        let step = NavAgentStep3D { state: runtime.state, position: pose.position, rotation: pose.rotation, current_segment: runtime.current_segment,
            current_poly: runtime.current_poly, current_speed: runtime.current_speed, velocity: runtime.velocity,
            remaining_distance: runtime.remaining_distance, failure: None };
        let upcoming = runtime.link_spans.iter().find(|span| span.entry_index >= runtime.current_segment).copied();
        let boundary = upcoming.and_then(|span| {
            let key = (span.link_id, span.direction);
            let index = snapshot.edges.binary_search_by_key(&key, |edge| (edge.link_id, edge.direction)).ok()?;
            let edge = snapshot.edges[index];
            (runtime.waypoints.get(span.entry_index) == Some(&edge.entry.position) && runtime.waypoints.get(span.exit_index) == Some(&edge.exit.position))
                .then_some((span, edge))
        });
        if upcoming.is_some() && boundary.is_none() {
            runtime.halt(AgentState::Stopped);
            runtime.query(&snapshot, pose.position - Vec3::Y * settings.base_offset, None);
            continue;
        }
        let next = step_nav_ground_3d(settings, step, &runtime.waypoints, dt, boundary.map(|(span, _)| span.entry_index), |point, poly| {
            if let Some((_, edge)) = boundary.filter(|(_, edge)| point == edge.entry.position) { return Some((edge.entry.poly_id, edge.entry.position.y)); }
            mesh.sample_surface_height(point, poly)
        });
        if let Some(failure) = next.failure {
            runtime.last_path_status = Some(failure);
            runtime.last_path_polys = [None; 2];
        }
        if next.state == AgentState::Moving {
            runtime.current_segment = next.current_segment;
            runtime.current_poly = next.current_poly;
            runtime.current_speed = next.current_speed;
            runtime.velocity = next.velocity;
            runtime.remaining_distance = next.remaining_distance;
            if let Some((span, edge)) = boundary.filter(|(span, edge)| next.current_segment == span.entry_index && next.position == edge.entry.position + Vec3::Y * settings.base_offset) {
                runtime.traversal = Some(LinkTraversal::enter(edge, snapshot.surface, span.exit_index));
            }
        } else { runtime.halt(next.state); }
        let at_entry = runtime.traversal.is_some();
        write_pose(world, entity, &pose, next.position, next.rotation, at_entry);
    }
}

fn write_pose(world: &mut World, entity: Entity, pose: &WorldPose, position: Vec3, rotation: Quat, exact_position: bool) {
    let local = *world.get::<LocalTransform>(entity).expect("agent requires transform");
    let translation = if position != pose.position { pose.parent_inverse.transform_point3(position) } else { Vec3::from_array(local.translation) };
    let old_rotation = Quat::from_array(local.rotation);
    let rotation = if rotation != pose.rotation { (pose.parent_rotation.conjugate() * rotation).normalize() } else { old_rotation };
    let previous = Vec3::from_array(local.translation);
    let changed_position = if exact_position { translation != previous } else { translation.distance_squared(previous) > 1e-14 };
    let changed_rotation = (rotation - old_rotation).length_squared().min((rotation + old_rotation).length_squared()) > 2.5e-15;
    if translation.is_finite() && rotation.is_finite() && (changed_position || changed_rotation) {
        let mut local = world.get_mut::<LocalTransform>(entity).expect("agent requires transform");
        if changed_position { local.translation = translation.to_array(); }
        if changed_rotation { local.rotation = rotation.to_array(); }
    }
}
