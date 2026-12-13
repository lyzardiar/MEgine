use super::{link, overlays};
use crate::{control_actions::handle_unity_command, state::EditorState};
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, SceneRecordId, WorldTransform};
use me_scene::{NavAgent3D, NavAgentRuntime3D, NavLinkDirection3D, NavLinkSpan3D, NavMeshLink3D, NavPathStatus3D, TransactionLog};
use me_ui::{DockNode, DockTab, UiStyle, UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};

fn fixture() -> (App, EditorState, Entity) {
    let mut app = crate::build_editor_shell_app(true);
    let owner = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(101))).id();
    let mut state = EditorState::default();
    state.select_entity(Some(owner), &app);
    state.scene_is_2d = false;
    state.show_gizmos = true;
    state.dock.maximized = None;
    state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", true)], active: 0 };
    state.cam_target = Vec3::X * 2.0;
    state.cam_yaw = 0.0;
    state.cam_pitch = -1.22;
    state.cam_distance = 13.0;
    state.scene_is_iso = true;
    (app, state, owner)
}

fn command(app: &mut App, state: &mut EditorState, owner: Entity, name: &str) {
    let id = format!("{name}@{}", owner.to_bits());
    assert!(handle_unity_command(&id, state, app, None), "{id}");
}

fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn agent_inspector_range_precision_lock_and_undo_follow_command_route() {
    let (mut app, mut state, owner) = fixture();
    command(&mut app, &mut state, owner, "NavAddAgentBtn");
    let default = *app.world.get::<NavAgent3D>(owner).unwrap();
    let count = history(&app);
    let input = "NavAgent_BaseOffset";
    for value in ["-100.25", "101", "NaN"] {
        command(&mut app, &mut state, owner, input);
        state.numeric_draft = value.into();
        assert!(super::finish_field(&mut state, &mut app, true));
        assert!(state.nav.error.is_some());
        assert_eq!(history(&app), count);
        assert_eq!(app.world.get::<NavAgent3D>(owner), Some(&default));
    }
    command(&mut app, &mut state, owner, input);
    state.numeric_draft = "-0.1234567".into();
    assert!(super::finish_field(&mut state, &mut app, true));
    let saved = *app.world.get::<NavAgent3D>(owner).unwrap();
    assert_eq!(saved.base_offset, -0.1234567);
    assert_eq!(saved.motion_settings().base_offset, saved.base_offset);
    command(&mut app, &mut state, owner, input);
    assert!(super::finish_field(&mut state, &mut app, true));
    assert_eq!(history(&app), count + 1);
    command(&mut app, &mut state, owner, input);
    state.numeric_draft = "1".into();
    state.locked_entities.insert(owner.to_bits());
    assert!(super::finish_field(&mut state, &mut app, true));
    for control in ["NavAgentEnabledToggle", "NavAgentAutoBrakingToggle", input] {
        command(&mut app, &mut state, owner, control);
    }
    assert!(state.numeric_field.is_none());
    let mut tree = UiTree::new();
    let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle::default());
    crate::inspector_nav::build(&mut tree, &app, &state, root, owner);
    for name in [input, "NavAgentEnabledToggle", "NavAgentAutoBrakingToggle"] {
        let id = format!("{name}@{}", owner.to_bits());
        assert!(tree.iter().find(|(_, n)| n.name == id).unwrap().1.style.hit_test_transparent, "{id}");
    }
    assert_eq!(app.world.get::<NavAgent3D>(owner), Some(&saved));
    assert_eq!(history(&app), count + 1);
    state.locked_entities.remove(&owner.to_bits());
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<NavAgent3D>(owner), Some(&default));
    assert!(state.redo(&mut app).is_some());
    assert_eq!(app.world.get::<NavAgent3D>(owner), Some(&saved));
}

