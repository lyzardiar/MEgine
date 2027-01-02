//! Pure-Rust raycast vehicle solver and ECS integration.

use crate::components2d::finite_or;
use crate::vehicle3d::{Vehicle3D, VehicleRuntime3D, WheelConfig3D, WheelState3D};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, Name, ParentEntity, Resource, World, bevy_ecs};
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

const MAX_STACK_WHEELS: usize = 16;

/// Copy-only sanitized wheel configuration (avoids cloning wheel name Strings per step).
#[derive(Clone, Copy)]
struct SanitizedWheel3D {
    connection_point: [f32; 3],
    suspension_dir: [f32; 3],
    radius: f32,
    suspension_rest_length: f32,
    suspension_stiffness: f32,
    suspension_damping_compression: f32,
    suspension_damping_rebound: f32,
    max_suspension_force: f32,
    steerable: bool,
    driven: bool,
    handbrake_affected: bool,
    axle_group: u8,
    tire_grip: f32,
    pacejka_b: f32,
    pacejka_c: f32,
    pacejka_e: f32,
    rolling_resistance: f32,
}

impl SanitizedWheel3D {
    const ZERO: Self = Self {
        connection_point: [0.0; 3],
        suspension_dir: [0.0, -1.0, 0.0],
        radius: 0.35,
        suspension_rest_length: 0.45,
        suspension_stiffness: 30_000.0,
        suspension_damping_compression: 3_200.0,
        suspension_damping_rebound: 4_200.0,
        max_suspension_force: 22_000.0,
        steerable: false,
        driven: false,
        handbrake_affected: false,
        axle_group: 0,
        tire_grip: 1.25,
        pacejka_b: 8.5,
        pacejka_c: 1.65,
        pacejka_e: 0.92,
        rolling_resistance: 0.02,
    };

    fn from_config(w: &WheelConfig3D) -> Self {
        let susp = Vec3::from_array(w.suspension_dir.map(|v| finite_or(v, 0.0))).normalize_or_zero();
        Self {
            connection_point: w.connection_point.map(|v| finite_or(v, 0.0)),
            suspension_dir: if susp == Vec3::ZERO { [0.0, -1.0, 0.0] } else { susp.to_array() },
            radius: finite_or(w.radius, 0.35).max(0.05),
            suspension_rest_length: finite_or(w.suspension_rest_length, 0.45).max(0.05),
            suspension_stiffness: finite_or(w.suspension_stiffness, 30_000.0).max(0.0),
            suspension_damping_compression: finite_or(w.suspension_damping_compression, 3_200.0).max(0.0),
            suspension_damping_rebound: finite_or(w.suspension_damping_rebound, 4_200.0).max(0.0),
            max_suspension_force: finite_or(w.max_suspension_force, 22_000.0).max(0.0),
            steerable: w.steerable,
            driven: w.driven,
            handbrake_affected: w.handbrake_affected,
            axle_group: w.axle_group,
            tire_grip: finite_or(w.tire_grip, 1.25).max(0.0),
            pacejka_b: finite_or(w.pacejka_b, 8.5).max(0.0),
            pacejka_c: finite_or(w.pacejka_c, 1.65).max(0.0),
            pacejka_e: finite_or(w.pacejka_e, 0.92).clamp(-1.0, 1.0),
            rolling_resistance: finite_or(w.rolling_resistance, 0.02).max(0.0),
        }
    }
}

#[derive(Clone, Copy)]
struct WheelStepScratch {
    conn_world: Vec3,
    susp_dir_world: Vec3,
    contact_point: Vec3,
    contact_normal: Vec3,
    hit_vel: Vec3,
    susp_force: f32,
    susp_length: f32,
    anti_roll_force: f32,
    steer_angle: f32,
    grounded: bool,
}

impl WheelStepScratch {
    const DEFAULT: Self = Self {
        conn_world: Vec3::ZERO,
        susp_dir_world: Vec3::NEG_Y,
        contact_point: Vec3::ZERO,
        contact_normal: Vec3::Y,
        hit_vel: Vec3::ZERO,
        susp_force: 0.0,
        susp_length: 0.0,
        anti_roll_force: 0.0,
        steer_angle: 0.0,
        grounded: false,
    };
}

/// Result of a single wheel raycast along its suspension direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleWheelHit3D {
    pub toi: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

/// World-space impulse emitted by the vehicle solver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleImpulse3D {
    pub impulse: Vec3,
    pub world_point: Vec3,
}

