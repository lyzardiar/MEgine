use super::*;
use crate::inspector_2d::inspector_ui_mask_actions::{ADD, FOLD, MENU};
use me_scene::{RectTransform, UiImage, UiMask};

const CUTOFF: &str = "Slider_MultiMaskCutoff_Val";
const OTHER: UiMask = UiMask { enabled: false, show_mask_graphic: false, alpha_cutoff: 0.75 };

fn mask(p: &Probe, e: Entity) -> UiMask { *p.app.world.get::<UiMask>(e).unwrap() }

#[test]
fn mask_add_only_missing_and_edit_mixed_flags_across_widths() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let [a, b] = [p.entity, p.object("Second")];
        p.app.world.entity_mut(b).insert((RectTransform::default(), OTHER));
        select(&mut p, &[a, b]);
        assert!(!visible(&p.tree(), FOLD));
        assert_eq!(p.search("mask").as_deref(), Some(ADD));
        p.tap(KeyCode::Enter);
        p.command(ADD);
        assert_eq!(p.history(), (1, 0));
        assert!(p.app.world.get::<RectTransform>(a).is_some() && p.app.world.get::<UiImage>(a).is_none());
        assert_eq!(mask(&p, b), OTHER);
        p.click(FOLD);
        assert!(!visible(&p.tree(), CUTOFF));
        p.click("Chk_UiMaskEnabled");
        p.click(FOLD);
        assert!(visible(&p.tree(), "Chk_UiMaskShowGraphic::mixed"));
        p.click("Chk_UiMaskShowGraphic");
        assert_eq!(mask(&p, b), UiMask { alpha_cutoff: 0.75, ..Default::default() });
        p.command("Btn_UiMaskAddUiImage");
        assert!(p.app.world.get::<UiImage>(b).is_none());
        p.menu(MENU, "CompCtx_Remove");
        assert!([a, b].iter().all(|&e| p.app.world.get::<UiMask>(e).is_none()));
        for _ in 0..4 { p.undo(); }
        assert!(p.app.world.get::<RectTransform>(a).is_none() && p.app.world.get::<UiMask>(a).is_none());
        assert_eq!(mask(&p, b), OTHER);
    }
}

#[test]
fn cutoff_rejects_invalid_values_and_restores_all_preview_targets() {
    let mut p = Probe::empty(200.0);
    let pair = [p.entity, p.object("Second")];
    let other = p.object("Other");
    let original = [UiMask::default(), OTHER];
    for (e, mask) in pair.into_iter().zip(original) { p.app.world.entity_mut(e).insert((RectTransform::default(), mask)); }
    for cancel in 0..5 {
        p.state.locked_entities.clear();
        select(&mut p, &pair);
        let start = p.press("Slider_MultiMaskCutoff");
        p.drag(start, 900.0);
        assert_eq!(pair.map(|e| mask(&p, e).alpha_cutoff), [1.0; 2]);
        match cancel {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(pair[0].to_bits()); }
            3 => select(&mut p, &[other, pair[1]]),
            _ => {}
        }
        p.release();
        if cancel == 4 { assert_eq!(p.history(), (1, 0)); p.undo(); }
        else { assert_eq!(p.history(), (0, 0)); }
        assert_eq!(pair.map(|e| mask(&p, e)), original);
    }
    p.click("InspLockBtn");
    select(&mut p, &[other]);
    p.click(CUTOFF);
    assert_eq!(p.state.numeric_draft, "—");
    p.tap(KeyCode::Enter);
    enter(&mut p, CUTOFF, "1.1");
    assert_eq!(pair.map(|e| mask(&p, e)), original);
    p.tap(KeyCode::Escape);
    enter(&mut p, CUTOFF, "0.375");
    assert_eq!(pair.map(|e| mask(&p, e)), original.map(|m| UiMask { alpha_cutoff: 0.375, ..m }));
    assert_eq!(p.history(), (1, 0));
    assert!(p.app.world.get::<UiMask>(other).is_none());
    p.click("InspLockBtn");
    p.save_reload("Second");
    assert_eq!(mask(&p, p.state.selected.unwrap()), UiMask { alpha_cutoff: 0.375, ..OTHER });
}

#[test]
fn mask_clipboard_and_read_only_guards_apply_to_whole_selection() {
    let mut p = Probe::empty(320.0);
    let [a, b, c] = [p.entity, p.object("B"), p.object("C")];
    p.app.world.entity_mut(a).insert((RectTransform::default(), OTHER));
    p.menu(MENU, "CompCtx_Copy");
    select(&mut p, &[b, c]);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    assert_eq!([b, c].map(|e| mask(&p, e)), [OTHER; 2]);
    p.menu(MENU, "CompCtx_Reset");
    assert_eq!([b, c].map(|e| mask(&p, e)), [UiMask::default(); 2]);
    p.menu(MENU, "CompCtx_Paste");
    p.state.locked_entities.insert(b.to_bits());
    p.command("Chk_UiMaskEnabled");
    p.command("Remove2D_UiMask");
    p.state.locked_entities.clear();
    p.state.is_paused = true;
    p.command("Reset2D_UiMask");
    assert_eq!([b, c].map(|e| mask(&p, e)), [OTHER; 2]);
    assert_eq!(p.history(), (3, 0));
}
