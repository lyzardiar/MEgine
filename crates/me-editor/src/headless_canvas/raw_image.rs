//! Offscreen RawImage Inspector replay using the production control tree and input handlers.
mod frames;
mod inspector;

use super::{Verification, VerifyResult, authoring_input::{bounds, fully_visible, position_field, rect},
    auto_layout::{center, click, history, key, redo, select, undo}, content_fit::set_inspector_width};
use crate::controls_ctx::{find_named_rect, hover_name};
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::Entity;
use me_scene::{PrefabAsset, PrefabInstanceNode, RawImageTexture, UiRawImage, capture_scene_document, load_scene_ron, save_scene_bin, save_scene_ron};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const FLAG: &str = "--verify-canvas-raw-image-authoring";

pub(super) fn dispatch(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == FLAG) else { return false; };
    let result = (|| -> VerifyResult {
        let Some([project, scene, output, options @ ..]) = args.get(index + 1..) else {
            return Err(format!("usage: me-editor --nographics {FLAG} PROJECT SCENE OUTPUT [--layout-only|--ue]").into());
        };
        if !args.iter().any(|arg| arg == "--nographics") { return Err("--nographics is required".into()); }
        let (layout_only, ue) = match options {
            [] => (false, false),
            [flag] if flag == "--layout-only" => (true, false),
            [flag] if flag == "--ue" => (false, true),
            _ => return Err("invalid RawImage authoring option".into()),
        };
        std::thread::scope(|scope| {
            std::thread::Builder::new().name("raw-image-authoring".into()).stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, || verify(Path::new(project), scene, Path::new(output), layout_only, ue).map_err(|error| error.to_string()))?
                .join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            Ok(())
        })
    })();
    if let Err(error) = result { eprintln!("RawImage authoring: {error}"); std::process::exit(1); }
    true
}

fn verify(project: &Path, scene: &str, output: &Path, layout_only: bool, ue: bool) -> VerifyResult {
    fs::create_dir_all(output)?;
    let cwd = std::env::current_dir()?;
    let project = cwd.join(project);
    let output = &cwd.join(output);
    let mut editor = Verification::with_dimensions(&project, [1100, 740])?;
    editor.state.open_scene_document(&project.join(scene), &mut editor.app)?;
    let mut report = Vec::new();
    for width in [360., 200.] {
        set_inspector_width(&mut editor, width);
        let entity = select(&mut editor, "Raw");
        let raw = raw(&editor, entity).clone();
        let tree = editor.tree();
        for field in ["RawImageTexturePick", "RawImageTextureLocate", "RawImageTextureClear", "RawUvX", "RawUvY", "RawUvW", "RawUvH", "RawImageResetUv", "OpenColor_UiRawImage", "RawImageRaycast"] {
            if raw.texture.is_empty() && matches!(field, "RawImageTextureLocate" | "RawImageTextureClear") { continue; }
            if layout_only && field == "RawImageTextureLocate" && find_named_rect(&tree, field).is_none() { continue; }
            let target = position_control(&mut editor, field);
            let tree = editor.tree();
            assert!(fully_visible(&tree, &target), "{width}px Inspector: {target} must be fully visible");
            let value = rect(&tree, &target);
            let [x, y] = center(value);
            assert_eq!(hover_name(&tree, x, y), target, "{width}px Inspector: {target} must receive the pointer");
            report.push(serde_json::json!({"width":width,"field":target,"bounds":bounds(value),"pointer_hit":true}));
        }
        let tree = editor.tree();
        report.push(serde_json::json!({"width":width,"texture":raw.texture.path,"uv":raw.uv_rect,"tint":raw.tint,
            "invalid_uv":tree.iter().any(|(_, node)| node.name == "RawImageInvalidUv")}));
        editor.capture(&output.join(format!("inspector-{width}.png")))?;
    }
    if layout_only {
        fs::write(output.join("authoring.json"), serde_json::to_vec_pretty(&report)?)?;
        return Ok(());
    }
    let mut inspector_evidence = Vec::new();
    let raw_entity = editor.entity("Raw");
    let expected_name = &raw(&editor, raw_entity).texture.path;
    let expected_name = Path::new(expected_name).file_name().unwrap_or_default().to_string_lossy().into_owned();
    if ue {
        for width in [360., 200.] {
            set_inspector_width(&mut editor, width);
            select(&mut editor, "Raw");
            inspector_evidence.push(serde_json::json!({
                "layout": inspector::layout(&mut editor, output, width, &expected_name)?,
                "keyboard": inspector::keyboard(&mut editor, output, width)?,
            }));
        }
    }
    set_inspector_width(&mut editor, 360.);
    let after_uv = verify_uv(&mut editor);
    let after_tint = verify_creation(&mut editor, &project)?;
    let transactions = verify_play_and_archives(&mut editor, output, &after_uv, &after_tint, ue.then_some(expected_name.as_str()))?;
    let (prefab, prefab_game) = verify_prefab(&editor, &project, output, ue)?;
    fs::write(output.join("authoring.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "checks":["layout-visible-and-clickable","clear-undo-redo","invalid-uv-zero-history","uv-cancel-zero-history","unchanged-uv-zero-history","uv-tab","uv-undo-redo",
            "create-undo-redo","bind-undo-redo","locate","picker","unchanged-bind-zero-history","tint-cancel-zero-history","tint-undo-redo",
            "ron-reopen","binary-reopen","play-stop","prefab-source-propagation","prefab-single-key-revert","prefab-materialization"],
        "controls":report,"uv":after_uv.uv_rect,"authored":{"Raw":after_uv,"Raw Image":after_tint},"prefab":prefab,
    }))?)?;
    if ue {
        let states = frames::states(&editor, &project, output)?;
        let evidence = serde_json::json!({"inspector": inspector_evidence, "states": states, "transactions": transactions, "prefab_game": prefab_game});
        let mut failures = Vec::new();
        inspector::failed_checks(&evidence, "", &mut failures);
        fs::write(output.join("ue.json"), serde_json::to_vec_pretty(&serde_json::json!({"evidence":evidence,"failed_checks":failures}))?)?;
        if !failures.is_empty() { return Err(format!("{} RawImage UE checks failed. See {}", failures.len(), output.join("ue.json").display()).into()); }
    }
    Ok(())
}

