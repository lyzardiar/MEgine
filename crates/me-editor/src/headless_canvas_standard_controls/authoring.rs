//! Editor menu, persistence, transaction and narrow Inspector evidence.

use super::{MASKED, SCENE, Verification, VerifyResult, WIDE, open};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusPanel};
use me_ecs::{Entity, ParentEntity};
use me_scene::{CanvasBindingError, CanvasBindingSlot as Slot, RectTransform, RuntimeCanvasEntityBinding as Binding, TransactionLog, UiDropdown, UiSlider, UiText, UiToggle, UiToggleGroup,
    capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin};
use me_ui::{UiRect, UiTree, WidgetKind};
use me_ui::dock::{DockNode, DockTab, SplitAxis};
use serde_json::json;
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

pub(super) fn creation_and_persistence(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    for (menu, id, name, slots, size) in [
        ("Menu_GameObject", "Menu_CreateUiSlider", "Slider", &[Slot::SliderFill, Slot::SliderHandle, Slot::SliderTargetGraphic][..], [200.0, 28.0]),
        ("Hier_Create", "Menu_CreateUiToggle", "Toggle", &[Slot::ToggleGraphic, Slot::ToggleTargetGraphic][..], [200.0, 32.0]),
        ("Hierarchy context", "Menu_CreateUiDropdown", "Dropdown", &[Slot::DropdownCaptionText, Slot::DropdownCaptionImage, Slot::DropdownTargetGraphic][..], [220.0, 40.0]),
    ] {
        editor.state.new_2d_scene(&mut editor.app);
        let context_canvas = if menu == "Hierarchy context" {
            editor.click("Menu_GameObject");
            editor.click("MenuSub_go-ui");
            editor.click("CreateUiCanvasBtn");
            Some(editor.entity("Canvas"))
        } else { None };
        let before = capture_scene_document(&mut editor.app.world, "");
        let history = undo_len(editor);
        if let Some(canvas) = context_canvas {
            let tree = editor.tree();
            let row = rect(&tree, &format!("EntityRow_{}", canvas.to_bits()));
            let point = [row.x + row.width * 0.5, row.y + row.height * 0.5];
            editor.move_cursor(point);
            let tree = editor.tree();
            for action in [ElementState::Pressed, ElementState::Released] {
                editor.controls.handle_mouse_button(MouseButton::Right, action, &tree, &mut editor.state, &mut editor.app, None);
            }
        } else { editor.click(menu); }
        editor.click("MenuSub_go-ui");
        editor.click(id);
        let after_count = capture_scene_document(&mut editor.app.world, "").entities.len();
        assert_template(editor, name, size, slots);
        assert_eq!(undo_len(editor), history + 1, "{name} initial transaction count");
        assert!(editor.state.undo(&mut editor.app).is_some(), "{name} undo");
        assert_eq!(capture_scene_document(&mut editor.app.world, ""), before, "{name} entire template undo");
        assert!(editor.state.redo(&mut editor.app).is_some(), "{name} redo");
        assert_eq!(capture_scene_document(&mut editor.app.world, "").entities.len(), after_count, "{name} entire template redo");
        assert_template(editor, name, size, slots);
    }

    open(editor)?;
    let owner = select(editor, "Canvas");
    let before = undo_len(editor);
    click_inspector(editor, "OpenAddCompBtn");
    editor.click("MenuSub_comp-ui");
    editor.click("AddComp_UiToggleGroup");
    assert!(editor.app.world.get::<UiToggleGroup>(owner).is_some(), "Toggle Group attachment");
    assert_eq!(undo_len(editor), before + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<UiToggleGroup>(owner).is_none());
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<UiToggleGroup>(owner).is_some());

    open(editor)?;
    let path = project.join(SCENE);
    let original = fs::read(&path)?;
    let scene_name = load_scene_ron(&path)?.name;
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    let original_meta = fs::read(&sidecar)?;
    let before = capture_scene_document(&mut editor.app.world, &scene_name);
    let empty = editor.entity("Empty_Dropdown");
    assert_eq!(editor.app.world.get::<UiDropdown>(empty).unwrap().value, -1);
    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty);
    let saved = load_scene_ron(&path)?;
    assert_eq!(saved, before, "save changed the serialized controls");
    let bin = output.join("Main-roundtrip.mscene.bin");
    save_scene_bin(&bin, &saved)?;
    assert_eq!(load_scene_bin(&bin)?, saved, "scene archive round trip");
    editor.state.open_scene_document(&path, &mut editor.app)?;
    assert_eq!(capture_scene_document(&mut editor.app.world, &scene_name), saved, "saved RON reopen");
    assert_eq!(fs::read(&sidecar)?, original_meta, "scene GUID/import settings bytes");
    fs::write(&path, original)?;

    let toggle = editor.entity("Toggle_Med");
    editor.app.world.get_mut::<UiToggle>(toggle).unwrap().group = Binding::Missing(65535);
    let _game = super::game::Replay::play(editor, WIDE);
    for _ in 0..3 {
        editor.state.sync_game_slot(&mut editor.app, UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 });
    }
    let issues = editor.state.console_logs.iter().filter(|log| log.message.contains("InvalidToggleGroup")).count();
    assert_eq!(issues, 1, "invalid toggle group diagnostic must appear once in three frames");
    editor.state.exit_play_mode(&mut editor.app);
    Ok(())
}

