//! GPU and real editor-input checks for source-pixel preview navigation.

use super::{ATLAS, PACK, PANEL, Verification, VerifyResult, find_named_rect, open_scene, select_asset};
use crate::canvas_preview::{PreviewCamera, PreviewTransform};
use crate::game_input::GameViewportMetrics;
use me_asset::{SpriteAtlasCatalog, SpriteAtlasManifest, SpriteAtlasRegion, SpriteKey};
use me_render::sprite_assets::SpriteReference;
use me_ui::UiRect;
use std::path::Path;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

const ATLAS_VIEW: &str = "SpriteAtlasPagePreview";
const SLICE_VIEW: &str = "SpriteSliceCanvas";
const STRIPES: &str = "assets/sprite-atlas-pixel-perfect/Textures/Stripes.png";
const DPI: f32 = 1.5;

pub(super) fn verify(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    let odd_canvas = UiRect { x: 0.0, y: 0.0, width: 17.0, height: 9.0 };
    let mut camera = PreviewCamera::one_to_one();
    let centered = camera.transform(odd_canvas, [18, 10], 0.0).to_canvas([0.0; 2]);
    camera.pan_px = [1.0; 2];
    assert_eq!(camera.transform(odd_canvas, [18, 10], 0.0).to_canvas([0.0; 2]), centered.map(|axis| axis + 1.0));
    editor.app.world.resource_mut::<GameViewportMetrics>().dpi_scale = DPI;
    verify_atlas(editor, project, output)?;
    verify_slice(editor, project, output)
}

fn view(editor: &mut Verification, name: &str) -> UiRect {
    find_named_rect(&editor.tree(), name).unwrap_or_else(|| panic!("missing {name}"))
}

fn center(view: UiRect) -> [f32; 2] { [view.x + view.width * 0.5, view.y + view.height * 0.5] }

fn atlas_transform(editor: &mut Verification) -> PreviewTransform {
    let view = view(editor, ATLAS_VIEW);
    editor.state.sprite_atlas.as_ref().unwrap().preview_transform(view).unwrap()
}

fn slice_transform(editor: &mut Verification) -> PreviewTransform {
    let view = view(editor, SLICE_VIEW);
    editor.state.sprite_import.as_ref().unwrap().preview_transform(view)
}

fn pointer(editor: &mut Verification, button: MouseButton, action: ElementState, point: [f32; 2]) {
    editor.move_cursor(point);
    let tree = editor.tree();
    editor.controls.handle_mouse_button(button, action, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
}

fn wheel(editor: &mut Verification, point: [f32; 2], lines: f32) {
    editor.move_cursor(point);
    let tree = editor.tree();
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut editor.state, &mut editor.app);
}

fn assert_point(actual: [f32; 2], expected: [f32; 2]) -> f32 {
    let error = (actual[0] - expected[0]).hypot(actual[1] - expected[1]);
    assert!(error < 0.002, "{actual:?} != {expected:?}");
    error
}

fn assert_one_to_one(transform: PreviewTransform, source: [f32; 2]) -> [f32; 2] {
    let start = transform.to_canvas(source);
    let adjacent = transform.to_canvas(source.map(|axis| axis + 1.0));
    assert_eq!(start, start.map(f32::round));
    assert_eq!(adjacent, start.map(|axis| axis + 1.0));
    let logical = (adjacent[0] - start[0]) / DPI;
    assert_eq!(logical, 1.0 / 1.5);
    start
}

fn assert_stripes(image: &image::RgbaImage, [x, y]: [f32; 2]) {
    for row in 0..4 {
        for col in 0..8 {
            let [r, g, b, a] = image.get_pixel(x as u32 + col, y as u32 + row).0;
            let matches = if col % 2 == 0 { r > 230 && g < 25 && b < 25 } else { r < 25 && g > 230 && b > 230 };
            assert!(matches && a == 255, "stripe at [{col}, {row}] was [{r}, {g}, {b}, {a}]");
        }
    }
}

