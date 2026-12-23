use super::*;
use crate::inspector_standard_control_actions::Kind;
use me_scene::{CanvasBindingSlot as Slot, RectTransform, UiDropdown, UiScrollbar, UiSlider, UiText, UiToggle, UiToggleGroup};

fn create(p: &mut Probe, kind: Kind) -> Entity {
    p.state.select_entity(None, &p.app);
    p.command(kind.create_id().unwrap());
    p.state.selected.unwrap()
}

fn copy(p: &mut Probe, kind: Kind, e: Entity) {
    p.state.select_entity(Some(e), &p.app);
    let menu = kind.header().3;
    p.menu(menu, &format!("StandardCanvasPick_{menu}_2"));
    assert!(matches!(p.state.copied_component, Some((CompKind::Standard(k), _)) if k == kind));
}

#[test]
fn standard_controls_add_missing_fold_edit_and_remove_as_one_selection() {
    for kind in Kind::ALL {
        let mut p = Probe::empty(200.0);
        let (a, b) = (p.entity, p.object("Other"));
        let (fold, check, _, menu) = kind.header();
        p.state.select_entity(Some(b), &p.app);
        p.command(kind.add_id());
        p.command(check);
        assert_eq!(kind.enabled(&p.app.world, b), Some(false));
        select(&mut p, &[a, b]);
        assert!(!visible(&p.tree(), fold));
        assert_eq!(p.search(kind.title()).as_deref(), Some(kind.add_id()), "{kind:?}");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (3, 0));
        assert_eq!(p.app.world.get::<RectTransform>(a).is_some(), kind != Kind::ToggleGroup);
        assert!(visible(&p.tree(), &format!("{check}::mixed")));
        p.click(fold);
        assert!(!visible(&p.tree(), check));
        p.click(fold);
        p.click(check);
        assert!([a, b].iter().all(|&e| kind.enabled(&p.app.world, e) == Some(true)));
        p.menu(menu, "CompCtx_Remove");
        assert!([a, b].iter().all(|&e| !kind.present(&p.app.world, e)));
        assert_eq!(p.history(), (5, 0));
        for _ in 0..3 { p.undo(); }
        assert!(!kind.present(&p.app.world, a) && p.app.world.get::<RectTransform>(a).is_none());
        assert_eq!(kind.enabled(&p.app.world, b), Some(false));
        p.redo();
        assert_eq!(kind.enabled(&p.app.world, a), Some(true));
    }
}

#[test]
fn standard_component_menu_follows_hierarchy_and_checks_every_member_before_adding() {
    let mut p = Probe::empty(320.0);
    let pinned = [p.entity, p.object("Pinned")];
    let pair = [p.object("A"), p.object("B")];
    select(&mut p, &pinned);
    p.command(Kind::Scrollbar.add_id());
    p.click("InspLockBtn");
    select(&mut p, &pair);
    for id in ["Menu_Component", "MenuSub_comp-ui", Kind::Slider.add_id()] {
        let tree = p.tree();
        p.click_point(&tree, center(rect(&tree, id)), id);
    }
    assert!(pair.into_iter().all(|e| Kind::Slider.present(&p.app.world, e)));
    assert!(pinned.into_iter().all(|e| !Kind::Slider.present(&p.app.world, e)));
    assert_eq!(p.history(), (2, 0));
    p.undo();
    p.click("InspLockBtn");
    p.app.world.entity_mut(pair[0]).insert(UiScrollbar::default());
    p.command(Kind::Slider.add_id());
    assert!(p.state.status_message.contains("Conflicts with Scrollbar"));
    p.app.world.entity_mut(pair[0]).remove::<UiScrollbar>();
    p.state.locked_entities.insert(pair[0].to_bits());
    p.command(Kind::Slider.add_id());
    p.state.locked_entities.clear();
    p.state.is_paused = true;
    p.command(Kind::ToggleGroup.add_id());
    assert!(pair.iter().all(|&e| !Kind::Slider.present(&p.app.world, e) && !Kind::ToggleGroup.present(&p.app.world, e)));
    assert_eq!(p.history(), (1, 1));
}

