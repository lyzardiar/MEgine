//! Offscreen input and frame helpers for Canvas Inspector authoring replays.

use super::Verification;
use super::auto_layout::{center, node};
use me_ui::{UiRect, UiTree, rect_layout::intersect_rect};
use std::{path::Path, time::Instant};
use winit::event::MouseScrollDelta;

pub(super) fn rect(tree: &UiTree, id: &str) -> UiRect { node(tree, id).computed_rect }
pub(super) fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

pub(super) fn game_frame(editor: &mut Verification, path: &Path) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    crate::font_watcher::frame_start(&mut editor.state, &mut editor.app, &mut editor.compositor, Instant::now());
    let slot = UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };
    let frame = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
    assert_eq!(frame.dimensions(), (320, 180));
    frame.save(path)?;
    Ok(frame)
}

pub(super) fn inspector_clip(tree: &UiTree, field: &str) -> Option<UiRect> {
    let mut clip = rect(tree, "InspectorBody");
    let mut parent = node(tree, field).parent;
    while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
        if ancestor.style.clip_children { clip = intersect_rect(clip, ancestor.computed_rect)?; }
        parent = ancestor.parent;
    }
    Some(clip)
}

pub(super) fn fully_visible(tree: &UiTree, field: &str) -> bool {
    let value = rect(tree, field);
    inspector_clip(tree, field).and_then(|clip| intersect_rect(value, clip))
        .is_some_and(|hit| (hit.width - value.width).abs() < 0.01 && (hit.height - value.height).abs() < 0.01)
}

fn scroll(editor: &mut Verification, distance: f32) {
    let tree = editor.tree();
    let [x, y] = center(rect(&tree, "InspectorBody"));
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    // The native Inspector wheel route applies 66 logical pixels per line.
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -distance / 66.0), Some(&tree), &mut editor.state, &mut editor.app);
}

pub(super) fn position_field(editor: &mut Verification, field: &str, at: f32) {
    let (mut low, mut high) = (None, None);
    for _ in 0..12 {
        let tree = editor.tree();
        let remaining = rect(&tree, field).y - inspector_clip(&tree, field).unwrap().y - at;
        if remaining.abs() < 0.5 { break; }
        let before = editor.state.insp_scroll;
        if remaining > 0.0 { low = Some(before); } else { high = Some(before); }
        let distance = match (low, high) {
            (Some(low), Some(high)) => (low + high) * 0.5 - before,
            _ => remaining * 0.5,
        };
        scroll(editor, distance);
        if editor.state.insp_scroll == before { break; }
    }
}
