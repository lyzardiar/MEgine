mod author;
mod workspace_replay;

use super::{Editor, Result, require};
use crate::{controls::EditorInputController, controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput, particle_preview::{self, Playback}, theme_ext::pk};
use me_gpu::OffscreenCaptureTarget;
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, WidgetKind, paint::{PaintOutput, ViewportSlotRect}};
use me_vfx::{ParticleRuntime3D, ParticleSystem3D};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};
pub(super) use author::{authoring, verify_cooked_authoring};
pub(super) use workspace_replay::replay_workspace;

const ROOT: &str = "ParticlePreview";
const PLAY: &str = "ParticlePreviewPlay";
const STEP: &str = "ParticlePreviewStep";
const RESTART: &str = "ParticlePreviewRestart";
const STOP: &str = "ParticlePreviewStop";
const TRACK: &str = "ParticlePreviewTimeline";
const FRAME: &str = "ParticlePreviewFrame";
const DETAILS: &str = "ParticlePreviewDetails";

struct Driver<'a> {
    editor: &'a mut Editor,
    input: EditorInputController,
    width: f32,
    height: f32,
    now: Instant,
}

impl<'a> Driver<'a> {
    fn new(editor: &'a mut Editor) -> Self {
        let mut driver = Self { editor, input: EditorInputController::default(), width: 1200.0, height: 960.0, now: Instant::now() };
        driver.dock(820.0, 960.0, true);
        driver
    }

    fn dock(&mut self, primary: f32, height: f32, scene_first: bool) {
        self.height = height;
        let tabs = |id, name| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, name, true)], active: 0 });
        let scene = tabs("scene_view", "Scene");
        let inspector = tabs("inspector", "Inspector");
        let (first, second) = if scene_first { (scene, inspector) } else { (inspector, scene) };
        let e = &mut self.editor.state;
        e.dock.maximized = None;
        e.show_activity_bar = false;
        let span = self.width - crate::dock_host::DOCK_SPLIT_PX;
        e.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (primary + 0.25) / span, first, second };
    }

    fn open_main(&mut self) -> Result {
        self.editor.open("FixedStep")?;
        self.editor.select("MainCount")?;
        self.sync(0);
        Ok(())
    }

    fn tree(&mut self) -> UiTree {
        crate::workspace::layout_published_workspace(&mut self.editor.app, &self.editor.state, self.width, self.height)
    }

    fn sync(&mut self, millis: u64) {
        self.now += Duration::from_millis(millis);
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, self.now);
    }

    fn move_to(&mut self, tree: &UiTree, [x, y]: [f32; 2]) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.editor.state, &mut self.editor.app);
    }

    fn button(&mut self, tree: &UiTree, edge: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.editor.state, &mut self.editor.app, None);
    }

    fn click_at(&mut self, tree: &UiTree, at: [f32; 2]) {
        self.move_to(tree, at);
        self.button(tree, ElementState::Pressed);
        self.button(tree, ElementState::Released);
    }

    fn click(&mut self, id: &str) -> Result {
        let tree = self.tree();
        self.click_at(&tree, hit(&tree, id)?.1);
        Ok(())
    }

    fn wheel(&mut self, tree: &UiTree, at: [f32; 2], lines: f32) {
        self.move_to(tree, at);
        self.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(tree), &mut self.editor.state, &mut self.editor.app);
    }

    fn key(&mut self, key: KeyCode, modifiers: ModifiersState, text: Option<&str>) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(key), pressed, repeat: false, text: text.filter(|_| pressed) },
                &mut self.editor.state, &mut self.editor.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn press(&mut self, key: KeyCode) { self.key(key, ModifiersState::empty(), None); }

    fn request(&mut self, frame: u32) -> Result {
        self.click(FRAME)?;
        self.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
        self.key(KeyCode::Digit0, ModifiersState::empty(), Some(&format!("F{frame}")));
        self.press(KeyCode::Enter);
        Ok(())
    }

    fn check_mode(&self, mode: Playback, frame: u64) -> Result {
        let p = &self.editor.state.particle_preview;
        require((p.playback(), p.frame()) == (mode, frame), format!("preview {:?} F{}, expected {mode:?} F{frame}", p.playback(), p.frame()))
    }

    fn labels(tree: &UiTree, prefix: &str) -> Vec<String> {
        tree.iter().filter(|(_, node)| node.name.starts_with(prefix)).filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } => Some(text.clone()),
            _ => None,
        }).collect()
    }

    fn snapshot(&mut self, mode: Playback, frame: u64, counts: (u64, u64)) -> Result<Value> {
        self.check_mode(mode, frame)?;
        let tree = self.tree();
        let labels = Self::labels(&tree, "ParticlePreview::");
        let text = labels.join(" ");
        require(text.contains(&format!("Alive {}", counts.0)) && text.contains(&format!("Dropped {}", counts.1)),
            format!("F{frame} preview labels do not show Alive {} / Dropped {}: {text}", counts.0, counts.1))?;
        Ok(json!({"frame": frame, "playback": format!("{mode:?}"), "alive": counts.0, "dropped_capacity": counts.1, "labels": labels}))
    }

    fn scene_ordinals(&self, expected: &[u64]) -> Result<Vec<u64>> {
        let e = &self.editor;
        let simulation = particle_preview::scene_simulation_3d(&e.state, &e.app, 0).ok_or("Scene has no published 3D preview")?;
        let actual: Vec<_> = simulation.emitters().flat_map(|emitter| emitter.particles().map(|particle| particle.ordinal)).collect();
        require(actual == expected, format!("Scene preview ordinals {actual:?}, expected {expected:?}"))?;
        Ok(actual)
    }

    fn scene_image(&mut self) -> Result<image::RgbaImage> {
        let e = &mut self.editor;
        let size = e.contract.dimensions;
        let target = OffscreenCaptureTarget::try_new(&e.gpu, size[0], size[1])?;
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: 0, rect: e.slot() });
        let (scene, _, _) = e.compositor.prepare_views(&mut e.app, &mut e.state, &paint);
        let (scene, w, h) = scene.ok_or("Scene viewport unavailable")?;
        e.compositor.render_frame(&[(0, &scene, w, h)], crate::overlay_cfg(&e.app, &e.state), false, &paint, &target.view, size);
        image::RgbaImage::from_raw(size[0], size[1], target.readback_rgba8(&e.gpu)?).ok_or_else(|| "invalid Scene readback size".into())
    }
}

fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing control {id}").into())
}

fn hit(tree: &UiTree, id: &str) -> Result<(UiRect, [f32; 2])> {
    let area = rect(tree, id)?;
    let at = center(area);
    let hit = hover_name(tree, at[0], at[1]);
    require(hit == id, format!("{id} center hit {hit:?}"))?;
    Ok((area, at))
}

fn bounds(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }

pub(super) fn playback(editor: &mut Editor, rows: &mut Vec<Value>) -> Result {
    let mut d = Driver::new(editor);
    d.open_main()?;
    d.check_mode(Playback::Ready, 0)?;
    d.click(STEP)?;
    rows.push(d.snapshot(Playback::Paused, 1, (2, 0))?);
    d.click(PLAY)?;
    d.check_mode(Playback::Playing, 1)?;
    d.sync(0);
    d.sync(17);
    d.click(PLAY)?;
    let paused = d.scene_image()?;
    d.sync(100);
    rows.push(d.snapshot(Playback::Paused, 2, (2, 1))?);
    require(paused == d.scene_image()?, "Pause changed Scene pixels")?;
    d.click(STEP)?;
    rows.push(d.snapshot(Playback::Paused, 3, (2, 2))?);
    d.request(2)?;
    d.sync(0);
    rows.push(d.snapshot(Playback::Paused, 2, (2, 1))?);
    d.click(RESTART)?;
    rows.push(d.snapshot(Playback::Paused, 0, (0, 0))?);
    d.click(PLAY)?;
    d.sync(0);
    d.sync(17);
    d.check_mode(Playback::Playing, 1)?;
    d.click(RESTART)?;
    rows.push(d.snapshot(Playback::Playing, 0, (0, 0))?);
    d.click(STOP)?;
    rows.push(d.snapshot(Playback::Ready, 0, (0, 0))?);
    Ok(())
}

