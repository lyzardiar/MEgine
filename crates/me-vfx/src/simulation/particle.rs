use super::{Motion, ParticleMotionSample2D, ParticleQuad2D, quantize_ticks};
use crate::{ParticleRingBuffer2D, ParticleShape, ParticleSimulationSpace, ParticleSystem2D, sampling::sample_birth};
use me_base::{Mat4, Vec2, Vec3};

#[derive(Clone, Copy)]
pub(super) struct Plane2D {
    pub(super) origin: Vec3,
    basis: [Vec3; 2],
}

impl Plane2D {
    pub(super) fn from_matrix(matrix: Mat4) -> Option<Self> {
        if !matrix.is_finite() || matrix.x_axis.w != 0.0 || matrix.y_axis.w != 0.0 || matrix.z_axis.w != 0.0 || matrix.w_axis.w != 1.0 { return None; }
        let [x, y] = [matrix.x_axis.truncate().as_dvec3(), matrix.y_axis.truncate().as_dvec3()];
        let det = x.x * y.y - x.y * y.x;
        if x.z.abs() > 1e-5 * x.x.hypot(x.y) || y.z.abs() > 1e-5 * y.x.hypot(y.y) || !det.is_finite() || det.abs() <= 1e-12 { return None; }
        let basis = [Vec3::new(x.x as f32, x.y as f32, 0.0), Vec3::new(y.x as f32, y.y as f32, 0.0)];
        Some(Self { origin: matrix.w_axis.truncate(), basis })
    }

    fn vector(self, vector: Vec3) -> Vec3 { self.basis[0] * vector.x + self.basis[1] * vector.y }
    pub(super) fn matrix(self) -> Mat4 {
        Mat4::from_cols(self.basis[0].extend(0.0), self.basis[1].extend(0.0), Vec3::Z.extend(0.0), self.origin.extend(1.0))
    }

    fn point(self, point: Vec3) -> Vec3 {
        let world = self.origin + self.vector(point);
        if point.z == 0.0 { world } else { world.with_z(world.z + point.z) }
    }

    pub(super) fn inverse_point(self, world: Vec3) -> Vec3 {
        self.inverse_vector((world.truncate().as_dvec2() - self.origin.truncate().as_dvec2()).to_array()).extend(world.z - self.origin.z)
    }

    fn inverse_vector(self, [u, v]: [f64; 2]) -> Vec2 {
        let [x, y] = self.basis.map(|axis| axis.truncate().as_dvec2());
        let det = x.x * y.y - x.y * y.x;
        Vec2::new(((u * y.y - v * y.x) / det) as f32, ((x.x * v - x.y * u) / det) as f32)
    }
}

pub(super) struct Particle {
    pub(super) ordinal: u64,
    pub(super) age: u64,
    pub(super) life: u64,
    pub(super) start_offset: u8,
    pub(super) size: f32,
    pub(super) position: Vec3,
    pub(super) velocity: Vec3,
    pub(super) acceleration: Vec3,
    birth_basis: Option<[Vec3; 2]>,
    loop_bounds: Option<[u64; 2]>,
}

pub(super) enum AgeProgress { Advance, Frozen, Expired }

impl Particle {
    pub(super) fn perturb(&mut self, noise: crate::ParticleNoise2D, dt: f32) {
        let delta = noise.acceleration(self.position.truncate()) * dt;
        self.velocity.x += delta.x;
        self.velocity.y += delta.y;
    }

    pub(super) fn new(config: &ParticleSystem2D, plane: Plane2D, seed: u32, ordinal: u64, fixed_dt: f64) -> Self {
        Self::at_birth(config, plane, seed, ordinal, fixed_dt, None)
    }

    /// Resolve batches whose finite-state admission is independent of the sampled ordinal.
    pub(super) fn uniform_birth_finiteness(config: &ParticleSystem2D, plane: Plane2D, fixed_dt: f64) -> Option<bool> {
        // Validated ordinary births use coefficients bounded by 1024. Leave room for both
        // basis products and the origin through all single-precision additions.
        if [plane.origin, plane.basis[0], plane.basis[1]].into_iter().all(|v| v.abs().max_element() <= f32::MAX / 4096.0) {
            return Some(true);
        }
        let fixed_position = match config.shape {
            ParticleShape::Point => true,
            ParticleShape::Box { half_extents } => half_extents == [0.0; 2],
            ParticleShape::Disk { radius, .. } => radius == 0.0,
        };
        let fixed_speed = config.start_speed[0] == config.start_speed[1];
        let fixed_direction = config.direction_degrees[0] == config.direction_degrees[1] || config.start_speed[1] == 0.0;
        let fixed_size = config.start_size[0] == config.start_size[1];
        if fixed_position && fixed_speed && fixed_direction && fixed_size {
            return Some(Self::new(config, plane, 0, 0, fixed_dt).is_finite(config, plane));
        }
        let acceleration = Vec3::new(config.acceleration[0], config.acceleration[1], 0.0);
        if config.simulation_space == ParticleSimulationSpace::World && !plane.vector(acceleration).is_finite() { return Some(false); }
        None
    }

