use super::*;
use me_scene::{ContentFitMode, ContentSizeFitter, TransactionLog, UiText};
use me_ui_bridge::CanvasLayoutAxisSource;

#[test]
fn wave2_canvas_layout_group_reset_restores_grid_metrics_without_baking_children() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let group = editor.create("CreateUiGridBtn");
    let child = editor.create("CreateUiImageBtn");
    let child_rect = editor.rect(child);
    editor.selection(group);
    editor.input("LayoutPadLeft", "18");
    editor.input("LayoutCellX", "120");
    editor.input("LayoutGridSpaceX", "15");
    let authored = editor.group(group);
    assert_eq!(authored.padding.left, 18.0);
    assert!(
        matches!(authored.kind, LayoutGroupKind::Grid(grid) if grid.cell_size[0] == 120.0 && grid.spacing[0] == 15.0)
    );
    let placed = editor.frame().layout_slot(child).unwrap();
    let before = editor.app.world.resource::<TransactionLog>().undo_len();
    editor.click(GROUP_MENU);
    editor.click("LayoutMenu_Reset");
    assert_eq!(
        editor.group(group),
        UiLayoutGroup {
            kind: LayoutGroupKind::Grid(GridLayout::default()),
            ..Default::default()
        }
    );
    assert_eq!(
        editor.app.world.resource::<TransactionLog>().undo_len(),
        before + 1
    );
    assert_eq!(editor.rect(child), child_rect);
    let reset_slot = editor.frame().layout_slot(child).unwrap();
    assert!((reset_slot.size().x - 100.0).abs() < 0.01);
    assert_ne!(reset_slot, placed);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.group(group), authored);
    assert_eq!(editor.rect(child), child_rect);
    assert_eq!(editor.frame().layout_slot(child), Some(placed));
}

#[test]
fn wave2_canvas_fitter_reset_releases_both_driven_axes_and_undoes() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let owner = editor.create("CreateUiTextBtn");
    editor.app.world.get_mut::<UiText>(owner).unwrap().text = "Reset both\nfit axes".into();
    let authored_rect = editor.rect(owner);
    let fit = ContentSizeFitter {
        horizontal_fit: ContentFitMode::MinSize,
        vertical_fit: ContentFitMode::PreferredSize,
        ..Default::default()
    };
    editor.app.world.entity_mut(owner).insert(fit);
    editor.state.sync_after_scene_edit(&mut editor.app);
    for axis in 0..2 {
        assert_eq!(
            editor.frame().layout_axis(owner, axis).unwrap().source,
            CanvasLayoutAxisSource::SelfFitter
        );
    }
    let before = editor.app.world.resource::<TransactionLog>().undo_len();
    editor.click(crate::canvas_layout_actions::content_fit::MENU);
    editor.click("FitterMenu_Reset");
    assert_eq!(
        editor.app.world.get::<ContentSizeFitter>(owner),
        Some(&ContentSizeFitter::default())
    );
    assert_eq!(editor.rect(owner), authored_rect);
    for axis in 0..2 {
        assert!(
            editor
                .frame()
                .layout_axis(owner, axis)
                .is_none_or(|value| value.source != CanvasLayoutAxisSource::SelfFitter)
        );
    }
    assert_eq!(
        editor.app.world.resource::<TransactionLog>().undo_len(),
        before + 1
    );
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.app.world.get::<ContentSizeFitter>(owner), Some(&fit));
    for axis in 0..2 {
        assert_eq!(
            editor.frame().layout_axis(owner, axis).unwrap().source,
            CanvasLayoutAxisSource::SelfFitter
        );
    }
}
