use super::{Editor, Entity, Path, Result, Value, WIDE, control, fixture, fs, json, require, reset, sprite, text};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlasCatalog, SpriteFilterMode, bake_sprite_atlases};
use me_base::{SpriteDrawMode, sprite_geometry::SpriteTileMode};
use me_render::{SpriteRenderer, SpriteTexture, sprite_assets::SpriteReference};
use me_ui::UiRect;

pub(super) const CAPTURE: [u32; 2] = [640, 360];
const TRACE: [u32; 2] = [320, 180];
const X: &str = "scene_view::sprite_adaptive_x";
const Y: &str = "scene_view::sprite_adaptive_y";
const STATUS: &str = "scene_view::sprite_adaptive_status";

pub(super) fn capture(editor: &mut Editor, [width, height]: [u32; 2]) -> Result<image::RgbaImage> {
    editor.compositor.capture_game(&mut editor.app, &mut editor.state, UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 })
}

pub(super) fn submissions(editor: &mut Editor, panel: Entity, expected: u32) -> Result {
    let back = editor.entity("Painter Back")?.to_bits();
    let front = editor.entity("Painter Front")?.to_bits();
    let report = editor.game_draw_report(TRACE)?;
    let mut order = Vec::new();
    let mut panel_quads = 0;
    let panel = panel.to_bits();
    for span in report.events.iter().flat_map(|event| &event.quad_sources) {
        if ![back, panel, front].contains(&span.entity_bits) { continue; }
        if order.last() != Some(&span.entity_bits) { order.push(span.entity_bits); }
        if span.entity_bits == panel { panel_quads += span.instances.1 - span.instances.0; }
    }
    require(panel_quads == expected, format!("Game submitted {panel_quads} World Panel quads, expected {expected}"))?;
    let expected_order = if expected == 0 { vec![back, front] } else { vec![back, panel, front] };
    require(order == expected_order, format!("painter order changed: {order:?}, expected {expected_order:?}"))
}

pub(super) fn assert_preview(editor: &mut Editor, panel: Entity, count: u32, axes: [&str; 2]) -> Result {
    submissions(editor, panel, count)?;
    let tree = scene_tree(editor);
    let actual = [text(&tree, X)?, text(&tree, Y)?];
    require(actual == axes, format!("Scene axes {actual:?}, expected {axes:?}"))
}

fn scene_tree(editor: &mut Editor) -> me_ui::UiTree {
    editor.compositor.canvas.sync_adaptive_inspector(&mut editor.app, &mut editor.state, &mut editor.compositor.scene_renderer);
    editor.tree()
}

fn update(editor: &mut Editor, panel: Entity, write: impl FnOnce(&mut SpriteRenderer)) -> Result {
    {
        let mut sprite = editor.app.world.get_mut::<SpriteRenderer>(panel).ok_or("missing World Panel renderer")?;
        write(&mut sprite);
    }
    editor.app.tick_edit_only();
    Ok(())
}

fn adaptive(editor: &mut Editor, panel: Entity, size: [f32; 2]) -> Result {
    update(editor, panel, |sprite| {
        sprite.draw_mode = SpriteDrawMode::Tiled;
        sprite.tile_mode = SpriteTileMode::Adaptive;
        sprite.size = Some(size);
        sprite.adaptive_threshold = 0.5;
    })
}

