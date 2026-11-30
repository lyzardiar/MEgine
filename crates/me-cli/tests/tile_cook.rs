use me_asset::{AssetMeta, ImporterKind, SpriteKey, TileAsset};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn cook(path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_me-cli")).args(["cook"]).arg(path).output().unwrap()
}

#[test]
fn tile_cook_reports_resolved_edges_and_rejects_invalid_references() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let project = Project(std::env::temp_dir().join(format!("mengine-tile-cook-{}-{stamp}", std::process::id())));
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let sprite_path = "assets/Swatches.png";
    let png = project.0.join(sprite_path);
    image::RgbaImage::from_pixel(16, 8, image::Rgba([255, 0, 0, 255])).save(&png).unwrap();
    let mut source = AssetMeta::for_path(sprite_path, ImporterKind::Sprite);
    source.sprite.next_slice_id = 3;
    let slice_id = source.sprite.add_slice("Red".into(), [0, 0, 8, 8]).unwrap();
    source.write(&png).unwrap();
    let authored = TileAsset::new(SpriteKey { guid: source.guid, slice_id }, sprite_path);
    let tile = authored.create(&project.0, "assets/Red.tile.ron").unwrap();

    let result = cook(&project.0);
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert!(stdout.contains("Validated 1 Tile -> Sprite dependencies"));
    assert!(stdout.contains("Cooked 1 textures"));
    assert!(!stdout.contains("Sprite Atlas catalog"));

    let moved = project.0.join("assets/Moved.png");
    fs::rename(AssetMeta::sidecar_path(&png), AssetMeta::sidecar_path(&moved)).unwrap();
    fs::rename(&png, &moved).unwrap();
    let result = cook(&project.0);
    assert!(result.status.success());
    let console = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    assert!(console.contains("stale Sprite path hint") && console.contains("assets/Moved.png"), "{console}");

    let mut missing_slice = source.clone();
    missing_slice.sprite.slices.clear();
    missing_slice.write(&moved).unwrap();
    let failed = cook(&project.0);
    assert!(!failed.status.success());
    let error = String::from_utf8_lossy(&failed.stderr);
    assert!(error.contains("assets/Red.tile.ron") && error.contains("missing slice ID 3"), "{error}");
    assert!(error.contains(&tile.meta.guid.to_string()) && error.contains(&source.guid.to_string()), "{error}");

    fs::remove_file(AssetMeta::sidecar_path(&tile.path)).unwrap();
    let missing = cook(&project.0);
    assert!(!missing.status.success());
    let error = String::from_utf8_lossy(&missing.stderr);
    assert!(error.contains("assets/Red.tile.ron") && error.contains("missing or non-regular Tile sidecar"), "{error}");

    tile.meta.write(&tile.path).unwrap();
    source.write(&moved).unwrap();
    let recovered = cook(&project.0);
    assert!(recovered.status.success(), "{}", String::from_utf8_lossy(&recovered.stderr));
    assert!(String::from_utf8_lossy(&recovered.stdout).contains("Validated 1 Tile -> Sprite dependencies"));
}
