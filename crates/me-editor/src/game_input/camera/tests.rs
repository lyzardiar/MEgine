use super::*;
use crate::state::{FocusPanel, ViewportTab};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, WorldTransform};
use me_render::{CameraClearFlags, CameraStack2D};
use me_scene::{SceneActive, SceneName};
use me_ui::{UiRect, UiTree};

fn fixture() -> (App, EditorState) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/particles-3d");
    (
        crate::build_editor_shell_app(true),
        EditorState::for_project(root.clone(), root.join("assets")),
    )
}

fn spawn_camera(app: &mut App, id: u64, color: [f32; 4]) -> Entity {
    app.world
        .spawn((
            Camera3D {
                active: true,
                clear_color: color,
                clear_flags: CameraClearFlags::SolidColor,
                projection: CameraProjection::Perspective,
                ..Default::default()
            },
            SceneRecordId(id),
            SceneName("Same name".into()),
            LocalTransform::from_translation(Vec3::new(id as f32, 2.0, 3.0)),
            WorldTransform::IDENTITY,
        ))
        .id()
}

fn pick(app: &mut App, state: &mut EditorState, entity: Entity) {
    assert!(crate::control_actions::handle_unity_command(
        &format!("{PREFIX}{}", entity.to_bits()),
        state,
        app,
        None
    ));
}

fn slot() -> UiRect {
    UiRect {
        width: 192.0,
        height: 128.0,
        ..Default::default()
    }
}

mod game_routes;

#[test]
fn game_camera_output_pick_drives_view_and_canvas_without_editing_scene() {
    let (mut app, mut state) = fixture();
    let a = spawn_camera(&mut app, 11, [1.0, 0.0, 0.0, 1.0]);
    let b = spawn_camera(&mut app, 12, [0.0, 0.0, 1.0, 1.0]);
    app.tick_edit_only();
    let auto = app
        .world
        .resource::<ExtractedScene>()
        .active_camera
        .unwrap();
    let second = if auto == a { b } else { a };
    let before = me_scene::capture_scene_document(&mut app.world, "Authored");
    pick(&mut app, &mut state, second);
    let menu = entries(&mut app, &state);
    let choices: Vec<_> = menu
        .iter()
        .filter_map(|row| match row {
            MenuEntry::Item {
                id, label, checked, ..
            } if id.starts_with(PREFIX) => Some((label, checked)),
            _ => None,
        })
        .collect();
    assert_eq!(choices.len(), 2);
    assert_ne!(choices[0].0, choices[1].0);
    assert_eq!(choices.iter().filter(|(_, checked)| **checked).count(), 1);
    let (packet, view) = crate::game_input::sync_game_view(&mut app, &state, slot());
    let scene = packet.unwrap().0;
    assert_eq!(scene.active_camera, Some(second));
    assert_eq!(view.presented_camera, Some(second));
    assert_eq!(view.camera.unwrap().entity, Some(second));
    assert_eq!(
        scene.camera.position,
        app.world
            .get::<WorldTransform>(second)
            .unwrap()
            .translation()
    );
    assert_eq!(
        app.world.resource::<ExtractedScene>().active_camera,
        Some(auto)
    );
    assert_eq!(
        me_scene::capture_scene_document(&mut app.world, "Authored"),
        before
    );
    assert!(!state.scene_dirty);
    assert_eq!(
        app.world.resource::<me_scene::TransactionLog>().undo_len(),
        0
    );

    let parent = app.world.spawn(SceneActive(false)).id();
    app.world.entity_mut(second).insert(ParentEntity(parent));
    let (packet, view) = crate::game_input::sync_game_view(&mut app, &state, slot());
    assert_eq!(selected(&app.world), None);
    assert_eq!(packet.unwrap().0.active_camera, Some(auto));
    assert_eq!(view.presented_camera, Some(auto));
    pick(&mut app, &mut state, second);
    assert_eq!(selected(&app.world), None);
    app.world.entity_mut(second).remove::<ParentEntity>();
    pick(&mut app, &mut state, second);
    assert_eq!(selected(&app.world), Some(second));
    app.world.entity_mut(auto).insert(CameraStack2D::default());
    assert!(
        matches!(&entries(&mut app, &state)[0], MenuEntry::Item { id, enabled: false, .. } if id == "GameCameraManaged")
    );
    pick(&mut app, &mut state, second);
    assert_eq!(selected(&app.world), None);
}