fn catalog(project: &Path) -> SpriteAtlasCatalog {
    SpriteAtlasCatalog::open(project, &me_asset::SpriteAssetIndex::scan(project).unwrap()).unwrap()
}

fn region(manifest: &SpriteAtlasManifest, project: &Path, source: &str, slice_id: u32) -> (usize, SpriteAtlasRegion) {
    let guid = crate::canvas_preview::asset_meta(&project.join(source)).unwrap().guid;
    manifest.entries.iter().copied().enumerate().find(|(_, entry)| entry.key == (SpriteKey { guid, slice_id })).unwrap()
}

fn show_page(editor: &mut Verification, atlas: &Path, target: u32) {
    let (_, page) = crate::sprite_atlas_ui::preview_atlas_page(&editor.state).unwrap();
    for _ in page..target { editor.click(crate::sprite_atlas_ui::PAGE_NEXT); }
    for _ in target..page { editor.click(crate::sprite_atlas_ui::PAGE_PREV); }
    assert_eq!(crate::sprite_atlas_ui::preview_atlas_page(&editor.state), Some((atlas.to_owned(), target)));
}

fn screen_entry(transform: PreviewTransform, entry: SpriteAtlasRegion) -> UiRect {
    let [x, y, width, height] = transform.rect(entry.content_rect_px.map(|axis| axis as f32));
    UiRect { x, y, width, height }
}

