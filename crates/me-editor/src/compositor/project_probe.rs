//! End-to-end Project probe, including native asynchronous previews, Scene, Inspector and text.
//! Run alone with project_full_editor_scroll --ignored --nocapture. This is not presentation FPS.
mod profiler_full_stage;

use super::{EditorCompositor, thumbnails};
use crate::{
    controls::EditorInputController,
    profiler_cpu::{self, Scope},
    state::{EditorLayout, EditorState},
    tool_state::{CpuStage, CpuStageTimer, ProfilerCounters, ProfilerFrameSample},
};
use image::{Rgba, RgbaImage};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_ui::UiTree;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

const SIZE: [u32; 2] = [1600, 900];
const COUNT: usize = 1200;

use std::cell::Cell;

const RENDER_STEPS: [&str; 9] = [
    "viewports", "overlay_and_lod", "scene_encode_and_submit", "inspector_encode_and_submit",
    "game_encode_and_submit", "editor_overlay", "thumbnails", "ui_encode", "ui_submit",
];

#[derive(Clone, Copy)]
pub(super) enum RenderStep { Viewports, OverlayAndLod, Overlay = 5, Thumbnails, UiEncode, UiSubmit }

#[derive(Clone, Copy, Default)]
struct RenderSamples {
    times: [Duration; RENDER_STEPS.len()],
    views: [Option<([u32; 2], [u64; 2])>; 3],
    inspector_reuse: Option<[u32; 2]>,
}

thread_local! {
    static RENDER_SAMPLES: Cell<Option<RenderSamples>> = const { Cell::new(None) };
}

pub(super) fn inspector_reused(size: [u32; 2]) {
    RENDER_SAMPLES.with(|samples| {
        if let Some(mut current) = samples.get() {
            current.inspector_reuse = Some(size);
            samples.set(Some(current));
        }
    });
}

pub(super) struct RenderScope(RenderStep, Instant);

pub(super) fn render_scope(step: RenderStep) -> Option<RenderScope> {
    RENDER_SAMPLES.with(|samples| samples.get().map(|_| RenderScope(step, Instant::now())))
}

impl Drop for RenderScope {
    fn drop(&mut self) {
        let elapsed = self.1.elapsed();
        RENDER_SAMPLES.with(|samples| {
            if let Some(mut current) = samples.get() {
                current.times[self.0 as usize] += elapsed;
                samples.set(Some(current));
            }
        });
    }
}

pub(super) struct ViewRenderSample(Instant, [u64; 2]);

impl ViewRenderSample {
    pub(super) fn begin(before: [u64; 2]) -> Option<Self> {
        RENDER_SAMPLES.with(|samples| samples.get().map(|_| Self(Instant::now(), before)))
    }

    pub(super) fn record(self, view_id: u32, size: [u32; 2], after: [u64; 2]) {
        let elapsed = self.0.elapsed();
        RENDER_SAMPLES.with(|samples| {
            if let Some(mut current) = samples.get() && let Some(view) = current.views.get_mut(view_id as usize) {
                *view = Some((size, std::array::from_fn(|i| after[i].saturating_sub(self.1[i]))));
                current.times[view_id as usize + 2] += elapsed;
                samples.set(Some(current));
            }
        });
    }
}

struct Frame {
    tree: UiTree,
    visible: usize,
    ready: usize,
    uploads: usize,
    decoded: u64,
    cached: usize,
    text_quads: usize,
    steps: [Duration; 6],
    render: RenderSamples,
    rebuilds: [usize; 2],
    ui: Duration,
    submit: Duration,
    complete: Duration,
    gpu_wait: Duration,
}

struct Probe {
    compositor: EditorCompositor,
    target: OffscreenCaptureTarget,
    state: EditorState,
    app: me_app::App,
    input: EditorInputController,
    force_inspector_redraw: bool,
}

