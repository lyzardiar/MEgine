use super::*;
use crate::{AssetMeta, ImporterKind};
use image::Rgba;
use std::{fs, path::PathBuf};

fn workspace() -> me_project::StagingDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().join("tmp/docs-artifacts/window-icon");
    fs::create_dir_all(&root).unwrap();
    me_project::StagingDir::new(&root).unwrap()
}

fn png(pixels: &RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes).write_image(pixels.as_raw(), pixels.width(), pixels.height(), image::ExtendedColorType::Rgba8).unwrap();
    bytes
}

fn fixture(root: &Path, name: &str, pixels: &RgbaImage) -> (PathBuf, AssetMeta) {
    let relative = format!("assets/{name}");
    let meta = AssetMeta::for_path(&relative, ImporterKind::TextureColor);
    let source = root.join(relative);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, png(pixels)).unwrap();
    meta.write(&source).unwrap();
    (source, meta)
}

#[test]
fn window_icon_keeps_guid_on_rename_and_preserves_alpha() {
    let project = workspace();
    let pixels = RgbaImage::from_fn(2, 2, |x, y| Rgba([200, 100, 50, (x * 64 + y * 128) as u8]));
    let (source, meta) = fixture(project.path(), "Before.png", &pixels);
    let renamed = source.with_file_name("After.png");
    fs::rename(&source, &renamed).unwrap();
    fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&renamed)).unwrap();
    assert_eq!(from_project(project.path(), meta.guid).unwrap(), pixels);

    let package = project.path().join(PACKAGE_PATH);
    fs::create_dir_all(package.parent().unwrap()).unwrap();
    fs::write(&package, packaged_png(&pixels).unwrap()).unwrap();
    assert_eq!(from_package(project.path()).unwrap(), pixels);
}

#[test]
fn window_icon_rejects_duplicate_and_non_color_guid() {
    let project = workspace();
    let (source, mut meta) = fixture(project.path(), "A.png", &RgbaImage::new(1, 1));
    let copy = source.with_file_name("B.png");
    fs::copy(&source, &copy).unwrap();
    meta.write(&copy).unwrap();
    assert!(from_project(project.path(), meta.guid).unwrap_err().contains("duplicate GUID"));
    assert_eq!(validate_selected(project.path(), Path::new("assets/A.png")).unwrap(), meta.guid);

    fs::remove_file(copy).unwrap();
    meta.texture.normal_map = true;
    meta.write(&source).unwrap();
    assert!(from_project(project.path(), meta.guid).is_err());
    meta.texture.normal_map = false;
    meta.importer = ImporterKind::Sprite;
    meta.write(&source).unwrap();
    assert!(from_project(project.path(), meta.guid).is_err());
    assert!(from_project(project.path(), AssetGuid::ZERO).is_err());
}

#[test]
fn window_icon_validates_only_the_selected_path() {
    let project = workspace();
    let relative = Path::new("assets/Icon.png");
    let (source, mut meta) = fixture(project.path(), "Icon.png", &RgbaImage::new(257, 257));
    let sidecar = AssetMeta::sidecar_path(&source);
    let select = || validate_selected(project.path(), relative);
    assert_eq!(select().unwrap(), meta.guid);
    assert!(validate_selected(project.path(), Path::new("../other/Icon.png")).is_err());
    assert!(validate_selected(project.path(), &source).is_err());
    let outside = project.path().join("Outside.png");
    fs::copy(&source, &outside).unwrap();
    meta.write(&outside).unwrap();
    assert!(validate_selected(project.path(), Path::new("Outside.png")).is_err());

    fs::remove_file(&sidecar).unwrap();
    assert!(select().is_err());
    fs::write(&sidecar, b"(guid: Broken)").unwrap();
    assert!(select().is_err());
    meta.texture.normal_map = true;
    meta.write(&source).unwrap();
    assert!(select().is_err());
    meta.texture.normal_map = false;
    meta.write(&source).unwrap();
    let link = project.path().join("linked.meta");
    fs::hard_link(&sidecar, &link).unwrap();
    assert!(select().is_err());
    assert!(from_project(project.path(), meta.guid).is_err());
    fs::remove_file(link).unwrap();
    let schema = meta.schema_version;
    meta.schema_version = ASSET_META_SCHEMA_VERSION + 1;
    fs::write(&sidecar, ron::to_string(&meta).unwrap()).unwrap();
    assert!(select().is_err());
    assert!(from_project(project.path(), meta.guid).is_err());
    meta.schema_version = schema;
    meta.write(&source).unwrap();
    fs::write(&source, png(&RgbaImage::new(2, 1))).unwrap();
    assert!(select().is_err());
    fs::write(&source, b"\x89PNG\r\n\x1a\n").unwrap();
    assert!(select().is_err());
}

