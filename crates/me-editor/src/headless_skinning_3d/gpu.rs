use super::{Replay, Report, Result, SIZE};
use image::RgbaImage;
use me_asset::CookedMesh;
use me_base::Vec3;
use me_ecs::Entity;
use me_gpu::{GpuDevice, OffscreenCaptureTarget, wgpu};
use me_render::{DebugViewMode, ExtractedScene, FrameTarget, MeshRenderer, SkinPaletteStatus, pbr_pipeline::frame_debug_3d::{DebugEvent, DebugPass, FrameDebug3d}};
use serde_json::json;
use std::path::Path;

pub(super) struct Readback {
    color: OffscreenCaptureTarget,
    depth: [OffscreenCaptureTarget; 2],
    pack_depth: wgpu::RenderPipeline,
}

#[derive(PartialEq, Eq)]
pub(super) struct Frame {
    pub color: RgbaImage,
    pub depth: RgbaImage,
    pub csm: RgbaImage,
}

impl Readback {
    pub(super) fn new(gpu: &GpuDevice) -> Self {
        let target = || OffscreenCaptureTarget::new(gpu, SIZE[0], SIZE[1]);
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("3D skinning acceptance depth readback"),
            source: wgpu::ShaderSource::Wgsl(r#"
                @group(0) @binding(0) var source: texture_depth_2d;
                @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                    return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
                }
                @fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {
                    let xy = vec2i(p.xy * vec2f(textureDimensions(source)) / vec2f(640.0, 360.0));
                    let depth = textureLoad(source, xy, 0);
                    let packed = u32(round(clamp(depth, 0.0, 1.0) * 65535.0));
                    let bytes = vec2f(f32(packed & 255u), f32(packed >> 8u)) / 255.0;
                    let linear = select(pow((bytes + 0.055) / 1.055, vec2f(2.4)), bytes / 12.92, bytes <= vec2f(0.04045));
                    return vec4f(linear, select(0.0, 0.75, depth < 1.0), 1.0);
                }
            "#.into()),
        });
        let pack_depth = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None, layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        });
        Self { color: target(), depth: [target(), target()], pack_depth }
    }

    pub(super) fn capture(&self, editor: &mut Replay, scene: &ExtractedScene) -> Result<Frame> {
        let mut observer = DepthObserver { target: self, copied: [false; 2] };
        editor.compositor.scene_renderer.render_urp_with_debug(scene, FrameTarget {
            color: &self.color.view, depth: None, size: SIZE, format: self.color.format,
        }, Some(&mut observer));
        if !observer.copied.iter().all(|&copied| copied) { return Err("forward depth or directional shadow attachment was unavailable".into()); }
        let read = |target: &OffscreenCaptureTarget| -> Result<RgbaImage> {
            RgbaImage::from_raw(SIZE[0], SIZE[1], target.readback_rgba8(&editor.gpu)?).ok_or("invalid GPU readback length".into())
        };
        Ok(Frame { color: read(&self.color)?, depth: read(&self.depth[0])?, csm: read(&self.depth[1])? })
    }
}

struct DepthObserver<'a> { target: &'a Readback, copied: [bool; 2] }

impl FrameDebug3d for DepthObserver<'_> {
    fn stopped(&self) -> bool { false }
    fn graph_compiled(&mut self, _: usize) {}
    fn begin_submit(&mut self, _: &'static str) {}
    fn begin_pass(&mut self, _: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> { None }
    fn event(&mut self, _: DebugEvent) {}
    fn end_submit(&mut self, _: &mut wgpu::CommandEncoder) {}

    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: &DebugPass<'_>) {
        let index = match pass.label { "forward_pbr_pass" => 0, "shadow_csm_pass" => 1, _ => return };
        let Some(depth) = pass.depth.as_ref().filter(|depth| depth.can_sample()) else { return };
        self.copied[index] = true;
        let pipeline = &self.target.pack_depth;
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth.view) }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.target.depth[index].view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })], ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

