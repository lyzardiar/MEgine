use super::*;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, controls_ctx::hover_name, timeline_2d_actions::render_app, workspace::find_rect};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_scene::TransactionLog;
use me_ui::{DockNode, DockTab};
use winit::event::{ElementState, MouseButton};

fn scene() -> (App, EditorState, Entity, Entity) {
    let mut app = crate::build_editor_shell_app(true);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut state = EditorState::for_project(root.clone(), me_project::asset_mount(&root));
    let a = app.world.spawn((SceneName("A".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, TimelinePlayer {
        duration: 2.0, time: 0.5, looping: false, curve_mode: CurveInterpMode::Linear,
        translation_keys: vec![(0.0, Vec3::ZERO), (2.0, Vec3::X * 4.0), (3.0, Vec3::X * 99.0)], ..Default::default()
    })).id();
    let b = app.world.spawn((SceneName("B".into()), LocalTransform::from_translation(Vec3::Y), WorldTransform::IDENTITY, TimelinePlayer {
        duration: 4.0, time: 1.0, looping: true, playing: true, curve_mode: CurveInterpMode::Linear,
        scale_keys: vec![(0.0, Vec3::ONE), (4.0, Vec3::splat(5.0))],
        rotation_keys: vec![(0.0, Quat::IDENTITY), (4.0, Quat::from_rotation_z(1.0))], ..Default::default()
    })).id();
    state.select_entity(Some(a), &app);
    state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("timeline", "Timeline", true)], active: 0 };
    (app, state, a, b)
}

fn command(state: &mut EditorState, app: &mut App, name: &str) {
    assert!(handle_unity_command(name, state, app, None), "{name}");
}

fn sandbox_pose(sandbox: &Option<App>, name: &str) -> Option<(Entity, LocalTransform)> {
    sandbox.as_ref()?.world.iter_entities().find_map(|e| {
        (e.get::<SceneName>()?.0 == name).then_some((e.id(), *e.get::<LocalTransform>()?))
    })
}

#[test]
fn shared_seconds_sample_each_player_only_in_the_sandbox_and_stop_restores_authoring() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
        let (mut app, mut state, a, b) = scene();
        let authored = |app: &App| [a, b].map(|e| (app.world.get::<TimelinePlayer>(e).unwrap().clone(), *app.world.get::<LocalTransform>(e).unwrap()));
        let before = authored(&app);
        let dirty = state.scene_dirty;
        let mut sandbox = None;
        command(&mut state, &mut app, "TlMulti");
        command(&mut state, &mut app, "TlTransportPlay");
        preview::advance(&mut state, &app, 0.5);
        assert!(render_app(&state, &mut app, &mut sandbox));
        let (first_a, pose_a) = sandbox_pose(&sandbox, "A").unwrap();
        let (first_b, pose_b) = sandbox_pose(&sandbox, "B").unwrap();
        assert_eq!(pose_a.translation, [2.0, 0.0, 0.0]);
        assert_eq!(pose_b.translation, Vec3::Y.to_array());
        assert_eq!(pose_b.scale, [2.0; 3]);
        assert!(Quat::from_array(pose_b.rotation).abs_diff_eq(Quat::from_rotation_z(0.25), 1e-5));
        preview::advance(&mut state, &app, 2.0);
        assert!(render_app(&state, &mut app, &mut sandbox));
        assert_eq!(sandbox_pose(&sandbox, "A"), Some((first_a, LocalTransform::from_translation(Vec3::X * 4.0))));
        let (next_b, pose_b) = sandbox_pose(&sandbox, "B").unwrap();
        assert_eq!((next_b, pose_b.scale), (first_b, [4.0; 3]));
        command(&mut state, &mut app, &format!("TlMultiTrack_{}", b.to_bits()));
        assert!(render_app(&state, &mut app, &mut sandbox));
        assert_eq!(sandbox_pose(&sandbox, "B"), Some((first_b, before[1].1)));
        assert_eq!(preview::current(&state).unwrap().time, 2.0);
        assert_eq!(authored(&app), before);
        command(&mut state, &mut app, "TlTransportStop");
        assert!(!render_app(&state, &mut app, &mut sandbox));
        assert_eq!(authored(&app), before);
        let history = app.world.resource::<TransactionLog>();
        assert_eq!((history.undo_len(), history.redo_len(), state.scene_dirty), (0, 0, dirty));
    }).unwrap().join().unwrap();
}