pub(super) fn scrub(editor: &mut Editor, rows: &mut Vec<Value>) -> Result {
    let mut d = Driver::new(editor);
    d.open_main()?;
    let entity = d.editor.state.selected.ok_or("no Scrub fixture selected")?;
    // Separate the F2 and F4 pixels while keeping the fixture's fixed-step counts and ordinals.
    d.editor.app.world.get_mut::<ParticleSystem3D>(entity).ok_or("missing Scrub fixture emitter")?.start_speed = [12.0; 2];
    d.sync(0);
    d.request(2)?;
    d.sync(0);
    rows.push(d.snapshot(Playback::Paused, 2, (2, 1))?);
    d.scene_ordinals(&[0, 1])?;
    let f2 = d.scene_image()?;
    d.request(18000)?;
    d.sync(0);
    rows.push(d.snapshot(Playback::Seeking(18000), 2, (2, 1))?);
    d.scene_ordinals(&[0, 1])?;
    require(d.scene_image()? == f2, "pending Scrub changed the published F2 image")?;
    d.request(4)?;
    d.sync(0);
    rows.push(d.snapshot(Playback::Paused, 4, (1, 2))?);
    d.scene_ordinals(&[4])?;
    let f4 = d.scene_image()?;
    require(f4 != f2, "F4 did not replace the F2 Scene draw")?;
    for _ in 0..100 { d.sync(0); }
    d.check_mode(Playback::Paused, 4)?;
    for (frame, expected, counts, ordinals) in [(2, &f2, (2, 1), &[0, 1][..]), (4, &f4, (1, 2), &[4][..])] {
        d.request(frame)?;
        d.sync(0);
        let snapshot = d.snapshot(Playback::Paused, frame.into(), counts)?;
        let ordinals = d.scene_ordinals(ordinals)?;
        require(&d.scene_image()? == expected, format!("repeat F{frame} changed pixels"))?;
        let path = format!("scene-preview-f{frame}.png");
        expected.save(d.editor.output.join(&path))?;
        rows.push(json!({"repeat": snapshot, "ordinals": ordinals, "path": path, "rgba_blake3": blake3::hash(expected.as_raw()).to_hex().to_string()}));
    }
    let tree = d.tree();
    let (track, at) = hit(&tree, TRACK)?;
    let selected = d.editor.state.selected;
    let camera_distance = d.editor.state.cam_distance;
    d.move_to(&tree, at);
    d.button(&tree, ElementState::Pressed);
    d.move_to(&tree, [track.x + track.width + 70.0, track.y]);
    d.check_mode(Playback::Seeking(18000), 4)?;
    d.press(KeyCode::Escape);
    d.button(&tree, ElementState::Released);
    require(d.editor.state.selected == selected && d.editor.state.cam_distance == camera_distance, "captured drag changed selection or camera")?;
    d.check_mode(Playback::Paused, 4)?;
    d.request(18000)?;
    d.sync(0);
    d.input.handle_window_focus_lost(&mut d.editor.state, &mut d.editor.app);
    for _ in 0..100 { d.sync(0); }
    d.check_mode(Playback::Paused, 4)?;
    d.request(18000)?;
    d.sync(0);
    d.click_inspector("Particle3DField_seed")?;
    for _ in 0..100 { d.sync(0); }
    d.check_mode(Playback::Paused, 4)?;
    d.press(KeyCode::Escape);
    d.request(18000)?;
    d.sync(0);
    d.edit(&[("seed", "8")], KeyCode::Enter)?;
    for _ in 0..100 { d.sync(0); }
    d.check_mode(Playback::Ready, 0)?;
    d.undo();
    d.sync(0);
    d.check_mode(Playback::Ready, 0)?;
    d.request(18000)?;
    d.sync(0);
    d.editor.select("LoopRemainder")?;
    for _ in 0..100 { d.sync(0); }
    d.check_mode(Playback::Ready, 0)?;
    rows.push(json!({"right_drag_endpoint": 18000, "drag_escape_restored": 4, "window_blur_restored": 4, "inspector_blur_restored": 4, "author_reset": 0, "undo_reset": 0, "selection_reset": 0}));
    Ok(())
}

