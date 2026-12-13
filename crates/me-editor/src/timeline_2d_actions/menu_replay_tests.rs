use super::*;
use crate::{
    control_actions::handle_unity_command, inspector_anim2d as animator,
    menu_engine::MenuEntry, state::OpenMenu,
};
use me_anim::{
    AnimatorController, CurveInterpMode,
    anim2d::{AnimationEventMarker2D, AnimationEventParam2D, ControllerRef},
};
use me_ecs::LocalTransform;
use me_scene::{SceneName, TransactionLog, format::SerializedTimelinePlayer};
use std::fs;
use winit::keyboard::KeyCode;

#[path = "clip_cleanup_tests.rs"]
mod clip_cleanup_tests;

struct Replay {
    state: EditorState,
    app: App,
    project: me_project::StagingDir,
}

impl Replay {
    fn new() -> Self {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/editor-wave2/last/anim/runtime");
        fs::create_dir_all(&scratch).unwrap();
        let project = me_project::StagingDir::new(&scratch).unwrap();
        let root = project.path().to_owned();
        let assets = root.join("assets");
        fs::create_dir(&assets).unwrap();
        let state = EditorState::for_project(root, assets);
        let app = crate::build_editor_app(true);
        Self { state, app, project }
    }

    fn write(&self, relative: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.project.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn asset(&self, relative: &str, body: impl AsRef<[u8]>, kind: ImporterKind) -> (PathBuf, AssetGuid) {
        let path = self.write(relative, body);
        let meta = AssetMeta::for_path(relative, kind);
        meta.write(&path).unwrap();
        (path, meta.guid)
    }

    fn spawn_player(&mut self, driver: AnimationDriver2D) -> Entity {
        let mut player = AnimationPlayer2D::default();
        player.driver = driver;
        let owner = self.app.world.spawn((SceneName("Player".into()), LocalTransform::IDENTITY, player)).id();
        self.state.select_entity(Some(owner), &self.app);
        sync(&mut self.state, &self.app);
        owner
    }

    fn player(&self, owner: Entity) -> &AnimationPlayer2D {
        self.app.world.get::<AnimationPlayer2D>(owner).unwrap()
    }

    fn command(&mut self, name: &str) {
        assert!(handle_unity_command(name, &mut self.state, &mut self.app, None), "{name}");
    }

    fn picker(&self, anchor: &str) -> Vec<MenuEntry> {
        assert_eq!(self.state.open_menu, OpenMenu::CanvasPicker);
        assert_eq!(self.state.canvas_picker.as_deref(), Some(anchor));
        pick_entries(&self.state, &self.app, anchor).unwrap()
    }

    fn choose(&mut self, anchor: &str, name: &str) {
        assert!(item_enabled(&self.picker(anchor), name), "{name}");
        self.state.close_menus();
        self.command(name);
    }

    fn asset_position(&self, path: &Path) -> usize {
        self.state.asset_index.iter().position(|asset| asset.path == path).unwrap()
    }

    fn asset_choice(&self, prefix: &str, path: &Path) -> String {
        format!("{prefix}{}@{}", self.asset_position(path), self.state.asset_index_revision)
    }

    fn event_row(&self, name: &str) -> String {
        let active = self.state.anim2d.active.as_ref().unwrap();
        format!("{name}@{}", self.state.anim2d.documents[&active.guid].revision)
    }

    fn choose_event(&mut self, name: &str) {
        let command = self.event_row(name);
        self.choose("Btn_Tl2dEventClusterBtn", &command);
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_labels().len(), log.redo_labels().len())
    }

    fn assert_scene_clean(&self) {
        assert_eq!(self.history(), (0, 0));
        assert!(!self.state.scene_dirty);
    }

    fn timeline_clip(&mut self, value: &AnimationClip2D) -> (PathBuf, Entity) {
        let relative = "assets/Timeline.anim2d.ron";
        let (path, guid) = self.asset(relative, value.to_ron().unwrap(), ImporterKind::Animation2DClip);
        self.state.refresh_assets();
        let owner = self.spawn_player(AnimationDriver2D::Timeline(ClipRef { guid, path: relative.into() }));
        self.state.focus_panel = FocusPanel::Timeline;
        assert_eq!(clip(&self.state), Some(value));
        (path, owner)
    }

    fn timeline_undo(&mut self, redo: bool) {
        let key_code = if redo { KeyCode::KeyY } else { KeyCode::KeyZ };
        assert!(key(key_code, true, &mut self.state, &mut self.app));
    }
}

fn menu_item<'a>(entries: &'a [MenuEntry], name: &str) -> Option<&'a MenuEntry> {
    entries.iter().find_map(|entry| match entry {
        MenuEntry::Item { id, .. } if id == name => Some(entry),
        MenuEntry::Submenu { children, .. } => menu_item(children, name),
        _ => None,
    })
}

fn item_enabled(entries: &[MenuEntry], name: &str) -> bool {
    matches!(menu_item(entries, name), Some(MenuEntry::Item { enabled: true, .. }))
}

fn sidecar(path: &Path) -> Vec<u8> {
    fs::read(AssetMeta::sidecar_path(path)).unwrap()
}

fn read_clip(path: &Path) -> AnimationClip2D {
    let (clip, diagnostics) = AnimationClip2D::from_ron(&fs::read_to_string(path).unwrap()).unwrap();
    assert!(diagnostics.is_empty());
    clip
}

