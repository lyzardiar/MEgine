//! Targeted UI-tree and transaction regressions with no window or renderer.

use super::{script, script_actions as actions, script_assets as assets};
use crate::{console_panel, controls_ctx, state::{EditorState, FocusPanel}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_script::{ScriptComponents, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

#[cfg(test)]
#[path = "script_terminal_picker.rs"]
mod script_terminal_picker;
#[path = "inspector_script_data_tests.rs"]
mod typed_data;
#[path = "inspector_script_component_tests.rs"]
mod typed_component;
#[path = "inspector_script_list_tests.rs"]
mod lists;
#[path = "inspector_script_shared_tests.rs"]
mod shared_fields;
#[path = "inspector_script_checks/field_metadata.rs"]
mod field_metadata;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/script-inspector-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        Self(root.canonicalize().unwrap())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn scene(fixture: &Fixture, app: &mut App) -> (EditorState, Entity) {
    let file = fixture.0.join("assets/Behaviour.mjs");
    std::fs::write(&file, r#"export default {fields: {
        enabled: {type:"bool"}, count: {type:"i32"}, speed: {type:"f32"},
        bounds: {type:"vec2"}, offset: {type:"vec3"}, tint: {type:"color"},
        label: {type:"string"}, target: {type:"entity"}, asset: {type:"asset"}
    }};"#).unwrap();
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let entity = app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_scene::SceneName("Script owner".into()), ScriptComponents::from_slots(vec![
        ScriptSlot {
            slot_id: 1,
            script_path: "assets/Behaviour.mjs".into(),
            fields: vec![
                ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::F32(1.0) },
                ScriptFieldEntry { name: "label".into(), value: ScriptFieldValue::I32(12) },
                ScriptFieldEntry { name: "formerName".into(), value: ScriptFieldValue::Bool(true) },
            ],
            ..Default::default()
        },
        ScriptSlot { slot_id: 2, script_path: "assets/long_missing_behaviour_name_for_wrapping.mjs".into(), ..Default::default() },
    ], 3))).id();
    state.selected = Some(entity);
    state.focus_panel = FocusPanel::Inspector;
    (state, entity)
}

fn rect(tree: &UiTree, name: &str) -> UiRect { find_rect(tree, name).unwrap_or_else(|| panic!("Missing node {name}")) }

#[test]
fn error_pause_releases_game_edges_and_freezes_particles_for_logs_and_exceptions() {
    use crate::game_input::GameInputState;
    use me_platform::KeyCode;
    use me_vfx::{ParticlePause2D, ParticleSystem2D, get_particle_state_2d};

    let fixture = Fixture::new();
    let path = "assets/ErrorPause.mjs";
    std::fs::write(fixture.0.join(path), r#"export default {
        onUpdate(ctx) {
            if (!this.logged) {
                this.logged = true;
                ctx.log.error("reported by script");
            } else {
                throw Error("thrown by script");
            }
        }
    };"#).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let emitter = app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY,
        me_scene::SceneName("Error pause".into()), ParticleSystem2D::default(),
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: path.into(), ..Default::default() }], 2))).id();
    state.enter_play_mode(&mut app);
    assert!(state.is_playing && !state.is_paused);
    state.log("ERR", "pause disabled");
    assert!(!state.is_paused);
    state.console_error_pause = true;
    state.console_search = "does not match".into();
    state.console_show_err = false;
    state.log("WARN", "not an error");
    assert!(!state.is_paused);
    let dt = app.world.resource::<me_app::Time>().fixed_dt;
    for message in ["reported by script", "thrown by script", "editor error"] {
        state.focus_panel = FocusPanel::Game;
        state.game_input.captured = true;
        state.game_input.platform.set_key(KeyCode::W, true);
        state.game_input.key_presses.push(KeyCode::W);
        state.game_input.canvas_tab_shift = Some(true);
        app.world.resource_mut::<GameInputState>().0.set_key(KeyCode::W, true);
        state.play_clock = Some(std::time::Instant::now());
        if message == "editor error" { state.log("ERR", message); }
        else { app.tick(dt); }
        super::script_ui::consume_diagnostics(&mut state, &mut app);
        assert!(state.console_logs.iter().any(|entry| entry.level == "ERR" && entry.message.contains(message)), "{message}");
        assert!(state.is_paused && state.play_clock.is_none() && !state.game_input.captured, "{message}");
        assert!(state.game_input.key_presses.is_empty() && state.game_input.canvas_tab_shift.is_none());
        assert!(!state.game_input.platform.is_key_just_pressed(KeyCode::W));
        assert!(!app.world.resource::<GameInputState>().0.is_key_down(KeyCode::W));
        assert!(state.game_input.pointer.is_empty() && state.game_input.frozen);
        assert!(get_particle_state_2d(&app.world, emitter).unwrap().is_paused);
        assert!(app.world.get_non_send::<me_audio::AudioEngine>().unwrap().session_paused(), "{message}");
        assert!(!state.console_show_err && state.console_search == "does not match");
        state.toggle_audio_pause(&mut app);
        assert!(!state.is_paused && !state.game_input.captured);
        assert!(get_particle_state_2d(&app.world, emitter).unwrap().is_playing);
        assert!(!app.world.get_non_send::<me_audio::AudioEngine>().unwrap().session_paused(), "{message}");
        super::script_ui::consume_diagnostics(&mut state, &mut app);
        assert!(!state.is_paused);
    }
    state.arm_frame_debugger();
    state.log("ERR", "while the debugger owns the pause");
    state.close_frame_debugger(None);
    assert!(state.is_paused && state.console_pause_pending);
    state.exit_play_mode(&mut app);
    assert!(!state.is_paused && !state.is_playing && !state.console_pause_pending);
    assert!(!app.world.contains_resource::<ParticlePause2D>());
    state.log("ERR", "outside Play");
    assert!(!state.is_paused);
    state.console_auto_clear.play = true;
    state.enter_play_mode(&mut app);
    assert!(state.is_playing && !state.is_paused && state.console_error_pause);
    assert!(!state.console_logs.iter().any(|entry| entry.message == "outside Play"));
    state.exit_play_mode(&mut app);
}

