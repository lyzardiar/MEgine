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
    let bounds = crate::mesh_inspector::resolve_mesh_meta(&editor.state, editor.app.world.get::<MeshRenderer>(child).unwrap().mesh_id).unwrap();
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

fn assert_frame_contains(state: &EditorState, aspect: f32, points: impl IntoIterator<Item = Vec3>) {
    let camera = state.build_scene_camera(aspect);
    for point in points {
        let clip = camera.proj * camera.view * point.extend(1.0);
        assert!(clip.w > 0.0 && clip.x.abs() < clip.w && clip.y.abs() < clip.w
            && clip.z >= 0.0 && clip.z <= clip.w, "frame clipped world corner {point:?}: {clip:?}");
    }
}

#[test]
fn frame_selected_fits_a_large_rotated_child_in_perspective_and_iso() {
    let mut editor = Editor::new();
    let parent = editor.node("Large parent", LocalTransform::from_trs(Vec3::new(280.0, 25.0, -30.0),
        Quat::from_rotation_y(0.43), Vec3::new(900.0, 6.0, 480.0)));
    let child = editor.node("Large child", LocalTransform::from_trs(Vec3::new(1.0, 2.0, -1.0),
        Quat::from_rotation_z(0.4), Vec3::new(0.5, 2.0, 1.2)));
    editor.app.world.entity_mut(child).insert((ParentEntity(parent), MeshRenderer::default()));
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(child), &editor.app);
    editor.state.focus_panel = FocusPanel::Scene;
    let world = editor.world(child).to_mat4();
    let (lower, upper) = me_render::builtin_mesh_aabb(0);
    let corners = std::array::from_fn::<_, 8, _>(|corner| world.transform_point3(Vec3::from_array(std::array::from_fn(|axis|
        if corner & (1 << axis) == 0 { lower[axis] } else { upper[axis] }))));
    for iso in [false, true] {
        editor.state.scene_is_iso = iso;
        editor.state.scene_view_aspect.set(0.16);
        editor.key(KeyCode::KeyF, ModifiersState::empty());
        assert!(editor.state.cam_distance > 250.0);
        assert_frame_contains(&editor.state, 0.16, corners);
    }
    assert_eq!(editor.depth(), 0);
}

#[test]
fn frame_selected_uses_parent_chain_without_a_child_world_transform() {
    let mut editor = Editor::new();
    let parent_pose = LocalTransform::from_trs(Vec3::new(4.0, -2.0, 12.0), Quat::from_rotation_y(0.8), Vec3::new(2.0, 3.0, 8.0));
    let parent = editor.app.world.spawn((SceneName("Parent".into()), parent_pose)).id();
    let local = Vec3::new(1.0, 2.0, 3.0);
    let child = editor.app.world.spawn((SceneName("Child camera".into()), ParentEntity(parent),
        LocalTransform::from_translation(local), Camera3D::default())).id();
    editor.state.select_entity(Some(child), &editor.app);
    assert!(crate::control_actions::handle_unity_command("InspFocusBtn", &mut editor.state, &mut editor.app, None));
    near(editor.state.cam_target, parent_pose.to_affine().transform_point3(local));
    assert_eq!(editor.depth(), 0);
}

