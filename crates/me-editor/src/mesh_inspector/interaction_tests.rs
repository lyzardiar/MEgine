use crate::{
    control_actions::handle_unity_command,
    controls::EditorInputController,
    controls_ctx::{hover_name, region_at},
    state::{CompKind, EditorState, FocusPanel, OpenMenu, PreviewMode},
    viewport_scene::build_preview_scene,
    workspace::{find_rect, layout_published_workspace},
};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use me_render::MeshRenderer;
use me_scene::TransactionLog;
use me_ui::{DockNode, DockTab, UiRect, UiTree, WidgetKind};
use winit::{dpi::PhysicalPosition, event::{ElementState, MouseButton, MouseScrollDelta}};

const VIEW: &str = "MaterialPreviewViewport";

struct Inspector {
    app: App,
    state: EditorState,
    input: EditorInputController,
}

impl Inspector {
    fn new() -> Self {
        let mut state = EditorState::default();
        state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("inspector", "Inspector", true)], active: 0 };
        state.dock.maximized = None;
        state.focus_panel = FocusPanel::Inspector;
        state.show_activity_bar = false;
        state.show_material_preview = true;
        state.preview_mode = PreviewMode::Mesh;
        Self { app: crate::build_editor_app(true), state, input: EditorInputController::default() }
    }

    fn select(&mut self, entity: Entity) {
        self.state.select_entity(Some(entity), &self.app);
    }

    fn tree(&mut self, height: f32) -> UiTree {
        layout_published_workspace(&mut self.app, &self.state, 1000.0, height)
    }

    fn button(&mut self, tree: &UiTree, phase: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, phase, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, tree: &UiTree, at: [f32; 2], expected: &str) {
        assert_eq!(hover_name(tree, at[0], at[1]), expected);
        self.input.cursor_px = at;
        self.button(tree, ElementState::Pressed);
        self.button(tree, ElementState::Released);
    }

    fn move_to(&mut self, tree: &UiTree, [x, y]: [f32; 2]) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
    }

    fn wheel(&mut self, tree: &UiTree, delta: MouseScrollDelta) {
        self.input.handle_wheel(delta, Some(tree), &mut self.state, &mut self.app);
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }
}

fn rect(tree: &UiTree, name: &str) -> UiRect {
    find_rect(tree, name).unwrap_or_else(|| panic!("missing node {name}"))
}

fn center(rect: UiRect) -> [f32; 2] {
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

#[path = "interaction_tests/material_routes.rs"]
mod material_routes;

#[test]
fn inspector_protected_component_remove_cannot_change_scene_or_history() {
    let mut ui = Inspector::new();
    let transform = LocalTransform { translation: [4.0, 2.0, 1.0], ..LocalTransform::IDENTITY };
    let mesh = MeshRenderer { mesh_id: 3, metallic: 0.65, base_color: [0.4, 0.3, 0.2, 1.0], ..Default::default() };
    let entity = ui.app.world.spawn((transform, WorldTransform::IDENTITY, mesh)).id();
    ui.select(entity);
    ui.state.scene_dirty = false;
    let history = ui.history();
    let unchanged = |ui: &Inspector| {
        assert_eq!(ui.app.world.get::<LocalTransform>(entity), Some(&transform));
        assert_eq!(ui.app.world.get::<MeshRenderer>(entity), Some(&mesh));
        assert_eq!(ui.history(), history);
        assert!(!ui.state.scene_dirty);
    };

    for (header, kind) in [("CompMenu_Transform", CompKind::Transform), ("CompMenu_Material", CompKind::Material)] {
        let tree = ui.tree(1100.0);
        let trigger = center(rect(&tree, header));
        ui.click(&tree, trigger, header);
        assert_eq!(ui.state.open_menu, OpenMenu::CompContext);
        assert_eq!(ui.state.context_comp, Some(kind));

        let menu = ui.tree(1100.0);
        assert!(find_rect(&menu, "CompCtx_Remove").is_none());
        let disabled = menu.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if text == "Remove Component" => menu.get(node.parent?),
            _ => None,
        }).expect("disabled Remove Component row");
        assert!(disabled.name.contains("_Disabled_"));
        ui.click(&menu, center(disabled.computed_rect), &disabled.name);
        unchanged(&ui);

        ui.state.close_menus();
        let tree = ui.tree(1100.0);
        ui.click(&tree, center(rect(&tree, header)), header);
        assert!(handle_unity_command("CompCtx_Remove", &mut ui.state, &mut ui.app, None));
        if kind == CompKind::Material {
            assert!(ui.state.status_message.contains("Material is part of Mesh Renderer"));
        }
        unchanged(&ui);
        ui.state.close_menus();
    }
}

