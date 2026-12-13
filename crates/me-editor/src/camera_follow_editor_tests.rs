//! Camera-follow checks through the native UiTree and pointer dispatcher.

use crate::{controls::{EditorInputController, hover_name}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, OpenMenu}, theme_ext::build_ide_theme, workspace::{build_editor_ui_tree, find_rect}};
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_render::{Camera3D, CameraFollow2D, CameraFollowBoundsShape, CameraProjection, GizmoMode, RuntimeEntityBinding};
use me_scene::{SceneActive, SceneName, TransactionLog, scene_record_id};
use me_ui::{UiRect, UiTree, WidgetKind};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const CREATE: &str = "CreateCameraFollow2DBtn";
const ADD: &str = "Add2D_CameraFollow";
const TARGET: &str = "CamFollow2DTargetPickBtn";

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        state.scene_is_2d = true;
        state.show_gizmos = true;
        state.cam_target = Vec3::ZERO;
        state.cam_distance = 16.0;
        Self { app, state, input: EditorInputController::default() }
    }

    fn tree(&mut self) -> UiTree { build_editor_ui_tree(&build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0) }
    fn count(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn follow(&self, camera: Entity) -> CameraFollow2D { self.app.world.get::<CameraFollow2D>(camera).unwrap().clone() }
    fn select(&mut self, entity: Option<Entity>) { self.state.select_entity(entity, &self.app); }

    fn named(&mut self, name: &str, position: [f32; 3]) -> Entity {
        self.app.world.spawn((SceneName(name.into()), SceneActive(true), LocalTransform::from_translation(Vec3::from_array(position)), me_ecs::WorldTransform::IDENTITY)).id()
    }

    fn move_to(&mut self, tree: &UiTree, at: [f32; 2]) {
        self.input.handle_cursor_moved(at[0], at[1], Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, button: MouseButton, pressed: bool) {
        self.input.handle_mouse_button(button, if pressed { ElementState::Pressed } else { ElementState::Released }, tree, &mut self.state, &mut self.app, None);
    }

    fn click_at(&mut self, tree: &UiTree, at: [f32; 2], button: MouseButton) {
        self.move_to(tree, at);
        self.button(tree, button, true);
        self.button(tree, button, false);
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let at = center(rect(&tree, id));
        assert_eq!(hover_name(&tree, at[0], at[1]), id);
        self.click_at(&tree, at, MouseButton::Left);
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn undo(&mut self) {
        self.input.modifiers = ModifiersState::CONTROL;
        self.key(KeyCode::KeyZ);
        self.input.modifiers = ModifiersState::empty();
    }

    fn create(&mut self) -> Entity {
        self.click("Menu_GameObject");
        self.click("MenuSub_go-camera");
        self.click(CREATE);
        self.state.selected.unwrap()
    }

    fn screen(&self, tree: &UiTree, x: f32, y: f32) -> [f32; 2] {
        crate::rect_tool::screen_at(&self.state, Vec3::new(x, y, 0.0), rect(tree, "scene_view")).to_array()
    }

    fn drag(&mut self, tree: &UiTree, from: [f32; 2], to: [f32; 2], modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        self.move_to(tree, from);
        self.button(tree, MouseButton::Left, true);
        self.move_to(tree, to);
    }

    fn release(&mut self, tree: &UiTree) {
        self.button(tree, MouseButton::Left, false);
        self.input.modifiers = ModifiersState::empty();
    }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }
fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }
fn has_text(tree: &UiTree, expected: &str) -> bool { tree.iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains(expected))) }

