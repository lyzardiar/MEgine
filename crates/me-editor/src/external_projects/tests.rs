use super::{Adapter, Dataset, Declaration, Issue, JobResult, Probe, ReadError, Registry, Source, cocos, replay};
use std::{fs, path::Path, sync::{Arc, atomic::AtomicBool}};

fn source(root: &Path) -> Source {
    let mut source = Source::new(root, Arc::new(AtomicBool::new(false))).unwrap();
    source.set_markers(&["package.json"]);
    source
}

#[test]
fn external_source_capture_rejects_changed_inputs_and_traversal() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    fs::create_dir(root.join("assets")).unwrap();
    let package = root.join("package.json");
    fs::write(&package, b"original").unwrap();
    let mut source = source(root);
    assert!(matches!(source.file("../package.json"), Err(ReadError::Boundary)));
    assert!(matches!(source.file("C:/package.json"), Err(ReadError::Boundary)));
    source.capture(|_| true).unwrap();
    assert_eq!(source.file("package.json").unwrap().unwrap(), b"original");
    fs::write(package, b"modified").unwrap();
    assert_eq!(source.file("package.json").unwrap().unwrap(), b"original");
    assert!(matches!(source.validate(), Err(ReadError::Changed)));
}

#[test]
fn external_source_capture_keeps_healthy_assets_when_input_exceeds_limit() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::write(root.join("assets/Good.meta"), b"{}").unwrap();
    fs::File::create(root.join("assets/Huge.scene")).unwrap().set_len(64 * 1024 * 1024 + 1).unwrap();
    let mut source = source(root);
    source.capture(|_| true).unwrap();
    source.validate().unwrap();
    assert_eq!(source.file("assets/Good.meta").unwrap().unwrap(), b"{}");
    assert!(matches!(source.file("assets/Huge.scene"), Err(ReadError::Limit(_))));
    assert!(source.issues().iter().any(|issue| issue.code == "LIMIT_EXCEEDED" && issue.path == "assets/Huge.scene"));
}

#[test]
fn external_preferences_commit_or_keep_previous_state() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let settings = sandbox.path().join("preferences.ron");
    let mut registry = Registry::with_settings(Some(settings.clone()));
    assert!(!registry.list()[0].1);
    registry.set_enabled("cocos.creator", true).unwrap();
    let mut restarted = Registry::with_settings(Some(settings.clone()));
    assert!(restarted.list()[0].1);
    restarted.set_enabled("cocos.creator", false).unwrap();
    assert!(!Registry::with_settings(Some(settings)).list()[0].1);
    let blocked = sandbox.path().join("file");
    fs::write(&blocked, b"already a file").unwrap();
    let mut registry = Registry::with_settings(Some(blocked.join("settings.ron")));
    assert!(registry.set_enabled("cocos.creator", true).is_err());
    assert!(!registry.list()[0].1);
}

#[test]
fn external_adapter_registry_requires_explicit_choice_and_matching_api() {
    struct Alternate(u32);
    impl Adapter for Alternate {
        fn declaration(&self) -> Declaration {
            Declaration { api_major: self.0, id: "test.creator", ..cocos::COCOS.declaration() }
        }
        fn retain_file(&self, path: &str) -> bool { cocos::COCOS.retain_file(path) }
        fn probe(&self, source: &Source) -> Probe { cocos::COCOS.probe(source) }
        fn open(&self, source: &Source, probe: &Probe) -> Result<Dataset, Issue> { cocos::COCOS.open(source, probe) }
    }
    static WRONG_VERSION: Alternate = Alternate(2);
    static SECOND: Alternate = Alternate(1);
    let mut registry = Registry::memory();
    assert_eq!(registry.register(&WRONG_VERSION), Err("API_MAJOR_MISMATCH"));
    assert_eq!(registry.register(&cocos::COCOS), Err("DUPLICATE_ADAPTER"));
    registry.register(&SECOND).unwrap();
    registry.set_enabled("cocos.creator", true).unwrap();
    registry.set_enabled("test.creator", true).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/external-projects/Cocos385ReadOnlyDemo");
    registry.start_open(fixture.clone());
    let JobResult::Choose { matches, .. } = replay::wait(&mut registry).unwrap() else { panic!("two matches require an explicit selection") };
    assert_eq!(matches.len(), 2);
    assert!(registry.session().is_none());
    registry.start_with(fixture, matches[0].0.id);
    assert!(matches!(replay::wait(&mut registry).unwrap(), JobResult::Opened));
}

#[cfg(unix)]
#[test]
fn external_source_never_follows_an_asset_link() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path().join("source");
    fs::create_dir_all(root.join("assets")).unwrap();
    let outside = sandbox.path().join("outside.png");
    fs::write(&outside, b"outside").unwrap();
    std::os::unix::fs::symlink(outside, root.join("assets/linked.png")).unwrap();
    let mut source = source(&root);
    source.capture(|_| true).unwrap();
    assert!(matches!(source.file("assets/linked.png"), Err(ReadError::Boundary)));
    assert!(!source.entries().iter().any(|entry| entry.path == "assets/linked.png"));
}

#[cfg(windows)]
#[test]
fn external_source_never_follows_a_windows_junction() {
    use std::os::windows::process::CommandExt;
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path().join("source");
    let outside = sandbox.path().join("outside");
    let link = root.join("assets/linked");
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("outside.png"), b"outside").unwrap();
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", "$null = New-Item -ItemType Junction -Path $env:ME_ADAPTER_TEST_LINK -Target $env:ME_ADAPTER_TEST_TARGET -ErrorAction Stop"])
        .env("ME_ADAPTER_TEST_LINK", &link).env("ME_ADAPTER_TEST_TARGET", &outside).creation_flags(0x08000000)
        .status().unwrap();
    assert!(status.success());
    let mut source = source(&root);
    source.capture(|_| true).unwrap();
    assert!(matches!(source.file("assets/linked"), Err(ReadError::Boundary)));
    assert!(source.issues().iter().any(|issue| issue.path == "assets/linked" && issue.code == "PATH_OUTSIDE_ROOT"));
    assert_eq!(source.reads(), 0);
    assert!(!source.entries().iter().any(|entry| entry.path.starts_with("assets/linked")));
}
