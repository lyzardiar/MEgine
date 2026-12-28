use super::*;
use crate::canvas_ops::edit_components;
use crate::game_input::GameViewportMetrics;
use crate::rect_tool::{begin, focus, pick, viewport_frame};
use crate::state::{EditorLayout, GameAspect};
use me_app::App;
use me_scene::transaction::{CanvasComponentEdit, TransactionLog};
use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, LayoutGroupKind, SceneActive, SceneName, UiCanvas, UiLayoutGroup};
use me_ui::rect_layout::contains_pixel;
use me_ui::{UiPainter, WidgetKind};
use me_ui_bridge::CanvasRuntime;
use std::path::Path;

fn slot(width: f32, height: f32) -> UiRect { UiRect { x: 0.0, y: 0.0, width, height } }

fn fixture() -> (App, EditorState) {
    let mut app = crate::build_editor_app(true);
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let mut state = EditorState::default();
    state.auto_convert_legacy_scenes_on_load = false;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-auto-layout/scenes/Main.mscene.ron");
    state.open_scene_document(&path, &mut app).unwrap();
    state.apply_layout(EditorLayout::Default);
    (app, state)
}

fn entity(app: &mut App, name: &str) -> Entity {
    app.world.query::<(Entity, &SceneName)>().iter(&app.world).find(|(_, value)| value.0 == name).unwrap().0
}

fn game(app: &App) -> &CanvasFrame { app.world.resource::<CanvasRuntime>().frame() }

fn point(frame: &CanvasFrame, root: Entity, x: f32, y: f32) -> [f32; 2] {
    let top = frame.root(root).unwrap().local_rect.max[1];
    plane_point(frame, root, [x, top - y], None).unwrap().to_array()
}

#[test]
fn p2_1_scene_projection_and_hit_follow_the_game_layout() {
    let (mut app, mut state) = fixture();
    let (grid, card) = (entity(&mut app, "CardGrid"), entity(&mut app, "Card_4"));
    app.world.get_mut::<me_scene::RectTransform>(card).unwrap().pivot = [0.5; 2];
    state.sync_game_slot(&mut app, slot(400.0, 210.0));
    let root = game(&app).node(card).unwrap().canvas;
    let theme = crate::theme_ext::build_ide_theme();
    for [width, height] in [[1600.0, 900.0], [1024.0, 720.0], [880.0, 640.0]] {
        state.selected = Some(grid);
        state.scene_is_2d = true;
        state.cam_target = Vec3::ZERO;
        state.cam_distance = 12.0;
        let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, width, height);
        let viewport = crate::workspace::find_rect(&tree, "scene_view").unwrap();
        let name = format!("scene_view::layout::{}::text", grid.to_bits());
        assert!(tree.iter().any(|(_, node)| node.name == name && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Grid · 3×2")));
        let summary = tree.iter().filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name.starts_with("LayoutRuntimeSummary") => Some(text.as_str()),
            _ => None,
        }).collect::<Vec<_>>().join(" ");
        assert!(summary.contains("3 cols × 2 rows"), "Inspector reads {summary:?} at {width}×{height}");
        for (is_2d, distance) in [(true, 24.0), (true, 12.0), (true, 5.0), (false, 12.0)] {
            state.scene_is_2d = is_2d;
            state.scene_is_iso = false;
            state.cam_yaw = 0.3;
            state.cam_pitch = -0.32;
            state.cam_distance = distance;
            state.cam_target = Vec3::new(0.12, -0.08, 0.0);
            let world_canvas = (!is_2d).then(|| app.world.spawn(UiCanvas { render_mode: CanvasRenderMode::WorldSpace, ..Default::default() }).id());
            let scene = viewport_frame(&mut app, viewport, &state);
            if let Some(world_canvas) = world_canvas {
                assert_eq!(scene.roots.first().unwrap().entity, world_canvas);
                assert_eq!(scene.roots.last().unwrap().entity, root);
            }
            assert_eq!(scene.layout(root).unwrap().logical_size, [400.0, 210.0]);
            assert_eq!(scene.layout_group_info(grid).unwrap().grid, Some([3, 2]));
            for (entity, rect) in [(grid, UiRect { x: 30.0, y: 80.0, width: 340.0, height: 100.0 }), (card, UiRect { x: 150.0, y: 160.0, width: 100.0, height: 60.0 })] {
                let logical = scene.node(entity).unwrap().logical_rect.top_down();
                assert_eq!(UiRect { y: logical.y + 210.0, ..logical }, rect);
                assert_eq!(game(&app).node(entity).unwrap().target_rect, rect);
            }
            if is_2d {
                let a = Vec2::from_array(point(&scene, root, 0.0, 0.0));
                let b = Vec2::from_array(point(&scene, root, 400.0, 210.0));
                let size = b - a;
                assert!((size.x / size.y - 400.0 / 210.0).abs() < 0.0001);
            }
            let hit = point(&scene, root, 200.0, 170.0);
            assert!(contains_pixel(viewport, hit));
            assert_eq!(pick(&mut app, &state, hit, viewport), Some(card));
            assert_ne!(pick(&mut app, &state, point(&scene, root, 200.0, 195.0), viewport), Some(card));
            if let Some(world_canvas) = world_canvas { app.world.despawn(world_canvas); }
        }
        state.scene_is_2d = true;
        state.rect_tool = true;
        state.show_gizmos = true;
        state.selected = Some(card);
        let scene = viewport_frame(&mut app, viewport, &state);
        let pivot = node_point(&scene, card, [0.0; 2], None).unwrap().to_array();
        assert_ne!(pick(&mut app, &state, pivot, viewport), Some(card));
        assert!(begin(&mut app, &state, pivot, viewport).is_some());
        state.cam_target.x += 40.0;
        let scene = viewport_frame(&mut app, viewport, &state);
        let outside = point(&scene, root, 200.0, 170.0);
        assert!(!contains_pixel(viewport, outside));
        assert!(pick(&mut app, &state, outside, viewport).is_none());
        assert!(begin(&mut app, &state, outside, viewport).is_none());
        assert!(focus(&mut state, &mut app));
        assert!(state.cam_target.distance(Vec3::new(0.0, -0.85, 0.0)) < 0.0001);
    }
}