#[test]
fn animation_project_create_writes_clip_and_legacy_timeline_without_binding() {
    let mut replay = Replay::new();
    let owner = replay.spawn_player(AnimationDriver2D::Unassigned);
    replay.state.focus_panel = FocusPanel::Project;
    let subfolder = replay.state.assets_root.join("Animations");
    fs::create_dir(&subfolder).unwrap();
    replay.state.current_dir = subfolder.clone();

    let entries = crate::context_menus::create_asset_entries(false);
    for name in ["AssetCreate_Timeline", "ProjCreate_Anim2dClip"] {
        assert!(item_enabled(&entries, name));
    }
    replay.command("AssetCreate_Timeline");
    let legacy = replay.state.selected_asset.clone().unwrap();
    assert_eq!(legacy, subfolder.join("NewTimeline.timeline.ron"));
    let timeline: SerializedTimelinePlayer = ron::from_str(&fs::read_to_string(&legacy).unwrap()).unwrap();
    assert_eq!((timeline.duration, timeline.looping, timeline.curve_mode), (4.0, true, CurveInterpMode::Smooth));
    assert!(timeline.translation_keys.is_empty() && timeline.rotation_keys.is_empty() && timeline.scale_keys.is_empty());
    let legacy_meta = crate::canvas_preview::asset_meta(&legacy).unwrap();
    assert!(!legacy_meta.guid.is_zero());

    replay.command("ProjCreate_Anim2dClip");
    let path = replay.state.selected_asset.clone().unwrap();
    assert_eq!(path, subfolder.join("NewAnimation2D.anim2d.ron"));
    assert_eq!(read_clip(&path), AnimationClip2D::default());
    let meta = crate::canvas_preview::asset_meta(&path).unwrap();
    assert_eq!(meta.importer, ImporterKind::Animation2DClip);
    assert!(!meta.guid.is_zero() && meta.guid != legacy_meta.guid);
    assert_eq!(replay.state.rename_asset_path.as_ref(), Some(&path));
    assert_eq!(replay.state.focus_panel, FocusPanel::Project);
    assert_eq!(replay.state.focused_input, crate::state::FocusedInput::ProjectRename);
    assert!(replay.app.world.get::<me_anim::TimelinePlayer>(owner).is_none());
    assert_eq!(replay.player(owner).driver, AnimationDriver2D::Unassigned);

    replay.state.is_playing = true;
    let count = fs::read_dir(&subfolder).unwrap().count();
    handle_unity_command("ProjCreate_Anim2dClip", &mut replay.state, &mut replay.app, None);
    assert_eq!(fs::read_dir(&subfolder).unwrap().count(), count);
    assert_eq!(replay.state.selected_asset.as_ref(), Some(&path));
    replay.assert_scene_clean();
}

#[test]
fn animation_driver_picker_cancel_assign_clear_and_undo_target_the_player() {
    let mut replay = Replay::new();
    let controller = ron::to_string(&AnimatorController::default_locomotion()).unwrap();
    let original_path = "assets/Original.controller.ron";
    let (_, original_guid) = replay.asset(original_path, &controller, ImporterKind::AnimatorController);
    let original = AnimationDriver2D::Animator(ControllerRef { guid: original_guid, path: original_path.into() });
    let new_path = "assets/Replacement.controller.ron";
    let (new_file, new_guid) = replay.asset(new_path, &controller, ImporterKind::AnimatorController);
    let first = "assets/a/Duplicate.anim2d.ron";
    let second = "assets/b/Duplicate.anim2d.ron";
    let clip_text = AnimationClip2D::default().to_ron().unwrap();
    let (first_file, first_guid) = replay.asset(first, &clip_text, ImporterKind::Animation2DClip);
    let (second_file, second_guid) = replay.asset(second, &clip_text, ImporterKind::Animation2DClip);
    assert_ne!(first_guid, second_guid);
    replay.state.refresh_assets();
    let owner = replay.spawn_player(original.clone());
    replay.state.focus_panel = FocusPanel::Inspector;

    replay.command("Seg_Anim2dDriver");
    replay.choose("Seg_Anim2dDriver", "Anim2dDriver_Clip");
    assert_eq!(replay.state.canvas_picker.as_deref(), Some("Slot_Anim2dClip"));
    replay.state.close_menus();
    assert_eq!(replay.player(owner).driver, original);
    replay.assert_scene_clean();

    replay.command("Seg_Anim2dDriver");
    replay.choose("Seg_Anim2dDriver", "Anim2dDriver_Controller");
    let choice = replay.asset_choice("Anim2dMotion_Slot_Anim2dController_", &new_file);
    replay.choose("Slot_Anim2dController", &choice);
    let replaced = AnimationDriver2D::Animator(ControllerRef { guid: new_guid, path: new_path.into() });
    assert_eq!(replay.player(owner).driver, replaced);

    for (path, asset, guid) in [(first, first_file, first_guid), (second, second_file, second_guid)] {
        replay.command("Seg_Anim2dDriver");
        replay.choose("Seg_Anim2dDriver", "Anim2dDriver_Clip");
        let choice = replay.asset_choice("Anim2dMotion_Slot_Anim2dClip_", &asset);
        let rows = replay.picker("Slot_Anim2dClip");
        assert!(matches!(menu_item(&rows, &choice), Some(MenuEntry::Item { label, .. }) if label == "Duplicate.anim2d.ron"));
        replay.choose("Slot_Anim2dClip", &choice);
        assert_eq!(replay.player(owner).driver, AnimationDriver2D::Timeline(ClipRef { guid, path: path.into() }));
    }
    assert_eq!(replay.history(), (3, 0));
    let last = replay.player(owner).driver.clone();
    replay.command("Slot_Anim2dClip");
    replay.choose("Slot_Anim2dClip", "Anim2dMotion_Slot_Anim2dClip_none");
    assert_eq!(replay.player(owner).driver, AnimationDriver2D::Unassigned);
    assert_eq!(replay.history(), (4, 0));
    replay.state.undo(&mut replay.app).unwrap();
    assert_eq!(replay.player(owner).driver, last);

    replay.command("Seg_Anim2dDriver");
    replay.choose("Seg_Anim2dDriver", "Anim2dDriver_None");
    assert_eq!(replay.player(owner).driver, AnimationDriver2D::Unassigned);
    replay.state.undo(&mut replay.app).unwrap();
    assert_eq!(replay.player(owner).driver, last);
    assert_eq!(replay.history(), (3, 1));
    assert!(replay.project.path().join(second).is_file());
    assert!(replay.project.path().join(new_path).is_file());
}

