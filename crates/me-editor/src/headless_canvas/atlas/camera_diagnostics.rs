//! Targeted offscreen QA for Game pixel camera and Sprite drawing readouts.

use super::*;
use crate::game_input::{GamePixelStatus, physical_size, pixel_crop, sync_game_view};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_render::{CameraClearFlags, CameraProjection};
use me_scene::{RectTransform, SceneName};
use me_ui::{DockNode, DockTab, SplitAxis};
use std::path::PathBuf;

fn dock(editor: &mut Verification, size: [u32; 2], game_w: u32) {
    let tab = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, false)], active: 0 });
    editor.dimensions = size;
    editor.state.dock.main = DockNode::Split {
        axis: SplitAxis::Horizontal, ratio: (game_w as f32 + 0.1) / (size[0] - 4) as f32,
        first: tab("game_view", "Game"), second: tab("inspector", "Inspector"),
    };
}

fn node<'a>(tree: &'a UiTree, name: &str) -> &'a me_ui::tree::UiNode {
    tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("Missing node {name}")).1
}

fn text<'a>(tree: &'a UiTree, name: &str) -> &'a str {
    let node = node(tree, name);
    let WidgetKind::Label { text, .. } = &node.kind else { panic!("{name} is not a label") };
    text
}

fn absent(tree: &UiTree, name: &str) { assert!(find_named_rect(tree, name).is_none(), "Unexpected {name}"); }

fn fits(tree: &UiTree, name: &str, parent: &str) {
    let node = node(tree, name);
    let rect = node.computed_rect;
    let outer = find_named_rect(tree, parent).unwrap();
    assert!(rect.x >= outer.x && rect.x + rect.width <= outer.x + outer.width + 1.0, "{name} spills {parent}: {rect:?} vs {outer:?}");
}

fn screenshot(editor: &mut Verification, tree: &UiTree, path: &Path) -> VerifyResult {
    let size = editor.dimensions;
    let capture = OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    editor.capture_tree(tree, Some((&capture, size)), path)?;
    Ok(())
}