/// Compute `(left_angle_rad, right_angle_rad)` using Ackermann steering geometry.
///
/// Right turns (`steer_input > 0`) produce positive angles with `right_angle.abs() > left_angle.abs()`.
pub fn ackermann_steer_angles(
    steer_input: f32,
    max_angle_rad: f32,
    wheelbase: f32,
    track_width: f32,
    ackermann_factor: f32,
) -> (f32, f32) {
    let steer = if steer_input.is_finite() { steer_input.clamp(-1.0, 1.0) } else { 0.0 };
    let max_a = if max_angle_rad.is_finite() { max_angle_rad.clamp(0.0, 1.3) } else { 0.0 };
    let delta = steer * max_a;
    if delta.abs() < 1e-6 || !wheelbase.is_finite() || !track_width.is_finite() || wheelbase <= 1e-4 || track_width <= 1e-4 {
        return (delta, delta);
    }
    let factor = if ackermann_factor.is_finite() { ackermann_factor.clamp(0.0, 1.0) } else { 0.0 };
    let turn_radius = wheelbase / delta.abs().tan();
    let half_track = track_width * 0.5;
    let inner = (wheelbase / (turn_radius - half_track).max(1e-3)).atan();
    let outer = (wheelbase / (turn_radius + half_track)).atan();
    let inner_blend = delta.abs() + (inner - delta.abs()) * factor;
    let outer_blend = delta.abs() + (outer - delta.abs()) * factor;
    if delta > 0.0 {
        (outer_blend, inner_blend)
    } else {
        (-inner_blend, -outer_blend)
    }
}

/// Simplified Pacejka Magic Formula for tire lateral/longitudinal force response.
pub fn pacejka_magic_formula(slip: f32, b: f32, c: f32, d: f32, e: f32) -> f32 {
    if !slip.is_finite() || !b.is_finite() || !c.is_finite() || !d.is_finite() || !e.is_finite() {
        return 0.0;
    }
    let bx = b * slip;
    let inner = bx - e * (bx - bx.atan());
    d * (c * inner.atan()).sin()
}

/// Pure-Rust single-step vehicle solver returning impulses to apply and updated telemetry.
pub fn solve_vehicle_step(
    vehicle: &Vehicle3D,
    prev_runtime: Option<&VehicleRuntime3D>,
    chassis_pos: Vec3,
    chassis_rot: Quat,
    chassis_mass: f32,
    dt: f32,
    mut vel_at_point: impl FnMut(Vec3) -> Vec3,
    mut raycast: impl FnMut(Vec3, Vec3, f32) -> Option<VehicleWheelHit3D>,
) -> (Vec<VehicleImpulse3D>, VehicleRuntime3D) {
    let wheel_count = vehicle.wheels.len();
    let mut runtime = VehicleRuntime3D {
        speed_mps: 0.0,
        grounded_wheels: 0,
        wheels: vec![WheelState3D::default(); wheel_count],
    };
    let mut impulses = Vec::with_capacity(wheel_count * 2 + 1);
    if !vehicle.enabled || wheel_count == 0 || !dt.is_finite() || dt <= 0.0 || !chassis_mass.is_finite() || chassis_mass <= 0.0 {
        return (impulses, runtime);
    }

    if wheel_count <= MAX_STACK_WHEELS {
        let mut wheels = [SanitizedWheel3D::ZERO; MAX_STACK_WHEELS];
        let mut scratch = [WheelStepScratch::DEFAULT; MAX_STACK_WHEELS];
        for (dst, src) in wheels.iter_mut().zip(&vehicle.wheels) {
            *dst = SanitizedWheel3D::from_config(src);
        }
        solve_vehicle_step_inner(
            vehicle,
            &wheels[..wheel_count],
            &mut scratch[..wheel_count],
            prev_runtime,
            chassis_pos,
            chassis_rot,
            chassis_mass,
            dt,
            &mut vel_at_point,
            &mut raycast,
            &mut impulses,
            &mut runtime,
        );
    } else {
        let wheels: Vec<SanitizedWheel3D> = vehicle.wheels.iter().map(SanitizedWheel3D::from_config).collect();
        let mut scratch = vec![WheelStepScratch::DEFAULT; wheel_count];
        solve_vehicle_step_inner(
            vehicle,
            &wheels,
            &mut scratch,
            prev_runtime,
            chassis_pos,
            chassis_rot,
            chassis_mass,
            dt,
            &mut vel_at_point,
            &mut raycast,
            &mut impulses,
            &mut runtime,
        );
    }
    (impulses, runtime)
}