#[test]
fn hot_reload_feedback_tracks_active_generation_mapped_failure_and_retry() {
    use me_script::{ScriptReloadGate, ScriptReloadStage, ScriptReloadState, ScriptSessionOptions};
    use super::{script_input, script_ui};
    let fixture = Fixture::new();
    let mut app = crate::build_editor_app(true);
    let path = "assets/Behaviour.ts";
    let write = |source| std::fs::write(fixture.0.join(path), source).unwrap();
    write("export default { onStart() {} };");
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let entity = app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_scene::SceneName("Reload owner".into()),
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: path.into(), ..Default::default() }], 2))).id();
    state.selected = Some(entity);
    state.is_playing = true;
    me_script::begin_play_session(&mut app.world, ScriptSessionOptions::editor(&fixture.0, None).with_adapter(me_scene::SceneScriptHost)).unwrap();
    let observe = |app: &mut App, gate| {
        let watch = me_script::script_reload_watch(&app.world).unwrap();
        assert!(watch.set_gate(gate) && watch.observe(watch.capture()));
        me_script::poll_script_reload(&mut app.world);
    };

    write("export default { onStart() { const next: number = 2; } };");
    observe(&mut app, ScriptReloadGate::EditorPaused);
    script_ui::consume_diagnostics(&mut state, &mut app);
    let receipt = script_ui::reload_for_slot(&state, (entity, 1)).unwrap();
    assert_eq!(script_ui::reload_label(receipt), "Pending · Editor paused");
    let watch = me_script::script_reload_watch(&app.world).unwrap();
    assert!(watch.set_gate(ScriptReloadGate::Running));
    app.tick_fixed_once();
    script_ui::consume_diagnostics(&mut state, &mut app);
    let receipt = script_ui::reload_for_slot(&state, (entity, 1)).unwrap();
    assert_eq!(script_ui::reload_label(receipt), "Applied · Generation 1");
    assert_eq!(script_ui::reload_slots(&app, receipt), format!("Reload owner ({entity}) · Behaviour.ts #1 · Gen 1 · Active"));

    state.console_error_pause = true;
    write("export default {\n  onStart() {\n    throw Error('candidate rejected');\n  }\n};");
    let rejected_count = |state: &EditorState| state.console_logs.iter().filter(|entry| entry.message.contains("Rejected · onStart")).count();
    for _ in 0..2 {
        observe(&mut app, ScriptReloadGate::Running);
        app.tick_fixed_once();
        script_ui::consume_diagnostics(&mut state, &mut app);
        assert_eq!(rejected_count(&state), 1);
        assert!(!state.is_paused, "candidate rejection must not pause the active script");
    }
    assert!(!state.script_ui.fault_logs.contains_key(&(entity, 1)));
    let log = state.console_logs.iter().find(|entry| entry.message.contains("Rejected · onStart")).unwrap();
    let origin = log.origin.as_ref().unwrap();
    assert_eq!(origin.hook, "hotReload/onStart");
    let source = origin.source_location.clone().unwrap();
    assert_eq!((&*source.script_path, source.line), (path, 3));
    let mut tree = UiTree::new();
    let root = console_panel::build_console_body(&mut tree, &app, &state, 419.0, 205.0);
    tree.set_root(root);
    tree.compute_layout(419.0, 205.0);
    assert!(find_rect(&tree, script_ui::RELOAD_RETRY).is_some());
    assert!(find_rect(&tree, "ConsoleStackRow_0").is_some());
    let mut inspector = UiTree::new();
    let root = inspector.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(800.0), ..Default::default() });
    inspector.set_root(root);
    script::build(&mut inspector, &app, &state, root, entity, 200.0);
    inspector.compute_layout(200.0, 800.0);
    assert!(find_rect(&inspector, "ScriptReloadStatus_1::card").is_some());
    for id in ["ScriptReloadSource_1", script_ui::RELOAD_RETRY] {
        let bounds = rect(&inspector, id);
        assert!(bounds.width >= 20.0 && bounds.x >= 0.0 && bounds.x + bounds.width <= 200.0);
        assert_eq!(controls_ctx::hover_name(&inspector, bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5), id);
    }

    assert!(script_input::press(&mut state, &mut app, script_ui::RELOAD_RETRY, [0.0; 2], false));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while rejected_count(&state) == 1 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        crate::script_hot_reload::poll(&mut state, &mut app);
        app.tick_fixed_once();
        script_ui::consume_diagnostics(&mut state, &mut app);
    }
    assert_eq!(rejected_count(&state), 2);
    let mut shared = script_ui::reload_for_slot(&state, (entity, 1)).unwrap().clone();
    let ScriptReloadState::Rejected(failure) = &mut shared.state else { panic!("Expected rejected receipt"); };
    failure.stage = ScriptReloadStage::SharedGlobal;
    assert!(script_ui::reload_label(&shared).contains("停止后重新 Play 生效"));
    let console_status = |state: &EditorState| {
        let mut tree = UiTree::new();
        let root = console_panel::build_console_body(&mut tree, &App::new(), state, 419.0, 205.0);
        tree.set_root(root);
        tree.compute_layout(419.0, 205.0);
        let label = tree.iter().find_map(|(_, node)| {
            if node.name == "ConsoleScriptReload::state"
                && let me_ui::WidgetKind::Label { text, .. } = &node.kind
            {
                return Some(text.clone());
            }
            None
        });
        (label, find_rect(&tree, script_ui::RELOAD_RETRY).is_some())
    };
    let mut superseding = shared.clone();
    superseding.state = ScriptReloadState::Pending(me_script::ScriptReloadPendingReason::SourceChanged);
    state.script_ui.reload.push(superseding);
    let (label, retry) = console_status(&state);
    assert!(label.unwrap().contains("waiting for newest revision"));
    assert!(!retry && !script_ui::reload_retry_available(&state));
    state.script_ui.reload.pop();
    let previous = std::mem::replace(&mut state.script_ui.reload, vec![shared]);
    let (label, retry) = console_status(&state);
    assert!(label.unwrap().contains("停止后重新 Play 生效"));
    assert!(!retry && !script_ui::reload_retry_available(&state));
    state.script_ui.reload = previous;
    let queued = state.code.hot_reload.pause_watch().unwrap().next_observation().unwrap();
    assert!(queued.observe(queued.capture()));
    state.code.debugger.paused = Some(crate::script_debug_ui::PausedSite {
        pause_id: 1,
        location: source, function: "onUpdate".into(), reason: "Breakpoint", entity: None,
    });
    assert!(script_ui::dap_reload_pending(&state));
    assert_eq!(crate::script_debug_ui::paused_height(&state, 419.0), 68.0);
    assert_eq!(console_status(&state), (Some(script_ui::DAP_RELOAD_PENDING.to_owned()), false));
    assert!(!script_ui::reload_retry_available(&state));
    state.code.hot_reload.stop();
    me_script::end_play_session(&mut app.world);
    script_ui::end_session(&mut state, &mut app);
    assert!(state.script_ui.reload.is_empty() && !script_ui::reload_retry_available(&state));
}

