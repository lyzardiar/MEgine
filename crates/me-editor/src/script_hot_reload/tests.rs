use super::*;
use me_app::Time;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneName, SceneOp, TransactionBatch, TransactionLog};
use me_script::{ScriptComponents, ScriptFieldEntry, ScriptFieldValue, ScriptHost, ScriptReloadReceipt, ScriptSlot, drain_script_reload_receipts};
use std::{fs, path::Path, time::Instant};

const SCRIPT: &str = "assets/scripts/watched.js";
const DEADLINE: Duration = Duration::from_secs(8);

struct Replay {
    state: EditorState,
    app: App,
    project: me_project::StagingDir,
}

impl Replay {
    fn new() -> Self {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let artifacts = workspace.join("tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let project = me_project::StagingDir::new(&artifacts).unwrap();
        fs::create_dir_all(project.path().join("assets/scripts")).unwrap();
        let mut state = EditorState::default();
        state.project_root = project.path().canonicalize().unwrap();
        state.open_project_assets_dir(state.project_root.join("assets"));
        let mut app = crate::build_editor_app(true);
        let slot = ScriptSlot { slot_id: 1, script_path: SCRIPT.into(), fields: vec![ScriptFieldEntry {
            name: "speed".into(), value: ScriptFieldValue::I32(7),
        }], ..Default::default() };
        let entity = app.world.spawn((SceneName("Watched".into()), LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot], 2))).id();
        app.world.resource_scope(|world, mut log: me_ecs::Mut<TransactionLog>| {
            log.apply(world, TransactionBatch { label: "Author position".into(), ops: vec![SceneOp::SetTransform {
                entity_bits: entity.to_bits(), translation: [2.0, 0.0, 0.0], rotation: LocalTransform::IDENTITY.rotation, scale: LocalTransform::IDENTITY.scale,
            }] }).unwrap();
        });
        state.select_entity(Some(entity), &mut app);
        state.scene_dirty = true;
        let mut replay = Self { state, app, project };
        replay.write(1);
        replay.play();
        replay
    }

    fn play(&mut self) {
        self.state.enter_play_mode(&mut self.app);
        assert!(self.state.game_live());
        self.wait_queued();
        self.poll();
    }

    fn write(&self, multiplier: u32) {
        let temporary = self.project.path().join("assets/scripts/replace.tmp");
        fs::write(&temporary, format!(
            "export default {{ fields: {{ speed: {{ type: 'i32', default: 3 }} }}, onFixedUpdate(ctx) {{ ctx.setPosition([ctx.getTransform().position[0] + this.speed * {multiplier}, 0, 0]); }} }};")).unwrap();
        fs::rename(temporary, self.project.path().join(SCRIPT)).unwrap();
    }

    fn poll(&mut self) { poll(&mut self.state, &mut self.app); }

    fn wait_queued(&self) {
        let start = Instant::now();
        while !self.state.code.hot_reload.has_queued_observation() {
            assert!(start.elapsed() < DEADLINE, "background observer made no revision available");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_pending(&mut self, reason: ScriptReloadPendingReason) {
        let start = Instant::now();
        loop {
            self.poll();
            let status = script_reload_status(&self.app.world);
            if status.iter().any(|row| row.state == ScriptReloadState::Pending(reason)) { break; }
            assert!(start.elapsed() < DEADLINE, "expected Pending({reason:?}), saw {status:?}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn entity(&mut self) -> Entity {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find(|(_, name)| name.0 == "Watched").unwrap().0
    }

    fn generation(&mut self) -> u64 {
        let entity = self.entity();
        self.app.world.get_non_send::<ScriptHost>().unwrap().slot_status(entity, 1).unwrap().generation
    }

    fn x(&mut self) -> f32 {
        let entity = self.entity();
        self.app.world.get::<LocalTransform>(entity).unwrap().translation[0]
    }
}

#[test]
fn editor_script_reload_gates_same_bytes_and_only_applies_at_a_regular_fixed_boundary() {
    let mut replay = Replay::new();
    replay.write(1);
    focus_changed(&mut replay.state);
    // Let a periodic pass and the focus-triggered pass observe the identical bytes.
    thread::sleep(POLL_INTERVAL * 2);
    replay.poll();
    assert!(script_reload_status(&replay.app.world).is_empty());
    assert_eq!(replay.generation(), 0);

    replay.state.toggle_pause();
    replay.write(3);
    replay.wait_pending(ScriptReloadPendingReason::Gate(ScriptReloadGate::EditorPaused));
    replay.state.step_play_frame(&mut replay.app);
    assert_eq!((replay.generation(), replay.x()), (0, 9.0));

    replay.state.toggle_pause();
    replay.state.arm_frame_debugger();
    replay.state.tools.frame_dbg.status = crate::tool_state::frame_debugger_actions::Status::Frozen;
    replay.wait_pending(ScriptReloadPendingReason::Gate(ScriptReloadGate::FrameDebuggerFrozen));
    replay.app.tick_edit_only();
    assert_eq!((replay.generation(), replay.x()), (0, 9.0));
    replay.state.close_frame_debugger(None);
    assert!(replay.state.game_live());
    replay.wait_pending(ScriptReloadPendingReason::FixedStep);
    replay.app.tick(0.0);
    assert_eq!(replay.app.world.resource::<Time>().fixed_steps_this_frame, 0);
    assert_eq!((replay.generation(), replay.x()), (0, 9.0));

    let dt = replay.app.world.resource::<Time>().fixed_dt;
    replay.app.tick(dt * 2.1);
    assert_eq!(replay.app.world.resource::<Time>().fixed_steps_this_frame, 2);
    assert_eq!((replay.generation(), replay.x()), (1, 51.0));
    assert_eq!(drain_script_reload_receipts(&mut replay.app.world).iter().filter(|row| matches!(row.state, ScriptReloadState::Applied { .. })).count(), 1);
    replay.state.exit_play_mode(&mut replay.app);
}

#[test]
fn editor_script_reload_observes_delete_create_and_retry_and_discards_old_session_on_stop() {
    fn rejected(rows: &[ScriptReloadReceipt]) -> usize {
        rows.iter().filter(|receipt| matches!(receipt.state, ScriptReloadState::Rejected(_))).count()
    }

    let mut replay = Replay::new();
    fs::remove_file(replay.project.path().join(SCRIPT)).unwrap();
    replay.wait_pending(ScriptReloadPendingReason::FixedStep);
    replay.app.tick_fixed_once();
    assert_eq!((replay.generation(), replay.x()), (0, 9.0));
    assert_eq!(rejected(&drain_script_reload_receipts(&mut replay.app.world)), 1);

    retry(&mut replay.state, &mut replay.app);
    replay.wait_pending(ScriptReloadPendingReason::FixedStep);
    replay.app.tick_fixed_once();
    assert_eq!(replay.generation(), 0);
    assert_eq!(rejected(&drain_script_reload_receipts(&mut replay.app.world)), 1);

    replay.state.toggle_pause();
    replay.write(4);
    replay.wait_pending(ScriptReloadPendingReason::Gate(ScriptReloadGate::EditorPaused));
    let ticket = replay.state.code.hot_reload.pause_watch().unwrap().next_observation().unwrap();
    let revision = ticket.capture();
    replay.state.exit_play_mode(&mut replay.app);
    assert!(!ticket.observe(revision) && ticket.next_observation().is_none());
    assert!(!replay.state.code.hot_reload.has_queued_observation());
    assert!(!replay.state.is_playing && replay.state.scene_dirty);
    assert_eq!(replay.x(), 2.0);
    let restored = replay.entity();
    assert_eq!(replay.state.selected, Some(restored));
    assert_eq!(replay.app.world.resource::<TransactionLog>().last_undo_label(), Some("Author position"));
    assert_eq!(replay.app.world.get::<ScriptComponents>(restored).unwrap().slots[0].fields[0].value, ScriptFieldValue::I32(7));

    replay.play();
    assert_ne!(replay.state.code.hot_reload.pause_watch().unwrap().session, ticket.session);
    replay.app.tick_fixed_once();
    assert_eq!((replay.generation(), replay.x()), (0, 30.0));
    replay.state.exit_play_mode(&mut replay.app);
}

#[test]
fn console_auto_clear_reload_ignores_pending_and_preserves_rejection_diagnostics() {
    let mut replay = Replay::new();
    replay.state.console_auto_clear.reload = true;
    replay.state.console_error_pause = true;
    replay.state.log("INFO", "before recompile");
    fs::remove_file(replay.project.path().join(SCRIPT)).unwrap();
    replay.wait_pending(ScriptReloadPendingReason::FixedStep);
    crate::script_ui::consume_diagnostics(&mut replay.state, &mut replay.app);
    assert!(replay.state.console_logs.iter().any(|log| log.message == "before recompile"));

    replay.state.log("WARN", "after poll checkpoint");
    replay.app.tick_fixed_once();
    crate::script_ui::consume_diagnostics(&mut replay.state, &mut replay.app);
    assert!(!replay.state.console_logs.iter().any(|log| log.message == "before recompile"));
    assert!(replay.state.console_logs.iter().any(|log| log.message == "after poll checkpoint"));
    assert!(replay.state.console_logs.iter().any(|log| log.origin.as_ref().is_some_and(|origin| origin.hook.starts_with("hotReload/"))));
    assert!(replay.state.game_live());

    replay.state.log("INFO", "after rejection");
    replay.poll();
    crate::script_ui::consume_diagnostics(&mut replay.state, &mut replay.app);
    assert!(replay.state.console_logs.iter().any(|log| log.message == "after rejection"));

    replay.write(4);
    replay.wait_pending(ScriptReloadPendingReason::FixedStep);
    replay.app.tick_fixed_once();
    crate::script_ui::consume_diagnostics(&mut replay.state, &mut replay.app);
    assert_eq!(replay.generation(), 1);
    assert!(!replay.state.console_logs.iter().any(|log| log.message == "after rejection"));
}
