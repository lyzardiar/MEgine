//! Fixed local operations. Neither prompts nor editor handles enter a worker.
use super::{EditorState, Pending, StepOutcome};
use me_project::{PROJECT_FILE, Project, ProjectManifest, open_plain_single_link_file, pin_plain_directory};
use std::{io::Read, path::Path, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}, thread};

type Report = Result<String, String>;

pub(crate) struct Job {
    stop: Arc<AtomicBool>,
    result: mpsc::Receiver<Report>,
}

impl Drop for Job {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
}

#[derive(Clone, Copy)]
pub(crate) enum Check { Project, Approvals }

pub(crate) fn submit(state: &mut EditorState, prompt: &str) -> Option<Result<(), String>> {
    let prompt = prompt.trim();
    let command = prompt.strip_prefix('/')?.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
    let check = match command {
        "check" => Check::Project,
        "replay" => Check::Approvals,
        _ => return None,
    };
    if prompt.len() != command.len() + 1 { return Some(Err("Use /check or /replay without arguments.".into())); }
    Some(start(state, check))
}

pub(crate) fn start(state: &mut EditorState, check: Check) -> Result<(), String> {
    let code = &state.agent.ui.code;
    if code.setup || code.model.is_some() || code.copilot.is_some() { return Err("Choose Local tools for /check or /replay.".into()); }
    if state.is_playing || state.agent_busy() { return Err("Stop Play or finish the current request first.".into()); }
    let root = state.project_root.clone();
    let assets = state.assets_root.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let cancelled = stop.clone();
    let (send, result) = mpsc::channel();
    thread::Builder::new().name("chat-local-check".into()).stack_size(8 * 1024 * 1024).spawn(move || {
        let report = match check {
            Check::Project => project(&root, &assets, &cancelled),
            #[cfg(any(test, feature = "qa-harness"))]
            Check::Approvals => crate::headless::replay_chat_approval(Some(&root), &cancelled),
            #[cfg(not(any(test, feature = "qa-harness")))]
            Check::Approvals => Err("Approval replay requires building me-editor with --features qa-harness.".into()),
        };
        if !cancelled.load(Ordering::Relaxed) { let _ = send.send(report); }
    }).map_err(|_| "Could not start the local check.")?;
    state.agent.ui.code.check = Some(Pending::new(state, Job { stop, result }));
    state.agent.ui.code.report = None;
    state.agent.ui.history_page = 0;
    state.agent.ui.status = match check {
        Check::Project => "Checking the current project (read-only)…",
        Check::Approvals => "Replaying approvals in an isolated CPU scene…",
    }.into();
    Ok(())
}

pub(crate) fn poll(state: &mut EditorState) -> StepOutcome {
    let Some(job) = &state.agent.ui.code.check else { return StepOutcome::Idle };
    let result = match job.task.result.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return StepOutcome::Idle,
        Err(mpsc::TryRecvError::Disconnected) => Err("Local check stopped unexpectedly.".into()),
    };
    state.agent.ui.code.check = None;
    // Keep diagnostics outside saved history and future model prompts.
    state.agent.ui.code.report = Some(Pending::new(state, result));
    state.agent.ui.status.clear();
    state.agent.ui.history_page = 0;
    StepOutcome::Completed
}

pub(crate) fn report(state: &EditorState) -> Option<&Report> {
    state.agent.ui.code.report.as_ref().filter(|report| report.current(state)).map(|report| &report.task)
}

pub(crate) fn local_directory(path: &Path) -> bool {
    if !path.is_absolute() || path.components().any(|part| part == std::path::Component::ParentDir) { return false; }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let Some(Component::Prefix(prefix)) = path.components().next() else { return false };
        let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else { return false };
        let volume = [drive as u16, b':' as u16, b'\\' as u16, 0];
        // SAFETY: volume is a terminated UTF-16 drive root. Allow removable, fixed, optical and RAM drives.
        let kind = unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(volume.as_ptr()) };
        if !matches!(kind, 2 | 3 | 5 | 6) { return false; }
    }
    true
}

// Let the scene catalog resolve moved GUIDs and missing files. Reject linked inputs first.
fn plain_reference(path: &Path) -> Result<(), String> {
    match open_plain_single_link_file(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Expected a regular project file without links.".into()),
    }
}

