mod authoring;

#[path = "script_priority_replay.rs"]
mod replay;

use crate::{script_hot_reload, state::EditorState};
use me_app::App;
use me_script::{ScriptHost, ScriptReloadReceipt, ScriptReloadStage, ScriptReloadState, script_reload_status};
use replay::{BIN_SCENE, FIXTURE, H, Host, LEGACY_RON, LEGACY_SCENE, Log, RON_SCENE, Report, SHARED_SOURCE, dispatch, expect};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}, thread, time::{Duration, Instant}};

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-script-execution-priority") else { return false; };
    assert!(args.iter().any(|arg| arg == "--nographics"), "script priority verification requires --nographics");
    let path = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).expect("script priority report directory");
    let output = Path::new(path);
    fs::create_dir_all(output).unwrap();
    let run = output.canonicalize().unwrap().join(format!("run-{}", me_project::unique_id().unwrap()));
    fs::create_dir(&run).unwrap();
    let capture = args.iter().any(|arg| arg == "--capture-script-execution-priority");
    verify(&run, capture);
    println!("Script execution priority Editor PASS {}", run.display());
    true
}

fn verify(run: &Path, capture: bool) {
    let cooked = run.join("cooked-rev1");
    stage(&cooked, 1);
    stage(&run.join("cooked-rev2"), 2);
    let mut report = Report::create(run, "editor", &cooked);
    replay::shared_cases(&mut report, 1, |scene| {
        let scene = if scene == LEGACY_SCENE { LEGACY_RON } else { scene };
        Box::new(Editor::open(&cooked, scene))
    });

    let author = run.join("author");
    stage(&author, 1);
    authoring::verify(&mut report, Editor::open(&author, RON_SCENE), run, capture);
    for run_index in 1..=2 {
        for case in ["success", "syntax", "initialization", "pending-stop", "manual-resume"] {
            let session = format!("SP-05-{case}-{run_index}");
            let project = run.join(&session);
            stage(&project, 1);
            hot_reload(&mut report, Editor::open(&project, BIN_SCENE), &session, case);
        }
    }
    report.write(json!({"type": "complete", "status": "passed"}));
}

fn stage(project: &Path, revision: u32) {
    let pack = project.join(FIXTURE);
    for folder in ["Scripts", "scenes"] {
        fs::create_dir_all(pack.join(folder)).unwrap();
        for file in fs::read_dir(Path::new(FIXTURE).join(folder)).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), pack.join(folder).join(file.file_name())).unwrap();
        }
    }
    let manifest = fs::read_to_string(Path::new(FIXTURE).join("meproject.ron")).unwrap();
    fs::write(project.join("meproject.ron"), manifest.replace(RON_SCENE, BIN_SCENE)).unwrap();
    let source = fs::read_to_string(project.join(RON_SCENE)).unwrap();
    let version = me_scene::format::SCENE_SCHEMA_VERSION;
    let legacy = source.replacen(&format!("schema_version: {version},"), &format!("schema_version: {},", version - 1), 1);
    assert_ne!(legacy, source, "fixture must use the current scene schema");
    let legacy = [10, 0, -10, -20].into_iter().fold(legacy, |source, priority| source.replace(&format!("execution_priority: {priority},"), ""));
    assert!(!legacy.contains("execution_priority:"));
    fs::write(project.join(LEGACY_RON), legacy).unwrap();
    for (source, target) in [(RON_SCENE, BIN_SCENE), (LEGACY_RON, LEGACY_SCENE)] {
        let scene = me_scene::load_scene_ron(&project.join(source)).unwrap();
        me_scene::save_scene_bin(&project.join(target), &scene).unwrap();
        assert_eq!(me_scene::load_scene_bin(&project.join(target)).unwrap(), scene);
    }
    if revision == 2 {
        let path = project.join(SHARED_SOURCE);
        let source = fs::read_to_string(&path).unwrap();
        fs::write(path, source.replace("const revision = 1;", "const revision = 2;")).unwrap();
    }
}

