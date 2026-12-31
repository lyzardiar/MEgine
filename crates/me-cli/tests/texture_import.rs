use me_asset::{AssetMeta, CookCache, CookedTextureFormat, ImporterKind, TextureImportSettings, load_cooked_texture, meta::read_texture_meta};
use std::{fs, path::Path, process::Command};

#[test]
fn texture_import_cli_cook_uses_updated_sidecar_with_warm_cache() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_editor_runtime");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let project = stage.path();
    let relative = "assets/brick_orm.png";
    let source = project.join(relative);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(64, 32, image::Rgba([197, 170, 120, 255])).save(&source).unwrap();
    let raw = fs::read(&source).unwrap();
    let cook = || Command::new(env!("CARGO_BIN_EXE_me-cli")).arg("cook").arg(project).output().unwrap();
    let assert_cook = || {
        let output = cook();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    assert_cook();
    let cache = CookCache::new(project.join("Library/Cache"), 1 << 20).unwrap();
    let legacy = read_texture_meta(&source, relative, true).unwrap();
    let old_artifact = cache.path_for(legacy.texture.native_cook_key(&raw));
    let old = load_cooked_texture(&old_artifact).unwrap();
    assert_eq!((old.width, old.height, old.format), (64, 32, CookedTextureFormat::Bc7RgbaSrgb));
    assert!(old.mips.len() > 1);

    let texture = TextureImportSettings { srgb: false, normal_map: false, generate_mips: false, max_size: 32, ..Default::default() };
    let mut meta = AssetMeta::for_path(relative, ImporterKind::TextureColor);
    meta.texture = texture;
    meta.write(&source).unwrap();
    let artifact = cache.path_for(texture.native_cook_key(&raw));
    for _ in 0..2 {
        assert_cook();
        let cooked = load_cooked_texture(&artifact).unwrap();
        assert_eq!((cooked.width, cooked.height, cooked.format, cooked.mips.len()), (32, 16, CookedTextureFormat::Bc7RgbaUnorm, 1));
    }
    assert!(old_artifact.is_file());
    meta.texture.desktop_format = me_asset::DesktopTextureFormat::Rgba8;
    meta.write(&source).unwrap();
    let rgba = cache.path_for(meta.texture.native_cook_key(&raw));
    assert_ne!(artifact, rgba);
    for _ in 0..2 {
        assert_cook();
        let cooked = load_cooked_texture(&rgba).unwrap();
        assert_eq!((cooked.width, cooked.height, cooked.format, cooked.mips.len()), (32, 16, CookedTextureFormat::Rgba8Unorm, 1));
    }
    assert_eq!(load_cooked_texture(&artifact).unwrap().format, CookedTextureFormat::Bc7RgbaUnorm);

    fs::write(AssetMeta::sidecar_path(&source), b"(schema_version:2,texture:(max_size:))").unwrap();
    let failed = cook();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("assets/brick_orm.png.meta"));
}