pub(super) fn layout(editor: &mut Editor, rows: &mut Vec<Value>) -> Result {
    let mut d = Driver::new(editor);
    d.open_main()?;
    let entity = d.editor.state.selected.ok_or("no layout fixture selected")?;
    d.editor.app.world.get_mut::<me_scene::SceneName>(entity).ok_or("missing fixture name")?.0 = "MainCount · World Space Billboard With A Long Entity Name".into();
    d.editor.app.world.get_mut::<ParticleSystem3D>(entity).ok_or("missing layout fixture emitter")?.sprite_path = "assets/textures/MissingQuadrants.png".into();
    d.sync(0);
    d.click(STEP)?;
    d.click(STEP)?;
    d.request(18000)?;
    d.sync(0);
    d.scene_image()?;
    let mut errors = Vec::new();
    for (width, height) in [(300.0, 960.0), (299.0, 960.0), (260.0, 960.0), (259.0, 960.0), (200.0, 960.0), (380.0, 350.0)] {
        for (scene, panel) in [(true, "scene"), (false, "inspector")] {
            d.dock(width, height, scene);
            let result = if scene { scene_layout(&mut d, width, height) } else { inspector_layout(&mut d, width, height) };
            match result {
                Ok(row) => rows.push(row),
                Err(err) => {
                    errors.push(format!("{panel} {width}x{height}: {err}"));
                    rows.push(json!({"panel": panel, "requested_width": width, "height": height, "error": err.to_string()}));
                }
            }
        }
    }
    d.dock(380.0, 960.0, true);
    d.click(FRAME)?;
    d.press(KeyCode::Escape);
    let order = [DETAILS, "ParticlePreviewLocateBudget", "ParticlePreviewLocateTexture", PLAY, STEP, RESTART, STOP, TRACK, FRAME];
    for (shift, expected) in [(false, order.to_vec()), (true, order.into_iter().rev().cycle().skip(1).take(order.len()).collect())] {
        let mut sequence = Vec::new();
        for id in expected {
            d.key(KeyCode::Tab, if shift { ModifiersState::SHIFT } else { ModifiersState::empty() }, None);
            let tree = d.tree();
            let focus = tree.iter().find_map(|(_, node)| (node.name.starts_with(ROOT) && !node.name.contains("::") && node.style.border_color == pk::PINK).then_some(node.name.as_str()));
            require(focus == Some(id), format!("Tab shift={shift}: {focus:?}, expected {id}"))?;
            sequence.push(id);
        }
        rows.push(json!({"shift": shift, "focus_order": sequence}));
    }
    require(errors.is_empty(), errors.join("; "))
}

fn scene_layout(d: &mut Driver, width: f32, height: f32) -> Result<Value> {
    let tree = d.tree();
    let pane = rect(&tree, "ScenePane")?;
    let panel = rect(&tree, ROOT)?;
    let text = Driver::labels(&tree, "ParticlePreview::").join(" ");
    require(text.contains("F18000") && text.contains("Max Alive reached") && text.contains("Sprite reference unavailable"), format!("missing full step or diagnostics: {text}"))?;
    let [play, step, restart, stop] = [PLAY, STEP, RESTART, STOP].map(|id| rect(&tree, id));
    let (play, step, restart, stop) = (play?, step?, restart?, stop?);
    require(play.y == step.y && restart.y == stop.y && (play.y < stop.y) == (width <= 259.0), "Scene action rows do not match the width")?;
    let mut controls = Vec::new();
    for id in [STOP, TRACK, FRAME, DETAILS] {
        let (r, at) = hit(&tree, id)?;
        require(r.width >= 20.0 && r.height >= 20.0 && panel.contains(at[0], at[1]), format!("invalid {id} rect {r:?}"))?;
        controls.push(json!({"name": id, "rect": bounds(r), "center": at, "hit": id}));
    }
    let content = rect(&tree, "ParticlePreview::Content").ok();
    let selected = d.editor.state.selected;
    let camera_distance = d.editor.state.cam_distance;
    let at = [panel.x + 3.0, panel.y + 3.0];
    d.click_at(&tree, at);
    d.wheel(&tree, at, -8.0);
    require(d.editor.state.selected == selected && d.editor.state.cam_distance == camera_distance, "Scene strip leaked pointer input")?;
    let scrolled = rect(&d.tree(), "ParticlePreview::Content").ok();
    if let (Some(content), Some(scrolled)) = (content, scrolled) {
        if content.height > panel.height + 1.0 { require(scrolled.y < content.y, "overflowing strip did not scroll")?; }
        d.wheel(&tree, at, 8.0);
    }
    Ok(json!({"panel": "scene", "requested_width": width, "height": height, "rect": bounds(pane), "controls": controls,
        "content_before": content.map(bounds), "content_after_wheel": scrolled.map(bounds), "labels": text}))
}

