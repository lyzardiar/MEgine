//! Phase 2A editor authoring and Game View tests in a background process.

use super::{Verification, VerifyResult, copy_fixture};
use crate::controls_ctx::find_named_rect;
use crate::game_input::GameViewportMetrics;
use crate::state::{EditorLayout, FocusPanel, GameAspect};
use me_base::SpriteDrawMode;
use me_gpu::OffscreenCaptureTarget;
use me_render::{Camera3D, ExtractedScene, RenderPipelineAsset, SpriteRenderer};
use me_scene::{SceneActive, UiImage};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::path::Path;
use winit::event::{ElementState, MouseButton};

mod preview_navigation;
pub(super) mod project_slices;
#[cfg(test)]
mod sprite_recovery;

const PACK: &str = "assets/sprite-atlas-pixel-perfect";
const ATLAS: &str = "assets/sprite-atlas-pixel-perfect/Fixture.spriteatlas.ron";
const PANEL: &str = "assets/sprite-atlas-pixel-perfect/Textures/Panel.png";
const MAIN: &str = "assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron";
const SLICING: &str = "assets/sprite-atlas-pixel-perfect/scenes/Slicing.mscene.ron";

pub(super) fn verify(output: &Path) -> VerifyResult {
    std::fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    copy_fixture(&std::env::current_dir()?.join(PACK), &project.join(PACK))?;
    me_asset::bake_sprite_atlases(&project, false)?;
    let mut editor = Verification::new(&project)?;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    let gpu_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit: gpu_limit, dpi_scale: 1.0 });
    verify_cold_preview(&mut editor, &project, &output)?;
    verify_authoring(&mut editor, &project, &output)?;
    open_scene(&mut editor, &project.join(SLICING));
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    capture_game(&mut editor, [960, 540], &output.join("slicing.png"))?;
    verify_pixel_game(&mut editor, &project, &output)?;
    verify_atlas_create(&output)?;
    preview_navigation::verify(&mut editor, &project, &output)?;
    Ok(())
}

fn verify_cold_preview(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    let atlas_path = project.join(ATLAS);
    let guid = crate::canvas_preview::asset_meta(&atlas_path).unwrap().guid;
    let panel = crate::canvas_preview::asset_meta(&project.join(PANEL)).unwrap().guid;
    let catalog = me_asset::SpriteAtlasCatalog::open(project, &me_asset::SpriteAssetIndex::scan(project)?)?;
    let manifest = catalog.manifest(guid).unwrap();
    assert_eq!(manifest.pages.len(), 3);
    let (index, entry) = manifest.entries.iter().enumerate().find(|(_, entry)| entry.key.guid == panel && entry.key.slice_id == 3).unwrap();
    assert!(editor.state.sprite_atlas.is_none());
    select_asset(editor, &atlas_path);
    let tree = editor.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "AtlasPageNumber" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Page 1 of 3")));
    assert_eq!(crate::sprite_atlas_ui::preview_atlas_page(&editor.state), Some((atlas_path.clone(), 0)));
    let first = editor.capture(&output.join("atlas-cold-page-1.png"))?;
    let view = find_named_rect(&tree, "SpriteAtlasPagePreview").expect("cold atlas preview slot");
    assert!(preview_pixels(&first, view, |[r, g, b, _]| r.abs_diff(g).max(g.abs_diff(b)) > 35) > 100, "cold atlas page must contain texture pixels");
    for _ in 0..entry.page_index { editor.click("SpriteAtlasNextPageBtn"); }
    let before = editor.capture(&output.join("atlas-small-entry-unselected.png"))?;
    editor.click("SpriteAtlasInspectEntryBtn");
    editor.click(&format!("SpriteAtlasEntry_{index}"));
    let highlight = find_named_rect(&editor.tree(), "SpriteAtlasPagePreview::region").expect("selected Sprite outline");
    assert!(highlight.width >= 4.0 && highlight.height >= 4.0);
    let after = editor.capture(&output.join("atlas-small-entry-selected.png"))?;
    let warm = |[r, g, b, _]: [u8; 4]| r > 180 && r > g && g.saturating_sub(b) > 28;
    let highlight_pixels = preview_pixels(&after, highlight, warm).saturating_sub(preview_pixels(&before, highlight, warm));
    assert!(highlight_pixels > 0, "selected outline must be visible in the captured pixels");
    editor.click("SpriteAtlasPackBtn");
    wait_for_pack(editor);
    assert_eq!(crate::sprite_atlas_ui::preview_atlas_page(&editor.state), Some((atlas_path, entry.page_index)));
    assert!(find_named_rect(&editor.tree(), "AtlasEntryDetail").is_some());
    println!("Cold Sprite Atlas: 3 published pages, first page texture visible, {highlight_pixels} new highlight pixels for slice #3, selection retained after Repack");
    Ok(())
}

