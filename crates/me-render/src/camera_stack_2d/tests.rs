use super::*;
use crate::{AttachmentLoad, CameraClearFlags, CameraStackDebugPhase2D, FrameTarget, LightMode2D, PixelPerfectCamera2D, SceneRenderer};
use me_base::{Mat4, SpriteDrawMode, Vec3};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitive, OrderedQuad, wgpu};

const SIZE: [u32; 2] = [320, 180];

struct Candidate {
    entity: Entity,
    id: u64,
    order: u32,
    target: ScreenCameraTarget2D,
    active: bool,
    camera: Option<Camera3D>,
    pose: WorldTransform,
    stack: Option<CameraStack2D>,
}

impl Candidate {
    fn new(world: &mut me_ecs::World, id: u64) -> Self {
        Self { entity: world.spawn_empty().id(), id, order: id as u32, target: ScreenCameraTarget2D::Screen, active: true,
            camera: Some(Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.5, active: true,
                clear_color: [0.0, 0.0, 0.0, 1.0], clear_flags: CameraClearFlags::SolidColor, ..Default::default() }),
            pose: WorldTransform { matrix: Mat4::from_translation(Vec3::Z * 10.0).to_cols_array() }, stack: None }
    }

    fn input(&self) -> ScreenCameraCandidate2D<'_> {
        ScreenCameraCandidate2D { entity: self.entity, stable_id: Some(self.id), hierarchy_order: self.order,
            hierarchy_active: self.active, target: self.target, camera: self.camera.as_ref(), transform: Some(&self.pose), follow: None, held_polygon_center: None, stack: self.stack.as_ref() }
    }

    fn overlay(&self, layer: u8) -> CameraStackOverlay2D {
        CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: self.entity, stable_id: self.id }, layer_mask: 1 << layer }
    }

    fn base(&mut self, overlays: Vec<CameraStackOverlay2D>) {
        self.stack = Some(CameraStack2D { base_layer_mask: 1, overlays, ..Default::default() });
    }
}

fn build(scene: &ExtractedScene, candidates: &[Candidate], size: [u32; 2], has_depth: bool) -> CameraStackPlan2D {
    CameraStackPlan2D::build(scene, &candidates.iter().map(Candidate::input).collect::<Vec<_>>(), CameraStackTarget2D { size, max_texture_side: 4096, has_depth })
}

fn ids(plan: &CameraStackPlan2D) -> Vec<u64> {
    plan.members().iter().filter_map(|member| member.identity?.stable_id).collect()
}

