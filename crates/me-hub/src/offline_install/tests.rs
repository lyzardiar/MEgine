use super::*;
use crate::catalog::Entry;
use crate::engine_package::{OpenPackage, PackagePreview};
use me_project::StagingDir;
use std::{collections::BTreeMap, fs::File, io::Write, process::Command};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[derive(Serialize)]
struct Files<'a> { path: &'a str, size: u64, blake3: String }

#[derive(Serialize)]
struct Manifest<'a> { schema_version: u32, engine_version: &'a str, build_id: &'a str, host_os: &'a str, host_arch: &'a str, files: Vec<Files<'a>> }

struct Fixture { root: StagingDir, store: Store, old_root: PathBuf, old_state: Vec<u8>, old_fingerprint: String }

impl Fixture {
    fn new() -> Self {
        let root = StagingDir::new(&std::env::temp_dir()).unwrap();
        let store = Store::new(root.path().join("state"));
        let old_root = root.path().join("old-install");
        write_files(&old_root, &payload("legacy", b"legacy"));
        store.update(|catalog| {
            catalog.engines.push(old_root.clone());
            catalog.entries.push(Entry { root: root.path().join("project"), name: "Legacy".into(), version: "2.0.0".into(), template: None,
                registered_at: 7, last_opened_at: Some(11), engine: Some(old_root.clone()), pinned: false, binding: None });
            Ok(())
        }).unwrap();
        let mut old_state = fs::read(store.path()).unwrap();
        old_state.extend_from_slice(b"\n\n");
        fs::write(store.path(), &old_state).unwrap();
        let old_fingerprint = fingerprint(&old_root);
        Self { root, store, old_root, old_state, old_fingerprint }
    }

    fn zip(&self, name: &str, build: &str, method: CompressionMethod, bytes: &[u8]) -> PathBuf {
        let path = self.root.path().join(format!("{name}.me-engine.zip"));
        zip(&path, build, method, &payload(build, bytes));
        path
    }

    fn target(&self, package: &Path) -> PathBuf { preview(&self.store, package).unwrap().target }

    fn assert_old(&self) {
        let catalog = self.store.load().unwrap();
        assert!(catalog.engines.iter().any(|path| same_absolute_path(path, &self.old_root)));
        assert_eq!(catalog.entries[0].last_opened_at, Some(11));
        assert_eq!(catalog.entries[0].engine.as_ref(), Some(&self.old_root));
        assert_eq!(fingerprint(&self.old_root), self.old_fingerprint);
    }

    fn assert_before(&self, new: &Path) {
        self.assert_old();
        assert_eq!(fs::read(self.store.path()).unwrap(), self.old_state);
        assert!(!new.exists());
        assert_eq!(self.store.load().unwrap().engines.len(), 1);
        assert_eq!(fs::read_dir(engine_root(&self.store).unwrap()).unwrap().count(), 1, "only installer control directory should remain");
    }