#[test]
fn multi_ruler_drag_pauses_both_lanes_and_loop_wraps_only_the_shared_clock() {
    let (mut app, mut state, a, b) = scene();
    let panel = |app: &App, state: &EditorState| {
        let mut tree = UiTree::new();
        let root = build_timeline_body(&mut tree, app, state, 320.0, 230.0);
        tree.set_root(root);
        tree.compute_layout(320.0, 230.0);
        tree
    };
    let mut input = EditorInputController::default();
    let press = |input: &mut EditorInputController, state: &mut EditorState, app: &mut App, tree: &UiTree, id: &str| {
        let rect = find_rect(tree, id).unwrap();
        let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
        assert_eq!(hover_name(tree, x, y), id);
        input.cursor_px = [x, y];
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
    };
    for id in ["TlMulti", "TlTransportPlay"] {
        let tree = panel(&app, &state);
        press(&mut input, &mut state, &mut app, &tree, id);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    }
    assert!(preview::current(&state).unwrap().running);
    let tree = panel(&app, &state);
    let ruler = find_rect(&tree, "Slider_TlPreview").unwrap();
    assert!(find_rect(&tree, "TlAddKeyBtn").is_none());
    for e in [a, b] {
        let lane = find_rect(&tree, &format!("TlMultiTrack_{}::lane", e.to_bits())).unwrap();
        assert!((lane.x - ruler.x).abs() <= 1.0 && (lane.width - ruler.width).abs() <= 1.0);
    }
    press(&mut input, &mut state, &mut app, &tree, "Slider_TlPreview");
    input.handle_cursor_moved(ruler.x + ruler.width * 0.75, ruler.y + 12.0, Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    preview::advance(&mut state, &app, 1.0);
    let p = preview::current(&state).unwrap();
    assert!(!p.running && (p.time - 3.0).abs() < 1e-5);
    let poses: Vec<_> = p.samples(&app).collect();
    assert_eq!(poses[0].1.translation[0], 4.0);
    assert!((poses[1].1.scale[0] - 4.0).abs() < 1e-5);
    command(&mut state, &mut app, "TlTransportPlay");
    preview::advance(&mut state, &app, 2.0);
    let end = preview::current(&state).unwrap();
    assert_eq!((end.time, end.running), (4.0, false));
    command(&mut state, &mut app, "TlTransportLoop");
    command(&mut state, &mut app, "TlTransportPlay");
    preview::advance(&mut state, &app, 8.25);
    let start = preview::current(&state).unwrap();
    assert_eq!((start.time, start.running), (0.25, true));
    assert!(!app.world.get::<TimelinePlayer>(a).unwrap().looping);
    state.select_entity(Some(b), &app);
    assert!(state.tools.tl_preview.is_none());
}

#[test]
fn timeline_shorter_duration_hides_keys_without_discarding_them() {
    let (mut app, mut state, a, _) = scene();
    let build = |app: &App, state: &EditorState| {
        let mut tree = UiTree::new();
        let root = build_timeline_body(&mut tree, app, state, 720.0, 290.0);
        tree.set_root(root);
        tree.compute_layout(720.0, 290.0);
        tree
    };
    for view in ["TlView_Dopesheet", "TlView_Curves"] {
        command(&mut state, &mut app, view);
        let tree = build(&app, &state);
        let boundary = find_rect(&tree, "TlKey_0_1").unwrap();
        assert_eq!(hover_name(&tree, boundary.x + boundary.width * 0.5, boundary.y + boundary.height * 0.5), "TlKey_0_1");
        assert!(find_rect(&tree, "TlKey_0_2").is_none());
        assert_eq!(app.world.get::<TimelinePlayer>(a).unwrap().translation_keys[2], (3.0, Vec3::X * 99.0));
    }
    app.world.get_mut::<TimelinePlayer>(a).unwrap().duration = 3.0;
    assert!(find_rect(&build(&app, &state), "TlKey_0_2").is_some());
}

#[test]
fn stale_bindings_rebuild_without_retargeting_and_owner_loss_ends_preview() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
        let (mut app, mut state, a, b) = scene();
        let clip = app.world.get::<TimelinePlayer>(b).unwrap().clone();
        app.world.spawn((me_scene::TransientSceneEntity, LocalTransform::IDENTITY, clip.clone()));
        app.world.spawn((LocalTransform::IDENTITY, TimelinePlayer { duration: f32::NAN, ..Default::default() }));
        app.world.spawn(clip.clone());
        let mut sandbox = None;
        command(&mut state, &mut app, "TlMulti");
        command(&mut state, &mut app, "TlTransportPlay");
        assert_eq!(preview::current(&state).unwrap().samples(&app).count(), 2);
        assert!(render_app(&state, &mut app, &mut sandbox));
        assert!(sandbox_pose(&sandbox, "B").is_some());
        app.world.despawn(b);
        let replacement = app.world.spawn((SceneName("B2".into()), LocalTransform::IDENTITY, clip)).id();
        assert_ne!(b, replacement);
        preview::advance(&mut state, &app, 0.5);
        assert!(render_app(&state, &mut app, &mut sandbox));
        assert!(sandbox_pose(&sandbox, "B").is_none());
        assert_eq!(sandbox_pose(&sandbox, "B2").unwrap().1, LocalTransform::IDENTITY);
        assert_eq!(sandbox_pose(&sandbox, "A").unwrap().1.translation[0], 2.0);
        app.world.entity_mut(a).remove::<TimelinePlayer>();
        assert!(!render_app(&state, &mut app, &mut sandbox));
        preview::advance(&mut state, &app, 0.25);
        assert!(state.tools.tl_preview.is_none());
    }).unwrap().join().unwrap();
}
