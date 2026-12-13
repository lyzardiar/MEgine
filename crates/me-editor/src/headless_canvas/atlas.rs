//! Phase 2A editor authoring and Game View tests in a background process.

use super::{Verification, VerifyResult, copy_fixture};
use crate::controls_ctx::find_named_rect;
use crate::game_input::{GamePixelStatus, GameViewportMetrics, live_game_pixel_status, physical_game_slot};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusPanel, GameAspect};
use me_base::SpriteDrawMode;
use me_gpu::OffscreenCaptureTarget;
use me_render::{Camera3D, CameraClearFlags, CameraProjection, PixelPerfectLayout, RenderPipelineAsset, SpriteRenderer};
use me_scene::{SceneActive, UiImage};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::path::Path;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

mod preview_navigation;
pub(super) mod project_slices;
#[cfg(test)]
mod sprite_recovery;
mod layout_focus;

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
    let panel_sidecar = me_asset::AssetMeta::sidecar_path(&project.join(PANEL));
    let saved_panel = std::fs::read(&panel_sidecar)?;
    let navigation = preview_navigation::verify(&mut editor, &project, &output);
    std::fs::write(panel_sidecar, saved_panel)?;
    navigation?;
    layout_focus::run(&std::env::current_dir()?, &output.join("layout-focus"))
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
    for _ in 0..entry.page_index { editor.click(crate::sprite_atlas_ui::PAGE_NEXT); }
    let before = editor.capture(&output.join("atlas-small-entry-unselected.png"))?;
    editor.click("SpriteAtlasInspectEntryBtn");
    editor.click(&crate::sprite_atlas_ui::entry_choice(index, entry.key));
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

