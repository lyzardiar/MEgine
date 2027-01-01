//! Scene projection and live Game slot acceptance for the shared Canvas layout.

use super::*;
use crate::dock_host::DOCK_SPLIT_PX;
use crate::game_input::GameViewportMetrics;
use me_base::{Vec2, Vec3};
use me_render::RenderPipelineAsset;
use me_scene::{CanvasScaleMode, CanvasScaler};
use me_ui::paint::{PaintOutput, UiPainter};
use me_ui_bridge::CanvasFrame;

pub(super) const WINDOWS: [[u32; 2]; 3] = [[1600, 900], [1024, 720], [880, 640]];

pub(super) fn bounds(tree: &UiTree, name: &str) -> UiRect { node(tree, name).computed_rect }

pub(super) fn near(actual: f32, expected: f32, context: &str) {
    assert!((actual - expected).abs() <= 0.05, "{context}: expected {expected}, got {actual}");
}

pub(super) fn fresh(editor: &Verification, output: &Path) -> Result<Verification, Box<dyn std::error::Error>> {
    let mut fresh = Verification::with_dimensions(&output.join("project"), editor.dimensions)?;
    let metrics = *editor.app.world.resource::<GameViewportMetrics>();
    fresh.app.world.insert_resource(metrics);
    fresh.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    Ok(fresh)
}

fn scene_frame(editor: &mut Verification, vp: UiRect) -> CanvasFrame {
    crate::rect_tool::viewport_frame(&mut editor.app, vp, &editor.state)
}

pub(super) fn scene_node_box(editor: &mut Verification, name: &str) -> UiRect {
    use crate::rect_tool_projection::{corners, node_point, scene_camera_plane};
    let entity = editor.entity(name);
    let vp = bounds(&editor.tree(), "scene_view");
    let scene = scene_frame(editor, vp);
    let node = scene.node(entity).unwrap_or_else(|| panic!("missing Scene CanvasNode {name}"));
    let plane = scene_camera_plane(&editor.app.world, &scene, node.canvas, editor.state.scene_is_2d);
    let [a, b, c, d] = corners(node.local_rect).map(|point| node_point(&scene, entity, point, plane).expect("projected Scene node corner"));
    let low = a.min(b).min(c).min(d);
    let high = a.max(b).max(c).max(d);
    UiRect { x: low.x, y: low.y, width: high.x - low.x, height: high.y - low.y }
}

// Independently project the contractual 100 px/unit reference plane through the Scene camera.
pub(super) fn project(editor: &Verification, viewport: UiRect, size: [u32; 2], [x, y]: [f32; 2]) -> [f32; 2] {
    let world = Vec3::new((x - size[0] as f32 * 0.5) * 0.01, (size[1] as f32 * 0.5 - y) * 0.01, 0.0);
    let camera = editor.state.build_scene_camera(viewport.width / viewport.height);
    let clip = camera.proj * camera.view * world.extend(1.0);
    assert!(clip.w > 0.0 && clip.is_finite(), "Scene reference point behind camera: {world:?}");
    let ndc = clip.truncate() / clip.w;
    [viewport.x + (1.0 + ndc.x) * viewport.width * 0.5, viewport.y + (1.0 - ndc.y) * viewport.height * 0.5]
}

fn logical_box(frame: &CanvasFrame, entity: Entity) -> [f32; 4] {
    let node = frame.node(entity).expect("layout node missing");
    let root = frame.root(node.canvas).unwrap().local_rect;
    let tl = node.plane_from_local.transform_point2(Vec2::new(node.local_rect.min[0], node.local_rect.max[1]));
    let size = node.local_rect.size();
    [tl.x - root.min[0], root.max[1] - tl.y, size.x, size.y]
}

