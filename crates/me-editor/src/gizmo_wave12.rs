//! Wireframe Scene-view gizmos for Wave 12 components:
//! `AiPerception3D`, `Vehicle3D`, `Cloth3D`, and `SoftBody3D`.

use crate::state::EditorState;
use me_app::App;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Entity, WorldTransform};
use me_physics::{Cloth3D, ClothPinMode, ClothRuntime3D, SoftBody3D, SoftBodyRuntime3D, SoftBodyShape, Vehicle3D, VehicleRuntime3D};
use me_render::overlay::OverlayLine;
use me_scene::{AiPerception3D, AiPerceptionRuntime3D};
use std::collections::HashSet;
use std::f32::consts::TAU;

const PERC_IDLE: [f32; 4] = [0.10, 0.90, 1.00, 0.90];
const PERC_ALERT: [f32; 4] = [1.00, 0.35, 0.10, 1.00];
const PERC_PERIPHERAL: [f32; 4] = [0.25, 0.80, 0.95, 0.65];
const PERC_HEARING: [f32; 4] = [0.35, 0.55, 1.00, 0.72];
const VEH_GROUNDED: [f32; 4] = [0.20, 0.95, 0.35, 0.95];
const VEH_AIRBORNE: [f32; 4] = [0.98, 0.25, 0.20, 0.95];
const VEH_EDIT: [f32; 4] = [0.98, 0.85, 0.20, 0.90];
const CLOTH_PIN: [f32; 4] = [1.00, 0.82, 0.20, 0.95];
const CLOTH_WIND: [f32; 4] = [0.15, 0.92, 1.00, 0.95];
const SOFT_CAGE: [f32; 4] = [0.20, 0.90, 1.00, 0.90];

const CUBE_EDGES: [(usize, usize); 12] = [
    (0, 1), (1, 2), (2, 3), (3, 0),
    (4, 5), (5, 6), (6, 7), (7, 4),
    (0, 4), (1, 5), (2, 6), (3, 7),
];

pub(super) fn push_circle(
    out: &mut Vec<OverlayLine>,
    center: Vec3,
    axis_u: Vec3,
    axis_v: Vec3,
    radius: f32,
    segments: usize,
    color: [f32; 4],
) {
    if !radius.is_finite() || radius <= 0.0 || segments < 3 {
        return;
    }
    let mut prev = center + axis_u * radius;
    for i in 1..=segments {
        let angle = TAU * i as f32 / segments as f32;
        let (s, c) = angle.sin_cos();
        let next = center + (axis_u * c + axis_v * s) * radius;
        out.push(OverlayLine { from: prev, to: next, color });
        prev = next;
    }
}

fn push_diamond(out: &mut Vec<OverlayLine>, center: Vec3, r: f32, color: [f32; 4]) {
    let px = center + Vec3::X * r;
    let nx = center - Vec3::X * r;
    let py = center + Vec3::Y * r;
    let ny = center - Vec3::Y * r;
    let pz = center + Vec3::Z * r;
    let nz = center - Vec3::Z * r;
    out.push(OverlayLine { from: px, to: nx, color });
    out.push(OverlayLine { from: py, to: ny, color });
    out.push(OverlayLine { from: pz, to: nz, color });
}

pub(super) fn push_box(out: &mut Vec<OverlayLine>, model: Mat4, half: Vec3, color: [f32; 4]) {
    let corners = [
        Vec3::new(-half.x, -half.y, -half.z),
        Vec3::new( half.x, -half.y, -half.z),
        Vec3::new( half.x,  half.y, -half.z),
        Vec3::new(-half.x,  half.y, -half.z),
        Vec3::new(-half.x, -half.y,  half.z),
        Vec3::new( half.x, -half.y,  half.z),
        Vec3::new( half.x,  half.y,  half.z),
        Vec3::new(-half.x,  half.y,  half.z),
    ]
    .map(|p| model.transform_point3(p));
    for (a, b) in CUBE_EDGES {
        out.push(OverlayLine { from: corners[a], to: corners[b], color });
    }
}

