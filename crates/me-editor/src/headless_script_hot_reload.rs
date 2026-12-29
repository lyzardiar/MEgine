//! Replay isolated copies of the fixed HR fixture through Editor Play and TCP DAP.

mod debugger;
mod capture;

use crate::{script_debug_ui as dap, script_hot_reload, state::EditorState};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneName, TransactionLog, animation_2d::AnimationRuntime2D};
use me_script::{ScriptComponents, ScriptFieldValue, ScriptHost, ScriptReloadFailure, ScriptReloadReceipt, ScriptReloadStage, ScriptReloadState, SourceLocation, script_reload_status};
use serde_json::{Value, json};
use std::{fs::{self, File}, io::Write, panic::{AssertUnwindSafe, catch_unwind}, path::{Path, PathBuf}, thread, time::{Duration, Instant}};

const PACK: &str = "assets/script-play-hot-reload";
const SCENE: &str = "assets/script-play-hot-reload/scenes/Main.mscene.ron";
const SLOTS: [(&str, u32); 3] = [("A", 11), ("B", 12), ("U", 13)];
const DEADLINE: Duration = Duration::from_secs(8);

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-script-hot-reload") else { return false; };
    assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-script-hot-reload requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).expect("hot reload output directory");
    let output = Path::new(output);
    fs::create_dir_all(output).expect("create evidence directory");
    let run = output.canonicalize().unwrap().join(format!("run-{}", me_project::unique_id().unwrap()));
    fs::create_dir(&run).unwrap();
    let truth = fs::read(Path::new(PACK).join("hr-truth.json")).expect("fixed HR fixture; run from the repository root");
    let capture_hr02 = args.iter().any(|arg| arg == "--capture-hr02");
    let mut report = Report { file: File::create(run.join("steps.jsonl")).unwrap(), run, truth: serde_json::from_slice(&truth).unwrap(), failed_checks: 0, capture_hr02 };
    report.write(json!({"case": "fixture", "schema": 1, "truth_blake3": blake3::hash(&truth).to_hex().as_str()}));
    println!("Script hot reload evidence {}", report.run.display());
    report.run_case("HR02-03-05", verify);
    report.run_case("HR04", dependency_changes);
    report.run_case("HR06-editor-step", manual_step);
    report.run_case("HR06-dap-resume", |report| debugger::verify(report, false));
    report.run_case("HR06-dap-stop", |report| debugger::verify(report, true));
    if report.failed_checks != 0 {
        report.write(json!({"case": "complete", "status": "failed", "failed_checks": report.failed_checks}));
        eprintln!("Script hot reload verification failed {} check(s)", report.failed_checks);
        std::process::exit(1);
    }
    report.write(json!({"case": "complete", "status": "passed"}));
    true
}

struct Report { file: File, run: PathBuf, truth: Value, failed_checks: usize, capture_hr02: bool }

impl Report {
    fn write(&mut self, value: Value) { writeln!(self.file, "{value}").expect("write HR receipt"); }

    fn check(&mut self, case: &str, check: &str, passed: bool, observed: Value) {
        if !passed { self.failed_checks += 1; }
        self.write(json!({"case": case, "checkpoint": check, "passed": passed, "observed": observed}));
    }

    fn run_case(&mut self, case: &str, run: impl FnOnce(&mut Self)) {
        if let Err(error) = catch_unwind(AssertUnwindSafe(|| run(self))) {
            let message = error.downcast_ref::<String>().map(String::as_str).or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("verification panicked");
            self.check(case, "assertions", false, json!(message));
        }
    }

    fn checkpoint(&mut self, replay: &mut Replay, checkpoint: &str) {
        let (actual, evidence) = replay.frame();
        self.write(json!({"case": replay.case, "checkpoint": checkpoint, "values": actual, "observed": evidence}));
        assert_eq!(json!(actual), self.truth["fixed_checkpoints"][checkpoint], "{} {checkpoint}", replay.case);
    }
}

