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
use numeric::{Draft, Mode, rgb};
use palette::{PAGE_SIZE, Palette};

const OWNED_HEADER: &str = "ColorPicker::owned_header:";
const TRACKS: [&str; 4] = ["Slider_ColorR", "Slider_ColorG", "Slider_ColorB", "Slider_ColorA"];
const FIELDS: [&str; 5] = ["ColorValueR", "ColorValueG", "ColorValueB", "ColorValueA", "ColorHex"];

#[derive(Default)]
pub(crate) struct Wheel {
    hue: f32,
    saturation: f32,
    drag: Option<(Drag, UiRect)>,
    draft: Option<Draft>,
    sampling: bool,
    mode: Mode,
    palette: Palette,
    notice: Option<&'static str>,
    pub(super) generation: u64,
}

#[derive(Clone, Copy)]
enum Drag { Hue, Square, Channel(usize) }

pub(crate) fn active(state: &EditorState) -> bool {
    use CanvasColor::*;
    state.open_menu == OpenMenu::ColorPicker && matches!(state.color_target,
        Some(ColorTarget::Canvas(Image | Text | Sprite | Normal | Hover | Press | Disabled | Focus | InputNormal | InputFocused | InputDisabled | InputCaret | InputSelection | Standard(_))))
}

impl Wheel {
    pub(crate) fn reset_interaction(&mut self) {
        self.hue = 0.0;
        self.saturation = 0.0;
        self.drag = None;
        self.draft = None;
        self.sampling = false;
        self.notice = None;
        self.palette.clear_selection();
    }

    pub(crate) fn hsv_tracks(&self) -> bool { self.mode == Mode::Hsv }

    pub(crate) fn hsv(&self, [r,g,b,_]: [f32; 4]) -> [f32; 3] {
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        let h = if d <= 1e-6 { self.hue } else {
            let sector = if v == r { (g - b) / d } else if v == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
            (sector / 6.0).rem_euclid(1.0)
        };
        [h, if v <= 1e-6 { self.saturation } else { d / v }, v]
    }
}

fn apply(state: &mut EditorState, app: &mut App, color: [f32; 4]) {
    if current_color(app, state) == color { return; }
    let [h,s,_] = state.color_wheel.hsv(color);
    state.color_wheel.hue = h;
    state.color_wheel.saturation = s;
    apply_color(app, state, color);
}

fn commit(state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = &state.color_wheel.draft else { return true };
    let color = current_color(app, state);
    let hsv = state.color_wheel.hsv(color);
    let Ok(edit) = draft.parse(state.color_wheel.mode, color, hsv) else { return false };
    state.color_wheel.draft = None;
    if let Some(edit) = edit {
        if let Some([h, s, _]) = edit.hsv {
            state.color_wheel.hue = h;
            state.color_wheel.saturation = s;
        }
        apply(state, app, edit.color);
    }
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, [x,y]: [f32; 2]) -> bool {
    if cancel_stale_canvas_picker(app, state) { return true; }
    let Some((drag, rect)) = state.color_wheel.drag else { return false };
    let mut color = current_color(app, state);
    let u = (x - rect.x) / rect.width.max(1.0);
    let v = (y - rect.y) / rect.height.max(1.0);
    let mut hsv = state.color_wheel.hsv(color);
    match drag {
        Drag::Channel(i) if state.color_wheel.hsv_tracks() && i < 3 => {
            hsv[i] = u.clamp(0.0, 1.0);
            if i == 0 { hsv[0] = hsv[0].rem_euclid(1.0); }
            state.color_wheel.hue = hsv[0];
            state.color_wheel.saturation = hsv[1];
            color = rgb(hsv, color[3]);
        }
        Drag::Channel(i) => color[i] = u.clamp(0.0, 1.0),
        Drag::Hue => {
            hsv[0] = ((0.5 - v).atan2(u - 0.5) / std::f32::consts::TAU).rem_euclid(1.0);
            state.color_wheel.hue = hsv[0];
            color = rgb(hsv, color[3]);
        }
        Drag::Square => {
            hsv[1] = ((u - 0.24) / 0.52).clamp(0.0, 1.0);
            hsv[2] = ((0.76 - v) / 0.52).clamp(0.0, 1.0);
            state.color_wheel.saturation = hsv[1];
            color = rgb(hsv, color[3]);
        }
    }
    apply(state, app, color);
    true
}

fn finish(state: &mut EditorState, app: &mut App, commit: bool) {
    if state.color_wheel.drag.take().is_none() { return; }
    state.anim2d.finish_key_edit_drag(commit);
    finish_input_color_drag(app, state, commit);
}