fn inspector_layout(d: &mut Driver, width: f32, height: f32) -> Result<Value> {
    let tree = d.tree();
    let inspector = rect(&tree, "InspectorBody")?;
    for field in ["direction", "gravity"] {
        let label = rect(&tree, &format!("{field}::label"))?;
        let first = rect(&tree, &format!("Particle3DField_{field}[0]"))?;
        if width < 260.0 { require(label.y + label.height <= first.y, format!("{field} label overlaps compact XYZ row"))?; }
        if width >= 320.0 { require(label.x + label.width <= first.x, format!("{field} label overlaps inline XYZ row"))?; }
        let mut end = inspector.x;
        for axis in 0..3 {
            let cell = rect(&tree, &format!("Particle3DField_{field}[{axis}]"))?;
            require(cell.y == first.y && cell.x >= end && cell.width >= 54.0, format!("{field}[{axis}] invalid XYZ cell {cell:?}"))?;
            end = cell.x + cell.width;
        }
    }
    let mut fields = Vec::new();
    for id in author::LAYOUT_FIELDS {
        d.reveal(id)?;
        let (r, at) = hit(&d.tree(), id)?;
        require(r.width >= 20.0 && r.height >= 20.0 && r.x >= inspector.x && r.x + r.width <= inspector.x + inspector.width + 1.0, format!("invalid Inspector field {id} {r:?}"))?;
        fields.push(json!({"name": id, "rect": bounds(r), "center": at, "hit": id}));
    }
    let history = d.editor.history();
    let mut groups = Vec::new();
    for (group, controls) in [
        ("Particle3DFoldMesh", &["Particle3DMesh", "Particle3DRenderMesh"][..]),
        ("Particle3DFoldStretch", &["Particle3DField_stretch"]),
        ("Particle3DFoldFlipbook", &["Particle3DFlipbookEnabled", "Particle3DFlipbookMode", "Particle3DFlipbookAdd"]),
        ("Particle3DFoldCollision", &["Particle3DCollisionEnabled", "Particle3DField_collision.restitution"]),
    ] {
        let marker = controls[0];
        let initially_open = rect(&d.tree(), marker).is_ok();
        if initially_open { d.click_inspector(group)?; }
        let check = (|| -> Result<Value> {
            require(rect(&d.tree(), marker).is_err(), format!("{group} did not collapse"))?;
            let header_y = center(rect(&d.tree(), group)?)[1];
            d.reveal(group)?;
            let tree = d.tree();
            let (header, at) = hit(&tree, group)?;
            d.click_at(&tree, at);
            let mut fields = Vec::new();
            for &id in controls {
                let before_y = center(rect(&d.tree(), id)?)[1];
                d.reveal(id)?;
                let tree = d.tree();
                let (r, at) = hit(&tree, id)?;
                require(r.width >= 20.0 && r.height >= 20.0 && r.x >= inspector.x && r.x + r.width <= inspector.x + inspector.width + 1.0,
                    format!("invalid Inspector module field {id} {r:?}"))?;
                d.move_to(&tree, at);
                fields.push(json!({"name": id, "rect": bounds(r), "center": at, "hit": id, "wheel_offset_y": at[1] - before_y}));
            }
            Ok(json!({"name": group, "header": bounds(header), "header_wheel_offset_y": at[1] - header_y, "fields": fields}))
        })();
        if rect(&d.tree(), marker).is_ok() != initially_open { d.click_inspector(group)?; }
        groups.push(check?);
        require(rect(&d.tree(), marker).is_ok() == initially_open, format!("{group} did not return to its initial fold state"))?;
    }
    require(d.editor.history() == history, "Inspector module layout changed author history")?;
    Ok(json!({"panel": "inspector", "requested_width": width, "height": height, "rect": bounds(inspector), "fields": fields, "module_groups": groups}))
}

