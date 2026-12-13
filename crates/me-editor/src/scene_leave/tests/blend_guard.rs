use super::*;
use me_anim::{AnimatorController, anim2d::ControllerRef};
use me_asset::{AssetMeta, ImporterKind};
use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};

#[test]
fn blend_guard_scene_switch_and_later_exit_cancel_retain_unapplied_tree() {
    let mut editor = Editor::dirty();
    let relative = "assets/Retained.controller.ron";
    let path = editor.state.project_root.join(relative);
    let raw = ron::to_string(&AnimatorController::default_locomotion()).unwrap();
    fs::write(&path, &raw).unwrap();
    let meta = AssetMeta::for_path(relative, ImporterKind::AnimatorController);
    meta.write(&path).unwrap();
    editor.state.refresh_assets();
    let target = editor.state.selected.unwrap();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Animator(ControllerRef { guid: meta.guid, path: relative.into() });
    editor.app.world.entity_mut(target).insert(player);
    editor.state.select_entity(Some(target), &editor.app);
    assert!(editor.state.try_save_current_scene(&mut editor.app));
    let scene = editor.state.active_scene_path.clone().unwrap();
    editor.action("AnimState_0");
    editor.action("AnimBtEnable");
    assert!(editor.state.animator2d.blend.has_unapplied_tree());
    request(Action::New2d, &mut editor.state, &mut editor.app, None);
    assert!(editor.state.animator2d.active.is_none());
    assert!(editor.state.animator2d.blend.pending_for(meta.guid).is_some());
    editor.exit();
    assert_eq!(title(&editor.state), "Unapplied Inspector Changes");
    editor.action("SceneLeaveCancel");
    assert!(editor.state.window_action.is_none());
    request(Action::Open(scene), &mut editor.state, &mut editor.app, None);
    if editor.state.active_modal == ActiveModal::SceneLeave {
        assert_eq!(title(&editor.state), "Unsaved Scene Changes");
        editor.action("SceneLeaveDiscard");
    }
    let player = editor.app.world.query_filtered::<me_ecs::Entity, me_ecs::With<AnimationPlayer2D>>()
        .iter(&editor.app.world).next().unwrap();
    editor.state.select_entity(Some(player), &editor.app);
    editor.action("AnimState_0");
    assert!(editor.state.animator2d.blend.pending_for(meta.guid).is_some());
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    editor.exit();
    editor.action("SceneLeaveDiscard");
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
}
