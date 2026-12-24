use super::*;
use crate::controls::hover_name;
use crate::workspace::find_rect;
use me_scene::{DropdownOption, RectTransform, UiImage, UiText};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};

struct Editor { app: App, state: EditorState }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state }
    }

    fn command(&mut self, id: &str) {
        assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn create(&mut self, id: &str) -> Entity {
        self.command(id);
        self.state.selected.unwrap()
    }

    fn select(&mut self, e: Entity) { self.state.select_entity(Some(e), &self.app); }

    fn field(&mut self, id: &str, draft: &str) {
        self.command(id);
        assert_eq!(self.state.numeric_field.as_deref(), Some(id));
        self.state.numeric_draft = draft.into();
        crate::inspector_2d_actions::commit_field(&mut self.state, &mut self.app);
    }

    fn remove(&mut self, e: Entity) {
        assert!(self.state.commit_tx(&mut self.app, TransactionBatch {
            label: "delete_entity".into(), ops: vec![SceneOp::Despawn { entity_bits: e.to_bits() }],
        }).is_some());
    }

    fn undo(&mut self) -> String { self.state.undo(&mut self.app).unwrap() }
    fn redo(&mut self) -> String { self.state.redo(&mut self.app).unwrap() }

    fn form(&self, e: Entity, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        crate::inspector_standard_controls::build(&mut tree, &self.app, &self.state, root, e);
        tree.set_root(root);
        tree.compute_layout(width, 2200.0);
        tree
    }
}

#[test]
fn standard_inspector_scrollbar_axis_preserves_custom_size_and_uses_one_undo() {
    use me_scene::{ScrollbarAxis, TransactionLog};
    let mut ed = Editor::new();
    let owner = ed.create("Menu_CreateUiScrollbar");
    let handle = Slot::ScrollbarHandle.resolve(&ed.app.world, owner).unwrap();
    let depth = |ed: &Editor| ed.app.world.resource::<TransactionLog>().undo_len();
    let root_rect = |ed: &Editor| *ed.app.world.get::<RectTransform>(owner).unwrap();
    let handle_rect = |ed: &Editor| *ed.app.world.get::<RectTransform>(handle).unwrap();
    let initial_depth = depth(&ed);
    let horizontal = (root_rect(&ed), handle_rect(&ed));
    ed.command("Drop_ScrollbarAxis");
    assert!(scrollbar_picker_key(winit::keyboard::KeyCode::End, &mut ed.state, &mut ed.app));
    assert!(scrollbar_picker_key(winit::keyboard::KeyCode::Enter, &mut ed.state, &mut ed.app));
    assert_eq!(depth(&ed), initial_depth + 1);
    let vertical = crate::canvas_ops::scrollbar::scrollbar_template_rects(ScrollbarAxis::Vertical);
    assert_eq!((root_rect(&ed), handle_rect(&ed)), vertical);
    assert_eq!(ed.undo(), "Change Scrollbar Axis");
    assert_eq!((root_rect(&ed), handle_rect(&ed)), horizontal);
    ed.redo();
    ed.command("Drop_ScrollbarAxis");
    ed.command("StandardCanvasPick_Drop_ScrollbarAxis_1");
    assert_eq!(depth(&ed), initial_depth + 1);
    ed.app.world.get_mut::<RectTransform>(owner).unwrap().size_delta = [38.0, 340.0];
    ed.command("Drop_ScrollbarAxis");
    ed.command("StandardCanvasPick_Drop_ScrollbarAxis_0");
    assert_eq!(root_rect(&ed).size_delta, [38.0, 340.0]);
    assert_eq!(handle_rect(&ed), horizontal.1);
    ed.undo();
    assert_eq!(root_rect(&ed).size_delta, [38.0, 340.0]);
    assert_eq!(handle_rect(&ed), vertical.1);
}

