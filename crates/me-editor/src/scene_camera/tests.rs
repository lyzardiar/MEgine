use super::*;

mod target;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{FocusPanel, OpenMenu};
use crate::theme_ext::build_ide_theme;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_render::{Camera3D, MeshRenderer};
use me_scene::{SceneActive, SceneName, TransactionLog};
use me_ui::{UiRect, UiTree};
use winit::{
    event::{ElementState, MouseButton},
    keyboard::{KeyCode, ModifiersState},
};

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        state.scene_is_2d = false;
        state.scene_is_iso = false;
        state.show_gizmos = false;
        state.set_rect_tool(false);
        state.cam_target = Vec3::new(20.0, 0.0, 0.0);
        state.cam_yaw = 0.0;
        state.cam_pitch = 0.0;
        Self { app, state, input: EditorInputController::default() }
    }

    fn node(&mut self, name: &str, local: LocalTransform) -> Entity {
        self.app.world.spawn((SceneName(name.into()), local, WorldTransform::IDENTITY)).id()
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0)
    }

    fn click(&mut self, tree: &UiTree, px: [f32; 2], button: MouseButton) {
        self.input.handle_cursor_moved(px[0], px[1], Some(tree), &mut self.state, &mut self.app);
        for event in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(button, event, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn depth(&self) -> usize {
        self.app.world.resource::<TransactionLog>().undo_len()
    }

    fn local(&self, entity: Entity) -> LocalTransform {
        *self.app.world.get::<LocalTransform>(entity).unwrap()
    }

    fn world(&self, entity: Entity) -> WorldTransform {
        *self.app.world.get::<WorldTransform>(entity).unwrap()
    }
}

fn center(rect: UiRect) -> [f32; 2] {
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

fn near(actual: Vec3, expected: Vec3) {
    assert!(actual.abs_diff_eq(expected, 0.0002), "{actual:?} != {expected:?}");
}

#[test]
fn frame_selected_uses_world_bounds_and_scene_aspect() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", LocalTransform::from_trs(
        Vec3::new(22.0, 3.0, 8.0), Quat::from_rotation_z(0.55), Vec3::new(9.0, 2.0, 4.0),
    ));
    let child = editor.node("Child", LocalTransform::from_translation(Vec3::new(1.0, 2.0, 0.0)));
    editor.app.world.entity_mut(child).insert(ParentEntity(parent));
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(child), &editor.app);
    editor.state.focus_panel = FocusPanel::Scene;
    editor.key(KeyCode::KeyF, ModifiersState::empty());
    near(editor.state.cam_target, editor.world(child).translation());
    assert_eq!(editor.depth(), 0);

    editor.app.world.entity_mut(child).insert(MeshRenderer::default());
    editor.state.scene_view_aspect.set(0.4);
    editor.key(KeyCode::KeyF, ModifiersState::empty());
    let narrow_distance = editor.state.cam_distance;
    let bounds = crate::mesh_inspector::resolve_mesh_meta(&editor.state, editor.app.world.get::<MeshRenderer>(child).unwrap().mesh_id);
    let matrix = editor.world(child).to_mat4();
    let camera = editor.state.build_scene_camera(0.4);
    for x in [bounds.aabb_min[0], bounds.aabb_max[0]] {
        for y in [bounds.aabb_min[1], bounds.aabb_max[1]] {
            for z in [bounds.aabb_min[2], bounds.aabb_max[2]] {
                let corner = matrix.transform_point3(Vec3::new(x, y, z));
                let clip = camera.proj * camera.view * corner.extend(1.0);
                assert!(clip.w > 0.0 && clip.x.abs() < clip.w && clip.y.abs() < clip.w, "corner clipped: {clip:?}");
            }
        }
    }
    editor.state.scene_view_aspect.set(2.0);
    editor.key(KeyCode::KeyF, ModifiersState::empty());
    assert!(editor.state.cam_distance < narrow_distance);
}

#[test]
fn align_and_move_shortcuts_respect_rotated_scaled_parent_and_undo() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", LocalTransform::from_trs(
        Vec3::new(-7.0, 4.0, 8.0), Quat::from_rotation_y(0.8) * Quat::from_rotation_x(0.2), Vec3::new(3.0, 0.7, 2.0),
    ));
    let initial = LocalTransform::from_trs(Vec3::new(1.0, -2.0, 3.0), Quat::from_rotation_x(0.2), Vec3::new(0.8, 1.0, 1.3));
    let child = editor.node("Camera", initial);
    editor.app.world.entity_mut(child).insert((ParentEntity(parent), Camera3D::default()));
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(child), &editor.app);
    editor.state.focus_panel = FocusPanel::Scene;
    editor.state.cam_yaw = -0.55;
    editor.state.cam_pitch = 0.42;
    let (expected_position, expected_rotation) = editor.state.scene_camera_pose();
    editor.key(KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::SHIFT);
    let aligned = editor.local(child);
    let world = editor.world(child);
    near(world.translation(), expected_position);
    let extracted = ExtractedCamera::from_component(editor.app.world.get::<Camera3D>(child).unwrap(), &world, 1.0, None);
    let inverse = extracted.view.inverse();
    near(inverse.transform_vector3(Vec3::NEG_Z), expected_rotation * Vec3::NEG_Z);
    near(inverse.transform_vector3(Vec3::Y), expected_rotation * Vec3::Y);
    assert_eq!(aligned.scale, initial.scale);
    assert_eq!(editor.depth(), 1);

    editor.key(KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::ALT);
    near(editor.world(child).translation(), editor.state.cam_target);
    assert_eq!(editor.local(child).rotation, aligned.rotation);
    assert_eq!(editor.depth(), 2);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.local(child), aligned);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.local(child), initial);
}

