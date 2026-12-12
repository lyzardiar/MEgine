use super::{Verification, VerifyResult, WIDTH, WINDOW};
use crate::{controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput, state::{GameAspect, OpenMenu}};
use me_ecs::Entity;
use me_scene::{SceneAsset, TransactionLog, capture_scene_document, scene_record_id};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::path::Path;
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

pub(super) struct Replay<'a> {
    pub editor: Verification,
    pub steps: Vec<Value>,
    output: &'a Path,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
pub(super) struct History { pub undo: usize, pub redo: usize, pub dirty: bool }

pub(super) fn require(condition: bool, error: impl Into<String>) -> VerifyResult {
    if condition { Ok(()) } else { Err(error.into().into()) }
}

impl<'a> Replay<'a> {
    pub(super) fn new(mut editor: Verification, output: &'a Path) -> Self {
        let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
        let [width, _] = WINDOW.map(|value| value as f32);
        let bar = crate::dock_host::DOCK_SPLIT_PX;
        let left = 176.0;
        let rest = width - left - bar * 2.0;
        editor.state.show_activity_bar = false;
        editor.state.game_maximize_on_play = false;
        editor.state.game_aspect = GameAspect::Free;
        // Dock floors split sizes to pixels. Bias the ratio within the requested pixel.
        editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (left + 0.25) / (width - bar), first: tabs("hierarchy", "Hierarchy"),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (rest - WIDTH + 0.25) / rest, first: tabs("game_view", "Game"), second: tabs("inspector", "Inspector") }) };
        editor.state.dock.maximized = None;
        editor.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: editor.gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        Self { editor, output, steps: Vec::new() }
    }

    pub(super) fn open(&mut self, scene: &str) -> VerifyResult {
        let editor = &mut self.editor;
        if editor.state.is_playing { editor.state.exit_play_mode(&mut editor.app); }
        editor.state.close_menus();
        let path = editor.state.project_root.join(scene);
        editor.state.open_scene_document(&path, &mut editor.app)?;
        editor.state.insp_scroll = 0.0;
        editor.controls = Default::default();
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        Ok(())
    }

    pub(super) fn entity(&mut self, id: u64) -> Option<Entity> {
        let world = &mut self.editor.app.world;
        world.query::<Entity>().iter(world).find(|&entity| scene_record_id(world, entity) == Some(id))
    }

    pub(super) fn select(&mut self, id: u64) -> VerifyResult {
        let entity = self.entity(id).ok_or_else(|| format!("no live scene record #{id}"))?;
        let row = format!("EntityRow_{}", entity.to_bits());
        self.click_node(&format!("{row}::lbl"), &row)?;
        require(self.editor.state.inspected_entity() == Some(entity), format!("Hierarchy did not select #{id}"))
    }

    pub(super) fn history(&self) -> History {
        let log = self.editor.app.world.resource::<TransactionLog>();
        History { undo: log.undo_len(), redo: log.redo_len(), dirty: self.editor.state.scene_dirty }
    }

    pub(super) fn snapshot(&mut self) -> SceneAsset { capture_scene_document(&mut self.editor.app.world, "Scrollbar authoring") }

    pub(super) fn step(&mut self, name: &str, data: Value) {
        self.steps.push(json!({"step": name, "data": data, "history": self.history()}));
    }

    pub(super) fn assert_state(&mut self, name: &str, scene: &SceneAsset, history: History) -> VerifyResult {
        let actual = self.history();
        let snapshot = self.snapshot();
        let equal = snapshot == *scene;
        let differing: Vec<_> = snapshot.entities.iter().filter(|record| !scene.entities.contains(record)).map(|record| record.stable_id).collect();
        self.step(name, json!({"scene_equal": equal, "entity_count": snapshot.entities.len(), "differing_ids": differing, "expected_history": history}));
        require(equal && actual == history, format!("{name} expected scene and history {history:?}, got scene_equal={equal}, history={actual:?}, differing IDs {differing:?}"))
    }

    pub(super) fn undo_redo(&mut self, name: &str, before: &SceneAsset, after: &SceneAsset, history: History) -> VerifyResult {
        let committed = History { undo: history.undo + 1, redo: 0, dirty: true };
        require(before != after, format!("{name} produced no author change"))?;
        self.assert_state(name, after, committed)?;
        self.key(KeyCode::KeyZ, true);
        // The creation probe starts with an unsaved New Scene. Other probes open files.
        let dirty = history.dirty || self.editor.state.active_scene_path.is_none();
        self.assert_state(&format!("{name} Undo"), before, History { redo: 1, dirty, ..history })?;
        self.key(KeyCode::KeyY, true);
        self.assert_state(&format!("{name} Redo"), after, committed)
    }

    pub(super) fn key(&mut self, code: KeyCode, ctrl: bool) {
        let editor = &mut self.editor;
        editor.controls.modifiers = if ctrl { ModifiersState::CONTROL } else { ModifiersState::empty() };
        for pressed in [true, false] {
            editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        }
        editor.controls.modifiers = ModifiersState::empty();
        editor.app.tick_edit_only();
    }

    pub(super) fn click(&mut self, id: &str) -> VerifyResult { self.click_node(id, id) }

    fn click_node(&mut self, id: &str, owner: &str) -> VerifyResult {
        let tree = self.editor.tree();
        let bounds = rect(&tree, id)?;
        let at = center(bounds);
        let hit = self.sample(&tree, id, "center", at, bounds);
        require(bounds.width > 0.0 && bounds.height > 0.0 && hit == owner, format!("{id} center {at:?} hit {hit:?}, expected {owner}"))?;
        self.editor.click_position(at);
        Ok(())
    }

    pub(super) fn reveal(&mut self, id: &str) -> Result<UiTree, Box<dyn std::error::Error>> {
        let tree = self.editor.tree();
        let body = rect(&tree, "InspectorBody")?;
        let bounds = rect(&tree, id)?;
        let offset = if bounds.y < body.y { bounds.y - body.y - 4.0 } else { (bottom(bounds) - bottom(body) + 4.0).max(0.0) };
        if offset == 0.0 { return Ok(tree); }
        self.editor.move_cursor(center(body));
        self.editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -offset / 66.0), Some(&tree), &mut self.editor.state, &mut self.editor.app);
        Ok(self.editor.tree())
    }

    pub(super) fn inspector_click(&mut self, id: &str, enabled: bool) -> VerifyResult {
        let tree = self.reveal(id)?;
        let (bounds, visible) = geometry(&tree, id)?;
        let at = center(bounds);
        let hit = self.sample(&tree, id, if enabled { "Inspector center" } else { "read-only center" }, at, bounds);
        let unclipped = coords(bounds).into_iter().zip(coords(visible)).all(|(a, b)| (a - b).abs() <= 0.01);
        require(unclipped && bounds.width > 0.0 && bounds.height > 0.0, format!("{id} center {at:?} was clipped: {bounds:?} vs {visible:?}"))?;
        require(!enabled || hit == id, format!("{id} center {at:?} hit {hit:?}"))?;
        self.editor.click_position(at);
        Ok(())
    }

    pub(super) fn sample(&mut self, tree: &UiTree, control: &str, kind: &str, at: [f32; 2], bounds: UiRect) -> String {
        let raw = tree.hit_test(at[0], at[1]).and_then(|id| tree.get(id)).map(|node| &node.name);
        let hit = hover_name(tree, at[0], at[1]);
        let clip = geometry(tree, control).ok().map(|(_, visible)| coords(visible));
        self.step("UI hit", json!({"kind": kind, "control": control, "point": at, "rect": coords(bounds), "visible_clip": clip, "raw_hit": raw, "hit": hit}));
        hit
    }

    pub(super) fn choice(&mut self, id: &str, match_option: impl Fn(&str, &str) -> bool) -> VerifyResult {
        self.inspector_click(id, true)?;
        require(self.editor.state.open_menu == OpenMenu::CanvasPicker, format!("{id} did not open its picker"))?;
        let tree = self.editor.tree();
        let rows: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } => {
                let row = tree.get(node.parent?)?;
                row.name.contains(id).then_some((row.name.as_str(), text.as_str()))
            }
            _ => None,
        }).collect();
        let candidates: Vec<_> = rows.iter().copied().filter(|&(row, label)| match_option(row, label)).collect();
        let &[(row, label)] = candidates.as_slice() else { return Err(format!("{id} expected one matching choice, visible rows {rows:?}").into()); };
        self.click(row)?;
        self.step("picker choice", json!({"control": id, "row": row, "label": label}));
        require(self.editor.state.open_menu != OpenMenu::CanvasPicker, format!("{id} picker remained open"))
    }

    pub(super) fn capture(&mut self, name: &str) -> VerifyResult {
        let dir = self.editor.state.project_root.join("captures");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(name);
        self.editor.capture(&path)?;
        self.step("offscreen frame", json!({"file": path.strip_prefix(self.output)?, "size": WINDOW}));
        Ok(())
    }
}

pub(super) fn rect(tree: &UiTree, id: &str) -> Result<UiRect, Box<dyn std::error::Error>> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing laid-out control {id}").into())
}

pub(super) fn geometry(tree: &UiTree, id: &str) -> Result<(UiRect, UiRect), Box<dyn std::error::Error>> {
    let (_, node) = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("missing laid-out control {id}"))?;
    let bounds = node.computed_rect;
    let mut visible = bounds;
    let mut parent = node.parent;
    while let Some(node) = parent.and_then(|id| tree.get(id)) {
        if node.style.clip_children {
            let clip = node.computed_rect;
            let x = visible.x.max(clip.x);
            let y = visible.y.max(clip.y);
            visible = UiRect { x, y, width: (right(visible).min(right(clip)) - x).max(0.0), height: (bottom(visible).min(bottom(clip)) - y).max(0.0) };
        }
        parent = node.parent;
    }
    Ok((bounds, visible))
}

pub(super) fn coords(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }
pub(super) fn right(rect: UiRect) -> f32 { rect.x + rect.width }
pub(super) fn bottom(rect: UiRect) -> f32 { rect.y + rect.height }
pub(super) fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
