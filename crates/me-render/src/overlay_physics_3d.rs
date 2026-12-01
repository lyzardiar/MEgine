use crate::gizmo_mesh::LineVertex;
use crate::pbr_pipeline::frame_debug_3d::DebugPipeline;
use me_base::{Quat, Vec3};
use me_gpu::{GpuDevice, wgpu};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug)]
pub enum ColliderOutlineShape3D {
    Box(Vec3),
    Sphere(f32),
    Capsule { axis: usize, half_height: f32, radius: f32 },
    Segment { to: Vec3, color: [f32; 4] },
}

#[derive(Clone, Copy, Debug)]
pub struct ColliderOutline3D {
    pub shape: ColliderOutlineShape3D,
    pub center: Vec3,
    pub rotation: Quat,
    pub sensor: bool,
    pub selected: bool,
}

pub(super) fn line_pipeline(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, target: &Option<wgpu::ColorTargetState>,
    label: &'static str, depth: Option<wgpu::DepthStencilState>) -> DebugPipeline {
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<LineVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
    })];
    DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
        label: None, layout: Some(layout),
        vertex: wgpu::VertexState { module: shader, entry_point: Some(if depth.is_some() { "vs_line_depth_biased" } else { "vs_line" }),
            compilation_options: Default::default(), buffers: &buffers },
        fragment: Some(wgpu::FragmentState { module: shader, entry_point: Some("fs_line"),
            compilation_options: Default::default(), targets: std::slice::from_ref(target) }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::LineList, ..Default::default() },
        depth_stencil: depth, multisample: Default::default(), multiview_mask: None, cache: None,
    })
}

pub(super) fn emit(outlines: &[ColliderOutline3D], out: &mut Vec<LineVertex>, ghost: bool, limit: usize) {
    for outline in outlines {
        if ghost && !outline.selected { continue; }
        let alpha = if ghost { 0.22 } else if outline.selected { 0.95 } else { 0.60 };
        let color = if outline.sensor { [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, alpha] } else { [87.0 / 255.0, 227.0 / 255.0, 137.0 / 255.0, alpha] };
        let start = out.len();
        let mut stroke = |points: &[Vec3], closed: bool| stroke(out, outline, points, closed, color);
        match outline.shape {
            ColliderOutlineShape3D::Segment { to, mut color } => {
                color[3] *= alpha;
                if out.len() + 2 <= limit { out.extend([LineVertex { pos: outline.center.to_array(), color }, LineVertex { pos: to.to_array(), color }]); }
            }
            ColliderOutlineShape3D::Box(extents) => {
                let [x, y, z] = extents.to_array();
                for (axis, other) in [(0, [1, 2]), (1, [0, 2]), (2, [0, 1])] {
                    for (a, b) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                        let size = [x, y, z];
                        let mut p = [0.0; 3];
                        p[axis] = -size[axis]; p[other[0]] = a * size[other[0]]; p[other[1]] = b * size[other[1]];
                        let mut q = p; q[axis] = size[axis];
                        stroke(&[Vec3::from_array(p), Vec3::from_array(q)], false);
                    }
                }
            }
            ColliderOutlineShape3D::Sphere(radius) => {
                for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
                    stroke(&circle(Vec3::ZERO, u, v, radius), true);
                }
            }
            ColliderOutlineShape3D::Capsule { axis, half_height, radius } => {
                let axes = [Vec3::X, Vec3::Y, Vec3::Z];
                let along = axes[axis % 3];
                let u = axes[(axis + 1) % 3];
                let v = axes[(axis + 2) % 3];
                if half_height == 0.0 {
                    for (a, b) in [(u, v), (u, along), (v, along)] { stroke(&circle(Vec3::ZERO, a, b, radius), true); }
                } else {
                    let end = along * half_height;
                    for side in [u, v, -u, -v] { stroke(&[-end + side * radius, end + side * radius], false); }
                    for sign in [-1.0, 1.0] {
                        let center = end * sign;
                        stroke(&circle(center, u, v, radius), true);
                        for side in [u, v] {
                            let arc: [Vec3; 17] = std::array::from_fn(|i| {
                                let angle = (i as f32 / 8.0 - 1.0) * FRAC_PI_2;
                                center + (along * (angle.cos() * sign) + side * angle.sin()) * radius
                            });
                            stroke(&arc, false);
                        }
                    }
                }
            }
        }
        if out.len() > limit { out.truncate(start); break; }
    }
}

