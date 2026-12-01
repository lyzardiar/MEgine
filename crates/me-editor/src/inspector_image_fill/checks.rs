//! Static box checks shared with the Canvas Image Fill acceptance fixture.

use super::actions;
use crate::workspace::find_rect;
use me_ui::UiTree;
use me_ui::rect_layout::intersect_rect;

/// Check an expanded Filled Image inspector at its authored panel width.
#[allow(dead_code)] // The separate headless Canvas Image Fill fixture calls this entry.
pub(crate) fn validate_layout(tree: &UiTree, width: f32) -> Result<(), String> {
    let bounds = find_rect(tree, "InspectorBody").ok_or("InspectorBody absent")?;
    let slider = find_rect(tree, actions::SLIDER).ok_or("Fill Amount slider absent")?;
    let amount = find_rect(tree, actions::NUMBER).ok_or("Fill Amount input absent")?;
    if width < 260.0 {
        if amount.width != 64.0 || slider.width < 168.0 || slider.y < amount.y + amount.height { return Err(format!("Narrow Fill Amount layout: {slider:?}, {amount:?}")); }
    } else if slider.x + slider.width > amount.x || (slider.y - amount.y).abs() > 4.0 {
        return Err(format!("Wide Fill Amount layout: {slider:?}, {amount:?}"));
    }
    let controls: Vec<_> = tree.iter().filter(|(_, node)| actions::is_control(&node.name) || matches!(node.name.as_str(), actions::NUMBER | "CanvasEdit_UiImageRadius"))
        .map(|(_, node)| (node.name.as_str(), node.computed_rect)).collect();
    for (i, &(name, rect)) in controls.iter().enumerate() {
        if rect.width < 20.0 || rect.height < 20.0 || rect.x < bounds.x || rect.x + rect.width > bounds.x + bounds.width {
            return Err(format!("Control outside Inspector or too small: {name} {rect:?} (body {bounds:?})"));
        }
        for &(other, peer) in &controls[i + 1..] {
            if intersect_rect(rect, peer).is_some() { return Err(format!("Controls overlap: {name} {rect:?}, {other} {peer:?}")); }
        }
    }
    Ok(())
}