#[test]
fn script_reference_tooltip_shows_full_paths_in_read_only_inspectors() {
    let fixture = Fixture::new();
    let mut app = App::new();
    let (mut state, entity) = scene(&fixture, &mut app);
    let bound = "assets/Behaviour_with_a_long_and_distinct_file_name_that_cannot_fit_in_the_narrow_inspector.mjs";
    let missing = "assets/long_missing_behaviour_name_for_wrapping.mjs";
    std::fs::rename(fixture.0.join("assets/Behaviour.mjs"), fixture.0.join(bound)).unwrap();
    app.world.get_mut::<ScriptComponents>(entity).unwrap().slots[0].script_path = bound.into();
    state.is_playing = true;
    state.script_ui.folded_slots.insert((entity, 2));
    for width in [200.0, 320.0, 440.0] {
        for (id, expected, hovered) in [("ScriptAssetPick_1", bound, true), ("Fold_Script_2", missing, false)] {
            state.hovered.clear();
            state.script_ui.keyboard = (!hovered).then(|| id.to_owned());
            let mut tree = UiTree::new();
            let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(1200.0), ..Default::default() });
            tree.set_root(root);
            script::build(&mut tree, &app, &state, root, entity, width);
            tree.compute_layout(width, 1200.0);
            let anchor = rect(&tree, id);
            let point = [anchor.x + anchor.width * 0.5, anchor.y + anchor.height * 0.5];
            if hovered {
                state.hovered = controls_ctx::hover_name(&tree, point[0], point[1]);
                assert_eq!(state.hovered, id);
            }
            assert!(crate::inspector_canvas_controls::attach_tooltip(&mut tree, root, &app, &state, [width, 1200.0]));
            tree.compute_layout(width, 1200.0);
            let tip = tree.iter().find(|(_, node)| node.name == "CanvasControls::Tooltip").unwrap().1;
            assert!(matches!(&tip.kind, WidgetKind::Label { text, .. } if text.lines().next() == Some(expected)));
            assert!(!tip.style.ellipsis && tip.style.hit_test_transparent);
            if width == 200.0 { assert!(tip.computed_rect.height > 22.0); }
            assert_eq!(rect(&tree, id), anchor);
        }
    }
}

