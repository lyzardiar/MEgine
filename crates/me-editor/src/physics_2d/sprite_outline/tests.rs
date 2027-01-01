use super::*;

fn rgba(rows: &[&str]) -> Vec<u8> {
    rows.iter().flat_map(|row| row.bytes().flat_map(|pixel| [0, 0, 0, if pixel == b'#' { 128 } else { 127 }])).collect()
}

#[test]
fn sprite_outline_crops_and_maps_concavity_with_pivot_offset_and_flips() {
    let alpha = rgba(&["######", "###..#", "##...#", "#....#", "######"]);
    let region = SpriteRegion { rect_px: [1, 1, 4, 3], pixels_per_unit: 2.0, pivot: [0.25, 0.75], border: [0.0; 4], filter_mode: Default::default() };
    let offset = [0.25, -0.125];
    let expected = [[-0.75, -0.5], [-0.25, -0.5], [-0.25, 0.0], [0.25, 0.0], [0.25, 0.5], [-0.75, 0.5]];
    assert_eq!(local_vertices(&alpha, [6, 5], region, [false; 2], offset).unwrap(), expected);
    let order = |mut points: Vec<[f32; 2]>| {
        points.sort_by(|a, b| a.partial_cmp(b).unwrap());
        points
    };
    for [x, y] in [[true, false], [false, true], [true, true]] {
        let flipped = local_vertices(&alpha, [6, 5], region, [x, y], offset).unwrap();
        let mirrored = expected.map(|[px, py]| [if x { 0.5 - px } else { px }, if y { -0.5 - py } else { py }]);
        assert_eq!(order(flipped), order(mirrored.to_vec()));
    }
}

#[test]
fn sprite_outline_extracts_multi_islands_diagonals_and_simplifies_over_64_corners() {
    let extract = |rows: &[&str]| {
        let [w, h] = [rows[0].len() as u32, rows.len() as u32];
        contours::boundaries(&rgba(rows), [w, h], [0, 0, w, h])
    };
    assert_eq!(extract(&["##", "##"]).unwrap(), vec![vec![[0, 0], [2, 0], [2, 2], [0, 2]]]);
    assert!(extract(&["..", ".."]).unwrap_err().contains("transparent"));

    // Two disconnected islands produce two deterministically ordered outer contours.
    let islands = extract(&["#.#"]).unwrap();
    assert_eq!(islands.len(), 2);
    assert_eq!(islands[0], [[0, 0], [1, 0], [1, 1], [0, 1]]);
    assert_eq!(islands[1], [[2, 0], [3, 0], [3, 1], [2, 1]]);

    // Larger island sorts before smaller island.
    let sized = extract(&["#.###", "..###"]).unwrap();
    assert_eq!(sized.len(), 2);
    assert_eq!(sized[0], [[2, 0], [5, 0], [5, 2], [2, 2]]);
    assert_eq!(sized[1], [[0, 0], [1, 0], [1, 1], [0, 1]]);

    // Enclosed hole is ignored while preserving the outer contour.
    assert_eq!(extract(&["###", "#.#", "###"]).unwrap(), vec![vec![[0, 0], [3, 0], [3, 3], [0, 3]]]);

    // Diagonal pixel touch separates deterministically into two clean contours.
    let diagonal = extract(&["#.", ".#"]).unwrap();
    assert_eq!(diagonal.len(), 2);
    assert_eq!(diagonal[0], [[0, 0], [1, 0], [1, 1], [0, 1]]);
    assert_eq!(diagonal[1], [[1, 1], [2, 1], [2, 2], [1, 2]]);

    // High-detail >64-corner contour extracts cleanly and simplifies to <= 64 valid vertices.
    let comb_rows = |teeth: usize| {
        let top = format!("{}#", "#.".repeat(teeth - 1));
        vec![top.clone(), "#".repeat(top.len())]
    };
    let rows17 = comb_rows(17);
    let refs17: Vec<&str> = rows17.iter().map(String::as_str).collect();
    assert_eq!(extract(&refs17).unwrap()[0].len(), 68);
    let region17 = SpriteRegion { rect_px: [0, 0, rows17[0].len() as u32, 2], pixels_per_unit: 1.0, pivot: [0.5, 0.5], border: [0.0; 4], filter_mode: Default::default() };
    let simplified = local_paths(&rgba(&refs17), [rows17[0].len() as u32, 2], region17, [false; 2], [0.0; 2]).unwrap();
    assert_eq!(simplified.len(), 1);
    assert!(simplified[0].len() <= MAX_POLYGON_VERTICES);
    assert!(validate_polygon(&simplified[0]).is_ok());

    // Multi-island sprite maps to MultiPolygon via ColliderShape2D::from_polygon_paths.
    let region_two = SpriteRegion { rect_px: [0, 0, 3, 1], pixels_per_unit: 1.0, pivot: [0.5, 0.5], border: [0.0; 4], filter_mode: Default::default() };
    let multi = local_paths(&rgba(&["#.#"]), [3, 1], region_two, [false; 2], [0.0; 2]).unwrap();
    assert_eq!(multi.len(), 2);
    assert!(matches!(ColliderShape2D::from_polygon_paths(multi), ColliderShape2D::MultiPolygon { paths } if paths.len() == 2));
}