#[test]
fn scene_context_menu_moves_selected_child_and_escape_disarms_click_point() {
    let mut editor = Editor::new();
    editor.state.scene_is_2d = true;
    let parent = editor.node("Parent", LocalTransform::from_trs(
        Vec3::new(20.0, 0.0, 1.0), Quat::from_rotation_z(0.7), Vec3::new(2.0, 3.0, 1.0),
    ));
    let initial = LocalTransform::from_translation(Vec3::new(0.0, 0.0, 2.0));
    let child = editor.node("Selection", initial);
    editor.app.world.entity_mut(child).insert(ParentEntity(parent));
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(child), &editor.app);
    let tree = editor.tree();
    let view = find_rect(&tree, "scene_view").unwrap();
    let p = [view.x + view.width * 0.35, view.y + view.height * 0.45];
    editor.click(&tree, p, MouseButton::Right);
    let hit = editor.state.scene_ctx_point_2d.unwrap();
    assert_eq!(editor.state.selected, Some(child));
    let menu = editor.tree();
    let at = center(find_rect(&menu, "SceneCtx_MoveHere").unwrap());
    assert_eq!(hover_name(&menu, at[0], at[1]), "SceneCtx_MoveHere");
    editor.click(&menu, at, MouseButton::Left);
    near(editor.world(child).translation(), Vec3::new(hit.x, hit.y, 3.0));
    assert_eq!(editor.depth(), 1);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert!(editor.state.scene_ctx_point_2d.is_none());

    let tree = editor.tree();
    editor.click(&tree, p, MouseButton::Right);
    assert!(editor.state.scene_ctx_point_2d.is_some());
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(editor.state.scene_ctx_point_2d.is_none() && editor.state.scene_ctx_hit.is_none());
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.local(child), initial);
}

#[test]
fn disabled_and_inactive_meshes_do_not_obscure_front_or_back_picks() {
    let mut editor = Editor::new();
    let parent = editor.node("Front Parent", LocalTransform::IDENTITY);
    let front = editor.node("Front", LocalTransform::from_translation(Vec3::new(20.0, 0.0, 2.0)));
    let back = editor.node("Back", LocalTransform::from_translation(Vec3::new(20.0, 0.0, 0.0)));
    editor.app.world.entity_mut(front).insert((ParentEntity(parent), MeshRenderer::default()));
    editor.app.world.entity_mut(back).insert(MeshRenderer::default());
    editor.app.tick_edit_only();
    let tree = editor.tree();
    let at = center(find_rect(&tree, "scene_view").unwrap());
    editor.click(&tree, at, MouseButton::Left);
    assert_eq!(editor.state.selected, Some(front));

    editor.app.world.get_mut::<MeshRenderer>(front).unwrap().enabled = false;
    editor.click(&tree, at, MouseButton::Left);
    assert_eq!(editor.state.selected, Some(back));
    editor.app.world.get_mut::<MeshRenderer>(front).unwrap().enabled = true;
    editor.app.world.entity_mut(parent).insert(SceneActive(false));
    editor.state.select_entity(Some(front), &editor.app);
    editor.click(&tree, at, MouseButton::Right);
    assert_eq!(editor.state.scene_ctx_hit.map(|hit| hit.0), Some(back));
    assert_eq!(editor.state.selected, Some(front));
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(editor.state.scene_ctx_hit.is_none());
}


#[test]
fn create_here_uses_ground_projection_and_each_primitive_base() {
    let mut editor = Editor::new();
    editor.state.cam_target = Vec3::new(20.0, 0.0, 0.0);
    editor.state.cam_pitch = -0.5;
    let tree = editor.tree();
    let viewport = find_rect(&tree, "scene_view").unwrap();
    let at = center(viewport);
    for (command, mesh_id) in [("CreateCubeBtn", 0), ("CreatePlaneBtn", 2)] {
        let tree = editor.tree();
        editor.click(&tree, at, MouseButton::Right);
        assert!(editor.state.scene_ctx_hit.is_none());
        let point = editor.state.scene_ctx_ground.unwrap();
        near(point, editor.state.cam_target);

        let tree = editor.tree();
        let menu = center(find_rect(&tree, "MenuSub_scene-create").unwrap());
        editor.click(&tree, menu, MouseButton::Left);
        let tree = editor.tree();
        let item = center(find_rect(&tree, command).unwrap());
        assert_eq!(hover_name(&tree, item[0], item[1]), command);
        editor.click(&tree, item, MouseButton::Left);
        let primitive = editor.state.selected.unwrap();
        let (lower, _) = me_render::builtin_mesh_aabb(mesh_id);
        near(editor.world(primitive).translation(), point - Vec3::Y * lower[1]);
        assert!(editor.state.scene_ctx_ground.is_none());
        editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert!(editor.app.world.get_entity(primitive).is_err());
    }
}

#[test]
fn singular_parent_does_not_commit_an_invalid_view_pose() {
    let mut editor = Editor::new();
    let parent = editor.node("Collapsed Parent", LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(0.0, 1.0, 1.0)));
    let local = LocalTransform::from_translation(Vec3::ONE);
    let child = editor.node("Child", local);
    editor.app.world.entity_mut(child).insert(ParentEntity(parent));
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(child), &editor.app);
    editor.state.focus_panel = FocusPanel::Scene;
    editor.key(KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::SHIFT);
    editor.key(KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::ALT);
    assert_eq!(editor.local(child), local);
    assert_eq!(editor.depth(), 0);
}
