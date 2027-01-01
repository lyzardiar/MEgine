//! Pure-Rust raycast vehicle solver and ECS integration.

use crate::vehicle3d::{Vehicle3D, VehicleRuntime3D, WheelConfig3D, WheelState3D};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, Name, ParentEntity, World};
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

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
    let mut cfg = vehicle.clone();
    cfg.sanitize();
    let wheel_count = cfg.wheels.len();
    let mut runtime = VehicleRuntime3D {
        speed_mps: 0.0,
        grounded_wheels: 0,
        wheels: vec![WheelState3D::default(); wheel_count],
    };
    let mut impulses = Vec::with_capacity(wheel_count * 2 + 1);
    if !cfg.enabled || wheel_count == 0 || !dt.is_finite() || dt <= 0.0 || !chassis_mass.is_finite() || chassis_mass <= 0.0 {
        return (impulses, runtime);
    }

    let chassis_vel = vel_at_point(chassis_pos);
    let forward_local = Vec3::NEG_Z;
    let right_local = Vec3::X;
    let up_local = Vec3::Y;
    let chassis_fwd = (chassis_rot * forward_local).normalize_or_zero();
    let chassis_up = (chassis_rot * up_local).normalize_or_zero();
    let speed_mps = chassis_vel.dot(chassis_fwd);
    runtime.speed_mps = if speed_mps.is_finite() { speed_mps } else { 0.0 };

    let (wheelbase, track_width) = estimate_wheelbase_and_track(&cfg.wheels);
    let (steer_left, steer_right) = ackermann_steer_angles(
        cfg.steer,
        cfg.max_steer_angle_deg.to_radians(),
        wheelbase,
        track_width,
        cfg.ackermann_factor,
    );

    let mut conn_world = vec![Vec3::ZERO; wheel_count];
    let mut susp_dir_world = vec![Vec3::NEG_Y; wheel_count];
    let mut contact_points = vec![Vec3::ZERO; wheel_count];
    let mut contact_normals = vec![Vec3::Y; wheel_count];
    let mut hit_vels = vec![Vec3::ZERO; wheel_count];
    let mut susp_forces = vec![0.0f32; wheel_count];
    let mut susp_lengths = vec![0.0f32; wheel_count];
    let mut grounded = vec![false; wheel_count];
    let mut steer_angles = vec![0.0f32; wheel_count];

    for (i, wheel) in cfg.wheels.iter().enumerate() {
        let wc = chassis_pos + chassis_rot * Vec3::from_array(wheel.connection_point);
        let wd = (chassis_rot * Vec3::from_array(wheel.suspension_dir)).normalize_or_zero();
        conn_world[i] = wc;
        susp_dir_world[i] = wd;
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
        steer_angles[i] = steer_angle;

        let max_ray = wheel.suspension_rest_length + wheel.radius;
        if let Some(hit) = raycast(wc, wd, max_ray) {
            let susp_len = (hit.toi - wheel.radius).clamp(0.0, wheel.suspension_rest_length);
            let compression = wheel.suspension_rest_length - susp_len;
            let vel = vel_at_point(hit.point);
            // Positive when chassis moves toward ground along suspension direction.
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
            grounded[i] = true;
            susp_lengths[i] = susp_len;
            susp_forces[i] = force;
            contact_points[i] = hit.point;
            contact_normals[i] = normal;
            hit_vels[i] = vel;
            runtime.grounded_wheels += 1;
        } else {
            susp_lengths[i] = wheel.suspension_rest_length;
        }
    }

    // Anti-roll bars paired by axle_group.
    let mut anti_roll_forces = vec![0.0f32; wheel_count];
    if cfg.anti_roll_stiffness > 0.0 {
        let mut groups: HashMap<u8, Vec<usize>> = HashMap::new();
        for (i, wheel) in cfg.wheels.iter().enumerate() {
            groups.entry(wheel.axle_group).or_default().push(i);
        }
        for (_, mut members) in groups {
            if members.len() < 2 {
                continue;
            }
            members.sort_by(|&a, &b| cfg.wheels[a].connection_point[0].total_cmp(&cfg.wheels[b].connection_point[0]));
            let left = members[0];
            let right = members[members.len() - 1];
            let travel_l = susp_lengths[left] / cfg.wheels[left].suspension_rest_length;
            let travel_r = susp_lengths[right] / cfg.wheels[right].suspension_rest_length;
            let ar_force = (travel_l - travel_r) * cfg.anti_roll_stiffness;
            // When left is more compressed (travel_l < travel_r), ar_force < 0: push left up, right down.
            if grounded[left] {
                anti_roll_forces[left] = -ar_force;
                susp_forces[left] = (susp_forces[left] + anti_roll_forces[left]).clamp(0.0, cfg.wheels[left].max_suspension_force * 1.5);
            }
            if grounded[right] {
                anti_roll_forces[right] = ar_force;
                susp_forces[right] = (susp_forces[right] + anti_roll_forces[right]).clamp(0.0, cfg.wheels[right].max_suspension_force * 1.5);
            }
        }
    }

    let driven_count = cfg.wheels.iter().filter(|w| w.driven).count().max(1) as f32;
    let handbrake_count = cfg.wheels.iter().filter(|w| w.handbrake_affected).count().max(1) as f32;
    let total_count = wheel_count.max(1) as f32;
    let m_per_wheel = (chassis_mass / runtime.grounded_wheels.max(1) as f32).max(1.0);

    for (i, wheel) in cfg.wheels.iter().enumerate() {
        let prev_spin = prev_runtime
            .and_then(|r| r.wheels.get(i))
            .map_or(0.0, |s| s.spin_angle_rad);
        let prev_omega = prev_runtime
            .and_then(|r| r.wheels.get(i))
            .map_or(0.0, |s| s.angular_velocity_rad_s);

        let mut ws = WheelState3D {
            grounded: grounded[i],
            suspension_length: susp_lengths[i],
            suspension_force: susp_forces[i],
            anti_roll_force: anti_roll_forces[i],
            steer_angle_rad: steer_angles[i],
            spin_angle_rad: prev_spin,
            angular_velocity_rad_s: prev_omega,
            contact_point: contact_points[i],
            contact_normal: contact_normals[i],
            ..WheelState3D::default()
        };

        if !grounded[i] {
            ws.angular_velocity_rad_s *= (1.0 - 1.5 * dt).max(0.0);
            ws.spin_angle_rad = (ws.spin_angle_rad + ws.angular_velocity_rad_s * dt).rem_euclid(TAU);
            runtime.wheels[i] = ws;
            continue;
        }

        let normal = contact_normals[i];
        let susp_up = -susp_dir_world[i];
        let align = normal.dot(susp_up).clamp(0.2, 1.0);
        let susp_impulse = normal * (susp_forces[i] * align * dt);
        if susp_impulse.is_finite() && susp_impulse != Vec3::ZERO {
            impulses.push(VehicleImpulse3D {
                impulse: susp_impulse,
                world_point: conn_world[i],
            });
        }

        let wheel_rot = chassis_rot * Quat::from_rotation_y(-steer_angles[i]);
        let wheel_fwd = wheel_rot * forward_local;
        let fwd = (wheel_fwd - normal * wheel_fwd.dot(normal)).normalize_or_zero();
        let fwd = if fwd == Vec3::ZERO {
            (wheel_rot * right_local).cross(normal).normalize_or_zero()
        } else {
            fwd
        };
        let lat = fwd.cross(normal).normalize_or_zero();

        let vel = hit_vels[i];
        let v_long = vel.dot(fwd);
        let v_lat = vel.dot(lat);
        let f_max = (susp_forces[i] * wheel.tire_grip).max(0.0);

        // Lateral force (Pacejka) with low-speed velocity-cancellation cap to eliminate jitter.
        let slip_angle = (-v_lat).atan2(v_long.abs().max(0.5));
        let f_lat_raw = pacejka_magic_formula(slip_angle, wheel.pacejka_b, wheel.pacejka_c, f_max, wheel.pacejka_e);
        let lat_cancel_cap = (v_lat.abs() * m_per_wheel / dt) * 0.9;
        let mut f_lat = f_lat_raw.clamp(-lat_cancel_cap, lat_cancel_cap);

        // Longitudinal force (drive + brake + handbrake + rolling resistance).
        let mut f_drive = if wheel.driven {
            cfg.throttle * cfg.engine_force_max / driven_count
        } else {
            0.0
        };
        if (cfg.throttle > 0.0 && v_long >= cfg.max_speed_mps)
            || (cfg.throttle < 0.0 && v_long <= -cfg.max_speed_mps * 0.4)
        {
            f_drive = 0.0;
        }
        let brake_mag = cfg.brake * cfg.brake_force_max / total_count
            + if cfg.handbrake && wheel.handbrake_affected {
                cfg.handbrake_force_max / handbrake_count
            } else {
                0.0
            };
        let roll_mag = wheel.rolling_resistance * susp_forces[i];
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

        // Combined friction ellipse clamp.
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
                world_point: contact_points[i],
            });
        }

        let omega = if cfg.handbrake && wheel.handbrake_affected {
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

    if cfg.downforce_coeff > 0.0 && speed_mps.is_finite() {
        let df_impulse = -chassis_up * (cfg.downforce_coeff * speed_mps * speed_mps * dt);
        if df_impulse.is_finite() && df_impulse != Vec3::ZERO {
            impulses.push(VehicleImpulse3D {
                impulse: df_impulse,
                world_point: chassis_pos,
            });
        }
    }

    (impulses, runtime)
}

