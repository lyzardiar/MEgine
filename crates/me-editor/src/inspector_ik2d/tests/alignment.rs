use super::*;
use me_base::{Mat4, Quat};
use me_ecs::{ParentEntity, WorldTransform};

const ALIGN: &str = "Btn_IkMatchPose_1";

fn bound() -> (App, EditorState, Entity, Entity) {
    let (mut app, mut state, host) = rig_fixture("ThreeJointLimb");
    invoke(&mut app, &mut state, "Btn_IkFromTip");
    invoke(&mut app, &mut state, "IkChoice_Btn_IkFromTip_3");
    let goal = app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target.resolve_target(&app.world).unwrap();
    (app, state, host, goal)
}

#[test]
fn ik_match_pose_converts_world_axes_without_replacing_a_mirrored_goal() {
    let (mut app, mut state, host, goal) = bound();
    let trs = |x, y, angle, sx, sy| LocalTransform::from_trs(Vec3::new(x, y, 1.0), Quat::from_rotation_z(angle), Vec3::new(sx, sy, 1.0));
    let a = app.world.spawn((SceneName("Rig Root".into()), trs(2.0, 3.0, 0.5, 1.5, 0.8), WorldTransform::default())).id();
    let b = app.world.spawn((SceneName("Goal Root".into()), trs(-4.0, 1.0, -0.2, 0.7, -1.3), WorldTransform::default())).id();
    let before = trs(-1.0, 2.0, 0.3, -1.4, 0.75);
    app.world.entity_mut(host).insert((ParentEntity(a), trs(0.4, 0.5, 0.8, 0.5, 1.2)));
    app.world.entity_mut(goal).insert((ParentEntity(b), before));
    app.world.get_mut::<SpriteRenderer>(host).unwrap().flip_x = true;
    app.tick_edit_only();
    let binding = app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target;
    let world = |app: &App, e| app.world.get::<WorldTransform>(e).unwrap().to_mat4();
    let expected = world(&app, host) * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)) * Mat4::from_translation(Vec3::X * 2.0);
    let count = app.world.entities().len();
    let depth = app.world.resource::<TransactionLog>().undo_len();
    for width in [200.0, 320.0, 440.0] {
        let tree = layout(&app, &state, host, width);
        let r = crate::workspace::find_rect(&tree, ALIGN).unwrap();
        let hit = tree.hit_test(r.x + r.width * 0.5, r.y + r.height * 0.5).unwrap();
        assert_eq!(crate::controls_ctx::resolve_hit(&tree, hit).unwrap().0, ALIGN);
    }
    invoke(&mut app, &mut state, ALIGN);
    app.tick_edit_only();
    let aligned = *app.world.get::<LocalTransform>(goal).unwrap();
    let actual = world(&app, goal);
    assert!(actual.w_axis.abs_diff_eq(expected.w_axis, 1e-5));
    assert!(actual.x_axis.normalize().abs_diff_eq(expected.x_axis.normalize(), 1e-5));
    assert_eq!(aligned.scale, before.scale);
    assert_eq!(app.world.get::<ParentEntity>(goal).unwrap().0, b);
    invoke(&mut app, &mut state, ALIGN);
    assert_eq!(app.world.entities().len(), count);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<LocalTransform>(goal), Some(&before));
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<LocalTransform>(goal), Some(&aligned));
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target, binding);
}

#[test]
fn ik_match_pose_rechecks_locks_ancestry_and_singular_parents_before_writing() {
    let (mut app, mut state, host, goal) = bound();
    let root = app.world.spawn((SceneName("Root".into()), LocalTransform::IDENTITY, WorldTransform::default())).id();
    let depth = app.world.resource::<TransactionLog>().undo_len();
    let count = app.world.entities().len();
    let before = LocalTransform::IDENTITY;
    app.world.entity_mut(goal).insert(before);
    let check = |app: &mut App, state: &mut EditorState| {
        app.tick_edit_only();
        invoke(app, state, ALIGN);
        assert_eq!(app.world.get::<LocalTransform>(goal), Some(&before));
        assert_eq!(app.world.entities().len(), count);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    };
    state.locked_entities.insert(goal.to_bits());
    check(&mut app, &mut state);
    state.locked_entities.clear();
    app.world.get_mut::<SpriteRenderer>(host).unwrap().enabled = false;
    check(&mut app, &mut state);
    app.world.get_mut::<SpriteRenderer>(host).unwrap().enabled = true;
    app.world.entity_mut(host).insert(ParentEntity(goal));
    check(&mut app, &mut state);
    app.world.entity_mut(host).remove::<ParentEntity>();
    app.world.entity_mut(goal).insert(ParentEntity(root));
    app.world.get_mut::<LocalTransform>(root).unwrap().scale[0] = 0.0;
    check(&mut app, &mut state);
    app.world.get_mut::<LocalTransform>(root).unwrap().scale[0] = 1.0;
    app.tick_edit_only();
    invoke(&mut app, &mut state, ALIGN);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
}
