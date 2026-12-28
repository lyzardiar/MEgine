use me_platform::vfs::{MemoryMount, Vfs};
use me_scene_importer::{decode_scene_bin, decode_scene_ron};
use std::sync::Arc;

#[test]
fn canvas_event_trigger_is_absent_in_frozen_scene_files() {
    let mount = Arc::new(MemoryMount::new());
    const RON: &str = "legacy.mscene.ron";
    const BIN: &str = "legacy.mscene.bin";
    mount.insert(RON, include_bytes!("../../me-scene/tests/fixtures/edge-collider-round3/legacy61.mscene.ron").to_vec()).unwrap();
    mount.insert(BIN, include_bytes!("../../me-scene/tests/fixtures/edge-collider-round3/legacy61.mscene.bin").to_vec()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    for path in [RON, BIN] {
        let bytes = vfs.read_bytes(path).unwrap();
        let scene = if path.ends_with(".bin") {
            decode_scene_bin(&bytes).unwrap()
        } else {
            decode_scene_ron(std::str::from_utf8(&bytes).unwrap()).unwrap()
        };
        assert!(!scene.entities.is_empty());
        assert!(scene.entities.iter().all(|record| record.ui_event_trigger.is_none()));
    }
}
