use crate::{cache_backend::{Action, Backend, Category, Completion, Health, Inspection, LockState, Phase, Request}, catalog::{Entry, Store},
    input, install::Install, shell::{self, Layout}, state::{Effect, State, Verified}};
use me_project::{EngineManifest, PROJECT_FILE, Project, ProjectError, ProjectManifest, ProjectTemplate, Role, SCHEMA_VERSION, atomic_ron, unique_id};
use me_ui::{UiNode, WidgetKind};
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}, thread, time::{Duration, Instant}};
use winit::keyboard::{Key, ModifiersState, NamedKey};

struct Fixture { root: PathBuf, projects: [PathBuf; 2], state: State }

impl Fixture {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(format!("hub-cache-ui-{}", unique_id().unwrap()));
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let mut projects = [PathBuf::new(), PathBuf::new()];
        let store = Store::new(root.join("state"));
        store.update(|catalog| {
            for (index, target) in projects.iter_mut().enumerate() {
                let name = format!("工程 {}", index + 1);
                let path = root.join(&name);
                fs::create_dir(&path).unwrap();
                let manifest = ProjectManifest { schema_version: SCHEMA_VERSION, name, engine_version: "2.0.0".into(), engine_build: None,
                    template: Some(ProjectTemplate::Canvas2D), startup_scene: "Main.mscene.ron".into(), script_entry: "".into(), scenes: None };
                atomic_ron(&path.join(PROJECT_FILE), &manifest, false).unwrap();
                fs::write(path.join("Main.mscene.ron"), b"()").unwrap();
                let project = Project::open(&path).unwrap();
                let mut entry = Entry::from_project(&project);
                entry.last_opened_at = Some(500 - index as u64);
                *target = project.root;
                catalog.entries.push(entry);
            }
            Ok(())
        }).unwrap();
        let mut state = State::new(store, true);
        wait(&mut state, |state| state.snapshot.recent.len() == 2);
        state.cache.backend = Backend { inspect, run };
        Self { root, projects, state }
    }

    fn engine(&mut self) {
        let root = self.root.join("Bound CLI");
        let manifest = EngineManifest { schema_version: SCHEMA_VERSION, engine_version: "2.0.0".into(), build_id: "ui-test".into(),
            host_os: std::env::consts::OS.into(), host_arch: std::env::consts::ARCH.into(), editor: "editor".into(), cli: "cli".into(), player: None };
        self.state.snapshot.installs.push(Verified { root: root.clone(), install: Ok(Install { root, manifest }), roles: vec![Ok("editor".into()), Ok("cli".into())] });
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.root); }
}

// These inputs verify presentation and routing. The production cache driver must separately verify disk transactions.
fn inspect(path: &Path) -> crate::cache_backend::Result<Inspection> {
    if path.join("start-slow-scan").exists() {
        fs::write(path.join("slow-scan-started"), b"").unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !path.join("release-scan").exists() && Instant::now() < deadline { thread::sleep(Duration::from_millis(3)); }
        fs::write(path.join("slow-scan-returned"), b"").unwrap();
    }
    let mode = fs::read_to_string(path.join("inspect-mode")).unwrap_or_default();
    let (health, lock, can_rollback, cache_files, quarantine_pending, quarantine_bytes) = match mode.as_str() {
        "empty" => (Health::Empty, LockState::Unlocked, false, 0, false, 0),
        "rollback" => (Health::QuarantineResidue, LockState::Unlocked, true, 0, true, 64),
        "purge" => (Health::QuarantineResidue, LockState::Unlocked, false, 0, true, 64),
        "orphan" => (Health::QuarantineResidue, LockState::Unlocked, false, 4, false, 64),
        "blocked" => (Health::ReparsePointBlocked, LockState::Unlocked, false, 4, false, 0),
        "locked" => (Health::Healthy, LockState::ActiveShared, false, 4, false, 0),
        _ => (Health::Healthy, LockState::Unlocked, false, 4, false, 0),
    };
    Ok(Inspection { ron: String::new(), health, lock, holders: vec![], can_rollback, cache_files, quarantine_pending, quarantine_bytes,
        reclaimable_bytes: cache_files * 128 + quarantine_bytes, reclaimable_files: cache_files + u64::from(quarantine_bytes > 0),
        categories: [Category { files: cache_files / 4, bytes: cache_files * 32, dirty: 0 }; 4], layouts_bytes: 120, unmanaged_bytes: 48,
        blocking_path: (health == Health::ReparsePointBlocked).then(|| "Library/Cache/sprite-atlas".into()), blocking_reason: Some("JunctionOrMountPoint".into()) })
}