pub(crate) fn blur(state: &mut EditorState, app: &mut App) {
    if !active(state) { return; }
    finish(state, app, false);
    state.color_wheel.sampling = false;
    if state.color_wheel.draft.is_none() { state.close_menus(); }
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, ctrl: bool, shift: bool) -> bool {
    if !active(state) { return false; }
    if !input.pressed { return true; }
    use KeyCode::*;
    if input.code == Some(Escape) {
        if state.color_wheel.draft.take().is_none() && !std::mem::take(&mut state.color_wheel.sampling) { blur(state, app); }
        return true;
    }
    if state.color_wheel.drag.is_some() { return true; }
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
    match input.code {
        Some(Enter | NumpadEnter | Tab) => {
            let next = (draft.channel + if shift { FIELDS.len() - 1 } else { 1 }) % FIELDS.len();
            if commit(state, app) && input.code == Some(Tab) { focus(state, app, next); }
        }
        Some(KeyA) if ctrl => draft.select_all = true,
        Some(KeyC) if ctrl => { crate::inspector_panel::script_console::copy_clipboard(&draft.value); }
        Some(Backspace | Delete) => draft.erase(),
        _ => {
            let paste = (ctrl && input.code == Some(KeyV)).then(crate::inspector_panel::script_console::paste_text).flatten();
            if let Some(text) = paste.as_deref().or(input.text.filter(|_| !ctrl)) {
                draft.insert(text);
            }
        }
    }
    true
}

fn focus(state: &mut EditorState, app: &App, channel: usize) {
    let color = current_color(app, state);
    let wheel = &mut state.color_wheel;
    wheel.draft = Some(Draft::new(channel, wheel.mode.display(color, wheel.hsv(color), channel)));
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
        if button == MouseButton::Left { finish(state, app, true); }
        return true;
    }
    if button != MouseButton::Left {
        if commit(state, app) { blur(state, app); }
        return true;
    }
    let [x,y] = point;
    let id = hover_name(tree, x, y);
    #[cfg(windows)]
    if std::mem::take(&mut state.color_wheel.sampling) {
        if let Some([r,g,b]) = sample() {
            let a = current_color(app, state)[3];
            apply(state, app, [r,g,b,a]);
        } else {
            state.color_wheel.notice = Some("Could not read this pixel.");
        }
        return true;
    }
    if id == "ColorClose" || !find_named_rect(tree, "ColorPickerPopover").is_some_and(|rect| rect.contains(x,y)) {
        if commit(state, app) { blur(state, app); }
        return true;
    }
    let field = FIELDS.iter().position(|key| *key == id);
    if field.is_some() && state.color_wheel.draft.as_ref().map(|draft| draft.channel) == field { return true; }
    if !commit(state, app) { return true; }
    state.color_wheel.notice = None;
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
        apply(state, app, color);
    }
    if let Some(i) = id.strip_prefix("ColorSwatch_").and_then(|s| s.parse::<usize>().ok()) && let Some(&sw) = SWATCHES.get(i) {
        state.color_wheel.palette.clear_selection();
        apply(state, app, sw);
    }
    let Some(rect) = find_named_rect(tree, &id) else { return true };
    let drag = if id == "ColorWheel" {
        let u = (x - rect.x) / rect.width - 0.5;
        let v = (y - rect.y) / rect.height - 0.5;
        if u.abs().max(v.abs()) <= 0.28 { Drag::Square }
        else if (0.38..=0.51).contains(&u.hypot(v)) { Drag::Hue }
        else { return true; }
    } else if let Some(i) = TRACKS.iter().position(|key| *key == id) { Drag::Channel(i) }
    else { return true; };
    crate::prefab_input::begin(state, app);
    crate::timeline_2d_actions::begin_color_drag(state);
    begin_input_color_drag(app, state);
    state.color_wheel.drag = Some((drag, rect));
    motion(state, app, point);
    true
}

