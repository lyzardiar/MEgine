//! Logical-pixel and hit-test checks on the production Timeline and Inspector tree.

use super::*;
use winit::event::MouseScrollDelta;

const EPSILON: f32 = 0.05;

#[derive(Default)]
struct LayoutStats { hit: usize, decorations: usize, thin: usize, overflow_x: f32 }

fn action(kind: &WidgetKind, name: &str) -> bool {
    !name.contains("::") && (matches!(kind, WidgetKind::Button { .. } | WidgetKind::Toggle { .. } | WidgetKind::TextInput { .. })
        || name.starts_with("Tl2dEventMarker_") || name.starts_with("Input_") || name.starts_with("Pick_"))
}

fn max_overflow(bounds: UiRect, child: UiRect) -> f32 {
    (bounds.x - child.x).max(child.x + child.width - bounds.x - bounds.width).max(0.0)
}

fn audit_geometry(tree: &UiTree, root: &str, bounds: UiRect, scope: &mut LayoutStats) -> Result {
    for id in branch(tree, widget(tree, root)?) {
        let node = tree.get(id).ok_or("layout node disappeared")?;
        let r = node.computed_rect;
        if r.width <= 0.0 || r.height <= 0.0 { continue; }
        let over = max_overflow(bounds, r);
        scope.overflow_x = scope.overflow_x.max(over);
        require(over <= EPSILON, format!("{} exceeds {root} horizontal bounds by {over:.2}px ({r:?} / {bounds:?})", node.name))?;
        if matches!(node.kind, WidgetKind::Panel) && r.width.min(r.height) <= 4.0 {
            scope.thin += 1;
            require(node.style.corner_radius == 0.0, format!("{} has {:.2}px thin strip radius {}", node.name, r.width.min(r.height), node.style.corner_radius))?;
        }
        if !action(&node.kind, &node.name) { continue; }
        for &child in &node.children {
            let child = tree.get(child).ok_or("decorative child disappeared")?;
            if action(&child.kind, &child.name) { continue; }
            scope.decorations += 1;
            require(child.name.contains("::"), format!("{} decorative child {} lacks :: bubbling", node.name, child.name))?;
        }
    }
    Ok(())
}

fn audit_actions(tree: &UiTree, root: &str, bounds: UiRect, stats: &mut LayoutStats) -> Result {
    audit_geometry(tree, root, bounds, stats)?;
    for id in branch(tree, widget(tree, root)?) {
        let node = tree.get(id).ok_or("layout action disappeared")?;
        let r = node.computed_rect;
        if action(&node.kind, &node.name) && !node.style.hit_test_transparent && r.width > 0.0 && r.height > 0.0 {
            hit(tree, &node.name)?;
            stats.hit += 1;
        }
    }
    Ok(())
}

fn scroll_into_view(probe: &mut Probe, id: &str) -> Result<UiTree> {
    for _ in 0..32 {
        let tree = probe.tree();
        let body = rect(&tree, "InspectorBody")?;
        let target = rect(&tree, id)?;
        let overflow = target.y + target.height - body.y - body.height;
        if target.y >= body.y - EPSILON && overflow <= EPSILON { return Ok(tree); }
        let point = center(body);
        probe.controls.handle_cursor_moved(point[0], point[1], Some(&tree), &mut probe.state, &mut probe.app);
        let lines = if overflow > EPSILON { -1.0 } else { 1.0 };
        probe.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut probe.state, &mut probe.app);
    }
    Err(format!("{id} could not scroll into InspectorBody").into())
}

fn inspect_bindings(probe: &mut Probe, stats: &mut LayoutStats) -> Result {
    let tree = scroll_into_view(probe, "Fold_AnimPlayer2D")?;
    hit(&tree, "Fold_AnimPlayer2D")?;
    stats.hit += 1;
    let body = rect(&tree, "InspectorBody")?;
    require((body.width - 200.0).abs() <= EPSILON, format!("Inspector is {:.2}px instead of 200px", body.width))?;
    let container = rect(&tree, "Anim2dInspector")?;
    audit_geometry(&tree, "Anim2dInspector", UiRect { x: body.x, width: body.width, ..container }, stats)?;
    let targeting: Vec<_> = branch(&tree, widget(&tree, "Anim2dInspector")?).into_iter().filter_map(|id| {
        let node = tree.get(id)?;
        (action(&node.kind, &node.name) && !node.style.hit_test_transparent && node.computed_rect.height > 0.0).then(|| node.name.clone())
    }).collect();
    require(!targeting.is_empty(), "no Animation Player 2D controls")?;
    for id in targeting {
        let view = scroll_into_view(probe, &id)?;
        hit(&view, &id)?;
        stats.hit += 1;
    }
    for slot in [1, 2] {
        let tree = probe.tree();
        let header = rect(&tree, &format!("Anim2dBindHeader_{slot}"))?;
        let pick = rect(&tree, &format!("Slot_Anim2dBind_{slot}"))?;
        let clear = rect(&tree, &format!("Btn_Anim2dClearSlot_{slot}"))?;
        require(header.y + header.height <= pick.y + EPSILON && (clear.x - pick.x - pick.width - 4.0).abs() <= EPSILON
            && (pick.width - 136.0).abs() <= EPSILON && (clear.width - 44.0).abs() <= EPSILON,
            format!("Slot {slot} did not fit the 136 + 4 + 44px target row ({pick:?} / {clear:?})"))?;
    }
    Ok(())
}

