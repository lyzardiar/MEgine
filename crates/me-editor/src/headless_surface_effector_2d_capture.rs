//! SFE-10 Scene and Game capture on the production Editor viewport paths.

use crate::compositor::EditorCompositor;
use crate::physics_2d::{ONE_WAY_ARROW, SURFACE_ARROW, SURFACE_LABEL, SuppressSurfaceEffectorPreview};
use crate::state::{EditorLayout, EditorState};
use me_app::App;
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_physics::{Collider2D, OneWayPlatform2D, PhysicsEvents2D, SurfaceEffector2D, sample_physics_2d};
use me_project::{Project, Role, StartupReporter};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path, sync::Arc};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const GAME: [u32; 2] = [640, 360];
const WINDOW: [u32; 2] = [1280, 760];

pub(crate) fn capture_if_requested(args: &[OsString]) -> Option<Result<()>> {
    let capture = args.iter().position(|arg| arg == "--capture-surface-effector-2d")?;
    Some((|| {
        let output = args.get(capture + 1).ok_or("missing SFE-10 output directory")?;
        let project = args.windows(2).find(|pair| pair[0] == "--surface-effector-project").ok_or("missing --surface-effector-project")?;
        run(Path::new(output), Path::new(&project[1]))
    })())
}

// Keep the capture frame out of the startup argument check in optimized builds.
#[inline(never)]
fn run(out: &Path, root: &Path) -> Result<()> {
    me_base::init_telemetry(true);
    let project = Project::open(root)?;
    let scene = project.scene(None, Role::Editor, true)?;
    if !scene.absolute.to_string_lossy().ends_with(".mscene.ron") { return Err("SFE-10 requires the authored startup RON".into()); }
    let mut reporter = StartupReporter::new(None, Role::Editor, root, None)?;
    reporter.acquire_project_activity(&project.root)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let mut probe = Probe { out, app: crate::build_editor_app(true), state: EditorState::for_project(project.root, project.assets),
        compositor: EditorCompositor::new(Arc::clone(&gpu), OffscreenCaptureTarget::new(&gpu, 1, 1).format), gpu };
    probe.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: probe.gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
    probe.state.apply_layout(EditorLayout::Default);
    probe.state.open_scene_document(&scene.absolute, &mut probe.app)?;
    probe.state.scene_is_2d = true;
    probe.state.show_gizmos = true;
    probe.state.cam_target = Vec3::ZERO;
    probe.state.cam_distance = 9.0;
    probe.state.apply_camera_to_world(&mut probe.app);
    probe.state.select_by_name(&mut probe.app, "Platform");
    probe.state.selected.ok_or("missing Platform")?;
    std::fs::create_dir_all(out)?;
    let pair = probe.capture_pair()?;
    probe.state.exit_play_mode(&mut probe.app);
    // Stop restores the author snapshot and remaps selection to the restored entity.
    probe.state.select_by_name(&mut probe.app, "Platform");
    let restored = probe.state.selected.ok_or("missing restored Platform")?;
    let states = probe.capture_states(restored)?;
    std::fs::write(out.join("editor.json"), serde_json::to_vec_pretty(&json!({ "pair": pair, "states": states }))?)?;
    println!("SFE-10 Editor captured two Scene/Game samples and {} direction states", states.len());
    Ok(())
}

struct Probe<'a> {
    out: &'a Path,
    app: App,
    state: EditorState,
    gpu: Arc<GpuDevice>,
    compositor: EditorCompositor,
}

