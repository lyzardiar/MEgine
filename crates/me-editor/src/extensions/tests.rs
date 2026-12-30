use super::*;
use std::fs;

struct Editor {
    state: EditorState,
    app: App,
    root: me_project::StagingDir,
}

impl Editor {
    fn new() -> Self {
        let root = me_project::StagingDir::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let project = root.path().join("Game");
        let assets = project.join("assets");
        fs::create_dir_all(&assets).unwrap();
        let mut state = EditorState::for_project(project, assets);
        let mut app = crate::build_editor_app(true);
        use_directory(&mut state, root.path().join("User"));
        open(&mut state, &mut app);
        Self { state, app, root }
    }
    fn manager(&self) -> &Manager { self.state.tools.extensions.as_deref().unwrap() }
    fn action(&mut self, id: &str) { command(id, &mut self.state, &self.app); }
    fn source(&self, id: &str, api: u32, permissions: &[&str], js: &str) -> PathBuf {
        let path = self.root.path().join(id);
        fs::create_dir_all(&path).unwrap();
        let manifest = serde_json::json!({"id":id, "name":"Test", "command":"Report", "version":"1.0.0", "api":api, "permissions":permissions});
        fs::write(path.join("extension.json"), manifest.to_string()).unwrap();
        fs::write(path.join("main.js"), js).unwrap();
        path
    }
    fn install(&mut self, path: PathBuf) {
        self.action("ExtensionInstall");
        poll_with_picker(&mut self.state, || Ok(Some(path)));
        poll_with_picker(&mut self.state, || panic!("installer opened twice"));
    }
    fn enable(&mut self) {
        self.action("ExtensionEnable");
        assert!(!self.manager().enabled() && self.manager().confirm == Some(Confirm::Enable));
        self.action("ExtensionConfirm");
        assert!(self.manager().enabled(), "{}", self.manager().message);
    }
}

