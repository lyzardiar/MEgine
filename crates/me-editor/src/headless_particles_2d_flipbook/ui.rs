//! Real Editor input replay for the Inspector and independent Scene preview.

use super::*;
use crate::{controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput, particle_preview::Playback};
use me_ui::{DockNode, DockTab, SplitAxis, UiNodeId, UiTree, WidgetKind};
use std::time::{Duration, Instant};
use winit::{dpi::PhysicalPosition, event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

type Gate = fn(&mut Editor, &Path) -> Result;
pub(super) const GATES: [(&str, Gate); 6] = [
    ("UE-PF-01 drop, fill, reorder and Ctrl+Z", fill_and_reorder),
    ("UE-PF-02 empty table and Solid", empty),
    ("UE-PF-03 delete and clamp", delete_and_clamp),
    ("UE-PF-04 invalid draft, repair and Esc", repair),
    ("UE-PF-05 Prefab Revert and Play/Stop", prefab_and_play),
    ("UE-PF-06 200 px Inspector geometry and hit targets", narrow),
];

const FOLD: &str = "Particle2DFoldFlipbook";
const DROP: &str = "Particle2DFlipbookDropZone";
const FILL: &str = "Particle2DFlipbookFillSelected";
const ADD: &str = "Particle2DFlipbookAddFrame";
const EMPTY: &str = "Particle2DFlipbookAddEmpty";
const CLEAR: &str = "Particle2DFlipbookClearAll";
const START: &str = "Cycle1_Emitter";

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn tabs(id: &str) -> Box<DockNode> { Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, false)], active: 0 }) }

fn descendant(tree: &UiTree, mut id: UiNodeId, ancestor: &str) -> bool {
    while let Some(parent) = tree.get(id).and_then(|node| node.parent) {
        let Some(node) = tree.get(parent) else { return false; };
        if node.name == ancestor { return true; }
        id = parent;
    }
    false
}