#[test]
fn inspector_world_aabb_updates_rotated_scaled_child_bounds_from_the_scene() {
    let mut ui = Inspector::new();
    let parent = ui.app.world.spawn((
        LocalTransform {
            translation: [10.0, -3.0, 2.0],
            rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_4).to_array(),
            scale: [2.0, 3.0, 4.0],
            ..LocalTransform::IDENTITY
        },
        WorldTransform::IDENTITY,
    )).id();
    let child = ui.app.world.spawn((
        LocalTransform { translation: [1.0, 2.0, -1.0], scale: [2.0, 1.0, 0.5], ..LocalTransform::IDENTITY },
        ParentEntity(parent),
        WorldTransform::IDENTITY,
        MeshRenderer { mesh_id: 0, ..Default::default() },
    )).id();
    ui.select(child);
    let assert_bounds = |tree: &UiTree, expected: [f32; 6]| {
        let (_, node) = tree.iter().find(|(_, node)| node.name == "MrWorldBounds").expect("renderer bounds");
        let WidgetKind::Label { text, .. } = &node.kind else { panic!("bounds must be a label"); };
        let numbers: Vec<f32> = text.split(['(', ')', ',']).filter_map(|field| field.parse().ok()).collect();
        assert_eq!(numbers.len(), expected.len(), "{text}");
        for (shown, expected) in numbers.into_iter().zip(expected) {
            assert!((shown - expected).abs() < 0.006, "read {shown}, expected {expected}");
        }
    };

    ui.app.tick_edit_only();
    let s = std::f32::consts::FRAC_1_SQRT_2;
    assert_bounds(&ui.tree(900.0), [10.0 - 4.0 * s, -3.0 + 8.0 * s, -2.0, 7.0 * s, 7.0 * s, 2.0]);
    ui.app.world.get_mut::<LocalTransform>(parent).unwrap().rotation = Quat::IDENTITY.to_array();
    ui.app.tick_edit_only();
    assert_bounds(&ui.tree(900.0), [12.0, 3.0, -2.0, 4.0, 3.0, 2.0]);

    ui.app.world.get_mut::<MeshRenderer>(child).unwrap().mesh_id = u32::MAX;
    assert!(find_rect(&ui.tree(900.0), "MrWorldBounds").is_none());
}