#[allow(clippy::too_many_arguments)]
fn solve_vehicle_step_inner(
    vehicle: &Vehicle3D,
    wheels: &[SanitizedWheel3D],
    scratch: &mut [WheelStepScratch],
    prev_runtime: Option<&VehicleRuntime3D>,
    chassis_pos: Vec3,
    chassis_rot: Quat,
    chassis_mass: f32,
    dt: f32,
    vel_at_point: &mut impl FnMut(Vec3) -> Vec3,
    raycast: &mut impl FnMut(Vec3, Vec3, f32) -> Option<VehicleWheelHit3D>,
    impulses: &mut Vec<VehicleImpulse3D>,
    runtime: &mut VehicleRuntime3D,
) {
    let wheel_count = wheels.len();
    let engine_force_max = finite_or(vehicle.engine_force_max, 8_000.0).max(0.0);
    let brake_force_max = finite_or(vehicle.brake_force_max, 12_000.0).max(0.0);
    let handbrake_force_max = finite_or(vehicle.handbrake_force_max, 16_000.0).max(0.0);
    let max_steer_angle_deg = finite_or(vehicle.max_steer_angle_deg, 32.0).clamp(0.0, 75.0);
    let ackermann_factor = finite_or(vehicle.ackermann_factor, 1.0).clamp(0.0, 1.0);
    let anti_roll_stiffness = finite_or(vehicle.anti_roll_stiffness, 4_500.0).max(0.0);
    let max_speed_mps = finite_or(vehicle.max_speed_mps, 45.0).max(0.0);
    let downforce_coeff = finite_or(vehicle.downforce_coeff, 0.4).max(0.0);
    let throttle = finite_or(vehicle.throttle, 0.0).clamp(-1.0, 1.0);
    let brake = finite_or(vehicle.brake, 0.0).clamp(0.0, 1.0);
    let steer = finite_or(vehicle.steer, 0.0).clamp(-1.0, 1.0);
    let handbrake = vehicle.handbrake;

    let chassis_vel = vel_at_point(chassis_pos);
    let forward_local = Vec3::NEG_Z;
    let right_local = Vec3::X;
    let up_local = Vec3::Y;
    let chassis_fwd = (chassis_rot * forward_local).normalize_or_zero();
    let chassis_up = (chassis_rot * up_local).normalize_or_zero();
    let speed_mps = chassis_vel.dot(chassis_fwd);
    runtime.speed_mps = if speed_mps.is_finite() { speed_mps } else { 0.0 };

    let (wheelbase, track_width) = estimate_wheelbase_and_track(wheels);
    let (steer_left, steer_right) = ackermann_steer_angles(
        steer,
        max_steer_angle_deg.to_radians(),
        wheelbase,
        track_width,
        ackermann_factor,
    );

    let mut driven_count = 0usize;
    let mut handbrake_count = 0usize;

    for (i, wheel) in wheels.iter().enumerate() {
        if wheel.driven { driven_count += 1; }
        if wheel.handbrake_affected { handbrake_count += 1; }
        let wc = chassis_pos + chassis_rot * Vec3::from_array(wheel.connection_point);
        let wd = (chassis_rot * Vec3::from_array(wheel.suspension_dir)).normalize_or_zero();
        let steer_angle = if wheel.steerable {
            if wheel.connection_point[0] < 0.0 {
                steer_left
            } else if wheel.connection_point[0] > 0.0 {
                steer_right
            } else {
                (steer_left + steer_right) * 0.5
            }
        } else {
            0.0
        };
        let slot = &mut scratch[i];
        slot.conn_world = wc;
        slot.susp_dir_world = wd;
        slot.steer_angle = steer_angle;

        let max_ray = wheel.suspension_rest_length + wheel.radius;
        if let Some(hit) = raycast(wc, wd, max_ray) {
            let susp_len = (hit.toi - wheel.radius).clamp(0.0, wheel.suspension_rest_length);
            let compression = wheel.suspension_rest_length - susp_len;
            let vel = vel_at_point(hit.point);
            let comp_vel = vel.dot(wd);
            let damping = if comp_vel >= 0.0 {
                wheel.suspension_damping_compression
            } else {
                wheel.suspension_damping_rebound
            };
            let force = (wheel.suspension_stiffness * compression + damping * comp_vel)
                .clamp(0.0, wheel.max_suspension_force);
            let normal = hit.normal.normalize_or_zero();
            let normal = if normal == Vec3::ZERO { -wd } else { normal };
            slot.grounded = true;
            slot.susp_length = susp_len;
            slot.susp_force = force;
            slot.contact_point = hit.point;
            slot.contact_normal = normal;
            slot.hit_vel = vel;
            runtime.grounded_wheels += 1;
        } else {
            slot.susp_length = wheel.suspension_rest_length;
        }
    }

    // Anti-roll bars paired by axle_group using a stack 256-bit seen mask (zero heap allocs).
    if anti_roll_stiffness > 0.0 {
        let mut seen_groups = [0u64; 4];
        for i in 0..wheel_count {
            let group = wheels[i].axle_group;
            let word = (group >> 6) as usize;
            let bit = 1u64 << (group & 63);
            if seen_groups[word] & bit != 0 {
                continue;
            }
            seen_groups[word] |= bit;

            let mut left = i;
            let mut right = i;
            let mut members = 1usize;
            for j in (i + 1)..wheel_count {
                if wheels[j].axle_group != group {
                    continue;
                }
                members += 1;
                let x = wheels[j].connection_point[0];
                if x.total_cmp(&wheels[left].connection_point[0]).is_lt() {
                    left = j;
                }
                if x.total_cmp(&wheels[right].connection_point[0]).is_ge() {
                    right = j;
                }
            }
            if members < 2 {
                continue;
            }
            let travel_l = scratch[left].susp_length / wheels[left].suspension_rest_length;
            let travel_r = scratch[right].susp_length / wheels[right].suspension_rest_length;
            let ar_force = (travel_l - travel_r) * anti_roll_stiffness;
            if scratch[left].grounded {
                scratch[left].anti_roll_force = -ar_force;
                scratch[left].susp_force = (scratch[left].susp_force - ar_force).clamp(0.0, wheels[left].max_suspension_force * 1.5);
            }
            if scratch[right].grounded {
                scratch[right].anti_roll_force = ar_force;
                scratch[right].susp_force = (scratch[right].susp_force + ar_force).clamp(0.0, wheels[right].max_suspension_force * 1.5);
            }
        }
    }

    let driven_count = driven_count.max(1) as f32;
    let handbrake_count = handbrake_count.max(1) as f32;
    let total_count = wheel_count.max(1) as f32;
    let m_per_wheel = (chassis_mass / runtime.grounded_wheels.max(1) as f32).max(1.0);

    for (i, wheel) in wheels.iter().enumerate() {
        let s = scratch[i];
        let prev_spin = prev_runtime
            .and_then(|r| r.wheels.get(i))
            .map_or(0.0, |st| st.spin_angle_rad);
        let prev_omega = prev_runtime
            .and_then(|r| r.wheels.get(i))
            .map_or(0.0, |st| st.angular_velocity_rad_s);

        let mut ws = WheelState3D {
            grounded: s.grounded,
            suspension_length: s.susp_length,
            suspension_force: s.susp_force,
            anti_roll_force: s.anti_roll_force,
            steer_angle_rad: s.steer_angle,
            spin_angle_rad: prev_spin,
            angular_velocity_rad_s: prev_omega,
            contact_point: s.contact_point,
            contact_normal: s.contact_normal,
            ..WheelState3D::default()
        };

        if !s.grounded {
            ws.angular_velocity_rad_s *= (1.0 - 1.5 * dt).max(0.0);
            ws.spin_angle_rad = (ws.spin_angle_rad + ws.angular_velocity_rad_s * dt).rem_euclid(TAU);
            runtime.wheels[i] = ws;
            continue;
        }

        let normal = s.contact_normal;
        let susp_up = -s.susp_dir_world;
        let align = normal.dot(susp_up).clamp(0.2, 1.0);
        let susp_impulse = normal * (s.susp_force * align * dt);
        if susp_impulse.is_finite() && susp_impulse != Vec3::ZERO {
            impulses.push(VehicleImpulse3D {
                impulse: susp_impulse,
                world_point: s.conn_world,
            });
        }

        let wheel_rot = chassis_rot * Quat::from_rotation_y(-s.steer_angle);
        let wheel_fwd = wheel_rot * forward_local;
        let fwd = (wheel_fwd - normal * wheel_fwd.dot(normal)).normalize_or_zero();
        let fwd = if fwd == Vec3::ZERO {
            (wheel_rot * right_local).cross(normal).normalize_or_zero()
        } else {
            fwd
        };
        let lat = fwd.cross(normal).normalize_or_zero();

        let vel = s.hit_vel;
        let v_long = vel.dot(fwd);
        let v_lat = vel.dot(lat);
        let f_max = (s.susp_force * wheel.tire_grip).max(0.0);

        let slip_angle = (-v_lat).atan2(v_long.abs().max(0.5));
        let f_lat_raw = pacejka_magic_formula(slip_angle, wheel.pacejka_b, wheel.pacejka_c, f_max, wheel.pacejka_e);
        let lat_cancel_cap = (v_lat.abs() * m_per_wheel / dt) * 0.9;
        let mut f_lat = f_lat_raw.clamp(-lat_cancel_cap, lat_cancel_cap);

        let mut f_drive = if wheel.driven {
            throttle * engine_force_max / driven_count
        } else {
            0.0
        };
        if (throttle > 0.0 && v_long >= max_speed_mps)
            || (throttle < 0.0 && v_long <= -max_speed_mps * 0.4)
        {
            f_drive = 0.0;
        }
        let brake_mag = brake * brake_force_max / total_count
            + if handbrake && wheel.handbrake_affected {
                handbrake_force_max / handbrake_count
            } else {
                0.0
            };
        let roll_mag = wheel.rolling_resistance * s.susp_force;
        let resist_cap = (v_long.abs() * m_per_wheel / dt) * 0.95;
        let resist_mag = (brake_mag + roll_mag).min(resist_cap);
        let f_resist = if v_long > 1e-4 {
            -resist_mag
        } else if v_long < -1e-4 {
            resist_mag
        } else {
            0.0
        };
        let mut f_long = f_drive + f_resist;

        if f_max > 1e-4 {
            let nx = f_long / f_max;
            let ny = f_lat / f_max;
            let norm_sq = nx * nx + ny * ny;
            if norm_sq > 1.0 {
                let scale = norm_sq.sqrt().recip();
                f_long *= scale;
                f_lat *= scale;
            }
        } else {
            f_long = 0.0;
            f_lat = 0.0;
        }

        let tire_impulse = (fwd * f_long + lat * f_lat) * dt;
        if tire_impulse.is_finite() && tire_impulse != Vec3::ZERO {
            impulses.push(VehicleImpulse3D {
                impulse: tire_impulse,
                world_point: s.contact_point,
            });
        }

        let omega = if handbrake && wheel.handbrake_affected {
            0.0
        } else {
            v_long / wheel.radius
        };
        ws.longitudinal_force = f_long;
        ws.lateral_force = f_lat;
        ws.slip_angle_rad = slip_angle;
        ws.angular_velocity_rad_s = omega;
        ws.spin_angle_rad = (prev_spin + omega * dt).rem_euclid(TAU);
        runtime.wheels[i] = ws;
    }

    if downforce_coeff > 0.0 && speed_mps.is_finite() {
        let df_impulse = -chassis_up * (downforce_coeff * speed_mps * speed_mps * dt);
        if df_impulse.is_finite() && df_impulse != Vec3::ZERO {
            impulses.push(VehicleImpulse3D {
                impulse: df_impulse,
                world_point: chassis_pos,
            });
        }
    }
}

