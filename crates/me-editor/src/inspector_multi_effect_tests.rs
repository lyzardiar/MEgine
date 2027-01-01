use super::*;
use me_ecs::ParentEntity;
use me_scene::{RectTransform, UiCanvas, UiImage, UiOutline, UiShadow, UiText};

const SHADOW: &str = "CompMenu_UiShadow";
const OUTLINE: &str = "CompMenu_UiOutline";
const TINT: &str = "OpenColor_UiShadow";

fn setup(width: f32) -> (Probe, [Entity; 2]) {
    let mut p = Probe::empty(width);
    let canvas = p.object("Canvas");
    p.app.world.entity_mut(canvas).insert((UiCanvas::default(), crate::canvas_ops::stretch_rect()));
    let pair = [p.entity, p.object("Other")];
    for (e, x) in pair.into_iter().zip([-7.0, 31.0]) {
        let enabled = x < 0.0;
        let color = if enabled { [0.1, 0.2, 0.3, 0.4] } else { [0.9, 0.2, 0.6, 0.8] };
        p.app.world.entity_mut(e).insert((ParentEntity(canvas), RectTransform::default(), UiShadow { enabled, color, offset: [x, -x], ..Default::default() },
            UiOutline { enabled, color, width: if enabled { 1.0 } else { 15.0 } }));
    }
    p.app.world.entity_mut(pair[0]).insert(UiImage::default());
    p.app.world.entity_mut(pair[1]).insert(UiText::default());
    select(&mut p, &pair);
    (p, pair)
}

fn shadows(p: &Probe, pair: [Entity; 2]) -> [UiShadow; 2] { pair.map(|e| *p.app.world.get::<UiShadow>(e).unwrap()) }
fn outlines(p: &Probe, pair: [Entity; 2]) -> [UiOutline; 2] { pair.map(|e| *p.app.world.get::<UiOutline>(e).unwrap()) }

#[test]
fn mixed_effects_edit_each_axis_and_restore_each_preview() {
    for width in [200.0, 320.0, 440.0] {
        let (mut p, pair) = setup(width);
        let original = shadows(&p, pair);
        let outline = outlines(&p, pair);
        assert_eq!(text(&p.tree(), "CgeOffsetX::Value"), "—");
        assert!(visible(&p.tree(), "UiShadowEnabled::mixed"));
        p.click("UiShadowEnabled");
        assert_eq!(shadows(&p, pair), original.map(|s| UiShadow { enabled: true, ..s }));
        p.click("CgeOffsetX");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        let before = shadows(&p, pair);
        let start = p.press("CgeOffsetX");
        p.drag(start, 60.0);
        assert_eq!(shadows(&p, pair), before);
        let restore = crate::inspector_graphic_effects::apply_preview(&p.state, &mut p.app.world).unwrap();
        let preview = shadows(&p, pair);
        assert_eq!(preview.map(|s| s.offset), [[-1.0, 7.0], [32.0, -31.0]]);
        restore.restore(&mut p.app.world);
        assert_eq!(shadows(&p, pair), before);
        p.release();
        assert_eq!(shadows(&p, pair), preview);
        enter(&mut p, "CgeOffsetY", "3.125");
        assert_eq!(shadows(&p, pair).map(|s| s.offset), [[-1.0, 3.125], [32.0, 3.125]]);
        enter(&mut p, "CgeWidth", "17");
        assert_eq!(outlines(&p, pair), outline);
        p.tap(KeyCode::Escape);
        let start = p.press("CgeWidth");
        p.drag(start, 30.0);
        p.release();
        assert_eq!(outlines(&p, pair).map(|o| o.width), [4.0, 16.0]);
        assert_eq!(p.history(), (4, 0));
        for _ in 0..4 { p.undo(); }
        assert_eq!(shadows(&p, pair), original);
        assert_eq!(outlines(&p, pair), outline);
    }
}