fn wait_for_pack(editor: &mut Verification) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while editor.state.sprite_atlas.as_ref().is_some_and(crate::sprite_atlas_ui::AtlasDraft::packing) {
        assert!(std::time::Instant::now() < deadline, "Sprite Atlas Pack timed out");
        std::thread::sleep(std::time::Duration::from_millis(10));
        crate::sprite_atlas_ui::poll_pack(&mut editor.state);
    }
}

fn preview_pixels(image: &image::RgbaImage, rect: UiRect, mut matches: impl FnMut([u8; 4]) -> bool) -> usize {
    let x = rect.x.floor() as u32..((rect.x + rect.width).ceil() as u32).min(image.width());
    let y = rect.y.floor() as u32..((rect.y + rect.height).ceil() as u32).min(image.height());
    y.flat_map(|y| x.clone().map(move |x| (x, y))).filter(|&(x, y)| matches(image.get_pixel(x, y).0)).count()
}

fn open_scene(editor: &mut Verification, path: &Path) {
    editor.state.load_mscene_path_into_viewport(path, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.app.tick_edit_only();
    assert_eq!(editor.state.active_scene_path.as_deref(), Some(path));
}

fn select_asset(editor: &mut Verification, path: &Path) {
    editor.state.open_dock_panel("project", "Project", &["console"]);
    editor.state.open_folder(path.parent().unwrap().to_owned());
    let index = editor.state.project_items().iter().position(|entry| entry.path == path).unwrap();
    editor.click(&format!("ProjItem_{index}"));
    assert_eq!(editor.state.selected_asset.as_deref(), Some(path));
}

fn select_entity(editor: &mut Verification, name: &str) {
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.state.select_by_name(&mut editor.app, name);
}

fn verify_authoring(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    let scene = project.join(SLICING);
    let scene_meta = me_asset::AssetMeta::sidecar_path(&scene);
    let original_scene_meta = std::fs::read(&scene_meta)?;
    let panel = project.join(PANEL);
    let original_meta = crate::canvas_preview::asset_meta(&panel).unwrap();
    open_scene(editor, &scene);
    select_asset(editor, &panel);
    editor.click("SpriteEditorOpenBtn");
    if find_named_rect(&editor.tree(), "SpriteSliceSelect_3").is_none() { editor.click("SpriteSliceListPickBtn"); }
    editor.click("SpriteSliceSelect_3");
    editor.click("CanvasEdit_SliceName");
    editor.controls.handle_ime_commit("Verified Panel", &mut editor.state);
    editor.click("SpriteEditorApplyBtn");
    let meta = crate::canvas_preview::asset_meta(&panel).unwrap();
    assert_eq!(meta.guid, original_meta.guid);
    assert_eq!(meta.sprite.next_slice_id, original_meta.sprite.next_slice_id);
    assert_eq!(meta.sprite.slices[0].id, 3);
    assert_eq!(meta.sprite.slices[0].rect_px, [2, 2, 16, 12]);
    assert_eq!(meta.sprite.slices[0].name, "Verified Panel");
    let guide_tree = editor.tree();
    let guides = editor.capture(&output.join("01-sprite-editor.png"))?;
    let mut painted_lines = std::collections::BTreeSet::new();
    for (_, node) in guide_tree.iter().filter(|(_, node)| matches!(node.name.as_str(), "SpriteSliceCanvas::BorderV" | "SpriteSliceCanvas::BorderH")) {
        let rect = node.computed_rect;
        if preview_pixels(&guides, rect, |[r, g, b, _]| g.saturating_sub(r) > 25 && b.saturating_sub(g) > 12 && b > 175) > 0 {
            let coordinate = if node.name.ends_with('V') { rect.x } else { rect.y };
            painted_lines.insert((&node.name, coordinate.round() as i32));
        }
    }
    assert_eq!(painted_lines.len(), 4, "four nine-slice guides must be visible in the captured pixels: {painted_lines:?}");
    for edge in ["L", "B", "R", "T"] {
        assert!(find_named_rect(&guide_tree, &format!("SpriteSliceCanvas::Border{edge}Label")).is_some());
    }
    println!("Sprite Editor: captured pixels on all four nine-slice guides and all edge labels present");
    editor.click("SpriteEditorCancelBtn");

    select_asset(editor, &project.join(ATLAS));
    editor.click("SpriteAtlasPackBtn");
    wait_for_pack(editor);
    editor.capture(&output.join("02-atlas-inspector.png"))?;
    let catalog = me_asset::SpriteAtlasCatalog::open(project, &me_asset::SpriteAssetIndex::scan(project)?)?;
    let (_, packed) = catalog.lookup(me_asset::SpriteKey { guid: meta.guid, slice_id: 3 }).expect("Editor Pack published slice #3");
    assert_eq!(packed.source_size_px, [16, 12]);
    select_asset(editor, &panel);
    let asset_index = editor.state.asset_index.iter().position(|entry| entry.path == panel).unwrap();
    select_entity(editor, "World Panel");
    editor.click("SpriteAssetPickBtn");
    editor.click("CanvasPick_SpriteAssetPickBtn_none");
    editor.click("SpriteAssetPickBtn");
    editor.click(&format!("CanvasPick_SpriteAssetPickBtn_{asset_index}-3"));
    let entity = editor.entity("World Panel");
    assert_eq!(editor.app.world.get::<SpriteRenderer>(entity).unwrap().sprite_slice_id, 3);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<SpriteRenderer>(entity).unwrap().sprite_guid.is_none());
    assert!(editor.state.redo(&mut editor.app).is_some());
    set_draw_mode(editor, "SpriteDrawModePickBtn", 1);
    assert_eq!(editor.app.world.get::<SpriteRenderer>(entity).unwrap().draw_mode, SpriteDrawMode::Sliced);
    set_draw_mode(editor, "SpriteDrawModePickBtn", 2);
    select_entity(editor, "Canvas Panel");
    editor.click("UiImgSpritePickBtn");
    editor.click(&format!("CanvasPick_UiImgSpritePickBtn_{asset_index}-3"));
    set_draw_mode(editor, "UiImgDrawModePickBtn", 1);
    let image = editor.entity("Canvas Panel");
    assert_eq!(editor.app.world.get::<UiImage>(image).unwrap().draw_mode, SpriteDrawMode::Sliced);
    set_draw_mode(editor, "UiImgDrawModePickBtn", 2);

    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    assert_eq!(std::fs::read(scene_meta)?, original_scene_meta);
    assert!(!editor.state.scene_dirty);
    open_scene(editor, &scene);
    let world = editor.entity("World Panel");
    let canvas = editor.entity("Canvas Panel");
    let sprite = editor.app.world.get::<SpriteRenderer>(world).unwrap();
    let image = editor.app.world.get::<UiImage>(canvas).unwrap();
    assert_eq!((sprite.sprite_guid, sprite.sprite_path.as_str(), sprite.sprite_slice_id, sprite.draw_mode, sprite.size),
        (Some(meta.guid), PANEL, 3, SpriteDrawMode::Tiled, Some([0.31, 0.21])));
    assert_eq!((image.sprite_guid, image.sprite_path.as_str(), image.sprite_slice_id, image.draw_mode), (Some(meta.guid), PANEL, 3, SpriteDrawMode::Tiled));
    println!("Sprite Editor: renamed slice #3, preserved GUID and rect; Pack, scene rebind/Undo/Redo and save/reopen passed");
    Ok(())
}