fn estimate_wheelbase_and_track(wheels: &[SanitizedWheel3D]) -> (f32, f32) {
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    for w in wheels {
        if w.steerable {
            min_x = min_x.min(w.connection_point[0]);
            max_x = max_x.max(w.connection_point[0]);
        }
        min_z = min_z.min(w.connection_point[2]);
        max_z = max_z.max(w.connection_point[2]);
    }
    let wheelbase = if min_z.is_finite() && max_z.is_finite() { (max_z - min_z).max(0.0) } else { 0.0 };
    let track = if min_x.is_finite() && max_x.is_finite() { (max_x - min_x).max(0.0) } else { 0.0 };
    (wheelbase, track)
}

#[cfg(feature = "physics-3d")]
pub(crate) fn step_vehicles_3d(physics: &mut crate::PhysicsWorld3D, world: &mut World, dt: f32) {
    if !crate::has_live_component::<Vehicle3D>(world) {
        return;
    }
    let mut entities: Vec<Entity> = world
        .query::<(Entity, &Vehicle3D)>()
        .iter(world)
        .filter_map(|(entity, vehicle)| vehicle.enabled.then_some(entity))
        .collect();
    if entities.is_empty() {
        return;
    }
    me_base::sort::sort_unstable_by_key(&mut entities, |entity| entity.to_bits());

    for entity in entities {
        let (impulses, runtime) = {
            let Some(vehicle) = world.get::<Vehicle3D>(entity) else { continue; };
            if !vehicle.enabled { continue; }
            let Some((pos, rot)) = physics.body_pose(entity) else { continue; };
            let Some(mass) = physics.body_mass(entity) else { continue; };
            let prev_runtime = world.get::<VehicleRuntime3D>(entity);
            let filter = crate::QueryFilter3D {
                layer_mask: vehicle.query_layer_mask,
                include_sensors: false,
                include_solids: true,
                exclude_entity: Some(entity),
            };
            solve_vehicle_step(
                vehicle,
                prev_runtime,
                pos,
                rot,
                mass,
                dt,
                |pt| physics.body_velocity_at_point(entity, pt).unwrap_or(Vec3::ZERO),
                |origin, dir, max_toi| {
                    physics.raycast_filtered(origin, dir, max_toi, true, filter).map(|hit| VehicleWheelHit3D {
                        toi: hit.toi,
                        point: hit.point,
                        normal: hit.normal,
                    })
                },
            )
        };
        for imp in impulses {
            physics.apply_impulse_at_point(entity, imp.impulse, imp.world_point);
        }
        if let Some(mut existing) = world.get_mut::<VehicleRuntime3D>(entity) {
            *existing = runtime;
        } else if let Ok(mut e) = world.get_entity_mut(entity) {
            e.insert(runtime);
        }
    }
}

