//! Readback and submitted-event assertions on the production Editor compositor.

use super::{Editor, GEM, NORMAL, PACK, Result, SIZE, asset, open, open_path, require};
use crate::tool_state::frame_debugger_actions::{Status, Target};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlasCatalog, SpriteKey, cooker::CookedTextureFormat};
use me_gpu::OffscreenCaptureTarget;
use me_render::{frame_debugger::FrameCaptureReport, sprite_assets::SpriteReference};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind, paint::{PaintOutput, ViewportSlotRect}};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn game(editor: &mut Editor, [w, h]: [u32; 2]) -> Result<image::RgbaImage> {
    editor.compositor.capture_game(&mut editor.app, &mut editor.state, UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 })
}

fn trace(editor: &mut Editor, [w, h]: [u32; 2]) -> Result<FrameCaptureReport> {
    let mut paint = PaintOutput::default();
    paint.viewports.push(ViewportSlotRect { view_id: 2, rect: UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 } });
    let (_, _, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let (game, width, height) = game.ok_or("Game viewport unavailable for draw trace")?;
    let target = OffscreenCaptureTarget::new(&editor.gpu, w, h);
    editor.state.tools.frame_dbg.target = Target::Game;
    editor.state.tools.frame_dbg.status = Status::Armed;
    let overlay = crate::overlay_cfg(&editor.app, &editor.state);
    editor.compositor.render_frame_with_debugger(&[(2, &game, width, height)], overlay, &mut editor.state, &paint, &target.view, [w, h]);
    let state = &editor.state.tools.frame_dbg;
    let report = state.session.as_ref().and_then(|session| session.shared_report()).cloned()
        .ok_or_else(|| state.error.clone().unwrap_or_else(|| "Frame Debugger did not return submitted events".into()));
    editor.state.close_frame_debugger(None);
    Ok(report?)
}

fn order(editor: &mut Editor) -> Result<Value> {
    let expected = ["BottomNormalGem", "MidTranslucentFlat", "TopNormalGem", "TopUnlitBadge", "HudTitleText"];
    let sources = expected.iter().map(|name| editor.entity(name).map(|entity| entity.to_bits())).collect::<Result<Vec<_>>>()?;
    let report = trace(editor, SIZE)?;
    let mut order = Vec::new();
    let mut worlds = Vec::new();
    let mut first_hud = None;
    for event in &report.events {
        for source in &event.quad_sources {
            let Some(index) = sources.iter().position(|bits| *bits == source.entity_bits) else { continue };
            if order.last().copied() != Some(expected[index]) { order.push(expected[index]); }
            if index < 4 { worlds.push((event.submit_index, event.pass_index)); }
            else { first_hud.get_or_insert((event.submit_index, event.pass_index)); }
        }
    }
    require(order == expected, format!("actual draw order {order:?}, expected {expected:?}"))?;
    require(!worlds.is_empty() && worlds.iter().all(|pass| *pass == worlds[0]) && first_hud.is_some_and(|hud| hud > worlds[0]),
        format!("world sprites split across submitted passes, or HUD did not follow them: world={worlds:?}, overlay={first_hud:?}"))?;
    Ok(json!({"submitted_order": order, "world_submit_pass": worlds[0], "overlay_submit_pass": first_hud}))
}

