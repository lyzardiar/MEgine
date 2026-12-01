//! Original small SFNT fixtures for font import and identity tests.

use crate::{AssetMeta, FontAssetIndex, FontAssetIssue, FontImportSettings, FontOutlineKind, FontStyle, FontSummary, ImporterKind, import_font};
use me_base::{AssetGuid, FontAssetRef};
use std::{fs, path::Path, sync::Arc};

fn u16_at(bytes: &mut [u8], offset: usize, value: u16) { bytes[offset..offset + 2].copy_from_slice(&value.to_be_bytes()); }
fn u32_at(bytes: &mut [u8], offset: usize, value: u32) { bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes()); }

fn font(family: &str, fs_type: u16, bitmap_only: bool) -> Vec<u8> {
    let mut head = vec![0; 54];
    u32_at(&mut head, 0, 0x0001_0000);
    u32_at(&mut head, 12, 0x5f0f_3cf5);
    u16_at(&mut head, 18, 1000);
    let mut hhea = vec![0; 36];
    u32_at(&mut hhea, 0, 0x0001_0000);
    for (offset, value) in [(4, 800), (6, -200), (8, 50), (34, 2)] { u16_at(&mut hhea, offset, value as u16); }
    let mut maxp = vec![0; 32];
    u32_at(&mut maxp, 0, 0x0001_0000);
    u16_at(&mut maxp, 4, 2);
    let mut os2 = vec![0; 78];
    u16_at(&mut os2, 4, 650);
    u16_at(&mut os2, 8, fs_type);
    u16_at(&mut os2, 62, 1);
    let mut cmap = vec![0; 40];
    for (offset, value) in [(2, 1), (4, 3), (6, 10), (12, 12)] { u16_at(&mut cmap, offset, value); }
    for (offset, value) in [(8, 12), (16, 28), (24, 1), (28, 65), (32, 65), (36, 1)] { u32_at(&mut cmap, offset, value); }
    let mut hmtx = vec![0; 8];
    u16_at(&mut hmtx, 0, 600);
    u16_at(&mut hmtx, 4, 600);
    let names = [(1, 0x0409, "Family fallback"), (6, 0x0409, "Fixture-Regular"), (16, 0x0411, "Other name"), (16, 0x0409, family)];
    let mut name = vec![0; 6 + names.len() * 12];
    let storage = name.len();
    u16_at(&mut name, 2, names.len() as u16);
    u16_at(&mut name, 4, storage as u16);
    for (index, (id, language, text)) in names.into_iter().enumerate() {
        let start = 6 + index * 12;
        let encoded: Vec<_> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let offset = (name.len() - storage) as u16;
        for (field, value) in [3, 1, language, id, encoded.len() as u16, offset].into_iter().enumerate() {
            u16_at(&mut name, start + field * 2, value);
        }
        name.extend(encoded);
    }
    let mut tables = vec![(*b"OS/2", os2), (*b"cmap", cmap), (*b"head", head), (*b"hhea", hhea), (*b"hmtx", hmtx), (*b"maxp", maxp), (*b"name", name)];
    if !bitmap_only {
        // Glyph zero is empty. A three-point outline represents glyph one.
        let mut glyf = vec![0; 30];
        for (offset, value) in [(0, 1), (6, 400), (8, 500), (10, 2), (19, 400), (21, -200), (27, 500)] {
            u16_at(&mut glyf, offset, value as u16);
        }
        glyf[14..17].fill(1);
        tables.push((*b"loca", vec![0, 0, 0, 0, 0, 15]));
        tables.push((*b"glyf", glyf));
    }
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    let mut out = vec![0; 12 + tables.len() * 16];
    u32_at(&mut out, 0, 0x0001_0000);
    u16_at(&mut out, 4, tables.len() as u16);
    for (index, (tag, bytes)) in tables.into_iter().enumerate() {
        let row = 12 + index * 16;
        let offset = out.len() as u32;
        out[row..row + 4].copy_from_slice(&tag);
        u32_at(&mut out, row + 8, offset);
        u32_at(&mut out, row + 12, bytes.len() as u32);
        out.extend(bytes);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

fn collection() -> Vec<u8> {
    let mut out = vec![0; 20];
    out[..4].copy_from_slice(b"ttcf");
    u32_at(&mut out, 4, 0x0001_0000);
    u32_at(&mut out, 8, 2);
    for (index, (family, fs_type)) in [("First Face", 0), ("Second Face", 2)].into_iter().enumerate() {
        let offset = out.len() as u32;
        u32_at(&mut out, 12 + index * 4, offset);
        let mut face = font(family, fs_type, false);
        let count = u16::from_be_bytes(face[4..6].try_into().unwrap()) as usize;
        for row in (12..12 + count * 16).step_by(16) {
            let start = u32::from_be_bytes(face[row + 8..row + 12].try_into().unwrap());
            u32_at(&mut face, row + 8, offset + start);
        }
        out.extend(face);
    }
    out
}

fn reference(path: &str, guid: Option<AssetGuid>) -> FontAssetRef { FontAssetRef { guid, path: path.into() } }

#[test]
fn font_import_summary_and_ordered_failures() {
    let bytes = collection();
    let path = Path::new("Fonts.OTC");
    let settings = FontImportSettings { face_index: 1 };
    let summary = FontSummary::from_bytes(path, &bytes, settings).unwrap();
    assert_eq!((summary.family_name.as_str(), summary.postscript_name.as_deref()), ("Second Face", Some("Fixture-Regular")));
    assert_eq!((summary.face_index, summary.num_faces, summary.fs_type, summary.weight, summary.style), (1, 2, 2, 650, FontStyle::Italic));
    assert_eq!((summary.outline_kind, summary.glyph_count, summary.units_per_em, summary.ascender, summary.descender, summary.line_gap), (FontOutlineKind::TrueType, 2, 1000, 800, -200, 50));
    let reject = |file: &str, data: &[u8], face_index, expected| {
        assert_eq!(FontSummary::from_bytes(Path::new(file), data, FontImportSettings { face_index }).unwrap_err().code(), expected);
    };
    reject("test.woff", b"", 0, "UnsupportedFontFormat");
    reject("test.ttf", b"wOFF", 9, "CorruptFontData");
    reject("test.ttf", b"wOF2-------!", 9, "UnsupportedFontFormat");
    reject("test.ttf", &bytes, 9, "UnsupportedFontFormat");
    reject("test.otc", &font("Single", 0, false), 0, "UnsupportedFontFormat");
    reject("test.ttf", b"notSFNT!!!!!", 9, "CorruptFontData");
    reject("test.otc", &bytes, 2, "FaceIndexOutOfBounds");
    reject("test.ttf", &font("Bitmap", 0, true), 0, "UnsupportedFontFormat");
    let mut broken = bytes;
    u32_at(&mut broken, 16, u32::MAX);
    reject("test.otc", &broken, 6, "CorruptFontData");
    let mut broken = font("Truncated", 0, false);
    u32_at(&mut broken, 20, u32::MAX);
    reject("test.ttf", &broken, 0, "CorruptFontData");
}

#[test]
fn font_import_keeps_identity_and_never_creates_a_sidecar_on_failure() {
    let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("assets/moved")).unwrap();
    let relative = "assets/Original.TTC";
    let file = root.join(relative);
    let meta_path = AssetMeta::sidecar_path(&file);
    fs::write(&file, []).unwrap();
    assert!(AssetMeta::load_or_create(&file, relative, ImporterKind::Font).is_err());
    assert!(!meta_path.exists());
    fs::File::options().write(true).open(&file).unwrap().set_len(crate::MAX_FONT_ASSET_BYTES as u64 + 1).unwrap();
    assert_eq!(import_font(root, relative, Default::default()).unwrap_err().code(), "FontFileTooLarge");
    assert!(!meta_path.exists());
    fs::write(&file, collection()).unwrap();
    let guid = AssetMeta::load_or_create(&file, relative, ImporterKind::Font).unwrap().guid;
    let zero = fs::read_to_string(&meta_path).unwrap();
    assert!(!zero.contains("font:"));
    assert_eq!(AssetMeta::load_or_create(&file, relative, ImporterKind::Font).unwrap().guid, guid);
    assert_eq!(fs::read_to_string(&meta_path).unwrap(), zero);

    let moved = "assets/moved/Renamed.ttc";
    let new_file = root.join(moved);
    fs::rename(&file, &new_file).unwrap();
    fs::rename(&meta_path, AssetMeta::sidecar_path(&new_file)).unwrap();
    let saved = import_font(root, moved, FontImportSettings { face_index: 1 }).unwrap();
    assert_eq!((saved.0.guid, saved.1.face_index), (guid, 1));
    let stored = fs::read(AssetMeta::sidecar_path(&new_file)).unwrap();
    assert!(import_font(root, moved, FontImportSettings { face_index: 2 }).is_err());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&new_file)).unwrap(), stored);
    fs::write(&file, collection()).unwrap();
    let index = FontAssetIndex::scan(root).unwrap();
    assert_eq!(index.resolve(&reference(relative, Some(guid))).unwrap().key.face_index, 1);
    assert_eq!(index.resolve(&reference(relative, None)).unwrap_err(), FontAssetIssue::SidecarMissing);
    assert!(!meta_path.exists(), "read-only scan must not author sidecars");
    let different = import_font(root, relative, Default::default()).unwrap().0.guid;
    assert_ne!(different, guid, "reusing an old path must not reuse a moved font's GUID");
    let index = FontAssetIndex::scan(root).unwrap();
    assert_eq!(index.resolve(&reference(relative, Some(guid))).unwrap().path, moved);
    fs::copy(AssetMeta::sidecar_path(&new_file), &meta_path).unwrap();
    let index = FontAssetIndex::scan(root).unwrap();
    assert_eq!(index.resolve(&reference(relative, Some(guid))).unwrap_err(), FontAssetIssue::DuplicateGuid);
    assert_eq!(index.resolve(&reference(relative, None)).unwrap_err(), FontAssetIssue::DuplicateGuid);
    assert_eq!(index.sources().count(), 0);
}