pub(super) fn shared_mesh(editor: &mut Replay, [a, b]: [Entity; 2], report: &mut Report, id: &str) -> bool {
    let renderer = &mut editor.compositor.scene_renderer;
    let scene = editor.app.world.resource::<ExtractedScene>();
    let extracted = [a, b].map(|entity| scene.draws.iter().find(|draw| draw.entity == entity).and_then(|draw| draw.skin).map(|skin| skin.skin_info()));
    let ids = [a, b].map(|entity| editor.app.world.get::<MeshRenderer>(entity).map(|mesh| mesh.mesh_id));
    let telemetry = [a, b].map(|entity| renderer.skin_instance_telemetry(entity));
    let streams = telemetry.map(|value| value.and_then(|value| value.skin_stream_offset_bytes));
    let mesh_bytes = renderer.skin_vertex_bytes_used();
    let mut slices = extracted;
    slices.sort_unstable();
    let pass = ids[0].is_some() && ids[0] == ids[1] && mesh_bytes == 32 * 24
        && slices == [Some([1, 2, 0, 0]), Some([3, 2, 0, 0])]
        && streams[0].is_some() && streams[0] == streams[1]
        && telemetry.iter().zip(extracted).all(|(value, expected)| value.is_some_and(|draw| draw.status == SkinPaletteStatus::Skinned && Some(draw.skin_info) == expected));
    report.check(id, pass, json!({"mesh_id": ids, "skin_info": extracted, "stream_offset": streams, "skin_bytes": mesh_bytes}));
    pass
}

pub(super) fn static_reference(editor: &mut Replay, scene: &mut ExtractedScene, entity: Entity, mesh: &CookedMesh, bent: bool) -> Result {
    // Independent 90-degree analytic reference geometry, rendered again by the GPU via Slot 0.
    let mut mesh = mesh.clone();
    if bent {
        for vertex in &mut mesh.vertices {
            let [x, y, z] = vertex.position;
            let tip = x * 0.5;
            let root = 1.0 - tip;
            vertex.position = [x * root + (1.0 - y) * tip, y * root + (x - 1.0) * tip, z];
            let blend = |[x, y, z]: [f32; 3]| Vec3::new(x * root - y * tip, y * root + x * tip, z).normalize();
            let [nx, ny, nz] = vertex.normal;
            vertex.normal = blend([nx, ny, nz * (root * root + tip * tip)]).to_array();
            vertex.tangent = blend(vertex.tangent[..3].try_into()?).extend(vertex.tangent[3]).to_array();
        }
    }
    let draw = scene.draws.iter_mut().find(|draw| draw.entity == entity).ok_or("missing reference draw")?;
    draw.mesh_id = editor.compositor.scene_renderer.upload_mesh(&mesh).ok_or("static reference mesh upload failed")?;
    draw.skin = None;
    Ok(())
}

pub(super) fn changed(a: &RgbaImage, b: &RgbaImage, tolerance: u8) -> usize {
    a.pixels().zip(b.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(&a, b)| a.abs_diff(b) > tolerance)).count()
}

fn depth(p: &image::Rgba<u8>) -> u16 { u16::from_le_bytes([p[0], p[1]]) }

fn depth_changed(a: &RgbaImage, b: &RgbaImage, tolerance: u16) -> usize {
    a.pixels().zip(b.pixels()).filter(|(a, b)| depth(a).abs_diff(depth(b)) > tolerance).count()
}

