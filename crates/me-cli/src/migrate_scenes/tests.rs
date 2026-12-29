use super::*;
use crate::project_checks::tests::fixture;
use me_asset::ImporterKind;
use me_project::{PROJECT_FILE, active_lock::SharedProjectLock};
use std::fs;

const OLD_RON: &[u8] = include_bytes!("../../../../assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.ron");
const OLD_BIN: &[u8] = include_bytes!("../../../../assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin");
const RON: &str = "assets/scenes/Old.mscene.ron";
const BIN: &str = "assets/scenes/Old.mscene.bin";
const META: &str = "assets/scenes/Old.mscene.ron.meta";

fn legacy(root: &Path) -> Vec<u8> {
    fs::write(root.join(RON), OLD_RON).unwrap();
    fs::write(root.join(BIN), OLD_BIN).unwrap();
    let mut meta = AssetMeta::for_path(RON, ImporterKind::Scene);
    meta.schema_version = 1;
    meta.texture.srgb = false;
    let text = ron::to_string(&meta).unwrap().replacen('(', "(vendor_field:42,", 1);
    let bytes = format!("\u{feff}// schema_version: 1\r\n{text}\r\n").into_bytes();
    fs::write(root.join(META), &bytes).unwrap();
    bytes
}

fn all() -> Options { Options { include_meta: true, ..Options::default() } }
fn restore(id: &str) -> Options { Options { restore: Some(id.to_owned()), ..Options::default() } }

#[test]
fn rejects_typos_and_conflicting_modes_before_opening_a_project() {
    let parse = |args: &str| Options::parse(&args.split_whitespace().map(OsString::from).collect::<Vec<_>>()).is_ok();
    assert!(parse("project --include-meta --dry-run"));
    assert!(parse("project --dry-run --restore 0123456789abcdef0123456789abcdef"));
    for args in ["", "--dry-run", "p --dryrun", "p --dry-run --dry-run", "p --restore", "p --restore ../a", "p --restore 0123456789abcdef0123456789abcdef --include-meta"] {
        assert!(!parse(args), "{args}");
    }
}

#[test]
fn upgrades_the_original_v97_archive_and_restores_it_byte_for_byte() {
    let (_scratch, project) = fixture();
    let original = include_bytes!("../../../me-scene-importer/tests/fixtures/mscene97-original.bin");
    let path = project.root.join(BIN);
    fs::write(&path, original).unwrap();
    let (expected, diagnostics) = load_scene_bin_bytes_with_diagnostics(&path, original).unwrap();
    assert_eq!(diagnostics.source_schema_version, 97);
    assert!(expected.entities[0].rig_3d.is_none());
    let id = run(&project.root, &Options::default()).unwrap().unwrap();
    assert_eq!(me_scene::load_scene_bin(&path).unwrap(), expected);
    assert!(run(&project.root, &Options::default()).unwrap().is_none());
    run(&project.root, &restore(&id)).unwrap();
    assert_eq!(fs::read(path).unwrap(), original.as_slice());
}