#[test]
fn animation_clip_picker_pages_preserve_driver_and_select_last_asset() {
    let mut replay = Replay::new();
    let text = AnimationClip2D::default().to_ron().unwrap();
    let mut assets = Vec::new();
    for index in 0..14 {
        let relative = format!("assets/Clip{index:02}.anim2d.ron");
        let (path, guid) = replay.asset(&relative, &text, ImporterKind::Animation2DClip);
        assets.push((relative, path, guid));
    }
    replay.state.refresh_assets();
    let owner = replay.spawn_player(AnimationDriver2D::Unassigned);
    replay.command("Slot_Anim2dClip");
    let first = replay.picker("Slot_Anim2dClip");
    assert_eq!(first.len(), 14);
    assert!(item_enabled(&first, "CanvasPickerNext"));
    assert!(menu_item(&first, "CanvasPickerPrevious").is_none());

    replay.choose("Slot_Anim2dClip", "CanvasPickerNext");
    assert_eq!(replay.state.canvas_picker_page, 1);
    let last = replay.picker("Slot_Anim2dClip");
    assert_eq!(last.len(), 3);
    assert!(menu_item(&last, "CanvasPickerNext").is_none());
    replay.choose("Slot_Anim2dClip", "CanvasPickerPrevious");
    assert_eq!(replay.state.canvas_picker_page, 0);
    assert_eq!(replay.player(owner).driver, AnimationDriver2D::Unassigned);
    replay.assert_scene_clean();

    replay.choose("Slot_Anim2dClip", "CanvasPickerNext");
    let (relative, path, guid) = assets.last().unwrap();
    let choice = replay.asset_choice("Anim2dMotion_Slot_Anim2dClip_", path);
    replay.choose("Slot_Anim2dClip", &choice);
    assert_eq!(replay.player(owner).driver, AnimationDriver2D::Timeline(ClipRef { guid: *guid, path: relative.clone() }));
    assert_eq!(replay.history(), (1, 0));
    replay.state.undo(&mut replay.app).unwrap();
    assert_eq!(replay.player(owner).driver, AnimationDriver2D::Unassigned);
}

#[test]
fn animation_invalid_motion_choice_does_not_clear_the_player() {
    let mut replay = Replay::new();
    let (clip_path, owner) = replay.timeline_clip(&AnimationClip2D::default());
    let controller = ron::to_string(&AnimatorController::default_locomotion()).unwrap();
    let (wrong_file, _) = replay.asset("assets/WrongKind.controller.ron", &controller, ImporterKind::AnimatorController);
    replay.state.refresh_assets();
    let wrong_index = replay.asset_position(&wrong_file);
    let old_driver = replay.player(owner).driver.clone();
    let clip_index = replay.asset_position(&clip_path);
    fs::remove_file(&clip_path).unwrap();
    for suffix in [(replay.state.asset_index.len() + 10).to_string(), "invalid".into(), wrong_index.to_string(), clip_index.to_string()] {
        replay.command("Slot_Anim2dClip");
        replay.state.close_menus();
        replay.command(&format!("Anim2dMotion_Slot_Anim2dClip_{suffix}@{}", replay.state.asset_index_revision));
        assert_eq!(replay.player(owner).driver, old_driver);
        replay.assert_scene_clean();
    }
}

fn marker(tick: u32, slot: u32, function: &str) -> AnimationEventMarker2D {
    AnimationEventMarker2D { tick, slot, function: function.into(), param: AnimationEventParam2D::Int(17) }
}

#[test]
fn animation_event_cluster_selects_orders_and_undoes_single_marker_edits() {
    let mut replay = Replay::new();
    let original = AnimationClip2D {
        events: vec![marker(5, 0, "earlier"), marker(15, 0, "first"), marker(15, 0, "second"),
            marker(15, 0, "third"), marker(20, 0, "later")],
        ..Default::default()
    };
    let (path, _) = replay.timeline_clip(&original);
    let original_sidecar = sidecar(&path);
    let original_file = fs::read(&path).unwrap();
    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    let rows = replay.picker("Btn_Tl2dEventClusterBtn");
    assert!(!item_enabled(&rows, &replay.event_row("Anim2dEventOrder_Up_1")));
    assert!(!item_enabled(&rows, &replay.event_row("Anim2dEventOrder_Down_3")));
    assert!(menu_item(&rows, &replay.event_row("Anim2dEventCluster_4")).is_none());

    replay.state.anim2d.event_drafts.insert("Input_Tl2dEventFunc", "invalid marker name".into());
    replay.state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(4) });
    replay.choose_event("Anim2dEventCluster_2");
    assert_eq!(replay.state.anim2d.cursor, 15);
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "second");
    assert!(replay.state.anim2d.event_drafts.is_empty() && replay.state.anim2d.selection.is_none());
    assert!(!replay.state.anim2d.dirty());

    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    replay.choose_event("Anim2dEventOrder_Up_2");
    let mut up = original.clone();
    up.events.swap(1, 2);
    assert_eq!(clip(&replay.state), Some(&up));
    assert_eq!(events::selected(&replay.state).unwrap().0, 1);
    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    replay.choose_event("Anim2dEventOrder_Down_1");
    assert_eq!(clip(&replay.state), Some(&original));
    assert_eq!(events::selected(&replay.state).unwrap().0, 2);

    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    replay.choose_event("Anim2dEventOrder_Delete_2");
    let mut deleted = original.clone();
    deleted.events.remove(2);
    assert_eq!(clip(&replay.state), Some(&deleted));
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "third");
    assert_eq!(fs::read(&path).unwrap(), original_file);
    replay.timeline_undo(false);
    assert_eq!(clip(&replay.state), Some(&original));
    replay.timeline_undo(true);
    assert_eq!(clip(&replay.state), Some(&deleted));
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path), deleted);
    assert_eq!(sidecar(&path), original_sidecar);
    replay.assert_scene_clean();
}

#[test]
fn animation_clip_save_preserves_filtered_external_track_and_local_draft() {
    let mut replay = Replay::new();
    let mut opacity = TrackProperty2D::SpriteOpacity.empty_kind();
    assert!(opacity.upsert_key(0, TrackValue2D::Opacity(0.5)));
    let authored = AnimationClip2D {
        tracks: vec![me_anim::anim2d::Track2D { slot: 0, kind: opacity }],
        ..Default::default()
    };
    let (path, _) = replay.timeline_clip(&authored);
    let original = fs::read(&path).unwrap();
    let original_sidecar = sidecar(&path);
    let reference = replay.state.anim2d.active.clone().unwrap();
    replay.state.anim2d.write_key(0, 15, TrackValue2D::Opacity(0.8));
    let draft = clip(&replay.state).unwrap().clone();
    assert!(replay.state.anim2d.dirty());

    let mut external = authored.clone();
    external.tracks.push(authored.tracks[0].clone());
    let external_text = ron::to_string(&external).unwrap();
    let (decoded, diagnostics) = AnimationClip2D::from_ron(&external_text).unwrap();
    assert_eq!(decoded, authored);
    assert_eq!(diagnostics.len(), 1);
    fs::write(&path, &external_text).unwrap();

    replay.command("Btn_Tl2dSave");
    assert_eq!(fs::read(&path).unwrap(), external_text.as_bytes());
    assert_eq!(replay.state.status_message, "Animation Clip changed on disk while open");

    load_clip(&mut replay.state, &reference).unwrap();
    assert!(key(KeyCode::KeyS, true, &mut replay.state, &mut replay.app));
    assert_eq!(fs::read(&path).unwrap(), external_text.as_bytes());
    assert_eq!(replay.state.status_message, "Animation Clip changed on disk while open");
    assert_eq!(clip(&replay.state), Some(&draft));
    assert!(replay.state.anim2d.dirty());
    assert_eq!(sidecar(&path), original_sidecar);

    fs::write(&path, original).unwrap();
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path), draft);
    assert!(!replay.state.anim2d.dirty());
    replay.state.anim2d.write_key(0, 20, TrackValue2D::Opacity(0.6));
    let next_draft = clip(&replay.state).unwrap().clone();
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path), next_draft);
    assert!(!replay.state.anim2d.dirty());
    assert_eq!(sidecar(&path), original_sidecar);
    replay.assert_scene_clean();
}

