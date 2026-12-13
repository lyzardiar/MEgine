use super::*;
use actions::slicing::{CENTER, CENTER_KEY, FIELD, MULTIPLIER_KEY, MULTIPLIER_REVERT, NUMBER};
use me_scene::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, capture_scene_document, instantiate_linked_prefab};

const ERROR: &str = "UiImgPixelsPerUnitMultiplierError";
const CENTER_REVERT: &str = "RevertField_ui_image.fill_center";

fn click_at_width(f: &mut Fixture, id: &str, width: f32) {
    let tree = f.form(width);
    let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(&tree, point[0], point[1]), id);
    f.button(&tree, point, true);
    f.button(&tree, point, false);
}

fn draft(f: &mut Fixture, value: &str) {
    click_at_width(f, NUMBER, 200.0);
    assert_eq!(f.state.numeric_field.as_deref(), Some(FIELD));
    f.input.handle_ime_commit(value, &mut f.state);
}

fn set_mode(f: &mut Fixture, mode: SpriteDrawMode) {
    f.app.world.get_mut::<UiImage>(f.owner).unwrap().draw_mode = mode;
}

fn refresh_tab_order(f: &mut Fixture) {
    crate::workspace::build_editor_ui_tree(&me_ui::Theme::default(), &mut f.app, &f.state, 1000.0, 1200.0);
}

fn values(f: &Fixture) -> (bool, f32) { (f.image().fill_center, f.image().pixels_per_unit_multiplier) }

#[test]
fn image_slicing_click_tab_escape_and_history() {
    let mut f = Fixture::new();
    set_mode(&mut f, SpriteDrawMode::Sliced);
    let original = f.image().clone();
    let base = f.tx();
    for width in [200.0, 400.0] {
        let tree = f.form(width);
        let label = find_rect(&tree, "UiImgPixelsPerUnitMultiplierRow::lbl").unwrap();
        let number = find_rect(&tree, NUMBER).unwrap();
        assert_eq!(text(&tree, "UiImgFillCenterToggleRow::lbl"), "Fill Center");
        assert_eq!(text(&tree, "UiImgPixelsPerUnitMultiplierRow::lbl"), "Pixels Per Unit Multiplier");
        assert_eq!(text(&tree, &format!("{NUMBER}::Value")), "1");
        assert!(number.x + number.width <= width);
        if width == 200.0 {
            assert!(label.y + label.height <= number.y);
        } else {
            assert!(label.x + label.width <= number.x);
            assert!((label.y - number.y).abs() < 10.0);
        }
    }

    click_at_width(&mut f, CENTER, 200.0);
    assert_eq!(values(&f), (false, 1.0));
    assert_eq!(f.tx(), base + 1);
    refresh_tab_order(&mut f);
    f.key(KeyCode::Tab, None);
    assert_eq!(f.state.numeric_field.as_deref(), Some(FIELD));
    f.input.handle_ime_commit("2.75", &mut f.state);
    f.key(KeyCode::Tab, None);
    assert_eq!(f.state.focused_input, FocusedInput::None);
    assert_eq!(values(&f), (false, 2.75));
    assert_eq!(f.tx(), base + 2);

    draft(&mut f, "7");
    f.key(KeyCode::Escape, None);
    assert_eq!(values(&f), (false, 2.75));
    for invalid in ["NaN", "inf", "0.009999999", "100.0000001", "bad"] {
        draft(&mut f, invalid);
        f.key(KeyCode::Tab, None);
        assert_eq!(f.state.numeric_field.as_deref(), Some(FIELD));
        assert!(find_rect(&f.form(200.0), ERROR).is_some());
        assert_eq!(f.tx(), base + 2, "{invalid}");
        f.key(KeyCode::Escape, None);
    }

    draft(&mut f, "2.75");
    f.key(KeyCode::Enter, None);
    assert_eq!(f.tx(), base + 2);
    draft(&mut f, "99");
    f.input.modifiers = ModifiersState::CONTROL;
    f.key(KeyCode::KeyZ, None);
    assert_eq!(f.state.focused_input, FocusedInput::None);
    assert_eq!(values(&f), (false, 1.0));
    f.key(KeyCode::KeyY, None);
    assert_eq!(values(&f), (false, 2.75));
    f.input.modifiers = ModifiersState::empty();
    assert!(f.state.undo(&mut f.app).is_some());
    assert!(f.state.undo(&mut f.app).is_some());
    assert_eq!(f.image(), &original);
    assert!(f.state.redo(&mut f.app).is_some());
    assert!(f.state.redo(&mut f.app).is_some());
    assert_eq!(f.image(), &UiImage { fill_center: false, pixels_per_unit_multiplier: 2.75, ..original });
}

