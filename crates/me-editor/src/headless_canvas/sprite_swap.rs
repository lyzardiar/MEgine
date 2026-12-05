//! SS-04 replay through the native Inspector and its real Sprite asset resolver.

use super::{Verification, VerifyResult, author_click as click, author_key as key, author_label as label, find_named_rect, set_narrow_inspector};
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_scene::{BoolValueBinding, ButtonClickBinding, CanvasSpriteRef, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName,
    TransactionLog, UiButton, UiCanvas, UiImage, UiToggle, UiToggleGroup, capture_scene_snapshot};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const PATH: &str = "assets/states.png";
const BUTTON: &str = "SwapButton";
const TOGGLE: &str = "SwapToggle";

pub(super) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    fs::create_dir_all(project.join("assets"))?;
    let path = project.join(PATH);
    image::RgbaImage::from_fn(16, 8, |x, _| image::Rgba(if x < 8 { [255, 50, 0, 255] } else { [0, 170, 255, 255] })).save(&path)?;
    let mut meta = AssetMeta::for_path(PATH, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let slice = |id, x, name: &str| SpriteSlice { id, rect_px: [x, 0, 8, 8], name: name.into(), pivot: None, border: None };
    let resting = slice(11, 0, "Resting");
    let pressed = slice(23, 8, "Pressed");
    meta.sprite.next_slice_id = 28;
    meta.sprite.slices = vec![resting, pressed.clone()];
    meta.write(&path)?;

    let mut editor = Verification::with_dimensions(&project, [1440, 1050])?;
    let world = &mut editor.app.world;
    let canvas = world.spawn((SceneName("Canvas".into()), UiCanvas::default(), LocalTransform::IDENTITY)).id();
    let group = world.spawn((SceneName("Group".into()), ParentEntity(canvas), LocalTransform::IDENTITY, RectTransform::default(), UiToggleGroup::default())).id();
    let button = world.spawn((SceneName("Button".into()), ParentEntity(canvas), LocalTransform::IDENTITY, RectTransform::default(), UiButton {
        pressed_color: [0.4, 0.5, 0.6, 1.0], on_click: ButtonClickBinding::ToggleEntityActive { target_name: "Witness".into() }, ..Default::default()
    })).id();
    let witness = world.spawn((SceneName("Witness".into()), me_scene::SceneActive(true), LocalTransform::IDENTITY)).id();
    let toggle = world.spawn((SceneName("Toggle".into()), ParentEntity(group), LocalTransform::IDENTITY, RectTransform::default(), UiToggle {
        is_on: true, group: Binding::bind(group), disabled_color: [0.2, 0.3, 0.4, 1.0],
        on_value_changed: BoolValueBinding::SetEntityActive { target_name: "Witness".into(), invert: true }, ..Default::default()
    })).id();
    let peer = world.spawn((SceneName("Peer".into()), ParentEntity(group), LocalTransform::IDENTITY, RectTransform::default(), UiToggle { group: Binding::bind(group), ..Default::default() })).id();
    let authored = UiImage { sprite_guid: Some(meta.guid), sprite_path: PATH.into(), sprite_slice_id: 11, ..Default::default() };
    let target = world.spawn((SceneName("Target".into()), ParentEntity(toggle), LocalTransform::IDENTITY, RectTransform::default(), authored.clone())).id();
    editor.state.select_entity(Some(button), &editor.app);
    assert_eq!(label(&editor.tree(), "SwapButtonMode::lbl"), "Color Tint");
    check_step(&mut editor, |editor| pick(editor, "SwapButtonMode", "1"));
    assert_eq!(label(&editor.tree(), "SwapButtonActual::Value"), "No Target");
    assert!(label(&editor.tree(), "SwapButtonTarget").contains("Add UI Image"));
    editor.app.world.entity_mut(button).insert(authored);

    let asset = editor.state.asset_index.iter().position(|entry| entry.path == path).expect("indexed Sprite");
    let cut = format!("{asset}-23");
    let rest = format!("{asset}-11");
    let button_slice = |editor: &Verification| editor.app.world.get::<UiButton>(button).unwrap().sprites.pressed.as_ref().map(|reference| reference.slice_id);
    check_step(&mut editor, |editor| pick(editor, "SwapButtonSlot3", &cut));
    assert_eq!(button_slice(&editor), Some(23));
    check_step(&mut editor, |editor| pick(editor, "SwapButtonSlot3", &rest));
    assert_eq!(button_slice(&editor), Some(11));
    let before = history(&editor);
    pick(&mut editor, "SwapButtonSlot3", &rest);
    click(&mut editor, "SwapButtonSlot3");
    key(&mut editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("SwapButtonSlot3"));
    assert_eq!(history(&editor), before);
    check_step(&mut editor, |editor| click(editor, "SwapButtonClear3"));
    assert_eq!(button_slice(&editor), None);
    check_step(&mut editor, |editor| pick(editor, "SwapButtonSlot3", &cut));
    assert_eq!(button_slice(&editor), Some(23));

    sample(&mut editor, &output)?;
    let button_history = history(&editor);
    let button_snapshot = snapshot(&mut editor);
    for state in 0..5 {
        preview(&mut editor, button, BUTTON, state, if state == 3 { 23 } else { 11 });
    }
    assert_eq!(history(&editor), button_history);
    assert_eq!(snapshot(&mut editor), button_snapshot);
    assert!(editor.app.world.get::<me_scene::SceneActive>(witness).unwrap().0);

    editor.state.select_entity(Some(toggle), &editor.app);
    check_step(&mut editor, |editor| pick(editor, "SwapToggleMode", "1"));
    assert!(label(&editor.tree(), "SwapToggleTargetBindingIssue").contains("Assign Target Graphic"));
    editor.app.world.get_mut::<UiToggle>(toggle).unwrap().target_graphic = Binding::bind(button);
    assert_eq!(label(&editor.tree(), "SwapToggleTargetBindingIssue"), "Invalid Target Graphic");
    editor.app.world.get_mut::<UiToggle>(toggle).unwrap().target_graphic = Binding::bind(target);
    check_step(&mut editor, |editor| pick(editor, "SwapToggleSlot0", &cut));
    check_step(&mut editor, |editor| pick(editor, "SwapToggleSlot3", &cut));
    assert_eq!(label(&editor.tree(), "SwapToggleState::lbl"), "Normal");
    let on = super::author_node(&editor.tree(), "SwapToggleOn").style.fill_color;
    let off = super::author_node(&editor.tree(), "SwapToggleOff").style.fill_color;
    assert_ne!(on, off, "initial preview uses current Is On");
    editor.app.world.get_mut::<UiToggle>(toggle).unwrap().on_sprites.pressed = Some(CanvasSpriteRef { guid: Some(meta.guid), path: PATH.into(), slice_id: 27 });

    set_narrow_inspector(&mut editor);
    editor.target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, editor.dimensions[0], editor.dimensions[1]);
    check_step(&mut editor, |editor| pick(editor, "SwapToggleSlot9", &rest));
    check_step(&mut editor, |editor| pick(editor, "SwapToggleSlot9", "none"));
    sample(&mut editor, &output)?;
    let tree = editor.tree();
    let slot = find_named_rect(&tree, "SwapToggleSlot8").unwrap();
    let clear = find_named_rect(&tree, "SwapToggleClear8").unwrap();
    let inspector = find_named_rect(&tree, "InspectorBody").unwrap();
    assert!((200.0..=201.0).contains(&inspector.width));
    assert!(slot.width >= 90.0 && clear.width >= 22.0 && clear.x + clear.width <= inspector.x + inspector.width);
    assert!(find_named_rect(&tree, "Drop_ToggleOnChanged").is_some());
    click(&mut editor, "SwapToggleSlot8");
    key(&mut editor, KeyCode::Escape, ModifiersState::empty());
    key(&mut editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("SwapToggleClear8"));
    key(&mut editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("SwapToggleSlot9"));
    let transactional = history(&editor);
    let persisted = snapshot(&mut editor);
    click(&mut editor, "SwapToggleOff");
    for state in 0..5 { preview(&mut editor, toggle, TOGGLE, state, if matches!(state, 0 | 3) { 23 } else { 11 }); }
    click(&mut editor, "SwapToggleOn");
    for state in 0..5 { preview(&mut editor, toggle, TOGGLE, state, if matches!(state, 0 | 3) { 23 } else { 11 }); }
    assert_eq!(history(&editor), transactional);
    assert_eq!(snapshot(&mut editor), persisted);
    assert!(editor.app.world.get::<UiToggle>(toggle).unwrap().is_on);
    assert!(!editor.app.world.get::<UiToggle>(peer).unwrap().is_on);
    assert!(editor.app.world.get::<me_scene::SceneActive>(witness).unwrap().0);

    preview(&mut editor, toggle, TOGGLE, 3, 23);
    let tree = editor.tree();
    assert_eq!(label(&tree, "SwapToggleSlot8::lbl"), "Missing Slice #27");
    let fallback = label(&tree, "SwapToggleFallback").split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(fallback.contains("On Pressed · Missing Slice #27 → Off Pressed"));
    assert!(find_named_rect(&tree, "SwapToggleFallback").unwrap().height > 16.0);
    let tree = super::author_reveal(&mut editor, "SwapToggleFallback");
    let image = editor.capture_tree(&tree, None, &output.join("inspector-narrow-fallback.png"))?;
    let thumbnail = find_named_rect(&tree, "SwapToggleActual::Thumbnail").unwrap();
    assert!(super::pixel_count(&image, thumbnail, |[r, g, b, _]| r < 100 && g > 100 && b > 220) > 100, "the thumbnail must sample the blue Off Pressed slice");
    let undo_redo_frames = verify_undo_redo_preview(&mut editor, toggle, &rest, &output)?;
    editor.app.world.get_mut::<UiToggle>(toggle).unwrap().sprites.pressed = None;
    sample(&mut editor, &output)?;
    preview(&mut editor, toggle, TOGGLE, 3, 11);
    let tree = editor.tree();
    let fallback = label(&tree, "SwapToggleFallback").split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(fallback.contains("On Pressed · Missing Slice #27 → Off Pressed · Empty → Author Sprite"), "{fallback}");

    meta.sprite.slices.push(SpriteSlice { id: 27, name: "Recovered".into(), ..pressed });
    meta.write(&path)?;
    editor.state.asset_index_revision += 1;
    sample(&mut editor, &output)?;
    preview(&mut editor, toggle, TOGGLE, 3, 27);
    editor.app.world.get_mut::<UiToggle>(toggle).unwrap().graphic = Binding::bind(target);
    click(&mut editor, "SwapToggleOff");
    assert_eq!(label(&editor.tree(), "SwapToggleActual::Value"), "Hidden · Graphic is Off");
    click(&mut editor, "SwapToggleOn");
    preview(&mut editor, toggle, TOGGLE, 3, 27);
    roundtrip(&mut editor, &output)?;
    fs::write(output.join("ss-04.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "check": "SS-04", "status": "pass", "button_states": 5, "toggle_combinations": 10, "inspector_width": inspector.width,
        "undo_redo_preview": undo_redo_frames
    }))?)?;
    println!("SS-04 passed: Button 5 states, Toggle 10 combinations, 200 px Inspector, 3 Undo/Redo preview frames, RON and BIN");
    Ok(())
}

