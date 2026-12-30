use super::{AssetError, collect, project_asset_files};
use std::{fs, path::Path};

fn put(root: &Path, relative: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"fixture").unwrap();
}

fn assert_layout(root: &Path, flat: bool, expected: &[&str]) {
    let (actual_flat, files) = project_asset_files(root).unwrap();
    assert_eq!(actual_flat, flat);
    let expected: Vec<_> = expected.iter().map(|&relative| (relative.to_owned(), root.join(relative))).collect();
    assert_eq!(files, expected);
}

#[test]
fn native_mount_sorts_only_assets_and_skips_hidden_entries_at_every_depth() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    for relative in ["assets/z.png", "assets/target/kept.png", "scenes/legacy.png", "assets/.hidden/ignored.png",
        "assets/b/.hidden.png", "assets/b/a.png.meta", "assets/b/a.png", "assets/tmp/kept.png", "assets/Library/kept.png", "outside.png"] {
        put(root, relative);
    }
    assert_eq!(me_project::asset_mount(root), root.join("assets"));
    assert_layout(root, false, &["assets/Library/kept.png", "assets/b/a.png", "assets/b/a.png.meta", "assets/target/kept.png", "assets/tmp/kept.png", "assets/z.png"]);
}

#[test]
fn flat_mount_requires_scenes_directory_and_reserves_names_only_at_its_root() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    put(root, "scenes");
    put(root, "z.png");
    assert_eq!(me_project::asset_mount(root), root.join("assets"));
    assert_layout(root, false, &[]);
    fs::remove_file(root.join("scenes")).unwrap();

    for relative in ["tmp/ignored.png", "target/ignored.png", "lIbRaRy/ignored.png", ".hidden/ignored.png", "nested/.hidden/ignored.png",
        "nested/tmp/kept.png", "nested/target/kept.png", "nested/Library/kept.png", "scenes/Room.mscene.ron", "a.png"] {
        put(root, relative);
    }
    put(root, me_project::PROJECT_FILE);
    assert_eq!(me_project::asset_mount(root), root);
    assert_layout(root, true, &["a.png", "nested/Library/kept.png", "nested/target/kept.png", "nested/tmp/kept.png", "scenes/Room.mscene.ron", "z.png"]);
}

#[test]
fn non_directory_assets_root_is_rejected_even_when_scenes_exists() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    put(root, "assets");
    fs::create_dir(root.join("scenes")).unwrap();
    let assets = root.join("assets");
    assert_eq!(me_project::asset_mount(root), assets);
    assert!(matches!(project_asset_files(root), Err(AssetError::InvalidSprite(_))));
    let mut files = Vec::new();
    assert!(collect(&assets, "assets", &mut files).is_err());
    assert!(files.is_empty());
}

#[cfg(any(windows, unix))]
struct DirectoryLink(std::path::PathBuf);

#[cfg(any(windows, unix))]
impl DirectoryLink {
    fn new(path: std::path::PathBuf, target: &Path) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use me_project::cache_paths::to_display_path;
            let output = std::process::Command::new("cmd.exe").creation_flags(0x08000000)
                .args(["/d", "/c", "mklink", "/J"]).arg(to_display_path(&path)).arg(to_display_path(target)).output().unwrap();
            assert!(output.status.success(), "Could not create fixture junction: {output:?}");
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, &path).unwrap();
        Self(path)
    }
}

#[cfg(any(windows, unix))]
impl Drop for DirectoryLink {
    fn drop(&mut self) {
        #[cfg(windows)]
        let _ = fs::remove_dir(&self.0);
        #[cfg(unix)]
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(any(windows, unix))]
#[test]
fn directory_links_are_skipped_in_both_layouts_and_rejected_as_native_root() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let outside = stage.path().join("outside");
    put(&outside, "bait.png");

    let native = stage.path().join("native");
    put(&native, "assets/folder/nested/ordinary.png");
    let _native_link = DirectoryLink::new(native.join("assets").join("folder").join("redirect"), &outside);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("bait.png"), native.join("assets/file-link.png")).unwrap();
        std::os::unix::fs::symlink(outside.join("missing.png"), native.join("assets/dangling.png")).unwrap();
    }
    assert_layout(&native, false, &["assets/folder/nested/ordinary.png"]);

    let flat = stage.path().join("flat");
    put(&flat, "scenes/Local.mscene.ron");
    let _flat_link = DirectoryLink::new(flat.join("redirect"), &outside);
    assert_layout(&flat, true, &["scenes/Local.mscene.ron"]);

    let redirected_root = stage.path().join("redirected-root");
    fs::create_dir_all(redirected_root.join("scenes")).unwrap();
    let _assets_link = DirectoryLink::new(redirected_root.join("assets"), &outside);
    assert!(matches!(project_asset_files(&redirected_root), Err(AssetError::InvalidSprite(_))));
    assert_eq!(fs::read(outside.join("bait.png")).unwrap(), b"fixture");
}
