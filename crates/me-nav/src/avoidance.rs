use me_base::{Vec2, Vec3};

const EPSILON: f32 = 1e-6;

/// One agent's world-space foot, velocity and clearance at the start of a fixed step.
#[derive(Clone, Copy, Debug)]
pub struct NavAvoidanceAgent3D {
    pub id: u64,
    pub position: Vec3,
    pub velocity: Vec3,
    pub radius: f32,
    pub height: f32,
    /// Moving agents share responsibility. A stopped agent keeps its position.
    pub reciprocal: bool,
}

/// Runtime crowd options. A lower priority value yields less to reciprocal agents.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavAvoidanceSettings3D {
    pub priority: u8,
    pub prediction_time: f32,
    /// Limits the nearest eligible neighbors considered. None keeps every eligible neighbor.
    pub neighbor_limit: Option<u16>,
}

impl Default for NavAvoidanceSettings3D {
    fn default() -> Self { Self { priority: 50, prediction_time: 2.0, neighbor_limit: None } }
}

impl NavAvoidanceSettings3D {
    pub const MAX_PRIORITY: u8 = 100;
    pub const PREDICTION_TIME: std::ops::RangeInclusive<f32> = 0.1..=10.0;
    pub const NEIGHBOR_LIMIT: std::ops::RangeInclusive<u16> = 1..=256;

    pub fn is_valid(self) -> bool {
        self.priority <= Self::MAX_PRIORITY && Self::PREDICTION_TIME.contains(&self.prediction_time)
            && self.neighbor_limit.is_none_or(|limit| Self::NEIGHBOR_LIMIT.contains(&limit))
    }

    pub(crate) fn validated(self) -> Self { if self.is_valid() { self } else { Self::default() } }
}

#[derive(Clone, Copy, Debug)]
pub struct NavAvoidanceParticipant3D {
    pub agent: NavAvoidanceAgent3D,
    pub settings: NavAvoidanceSettings3D,
}

impl From<NavAvoidanceAgent3D> for NavAvoidanceParticipant3D {
    fn from(agent: NavAvoidanceAgent3D) -> Self { Self { agent, settings: NavAvoidanceSettings3D::default() } }
}

struct Candidate {
    id: u64,
    distance: f32,
    line: Line,
    head_on_share: f32,
}

#[derive(Clone, Copy)]
struct Line {
    point: Vec2,
    direction: Vec2,
}

impl Line {
    fn violation(self, velocity: Vec2) -> f32 {
        self.direction.perp_dot(self.point - velocity)
    }
}