#[test]
fn standard_inspector_scrollbar_bindings_preserve_identity_and_focus() {
    use me_scene::{CanvasBindingError, ScrollRect, TransactionLog};
    let mut ed = Editor::new();
    let first = ed.create("Menu_CreateUiScrollView");
    let canvas = canvas_ancestor(&ed.app.world, first).unwrap();
    ed.select(canvas);
    let second = ed.create("Menu_CreateUiScrollView");
    ed.select(canvas);
    let owner = ed.create("Menu_CreateUiScrollbar");
    ed.command("Drop_ScrollbarAxis");
    ed.command("StandardCanvasPick_Drop_ScrollbarAxis_1");
    ed.field("Input_ScrollbarValue", "0.6");
    let slot = Slot::ScrollbarScrollRect;
    let previous = |ed: &Editor| slot.binding(&ed.app.world, owner).unwrap();
    let depth = |ed: &Editor| ed.app.world.resource::<TransactionLog>().undo_len();
    let initial_depth = depth(&ed);
    let slot_id = "Slot_ScrollbarScrollRect";
    ed.command(slot_id);
    ed.command(&format!("StandardCanvasPick_{slot_id}_{}", first.to_bits()));
    assert_eq!(slot.resolve(&ed.app.world, owner), Ok(first));
    assert_eq!(depth(&ed), initial_depth + 1);
    assert_eq!(ed.state.canvas_controls.focus.as_deref(), Some(slot_id));
    ed.command(slot_id);
    ed.command(&format!("StandardCanvasPick_{slot_id}_{}", first.to_bits()));
    assert_eq!(depth(&ed), initial_depth + 1);

    ed.command(slot_id);
    assert!(picker_entries(&ed.state, &ed.app, slot_id).unwrap().iter().any(|entry| matches!(entry,
        MenuEntry::Item { id, enabled: true, .. } if id.ends_with(&second.to_bits().to_string()))));
    ed.app.world.get_mut::<ScrollRect>(second).unwrap().vertical = false;
    ed.command(&format!("StandardCanvasPick_{slot_id}_{}", second.to_bits()));
    assert_eq!(slot.resolve(&ed.app.world, owner), Ok(first));
    assert_eq!(depth(&ed), initial_depth + 1);
    assert_eq!(scrollbar_rejected_pick(&ed.state, owner, slot), Some("Vertical axis is off. Enable it or pick another target."));
    assert!(scrollbar_rejected_pick(&ed.state, owner, Slot::ScrollbarHandle).is_none());
    ed.command(slot_id);
    assert!(scrollbar_picker_key(winit::keyboard::KeyCode::Escape, &mut ed.state, &mut ed.app));
    assert_eq!(ed.state.canvas_controls.focus.as_deref(), Some(slot_id));
    assert_eq!(depth(&ed), initial_depth + 1);
    ed.app.world.get_mut::<ScrollRect>(second).unwrap().vertical = true;
    assert!(drop_entity(&mut ed.state, &mut ed.app, slot_id, second));
    assert_eq!(slot.resolve(&ed.app.world, owner), Ok(second));
    assert_eq!(depth(&ed), initial_depth + 2);
    assert!(scrollbar_rejected_pick(&ed.state, owner, slot).is_none());
    ed.undo();
    assert_eq!(slot.resolve(&ed.app.world, owner), Ok(first));
    ed.redo();
    assert_eq!(slot.resolve(&ed.app.world, owner), Ok(second));

    let before_play = *ed.app.world.get::<UiScrollbar>(owner).unwrap();
    ed.state.is_playing = true;
    ed.command("Chk_ScrollbarHeaderInteractable");
    ed.command("Btn_ScrollbarScrollRectClear");
    ed.command(slot_id);
    assert_eq!(ed.state.open_menu, OpenMenu::None);
    assert!(drop_entity(&mut ed.state, &mut ed.app, slot_id, first));
    assert!(edit_field(&mut ed.state, &mut ed.app, owner, "Input_ScrollbarValue", "0.8"));
    assert_eq!(ed.app.world.get::<UiScrollbar>(owner), Some(&before_play));
    assert_eq!(depth(&ed), initial_depth + 2);
    ed.state.is_playing = false;

    ed.app.world.get_mut::<ScrollRect>(second).unwrap().enabled = false;
    assert!(scrollbar_binding_issue(&ed.app.world, owner, slot).unwrap().contains("disabled"));
    ed.command("Btn_ScrollbarScrollRectPing");
    assert_eq!(ed.state.selected, Some(second));
    assert_eq!(ed.state.focus_panel, FocusPanel::Hierarchy);
    ed.select(owner);
    ed.remove(second);
    let Binding::Missing(id) = previous(&ed) else { panic!("expected stable Missing binding"); };
    assert_eq!(slot.resolve(&ed.app.world, owner), Err(CanvasBindingError::Missing(id)));
    assert!(scrollbar_binding_issue(&ed.app.world, owner, slot).unwrap().contains(&format!("#{id}")));
    ed.command("Btn_ScrollbarScrollRectClear");
    assert_eq!(previous(&ed), Binding::Unassigned);
    assert_eq!(depth(&ed), initial_depth + 4);
    assert_eq!(ed.state.canvas_controls.focus.as_deref(), Some(slot_id));
    assert_eq!(value(&ed.app.world, owner, "Input_ScrollbarValue").as_deref(), Some("0.6"));
    assert_eq!(ed.undo(), "Clear Scrollbar Reference");
    assert_eq!(previous(&ed), Binding::Missing(id));
    ed.undo();
    assert!(previous(&ed).resolve(&ed.app.world).is_some());
    assert_eq!(me_scene::CanvasEntityBinding::Entity(id), previous(&ed).status(&ed.app.world));
}