fn atlas_binding(editor: &Editor, phase: &str) -> Result<Value> {
    let path = format!("{PACK}/{GEM}");
    let project = &editor.state.project_root;
    let index = SpriteAssetIndex::scan(project)?;
    let source = index.resolve(None, &path)?;
    let reference = SpriteReference { guid: Some(source.meta.guid), path, slice_id: 0 };
    let resolved = editor.compositor.resolved_sprite(&reference).ok_or("no bound BevelGem texture")?;
    let catalog = SpriteAtlasCatalog::open(project, &index)?;
    let mut normal_page = None;
    match phase {
        "scatter" => require(catalog.lookup(resolved.key).is_none() && resolved.texture.rect_px == [0, 0, 64, 64]
            && resolved.texture.texture_size == [64, 64], "scatter used a packed color page")?,
        _ => {
            let (manifest, region) = catalog.lookup(resolved.key).ok_or("BevelGem did not retain its published sRGB region")?;
            let page = &manifest.pages[region.page_index as usize];
            require(region.page_index == 0 && page.srgb, "BevelGem catalog did not point to sRGB page 00")?;
            if phase == "color-page-fallback" {
                let path = catalog.page_path(manifest, 0).ok_or("missing published sRGB page path")?;
                require(!path.exists() && resolved.texture.rect_px == [0, 0, 64, 64] && resolved.texture.texture_size == [64, 64],
                    "Editor did not bind source albedo after removing page 00")?;
            } else {
                require(resolved.texture.rect_px == region.content_rect_px && resolved.texture.texture_size == [page.width, page.height],
                    "Editor did not bind the packed sRGB page")?;
            }
            let key = SpriteKey { guid: metadata(editor, NORMAL)?.guid, slice_id: 0 };
            let normal_region = manifest.entries.iter().find(|entry| entry.key == key).ok_or("published atlas omitted BevelGem normal")?;
            require(normal_region.page_index == 1 && manifest.pages.get(1).is_some_and(|page| !page.srgb), "normal did not pack onto Linear page 01")?;
            if phase == "page-fallback" {
                let path = catalog.page_path(manifest, 1).ok_or("missing published Linear page path")?;
                require(!path.exists(), "Linear page was restored during the fallback probe")?;
            } else {
                let cooked = catalog.load_page(manifest, 1)?;
                require(cooked.format == CookedTextureFormat::Rgba8Unorm, format!("Linear page payload had format {:?}", cooked.format))?;
                let source = image::open(asset(editor, NORMAL))?.to_rgba8();
                let [pad_x, pad_y, _, _] = normal_region.content_rect_px;
                let offset = cooked.mips.first().ok_or("Linear page has no mip")?.offset as usize;
                for y in 0..cooked.height {
                    for x in 0..cooked.width {
                        let want = source.get_pixel(x.saturating_sub(pad_x).min(63), y.saturating_sub(pad_y).min(63)).0;
                        let at = offset + (y as usize * cooked.width as usize + x as usize) * 4;
                        require(cooked.data.get(at..at + 4) == Some(want.as_slice()),
                            format!("Linear page texel ({x},{y}) differs from fixed source or padding"))?;
                    }
                }
            }
            normal_page = Some(1);
        }
    }
    Ok(json!({"color_rect": resolved.texture.rect_px, "color_texture_size": resolved.texture.texture_size, "published_normal_page": normal_page}))
}

fn light_mode(editor: &mut Editor, expected: &str) -> Result {
    let [w, h] = SIZE;
    let mut viewport = UiTree::new();
    let game = viewport.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: String::new() },
        UiStyle { width: Some(w as f32), height: Some(h as f32), ..Default::default() });
    viewport.set_root(game);
    viewport.compute_layout(w as f32, h as f32);
    editor.render(&viewport, SIZE)?;
    editor.state.lighting_stats = editor.compositor.lighting_stats;
    let mut panel = UiTree::new();
    let root = panel.spawn("Lighting2dVerification", WidgetKind::Panel, UiStyle::default());
    panel.set_root(root);
    crate::lighting_2d_panel::build(&mut panel, root, &editor.app, &editor.state);
    let text = panel.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("Light2dMixerStats") => Some(text.as_str()),
        _ => None,
    }).ok_or("missing Light2dMixerStats label")?;
    require(text.contains(expected), format!("Lighting panel reported {text:?}, expected {expected}"))
}

