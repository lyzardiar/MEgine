use super::*;
use crate::inspector_drag_drop_actions::FIX;
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{UiDragSource, UiDropZone};
use me_ui::{WidgetKind, rect_layout::CanvasViewport};
use me_ui_bridge::{CanvasView, layout_frame};

const WARN: &str = "DragDropRaycastWarn";
const BUTTON_LABEL: &str = "Btn_DragDropFixRaycast::lbl";

fn assert_diagnostic(editor: &mut Editor, expected: Option<&str>) {
    let tree = build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, 1600.0, 900.0);
    assert_eq!(find_rect(&tree, WARN).is_some(), expected.is_some());
    assert_eq!(find_rect(&tree, FIX).is_some(), expected.is_some());
    let label = tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == BUTTON_LABEL => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(label, expected);
}

fn assert_hit(editor: &mut Editor, graphic: Entity, expected: Option<Entity>) {
    let viewport = CanvasViewport::from_target(640, 480, 1.0);
    let frame = layout_frame(&mut editor.app.world, CanvasView::new(0, viewport, None));
    let rect = frame.node(graphic).expect("missing Canvas node").target_rect;
    let point = viewport.target_to_window([rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]).unwrap();
    assert_eq!(frame.hit_test(point).map(|hit| hit.entity), expected);
}

fn check_fix(editor: &mut Editor, graphic: Entity, label: &str, check_component: impl Fn(&World, bool)) {
    let owner = editor.selected();
    let rect = *editor.app.world.get::<RectTransform>(owner).unwrap();
    let depth = editor.undo_len();
    check_component(&editor.app.world, false);
    assert_diagnostic(editor, Some(label));
    assert_hit(editor, graphic, None);

    editor.click(FIX);
    assert_eq!(editor.undo_len(), depth + 1);
    assert_eq!(editor.app.world.resource::<TransactionLog>().last_undo_label(), Some(label));
    check_component(&editor.app.world, true);
    assert_diagnostic(editor, None);
    assert_hit(editor, graphic, Some(graphic));

    editor.click("Menu_Edit");
    editor.click("UndoButton");
    assert_eq!(editor.undo_len(), depth);
    assert_eq!(editor.app.world.resource::<TransactionLog>().last_redo_label(), Some(label));
    check_component(&editor.app.world, false);
    assert_diagnostic(editor, Some(label));
    assert_hit(editor, graphic, None);

    editor.click("Menu_Edit");
    editor.click("RedoButton");
    assert_eq!(editor.undo_len(), depth + 1);
    check_component(&editor.app.world, true);
    assert_diagnostic(editor, None);
    assert_hit(editor, graphic, Some(graphic));
    assert_eq!(editor.app.world.get::<RectTransform>(owner), Some(&rect));
}

#[test]
fn audit_route_drag_source_adds_missing_image_for_raycast() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiDragItem");
    let owner = editor.selected();
    editor.app.world.entity_mut(owner).remove::<UiImage>();
    let source = editor.app.world.get::<UiDragSource>(owner).unwrap().clone();
    check_fix(&mut editor, owner, "Add UI Image", |world, repaired| {
        assert_eq!(world.get::<UiImage>(owner).cloned(), repaired.then(UiImage::default));
        assert_eq!(world.get::<UiDragSource>(owner), Some(&source));
    });
}

#[test]
fn audit_route_drop_zone_enables_existing_image_raycast() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiDropZone");
    let owner = editor.selected();
    let image = UiImage { color: [0.25, 0.5, 0.75, 1.0], preserve_aspect: true, raycast_target: false, ..Default::default() };
    editor.app.world.entity_mut(owner).insert(image.clone());
    let zone = editor.app.world.get::<UiDropZone>(owner).unwrap().clone();
    check_fix(&mut editor, owner, "Enable Raycast Target", |world, repaired| {
        let expected = UiImage { raycast_target: repaired, ..image.clone() };
        assert_eq!(world.get::<UiImage>(owner), Some(&expected));
        assert_eq!(world.get::<UiDropZone>(owner), Some(&zone));
    });
}

#[test]
fn audit_route_drag_source_enables_child_text_raycast() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiDragItem");
    let owner = editor.selected();
    editor.app.world.entity_mut(owner).remove::<UiImage>();
    let text = UiText { text: "Drag label".into(), font_size: 18.0, raycast_target: false, ..Default::default() };
    let graphic = editor.app.world.spawn((
        SceneName("Label".into()), ParentEntity(owner), LocalTransform::IDENTITY, RectTransform::default(), text.clone(),
    )).id();
    check_fix(&mut editor, graphic, "Enable Raycast Target", |world, repaired| {
        let expected = UiText { raycast_target: repaired, ..text.clone() };
        assert_eq!(world.get::<UiText>(graphic), Some(&expected));
        assert_eq!(parent_of(world, graphic), Some(owner));
        assert!(world.get::<UiImage>(owner).is_none());
        assert!(world.get::<UiImage>(graphic).is_none());
    });
}

#[test]
fn audit_route_drag_drop_inactive_owner_preserves_image() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiDragItem");
    let owner = editor.selected();
    let canvas = canvas_ancestor(&editor.app.world, owner).unwrap();
    let image = UiImage { color: [0.25, 0.5, 0.75, 1.0], raycast_target: false, ..Default::default() };
    editor.app.world.entity_mut(owner).insert(image.clone());
    assert_diagnostic(&mut editor, Some("Enable Raycast Target"));
    let depth = editor.undo_len();

    for inactive in [owner, canvas] {
        editor.app.world.entity_mut(inactive).insert(SceneActive(false));
        assert_diagnostic(&mut editor, None);
        let tree = build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, 1600.0, 900.0);
        assert!(find_rect(&tree, "DragDropRaycastInactive").is_some());
        editor.command(FIX);
        assert_eq!(editor.undo_len(), depth);
        assert_eq!(editor.app.world.get::<UiImage>(owner), Some(&image));
        editor.app.world.entity_mut(inactive).insert(SceneActive(true));
        assert_diagnostic(&mut editor, Some("Enable Raycast Target"));
    }
}