struct Editor {
    app: App,
    state: EditorState,
    project: PathBuf,
}

impl Editor {
    fn open(project: &Path, scene: &str) -> Self {
        let mut state = EditorState::default();
        state.project_root = project.to_owned();
        state.open_project_assets_dir(project.join("assets"));
        state.game_maximize_on_play = false;
        state.console_clear_on_play = true;
        let mut app = crate::build_editor_app(true);
        state.open_scene_document(Path::new(scene), &mut app).unwrap();
        state.select_by_name(&mut app, "P");
        replay::track(&mut app);
        Self { app, state, project: project.to_owned() }
    }

    fn poll(&mut self) { script_hot_reload::poll(&mut self.state, &mut self.app); }

    fn pending(&mut self) -> ScriptReloadReceipt {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            self.poll();
            if let Some(receipt) = script_reload_status(&self.app.world).into_iter().find(|row| matches!(row.state, ScriptReloadState::Pending(_))) {
                return receipt;
            }
            assert!(Instant::now() < deadline, "never observed a pending script revision");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Host for Editor {
    fn app(&mut self) -> &mut App { &mut self.app }

    fn enter(&mut self) {
        self.state.enter_play_mode(&mut self.app);
        assert!(self.state.game_live() && self.app.world.get_non_send::<ScriptHost>().unwrap().initialization_fault().is_none());
    }

    fn frame(&mut self, dt: f32) {
        self.poll();
        assert!(self.state.game_live(), "fixture must run a normal Play frame");
        self.state.flush_game_step(&mut self.app, dt);
        self.app.tick(dt);
    }

    fn stop(&mut self) { self.state.exit_play_mode(&mut self.app); }

    fn logs(&mut self) -> Vec<Log> {
        crate::script_ui::consume_diagnostics(&mut self.state, &mut self.app);
        self.state.console_logs.drain(..).filter_map(|row| {
            let origin = row.origin?;
            let message = row.message.split_once("] ")?.1.to_owned();
            Some((origin, message))
        }).collect()
    }
}

fn write_reload(report: &mut Report, session: &str, row: &ScriptReloadReceipt) {
    report.write(json!({"type": "reload", "session": session, "reload_session": row.session.get(), "frame": row.frame, "fixed_step": row.fixed_step,
        "fingerprint": row.fingerprint.iter().map(|byte| format!("{byte:02x}")).collect::<String>(), "state": format!("{:?}", row.state),
        "slots": row.slots.iter().map(|slot| json!({ "slot_id": slot.slot.slot_id, "source": slot.script_path, "generation": slot.generation })).collect::<Vec<_>>() }));
}

fn hot_reload(report: &mut Report, mut editor: Editor, session: &str, case: &str) {
    let events = report.start(&mut editor, session, 1);
    expect(&events, "Awake:A Enable:A Awake:B Enable:B Awake:C Enable:C Awake:D Enable:D", 1);
    editor.frame(H);
    let events = report.record(&mut editor, session, "rev1", 1);
    expect(&events, "Start:C Fixed:C Start:B Fixed:B Start:D Fixed:D Start:A Fixed:A Update:C Update:B Update:D Update:A Batch", 1);

    let path = editor.project.join(SHARED_SOURCE);
    let rev1 = fs::read_to_string(&path).unwrap();
    let source = rev1.replace("const revision = 1;", "const revision = 2;");
    let source = match case {
        "syntax" => format!("{source}\nexport const = ;"),
        "initialization" => source.replace("onStart(ctx) {", "onStart(ctx) { if (this.label === 'C') throw Error('candidate C rejected');"),
        _ => source,
    };
    let temporary = path.with_extension("priority-tmp");
    fs::write(&temporary, source).unwrap();
    fs::rename(temporary, &path).unwrap();
    let pending = editor.pending();
    write_reload(report, session, &pending);

    editor.frame(H / 2.0);
    expect(&report.record(&mut editor, session, "pending-zero-step", 1), &dispatch("CBDA", 0), 1);
    assert!(script_reload_status(&editor.app.world).iter().all(|row| matches!(row.state, ScriptReloadState::Pending(_))));

    let mut commit_step = 2;
    if matches!(case, "pending-stop" | "manual-resume") {
        editor.state.toggle_pause();
        editor.state.step_play_frame(&mut editor.app);
        expect(&report.record(&mut editor, session, "paused-manual-step", 1), &dispatch("CBDA", 1), 1);
        assert!(script_reload_status(&editor.app.world).iter().all(|row| matches!(row.state, ScriptReloadState::Pending(_))));
        if case == "manual-resume" {
            editor.state.toggle_pause();
            commit_step += 1;
        } else {
            editor.stop();
            expect(&report.record(&mut editor, session, "stop", 1),
                "Disable:D Destroy:D Disable:C Destroy:C Disable:B Destroy:B Disable:A Destroy:A", 1);
            let fresh = format!("{session}-reopen");
            let mut next = Editor::open(&editor.project, BIN_SCENE);
            let events = report.start(&mut next, &fresh, 2);
            expect(&events, "Awake:A Enable:A Awake:B Enable:B Awake:C Enable:C Awake:D Enable:D", 2);
            next.frame(H);
            expect(&report.record(&mut next, &fresh, "fresh-rev2", 2),
                "Start:C Fixed:C Start:B Fixed:B Start:D Fixed:D Start:A Fixed:A Update:C Update:B Update:D Update:A Batch", 2);
            next.stop();
            expect(&report.record(&mut next, &fresh, "stop", 2),
                "Disable:D Destroy:D Disable:C Destroy:C Disable:B Destroy:B Disable:A Destroy:A", 2);
            return;
        }
    }

    editor.frame(2.0 * H);
    let events = report.record(&mut editor, session, "boundary", 1);
    let rows = script_reload_status(&editor.app.world);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    write_reload(report, session, row);
    assert_eq!(row.fingerprint, pending.fingerprint);
    assert_eq!(row.fixed_step, commit_step);
    assert_eq!(row.slots.iter().map(|slot| slot.slot.slot_id).collect::<Vec<_>>(), [41, 25]);
    let revision = if matches!(case, "success" | "manual-resume") {
        let ScriptReloadState::Applied { generation, retirement_faults, .. } = &row.state else { panic!("expected publication: {:?}", row.state); };
        assert!(*generation > 0 && retirement_faults.is_empty());
        assert!(row.slots.iter().all(|slot| slot.generation == *generation));
        expect(&events, &format!("Awake:A Enable:A Start:A Awake:C Enable:C Start:C ~Disable:C ~Destroy:C ~Disable:A ~Destroy:A {}", dispatch("CBDA", 2)), 2);
        assert!(events.iter().take(10).all(|event| event.fixed_step == commit_step && event.during_fixed_step));
        assert_eq!(events.iter().filter(|event| event.hook == "Fixed").map(|event| event.fixed_step).collect::<Vec<_>>(),
            [commit_step, commit_step, commit_step, commit_step, commit_step + 1, commit_step + 1, commit_step + 1, commit_step + 1]);
        2
    } else {
        let ScriptReloadState::Rejected(failure) = &row.state else { panic!("expected a rejected candidate: {:?}", row.state); };
        if case == "initialization" { assert_eq!(failure.stage, ScriptReloadStage::Start); }
        assert!(row.slots.iter().all(|slot| slot.generation == 0));
        expect(&events, &dispatch("CBDA", 2), 1);
        1
    };
    editor.stop();
    expect(&report.record(&mut editor, session, "stop", 1),
        "Disable:D Destroy:D Disable:C Destroy:C Disable:B Destroy:B Disable:A Destroy:A", revision);
}
