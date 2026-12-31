use super::*;
use me_base::AssetGuid;
use me_project::{StagingDir, rename_exclusive};
use std::fs;

fn project() -> StagingDir { StagingDir::new(&std::env::temp_dir()).unwrap() }

fn entry(path: &str) -> Entry {
    let guid = AssetGuid::from_hash(path.as_bytes());
    Entry { path: path.into(), guid, bytes: path.as_bytes().to_vec(), meta: format!("guid: {guid}\n").into_bytes() }
}

fn write_pair(root: &Path, asset: &Entry) {
    let target = root.join(&asset.path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, &asset.bytes).unwrap();
    fs::write(AssetMeta::sidecar_path(&target), &asset.meta).unwrap();
}

fn assert_stage_clean(root: &Path) {
    assert!(!fs::read_dir(root).unwrap().any(|item| item.unwrap().file_name().to_string_lossy().starts_with(".mengine-transfer-")));
}

#[test]
fn asset_transfer_imports_exact_bytes_and_reuses_identical_pairs() {
    let project = project();
    let assets = [entry("assets/Text/first.txt"), entry("assets/Text/second.txt")];
    let expected = plan(project.path(), &assets).unwrap();
    assert_eq!(expected, [true, true]);
    apply(project.path(), &assets, &expected).unwrap();
    for asset in &assets {
        let target = project.path().join(&asset.path);
        assert_eq!(fs::read(&target).unwrap(), asset.bytes);
        assert_eq!(fs::read(AssetMeta::sidecar_path(&target)).unwrap(), asset.meta);
    }
    assert_eq!(plan(project.path(), &assets).unwrap(), [false, false]);
    apply(project.path(), &assets, &[false, false]).unwrap();
    assert_stage_clean(project.path());
}

#[test]
fn asset_transfer_rejects_case_prefix_and_orphan_conflicts() {
    let project = project();
    fs::create_dir_all(project.path().join("assets/Present")).unwrap();
    assert!(plan(project.path(), &[entry("assets/present/file.txt")]).is_err());
    fs::write(project.path().join("assets/item.txt"), b"external asset").unwrap();
    assert!(plan(project.path(), &[entry("assets/item.txt"), entry("assets/item.txt/child.txt")]).is_err());
    assert!(plan(project.path(), &[entry("assets/item.txt/child.txt")]).is_err());
    assert!(plan(project.path(), &[entry("assets/branch/a.txt"), entry("assets/Branch/b.txt")]).is_err());
    fs::write(project.path().join("assets/orphan.txt.meta"), b"external meta").unwrap();
    assert!(plan(project.path(), &[entry("assets/orphan.txt")]).is_err());
    assert!(plan(project.path(), &[entry("assets/orphan.txt/child.txt")]).is_err());
    assert_eq!(fs::read(project.path().join("assets/orphan.txt.meta")).unwrap(), b"external meta");
}

#[test]
fn asset_transfer_checks_legacy_project_and_package_guid_owners() {
    let project = project();
    let asset = entry("assets/new.txt");
    let old = project.path().join("assets/Packages/other.txt.meta");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, format!("guid: {}\n", asset.guid)).unwrap();
    assert!(plan(project.path(), std::slice::from_ref(&asset)).unwrap_err().contains(&asset.guid.to_string()));
    fs::write(&old, b"unrelated old metadata").unwrap();
    assert_eq!(plan(project.path(), std::slice::from_ref(&asset)).unwrap(), [true]);
}

#[test]
fn asset_transfer_refuses_to_reuse_a_hardlinked_sidecar() {
    let project = project();
    let asset = entry("assets/linked.txt");
    write_pair(project.path(), &asset);
    let meta = project.path().join("assets/linked.txt.meta");
    let second_link = project.path().join("external.meta");
    fs::hard_link(&meta, &second_link).unwrap();
    assert!(plan(project.path(), &[asset]).is_err());
    assert_eq!(fs::read(&meta).unwrap(), fs::read(second_link).unwrap());
}

#[test]
fn asset_transfer_rechecks_the_preview_before_writing() {
    let project = project();
    let assets = [entry("assets/new/first.txt"), entry("assets/externally-added.txt")];
    let expected = plan(project.path(), &assets).unwrap();
    write_pair(project.path(), &assets[1]);
    assert!(apply(project.path(), &assets, &expected).unwrap_err().contains("preview"));
    assert!(!project.path().join("assets/new").exists());
    assert_eq!(fs::read(project.path().join(&assets[1].path)).unwrap(), assets[1].bytes);
    assert_stage_clean(project.path());
}

#[test]
fn asset_transfer_rolls_back_all_pairs_when_later_publication_fails() {
    let project = project();
    let assets = [entry("assets/new/deep/first.txt"), entry("assets/new/second.txt")];
    let expected = plan(project.path(), &assets).unwrap();
    let result = publish::apply_with(project.path(), &assets, &expected, |source, target| {
        if target.ends_with("second.txt") { return Err(io::Error::other("publication failure")); }
        rename_exclusive(source, target)
    });
    assert!(result.unwrap_err().contains("publication failure"));
    assert!(!project.path().join("assets").exists());
    assert_stage_clean(project.path());
}

#[test]
fn asset_transfer_rollback_keeps_an_external_replacement() {
    let project = project();
    let assets = [entry("assets/new/first.txt"), entry("assets/new/second.txt")];
    let expected = plan(project.path(), &assets).unwrap();
    let first = project.path().join(&assets[0].path);
    let moved = project.path().join("external-backup.txt");
    let result = publish::apply_with(project.path(), &assets, &expected, |source, target| {
        if target.ends_with("second.txt") {
            rename_exclusive(&first, &moved)?;
            fs::write(&first, &assets[0].bytes)?;
            return Err(io::Error::other("publication failure"));
        }
        rename_exclusive(source, target)
    });
    assert!(result.unwrap_err().contains("external changes preserved"));
    assert_eq!(fs::read(&first).unwrap(), assets[0].bytes);
    assert_eq!(fs::read(&moved).unwrap(), assets[0].bytes);
    assert!(!AssetMeta::sidecar_path(&first).exists());
    assert!(!project.path().join("assets/new/second.txt.meta").exists());
    assert_stage_clean(project.path());
}

#[cfg(any(windows, unix))]
#[test]
fn asset_transfer_rejects_redirected_target_directories() {
    let target = project();
    let external = target.path().join("outside");
    fs::create_dir(&external).unwrap();
    fs::create_dir(target.path().join("assets")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&external, target.path().join("assets/redirect")).unwrap();
    #[cfg(windows)]
    super::super::junction(target.path(), r"assets\redirect", "outside");
    assert!(plan(target.path(), &[entry("assets/redirect/item.txt")]).is_err());
    assert_eq!(fs::read_dir(external).unwrap().count(), 0);
}