#[test]
fn standard_inspector_thumb_click_and_rail_seek_use_separate_ranges() {
    use winit::event::{ElementState, MouseButton};
    let mut ed = Editor::new();
    let owner = ed.create("Menu_CreateUiSlider");
    let mut input = crate::controls::EditorInputController::default();
    let depth = |ed: &Editor| ed.app.world.resource::<me_scene::TransactionLog>().undo_len();
    let value = |ed: &Editor| ed.app.world.get::<UiSlider>(owner).unwrap().value;
    let before = depth(&ed);
    for width in [200.0, 320.0, 440.0] {
        for expected in [0.0, 1.0, 0.123] {
            ed.app.world.get_mut::<UiSlider>(owner).unwrap().value = expected;
            let tree = ed.form(owner, width);
            let thumb = find_rect(&tree, "Slider_SliderValue::Thumb").unwrap();
            input.cursor_px = [thumb.x + 2.0, thumb.y + thumb.height * 0.5];
            assert_eq!(hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), "Slider_SliderValue");
            for phase in [ElementState::Pressed, ElementState::Released] {
                input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut ed.state, &mut ed.app, None);
                assert_eq!((value(&ed), depth(&ed)), (expected, before), "{width} {phase:?}");
            }
        }
    }
    let tree = ed.form(owner, 320.0);
    let rail = find_rect(&tree, "Slider_SliderValue").unwrap();
    input.cursor_px = [rail.x + rail.width * 0.75, rail.y + rail.height * 0.5];
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut ed.state, &mut ed.app, None);
    }
    assert_eq!((value(&ed), depth(&ed)), (0.75, before + 1));
    ed.undo();
    assert_eq!(value(&ed), 0.123);
}

