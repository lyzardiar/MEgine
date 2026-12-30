use super::{Action, PreviewAction, apply, preview};
use crate::{AssetMeta, ImporterKind};
use me_project::{StagingDir, active_lock::{ActiveRole, SharedProjectLock}};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

const LOCK: &str = "Packages/packages-lock.json";
const REGISTRY: &str = "Packages/registry";
const CACHE: &str = "Library/Packages";
const INSTALLED: &str = "assets/Packages/demo.foo";
const FILE: &str = "payload.txt";

fn empty_project() -> StagingDir {
    let project = StagingDir::new(&std::env::temp_dir()).unwrap();
    write(&project.path().join("meproject.ron"), br#"(name: "Package test", engine_version: "2.0.0", startup_scene: "assets/scenes/Main.mscene")"#);
    fs::create_dir(project.path().join("assets")).unwrap();
    project
}

fn project() -> StagingDir {
    let project = empty_project();
    manifest(project.path(), json!({"demo.foo": "^1.0"}));
    project
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn write_json(path: &Path, value: Value) {
    write(path, &serde_json::to_vec(&value).unwrap());
}

fn manifest(root: &Path, dependencies: Value) {
    write_json(&root.join("Packages/manifest.json"), json!({"schema": 1, "dependencies": dependencies}));
}

fn asset(path: &Path, bytes: &[u8], identity: &str) {
    write(path, bytes);
    AssetMeta::for_path(identity, ImporterKind::Raw).write(path).unwrap();
}

fn package(root: &Path, name: &str, version: &str, dependencies: Value, bytes: &[u8], identity: &str) -> PathBuf {
    let edition = root.join(REGISTRY).join(name).join(version);
    write_json(&edition.join("package.json"), json!({"name": name, "version": version, "dependencies": dependencies}));
    let source = edition.join("assets").join(FILE);
    asset(&source, bytes, identity);
    source
}

fn foo(root: &Path, version: &str, bytes: &[u8]) -> PathBuf {
    package(root, "demo.foo", version, json!({}), bytes, "demo.foo/payload.txt")
}

fn install(root: &Path) {
    apply(root, Action::Install { offline: false }).unwrap();
}

fn assert_pair(root: &Path, source: &Path, expected: &[u8]) {
    let installed = root.join(INSTALLED).join(FILE);
    assert_eq!(fs::read(&installed).unwrap(), expected);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&installed)).unwrap(), fs::read(AssetMeta::sidecar_path(source)).unwrap());
}

fn assert_uninstalled(root: &Path) {
    assert!(!root.join(INSTALLED).exists());
    assert!(!root.join(LOCK).exists());
}

