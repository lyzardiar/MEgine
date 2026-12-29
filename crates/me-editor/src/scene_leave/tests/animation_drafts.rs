use super::*;
use crate::{inspector_anim2d as animator, timeline_2d_actions as timeline};
use me_anim::{AnimatorController, anim2d::{AnimationClip2D, ClipRef, ControllerRef, WrapMode2D}};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::LocalTransform;
use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};

fn clean() -> Editor {
    let mut editor = Editor::dirty();
    assert!(editor.state.try_save_current_scene(&mut editor.app));
    assert!(!editor.state.scene_dirty);
    editor
}

fn asset(editor: &mut Editor, relative: &str, kind: ImporterKind, body: String) -> (PathBuf, AssetGuid) {
    let path = editor.state.project_root.join(relative);
    fs::write(&path, body).unwrap();
    let meta = AssetMeta::for_path(relative, kind);
    meta.write(&path).unwrap();
    editor.state.refresh_assets();
    (path, meta.guid)
}

fn select_player(editor: &mut Editor, driver: AnimationDriver2D) -> me_ecs::Entity {
    let mut player = AnimationPlayer2D::default();
    player.driver = driver;
    let owner = editor.app.world.spawn((SceneName("Player".into()), LocalTransform::IDENTITY, player)).id();
    editor.state.select_entity(Some(owner), &editor.app);
    timeline::sync(&mut editor.state, &editor.app);
    owner
}

fn clip(editor: &mut Editor, relative: &str) -> (PathBuf, AssetGuid) {
    let (path, guid) = asset(editor, relative, ImporterKind::Animation2DClip, AnimationClip2D::default().to_ron().unwrap());
    select_player(editor, AnimationDriver2D::Timeline(ClipRef { guid, path: relative.into() }));
    editor.action("Seg_Tl2dWrapMode");
    assert!(editor.state.anim2d.documents[&guid].dirty());
    (path, guid)
}

fn graph(editor: &mut Editor) -> (PathBuf, AssetGuid) {
    let relative = "assets/Walk.controller.ron";
    let body = ron::to_string(&AnimatorController::default_locomotion()).unwrap();
    let (path, guid) = asset(editor, relative, ImporterKind::AnimatorController, body);
    select_player(editor, AnimationDriver2D::Animator(ControllerRef { guid, path: relative.into() }));
    animator::edit_controller(&mut editor.state, &mut editor.app, |_, ctrl| ctrl.states[0].position = [555.0, 222.0]).unwrap();
    assert!(animator::controller_dirty(&editor.state));
    (path, guid)
}

fn prompted(editor: &Editor) -> Document {
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    assert!(editor.state.window_action.is_none());
    let pending = editor.state.scene_document.pending_scene_leave.as_ref().unwrap();
    let Prompt::Animation(doc, _) = pending.prompt else { panic!("expected an animation prompt") };
    doc
}

