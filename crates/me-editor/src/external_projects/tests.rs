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

#[test]
fn creator_snapshot_defers_large_payloads_and_isolates_branches() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::create_dir(root.join("backend")).unwrap();
    fs::write(root.join("backend/data.json"), b"not in the project").unwrap();
    fs::write(root.join("assets/a.png"), b"original").unwrap();
    fs::write(root.join("assets/a.png.meta"), b"{}").unwrap();
    fs::write(root.join("assets/Login.prefab"), b"original").unwrap();
    let mut original = source(root);
    original.configure_creator(None).unwrap();
    use std::sync::atomic::{AtomicUsize, Ordering};
    let indexed = AtomicUsize::default();
    original.capture_snapshot(&|path| cocos::COCOS.retain_file(path), &indexed).unwrap();
    assert_eq!(indexed.load(Ordering::Relaxed), 3);
    assert_eq!(original.reads(), 3);
    assert!(!original.exists("backend/data.json").unwrap());
    fs::write(root.join("backend/data.json"), b"ignored").unwrap();
    let verified = AtomicUsize::default();
    original.validate_snapshot(&verified).unwrap();
    assert_eq!(verified.load(Ordering::Relaxed), indexed.load(Ordering::Relaxed));
    let fork = original.fork(Arc::new(AtomicBool::new(false)));
    assert!(fork.file("assets/unknown.png").unwrap().is_none());
    assert_eq!(fork.file("assets/a.png.meta").unwrap().unwrap(), b"{}");
    assert_eq!(fork.reads(), 0);
    assert_eq!(fork.file("assets/a.png").unwrap().unwrap(), b"original");
    assert_eq!(fork.reads(), 1);
    fs::write(root.join("assets/Login.prefab"), b"modified").unwrap();
    assert!(matches!(fork.file("assets/Login.prefab"), Err(ReadError::Changed)));
    assert!(matches!(fork.ensure_current(), Err(ReadError::Changed)));
    let cancelled = original.fork(Arc::new(AtomicBool::new(true)));
    assert!(matches!(cancelled.file("assets/a.png"), Err(ReadError::Cancelled)));
    assert!(matches!(original.validate(), Err(ReadError::Changed)));
}

#[test]
fn creator_registry_switches_prefabs_without_rescanning_and_refreshes_the_active_document() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = sandbox.path().join("Game");
    let engine = sandbox.path().join("Editor");
    let engine_root = engine.join("resources/resources/3d/engine");
    let builtin = engine_root.join("editor/assets");
    fs::create_dir_all(&builtin).unwrap();
    fs::create_dir_all(project.join("assets")).unwrap();
    fs::write(project.join("package.json"), br#"{"name":"Example","creator":{"version":"3.8.5"}}"#).unwrap();
    fs::write(engine_root.join("package.json"), br#"{"name":"cocos-creator","version":"3.8.6"}"#).unwrap();
    fs::write(builtin.join("Default.png"), b"image").unwrap();
    fs::write(builtin.join("Default.png.meta"), br#"{"uuid":"00000000-0000-4000-8000-000000000123","importer":"image"}"#).unwrap();
    for name in ["A", "B"] {
        let doc = serde_json::json!([{"__type__":"cc.Prefab","data":{"__id__":1}}, {"__type__":"cc.Node","_name":name,"_children":[],"_components":[]}]);
        fs::write(project.join(format!("assets/{name}.prefab")), doc.to_string()).unwrap();
    }
    let mut registry = Registry::memory();
    registry.set_enabled("cocos.creator", true).unwrap();
    assert!(registry.set_creator_engine(&engine).is_err());
    fs::write(engine_root.join("package.json"), br#"{"name":"cocos-creator","version":"3.8.5"}"#).unwrap();
    registry.set_creator_engine(&engine).unwrap();
    registry.start_with(project.clone(), "cocos.creator");
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Opened)));
    let session = registry.session().unwrap();
    let reads = session.probe.source_reads;
    let id = session.id;
    let generation = session.generation;
    let assets = Arc::clone(&session.data.assets);
    assert_eq!(assets.resolve("00000000-0000-4000-8000-000000000123").unwrap().path, "builtin/assets/Default.png");
    assert!(assets.entries().iter().all(|entry| !entry.path.starts_with("builtin/")));
    assert!(session.export_report(&engine.join("inside.json")).is_err());
    assert!(!engine.join("inside.json").exists());
    assert!(registry.start_prefab("../A.prefab").is_err());
    for path in ["assets/A.prefab", "assets/B.prefab"] {
        registry.start_prefab(path).unwrap();
        assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Refreshed)));
        let session = registry.session().unwrap();
        assert_eq!(session.id, id);
        assert!(Arc::ptr_eq(&assets, &session.data.assets));
        assert_eq!(session.data.scenes.len(), 1);
        assert_eq!(session.data.scenes[0].path, path);
    }
    assert!(registry.checked_session(id, generation).is_err());
    let session = registry.session().unwrap();
    assert_eq!(session.probe.source_reads, reads + 2);
    let selected = session.data.scenes[0].id.clone();
    fs::write(project.join("assets/A.prefab"), b"[]").unwrap();
    registry.start_prefab("assets/A.prefab").unwrap();
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Rejected(probe)) if probe.status == "SOURCE_CHANGED"));
    assert!(registry.session().unwrap().stale);
    assert_eq!(registry.session().unwrap().data.scenes[0].path, "assets/B.prefab");
    registry.start_refresh(Some(selected));
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Refreshed)));
    let session = registry.session().unwrap();
    assert!(!session.stale);
    assert!(!Arc::ptr_eq(&assets, &session.data.assets));
    assert_eq!(session.data.scenes[0].path, "assets/B.prefab");
}

