use super::*;
use me_scene::{RawImageTexture, RectTransform, UiImage, UiRawImage};

const MENU: &str = "CompMenu_UiRawImage";
const ADD: &str = "Add2D_RawImage";
const X: &str = "CanvasEdit_RawUvX";
const W: &str = "CanvasEdit_RawUvW";
const TINT: &str = "OpenColor_UiRawImage";
const PICK: &str = "RawImageTexturePick";
const CLEAR: &str = "RawImageTextureClear";
const LOCATE: &str = "RawImageTextureLocate";

fn raw(p: &Probe, e: Entity) -> &UiRawImage { p.app.world.get::<UiRawImage>(e).unwrap() }

fn setup(width: f32) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let pair = [p.entity, p.object("Second")];
    for (e, uv_rect) in pair.into_iter().zip([[0.0, 0.0, 0.25, 0.5], [0.5, 0.25, 0.5, 0.75]]) {
        p.app.world.entity_mut(e).insert((RectTransform::default(), UiRawImage { uv_rect, raycast_target: e == pair[0], ..Default::default() }));
    }
    select(&mut p, &pair);
    (p, pair)
}

#[test]
fn raw_add_missing_copy_paste_remove_and_graphic_conflicts_are_atomic() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("Other"), p.object("Source"));
    let source = UiRawImage { uv_rect: [0.25; 4], tint: [0.5; 4], raycast_target: false, ..Default::default() };
    p.app.world.entity_mut(c).insert((RectTransform::default(), source.clone()));
    select(&mut p, &[c]);
    p.menu(MENU, "CompCtx_Copy");
    select(&mut p, &[a, b]);
    p.app.world.entity_mut(b).insert(UiImage::default());
    p.command(ADD);
    p.command("CompCtx_PasteNew");
    assert!(p.app.world.get::<RectTransform>(a).is_none());
    assert_eq!(p.history(), (0, 0));
    p.app.world.entity_mut(b).remove::<UiImage>().insert((RectTransform::default(), source.clone()));
    assert_eq!(p.search("raw image").as_deref(), Some(ADD));
    p.tap(KeyCode::Enter);
    assert_eq!(raw(&p, b), &source);
    assert_eq!(raw(&p, a), &UiRawImage::default());
    assert!(p.app.world.get::<RectTransform>(a).is_some());
    assert!(visible(&p.tree(), "RawImageRaycast::mixed"));
    p.click("RawImageRaycast");
    assert!([a, b].into_iter().all(|e| raw(&p, e).raycast_target));
    p.menu(MENU, "CompCtx_Paste");
    assert!([a, b].into_iter().all(|e| raw(&p, e) == &source));
    p.menu(MENU, "CompCtx_Reset");
    assert!([a, b].into_iter().all(|e| raw(&p, e) == &UiRawImage::default()));
    p.menu(MENU, "CompCtx_Remove");
    assert_eq!(p.history(), (5, 0));
    assert!([a, b].into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_none()));
    for _ in 0..5 { p.undo(); }
    assert!(p.app.world.get::<RectTransform>(a).is_none());
    assert_eq!(raw(&p, b), &source);
    assert_eq!(p.search("paste raw image").as_deref(), Some("CompCtx_PasteNew"));
    p.tap(KeyCode::Enter);
    assert!([a, b].into_iter().all(|e| raw(&p, e) == &source));
    assert_eq!(p.history(), (1, 0));
}

#[test]
fn main_menu_adds_raw_image_to_hierarchy_while_the_inspector_stays_pinned() {
    let mut p = Probe::empty(320.0);
    let pinned = [p.entity, p.object("Pinned")];
    let selected = [p.object("A"), p.object("B")];
    select(&mut p, &pinned);
    p.click("InspLockBtn");
    select(&mut p, &selected);
    for id in ["Menu_Component", "MenuSub_comp-ui", ADD] {
        let tree = p.tree();
        p.click_point(&tree, center(rect(&tree, id)), id);
    }
    assert_eq!(p.state.inspected_entities(), pinned);
    assert!(pinned.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_none()));
    assert!(selected.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_some()));
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert!(selected.into_iter().all(|e| p.app.world.get::<RectTransform>(e).is_none()));
    assert_eq!(p.search("raw image").as_deref(), Some(ADD));
    p.tap(KeyCode::Enter);
    assert!(pinned.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_some()));
    assert!(selected.into_iter().all(|e| p.app.world.get::<UiRawImage>(e).is_none()));
    for id in ["Menu_Component", "MenuSub_comp-physics-2d", "P2AddCircle"] {
        let tree = p.tree();
        p.click_point(&tree, center(rect(&tree, id)), id);
    }
    assert!(pinned.into_iter().all(|e| p.app.world.get::<Collider2D>(e).is_none()));
    assert!(selected.into_iter().all(|e| matches!(p.app.world.get::<Collider2D>(e).unwrap().shape, ColliderShape2D::Ball { .. })));
    assert_eq!(p.history(), (2, 0));
}