#[test]
fn frame_selected_overlay_right_click_uses_scene_ratio_and_preserves_rotation_handles() {
    use me_scene::{CanvasRenderMode, RectTransform, UiCanvas, UiImage};
    let mut editor = Editor::new();
    editor.state.scene_is_2d = true;
    let canvas = editor.node("Overlay canvas", LocalTransform::IDENTITY);
    editor.app.world.entity_mut(canvas).insert(UiCanvas { render_mode: CanvasRenderMode::ScreenSpaceOverlay, ..Default::default() });
    let node = editor.node("Wide overlay", LocalTransform::IDENTITY);
    editor.app.world.entity_mut(node).insert((ParentEntity(canvas), RectTransform {
        size_delta: [1100.0, 190.0], anchored_position: [360.0, 160.0], rotation_degrees: 33.0, ..Default::default()
    }, UiImage::default()));
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(node), &editor.app);
    let tree = build_editor_ui_tree(&build_ide_theme(), &mut editor.app, &editor.state, 1000.0, 1900.0);
    let view = find_rect(&tree, "scene_view").unwrap();
    assert!((editor.state.scene_view_aspect.get() - view.width / view.height).abs() < 1e-6);
    editor.click(&tree, center(view), MouseButton::Right);
    let menu = build_editor_ui_tree(&build_ide_theme(), &mut editor.app, &editor.state, 1000.0, 1900.0);
    let command = menu.iter().find(|(_, row)| row.name == "InspFocusBtn"
        && row.parent.and_then(|parent| menu.get(parent)).is_some_and(|card| card.name == "ActivePopoverMenu")).unwrap().1;
    let at = center(command.computed_rect);
    editor.click(&menu, at, MouseButton::Left);

    let frame = crate::rect_tool::viewport_frame(&mut editor.app, view, &editor.state);
    let rect = frame.node(node).unwrap().local_rect;
    for corner in crate::rect_tool_projection::corners(rect) {
        let p = crate::rect_tool_projection::node_point(&frame, node, corner, None).unwrap();
        assert!(view.contains(p.x, p.y), "overlay corner {p:?} outside {view:?}");
    }
    let (edge, rotation) = crate::rect_tool_projection::rotation_handle(&frame, node, rect, None).unwrap();
    assert!(((rotation - edge).length() - 18.0).abs() < 0.01 && view.contains(rotation.x, rotation.y));
    assert_eq!(editor.app.world.get::<RectTransform>(node).unwrap().rotation_degrees, 33.0);
    assert_eq!(editor.depth(), 0);
}

#[test]
fn frame_selected_large_2d_sprite_uses_world_corners_and_keeps_depth() {
    let mut editor = Editor::new();
    editor.state.scene_is_2d = true;
    editor.state.scene_view_aspect.set(0.18);
    let parent = editor.node("Sprite parent", LocalTransform::from_trs(Vec3::new(25.0, -51.0, 24.0),
        Quat::from_rotation_z(0.5), Vec3::new(1100.0, 550.0, 2.0)));
    let sprite = editor.node("Large sprite", LocalTransform::from_translation(Vec3::new(0.5, 0.0, 3.0)));
    editor.app.world.entity_mut(sprite).insert((ParentEntity(parent), me_render::SpriteRenderer::default()));
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(sprite), &editor.app);
    editor.state.focus_panel = FocusPanel::Scene;
    editor.key(KeyCode::KeyF, ModifiersState::empty());
    let world = editor.world(sprite).to_mat4();
    near(editor.state.cam_target, world.w_axis.truncate());
    assert!(editor.state.cam_distance > 250.0);
    assert_frame_contains(&editor.state, 0.18, [Vec3::new(-0.5, -0.5, 0.0), Vec3::new(0.5, -0.5, 0.0),
        Vec3::new(-0.5, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.0)].map(|point| world.transform_point3(point)));
    assert_eq!(editor.depth(), 0);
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
    let rect = find_rect(&tree, "scene_view").unwrap();
    let pick = super::pick_scene_mesh(&mut editor.app, &editor.state, at, rect, None);
    assert_eq!(pick.map(|h| h.entity), Some(back));
    let overlay = crate::viewport_scene::overlay_cfg(&editor.app, &editor.state);
    assert!(overlay.gizmo_origin.is_none() && overlay.selection_model.is_none() && overlay.selection_aabb.is_none());
    editor.click(&tree, at, MouseButton::Left);
    assert_eq!(editor.state.selected, Some(back));
    editor.app.world.get_mut::<MeshRenderer>(front).unwrap().enabled = true;
    editor.app.world.entity_mut(parent).insert(SceneActive(false));
    editor.state.select_entity(Some(front), &editor.app);
    assert!(crate::viewport_scene::overlay_cfg(&editor.app, &editor.state).gizmo_origin.is_none());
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

