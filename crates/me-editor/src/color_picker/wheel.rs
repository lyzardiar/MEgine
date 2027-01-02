//! Canvas color picker. Keep the last hue when an RGB edit produces grey or black.
use super::*;
use crate::canvas_color::CanvasColor;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::OpenMenu;
use me_ui::icons::lucide as ic;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

mod numeric;
mod palette;
use numeric::{Draft, Edit, Mode};
pub(crate) use numeric::rgb;
use palette::{PAGE_SIZE, Palette};

const OWNED_HEADER: &str = "ColorPicker::owned_header:";
const DISCARD: &str = "ColorDiscardClose";
const TRACKS: [&str; 4] = ["Slider_ColorR", "Slider_ColorG", "Slider_ColorB", "Slider_ColorA"];
const FIELDS: [&str; 5] = ["ColorValueR", "ColorValueG", "ColorValueB", "ColorValueA", "ColorHex"];

#[derive(Default)]
pub(crate) struct Wheel {
    hue: f32,
    saturation: f32,
    drag: Option<(Drag, UiRect)>,
    drag_hdr_gain: Option<f32>,
    draft: Option<Draft>,
    selection_drag: Option<UiRect>,
    sampling: bool,
    mode: Mode,
    palette: Palette,
    notice: Option<&'static str>,
    ime_preedit: String,
    ime_preedit_cursor: Option<(usize, usize)>,
    pub(super) generation: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drag { Hue, Square, Channel(usize), HdrEv }

pub(crate) fn active(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::ColorPicker
        && state.color_target.as_ref().is_some_and(|target| {
            !matches!(
                target,
                ColorTarget::GraphicEffect(_)
                    | ColorTarget::ImageGradient(_)
                    | ColorTarget::Trail(_)
                    | ColorTarget::LineRenderer2D
                    | ColorTarget::ParticleStart
                    | ColorTarget::ParticleGradient
                    | ColorTarget::Canvas(CanvasColor::RawImage)
            )
        })
}

pub(crate) fn contains_point(tree: &UiTree, cursor: [f32; 2]) -> bool {
    ["ColorPickerPopover", "ColorWheelPopover"].iter().any(|name| {
        find_named_rect(tree, name).is_some_and(|rect| rect.contains(cursor[0], cursor[1]))
    })
}

fn display_color(app: &App, state: &EditorState) -> [f32; 4] {
    let raw = current_color(app, state);
    if super::hdr::is_hdr_target_in(state, app) {
        let rgb = if let Some(gain) = state.color_wheel.drag_hdr_gain.filter(|g| g.is_finite() && *g > 1.0) {
            [
                (raw[0] / gain).clamp(0.0, 1.0),
                (raw[1] / gain).clamp(0.0, 1.0),
                (raw[2] / gain).clamp(0.0, 1.0),
            ]
        } else {
            super::hdr::normalize_rgb([raw[0], raw[1], raw[2]])
        };
        [rgb[0], rgb[1], rgb[2], raw[3]]
    } else {
        raw
    }
}

pub(crate) fn gpu_display_color(app: &App, state: &EditorState) -> [f32; 4] {
    display_color(app, state)
}

fn hex_rgb([r, g, b, _]: [f32; 4]) -> String {
    let to_u8 = |v: f32| (255.0 * v.clamp(0.0, 1.0)).round() as u8;
    format!("#{:02X}{:02X}{:02X}", to_u8(r), to_u8(g), to_u8(b))
}

fn scale_with_hdr_peak(peak: f32, edited: [f32; 4], hdr_enabled: bool) -> [f32; 4] {
    if !hdr_enabled {
        return edited;
    }
    if peak.is_finite() && peak > 1.0 {
        [edited[0] * peak, edited[1] * peak, edited[2] * peak, edited[3]]
    } else {
        edited
    }
}

fn title_for_target(target: Option<&ColorTarget>) -> &'static str {
    match target {
        Some(ColorTarget::BaseColor) => "Color · Base Color",
        Some(ColorTarget::Emissive) => "Color · Emissive",
        Some(ColorTarget::LightColor(..) | ColorTarget::DirectionalColor | ColorTarget::SpotColor) => "Color · Light",
        Some(ColorTarget::CameraClear(_)) => "Color · Camera Clear",
        Some(ColorTarget::SunColor(_)) => "Color · Sun Light",
        Some(ColorTarget::SkyColor(_)) => "Color · Game Clear",
        Some(ColorTarget::FogColor) => "Color · Fog",
        Some(ColorTarget::Canvas(CanvasColor::Light2D)) => "Color · Light 2D",
        Some(ColorTarget::Timeline2dRgb) => "Color · Timeline RGB",
        Some(ColorTarget::RuleTileTint) => "Color · Rule Tile",
        Some(ColorTarget::TileTint) => "Color · Tile Tint",
        Some(ColorTarget::ScriptField { .. }) => "Color · Script",
        _ => "Color",
    }
}

pub(crate) fn ime_field(state: &EditorState) -> Option<usize> {
    active(state).then(|| state.color_wheel.draft.as_ref().map(|d| d.channel)).flatten()
}

pub(crate) fn ime_anchor(tree: &UiTree, state: &EditorState) -> Option<[f32; 4]> {
    let id = FIELDS.get(ime_field(state)?)?;
    let rect = find_named_rect(tree, &format!("{id}::caret")).or_else(|| find_named_rect(tree, id))?;
    Some([rect.x, rect.y, rect.width, rect.height])
}