impl Probe {
    fn new(root: &Path) -> Self {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig {
            enable_validation: true,
            ..Default::default()
        })
        .unwrap();
        let mut target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
        // Allow evidence readback after timing. Without TEXTURE_BINDING the thumbnails still
        // use the native worker queue, as opposed to the synchronous screenshot path.
        target.texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Project live UI probe"),
            size: target.texture.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: target.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        target.view = target.texture.create_view(&Default::default());
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(root.into(), root.join("assets"));
        state.apply_layout(EditorLayout::Default);
        state.gpu_label = crate::gpu_label(&gpu);
        state.apply_camera_to_world(&mut app);
        state.select_by_name(&mut app, "HeroSphere");
        state.project_zoom = 64.0;
        let mut compositor = EditorCompositor::new(gpu, target.format);
        // Compare queue depths in the same binary, keeping the GPU and frame
        // instrumentation identical. This switch does not exist in editor builds.
        if let Ok(value) = std::env::var("ME_PROJECT_PROBE_DEPTH") {
            let depth = value.parse().unwrap();
            compositor.project_thumbnails.probe_queue_depth(depth);
            eprintln!("Project queue control: {depth} in-flight paths");
        }
        state.mesh_registry_snapshot = compositor.scene_renderer.all_meshes().to_vec();
        crate::font_watcher::frame_start(&mut state, &mut app, &mut compositor, Instant::now());
        Self {
            compositor,
            target,
            state,
            app,
            input: EditorInputController::default(),
            force_inspector_redraw: false,
        }
    }

    fn frame(&mut self, wheel: Option<(&UiTree, f32)>) -> Frame {
        let frame = self.render_frame(wheel);
        assert!(frame.visible > 0, "scroll probe requires visible thumbnail slots");
        frame
    }

    fn render_frame(&mut self, wheel: Option<(&UiTree, f32)>) -> Frame {
        self.render_frame_impl(wheel, false)
    }

    fn render_frame_impl(&mut self, wheel: Option<(&UiTree, f32)>, profile_cpu: bool) -> Frame {
        let start = Instant::now();
        let Self {
            compositor,
            target,
            state,
            app,
            input,
            force_inspector_redraw,
        } = self;
        let mut cpu = (profile_cpu && state.profiler_needs_redraw()).then(|| CpuStageTimer::new_native(start));
        if let Some((tree, lines)) = wheel {
            input.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(tree), state, app);
        }
        app.tick_edit_only();
        let input_and_tick = start.elapsed();
        if let Some(timer) = &mut cpu { timer.finish_stage(CpuStage::Update, start + input_and_tick); }
        crate::workspace::WORKSPACE_TIMES.with(|t| t.take());
        let mut paint_time = Duration::ZERO;
        let mut paints = 0;
        let (mut tree, mut paint) = state.build_live_viewport_tree(app, SIZE, |t| {
            let started = Instant::now();
            let paint = compositor.collect_ui_paint(t);
            paint_time += started.elapsed();
            paints += 1;
            paint
        });
        let ui = start.elapsed();
        if let Some(timer) = &mut cpu { timer.finish_stage(CpuStage::Ui, start + ui); }
        let ([create, layout, finalize], builds) = crate::workspace::WORKSPACE_TIMES.with(|t| t.take());
        RENDER_SAMPLES.with(|samples| samples.set(Some(RenderSamples::default())));
        let (s0, s1, s2) = {
            let _probe = render_scope(RenderStep::Viewports);
            let _scope = cpu.as_ref().and_then(|_| profiler_cpu::scope(Scope::PrepareViewportScenes));
            compositor.prepare_views(app, state, &paint)
        };
        let lod_probe = render_scope(RenderStep::OverlayAndLod);
        let ov = crate::overlay_cfg(app, state);
        let views: Vec<_> = [s0.as_ref(), s1.as_ref(), s2.as_ref()]
            .into_iter()
            .enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h)))
            .collect();
        let lod = compositor.plan_lod_views(&views, state);
        if let Some(updated) = compositor.refresh_lod_inspector(state, &lod, |s| {
            crate::workspace::build_live_editor_ui_tree(app, s, SIZE[0] as f32, SIZE[1] as f32)
        }) {
            if profile_cpu { compositor.recycle_paint(paint); }
            (tree, paint) = updated;
        }
        compositor.prepare_font_specimen(state, &tree);
        drop(lod_probe);
        if let Some(timer) = &mut cpu { timer.finish_stage(CpuStage::PrepareViews, Instant::now()); timer.skip_scope_stage(CpuStage::Acquire); }
        if *force_inspector_redraw {
            compositor.render_frame_with_view_plans(&views, ov, state, &paint, &target.view, SIZE, &lod);
        } else {
            compositor.render_live_frame_with_view_plans(app, &views, ov, state, &paint, &target.view, SIZE, &lod);
        }
        let submit = start.elapsed();
        if let Some(mut timer) = cpu {
            timer.finish_stage(CpuStage::EncodeSubmit, start + submit);
            let counters = ProfilerCounters::capture(app, compositor.scene_renderer.all_meshes());
            state.tools.push_profiler_frame(ProfilerFrameSample::new(state.tools.prof_frame_counter, timer.finish(), counters));
        }
        let render = RENDER_SAMPLES.with(|samples| samples.take().unwrap());
        let wait_started = Instant::now();
        compositor.gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let complete = start.elapsed();
        let gpu_wait = (start + complete).duration_since(wait_started);
        state.tools.prof_frame_counter += 1;
        assert!(views.iter().any(|v| v.0 == 0), "Scene must be rendered");
        let text_quads = paint.text_quads.len() + paint.overlay_text_quads.len() + paint.popup_text_quads.len();
        assert!(text_quads > 100);
        let visible = paint.viewports.iter().filter(|v| thumbnails::slot(v.view_id)).count();
        let (ready, uploads, decoded, cached) = if visible > 0 {
            compositor.project_thumbnails.probe_counters()
        } else {
            // Reference and deletion fixtures may contain only documents and no grid images.
            (0, 0, 0, 0)
        };
        assert!(visible < 80 && ready <= visible && uploads <= 16);
        assert!(cached <= 48 * 1024 * 1024);
        if profile_cpu { compositor.recycle_paint(paint); }
        Frame {
            tree,
            visible,
            ready,
            uploads,
            decoded,
            cached,
            text_quads,
            render,
            steps: [input_and_tick, create, layout, finalize, paint_time, submit - ui],
            rebuilds: [builds, paints],
            ui,
            submit,
            complete,
            gpu_wait,
        }
    }

    fn settle(&mut self) -> Frame {
        let start = Instant::now();
        loop {
            let frame = self.frame(None);
            if frame.ready == frame.visible {
                return frame;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "workers stalled at {}/{}",
                frame.ready,
                frame.visible
            );
        }
    }

    // Read the composited preview, including the actual UI blit, outside timing.
    fn inspector_pixels(&self, frame: &Frame) -> Vec<u8> {
        let rect = crate::workspace::find_rect(&frame.tree, "MaterialPreviewViewport").unwrap();
        let rgba = self.target.readback_rgba8(&self.compositor.gpu).unwrap();
        let x0 = rect.x.ceil() as usize + 1;
        let x1 = (rect.x + rect.width).floor() as usize - 1;
        let y0 = rect.y.ceil() as usize + 1;
        let y1 = (rect.y + rect.height).floor() as usize - 1;
        assert!(x1 > x0 && x1 <= SIZE[0] as usize && y1 > y0 && y1 <= SIZE[1] as usize);
        let pixels: Vec<u8> = rgba.chunks_exact(SIZE[0] as usize * 4)
            .take(y1).skip(y0).flat_map(|row| row[x0 * 4..x1 * 4].iter().copied()).collect();
        assert!(pixels.chunks_exact(4).any(|p| p != &pixels[..4]), "Inspector image must have detail");
        pixels
    }

    fn evidence(&self, name: &str) {
        if let Some(path) = std::env::var_os("ME_PROJECT_PROBE_DIR") {
            let path = Path::new(&path);
            fs::create_dir_all(path).unwrap();
            let rgba = self.target.readback_rgba8(&self.compositor.gpu).unwrap();
            RgbaImage::from_raw(SIZE[0], SIZE[1], rgba)
                .unwrap()
                .save(path.join(name))
                .unwrap();
        }
    }

    fn drag(&mut self, tree: &UiTree, dx: f32) -> Frame {
        let rect = crate::workspace::find_rect(tree, crate::project_panel::split::ID).unwrap();
        let x = rect.x + rect.width * 0.5;
        let y = rect.y + rect.height * 0.5;
        self.input.cursor_px = [x, y];
        self.input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Pressed,
            tree,
            &mut self.state,
            &mut self.app,
            None,
        );
        assert!(self.state.project_split.dragging());
        self.input
            .handle_cursor_moved(x + dx, y, Some(tree), &mut self.state, &mut self.app);
        if dx > 0.0 {
            let during = self.settle();
            assert!(crate::workspace::find_rect(&during.tree, "ProjectFoot::resize").is_some());
            let grip = crate::workspace::find_rect(&during.tree, crate::project_panel::split::ID).unwrap();
            assert!((grip.x - rect.x - dx).abs() < 1.0);
            self.evidence("dragging.png");
        }
        self.input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Released,
            tree,
            &mut self.state,
            &mut self.app,
            None,
        );
        assert!(!self.state.project_split.dragging());
        let new = self.settle();
        let after = crate::workspace::find_rect(&new.tree, crate::project_panel::split::ID).unwrap();
        assert!((after.x - rect.x - dx).abs() < 1.);
        new
    }
}