#[test]
fn animation_clip_can_save_acknowledged_event_cleanup_after_clean_reload() {
    let mut replay = Replay::new();
    let authored = AnimationClip2D::default();
    let (path, _) = replay.timeline_clip(&authored);
    let reference = replay.state.anim2d.active.clone().unwrap();
    let original_sidecar = sidecar(&path);
    let mut external = authored.clone();
    external.events.push(marker(authored.duration_ticks + 1, 0, "outside"));
    let external_text = ron::to_string(&external).unwrap();
    fs::write(&path, &external_text).unwrap();
    load_clip(&mut replay.state, &reference).unwrap();
    assert_eq!(clip(&replay.state), Some(&authored));
    let warning = events::load_notice(&replay.state).unwrap();
    assert!(warning.summary.contains("1 event(s) skipped"));
    let action = warning.action();

    replay.command("Btn_Tl2dSave");
    assert_eq!(fs::read(&path).unwrap(), external_text.as_bytes());
    replay.command(&action);
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path), authored);
    assert!(events::load_notice(&replay.state).is_none());
    assert_eq!(sidecar(&path), original_sidecar);
    replay.assert_scene_clean();
}

#[test]
fn animation_clip_new_safe_duration_cancels_earlier_clamp_confirmation() {
    use crate::{controls::EditorInputController, keyboard::EditorKeyInput};

    let mut replay = Replay::new();
    let mut opacity = TrackProperty2D::SpriteOpacity.empty_kind();
    assert!(opacity.upsert_key(45, TrackValue2D::Opacity(0.5)));
    let authored = AnimationClip2D {
        duration_ticks: 60,
        tracks: vec![me_anim::anim2d::Track2D { slot: 0, kind: opacity }],
        events: vec![marker(40, 0, "late")],
        ..Default::default()
    };
    let (path, _) = replay.timeline_clip(&authored);
    let mut input = EditorInputController::default();
    let mut commit_duration = |replay: &mut Replay, duration: &str| {
        replay.command("Input_Tl2dDurationTicks");
        replay.state.numeric_draft = duration.into();
        input.route_key(
            EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: false, text: None },
            &mut replay.state,
            &mut replay.app,
            None,
        );
    };

    commit_duration(&mut replay, "20");
    assert_eq!(replay.state.anim2d.pending_duration, Some(20));
    assert_eq!(clip(&replay.state), Some(&authored));
    commit_duration(&mut replay, "55");
    assert_eq!(replay.state.anim2d.pending_duration, None);
    replay.command("Btn_Tl2dClampDuration");
    let safe_duration = AnimationClip2D { duration_ticks: 55, ..authored.clone() };
    assert_eq!(clip(&replay.state), Some(&safe_duration));

    commit_duration(&mut replay, "15");
    assert_eq!(replay.state.anim2d.pending_duration, Some(15));
    replay.command("Btn_Tl2dClampDuration");
    let clamped = clip(&replay.state).unwrap();
    assert_eq!(clamped.duration_ticks, 15);
    assert_eq!(clamped.tracks[0].kind.key_ticks(), [15]);
    assert_eq!(clamped.events[0].tick, 15);
    replay.timeline_undo(false);
    assert_eq!(clip(&replay.state), Some(&safe_duration));
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path), safe_duration);
    replay.assert_scene_clean();
}

#[test]
fn animation_stale_event_cluster_action_preserves_other_markers() {
    let mut replay = Replay::new();
    let original = AnimationClip2D {
        events: vec![marker(15, 0, "first"), marker(15, 0, "second"), marker(20, 0, "later")],
        ..Default::default()
    };
    replay.timeline_clip(&original);
    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    replay.state.close_menus();
    replay.command(&replay.event_row("Anim2dEventOrder_Delete_9"));
    replay.command(&replay.event_row("Anim2dEventOrder_Delete_2"));
    assert_eq!(clip(&replay.state), Some(&original));
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "first");
    assert!(!replay.state.anim2d.dirty());
    replay.assert_scene_clean();
}