#[test]
fn link_scene_axis_drag_commits_one_local_edit_and_survives_document_round_trip() {
    let (mut app, mut state, owner) = fixture();
    command(&mut app, &mut state, owner, "NavAddLinkBtn");
    assert!(super::visible(&app, &state));
    let before = *app.world.get::<NavMeshLink3D>(owner).unwrap();
    let count = history(&app);
    state.snap_enabled = false;
    app.world.get_mut::<LocalTransform>(owner).unwrap().scale = [2.0, 1.0, 1.0];
    command(&mut app, &mut state, owner, "NavLinkEditEnd");
    assert_eq!(state.nav.link.mode, Some((owner, link::End::End)));
    let mut tree = UiTree::new();
    let scene = tree.spawn("scene_view", WidgetKind::Panel, UiStyle { width: Some(800.0), height: Some(600.0), ..Default::default() });
    tree.set_root(scene);
    tree.compute_layout(800.0, 600.0);
    let origin = link::world_matrix(&app, owner).unwrap().transform_point3(before.end.into());
    let shaft = origin + Vec3::X * crate::gizmo_drag::gizmo_scale_at(&state, origin) * 0.8;
    let camera = state.build_scene_camera(800.0 / 600.0);
    let project = |p| {
        let screen = (camera.proj * camera.view).project_point3(p);
        [(screen.x + 1.0) * 400.0, (1.0 - screen.y) * 300.0]
    };
    assert!(link::input::pointer(&mut state, &mut app, &tree, project(shaft), MouseButton::Left, ElementState::Pressed, true, None));
    assert!(state.nav.link.drag.is_some());
    let to = project(shaft + Vec3::X * 2.0);
    assert!(link::input::motion(&mut state, &app, to, false));
    assert_eq!(history(&app), count);
    assert_eq!(app.world.get::<NavMeshLink3D>(owner), Some(&before));
    assert!(link::input::pointer(&mut state, &mut app, &tree, to, MouseButton::Left, ElementState::Released, true, None));
    let saved = *app.world.get::<NavMeshLink3D>(owner).unwrap();
    assert!((saved.end[0] - before.end[0] - 1.0).abs() < 1e-4);
    assert_eq!(saved.end[1..], before.end[1..]);
    assert_eq!(saved.start, before.start);
    assert_eq!(history(&app), count + 1);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<NavMeshLink3D>(owner), Some(&before));
    assert!(state.redo(&mut app).is_some());
    let doc = me_scene::capture_scene_document(&mut app.world, "NavLink");
    let reopened = ron::from_str(&ron::to_string(&doc).unwrap()).unwrap();
    let mut world = me_ecs::World::new();
    let restored = me_scene::restore_scene_snapshot(&mut world, &reopened);
    assert_eq!(world.get::<NavMeshLink3D>(restored[&101]), Some(&saved));
}

#[test]
fn play_route_rebases_remaining_links_and_draws_direction_from_agent_foot() {
    let (mut app, mut state, owner) = fixture();
    let mut runtime = NavAgentRuntime3D::default();
    runtime.destination = Some(Vec3::X * 4.0);
    runtime.last_path_status = Some(NavPathStatus3D::Complete);
    runtime.last_path_polys = [Some(0), Some(3)];
    runtime.waypoints = (0..5).map(|i| Vec3::X * i as f32).collect();
    let span = |id, direction, entry| NavLinkSpan3D { link_id: id, direction, entry_index: entry, exit_index: entry + 1 };
    let forward = NavLinkDirection3D::StartToEnd;
    let backward = NavLinkDirection3D::EndToStart;
    runtime.link_spans = vec![span(11, forward, 1), span(12, backward, 3)];
    runtime.current_segment = 1;
    let mut world_pose = WorldTransform::IDENTITY;
    world_pose.matrix[12] = 1.25;
    world_pose.matrix[13] = 100.0;
    // Old files can contain out-of-range offsets. The runtime uses its sanitized foot position.
    app.world.entity_mut(owner).insert((NavAgent3D { base_offset: 120.0, ..Default::default() }, runtime, world_pose));
    state.is_playing = true;
    let live = overlays(&app, &state).1.unwrap();
    let path = live.path.unwrap();
    assert_eq!(path.start, Vec3::X * 1.25);
    assert_eq!(live.body.unwrap().origin, path.start);
    assert_eq!(path.result.end_poly, Some(3));
    assert_eq!(path.result.waypoints, vec![path.start, Vec3::X * 2.0, Vec3::X * 3.0, Vec3::X * 4.0]);
    assert_eq!(path.result.link_spans, vec![span(11, forward, 0), span(12, backward, 2)]);

    let mut tree = UiTree::new();
    let scene = tree.spawn("scene_view", WidgetKind::Panel, UiStyle::default());
    link::overlay::draw(&mut tree, scene, &mut app, &state, [800.0, 600.0]);
    for name in ["NavLinkQueryStartToEnd", "NavLinkQueryEndToStart"] {
        assert_eq!(tree.iter().filter(|(_, n)| n.name == name).count(), 1, "{name}");
    }
    app.world.get_mut::<NavAgentRuntime3D>(owner).unwrap().current_segment = 2;
    let path = overlays(&app, &state).1.unwrap().path.unwrap();
    assert_eq!(path.result.link_spans, vec![span(12, backward, 1)]);
    let mut runtime = app.world.get_mut::<NavAgentRuntime3D>(owner).unwrap();
    runtime.current_segment = 0;
    runtime.current_poly = Some(0);
    runtime.link_spans = vec![span(11, forward, 0)];
    let path = overlays(&app, &state).1.unwrap().path.unwrap();
    assert_eq!(path.result.waypoints[..3], [path.start, Vec3::ZERO, Vec3::X]);
    assert_eq!(path.result.link_spans, vec![span(11, forward, 1)]);
    state.nav.path = false;
    assert!(overlays(&app, &state).1.is_none());
}