fn run(store: &Store, request: &Request, cancel: &AtomicBool, phase: &dyn Fn(Phase)) -> crate::cache_backend::Result<Completion> {
    let path = &request.root;
    fs::write(path.join("submitted"), request.action.label()).unwrap();
    if path.join("readonly-test").exists() && !request.clear_readonly { return Err(ProjectError::new("ReadOnlyBlocked", "Cache file has the read-only attribute").into()); }
    if request.action == Action::Rebuild {
        phase(Phase::Cooking);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cancel.load(Ordering::Acquire) && Instant::now() < deadline { thread::sleep(Duration::from_millis(3)); }
        phase(Phase::RollingBack);
        while !path.join("finish-rollback").exists() && Instant::now() < deadline { thread::sleep(Duration::from_millis(3)); }
        let mut failure: crate::launch_runner::Failure = ProjectError::new("RebuildFailedRestored", "Mock cook drained").into();
        failure.attempt_dir = Some(store.dir.join("cache-ops/ui-test"));
        return Err(failure);
    }
    phase(Phase::Purging);
    fs::write(path.join("inspect-mode"), if request.action == Action::Rollback { "healthy" } else { "empty" }).unwrap();
    Ok(Completion { ron: String::new(), summary: "Finished test callback".into(), log_dir: None })
}

fn wait(state: &mut State, condition: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        state.poll();
        if condition(state) { return; }
        assert!(Instant::now() < deadline, "Hub callback did not settle; focus {}", state.focus);
        thread::sleep(Duration::from_millis(4));
    }
}

fn node<'a>(layout: &'a Layout, id: &str) -> &'a UiNode {
    layout.tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap_or_else(|| panic!("missing {id}"))
}

fn hit(layout: &Layout, id: &str) -> Option<String> {
    let rect = node(layout, id).computed_rect;
    layout.hit(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
}

fn text(layout: &Layout, sample: &str) -> bool {
    layout.tree.iter().any(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } | WidgetKind::Button { label: text, .. } => text.contains(sample), _ => false,
    })
}

fn click(state: &mut State, size: [u32; 2], dpi: f32, id: &str) -> Option<Effect> {
    let mut layout = shell::build(state, size, dpi, None);
    if let Some(offset) = layout.detail_scroll.as_ref().and_then(|scroll| scroll.reveal(id, state.detail_offset)) {
        state.detail_offset = offset;
        layout = shell::build(state, size, dpi, None);
    }
    let target = hit(&layout, id).unwrap_or_else(|| panic!("no hit for {id}"));
    assert_eq!(target, id);
    input::activate(state, &target)
}

#[test]
fn hub_cache_menu_confirmation_and_launch_gate() {
    let Fixture { state, projects: [root, other], .. } = &mut Fixture::new();
    let size = [840, 600];
    let catalog = fs::read(state.store.path()).unwrap();
    click(state, size, 1.0, "ProjMenu_0");
    let menu = shell::build(state, size, 1.0, None);
    assert_eq!(node(&menu, "HubRowMenu").computed_rect.width, 420.0);
    for controls in ["ProjMenuPlayer_0", "ProjMenuCache_0", "ProjMenuReveal_0", "ProjMenuRemove_0"].windows(2) {
        let index = menu.focus.iter().position(|id| id == controls[0]).unwrap();
        assert_eq!(menu.focus[index + 1], controls[1]);
    }
    click(state, size, 1.0, "ProjMenuCache_0");
    wait(state, |state| state.focus == "HubCacheCleanBtn");
    assert!(text(&shell::build(state, size, 1.0, None), "EditorLayouts 120 B"));
    assert!(!state.cache_can(Action::Rebuild));
    click(state, size, 1.0, "HubCacheCleanBtn");
    input::key(state, &shell::build(state, size, 1.0, None), &Key::Named(NamedKey::Escape), ModifiersState::empty(), None);
    assert_eq!(state.focus, "HubCacheCleanBtn");
    assert!(!root.join("submitted").exists());

    click(state, size, 1.0, "HubCacheCleanBtn");
    state.active.insert(root.clone());
    let blocked = shell::build(state, size, 1.0, None);
    assert!(!blocked.focus.iter().any(|id| id == "HubCacheConfirmGoBtn"));
    input::activate(state, "HubCacheConfirmGoBtn");
    assert!(!state.cache.is_running(root) && !root.join("submitted").exists());
    assert!(blocked.actionable("ProjQuick_1"));
    state.active.remove(root);
    state.select(other.clone());
    assert!(state.cache.confirm.is_none());
    state.select(root.clone());
    wait(state, |state| state.cache_can(Action::Clean));
    click(state, size, 1.0, "HubCacheCleanBtn");
    click(state, size, 1.0, "HubCacheConfirmGoBtn");
    wait(state, |state| state.cache.report(root).is_some_and(|r| r.health == Health::Empty));
    assert!(text(&shell::build(state, size, 1.0, None), "0 B · Empty"));
    assert_eq!(fs::read(state.store.path()).unwrap(), catalog);
}

