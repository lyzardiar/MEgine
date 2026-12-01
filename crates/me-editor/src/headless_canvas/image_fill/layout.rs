//! Inspector box checks and separation of Scene fill guides from Game.

use super::{Verification, VerifyResult, capture, image, label, node, slot};
use crate::{inspector_image_fill::{checks, guide}, state::EditorLayout};
use me_ecs::Entity;
use me_ui::{DockNode, DockTab, SplitAxis, UiStyle, UiTree, WidgetKind};

pub(super) fn verify(editor: &mut Verification, owner: Entity) -> VerifyResult {
    for ([width, height], inspector) in [([1600, 900], 400.0), ([1024, 720], 320.0), ([880, 640], 200.0)] {
        editor.dimensions = [width, height];
        let span = width as f32 - 3.0;
        let pane = |name| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(name, name, true)], active: 0 });
        editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (span - inspector) / span,
            first: pane("scene_view"), second: pane("inspector") };
        editor.state.dock.maximized = None;
        editor.state.insp_scroll = 0.0;
        let tree = editor.tree();
        assert!((node(&tree, "InspectorBody").computed_rect.width - inspector).abs() < 0.5);
        checks::validate_layout(&tree, inspector)?;
        assert_eq!(label(&tree, "CanvasEdit_UiImgFillAmount::Value"), "0.38");
    }
    editor.dimensions = super::super::DIMENSIONS;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.show_gizmos = true;
    editor.state.set_rect_tool(true);
    assert!(crate::rect_tool::focus(&mut editor.state, &mut editor.app), "CIFU-12 frame fill owner");
    let tree = editor.tree();
    for id in [guide::START, guide::FRONT] {
        assert!(tree.iter().any(|(_, node)| node.name.starts_with(id)), "CIFU-12 missing Scene guide {id}");
    }
    let selected = capture(editor)?;
    editor.state.select_entity(None, &editor.app);
    assert_eq!(capture(editor)?, selected, "CIFU-12 selection leaked guides into Game");
    editor.state.select_entity(Some(owner), &editor.app);
    let mut tree = UiTree::new();
    let viewport = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: String::new() }, UiStyle::default());
    let game_slot = slot();
    let view = crate::game_input::sync_game_view(&mut editor.app, &editor.state, game_slot).1;
    let frame = me_ui_bridge::layout_frame(&mut editor.app.world, view);
    let node = frame.node(owner).expect("CIFU-12 selected frame node");
    guide::draw(&mut tree, viewport, &editor.state, crate::rect_tool_layout::GuideProjection { frame: &frame, node, viewport: game_slot, camera_plane: None }, image(editor, owner));
    assert!(tree.iter().all(|(_, node)| !node.name.contains("::fill_guide::")));
    println!("CIFU-12 PASS 400/320/200 px Inspector, Scene guides, unchanged selected versus unselected Game pixels");
    Ok(())
}