impl Editor {
    pub(super) fn layout(&mut self, inspector: f32) {
        self.state.show_activity_bar = false;
        self.state.dock.maximized = None;
        self.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: 1.0 - inspector / (self.ui_size[0] - 3.0),
            first: Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.75, first: tabs("scene_view"), second: tabs("project") }),
            second: tabs("inspector") };
    }

    fn tree(&mut self) -> UiTree {
        let [w, h] = self.ui_size;
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, w, h)
    }

    fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
        find_named_rect(tree, id).ok_or_else(|| format!("missing or clipped UI control {id}").into())
    }

    fn reveal(&mut self, id: &str) -> Result<[f32; 2]> {
        let mut tree = self.tree();
        let (node_id, node) = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("missing control {id}"))?;
        if descendant(&tree, node_id, "InspectorBody") {
            let body = Self::rect(&tree, "InspectorBody")?;
            let [x, y] = center(body);
            let rect = node.computed_rect;
            let delta = if rect.y < body.y { rect.y - body.y - 4.0 } else { (rect.y + rect.height + 4.0 - body.y - body.height).max(0.0) };
            if delta.abs() > 0.0 {
                self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
                self.input.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -f64::from(delta) * 40.0 / 66.0)), Some(&tree), &mut self.state, &mut self.app);
                tree = self.tree();
            }
        }
        Ok(center(Self::rect(&tree, id)?))
    }

    fn move_to(&mut self, [x, y]: [f32; 2]) {
        let tree = self.tree();
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
    }

    fn pointer(&mut self, edge: ElementState) {
        let tree = self.tree();
        self.input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        self.state.flush_game_input(&mut self.app);
    }

    fn clickable(&mut self, id: &str) -> Result<[f32; 2]> {
        let [x, y] = self.reveal(id)?;
        let hit = hover_name(&self.tree(), x, y);
        require(hit == id, format!("{id} is obstructed by {hit}"))?;
        Ok([x, y])
    }

    fn click(&mut self, id: &str) -> Result {
        let at = self.clickable(id)?;
        self.move_to(at);
        self.pointer(ElementState::Pressed);
        self.pointer(ElementState::Released);
        Ok(())
    }

    fn drag(&mut self, from: &str, to: &str) -> Result {
        let end = self.clickable(to)?;
        let start = self.clickable(from)?;
        self.move_to(start);
        self.pointer(ElementState::Pressed);
        self.move_to(end);
        self.pointer(ElementState::Released);
        Ok(())
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState, text: Option<&str>) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: if pressed { text } else { None } },
                &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn undo(&mut self) { self.key(KeyCode::KeyZ, ModifiersState::CONTROL, None); }

    fn project_item(&mut self, relative: &str) -> Result<String> {
        let path = self.state.project_root.join(relative);
        self.state.open_folder(path.parent().ok_or("project item has no parent")?.to_owned());
        let index = self.state.project_items().iter().position(|entry| entry.path == path).ok_or_else(|| format!("missing Project item {relative}"))?;
        Ok(format!("ProjItem_{index}"))
    }

    fn particle_fold(&mut self) -> Result {
        if !has(&self.tree(), FOLD) { self.click("Particle2DFoldComponent")?; }
        if !has(&self.tree(), "Particle2DFlipbookEnabled") { self.click(FOLD)?; }
        require(has(&self.tree(), "Particle2DFlipbookEnabled"), "Flipbook fold did not expand")
    }

    fn open_inspector(&mut self, fixture: &str, entity: &str) -> Result {
        self.open(&scene(fixture))?;
        self.select(entity)?;
        self.particle_fold()
    }

    pub(super) fn seek(&mut self, frame: u64) -> Result {
        let now = Instant::now();
        particle_preview::sync(&mut self.state, &mut self.app, now);
        self.click("ParticlePreviewFrame")?;
        let text = frame.to_string();
        let key = match frame { 0 => KeyCode::Digit0, 1 => KeyCode::Digit1, 2 => KeyCode::Digit2, 3 => KeyCode::Digit3, 4 => KeyCode::Digit4, _ => return Err("unsupported fixture seek".into()) };
        self.key(key, ModifiersState::empty(), Some(&text));
        self.key(KeyCode::Enter, ModifiersState::empty(), None);
        for _ in 0..8 { particle_preview::sync(&mut self.state, &mut self.app, now); }
        require(self.state.particle_preview.frame() == frame && self.state.particle_preview.playback() == Playback::Paused, format!("preview seek did not reach Paused · F{frame}"))
    }

    pub(super) fn preview_snapshot(&mut self) -> Result<(u64, Option<u32>, Vec<(u64, Option<u8>)>, RgbaImage)> {
        let [w, h] = SIZE;
        let target = OffscreenCaptureTarget::new(&self.gpu, w, h);
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: 0, rect: SLOT });
        let (scene, _, _) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (scene, w, h) = scene.ok_or("missing Scene preview")?;
        let overlay = crate::overlay_cfg(&self.app, &self.state);
        self.compositor.render_frame(&[(0, &scene, w, h)], overlay, false, &paint, &target.view, SIZE);
        let quads = particle_preview::scene_quads(&self.state, &self.app, 0).map_or(Vec::new(), |draw| {
            draw.quads.iter().map(|quad| (quad.ordinal, quad.frame_index)).collect()
        });
        let preview = &self.state.particle_preview;
        let pixels = RgbaImage::from_raw(w, h, target.readback_rgba8(&self.gpu)?).ok_or("invalid preview readback size")?;
        Ok((preview.frame(), preview.seed(), quads, pixels))
    }

    pub(super) fn preview_replay(&mut self) -> Result {
        let path = scene("LifetimeLoop");
        self.open(&path)?;
        self.select("Cycle2Loop_Emitter")?;
        let now = Instant::now();
        particle_preview::sync(&mut self.state, &mut self.app, now);
        self.click("ParticlePreviewPlay")?;
        particle_preview::sync(&mut self.state, &mut self.app, now);
        particle_preview::sync(&mut self.state, &mut self.app, now + Duration::from_millis(51));
        self.click("ParticlePreviewPlay")?;
        let f3 = self.preview_snapshot()?;
        require(f3.0 == 3 && f3.1 == Some(7) && f3.2 == [(0, Some(2))] && self.state.particle_preview.playback() == Playback::Paused, "Pause did not freeze F3")?;
        self.click("ParticlePreviewDetails")?;
        require(has(&self.tree(), "ParticlePreview::Frames"), "expanded Details did not expose the painter-order readout")?;
        particle_preview::sync(&mut self.state, &mut self.app, now + Duration::from_secs(1));
        require(self.preview_snapshot()? == f3, "paused redraw changed F3")?;
        self.click("ParticlePreviewStep")?;
        let f4 = self.preview_snapshot()?;
        require(f4.0 == 4 && f4.1 == f3.1 && f4.2 == [(0, Some(3))] && f4.3 != f3.3, "Step did not advance to F4")?;
        self.seek(1)?;
        require(self.preview_snapshot()?.2 == [(0, Some(0))], "seek F1 did not restore frame zero sprite")?;
        self.seek(4)?;
        require(self.preview_snapshot()? == f4, "F4 → F1 → F4 changed seed, frame indices or pixels")?;
        self.click("ParticlePreviewRestart")?;
        let restart = self.preview_snapshot()?;
        require(restart.0 == 0 && restart.1 == f4.1 && restart.2.is_empty(), "Restart did not preserve seed at F0")?;
        self.seek(4)?;
        require(self.preview_snapshot()? == f4, "Restart replay changed F4")?;
        self.save_reopen(&path, false)?;
        self.select("Cycle2Loop_Emitter")?;
        self.seek(4)?;
        require(self.preview_snapshot()? == f4, "save/reopen changed F4")?;
        Ok(())
    }

    pub(super) fn legacy_toggle(&mut self) -> Result {
        self.select("MainEmitter")?;
        self.particle_fold()?;
        let original = self.config()?;
        self.click("Particle2DFlipbookEnabled")?;
        let enabled = self.config()?;
        require(enabled.flipbook.enabled && enabled.flipbook.frames.is_empty() && outer(&enabled) == outer(&original), "enabling legacy Flipbook changed single Sprite fields")?;
        self.click("Particle2DFlipbookEnabled")?;
        require(self.config()? == original, "disabling legacy Flipbook did not restore the author component")
    }

    pub(super) fn fallback_ui(&mut self) -> Result {
        self.select("Cycle2Loop_Emitter")?;
        self.seek(3)?;
        self.preview_snapshot()?;
        self.particle_fold()?;
        let tree = self.tree();
        require(has(&tree, "Particle2D::note-flipbookFallback") && has(&tree, "Particle2DFlipbookOpenAtlas"), "missing-page fallback does not expose its recovery control")
    }

    fn play_pixel(&mut self, frame: u64, at: [u32; 2], color: [u8; 4], tolerance: u8) -> Result {
        self.state.enter_play_mode(&mut self.app);
        for _ in 0..frame { self.state.step_play_frame(&mut self.app); }
        let result = self.game(frame).and_then(|(image, _)| pixel(&image, at, color, tolerance));
        self.state.exit_play_mode(&mut self.app);
        result
    }

    pub(super) fn missing_rebind(&mut self) -> Result {
        self.select("MissingSlice_Emitter")?;
        self.particle_fold()?;
        let before = self.config()?;
        let history = self.history();
        self.click("Particle2DFlipbookRebind_1")?;
        let tree = self.tree();
        let yellow = labeled_action(&tree, "FlipbookStrip.png / Yellow #4", "CanvasPick_").ok_or("missing Yellow slice picker item")?;
        self.click(&yellow)?;
        let repaired = self.config()?;
        require(repaired.flipbook.frames[1].sprite_slice_id == 4 && self.history().0 == history.0 + 1, "Rebind did not replace slot #1 in one transaction")?;
        self.play_pixel(2, [80, 90], [255, 255, 0, 255], 0)?;
        self.undo();
        require(self.config()? == before, "Ctrl+Z did not restore the exact broken reference")?;
        self.play_pixel(2, [80, 90], [237, 0, 237, 255], 1)
    }
}