#[test]
fn camera_stack_selection_checks_competition_continuous_faults_and_fallback() {
    use CameraStackIssue2D::*;
    use ScreenCameraTarget2D::*;
    let mut world = me_ecs::World::new();
    let [mut base, mut competitor, a, b, aux, dead_aux, mut inactive, mut no_camera, fallback] = [10, 20, 30, 40, 50, 60, 70, 80, 90].map(|id| Candidate::new(&mut world, id));
    competitor.base(vec![b.overlay(2)]);
    competitor.order = base.order;
    let mut aux = aux;
    aux.target = AuxiliaryPresented;
    let mut dead_aux = dead_aux;
    dead_aux.target = AuxiliaryUnavailable;
    inactive.active = false;
    no_camera.camera = None;
    let stale = CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: b.entity, stable_id: 400 }, layer_mask: 1 };
    let missing = CameraStackOverlay2D { camera: RuntimeEntityBinding::Missing(a.id), ..Default::default() };
    base.base(vec![a.overlay(1), missing, a.overlay(2), stale, base.overlay(0), competitor.overlay(1), aux.overlay(1), dead_aux.overlay(1), inactive.overlay(1), no_camera.overlay(1), b.overlay(2)]);
    let scene = ExtractedScene { active_camera: Some(a.entity), camera: a.input().extract(16.0 / 9.0), ..Default::default() };
    let mut rows = [a, b, dead_aux, aux, competitor, base, inactive, no_camera, fallback];
    // Equal hierarchy indexes resolve by the full entity key, regardless of candidate iteration order.
    let lowest = [&rows[4], &rows[5]].into_iter().min_by_key(|row| row.entity.to_bits()).unwrap();
    assert_eq!(ids(&build(&scene, &rows, SIZE, false))[0], lowest.id);
    rows[4].order += 1;
    let plan = build(&scene, &rows, SIZE, false);
    assert_eq!(ids(&plan), [10, 30, 40]);
    assert!(matches!(plan.diagnostics()[0].issue, BaseConflict(_)));
    let issues: Vec<_> = plan.diagnostics().iter().filter_map(|row| row.slot.map(|slot| (slot, row.issue))).collect();
    assert_eq!(issues, [(1, DuplicateReference), (2, DuplicateReference), (3, MissingReference), (4, SelfReference), (5, DeclaresBase),
        (6, AuxiliaryTarget), (7, AuxiliaryTarget), (8, Inactive), (9, MissingCamera)]);
    let mut warnings = CameraStackDiagnostics2D::default();
    assert_eq!(warnings.update(&plan).len(), 9);
    assert!(warnings.update(&plan).is_empty());
    let zero = build(&scene, &rows, [0, 180], false);
    assert_eq!(zero.mode(), CameraStackMode2D::Suspended);
    assert!(zero.members().is_empty() && warnings.update(&zero).is_empty());
    assert!(warnings.update(&plan).is_empty());

    rows[4].stack.as_mut().unwrap().enabled = false;
    rows[5].stack.as_mut().unwrap().enabled = false;
    let single = build(&scene, &rows, SIZE, false);
    assert_eq!((single.mode(), ids(&single)), (CameraStackMode2D::Single, vec![90]));
    assert_eq!(single.members()[0].color, CameraStackColor2D::Clear([0.0, 0.0, 0.0, 1.0]));
    assert!(warnings.update(&single).is_empty());
    rows[8].target = AuxiliaryUnavailable;
    assert!(build(&scene, &rows, SIZE, false).members()[0].identity.is_none());
    rows[5].stack.as_mut().unwrap().enabled = true;
    assert_eq!(warnings.update(&build(&scene, &rows, SIZE, false)).len(), 8);
    rows[0].camera.as_mut().unwrap().projection = CameraProjection::Perspective;
    rows[1].pose = WorldTransform { matrix: Mat4::ZERO.to_cols_array() };
    let invalid = build(&scene, &rows, SIZE, false);
    assert_eq!(ids(&invalid), [10]);
    assert!(invalid.diagnostics().iter().any(|row| row.issue == NonOrthographic));
    assert!(invalid.diagnostics().iter().any(|row| row.issue == InvalidProjection));
}

#[test]
fn polygon_reports_pixel_grid_suspension_after_screen_plan_rebuild() {
    let mut world = me_ecs::World::new();
    let mut camera = Candidate::new(&mut world, 1);
    camera.camera.as_mut().unwrap().pixel_perfect_2d = Some(PixelPerfectCamera2D { reference_resolution: [100, 50], assets_pixels_per_unit: 16 });
    let follow = CameraFollow2D { bounds_enabled: true, bounds_shape: crate::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[-40.0, -40.0], [40.0, -40.0], [40.0, 40.0], [-40.0, 40.0]], ..Default::default() };
    let mut candidate = camera.input();
    candidate.follow = Some(&follow);
    let mut scene = ExtractedScene { active_camera: Some(camera.entity), camera: candidate.extract(16.0 / 9.0), ..Default::default() };
    for size in [SIZE, [400, 300]] {
        let plan = CameraStackPlan2D::build(&scene, std::slice::from_ref(&candidate), CameraStackTarget2D { size, max_texture_side: 4096, has_depth: true });
        let member = &plan.members()[0];
        assert!(member.pixel_perfect_suspended_by_polygon);
        assert_eq!(member.polygon_status, Some(CameraPolygonStatus2D::Resolved));
        scene.camera = member.extracted_camera();
        assert!(scene.camera.pixel_perfect_2d.is_none());
    }
}