#[derive(Resource, Default)]
struct VehicleWheelVisualCache {
    entries: HashMap<Entity, Vec<Option<Entity>>>,
    updates: Vec<(Entity, [f32; 3], [f32; 4])>,
    misses: Vec<Entity>,
    miss_set: HashSet<Entity>,
    miss_children: HashMap<Entity, Vec<(Entity, String)>>,
}

#[cfg(feature = "physics-3d")]
pub(crate) fn clear_vehicle_wheel_visual_cache(world: &mut World) {
    if let Some(mut cache) = world.get_resource_mut::<VehicleWheelVisualCache>() {
        cache.entries.clear();
        cache.updates.clear();
        cache.misses.clear();
        cache.miss_set.clear();
        cache.miss_children.clear();
    }
}

trait WheelNameLookup {
    fn matches(&mut self, world: &World, entity: Entity, target: &str) -> bool;
    fn lookup(&mut self, world: &World, entity: Entity) -> Option<String>;
}

struct CustomNameLookup<F>(F);

impl<F: FnMut(&World, Entity) -> Option<String>> WheelNameLookup for CustomNameLookup<F> {
    fn matches(&mut self, world: &World, entity: Entity, target: &str) -> bool {
        (self.0)(world, entity).as_deref() == Some(target)
    }

