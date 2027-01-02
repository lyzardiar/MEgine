use me_base::Vec2;

use super::NavAvoidanceParticipant3D;

pub(super) const GRID_THRESHOLD: usize = 16;
const MIN_BUCKETS: usize = 64;
const MAX_CELL_COORD: f32 = 1e9;
const MAX_QUERY_RING: i32 = 2;

pub(super) struct Candidate {
    pub id: u64,
    pub distance: f32,
    pub line: Line,
    pub head_on_share: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Line {
    pub point: Vec2,
    pub direction: Vec2,
}

impl Line {
    pub(super) fn violation(self, velocity: Vec2) -> f32 {
        self.direction.perp_dot(self.point - velocity)
    }
}

struct GridItem {
    index: u32,
    cx: i32,
    cz: i32,
}

/// Reusable per-frame uniform XZ spatial hash index for O(N) crowd avoidance.
#[derive(Default)]
pub struct NavCrowdIndex3D {
    heads: Vec<u32>,
    stamps: Vec<u32>,
    next: Vec<u32>,
    items: Vec<GridItem>,
    epoch: u32,
    inv_cell: f32,
    max_other_radius: f32,
    max_other_speed: f32,
    usable: bool,
}

impl NavCrowdIndex3D {
    /// Builds a spatial index once for a crowd slice to accelerate all agent queries in the step.
    pub fn build(participants: &[NavAvoidanceParticipant3D]) -> Self {
        let mut index = Self::default();
        index.rebuild(participants);
        index
    }

    /// Rebuilds the spatial index in place, reusing internal buffers with zero steady-state allocations.
    pub fn rebuild(&mut self, participants: &[NavAvoidanceParticipant3D]) {
        self.usable = false;
        self.max_other_radius = 0.0;
        self.max_other_speed = 0.0;
        if participants.len() <= GRID_THRESHOLD {
            return;
        }
        let mut max_radius = 0.0_f32;
        let mut max_speed = 0.0_f32;
        let mut max_horizon = 0.0_f32;
        for participant in participants {
            let agent = participant.agent;
            if agent.radius <= 0.0 {
                continue;
            }
            max_radius = max_radius.max(agent.radius);
            max_horizon = max_horizon.max(participant.settings.validated().prediction_time);
            if agent.reciprocal {
                let speed = Vec2::new(agent.velocity.x, agent.velocity.z).length();
                if !speed.is_finite() {
                    return;
                }
                max_speed = max_speed.max(speed);
            }
        }
        let cell_size = (2.0 * max_radius + (2.0 * max_speed).max(2.0) * max_horizon).max(1.0) * (1.0 + 1e-4);
        if !cell_size.is_finite() || cell_size <= 0.0 {
            return;
        }
        let inv_cell = cell_size.recip();
        let table_len = (participants.len().saturating_mul(2)).max(MIN_BUCKETS).next_power_of_two();
        if self.heads.len() < table_len {
            self.heads.resize(table_len, 0);
            self.stamps.resize(table_len, 0);
        }
        let mask = self.heads.len() - 1;
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.stamps.fill(0);
            self.epoch = 1;
        }
        let epoch = self.epoch;
        self.next.clear();
        self.items.clear();

        for (idx, participant) in participants.iter().enumerate() {
            let agent = participant.agent;
            if agent.radius <= 0.0 {
                continue;
            }
            let Some((cx, cz)) = cell_coord(agent.position.x, agent.position.z, inv_cell) else {
                return;
            };
            let bucket = hash_cell(cx, cz) & mask;
            let prev = if self.stamps[bucket] == epoch {
                self.heads[bucket]
            } else {
                self.stamps[bucket] = epoch;
                u32::MAX
            };
            let slot = self.items.len() as u32;
            self.heads[bucket] = slot;
            self.next.push(prev);
            self.items.push(GridItem { index: idx as u32, cx, cz });
        }

        self.inv_cell = inv_cell;
        self.max_other_radius = max_radius;
        self.max_other_speed = max_speed;
        self.usable = true;
    }

    pub(super) fn max_reach(&self, agent_radius: f32, speed: f32, horizon: f32) -> f32 {
        agent_radius + self.max_other_radius + (speed + self.max_other_speed) * horizon
    }

