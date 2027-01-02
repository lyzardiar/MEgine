//! Pure-Rust XPBD solver for cloth and tetrahedral soft bodies.

use crate::{ColliderPrimitive3D, ColliderPrimitiveShape3D};
use me_base::{CookedVertex, Mat3, Mat4, Quat, Vec3};

const MAX_PARTICLE_SPEED: f32 = 100.0;

/// Two-particle XPBD distance (stretch or bending) constraint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XpbdDistanceConstraint {
    pub a: u32,
    pub b: u32,
    pub rest_len: f32,
    pub compliance: f32,
}

/// Four-particle XPBD signed-volume constraint for tetrahedral soft bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XpbdVolumeConstraint {
    pub i0: u32,
    pub i1: u32,
    pub i2: u32,
    pub i3: u32,
    pub rest_volume: f32,
    pub compliance: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum PreparedCollider3D {
    Ball {
        center: Vec3,
        r_eff: f32,
        r_eff_sq: f32,
    },
    Cuboid {
        position: Vec3,
        rotation: Quat,
        inv_rot: Quat,
        half_extents: Vec3,
        aabb_min: Vec3,
        aabb_max: Vec3,
    },
    Capsule {
        position: Vec3,
        rotation: Quat,
        inv_rot: Quat,
        half_axis: Vec3,
        inv_axis_len_sq: f32,
        r_eff: f32,
        r_eff_sq: f32,
        aabb_min: Vec3,
        aabb_max: Vec3,
    },
}

impl PreparedCollider3D {
    fn from_primitive(col: &ColliderPrimitive3D, margin: f32) -> Self {
        let margin = margin.max(0.0);
        let (half_axis, radius) = match col.shape {
            ColliderPrimitiveShape3D::Ball { radius } => {
                let r_eff = radius.max(0.0) + margin;
                return Self::Ball {
                    center: col.position,
                    r_eff,
                    r_eff_sq: if r_eff > 0.0 { r_eff * r_eff } else { 0.0 },
                };
            }
            ColliderPrimitiveShape3D::Cuboid { half_extents } => {
                let inv_rot = col.rotation.inverse();
                let m = Mat3::from_quat(col.rotation);
                let he = Vec3::from_array(half_extents.map(|v| v.max(0.0))) + Vec3::splat(margin);
                let world_he = Vec3::new(
                    m.x_axis.x.abs() * he.x + m.y_axis.x.abs() * he.y + m.z_axis.x.abs() * he.z,
                    m.x_axis.y.abs() * he.x + m.y_axis.y.abs() * he.y + m.z_axis.y.abs() * he.z,
                    m.x_axis.z.abs() * he.x + m.y_axis.z.abs() * he.y + m.z_axis.z.abs() * he.z,
                );
                return Self::Cuboid {
                    position: col.position,
                    rotation: col.rotation,
                    inv_rot,
                    half_extents: he,
                    aabb_min: col.position - world_he,
                    aabb_max: col.position + world_he,
                };
            }
            ColliderPrimitiveShape3D::CapsuleX { half_height, radius } => (Vec3::X * half_height.max(0.0), radius),
            ColliderPrimitiveShape3D::CapsuleY { half_height, radius } => (Vec3::Y * half_height.max(0.0), radius),
            ColliderPrimitiveShape3D::CapsuleZ { half_height, radius } => (Vec3::Z * half_height.max(0.0), radius),
        };
        let r_eff = radius.max(0.0) + margin;
        let axis_len_sq = half_axis.length_squared();
        let inv_axis_len_sq = if axis_len_sq > 1e-8 { axis_len_sq.recip() } else { 0.0 };
        let half_extents = (col.rotation * half_axis).abs() + Vec3::splat(r_eff);
        Self::Capsule {
            position: col.position,
            rotation: col.rotation,
            inv_rot: col.rotation.inverse(),
            half_axis,
            inv_axis_len_sq,
            r_eff,
            r_eff_sq: if r_eff > 0.0 { r_eff * r_eff } else { 0.0 },
            aabb_min: col.position - half_extents,
            aabb_max: col.position + half_extents,
        }
    }

