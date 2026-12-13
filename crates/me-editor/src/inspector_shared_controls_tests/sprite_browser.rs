use super::*;

#[test]
fn canvas_inspector_sprite_search_bind_clear() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let image = p.tree();
    near(rect(&image, "CanvasEdit_RectPosX").y, rect(&image, "CanvasEdit_RectPosY").y);
    near(rect(&image, "CanvasEdit_RectWidth").y, rect(&image, "CanvasEdit_RectHeight").y);
    near(rect(&image, "OpenColor_UiImage").x, rect(&image, "UiImgSpritePickBtn").x);
    p.click("UiImgSpritePickBtn");
    p.click("SpriteBrowserScene");
    p.key(KeyCode::KeyH, ModifiersState::empty(), Some("hero_sentinel"));
    let node = p.tree();
    let name = node.iter().find(|(_, n)| n.accessible_label.as_deref() == Some("hero_sentinel.png")).unwrap().1.name.clone();
    p.click(&name);
    assert!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_path.ends_with("hero_sentinel.png"));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyN, ModifiersState::empty(), Some("none"));
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_path.is_empty());
}

#[test]
fn sprite_browser_native_search_selection_composition_and_grid_focus() {
    use winit::event::Ime;
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    p.state.game_window_focus(&mut p.app, true);
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyA, ModifiersState::empty(), Some("old query"));
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowserSearch::selection").is_some());
    p.state.sync_replay_ime(&mut p.app);
    p.state.route_native_ime(&mut p.app, Ime::Preedit("猫".into(), Some((3, 3))));
    p.tap(KeyCode::Enter);
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowserSearch::preedit").is_some());
    p.state.route_native_ime(&mut p.app, Ime::Commit("猫xy".into()));
    p.tap(KeyCode::Home);
    p.tap(KeyCode::Delete);
    p.key(KeyCode::ArrowRight, ModifiersState::SHIFT, None);
    p.key(KeyCode::KeyB, ModifiersState::empty(), Some("熊"));
    assert!(matches!(&node(&p.tree(), "SpriteBrowserSearch::value").kind, WidgetKind::TextInput {value, ..} if value == "熊y"));
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowser::empty").is_some());
    p.tap(KeyCode::Tab);
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowserSearch::caret").is_none());
    p.tap(KeyCode::Delete);
    p.tap(KeyCode::Escape);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
}

#[test]
fn sprite_browser_scene_sprite_swap_shows_only_the_referenced_slice() {
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let path = "sprite-atlas-pixel-perfect/Textures/Panel.png";
    let index = p.state.asset_index.iter().position(|entry| entry.path.ends_with(path)).unwrap();
    let sprite = me_scene::CanvasSpriteRef { guid: None, path: p.state.rel_path(&p.state.asset_index[index].path), slice_id: 3 };
    let mut button = me_scene::UiButton::default();
    button.sprites.hovered = Some(sprite.clone());
    p.app.world.spawn((LocalTransform::default(), button));
    let transient = me_scene::UiText { inline_sprite_bindings: vec![me_scene::InlineSpriteBinding {
        key: "transient".into(), sprite: me_scene::InlineSpriteRef { slice_id: 0, ..sprite.clone() }, ..Default::default()
    }], ..Default::default() };
    let inline_owner = p.app.world.spawn((LocalTransform::default(), me_scene::TransientSceneEntity, transient)).id();
    p.click("UiImgSpritePickBtn");
    p.click("SpriteBrowserScene");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    let name = format!("CanvasPick_UiImgSpritePickBtn_{index}-3::thumbnail");
    let tree = p.tree();
    let thumb = rect(&tree, &name);
    let ids: Vec<_> = tree.iter().filter_map(|(_, n)| match &n.kind {
        WidgetKind::ViewportSlot { view_id, .. } if crate::inspector_2d::sprite_browser::slot(*view_id) => Some(*view_id),
        _ => None,
    }).collect();
    assert_eq!(ids.len(), 1);
    let reference = crate::inspector_2d::sprite_browser::reference(&p.state, ids[0]).unwrap();
    assert_eq!((reference.path, reference.slice_id), (sprite.path, 3));
    p.click("SpriteBrowserZoom");
    assert!(rect(&p.tree(), &name).width > thumb.width);
    p.click("SpriteBrowserZoomOut");
    near(rect(&p.tree(), &name).width, thumb.width);
    p.tap(KeyCode::Escape);
    p.app.world.entity_mut(inline_owner).remove::<me_scene::TransientSceneEntity>();
    p.click("UiImgSpritePickBtn");
    p.click("SpriteBrowserScene");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    let tree = p.tree();
    assert!(crate::workspace::find_rect(&tree, &format!("CanvasPick_UiImgSpritePickBtn_{index}::thumbnail")).is_some());
    assert!(crate::workspace::find_rect(&tree, &name).is_some());
}

