use me_anim::{SkinMatrices, SkinMatrixGpu};
use me_app::{App, CorePlugin};
use me_asset::{CookedMesh, CookedVertex, gltf_skin::{CookedJoint, CookedJointPose, CookedSkin, SkinVertexData}};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_gpu::resources::MegaBuffer;
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugEventKind, DebugPass, FrameDebug3d};
use me_render::{CanvasOverlay, DebugViewMode, ExtractedDirLight, ExtractedPointLight, ExtractedScene, FrameTarget, MeshRenderer, RenderPlugin, SceneRenderer, ShadowCastingMode, SkinMeshKey, SkinPaletteStatus, SkinnedMesh3D};

const SIZE: [u32; 2] = [640, 360];
const SUN: Vec3 = Vec3::new(0.0, -0.8, -0.6);
const A: Vec3 = Vec3::new(-2.5, 0.2, 0.0);
const B: Vec3 = Vec3::new(0.5, 0.2, 0.0);
const ROOT: SkinMatrixGpu = SkinMatrixGpu::IDENTITY;

fn bar() -> (CookedMesh, Vec<SkinVertexData>) {
    let corners = [(-0.2, -0.2), (0.2, -0.2), (0.2, 0.2), (-0.2, 0.2)];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for edge in 0..4 {
        let (y0, z0) = corners[edge];
        let (y1, z1) = corners[(edge + 1) % 4];
        let normal = Vec3::new(0.0, z1 - z0, y0 - y1).normalize();
        let base = vertices.len() as u32;
        for x in [0.0, 1.0, 2.0] {
            for (y, z) in [(y0, z0), (y1, z1)] {
                vertices.push(CookedVertex { position: [x, y, z], normal: normal.to_array(), uv: [0.0; 2], tangent: [1.0, 0.0, 0.0, 1.0] });
            }
        }
        for i in [base, base + 2] {
            indices.extend([i, i + 1, i + 2, i + 1, i + 3, i + 2]);
        }
    }
    for (x, sign) in [(0.0, -1.0), (2.0, 1.0)] {
        let base = vertices.len() as u32;
        for (y, z) in corners {
            vertices.push(CookedVertex { position: [x, y, z], normal: [sign, 0.0, 0.0], uv: [0.0; 2], tangent: [0.0, 1.0, 0.0, 1.0] });
        }
        if sign > 0.0 {
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    let weights = vertices.iter().map(|vertex| {
        let tip = vertex.position[0] * 0.5;
        SkinVertexData { joints: [0, 1, 0, 0], weights: [1.0 - tip, tip, 0.0, 0.0] }
    }).collect();
    (CookedMesh {
        vertices, indices, aabb_min: [0.0, -0.2, -0.2], aabb_max: [2.0, 0.2, 0.2],
        sphere_center: [1.0, 0.0, 0.0], sphere_radius: 1.1,
    }, weights)
}

fn bent_reference(mesh: &CookedMesh) -> CookedMesh {
    let mut mesh = mesh.clone();
    for vertex in &mut mesh.vertices {
        let [x, y, z] = vertex.position;
        let tip = x * 0.5;
        vertex.position = [x * (1.0 - tip) + (1.0 - y) * tip, y * (1.0 - tip) + (x - 1.0) * tip, z];
        let rotate_blend = |v: [f32; 3]| Vec3::new(v[0] * (1.0 - tip) - v[1] * tip, v[1] * (1.0 - tip) + v[0] * tip, v[2]);
        let [nx, ny, nz] = vertex.normal;
        vertex.normal = rotate_blend([nx, ny, nz * ((1.0 - tip).powi(2) + tip.powi(2))]).normalize().to_array();
        let t = rotate_blend(vertex.tangent[..3].try_into().unwrap()).normalize();
        vertex.tangent = t.extend(vertex.tangent[3]).to_array();
    }
    mesh
}

struct Trace<'a> {
    pass: String,
    events: Vec<(String, DebugEvent)>,
    draw_events: bool,
    depth_pipeline: &'a wgpu::RenderPipeline,
    depth_captures: [&'a OffscreenCaptureTarget; 3],
    depth_written: [bool; 3],
}

impl FrameDebug3d for Trace<'_> {
    fn stopped(&self) -> bool { false }
    fn captures_draw_events(&self) -> bool { self.draw_events }
    fn graph_compiled(&mut self, _: usize) {}
    fn begin_submit(&mut self, _: &'static str) {}
    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.pass = pass.label.to_owned();
        None
    }
    fn event(&mut self, event: DebugEvent) { self.events.push((self.pass.clone(), event)); }
    fn end_submit(&mut self, _: &mut wgpu::CommandEncoder) {}
    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: &DebugPass<'_>) {
        let index = match pass.label {
            "forward_pbr_pass" => 0,
            "shadow_csm_pass" => 1,
            "shadow_local_pass[0]" => 2,
            _ => return,
        };
        self.depth_written[index] = true;
        let depth = pass.depth.as_ref().expect("production depth attachment");
        assert!(depth.can_sample());
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &self.depth_pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth.view) }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.depth_captures[index].view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(self.depth_pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn depth_pipeline(gpu: &GpuDevice) -> wgpu::RenderPipeline {
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("skin-test-depth-readback"),
        source: wgpu::ShaderSource::Wgsl(r#"
            @group(0) @binding(0) var source: texture_depth_2d;
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
            }
            @fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {
                let px = vec2i(p.xy * vec2f(textureDimensions(source)) / vec2f(640.0, 360.0));
                let depth = textureLoad(source, px, 0);
                // Encode 16 depth bits into two linear channels; preserve a visible silhouette in blue.
                let packed = u32(round(clamp(depth, 0.0, 1.0) * 65535.0));
                let bytes = vec2f(f32(packed & 255u), f32(packed >> 8u)) / 255.0;
                let linear = select(pow((bytes + 0.055) / 1.055, vec2f(2.4)), bytes / 12.92, bytes <= vec2f(0.04045));
                return vec4f(linear, select(0.0, 0.75, depth < 1.0), 1.0);
            }
        "#.into()),
    });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None, layout: None,
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())],
        }),
        primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
    })
}