fn set_draw_mode(editor: &mut Verification, picker: &str, index: u32) {
    editor.click(picker);
    editor.click(&format!("CanvasPick_{picker}_{index}"));
}

fn verify_atlas_create(output: &Path) -> VerifyResult {
    let project = output.join(format!("create-project-{}", std::process::id()));
    std::fs::create_dir_all(project.join("assets/Textures"))?;
    let stripe = Path::new(PACK).join("Textures/Stripes.png");
    let destination = project.join("assets/Textures/Stripes.png");
    std::fs::copy(&stripe, &destination)?;
    std::fs::copy(me_asset::AssetMeta::sidecar_path(&stripe), me_asset::AssetMeta::sidecar_path(&destination))?;
    let mut editor = Verification::new(&project)?;
    editor.click("Menu_Assets");
    editor.click("MenuSub_assets-create");
    editor.click("MenuNestedSub_assets-create-2d");
    editor.click("AssetCreate_SpriteAtlas");
    let path = editor.state.selected_asset.clone().expect("Created atlas selected");
    assert_eq!(crate::canvas_preview::asset_meta(&path).unwrap().importer, me_asset::ImporterKind::SpriteAtlas);
    assert!(me_asset::SpriteAtlas::load(&path)?.entries.is_empty());
    editor.click("SpriteAtlasAddBtn");
    editor.click("SpriteAtlasAddFolderBtn");
    editor.click("SpriteAtlasFolder_current");
    editor.click("SpriteAtlasPackBtn");
    wait_for_pack(&mut editor);
    let atlas = me_asset::SpriteAtlas::load(&path)?;
    assert_eq!(atlas.entries.len(), 1);
    let catalog = me_asset::SpriteAtlasCatalog::open(&project, &me_asset::SpriteAssetIndex::scan(&project)?)?;
    let meta = crate::canvas_preview::asset_meta(&path).unwrap();
    assert_eq!(catalog.manifest(meta.guid).expect("created atlas is packed").pages.len(), 1);
    editor.capture(&output.join("03-created-atlas.png"))?;
    println!("Sprite Atlas: Assets/Create/2D authored a versioned atlas and its sidecar; folder addition, Pack and reload passed");
    Ok(())
}

