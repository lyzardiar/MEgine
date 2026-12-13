//! Screen coordinates come from the Scene overlay submitted to the compositor.
//! No test chooses a cursor by first asking the picker which axis it would hit.
use super::*;
use crate::controls::{ActiveDrag, EditorInputController};
use crate::keyboard::EditorKeyInput;
use crate::state::{ActiveModal, FocusPanel, HandlePivot, HandleSpace};
use me_ecs::SceneRecordId;
use me_project::StagingDir;
use me_scene::{SceneName, TransactionLog};
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState as Mods};

const TARGET: u64 = 731;
const OTHER: u64 = 732;

struct Editor {
    state: EditorState,
    input: EditorInputController,
    app: App,
}

impl Editor {
    fn open_project(root: &Path) -> Self {
        Self {
            state: EditorState::for_project(root.into(), root.join("assets")),
            app: crate::build_editor_shell_app(true),
            input: EditorInputController::default(),
        }
    }

    fn key(&mut self, code: KeyCode, mods: Mods) {
        self.input.update_gizmo_modifiers(mods, &mut self.state, &mut self.app);
        for pressed in [true, false] {
            let input = EditorKeyInput { code: Some(code), pressed, repeat: false, text: None };
            self.input.route_key(input, &mut self.state, &mut self.app, None);
        }
        self.input.update_gizmo_modifiers(Mods::empty(), &mut self.state, &mut self.app);
    }

    fn tree(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(
            &crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 1080.0,
        )
    }

    fn point(&mut self, tree: &UiTree, point: [f32; 2]) {
        self.input.handle_cursor_moved(point[0], point[1], Some(tree), &mut self.state, &mut self.app);
    }

    fn left(&mut self, tree: &UiTree, edge: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
    }

    fn pose(&mut self, id: u64) -> LocalTransform {
        let world = &mut self.app.world;
        let mut query = world.query::<(&SceneRecordId, &LocalTransform, &SceneName)>();
        let mut matching = query.iter(world).filter(|(record, _, _)| record.0 == id);
        let (_, pose, name) = matching.next().expect("saved stable ID");
        assert_eq!(name.0, "Ring target");
        assert!(matching.next().is_none());
        *pose
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

fn pixel(state: &EditorState, view: UiRect, world: Vec3) -> [f32; 2] {
    let camera = state.build_scene_camera(view.width / view.height);
    let ndc = (camera.proj * camera.view).project_point3(world);
    [
        (view.x + view.width * (1.0 + ndc.x) * 0.5).round(),
        (view.y + view.height * (1.0 - ndc.y) * 0.5).round(),
    ]
}

fn check_rotation(actual: LocalTransform, initial: LocalTransform, axis: GizmoAxis, degrees: f32, tolerance: f32) {
    assert_eq!(actual.translation, initial.translation);
    assert_eq!(actual.scale, initial.scale);
    let expected = Quat::from_axis_angle(axis.unit(), degrees.to_radians()) * initial.rotation_quat();
    let error = expected.angle_between(actual.rotation_quat()).to_degrees();
    assert!(error <= tolerance, "{axis:?}: expected {degrees} degrees, error {error} degrees");
}

fn rotate_save_reopen(axis: GizmoAxis, edge_on: bool) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/rotation-input");
    fs::create_dir_all(&base).unwrap();
    let project = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = project.path();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let mut editor = Editor::open_project(root);
    let initial = LocalTransform::from_trs(
        Vec3::new(1.25, 0.75, -0.5), Quat::from_rotation_y(0.37), Vec3::new(-0.75, 1.5, 2.0),
    );
    let other = LocalTransform::from_translation(Vec3::new(0.0, -2.0, 7.0));
    let spawn = |app: &mut App, id, pose| {
        app.world.spawn((SceneRecordId(id), SceneName("Ring target".into()), pose,
            WorldTransform::IDENTITY, me_render::MeshRenderer::default())).id()
    };
    let entity = spawn(&mut editor.app, TARGET, initial);
    spawn(&mut editor.app, OTHER, other);
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(entity), &editor.app);
    editor.key(KeyCode::Digit1, Mods::CONTROL);
    editor.state.scene_is_2d = false;
    editor.state.scene_is_iso = edge_on;
    editor.state.cam_target = initial.translation_vec();
    editor.state.cam_distance = 8.0;
    (editor.state.cam_yaw, editor.state.cam_pitch) = match (edge_on, axis) {
        (true, GizmoAxis::X) => (0.0, 0.0), // +Z view of the red YZ ring
        (true, GizmoAxis::Z) => (std::f32::consts::FRAC_PI_2, 0.0), // +X view of the blue XY ring
        _ => (0.71, -0.61),
    };
    editor.state.handle_pivot = HandlePivot::Pivot;
    editor.state.handle_space = HandleSpace::Global;
    editor.state.snap_enabled = false;
    editor.key(KeyCode::KeyS, Mods::CONTROL);
    let scene = editor.state.active_scene_path.clone().expect("first Ctrl+S created a scene");
    let saved = fs::read(&scene).unwrap();
    let sidecar = me_asset::AssetMeta::sidecar_path(&scene);
    let saved_meta = fs::read(&sidecar).unwrap();
    let history = editor.history();
    assert_eq!(editor.state.focus_panel, FocusPanel::Scene);
    assert!(!editor.state.scene_dirty);
    editor.key(KeyCode::KeyW, Mods::empty());
    assert_eq!(editor.state.gizmo_mode, GizmoMode::Translate);