fn verify_atlas(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    let atlas = project.join(ATLAS);
    let guid = crate::canvas_preview::asset_meta(&atlas).unwrap().guid;
    let manifest = catalog(project).manifest(guid).unwrap().clone();
    let (_, stripes) = region(&manifest, project, STRIPES, 0);
    let (panel_index, panel) = region(&manifest, project, PANEL, 3);
    let scene = project.join(PACK).join("scenes/AtlasPages.mscene.ron");
    open_scene(editor, &scene);
    let draw_before = atlas_draws(editor, output, "atlas-nav-before.png")?;
    assert_eq!(draw_before.map(|(order, ..)| order), [0, 1, 2]);
    assert_eq!(draw_before[0].2, draw_before[2].2);
    assert_ne!(draw_before[0].2, draw_before[1].2);
    select_asset(editor, &atlas);
    show_page(editor, &atlas, stripes.page_index);
    editor.click("SpriteAtlasOneToOneBtn");

    let canvas_center = center(view(editor, ATLAS_VIEW));
    let start = center(screen_entry(atlas_transform(editor), stripes));
    let distance = [canvas_center[0] - start[0], canvas_center[1] - start[1]];
    let steps = (distance[0].abs().max(distance[1].abs()) / 64.0).ceil().max(1.0);
    let step = distance.map(|axis| axis / steps);
    let mut live = false;
    for _ in 0..steps as u32 {
        pointer(editor, MouseButton::Middle, ElementState::Pressed, canvas_center);
        // An unrelated button up must leave the middle-button pan captured.
        pointer(editor, MouseButton::Right, ElementState::Released, canvas_center);
        let end = [canvas_center[0] + step[0], canvas_center[1] + step[1]];
        editor.move_cursor(end);
        live |= center(screen_entry(atlas_transform(editor), stripes)) != start;
        pointer(editor, MouseButton::Middle, ElementState::Released, end);
    }
    assert!(live, "middle pan must update before release");
    let [sx, sy, _, _] = stripes.content_rect_px.map(|axis| axis as f32);
    let origin = assert_one_to_one(atlas_transform(editor), [sx, sy]);
    assert_stripes(&editor.capture(&output.join("atlas-nav-150.png"))?, origin);
    let content = screen_entry(atlas_transform(editor), stripes);
    editor.click_position(center(content));
    editor.click("SpriteAtlasPaddingToggle");
    assert_eq!(view(editor, "SpriteAtlasPagePreview::region"), content);
    let pad = 2.0;
    let expected = UiRect { x: content.x - pad, y: content.y - pad, width: content.width + 2.0 * pad, height: content.height + 2.0 * pad };
    assert!(editor.tree().iter().any(|(_, node)| node.name == "SpriteAtlasPagePreview::Padding" && node.computed_rect == expected));

    let anchor = [origin[0] + 0.35, origin[1] + 1.15];
    let source = atlas_transform(editor).to_source(anchor);
    wheel(editor, anchor, 3.0);
    let zoomed = atlas_transform(editor);
    let anchor_error = assert_point(zoomed.to_canvas(source), anchor);
    let other = (stripes.page_index + 1) % manifest.pages.len() as u32;
    show_page(editor, &atlas, other);
    show_page(editor, &atlas, stripes.page_index);
    assert_point(atlas_transform(editor).to_canvas(source), anchor);
    editor.click("SpriteAtlasFitBtn");
    let page = &manifest.pages[stripes.page_index as usize];
    let [x, y, w, h] = atlas_transform(editor).image([page.width, page.height]);
    let viewport = view(editor, ATLAS_VIEW);
    assert!(w <= viewport.width + 0.002 && h <= viewport.height + 0.002);
    assert!((w - viewport.width).abs().min((h - viewport.height).abs()) < 0.002);
    assert_point([x + w * 0.5, y + h * 0.5], center(viewport));

    show_page(editor, &atlas, panel.page_index);
    editor.click("SpriteAtlasInspectEntryBtn");
    editor.click(&crate::sprite_atlas_ui::entry_choice(panel_index, panel.key));
    editor.click("SpriteAtlasOneToOneBtn");
    select_asset(editor, &project.join(PANEL));
    editor.click("SpriteSrgbToggle");
    editor.click("SpriteImportApplyBtn");
    select_asset(editor, &atlas);
    editor.click("SpriteAtlasPackBtn");
    super::wait_for_pack(editor);
    let updated = catalog(project).manifest(guid).unwrap().clone();
    let (_, moved) = region(&updated, project, PANEL, 3);
    assert_eq!(moved.key, panel.key);
    assert_ne!(moved.page_index, panel.page_index);
    assert!(!updated.pages[moved.page_index as usize].srgb);
    assert_eq!(crate::sprite_atlas_ui::preview_atlas_page(&editor.state), Some((atlas.clone(), moved.page_index)));
    assert!(find_named_rect(&editor.tree(), "AtlasEntryDetail").is_some());
    assert_one_to_one(atlas_transform(editor), [0.0; 2]);
    let draw_after = atlas_draws(editor, output, "atlas-nav-after.png")?;
    assert_eq!(draw_before.map(|(order, guid, _)| (order, guid)), draw_after.map(|(order, guid, _)| (order, guid)));
    assert!(draw_after[0].2 != draw_after[2].2 && draw_after[1].2 != draw_after[2].2);

    let published = catalog(project).page_path(&updated, moved.page_index).unwrap();
    let bytes = std::fs::read(&published)?;
    std::fs::remove_file(&published)?;
    editor.state.refresh_assets();
    editor.capture(&output.join("atlas-nav-missing.png"))?;
    let draft = editor.state.sprite_atlas.as_ref().unwrap();
    assert!(draft.page_preview_error(moved.page_index).is_some());
    assert!(draft.page_preview_error(panel.page_index).is_none());
    std::fs::write(published, bytes)?;
    editor.state.refresh_assets();
    editor.capture(&output.join("atlas-nav-restored.png"))?;
    assert!(editor.state.sprite_atlas.as_ref().unwrap().page_preview_error(moved.page_index).is_none());
    println!("UA-05 Atlas 150%: 32 stripe texels, 1 physical px / {:.6} logical px, live middle pan, pointer anchor error {anchor_error:.6} px, Fit, exact padding, 0→1→0 binding and stable Repack, page error/recovery", 1.0 / DPI);
    Ok(())
}

fn atlas_draws(editor: &mut Verification, output: &Path, file: &str) -> Result<[(i32, me_base::AssetGuid, u16); 3], Box<dyn std::error::Error>> {
    editor.capture(&output.join(file))?;
    let mut draws = editor.app.world.resource::<me_render::ExtractedScene>().sprites.iter().map(|sprite| {
        let reference = SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id };
        let loaded = editor.compositor.resolved_sprite(&reference).unwrap();
        (sprite.sort_key.1, loaded.key.guid, loaded.texture.texture)
    }).collect::<Vec<_>>();
    draws.sort_by_key(|&(order, ..)| order);
    Ok(draws.try_into().unwrap())
}