fn circle(center: Vec3, u: Vec3, v: Vec3, radius: f32) -> [Vec3; 48] {
    std::array::from_fn(|i| { let angle = i as f32 * TAU / 48.0; center + (u * angle.cos() + v * angle.sin()) * radius })
}

fn stroke(out: &mut Vec<LineVertex>, outline: &ColliderOutline3D, points: &[Vec3], closed: bool, color: [f32; 4]) {
    let segments = points.len() - usize::from(!closed);
    let edge = |i: usize| (points[i], points[(i + 1) % points.len()]);
    let mut push = |point: Vec3| out.push(LineVertex { pos: (outline.center + outline.rotation * point).to_array(), color });
    if !outline.sensor {
        for i in 0..segments { let (a, b) = edge(i); push(a); push(b); }
        return;
    }
    let length: f32 = (0..segments).map(|i| { let (a, b) = edge(i); a.distance(b) }).sum();
    if length <= 0.0 || !length.is_finite() { return; }
    let periods = if closed { 18.0 } else if points.len() > 2 { 9.0 } else { (length / 0.18).round().clamp(3.0, 32.0) };
    let period = length / periods;
    let mut distance = 0.0;
    for i in 0..segments {
        let (a, b) = edge(i);
        let size = a.distance(b);
        if size <= 0.0 { continue; }
        let end = distance + size;
        let first = (distance / period).floor() as usize;
        let last = (end / period).floor() as usize;
        for dash in first..=last {
            let dash_start = dash as f32 * period;
            let lo = distance.max(dash_start);
            let hi = end.min(dash_start + period * 0.58);
            if hi > lo { push(a.lerp(b, (lo - distance) / size)); push(a.lerp(b, (hi - distance) / size)); }
        }
        distance = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physics_3d_outline_preserves_pose_and_sensor_dash_gaps() {
        let outline = ColliderOutline3D { shape: ColliderOutlineShape3D::Box(Vec3::new(1.0, 2.0, 3.0)),
            center: Vec3::new(4.0, 5.0, 6.0), rotation: Quat::from_rotation_z(FRAC_PI_2), sensor: false, selected: true };
        let mut solid = Vec::new();
        emit(&[outline], &mut solid, false, 4096);
        assert_eq!(solid.len(), 24);
        assert!(solid.iter().all(|v| v.color == [87.0 / 255.0, 227.0 / 255.0, 137.0 / 255.0, 0.95]));
        let (lo, hi) = solid.iter().map(|v| Vec3::from_array(v.pos)).fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p), hi.max(p)));
        assert!(lo.abs_diff_eq(Vec3::new(2.0, 4.0, 3.0), 1e-5));
        assert!(hi.abs_diff_eq(Vec3::new(6.0, 6.0, 9.0), 1e-5));

        let mut sensor = Vec::new();
        emit(&[ColliderOutline3D { sensor: true, ..outline }], &mut sensor, false, 4096);
        assert!(sensor.len() > solid.len());
        assert!(sensor.iter().all(|v| v.color == [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.95]));
        let distance = |line: &[LineVertex]| line.chunks_exact(2)
            .map(|pair| Vec3::from_array(pair[0].pos).distance(Vec3::from_array(pair[1].pos))).sum::<f32>();
        assert!((distance(&sensor) / distance(&solid) - 0.58).abs() < 1e-5);
        sensor.clear();
        emit(&[outline, ColliderOutline3D { selected: false, ..outline }], &mut sensor, true, 4096);
        assert_eq!(sensor.len(), 24);
        assert!(sensor.iter().all(|v| v.color[3] == 0.22));
    }

    #[test]
    fn physics_3d_outline_capsules_touch_each_axes_expected_extents() {
        for axis in 0..3 {
            let outline = ColliderOutline3D { shape: ColliderOutlineShape3D::Capsule { axis, half_height: 2.0, radius: 0.5 },
                center: Vec3::ZERO, rotation: Quat::IDENTITY, sensor: false, selected: false };
            let mut vertices = Vec::new();
            emit(&[outline], &mut vertices, false, 4096);
            let mut expected = [0.5; 3];
            expected[axis] = 2.5;
            let max = vertices.iter().map(|v| Vec3::from_array(v.pos).abs()).fold(Vec3::ZERO, Vec3::max);
            assert!(max.abs_diff_eq(Vec3::from_array(expected), 1e-5));
            assert!(vertices.iter().all(|v| v.color[3] == 0.60));
        }
    }
}