fn assert_template(editor: &mut Verification, name: &str, size: [f32; 2], slots: &[Slot]) {
    let entity = editor.entity(name);
    assert_eq!(editor.app.world.get::<RectTransform>(entity).unwrap().size_delta, size);
    let canvas = editor.entity("Canvas");
    assert_eq!(editor.app.world.get::<ParentEntity>(entity).unwrap().0, canvas);
    for slot in slots { slot.resolve(&editor.app.world, entity).expect("template binding"); }
    if name == "Dropdown" {
        let control = editor.app.world.get::<UiDropdown>(entity).unwrap();
        assert_eq!(control.options.iter().map(|option| option.text.as_str()).collect::<Vec<_>>(), ["Option A", "Option B", "Option C"]);
        assert_eq!(control.value, 0);
    }
}

pub(super) fn transactions_and_bindings(editor: &mut Verification) -> VerifyResult {
    open(editor)?;
    let slider = select(editor, "VerticalMix_Slider");
    editor.app.world.get_mut::<UiSlider>(slider).unwrap().value = 0.75;
    let before = undo_len(editor);
    number(editor, "Input_SliderMax", "0.25");
    let assert_slider = |editor: &Verification, max, value| {
        let slider = editor.app.world.get::<UiSlider>(slider).unwrap();
        assert_eq!((slider.max_value, slider.value), (max, value), "Slider range and clamped value");
    };
    assert_slider(editor, 0.25, 0.25);
    assert_eq!(undo_len(editor), before + 1, "Slider max/value transaction");
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_slider(editor, 1.0, 0.75);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_slider(editor, 0.25, 0.25);

    let low = editor.entity("Toggle_Low");
    let med = select(editor, "Toggle_Med");
    let before = undo_len(editor);
    click_inspector(editor, "Chk_ToggleIsOn");
    let pair = |editor: &Verification| (editor.app.world.get::<UiToggle>(low).unwrap().is_on, editor.app.world.get::<UiToggle>(med).unwrap().is_on);
    assert_eq!(pair(editor), (false, true));
    assert_eq!(undo_len(editor), before + 1, "Toggle group transaction");
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(pair(editor), (true, false));
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(pair(editor), (false, true));

    let dropdown = select(editor, MASKED);
    let title = Slot::DropdownCaptionText.resolve(&editor.app.world, dropdown).unwrap();
    editor.app.world.get_mut::<UiDropdown>(dropdown).unwrap().value = 3;
    editor.app.world.get_mut::<UiText>(title).unwrap().text = "Dagger".into();
    let before = undo_len(editor);
    click_inspector(editor, "Btn_DropdownOptDel_3");
    let assert_dropdown = |editor: &Verification, count, index, text: &str| {
        let control = editor.app.world.get::<UiDropdown>(dropdown).unwrap();
        assert_eq!((control.options.len(), control.value), (count, index));
        assert_eq!(editor.app.world.get::<UiText>(title).unwrap().text, text);
    };
    assert_dropdown(editor, 3, 2, "Staff (Locked)");
    assert_eq!(undo_len(editor), before + 1, "Dropdown options/index/caption transaction");
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_dropdown(editor, 4, 3, "Dagger");
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_dropdown(editor, 3, 2, "Staff (Locked)");

    for (name, slot, id) in [
        ("Volume_Slider", Slot::SliderFill, "Slot_SliderFill"),
        ("Volume_Slider", Slot::SliderHandle, "Slot_SliderHandle"),
        ("Toggle_Low", Slot::ToggleGraphic, "Slot_ToggleGraphic"),
        (MASKED, Slot::DropdownCaptionText, "Slot_DropdownCaptionText"),
        ("Toggle_Low", Slot::ToggleGroup, "Slot_ToggleGroup"),
    ] {
        open(editor)?;
        let owner = editor.entity(name);
        let target = slot.resolve(&editor.app.world, owner).unwrap();
        let target_name = editor.app.world.get::<me_scene::SceneName>(target).unwrap().0.clone();
        if slot == Slot::ToggleGroup {
            let canvas = editor.entity("Canvas");
            editor.app.world.entity_mut(owner).insert(ParentEntity(canvas));
            editor.app.tick_edit_only();
        }
        editor.state.select_entity(Some(target), &editor.app);
        editor.state.delete_selected(&mut editor.app);
        let Err(CanvasBindingError::Missing(missing)) = slot.resolve(&editor.app.world, owner) else {
            panic!("{name} {slot:?} deletion did not preserve the Missing binding");
        };
        editor.state.select_entity(Some(owner), &editor.app);
        let tree = editor.tree();
        assert!(tree.iter().any(|(_, node)| node.name.starts_with(id) && match &node.kind {
            WidgetKind::Label { text, .. } => text.contains("Missing") && text.contains(&missing.to_string()),
            WidgetKind::Button { label, .. } => label.contains("Missing") && label.contains(&missing.to_string()),
            _ => false,
        }), "{name} {id} missing indicator");
        assert!(editor.state.undo(&mut editor.app).is_some());
        let restored = editor.entity(&target_name);
        assert_eq!(slot.resolve(&editor.app.world, owner), Ok(restored), "{name} {slot:?} reconnect");
    }
    Ok(())
}