fn expect_grid(editor: &mut Verification, tree: &UiTree, size: [u32; 2], context: &str) {
    let (cols, rows, word) = if size == WIDE { (5, 1, "row") } else { (3, 2, "rows") };
    let grid = editor.entity("CardGrid");
    let card = editor.entity("Card_4");
    let root = editor.entity("Canvas");
    let vp = bounds(tree, "scene_view");
    let scene = scene_frame(editor, vp);
    let expected_grid = [30.0, 80.0, size[0] as f32 - 60.0, size[1] as f32 - 110.0];
    let expected_card = if size == WIDE { [480., 90., 100., 60.] } else { [150., 160., 100., 60.] };
    for (name, observed) in [("Game", frame(editor)), ("Scene RectTool", &scene)] {
        assert_eq!(observed.layout(root).unwrap().logical_size, size.map(|axis| axis as f32), "{context} {name} Canvas size");
        let info = observed.layout_group_info(grid).unwrap();
        assert_eq!(info.grid, Some([cols, rows]), "{context} {name} grid");
        assert_eq!(info.overflow, size == CLIP, "{context} {name} overflow");
        assert_eq!(logical_box(observed, grid), expected_grid, "{context} {name} CardGrid logical box");
        assert_eq!(logical_box(observed, card), expected_card, "{context} {name} Card_4 logical box");
        assert!(observed.clips().chain(observed.node(card).unwrap().clip_chain).next().is_some(), "{context} {name} Card_4 lost its ancestor clip");
    }
    let capsule = format!("scene_view::layout::{}::text", grid.to_bits());
    assert!(find_named_rect(tree, &capsule).is_some(), "{context} missing Scene capsule in {vp:?}; selected={:?} gizmos={} hidden={} locked={}",
        editor.state.selected, editor.state.show_gizmos, editor.state.hidden_entities.contains(&grid.to_bits()), editor.state.locked_entities.contains(&grid.to_bits()));
    assert_eq!(label(tree, &capsule), format!("Grid · {cols}×{rows}"), "{context} Scene capsule");
    let summary = label(tree, "LayoutRuntimeSummary");
    assert!(summary.contains(&format!("{cols} cols × {rows} {word}")), "{context} Inspector summary: {summary}");
    assert_eq!(find_named_rect(tree, "LayoutOverflowHint").is_some(), size == CLIP, "{context} Inspector overflow");
}

fn check_pick(editor: &mut Verification, tree: &UiTree, point: [f32; 2], card: Entity, hit: bool, context: &str) {
    assert_eq!(hover_name(tree, point[0], point[1]), "scene_view", "{context} sample {point:?}");
    editor.state.select_entity(None, &editor.app);
    editor.click_position(point);
    assert_eq!(editor.state.selected == Some(card), hit, "{context} Scene point {point:?} picked {:?}", editor.state.selected);
}