impl Wheel {
    fn field_error(&self, color: [f32; 4]) -> Option<&'static str> {
        self.draft.as_ref()?.parse(self.mode, color, self.hsv(color)).err()
    }

    pub(crate) fn set_ime_preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        self.ime_preedit = text;
        self.ime_preedit_cursor = cursor;
    }

    pub(crate) fn clear_ime(&mut self) {
        self.ime_preedit.clear();
        self.ime_preedit_cursor = None;
    }

    pub(crate) fn commit_ime(&mut self, text: &str) {
        self.clear_ime();
        if let Some(draft) = &mut self.draft {
            draft.insert(text);
        }
    }

    pub(crate) fn reset_interaction(&mut self) {
        self.hue = 0.0;
        self.saturation = 0.0;
        self.drag = None;
        self.drag_hdr_gain = None;
        self.draft = None;
        self.selection_drag = None;
        self.sampling = false;
        self.notice = None;
        self.clear_ime();
        self.palette.clear_selection();
    }

    pub(crate) fn hsv_tracks(&self) -> bool { self.mode == Mode::Hsv }

    pub(crate) fn hsv(&self, color: [f32; 4]) -> [f32; 3] {
        Self::rgb_to_hsv(color, [self.hue, self.saturation, 0.0])
    }

    pub(crate) fn rgb_to_hsv([r,g,b,_]: [f32; 4], [hue,saturation,_]: [f32; 3]) -> [f32; 3] {
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        let h = if d <= 1e-6 { hue } else {
            let sector = if v == r { (g - b) / d } else if v == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
            (sector / 6.0).rem_euclid(1.0)
        };
        [h, if v <= 1e-6 { saturation } else { d / v }, v]
    }
}

fn apply(state: &mut EditorState, app: &mut App, color: [f32; 4], channels: [bool; 4]) {
    let raw = current_color(app, state);
    let hdr_enabled = super::hdr::is_hdr_target_in(state, app);
    if hdr_enabled && state.inspected_entities().len() > 1 && !crate::asset_db::material_inspector::active(state) {
        let active_peak = state.color_wheel.drag_hdr_gain.unwrap_or_else(|| raw[0].max(raw[1]).max(raw[2]));
        let active_scaled = scale_with_hdr_peak(active_peak, color, true);
        let norm = super::hdr::normalize_rgb([active_scaled[0], active_scaled[1], active_scaled[2]]);
        let [h, s, _] = state.color_wheel.hsv([norm[0], norm[1], norm[2], color[3]]);
        state.color_wheel.hue = h;
        state.color_wheel.saturation = s;
        apply_component_selection(app, state, |slot| {
            let p = slot[0].max(slot[1]).max(slot[2]);
            let gain = if p.is_finite() && p > 1.0 { p } else { 1.0 };
            for i in 0..3 {
                if channels[i] {
                    slot[i] = color[i] * gain;
                }
            }
            if channels[3] && slot.len() > 3 {
                slot[3] = color[3];
            }
        });
        return;
    }
    let peak = state.color_wheel.drag_hdr_gain.unwrap_or_else(|| raw[0].max(raw[1]).max(raw[2]));
    let color = scale_with_hdr_peak(peak, color, hdr_enabled);
    if (0..4).all(|i| !channels[i] || raw[i] == color[i]) {
        let mixed = mixed_channels(app, state, raw);
        if !(0..4).any(|i| channels[i] && mixed[i]) { return; }
    }
    let norm = if hdr_enabled {
        let n = if let Some(gain) = state.color_wheel.drag_hdr_gain.filter(|g| g.is_finite() && *g > 1.0) {
            [
                (color[0] / gain).clamp(0.0, 1.0),
                (color[1] / gain).clamp(0.0, 1.0),
                (color[2] / gain).clamp(0.0, 1.0),
            ]
        } else {
            super::hdr::normalize_rgb([color[0], color[1], color[2]])
        };
        [n[0], n[1], n[2], color[3]]
    } else {
        color
    };
    let [h,s,_] = state.color_wheel.hsv(norm);
    state.color_wheel.hue = h;
    state.color_wheel.saturation = s;
    if !apply_selection(app, state, color, channels) { apply_color(app, state, color); }
}

fn same_hsv_value(channel: usize, a: f32, b: f32) -> bool {
    let delta = (a - b).abs();
    // Round-off below the precision of the displayed degrees or percentages is a no-op.
    if channel == 0 { delta.min(1.0 - delta) <= 0.0005 / 360.0 + f32::EPSILON }
    else { delta <= 0.0005 / 100.0 + f32::EPSILON }
}

fn apply_hsv(state: &mut EditorState, app: &mut App, hsv: [f32; 3], channels: [bool; 3]) {
    let fallback = [state.color_wheel.hue, state.color_wheel.saturation, 0.0];
    let current = display_color(app, state);
    let hdr_enabled = super::hdr::is_hdr_target_in(state, app);
    state.color_wheel.hue = hsv[0];
    state.color_wheel.saturation = hsv[1];
    if apply_component_selection(app, state, |color| {
        let peak = if hdr_enabled {
            let p = color[0].max(color[1]).max(color[2]);
            if p.is_finite() && p > 1.0 { p } else { 1.0 }
        } else {
            1.0
        };
        let norm = if peak > 1.0 {
            [color[0] / peak, color[1] / peak, color[2] / peak, 1.0]
        } else {
            [color[0], color[1], color[2], 1.0]
        };
        let before = Wheel::rgb_to_hsv(norm, fallback);
        let after = std::array::from_fn(|i| if channels[i] && !same_hsv_value(i, hsv[i], before[i]) { hsv[i] } else { before[i] });
        if after != before {
            let next = rgb(after, 1.0);
            color[0] = next[0] * peak;
            color[1] = next[1] * peak;
            color[2] = next[2] * peak;
        }
    }) { return; }
    let before = Wheel::rgb_to_hsv(current, fallback);
    if (0..3).any(|i| channels[i] && !same_hsv_value(i, hsv[i], before[i])) {
        apply(state, app, rgb(hsv, current[3]), RGB);
    }
}