fn push_perception_gizmo(
    out: &mut Vec<OverlayLine>,
    wt: &WorldTransform,
    perc: &AiPerception3D,
    runtime: Option<&AiPerceptionRuntime3D>,
) {
    let origin = wt.translation();
    if !origin.is_finite() {
        return;
    }
    let cfg = &perc.config;
    let eye = origin + Vec3::from_array(cfg.eye_offset);
    let forward = wt.to_mat4().transform_vector3(Vec3::NEG_Z).normalize_or_zero();
    let forward = if forward == Vec3::ZERO { Vec3::NEG_Z } else { forward };
    let up = Vec3::Y;
    let right = forward.cross(up).normalize_or_zero();
    let right = if right == Vec3::ZERO { Vec3::X } else { right };

    let target = runtime.and_then(|rt| rt.state.primary_target.as_ref());
    let cone_color = if target.is_some() { PERC_ALERT } else { PERC_IDLE };

    if cfg.vision_enabled && cfg.vision_range.is_finite() && cfg.vision_range > 0.0 {
        let half_rad = cfg.vision_half_angle_deg.clamp(0.0, 180.0).to_radians();
        let range = cfg.vision_range;
        let dir_at = |angle: f32| -> Vec3 {
            let (s, c) = angle.sin_cos();
            (forward * c + right * s).normalize_or_zero()
        };
        let left_end = eye + dir_at(-half_rad) * range;
        let right_end = eye + dir_at(half_rad) * range;
        out.push(OverlayLine { from: eye, to: left_end, color: cone_color });
        out.push(OverlayLine { from: eye, to: right_end, color: cone_color });

        let segs = 12usize;
        let mut prev = left_end;
        for i in 1..=segs {
            let f = i as f32 / segs as f32;
            let angle = -half_rad + 2.0 * half_rad * f;
            let next = eye + dir_at(angle) * range;
            out.push(OverlayLine { from: prev, to: next, color: cone_color });
            prev = next;
        }
    }

    if cfg.peripheral_range.is_finite() && cfg.peripheral_range > 0.0 {
        push_circle(out, eye, Vec3::X, Vec3::Z, cfg.peripheral_range, 12, PERC_PERIPHERAL);
    }
    if cfg.hearing_enabled && cfg.hearing_range.is_finite() && cfg.hearing_range > 0.0 {
        push_circle(out, origin, Vec3::X, Vec3::Z, cfg.hearing_range, 16, PERC_HEARING);
    }
    if let Some(rec) = target {
        let last_pos = Vec3::from_array(rec.last_known_pos);
        if last_pos.is_finite() {
            out.push(OverlayLine { from: eye, to: last_pos, color: PERC_ALERT });
            push_diamond(out, last_pos, 0.25, PERC_ALERT);
        }
    }
}

fn push_vehicle_gizmo(
    out: &mut Vec<OverlayLine>,
    wt: &WorldTransform,
    vehicle: &Vehicle3D,
    runtime: Option<&VehicleRuntime3D>,
) {
    let model = wt.to_mat4();
    if !model.is_finite() {
        return;
    }
    for (idx, wheel) in vehicle.wheels.iter().enumerate() {
        let conn = model.transform_point3(Vec3::from_array(wheel.connection_point));
        let susp_dir = model
            .transform_vector3(Vec3::from_array(wheel.suspension_dir))
            .normalize_or_zero();
        let susp_dir = if susp_dir == Vec3::ZERO { Vec3::NEG_Y } else { susp_dir };
        let axle_local = Vec3::from_array(wheel.axle_axis).normalize_or_zero();
        let axle_local = if axle_local == Vec3::ZERO { Vec3::X } else { axle_local };

        let (len, steer_rad, color) = match runtime.and_then(|rt| rt.wheels.get(idx)) {
            Some(ws) => {
                let c = if ws.grounded { VEH_GROUNDED } else { VEH_AIRBORNE };
                (ws.suspension_length, ws.steer_angle_rad, c)
            }
            None => (wheel.suspension_rest_length, 0.0, VEH_EDIT),
        };
        let hub = conn + susp_dir * len;
        let tip = hub + susp_dir * wheel.radius;
        out.push(OverlayLine { from: conn, to: tip, color });

        let up_axis = -susp_dir;
        let steer_rot = Quat::from_axis_angle(up_axis, -steer_rad);
        let world_axle = steer_rot * model.transform_vector3(axle_local).normalize_or_zero();
        let world_fwd = world_axle.cross(up_axis).normalize_or_zero();
        if world_fwd != Vec3::ZERO {
            push_circle(out, hub, world_fwd, up_axis, wheel.radius, 12, color);
        }
    }
}