pub(super) fn compare_frames(editor: &mut Replay, gpu: &Readback, rest: &ExtractedScene, bent: &ExtractedScene, f0: &Frame, f30: &Frame,
    entity: Entity, mesh: &CookedMesh, output: &Path, report: &mut Report) -> Result {
    let mut paths = Vec::new();
    for (id, frame) in [("F0", f0), ("F30", f30)] {
        for (label, image) in [("editor", &frame.color), ("depth", &frame.depth), ("csm", &frame.csm)] {
            let path = output.join(format!("MultiInstance-{id}-{label}.png"));
            image.save(&path)?;
            paths.push(path);
        }
    }
    let sun0 = directional_frame(editor, gpu, rest)?;
    let sun30 = directional_frame(editor, gpu, bent)?;
    for (id, frame) in [("F0", &sun0), ("F30", &sun30)] {
        let path = output.join(format!("MultiInstance-{id}-direct.png"));
        frame.color.save(&path)?;
        paths.push(path);
    }
    probes(bent, f0, f30, [&sun0, &sun30], report);
    let mut reference = bent.clone();
    static_reference(editor, &mut reference, entity, mesh, true)?;
    let expected = gpu.capture(editor, &reference)?;
    let depth_delta = depth_changed(&f0.depth, &f30.depth, 4);
    let csm_delta = depth_changed(&f0.csm, &f30.csm, 4);
    let depth_mismatch = depth_changed(&expected.depth, &f30.depth, 4);
    let csm_mismatch = depth_changed(&expected.csm, &f30.csm, 4);
    report.check("gpu-main-depth", depth_delta > 100 && depth_mismatch <= 20, json!({"changed_f0_f30": depth_delta, "reference_mismatch": depth_mismatch}));
    report.check("gpu-csm-no-residual", csm_delta > 100 && csm_mismatch <= 20, json!({"changed_f0_f30": csm_delta, "reference_mismatch": csm_mismatch}));

    let mut disabled = bent.clone();
    disabled.draws.iter_mut().filter(|draw| draw.entity == entity).for_each(|draw| draw.skin = None);
    let disabled = gpu.capture(editor, &disabled)?;
    report.check("gpu-disabled-equals-f0", disabled == *f0, json!({"changed_color": changed(&disabled.color, &f0.color, 0),
        "changed_depth": depth_changed(&disabled.depth, &f0.depth, 0), "changed_csm": depth_changed(&disabled.csm, &f0.csm, 0)}));

    let mut wire = bent.clone();
    wire.debug_mode = DebugViewMode::ShadedWireframe;
    reference.debug_mode = wire.debug_mode;
    let actual_wire = gpu.capture(editor, &wire)?;
    let expected_wire = gpu.capture(editor, &reference)?;
    let overlay = changed(&actual_wire.color, &f30.color, 4);
    let mismatch = changed(&actual_wire.color, &expected_wire.color, 6);
    let wire_path = output.join("MultiInstance-F30-shaded-wire.png");
    actual_wire.color.save(&wire_path)?;
    paths.push(wire_path);
    report.evidence.insert("gameplay_readbacks".into(), json!(paths));
    let wire_depth_mismatch = depth_changed(&actual_wire.depth, &expected_wire.depth, 4);
    report.check("gpu-wire-attached", overlay > 100 && mismatch <= 80 && wire_depth_mismatch <= 20,
        json!({"wire_overlay_pixels": overlay, "reference_mismatch": mismatch, "reference_depth_mismatch": wire_depth_mismatch}));
    let ground = rest.draws.iter().find(|draw| draw.mesh_id == 2).ok_or("static ground draw missing")?;
    report.check("builtin-static-slot0", ground.skin.is_none() && editor.compositor.scene_renderer.mesh_skin_joint_count(ground.mesh_id).is_none(), json!(ground.mesh_id));
    Ok(())
}

// The light only modulates the direct PBR term. Separate it from ambient, IBL and
// post effects just as Player --dark-room does, without changing the normal replay.
fn directional_frame(editor: &mut Replay, gpu: &Readback, scene: &ExtractedScene) -> Result<Frame> {
    let mut direct = scene.clone();
    direct.env = me_render::SceneEnvironment {
        ambient_intensity: 0.0, ibl_intensity: 0.0, bloom_enabled: false, ssao_enabled: false, ..Default::default()
    };
    direct.pipeline.fallback_directional_light = false;
    direct.pipeline.render_scale = 1.0;
    direct.pipeline.additional_light_shadows = true;
    gpu.capture(editor, &direct)
}