    fn lookup(&mut self, world: &World, entity: Entity) -> Option<String> {
        (self.0)(world, entity)
    }
}

struct EcsNameLookup;

impl WheelNameLookup for EcsNameLookup {
    fn matches(&mut self, world: &World, entity: Entity, target: &str) -> bool {
        world.get::<Name>(entity).is_some_and(|n| n.as_str() == target)
    }

    fn lookup(&mut self, world: &World, entity: Entity) -> Option<String> {
        world.get::<Name>(entity).map(|n| n.as_str().to_string())
    }
}

fn sync_vehicle_visual_wheels_inner<L: WheelNameLookup>(world: &mut World, names: &mut L) {
    if !crate::has_live_component::<Vehicle3D>(world)
        || !crate::has_live_component::<VehicleRuntime3D>(world)
    {
        return;
    }
    if !world.contains_resource::<VehicleWheelVisualCache>() {
        world.insert_resource(VehicleWheelVisualCache::default());
    }
    world.resource_scope(|world, mut cache: me_ecs::Mut<VehicleWheelVisualCache>| {
        let VehicleWheelVisualCache { entries, updates, misses, miss_set, miss_children } = &mut *cache;
        updates.clear();
        misses.clear();
        miss_set.clear();

        let mut query = world.query::<(Entity, &Vehicle3D, &VehicleRuntime3D)>();
        let mut active_vehicles = 0usize;
        for (vehicle_entity, vehicle, runtime) in query.iter(world) {
            if !vehicle.enabled {
                continue;
            }
            active_vehicles += 1;
            let wheel_count = vehicle.wheels.len().min(runtime.wheels.len());
            let updates_base = updates.len();
            let mut hit = false;
            if let Some(cached) = entries.get(&vehicle_entity)
                && cached.len() == wheel_count
            {
                hit = true;
                for (i, (w, s)) in vehicle.wheels.iter().zip(runtime.wheels.iter()).enumerate() {
                    if w.visual_child_name.is_empty() {
                        if cached[i].is_some() {
                            hit = false;
                            break;
                        }
                        continue;
                    }
                    let Some(child) = cached[i] else {
                        hit = false;
                        break;
                    };
                    if !world.get::<ParentEntity>(child).is_some_and(|p| p.0 == vehicle_entity)
                        || !names.matches(world, child, &w.visual_child_name)
                    {
                        hit = false;
                        break;
                    }
                    push_wheel_visual_update(updates, child, w, s);
                }
            }
            if !hit {
                updates.truncate(updates_base);
                misses.push(vehicle_entity);
                miss_set.insert(vehicle_entity);
            }
        }

        if !misses.is_empty() {
            miss_children.clear();
            let mut parent_query = world.query::<(Entity, &ParentEntity)>();
            for (child, parent) in parent_query.iter(world) {
                if miss_set.contains(&parent.0)
                    && let Some(name) = names.lookup(world, child)
                {
                    miss_children.entry(parent.0).or_default().push((child, name));
                }
            }
            for &vehicle_entity in misses.iter() {
                let (Some(vehicle), Some(runtime)) = (
                    world.get::<Vehicle3D>(vehicle_entity),
                    world.get::<VehicleRuntime3D>(vehicle_entity),
                ) else {
                    entries.remove(&vehicle_entity);
                    continue;
                };
                let wheel_count = vehicle.wheels.len().min(runtime.wheels.len());
                let cached = entries.entry(vehicle_entity).or_default();
                cached.clear();
                cached.resize(wheel_count, None);
                let children = miss_children.get(&vehicle_entity);
                for (i, (w, s)) in vehicle.wheels.iter().zip(runtime.wheels.iter()).enumerate() {
                    if w.visual_child_name.is_empty() {
                        continue;
                    }
                    if let Some(children) = children
                        && let Some(&(child_entity, _)) = children.iter().find(|(_, name)| name == &w.visual_child_name)
                    {
                        cached[i] = Some(child_entity);
                        push_wheel_visual_update(updates, child_entity, w, s);
                    }
                }
            }
        }

        if entries.len() > active_vehicles.saturating_mul(2).saturating_add(16) {
            entries.retain(|&e, _| world.get::<Vehicle3D>(e).is_some());
        }

        for &(child_entity, pos, rot) in updates.iter() {
            if let Some(mut local) = world.get_mut::<LocalTransform>(child_entity) {
                local.translation = pos;
                local.rotation = rot;
            }
        }
    });
}

