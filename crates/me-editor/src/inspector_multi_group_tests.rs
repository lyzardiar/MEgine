use super::*;
use me_scene::{CanvasGroup, RectTransform};
use crate::inspector_canvas_group_actions::{ADD, CHECKS, FOLD, MENU};

fn group(p: &Probe, e: Entity) -> CanvasGroup { *p.app.world.get::<CanvasGroup>(e).unwrap() }

#[test]
fn add_missing_group_and_edit_mixed_flags_without_replacing_existing_settings() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Second"));
        let existing = CanvasGroup { alpha: 0.25, interactable: false, blocks_raycasts: false, ignore_parent_groups: true };
        p.app.world.entity_mut(b).insert((RectTransform::default(), existing));
        select(&mut p, &[a, b]);
        assert!(!visible(&p.tree(), FOLD));
        assert_eq!(p.search("canvas group").as_deref(), Some(ADD));
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert!(p.app.world.get::<RectTransform>(a).is_some());
        assert_eq!(group(&p, b), existing);
        p.click(FOLD);
        assert!(!visible(&p.tree(), CHECKS[0]));
        p.click(FOLD);
        for id in CHECKS {
            assert!(visible(&p.tree(), &format!("{id}::mixed")));
            p.click(id);
        }
        assert_eq!(p.history(), (4, 0));
        for (e, alpha) in [(a, 1.0), (b, 0.25)] {
            assert_eq!(group(&p, e), CanvasGroup { alpha, ignore_parent_groups: true, ..Default::default() });
        }
        p.menu(MENU, "CompCtx_Remove");
        assert!([a, b].iter().all(|&e| p.app.world.get::<CanvasGroup>(e).is_none()));
        for _ in 0..5 { p.undo(); }
        assert!(p.app.world.get::<RectTransform>(a).is_none() && p.app.world.get::<CanvasGroup>(a).is_none());
        assert_eq!(group(&p, b), existing);
        p.redo();
        assert_eq!(group(&p, a), CanvasGroup::default());
    }
}

#[test]
fn group_preview_restores_each_target_and_typed_alpha_round_trips() {
    let mut p = Probe::empty(200.0);
    let pair = [p.entity, p.object("Second")];
    let other = p.object("Other");
    for (e, alpha) in pair.into_iter().zip([0.25, 1.0]) {
        p.app.world.entity_mut(e).insert((RectTransform::default(), CanvasGroup { alpha, interactable: e == pair[0], ..Default::default() }));
    }
    let values = |p: &Probe| pair.map(|e| group(p, e).alpha);
    for cancel in 0..5 {
        p.state.locked_entities.clear();
        select(&mut p, &pair);
        let start = p.press("Slider_MultiGroupAlpha");
        p.drag(start, -900.0);
        assert_eq!(values(&p), [0.0; 2]);
        assert_eq!(p.history(), (0, 0));
        match cancel {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(pair[0].to_bits()); }
            3 => select(&mut p, &[other, pair[1]]),
            _ => {}
        }
        p.release();
        if cancel == 4 {
            assert_eq!(p.history(), (1, 0));
            p.undo();
        } else { assert_eq!(p.history(), (0, 0)); }
        assert_eq!(values(&p), [0.25, 1.0]);
    }
    p.click("InspLockBtn");
    select(&mut p, &[other]);
    for value in ["3", "0.375", "0.375"] { enter(&mut p, "Slider_MultiGroupAlpha_Val", value); }
    assert_eq!(values(&p), [0.375; 2]);
    assert_eq!(p.history(), (2, 0));
    assert!(p.app.world.get::<CanvasGroup>(other).is_none());
    p.undo();
    assert_eq!(values(&p), [1.0; 2]);
    p.redo();
    p.click("InspLockBtn");
    p.save_reload("Second");
    for name in ["Edit Target", "Second"] {
        p.state.select_by_name(&mut p.app, name);
        let g = group(&p, p.state.selected.unwrap());
        assert_eq!((g.alpha, g.interactable), (0.375, name == "Edit Target"));
    }
}

#[test]
fn group_clipboard_reset_and_play_locks_are_atomic() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("B"), p.object("C"));
    let source = CanvasGroup { alpha: 0.125, blocks_raycasts: false, ..Default::default() };
    p.app.world.entity_mut(a).insert((RectTransform::default(), source));
    p.menu(MENU, "CompCtx_Copy");
    select(&mut p, &[b, c]);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    assert_eq!([b, c].map(|e| group(&p, e)), [source; 2]);
    p.menu(MENU, "CompCtx_Reset");
    assert_eq!([b, c].map(|e| group(&p, e)), [CanvasGroup::default(); 2]);
    p.menu(MENU, "CompCtx_Paste");
    p.state.locked_entities.insert(b.to_bits());
    p.command(CHECKS[0]);
    p.command("Remove2D_CanvasGroup");
    p.state.locked_entities.clear();
    p.state.is_paused = true;
    p.command("Reset2D_CanvasGroup");
    assert!(!visible(&p.tree(), "Slider_MultiGroupAlpha"));
    assert_eq!([b, c].map(|e| group(&p, e)), [source; 2]);
    assert_eq!(p.history(), (3, 0));
}