    /// Populates `out_hits` with sorted participant indices covering `reach` around `origin`.
    /// Returns `false` when callers must fall back to a linear scan for exact parity.
    pub(super) fn query(&self, origin: Vec2, reach: f32, out_hits: &mut Vec<u32>) -> bool {
        out_hits.clear();
        if !self.usable || !reach.is_finite() || reach <= 0.0 {
            return false;
        }
        let Some((ox, oz)) = cell_coord(origin.x, origin.y, self.inv_cell) else {
            return false;
        };
        let rings_f = (reach * (1.0 + 1e-4) * self.inv_cell).ceil();
        if !rings_f.is_finite() || rings_f > MAX_QUERY_RING as f32 {
            return false;
        }
        let rings = (rings_f as i32).max(1);
        let mask = self.heads.len() - 1;
        let epoch = self.epoch;
        for dz in -rings..=rings {
            let Some(qz) = oz.checked_add(dz) else { continue };
            for dx in -rings..=rings {
                let Some(qx) = ox.checked_add(dx) else { continue };
                let bucket = hash_cell(qx, qz) & mask;
                if self.stamps[bucket] != epoch {
                    continue;
                }
                let mut cursor = self.heads[bucket];
                while cursor != u32::MAX {
                    let item = &self.items[cursor as usize];
                    if item.cx == qx && item.cz == qz {
                        out_hits.push(item.index);
                    }
                    cursor = self.next[cursor as usize];
                }
            }
        }
        out_hits.sort_unstable();
        true
    }
}

/// Reusable thread-local buffers for zero-allocation ORCA/RVO avoidance steps.
#[derive(Default)]
pub(super) struct AvoidanceScratch {
    pub hits: Vec<u32>,
    pub lines: Vec<Line>,
    pub nearest: Vec<Candidate>,
    pub projected: Vec<Line>,
}

#[inline]
fn cell_coord(x: f32, z: f32, inv_cell: f32) -> Option<(i32, i32)> {
    let cx = (x * inv_cell).floor();
    let cz = (z * inv_cell).floor();
    if !cx.is_finite() || !cz.is_finite() || cx.abs() >= MAX_CELL_COORD || cz.abs() >= MAX_CELL_COORD {
        return None;
    }
    Some((cx as i32, cz as i32))
}

#[inline]
fn hash_cell(cx: i32, cz: i32) -> usize {
    let x = cx as u32;
    let z = cz as u32;
    x.wrapping_mul(0x9E37_79B1).wrapping_add(z.wrapping_mul(0x85EB_CA6B)) as usize
}

pub(super) fn solve_constraints(
    lines: &[Line],
    projected: &mut Vec<Line>,
    speed: f32,
    preferred: Vec2,
    epsilon: f32,
) -> Vec2 {
    let (mut result, solved) = solve(lines, speed, preferred, false, epsilon);
    if solved == lines.len() {
        return result;
    }
    // When the constraints are infeasible, minimize their maximum violation.
    let mut distance = 0.0;
    for (i, &line) in lines.iter().enumerate().skip(solved) {
        if line.violation(result) <= distance {
            continue;
        }
        projected.clear();
        projected.extend(lines[..i].iter().filter_map(|&prior| {
            let det = line.direction.perp_dot(prior.direction);
            let point = if det.abs() <= epsilon {
                if line.direction.dot(prior.direction) > 0.0 {
                    return None;
                }
                (line.point + prior.point) * 0.5
            } else {
                line.point + line.direction * (prior.direction.perp_dot(line.point - prior.point) / det)
            };
            let diff = prior.direction - line.direction;
            if diff.length_squared() <= epsilon * epsilon || !diff.is_finite() {
                return None;
            }
            Some(Line { point, direction: diff.normalize() })
        }));
        let (optimum, count) = solve(projected, speed, line.direction.perp(), true, epsilon);
        if count == projected.len() {
            result = optimum;
        }
        distance = line.violation(result);
    }
    result
}

fn solve(lines: &[Line], speed: f32, preferred: Vec2, maximize_direction: bool, epsilon: f32) -> (Vec2, usize) {
    let mut result = if maximize_direction { preferred * speed } else { preferred.clamp_length_max(speed) };
    for (i, &line) in lines.iter().enumerate() {
        if line.violation(result) <= epsilon { continue; }
        let dot = line.point.dot(line.direction);
        let discriminant = dot * dot + speed * speed - line.point.length_squared();
        if discriminant < 0.0 { return (result, i); }
        let span = discriminant.sqrt();
        let (mut low, mut high) = (-dot - span, -dot + span);
        for &prior in &lines[..i] {
            let det = line.direction.perp_dot(prior.direction);
            let numerator = prior.direction.perp_dot(line.point - prior.point);
            if det > epsilon { high = high.min(numerator / det); }
            else if det < -epsilon { low = low.max(numerator / det); }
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
