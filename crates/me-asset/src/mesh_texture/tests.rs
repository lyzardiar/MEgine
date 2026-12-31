use super::*;
use crate::AssetMeta;
use me_platform::MemoryMount;
use std::{fs, sync::Arc};

fn fixture() -> me_project::StagingDir {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/recheck/a2/cold");
    fs::create_dir_all(&artifacts).unwrap();
    me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap()
}

fn png() -> Vec<u8> {
    let mut encoded = Cursor::new(Vec::new());
    RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 4]))
        .write_to(&mut encoded, ImageFormat::Png)
        .unwrap();
    encoded.into_inner()
}

#[test]
fn guid_follows_move_and_rejects_duplicates_and_stale_selection() {
    let dir = fixture();
    let root = dir.path();
    fs::create_dir(root.join("assets")).unwrap();
    let original = "assets/source.png";
    let moved = "assets/moved.png";
    let meta = AssetMeta::for_path(original, ImporterKind::TextureNormal);
    let replacement = AssetMeta::for_path("replacement", ImporterKind::Sprite);
    fs::write(root.join(moved), png()).unwrap();
    meta.write(&root.join(moved)).unwrap();
    fs::write(root.join(original), b"broken image").unwrap();
    replacement.write(&root.join(original)).unwrap();
    let index = Index::scan(root).unwrap();
    let source = index.resolve(Some(meta.guid), original).unwrap();
    assert_eq!(source.path, moved);
    assert_eq!(source.digest, *blake3::hash(&png()).as_bytes());
    assert_eq!(
        source.meta.unwrap(),
        fs::read(root.join("assets/moved.png.meta")).unwrap()
    );
    assert!(read_selected(root, Some(meta.guid), original).is_err());
    assert!(index.resolve(None, original).unwrap().decode().is_err());
    assert!(index.resolve(Some(AssetGuid::ZERO), original).is_err());
    assert!(index.resolve(Some(AssetGuid::from_hash(b"missing")), original).is_err());
    meta.write(&root.join(original)).unwrap();
    assert!(index.resolve(None, original).is_err());
    let conflict = Index::scan(root).unwrap();
    assert!(
        conflict
            .resolve(Some(meta.guid), moved)
            .unwrap_err()
            .contains("Duplicate")
    );
    assert!(conflict.resolve(None, original).is_err());
}

