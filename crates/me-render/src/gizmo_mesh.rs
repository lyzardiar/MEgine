//! Solid 3D Unity-style Transform Gizmo mesh generator:
//! - Move (`W`): thick 3D cylindrical shafts, 16-segment cones, 3 translucent planar drag squares + borders, center sphere
//! - Rotate (`E`): subtle trackball sphere, 3 smooth 3D torus rings with Unity front-hemisphere brightness, outer screen ring
//! - Scale (`R`): thick 3D cylindrical shafts, solid tip cubes, central white uniform-scale cube.

use crate::gizmo::{GizmoAxis, GizmoMode};
use bytemuck::{Pod, Zeroable};
use me_base::{Quat, Vec3};
use std::f32::consts::TAU;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct SolidVertex {
    pub(crate) pos: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct LineVertex {
    pub(crate) pos: [f32; 3],
    pub(crate) color: [f32; 4],
}

const COL_X: [f32; 4] = [0.95, 0.27, 0.22, 0.98];
const COL_Y: [f32; 4] = [0.30, 0.84, 0.36, 0.98];
const COL_Z: [f32; 4] = [0.22, 0.54, 0.98, 0.98];
const COL_HI: [f32; 4] = [1.00, 0.90, 0.18, 1.00];
const COL_WHITE: [f32; 4] = [0.92, 0.94, 0.97, 0.96];

fn axis_color(axis: GizmoAxis, active: Option<GizmoAxis>) -> [f32; 4] {
    if active == Some(axis) {
        return COL_HI;
    }
    match axis {
        GizmoAxis::X | GizmoAxis::YZ => COL_X,
        GizmoAxis::Y | GizmoAxis::XZ => COL_Y,
        GizmoAxis::Z | GizmoAxis::XY => COL_Z,
        GizmoAxis::All => COL_WHITE,
    }
}

/// Emit Unity-grade solid 3D gizmo triangles and helper border lines, painter-sorted back-to-front.
pub(crate) fn emit_unity_gizmo(
    tris: &mut Vec<SolidVertex>,
    lines: &mut Vec<LineVertex>,
    mode: GizmoMode,
    (origin, rot): (Vec3, Quat),
    scale: f32,
    camera_pos: Vec3,
    active: Option<GizmoAxis>,
    planar: bool,
) {
    if mode == GizmoMode::View {
        return;
    }
    let s = scale.max(0.15);
    let ax_x = (rot * Vec3::X).normalize_or_zero();
    let ax_y = (rot * Vec3::Y).normalize_or_zero();
    let ax_z = (rot * Vec3::Z).normalize_or_zero();
    let view_dir = (camera_pos - origin).normalize_or_zero();

    match mode {
        GizmoMode::View => {}
        GizmoMode::Translate => {
            // 3 planar drag squares (XY, XZ, YZ)
            for (plane_ax, u, v, base_col) in [
                (GizmoAxis::XY, ax_x, ax_y, COL_Z),
                (GizmoAxis::XZ, ax_x, ax_z, COL_Y),
                (GizmoAxis::YZ, ax_y, ax_z, COL_X),
            ] {
                let is_hi = active == Some(plane_ax);
                let fill = if is_hi {
                    [COL_HI[0], COL_HI[1], COL_HI[2], 0.56]
                } else {
                    [base_col[0], base_col[1], base_col[2], 0.26]
                };
                let edge = if is_hi { COL_HI } else { [base_col[0], base_col[1], base_col[2], 0.88] };
                let p00 = origin + (u + v) * (s * 0.22);
                let p10 = origin + u * (s * 0.44) + v * (s * 0.22);
                let p11 = origin + (u + v) * (s * 0.44);
                let p01 = origin + u * (s * 0.22) + v * (s * 0.44);
                push_unlit_quad(tris, p00, p10, p11, p01, fill);
                push_line(lines, p00, p10, edge);
                push_line(lines, p10, p11, edge);
                push_line(lines, p11, p01, edge);
                push_line(lines, p01, p00, edge);
            }
            // Center pivot sphere
            emit_sphere(tris, origin, s * 0.055, 10, 6, axis_color(GizmoAxis::All, active));
            // 3 cylindrical shafts + 3 solid 16-segment arrow cones
            for (ax, dir, u, v) in [
                (GizmoAxis::X, ax_x, ax_y, ax_z),
                (GizmoAxis::Y, ax_y, ax_z, ax_x),
                (GizmoAxis::Z, ax_z, ax_x, ax_y),
            ] {
                let col = axis_color(ax, active);
                let shaft_start = origin + dir * (s * 0.04);
                let shaft_end = origin + dir * (s * 0.82);
                let tip = origin + dir * (s * 1.12);
                emit_cylinder(tris, shaft_start, shaft_end, (u, v), s * 0.024, 12, col);
                emit_cone(tris, shaft_end, tip, (u, v), s * 0.088, 16, col);
            }
        }
        GizmoMode::Rotate => {
            let r = s * crate::gizmo::AXIS_RING_RADIUS;
            if planar {
                let color = axis_color(GizmoAxis::Z, active);
                let tube = if active == Some(GizmoAxis::Z) { 0.028 } else { 0.020 };
                emit_torus_ring(tris, origin, ax_x, ax_y, r, s * tube, 48, 8, view_dir, color);
                return;
            }
            // Subtle Unity trackball glass sphere
            emit_sphere(tris, origin, r * 0.97, 20, 12, [0.55, 0.60, 0.68, 0.09]);
            // 3 smooth 3D torus rings with Unity front-hemisphere brightness
            for (ax, u, v) in [
                (GizmoAxis::X, ax_y, ax_z),
                (GizmoAxis::Y, ax_x, ax_z),
                (GizmoAxis::Z, ax_x, ax_y),
            ] {
                let col = axis_color(ax, active);
                let tube_r = if active == Some(ax) { s * 0.028 } else { s * 0.020 };
                emit_torus_ring(tris, origin, u, v, r, tube_r, 48, 8, view_dir, col);
            }
            // Outer screen-aligned white horizon ring
            let ref_up = if view_dir.y.abs() > 0.95 { Vec3::X } else { Vec3::Y };
            let su = view_dir.cross(ref_up).normalize_or_zero();
            let sv = su.cross(view_dir).normalize_or_zero();
            let (width, color) = if active == Some(GizmoAxis::All) {
                (0.021, COL_HI)
            } else { (0.012, [0.90, 0.92, 0.96, 0.50]) };
            emit_torus_ring(tris, origin, su, sv, s * crate::gizmo::VIEW_RING_RADIUS, s * width, 48, 6, view_dir, color);
        }
        GizmoMode::Scale => {
            // Central uniform-scale white cube
            let center_col = axis_color(GizmoAxis::All, active);
            emit_cube(tris, origin, ax_x, ax_y, ax_z, s * 0.095, center_col);
            // 3 cylindrical shafts + solid tip cubes
            for (ax, dir, u, v) in [
                (GizmoAxis::X, ax_x, ax_y, ax_z),
                (GizmoAxis::Y, ax_y, ax_z, ax_x),
                (GizmoAxis::Z, ax_z, ax_x, ax_y),
            ] {
                let col = axis_color(ax, active);
                if planar && ax == GizmoAxis::Z { continue; }
                let shaft_start = origin + dir * (s * 0.08);
                let shaft_end = origin + dir * (s * 0.88);
                let cube_center = origin + dir * (s * 0.94);
                emit_cylinder(tris, shaft_start, shaft_end, (u, v), s * 0.024, 12, col);
                emit_cube(tris, cube_center, ax_x, ax_y, ax_z, s * 0.075, col);
            }
        }
    }

    // Painter-sort gizmo triangles back-to-front relative to camera for clean self-occlusion & alpha
    let tri_count = tris.len() / 3;
    if tri_count > 1 {
        let mut order: Vec<(f32, usize)> = (0..tri_count)
            .map(|i| {
                let a = Vec3::from_array(tris[i * 3].pos);
                let b = Vec3::from_array(tris[i * 3 + 1].pos);
                let c = Vec3::from_array(tris[i * 3 + 2].pos);
                let centroid = (a + b + c) * (1.0 / 3.0);
                // Keep transparent sphere slightly behind handles when distances tie
                let alpha_bias = if tris[i * 3].color[3] < 0.25 { 0.5 } else { 0.0 };
                ((centroid - camera_pos).length_squared() + alpha_bias, i)
            })
            .collect();
        me_base::sort::sort_by(&mut order, |a, b| b.0.total_cmp(&a.0));
        let mut sorted = Vec::with_capacity(tris.len());
        for (_, idx) in order {
            sorted.push(tris[idx * 3]);
            sorted.push(tris[idx * 3 + 1]);
            sorted.push(tris[idx * 3 + 2]);
        }
        *tris = sorted;
    }
}

fn push_line(out: &mut Vec<LineVertex>, a: Vec3, b: Vec3, color: [f32; 4]) {
    out.push(LineVertex { pos: a.to_array(), color });
    out.push(LineVertex { pos: b.to_array(), color });
}

fn push_tri(out: &mut Vec<SolidVertex>, vertices: [(Vec3, Vec3); 3], color: [f32; 4]) {
    for (pos, normal) in vertices {
        out.push(SolidVertex { pos: pos.to_array(), normal: normal.to_array(), color });
    }
}

fn push_unlit_quad(out: &mut Vec<SolidVertex>, p00: Vec3, p10: Vec3, p11: Vec3, p01: Vec3, color: [f32; 4]) {
    let z = Vec3::ZERO;
    push_tri(out, [(p00, z), (p10, z), (p11, z)], color);
    push_tri(out, [(p00, z), (p11, z), (p01, z)], color);
}

fn emit_cylinder(
    out: &mut Vec<SolidVertex>,
    start: Vec3,
    end: Vec3,
    (u, v): (Vec3, Vec3),
    radius: f32,
    segs: usize,
    color: [f32; 4],
) {
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let n0 = (u * a0.cos() + v * a0.sin()).normalize_or_zero();
        let n1 = (u * a1.cos() + v * a1.sin()).normalize_or_zero();
        let p00 = start + n0 * radius;
        let p01 = start + n1 * radius;
        let p10 = end + n0 * radius;
        let p11 = end + n1 * radius;
        push_tri(out, [(p00, n0), (p10, n0), (p11, n1)], color);
        push_tri(out, [(p00, n0), (p11, n1), (p01, n1)], color);
    }
}