#[test]
fn animation_event_menus_choose_script_slot_type_and_binding_draft() {
    use me_script::{ScriptComponents, ScriptSlot};

    let mut replay = Replay::new();
    replay.write("assets/first.js", "export default { fire() {}, onUpdate() {} };");
    replay.write("assets/second.js", "export default { fire() {}, other() {} };");
    let authored = AnimationClip2D { events: vec![marker(15, 0, "initial"), marker(20, 4, "other")], ..Default::default() };
    let (path, owner) = replay.timeline_clip(&authored);
    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    replay.state.close_menus();

    replay.command("Btn_Tl2dPickEventFunc");
    let no_methods = replay.picker("Btn_Tl2dPickEventFunc");
    assert!(matches!(menu_item(&no_methods, "Anim2dEventNoMethods"), Some(MenuEntry::Item { enabled: false, .. })));
    replay.state.close_menus();
    let slot = |slot_id, script_path: &str| ScriptSlot { slot_id, script_path: script_path.into(), enabled: true, ..Default::default() };
    replay.app.world.entity_mut(owner).insert(ScriptComponents::from_slots(vec![
        slot(7, "assets/first.js"), slot(2, "assets/second.js"),
    ], 8));
    replay.command("Btn_Tl2dPickEventFunc");
    let methods = replay.picker("Btn_Tl2dPickEventFunc");
    let fire = "Anim2dEventFunction_fire";
    assert!(matches!(menu_item(&methods, fire), Some(MenuEntry::Item { shortcut, .. }) if shortcut == "Script slots 7 → 2"));
    assert!(menu_item(&methods, "Anim2dEventFunction_onUpdate").is_none());
    replay.choose("Btn_Tl2dPickEventFunc", fire);

    replay.command("Pick_Tl2dEventParamKind");
    replay.choose("Pick_Tl2dEventParamKind", "Anim2dEventParam_Int");
    assert_eq!(events::selected(&replay.state).unwrap().1.param, AnimationEventParam2D::Int(17));
    replay.command("Pick_Tl2dEventParamKind");
    replay.choose("Pick_Tl2dEventParamKind", "Anim2dEventParam_Float");
    assert_eq!(events::selected(&replay.state).unwrap().1.param, AnimationEventParam2D::Float(0.0));

    replay.command("Pick_Tl2dEventSlot");
    let rows = replay.picker("Pick_Tl2dEventSlot");
    assert!(matches!(menu_item(&rows, "Anim2dEventSlot_4"), Some(MenuEntry::Item { label, .. }) if label == "4: Unbound"));
    replay.choose("Pick_Tl2dEventSlot", "Anim2dEventSlot_4");
    let current = events::selected(&replay.state).unwrap().1;
    assert_eq!(current.slot, 4);
    assert!(event_receivers::status(&replay.state, &replay.app, current).is_some_and(|status| status.message.contains("Unbound")));

    replay.command("Pick_Tl2dEventSlot");
    replay.choose("Pick_Tl2dEventSlot", "Anim2dEventNewSlot");
    assert_eq!(replay.state.script_ui.event_binding_slot, Some(1));
    replay.state.close_menus();
    let current = events::selected(&replay.state).unwrap().1;
    assert_eq!((current.slot, current.function.as_str()), (1, "fire"));
    assert!(replay.player(owner).bindings().is_empty());
    let mut expected = authored.clone();
    expected.events[0] = current.clone();
    assert_eq!(read_clip(&path), authored);
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path), expected);
    replay.assert_scene_clean();
}

fn controller_asset(replay: &mut Replay, controller: &AnimatorController) -> (PathBuf, Entity) {
    let relative = "assets/Animator.controller.ron";
    let (path, guid) = replay.asset(relative, ron::to_string(controller).unwrap(), ImporterKind::AnimatorController);
    replay.state.refresh_assets();
    let owner = replay.spawn_player(AnimationDriver2D::Animator(ControllerRef { guid, path: relative.into() }));
    replay.state.focus_panel = FocusPanel::Animator;
    (path, owner)
}

#[test]
fn animator_context_default_delete_and_reset_are_undoable_with_asset_save() {
    use crate::tool_state::AnimatorSelection;

    let mut replay = Replay::new();
    let mut initial = AnimatorController::default_locomotion();
    initial.states[1].position = [900.0, 720.0];
    let (path, owner) = controller_asset(&mut replay, &initial);
    let meta_bytes = sidecar(&path);
    let before = fs::read(&path).unwrap();

    replay.command("AnimState_1");
    let entries = crate::context_menus::build_animator_context_menu(&replay.state);
    assert!(item_enabled(&entries, "AnimSetDefaultBtn"));
    assert!(item_enabled(&entries, "AnimDelStateBtn"));
    replay.state.tools.anim_pan = [-700.0, -580.0];
    replay.command("AnimResetViewBtn");
    assert_eq!(replay.state.tools.anim_pan, [16.0, 14.0]);
    assert_eq!(replay.state.tools.anim_selected, AnimatorSelection::State(1));
    assert_eq!(animator::controller_history_lengths(&replay.state), Some((0, 0)));

    let new_default = initial.states[1].name.clone();
    replay.command("AnimSetDefaultBtn");
    let controller = animator::controller(&replay.state, &replay.app).unwrap();
    assert_eq!((&controller.default_state, &controller.current_state), (&new_default, &new_default));
    assert_eq!(animator::controller_history_lengths(&replay.state), Some((1, 0)));

    replay.state.is_playing = true;
    replay.command("AnimDelStateBtn");
    assert_eq!(animator::controller(&replay.state, &replay.app).unwrap().states, initial.states);
    replay.state.is_playing = false;
    replay.command("AnimDelStateBtn");
    let controller = animator::controller(&replay.state, &replay.app).unwrap();
    assert_eq!(controller.states.len(), initial.states.len() - 1);
    assert!(!controller.states.iter().any(|state| state.name == new_default));
    assert!(!controller.transitions.iter().any(|edge| edge.from_state == new_default || edge.to_state == new_default));
    assert_eq!(controller.default_state, initial.default_state);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(animator::key(KeyCode::KeyZ, true, &mut replay.state, &mut replay.app));
    let restored = animator::controller(&replay.state, &replay.app).unwrap();
    assert_eq!(restored.states, initial.states);
    assert_eq!(restored.transitions, initial.transitions);
    assert_eq!(restored.default_state, new_default);
    replay.command("AnimSaveAssetBtn");

    let loaded: AnimatorController = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(loaded.default_state, new_default);
    assert_eq!(loaded.states, initial.states);
    assert_eq!(loaded.transitions, initial.transitions);
    assert_eq!(sidecar(&path), meta_bytes);
    assert!(matches!(replay.player(owner).driver, AnimationDriver2D::Animator(_)));
    replay.assert_scene_clean();
}

#[test]
fn animator_empty_pose_only_clears_the_selected_state_motion() {
    let mut replay = Replay::new();
    let relative = "assets/Motion.anim2d.ron";
    let (clip_path, guid) = replay.asset(relative, AnimationClip2D::default().to_ron().unwrap(), ImporterKind::Animation2DClip);
    let motion = ClipRef { guid, path: relative.into() };
    let mut initial = AnimatorController::default_locomotion();
    initial.states[0].motion_2d = Some(motion.clone());
    initial.states[1].motion_2d = Some(motion.clone());
    let (controller_path, owner) = controller_asset(&mut replay, &initial);
    let before = fs::read(&controller_path).unwrap();
    let old_driver = replay.player(owner).driver.clone();

    replay.command("AnimState_1");
    replay.command("Slot_AnimStateMotion2D");
    let entries = replay.picker("Slot_AnimStateMotion2D");
    let empty = "Anim2dMotion_Slot_AnimStateMotion2D_none";
    assert!(matches!(menu_item(&entries, empty), Some(MenuEntry::Item { label, .. }) if label == "Empty Pose"));
    replay.choose("Slot_AnimStateMotion2D", empty);
    let controller = animator::controller(&replay.state, &replay.app).unwrap();
    assert_eq!(controller.states[0].motion_2d, Some(motion.clone()));
    assert_eq!(controller.states[1].motion_2d, None);
    assert_eq!(replay.player(owner).driver, old_driver);
    assert_eq!(fs::read(&controller_path).unwrap(), before);
    assert!(animator::key(KeyCode::KeyZ, true, &mut replay.state, &mut replay.app));
    assert_eq!(animator::controller(&replay.state, &replay.app).unwrap().states[1].motion_2d, Some(motion));
    assert!(clip_path.is_file());
    replay.assert_scene_clean();
}

