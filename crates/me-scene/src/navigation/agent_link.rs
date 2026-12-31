use me_base::{Quat, Vec3};
use me_nav::{NavAgentMotionSettings3D, steer_nav_agent_link_3d};

use super::{AgentState, NavAgentRuntime3D, NavAreaFilter3D, NavLinkEdge3D, NavPathStatus3D, NavProjection3D,
    agent::{WorldPose, path_distance}, links::{LINK_POSITION_EPSILON, SurfaceIdentity}, registry::PublishedNavSlot3D};

#[derive(Clone, Copy, Debug)]
enum LinkPhase {
    Crossing(NavProjection3D),
    Returning { entry: Option<NavProjection3D>, recheck: bool },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LinkTraversal {
    edge: NavLinkEdge3D,
    surface: Option<SurfaceIdentity>,
    exit_index: usize,
    pub distance: f64,
    phase: LinkPhase,
    replan: bool,
}

impl LinkTraversal {
    pub fn enter(edge: NavLinkEdge3D, surface: Option<SurfaceIdentity>, exit_index: usize) -> Self {
        Self { edge, surface, exit_index, distance: 0.0, phase: LinkPhase::Crossing(edge.exit), replan: false }
    }

    pub fn stopped(mut self) -> Self {
        self.phase = LinkPhase::Returning { entry: None, recheck: true };
        self
    }

    pub fn request_replan(&mut self) {
        self.replan = true;
        if let LinkPhase::Returning { entry: None, recheck } = &mut self.phase { *recheck = true; }
    }

    fn exit_in(&self, snapshot: Option<&PublishedNavSlot3D>, foot: Vec3, filter: &NavAreaFilter3D) -> Option<NavProjection3D> {
        let snapshot = snapshot?;
        let mesh = snapshot.mesh.as_deref().filter(|mesh| !mesh.is_empty())?;
        if self.surface != snapshot.surface { return None; }
        let key = (self.edge.link_id, self.edge.direction);
        let index = snapshot.edges.binary_search_by_key(&key, |edge| (edge.link_id, edge.direction)).ok()?;
        let edge = snapshot.edges[index];
        (near(edge.entry.position, self.edge.entry.position) && near(edge.exit.position, self.edge.exit.position)
            && mesh.polygon_area(edge.exit.poly_id).is_some_and(|area| filter.allows_area(area))
            && snapshot.obstacles.clear(mesh, foot, edge.exit.position)).then_some(edge.exit)
    }