pub(super) fn scene(editor: &mut Editor, name: &str, phase: &str, output: &Path) -> Result<Value> {
    open(editor, name)?;
    let frame = game(editor, SIZE)?;
    frame.save(output.join(format!("{name}.png")))?;
    // A second readback keeps all four instances live for diagnostic de-duplication.
    if matches!(phase, "missing-normal" | "mismatch-size" | "srgb") {
        require(game(editor, SIZE)? == frame, "degraded render changed between two offscreen frames")?;
    }
    require(!editor.state.scene_dirty, "read-only capture marked the scene dirty")?;
    if name == "MixedOrder" && phase != "lights-off" { return order(editor); }
    if name == "FlipRotation" && matches!(phase, "scatter" | "pad2" | "pad8" | "page-fallback" | "color-page-fallback") {
        let mut info = atlas_binding(editor, phase)?;
        editor.select("GemWest_FlipX")?;
        let status = match phase {
            "scatter" => "Scatter Linear",
            "page-fallback" => "Source Fallback",
            _ => "Atlas Linear Page #1",
        };
        let tree = editor.tree();
        require(super::ui::label_contains(&tree, status), format!("Sprite Inspector did not report {status}"))?;
        info["normal_binding"] = json!(status);
        return Ok(info);
    }
    if name == "AtlasFallbackCompat" { light_mode(editor, "4×MRT Directional")?; }
    if phase == "missing-normal" { light_mode(editor, "1×Flat")?; }
    if name == "ScaleAndShadow" {
        let report = trace(editor, SIZE)?;
        let shadow_draws = report.events.iter().filter(|event| event.pipeline_label == "light_2d_shadow_stencil").count();
        require(shadow_draws > 0, "hard-shadow stencil was absent from submitted events")?;
        return Ok(json!({"shadow_draws": shadow_draws}));
    }
    Ok(json!({"dimensions": frame.dimensions()}))
}

pub(super) fn legacy(editor: &mut Editor, output: &Path, check: &mut impl FnMut(&str, Result<Value>)) {
    for (tag, input, size) in [
        ("legacy-light", "assets/lighting-2d-mvp/scenes/Main.mscene.ron", [320, 180]),
        ("legacy-atlas", "assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron", [1280, 720]),
        ] {
        let path = editor.state.project_root.join(input);
        check(tag, (|| {
            let before = fs::read(&path)?;
            let meta = AssetMeta::sidecar_path(&path);
            let sidecar = meta.is_file().then(|| fs::read(&meta)).transpose()?;
            open_path(editor, &path)?;
            game(editor, size)?.save(output.join(format!("{tag}.png")))?;
            require(!editor.state.scene_dirty && fs::read(&path)? == before
                && meta.is_file().then(|| fs::read(&meta)).transpose()? == sidecar, format!("{tag}: read-only open changed disk or dirty flag"))?;
            if tag == "legacy-light" {
                light_mode(editor, "1×Flat")?;
                let snapshot = editor.snapshot();
                for record in &snapshot.entities {
                    if let Some(sprite) = &record.sprite { legacy_default(sprite, "normal_scale")?; }
                    if let Some(light) = &record.light_2d { legacy_default(light, "height")?; }
                }
            }
            Ok(json!({"dimensions": size, "opened_read_only": true}))
        })());
    }
    check("legacy-bin", archive(editor));
}

fn legacy_default(value: &impl serde::Serialize, key: &str) -> Result {
    let encoded = ron::to_string(value)?;
    if let Some((_, tail)) = encoded.split_once(&format!("{key}:")) {
        require(tail.split([',', ')']).next().and_then(|part| part.parse::<f32>().ok()) == Some(1.0),
            format!("legacy {key} should migrate to 1"))?;
    }
    Ok(())
}

fn archive(editor: &mut Editor) -> Result<Value> {
    let path = editor.state.project_root.join("assets/lighting-2d-mvp/scenes/LightingLegacyV8.mscene.bin");
    let original = fs::read(&path)?;
    let decoded = me_scene::load_scene_bin(&path)?;
    let sprites: Vec<_> = decoded.entities.iter().filter_map(|record| record.sprite.as_ref()).collect();
    require(!sprites.is_empty(), "MSCENE08 archive has no legacy sprites")?;
    for sprite in &sprites { legacy_default(sprite, "normal_scale")?; }
    me_scene::restore_scene_snapshot(&mut editor.app.world, &decoded);
    editor.state.reset_scene_editor_state(&mut editor.app);
    require(!editor.state.scene_dirty && fs::read(&path)? == original, "opening MSCENE08 changed its bytes or dirty flag")?;
    Ok(json!({"legacy_binary_sprites": sprites.len(), "opened_read_only": true}))
}

pub(super) fn metadata(editor: &Editor, path: &str) -> Result<AssetMeta> {
    Ok(AssetMeta::read(&asset(editor, path), &format!("{PACK}/{path}"), ImporterKind::Sprite)?)
}
