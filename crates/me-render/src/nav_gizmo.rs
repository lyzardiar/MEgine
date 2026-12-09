use std::sync::{Arc, Mutex, Weak};

use me_base::{AssetGuid, Vec3};
use me_gpu::{GpuDevice, wgpu::{self, util::DeviceExt}};
use me_nav::{NavMesh3D, NavPathResult3D, NavPathStatus3D};

use crate::{gizmo_mesh::LineVertex, overlay::{emit_aabb_box, emit_circle, overlay_draw, push_line},
    pbr_pipeline::frame_debug_3d::{DebugPipeline, FrameDebug3d}};

const FILL: [f32; 4] = [0.15, 0.62, 0.96, 0.32];
const PORTAL: [f32; 4] = [0.28, 0.78, 1.0, 0.52];
const BOUNDARY: [f32; 4] = [0.05, 0.36, 0.72, 0.92];
const OK: [f32; 4] = [0.34, 0.89, 0.54, 0.95];
const PARTIAL: [f32; 4] = [0.96, 0.65, 0.14, 0.95];
const ERROR: [f32; 4] = [0.94, 0.30, 0.35, 0.90];
const ISLANDS: [[f32; 4]; 6] = [FILL, [0.20, 0.85, 0.55, 0.32], [0.92, 0.60, 0.18, 0.32],
    [0.70, 0.50, 0.97, 0.32], [0.96, 0.43, 0.61, 0.32], [0.18, 0.84, 0.83, 0.32]];

#[derive(Clone, Debug)]
pub struct NavMeshGizmo {
    pub guid: Option<AssetGuid>,
    pub revision: u64,
    pub mesh: Arc<NavMesh3D>,
    pub islands: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavAgentGizmo {
    pub body: Option<NavAgentBodyGizmo>,
    pub path: Option<NavPathGizmo>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavAgentBodyGizmo {
    pub origin: Vec3,
    pub radius: f32,
    pub height: f32,
    pub velocity: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavPathGizmo {
    pub start: Vec3,
    pub goal: Vec3,
    pub extents: Vec3,
    pub result: NavPathResult3D,
}

type Batches = Vec<(wgpu::Buffer, u32)>;

struct MeshBuffers {
    guid: Option<AssetGuid>,
    revision: u64,
    source: Weak<NavMesh3D>,
    fills: [Option<Batches>; 2],
    edges: Batches,
}

#[derive(Default)]
struct Cache {
    mesh: Option<MeshBuffers>,
    agent: Option<(NavAgentGizmo, Batches)>,
}

pub(crate) struct NavGizmoRenderer {
    fill: DebugPipeline,
    lines: DebugPipeline,
    cache: Mutex<Cache>,
}

impl NavGizmoRenderer {
    pub(crate) fn new(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, target: &Option<wgpu::ColorTargetState>,
        depth: Option<wgpu::DepthStencilState>) -> Self {
        let pipeline = |label, topology| DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
            label: None, layout: Some(layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some("vs_line"), compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<LineVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4] })] },
            fragment: Some(wgpu::FragmentState { module: shader, entry_point: Some("fs_line"), compilation_options: Default::default(),
                targets: std::slice::from_ref(target) }),
            primitive: wgpu::PrimitiveState { topology, ..Default::default() }, depth_stencil: depth.clone(),
            multisample: Default::default(), multiview_mask: None, cache: None,
        });
        Self { fill: pipeline("me-render-navmesh-fill", wgpu::PrimitiveTopology::TriangleList),
            lines: pipeline("me-render-navmesh-lines", wgpu::PrimitiveTopology::LineList), cache: Mutex::default() }
    }

    pub(crate) fn draw(&self, gpu: &GpuDevice, pass: &mut wgpu::RenderPass<'_>, uniforms: &wgpu::BindGroup, debug: &mut Option<&mut dyn FrameDebug3d>,
        mesh: Option<&NavMeshGizmo>, agent: Option<&NavAgentGizmo>) -> bool {
        let mut cache = self.cache.lock().expect("navigation overlay cache");
        let mut draw = |pipeline: &DebugPipeline, label, batches: &Batches| {
            pass.set_pipeline(&pipeline.raw);
            pass.set_bind_group(0, uniforms, &[]);
            batches.iter().any(|(buffer, count)| {
                pass.set_vertex_buffer(0, buffer.slice(..));
                overlay_draw(debug, pass, pipeline, label, (0, *count))
            })
        };
        if let Some(desc) = mesh {
            if cache.mesh.as_ref().is_none_or(|cached| cached.guid != desc.guid || cached.revision != desc.revision || cached.source.as_ptr() != Arc::as_ptr(&desc.mesh)) {
                cache.mesh = Some(MeshBuffers { guid: desc.guid, revision: desc.revision, source: Arc::downgrade(&desc.mesh), fills: [None, None],
                    edges: upload(gpu, "me-render-navmesh-edges", &mesh_edges(&desc.mesh), 2) });
            }
            let buffers = cache.mesh.as_mut().expect("initialized navigation mesh buffers");
            let fill = buffers.fills[usize::from(desc.islands)].get_or_insert_with(|| upload(gpu, "me-render-navmesh-fill", &mesh_fill(desc), 3));
            if draw(&self.fill, "navigation mesh", fill) || draw(&self.lines, "navigation portal and boundary edges", &buffers.edges) { return true; }
        }
        if let Some(desc) = agent {
            if cache.agent.as_ref().is_none_or(|(cached, _)| cached != desc) {
                cache.agent = Some((desc.clone(), upload(gpu, "me-render-navmesh-agent-path", &agent_lines(desc), 2)));
            }
            if let Some((_, buffers)) = &cache.agent { return draw(&self.lines, "navigation agent and path", buffers); }
        }
        false
    }
}

