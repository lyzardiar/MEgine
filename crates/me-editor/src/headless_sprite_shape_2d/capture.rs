use super::{CROSSING, Editor, ISLAND, PACK, Report, Result, SIZE, open, require, shape};
use image::{Rgba, RgbaImage};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, bake_sprite_atlases};
use me_base::spline_shape_2d::SplineShapeError;
use me_gpu::GpuDevice;
use me_render::sprite_assets::{SpriteReference, SpriteSampling};
use me_ui::UiRect;
use serde_json::json;
use std::{fs, path::Path, sync::Arc};

const ATLAS: &str = "Atlases/TerrainShape.spriteatlas.ron";
const BACKGROUND: Rgba<u8> = Rgba([18, 24, 38, 255]);

pub(super) fn game(editor: &mut Editor) -> Result<RgbaImage> {
    let [width, height] = SIZE;
    let frame = editor.compositor.capture_game(&mut editor.app, &mut editor.state,
        UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 })?;
    require(frame.dimensions() == (width, height), format!("Game readback has dimensions {:?}", frame.dimensions()))?;
    Ok(frame)
}

pub(super) fn run(source: &Path, output: &Path, gpu: Arc<GpuDevice>, report: &mut Report) -> Result {
    let result = atlas(source, output, gpu, report);
    report.record(&["SS2U-09"], match &result {
        Ok(()) => Ok(report.atlas.clone()),
        Err(error) => Err(error.to_string().into()),
    });
    result
}

fn atlas(source: &Path, output: &Path, gpu: Arc<GpuDevice>, report: &mut Report) -> Result {
    let pad2 = output.join("proj_pad2");
    let pad8 = output.join("proj_pad8");
    crate::headless_canvas::copy_fixture(source, &pad2.join(PACK))?;
    bake_sprite_atlases(&pad2, false)?;
    crate::headless_canvas::copy_fixture(&pad2, &pad8)?;

    // Keep each scene and renderer live across the catalog update so the counters observe
    // rebinding of the very same cached meshes and ECS entities.
    let mut editors = [Editor::new(&pad8, gpu.clone()), Editor::new(&pad8, gpu)];
    let mut before = Vec::new();
    let mut errors = Vec::new();
    for (scene, editor) in editors.iter_mut().enumerate() {
        open(editor, scene)?;
        let warning_before = editor.compositor.scene_renderer.sprite_shape_geometry_warning_count();
        let frame = game(editor)?;
        frame.save(output.join(format!("E_s{}_pad2.png", scene + 1)))?;
        let refs = references(editor, scene)?;
        let bindings = bindings(editor, &refs);
        if scene == 1 {
            let entity = editor.entity(CROSSING)?;
            let diagnostic = editor.compositor.scene_renderer.sprite_shape_geometry_error(entity);
            let again = game(editor)?;
            let warnings = editor.compositor.scene_renderer.sprite_shape_geometry_warning_count() - warning_before;
            report.self_intersect_warnings = Some(warnings);
            if warnings != 1 || !matches!(diagnostic, Some(SplineShapeError::SelfIntersecting { first_segment: 0, second_segment: 2 }))
                || !crossing_skipped(&frame) || frame != again {
                errors.push(format!("SS3-06 crossing diagnostic {diagnostic:?}, warnings {warnings}"));
            }
        }
        let rebuilds = editor.compositor.scene_renderer.sprite_shape_local_mesh_rebuild_count();
        if rebuilds == 0 { errors.push(format!("scene {} did not build a cached local mesh", scene + 1)); }
        before.push((frame, refs, bindings, rebuilds));
    }

    let atlas_path = pad8.join(PACK).join(ATLAS);
    let mut atlas = SpriteAtlas::load(&atlas_path)?;
    require(atlas.padding_px == 2, "fixture must start with a 2 px atlas border")?;
    atlas.padding_px = 8;
    atlas.write(&atlas_path)?;
    write_decoy(&pad8.join(PACK).join("Textures"))?;
    bake_sprite_atlases(&pad8, true)?;

    let mut rebuild_delta = 0;
    let mut observations = Vec::new();
    let mut atlas_verified = true;
    let mut fallback_reference = None;
    for (scene, (editor, (frame, refs, old, rebuilds))) in editors.iter_mut().zip(before).enumerate() {
        editor.state.refresh_assets();
        let updated = game(editor)?;
        updated.save(output.join(format!("E_s{}_pad8.png", scene + 1)))?;
        rebuild_delta += editor.compositor.scene_renderer.sprite_shape_local_mesh_rebuild_count() - rebuilds;
        report.rebake_mesh_rebuilds = Some(rebuild_delta);
        let (mae, max) = pixel_delta(&frame, &updated);
        let placement = old.and_then(|old| {
            let new = bindings(editor, &refs)?;
            require(old.iter().zip(&new).all(|(a, b)| a.0 != b.0 && a.1 != b.1), "rebake did not move both sprite bindings to the new atlas generation")?;
            Ok((old.into_iter().map(|x| x.1).collect::<Vec<_>>(), new.into_iter().map(|x| x.1).collect::<Vec<_>>()))
        });
        let (old, new) = match placement {
            Ok(placement) => placement,
            Err(error) => {
                atlas_verified = false;
                errors.push(format!("scene {} atlas binding: {error}", scene + 1));
                (Vec::new(), Vec::new())
            }
        };
        observations.push(json!({"scene": scene + 1, "mae_rgb": mae, "max_channel_diff": max,
            "old_rects": old, "new_rects": new}));
        if mae != 0.0 || max > 1 { errors.push(format!("scene {} atlas rebake drift: MAE_RGB={mae}, MaxChannelDiff={max}", scene + 1)); }
        if scene == 0 { fallback_reference = Some(updated); }
    }
    report.atlas_sampling_verified = atlas_verified;
    report.atlas = json!({"rebake_mesh_rebuilds": rebuild_delta, "scenes": observations});
    if rebuild_delta != 0 { errors.push(format!("atlas rebake rebuilt {rebuild_delta} local meshes")); }
    let fallback = source_fallback(&pad8, output, editors[0].gpu.clone(), &fallback_reference.ok_or("scene 1 was not captured")?);
    match fallback {
        Ok(metrics) => report.atlas["source_fallback"] = metrics,
        Err(error) => errors.push(error.to_string()),
    }
    require(errors.is_empty(), errors.join("; "))
}

