use super::*;
use crate::inspector_standard_control_actions::StandardColor;
use me_scene::SelectableTransition as Mode;

fn controls(kind: Kind, width: f32) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let pair = [create(&mut p, kind), create(&mut p, kind)];
    select(&mut p, &pair);
    (p, pair)
}

#[test]
fn every_selectable_state_swatch_changes_only_its_own_colors() {
    for kind in [Kind::Slider, Kind::Toggle, Kind::Dropdown] {
        let (mut p, pair) = controls(kind, 200.0);
        let read = |p: &Probe| StandardColor::for_kind(kind).map(|(c, _)| pair.map(|e| c.get(&p.app.world, e))).collect::<Vec<_>>();
        let original = read(&p);
        let start = p.history();
        for (i, (target, _)) in StandardColor::for_kind(kind).enumerate() {
            p.state.close_menus();
            p.click(target.trigger());
            p.click("ColorSwatch_2");
            let mut expected = original.clone();
            expected[i] = [crate::color_picker::SWATCHES[2]; 2];
            assert_eq!(read(&p), expected, "{target:?}");
            assert_eq!(p.history().0, start.0 + 1);
            p.undo();
            assert_eq!(read(&p), original);
        }
    }
}

#[test]
fn per_channel_preview_cancels_on_escape_lost_focus_locks_selection_or_target_change() {
    let (mut p, pair) = controls(Kind::Toggle, 320.0);
    let target = StandardColor::from_trigger("Color_TogglePressed").unwrap();
    let before = [[0.25, 0.6, 0.7, 0.4], [0.1, 0.6, 0.2, 1.0]];
    for (&e, value) in pair.iter().zip(before) { target.set(&mut p.app.world, e, value); }
    let colors = |p: &Probe| pair.map(|e| target.get(&p.app.world, e));
    let start = p.history();
    for reason in 0..5 {
        p.state.locked_entities.clear();
        p.state.close_menus();
        select(&mut p, &pair);
        p.click(target.trigger());
        let tree = p.tree();
        assert_eq!(text(&tree, "Slider_ColorR::v"), "—");
        assert_ne!(text(&tree, "Slider_ColorG::v"), "—");
        let drag = p.press("Slider_ColorR");
        p.drag(drag, 30.0);
        assert_ne!(colors(&p), before);
        match reason {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(pair[0].to_bits()); }
            3 => { select(&mut p, &[pair[1]]); p.drag(drag, -10.0); }
            _ => { p.state.color_target = Some(crate::state::ColorTarget::Canvas(crate::canvas_color::CanvasColor::Focus)); p.drag(drag, -10.0); }
        }
        p.release();
        assert_eq!(colors(&p), before, "cancel {reason}");
        assert_eq!(p.history(), start);
    }
    p.state.close_menus();
    p.click(target.trigger());
    let drag = p.press("Slider_ColorR");
    p.drag(drag, 30.0);
    p.release();
    let changed = colors(&p);
    assert_eq!(changed[0][0], changed[1][0]);
    for i in 0..2 { assert_eq!(changed[i][1..], before[i][1..]); }
    assert_eq!(p.history().0, start.0 + 1);
    p.undo();
    assert_eq!(colors(&p), before);
    p.redo();
    assert_eq!(colors(&p), changed);
}

fn sprite_project(p: &mut Probe) -> (Project, me_base::AssetGuid, std::path::PathBuf) {
    let project = p.project();
    let path = project.0.join("assets/State.png");
    image::RgbaImage::new(1, 1).save(&path).unwrap();
    let meta = me_asset::AssetMeta::for_path("assets/State.png", me_asset::ImporterKind::Sprite);
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    (project, meta.guid, path)
}

#[test]
fn toggle_sprite_swap_preserves_on_and_off_slots_and_rejects_mixed_mode_drops() {
    use crate::inspector_canvas_sprite_swap::slots;
    let (mut p, pair) = controls(Kind::Toggle, 320.0);
    let (_project, guid, path) = sprite_project(&mut p);
    let read = |p: &Probe| pair.map(|e| p.app.world.get::<UiToggle>(e).unwrap().clone());
    p.app.world.get_mut::<UiToggle>(pair[0]).unwrap().transition = Mode::SpriteSwap;
    p.app.world.get_mut::<UiToggle>(pair[1]).unwrap().is_on = true;
    let before = read(&p);
    let start = p.history();
    let tree = p.tree();
    assert!(!visible(&tree, "SwapToggleSlot0") && !visible(&tree, "Color_ToggleNormal"));
    crate::inspector_canvas_sprite_swap::drop_sprite(&mut p.state, &mut p.app, "SwapToggleSlot5", &path, 0);
    assert_eq!(p.history(), start);
    p.menu("SwapToggleMode", "CanvasPick_SwapToggleMode_1");
    for i in 0..10 {
        project_maps::drag_to_field(&mut p, &path, &format!("SwapToggleSlot{i}"));
        p.release();
    }
    assert_eq!(p.history().0, start.0 + 11);
    p.menu("SwapToggleSlot5", "CanvasPick_SwapToggleSlot5_none");
    for (v, old) in read(&p).iter().zip(&before) {
        assert_eq!(v.is_on, old.is_on);
        assert_eq!(v.transition, Mode::SpriteSwap);
        assert!(slots(&v.sprites).iter().all(|s| s.as_ref().unwrap().guid == Some(guid)));
        assert!(v.on_sprites.normal.is_none());
        assert!(slots(&v.on_sprites)[1..].iter().all(|s| s.as_ref().unwrap().guid == Some(guid)));
    }
    p.undo();
    let saved = read(&p);
    p.menu("SwapToggleMode", "CanvasPick_SwapToggleMode_0");
    assert!(visible(&p.tree(), "Color_TogglePressed"));
    p.undo();
    assert_eq!(read(&p), saved);
    for _ in 0..11 { p.undo(); }
    assert_eq!(read(&p), before);
}

#[test]
fn dropdown_project_drop_is_bound_to_selection_and_project_revision() {
    let (mut p, pair) = controls(Kind::Dropdown, 320.0);
    let (_project, guid, path) = sprite_project(&mut p);
    let drag = |p: &mut Probe| project_maps::drag_to_field(p, &path, "Pick_DropdownOptSprite_0");
    let icons = |p: &Probe| pair.map(|e| p.app.world.get::<UiDropdown>(e).unwrap().options[0].sprite_guid);
    let start = p.history();
    drag(&mut p);
    p.state.refresh_assets();
    p.release();
    drag(&mut p);
    select(&mut p, &[pair[1]]);
    p.release();
    select(&mut p, &pair);
    assert_eq!(icons(&p), [None; 2]);
    assert_eq!(p.history(), start);
    drag(&mut p);
    p.release();
    assert_eq!(icons(&p), [Some(guid); 2]);
    assert_eq!(p.history().0, start.0 + 1);
    p.undo();
    assert_eq!(icons(&p), [None; 2]);
}