pub(super) fn narrow(editor: &mut Verification, output: &Path) -> VerifyResult {
    open(editor)?;
    for width in [200.0, 320.0, 440.0] {
        editor.dimensions = super::super::DIMENSIONS;
        let tabs = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let available = editor.dimensions[0] as f32 - 3.0;
        editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (available - width) / available, first: tabs("scene_view"), second: tabs("inspector") };
        editor.state.dock.maximized = None;
        select(editor, "Volume_Slider");
        editor.state.insp_scroll = 0.0;
        let tree = editor.tree();
        let bounds = rect(&tree, "InspectorBody");
        assert!((bounds.width - width).abs() <= 1.0, "Inspector width {bounds:?}");
        let anchor = rect(&tree, "RectAnchorPresetBtn");
        let x = rect(&tree, "CanvasEdit_RectPosX");
        let y = rect(&tree, "CanvasEdit_RectPosY");
        assert!(anchor.x + anchor.width <= x.x && x.x + x.width <= y.x && (x.y - y.y).abs() < 1.0);
        for item in [anchor, x, y] { assert_inside(bounds, item, "Rect Transform grid"); }
        editor.capture(&output.join(format!("inspector-slider-{width}.png")))?;
    }
    let mut receipts = Vec::new();
    for size in [[1024, 720], [880, 640]] {
        editor.dimensions = size;
        let tabs = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let width = size[0] as f32 - 3.0;
        editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (width - 200.0) / width,
            first: tabs("scene_view"), second: tabs("inspector") };
        editor.state.dock.maximized = None;
        for (name, fields, slots, fold) in [
            ("Volume_Slider", &["Input_SliderMin", "Input_SliderMax", "Input_SliderValue"][..], &["Slot_SliderFill", "Slot_SliderHandle"][..], "Fold_UiSlider"),
            ("Toggle_Low", &[][..], &["Slot_ToggleGroup"][..], "Fold_UiToggle"),
            ("Quality_Group", &[][..], &[][..], "Fold_UiToggleGroup"),
            (MASKED, &["Input_DropdownMaxVisible", "Input_DropdownItemHeight", "Input_DropdownOptText_0"][..], &["Slot_DropdownCaptionText", "Slot_DropdownCaptionImage"][..], "Fold_UiDropdown"),
        ] {
            select(editor, name);
            let tree = editor.tree();
            let bounds = rect(&tree, "InspectorBody");
            assert!((bounds.width - 200.0).abs() <= 1.0, "200 px Inspector measured {}", bounds.width);
            let fold = rect(&tree, fold);
            assert_inside(bounds, fold, "component header");
            let field_widths: Vec<_> = fields.iter().map(|id| {
                let field = rect(&tree, id);
                assert_inside(bounds, field, id);
                assert!(field.width >= 64.0, "{id} narrower than 64 px: {field:?}");
                field.width
            }).collect();
            let slot_widths: Vec<_> = slots.iter().map(|id| {
                let slot = rect(&tree, id);
                assert_inside(bounds, slot, id);
                assert!(slot.width >= 120.0, "{id} narrower than 120 px: {slot:?}");
                slot.width
            }).collect();
            if name == "Volume_Slider" {
                let track = rect(&tree, "Slider_SliderValue");
                let input = rect(&tree, "Input_SliderValue");
                assert!(track.y + track.height <= input.y + 0.5, "Slider value track and field overlap");
            }
            if name == MASKED {
                let buttons = ["Btn_DropdownOptUp_0", "Btn_DropdownOptDown_0", "Btn_DropdownOptDel_0"].map(|id| rect(&tree, id));
                for button in buttons {
                    assert_inside(bounds, button, "Dropdown option action");
                    assert!(button.width >= 20.0 && button.height >= 22.0, "Dropdown action hit size: {button:?}");
                }
                assert!(buttons.windows(2).all(|pair| pair[0].x + pair[0].width <= pair[1].x + 0.5));
                let sprite = rect(&tree, "Pick_DropdownOptSprite_0");
                assert_inside(bounds, sprite, "Dropdown option Sprite");
                assert!(sprite.y >= buttons[0].y + buttons[0].height - 0.5, "Dropdown option Sprite did not stack");
            }
            receipts.push(json!({"window": size, "inspector": bounds.width, "entity": name, "fields": field_widths, "slots": slot_widths}));
        }
    }
    editor.dimensions = super::super::DIMENSIONS;
    editor.state.apply_layout(EditorLayout::Default);
    fs::write(output.join("editor-inspector-200px.json"), serde_json::to_vec_pretty(&receipts)?)?;
    Ok(())
}

fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.state.insp_scroll = 0.0;
    entity
}

fn undo_len(editor: &Verification) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }

fn rect(tree: &UiTree, id: &str) -> UiRect { find_named_rect(tree, id).unwrap_or_else(|| panic!("missing Inspector node {id}")) }

fn assert_inside(bounds: UiRect, item: UiRect, id: &str) {
    assert!(item.width > 0.0 && item.x >= bounds.x - 0.5 && item.x + item.width <= bounds.x + bounds.width + 0.5, "{id} horizontally clipped: {item:?} outside {bounds:?}");
}

fn click_inspector(editor: &mut Verification, id: &str) {
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody");
    let item = rect(&tree, id);
    let y = item.y + item.height * 0.5;
    if !(body.y + 4.0..=body.y + body.height - 4.0).contains(&y) {
        editor.state.insp_scroll = (editor.state.insp_scroll + y - (body.y + body.height * 0.5)).max(0.0);
    }
    let tree = editor.tree();
    let item = rect(&tree, id);
    let point = [item.x + item.width * 0.5, item.y + item.height * 0.5];
    assert_eq!(hover_name(&tree, point[0], point[1]), id, "Inspector hit {id}");
    editor.click_position(point);
}

fn number(editor: &mut Verification, id: &str, value: &str) {
    click_inspector(editor, id);
    editor.controls.handle_ime_commit(value, &mut editor.state);
    editor.controls.route_key(EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
}

#[cfg(test)]
#[test]
#[ignore = "requires a headless GPU"]
fn standard_controls_save_reopen_and_replay() {
    fn run() -> VerifyResult {
        use crate::game_input::GameViewportMetrics;
        use std::time::{SystemTime, UNIX_EPOCH};

        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let output = repo.join(format!("tmp/docs-artifacts/canvas-standard-controls/save-reopen-{nonce}"));
        let project = output.join("project");
        let pack = project.join(super::PACK);
        super::copy_fixture(&repo.join(super::PACK), &pack)?;
        let fixture = pack.join("repros");
        let truth: Vec<super::Truth> = serde_json::from_slice(&fs::read(fixture.join("steps-truth.json"))?)?;
        let events = fs::read_to_string(fixture.join("events-truth.txt"))?;
        let mut editor = Verification::new(&project)?;
        let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
        editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        editor.state.console_auto_clear.play = false;

        println!("Canvas standard save/reopen evidence: {}", output.display());
        creation_and_persistence(&mut editor, &project, &output)?;
        println!("Canvas standard save/reopen: full RON, BIN round trip and sidecar PASS");
        transactions_and_bindings(&mut editor)?;
        narrow(&mut editor, &output)?;
        super::verify_replay(&mut editor, &fixture, &output, &truth, &events.lines().collect::<Vec<_>>(), WIDE, "720p")?;
        println!("Canvas standard save/reopen: 720p Slider/Dropdown replay PASS");
        Ok(())
    }

    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| run().unwrap()).unwrap().join().unwrap();
}