    #[inline]
    fn aabb(&self) -> (Vec3, Vec3) {
        match *self {
            Self::Ball { center, r_eff, .. } => {
                let ext = Vec3::splat(r_eff);
                (center - ext, center + ext)
            }
            Self::Cuboid { aabb_min, aabb_max, .. } | Self::Capsule { aabb_min, aabb_max, .. } => {
                (aabb_min, aabb_max)
            }
        }
    }
}

/// Simulation state shared by [`crate::ClothRuntime3D`] and [`crate::SoftBodyRuntime3D`].
#[derive(Clone, Debug, Default)]
pub struct XpbdBodyState {
    pub rest_local: Vec<Vec3>,
    pub positions: Vec<Vec3>,
    pub prev_positions: Vec<Vec3>,
    pub velocities: Vec<Vec3>,
    pub inv_masses: Vec<f32>,
    pub uvs: Vec<[f32; 2]>,
    pub surface_indices: Vec<u32>,
    pub distance_constraints: Vec<XpbdDistanceConstraint>,
    pub bend_constraints: Vec<XpbdDistanceConstraint>,
    pub volume_constraints: Vec<XpbdVolumeConstraint>,
    pub last_world_matrix: Mat4,
    pub elapsed: f32,
    pub config_hash: u64,
    pub(crate) aero_forces: Vec<Vec3>,
    pub(crate) hit_normals: Vec<Option<Vec3>>,
    pub(crate) prepared_colliders: Vec<PreparedCollider3D>,
    pub(crate) active_colliders: Vec<usize>,
}

/// Per-step parameters passed into [`step_xpbd`].
#[derive(Clone, Copy, Debug)]
pub struct XpbdStepParams {
    pub substeps: u32,
    pub damping: f32,
    pub gravity_scale: f32,
    pub wind_velocity: Vec3,
    pub wind_turbulence: f32,
    pub friction: f32,
    pub restitution: f32,
    pub collision_margin: f32,
    pub ground_plane_y: Option<f32>,
    pub is_cloth: bool,
}

impl XpbdBodyState {
    /// Distribute a world-space impulse across all free (non-pinned) particles.
    pub fn add_impulse(&mut self, impulse: Vec3) {
        if !impulse.is_finite() || impulse == Vec3::ZERO {
            return;
        }
        let mut total_mass = 0.0f32;
        for &inv_m in &self.inv_masses {
            if inv_m > 0.0 {
                total_mass += 1.0 / inv_m;
            }
        }
        if total_mass <= 1e-6 {
            return;
        }
        let dv = impulse / total_mass;
        for (vel, &inv_m) in self.velocities.iter_mut().zip(&self.inv_masses) {
            if inv_m > 0.0 {
                let next = *vel + dv;
                if next.is_finite() {
                    *vel = clamp_speed(next);
                }
            }
        }
    }

    /// Center of mass across all particles.
    pub fn center_of_mass(&self) -> Vec3 {
        if self.positions.is_empty() {
            return Vec3::ZERO;
        }
        let mut sum = Vec3::ZERO;
        let mut w_sum = 0.0f32;
        for (&p, &inv_m) in self.positions.iter().zip(&self.inv_masses) {
            let m = if inv_m > 0.0 { 1.0 / inv_m } else { 1.0 };
            sum += p * m;
            w_sum += m;
        }
        if w_sum > 1e-6 { sum / w_sum } else { Vec3::ZERO }
    }

    /// Total signed volume across all volume constraints.
    pub fn total_signed_volume(&self) -> f32 {
        let n = self.positions.len();
        self.volume_constraints.iter().filter_map(|c| {
            let (i0, i1, i2, i3) = (c.i0 as usize, c.i1 as usize, c.i2 as usize, c.i3 as usize);
            (i0 < n && i1 < n && i2 < n && i3 < n).then(|| tet_signed_volume(
                self.positions[i0], self.positions[i1], self.positions[i2], self.positions[i3],
            ))
        }).sum()
    }

    /// Total rest signed volume across all volume constraints.
    pub fn total_rest_volume(&self) -> f32 {
        self.volume_constraints.iter().map(|c| c.rest_volume).sum()
    }