fn verify_uv(editor: &mut Verification) -> UiRawImage {
    let entity = select(editor, "Raw");
    let before = raw(editor, entity).clone();
    assert!(!before.texture.is_empty(), "RI-07 requires a bound RawImage fixture");
    let depth = history_depth(editor);
    click(editor, "RawImageTextureClear");
    let mut cleared = before.clone();
    cleared.texture = RawImageTexture::default();
    verify_change(editor, entity, depth.0, &before, &cleared, "clear");
    undo(editor);
    assert_eq!(raw(editor, entity), &before, "restore bound fixture");

    let depth = history_depth(editor);
    edit(editor, "RawUvW", "0");
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(history_depth(editor), depth, "invalid UV");
    assert_eq!(raw(editor, entity), &before);
    assert!(editor.tree().iter().any(|(_, node)| node.name == "RawImageInvalidUv"));
    key(editor, KeyCode::Escape, ModifiersState::empty());
    edit(editor, "RawUvW", "0.5");
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(history_depth(editor), depth, "cancelled UV");
    assert_eq!(raw(editor, entity), &before);
    edit(editor, "RawUvW", &before.uv_rect[2].to_string());
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(history_depth(editor), depth, "unchanged UV");
    assert_eq!(raw(editor, entity), &before);

    edit(editor, "RawUvW", "0.5");
    editor.tree();
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.numeric_field.as_deref(), Some("RawUvH"));
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.numeric_field.as_deref(), Some("RawUvW"));
    key(editor, KeyCode::Enter, ModifiersState::empty());
    let mut after = before.clone();
    after.uv_rect[2] = 0.5;
    verify_change(editor, entity, depth.0, &before, &after, "UV");
    after
}

