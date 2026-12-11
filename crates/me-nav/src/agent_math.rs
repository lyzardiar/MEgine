use crate::NavPathStatus3D;
use me_base::{Quat, Vec3};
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
    mut step: NavAgentStep3D,
    waypoints: &[Vec3],
    fixed_dt: f32,
    entry_index: Option<usize>,
    mut sample_ground: impl FnMut(Vec3, Option<u32>) -> Option<(u32, f32)>,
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
    let (next_foot, segment, unspent, tangent) = advance_along_path(foot, first_target.saturating_sub(1), targets, budget);
    let segment = segment.min(entry_index.unwrap_or(usize::MAX));
    let Some((poly, height)) = sample_ground(next_foot, step.current_poly).filter(|(_, height)| height.is_finite()) else {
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
    step.remaining_distance = distance - (budget - unspent);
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
    let delta = if wrapped == -PI { PI } else { wrapped };
    Quat::from_rotation_y(current + delta.clamp(-max_turn, max_turn))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moving(position: Vec3) -> NavAgentStep3D {
        NavAgentStep3D { position, rotation: Quat::IDENTITY, state: AgentState::Moving, ..Default::default() }
    }

    fn flat_ground(_: Vec3, _: Option<u32>) -> Option<(u32, f32)> {
        Some((0, 0.0))
    }

    #[test]
    fn crosses_segments_and_applies_height_without_changing_xz() {
        let waypoints = [Vec3::ZERO, Vec3::ZERO, Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.25, 0.0, -0.25), Vec3::new(0.25, 0.0, -2.0)];
        let settings = NavAgentMotionSettings3D { speed: 1.0, stopping_distance: 0.5, base_offset: 0.25, auto_braking: false, ..Default::default() };
        let mut initial = moving(Vec3::Y * 0.25);
        initial.current_poly = Some(3);
        let next = step_nav_agent_3d(settings, initial, &waypoints, 1.0, |foot, poly| {
            assert_eq!((foot, poly), (Vec3::new(0.25, 0.0, -0.75), Some(3)));
            Some((8, 0.125))
        });
        assert_eq!(next.position, Vec3::new(0.25, 0.375, -0.75));
        assert_eq!(next.velocity, Vec3::new(0.25, 0.125, -0.75));
        assert_eq!(next.current_segment, 3);
        assert_eq!(next.current_poly, Some(8));
        assert_eq!(next.remaining_distance, 1.25);
    }

    #[test]
    fn failed_surface_sample_stops_without_writing_pose() {
        let waypoints = [Vec3::ZERO, Vec3::X];
        let old = moving(Vec3::ZERO);
        let next = step_nav_agent_3d(NavAgentMotionSettings3D::default(), old, &waypoints, 0.1, |_, _| None);
        assert_eq!(next, old.halt(AgentState::Stopped, Some(NavPathStatus3D::InvalidStart)));
    }

    #[test]
    fn half_turn_uses_positive_yaw_and_zero_turn_speed_preserves_rotation() {
        let waypoints = [Vec3::ZERO, Vec3::Z];
        let old = moving(Vec3::ZERO);
        let settings = NavAgentMotionSettings3D { angular_speed_deg: 90.0, ..Default::default() };
        let next = step_nav_agent_3d(settings, old, &waypoints, 0.1, flat_ground);
        assert!(next.rotation.abs_diff_eq(Quat::from_rotation_y(9.0_f32.to_radians()), 1e-6));
        let settings = NavAgentMotionSettings3D { angular_speed_deg: 0.0, ..settings };
        let tilted = NavAgentStep3D { rotation: Quat::from_rotation_x(0.2), ..old };
        assert_eq!(step_nav_agent_3d(settings, tilted, &waypoints, 0.1, flat_ground).rotation, tilted.rotation);
    }

    #[test]
    fn patrol_arrives_at_stop_threshold_and_latches_pose() {
        let route = [
            Vec3::new(-4.0, 0.0, 0.0),
            Vec3::new(-1.2, 0.0, -3.2),
            Vec3::new(-0.8, 0.0, -3.6),
            Vec3::new(0.8, 0.0, -3.6),
            Vec3::new(1.2, 0.0, -3.2),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        let settings = NavAgentMotionSettings3D { speed: 4.0, ..Default::default() };
        let mut step = moving(route[0]);
        for _ in 0..182 {
            step = step_nav_agent_3d(settings, step, &route, 1.0 / 60.0, flat_ground);
        }
        assert_eq!(step.state, AgentState::Moving);
        step = step_nav_agent_3d(settings, step, &route, 1.0 / 60.0, flat_ground);
        assert_eq!(step.state, AgentState::Arrived);
        assert!(step.position.abs_diff_eq(Vec3::new(3.9341, 0.0, -0.0753), 1e-4));
        assert_eq!((step.current_speed, step.remaining_distance, step.velocity), (0.0, 0.0, Vec3::ZERO));
        for _ in 183..190 {
            assert_eq!(step_nav_agent_3d(settings, step, &[], 1.0 / 60.0, |_, _| panic!("arrived agent sampled terrain")), step);
        }
    }
}