    pub(super) fn at_birth(config: &ParticleSystem2D, plane: Plane2D, seed: u32, ordinal: u64, fixed_dt: f64, event: Option<Vec3>) -> Self {
        let sample = sample_birth(config, seed, ordinal);
        let acceleration = Vec3::new(config.acceleration[0], config.acceleration[1], 0.0);
        let (position, velocity, acceleration, birth_basis) = if matches!(config.simulation_space, ParticleSimulationSpace::World) {
            (event.map_or_else(|| plane.point(sample.position), |origin| origin + plane.vector(sample.position)), plane.vector(sample.velocity), plane.vector(acceleration), Some(plane.basis))
        } else {
            (event.map_or(sample.position, |origin| plane.inverse_point(origin + plane.vector(sample.position))), sample.velocity, acceleration, None)
        };
        let life = quantize_ticks(sample.lifetime, fixed_dt).max(1);
        let loop_bounds = match config.ring_buffer {
            ParticleRingBuffer2D::LoopUntilReplaced { start, end } => {
                let ticks = |fraction| (f64::from(fraction) * life as f64).round() as u64;
                let lower = ticks(start).min(life - 1);
                Some([lower, ticks(end).clamp(lower + 1, life)])
            }
            _ => None,
        };
        Self {
            ordinal,
            age: 0,
            life,
            start_offset: config.flipbook.sample_start_offset(seed, ordinal),
            size: sample.size,
            position,
            velocity,
            acceleration,
            birth_basis,
            loop_bounds,
        }
    }

    pub(super) fn advance_age(&mut self, mode: ParticleRingBuffer2D) -> AgeProgress {
        self.age = (self.age + 1).min(self.life);
        self.wrap_age();
        if self.age < self.life { AgeProgress::Advance }
        else if matches!(mode, ParticleRingBuffer2D::PauseUntilReplaced) { AgeProgress::Frozen }
        else { AgeProgress::Expired }
    }

    pub(super) fn wrap_age(&mut self) {
        if let Some([lower, upper]) = self.loop_bounds && self.age >= upper {
            self.age = lower + (self.age - upper) % (upper - lower);
        }
    }

    fn normalized_age(&self) -> f32 { self.age as f32 / self.life as f32 }

    pub(super) fn center(&self, plane: Plane2D) -> Vec3 {
        if self.birth_basis.is_some() { self.position } else { plane.point(self.position) }
    }

    fn geometry(&self, config: &ParticleSystem2D, plane: Plane2D) -> (Vec3, [Vec3; 2], f32) {
        let size = self.size * config.sample_size_curve(self.normalized_age());
        let (center, basis) = self.birth_basis.map_or_else(|| (plane.point(self.position), plane.basis), |basis| (self.position, basis));
        (center, basis.map(|axis| axis * size), size)
    }

    pub(super) fn motion_sample(&self, config: &ParticleSystem2D, plane: Plane2D) -> ParticleMotionSample2D {
        let (center, [edge_x, edge_y], _) = self.geometry(config, plane);
        let narrow = edge_x.x.hypot(edge_x.y).min(edge_y.x.hypot(edge_y.y));
        let radius = 0.5 * config.collision.radius_scale * narrow;
        let velocity = if self.birth_basis.is_some() { self.velocity } else { plane.vector(self.velocity) };
        ParticleMotionSample2D { ordinal: self.ordinal, age_ticks: self.age, life_ticks: self.life, center, velocity, radius }
    }

    pub(super) fn apply_world_motion(&mut self, motion: &Motion, plane: Plane2D) {
        if self.birth_basis.is_some() {
            self.position = motion.center.extend(self.position.z);
            self.velocity = motion.velocity.extend(self.velocity.z);
        } else {
            self.position = plane.inverse_vector((motion.center.as_dvec2() - plane.origin.truncate().as_dvec2()).to_array()).extend(self.position.z);
            self.velocity = plane.inverse_vector(motion.velocity.as_dvec2().to_array()).extend(0.0);
        }
    }

    /// Fast hot-loop finiteness check without curve evaluation or plane projection.
    #[inline]
    pub(super) fn is_finite_state(&self, plane: Plane2D) -> bool {
        let state_ok = self.position.is_finite()
            && self.velocity.is_finite()
            && self.acceleration.is_finite()
            && self.size.is_finite()
            && self.life > 0
            && self.age <= self.life;
        if !state_ok {
            return false;
        }
        if self.birth_basis.is_none() {
            return plane.point(self.position).is_finite()
                && (plane.basis[0] * self.size).is_finite()
                && (plane.basis[1] * self.size).is_finite();
        }
        true
    }

    pub(super) fn is_finite(&self, config: &ParticleSystem2D, plane: Plane2D) -> bool {
        let (center, [edge_x, edge_y], _) = self.geometry(config, plane);
        center.is_finite() && edge_x.is_finite() && edge_y.is_finite() && self.velocity.is_finite() && self.acceleration.is_finite()
    }

    pub(super) fn color(&self, config: &ParticleSystem2D) -> [f32; 4] {
        let gradient = config.sample_color_gradient(self.normalized_age());
        std::array::from_fn(|i| config.start_color[i] * gradient[i])
    }

    pub(super) fn quad(&self, config: &ParticleSystem2D, plane: Plane2D, fixed_dt: f64) -> Option<ParticleQuad2D> {
        let (center, [edge_x, edge_y], size) = self.geometry(config, plane);
        let color = self.color(config);
        (size > 0.0 && color[3] > 0.0 && center.is_finite() && edge_x.is_finite() && edge_y.is_finite()).then(|| ParticleQuad2D {
            ordinal: self.ordinal, center, edge_x, edge_y, color,
            frame_index: config.flipbook.frame_index(self.start_offset, self.age.min(self.life - 1), self.life, fixed_dt),
        })
    }
}