fn has(tree: &UiTree, name: &str) -> bool { tree.iter().any(|(_, node)| node.name == name) }

fn labeled_action(tree: &UiTree, text: &str, prefix: &str) -> Option<String> {
    tree.iter().filter(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: label, .. } if label.contains(text)))
        .map(|(_, node)| center(node.computed_rect))
        .map(|[x, y]| hover_name(tree, x, y)).find(|id| id.starts_with(prefix))
}

fn ids(config: &ParticleSystem2D) -> Vec<u32> { config.flipbook.frames.iter().map(|frame| frame.sprite_slice_id).collect() }
fn outer(config: &ParticleSystem2D) -> (Option<me_base::AssetGuid>, &str, u32) { (config.sprite_guid, config.sprite_path.as_str(), config.sprite_slice_id) }

fn fill_and_reorder(editor: &mut Editor, _: &Path) -> Result {
    editor.open_inspector("EmptyTable", "EmptyTable_Emitter")?;
    let before = editor.config()?;
    let history = editor.history().0;
    let item = editor.project_item(STRIP)?;
    editor.drag(&item, DROP)?;
    let dropped = editor.config()?;
    require(dropped.flipbook.enabled && ids(&dropped) == [1, 2, 3, 4] && outer(&before) == outer(&dropped)
        && editor.history().0 == history + 1, "drop did not create four ascending slices in one transaction")?;
    editor.undo();
    require(editor.config()? == before, "Ctrl+Z did not restore the pre-drop component")?;
    editor.click(&item)?;
    editor.click(FILL)?;
    require(editor.config()? == dropped && editor.history().0 == history + 1, "Fill Selected Slices differs from whole-asset drop")?;
    editor.click("Particle2DFlipbookDown_0")?;
    require(ids(&editor.config()?) == [2, 1, 3, 4] && editor.history().0 == history + 2, "Down did not swap adjacent slots in one transaction")?;
    editor.play_pixel(1, [80, 90], [0, 255, 0, 255], 0)?;
    editor.undo();
    require(editor.config()? == dropped, "Ctrl+Z did not undo the frame order")?;
    editor.play_pixel(1, [80, 90], [255, 0, 0, 255], 0)
}