pub(super) fn thresholds_and_atlas(editor: &mut Editor, output: &Path) -> Result<Value> {
    let panel = reset(editor)?;
    let previous = f32::from_bits(21.0_f32.to_bits() - 1);
    let next = f32::from_bits(21.0_f32.to_bits() + 1);
    let previous_y = f32::from_bits(16.0_f32.to_bits() - 1);
    let next_y = f32::from_bits(16.0_f32.to_bits() + 1);
    let cases = [
        ([20.5, 14.0], 9, ["X: Stretch", "Y: Stretch"]),
        ([previous, 14.0], 9, ["X: Stretch", "Y: Stretch"]),
        ([21.0, 14.0], 12, ["X: Tile", "Y: Stretch"]),
        ([next, 14.0], 12, ["X: Tile", "Y: Stretch"]),
        ([21.5, 14.0], 12, ["X: Tile", "Y: Stretch"]),
        ([17.0, 15.5], 9, ["X: Stretch", "Y: Stretch"]),
        ([17.0, previous_y], 9, ["X: Stretch", "Y: Stretch"]),
        ([17.0, 16.0], 12, ["X: Stretch", "Y: Tile"]),
        ([17.0, next_y], 12, ["X: Stretch", "Y: Tile"]),
        ([17.0, 16.5], 12, ["X: Stretch", "Y: Tile"]),
    ];
    for (size, count, axes) in cases {
        adaptive(editor, panel, size)?;
        assert_preview(editor, panel, count, axes).map_err(|error| format!("size {size:?}: {error}"))?;
    }
    adaptive(editor, panel, [21.0 / 8.0, 14.0 / 8.0])?;
    update(editor, panel, |sprite| { sprite.sprite_guid = None; sprite.sprite_path = fixture::PPU8_TEXTURE.into(); })?;
    assert_preview(editor, panel, 12, ["X: Tile", "Y: Stretch"])?;
    let samples = atlas_matrix(editor, output)?;
    Ok(json!({"threshold_cases": cases, "ppu8_equality_quads": 12, "painter_order": ["Painter Back", "World Panel", "Painter Front"], "sampling": samples}))
}

fn atlas_matrix(editor: &Editor, output: &Path) -> Result<Vec<Value>> {
    let project = &editor.state.project_root;
    let atlas_path = project.join(fixture::PANEL_TEXTURE);
    let old_meta = AssetMeta::read(&atlas_path, fixture::PANEL_TEXTURE, ImporterKind::Sprite)?;
    let result = (|| {
        let mut samples = Vec::new();
        for (filter, name) in [(SpriteFilterMode::Nearest, "nearest"), (SpriteFilterMode::Linear, "linear")] {
            let mut meta = old_meta.clone();
            meta.sprite.filter_mode = filter;
            meta.write(&atlas_path)?;
            bake_sprite_atlases(project, false)?;
            let expected = match filter { SpriteFilterMode::Nearest => me_gpu::QuadFilter::Nearest, SpriteFilterMode::Linear => me_gpu::QuadFilter::Linear };
            samples.push(atlas_fallback(editor, output, name, expected)?);
        }
        Ok(samples)
    })();
    old_meta.write(&atlas_path)?;
    bake_sprite_atlases(project, false)?;
    result
}