    fn interrupt(&self, package: &Path, point: Checkpoint) {
        let mut child = Command::new(std::env::current_exe().unwrap());
        install::hide_console(&mut child);
        let output = child.args(["--exact", "offline_install::tests::interrupt_child"])
            .env("ME_HUB_OFFLINE_TEST_STATE", &self.store.dir).env("ME_HUB_OFFLINE_TEST_PACKAGE", package)
            .env("ME_HUB_OFFLINE_TEST_CHECKPOINT", format!("{point:?}")).output().unwrap();
        assert_eq!(output.status.code(), Some(73), "{point:?}: {} {}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    }
}

#[test]
fn interrupt_child() {
    let Some(state) = std::env::var_os("ME_HUB_OFFLINE_TEST_STATE") else { return; };
    let package = PathBuf::from(std::env::var_os("ME_HUB_OFFLINE_TEST_PACKAGE").unwrap());
    let checkpoint = std::env::var("ME_HUB_OFFLINE_TEST_CHECKPOINT").unwrap();
    let report = execute(&Store::new(state.into()), &package, &AtomicBool::new(false), |event| {
        if event.checkpoint.is_some_and(|point| format!("{point:?}") == checkpoint) {
            std::process::exit(73); // Leave the on-disk checkpoint without unwinding or cleanup.
        }
    });
    panic!("checkpoint {checkpoint} was not reached: {report:?}");
}

fn payload(build: &str, bytes: &[u8]) -> BTreeMap<&'static str, Vec<u8>> {
    let manifest = EngineManifest { schema_version: 1, engine_version: "2.0.0".into(), build_id: build.into(),
        host_os: std::env::consts::OS.into(), host_arch: std::env::consts::ARCH.into(), editor: "editor.exe".into(), cli: "cli.exe".into(), player: None };
    BTreeMap::from([("cli.exe", b"cli fixture".to_vec()), ("editor.exe", bytes.to_vec()), (ENGINE_FILE, ron::to_string(&manifest).unwrap().into_bytes())])
}

fn zip(path: &Path, build: &str, method: CompressionMethod, files: &BTreeMap<&str, Vec<u8>>) {
    write_zip(path, build, method, files, files);
}

fn write_zip(path: &Path, build: &str, method: CompressionMethod, files: &BTreeMap<&str, Vec<u8>>, actual: &BTreeMap<&str, Vec<u8>>) {
    let manifest = Manifest { schema_version: 1, engine_version: "2.0.0", build_id: build, host_os: std::env::consts::OS, host_arch: std::env::consts::ARCH,
        files: files.iter().map(|(path, bytes)| Files { path, size: bytes.len() as u64, blake3: blake3::hash(bytes).to_hex().to_string() }).collect() };
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    let options = SimpleFileOptions::default().compression_method(method);
    zip.start_file("me-engine-package.ron", options).unwrap();
    zip.write_all(ron::to_string(&manifest).unwrap().as_bytes()).unwrap();
    for (name, bytes) in actual { zip.start_file(*name, options).unwrap(); zip.write_all(bytes).unwrap(); }
    zip.finish().unwrap();
}

fn write_files(root: &Path, files: &BTreeMap<&str, Vec<u8>>) {
    fs::create_dir(root).unwrap();
    for (name, bytes) in files { fs::write(root.join(name), bytes).unwrap(); }
}

fn fingerprint(path: &Path) -> String { tree_fingerprint(path, &AtomicBool::new(false)).unwrap() }

// Fixtures use the real package parser, CRC/length/hash streaming and tree fingerprint.
// Their role payloads are inert byte strings, so only the role-process probe is injected here.
struct TestPackage { open: OpenPackage, fail_roles: bool }

impl Package for TestPackage {
    fn preview(&self) -> &PackagePreview { self.open.preview() }
    fn extract(&mut self, root: &Path, cancel: &AtomicBool, progress: impl FnMut(u64, u64)) -> Result<String> { self.open.extract(root, cancel, progress) }
    fn verify_roles(&self, root: &Path, _: &AtomicBool) -> Result<()> {
        if self.fail_roles { return Err(ProjectError::at("EngineIdentityMismatch", &root.join("editor.exe"), "test role mismatch")); }
        Ok(())
    }
}

fn execute(store: &Store, path: &Path, cancel: &AtomicBool, progress: impl FnMut(Event)) -> Report {
    run_import(store, path, cancel, progress, || Ok(TestPackage { open: OpenPackage::open(path)?, fail_roles: false }))
}

#[test]
fn duplicate_recompression_and_conflict_preserve_installed_bytes_and_distinct_builds_coexist() {
    let f = Fixture::new();
    let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    let repacked = f.zip("repacked", "build-a", CompressionMethod::Deflated, b"engine A");
    let conflict = f.zip("conflict", "build-a", CompressionMethod::Stored, b"engine C");
    let b = f.zip("b", "build-b", CompressionMethod::Stored, b"engine B");
    let reviewed = preview(&f.store, &a).unwrap();
    assert_eq!((reviewed.identity.build_id.as_str(), reviewed.roles.as_slice()), ("build-a", &[Role::Editor, Role::Cli][..]));
    let target = reviewed.target;
    assert!(!engine_root(&f.store).unwrap().exists(), "preview created the registry tree");
    let cancel = AtomicBool::new(false);
    let installed = execute(&f.store, &a, &cancel, |_| {});
    assert_eq!((installed.status, installed.exit_code(), installed.phase), (Status::Installed, 0, Phase::Registered), "{:?}", installed.error);
    assert_eq!(installed.payload_fingerprint.as_deref(), Some(reviewed.payload_fingerprint.as_str()));
    let stable = fs::read(f.store.path()).unwrap();
    let id = directory_file_id(&target).unwrap();
    let digest = fingerprint(&target);
    for package in [&a, &repacked] {
        let duplicate = execute(&f.store, package, &cancel, |_| {});
        assert_eq!((duplicate.status, duplicate.exit_code()), (Status::AlreadyInstalled, 0), "{:?}", duplicate.error);
        assert_eq!(duplicate.payload_fingerprint, installed.payload_fingerprint);
        assert_ne!(duplicate.package_fingerprint == installed.package_fingerprint, package == &repacked);
    }
    let refused = execute(&f.store, &conflict, &cancel, |_| {});
    assert_eq!((refused.exit_code(), refused.error.unwrap().code.as_str()), (4, "EnginePackageConflict"));
    assert_eq!(fs::read(f.store.path()).unwrap(), stable);
    assert_eq!((directory_file_id(&target).unwrap(), fingerprint(&target)), (id, digest));
    let installed = execute(&f.store, &b, &cancel, |_| {});
    assert_eq!(installed.status, Status::Installed, "{:?}", installed.error);
    assert_ne!(installed.path.as_ref().unwrap(), &target);
    assert_eq!(f.store.load().unwrap().engines.len(), 3);
    f.assert_old();
    assert!(recover(&f.store).unwrap().is_empty());
}

#[test]
fn manual_and_bundled_identity_conflicts_are_seen_and_corrupt_install_is_not_replaced() {
    let f = Fixture::new();
    let package = f.zip("a", "legacy", CompressionMethod::Stored, b"legacy");
    let result = execute(&f.store, &package, &AtomicBool::new(false), |_| {});
    assert_eq!(result.status, Status::AlreadyInstalled, "{:?}", result.error);
    assert_eq!(fs::read(f.store.path()).unwrap(), f.old_state);
    let other = f.root.path().join("same-identity");
    write_files(&other, &payload("legacy", b"other root"));
    let other = Install::load(&other).unwrap();
    let refusal = f.store.update_if_changed::<()>(|catalog| check_manual_registration(catalog, &other).map(|()| ((), false))).unwrap_err();
    assert_eq!(refusal.code, "EnginePackageConflict");
    let empty = Catalog::default();
    let identity = identity_of_install(&other.manifest).unwrap();
    assert_eq!(matching_root(&empty, &f.target(&package), &identity, Some(&f.old_root)).unwrap(), Some(f.old_root.clone()));
    assert_eq!(check_manual_candidate(&empty, &other, Some(&f.old_root)).unwrap_err().code, "EnginePackageConflict");
    fs::write(f.old_root.join("editor.exe"), b"broken").unwrap();
    let result = execute(&f.store, &package, &AtomicBool::new(false), |_| {});
    assert_eq!(result.error.unwrap().code, "EnginePackageConflict");
    assert_eq!(fs::read(f.old_root.join("editor.exe")).unwrap(), b"broken");
    assert_eq!(fs::read(f.store.path()).unwrap(), f.old_state);
}

#[test]
fn cancellation_before_commit_cleans_and_late_cancel_commits_with_other_store_updates() {
    let f = Fixture::new();
    let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    let target = f.target(&a);
    for point in [Checkpoint::Extracting, Checkpoint::Verified] {
        let cancel = AtomicBool::new(false);
        let result = execute(&f.store, &a, &cancel, |event| if event.checkpoint == Some(point) {
            assert!(event.cancellable);
            assert!(event.bytes_read > 0 && event.bytes_read <= event.total_bytes);
            cancel.store(true, Ordering::Release);
        });
        assert_eq!((result.status, result.exit_code()), (Status::Cancelled, 6), "{:?}", result.error);
        f.assert_before(&target);
    }
    let cancel = AtomicBool::new(false);
    let extra = f.root.path().join("other-scan");
    let result = execute(&f.store, &a, &cancel, |event| match event.checkpoint {
        Some(Checkpoint::Verified) => f.store.update(|catalog| { catalog.scan_dirs.push(extra.clone()); Ok(()) }).unwrap(),
        Some(Checkpoint::Renamed) => {
            assert!(!event.cancellable);
            assert_eq!(f.store.load().unwrap().engines.len(), 1);
            let manual = Install::load(&target).unwrap();
            assert_eq!(check_manual_registration(&f.store.load().unwrap(), &manual).unwrap_err().code, "EnginePackageConflict");
            cancel.store(true, Ordering::Release);
        }
        _ => {}
    });
    assert_eq!((result.status, result.exit_code()), (Status::Installed, 0), "{:?}", result.error);
    assert_eq!(f.store.load().unwrap().scan_dirs, vec![extra]);
    f.assert_old();
    assert!(recover(&f.store).unwrap().is_empty());
}

#[test]
fn interrupted_checkpoints_recover_idempotently_without_rewriting_catalogue() {
    for point in [Checkpoint::Extracting, Checkpoint::Renamed, Checkpoint::Registered] {
        let f = Fixture::new();
        let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
        let target = f.target(&a);
        f.interrupt(&a, point);
        let before = fs::read(f.store.path()).unwrap();
        let actual = recover(&f.store).unwrap();
        let status = match point { Checkpoint::Extracting => RecoveryStatus::RemovedStaging, Checkpoint::Renamed => RecoveryStatus::RolledBack,
            Checkpoint::Registered => RecoveryStatus::Completed, Checkpoint::Verified => unreachable!() };
        assert_eq!(actual.iter().map(|result| result.status).collect::<Vec<_>>(), [status]);
        assert_eq!(fs::read(f.store.path()).unwrap(), before);
        assert!(recover(&f.store).unwrap().is_empty());
        if point != Checkpoint::Registered { f.assert_before(&target); }
        let retry = execute(&f.store, &a, &AtomicBool::new(false), |_| {});
        assert_eq!(retry.status, if point == Checkpoint::Registered { Status::AlreadyInstalled } else { Status::Installed }, "{:?}", retry.error);
        assert_eq!(f.store.load().unwrap().engines.len(), 2);
        f.assert_old();
    }
}

#[test]
fn recovery_uses_published_records_when_an_atomic_write_is_interrupted() {
    for point in [Checkpoint::Renamed, Checkpoint::Registered] {
        let f = Fixture::new();
        let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
        let target = f.target(&a);
        f.interrupt(&a, point);
        let layout = Layout::open(&f.store, false).unwrap().unwrap();
        let scratch = layout.scratch.join(format!(".mengine-stage-{}", unique_id().unwrap()));
        fs::create_dir(&scratch).unwrap();
        fs::write(scratch.join("data.ron"), "partial atomic write").unwrap();
        drop(layout);

        let before = fs::read(f.store.path()).unwrap();
        let recovered = recover(&f.store).unwrap();
        let committed = point == Checkpoint::Registered;
        assert_eq!(recovered[0].status, if committed { RecoveryStatus::Completed } else { RecoveryStatus::RolledBack });
        assert_eq!(target.exists(), committed);
        assert_eq!(fs::read(f.store.path()).unwrap(), before);
        assert!(!scratch.exists());
        assert!(recover(&f.store).unwrap().is_empty());
        f.assert_old();
    }
}

#[test]
fn corrupt_state_and_unmatched_directory_or_payload_evidence_are_preserved() {
    for case in 0..3 {
        let f = Fixture::new();
        let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
        let target = f.target(&a);
        f.interrupt(&a, Checkpoint::Renamed);
        match case {
            0 => fs::write(f.store.path(), "corrupt catalogue").unwrap(),
            1 => {
                let id = directory_file_id(&target).unwrap();
                fs::rename(&target, f.root.path().join("displaced")).unwrap();
                write_files(&target, &payload("build-a", b"engine A"));
                assert_ne!(directory_file_id(&target).unwrap(), id);
            }
            _ => fs::write(target.join("editor.exe"), b"altered!").unwrap(),
        }
        let bytes = fs::read(f.store.path()).unwrap();
        let digest = fingerprint(&target);
        for _ in 0..2 {
            assert_eq!(recover(&f.store).unwrap_err().code, "EngineInstallRecoveryRequired");
            assert_eq!(fs::read(f.store.path()).unwrap(), bytes);
            assert_eq!(fingerprint(&target), digest);
            assert_eq!(fingerprint(&f.old_root), f.old_fingerprint);
        }
    }
}

#[cfg(windows)]
#[test]
fn registration_write_failure_restores_only_the_current_publication() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::new();
    let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    let target = f.target(&a);
    let _deny_replace = File::options().read(true).share_mode(3).open(f.store.path()).unwrap();
    let result = execute(&f.store, &a, &AtomicBool::new(false), |_| {});
    assert_eq!((result.status, result.exit_code(), result.phase), (Status::Failed, 4, Phase::Publishing));
    assert_eq!(result.error.unwrap().code, "WriteFailed");
    assert_eq!(result.recovery[0].status, RecoveryStatus::RolledBack);
    f.assert_before(&target);
    assert!(recover(&f.store).unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn publication_waits_for_child_handle_and_allows_unrelated_catalogue_updates() {
    use std::{os::windows::fs::OpenOptionsExt, thread};
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    let f = Fixture::new();
    let package = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    let original = fs::read(&package).unwrap();
    let target = f.target(&package);
    let scan_dir = f.root.path().join("scan-during-publish");
    let mut release = None;
    let mut stage_id = None;
    let mut renamed = 0;
    let cancel = AtomicBool::new(false);
    let report = execute(&f.store, &package, &cancel, |event| {
        if event.phase == Phase::Publishing && event.checkpoint.is_none() {
            let layout = Layout::open(&f.store, false).unwrap().unwrap();
            let stage = layout.stage(&layout.attempts().unwrap()[0]);
            stage_id = Some(directory_file_id(&stage).unwrap());
            let handle = File::options().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .open(stage.join("editor.exe")).unwrap();
            let store = f.store.clone();
            let added = scan_dir.clone();
            release = Some(thread::spawn(move || {
                // The other writer must acquire the catalogue lock before the handle is released.
                store.update(|state| { state.scan_dirs.push(added); Ok(()) }).unwrap();
                thread::sleep(Duration::from_millis(600));
                drop(handle);
            }));
            cancel.store(true, Ordering::Release);
        }
        if event.checkpoint == Some(Checkpoint::Renamed) { renamed += 1; }
    });
    release.unwrap().join().unwrap();
    assert_eq!((report.status, report.exit_code(), renamed), (Status::Installed, 0, 1), "{:?}", report.error);
    assert_eq!(stage_id, Some(directory_file_id(&target).unwrap()));
    assert_eq!(f.store.load().unwrap().scan_dirs, vec![scan_dir]);
    assert_eq!(fs::read(&package).unwrap(), original);
    assert!(recover(&f.store).unwrap().is_empty());
    f.assert_old();
}

#[cfg(windows)]
#[test]
fn publication_times_out_with_the_os_error_and_preserves_an_occupied_destination() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    let f = Fixture::new();
    let stage = f.root.path().join("stage");
    let target = f.root.path().join("target");
    write_files(&stage, &payload("build-a", b"owned"));
    let id = directory_file_id(&stage).unwrap();
    let handle = File::options().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(stage.join("editor.exe")).unwrap();
    let mut retries = 0;
    let failure = publish_directory(&stage, &target, id, f.store.lock().unwrap(), Duration::from_millis(120), || {
        retries += 1;
        f.store.lock()
    }).unwrap_err();
    assert!(retries > 0);
    assert_eq!(failure.code, "EngineInstallPublishFailed");
    assert!(failure.message.contains("os error"), "{failure}");
    assert!(!target.exists());
    drop(handle);

    write_files(&target, &payload("build-b", b"foreign"));
    let foreign_id = directory_file_id(&target).unwrap();
    assert!(publish_directory(&stage, &target, id, f.store.lock().unwrap(), Duration::ZERO, || unreachable!()).is_err());
    assert_eq!(directory_file_id(&stage).unwrap(), id);
    assert_eq!(directory_file_id(&target).unwrap(), foreign_id);
    assert_eq!(fs::read(stage.join("editor.exe")).unwrap(), b"owned");
    assert_eq!(fs::read(target.join("editor.exe")).unwrap(), b"foreign");
    assert_eq!(fs::read(f.store.path()).unwrap(), f.old_state);
}

#[cfg(windows)]
#[test]
fn transient_registration_sharing_violation_can_finish_the_same_publication() {
    use std::{os::windows::fs::OpenOptionsExt, thread, time::Duration};
    let f = Fixture::new();
    let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    let mut release = None;
    let result = execute(&f.store, &a, &AtomicBool::new(false), |event| {
        if event.checkpoint == Some(Checkpoint::Renamed) {
            let handle = File::options().read(true).share_mode(3).open(f.store.path()).unwrap();
            release = Some(thread::spawn(move || {
                thread::sleep(Duration::from_millis(45));
                drop(handle);
            }));
        }
    });
    release.unwrap().join().unwrap();
    assert_eq!((result.status, result.exit_code()), (Status::Installed, 0), "{:?}", result.error);
    assert_eq!(f.store.load().unwrap().engines.len(), 2);
    f.assert_old();
    assert!(recover(&f.store).unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn recovery_never_follows_a_junction_inside_an_owned_staging_tree() {
    let f = Fixture::new();
    let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    f.interrupt(&a, Checkpoint::Extracting);
    let layout = Layout::open(&f.store, false).unwrap().unwrap();
    let stage = layout.stage(&layout.attempts().unwrap()[0]);
    let link = to_display_path(&stage.join("redirect"));
    let mut command = std::process::Command::new("cmd.exe");
    install::hide_console(&mut command);
    let output = command.args(["/d", "/c", "mklink", "/J"]).arg(&link).arg(&f.old_root).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(recover(&f.store).unwrap_err().code, "EngineInstallRecoveryRequired");
    assert!(link.exists());
    assert_eq!(fs::read(f.store.path()).unwrap(), f.old_state);
    f.assert_old();
}

#[test]
fn role_mismatch_does_not_publish_and_recovery_reports_are_serializable() {
    let f = Fixture::new();
    let a = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    let result = run_import(&f.store, &a, &AtomicBool::new(false), |_| {}, || Ok(TestPackage { open: OpenPackage::open(&a)?, fail_roles: true }));
    let receipt: Report = ron::from_str(&ron::to_string(&result).unwrap()).unwrap();
    assert_eq!((receipt.exit_code(), receipt.error.unwrap().code.as_str()), (4, "EngineIdentityMismatch"));
    assert_eq!(receipt.recovery[0].status, RecoveryStatus::RemovedStaging);
    f.assert_before(&f.target(&a));
}

#[cfg(windows)]
#[test]
#[ignore = "requires ME_HUB_PUBLICATION_PACKAGE and ME_HUB_ROLE_MISMATCH_PACKAGE from the frozen Windows fixtures"]
fn windows_role_rollback_and_publication_with_short_sharing_locks() {
    use std::{os::windows::fs::OpenOptionsExt, thread, time::Duration};
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    fn release_soon(handle: File) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(90));
            drop(handle);
        })
    }

    struct MismatchWithLock(OpenPackage);
    impl Package for MismatchWithLock {
        fn preview(&self) -> &PackagePreview { self.0.preview() }
        fn extract(&mut self, root: &Path, cancel: &AtomicBool, progress: impl FnMut(u64, u64)) -> Result<String> { self.0.extract(root, cancel, progress) }
        fn verify_roles(&self, root: &Path, cancel: &AtomicBool) -> Result<()> {
            let error = self.0.verify_roles(root, cancel).unwrap_err();
            assert_eq!(error.code, "EngineIdentityMismatch", "{error}");
            let file = error.path.as_ref().unwrap();
            let handle = File::options().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(file).unwrap();
            let blocked = fs::remove_file(file).unwrap_err();
            assert_eq!(blocked.raw_os_error(), Some(32));
            println!("blocked DeleteFileW {file:?}: {blocked}");
            release_soon(handle);
            Err(error)
        }
    }

    let fixture_path = |name| PathBuf::from(std::env::var_os(name).unwrap());
    let valid = fixture_path("ME_HUB_PUBLICATION_PACKAGE");
    let mismatch = fixture_path("ME_HUB_ROLE_MISMATCH_PACKAGE");
    let f = Fixture::new();
    let witness = f.root.path().join("outside-witness");
    fs::write(&witness, b"keep outside the managed root").unwrap();
    let cancel = AtomicBool::new(false);
    let target = f.target(&valid);
    let outcome = run_import(&f.store, &mismatch, &cancel, |_| {}, || Ok(MismatchWithLock(OpenPackage::open(&mismatch)?)));
    println!("role mismatch exit {}\n{}", outcome.exit_code(), ron::to_string(&outcome).unwrap());
    assert_eq!((outcome.exit_code(), outcome.error.unwrap().code.as_str()), (4, "EngineIdentityMismatch"));
    assert_eq!(outcome.recovery[0].status, RecoveryStatus::RemovedStaging);
    f.assert_before(&target);
    let layout = Layout::open(&f.store, false).unwrap().unwrap();
    assert!(layout.attempts().unwrap().is_empty());
    assert_eq!(fs::read(&witness).unwrap(), b"keep outside the managed root");

    let cancelled = import(&f.store, &valid, &cancel, |event| {
        if event.checkpoint == Some(Checkpoint::Verified) {
            assert!(event.cancellable);
            cancel.store(true, Ordering::Release);
        }
    });
    println!("cancel before publishing exit {}\n{}", cancelled.exit_code(), ron::to_string(&cancelled).unwrap());
    assert_eq!((cancelled.exit_code(), cancelled.status), (6, Status::Cancelled));
    f.assert_before(&target);
    assert!(layout.attempts().unwrap().is_empty());
    cancel.store(false, Ordering::Release);

    let mut stage_id = None;
    let mut release = None;
    let outcome = import(&f.store, &valid, &cancel, |event| {
        if event.phase == Phase::Publishing && event.checkpoint.is_none() {
            let stage = layout.stage(&layout.attempts().unwrap()[0]);
            stage_id = Some(directory_file_id(&stage).unwrap());
            let handle = File::options().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(stage.join(ENGINE_FILE)).unwrap();
            let blocked = me_project::rename_exclusive(&stage, &target).unwrap_err();
            assert_eq!(blocked.raw_os_error(), Some(5));
            println!("blocked MoveFileExW {stage:?} -> {target:?}: {blocked}");
            release = Some(release_soon(handle));
            assert!(!event.cancellable);
            cancel.store(true, Ordering::Release);
        }
    });
    release.unwrap().join().unwrap();
    println!("install exit {}\n{}", outcome.exit_code(), ron::to_string(&outcome).unwrap());
    assert_eq!((outcome.exit_code(), outcome.status), (0, Status::Installed));
    assert_eq!(Some(directory_file_id(&target).unwrap()), stage_id);
    let committed = fs::read(f.store.path()).unwrap();
    let repeated = import(&f.store, &valid, &AtomicBool::new(false), |_| {});
    println!("repeat exit {}\n{}", repeated.exit_code(), ron::to_string(&repeated).unwrap());
    assert_eq!((repeated.exit_code(), repeated.status), (0, Status::AlreadyInstalled));
    assert_eq!(f.store.load().unwrap().engines.iter().filter(|root| same_absolute_path(root, &target)).count(), 1);
    assert_eq!(fs::read(f.store.path()).unwrap(), committed);
    assert_eq!(fs::read(witness).unwrap(), b"keep outside the managed root");
    assert!(layout.attempts().unwrap().is_empty());
    f.assert_old();
}