const LINKED_PREFAB: &str = "assets/Panel.prefab";
const LINKED_SCENE: &str = "assets/Main.scene";
const LINKED_SCRIPT: &str = "00000000-0000-4000-8000-000000000751";

fn linked_project(root: &Path) -> Registry {
    fs::create_dir(root.join("assets")).unwrap();
    fs::write(root.join("package.json"), br#"{"name":"Example","creator":{"version":"3.8.5"}}"#).unwrap();
    fs::write(root.join(LINKED_PREFAB), br#"[{"__type__":"cc.Prefab","data":{"__id__":1}},{"__type__":"cc.Node","_name":"Original"}]"#).unwrap();
    fs::write(root.join("assets/Panel.prefab.meta"), br#"{"importer":"prefab","uuid":"00000000-0000-4000-8000-000000000752"}"#).unwrap();
    fs::write(root.join(LINKED_SCENE), br#"[{"__type__":"cc.SceneAsset","scene":{"__id__":1}},{"__type__":"cc.Scene","_name":"Main","bad":{"__id__":99}}]"#).unwrap();
    fs::write(root.join("assets/Script.ts"), b"original").unwrap();
    fs::write(root.join("assets/Script.ts.meta"), serde_json::json!({"importer":"typescript","uuid":LINKED_SCRIPT}).to_string()).unwrap();
    for i in 0..16 { fs::write(root.join(format!("assets/unrelated-{i}.png")), b"image").unwrap(); }
    let mut registry = Registry::memory();
    registry.set_enabled("cocos.creator", true).unwrap();
    registry.start_with(root.to_owned(), "cocos.creator");
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Opened)));
    registry.start_prefab(LINKED_PREFAB).unwrap();
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Refreshed)));
    registry
}

fn save_linked_prefab(root: &Path) {
    let prefab = serde_json::json!([
        {"__type__":"cc.Prefab","data":{"__id__":1}},
        {"__type__":"cc.Node","_name":"Saved","script":{"__uuid__":LINKED_SCRIPT}}
    ]);
    fs::write(root.join(LINKED_PREFAB), prefab.to_string()).unwrap();
}

