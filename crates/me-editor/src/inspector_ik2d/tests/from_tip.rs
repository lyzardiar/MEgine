use super::*;
use crate::menu_engine::MenuEntry;
use me_base::{JointPose2D, Mat4};
use me_render::{sprite_ik::evaluate_sprite_ik_2d, sprite_skin::{SpriteRigAssets2D, SpriteSkinPose2D}};

const ADD: &str = "Btn_IkFromTip";
const TIP: &str = "IkChoice_Btn_IkFromTip_3";

fn entries(state: &EditorState, app: &App) -> Vec<MenuEntry> { picker_entries(state, app, ADD).unwrap() }

#[test]
fn ik_from_tip_preserves_bent_mirrored_pose_and_replays_as_one_edit() {
    let (mut app, mut state, host) = rig_fixture("ThreeJointLimb");
    app.world.get_mut::<SpriteRenderer>(host).unwrap().flip_x = true;
    let mut pose = SpriteSkinPose2D::default();
    pose.overrides.insert(2, JointPose2D { translation: [1.0, 0.0], rotation_deg: -90.0, scale: [1.0; 2] });
    app.world.entity_mut(host).insert(pose.clone());
    for width in [200.0, 320.0, 440.0] {
        let tree = layout(&app, &state, host, width);
        let r = crate::workspace::find_rect(&tree, ADD).unwrap();
        let hit = tree.hit_test(r.x + r.width * 0.5, r.y + r.height * 0.5).unwrap();
        assert_eq!(crate::controls_ctx::resolve_hit(&tree, hit).unwrap().0, ADD);
    }
    let depth = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, ADD);
    assert!(matches!(entries(&state, &app).as_slice(), [MenuEntry::Item { id, enabled: true, .. }] if id == TIP));
    invoke(&mut app, &mut state, TIP);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    let ik = app.world.get::<SpriteIk2D>(host).unwrap();
    let chain = &ik.solvers[0];
    assert_eq!((chain.root_joint_id, chain.mid_joint_id, chain.effector), (1, 2, IkEffector2D::Joint { tip_joint_id: 3 }));
    assert_eq!(chain.bend_direction, BendDirection2D::Clockwise);
    let RuntimeIkTargetBinding::Entity { entity, stable_id } = chain.target else { panic!("missing goal") };
    let local = *app.world.get::<LocalTransform>(entity).unwrap();
    assert!(local.translation_vec().abs_diff_eq(Vec3::new(-1.0, -1.0, 0.0), 1e-5));
    let rig = author::rig(&app.world, host).unwrap();
    let readout = evaluate_sprite_ik_2d(rig, ik, app.world.get::<SpriteRenderer>(host).unwrap(), Mat4::IDENTITY,
        Some(&pose), |_| Ok(Some(Mat4::from(local.to_affine()))));
    assert!(readout.diagnostics.is_empty());
    let after = readout.pose().unwrap_or(&pose);
    for joint in &rig.asset().skeleton.joints {
        let local = |p: &SpriteSkinPose2D| p.overrides.get(&joint.id).copied().unwrap_or(joint.bind_pose).to_mat4();
        assert!(local(after).abs_diff_eq(local(&pose), 1e-5), "first solve moved joint #{}", joint.id);
    }
    invoke(&mut app, &mut state, ADD);
    assert!(matches!(entries(&state, &app).as_slice(), [MenuEntry::Item { enabled: false, .. }]));
    invoke(&mut app, &mut state, TIP);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<SpriteIk2D>(host).unwrap().solvers.is_empty());
    assert!(app.world.get_entity(entity).is_err());
    state.redo(&mut app).unwrap();
    let RuntimeIkTargetBinding::Entity { entity, stable_id: replay } = app.world.get::<SpriteIk2D>(host).unwrap().solvers[0].target else { panic!("lost goal") };
    assert_eq!(replay, stable_id);
    assert_eq!(app.world.get::<LocalTransform>(entity), Some(&local));
}

#[test]
fn ik_from_tip_two_joint_fallback_and_stale_picker_guards() {
    let (mut app, mut state, host) = rig_fixture("TwoJointArm");
    let choice = "IkChoice_Btn_IkFromTip_2";
    let depth = app.world.resource::<TransactionLog>().undo_len();
    invoke(&mut app, &mut state, ADD);
    assert!(entries(&state, &app).iter().any(|entry| matches!(entry, MenuEntry::Item { id, label, .. } if id == choice && label.contains("[1, 0]"))));
    SpriteRigAssets2D::sync(&mut app.world, &state.project_root);
    invoke(&mut app, &mut state, choice);
    assert!(entries(&state, &app).is_empty());
    invoke(&mut app, &mut state, ADD);
    state.locked_entities.insert(host.to_bits());
    invoke(&mut app, &mut state, choice);
    state.locked_entities.clear();
    state.is_playing = true;
    invoke(&mut app, &mut state, choice);
    state.is_playing = false;
    app.world.get_mut::<SpriteIk2D>(host).unwrap().next_solver_id = u32::MAX;
    invoke(&mut app, &mut state, choice);
    let other = app.world.spawn((SceneName("Other".into()), SpriteIk2D::default(), SpriteRenderer::default())).id();
    let skin = app.world.get::<SpriteSkin2D>(host).unwrap().clone();
    app.world.entity_mut(other).insert(skin);
    state.select_entity(Some(other), &app);
    invoke(&mut app, &mut state, choice);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
    assert!(app.world.get::<SpriteIk2D>(other).unwrap().solvers.is_empty());
    state.select_entity(Some(host), &app);
    app.world.get_mut::<SpriteIk2D>(host).unwrap().next_solver_id = 8;
    invoke(&mut app, &mut state, ADD);
    invoke(&mut app, &mut state, choice);
    let chain = &app.world.get::<SpriteIk2D>(host).unwrap().solvers[0];
    assert_eq!((chain.id, chain.root_joint_id, chain.mid_joint_id, chain.effector), (8, 1, 2, IkEffector2D::default()));
    let target = chain.target.resolve_target(&app.world).unwrap();
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().translation, [2.0, 0.0, 0.0]);
}
