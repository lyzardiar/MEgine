use super::*;
use me_project::{StagingDir, active_lock::SharedProjectLock};
use me_project::cache_verify::COOK_RECEIPT_PREFIX;
use std::{fs::{self, File}, thread};

struct Fixture {
    sandbox: StagingDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let sandbox = StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = sandbox.path().join("旧 工程");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("meproject.ron"), r#"(name: "legacy", engine_version: "2.0.0", startup_scene: "assets/scenes/Missing.mscene")"#).unwrap();
        Self { sandbox, root: root.canonicalize().unwrap() }
    }
    fn cache(&self) -> PathBuf { self.root.join("Library/Cache") }

    fn warm(&self) {
        fs::create_dir_all(self.cache()).unwrap();
        fs::write(self.cache().join("warm.bin"), b"old warm cache").unwrap();
    }

    fn stale(&self, stage: CacheTxStage, quarantine: bool, copy_live: bool) -> PathBuf {
        let id = unique_id().unwrap();
        let path = self.root.join("Library").join(format!("{QUARANTINE_PREFIX}{id}"));
        if copy_live { fs::rename(self.cache(), &path).unwrap(); }
        let mut journal = CacheJournal::new(id, CacheTxMode::Rebuild, quarantine, false, None);
        journal.transition(&self.root, stage).unwrap();
        path
    }
}

#[test]
fn cache_tx_restart_shapes_keep_only_proven_complete_tree() {
    let f = Fixture::new();
    f.warm();
    let journal = f.root.join("Library").join(CACHE_JOURNAL_FILE);
    f.stale(CacheTxStage::PreparingQuarantine, false, false);
    let scan = inspect_hub_cache(&f.root).unwrap();
    assert_eq!(scan.badge_state, CacheBadgeState::ReadyNonEmpty);
    assert!(!scan.can_rollback);
    assert!(journal.exists());
    assert_eq!(execute_clean(&f.root, false, |_| {}).unwrap().outcome, CleanOutcome::Cleaned);
    assert!(!journal.exists());

    f.warm();
    f.stale(CacheTxStage::Rebuilding, true, true);
    assert!(inspect_hub_cache(&f.root).unwrap().can_rollback);
    assert_eq!(execute_clean(&f.root, false, |_| {}).unwrap_err().code, "QuarantinePending");
    execute_recover(&f.root, RecoverAction::Rollback, false, |_| {}).unwrap();
    assert_eq!(fs::read(f.cache().join("warm.bin")).unwrap(), b"old warm cache");
    assert!(!journal.exists());

    f.stale(CacheTxStage::CommittingPurge, true, true);
    assert!(!inspect_hub_cache(&f.root).unwrap().can_rollback);
    assert_eq!(execute_recover(&f.root, RecoverAction::Rollback, false, |_| {}).unwrap_err().code, "RollbackConflict");
    execute_recover(&f.root, RecoverAction::Purge, false, |_| {}).unwrap();
    assert_eq!(inspect_hub_cache(&f.root).unwrap().badge_state, CacheBadgeState::EmptyZero);

    f.warm();
    let orphan = f.stale(CacheTxStage::Rebuilding, true, true);
    f.warm();
    fs::write(f.cache().join("fresh.bin"), b"live cache").unwrap();
    assert!(!inspect_hub_cache(&f.root).unwrap().can_rollback);
    assert_eq!(execute_recover(&f.root, RecoverAction::Rollback, false, |_| {}).unwrap_err().code, "RollbackConflict");
    execute_recover(&f.root, RecoverAction::Purge, false, |_| {}).unwrap();
    assert_eq!(fs::read(f.cache().join("fresh.bin")).unwrap(), b"live cache");
    assert!(!orphan.exists());

    let orphan = f.stale(CacheTxStage::Rebuilding, true, true);
    CacheJournal::clear(&f.root).unwrap();
    assert!(!inspect_hub_cache(&f.root).unwrap().can_rollback);
    assert!(orphan.is_dir());
}