#[test]
fn window_icon_resizes_and_rejects_invalid_source_bounds() {
    let project = workspace();
    let pixels = RgbaImage::from_fn(512, 512, |x, _| if x % 2 == 0 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 0]) });
    let (source, meta) = fixture(project.path(), "Sized.png", &pixels);
    let resized = from_project(project.path(), meta.guid).unwrap();
    assert_eq!(resized.dimensions(), (256, 256));
    let pixel = resized.get_pixel(100, 100);
    assert_eq!(&pixel.0[..3], &[255, 0, 0]);
    assert!((126..=129).contains(&pixel[3]));

    let side = MAX_SOURCE_EDGE;
    assert!(check_square(side, side, side).is_ok());
    assert!(check_square(side + 1, side + 1, side).is_err());
    for (width, height) in [(2, 1), (side + 1, 1)] {
        fs::write(&source, png(&RgbaImage::new(width, height))).unwrap();
        assert!(from_project(project.path(), meta.guid).is_err());
    }
    fs::write(&source, b"\x89PNG\r\n\x1a\n").unwrap();
    assert!(from_project(project.path(), meta.guid).is_err());
    fs::OpenOptions::new().write(true).open(&source).unwrap().set_len(MAX_SOURCE_BYTES as u64 + 1).unwrap();
    assert!(from_project(project.path(), meta.guid).unwrap_err().contains("16 MiB"));
}

#[test]
fn window_icon_enforces_package_format_dimensions_size_and_links() {
    let project = workspace();
    let path = project.path().join(PACKAGE_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(from_package(project.path()).is_err());
    assert!(packaged_png(&RgbaImage::new(0, 0)).is_err());
    for (width, height) in [(2, 1), (MAX_ICON_EDGE + 1, MAX_ICON_EDGE + 1)] {
        let invalid = RgbaImage::new(width, height);
        assert!(packaged_png(&invalid).is_err());
        fs::write(&path, png(&invalid)).unwrap();
        assert!(from_package(project.path()).is_err());
    }
    fs::write(&path, b"GIF89a").unwrap();
    assert!(from_package(project.path()).unwrap_err().contains("expected a PNG"));
    fs::write(&path, b"\x89PNG\r\n\x1a\n").unwrap();
    assert!(from_package(project.path()).is_err());
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(MAX_PACKAGE_BYTES as u64 + 1).unwrap();
    assert!(from_package(project.path()).unwrap_err().contains("1 MiB"));

    fs::write(&path, packaged_png(&RgbaImage::new(1, 1)).unwrap()).unwrap();
    fs::hard_link(&path, project.path().join("duplicate.png")).unwrap();
    assert!(from_package(project.path()).is_err());
}

#[cfg(windows)]
#[test]
fn window_icon_rejects_redirected_package_folders() {
    use std::os::windows::process::CommandExt;
    for target in [r"Package\Original", "Outside"] {
        let temp = workspace();
        let package = temp.path().join("Package");
        fs::create_dir_all(package.join("Library")).unwrap();
        fs::create_dir_all(temp.path().join(target)).unwrap();
        let bytes = packaged_png(&RgbaImage::new(1, 1)).unwrap();
        fs::write(temp.path().join(target).join("WindowIcon.png"), &bytes).unwrap();
        let output = std::process::Command::new("cmd.exe").creation_flags(0x08000000)
            .current_dir(me_project::cache_paths::to_display_path(temp.path()))
            .args(["/d", "/c", "mklink", "/J", r"Package\Library\Player", target]).output().unwrap();
        assert!(output.status.success(), "fixture junction: {}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(fs::read(package.join(PACKAGE_PATH)).unwrap(), bytes);
        assert!(from_package(&package).is_err());
    }
}

#[test]
#[cfg(unix)]
fn window_icon_rejects_symlinks_inside_and_outside_the_package() {
    let project = workspace();
    let other = workspace();
    let path = project.path().join(PACKAGE_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    for root in [project.path(), other.path()] {
        let target = root.join("target.png");
        fs::write(&target, packaged_png(&RgbaImage::new(1, 1)).unwrap()).unwrap();
        std::os::unix::fs::symlink(target, &path).unwrap();
        assert!(from_package(project.path()).is_err());
        fs::remove_file(&path).unwrap();
    }
}
