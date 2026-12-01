use crate::{StagingDir, active_lock::*, cache_inspect::*, cache_journal::*, cache_paths::*, unique_id};
use std::{fs, path::{Path, PathBuf}};

fn fixture() -> (StagingDir, PathBuf) {
    let sandbox = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path().join("旧 工程");
    fs::create_dir(&root).unwrap();
    write(&root.join("meproject.ron"), b"(name: \"legacy\", engine_version: \"2.0.0\", startup_scene: \"assets/scenes/Missing.mscene\")");
    let root = root.canonicalize().unwrap();
    (sandbox, root)
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn cache_stats_conserve_four_classes_and_protected_bytes() {
    let (_sandbox, root) = fixture();
    write(&root.join("Library/Cache").join("ab").join(format!("{}.mcook", "a".repeat(64))), &[0; 44]);
    write(&root.join("Library/Cache/sprite-atlas/catalog.ron"), b"(invalid");
    write(&root.join("Library/Cache/fast_v4/m_0123456789abcdef01234567.bin"), &[0; 55]);
    write(&root.join("Library/Cache/misc.bin"), &[0; 21]);
    write(&root.join("Library/EditorLayouts/user.ron"), &[0; 71]);
    write(&root.join("Library/WebCache/data"), &[0; 87]);
    write(&root.join("Library").join(format!("{QUARANTINE_PREFIX}{}", "a".repeat(32))).join("residue"), &[0; 99]);
    let scan = inspect_project_cache(&root).unwrap();
    assert_eq!(scan, inspect_project_cache(&root).unwrap());
    assert_eq!(scan.health_state, CacheHealthState::QuarantineResidue);
    assert_eq!(scan.subcategories.iter().map(|c| (c.bytes, c.file_count, c.dirty_file_count)).collect::<Vec<_>>(),
        vec![(44, 1, 0), (8, 1, 1), (55, 1, 1), (21, 1, 0)]);
    assert_eq!((scan.cache_root_bytes, scan.cache_file_count, scan.cache_dir_count), (128, 4, 3));
    assert_eq!((scan.reclaimable_total_bytes, scan.reclaimable_file_count), (227, 5));
    assert_eq!(scan.protected_editor_layouts_bytes, 71);
    assert_eq!((scan.unmanaged_library.bytes, scan.unmanaged_library.top_level_entries), (87, vec!["WebCache".to_owned()]));
}

#[test]
fn cache_inspection_of_flat_project_is_zero_write() {
    let (_sandbox, root) = fixture();
    write(&root.join("scenes/old.mscene"), b"legacy source");
    let before = fs::read_dir(&root).unwrap().count();
    assert_eq!(inspect_project_cache(&root).unwrap().health_state, CacheHealthState::Empty);
    assert_eq!(probe_active_sessions(&root).unwrap().0, CacheLockState::Unlocked);
    assert!(!root.join("Library").exists());
    assert_eq!(before, fs::read_dir(&root).unwrap().count());
    assert_eq!(fs::read(root.join("scenes/old.mscene")).unwrap(), b"legacy source");
}

#[test]
fn cache_activity_is_kernel_backed_and_stale_metadata_does_not_block() {
    let (_sandbox, root) = fixture();
    let hub = SharedProjectLock::acquire(&root, ActiveRole::Hub, "Launch").unwrap();
    let editor = SharedProjectLock::acquire(&root, ActiveRole::Editor, "Edit").unwrap();
    let (state, holders) = probe_active_sessions(&root).unwrap();
    assert_eq!(state, CacheLockState::ActiveShared);
    assert_eq!(holders.len(), 2);
    assert!(holders.iter().any(|holder| holder.role == ActiveRole::Editor));
    assert_eq!(ExclusiveProjectLock::acquire(&root, ActiveRole::Hub, "Clean", None).err().unwrap().code, "CacheInUse");
    drop(hub);
    assert_eq!(probe_active_sessions(&root).unwrap().1.len(), 1);
    drop(editor);
    let dir = root.join("Library").join(ACTIVE_SESSIONS_DIR);
    let stale = dir.join("777-ffffffff.ron");
    write(&stale, ron::to_string(&holders[0]).unwrap().as_bytes());
    assert_eq!(probe_active_sessions(&root).unwrap(), (CacheLockState::Unlocked, vec![]));
    assert!(stale.exists());
    let owner = ExclusiveProjectLock::acquire(&root, ActiveRole::Hub, "Rebuild", None).unwrap();
    assert!(!stale.exists());
    assert_eq!(probe_active_sessions(&root).unwrap().0, CacheLockState::ActiveExclusive);
    assert_eq!(SharedProjectLock::acquire(&root, ActiveRole::Player, "Play").err().unwrap().code, "CacheMaintenanceInProgress");
    assert!(verify_delegated_lock_tx(&root, &format!("{}:{}", "a".repeat(32), std::process::id())).is_err());
    drop(owner);
    assert_eq!(fs::metadata(root.join("Library").join(ACTIVE_LOCK_FILE)).unwrap().len(), 0);
}

#[test]
fn cache_link_blocks_without_following_external_tree() {
    let (sandbox, root) = fixture();
    let outside = sandbox.path().join("external");
    write(&outside.join("bait"), b"external data");
    let cache = root.join("Library/Cache");
    write(&cache.join("sibling"), b"keep sibling");
    let link = cache.join("link");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("cmd.exe").creation_flags(0x08000000)
            .args(["/d", "/c", "mklink", "/J"]).arg(to_display_path(&link)).arg(&outside).output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    let scan = inspect_project_cache(&root).unwrap();
    assert_eq!(scan.health_state, CacheHealthState::ReparsePointBlocked);
    assert_eq!(scan.reparse_violations[0].relative_path, "Library/Cache/link");
    #[cfg(windows)]
    assert_eq!(scan.reparse_violations[0].kind, ReparseKind::JunctionOrMountPoint);
    assert_eq!(safe_remove_cache_tree(&root, &cache, true).unwrap_err().code, "ReparsePointBlocked");
    assert_eq!(fs::read(cache.join("sibling")).unwrap(), b"keep sibling");
    assert_eq!(fs::read(outside.join("bait")).unwrap(), b"external data");
    #[cfg(windows)]
    fs::remove_dir(link).unwrap();
}

#[cfg(windows)]
#[test]
fn cache_delete_preflight_rejects_a_real_nondelete_shared_handle() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_sandbox, root) = fixture();
    let cache = root.join("Library/Cache");
    write(&cache.join("a-sibling"), b"unlocked");
    write(&cache.join("z-held"), b"locked");
    let handle = fs::OpenOptions::new().read(true).share_mode(3).open(cache.join("z-held")).unwrap();
    let error = safe_remove_cache_tree(&root, &cache, false).unwrap_err();
    assert_eq!(error.code, "CacheInUse");
    assert!(error.message.contains("OsHandleSharingViolation"));
    assert_eq!(fs::read(cache.join("a-sibling")).unwrap(), b"unlocked");
    assert_eq!(fs::read(cache.join("z-held")).unwrap(), b"locked");
    drop(handle);
    safe_remove_cache_tree(&root, &cache, false).unwrap();
    assert!(!cache.exists());
}

