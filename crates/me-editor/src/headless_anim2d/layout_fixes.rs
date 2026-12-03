//! Regression coverage for animation overlays and the Animator toolbar at both dock sizes.
use super::*;
use me_ui::{FontKind, UiTree, WidgetKind};

fn rect(tree: &UiTree, name: &str) -> UiRect {
    find_named_rect(tree, name).unwrap_or_else(|| panic!("missing {name}"))
}

fn disjoint(a: UiRect, b: UiRect) -> bool {
    a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y
}

fn inside(child: UiRect, parent: UiRect) -> bool {
    parent.contains(child.x, child.y) && parent.contains(child.x + child.width, child.y + child.height)
}

fn verify_picker(editor: &mut Verification, anchor: &str) -> UiRect {
    let tree = editor.tree();
    let popup = rect(&tree, "Popover_Tl2dSpriteSlicePicker");
    let trigger = rect(&tree, anchor);
    assert!(inside(popup, rect(&tree, "DockBody")), "{popup:?} extends outside the dock body");
    assert!(disjoint(popup, trigger), "{popup:?} covers trigger {anchor} at {trigger:?}");
    let x = trigger.x.clamp(4.0, editor.dimensions[0] as f32 - popup.width - 4.0);
    assert!((popup.x - x).abs() <= 1.0, "{popup:?} is not anchored to {anchor} at {trigger:?}");
    for bar in ["Tl2dTransport", "Tl2dMetadata"].into_iter().filter_map(|id| find_named_rect(&tree, id)) {
        assert!(disjoint(bar, popup), "{popup:?} covers the Timeline toolbar at {bar:?}");
    }
    for id in ["Anim2dPreviewBanner_scene_view", "SceneToolsOverlay", "SceneViewOverlay"] {
        if let Some(bounds) = find_named_rect(&tree, id) {
            assert!(disjoint(popup, bounds), "picker {popup:?} covers {id} at {bounds:?}");
        }
    }
    let play = rect(&tree, "Btn_Tl2dPlay");
    assert_eq!(hover_name(&tree, play.x + play.width / 2.0, play.y + play.height / 2.0), "Btn_Tl2dPlay");
    popup
}