fn mixed_numeric_channels(app: &App, state: &EditorState, rgba: [f32; 4], mut mixed: [bool; 4]) -> [bool; 4] {
    if !state.color_wheel.hsv_tracks() { return mixed; }
    mixed[..3].fill(false);
    let Some(target) = &state.color_target else { return mixed; };
    let hdr_enabled = super::hdr::is_hdr_target_in(state, app);
    let rgba = if hdr_enabled {
        let n = super::hdr::normalize_rgb([rgba[0], rgba[1], rgba[2]]);
        [n[0], n[1], n[2], rgba[3]]
    } else {
        rgba
    };
    let hsv = state.color_wheel.hsv(rgba);
    for &entity in state.inspected_entities() {
        let Some(color) = component_color(app, entity, target) else { break; };
        let color = if hdr_enabled {
            let n = super::hdr::normalize_rgb([color[0], color[1], color[2]]);
            [n[0], n[1], n[2], color[3]]
        } else {
            color
        };
        let other = state.color_wheel.hsv(color);
        for i in 0..3 { mixed[i] |= !same_hsv_value(i, hsv[i], other[i]); }
    }
    mixed
}

fn commit(state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = &state.color_wheel.draft else { return true };
    let color = display_color(app, state);
    let hsv = state.color_wheel.hsv(color);
    let Ok(edit) = draft.parse(state.color_wheel.mode, color, hsv) else { return false };
    state.color_wheel.draft = None;
    state.color_wheel.selection_drag = None;
    state.color_wheel.clear_ime();
    match edit {
        Some(Edit::Rgba(color, channels)) => apply(state, app, color, channels),
        Some(Edit::Hsv(hsv, channels)) => apply_hsv(state, app, hsv, channels),
        None => {}
    }
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, [x,y]: [f32; 2]) -> bool {
    if cancel_stale_canvas_picker(app, state) { return true; }
    let wheel = &mut state.color_wheel;
    if let (Some(rect), Some(draft)) = (wheel.selection_drag, &mut wheel.draft) {
        place_caret(draft, rect, x, true);
        return true;
    }
    let Some((drag, rect)) = state.color_wheel.drag else { return false };
    let u = (x - rect.x) / rect.width.max(1.0);
    if matches!(drag, Drag::HdrEv) {
        state.color_wheel.drag_hdr_gain = None;
        let _ = super::hdr::slider(super::hdr::EV_SLIDER, u, state, app);
        return true;
    }
    let mut color = display_color(app, state);
    let v = (y - rect.y) / rect.height.max(1.0);
    let mut hsv = state.color_wheel.hsv(color);
    let channels = match drag {
        Drag::Channel(i) if state.color_wheel.hsv_tracks() && i < 3 => {
            hsv[i] = u.clamp(0.0, 1.0);
            if i == 0 { hsv[0] = hsv[0].rem_euclid(1.0); }
            only_channel(i)
        }
        Drag::Channel(i) => {
            color[i] = u.clamp(0.0, 1.0);
            apply(state, app, color, only_channel(i));
            return true;
        }
        Drag::Hue => {
            hsv[0] = ((0.5 - v).atan2(u - 0.5) / std::f32::consts::TAU).rem_euclid(1.0);
            only_channel(0)
        }
        Drag::Square => {
            hsv[1] = ((u - 0.24) / 0.52).clamp(0.0, 1.0);
            hsv[2] = ((0.76 - v) / 0.52).clamp(0.0, 1.0);
            [false, true, true]
        }
        Drag::HdrEv => unreachable!("handled before HSV conversion"),
    };
    apply_hsv(state, app, hsv, channels);
    true
}

fn finish(state: &mut EditorState, app: &mut App, commit: bool) {
    state.color_wheel.drag_hdr_gain = None;
    if state.color_wheel.drag.take().is_none() { return; }
    state.anim2d.finish_key_edit_drag(commit);
    crate::rule_tile_actions::finish_tint(state);
    if state.lighting_slider.is_some() {
        crate::lighting_2d_input::finish(state, app, commit);
    }
    finish_input_color_drag(app, state, commit);
}

pub(crate) fn blur(state: &mut EditorState, app: &mut App) {
    if !active(state) { return; }
    finish(state, app, false);
    state.color_wheel.selection_drag = None;
    state.color_wheel.sampling = false;
    if state.color_wheel.draft.is_none() {
        state.color_wheel.clear_ime();
        state.close_menus();
    }
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, ctrl: bool, shift: bool) -> bool {
    if !active(state) { return false; }
    if !input.pressed { return true; }
    use KeyCode::*;
    if input.code == Some(Escape) {
        state.color_wheel.selection_drag = None;
        if !state.color_wheel.ime_preedit.is_empty() {
            state.color_wheel.clear_ime();
            return true;
        }
        state.color_wheel.clear_ime();
        if state.color_wheel.draft.take().is_none() && !std::mem::take(&mut state.color_wheel.sampling) { blur(state, app); }
        return true;
    }
    if state.color_wheel.drag.is_some() {
        if ctrl && matches!(input.code, Some(KeyZ | KeyY)) { blur(state, app); }
        return true;
    }
    let composing = !state.color_wheel.ime_preedit.is_empty();
    let Some(draft) = &mut state.color_wheel.draft else {
        match input.code {
            Some(KeyZ | KeyY) if ctrl => return false,
            Some(Enter | NumpadEnter) => state.close_menus(),
            Some(Tab) => focus(state, app, if shift { FIELDS.len() - 1 } else { 0 }),
            Some(Delete) => remove_selected(state),
            _ => {}
        }
        return true;
    };
    if composing { return true; }
    match input.code {
        Some(Enter | NumpadEnter | Tab) => {
            let show_alpha = supports_alpha(state.color_target.as_ref());
            let step = if shift { -1_isize } else { 1 };
            let mut next = (draft.channel as isize + step).rem_euclid(FIELDS.len() as isize) as usize;
            if !show_alpha && next == 3 {
                next = (next as isize + step).rem_euclid(FIELDS.len() as isize) as usize;
            }
            if commit(state, app) && input.code == Some(Tab) { focus(state, app, next); }
        }
        _ => {
            use crate::inspector_panel::script_console::{copy_clipboard, paste_text};
            edit_key(draft, input, ctrl, shift, copy_clipboard, paste_text);
        }
    }
    true
}

