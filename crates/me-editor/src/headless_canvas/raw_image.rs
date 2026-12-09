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
        let Some([project, scene, output, options @ ..]) = args.get(index + 1..) else {
            return Err(format!("usage: me-editor --nographics {FLAG} PROJECT SCENE OUTPUT [--layout-only]").into());
        };
        if !args.iter().any(|arg| arg == "--nographics") { return Err("--nographics is required".into()); }
        if !options.is_empty() && !matches!(options, [flag] if flag == "--layout-only") { return Err("invalid RawImage authoring option".into()); }
        verify(Path::new(project), scene, Path::new(output), !options.is_empty())
    })();
    if let Err(error) = result { eprintln!("RawImage authoring: {error}"); std::process::exit(1); }
    true
}

fn verify(project: &Path, scene: &str, output: &Path, layout_only: bool) -> VerifyResult {
    fs::create_dir_all(output)?;
    let project = std::env::current_dir()?.join(project);
    let mut editor = Verification::with_dimensions(&project, [1100, 740])?;
    editor.state.open_scene_document(&project.join(scene), &mut editor.app)?;
    let mut report = Vec::new();
    for width in [360., 200.] {
        set_inspector_width(&mut editor, width);
        let entity = select(&mut editor, "Raw");
        for field in ["RawImageTexturePick", "RawImageTextureLocate", "RawImageTextureClear", "RawUvX", "RawUvY", "RawUvW", "RawUvH", "RawImageResetUv", "OpenColor_UiRawImage", "RawImageRaycast"] {
            if matches!(field, "RawImageTextureLocate" | "RawImageTextureClear") && super::super::controls_ctx::find_named_rect(&editor.tree(), field).is_none() { continue; }
            position_field(&mut editor, field, 0.5);
            let tree = editor.tree();
            assert!(fully_visible(&tree, field), "{width}px Inspector: {field}");
            report.push(serde_json::json!({"width":width,"field":field,"bounds":bounds(rect(&tree, field))}));
        }
        let tree = editor.tree();
        let raw = editor.app.world.get::<UiRawImage>(entity).ok_or("RawImage absent")?;
        report.push(serde_json::json!({"width":width,"texture":raw.texture.path,"uv":raw.uv_rect,"tint":raw.tint,
            "invalid_uv":tree.iter().any(|(_, node)| node.name == "RawImageInvalidUv")}));
        editor.capture(&output.join(format!("inspector-{width}.png")))?;
    }
    if layout_only {
        fs::write(output.join("authoring.json"), serde_json::to_vec_pretty(&report)?)?;
        return Ok(());
    }
    let entity = select(&mut editor, "Raw");
    let before = editor.app.world.get::<UiRawImage>(entity).ok_or("RawImage absent")?.clone();
    let texture = project.join("assets/raw-image.png");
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
    assert!(editor.tree().iter().any(|(_, node)| node.name == "RawImageInvalidUv"));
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
    let depth = history(&editor).undo_len();
    select(&mut editor, "Canvas");
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click("CreateUiRawImageBtn");
    let created = editor.entity("Raw Image");
    assert_eq!(editor.app.world.get::<UiRawImage>(created), Some(&UiRawImage::default()));
    assert_eq!(history(&editor).undo_len(), depth + 1);
    assert!(crate::inspector_raw_image::drop_asset(&mut editor.state, &mut editor.app, "RawImageTexturePick", &project.join("assets/mask.png")));
    assert_eq!(history(&editor).undo_len(), depth + 1);
    assert!(crate::inspector_raw_image::drop_asset(&mut editor.state, &mut editor.app, "RawImageTexturePick", &texture));
    let bound = editor.app.world.get::<UiRawImage>(created).unwrap().texture.clone();
    assert_eq!(bound.path, "assets/raw-image.png");
    assert!(bound.guid.is_some());
    assert_eq!(history(&editor).undo_len(), depth + 2);
    click(&mut editor, "RawImageTextureLocate");
    assert_eq!(editor.state.selected_asset.as_deref(), Some(texture.as_path()));
    click(&mut editor, "RawImageTexturePick");
    let picker = crate::inspector_raw_image::picker(&editor.state, "RawImageTexturePick").ok_or("RawImage picker absent")?;
    assert!(!picker.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { label, .. } if label == "mask.png")));
    let asset_index = editor.state.asset_index.iter().position(|asset| asset.path == texture).ok_or("RawImage texture absent from Project")?;
    editor.click(&format!("RawImageTextureChoice_{asset_index}"));
    assert_eq!(history(&editor).undo_len(), depth + 2);
    click(&mut editor, "OpenColor_UiRawImage");
    editor.click("ColorSwatch_1");
    assert_eq!(editor.app.world.get::<UiRawImage>(created).unwrap().tint, [1.; 4]);
    key(&mut editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(history(&editor).undo_len(), depth + 2);
    click(&mut editor, "OpenColor_UiRawImage");
    editor.click("ColorSwatch_1");
    editor.click("RawImageApplyTint");
    assert_eq!(editor.app.world.get::<UiRawImage>(created).unwrap().tint, crate::color_picker::SWATCHES[1]);
    assert_eq!(history(&editor).undo_len(), depth + 3);
    undo(&mut editor);
    assert_eq!(editor.app.world.get::<UiRawImage>(created).unwrap().tint, [1.; 4]);
    redo(&mut editor);
    assert_eq!(editor.app.world.get::<UiRawImage>(created).unwrap().tint, crate::color_picker::SWATCHES[1]);
    verify_prefab(&mut editor, &project)?;
    fs::write(output.join("authoring.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "checks":["layout","clear","invalid-value","cancel","tab","undo","redo","ron","binary","prefab-source","prefab-inspector-uv-revert","play-stop","create","bind","locate","picker","tint-cancel","tint-apply"],"controls":report,"uv":after.uv_rect
    }))?)?;
    Ok(())
}

fn verify_prefab(editor: &mut Verification, project: &Path) -> VerifyResult {
    editor.state.open_scene_document(&project.join("assets/scenes/prefab-dependency.mscene.ron"), &mut editor.app)?;
    let entity = select(editor, "Override");
    let before = editor.app.world.get::<UiRawImage>(entity).ok_or("Prefab RawImage absent")?.clone();
    assert_eq!(before.texture.path, "assets/override.png");
    assert_eq!(before.uv_rect, [0.25, 0.5, 0.5, 0.5]);
    assert_eq!(before.tint, [1.; 4], "non-overridden Tint must follow the Prefab source");
    click(editor, "PrefabOverridesBtn");
    editor.click("PrefabOvrRevert_7_ui_raw_image.uv_rect");
    let after = editor.app.world.get::<UiRawImage>(entity).ok_or("Prefab RawImage absent after revert")?;
    assert_eq!(after.uv_rect, UiRawImage::FULL_UV);
    assert_eq!(after.texture, before.texture);
    assert_eq!(after.tint, before.tint);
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
