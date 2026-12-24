use super::*;
use me_scene::{DROPDOWN_MAX_OPTIONS, DropdownOption, UiImage};

fn setup(width: f32) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let pair = [create(&mut p, Kind::Dropdown), create(&mut p, Kind::Dropdown)];
    select(&mut p, &pair);
    (p, pair)
}

#[test]
fn mixed_options_insert_before_private_rows_and_preserve_selected_tail_on_delete() {
    let (mut p, pair) = setup(200.0);
    let [a, b] = pair;
    let read = |p: &Probe| pair.map(|e| p.app.world.get::<UiDropdown>(e).unwrap().clone());
    p.app.world.get_mut::<UiDropdown>(a).unwrap().options.truncate(1);
    {
        let mut v = p.app.world.get_mut::<UiDropdown>(b).unwrap();
        v.options[0].text = "English".into();
        v.options[0].interactable = false;
        v.value = 1;
    }
    let start = p.history();
    let original = read(&p);
    let tree = p.tree();
    assert!(visible(&tree, "DropdownOptions::Shared") && visible(&tree, "Chk_DropdownOptInteractable_0::mixed"));
    assert!(!visible(&tree, "DropdownOptRow_1"));
    assert!(rect(&tree, "Pick_DropdownOptSprite_0").y > rect(&tree, "Input_DropdownOptText_0").y);
    p.command("Btn_DropdownOptDown_0");
    p.command("Btn_DropdownOptDel_1");
    p.click("Input_DropdownOptText_0");
    assert_eq!(p.state.numeric_draft, "—");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), start);
    p.click("Chk_DropdownOptInteractable_0");
    assert!(read(&p).iter().all(|v| v.options[0].interactable));
    p.click("Btn_DropdownAddOpt");
    let added = read(&p);
    assert_eq!([added[0].options.len(), added[1].options.len()], [2, 4]);
    assert_eq!(added[0].options[1], added[1].options[1]);
    assert_eq!(added[1].value, 2);
    assert_eq!(added[1].options[2..], original[1].options[1..]);
    p.click("Btn_DropdownOptDown_0");
    assert_eq!(read(&p)[1].options[1].text, "English");
    p.click("Btn_DropdownOptDel_1");
    assert_eq!(read(&p)[1].value, 1);
    assert_eq!(read(&p)[1].options[1..], original[1].options[1..]);
    assert_eq!(p.history().0, start.0 + 4);
    for _ in 0..4 { p.undo(); }
    assert_eq!(read(&p), original);
}

#[test]
fn shared_text_and_sprite_update_each_caption_or_none_and_undo_together() {
    let (mut p, pair) = setup(320.0);
    let captions = pair.map(|e| Slot::DropdownCaptionText.resolve(&p.app.world, e).unwrap());
    let icons = pair.map(|e| Slot::DropdownCaptionImage.resolve(&p.app.world, e).unwrap());
    let guid = me_base::AssetGuid::from_hash(b"multi-sprite");
    let pick = "Pick_DropdownOptSprite_0";
    let drop = |p: &mut Probe| assert!(crate::inspector_standard_control_actions::drop_sprite(&mut p.state, &mut p.app, pick,
        Path::new("Icons/Bar.png"), Some(me_asset::SpriteKey { guid, slice_id: 14 })));
    let check = |p: &Probe, slice| {
        for (i, e) in pair.iter().enumerate() {
            let option = &p.app.world.get::<UiDropdown>(*e).unwrap().options[0];
            let image = p.app.world.get::<UiImage>(icons[i]).unwrap();
            assert_eq!((option.sprite_slice_id, image.sprite_slice_id), (slice, slice));
            assert_eq!(option.sprite_guid, (slice != 0).then_some(guid));
        }
    };
    let start = p.history();
    p.state.locked_entities.insert(captions[0].to_bits());
    input(&mut p, "Input_DropdownOptText_0", "开始");
    p.state.locked_entities.insert(icons[1].to_bits());
    drop(&mut p);
    check(&p, 0);
    assert_eq!(p.history(), start);
    p.state.locked_entities.clear();
    input(&mut p, "Input_DropdownOptText_0", "开始");
    assert!(captions.iter().all(|&e| p.app.world.get::<UiText>(e).unwrap().text == "开始"));
    drop(&mut p);
    check(&p, 14);
    p.menu(pick, "CanvasPick_Pick_DropdownOptSprite_0_none");
    check(&p, 0);
    assert_eq!(p.history().0, start.0 + 3);
    p.undo();
    check(&p, 14);
    p.undo();
    check(&p, 0);
    p.undo();
    assert!(captions.iter().all(|&e| p.app.world.get::<UiText>(e).unwrap().text == "Option A"));
}

