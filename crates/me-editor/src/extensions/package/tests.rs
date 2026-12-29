use super::*;
use std::fs;

const MANIFEST: &str = r#"{"api":1,"id":"studio.selection-report","name":"Selection Report","version":"1.0.0","command":"Report selection","permissions":["selection.read","console.write"]}"#;
const SOURCE: &str = "throw new Error('installation must not execute this');";

struct Fixture {
    _root: me_project::StagingDir,
    project: PathBuf,
    directory: PathBuf,
    source: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = me_project::StagingDir::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let project = root.path().join("project");
        let directory = root.path().join("user/settings");
        let source = root.path().join("selected source");
        fs::create_dir(&project).unwrap();
        fs::create_dir(&source).unwrap();
        fs::write(source.join("extension.json"), MANIFEST).unwrap();
        fs::write(source.join("main.js"), SOURCE).unwrap();
        Self { _root: root, project, directory, source }
    }

    fn load(&self) -> Registry { Registry::load(&self.directory, &self.project).unwrap() }

    fn inventory(&self) -> PathBuf { self.directory.join(INVENTORY) }

    fn write_inventory(&self, bytes: impl AsRef<[u8]>) {
        fs::create_dir_all(&self.directory).unwrap();
        fs::write(self.inventory(), bytes).unwrap();
    }

    fn write_items(&self, items: Vec<Package>) {
        self.write_inventory(ron::ser::to_string(&Inventory { revision: 1, items }).unwrap());
    }
}

#[test]
fn empty_load_is_read_only_and_install_copies_then_uninstall_forgets_only_the_copy() {
    let fixture = Fixture::new();
    let mut registry = fixture.load();
    registry.check().unwrap();
    assert!(!fixture.directory.exists());
    assert_eq!(registry.install(&fixture.source).unwrap(), 0);
    assert_eq!(registry.items()[0].source, SOURCE);
    fs::write(fixture.source.join("main.js"), "changed after install").unwrap();
    assert_eq!(fixture.load().items(), registry.items());
    registry.check().unwrap();
    assert!(registry.remove(1).is_err());
    registry.remove(0).unwrap();
    assert!(fixture.load().items().is_empty());
    assert_eq!(fs::read_to_string(fixture.source.join("main.js")).unwrap(), "changed after install");
    assert_eq!(fs::read_to_string(fixture.source.join("extension.json")).unwrap(), MANIFEST);
}

#[test]
fn stale_writers_busy_writers_and_corrupt_inventory_cannot_overwrite() {
    let fixture = Fixture::new();
    let mut stale = fixture.load();
    let mut current = fixture.load();
    fs::create_dir_all(&fixture.directory).unwrap();
    let lock = open_plain_file(&fixture.directory.join(LOCK), true, true).unwrap();
    lock.try_lock().unwrap();
    assert!(current.install(&fixture.source).unwrap_err().contains("Another editor"));
    assert!(!fixture.inventory().exists());
    drop(lock);
    current.install(&fixture.source).unwrap();
    let original = fs::read(fixture.inventory()).unwrap();
    assert!(stale.check().is_err());
    assert!(stale.install(&fixture.source).is_err());
    assert!(current.install(&fixture.source).is_err());
    assert_eq!(fs::read(fixture.inventory()).unwrap(), original);
    fixture.write_inventory(b"[broken RON");
    assert!(Registry::load(&fixture.directory, &fixture.project).is_err());
    assert!(current.check().is_err());
    assert!(current.remove(0).is_err());
    assert_eq!(current.items().len(), 1);
    assert_eq!(fs::read(fixture.inventory()).unwrap(), b"[broken RON");
}

#[test]
fn manifest_rejects_unknown_duplicate_or_invalid_fields_and_bad_text() {
    let fixture = Fixture::new();
    let path = fixture.source.join("extension.json");
    let mut registry = fixture.load();
    for invalid in [
        MANIFEST.replace("\"api\":1", "\"api\":2"),
        MANIFEST.replace("\"api\":1", "\"api\":1,\"api\":1"),
        MANIFEST.replace("\"api\":1", "\"api\":1,\"entry\":\"../main.js\""),
        MANIFEST.replace("\"api\":1", "\"api\":1,\"entry\":\"/tmp/main.js\""),
        MANIFEST.replace("studio.selection-report", "Studio.Selection-Report"),
        MANIFEST.replace("studio.selection-report", "con.report"),
        MANIFEST.replace("studio.selection-report", "lpt9.report"),
        MANIFEST.replace("studio.selection-report", "studio..report"),
        MANIFEST.replace("studio.selection-report", "../stage"),
        MANIFEST.replace("1.0.0", "1.0"),
        MANIFEST.replace("console.write", "network.write"),
        MANIFEST.replace("console.write", "selection.read"),
        MANIFEST.replace("Selection Report", ""),
        MANIFEST.replace("Selection Report", &"选择".repeat(41)),
        MANIFEST.replace("Report selection", "Report\u{2028}selection"),
        MANIFEST.replace("Report selection", "Report\u{202e}selection"),
        MANIFEST.replace("1.0.0", &format!("1.0.0+{}", "a".repeat(60))),
        " ".repeat(MANIFEST_LIMIT + 1),
    ] {
        fs::write(&path, &invalid).unwrap();
        assert!(registry.install(&fixture.source).is_err(), "accepted {invalid:?}");
    }
    fs::write(&path, [0xff]).unwrap();
    assert!(registry.install(&fixture.source).is_err());
    fs::write(&path, MANIFEST).unwrap();
    for invalid in [Vec::new(), vec![0xff], vec![0], vec![b'x'; SOURCE_LIMIT + 1]] {
        fs::write(fixture.source.join("main.js"), invalid).unwrap();
        assert!(registry.install(&fixture.source).is_err());
    }
    fs::remove_file(fixture.source.join("main.js")).unwrap();
    assert!(registry.install(&fixture.source).is_err());
    assert!(!fixture.directory.exists());
}