#[test]
fn preview_unconfigured_project_does_not_hide_recovery_files() {
    let project = empty_project();
    let root = project.path();
    let status = preview(root, PreviewAction::Status).unwrap();
    assert!(status.blockers.is_empty() && status.root_requirements.is_none(), "{status:?}");
    assert!(!root.join("Packages").exists() && !root.join("Library").exists());
    assert!(!preview(root, PreviewAction::Plan(Action::Install { offline: false })).unwrap().blockers.is_empty());

    for (name, code) in [(".mengine-packages.pending", "transaction_pending"), (".mengine-packages-backup", "unexpected_backup")] {
        let path = root.join("assets").join(name);
        fs::write(&path, b"keep").unwrap();
        let report = preview(root, PreviewAction::Status).unwrap();
        assert!(report.blockers.iter().any(|blocker| blocker.code == code), "{report:?}");
        assert_eq!(fs::read(&path).unwrap(), b"keep");
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn preview_fresh_install_does_not_create_package_state() {
    let project = project();
    let root = project.path();
    foo(root, "1.0.0", b"first");
    let status = preview(root, PreviewAction::Status).unwrap();
    assert!(status.blockers.is_empty(), "{:?}", status.blockers);
    assert_eq!(status.root_requirements.unwrap()["demo.foo"], "^1.0");
    assert!(status.locked_versions.is_none());
    assert!(status.installed_versions.is_none());
    assert!(status.planned_versions.is_none());

    let report = preview(root, PreviewAction::Plan(Action::Install { offline: false })).unwrap();
    assert!(report.blockers.is_empty(), "{:?}", report.blockers);
    assert_eq!(report.planned_versions.unwrap()["demo.foo"], "1.0.0");
    assert_eq!(report.missing_cache["demo.foo"], "1.0.0");
    assert_eq!(report.differences[0].kind, "only_desired");
    assert_eq!(report.changed, Some(true));
    assert_uninstalled(root);
    assert!(!root.join("assets/Packages").exists());
    assert!(!root.join("Library").exists());

    let offline = preview(root, PreviewAction::Plan(Action::Install { offline: true })).unwrap();
    assert_eq!(offline.blockers[0].code, "selection");
    assert!(!root.join("Library").exists());
}

#[test]
fn preview_reports_update_rollback_and_missing_cache_without_writing() {
    let project = project();
    let root = project.path();
    foo(root, "1.0.0", b"first");
    install(root);
    let next = foo(root, "1.1.0", b"next");
    let target = root.join("assets/Packages");
    let lock = fs::read(root.join(LOCK)).unwrap();
    let marker = fs::read(target.join(super::MARKER)).unwrap();
    let cache_count = fs::read_dir(root.join(CACHE)).unwrap().count();
    let plan = preview(root, PreviewAction::Plan(Action::Update)).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert_eq!(plan.locked_versions.unwrap()["demo.foo"], "1.0.0");
    assert_eq!(plan.installed_versions.unwrap()["demo.foo"], "1.0.0");
    assert_eq!(plan.planned_versions.unwrap()["demo.foo"], "1.1.0");
    assert_eq!(plan.differences[0].kind, "changed");
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
    assert_eq!(fs::read(target.join(super::MARKER)).unwrap(), marker);
    assert_eq!(fs::read_dir(root.join(CACHE)).unwrap().count(), cache_count);

    apply(root, Action::Update).unwrap();
    let lock = fs::read(root.join(LOCK)).unwrap();
    let marker = fs::read(target.join(super::MARKER)).unwrap();
    let rollback = preview(root, PreviewAction::Plan(Action::Rollback)).unwrap();
    assert!(rollback.blockers.is_empty(), "{:?}", rollback.blockers);
    assert_eq!(rollback.previous_versions.unwrap()["demo.foo"], "1.0.0");
    assert_eq!(rollback.planned_versions.unwrap()["demo.foo"], "1.0.0");
    assert!(rollback.missing_cache.is_empty());
    assert_pair(root, &next, b"next");

    fs::rename(root.join(CACHE), root.join("saved-cache")).unwrap();
    let offline = preview(root, PreviewAction::Plan(Action::Install { offline: true })).unwrap();
    assert_eq!(offline.missing_cache["demo.foo"], "1.1.0");
    assert_eq!(offline.blockers[0].code, "offline_cache_missing");
    let online = preview(root, PreviewAction::Plan(Action::Install { offline: false })).unwrap();
    assert!(online.blockers.is_empty(), "{:?}", online.blockers);
    assert_eq!(online.missing_cache["demo.foo"], "1.1.0");
    assert_eq!(online.changed, Some(false));
    assert!(!root.join(CACHE).exists());
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
    assert_eq!(fs::read(target.join(super::MARKER)).unwrap(), marker);
}

#[test]
fn preview_retains_versions_when_local_changes_or_pending_transactions_block_apply() {
    let project = project();
    let root = project.path();
    foo(root, "1.0.0", b"first");
    install(root);
    let installed = root.join(INSTALLED).join(FILE);
    write(&installed, b"local edit");
    let pending = root.join("assets/.mengine-packages.pending");
    write(&pending, b"pending fixture");

    let status = preview(root, PreviewAction::Status).unwrap();
    assert_eq!(status.installed_versions.unwrap()["demo.foo"], "1.0.0");
    assert!(status.blockers.iter().any(|blocker| blocker.code == "installed"));
    assert!(status.blockers.iter().any(|blocker| blocker.code == "transaction_pending"));
    assert_eq!(fs::read(installed).unwrap(), b"local edit");
    assert_eq!(fs::read(pending).unwrap(), b"pending fixture");
}

#[test]
fn preview_blocks_same_version_drift_and_unsatisfied_requirements() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"first");
    install(root);
    let lock = fs::read(root.join(LOCK)).unwrap();
    write(&source, b"changed without a version bump");

    let drift = preview(root, PreviewAction::Plan(Action::Update)).unwrap();
    assert_eq!(drift.blockers[0].code, "version_drift");
    assert_eq!(drift.planned_versions.unwrap()["demo.foo"], "1.0.0");
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
    assert_eq!(fs::read(root.join(INSTALLED).join(FILE)).unwrap(), b"first");

    manifest(root, json!({"demo.foo": "^2.0"}));
    let conflict = preview(root, PreviewAction::Plan(Action::Update)).unwrap();
    assert_eq!(conflict.blockers[0].code, "selection");
    assert!(conflict.blockers[0].message.contains("version conflict"));
    assert!(conflict.planned_versions.is_none());
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
}

