use me_base::{Vec2, Vec3};

const EPSILON: f32 = 1e-6;
const TIME_HORIZON: f32 = 2.0;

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
pub(crate) fn velocity(agent: NavAvoidanceAgent3D, neighbors: &[NavAvoidanceAgent3D], preferred: Vec2, speed: f32, dt: f32) -> Vec2 {
    if preferred == Vec2::ZERO || speed <= 0.0 || agent.radius <= 0.0 { return preferred; }
    let current = xz(agent.velocity);
    let heading = preferred.normalize();
    let mut lines = Vec::new();
    let mut prefer_right = false;
    for &other in neighbors {
        if other.id == agent.id || other.radius <= 0.0 || agent.position.y + agent.height <= other.position.y || other.position.y + other.height <= agent.position.y {
            continue;
        }
        let offset = xz(other.position - agent.position);
        let other_velocity = if other.reciprocal { xz(other.velocity) } else { Vec2::ZERO };
        let relative_velocity = current - other_velocity;
        let distance = offset.length_squared();
        let radius = agent.radius + other.radius;
        let reach = radius + (speed + other_velocity.length()) * TIME_HORIZON;
        if !offset.is_finite() || !relative_velocity.is_finite() || distance > reach * reach { continue; }
        let radius_squared = radius * radius;
        // Break exact head-on symmetry before the agents come to a standstill.
        prefer_right |= offset.dot(heading) > 0.0 && offset.perp_dot(heading).abs() < radius * 0.25 && other_velocity.dot(heading) <= EPSILON;
        let future = distance > radius_squared;
        let inverse_time = if future { TIME_HORIZON.recip() } else { dt.recip() };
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
        let share = if other.reciprocal { 0.5 } else { 1.0 };
        lines.push(Line { point: current + correction * share, direction });
    }
    if lines.is_empty() { return preferred; }
    let preferred = if prefer_right { preferred - heading.perp() * (preferred.length() * 0.2) } else { preferred };
    let (mut result, solved) = solve(&lines, speed, preferred, false);
    if solved == lines.len() { return result; }

    // When the constraints are infeasible, minimize their maximum violation.
    let mut distance = 0.0;
    for (i, &line) in lines.iter().enumerate().skip(solved) {
        if line.violation(result) <= distance { continue; }
        let projected: Vec<_> = lines[..i].iter().filter_map(|&prior| {
            let det = line.direction.perp_dot(prior.direction);
            let point = if det.abs() <= EPSILON {
                if line.direction.dot(prior.direction) > 0.0 { return None; }
                (line.point + prior.point) * 0.5
            } else {
                line.point + line.direction * (prior.direction.perp_dot(line.point - prior.point) / det)
            };
            Some(Line { point, direction: (prior.direction - line.direction).normalize() })
        }).collect();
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