fn verify_creation(editor: &mut Verification, project: &Path) -> Result<UiRawImage, Box<dyn std::error::Error>> {
    let depth = history(&editor).undo_len();
    select(editor, "Canvas");
    click(editor, "Menu_GameObject");
    click(editor, "MenuSub_go-ui");
    click(editor, "CreateUiRawImageBtn");
    let default = UiRawImage::default();
    let created = editor.entity("Raw Image");
    assert_eq!(raw(editor, created), &default, "create");
    assert_eq!(history_depth(editor), (depth + 1, 0), "create");
    undo(editor);
    assert!(!editor.app.world.query::<&me_scene::SceneName>().iter(&editor.app.world).any(|name| name.0 == "Raw Image"), "undo create");
    assert_eq!(history_depth(editor), (depth, 1), "undo create");
    redo(editor);
    let created = select(editor, "Raw Image");
    assert_eq!(raw(editor, created), &default, "redo create");
    assert_eq!(history_depth(editor), (depth + 1, 0), "redo create");

    let texture = project.join("assets/raw-image.png");
    let drop = crate::inspector_raw_image::drop_asset;
    assert!(drop(&mut editor.state, &mut editor.app, "RawImageTexturePick", &project.join("assets/mask.png")));
    assert_eq!(history_depth(editor), (depth + 1, 0), "rejected texture drop");
    assert_eq!(raw(editor, created), &default, "rejected texture drop");
    assert!(drop(&mut editor.state, &mut editor.app, "RawImageTexturePick", &texture));
    let mut bound = default.clone();
    bound.texture = texture_ref(project, "assets/raw-image.png")?;
    verify_change(editor, created, depth + 1, &default, &bound, "bind");
    select(editor, "Raw Image");
    click(editor, "RawImageTextureLocate");
    assert_eq!(editor.state.selected_asset.as_deref(), Some(texture.as_path()));
    select(editor, "Raw Image");
    click(editor, "RawImageTexturePick");
    let picker = crate::inspector_raw_image::picker(&editor.state, "RawImageTexturePick").ok_or("RawImage picker absent")?;
    assert!(!picker.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { label, .. } if label == "mask.png")));
    let asset_index = editor.state.asset_index.iter().position(|asset| asset.path == texture).ok_or("RawImage texture absent from Project")?;
    click(editor, &format!("RawImageTextureChoice_{asset_index}"));
    assert_eq!(history_depth(editor), (depth + 2, 0), "unchanged texture pick");
    assert_eq!(raw(editor, created), &bound);

    click(editor, "OpenColor_UiRawImage");
    click(editor, "ColorSwatch_1");
    assert_eq!(raw(editor, created), &bound, "Tint draft");
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(history_depth(editor), (depth + 2, 0), "cancelled Tint");
    assert_eq!(raw(editor, created), &bound);
    click(editor, "OpenColor_UiRawImage");
    click(editor, "ColorSwatch_1");
    click(editor, "RawImageApplyTint");
    let mut tinted = bound.clone();
    tinted.tint = crate::color_picker::SWATCHES[1];
    verify_change(editor, created, depth + 2, &bound, &tinted, "Tint");
    Ok(tinted)
}

fn verify_play_and_archives(editor: &mut Verification, output: &Path, uv: &UiRawImage, tint: &UiRawImage, texture_name: Option<&str>) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let expected = [("Raw", uv), ("Raw Image", tint)];
    let author_history = history(editor).undo_labels();
    let depth = history_depth(editor);
    let ue = texture_name.is_some();
    let before = ue.then(|| frames::game(editor, output, "before-play")).transpose()?;
    click(editor, "PlayButton");
    assert!(editor.state.is_playing);
    let starting = ue.then(|| frames::game(editor, output, "play-start")).transpose()?;
    if ue {
        let tree = editor.tree();
        assert!(find_named_rect(&tree, "RawImageTextureReadOnly").is_some());
        assert!(inspector::CONTROLS.iter().all(|id| find_named_rect(&tree, id).is_none()));
    }
    for (name, value) in expected {
        let entity = editor.entity(name);
        assert_eq!(raw(editor, entity), value, "Play start: {name}");
        let mut runtime = editor.app.world.get_mut::<UiRawImage>(entity).unwrap();
        runtime.texture = RawImageTexture::default();
        runtime.uv_rect = [0.25, 0.25, 0.25, 0.25];
        runtime.tint = [0.; 4];
        runtime.raycast_target = !value.raycast_target;
    }
    let runtime = ue.then(|| frames::game(editor, output, "play-runtime")).transpose()?;
    click(editor, "PlayButton");
    assert!(!editor.state.is_playing);
    for (name, value) in expected {
        let entity = editor.entity(name);
        assert_eq!(raw(editor, entity), value, "Stop: {name}");
    }
    assert_eq!(history(editor).undo_labels(), author_history);
    assert_eq!(history_depth(editor), depth);
    let play_game = frames::verify_play(editor, output, before, starting, runtime)?;

    let scene = capture_scene_document(&mut editor.app.world, "RawImage authoring");
    let ron = output.join("authoring.mscene.ron");
    let binary = output.join("authoring.mscene.bin");
    save_scene_ron(&ron, &scene)?;
    save_scene_bin(&binary, &scene)?;
    let mut reopen = Vec::new();
    for path in [ron, binary] {
        editor.state.open_scene_document(&path, &mut editor.app)?;
        for (name, value) in expected {
            let entity = editor.entity(name);
            assert_eq!(raw(editor, entity), value, "{}: {name}", path.display());
        }
        if let Some(texture_name) = texture_name {
            let folder = output.join(format!("reopen-{}", path.extension().unwrap().to_string_lossy()));
            fs::create_dir_all(&folder)?;
            for width in [360., 200.] {
                set_inspector_width(editor, width);
                let entity = select(editor, "Raw");
                let layout = inspector::layout(editor, &folder, width, texture_name)?;
                reopen.push(serde_json::json!({"archive":path.file_name().and_then(|name| name.to_str()),"raw":raw(editor,entity),"layout":layout}));
            }
        }
    }
    Ok(serde_json::json!({"play_game":play_game,"reopen":reopen}))
}