fn bent_receiver_z() -> f32 {
    // At x = 1.5, the F0 front lower edge (y = 0, z = 0.2) hides
    // ground behind the eye ray through it. The F0 upper back edge
    // (y = 0.4, z = -0.2) casts the far end of the rest shadow.
    // Their midpoint lies on visible lit ground inside the F30 tip shadow.
    let silhouette = 5.2 - (5.2 - 0.2) * (3.2 + 1.0) / 3.2;
    let rest_shadow = -0.2 - (0.4 + 1.0) * (0.6 / 0.8);
    (silhouette + rest_shadow) * 0.5
}

fn on_receiver(samples: [f32; 2], projected: f32) -> bool {
    // D16 packing plus up to one raster row between a rounded probe and
    // its pixel centre (about 1.55 depth codes per row on this ground plane).
    samples.into_iter().all(|v| (v - projected).abs() <= 3.0 / 65535.0)
}

fn directional_shadow(values: [f64; 2], ground: [f64; 2], expected: [bool; 2]) -> bool {
    (0..2).all(|i| ground[i] > 0.0 && if expected[i] {
        values[i] <= 0.65 * ground[i]
    } else {
        (values[i] - ground[i]).abs() <= 0.12 * ground[i]
    })
}

fn cyan_pose(color: [u8; 4], sun: [u8; 4], depths: [f32; 2], surface: f32, occupied: bool) -> bool {
    // ACES compresses bright sRGB differences. Check display-linear chroma in
    // the production capture and the original byte contrast in isolated light.
    let linear = |byte| {
        let x = f64::from(byte) / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    let cyan = linear(color[1].min(color[2])) - linear(color[0]) > 50.0 / 255.0;
    let direct_cyan = sun[1].min(sun[2]).saturating_sub(sun[0]) > 50;
    cyan == occupied && direct_cyan == occupied && if occupied {
        on_receiver(depths, surface)
    } else {
        depths.into_iter().all(|z| z > surface + 3.0 / 65535.0)
    }
}

fn probes(scene: &ExtractedScene, f0: &Frame, f30: &Frame, direct: [&Frame; 2], report: &mut Report) {
    let red = |[r, g, b, _]: [u8; 4]| r.saturating_sub(g) > 60 && r.saturating_sub(b) > 60;
    let luma = |[r, g, b, _]: [u8; 4]| f64::from(r) * 0.2126 + f64::from(g) * 0.7152 + f64::from(b) * 0.0722;
    let ground = [f0, f30].map(|frame| luma(frame.color.get_pixel(320, 266).0));
    let sun_ground = direct.map(|frame| luma(frame.color.get_pixel(320, 266).0));
    let lit = |value: f64, reference: f64| (value - reference).abs() <= 0.12 * reference;
    for (index, (name, [x, y], world)) in [
        ("A_body_red", [246, 178], [-1.0, 0.2, 0.2]),
        ("B_bent_cyan", [438, 137], [1.5, 0.8, 0.2]),
        ("B_rest_void", [477, 178], [2.1, 0.2, 0.2]),
        ("A_shadow_dark", [261, 205], [-1.0, -1.0, -0.90]),
        ("B_shadow_bent", [404, 191], [1.5, -1.0, bent_receiver_z()]),
        ("B_shadow_void", [443, 205], [2.1, -1.0, -0.90]),
        ("Ground_lit_ref", [320, 266], [0.0, -1.0, 0.60]),
    ].into_iter().enumerate() {
        let a = f0.color.get_pixel(x, y).0;
        let b = f30.color.get_pixel(x, y).0;
        let l = [luma(a), luma(b)];
        let p = scene.camera.proj * scene.camera.view * Vec3::from_array(world).extend(1.0);
        let projection = [(p.x / p.w * 0.5 + 0.5) * SIZE[0] as f32, (0.5 - p.y / p.w * 0.5) * SIZE[1] as f32];
        let read_depth = |frame: &Frame| f32::from(depth(frame.depth.get_pixel(x, y))) / 65535.0;
        let device_depth = [f0, f30].map(read_depth);
        let sun_depth = direct.map(read_depth);
        let sun_rgb = direct.map(|frame| frame.color.get_pixel(x, y).0);
        let sun = sun_rgb.map(luma);
        let aligned = (projection[0] - x as f32).abs() <= 1.0 && (projection[1] - y as f32).abs() <= 1.0;
        let receiver = aligned && on_receiver(device_depth, p.z / p.w) && on_receiver(sun_depth, p.z / p.w);
        let pass = match index {
            0 => red(a) && red(b),
            1 | 2 => aligned && (0..2).all(|i| {
                let occupied = (index == 1) == (i == 1);
                cyan_pose([a, b][i], sun_rgb[i], [device_depth[i], sun_depth[i]], p.z / p.w, occupied)
                    && (occupied || (lit(l[i], ground[i]) && lit(sun[i], sun_ground[i])))
            }),
            3..=5 => {
                let expected = [[true, true], [false, true], [true, false]][index - 3];
                receiver && directional_shadow(sun, sun_ground, expected) && (0..2).all(|i| {
                    if expected[i] { l[i] < ground[i] && !lit(l[i], ground[i]) } else { lit(l[i], ground[i]) }
                })
            }
            _ => receiver && l[0] > 0.0 && lit(l[1], l[0]) && sun[0] > 0.0 && lit(sun[1], sun[0]),
        };
        report.check(name, pass, json!({"pixel": [x, y], "f0": a, "f30": b, "luma": l, "ground_luma": ground,
            "directional_rgba": sun_rgb, "directional_luma": sun, "directional_ground_luma": sun_ground, "directional_depth": sun_depth,
            "specified_world": world, "world_projected_pixel": projection, "world_projected_depth": p.z / p.w, "gpu_depth": device_depth}));
    }
}

#[test]
fn skin_cyan_pose_requires_both_colors_and_matching_depth() {
    let bar = [187, 228, 233, 255];
    let sun = [117, 191, 199, 255];
    let ground = [230, 233, 237, 255];
    let z = 0.992;
    assert!(cyan_pose(bar, sun, [z; 2], z, true));
    assert!(cyan_pose(ground, ground, [0.995; 2], z, false));
    assert!(!cyan_pose(ground, sun, [z; 2], z, true));
    assert!(!cyan_pose(bar, ground, [z; 2], z, true));
    assert!(!cyan_pose(bar, sun, [z, 0.995], z, true));
    assert!(!cyan_pose(ground, ground, [z, 0.995], z, false));
    assert!(!cyan_pose(bar, sun, [0.995; 2], z, false));
}

#[test]
fn skin_shadow_receiver_excludes_foreground_and_residual_shadows() {
    let z = bent_receiver_z();
    // Intersect eye-to-receiver at the front face. Both arms have y >= 0.
    let front_y = |z: f32| 3.2 - (3.2 + 1.0) * (5.2 - 0.2) / (5.2 - z);
    assert!(front_y(-1.55) > 0.0 && front_y(z) < 0.0);
    // A ray toward the sun misses the rest bar at its top and hits the
    // bent bar between the elbow and tip at x=1.5, z=0.
    assert!(z + (0.4 + 1.0) * 0.6 / 0.8 < -0.2);
    assert!((0.3..1.2).contains(&(-1.0 - z * 0.8 / 0.6)));
    assert!(!on_receiver([0.992508, 0.994705], 0.994705));
    assert!(!on_receiver([0.994705, 0.992508], 0.994705));
    let ground = [100.0; 2];
    assert!(directional_shadow([100.0, 65.0], ground, [false, true]));
    assert!(!directional_shadow([100.0, 66.0], ground, [false, true]));
    assert!(!directional_shadow([65.0, 65.0], ground, [true, false]));
    assert!(!directional_shadow([65.0, 87.0], ground, [true, false]));
    assert!(!directional_shadow([0.0; 2], [0.0; 2], [true, true]));
}
