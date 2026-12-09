use crate::{compositor::EditorCompositor, game_input::GameViewportMetrics, state::{EditorState, FocusPanel, GameAspect}};
use image::RgbaImage;
use me_app::App;
use me_ecs::{Entity, World};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_project::{Project, Role};
use me_scene::{SceneName, TransactionLog, UiCanvas};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{canvas_pixel_snap_replay::{self as replay, Host, Result}, canvas_replay::CanvasEvent};
use serde_json::{Value, json};
use std::{cell::RefCell, ffi::OsString, path::{Path, PathBuf}, rc::Rc};

pub(crate) fn run_if_requested(args: &[OsString]) -> bool {
    let result = replay::dispatch(args, "editor", || {
        let mut compositor = None;
        move |root: &Path, scene: &str, size| {
            let (compositor, texture_limit) = match &compositor {
                Some((value, limit)) => (Rc::clone(value), *limit),
                None => {
                    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
                    let limit = gpu.device.limits().max_texture_dimension_2d;
                    let value = Rc::new(RefCell::new(EditorCompositor::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb)));
                    compositor = Some((Rc::clone(&value), limit));
                    (value, limit)
                }
            };
            EditorGame::open(root, scene, size, compositor, texture_limit)
        }
    });
    let Some(result) = result else { return false; };
    if let Err(error) = result {
        eprintln!("Canvas pixel snap verification failed: {error}");
        std::process::exit(1);
    }
    true
}

struct EditorGame {
    app: App,
    state: EditorState,
    compositor: Rc<RefCell<EditorCompositor>>,
    slot: UiRect,
    tree: UiTree,
}

impl EditorGame {
    fn open(root: &Path, scene: &str, [width,height]: [u32;2], compositor: Rc<RefCell<EditorCompositor>>, texture_limit: u32) -> Result<Self> {
        let project = Project::open(root)?;
        let relative = PathBuf::from(format!("assets/scenes/{scene}.mscene.ron"));
        let path = project.scene(Some(&relative), Role::Editor, true)?.absolute;
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(project.root, project.assets);
        state.open_scene_document(&path, &mut app)?;
        state.game_aspect = GameAspect::Free;
        state.show_grid = false;
        let mut pipeline = app.world.resource_mut::<me_render::RenderPipelineAsset>();
        pipeline.render_scale = 1.0;
        pipeline.anti_aliasing = me_render::pipeline_asset::AntiAliasingMode::Disabled;
        pipeline.hdr_enabled = false;
        app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
        let [width,height] = [width as f32,height as f32];
        let slot = UiRect { x: 0.0, y: 0.0, width, height };
        let mut tree = UiTree::new();
        let game = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: String::new() },
            UiStyle { width: Some(width), height: Some(height), ..Default::default() });
        tree.set_root(game);
        tree.compute_layout(width, height);
        state.enter_play_mode(&mut app);
        if !state.is_playing { return Err("Editor failed to enter Play".into()); }
        state.focus_panel = FocusPanel::Game;
        state.game_window_focus(&mut app, true);
        Ok(Self { app,state,compositor,slot,tree })
    }
}

impl Host for EditorGame {
    fn world(&mut self) -> &mut World { &mut self.app.world }

    fn set_snap(&mut self, entity: Entity, snap: bool) -> Result {
        if self.app.world.get::<UiCanvas>(entity).ok_or("Canvas missing")?.pixel_perfect == snap { return Ok(()); }
        let before = self.app.world.resource::<TransactionLog>().undo_len();
        self.state.select_entity(Some(entity), &mut self.app);
        let handled = crate::inspector_2d_actions::handle_command("CanvasPixelPerfectToggle", &mut self.state, &mut self.app);
        self.state.select_entity(None, &mut self.app);
        if !handled || self.app.world.resource::<TransactionLog>().undo_len() != before + 1
            || self.app.world.get::<UiCanvas>(entity).is_none_or(|canvas| canvas.pixel_perfect != snap) {
            return Err("Inspector Pixel Perfect command did not commit the requested toggle".into());
        }
        Ok(())
    }

    fn history(&mut self, redo: bool) -> Result<bool> {
        let action = if redo { self.state.redo(&mut self.app) } else { self.state.undo(&mut self.app) };
        action.map(|_| true).ok_or_else(|| "Canvas Pixel Perfect history action failed".into())
    }

    fn refresh(&mut self) -> Result {
        self.app.tick_edit_only();
        let mut compositor = self.compositor.borrow_mut();
        let EditorCompositor { canvas, scene_renderer, .. } = &mut *compositor;
        canvas.sync_mask_assets(&mut self.app, &mut self.state, scene_renderer);
        self.state.sync_game_slot(&mut self.app, self.slot);
        Ok(())
    }

    fn capture(&mut self) -> Result<RgbaImage> {
        self.compositor.borrow_mut().capture_game(&mut self.app, &mut self.state, self.slot)
    }

    fn dispatch(&mut self, event: CanvasEvent) -> Result {
        let CanvasEvent::Pointer(action, Some(window)) = event else { return Err("expected a positioned Game pointer event".into()); };
        self.state.game_pointer(&self.tree, window, action);
        self.state.flush_game_input(&mut self.app);
        Ok(())
    }

    fn scene_preview(&mut self, probes: &[[f32;2]]) -> Result<Option<(RgbaImage, Value)>> {
        let mut compositor = self.compositor.borrow_mut();
        let mut paint = me_ui::paint::PaintOutput::default();
        paint.viewports.extend([0,2].map(|view_id| me_ui::paint::ViewportSlotRect { view_id, rect:self.slot }));
        let (scene, _, _) = compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (scene,w,h) = scene.ok_or("Scene viewport unavailable")?;
        let frame = compositor.canvas.scene_frame();
        let nodes = frame.nodes.iter().filter_map(|node| {
            let name = &self.app.world.get::<SceneName>(node.entity)?.0;
            let rect = node.local_rect;
            Some((name,json!([rect.min,[rect.max[0],rect.min[1]],rect.max,[rect.min[0],rect.max[1]]].map(|point| frame.project_local(node.entity,point)))))
        }).collect::<std::collections::BTreeMap<_,_>>();
        let hits: Vec<_> = probes.iter().map(|&pos| {
            frame.hit_test(pos).and_then(|hit| self.app.world.get::<SceneName>(hit.entity)).map(|name| name.0.as_str())
        }).collect();
        let observations = json!({"nodes":nodes,"hits":hits});
        let EditorCompositor { canvas, scene_renderer, .. } = &mut *compositor;
        let draw = me_render::CanvasDraw { primitives: canvas.primitives(0), glyph_atlas: None };
        let (bytes,_) = scene_renderer.render_headless_capture_with_draws(&scene,w,h,draw)?;
        let image = RgbaImage::from_raw(w,h,bytes).ok_or("invalid Scene readback size")?;
        Ok(Some((image,observations)))
    }
}