    /// Build GPU-ready [`CookedVertex`] array with smooth area-weighted normals and orthonormal tangents.
    pub fn build_cooked_vertices(&self) -> Vec<CookedVertex> {
        build_cooked_vertices_from(&self.positions, &self.uvs, &self.surface_indices)
    }
}

/// Build smooth area-weighted vertex normals and orthonormal tangents from raw arrays.
pub fn build_cooked_vertices_from(
    positions: &[Vec3],
    uvs: &[[f32; 2]],
    indices: &[u32],
) -> Vec<CookedVertex> {
    let n = positions.len();
    let mut normals = vec![Vec3::ZERO; n];
    let mut tangents = vec![Vec3::ZERO; n];

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= n || i1 >= n || i2 >= n { continue; }
        let (p0, p1, p2) = (positions[i0], positions[i1], positions[i2]);
        let (e1, e2) = (p1 - p0, p2 - p0);
        let face_n = e1.cross(e2);
        if face_n.is_finite() {
            normals[i0] += face_n; normals[i1] += face_n; normals[i2] += face_n;
        }
        let uv0 = uvs.get(i0).copied().unwrap_or([0.0, 0.0]);
        let uv1 = uvs.get(i1).copied().unwrap_or([0.0, 0.0]);
        let uv2 = uvs.get(i2).copied().unwrap_or([0.0, 0.0]);
        let (du1, dv1, du2, dv2) = (uv1[0] - uv0[0], uv1[1] - uv0[1], uv2[0] - uv0[0], uv2[1] - uv0[1]);
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() > 1e-6 {
            let t = (e1 * dv2 - e2 * dv1) * det.recip();
            if t.is_finite() {
                tangents[i0] += t; tangents[i1] += t; tangents[i2] += t;
            }
        }
    }

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let pos = positions[i];
        let raw_n = normals[i];
        let normal = if raw_n.length_squared() > 1e-12 && raw_n.is_finite() {
            raw_n.normalize()
        } else {
            Vec3::Y
        };
        let raw_t = tangents[i];
        let ortho = raw_t - normal * raw_t.dot(normal);
        let tangent = if ortho.length_squared() > 1e-12 && ortho.is_finite() {
            ortho.normalize()
        } else {
            fallback_tangent(normal)
        };
        let uv = uvs.get(i).copied().unwrap_or([0.0, 0.0]);
        out.push(CookedVertex {
            position: pos.to_array(),
            normal: normal.to_array(),
            uv,
            tangent: [tangent.x, tangent.y, tangent.z, 1.0],
        });
    }
    out
}

/// Signed volume of tetrahedron `(p0, p1, p2, p3)`.
#[inline]
pub fn tet_signed_volume(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3) -> f32 {
    ((p1 - p0).cross(p2 - p0)).dot(p3 - p0) / 6.0
}