/// Projects the preferred XZ velocity into ORCA's reciprocal collision constraints.
pub(crate) fn velocity(participant: NavAvoidanceParticipant3D, neighbors: impl Iterator<Item = NavAvoidanceParticipant3D>, preferred: Vec2, speed: f32, dt: f32) -> Vec2 {
    let NavAvoidanceParticipant3D { agent, settings } = participant;
    if preferred == Vec2::ZERO || !preferred.is_finite() || !speed.is_finite() || speed <= 0.0 || agent.radius <= 0.0 { return preferred; }
    let settings = settings.validated();
    let horizon = settings.prediction_time;
    let inv_horizon = horizon.recip();
    let inv_dt = (dt.is_finite() && dt > 0.0).then(|| dt.recip());
    let current = xz(agent.velocity);
    let heading = preferred.normalize();
    let candidates = neighbors.filter_map(|participant| {
        let other = participant.agent;
        if other.id == agent.id || other.radius <= 0.0 || agent.position.y + agent.height <= other.position.y || other.position.y + other.height <= agent.position.y {
            return None;
        }
        let offset = xz(other.position - agent.position);
        let other_velocity = if other.reciprocal { xz(other.velocity) } else { Vec2::ZERO };
        let relative_velocity = current - other_velocity;
        let distance = offset.length_squared();
        let radius = agent.radius + other.radius;
        let reach = radius + (speed + other_velocity.length()) * horizon;
        if !offset.is_finite() || !relative_velocity.is_finite() || distance > reach * reach { return None; }
        let radius_squared = radius * radius;
        let future = distance > radius_squared;
        let inverse_time = if future { inv_horizon } else { inv_dt.unwrap_or(inv_horizon) };
        let w = relative_velocity - offset * inverse_time;
        let projection = w.dot(offset);
        let (direction, correction) = if future && !(projection < 0.0 && projection * projection > radius_squared * w.length_squared()) {
            let leg = (distance - radius_squared).sqrt();
            let perpendicular = offset.perp() * radius;
            let direction = if offset.perp_dot(w) > 0.0 { (offset * leg + perpendicular) / distance } else { (-offset * leg + perpendicular) / distance };
            (direction, direction * relative_velocity.dot(direction) - relative_velocity)
        } else {
            let normal = if w.length_squared() > EPSILON * EPSILON { w.normalize() } else if agent.id < other.id { Vec2::X } else { Vec2::NEG_X };
            (-normal.perp(), normal * (radius * inverse_time - w.length()))
        };
        let share = if other.reciprocal {
            let delta = f32::from(settings.priority) - f32::from(participant.settings.validated().priority);
            0.5 + delta / (2.0 * f32::from(NavAvoidanceSettings3D::MAX_PRIORITY))
        } else { 1.0 };
        // Break exact head-on symmetry before the agents come to a standstill.
        let head_on = offset.dot(heading) > 0.0 && offset.perp_dot(heading).abs() < radius * 0.25 && other_velocity.dot(heading) <= EPSILON;
        let head_on_share = if head_on { (share * 2.0).min(1.0) } else { 0.0 };
        Some(Candidate { id: other.id, distance, line: Line { point: current + correction * share, direction }, head_on_share })
    });
    let mut lateral_bias = 0.0_f32;
    let mut lines = Vec::new();
    let mut accumulate = |candidate: Candidate| {
        lateral_bias = lateral_bias.max(candidate.head_on_share);
        lines.push(candidate.line);
    };
    if let Some(limit) = settings.neighbor_limit {
        let mut nearest: Vec<_> = candidates.collect();
        let key = |a: &Candidate, b: &Candidate| a.distance.total_cmp(&b.distance).then_with(|| a.id.cmp(&b.id));
        let limit = usize::from(limit);
        if nearest.len() > limit {
            nearest.select_nth_unstable_by(limit, key);
            nearest.truncate(limit);
        }
        nearest.sort_unstable_by(key);
        nearest.into_iter().for_each(&mut accumulate);
    } else { candidates.for_each(&mut accumulate); }
    if lines.is_empty() { return preferred; }
    let preferred = if lateral_bias != 0.0 { preferred - heading.perp() * (preferred.length() * 0.2 * lateral_bias) } else { preferred };
    let (mut result, solved) = solve(&lines, speed, preferred, false);
    if solved == lines.len() { return result; }

    // When the constraints are infeasible, minimize their maximum violation.
    let mut distance = 0.0;
    let mut projected = Vec::new();
    for (i, &line) in lines.iter().enumerate().skip(solved) {
        if line.violation(result) <= distance { continue; }
        projected.clear();
        projected.extend(lines[..i].iter().filter_map(|&prior| {
            let det = line.direction.perp_dot(prior.direction);
            let point = if det.abs() <= EPSILON {
                if line.direction.dot(prior.direction) > 0.0 { return None; }
                (line.point + prior.point) * 0.5
            } else {
                line.point + line.direction * (prior.direction.perp_dot(line.point - prior.point) / det)
            };
            let diff = prior.direction - line.direction;
            if diff.length_squared() <= EPSILON * EPSILON || !diff.is_finite() {
                return None;
            }
            Some(Line { point, direction: diff.normalize() })
        }));
        let (optimum, count) = solve(&projected, speed, line.direction.perp(), true);
        if count == projected.len() { result = optimum; }
        distance = line.violation(result);
    }
    result
}

fn xz(value: Vec3) -> Vec2 { Vec2::new(value.x, value.z) }

fn solve(lines: &[Line], speed: f32, preferred: Vec2, maximize_direction: bool) -> (Vec2, usize) {
    let mut result = if maximize_direction { preferred * speed } else { preferred.clamp_length_max(speed) };
    for (i, &line) in lines.iter().enumerate() {
        if line.violation(result) <= EPSILON { continue; }
        let dot = line.point.dot(line.direction);
        let discriminant = dot * dot + speed * speed - line.point.length_squared();
        if discriminant < 0.0 { return (result, i); }
        let span = discriminant.sqrt();
        let (mut low, mut high) = (-dot - span, -dot + span);
        for &prior in &lines[..i] {
            let det = line.direction.perp_dot(prior.direction);
            let numerator = prior.direction.perp_dot(line.point - prior.point);
            if det > EPSILON { high = high.min(numerator / det); }
            else if det < -EPSILON { low = low.max(numerator / det); }
            else if numerator < 0.0 { return (result, i); }
            if low > high { return (result, i); }
        }
        let t = if maximize_direction {
            if preferred.dot(line.direction) > 0.0 { high } else { low }
        } else {
            line.direction.dot(preferred - line.point).clamp(low, high)
        };
        result = line.point + t * line.direction;
    }
    (result, lines.len())
}
