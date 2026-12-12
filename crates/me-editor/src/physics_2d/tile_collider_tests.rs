//! Native command routing, transactional edits and scene/Prefab persistence.

use super::*;
use me_ecs::{ParentEntity, tilemap::{Grid2D, Tilemap}};
use me_physics::{CompositeCollider2D, TileColliderGeometryMode, TilemapCollider2D};

fn layer(app: &mut App, grid: Entity, name: &str) -> Entity {
    app.world.spawn((Tilemap::default(), LocalTransform::IDENTITY, ParentEntity(grid), SceneName(name.into()))).id()
}

fn command(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None), "{id}");
}

#[test]
fn tile_collider_menus_target_their_owners_and_recheck_restrictions() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let grid = app.world.spawn((LocalTransform::IDENTITY, Grid2D::default())).id();
    let selected = layer(&mut app, grid, "Selected");
    let inspected = layer(&mut app, grid, "Inspected");
    state.select_entity(Some(selected), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(inspected);
    state.open_menu = OpenMenu::AddComponent;
    assert!(crate::component_search::text(&mut state, "Tilemap Collider 2D"));
    assert_eq!(crate::component_search::focused(&state, &app).as_deref(), Some(tile_collider::ADD));
    command(&mut state, &mut app, tile_collider::ADD);
    assert!(app.world.get::<TilemapCollider2D>(inspected).is_some());
    assert!(app.world.get::<TilemapCollider2D>(selected).is_none());
    assert_eq!(tile_collider::add_hint(&state, &app, Some(inspected)), "Already added");

    state.open_menu = OpenMenu::Component;
    let MenuEntry::Submenu { children, .. } = component_menu(&state, &app) else { unreachable!() };
    let id = children.into_iter().find_map(|entry| match entry {
        MenuEntry::Item { id, label, enabled: true, .. } if label == "Tilemap Collider 2D" => Some(id),
        _ => None,
    }).unwrap();
    state.close_menus();
    command(&mut state, &mut app, &id);
    assert!(app.world.get::<TilemapCollider2D>(selected).is_some());
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<TilemapCollider2D>(selected).is_none());
    assert_eq!(tile_collider::add_hint(&state, &app, Some(grid)), "Requires a Tilemap layer");
    app.world.entity_mut(selected).insert(CompositeCollider2D::default());
    command(&mut state, &mut app, &id);
    assert!(app.world.get::<TilemapCollider2D>(selected).is_none());

    state.is_playing = true;
    command(&mut state, &mut app, "P2TileTrigger");
    command(&mut state, &mut app, "P2RemoveTilemapCollider");
    state.is_playing = false;
    state.locked_entities.insert(inspected.to_bits());
    command(&mut state, &mut app, "P2TileTrigger");
    assert_eq!(app.world.get::<TilemapCollider2D>(inspected), Some(&TilemapCollider2D::default()));
}

