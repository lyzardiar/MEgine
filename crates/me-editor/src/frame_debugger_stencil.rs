use super::{Attachment, Button, active, button, hex, node, pk};
use crate::{kit, state::EditorState};
use me_render::frame_debugger::CANVAS_STENCIL_PALETTE;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree};

pub(super) fn tab(tree: &mut UiTree, row: UiNodeId, state: &EditorState) {
    let fd = &state.tools.frame_dbg;
    let mode = if fd.attachment(Attachment::Stencil).is_some() { active(fd.options.attachment == Attachment::Stencil) } else { Button::Disabled };
    button(tree, row, "Tab_FdAttachStencil", "Stencil", 49.0, mode, state);
}

pub(super) fn legend(tree: &mut UiTree, parent: UiNodeId) {
    let legend = node(tree, parent, "FdStencilLegend", UiStyle { direction: FlexDir::Row, gap: 4.0, ..Default::default() });
    for (depth, rgb) in CANVAS_STENCIL_PALETTE.into_iter().enumerate() {
        let id = format!("FdStencilLegend::{depth}");
        let entry = node(tree, legend, &id, UiStyle { width: Some(14.0), align_items: Some(Align::Center), gap: 0.0, ..Default::default() });
        node(tree, entry, format!("{id}::Swatch"), UiStyle { width: Some(14.0), height: Some(4.0), fill_color: hex(rgb), corner_radius: 0.0, ..Default::default() });
        let label = kit::text(tree, format!("{id}::Label"), &depth.to_string(), 11.0, pk::TEXT, FontKind::Mono, None);
        tree.add_child(entry, label);
    }
}