#[test]
#[ignore = "explicit Project material, reference and deletion UI readback"]
fn project_material_reference_panel_and_delete_readback() {
    use me_asset::{AssetMeta, ImporterKind, physics_material_2d::{encode, PhysicsMaterial2DAsset}};
    use crate::state::ActiveModal;

    let work = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/ref-fixtures");
    fs::create_dir_all(&work).unwrap();
    let scratch = me_project::StagingDir::new(&work.canonicalize().unwrap()).unwrap();
    let root = scratch.path();
    let rel = "assets/Polished Ice.pmat2d.ron";
    let material = root.join(rel);
    fs::create_dir_all(root.join("assets/Scenes")).unwrap();
    fs::write(&material, encode(&PhysicsMaterial2DAsset::default()).unwrap()).unwrap();
    AssetMeta::for_path(rel, ImporterKind::PhysicsMaterial2D).write(&material).unwrap();
    for (id, name) in ["Ice Cavern", "Lake Crossing", "Mountain Pass", "Snowfield", "The Summit", "Training"].iter().enumerate() {
        let file = format!("assets/Scenes/{name}.mscene.ron");
        let schema = me_scene::SCENE_SCHEMA_VERSION;
        let number = id + 1;
        let text = format!(r#"(schema_version:{schema},name:"{name}",entities:[(
            stable_id:{number},name:"Ice floor",tag:"",parent_id:None,
            translation:(0.,0.,0.),rotation:(0.,0.,0.,1.),scale:(1.,1.,1.),
            collider_2d:Some(()),collider_2d_material_path:"{rel}",
        )])"#);
        fs::write(root.join(&file), text).unwrap();
        AssetMeta::for_path(&file, ImporterKind::Raw).write(&root.join(file)).unwrap();
    }
    let mut run = Probe::new(root);
    crate::project_panel::hit::locate_reference(&mut run.state, &mut run.app, material.clone());
    assert_eq!(run.state.selected_asset.as_ref(), Some(&material));
    run.render_frame(None);
    run.evidence("material-2d.png");
    run.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_physics::Collider2D::default(),
        me_scene::PhysicsMaterial2DPaths { collider: rel.into(), ..Default::default() }));
    run.state.delete_selected_asset(&run.app);
    assert_eq!(run.state.active_modal, ActiveModal::AssetDelete);
    let click = |run: &mut Probe, id: &str| {
        let frame = run.render_frame(None);
        let rect = crate::workspace::find_rect(&frame.tree, id).unwrap();
        let x = rect.x + rect.width * 0.5;
        let y = rect.y + rect.height * 0.5;
        assert_eq!(crate::controls::hover_name(&frame.tree, x, y), id);
        run.input.handle_cursor_moved(x, y, Some(&frame.tree), &mut run.state, &mut run.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            run.input.handle_mouse_button(MouseButton::Left, edge, &frame.tree, &mut run.state, &mut run.app, None);
        }
    };
    click(&mut run, "AssetDeleteReview");
    assert_eq!(run.state.active_modal, ActiveModal::AssetReferences);
    let start = Instant::now();
    loop {
        let frame = run.render_frame(None);
        if crate::workspace::find_rect(&frame.tree, "ProjectRefsRefresh").is_some() {
            run.evidence("references.png");
            let buttons = frame.tree.iter().map(|(_, node)| node).filter(|node| {
                node.name.starts_with("ProjectRefsReveal_") && matches!(node.kind, me_ui::WidgetKind::Button { .. })
            }).collect::<Vec<_>>();
            assert_eq!(buttons.len(), 6);
            let list = crate::workspace::find_rect(&frame.tree, "ProjectRefsList").unwrap();
            let detail = crate::workspace::find_rect(&frame.tree, "ProjectRefsRow_5::detail").unwrap();
            assert!(detail.y + detail.height <= list.y + list.height, "last row detail must fit above footer");
            for button in buttons {
                let r = button.computed_rect;
                assert_eq!(crate::controls::hover_name(&frame.tree, r.x + r.width * 0.5, r.y + r.height * 0.5), button.name);
            }
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(15));
    }
    click(&mut run, "ProjectRefsClose");
    assert_eq!(run.state.active_modal, ActiveModal::AssetDelete);
    run.render_frame(None);
    run.evidence("delete-with-impact.png");
    click(&mut run, "AssetDeleteCancel");
    assert!(material.is_file() && AssetMeta::sidecar_path(&material).is_file());
    assert!(run.state.project_refs.is_none());
}