/// Advance an XPBD cloth or soft body by `dt` seconds with substeps, wind, constraints, and collisions.
pub fn step_xpbd<F>(
    state: &mut XpbdBodyState,
    params: &XpbdStepParams,
    world_mat: Mat4,
    gravity: Vec3,
    colliders: &[ColliderPrimitive3D],
    terrain_height_fn: F,
    dt: f32,
) where
    F: Fn(f32, f32) -> Option<f32>,
{
    let n = state.positions.len();
    if n == 0 || !dt.is_finite() || dt <= 0.0 {
        return;
    }
    let substeps = params.substeps.clamp(1, 32);
    let h = dt / substeps as f32;
    let damping = params.damping.clamp(0.0, 1.0);
    let damp_factor = (1.0 - damping).powf(h * 60.0).clamp(0.0, 1.0);
    let margin = params.collision_margin.max(0.0);
    let friction = params.friction.clamp(0.0, 1.0);
    let restitution = params.restitution.clamp(0.0, 1.0);
    let eff_gravity = if gravity.is_finite() { gravity * params.gravity_scale } else { Vec3::ZERO };
    let prev_world = state.last_world_matrix;

    if params.is_cloth {
        state.aero_forces.resize(n, Vec3::ZERO);
    }
    state.hit_normals.resize(n, None);
    state.prepared_colliders.clear();
    state.prepared_colliders.extend(colliders.iter().map(|c| PreparedCollider3D::from_primitive(c, margin)));
    state.active_colliders.clear();
    let mut q_min = Vec3::splat(f32::INFINITY);
    let mut q_max = Vec3::splat(f32::NEG_INFINITY);
    if !state.prepared_colliders.is_empty() {
        let mut body_min = Vec3::splat(f32::INFINITY);
        let mut body_max = Vec3::splat(f32::NEG_INFINITY);
        let mut max_speed = 0.0f32;
        let mut any_free = false;
        for i in 0..n {
            let p = state.positions[i];
            if p.is_finite() {
                body_min = body_min.min(p);
                body_max = body_max.max(p);
            }
            if state.inv_masses[i] > 0.0 {
                any_free = true;
                let s = state.velocities[i].length();
                if s.is_finite() {
                    max_speed = max_speed.max(s);
                }
            } else {
                let prev_target = prev_world.transform_point3(state.rest_local[i]);
                if prev_target.is_finite() {
                    body_min = body_min.min(prev_target);
                    body_max = body_max.max(prev_target);
                }
                let target = world_mat.transform_point3(state.rest_local[i]);
                if target.is_finite() {
                    body_min = body_min.min(target);
                    body_max = body_max.max(target);
                }
            }
        }
        if any_free && body_min.is_finite() && body_max.is_finite() {
            let has_wind = params.is_cloth && (params.wind_velocity != Vec3::ZERO || params.wind_turbulence > 0.0);
            let grav_disp = eff_gravity.length() * dt * dt;
            let disp = if has_wind {
                MAX_PARTICLE_SPEED * dt
            } else {
                (max_speed * dt + grav_disp).min(MAX_PARTICLE_SPEED * dt)
            };
            let pad = Vec3::splat(disp + margin + 0.5);
            q_min = body_min - pad;
            q_max = body_max + pad;
            for (ci, col) in state.prepared_colliders.iter().enumerate() {
                let (c_min, c_max) = col.aabb();
                if aabb_overlaps(q_min, q_max, c_min, c_max) {
                    state.active_colliders.push(ci);
                }
            }
        }
    }

    let mut aero_forces = std::mem::take(&mut state.aero_forces);
    let mut hit_normals = std::mem::take(&mut state.hit_normals);
    let prepared_colliders = std::mem::take(&mut state.prepared_colliders);
    let mut active_colliders = std::mem::take(&mut state.active_colliders);

    for step in 0..substeps {
        let t = (step + 1) as f32 / substeps as f32;
        state.elapsed += h;

        if params.is_cloth && (params.wind_velocity != Vec3::ZERO || params.wind_turbulence > 0.0) {
            aero_forces.fill(Vec3::ZERO);
            accumulate_cloth_wind(
                &state.positions,
                &state.velocities,
                &state.surface_indices,
                params.wind_velocity,
                params.wind_turbulence,
                state.elapsed,
                &mut aero_forces,
            );
        }

        // Integrate free particles and interpolate pinned particles smoothly.
        for i in 0..n {
            state.prev_positions[i] = state.positions[i];
            let inv_m = state.inv_masses[i];
            if inv_m <= 0.0 {
                let p0 = prev_world.transform_point3(state.rest_local[i]);
                let p1 = world_mat.transform_point3(state.rest_local[i]);
                state.positions[i] = p0.lerp(p1, t);
                state.velocities[i] = (state.positions[i] - state.prev_positions[i]) / h;
            } else {
                let extra = if params.is_cloth { aero_forces[i] * inv_m } else { Vec3::ZERO };
                let mut v = state.velocities[i] + (eff_gravity + extra) * h;
                v *= damp_factor;
                v = clamp_speed(v);
                state.velocities[i] = v;
                let p = state.positions[i] + v * h;
                if p.is_finite() {
                    state.positions[i] = p;
                }
            }
        }

        // Project distance, bending, and volume constraints.
        for c in &state.distance_constraints {
            solve_distance_constraint(&mut state.positions, &state.inv_masses, c, h);
        }
        for c in &state.bend_constraints {
            solve_distance_constraint(&mut state.positions, &state.inv_masses, c, h);
        }
        for c in &state.volume_constraints {
            solve_volume_constraint(&mut state.positions, &state.inv_masses, c, h);
        }

        // Project terrain and ground plane before broadphase validation so popped particles still hit colliders above them.
        let mut sub_min = Vec3::splat(f32::INFINITY);
        let mut sub_max = Vec3::splat(f32::NEG_INFINITY);
        for i in 0..n {
            hit_normals[i] = None;
            if state.inv_masses[i] <= 0.0 {
                continue;
            }
            let prev = state.prev_positions[i];
            let mut p = state.positions[i];
            if !p.is_finite() {
                continue;
            }
            let mut ground_hit = false;
            if let Some(ty) = terrain_height_fn(p.x, p.z)
                && ty.is_finite()
                && p.y < ty + margin
            {
                let pushed = Vec3::new(p.x, ty + margin, p.z);
                apply_friction(&mut p, prev, pushed, Vec3::Y, friction);
                ground_hit = true;
            }
            if let Some(gy) = params.ground_plane_y
                && gy.is_finite()
                && p.y < gy + margin
            {
                let pushed = Vec3::new(p.x, gy + margin, p.z);
                apply_friction(&mut p, prev, pushed, Vec3::Y, friction);
                ground_hit = true;
            }
            if p.is_finite() {
                state.positions[i] = p;
                if ground_hit {
                    hit_normals[i] = Some(Vec3::Y);
                }
                sub_min = sub_min.min(p);
                sub_max = sub_max.max(p);
            }
        }

        if !prepared_colliders.is_empty() && sub_min.is_finite() && sub_max.is_finite() {
            let outside = !q_min.is_finite()
                || !q_max.is_finite()
                || !aabb_contains(sub_min, q_min, q_max)
                || !aabb_contains(sub_max, q_min, q_max);
            if outside {
                let grow = Vec3::splat(margin + 0.5);
                q_min = if q_min.is_finite() { q_min.min(sub_min - grow) } else { sub_min - grow };
                q_max = if q_max.is_finite() { q_max.max(sub_max + grow) } else { sub_max + grow };
                active_colliders.clear();
                for (ci, col) in prepared_colliders.iter().enumerate() {
                    let (c_min, c_max) = col.aabb();
                    if aabb_overlaps(q_min, q_max, c_min, c_max) {
                        active_colliders.push(ci);
                    }
                }
            }
        }

        // Collide particles with analytic primitives, re-enforcing terrain/ground if a primitive pushed downward.
        if !active_colliders.is_empty() {
            for i in 0..n {
                if state.inv_masses[i] <= 0.0 {
                    continue;
                }
                let prev = state.prev_positions[i];
                let mut p = state.positions[i];
                let mut normal_sum = hit_normals[i].unwrap_or(Vec3::ZERO);
                let mut last_normal = hit_normals[i];
                let mut hit_primitive = false;

                for &ci in &active_colliders {
                    let col = &prepared_colliders[ci];
                    if let Some((pushed, normal)) = project_primitive(p, col) {
                        apply_friction(&mut p, prev, pushed, normal, friction);
                        normal_sum += normal;
                        last_normal = Some(normal);
                        hit_primitive = true;
                    }
                }
                if hit_primitive {
                    if let Some(ty) = terrain_height_fn(p.x, p.z)
                        && ty.is_finite()
                        && p.y < ty + margin
                    {
                        let pushed = Vec3::new(p.x, ty + margin, p.z);
                        apply_friction(&mut p, prev, pushed, Vec3::Y, friction);
                        normal_sum += Vec3::Y;
                        last_normal = Some(Vec3::Y);
                    }
                    if let Some(gy) = params.ground_plane_y
                        && gy.is_finite()
                        && p.y < gy + margin
                    {
                        let pushed = Vec3::new(p.x, gy + margin, p.z);
                        apply_friction(&mut p, prev, pushed, Vec3::Y, friction);
                        normal_sum += Vec3::Y;
                        last_normal = Some(Vec3::Y);
                    }
                }
                if p.is_finite() {
                    state.positions[i] = p;
                    hit_normals[i] = if let Some(fallback) = last_normal {
                        if normal_sum.length_squared() > 1e-12 && normal_sum.is_finite() {
                            Some(normal_sum.normalize())
                        } else {
                            Some(fallback)
                        }
                    } else {
                        None
                    };
                }
            }
        }

        // Update velocities from constrained positions with restitution bounce.
        for i in 0..n {
            if state.inv_masses[i] <= 0.0 {
                continue;
            }
            let prev_v = state.velocities[i];
            let mut v = (state.positions[i] - state.prev_positions[i]) / h;
            if let Some(normal) = hit_normals[i]
                && restitution > 0.0
            {
                let vn_prev = prev_v.dot(normal);
                if vn_prev < -0.5 {
                    let vn_now = v.dot(normal);
                    let target_vn = (-vn_prev * restitution).max(vn_now);
                    v += normal * (target_vn - vn_now);
                }
            }
            state.velocities[i] = if v.is_finite() { clamp_speed(v) } else { Vec3::ZERO };
        }
    }

    state.aero_forces = aero_forces;
    state.hit_normals = hit_normals;
    state.prepared_colliders = prepared_colliders;
    state.active_colliders = active_colliders;
    state.last_world_matrix = world_mat;
}