#[test]
fn clean_clone_uses_lock_and_registry_then_rebuilds_offline() {
    let original = project();
    foo(original.path(), "1.0.0", b"locked");
    install(original.path());
    let lock = fs::read(original.path().join(LOCK)).unwrap();

    let clone = project();
    let root = clone.path();
    let source = foo(root, "1.0.0", b"locked");
    foo(root, "1.1.0", b"newer compatible version");
    write(&root.join(LOCK), &lock);
    assert!(!root.join(CACHE).exists());
    assert!(!root.join(INSTALLED).exists());

    install(root);
    assert_pair(root, &source, b"locked");
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
    let sidecar = fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    fs::remove_dir_all(root.join(INSTALLED)).unwrap();
    fs::rename(root.join(REGISTRY), root.join("saved-registry")).unwrap();

    assert!(apply(root, Action::Install { offline: true }).is_ok());
    let installed = root.join(INSTALLED).join(FILE);
    assert_eq!(fs::read(&installed).unwrap(), b"locked");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&installed)).unwrap(), sidecar);
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
}

#[test]
fn update_selects_a_compatible_release_and_rollback_restores_previous_pair() {
    let project = project();
    let root = project.path();
    let first = foo(root, "1.0.0", b"first");
    install(root);
    let previous_lock = fs::read(root.join(LOCK)).unwrap();
    let next = foo(root, "1.2.0", b"second");
    foo(root, "2.0.0", b"outside the requested range");

    assert!(apply(root, Action::Update).is_ok());
    assert_pair(root, &next, b"second");
    let updated_lock = fs::read(root.join(LOCK)).unwrap();
    assert_ne!(updated_lock, previous_lock);

    assert!(apply(root, Action::Rollback).is_ok());
    assert_pair(root, &first, b"first");
    assert_ne!(fs::read(root.join(LOCK)).unwrap(), updated_lock);
}

#[test]
fn project_guid_collision_rejects_package_and_preserves_project_pair() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"package");
    let existing = root.join("assets/user.txt");
    write(&existing, b"user");
    let sidecar = fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    write(&AssetMeta::sidecar_path(&existing), &sidecar);

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert_eq!(fs::read(&existing).unwrap(), b"user");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&existing)).unwrap(), sidecar);
}

#[test]
fn guid_collision_across_packages_rejects_the_entire_install() {
    let project = project();
    let root = project.path();
    manifest(root, json!({"demo.bar": "^1.0", "demo.foo": "^1.0"}));
    foo(root, "1.0.0", b"foo");
    package(root, "demo.bar", "1.0.0", json!({}), b"bar", "demo.foo/payload.txt");

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert!(!root.join("assets/Packages/demo.bar").exists());
}

#[test]
fn project_orphan_sidecar_still_reserves_its_guid() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"package");
    let orphan = AssetMeta::sidecar_path(&root.join("assets/orphan.txt"));
    let sidecar = fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    write(&orphan, &sidecar);

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert_eq!(fs::read(orphan).unwrap(), sidecar);
}