fn estimate_wheelbase_and_track(wheels: &[WheelConfig3D]) -> (f32, f32) {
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
    let entities: Vec<(Entity, Vehicle3D, Option<VehicleRuntime3D>)> = world
        .query::<(Entity, &Vehicle3D, Option<&VehicleRuntime3D>)>()
        .iter(world)
        .map(|(entity, vehicle, runtime)| (entity, vehicle.clone(), runtime.cloned()))
        .collect();

    for (entity, vehicle, prev_runtime) in entities {
        if !vehicle.enabled {
            continue;
        }
        let Some((pos, rot)) = physics.body_pose(entity) else {
            continue;
        };
        let Some(mass) = physics.body_mass(entity) else {
            continue;
        };
        let filter = crate::QueryFilter3D {
            layer_mask: vehicle.query_layer_mask,
            include_sensors: false,
            include_solids: true,
            exclude_entity: Some(entity),
        };
        let (impulses, runtime) = solve_vehicle_step(
            &vehicle,
            prev_runtime.as_ref(),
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
        );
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

/// Sync direct child wheel visual entities matching `wheel.visual_child_name` using a custom name lookup.
pub fn sync_vehicle_visual_wheels_by_name<F>(world: &mut World, mut entity_name: F)
where
    F: FnMut(&World, Entity) -> Option<String>,
{
    let vehicles: Vec<(Entity, Vec<(String, Vec3, Quat)>)> = world
        .query::<(Entity, &Vehicle3D, &VehicleRuntime3D)>()
        .iter(world)
        .filter(|(_, v, _)| v.enabled)
        .map(|(entity, vehicle, runtime)| {
            let updates = vehicle
                .wheels
                .iter()
                .zip(runtime.wheels.iter())
                .filter(|(w, _)| !w.visual_child_name.is_empty())
                .map(|(w, s)| {
                    let susp_dir = Vec3::from_array(w.suspension_dir).normalize_or_zero();
                    let susp_dir = if susp_dir == Vec3::ZERO { Vec3::NEG_Y } else { susp_dir };
                    let pos = Vec3::from_array(w.connection_point) + susp_dir * s.suspension_length;
                    let rot = Quat::from_rotation_y(-s.steer_angle_rad) * Quat::from_rotation_x(-s.spin_angle_rad);
                    (w.visual_child_name.clone(), pos, rot)
                })
                .collect();
            (entity, updates)
        })
        .collect();

    if vehicles.is_empty() {
        return;
    }

    let vehicle_set: HashSet<Entity> = vehicles.iter().map(|(e, _)| *e).collect();
    let parented: Vec<(Entity, Entity)> = world
        .query::<(Entity, &ParentEntity)>()
        .iter(world)
        .filter_map(|(child, parent)| vehicle_set.contains(&parent.0).then_some((child, parent.0)))
        .collect();

    let mut children_by_parent: HashMap<Entity, Vec<(Entity, String)>> = HashMap::new();
    for (child, parent) in parented {
        if let Some(name) = entity_name(world, child) {
            children_by_parent.entry(parent).or_default().push((child, name));
        }
    }

    for (vehicle_entity, updates) in vehicles {
        let Some(children) = children_by_parent.get(&vehicle_entity) else {
            continue;
        };
        for (target_name, pos, rot) in updates {
            if let Some(&(child_entity, _)) = children.iter().find(|(_, name)| name == &target_name)
                && let Some(mut local) = world.get_mut::<LocalTransform>(child_entity)
            {
                local.translation = pos.to_array();
                local.rotation = rot.to_array();
            }
        }
    }
}

/// Sync direct child wheel visual entities matching `wheel.visual_child_name` to suspension and spin state.
pub fn sync_vehicle_visual_wheels(world: &mut World) {
    sync_vehicle_visual_wheels_by_name(world, |w, e| {
        w.get::<Name>(e).map(|n| n.as_str().to_string())
    });
}