#[test]
fn reads_both_old_archives_preserves_current_bytes_and_round_trips_sidecars() {
    let (_scratch, project) = fixture();
    let root = &project.root;
    let old_meta = legacy(root);
    let current = root.join("assets/scenes/Main.mscene.ron");
    let untouched = fs::read(&current).unwrap();
    assert!(run(root, &Options { dry_run: true, ..all() }).unwrap().is_none());
    assert!(!root.join("Library").exists());
    assert_eq!(fs::read(root.join(RON)).unwrap(), OLD_RON);
    let id = run(root, &all()).unwrap().unwrap();
    let text = me_scene::load_scene_ron(&root.join(RON)).unwrap();
    let binary = me_scene::load_scene_bin(&root.join(BIN)).unwrap();
    assert_eq!(text, binary);
    assert_eq!(text.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(text, me_scene_importer::load_scene_ron_bytes_with_diagnostics(&root.join(RON), OLD_RON).unwrap().0);
    let new_meta = fs::read_to_string(root.join(META)).unwrap();
    assert_eq!(new_meta.replace("schema_version:2", "schema_version:1").as_bytes(), old_meta);
    assert_eq!(AssetMeta::parse_bytes(new_meta.as_bytes()).unwrap().schema_version, 2);
    assert_eq!(fs::read(&current).unwrap(), untouched);
    assert!(run(root, &all()).unwrap().is_none());
    assert_eq!(fs::read_dir(root.join(backup::BASE)).unwrap().count(), 1);
    run(root, &Options { dry_run: true, ..restore(&id) }).unwrap();
    assert_eq!(fs::read_to_string(root.join(META)).unwrap(), new_meta);
    run(root, &restore(&id)).unwrap();
    run(root, &restore(&id)).unwrap();
    assert_eq!(fs::read(root.join(META)).unwrap(), old_meta);
    assert_eq!(fs::read(root.join(RON)).unwrap(), OLD_RON);
    assert_eq!(fs::read(root.join(BIN)).unwrap(), OLD_BIN);
}

#[test]
fn corrupt_or_unsupported_inputs_and_active_sessions_block_the_entire_batch() {
    let (_scratch, project) = fixture();
    let root = &project.root;
    let old_meta = legacy(root);
    let bad = root.join("assets/scenes/Z.mscene.ron");
    fs::write(&bad, b"(schema_version:999,name:\"Future\",entities:[])").unwrap();
    assert!(run(root, &all()).is_err());
    assert_eq!(fs::read(root.join(BIN)).unwrap(), OLD_BIN);
    fs::remove_file(bad).unwrap();
    for bytes in [b"guid: legacy".to_vec(), String::from_utf8(old_meta.clone()).unwrap().replace("schema_version:1", "schema_version:99").into_bytes()] {
        fs::write(root.join(META), &bytes).unwrap();
        assert!(run(root, &all()).is_err());
        assert_eq!(fs::read(root.join(META)).unwrap(), bytes);
    }
    fs::write(root.join(META), old_meta).unwrap();
    let _active = SharedProjectLock::acquire(root, ActiveRole::Cli, "MigrateTest").unwrap();
    assert!(run(root, &all()).is_err());
    assert!(run(root, &Options { dry_run: true, ..all() }).is_ok());
    assert!(!root.join(backup::BASE).exists());
    assert_eq!(fs::read(root.join(RON)).unwrap(), OLD_RON);
}

#[test]
fn restores_from_the_actual_written_prefix_and_tolerates_interrupted_restore() {
    let (_scratch, project) = fixture();
    let root = &project.root;
    let original = legacy(root);
    let revision = files::digest(&fs::read(root.join(PROJECT_FILE)).unwrap());
    let paths = files::inventory(&project, true).unwrap();
    let (plan, _) = upgrade(root, &paths).unwrap();
    assert_eq!(plan.len(), 3);
    let id = backup::save(root, &revision, &plan).unwrap();
    run(root, &restore(&id)).unwrap();
    backup::apply(root, &revision, &plan[..2]).unwrap();
    let (revert, skipped) = backup::restore(root, &revision, &id, &paths).unwrap();
    assert_eq!((revert.len(), skipped), (2, 1));
    backup::apply(root, &revision, &revert[..1]).unwrap();
    run(root, &restore(&id)).unwrap();
    assert_eq!(fs::read(root.join(BIN)).unwrap(), OLD_BIN);
    assert_eq!(fs::read(root.join(RON)).unwrap(), OLD_RON);
    assert_eq!(fs::read(root.join(META)).unwrap(), original);
}

#[test]
fn late_conflict_rolls_back_only_own_files_and_restore_rejects_external_edits() {
    let (_scratch, project) = fixture();
    let root = &project.root;
    let original = legacy(root);
    let revision = files::digest(&fs::read(root.join(PROJECT_FILE)).unwrap());
    let (plan, _) = upgrade(root, &files::inventory(&project, true).unwrap()).unwrap();
    fs::write(root.join(META), "external").unwrap();
    assert!(backup::apply(root, &revision, &plan).is_err());
    assert_eq!(fs::read(root.join(BIN)).unwrap(), OLD_BIN);
    assert_eq!(fs::read(root.join(RON)).unwrap(), OLD_RON);
    assert_eq!(fs::read(root.join(META)).unwrap(), b"external");
    fs::write(root.join(META), original).unwrap();
    let id = run(root, &all()).unwrap().unwrap();
    let saved = fs::read(root.join(BIN)).unwrap();
    let upgraded = fs::read(root.join(META)).unwrap();
    fs::write(root.join(META), "user edit").unwrap();
    assert!(run(root, &restore(&id)).unwrap_err().contains("modified since upgrade"));
    assert_eq!(fs::read(root.join(BIN)).unwrap(), saved);
    fs::write(root.join(META), upgraded).unwrap();
    fs::write(root.join(backup::BASE).join(&id).join("2.original"), b"corrupt").unwrap();
    assert!(run(root, &restore(&id)).unwrap_err().contains("checksum"));
    assert_eq!(fs::read(root.join(BIN)).unwrap(), saved);
}

#[test]
fn metadata_requires_the_same_source_and_scene_only_mode_preserves_legacy_sidecars() {
    let (_scratch, project) = fixture();
    let root = &project.root;
    let original = legacy(root);
    let id = run(root, &Options::default()).unwrap().unwrap();
    assert_eq!(fs::read(root.join(META)).unwrap(), original);
    fs::write(root.join(META), "changed identity").unwrap();
    assert!(run(root, &restore(&id)).unwrap_err().contains("companion"));
    fs::write(root.join(META), original).unwrap();
    let id = run(root, &all()).unwrap().unwrap();
    fs::write(root.join(RON), "external").unwrap();
    assert!(run(root, &restore(&id)).unwrap_err().contains("companion"));
    assert_eq!(AssetMeta::parse_bytes(&fs::read(root.join(META)).unwrap()).unwrap().schema_version, 2);
}

#[test]
fn excludes_generated_files_and_nested_projects() {
    let (_scratch, project) = fixture();
    let root = &project.root;
    for dir in ["Library", "assets/.git", "assets/Build", "assets/node_modules", "assets/other"] {
        let dir = root.join(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("bad.mscene.ron"), b"ignored").unwrap();
    }
    fs::write(root.join("assets/other").join(PROJECT_FILE), b"nested").unwrap();
    assert!(run(root, &all()).unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn refuses_a_linked_backup_tree_and_ignores_linked_assets() {
    use std::os::unix::fs::symlink;
    let (scratch, project) = fixture();
    let root = &project.root;
    let elsewhere = me_project::StagingDir::new(scratch.path()).unwrap();
    fs::write(elsewhere.path().join("bad.mscene.ron"), b"ignored").unwrap();
    symlink(elsewhere.path(), root.join("assets/linked")).unwrap();
    assert!(run(root, &all()).unwrap().is_none());
    legacy(root);
    symlink(elsewhere.path(), root.join(backup::BASE)).unwrap();
    assert!(run(root, &all()).is_err());
    assert_eq!(fs::read(root.join(BIN)).unwrap(), OLD_BIN);
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn replacement_of_an_open_file_rolls_back_the_written_prefix() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_scratch, project) = fixture();
    let root = &project.root;
    legacy(root);
    let handle = fs::OpenOptions::new().read(true).share_mode(1).open(root.join(RON)).unwrap();
    assert!(run(root, &all()).unwrap_err().contains("Backup retained"));
    assert_eq!(fs::read(root.join(BIN)).unwrap(), OLD_BIN);
    drop(handle);
    assert!(run(root, &all()).unwrap().is_some());
}