#[test]
fn creator_linked_reload_updates_document_references_and_fingerprint_without_rescanning() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    let mut registry = linked_project(root);
    for path in ["../Panel.prefab", "assets/../assets/Panel.prefab", "assets/Script.ts", "assets/Missing.scene", "assets/Panel.prefab.meta"] {
        assert!(registry.start_linked_reload(path).is_err());
    }
    let session = registry.session().unwrap();
    let (id, generation, reads) = (session.id, session.generation, session.probe.source_reads);
    let fingerprint = session.fingerprint.clone();
    let assets = Arc::clone(&session.data.assets);
    let old_source = session.source.fork(Arc::new(AtomicBool::new(false)));
    assert!(registry.linked_document_matches(LINKED_PREFAB));
    assert!(registry.linked_document_matches(LINKED_SCENE));
    save_linked_prefab(root);
    assert!(!registry.linked_document_matches(LINKED_PREFAB));
    assert!(registry.linked_document_matches(LINKED_SCENE));
    registry.start_linked_reload(LINKED_PREFAB).unwrap();
    assert!(registry.start_linked_reload(LINKED_SCENE).is_err());
    registry.cancel();
    assert!(registry.poll().is_none());
    assert_eq!(registry.checked_session(id, generation).unwrap().fingerprint, fingerprint);
    registry.start_linked_reload(LINKED_PREFAB).unwrap();
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Refreshed)));
    assert!(matches!(old_source.file(LINKED_PREFAB), Err(ReadError::Changed)));
    let session = registry.checked_session(id, generation + 1).unwrap();
    assert!(Arc::ptr_eq(&session.data.assets, &assets));
    assert!(session.probe.source_reads - reads < 10);
    assert_ne!(session.fingerprint, fingerprint);
    assert_eq!(session.probe.source_fingerprint.as_ref(), Some(&session.fingerprint));
    assert_eq!(session.data.scenes.len(), 2);
    assert_eq!(session.data.scenes[0].name, "Main");
    let saved = &session.data.scenes[1];
    assert_eq!(saved.name, "Saved");
    assert_eq!(saved.objects[1]["script"]["__uuid__"], LINKED_SCRIPT);
    assert!(session.list_references(&saved.id, 0).items.iter().any(|r| r.target_path.as_deref() == Some("assets/Script.ts")));
    assert_eq!(session.viewport.as_ref().unwrap().0, saved.id);
    assert!(registry.linked_document_matches(LINKED_PREFAB));
    assert!(session.data.issues.iter().any(|issue| issue.path == LINKED_SCENE && issue.code == "INVALID_REFERENCE"));
    registry.start_prefab(LINKED_PREFAB).unwrap();
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Refreshed)));

    fs::write(root.join(LINKED_SCENE), br#"[{"__type__":"cc.SceneAsset","scene":{"__id__":1}},{"__type__":"cc.Scene","_name":"New"}]"#).unwrap();
    assert!(!registry.linked_document_matches(LINKED_SCENE));
    registry.start_linked_reload(LINKED_SCENE).unwrap();
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Refreshed)));
    let session = registry.session().unwrap();
    assert_eq!(session.data.scenes[0].name, "New");
    assert_eq!(session.viewport.as_ref().unwrap().0, session.data.scenes[0].id);
    assert!(registry.linked_document_matches(LINKED_SCENE));
    assert!(!session.data.issues.iter().any(|issue| issue.path == LINKED_SCENE && issue.code == "INVALID_REFERENCE"));
    let incremental = session.fingerprint.clone();
    registry.start_refresh(Some(LINKED_SCENE.into()));
    assert!(matches!(replay::wait(&mut registry), Ok(JobResult::Refreshed)));
    assert_eq!(registry.session().unwrap().fingerprint, incremental);
}

#[test]
fn creator_linked_reload_rejects_changed_sidecars_and_dependencies_and_keeps_previous_frame() {
    for path in ["assets/Panel.prefab.meta", "assets/Script.ts", "assets/Script.ts.meta", "package.json", LINKED_PREFAB] {
        let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = sandbox.path();
        let mut registry = linked_project(root);
        let session = registry.session().unwrap();
        let (id, generation) = (session.id, session.generation);
        let fingerprint = session.fingerprint.clone();
        save_linked_prefab(root);
        fs::write(root.join(path), b"changed").unwrap();
        registry.start_linked_reload(LINKED_PREFAB).unwrap();
        let JobResult::Rejected(probe) = replay::wait(&mut registry).unwrap() else { panic!("accepted changed {path}") };
        assert_eq!(probe.status, if path == LINKED_PREFAB { "INVALID_SCENE" } else { "SOURCE_CHANGED" });
        assert_eq!(probe.issues.last().unwrap().path, path);
        let session = registry.checked_session(id, generation).unwrap();
        assert!(session.stale);
        assert_eq!(session.fingerprint, fingerprint);
        assert_eq!(session.data.scenes[1].name, "Original");
        assert_eq!(session.viewport.as_ref().unwrap().0, session.data.scenes[1].id);
        assert!(registry.start_linked_reload(LINKED_PREFAB).is_err());
    }
}