#[test]
#[ignore = "explicit GPU Inspector redraw, reuse and composited pixel readback"]
fn project_inspector_preview_gpu_reuse() {
    use crate::mesh_inspector::{resolve_mesh_meta, sync_mesh_inspector};
    use crate::state::PreviewMode;
    use crate::tool_state::frame_debugger_actions::{Status, Target};
    use me_render::{MeshRenderer, primitives};

    fn check(run: &mut Probe, reused: bool) -> Frame {
        let frame = run.render_frame(None);
        assert_eq!(frame.render.inspector_reuse.is_some(), reused);
        assert_eq!(frame.render.views[1].is_some(), !reused);
        frame
    }
    fn redraw_and_reuse(run: &mut Probe) -> Vec<u8> {
        let drawn = check(run, false);
        let pixels = run.inspector_pixels(&drawn);
        let cached = check(run, true);
        assert!(pixels == run.inspector_pixels(&cached), "reuse changed composited Inspector pixels");
        pixels
    }

    let work = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/inspector");
    fs::create_dir_all(&work).unwrap();
    let scratch = me_project::StagingDir::new(&work.canonicalize().unwrap()).unwrap();
    fs::create_dir(scratch.path().join("assets")).unwrap();
    let mut run = Probe::new(scratch.path());
    let owner = run.state.inspected_entity().unwrap();
    let first = redraw_and_reuse(&mut run);
    run.evidence("inspector-reused.png");
    run.force_inspector_redraw = true;
    let control = check(&mut run, false);
    assert!(first == run.inspector_pixels(&control), "capture and live pixels differ");
    run.force_inspector_redraw = false;
    redraw_and_reuse(&mut run);

    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().mesh_id = 0;
    let cube = redraw_and_reuse(&mut run);
    assert!(cube != first);
    run.state.preview_yaw += 0.48;
    let rotated = redraw_and_reuse(&mut run);
    assert!(rotated != cube);
    run.state.preview_zoom *= 1.3;
    assert!(redraw_and_reuse(&mut run) != rotated);
    run.state.preview_mode = PreviewMode::Material;
    let material = redraw_and_reuse(&mut run);
    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().base_color = [1.0; 4];
    assert!(redraw_and_reuse(&mut run) != material);

    // Same texture index, same draw parameters, different uploaded pixels.
    run.compositor.scene_renderer.clear_custom_assets();
    let layer = run.compositor.scene_renderer.upload_albedo_rgba(1, 1, &[255, 0, 0, 255]);
    assert_ne!(layer, 0);
    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().albedo_tex = layer;
    let red = redraw_and_reuse(&mut run);
    run.compositor.scene_renderer.clear_custom_assets();
    assert_eq!(run.compositor.scene_renderer.upload_albedo_rgba(1, 1, &[0, 255, 0, 255]), layer);
    assert!(redraw_and_reuse(&mut run) != red);

    // Replace geometry at the same numeric slot after reset.
    run.state.preview_mode = PreviewMode::Mesh;
    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().albedo_tex = 0;
    let mesh = run.compositor.scene_renderer.upload_mesh(&primitives::create_cube_mesh(0.5)).unwrap();
    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().mesh_id = mesh;
    sync_mesh_inspector(&mut run.state, &mut run.compositor.scene_renderer);
    let before = redraw_and_reuse(&mut run);
    run.compositor.scene_renderer.clear_custom_assets();
    let mut sphere = primitives::create_sphere_mesh(0.5, 16, 24);
    assert_eq!(run.compositor.scene_renderer.upload_mesh(&sphere), Some(mesh));
    sync_mesh_inspector(&mut run.state, &mut run.compositor.scene_renderer);
    assert!(redraw_and_reuse(&mut run) != before);

    // Reuse the slot with the same name and draw data, changing only bounds.
    let mut expected = resolve_mesh_meta(&run.state, mesh).unwrap();
    sphere.aabb_max[1] += 0.25;
    sphere.sphere_radius += 0.25;
    expected.aabb_max = sphere.aabb_max;
    expected.sphere_radius = sphere.sphere_radius;
    run.compositor.scene_renderer.clear_custom_assets();
    assert_eq!(run.compositor.scene_renderer.upload_mesh(&sphere), Some(mesh));
    assert_eq!(run.compositor.scene_renderer.mesh_metadata(mesh), Some(&expected));
    sync_mesh_inspector(&mut run.state, &mut run.compositor.scene_renderer);
    assert_eq!(resolve_mesh_meta(&run.state, mesh), Some(expected));
    redraw_and_reuse(&mut run);
    run.compositor.scene_renderer.reset_default_environment();
    redraw_and_reuse(&mut run);
    run.compositor.ensure_viewport(1, 73, 73);
    redraw_and_reuse(&mut run);
    run.state.show_material_preview = false;
    let hidden = run.render_frame(None);
    assert!(hidden.render.views[1].is_none() && hidden.render.inspector_reuse.is_none());
    run.state.show_material_preview = true;
    redraw_and_reuse(&mut run);
    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().enabled = false;
    let disabled = run.render_frame(None);
    assert!(disabled.render.inspector_reuse.is_none());
    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().enabled = true;
    redraw_and_reuse(&mut run);

    run.state.reset_default_scene(&mut run.app);
    run.state.select_by_name(&mut run.app, "HeroSphere");
    redraw_and_reuse(&mut run);
    run.state.tools.frame_dbg.target = Target::Scene;
    run.state.arm_frame_debugger();
    check(&mut run, false);
    assert!(run.state.tools.frame_dbg.status == Status::Frozen);
    assert!(run.state.tools.frame_dbg.session.is_some());
    check(&mut run, false);
    run.state.close_frame_debugger(None);
    redraw_and_reuse(&mut run);
    eprintln!("Inspector GPU reuse: live/capture pixels identical, viewport, scene, material, mesh, HDR and Frame Debugger invalidations passed");
}

