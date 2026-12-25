use super::*;
use crate::tool_actions::{apply_tool_slider, handle_tool_command};
use crate::tool_state::AnimatorSelection;
use me_app::App;
use me_base::Vec3;
use me_scene::{SceneName, TransactionLog, capture_scene_document};
use std::path::Path;

fn scene() -> (EditorState, App, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.spawn_gameobject("timeline_director", None, &mut app);
    let owner = state.selected.unwrap();
    state.scene_dirty = false;
    (state, app, owner)
}

fn history(app: &App) -> usize {
    app.world.resource::<TransactionLog>().undo_len()
}

#[test]
fn auto_key_undo_restores_both_transform_and_timeline() {
    let (mut state, mut app, owner) = scene();
    let initial = *app.world.get::<LocalTransform>(owner).unwrap();
    let count = history(&app);
    state.tools.tl_auto_key = true;
    state.edit_selected_transform(&mut app, |tr| tr.translation[0] += 1.0, "Move and record");

    assert!(state.scene_dirty);
    assert_eq!(history(&app), count + 1);
    let moved = *app.world.get::<LocalTransform>(owner).unwrap();
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().translation_keys, [(0.0, Vec3::from_array(moved.translation))]);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move and record"));
    assert_eq!(app.world.get::<LocalTransform>(owner), Some(&initial));
    assert!(app.world.get::<TimelinePlayer>(owner).unwrap().translation_keys.is_empty());
    assert_eq!(state.redo(&mut app).as_deref(), Some("Move and record"));
    assert_eq!(app.world.get::<LocalTransform>(owner), Some(&moved));
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().translation_keys.len(), 1);
}

#[test]
fn timeline_scrub_stays_out_of_scene_snapshots_and_drag_commits_once() {
    let (mut state, mut app, owner) = scene();
    let authored = *app.world.get::<LocalTransform>(owner).unwrap();
    app.world.get_mut::<TimelinePlayer>(owner).unwrap().translation_keys = vec![(0.0, Vec3::ZERO), (5.0, Vec3::splat(10.0))];
    let count = history(&app);
    state.focus_panel = crate::state::FocusPanel::Timeline;
    apply_tool_slider("Slider_TlScrub", 0.5, &mut state, &mut app);
    with_preview_pose(&state, &mut app, |app| {
        assert_eq!(app.world.get::<LocalTransform>(owner).unwrap().translation, [5.0; 3]);
    });
    assert_eq!(app.world.get::<LocalTransform>(owner), Some(&authored));
    assert!(!state.scene_dirty);
    assert_eq!(history(&app), count);
    let snapshot = capture_scene_document(&mut app.world, "Timeline preview test");
    let name = &app.world.get::<SceneName>(owner).unwrap().0;
    let director = snapshot.entities.iter().find(|record| &record.name == name).unwrap();
    assert_eq!(director.translation, authored.translation);
    assert_eq!(director.timeline_player.as_ref().unwrap().translation_keys.len(), 2);

    begin_timeline_drag(&mut state, &app, "Move Timeline key");
    let key = SelectedKeyframe::read(&state, &app, 0, 1).unwrap();
    assert_eq!(move_key(&mut state, &app, key, 1.0), 1);
    assert_eq!(move_key(&mut state, &app, key, 2.0), 1);
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().translation_keys[1].0, 5.0);
    finish_drag(&mut state, &mut app);
    assert_eq!(history(&app), count + 1);
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().translation_keys[1].0, 2.0);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move Timeline key"));
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().translation_keys[1].0, 5.0);

    begin_timeline_drag(&mut state, &app, "Set Timeline duration");
    apply_tool_slider("Slider_TlClipDur", 0.5, &mut state, &mut app);
    assert!(cancel_drag(&mut state));
    finish_drag(&mut state, &mut app);
    assert_eq!(history(&app), count);
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().duration, 5.0);
}