#[test]
fn sprite_outline_inspector_creates_replaces_undoes_and_round_trips() {
    use crate::controls::EditorInputController;
    use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
    use me_ui::{UiStyle, UiTree, WidgetKind};
    use std::fs;
    use winit::event::{ElementState, MouseButton};

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let relative = "assets/Sheet.png";
    let path = stage.path().join(relative);
    image::RgbaImage::from_raw(6, 5, rgba(&["######", "###..#", "##...#", "#....#", "######"])).unwrap().save(&path).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 8;
    meta.sprite.pixels_per_unit = 2.0;
    meta.sprite.slices = vec![SpriteSlice { id: 7, name: "L".into(), rect_px: [1, 1, 4, 3], pivot: Some([0.25, 0.75]), border: None }];
    meta.write(&path).unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(stage.path().into(), assets);
    let entity = app.world.spawn(SpriteRenderer { sprite_guid: Some(meta.guid), sprite_path: relative.into(), sprite_slice_id: 7, ..Default::default() }).id();
    state.select_entity(Some(entity), &app);
    let inspector = |app: &App, state: &EditorState| {
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(400.0), height: Some(1000.0), ..Default::default() });
        tree.set_root(root);
        let panel = crate::inspector_panel::build_inspector(&mut tree, app, state, 400.0, 1000.0);
        tree.add_child(root, panel);
        tree.compute_layout(400.0, 1000.0);
        tree
    };
    let tree = inspector(&app, &state);
    let button = crate::workspace::find_rect(&tree, COMMAND).unwrap();
    let center = [button.x + button.width / 2.0, button.y + button.height / 2.0];
    assert_eq!(crate::controls_ctx::hover_name(&tree, center[0], center[1]), COMMAND);
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(center[0], center[1], Some(&tree), &mut state, &mut app);
    for action in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, action, &tree, &mut state, &mut app, None);
    }
    assert!(matches!(&app.world.get::<Collider2D>(entity).unwrap().shape, ColliderShape2D::Polygon { vertices } if vertices.len() == 6));
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<Collider2D>(entity).is_none());

    let original = Collider2D { shape: ColliderShape2D::Polygon { vertices: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].to_vec() },
        offset: [0.25, -0.125], is_sensor: true, density: 2.0, friction: 0.6, restitution: 0.3, collision_mask: 0x21, ..Default::default() };
    app.world.entity_mut(entity).insert(original.clone());
    assert!(inspector(&app, &state).iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Replace from Sprite")));
    assert!(super::super::handle_command(COMMAND, &mut state, &mut app));
    let generated = app.world.get::<Collider2D>(entity).unwrap().clone();
    assert_ne!(generated.shape, original.shape);
    assert_eq!(generated, Collider2D { shape: generated.shape.clone(), ..original.clone() });
    let effective = me_physics::effective_collider_2d(&generated, app.world.get::<me_ecs::LocalTransform>(entity).unwrap(), app.world.get::<me_ecs::WorldTransform>(entity).unwrap()).unwrap();
    assert_eq!(effective.center.to_array(), original.offset);
    assert!(matches!(effective.shape, ColliderShape2D::Polygon { vertices } if vertices.len() == 6));
    let scene = me_scene::capture_scene_document(&mut app.world, "Sprite outline");
    let id = me_scene::scene_record_id(&app.world, entity).unwrap();
    assert_eq!(scene.entities.iter().find(|record| record.stable_id == id).unwrap().collider_2d.as_ref(), Some(&generated));
    let encoded = me_scene::format::encode_scene_bin(&scene).unwrap();
    let saved = me_scene::format::decode_scene_bin(&encoded).unwrap();
    let mut restored = World::new();
    let entities = me_scene::format::try_restore_scene_snapshot(&mut restored, &saved).unwrap();
    assert_eq!(restored.get::<Collider2D>(entities[&id]), Some(&generated));

    let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
    assert!(super::super::handle_command(COMMAND, &mut state, &mut app));
    image::RgbaImage::new(6, 5).save(&path).unwrap();
    assert!(super::super::handle_command(COMMAND, &mut state, &mut app));
    assert!(state.status_message.contains("transparent"));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history);
    assert_eq!(app.world.get::<Collider2D>(entity), Some(&generated));
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<Collider2D>(entity), Some(&original));
}