#[test]
fn tile_collider_mask_and_numeric_drafts_survive_normal_edits_without_crossing_owners() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let grid = app.world.spawn((LocalTransform::IDENTITY, Grid2D::default())).id();
    let owner = layer(&mut app, grid, "Tiles");
    let other = layer(&mut app, grid, "Other");
    app.world.entity_mut(owner).insert(Collider2D::default());
    state.select_entity(Some(owner), &app);
    command(&mut state, &mut app, tile_collider::ADD);
    command(&mut state, &mut app, "P2TileOutlines");
    command(&mut state, &mut app, "CanvasEdit_P2_TileOffset_1");
    state.numeric_draft = "-0.75".into();
    assert!(commit_field(&mut state, &mut app, true));
    command(&mut state, &mut app, "CanvasEdit_P2_TileFriction_0");
    state.numeric_draft = "0.8".into();
    assert!(commit_field(&mut state, &mut app, true));
    command(&mut state, &mut app, "CanvasEdit_P2_TileRestitution_0");
    state.numeric_draft = "0.25".into();
    assert!(commit_field(&mut state, &mut app, true));
    command(&mut state, &mut app, "P2TileTrigger");
    for id in [tile_collider::MASK, "P2PopupNothing", "P2PopupLayer_31", "P2PopupApply"] {
        assert!(popup_press(id, &mut state, &mut app));
    }
    let expected = TilemapCollider2D { geometry_mode: TileColliderGeometryMode::OutlinePolylines, offset: [0.0, -0.75],
        is_sensor: true, collision_mask: 1 << 31, friction: 0.8, restitution: 0.25, ..Default::default() };
    assert_eq!(app.world.get::<TilemapCollider2D>(owner), Some(&expected));
    let tree = {
        let mut tree = me_ui::UiTree::new();
        crate::inspector_panel::build_inspector(&mut tree, &app, &state, 300.0, 620.0);
        tree
    };
    for id in ["Fold_TilemapCollider2D", "P2TileEnabled", "P2TileOutlines", "P2TileTrigger", "P2TileMask",
        "CanvasEdit_P2_TileOffset_1", "P2RemoveTilemapCollider"] {
        assert!(tree.iter().any(|(_, node)| node.name == id), "{id}");
    }
    assert_eq!(app.world.get::<Collider2D>(owner).unwrap().collision_mask, u32::MAX);
    assert!(popup_press(tile_collider::MASK, &mut state, &mut app));
    assert!(popup_press("P2PopupNothing", &mut state, &mut app));
    state.selected = Some(other);
    assert!(popup_press("P2PopupApply", &mut state, &mut app));
    assert_eq!(app.world.get::<TilemapCollider2D>(owner), Some(&expected));
    state.selected = Some(owner);
    command(&mut state, &mut app, "CanvasEdit_P2_TileOffset_0");
    state.numeric_draft = "10".into();
    state.selected = Some(other);
    assert!(commit_field(&mut state, &mut app, true));
    state.selected = Some(owner);
    command(&mut state, &mut app, "P2RemoveTilemapCollider");
    assert!(app.world.get::<TilemapCollider2D>(owner).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<TilemapCollider2D>(owner), Some(&expected));
    state.redo(&mut app).unwrap();
    assert!(app.world.get::<TilemapCollider2D>(owner).is_none());
    state.undo(&mut app).unwrap();

    let scene = me_scene::capture_scene_document(&mut app.world, "Tiles");
    let id = me_scene::scene_record_id(&app.world, owner).unwrap();
    let serialized = ron::to_string(&scene).unwrap();
    let loaded = ron::from_str(&serialized).unwrap();
    let mut restored = World::new();
    let entities = me_scene::format::try_restore_scene_snapshot(&mut restored, &loaded).unwrap();
    assert_eq!(restored.get::<TilemapCollider2D>(entities[&id]), Some(&expected));
}

#[test]
fn tile_collider_prefab_edits_track_only_the_linked_instance() {
    use me_scene::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let grid = app.world.spawn((LocalTransform::IDENTITY, Grid2D::default())).id();
    let template = layer(&mut app, grid, "Tiles");
    app.world.entity_mut(template).insert(TilemapCollider2D::default());
    let scene = me_scene::capture_scene_document(&mut app.world, "Tiles");
    let ids = [grid, template].map(|entity| me_scene::scene_record_id(&app.world, entity).unwrap());
    let prefab = PrefabAsset { schema_version: scene.schema_version, name: "Tiles".into(),
        entities: ids.map(|id| scene.entities.iter().find(|record| record.stable_id == id).unwrap().clone()).to_vec() };
    let source = PrefabSourceRef { guid: None, path: "assets/Tiles.prefab.ron".into() };
    let owner = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, me_base::Vec3::ZERO).unwrap()[1];
    state.select_entity(Some(owner), &app);
    command(&mut state, &mut app, "P2TileOutlines");
    assert!(app.world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains("tilemap_collider_2d.geometry_mode"));
    assert_eq!(app.world.get::<TilemapCollider2D>(template), Some(&TilemapCollider2D::default()));
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.is_empty());
    state.selected_asset = Some("assets/Tiles.prefab.ron".into());
    state.focus_panel = FocusPanel::Project;
    command(&mut state, &mut app, "P2TileOutlines");
    assert_eq!(app.world.get::<TilemapCollider2D>(owner), Some(&TilemapCollider2D::default()));
}