fn solve_distance_constraint(
    positions: &mut [Vec3],
    inv_masses: &[f32],
    c: &XpbdDistanceConstraint,
    h: f32,
) {
    let (a, b) = (c.a as usize, c.b as usize);
    let n = positions.len().min(inv_masses.len());
    if a >= n || b >= n {
        return;
    }
    let w1 = inv_masses[a];
    let w2 = inv_masses[b];
    let w_sum = w1 + w2;
    if w_sum <= 1e-8 {
        return;
    }
    let delta = positions[b] - positions[a];
    let len = delta.length();
    if !len.is_finite() || len < 1e-6 {
        return;
    }
    let alpha = c.compliance.max(0.0) / (h * h);
    let err = len - c.rest_len;
    let lambda = -err / (w_sum + alpha);
    let corr = (delta / len) * lambda;
    if !corr.is_finite() {
        return;
    }
    if w1 > 0.0 {
        positions[a] -= corr * w1;
    }
    if w2 > 0.0 {
        positions[b] += corr * w2;
    }
}

fn solve_volume_constraint(
    positions: &mut [Vec3],
    inv_masses: &[f32],
    c: &XpbdVolumeConstraint,
    h: f32,
) {
    let (i0, i1, i2, i3) = (c.i0 as usize, c.i1 as usize, c.i2 as usize, c.i3 as usize);
    let n = positions.len().min(inv_masses.len());
    if i0 >= n || i1 >= n || i2 >= n || i3 >= n {
        return;
    }
    let (w0, w1, w2, w3) = (inv_masses[i0], inv_masses[i1], inv_masses[i2], inv_masses[i3]);
    let (p0, p1, p2, p3) = (positions[i0], positions[i1], positions[i2], positions[i3]);
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let e3 = p3 - p0;
    let inv6 = 1.0 / 6.0;
    let g1 = e2.cross(e3) * inv6;
    let g2 = e3.cross(e1) * inv6;
    let g3 = e1.cross(e2) * inv6;
    let g0 = -(g1 + g2 + g3);
    let w_sum = w0 * g0.length_squared() + w1 * g1.length_squared()
        + w2 * g2.length_squared() + w3 * g3.length_squared();
    if !w_sum.is_finite() || w_sum < 1e-10 { return; }
    let lambda = -(g3.dot(e3) - c.rest_volume) / (w_sum + c.compliance.max(0.0) / (h * h));
    if !lambda.is_finite() { return; }
    if w0 > 0.0 { positions[i0] += g0 * (lambda * w0); }
    if w1 > 0.0 { positions[i1] += g1 * (lambda * w1); }
    if w2 > 0.0 { positions[i2] += g2 * (lambda * w2); }
    if w3 > 0.0 { positions[i3] += g3 * (lambda * w3); }
}

