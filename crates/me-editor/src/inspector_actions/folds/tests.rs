use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput};
use me_ecs::LocalTransform;
use me_render::{LodGroup, MeshRenderer};
use me_scene::{CanvasScaler, RectTransform, TransactionLog, UiCanvas, UiImage};
use winit::{
    event::{ElementState, MouseButton},
    keyboard::KeyCode,
};

const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 680.0;

fn layout(state: &EditorState, app: &mut App) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, WIDTH, HEIGHT);
    tree.set_root(root);
    tree.compute_layout(WIDTH, HEIGHT);
    crate::menus::attach_active_popover(&mut tree, root, app, state, WIDTH, HEIGHT);
    tree.compute_layout(WIDTH, HEIGHT);
    tree
}

fn shows(tree: &UiTree, name: &str) -> bool {
    tree.iter().any(|(_, node)| node.name == name)
}

fn press(
    mouse: MouseButton,
    id: &str,
    tree: &UiTree,
    input: &mut EditorInputController,
    state: &mut EditorState,
    app: &mut App,
) {
    let rect = crate::workspace::find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    let [x, y] = input.cursor_px;
    assert_eq!(hover_name(tree, x, y), id);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(mouse, phase, tree, state, app, None);
    }
}

#[test]
fn inspector_allfolds_context_mouse_and_keyboard_cover_offscreen_component_roots() {
    let mut app = crate::build_editor_app(true);
    let owner = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            MeshRenderer::default(),
            LodGroup::default(),
            RectTransform::default(),
            UiCanvas::default(),
            CanvasScaler::default(),
            UiImage::default(),
        ))
        .id();
    let mut state = EditorState::default();
    let mut input = EditorInputController::default();
    state.select_entity(Some(owner), &app);
    state.audio.mixer_open = true;
    state.canvas_fields_folded.insert("Fold_RectAnchors");
    state.canvas_fields_folded.insert("Fold_UiText");
    let bodies = [
        "LodGroup_Fields",
        "Fold_RectBody",
        "Fold_CanvasBody",
        "Fold_CanvasScalerBody",
        "Fold_UiImageBody",
    ];
    let tree = layout(&state, &mut app);
    assert!(bodies.iter().all(|id| shows(&tree, id)));

    // Mesh precedes the Canvas sections. The component menu acts on roots below
    // the scroll clip as well as the header from which it was opened.
    press(
        MouseButton::Left,
        "CompMenu_MeshFilter",
        &tree,
        &mut input,
        &mut state,
        &mut app,
    );
    let menu = layout(&state, &mut app);
    press(
        MouseButton::Left,
        COLLAPSE,
        &menu,
        &mut input,
        &mut state,
        &mut app,
    );
    let folded = layout(&state, &mut app);
    assert!(bodies.iter().all(|id| !shows(&folded, id)));
    assert!(state.fold_mesh && state.fold_mesh_filter);
    assert!(state.audio.mixer_open);
    assert!(state.canvas_fields_folded.contains("Fold_RectAnchors"));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    assert!(!state.scene_dirty);

    press(
        MouseButton::Right,
        "Fold_MeshFilter",
        &folded,
        &mut input,
        &mut state,
        &mut app,
    );
    layout(&state, &mut app);
    for (key, expected) in [(KeyCode::End, COLLAPSE), (KeyCode::ArrowUp, EXPAND)] {
        input.route_key(
            EditorKeyInput { code: Some(key), pressed: true, repeat: false, text: None },
            &mut state, &mut app, None,
        );
        assert_eq!(state.menu_navigation.focus.as_deref(), Some(expected));
    }
    input.route_key(
        EditorKeyInput {
            code: Some(KeyCode::Enter),
            pressed: true,
            repeat: false,
            text: None,
        },
        &mut state,
        &mut app,
        None,
    );
    let expanded = layout(&state, &mut app);
    for id in bodies {
        assert!(shows(&expanded, id), "missing {id} after expanding by keyboard");
    }
    assert!(!state.fold_mesh && !state.fold_mesh_filter);
    assert!(state.audio.mixer_open);
    assert!(state.canvas_fields_folded.contains("Fold_RectAnchors"));
    assert!(state.canvas_fields_folded.contains("Fold_UiText"));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn inspector_allfolds_rejects_stale_target_and_handles_locked_read_only_canvas() {
    let mut app = crate::build_editor_app(true);
    let canvas = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            RectTransform::default(),
            UiCanvas::default(),
        ))
        .id();
    let other = app
        .world
        .spawn((LocalTransform::IDENTITY, LodGroup::default()))
        .id();
    let mut state = EditorState::default();
    state.select_entity(Some(canvas), &app);
    layout(&state, &mut app);
    assert!(right_click(&mut state, &app, "Fold_Canvas"));
    state.select_entity(Some(other), &app);
    layout(&state, &mut app);
    assert!(command(COLLAPSE, &mut state, &app));
    assert!(!state.fold_transform);
    assert!(
        !state
            .canvas_fields_folded
            .contains(crate::inspector_lod_group::HEADER)
    );

    state.select_entity(Some(canvas), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(canvas);
    state.locked_entities.insert(canvas.to_bits());
    state.select_entity(Some(other), &app);
    state.is_playing = true;
    state.is_paused = true;
    let canvas_tree = layout(&state, &mut app);
    assert!(shows(&canvas_tree, "Fold_CanvasBody"));
    assert!(right_click(&mut state, &app, "Fold_Canvas"));
    assert!(command(COLLAPSE, &mut state, &app));
    assert!(!shows(&layout(&state, &mut app), "Fold_CanvasBody"));
    assert!(
        !state
            .canvas_fields_folded
            .contains(crate::inspector_lod_group::HEADER)
    );
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    assert!(!state.scene_dirty);
}

#[test]
fn inspector_allfolds_lod_menu_keeps_layout_actions_when_read_only() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let lod = app
        .world
        .spawn((LocalTransform::IDENTITY, LodGroup::default()))
        .id();
    state.select_entity(Some(lod), &app);
    state.locked_entities.insert(lod.to_bits());
    layout(&state, &mut app);
    assert!(crate::inspector_lod_group::command(
        crate::inspector_lod_group::MENU,
        &mut state,
        &mut app
    ));
    let entries = crate::inspector_lod_group::entries(&state, &app);
    for (action, available) in [
        (EXPAND, true),
        (COLLAPSE, true),
        (crate::inspector_lod_group::REMOVE, false),
    ] {
        assert!(entries.iter().any(|row| matches!(row, MenuEntry::Item { id, enabled, .. } if id == action && *enabled == available)));
    }
    assert!(command(COLLAPSE, &mut state, &app));
    assert!(
        state
            .canvas_fields_folded
            .contains(crate::inspector_lod_group::HEADER)
    );
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}