#[inline]
fn push_wheel_visual_update(
    updates: &mut Vec<(Entity, [f32; 3], [f32; 4])>,
    child: Entity,
    w: &WheelConfig3D,
    s: &WheelState3D,
) {
    let susp_dir = Vec3::from_array(w.suspension_dir).normalize_or_zero();
    let susp_dir = if susp_dir == Vec3::ZERO { Vec3::NEG_Y } else { susp_dir };
    let pos = Vec3::from_array(w.connection_point) + susp_dir * s.suspension_length;
    let rot = Quat::from_rotation_y(-s.steer_angle_rad) * Quat::from_rotation_x(-s.spin_angle_rad);
    updates.push((child, pos.to_array(), rot.to_array()));
}

/// Sync direct child wheel visual entities matching `wheel.visual_child_name` using a custom name lookup.
pub fn sync_vehicle_visual_wheels_by_name<F>(world: &mut World, entity_name: F)
where
    F: FnMut(&World, Entity) -> Option<String>,
{
    sync_vehicle_visual_wheels_inner(world, &mut CustomNameLookup(entity_name));
}

/// Sync direct child wheel visual entities matching `wheel.visual_child_name` to suspension and spin state.
pub fn sync_vehicle_visual_wheels(world: &mut World) {
    sync_vehicle_visual_wheels_inner(world, &mut EcsNameLookup);
}