#[test]
fn standard_inspector_slider_one_transaction_for_range_axis_and_scrub() {
    let mut ed = Editor::new();
    let owner = ed.create("Menu_CreateUiSlider");
    ed.field("Input_SliderMax", "10");
    ed.field("Input_SliderValue", "7.4");
    ed.field("Input_SliderMax", "5");
    let value = |ed: &Editor| ed.app.world.get::<UiSlider>(owner).unwrap().value;
    assert_eq!(value(&ed), 5.0);
    assert_eq!(ed.undo(), "Edit Slider Values");
    assert_eq!(value(&ed), 7.4);
    assert_eq!(ed.app.world.get::<UiSlider>(owner).unwrap().max_value, 10.0);
    ed.redo();
    assert_eq!(value(&ed), 5.0);
    ed.undo();
    ed.command("Chk_SliderWholeNumbers");
    assert_eq!(value(&ed), 7.0);
    ed.undo();
    assert_eq!(value(&ed), 7.4);

    let fill = Slot::SliderFill.resolve(&ed.app.world, owner).unwrap();
    let authored = *ed.app.world.get::<RectTransform>(fill).unwrap();
    ed.command("StandardCanvasPick_Drop_SliderDirection_2");
    assert_eq!(ed.app.world.get::<UiSlider>(owner).unwrap().direction, SliderDirection::BottomToTop);
    assert_eq!(ed.app.world.get::<RectTransform>(fill).unwrap().anchor_max, [1.0, 0.0]);
    assert_eq!(ed.app.world.get::<RectTransform>(owner).unwrap().size_delta, [28.0, 200.0]);
    ed.undo();
    assert_eq!(ed.app.world.get::<RectTransform>(fill), Some(&authored));
    assert_eq!(ed.app.world.get::<UiSlider>(owner).unwrap().direction, SliderDirection::LeftToRight);
    ed.redo();

    let rect = UiRect { x: 20.0, y: 0.0, width: 100.0, height: 22.0 };
    let drag = shared::FieldDrag::begin("Slider_SliderValue", rect, 40.0, &ed.state, &ed.app).unwrap();
    drag.update(85.0, false, &ed.state, &mut ed.app);
    assert_eq!(value(&ed), 6.5);
    drag.update(50.0, false, &ed.state, &mut ed.app);
    assert_eq!(value(&ed), 3.0);
    drag.finish(50.0, false, &mut ed.state, &mut ed.app, true);
    assert_eq!(ed.undo(), "Edit Slider Values");
    assert_eq!(value(&ed), 7.4);
    ed.redo();
    assert_eq!(value(&ed), 3.0);
    let drag = shared::FieldDrag::begin("Input_SliderValue", rect, 30.0, &ed.state, &ed.app).unwrap();
    drag.update(63.0, false, &ed.state, &mut ed.app);
    assert!(value(&ed) > 3.0);
    drag.finish(63.0, false, &mut ed.state, &mut ed.app, false);
    assert_eq!(value(&ed), 3.0);
    ed.field("Input_SliderMin", "11");
    assert_eq!(value(&ed), 11.0);
    assert!(shared::FieldDrag::begin("Slider_SliderValue", rect, 50.0, &ed.state, &ed.app).is_none());
    assert!(find_rect(&ed.form(owner, 200.0), "Lbl_SliderDegenerateWarn").is_some());
}

#[test]
fn standard_inspector_toggle_group_changes_are_atomic_and_recoverable() {
    let mut ed = Editor::new();
    let group = ed.create("Menu_CreateUiToggle");
    ed.command("AddComp_UiToggleGroup");
    let a = ed.create("Menu_CreateUiToggle");
    ed.select(group);
    let b = ed.create("Menu_CreateUiToggle");
    for e in [a, b] {
        ed.select(e);
        ed.command(&format!("StandardCanvasPick_Slot_ToggleGroup_{}", group.to_bits()));
    }
    let checked = |ed: &Editor, e| ed.app.world.get::<UiToggle>(e).unwrap().is_on;
    assert!(checked(&ed, a));
    assert!(!checked(&ed, b));
    ed.command("Chk_ToggleIsOn");
    assert!(!checked(&ed, a) && checked(&ed, b));
    assert_eq!(ed.undo(), "Change Toggle State");
    assert!(checked(&ed, a) && !checked(&ed, b));
    ed.redo();
    ed.command("Chk_ToggleIsOn");
    assert_eq!(ed.state.status_message, "Active member cannot be switched off while Allow Switch Off is false");
    assert!(checked(&ed, b));

    ed.select(group);
    ed.command("Chk_ToggleGroupAllowOff");
    ed.select(b);
    ed.command("Chk_ToggleIsOn");
    ed.select(group);
    ed.command("Chk_ToggleGroupAllowOff");
    assert!(checked(&ed, a) && !checked(&ed, b));
    ed.undo();
    assert!(!checked(&ed, a) && !checked(&ed, b));
    ed.redo();
    ed.command("Btn_GroupPing_1");
    assert_eq!(ed.state.selected, Some(b));

    ed.select(group);
    ed.command("StandardCanvasPick_Menu_UiToggleGroup_1");
    assert!(crate::inspector_standard_controls::badges(&ed.app.world, a).contains(&("!Toggle", [0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF])));
    ed.select(a);
    let narrow = ed.form(a, 200.0);
    let repair = find_rect(&narrow, "Btn_ToggleAddGroupToTarget").unwrap();
    let clear = find_rect(&narrow, "Btn_ToggleClearGroup").unwrap();
    assert!(clear.y >= repair.y + repair.height && repair.x + repair.width <= 194.0);
    let wide = ed.form(a, 260.0);
    let repair = find_rect(&wide, "Btn_ToggleAddGroupToTarget").unwrap();
    let clear = find_rect(&wide, "Btn_ToggleClearGroup").unwrap();
    assert_eq!(repair.y, clear.y);
    assert!(repair.x + repair.width < clear.x);
    ed.command("Btn_ToggleAddGroupToTarget");
    assert_eq!(Slot::ToggleGroup.resolve(&ed.app.world, a), Ok(group));
    ed.undo();
    assert_eq!(Slot::ToggleGroup.resolve(&ed.app.world, a), Err(me_scene::CanvasBindingError::InvalidTarget));
    ed.command("Btn_ToggleClearGroup");
    assert_eq!(Slot::ToggleGroup.binding(&ed.app.world, a), Some(Binding::Unassigned));
}

