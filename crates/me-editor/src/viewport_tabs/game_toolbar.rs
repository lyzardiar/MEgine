//! Unity-aligned flat Game View toolbar.

use super::{GAME_BAR_H, canvas_warnings};
use crate::game_input::GamePixelStatus;
use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

fn style_flat_bar_btn(tree: &mut UiTree, state: &EditorState, id: UiNodeId, name: &str, active: bool) {
    let mut style = tree.get(id).unwrap().style.clone();
    style.corner_radius = 2.0;
    if active {
        style.fill_color = pk::PRESSED;
        style.border_width = 1.0;
        style.border_color = pk::LINE;
        tree.set_style(id, style);
        let children = tree.get(id).unwrap().children.clone();
        for child in children {
            if let Some(node) = tree.get_mut(child) {
                node.style.text_color = pk::WHITE;
            }
        }
    } else {
        style.fill_color = if state.hovered == name { pk::HOVER } else { pk::CLEAR };
        style.border_width = 0.0;
        style.border_color = pk::CLEAR;
        tree.set_style(id, style);
    }
}

pub(crate) fn build_game_toolbar(
    tree: &mut UiTree,
    state: &EditorState,
    pixel: GamePixelStatus,
    width: f32,
    hidden: usize,
    lit: bool,
) -> UiNodeId {
    let has_pixel_status = pixel != GamePixelStatus::Disabled;
    let narrow = width < 360.0 || hidden > 0 && width < 560.0;
    let tight = width < 250.0 && has_pixel_status;
    let dense_diagnostics = width < 240.0 || width < 300.0 && hidden > 0;
    let gap = if dense_diagnostics { 2.0 } else if tight { 3.0 } else if narrow { 4.0 } else if hidden > 0 && width < 440.0 { 5.0 } else { 6.0 };
    let padding = if tight || dense_diagnostics { [6.0, 6.0] } else { [8.0, 8.0] };
    let bar = kit::row(tree, "GameToolbar", GAME_BAR_H, gap, padding);
    tree.get_mut(bar).unwrap().style.fill_color = pk::SUB_BAR;
    let size_label;
    let label = match state.game_aspect {
        crate::state::GameAspect::Fixed(_) if narrow => "Fixed",
        crate::state::GameAspect::Fixed([w, h]) => { size_label = format!("{w}×{h}"); size_label.as_str() }
        crate::state::GameAspect::Free if narrow => "Free",
        other => other.label(),
    };
    let aspect_open = state.open_menu == OpenMenu::GameAspect;
    let aspect = if dense_diagnostics && hidden > 0 {
        let button = kit::icon_btn(tree, state, "GameAspectBtn", ic::SQUARE_DASHED, 22.0, 13.0, aspect_open, pk::HI);
        tree.get_mut(button).unwrap().accessible_label = Some(format!("Game aspect: {label}"));
        button
    } else {
        kit::text_btn(tree, state, "GameAspectBtn", None, label, !dense_diagnostics, 22.0, false, aspect_open, pk::HI)
    };
    style_flat_bar_btn(tree, state, aspect, "GameAspectBtn", aspect_open);
    if let crate::state::GameAspect::Fixed([w, h]) = state.game_aspect {
        tree.get_mut(aspect).unwrap().accessible_label = Some(format!("Game resolution {w} × {h} pixels"));
    }
    let locale = crate::localization_preview::toolbar(tree, state, width, true);
    let action_labels = ["Maximize On Play", "Mute Audio", "Stats", "Gizmos"];
    let full_diagnostic = (hidden > 0).then(|| format!("⚠ {hidden} Canvas Hidden"));
    let zoom_btn = (width >= 660.0).then(|| super::game_zoom::toolbar_button(tree, state));
    if let Some(zoom) = zoom_btn {
        let active = (state.game_zoom - 1.0).abs() >= 0.01;
        style_flat_bar_btn(tree, state, zoom, super::game_zoom::CMD_CYCLE, active);
    }
    let fixed_width = |id| tree.get(id).unwrap().style.width.unwrap_or(0.0);
    let aspect_w = fixed_width(aspect);
    let zoom_w = zoom_btn.map_or(0.0, |id| fixed_width(id) + gap);
    // Display, aspect, locale and spacer add three gaps to the action buttons' count.
    let full_gaps = action_labels.len() + 3 + usize::from(full_diagnostic.is_some());
    let full_width = padding.iter().sum::<f32>() + gap * full_gaps as f32
        + kit::text_btn_width("Camera", false, true) + aspect_w + fixed_width(locale) + zoom_w
        + action_labels.iter().map(|label| kit::text_btn_width(label, false, false)).sum::<f32>()
        + full_diagnostic.as_deref().map_or(0.0, |label| kit::text_btn_width(label, false, false));
    let pixel_labels = (has_pixel_status && (hidden == 0 || width >= 380.0)).then(|| match pixel {
        GamePixelStatus::Active(layout) => {
            let prefix = if layout.crop() != [0; 4] { "Crop " } else { "" };
            (format!("Pixel Perfect · {} {}×", pixel.label(), layout.scale), format!("{prefix}{}×", layout.scale), pk::IC_CANVAS)
        }
        GamePixelStatus::Unavailable(_) => (pixel.label().into(), if dense_diagnostics { "PP error" } else { "PP unavailable" }.into(), pk::WARN),
        GamePixelStatus::NoCamera => (pixel.label().into(), "No camera".into(), pk::WARN),
        GamePixelStatus::Paused => (pixel.label().into(), "Paused".into(), pk::MUTED),
        GamePixelStatus::Disabled => unreachable!(),
    });
    let reserve = pixel_labels.as_ref().map_or(0.0, |(_, short, _)| kit::measure(short, 11.0, FontKind::SansSemibold) + 2.0 + gap);
    let show_display = width >= if hidden == 0 { 660.0 } else if has_pixel_status { 720.0 } else { 640.0 };
    let compact = !show_display || width < full_width + reserve;
    if show_display && !compact {
        let disp_open = state.open_menu == OpenMenu::GameCamera;
        let disp = kit::text_btn(tree, state, "GameDisplayLbl", None, "Camera", true, 22.0, false, disp_open, pk::HI);
        style_flat_bar_btn(tree, state, disp, "GameDisplayLbl", disp_open);
        tree.get_mut(disp).unwrap().accessible_label = Some("Game preview camera".into());
        tree.add_child(bar, disp);
    }
    tree.add_child(bar, aspect);
    if let Some(zoom) = zoom_btn {
        tree.add_child(bar, zoom);
    }
    tree.add_child(bar, locale);
    if let Some(full) = full_diagnostic {
        let caption = if width < 440.0 { format!("⚠ {hidden}") } else if compact { format!("⚠ {hidden} Hidden") } else { full };
        let showing = state.open_menu == OpenMenu::GameCanvasWarnings;
        let badge = if dense_diagnostics {
            kit::icon_btn(tree, state, canvas_warnings::BADGE, ic::TRIANGLE_ALERT, 22.0, 13.0, showing, pk::WARN)
        } else {
            kit::text_btn(tree, state, canvas_warnings::BADGE, None, &caption, false, 22.0, false, showing, pk::WARN)
        };
        let node = tree.get_mut(badge).unwrap();
        node.style.corner_radius = 2.0;
        if showing {
            node.style.fill_color = pk::PRESSED;
            node.style.border_width = 1.0;
            node.style.border_color = pk::WARN;
        } else {
            node.style.fill_color = if state.hovered == canvas_warnings::BADGE { pk::HOVER } else { pk::CLEAR };
            node.style.border_width = 0.0;
            node.style.border_color = pk::CLEAR;
        }
        node.accessible_label = Some(if hidden == 1 { "Locate hidden Canvas".into() }
            else { format!("Choose among {hidden} hidden Canvases") });
        if narrow && !dense_diagnostics {
            let mut style = node.style.clone();
            style.flex_shrink = 2.0;
            tree.set_style(badge, style);
        }
        tree.add_child(bar, badge);
    }
    let leading = &tree.get(bar).unwrap().children;
    let fixed = leading.iter().map(|&id| tree.get(id).unwrap().style.width.unwrap_or(0.0)).sum::<f32>() + padding.iter().sum::<f32>() + gap * (leading.len() + action_labels.len()) as f32;
    let short_actions = 22.0 + ["Max", "Stats", "Gizmos"].iter().map(|s| kit::text_btn_width(s, false, false)).sum::<f32>();
    let icon_actions = width < 440.0 || compact && fixed + short_actions + reserve > width;
    let actions = [
        ("GameMaxOnPlayBtn", if compact { "Max" } else { action_labels[0] }, icon_actions.then_some(ic::MAXIMIZE_2), state.game_maximize_on_play),
        ("GameMuteBtn", action_labels[1], compact.then_some(ic::BELL), state.game_mute_audio),
        ("GameStatsBtn", action_labels[2], icon_actions.then_some(ic::ACTIVITY), state.game_show_stats),
        ("GameGizmosBtn", action_labels[3], icon_actions.then_some(ic::EYE), state.game_show_gizmos),
    ].into_iter().map(|(id, label, icon, active)| {
        let color = if active { pk::WHITE } else { pk::TEXT };
        let button = if let Some(icon) = icon {
            let button = kit::icon_btn(tree, state, id, icon, 22.0, 13.0, active, color);
            tree.get_mut(button).unwrap().accessible_label = Some(match id {
                "GameMaxOnPlayBtn" => "Maximize On Play", "GameMuteBtn" => "Mute Audio",
                "GameStatsBtn" => "Stats", _ => "Gizmos",
            }.into());
            button
        } else {
            kit::text_btn(tree, state, id, None, label, false, 22.0, false, active, color)
        };
        style_flat_bar_btn(tree, state, button, id, active);
        button
    }).collect::<Vec<_>>();
    if lit && let GamePixelStatus::Active(layout) = pixel { state.lighting_game_tooltip.set(Some(layout.reference_resolution)); }
    if let Some((full, short, color)) = pixel_labels {
        let actions_width = actions.iter().map(|&id| tree.get(id).unwrap().style.width.unwrap_or(0.0)).sum::<f32>();
        let available = width - fixed - actions_width - gap;
        let compact_pixel = width < if hidden > 0 { 720.0 } else { 520.0 };
        if let Some(caption) = [(!compact_pixel).then_some(full.as_str()), Some(short.as_str())].into_iter().flatten()
            .find(|caption| kit::measure(caption, 11.0, FontKind::SansSemibold) + 2.0 <= available) {
            let label = kit::text(tree, "GamePixelPerfectStatus", caption, 11.0, color, FontKind::SansSemibold, None);
            tree.add_child(bar, label);
        }
    }
    let sp = kit::spacer(tree, "GameToolbar::sp");
    tree.add_child(bar, sp);
    for button in actions { tree.add_child(bar, button); }
    bar
}