#[test]
fn sprite_browser_identity_stale_clicks_and_enter_preserve_image_and_history() {
    use me_asset::{AssetMeta, ImporterKind, SpriteMode};
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, path) = isolated_identity_sprite(&mut p);
    let mut meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let slice = meta.sprite.add_slice("Corner".into(), [0, 0, 8, 8]).unwrap();
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    let index = p.state.asset_index.iter().position(|entry| entry.path == path).unwrap();
    let whole = format!("CanvasPick_UiImgSpritePickBtn_{index}");
    let cell = format!("{whole}-{slice}");
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let history = p.history();
    p.click("UiImgSpritePickBtn");
    let old = p.tree();
    meta.guid = me_base::AssetGuid::from_hash(b"external replacement");
    meta.write(&path).unwrap();
    // No refresh yet: the old index still agrees, the sidecar does not.
    p.click_point(&old, center(rect(&old, &whole)), &whole);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.state.refresh_assets();
    p.click("UiImgSpritePickBtn");
    let current = p.tree();
    p.click_point(&old, center(rect(&old, &cell)), &cell);
    assert_eq!(p.history(), history);
    assert!(crate::inspector_2d::sprite_browser::active(&p.state));
    meta.sprite.slices[0].rect_px = [8, 8, 8, 8];
    meta.write(&path).unwrap();
    p.click_point(&current, center(rect(&current, &cell)), &cell);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.state.refresh_assets();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyC, ModifiersState::empty(), Some("Corner"));
    // The same slice ID and name survived; a new pivot constitutes a changed region.
    meta.sprite.slices[0].pivot = Some([0.25, 0.75]);
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyC, ModifiersState::empty(), Some("Corner"));
    p.state.refresh_assets(); // An unchanged identity survives an unrelated refresh.
    p.tap(KeyCode::Enter);
    let assigned = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap();
    assert_eq!((assigned.sprite_guid, assigned.sprite_slice_id), (Some(meta.guid), slice));
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
}

#[test]
fn sprite_browser_renderer_rejects_stale_sidecars_and_undoes_bind_and_clear() {
    use me_asset::{AssetMeta, ImporterKind, SpriteMode};
    let scene = "assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron";
    let mut p = Probe::new(368.0, "GemWest_FlipX", Some(scene));
    let (_project, path) = isolated_identity_sprite(&mut p);
    let mut meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let slice = meta.sprite.add_slice("Corner".into(), [0, 0, 8, 8]).unwrap();
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    let index = p.state.asset_index.iter().position(|entry| entry.path == path).unwrap();
    let cell = format!("CanvasPick_SpriteAssetPickBtn_{index}-{slice}");
    let before = p.sprite().clone();
    let history = p.history();

    let mut replaced = meta.clone();
    replaced.guid = me_base::AssetGuid::from_hash(b"replacement sprite");
    let mut renumbered = meta.clone();
    renumbered.sprite.slices.clear();
    assert_ne!(renumbered.sprite.add_slice("Corner".into(), [0, 0, 8, 8]).unwrap(), slice);
    let mut duplicate = meta.clone();
    duplicate.sprite.add_slice("Other".into(), [8, 0, 8, 8]).unwrap();
    duplicate.sprite.slices[1].id = slice;

    // Keep the index and visible choice unchanged while the on-disk sidecar changes.
    for changed in [replaced, renumbered, duplicate] {
        for keyboard in [false, true] {
            p.click("SpriteAssetPickBtn");
            p.key(KeyCode::KeyC, ModifiersState::empty(), Some("Corner"));
            let tree = p.tree();
            let point = center(rect(&tree, &cell));
            changed.write(&path).unwrap();
            p.state.status_message.clear();
            if keyboard {
                p.tap(KeyCode::Enter);
            } else {
                p.click_point(&tree, point, &cell);
            }
            assert!(p.state.status_message.contains("Refresh Project and reopen Select Sprite"));
            assert!(!crate::inspector_2d::sprite_browser::active(&p.state));
            assert_eq!(p.sprite(), &before);
            assert_eq!(p.history(), history);
            assert!(!p.state.scene_dirty);
            meta.write(&path).unwrap();
        }
    }

    p.state.refresh_assets();
    p.click("SpriteAssetPickBtn");
    p.key(KeyCode::KeyC, ModifiersState::empty(), Some("Corner"));
    p.tap(KeyCode::Enter);
    let mut bound = before.clone();
    bound.sprite_guid = Some(meta.guid);
    bound.sprite_path = "assets/sprite.png".into();
    bound.sprite_slice_id = slice;
    assert_eq!(p.sprite(), &bound);
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.click("SpriteAssetPickBtn");
    p.click("CanvasPick_SpriteAssetPickBtn_none");
    assert!(p.sprite().sprite_guid.is_none() && p.sprite().sprite_path.is_empty());
    assert_eq!(p.sprite().sprite_slice_id, 0);
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.sprite(), &bound);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.sprite(), &before);
}