#[test]
fn script_inspector_geometry_and_hit_targets() {
    let fixture = Fixture::new();
    let mut app = App::new();
    let (state, entity) = scene(&fixture, &mut app);
    let mut tree = UiTree::new();
    let parent = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(1200.0), ..Default::default() });
    tree.set_root(parent);
    script::build(&mut tree, &app, &state, parent, entity, 200.0);
    tree.compute_layout(200.0, 1200.0);

    assert!(find_rect(&tree, "ScriptMoveUp_1").is_none());
    assert!(rect(&tree, "Fold_Script_1::lbl").width >= 96.0);
    assert_eq!(rect(&tree, "ScriptProperty_1_speed::override").width, 3.0);
    assert_eq!(rect(&tree, "ScriptProperty_1_speed::override").height, 42.0);
    let xy = ["X", "Y", "Z"].map(|axis| rect(&tree, &format!("ScriptField_1_offset_{axis}")));
    assert!(xy.windows(2).all(|rows| rows[0].x == rows[1].x && rows[0].y + rows[0].height <= rows[1].y));
    assert!(rect(&tree, "ScriptProperty_1_speed::lbl").y < rect(&tree, "ScriptField_1_speed").y);
    for id in ["ScriptEnable_1", "ScriptAssetPick_1", "ScriptLocate_1", "ScriptOpen_1", "ScriptMenu_1", "ScriptField_1_tint", "ScriptFieldReset_1_speed", "ScriptField_Entity_1_target", "ScriptField_Asset_1_asset", "ScriptFieldAdopt_1_label", "ScriptOrphanPrune_1", "ScriptOrphanDel_1_formerName", "ScriptRemove_2", "ScriptRebind_2"] {
        let bounds = rect(&tree, id);
        assert!(bounds.width >= 20.0 && bounds.x >= 0.0 && bounds.x + bounds.width <= 200.0, "{id} {bounds:?}");
        let hit = controls_ctx::hover_name(&tree, bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5);
        assert_eq!(hit, id);
    }
    let style = tree.iter().find(|(_, node)| node.name == "Fold_Script_2").unwrap().1.style;
    assert_eq!(style.fill_color, crate::theme_ext::hex(0x2E1A1E));
    let override_color = tree.iter().find(|(_, node)| node.name == "ScriptProperty_1_speed::override").unwrap().1.style.fill_color;
    assert_eq!(override_color, pk::PINK);
    assert!(find_rect(&tree, "ScriptMissing::identity::1").is_some());
    assert!(!state.scene_dirty);
}

#[test]
fn script_inspector_transactions_and_schema_failure_protection() {
    let fixture = Fixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = scene(&fixture, &mut app);
    let count = |app: &App| app.world.resource::<me_scene::TransactionLog>().undo_len();
    let value = |app: &App| actions::saved(actions::slot(app, entity, 1).unwrap(), "speed").cloned();
    let initial = Some(ScriptFieldValue::F32(1.0));
    let base = count(&app);
    assert!(actions::begin_scrub(&mut state, &app, "ScriptField_1_speed", 50.0));
    actions::move_scrub(&mut state, &mut app, 66.0);
    actions::move_scrub(&mut state, &mut app, 95.0);
    assert_ne!(value(&app), initial);
    assert_eq!(count(&app), base);
    assert!(!state.scene_dirty);
    assert!(actions::finish_preview(&mut state, &mut app, true));
    assert_eq!(value(&app), initial);

    assert!(actions::begin_scrub(&mut state, &app, "ScriptField_1_speed", 50.0));
    actions::move_scrub(&mut state, &mut app, 95.0);
    actions::finish_scrub(&mut state, &mut app);
    let edited = value(&app);
    assert_eq!(count(&app), base + 1);
    let target = super::script_ui::FieldTarget { entity, slot: 1, name: "speed".into(), axis: None, element: None };
    actions::begin_draft(&mut state, target, edited.as_ref().unwrap());
    actions::input_text(&mut state, "NaN");
    actions::commit_draft(&mut state, &mut app);
    assert_eq!(value(&app), edited);
    assert_eq!(count(&app), base + 1);
    assert!(state.script_ui.flashing("ScriptField_1_speed"));
    assert!(state.scene_dirty);
    state.undo(&mut app).unwrap();
    assert_eq!(value(&app), initial);
    state.redo(&mut app).unwrap();
    assert_eq!(value(&app), edited);

    std::fs::write(fixture.0.join("assets/Behaviour.mjs"), "export default {").unwrap();
    let original = actions::slot(&app, entity, 1).cloned().unwrap();
    actions::prune(&mut state, &mut app, entity, 1, None);
    assert_eq!(actions::slot(&app, entity, 1), Some(&original));
    assert_eq!(count(&app), base + 1);
}