#[test]
fn creator_linked_reload_rechecks_document_and_implicit_dependencies_before_publication() {
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    let registry = linked_project(root);
    let session = registry.session().unwrap();
    let image = "assets/unrelated-0.png";
    for path in [LINKED_PREFAB, image, "assets/unrelated-0.png.meta"] {
        save_linked_prefab(root);
        fs::write(root.join(image), b"image").unwrap();
        let mut worker = session.source.fork(Arc::new(AtomicBool::new(false)));
        worker.begin_linked_reload(LINKED_PREFAB).unwrap();
        let scene = cocos::read_document(&worker, &session.data.assets, LINKED_PREFAB).unwrap();
        assert_eq!(worker.file(image).unwrap().unwrap(), b"image");
        fs::write(root.join(path), b"unexpected second write").unwrap();
        let issue = worker.finish_linked_reload(LINKED_PREFAB, cocos::linked_dependencies(&scene)).unwrap_err();
        assert_eq!((issue.code, issue.path.as_str()), ("SOURCE_CHANGED", path));
    }
}

#[test]
#[ignore = "requires ME_EXTERNAL_TEST_PROJECT, ME_EXTERNAL_TEST_ENGINE and ME_EXTERNAL_TEST_DOCUMENTS"]
fn creator_linked_reload_readonly_project() {
    let root = std::path::PathBuf::from(std::env::var_os("ME_EXTERNAL_TEST_PROJECT").unwrap());
    let engine = std::path::PathBuf::from(std::env::var_os("ME_EXTERNAL_TEST_ENGINE").unwrap());
    let documents = std::env::var("ME_EXTERNAL_TEST_DOCUMENTS").unwrap();
    let path = documents.split(';').next().unwrap().trim();
    let mut registry = Registry::memory();
    registry.set_enabled("cocos.creator", true).unwrap();
    registry.set_creator_engine(&engine).unwrap();
    let wait = |registry: &mut Registry| {
        let start = std::time::Instant::now();
        loop {
            match registry.poll() {
                Some(JobResult::Rejected(probe)) => panic!("{} after {:?}: {:?}", probe.status, start.elapsed(), probe.issues),
                Some(result) => return result,
                None => {
                    assert!(start.elapsed().as_secs() < 180, "timeout {:?}", registry.scan_status());
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
        }
    };
    registry.start_with(root, "cocos.creator");
    assert!(matches!(wait(&mut registry), JobResult::Opened));
    if path.ends_with(".prefab") {
        registry.start_prefab(path).unwrap();
        assert!(matches!(wait(&mut registry), JobResult::Refreshed));
    }
    for _ in 0..2 {
        let session = registry.session().unwrap();
        let (id, generation, reads) = (session.id, session.generation, session.probe.source_reads);
        let fingerprint = session.fingerprint.clone();
        let assets = Arc::clone(&session.data.assets);
        let start = std::time::Instant::now();
        registry.start_linked_reload(path).unwrap();
        assert!(matches!(wait(&mut registry), JobResult::Refreshed));
        let session = registry.checked_session(id, generation + 1).unwrap();
        eprintln!("Reloaded {path} in {:?}, {} reads, {} indexed assets", start.elapsed(), session.probe.source_reads - reads, assets.entries().len());
        assert!(!session.stale);
        assert!(Arc::ptr_eq(&session.data.assets, &assets));
        assert_eq!(session.fingerprint, fingerprint);
        let scene = session.data.scenes.iter().find(|scene| scene.path == path).unwrap();
        assert_eq!(session.viewport.as_ref().unwrap().0, scene.id);
    }
}