fn push_cloth_gizmo(
    out: &mut Vec<OverlayLine>,
    wt: &WorldTransform,
    cloth: &Cloth3D,
    runtime: Option<&ClothRuntime3D>,
) {
    let model = wt.to_mat4();
    if !model.is_finite() {
        return;
    }
    let cols = cloth.columns.clamp(2, 48);
    let rows = cloth.rows.clamp(2, 48);
    let width = if cloth.width.is_finite() { cloth.width.max(0.05) } else { 2.0 };
    let height = if cloth.height.is_finite() { cloth.height.max(0.05) } else { 2.0 };
    let custom_set: HashSet<u32> = cloth.custom_pins.iter().copied().collect();

    if let Some(rt) = runtime {
        for (i, &inv_m) in rt.state.inv_masses.iter().enumerate() {
            if inv_m == 0.0 && let Some(&pos) = rt.state.positions.get(i) {
                push_diamond(out, pos, 0.09, CLOTH_PIN);
            }
        }
    } else {
        for r in 0..rows {
            let v = r as f32 / (rows - 1) as f32;
            let y = -v * height;
            for c in 0..cols {
                let idx = r * cols + c;
                let pinned = match cloth.pin_mode {
                    ClothPinMode::TopEdge => r == 0,
                    ClothPinMode::TopCorners => r == 0 && (c == 0 || c == cols - 1),
                    ClothPinMode::LeftEdge => c == 0,
                    ClothPinMode::FourCorners => (r == 0 || r == rows - 1) && (c == 0 || c == cols - 1),
                    ClothPinMode::None => false,
                    ClothPinMode::Custom => custom_set.contains(&idx),
                };
                if pinned {
                    let u = c as f32 / (cols - 1) as f32;
                    let x = (u - 0.5) * width;
                    let pos = model.transform_point3(Vec3::new(x, y, 0.0));
                    push_diamond(out, pos, 0.09, CLOTH_PIN);
                }
            }
        }
    }

    let wind = Vec3::from_array(cloth.wind_velocity);
    if wind.is_finite() && wind.length_squared() > 1e-4 {
        let center = model.transform_point3(Vec3::new(0.0, -height * 0.5, 0.0));
        let len = (wind.length() * 0.35).clamp(0.35, 3.0);
        let dir = wind.normalize();
        let tip = center + dir * len;
        out.push(OverlayLine { from: center, to: tip, color: CLOTH_WIND });
        let side = dir.cross(Vec3::Y).normalize_or_zero();
        let side = if side == Vec3::ZERO { Vec3::X } else { side };
        let head = 0.16;
        out.push(OverlayLine { from: tip, to: tip - dir * head + side * (head * 0.5), color: CLOTH_WIND });
        out.push(OverlayLine { from: tip, to: tip - dir * head - side * (head * 0.5), color: CLOTH_WIND });
    }
}

fn push_soft_body_gizmo(
    out: &mut Vec<OverlayLine>,
    wt: &WorldTransform,
    soft: &SoftBody3D,
    runtime: Option<&SoftBodyRuntime3D>,
) {
    let model = wt.to_mat4();
    if !model.is_finite() {
        return;
    }
    match soft.shape {
        SoftBodyShape::Box { half_extents, .. } => {
            let half = Vec3::from_array(half_extents).max(Vec3::splat(0.05));
            push_box(out, model, half, SOFT_CAGE);
        }
        SoftBodyShape::Sphere { radius, .. } => {
            let r = if radius.is_finite() { radius.max(0.05) } else { 0.5 };
            if let Some(rt) = runtime
                && !rt.state.positions.is_empty()
            {
                let center = rt.state.center_of_mass();
                if center.is_finite() {
                    push_circle(out, center, Vec3::X, Vec3::Y, r, 16, SOFT_CAGE);
                    push_circle(out, center, Vec3::X, Vec3::Z, r, 16, SOFT_CAGE);
                    push_circle(out, center, Vec3::Y, Vec3::Z, r, 16, SOFT_CAGE);
                }
            } else {
                let center = model.transform_point3(Vec3::ZERO);
                let ax_x = model.transform_vector3(Vec3::X);
                let ax_y = model.transform_vector3(Vec3::Y);
                let ax_z = model.transform_vector3(Vec3::Z);
                push_circle(out, center, ax_x, ax_y, r, 16, SOFT_CAGE);
                push_circle(out, center, ax_x, ax_z, r, 16, SOFT_CAGE);
                push_circle(out, center, ax_y, ax_z, r, 16, SOFT_CAGE);
            }
        }
    }
}

pub(crate) fn append_lines(
    out: &mut Vec<OverlayLine>,
    app: &App,
    state: &EditorState,
    selected: Option<Entity>,
    selected_transform: Option<&WorldTransform>,
) {
    if !state.show_gizmos || state.scene_is_2d {
        return;
    }
    let (Some(entity), Some(wt)) = (selected, selected_transform) else {
        return;
    };
    if let Some(perc) = app.world.get::<AiPerception3D>(entity) {
        push_perception_gizmo(out, wt, perc, app.world.get::<AiPerceptionRuntime3D>(entity));
    }
    if let Some(veh) = app.world.get::<Vehicle3D>(entity) {
        push_vehicle_gizmo(out, wt, veh, app.world.get::<VehicleRuntime3D>(entity));
    }
    if let Some(cloth) = app.world.get::<Cloth3D>(entity) {
        push_cloth_gizmo(out, wt, cloth, app.world.get::<ClothRuntime3D>(entity));
    }
    if let Some(soft) = app.world.get::<SoftBody3D>(entity) {
        push_soft_body_gizmo(out, wt, soft, app.world.get::<SoftBodyRuntime3D>(entity));
    }
}