#[test]
fn script_inspector_routes_picker_and_drag_drops() {
    let fixture = Fixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = scene(&fixture, &mut app);
    let other = app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_scene::SceneName("Reference".into()))).id();
    let path = fixture.0.join("assets/Behaviour.mjs");
    state.refresh_assets();
    let mut popup = UiTree::new();
    let root = popup.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
    popup.set_root(root);
    assert!(super::script_input::press(&mut state, &mut app, "ScriptAddMenu", [640.0, 450.0], false));
    super::script_input::attach_popup(&mut popup, root, &state, &mut app, [880.0, 640.0]);
    popup.compute_layout(880.0, 640.0);
    assert!(find_rect(&popup, "ScriptMenuSearchInput").is_some());
    assert!(find_rect(&popup, "AddScript_Empty").is_some());
    assert!(find_rect(&popup, "AddScript_CreateAndAttach").is_some());
    let item = popup.iter().find(|(_, node)| node.name.starts_with("AddScript_Asset_") && !node.name.contains("::")).unwrap().1.name.clone();
    assert!(super::script_input::press(&mut state, &mut app, &item, [0.0, 0.0], false));
    assert!(actions::slot(&app, entity, 3).unwrap().script_guid.is_some());

    let drop = |state: &mut EditorState, app: &mut App, id: String| {
        let mut tree = UiTree::new();
        let style = UiStyle { width: Some(200.0), height: Some(30.0), ..Default::default() };
        let root = tree.spawn(assets::asset_drop_marker(entity), WidgetKind::Panel, style);
        let hit = tree.spawn(id, WidgetKind::Panel, style);
        tree.set_root(root);
        tree.add_child(root, hit);
        tree.compute_layout(200.0, 30.0);
        assets::drop_asset(&tree, state, app, [100.0, 15.0], &path, Some(entity))
    };
    assert!(drop(&mut state, &mut app, format!("HierRow_{}", other.to_bits())));
    assert!(actions::slot(&app, other, 1).is_some());
    state.inspector_locked = true;
    state.locked_entity = Some(entity);
    state.selected = Some(other);
    assert!(drop(&mut state, &mut app, "InspectorBody".into()));
    assert!(actions::slot(&app, entity, 4).is_some());
    assert!(drop(&mut state, &mut app, "ScriptAssetPick_2".into()));
    assert_eq!(actions::slot(&app, entity, 2).unwrap().script_path, "assets/Behaviour.mjs");
    assert!(drop(&mut state, &mut app, "ScriptField_Asset_1_asset".into()));
    assert!(matches!(actions::saved(actions::slot(&app, entity, 1).unwrap(), "asset"), Some(ScriptFieldValue::AssetRef { guid: Some(_), .. })));
    let target = super::script_ui::FieldTarget { entity, slot: 1, name: "target".into(), axis: None, element: None };
    assets::assign_entity(&mut state, &mut app, &target, Some(other));
    assert!(matches!(actions::saved(actions::slot(&app, entity, 1).unwrap(), "target"), Some(ScriptFieldValue::EntityRef(reference)) if reference.target(&app.world) == Some(other)));
}