fn spawn_arm(app: &mut App, mesh_id: u32, position: Vec3, base_color: [f32; 4], palette: Vec<SkinMatrixGpu>, guid: AssetGuid) -> Entity {
    app.world.spawn((
        MeshRenderer { mesh_id, base_color, roughness: 0.9, ..Default::default() },
        LocalTransform::from_translation(position), WorldTransform::IDENTITY,
        SkinnedMesh3D { model_guid: Some(guid), ..Default::default() },
        SkinMatrices { palette, ..Default::default() },
    )).id()
}

fn extracted(app: &mut App) -> ExtractedScene {
    app.tick(1.0 / 60.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    let eye = Vec3::new(0.0, 3.2, 5.2);
    scene.camera.position = eye;
    scene.camera.view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, -0.2, -0.4), Vec3::Y);
    scene.camera.proj = glam::camera::rh::proj::directx::perspective(45.0_f32.to_radians(), SIZE[0] as f32 / SIZE[1] as f32, 0.05, 50.0);
    scene.dir_light = Some(ExtractedDirLight { source: None, cast_shadows: true, direction: SUN, color: Vec3::ONE, intensity: 3.2, ..Default::default() });
    scene.env.ambient_intensity = 0.45;
    scene.env.ibl_intensity = 0.05;
    scene.env.bloom_enabled = false;
    scene.pipeline.additional_light_shadows = false;
    scene.pipeline.main_light_shadow_resolution = me_render::ShadowResolution::Res2048;
    scene
}

fn pixel(image: &[u8], point: [usize; 2]) -> [u8; 4] {
    let i = (point[1] * SIZE[0] as usize + point[0]) * 4;
    image[i..i + 4].try_into().unwrap()
}

fn project(scene: &ExtractedScene, world: Vec3) -> [usize; 2] {
    let p = scene.camera.proj * scene.camera.view * world.extend(1.0);
    [((p.x / p.w * 0.5 + 0.5) * SIZE[0] as f32) as usize, ((0.5 - p.y / p.w * 0.5) * SIZE[1] as f32) as usize]
}

fn changed(a: &[u8], b: &[u8], tolerance: u8) -> usize {
    a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).filter(|(a, b)| a.iter().zip(*b).any(|(&a, &b)| a.abs_diff(b) > tolerance)).count()
}

fn save_capture(name: &str, rgba: &[u8]) {
    if let Some(path) = std::env::var_os("ME_SKIN_CAPTURE_DIR") {
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        let mut bytes = format!("P6\n{} {}\n255\n", SIZE[0], SIZE[1]).into_bytes();
        bytes.extend(rgba.as_chunks::<4>().0.iter().flat_map(|px| px[..3].iter().copied()));
        std::fs::write(path.join(format!("{name}.ppm")), bytes).unwrap();
    }
}