#[test]
fn camera_stack_pixel_perfect_and_resize_use_actual_member_projection() {
    let mut world = me_ecs::World::new();
    let [mut base, mut a] = [10, 30].map(|id| Candidate::new(&mut world, id));
    base.base(vec![a.overlay(31)]);
    a.pose.matrix[12] = 2.0;
    let pp = PixelPerfectCamera2D { reference_resolution: [100, 50], assets_pixels_per_unit: 16 };
    a.camera.as_mut().unwrap().pixel_perfect_2d = Some(pp);
    let mut rows = [base, a];
    let scene = ExtractedScene::default();
    let skipped = build(&scene, &rows, SIZE, false);
    assert_eq!(ids(&skipped), [10]);
    assert_eq!((skipped.diagnostics()[0].slot, skipped.diagnostics()[0].issue), (Some(0), CameraStackIssue2D::PixelPerfect));
    rows[0].camera.as_mut().unwrap().pixel_perfect_2d = Some(pp);
    let paused = build(&scene, &rows, SIZE, false);
    assert_eq!((paused.mode(), ids(&paused), paused.members()[0].frame.unwrap().visible_rect), (CameraStackMode2D::Single, vec![10], [10, 15, 300, 150]));
    assert_eq!(paused.diagnostics()[0].issue, CameraStackIssue2D::PixelPerfect);
    for row in &mut rows { row.camera.as_mut().unwrap().pixel_perfect_2d = None; }
    for (size, projection) in [(SIZE, [220.0, 60.0]), ([400, 240], [280.0, 80.0]), ([1, 100], [33.833_332, 33.333_332])] {
        let resumed = build(&scene, &rows, size, true);
        assert_eq!(ids(&resumed), [10, 30]);
        let member = &resumed.members()[1];
        assert!(member.includes_layer(255) && !member.includes_layer(0));
        assert_eq!(member.depth, CameraStackDepth2D::Clear(1.0));
        let frame = member.frame.unwrap();
        assert_eq!(frame.visible_rect, [0, 0, size[0], size[1]]);
        let clip = frame.target_view_proj() * Vec3::new(5.0, 1.5, 0.0).extend(1.0);
        let pixel = [(1.0 + clip.x / clip.w) * size[0] as f32 * 0.5, (1.0 - clip.y / clip.w) * size[1] as f32 * 0.5];
        for (actual, expected) in pixel.into_iter().zip(projection) { assert!((actual - expected).abs() < 1e-3, "{size:?}: {pixel:?}"); }
    }
}

fn sprite(world: &mut me_ecs::World, at: [f32; 2], size: f32, color: [f32; 4]) -> crate::ExtractedSprite {
    crate::ExtractedSprite { entity: world.spawn_empty().id(), model: Mat4::from_translation(Vec3::new(at[0], at[1], 0.0)), sprite_guid: None, sprite_slice_id: 0,
        sprite_path: String::new(), missing_texture: false, light_mode: LightMode2D::Unlit, normal_scale: 1.0, size: Some([size; 2]), color,
        flip_x: false, flip_y: false, draw_mode: SpriteDrawMode::Sliced, tile_mode: Default::default(), adaptive_threshold: 0.5, sort_key: (100, 0, 0, 0), skin: None }
}

fn pixel(bytes: &[u8], size: [u32; 2], [x, y]: [u32; 2]) -> [u8; 4] {
    let offset = ((y * size[0] + x) * 4) as usize;
    bytes[offset..offset + 4].try_into().unwrap()
}

fn near(actual: [u8; 4], rgb: [u8; 3]) {
    assert!(actual.into_iter().zip(rgb).all(|(a, b)| a.abs_diff(b) <= 1), "{actual:?} expected {rgb:?}");
    assert_eq!(actual[3], 255);
}