fn accumulate_cloth_wind(
    positions: &[Vec3],
    velocities: &[Vec3],
    indices: &[u32],
    wind_vel: Vec3,
    turbulence: f32,
    elapsed: f32,
    out_forces: &mut [Vec3],
) {
    let turb = turbulence.max(0.0);
    let n = positions.len().min(velocities.len()).min(out_forces.len());
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= n || i1 >= n || i2 >= n {
            continue;
        }
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        let center = (p0 + p1 + p2) * (1.0 / 3.0);
        let cross = (p1 - p0).cross(p2 - p0);
        let area2 = cross.length();
        if area2 < 1e-6 || !area2.is_finite() {
            continue;
        }
        let normal = cross / area2;
        let area = area2 * 0.5;
        let gust = if turb > 0.0 {
            let s1 = (elapsed * 2.3 + center.x * 1.7 + center.y * 0.9).sin();
            let s2 = (elapsed * 3.1 + center.z * 2.1 - center.x * 1.1).sin();
            let s3 = (elapsed * 1.9 + center.y * 2.5 + center.z * 1.3).sin();
            Vec3::new(s1, s2 * 0.35, s3) * turb
        } else {
            Vec3::ZERO
        };
        let avg_vel = (velocities[i0] + velocities[i1] + velocities[i2]) * (1.0 / 3.0);
        let rel = wind_vel + gust - avg_vel;
        let vn = rel.dot(normal);
        let force = normal * (vn * vn.abs() * area * 0.35) + rel * (area * 0.25);
        if force.is_finite() {
            let share = force * (1.0 / 3.0);
            out_forces[i0] += share;
            out_forces[i1] += share;
            out_forces[i2] += share;
        }
    }
}