#[test]
fn gpu_skinning_3d_shared_geometry_followed_by_forward_depth_wire_and_shadows() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
    println!("adapter={} backend={:?} software={}", gpu.caps.adapter_name, gpu.caps.backend, gpu.caps.is_software);
    if std::env::var_os("ME_REQUIRE_HARDWARE_GPU").is_some() {
        assert!(!gpu.caps.is_software);
    }
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let depths = std::array::from_fn::<_, 3, _>(|_| OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]));
    let frame_target = || FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format };
    let depth_pipeline = depth_pipeline(&gpu);
    let mut renderer = SceneRenderer::new(gpu.clone(), target.format);
    let capture_with_mode = |scene: &ExtractedScene, renderer: &mut SceneRenderer, label: &str, draw_events| {
        let mut trace = Trace { pass: String::new(), events: Vec::new(), draw_events, depth_pipeline: &depth_pipeline, depth_captures: depths.each_ref(), depth_written: [false; 3] };
        renderer.render_urp_with_debug(scene, frame_target(), Some(&mut trace));
        let color = target.readback_rgba8(&gpu).unwrap();
        let depth = depths.each_ref().map(|depth| depth.readback_rgba8(&gpu).unwrap());
        save_capture(label, &color);
        (color, depth, trace.events, trace.depth_written)
    };
    let capture = |scene: &ExtractedScene, renderer: &mut SceneRenderer, label: &str| {
        let (color, depth, events, _) = capture_with_mode(scene, renderer, label, true);
        (color, depth, events)
    };
    let (mesh, weights) = bar();
    let guid = AssetGuid([0x53; 16]);
    let path = "Models/TwoJointBar.glb";
    let key = SkinMeshKey::new(None, path, 0);
    let joint = |node_index, parent| CookedJoint {
        name: format!("Joint {node_index}"), parent, inverse_bind_matrix: ROOT.cols,
        rest_pose: CookedJointPose { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] },
    };
    let skin = CookedSkin {
        vertices: weights.clone(),
        joints: vec![joint(0, None), joint(1, Some(0))],
        clips: Vec::new(),
    };
    let mut limited = MegaBuffer::new(&gpu, 3 * 48, 16);
    let triangle = [0, 1, 2];
    let triangle_skin = bytemuck::cast_slice(&weights[..3]);
    assert!(limited.allocate_skinned_mesh(&gpu, &mesh.vertices[..3], triangle_skin, &triangle, &[0, 1, 1, 2, 2, 0]).is_none());
    assert_eq!(limited.cursors(), (0, 0));
    assert_eq!(limited.skin_vertex_bytes_used(), 0);
    assert!(limited.skin_vertex_buffer().is_none());
    assert!(limited.allocate_mesh(&gpu, bytemuck::bytes_of(&mesh.vertices[0]), 48, &[]).is_some());
    assert!(limited.allocate_skinned_mesh(&gpu, &mesh.vertices[..3], triangle_skin, &triangle, &[]).is_none());
    assert_eq!(limited.cursors(), (48, 0));
    assert_eq!(limited.skin_vertex_bytes_used(), 0);
    let mut bad = weights.clone();
    bad[0].weights = [0.8, 0.8, 0.0, 0.0];
    assert!(renderer.upload_skinned_mesh(key.clone(), "Invalid", None, &mesh, bytemuck::cast_slice(&bad), 2).is_none());
    assert!(renderer.upload_skinned_mesh(key.clone(), "Truncated", None, &mesh, &[0; 24], 2).is_none());
    assert_eq!(renderer.skin_vertex_bytes_used(), 0);
    let mesh_id = renderer.upload_named_skin_mesh("TwoJointBar", Some(path.into()), &mesh, &skin).unwrap();
    assert_eq!(renderer.upload_named_skin_mesh("TwoJointBar", Some(path.replace('/', "\\")), &mesh, &skin), Some(mesh_id));
    assert_eq!(renderer.skin_vertex_bytes_used(), weights.len() as u64 * 24);
    assert_eq!(renderer.all_meshes().len(), 7);
    assert_eq!(renderer.skin_palette_capacity(), (4096, 65536));

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let a = spawn_arm(&mut app, mesh_id, A, [0.90, 0.15, 0.15, 1.0], vec![ROOT; 2], guid);
    let b = spawn_arm(&mut app, mesh_id, B, [0.15, 0.75, 0.90, 1.0], vec![ROOT; 2], guid);
    let floor = app.world.spawn((
        MeshRenderer { mesh_id: 2, base_color: [0.75, 0.75, 0.75, 1.0], roughness: 0.9, cast_shadows: ShadowCastingMode::Off, ..Default::default() },
        LocalTransform::from_translation(Vec3::NEG_Y), WorldTransform::IDENTITY,
    )).id();
    let mut rest = extracted(&mut app);
    rest.pipeline.additional_light_shadows = true;
    rest.point_lights = vec![ExtractedPointLight { position: Vec3::new(1.0, 5.0, 2.5), color: Vec3::ONE, intensity: 7.0, range: 9.0 }];
    let (f0, d0, _) = capture(&rest, &mut renderer, "f0");
    let pick = |app: &mut App, renderer: &SceneRenderer, x, y| {
        let ray = me_ecs::Ray3 { origin: Vec3::new(x, y, 3.0), direction: Vec3::NEG_Z };
        renderer.pick_entity_ray_exact(&mut app.world, ray, |e| e == a || e == b)
    };
    assert_eq!(pick(&mut app, &renderer, 2.1, 0.2).unwrap().entity, b);
    assert!(pick(&mut app, &renderer, 1.5, 0.9).is_none());

    let tip = SkinMatrixGpu::from_mat4(Mat4::from_translation(Vec3::X) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2) * Mat4::from_translation(Vec3::NEG_X));
    let bounds = renderer.mesh_metadata(mesh_id).unwrap().skin_bounds.as_ref().unwrap();
    let (center, size) = bounds.transformed(Mat4::from_translation(A), &[ROOT; 2]).unwrap();
    assert!(center.abs_diff_eq(A + Vec3::X, 1e-5) && size.abs_diff_eq(Vec3::new(2.0, 0.4, 0.4), 1e-5));
    let (center, size) = bounds.transformed(Mat4::from_translation(B), &[ROOT, tip]).unwrap();
    assert!(center.abs_diff_eq(Vec3::new(1.1, 0.6, 0.0), 1e-5) && size.abs_diff_eq(Vec3::new(1.2, 1.2, 0.4), 1e-5));
    assert!(bounds.transformed(Mat4::IDENTITY, &[ROOT]).is_none());
    assert!(renderer.mesh_metadata(0).unwrap().skin_bounds.is_none());
    app.world.get_mut::<SkinMatrices>(b).unwrap().palette[1] = tip;
    let mut bent = extracted(&mut app);
    bent.pipeline.additional_light_shadows = true;
    bent.point_lights.clone_from(&rest.point_lights);
    let (f30, d30, events) = capture(&bent, &mut renderer, "f30");
    let hit = pick(&mut app, &renderer, 1.5, 0.9).unwrap();
    assert_eq!(hit.entity, b);
    assert!((hit.distance - 2.8).abs() < 1e-4 && hit.point.abs_diff_eq(Vec3::new(1.5, 0.9, 0.2), 1e-4));
    assert!(pick(&mut app, &renderer, 2.1, 0.2).is_none(), "vacated bind pose");
    assert!(pick(&mut app, &renderer, 0.75, 0.9).is_none(), "empty corner inside posed AABB");
    assert_eq!(pick(&mut app, &renderer, -0.9, 0.2).unwrap().entity, a);
    let ray = me_ecs::Ray3 { origin: Vec3::new(1.5, 0.9, 3.0), direction: Vec3::NEG_Z };
    assert!(renderer.pick_entity_ray_exact(&mut app.world, ray, |e| e != b).is_none());
    let a_telemetry = renderer.skin_instance_telemetry(a).unwrap();
    let b_telemetry = renderer.skin_instance_telemetry(b).unwrap();
    assert_eq!(a_telemetry.skin_info, [1, 2, 0, 0]);
    assert_eq!(b_telemetry.skin_info, [3, 2, 0, 0]);
    assert_eq!(b_telemetry.palette_range(), 3..5);
    assert_eq!(a_telemetry.skin_stream_offset_bytes, b_telemetry.skin_stream_offset_bytes);
    assert_eq!(a_telemetry.mesh_id, b_telemetry.mesh_id);
    assert_eq!(bent.skin_matrices[0].cols, ROOT.cols);
    assert_eq!(bent.skin_matrices[4].cols, tip.cols);
    for (label, stage) in [("forward_pbr_pass", "pbr_opaque"), ("shadow_csm_pass", "shadow_caster"), ("shadow_local_pass[0]", "shadow_caster")] {
        let draws: Vec<_> = events.iter().filter(|(pass, event)| pass == label && event.stage == stage && event.mesh.is_some_and(|mesh| mesh.mesh_id == mesh_id)).collect();
        let local_shadow = label == "shadow_local_pass[0]";
        assert_eq!(draws.len(), if local_shadow { 12 } else { 2 }, "{label}");
        if local_shadow {
            // Full draw capture submits each skinned caster to all six faces.
            for entity in [a, b] {
                assert_eq!(draws.iter().filter(|(_, event)| event.mesh.unwrap().entity == entity).count(), 6, "{label} {entity:?}");
            }
        }
        for (_, event) in draws {
            let mesh = event.mesh.unwrap();
            assert_eq!(mesh.skin_stream_offset_bytes, Some(0));
            assert!(event.pipeline.unwrap().label.contains("skinned"));
            assert!(matches!(event.kind, DebugEventKind::DrawIndexed { instances, .. } if instances == (mesh.obj_idx, mesh.obj_idx + 1)));
        }
    }
    let floor_draw = events.iter().find_map(|(_, event)| event.mesh.filter(|mesh| mesh.entity == floor).map(|mesh| (event, mesh))).unwrap();
    assert_eq!(floor_draw.0.pipeline.unwrap().label, "me-render-pbr-pipe");
    assert_eq!(floor_draw.1.skin_stream_offset_bytes, None);
    let depth_delta = std::array::from_fn::<_, 3, _>(|i| changed(&d0[i], &d30[i], 2));
    assert!(depth_delta.into_iter().all(|delta| delta > 100), "{depth_delta:?}");
    for (i, label) in ["main-depth", "directional-depth", "local-depth"].into_iter().enumerate() {
        save_capture(&format!("{label}-f0"), &d0[i]);
        save_capture(&format!("{label}-f30"), &d30[i]);
    }
    println!("mesh={mesh_id}, skin bytes={}, A={:?}, B={:?}, depth changed pixels={depth_delta:?}", renderer.skin_vertex_bytes_used(), a_telemetry.skin_info, b_telemetry.skin_info);

    let probes = [
        ("A_body_red", Vec3::new(-1.0, 0.2, 0.2)), ("B_bent_cyan", Vec3::new(1.5, 0.8, 0.2)), ("B_rest_void", Vec3::new(2.1, 0.2, 0.2)),
        ("A_shadow_dark", Vec3::new(-1.0, -1.0, -0.90)), ("B_shadow_bent", Vec3::new(1.6, -1.0, -1.32)), ("B_shadow_void", Vec3::new(2.1, -1.0, -0.90)),
        ("Ground_lit_ref", Vec3::new(0.0, -1.0, 0.60)),
    ].map(|(name, world)| {
        let p = project(&bent, world);
        let (before, after) = (pixel(&f0, p), pixel(&f30, p));
        println!("{name} {p:?}: {:?} -> {:?}", &before[..3], &after[..3]);
        (before, after)
    });
    let [red_arm, cyan_bend, cyan_rest, a_shadow, b_shadow, b_shadow_void, ground] = probes;
    let red = |p: [u8; 4]| p[0].saturating_sub(p[1]) > 60 && p[0].saturating_sub(p[2]) > 60;
    let cyan = |p: [u8; 4]| p[1].saturating_sub(p[0]) > 50 && p[2].saturating_sub(p[0]) > 50;
    let luma = |p: [u8; 4]| f32::from(p[0]) * 0.2126 + f32::from(p[1]) * 0.7152 + f32::from(p[2]) * 0.0722;
    let shadow = |p, r| luma(p) <= 0.65 * luma(r);
    let lit = |p, r| (luma(p) - luma(r)).abs() <= 0.12 * luma(r);
    assert!(red(red_arm.0) && red(red_arm.1) && red_arm.0 == red_arm.1);
    assert!(!cyan(cyan_bend.0) && cyan(cyan_bend.1));
    assert!(cyan(cyan_rest.0) && !cyan(cyan_rest.1));
    assert!(shadow(a_shadow.0, ground.0) && shadow(a_shadow.1, ground.1));
    assert!(lit(b_shadow.0, ground.0) && shadow(b_shadow.1, ground.1));
    assert!(shadow(b_shadow_void.0, ground.0) && lit(b_shadow_void.1, ground.1));
    assert_eq!(ground.0, ground.1);

    let mut shadow_inside = rest.clone();
    shadow_inside.draws.retain(|draw| draw.entity == b || draw.entity == floor);
    // The bind pose lies strictly inside the point light's +X face.
    shadow_inside.point_lights[0].position = Vec3::new(-1.0, 1.1, 0.0);
    let mut shadow_outside = shadow_inside.clone();
    let [start, count, _, _] = shadow_inside.draws.iter().find(|draw| draw.entity == b).unwrap().skin.unwrap().skin_info();
    assert_eq!(count, 2);
    // Move both joints while keeping the instance transform and bind-pose bounds fixed.
    let away = SkinMatrixGpu::from_mat4(Mat4::from_translation(Vec3::X * 256.0));
    shadow_outside.skin_matrices[start as usize..(start + count) as usize].fill(away);
    let (inside_color, inside_depth, _, written) = capture_with_mode(&shadow_inside, &mut renderer, "shadow-inside-full", true);
    assert_eq!(written, [true; 3], "initial full depth readbacks");
    let (outside_color, outside_depth, _, written) = capture_with_mode(&shadow_outside, &mut renderer, "shadow-outside-full", true);
    assert_eq!(written, [true; 3], "outside full depth readbacks");
    for i in 1..3 {
        assert!(inside_depth[i].as_chunks::<4>().0.iter().any(|px| px[2] != 0), "inside shadow depth {i}");
        assert!(outside_depth[i].as_chunks::<4>().0.iter().all(|px| px[2] == 0), "outside shadow depth {i}");
    }
    let poses = [
        ("shadow-inside", &shadow_inside, &inside_color, &inside_depth),
        ("shadow-outside", &shadow_outside, &outside_color, &outside_depth),
        ("shadow-return", &shadow_inside, &inside_color, &inside_depth),
    ];
    for (label, scene, expected_color, expected_depth) in poses {
        let (color, depth, events, written) = capture_with_mode(scene, &mut renderer, &format!("{label}-passes"), false);
        assert!(events.is_empty() && written == [true; 3], "{label}: passes-only depth readbacks {written:?}");
        assert_eq!(changed(&color, expected_color, 0), 0, "{label}: passes-only color");
        for i in 1..3 {
            assert_eq!(changed(&depth[i], &expected_depth[i], 0), 0, "{label}: shadow depth {i}");
        }
    }

    // A full capture invalidates the cache before the independent production sequence.
    let mut shadow_off = shadow_inside.clone();
    shadow_off.draws.iter_mut().find(|draw| draw.entity == b).unwrap().render_flags[2] = 0.0;
    let (unshadowed, _, _) = capture(&shadow_off, &mut renderer, "shadow-off-full");
    assert!(changed(&inside_color, &unshadowed, 3) > 0, "the fixture must receive visible shadows");
    let [inside_stats, outside_stats, return_stats] = poses.map(|(label, scene, expected_color, _)| {
        let stats = renderer.render_frame(scene, frame_target(), CanvasOverlay::default()).geometry.unwrap();
        let color = target.readback_rgba8(&gpu).unwrap();
        assert_eq!(changed(&color, expected_color, 0), 0, "{label}: production color");
        println!("{label}: {stats:?}");
        stats
    });
    assert!(inside_stats.shadow_instances > 0 && inside_stats.culled_shadow_instances >= 5);
    assert_eq!((outside_stats.shadow_draws, outside_stats.shadow_instances), (0, 0));
    assert!(outside_stats.reused_shadow_views >= 5, "unchanged point faces must be reused on exit");
    assert!(return_stats.shadow_instances > 0 && return_stats.reused_shadow_views >= 5, "return pose must render while reusing unchanged point faces");

    let reference_rest_id = renderer.upload_mesh(&mesh).unwrap();
    let reference_bent_id = renderer.upload_mesh(&bent_reference(&mesh)).unwrap();
    let mut reference = bent.clone();
    for draw in &mut reference.draws {
        if let Some(id) = if draw.entity == a { Some(reference_rest_id) } else if draw.entity == b { Some(reference_bent_id) } else { None } {
            draw.mesh_id = id;
            draw.skin = None;
        }
    }
    let (expected, expected_depth, _) = capture(&reference, &mut renderer, "f30-cpu-reference");
    let render_delta = changed(&expected, &f30, 3);
    let depth_error = std::array::from_fn::<_, 3, _>(|i| changed(&expected_depth[i], &d30[i], 6));
    println!("CPU reference color changed pixels (tolerance 3): {render_delta}; depth mismatches (tolerance 6): {depth_error:?}");
    assert!(render_delta <= 20, "GPU positions, normals, shadows must match the independently deformed mesh");
    assert!(depth_error.into_iter().all(|count| count <= 20), "{depth_error:?}");

    let scale = Vec3::new(1.8, 0.6, 1.2);
    let mut scaled_mesh = bent_reference(&mesh);
    for vertex in &mut scaled_mesh.vertices {
        vertex.position = (Vec3::from_array(vertex.position) * scale).to_array();
        vertex.normal = (Vec3::from_array(vertex.normal) / scale).normalize().to_array();
        let tangent = Vec3::new(vertex.tangent[0], vertex.tangent[1], vertex.tangent[2]);
        vertex.tangent = (tangent * scale).normalize().extend(vertex.tangent[3]).to_array();
    }
    let scaled_id = renderer.upload_mesh(&scaled_mesh).unwrap();
    let mut scaled_scene = bent.clone();
    scaled_scene.debug_mode = DebugViewMode::Normal;
    scaled_scene.draws.iter_mut().find(|draw| draw.entity == b).unwrap().model *= Mat4::from_scale(scale);
    reference.debug_mode = DebugViewMode::Normal;
    reference.draws.iter_mut().find(|draw| draw.entity == b).unwrap().mesh_id = scaled_id;
    let (normals, _, _) = capture(&scaled_scene, &mut renderer, "f30-nonuniform-normals");
    let (expected_normals, _, _) = capture(&reference, &mut renderer, "f30-nonuniform-reference");
    let normal_delta = changed(&normals, &expected_normals, 3);
    assert!(normal_delta <= 20, "inverse-transpose normal reference mismatch: {normal_delta}");
    let tilted_normal = renderer.upload_normal_rgba(1, 1, &[216, 170, 213, 255]);
    assert_ne!(tilted_normal, 0);
    for scene in [&mut scaled_scene, &mut reference] {
        scene.draws.iter_mut().find(|draw| draw.entity == b).unwrap().emissive[3] = tilted_normal as f32;
    }
    let (mapped, _, _) = capture(&scaled_scene, &mut renderer, "f30-tangent-normal-map");
    let (expected_mapped, _, _) = capture(&reference, &mut renderer, "f30-tangent-reference");
    let tangent_delta = changed(&mapped, &expected_mapped, 3);
    assert!(changed(&mapped, &normals, 3) > 100, "normal map must exercise the tangent basis");
    assert!(tangent_delta <= 20, "skinned tangent basis reference mismatch: {tangent_delta}");

    let mut debug_scene = bent.clone();
    debug_scene.debug_mode = DebugViewMode::ShadedWireframe;
    debug_scene.draws.iter_mut().find(|draw| draw.entity == b).unwrap().tex_extra[3] = 1.0;
    let (wire, _, events) = capture(&debug_scene, &mut renderer, "f30-shaded-wire");
    assert!(changed(&wire, &f30, 4) > 100);
    assert!(events.iter().any(|(_, event)| event.stage == "wireframe" && event.mesh.is_some_and(|mesh| mesh.entity == b && mesh.skin_info == [3, 2, 0, 0])));
    assert!(events.iter().any(|(_, event)| event.pipeline.is_some_and(|p| p.label == "me-render-pbr-skinned-2s-pipe")));
    assert!(events.iter().any(|(_, event)| event.pipeline.is_some_and(|p| p.label == "me-render-shadow-skinned-2s-pipe")));
    debug_scene.debug_mode = DebugViewMode::Normal;
    debug_scene.draws.iter_mut().find(|draw| draw.entity == b).unwrap().render_flags[3] = 1.0;
    let (_, _, events) = capture(&debug_scene, &mut renderer, "f30-normal-transparent");
    assert!(events.iter().any(|(_, event)| event.pipeline.is_some_and(|p| p.label == "me-render-pbr-skinned-trans-pipe" && !p.depth_write)));

    debug_scene = bent.clone();
    debug_scene.point_lights = (0..8).map(|i| ExtractedPointLight {
        position: Vec3::new(i as f32 - 3.0, 5.0, 2.5), color: Vec3::ONE, intensity: 7.0, range: 9.0,
    }).collect();
    let (_, _, events) = capture(&debug_scene, &mut renderer, "f30-eight-local-lights");
    for i in 0..8 {
        assert!(events.iter().any(|(pass, event)| pass == &format!("shadow_local_pass[{i}]")
            && event.mesh.is_some_and(|mesh| mesh.entity == b && mesh.skin_info == [3, 2, 0, 0])));
    }
    println!("nonuniform normal/tangent mismatches (tolerance 3): {normal_delta}/{tangent_delta}; eight local shadow layers encoded");

    let mut large = mesh.clone();
    large.vertices.resize(3000, mesh.vertices[0]);
    let mut large_weights = weights.clone();
    large_weights.resize(3000, weights[0]);
    let large_key = SkinMeshKey::new(None, "Models/LargeBar.glb", 0);
    assert!(renderer.upload_skinned_mesh(large_key, "LargeBar", None, &large, bytemuck::cast_slice(&large_weights), 2).is_some());
    assert_eq!(renderer.skin_vertex_bytes_used(), (weights.len() + large_weights.len()) as u64 * 24);
    let (after_growth, _, _) = capture(&bent, &mut renderer, "f30-after-buffer-growth");
    assert_eq!(changed(&f30, &after_growth, 0), 0, "growing Slot 1 preserves the earlier mesh stream");

    let mut preview = ExtractedScene::interactive_preview(mesh_id, None, 0.0, 0.0, 1.0, 1.1, Vec3::X, DebugViewMode::Wireframe, 16.0 / 9.0);
    preview.set_preview_skin_palette(&[ROOT, tip]);
    renderer.render_urp_with_debug(&preview, frame_target(), None);
    assert_eq!(renderer.skin_instance_telemetry(b), Some(b_telemetry));
    assert_eq!(renderer.skin_instance_telemetry(Entity::PLACEHOLDER).unwrap().skin_info, [1, 2, 0, 0]);

    app.world.get_mut::<SkinnedMesh3D>(b).unwrap().enabled = false;
    let mut disabled = extracted(&mut app);
    disabled.pipeline.additional_light_shadows = true;
    disabled.point_lights.clone_from(&rest.point_lights);
    let (disabled_color, disabled_depth, _) = capture(&disabled, &mut renderer, "disabled");
    assert_eq!(renderer.skin_instance_telemetry(b).unwrap().status, SkinPaletteStatus::Disabled);
    assert_eq!(pick(&mut app, &renderer, 2.1, 0.2).unwrap().entity, b);
    assert!(pick(&mut app, &renderer, 1.5, 0.9).is_none());
    assert_eq!(renderer.skin_instance_telemetry(b).unwrap().skin_info, [0; 4]);
    assert_eq!(changed(&disabled_color, &f0, 0), 0);
    assert!((0..3).all(|i| changed(&disabled_depth[i], &d0[i], 0) == 0));
    app.world.get_mut::<SkinnedMesh3D>(b).unwrap().enabled = true;
    app.world.get_mut::<SkinMatrices>(b).unwrap().palette.truncate(1);
    let short = extracted(&mut app);
    renderer.render_urp_with_debug(&short, frame_target(), None);
    assert_eq!(renderer.skin_instance_telemetry(b).unwrap().status, SkinPaletteStatus::MissingSkinPalette);
    assert_eq!(renderer.skin_instance_telemetry(b).unwrap().skin_info, [0; 4]);
    assert_eq!(pick(&mut app, &renderer, 2.1, 0.2).unwrap().entity, b);
    app.world.entity_mut(b).remove::<SkinMatrices>();
    let missing = extracted(&mut app);
    renderer.render_urp_with_debug(&missing, frame_target(), None);
    assert_eq!(renderer.skin_instance_telemetry(b).unwrap().status, SkinPaletteStatus::MissingSkinPalette);

    let no_stream = spawn_arm(&mut app, 2, Vec3::splat(1000.0), [1.0; 4], vec![ROOT; 256], guid);
    let mut overflow = Vec::new();
    for _ in 0..256 {
        overflow.push(spawn_arm(&mut app, mesh_id, Vec3::splat(1000.0), [1.0; 4], vec![ROOT; 256], guid));
    }
    let small = spawn_arm(&mut app, mesh_id, Vec3::splat(1000.0), [1.0; 4], vec![ROOT; 2], guid);
    let multiple = extracted(&mut app);
    renderer.render_urp_with_debug(&multiple, frame_target(), None);
    let overflow_count = overflow.into_iter().filter(|&entity| {
        let t = renderer.skin_instance_telemetry(entity).unwrap();
        t.status == SkinPaletteStatus::PaletteOverflow && t.skin_info == [0; 4] && t.skin_stream_offset_bytes.is_none()
    }).count();
    assert_eq!(overflow_count, 1);
    assert_eq!(renderer.skin_instance_telemetry(no_stream).unwrap().status, SkinPaletteStatus::NoSkinStream);
    assert_eq!(renderer.skin_instance_telemetry(small).unwrap().status, SkinPaletteStatus::Skinned);
    assert_eq!(renderer.skin_palette_capacity(), (65536, 65536));
    println!("capacity={:?}, overflow fallbacks={overflow_count}, disabled frame equals F0, short/missing palettes use Slot 0", renderer.skin_palette_capacity());

    renderer.clear_custom_assets();
    assert_eq!(renderer.all_meshes().len(), 6);
    assert_eq!(renderer.skinned_mesh_id(&key), None);
    assert_eq!(renderer.skin_vertex_bytes_used(), 0);
    assert_eq!(renderer.skin_instance_telemetry(b), None);
    assert_eq!(renderer.upload_named_skin_mesh("TwoJointBar", Some(path.into()), &mesh, &skin), Some(mesh_id));
    renderer.render_urp_with_debug(&preview, frame_target(), None);
    let preview = renderer.skin_instance_telemetry(Entity::PLACEHOLDER).unwrap();
    assert_eq!(preview.skin_info, [1, 2, 0, 0]);
    assert_eq!(preview.skin_stream_offset_bytes, Some(0));
}

