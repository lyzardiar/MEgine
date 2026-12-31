//! Editor Lighting → Post-Processing UI sections for Color Grading and Vignette.

use crate::insp_widgets::{checkbox_row, component_header, section_body, slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::tool_state::ToolWindowState;
use me_app::App;
use me_render::{ColorGradingSettings, VignetteSettings};
use me_ui::icons::lucide as ic;
use me_ui::{UiNodeId, UiTree};

/// Appends the `Color Grading` and `Vignette` collapsible sections under the Post-Processing tab.
pub fn build_color_grading_and_vignette_sections(
    tree: &mut UiTree,
    body: UiNodeId,
    _app: &App,
    state: &EditorState,
) {
    let cg = state.tools.color_grading;
    let vig = state.tools.vignette;

    let open_cg = !state.tools.light_folded.contains("PostSec_ColorGrading");
    component_header(
        tree,
        state,
        body,
        "PostSec_ColorGrading",
        Some((ic::SUN, pk::ACCENT)),
        "Color Grading",
        open_cg,
        None,
    );
    if open_cg {
        let sec = section_body(tree, "PostColorGradingBody");
        checkbox_row(tree, sec, "LightColorGradingToggle", "Color Grading Enabled", cg.enabled);
        slider_row(tree, sec, "Slider_ColorTemp", "Temperature", cg.temperature, -1.0, 1.0);
        slider_row(tree, sec, "Slider_ColorTint", "Tint", cg.tint, -1.0, 1.0);
        slider_row(tree, sec, "Slider_ColorContrast", "Contrast", cg.contrast, -1.0, 1.0);
        slider_row(tree, sec, "Slider_ColorSaturation", "Saturation", cg.saturation, -1.0, 1.0);
        let rst = kit::text_btn(
            tree,
            state,
            "ResetColorGradingBtn",
            Some(ic::ROTATE_CCW),
            "Reset Color Grading",
            false,
            24.0,
            true,
            false,
            pk::TEXT,
        );
        tree.add_child(sec, rst);
        tree.add_child(body, sec);
    }

    let open_vig = !state.tools.light_folded.contains("PostSec_Vignette");
    component_header(
        tree,
        state,
        body,
        "PostSec_Vignette",
        Some((ic::SPARKLES, pk::PINK)),
        "Vignette",
        open_vig,
        None,
    );
    if open_vig {
        let sec = section_body(tree, "PostVignetteBody");
        checkbox_row(tree, sec, "LightVignetteToggle", "Vignette Enabled", vig.enabled);
        slider_row(tree, sec, "Slider_VignetteIntensity", "Intensity", vig.intensity, 0.0, 1.0);
        slider_row(tree, sec, "Slider_VignetteSmoothness", "Smoothness", vig.smoothness, 0.01, 1.0);
        slider_row(tree, sec, "Slider_VignetteRoundness", "Roundness", vig.roundness, 0.0, 1.0);
        let rst = kit::text_btn(
            tree,
            state,
            "ResetVignetteBtn",
            Some(ic::ROTATE_CCW),
            "Reset Vignette",
            false,
            24.0,
            true,
            false,
            pk::TEXT,
        );
        tree.add_child(sec, rst);
        tree.add_child(body, sec);
    }
}

/// Applies normalized (`0.0..=1.0`) slider drag updates for Color Grading and Vignette controls.
pub fn apply_slider_to_tools(id: &str, t: f32, tools: &mut ToolWindowState) -> bool {
    let t = t.clamp(0.0, 1.0);
    match id {
        "Slider_ColorTemp" => tools.color_grading.temperature = -1.0 + t * 2.0,
        "Slider_ColorTint" => tools.color_grading.tint = -1.0 + t * 2.0,
        "Slider_ColorContrast" => tools.color_grading.contrast = -1.0 + t * 2.0,
        "Slider_ColorSaturation" => tools.color_grading.saturation = -1.0 + t * 2.0,
        "Slider_VignetteIntensity" => tools.vignette.intensity = t,
        "Slider_VignetteSmoothness" => tools.vignette.smoothness = 0.01 + t * 0.99,
        "Slider_VignetteRoundness" => tools.vignette.roundness = t,
        _ => return false,
    }
    tools.color_grading = tools.color_grading.validated();
    tools.vignette = tools.vignette.validated();
    true
}

/// Handles toggle and reset button commands for Color Grading and Vignette controls.
pub fn handle_command_on_tools(name: &str, tools: &mut ToolWindowState) -> bool {
    match name {
        "LightColorGradingToggle" => tools.color_grading.enabled = !tools.color_grading.enabled,
        "ResetColorGradingBtn" => tools.color_grading = ColorGradingSettings::default(),
        "LightVignetteToggle" => tools.vignette.enabled = !tools.vignette.enabled,
        "ResetVignetteBtn" => tools.vignette = VignetteSettings::default(),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview_lighting::{command, slider, viewport_environment};

    #[test]
    fn color_grading_and_vignette_slider_and_command_handlers_update_scene_env() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();

        assert!(command(&mut state, &mut app, "LightColorGradingToggle"));
        assert!(viewport_environment(&state).color_grading.enabled);
        assert!(slider(&mut state, &mut app, "Slider_ColorTemp", 0.75));
        assert!((viewport_environment(&state).color_grading.temperature - 0.5).abs() < 1e-5);
        assert!(slider(&mut state, &mut app, "Slider_ColorSaturation", 0.0));
        assert_eq!(viewport_environment(&state).color_grading.saturation, -1.0);
        assert!(command(&mut state, &mut app, "ResetColorGradingBtn"));
        assert_eq!(viewport_environment(&state).color_grading, ColorGradingSettings::default());

        assert!(command(&mut state, &mut app, "LightVignetteToggle"));
        assert!(slider(&mut state, &mut app, "Slider_VignetteIntensity", 0.6));
        assert!(slider(&mut state, &mut app, "Slider_VignetteSmoothness", 0.0));
        assert_eq!(viewport_environment(&state).vignette.smoothness, 0.01);
        assert!(command(&mut state, &mut app, "ResetVignetteBtn"));
        assert_eq!(viewport_environment(&state).vignette, VignetteSettings::default());

        assert!(!apply_slider_to_tools("Slider_Unknown", 0.5, &mut state.tools));
        assert!(!handle_command_on_tools("UnknownBtn", &mut state.tools));
    }
}
