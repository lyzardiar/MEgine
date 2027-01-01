//! HDR intensity (EV) control bar shared by the Color Picker popovers.
use crate::color_picker::{apply_color, current_color};
use crate::kit;
use crate::state::{ColorTarget, EditorState};
use crate::theme_ext::pk;
use me_app::App;
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const MIN_EV: f32 = -4.0;
pub(crate) const MAX_EV: f32 = 8.0;
pub(crate) const EV_SLIDER: &str = "Slider_ColorHdrEv";
pub(crate) const EV_BUTTONS: [(&str, &str, f32); 4] = [
    ("ColorHdrEv_M1", "-1", -1.0),
    ("ColorHdrEv_0", "0 EV", 0.0),
    ("ColorHdrEv_P1", "+1", 1.0),
    ("ColorHdrEv_P2", "+2", 2.0),
];

/// Returns `true` when `target` supports HDR intensity (> 1.0 EV) editing.
/// `SpotLight::normalized()` clamps color to `[0.0, 1.0]` and uses `intensity` (0..10000), so `SpotColor` stays LDR.
pub(crate) fn is_hdr_target(target: Option<&ColorTarget>) -> bool {
    matches!(
        target,
        Some(
            ColorTarget::Emissive
                | ColorTarget::DirectionalColor
                | ColorTarget::LightColor(..)
                | ColorTarget::SunColor(_)
                | ColorTarget::Canvas(crate::canvas_color::CanvasColor::Light2D)
        )
    )
}

pub(crate) fn ev_from_rgb(rgb: [f32; 3]) -> f32 {
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    if !peak.is_finite() || peak <= 1e-6 {
        0.0
    } else {
        peak.log2().clamp(MIN_EV, MAX_EV)
    }
}

pub(crate) fn multiplier(rgb: [f32; 3]) -> f32 {
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    if peak.is_finite() { peak.max(0.0) } else { 0.0 }
}

pub(crate) fn normalize_rgb(rgb: [f32; 3]) -> [f32; 3] {
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    if peak > 1.0 {
        [rgb[0] / peak, rgb[1] / peak, rgb[2] / peak]
    } else {
        rgb.map(|c| c.clamp(0.0, 1.0))
    }
}

pub(crate) fn scale_to_ev(rgb: [f32; 3], target_ev: f32) -> [f32; 3] {
    let ev = target_ev.clamp(MIN_EV, MAX_EV);
    let gain = 2.0_f32.powf(ev);
    let base = {
        let peak = rgb[0].max(rgb[1]).max(rgb[2]);
        if peak <= 1e-6 {
            [1.0, 1.0, 1.0]
        } else {
            [rgb[0] / peak, rgb[1] / peak, rgb[2] / peak]
        }
    };
    base.map(|c| (c * gain).clamp(0.0, 65504.0))
}

pub(crate) fn format_badge(rgb: [f32; 3]) -> String {
    let peak = multiplier(rgb);
    if peak <= 1e-4 {
        return "0.0x".into();
    }
    let ev = ev_from_rgb(rgb);
    if (ev).abs() < 0.05 {
        format!("{peak:.1}x")
    } else {
        format!("{peak:.1}x ({ev:+.1} EV)")
    }
}