#[test]
fn standard_inspector_dropdown_keeps_options_value_and_caption_in_one_transaction() {
    let mut ed = Editor::new();
    let owner = ed.create("Menu_CreateUiDropdown");
    let caption = Slot::DropdownCaptionText.resolve(&ed.app.world, owner).unwrap();
    let icon = Slot::DropdownCaptionImage.resolve(&ed.app.world, owner).unwrap();
    ed.command("StandardCanvasPick_Drop_DropdownValue_2");
    ed.field("Input_DropdownOptText_2", "第三项");
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "第三项");
    ed.undo();
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "Option C");
    ed.redo();
    let guid = me_base::AssetGuid::from_hash(b"standard-inspector-option-sprite");
    assert!(drop_sprite(&mut ed.state, &mut ed.app, "Pick_DropdownOptSprite_1", std::path::Path::new("icons/menu.png"),
        Some(me_asset::SpriteKey { guid, slice_id: 42 })));
    ed.command("Btn_DropdownOptDel_2");
    assert_eq!(ed.app.world.get::<UiDropdown>(owner).unwrap().value, 1);
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "Option B");
    assert_eq!(ed.app.world.get::<UiImage>(icon).unwrap().sprite_slice_id, 42);
    assert_eq!(ed.app.world.get::<UiImage>(icon).unwrap().sprite_guid, Some(guid));
    ed.undo();
    let dropdown = ed.app.world.get::<UiDropdown>(owner).unwrap();
    assert_eq!((dropdown.value, dropdown.options.len()), (2, 3));
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "第三项");
    assert_eq!(ed.app.world.get::<UiImage>(icon).unwrap().sprite_slice_id, 0);
    ed.redo();
    ed.command("Btn_DropdownOptUp_1");
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "Option A");
    ed.undo();
    ed.command("Chk_DropdownOptInteractable_0");
    ed.command("StandardCanvasPick_Drop_DropdownValue_0");
    assert_eq!(ed.app.world.get::<UiDropdown>(owner).unwrap().value, 1);
    ed.command("Btn_DropdownOptDel_1");
    ed.command("Btn_DropdownOptDel_0");
    let dropdown = ed.app.world.get::<UiDropdown>(owner).unwrap();
    assert_eq!((dropdown.value, dropdown.options.len()), (-1, 0));
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "Select...");
    let empty = ed.form(owner, 200.0);
    let value = empty.iter().find(|(_, node)| node.name == "Drop_DropdownValue").unwrap().1;
    assert!(matches!(value.kind, WidgetKind::Panel));
    ed.field("Input_DropdownPlaceholder", "请选择");
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "请选择");
    ed.undo();
    ed.undo();
    assert_eq!(ed.app.world.get::<UiDropdown>(owner).unwrap().value, 0);
    assert_eq!(ed.app.world.get::<UiText>(caption).unwrap().text, "Option A");
}