fn current_graph(replay: &Replay) -> &me_anim::controller::SubStateMachine2D {
    animator::controller(&replay.state, &replay.app).unwrap().sub_state_machine_2d.as_ref().unwrap()
}

#[test]
fn animator_subgraphs_create_unique_groups_and_preview_default_leaf_deletion() {
    use crate::animator_sub_state_machine::Selection;
    use me_anim::controller::{GraphEntry2D, GraphScope2D};

    let mut replay = Replay::new();
    let (path, _) = controller_asset(&mut replay, &AnimatorController::default_locomotion());
    let original_bytes = fs::read(&path).unwrap();
    let original_meta = sidecar(&path);
    let create = "AnimSSMCreate";
    assert!(item_enabled(&crate::context_menus::build_animator_context_menu(&replay.state), create));
    replay.command(create);
    let first = current_graph(&replay).groups[0].id;
    assert_eq!(replay.state.animator2d.graph.selection, Some(Selection::Node(GraphEntry2D::GroupEntry(first))));
    replay.command(create);
    let second = current_graph(&replay).groups[1].id;
    assert!(second > first);
    assert_eq!(current_graph(&replay).groups.iter().map(|group| group.name.as_str()).collect::<Vec<_>>(),
        ["Sub State Machine 1", "Sub State Machine 2"]);
    assert_eq!(replay.state.animator2d.graph.selection, Some(Selection::Node(GraphEntry2D::GroupEntry(second))));
    assert!(animator::key(KeyCode::KeyZ, true, &mut replay.state, &mut replay.app));
    assert_eq!(current_graph(&replay).groups.len(), 1);

    replay.command(create);
    let group = current_graph(&replay).groups[1].id;
    assert!(group > second);
    replay.command(&format!("AnimSSMOpen_{group}"));
    assert_eq!(replay.state.animator2d.graph.group, Some(group));
    assert!(menu_item(&crate::context_menus::build_animator_context_menu(&replay.state), create).is_none());

    replay.command("AnimAddStateBtn");
    replay.command("AnimAddStateBtn");
    let leaves: Vec<_> = current_graph(&replay).leaves.iter().filter(|leaf| leaf.scope == GraphScope2D::Group(group))
        .map(|leaf| leaf.id).collect();
    assert_eq!(leaves.len(), 2);
    assert_eq!(current_graph(&replay).groups[1].default_leaf, Some(leaves[0]));
    replay.command("AnimSetDefaultBtn");
    assert_eq!(current_graph(&replay).groups[1].default_leaf, Some(leaves[1]));
    let graph = current_graph(&replay).clone();
    let history = animator::controller_history_lengths(&replay.state);

    replay.command("AnimDelStateBtn");
    assert!(replay.state.animator2d.graph.has_preview());
    assert_eq!(current_graph(&replay), &graph);
    assert_eq!(animator::controller_history_lengths(&replay.state), history);
    replay.command("AnimSSMCancel");
    assert!(!replay.state.animator2d.graph.has_preview());
    assert_eq!(current_graph(&replay), &graph);
    replay.command("AnimDelStateBtn");
    replay.command("AnimSSMConfirm");
    assert_eq!(current_graph(&replay).groups[1].default_leaf, Some(leaves[0]));
    assert!(!current_graph(&replay).leaves.iter().any(|leaf| leaf.id == leaves[1]));
    assert_eq!(fs::read(&path).unwrap(), original_bytes);

    assert!(animator::key(KeyCode::KeyZ, true, &mut replay.state, &mut replay.app));
    assert_eq!(current_graph(&replay), &graph);
    replay.command("AnimSaveAssetBtn");
    let loaded: AnimatorController = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(loaded.sub_state_machine_2d.as_ref(), Some(&graph));
    assert_eq!(sidecar(&path), original_meta);
    replay.assert_scene_clean();
}

#[test]
fn animation_window_menu_shortcuts_and_dock_add_reopen_without_scene_changes() {
    use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
    use me_ui::{DockNode, DockTab, SplitAxis};
    use winit::keyboard::ModifiersState;

    for (tab, open, add, key_code, normal_group, other_group) in [
        ("timeline", "Win_Timeline", "DockAdd_timeline", KeyCode::Digit6, "r1", "r0"),
        ("animator", "Win_Animator", "DockAdd_animator", KeyCode::Digit9, "r0", "r1"),
    ] {
        let mut replay = Replay::new();
        let owner = if tab == "timeline" {
            replay.timeline_clip(&AnimationClip2D::default()).1
        } else {
            controller_asset(&mut replay, &AnimatorController::default_locomotion()).1
        };
        let driver = replay.player(owner).driver.clone();
        let timeline = replay.state.anim2d.active.clone();
        let graph = replay.state.animator2d.active.clone();
        replay.state.dock.main = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.5,
            first: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", false)], active: 0 }),
            second: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("project", "Project", true)], active: 0 }),
        };
        assert!(!replay.state.dock.is_tab_present(tab));
        replay.command(open);
        assert!(replay.state.dock.is_tab_active(tab));
        assert_eq!(replay.state.dock.get_tab(normal_group, 1).unwrap().id, tab);
        replay.command(&format!("DockClose_{normal_group}_1"));
        assert!(!replay.state.dock.is_tab_present(tab));

        let mut input = EditorInputController::default();
        input.modifiers = ModifiersState::CONTROL;
        for pressed in [true, false] {
            input.route_key(EditorKeyInput { code: Some(key_code), pressed, repeat: false, text: None },
                &mut replay.state, &mut replay.app, None);
        }
        assert!(replay.state.dock.is_tab_active(tab));
        assert_eq!(replay.state.dock.get_tab(normal_group, 1).unwrap().id, tab);
        replay.command(&format!("DockClose_{normal_group}_1"));

        replay.command(&format!("DockMenu_{other_group}_0"));
        assert!(item_enabled(&crate::context_menus::build_dock_tab_context_menu(&replay.state), add));
        replay.state.close_menus();
        replay.command(add);
        assert!(replay.state.dock.is_tab_active(tab));
        assert_eq!(replay.state.dock.get_tab(other_group, 1).unwrap().id, tab);

        replay.state.dock.activate_tab(other_group, 0);
        replay.command(&format!("DockMenu_{normal_group}_0"));
        replay.state.close_menus();
        replay.command(add);
        assert!(replay.state.dock.is_tab_active(tab));
        assert_eq!(replay.state.dock.get_tab(other_group, 1).unwrap().id, tab);
        assert!(replay.state.dock.get_tab(normal_group, 1).is_none());
        assert_eq!(replay.state.dock.total_main_tabs(), 3);
        assert_eq!(replay.state.anim2d.active, timeline);
        assert_eq!(replay.state.animator2d.active, graph);
        assert_eq!(replay.player(owner).driver, driver);
        replay.assert_scene_clean();
    }
}

