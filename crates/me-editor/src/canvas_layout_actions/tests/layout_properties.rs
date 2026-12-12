use super::*;
use crate::inspector_2d::canvas_form::{IMAGE_LAYOUT_FOLD, TEXT_LAYOUT_FOLD};
use crate::insp_widgets::fmt_num;
use me_scene::{LinearLayout, TransactionLog, UiText};
use me_ui::UiStyle;
use me_ui_bridge::CanvasLayoutAxisSource;

fn label<'a>(tree: &'a UiTree, name: &str) -> &'a str {
    let node = tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("missing {name}")).1;
    let WidgetKind::Label { text, .. } = &node.kind else { panic!("{name} is not a label"); };
    text
}

fn label_lines(tree: &UiTree, name: &str) -> String {
    let continuation = format!("{name}::line_");
    tree.iter().filter_map(|(_, node)| {
        let WidgetKind::Label { text, .. } = &node.kind else { return None };
        (node.name == name || node.name.starts_with(&continuation)).then_some(text.as_str())
    }).collect::<Vec<_>>().join(" ")
}

fn narrow(editor: &Editor, entity: Entity) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(190.0), ..Default::default() });
    tree.set_root(root);
    crate::inspector_2d::build(&mut tree, &editor.app, &editor.state, root, entity);
    tree.compute_layout(190.0, 1800.0);
    tree
}

#[test]
fn canvas_layout_properties_text_and_image_read_solved_width_and_fold_independently() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let group = editor.create("CreateUiVBoxBtn");
    editor.app.world.entity_mut(group).insert(UiLayoutGroup {
        kind: LayoutGroupKind::Vertical(LinearLayout { child_control_width: true, child_force_expand_width: true, child_control_height: false, ..Default::default() }),
        ..Default::default()
    });
    let image = editor.create("CreateUiImageBtn");
    editor.app.world.entity_mut(image).insert(UiLayoutElement { min_width: Some(12.0), preferred_width: Some(52.0), ..Default::default() });
    editor.selection(group);
    let text = editor.create("CreateUiTextBtn");
    editor.app.world.get_mut::<UiText>(text).unwrap().text = "Measured Canvas text".into();
    editor.app.world.entity_mut(text).insert(UiLayoutElement { flexible_width: Some(0.0), ..Default::default() });
    editor.state.sync_after_scene_edit(&mut editor.app);
    editor.state.scene_dirty = false;
    let history = editor.app.world.resource::<TransactionLog>().undo_len();

    let text_axis = editor.frame().layout_axis(text, 0).unwrap();
    let measure = editor.frame().text_intrinsic(text).unwrap();
    assert!(measure.preferred_width > 0.0);
    assert_eq!(text_axis.preferred_size, measure.preferred_width);
    assert_eq!(text_axis.flexible_weight, Some(0.0));
    let tree = narrow(&editor, text);
    assert_eq!(label(&tree, "TextLayoutRow2::cell1"), fmt_num(measure.preferred_width));
    assert_eq!(label(&tree, "TextLayoutRow3::cell1"), "0");
    assert_eq!(label(&tree, "TextLayoutRow3::cell2"), "\u{2014}");
    assert!(find_rect(&tree, "UiTextIntrinsicSummary").is_some());

    editor.click(TEXT_LAYOUT_FOLD);
    assert!(find_rect(&editor.tree(), "TextLayoutBody").is_none());
    editor.selection(image);
    let image_axis = editor.frame().layout_axis(image, 0).unwrap();
    assert_eq!(image_axis.source, CanvasLayoutAxisSource::ParentGroup);
    assert_eq!(image_axis.flexible_weight, Some(1.0));
    let tree = narrow(&editor, image);
    assert_eq!(label(&tree, "ImageLayoutRow1::cell1"), "12");
    assert_eq!(label(&tree, "ImageLayoutRow2::cell1"), "52");
    assert_eq!(label(&tree, "ImageLayoutRow3::cell1"), "1");
    assert_eq!(label(&tree, "ImageLayoutRow4::cell1"), fmt_num(image_axis.final_size));
    assert!(label_lines(&tree, "ImageLayoutWidthSource").contains("Parent Layout Group"));
    assert!(label_lines(&tree, "ImageLayoutHeightSource").contains("Rect Transform"));
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("ImageLayout")) {
        let rect = node.computed_rect;
        assert!(rect.width > 0.0 && rect.x + rect.width <= 190.1, "{}: {rect:?}", node.name);
    }

    editor.click(IMAGE_LAYOUT_FOLD);
    assert!(find_rect(&editor.tree(), "ImageLayoutBody").is_none());
    editor.selection(text);
    assert!(find_rect(&editor.tree(), "TextLayoutBody").is_none());
    editor.click(TEXT_LAYOUT_FOLD);
    assert!(find_rect(&editor.tree(), "TextLayoutBody").is_some());
    editor.selection(image);
    assert!(find_rect(&editor.tree(), "ImageLayoutBody").is_none());
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn canvas_layout_properties_unsolved_image_reports_unavailable() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let image = editor.app.world.spawn((SceneName("Outside Canvas".into()), UiImage::default(), RectTransform::default())).id();
    editor.selection(image);
    let tree = narrow(&editor, image);
    assert_eq!(label(&tree, "ImageLayoutUnavailable"), "Canvas layout unavailable");
    assert!(find_rect(&tree, "ImageLayoutRow4").is_none());
}