fn empty(editor: &mut Editor, _: &Path) -> Result {
    editor.open_inspector("LifetimeLoop", START)?;
    let before = editor.config()?;
    editor.click(CLEAR)?;
    let cleared = editor.config()?;
    let tree = editor.tree();
    require(cleared.flipbook.enabled && cleared.flipbook.frames.is_empty() && outer(&before) == outer(&cleared)
        && ["Particle2DFlipbookEmptyBanner", FILL, ADD, "Particle2DFlipbookDisableBtn"].iter().all(|id| has(&tree, id)), "empty-table fallback or its three recovery routes are missing")?;
    editor.play_pixel(1, [80, 90], [255, 255, 0, 255], 0)?;
    editor.click(EMPTY)?;
    let solid = editor.config()?;
    require(solid.flipbook.frames.len() == 1 && solid.flipbook.frames[0].is_empty() && outer(&before) == outer(&solid), "Add Solid Slot rewrote the outer sprite or failed")?;
    let tree = editor.tree();
    require(!has(&tree, "Particle2DFlipbookEmptyBanner") && !has(&tree, "Particle2DFlipbookMissingCard")
        && tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("None (Solid Quad)"))), "Solid slot is missing its neutral label")?;
    editor.play_pixel(1, [80, 90], [255, 255, 255, 255], 0)?;
    editor.click("Particle2DFlipbookEnabled")?;
    let disabled = editor.config()?;
    require(!disabled.flipbook.enabled && disabled.flipbook.frames == solid.flipbook.frames && outer(&disabled) == outer(&before), "disabling rewrote the frame table or outer Sprite")?;
    editor.play_pixel(1, [80, 90], [255, 255, 0, 255], 0)
}

fn delete_and_clamp(editor: &mut Editor, _: &Path) -> Result {
    editor.open_inspector("ClampStart", START)?;
    let before = editor.config()?;
    let history = editor.history().0;
    require(before.flipbook.start_phase == me_vfx::FlipbookStartPhase2D::FixedFrame(3), "fixture does not start at frame 3")?;
    editor.click("Particle2DFlipbookDelete_3")?;
    let after = editor.config()?;
    require(ids(&after) == [1, 2, 3] && after.flipbook.start_phase == me_vfx::FlipbookStartPhase2D::FixedFrame(2)
        && after.validate().is_ok() && editor.history().0 == history + 1, "delete did not clamp start phase in the same transaction")?;
    editor.undo();
    require(editor.config()? == before && editor.history().0 == history, "undo did not restore both the frame and start phase")
}