fn atlas_fallback(editor: &Editor, output: &Path, filter: &str, expected_filter: me_gpu::QuadFilter) -> Result<Value> {
    let project = &editor.state.project_root;
    let index = SpriteAssetIndex::scan(project)?;
    let catalog = SpriteAtlasCatalog::open(project, &index)?;
    let mut packed = Editor::new(project, editor.gpu.clone());
    let panel = reset(&mut packed)?;
    let authored = sprite(&packed, panel)?;
    let reference = SpriteReference { guid: authored.sprite_guid, path: authored.sprite_path.clone(), slice_id: authored.sprite_slice_id };
    let states = [(false, false), (true, false), (false, true), (true, true)];
    let mut atlas_frames = Vec::new();
    adaptive(&mut packed, panel, [21.5, 16.5])?;
    for (flip_x, flip_y) in states {
        update(&mut packed, panel, |sprite| { sprite.flip_x = flip_x; sprite.flip_y = flip_y; })?;
        assert_preview(&mut packed, panel, 16, ["X: Tile", "Y: Tile"])?;
        atlas_frames.push(capture(&mut packed, CAPTURE)?);
    }
    let flipped_delta = pixel_delta(atlas_frames[0].pixels().zip(atlas_frames[3].pixels()));
    require(flipped_delta.1 > 0, format!("{filter}: flipping the visible Sprite did not change Game pixels"))?;
    let resolved = packed.compositor.resolved_sprite(&reference).ok_or("atlas probe did not resolve Panel")?;
    let (manifest, region) = catalog.lookup(resolved.key).ok_or("atlas catalog missing Panel")?;
    let page = &manifest.pages[region.page_index as usize];
    require(resolved.texture.rect_px == region.content_rect_px && resolved.texture.texture_size == [page.width, page.height] && resolved.texture.filter == expected_filter,
        format!("{filter} probe did not bind the declared atlas region with its filter"))?;
    let clipped = capture(&mut packed, [240, 360])?;
    let width_delta = (CAPTURE[0] - clipped.width()) / 2;
    let clipped_delta = pixel_delta((36..clipped.height()).flat_map(|y| (0..clipped.width()).map(move |x| (x, y)))
        .map(|(x, y)| (clipped.get_pixel(x, y), atlas_frames[3].get_pixel(x + width_delta, y))));
    require(clipped_delta.0 <= 1, format!("{filter}: cropped overlap changed tile sampling: {clipped_delta:?}"))?;
    atlas_frames[0].save(output.join(format!("game-{filter}-atlas.png")))?;
    atlas_frames[3].save(output.join(format!("game-{filter}-flipped.png")))?;
    let path = catalog.page_path(manifest, region.page_index).ok_or("atlas page path is missing")?;
    let held = path.with_extension("mcook.held");
    fs::rename(&path, &held)?;
    let result: Result<Vec<(u8, usize)>> = (|| {
        let mut scatter = Editor::new(project, editor.gpu.clone());
        let panel = reset(&mut scatter)?;
        adaptive(&mut scatter, panel, [21.5, 16.5])?;
        let mut deltas = Vec::new();
        for ((flip_x, flip_y), atlas) in states.into_iter().zip(atlas_frames) {
            update(&mut scatter, panel, |sprite| { sprite.flip_x = flip_x; sprite.flip_y = flip_y; })?;
            let image = capture(&mut scatter, CAPTURE)?;
            let source = scatter.compositor.resolved_sprite(&reference).ok_or("source fallback did not bind Panel")?.texture;
            require(source.rect_px == [8, 4, 16, 12] && source.texture_size == [32, 24] && source.filter == expected_filter, "missing page did not resolve the independent source image offset and filter")?;
            validate_tail_uv(resolved.texture, source)?;
            let difference = pixel_delta(image.pixels().zip(atlas.pixels()));
            require(difference.0 <= 1, format!("{filter} flip {flip_x}/{flip_y} atlas/source pixel delta {difference:?}"))?;
            let neighbor = image.pixels().any(|p| p.0 == [255, 0, 255, 255] || p.0 == [0, 255, 255, 255]);
            require(!neighbor, format!("{filter}: visible pixels from outside the slice"))?;
            if !flip_x && !flip_y { image.save(output.join(format!("game-{filter}-source.png")))?; }
            deltas.push(difference);
        }
        Ok(deltas)
    })();
    fs::rename(&held, &path)?;
    let deltas = result?;
    let mut restored = Editor::new(project, editor.gpu.clone());
    let panel = reset(&mut restored)?;
    adaptive(&mut restored, panel, [21.5, 16.5])?;
    submissions(&mut restored, panel, 16)?;
    let restored = restored.compositor.resolved_sprite(&reference).ok_or("restored page did not resolve Panel")?.texture;
    require(restored.texture_size == resolved.texture.texture_size && restored.rect_px == resolved.texture.rect_px, "restoring atlas page did not restore its binding")?;
    Ok(json!({"filter": filter, "packed_page_px": resolved.texture.texture_size, "packed_slice_px": resolved.texture.rect_px, "max_channel_and_changed_pixels": deltas, "clipped_overlap_delta": clipped_delta, "flipped_delta": flipped_delta}))
}

fn validate_tail_uv(packed: SpriteTexture, source: SpriteTexture) -> Result {
    let tail = [2.0, 1.0, 7.5, 5.5];
    let sample = [2.0, 1.0, 12.0, 9.0];
    let expected = [10.0 / 32.0, 5.0 / 24.0, 15.5 / 32.0, 9.5 / 24.0];
    require(source.uv_for_source(tail) == expected, "source-relative double tail mapped to the wrong UV")?;
    for (rect, size, uv) in [(source.rect_px, source.texture_size, source.uv_clamp(sample)), (packed.rect_px, packed.texture_size, packed.uv_clamp(sample))] {
        let [x, y, _, _] = rect.map(|v| v as f32);
        let [w, h] = size.map(|v| v as f32);
        let want = [(x + 2.5) / w, (y + 1.5) / h, (x + 11.5) / w, (y + 8.5) / h];
        require(uv == want, format!("full block clamp for the double tail was {uv:?}, expected {want:?}"))?;
    }
    Ok(())
}

fn pixel_delta<'a>(pixels: impl Iterator<Item = (&'a image::Rgba<u8>, &'a image::Rgba<u8>)>) -> (u8, usize) {
    pixels.fold((0, 0), |(max, changed), (a, b)| {
        let delta = a.0.into_iter().zip(b.0).map(|(a, b)| a.abs_diff(b)).max().unwrap_or_default();
        (max.max(delta), changed + usize::from(delta != 0))
    })
}