fn emit_cone(
    out: &mut Vec<SolidVertex>,
    base: Vec3,
    tip: Vec3,
    (u, v): (Vec3, Vec3),
    radius: f32,
    segs: usize,
    color: [f32; 4],
) {
    let axis = (tip - base).normalize_or_zero();
    let h = (tip - base).length().max(1e-4);
    let slope = radius / h;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let r0 = (u * a0.cos() + v * a0.sin()).normalize_or_zero();
        let r1 = (u * a1.cos() + v * a1.sin()).normalize_or_zero();
        let n0 = (r0 + axis * slope).normalize_or_zero();
        let n1 = (r1 + axis * slope).normalize_or_zero();
        let nt = ((n0 + n1) * 0.5).normalize_or_zero();
        let b0 = base + r0 * radius;
        let b1 = base + r1 * radius;
        push_tri(out, [(b0, n0), (tip, nt), (b1, n1)], color);
        // Base cap
        push_tri(out, [(base, -axis), (b1, -axis), (b0, -axis)], color);
    }
}

fn emit_cube(
    out: &mut Vec<SolidVertex>,
    center: Vec3,
    ax_x: Vec3,
    ax_y: Vec3,
    ax_z: Vec3,
    half: f32,
    color: [f32; 4],
) {
    for (n, u, v) in [
        (ax_x, ax_y, ax_z),
        (-ax_x, ax_z, ax_y),
        (ax_y, ax_z, ax_x),
        (-ax_y, ax_x, ax_z),
        (ax_z, ax_x, ax_y),
        (-ax_z, ax_y, ax_x),
    ] {
        let fc = center + n * half;
        let p00 = fc - u * half - v * half;
        let p10 = fc + u * half - v * half;
        let p11 = fc + u * half + v * half;
        let p01 = fc - u * half + v * half;
        push_tri(out, [(p00, n), (p10, n), (p11, n)], color);
        push_tri(out, [(p00, n), (p11, n), (p01, n)], color);
    }
}

