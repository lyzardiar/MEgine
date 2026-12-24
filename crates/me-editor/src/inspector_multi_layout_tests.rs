use super::*;
use me_scene::{GridConstraint as Constraint, GridLayout, GridStartAxis, GridStartCorner, LayoutAlignment, LayoutGroupKind as Layout, LinearLayout, RectTransform, UiCanvas, UiLayoutElement as Element, UiLayoutGroup as Group};

fn pair(p: &mut Probe) -> [Entity; 2] {
    let pair = [p.entity, p.object("Other")];
    for (e, w) in pair.into_iter().zip([70.0, 130.0]) {
        p.app.world.entity_mut(e).insert(RectTransform { size_delta: [w, 60.0], ..Default::default() });
    }
    select(p, &pair);
    pair
}

#[test]
fn element_fill_missing_keeps_per_object_fallback_and_undo() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let [a, b] = pair(&mut p);
        let original = Element { preferred_width: Some(84.0), min_height: Some(17.0), ..Default::default() };
        p.app.world.entity_mut(a).insert(original);
        assert!(!visible(&p.tree(), "Fold_LayoutElement"));
        assert_eq!(p.search("Layout Element").as_deref(), Some("Add2D_LayoutElement"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert!(visible(&p.tree(), "LayoutElemPrefWToggle::mixed"));
        p.click("Fold_LayoutElement");
        assert!(!visible(&p.tree(), "LayoutElemPrefWToggle"));
        p.click("Fold_LayoutElement");
        p.click("LayoutElemPrefWToggle");
        let second = Element { preferred_width: Some(130.0), ..Default::default() };
        assert_eq!(p.app.world.get::<Element>(a), Some(&original));
        assert_eq!(p.app.world.get::<Element>(b), Some(&second));
        assert_eq!(text(&p.tree(), "CanvasEdit_LayoutPrefW::value"), "—");
        p.click("CanvasEdit_LayoutPrefW");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (2, 0));
        enter(&mut p, "CanvasEdit_LayoutPrefW", "96.5");
        assert_eq!(p.app.world.get::<Element>(a), Some(&Element { preferred_width: Some(96.5), ..original }));
        assert_eq!(p.app.world.get::<Element>(b), Some(&Element { preferred_width: Some(96.5), ..second }));
        p.menu("CompMenu_LayoutElement", "CompCtx_Remove");
        assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e).is_none()));
        assert_eq!(p.history(), (4, 0));
        p.undo();
        p.undo();
        assert_eq!(p.app.world.get::<Element>(a), Some(&original));
        assert_eq!(p.app.world.get::<Element>(b), Some(&second));
        p.redo();
        assert_eq!(p.app.world.get::<Element>(b).unwrap().preferred_width, Some(96.5));
    }
}

#[test]
fn element_overrides_require_valid_targets_and_recheck_selection_on_submit() {
    let mut p = Probe::empty(320.0);
    let [a, b] = pair(&mut p);
    let c = p.object("No Rect");
    select(&mut p, &[b, c]);
    p.command("Add2D_LayoutElement");
    p.app.world.entity_mut(c).insert((RectTransform::default(), UiCanvas::default()));
    p.command("Add2D_LayoutElement");
    assert_eq!(p.history(), (0, 0));
    select(&mut p, &[a, b]);
    p.command("Add2D_LayoutElement");
    p.click("LayoutElemPrefWToggle");
    p.click("CanvasEdit_LayoutPrefW");
    p.replace_number("120");
    select(&mut p, &[c, b]);
    p.tap(KeyCode::Enter);
    select(&mut p, &[a, b]);
    p.click("CanvasEdit_LayoutPrefW");
    p.replace_number("120");
    p.state.locked_entities.insert(a.to_bits());
    p.tap(KeyCode::Enter);
    p.command("LayoutElemIgnoreToggle");
    assert!(matches!(node(&p.tree(), "CanvasEdit_LayoutPrefW").kind, WidgetKind::Panel));
    p.state.locked_entities.clear();
    p.state.is_playing = true;
    p.command("LayoutElemMinHToggle");
    p.state.is_playing = false;
    assert_eq!(p.history(), (2, 0));
    assert_eq!([a, b].map(|e| p.app.world.get::<Element>(e).unwrap().preferred_width), [Some(70.0), Some(130.0)]);
    enter(&mut p, "CanvasEdit_LayoutPrefW", "NaN");
    assert_eq!(p.state.numeric_field.as_deref(), Some("LayoutPrefW"));
    p.replace_number("-8");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), (3, 0));
    assert!(visible(&p.tree(), "LayoutClampHint"));
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e).unwrap().preferred_width == Some(0.0)));
}

