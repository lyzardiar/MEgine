use me_asset::{FontAssetIndex, FontAssetIssue, load_project_font_settings_from_vfs};
use me_base::{AssetGuid, FontAssetRef};
use me_platform::{MemoryMount, Vfs};
use me_project::{PROJECT_FILE, PROJECT_FONT_SETTINGS_REL_PATH, ProjectManifest, ProjectTemplate};
use std::sync::Arc;

macro_rules! fixture {
    ($path:literal) => { include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/canvas-font-assets/", $path)) };
}

#[test]
fn web_preload_reads_project_settings_fonts_and_ttc_face_from_one_mount() {
    let mount = Arc::new(MemoryMount::new());
    let files: &[(&str, &[u8])] = &[
        (PROJECT_FILE, fixture!("meproject.ron")),
        (PROJECT_FONT_SETTINGS_REL_PATH, fixture!("ProjectSettings/FontSettings.ron")),
        ("assets/Fonts/MeTestLatin.ttf", fixture!("assets/Fonts/MeTestLatin.ttf")),
        ("assets/Fonts/MeTestLatin.ttf.meta", fixture!("assets/Fonts/MeTestLatin.ttf.meta")),
        ("assets/Fonts/MeTestCjk.ttf", fixture!("assets/Fonts/MeTestCjk.ttf")),
        ("assets/Fonts/MeTestCjk.ttf.meta", fixture!("assets/Fonts/MeTestCjk.ttf.meta")),
        ("assets/Fonts/MeTestCollection.ttc", fixture!("assets/Fonts/MeTestCollection.ttc")),
        ("assets/Fonts/MeTestCollection.ttc.meta", fixture!("assets/Fonts/MeTestCollection.ttc.meta")),
        ("assets/Fonts/MeTestExtra.ttf", fixture!("assets/Fonts/MeTestExtra.ttf")),
        ("assets/Fonts/MeTestExtra.ttf.meta", fixture!("assets/Fonts/MeTestExtra.ttf.meta")),
    ];
    for &(path, bytes) in files { mount.insert(path, bytes.to_vec()).unwrap(); }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let manifest = ProjectManifest::from_ron_bytes(&vfs.read_shared_bytes(PROJECT_FILE).unwrap()).unwrap();
    assert_eq!(manifest.template, Some(ProjectTemplate::Canvas2D));
    let settings = load_project_font_settings_from_vfs(&vfs).unwrap();
    assert!(!settings.allow_system_fallback);
    let index = FontAssetIndex::from_mounted_vfs(&vfs).unwrap();
    assert_eq!(index.sources().count(), 4);
    let guids = settings.ordered_refs().map(|reference| index.resolve(reference).unwrap().key.guid.to_string()).collect::<Vec<_>>();
    assert_eq!(guids, ["4cf7b9cc-372c-478e-8065-63210577aab0", "87472ece-858e-4ebb-a9c5-0906c2fd58f0"]);

    let guid: AssetGuid = "4d3a8322-f69b-418f-8259-d7090164f9fc".parse().unwrap();
    let ttc = index.resolve(&FontAssetRef { guid: Some(guid), path: "assets/old/renamed.ttc".into() }).unwrap();
    assert_eq!((ttc.key.guid, ttc.key.face_index, ttc.summary.num_faces), (guid, 1, 2));
    assert!(Arc::ptr_eq(&ttc.bytes, &vfs.read_shared_bytes(&ttc.path).unwrap()));
    let advances = [0, 1].map(|face| {
        let face = ttf_parser::Face::parse(&ttc.bytes, face).unwrap();
        face.glyph_hor_advance(face.glyph_index('A').unwrap()).unwrap()
    });
    assert_eq!(advances, [500, 750]);
    println!("mounted_paths={} font_sources=4 ttc_guid={} face=1 advances={advances:?}", vfs.list_paths().unwrap().len(), guid);

    mount.insert(PROJECT_FONT_SETTINGS_REL_PATH, vec![255]).unwrap();
    assert_eq!(load_project_font_settings_from_vfs(&vfs).unwrap_err().code, "InvalidFontSettings");
    assert!(load_project_font_settings_from_vfs(&Vfs::new()).unwrap().allow_system_fallback);
}

#[test]
fn web_manifest_font_paths_preserve_missing_required_file_diagnostics() {
    let mount = Arc::new(MemoryMount::new());
    let font = "assets/Fonts/MeTestLatin.ttf";
    mount.insert(font, fixture!("assets/Fonts/MeTestLatin.ttf").to_vec()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let reference = |path: &str| FontAssetRef { guid: None, path: path.into() };
    let missing = "assets/Fonts/Missing.ttf";
    let index = FontAssetIndex::from_vfs(&vfs, [font, missing]).unwrap();
    assert_eq!(index.resolve(&reference(font)).unwrap_err(), FontAssetIssue::SidecarMissing);
    assert_eq!(index.resolve(&reference(missing)).unwrap_err(), FontAssetIssue::FileMissing);
}
