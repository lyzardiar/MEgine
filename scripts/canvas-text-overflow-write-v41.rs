#[test]
fn write_renderable_canvas_text_overflow_v41() {
    use std::{env, fs, path::PathBuf};
    let source = PathBuf::from(env::var_os("ME_OVERFLOW_V41_RON").expect("set ME_OVERFLOW_V41_RON"));
    let output = PathBuf::from(env::var_os("ME_OVERFLOW_V41_BIN").expect("set ME_OVERFLOW_V41_BIN"));
    let scene = me_scene::load_scene_ron(&source).expect("read renderable legacy RON");
    assert_eq!(scene.schema_version, 41);
    assert!(scene.entities.iter().any(|entity| entity.ui_canvas.is_some()));
    assert!(scene.entities.iter().any(|entity| entity.ui_text_links.is_some()));
    let bytes = me_scene::format::encode_scene_bin(&scene).expect("write original binary layout");
    assert_eq!(bytes.get(..8), Some(b"MSCENE41".as_slice()));
    fs::write(&output, bytes).expect("save MSCENE41 fixture");
    assert_eq!(me_scene::load_scene_bin(&output).expect("reopen MSCENE41 fixture"), scene);
}