#[inline]
fn aabb_overlaps(a_min: Vec3, a_max: Vec3, b_min: Vec3, b_max: Vec3) -> bool {
    a_min.x <= b_max.x && a_max.x >= b_min.x
        && a_min.y <= b_max.y && a_max.y >= b_min.y
        && a_min.z <= b_max.z && a_max.z >= b_min.z
}

#[inline]
fn aabb_contains(p: Vec3, min: Vec3, max: Vec3) -> bool {
    p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y && p.z >= min.z && p.z <= max.z
}

#[inline]
fn project_primitive(p: Vec3, col: &PreparedCollider3D) -> Option<(Vec3, Vec3)> {
    match *col {
        PreparedCollider3D::Ball { center, r_eff, r_eff_sq } => {
            let d = p - center;
            let dist_sq = d.length_squared();
            if dist_sq < r_eff_sq {
                let n = if dist_sq > 1e-12 { d / dist_sq.sqrt() } else { Vec3::Y };
                return Some((center + n * r_eff, n));
            }
            None
        }
        PreparedCollider3D::Cuboid {
            position,
            rotation,
            inv_rot,
            half_extents: he,
            aabb_min,
            aabb_max,
        } => {
            if !aabb_contains(p, aabb_min, aabb_max) {
                return None;
            }
            let local = inv_rot * (p - position);
            if local.x.abs() < he.x && local.y.abs() < he.y && local.z.abs() < he.z {
                let dx = he.x - local.x.abs();
                let dy = he.y - local.y.abs();
                let dz = he.z - local.z.abs();
                let (pushed_local, normal_local) = if dx <= dy && dx <= dz {
                    let s = if local.x >= 0.0 { 1.0 } else { -1.0 };
                    (Vec3::new(s * he.x, local.y, local.z), Vec3::new(s, 0.0, 0.0))
                } else if dy <= dz {
                    let s = if local.y >= 0.0 { 1.0 } else { -1.0 };
                    (Vec3::new(local.x, s * he.y, local.z), Vec3::new(0.0, s, 0.0))
                } else {
                    let s = if local.z >= 0.0 { 1.0 } else { -1.0 };
                    (Vec3::new(local.x, local.y, s * he.z), Vec3::new(0.0, 0.0, s))
                };
                return Some((position + rotation * pushed_local, rotation * normal_local));
            }
            None
        }
        PreparedCollider3D::Capsule {
            position,
            rotation,
            inv_rot,
            half_axis,
            inv_axis_len_sq,
            r_eff,
            r_eff_sq,
            aabb_min,
            aabb_max,
        } => {
            if !aabb_contains(p, aabb_min, aabb_max) {
                return None;
            }
            let local = inv_rot * (p - position);
            let closest = if inv_axis_len_sq > 0.0 {
                half_axis * (local.dot(half_axis) * inv_axis_len_sq).clamp(-1.0, 1.0)
            } else {
                Vec3::ZERO
            };
            let d = local - closest;
            let dist_sq = d.length_squared();
            if dist_sq < r_eff_sq {
                let n_local = if dist_sq > 1e-12 {
                    d / dist_sq.sqrt()
                } else if half_axis.y.abs() > 0.5 {
                    Vec3::X
                } else {
                    Vec3::Y
                };
                let pushed = position + rotation * (closest + n_local * r_eff);
                let normal = (rotation * n_local).normalize_or_zero();
                return Some((pushed, if normal == Vec3::ZERO { Vec3::Y } else { normal }));
            }
            None
        }
    }
}