struct Replay { case: &'static str, project: PathBuf, state: EditorState, app: App }

impl Replay {
    fn open(report: &Report, case: &'static str) -> Self {
        let project = report.run.join(case);
        let fixture = project.join(PACK);
        for folder in ["Scripts", "Animations", "scenes"] {
            let target = fixture.join(folder);
            fs::create_dir_all(&target).unwrap();
            for file in fs::read_dir(Path::new(PACK).join(folder)).unwrap() {
                let file = file.unwrap();
                if file.file_type().unwrap().is_file() { fs::copy(file.path(), target.join(file.file_name())).unwrap(); }
            }
        }
        fs::copy(Path::new(PACK).join("meproject.ron"), project.join("meproject.ron")).unwrap();
        let mut state = EditorState::default();
        state.project_root = project.clone();
        state.open_project_assets_dir(project.join("assets"));
        state.game_maximize_on_play = false;
        state.console_auto_clear.play = true;
        let mut app = crate::build_editor_app(true);
        state.open_scene_document(Path::new(SCENE), &mut app).expect("open fixed HR scene");
        state.select_by_name(&mut app, "A");
        Self { case, project, state, app }
    }

    fn play(&mut self) {
        self.state.enter_play_mode(&mut self.app);
        assert!(self.state.game_live(), "{} Play did not start", self.case);
        self.poll();
    }

    fn poll(&mut self) { script_hot_reload::poll(&mut self.state, &mut self.app); }

    fn tick(&mut self) { self.tick_with(|_, _| None); }

    fn tick_with(&mut self, mut paused: impl FnMut(&mut EditorState, &dap::PausedSite) -> Option<dap::DebugAction>) {
        self.poll();
        assert!(self.state.game_live(), "{} expected a regular Play step", self.case);
        let dt = self.app.world.resource::<me_app::Time>().fixed_dt;
        self.state.flush_game_step(&mut self.app, dt);
        dap::with_pause_callback(|site| paused(&mut self.state, site), || self.app.tick_fixed_once());
        dap::frame_unwound(&mut self.state, &mut self.app);
        self.poll();
        crate::script_ui::consume_diagnostics(&mut self.state, &mut self.app);
    }