#[test]
fn project_pointer_binds_script_asset_to_the_displayed_inspector() {
    use crate::controls::EditorInputController;
    use me_asset::{AssetMeta, ImporterKind};
    use me_ecs::{LocalTransform, WorldTransform};
    use me_scene::{SceneName, TransactionLog};
    use winit::event::{ElementState, MouseButton};

    let fixture = Fixture::new();
    std::fs::write(fixture.0.join("assets/Reference.mjs"), r#"export default { fields: { asset: { type: "asset" } } };"#).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let mut spawn = |name: &str| app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneName(name.into()),
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/Reference.mjs".into(), ..Default::default() }], 2))).id();
    let owner = spawn("First owner");
    let other = spawn("Second owner");
    state.select_entity(Some(owner), &app);
    let mut pointer = EditorInputController::default();
    let mut mouse = |app: &mut App, state: &mut EditorState, tree: &UiTree, id: &str, edge| {
        let r = rect(tree, id);
        let [x, y] = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        assert_eq!(controls_ctx::hover_name(tree, x, y), id);
        pointer.handle_cursor_moved(x, y, Some(tree), state, app);
        pointer.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    };
    let saved = |app: &App, entity| actions::saved(actions::slot(app, entity, 1).unwrap(), "asset").cloned();
    let transactions = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let field = "ScriptField_Asset_1_asset";
    let before = transactions(&app);
    for (index, (relative, importer, bytes)) in [
        ("assets/Reference.txt", ImporterKind::Raw, b"Reference".as_slice()),
        ("assets/Reference.wav", ImporterKind::Audio, b"RIFF\x26\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x02\x00\x00\x00\x00\x00".as_slice()),
    ].into_iter().enumerate() {
        let path = fixture.0.join(relative);
        std::fs::write(&path, bytes).unwrap();
        let guid = AssetMeta::load_or_create(&path, relative, importer).unwrap().guid;
        state.refresh_assets();
        let item = state.project_items().iter().position(|item| item.path == path).unwrap();
        let item = format!("ProjItem_{item}");
        let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1600.0, 1080.0);
        let previous = saved(&app, owner);
        mouse(&mut app, &mut state, &tree, &item, ElementState::Pressed);
        assert_eq!(state.inspected_entity(), Some(owner));
        mouse(&mut app, &mut state, &tree, field, ElementState::Released);
        let expected = Some(ScriptFieldValue::AssetRef { guid: Some(guid), path: relative.into() });
        assert_eq!(saved(&app, owner), expected);
        assert_eq!(transactions(&app), before + index + 1);
        assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
        assert_eq!(saved(&app, owner), previous);
        assert_eq!(state.redo(&mut app).as_deref(), Some("set_script_field"));
        assert_eq!(saved(&app, owner), expected);

        mouse(&mut app, &mut state, &tree, &item, ElementState::Pressed);
        state.select_entity(Some(other), &app);
        mouse(&mut app, &mut state, &tree, field, ElementState::Released);
        assert_eq!(saved(&app, owner), expected);
        assert_eq!(saved(&app, other), None);
        assert_eq!(transactions(&app), before + index + 1);
        state.select_entity(Some(owner), &app);
    }
}