#[test]
fn element_clipboard_ignore_and_override_switches_are_atomic() {
    let mut p = Probe::empty(200.0);
    let [a, b] = pair(&mut p);
    let original = Element { ignore_layout: true, flexible_height: Some(2.0), ..Default::default() };
    p.app.world.entity_mut(a).insert(original);
    p.app.world.entity_mut(b).insert(Element::default());
    select(&mut p, &[a]);
    p.menu("CompMenu_LayoutElement", "CompCtx_Copy");
    select(&mut p, &[a, b]);
    assert!(visible(&p.tree(), "LayoutElemIgnoreToggle::mixed"));
    assert!(!visible(&p.tree(), "CanvasEdit_LayoutFlexH"));
    p.command("LayoutElemFlexHToggle");
    assert_eq!(p.history(), (0, 0));
    p.click("LayoutElemIgnoreToggle");
    p.click("LayoutElemIgnoreToggle");
    p.click("LayoutElemFlexHToggle");
    p.click("LayoutElemFlexHToggle");
    assert_eq!(p.history(), (4, 0));
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e) == Some(&Element::default())));
    p.menu("CompMenu_LayoutElement", "CompCtx_Paste");
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e) == Some(&original)));
    p.menu("CompMenu_LayoutElement", "CompCtx_Reset");
    assert_eq!(p.history(), (6, 0));
    p.undo();
    assert!([a, b].into_iter().all(|e| p.app.world.get::<Element>(e) == Some(&original)));
}

fn groups(p: &Probe, pair: [Entity; 2]) -> [Group; 2] { pair.map(|e| *p.app.world.get::<Group>(e).unwrap()) }

fn pick(p: &mut Probe, id: &str, index: usize) {
    p.click(id);
    p.click(&format!("CanvasPick_{id}_{index}"));
}

#[test]
fn group_shared_linear_axes_and_kind_drafts_preserve_each_objects_values() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let pair = pair(&mut p);
        let original = Group { kind: Layout::Vertical(LinearLayout { spacing: 13.0, child_control_width: false, ..Default::default() }), ..Default::default() };
        p.app.world.entity_mut(pair[0]).insert(original);
        assert_eq!(p.search("Horizontal Layout Group").as_deref(), Some("Add2D_LayoutHorizontal"));
        p.tap(KeyCode::Enter);
        assert_eq!(groups(&p, pair)[0], original);
        assert!(matches!(groups(&p, pair)[1].kind, Layout::Horizontal(_)));
        assert_eq!(text(&p.tree(), "CanvasEdit_LayoutSpacing::value"), "—");
        assert!(matches!(node(&p.tree(), "LayoutExpandWidthToggle").kind, WidgetKind::Panel));
        p.command("LayoutExpandWidthToggle");
        assert_eq!(p.history(), (1, 0));
        p.click("LayoutCtrlWidthToggle");
        p.click("LayoutExpandWidthToggle");
        p.click("LayoutReverseToggle");
        p.click("LayoutAlign_8");
        enter(&mut p, "CanvasEdit_LayoutPadLeft", "9.5");
        let linear = groups(&p, pair);
        assert!(linear.iter().all(|g| g.child_alignment == LayoutAlignment::LowerRight && g.padding.left == 9.5 && g.padding.right == 0.0));
        assert!(linear.iter().all(|g| matches!(g.kind, Layout::Vertical(v) | Layout::Horizontal(v) if v.reverse_arrangement && v.child_control_width)));
        pick(&mut p, "LayoutKindPickBtn", 2);
        assert!(matches!(groups(&p, pair)[0].kind, Layout::Grid(v) if v.spacing == [13.0; 2]));
        assert_eq!(text(&p.tree(), "CanvasEdit_LayoutGridSpaceX::value"), "—");
        enter(&mut p, "CanvasEdit_LayoutCellX", "71");
        pick(&mut p, "LayoutStartAxisPickBtn", 1);
        pick(&mut p, "LayoutStartCornerPickBtn", 3);
        pick(&mut p, "LayoutConstraintPickBtn", 1);
        enter(&mut p, "CanvasEdit_LayoutConstraintCount", "3");
        let grid = groups(&p, pair);
        assert!(grid.iter().all(|g| matches!(g.kind, Layout::Grid(v) if v.constraint == Constraint::FixedColumnCount(3) && v.cell_size[0] == 71.0 && v.start_axis == GridStartAxis::Vertical && v.start_corner == GridStartCorner::LowerRight)));
        pick(&mut p, "LayoutKindPickBtn", 1);
        let restored = groups(&p, pair);
        assert_eq!(restored[0], linear[0]);
        assert!(matches!((restored[1].kind, linear[1].kind), (Layout::Vertical(v), Layout::Horizontal(h)) if v == h));
        p.undo();
        assert_eq!(groups(&p, pair), grid);
        p.redo();
        assert_eq!(groups(&p, pair), restored);
        pick(&mut p, "LayoutKindPickBtn", 2);
        assert_eq!(groups(&p, pair), grid);
    }
}