fn verify_prefab(editor: &Verification, project: &Path, output: &Path, ue: bool) -> Result<(serde_json::Value, serde_json::Value), Box<dyn std::error::Error>> {
    const SCENE: &str = "assets/scenes/prefab-dependency.mscene.ron";
    const PREFAB: &str = "assets/Raw.prefab.ron";
    const UV: &str = "ui_raw_image.uv_rect";
    let fixture = output.join("prefab-fixture");
    fs::create_dir_all(fixture.join("assets/scenes"))?;
    if fixture.canonicalize()? == project.canonicalize()? { return Err("Prefab verification requires a separate fixture output directory".into()); }
    for relative in [PREFAB, "assets/prefab.png", "assets/override.png", "assets/raw-image.png"] {
        let source = project.join(relative);
        let copy = fixture.join(relative);
        fs::copy(&source, &copy)?;
        fs::copy(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&copy))?;
    }
    let source_path = fixture.join(PREFAB);
    let scene_path = fixture.join(SCENE);
    let mut prefab: PrefabAsset = ron::from_str(&fs::read_to_string(&source_path)?)?;
    let source_raw = prefab.entities.iter_mut().find_map(|record| record.ui_raw_image.as_mut()).ok_or("Prefab source RawImage absent")?;
    source_raw.texture = texture_ref(&fixture, "assets/prefab.png")?;
    let source_before = source_raw.clone();
    let mut scene = load_scene_ron(&project.join(SCENE))?;
    let override_raw = scene.entities.iter_mut().find(|record| record.name == "Override").and_then(|record| record.ui_raw_image.as_mut()).ok_or("Prefab fixture override absent")?;
    override_raw.texture = texture_ref(&fixture, "assets/override.png")?;
    fs::write(&source_path, ron::ser::to_string(&prefab)?)?;
    save_scene_ron(&scene_path, &scene)?;

    let mut replay = Verification::with_gpu(&fixture, [1100, 740], editor.gpu.clone());
    replay.state.open_scene_document(&scene_path, &mut replay.app)?;
    let entity = select(&mut replay, "Override");
    let before = raw(&replay, entity).clone();
    let keys = replay.app.world.get::<PrefabInstanceNode>(entity).ok_or("Prefab link absent")?.overridden_fields.clone();
    assert!(keys.contains(UV) && keys.contains("ui_raw_image.texture"));
    let unmodified = replay.entity("Raw");
    assert_eq!(raw(&replay, unmodified), &source_before, "original Prefab source");
    assert_eq!(before.tint, source_before.tint);
    assert_eq!(before.raycast_target, source_before.raycast_target);

    let source_raw = prefab.entities.iter_mut().find_map(|record| record.ui_raw_image.as_mut()).unwrap();
    source_raw.texture = texture_ref(&fixture, "assets/raw-image.png")?;
    source_raw.uv_rect = [0.125, 0.25, 0.75, 0.5];
    source_raw.tint = [0.5, 0.25, 0.75, 0.625];
    source_raw.raycast_target = false;
    let updated = source_raw.clone();
    fs::write(&source_path, ron::ser::to_string(&prefab)?)?;
    replay.state.open_scene_document(&scene_path, &mut replay.app)?;
    let unmodified = replay.entity("Raw");
    assert_eq!(raw(&replay, unmodified), &updated, "unoverridden Prefab instance follows all source keys");
    let entity = select(&mut replay, "Override");
    let propagated = UiRawImage { tint: updated.tint, raycast_target: updated.raycast_target, ..before };
    assert_eq!(raw(&replay, entity), &propagated, "source propagation preserves both override keys");
    let link = replay.app.world.get::<PrefabInstanceNode>(entity).unwrap();
    assert_eq!(link.overridden_fields, keys);
    let record_id = me_scene::scene_record_id(&replay.app.world, entity).ok_or("Prefab scene record ID absent")?;
    let depth = history(&replay).undo_len();
    let before_game = ue.then(|| frames::game(&mut replay, output, "prefab-before-revert")).transpose()?;
    click(&mut replay, "PrefabOverridesBtn");
    click(&mut replay, &format!("PrefabOvrRevert_{record_id}_{UV}"));
    let reverted = UiRawImage { uv_rect: updated.uv_rect, ..propagated.clone() };
    assert_eq!(raw(&replay, entity), &reverted, "UV-only Prefab revert");
    let mut remaining = keys;
    remaining.remove(UV);
    assert_eq!(replay.app.world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields, remaining);
    assert_eq!(history_depth(&replay), (depth + 1, 0), "Prefab UV revert");
    let prefab_game = frames::verify_prefab(&mut replay, output, before_game)?;

    replay.state.close_menus();
    click(&mut replay, "PrefabUnpackBtn");
    assert!(replay.app.world.get::<PrefabInstanceNode>(entity).is_none(), "unpack removes the Prefab link");
    assert_eq!(raw(&replay, entity), &reverted, "unpack preserves RawImage values and texture identity");
    assert_eq!(history_depth(&replay), (depth + 2, 0), "Prefab unpack");
    let unpacked = capture_scene_document(&mut replay.app.world, "RawImage materialization");
    let unpacked_path = output.join("materialized.mscene.ron");
    save_scene_ron(&unpacked_path, &unpacked)?;
    replay.state.open_scene_document(&unpacked_path, &mut replay.app)?;
    let entity = replay.entity("Override");
    assert!(replay.app.world.get::<PrefabInstanceNode>(entity).is_none());
    assert_eq!(raw(&replay, entity), &reverted, "materialized RawImage after reopen");
    let fields = serde_json::json!({"source_before":source_before,"source_after":updated,"propagated":propagated,
        "materialized":reverted,"remaining_override_keys":remaining});
    Ok((fields, prefab_game))
}