fn upload(gpu: &GpuDevice, label: &str, vertices: &[LineVertex], primitive_vertices: usize) -> Batches {
    let per_batch = (gpu.device.limits().max_buffer_size.min(32 * 1024 * 1024) as usize / size_of::<LineVertex>() / primitive_vertices) * primitive_vertices;
    vertices.chunks(per_batch).map(|batch| (gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label), contents: bytemuck::cast_slice(batch), usage: wgpu::BufferUsages::VERTEX,
    }), batch.len() as u32)).collect()
}

fn mesh_fill(desc: &NavMeshGizmo) -> Vec<LineVertex> {
    let baked = desc.mesh.baked();
    let mut out = Vec::with_capacity(baked.triangles.len() * 3);
    for (triangle, &poly_id) in baked.triangles.iter().zip(&baked.triangle_poly_ids) {
        let color = if desc.islands { ISLANDS[baked.polygons[poly_id as usize].island_id as usize % ISLANDS.len()] } else { FILL };
        out.extend(triangle.map(|i| LineVertex { pos: lifted(baked.vertices[i as usize], 0.015).to_array(), color }));
    }
    out
}

fn mesh_edges(mesh: &NavMesh3D) -> Vec<LineVertex> {
    let mut out = Vec::new();
    for (i, poly) in mesh.polygons().iter().enumerate() {
        for (edge, &a) in poly.vertex_indices.iter().enumerate() {
            let (lift, color) = match poly.neighbors[edge] {
                Some(other) if (other as usize) < i => continue,
                Some(_) => (0.016, PORTAL),
                None => (0.017, BOUNDARY),
            };
            let b = poly.vertex_indices[(edge + 1) % poly.vertex_indices.len()];
            push_line(&mut out, lifted(mesh.vertices()[a as usize], lift), lifted(mesh.vertices()[b as usize], lift), color);
        }
    }
    out
}

fn lifted(point: [f32; 3], lift: f32) -> Vec3 { Vec3::from_array(point) + Vec3::Y * lift }