#[test]
fn group_mixed_types_and_grid_constraints_block_inapplicable_commands() {
    let mut p = Probe::empty(320.0);
    let pair = pair(&mut p);
    let fixed = |constraint| Group { kind: Layout::Grid(GridLayout { constraint, ..Default::default() }), ..Default::default() };
    p.app.world.entity_mut(pair[0]).insert(fixed(Constraint::FixedRowCount(5)));
    p.app.world.entity_mut(pair[1]).insert(Group { enabled: false, kind: Layout::Vertical(Default::default()), ..Default::default() });
    assert!(visible(&p.tree(), "LayoutMixedKind"));
    assert!(!visible(&p.tree(), "CanvasEdit_LayoutSpacing"));
    assert!(!visible(&p.tree(), "CanvasEdit_LayoutCellX"));
    p.command("LayoutReverseToggle");
    p.command("CanvasPick_LayoutConstraintPickBtn_2");
    p.command("LayoutMenu_BakeToRects");
    assert_eq!(p.history(), (0, 0));
    p.click("LayoutGroupEnableToggle");
    assert!(groups(&p, pair).iter().all(|g| g.enabled));
    pick(&mut p, "LayoutKindPickBtn", 2);
    assert!(matches!(node(&p.tree(), "CanvasEdit_LayoutConstraintCount").kind, WidgetKind::Panel));
    pick(&mut p, "LayoutConstraintPickBtn", 1);
    assert_eq!(groups(&p, pair), [fixed(Constraint::FixedColumnCount(5)), fixed(Constraint::FixedColumnCount(2))]);
    enter(&mut p, "CanvasEdit_LayoutConstraintCount", "2.5");
    assert_eq!(p.state.numeric_field.as_deref(), Some("LayoutConstraintCount"));
    p.tap(KeyCode::Escape);
    enter(&mut p, "CanvasEdit_LayoutConstraintCount", "0");
    assert_eq!(groups(&p, pair), [fixed(Constraint::FixedColumnCount(1)); 2]);
    p.undo();
    assert_eq!(p.history(), (3, 1));
    assert_eq!(text(&p.tree(), "CanvasEdit_LayoutConstraintCount::value"), "—");
}

#[test]
fn group_reset_paste_and_remove_use_the_pinned_selection_and_respect_locks() {
    let mut p = Probe::empty(320.0);
    let [a, b] = pair(&mut p);
    let c = p.object("Unrelated");
    let values = [Group { kind: Layout::Grid(GridLayout { spacing: [6.0; 2], ..Default::default() }), ..Default::default() },
        Group { kind: Layout::Horizontal(LinearLayout { spacing: 24.0, ..Default::default() }), ..Default::default() }];
    for (e, group) in [a, b].into_iter().zip(values) { p.app.world.entity_mut(e).insert(group); }
    select(&mut p, &[a]);
    p.menu("CompMenu_LayoutGroup", "CompCtx_Copy");
    select(&mut p, &[a, b]);
    p.click("LayoutKindPickBtn");
    select(&mut p, &[c, b]);
    assert_eq!(p.state.open_menu, OpenMenu::None);
    select(&mut p, &[a, b]);
    p.click("InspLockBtn");
    select(&mut p, &[c]);
    p.state.locked_entities.insert(a.to_bits());
    p.command("CanvasPick_LayoutKindPickBtn_1");
    p.command("LayoutGroupEnableToggle");
    p.command("LayoutMenu_Remove");
    assert_eq!(p.history(), (0, 0));
    p.state.locked_entities.clear();
    p.menu("CompMenu_LayoutGroup", "CompCtx_Reset");
    assert_eq!(groups(&p, [a, b]), [Group { kind: Layout::Grid(Default::default()), ..Default::default() }, Group { kind: Layout::Horizontal(Default::default()), ..Default::default() }]);
    p.menu("CompMenu_LayoutGroup", "CompCtx_Paste");
    assert_eq!(groups(&p, [a, b]), [values[0]; 2]);
    p.menu("CompMenu_LayoutGroup", "CompCtx_Remove");
    assert!([a, b, c].into_iter().all(|e| p.app.world.get::<Group>(e).is_none()));
    assert_eq!(p.history(), (3, 0));
    for _ in 0..3 { p.undo(); }
    assert_eq!(groups(&p, [a, b]), values);
}