pub(super) fn projection(editor: &mut Verification, _: &Path) -> VerifyResult {
    editor.state.apply_layout(EditorLayout::TwoByThree);
    // Keep the preset's split geometry while the explicit 400×210 reference stays authoritative.
    editor.state.dock.focus_or_open_tab(me_ui::DockTab::new("verify_idle", "Verification", false), &["game_view"]);
    editor.state.scene_is_2d = true;
    editor.state.rect_tool = true;
    editor.state.show_gizmos = true;
    sync(editor, CLIP);
    let card = editor.entity("Card_4");
    let grid = editor.entity("CardGrid");
    for dimensions in WINDOWS {
        editor.dimensions = dimensions;
        let target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, dimensions[0], dimensions[1]);
        for (is_2d, distance, pan) in [
            (true, 24.0, Vec3::ZERO), (true, 12.0, Vec3::new(0.4, -0.3, 0.0)),
            (true, 5.0, Vec3::new(-0.4, 0.35, 0.0)), (false, 5.0, Vec3::new(0.12, -0.3, 0.0)),
        ] {
            editor.state.scene_is_2d = is_2d;
            editor.state.scene_is_iso = false;
            editor.state.cam_yaw = 0.26;
            editor.state.cam_pitch = -0.19;
            editor.state.cam_distance = distance;
            editor.state.cam_target = pan;
            editor.state.select_entity(Some(grid), &editor.app);
            let context = format!("{dimensions:?} Scene {}D distance {distance} pan {pan:?}", if is_2d { 2 } else { 3 });
            let tree = editor.tree();
            let vp = bounds(&tree, "scene_view");
            expect_grid(editor, &tree, CLIP, &context);
            expect_reference_quad(editor, vp, &context);
            let inside = project(editor, vp, CLIP, [200.0, 170.0]);
            let clipped = project(editor, vp, CLIP, [200.0, 195.0]);
            if distance == 5.0 {
                let (image, without_card) = scene_card_pixels(editor, &tree, &target, card)?;
                let changed = |[x, y]: [f32; 2]| {
                    let (x, y) = (x.floor() as u32, y.floor() as u32);
                    image.get_pixel(x, y) != without_card.get_pixel(x, y)
                };
                assert!(changed(inside), "{context} Card_4 was absent inside the ancestor clip");
                assert!(!changed(clipped), "{context} Card_4 rendered past the ancestor clip");
            }
            check_pick(editor, &tree, inside, card, true, &format!("{context} above y=180"));
            check_pick(editor, &tree, clipped, card, false, &format!("{context} below y=180"));
        }

        // Keep a sliver of Card_4 visible at the right edge while its center projects outside.
        editor.state.scene_is_2d = true;
        editor.state.cam_distance = 5.0;
        editor.state.cam_target = Vec3::ZERO;
        editor.state.select_entity(Some(grid), &editor.app);
        let vp = bounds(&editor.tree(), "scene_view");
        let scale = vp.height / 4.5;
        editor.state.cam_target.x = -(vp.width * 0.5 + scale * 0.25) / scale;
        let tree = editor.tree();
        let outside = project(editor, vp, CLIP, [200.0, 170.0]);
        assert!(!vp.contains(outside[0], outside[1]), "{dimensions:?} outer clip sample must leave Scene");
        assert_ne!(hover_name(&tree, outside[0], outside[1]), "scene_view", "{dimensions:?} Scene pointer escaped its viewport");
        assert_eq!(crate::rect_tool::pick(&mut editor.app, &editor.state, outside, vp), None, "{dimensions:?} picked an entity outside Scene");
        let (image, without_card) = scene_card_pixels(editor, &tree, &target, card)?;
        let y = outside[1].floor() as u32;
        let (mut visible, mut leaked) = (0, 0);
        for x in 0..image.width() {
            if image.get_pixel(x, y) != without_card.get_pixel(x, y) {
                if vp.contains(x as f32 + 0.5, y as f32 + 0.5) { visible += 1; } else { leaked += 1; }
            }
        }
        assert!(visible > 0 && leaked == 0, "{dimensions:?} Scene edge Card_4 pixels: {visible} inside, {leaked} outside");
        let vp_id = tree.iter().find(|(_, n)| n.name == "scene_view").unwrap().0;
        assert!(tree.get(vp_id).unwrap().style.clip_children, "{dimensions:?} Scene must clip guide draw nodes");
        let mut strokes = 0;
        for (_, stroke) in tree.iter().filter(|(_, n)| n.name == "scene_view::layout_stroke") {
            assert_eq!(stroke.parent, Some(vp_id), "{dimensions:?} Scene guide outside viewport clip");
            let r = stroke.computed_rect;
            assert!(r.x + r.width >= vp.x && r.y + r.height >= vp.y && r.x <= vp.x + vp.width && r.y <= vp.y + vp.height,
                "{dimensions:?} guide generated wholly outside viewport: {r:?}");
            strokes += 1;
        }
        assert!(strokes > 0, "{dimensions:?} panned Scene emitted no clipped guides");
    }
    Ok(())
}

fn render_scene(editor: &mut Verification, tree: &UiTree, target: &me_gpu::OffscreenCaptureTarget) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    let mut paint = editor.compositor.collect_ui_paint(tree);
    assert!(paint.viewports.iter().all(|slot| slot.view_id != 2), "L13 fixed reference requires the Game tab to stay hidden");
    paint.viewports.retain(|slot| slot.view_id == 0);
    let (scene, _, _) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let (scene, w, h) = scene.ok_or("Scene viewport missing from paint")?;
    editor.compositor.render_frame(&[(0, &scene, w, h)], crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, editor.dimensions);
    let [w, h] = editor.dimensions;
    Ok(image::RgbaImage::from_raw(w, h, target.readback_rgba8(&editor.gpu)?).ok_or("invalid Scene readback")?)
}

fn scene_card_pixels(editor: &mut Verification, tree: &UiTree, target: &me_gpu::OffscreenCaptureTarget, card: Entity) -> Result<(image::RgbaImage, image::RgbaImage), Box<dyn std::error::Error>> {
    let image = render_scene(editor, tree, target)?;
    let alpha = editor.app.world.get::<me_scene::UiImage>(card).unwrap().color[3];
    editor.app.world.get_mut::<me_scene::UiImage>(card).unwrap().color[3] = 0.0;
    let without_card = render_scene(editor, tree, target);
    editor.app.world.get_mut::<me_scene::UiImage>(card).unwrap().color[3] = alpha;
    Ok((image, without_card?))
}

