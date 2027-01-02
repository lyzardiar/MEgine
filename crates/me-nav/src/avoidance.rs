use std::cell::RefCell;

use me_base::{Vec2, Vec3};

#[path = "avoidance_grid.rs"]
mod grid;

pub use grid::NavCrowdIndex3D;
use grid::{AvoidanceScratch, Candidate, Line, solve_constraints};

const EPSILON: f32 = 1e-6;

thread_local! {
    static AVOIDANCE_SCRATCH: RefCell<AvoidanceScratch> = RefCell::new(AvoidanceScratch::default());
}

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

/// Projects the preferred XZ velocity into ORCA's reciprocal collision constraints.
pub(crate) fn velocity(
    participant: NavAvoidanceParticipant3D,
    neighbors: impl Iterator<Item = NavAvoidanceParticipant3D>,
    preferred: Vec2,
    speed: f32,
    dt: f32,
) -> Vec2 {
    solve_with_source(participant, preferred, speed, dt, |push| {
        for other_p in neighbors {
            push(other_p);
        }
    })
}

/// Projects the preferred XZ velocity using a prebuilt per-frame crowd spatial hash index.
pub(crate) fn velocity_indexed(
    participant: NavAvoidanceParticipant3D,
    participants: &[NavAvoidanceParticipant3D],
    index: &NavCrowdIndex3D,
    preferred: Vec2,
    speed: f32,
    dt: f32,
) -> Vec2 {
    let agent = participant.agent;
    if preferred == Vec2::ZERO || !preferred.is_finite() || !speed.is_finite() || speed <= 0.0 || agent.radius <= 0.0 {
        return preferred;
    }
    let settings = participant.settings.validated();
    let origin = xz(agent.position);
    let reach = index.max_reach(agent.radius, speed, settings.prediction_time);
    AVOIDANCE_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        let AvoidanceScratch { hits, lines, nearest, projected } = &mut *scratch;
        let used_grid = index.query(origin, reach, hits);
        solve_scratch(agent, settings, preferred, speed, dt, lines, nearest, projected, |push| {
            if used_grid {
                for &idx in hits.iter() {
                    push(participants[idx as usize]);
                }
            } else {
                for &other_p in participants {
                    push(other_p);
                }
            }
        })
    })
}

fn solve_with_source(
    participant: NavAvoidanceParticipant3D,
    preferred: Vec2,
    speed: f32,
    dt: f32,
    visit: impl FnOnce(&mut dyn FnMut(NavAvoidanceParticipant3D)),
) -> Vec2 {
    let agent = participant.agent;
    if preferred == Vec2::ZERO || !preferred.is_finite() || !speed.is_finite() || speed <= 0.0 || agent.radius <= 0.0 {
        return preferred;
    }
    let settings = participant.settings.validated();
    AVOIDANCE_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        let AvoidanceScratch { lines, nearest, projected, .. } = &mut *scratch;
        solve_scratch(agent, settings, preferred, speed, dt, lines, nearest, projected, visit)
    })
}

