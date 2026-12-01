//! Actual Dock and UiTree layout and hit assertions at 880 × 640.
use super::*;
use winit::event::MouseScrollDelta;

pub(super) fn verify(editor: &mut Verification, project: &Path) -> VerifyResult {
    let mut run = Verification::with_gpu(project, [880, 640], editor.gpu.clone());
    open(&mut run, &scene_path(project, "BlendDual"))?;
    run.state.show_activity_bar = false;
    for width in [520.0, 360.0] {
        let left = Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.78, first: tabs(&["animator"]), second: tabs(&["timeline"]) });
        run.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: width / 877.0, first: left,
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (674.0 - width) / (874.0 - width),
                first: tabs(&["hierarchy"]), second: tabs(&["inspector"]) }) };
        let tree = run.tree();
        let animator = find_named_rect(&tree, "AnimatorBody").expect("Animator body");
        let inspector = find_named_rect(&tree, "InspectorBody").expect("Inspector body");
        assert!((animator.width - width).abs() < 1.1 && (inspector.width - 200.0).abs() < 1.1, "measured aw={} iw={}", animator.width, inspector.width);
        let bar = find_named_rect(&tree, "AnimatorBar").expect("Animator bar");
        assert!(bar.x >= animator.x - 0.1 && bar.x + bar.width <= animator.x + animator.width + 0.1, "AnimatorBar overflow at aw={width}");
        let edge = find_named_rect(&tree, "AnimTrans_0").expect("visible transition capsule");
        let point = [edge.x + edge.width * 0.5, edge.y + edge.height * 0.5];
        assert_eq!(hover_name(&tree, point[0], point[1]), "AnimTrans_0");
        run.click_position(point);
        assert_eq!(run.state.tools.anim_selected, AnimatorSelection::Transition(0));
        let mut tree = run.tree();
        let timeline = find_named_rect(&tree, "Timeline2dRoot").expect("Timeline body");
        assert!(timeline.x >= animator.x - 0.1 && timeline.x + timeline.width <= animator.x + animator.width + 0.1, "Timeline overflow at aw={width}");
        if find_named_rect(&tree, "Slider_AnimTransBlendDur").is_none() && width < 480.0 {
            let tab = tree.iter().find_map(|(_, node)| match &node.kind {
                WidgetKind::Button { label, .. } if label.contains("Params") => Some(node.name.clone()),
                _ => None,
            });
            if let Some(tab) = tab { click(&mut run, &tab); tree = run.tree(); }
        }
        let sidebar = find_named_rect(&tree, "AnimatorSidebarScroll").expect("scrollable Animator sidebar");
        assert!(sidebar.x >= animator.x - 0.1 && sidebar.x + sidebar.width <= animator.x + animator.width + 0.1);
        let slider = find_named_rect(&tree, "Slider_AnimTransBlendDur").expect("duration slider");
        let field = find_named_rect(&tree, "Input_AnimTransBlendDur").expect("duration field");
        assert!(slider.y >= field.y + field.height - 0.1, "duration controls must stack at aw={width}: {field:?}, {slider:?}");
        for id in ["Slider_AnimTransBlendDur", "Input_AnimTransBlendDur"] {
            let rect = find_named_rect(&tree, id).unwrap_or_else(|| panic!("missing {id} at aw={width}"));
            assert!(rect.height >= 20.0 && rect.x >= animator.x - 0.1 && rect.x + rect.width <= animator.x + animator.width + 0.1, "{id}: {rect:?} at aw={width}");
        }
        let input = "Input_AnimTransBlendDur";
        let mut hit = false;
        for _ in 0..24 {
            let rect = find_named_rect(&tree, input).expect("duration input after scroll");
            let center = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
            if hover_name(&tree, center[0], center[1]) == input { run.click_position(center); hit = true; break; }
            run.move_cursor([sidebar.x + sidebar.width * 0.5, sidebar.y + sidebar.height * 0.5]);
            run.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut run.state, &mut run.app);
            tree = run.tree();
        }
        assert!(hit, "duration field unreachable by sidebar wheel at aw={width}");
        press(&mut run, KeyCode::Escape, ModifiersState::empty());
        println!("AB-09 880x640, aw={:.1}, iw={:.1}, hit AnimTrans_0 at ({:.1},{:.1})", animator.width, inspector.width, point[0], point[1]);
    }
    Ok(())
}