fn edit_key(
    draft: &mut Draft,
    input: EditorKeyInput<'_>,
    ctrl: bool,
    shift: bool,
    copy: impl FnOnce(&str) -> bool,
    paste: impl FnOnce() -> Option<String>,
) {
    use KeyCode::*;
    match input.code {
        Some(code) if crate::kit::text_move_from_key(code).is_some() => {
            if let Some(dir) = crate::kit::text_move_from_key(code) {
                draft.edit.move_caret(&draft.value, dir, shift);
            }
        }
        Some(KeyA) if ctrl => draft.edit.select_all(&draft.value),
        Some(KeyC | KeyX) if ctrl => {
            if draft.copy().is_some_and(copy) && input.code == Some(KeyX) {
                draft.erase(true);
            }
        }
        Some(KeyV) if ctrl => {
            if let Some(text) = paste() { draft.insert(&text); }
        }
        Some(Backspace) => draft.erase(true),
        Some(Delete) => draft.erase(false),
        _ if !ctrl => {
            if let Some(text) = input.text { draft.insert(text); }
        }
        _ => {}
    }
}

fn focus(state: &mut EditorState, app: &App, channel: usize) {
    let color = display_color(app, state);
    let raw = current_color(app, state);
    let mixed = mixed_channels(app, state, raw);
    let mixed = if channel == 4 { mixed.contains(&true) } else { mixed_numeric_channels(app, state, raw, mixed)[channel] };
    let show_alpha = supports_alpha(state.color_target.as_ref());
    let wheel = &mut state.color_wheel;
    wheel.clear_ime();
    let value = if mixed {
        String::new()
    } else if channel == 4 && !show_alpha {
        hex_rgb(color)
    } else {
        wheel.mode.display(color, wheel.hsv(color), channel)
    };
    wheel.draft = Some(Draft::new(channel, value));
}

fn remove_selected(state: &mut EditorState) {
    state.color_wheel.notice = state.color_wheel.palette.remove_selected().err();
}

#[cfg(windows)]
fn sample() -> Option<[f32; 3]> {
    use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::{GetDC, GetPixel, ReleaseDC}, UI::WindowsAndMessaging::GetCursorPos};
    // Read a single screen pixel on an explicit click. No frame capture or continuous polling.
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut p) == 0 { return None; }
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() { return None; }
        let pixel = GetPixel(dc, p.x, p.y);
        ReleaseDC(std::ptr::null_mut(), dc);
        (pixel != u32::MAX).then(|| [0,8,16].map(|n| ((pixel >> n) & 255u32) as f32 / 255.0))
    }
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, ctrl: bool, state: &mut EditorState, app: &mut App) -> bool {
    if tree.iter().any(|(_, node)| {
        node.name.strip_prefix(OWNED_HEADER).is_some_and(|generation| {
            state.canvas_color_owner.is_none() || state.open_menu != OpenMenu::ColorPicker
                || generation.parse::<u64>().ok() != Some(state.color_wheel.generation)
        })
    }) && find_named_rect(tree, "ColorPickerPopover").is_some_and(|rect| rect.contains(point[0], point[1])) {
        return true;
    }
    if !active(state) { return false; }
    if !event.is_pressed() {
        if button == MouseButton::Left {
            state.color_wheel.selection_drag = None;
            finish(state, app, true);
        }
        return true;
    }
    if button != MouseButton::Left {
        if commit(state, app) { blur(state, app); }
        return true;
    }
    let [x,y] = point;
    let id = hover_name(tree, x, y);
    if id == DISCARD {
        // A delayed click on a previous frame must never discard a corrected field.
        if state.color_wheel.field_error(current_color(app, state)).is_some() {
            state.color_wheel.draft = None;
            blur(state, app);
        }
        return true;
    }
    if id == "ColorClose" {
        // An explicit close is not an eyedropper sample.
        if commit(state, app) { blur(state, app); }
        return true;
    }
    #[cfg(windows)]
    if std::mem::take(&mut state.color_wheel.sampling) {
        if let Some([r,g,b]) = sample() {
            let a = current_color(app, state)[3];
            apply(state, app, [r,g,b,a], RGB);
        } else {
            state.color_wheel.notice = Some("Could not read this pixel.");
        }
        return true;
    }
    if !find_named_rect(tree, "ColorPickerPopover").is_some_and(|rect| rect.contains(x,y)) {
        if commit(state, app) { blur(state, app); }
        return true;
    }
    let field = FIELDS.iter().position(|key| *key == id);
    let wheel = &mut state.color_wheel;
    if let Some(draft) = &mut wheel.draft
        && field == Some(draft.channel)
    {
        if let Some(rect) = find_named_rect(tree, &format!("{id}::editor")) {
            wheel.ime_preedit.clear();
            wheel.ime_preedit_cursor = None;
            place_caret(draft, rect, x, false);
            wheel.selection_drag = Some(rect);
        }
        return true;
    }
    if !commit(state, app) { return true; }
    state.color_wheel.notice = None;
    if super::hdr::command(&id, state, app) {
        state.color_wheel.drag_hdr_gain = None;
        return true;
    }
    if id == "ColorSample" { state.color_wheel.sampling = true; }
    if let Some(i) = field { focus(state, app, i); }
    if let Some((_, _, mode)) = Mode::OPTIONS.into_iter().find(|(button, _, _)| *button == id) {
        state.color_wheel.mode = mode;
    }
    if id == "ColorSwatchAdd" {
        let color = current_color(app, state);
        state.color_wheel.notice = state.color_wheel.palette.add(color).err();
    }
    if id == "ColorSwatchRemove" { remove_selected(state); }
    if id == "ColorSwatchPrev" { state.color_wheel.palette.page = state.color_wheel.palette.page.saturating_sub(1); }
    if id == "ColorSwatchNext" {
        let palette = &mut state.color_wheel.palette;
        palette.page = (palette.page + 1).min(palette.last_page());
    }
    if let Some(index) = id.strip_prefix("ColorUserSwatch_").and_then(|s| s.parse::<usize>().ok())
        && let Some(color) = state.color_wheel.palette.select(index, ctrl) {
        apply(state, app, color, RGBA);
    }
    if let Some(i) = id.strip_prefix("ColorSwatch_").and_then(|s| s.parse::<usize>().ok()) && let Some(&sw) = SWATCHES.get(i) {
        state.color_wheel.palette.clear_selection();
        apply(state, app, sw, RGBA);
    }
    let Some(rect) = find_named_rect(tree, &id) else { return true };
    let hdr_enabled = super::hdr::is_hdr_target_in(state, app);
    let Some(drag) = drag_for_id(&id, rect, x, y, hdr_enabled) else { return true };
    let raw = current_color(app, state);
    let peak = raw[0].max(raw[1]).max(raw[2]);
    state.color_wheel.drag_hdr_gain = (hdr_enabled && !matches!(drag, Drag::HdrEv) && peak.is_finite() && peak > 1.0).then_some(peak);
    crate::prefab_input::begin(state, app);
    crate::timeline_2d_actions::begin_color_drag(state);
    crate::rule_tile_actions::begin_tint(state);
    crate::lighting_2d_input::begin_color(state, app);
    begin_input_color_drag(app, state);
    state.color_wheel.drag = Some((drag, rect));
    motion(state, app, point);
    true
}