#[test]
fn standard_clipboard_keeps_local_controls_and_never_copies_a_source_child_to_new_objects() {
    let mut p = Probe::empty(320.0);
    let src = create(&mut p, Kind::Slider);
    let pair = [create(&mut p, Kind::Slider), create(&mut p, Kind::Slider)];
    let handles = pair.map(|e| Slot::SliderHandle.resolve(&p.app.world, e).unwrap());
    p.app.world.get_mut::<UiSlider>(src).unwrap().value = 0.75;
    copy(&mut p, Kind::Slider, src);
    let start = p.history().0;
    select(&mut p, &pair);
    p.menu("Menu_UiSlider", "CompCtx_Paste");
    for (e, handle) in pair.into_iter().zip(handles) {
        assert_eq!(p.app.world.get::<UiSlider>(e).unwrap().value, 0.75);
        assert_eq!(Slot::SliderHandle.resolve(&p.app.world, e), Ok(handle));
    }
    p.menu("Menu_UiSlider", "CompCtx_Reset");
    assert_eq!(p.history().0, start + 2);
    for (e, handle) in pair.into_iter().zip(handles) {
        assert_eq!(p.app.world.get::<UiSlider>(e).unwrap().value, 0.0);
        assert_eq!(Slot::SliderHandle.resolve(&p.app.world, e), Ok(handle));
    }
    let other = [p.entity, p.object("Empty")];
    select(&mut p, &other);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    for e in other {
        let slider = p.app.world.get::<UiSlider>(e).unwrap();
        assert_eq!(slider.value, 0.75);
        assert!(slider.handle_rect.resolve(&p.app.world).is_none() && slider.fill_rect.resolve(&p.app.world).is_none());
    }
    p.undo();
    assert!(other.iter().all(|&e| !Kind::Slider.present(&p.app.world, e)));
}

#[test]
fn dropdown_paste_updates_only_own_captions_and_rejects_a_locked_child() {
    let mut p = Probe::empty(320.0);
    let src = create(&mut p, Kind::Dropdown);
    let pair = [create(&mut p, Kind::Dropdown), create(&mut p, Kind::Dropdown)];
    let captions = pair.map(|e| Slot::DropdownCaptionText.resolve(&p.app.world, e).unwrap());
    p.app.world.get_mut::<UiDropdown>(src).unwrap().value = 1;
    copy(&mut p, Kind::Dropdown, src);
    select(&mut p, &pair);
    p.app.world.get_mut::<UiText>(captions[0]).unwrap().text = "Custom".into();
    p.click("Chk_DropdownHeaderInteractable");
    assert_eq!(p.app.world.get::<UiText>(captions[0]).unwrap().text, "Custom");
    p.undo();
    p.app.world.get_mut::<UiText>(captions[0]).unwrap().text = "Option A".into();
    let start = p.history();
    let captions_are = |p: &Probe, text: &str| captions.iter().all(|&e| p.app.world.get::<UiText>(e).unwrap().text == text);
    p.state.locked_entities.insert(captions[0].to_bits());
    p.menu("Menu_UiDropdown", "CompCtx_Paste");
    assert!(captions_are(&p, "Option A"));
    assert_eq!(p.history(), start);
    p.state.locked_entities.clear();
    p.menu("Menu_UiDropdown", "CompCtx_Paste");
    assert!(captions_are(&p, "Option B"));
    assert_eq!(p.history().0, start.0 + 1);
    p.undo();
    assert!(captions_are(&p, "Option A"));
    p.redo();
    assert!(captions_are(&p, "Option B"));
}

#[test]
fn toggle_removal_reassigns_one_required_winner_and_undo_restores_the_whole_group() {
    let mut p = Probe::empty(320.0);
    let group = create(&mut p, Kind::Toggle);
    p.app.world.entity_mut(group).insert(UiToggleGroup::default());
    let mut members = Vec::new();
    for _ in 0..3 {
        p.state.select_entity(Some(group), &p.app);
        p.command("Menu_CreateUiToggle");
        members.push(p.state.selected.unwrap());
        p.command(&format!("StandardCanvasPick_Slot_ToggleGroup_{}", group.to_bits()));
    }
    let checked = |p: &Probe, i: usize| p.app.world.get::<UiToggle>(members[i]).map(|t| t.is_on);
    assert_eq!([0, 1, 2].map(|i| checked(&p, i)), [Some(true), Some(false), Some(false)]);
    let start = p.history();
    select(&mut p, &members[..2]);
    p.state.locked_entities.insert(members[2].to_bits());
    p.menu("Menu_UiToggle", "CompCtx_Remove");
    assert_eq!(p.history(), start);
    p.state.locked_entities.clear();
    p.menu("Menu_UiToggle", "CompCtx_Remove");
    assert_eq!([0, 1, 2].map(|i| checked(&p, i)), [None, None, Some(true)]);
    p.undo();
    assert_eq!([0, 1, 2].map(|i| checked(&p, i)), [Some(true), Some(false), Some(false)]);
}