#[test]
fn package_payload_requires_a_sidecar() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"package");
    fs::remove_file(AssetMeta::sidecar_path(&source)).unwrap();

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert_eq!(fs::read(source).unwrap(), b"package");
}

#[test]
fn install_preserves_unmanaged_files_in_the_target() {
    let project = project();
    let root = project.path();
    foo(root, "1.0.0", b"package");
    let existing = root.join(INSTALLED).join(FILE);
    asset(&existing, b"user", "user/payload.txt");
    let sidecar = fs::read(AssetMeta::sidecar_path(&existing)).unwrap();

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_eq!(fs::read(&existing).unwrap(), b"user");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&existing)).unwrap(), sidecar);
    assert!(!root.join(LOCK).exists());
}

#[test]
fn update_preserves_edited_installed_payload_and_existing_lock() {
    let project = project();
    let root = project.path();
    foo(root, "1.0.0", b"first");
    install(root);
    let lock = fs::read(root.join(LOCK)).unwrap();
    let installed = root.join(INSTALLED).join(FILE);
    let sidecar = fs::read(AssetMeta::sidecar_path(&installed)).unwrap();
    write(&installed, b"local edit");
    foo(root, "1.1.0", b"upgrade");

    assert!(apply(root, Action::Update).is_err());
    assert_eq!(fs::read(&installed).unwrap(), b"local edit");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&installed)).unwrap(), sidecar);
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
}

#[test]
fn locked_install_rejects_same_version_registry_content_drift_after_cache_removal() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"original");
    install(root);
    let lock = fs::read(root.join(LOCK)).unwrap();
    fs::remove_dir_all(root.join(CACHE)).unwrap();
    fs::remove_dir_all(root.join(INSTALLED)).unwrap();
    write(&source, b"changed without a version bump");

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert!(!root.join(INSTALLED).exists());
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
}

#[test]
fn install_cannot_replace_a_malformed_lock() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"installed");
    install(root);
    let invalid_lock = b"{ broken lock";
    write(&root.join(LOCK), invalid_lock);
    foo(root, "1.1.0", b"newer");

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_pair(root, &source, b"installed");
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), invalid_lock);
}

#[test]
fn incompatible_transitive_dependency_cannot_publish_either_package() {
    let project = project();
    let root = project.path();
    manifest(root, json!({"demo.bar": "^1.0", "demo.foo": "^1.0"}));
    package(root, "demo.foo", "1.0.0", json!({"demo.bar": "^2.0"}), b"foo", "foo");
    package(root, "demo.bar", "1.0.0", json!({}), b"bar v1", "bar");
    package(root, "demo.bar", "2.0.0", json!({}), b"bar v2", "bar");

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert!(!root.join("assets/Packages/demo.bar").exists());
}

#[test]
fn active_editor_lock_blocks_install_until_released() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"package");
    let editor = SharedProjectLock::acquire(&root.canonicalize().unwrap(), ActiveRole::Editor, "Edit").unwrap();

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert!(!root.join(CACHE).exists());
    assert_eq!(fs::read(&source).unwrap(), b"package");

    drop(editor);
    install(root);
    assert_pair(root, &source, b"package");
}

#[test]
fn conventional_script_guid_and_incompatible_importer_block_installation() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"payload");
    let script = root.join("scripts/owned.js");
    write(&script, b"export default {}");
    AssetMeta::for_path("demo.foo/payload.txt", ImporterKind::Script).write(&script).unwrap();
    assert!(apply(root, Action::Install { offline: false }).unwrap_err().contains("GUID conflict"));
    assert_uninstalled(root);

    AssetMeta::for_path("scripts/owned.js", ImporterKind::Script).write(&script).unwrap();
    let texture = source.with_extension("png");
    fs::rename(&source, &texture).unwrap();
    fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&texture)).unwrap();
    assert!(apply(root, Action::Install { offline: false }).unwrap_err().contains("TextureColor"));
    assert_uninstalled(root);
}

