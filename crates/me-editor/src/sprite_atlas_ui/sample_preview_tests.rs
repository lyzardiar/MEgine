use super::*;
use crate::{controls::EditorInputController, workspace::find_rect};
use winit::event::ElementState;

fn inspector(f: &Fixture, width: f32, height: f32) -> UiTree {
    crate::sprite_authoring_ui::begin_frame(&f.state);
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &f.app, &f.state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn sample(tree: &UiTree) -> Option<&Path> {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::ViewportSlot { view_id, title }
            if *view_id == crate::project_panel::thumbnails::INSPECTOR_PREVIEW => Some(Path::new(title)),
        _ => None,
    })
}

#[test]
fn atlas_sample_tracks_saved_members_through_apply_undo_and_file_removal() {
    let mut f = Fixture::new();
    let (sprite, _) = f.image("assets/Member.png", 0);
    let path = f.create_atlas(vec![]);
    f.inspect(&path);
    assert!(add(&mut f.state, &sprite, Some(0)));
    let tree = inspector(&f, 220.0, 720.0);
    assert_eq!(sample(&tree), None);
    assert!(find_rect(&tree, "AtlasSampleDraftHint").is_some());

    f.cmd("SpriteAtlasApplyBtn");
    let tree = inspector(&f, 220.0, 720.0);
    assert_eq!(sample(&tree), Some(path.as_path()));
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. }
        if text.contains("Saved member sample"))));
    assert!(find_rect(&tree, "AtlasSampleDraftHint").is_none());
    let saved = fs::read(&path).unwrap();
    f.cmd("SpriteAtlasMemberMenu_0");
    f.choose("Remove");
    let tree = inspector(&f, 220.0, 720.0);
    assert_eq!(sample(&tree), Some(path.as_path()));
    assert!(find_rect(&tree, "AtlasSampleDraftHint").is_some());
    assert_eq!(fs::read(&path).unwrap(), saved);
    f.cmd("SpriteAtlasUndoBtn");
    assert!(find_rect(&inspector(&f, 220.0, 720.0), "AtlasSampleDraftHint").is_none());

    fs::remove_file(&path).unwrap();
    inputs_changed(&mut f.state);
    assert!(sample(&inspector(&f, 220.0, 720.0)).is_none());
    fs::write(&path, saved).unwrap();
    inputs_changed(&mut f.state);
    assert_eq!(sample(&inspector(&f, 220.0, 720.0)), Some(path.as_path()));
}

fn point(tree: &UiTree, id: &str) -> [f32; 2] {
    let r = find_rect(tree, id).unwrap();
    [r.x + r.width * 0.5, r.y + r.height * 0.5]
}

fn mouse(f: &mut Fixture, input: &mut EditorInputController, tree: &UiTree, at: [f32; 2], edge: ElementState) {
    input.cursor_px = at;
    input.handle_mouse_button(MouseButton::Left, edge, tree, &mut f.state, &mut f.app, None);
}

#[test]
fn atlas_sample_drawer_resizes_magnifies_and_keeps_selection_and_property_targets() {
    use ElementState::{Pressed, Released};
    let mut f = Fixture::new();
    let (_, member) = f.image("assets/Sprite.png", 0);
    let path = f.create_atlas(vec![sprite_member(&member, "assets/Sprite.png", 0)]);
    f.inspect(&path);
    let mut input = EditorInputController::default();
    let tree = inspector(&f, 180.0, 720.0);
    let area = find_rect(&tree, "AssetInspectorPreview").unwrap();
    assert!(area.x >= 0.0 && area.width > 100.0 && area.x + area.width <= 180.5);
    for id in ["SpriteAtlasApplyBtn", "SpriteAtlasPackBtn", "SpriteAtlasAddBtn"] {
        let [x, y] = point(&tree, id);
        assert!(y < area.y);
        assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
    }
    let toggle = point(&tree, "AssetPreviewMagnify");
    mouse(&mut f, &mut input, &tree, toggle, Pressed);
    mouse(&mut f, &mut input, &tree, toggle, Released);
    let tree = inspector(&f, 180.0, 720.0);
    assert_eq!(find_rect(&tree, "AssetInspectorPreview::image").unwrap().width, area.width * 2.0);
    let grip = point(&tree, "AssetPreviewResize");
    mouse(&mut f, &mut input, &tree, grip, Pressed);
    mouse(&mut f, &mut input, &tree, [grip[0], grip[1] - 30.0], Released);
    let tree = inspector(&f, 180.0, 720.0);
    assert_eq!(find_rect(&tree, "AssetInspectorPreview").unwrap().height, area.height - 30.0);
    assert!(!f.atlas().dirty());
    f.cmd("InspLockBtn");
    assert!(!f.state.inspector_locked);

    let other = f.state.assets_root.join("Other.mscene.ron");
    fs::write(&other, []).unwrap();
    f.inspect(&other);
    // A queued click from the old UI must not magnify the new selection.
    mouse(&mut f, &mut input, &tree, toggle, Pressed);
    mouse(&mut f, &mut input, &tree, toggle, Released);
    let other_tree = inspector(&f, 180.0, 720.0);
    assert_eq!(sample(&other_tree), Some(other.as_path()));
    assert_eq!(find_rect(&other_tree, "AssetInspectorPreview::image").unwrap().width, 180.0);
    f.cmd("InspLockBtn");
    assert!(f.state.inspector_locked);
    f.inspect(&path);
    assert_eq!(sample(&inspector(&f, 180.0, 720.0)), Some(other.as_path()));
}
