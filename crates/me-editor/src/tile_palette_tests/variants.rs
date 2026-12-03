use super::*;

#[test]
fn rule_tile_variant_palette_uses_published_default_and_keeps_actual_identity() {
    use me_asset::{RuleTileAsset, RuleTileBaseRef, RuleTileOverrideSprite, RuleTileVariantAsset, TilingRule};
    let (_project, mut state, mut app) = editor();
    let (_, guid) = source(&mut state);
    let base_key = SpriteKey { guid, slice_id: 7 };
    let cover_path = "assets/Cover.png";
    let cover_file = state.project_root.join(cover_path);
    image::RgbaImage::from_pixel(2, 2, image::Rgba([128, 0, 255, 255])).save(&cover_file).unwrap();
    let cover = AssetMeta::for_path(cover_path, ImporterKind::Sprite);
    cover.write(&cover_file).unwrap();
    let cover_key = SpriteKey { guid: cover.guid, slice_id: 0 };
    let mut base = RuleTileAsset::new(base_key, "assets/Swatches.png");
    base.rules.push(TilingRule { id: 10, sprite_slice_id: 7, ..TilingRule::new(10) });
    base.next_rule_id = 11;
    let base = base.create(&state.project_root, "assets/Ground.ruletile.ron").unwrap();
    let mut draft = RuleTileVariantAsset::new(RuleTileBaseRef { guid: base.meta.guid, path: base.relative.clone() });
    draft.default_override = Some(RuleTileOverrideSprite::new(cover_key, cover_path));
    let variant = draft.create(&state.project_root, "assets/Appearance.ruletilevariant.ron").unwrap();
    state.refresh_assets();
    open(&mut state);
    let button = format!("TilePaletteTile_{}", variant.meta.guid);
    let thumb_id = |tree: &UiTree| tree.iter().find_map(|(_, node)| {
        if node.name != format!("{button}::thumbnail") { return None; }
        match node.kind { WidgetKind::ViewportSlot { view_id, .. } => Some(view_id), _ => None }
    });
    let palette = panel(&state, &app, 200.0, 640.0);
    assert_eq!(thumb_id(&palette), crate::timeline_2d_panel::thumbnail_id(&state, cover_key.guid, cover_key.slice_id));
    assert!(thumb_id(&palette).is_some());
    click(&mut EditorInputController::default(), &palette, &button, &mut state, &mut app);
    let reference = TileRef { tile_guid: variant.meta.guid, tile_path: variant.relative.clone() };
    assert_eq!(state.tile_brush.tile(), Some(&reference));
    assert_eq!(state.tile_palette.selected_tile(&state), Some(reference.clone()));
    assert!(command("TilePalettePing", &mut state, &mut app));
    assert_eq!(state.selected_asset.as_deref(), Some(variant.path.as_path()));

    draft.default_override.as_mut().unwrap().slice_id = 91;
    assert_eq!(thumb_id(&panel(&state, &app, 200.0, 640.0)), thumb_id(&palette));
    draft.update(&state.project_root, &variant.relative, variant.meta.guid).unwrap();
    state.refresh_assets();
    let fallback = panel(&state, &app, 200.0, 640.0);
    assert_eq!(thumb_id(&fallback), crate::timeline_2d_panel::thumbnail_id(&state, base_key.guid, base_key.slice_id));
    assert!(has_text(&fallback, "Missing override"));

    draft.default_override = Some(RuleTileOverrideSprite::new(cover_key, cover_path));
    draft.update(&state.project_root, &variant.relative, variant.meta.guid).unwrap();
    let mut broken_base = base.asset;
    broken_base.default_sprite_slice_id = 92;
    broken_base.update(&state.project_root, &base.relative, base.meta.guid).unwrap();
    state.refresh_assets();
    let broken = panel(&state, &app, 200.0, 640.0);
    assert!(has_text(&broken, "Invalid base sprite"));
    assert!(thumb_id(&broken).is_none());
    assert!(broken.iter().any(|(_, node)| node.name == format!("{button}::missing") && node.style.fill_color == [1.0, 0.0, 1.0, 1.0]));

    fs::remove_file(AssetMeta::sidecar_path(&base.path)).unwrap();
    state.refresh_assets();
    let catalog = state.tile_palette.catalog.borrow();
    assert_eq!(catalog.ping_path(&state, &reference), Some(variant.path));
}
