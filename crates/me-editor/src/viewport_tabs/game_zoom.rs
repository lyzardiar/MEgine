//! Game View zoom multiplier presets (`Fit / 0.5× / 1× / 1.5× / 2×`).

use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::{UiNodeId, UiTree};

pub(crate) const CMD_CYCLE: &str = "GameZoomBtn";
const STEPS: [f32; 4] = [1.0, 0.5, 1.5, 2.0];

pub(crate) fn label(zoom: f32) -> &'static str {
    if (zoom - 0.5).abs() < 0.01 {
        "0.5×"
    } else if (zoom - 1.5).abs() < 0.01 {
        "1.5×"
    } else if (zoom - 2.0).abs() < 0.01 {
        "2×"
    } else {
        "Fit"
    }
}

pub(crate) fn cycle(state: &mut EditorState) {
    let idx = STEPS.iter().position(|&v| (state.game_zoom - v).abs() < 0.01).unwrap_or(0);
    state.game_zoom = STEPS[(idx + 1) % STEPS.len()];
}

pub(crate) fn apply_zoom(size: [f32; 2], zoom: f32) -> [f32; 2] {
    if !zoom.is_finite() || zoom <= 0.0 || (zoom - 1.0).abs() < 0.001 {
        return size;
    }
    [(size[0] * zoom).round().max(1.0), (size[1] * zoom).round().max(1.0)]
}

pub(crate) fn toolbar_button(tree: &mut UiTree, state: &EditorState) -> UiNodeId {
    let active = (state.game_zoom - 1.0).abs() >= 0.01;
    let btn = kit::text_btn(tree, state, CMD_CYCLE, None, label(state.game_zoom), false, 22.0, false, active, if active { pk::WHITE } else { pk::TEXT });
    tree.get_mut(btn).unwrap().accessible_label = Some(format!("Game view zoom: {}", label(state.game_zoom)));
    btn
}