#[test]
fn hub_cache_rebuild_cancel_and_stale_scan() {
    let mut fixture = Fixture::new();
    fixture.engine();
    let Fixture { state, projects: [root, other], .. } = &mut fixture;
    let size = [1280, 800];
    let catalog = fs::read(state.store.path()).unwrap();
    fs::write(root.join("start-slow-scan"), b"").unwrap();
    state.select(root.clone());
    wait(state, |_| root.join("slow-scan-started").exists());
    state.select(other.clone());
    wait(state, |state| state.cache.report(other).is_some());
    fs::write(root.join("release-scan"), b"").unwrap();
    wait(state, |_| root.join("slow-scan-returned").exists());
    // The worker sends on the actual State queue after the fixture scan returns.
    for _ in 0..10 { state.poll(); thread::sleep(Duration::from_millis(4)); }
    assert!(state.cache.report(other).is_some() && state.cache.report(root).is_none());

    state.select(root.clone());
    wait(state, |state| state.cache_can(Action::Rebuild));
    click(state, size, 1.0, "HubCacheRebuildBtn");
    click(state, size, 1.0, "HubCacheConfirmGoBtn");
    wait(state, |state| state.cache.jobs.get(root).is_some_and(|job| job.phase == Phase::Cooking));
    let layout = shell::build(state, size, 1.0, None);
    assert!(!layout.actionable("ProjQuick_0") && layout.actionable("ProjQuick_1"));
    for id in ["HubCacheProgressCard::bar", "HubCacheProgressCard::fill"] { assert_eq!(node(&layout, id).style.corner_radius, 0.0); }
    assert_eq!(state.focus, "HubCacheCancelBtn");
    state.launch(Role::Editor);
    assert!(!state.active.contains(root));
    click(state, size, 1.0, "HubCacheCancelBtn");
    wait(state, |state| state.cache.jobs.get(root).is_some_and(|job| job.phase == Phase::RollingBack));
    assert!(state.cache.is_running(root) && text(&shell::build(state, size, 1.0, None), "Cancelling & restoring"));
    click(state, size, 1.0, "ProjRow_1");
    wait(state, |state| state.cache_can(Action::Clean));
    assert!(state.cache.is_running(root));
    fs::write(root.join("finish-rollback"), b"").unwrap();
    wait(state, |state| !state.cache.is_running(root));
    assert!(state.cache.report(other).is_some());
    state.select(root.clone());
    wait(state, |state| state.cache.report(root).is_some());
    assert!(text(&shell::build(state, size, 1.0, None), "Cache Restored Intact"));
    assert!(matches!(click(state, size, 1.0, "HubCacheOpenLogBtn"), Some(Effect::Reveal(path)) if path == state.store.dir.join("cache-ops/ui-test")));
    assert_eq!(fs::read(state.store.path()).unwrap(), catalog);
}

#[test]
fn hub_cache_recovery_narrow_drawer_and_readonly_consent() {
    let Fixture { state, projects: [root, _], .. } = &mut Fixture::new();
    let catalog = fs::read(state.store.path()).unwrap();
    fs::write(root.join("inspect-mode"), b"rollback").unwrap();
    state.select(root.clone());
    wait(state, |state| state.cache_can(Action::Rollback));
    for (size, dpi) in [([640, 480], 1.0), ([680, 560], 1.0), ([840, 600], 1.0), ([1260, 900], 1.5)] {
        state.detail_offset = 0;
        state.set_focus("Nav_Projects");
        let layout = shell::build(state, size, dpi, None);
        assert_eq!(&layout.focus[layout.focus.len() - 3..], &["HubMinimize", "HubMaximize", "HubClose"]);
        assert!(!layout.actionable("HubCacheRollbackBtn") || size[0] as f32 / dpi >= 760.0);
        let expected = ["HubCacheRollbackBtn", "HubCachePurgeBtn", "HubRevealBtn", "HubRemoveRecordBtn"];
        let mut visited = Vec::new();
        for _ in 0..layout.focus.len() {
            let layout = shell::build(state, size, dpi, None);
            input::key(state, &layout, &Key::Named(NamedKey::Tab), ModifiersState::empty(), None);
            if expected.contains(&state.focus.as_str()) {
                assert_eq!(hit(&shell::build(state, size, dpi, None), &state.focus).as_deref(), Some(state.focus.as_str()));
                visited.push(state.focus.clone());
            }
        }
        assert_eq!(visited, expected);
    }

    let size = [840, 600];
    click(state, size, 1.0, "HubCacheRollbackBtn");
    wait(state, |state| state.cache_can(Action::Clean));
    fs::write(root.join("inspect-mode"), b"purge").unwrap();
    state.scan_cache();
    wait(state, |state| state.cache_can(Action::Purge));
    assert!(!shell::build(state, size, 1.0, None).focus.iter().any(|id| id == "HubCacheRollbackBtn"));
    click(state, size, 1.0, "HubCachePurgeBtn");
    wait(state, |state| state.cache.report(root).is_some_and(|r| r.health == Health::Empty));
    fs::write(root.join("inspect-mode"), b"healthy").unwrap();
    fs::write(root.join("readonly-test"), b"").unwrap();
    state.scan_cache();
    wait(state, |state| state.cache_can(Action::Clean));
    click(state, size, 1.0, "HubCacheCleanBtn");
    click(state, size, 1.0, "HubCacheConfirmGoBtn");
    wait(state, |state| state.cache.failure(root).is_some_and(|f| f.error.code == "ReadOnlyBlocked"));
    click(state, size, 1.0, "HubCacheClearReadOnlyBtn");
    wait(state, |state| state.cache.report(root).is_some_and(|r| r.health == Health::Empty));
    assert_eq!(fs::read(state.store.path()).unwrap(), catalog);
}