#[test]
fn cache_tx_clean_is_zero_write_when_empty_and_exclusive_when_warm() {
    let f = Fixture::new();
    assert_eq!(execute_clean(&f.root, false, |_| {}).unwrap().outcome, CleanOutcome::AlreadyEmpty);
    assert!(!f.root.join("Library").exists());
    f.warm();
    let lock = SharedProjectLock::acquire(&f.root, ActiveRole::Editor, "Edit").unwrap();
    assert_eq!(execute_clean(&f.root, false, |_| {}).unwrap_err().code, "CacheInUse");
    assert_eq!(inspect_hub_cache(&f.root).unwrap().badge_state, CacheBadgeState::LockedInUse);
    assert_eq!(fs::read(f.cache().join("warm.bin")).unwrap(), b"old warm cache");
    drop(lock);
    assert_eq!(execute_clean(&f.root, false, |_| {}).unwrap().outcome, CleanOutcome::Cleaned);
}

#[test]
fn cache_tx_cook_fixture_process() {
    let Some(root) = std::env::var_os("MENGINE_CACHE_TEST_ROOT").map(PathBuf::from) else { return; };
    let logs = PathBuf::from(std::env::var_os("MENGINE_CACHE_TEST_LOGS").unwrap());
    let mode = std::env::var("MENGINE_CACHE_TEST_MODE").unwrap();
    let token = std::env::var(HUB_LOCK_TX).unwrap();
    let _lease = me_project::active_lock::verify_delegated_lock_tx(&root, &token).unwrap();
    let cache = root.join("Library/Cache");
    fs::create_dir_all(cache.join("fe")).unwrap();
    let partial = cache.join("fe").join(format!("{}.mcook", "f".repeat(64)));
    let mut bytes = [0; 44];
    bytes[..8].copy_from_slice(if mode == "invalid" { b"MEBADBAD" } else { b"MECOOK02" });
    fs::write(&partial, bytes).unwrap();
    #[cfg(windows)]
    let _file = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new().read(true).share_mode(3).open(&partial).unwrap()
    };
    #[cfg(not(windows))]
    let _file = File::open(&partial).unwrap();

    fs::write(logs.join("cook-started"), std::process::id().to_string()).unwrap();
    match mode.as_str() {
        "fail" => std::process::exit(23),
        "timeout" | "cancel" => thread::sleep(Duration::from_secs(30)),
        _ => {}
    }
    let receipt = CacheCookReceipt { textures_cooked: 1, meshes_cooked: 0, sprite_atlases_cooked: 0, sprite_atlas_pages: 0 };
    println!("{COOK_RECEIPT_PREFIX}{}", ron::to_string(&receipt).unwrap());
}

fn cook_fixture_command(f: &Fixture, tx: &Transaction, logs: &Path, mode: &str, stdout: File, stderr: File) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    install::hide_console(&mut command);
    command.args(["--exact", "cache_tx::tests::cache_tx_cook_fixture_process", "--nocapture"])
        .env("MENGINE_CACHE_TEST_ROOT", &f.root).env("MENGINE_CACHE_TEST_LOGS", logs).env("MENGINE_CACHE_TEST_MODE", mode)
        .env(HUB_LOCK_TX, format!("{}:{}", tx.journal.tx_id, std::process::id())).stdout(stdout).stderr(stderr);
    command
}

