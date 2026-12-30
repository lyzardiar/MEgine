use super::*;
use crate::binding::{prepare, rollback_target};
use me_project::{ENGINE_FILE, EngineManifest, SCHEMA_VERSION, StagingDir, active_lock::SharedProjectLock, atomic_ron};
use std::{fs, path::{Path, PathBuf}};

const OLD: &str = "1.7.0-test.17";
const NEW: &str = "1.8.0-test.17";

struct Fixture {
    _stage: StagingDir,
    store: Store,
    root: PathBuf,
    file: PathBuf,
    old: PathBuf,
    new: PathBuf,
}

fn engine(parent: &Path, name: &str, version: &str, player: bool) -> PathBuf {
    let path = parent.join(name);
    fs::create_dir(&path).unwrap();
    let install = EngineManifest { schema_version: SCHEMA_VERSION, engine_version: version.into(), build_id: format!("dev-{version}"),
        host_os: std::env::consts::OS.into(), host_arch: std::env::consts::ARCH.into(), editor: "editor".into(),
        cli: "cli".into(), player: player.then(|| "player".into()) };
    for role in crate::install::ROLES {
        if let Some(file) = install.executable(role) { fs::write(path.join(file), role.flag()).unwrap(); }
    }
    atomic_ron(&path.join(ENGINE_FILE), &install, false).unwrap();
    path.canonicalize().unwrap()
}

impl Fixture {
    fn new() -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/production/case/b17-tests");
        fs::create_dir_all(&dir).unwrap();
        let stage = StagingDir::new(&dir.canonicalize().unwrap()).unwrap();
        let parent = stage.path();
        let root = parent.join("Project");
        fs::create_dir(&root).unwrap();
        let file = root.join(PROJECT_FILE);
        fs::write(&file, format!("(name:\"旧名称\", engine_version:\"{OLD}\", startup_scene:\"Main.mscene.ron\", future: [1,2], /* keep */)")).unwrap();
        let old = engine(parent, "A", OLD, false);
        let new = engine(parent, "B", NEW, true);
        let store = Store::new(parent.join("hub"));
        store.update(|state| {
            state.register(&Project::open(&root)?);
            state.engines = vec![old.clone(), new.clone()];
            Ok(())
        }).unwrap();
        Self { _stage: stage, store, root, file, old, new }
    }

    fn switch(&self) -> Draft { prepare(&self.store, &self.file, Some(&self.new)).unwrap() }
    fn rollback(&self) -> Result<Draft> { prepare(&self.store, &self.root, None) }
    fn entry(&self) -> Entry { self.store.load().unwrap().entries.remove(0) }
    fn source(&self) -> String { fs::read_to_string(&self.file).unwrap() }
    fn publish(&self, plan: Draft) -> Result<Outcome> { publish(&self.store, plan, &AtomicBool::new(false)) }

    fn interrupt(&self, plan: Draft, renamed: bool) {
        let next = Project::edit_engine_binding(self.source().as_bytes(), &plan.to.version, plan.pinned.then_some(plan.to.build.as_str())).unwrap();
        let pending = Pending { before: plan.revision, after: *blake3::hash(&next).as_bytes(), change: plan.change, rollback: plan.rollback };
        self.store.update(|catalog| {
            catalog.entries[0].binding.get_or_insert_with(Default::default).pending = Some(pending);
            Ok(())
        }).unwrap();
        if renamed { fs::write(&self.file, &next).unwrap(); }
    }
}

#[test]
fn switching_and_rolling_back_legacy_binding_preserves_later_project_edits() {
    let f = Fixture::new();
    let plan = f.switch();
    assert!(plan.pinned && !plan.rollback && plan.executables.len() == 5);
    let result = f.publish(plan).unwrap();
    assert_eq!(result.to.root, f.new);
    assert_eq!(f.entry().engine, Some(f.new.clone()));
    assert_eq!(rollback_target(&f.entry(), &Project::open(&f.root).unwrap()), Some(result.from));
    fs::write(&f.file, f.source().replace("旧名称", "改名")).unwrap();
    let result = f.publish(f.rollback().unwrap()).unwrap();
    assert!(result.rollback && !result.pinned);
    assert!(f.source().contains("future: [1,2], /* keep */"));
    assert_eq!(f.entry().name, "改名");
    assert_eq!(f.entry().engine.as_ref(), Some(&f.old));
    assert!(Project::open(&f.root).unwrap().manifest.engine_build.is_none());
    assert_eq!(f.rollback().unwrap_err().code, "EngineRollbackUnavailable");
}