impl Probe<'_> {
    fn capture_pair(&mut self) -> Result<Vec<Value>> {
        self.state.enter_play_mode(&mut self.app);
        if !self.state.is_playing { return Err("failed to enter Editor Play mode".into()); }
        self.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        self.state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        let baseline = self.events();
        let mut rows = Vec::new();
        let mut camera = None;
        for (label, overlay) in [("on", true), ("off", false)] {
            if !overlay { self.app.world.insert_resource(SuppressSurfaceEffectorPreview); }
            let scene = self.scene_frame(&format!("scene-overlay-{label}"), false, overlay.then_some(Vec2::ZERO), overlay.then_some("0 units/s"), false)?;
            let slot = UiRect { x: 0.0, y: 0.0, width: GAME[0] as f32, height: GAME[1] as f32 };
            let (packet, w, h) = self.compositor.prepare_game_capture(&mut self.app, &mut self.state, slot).ok_or("Game viewport unavailable")?;
            if [w, h] != GAME { return Err(format!("unexpected Game sample size {w}x{h}, expected {}x{}", GAME[0], GAME[1]).into()); }
            if packet.active_camera.is_none() { return Err("missing Game camera".into()); }
            let frame_camera = (packet.active_camera, packet.camera.view, packet.camera.proj);
            if camera.is_some_and(|before| before != frame_camera) { return Err("Game camera changed between samples".into()); }
            camera = Some(frame_camera);
            let (image, stats) = self.compositor.capture_prepared_game_with_stats(&packet, w, h)?;
            image.save(self.out.join(format!("game-overlay-{label}.png")))?;
            let step = sample_physics_2d(&self.app.world, &[], &[], &[]).fixed_step;
            let events = self.events();
            if step != 0 || events.collisions != baseline.collisions || events.triggers != baseline.triggers {
                return Err("SFE-10 capture changed the fixed step or physics event queue".into());
            }
            rows.push(json!({ "overlay": overlay, "scene": scene, "world_batches": stats.world.batches, "world_quads": stats.world.quads,
                "fixed_step": step, "new_collisions": 0, "new_triggers": 0 }));
        }
        self.app.world.remove_resource::<SuppressSurfaceEffectorPreview>();
        Ok(rows)
    }

    fn events(&self) -> PhysicsEvents2D {
        self.app.world.resource::<PhysicsEvents2D>().clone()
    }

    fn capture_states(&mut self, platform: Entity) -> Result<Vec<Value>> {
        self.state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        let mut rows = Vec::new();
        let value = |speed| SurfaceEffector2D { speed, ..Default::default() };
        for (name, speed, direction, label, narrow, one_way) in [
            ("positive", 1.2, Some(Vec2::X), Some("1.2 units/s"), false, false),
            ("negative", -1.2, Some(-Vec2::X), Some("1.2 units/s"), false, false),
            ("zero", 0.0, Some(Vec2::ZERO), Some("0 units/s"), false, false),
            ("narrow", 1.2, Some(Vec2::X), None, true, false),
            ("one-way", 1.2, Some(Vec2::X), Some("1.2 units/s"), false, true),
        ] {
            self.app.world.entity_mut(platform).insert(value(speed));
            if one_way { self.app.world.entity_mut(platform).insert(OneWayPlatform2D::default()); }
            rows.push(self.scene_frame(name, narrow, direction, label, one_way)?);
        }
        self.app.world.entity_mut(platform).remove::<OneWayPlatform2D>();
        let angle = std::f32::consts::FRAC_PI_6;
        let parent = self.app.world.spawn(LocalTransform { rotation: Quat::from_rotation_z(angle).to_array(), scale: [-1.0, 1.0, 1.0], ..LocalTransform::IDENTITY }).id();
        self.app.world.entity_mut(platform).insert(ParentEntity(parent));
        self.app.tick_edit_only();
        let mirrored = Vec2::new(-0.8660254, 0.5);
        rows.push(self.scene_frame("mirrored-parent", false, Some(mirrored), Some("1.2 units/s"), false)?);
        self.app.world.get_mut::<LocalTransform>(parent).ok_or("missing parent transform")?.scale[0] = 1.0;
        self.app.world.get_mut::<LocalTransform>(platform).ok_or("missing platform transform")?.scale[0] = -1.0;
        self.app.tick_edit_only();
        rows.push(self.scene_frame("mirrored-child", false, Some(mirrored), Some("1.2 units/s"), false)?);
        self.app.world.entity_mut(platform).remove::<ParentEntity>();
        self.app.world.despawn(parent);
        self.app.world.entity_mut(platform).insert(LocalTransform::IDENTITY);
        self.app.tick_edit_only();
        self.state.select_entity(None, &self.app);
        rows.push(self.scene_frame("deselected", false, None, None, false)?);
        self.state.select_entity(Some(platform), &self.app);
        self.app.world.entity_mut(platform).insert(SurfaceEffector2D { enabled: false, ..value(1.2) });
        rows.push(self.scene_frame("disabled", false, None, None, false)?);
        self.app.world.entity_mut(platform).insert(SurfaceEffector2D { affect_layers: 0, ..value(1.2) });
        rows.push(self.scene_frame("empty-mask", false, None, None, false)?);
        self.app.world.entity_mut(platform).insert(value(1.2)).remove::<Collider2D>();
        rows.push(self.scene_frame("missing-collider", false, None, None, false)?);
        Ok(rows)
    }

    fn scene_frame(&mut self, name: &str, narrow: bool, direction: Option<Vec2>, expected_label: Option<&str>, one_way: bool) -> Result<Value> {
        let size = if narrow { [100, 340] } else { WINDOW };
        let [w, h] = size.map(|d| d as f32);
        let tree = if narrow {
            let mut tree = UiTree::new();
            let root = crate::viewport_tabs::build_scene_pane(&mut tree, &mut self.app, &self.state, w, h);
            tree.set_root(root);
            tree.compute_layout(w, h);
            tree
        } else { crate::workspace::build_live_editor_ui_tree(&mut self.app, &mut self.state, w, h) };
        let paint = self.compositor.collect_ui_paint(&tree);
        let rect = paint.viewports.iter().find(|slot| slot.view_id == 0).ok_or("Scene viewport unavailable")?.rect;
        let arrows: Vec<_> = tree.iter().filter(|(_, node)| node.name == SURFACE_ARROW).map(|(_, node)| node).collect();
        let label = tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name == SURFACE_LABEL => Some((text.as_str(), node.computed_rect.y)),
            _ => None,
        });
        let other_arrow = tree.iter().any(|(_, node)| node.name == ONE_WAY_ARROW);
        let other_label_y = tree.iter().find_map(|(_, node)| (node.name == "scene_view::one_way_platform_label").then_some(node.computed_rect.y));
        let inspector_status = match name {
            "zero" => Some("Stationary"),
            "empty-mask" => Some("No affected layers"),
            "missing-collider" => Some("Requires a solid Collider 2D on this object"),
            _ => None,
        };
        let has_inspector_text = |expected: &str| tree.iter().any(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } => text == expected,
            _ => false,
        });
        let status = tree.iter().filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name.starts_with("P2SurfaceEffectorStatus::") => Some(text.as_str()),
            _ => None,
        }).collect::<Vec<_>>().join(" ");
        let center = Vec2::new(rect.width, rect.height) * 0.5;
        let covers = |point: Vec2| arrows.iter().any(|node| node.style.absolute_pos.is_some_and(|[x, y]|
            (x..=x + node.style.width.unwrap_or(0.0)).contains(&point.x) && (y..=y + node.style.height.unwrap_or(0.0)).contains(&point.y)));
        let direction_ok = match direction {
            Some(dir) if dir == Vec2::ZERO => covers(center - Vec2::X * 4.0) && covers(center + Vec2::X * 4.0) && !covers(center + Vec2::X * 12.0),
            Some(dir) => covers(center + dir * 30.0) && !covers(center - dir * 15.0),
            None => arrows.is_empty(),
        };
        let (scene, _, _) = self.compositor.prepare_viewports(&mut self.app, &mut self.state, &paint);
        let (scene, sw, sh) = scene.ok_or("Scene render packet unavailable")?;
        let target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]);
        self.compositor.render_frame(&[(0, &scene, sw, sh)], crate::overlay_cfg(&self.app, &self.state), self.state.game_show_gizmos, &paint, &target.view, size);
        let pixels = target.readback_rgba8(&self.gpu)?;
        image::RgbaImage::from_raw(size[0], size[1], pixels).ok_or("invalid Scene RGBA size")?.save(self.out.join(format!("{name}.png")))?;
        if !direction_ok || label.map(|(text, _)| text) != expected_label || one_way != other_arrow
            || (one_way && !label.zip(other_label_y).is_some_and(|((_, surface), other)| other - surface >= 16.0)) {
            return Err(format!("{name}: direction={direction_ok}, arrow nodes={}, label={label:?}, one-way={other_arrow}", arrows.len()).into());
        }
        if inspector_status.is_some_and(|text| text != status)
            || (name == "positive" && (!has_inspector_text("Speed (units/s)") || !has_inspector_text("Affect Layers"))) {
            return Err(format!("{name}: expected Surface Effector Inspector fields or status are missing").into());
        }
        Ok(json!({ "name": name, "arrow_nodes": arrows.len(), "label": expected_label, "one_way": one_way,
            "inspector_status": inspector_status, "viewport": [rect.x, rect.y, rect.width, rect.height] }))
    }
}