pub(super) fn check(project: &Path, output: &Path) -> Result<String> {
    let mut probe = Probe::open(project, FORWARD, true)?;
    let window = UiRect { x: 0.0, y: 0.0, width: 880.0, height: 640.0 };
    let mut stats = LayoutStats::default();
    probe.click(&marker(15))?;
    let tree = probe.tree();
    let timeline = rect(&tree, "Timeline2dRoot")?;
    require((380.0..=478.0).contains(&timeline.width), format!("Timeline {:.2}px outside 380–478px", timeline.width))?;
    let header = rect(&tree, "Tl2dEventHeader")?;
    let lane = rect(&tree, "Tl2dEventLane")?;
    let footer = rect(&tree, EVENT_FOOTER)?;
    let ruler = rect(&tree, "Timeline2dRuler")?;
    let tracks = rect(&tree, "Tl2dTracks")?;
    require((header.width - 144.0).abs() <= EPSILON && (header.height - 22.0).abs() <= EPSILON && (lane.height - 22.0).abs() <= EPSILON,
        format!("event band is {:.2}×{:.2}px with {:.2}px lane", header.width, header.height, lane.height))?;
    require(ruler.y + ruler.height <= lane.y + EPSILON && lane.y + lane.height <= tracks.y + EPSILON,
        "event lane was not pinned between ruler and scrolling tracks")?;
    require((footer.height - 50.0).abs() <= EPSILON && rect(&tree, NEXT)?.y < rect(&tree, FUNC)?.y, format!("footer is not a 50px two-row editor: {footer:?}"))?;
    for (root, bounds) in [("Tl2dEventHeader", header), ("Tl2dEventLane", lane), (EVENT_FOOTER, footer)] {
        audit_actions(&tree, root, bounds, &mut stats)?;
    }
    for id in [ADD, PREV, NEXT, CLUSTER, FUNC, FUNC_PICK, PARAM_PICK, "Input_Tl2dEventTick", "Pick_Tl2dEventSlot"] { hit(&tree, id)?; }
    let playhead = tree.get(widget(&tree, "Timeline2dPlayhead::line")?).ok_or("missing Timeline playhead")?;
    require(playhead.computed_rect.width <= 4.0 && playhead.style.corner_radius == 0.0, "thin playhead must have zero radius")?;
    stats.thin += 1;

    probe.click(CLUSTER)?;
    let popup = probe.tree();
    audit_actions(&popup, CLUSTER_POPUP, window, &mut stats)?;
    require(text(&popup, CLUSTER_POPUP)?.contains("onComboWindow") && text(&popup, CLUSTER_POPUP)?.contains("onComboWeight"), "same-tick popup lost either ordered row")?;
    probe.plain(KeyCode::Escape);
    probe.click(FUNC_PICK)?;
    audit_actions(&probe.tree(), METHOD_POPUP, window, &mut stats)?;
    probe.plain(KeyCode::Escape);
    inspect_bindings(&mut probe, &mut stats)?;
    let mut invalid = Probe::open(project, INVALID, true)?;
    let bind = "Btn_Anim2dEventBind_3";
    let warning = scroll_into_view(&mut invalid, bind)?;
    let repair = rect(&warning, bind)?;
    let inspector = rect(&warning, "InspectorBody")?;
    require(repair.width == 184.0 && repair.height == 22.0 && max_overflow(inspector, repair) <= EPSILON,
        format!("Slot 3 repair control is not a single 184×22px action: {repair:?}"))?;
    hit(&warning, bind)?;
    stats.hit += 1;

    require(stats.hit > 0 && stats.decorations > 0 && stats.thin > 1, "layout proof did not observe action, decoration and thin-strip checks")?;
    let report = format!("880×640; Timeline {:.2}px; Inspector 200px; event header {:.2}×{:.2}px; footer {:.2}px; overflow_x={:.2}px; center_hits={}/{}; decorations={}; zero_radius_strips={}",
        timeline.width, header.width, header.height, footer.height, stats.overflow_x, stats.hit, stats.hit, stats.decorations, stats.thin);
    fs::write(output.join("ue-ae-06-layout.txt"), format!("{report}\n"))?;
    Ok(report)
}