#[test]
fn scene_placement_front_plane_and_import_transaction_preserve_drop_points() {
    let mut editor = Editor::new();
    let tree = editor.tree();
    let view = find_rect(&tree, "scene_view").unwrap();
    let middle = center(view);
    let pixels = [[middle[0] - 80.0, middle[1]], [middle[0] + 80.0, middle[1]]];
    let points = pixels.map(|px| placement_point(&mut editor.app, &editor.state, px, view, None).unwrap());
    assert!(points[0].x < editor.state.cam_target.x && points[1].x > editor.state.cam_target.x);
    assert!(points.iter().all(|point| point.z.abs() < 0.0002));

    editor.click(&tree, pixels[0], MouseButton::Right);
    near(editor.state.scene_ctx_front.unwrap(), points[0]);
    let tree = editor.tree();
    editor.click(&tree, center(find_rect(&tree, "MenuSub_scene-create").unwrap()), MouseButton::Left);
    let tree = editor.tree();
    editor.click(&tree, center(find_rect(&tree, "CreateCubeBtn").unwrap()), MouseButton::Left);
    near(editor.world(editor.state.selected.unwrap()).translation(), points[0]);
    assert!(editor.state.scene_ctx_front.is_none());

    let parent = editor.node("Model parent", LocalTransform::from_trs(Vec3::new(2.0, 3.0, 4.0), Quat::from_rotation_y(0.71), Vec3::new(2.0, 3.0, 4.0)));
    editor.app.tick_edit_only();
    let translation = local_placement(&editor.app.world, Some(parent), Some(points[1])).unwrap();
    let op = me_scene::SceneOp::SpawnGltfModel { name: "Placed model".into(), mesh: MeshRenderer::default(), skin: None,
        parent: Some(parent), triangle_count: 0, translation };
    let spawned = editor.state.commit_tx(&mut editor.app, me_scene::TransactionBatch { label: "Place model".into(), ops: vec![op] }).unwrap()[0];
    near(editor.world(spawned).translation(), points[1]);
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.app.world.get_entity(spawned).is_err());
    editor.state.redo(&mut editor.app).unwrap();
    let model = editor.app.world.query::<(Entity, &SceneName)>().iter(&editor.app.world).find(|(_, name)| name.0 == "Placed model").unwrap().0;
    near(editor.world(model).translation(), points[1]);
    assert_eq!(editor.app.world.get::<ParentEntity>(model).unwrap().0, parent);
}

#[test]
fn scene_placement_prefab_release_uses_root_pivot_and_keeps_children() {
    let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let project = stage.path().canonicalize().unwrap();
    let asset = me_asset::create_prefab_asset(&project, "assets/Placed.prefab.ron", br#"(schema_version: 114, name: "Placed", entities: [
        (stable_id: 1, name: "Placed Root", tag: "", translation: (7.0,3.0,-2.0), rotation: (0.0,0.0,0.0,1.0), scale: (2.0,3.0,4.0)),
        (stable_id: 2, name: "Placed Child", tag: "", parent_id: Some(1), translation: (1.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0)),
    ])"#).unwrap();
    let mut editor = Editor::new();
    editor.state.project_root = project.clone();
    editor.state.assets_root = project.join("assets");
    editor.state.current_dir = editor.state.assets_root.clone();
    let tree = editor.tree();
    let view = find_rect(&tree, "scene_view").unwrap();
    let at = [view.x + view.width * 0.7, view.y + view.height * 0.45];
    let expected = placement_point(&mut editor.app, &editor.state, at, view, None).unwrap();
    editor.input.active_drag = Some(crate::controls::ActiveDrag::SpriteAsset { source: None, path: asset.path, key: None, folder: false,
        deferred_click: None, inspector: None, start: [0.0, 0.0], moved: true });
    editor.input.cursor_px = at;
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    let root = editor.state.selected.unwrap();
    let child = editor.app.world.query::<(Entity, &ParentEntity)>().iter(&editor.app.world).find(|(_, parent)| parent.0 == root).unwrap().0;
    near(editor.world(root).translation(), expected);
    near(editor.world(child).translation(), expected + Vec3::X * 2.0);
    assert_eq!(editor.depth(), 1);
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.app.world.get_entity(root).is_err() && editor.app.world.get_entity(child).is_err());
    editor.state.redo(&mut editor.app).unwrap();
    let root = editor.app.world.query::<(Entity, &SceneName)>().iter(&editor.app.world).find(|(_, name)| name.0 == "Placed Root").unwrap().0;
    near(editor.world(root).translation(), expected);
}

