use super::*;
use crate::controls::EditorInputController;
use me_ecs::{LocalTransform, SceneRecordId};
use me_scene::TransactionLog;
use me_ui::{UiStyle, WidgetKind};
use std::path::Path;

struct Inspector {
    app: App,
    state: EditorState,
    input: EditorInputController,
    base: Entity,
    targets: [Entity; 2],
    original: CameraStack2D,
}

impl Inspector {
    fn new() -> Self {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        let camera = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
        let targets = [9011, 9012].map(|id| app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(id), camera)).id());
        let original = CameraStack2D { enabled: true, base_layer_mask: 64, overlays: vec![
            CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: targets[0], stable_id: 9011 }, layer_mask: 2 },
            CameraStackOverlay2D { camera: RuntimeEntityBinding::Missing(9999), layer_mask: 17 },
            CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: targets[1], stable_id: 9012 }, layer_mask: 128 },
        ] };
        let base = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(9010), camera, original.clone())).id();
        state.select_entity(Some(base), &app);
        state.scene_dirty = false;
        Self { app, state, input: Default::default(), base, targets, original }
    }

    fn tree(&self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(380.0), height: Some(900.0),
            clip_children: true, ..Default::default() });
        tree.set_root(root);
        clear_layout(&self.state);
        build(&mut tree, &self.app, &self.state, root, self.base, 380.0);
        tree.compute_layout(380.0, 900.0);
        if decorate(&mut tree, root, &self.app, &self.state, [380.0, 900.0]) {
            tree.compute_layout(380.0, 900.0);
        }
        tree
    }

    fn move_to(&mut self, tree: &UiTree, [x, y]: [f32; 2]) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
    }

    fn edge(&mut self, tree: &UiTree, button: MouseButton, edge: ElementState) {
        self.input.handle_mouse_button(button, edge, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, tree: &UiTree, id: &str) {
        self.move_to(tree, control_center(tree, id));
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.edge(tree, MouseButton::Left, edge);
        }
    }

    fn assert_rows(&self, indices: &[usize], undo: usize) {
        let stack = self.app.world.get::<CameraStack2D>(self.base).unwrap();
        assert_eq!(stack.overlays, indices.iter().map(|&index| self.original.overlays[index].clone()).collect::<Vec<_>>());
        assert_eq!((stack.enabled, stack.base_layer_mask), (self.original.enabled, self.original.base_layer_mask));
        assert_eq!(self.app.world.resource::<TransactionLog>().undo_len(), undo);
    }
}

fn control_center(tree: &UiTree, id: &str) -> [f32; 2] {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, x, y), id);
    [x, y]
}

#[test]
fn camera_stack_overlay_controls_reorder_delete_undo_and_reopen() {
    let mut editor = Inspector::new();
    let tree = editor.tree();
    editor.click(&tree, &format!("{UP}1"));
    editor.assert_rows(&[1, 0, 2], 1);
    let tree = editor.tree();
    editor.click(&tree, &format!("{DOWN}0"));
    editor.assert_rows(&[0, 1, 2], 2);

    let tree = editor.tree();
    let start = control_center(&tree, &format!("{DRAG}0"));
    editor.move_to(&tree, start);
    editor.edge(&tree, MouseButton::Left, ElementState::Pressed);
    editor.move_to(&tree, [start[0] + 5.0, start[1]]);
    assert!(find_rect(&editor.tree(), "CameraStack2D_InsertLine").is_none());

    let last = find_rect(&tree, &format!("{ROW}2")).unwrap();
    let end = [start[0], last.y + last.height * 0.8];
    editor.move_to(&tree, end);
    assert!(find_rect(&editor.tree(), "CameraStack2D_InsertLine").is_some());
    editor.assert_rows(&[0, 1, 2], 2);
    editor.edge(&tree, MouseButton::Right, ElementState::Pressed);
    editor.edge(&tree, MouseButton::Left, ElementState::Released);
    editor.assert_rows(&[0, 1, 2], 2);

    let tree = editor.tree();
    editor.move_to(&tree, control_center(&tree, &format!("{DRAG}0")));
    editor.edge(&tree, MouseButton::Left, ElementState::Pressed);
    editor.move_to(&tree, end);
    let tree = editor.tree();
    editor.edge(&tree, MouseButton::Left, ElementState::Released);
    editor.assert_rows(&[1, 2, 0], 3);
    let tree = editor.tree();
    editor.click(&tree, &format!("{REMOVE}1"));
    editor.assert_rows(&[1, 0], 4);
    assert!(editor.state.scene_dirty);
    for camera in editor.targets { assert!(editor.app.world.get::<Camera3D>(camera).is_some()); }

    for (rows, undo) in [(&[1, 2, 0][..], 3), (&[0, 1, 2][..], 2), (&[1, 0, 2][..], 1), (&[0, 1, 2][..], 0)] {
        editor.state.undo(&mut editor.app).unwrap();
        editor.assert_rows(rows, undo);
    }
    for _ in 0..4 { editor.state.redo(&mut editor.app).unwrap(); }
    editor.assert_rows(&[1, 0], 4);

    let doc = me_scene::capture_scene_document(&mut editor.app.world, "Camera stack");
    let path = Path::new("Camera stack.mscene.ron");
    let data = me_scene::format::prepare_scene_ron_save(path, &doc).unwrap().unwrap();
    let (doc, _) = me_scene::format::load_scene_ron_bytes_with_diagnostics(path, data.as_bytes()).unwrap();
    let mut reopened = crate::build_editor_shell_app(true);
    let restored = me_scene::restore_scene_snapshot(&mut reopened.world, &doc);
    let stack = reopened.world.get::<CameraStack2D>(restored[&9010]).unwrap();
    assert_eq!(stack.overlays, [
        CameraStackOverlay2D { camera: RuntimeEntityBinding::Missing(9999), layer_mask: 17 },
        CameraStackOverlay2D { camera: RuntimeEntityBinding::Entity { entity: restored[&9011], stable_id: 9011 }, layer_mask: 2 },
    ]);
    assert_eq!((stack.enabled, stack.base_layer_mask), (true, 64));
    assert!(reopened.world.get::<Camera3D>(restored[&9012]).is_some());
}

#[test]
fn camera_stack_row_controls_ignore_stale_order_and_owner() {
    let mut editor = Inspector::new();
    let tree = editor.tree();
    editor.app.world.get_mut::<CameraStack2D>(editor.base).unwrap().overlays.swap(0, 1);
    editor.click(&tree, &format!("{REMOVE}1"));
    editor.assert_rows(&[1, 0, 2], 0);
    assert!(!editor.state.scene_dirty);

    let camera = *editor.app.world.get::<Camera3D>(editor.base).unwrap();
    let other = editor.app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(9020), camera, editor.original.clone())).id();
    editor.state.select_entity(Some(other), &editor.app);
    editor.click(&tree, &format!("{DOWN}0"));
    assert_eq!(editor.app.world.get::<CameraStack2D>(other), Some(&editor.original));
    editor.assert_rows(&[1, 0, 2], 0);
    assert!(!editor.state.scene_dirty);
}