fn expect_reference_quad(editor: &mut Verification, vp: UiRect, context: &str) {
    use crate::rect_tool_projection::{node_point, scene_camera_plane};
    let root = editor.entity("Canvas");
    let scene = scene_frame(editor, vp);
    let plane = scene_camera_plane(&editor.app.world, &scene, root, editor.state.scene_is_2d);
    let r = scene.node(root).unwrap().local_rect;
    let expected = [[0., 0.], [400., 0.], [400., 210.], [0., 210.]].map(|point| Vec2::from_array(project(editor, vp, CLIP, point)));
    let actual = [[r.min[0], r.max[1]], r.max, [r.max[0], r.min[1]], r.min]
        .map(|point| node_point(&scene, root, point, plane).expect("projected Scene canvas corner"));
    for (point, want) in actual.into_iter().zip(expected) {
        assert!(point.distance(want) <= 0.75, "{context} Scene reference corner {point:?}, expected {want:?}");
    }
    if editor.state.scene_is_2d {
        near(actual[0].distance(actual[1]) / actual[1].distance(actual[2]), 400.0 / 210.0, context);
    }
}

fn prepare(editor: &mut Verification, paint: &PaintOutput) -> Option<[u32; 2]> {
    let (_, _, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, paint);
    game.map(|(_, w, h)| [w, h])
}

fn size_game_panel(editor: &mut Verification, width: u32, free_height: u32) {
    let tree = editor.tree();
    let chrome = bounds(&tree, "GamePane").height - bounds(&tree, "GameViewportStage").height;
    let splits = editor.state.dock_split_rects.borrow();
    let span = |path: &str| splits.iter().find(|(id, _, _)| id == path).expect("TwoByThree split").2;
    let w = span("r0").width - DOCK_SPLIT_PX;
    let h = span("r00").height - DOCK_SPLIT_PX;
    drop(splits);
    editor.state.dock.set_split_ratio("r0", (width as f32 + 0.25) / w);
    editor.state.dock.set_split_ratio("r00", (h - free_height as f32 - chrome - crate::dock_host::DOCK_TAB_H - 1.0 + 0.25) / h);
}

fn live_grid(editor: &mut Verification, size: [u32; 2], context: &str) {
    // Read the presented tree so stale Inspector/Scene UI on resize fails.
    let (tree, paint) = editor.state.build_live_viewport_tree(&mut editor.app, editor.dimensions, UiPainter::collect);
    let game_slot = paint.viewports.iter().find(|slot| slot.view_id == 2).expect("real Game viewport slot").rect;
    assert_eq!([game_slot.width, game_slot.height], size.map(|axis| axis as f32), "{context} Game slot");
    assert_eq!(prepare(editor, &paint), Some(size), "{context} Game render target");
    assert_eq!(frame(editor).view().unwrap().viewport.target_size, size, "{context} shared Game runtime target");
    expect_grid(editor, &tree, size, context);
    assert!(!editor.state.scene_dirty, "{context} viewport sizing marked the scene dirty");
    assert_eq!(history(editor).undo_len(), 0, "{context} viewport sizing entered Undo");
}

fn choose_aspect(editor: &mut Verification, item: &str) {
    click(editor, "GameAspectBtn");
    let menu = editor.tree();
    click_presented(editor, &menu, item);
}