pub(super) fn diagnostics(editor: &mut Editor, output: &Path) -> Result<Value> {
    let panel = reset(editor)?;
    for (size, count, modes) in [
        ([3.0, 2.0], 4, ["X: No center", "Y: No center"]),
        ([6.0, 14.0], 6, ["X: No center", "Y: Stretch"]),
        ([3.0, 16.5], 8, ["X: No center", "Y: Tile"]),
    ] {
        adaptive(editor, panel, size)?;
        assert_preview(editor, panel, count, modes)?;
    }
    adaptive(editor, panel, [0.0, 14.0])?;
    submissions(editor, panel, 0)?;
    require(text(&scene_tree(editor), STATUS)? == "Zero size · No geometry", "zero size did not produce the Scene status")?;
    update(editor, panel, |sprite| sprite.size = Some([-1.0, 14.0]))?;
    assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    require(text(&editor.tree(), "SpriteInvalidSizeWarning")? == "Invalid size. Using natural size.", "invalid size did not show the Inspector diagnostic")?;
    let invalid_size = capture(editor, CAPTURE)?;
    update(editor, panel, |sprite| sprite.size = None)?;
    assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    require(pixel_delta(invalid_size.pixels().zip(capture(editor, CAPTURE)?.pixels())).0 == 0, "invalid size Game output differs from natural size")?;
    update(editor, panel, |sprite| { sprite.sprite_guid = None; sprite.sprite_path = fixture::CORNERS_TEXTURE.into(); sprite.sprite_slice_id = 0; sprite.size = Some([20.0; 2]); })?;
    assert_preview(editor, panel, 4, ["X: No center", "Y: No center"])?;
    update(editor, panel, |sprite| { sprite.sprite_path = fixture::INVALID_BORDER_TEXTURE.into(); sprite.size = Some([2.0; 2]); })?;
    assert_preview(editor, panel, 4, ["X: Tile", "Y: Tile"])?;
    require(text(&editor.tree(), "SpriteInvalidBorderWarning")? == "Invalid border. Using zero borders.", "invalid Border did not show the Inspector diagnostic")?;
    let invalid_border = capture(editor, CAPTURE)?;
    update(editor, panel, |sprite| sprite.sprite_path = fixture::PIXEL_TEXTURE.into())?;
    require(pixel_delta(invalid_border.pixels().zip(capture(editor, CAPTURE)?.pixels())).0 == 0, "invalid Border Game output differs from zero borders")?;
    update(editor, panel, |sprite| { sprite.sprite_path = fixture::PIXEL_TEXTURE.into(); sprite.size = Some([64.0; 2]); })?;
    assert_preview(editor, panel, 4096, ["X: Tile", "Y: Tile"])?;
    update(editor, panel, |sprite| sprite.size = Some([65.0, 64.0]))?;
    submissions(editor, panel, 1)?;
    scene_tree(editor);
    let tree = editor.reveal_control("SpriteTileLimitWarning")?;
    let warning = "Tile limit exceeded. Rendering as Sliced.";
    require(text(&tree, "SpriteTileLimitWarning")? == warning && text(&tree, STATUS)? == warning, "tile limit result did not reach both author views")?;
    editor.render(&tree, WIDE)?.save(output.join("inspector-limit.png"))?;
    let fallback = capture(editor, CAPTURE)?;
    update(editor, panel, |sprite| sprite.draw_mode = SpriteDrawMode::Sliced)?;
    require(pixel_delta(fallback.pixels().zip(capture(editor, CAPTURE)?.pixels())).0 == 0, "tile limit Game output differs from Sliced")?;
    update(editor, panel, |sprite| { sprite.draw_mode = SpriteDrawMode::Tiled; sprite.enabled = false; })?;
    submissions(editor, panel, 0)?;
    require(control(&editor.tree(), STATUS).is_none(), "disabled Sprite still has a Scene readout")?;
    require(!sprite(editor, panel)?.enabled, "capture reenabled the disabled Sprite")?;
    Ok(json!({"compressed_quads": [4, 6, 8], "zero_size_quads": 0, "invalid_size_quads": 9, "empty_center_quads": 4, "invalid_border_quads": 4, "tile_limit_quads": [4096, 1]}))
}