#[test]
#[ignore = "explicit GPU Inspector reuse and Scene timestamp readback"]
fn project_inspector_preview_reuses_during_scene_gpu_profiling() {
    use crate::tool_state::frame_debugger_actions::Target;
    use me_render::MeshRenderer;
    use me_render::gpu_profiler::{FrameGpuState, GpuPassTiming, TargetViewport};

    fn render(run: &mut Probe, reused: bool) -> (u64, Vec<u8>) {
        let frame_no = run.state.tools.prof_frame_counter;
        let frame = run.render_frame(None);
        assert!(frame.render.views[0].is_some(), "Scene did not draw on frame {frame_no}");
        assert_eq!(frame.render.inspector_reuse.is_some(), reused, "Inspector reuse on frame {frame_no}");
        assert_eq!(frame.render.views[1].is_some(), !reused, "Inspector draw on frame {frame_no}");
        (frame_no, run.inspector_pixels(&frame))
    }

    let work = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/inspector");
    fs::create_dir_all(&work).unwrap();
    let scratch = me_project::StagingDir::new(&work.canonicalize().unwrap()).unwrap();
    fs::create_dir(scratch.path().join("assets")).unwrap();
    let mut run = Probe::new(scratch.path());
    let caps = &run.compositor.gpu.caps;
    assert!(caps.supports_timestamp_query && !caps.timestamp_query_disabled_by_config, "this test requires enabled GPU timestamps");

    run.state.open_dock_panel("profiler", "Profiler", &["project"]);
    assert!(run.state.dock.is_tab_active("profiler"));
    run.state.tools.gpu_profiler.requested = Target::Scene;
    run.state.frame_timing.profiler_recording = true;

    let (_, first) = render(&mut run, false);
    let (first_reuse, cached) = render(&mut run, true);
    assert!(first == cached, "Inspector reuse changed composited pixels");

    let owner = run.state.inspected_entity().unwrap();
    run.app.world.get_mut::<MeshRenderer>(owner).unwrap().base_color = [0.12, 0.32, 0.78, 1.0];
    let (_, material) = render(&mut run, false);
    let (material_reuse, cached) = render(&mut run, true);
    assert!(material != first && material == cached, "changed material did not redraw once and then reuse");

    run.state.preview_zoom *= 1.3;
    let (_, camera) = render(&mut run, false);
    let (camera_reuse, cached) = render(&mut run, true);
    assert!(camera != material && camera == cached, "changed preview camera did not redraw once and then reuse");

    crate::gpu_profiler_host::poll_idle(&mut run.state, &run.compositor.gpu);
    for frame_no in [first_reuse, material_reuse, camera_reuse] {
        let sample = run.state.tools.live_gpu_profiler.frame(frame_no)
            .unwrap_or_else(|| panic!("missing Scene GPU sample for Inspector reuse frame {frame_no}"));
        assert_eq!(sample.identity.target, TargetViewport::Scene);
        assert!(matches!(sample.gpu_state, FrameGpuState::Ready(_)), "Scene GPU frame {frame_no}: {:?}", sample.gpu_state);
        assert!(sample.passes.iter().any(|pass| pass.label.as_str() == "forward_pbr_pass" && matches!(pass.timing, GpuPassTiming::Measured { .. })),
            "missing measured Scene forward pass on Inspector reuse frame {frame_no}");
    }
}

