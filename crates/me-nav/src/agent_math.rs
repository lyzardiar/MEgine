use crate::{NavAvoidanceAgent3D, NavAvoidanceParticipant3D, NavPathStatus3D, avoidance};
use me_base::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

const ARRIVAL_EPSILON: f32 = 1e-5;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AgentState {
    #[default]
    Stopped,
    Moving,
    Arrived,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct NavAgentMotionSettings3D {
    pub speed: f32,
    pub acceleration: f32,
    pub angular_speed_deg: f32,
    pub stopping_distance: f32,
    pub auto_braking: bool,
    pub base_offset: f32,
}

impl Default for NavAgentMotionSettings3D {
    fn default() -> Self {
        Self { speed: 3.5, acceleration: 12.0, angular_speed_deg: 360.0, stopping_distance: 0.1, auto_braking: true, base_offset: 0.0 }
    }
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

impl NavAgentMotionSettings3D {
    pub fn sanitize(self) -> Self {
        let defaults = Self::default();
        Self {
            speed: finite_or(self.speed, defaults.speed).max(0.0),
            acceleration: finite_or(self.acceleration, defaults.acceleration).max(0.01),
            angular_speed_deg: finite_or(self.angular_speed_deg, defaults.angular_speed_deg).max(0.0),
            stopping_distance: finite_or(self.stopping_distance, defaults.stopping_distance).max(0.0),
            base_offset: finite_or(self.base_offset, defaults.base_offset).clamp(-100.0, 100.0),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NavAgentStep3D {
    pub state: AgentState,
    pub position: Vec3,
    pub rotation: Quat,
    pub current_segment: usize,
    pub current_poly: Option<u32>,
    pub current_speed: f32,
    pub velocity: Vec3,
    pub remaining_distance: f32,
    pub failure: Option<NavPathStatus3D>,
}

impl NavAgentStep3D {
    fn halt(mut self, state: AgentState, failure: Option<NavPathStatus3D>) -> Self {
        self.state = state;
        self.failure = failure;
        self.current_speed = 0.0;
        self.velocity = Vec3::ZERO;
        self.remaining_distance = 0.0;
        self
    }
}

/// Advances an active path after the caller has checked mesh availability and revision.
/// The sampler receives the candidate foot and current polygon, then returns (polygon, height).
/// The caller clears its path when the resulting state leaves Moving.
pub fn step_nav_agent_3d(
    settings: NavAgentMotionSettings3D, step: NavAgentStep3D, waypoints: &[Vec3], fixed_dt: f32,
    sample_ground: impl FnMut(Vec3, Option<u32>) -> Option<(u32, f32)>,
) -> NavAgentStep3D {
    step_nav_ground_3d(settings, step, waypoints, fixed_dt, None, sample_ground)
}

/// Advances ground movement up to a required link entrance during the current step.
pub fn step_nav_ground_3d(
    settings: NavAgentMotionSettings3D,
    step: NavAgentStep3D,
    waypoints: &[Vec3],
    fixed_dt: f32,
    entry_index: Option<usize>,
    mut sample_ground: impl FnMut(Vec3, Option<u32>) -> Option<(u32, f32)>,
) -> NavAgentStep3D {
    step_nav_ground_with_avoidance_3d(settings, step, waypoints, fixed_dt, entry_index, None, |point, poly, _| sample_ground(point, poly))
}

/// Advances an agent while choosing a reciprocal collision-free XZ velocity when feasible.
pub fn step_nav_ground_with_avoidance_3d(
    settings: NavAgentMotionSettings3D,
    step: NavAgentStep3D,
    waypoints: &[Vec3],
    fixed_dt: f32,
    entry_index: Option<usize>,
    crowd: Option<(NavAvoidanceAgent3D, &[NavAvoidanceAgent3D])>,
    sample_ground: impl FnMut(Vec3, Option<u32>, bool) -> Option<(u32, f32)>,
) -> NavAgentStep3D {
    let avoid = crowd.map(|(agent, neighbors)| move |preferred: Vec2, dt| {
        avoidance::velocity(agent.into(), neighbors.iter().copied().map(Into::into), preferred, preferred.length(), dt)
    });
    step_nav_ground(settings, step, waypoints, fixed_dt, entry_index, avoid, sample_ground)
}

/// Advances an agent with per-agent crowd settings while keeping path and link handling shared.
pub fn step_nav_ground_with_configured_avoidance_3d(
    settings: NavAgentMotionSettings3D,
    step: NavAgentStep3D,
    waypoints: &[Vec3],
    fixed_dt: f32,
    entry_index: Option<usize>,
    crowd: Option<(NavAvoidanceParticipant3D, &[NavAvoidanceParticipant3D])>,
    sample_ground: impl FnMut(Vec3, Option<u32>, bool) -> Option<(u32, f32)>,
) -> NavAgentStep3D {
    let avoid = crowd.map(|(agent, neighbors)| move |preferred: Vec2, dt| {
        avoidance::velocity(agent, neighbors.iter().copied(), preferred, preferred.length(), dt)
    });
    step_nav_ground(settings, step, waypoints, fixed_dt, entry_index, avoid, sample_ground)
}

/// Advances an agent using a prebuilt per-frame crowd spatial hash index for O(N) avoidance.
pub fn step_nav_ground_with_crowd_index_3d(
    settings: NavAgentMotionSettings3D,
    step: NavAgentStep3D,
    waypoints: &[Vec3],
    fixed_dt: f32,
    entry_index: Option<usize>,
    crowd: Option<(NavAvoidanceParticipant3D, &[NavAvoidanceParticipant3D], &avoidance::NavCrowdIndex3D)>,
    sample_ground: impl FnMut(Vec3, Option<u32>, bool) -> Option<(u32, f32)>,
) -> NavAgentStep3D {
    let avoid = crowd.map(|(agent, neighbors, index)| move |preferred: Vec2, dt| {
        avoidance::velocity_indexed(agent, neighbors, index, preferred, preferred.length(), dt)
    });
    step_nav_ground(settings, step, waypoints, fixed_dt, entry_index, avoid, sample_ground)
}

fn step_nav_ground(
    settings: NavAgentMotionSettings3D,
    mut step: NavAgentStep3D,
    waypoints: &[Vec3],
    fixed_dt: f32,
    entry_index: Option<usize>,
    avoid: Option<impl FnOnce(Vec2, f32) -> Vec2>,
    mut sample_ground: impl FnMut(Vec3, Option<u32>, bool) -> Option<(u32, f32)>,
) -> NavAgentStep3D {
    if step.state != AgentState::Moving {
        return step;
    }
    let settings = settings.sanitize();
    let dt = finite_or(fixed_dt, 1e-4).max(1e-4);
    let foot = step.position - Vec3::Y * settings.base_offset;
    let first_target = step.current_segment.saturating_add(1).min(entry_index.unwrap_or(usize::MAX));
    let Some(tail) = waypoints.get(first_target..).filter(|tail| !tail.is_empty()) else {
        return step.halt(AgentState::Arrived, None);
    };
    let distance = foot.distance(tail[0]) + tail.windows(2).map(|pair| pair[0].distance(pair[1])).sum::<f32>();
    if !distance.is_finite() {
        return step.halt(AgentState::Stopped, Some(NavPathStatus3D::InvalidStart));
    }
    if entry_index.is_none() && distance <= settings.stopping_distance + ARRIVAL_EPSILON {
        return step.halt(AgentState::Arrived, None);
    }

    let targets = entry_index.map_or(tail, |entry| &waypoints[first_target..=entry]);
    let until_entry = entry_index.map_or(0.0, |_| foot.distance(targets[0]) + targets.windows(2).map(|pair| pair[0].distance(pair[1])).sum::<f32>());
    let until_stop = (distance - settings.stopping_distance).max(until_entry);
    let desired = if settings.auto_braking {
        settings.speed.min((2.0 * settings.acceleration * until_stop).sqrt())
    } else {
        settings.speed
    };
    let current_speed = finite_or(step.current_speed, 0.0).max(0.0);
    let speed_delta = settings.acceleration * dt;
    let speed = if current_speed < desired { (current_speed + speed_delta).min(desired) } else { (current_speed - speed_delta).max(desired) };
    let budget = (speed * dt).min(until_stop);
    let (mut next_foot, mut segment, mut unspent, tangent) = advance_along_path(foot, first_target.saturating_sub(1), targets, budget);
    segment = segment.min(entry_index.unwrap_or(usize::MAX));
    let mut adjusted = false;
    if let Some(avoid) = avoid {
        let preferred = Vec2::new(next_foot.x - foot.x, next_foot.z - foot.z) / dt;
        let velocity = avoid(preferred, dt);
        adjusted = velocity.distance_squared(preferred) > 1e-10;
        if adjusted {
            next_foot = Vec3::new(foot.x + velocity.x * dt, next_foot.y, foot.z + velocity.y * dt);
            segment = step.current_segment;
        }
    }
    let mut ground = sample_ground(next_foot, step.current_poly, adjusted).filter(|(_, height)| height.is_finite());
    if ground.is_none() && !adjusted && segment >= first_target && next_foot != targets[0] {
        next_foot = targets[0];
        segment = first_target;
        unspent = (budget - foot.distance(next_foot)).max(0.0);
        ground = sample_ground(next_foot, step.current_poly, false).filter(|(_, height)| height.is_finite());
    }
    let Some((poly, height)) = ground else {
        if adjusted {
            step.velocity = Vec3::ZERO;
            step.current_speed = speed;
            return step;
        }
        return step.halt(AgentState::Stopped, Some(NavPathStatus3D::InvalidStart));
    };
    let position = Vec3::new(next_foot.x, height + settings.base_offset, next_foot.z);
    if !position.is_finite() {
        return step.halt(AgentState::Stopped, Some(NavPathStatus3D::InvalidStart));
    }
    step.rotation = steer(step.rotation, next_foot - foot, tangent, settings.angular_speed_deg.to_radians() * dt);
    step.current_poly = Some(poly);
    step.current_segment = segment;
    step.velocity = (position - step.position) / dt;
    step.position = position;
    step.current_speed = speed;
    step.remaining_distance = if adjusted { Vec3::new(position.x, height, position.z).distance(tail[0]) + (distance - foot.distance(tail[0])) } else { distance - (budget - unspent) };
    step.failure = None;
    if entry_index.is_none() && (step.remaining_distance <= settings.stopping_distance + ARRIVAL_EPSILON || segment + 1 >= waypoints.len()) {
        step = step.halt(AgentState::Arrived, None);
    }
    step
}

pub fn steer_nav_agent_link_3d(rotation: Quat, tangent: Vec3, angular_speed_deg: f32, dt: f32) -> Quat {
    steer(rotation, tangent, tangent, angular_speed_deg.to_radians() * dt)
}

fn advance_along_path(mut foot: Vec3, mut segment: usize, targets: &[Vec3], mut unspent: f32) -> (Vec3, usize, f32, Vec3) {
    let mut tangent = Vec3::ZERO;
    for &target in targets {
        let delta = target - foot;
        let length = delta.length();
        if length > 0.0 {
            tangent = delta;
        }
        if unspent < length {
            foot += delta * (unspent / length);
            unspent = 0.0;
            break;
        }
        foot = target;
        unspent -= length;
        segment += 1;
        if unspent == 0.0 {
            break;
        }
    }
    (foot, segment, unspent, tangent)
}

fn steer(rotation: Quat, displacement: Vec3, tangent: Vec3, max_turn: f32) -> Quat {
    let mut direction = Vec3::new(displacement.x, 0.0, displacement.z);
    if direction.length_squared() <= 1e-10 {
        direction = Vec3::new(tangent.x, 0.0, tangent.z);
    }
    if max_turn == 0.0 || direction.length_squared() <= 1e-8 {
        return rotation;
    }
    let forward = rotation * Vec3::NEG_Z;
    let current = (-forward.x).atan2(-forward.z);
    let target = (-direction.x).atan2(-direction.z);
    let wrapped = (target - current + PI).rem_euclid(TAU) - PI;
    // atan2 and wrapping can round the same half-turn to either side of ±π.
    let delta = if PI - wrapped.abs() <= 4.0 * f32::EPSILON { PI } else { wrapped };
    Quat::from_rotation_y(current + delta.clamp(-max_turn, max_turn))
}

#[cfg(test)]
#[path = "agent_math_tests.rs"]
mod tests;