#[test]
fn real_import_rejects_equal_length_payload_corruption_and_never_registers_an_invalid_executable() {
    let f = Fixture::new();
    let intact = payload("build-a", b"engine A");
    let corrupt = payload("build-a", b"engine X");
    let a = f.root.path().join("corrupt.me-engine.zip");
    write_zip(&a, "build-a", CompressionMethod::Stored, &intact, &corrupt);
    let target = f.target(&a);
    let result = import(&f.store, &a, &AtomicBool::new(false), |_| {});
    assert_eq!((result.exit_code(), result.error.unwrap().code.as_str()), (4, "EnginePackageIntegrityMismatch"));
    assert_eq!(result.path.unwrap().file_name().unwrap(), "editor.exe");
    f.assert_before(&target);
    let a = f.zip("unlaunchable", "build-a", CompressionMethod::Stored, b"engine A");
    let result = import(&f.store, &a, &AtomicBool::new(false), |_| {});
    assert_eq!((result.exit_code(), result.error.unwrap().code.as_str()), (4, "EngineUnavailable"));
    assert_eq!(result.path.unwrap().file_name().unwrap(), "editor.exe");
    f.assert_before(&target);
}

#[test]
fn confirmed_import_rejects_changed_payload_before_staging() {
    let f = Fixture::new();
    let original = f.zip("a", "build-a", CompressionMethod::Stored, b"engine A");
    let confirmed = preview(&f.store, &original).unwrap();
    let replacement = f.zip("changed", "build-a", CompressionMethod::Stored, b"engine X");
    fs::copy(&replacement, &original).unwrap();
    let result = import_confirmed(&f.store, &original, &confirmed, &AtomicBool::new(false), |_| panic!("changed package reached staging"));
    assert_eq!((result.exit_code(), result.error.unwrap().code.as_str()), (4, "EnginePackageChanged"));
    assert_eq!(result.path.as_deref(), Some(original.as_path()));
    assert!(!engine_root(&f.store).unwrap().exists());
    assert_eq!(fs::read(f.store.path()).unwrap(), f.old_state);
    f.assert_old();
}