#[test]
fn ambiguous_source_requires_explicit_preference_and_same_build_uses_the_existing_selector() {
    let f = Fixture::new();
    let other = engine(f.root.parent().unwrap(), "Other", OLD, false);
    assert_eq!(prepare(&f.store, &f.root, Some(&other)).unwrap_err().code, "EngineUnavailable");
    f.store.update(|catalog| { catalog.engines.push(other.clone()); Ok(()) }).unwrap();
    assert_eq!(prepare(&f.store, &f.root, Some(&f.new)).unwrap_err().code, "SelectEngine");
    f.store.update(|catalog| { catalog.entries[0].engine = Some(other.clone()); Ok(()) }).unwrap();
    let pin = prepare(&f.store, &f.root, Some(&f.old)).unwrap();
    assert_eq!(pin.from.root, other);
    assert_eq!(pin.to.version, OLD);
    f.publish(pin).unwrap();
    assert_eq!(prepare(&f.store, &f.root, Some(&other)).unwrap_err().code, "EngineAlreadyBound");
    f.publish(f.rollback().unwrap()).unwrap();
    assert_eq!(f.entry().engine, Some(other));
}

#[test]
fn pending_recovery_uses_both_exact_revisions_and_keeps_the_previous_rollback() {
    let f = Fixture::new();
    let before = f.source();
    f.interrupt(f.switch(), false);
    assert!(f.entry().binding.is_none());
    assert_eq!(f.source(), before);
    f.interrupt(f.switch(), true);
    assert_eq!(f.entry().version, NEW);
    let target = f.source();
    f.interrupt(f.rollback().unwrap(), false);
    assert_eq!(f.rollback().unwrap().to.root, f.old);
    fs::write(&f.file, target.replace("旧名称", "external")).unwrap();
    assert_eq!(f.rollback().unwrap_err().code, "EngineBindingRecoveryRequired");
    fs::write(&f.file, target).unwrap();
    f.interrupt(f.rollback().unwrap(), true);
    assert_eq!(f.entry().version, OLD);
    assert!(f.entry().binding.is_none());
}

#[test]
fn refresh_persists_only_proven_recovery_before_an_unrelated_project_edit() {
    let f = Fixture::new();
    let clean = fs::read(f.store.path()).unwrap();
    f.store.load_recovering().unwrap();
    assert_eq!(fs::read(f.store.path()).unwrap(), clean);
    f.interrupt(f.switch(), true);
    let staged = fs::read(f.store.path()).unwrap();
    let switched = f.source();
    assert_eq!(f.entry().version, NEW);
    assert_eq!(fs::read(f.store.path()).unwrap(), staged);
    fs::write(&f.file, switched.replace("旧名称", "ambiguous")).unwrap();
    f.store.load_recovering().unwrap();
    assert_eq!(fs::read(f.store.path()).unwrap(), staged);
    fs::write(&f.file, &switched).unwrap();
    assert_eq!(f.store.load_recovering().unwrap().entries[0].version, NEW);
    assert_ne!(fs::read(f.store.path()).unwrap(), staged);
    fs::write(&f.file, switched.replace("旧名称", "later")).unwrap();
    f.publish(f.rollback().unwrap()).unwrap();
    assert_eq!(f.entry().name, "later");
}

#[test]
fn role_replaced_between_confirmation_and_probe_is_rejected_before_launch() {
    let f = Fixture::new();
    let plan = f.switch();
    let file = f.old.join("editor");
    fs::rename(&file, f.old.join("previous")).unwrap();
    fs::write(&file, "editor").unwrap();
    assert_eq!(plan.probe(&AtomicBool::new(false)).unwrap_err().code, "EngineBindingChanged");
}