fn drag_for_id(id: &str, rect: UiRect, x: f32, y: f32, hdr_enabled: bool) -> Option<Drag> {
    if id == "ColorWheel" {
        let u = (x - rect.x) / rect.width - 0.5;
        let v = (y - rect.y) / rect.height - 0.5;
        if u.abs().max(v.abs()) <= 0.28 { Some(Drag::Square) }
        else if (0.38..=0.51).contains(&u.hypot(v)) { Some(Drag::Hue) }
        else { None }
    } else if id == super::hdr::EV_SLIDER && hdr_enabled {
        Some(Drag::HdrEv)
    } else {
        TRACKS.iter().position(|key| *key == id).map(Drag::Channel)
    }
}

const FIELD_PADDING: f32 = 4.0;
const FIELD_HEIGHT: f32 = 19.0;
const FIELD_FONT_SIZE: f32 = 11.0;

fn field_text_width(text: &str) -> f32 {
    kit::measure(text, FIELD_FONT_SIZE, FontKind::Mono)
}

fn prefix_width(text: &str, index: usize) -> f32 {
    let end = text.char_indices().nth(index).map_or(text.len(), |(offset, _)| offset);
    field_text_width(&text[..end])
}

fn place_caret(draft: &mut Draft, rect: UiRect, x: f32, extend: bool) {
    let x = x - rect.x + draft.scroll_x.get();
    let mut low = 0;
    let mut high = draft.value.chars().count();
    while low < high {
        let mid = (low + high) / 2;
        let midpoint = (prefix_width(&draft.value, mid) + prefix_width(&draft.value, mid + 1)) * 0.5;
        if x < midpoint { high = mid; } else { low = mid + 1; }
    }
    draft.edit.move_to(&draft.value, low, extend);
}

fn clamp_boundary(text: &str, offset: usize) -> usize {
    let mut index = offset.min(text.len());
    while index > 0 && !text.is_char_boundary(index) { index -= 1; }
    index
}

fn char_to_byte(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(offset, _)| offset)
}