pub(super) fn reflow(editor: &mut Verification, output: &Path) -> VerifyResult {
    editor.dimensions = WINDOWS[0];
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.scene_is_2d = true;
    editor.state.cam_distance = 12.0;
    editor.state.cam_target = Vec3::ZERO;
    editor.state.show_gizmos = true;
    editor.state.game_aspect = GameAspect::Free;
    let grid = editor.entity("CardGrid");
    editor.state.select_entity(Some(grid), &editor.app);
    size_game_panel(editor, 400, 210);
    live_grid(editor, CLIP, "initial Free 400×210");
    size_game_panel(editor, 400, 325);
    choose_aspect(editor, "Aspect_4x3");
    live_grid(editor, REFLOW, "GameAspectBtn 4:3 400×300");
    size_game_panel(editor, 640, 390);
    choose_aspect(editor, "Aspect_16x9");
    live_grid(editor, WIDE, "GameAspectBtn 16:9 640×360");
    size_game_panel(editor, 400, 210);
    choose_aspect(editor, "Aspect_Free");
    live_grid(editor, CLIP, "GameAspectBtn Free 400×210");

    let tree = editor.tree();
    let mut minimized = UiPainter::collect(&tree);
    // A regular dock enforces positive minimums. Exercise the compositor's zero-slot input.
    minimized.viewports.iter_mut().find(|slot| slot.view_id == 2).unwrap().rect = slot([0, 0]);
    assert_eq!(prepare(editor, &minimized), None, "minimized Game must not render a zero target");
    assert_eq!(frame(editor).view().unwrap().viewport.target_size, CLIP, "zero Game slot replaced the last valid target");
    expect_grid(editor, &tree, CLIP, "minimized Game");
    assert!(!editor.state.scene_dirty && history(editor).undo_len() == 0, "zero Game slot created an authoring edit");

    editor.state.apply_layout(EditorLayout::Default);
    let header = editor.entity("HeaderRow");
    let spacer = editor.entity("SpacerFlex");
    for (dimensions, distance) in [(WINDOWS[1], 24.0), (WINDOWS[2], 5.0)] {
        editor.dimensions = dimensions;
        editor.state.cam_distance = distance;
        editor.state.select_entity(Some(grid), &editor.app);
        let context = format!("{dimensions:?} hidden Game");
        let tree = editor.tree();
        let paint = UiPainter::collect(&tree);
        assert!(paint.viewports.iter().all(|slot| slot.view_id != 2), "{context} is still in paint");
        assert_eq!(prepare(editor, &paint), None, "{context} still rendered");
        expect_grid(editor, &tree, CLIP, &context);
        select(editor, "HeaderRow");
        let original = group(editor, header);
        input(editor, "LayoutSpacing", "16");
        assert!(matches!(group(editor, header).kind, me_scene::LayoutGroupKind::Horizontal(linear) if linear.spacing == 16.0));
        assert_spacing(editor, spacer, [154., 34., 112., 32.], &context);
        undo(editor);
        assert_eq!(group(editor, header), original, "{context} Ctrl+Z spacing");
        assert_spacing(editor, spacer, [146., 34., 128., 32.], &context);
    }

    for reference in [None, Some([854, 480])] {
        let mut cold = fresh(editor, output)?;
        cold.state.open_scene_document(Path::new(MAIN), &mut cold.app)?;
        let root = cold.entity("Canvas");
        if let Some(reference) = reference {
            cold.app.world.entity_mut(root).insert(CanvasScaler {
                scale_mode: CanvasScaleMode::ScaleWithScreenSize, reference_resolution: reference.map(|axis| axis as f32), ..Default::default()
            });
        }
        let size = reference.unwrap_or([1280, 720]);
        let (tree, paint) = cold.state.build_live_viewport_tree(&mut cold.app, cold.dimensions, UiPainter::collect);
        assert!(paint.viewports.iter().all(|slot| slot.view_id != 2), "cold start unexpectedly has a visible Game slot");
        assert_eq!(prepare(&mut cold, &paint), None, "cold start rendered Game");
        let scene = scene_frame(&mut cold, bounds(&tree, "scene_view"));
        for (name, observed) in [("Game/Inspector runtime", frame(&cold)), ("Scene RectTool", &scene)] {
            let solved = observed.layout(root).expect("cold fallback Canvas");
            assert_eq!(solved.logical_size, size.map(|axis| axis as f32), "{name} cold fallback {reference:?}");
            assert_eq!(solved.scale_factor, 1.0, "{name} cold fallback scale for {reference:?}");
        }
    }
    Ok(())
}

fn assert_spacing(editor: &mut Verification, spacer: Entity, expected: [f32; 4], context: &str) {
    expect_rect(editor, "SpacerFlex", expected);
    let tree = editor.tree();
    let scene = scene_frame(editor, bounds(&tree, "scene_view"));
    assert_eq!(logical_box(&scene, spacer), expected, "{context} Scene spacing");
    editor.state.select_entity(Some(spacer), &editor.app);
    let inspector = editor.tree();
    assert_eq!(label(&inspector, "CanvasEdit_RectWidth::value"), format!("🔗 {}", expected[2]), "{context} Inspector solved width");
    select(editor, "HeaderRow");
}