fn canvas_at(size: [u32; 2], width: f32, color: [f32; 4]) -> [OrderedPrimitive; 1] {
    let x = size[0] as f32 * 0.5 - 80.0 - width * 0.5;
    let y = size[1] as f32 * 0.5 - 20.0;
    [OrderedPrimitive::Quad(OrderedQuad::solid([x, y, width, 40.0], color, 0.0, None))]
}

fn assert_same_frame(live: &[u8], replay: &[u8]) {
    assert_eq!(live.len(), replay.len());
    assert_eq!(live.iter().zip(replay).map(|(a, b)| a.abs_diff(*b)).max(), Some(0));
}

#[test]
fn camera_stack_sprite_mask_preserves_loaded_color_and_frozen_coverage() {
    use crate::{ExtractedSpriteMask2D, SpriteMask2D, SpriteMaskInteraction, SpriteTexture, World2dDrawKind, World2dOrder,
        sprite_assets::{LoadedSprite, LoadedSpriteAlpha, SpriteSampling}};
    use me_asset::{CookedTexture, CookedTextureFormat, SpriteKey, cooker::MipSlice};
    use me_base::AssetGuid;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let mut output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut world = me_ecs::World::new();
    let [mut base, overlay] = [10, 30].map(|id| Candidate::new(&mut world, id));
    base.base(vec![overlay.overlay(1)]);
    let sprites = vec![sprite(&mut world, [0.0; 2], 4.0, [0.0, 0.0, 1.0, 1.0]), sprite(&mut world, [0.0; 2], 3.0, [0.0, 1.0, 0.0, 1.0])];
    let mask_entity = world.spawn_empty().id();
    let guid = AssetGuid::from_hash(b"stack-mask");
    let authored = SpriteMask2D { sprite_guid: Some(guid), sprite_path: "stack.png".into(), ..Default::default() };
    let reference = authored.reference();
    let cooked = CookedTexture { width: 2, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 2, height: 1, offset: 0, byte_len: 8 }], data: vec![255, 255, 255, 255, 255, 255, 255, 0] };
    let slot = renderer.upload_sprite_page(None, &cooked).unwrap().texture;
    let loaded = LoadedSprite { key: SpriteKey { guid, slice_id: 0 }, texture: SpriteTexture { texture: slot, texture_size: [2, 1], rect_px: [0, 0, 2, 1],
        pixels_per_unit: 1.0, filter: me_gpu::QuadFilter::Nearest, ..Default::default() } };
    renderer.bind_sprite_mask_sample(&reference, Some(LoadedSpriteAlpha { sprite: loaded, alpha: vec![255, 0].into(),
        sampling: SpriteSampling::Source { path: reference.path.clone() } })).unwrap();
    let mut layers = HashMap::from([(sprites[0].entity, 0), (sprites[1].entity, 1), (mask_entity, 1)]);
    let scene = ExtractedScene { sprite_mask_receivers: HashMap::from([(sprites[1].entity, SpriteMaskInteraction::VisibleInside)]), sprites,
        sprite_masks: vec![ExtractedSpriteMask2D { entity: mask_entity, model: Mat4::IDENTITY, authored,
            order: World2dOrder::new((100, 0, 0, 0), mask_entity, World2dDrawKind::Sprite) }], ..Default::default() };
    let plan = build(&scene, &[base, overlay], SIZE, false);
    let run = |renderer: &mut SceneRenderer, output: &OffscreenCaptureTarget, layers: &HashMap<_, _>| {
        let input = CameraStackDrawInput2D { scene: &scene, plan: &plan, entity_layers: layers, canvas: CameraStackCanvas2D::default() };
        renderer.render_camera_stack_2d(input, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format }).unwrap();
        output.readback_rgba8(&gpu).unwrap()
    };
    let live = run(&mut renderer, &output, &layers);
    near(pixel(&live, SIZE, [150, 90]), [0, 255, 0]);
    near(pixel(&live, SIZE, [170, 90]), [0, 0, 255]);
    layers.insert(mask_entity, 2);
    near(pixel(&run(&mut renderer, &output, &layers), SIZE, [150, 90]), [0, 0, 255]);
    layers.insert(mask_entity, 1);

    output.format = wgpu::TextureFormat::Rgba8Unorm;
    output.texture = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("stack mask UNORM output"), size: output.texture.size(),
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: output.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
    output.view = output.texture.create_view(&Default::default());
    assert_same_frame(&live, &run(&mut renderer, &output, &layers));
    let input = CameraStackDrawInput2D { scene: &scene, plan: &plan, entity_layers: &layers, canvas: CameraStackCanvas2D::default() };
    let mut capture = renderer.capture_camera_stack_2d(input, output.format).unwrap();
    assert!(capture.retains_sprite_bindings());
    assert_same_frame(&live, &capture.preview().read_rgba8(&gpu).unwrap());
    renderer.bind_sprite_mask_sample(&reference, None);
    near(pixel(&run(&mut renderer, &output, &layers), SIZE, [150, 90]), [0, 0, 255]);
    let last = capture.report().events.last().unwrap().event_id;
    let replayed = renderer.replay_frame_debug(&mut capture, None, last, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_same_frame(&live, &replayed);
}