#[test]
fn image_slicing_rejects_stale_selection_mode_lock_and_play() {
    let mut f = Fixture::new();
    set_mode(&mut f, SpriteDrawMode::Tiled);
    let base = f.tx();
    draft(&mut f, "4");
    f.state.locked_entities.insert(f.canvas.to_bits());
    let tree = f.form(200.0);
    for id in [CENTER, NUMBER] {
        assert!(matches!(node(&tree, id).kind, WidgetKind::Panel));
        f.command(id);
    }
    f.key(KeyCode::Enter, None);
    assert_eq!(f.state.focused_input, FocusedInput::None);
    assert_eq!(values(&f), (true, 1.0));
    f.state.locked_entities.remove(&f.canvas.to_bits());

    draft(&mut f, "10");
    set_mode(&mut f, SpriteDrawMode::Sliced);
    f.key(KeyCode::Enter, None);
    assert_eq!(values(&f), (true, 1.0));

    draft(&mut f, "20");
    let peer = f.app.world.spawn((RectTransform::default(), UiImage { draw_mode: SpriteDrawMode::Sliced, ..Default::default() })).id();
    f.state.select_entity(Some(peer), &f.app);
    f.key(KeyCode::Enter, None);
    assert_eq!(values(&f), (true, 1.0));
    assert_eq!(f.app.world.get::<UiImage>(peer).unwrap().pixels_per_unit_multiplier, 1.0);
    f.state.select_entity(Some(f.owner), &f.app);

    draft(&mut f, "30");
    f.state.is_playing = true;
    f.key(KeyCode::Enter, None);
    f.command(CENTER);
    f.command(NUMBER);
    refresh_tab_order(&mut f);
    assert!(!f.state.canvas_tab_order.borrow().1.iter().any(|(name, _)| matches!(name.as_str(), CENTER | FIELD)));
    assert_eq!(f.state.focused_input, FocusedInput::None);
    assert_eq!(values(&f), (true, 1.0));
    assert_eq!(f.tx(), base);
    f.state.is_playing = false;

    for value in ["0.01", "100"] {
        draft(&mut f, value);
        f.key(KeyCode::Enter, None);
        assert_eq!(f.image().pixels_per_unit_multiplier, value.parse::<f32>().unwrap());
    }
    assert_eq!(f.tx(), base + 2);
    click_at_width(&mut f, CENTER, 200.0);
    for mode in [SpriteDrawMode::Simple, SpriteDrawMode::Filled] {
        set_mode(&mut f, mode);
        assert!(find_rect(&f.form(200.0), CENTER).is_none());
        assert!(find_rect(&f.form(200.0), NUMBER).is_none());
        f.command(CENTER);
        f.command(NUMBER);
        assert_eq!(values(&f), (false, 100.0));
    }
    set_mode(&mut f, SpriteDrawMode::Tiled);
    draft(&mut f, "80");
    f.app.world.get_mut::<UiImage>(f.owner).unwrap().render_texture_path = "assets/Probe.rendertexture.ron".into();
    assert!(find_rect(&f.form(200.0), CENTER).is_none());
    assert!(find_rect(&f.form(200.0), NUMBER).is_none());
    f.key(KeyCode::Enter, None);
    assert_eq!(values(&f), (false, 100.0));
    assert_eq!(f.tx(), base + 3);
}