#[test]
fn scene_pick_surface_sphere_empty_corner_reveals_back_then_clears_selection() {
    for mode_2d in [false, true] {
        let mut editor = Editor::new();
        editor.state.scene_is_2d = mode_2d;
        let target = editor.state.cam_target;
        let sphere = editor.node("Sphere", LocalTransform::from_translation(target));
        let back = editor.node("Backing", LocalTransform::from_trs(
            target - Vec3::Z, Quat::IDENTITY, Vec3::splat(2.0),
        ));
        editor.app.world.entity_mut(sphere).insert(MeshRenderer { mesh_id: 1, ..Default::default() });
        editor.app.world.entity_mut(back).insert(MeshRenderer { mesh_id: 5, ..Default::default() });
        editor.app.tick_edit_only();
        let tree = editor.tree();
        let vp = find_rect(&tree, "scene_view").unwrap();
        let camera = editor.state.build_scene_camera(vp.width / vp.height);
        let project = |offset: Vec3| {
            let p = camera.proj * camera.view * (target + offset).extend(1.0);
            [vp.x + (1.0 + p.x / p.w) * vp.width * 0.5, vp.y + (1.0 - p.y / p.w) * vp.height * 0.5]
        };
        // Keep clear of the positive XY translation handle while the sphere is selected.
        let corner = project(Vec3::new(-0.43, -0.43, 0.0));
        editor.click(&tree, project(Vec3::new(0.04, 0.08, 0.0)), MouseButton::Left);
        assert_eq!(editor.state.selected, Some(sphere));
        editor.click(&tree, corner, MouseButton::Left);
        assert_eq!(editor.state.selected, Some(back));
        editor.state.toggle_entity_selection(sphere, &editor.app);
        assert!(editor.state.multi_selected());
        editor.state.hidden_entities.insert(back.to_bits());
        editor.click(&tree, corner, MouseButton::Left);
        assert_eq!(editor.state.selected, None);
        assert!(!editor.state.multi_selected());
        assert_eq!(editor.depth(), 0);
    }
}

#[test]
fn scene_pick_surface_sprite_atlas_hole_respects_flip_rect_and_blank_clicks() {
    use me_render::{SpriteRenderer, SpriteTexture, sprite_assets::SpriteReference};
    let mut editor = Editor::new();
    editor.state.scene_is_2d = true;
    editor.state.cam_distance = 5.0;
    let target = editor.state.cam_target;
    let back = editor.node("Solid", LocalTransform::from_translation(target));
    let front = editor.node("Cutout", LocalTransform::from_translation(target));
    editor.app.world.entity_mut(back).insert(SpriteRenderer::default());
    let reference = SpriteReference { guid: None, path: "assets/sheet.png".into(), slice_id: 7 };
    editor.app.world.entity_mut(front).insert(SpriteRenderer {
        sprite_path: reference.path.clone(), sprite_slice_id: reference.slice_id,
        order_in_layer: 8, ..Default::default()
    });
    let texture = SpriteTexture {
        texture_size: [8, 6], rect_px: [3, 1, 4, 4], pixels_per_unit: 4.0,
        filter: me_gpu::QuadFilter::Nearest, ..Default::default()
    };
    let mut alpha = vec![255u8; 48];
    alpha[2 * 8 + 4] = 0; // (1,1) inside the slice
    editor.state.sorting_scene.samples.publish(&reference, texture, alpha.into());
    editor.app.tick_edit_only();
    let tree = editor.tree();
    let vp = find_rect(&tree, "scene_view").unwrap();
    let at = |x, y| crate::rect_tool::screen_at(&editor.state, target + Vec3::new(x, y, 0.0), vp).to_array();
    let hole = at(-0.125, 0.125);
    let flipped = at(0.125, -0.125);
    editor.click(&tree, flipped, MouseButton::Left);
    assert_eq!(editor.state.selected, Some(front));
    editor.state.show_gizmos = true;
    editor.state.set_rect_tool(true);
    editor.click(&tree, hole, MouseButton::Left);
    assert_eq!(editor.state.selected, Some(back));
    editor.state.set_rect_tool(false);
    editor.state.show_gizmos = false;
    {
        let mut sprite = editor.app.world.get_mut::<SpriteRenderer>(front).unwrap();
        sprite.flip_x = true;
        sprite.flip_y = true;
    }
    editor.app.tick_edit_only();
    editor.click(&tree, hole, MouseButton::Left);
    assert_eq!(editor.state.selected, Some(front));
    editor.state.locked_entities.insert(back.to_bits());
    editor.click(&tree, flipped, MouseButton::Left);
    assert_eq!(editor.state.selected, None);
    assert_eq!(editor.depth(), 0);
}