#[test]
fn mounted_pair_keeps_exact_bytes_and_decodes_without_a_project() {
    let mount = Arc::new(MemoryMount::new());
    let path = "assets/colors/hero.PNG";
    let meta = AssetMeta::for_path(path, ImporterKind::TextureColor);
    let bytes = ron::to_string(&meta).unwrap().into_bytes();
    mount.insert(path, png()).unwrap();
    mount.insert(&format!("{path}.meta"), bytes.clone()).unwrap();
    mount.insert("assets/unlisted.png", png()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let index = Index::from_vfs(&vfs, [path, &format!("{path}.meta")]).unwrap();
    let source = index.resolve(Some(meta.guid), "assets/old.png").unwrap();
    assert_eq!(source.decode().unwrap().get_pixel(1, 0).0, [1, 2, 3, 4]);
    assert_eq!(source.meta, Some(bytes));
    assert!(index.resolve(None, "assets/unlisted.png").is_err());
    assert!(index.resolve(Some(meta.guid), "../old.png").is_err());
    mount.insert(&format!("{path}.meta"), b"corrupt".to_vec()).unwrap();
    assert!(index.resolve(Some(meta.guid), path).is_err());
    assert!(Index::from_vfs(&vfs, [path]).unwrap().resolve(None, path).is_err());
}

#[test]
fn texture_import_material_maps_apply_color_and_size_without_changing_data_roles() {
    let mount = Arc::new(MemoryMount::new());
    let path = "assets/brick_orm.png";
    let sidecar = format!("{path}.meta");
    let mut encoded = Cursor::new(Vec::new());
    RgbaImage::from_pixel(64, 32, image::Rgba([128, 64, 32, 170])).write_to(&mut encoded, ImageFormat::Png).unwrap();
    mount.insert(path, encoded.into_inner()).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::TextureColor);
    mount.insert(&sidecar, ron::to_string(&meta).unwrap().into_bytes()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let index = Index::from_vfs(&vfs, [path, sidecar.as_str()]).unwrap();
    let old = index.resolve(Some(meta.guid), path).unwrap();
    assert!(old.material_settings().unwrap().is_none());
    assert_eq!(old.decode_material_pixels(false).unwrap().dimensions(), (64, 32));

    meta.texture.raw_image_filter = SpriteFilterMode::Linear;
    mount.insert(&sidecar, meta.encode_bin().unwrap()).unwrap();
    let filter_only = index.resolve(Some(meta.guid), path).unwrap();
    assert_eq!(filter_only.material_digest(), old.material_digest());
    assert!(filter_only.material_settings().unwrap().is_none());
    meta.texture.desktop_format = crate::DesktopTextureFormat::Rgba8;
    mount.insert(&sidecar, meta.encode_bin().unwrap()).unwrap();
    let format_only = index.resolve(Some(meta.guid), path).unwrap();
    assert_eq!(format_only.material_digest(), old.material_digest());
    assert!(format_only.material_settings().unwrap().is_none());

    meta.texture = TextureImportSettings { srgb: false, normal_map: false, generate_mips: false, max_size: 32, ..Default::default() };
    mount.insert(&sidecar, ron::to_string(&meta).unwrap().into_bytes()).unwrap();
    let updated = index.resolve(Some(meta.guid), path).unwrap();
    assert_eq!(old.digest, updated.digest);
    assert_ne!(old.material_digest(), updated.material_digest());
    let data = updated.decode_material_pixels(false).unwrap();
    assert_eq!(data.dimensions(), (32, 16));
    assert_eq!(data.get_pixel(0, 0).0, [128, 64, 32, 170]);
    let color = updated.decode_material_pixels(true).unwrap();
    assert_eq!(color.dimensions(), (32, 16));
    assert_eq!(color.get_pixel(0, 0).0, [188, 137, 99, 170]);

    meta.texture.raw_image_filter = SpriteFilterMode::Linear;
    meta.texture.desktop_format = crate::DesktopTextureFormat::Rgba8;
    mount.insert(&sidecar, meta.encode_bin().unwrap()).unwrap();
    let explicit_filter = index.resolve(Some(meta.guid), path).unwrap();
    assert_eq!(explicit_filter.material_digest(), updated.material_digest());
    assert_eq!(explicit_filter.decode_material_pixels(true).unwrap(), color);

    meta.importer = ImporterKind::Sprite;
    mount.insert(&sidecar, ron::to_string(&meta).unwrap().into_bytes()).unwrap();
    let sprite = index.resolve(Some(meta.guid), path).unwrap();
    assert_eq!(sprite.decode_material_pixels(true).unwrap().dimensions(), (64, 32));
}

#[test]
fn flat_path_without_identity_and_legacy_json_never_repair_disk() {
    let dir = fixture();
    let root = dir.path();
    fs::create_dir(root.join("scenes")).unwrap();
    fs::write(root.join("color.png"), png()).unwrap();
    let source = Index::scan(root).unwrap().resolve(None, "color.png").unwrap();
    assert_eq!(source.guid, None);
    assert!(source.meta.is_none() && !root.join("color.png.meta").exists());
    let guid = AssetGuid::from_hash(b"legacy");
    assert!(read_selected(root, Some(guid), "color.png").is_err());
    let json = format!(r#"{{"schemaVersion":1,"guid":"{guid}","importer":"texture"}}"#);
    fs::write(root.join("color.png.meta"), &json).unwrap();
    let source = read_selected(root, Some(guid), "color.png").unwrap();
    assert_eq!(source.meta.unwrap(), json.as_bytes());
    for path in [
        "/color.png",
        "../color.png",
        "scenes/../color.png",
        r"C:\color.png",
        "color.png:stream.png",
    ] {
        assert!(read_selected(root, None, path).is_err(), "{path}");
    }
}

#[test]
fn bounded_file_and_header_rejection_happens_before_pixel_decode() {
    let dir = fixture();
    let root = dir.path();
    fs::create_dir(root.join("assets")).unwrap();
    let path = "assets/huge.png";
    fs::File::create(root.join(path))
        .unwrap()
        .set_len(MAX_BYTES as u64 + 1)
        .unwrap();
    assert!(read_selected(root, None, path).unwrap_err().contains("exceeds"));
    let mut encoded = Cursor::new(Vec::new());
    RgbaImage::new(MAX_EDGE + 1, 1)
        .write_to(&mut encoded, ImageFormat::Png)
        .unwrap();
    fs::write(root.join(path), encoded.into_inner()).unwrap();
    assert!(read_selected(root, None, path).unwrap().decode().is_err());
    fs::File::create(root.join("assets/huge.png.meta"))
        .unwrap()
        .set_len(MAX_META as u64 + 1)
        .unwrap();
    assert!(read_selected(root, None, path).unwrap_err().contains("exceeds"));
}

#[test]
fn mounted_jpeg_and_webp_without_sidecars_are_path_only() {
    let mount = Arc::new(MemoryMount::new());
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let formats = [
        ("a.jpg", ImageFormat::Jpeg),
        ("b.JPEG", ImageFormat::Jpeg),
        ("c.webp", ImageFormat::WebP),
    ];
    for (path, format) in formats {
        let mut encoded = Cursor::new(Vec::new());
        image::RgbImage::new(2, 3).write_to(&mut encoded, format).unwrap();
        mount.insert(path, encoded.into_inner()).unwrap();
    }
    let index = Index::from_vfs(&vfs, vfs.list_paths().unwrap()).unwrap();
    for (path, _) in formats {
        let source = index.resolve(None, path).unwrap();
        assert_eq!(source.guid, None);
        assert_eq!(source.decode().unwrap().dimensions(), (2, 3));
        assert!(index.resolve(Some(AssetGuid::from_hash(b"missing")), path).is_err());
    }
}

#[test]
fn orphan_image_sidecar_conflicts_with_a_live_guid() {
    let mount = Arc::new(MemoryMount::new());
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let path = "assets/a.png";
    let meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    mount.insert(path, png()).unwrap();
    for sidecar in ["assets/a.png.meta", "assets/lost.webp.meta"] {
        mount
            .insert(sidecar, ron::to_string(&meta).unwrap().into_bytes())
            .unwrap();
    }
    let index = Index::from_vfs(&vfs, vfs.list_paths().unwrap()).unwrap();
    assert!(index.resolve(Some(meta.guid), path).unwrap_err().contains("Duplicate"));
    assert!(index.resolve(None, path).is_err());
}

#[cfg(unix)]
#[test]
fn linked_parent_and_sidecar_are_rejected_in_native_and_os_mount_reads() {
    use std::os::unix::fs::symlink;
    let dir = fixture();
    let root = dir.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::create_dir(root.join("outside")).unwrap();
    fs::write(root.join("outside/a.png"), png()).unwrap();
    fs::write(root.join("assets/b.png"), png()).unwrap();
    fs::write(
        root.join("outside/meta"),
        format!("guid: {}", AssetGuid::from_hash(b"external")),
    )
    .unwrap();
    symlink(root.join("outside"), root.join("assets/link")).unwrap();
    symlink(root.join("outside/meta"), root.join("assets/b.png.meta")).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, Arc::new(me_platform::OsDirectoryMount::new(root)));
    let paths = ["assets/link/a.png", "assets/b.png"];
    let mounted = Index::from_vfs(&vfs, paths).unwrap();
    for path in paths {
        assert!(read_selected(root, None, path).is_err());
        assert!(mounted.resolve(None, path).is_err());
    }
}
