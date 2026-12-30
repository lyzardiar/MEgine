use super::{FIXTURE, Result, require};
use crate::{compositor::EditorCompositor, controls::EditorInputController, controls_ctx::hover_name, dock_host::DOCK_SPLIT_PX, keyboard::EditorKeyInput,
    state::{EditorState, GameAspect}};
use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, OffscreenCaptureTarget};
use me_scene::{PrefabInstanceNode, SceneAsset, TransactionLog, capture_scene_document, scene_record_id};
use me_ui::{DockNode, DockTab, SplitAxis, UiNode, UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, sync::Arc};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

pub(super) struct Editor {
    pub app: App,
    pub state: EditorState,
    pub compositor: EditorCompositor,
    input: EditorInputController,
    size: [u32; 2],
}

impl Editor {
    pub fn new(project: &Path, gpu: Arc<GpuDevice>) -> Self {
        let target = OffscreenCaptureTarget::new(&gpu, 1, 1);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut state = EditorState::for_project(project.to_owned(), me_project::asset_mount(project));
        state.auto_convert_legacy_scenes_on_load = false;
        state.game_aspect = GameAspect::Free;
        state.show_activity_bar = false;
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        let mut editor = Self { app, state, compositor, input: EditorInputController::default(), size: [1600, 900] };
        editor.layout([1600, 900], 360.0);
        editor
    }