#[test]
#[ignore = "explicit full editor GPU, text, file and scroll measurement"]
fn project_full_editor_scroll() {
    let work = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/full-scroll");
    fs::create_dir_all(&work).unwrap();
    let scratch = me_project::StagingDir::new(&work.canonicalize().unwrap()).unwrap();
    let root = scratch.path().join("assets");
    fs::create_dir(&root).unwrap();
    // Distinct, non-uniform inputs make stale or reordered previews visible in the evidence.
    for i in 0..COUNT as u32 {
        let pixels = RgbaImage::from_fn(160, 96, |x, y| {
            let dx = x as i32 - 80;
            let dy = y as i32 - 48;
            let inside = if i % 2 == 0 {
                dx * dx + dy * dy < 44 * 44
            } else {
                dx.abs() + dy.abs() < 48
            };
            let stripe = if (x + y + i) % 29 < 6 { 55 } else { 0 };
            Rgba([
                ((i * 43) % 154 + 46) as u8 + stripe,
                ((i * 97) % 164 + 68) as u8,
                ((i * 29 + y) % 156 + 73) as u8,
                if inside { 255 } else { 0 },
            ])
        });
        pixels.save(root.join(format!("Token_{i:04}.png"))).unwrap();
    }
    let mut run = Probe::new(scratch.path());
    run.force_inspector_redraw = std::env::var_os("ME_PROJECT_PROBE_REDRAW_INSPECTOR").is_some();
    assert_eq!(run.state.disk_entries.len(), COUNT);
    let cold = Instant::now();
    assert_eq!(run.frame(None).ready, 0, "unexpected synchronous capture");
    let first = run.settle();
    let cold = cold.elapsed();
    run.evidence("before-drag.png");
    let wide = run.drag(&first.tree, 140.0);
    assert!(wide.visible < first.visible);
    run.evidence("after-drag.png");
    let mut frame = run.drag(&wide.tree, -140.0);
    assert_eq!(frame.visible, first.visible);
    let grid = crate::workspace::find_rect(&frame.tree, &crate::project_panel::project_grid_id(&run.state)).unwrap();
    run.input.cursor_px = [grid.x + grid.width * 0.5, grid.y + grid.height * 0.5];
    let mut ui = Vec::new();
    let mut cpu = Vec::new();
    let mut complete = Vec::new();
    let mut peak_uploads = 0;
    let mut max_cached = 0;
    let mut full = 0;
    let mut min_quads = usize::MAX;
    let mut steps: [Vec<Duration>; 6] = Default::default();
    let mut render_steps: [Vec<Duration>; RENDER_STEPS.len()] = Default::default();
    let mut view_sizes = [None; 3];
    let mut view_frames = [0usize; 3];
    let mut inspector_hits = 0usize;
    let initial_inspector = run.inspector_pixels(&frame);
    let mut view_allocations = [[0; 2]; 3];
    let mut max_builds = 0;
    let mut max_paints = 0;
    let max = run.state.scroll_max.get()[2];
    assert!(max > 5000.0);
    while run.state.project_scroll < max {
        let old = run.state.project_scroll;
        frame = run.frame(Some((&frame.tree, -1.0)));
        assert!(run.state.project_scroll > old, "wheel was not routed to Project at {old}");
        ui.push(frame.ui);
        cpu.push(frame.submit);
        complete.push(frame.complete);
        peak_uploads = peak_uploads.max(frame.uploads);
        max_cached = max_cached.max(frame.cached);
        min_quads = min_quads.min(frame.text_quads);
        max_builds = max_builds.max(frame.rebuilds[0]);
        max_paints = max_paints.max(frame.rebuilds[1]);
        for (series, elapsed) in steps.iter_mut().zip(frame.steps) {
            series.push(elapsed);
        }
        for (series, elapsed) in render_steps.iter_mut().zip(frame.render.times) {
            series.push(elapsed);
        }
        if let Some(size) = frame.render.inspector_reuse {
            assert!(frame.render.views[1].is_none());
            view_sizes[1] = Some(size);
            inspector_hits += 1;
        }
        for (id, view) in frame.render.views.into_iter().enumerate() {
            if let Some((size, allocations)) = view {
                view_sizes[id] = Some(size);
                view_frames[id] += 1;
                for (sum, count) in view_allocations[id].iter_mut().zip(allocations) { *sum += count; }
            }
        }
        full += usize::from(frame.ready == frame.visible);
    }
    assert!(cpu.len() > 100);
    assert_eq!(view_frames[0], cpu.len(), "Scene submissions must remain live");
    assert_eq!(view_frames[1] + inspector_hits, cpu.len());
    assert_eq!(inspector_hits, if run.force_inspector_redraw { 0 } else { cpu.len() });
    assert!(initial_inspector == run.inspector_pixels(&frame), "Inspector pixels changed while scrolling");
    eprintln!("Inspector scroll frames={} redraw={} reused={inspector_hits} force_redraw={} identical_pixels=true",
        cpu.len(), view_frames[1], run.force_inspector_redraw);
    let last = run.settle();
    run.evidence("last-page.png");
    let moved = run.frame(Some((&last.tree, 6.0)));
    assert!(run.state.project_scroll < max);
    let recent = run.settle();
    let returned = run.frame(Some((&recent.tree, -6.0)));
    let back = run.settle();
    assert_eq!(run.state.project_scroll, max);
    assert_eq!(back.decoded, last.decoded, "recent page was decoded again");
    eprintln!("Project recent pages (scroll up then down) visible={} moved_uploads={} return_uploads={} ready_on_return={}/{}",
        recent.visible, moved.uploads, returned.uploads, returned.ready, returned.visible);
    assert_eq!(returned.uploads, 0, "returning to a resident page must not upload its pixels again");
    assert_eq!(returned.ready, returned.visible, "all recent thumbnails should be ready on the first frame back");
    ui.sort_unstable();
    cpu.sort_unstable();
    complete.sort_unstable();
    let n = cpu.len();
    let p95 = (n * 95).div_ceil(100) - 1;
    eprintln!("Workspace per scroll frame: max_builds={max_builds} max_paints={max_paints}");
    for (name, mut series) in ["input_tick", "build", "initial_layout", "finalize", "collect_paint", "prepare_render"]
        .into_iter().zip(steps)
    {
        series.sort_unstable();
        eprintln!("Workspace {name} p50={:?} p95={:?}", series[n / 2], series[p95]);
    }
    for (name, mut series) in RENDER_STEPS.into_iter().zip(render_steps) {
        series.sort_unstable();
        eprintln!("Prepare render {name} p50={:?} p95={:?}", series[n / 2], series[p95]);
    }
    for id in 0..3 {
        let [transient, bloom] = view_allocations[id];
        eprintln!("Prepare render viewport {id} frames={} last_size={:?} allocated_transient={transient} allocated_bloom={bloom}",
            view_frames[id], view_sizes[id]);
    }
    eprintln!(
        "Full editor scroll gpu={} assets={COUNT} size={SIZE:?} visible={} after_drag={} cold_to_full={cold:?} frames={n} fully_ready_frames={full} min_text_quads={min_quads} ui_p95={:?} cpu_p50={:?} cpu_p95={:?} submit_and_wait_p95={:?} peak_uploads={peak_uploads} peak_cached_pixels={max_cached} return_new_decodes=0",
        run.state.gpu_label,
        first.visible,
        wide.visible,
        ui[p95],
        cpu[n / 2],
        cpu[p95],
        complete[p95]
    );
}