#[test]
fn mixed_uv_draft_preserves_other_axes_and_validates_every_rectangle() {
    for width in [200.0, 320.0, 440.0] {
        let (mut p, pair) = setup(width);
        let values = |p: &Probe| pair.map(|e| raw(p, e).uv_rect);
        let before = values(&p);
        assert_eq!(text(&p.tree(), "CanvasEdit_RawUvX::value"), "—");
        p.click(X);
        p.tap(KeyCode::Enter);
        enter(&mut p, W, "0.75");
        assert!(visible(&p.tree(), "RawImageInvalidUv"));
        assert_eq!(values(&p), before);
        assert_eq!(p.history(), (0, 0));
        enter(&mut p, W, "0.375");
        let adjusted = [[0.0, 0.0, 0.375, 0.5], [0.5, 0.25, 0.375, 0.75]];
        assert_eq!(values(&p), adjusted);
        assert!(!visible(&p.tree(), "RawImageInvalidUv"));
        p.click(X);
        p.replace_number("0.75");
        p.tap(KeyCode::Tab);
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("RawUvW"));
        p.replace_number("0.25");
        assert_eq!(values(&p), adjusted);
        p.tap(KeyCode::Enter);
        let edited = [[0.75, 0.0, 0.25, 0.5], [0.75, 0.25, 0.25, 0.75]];
        assert_eq!(values(&p), edited);
        p.click("RawImageResetUv");
        assert_eq!(values(&p), [UiRawImage::FULL_UV; 2]);
        assert_eq!(p.history(), (3, 0));
        p.undo();
        assert_eq!(values(&p), edited);
        p.undo();
        assert_eq!(values(&p), adjusted);
        p.undo();
        assert_eq!(values(&p), before);
        p.redo();
        p.save_reload("Second");
        for (name, expected) in ["Edit Target", "Second"].into_iter().zip(adjusted) {
            p.state.select_by_name(&mut p.app, name);
            assert_eq!(raw(&p, p.state.selected.unwrap()).uv_rect, expected);
        }
    }
}

#[test]
fn raw_drafts_cannot_write_through_changed_selections_or_locks() {
    let (mut p, [a, b]) = setup(320.0);
    let c = p.object("Third");
    p.app.world.entity_mut(c).insert((RectTransform::default(), UiRawImage::default()));
    let values = |p: &Probe| [a, b, c].map(|e| raw(p, e).clone());
    let before = values(&p);
    for mode in 0..5 {
        select(&mut p, &[a, b]);
        p.click(W);
        p.replace_number("0.125");
        match mode {
            0 => p.tap(KeyCode::Escape),
            1 => select(&mut p, &[c, b]),
            2 => { p.state.locked_entities.insert(a.to_bits()); }
            3 => p.state.is_paused = true,
            _ => p.state.is_playing = true,
        }
        crate::inspector_raw_image::finish(&mut p.state, &mut p.app);
        if mode >= 2 { p.command("RawImageResetUv"); p.command("RawImageRaycast"); }
        p.state.is_playing = false;
        p.state.is_paused = false;
        p.state.locked_entities.clear();
        assert_eq!(values(&p), before);
        assert_eq!(p.history(), (0, 0));
    }
}