pub(crate) fn attach_ev_bar(tree: &mut UiTree, state: &EditorState, pop: UiNodeId, rgb: [f32; 3], width: f32) {
    let ev = ev_from_rgb(rgb);
    let gain = 2.0_f32.powf(ev);
    let hdr_row = kit::row(tree, "ColorPicker::hdrEvRow", 20.0, 4.0, [0.0; 2]);
    let ev_lbl = kit::text(tree, "ColorPicker::hdrEvLbl", "EV", 10.5, pk::INFO, FontKind::SansSemibold, Some(18.0));
    tree.add_child(hdr_row, ev_lbl);
    let track_w = (width - 96.0).max(40.0);
    let frac = ((ev - MIN_EV) / (MAX_EV - MIN_EV)).clamp(0.0, 1.0);
    let hit = tree.spawn(EV_SLIDER, WidgetKind::Panel, UiStyle { width: Some(track_w), height: Some(18.0), flex_shrink: 0.0, ..Default::default() });
    let bg = tree.spawn(format!("{EV_SLIDER}::bg"), WidgetKind::Panel, UiStyle {
        width: Some(track_w), height: Some(4.0), corner_radius: 2.0, fill_color: pk::INPUT_BORDER, absolute_pos: Some([0.0, 7.0]), ..Default::default()
    });
    let fill = tree.spawn(format!("{EV_SLIDER}::fill"), WidgetKind::Panel, UiStyle {
        width: Some((track_w * frac).max(2.0)), height: Some(4.0), corner_radius: 2.0, fill_color: pk::INFO, absolute_pos: Some([0.0, 7.0]), ..Default::default()
    });
    let th = tree.spawn(format!("{EV_SLIDER}::th"), WidgetKind::Panel, UiStyle {
        width: Some(11.0), height: Some(11.0), corner_radius: 5.5, fill_color: pk::HI,
        absolute_pos: Some([(track_w * frac - 5.5).clamp(0.0, track_w - 11.0), 3.5]), ..Default::default()
    });
    tree.add_child(hit, bg);
    tree.add_child(hit, fill);
    tree.add_child(hit, th);
    tree.add_child(hdr_row, hit);
    let readout = tree.spawn(format!("{EV_SLIDER}::v"), WidgetKind::Label { text: format!("{ev:+.1} EV ({gain:.1}x)"), font_size: 10.0 }, UiStyle {
        width: Some(68.0), height: Some(18.0), text_color: pk::INFO, text_align: TextAlign::Right, font: FontKind::Mono, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(hdr_row, readout);
    tree.add_child(pop, hdr_row);

    let btn_row = kit::row(tree, "ColorPicker::hdrEvBtns", 20.0, 4.0, [0.0; 2]);
    for (id, label, _) in EV_BUTTONS {
        let btn = crate::insp_widgets::compact_btn(tree, state, id, label, false, pk::TEXT);
        tree.set_style(btn, UiStyle { height: Some(19.0), font_size: 10.0, ..tree.get(btn).unwrap().style });
        tree.add_child(btn_row, btn);
    }
    tree.add_child(pop, btn_row);
}

pub(crate) fn is_hdr_target_in(state: &EditorState, app: &App) -> bool {
    match state.color_target.as_ref() {
        Some(ColorTarget::ScriptField { slot_id, field_name }) => {
            crate::inspector_panel::script_actions::is_hdr_color_field(state, app, *slot_id, field_name)
        }
        other => is_hdr_target(other),
    }
}

fn apply_hdr_rgb(state: &mut EditorState, app: &mut App, scaled: [f32; 3], alpha: f32) {
    if state.inspected_entities().len() > 1
        && state.color_target == Some(ColorTarget::Canvas(crate::canvas_color::CanvasColor::Light2D))
    {
        crate::inspector_actions::fields::edit_selection(state, app, crate::state::CompKind::Light2D, |v| {
            if let crate::inspector_actions::multi_components::Value::Light2D(l) = v {
                l.color = scaled;
            }
        });
        return;
    }
    let next = [scaled[0], scaled[1], scaled[2], alpha];
    if !crate::color_picker::apply_selection(app, state, next, [true, true, true, false]) {
        apply_color(app, state, next);
    }
}

pub(crate) fn slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if id != EV_SLIDER || !is_hdr_target_in(state, app) || !t.is_finite() {
        return false;
    }
    let cur = current_color(app, state);
    let ev = MIN_EV + t.clamp(0.0, 1.0) * (MAX_EV - MIN_EV);
    let scaled = scale_to_ev([cur[0], cur[1], cur[2]], ev);
    apply_hdr_rgb(state, app, scaled, cur[3]);
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(&(_, _, delta_or_zero)) = EV_BUTTONS.iter().find(|&&(id, _, _)| id == name) else {
        return false;
    };
    if !is_hdr_target_in(state, app) {
        return true;
    }
    let cur = current_color(app, state);
    let target_ev = if name == "ColorHdrEv_0" {
        0.0
    } else {
        ev_from_rgb([cur[0], cur[1], cur[2]]) + delta_or_zero
    };
    let scaled = scale_to_ev([cur[0], cur[1], cur[2]], target_ev);
    apply_hdr_rgb(state, app, scaled, cur[3]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_ev_helpers_round_trip_and_format() {
        assert!((ev_from_rgb([2.0, 1.0, 0.5]) - 1.0).abs() < 1e-4);
        assert_eq!(scale_to_ev([1.0, 0.5, 0.25], 2.0), [4.0, 2.0, 1.0]);
        assert_eq!(scale_to_ev([0.0, 0.0, 0.0], 1.0), [2.0, 2.0, 2.0]);
        assert_eq!(normalize_rgb([4.0, 2.0, 0.0]), [1.0, 0.5, 0.0]);
        assert_eq!(format_badge([0.0, 0.0, 0.0]), "0.0x");
        assert_eq!(format_badge([1.0, 0.2, 0.0]), "1.0x");
        assert_eq!(format_badge([2.0, 0.5, 0.0]), "2.0x (+1.0 EV)");
    }

    #[test]
    fn hdr_enabled_for_lights_and_disabled_for_ldr_targets() {
        let e = me_ecs::Entity::from_bits(1);
        assert!(is_hdr_target(Some(&ColorTarget::Emissive)));
        assert!(is_hdr_target(Some(&ColorTarget::DirectionalColor)));
        assert!(!is_hdr_target(Some(&ColorTarget::SpotColor)));
        assert!(is_hdr_target(Some(&ColorTarget::LightColor(e, crate::inspector_actions::light3d::LightKind::Point))));
        assert!(is_hdr_target(Some(&ColorTarget::LightColor(e, crate::inspector_actions::light3d::LightKind::Directional))));
        assert!(is_hdr_target(Some(&ColorTarget::SunColor(e))));
        assert!(is_hdr_target(Some(&ColorTarget::Canvas(crate::canvas_color::CanvasColor::Light2D))));

        assert!(!is_hdr_target(Some(&ColorTarget::BaseColor)));
        assert!(!is_hdr_target(Some(&ColorTarget::CameraClear(e))));
        assert!(!is_hdr_target(Some(&ColorTarget::SkyColor(e))));
        assert!(!is_hdr_target(Some(&ColorTarget::FogColor)));
        assert!(!is_hdr_target(Some(&ColorTarget::Canvas(crate::canvas_color::CanvasColor::Sprite))));
        assert!(!is_hdr_target(None));
    }

    #[test]
    fn hdr_ev_applies_to_multi_selected_lights_and_ev_button_keeps_picker_open() {
        use crate::selection::Selection;
        use crate::state::OpenMenu;
        use me_ecs::LocalTransform;
        use me_render::{DirectionalLight, Light2D, PointLight};

        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();

        // Directional lights
        let d0 = app.world.spawn((LocalTransform::IDENTITY, DirectionalLight { color: [1.0, 0.5, 0.25], ..Default::default() })).id();
        let d1 = app.world.spawn((LocalTransform::IDENTITY, DirectionalLight { color: [1.0, 0.5, 0.25], ..Default::default() })).id();
        state.select_entities(Selection::group(vec![d0, d1]), &app);
        state.color_target = Some(ColorTarget::DirectionalColor);
        state.open_menu = OpenMenu::ColorPicker;
        assert!(command("ColorHdrEv_P1", &mut state, &mut app));
        assert_eq!(app.world.get::<DirectionalLight>(d0).unwrap().color, [2.0, 1.0, 0.5]);
        assert_eq!(app.world.get::<DirectionalLight>(d1).unwrap().color, [2.0, 1.0, 0.5]);

        // Point lights
        let p0 = app.world.spawn((LocalTransform::IDENTITY, PointLight { color: [1.0, 0.5, 0.0], ..Default::default() })).id();
        let p1 = app.world.spawn((LocalTransform::IDENTITY, PointLight { color: [1.0, 0.5, 0.0], ..Default::default() })).id();
        state.select_entities(Selection::group(vec![p0, p1]), &app);
        state.color_target = Some(ColorTarget::LightColor(p0, crate::inspector_actions::light3d::LightKind::Point));
        assert!(command("ColorHdrEv_P2", &mut state, &mut app));
        assert_eq!(app.world.get::<PointLight>(p0).unwrap().color, [4.0, 2.0, 0.0]);
        assert_eq!(app.world.get::<PointLight>(p1).unwrap().color, [4.0, 2.0, 0.0]);

        // EV slider on multi-selected Directional lights
        state.select_entities(Selection::group(vec![d0, d1]), &app);
        state.color_target = Some(ColorTarget::DirectionalColor);
        assert!(slider(EV_SLIDER, (2.0 - MIN_EV) / (MAX_EV - MIN_EV), &mut state, &mut app));
        for e in [d0, d1] {
            let c = app.world.get::<DirectionalLight>(e).unwrap().color;
            assert!((c[0] - 4.0).abs() < 1e-3);
            assert!((c[1] - 2.0).abs() < 1e-3);
            assert!((c[2] - 1.0).abs() < 1e-3);
        }

        // Light2D multi-select
        let l0 = app.world.spawn((LocalTransform::IDENTITY, Light2D { color: [1.0, 0.25, 0.5], ..Default::default() })).id();
        let l1 = app.world.spawn((LocalTransform::IDENTITY, Light2D { color: [1.0, 0.25, 0.5], ..Default::default() })).id();
        state.select_entities(Selection::group(vec![l0, l1]), &app);
        state.color_target = Some(ColorTarget::Canvas(crate::canvas_color::CanvasColor::Light2D));
        assert!(command("ColorHdrEv_P1", &mut state, &mut app));
        assert_eq!(app.world.get::<Light2D>(l0).unwrap().color, [2.0, 0.5, 1.0]);
        assert_eq!(app.world.get::<Light2D>(l1).unwrap().color, [2.0, 0.5, 1.0]);

        // P2-3: Clicking ColorHdrEv_P1 on a 3D PointLight keeps ColorPicker open.
        let p_single = app.world.spawn((LocalTransform::IDENTITY, PointLight { color: [1.0, 1.0, 1.0], ..Default::default() })).id();
        state.select_entity(Some(p_single), &app);
        state.canvas_color_owner = None;
        state.skin_ui.mesh_menu_owner = None;
        state.color_target = Some(ColorTarget::LightColor(p_single, crate::inspector_actions::light3d::LightKind::Point));
        state.open_menu = OpenMenu::ColorPicker;
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(400.0), height: Some(300.0), ..Default::default() });
        tree.set_root(root);
        let pop = tree.spawn("ColorPickerPopover", WidgetKind::Panel, UiStyle { width: Some(256.0), height: Some(200.0), popup: true, ..Default::default() });
        tree.add_child(root, pop);
        let btn = tree.spawn("ColorHdrEv_P1", WidgetKind::Button { label: "+1".into(), hovered: false, pressed: false }, UiStyle { width: Some(60.0), height: Some(24.0), ..Default::default() });
        tree.add_child(pop, btn);
        tree.compute_layout(400.0, 300.0);
        let mut controls = crate::controls::EditorInputController::default();
        controls.handle_cursor_moved(30.0, 12.0, Some(&tree), &mut state, &mut app);
        controls.handle_mouse_button(winit::event::MouseButton::Left, winit::event::ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert_eq!(state.open_menu, OpenMenu::ColorPicker);
        assert_eq!(app.world.get::<PointLight>(p_single).unwrap().color, [2.0, 2.0, 2.0]);
    }
}