#[test]
fn sprite_browser_identity_missing_known_meta_is_not_recreated_but_first_import_is_allowed() {
    use me_asset::{AssetMeta, ImporterKind};
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, path) = isolated_identity_sprite(&mut p);
    let meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    meta.write(&path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&path);
    p.state.refresh_assets();
    let history = p.history();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("sprite.png"));
    std::fs::remove_file(&sidecar).unwrap();
    p.tap(KeyCode::Enter);
    assert!(!sidecar.exists());
    assert_eq!(p.history(), history);

    p.state.refresh_assets();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("sprite.png"));
    p.tap(KeyCode::Enter);
    assert_eq!(AssetMeta::read(&path, "assets/sprite.png", ImporterKind::Sprite).unwrap().guid, meta.guid);
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_guid, Some(meta.guid));
    assert_eq!(p.history().0, history.0 + 1);
}

#[test]
fn canvas_image_sprite_picker_keeps_only_unique_nonempty_regions_and_regular_sources() {
    use me_asset::{AssetMeta, ImporterKind, SpriteMode};
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, path) = isolated_identity_sprite(&mut p);
    let assets = path.parent().unwrap();
    let mut meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let keep = meta.sprite.add_slice("Keep".into(), [0, 0, 8, 8]).unwrap();
    let duplicate = meta.sprite.add_slice("First".into(), [8, 0, 8, 8]).unwrap();
    for (name, rect) in [("Also first", [0, 8, 8, 8]), ("Empty", [0, 8, 0, 8]), ("Wrap", [u32::MAX, 0, 8, 8])] {
        meta.sprite.add_slice(name.into(), [8, 8, 8, 8]).unwrap();
        let slice = meta.sprite.slices.last_mut().unwrap();
        if name == "Also first" { slice.id = duplicate; }
        slice.rect_px = rect;
    }
    let sidecar = AssetMeta::sidecar_path(&path);
    let raw = ron::to_string(&meta).unwrap();
    std::fs::write(&sidecar, &raw).unwrap();
    // A lone directory masquerading as a sidecar must not enable first import.
    let folder = assets.join("Broken");
    std::fs::create_dir(&folder).unwrap();
    let broken = folder.join("other.png");
    std::fs::copy(&path, &broken).unwrap();
    std::fs::create_dir(AssetMeta::sidecar_path(&broken)).unwrap();
    p.state.refresh_assets();
    let choices = crate::inspector_2d_actions::sprite_choices(&p.state);
    assert_eq!(choices.iter().map(|row| row.1).collect::<Vec<_>>(), [0, keep]);
    assert_eq!(std::fs::read_to_string(sidecar).unwrap(), raw);
    let copy = assets.join("Duplicate.png");
    std::fs::copy(&path, &copy).unwrap();
    std::fs::write(AssetMeta::sidecar_path(&copy), raw).unwrap();
    p.state.refresh_assets();
    assert!(crate::inspector_2d_actions::sprite_choices(&p.state).is_empty());
}