#[test]
fn active_locks_cancellation_and_stale_confirmation_reject_before_writing() {
    let f = Fixture::new();
    let plan = f.switch();
    let original = f.source();
    let state = fs::read(f.store.path()).unwrap();
    let lock = SharedProjectLock::acquire(&f.root, ActiveRole::Editor, "Play").unwrap();
    assert_eq!(f.publish(plan.clone()).unwrap_err().code, "CacheInUse");
    drop(lock);
    assert_eq!(commit(&f.store, plan.clone(), &AtomicBool::new(true)).unwrap_err().code, "Cancelled");
    assert_eq!(f.source(), original);
    let updated = original.replace("旧名称", "external");
    fs::write(&f.file, &updated).unwrap();
    assert_eq!(f.publish(plan).unwrap_err().code, "EngineBindingChanged");
    assert_eq!(f.source(), updated);
    assert_eq!(fs::read(f.store.path()).unwrap(), state);
}

#[test]
fn replaced_executables_and_unavailable_declared_players_are_not_accepted() {
    let f = Fixture::new();
    let plan = f.switch();
    let before = f.source();
    let player = f.new.join("player");
    fs::rename(&player, f.new.join("previous")).unwrap();
    assert_eq!(prepare(&f.store, &f.root, Some(&f.new)).unwrap_err().code, "EngineUnavailable");
    fs::write(&player, "player").unwrap();
    assert_eq!(f.publish(plan).unwrap_err().code, "EngineBindingChanged");
    let plan = f.switch();
    let manifest = f.old.join(ENGINE_FILE);
    fs::write(&manifest, format!("{} /* changed */", fs::read_to_string(&manifest).unwrap())).unwrap();
    assert_eq!(f.publish(plan).unwrap_err().code, "EngineBindingChanged");
    assert_eq!(f.source(), before);
    assert!(f.entry().binding.is_none());
}

#[test]
fn a_clone_at_the_old_project_path_cannot_consume_the_original_rollback() {
    let f = Fixture::new();
    f.publish(f.switch()).unwrap();
    let source = f.source();
    let parent = f.root.parent().unwrap();
    fs::rename(&f.root, parent.join("parked")).unwrap();
    fs::create_dir(&f.root).unwrap();
    fs::write(&f.file, &source).unwrap();
    assert_eq!(f.rollback().unwrap_err().code, "EngineBindingChanged");
    assert_eq!(f.source(), source);
}

#[test]
fn unregistered_projects_hardlinked_manifests_and_changed_preferences_are_rejected() {
    let f = Fixture::new();
    let linked = f.root.join("linked");
    let before = f.source();
    let plan = f.switch();
    fs::hard_link(&f.file, &linked).unwrap();
    assert_eq!(f.publish(plan).unwrap_err().code, "ManifestUnreadable");
    fs::remove_file(&linked).unwrap();
    let plan = f.switch();
    f.store.update(|catalog| { catalog.entries[0].engine = Some(f.old.clone()); Ok(()) }).unwrap();
    assert_eq!(f.publish(plan).unwrap_err().code, "EngineBindingChanged");
    let plan = f.switch();
    f.store.update(|catalog| { catalog.entries.clear(); Ok(()) }).unwrap();
    assert_eq!(f.publish(plan).unwrap_err().code, "ProjectNotRegistered");
    assert_eq!(before, f.source());
}

#[test]
fn changing_the_current_binding_or_failing_a_second_switch_preserves_the_first_record() {
    let f = Fixture::new();
    f.publish(f.switch()).unwrap();
    let target = f.source();
    let next = prepare(&f.store, &f.root, Some(&f.old)).unwrap();
    f.interrupt(next, false);
    assert_eq!(f.rollback().unwrap().to.root, f.old);
    f.store.update(|_| Ok(())).unwrap();
    fs::write(&f.file, target.replace(NEW, OLD)).unwrap();
    assert_eq!(f.rollback().unwrap_err().code, "EngineRollbackUnavailable");
    fs::write(&f.file, target).unwrap();
    assert!(f.rollback().is_ok());
}