#[test]
fn camera_follow_creation_and_mount_use_native_menus() {
    let mut ed = Editor::new();
    let parent = ed.named("Camera Parent", [0.0; 3]);
    let mut point = [0.0; 2];
    for origin in [OpenMenu::GameObject, OpenMenu::Create, OpenMenu::HierContext, OpenMenu::SceneContext] {
        ed.select(Some(parent));
        let before = ed.count();
        match origin {
            OpenMenu::GameObject => ed.click("Menu_GameObject"),
            OpenMenu::Create => ed.click("Hier_Create"),
            OpenMenu::HierContext => {
                let tree = ed.tree();
                ed.click_at(&tree, center(rect(&tree, &format!("EntityRow_{}", parent.to_bits()))), MouseButton::Right);
            }
            OpenMenu::SceneContext => {
                ed.state.snap_enabled = true;
                ed.state.snap_increment = 0.5;
                let tree = ed.tree();
                let at = ed.screen(&tree, 2.21, -1.14);
                ed.click_at(&tree, at, MouseButton::Right);
                let p = ed.state.scene_ctx_point_2d.unwrap();
                point = [ed.state.snap_val(p.x, false), ed.state.snap_val(p.y, false)];
            }
            _ => unreachable!(),
        }
        assert_eq!(ed.state.open_menu, origin);
        if origin == OpenMenu::SceneContext {
            ed.click("MenuSub_scene-create");
            ed.click("MenuNestedSub_go-camera");
        } else { ed.click("MenuSub_go-camera"); }
        ed.click(CREATE);
        let camera = ed.state.selected.unwrap();
        assert_eq!(ed.count(), before + 1);
        assert_eq!(ed.follow(camera), CameraFollow2D::default());
        assert_eq!(ed.app.world.get::<Camera3D>(camera).unwrap().projection, CameraProjection::Orthographic);
        assert_eq!(ed.app.world.get::<ParentEntity>(camera).map(|p| p.0), (origin == OpenMenu::HierContext).then_some(parent));
        assert_eq!(ed.app.world.get::<LocalTransform>(camera).unwrap().translation, [point[0], point[1], 10.0]);
        ed.undo();
        assert!(ed.app.world.get_entity(camera).is_err());
    }

    for (selection, reason) in [(None, "Select a GameObject"), (Some(parent), "Requires a Camera component")] {
        ed.select(selection);
        ed.click("Menu_Component");
        ed.click("MenuSub_comp-render-2d");
        let tree = ed.tree();
        assert!(has_text(&tree, reason));
        assert!(find_rect(&tree, ADD).is_none());
        ed.key(KeyCode::Escape);
        assert_eq!(ed.state.open_menu, OpenMenu::Component);
        assert!(ed.state.submenu_id.is_none());
        ed.key(KeyCode::Escape);
        assert_eq!(ed.state.open_menu, OpenMenu::None);
    }

    let host = ed.named("Perspective Host", [0.0, 0.0, 10.0]);
    ed.app.world.entity_mut(host).insert(Camera3D::default());
    ed.select(Some(host));
    let before = ed.count();
    ed.click("OpenAddCompBtn");
    ed.click("MenuSub_comp-render-2d");
    ed.click(ADD);
    assert_eq!(ed.count(), before + 1);
    assert_eq!(ed.follow(host), CameraFollow2D::default());
    assert!(find_rect(&ed.tree(), "CamFollow2DPerspectiveCard").is_some());
    ed.click("CamFollow2DSwitchOrthoBtn");
    assert_eq!(ed.app.world.get::<Camera3D>(host).unwrap().projection, CameraProjection::Orthographic);
    ed.click("CompMenu_Camera");
    assert!(has_text(&ed.tree(), "Cannot remove Camera while Camera Follow 2D depends on it"));
    ed.key(KeyCode::Escape);
    ed.click("Menu_Component");
    ed.click("MenuSub_comp-render");
    assert!(has_text(&ed.tree(), "Already added"));
}