#[test]
#[ignore = "requires the Sun Temple texture pack and the native GPU thumbnail queue"]
fn project_sun_temple_cold_and_reopen() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let work = repo.join("tmp/docs-artifacts/editor-wave2/full-scroll");
    fs::create_dir_all(&work).unwrap();
    let project = me_project::StagingDir::new(&work.canonicalize().unwrap()).unwrap();
    let root = project.path().join("assets");
    fs::create_dir(&root).unwrap();
    let mut files = 0;
    let mut bytes = 0;
    let mut pixels = 0u64;
    for file in fs::read_dir(repo.join("assets/orca-suntemple/Textures")).unwrap() {
        let path = file.unwrap().path();
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jpg")) { continue; }
        let (w, h) = image::image_dimensions(&path).unwrap();
        pixels += u64::from(w) * u64::from(h);
        files += 1;
        bytes += fs::copy(&path, root.join(path.file_name().unwrap())).unwrap();
    }
    assert!(files >= 100, "requires the real Sun Temple texture pack");
    let mut first_pixels = None;
    for stage in ["cold", "reopen"] {
        let mut run = Probe::new(project.path());
        // Opt into the native cache in this disposable project. Ordinary headless capture
        // must not create Library entries or masquerade as a warm native session.
        run.state.asset_refresh.native = true;
        assert_eq!(run.state.disk_entries.len(), files);
        let start = Instant::now();
        let initial = run.frame(None);
        assert_eq!(initial.ready, 0, "the UI must not synchronously load cached thumbnails");
        let mut frame = run.settle();
        let first = start.elapsed();
        let visible = frame.visible;
        let grid = crate::workspace::find_rect(&frame.tree, &crate::project_panel::project_grid_id(&run.state)).unwrap();
        run.input.cursor_px = [grid.x + grid.width * 0.5, grid.y + grid.height * 0.5];
        let max = run.state.scroll_max.get()[2];
        assert!(max > 0.);
        let mut cpu = Vec::new();
        let mut wait = Vec::new();
        let mut ready = 0;
        let mut total = 0;
        let mut peak_uploads = frame.uploads;
        let mut peak_cache = frame.cached;
        // One line per turn; measure the immediately displayed result separately
        // from time until all visible images have been displayed at least once.
        while run.state.project_scroll < max {
            let old = run.state.project_scroll;
            let started = Instant::now();
            frame = run.frame(Some((&frame.tree, -1.)));
            assert!(run.state.project_scroll > old);
            cpu.push(frame.submit);
            ready += frame.ready;
            total += frame.visible;
            peak_uploads = peak_uploads.max(frame.uploads);
            peak_cache = peak_cache.max(frame.cached);
            while frame.ready != frame.visible {
                assert!(started.elapsed() < Duration::from_secs(20));
                frame = run.frame(None);
                peak_uploads = peak_uploads.max(frame.uploads);
                peak_cache = peak_cache.max(frame.cached);
            }
            wait.push(started.elapsed());
        }
        let elapsed = start.elapsed();
        cpu.sort_unstable();
        wait.sort_unstable();
        let n = cpu.len();
        let p95 = (n * 95).div_ceil(100) - 1;
        let last = run.target.readback_rgba8(&run.compositor.gpu).unwrap();
        let x0 = grid.x.ceil() as usize;
        let x1 = (grid.x + grid.width).floor() as usize;
        let y0 = grid.y.ceil() as usize;
        let y1 = (grid.y + grid.height).floor() as usize;
        let preview: Vec<u8> = last.chunks_exact(SIZE[0] as usize * 4)
            .take(y1).skip(y0).flat_map(|row| row[x0 * 4..x1 * 4].iter().copied()).collect();
        assert!(preview.windows(2).any(|pair| pair[0] != pair[1]));
        if let Some(previous) = first_pixels.as_ref() {
            assert!(&preview == previous, "same folder on reopen must draw identical final grid pixels");
        } else { first_pixels = Some(preview); }
        run.evidence(&format!("sun-temple-{stage}.png"));
        let (hits, decodes, writes) = run.compositor.project_thumbnails.probe_disk_counts();
        eprintln!("Sun Temple {stage} disk_hits={hits} disk_decodes={decodes} disk_writes={writes}");
        if stage == "cold" {
            assert!(writes > 0, "requires native thumbnail caching");
        } else {
            assert!(hits > 0, "reopen must consume thumbnails from the previous session");
        }
        eprintln!("Sun Temple {stage} adapter={} jpg={files} bytes={bytes} source_pixels={pixels} first_visible={visible} first_ready={first:?} folder_ready={elapsed:?} wheel_steps={n} ready_slots_on_wheel={ready}/{total} cpu_p50={:?} cpu_p95={:?} settle_p95={:?} peak_uploads={peak_uploads} peak_cached_pixels={peak_cache}",
            run.state.gpu_label, cpu[n/2], cpu[p95], wait[p95]);
    }
}