#[test]
fn no_execution_before_run_and_permissions_are_independent() {
    let mut editor = Editor::new();
    editor.state.select_by_name(&mut editor.app, "HeroSphere");
    let entity = editor.state.selected.unwrap();
    let transform = *editor.app.world.get::<me_ecs::LocalTransform>(entity).unwrap();
    let console = editor.state.console_checkpoint();
    editor.install(editor.source("plain", 1, &[], "function run(c) { return JSON.stringify(c); }"));
    editor.action("ExtensionRun");
    assert!(!editor.manager().enabled());
    editor.enable();
    editor.action("ExtensionRun");
    assert_eq!(editor.manager().message, r#"{"api":1}"#);
    editor.install(editor.source("selection", 1, &["selection.read"], "function run(c) { c.selection[0].local.scale[0]=666; return c.selection[0].name; }"));
    editor.enable();
    editor.action("ExtensionRun");
    assert_eq!(editor.manager().message, "HeroSphere");
    assert_eq!(editor.state.selected, Some(entity));
    assert_eq!(editor.app.world.get::<me_ecs::LocalTransform>(entity), Some(&transform));
    assert_eq!(editor.state.console_checkpoint(), console);
    editor.install(editor.source("log", 1, &["console.write"], r#"function run(c) { return typeof c.selection + '\nmessage'; }"#));
    editor.enable();
    assert_eq!(editor.state.console_checkpoint(), console);
    editor.action("ExtensionRun");
    assert_eq!(editor.state.console_checkpoint(), console + 1);
    assert_eq!(editor.state.console_logs.back().unwrap().message, "[log] undefined message");
    editor.action("ExtensionDisable");
    editor.action("ExtensionRun");
    assert_eq!(editor.state.console_checkpoint(), console + 1);
}

#[test]
fn selection_is_bounded_and_preserves_local_values_and_order() {
    let mut editor = Editor::new();
    editor.state.select_entity(None, &mut editor.app);
    for i in 0..38 {
        let object = editor.app.world.spawn((me_scene::SceneName(format!("item{i}{}", "雪".repeat(140))), me_ecs::LocalTransform::default())).id();
        editor.state.pick_object(&mut editor.app, Some(object), crate::state::FocusPanel::Hierarchy, true, false);
    }
    let input = context(&editor.state, &editor.app, true);
    assert!(input.len() <= 64 * 1024);
    let parsed: serde_json::Value = serde_json::from_str(&input).unwrap();
    assert_eq!(parsed["selectionCount"], 38);
    let selection = parsed["selection"].as_array().unwrap();
    assert_eq!(selection.len(), 32);
    assert!(selection[31]["name"].as_str().unwrap().starts_with("item31"));
    assert_eq!(selection[0]["name"].as_str().unwrap().chars().count(), 128);
    assert_eq!(selection[0]["local"]["scale"], serde_json::json!([1.0, 1.0, 1.0]));
    assert_eq!(selection[0]["local"]["rotation"], serde_json::json!([0.0, 0.0, 0.0, 1.0]));
}

#[test]
fn incompatible_packages_and_failing_commands_never_disable_other_extensions() {
    let mut editor = Editor::new();
    editor.install(editor.source("invalid", 2, &[], "throw 'incompatible';"));
    editor.action("ExtensionsResult::text");
    editor.action("ExtensionPrev");
    editor.action("ExtensionNext");
    assert!(editor.manager().error && editor.manager().message.contains("API 2"));
    assert_eq!(editor.manager().len(), 0);
    editor.install(editor.source("ok", 1, &[], "function run() { return 'ready'; }"));
    editor.enable();
    for (id, js, message) in [("broken", "throw 'source failed';", "source failed"), ("timeout", "function run() { while (true) {} }", "exceeded")] {
        editor.install(editor.source(id, 1, &["console.write"], js));
        assert!(!editor.manager().error);
        editor.enable();
        let before = editor.state.console_checkpoint();
        editor.action("ExtensionRun");
        assert!(editor.manager().error && editor.manager().message.contains(message), "{}", editor.manager().message);
        assert!(!editor.manager().enabled());
        assert_eq!(editor.state.console_checkpoint(), before);
        editor.action("ExtensionRemove");
        editor.action("ExtensionConfirm");
        editor.action("ExtensionRun");
        assert_eq!(editor.manager().message, "ready");
    }
}

#[test]
fn changed_installations_revoke_pending_confirmations_and_existing_grants() {
    let mut editor = Editor::new();
    let original = editor.source("existing", 1, &[], "function run() { return 'old'; }");
    editor.install(original.clone());
    editor.enable();
    let user = editor.root.path().join("User");
    let mut other = Registry::load(&user, &editor.state.project_root).unwrap();
    other.remove(0).unwrap();
    other.install(&original).unwrap();
    editor.action("ExtensionRun");
    assert!(editor.manager().error && !editor.manager().ready() && editor.manager().grants.is_empty());
    editor.action("ExtensionReload");
    assert!(!editor.manager().enabled());
    editor.enable();
    other.remove(0).unwrap();
    other.install(&editor.source("existing", 1, &[], "function run() { return 'replaced'; }")).unwrap();
    editor.action("ExtensionRun");
    assert!(editor.manager().error && !editor.manager().ready() && editor.manager().grants.is_empty());
    editor.action("ExtensionReload");
    assert!(!editor.manager().enabled());
    editor.action("ExtensionEnable");
    other.remove(0).unwrap();
    editor.action("ExtensionConfirm");
    assert!(!editor.manager().ready() && editor.manager().grants.is_empty());
    editor.action("ExtensionDetails");
    assert!(editor.manager().details.is_some());
    editor.action("ExtensionReload");
    assert!(!editor.manager().ready());
    editor.action("ExtensionBack");
    editor.action("ExtensionReload");
    assert!(editor.manager().ready() && editor.manager().len() == 0);
}

#[test]
fn picker_cancel_close_and_project_switch_do_not_replay_requests_or_grants() {
    let mut editor = Editor::new();
    editor.action("ExtensionInstall");
    poll_with_picker(&mut editor.state, || Ok(None));
    assert!(!editor.manager().error && !editor.root.path().join("User").exists());
    editor.action("ExtensionInstall");
    editor.action("CloseModalBtn");
    poll_with_picker(&mut editor.state, || panic!("manager closed"));
    open(&mut editor.state, &mut editor.app);
    editor.install(editor.source("once", 1, &[], "function run() { return 'ran'; }"));
    editor.enable();
    editor.action("ExtensionClose");
    open(&mut editor.state, &mut editor.app);
    assert!(editor.manager().enabled());
    let directory = editor.root.path().join("User");
    use_directory(&mut editor.state, directory);
    assert_eq!(editor.manager().len(), 1);
    assert!(!editor.manager().enabled());
    editor.enable();
    editor.state.project_root = editor.root.path().join("next-project");
    editor.action("ExtensionRun");
    assert!(editor.state.tools.extensions.is_none());
    assert_eq!(editor.state.active_modal, ActiveModal::None);
}

#[test]
fn upgrade_and_rollback_revoke_only_the_selected_grant_after_success() {
    let mut editor = Editor::new();
    let unrun = "throw new Error('version management must not execute scripts');";
    editor.install(editor.source("other", 1, &[], unrun));
    editor.enable();
    let old = editor.source("versioned", 1, &["selection.read"], unrun);
    editor.install(old.clone());
    editor.enable();
    let checkpoint = editor.state.console_checkpoint();
    let candidate = editor.source("versioned", 1, &["console.write"], unrun);
    editor.action("ExtensionUpgrade");
    poll_with_picker(&mut editor.state, || Ok(Some(candidate.clone())));
    assert!(editor.manager().error && editor.manager().enabled());
    assert!(editor.manager().previous().is_none());

    let manifest = candidate.join("extension.json");
    let next_manifest = fs::read_to_string(&manifest).unwrap().replace("1.0.0", "2.0.0");
    fs::write(&manifest, next_manifest).unwrap();
    editor.action("ExtensionUpgrade");
    poll_with_picker(&mut editor.state, || Ok(Some(candidate)));
    assert!(!editor.manager().error && !editor.manager().enabled());
    assert_eq!(editor.manager().current().unwrap().manifest.permissions, ["console.write"]);
    assert!(editor.manager().grants.contains("other"));
    editor.enable();

    editor.action("ExtensionRollback");
    assert!(editor.manager().confirm == Some(Confirm::Rollback));
    editor.action("ExtensionCancel");
    assert!(editor.manager().enabled());
    editor.action("ExtensionRollback");
    editor.action("ExtensionConfirm");
    assert!(!editor.manager().error && !editor.manager().enabled());
    assert_eq!(editor.manager().current().unwrap().manifest.permissions, ["selection.read"]);
    assert!(editor.manager().previous().is_none());
    assert!(editor.manager().grants.contains("other"));
    assert_eq!(editor.state.console_checkpoint(), checkpoint);
    editor.enable();
}
