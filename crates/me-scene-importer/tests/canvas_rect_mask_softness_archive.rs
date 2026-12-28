use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_scene::{SceneAsset, save_scene_bin};
use std::{fs, path::{Path, PathBuf}};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-rect-mask-softness/assets/scenes")
}

fn softness(scene: &SceneAsset) -> Vec<[u32; 2]> {
    scene.entities.iter().filter_map(|entity| entity.ui_rect_mask_2d.map(|mask| mask.softness)).collect()
}

#[test]
fn common_scenes_load_and_historical_fields_reopen() {
    let dir = fixtures();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "ron") {
            load_scene_ron(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        }
    }
    for (name, authored) in [("zero", [0, 0]), ("x", [9, 0])] {
        let ron = load_scene_ron(&dir.join(format!("{name}.mscene.ron"))).unwrap();
        let bin = load_scene_bin(&dir.join(format!("{name}.mscene.bin"))).unwrap();
        assert_eq!(softness(&ron), [authored]);
        assert_eq!(ron, bin, "historical pair {name}");
    }
    let legacy_scroll = load_scene_ron(&dir.join("scroll-zero.mscene.ron")).unwrap();
    assert_eq!(softness(&legacy_scroll), [[0, 0]; 2]);
    let scroll = legacy_scroll.entities.iter().find_map(|entity| entity.ui_scroll_rect.as_ref()).unwrap();
    assert_eq!((scroll.scroll_sensitivity, scroll.normalized_position), (24.0, [0.0, 1.0]));
    let axis_cap = load_scene_ron(&dir.join("axis-cap.mscene.ron")).unwrap();
    assert_eq!(softness(&axis_cap), [[4096, 0]]);
}

#[test]
#[ignore = "fixture encoder; run only with the documented pre-activation scene codec"]
fn encode_mscene44() {
    let dir = fixtures();
    let output = PathBuf::from(std::env::var_os("ME_RECT_MASK_SOFTNESS_ARCHIVE_OUT").expect("set archive output directory"));
    for name in ["zero", "x"] {
        let scene = load_scene_ron(&dir.join(format!("{name}.mscene.ron"))).unwrap();
        assert_eq!(scene.schema_version, 44);
        let path = output.join(format!("{name}.mscene.bin"));
        save_scene_bin(&path, &scene).unwrap();
        assert_eq!(&fs::read(&path).unwrap()[..8], b"MSCENE44");
        assert_eq!(load_scene_bin(&path).unwrap(), scene);
    }
}
