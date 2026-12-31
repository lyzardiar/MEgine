use super::{Phase, command, editor, finish, open, phase, review, workspace};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasEntry, SpriteImportSettings, SpriteKey, SpriteMode};
use me_base::AssetGuid;
use std::{collections::BTreeSet, fs, path::Path};

const ATLAS: &str = "assets/Art/Faces.spriteatlas.ron";
const FOLDER: &str = "assets/Faces";
const SHEET: &str = "assets/Faces/Nested/Face.png";
const NORMAL: &str = "assets/Normals/FaceN.png";
const MOVED: &str = "assets/New/Portrait.png";
const STALE: &str = "assets/FacesArchive/Portrait.png";

fn folder(path: &str) -> SpriteAtlasEntry { SpriteAtlasEntry::Folder { path: path.into() } }

fn explicit(guid: AssetGuid, hint: &str) -> SpriteAtlasEntry {
    SpriteAtlasEntry::Sprite { guid, path: hint.into(), slice_id: 0 }
}

fn write_atlas(root: &Path, entries: Vec<SpriteAtlasEntry>) {
    let path = root.join(ATLAS);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    SpriteAtlas { entries, ..Default::default() }.write(&path).unwrap();
    AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas).write(&path).unwrap();
}

fn write_image(root: &Path, name: &str, importer: ImporterKind, settings: SpriteImportSettings) -> AssetGuid {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([64, 128, 192, 255])).save(&path).unwrap();
    let mut meta = AssetMeta::for_path(name, importer);
    meta.sprite = settings;
    meta.write(&path).unwrap();
    meta.guid
}

fn member_keys(root: &Path) -> BTreeSet<SpriteKey> {
    let atlas = SpriteAtlas::load(&root.join(ATLAS)).unwrap();
    let index = SpriteAssetIndex::scan(root).unwrap();
    atlas.entries.iter().flat_map(|entry| entry.resolve_keys(root, &index).unwrap()).collect()
}

#[cfg(any(windows, unix))]
fn add_redirect(root: &Path) {
    write_image(root, "External/Outside.png", ImporterKind::Sprite, SpriteImportSettings::default());
    #[cfg(windows)]
    super::junction(root, "assets/Faces/Redirect", "External");
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("External"), root.join("assets/Faces/Redirect")).unwrap();
}

#[test]
fn asset_transfer_atlas_reopens_folder_members_and_preserves_files() {
    let stage = workspace();
    let mut from = editor(stage.path().join("Source"));
    let mut app = crate::build_editor_shell_app(true);
    let normal_guid = write_image(&from.project_root, NORMAL, ImporterKind::Sprite, SpriteImportSettings { srgb: false, ..Default::default() });
    let mut sheet = SpriteImportSettings { mode: SpriteMode::Multiple, normal_map_guid: Some(normal_guid), normal_map_path: NORMAL.into(), ..Default::default() };
    let slice_id = sheet.add_slice("Face".into(), [1, 1, 4, 4]).unwrap();
    let sheet_guid = write_image(&from.project_root, SHEET, ImporterKind::Sprite, sheet);
    let moved_guid = write_image(&from.project_root, MOVED, ImporterKind::Sprite, SpriteImportSettings::default());
    write_image(&from.project_root, STALE, ImporterKind::Sprite, SpriteImportSettings::default());
    let texture = "assets/Faces/Texture.png";
    write_image(&from.project_root, texture, ImporterKind::TextureColor, SpriteImportSettings::default());
    let script = "assets/Faces/Nested/Unused.js";
    let unused = from.project_root.join(script);
    fs::write(&unused, "import './Missing.ts';").unwrap();
    AssetMeta::for_path(script, ImporterKind::Script).write(&unused).unwrap();
    #[cfg(any(windows, unix))]
    add_redirect(&from.project_root);
    write_atlas(&from.project_root, vec![folder(FOLDER), folder(r"assets\Faces\.\Nested"), explicit(moved_guid, STALE)]);
    let expected = BTreeSet::from([SpriteKey { guid: sheet_guid, slice_id }, SpriteKey { guid: moved_guid, slice_id: 0 }]);
    assert_eq!(member_keys(&from.project_root), expected);

    from.selected_asset = Some(from.project_root.join(ATLAS));
    open(&mut from, &mut app, true, None);
    finish(&mut from, &mut app);
    let plan = review(&from);
    let package = plan.path.clone();
    assert!(plan.summary.contains("4 assets"));
    for name in [SHEET, NORMAL, MOVED] { assert!(plan.report.contains(&format!("Dependency  {name}"))); }
    for name in [script, texture, STALE, "Outside.png"] { assert!(!plan.report.contains(name)); }
    assert!(!package.exists());
    command("TransferConfirm", &mut from);
    finish(&mut from, &mut app);
    assert!(matches!(phase(&from), Phase::Done(_)), "export did not complete");

    let mut to = editor(stage.path().join("Target"));
    open(&mut to, &mut app, false, Some(&package));
    finish(&mut to, &mut app);
    assert!(review(&to).summary.contains("4 new"));
    assert!(!to.project_root.join(FOLDER).exists());
    command("TransferConfirm", &mut to);
    finish(&mut to, &mut app);
    assert!(matches!(phase(&to), Phase::Done(_)), "import did not complete");
    assert_eq!(member_keys(&to.project_root), expected);
    for name in [ATLAS, SHEET, NORMAL, MOVED] {
        let source = from.project_root.join(name);
        let target = to.project_root.join(name);
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap());
        assert_eq!(fs::read(AssetMeta::sidecar_path(&target)).unwrap(), fs::read(AssetMeta::sidecar_path(&source)).unwrap());
    }
    for name in [script, texture, STALE, "assets/Faces/Redirect"] { assert!(!to.project_root.join(name).exists()); }
}