fn game_pane(editor: &mut Verification, size: [u32; 2]) -> (UiTree, UiRect) {
    editor.app.tick_edit_only();
    let mut tree = UiTree::new();
    let [w, h] = size.map(|axis| axis as f32);
    let root = crate::viewport_tabs::build_game_pane(&mut tree, &mut editor.app, &editor.state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    let paint = me_ui::UiPainter::collect(&tree);
    let slot = paint.viewports.iter().find(|slot| slot.view_id == 2).map_or(UiRect::default(), |slot| slot.rect);
    editor.state.sync_game_slot(&mut editor.app, slot);
    (tree, physical_game_slot(slot).unwrap_or_default())
}

fn click_game(editor: &mut Verification, tree: &UiTree, [x, y]: [f32; 2]) {
    for action in [ElementState::Pressed, ElementState::Released] {
        editor.controls.handle_cursor_moved(x, y, Some(tree), &mut editor.state, &mut editor.app);
        editor.controls.handle_mouse_button(MouseButton::Left, action, tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        editor.state.flush_game_input(&mut editor.app);
    }
}

fn active_pixel_layout(editor: &Verification) -> PixelPerfectLayout {
    let GamePixelStatus::Active(layout) = live_game_pixel_status(&editor.app.world) else {
        panic!("Expected active pixel camera, found {:?}", live_game_pixel_status(&editor.app.world));
    };
    layout
}

fn capture_pixel_slot(editor: &mut Verification, tree: &UiTree, pane: [u32; 2], slot: UiRect, path: &Path) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    let target = OffscreenCaptureTarget::new(&editor.gpu, pane[0], pane[1]);
    let pixels = editor.capture_tree(tree, Some((&target, pane)), path)?;
    let [x, y, w, h] = [slot.x, slot.y, slot.width, slot.height].map(|axis| axis as u32);
    let frame = editor.app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
    assert_eq!(frame.view().unwrap().viewport.target_size, [w, h]);
    Ok(image::imageops::crop_imm(&pixels, x, y, w, h).to_image())
}

fn check_stripes(image: &image::RgbaImage, layout: PixelPerfectLayout) {
    let [ox, oy, _, _] = layout.world_rect();
    let k = layout.scale;
    let x = (ox + i64::from(156 * k)) as u32;
    let y = (oy + i64::from(90 * k)) as u32;
    for i in 0..8 * k {
        let expected = if (i / k).is_multiple_of(2) { [255, 0, 0, 255] } else { [0, 255, 255, 255] };
        assert_eq!(image.get_pixel(x + i, y).0, expected, "stripe {i} at ({x},{y}) with {image:?}", image = image.dimensions());
    }
    println!("Game {}x{}: RT {:?}, {}x, world {:?}, crop {:?}, 8 stripe runs of {} px at ({x},{y})",
        image.width(), image.height(), layout.reference_resolution, k, layout.world_rect(), layout.crop(), k);
}

fn verify_pixel_game(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    open_scene(editor, &project.join(MAIN));
    editor.state.game_aspect = GameAspect::Free;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.25;
    verify_pixel_camera_fields(editor, project);
    let edit_pose = editor.snapshot();
    editor.click("PlayButton");
    let marker = editor.entity("Marker");
    let marker_active = |editor: &Verification| editor.app.world.get::<SceneActive>(marker).unwrap().0;
    assert!(!marker_active(editor));
    for ([w, h], scale, rect, crop) in [
        ([960, 540], 3, [0, 0, 960, 540], [0; 4]),
        ([1280, 720], 4, [0, 0, 1280, 720], [0; 4]),
        ([1025, 769], 3, [32, 114, 960, 540], [0; 4]),
        ([240, 135], 1, [-40, -23, 320, 180], [40, 40, 23, 22]),
    ] {
        let pane = [w, h + 29];
        let (tree, slot) = game_pane(editor, pane);
        let layout = active_pixel_layout(editor);
        assert_eq!((layout.scale, layout.world_rect(), layout.crop()), (scale, rect, crop));
        assert_eq!([slot.width, slot.height], [w as f32, h as f32]);
        let name = format!("pixel-{w}-{h}");
        let image = capture_pixel_slot(editor, &tree, pane, slot, &output.join(format!("{name}-pane.png")))?;
        check_stripes(&image, layout);
        image.save(output.join(format!("{name}.png")))?;
        if [w, h] == [1025, 769] {
            for (x, y) in [(2, 2), (31, 114), (992, 114), (32, 113), (32, 654)] {
                assert_eq!(image.get_pixel(x, y).0, [0, 0, 0, 255]);
            }
            assert_ne!(image.get_pixel(8, 8).0, [0, 0, 0, 255], "Canvas paints in the world black bar");
            for (x, y) in [(32, 114), (991, 653)] { assert_ne!(image.get_pixel(x, y).0, [0, 0, 0, 255]); }
        }
    }

    editor.state.game_show_stats = true;
    let (tree, slot) = game_pane(editor, [240, 164]);
    for text in ["240×135 px · Free", "Active · Cropped", "320×180 px · 1×", "(-40,-23,320,180)", "40/40/23/22 px"] {
        let node = tree.iter().map(|(_, node)| node).find(|node| matches!(&node.kind, WidgetKind::Label { text: value, .. } if value == text))
            .unwrap_or_else(|| panic!("missing narrow Game Stats value {text}"));
        let bounds = node.computed_rect;
        assert!(bounds.y >= slot.y && bounds.y + bounds.height <= slot.y + slot.height, "{text} must be visible vertically in the narrow Game slot");
        assert!(bounds.x >= slot.x && bounds.x + bounds.width <= slot.x + slot.width, "{text} must be visible horizontally in the narrow Game slot");
        let WidgetKind::Label { font_size, .. } = &node.kind else { unreachable!() };
        assert!(crate::kit::measure(text, *font_size, node.style.font) <= bounds.width + 0.5, "{text} must not be ellipsized");
    }
    let toolbar_stats = find_named_rect(&tree, "GameStatsBtn").unwrap();
    assert!(toolbar_stats.x + toolbar_stats.width <= 240.0);
    editor.state.game_show_stats = false;

    let (tree, _) = game_pane(editor, [1025, 29]);
    assert_eq!(live_game_pixel_status(&editor.app.world), GamePixelStatus::Paused);
    let paint = me_ui::UiPainter::collect(&tree);
    assert!(crate::collect_active_views(&mut editor.app, &editor.state, &paint).2.is_none());
    let [w, h] = [1025, 798];
    let (tree, slot) = game_pane(editor, [w, h]);
    assert_eq!(active_pixel_layout(editor).world_rect(), [32, 114, 960, 540]);
    click_game(editor, &tree, [slot.x + 2.0, slot.y + 2.0]);
    assert!(!marker_active(editor));
    click_game(editor, &tree, [slot.x + 8.0, slot.y + 8.0]);
    assert!(marker_active(editor));
    capture_pixel_slot(editor, &tree, [w, h], slot, &output.join("pixel-click-pane.png"))?.save(output.join("pixel-click.png"))?;

    editor.state.game_aspect = GameAspect::Ratio16x9;
    editor.app.world.resource_mut::<GameViewportMetrics>().dpi_scale = 1.25;
    let pane = [1100, 569];
    let (tree, slot) = game_pane(editor, pane);
    assert_eq!(slot, UiRect { x: 70.0, y: 29.0, width: 960.0, height: 540.0 });
    let layout = active_pixel_layout(editor);
    assert_eq!((layout.scale, layout.world_rect()), (3, [0, 0, 960, 540]));
    let image = capture_pixel_slot(editor, &tree, pane, slot, &output.join("pixel-dpi-125-pane.png"))?;
    check_stripes(&image, layout);
    let toggle = editor.entity("Toggle");
    let frame = editor.app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
    let button = frame.node(toggle).unwrap().target_rect;
    let viewport = frame.view().unwrap().viewport;
    assert_eq!(viewport.dpi_scale, 1.25);
    assert_eq!(button, UiRect { x: 5.0, y: 5.0, width: 30.0, height: 25.0 });
    let target = [button.x + button.width * 0.5, button.y + button.height * 0.5];
    let logical = viewport.target_to_window(target).unwrap().map(|axis| axis / viewport.dpi_scale);
    let physical = logical.map(|axis| axis * viewport.dpi_scale);
    click_game(editor, &tree, [slot.x - 2.0, physical[1]]);
    assert!(marker_active(editor), "pane letterbox must not trigger Canvas");
    click_game(editor, &tree, physical);
    assert!(!marker_active(editor), "DPI 1.25 click in the actual button must toggle");
    println!("Game DPI 1.25 + Render Scale 1.25: slot {slot:?}, button {button:?}, logical pointer {logical:?} -> physical {physical:?}");

    editor.state.game_aspect = GameAspect::Free;
    editor.app.world.resource_mut::<GameViewportMetrics>().dpi_scale = 1.0;
    editor.click("PauseButton");
    click_game(editor, &tree, physical);
    assert!(!marker_active(editor));
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    assert_eq!(editor.snapshot(), edit_pose);
    let camera = editor.entity("Camera");
    assert_eq!(editor.state.selected, Some(camera));
    println!("Game pixel camera: zero slot and recovery, world-bar and panel-bar clicks, DPI hit, Play/Pause/Stop passed");
    Ok(())
}

fn enter_pixel_field(editor: &mut Verification, value: &str) {
    let key = |editor: &mut Verification, code, text| {
        editor.controls.route_key(EditorKeyInput { code, pressed: true, repeat: false, text }, &mut editor.state, &mut editor.app, None);
    };
    editor.controls.modifiers = ModifiersState::CONTROL;
    key(editor, Some(KeyCode::KeyA), None);
    editor.controls.modifiers = ModifiersState::empty();
    key(editor, None, Some(value));
    key(editor, Some(KeyCode::Enter), None);
}

fn verify_pixel_camera_fields(editor: &mut Verification, project: &Path) {
    select_entity(editor, "Camera");
    let camera = editor.entity("Camera");
    editor.click("CamPixelPerfectToggle");
    assert!(editor.app.world.get::<Camera3D>(camera).unwrap().pixel_perfect_2d.is_none());
    editor.click("CamPixelPerfectToggle");
    let original = *editor.app.world.get::<Camera3D>(camera).unwrap();
    game_pane(editor, [960, 569]);

    for (field, invalid) in [("CamPixelRefX", "0"), ("CamPixelRefY", "4097"), ("CamPixelPpu", "1.5")] {
        editor.click(&format!("CanvasEdit_{field}"));
        let before = editor.app.world.resource::<me_scene::TransactionLog>().undo_len();
        enter_pixel_field(editor, invalid);
        assert_eq!(editor.state.numeric_field.as_deref(), Some(field));
        assert_eq!(editor.state.numeric_draft, invalid);
        assert!(find_named_rect(&editor.tree(), "CamPixelFieldError").is_some());
        assert_eq!(*editor.app.world.get::<Camera3D>(camera).unwrap(), original);
        assert_eq!(editor.app.world.resource::<me_scene::TransactionLog>().undo_len(), before);
        assert_eq!(active_pixel_layout(editor).reference_resolution, [320, 180]);
    }
    enter_pixel_field(editor, "16");
    assert_eq!(editor.app.world.get::<Camera3D>(camera).unwrap().pixel_perfect_2d.unwrap().assets_pixels_per_unit, 16);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(*editor.app.world.get::<Camera3D>(camera).unwrap(), original);
    assert!(editor.state.redo(&mut editor.app).is_some());
    select_entity(editor, "Stripes");
    assert!(find_named_rect(&editor.tree(), "SpritePixelGridStatus").is_some());
    assert_eq!(active_pixel_layout(editor).scale, 3);

    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    open_scene(editor, &project.join(MAIN));
    select_entity(editor, "Camera");
    let camera = editor.entity("Camera");
    assert_eq!(editor.app.world.get::<Camera3D>(camera).unwrap().pixel_perfect_2d.unwrap().assets_pixels_per_unit, 16);
    editor.click("CanvasEdit_CamPixelPpu");
    enter_pixel_field(editor, "32");
    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    assert!(!editor.state.scene_dirty);

    verify_pixel_camera_fallbacks(editor, camera, original);
    println!("Game pixel camera fields: independent invalid buffers, valid transaction, Undo/Redo, Sprite PPU, save/reopen and fallbacks passed");
}

fn verify_pixel_camera_fallbacks(editor: &mut Verification, camera: me_ecs::Entity, original: Camera3D) {
    let fallback = |editor: &mut Verification, reason: &str| {
        let (tree, _) = game_pane(editor, [960, 569]);
        let status = live_game_pixel_status(&editor.app.world);
        assert!(matches!(status, GamePixelStatus::Unavailable(actual) if actual.contains(reason)), "{status:?}");
        assert!(tree.iter().any(|(_, node)| node.name == "GamePixelPerfectStatus" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Pixel Perfect unavailable")));
        let frame = editor.app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
        assert_eq!(frame.view().unwrap().viewport.target_size, [1200, 675]);
    };
    for (settings, reason) in [
        (Camera3D { projection: CameraProjection::Perspective, ..original }, "Orthographic"),
        (Camera3D { clear_flags: CameraClearFlags::Skybox, ..original }, "Solid Color"),
        (Camera3D { pixel_perfect_2d: Some(me_render::PixelPerfectCamera2D { reference_resolution: [0, 180], assets_pixels_per_unit: 32 }), ..original }, "1..=4096"),
    ] {
        *editor.app.world.get_mut::<Camera3D>(camera).unwrap() = settings;
        fallback(editor, reason);
    }
    *editor.app.world.get_mut::<Camera3D>(camera).unwrap() = original;
    let pose = *editor.app.world.get::<me_ecs::LocalTransform>(camera).unwrap();
    editor.app.world.get_mut::<me_ecs::LocalTransform>(camera).unwrap().rotation = me_base::Quat::from_rotation_z(0.1).to_array();
    fallback(editor, "aligned to world XY");
    *editor.app.world.get_mut::<me_ecs::LocalTransform>(camera).unwrap() = pose;
    let mesh = editor.app.world.spawn((me_render::MeshRenderer::default(), me_ecs::WorldTransform::default())).id();
    fallback(editor, "3D draws");
    editor.app.world.despawn(mesh);

    let limit = editor.app.world.resource::<GameViewportMetrics>().texture_limit;
    editor.app.world.resource_mut::<GameViewportMetrics>().texture_limit = 256;
    game_pane(editor, [960, 569]);
    assert!(matches!(live_game_pixel_status(&editor.app.world), GamePixelStatus::Unavailable(reason) if reason.contains("Reference Resolution exceeds")));
    editor.app.world.resource_mut::<GameViewportMetrics>().texture_limit = limit;

    let replacement = editor.app.world.spawn((Camera3D { pixel_perfect_2d: None, ..original }, pose, me_ecs::WorldTransform::default())).id();
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().active = false;
    game_pane(editor, [960, 569]);
    assert_eq!(live_game_pixel_status(&editor.app.world), GamePixelStatus::Disabled);
    assert!(find_named_rect(&editor.tree(), "CamPixelStatus").is_some());
    editor.app.world.despawn(replacement);
    game_pane(editor, [960, 569]);
    assert_eq!(live_game_pixel_status(&editor.app.world), GamePixelStatus::NoCamera);
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().active = true;
    game_pane(editor, [960, 569]);
    assert_eq!(active_pixel_layout(editor).scale, 3);
}