#[test]
fn scene_pick_surface_sprite_tiled_sliced_and_invalid_alpha_fallback() {
    use me_base::{SpriteDrawMode, SpriteTileMode, Vec2};
    use me_render::{SpriteRenderer, SpriteTexture, sprite_assets::SpriteReference};
    let mut editor = Editor::new();
    let entity = editor.node("Tiles", LocalTransform::from_trs(
        Vec3::new(20.0, 1.0, 0.0), Quat::from_rotation_z(0.51), Vec3::new(-1.2, 0.75, 1.0),
    ));
    let reference = SpriteReference { guid: None, path: "assets/slice.png".into(), slice_id: 9 };
    editor.app.world.entity_mut(entity).insert(SpriteRenderer {
        sprite_path: reference.path.clone(), sprite_slice_id: reference.slice_id,
        size: Some([6.0, 2.0]), draw_mode: SpriteDrawMode::Tiled, ..Default::default()
    });
    let texture = SpriteTexture {
        texture_size: [2, 2], rect_px: [0, 0, 2, 2], pixels_per_unit: 1.0,
        pivot: [0.0, 1.0], filter: me_gpu::QuadFilter::Nearest, ..Default::default()
    };
    editor.state.sorting_scene.samples.publish(&reference, texture, vec![0u8, 1, 255, 255].into());
    editor.app.tick_edit_only();
    let model = editor.world(entity).to_mat4();
    let hit = |editor: &Editor, x| crate::sorting_group_gizmos::pick_sprite(
        &editor.app, &editor.state, model.transform_point3(Vec3::new(x, -0.5, 0.0)).truncate(),
    );
    for mode in [SpriteTileMode::Continuous, SpriteTileMode::Adaptive] {
        editor.app.world.get_mut::<SpriteRenderer>(entity).unwrap().tile_mode = mode;
        editor.app.tick_edit_only();
        assert_ne!(hit(&editor, 4.5), Some(entity));
        assert_eq!(hit(&editor, 5.5), Some(entity));
    }
    editor.app.world.get_mut::<SpriteRenderer>(entity).unwrap().draw_mode = SpriteDrawMode::Sliced;
    editor.app.tick_edit_only();
    assert_ne!(hit(&editor, 1.5), Some(entity));
    assert_eq!(hit(&editor, 4.5), Some(entity));
    editor.state.sorting_scene.samples.publish(&reference, texture, vec![0u8].into());
    assert_eq!(hit(&editor, 1.5), Some(entity));
    assert_eq!(crate::sorting_group_gizmos::pick_sprite(&editor.app, &editor.state, Vec2::splat(f32::NAN)), None);
    editor.app.world.get_mut::<SpriteRenderer>(entity).unwrap().color[3] = 0.0;
    editor.app.tick_edit_only();
    assert_ne!(hit(&editor, 1.5), Some(entity));
}