#[test]
fn cache_readonly_authorization_applies_only_to_the_isolated_tree() {
    let (_sandbox, root) = fixture();
    let cache = root.join("Library/Cache");
    let protected = root.join("Library/EditorLayouts/user.ron");
    for path in [&protected, &cache.join("shard")] {
        write(path, b"readonly");
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions).unwrap();
    }
    let id = unique_id().unwrap();
    let quarantine = root.join("Library").join(format!("{QUARANTINE_PREFIX}{id}"));
    assert_eq!(preflight_cache_tree(&root, &cache, false, true).unwrap_err().code, "ReadOnlyBlocked");
    preflight_cache_tree(&root, &cache, true, true).unwrap();
    quarantine_rename(&root, &quarantine).unwrap();
    assert!(fs::metadata(quarantine.join("shard")).unwrap().permissions().readonly());
    rollback_rename(&root, &quarantine).unwrap();
    assert!(fs::metadata(cache.join("shard")).unwrap().permissions().readonly());
    quarantine_rename(&root, &quarantine).unwrap();
    safe_remove_cache_tree(&root, &quarantine, true).unwrap();
    assert!(!quarantine.exists());
    assert!(fs::metadata(&protected).unwrap().permissions().readonly());
    assert_eq!(fs::read(&protected).unwrap(), b"readonly");
    #[cfg(windows)]
    {
        let mut permissions = fs::metadata(&protected).unwrap().permissions();
        permissions.set_readonly(false);
        fs::set_permissions(protected, permissions).unwrap();
    }
}