#[test]
fn image_slicing_prefab_row_reverts_and_saved_hidden_values() {
    use me_asset::{AssetMeta, ImporterKind};

    const PREFAB: &str = "assets/ImageSlices.prefab.ron";
    const SCENE: &str = "assets/ImageSlices.mscene.ron";
    const NAME: &str = "Slicing Prefab";
    let staging = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let mut f = Fixture::new();
    f.state.project_root = staging.path().to_path_buf();
    f.state.assets_root = staging.path().join("assets");
    std::fs::create_dir(&f.state.assets_root).unwrap();

    let mut source = me_ecs::World::new();
    source.spawn((SceneName(NAME.into()), LocalTransform::IDENTITY, RectTransform::default(),
        UiImage { draw_mode: SpriteDrawMode::Tiled, ..Default::default() }));
    let document = capture_scene_document(&mut source, NAME);
    let prefab = PrefabAsset { schema_version: document.schema_version, name: document.name, entities: document.entities };
    let meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab);
    let path = staging.path().join(PREFAB);
    std::fs::write(&path, ron::ser::to_string(&prefab).unwrap()).unwrap();
    meta.write(&path).unwrap();
    let instance = instantiate_linked_prefab(&mut f.app.world, &prefab,
        PrefabSourceRef { guid: Some(meta.guid), path: PREFAB.into() }, me_base::Vec3::ZERO).unwrap()[0];
    f.app.world.entity_mut(instance).insert(ParentEntity(f.canvas));

    let path = staging.path().join(SCENE);
    crate::scene_document::save_scene_document(&path, SCENE, &capture_scene_document(&mut f.app.world, NAME)).unwrap();
    f.state.open_scene_document(&path, &mut f.app).unwrap();
    f.state.select_by_name(&mut f.app, NAME);
    f.owner = f.state.selected.unwrap();
    let base = f.tx();

    click_at_width(&mut f, CENTER, 200.0);
    draft(&mut f, "3");
    f.key(KeyCode::Enter, None);
    refresh_tab_order(&mut f);
    assert_eq!(values(&f), (false, 3.0));
    assert_eq!(f.tx(), base + 2);
    let keys = |f: &Fixture| f.app.world.get::<PrefabInstanceNode>(f.owner).unwrap().overridden_fields.clone();
    assert!(keys(&f).contains(CENTER_KEY) && keys(&f).contains(MULTIPLIER_KEY));

    click_at_width(&mut f, MULTIPLIER_REVERT, 200.0);
    assert_eq!(values(&f), (false, 1.0));
    assert!(!keys(&f).contains(MULTIPLIER_KEY));
    assert!(keys(&f).contains(CENTER_KEY));
    click_at_width(&mut f, CENTER_REVERT, 200.0);
    assert_eq!(values(&f), (true, 1.0));
    assert!(!keys(&f).contains(CENTER_KEY));
    assert_eq!(f.tx(), base + 4);
    assert!(f.state.undo(&mut f.app).is_some());
    assert!(f.state.undo(&mut f.app).is_some());
    assert_eq!(values(&f), (false, 3.0));

    f.command("CanvasPick_UiImgDrawModePickBtn_0");
    assert_eq!(f.image().draw_mode, SpriteDrawMode::Simple);
    assert!(find_rect(&f.form(200.0), CENTER_REVERT).is_none());
    assert!(find_rect(&f.form(200.0), MULTIPLIER_REVERT).is_none());
    f.state.save_current_scene(&mut f.app);
    assert!(!f.state.scene_dirty);
    f.state.open_scene_document(&path, &mut f.app).unwrap();
    f.state.select_by_name(&mut f.app, NAME);
    f.owner = f.state.selected.unwrap();
    assert_eq!(f.image().draw_mode, SpriteDrawMode::Simple);
    assert_eq!(values(&f), (false, 3.0));
    assert!(keys(&f).contains(CENTER_KEY) && keys(&f).contains(MULTIPLIER_KEY));
    f.command("CanvasPick_UiImgDrawModePickBtn_1");
    assert!(find_rect(&f.form(200.0), CENTER_REVERT).is_some());
    assert!(find_rect(&f.form(200.0), MULTIPLIER_REVERT).is_some());
}
