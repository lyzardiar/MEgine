use super::{NavAreaFilter3D, NavLinkSpan3D, NavPathStatus3D, NavProjection3D, NavQueryOptions3D, agent_link::LinkTraversal, registry::{PublishedNavSlot3D, published_navigation}};
use bevy_ecs::{prelude::{Component, Resource}, schedule::SystemSet, system::SystemState};
use me_base::{Affine3A, FieldConstraints, FieldKind, FieldMeta, Quat, ReflectedType, SchemaVersion, TypeMeta, TypeUuid, Vec3};
use me_ecs::{Entity, LocalTransform, Or, ParentEntity, SceneHierarchy, With, World, WorldTransform};
use me_nav::{NavAgentMotionSettings3D, NavAvoidanceSettings3D};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub use me_nav::AgentState;
#[path = "agent_system.rs"]
mod agent_system;
pub use agent_system::step_nav_agents_3d_system;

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
    #[serde(default)]
    pub agent_type_id: u32,
}

pub type SerializedNavAgent3D = NavAgent3D;

/// Per-agent crowd settings scoped to the current navigation Play session.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct NavAgentAvoidance3D(pub NavAvoidanceSettings3D);

pub fn nav_agent_avoidance_3d(world: &World, entity: Entity) -> Option<NavAvoidanceSettings3D> {
    world.get::<NavAgent3D>(entity)?;
    Some(world.get::<NavAgentAvoidance3D>(entity).map(|settings| settings.0).filter(|settings| settings.is_valid()).unwrap_or_default())
}

pub fn set_nav_agent_avoidance_3d(world: &mut World, entity: Entity, settings: NavAvoidanceSettings3D) -> bool {
    if !is_navigation_play(world) || !settings.is_valid() || world.get::<NavAgent3D>(entity).is_none() { return false; }
    if settings == NavAvoidanceSettings3D::default() { world.entity_mut(entity).remove::<NavAgentAvoidance3D>(); }
    else if world.get::<NavAgentAvoidance3D>(entity) != Some(&NavAgentAvoidance3D(settings)) { world.entity_mut(entity).insert(NavAgentAvoidance3D(settings)); }
    true
}

/// Returns the current Play filter, or the default filter for an agent without runtime state.
pub fn nav_agent_area_filter_3d(world: &World, entity: Entity) -> Option<NavAreaFilter3D> {
    world.get::<NavAgent3D>(entity)?;
    Some(world.get::<NavAgentRuntime3D>(entity).map_or(NavAreaFilter3D::DEFAULT, |runtime| runtime.area_filter))
}

/// Sets the agent's Play filter. An active destination is replanned at the next fixed step.
pub fn set_nav_agent_area_filter_3d(world: &mut World, entity: Entity, filter: NavAreaFilter3D) -> bool {
    if !is_navigation_play(world) || world.get::<NavAgent3D>(entity).is_none() { return false; }
    if world.get::<NavAgentRuntime3D>(entity).is_none() { world.entity_mut(entity).insert(NavAgentRuntime3D::default()); }
    let mut runtime = world.get_mut::<NavAgentRuntime3D>(entity).expect("initialized agent runtime");
    if runtime.area_filter != filter {
        runtime.area_filter = filter;
        runtime.area_filter_changed = true;
    }
    true
}

impl Default for NavAgent3D {
    fn default() -> Self {
        let settings = NavAgentMotionSettings3D::default();
        Self { enabled: true, speed: settings.speed, acceleration: settings.acceleration, angular_speed_deg: settings.angular_speed_deg,
            stopping_distance: settings.stopping_distance, auto_braking: settings.auto_braking, base_offset: settings.base_offset,
            agent_type_id: me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID }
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
                field!(angular_speed_deg, F32, f32), field!(stopping_distance, F32, f32), field!(auto_braking, Bool, bool), field!(base_offset, F32, f32),
                field!(agent_type_id, U32, u32)] }
    }
}

#[derive(Component, Clone, Debug, Default)]
pub struct NavAgentRuntime3D {
    pub state: AgentState,
    pub last_path_status: Option<NavPathStatus3D>,
    pub last_path_polys: [Option<u32>; 2],
    pub last_query_options: NavQueryOptions3D,
    pub observed_revision: u64,
    observed_obstacle_revision: u64,
    pub(super) area_filter: NavAreaFilter3D,
    area_filter_changed: bool,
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

    pub(super) fn query(&mut self, slot: Option<&PublishedNavSlot3D>, foot: Vec3, projection: Option<NavProjection3D>) {
        let Some(goal) = self.destination else { return; };
        self.area_filter_changed = false;
        let Some(slot) = slot else {
            self.observed_obstacle_revision = 0;
            self.last_path_status = Some(NavPathStatus3D::NavMeshUnavailable);
            self.last_path_polys = [None; 2];
            self.halt(AgentState::Stopped);
            return;
        };
        self.observed_obstacle_revision = slot.obstacles.revision;
        let result = slot.mesh.as_ref().map_or_else(super::unavailable_path, |mesh| match projection {
            Some(hit) => mesh.find_path_from_projection_with_obstacles_filtered(hit, goal, self.last_query_options, &slot.edges, &slot.obstacles.bounds, &self.area_filter),
            None => mesh.find_path_with_obstacles_filtered(foot, goal, self.last_query_options, &slot.edges, &slot.obstacles.bounds, &self.area_filter),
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
    let agents: Vec<_> = world.query_filtered::<Entity, Or<(With<NavAgentRuntime3D>, With<NavAgentAvoidance3D>)>>().iter(world).collect();
    for agent in agents { world.entity_mut(agent).remove::<(NavAgentRuntime3D, NavAgentAvoidance3D)>(); }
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
    let slot = snapshot.for_agent_type(agent.agent_type_id);
    if world.get::<NavAgentRuntime3D>(entity).is_none() { world.entity_mut(entity).insert(NavAgentRuntime3D::default()); }
    let mut runtime = world.get_mut::<NavAgentRuntime3D>(entity).expect("initialized agent runtime");
    runtime.destination = Some(goal);
    runtime.last_query_options = options;
    if let Some(link) = runtime.traversal.as_mut() { link.request_replan(); return; }
    runtime.observed_revision = slot.map_or(0, |slot| slot.revision);
    if let Some(position) = position {
        runtime.query(slot, position - Vec3::Y * agent.motion_settings().base_offset, None);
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