#[test]
fn timeline_sprite_source_changes_wait_for_slice_choice_before_writing_keys() {
    use me_anim::anim2d::SpriteFrameRef;
    use me_asset::{SpriteMode, SpriteSlice};

    let mut replay = Replay::new();
    let relative = "assets/FrameSheet.png";
    let texels = include_bytes!("../../../../assets/sprite-canvas-animation/Textures/AnimationFrames.png");
    let (source, guid) = replay.asset(relative, texels, ImporterKind::Sprite);
    let mut meta = crate::canvas_preview::asset_meta(&source).unwrap();
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 8;
    meta.sprite.slices = vec![SpriteSlice { id: 7, name: "Frame".into(), rect_px: [0, 0, 1, 1], pivot: None, border: None }];
    meta.write(&source).unwrap();

    let (clip_file, _) = replay.timeline_clip(&AnimationClip2D::default());
    let property = PROPERTIES.iter().position(|property| *property == TrackProperty2D::SpriteFrame).unwrap();
    let anchor = "Btn_Tl2dSlotTrack_0";
    let add = format!("Anim2dAddTrack_0_{property}");
    replay.command(anchor);
    replay.choose(anchor, &add);
    replay.command(anchor);
    let choices = replay.picker(anchor);
    assert!(matches!(menu_item(&choices, &add), Some(MenuEntry::Item { enabled: false, .. })));
    replay.state.close_menus();
    replay.command(&add);
    assert_eq!(clip(&replay.state).unwrap().tracks.len(), 1);
    assert!(clip(&replay.state).unwrap().tracks[0].kind.key_ticks().is_empty());

    replay.state.anim2d.seek(12);
    replay.command("Btn_Tl2dAddKey");
    assert_eq!(replay.state.anim2d.selected_key(), Some((0, 12)));
    replay.state.anim2d.slice_filter = "previous".into();
    replay.state.anim2d.slice_page = 3;
    replay.command("Tl2dSourcePick");
    let stale = replay.asset_choice("Anim2dSpriteSource_", &source);
    assert!(item_enabled(&replay.picker("Tl2dSourcePick"), &stale));
    let (replacement, _) = replay.asset("assets/BeforeFrameSheet.png", texels, ImporterKind::Sprite);
    replay.state.refresh_assets();
    assert_ne!(replay.asset_position(&source), replay.asset_position(&replacement));
    assert!(item_enabled(&replay.picker("Tl2dSourcePick"), &replay.asset_choice("Anim2dSpriteSource_", &replacement)));
    replay.state.close_menus();
    replay.command(&stale);
    assert_eq!(replay.state.anim2d.slice_source, None);
    assert_eq!(replay.state.anim2d.slice_filter, "previous");
    assert_eq!(replay.state.anim2d.slice_page, 3);

    replay.command("Tl2dSourcePick");
    let source_choice = replay.asset_choice("Anim2dSpriteSource_", &source);
    replay.choose("Tl2dSourcePick", &source_choice);
    assert_eq!(replay.state.anim2d.slice_source, Some(guid));
    assert!(replay.state.anim2d.slice_filter.is_empty());
    assert_eq!(replay.state.anim2d.slice_page, 0);
    assert!(clip(&replay.state).unwrap().tracks[0].kind.key_ticks().is_empty());

    replay.command("Tl2dPickSlice_7");
    let value = TrackValue2D::SpriteFrame(SpriteFrameRef { sprite_guid: guid, sprite_path: relative.into(), sprite_slice_id: 7 });
    assert_eq!(clip(&replay.state).unwrap().tracks[0].kind.sample_at_tick(12.0), Some(value));
    assert!(replay.state.anim2d.slice_picker_anchor.is_none());
    assert_eq!(read_clip(&clip_file), AnimationClip2D::default());
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&clip_file).tracks[0].kind.key_ticks(), [12]);
    replay.timeline_undo(false);
    assert!(clip(&replay.state).unwrap().tracks[0].kind.key_ticks().is_empty());
    replay.assert_scene_clean();
}