fn verify_undo_redo_preview(editor: &mut Verification, owner: Entity, replacement: &str, output: &Path) -> Result<Vec<serde_json::Value>, Box<dyn std::error::Error>> {
    let before_tree = editor.tree();
    let on_color = super::author_node(&before_tree, "SwapToggleOn").style.fill_color;
    let off_color = super::author_node(&before_tree, "SwapToggleOff").style.fill_color;
    assert_ne!(on_color, off_color);
    assert_eq!(label(&before_tree, "SwapToggleActual::Slice"), "#23");
    let before = snapshot(editor);
    let [count, _] = history(editor);
    pick(editor, "SwapToggleSlot3", replacement);
    let edited = snapshot(editor);
    assert_ne!(edited, before);

    let mut frames = Vec::new();
    for (step, shortcut, slice, expected_label, rgba, scene, transactions) in [
        ("edited", None, 11, "states.png / Resting", [255, 50, 0, 255], &edited, [count + 1, 0]),
        ("undo", Some(KeyCode::KeyZ), 23, "states.png / Pressed", [0, 170, 255, 255], &before, [count, 1]),
        ("redo", Some(KeyCode::KeyY), 11, "states.png / Resting", [255, 50, 0, 255], &edited, [count + 1, 0]),
    ] {
        if let Some(shortcut) = shortcut { key(editor, shortcut, ModifiersState::CONTROL); }
        assert_eq!(editor.state.inspected_entity(), Some(owner), "{step}");
        let toggle = editor.app.world.get::<UiToggle>(owner).unwrap();
        assert_eq!(toggle.sprites.pressed.as_ref().unwrap().slice_id, slice, "{step}: Off Pressed slot");
        assert_eq!(toggle.on_sprites.pressed.as_ref().unwrap().slice_id, 27, "{step}: On Pressed slot");
        let tree = super::author_reveal(editor, "SwapToggleFallback");
        assert_eq!(label(&tree, "SwapToggleState::lbl"), "Pressed", "{step}");
        assert_eq!(super::author_node(&tree, "SwapToggleOn").style.fill_color, on_color, "{step}");
        assert_eq!(super::author_node(&tree, "SwapToggleOff").style.fill_color, off_color, "{step}");
        assert_eq!(label(&tree, "SwapToggleActual::Slice"), format!("#{slice}"), "{step}");
        let actual = label(&tree, "SwapToggleActual::Value");
        assert_eq!(actual, expected_label, "{step}");
        let reason = label(&tree, "SwapToggleFallback").split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(reason, "Fallback · On Pressed · Missing Slice #27 → Off Pressed", "{step}");

        let rect = |name| find_named_rect(&tree, name).unwrap();
        let inspector = rect("InspectorBody");
        assert!((200.0..=201.0).contains(&inspector.width), "{step}");
        let frame = format!("inspector-preview-{step}.png");
        let image = editor.capture_tree(&tree, None, &output.join(&frame))?;
        let thumbnail = rect("SwapToggleActual::Thumbnail");
        let fallback = rect("SwapToggleFallback");
        assert!(fallback.height > 16.0, "{step}: wrapped reason");
        for region in [thumbnail, fallback] {
            assert!(region.x >= inspector.x && region.x + region.width <= inspector.x + inspector.width
                && region.y >= inspector.y && region.y + region.height <= (inspector.y + inspector.height).min(image.height() as f32), "{step}: visible evidence");
        }
        let [x0, y0, x1, y1] = super::pixel_bounds(&image, thumbnail);
        let pixels = ((x1 - x0) * (y1 - y0)) as usize;
        assert_eq!(pixels, 30 * 30, "{step}: thumbnail area");
        assert_eq!(super::pixel_count(&image, thumbnail, |pixel| pixel == rgba), pixels, "{step}: thumbnail RGBA");
        assert_eq!(&snapshot(editor), scene, "{step}: scene snapshot");
        assert_eq!(history(editor), transactions, "{step}: transaction history");

        let rects = ["InspectorBody", "SwapToggleOn", "SwapToggleOff", "SwapToggleState", "SwapToggleSlot3", "SwapToggleSlot8",
            "SwapToggleActual::Thumbnail", "SwapToggleActual::Value", "SwapToggleActual::Slice", "SwapToggleFallback"]
            .into_iter().map(|name| { let r = rect(name); (name, [r.x, r.y, r.width, r.height]) }).collect::<std::collections::BTreeMap<_, _>>();
        frames.push(serde_json::json!({
            "step": step, "frame": frame, "preview": ["On", "Pressed"], "actual": actual, "actual_slice_id": slice,
            "off_pressed_slice_id": slice, "on_pressed_slice_id": 27, "reason": reason, "rects_xywh": rects,
            "thumbnail_bounds_xyxy": [x0, y0, x1, y1], "thumbnail_rgba": rgba, "thumbnail_pixels": pixels,
            "undo_len": transactions[0], "redo_len": transactions[1]
        }));
    }
    Ok(frames)
}