#[test]
fn camera_follow_picker_drop_delete_undo_and_save_reopen() {
    let mut ed = Editor::new();
    let target = ed.named("Player Target", [1.0, 0.0, 0.0]);
    let camera = ed.create();
    let child = ed.named("Camera Child", [0.0; 3]);
    ed.app.world.entity_mut(child).insert(ParentEntity(camera));
    ed.click(TARGET);
    crate::keyboard::handle_ime_commit(&mut ed.state, "Player Target");
    ed.key(KeyCode::ArrowDown);
    ed.key(KeyCode::Enter);
    let stable = scene_record_id(&ed.app.world, target).unwrap_or(target.to_bits());
    let bound = RuntimeEntityBinding::Entity { entity: target, stable_id: stable };
    assert_eq!(ed.follow(camera).target, bound);

    for invalid in [camera, child] {
        ed.click(TARGET);
        let stable_id = scene_record_id(&ed.app.world, invalid).unwrap_or(invalid.to_bits());
        crate::keyboard::handle_ime_commit(&mut ed.state, &format!("#{stable_id}"));
        let tree = ed.tree();
        assert!(has_text(&tree, "Self / Child of Camera"));
        let node_name = format!("CamFollowPick_{}", invalid.to_bits());
        assert!(tree.iter().any(|(_, n)| n.name == node_name && matches!(n.kind, WidgetKind::Panel)));
        let count = ed.count();
        ed.click_at(&tree, center(rect(&tree, &node_name)), MouseButton::Left);
        ed.key(KeyCode::Enter);
        assert_eq!(ed.count(), count);
        assert_eq!(ed.follow(camera).target, bound);
        ed.key(KeyCode::Escape);

        let tree = ed.tree();
        ed.drag(&tree, center(rect(&tree, &format!("EntityRow_{}", invalid.to_bits()))), center(rect(&tree, TARGET)), ModifiersState::empty());
        ed.release(&tree);
        assert_eq!(ed.count(), count);
        assert_eq!(ed.follow(camera).target, bound);
    }

    let replacement = ed.named("Replacement", [2.0, 0.0, 0.0]);
    let tree = ed.tree();
    let count = ed.count();
    ed.drag(&tree, center(rect(&tree, &format!("EntityRow_{}", replacement.to_bits()))), center(rect(&tree, TARGET)), ModifiersState::empty());
    ed.release(&tree);
    assert_eq!(ed.count(), count + 1);
    let RuntimeEntityBinding::Entity { entity, stable_id } = ed.follow(camera).target else { panic!("drop did not bind"); };
    assert_eq!(entity, replacement);

    ed.click(&format!("EntityRow_{}", replacement.to_bits()));
    ed.key(KeyCode::Delete);
    assert!(ed.app.world.get_entity(replacement).is_err());
    assert_eq!(ed.follow(camera).target, RuntimeEntityBinding::Missing(stable_id));
    ed.select(Some(camera));
    let tree = ed.tree();
    assert!(has_text(&tree, "!Follow"));
    assert!(find_rect(&tree, "CamFollow2DRebindBtn").is_some());
    ed.click("CamFollow2DRebindBtn");
    let tree = ed.tree();
    assert!(rect(&tree, "CamFollowTargetSearchInput").width > 100.0);
    ed.key(KeyCode::Escape);
    ed.undo();
    let RuntimeEntityBinding::Entity { entity, stable_id: rebound } = ed.follow(camera).target else { panic!("undo did not reconnect"); };
    assert_eq!(rebound, stable_id);
    assert!(ed.app.world.get_entity(entity).is_ok());

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/camera-follow-editor");
    std::fs::create_dir_all(&dir).unwrap();
    // A headless export must never overwrite another invocation's scene or sidecar.
    let output = me_project::StagingDir::new(&dir).unwrap();
    let path = output.path().join("target-rebind.mscene.bin");
    ed.state.active_scene_path = Some(path.clone());
    ed.state.save_current_scene(&mut ed.app);
    assert!(!ed.state.scene_dirty && path.is_file());
    ed.state.open_scene_document(&path, &mut ed.app).unwrap();
    let (camera, follow) = ed.app.world.query::<(Entity, &CameraFollow2D)>().iter(&ed.app.world).next().unwrap();
    let RuntimeEntityBinding::Entity { entity, stable_id: reopened } = follow.target else { panic!("reopened binding was lost"); };
    assert_eq!(reopened, stable_id);
    assert_ne!(entity, camera);
    assert_eq!(ed.app.world.get::<SceneName>(entity).unwrap().0, "Replacement");
}