#[test]
fn standard_inspector_missing_parts_restore_and_narrow_geometry() {
    let mut ed = Editor::new();
    let slider = ed.create("Menu_CreateUiSlider");
    let fill = Slot::SliderFill.resolve(&ed.app.world, slider).unwrap();
    let fill_binding = Slot::SliderFill.binding(&ed.app.world, slider).unwrap();
    ed.remove(fill);
    let missing = Slot::SliderFill.resolve(&ed.app.world, slider);
    assert!(matches!(missing, Err(me_scene::CanvasBindingError::Missing(_))));
    let tree = ed.form(slider, 200.0);
    let text = tree.iter().find(|(_, n)| n.name == "Slot_SliderFill::PathText").unwrap().1;
    assert!(matches!(&text.kind, WidgetKind::Label { text, .. } if text.starts_with("Missing(#")));
    ed.undo();
    assert!(Slot::SliderFill.resolve(&ed.app.world, slider).is_ok());
    let restored = Slot::SliderFill.binding(&ed.app.world, slider).unwrap();
    assert!(matches!((fill_binding, restored), (Binding::Entity { stable_id: a, .. }, Binding::Entity { stable_id: b, .. }) if a == b));
    ed.redo();
    ed.command("Btn_SliderRebuildParts");
    assert!(Slot::SliderFill.resolve(&ed.app.world, slider).is_ok());
    ed.undo();
    assert_eq!(Slot::SliderFill.resolve(&ed.app.world, slider), missing);
    ed.redo();
    assert!(Slot::SliderFill.resolve(&ed.app.world, slider).is_ok());

    let dropdown = ed.create("Menu_CreateUiDropdown");
    let caption = Slot::DropdownCaptionText.resolve(&ed.app.world, dropdown).unwrap();
    ed.remove(caption);
    ed.command("Btn_DropdownCreateCaption");
    assert!(Slot::DropdownCaptionText.resolve(&ed.app.world, dropdown).is_ok());
    ed.undo();
    assert!(matches!(Slot::DropdownCaptionText.resolve(&ed.app.world, dropdown), Err(me_scene::CanvasBindingError::Missing(_))));
    ed.undo();
    assert!(Slot::DropdownCaptionText.resolve(&ed.app.world, dropdown).is_ok());
    ed.app.world.get_mut::<UiDropdown>(dropdown).unwrap().options.resize(10, DropdownOption::default());

    for (e, numbers) in [(slider, &["Input_SliderMin", "Input_SliderMax", "Input_SliderValue", "Input_SliderStep"][..]),
        (dropdown, &["Input_DropdownMaxVisible", "Input_DropdownItemHeight"][..])] {
        let tree = ed.form(e, 200.0);
        for id in numbers {
            let r = find_rect(&tree, id).unwrap();
            assert!(r.width >= 64.0 && r.x + r.width <= 194.0, "{id}: {r:?}");
            assert_eq!(hover_name(&tree, r.x + r.width * 0.5, r.y + r.height * 0.5), *id);
        }
        for &(slot, id, _, _) in &SLOTS {
            if slot.binding(&ed.app.world, e).is_none() { continue; }
            let r = find_rect(&tree, id).unwrap();
            assert!(r.width >= 120.0 && r.x + r.width <= 194.0, "{id}: {r:?}");
        }
    }
    let rail = ed.form(slider, 200.0);
    let track = rail.iter().find(|(_, n)| n.name == "Slider_SliderValue::Track").unwrap().1;
    assert_eq!((track.computed_rect.height, track.style.corner_radius, track.style.fill_color), (3.0, 1.5, crate::inspector_style::TRACK));
    let thumb = rail.iter().find(|(_, n)| n.name == "Slider_SliderValue::Thumb").unwrap().1;
    let fill = rail.iter().find(|(_, n)| n.name == "Slider_SliderValue::Fill").unwrap().1;
    assert_eq!((thumb.computed_rect.width, thumb.computed_rect.height, thumb.style.corner_radius), (12.0, 12.0, 6.0));
    assert_eq!(fill.style.fill_color, crate::theme_ext::pk::PINK);
    assert_eq!(track.style.gap, 0.0);
    assert!((fill.computed_rect.x + fill.computed_rect.width - thumb.computed_rect.x).abs() < 0.1);
    assert_eq!(hover_name(&rail, thumb.computed_rect.x + 6.0, thumb.computed_rect.y + 6.0), "Slider_SliderValue");
    let tree = ed.form(dropdown, 200.0);
    assert!(find_rect(&tree, "DropdownOptRow_7").is_some() && find_rect(&tree, "DropdownOptRow_8").is_none());
    let mut right = 0.0;
    for id in ["Btn_DropdownOptUp_1", "Btn_DropdownOptDown_1", "Btn_DropdownOptDel_1"] {
        let r = find_rect(&tree, id).unwrap();
        assert_eq!((r.width, r.height), (20.0, 22.0));
        assert!(r.x >= right && r.x + r.width <= 194.0, "{id}: {r:?}");
        assert_eq!(hover_name(&tree, r.x + 10.0, r.y + 11.0), id);
        right = r.x + r.width;
    }
    assert!(find_rect(&tree, "Pick_DropdownOptSprite_1").unwrap().y > find_rect(&tree, "Input_DropdownOptText_1").unwrap().y);
    ed.command("Btn_DropdownOptNext");
    let tree = ed.form(dropdown, 200.0);
    assert!(find_rect(&tree, "DropdownOptRow_7").is_none() && find_rect(&tree, "DropdownOptRow_8").is_some());
}