#[test]
fn animator_slider_undo_and_play_mutation_guard() {
    let (mut state, mut app, owner) = scene();
    state.add_component_selected(&mut app, "AddComp_AnimatorExample");
    let before = app.world.get::<AnimatorController>(owner).unwrap().transitions[0].duration;
    let count = history(&app);
    state.scene_dirty = false;
    state.tools.anim_selected = AnimatorSelection::Transition(0);
    crate::inspector_anim2d::begin_controller_drag(&mut state, &app);
    apply_tool_slider("Slider_AnimTransDur", 0.2, &mut state, &mut app);
    apply_tool_slider("Slider_AnimTransDur", 0.9, &mut state, &mut app);
    assert_eq!(history(&app), count);
    assert_eq!(app.world.get::<AnimatorController>(owner).unwrap().transitions[0].duration, before);
    finish_drag(&mut state, &mut app);
    assert!(state.scene_dirty);
    assert_eq!(history(&app), count + 1);
    let after = app.world.get::<AnimatorController>(owner).unwrap().transitions[0].duration;
    assert_ne!(before, after);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Edit Animator graph"));
    assert_eq!(app.world.get::<AnimatorController>(owner).unwrap().transitions[0].duration, before);
    assert_eq!(state.redo(&mut app).as_deref(), Some("Edit Animator graph"));
    assert_eq!(app.world.get::<AnimatorController>(owner).unwrap().transitions[0].duration, after);

    state.is_playing = true;
    state.scene_dirty = false;
    let node_count = app.world.get::<AnimatorController>(owner).unwrap().states.len();
    handle_tool_command("AnimAddStateBtn", &mut state, &mut app);
    handle_tool_command("TlAddKeyBtn", &mut state, &mut app);
    apply_tool_slider("Slider_TlClipDur", 0.5, &mut state, &mut app);
    assert_eq!(app.world.get::<AnimatorController>(owner).unwrap().states.len(), node_count);
    assert!(app.world.get::<TimelinePlayer>(owner).unwrap().translation_keys.is_empty());
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().duration, 5.0);
    assert_eq!(history(&app), count + 1);
    assert!(!state.scene_dirty);
}

#[test]
fn timeline_import_is_undoable_and_export_preserves_the_original_asset() {
    let (mut state, mut app, owner) = scene();
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/animation");
    std::fs::create_dir_all(&base).unwrap();
    let fixture = me_project::StagingDir::new(&base).unwrap();
    let root = fixture.path().canonicalize().unwrap();
    state.project_root = root.clone();
    state.assets_root = root.join("assets");
    state.current_dir = state.assets_root.clone();
    let animations = state.assets_root.join("Animations");
    std::fs::create_dir_all(&animations).unwrap();
    let entity_name = &app.world.get::<SceneName>(owner).unwrap().0;
    let source = animations.join(format!("{entity_name}.timeline.ron"));
    let copy = animations.join(format!("{entity_name}_2.timeline.ron"));
    let source_text = "(duration: 7.0, looping: false)";
    std::fs::write(&source, source_text).unwrap();

    state.open_asset(&source, &mut app, None);
    assert!(state.scene_dirty);
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().duration, 7.0);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Timeline Player"));
    assert_eq!(app.world.get::<TimelinePlayer>(owner).unwrap().duration, 5.0);
    assert_eq!(state.redo(&mut app).as_deref(), Some("Apply Timeline Player"));
    export_timeline(&mut state, &app);
    assert_eq!(std::fs::read_to_string(&source).unwrap(), source_text);
    assert!(copy.is_file() && me_asset::AssetMeta::sidecar_path(&copy).is_file());
    let guid = || me_asset::AssetMeta::read(&copy, "copy", me_asset::ImporterKind::Raw).unwrap().guid;
    let original_guid = guid();
    let moved = animations.join("Moved.timeline.ron");
    std::fs::rename(&copy, &moved).unwrap();
    std::fs::rename(me_asset::AssetMeta::sidecar_path(&copy), me_asset::AssetMeta::sidecar_path(&moved)).unwrap();
    export_timeline(&mut state, &app);
    assert_ne!(original_guid, guid());
}
