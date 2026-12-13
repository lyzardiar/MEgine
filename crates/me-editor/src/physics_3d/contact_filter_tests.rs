use super::{command, popup_press, verification::layout};
use crate::{state::EditorState, workspace::find_rect};
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity};
use me_physics::{BodyKind, Collider3D, PhysicsEvent3D, PhysicsEventKind::{Enter, Exit}, PhysicsEvents3D,
    PhysicsWorld3D, RigidBody3D, SceneLayer, TriggerEvent3D};
use me_scene::TransactionLog;

fn has_control(app: &App, state: &EditorState, name: &str) -> bool {
    find_rect(&layout(app, state, false), name).is_some()
}

fn step(app: &mut App, actor: Entity, counts: (usize, usize)) -> &PhysicsEvents3D {
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<PhysicsWorld3D>().interaction_counts(actor), counts);
    app.world.resource::<PhysicsEvents3D>()
}

#[test]
fn legacy_layer_mask_repair_tracks_live_trigger_and_contact_transitions() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let actor = app.world.spawn((HierarchyOrder(1), SceneLayer(7), LocalTransform::IDENTITY,
        RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() },
        Collider3D { collision_mask: 1 << 31, ..Default::default() })).id();
    let obstacle = app.world.spawn((HierarchyOrder(2), SceneLayer(40), LocalTransform::IDENTITY,
        Collider3D { is_sensor: true, collision_mask: 1, ..Default::default() })).id();
    state.select_entity(Some(actor), &app);
    assert!(step(&mut app, actor, (0, 0)).ordered.is_empty());
    let repair = "Btn_Phys3dReciprocateMask";
    assert!(has_control(&app, &state, repair));
    let history = app.world.resource::<TransactionLog>().undo_len();
    assert!(command(repair, &mut state, &mut app));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
    assert_eq!(app.world.get::<Collider3D>(obstacle).unwrap().collision_mask, 1 | (1 << 7));
    let trigger = |kind| TriggerEvent3D { sensor: obstacle, other: actor, kind };
    assert_eq!(step(&mut app, actor, (0, 1)).ordered, [PhysicsEvent3D::Trigger(trigger(Enter))]);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<Collider3D>(obstacle).unwrap().collision_mask, 1);
    assert_eq!(step(&mut app, actor, (0, 0)).ordered, [PhysicsEvent3D::Trigger(trigger(Exit))]);
    assert!(state.redo(&mut app).is_some());
    assert_eq!(step(&mut app, actor, (0, 1)).ordered, [PhysicsEvent3D::Trigger(trigger(Enter))]);

    state.select_entity(Some(obstacle), &app);
    assert!(command("ColTriggerToggle", &mut state, &mut app));
    let events = step(&mut app, actor, (1, 0));
    assert!(matches!(events.ordered.as_slice(), [PhysicsEvent3D::Trigger(left), PhysicsEvent3D::Collision(hit)]
        if *left == trigger(Exit) && hit.kind == Enter && (hit.entity_a, hit.entity_b) == (actor, obstacle)));
    state.select_entity(Some(actor), &app);
    for id in ["Col3dMaskBtn", "Btn_Mask3dNone", "Btn_Mask3dApply"] {
        assert!(popup_press(id, &mut state, &mut app));
    }
    assert!(matches!(step(&mut app, actor, (0, 0)).ordered.as_slice(), [PhysicsEvent3D::Collision(hit)]
        if hit.kind == Exit && (hit.entity_a, hit.entity_b) == (actor, obstacle)));
    state.select_entity(Some(obstacle), &app);
    assert!(command("ColTriggerToggle", &mut state, &mut app));
    assert!(step(&mut app, actor, (0, 0)).ordered.is_empty());
    assert_eq!(app.world.get::<SceneLayer>(obstacle), Some(&SceneLayer(40)));
}

#[test]
fn scale_diagnostic_selects_the_collapsed_ancestor_and_follows_recovery() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let root = app.world.spawn(LocalTransform::IDENTITY).id();
    let parent = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root))).id();
    let child = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(parent),
        Collider3D { offset: [1.0, 0.0, 0.0], ..Default::default() })).id();
    state.select_entity(Some(child), &app);
    let select = "Btn_Phys3dSelectScaledAncestor";
    let degenerate = "Card_Phys3dDegenerate";
    app.world.get_mut::<LocalTransform>(child).unwrap().scale[0] = 0.0;
    assert!(has_control(&app, &state, degenerate));
    assert!(!has_control(&app, &state, select));
    assert!(super::scene_outlines(&app, &state).is_empty());
    app.world.get_mut::<LocalTransform>(child).unwrap().scale[0] = 1.0;
    app.world.get_mut::<LocalTransform>(root).unwrap().scale[0] = 0.0;
    assert!(has_control(&app, &state, select));
    assert!(command(select, &mut state, &mut app));
    assert_eq!(state.selected, Some(root));
    app.world.get_mut::<LocalTransform>(root).unwrap().scale[0] = -2.0;
    state.select_entity(Some(child), &app);
    assert!(!has_control(&app, &state, degenerate));
    let outlines = super::scene_outlines(&app, &state);
    assert_eq!(outlines.len(), 1);
    assert!(outlines[0].selected);
    assert!(outlines[0].center.distance(Vec3::NEG_X * 2.0) < 1e-5);
    me_physics::sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(app.world.resource::<PhysicsWorld3D>().intersect_point(outlines[0].center, Default::default()), [child]);
}