#[test]
fn tint_stages_only_touched_channels_and_commits_on_apply_or_enter() {
    let (mut p, pair) = setup(320.0);
    let before = [[0.1, 0.3, 0.5, 0.7], [0.9, 0.3, 0.7, 0.1]];
    for (e, tint) in pair.into_iter().zip(before) { p.app.world.get_mut::<UiRawImage>(e).unwrap().tint = tint; }
    let colors = |p: &Probe| pair.map(|e| raw(p, e).tint);
    assert_eq!(text(&p.tree(), "OpenColor_UiRawImage::lbl"), "—");
    p.click(TINT);
    p.click("RawImageApplyTint");
    assert_eq!(colors(&p), before);
    assert_eq!(p.history(), (0, 0));
    p.click(TINT);
    assert_eq!(text(&p.tree(), "Slider_ColorR::v"), "—");
    assert_ne!(text(&p.tree(), "Slider_ColorG::v"), "—");
    let start = p.press("Slider_ColorR");
    p.drag(start, 18.0);
    p.release();
    assert_eq!(colors(&p), before);
    assert_ne!(text(&p.tree(), "Slider_ColorR::v"), "—");
    assert_eq!(text(&p.tree(), "Slider_ColorB::v"), "—");
    let red = crate::color_picker::current_color(&p.app, &p.state)[0];
    p.tap(KeyCode::Enter);
    let edited = before.map(|[_, g, b, a]| [red, g, b, a]);
    assert_eq!(colors(&p), edited);
    assert_eq!(p.history(), (1, 0));
    p.click(TINT);
    p.click("ColorSwatch_2");
    assert_ne!(text(&p.tree(), "ColorPicker::hex"), "Mixed");
    p.click("RawImageApplyTint");
    assert_eq!(colors(&p), [crate::color_picker::SWATCHES[2]; 2]);
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(colors(&p), edited);
    p.undo();
    assert_eq!(colors(&p), before);
    p.redo();
    assert_eq!(colors(&p), edited);
}

#[test]
fn tint_cancel_lock_and_reselection_with_the_same_active_object_never_write() {
    let (mut p, [a, b]) = setup(320.0);
    let c = p.object("Third");
    p.app.world.entity_mut(c).insert((RectTransform::default(), UiRawImage::default()));
    for mode in 0..5 {
        select(&mut p, &[a, b]);
        p.click(TINT);
        p.click("ColorSwatch_2");
        match mode {
            0 => p.tap(KeyCode::Escape),
            1 => p.click("RawImageCancelTint"),
            2 => select(&mut p, &[c, b]),
            3 => { p.state.locked_entities.insert(a.to_bits()); }
            _ => p.state.is_paused = true,
        }
        p.command("RawImageApplyTint");
        p.state.is_paused = false;
        p.state.locked_entities.clear();
        assert!([a, b, c].into_iter().all(|e| raw(&p, e).tint == [1.0; 4]), "{mode}");
        assert_eq!(p.history(), (0, 0));
    }
}

fn textures() -> (Probe, Project, [Entity; 2], [RawImageTexture; 2]) {
    let (mut p, pair) = setup(320.0);
    let project = p.project();
    let textures = ["Alpha.png", "Beta.png"].map(|name| {
        let path = format!("assets/{name}");
        let file = project.0.join(&path);
        image::RgbaImage::new(2, 2).save(&file).unwrap();
        let meta = me_asset::AssetMeta::for_path(&path, me_asset::ImporterKind::TextureColor);
        meta.write(&file).unwrap();
        RawImageTexture { guid: Some(meta.guid), path }
    });
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    p.app.world.get_mut::<UiRawImage>(pair[0]).unwrap().texture = textures[0].clone();
    (p, project, pair, textures)
}

fn choice(p: &Probe, path: &Path) -> String {
    let index = p.state.asset_index.iter().position(|asset| asset.path == path).unwrap();
    format!("RawImageTextureChoice_{index}")
}

#[test]
fn mixed_textures_pick_locate_clear_and_restore_per_object() {
    let (mut p, project, pair, textures) = textures();
    let before = pair.map(|e| raw(&p, e).clone());
    let path = project.0.join(&textures[1].path);
    let id = choice(&p, &path);
    assert_eq!(text(&p.tree(), "RawImageTexturePick::lbl"), "—");
    assert!(!visible(&p.tree(), LOCATE));
    p.click(CLEAR);
    assert!(pair.into_iter().all(|e| raw(&p, e).texture.is_empty()));
    p.undo();
    p.click(PICK);
    p.click(&id);
    let bound = pair.map(|e| raw(&p, e).clone());
    for i in 0..2 { assert_eq!(bound[i], UiRawImage { texture: textures[1].clone(), ..before[i].clone() }); }
    assert_eq!(text(&p.tree(), "RawImageTexturePick::lbl"), "Beta.png");
    p.click(PICK);
    p.click(&id);
    assert_eq!(p.history(), (1, 0));
    p.click(PICK);
    p.click("RawImageTextureNone");
    assert!(pair.into_iter().all(|e| raw(&p, e).texture.is_empty()));
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(pair.map(|e| raw(&p, e).clone()), bound);
    p.click(LOCATE);
    assert_eq!(p.state.selected_asset.as_ref(), Some(&path));
    select(&mut p, &pair);
    p.undo();
    assert_eq!(pair.map(|e| raw(&p, e).clone()), before);
}

