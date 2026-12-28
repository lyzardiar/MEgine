use me_asset::string_table::{StringTableAsset, StringTableIndex};
use me_platform::vfs::{MemoryMount, Vfs};
use me_project::{Project, localization_settings::ProjectLocalizationSettings};
use me_scene::{SCENE_SCHEMA_VERSION, format::encode_scene_bin};
use me_scene_importer::{decode_scene_bin, decode_scene_ron};
use std::{path::Path, sync::Arc};

#[test]
fn localization_fixture_has_loadable_manifest_tables_and_scene() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-localization");
    let project = Project::open(&root).unwrap();
    let scenes = project.scene_list().unwrap();
    assert!(scenes.issues.is_empty(), "{:?}", scenes.issues);
    let mount = Arc::new(MemoryMount::new());
    let scene_path = &project.manifest.startup_scene;
    mount.insert(scene_path, std::fs::read(root.join(scene_path)).unwrap()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let bytes = vfs.read_bytes(scene_path).unwrap();
    let scene = decode_scene_ron(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let confirm = scene.entities.iter().find(|entity| entity.name == "ConfirmLabel").unwrap();
    let binding = confirm.localized_text.as_ref().unwrap();
    assert_eq!(confirm.ui_text.as_ref().unwrap().text, "Confirm");
    assert_eq!(binding.entry_id, Some(1));
    let literal = scene.entities.iter().find(|entity| entity.name == "LiteralVersionLabel").unwrap();
    assert_eq!(literal.ui_text.as_ref().unwrap().text, "v2.0 LITERAL");
    assert!(literal.localized_text.is_none());
    mount.insert("Main.mscene.bin", encode_scene_bin(&scene).unwrap()).unwrap();
    assert_eq!(decode_scene_bin(&vfs.read_bytes("Main.mscene.bin").unwrap()).unwrap(), scene);

    let settings = ProjectLocalizationSettings::load(&root).unwrap();
    let index = StringTableIndex::scan(&root).unwrap();
    for table in &settings.tables {
        let source = index.resolve(table).unwrap();
        assert_eq!(StringTableAsset::from_cooked(&source.table.cook().unwrap()).unwrap(), source.table);
    }
    let quest = &index.resolve(binding.table.as_ref().unwrap()).unwrap().table;
    assert_eq!(quest.next_entry_id, 6);
    assert_eq!(quest.entries[0].translations["zh-CN"], "确认");
}