#[test]
fn source_base_map_reaches_gpu_after_cold_layer_reallocation_and_preserves_manual_overrides() {
    use me_asset::gltf_skin::{ModelAlbedo, ModelMaterial};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba([230, 5, 5, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let source = ModelMaterial { albedo: Some(ModelAlbedo::from_encoded(bytes.into_inner()).unwrap()), ..Default::default() };
    let material = MeshRenderer::from_gltf_material(1, &source);
    let capture = |renderer: &mut SceneRenderer, material: MeshRenderer| {
        let mut scene = ExtractedScene::material_preview(Some(material), 1.0);
        scene.debug_mode = DebugViewMode::Albedo;
        let (rgba, _) = renderer.render_headless_capture(&scene, 64, 64).unwrap();
        let pixel = (32 * 64 + 32) * 4;
        [rgba[pixel], rgba[pixel + 1], rgba[pixel + 2]]
    };
    for reserved in [0, 2] {
        let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
        for _ in 0..reserved { assert_ne!(renderer.upload_albedo_rgba(1, 1, &[4, 4, 240, 255]), 0); }
        renderer.bind_model_albedo(1, source.albedo.as_ref()).unwrap();
        let red = capture(&mut renderer, material);
        assert!(red[0] > red[1].saturating_add(40), "source map readback {red:?}");
        let green = renderer.upload_albedo_rgba(1, 1, &[5, 240, 5, 255]);
        assert_ne!(green, 0);
        let rgb = capture(&mut renderer, MeshRenderer { albedo_tex: green, ..material });
        assert!(rgb[1] > rgb[0].saturating_add(40), "override readback {rgb:?}");
    }
}