#[test]
fn animation_exit_saves_each_inactive_document_across_scene_changes() {
    let mut editor = clean();
    let (a, first) = clip(&mut editor, "assets/First.anim2d.ron");
    let (b, second) = clip(&mut editor, "assets/Second.anim2d.ron");
    let (controller, guid) = graph(&mut editor);
    let scene = editor.state.active_scene_path.clone().unwrap();
    request(Action::Open(scene), &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(editor.state.anim2d.active.is_none() && editor.state.animator2d.active.is_none());
    assert!(!editor.state.scene_dirty);

    editor.exit();
    for expected in [Document::Clip(first.min(second)), Document::Clip(first.max(second)), Document::Controller(guid)] {
        assert!(prompted(&editor) == expected);
        editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    }
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    for path in [a, b] {
        let (loaded, _) = AnimationClip2D::from_ron(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(loaded.wrap_mode, WrapMode2D::Loop);
    }
    let loaded: AnimatorController = ron::from_str(&fs::read_to_string(controller).unwrap()).unwrap();
    assert_eq!(loaded.states[0].position, [555.0, 222.0]);
    assert!(timeline::dirty_clips(&editor.state).is_empty() && animator::dirty_controllers(&editor.state).is_empty());
}

#[test]
fn animation_exit_discard_is_scoped_to_one_request_and_cancel_preserves_history() {
    let mut editor = Editor::dirty();
    let (path, clip_guid) = clip(&mut editor, "assets/A.anim2d.ron");
    let (_, ctrl_guid) = graph(&mut editor);
    let bytes = fs::read(&path).unwrap();
    request(Action::Project("OtherProject".into()), &mut editor.state, &mut editor.app, None);
    assert!(prompted(&editor) == Document::Clip(clip_guid));
    editor.click("SceneLeaveDiscard");
    assert!(prompted(&editor) == Document::Controller(ctrl_guid));
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert_eq!(editor.state.anim2d.documents[&clip_guid].lengths(), (1, 0));
    assert_eq!(animator::controller_history_lengths(&editor.state), Some((1, 0)));
    editor.exit();
    assert!(prompted(&editor) == Document::Clip(clip_guid));
    editor.action("SceneLeaveDiscard");
    editor.action("SceneLeaveSave");
    assert_eq!(title(&editor.state), "Unsaved Scene Changes");
    editor.action("SceneLeaveCancel");
    assert!(editor.state.window_action.is_none());
    editor.exit();
    assert!(prompted(&editor) == Document::Clip(clip_guid));
    editor.action("SceneLeaveDiscard");
    editor.action("SceneLeaveDiscard");
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn animation_exit_retains_invalid_inactive_event_across_scene_change_save_failure_and_cancel() {
    let mut editor = clean();
    let relative = "assets/Events.anim2d.ron";
    let body = AnimationClip2D {
        events: vec![me_anim::anim2d::AnimationEventMarker2D { tick: 5, function: "onStep".into(), slot: 0, param: Default::default() }],
        ..Default::default()
    }.to_ron().unwrap();
    let (path, guid) = asset(&mut editor, relative, ImporterKind::Animation2DClip, body.clone());
    let driver = AnimationDriver2D::Timeline(ClipRef { guid, path: relative.into() });
    select_player(&mut editor, driver.clone());
    editor.action("Btn_Tl2dNextEvent");
    editor.action("Input_Tl2dEventFunc");
    editor.state.numeric_draft = "bad-name".into();
    let scene = editor.state.active_scene_path.clone().unwrap();
    request(Action::Open(scene), &mut editor.state, &mut editor.app, None);
    assert!(editor.state.anim2d.active.is_none());
    assert_eq!(timeline::dirty_clips(&editor.state), [guid]);
    editor.exit();
    assert!(prompted(&editor) == Document::Clip(guid));
    editor.action("SceneLeaveSave");
    assert!(prompted(&editor) == Document::Clip(guid));
    assert!(editor.state.scene_document.pending_scene_leave.as_ref().unwrap().error.as_ref().unwrap().contains("Review event"));
    editor.action("SceneLeaveCancel");
    assert!(editor.state.window_action.is_none());
    select_player(&mut editor, driver);
    editor.action("Btn_Tl2dReviewEvent");
    assert_eq!(editor.state.numeric_draft, "bad-name");
    editor.exit();
    assert!(prompted(&editor) == Document::Clip(guid));
    editor.action("SceneLeaveDiscard");
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    assert_eq!(fs::read_to_string(path).unwrap(), body);
}

#[test]
fn animation_exit_unapplied_tree_needs_its_own_discard_choice() {
    let mut editor = clean();
    let (path, guid) = graph(&mut editor);
    let bytes = fs::read(&path).unwrap();
    editor.action("AnimState_0");
    editor.action("AnimBtEnable");
    assert!(editor.state.animator2d.blend.has_unapplied_tree());
    editor.exit();
    assert_eq!(title(&editor.state), "Unapplied Inspector Changes");
    editor.action("SceneLeaveSave");
    assert_eq!(title(&editor.state), "Unapplied Inspector Changes");
    editor.action("SceneLeaveDiscard");
    assert!(prompted(&editor) == Document::Controller(guid));
    editor.action("SceneLeaveCancel");
    assert!(editor.state.animator2d.blend.has_unapplied_tree());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn animation_exit_refuses_changed_controller_after_refresh_and_allows_retry() {
    let mut editor = clean();
    let (path, guid) = graph(&mut editor);
    let original = fs::read_to_string(&path).unwrap();
    let changed = format!("// external comment\n{original}");
    fs::write(&path, &changed).unwrap();
    editor.state.refresh_assets();
    timeline::sync(&mut editor.state, &editor.app);
    editor.state.select_entity(None, &editor.app);
    timeline::sync(&mut editor.state, &editor.app);
    editor.exit();
    editor.action("SceneLeaveSave");
    assert!(prompted(&editor) == Document::Controller(guid));
    assert!(editor.state.scene_document.pending_scene_leave.as_ref().unwrap().error.as_ref().unwrap().contains("changed on disk"));
    assert_eq!(fs::read_to_string(&path).unwrap(), changed);
    editor.action("SceneLeaveCancel");
    assert!(editor.state.window_action.is_none());
    assert_eq!(animator::dirty_controllers(&editor.state), [guid]);
    fs::write(&path, original).unwrap();
    editor.exit();
    editor.action("SceneLeaveSave");
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    assert!(animator::dirty_controllers(&editor.state).is_empty());
}

#[test]
fn animation_exit_play_cancel_then_missing_sidecar_blocks_close() {
    let mut editor = clean();
    let (path, guid) = clip(&mut editor, "assets/Missing.anim2d.ron");
    let before = fs::read(&path).unwrap();
    editor.state.enter_play_mode(&mut editor.app);
    editor.exit();
    assert!(prompted(&editor) == Document::Clip(guid));
    editor.action("SceneLeaveCancel");
    assert!(editor.state.is_playing && editor.state.window_action.is_none());
    editor.exit();
    let sidecar = AssetMeta::sidecar_path(&path);
    let metadata = fs::read(&sidecar).unwrap();
    fs::remove_file(&sidecar).unwrap();
    editor.action("SceneLeaveSave");
    assert!(!editor.state.is_playing);
    assert!(prompted(&editor) == Document::Clip(guid));
    assert!(editor.state.scene_document.pending_scene_leave.as_ref().unwrap().error.is_some());
    assert_eq!(fs::read(&path).unwrap(), before);
    fs::write(&sidecar, metadata).unwrap();
    editor.action("SceneLeaveSave");
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    assert_ne!(fs::read(path).unwrap(), before);
}