#[test]
fn hierarchy_pointer_assigns_script_entity_reference_to_the_displayed_inspector() {
    use crate::controls::EditorInputController;
    use me_ecs::{LocalTransform, WorldTransform};
    use me_scene::{SceneName, SiblingIndex, TransactionLog};
    use winit::event::{ElementState, MouseButton};

    let fixture = Fixture::new();
    std::fs::write(fixture.0.join("assets/Reference.mjs"),
        r#"export default { fields: { target: { type: "entity" } } };"#).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let mut spawn = |name: &str, index: u32, has_script: bool| {
        let mut obj = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneName(name.into()), SiblingIndex(index)));
        if has_script {
            obj.insert(ScriptComponents::from_slots(vec![
                ScriptSlot { slot_id: 1, script_path: "assets/Reference.mjs".into(), ..Default::default() },
            ], 2));
        }
        obj.id()
    };
    let owner = spawn("Script owner", 0, true);
    let source = spawn("Reference", 1, false);
    let other = spawn("Another script owner", 2, true);
    let same_name = spawn("Reference", 3, false);
    let unrelated_id = same_name.to_bits();
    app.world.entity_mut(source).insert(me_ecs::SceneRecordId(unrelated_id));
    app.world.entity_mut(same_name).insert(me_ecs::SceneRecordId(901));
    let transient = app.world.spawn((LocalTransform::IDENTITY, SceneName("Transient reference".into()), me_scene::TransientSceneEntity)).id();
    let no_transform = app.world.spawn(SceneName("Named service".into())).id();
    assert_eq!(actions::entity_ref(&app, me_script::ScriptEntityRef::Entity(unrelated_id)), Some(source));
    state.select_entity(Some(owner), &app);

    let mut input = EditorInputController::default();
    let mut mouse = |app: &mut App, state: &mut EditorState, tree: &UiTree, id: &str, edge| {
        let r = rect(tree, id);
        let [x, y] = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        assert_eq!(controls_ctx::hover_name(tree, x, y), id);
        input.handle_cursor_moved(x, y, Some(tree), state, app);
        input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    };
    let layout = |app: &mut App, state: &EditorState| crate::workspace::layout_published_workspace(app, state, 1600.0, 1080.0);
    let target = |app: &App, owner| match actions::saved(actions::slot(app, owner, 1).unwrap(), "target") {
        Some(ScriptFieldValue::EntityRef(reference)) => reference.target(&app.world),
        _ => None,
    };
    let transactions = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let initial = transactions(&app);
    let field_target = super::script_ui::FieldTarget { entity: owner, slot: 1, name: "target".into(), axis: None, element: None };
    for candidate in [transient, no_transform] { assets::assign_entity(&mut state, &mut app, &field_target, Some(candidate)); }
    assert_eq!(target(&app, owner), None);
    assert_eq!(transactions(&app), initial);
    let source_row = format!("EntityRow_{}", source.to_bits());
    let other_row = format!("EntityRow_{}", other.to_bits());
    let field = "ScriptField_Entity_1_target";

    let _ = layout(&mut app, &state);
    assert!(super::script_input::press(&mut state, &mut app, field, [0.0, 0.0], false));
    let row = |entity: Entity| format!("ScriptPick_Entity_{}", entity.to_bits());
    let popup = layout(&mut app, &state);
    assert!(find_rect(&popup, &row(source)).is_some() && find_rect(&popup, &row(same_name)).is_some());
    assert!(find_rect(&popup, &row(transient)).is_none() && find_rect(&popup, &row(no_transform)).is_none());
    super::script_input::update_search(&mut state, &format!("#{unrelated_id}"));
    let popup = layout(&mut app, &state);
    assert!(find_rect(&popup, &row(source)).is_some() && find_rect(&popup, &row(same_name)).is_none());
    state.close_menus();

    let tree = layout(&mut app, &state);
    mouse(&mut app, &mut state, &tree, &source_row, ElementState::Pressed);
    assert_eq!(state.inspected_entity(), Some(owner));
    let tree = layout(&mut app, &state);
    mouse(&mut app, &mut state, &tree, field, ElementState::Released);
    assert_eq!(target(&app, owner), Some(source));
    assert_eq!(state.selected, Some(owner));
    assert_eq!(transactions(&app), initial + 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(target(&app, owner), None);
    assert_eq!(state.redo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(target(&app, owner), Some(source));

    let tree = layout(&mut app, &state);
    mouse(&mut app, &mut state, &tree, &source_row, ElementState::Pressed);
    mouse(&mut app, &mut state, &tree, &source_row, ElementState::Released);
    assert_eq!(state.selected, Some(source));
    assert_eq!(transactions(&app), initial + 1);

    state.inspector_locked = true;
    state.locked_entity = Some(owner);
    let tree = layout(&mut app, &state);
    mouse(&mut app, &mut state, &tree, &other_row, ElementState::Pressed);
    mouse(&mut app, &mut state, &tree, field, ElementState::Released);
    assert_eq!(state.inspected_entity(), Some(owner));
    assert_eq!(state.selected, Some(other));
    assert_eq!(target(&app, owner), Some(other));
    assert_eq!(target(&app, other), None);
    assert_eq!(transactions(&app), initial + 2);

    let tree = layout(&mut app, &state);
    mouse(&mut app, &mut state, &tree, &source_row, ElementState::Pressed);
    state.locked_entity = Some(other);
    // A release on the old field must never edit the newly pinned object.
    mouse(&mut app, &mut state, &tree, field, ElementState::Released);
    assert_eq!(target(&app, owner), Some(other));
    assert_eq!(target(&app, other), None);
    assert_eq!(transactions(&app), initial + 2);

    let tree = layout(&mut app, &state);
    mouse(&mut app, &mut state, &tree, &source_row, ElementState::Pressed);
    state.locked_entities.insert(other.to_bits());
    mouse(&mut app, &mut state, &tree, field, ElementState::Released);
    assert_eq!(target(&app, other), None);
    assert_eq!(transactions(&app), initial + 2);
}

#[test]
fn console_reveals_non_scene_script_without_offering_unsavable_edits() {
    use super::{script_console, script_input, script_ui};
    use me_ecs::LocalTransform;

    let fixture = Fixture::new();
    let script_path = "assets/Service.mjs";
    std::fs::write(fixture.0.join(script_path),
        "export default { onStart(ctx) { ctx.log.info('service ready'); } };").unwrap();
    let attachment = fixture.0.join("assets/Other.mjs");
    std::fs::write(&attachment, "export default {};").unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let original = ScriptComponents::from_slots(vec![
        ScriptSlot { slot_id: 1, script_path: script_path.into(), ..Default::default() },
    ], 2);
    let service = app.world.spawn((me_scene::SceneName("Service".into()), original.clone())).id();
    state.enter_play_mode(&mut app);
    assert!(state.is_playing);
    let dt = app.world.resource::<me_app::Time>().fixed_dt;
    app.tick(dt);
    script_ui::consume_diagnostics(&mut state, &mut app);
    state.exit_play_mode(&mut app);
    assert!(state.console_logs.iter().any(|entry| entry.message.contains("service ready")));
    state.console_search = "service ready".into();
    assert!(script_console::command(&mut state, &mut app, "ConsoleRow_0", true));
    assert_eq!(state.inspected_entity(), Some(service));

    let tree = crate::workspace::layout_published_workspace(&mut app, &state, 880.0, 640.0);
    assert!(tree.iter().any(|(_, node)| node.name.starts_with("ScriptSceneReadOnly")));
    assert!(find_rect(&tree, "Fold_Script_1").is_some());
    assert!(!state.script_ui.focus_order.borrow().iter().any(|id| id == "ScriptEnable_1"));
    assert!(!state.script_ui.focus_order.borrow().iter().any(|id| id == "ScriptAssetPick_1"));

    state.open_menu = crate::state::OpenMenu::Component;
    assert_eq!(crate::component_search::top_entry("ScriptAddMenu", &state, &app), Some(false));
    state.close_menus();
    let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
    actions::slot_action(&mut state, &mut app, service, 1, "Enable");
    assets::attach(&mut state, &mut app, service, None, &attachment);
    assert!(!me_asset::AssetMeta::sidecar_path(&attachment).exists());

    // Simulate an already-open picker whose target ceases to be authorable before commit.
    app.world.entity_mut(service).insert(LocalTransform::IDENTITY);
    assert!(script_input::press(&mut state, &mut app, "ScriptAddMenu", [500.0, 400.0], false));
    assert!(state.script_ui.popup.is_some());
    app.world.entity_mut(service).remove::<LocalTransform>();
    let files = std::fs::read_dir(&state.assets_root).unwrap().count();
    assert!(script_input::press(&mut state, &mut app, "AddScript_CreateAndAttach", [500.0, 420.0], false));
    assert!(state.script_ui.popup.is_none());
    assert_eq!(std::fs::read_dir(&state.assets_root).unwrap().count(), files);
    assert_eq!(app.world.get::<ScriptComponents>(service), Some(&original));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
}

#[test]
fn scene_canvas_text_and_tilemap_script_slots_survive_save() {
    use super::script_input;
    use me_ecs::tilemap::GridLayout2D;

    let fixture = Fixture::new();
    std::fs::create_dir(fixture.0.join("assets/scenes")).unwrap();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    state.create_canvas_object(&mut app, "Text", None, None, None);
    let text = state.selected.unwrap();
    assert!(app.world.get::<me_scene::UiText>(text).is_some());
    let tile = crate::inspector_tilemap::spawn_with_layout(&mut state, &mut app, None, GridLayout2D::Rectangular).unwrap();
    for (entity, top_menu) in [(text, true), (tile, false)] {
        state.select_entity(Some(entity), &app);
        if top_menu {
            state.open_menu = crate::state::OpenMenu::Component;
            assert_eq!(crate::component_search::top_entry("ScriptAddMenu", &state, &app), Some(true));
            assert!(crate::control_actions::handle_unity_command("ScriptAddMenu", &mut state, &mut app, None));
        } else {
            state.open_menu = crate::state::OpenMenu::AddComponent;
            crate::component_search::reset(&mut state);
            assert!(crate::component_search::text(&mut state, "Scripts"));
            crate::component_search::activate("ScriptAddMenu", &mut state, &mut app, None);
        }
        assert!(state.script_ui.popup.is_some());
        assert!(script_input::press(&mut state, &mut app, "AddScript_Empty", [500.0, 420.0], false));
        assert!(actions::slot(&app, entity, 1).is_some());
    }
    assert!(state.try_save_current_scene(&mut app));
    let saved = me_scene::format::load_scene_ron(state.active_scene_path.as_deref().unwrap()).unwrap();
    for entity in [text, tile] {
        let id = me_scene::scene_record_id(&app.world, entity).unwrap();
        let record = saved.entities.iter().find(|record| record.stable_id == id).unwrap();
        assert_eq!(record.scripts.len(), 1);
        assert_eq!(record.scripts[0].slot_id, 1);
    }
}

#[test]
fn script_inspector_creates_paired_asset_and_compact_console() {
    let fixture = Fixture::new();
    let mut app = App::new();
    let (mut state, entity) = scene(&fixture, &mut app);
    let path = assets::create(&mut state, false).unwrap();
    let meta = assets::safe_meta(&state, &path).unwrap();
    assert_eq!(meta.importer, me_asset::ImporterKind::Script);
    assert_eq!(state.focused_input, crate::state::FocusedInput::ProjectRename);
    assert!(!state.scene_dirty);

    state.clear_console();
    state.push_console("ERR", "[Script assets/Behaviour.mjs#1] Boom".into(), Some(me_script::ScriptLogOrigin {
        entity_bits: Some(entity.to_bits()), slot_id: Some(1), entity_name: Some("Script owner".into()), script_path: "assets/Behaviour.mjs".into(), ..Default::default()
    }), false);
    state.console_search = "script owner".into();
    for (height, detail) in [(140.0, None), (160.0, Some(62.0)), (200.0, Some(96.0))] {
        let mut tree = UiTree::new();
        let root = console_panel::build_console_body(&mut tree, &app, &state, 419.0, height);
        tree.set_root(root);
        tree.compute_layout(419.0, height);
        assert_eq!(find_rect(&tree, "ConsoleDetailPane").map(|rect| rect.height), detail);
        let filter = rect(&tree, "ConsoleFilter_Err");
        assert!(filter.x + filter.width <= 419.0);
        assert!(find_rect(&tree, "ConsoleRow_0").is_some());
    }
}