#[test]
fn p2_1_game_slot_reflows_and_freezes_through_edit_and_undo() {
    let (mut app, mut state) = fixture();
    let (grid, header, spacer, card) = (entity(&mut app, "CardGrid"), entity(&mut app, "HeaderRow"), entity(&mut app, "SpacerFlex"), entity(&mut app, "Card_4"));
    for (size, cells, overflow) in [([400.0, 210.0], [3, 2], true), ([400.0, 300.0], [3, 2], false), ([640.0, 360.0], [5, 1], false), ([400.0, 210.0], [3, 2], true)] {
        state.sync_game_slot(&mut app, slot(size[0], size[1]));
        let laid_out = game(&app).layout_group_info(grid).unwrap();
        assert_eq!(laid_out.grid, Some(cells));
        assert_eq!(laid_out.overflow, overflow);
        assert!(!state.scene_dirty);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    }
    let before = state.last_valid_game_slot;
    let view = slot(400.0, 210.0);
    let pointer = state.route_game_pointer(&mut app, view, Some([200.0, 170.0]), me_ui::pointer::PointerAction::Press(me_platform::MouseButton::Left));
    assert_eq!(pointer.capture.unwrap().entity, card);
    state.game_input.captured = true;
    for invalid in [slot(0.0, 0.0), slot(0.5, 210.0), slot(f32::NAN, 210.0)] { state.sync_game_slot(&mut app, invalid); }
    assert!(!state.game_input.captured);
    assert_eq!(state.console_logs.iter().filter(|entry| entry.message.contains("Canvas pointer canceled in Game")).count(), 1);
    assert_eq!(state.last_valid_game_slot, before);

    assert!(state.build_live_viewport_tree(&mut app, [880, 640], UiPainter::collect).1.viewports.iter().all(|slot| slot.view_id != 2));
    let original = game(&app).node(spacer).unwrap().target_rect;
    let mut group = *app.world.get::<UiLayoutGroup>(header).unwrap();
    let LayoutGroupKind::Horizontal(linear) = &mut group.kind else { panic!("HeaderRow is not horizontal"); };
    linear.spacing = 16.0;
    edit_components(&mut state, &mut app, header, "Test HeaderRow spacing", [CanvasComponentEdit::LayoutGroup(Some(group))]);
    let edited = game(&app).node(spacer).unwrap().target_rect;
    assert_eq!(edited.width, original.width - 16.0);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(game(&app).node(spacer).unwrap().target_rect, original);
    assert!(state.redo(&mut app).is_some());
    assert_eq!(game(&app).node(spacer).unwrap().target_rect, edited);
    assert_eq!(state.last_valid_game_slot, before);
}

#[test]
fn p2_1_game_slot_cold_start_and_actual_aspect() {
    let (mut app, mut state) = fixture();
    let root = me_ui_bridge::first_active_overlay(&mut app.world).unwrap();
    assert_eq!(state.canvas_reference(&mut app.world).window_slot, slot(1280.0, 720.0));
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ScaleWithScreenSize, reference_resolution: [510.0, 381.0], ..Default::default() };
    app.world.entity_mut(root).insert(scaler);
    assert_eq!(state.canvas_reference(&mut app.world).target_size, [510, 381]);
    app.world.entity_mut(root).insert(SceneActive(false));
    app.world.spawn((UiCanvas::default(), CanvasScaler { reference_resolution: [602.0, 477.0], ..scaler }));
    assert_eq!(state.canvas_reference(&mut app.world).target_size, [602, 477]);
    assert!(state.last_valid_game_slot.is_none());
    state.apply_layout(EditorLayout::TwoByThree);
    app.world.insert_resource(GameViewportMetrics { texture_limit: 4096, dpi_scale: 1.25 });
    for aspect in [GameAspect::Ratio9x16, GameAspect::Ratio4x3] {
        state.game_aspect = aspect;
        let tree = state.layout_live_viewport_tree(&mut app, [1024, 720]);
        let live = crate::game_input::physical_game_slot(UiPainter::find_viewport_rect(&tree, 2).unwrap()).unwrap();
        let [width, height] = [live.width, live.height];
        assert_eq!(state.last_valid_game_slot, Some(([width, height], [width.round() as u32, height.round() as u32], 1.25)));
        assert_eq!(game(&app).view().unwrap().viewport.window_slot, live);
        assert!((width / height - aspect.ratio().unwrap()).abs() < 0.01);
        let paint = UiPainter::collect(&tree);
        assert_eq!(crate::game_input::physical_game_slot(paint.viewports.iter().find(|slot| slot.view_id == 2).unwrap().rect), Some(live));
    }
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}