    fn pending(&mut self) -> ScriptReloadReceipt {
        let started = Instant::now();
        loop {
            self.poll();
            if let Some(receipt) = self.status().into_iter().find(|row| matches!(row.state, ScriptReloadState::Pending(_))) { return receipt; }
            assert!(started.elapsed() < DEADLINE, "{} Pending deadline: {:?}", self.case, self.status());
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn quiet(&mut self) {
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(400) {
            self.poll();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!self.status().iter().any(|row| matches!(row.state, ScriptReloadState::Pending(_))), "{} unexpected pending revision", self.case);
    }

    fn status(&self) -> Vec<ScriptReloadReceipt> { script_reload_status(&self.app.world) }
    fn path(&self, script: &str) -> PathBuf { self.project.join(PACK).join("Scripts").join(script) }

    fn edit(&self, script: &str, bytes: impl AsRef<[u8]>) {
        edit(&self.path(script), bytes);
    }

    fn revision(&self, revision: u32, delta: u32) {
        self.edit("step.ts", format!("export const revision: number = {revision};\nexport const delta: number = {delta};\n"));
    }

    fn generations(&mut self) -> [u64; 3] {
        SLOTS.map(|(name, id)| {
            let entity = self.entity(name);
            let host = self.app.world.non_send::<ScriptHost>();
            let status = host.slot_status(entity, id).expect("active HR slot");
            assert!(status.awake_called && status.currently_enabled && status.start_called && status.fault.is_none(), "{name}: {status:?}");
            status.generation
        })
    }

    fn entity(&mut self, name: &str) -> Entity {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find(|(_, label)| label.0 == name).expect("fixture entity").0
    }

    fn position(&mut self) -> [f32; 3] {
        let entity = self.entity("A");
        self.app.world.get::<LocalTransform>(entity).unwrap().translation
    }

    fn speed(&mut self, name: &str) -> f32 {
        let entity = self.entity(name);
        let slot = &self.app.world.get::<ScriptComponents>(entity).unwrap().slots[0];
        match slot.fields.iter().find(|field| field.name == "speed").unwrap().value { ScriptFieldValue::F32(value) => value, _ => panic!("fixture speed type") }
    }

    fn logs(&self, prefix: &str) -> Vec<String> {
        self.state.console_logs.iter().filter_map(|log| log.message.find(prefix).map(|index| log.message[index..].to_owned())).collect()
    }

    fn animation(&mut self) -> (f64, me_scene::animation_2d::AnimationEventSummary2D) {
        let entity = self.entity("A");
        let animation = self.app.world.resource::<AnimationRuntime2D>();
        (animation.frame(entity).and_then(|frame| frame.tick).expect("A animation clock"), animation.event_summary())
    }

    fn frame(&mut self) -> ([i64; 10], Value) {
        let fixed = SLOTS.map(|(name, _)| self.logs(&format!("HR fixed {name} ")).pop().expect("fixed callback log"));
        let [a, b, u] = fixed.each_ref().map(String::as_str);
        let number = |row: &str, key: &str| row.split_whitespace().find_map(|item| item.strip_prefix(key)).unwrap().parse::<i64>().unwrap();
        let counter = number(a, "counter=");
        assert_eq!(fixed.each_ref().map(|row| number(row, "counter=")), [counter; 3]);
        assert_eq!(fixed.each_ref().map(|row| number(row, "speed=")), [7; 3]);
        for key in ["unlisted=", "module="] { assert_eq!(number(a, key), number(b, key), "{key}"); }
        let position = self.position();
        assert_eq!(position, [number(a, "x=") as f32, 0.0, 0.0]);
        let (tick, events) = self.animation();
        assert_eq!(events.slot_commits, events.dispatched);
        assert_eq!(events.slot_rollbacks, 0);
        let values = [events.steps as i64, number(a, "x="), number(a, "rev="), number(b, "rev="), number(u, "rev="), counter,
            number(a, "unlisted="), number(a, "module="), number(b, "delta="), events.dispatched as i64];
        (values, json!({"position": position, "generations": self.generations(), "fixed": fixed, "animation_tick": tick,
            "animation": {"steps": events.steps, "dispatched": events.dispatched, "slot_commits": events.slot_commits, "slot_rollbacks": events.slot_rollbacks},
            "events": self.logs("HR event "), "lifecycle": self.logs("HR life "), "reload": self.status().iter().map(receipt).collect::<Vec<_>>() }))
    }
}

fn edit(path: &Path, bytes: impl AsRef<[u8]>) {
    let temporary = path.with_extension("hr-tmp");
    fs::write(&temporary, bytes).unwrap();
    fs::rename(temporary, path).unwrap();
}

fn receipt(row: &ScriptReloadReceipt) -> Value {
    let state = match &row.state {
        ScriptReloadState::Pending(reason) => json!({"status": "Pending", "reason": format!("{reason:?}")}),
        ScriptReloadState::Applied { generation, recovered, retirement_faults } => json!({"status": "Applied", "generation": generation, "recovered": recovered, "retirement_faults": retirement_faults.iter().map(fault).collect::<Vec<_>>() }),
        ScriptReloadState::Rejected(error) => json!({"status": "Rejected", "failure": fault(error)}),
    };
    let fingerprint: String = row.fingerprint.iter().map(|byte| format!("{byte:02x}")).collect();
    json!({"session": row.session.get(), "fingerprint": fingerprint, "frame": row.frame, "fixed_step": row.fixed_step, "state": state,
        "slots": row.slots.iter().map(|slot| json!({"slot": slot.slot.slot_id, "source": slot.script_path, "generation": slot.generation, "active": slot.active})).collect::<Vec<_>>() })
}

fn fault(failure: &ScriptReloadFailure) -> Value {
    let fault = &failure.fault;
    json!({"stage": format!("{:?}", failure.stage), "slot": failure.slot.map(|slot| slot.slot_id), "kind": format!("{:?}", fault.kind), "message": fault.message,
        "source": fault.script_path, "stack": fault.stack_trace, "original": fault.location.as_ref().map(|loc| json!({"source": loc.script_path, "line": loc.line, "column": loc.col}))})
}

fn record_goto(state: &mut EditorState, location: &SourceLocation) -> Vec<String> {
    let mut argv = Vec::new();
    dap::open_source_with(state, location, |args| {
        argv = args.iter().map(|arg| arg.to_string_lossy().replace('\\', "/")).collect();
        Ok(())
    }, |_| panic!("headless navigation must use the IDE target"), |_| panic!("headless navigation must not use the clipboard"));
    argv
}

fn rejected_navigation(report: &mut Report, replay: &mut Replay, failure: &ScriptReloadFailure, name: &str, line: u32, col: u32) {
    let expected = SourceLocation { script_path: format!("{PACK}/Scripts/{name}"), line, col };
    let slot = failure.slot.expect("rejected HR-02 slot");
    let (record, origin) = replay.state.console_logs.iter().enumerate().find_map(|(index, entry)| {
        let origin = entry.origin.as_ref()?;
        (entry.message.contains("Rejected") && entry.message.contains(&failure.fault.message)
            && origin.hook.starts_with("hotReload/") && origin.entity() == Some(slot.entity) && origin.slot_id == Some(slot.slot_id)).then_some((index, origin))
    }).expect("Console entry for the rejected receipt");
    let same_diagnostic = origin.source_location.as_ref() == Some(&expected) && origin.stack_trace == failure.fault.stack_trace;
    let mut inspector = Vec::new();
    let mut console = Vec::new();
    crate::inspector_panel::script_input::open_reload_source(&mut replay.state, slot.entity, slot.slot_id, |state, location| inspector = record_goto(state, location));
    crate::console_panel::reveal_record(&mut replay.state, Some(record));
    assert!(dap::jump_command_with(&mut replay.state, "ConsoleOpenIdeBtn", false, |state, location| console = record_goto(state, location)));
    let suffix = format!("/{}:{line}:{col}", expected.script_path);
    let target_matches = |argv: &[String]| matches!(argv, [reuse, goto, target] if reuse == "--reuse-window" && goto == "--goto" && target.ends_with(&suffix));
    report.check(replay.case, "rejected-navigation", failure.fault.location.as_ref() == Some(&expected)
        && same_diagnostic && inspector == console && target_matches(&inspector), json!({
        "diagnostic": fault(failure), "inspector_action": format!("ScriptReloadSource_{}", slot.slot_id), "inspector_argv": inspector,
        "console_action": "ConsoleOpenIdeBtn", "console_argv": console, "same_diagnostic": same_diagnostic,
    }));
    if report.capture_hr02 && replay.case == "replay-rejected" {
        capture::rejection(report, replay, slot.entity, slot.slot_id);
    }
}

fn applied(replay: &mut Replay, before: [u64; 3], pending: &ScriptReloadReceipt, step: u64, recovered: bool) -> [u64; 3] {
    let rows = replay.status();
    let matching: Vec<_> = rows.iter().filter(|row| matches!(row.state, ScriptReloadState::Applied { .. })).collect();
    assert_eq!(matching.len(), 1, "one published group at F{step}: {rows:?}");
    let row = matching[0];
    assert_eq!((row.session, row.fingerprint, row.fixed_step), (pending.session, pending.fingerprint, step));
    let current = replay.generations();
    assert_eq!(current, [before[0] + 1, before[0] + 1, before[2]], "one A/B publication at F{step}; U stays live");
    let mut slots = row.slots.iter().map(|slot| slot.slot.slot_id).collect::<Vec<_>>();
    slots.sort_unstable();
    assert_eq!(slots, [11, 12]);
    let ScriptReloadState::Applied { generation, recovered: did_recover, retirement_faults } = &row.state else { unreachable!() };
    assert_eq!((*generation, *did_recover), (current[0], recovered));
    let retired = retirement_faults.iter().map(|error| (error.slot.unwrap().slot_id, error.stage)).collect::<Vec<_>>();
    assert_eq!(retired, [(12, ScriptReloadStage::RetireDisable), (12, ScriptReloadStage::RetireDestroy),
        (11, ScriptReloadStage::RetireDisable), (11, ScriptReloadStage::RetireDestroy)], "fixed fixture logs are rejected by the read-only retirement guard");
    current
}

fn verify(report: &mut Report) {
    let mut control = Replay::open(report, "HR05-control");
    control.play();
    control.tick();
    report.checkpoint(&mut control, "cold_rev1_f1");
    control.tick();
    report.checkpoint(&mut control, "initial_f2");
    let clock_f2 = control.animation();
    control.tick();
    report.checkpoint(&mut control, "old_f3");
    let clock_f3 = control.animation();
    control.state.exit_play_mode(&mut control.app);

    for case in ["syntax-error", "init-throws", "replay-rejected"] {
        let mut replay = Replay::open(report, case);
        replay.play();
        replay.tick();
        replay.tick();
        report.checkpoint(&mut replay, "initial_f2");
        let initial = replay.generations();
        assert_eq!(replay.animation(), clock_f2);
        replay.revision(2, 10);
        let pending = replay.pending();
        replay.tick();
        report.checkpoint(&mut replay, "applied_f3");
        let rev2 = applied(&mut replay, initial, &pending, 3, false);
        assert_eq!(replay.animation(), clock_f3);
        assert_eq!(replay.logs("HR event "), ["HR event A slot=11 rev=1 marker=F2 tick=2", "HR event A slot=11 rev=2 marker=F3 tick=3"]);
        let b = fs::read_to_string(replay.path("B.ts")).unwrap();
        let a = fs::read_to_string(replay.path("A.js")).unwrap();
        let failure = if case == "syntax-error" {
            replay.edit("step.ts", "export const revision: number = 3;\nexport const delta: = ;\n");
            ""
        } else {
            let line = if case == "init-throws" { "throw new Error('HR injected B.onStart');" } else { "ctx.replayAnimation(ctx.findEntityByName('A'));" };
            replay.edit("A.js", a.replacen("onStart(ctx) {", "onStart(ctx) { ctx.setPosition(ctx.entity, [999, 999, 999]); ctx.log.info('HR candidate-only A');", 1));
            replay.edit("B.ts", b.replacen("onStart(ctx: ScriptContext): void {", &format!("onStart(ctx: ScriptContext): void {{ {line}"), 1));
            replay.revision(3, 100);
            if case == "init-throws" { "HR injected B.onStart" } else { "operation is not supported in a reload host batch" }
        };
        let candidate = replay.pending();
        let lifecycle = replay.logs("HR life ");
        replay.tick();
        report.checkpoint(&mut replay, "rejected_f4");
        let rejected = replay.status();
        let row = rejected.iter().find(|row| row.fingerprint == candidate.fingerprint).expect("failure receipt for candidate");
        let ScriptReloadState::Rejected(error) = &row.state else { panic!("{row:?}"); };
        if case == "syntax-error" {
            assert_eq!(error.stage, ScriptReloadStage::Source);
            rejected_navigation(report, &mut replay, error, "step.ts", 2, 21);
        } else {
            assert_eq!((error.stage, error.slot.map(|slot| slot.slot_id)), (ScriptReloadStage::Start, Some(12)));
            assert!(error.fault.message.contains(failure), "{error:?}");
            if case == "replay-rejected" {
                assert!(error.fault.stack_trace.contains("at replayAnimation (eval_script:") && error.fault.stack_trace.contains("at onStart ("), "{error:?}");
            }
            rejected_navigation(report, &mut replay, error, "B.ts", 12, if case == "init-throws" { 49 } else { 63 });
        }
        assert_eq!(replay.logs("HR life "), lifecycle, "failed candidate must not retire or publish lifecycle logs");
        assert!(replay.logs("HR candidate-only A").is_empty());
        assert_eq!(replay.generations(), rev2);
        me_script::drain_script_reload_receipts(&mut replay.app.world);
        replay.edit("step.ts", fs::read(replay.path("step.ts")).unwrap());
        script_hot_reload::focus_changed(&mut replay.state);
        replay.quiet();
        assert!(!me_script::drain_script_reload_receipts(&mut replay.app.world).iter().any(|row| matches!(row.state, ScriptReloadState::Rejected(_))), "repeated failure fingerprint must not publish a second diagnosis");

        replay.edit("A.js", a);
        replay.edit("B.ts", b);
        for delta in [20, 50, 100, 100] { replay.revision(3, delta); replay.poll(); }
        let repaired = replay.pending();
        replay.tick();
        report.checkpoint(&mut replay, "recovered_f5");
        let rev3 = applied(&mut replay, rev2, &repaired, 5, true);
        let same = fs::read(replay.path("step.ts")).unwrap();
        let source_hash = blake3::hash(&same);
        replay.edit("step.ts", same);
        script_hot_reload::focus_changed(&mut replay.state);
        replay.quiet();
        replay.tick();
        let (_, evidence) = replay.frame();
        assert_eq!(blake3::hash(&fs::read(replay.path("step.ts")).unwrap()), source_hash);
        report.write(json!({"case": case, "checkpoint": "same-fingerprint", "source_blake3": source_hash.to_hex().as_str(), "fingerprint": receipt(&repaired)["fingerprint"], "commits": 0, "observed": evidence}));
        assert_eq!(replay.generations(), rev3, "identical bytes must cause zero publications");
        assert!(!replay.status().iter().any(|row| row.fixed_step == 6 && matches!(row.state, ScriptReloadState::Applied { .. })));
        replay.state.exit_play_mode(&mut replay.app);
    }
}

fn dependency_changes(report: &mut Report) {
    let mut replay = Replay::open(report, "HR04-dependency");
    replay.play();
    replay.tick();
    replay.tick();
    let initial = replay.generations();
    let saved = replay.project.join("step.ts.saved");
    fs::rename(replay.path("step.ts"), &saved).unwrap();
    let started = Instant::now();
    loop {
        replay.poll();
        if replay.status().iter().any(|row| matches!(row.state, ScriptReloadState::Pending(_) | ScriptReloadState::Rejected(_))) { break; }
        assert!(started.elapsed() < DEADLINE, "missing dependency observation deadline");
        thread::sleep(Duration::from_millis(10));
    }
    replay.tick();
    report.checkpoint(&mut replay, "old_f3");
    assert!(replay.status().iter().any(|row| matches!(&row.state, ScriptReloadState::Rejected(error) if error.stage == ScriptReloadStage::Source)));
    assert_eq!(replay.generations(), initial);
    fs::rename(saved, replay.path("step.ts")).unwrap();
    script_hot_reload::focus_changed(&mut replay.state);
    replay.quiet();
    replay.tick();
    report.checkpoint(&mut replay, "restored_f4");
    assert_eq!(replay.generations(), initial);
    replay.edit("extra.ts", "export const extraDelta: number = 10;\n");
    replay.edit("step.ts", "import { extraDelta } from './extra.ts';\nexport const revision: number = 2;\nexport const delta: number = extraDelta;\n");
    let pending = replay.pending();
    replay.tick();
    report.checkpoint(&mut replay, "new_dependency_f5");
    applied(&mut replay, initial, &pending, 5, false);
    replay.state.exit_play_mode(&mut replay.app);

    let mut legacy = Replay::open(report, "HR04-global");
    let a = fs::read_to_string(legacy.path("A.js")).unwrap();
    legacy.edit("A.js", format!("import './Legacy.js';\n{a}"));
    let manifest = legacy.project.join("meproject.ron");
    let authored = fs::read_to_string(&manifest).unwrap();
    edit(&manifest, authored.replacen("    startup_scene:", &format!("    script_entry: \"{PACK}/Scripts/Legacy.js\",\n    startup_scene:"), 1));
    legacy.play();
    legacy.tick();
    legacy.tick();
    let initial = legacy.generations();
    legacy.revision(2, 10);
    legacy.pending();
    legacy.tick();
    report.checkpoint(&mut legacy, "old_f3");
    assert_eq!(legacy.generations(), initial);
    assert!(legacy.status().iter().any(|row| matches!(&row.state, ScriptReloadState::Rejected(error) if error.stage == ScriptReloadStage::SharedGlobal)));
    legacy.state.exit_play_mode(&mut legacy.app);
}

fn manual_step(report: &mut Report) {
    let mut replay = Replay::open(report, "HR06-editor-step");
    replay.play();
    replay.tick();
    replay.tick();
    let initial = replay.generations();
    replay.state.toggle_pause();
    replay.revision(2, 10);
    let pending = replay.pending();
    report.write(json!({"case": replay.case, "checkpoint": "editor-paused", "reload": receipt(&pending)}));
    assert!(matches!(pending.state, ScriptReloadState::Pending(me_script::ScriptReloadPendingReason::Gate(me_script::ScriptReloadGate::EditorPaused))));
    replay.state.step_play_frame(&mut replay.app);
    replay.poll();
    crate::script_ui::consume_diagnostics(&mut replay.state, &mut replay.app);
    report.checkpoint(&mut replay, "old_f3");
    assert_eq!(replay.generations(), initial);
    replay.state.toggle_pause();
    replay.tick();
    let (actual, evidence) = replay.frame();
    report.write(json!({"case": replay.case, "checkpoint": "resumed-f4", "values": actual, "observed": evidence}));
    assert_eq!(actual, [4, 13, 2, 2, 1, 4, 1, 1, 10, 2]);
    applied(&mut replay, initial, &pending, 4, false);
    replay.state.exit_play_mode(&mut replay.app);
}
