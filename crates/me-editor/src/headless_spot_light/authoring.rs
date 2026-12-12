//! Verify the real menu, Inspector, snapshot, Play Mode and viewport overlay.

use super::{Editor, Result, STANDARD, fixture, require};
use crate::{
    controls_ctx::{find_named_rect, hover_name, resolve_hit},
    keyboard::EditorKeyInput,
    state::FocusPanel,
    tool_state::frame_debugger_actions::Target,
};
use me_asset::AssetMeta;
use me_base::{Quat, Vec3};
use me_gpu::OffscreenCaptureTarget;
use me_render::{GizmoMode, frame_debugger::{EventSourceSummary, FrameCaptureReport, FrameEventKind}};
use me_scene::{SceneAsset, SceneName, TransactionLog, capture_scene_document, load_scene_bin, load_scene_ron, restore_scene_snapshot, save_scene_bin, save_scene_ron};
use me_ui::{DockNode, DockTab, PaintOutput, SplitAxis, UiRect, UiTree, ViewportSlotRect, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

impl Editor {
    fn snapshot(&mut self) -> SceneAsset { capture_scene_document(&mut self.app.world, "Spot Light QA") }

    fn select(&mut self, name: &str) -> Result {
        let entity = self.app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(e, scene_name)| (scene_name.0 == name).then_some(e)).ok_or_else(|| format!("missing entity {name}"))?;
        self.state.focus_panel = FocusPanel::Hierarchy;
        self.state.select_entity(Some(entity), &self.app);
        Ok(())
    }

    fn layout(&mut self, [width, height]: [u32; 2], inspector: f32) {
        self.size = [width, height];
        let panel = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let inner = width as f32 - 3.0;
        self.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (inner - inspector) / inner,
            first: panel("scene_view"), second: panel("inspector") };
        self.state.dock.maximized = None;
    }

    fn tree(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0] as f32, self.size[1] as f32)
    }

    fn click(&mut self, id: &str) -> Result {
        let tree = self.tree();
        let at = center(rect(&tree, id)?);
        require(hover_name(&tree, at[0], at[1]) == id, format!("{id} does not receive its center hit"))?;
        self.click_at(at);
        Ok(())
    }

    fn click_at(&mut self, [x, y]: [f32; 2]) {
        for edge in [ElementState::Pressed, ElementState::Released] {
            let tree = self.tree();
            self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
            let tree = self.tree();
            self.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        }
        self.app.tick_edit_only();
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
        self.app.tick_edit_only();
    }

    fn hide_menu(&mut self) { self.state.close_menus(); }

    fn inspector_field(&mut self, field: &str) -> Result<(String, UiRect)> {
        let tree = self.tree();
        let id = field_id(&tree, field)?;
        let r = rect(&tree, &id)?;
        let body = rect(&tree, "InspectorBody")?;
        let up = (r.y - body.y - 3.0).min(0.0);
        let down = (r.y + r.height + 3.0 - body.y - body.height).max(0.0);
        self.state.insp_scroll = (self.state.insp_scroll + up + down).max(0.0);
        let tree = self.tree();
        let r = rect(&tree, &id)?;
        let at = center(r);
        require(r.width > 0.0 && r.height > 0.0 && r.x >= body.x - 0.5 && r.x + r.width <= body.x + body.width + 0.5 &&
            r.y >= body.y - 0.5 && r.y + r.height <= body.y + body.height + 0.5 && hover_name(&tree, at[0], at[1]) == id,
            format!("Spot Light {field} is clipped or misses its hit target"))?;
        Ok((id, r))
    }

    fn number(&mut self, field: &str, value: f32) -> Result<f32> {
        let (id, r) = self.inspector_field(field)?;
        let tree = self.tree();
        let kind = &tree.iter().find(|(_, node)| node.name == id).ok_or("Inspector control disappeared")?.1.kind;
        if let WidgetKind::Slider { min, max, .. } = kind {
            let x = r.x + r.width * ((value - min) / (max - min)).clamp(0.0, 1.0);
            self.click_at([x, center(r)[1]]);
            Ok(0.15)
        } else {
            self.click_at(center(r));
            self.key(KeyCode::KeyA, ModifiersState::CONTROL);
            self.controls.handle_ime_commit(&value.to_string(), &mut self.state);
            self.key(KeyCode::Enter, ModifiersState::empty());
            Ok(0.05)
        }
    }

    fn transaction(&mut self, before: &SceneAsset, after: &SceneAsset, depth: usize) -> Result {
        let history = |editor: &Self| {
            let log = editor.app.world.resource::<TransactionLog>();
            (log.undo_len(), log.redo_len())
        };
        require(self.state.scene_dirty && history(self) == (depth + 1, 0) && before != after, "expected one committed authoring transaction")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(self.snapshot() == *before && history(self) == (depth, 1), "Undo failed to restore the complete document")?;
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        let restored = self.snapshot();
        require(restored == *after && history(self) == (depth + 1, 0), format!("Redo failed at depth {depth}: changed records {:?}", restored.entities.iter().filter(|r| !after.entities.contains(r)).map(|r| (&r.name, r.stable_id)).collect::<Vec<_>>()))
    }

    pub(super) fn authoring(&mut self, scene: &Path, output: &Path) -> Result<Value> {
        self.open(scene)?;
        self.layout([1600, 900], 360.0);
        let before = self.snapshot();
        self.click("Menu_GameObject")?;
        let menu = self.tree();
        let at = menu_label(&menu, "Light")?;
        self.controls.handle_cursor_moved(at[0], at[1], Some(&menu), &mut self.state, &mut self.app);
        let at = menu_label(&self.tree(), "Spot Light")?;
        self.click_at(at);
        self.hide_menu();
        let spawned = self.snapshot();
        let entity = spawned.entities.iter().find(|record| record.name.starts_with("SpotLight_")).ok_or("Spot Light menu did not spawn an entity")?;
        let payload = fixture::spot(entity)?.ok_or("Spot Light menu did not attach a SpotLight")?;
        require(spawned.entities.len() == before.entities.len() + 1 && entity.point_light.is_none() && entity.dir_light.is_none()
            && entity.translation[1] == 3.0 && (Quat::from_array(entity.rotation) * Vec3::NEG_Z).distance(Vec3::NEG_Y) < 1e-5
            && [payload.inner_angle_deg, payload.outer_angle_deg] == [30.0, 45.0], "Spot Light menu default type, position, direction or angles changed")?;
        self.transaction(&before, &spawned, 0)?;

        let saved = output.join("project/scenes/Authoring.mscene.ron");
        let binary = output.join("project/scenes/Authoring.mscene.bin");
        // Open a complete, independent fixture before editing so Save validates its revision and identity.
        let source = fs::read(scene)?;
        crate::asset_db::creation::export_new_scene(&saved, "scenes/Authoring.mscene.ron", &source)?;
        let baseline = me_scene::format::encode_scene_bin(&load_scene_ron(&saved)?)?;
        crate::asset_db::creation::export_new_scene(&binary, "scenes/Authoring.mscene.bin", &baseline)?;
        let ron_meta = fs::read(AssetMeta::sidecar_path(&saved))?;
        let bin_meta = fs::read(AssetMeta::sidecar_path(&binary))?;
        self.open(&saved)?;
        self.select("HeroSpot")?;
        let before = self.snapshot();
        let outer_tolerance = self.number("Outer Angle", 18.0)?;
        let outer = self.snapshot();
        let light = fixture::hero(&outer)?;
        require((light.outer_angle_deg - 18.0).abs() <= outer_tolerance && light.inner_angle_deg == light.outer_angle_deg, "decreasing Outer Angle did not push Inner Angle down")?;
        self.transaction(&before, &outer, 0)?;
        let inner_tolerance = self.number("Inner Angle", 74.0)?;
        let inner = self.snapshot();
        let light = fixture::hero(&inner)?;
        require((light.inner_angle_deg - 74.0).abs() <= inner_tolerance && light.inner_angle_deg == light.outer_angle_deg, "increasing Inner Angle did not push Outer Angle up")?;
        self.transaction(&outer, &inner, 1)?;
        let range_tolerance = self.number("Range", 8.0)?;
        let ranged = self.snapshot();
        let expected = fixture::hero(&ranged)?;
        require((expected.range - 8.0).abs() <= range_tolerance && expected.range != light.range, "Inspector Range edit did not commit")?;
        self.transaction(&inner, &ranged, 2)?;

        require(self.state.try_save_current_scene(&mut self.app), format!("Save Authoring failed: {}", self.state.status_message))?;
        require(!self.state.scene_dirty && fs::read(&saved)? != source, "Editor Save did not publish the Inspector edits")?;
        self.open(&saved)?;
        require(!self.state.scene_dirty && fixture::hero(&self.snapshot())? == expected, "Editor save/open changed one or more SpotLight fields")?;
        let reopened = load_scene_ron(&saved)?;
        save_scene_bin(&binary, &reopened)?;
        let cooked = load_scene_bin(&binary)?;
        require(cooked == reopened, "binary save/open changed authored scene fields")?;
        restore_scene_snapshot(&mut self.app.world, &cooked);
        self.app.tick_edit_only();
        require(fixture::hero(&self.snapshot())? == expected && fs::read(AssetMeta::sidecar_path(&saved))? == ron_meta
            && fs::read(AssetMeta::sidecar_path(&binary))? == bin_meta, "RON/BIN reload or save changed SpotLight or .meta bytes")?;

        let mut widths = Vec::new();
        for (size, width) in [([1600, 900], 360.0), ([1024, 720], 264.0), ([880, 640], 200.0)] {
            self.layout(size, width);
            self.select("HeroSpot")?;
            let body = rect(&self.tree(), "InspectorBody")?;
            require((body.width - width).abs() <= 1.1, format!("Inspector width {:.1}, expected {width}", body.width))?;
            for field in ["Inner Angle", "Outer Angle", "Range"] { self.inspector_field(field)?; }
            widths.push([size[0], size[1], body.width.round() as u32]);
        }
        Ok(json!({"transactions": 4, "persisted_fields": 9, "inspector_widths": widths}))
    }

    pub(super) fn play_stop(&mut self, scene: &Path) -> Result<Value> {
        let mut with_script = load_scene_ron(scene)?;
        fixture::record_mut(&mut with_script, "HeroSpot")?.scripts.push(me_script::ScriptSlot {
            slot_id: 1, script_path: "assets/PlayProbe.js".into(), ..Default::default()
        });
        let path = scene.with_file_name("PlayStop.mscene.ron");
        save_scene_ron(&path, &with_script)?;
        self.open(&path)?;
        self.select("HeroSpot")?;
        let baseline = self.snapshot();
        let original = fixture::hero(&baseline)?;
        crate::control_actions::toggle_play(&mut self.state, &mut self.app);
        require(self.state.is_playing, "Editor did not enter Play Mode")?;
        self.state.step_play_frame(&mut self.app);
        let runtime = self.snapshot();
        let changed = fixture::hero(&runtime)?;
        let current_rotation = fixture::record(&runtime, "HeroSpot")?.rotation;
        crate::control_actions::toggle_play(&mut self.state, &mut self.app);
        require(changed.color == [0.25, 0.5, 0.75] && changed.inner_angle_deg == 22.0 && changed.outer_angle_deg == 72.0
            && current_rotation != fixture::record(&baseline, "HeroSpot")?.rotation && changed != original,
            "PlayProbe script did not change SpotLight color, angles and rotation")?;
        require(!self.state.is_playing && !self.state.scene_dirty && self.snapshot() == baseline
            && self.app.world.resource::<TransactionLog>().undo_len() == 0, "Stop failed to restore authoring data or edit history")?;
        Ok(json!({"changed": ["inner_angle_deg", "outer_angle_deg", "color", "rotation"], "restored": true}))
    }

    pub(super) fn trace(&mut self, target: Target) -> Result<FrameCaptureReport> {
        let [width, height] = STANDARD;
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: target.id(), rect: UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 } });
        let (scene, _, game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (extracted, w, h) = (if target == Target::Scene { scene } else { game }).ok_or("viewport unavailable for render trace")?;
        self.state.tools.frame_dbg.target = target;
        self.state.arm_frame_debugger();
        let output = OffscreenCaptureTarget::new(&self.gpu, width, height);
        let overlay = crate::overlay_cfg(&self.app, &self.state);
        self.compositor.render_frame_with_debugger(&[(target.id(), &extracted, w, h)], overlay, &mut self.state, &paint, &output.view, STANDARD);
        let report = self.state.tools.frame_dbg.session.as_ref().and_then(|session| session.shared_report()).cloned()
            .ok_or("viewport did not provide a frame debugger trace")?;
        self.state.close_frame_debugger(None);
        Ok(report)
    }

    pub(super) fn gizmo(&mut self, scene: &Path) -> Result<Value> {
        self.open(scene)?;
        self.state.scene_is_2d = false;
        self.state.rect_tool = false;
        self.state.show_grid = false;
        self.state.show_gizmos = true;
        self.state.gizmo_mode = GizmoMode::View;
        self.select("HeroSpot")?;
        let selected = overlay_lines(&self.trace(Target::Scene)?);
        self.select("LightRig")?;
        let neutral = overlay_lines(&self.trace(Target::Scene)?);
        require(selected >= neutral + 104, format!("Scene did not encode the SpotLight cone ring and its four rays ({selected} vertices)"))?;
        self.select("HeroSpot")?;
        let game = self.game(STANDARD)?;
        self.state.game_show_gizmos = true;
        let game_lines = overlay_lines(&self.trace(Target::Game)?);
        require(game_lines == 0 && self.game(STANDARD)? == game, format!("SpotLight gizmo leaked into Game ({game_lines} vertices)"))?;
        self.state.game_show_gizmos = false;
        Ok(json!({"scene_selected_line_vertices": selected, "scene_plain_line_vertices": neutral, "game_line_vertices": game_lines}))
    }
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> { find_named_rect(tree, id).ok_or_else(|| format!("missing UI node {id}").into()) }

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn menu_label(tree: &UiTree, label: &str) -> Result<[f32; 2]> {
    let (node_id, node) = tree.iter().find(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == label))
        .ok_or_else(|| format!("missing menu item {label}"))?;
    let at = center(node.computed_rect);
    let (owner, _) = resolve_hit(tree, node_id).ok_or("menu label has no hit owner")?;
    require(hover_name(tree, at[0], at[1]) == owner, format!("menu item {label} does not receive pointer"))?;
    Ok(at)
}

fn field_id(tree: &UiTree, label: &str) -> Result<String> {
    let key = label.replace(' ', "").to_ascii_lowercase();
    tree.iter().find(|(_, node)| {
        let id = node.name.to_ascii_lowercase();
        !node.name.contains("::") && id.contains("spot") && id.replace('_', "").contains(&key)
            && matches!(node.kind, WidgetKind::TextInput { .. } | WidgetKind::Slider { .. })
    }).map(|(_, node)| node.name.clone()).ok_or_else(|| format!("missing editable Spot Light {label} field").into())
}

fn overlay_lines(report: &FrameCaptureReport) -> u32 {
    report.events.iter().filter_map(|event| match (&event.source, event.kind) {
        (EventSourceSummary::FullscreenOrClear { label }, FrameEventKind::Draw { vertices: (start, end), .. }) if label == "gizmo lines" => Some(end - start),
        _ => None,
    }).sum()
}