#[allow(clippy::too_many_arguments)]
fn solve_scratch(
    agent: NavAvoidanceAgent3D,
    settings: NavAvoidanceSettings3D,
    preferred: Vec2,
    speed: f32,
    dt: f32,
    lines: &mut Vec<Line>,
    nearest: &mut Vec<Candidate>,
    projected: &mut Vec<Line>,
    visit: impl FnOnce(&mut dyn FnMut(NavAvoidanceParticipant3D)),
) -> Vec2 {
    let horizon = settings.prediction_time;
    let inv_horizon = horizon.recip();
    let inv_dt = (dt.is_finite() && dt > 0.0).then(|| dt.recip());
    let current = xz(agent.velocity);
    let heading = preferred.normalize();
    lines.clear();
    nearest.clear();
    projected.clear();

    let mut lateral_bias = 0.0_f32;
    let limit = settings.neighbor_limit.map(usize::from);
    let mut push_candidate = |other_p: NavAvoidanceParticipant3D| {
        let other = other_p.agent;
        if other.id == agent.id
            || other.radius <= 0.0
            || agent.position.y + agent.height <= other.position.y
            || other.position.y + other.height <= agent.position.y
        {
            return;
        }
        let Some(cand) = compute_candidate(agent, settings, other_p, current, heading, speed, horizon, inv_horizon, inv_dt) else {
            return;
        };
        if limit.is_some() {
            nearest.push(cand);
        } else {
            lateral_bias = lateral_bias.max(cand.head_on_share);
            lines.push(cand.line);
        }
    };
    visit(&mut push_candidate);

    if let Some(limit) = limit {
        let key = |a: &Candidate, b: &Candidate| a.distance.total_cmp(&b.distance).then_with(|| a.id.cmp(&b.id));
        if nearest.len() > limit {
            nearest.select_nth_unstable_by(limit, key);
            nearest.truncate(limit);
        }
        nearest.sort_unstable_by(key);
        for cand in nearest.iter() {
            lateral_bias = lateral_bias.max(cand.head_on_share);
            lines.push(cand.line);
        }
    }
    if lines.is_empty() {
        return preferred;
    }
    let preferred = if lateral_bias != 0.0 {
        preferred - heading.perp() * (preferred.length() * 0.2 * lateral_bias)
    } else {
        preferred
    };
    solve_constraints(lines, projected, speed, preferred, EPSILON)
}

#[allow(clippy::too_many_arguments)]
fn compute_candidate(
    agent: NavAvoidanceAgent3D,
    settings: NavAvoidanceSettings3D,
    participant: NavAvoidanceParticipant3D,
    current: Vec2,
    heading: Vec2,
    speed: f32,
    horizon: f32,
    inv_horizon: f32,
    inv_dt: Option<f32>,
) -> Option<Candidate> {
    let other = participant.agent;
    let offset = xz(other.position - agent.position);
    let other_velocity = if other.reciprocal { xz(other.velocity) } else { Vec2::ZERO };
    let relative_velocity = current - other_velocity;
    let distance = offset.length_squared();
    let radius = agent.radius + other.radius;
    let reach = radius + (speed + other_velocity.length()) * horizon;
    if !offset.is_finite() || !relative_velocity.is_finite() || distance > reach * reach {
        return None;
    }
    let radius_squared = radius * radius;
    let future = distance > radius_squared;
    let inverse_time = if future { inv_horizon } else { inv_dt.unwrap_or(inv_horizon) };
    let w = relative_velocity - offset * inverse_time;
    let projection = w.dot(offset);
    let (direction, correction) = if future && !(projection < 0.0 && projection * projection > radius_squared * w.length_squared()) {
        let leg = (distance - radius_squared).sqrt();
        let perpendicular = offset.perp() * radius;
        let direction = if offset.perp_dot(w) > 0.0 {
            (offset * leg + perpendicular) / distance
        } else {
            (-offset * leg + perpendicular) / distance
        };
        (direction, direction * relative_velocity.dot(direction) - relative_velocity)
    } else {
        let normal = if w.length_squared() > EPSILON * EPSILON {
            w.normalize()
        } else if agent.id < other.id {
            Vec2::X
        } else {
            Vec2::NEG_X
        };
        (-normal.perp(), normal * (radius * inverse_time - w.length()))
    };
    let share = if other.reciprocal {
        let delta = f32::from(settings.priority) - f32::from(participant.settings.validated().priority);
        0.5 + delta / (2.0 * f32::from(NavAvoidanceSettings3D::MAX_PRIORITY))
    } else {
        1.0
    };
    // Break exact head-on symmetry before the agents come to a standstill.
    let head_on = offset.dot(heading) > 0.0 && offset.perp_dot(heading).abs() < radius * 0.25 && other_velocity.dot(heading) <= EPSILON;
    let head_on_share = if head_on { (share * 2.0).min(1.0) } else { 0.0 };
    Some(Candidate { id: other.id, distance, line: Line { point: current + correction * share, direction }, head_on_share })
}

fn xz(value: Vec3) -> Vec2 { Vec2::new(value.x, value.z) }

#[cfg(test)]
#[path = "avoidance_tests.rs"]
mod tests;