#[test]
fn inspector_preview_pointer_orbit_clamps_pitch_and_survives_a_mesh_selection_change() {
    let mut ui = Inspector::new();
    let a = ui.app.world.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id: 0, ..Default::default() })).id();
    let b = ui.app.world.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id: 5, ..Default::default() })).id();
    ui.select(a);
    ui.state.scene_dirty = false;
    let history = ui.history();
    let scene_camera = (ui.state.cam_yaw, ui.state.cam_pitch, ui.state.cam_distance);
    let tree = ui.tree(900.0);
    let preview = rect(&tree, VIEW);
    let [x, y] = [preview.x + 20.0, preview.y + 30.0];
    assert_eq!(hover_name(&tree, x, y), VIEW);
    ui.move_to(&tree, [x, y]);
    ui.button(&tree, ElementState::Pressed);
    let first_yaw = ui.state.preview_yaw;
    ui.move_to(&tree, [x + 600.0, y - 400.0]);
    assert!(ui.state.preview_yaw - first_yaw > std::f32::consts::TAU);
    assert_eq!(ui.state.preview_pitch, -1.35);
    ui.move_to(&tree, [x + 600.0, y + 100.0]);
    assert_eq!(ui.state.preview_pitch, 1.35);
    let yaw = ui.state.preview_yaw;

    let draw = build_preview_scene(&ui.app, &ui.state, 1.0).draws[0].clone();
    assert_eq!(draw.mesh_id, 0);
    let pitch = ui.state.preview_pitch;
    let expected = Vec3::new(yaw.sin(), -pitch.sin() * yaw.cos(), pitch.cos() * yaw.cos());
    let direction = |draw: me_render::ExtractedMeshDraw| draw.model.transform_vector3(Vec3::Z).normalize();
    assert!(direction(draw).abs_diff_eq(expected, 1e-5));
    ui.button(&tree, ElementState::Released);
    ui.move_to(&tree, [x, y]);
    assert_eq!([ui.state.preview_yaw, ui.state.preview_pitch], [yaw, pitch]);
    ui.select(b);
    let next = build_preview_scene(&ui.app, &ui.state, 1.0).draws[0].clone();
    assert_eq!(next.mesh_id, 5);
    assert!(direction(next).abs_diff_eq(expected, 1e-5));
    assert_eq!((ui.state.cam_yaw, ui.state.cam_pitch, ui.state.cam_distance), scene_camera);
    assert_eq!(ui.app.world.get::<LocalTransform>(a), Some(&LocalTransform::IDENTITY));
    assert_eq!(ui.history(), history);
    assert!(!ui.state.scene_dirty);
}

#[test]
fn inspector_preview_wheel_zoom_clamps_distance_without_scrolling_the_body() {
    let mut ui = Inspector::new();
    let entity = ui.app.world.spawn((LocalTransform::IDENTITY, MeshRenderer { mesh_id: 0, ..Default::default() })).id();
    ui.select(entity);
    let tree = ui.tree(420.0);
    assert!(ui.state.scroll_max.get()[3] > 30.0);
    let preview = rect(&tree, VIEW);
    ui.input.cursor_px = center(preview);
    let distance = |ui: &Inspector| build_preview_scene(&ui.app, &ui.state, 1.0).camera.position.z;

    ui.wheel(&tree, MouseScrollDelta::LineDelta(0.0, 2.0));
    assert!((ui.state.preview_zoom - 0.8).abs() < 1e-5);
    assert!((distance(&ui) - 1.8).abs() < 1e-5);
    ui.wheel(&tree, MouseScrollDelta::LineDelta(0.0, 100.0));
    assert_eq!(ui.state.preview_zoom, 0.45);
    assert!((distance(&ui) - 1.0125).abs() < 1e-5);
    ui.wheel(&tree, MouseScrollDelta::LineDelta(0.0, -100.0));
    assert_eq!(ui.state.preview_zoom, 3.0);
    assert!((distance(&ui) - 6.75).abs() < 1e-5);
    assert_eq!(ui.state.insp_scroll, 0.0);

    ui.input.cursor_px = [preview.x + 2.0, preview.y + 2.0];
    assert_eq!(hover_name(&tree, ui.input.cursor_px[0], ui.input.cursor_px[1]), VIEW);
    ui.wheel(&tree, MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 20.0)));
    assert!((ui.state.preview_zoom - 2.85).abs() < 1e-5);
    let zoom = ui.state.preview_zoom;
    let body = rect(&tree, "InspectorBody");
    ui.input.cursor_px = center(body);
    assert_eq!(region_at(&tree, ui.input.cursor_px[0], ui.input.cursor_px[1], &[VIEW, "InspectorBody"]).as_deref(), Some("InspectorBody"));
    ui.wheel(&tree, MouseScrollDelta::LineDelta(0.0, -1.0));
    assert_eq!(ui.state.preview_zoom, zoom);
    assert!(ui.state.insp_scroll > 30.0);
}