#[test]
fn cache_tx_waits_for_cook_before_byte_exact_restore() {
    for (mode, expected) in [("fail", "Cook exited"), ("invalid", "MECOOK02"), ("timeout", "timed out"), ("cancel", "cancelled")] {
        let f = Fixture::new();
        f.warm();
        let file = f.cache().join("warm.bin");
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions).unwrap();
        let id = unique_id().unwrap();
        let store = Store::new(f.sandbox.path().join("state"));
        let (logs, stdout, stderr) = open_logs(&store, &f.root, &id).unwrap();
        let mut tx = Transaction::begin(f.root.clone(), id, CacheTxMode::Rebuild, true, None, &|_| {}).unwrap();
        let command = cook_fixture_command(&f, &tx, &logs, mode, stdout, stderr);
        let cancel = AtomicBool::new(false);
        thread::scope(|scope| {
            if mode == "cancel" {
                scope.spawn(|| {
                    let start = Instant::now();
                    while !logs.join("cook-started").exists() && start.elapsed() < Duration::from_secs(3) { thread::sleep(Duration::from_millis(5)); }
                    cancel.store(true, Ordering::Release);
                });
            }
            let timeout = Duration::from_secs(if mode == "timeout" { 2 } else { 5 });
            let err = rebuild(&mut tx, command, &logs, timeout, &cancel, &|_| {}).unwrap_err();
            assert_eq!(err.code, "RebuildFailedRestored", "{mode}: {err}");
            assert!(err.message.contains(expected), "{mode}: {err}");
        });
        assert!(logs.join("cook-started").exists(), "{mode} never acquired its delegated lease");
        assert_eq!(fs::read(&file).unwrap(), b"old warm cache");
        assert!(fs::metadata(&file).unwrap().permissions().readonly());
        assert_eq!(fs::read_dir(f.cache()).unwrap().count(), 1);
        assert!(!tx.quarantine.exists());
        assert!(!f.root.join("Library").join(CACHE_JOURNAL_FILE).exists());
        #[cfg(windows)]
        {
            let mut permissions = fs::metadata(&file).unwrap().permissions();
            permissions.set_readonly(false);
            fs::set_permissions(&file, permissions).unwrap();
        }
    }
}

#[test]
fn cache_tx_success_verifies_before_purging_old_tree() {
    let f = Fixture::new();
    f.warm();
    let id = unique_id().unwrap();
    let store = Store::new(f.sandbox.path().join("state"));
    let (logs, stdout, stderr) = open_logs(&store, &f.root, &id).unwrap();
    let mut tx = Transaction::begin(f.root.clone(), id, CacheTxMode::Rebuild, false, None, &|_| {}).unwrap();
    let command = cook_fixture_command(&f, &tx, &logs, "ok", stdout, stderr);
    let phases = std::cell::RefCell::new(Vec::new());
    let (_, report) = rebuild(&mut tx, command, &logs, Duration::from_secs(5), &AtomicBool::new(false), &|phase| phases.borrow_mut().push(phase)).unwrap();
    assert_eq!(phases.into_inner(), [CacheProgress::Cooking, CacheProgress::Verifying, CacheProgress::Committing]);
    assert_eq!((report.cache_file_count, report.cache_root_bytes), (1, 44));
    assert!(!f.cache().join("warm.bin").exists());
    assert!(!tx.quarantine.exists());
    assert!(CacheJournal::load(&f.root).unwrap().is_none());
}

#[test]
fn cache_tx_live_cook_lease_blocks_after_owner_releases_lock() {
    let f = Fixture::new();
    f.warm();
    let id = unique_id().unwrap();
    let store = Store::new(f.sandbox.path().join("state"));
    let (logs, stdout, stderr) = open_logs(&store, &f.root, &id).unwrap();
    let mut tx = Transaction::begin(f.root.clone(), id, CacheTxMode::Rebuild, false, None, &|_| {}).unwrap();
    tx.journal.transition(&tx.root, CacheTxStage::Rebuilding).unwrap();
    let mut child = cook_fixture_command(&f, &tx, &logs, "cancel", stdout, stderr).spawn().unwrap();
    let start = Instant::now();
    while !logs.join("cook-started").exists() && start.elapsed() < Duration::from_secs(3) { thread::sleep(Duration::from_millis(5)); }
    let started = logs.join("cook-started").exists();
    drop(tx);
    let conflict = ExclusiveProjectLock::acquire(&f.root, ActiveRole::Hub, "Clean", None).err();
    let _ = child.kill();
    child.wait().unwrap();
    assert!(started);
    assert_eq!(conflict.unwrap().code, "CacheInUse");
    assert_eq!(probe_active_sessions(&f.root).unwrap().0, CacheLockState::Unlocked);
}