#[test]
fn font_legacy_meta_and_vfs_resolution_distinguish_every_identity_failure() {
    use me_platform::{MemoryMount, Vfs};
    let modern = "assets/Faces.ttc";
    let legacy = "assets/Legacy.ttf";
    let invalid = "assets/Bad.ttf";
    let out_of_bounds = "assets/Bounds.ttf";
    let corrupt = "assets/Corrupt.ttf";
    let missing = "assets/Missing.ttf";
    let missing_meta = "assets/NoMeta.ttf";
    let mount = Arc::new(MemoryMount::new());
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let guid: AssetGuid = "550e8400-e29b-41d4-a716-446655440000".parse().unwrap();
    let json = format!(r#"{{"schemaVersion":1,"guid":"{guid}","importer":"font"}}"#);
    mount.insert(&format!("{legacy}.meta"), json.into_bytes()).unwrap();
    for (path, bytes) in [(modern, collection()), (legacy, font("Legacy", 0, false)), (invalid, font("Invalid", 0, false)), (out_of_bounds, font("Bounds", 0, false)), (corrupt, vec![0]), (missing_meta, font("Missing sidecar", 0, false))] {
        mount.insert(path, bytes).unwrap();
    }
    mount.insert(&format!("{invalid}.meta"), b"broken".to_vec()).unwrap();
    for (path, face_index) in [(modern, 1), (out_of_bounds, 1), (corrupt, 0)] {
        let mut meta = AssetMeta::for_path(path, ImporterKind::Font);
        meta.font.face_index = face_index;
        mount.insert(&format!("{path}.meta"), ron::to_string(&meta).unwrap().into_bytes()).unwrap();
    }
    let index = FontAssetIndex::from_vfs(&vfs, [modern, modern, legacy, invalid, out_of_bounds, corrupt, missing, missing_meta]).unwrap();
    assert_eq!(index.resolve(&reference("assets\\Legacy.ttf", None)).unwrap().key.guid, guid);
    assert_eq!(index.resolve(&reference("old path", Some(guid))).unwrap().path, legacy);
    assert_eq!(index.resolve(&reference(modern, None)).unwrap().summary.face_index, 1);
    assert!(matches!(index.resolve(&reference(modern, Some(AssetGuid::from_hash(b"elsewhere")))), Err(FontAssetIssue::GuidConflict { .. })));
    for (path, issue) in [(invalid, FontAssetIssue::SidecarInvalid), (out_of_bounds, FontAssetIssue::FaceIndexOutOfBounds), (corrupt, FontAssetIssue::CorruptFontBinary),
        (missing, FontAssetIssue::FileMissing), (missing_meta, FontAssetIssue::SidecarMissing), ("assets/../Legacy.ttf", FontAssetIssue::InvalidPath), ("G:/Legacy.ttf", FontAssetIssue::InvalidPath)] {
        assert_eq!(index.resolve(&reference(path, None)).unwrap_err(), issue);
    }
    assert_eq!(index.sources().count(), 2);
}

#[test]
fn font_v1_disk_guid_migrates_only_when_settings_change() {
    let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path();
    fs::create_dir(root.join("assets")).unwrap();
    let relative = "assets/Legacy.ttc";
    let file = root.join(relative);
    let sidecar = AssetMeta::sidecar_path(&file);
    let guid: AssetGuid = "550e8400-e29b-41d4-a716-446655440000".parse().unwrap();
    let legacy = format!(r#"{{"schemaVersion":1,"guid":"{guid}","importer":"font"}}"#);
    fs::write(&file, collection()).unwrap();
    fs::write(&sidecar, &legacy).unwrap();
    assert_eq!(AssetMeta::load_or_create(&file, relative, ImporterKind::Font).unwrap().guid, guid);
    assert_eq!(fs::read_to_string(&sidecar).unwrap(), legacy);
    import_font(root, relative, FontImportSettings { face_index: 1 }).unwrap();
    let stored = AssetMeta::read(&file, relative, ImporterKind::Font).unwrap();
    assert_eq!((stored.schema_version, stored.guid, stored.font.face_index), (2, guid, 1));
    let texture = AssetMeta::for_path("assets/example.png", ImporterKind::TextureColor);
    let encoded = ron::ser::to_string_pretty(&texture, Default::default()).unwrap();
    let decoded: AssetMeta = ron::from_str(&encoded).unwrap();
    assert!(!encoded.contains("font:"));
    assert_eq!(ron::ser::to_string_pretty(&decoded, Default::default()).unwrap(), encoded);
}