pub(super) fn verify(editor: &mut Verification, project: &Path, ui: &Path, inspector: f32) -> VerifyResult {
    let [w, h] = editor.dimensions;
    let size = format!("{w}x{h}");
    let scene = project.join(PACK).join("scenes/Animator.mscene.ron");
    open(editor, &project.join(LOOP))?;
    layout(editor, "scene_view", "timeline", inspector);
    click(editor, "Btn_Tl2dTogglePreview");
    let tree = editor.tree();
    let banner = rect(&tree, "Anim2dPreviewBanner_scene_view");
    assert!(inside(banner, rect(&tree, "scene_view")));
    assert!(inside(rect(&tree, "Btn_Tl2dExitPreview"), banner));
    for id in ["SceneToolsOverlay", "SceneViewOverlay", "OrientationGizmo"] {
        if let Some(bounds) = find_named_rect(&tree, id) {
            assert!(disjoint(banner, bounds), "preview banner {banner:?} covers {id} at {bounds:?}");
        }
    }
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::canvas::")) {
        assert!(disjoint(banner, node.computed_rect), "preview banner covers the Canvas guide label");
    }
    click(editor, "GizmoRotBtn");
    assert_eq!(editor.state.gizmo_mode, me_render::GizmoMode::Rotate);
    click(editor, "GizmoMoveBtn");
    assert_eq!(editor.state.gizmo_mode, me_render::GizmoMode::Translate);
    assert!(editor.state.anim2d.preview.is_some());
    editor.capture(&ui.join(format!("preview-tools-{size}.png")))?;
    click(editor, "Btn_Tl2dExitPreview");
    assert!(editor.state.anim2d.preview.is_none());
    assert!(find_named_rect(&editor.tree(), "Anim2dPreviewBanner_scene_view").is_none());
    println!("P2-1 {size}: Move, Rotate and Exit Preview click through; banner {banner:?}");

    if w < 1000 && let DockNode::Split { second, .. } = &mut editor.state.dock.main
        && let DockNode::Split { first, .. } = second.as_mut()
        && let DockNode::Split { ratio, .. } = first.as_mut() {
        // Leave room below the event lane and key row for the single-row picker.
        *ratio = 0.32;
    }
    click(editor, "Tl2dStepKey_0_15");
    let footer = "Btn_Tl2dOpenSlicePicker";
    click(editor, footer);
    let popup = verify_picker(editor, footer);
    editor.capture(&ui.join(format!("slice-picker-footer-{size}.png")))?;
    if popup.height < 238.0 {
        click(editor, "Btn_Tl2dSliceNext");
        assert!(find_named_rect(&editor.tree(), "Tl2dPickSlice_23").is_some());
        click(editor, "Btn_Tl2dSlicePrev");
    }
    click(editor, "Tl2dPickSlice_11");
    let value = tl::clip(&editor.state).unwrap().tracks[0].kind.sample_at_tick(15.0);
    assert!(matches!(value, Some(me_anim::anim2d::TrackValue2D::SpriteFrame(frame)) if frame.sprite_slice_id == 11));
    assert!(find_named_rect(&editor.tree(), "Popover_Tl2dSpriteSlicePicker").is_none());
    if find_named_rect(&editor.tree(), "Btn_Tl2dAddKeyTop").is_some() {
        click(editor, "Btn_Tl2dAddKeyTop");
        verify_picker(editor, "Btn_Tl2dAddKeyTop");
        press(editor, KeyCode::Escape, ModifiersState::empty());
        assert!(find_named_rect(&editor.tree(), "Popover_Tl2dSpriteSlicePicker").is_none());
    }
    let key = "Tl2dStepKey_0_15";
    click(editor, key);
    click(editor, key);
    verify_picker(editor, key);
    click(editor, "Btn_Tl2dCloseSlicePicker");
    assert!(find_named_rect(&editor.tree(), "Popover_Tl2dSpriteSlicePicker").is_none());
    println!("P2-2 {size}: footer and double-click anchors, Timeline Play hit, slice #11 applied, Close hit; footer popup {popup:?}");

    open(editor, &scene)?;
    layout(editor, "animator", "timeline", inspector);
    cmd(editor, "AnimTrans_0");
    let tree = editor.tree();
    let sidebar = rect(&tree, "AnimatorSidebar");
    let label_id = "AnimTransExitToggle_Row::lbl";
    let label = rect(&tree, label_id);
    let toggle = rect(&tree, "AnimTransExitToggle");
    let name = tree.iter().find(|(_, node)| node.name == label_id).unwrap().1;
    assert!(matches!(&name.kind, WidgetKind::Label { text, font_size } if text == "Has Exit Time"
        && label.width >= crate::kit::measure(text, *font_size, FontKind::Sans) + 2.0));
    assert!(inside(label, sidebar) && inside(toggle, sidebar) && label.x + label.width <= toggle.x);
    let bar = rect(&tree, "AnimatorBar");
    let save = rect(&tree, "AnimSaveAssetBtn");
    assert!(inside(save, bar));
    assert!(inside(rect(&tree, "AnimSaveAssetBtn::lbl"), save));
    let path = project.join(PACK).join("Animations/Animation.controller.ron");
    let meta = std::fs::read(AssetMeta::sidecar_path(&path))?;
    let original = crate::inspector_anim2d::controller(&editor.state, &editor.app).unwrap().transitions[0].has_exit_time;
    click(editor, "AnimTransExitToggle");
    assert!(crate::inspector_anim2d::controller_dirty(&editor.state));
    editor.capture(&ui.join(format!("animator-exit-time-{size}.png")))?;
    click(editor, "AnimSaveAssetBtn");
    assert!(!crate::inspector_anim2d::controller_dirty(&editor.state));
    let saved: AnimatorController = ron::from_str(&std::fs::read_to_string(&path)?)?;
    assert_ne!(saved.transitions[0].has_exit_time, original);
    editor.state.animator2d = Default::default();
    open(editor, &scene)?;
    editor.tree();
    assert_eq!(crate::inspector_anim2d::controller(&editor.state, &editor.app).unwrap().transitions[0].has_exit_time, !original);
    cmd(editor, "AnimTrans_0");
    click(editor, "AnimTransExitToggle");
    click(editor, "AnimSaveAssetBtn");
    assert_eq!(std::fs::read(AssetMeta::sidecar_path(&path))?, meta);
    println!("P3-1 {size}: Save hit, controller reopened from disk, label {:.0} px fully inside sidebar; Save {save:?}", label.width);
    Ok(())
}
