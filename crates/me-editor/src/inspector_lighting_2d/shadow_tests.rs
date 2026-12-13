use super::*;
use crate::control_actions::handle_unity_command;
use crate::lighting_2d_geometry::caster_issue;
use crate::theme_ext::build_ide_theme;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_base::{AssetGuid, Quat, SpriteDrawMode};
use me_ecs::LocalTransform;
use me_render::{SpriteTexture, sprite_assets::SpriteReference};
use me_scene::TransactionLog;

fn command(app: &mut App, state: &mut EditorState, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "unrouted {id}");
}

fn setup() -> (App, EditorState, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    command(&mut app, &mut state, "Create_ShadowCaster2D");
    let entity = state.selected.unwrap();
    let guid = Some(AssetGuid::from_hash(b"caster fixture"));
    app.world.entity_mut(entity).insert(SpriteRenderer {
        sprite_guid: guid, sprite_slice_id: 3, draw_mode: SpriteDrawMode::Tiled,
        size: Some([4.0, 8.0]), flip_x: true, flip_y: true, ..Default::default()
    });
    state.lighting_sprite_textures.insert(entity, (
        SpriteReference { guid, slice_id: 3, path: String::new() },
        SpriteTexture { texture_size: [16; 2], rect_px: [0, 0, 16, 16], pivot: [0.25, 0.75], ..Default::default() },
    ));
    (app, state, entity)
}

#[test]
fn shadow_match_and_polygon_respect_pivot_slice_and_undo() {
    let (mut app, mut state, entity) = setup();
    let shape = |app: &App| app.world.get::<ShadowCaster2D>(entity).unwrap().shape.clone();
    let before = app.world.resource::<TransactionLog>().undo_len();
    app.world.get_mut::<SpriteRenderer>(entity).unwrap().sprite_slice_id = 4;
    command(&mut app, &mut state, "Btn_Shadow2dMatchSprite");
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before);
    app.world.get_mut::<SpriteRenderer>(entity).unwrap().sprite_slice_id = 3;
    command(&mut app, &mut state, "Btn_Shadow2dMatchSprite");
    let matched = ShadowShape2D::Rect { size: [4.0, 8.0], offset: [1.0, -2.0] };
    assert_eq!(shape(&app), matched);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + 1);
    state.undo(&mut app);
    assert_eq!(shape(&app), ShadowShape2D::default());
    state.redo(&mut app);
    assert_eq!(shape(&app), matched);
    command(&mut app, &mut state, "Pick_Shadow2dShape_2");
    let unit = shape(&app);
    command(&mut app, &mut state, "Btn_Shadow2dFromSprite");
    assert_eq!(shape(&app), ShadowShape2D::Polygon {
        vertices: vec![[-1.0, -6.0], [3.0, -6.0], [3.0, 2.0], [-1.0, 2.0]],
    });
    state.undo(&mut app);
    assert_eq!(shape(&app), unit);
}

#[test]
fn shadow_bounds_inspector_reports_transform_and_restores_after_undo() {
    let (mut app, mut state, entity) = setup();
    let ui = |app: &mut App, state: &EditorState| build_editor_ui_tree(&build_ide_theme(), app, state, 1600.0, 900.0);
    command(&mut app, &mut state, "Pick_Shadow2dShape_1");
    app.world.get_mut::<LocalTransform>(entity).unwrap().rotation = Quat::from_rotation_x(0.4).to_array();
    app.tick_edit_only();
    let tree = ui(&mut app, &state);
    assert!(find_rect(&tree, "Shadow2dBoundsIssue").is_some());
    assert!(find_rect(&tree, "Lbl_Shadow2dSpriteBounds").is_none());
    assert!(find_rect(&tree, "Btn_Shadow2dFlatten").is_some());
    command(&mut app, &mut state, "Btn_Shadow2dFlatten");
    app.tick_edit_only();
    assert!(find_rect(&ui(&mut app, &state), "Lbl_Shadow2dSpriteBounds").is_some());
    state.undo(&mut app);
    app.tick_edit_only();
    assert!(find_rect(&ui(&mut app, &state), "Shadow2dBoundsIssue").is_some());
    app.world.get_mut::<SpriteRenderer>(entity).unwrap().enabled = false;
    assert!(find_rect(&ui(&mut app, &state), "Shadow2dSourceText").is_some());
    app.world.get_mut::<LocalTransform>(entity).unwrap().scale = [100.0; 3];
    app.world.get_mut::<LocalTransform>(entity).unwrap().rotation = Quat::IDENTITY.to_array();
    app.tick_edit_only();
    let small = ShadowCaster2D { shape: ShadowShape2D::Rect { size: [0.0005; 2], offset: [0.0; 2] }, ..Default::default() };
    assert_eq!(caster_issue(&state, &app.world, entity, &small), None);
}