fn project(root: &Path, assets: &Path, stop: &AtomicBool) -> Report {
    const LIMIT: u64 = 1024 * 1024;
    let check = || if stop.load(Ordering::Relaxed) { Err("Check cancelled.") } else { Ok(()) };
    check()?;
    if !local_directory(root) { return Err("Open a local project first.".into()); }
    let mut bytes = Vec::new();
    open_plain_single_link_file(&root.join(PROJECT_FILE)).and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|_| "Cannot read a regular meproject.ron in the current project.")?;
    if bytes.len() as u64 > LIMIT { return Err("meproject.ron exceeds 1 MiB.".into()); }
    let manifest = ProjectManifest::from_ron_bytes(&bytes).map_err(|error| format!("meproject.ron · {}", error.code))?;
    check()?;
    let _root = pin_plain_directory(root).map_err(|_| "Invalid project directory.")?;
    if me_project::asset_mount(root) != assets { return Err("The asset mount does not match the current project.".into()); }
    let flat = assets == root;
    let _assets = pin_plain_directory(&root.join(if flat { "scenes" } else { "assets" })).map_err(|_| "Invalid project asset directory.")?;
    let root = root.canonicalize().map_err(|_| "Cannot resolve the current project.")?;
    let project = Project { assets: if flat { root.clone() } else { root.join("assets") }, root, manifest };
    let manifest = &project.manifest;
    for scene in std::iter::once(&manifest.startup_scene).chain(manifest.scenes.iter().flatten().map(|entry| &entry.path)) {
        check()?;
        let relative = me_project::relative_path(Path::new(scene)).map_err(|_| "Invalid scene path in meproject.ron.")?;
        let path = project.root.join(if flat { relative.strip_prefix("assets").unwrap_or(&relative) } else { relative.as_path() });
        plain_reference(&path)?;
        plain_reference(&me_asset::AssetMeta::sidecar_path(&path))?;
    }
    check()?;
    let scenes = project.scene_list().map_err(|error| format!("Scene list · {}", error.code))?;
    scenes.catalog.startup().map_err(|error| format!("Startup scene · {}", error.code))?;
    if let Some((_, issue)) = scenes.issues.iter().find(|(enabled, issue)| *enabled && (project.manifest.scenes.is_some() || issue.code != "SceneMetaMissing")) {
        return Err(format!("Enabled scene · {}", issue.code));
    }
    check()?;
    let script = if manifest.script_entry.is_empty() { "no script entry" } else {
        let entry = me_project::relative_path(Path::new(&manifest.script_entry)).map_err(|_| "Invalid script entry in meproject.ron.")?;
        plain_reference(&project.root.join(entry))?;
        if let Some(error) = project.script_warning() { return Err(format!("Script entry · {}", error.code)); }
        "script entry found"
    };
    let mut data = 0;
    me_asset::project_data::visit(&project.root, |_, _, _, _| {
        if stop.load(Ordering::Relaxed) { return Err(std::io::Error::from(std::io::ErrorKind::Interrupted).into()); }
        data += 1;
        Ok(())
    }).map_err(|_| "Check assets/Data content and .meta files.")?;
    check()?;
    let warning = scenes.warnings.first().map_or(String::new(), |issue| format!(" · first: {}", issue.code));
    Ok(format!("Project check (read-only) · manifest OK · {script} · {} enabled scene(s) · {data} indexed data file(s) · {} warning(s){warning}", scenes.catalog.enabled().len(), scenes.warnings.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{Config, attach, messages, tests::editor};
    use std::fs;

    #[test]
    fn project_check_uses_only_the_open_project_and_leaves_no_files() {
        let (stage, state, _) = editor("unsent code");
        let root = stage.path();
        let manifest = root.join(PROJECT_FILE);
        let source = r#"(name:"Checks",engine_version:"1.0.0",startup_scene:"assets/Test.mscene.ron")"#;
        fs::write(&manifest, source).unwrap();
        let check = || project(root, &state.assets_root, &AtomicBool::default());
        assert!(check().unwrap_err().contains("SceneFileMissing"));
        let scene = state.assets_root.join("Test.mscene.ron");
        fs::write(&scene, "()").unwrap();
        assert!(check().unwrap().contains("1 enabled scene"));
        assert_eq!(fs::read_to_string(&manifest).unwrap(), source);
        assert_eq!(fs::read_to_string(scene).unwrap(), "()");
        assert_eq!(fs::read_dir(&state.assets_root).unwrap().count(), 2);
        assert!(project(root, root, &AtomicBool::default()).is_err());
        assert!(project(root, &state.assets_root, &AtomicBool::new(true)).unwrap_err().contains("cancelled"));
        fs::write(&manifest, source.replace("assets/Test", "../Test")).unwrap();
        assert!(check().unwrap_err().contains("InvalidManifest"));
        fs::write(&manifest, source.replace("startup_scene:", r#"script_entry:"assets/missing.js",startup_scene:"#)).unwrap();
        assert!(check().unwrap_err().contains("ScriptEntryMissing"));
        fs::write(&manifest, source).unwrap();
        fs::hard_link(state.assets_root.join("script.js"), state.assets_root.join("Test.mscene.ron.meta")).unwrap();
        assert!(check().unwrap_err().contains("without links"));
    }

    #[test]
    fn slash_check_reports_locally_without_writing_saved_chat_or_touching_the_scene() {
        let (stage, mut state, _) = editor("unsent");
        let mut app = me_app::App::new();
        state.bind_native_chat_history();
        state.toggle_chat_drawer();
        state.toggle_chat_history();
        state.toggle_chat_drawer();
        let history = stage.path().join("Library/EditorChat/sessions-v1.json");
        let saved = fs::read(&history).unwrap();
        state.agent.draft = "another draft".into();
        state.agent.orchestrator.sessions.active_mut().mode = me_agent::AgentMode::Plan;
        assert!(state.submit_agent_prompt(" /check ".into(), &mut app, None));
        assert!(!state.submit_agent_prompt("/replay".into(), &mut app, None));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while state.step_agent_if_running(&mut app, None) == StepOutcome::Idle {
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(report(&state).unwrap().as_ref().unwrap_err().contains("meproject.ron"));
        assert!(!state.agent_busy() && !state.scene_dirty);
        assert_eq!(state.agent.draft, "another draft");
        assert_eq!(fs::read(history).unwrap(), saved);
        assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
        state.project_root.push("another");
        assert!(report(&state).is_none());
        assert_eq!(state.step_agent_if_running(&mut app, None), StepOutcome::Idle);
        assert!(state.agent.ui.code.report.is_none());
    }

    #[test]
    fn checks_reject_arguments_play_and_remote_providers_before_dispatch() {
        let (_stage, mut state, _) = editor("one");
        let mut app = me_app::App::new();
        for prompt in ["/check ../other", "/replay --project other", "/check\n/spawn cube", "/replay | echo", "/check;spawn", "/replay=other"] {
            assert!(!state.submit_agent_prompt(prompt.into(), &mut app, None));
            assert!(state.agent.ui.status.contains("without arguments"));
        }
        state.is_playing = true;
        assert!(!state.submit_agent_prompt("/replay".into(), &mut app, None));
        state.is_playing = false;
        state.agent.ui.code.model = Some(Config::new("http://127.0.0.1:1/v1", "test").unwrap());
        assert!(!state.submit_agent_prompt("/check".into(), &mut app, None));
        state.agent.ui.code.model = None;
        state.agent.ui.code.copilot = Some(Default::default());
        assert!(!state.submit_agent_prompt("/replay".into(), &mut app, None));
        assert!(state.agent.ui.status.contains("Local tools"));
        assert!(!state.submit_agent_prompt("/scene spawn".into(), &mut app, None));
        assert!(state.agent.ui.status.contains("disabled in GitHub Copilot"));
        assert!(!state.agent_busy() && state.agent.orchestrator.sessions.active().turns.is_empty());
    }

    #[test]
    fn switched_project_drops_scene_approval_before_the_next_tick() {
        let (_stage, mut state, _) = editor("one");
        let mut app = me_app::App::new();
        state.agent.orchestrator.sessions.active_mut().mode = me_agent::AgentMode::Edit;
        assert!(state.submit_agent_prompt("/spawn cube".into(), &mut app, None));
        let id = state.agent.ui.approval.as_ref().unwrap().id;
        let turns = state.agent.orchestrator.sessions.active().turns.len();
        state.project_root.push("another");
        state.approve_agent(id, &mut app, None);
        assert!(!state.agent_busy() && !state.scene_dirty && state.agent.ui.approval.is_none());
        assert_eq!(state.agent.orchestrator.sessions.active().turns.len(), turns);
    }

    #[test]
    fn queued_result_is_private_and_discarded_on_cancel_project_mount_or_session_change() {
        for action in ["finish", "cancel", "project", "assets", "session", "play"] {
            let (_stage, mut state, _) = editor("one");
            let mut app = me_app::App::new();
            attach(&mut state);
            state.agent.draft = "next draft".into();
            let stop = Arc::new(AtomicBool::new(false));
            let (send, result) = mpsc::channel();
            send.send(Ok("private diagnostic".to_owned())).unwrap();
            state.agent.ui.code.check = Some(Pending::new(&state, Job { stop: stop.clone(), result }));
            match action {
                "cancel" => state.cancel_agent("Stop"),
                "project" => state.project_root.push("other"),
                "assets" => state.assets_root.push("other"),
                "session" => { state.agent.orchestrator.sessions.new_session("other"); }
                "play" => state.is_playing = true,
                _ => {}
            }
            let outcome = state.step_agent_if_running(&mut app, None);
            if action == "finish" {
                assert_eq!(outcome, StepOutcome::Completed);
                assert_eq!(state.agent.ui.code.report.as_ref().unwrap().task.as_deref(), Ok("private diagnostic"));
                assert!(messages(&state, "next").iter().all(|(_, text)| !text.contains("private diagnostic")));
            } else {
                assert_eq!(outcome, if action == "cancel" { StepOutcome::Idle } else { StepOutcome::Cancelled });
                assert!(state.agent.ui.code.report.is_none());
            }
            assert!(stop.load(Ordering::Relaxed) && !state.agent_busy());
            assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
            assert_eq!(state.agent.ui.code.context.len(), 1);
            assert_eq!(state.agent.draft, "next draft");
        }
    }
}