#[test]
fn camera_follow_scene_handles_preview_and_commit_once() {
    let mut ed = Editor::new();
    let camera = ed.create();
    let target = ed.named("Anchor", [1.0, 0.5, 0.0]);
    assert!(crate::inspector_camera_follow_2d::actions::bind(&mut ed.state, &mut ed.app, camera, Some(target)));
    ed.app.world.get_mut::<CameraFollow2D>(camera).unwrap().dead_zone = [2.0, 1.0];
    let before = ed.follow(camera);
    let pose = *ed.app.world.get::<LocalTransform>(camera).unwrap();
    let count = ed.count();
    ed.state.scene_dirty = false;
    let tree = ed.tree();
    let from = ed.screen(&tree, 1.0, 0.5);
    let to = ed.screen(&tree, 2.0, 0.7);
    for focus_loss in [false, true] {
        ed.drag(&tree, from, to, ModifiersState::SHIFT);
        assert!(crate::camera_follow_gizmos::dragging(&ed.state));
        assert_eq!(ed.follow(camera), before);
        if focus_loss { ed.input.handle_window_focus_lost(&mut ed.state, &mut ed.app); } else { ed.key(KeyCode::Escape); }
        ed.release(&tree);
        assert_eq!(ed.follow(camera), before);
        assert_eq!(ed.count(), count);
        assert!(!ed.state.scene_dirty);
    }
    ed.key(KeyCode::KeyQ);
    assert_eq!(ed.state.gizmo_mode, GizmoMode::View);
    let view_before = ed.state.cam_target;
    ed.drag(&tree, from, to, ModifiersState::empty());
    assert!(!crate::camera_follow_gizmos::dragging(&ed.state));
    ed.release(&tree);
    assert_ne!(ed.state.cam_target, view_before);
    assert_eq!(ed.count(), count);
    ed.state.cam_target = view_before;
    ed.key(KeyCode::KeyW);
    assert_eq!(ed.state.gizmo_mode, GizmoMode::Translate);

    ed.drag(&tree, from, to, ModifiersState::SHIFT);
    ed.release(&tree);
    assert!((ed.follow(camera).offset[0] - 1.0).abs() < 0.02);
    assert_eq!(ed.follow(camera).offset[1], 0.0);
    assert_eq!(ed.follow(camera).dead_zone, before.dead_zone);
    assert_eq!(ed.count(), count + 1);

    ed.drag(&tree, from, ed.screen(&tree, 1.5, 0.75), ModifiersState::empty());
    ed.release(&tree);
    assert!((ed.follow(camera).dead_zone[0] - 3.0).abs() < 0.02);
    assert!((ed.follow(camera).dead_zone[1] - 1.5).abs() < 0.02);
    assert_eq!(ed.count(), count + 2);

    {
        let mut follow = ed.app.world.get_mut::<CameraFollow2D>(camera).unwrap();
        follow.bounds_enabled = true;
        follow.bounds_min = [-4.0, -3.0];
        follow.bounds_max = [4.0, 3.0];
        follow.dead_zone = [0.0; 2];
    }
    let [x, y] = ed.screen(&tree, 0.0, 0.0);
    ed.drag(&tree, [x + 12.0, y], [x + 36.0, y], ModifiersState::empty());
    ed.release(&tree);
    assert!(ed.follow(camera).dead_zone[0] > 0.0);
    assert_eq!(ed.follow(camera).dead_zone[1], 0.0);
    ed.drag(&tree, ed.screen(&tree, 4.0, 3.0), ed.screen(&tree, 5.0, 3.5), ModifiersState::ALT);
    ed.release(&tree);
    let bounds = ed.follow(camera);
    assert!((bounds.bounds_max[0] - 5.0).abs() < 0.02);
    assert_eq!(bounds.bounds_min, bounds.bounds_max.map(|v| -v));
    assert_eq!(ed.count(), count + 4);
    assert_eq!(*ed.app.world.get::<LocalTransform>(camera).unwrap(), pose);
    let tree = ed.tree();
    let strokes: Vec<_> = tree.iter().filter(|(_, n)| n.name == "scene_view::cam_follow_stroke").collect();
    assert!(!strokes.is_empty());
    assert!(strokes.iter().all(|(_, n)| n.style.corner_radius == 0.0 && tree.get(n.parent.unwrap()).unwrap().name == "scene_view"));
}