fn viewport_tree(size: [u32; 2]) -> UiTree {
    let mut tree = UiTree::new();
    let [width, height] = size.map(|value| value as f32);
    let game = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle { width: Some(width), height: Some(height), ..Default::default() });
    tree.set_root(game);
    tree.compute_layout(width, height);
    tree
}

fn capture_game(editor: &mut Verification, size: [u32; 2], path: &Path) -> VerifyResult {
    let tree = viewport_tree(size);
    let paint = editor.compositor.collect_ui_paint(&tree);
    let (_, _, game) = crate::collect_active_views(&mut editor.app, &editor.state, &paint);
    let (_, w, h) = game.expect("Game View target");
    assert_eq!([w, h], size, "Game View must match the physical slot");
    let target = OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    editor.capture_tree(&tree, Some((&target, size)), path)?;
    Ok(())
}

fn click_game(editor: &mut Verification, size: [u32; 2], x: f32, y: f32) {
    let tree = viewport_tree(size);
    assert_eq!(find_named_rect(&tree, "game_view").unwrap().width, size[0] as f32);
    for action in [ElementState::Pressed, ElementState::Released] {
        editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
        editor.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        editor.state.flush_game_input(&mut editor.app);
    }
}

fn verify_pixel_game(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    open_scene(editor, &project.join(MAIN));
    editor.state.game_aspect = GameAspect::Free;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.25;
    select_entity(editor, "Camera");
    let camera = editor.entity("Camera");
    editor.click("CamPixelPerfectToggle");
    assert!(editor.app.world.get::<Camera3D>(camera).unwrap().pixel_perfect_2d.is_none());
    editor.click("CamPixelPerfectToggle");
    assert!(editor.app.world.get::<Camera3D>(camera).unwrap().pixel_perfect_2d.is_some());
    let edit_pose = editor.snapshot();
    editor.click("PlayButton");
    let marker = editor.entity("Marker");
    assert!(!editor.app.world.get::<SceneActive>(marker).unwrap().0);
    for [w, h] in [[960, 540], [1280, 720], [1025, 769], [240, 135]] {
        let layout = editor.app.world.resource::<ExtractedScene>().pixel_perfect_layout([w, h], editor.gpu.device.limits().max_texture_dimension_2d)?.unwrap();
        println!("Pixel camera Game {w}x{h}: scale={} offset={:?}, world={:?}", layout.scale, layout.offset, layout.world_size);
        capture_game(editor, [w, h], &output.join(format!("pixel-{w}-{h}.png")))?;
    }
    click_game(editor, [1025, 769], 2.0, 2.0);
    assert!(!editor.app.world.get::<SceneActive>(marker).unwrap().0);
    click_game(editor, [1025, 769], 8.0, 8.0);
    assert!(editor.app.world.get::<SceneActive>(marker).unwrap().0);
    capture_game(editor, [1025, 769], &output.join("pixel-click.png"))?;
    editor.click("PauseButton");
    click_game(editor, [1025, 769], 8.0, 8.0);
    assert!(editor.app.world.get::<SceneActive>(marker).unwrap().0);
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    assert_eq!(editor.snapshot(), edit_pose);
    let camera = editor.entity("Camera");
    assert_eq!(editor.state.selected, Some(camera));
    editor.app.world.resource_mut::<GameViewportMetrics>().dpi_scale = 1.50;
    capture_game(editor, [1025, 769], &output.join("pixel-dpi-150.png"))?;
    println!("Pixel camera Game: integer composition at four physical sizes, 150% DPI, render_scale 1.25, HUD click in letterbox and Play/Pause/Stop passed");
    Ok(())
}