#[test]
fn offline_install_requires_both_lock_and_cache_even_with_registry_available() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"package");

    assert!(apply(root, Action::Install { offline: true }).is_err());
    assert_uninstalled(root);
    install(root);
    let lock = fs::read(root.join(LOCK)).unwrap();
    fs::remove_dir_all(root.join(CACHE)).unwrap();
    fs::remove_dir_all(root.join(INSTALLED)).unwrap();

    assert!(apply(root, Action::Install { offline: true }).is_err());
    assert!(!root.join(INSTALLED).exists());
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
    assert_eq!(fs::read(&source).unwrap(), b"package");
}

#[test]
fn edited_cache_payload_is_rejected_without_replacing_installed_files() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"original");
    install(root);
    let lock = fs::read(root.join(LOCK)).unwrap();
    let cached = fs::read_dir(root.join(CACHE)).unwrap().map(|entry| entry.unwrap().path().join(FILE)).find(|payload| payload.is_file()).unwrap();
    write(&cached, b"altered!");

    assert!(apply(root, Action::Install { offline: true }).is_err());
    assert_pair(root, &source, b"original");
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
    assert_eq!(fs::read(cached).unwrap(), b"altered!");
}

#[test]
fn package_snapshot_rejects_hard_linked_payloads() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"linked bytes");
    let original = root.join("original.txt");
    fs::rename(&source, &original).unwrap();
    fs::hard_link(&original, &source).unwrap();

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert_eq!(fs::read(original).unwrap(), b"linked bytes");
    assert_eq!(fs::read(source).unwrap(), b"linked bytes");
}

#[test]
fn duplicate_json_dependency_keys_are_rejected_in_manifest_and_descriptor() {
    let project = project();
    let root = project.path();
    let foo = foo(root, "1.0.0", b"foo");
    package(root, "demo.bar", "1.0.0", json!({}), b"bar", "demo.bar/payload.txt");
    let manifest_path = root.join("Packages/manifest.json");
    let duplicate_roots = br#"{"schema":1,"dependencies":{"demo.foo":"^2.0","demo.foo":"^1.0"}}"#;
    write(&manifest_path, duplicate_roots);

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert_eq!(fs::read(manifest_path).unwrap(), duplicate_roots);

    manifest(root, json!({"demo.foo": "^1.0"}));
    let descriptor = foo.parent().unwrap().parent().unwrap().join("package.json");
    let duplicate_dependencies = br#"{"name":"demo.foo","version":"1.0.0","dependencies":{"demo.bar":"^2.0","demo.bar":"^1.0"}}"#;
    write(&descriptor, duplicate_dependencies);

    assert!(apply(root, Action::Install { offline: false }).is_err());
    assert_uninstalled(root);
    assert!(!root.join("assets/Packages/demo.bar").exists());
    assert_eq!(fs::read(descriptor).unwrap(), duplicate_dependencies);
}

#[test]
fn nested_binary_sidecar_install_is_idempotent_and_counts_assets_only() {
    let project = project();
    let root = project.path();
    let source = foo(root, "1.0.0", b"top-level payload");
    let nested_path = "models/detail/payload.txt";
    let nested = source.parent().unwrap().join(nested_path);
    let binary = AssetMeta::for_path("demo.foo/models/detail/payload.txt", ImporterKind::Raw).encode_bin().unwrap();
    write(&nested, b"nested payload");
    write(&AssetMeta::sidecar_path(&nested), &binary);
    let unrelated = root.join("assets/local.txt");
    asset(&unrelated, b"excluded from count", "project/local.txt");

    let first = apply(root, Action::Install { offline: false }).unwrap();
    assert!(first.changed);
    assert_eq!(first.assets, 2);
    assert_pair(root, &source, b"top-level payload");
    let installed = root.join(INSTALLED).join(nested_path);
    assert_eq!(fs::read(&installed).unwrap(), b"nested payload");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&installed)).unwrap(), binary);
    let lock = fs::read(root.join(LOCK)).unwrap();

    let second = apply(root, Action::Install { offline: true }).unwrap();
    assert!(!second.changed);
    assert_eq!(second.assets, 2);
    assert_eq!(fs::read(&installed).unwrap(), b"nested payload");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&installed)).unwrap(), binary);
    assert_eq!(fs::read(root.join(LOCK)).unwrap(), lock);
}