#[test]
fn shared_effect_color_tracks_individual_channels_until_apply() {
    let (mut p, pair) = setup(320.0);
    let original = shadows(&p, pair);
    p.click(TINT);
    assert_eq!(text(&p.tree(), "CgeColorChannel2::Value"), "—");
    p.click("CgeColorChannel2");
    p.replace_number("0.125");
    p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
    p.click("CgeColorApply");
    assert_eq!(p.history(), (0, 0));
    p.click(TINT);
    let start = p.press("Slider_ColorR");
    p.drag(start, 20.0);
    p.release();
    let red = crate::color_picker::current_color(&p.app, &p.state)[0];
    assert_ne!(text(&p.tree(), "CgeColorChannel0::Value"), "—");
    assert_eq!(text(&p.tree(), "CgeColorChannel3::Value"), "—");
    enter(&mut p, "CgeColorChannel2", "0.125");
    assert_eq!(shadows(&p, pair), original);
    p.click("CgeColorApply");
    let expected = original.map(|mut s| { s.color[0] = red; s.color[2] = 0.125; s });
    assert_eq!(shadows(&p, pair), expected);
    assert_eq!(p.history(), (1, 0));
    p.click(TINT);
    p.click("ColorSwatch_2");
    p.click("CgeColorCancel");
    assert_eq!(shadows(&p, pair), expected);
    p.undo();
    assert_eq!(shadows(&p, pair), original);
    p.redo();
    p.save_reload("Other");
    assert_eq!(p.app.world.get::<UiShadow>(p.state.selected.unwrap()), Some(&expected[1]));
}

#[test]
fn shared_effect_drag_and_color_cancel_on_stale_selection_lock_or_pause() {
    let (mut p, pair) = setup(320.0);
    let third = p.object("Replacement");
    let original = shadows(&p, pair);
    for abort in 0..6 {
        select(&mut p, &pair);
        let start = p.press("CgeOffsetX");
        p.drag(start, 20.0);
        match abort {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(pair[0].to_bits()); }
            3 => select(&mut p, &[third, pair[1]]),
            4 => p.state.is_paused = true,
            _ => p.app.world.get_mut::<UiShadow>(pair[0]).unwrap().color[2] = 1.0,
        }
        p.release();
        if abort == 5 {
            assert_eq!(shadows(&p, pair)[0].color[2], 1.0);
            p.app.world.entity_mut(pair[0]).insert(original[0]);
        }
        assert_eq!(shadows(&p, pair), original);
        assert_eq!(p.history(), (0, 0));
        p.state.locked_entities.clear();
        p.state.is_paused = false;
    }
    p.click(TINT);
    p.click("ColorSwatch_2");
    p.state.locked_entities.insert(pair[0].to_bits());
    p.command("CgeColorApply");
    assert_eq!(shadows(&p, pair), original);
    assert_eq!(p.history(), (0, 0));
}

#[test]
fn component_menu_requires_valid_hosts_and_keeps_shadow_and_outline_independent() {
    let (mut p, pair) = setup(440.0);
    let [a, b] = pair;
    let original = shadows(&p, pair);
    let outline = outlines(&p, pair);
    select(&mut p, &[a]);
    p.menu(SHADOW, "CompCtx_Copy");
    select(&mut p, &pair);
    p.menu(SHADOW, "CompCtx_Paste");
    assert_eq!(shadows(&p, pair), [original[0]; 2]);
    p.menu(SHADOW, "CompCtx_Reset");
    assert_eq!(shadows(&p, pair), [UiShadow::default(); 2]);
    p.menu(SHADOW, "CompCtx_Remove");
    assert_eq!(outlines(&p, pair), outline);
    p.app.world.entity_mut(b).insert(UiImage::default());
    p.command("Add2D_Shadow");
    p.command("CompCtx_PasteNew");
    assert_eq!(p.history(), (3, 0));
    assert!(pair.iter().all(|&e| p.app.world.get::<UiShadow>(e).is_none()));
    p.app.world.entity_mut(b).remove::<UiImage>();
    p.app.world.entity_mut(a).insert(original[1]);
    p.menu(OUTLINE, "CompCtx_PasteNew");
    assert_eq!(shadows(&p, pair), [original[1], original[0]]);
    p.undo();
    assert!(p.app.world.get::<UiShadow>(b).is_none());
    assert_eq!(p.search("shadow").as_deref(), Some("Add2D_Shadow"));
    p.tap(KeyCode::Enter);
    assert_eq!(shadows(&p, pair), [original[1], UiShadow::default()]);
    assert_eq!(outlines(&p, pair), outline);
}