#[test]
fn canvas_image_sprite_picker_excludes_texture_imports_and_invalid_sidecars() {
    use me_asset::{AssetMeta, ImporterKind};

    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let (_project, sprite) = isolated_identity_sprite(&mut p);
    let assets = sprite.parent().unwrap();
    let sprite_meta = AssetMeta::for_path("assets/sprite.png", ImporterKind::Sprite);
    sprite_meta.write(&sprite).unwrap();
    for (name, importer) in [
        ("raw-image.png", ImporterKind::TextureColor),
        ("normal.png", ImporterKind::TextureNormal),
    ] {
        let path = assets.join(name);
        std::fs::copy(&sprite, &path).unwrap();
        AssetMeta::for_path(&p.state.rel_path(&path), importer).write(&path).unwrap();
    }
    let broken = assets.join("broken.png");
    std::fs::copy(&sprite, &broken).unwrap();
    std::fs::write(AssetMeta::sidecar_path(&broken), b"invalid sidecar").unwrap();
    let first_import = assets.join("unimported.png");
    std::fs::copy(&sprite, &first_import).unwrap();

    p.state.refresh_assets();
    let mut names: Vec<_> = crate::inspector_2d_actions::sprite_choices(&p.state)
        .into_iter().map(|(index, _, _)| p.state.asset_index[index].name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["sprite.png", "unimported.png"]);

    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let history = p.history();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyR, ModifiersState::empty(), Some("raw-image"));
    assert!(crate::workspace::find_rect(&p.tree(), "SpriteBrowser::empty").is_some());
    p.tap(KeyCode::Enter);
    assert!(crate::inspector_2d::sprite_browser::active(&p.state));
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));
    assert_eq!(p.history(), history);

    p.state.close_menus();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyS, ModifiersState::empty(), Some("sprite.png"));
    p.tap(KeyCode::Enter);
    let assigned = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap();
    assert_eq!((assigned.sprite_guid, assigned.sprite_path.as_str()), (Some(sprite_meta.guid), "assets/sprite.png"));
    assert_eq!(p.history().0, history.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));

    let sidecar = AssetMeta::sidecar_path(&first_import);
    assert!(!sidecar.exists());
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyU, ModifiersState::empty(), Some("unimported"));
    p.tap(KeyCode::Enter);
    let expected = AssetMeta::for_path("assets/unimported.png", ImporterKind::Sprite);
    let imported = AssetMeta::read(&first_import, "assets/unimported.png", ImporterKind::TextureColor).unwrap();
    assert_eq!((imported.guid, imported.importer), (expected.guid, ImporterKind::Sprite));
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().sprite_guid, Some(expected.guid));
    assert_eq!(p.history().0, history.0 + 1);
}

#[test]
fn canvas_inspector_sprite_slice_round_trip() {
    let path = "sprite-atlas-pixel-perfect/Textures/Panel.png";
    let mut p = Probe::new(368.0, "TopRight_BadgeIcon", Some(CANVAS));
    let before = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap().clone();
    let index = p.state.asset_index.iter().position(|entry| entry.path.ends_with(path)).unwrap();
    p.click("UiImgSpritePickBtn");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    p.click(&format!("CanvasPick_UiImgSpritePickBtn_{index}-3"));
    let image = p.app.world.get::<me_scene::UiImage>(p.entity).unwrap();
    assert!(image.sprite_path.ends_with(path));
    assert!(image.sprite_guid.is_some());
    assert_eq!(image.sprite_slice_id, 3);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::UiImage>(p.entity), Some(&before));

    let mut p = Probe::new(200.0, "GemWest_FlipX", Some("assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron"));
    let before = p.sprite().clone();
    p.click("SpriteAssetPickBtn");
    p.key(KeyCode::KeyP, ModifiersState::empty(), Some(path));
    p.tap(KeyCode::Tab);
    p.tap(KeyCode::ArrowRight);
    p.tap(KeyCode::Enter);
    assert_eq!(p.sprite().sprite_slice_id, 3);
    assert!(p.sprite().sprite_path.ends_with(path));
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.sprite(), &before);
}