fn sample(editor: &mut Verification, output: &Path) -> VerifyResult {
    editor.capture(&output.join("inspector.png"))?;
    Ok(())
}

fn pick(editor: &mut Verification, field: &str, value: &str) {
    click(editor, field);
    click(editor, &format!("CanvasPick_{field}_{value}"));
}

fn preview(editor: &mut Verification, owner: Entity, kind: &str, state: usize, expected_slice: u32) {
    assert_eq!(editor.state.inspected_entity(), Some(owner));
    pick(editor, &format!("{kind}State"), &state.to_string());
    let tree = editor.tree();
    assert_eq!(label(&tree, &format!("{kind}Actual::Slice")), format!("#{expected_slice}"));
    assert!(find_named_rect(&tree, &format!("{kind}Actual::Thumbnail")).is_some());
}

fn snapshot(editor: &mut Verification) -> String {
    ron::to_string(&capture_scene_snapshot(&mut editor.app.world, "SS-04")).unwrap()
}

fn history(editor: &Verification) -> [usize; 2] {
    let log = editor.app.world.resource::<TransactionLog>();
    [log.undo_len(), log.redo_len()]
}

fn check_step(editor: &mut Verification, change: impl FnOnce(&mut Verification)) {
    let before = snapshot(editor);
    let [count, _] = history(editor);
    change(editor);
    let after = snapshot(editor);
    assert_ne!(before, after);
    assert_eq!(history(editor), [count + 1, 0]);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(snapshot(editor), before);
    assert_eq!(history(editor), [count, 1]);
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(snapshot(editor), after);
    assert_eq!(history(editor), [count + 1, 0]);
}