#[test]
fn camera_follow_inspector_fits_200_pixels_and_keeps_drafts_local() {
    let mut ed = Editor::new();
    let camera = ed.create();
    let target = ed.named("Very Long Follow Target Name For The Narrow Inspector", [0.0; 3]);
    assert!(crate::inspector_camera_follow_2d::actions::bind(&mut ed.state, &mut ed.app, camera, Some(target)));
    ed.state.focus_panel = FocusPanel::Inspector;
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &ed.app, &ed.state, 200.0, 1600.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 1600.0);
    assert!(find_rect(&tree, "CamFollow2DPinGizmoBtn").is_none());
    for id in [TARGET, "CamFollow2DOffsetX", "CamFollow2DOffsetY", "CamFollow2DModeSmooth", "CamFollow2DModeSnap", "CamFollow2DMenuBtn", "CamFollow2DAlignNowBtn"] {
        let r = rect(&tree, id);
        assert!(r.x >= 0.0 && r.x + r.width <= 200.0, "{id} overflows the Inspector: {r:?}");
    }
    assert_eq!(rect(&tree, TARGET).width, 136.0);
    assert!(rect(&tree, "CamFollow2DOffsetX").y < rect(&tree, "CamFollow2DOffsetY").y);
    assert!(has_text(&tree, &format!("#{}", scene_record_id(&ed.app.world, target).unwrap_or(target.to_bits()))));

    let before = ed.follow(camera);
    let count = ed.count();
    ed.click("CamFollow2DOffsetX");
    crate::keyboard::handle_ime_commit(&mut ed.state, "NaN");
    ed.key(KeyCode::Enter);
    assert_eq!(ed.state.numeric_field.as_deref(), Some("CamFollow2DOffsetX"));
    assert_eq!(ed.follow(camera), before);
    ed.key(KeyCode::Escape);
    assert!(ed.state.numeric_field.is_none());
    ed.click("CamFollow2DDeadZoneW");
    crate::keyboard::handle_ime_commit(&mut ed.state, "2.25");
    ed.key(KeyCode::Enter);
    assert_eq!(ed.follow(camera).dead_zone, [2.25, 0.0]);
    assert_eq!(ed.count(), count + 1);
    assert_eq!(ed.app.world.get::<LocalTransform>(camera).unwrap().translation, [0.0, 0.0, 10.0]);
    ed.app.world.get_mut::<LocalTransform>(target).unwrap().translation = [3.0, -2.0, 0.0];
    let tree = ed.tree();
    ed.move_to(&tree, center(rect(&tree, "InspectorBody")));
    ed.input.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -3.0), Some(&tree), &mut ed.state, &mut ed.app);
    ed.click("CamFollow2DAlignNowBtn");
    assert_eq!(ed.app.world.get::<LocalTransform>(camera).unwrap().translation, [3.0, -2.0, 10.0]);
    assert_eq!(ed.count(), count + 2);
    ed.undo();
    assert_eq!(ed.app.world.get::<LocalTransform>(camera).unwrap().translation, [0.0, 0.0, 10.0]);
}