fn emit_sphere(
    out: &mut Vec<SolidVertex>,
    center: Vec3,
    radius: f32,
    lon_segs: usize,
    lat_segs: usize,
    color: [f32; 4],
) {
    for la in 0..lat_segs {
        let t0 = (la as f32 / lat_segs as f32) * std::f32::consts::PI;
        let t1 = ((la + 1) as f32 / lat_segs as f32) * std::f32::consts::PI;
        for lo in 0..lon_segs {
            let p0 = (lo as f32 / lon_segs as f32) * TAU;
            let p1 = ((lo + 1) as f32 / lon_segs as f32) * TAU;
            let dir = |t: f32, p: f32| Vec3::new(t.sin() * p.cos(), t.cos(), t.sin() * p.sin());
            let n00 = dir(t0, p0);
            let n10 = dir(t0, p1);
            let n01 = dir(t1, p0);
            let n11 = dir(t1, p1);
            let v00 = center + n00 * radius;
            let v10 = center + n10 * radius;
            let v01 = center + n01 * radius;
            let v11 = center + n11 * radius;
            push_tri(out, [(v00, n00), (v01, n01), (v11, n11)], color);
            push_tri(out, [(v00, n00), (v11, n11), (v10, n10)], color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_torus_ring(
    out: &mut Vec<SolidVertex>,
    center: Vec3,
    u: Vec3,
    v: Vec3,
    r_major: f32,
    r_minor: f32,
    ring_segs: usize,
    tube_segs: usize,
    view_dir: Vec3,
    color: [f32; 4],
) {
    let normal_axis = u.cross(v).normalize_or_zero();
    for i in 0..ring_segs {
        let a0 = (i as f32 / ring_segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / ring_segs as f32) * TAU;
        let rad0 = (u * a0.cos() + v * a0.sin()).normalize_or_zero();
        let rad1 = (u * a1.cos() + v * a1.sin()).normalize_or_zero();
        let c0 = center + rad0 * r_major;
        let c1 = center + rad1 * r_major;

        // Unity front-hemisphere opacity: fade ring segments behind gizmo center smoothly
        let mid_rad = ((rad0 + rad1) * 0.5).normalize_or_zero();
        let front = ((mid_rad.dot(view_dir) + 0.12) / 0.30).clamp(0.0, 1.0);
        let seg_col = [color[0], color[1], color[2], color[3] * (0.16 + 0.84 * front)];

        for j in 0..tube_segs {
            let b0 = (j as f32 / tube_segs as f32) * TAU;
            let b1 = ((j + 1) as f32 / tube_segs as f32) * TAU;
            let n00 = (rad0 * b0.cos() + normal_axis * b0.sin()).normalize_or_zero();
            let n01 = (rad0 * b1.cos() + normal_axis * b1.sin()).normalize_or_zero();
            let n10 = (rad1 * b0.cos() + normal_axis * b0.sin()).normalize_or_zero();
            let n11 = (rad1 * b1.cos() + normal_axis * b1.sin()).normalize_or_zero();
            push_tri(out, [(c0 + n00 * r_minor, n00), (c1 + n10 * r_minor, n10), (c1 + n11 * r_minor, n11)], seg_col);
            push_tri(out, [(c0 + n00 * r_minor, n00), (c1 + n11 * r_minor, n11), (c0 + n01 * r_minor, n01)], seg_col);
        }
    }
}