#[test]
fn game_camera_output_capture_tracks_selected_3d_camera() {
    let (mut app, mut state) = fixture();
    let red = spawn_camera(&mut app, 1, [1.0, 0.0, 0.0, 1.0]);
    let blue = spawn_camera(&mut app, 2, [0.0, 0.0, 1.0, 1.0]);
    app.tick_edit_only();
    let gpu = me_gpu::GpuDevice::new_headless(Default::default()).unwrap();
    let target = me_gpu::OffscreenCaptureTarget::new(&gpu, 192, 128);
    let mut compositor = crate::compositor::EditorCompositor::new(gpu, target.format);
    for (entity, main, other) in [(red, 0, 2), (blue, 2, 0), (red, 0, 2)] {
        pick(&mut app, &mut state, entity);
        let image = compositor
            .capture_game(&mut app, &mut state, slot())
            .unwrap();
        let sample = image.get_pixel(32, 32);
        assert!(sample[main] > sample[other]);
    }
}

#[test]
fn game_no_screen_camera_keeps_overlay_clickable_until_screen_output_returns() {
    use crate::controls::EditorInputController;
    use crate::workspace::find_rect;
    use me_scene::{RectTransform, UiButton, UiCanvas, UiImage};
    use me_ui_bridge::CanvasRuntime;
    use winit::event::{ElementState, MouseButton};

    let (mut app, mut state) = fixture();
    state.game_aspect = crate::state::GameAspect::Free;
    state.game_show_stats = false;
    let pane = |app: &mut App, state: &EditorState| {
        let mut tree = UiTree::new();
        let root = crate::viewport_tabs::build_game_pane(&mut tree, app, state, 640.0, 360.0);
        tree.set_root(root);
        tree.compute_layout(640.0, 360.0);
        tree
    };
    app.tick_edit_only();
    let empty = pane(&mut app, &state);
    let warning = find_rect(&empty, "GameNoCameraWarning").unwrap();
    let full = find_rect(&empty, "game_view").unwrap();
    assert!(warning.contains(full.x + full.width * 0.5, full.y + full.height * 0.5));
    let (packet, _) = crate::game_input::sync_game_view(&mut app, &state, full);
    let empty_scene = packet.unwrap().0;
    assert!(empty_scene.active_camera.is_none() && empty_scene.draws.is_empty());
    assert_eq!(empty_scene.camera.clear_flags, CameraClearFlags::SolidColor);
    assert_eq!(empty_scene.camera.clear_color, crate::viewport_tabs::GAME_STAGE_COLOR);

    let camera = spawn_camera(&mut app, 101, [0.8, 0.2, 0.1, 1.0]);
    app.world.entity_mut(camera).insert(me_render::CameraTargetTexture {
        target_path: "assets/aux.rendertexture.ron".into(),
        ..Default::default()
    });
    let canvas = app.world.spawn(UiCanvas::default()).id();
    let button = app.world.spawn((
        ParentEntity(canvas),
        RectTransform { size_delta: [140.0, 48.0], ..Default::default() },
        UiImage::default(),
        UiButton::default(),
    )).id();
    state.enter_play_mode(&mut app);
    state.game_window_focus(&mut app, true);
    app.tick_edit_only();
    let overlay = pane(&mut app, &state);
    let banner = find_rect(&overlay, "GameNoCameraWarning").unwrap();
    let slot = find_rect(&overlay, "game_view").unwrap();
    assert!(banner.height > 0.0 && banner.y + banner.height <= slot.y + 0.5);
    assert!(slot.height < full.height);
    state.canvas_project = true;
    let native = pane(&mut app, &state);
    assert!(find_rect(&native, "GameNoCameraWarning").is_none());
    assert_eq!(find_rect(&native, "game_view").unwrap().height, full.height);
    state.canvas_project = false;
    assert!(crate::game_input::sync_game_view(&mut app, &state, slot).0.unwrap().0.active_camera.is_none());
    state.sync_game_slot(&mut app, slot);
    let frame = app.world.resource::<CanvasRuntime>().frame();
    let target = frame.project_local(button, [0.0; 2]).unwrap();
    let point = frame.view().unwrap().viewport.target_to_window(target).unwrap();
    assert!(crate::game_input::game_view_hit(&overlay, point));
    let mut controls = EditorInputController::default();
    controls.cursor_px = point;
    for edge in [ElementState::Pressed, ElementState::Released] {
        controls.handle_mouse_button(MouseButton::Left, edge, &overlay, &mut state, &mut app, None);
    }
    assert_eq!(app.world.resource::<CanvasRuntime>().click_count(button), 1);

    app.world.entity_mut(camera).remove::<me_render::CameraTargetTexture>();
    app.tick_edit_only();
    let restored = pane(&mut app, &state);
    assert!(find_rect(&restored, "GameNoCameraWarning").is_none());
    let restored_slot = find_rect(&restored, "game_view").unwrap();
    assert_eq!(restored_slot, full);
    let (packet, view) = crate::game_input::sync_game_view(&mut app, &state, restored_slot);
    assert_eq!(packet.unwrap().0.active_camera, Some(camera));
    assert_eq!(view.presented_camera, Some(camera));
}

