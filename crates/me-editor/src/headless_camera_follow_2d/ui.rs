use super::*;
use me_base::{Vec3, Vec4};
use me_render::{Camera3D, CameraProjection};
use me_scene::{SceneAsset, capture_scene_document};
use me_ui::{UiStyle, WidgetKind};

impl Editor {
    fn snapshot(&mut self) -> SceneAsset { capture_scene_document(&mut self.app.world, "Camera Follow Verification") }

    fn history(&self) -> (Vec<(u64, String)>, Vec<(u64, String)>) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_labels(), log.redo_labels())
    }

    fn undo(&mut self) { self.key(KeyCode::KeyZ, ModifiersState::CONTROL); }
    fn redo(&mut self) { self.key(KeyCode::KeyY, ModifiersState::CONTROL); }

    fn label(&mut self, text: &str) -> Result<[f32; 2]> {
        let tree = self.tree();
        let (_, node) = tree.iter().find(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: label, .. } if label == text))
            .ok_or_else(|| format!("missing label {text:?}"))?;
        Ok(center(node.computed_rect))
    }

    fn has_text(&mut self, expected: &str) -> bool {
        self.tree().iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(expected)))
    }

    fn fold(&mut self, toggle: &str, child: &str) -> Result {
        if rect(&self.tree(), child).is_err() { self.click(toggle)?; }
        Ok(())
    }

    fn scene_screen(&mut self, [x, y]: [f32; 2]) -> Result<[f32; 2]> {
        let tree = self.tree();
        let view = tree.iter().find(|(_, node)| matches!(node.kind, WidgetKind::ViewportSlot { view_id: 0, .. }))
            .map(|(_, node)| node.computed_rect).ok_or("missing Scene viewport")?;
        let camera = self.state.build_scene_camera(view.width / view.height);
        let ndc = camera.proj * camera.view * Vec4::new(x, y, 0.0, 1.0);
        require(ndc.w.is_finite() && ndc.w != 0.0, "invalid Scene projection")?;
        Ok([view.x + view.width * (0.5 + 0.5 * ndc.x / ndc.w), view.y + view.height * (0.5 - 0.5 * ndc.y / ndc.w)])
    }

    pub(super) fn scene_2d(&mut self, distance: f32) {
        self.state.scene_is_2d = true;
        self.state.scene_is_iso = false;
        self.state.show_gizmos = true;
        self.state.snap_enabled = false;
        self.state.cam_distance = distance;
        self.state.cam_target = Vec3::ZERO;
    }

    fn press_at(&mut self, at: [f32; 2], modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        self.move_cursor(at);
        self.button(ElementState::Pressed);
    }

    fn release_drag(&mut self) {
        self.button(ElementState::Released);
        self.controls.modifiers = ModifiersState::empty();
        self.app.tick_edit_only();
    }

    pub(super) fn creation_and_admission(&mut self) -> Result {
        self.open("Case01_DeadZoneDamping")?;
        let before = self.snapshot();
        self.click("Menu_GameObject")?;
        let at = center(rect(&self.tree(), "MenuSub_go-camera")?);
        self.move_cursor(at);
        self.click("CreateCameraFollow2DBtn")?;
        let entity = self.state.selected.ok_or("preset did not select its camera")?;
        require(self.app.world.get::<Camera3D>(entity).is_some_and(|cam| cam.projection == CameraProjection::Orthographic)
            && self.follow(entity)? == CameraFollow2D::default() && self.state.scene_is_2d && self.state.show_gizmos
            && self.history().0.len() == 1, "preset did not create and select a 2D follow camera in one transaction")?;
        let after = self.snapshot();
        self.undo();
        require(self.snapshot() == before, "preset Undo left changes")?;
        self.redo();
        require(self.snapshot() == after, "preset Redo changed authored data")?;

        let sprite = self.select("Target_A")?;
        self.click("OpenAddCompBtn")?;
        self.click("MenuSub_comp-render-2d")?;
        let at = self.label("Requires a Camera component")?;
        let history = self.history();
        require(rect(&self.tree(), "Add2D_CameraFollow").is_err(), "non-camera Add Component exposes an enabled target")?;
        self.click_at(at);
        require(self.app.world.get::<CameraFollow2D>(sprite).is_none() && self.history() == history, "Add Component mounted on a Sprite without Camera")?;

        self.open("Case05_LegacyPerspective")?;
        self.scene_2d(16.0);
        let camera = self.camera()?;
        require(self.has_text("2D Follow Inactive (Perspective)"), "missing perspective status in Scene")?;
        self.click("CamFollow2DSwitchOrthoBtn")?;
        require(self.app.world.get::<Camera3D>(camera).is_some_and(|cam| cam.projection == CameraProjection::Orthographic), "switch-to-orthographic control did not set projection")?;
        require(has_guides(&self.tree()), "parallel projection did not restore Scene guides")?;
        self.click("CompMenu_Camera")?;
        let history = self.history();
        require(self.has_text("Cannot remove Camera while Camera Follow 2D depends on it"), "missing camera dependency diagnostic")?;
        if let Ok(at) = self.label("Remove Component") { self.click_at(at); }
        require(self.app.world.get::<Camera3D>(camera).is_some() && self.history() == history, "camera removal bypassed follow component admission")?;
        self.key(KeyCode::Escape, ModifiersState::empty());
        self.undo();
        require(self.app.world.get::<Camera3D>(camera).is_some_and(|cam| cam.projection == CameraProjection::Perspective), "switch projection Undo failed")
    }

    pub(super) fn handles_and_align(&mut self) -> Result {
        self.open("Case01_DeadZoneDamping")?;
        self.scene_2d(10.0);
        let cam = self.camera()?;
        self.number("CamFollow2DDeadZoneW", "0")?;
        self.number("CamFollow2DDeadZoneH", "0")?;
        let [x, y] = self.scene_screen([0.0, 0.0])?;
        self.press_at([x + 12.0, y], ModifiersState::empty());
        self.move_cursor([x + 54.0, y]);
        self.release_drag();
        require(self.follow(cam)?.dead_zone[0] > 0.0 && self.follow(cam)?.dead_zone[1] == 0.0, "12 px ear did not expand zero-width dead zone")?;

        self.open("Case01_DeadZoneDamping")?;
        self.scene_2d(10.0);
        let cam = self.camera()?;
        self.number("CamFollow2DOffsetX", "1")?;
        self.number("CamFollow2DOffsetY", "0.5")?;
        let before = self.follow(cam)?;
        let history = self.history();
        let dirty = self.state.scene_dirty;
        let hit = self.scene_screen([1.0, 0.5])?;
        let end = self.scene_screen([2.0, 0.8])?;
        for lost_focus in [false, true] {
            self.press_at(hit, ModifiersState::SHIFT);
            self.move_cursor(end);
            if lost_focus {
                self.controls.handle_window_focus_lost(&mut self.state, &mut self.app);
            } else {
                self.key(KeyCode::Escape, ModifiersState::SHIFT);
            }
            self.release_drag();
            require(self.follow(cam)? == before && self.history() == history && self.state.scene_dirty == dirty, "cancelled drag left data, history or dirtiness")?;
        }
        self.press_at(hit, ModifiersState::SHIFT);
        self.move_cursor(end);
        self.release_drag();
        let after = self.follow(cam)?;
        require((after.offset[0] - 2.0).abs() <= 0.02 && after.offset[1] == before.offset[1] && after.dead_zone == before.dead_zone
            && self.history().0.len() == history.0.len() + 1, "overlapping corner won over Offset or Shift changed both axes")?;
        let corner = self.scene_screen([1.0, 0.5])?;
        let end = self.scene_screen([1.5, 0.75])?;
        let history = self.history();
        self.press_at(corner, ModifiersState::empty());
        self.move_cursor(end);
        self.release_drag();
        let edited = self.follow(cam)?;
        require(edited.dead_zone.into_iter().zip([3.0, 1.5]).all(|(a, b)| (a - b).abs() <= 0.02)
            && self.history().0.len() == history.0.len() + 1
            && self.app.world.resource::<TransactionLog>().last_undo_label() == Some("Adjust Camera Follow 2D"), "corner release failed to commit one follow transaction")?;
        self.undo();
        require(self.follow(cam)? == after, "corner Undo lost previous settings")?;
        self.redo();
        require(self.follow(cam)? == edited, "corner Redo lost dragged settings")?;

        self.open("Case06_EditorLifecycle")?;
        let cam = self.camera()?;
        let position = self.transform_bits(cam)?;
        self.number("CamFollow2DOffsetX", "1")?;
        self.number("CamFollow2DOffsetY", "-0.5")?;
        require(self.transform_bits(cam)? == position, "Edit offset changed camera transform")?;
        let history = self.history();
        self.click("CamFollow2DAlignNowBtn")?;
        let aligned = self.app.world.get::<LocalTransform>(cam).ok_or("missing aligned camera")?.translation;
        require(aligned == [1.0, -0.5, 10.0] && self.history().0.len() == history.0.len() + 1, "Align Now did not preserve Z and commit once")?;
        self.undo();
        require(self.transform_bits(cam)? == position, "Align Now Undo failed")
    }

    pub(super) fn bounds_ui(&mut self) -> Result {
        self.open("Case02_BoundsClampAndCenter")?;
        self.scene_2d(30.0);
        let cam = self.camera()?;
        self.fold("Fold_CamFollow2DBounds", "CamFollow2DBoundsMinX")?;
        require(self.has_text("Center Locked Y") && self.has_text("Small Bounds (Y)"), "small Y bounds have no lock label or summary")?;
        let before = self.follow(cam)?;
        let start = self.scene_screen([12.0, 3.0])?;
        let end = self.scene_screen([10.0, 2.0])?;
        self.press_at(start, ModifiersState::ALT);
        self.move_cursor(end);
        self.release_drag();
        let after = self.follow(cam)?;
        require(after.bounds_min.into_iter().zip(after.bounds_max).zip([4.0, 2.0]).all(|((min, max), sum)| (min + max - sum).abs() <= 0.02)
            && after.bounds_max != before.bounds_max, "Alt drag failed to preserve boundary midpoint")?;
        self.undo();
        self.number("CamFollow2DBoundsMinX", "13")?;
        let inverted = self.follow(cam)?;
        require(inverted.bounds_min[0] > inverted.bounds_max[0], "inverted bound was not authorable for normalization")?;
        let history = self.history();
        self.click("CamFollow2DNormalizeBoundsBtn")?;
        let normalized = self.follow(cam)?;
        require(normalized.bounds_min[0] == inverted.bounds_max[0] && normalized.bounds_max[0] == inverted.bounds_min[0]
            && self.history().0.len() == history.0.len() + 1, "Normalize Bounds did not exchange limits in a single transaction")
    }

    pub(super) fn mapped_damping(&mut self) -> Result {
        self.open("Case01_DeadZoneDamping")?;
        let cam = self.camera()?;
        self.number("CamFollow2DDampingX", "0")?;
        require(self.follow(cam)?.damping[0] == 0.0 && self.has_text("Instant Lock"), "Damping did not expose instant-lock mode")?;
        self.undo();
        require(self.follow(cam)?.damping == [0.10, 0.10], "Damping Undo lost fixture values")
    }

    pub(super) fn mapped_switch(&mut self) -> Result {
        self.open("Case03_SwitchSmooth")?;
        let cam = self.camera()?;
        self.fold("Fold_CamFollow2DTransitions", "CamFollow2DModeSnap")?;
        self.click("CamFollow2DModeSnap")?;
        require(self.follow(cam)?.on_target_changed == me_base::FollowTransitionMode::Snap, "Snap segment did not commit")?;
        self.click("CamFollow2DModeSmooth")?;
        require(self.follow(cam)?.on_target_changed == me_base::FollowTransitionMode::Smooth, "Smooth segment did not commit")
    }

    pub(super) fn target_picker_and_undo(&mut self) -> Result {
        self.open("Case04_TargetLifecycle")?;
        let cam = self.camera()?;
        let before = self.follow(cam)?;
        let history = self.history();
        for invalid in ["#1", "#5"] {
            self.click("CamFollow2DTargetPickBtn")?;
            self.click("CamFollowTargetSearchInput")?;
            self.key(KeyCode::KeyA, ModifiersState::CONTROL);
            self.text(invalid);
            require(self.has_text("Self / Child of Camera"), format!("{invalid} was not marked forbidden"))?;
            let at = self.label("Self / Child of Camera")?;
            self.click_at(at);
            require(self.follow(cam)? == before && self.history() == history, "forbidden picker row changed binding")?;
            self.key(KeyCode::Escape, ModifiersState::empty());
        }
        let target = self.entity("Target_A")?;
        self.click("CamFollow2DPingBtn")?;
        require(self.state.selected == Some(cam) && self.state.script_ui.hierarchy_flash.is_some_and(|(entity, _)| entity == target),
            "Locate did not highlight the target while keeping the camera selected")?;
        self.controls.modifiers = ModifiersState::ALT;
        self.click("CamFollow2DPingBtn")?;
        self.controls.modifiers = ModifiersState::empty();
        require(self.state.selected == Some(target), "Alt+Locate did not select the target")?;
        self.key(KeyCode::Delete, ModifiersState::empty());
        self.camera()?;
        require(self.follow(cam)?.target == RuntimeEntityBinding::Missing(2) && self.has_text("!Follow"), "delete did not show Missing and hierarchy warning")?;
        rect(&self.tree(), "CamFollow2DRebindBtn")?;
        self.undo();
        let restored = self.entity("Target_A")?;
        require(self.follow(cam)?.target == (RuntimeEntityBinding::Entity { entity: restored, stable_id: 2 }), "Undo did not rebind the restored stable ID")
    }

    pub(super) fn guides_are_scene_only(&mut self) -> Result {
        self.open("Case02_BoundsClampAndCenter")?;
        self.scene_2d(30.0);
        self.camera()?;
        require(has_guides(&self.tree()), "selected Scene camera did not emit guide strokes")?;
        self.state.open_dock_panel("game_view", "Game", &["scene_view"]);
        if !self.state.game_show_gizmos { self.click("GameGizmosBtn")?; }
        require(self.state.game_show_gizmos && !has_guides(&self.tree()), "Game generated follow strokes with Gizmos enabled")?;
        let before = self.render_game_slot([320, 180])?;
        self.number("CamFollow2DOffsetX", "2")?;
        require(before == self.render_game_slot([320, 180])?, "author guide edit leaked into the Game viewport with Gizmos enabled")
    }

    pub(super) fn render_game_slot(&mut self, size: [u32; 2]) -> Result<Vec<u8>> {
        let mut tree = UiTree::new();
        let view = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: String::new() },
            UiStyle { width: Some(size[0] as f32), height: Some(size[1] as f32), ..Default::default() });
        tree.set_root(view);
        tree.compute_layout(size[0] as f32, size[1] as f32);
        let paint = self.compositor.collect_ui_paint(&tree);
        let (_, _, game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (scene, w, h) = game.ok_or("unavailable Game viewport")?;
        let target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]);
        self.compositor.render_frame(&[(2, &scene, w, h)], crate::overlay_cfg(&self.app, &self.state), self.state.game_show_gizmos, &paint, &target.view, size);
        Ok(target.readback_rgba8(&self.gpu)?)
    }

    pub(super) fn lifecycle(&mut self) -> Result {
        self.open("Case06_EditorLifecycle")?;
        self.scene_2d(10.0);
        let cam = self.camera()?;
        let mut follow = self.follow(cam)?;
        let original = follow.clone();
        follow.damping = [0.10, 0.10];
        let before_pose = self.transform_bits(cam)?;
        self.state.commit_tx(&mut self.app, TransactionBatch {
            label: "Set both damping axes".into(), ops: vec![SceneOp::UpdateCameraFollow2D { entity_bits: cam.to_bits(), follow: follow.clone() }],
        }).ok_or("could not prepare authored damping transaction")?;
        let before = self.snapshot();
        let authored_words = settings_bits(follow.clone());
        let history = self.history();
        let dirty = self.state.scene_dirty;
        require(history.0.len() == 1 && history.1.is_empty() && self.transform_bits(cam)? == before_pose, "edit fixture did not start with one authoring transaction")?;
        self.click("PlayButton")?;
        require(self.state.is_playing && self.app.world.get::<LocalTransform>(cam).unwrap().translation == [0.0, 0.0, 10.0], "Play did not snap in F0")?;
        self.click("PauseButton")?;
        require(self.state.is_paused, "Pause button failed")?;
        let paused = self.sample(SIZES[0])?;
        let image = self.game(SIZES[0])?;
        for _ in 0..5 {
            self.app.tick_edit_only();
            require(self.sample(SIZES[0])? == paused, "Pause drifted during an edit-only tick")?;
        }
        require(self.game(SIZES[0])? == image, "Pause changed Game pixels")?;
        for step in 1..=15 {
            self.click("StepButton")?;
            let sample = self.sample(SIZES[0])?;
            require(sample["frame"] == step && self.state.is_paused, format!("Step advanced incorrectly at {step}"))?;
            let checkpoints = match step { 1..=10 => Some(0.0), 11 => Some(0.01535183), 15 => Some(0.18824410), _ => None };
            if let Some(expected) = checkpoints {
                require((sample["center"][0].as_f64().ok_or("missing center")? - expected).abs() <= 1e-5, format!("Step {step} did not match specification"))?;
            }
        }
        self.layout([1600, 900], 360.0);
        let at = self.scene_screen([1.5, 0.0])?;
        let end = self.scene_screen([3.0, 0.0])?;
        self.press_at(at, ModifiersState::empty());
        self.move_cursor(end);
        self.release_drag();
        require(self.follow(cam)? == follow, "Play allowed a Scene authoring drag")?;
        self.camera()?;
        self.number("CamFollow2DOffsetX", "2")?;
        require(self.follow(cam)?.offset[0] == 2.0, "runtime offset preview did not update")?;
        self.click("PlayButton")?;
        let restored = self.camera()?;
        require(!self.state.is_playing && self.snapshot() == before && self.transform_bits(restored)? == before_pose
            && settings_bits(self.follow(restored)?) == authored_words
            && self.history() == history && self.state.scene_dirty == dirty, "Stop did not restore authored state and transaction identities")?;
        self.undo();
        require(self.follow(restored)?.damping.map(f32::to_bits) == original.damping.map(f32::to_bits), "post-Stop Undo failed to rebind camera")?;
        self.redo();
        require(self.follow(restored)?.damping.map(f32::to_bits) == follow.damping.map(f32::to_bits), "post-Stop Redo changed damping bits")
    }

    pub(super) fn polygon_authoring(&mut self) -> Result {
        use crate::inspector_camera_follow_2d::{actions, polygon};
        use me_render::CameraFollowBoundsShape::{ConvexPolygon, Rectangle};
        const SHAPE: &str = "CamFollow2DPolygonShape";
        const POLYGON: &str = "CamFollow2DPolygonShapeConvex";
        const RECTANGLE: &str = "CamFollow2DPolygonShapeRectangle";
        const APPLY: &str = "CamFollow2DPolygonApply";
        const CANCEL: &str = "CamFollow2DPolygonCancel";
        const ENABLED: &str = "CamFollow2DBoundsEnabled";
        const FROM_VIEW: &str = "CamFollow2DPolygonSetView";
        const EDIT_SCENE: &str = "CamFollow2DPolygonEditScene";
        const LOCATE: &str = "CamFollow2DPolygonLocate";
        const X: &str = "CamFollow2DPolygonVertex:0:X";
        let disabled = |tree: &UiTree, id: &str| tree.iter().any(|(_, node)| node.name == id && matches!(node.kind, WidgetKind::Panel));
        let focused = |editor: &Editor, id: &str| editor.state.focused_input == crate::state::FocusedInput::InspectorCanvas
            && editor.state.numeric_field.as_deref() == Some(id);

        self.open("CPC06-rectangle")?;
        let camera = self.camera()?;
        self.app.world.get_mut::<CameraFollow2D>(camera).unwrap().bounds_enabled = false;
        let initial = self.follow(camera)?;
        self.app.world.get_mut::<LocalTransform>(camera).unwrap().rotation = me_base::Quat::from_rotation_z(std::f32::consts::FRAC_PI_4).to_array();
        self.fold("Fold_CamFollow2DBounds", SHAPE)?;
        let game = self.render_game_slot([320, 160])?;
        let frame = polygon::presentation(&self.app, camera).frame.ok_or("rotated Game frame missing")?;
        let expected = polygon::corners(frame).ok_or("rotated Game corners missing")?;
        require(expected.iter().zip([[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]).all(|(point, [x, y])| {
            let actual = frame.position + frame.right * (6.0 * x) + frame.up * (3.0 * y);
            me_base::Vec2::from_array(*point).distance(actual.truncate()) <= 1e-5
        }), "Rotated Game viewport corners differ from the output basis")?;
        let before = self.history();
        self.click(SHAPE)?;
        self.click(POLYGON)?;
        self.click(FROM_VIEW)?;
        require(self.follow(camera)? == initial && self.history() == before && self.render_game_slot([320, 160])? == game,
            "Set From Current View modified committed Game playback")?;
        self.click(CANCEL)?;
        require(self.follow(camera)? == initial && self.history() == before && !self.state.scene_dirty, "Cancel changed authored state")?;
        self.click(SHAPE)?;
        self.click(POLYGON)?;
        crate::game_input::sync_game_view(&mut self.app, &self.state, UiRect::default());
        require(disabled(&self.tree(), FROM_VIEW), "Zero-size Game target allowed Set From Current View")?;
        self.render_game_slot([320, 160])?;
        self.click(FROM_VIEW)?;
        self.click(APPLY)?;
        let applied = self.follow(camera)?;
        require(applied.bounds_shape == ConvexPolygon && applied.bounds_enabled && applied.bounds_vertices == expected
            && applied.bounds_min == initial.bounds_min && applied.bounds_max == initial.bounds_max && self.history().0.len() == before.0.len() + 1,
            "Apply did not commit the rotated Game corners and preserve the Rectangle")?;
        self.undo();
        require(self.follow(camera)? == initial, "Undo did not restore the complete bounds configuration")?;
        self.redo();
        require(self.follow(camera)? == applied, "Redo did not restore the complete polygon configuration")?;
        self.click(ENABLED)?;
        require(!self.follow(camera)?.bounds_enabled && self.follow(camera)?.bounds_vertices == expected, "Disable did not preserve the polygon")?;
        self.click(ENABLED)?;
        require(self.follow(camera)? == applied, "Re-enable did not reuse the stored polygon")?;
        self.click(SHAPE)?;
        self.click(RECTANGLE)?;
        self.click(APPLY)?;
        let rectangle = self.follow(camera)?;
        require(rectangle.bounds_shape == Rectangle && rectangle.bounds_vertices == expected
            && rectangle.bounds_min == initial.bounds_min && rectangle.bounds_max == initial.bounds_max, "Rectangle switch overwrote dormant fields")?;

        self.open("CPC05-illegal")?;
        let camera = self.camera()?;
        let before = self.follow(camera)?;
        self.fold("Fold_CamFollow2DBounds", LOCATE)?;
        self.click(LOCATE)?;
        require(focused(self, X) && disabled(&self.tree(), APPLY), "Locate missed the first intersecting edge or invalid draft could Apply")?;
        self.number(X, "-")?;
        require(disabled(&self.tree(), APPLY) && self.has_text("needs a finite"), "Incomplete vertex did not preserve an actionable diagnostic")?;
        self.click(CANCEL)?;
        require(self.follow(camera)? == before && self.history().0.is_empty() && !self.state.scene_dirty, "Invalid polygon edit changed the opened archive")?;
        self.click(LOCATE)?;
        self.click(ENABLED)?;
        self.click(APPLY)?;
        require(!self.follow(camera)?.bounds_enabled && self.follow(camera)?.bounds_vertices == before.bounds_vertices, "Cannot disable an existing invalid polygon")?;
        self.click(ENABLED)?;
        require(!self.follow(camera)?.bounds_enabled && self.state.camera_follow.polygon.is_some(), "Invalid polygon was re-enabled without repair")?;
        self.click(CANCEL)?;
        require(self.state.camera_follow.polygon.is_none() && !self.follow(camera)?.bounds_enabled,
            "Cancelled repair unexpectedly re-enabled an invalid polygon")?;

        let ron = self.path("CPC-authoring");
        fs::copy(self.path("CPC01-oblique"), &ron)?;
        self.open("CPC-authoring")?;
        let camera = self.camera()?;
        let before = self.follow(camera)?;
        let diamond = [[-6.0, 0.0], [0.0, -6.0], [6.0, 0.0], [0.0, 6.0]];
        require(before.bounds_vertices == diamond, "Unexpected oblique fixture author order")?;
        self.scene_2d(20.0);
        self.fold("Fold_CamFollow2DBounds", EDIT_SCENE)?;
        self.click(EDIT_SCENE)?;
        let game = self.render_game_slot([320, 160])?;
        require(self.has_text("Resolved View") && self.has_text("Draft"), "Scene did not distinguish committed and draft guides")?;
        let midpoint = self.scene_screen([-3.0, 3.0])?;
        let outside = self.scene_screen([-3.5, 3.5])?;
        require(disabled(&self.tree(), APPLY), "An unchanged Scene draft can Apply")?;
        self.press_at(midpoint, ModifiersState::empty());
        self.release_drag();
        require(disabled(&self.tree(), APPLY) && self.history().0.is_empty(), "A collinear insertion could Apply")?;
        self.click(CANCEL)?;
        self.click(EDIT_SCENE)?;
        for blur in [false, true] {
            self.press_at(midpoint, ModifiersState::empty());
            self.move_cursor(outside);
            require(polygon::dragging(&self.state), "Closing-edge grip did not start a Scene drag")?;
            if blur { self.controls.handle_window_focus_lost(&mut self.state, &mut self.app); }
            else { self.key(KeyCode::Escape, ModifiersState::empty()); }
            let draft = self.state.camera_follow.polygon.as_ref().ok_or("Drag interruption lost the draft")?;
            require(!polygon::dragging(&self.state) && draft.points(&self.state) == diamond, "Interrupted drag failed to restore original order and coordinates")?;
            self.release_drag();
        }
        self.press_at(midpoint, ModifiersState::empty());
        self.move_cursor(outside);
        self.release_drag();
        let draft = self.state.camera_follow.polygon.as_ref().ok_or("Release lost the draft")?;
        require(draft.points(&self.state).len() == 5 && draft.points(&self.state)[..4] == diamond && self.follow(camera)? == before
            && self.history().0.is_empty() && !self.state.scene_dirty && self.render_game_slot([320, 160])? == game,
            "Closing-edge insertion changed committed state or inserted at the wrong index")?;
        self.click("Fold_CamFollow2DBounds")?;
        require(self.state.camera_follow.polygon.as_ref().is_some_and(|draft| draft.points(&self.state).len() == 5), "Folding World Bounds discarded the draft")?;
        self.click("Fold_CamFollow2DBounds")?;
        self.click(CANCEL)?;
        require(self.follow(camera)? == before && self.history().0.is_empty() && !self.state.scene_dirty, "Cancel published a Scene insertion")?;
        self.number(X, "-7")?;
        self.select("Target_A")?;
        require(self.state.camera_follow.polygon.is_none() && self.state.status_message == "Unapplied bounds changes discarded",
            "Selecting another entity did not discard the pending polygon")?;
        self.camera()?;
        self.fold("Fold_CamFollow2DBounds", X)?;
        self.number(X, "-7")?;
        self.click("PlayButton")?;
        require(self.state.is_playing && self.state.camera_follow.polygon.is_none() && self.follow(camera)? == before,
            "Entering Play retained a draft or applied it to Game")?;
        self.click("PlayButton")?;
        let camera = self.camera()?;
        let RuntimeEntityBinding::Entity { stable_id, .. } = before.target else { return Err("missing authored follow target".into()); };
        let mut before = before;
        before.target = RuntimeEntityBinding::Entity { entity: self.entity("Target_A")?, stable_id };
        require(!self.state.is_playing && self.follow(camera)? == before && self.history().0.is_empty() && !self.state.scene_dirty, "Play/Stop changed the authored polygon")?;
        self.scene_2d(20.0);
        self.fold("Fold_CamFollow2DBounds", EDIT_SCENE)?;
        self.click(EDIT_SCENE)?;
        let midpoint = self.scene_screen([-3.0, 3.0])?;
        let outside = self.scene_screen([-3.5, 3.5])?;
        self.press_at(midpoint, ModifiersState::empty());
        self.move_cursor(outside);
        self.release_drag();
        self.click(APPLY)?;
        let applied = self.follow(camera)?;
        self.undo();
        require(self.follow(camera)? == before, "One Undo did not restore polygon vertices")?;
        self.redo();
        require(self.follow(camera)? == applied && self.history().0.len() == 1, "One Redo did not restore polygon vertices")?;
        self.number(X, "-7")?;
        self.app.world.get_mut::<CameraFollow2D>(camera).unwrap().bounds_max = [11.0, 9.0];
        require(disabled(&self.tree(), APPLY), "A stale draft remained applicable")?;
        actions::command(APPLY, &mut self.state, &mut self.app);
        require(self.follow(camera)?.bounds_vertices == applied.bounds_vertices && self.history().0.len() == 1, "Stale Apply changed bounds or added history")?;
        self.click(CANCEL)?;
        Ok(())
    }

    pub(super) fn polygon_archive(&mut self) -> Result<Value> {
        let source = self.path("CPC01-oblique");
        let ron = self.path("CPC-U07");
        let binary = ron.with_extension("bin");
        fs::copy(&source, &ron)?;
        me_scene::save_scene_bin(&binary, &me_scene::load_scene_ron(&source)?)?;
        let ron = self.reopen_polygon_archive(&ron, true)?;
        let binary = self.reopen_polygon_archive(&binary, false)?;

        self.open("CPC06-rectangle")?;
        let camera = self.camera()?;
        let legacy = self.follow(camera)?;
        require(legacy.bounds_enabled && legacy.bounds_shape == me_render::CameraFollowBoundsShape::Rectangle
            && legacy.bounds_min == [-8.0, -1.0] && legacy.bounds_max == [12.0, 3.0] && legacy.bounds_vertices.is_empty(),
            "CPC-U07 legacy Rectangle settings changed")?;
        let rectangle = self.polygon_archive_state(&legacy);
        let size = [400, 600];
        self.start(size);
        require(self.state.is_playing, "CPC-U07 could not play the legacy Rectangle")?;
        self.state.step_play_frame(&mut self.app);
        let center = self.sample(size)?["center"].clone();
        require(center == json!([10.0, 1.0]), "CPC-U07 legacy Rectangle lost X clamp or Y center lock")?;
        self.state.exit_play_mode(&mut self.app);

        self.open("Case05_LegacyOrtho")?;
        let camera = self.camera()?;
        let pose = self.transform_bits(camera)?;
        let size = [1280, 720];
        self.state.clear_console();
        self.start(size);
        require(self.state.is_playing, "CPC-U07 could not play the legacy orthographic scene")?;
        let initial = self.sample(size)?;
        let pixels = self.game(size)?;
        for frame in 0..=60 {
            if frame > 0 { self.state.step_play_frame(&mut self.app); }
            let sample = self.sample(size)?;
            require(sample["has_follow"] == false && sample["transform_bits"] == json!(pose)
                && sample["center"] == json!([-1.25, 0.75]) && sample["grid"] == json!([-200, 114]),
                format!("CPC-U07 legacy orthographic view changed at F{frame}"))?;
        }
        let final_frame = self.sample(size)?;
        require(self.game(size)? == pixels, "CPC-U07 legacy orthographic F0/F60 pixels differ")?;
        self.state.exit_play_mode(&mut self.app);
        if let Some(error) = self.state.console_logs.iter().find(|entry| entry.level == "ERR") {
            return Err(format!("CPC-U07 legacy orthographic console: {}", error.message).into());
        }
        Ok(json!({"ron": ron, "bin": binary, "legacy_rectangle": {"state": rectangle, "fixed_center": center},
            "legacy_orthographic": {"initial": initial, "final": final_frame, "frames_checked": 61, "max_rgba8_diff": 0}}))
    }

    fn reopen_polygon_archive(&mut self, path: &Path, enabled: bool) -> Result<Value> {
        use crate::inspector_camera_follow_2d::{actions, polygon};
        const EDIT_SCENE: &str = "CamFollow2DPolygonEditScene";
        self.open_path(path)?;
        let camera = self.camera()?;
        let mut committed = self.follow(camera)?;
        let RuntimeEntityBinding::Entity { stable_id, .. } = committed.target else { return Err("missing authored follow target".into()); };
        require(committed.bounds_shape == me_render::CameraFollowBoundsShape::ConvexPolygon
            && committed.bounds_min == [-8.0, -1.0] && committed.bounds_max == [12.0, 3.0],
            "CPC-U07 polygon fixture lost its dormant Rectangle")?;
        committed.bounds_enabled = enabled;
        committed.bounds_vertices = vec![[0.0, -6.0], [-6.0, 0.0], [0.0, 6.0], [6.0, 0.0]];
        require(actions::write(&mut self.state, &mut self.app, camera, committed.clone(), "Verify Polygon Archive Order"), "Could not commit reverse-wound polygon")?;

        self.scene_2d(20.0);
        self.fold("Fold_CamFollow2DBounds", EDIT_SCENE)?;
        self.click(EDIT_SCENE)?;
        let from = self.scene_screen(committed.bounds_vertices[0])?;
        let to = self.scene_screen([0.0, -7.0])?;
        self.press_at(from, ModifiersState::empty());
        self.move_cursor(to);
        require(self.state.camera_follow.polygon.as_ref().is_some_and(|draft| draft.selected == Some(0)
            && draft.changed(&self.state) && draft.points(&self.state) != committed.bounds_vertices)
            && polygon::dragging(&self.state) && self.follow(camera)? == committed, "CPC-U07 needs a changed draft and a captured vertex")?;
        require(self.has_text("Draft"), "CPC-U07 draft is missing from Scene")?;
        let before_save = self.polygon_archive_state(&committed);
        self.state.clear_console();
        self.key(KeyCode::KeyS, ModifiersState::CONTROL);
        let saved = self.follow(camera)?;
        let before_reopen = self.polygon_archive_state(&saved);
        let confirmed = self.state.status_message == "Saved applied bounds only"
            && self.state.console_logs.iter().any(|entry| entry.level == "INFO" && entry.message == "Saved applied bounds only");
        let save_confirmation = json!({"scene_dirty": self.state.scene_dirty, "status": self.state.status_message,
            "confirmed": confirmed, "messages": self.state.console_logs.iter().map(|entry| &entry.message).collect::<Vec<_>>()});
        require(!self.state.scene_dirty && confirmed, format!("{}: save confirmation failed: {save_confirmation}", path.display()))?;
        require(saved == committed && before_reopen == before_save,
            format!("{}: save changed the committed bounds or draft: before {before_save}, after {before_reopen}", path.display()))?;

        require(self.state.open_scene_document(path, &mut self.app).is_err()
            && self.polygon_archive_state(&saved) == before_reopen, "Unconfirmed reopen lost the saved scene's draft")?;
        crate::scene_leave::request(crate::scene_leave::Action::Open(path.to_owned()), &mut self.state, &mut self.app, None);
        require(crate::scene_leave::blocking(&self.state), "Reopen skipped the unapplied bounds choice")?;
        self.click("SceneLeaveDiscard")?;
        let camera = self.entity("Camera")?;
        committed.target = RuntimeEntityBinding::Entity { entity: self.entity("Target_A")?, stable_id };
        let reopened = self.follow(camera)?;
        let after_reopen = self.polygon_archive_state(&reopened);
        require(reopened == committed && self.state.camera_follow.polygon.is_none() && !polygon::dragging(&self.state) && !self.state.scene_dirty,
            format!("{}: reopen changed the committed settings or retained the draft, vertex selection or capture", path.display()))?;
        self.release_drag();
        require(self.follow(camera)? == committed && self.polygon_archive_state(&committed) == after_reopen && !self.state.scene_dirty,
            "CPC-U07 late pointer release changed the reopened scene")?;
        Ok(json!({"archive": format!("project/scenes/{}", path.file_name().unwrap().to_string_lossy()),
            "before_save": before_save, "before_reopen": before_reopen, "save_confirmation": save_confirmation,
            "after_reopen": after_reopen, "late_release_unchanged": true}))
    }

    fn polygon_archive_state(&self, follow: &CameraFollow2D) -> Value {
        let draft = self.state.camera_follow.polygon.as_ref();
        json!({"bounds_enabled": follow.bounds_enabled, "bounds_shape": format!("{:?}", follow.bounds_shape),
            "vertices": follow.bounds_vertices, "legacy_min": follow.bounds_min, "legacy_max": follow.bounds_max,
            "draft_vertices": draft.map(|draft| draft.points(&self.state)), "selected_vertex": draft.and_then(|draft| draft.selected),
            "scene_editing": draft.is_some_and(|draft| draft.scene),
            "pointer_captured": crate::inspector_camera_follow_2d::polygon::dragging(&self.state)})
    }

    pub(super) fn polygon_narrow(&mut self, width: u32) -> Result<Value> {
        use crate::inspector_camera_follow_2d::actions;
        const X: &str = "CamFollow2DPolygonVertex:63:X";
        const Y: &str = "CamFollow2DPolygonVertex:63:Y";
        const REMOVE: &str = "CamFollow2DPolygonVertex:63:Remove";
        const PREVIOUS: &str = "CamFollow2DPolygonVertex:62:X";
        const CANCEL: &str = "CamFollow2DPolygonCancel";
        const LOCATE: &str = "CamFollow2DPolygonLocate";
        const ERROR: &str = "CamFollow2DPolygonError";
        self.open("CPC01-oblique")?;
        self.layout([1200, 760], width as f32);
        let camera = self.camera()?;
        let mut many = self.follow(camera)?;
        many.bounds_vertices = (0..64).map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 64.0;
            [a.cos() * 6.0, a.sin() * 6.0]
        }).collect();
        require(actions::write(&mut self.state, &mut self.app, camera, many.clone(), "Verify 64 Vertices"), "Could not prepare 64 vertices")?;
        self.state.scene_dirty = false;
        let history = self.history();
        self.fold("Fold_CamFollow2DBounds", X)?;
        let visible = |tree: &UiTree, id: &str| -> Result<Value> {
            let body = rect(tree, "InspectorBody")?;
            let item = rect(tree, id)?;
            require(item.x >= body.x - 0.25 && item.x + item.width <= body.x + body.width + 0.25 && item.width > 0.0
                && item.y >= body.y - 0.25 && item.y + item.height <= body.y + body.height + 0.25, format!("{id} overflows at {width}px"))?;
            Ok(json!([item.x - body.x, item.y - body.y, item.width, item.height]))
        };
        let focused = |editor: &Editor, id: &str| editor.state.focus_panel == FocusPanel::Inspector
            && editor.state.camera_follow.focus.as_deref() == Some(id);
        let tree = self.reveal(REMOVE)?;
        let remove_rect = visible(&tree, REMOVE)?;
        require(tree.iter().any(|(_, node)| node.name == "CamFollow2DPolygonAdd" && matches!(node.kind, WidgetKind::Panel)), "The 65th vertex is enabled")?;
        self.click(X)?;
        self.key(KeyCode::Tab, ModifiersState::empty());
        require(focused(self, Y), "Tab did not reach Y")?;
        let y_rect = visible(&self.tree(), Y)?;
        self.key(KeyCode::Tab, ModifiersState::SHIFT);
        require(focused(self, X), "Shift+Tab did not return to X")?;
        let x_rect = visible(&self.tree(), X)?;
        self.key(KeyCode::Tab, ModifiersState::empty());
        self.key(KeyCode::Tab, ModifiersState::empty());
        require(focused(self, REMOVE), "Tab did not reach tail Remove")?;
        visible(&self.tree(), REMOVE)?;
        self.key(KeyCode::Enter, ModifiersState::empty());
        require(focused(self, PREVIOUS) && self.state.camera_follow.polygon.as_ref().is_some_and(|draft| draft.points(&self.state).len() == 63),
            "Keyboard removal did not remove the tail and focus its predecessor")?;
        let previous_rect = visible(&self.tree(), PREVIOUS)?;
        let cancel_rect = visible(&self.reveal(CANCEL)?, CANCEL)?;
        self.click(CANCEL)?;
        require(self.state.camera_follow.polygon.is_none() && self.follow(camera)? == many, "Cancel published a narrow-list removal")?;

        self.number(X, "-")?;
        let tree = self.reveal(ERROR)?;
        let error_rect = visible(&tree, ERROR)?;
        let body = rect(&tree, "InspectorBody")?;
        require((body.width - width as f32).abs() <= 2.0, format!("Expected a {width}px Inspector, got {}px", body.width))?;
        require(tree.iter().any(|(_, node)| node.name == "CamFollow2DPolygonApply" && matches!(node.kind, WidgetKind::Panel)), "Invalid draft can Apply")?;
        let overflow = tree.iter().filter(|(_, node)| node.name.starts_with("CamFollow2DPolygon")).map(|(_, node)| {
            let item = node.computed_rect;
            (body.x - item.x).max(item.x + item.width - body.x - body.width)
        }).fold(0.0_f32, f32::max);
        require(overflow <= 0.25, format!("Polygon controls overflow by {overflow:.2}px"))?;
        let lines: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name.starts_with("CamFollow2DPolygonError::line") => Some((node.name.as_str(), text.as_str())),
            _ => None,
        }).collect();
        require(lines.iter().map(|(_, text)| *text).collect::<Vec<_>>().join(" ").contains("Vertex #64 X needs a finite coordinate"), "Missing long error")?;
        for (id, _) in &lines { visible(&tree, id)?; }
        self.click(LOCATE)?;
        require(focused(self, X) && self.state.numeric_field.as_deref() == Some(X), "Locate did not reach the invalid coordinate")?;
        let locate_rect = visible(&self.tree(), X)?;
        self.key(KeyCode::Escape, ModifiersState::empty());
        self.key(KeyCode::Escape, ModifiersState::empty());
        require(self.state.camera_follow.polygon.is_none() && self.follow(camera)? == many && self.history() == history && !self.state.scene_dirty,
            "Cancelling changed committed bounds, history or dirty state")?;
        Ok(json!({"width_px": width, "inspector_width_px": body.width, "horizontal_overflow_px": overflow,
            "tab_sequence": [X, Y, X, Y, REMOVE, PREVIOUS], "remaining_after_remove": 63,
            "committed_after_cancel": 64, "locate_focus": X, "layout": {"tail_x": x_rect, "tail_y": y_rect, "remove": remove_rect,
                "previous_x": previous_rect, "cancel": cancel_rect, "error": error_rect, "error_lines": lines.len(), "located_x": locate_rect}}))
    }

    pub(super) fn narrow_archive(&mut self, root: &Path, output: &Path) -> Result {
        self.open("Case02_BoundsClampAndCenter")?;
        let cam = self.camera()?;
        self.layout([880, 640], 200.0);
        self.fold("Fold_CamFollow2DTransitions", "CamFollow2DModeSmooth")?;
        self.fold("Fold_CamFollow2DBounds", "CamFollow2DBoundsMinX")?;
        let pairs = [
            ("CamFollow2DOffsetX", "CamFollow2DOffsetY"), ("CamFollow2DDeadZoneW", "CamFollow2DDeadZoneH"),
            ("CamFollow2DDampingX", "CamFollow2DDampingY"), ("CamFollow2DBoundsMinX", "CamFollow2DBoundsMinY"),
            ("CamFollow2DBoundsMaxX", "CamFollow2DBoundsMaxY"),
        ];
        for (x, y) in pairs {
            let tree = self.reveal(x)?;
            let body = rect(&tree, "InspectorBody")?;
            require((body.width - 200.0).abs() <= 16.0, format!("unexpected Inspector width {}", body.width))?;
            require(rect(&tree, x)?.y < rect(&tree, y)?.y, format!("{x}/{y} do not stack at 200 px"))?;
            for id in [x, y] {
                let tree = self.reveal(id)?;
                let item = rect(&tree, id)?;
                require(item.x >= body.x && item.x + item.width <= body.x + body.width + 0.25 && item.width > 0.0
                    && hover_name(&tree, center(item)[0], center(item)[1]) == id, format!("{id} overflows or cannot be hit at 200 px"))?;
            }
        }
        self.click("CamFollow2DOffsetX")?;
        self.key(KeyCode::Tab, ModifiersState::empty());
        require(self.tree().iter().any(|(_, node)| node.name == "CamFollow2DOffsetY::draft" && matches!(node.kind, WidgetKind::TextInput { focused: true, .. })),
            "Tab did not focus the next axis")?;
        let history = self.history();
        let before = self.follow(cam)?;
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.text("99");
        self.key(KeyCode::Escape, ModifiersState::empty());
        require(self.follow(cam)? == before && self.history() == history, "Escape committed a narrow-panel number draft")?;

        self.number("CamFollow2DOffsetX", "0.25")?;
        let pose = self.transform_bits(cam)?;
        let scene = self.snapshot();
        let path = self.path("Case02_BoundsClampAndCenter");
        let sidecar = me_asset::AssetMeta::sidecar_path(&path);
        let meta = fs::read(&sidecar)?;
        self.key(KeyCode::KeyS, ModifiersState::CONTROL);
        require(!self.state.scene_dirty && fs::read(sidecar)? == meta, "save failed or rewrote scene GUID sidecar")?;
        self.open_path(&path)?;
        let cam = self.camera()?;
        require(self.snapshot() == scene && self.transform_bits(cam)? == pose, "saved RON lost settings or transform bits")?;
        let binary = output.join("saved.mscene.bin");
        me_scene::save_scene_bin(&binary, &scene)?;
        require(me_scene::load_scene_bin(&binary)? == scene, "current binary roundtrip lost Camera Follow data")?;
        let _ = root;
        let mut plain_world = me_ecs::World::new();
        plain_world.spawn((
            me_ecs::LocalTransform::from_translation(me_base::Vec3::new(0.0, 0.0, 10.0)),
            SceneName("MainCamera2D".into()),
            Camera3D {
                projection: CameraProjection::Orthographic,
                orthographic_size: 5.0,
                ..Camera3D::default()
            },
        ));
        let plain_doc = me_scene::capture_scene_document(&mut plain_world, "PlainOrtho2D");
        let plain_bin = output.join("plain_ortho_current.mscene.bin");
        me_scene::save_scene_bin(&plain_bin, &plain_doc)?;
        let archive = me_scene::load_scene_bin(&plain_bin)?;
        require(archive.schema_version == me_scene::SCENE_SCHEMA_VERSION
            && !archive.entities.is_empty()
            && archive.entities.iter().all(|record| record.camera_follow_2d.is_none()),
            "current binary archive gained a camera follow component")?;
        let camera = archive.entities.iter().find(|record| record.name == "MainCamera2D").ok_or("current orthographic camera is missing")?;
        require(camera.translation.map(f32::to_bits) == [0.0_f32, 0.0, 10.0].map(f32::to_bits)
            && camera.camera.as_ref().is_some_and(|cam| cam.projection == CameraProjection::Orthographic
                && cam.orthographic_size.to_bits() == 5.0_f32.to_bits()),
            "current binary archive changed orthographic camera data")?;
        Ok(())
    }
}

fn has_guides(tree: &UiTree) -> bool { tree.iter().any(|(_, node)| node.name.starts_with("scene_view::cam_follow_stroke")) }

fn settings_bits(follow: CameraFollow2D) -> Vec<u32> {
    follow.offset.into_iter().chain(follow.dead_zone).chain(follow.damping).chain([follow.teleport_distance])
        .chain(follow.bounds_min).chain(follow.bounds_max).map(f32::to_bits).collect()
}