#[test]
fn camera_stack_offscreen_color_canvas_attachments_resize_and_inclusive_replay() {
    use CameraStackDebugPhase2D::*;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut world = me_ecs::World::new();
    let [mut base, a, mut b] = [10, 30, 40].map(|id| Candidate::new(&mut world, id));
    b.camera.as_mut().unwrap().clear_color = [1.0, 0.0, 1.0, 1.0];
    b.camera.as_mut().unwrap().clear_flags = CameraClearFlags::Skybox;
    let overlays = [a.overlay(1), b.overlay(2)];
    base.base(overlays.to_vec());
    let mut rows = [base, a, b];
    let sprites = vec![sprite(&mut world, [0.0; 2], 3.0, [0.0, 0.0, 1.0, 1.0]), sprite(&mut world, [0.0; 2], 3.0, [1.0, 0.0, 0.0, 0.5]),
        sprite(&mut world, [0.0; 2], 3.0, [0.0, 1.0, 0.0, 0.5]), sprite(&mut world, [3.0, 1.5], 0.3, [1.0; 4])];
    let layers: HashMap<_, _> = sprites.iter().zip([0, 1, 2, 1]).map(|(sprite, layer)| (sprite.entity, layer)).collect();
    let scene = ExtractedScene { sprites, ..Default::default() };
    for (size, depth_enabled, order, expected) in [(SIZE, false, overlays, [137, 188, 137]), ([400, 240], true, overlays, [137, 188, 137]),
        (SIZE, false, [overlays[1], overlays[0]], [188, 137, 137]), (SIZE, false, [overlays[0], CameraStackOverlay2D { layer_mask: 0, ..overlays[1] }], [188, 0, 188])] {
        rows[0].stack.as_mut().unwrap().overlays = order.to_vec();
        let plan = build(&scene, &rows, size, depth_enabled);
        let output = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
        let depth = depth_enabled.then(|| gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("camera stack test depth"),
            size: output.texture.size(), mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[] }).create_view(&Default::default()));
        let red = canvas_at(size, 64.0, [1.0, 0.0, 0.0, 1.0]);
        let yellow = canvas_at(size, 48.0, [1.0, 1.0, 0.0, 1.0]);
        let cyan = canvas_at(size, 36.0, [0.0, 1.0, 1.0, 1.0]);
        let white = canvas_at(size, 24.0, [1.0; 4]);
        let base_world = [OrderedPrimitive::Quad(OrderedQuad::solid([25.0, 10.0, 6.0, 6.0], [1.0; 4], 0.0, None))];
        let members: Vec<_> = ids(&plan).iter().map(|id| match id {
            10 => CameraStackMemberCanvas2D { world: &base_world, camera: &red },
            30 => CameraStackMemberCanvas2D { world: &[], camera: &yellow },
            40 => CameraStackMemberCanvas2D { world: &[], camera: &cyan }, _ => unreachable!(),
        }).collect();
        let input = CameraStackDrawInput2D { scene: &scene, plan: &plan, entity_layers: &layers, canvas: CameraStackCanvas2D { members: &members, overlay: &white, glyph_atlas: None } };
        let target = FrameTarget { color: &output.view, depth: depth.as_ref(), size, format: output.format };
        let stats = renderer.render_camera_stack_2d(input, target).unwrap();
        let live = output.readback_rgba8(&gpu).unwrap();
        near(pixel(&live, size, [size[0] / 2, size[1] / 2]), expected);
        near(pixel(&live, size, if size == SIZE { [220, 60] } else { [280, 80] }), [255; 3]);
        near(pixel(&live, size, [4, 4]), [0; 3]);
        if size != SIZE { near(pixel(&live, size, [220, 60]), [0; 3]); }
        let q = [size[0] / 2 - 80, size[1] / 2];
        near(pixel(&live, size, q), [255; 3]);
        assert_eq!(stats.overlay.draws.quads, 1);
        assert_eq!(stats.members.iter().map(|member| member.world.world.quads).sum::<usize>(), if order[1].layer_mask == 0 { 3 } else { 4 });
        let mut capture = renderer.capture_camera_stack_2d(input, output.format).unwrap();
        assert_same_frame(&live, &capture.preview().read_rgba8(&gpu).unwrap());
        let report = capture.report();
        let starts: Vec<_> = report.passes.iter().filter(|pass| pass.pass_label == "camera_stack_target_2d").collect();
        assert_eq!(starts.len(), 3);
        assert_eq!(report.passes.iter().filter(|pass| pass.color_target.as_ref().is_some_and(|target| matches!(target.load, AttachmentLoad::ClearColor(_)))).count(), 1);
        for (index, pass) in starts.iter().enumerate() {
            let scope = report.camera_stack_pass(pass.pass_index).unwrap();
            assert_eq!((scope.order, scope.phase, scope.camera.unwrap().stable_id), (Some(index), World, Some(ids(&plan)[index])));
            assert_eq!(pass.depth_target.as_ref().map(|target| target.load), depth_enabled.then_some(AttachmentLoad::ClearDepth(1.0)));
            assert_eq!(pass.color_target.as_ref().unwrap().load, if index == 0 { AttachmentLoad::ClearColor([0.0, 0.0, 0.0, 1.0]) } else { AttachmentLoad::Load });
        }
        let phases: Vec<_> = report.passes.iter().map(|pass| report.camera_stack_pass(pass.pass_index).unwrap().phase).collect();
        assert!(phases.windows(2).any(|pair| pair == [WorldCanvas, CameraCanvas]));
        assert_eq!(phases.last(), Some(&GlobalCanvas));
        let last_member_canvas = report.passes.iter().rfind(|pass| report.camera_stack_pass(pass.pass_index).is_some_and(|scope| scope.phase == CameraCanvas)).unwrap().event_range.1 - 1;
        let before_global = renderer.replay_frame_debug(&mut capture, None, last_member_canvas, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
        near(pixel(&before_global, size, q), if order[1] == overlays[0] { [255, 255, 0] } else { [0, 255, 255] });
        if order == overlays {
            let cuts: Vec<_> = capture.report().passes.iter().filter(|pass| pass.pass_label == "world_sprites_2d").map(|pass| pass.event_range.1 - 1).collect();
            for (step, expected) in cuts.into_iter().zip([[0, 0, 255], [188, 0, 188], [137, 188, 137]]) {
                let data = renderer.replay_frame_debug(&mut capture, None, step, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
                near(pixel(&data, size, [size[0] / 2, size[1] / 2]), expected);
            }
        }
        if size == SIZE && order == overlays {
            let mut unorm = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
            unorm.format = wgpu::TextureFormat::Rgba8Unorm;
            unorm.texture = gpu.device.create_texture(&wgpu::TextureDescriptor { label: Some("camera stack UNORM output"), size: output.texture.size(),
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: unorm.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
            unorm.view = unorm.texture.create_view(&Default::default());
            renderer.render_camera_stack_2d(input, FrameTarget { color: &unorm.view, depth: None, size, format: unorm.format }).unwrap();
            assert_same_frame(&live, &unorm.readback_rgba8(&gpu).unwrap());
            let capture = renderer.capture_camera_stack_2d(input, unorm.format).unwrap();
            assert_same_frame(&live, &capture.preview().read_rgba8(&gpu).unwrap());
            let last = capture.report().passes.last().unwrap();
            assert_eq!(capture.report().camera_stack_pass(last.pass_index).unwrap().phase, Resolve);
            assert_eq!(last.color_target.as_ref().unwrap().load, AttachmentLoad::Load);
        }
    }
    rows[0].stack.as_mut().unwrap().overlays = overlays.to_vec();
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    for (active, expected_ids, expected_rgb) in [(false, vec![10, 40], [0, 188, 188]), (true, vec![10, 30, 40], [137, 188, 137])] {
        rows[1].active = active;
        let plan = build(&scene, &rows, SIZE, false);
        assert_eq!(ids(&plan), expected_ids);
        let input = CameraStackDrawInput2D { scene: &scene, plan: &plan, entity_layers: &layers, canvas: CameraStackCanvas2D::default() };
        renderer.render_camera_stack_2d(input, FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format }).unwrap();
        near(pixel(&output.readback_rgba8(&gpu).unwrap(), SIZE, [160, 90]), expected_rgb);
    }
}

#[test]
fn camera_stack_preserves_mixed_world_order_and_isolates_each_lightmap() {
    use crate::{Light2D, Light2DKind, World2dDrawKind, World2dOrder, particle_2d_frame::ParticleDrawFrame2D};
    use me_app::{App, CorePlugin};
    use me_base::AssetGuid;
    use me_ecs::{LocalTransform, ParentEntity, tilemap::{CellCoord, Grid2D, TileRef, Tilemap}};
    use me_gpu::{OrderedQuadSource, QuadBlend};

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(crate::RenderPlugin);
    let [mut base, overlay] = [10, 30].map(|id| Candidate::new(&mut app.world, id));
    base.base(vec![overlay.overlay(1)]);
    let rows = [base, overlay];
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let mut map = Tilemap::default();
    map.set_tile(CellCoord::new(0, 0), Some(TileRef { tile_guid: AssetGuid::from_hash(b"camera-stack-order"), tile_path: "assets/stack.tile.ron".into() })).unwrap();
    let tile = app.world.spawn((map, ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY, LightMode2D::Unlit)).id();
    let a_light = app.world.spawn(Light2D { color: [1.0, 0.0, 0.0], kind: Light2DKind::Global, ..Default::default() }).id();
    let b_light = app.world.spawn(Light2D { color: [0.0, 1.0, 0.0], kind: Light2DKind::Global, ..Default::default() }).id();
    app.tick(0.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    let mut left = sprite(&mut app.world, [-3.0, 0.0], 0.8, [1.0; 4]);
    left.light_mode = LightMode2D::Lit;
    let mut right = sprite(&mut app.world, [3.0, 0.0], 0.8, [1.0; 4]);
    right.light_mode = LightMode2D::Lit;
    let mut middle = sprite(&mut app.world, [0.5, 0.5], 0.7, [0.0, 0.0, 1.0, 1.0]);
    middle.sort_key.1 = 1;
    let particle = app.world.spawn_empty().id();
    let quad = OrderedQuad::world_solid([0.25, 0.75, 0.0], [[0.5, 0.0, 0.0], [0.0, -0.5, 0.0]], [1.0, 1.0, 0.0, 1.0])
        .with_debug_source(OrderedQuadSource { entity_bits: particle.to_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: Some((100, 2, 0, 0)) });
    scene.particle_draws_2d = ParticleDrawFrame2D::from_preview(vec![quad], World2dOrder::new((100, 2, 0, 0), particle, World2dDrawKind::Particle), QuadBlend::Alpha);
    // Extracted sprites are already ordered before the tile/particle merge.
    let middle_entity = middle.entity;
    let layers = [(right.entity, 1), (tile, 1), (middle_entity, 1), (particle, 1), (a_light, 0), (b_light, 1)].into_iter().collect();
    scene.sprites = vec![left, right, middle];
    let plan = build(&scene, &rows, SIZE, false);
    let input = CameraStackDrawInput2D { scene: &scene, plan: &plan, entity_layers: &layers, canvas: CameraStackCanvas2D::default() };
    let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let stats = renderer.render_camera_stack_2d(input, target).unwrap();
    assert_eq!(stats.members.iter().map(|row| (row.world.world.quads, row.world.tilemap.quads, row.world.lighting.active_lights, row.world.lighting.lightmap_slices)).collect::<Vec<_>>(),
        [(1, 0, 1, 1), (4, 1, 1, 1)]);
    let pixels = output.readback_rgba8(&gpu).unwrap();
    near(pixel(&pixels, SIZE, [100, 90]), [255, 0, 0]);
    near(pixel(&pixels, SIZE, [220, 90]), [0, 255, 0]);
    near(pixel(&pixels, SIZE, [170, 80]), [255, 255, 0]);
    let capture = renderer.capture_camera_stack_2d(input, output.format).unwrap();
    assert_same_frame(&pixels, &capture.preview().read_rgba8(&gpu).unwrap());
    let sources: Vec<_> = capture.report().events.iter().filter(|event| capture.report().camera_stack_pass(event.pass_index).is_some_and(|scope| scope.order == Some(1)))
        .flat_map(|event| &event.quad_sources).map(|source| source.entity_bits).collect();
    let mixed: Vec<_> = sources.into_iter().filter(|bits| [tile, middle_entity, particle].iter().any(|entity| entity.to_bits() == *bits)).collect();
    assert_eq!(mixed, [tile.to_bits(), middle_entity.to_bits(), particle.to_bits()]);
}

#[test]
fn line_renderer_2d_camera_stack_routes_actual_submission() {
    use crate::{LineRenderer2D, RenderPlugin};
    use me_app::{App, CorePlugin};
    use me_ecs::SceneRecordId;

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let [mut base, overlay] = [10, 30].map(|id| Candidate::new(&mut app.world, id));
    base.base(vec![overlay.overlay(1)]);
    let entity = app.world.spawn((LineRenderer2D { width: 0.5, color: [1.0, 0.0, 0.0, 1.0], ..Default::default() }, SceneRecordId(50))).id();
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>();
    let plan = build(scene, &[base, overlay], SIZE, false);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let layers = [(entity, 1)].into_iter().collect();
    let input = CameraStackDrawInput2D { scene, plan: &plan, entity_layers: &layers, canvas: CameraStackCanvas2D::default() };
    let target = FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let stats = renderer.render_camera_stack_2d(input, target).unwrap();
    assert_eq!(stats.members.iter().map(|member| member.world.world.quads).collect::<Vec<_>>(), [0, 2]);
    let live = output.readback_rgba8(&gpu).unwrap();
    near(pixel(&live, SIZE, [160, 90]), [255, 0, 0]);
    let capture = renderer.capture_camera_stack_2d(input, output.format).unwrap();
    assert_same_frame(&live, &capture.preview().read_rgba8(&gpu).unwrap());
    let report = capture.report();
    let sources: Vec<_> = report.events.iter().flat_map(|event| event.quad_sources.iter().map(move |span| (event, span))).collect();
    assert_eq!(sources.len(), 1);
    let (event, span) = sources[0];
    assert_eq!(report.camera_stack_pass(event.pass_index).unwrap().order, Some(1));
    assert_eq!((span.kind.as_str(), span.scene_record_id, span.instances.1 - span.instances.0), ("LineRenderer2D", Some(50), 2));
}