fn camera(editor: &mut Verification, project: &Path, output: &Path, limit: u32) -> VerifyResult {
    open_scene(editor, &project.join(MAIN));
    select_entity(editor, "Camera");
    let camera = editor.entity("Camera");
    editor.state.game_aspect = GameAspect::Ratio16x9;
    editor.state.game_show_stats = true;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.25;
    dock(editor, [444, 264], 240);
    let tree = editor.tree();
    let slot = find_named_rect(&tree, "game_view").unwrap();
    assert_eq!(physical_size([slot.width, slot.height]), [240, 135]);
    assert_eq!(find_named_rect(&tree, "InspectorBody").unwrap().width, 200.0);
    assert_eq!(text(&tree, "CamPixelStatus"), "Active · Cropped · 1×");
    assert_eq!(text(&tree, "GamePixelPerfectStatus"), "Cropped · 1×");
    assert!(text(&tree, "GamePixelStats::Status").starts_with(text(&tree, "CamPixelStatus")));
    assert_eq!(text(&tree, "GamePixelStats::Rect"), "World Rect (-40, -23, 320, 180)");
    assert_eq!(text(&tree, "GamePixelStats::Crop"), "Crop L/T/R/B 40/23/40/22 px");
    assert_eq!(text(&tree, "CamOrthoDriven"), "Size 2.8125 u · Driven by Pixel Perfect 2D");
    assert_eq!(text(&tree, "CamPixelSize"), "View size 10 × 5.625 u");
    assert_eq!(text(&tree, "CamPixelVisible"), "Visible in slot 7.5 × 4.219 u");
    absent(&tree, "CanvasEdit_CamOrthoSize");
    let stage = find_named_rect(&tree, "GameViewportStage").unwrap();
    let crop = find_named_rect(&tree, "GamePixelStats::Crop").unwrap();
    assert!(crop.y + crop.height <= stage.y + stage.height);
    for name in ["GamePixelPerfectStatus", "GameStatsBtn", "GameGizmosBtn"] { fits(&tree, name, "GameToolbar"); }
    let (game, view) = sync_game_view(&mut editor.app, &editor.state, slot);
    assert_eq!(view.viewport.target_size, [240, 135]);
    let (game, _, _) = game.unwrap();
    let layout = game.pixel_perfect_layout([240, 135], limit)?.unwrap();
    assert_eq!((layout.scale, layout.offset, layout.world_size, pixel_crop(layout)), (1, [-40, -23], [320, 180], [40, 23, 40, 22]));
    screenshot(editor, &tree, &output.join("game-cropped-240x135.png"))?;

    dock(editor, [444, 720], 240);
    let tree = editor.tree();
    let w = find_named_rect(&tree, "CanvasEdit_CamPixelRefX").unwrap();
    let h = find_named_rect(&tree, "CanvasEdit_CamPixelRefY").unwrap();
    assert_eq!(w.x, h.x);
    assert!(w.y < h.y);
    for name in ["CamOrthoDriven", "CamPixelStatus", "CanvasEdit_CamPixelRefX", "CanvasEdit_CamPixelRefY", "CanvasEdit_CamPixelPpu"] { fits(&tree, name, "InspectorBody"); }
    for name in ["CamProjPickBtn::lbl", "CamClearFlagsPickBtn::lbl"] {
        let label = node(&tree, name);
        assert!(label.computed_rect.width >= crate::kit::measure(text(&tree, name), 12.0, me_ui::FontKind::Sans), "{name} must be readable in the 200px Inspector");
    }
    screenshot(editor, &tree, &output.join("inspector-200-cropped.png"))?;
    dock(editor, [404, 720], 200);
    let tree = editor.tree();
    assert_eq!(text(&tree, "GamePixelPerfectStatus"), "1× Cropped");
    for name in ["GamePixelPerfectStatus", "GameAspectBtn", "GameStatsBtn", "GameGizmosBtn"] { fits(&tree, name, "GameToolbar"); }
    dock(editor, [444, 720], 240);

    editor.app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d.as_mut().unwrap().reference_resolution = [320, 307];
    editor.app.world.resource_mut::<GameViewportMetrics>().texture_limit = 256;
    editor.app.tick_edit_only();
    let tree = editor.tree();
    let reason = "Reference Resolution exceeds the GPU texture limit";
    assert_eq!(text(&tree, "CamPixelStatus"), reason);
    assert_eq!(text(&tree, "GamePixelStats::Reason"), reason);
    assert!(node(&tree, "CamPixelStatus").computed_rect.height > 17.0);
    assert!(!node(&tree, "CamPixelStatus").style.ellipsis);
    assert!(find_named_rect(&tree, "CanvasEdit_CamOrthoSize").is_some());
    editor.state.insp_scroll = 135.0;
    let tree = editor.tree();
    let bounds = find_named_rect(&tree, "InspectorBody").unwrap();
    let warning = find_named_rect(&tree, "CamPixelStatus").unwrap();
    assert!(warning.y >= bounds.y && warning.y + warning.height <= bounds.y + bounds.height);
    screenshot(editor, &tree, &output.join("inspector-200-device-limit.png"))?;
    editor.state.insp_scroll = 0.0;
    editor.app.world.resource_mut::<GameViewportMetrics>().texture_limit = 200;
    let tree = editor.tree();
    assert_eq!(text(&tree, "CamPixelStatus"), "Game slot exceeds the GPU texture limit");
    assert_eq!(text(&tree, "GamePixelStats::Reason"), text(&tree, "CamPixelStatus"));
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d.as_mut().unwrap().reference_resolution = [320, 180];
    editor.app.world.resource_mut::<GameViewportMetrics>().texture_limit = limit;

    let other_camera = *editor.app.world.get::<Camera3D>(camera).unwrap();
    let other = editor.app.world.spawn((Camera3D { active: false, ..other_camera }, LocalTransform::default(), WorldTransform::default(), SceneName("Other Camera".into()))).id();
    editor.app.tick_edit_only();
    select_entity(editor, "Other Camera");
    let tree = editor.tree();
    assert!(text(&tree, "CamPixelStatus").starts_with("Non-main camera"));
    assert_eq!(text(&tree, "GamePixelPerfectStatus"), "Cropped · 1×");
    assert!(find_named_rect(&tree, "CanvasEdit_CamOrthoSize").is_some());
    select_entity(editor, "Camera");
    for (projection, clear_flags, reason) in [
        (CameraProjection::Perspective, CameraClearFlags::SolidColor, "Pixel Perfect requires an Orthographic camera"),
        (CameraProjection::Orthographic, CameraClearFlags::Skybox, "Pixel Perfect requires Solid Color clearing"),
    ] {
        let mut cam = editor.app.world.get_mut::<Camera3D>(camera).unwrap();
        cam.projection = projection;
        cam.clear_flags = clear_flags;
        editor.app.tick_edit_only();
        let tree = editor.tree();
        assert_eq!(text(&tree, "CamPixelStatus"), reason);
        assert_eq!(text(&tree, "GamePixelStats::Reason"), reason);
        fits(&tree, "CamPixelStatus", "InspectorBody");
    }
    editor.app.world.get_mut::<Camera3D>(camera).unwrap().active = false;
    editor.app.tick_edit_only();
    let tree = editor.tree();
    assert_eq!(text(&tree, "GamePixelStats::Status"), "No active camera");
    absent(&tree, "GamePixelPerfectStatus");
    editor.app.world.despawn(other);
    *editor.app.world.get_mut::<Camera3D>(camera).unwrap() = other_camera;
    editor.app.tick_edit_only();
    editor.app.world.resource_mut::<GameViewportMetrics>().dpi_scale = 1.25;
    let (zero, view) = sync_game_view(&mut editor.app, &editor.state, UiRect { width: 0.0, ..slot });
    assert!(zero.is_none());
    assert_eq!(view.viewport.target_size, [0, 0]);
    assert!(matches!(GamePixelStatus::for_slot(&editor.app.world, [0, 0]), GamePixelStatus::Paused));
    editor.state.dock.maximized = Some(DockTab::new("inspector", "Inspector", false));
    let tree = editor.tree();
    assert!(text(&tree, "CamPixelStatus").starts_with("Paused"));
    absent(&tree, "CamOrthoDriven");
    editor.state.dock.maximized = None;

    dock(editor, [1214, 700], 960);
    let tree = editor.tree();
    let slot = find_named_rect(&tree, "game_view").unwrap();
    assert_eq!([slot.width, slot.height], [960.0, 540.0]);
    assert_eq!(find_named_rect(&tree, "InspectorBody").unwrap().width / 1.25, 200.0);
    assert!(find_named_rect(&tree, "CanvasEdit_CamPixelRefX").unwrap().y < find_named_rect(&tree, "CanvasEdit_CamPixelRefY").unwrap().y);
    assert_eq!(text(&tree, "CamPixelStatus"), "Active · 3×");
    assert_eq!(text(&tree, "GamePixelPerfectStatus"), "Pixel Perfect 3×");
    assert_eq!(text(&tree, "GamePixelStats::Status"), "Active · 3× · DPI 1.25×");
    assert_eq!(text(&tree, "GamePixelStats::Rect"), "World Rect (0, 0, 960, 540)");
    let (game, view) = sync_game_view(&mut editor.app, &editor.state, slot);
    assert!(game.is_some());
    assert_eq!((view.viewport.target_size, view.viewport.dpi_scale), ([960, 540], 1.25));
    screenshot(editor, &tree, &output.join("game-dpi-125-recovered.png"))?;
    println!("Camera: slot 240×135 at 1×, rect (-40,-23,320,180), crop 40/23/40/22; DPI 1.25 at 960×540 -> 3×; limit={limit}, injected 256, zero resumes, Inspector width 200 logical");
    Ok(())
}