#[test]
fn camera_follow_rectangle_bounds_normalize_and_set_view_commit_only_available_framing() {
    let mut ed = Editor::new();
    let camera = ed.create();
    let mut authored = ed.follow(camera);
    authored.bounds_min = [4.0, 6.0];
    authored.bounds_max = [-2.0, -8.0];
    ed.app.world.entity_mut(camera).insert(authored.clone());
    let count = ed.count();

    assert!(crate::control_actions::handle_unity_command("CamFollow2DNormalizeBoundsBtn", &mut ed.state, &mut ed.app, None));
    let normalized = ed.follow(camera);
    assert_eq!(normalized.bounds_min, [-2.0, -8.0]);
    assert_eq!(normalized.bounds_max, [4.0, 6.0]);
    assert_eq!(ed.count(), count + 1);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(ed.follow(camera), authored);

    let view = crate::inspector_camera_follow_2d::geometry::framing(&ed.app, camera).unwrap();
    assert!(crate::control_actions::handle_unity_command("CamFollow2DSetViewBoundsBtn", &mut ed.state, &mut ed.app, None));
    let from_view = ed.follow(camera);
    assert_eq!(from_view.bounds_min, (view.center - view.half).to_array());
    assert_eq!(from_view.bounds_max, (view.center + view.half).to_array());
    assert!(from_view.bounds_enabled);
    assert_eq!(ed.count(), count + 1);

    let mut no_camera = from_view.clone();
    no_camera.bounds_min = [11.0, 12.0];
    no_camera.bounds_max = [13.0, 14.0];
    ed.app.world.entity_mut(camera).insert(no_camera.clone());
    ed.app.world.entity_mut(camera).remove::<Camera3D>();
    let before_no_view = ed.count();
    assert!(crate::control_actions::handle_unity_command("CamFollow2DSetViewBoundsBtn", &mut ed.state, &mut ed.app, None));
    assert_eq!(ed.follow(camera), no_camera);
    assert_eq!(ed.count(), before_no_view);
}

#[test]
fn camera_follow_polygon_add_apply_validation_cancel_and_undo_use_a_staged_draft() {
    let mut ed = Editor::new();
    let camera = ed.create();
    let mut authored = ed.follow(camera);
    authored.bounds_vertices = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    ed.app.world.entity_mut(camera).insert(authored.clone());
    let count = ed.count();
    let dispatch = |ed: &mut Editor, id: &str| {
        assert!(crate::control_actions::handle_unity_command(id, &mut ed.state, &mut ed.app, None), "{id}");
    };

    dispatch(&mut ed, "CamFollow2DPolygonShapeConvex");
    assert_eq!(ed.follow(camera), authored);
    dispatch(&mut ed, "CamFollow2DPolygonAdd");
    let draft = ed.state.camera_follow.polygon.as_ref().unwrap();
    assert_eq!(draft.points(&ed.state).len(), 5);
    assert_eq!(ed.follow(camera), authored);
    dispatch(&mut ed, "CamFollow2DPolygonVertex:4:Remove");
    assert_eq!(ed.state.camera_follow.polygon.as_ref().unwrap().points(&ed.state).len(), 4);
    dispatch(&mut ed, "CamFollow2DPolygonAdd");
    assert_eq!(ed.state.camera_follow.polygon.as_ref().unwrap().points(&ed.state).len(), 5);
    dispatch(&mut ed, "CamFollow2DPolygonApply");
    assert_eq!(ed.follow(camera), authored);
    assert!(ed.state.camera_follow.polygon.is_some(), "invalid duplicate vertex must leave the draft open");
    assert_eq!(ed.count(), count);

    dispatch(&mut ed, "CamFollow2DPolygonCancel");
    assert!(ed.state.camera_follow.polygon.is_none());
    assert_eq!(ed.follow(camera), authored);
    assert_eq!(ed.count(), count);

    dispatch(&mut ed, "CamFollow2DPolygonShapeConvex");
    dispatch(&mut ed, "CamFollow2DBoundsEnabled");
    dispatch(&mut ed, "CamFollow2DPolygonApply");
    let applied = ed.follow(camera);
    assert_eq!(applied.bounds_shape, CameraFollowBoundsShape::ConvexPolygon);
    assert!(applied.bounds_enabled);
    assert_eq!(applied.bounds_vertices, authored.bounds_vertices);
    assert_eq!(ed.count(), count + 1);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(ed.follow(camera), authored);
}

#[cfg(test)]
#[path = "camera_follow_editor_tests/command_menu.rs"]
mod command_menu;

#[cfg(test)]
#[path = "camera_follow_editor_tests/interaction_bounds.rs"]
mod interaction_bounds;