fn repair(editor: &mut Editor, _: &Path) -> Result {
    editor.open(&scene("InvalidParameters"))?;
    editor.select("Invalid_Emitter")?;
    let invalid = editor.config()?;
    let history = editor.history().0;
    require(invalid.validate().is_err(), "damaged author data was discarded or implicitly repaired")?;
    editor.play_pixel(1, [80, 90], [0, 0, 0, 255], 0)?;
    editor.click("Particle2DRepair")?;
    editor.particle_fold()?;
    let field = "Particle2DField_flipbook.mode.cycles";
    editor.click(field)?;
    editor.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    editor.key(KeyCode::Digit1, ModifiersState::empty(), Some("1"));
    editor.key(KeyCode::Enter, ModifiersState::empty(), None);
    require(editor.config()? == invalid && editor.history().0 == history, "draft editing committed before Apply Repair")?;
    editor.click("Particle2DRepairApply")?;
    let repaired = editor.config()?;
    require(repaired.validate().is_ok() && editor.history().0 == history + 1, "Apply Repair did not commit one valid replacement")?;
    let [x, y] = editor.clickable(field)?;
    editor.move_to([x, y]);
    editor.pointer(ElementState::Pressed);
    editor.move_to([x + 30.0, y]);
    editor.key(KeyCode::Escape, ModifiersState::empty(), None);
    editor.pointer(ElementState::Released);
    require(editor.config()? == repaired && editor.history().0 == history + 1, "Esc left a numeric scrub mutation or transaction")?;
    editor.play_pixel(1, [80, 90], [255, 0, 0, 255], 0)
}

fn prefab_and_play(editor: &mut Editor, _: &Path) -> Result {
    editor.open_inspector("LifetimeLoop", START)?;
    editor.seek(3)?;
    let preview = editor.preview_snapshot()?;
    let dirty = editor.state.scene_dirty;
    let history = editor.history();
    let original = editor.config()?;
    editor.click("PlayButton")?;
    require(editor.state.is_playing && editor.state.particle_preview.playback() == Playback::Suspended, "toolbar Play did not suspend preview")?;
    editor.click("PlayButton")?;
    require(!editor.state.is_playing && editor.preview_snapshot()? == preview && editor.state.scene_dirty == dirty
        && editor.history() == history && editor.config()? == original, "toolbar Stop did not restore the paused author session")?;

    editor.state.save_selected_as_prefab(&mut editor.app);
    let prefab = editor.state.assets_root.join("Prefabs").join(format!("{START}.prefab.ron"));
    require(prefab.is_file(), "Prefab fixture was not saved")?;
    editor.state.open_asset(&prefab, &mut editor.app, None);
    editor.particle_fold()?;
    require(editor.config()? == original, "Prefab instance differs before editing")?;
    editor.click("Particle2DFlipbookDown_0")?;
    require(outer(&editor.config()?) == outer(&original), "Prefab flipbook edit changed outer sprite")?;
    let overrides = crate::particle_prefab::PICKER;
    editor.click(overrides)?;
    let tree = editor.tree();
    let (_, stripe) = tree.iter().find(|(_, node)| node.name == "Particle2DFoldFlipbook::override").ok_or("missing Prefab override stripe")?;
    require((stripe.computed_rect.width - 3.0).abs() < 0.1 && stripe.style.corner_radius == 0.0, "override stripe is not a 3 px square-corner mark")?;
    let keys = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if text.starts_with("particle_system_2d.") => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>();
    require(keys == ["particle_system_2d.flipbook"], format!("incorrect Prefab overrides: {keys:?}"))?;
    let revert = labeled_action(&tree, "Revert", "CanvasPick_Particle2DPrefab").ok_or("missing Prefab Revert control")?;
    let before_revert = editor.history().0;
    editor.click(&revert)?;
    require(editor.config()? == original && editor.history().0 == before_revert + 1, "Prefab Revert did not restore the frame table in one transaction")?;
    editor.click("Particle2DFlipbookDown_0")?;
    let edited = editor.config()?;
    editor.click(overrides)?;
    let apply = labeled_action(&editor.tree(), "Apply", "CanvasPick_Particle2DPrefab").ok_or("missing Prefab Apply control")?;
    editor.click(&apply)?;
    let saved: me_scene::PrefabAsset = ron::from_str(&fs::read_to_string(&prefab)?)?;
    require(saved.entities[0].particle_system_2d.as_ref() == Some(&edited), "Prefab Apply did not write the edited frame table")

}