fn apply_friction(p: &mut Vec3, prev: Vec3, pushed: Vec3, normal: Vec3, friction: f32) {
    let penetration = (pushed - *p).dot(normal).max(0.0);
    if friction > 0.0 && penetration > 0.0 {
        let disp = *p - prev;
        let disp_t = disp - normal * disp.dot(normal);
        let t_len = disp_t.length();
        if t_len > 1e-6 {
            let max_slide = friction * penetration;
            let reduce = t_len.min(max_slide);
            *p = pushed - disp_t * (reduce / t_len);
            return;
        }
    }
    *p = pushed;
}

#[inline]
fn clamp_speed(v: Vec3) -> Vec3 {
    let len_sq = v.length_squared();
    if !len_sq.is_finite() {
        return Vec3::ZERO;
    }
    if len_sq > MAX_PARTICLE_SPEED * MAX_PARTICLE_SPEED {
        v * (MAX_PARTICLE_SPEED / len_sq.sqrt())
    } else {
        v
    }
}

#[inline]
fn fallback_tangent(normal: Vec3) -> Vec3 {
    let ref_axis = if normal.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    normal.cross(ref_axis).normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColliderPrimitiveShape3D;
    use me_ecs::Entity;

    #[test]
    fn ground_plane_popout_beyond_initial_pad_still_collides_with_collider_above() {
        let mut state = XpbdBodyState {
            rest_local: vec![Vec3::ZERO],
            positions: vec![Vec3::new(0.25, -10.0, 0.0)],
            prev_positions: vec![Vec3::new(0.25, -10.0, 0.0)],
            velocities: vec![Vec3::ZERO],
            inv_masses: vec![1.0],
            last_world_matrix: Mat4::IDENTITY,
            ..Default::default()
        };
        let params = XpbdStepParams {
            substeps: 1,
            damping: 0.0,
            gravity_scale: 0.0,
            wind_velocity: Vec3::ZERO,
            wind_turbulence: 0.0,
            friction: 0.0,
            restitution: 0.0,
            collision_margin: 0.05,
            ground_plane_y: Some(0.0),
            is_cloth: false,
        };
        let ball = ColliderPrimitive3D {
            entity: Entity::PLACEHOLDER,
            position: Vec3::new(0.0, 0.05, 0.0),
            rotation: Quat::IDENTITY,
            shape: ColliderPrimitiveShape3D::Ball { radius: 0.5 },
        };
        step_xpbd(&mut state, &params, Mat4::IDENTITY, Vec3::ZERO, &[ball], |_, _| None, 1.0 / 60.0);
        // Popped from y = -10.0 to y = 0.05, which sits inside the ball (r_eff = 0.55) at (0, 0.05, 0).
        let dist = state.positions[0].distance(ball.position);
        assert!(dist >= 0.549, "particle must be pushed out of ball above ground plane, got dist={dist}, pos={:?}", state.positions[0]);
        assert!(state.positions[0].x > 0.5, "particle must be pushed sideways out of ball, got {:?}", state.positions[0]);
    }
}