fn sprite_diagnostics(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    open_scene(editor, &project.join(MAIN));
    select_entity(editor, "Stripes");
    let entity = editor.entity("Stripes");
    let original = editor.app.world.get::<SpriteRenderer>(entity).unwrap().clone();
    let bind = |editor: &mut Verification, path: &str, slice_id| {
        let guid = crate::canvas_preview::asset_meta(&project.join(path)).unwrap().guid;
        let mut sprite = editor.app.world.get_mut::<SpriteRenderer>(entity).unwrap();
        sprite.sprite_guid = Some(guid);
        sprite.sprite_path = path.into();
        sprite.sprite_slice_id = slice_id;
        editor.app.tick_edit_only();
    };
    let tree = editor.tree();
    for name in ["SpritePixelPPU", "SpritePixelFilter", "SpritePixelTransform"] { absent(&tree, name); }
    bind(editor, PANEL, 3);
    let tree = editor.tree();
    assert_eq!(text(&tree, "SpritePixelPPU"), "Sprite PPU 100 differs from Camera Assets PPU 32.");
    absent(&tree, "SpritePixelFilter");
    bind(editor, "assets/sprite-atlas-pixel-perfect/Textures/Linear.png", 0);
    let tree = editor.tree();
    assert!(text(&tree, "SpritePixelFilter").starts_with("Linear filtering"));
    *editor.app.world.get_mut::<SpriteRenderer>(entity).unwrap() = original;
    let parent = editor.app.world.spawn((LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(0.1), Vec3::ONE), WorldTransform::default())).id();
    editor.app.world.entity_mut(entity).insert(me_ecs::ParentEntity(parent));
    editor.app.tick_edit_only();
    let tree = editor.tree();
    assert!(text(&tree, "SpritePixelTransform").contains("World XY axes"));
    absent(&tree, "SpritePixelPPU");
    absent(&tree, "SpritePixelFilter");
    screenshot(editor, &tree, &output.join("inspector-200-world-axes.png"))?;

    open_scene(editor, &project.join(SLICING));
    let world = editor.entity("World Panel");
    let image = editor.entity("Canvas Panel");
    select_entity(editor, "World Panel");
    {
        let mut sprite = editor.app.world.get_mut::<SpriteRenderer>(world).unwrap();
        sprite.sprite_slice_id = 0;
        sprite.draw_mode = SpriteDrawMode::Sliced;
    }
    editor.app.tick_edit_only();
    assert!(text(&editor.tree(), "SpriteDrawHint").contains("Zero Border · Sliced stretches one quad"));
    {
        let mut sprite = editor.app.world.get_mut::<SpriteRenderer>(world).unwrap();
        sprite.sprite_slice_id = 3;
        sprite.draw_mode = SpriteDrawMode::Tiled;
        sprite.size = Some([6.26, 5.0]);
    }
    editor.app.tick_edit_only();
    absent(&editor.tree(), "SpriteDrawHint");
    editor.app.world.get_mut::<SpriteRenderer>(world).unwrap().size = Some([6.36, 5.0]);
    editor.app.tick_edit_only();
    let world_tree = editor.tree();
    assert!(text(&world_tree, "SpriteDrawHint").contains("Using Sliced · Tiled exceeds 4096 quads"));
    fits(&world_tree, "SpriteDrawHint", "InspectorBody");
    screenshot(editor, &world_tree, &output.join("inspector-200-world-tile-limit.png"))?;

    select_entity(editor, "Canvas Panel");
    {
        let mut image = editor.app.world.get_mut::<UiImage>(image).unwrap();
        image.sprite_slice_id = 0;
        image.draw_mode = SpriteDrawMode::Tiled;
    }
    editor.app.tick_edit_only();
    let tree = editor.tree();
    assert!(text(&tree, "ImageDrawHint").contains("Zero Border · Tiled repeats the whole Sprite"));
    editor.app.world.get_mut::<UiImage>(image).unwrap().sprite_slice_id = 3;
    editor.app.world.get_mut::<RectTransform>(image).unwrap().size_delta = [626.0, 500.0];
    editor.app.tick_edit_only();
    absent(&editor.tree(), "ImageDrawHint");
    editor.app.world.get_mut::<RectTransform>(image).unwrap().size_delta = [636.0, 500.0];
    editor.app.tick_edit_only();
    let tree = editor.tree();
    assert!(text(&tree, "ImageDrawHint").contains("Using Sliced · Tiled exceeds 4096 quads"));
    let slot = find_named_rect(&tree, "game_view").unwrap();
    let tiled = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
    editor.app.world.get_mut::<SpriteRenderer>(world).unwrap().draw_mode = SpriteDrawMode::Sliced;
    editor.app.world.get_mut::<UiImage>(image).unwrap().draw_mode = SpriteDrawMode::Sliced;
    editor.app.tick_edit_only();
    let sliced = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
    assert_eq!(tiled.dimensions(), sliced.dimensions());
    let differing = tiled.pixels().zip(sliced.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 0, "Tiled fallback and Sliced differ in RGBA");
    tiled.save(output.join("game-tiled-fallback.png"))?;
    println!("Sprite: PPU, Linear, inherited XY transform; zero Border in both components; 4096 boundary and 4160 fallback in both components, Game RGBA matches Sliced ({}×{})", tiled.width(), tiled.height());
    Ok(())
}

#[test]
#[ignore = "Requires a headless GPU and ME_CAMERA_PROOF output directory"]
fn pixel_and_sprite_inspector_matches_live_game() -> VerifyResult {
    let output = PathBuf::from(std::env::var_os("ME_CAMERA_PROOF").expect("ME_CAMERA_PROOF output directory"));
    std::fs::create_dir_all(&output)?;
    let project = output.canonicalize()?.join("project");
    copy_fixture(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(PACK), &project.join(PACK))?;
    let mut editor = Verification::new(&project)?;
    editor.state.show_activity_bar = false;
    let limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit: limit, dpi_scale: 1.0 });
    camera(&mut editor, &project, &output, limit)?;
    sprite_diagnostics(&mut editor, &project, &output)?;
    Ok(())
}