#[cfg(any(unix, windows))]
#[test]
fn cache_readonly_hard_link_cannot_change_an_external_source() {
    let (_sandbox, root) = fixture();
    let protected = root.join("scenes/original.mscene");
    write(&protected, b"protected");
    let cache = root.join("Library/Cache");
    write(&cache.join("sibling"), b"sibling");
    fs::hard_link(&protected, cache.join("linked.bin")).unwrap();
    let mut permissions = fs::metadata(&protected).unwrap().permissions();
    let original = permissions.clone();
    permissions.set_readonly(true);
    fs::set_permissions(&protected, permissions).unwrap();
    assert!(safe_remove_cache_tree(&root, &cache, true).unwrap_err().message.contains("multiple hard links"));
    assert_eq!(fs::read(cache.join("sibling")).unwrap(), b"sibling");
    assert_eq!(fs::read(&protected).unwrap(), b"protected");
    assert!(fs::metadata(&protected).unwrap().permissions().readonly());
    fs::set_permissions(&protected, original).unwrap();
}

#[test]
fn cache_rebuild_verifies_atlas_catalog_generation_and_pages() {
    use crate::cache_verify::{CacheCookReceipt, verify_rebuilt_cache};
    let (_sandbox, root) = fixture();
    let cache = root.join("Library/Cache");
    let atlas = cache.join("sprite-atlas");
    let generation = atlas.join("generations/00000000-0000-0000-0000-000000000001-aaa-123");
    let guid = "((0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1))";
    let catalog = format!("(magic: \"ME-SPRITE-ATLAS-CATALOG\", schema_version: 1, atlases: [(guid: {guid}, content_key: \"aaa\", generation: \"00000000-0000-0000-0000-000000000001-aaa-123\")])");
    let manifest = format!("(magic: \"ME-SPRITE-ATLAS\", schema_version: 1, atlas_guid: {guid}, content_key: \"aaa\", pages: [(page_index: 0, width: 16)], entries: [])");
    write(&atlas.join("catalog.ron"), catalog.as_bytes());
    write(&generation.join("manifest.ron"), manifest.as_bytes());
    let mut bytes = [0; 44];
    bytes[..8].copy_from_slice(b"MECOOK02");
    let page = generation.join("page-00.mcook");
    write(&page, &bytes);
    let receipt = CacheCookReceipt { textures_cooked: 0, meshes_cooked: 0, sprite_atlases_cooked: 1, sprite_atlas_pages: 1 };
    assert_eq!(verify_rebuilt_cache(&root, receipt).unwrap().cache_file_count, 3);
    fs::remove_file(page).unwrap();
    assert_eq!(verify_rebuilt_cache(&root, receipt).unwrap_err().code, "InvalidRebuiltCache");
}

#[cfg(windows)]
#[test]
fn cache_paths_keep_chinese_extended_paths_and_lexically_normalize() {
    use std::os::windows::ffi::OsStrExt;
    let (_sandbox, root) = fixture();
    let base = root.join("缓存 项目".repeat(15)).join("旧 工程".repeat(38));
    let normalized = to_verbatim_fs_path(&base.join("gone").join("..").join("meproject.ron")).unwrap();
    assert!(normalized.as_os_str().encode_wide().count() >= 260);
    assert_eq!(normalized, base.join("meproject.ron"));
    assert_eq!(to_verbatim_fs_path(&normalized).unwrap(), normalized);
    assert!(!display(&normalized).starts_with(r"\\?\"));
    write(&normalized, b"(name: \"long\", engine_version: \"2.0.0\", startup_scene: \"scenes/Missing.mscene\")");
    write(&base.join("Library/Cache").join("图集".repeat(65)), &[0; 7]);
    assert_eq!(inspect_project_cache(&base).unwrap().cache_root_bytes, 7);
}