#[test]
fn asset_transfer_atlas_rejects_invalid_and_unrepresentable_folders() {
    let stage = workspace();
    let mut from = editor(stage.path().join("Source"));
    let mut app = crate::build_editor_shell_app(true);
    let guid = write_image(&from.project_root, SHEET, ImporterKind::Sprite, SpriteImportSettings::default());
    fs::create_dir(from.project_root.join("assets/Empty")).unwrap();
    #[cfg(any(windows, unix))]
    add_redirect(&from.project_root);
    from.selected_asset = Some(from.project_root.join(ATLAS));

    write_atlas(&from.project_root, vec![folder(FOLDER)]);
    open(&mut from, &mut app, true, None);
    finish(&mut from, &mut app);
    let package = review(&from).path.clone();
    write_atlas(&from.project_root, vec![folder("assets/Empty"), explicit(guid, SHEET)]);
    assert_eq!(member_keys(&from.project_root).len(), 1);
    command("TransferConfirm", &mut from);
    finish(&mut from, &mut app);
    assert!(matches!(phase(&from), Phase::Failed(reason) if reason.contains("cannot carry this Atlas folder")));
    assert!(!package.exists());

    let invalid = [
        ("assets/Missing", "not a regular asset directory"),
        (SHEET, "not a regular asset directory"),
        ("assets/../External", "expected a safe project-relative path"),
        #[cfg(any(windows, unix))]
        ("assets/Faces/Redirect", "not a regular asset directory"),
    ];
    for (path, expected) in invalid {
        command("TransferClose", &mut from);
        write_atlas(&from.project_root, vec![folder(path), explicit(guid, SHEET)]);
        open(&mut from, &mut app, true, None);
        finish(&mut from, &mut app);
        assert!(matches!(phase(&from), Phase::Failed(reason) if reason.contains(expected)), "expected failure for {path}");
        assert!(!package.exists());
    }
}

#[test]
fn asset_transfer_atlas_rejects_zero_and_duplicate_sprite_guids() {
    let stage = workspace();
    let mut from = editor(stage.path().join("Source"));
    let mut app = crate::build_editor_shell_app(true);
    write_image(&from.project_root, SHEET, ImporterKind::Sprite, SpriteImportSettings::default());
    write_atlas(&from.project_root, vec![explicit(AssetGuid::ZERO, SHEET)]);
    from.selected_asset = Some(from.project_root.join(ATLAS));
    open(&mut from, &mut app, true, None);
    finish(&mut from, &mut app);
    assert!(matches!(phase(&from), Phase::Failed(reason) if reason.contains("GUID must be nonzero")));

    command("TransferClose", &mut from);
    let other = "assets/Faces/Nested/Duplicate.png";
    write_image(&from.project_root, other, ImporterKind::Sprite, SpriteImportSettings::default());
    fs::copy(AssetMeta::sidecar_path(&from.project_root.join(SHEET)), AssetMeta::sidecar_path(&from.project_root.join(other))).unwrap();
    write_atlas(&from.project_root, vec![folder(FOLDER)]);
    open(&mut from, &mut app, true, None);
    finish(&mut from, &mut app);
    assert!(matches!(phase(&from), Phase::Failed(reason) if reason.contains("Duplicate GUID")));
}