#[test]
fn dropdown_option_fields_and_actions_fit_across_inspector_widths() {
    let mut ed = Editor::new();
    let owner = ed.create("Menu_CreateUiDropdown");
    let count = me_scene::DROPDOWN_MAX_OPTIONS;
    let option = DropdownOption {
        text: "Long option caption with a distinct ending".into(),
        sprite_path: "assets/menu/a-long-option-sprite-name.png".into(),
        ..Default::default()
    };
    ed.app.world.get_mut::<UiDropdown>(owner).unwrap().options = vec![option; count];
    ed.app.world.get_mut::<UiDropdown>(owner).unwrap().options[1].sprite_path.clear();
    for index in [1, count - 2] {
        ed.state.standard_dropdown_page = Some((owner, index / options::PAGE_SIZE));
        for width in [200.0, 259.0, 260.0, 299.0, 300.0, 320.0, 380.0, 440.0] {
            let tree = ed.form(owner, width);
            let card = find_rect(&tree, &format!("DropdownOptRow_{index}")).unwrap();
            let label = find_rect(&tree, &format!("DropdownOptRow_{index}::Label")).unwrap();
            assert!(label.width >= crate::kit::measure(&format!("#{index}"), 10.0, me_ui::FontKind::Mono));
            let mut targets = Vec::<UiRect>::new();
            for (prefix, min_width) in [
                ("Chk_DropdownOptInteractable", 20.0), ("Input_DropdownOptText", 64.0),
                ("Btn_DropdownOptUp", 20.0), ("Btn_DropdownOptDown", 20.0), ("Btn_DropdownOptDel", 20.0),
                ("Pick_DropdownOptSprite", 64.0),
            ] {
                let id = format!("{prefix}_{index}");
                let r = find_rect(&tree, &id).unwrap();
                assert!(r.width >= min_width && r.height >= 20.0, "{id} at {width}px: {r:?}");
                assert!(card.contains(r.x + 0.1, r.y + 0.1) && card.contains(r.x + r.width - 0.1, r.y + r.height - 0.1));
                assert_eq!(hover_name(&tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
                for other in &targets {
                    assert!(r.x >= other.x + other.width || other.x >= r.x + r.width
                        || r.y >= other.y + other.height || other.y >= r.y + r.height, "{id} overlaps {other:?} at {width}px");
                }
                targets.push(r);
            }
            let text = find_rect(&tree, &format!("Input_DropdownOptText_{index}")).unwrap();
            let sprite = find_rect(&tree, &format!("Pick_DropdownOptSprite_{index}")).unwrap();
            if index == 1 {
                let caption = find_rect(&tree, "Pick_DropdownOptSprite_1::lbl").unwrap();
                assert!(caption.width >= crate::kit::measure("Sprite (Optional)", 12.0, me_ui::FontKind::Sans), "clipped at {width}px: {caption:?}");
            }
            if width <= 320.0 { assert!(sprite.y >= text.y + text.height); }
            else { assert_eq!(sprite.y + sprite.height * 0.5, text.y + text.height * 0.5); }
        }
    }
}

#[test]
fn standard_inspector_callbacks_colors_and_focus_capture_are_typed() {
    use me_scene::{BoolValueBinding as Bool, FloatValueBinding as Float, IntValueBinding as Int};
    let mut ed = Editor::new();
    let slider = ed.create("Menu_CreateUiSlider");
    ed.command("Drop_SliderOnChanged");
    let menu = crate::inspector_2d_actions::picker_entries(&ed.state, &ed.app);
    assert_eq!(menu.len(), 5);
    ed.state.close_menus();
    ed.command("StandardCanvasPick_Drop_SliderOnChanged_1");
    ed.field("Input_SliderTarget", "Counter");
    ed.field("Input_SliderPrefix", "Value ");
    ed.field("Input_SliderDecimals", "3");
    assert_eq!(ed.app.world.get::<UiSlider>(slider).unwrap().on_value_changed,
        Float::SyncText { target_name: "Counter".into(), prefix: "Value ".into(), decimals: 3 });
    ed.command("StandardCanvasPick_Drop_SliderOnChanged_4");
    ed.field("Input_SliderTarget", "Panel");
    assert_eq!(ed.app.world.get::<UiSlider>(slider).unwrap().on_value_changed, Float::SetCanvasGroupAlpha { target_name: "Panel".into() });
    let base = ed.app.world.get::<UiSlider>(slider).unwrap().focused_color;
    ed.command("Color_SliderFocused");
    crate::color_picker::begin_input_color_drag(&ed.app, &mut ed.state);
    crate::color_picker::apply_color(&mut ed.app, &mut ed.state, [1.0, 0.3, 0.2, 1.0]);
    let color = [0.5, 0.4, 0.3, 1.0];
    crate::color_picker::apply_color(&mut ed.app, &mut ed.state, color);
    assert!(crate::color_picker::finish_input_color_drag(&mut ed.app, &mut ed.state, true));
    assert_eq!(ed.app.world.get::<UiSlider>(slider).unwrap().focused_color, color);
    ed.undo();
    assert_eq!(ed.app.world.get::<UiSlider>(slider).unwrap().focused_color, base);
    assert!(crate::canvas_nav_actions::kind(&ed.app.world, slider).is_some());
    ed.command("Chk_SliderHeaderInteractable");
    assert_eq!(crate::canvas_nav_actions::activity(&ed.app, slider).unwrap().0, "Disabled");
    assert!(crate::inspector_standard_controls::badges(&ed.app.world, slider).contains(&("Slider", [0x1A2E44FF, 0x61AFEFFF, 0x79C0FFFF])));

    let toggle = ed.create("Menu_CreateUiToggle");
    ed.command("StandardCanvasPick_Drop_ToggleOnChanged_2");
    ed.field("Input_ToggleTarget", "Marker");
    ed.command("Chk_ToggleInvert");
    assert_eq!(ed.app.world.get::<UiToggle>(toggle).unwrap().on_value_changed,
        Bool::SetEntityActive { target_name: "Marker".into(), invert: true });
    for (id, expected) in [(4, Bool::SetCanvasGroupInteractable { target_name: "Panel".into(), invert: true }),
        (5, Bool::SetCanvasGroupBlocksRaycasts { target_name: "Panel".into(), invert: true })]
    {
        ed.command(&format!("StandardCanvasPick_Drop_ToggleOnChanged_{id}"));
        ed.field("Input_ToggleTarget", "Panel");
        ed.command("Chk_ToggleInvert");
        assert_eq!(ed.app.world.get::<UiToggle>(toggle).unwrap().on_value_changed, expected);
    }
    assert!(crate::inspector_standard_controls::badges(&ed.app.world, toggle).contains(&("Toggle", [0x193226FF, 0x3FB950FF, 0x7EE787FF])));

    let dropdown = ed.create("Menu_CreateUiDropdown");
    ed.command("StandardCanvasPick_Drop_DropdownOnChanged_1");
    ed.field("Input_DropdownTarget", "Selection");
    ed.command("Chk_DropdownSyncUseText");
    assert_eq!(ed.app.world.get::<UiDropdown>(dropdown).unwrap().on_value_changed,
        Int::SyncText { target_name: "Selection".into(), prefix: String::new(), use_option_text: true });
}
