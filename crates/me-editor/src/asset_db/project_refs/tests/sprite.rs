use super::{put, transfer, transfer_fixture};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use std::path::Path;

const COLOR: &str = "assets/Sprites/Color.png";
const NORMAL: &str = "assets/Sprites/Normal.png";

fn put_color(root: &Path, guid: Option<AssetGuid>, hint: &str) {
    let mut meta = AssetMeta::for_path(COLOR, ImporterKind::Sprite);
    meta.sprite.normal_map_guid = guid;
    meta.sprite.normal_map_path = hint.into();
    meta.write(&put(root, COLOR, "pixels")).unwrap();
}

fn put_normal(root: &Path, name: &str) -> AssetGuid {
    let mut meta = AssetMeta::for_path(name, ImporterKind::Sprite);
    meta.sprite.srgb = false;
    meta.write(&put(root, name, "pixels")).unwrap();
    meta.guid
}

#[test]
fn asset_transfer_sprite_normal_uses_guid_after_move() {
    let temp = transfer_fixture();
    let root = temp.path();
    let moved = "assets/Sprites/Renamed.png";
    let guid = put_normal(root, moved);
    put_normal(root, NORMAL);
    put_color(root, Some(guid), NORMAL);
    assert_eq!(transfer(root, &[COLOR]).unwrap(), [COLOR, moved]);
}

#[test]
fn asset_transfer_sprite_normal_uses_normalized_path_without_guid() {
    let temp = transfer_fixture();
    let root = temp.path();
    put_normal(root, NORMAL);
    put_color(root, None, r"  assets\Sprites\.\Normal.png  ");
    assert_eq!(transfer(root, &[COLOR]).unwrap(), [COLOR, NORMAL]);
}

#[test]
fn asset_transfer_sprite_normal_rejects_unresolved_targets() {
    let temp = transfer_fixture();
    let root = temp.path();
    put_color(root, None, NORMAL);
    assert!(transfer(root, &[COLOR]).unwrap_err().contains("Unresolved Sprite normal map"));

    put(root, NORMAL, "pixels");
    assert!(transfer(root, &[COLOR]).unwrap_err().contains("expected a Sprite texture"));

    put_normal(root, NORMAL);
    put_color(root, Some(AssetGuid::from_hash(b"removed normal")), NORMAL);
    assert!(transfer(root, &[COLOR]).unwrap_err().contains("Unresolved Sprite normal map"));
}