#[test]
fn game_camera_recovery_preserves_scene_tools_and_blocks_play_creation() {
    let (mut app, mut state) = fixture();
    state.scene_is_2d = false;
    state.rect_tool = false;
    state.scene_is_iso = true;
    let orbit = (state.cam_distance, state.cam_target);
    let recover = |state: &mut EditorState, app: &mut App| {
        assert!(crate::control_actions::handle_unity_command(
            "GameCreateCam2DBtn",
            state,
            app,
            None
        ));
    };
    for playing in [true, false] {
        state.is_playing = playing;
        let mut tree = UiTree::new();
        crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, 800.0, 480.0);
        assert_eq!(
            tree.iter().any(|(_, n)| n.name == "GameCreateCam2DBtn"),
            !playing
        );
        assert_eq!(
            tree.iter().any(|(_, n)| n.name == "GameCameraStopHint"),
            playing
        );
        recover(&mut state, &mut app);
        assert_eq!(
            app.world.query::<&Camera3D>().iter(&app.world).count(),
            usize::from(!playing)
        );
    }
    recover(&mut state, &mut app);
    assert_eq!(
        app.world.resource::<me_scene::TransactionLog>().undo_len(),
        1
    );
    assert_eq!(
        app.world
            .get::<Camera3D>(state.selected.unwrap())
            .unwrap()
            .projection,
        CameraProjection::Orthographic
    );
    assert!(!state.rect_tool && !state.scene_is_2d && state.scene_is_iso);
    assert_eq!((state.cam_distance, state.cam_target), orbit);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.query::<&Camera3D>().iter(&app.world).count(), 0);
}

#[test]
fn game_camera_dock_play_stop_restores_tab_focus_and_author_camera() {
    let (mut app, mut state) = fixture();
    let entity = spawn_camera(&mut app, 42, [1.0; 4]);
    // Keep both tabs in the leaf, with Scene initially visible. Drive the named Dock button.
    state.open_dock_panel("game_view", "Game", &["scene_view"]);
    state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    for (tab, expected, focus) in [
        ("game_view", ViewportTab::Game, FocusPanel::Game),
        ("scene_view", ViewportTab::Scene, FocusPanel::Scene),
    ] {
        let tree = crate::workspace::build_live_editor_ui_tree(&mut app, &state, 1200.0, 800.0);
        let rect = tree
            .iter()
            .find_map(|(_, node)| {
                let (path, index) =
                    crate::control_actions::parse_dock_tab_id(&node.name, "DockTab_")?;
                (state.dock.get_tab(&path, index)?.id == tab).then_some(node.computed_rect)
            })
            .unwrap();
        let mut controls = crate::controls::EditorInputController::default();
        controls.handle_cursor_moved(
            rect.x + rect.width * 0.4,
            rect.y + rect.height * 0.5,
            Some(&tree),
            &mut state,
            &mut app,
        );
        for edge in [
            winit::event::ElementState::Pressed,
            winit::event::ElementState::Released,
        ] {
            controls.handle_mouse_button(
                winit::event::MouseButton::Left,
                edge,
                &tree,
                &mut state,
                &mut app,
                None,
            );
        }
        assert_eq!(state.viewport_tab, expected);
        let author = if tab == "game_view" {
            entity
        } else {
            selected(&app.world).unwrap()
        };
        pick(&mut app, &mut state, author);
        state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
        assert!(state.is_playing && state.dock.is_tab_active("game_view"));
        assert_eq!(state.focus_panel, FocusPanel::Game);
        command(AUTO, &mut state, &mut app);
        state.exit_play_mode(&mut app);
        assert!(state.dock.is_tab_active(tab));
        assert_eq!(state.viewport_tab, expected);
        assert_eq!(state.focus_panel, focus);
        assert_eq!(
            me_scene::scene_record_id(&app.world, selected(&app.world).unwrap()),
            Some(42)
        );
    }
}