    fn entry_in(&self, snapshot: Option<&PublishedNavSlot3D>, filter: &NavAreaFilter3D) -> Result<NavProjection3D, NavPathStatus3D> {
        let Some(snapshot) = snapshot else { return Err(NavPathStatus3D::NavMeshUnavailable); };
        let Some(mesh) = snapshot.mesh.as_ref().filter(|mesh| !mesh.is_empty()) else { return Err(NavPathStatus3D::NavMeshUnavailable); };
        if snapshot.surface != self.surface { return Err(NavPathStatus3D::InvalidStart); }
        let original = self.edge.entry.position;
        let hit = mesh.project_point_filtered(original, [LINK_POSITION_EPSILON; 3], filter).filter(|hit| near(original, hit.position)).ok_or(NavPathStatus3D::InvalidStart)?;
        snapshot.obstacles.clear(mesh, hit.position, hit.position).then_some(hit).ok_or(NavPathStatus3D::Unreachable)
    }
}

fn near(a: Vec3, b: Vec3) -> bool { a.as_dvec3().distance_squared(b.as_dvec3()) <= f64::from(LINK_POSITION_EPSILON).powi(2) }

pub(super) fn step_link(runtime: &mut NavAgentRuntime3D, mut link: LinkTraversal, snapshot: Option<&PublishedNavSlot3D>,
    pose: &WorldPose, settings: NavAgentMotionSettings3D, dt: f32, revision_changed: bool) -> (Option<LinkTraversal>, Option<(Vec3, Quat)>) {
    let previous_foot = pose.position - Vec3::Y * settings.base_offset;
    if matches!(link.phase, LinkPhase::Crossing(_)) && revision_changed {
        link.replan = true;
        if let Some(exit) = link.exit_in(snapshot, previous_foot, &runtime.area_filter) {
            link.phase = LinkPhase::Crossing(exit);
        } else {
            runtime.halt(AgentState::Stopped);
            link.phase = LinkPhase::Returning { entry: None, recheck: true };
        }
    }
    if let LinkPhase::Returning { entry, recheck } = link.phase {
        if revision_changed || recheck {
            runtime.velocity = Vec3::ZERO;
            runtime.current_speed = 0.0;
            match link.entry_in(snapshot, &runtime.area_filter) {
                Ok(hit) => {
                    link.phase = LinkPhase::Returning { entry: Some(hit), recheck: false };
                    runtime.state = AgentState::Moving;
                    if entry.is_none() { return (Some(link), None); }
                }
                Err(status) => {
                    link.phase = LinkPhase::Returning { entry: None, recheck: false };
                    runtime.halt(AgentState::Stopped);
                    runtime.last_path_status = Some(status);
                    runtime.last_path_polys = [None; 2];
                    return (Some(link), None);
                }
            }
        }
    }
    if !dt.is_finite() || dt <= 0.0 { return (Some(link), None); }

    let (landing, returning) = match link.phase {
        LinkPhase::Crossing(exit) => (exit, false),
        LinkPhase::Returning { entry: Some(entry), .. } => (entry, true),
        LinkPhase::Returning { entry: None, .. } => return (Some(link), None),
    };
    let start = link.edge.entry.position.as_dvec3();
    let end = link.edge.exit.position.as_dvec3();
    let delta = end - start;
    let length = delta.length();
    let move_distance = f64::from(settings.speed) * f64::from(dt);
    let next_distance = if returning { (link.distance - move_distance).max(0.0) } else { (link.distance + move_distance).min(length) };
    let remaining = if returning { next_distance } else { length - next_distance };
    let landed = remaining <= 1e-6;
    let foot = if landed { landing.position } else { (start + delta * (next_distance / length)).as_vec3() };
    if snapshot.and_then(|s| s.mesh.as_deref().map(|mesh| (s, mesh))).is_some_and(|(s, mesh)| !s.obstacles.clear(mesh, previous_foot, foot)) {
        runtime.velocity = Vec3::ZERO;
        runtime.current_speed = 0.0;
        return (Some(link), None);
    }
    let position = foot + Vec3::Y * settings.base_offset;
    let heading = (if returning { -delta } else { delta }).normalize().as_vec3();
    let rotation = if move_distance > 0.0 { steer_nav_agent_link_3d(pose.rotation, heading, settings.angular_speed_deg, dt) } else { pose.rotation };
    let velocity = (position - pose.position) / dt;
    link.distance = next_distance;
    runtime.current_poly = if landed { Some(landing.poly_id) } else if next_distance == 0.0 { Some(link.edge.entry.poly_id) } else { None };
    runtime.state = AgentState::Moving;
    runtime.velocity = velocity;
    runtime.current_speed = velocity.length();
    runtime.remaining_distance = remaining as f32;
    if !returning {
        runtime.remaining_distance += path_distance(link.edge.exit.position, runtime.waypoints.get(link.exit_index + 1..).unwrap_or_default());
    }
    if !landed { return (Some(link), Some((position, rotation))); }

    runtime.current_speed = 0.0;
    if returning || link.replan {
        runtime.query(snapshot, foot, Some(landing));
        if runtime.state == AgentState::Moving && runtime.link_spans.is_empty() && runtime.remaining_distance <= 1e-5 { runtime.halt(AgentState::Arrived); }
    } else if link.exit_index + 1 >= runtime.waypoints.len() {
        runtime.halt(AgentState::Arrived);
    } else {
        runtime.current_segment = link.exit_index;
    }
    runtime.current_poly = Some(landing.poly_id);
    runtime.velocity = velocity;
    (None, Some((position, rotation)))
}