fn source_fallback(pad8: &Path, output: &Path, gpu: Arc<GpuDevice>, expected: &RgbaImage) -> Result<serde_json::Value> {
    let project = output.join("editor_fallback");
    crate::headless_canvas::copy_fixture(pad8, &project)?;
    let index = SpriteAssetIndex::scan(&project)?;
    let catalog = SpriteAtlasCatalog::open(&project, &index)?;
    let mut editor = Editor::new(&project, gpu);
    open(&mut editor, 0)?;
    let refs = references(&mut editor, 0)?;
    let mut pages = std::collections::BTreeSet::new();
    for reference in &refs {
        let sprite = index.resolve(reference.guid, &reference.path)?;
        let key = me_asset::SpriteKey { guid: sprite.meta.guid, slice_id: reference.slice_id };
        let (manifest, region) = catalog.lookup(key).ok_or("fallback fixture missing a baked region")?;
        pages.insert(catalog.page_path(manifest, region.page_index).ok_or("fallback fixture missing a baked page")?);
    }
    for page in &pages { fs::remove_file(page)?; }
    let frame = game(&mut editor)?;
    frame.save(output.join("E_s1_fallback.png"))?;
    for reference in &refs {
        let binding = editor.compositor.scene_renderer.sprite_shape_asset_binding(reference);
        require(matches!(binding, Some((_, None))), "missing atlas page did not fall back to source SpriteShape2D sampling")?;
    }
    let (mae, max) = pixel_delta(expected, &frame);
    require(mae == 0.0 && max == 0, format!("SourceFallback drift: MAE_RGB={mae}, MaxChannelDiff={max}"))?;
    Ok(json!({"pages_removed": pages.len(), "mae_rgb": mae, "max_channel_diff": max}))
}

pub(super) fn crossing_skipped(frame: &RgbaImage) -> bool {
    *frame.get_pixel(520, 180) == BACKGROUND && *frame.get_pixel(520, 148) == BACKGROUND && *frame.get_pixel(160, 102) != BACKGROUND
}

fn references(editor: &mut Editor, scene: usize) -> Result<[SpriteReference; 2]> {
    let shape = shape(editor, if scene == 0 { ISLAND } else { "Rotated90CCWPlatform" })?;
    let mut refs = shape.sprite_references().map(|(_, reference)| reference);
    Ok([refs.next().ok_or("missing Fill reference")?, refs.next().ok_or("missing Edge reference")?])
}

fn bindings(editor: &Editor, refs: &[SpriteReference; 2]) -> Result<Vec<(String, [u32; 4])>> {
    let project = &editor.state.project_root;
    let index = SpriteAssetIndex::scan(project)?;
    let catalog = SpriteAtlasCatalog::open(project, &index)?;
    refs.iter().map(|reference| {
        let renderer = &editor.compositor.scene_renderer;
        let (sprite, atlas) = renderer.sprite_shape_asset_binding(reference).ok_or("missing SpriteShape2D binding")?;
        let atlas = atlas.ok_or("SpriteShape2D sampled source instead of atlas")?;
        let (manifest, region) = catalog.lookup(sprite.key).ok_or("SpriteShape2D slice missing from current atlas catalog")?;
        let page = &manifest.pages[region.page_index as usize];
        let Some(SpriteSampling::Atlas(sampling)) = renderer.sprite_shape_asset_sampling(reference) else {
            return Err("SpriteShape2D atlas sample missing from renderer".into());
        };
        require(atlas.guid == manifest.atlas_guid && atlas.page == region.page_index
            && atlas.generation == manifest.content_key && catalog.generation(atlas.guid) == Some(sampling.generation.as_str())
            && sprite.texture.rect_px == region.content_rect_px && sprite.texture.texture_size == [page.width, page.height],
            "SpriteShape2D renderer binding does not match atlas page and region")?;
        Ok((sampling.generation.clone(), sprite.texture.rect_px))
    }).collect()
}

fn write_decoy(folder: &Path) -> Result {
    let path = folder.join("DecoyBanner.png");
    RgbaImage::from_pixel(64, 32, Rgba([249, 115, 22, 255])).save(&path)?;
    let mut meta = AssetMeta::read(&folder.join("GrassEdge.png"), &format!("{PACK}/Textures/GrassEdge.png"), ImporterKind::Sprite)?;
    meta.guid = me_base::AssetGuid([83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 9]);
    meta.write(&path)?;
    Ok(())
}

fn pixel_delta(a: &RgbaImage, b: &RgbaImage) -> (f64, u8) {
    let (mut rgb, mut max) = (0_u64, 0_u8);
    for (a, b) in a.pixels().zip(b.pixels()) {
        for channel in 0..4 {
            let delta = a.0[channel].abs_diff(b.0[channel]);
            max = max.max(delta);
            if channel < 3 { rgb += u64::from(delta); }
        }
    }
    (rgb as f64 / (f64::from(a.width()) * f64::from(a.height()) * 3.0), max)
}