    if axis == GizmoAxis::X {
        editor.key(KeyCode::KeyE, Mods::empty());
    } else {
        let tree = editor.tree();
        let button = crate::workspace::find_rect(&tree, "GizmoRotBtn").expect("Scene Rotate button");
        let at = [button.x + button.width * 0.5, button.y + button.height * 0.5];
        assert_eq!(crate::controls_ctx::hover_name(&tree, at[0], at[1]), "GizmoRotBtn");
        editor.point(&tree, at);
        editor.left(&tree, ElementState::Pressed);
        editor.left(&tree, ElementState::Released);
    }
    let cfg = crate::viewport_scene::overlay_cfg(&editor.app, &editor.state);
    assert_eq!(cfg.gizmo_mode, GizmoMode::Rotate);
    let origin = cfg.gizmo_origin.expect("visible transform handle");
    let radius = cfg.gizmo_scale * me_render::gizmo::AXIS_RING_RADIUS;
    let radial = cfg.gizmo_rotation * match axis {
        GizmoAxis::X => Vec3::new(0.0, 0.6, 0.8),
        GizmoAxis::Z => Vec3::new(0.8, 0.6, 0.0),
        _ => unreachable!(),
    };
    let tree = editor.tree();
    let view = crate::workspace::find_rect(&tree, "scene_view").unwrap();
    let degrees: f32 = if axis == GizmoAxis::X { 34.0 } else { -34.0 };
    let at = |state: &EditorState, degrees: f32| {
        let turned = Quat::from_axis_angle(axis.unit(), degrees.to_radians()) * radial;
        pixel(state, view, origin + turned * radius)
    };
    let start = at(&editor.state, 0.0);
    assert_eq!(crate::controls_ctx::hover_name(&tree, start[0], start[1]), "scene_view");
    editor.point(&tree, start);
    assert_eq!(editor.state.hovered_gizmo_axis, Some(axis));
    editor.left(&tree, ElementState::Pressed);
    assert!(matches!(&editor.input.active_drag, Some(ActiveDrag::Gizmo(d)) if d.owner == entity && d.axis == axis));
    for fraction in [0.5, 1.0] {
        let point = at(&editor.state, fraction * degrees);
        editor.point(&tree, point);
        check_rotation(editor.pose(TARGET), initial, axis, fraction * degrees, 2.0);
        assert_eq!(editor.history(), history);
    }
    // The pointer stays still while Ctrl snaps the final preview on the colored ring.
    editor.input.update_gizmo_modifiers(Mods::CONTROL, &mut editor.state, &mut editor.app);
    let snapped = editor.pose(TARGET);
    check_rotation(snapped, initial, axis, degrees.signum() * 30.0, 0.08);
    editor.left(&tree, ElementState::Released);
    assert!(editor.input.active_drag.is_none());
    assert_eq!(editor.pose(TARGET), snapped);
    assert_eq!(editor.history(), history + 1);
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.state.selected, Some(entity));
    assert_eq!(editor.pose(OTHER), other);

    editor.key(KeyCode::KeyZ, Mods::CONTROL);
    assert_eq!(editor.pose(TARGET), initial);
    assert_eq!(editor.history(), history);
    assert!(!editor.state.scene_dirty);
    editor.key(KeyCode::KeyY, Mods::CONTROL);
    assert_eq!(editor.pose(TARGET), snapped);
    assert_eq!(editor.history(), history + 1);
    assert!(editor.state.scene_dirty);
    assert_eq!(fs::read(&scene).unwrap(), saved);
    editor.key(KeyCode::KeyS, Mods::CONTROL);
    assert!(!editor.state.scene_dirty);
    assert_ne!(fs::read(&scene).unwrap(), saved);
    assert_eq!(fs::read(&sidecar).unwrap(), saved_meta);

    drop(editor);
    let mut reopened = Editor::open_project(root);
    reopened.state.refresh_assets();
    reopened.key(KeyCode::KeyO, Mods::CONTROL);
    assert_eq!(reopened.state.active_modal, ActiveModal::SceneOpen);
    reopened.key(KeyCode::Enter, Mods::empty());
    assert_eq!(reopened.state.active_modal, ActiveModal::None);
    assert_eq!(reopened.state.active_scene_path.as_ref(), Some(&scene));
    assert_eq!(reopened.pose(TARGET), snapped);
    assert_eq!(reopened.pose(OTHER), other);
}

#[test]
fn red_ring_keyboard_drag_history_and_scene_round_trip() {
    for edge_on in [false, true] { rotate_save_reopen(GizmoAxis::X, edge_on); }
}

#[test]
fn blue_ring_toolbar_drag_history_and_scene_round_trip() {
    for edge_on in [false, true] { rotate_save_reopen(GizmoAxis::Z, edge_on); }
}