#[test]
fn restored_inventory_checks_every_package_and_stops_at_the_size_and_count_limits() {
    let fixture = Fixture::new();
    let mut package = Package { manifest: serde_json::from_str(MANIFEST).unwrap(), source: SOURCE.into() };
    for value in [vec![package.clone(), package.clone()], vec![Package { source: "x".repeat(SOURCE_LIMIT + 1), ..package.clone() }]] {
        fixture.write_items(value);
        assert!(Registry::load(&fixture.directory, &fixture.project).is_err());
    }
    package.manifest.permissions.push("unknown.write".into());
    fixture.write_items(vec![package.clone()]);
    assert!(Registry::load(&fixture.directory, &fixture.project).is_err());
    package.manifest.permissions.pop();
    let mut items: Vec<_> = (0..=MAX_PACKAGES).map(|index| {
        let mut package = package.clone();
        package.manifest.id = format!("studio.example-{index}");
        package
    }).collect();
    fixture.write_items(items.clone());
    assert!(Registry::load(&fixture.directory, &fixture.project).is_err());
    items.pop();
    fixture.write_items(items);
    let mut full = fixture.load();
    assert_eq!(full.items().len(), MAX_PACKAGES);
    assert!(full.install(&fixture.source).is_err());
    fs::File::create(fixture.inventory()).unwrap().set_len((INVENTORY_LIMIT + 1) as u64).unwrap();
    assert!(Registry::load(&fixture.directory, &fixture.project).is_err());
}

#[test]
fn rejects_project_overlap_traversal_and_hard_links() {
    let fixture = Fixture::new();
    assert!(Registry::load(&fixture.project.join("settings"), &fixture.project).is_err());
    assert!(Registry::load(fixture.project.parent().unwrap(), &fixture.project).is_err());
    assert!(Registry::load(Path::new("relative"), &fixture.project).is_err());
    let mut registry = fixture.load();
    assert!(registry.install(&fixture.project).is_err());
    // PathBuf::join normalizes '..' on verbatim Windows paths. Preserve the raw picker input.
    let mut input = fixture.project.as_os_str().to_owned();
    let sep = std::path::MAIN_SEPARATOR;
    input.push(format!("{sep}..{sep}selected source"));
    assert!(registry.install(Path::new(&input)).unwrap_err().contains("without parent traversal"));
    let alias = fixture.source.join("alias.js");
    fs::hard_link(fixture.source.join("main.js"), &alias).unwrap();
    assert!(registry.install(&fixture.source).is_err());
    fs::remove_file(alias).unwrap();
    fs::create_dir_all(&fixture.directory).unwrap();
    fs::write(fixture.source.join("unrelated"), b"").unwrap();
    fs::hard_link(fixture.source.join("unrelated"), fixture.directory.join(LOCK)).unwrap();
    assert!(registry.install(&fixture.source).is_err());
    assert!(!fixture.inventory().exists());
}

#[test]
fn rejects_source_content_changes_and_same_content_file_replacement() {
    let fixture = Fixture::new();
    let path = fixture.source.join("main.js");
    let (file, content) = read_file(&path, SOURCE_LIMIT).unwrap();
    fs::write(&path, "changed while installing").unwrap();
    assert!(verify_file(&path, SOURCE_LIMIT, &file, &content).is_err());
    let old = fixture.source.join("old.js");
    fs::rename(&path, &old).unwrap();
    fs::write(&path, &content).unwrap();
    assert!(verify_file(&path, SOURCE_LIMIT, &file, &content).is_err());
}

#[cfg(unix)]
#[test]
fn rejects_links_in_source_files_ancestors_and_inventory() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let mut registry = fixture.load();
    let actual = fixture.source.join("data.js");
    fs::rename(fixture.source.join("main.js"), &actual).unwrap();
    symlink(actual, fixture.source.join("main.js")).unwrap();
    assert!(registry.install(&fixture.source).is_err());
    let alias = fixture.project.parent().unwrap().join("alias");
    symlink(fixture.source.parent().unwrap(), &alias).unwrap();
    assert!(registry.install(&alias.join("selected source")).is_err());
    fs::create_dir_all(&fixture.directory).unwrap();
    symlink(fixture.source.join("missing"), fixture.inventory()).unwrap();
    assert!(registry.check().is_err());
    assert!(Registry::load(&fixture.directory, &fixture.project).is_err());
}
