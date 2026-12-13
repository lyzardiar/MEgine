use super::*;
use crate::controls::EditorInputController;
use crate::game_input::{GameViewportMetrics, physical_game_slot, sync_game_view};
use crate::state::{GameAspect, OpenMenu};
use crate::workspace::find_rect;
use winit::event::{ElementState, MouseButton};

const HEIGHT: f32 = 600.0;

fn pane(app: &mut App, state: &EditorState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::viewport_tabs::build_game_pane(&mut tree, app, state, width, HEIGHT);
    tree.set_root(root);
    tree.compute_layout(width, HEIGHT);
    crate::menus::attach_active_popover(&mut tree, root, app, state, width, HEIGHT);
    tree.compute_layout(width, HEIGHT);
    tree
}

fn click(input: &mut EditorInputController, app: &mut App, state: &mut EditorState, width: f32, id: &str) {
    let tree = pane(app, state, width);
    let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let x = rect.x + rect.width * 0.5;
    let y = rect.y + rect.height * 0.5;
    assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
    input.handle_cursor_moved(x, y, Some(&tree), state, app);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, state, app, None);
    }
}

#[test]
fn audit_route_game_preset_menu_sizes_letterboxing_and_pointer_pixels() {
    let (mut app, mut state) = fixture();
    let mut input = EditorInputController::default();
    state.game_show_stats = false;
    spawn_camera(&mut app, 1, [1.0; 4]);
    app.tick_edit_only();
    app.world.insert_resource(GameViewportMetrics { texture_limit: 2048, dpi_scale: 1.5 });
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let width = 800.0;
    use GameAspect::*;
    for (id, mode, ratio) in [
        ("GameSize720p", Fixed([1280, 720]), Some(16.0 / 9.0)),
        ("Aspect_4x3", Ratio4x3, Some(4.0 / 3.0)),
        ("GameSize1080p", Fixed([1920, 1080]), Some(16.0 / 9.0)),
        ("Aspect_16x10", Ratio16x10, Some(16.0 / 10.0)),
        ("GameSizePortrait", Fixed([1080, 1920]), Some(9.0 / 16.0)),
        ("Aspect_16x9", Ratio16x9, Some(16.0 / 9.0)),
        ("Aspect_9x16", Ratio9x16, Some(9.0 / 16.0)),
        ("Aspect_Free", Free, None),
    ] {
        click(&mut input, &mut app, &mut state, width, "GameAspectBtn");
        click(&mut input, &mut app, &mut state, width, id);
        assert_eq!(state.open_menu, OpenMenu::None, "{id}");
        assert_eq!(state.game_aspect, mode, "{id}");
        let tree = pane(&mut app, &state, width);
        let stage = find_rect(&tree, "GameViewportStage").unwrap();
        let slot = physical_game_slot(find_rect(&tree, "game_view").unwrap()).unwrap();
        if let Some(ratio) = ratio {
            assert!((slot.width - slot.height * ratio).abs() <= 2.0, "{id} {slot:?}");
            let bar = if slot.x > stage.x + 2.0 {
                [stage.x + 1.0, stage.y + stage.height / 2.0]
            } else {
                [stage.x + stage.width / 2.0, stage.y + 1.0]
            };
            assert!(!crate::game_input::game_view_hit(&tree, bar), "{id}");
        } else {
            assert_eq!(slot, physical_game_slot(stage).unwrap());
        }
        let (packet, view) = sync_game_view(&mut app, &state, slot);
        let (_, w, h) = packet.unwrap();
        let expected = match mode {
            Fixed(size) => size,
            _ => [slot.width as u32, slot.height as u32],
        };
        assert_eq!([w, h], expected, "{id}");
        assert_eq!(view.viewport.target_size, expected, "{id}");
        assert_eq!(view.viewport.dpi_scale, if matches!(mode, Fixed(_)) { 1.0 } else { 1.5 });
        let point = [slot.x + slot.width * 0.25, slot.y + slot.height * 0.75];
        assert!(crate::game_input::game_view_hit(&tree, point));
        assert_eq!(view.viewport.window_to_target(point), Some([w as f32 * 0.25, h as f32 * 0.75]));
    }
}

#[test]
fn audit_route_game_fixed_target_accepts_top_row_and_rejects_bottom_boundary() {
    let (mut app, mut state) = fixture();
    let mut input = EditorInputController::default();
    click(&mut input, &mut app, &mut state, 800.0, "GameAspectBtn");
    click(&mut input, &mut app, &mut state, 800.0, "GameSize720p");
    let tree = pane(&mut app, &state, 800.0);
    let slot = physical_game_slot(find_rect(&tree, "game_view").unwrap()).unwrap();
    let (_, view) = sync_game_view(&mut app, &state, slot);
    let center = slot.x + slot.width * 0.5;
    assert_eq!(view.viewport.window_to_target([center, slot.y]), Some([640.0, 0.0]));
    assert_eq!(view.viewport.window_to_target([center, slot.y + slot.height]), None);
}

#[test]
fn audit_route_game_compact_nested_camera_pages_and_wide_automatic() {
    let (mut app, mut state) = fixture();
    let mut input = EditorInputController::default();
    let mut cameras: Vec<_> = (1..=66).map(|id| spawn_camera(&mut app, id, [1.0; 4])).collect();
    app.tick_edit_only();
    let auto = app.world.resource::<ExtractedScene>().active_camera.unwrap();
    cameras.sort_by_key(|entity| entity.to_bits());
    let target = *cameras[64..].iter().find(|&&entity| entity != auto).unwrap();
    let narrow = 420.0;
    assert!(find_rect(&pane(&mut app, &state, narrow), "GameDisplayLbl").is_none());
    for id in [
        "GameAspectBtn", "MenuSub_game-preview-camera", "MenuNestedSub_game-camera-page-8-65",
        "MenuBranch_2_game-camera-page-1-65",
    ] {
        click(&mut input, &mut app, &mut state, narrow, id);
    }
    let tree = pane(&mut app, &state, narrow);
    assert_eq!(tree.iter().filter(|(_, n)| n.name.starts_with(PREFIX)).count(), 2);
    click(&mut input, &mut app, &mut state, narrow, &format!("{PREFIX}{}", target.to_bits()));
    assert_eq!(selected(&app.world), Some(target));
    let (packet, view) = sync_game_view(&mut app, &state, slot());
    assert_eq!(packet.unwrap().0.active_camera, Some(target));
    assert_eq!(view.presented_camera, Some(target));
    click(&mut input, &mut app, &mut state, 950.0, "GameDisplayLbl");
    click(&mut input, &mut app, &mut state, 950.0, AUTO);
    assert_eq!(selected(&app.world), None);
    let (packet, view) = sync_game_view(&mut app, &state, slot());
    assert_eq!(packet.unwrap().0.active_camera, Some(auto));
    assert_eq!(view.presented_camera, Some(auto));
    assert!(!state.scene_dirty);
}