    pub fn layout(&mut self, [width, height]: [u32; 2], inspector: f32) {
        let tabs = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let left = if width >= 1600 { 275.0 } else { 180.0 };
        let after_root_split = width as f32 - DOCK_SPLIT_PX;
        let available = after_root_split - left - DOCK_SPLIT_PX;
        // The dock floors the first pane's width. Aim inside its DIP interval.
        let ratio = |first, span| (first + 0.5) / span;
        let viewport = Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.7,
            first: tabs("scene_view"), second: tabs("project") });
        self.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: ratio(left, after_root_split), first: tabs("hierarchy"),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: ratio(available - inspector, available),
                first: viewport, second: tabs("inspector") }) };
        self.state.dock.maximized = None;
        self.size = [width, height];
    }

    pub fn path(&self, relative: &str) -> PathBuf { self.state.project_root.join(FIXTURE).join(relative) }

    pub fn open(&mut self, relative: &str) -> Result {
        self.open_path(&self.path(relative))
    }

    pub fn open_path(&mut self, path: &Path) -> Result {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
        self.state.close_menus();
        self.state.open_scene_document(path, &mut self.app)?;
        self.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        self.app.tick_edit_only();
        Ok(())
    }

    pub fn entity(&mut self, id: u64) -> Result<Entity> {
        self.app.world.query::<Entity>().iter(&self.app.world).find(|&entity| scene_record_id(&self.app.world, entity) == Some(id))
            .ok_or_else(|| format!("missing scene entity ID {id}").into())
    }

    pub fn node(&self, entity: Entity) -> Result<&PrefabInstanceNode> {
        self.app.world.get(entity).ok_or_else(|| format!("entity {entity:?} has no prefab link").into())
    }

    pub fn select(&mut self, id: u64) -> Result<Entity> {
        let entity = self.entity(id)?;
        self.click(&format!("EntityRow_{}", entity.to_bits()))?;
        require(self.state.selected == Some(entity), format!("Hierarchy did not select stable ID {id}"))?;
        Ok(entity)
    }

    pub fn tree(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0] as f32, self.size[1] as f32)
    }

    pub fn reveal(&mut self, id: &str) -> Result<UiTree> {
        self.reveal_with_margin(id, 2.0)
    }

    pub fn reveal_with_margin(&mut self, id: &str, margin: f32) -> Result<UiTree> {
        let tree = self.tree();
        let target = node(&tree, id)?;
        let mut ancestor = target.parent;
        while let Some(parent) = ancestor.and_then(|id| tree.get(id)) {
            if parent.name == "InspectorBody" {
                let body = parent.computed_rect;
                let target = target.computed_rect;
                let down = bottom(target) + margin - bottom(body);
                let up = target.y - body.y - margin;
                if down > 0.0 || up < 0.0 {
                    let scroll = self.state.prefab_ui.reveal_scroll.take().unwrap_or(self.state.insp_scroll);
                    self.state.insp_scroll = (scroll + down.max(0.0) + up.min(0.0)).max(0.0);
                    return Ok(self.tree());
                }
                break;
            }
            ancestor = parent.parent;
        }
        Ok(tree)
    }

    fn point(&mut self, id: &str) -> Result<[f32; 2]> {
        let tree = self.reveal(id)?;
        let at = center(node(&tree, id)?.computed_rect);
        let hit = hover_name(&tree, at[0], at[1]);
        require(hit == id, format!("{id} center hit {hit:?}"))?;
        Ok(at)
    }

    pub fn click(&mut self, id: &str) -> Result { self.mouse(id, MouseButton::Left) }

    pub fn mouse(&mut self, id: &str, button: MouseButton) -> Result {
        let at = self.point(id)?;
        self.mouse_at(at, button);
        Ok(())
    }

    pub fn mouse_at(&mut self, at: [f32; 2], button: MouseButton) {
        self.move_to(at);
        self.edge(button, ElementState::Pressed);
        self.edge(button, ElementState::Released);
        self.app.tick_edit_only();
    }

    pub fn window_blur(&mut self) { self.input.handle_window_focus_lost(&mut self.state, &mut self.app); }

    pub fn drop_asset_in_scene(&mut self, path: &Path, position: me_base::Vec3) -> Result {
        self.state.open_folder(path.parent().ok_or("Prefab asset has no parent folder")?.to_owned());
        let index = self.state.project_items().iter().position(|entry| entry.path == path).ok_or("Prefab asset is missing from Project")?;
        let from = self.point(&format!("ProjItem_{index}"))?;
        let tree = self.tree();
        let viewport = node(&tree, "scene_view")?.computed_rect;
        let camera = self.state.build_scene_camera((viewport.width / viewport.height.max(1.0)).max(0.25));
        let clip = camera.proj * camera.view * position.extend(1.0);
        let to = [viewport.x + (1.0 + clip.x / clip.w) * viewport.width * 0.5,
            viewport.y + (1.0 - clip.y / clip.w) * viewport.height * 0.5];
        require(hover_name(&tree, to[0], to[1]) == "scene_view", format!("Prefab drop at {position:?} does not hit Scene"))?;
        self.move_to(from);
        self.edge(MouseButton::Left, ElementState::Pressed);
        self.move_to(to);
        self.edge(MouseButton::Left, ElementState::Released);
        self.app.tick_edit_only();
        Ok(())
    }

    fn move_to(&mut self, at: [f32; 2]) {
        let tree = self.tree();
        self.input.handle_cursor_moved(at[0], at[1], Some(&tree), &mut self.state, &mut self.app);
    }

    fn edge(&mut self, button: MouseButton, edge: ElementState) {
        let tree = self.tree();
        self.input.handle_mouse_button(button, edge, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        self.state.flush_game_input(&mut self.app);
    }

    pub fn keys(&mut self, code: KeyCode, mods: ModifiersState) {
        self.input.modifiers = mods;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
        self.app.tick_edit_only();
    }

    pub fn key(&mut self, code: KeyCode) { self.keys(code, ModifiersState::empty()); }
    pub fn shortcut(&mut self, code: KeyCode) { self.keys(code, ModifiersState::CONTROL); }

    pub fn number(&mut self, id: &str, value: &str) -> Result {
        self.click(id)?;
        self.shortcut(KeyCode::KeyA);
        self.input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) }, &mut self.state, &mut self.app, None);
        self.key(KeyCode::Enter);
        Ok(())
    }

    pub fn field(&mut self, fold: &str, child: &str) -> Result {
        if find(&self.tree(), child).is_none() { self.click(fold)?; }
        node(&self.tree(), child)?;
        Ok(())
    }

    pub fn color(&mut self, value: [f32; 4]) -> Result {
        self.color_field("Fold_Sprite", "OpenColor_Sprite", value)
    }

    pub fn color_field(&mut self, fold: &str, control: &str, value: [f32; 4]) -> Result {
        self.field(fold, control)?;
        self.click(control)?;
        node(&self.tree(), "ColorPickerPopover")?;
        // The picker submits individual channels. Feed a single exact RGBA sample to the same authoring callback.
        crate::color_picker::apply_color(&mut self.app, &mut self.state, value);
        self.state.close_menus();
        Ok(())
    }

    pub fn scale_uniform(&mut self, entity: Entity) -> Result {
        use me_ecs::LocalTransform;
        self.field("Fold_Transform", "Scrub_Scale_X")?;
        let old_lock = self.state.uniform_scale_lock;
        if !old_lock { self.click("InspUniformScaleBtn")?; }
        let [x, y] = self.point("Scrub_Scale_X")?;
        self.move_to([x, y]);
        let before = self.history();
        self.input.modifiers = ModifiersState::SHIFT;
        self.edge(MouseButton::Left, ElementState::Pressed);
        for dx in [8.0, 16.0, 25.0] {
            self.move_to([x + dx, y]);
        }
        let preview = self.app.world.get::<LocalTransform>(entity).ok_or("scale target vanished")?.scale;
        let held = self.history();
        self.edge(MouseButton::Left, ElementState::Released);
        self.input.modifiers = ModifiersState::empty();
        if !old_lock { self.click("InspUniformScaleBtn")?; }
        require(preview == [1.5, 1.5, 1.0] && self.app.world.get::<LocalTransform>(entity).is_some_and(|tr| tr.scale == preview), format!("planar scale preview or release changed: {preview:?}"))?;
        require(before == held, "scale scrub pushed history before release")?;
        let transform = self.app.world.get::<LocalTransform>(entity).ok_or("scale target vanished")?;
        require(transform.scale == [1.5; 3], "locked scale scrub did not apply to all three axes")?;
        self.history_is(before[0] + 1, 0, true)
    }

    pub fn scene(&mut self) -> SceneAsset { capture_scene_document(&mut self.app.world, "DualInstances") }

    pub fn history(&self) -> [usize; 2] {
        let log = self.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }

    pub fn history_receipt(&self) -> Value {
        let log = self.app.world.resource::<TransactionLog>();
        json!({"undo": log.undo_len(), "redo": log.redo_len(), "dirty": self.state.scene_dirty,
            "undo_stack": log.undo_labels(), "redo_stack": log.redo_labels()})
    }

    pub fn history_is(&self, undo: usize, redo: usize, dirty: bool) -> Result {
        require(self.history() == [undo, redo] && self.state.scene_dirty == dirty,
            format!("expected history {undo}/{redo}/{dirty}, got {}", self.history_receipt()))
    }

    pub fn capture(&mut self, [width, height]: [u32; 2]) -> Result<image::RgbaImage> {
        self.compositor.capture_game(&mut self.app, &mut self.state, UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 })
    }
}

pub(super) fn find<'a>(tree: &'a UiTree, id: &str) -> Option<&'a UiNode> {
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node))
}

pub(super) fn node<'a>(tree: &'a UiTree, id: &str) -> Result<&'a UiNode> {
    find(tree, id).ok_or_else(|| format!("missing UI control {id}").into())
}

pub(super) fn label(node: &UiNode) -> &str {
    match &node.kind { WidgetKind::Label { text, .. } => text, WidgetKind::Button { label, .. } => label, _ => "" }
}

pub(super) fn center(r: UiRect) -> [f32; 2] { [r.x + r.width / 2.0, r.y + r.height / 2.0] }
pub(super) fn right(r: UiRect) -> f32 { r.x + r.width }
pub(super) fn bottom(r: UiRect) -> f32 { r.y + r.height }