fn draw_draft(tree: &mut UiTree, input: UiNodeId, id: &str, draft: &Draft, field_width: f32, preedit: &str, preedit_cursor: Option<(usize, usize)>) {
    let width = field_width - 2.0 * FIELD_PADDING;
    let selection = draft.edit.selection();
    let (display, caret_x, preedit_span) = if preedit.is_empty() {
        let caret = prefix_width(&draft.value, draft.edit.caret());
        (draft.value.clone(), caret, None)
    } else {
        let start = char_to_byte(&draft.value, selection.start);
        let end = char_to_byte(&draft.value, selection.end);
        let mut shown = String::with_capacity(draft.value.len() + preedit.len());
        shown.push_str(&draft.value[..start]);
        shown.push_str(preedit);
        shown.push_str(&draft.value[end..]);
        let preedit_start_x = field_text_width(&draft.value[..start]);
        let preedit_w = field_text_width(preedit);
        let cursor_byte = preedit_cursor.map_or(preedit.len(), |(_, c)| clamp_boundary(preedit, c));
        let caret = preedit_start_x + field_text_width(&preedit[..cursor_byte]);
        (shown, caret, Some((preedit_start_x, preedit_w)))
    };
    let content = field_text_width(&display);
    let scroll = draft.scroll_x.get().min(caret_x).max(caret_x - width + 1.0)
        .clamp(0.0, (content - width + 1.0).max(0.0));
    draft.scroll_x.set(scroll);
    let viewport = tree.spawn(format!("{id}::editor"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([FIELD_PADDING, 0.0]), width: Some(width), height: Some(FIELD_HEIGHT),
        clip_children: true, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(input, viewport);

    if preedit.is_empty() && !selection.is_empty() {
        let start = prefix_width(&draft.value, selection.start);
        let mark = tree.spawn(format!("{id}::selection"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([start - scroll, 2.0]),
            width: Some(prefix_width(&draft.value, selection.end) - start), height: Some(FIELD_HEIGHT - 4.0),
            fill_color: crate::theme_ext::hex(0x345779), hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(viewport, mark);
    }
    let text = tree.spawn(format!("{id}::value"), WidgetKind::Label { text: display, font_size: FIELD_FONT_SIZE },
        UiStyle {
            absolute_pos: Some([-scroll, 0.0]), width: Some(content.max(width) + 2.0), height: Some(FIELD_HEIGHT),
            font: FontKind::Mono, text_color: pk::HI, text_align: TextAlign::Left, hit_test_transparent: true, ..Default::default()
        });
    tree.add_child(viewport, text);
    if let Some((start_x, span_w)) = preedit_span {
        let underline = tree.spawn(format!("{id}::preedit"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([start_x - scroll, FIELD_HEIGHT - 3.0]), width: Some(span_w), height: Some(1.0),
            fill_color: pk::IC_CANVAS, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(viewport, underline);
    }
    let cursor = tree.spawn(format!("{id}::caret"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([caret_x - scroll, 3.0]), width: Some(1.0), height: Some(FIELD_HEIGHT - 6.0),
        fill_color: pk::HI, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(viewport, cursor);
}

fn field(tree: &mut UiTree, state: &EditorState, row: UiNodeId, rgba: [f32; 4], channel: usize, mixed: bool) {
    let id = FIELDS[channel];
    let wheel = &state.color_wheel;
    let draft = wheel.draft.as_ref().filter(|d| d.channel == channel);
    let hsv = wheel.hsv(rgba);
    let mixed_value = if channel == 4 { "Mixed" } else { "—" };
    let show_alpha = supports_alpha(state.color_target.as_ref());
    let value = draft.map_or_else(
        || {
            if mixed {
                mixed_value.into()
            } else if channel == 4 && !show_alpha {
                hex_rgb(rgba)
            } else {
                wheel.mode.display(rgba, hsv, channel)
            }
        },
        |d| d.value.clone(),
    );
    let preedit = if draft.is_some() { wheel.ime_preedit.as_str() } else { "" };
    let preedit_cursor = if draft.is_some() { wheel.ime_preedit_cursor } else { None };
    let border = if draft.is_some_and(|d| d.parse(wheel.mode, rgba, hsv).is_err()) { pk::ERR }
        else if draft.is_some() || state.hovered == id { pk::IC_CANVAS } else { pk::INPUT_BORDER };
    let width = if channel == 4 { 92.0 } else { 52.0 };
    // Keep the field's TextInput identity. The focused viewport paints its text and movable caret.
    let input = tree.spawn(id, WidgetKind::TextInput { value, placeholder: String::new(), focused: draft.is_some(), ime_preedit: preedit.to_owned() },
        UiStyle { width: Some(width), height: Some(FIELD_HEIGHT), font: FontKind::Mono, font_size: FIELD_FONT_SIZE,
        text_color: if draft.is_some() { [0.0; 4] } else { pk::HI }, text_align: TextAlign::Left,
        padding: FIELD_PADDING, clip_children: true, fill_color: pk::TITLE,
        border_color: border, border_width: 1.0, corner_radius: 2.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(row, input);
    if let Some(draft) = draft { draw_draft(tree, input, id, draft, width, preedit, preedit_cursor); }
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, anchor: UiRect, win: [f32; 2]) {
    let raw_rgba = current_color(app, state);
    let hdr_enabled = super::hdr::is_hdr_target_in(state, app);
    let rgba = if hdr_enabled {
        let rgb = super::hdr::normalize_rgb([raw_rgba[0], raw_rgba[1], raw_rgba[2]]);
        [rgb[0], rgb[1], rgb[2], raw_rgba[3]]
    } else {
        raw_rgba
    };
    let wheel_state = &state.color_wheel;
    let mode = wheel_state.mode;
    let mixed = mixed_channels(app, state, raw_rgba);
    let mixed_fields = mixed_numeric_channels(app, state, raw_rgba, mixed);
    let field_error = wheel_state.field_error(rgba);
    let w = (win[0] - 12.0).clamp(160.0, 256.0);
    let row_h = (win[1] / 14.0).clamp(16.0, 20.0);
    let gap = 4.0;
    let show_alpha = supports_alpha(state.color_target.as_ref());
    let row_count = if show_alpha { 8.0 } else { 7.0 };
    let gap_count = if show_alpha { 10.0 } else { 9.0 };
    let fixed = 60.0 + row_count * row_h + gap_count * gap + 16.0 + if hdr_enabled { 48.0 } else { 0.0 };
    let size = (w - 16.0).min((win[1] - fixed - gap - 12.0).max(0.0));
    let show_wheel = size >= 64.0;
    let h = fixed + if show_wheel { size + gap } else { 0.0 };
    let body = super::active_inspector_rect(tree, state);
    let pop_x = super::place_popover_x(body, anchor, w, win[0]);
    let position = [pop_x, (anchor.y - h * 0.3).clamp(6.0, (win[1] - h - 6.0).max(6.0))];
    let pop = tree.spawn("ColorPickerPopover", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), absolute_pos: Some(position),
        popup: true, padding: 8.0, gap, fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER,
        border_width: 1.0, corner_radius: 4.0, shadow_blur: 16.0, ..Default::default() });
    tree.add_child(root, pop);
    let header_id = if state.canvas_color_owner.is_some() {
        format!("{OWNED_HEADER}{}", state.color_wheel.generation)
    } else {
        "ColorPicker::header".to_owned()
    };
    let header = kit::row(tree, &header_id, 22.0, 5.0, [0.0; 2]);
    if field_error.is_some() {
        let discard = kit::text_btn(tree, state, DISCARD, None, "Discard & Close", false, 22.0, true, false, pk::TEXT);
        tree.get_mut(discard).unwrap().accessible_label = Some("Discard the invalid field and keep the last applied color".into());
        tree.add_child(header, discard);
        let spacer = kit::text_grow(tree, "ColorPicker::spacer", "", 11.0, pk::TEXT, FontKind::Sans);
        tree.add_child(header, spacer);
    } else {
        let label = kit::text_grow(tree, "ColorPicker::title", title_for_target(state.color_target.as_ref()), 12.5, pk::HI, FontKind::SansSemibold);
        tree.add_child(header, label);
        #[cfg(windows)] {
            let sample = kit::icon_btn(tree, state, "ColorSample", ic::CROSSHAIR, 22.0, 15.0, state.color_wheel.sampling, pk::TEXT);
            tree.get_mut(sample).unwrap().accessible_label = Some("Pick a pixel inside the Editor".into());
            tree.add_child(header, sample);
        }
    }
    if field_error.is_none() || w >= 216.0 {
        let preview = tree.spawn("ColorPicker::preview", WidgetKind::Panel, UiStyle {
            width: Some(42.0), height: Some(20.0), fill_color: rgba, corner_radius: 2.0, ..Default::default()
        });
        tree.add_child(header, preview);
    }
    let close = kit::icon_btn(tree, state, "ColorClose", ic::X, 22.0, 13.0, false, pk::TEXT);
    tree.add_child(header, close);
    tree.add_child(pop, header);
    if show_wheel {
        let area = kit::row(tree, "ColorPicker::area", size, 0.0, [0.0; 2]);
        tree.set_style(area, UiStyle { justify: Some(Align::Center), ..tree.get(area).unwrap().style });
        let wheel = tree.spawn("ColorWheel", WidgetKind::ViewportSlot { view_id: gpu::WHEEL, title: "Hue, saturation and value".into() },
            UiStyle { width: Some(size), height: Some(size), ..Default::default() });
        tree.add_child(area, wheel);
        tree.add_child(pop, area);
    }
    let mode_row = kit::row(tree, "ColorPicker::mode", 22.0, 4.0, [0.0; 2]);
    for (id, title, option) in Mode::OPTIONS {
        let button = tree.spawn(id, WidgetKind::Button { label: title.into(), hovered: false, pressed: false },
            UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(21.0), font: FontKind::Sans, font_size: 10.5,
                text_align: TextAlign::Center, text_color: if mode == option { pk::HI } else { pk::MUTED },
                border_width: 1.0, corner_radius: 2.0, border_color: if mode == option { pk::IC_CANVAS } else { pk::INPUT_BORDER },
                fill_color: if state.hovered == id { pk::HOVER } else { pk::TITLE }, ..Default::default() });
        tree.add_child(mode_row, button);
    }
    tree.add_child(pop, mode_row);
    let (tags, titles) = mode.channels();
    for (i,id) in TRACKS.into_iter().enumerate() {
        if !show_alpha && i == 3 { continue; }
        let line = kit::row(tree, format!("{id}_Row"), row_h, 6.0, [0.0; 2]);
        let tag = kit::text(tree, format!("{id}::label"), tags[i], 11.0, pk::TEXT, FontKind::Sans, Some(12.0));
        let track = tree.spawn(id, WidgetKind::ViewportSlot { view_id: gpu::WHEEL + 1 + i as u32, title: titles[i].into() },
            UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(row_h - 2.0), ..Default::default() });
        tree.add_child(line, tag);
        tree.add_child(line, track);
        field(tree, state, line, rgba, i, mixed_fields[i]);
        tree.add_child(pop, line);
    }
    let line = kit::row(tree, "ColorPicker::hexRow", row_h, 5.0, [0.0; 2]);
    let hex_label = if show_alpha { "Hex RGBA" } else { "Hex RGB" };
    let tag = kit::text_grow(tree, "ColorPicker::hex", hex_label, 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(line, tag);
    field(tree, state, line, rgba, 4, mixed.contains(&true));
    tree.add_child(pop, line);
    if hdr_enabled {
        super::hdr::attach_ev_bar(tree, state, pop, [raw_rgba[0], raw_rgba[1], raw_rgba[2]], w - 16.0);
    }
    let error = field_error.or(wheel_state.notice).or(wheel_state.palette.read_error());
    let hint = if wheel_state.sampling { "Click a pixel inside the Editor." }
        else if mode == Mode::Hsv { if show_alpha { "H 0–360° · S/V/A 0–100%" } else { "H 0–360° · S/V 0–100%" } }
        else if !wheel_state.palette.colors.is_empty() { "Ctrl+click to select saved swatches." }
        else { "" };
    let notice = tree.spawn("ColorPicker::notice", WidgetKind::Label { text: error.unwrap_or(hint).into(), font_size: 10.5 },
        UiStyle { width: Some(w - 16.0), height: Some(16.0), text_color: if error.is_some() { pk::ERR } else { pk::MUTED },
            flex_shrink: 0.0, ellipsis: true, ..Default::default() });
    if let Some(error) = error {
        tree.get_mut(notice).unwrap().accessible_label = Some(if field_error.is_some() {
            format!("{error} Press Escape to discard an invalid field.")
        } else { error.to_owned() });
    }
    tree.add_child(pop, notice);
    let presets = kit::row(tree, "ColorPicker::swatches", row_h, 3.0, [0.0; 2]);
    for (i, color) in SWATCHES.into_iter().enumerate() {
        swatch(tree, state, presets, format!("ColorSwatch_{i}"), color, row_h, None, false, "Preset");
    }
    tree.add_child(pop, presets);
    attach_user_swatches(tree, state, pop, w - 16.0, row_h);
}

fn swatch(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: String, color: [f32; 4], height: f32, width: Option<f32>, selected: bool, label: &str) {
    let border = if selected { pk::IC_CANVAS } else if state.hovered == id { pk::WHITE } else { pk::INPUT_BORDER };
    let chip = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width: Some(width.unwrap_or(0.0)), height: Some(height - 2.0), flex_grow: if width.is_none() { 1.0 } else { 0.0 }, fill_color: color, corner_radius: 2.0,
        border_width: if selected { 2.0 } else { 1.0 }, border_color: border, ..Default::default()
    });
    tree.get_mut(chip).unwrap().accessible_label = Some(format!("{label} #{}", numeric::hex(color)));
    tree.add_child(row, chip);
}

fn attach_user_swatches(tree: &mut UiTree, state: &EditorState, pop: UiNodeId, width: f32, row_h: f32) {
    let palette = &state.color_wheel.palette;
    let header = kit::row(tree, "ColorPicker::savedHeader", row_h, 3.0, [0.0; 2]);
    let caption = if palette.last_page() > 0 {
        format!("Saved swatches {}/{}", palette.page + 1, palette.last_page() + 1)
    } else {
        "Saved swatches".into()
    };
    let title = kit::text_grow(tree, "ColorPicker::savedTitle", &caption, 10.5, pk::TEXT, FontKind::SansSemibold);
    tree.add_child(header, title);
    for (id, glyph, label, enabled) in [
        ("ColorSwatchPrev", ic::ARROW_LEFT, "Previous swatches", palette.page > 0),
        ("ColorSwatchNext", ic::ARROW_RIGHT, "Next swatches", palette.page < palette.last_page()),
        ("ColorSwatchAdd", ic::PLUS, "Save current color", true),
        ("ColorSwatchRemove", ic::TRASH_2, "Remove selected swatches", !palette.selected.is_empty()),
    ] {
        if matches!(id, "ColorSwatchPrev" | "ColorSwatchNext") && palette.last_page() == 0 { continue; }
        let button = kit::icon_btn(tree, state, id, glyph, row_h, 12.0, false, if enabled { pk::TEXT } else { pk::MUTED });
        tree.get_mut(button).unwrap().accessible_label = Some(label.into());
        tree.add_child(header, button);
    }
    tree.add_child(pop, header);
    let row = kit::row(tree, "ColorPicker::savedSwatches", row_h, 3.0, [0.0; 2]);
    if palette.colors.is_empty() && palette.read_error().is_none() {
        let hint = kit::text_grow(tree, "ColorPicker::swatchesEmpty", "Use + to save this color.", 10.5, pk::MUTED, FontKind::Sans);
        tree.add_child(row, hint);
    }
    let chip_w = (width - (PAGE_SIZE - 1) as f32 * 3.0) / PAGE_SIZE as f32;
    for (index, &color) in palette.colors.iter().enumerate().skip(palette.page * PAGE_SIZE).take(PAGE_SIZE) {
        swatch(tree, state, row, format!("ColorUserSwatch_{index}"), color, row_h, Some(chip_w), palette.selected.contains(&index), "Saved swatch");
    }
    tree.add_child(pop, row);
}


#[cfg(test)]
mod tests {
    use super::*;
    use me_ui::text_edit::TextMove;

    #[test]
    fn numeric_field_clipboard_uses_selection_and_keeps_invalid_paste_uncommitted() {
        let mut draft = Draft::new(0, "123".into());
        let key = |code| EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None };
        let no_copy = |_: &str| -> bool { panic!("unexpected clipboard write") };
        let no_paste = || -> Option<String> { panic!("unexpected clipboard read") };

        draft.edit.move_caret(&draft.value, TextMove::Home, false);
        draft.edit.move_caret(&draft.value, TextMove::Right, true);
        edit_key(&mut draft, key(KeyCode::KeyC), true, false, |value| { assert_eq!(value, "1"); true }, no_paste);
        assert_eq!(draft.value, "123");
        edit_key(&mut draft, key(KeyCode::KeyX), true, false, |value| { assert_eq!(value, "1"); false }, no_paste);
        assert_eq!(draft.value, "123");
        edit_key(&mut draft, key(KeyCode::KeyX), true, false, |value| { assert_eq!(value, "1"); true }, no_paste);
        assert_eq!(draft.value, "23");
        edit_key(&mut draft, key(KeyCode::KeyV), true, false, no_copy, || Some("1".into()));
        assert_eq!(draft.value, "123");

        edit_key(&mut draft, key(KeyCode::KeyA), true, false, no_copy, no_paste);
        edit_key(&mut draft, key(KeyCode::KeyV), true, false, no_copy, || Some("0".repeat(65)));
        assert_eq!(draft.value, "123");
        assert!(matches!(draft.parse(Mode::Byte, [0.0; 4], [0.0; 3]), Err("Input is too long.")));
        edit_key(&mut draft, key(KeyCode::KeyV), true, false, no_copy, || Some("1\n23".into()));
        assert!(matches!(draft.parse(Mode::Byte, [0.0; 4], [0.0; 3]), Err("Enter one line.")));
        edit_key(&mut draft, key(KeyCode::KeyV), true, false, no_copy, || Some(" 200\r\n ".into()));
        let Some(Edit::Rgba(color, channels)) = draft.parse(Mode::Byte, [0.0; 4], [0.0; 3]).unwrap() else { panic!("expected an RGB channel edit") };
        assert_eq!(channels, only_channel(0));
        assert_eq!(color[0], 200.0 / 255.0);
    }

    #[test]
    fn wheel_drag_forwards_hdr_ev_slider_motion() {
        let rect = UiRect { x: 10.0, y: 20.0, width: 120.0, height: 18.0 };
        assert_eq!(drag_for_id(super::super::hdr::EV_SLIDER, rect, 40.0, 29.0, super::super::hdr::is_hdr_target(Some(&ColorTarget::Emissive))), Some(Drag::HdrEv));
        assert_eq!(drag_for_id(super::super::hdr::EV_SLIDER, rect, 40.0, 29.0, super::super::hdr::is_hdr_target(Some(&ColorTarget::BaseColor))), None);

        let mut app = crate::build_editor_app(true);
        let entity = app.world.spawn((me_ecs::LocalTransform::IDENTITY, MeshRenderer { emissive: [1.0, 0.5, 0.25], ..Default::default() })).id();
        let mut state = EditorState::default();
        state.select_entity(Some(entity), &app);
        state.open_menu = OpenMenu::ColorPicker;
        state.color_target = Some(ColorTarget::Emissive);
        state.skin_ui.mesh_menu_owner = Some((OpenMenu::ColorPicker, entity));
        state.color_wheel.drag = Some((Drag::HdrEv, rect));

        // t = 0.5 maps EV from [-4, 8] to +2 EV (4x gain).
        assert!(motion(&mut state, &mut app, [70.0, 29.0]));
        let emissive = app.world.get::<MeshRenderer>(entity).unwrap().emissive;
        assert!((emissive[0] - 4.0).abs() < 1e-3);
        assert!((emissive[1] - 2.0).abs() < 1e-3);
        assert!((emissive[2] - 1.0).abs() < 1e-3);

        // Zeroed emissive recovers cleanly from white base when dragged up.
        app.world.get_mut::<MeshRenderer>(entity).unwrap().emissive = [0.0, 0.0, 0.0];
        assert!(motion(&mut state, &mut app, [70.0, 29.0]));
        let recovered = app.world.get::<MeshRenderer>(entity).unwrap().emissive;
        assert!((recovered[0] - 4.0).abs() < 1e-3);
        assert!((recovered[1] - 4.0).abs() < 1e-3);
        assert!((recovered[2] - 4.0).abs() < 1e-3);
    }
}