#[test]
fn timeline_bone_more_pages_seed_joint_pose_and_rebind_without_retiming_keys() {
    use me_anim::anim2d::Track2D;
    use me_asset::{Joint2DDef, JointPose2D, SpriteRig2DAsset};
    use me_render::{SpriteRenderer, SpriteSkin2D, sprite_skin::SpriteRigAssets2D};

    let mut replay = Replay::new();
    let mut rig = SpriteRig2DAsset::default();
    for id in 3..=17 {
        rig.skeleton.joints.push(Joint2DDef {
            id,
            name: format!("Joint {id}"),
            parent_id: Some(1),
            bind_pose: JointPose2D { translation: [id as f32, 2.0], ..Default::default() },
        });
    }
    rig.skeleton.next_joint_id = 18;
    let rig_path = "assets/Rig.spriterig.ron";
    let (_, rig_guid) = replay.asset(rig_path, ron::to_string(&rig).unwrap(), ImporterKind::SpriteRig2D);
    let old_pose = JointPose2D { rotation_deg: 30.0, ..Default::default() };
    let mut missing = TrackProperty2D::BonePose2D(99).empty_kind();
    missing.upsert_key(5, TrackValue2D::BonePose2D(old_pose));
    let initial = AnimationClip2D { tracks: vec![Track2D { slot: 0, kind: missing }], ..Default::default() };
    let (clip_file, owner) = replay.timeline_clip(&initial);
    replay.app.world.entity_mut(owner).insert((
        SpriteSkin2D { rig_guid: Some(rig_guid), rig_path: rig_path.into(), ..Default::default() },
        SpriteRenderer::default(),
    ));
    SpriteRigAssets2D::sync(&mut replay.app.world, &replay.state.project_root);

    replay.command("Btn_Tl2dSlotTrack_0");
    replay.choose("Btn_Tl2dSlotTrack_0", "Tl2dBoneMore_0");
    let first = replay.picker("Tl2dBoneMore_0");
    assert!(item_enabled(&first, "Tl2dAddBone_0_1"));
    assert!(menu_item(&first, "Tl2dAddBone_0_17").is_none());
    replay.choose("Tl2dBoneMore_0", "CanvasPickerNext");
    let second = replay.picker("Tl2dBoneMore_0");
    assert!(item_enabled(&second, "Tl2dAddBone_0_17"));
    assert!(menu_item(&second, "CanvasPickerNext").is_none());
    replay.choose("Tl2dBoneMore_0", "CanvasPickerPrevious");
    assert!(item_enabled(&replay.picker("Tl2dBoneMore_0"), "Tl2dAddBone_0_1"));
    replay.choose("Tl2dBoneMore_0", "CanvasPickerNext");
    replay.choose("Tl2dBoneMore_0", "Tl2dAddBone_0_17");

    let value = clip(&replay.state).unwrap();
    assert_eq!(value.tracks.len(), 2);
    assert_eq!(value.tracks[1].kind.property(), TrackProperty2D::BonePose2D(17));
    assert_eq!(value.tracks[1].kind.key_ticks(), [0]);
    assert_eq!(value.tracks[1].kind.sample_at_tick(0.0), Some(TrackValue2D::BonePose2D(rig.skeleton.joints[16].bind_pose)));

    let rebind = "Btn_Tl2dRebindJoint_0_99";
    replay.command(rebind);
    replay.choose(rebind, "CanvasPickerNext");
    let rebind_rows = replay.picker(rebind);
    assert!(matches!(menu_item(&rebind_rows, "Tl2dRebindJoint_0_99_17"), Some(MenuEntry::Item { enabled: false, .. })));
    replay.choose(rebind, "Tl2dRebindJoint_0_99_16");
    let value = clip(&replay.state).unwrap();
    assert_eq!(value.tracks[0].kind.property(), TrackProperty2D::BonePose2D(16));
    assert_eq!(value.tracks[0].kind.key_ticks(), [5]);
    assert_eq!(value.tracks[0].kind.sample_at_tick(5.0), Some(TrackValue2D::BonePose2D(old_pose)));
    replay.timeline_undo(false);
    assert_eq!(clip(&replay.state).unwrap().tracks[0], initial.tracks[0]);
    replay.timeline_undo(true);
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&clip_file).tracks[0].kind.property(), TrackProperty2D::BonePose2D(16));
    replay.assert_scene_clean();
}


#[test]
fn animation_reused_asset_index_rejects_choice_from_before_refresh() {
    let mut replay = Replay::new();
    let value = AnimationClip2D::default();
    let text = value.to_ron().unwrap();
    let (removed, _) = replay.asset("assets/First.anim2d.ron", &text, ImporterKind::Animation2DClip);
    let path = "assets/Replacement.anim2d.ron";
    let (replacement, guid) = replay.asset(path, &text, ImporterKind::Animation2DClip);
    let (_, owner) = replay.timeline_clip(&value);
    let original = replay.player(owner).driver.clone();
    let anchor = "Slot_Anim2dClip";
    let prefix = "Anim2dMotion_Slot_Anim2dClip_";
    replay.command(anchor);
    let old_index = replay.asset_position(&removed);
    let stale = replay.asset_choice(prefix, &removed);
    assert!(item_enabled(&replay.picker(anchor), &stale));

    fs::remove_file(AssetMeta::sidecar_path(&removed)).unwrap();
    fs::remove_file(&removed).unwrap();
    replay.state.refresh_assets();
    assert_eq!(replay.asset_position(&replacement), old_index);
    let fresh = replay.asset_choice(prefix, &replacement);
    assert_ne!(fresh, stale);
    assert!(item_enabled(&replay.picker(anchor), &fresh));
    replay.state.close_menus();

    replay.command(&stale);
    assert_eq!(replay.player(owner).driver, original);
    replay.assert_scene_clean();
    replay.command(anchor);
    replay.choose(anchor, &fresh);
    assert_eq!(replay.player(owner).driver, AnimationDriver2D::Timeline(ClipRef { guid, path: path.into() }));
    assert_eq!(replay.history(), (1, 0));
    replay.state.undo(&mut replay.app).unwrap();
    assert_eq!(replay.player(owner).driver, original);
}

#[test]
fn animation_same_tick_reorder_invalidates_old_event_menu_targets() {
    let mut replay = Replay::new();
    let initial = AnimationClip2D {
        events: vec![marker(15, 0, "first"), marker(15, 0, "second"), marker(15, 0, "third")],
        ..Default::default()
    };
    let (file, _) = replay.timeline_clip(&initial);
    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    let stale_select = replay.event_row("Anim2dEventCluster_1");
    let stale_delete = replay.event_row("Anim2dEventOrder_Delete_1");
    let original_menu = replay.picker("Btn_Tl2dEventClusterBtn");
    assert!(item_enabled(&original_menu, &stale_select));
    assert!(item_enabled(&original_menu, &stale_delete));
    replay.choose_event("Anim2dEventOrder_Up_1");

    let mut reordered = initial.clone();
    reordered.events.swap(0, 1);
    assert_eq!(clip(&replay.state), Some(&reordered));
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "second");
    replay.command(&stale_select);
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "second");
    replay.command(&stale_delete);
    assert_eq!(clip(&replay.state), Some(&reordered));

    assert!(events::right_click("Tl2dEventMarker_15", &mut replay.state));
    replay.choose_event("Anim2dEventOrder_Delete_1");
    let mut deleted = reordered.clone();
    deleted.events.remove(1);
    assert_eq!(clip(&replay.state), Some(&deleted));
    replay.timeline_undo(false);
    assert_eq!(clip(&replay.state), Some(&reordered));
    assert_eq!(read_clip(&file), initial);
    replay.assert_scene_clean();
}
