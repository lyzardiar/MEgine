//! Offscreen RawImage Inspector replay using the production control tree and input handlers.
use super::{Verification, VerifyResult, authoring_input::{bounds, fully_visible, position_field, rect},
    auto_layout::{click, history, key, redo, select, undo}, content_fit::set_inspector_width};
use me_scene::{SceneAsset, UiRawImage, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const FLAG: &str = "--verify-canvas-raw-image-authoring";

pub(super) fn dispatch(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == FLAG) else { return false; };
    let result = (|| -> VerifyResult {
        let Some([project, scene, output]) = args.get(index + 1..) else {
            return Err(format!("usage: me-editor --nographics {FLAG} PROJECT SCENE OUTPUT").into());
        };
        if !args.iter().any(|arg| arg == "--nographics") { return Err("--nographics is required".into()); }
        verify(Path::new(project), scene, Path::new(output))
    })();
    if let Err(error) = result { eprintln!("RawImage authoring: {error}"); std::process::exit(1); }
    true
}

fn verify(project: &Path, scene: &str, output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let mut editor = Verification::with_dimensions(project, [1100, 740])?;
    editor.state.open_scene_document(&project.join(scene), &mut editor.app)?;
    let mut report = Vec::new();
    for width in [360., 200.] {
        set_inspector_width(&mut editor, width);
        select(&mut editor, "Raw");
        for field in ["RawImageTexturePick", "RawUvX", "RawUvY", "RawUvW", "RawUvH", "RawImageResetUv", "RawImageRaycast"] {
            position_field(&mut editor, field, 0.5);
            let tree = editor.tree();
            assert!(fully_visible(&tree, field), "{width}px Inspector: {field}");
            report.push(serde_json::json!({"width":width,"field":field,"bounds":bounds(rect(&tree, field))}));
        }
        editor.capture(&output.join(format!("inspector-{width}.png")))?;
    }
    let entity = select(&mut editor, "Raw");
    let before = editor.app.world.get::<UiRawImage>(entity).ok_or("RawImage absent")?.clone();
    let depth = history(&editor).undo_len();
    if !before.texture.is_empty() {
        click(&mut editor, "RawImageTextureClear");
        assert!(editor.app.world.get::<UiRawImage>(entity).unwrap().texture.is_empty());
        assert_eq!(history(&editor).undo_len(), depth + 1);
        undo(&mut editor);
        assert_eq!(editor.app.world.get::<UiRawImage>(entity), Some(&before));
    }
    edit(&mut editor, "RawUvW", "0");
    key(&mut editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(history(&editor).undo_len(), depth);
    assert_eq!(editor.app.world.get::<UiRawImage>(entity), Some(&before));
    key(&mut editor, KeyCode::Escape, ModifiersState::empty());
    edit(&mut editor, "RawUvW", "0.5");
    key(&mut editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(history(&editor).undo_len(), depth);
    edit(&mut editor, "RawUvW", "0.5");
    editor.tree();
    key(&mut editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.numeric_field.as_deref(), Some("RawUvH"));
    key(&mut editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.numeric_field.as_deref(), Some("RawUvW"));
    key(&mut editor, KeyCode::Enter, ModifiersState::empty());
    let after = editor.app.world.get::<UiRawImage>(entity).ok_or("RawImage absent after edit")?.clone();
    assert_eq!(after.uv_rect[2], 0.5);
    assert_eq!(history(&editor).undo_len(), depth + 1);
    undo(&mut editor);
    assert_eq!(editor.app.world.get::<UiRawImage>(entity), Some(&before));
    redo(&mut editor);
    assert_eq!(editor.app.world.get::<UiRawImage>(entity), Some(&after));
    let scene = editor.snapshot();
    let ron = output.join("authoring.mscene.ron");
    let binary = output.join("authoring.mscene.bin");
    save_scene_ron(&ron, &scene)?;
    save_scene_bin(&binary, &scene)?;
    for archived in [load_scene_ron(&ron)?, load_scene_bin(&binary)?] {
        assert_eq!(raw_image(&archived), Some(&after));
    }
    let author_history = history(&editor).undo_labels();
    click(&mut editor, "PlayButton");
    assert!(editor.state.is_playing);
    let runtime = editor.entity("Raw");
    editor.app.world.get_mut::<UiRawImage>(runtime).unwrap().tint = [0.; 4];
    click(&mut editor, "PlayButton");
    assert!(!editor.state.is_playing);
    let restored = editor.entity("Raw");
    assert_eq!(editor.app.world.get::<UiRawImage>(restored), Some(&after));
    assert_eq!(history(&editor).undo_labels(), author_history);
    fs::write(output.join("authoring.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "checks":["layout","clear","invalid-value","cancel","tab","undo","redo","ron","binary","play-stop"],"controls":report,"uv":after.uv_rect
    }))?)?;
    Ok(())
}

fn raw_image(scene: &SceneAsset) -> Option<&UiRawImage> {
    scene.entities.iter().find(|record| record.name == "Raw")?.ui_raw_image.as_ref()
}

fn edit(editor: &mut Verification, field: &str, value: &str) {
    position_field(editor, field, 0.5);
    click(editor, field);
    assert_eq!(editor.state.numeric_field.as_deref(), Some(field));
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit(value, &mut editor.state);
}