fn narrow(editor: &mut Editor, broken_project: &Path) -> Result {
    *editor = Editor::new(broken_project, editor.gpu.clone())?;
    editor.ui_size = [880.0, 640.0];
    editor.layout(200.0);
    editor.open_inspector("NarrowPages", START)?;
    let tree = editor.tree();
    let body = Editor::rect(&tree, "InspectorBody")?;
    require((body.width - 200.0).abs() <= 0.1 && (Editor::rect(&tree, DROP)?.width - 184.0).abs() <= 0.1, "incorrect 200 px Inspector or 184 px inner width")?;
    let (_, frame) = tree.iter().find(|(_, node)| node.name == "Particle2DFlipbookFrame_0").ok_or("missing first frame picker")?;
    let (_, up) = tree.iter().find(|(_, node)| node.name == "Particle2DFlipbookDown_0").ok_or("missing first Down action")?;
    require((frame.computed_rect.width - 124.0).abs() <= 0.1 && up.computed_rect.y >= frame.computed_rect.y + frame.computed_rect.height
        && (up.computed_rect.width - 22.0).abs() <= 0.1 && (up.computed_rect.height - 20.0).abs() <= 0.1, "frame card did not use 124 px picker and second-line 22 × 20 px actions")?;
    let mut details = (0usize, 0usize);
    for (id, node) in tree.iter().filter(|(_, node)| node.name.starts_with("Particle2DFlipbook")) {
        let r = node.computed_rect;
        if r.width == 0.0 || !descendant(&tree, id, "InspectorBody") { continue; }
        require(r.x >= body.x - 0.1 && r.x + r.width <= body.x + body.width + 0.1, format!("{} overflows Inspector", node.name))?;
        if matches!(node.kind, WidgetKind::Label { .. }) && node.parent.and_then(|parent| tree.get(parent)).is_some_and(|parent| matches!(parent.kind, WidgetKind::Button { .. })) {
            require(node.name.contains("::"), format!("{} does not bubble to its button", node.name))?;
            details.0 += 1;
        }
        if (r.height <= 4.0 && node.style.fill_color[3] > 0.0) || node.name.to_ascii_lowercase().contains("thumb") {
            require(node.style.corner_radius == 0.0, format!("{} has a nonzero corner radius", node.name))?;
            details.1 += 1;
        }
    }
    require(details.0 > 0 && details.1 > 0, "no decorative labels or thumbnail/line geometry were exercised")?;
    for id in [DROP, FILL, ADD, EMPTY, CLEAR, "Particle2DFlipbookFrame_0", "Particle2DFlipbookDown_0",
        "Particle2DFlipbookRebind_1", "Particle2DFlipbookLocateBroken_1", "Particle2DFlipbookSetEmpty_1", "Particle2DFlipbookDelete_3"] { editor.clickable(id)?; }
    let history = editor.history();
    editor.click("Particle2DFlipbookPageNext")?;
    require(has(&editor.tree(), "Particle2DFlipbookFrame_8") && !has(&editor.tree(), "Particle2DFlipbookFrame_0"), "page 2 did not show only the ninth slot")?;
    editor.clickable("Particle2DFlipbookDelete_8")?;
    editor.click("Particle2DFlipbookPagePrev")?;
    require(has(&editor.tree(), "Particle2DFlipbookFrame_0") && !editor.state.scene_dirty && editor.history() == history, "pagination changed author data or history")
}
