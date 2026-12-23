use super::*;
use crate::{inspector_standard_control_actions as controls, menu_engine::MenuEntry};
use me_scene::{BoolValueBinding as Bool, FloatValueBinding as Float, IntValueBinding as Int};

fn pair(kind: Kind, width: f32) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let pair = [create(&mut p, kind), create(&mut p, kind)];
    select(&mut p, &pair);
    (p, pair)
}

fn checked(p: &Probe, id: &str) -> Vec<usize> {
    controls::picker_entries(&p.state, &p.app, id).unwrap().iter().enumerate()
        .filter_map(|(i, entry)| matches!(entry, MenuEntry::Item { checked: true, .. }).then_some(i)).collect()
}

#[test]
fn slider_mixed_actions_keep_matching_parameters_and_validate_shared_text_and_decimals() {
    let (mut p, pair) = pair(Kind::Slider, 200.0);
    let read = |p: &Probe| pair.map(|e| p.app.world.get::<UiSlider>(e).unwrap().on_value_changed.clone());
    let id = "Drop_SliderOnChanged";
    let original = Float::SyncText { target_name: "Distance".into(), prefix: "m".into(), decimals: 4 };
    p.app.world.get_mut::<UiSlider>(pair[0]).unwrap().on_value_changed = original.clone();
    p.app.world.get_mut::<UiSlider>(pair[1]).unwrap().on_value_changed = Float::SetSpriteAlpha { target_name: "Icon".into() };
    let before = read(&p);
    let start = p.history();
    assert!(!visible(&p.tree(), "Input_SliderTarget"));
    assert!(checked(&p, id).is_empty());
    p.command("Input_SliderTarget");
    assert!(p.state.numeric_field.is_none());
    p.menu(id, "StandardCanvasPick_Drop_SliderOnChanged_1");
    assert_eq!(read(&p)[0], original);
    assert_eq!(checked(&p, id), [1]);
    p.menu(id, "StandardCanvasPick_Drop_SliderOnChanged_1");
    p.click("Input_SliderDecimals");
    assert_eq!(p.state.numeric_draft, "—");
    p.tap(KeyCode::Enter);
    input(&mut p, "Input_SliderDecimals", "1.5");
    assert!(visible(&p.tree(), "Input_SliderDecimalsError"));
    p.tap(KeyCode::Escape);
    assert_eq!(p.history().0, start.0 + 1);
    input(&mut p, "Input_SliderTarget", "计数器");
    input(&mut p, "Input_SliderPrefix", "当前 ");
    input(&mut p, "Input_SliderDecimals", "3");
    assert_eq!(read(&p), [0; 2].map(|_| Float::SyncText { target_name: "计数器".into(), prefix: "当前 ".into(), decimals: 3 }));
    assert_eq!(p.history().0, start.0 + 4);
    for _ in 0..4 { p.undo(); }
    assert_eq!(read(&p), before);
    p.redo();
    assert_eq!(read(&p)[0], original);
}

#[test]
fn toggle_events_handle_mixed_inversion_targets_and_locked_or_incompatible_actions() {
    let (mut p, pair) = pair(Kind::Toggle, 320.0);
    let read = |p: &Probe| pair.map(|e| p.app.world.get::<UiToggle>(e).unwrap().on_value_changed.clone());
    for (i, e) in pair.iter().enumerate() {
        p.app.world.get_mut::<UiToggle>(*e).unwrap().on_value_changed = Bool::SetCanvasGroupBlocksRaycasts { target_name: format!("Panel{i}"), invert: i == 1 };
    }
    let id = "Drop_ToggleOnChanged";
    let before = read(&p);
    let start = p.history();
    assert_eq!(checked(&p, id), [5]);
    assert!(visible(&p.tree(), "Chk_ToggleInvert::mixed"));
    p.click("Chk_ToggleInvert");
    assert_eq!(read(&p), [0, 1].map(|i| Bool::SetCanvasGroupBlocksRaycasts { target_name: format!("Panel{i}"), invert: true }));
    p.undo();
    assert_eq!(read(&p), before);
    p.state.locked_entities.insert(pair[0].to_bits());
    p.command("Chk_ToggleInvert");
    p.command("StandardCanvasPick_Drop_ToggleOnChanged_2");
    p.state.locked_entities.clear();
    assert_eq!(read(&p), before);
    p.app.world.get_mut::<UiToggle>(pair[0]).unwrap().on_value_changed = Bool::SetEntityActive { target_name: "Child".into(), invert: false };
    assert!(!visible(&p.tree(), "Chk_ToggleInvert"));
    p.command("Chk_ToggleInvert");
    assert_eq!(p.history().0, start.0);
    p.menu(id, "StandardCanvasPick_Drop_ToggleOnChanged_1");
    input(&mut p, "Input_ToggleTarget", "Status");
    input(&mut p, "Input_ToggleOnText", "启用");
    input(&mut p, "Input_ToggleOffText", "停用");
    assert_eq!(read(&p), [0; 2].map(|_| Bool::SyncText { target_name: "Status".into(), on_text: "启用".into(), off_text: "停用".into() }));
}

#[test]
fn dropdown_callbacks_undo_flags_cancel_function_drafts_and_reject_missing_members() {
    let (mut p, pair) = pair(Kind::Dropdown, 200.0);
    let id = "Drop_DropdownOnChanged";
    let action = "StandardCanvasPick_Drop_DropdownOnChanged_2";
    let read = |p: &Probe| pair.map(|e| p.app.world.get::<UiDropdown>(e).unwrap().on_value_changed.clone());
    for (i, e) in pair.iter().enumerate() {
        p.app.world.get_mut::<UiDropdown>(*e).unwrap().on_value_changed = Int::SyncText { target_name: "Label".into(), prefix: i.to_string(), use_option_text: i == 0 };
    }
    let before = read(&p);
    let start = p.history();
    assert!(visible(&p.tree(), "Chk_DropdownSyncUseText::mixed"));
    p.click("Chk_DropdownSyncUseText");
    assert!(read(&p).iter().all(|v| matches!(v, Int::SyncText { use_option_text: true, .. })));
    p.undo();
    assert_eq!(read(&p), before);
    p.menu(id, action);
    p.click("Input_DropdownScript");
    p.input.handle_ime_commit("Old", &mut p.state);
    select(&mut p, &[pair[1]]);
    assert!(p.state.numeric_field.is_none());
    select(&mut p, &pair);
    input(&mut p, "Input_DropdownScript", "difficultyChanged");
    assert_eq!(read(&p), [0; 2].map(|_| Int::ScriptCallback { fn_name: "difficultyChanged".into() }));
    assert_eq!(p.history().0, start.0 + 2);
    p.undo();
    p.undo();
    assert_eq!(read(&p), before);
    p.app.world.entity_mut(pair[0]).remove::<UiDropdown>();
    p.command(action);
    assert_eq!(p.history().0, start.0);
    assert_eq!(p.app.world.get::<UiDropdown>(pair[1]).unwrap().on_value_changed, before[1]);
}