fn verify_slice(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    select_asset(editor, &project.join(STRIPES));
    editor.click("SpriteEditorOpenBtn");
    editor.click("SpriteSliceOneToOneBtn");
    let from = center(view(editor, SLICE_VIEW));
    let to = [from[0] + 23.0, from[1] - 17.0];
    let before = assert_one_to_one(slice_transform(editor), [0.0; 2]);
    pointer(editor, MouseButton::Middle, ElementState::Pressed, from);
    editor.move_cursor(to);
    let origin = assert_one_to_one(slice_transform(editor), [0.0; 2]);
    assert_eq!(origin, [before[0] + 23.0, before[1] - 17.0]);
    pointer(editor, MouseButton::Middle, ElementState::Released, to);
    assert_stripes(&editor.capture(&output.join("slice-nav-150.png"))?, origin);
    let anchor = [origin[0] + 2.35, origin[1] + 1.15];
    let source = slice_transform(editor).to_source(anchor);
    wheel(editor, anchor, 3.0);
    let anchor_error = assert_point(slice_transform(editor).to_canvas(source), anchor);
    editor.click("SpriteSliceFitBtn");
    let [x, y, w, h] = slice_transform(editor).image([8, 4]);
    let viewport = view(editor, SLICE_VIEW);
    assert_point([x + w * 0.5, y + h * 0.5], center(viewport));
    assert!((w - viewport.width + 20.0).abs().min((h - viewport.height + 20.0).abs()) < 0.002);
    editor.click("SpriteEditorCancelBtn");

    select_asset(editor, &project.join(PANEL));
    editor.click("SpriteEditorOpenBtn");
    editor.click("SpriteSliceOneToOneBtn");
    let camera = slice_transform(editor);
    let start = assert_one_to_one(camera, [18.0, 2.0]);
    let end = camera.to_canvas([19.0, 2.0]);
    drag_slice(editor, start, end);
    let draft = editor.state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.settings.slices[0].rect_px, [2, 2, 17, 12]);
    assert_eq!(draft.undo.len(), 1);
    editor.click("SpriteSliceUndoBtn");
    assert_eq!(editor.state.sprite_import.as_ref().unwrap().settings.slices[0].rect_px, [2, 2, 16, 12]);

    let anchor = camera.to_canvas([10.0, 8.0]);
    wheel(editor, anchor, 16.0);
    let camera = slice_transform(editor);
    assert_point(camera.to_canvas([10.0, 8.0]), anchor);
    drag_slice(editor, anchor, camera.to_canvas([12.0, 10.0]));
    let draft = editor.state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.undo.len(), 1);
    assert_point(draft.settings.slices[0].pivot.unwrap(), [0.625, 1.0 / 3.0]);
    editor.click("SpriteSliceUndoBtn");
    drag_slice(editor, camera.to_canvas([4.0, 8.0]), camera.to_canvas([5.0, 8.0]));
    let draft = editor.state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.undo.len(), 1);
    assert_eq!(draft.settings.slices[0].border, Some([3.0, 3.0, 4.0, 1.0]));
    editor.click("SpriteSliceUndoBtn");
    editor.click("SpriteEditorApplyBtn");
    assert_point(slice_transform(editor).to_canvas([10.0, 8.0]), anchor);
    println!("UA-05 Slice 150%: 32 stripe texels, 1 physical px / {:.6} logical px, middle delta [23, -17] px, pointer anchor error {anchor_error:.6} px, Fit, 1 px resize, Pivot, Border and single Undo", 1.0 / DPI);
    Ok(())
}

fn drag_slice(editor: &mut Verification, from: [f32; 2], to: [f32; 2]) {
    pointer(editor, MouseButton::Left, ElementState::Pressed, from);
    pointer(editor, MouseButton::Left, ElementState::Released, to);
}