fn field(tree: &mut UiTree, state: &EditorState, row: UiNodeId, rgba: [f32; 4], channel: usize) {
    let id = FIELDS[channel];
    let wheel = &state.color_wheel;
    let draft = wheel.draft.as_ref().filter(|d| d.channel == channel);
    let hsv = wheel.hsv(rgba);
    let value = draft.map_or_else(|| wheel.mode.display(rgba, hsv, channel), |d| d.value.clone());
    let border = if draft.is_some_and(|d| d.parse(wheel.mode, rgba, hsv).is_err()) { pk::ERR }
        else if draft.is_some() || state.hovered == id { pk::IC_CANVAS } else { pk::INPUT_BORDER };
    let input = tree.spawn(id, WidgetKind::TextInput { value, placeholder: String::new(), focused: draft.is_some(), ime_preedit: String::new() },
        UiStyle { width: Some(if channel == 4 { 92.0 } else { 52.0 }), height: Some(19.0), font: FontKind::Mono, font_size: 11.0,
        text_color: pk::HI, text_align: TextAlign::Left, padding: 4.0, clip_children: true, fill_color: pk::TITLE,
        border_color: border, border_width: 1.0, corner_radius: 2.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(row, input);
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, anchor: UiRect, win: [f32; 2]) {
    let rgba = current_color(app, state);
    let wheel_state = &state.color_wheel;
    let mode = wheel_state.mode;
    let w = (win[0] - 12.0).clamp(160.0, 256.0);
    let row_h = (win[1] / 14.0).clamp(16.0, 20.0);
    let gap = 4.0;
    let fixed = 60.0 + 8.0 * row_h + 10.0 * gap + 16.0;
    let size = (w - 16.0).min((win[1] - fixed - gap - 12.0).max(0.0));
    let show_wheel = size >= 64.0;
    let h = fixed + if show_wheel { size + gap } else { 0.0 };
    let left = find_named_rect(tree, "InspectorBody").map_or(anchor.x, |body| body.x);
    let position = [(left - w - 8.0).clamp(6.0, (win[0] - w - 6.0).max(6.0)), (anchor.y - h * 0.3).clamp(6.0, (win[1] - h - 6.0).max(6.0))];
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
    let label = kit::text_grow(tree, "ColorPicker::title", "Color", 12.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(header, label);
    #[cfg(windows)] {
        let sample = kit::icon_btn(tree, state, "ColorSample", ic::CROSSHAIR, 22.0, 15.0, state.color_wheel.sampling, pk::TEXT);
        tree.get_mut(sample).unwrap().accessible_label = Some("Pick a pixel inside the Editor".into());
        tree.add_child(header, sample);
    }
    let preview = tree.spawn("ColorPicker::preview", WidgetKind::Panel, UiStyle {
        width: Some(42.0), height: Some(20.0), fill_color: rgba, corner_radius: 2.0, ..Default::default()
    });
    tree.add_child(header, preview);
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
        let line = kit::row(tree, format!("{id}_Row"), row_h, 6.0, [0.0; 2]);
        let tag = kit::text(tree, format!("{id}::label"), tags[i], 11.0, pk::TEXT, FontKind::Sans, Some(12.0));
        let track = tree.spawn(id, WidgetKind::ViewportSlot { view_id: gpu::WHEEL + 1 + i as u32, title: titles[i].into() },
            UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(row_h - 2.0), ..Default::default() });
        tree.add_child(line, tag);
        tree.add_child(line, track);
        field(tree, state, line, rgba, i);
        tree.add_child(pop, line);
    }
    let line = kit::row(tree, "ColorPicker::hexRow", row_h, 5.0, [0.0; 2]);
    let tag = kit::text_grow(tree, "ColorPicker::hex", "Hex RGBA", 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(line, tag);
    field(tree, state, line, rgba, 4);
    tree.add_child(pop, line);
    let error = wheel_state.draft.as_ref().and_then(|draft| draft.parse(mode, rgba, wheel_state.hsv(rgba)).err())
        .or(wheel_state.notice);
    let hint = if wheel_state.sampling { "Click a pixel inside the Editor." }
        else if mode == Mode::Hsv { "H 0–360° · S/V/A 0–100%" }
        else if !wheel_state.palette.colors.is_empty() { "Ctrl+click to select saved swatches." }
        else { "" };
    let notice = tree.spawn("ColorPicker::notice", WidgetKind::Label { text: error.unwrap_or(hint).into(), font_size: 10.5 },
        UiStyle { width: Some(w - 16.0), height: Some(16.0), text_color: if error.is_some() { pk::ERR } else { pk::MUTED },
            flex_shrink: 0.0, ellipsis: true, ..Default::default() });
    if let Some(error) = error {
        tree.get_mut(notice).unwrap().accessible_label = Some(format!("{error} Press Escape to discard an invalid field."));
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
    if palette.colors.is_empty() {
        let hint = kit::text_grow(tree, "ColorPicker::swatchesEmpty", "Use + to save this color.", 10.5, pk::MUTED, FontKind::Sans);
        tree.add_child(row, hint);
    }
    let chip_w = (width - (PAGE_SIZE - 1) as f32 * 3.0) / PAGE_SIZE as f32;
    for (index, &color) in palette.colors.iter().enumerate().skip(palette.page * PAGE_SIZE).take(PAGE_SIZE) {
        swatch(tree, state, row, format!("ColorUserSwatch_{index}"), color, row_h, Some(chip_w), palette.selected.contains(&index), "Saved swatch");
    }
    tree.add_child(pop, row);
}