#[test]
fn texture_drops_and_menus_require_the_original_inspected_group_and_asset_revision() {
    let (mut p, project, pair, textures) = textures();
    let other = p.object("Third");
    p.app.world.entity_mut(other).insert((RectTransform::default(), UiRawImage::default()));
    let path = project.0.join(&textures[1].path);
    let id = choice(&p, &path);
    let read = |p: &Probe| [pair[0], pair[1], other].map(|e| raw(p, e).clone());
    let before = read(&p);
    let original_meta = crate::canvas_preview::asset_meta(&path).unwrap();
    let replacement = me_asset::AssetMeta::for_path("assets/Replacement.png", me_asset::ImporterKind::TextureColor);
    for picker in [true, false] {
        for reason in 0..5 {
            if picker {
                p.click(PICK);
                assert!(visible(&p.tree(), &id));
            } else { project_maps::drag_to_field(&mut p, &path, PICK); }
            match reason {
                0 => select(&mut p, &[other, pair[1]]),
                1 => p.state.refresh_assets(),
                2 => p.tap(KeyCode::Escape),
                3 => { p.state.locked_entities.insert(pair[0].to_bits()); }
                _ => replacement.write(&path).unwrap(),
            }
            if picker { p.command(&id); p.command("RawImageTextureNone"); } else { p.release(); }
            if reason == 4 { original_meta.write(&path).unwrap(); }
            p.state.locked_entities.clear();
            select(&mut p, &pair);
            assert_eq!(p.history(), (0, 0), "{picker} {reason}");
            assert_eq!(read(&p), before);
        }
    }
    p.click("InspLockBtn");
    select(&mut p, &[other]);
    project_maps::drag_to_field(&mut p, &path, PICK);
    p.release();
    assert!(pair.into_iter().all(|e| raw(&p, e).texture == textures[1]));
    assert_eq!(raw(&p, other), &before[2]);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(read(&p), before);
}

#[test]
fn cached_texture_lookup_invalidates_after_refresh_and_rechecks_identity_before_binding() {
    let (mut p, project, pair, textures) = textures();
    let path = project.0.join(&textures[1].path);
    let id = choice(&p, &path);
    p.click(PICK);
    assert!(visible(&p.tree(), &id));
    let replacement = me_asset::AssetMeta::for_path("assets/Replacement.png", me_asset::ImporterKind::TextureColor);
    replacement.write(&path).unwrap();
    p.click(&id);
    assert_eq!(p.history(), (0, 0));
    p.click(PICK);
    p.click(&id);
    assert!(pair.into_iter().all(|e| raw(&p, e).texture.guid == Some(replacement.guid)));
    let label = |p: &mut Probe| text(&p.tree(), "RawImageTexturePick::lbl").to_owned();
    assert_eq!(label(&mut p), "Beta.png");
    std::fs::write(&path, b"not an image").unwrap();
    p.state.refresh_assets();
    assert_eq!(label(&mut p), "Unsupported Texture");
    assert!(!visible(&p.tree(), LOCATE));
    p.click(PICK);
    p.click(&id);
    assert_eq!(p.history(), (1, 0));
    image::RgbaImage::new(2, 2).save(&path).unwrap();
    let mut wrong = replacement.clone();
    wrong.texture.normal_map = true;
    wrong.write(&path).unwrap();
    p.state.refresh_assets();
    assert_eq!(label(&mut p), "Unsupported Texture");
    p.click(PICK);
    assert!(!visible(&p.tree(), &id));
    p.tap(KeyCode::Escape);
    replacement.write(&path).unwrap();
    p.state.refresh_assets();
    assert_eq!(label(&mut p), "Beta.png");
    std::fs::remove_file(&path).unwrap();
    p.state.refresh_assets();
    assert_eq!(label(&mut p), "Missing Texture");
    assert!(!visible(&p.tree(), LOCATE));
    p.click(CLEAR);
    assert_eq!(label(&mut p), "None");
    p.undo();
    assert_eq!(label(&mut p), "Missing Texture");
}