#[test]
fn shared_localization_and_picker_lifetime_follow_the_inspected_selection() {
    let (mut p, pair) = setup(320.0);
    assert_eq!(p.state.inspected_entities(), pair);
    let owner = p.state.active_inspected_entity().unwrap();
    assert_eq!(owner, pair[1]);
    p.app.world.get_mut::<UiDropdown>(pair[0]).unwrap().options[1].localization_key = "menu.a".into();
    let keys = |p: &Probe| pair.map(|e| p.app.world.get::<UiDropdown>(e).unwrap().options[1].localization_key.clone());
    let bind = |p: &mut Probe| crate::localization_actions::apply_dropdown(&mut p.state, &mut p.app, owner, 1, "menu.b".into());
    let start = p.history();
    p.click("Btn_DropdownOptLocClear_1");
    assert_eq!(keys(&p), ["", ""]);
    bind(&mut p);
    bind(&mut p);
    assert_eq!(keys(&p), ["menu.b", "menu.b"]);
    assert_eq!(p.history().0, start.0 + 2);
    p.undo();
    p.undo();
    assert_eq!(keys(&p), ["menu.a", ""]);
    p.click("Pick_DropdownOptLocKey_1");
    assert!(p.state.localization_authoring.picker.is_some());
    select(&mut p, &[owner]);
    assert!(p.state.localization_authoring.picker.is_none());
    assert!(!crate::localization_actions::insert_text(&mut p.state, "lost"));
    p.state.select_entity(None, &p.app);
    bind(&mut p);
    assert_eq!(keys(&p), ["menu.a", ""]);
    select(&mut p, &pair);
    p.state.locked_entities.insert(pair[0].to_bits());
    bind(&mut p);
    assert_eq!(keys(&p), ["menu.a", ""]);
}

#[test]
fn shared_pages_clamp_after_edits_and_block_at_the_longest_list_limit() {
    let (mut p, pair) = setup(200.0);
    for &e in &pair { p.app.world.get_mut::<UiDropdown>(e).unwrap().options.resize(8, DropdownOption::default()); }
    let start = p.history();
    p.click("Btn_DropdownAddOpt");
    assert!(visible(&p.tree(), "DropdownOptRow_8"));
    p.click("Btn_DropdownOptUp_8");
    assert!(visible(&p.tree(), "DropdownOptRow_7"));
    p.click("Btn_DropdownOptNext");
    p.click("Btn_DropdownOptDel_8");
    assert!(visible(&p.tree(), "DropdownOptRow_7"));
    assert_eq!(p.history().0, start.0 + 3);
    p.app.world.get_mut::<UiDropdown>(pair[0]).unwrap().options.resize(DROPDOWN_MAX_OPTIONS, DropdownOption::default());
    let tree = p.tree();
    assert!(matches!(node(&tree, "Btn_DropdownAddOpt").kind, WidgetKind::Panel));
    p.command("Btn_DropdownAddOpt");
    p.state.is_paused = true;
    assert!(!visible(&p.tree(), "DropdownOptRow_0"));
    p.command("Btn_DropdownOptDel_0");
    p.state.is_paused = false;
    p.app.world.entity_mut(pair[0]).remove::<UiDropdown>();
    p.command("Btn_DropdownOptDel_0");
    assert_eq!(p.history().0, start.0 + 3);
    assert_eq!(p.app.world.get::<UiDropdown>(pair[1]).unwrap().options.len(), 8);
}