fn texture_ref(project: &Path, relative: &str) -> Result<RawImageTexture, Box<dyn std::error::Error>> {
    let meta = AssetMeta::read(&project.join(relative), relative, ImporterKind::TextureColor)?;
    assert_eq!(meta.importer, ImporterKind::TextureColor, "{relative}");
    Ok(RawImageTexture { guid: Some(meta.guid), path: relative.into() })
}

fn raw(editor: &Verification, entity: Entity) -> &UiRawImage {
    editor.app.world.get::<UiRawImage>(entity).expect("RawImage component")
}

fn history_depth(editor: &Verification) -> (usize, usize) {
    (history(editor).undo_len(), history(editor).redo_len())
}

fn verify_change(editor: &mut Verification, entity: Entity, depth: usize, before: &UiRawImage, after: &UiRawImage, label: &str) {
    assert_eq!(raw(editor, entity), after, "{label}");
    assert_eq!(history_depth(editor), (depth + 1, 0), "{label}");
    undo(editor);
    assert_eq!(raw(editor, entity), before, "undo {label}");
    assert_eq!(history_depth(editor), (depth, 1), "undo {label}");
    redo(editor);
    assert_eq!(raw(editor, entity), after, "redo {label}");
    assert_eq!(history_depth(editor), (depth + 1, 0), "redo {label}");
}

fn position_control(editor: &mut Verification, field: &str) -> String {
    let target = if field.starts_with("RawUv") { format!("CanvasEdit_{field}") } else { field.to_owned() };
    position_field(editor, &target, 0.5);
    target
}

fn edit(editor: &mut Verification, field: &str, value: &str) {
    let target = position_control(editor, field);
    click(editor, &target);
    assert_eq!(editor.state.numeric_field.as_deref(), Some(field));
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit(value, &mut editor.state);
    assert_eq!(editor.state.numeric_draft, value, "{field} text entry");
}