fn agent_lines(gizmo: &NavAgentGizmo) -> Vec<LineVertex> {
    let mut out = Vec::new();
    if let Some(body) = gizmo.body {
        let base = body.origin + Vec3::Y * 0.035;
        cylinder(&mut out, base, body.radius, body.height, OK);
        if body.velocity.length_squared() > 0.001 {
            let end = base + body.velocity * 0.3;
            let side = body.velocity.cross(Vec3::Y).normalize_or_zero() * 0.12;
            let back = body.velocity.normalize_or_zero() * 0.2;
            push_line(&mut out, base, end, OK);
            push_line(&mut out, end, end - back + side, OK);
            push_line(&mut out, end, end - back - side, OK);
        }
    }
    if let Some(path) = &gizmo.path { path_lines(&mut out, path); }
    out
}

fn path_lines(out: &mut Vec<LineVertex>, path: &NavPathGizmo) {
    use NavPathStatus3D::{Complete, InvalidStart, InvalidTarget, NavMeshUnavailable, Partial, Unreachable};
    let lift = Vec3::Y * 0.035;
    let start = path.start + lift;
    let goal = path.goal + lift;
    match path.result.status {
        Complete | Partial => {
            let color = if path.result.status == Complete { OK } else { PARTIAL };
            for pair in path.result.waypoints.windows(2) { push_line(out, pair[0] + lift, pair[1] + lift, color); }
            for &corner in path.result.waypoints.iter().skip(1).take(path.result.waypoints.len().saturating_sub(2)) {
                let center = corner + lift;
                let points = [center + Vec3::X * 0.12, center + Vec3::Z * 0.12, center - Vec3::X * 0.12, center - Vec3::Z * 0.12];
                for i in 0..4 { push_line(out, points[i], points[(i + 1) % 4], color); }
            }
            if let Some(&end) = path.result.waypoints.last() {
                if path.result.status == Complete { ring(out, end + lift, 0.22, OK); }
                else { cylinder(out, end + lift, 0.18, 0.65, PARTIAL); dashed(out, end + lift, goal); cross(out, goal); }
            }
        }
        Unreachable => { ring(out, start, 0.18, OK); dashed(out, start, goal); cross(out, goal); }
        InvalidStart | InvalidTarget => {
            let invalid = if path.result.status == InvalidStart { path.start } else { ring(out, start, 0.12, OK); path.goal };
            emit_aabb_box(out, me_base::Mat4::from_translation(invalid), (-path.extents).to_array(), path.extents.to_array(), ERROR);
            cross(out, invalid + lift);
        }
        NavMeshUnavailable => {}
    }
}

impl NavPathGizmo {
    /// Scene overlay segments in world space, with the RGBA sent to the line renderer.
    pub fn line_segments(&self) -> impl Iterator<Item = ([Vec3; 2], [f32; 4])> {
        let mut vertices = Vec::new();
        path_lines(&mut vertices, self);
        (0..vertices.len()).step_by(2).map(move |i| ([Vec3::from_array(vertices[i].pos), Vec3::from_array(vertices[i + 1].pos)], vertices[i].color))
    }
}

fn ring(out: &mut Vec<LineVertex>, point: Vec3, radius: f32, color: [f32; 4]) { emit_circle(out, point, Vec3::X, Vec3::Z, radius, 24, color); }

fn cylinder(out: &mut Vec<LineVertex>, base: Vec3, radius: f32, height: f32, color: [f32; 4]) {
    let top = base + Vec3::Y * height;
    ring(out, base, radius, color);
    ring(out, top, radius, color);
    for radial in [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z] { push_line(out, base + radial * radius, top + radial * radius, color); }
}

fn cross(out: &mut Vec<LineVertex>, point: Vec3) {
    for diagonal in [Vec3::X + Vec3::Z, Vec3::X - Vec3::Z] { push_line(out, point - diagonal * 0.18, point + diagonal * 0.18, ERROR); }
}

fn dashed(out: &mut Vec<LineVertex>, from: Vec3, to: Vec3) {
    let count = ((to - from).length() / 0.42).ceil().clamp(1.0, 512.0) as u32;
    for i in 0..count {
        push_line(out, from.lerp(to, i as f32 / count as f32), from.lerp(to, (i as f32 + 0.55) / count as f32), ERROR);
    }
}