pub(super) fn isolation(editor: &mut Editor, rows: &mut Vec<Value>) -> Result {
    let mut d = Driver::new(editor);
    d.open_main()?;
    let slot = d.editor.slot();
    let before = d.editor.compositor.capture_game(&mut d.editor.app, &mut d.editor.state, slot)?;
    let empty_scene = d.scene_image()?;
    let history = d.editor.history();
    let check_edit_game = |editor: &mut Editor, action: &str| -> Result {
        require(editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)? == before, format!("Edit Game changed after Scene {action}"))?;
        require(!editor.app.world.contains_resource::<ParticleRuntime3D>() && editor.history() == history,
            format!("Scene {action} created a Game runtime or changed author history"))
    };
    d.click(PLAY)?;
    d.sync(0);
    d.sync(17);
    check_edit_game(d.editor, "Play")?;
    d.click(PLAY)?;
    d.click(STEP)?;
    check_edit_game(d.editor, "Step")?;
    d.request(4)?;
    d.sync(0);
    rows.push(d.snapshot(Playback::Paused, 4, (1, 2))?);
    require(d.scene_image()? != empty_scene, "Scene preview did not render a live particle")?;
    check_edit_game(d.editor, "Scrub")?;
    d.click("PlayButton")?;
    require(d.editor.state.is_playing, "global Play did not start")?;
    d.check_mode(Playback::Suspended, 0)?;
    require(particle_preview::scene_simulation_3d(&d.editor.state, &d.editor.app, 0).is_none(), "Scene published particles during global Play")?;
    d.click("StepButton")?;
    let simulation = d.editor.app.world.get_resource::<ParticleRuntime3D>().ok_or("global Play did not create a 3D particle runtime")?.simulation();
    require(simulation.fixed_step() == 1 && simulation.emitters().map(|row| row.stats.alive).sum::<usize>() == 2, "global Play did not run its own F1 pool")?;
    d.click("PlayButton")?;
    require(!d.editor.state.is_playing, "global Stop did not end Play")?;
    d.sync(0);
    d.check_mode(Playback::Ready, 0)?;
    check_edit_game(d.editor, "global Play/Stop")?;
    rows.push(json!({"edit_game_unchanged": true, "global_game_frame": 1, "global_game_alive": 2, "stop_frame": 0}));
    d.dock(680.0, 1050.0, false);
    d.click_inspector("OpenAddCompBtn")?;
    let tree = d.tree();
    if rect(&tree, "InspAddParticle2D").is_err() { d.click("MenuSub_comp-effects")?; }
    d.click("InspAddParticle2D")?;
    d.sync(0);
    let dual_history = d.editor.history();
    for (id, is_3d) in [(None, false), (Some(author::PREVIEW_3D), true), (Some(author::PREVIEW_2D), false)] {
        if let Some(id) = id { d.click_inspector(author::PREVIEW)?; d.click(id)?; }
        d.sync(0);
        d.check_mode(Playback::Ready, 0)?;
        let tree = d.tree();
        let count = tree.iter().filter(|(_, node)| node.name == ROOT).count();
        require(count == 1 && rect(&tree, STOP).is_ok() == is_3d, "dual selection did not replace the preview controls")?;
        d.click(STEP)?;
        let has_2d_preview = d.editor.state.particle_preview.sampled_emitter(d.editor.state.selected.ok_or("dual target not selected")?).is_some();
        let has_3d_preview = particle_preview::scene_simulation_3d(&d.editor.state, &d.editor.app, 0).is_some();
        require(d.editor.state.particle_preview.frame() == 1 && has_2d_preview != is_3d && has_3d_preview == is_3d && d.editor.history() == dual_history,
            "dual selection did not advance the chosen pool without author edits")?;
        rows.push(json!({"dimension": if is_3d { "3D" } else { "2D" }, "bars": count, "reset_frame": 0, "step_frame": 1, "history": dual_history}));
    }
    Ok(())
}