fn roundtrip(editor: &mut Verification, output: &Path) -> VerifyResult {
    let original = transition_config(editor);
    for kind in [TOGGLE, BUTTON] {
        let owner = editor.entity(if kind == TOGGLE { "Toggle" } else { "Button" });
        editor.state.select_entity(Some(owner), &editor.app);
        check_step(editor, |editor| pick(editor, &format!("{kind}Mode"), "0"));
        assert_eq!(label(&editor.tree(), &format!("{kind}Mode::lbl")), "Color Tint");
    }
    let tint = transition_config(editor);
    let scene = me_scene::capture_scene_document(&mut editor.app.world, "SS-04");
    let ron_path = output.join("ss-04.mscene.ron");
    let bin_path = output.join("ss-04.mscene.bin");
    me_scene::save_scene_ron(&ron_path, &scene)?;
    me_scene::save_scene_bin(&bin_path, &scene)?;
    for loaded in [me_scene::load_scene_ron(&ron_path)?, me_scene::load_scene_bin(&bin_path)?] {
        editor.state.select_entity(None, &editor.app);
        me_scene::format::try_restore_scene_snapshot(&mut editor.app.world, &loaded)?;
        assert_eq!(transition_config(editor), tint);
        let owner = editor.entity("Toggle");
        let target = editor.entity("Target");
        let group = editor.entity("Group");
        let toggle = editor.app.world.get::<UiToggle>(owner).unwrap();
        assert_eq!(toggle.target_graphic.target(), Some(target));
        assert_eq!(toggle.graphic.target(), Some(target));
        assert_eq!(toggle.group.target(), Some(group));
        assert!(toggle.is_on);
        for kind in [TOGGLE, BUTTON] {
            let owner = editor.entity(if kind == TOGGLE { "Toggle" } else { "Button" });
            editor.state.select_entity(Some(owner), &editor.app);
            pick(editor, &format!("{kind}Mode"), "1");
            assert_eq!(label(&editor.tree(), &format!("{kind}State::lbl")), "Normal");
        }
        assert_eq!(transition_config(editor), original);
    }
    Ok(())
}

fn transition_config(editor: &mut Verification) -> [String; 2] {
    let button = editor.entity("Button");
    let toggle = editor.entity("Toggle");
    let button = editor.app.world.get::<UiButton>(button).unwrap();
    let toggle = editor.app.world.get::<UiToggle>(toggle).unwrap();
    [
        ron::to_string(&(button.transition, &button.sprites, button.normal_color, button.hovered_color, button.focused_color, button.pressed_color, button.disabled_color)).unwrap(),
        ron::to_string(&(toggle.transition, &toggle.sprites, &toggle.on_sprites, toggle.normal_color, toggle.hovered_color, toggle.focused_color, toggle.pressed_color, toggle.disabled_color)).unwrap(),
    ]
}
