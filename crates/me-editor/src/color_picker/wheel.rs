//! Canvas color picker. Keep the last hue when an RGB edit produces grey or black.
use super::*;
use crate::canvas_color::CanvasColor;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::OpenMenu;
use me_ui::icons::lucide as ic;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const TRACKS: [&str; 4] = ["Slider_ColorR", "Slider_ColorG", "Slider_ColorB", "Slider_ColorA"];
const FIELDS: [&str; 5] = ["ColorValueR", "ColorValueG", "ColorValueB", "ColorValueA", "ColorHex"];

#[derive(Default)]
pub(crate) struct Wheel {
    hue: f32,
    saturation: f32,
    drag: Option<(Drag, UiRect)>,
    draft: Option<Draft>,
    sampling: bool,
}

struct Draft { channel: usize, value: String, replace: bool }

#[derive(Clone, Copy)]
enum Drag { Hue, Square, Channel(usize) }

pub(crate) fn active(state: &EditorState) -> bool {
    use CanvasColor::*;
    state.open_menu == OpenMenu::ColorPicker && matches!(state.color_target,
        Some(ColorTarget::Canvas(Image | Text | Sprite | Normal | Hover | Press | Disabled | Focus | InputNormal | InputFocused | InputDisabled | Standard(_))))
}

impl Wheel {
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

fn rgb([h,s,v]: [f32; 3], alpha: f32) -> [f32; 4] {
    let ramp = |offset: f32| v * (1.0 - s * (2.0 - ((h * 6.0 + offset).rem_euclid(6.0) - 3.0).abs()).clamp(0.0, 1.0));
    [ramp(0.0), ramp(4.0), ramp(2.0), alpha]
}

fn display(color: [f32; 4], channel: usize) -> String {
    let bytes = color.map(|c| (255.0 * c.clamp(0.0, 1.0)).round() as u8);
    if channel < 4 { return bytes[channel].to_string(); }
    format!("{:02X}{:02X}{:02X}{:02X}", bytes[0], bytes[1], bytes[2], bytes[3])
}

impl Draft {
    fn parse(&self, mut color: [f32; 4]) -> Option<[f32; 4]> {
        if self.replace { return Some(color); }
        let s = self.value.trim();
        if self.channel < 4 {
            color[self.channel] = s.parse::<u8>().ok()? as f32 / 255.0;
        } else {
            let s = s.strip_prefix('#').unwrap_or(s);
            if !matches!(s.len(), 6 | 8) || !s.is_ascii() { return None; }
            for (i, c) in color.iter_mut().take(s.len() / 2).enumerate() {
                *c = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()? as f32 / 255.0;
            }
        }
        Some(color)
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
    let Some(color) = draft.parse(current_color(app, state)) else { return false };
    state.color_wheel.draft = None;
    apply(state, app, color);
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, [x,y]: [f32; 2]) -> bool {
    let Some((drag, rect)) = state.color_wheel.drag else { return false };
    let mut color = current_color(app, state);
    let u = (x - rect.x) / rect.width.max(1.0);
    let v = (y - rect.y) / rect.height.max(1.0);
    let mut hsv = state.color_wheel.hsv(color);
    match drag {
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
    state.close_menus();
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, ctrl: bool) -> bool {
    if !active(state) { return false; }
    if !input.pressed { return true; }
    use KeyCode::*;
    if input.code == Some(Escape) {
        if state.color_wheel.draft.take().is_none() && !std::mem::take(&mut state.color_wheel.sampling) { blur(state, app); }
        return true;
    }
    if state.color_wheel.drag.is_some() { return true; }
    let Some(draft) = &mut state.color_wheel.draft else {
        if matches!(input.code, Some(Enter | NumpadEnter)) { state.close_menus(); }
        return true;
    };
    match input.code {
        Some(Enter | NumpadEnter | Tab) => {
            let next = (draft.channel + 1) % FIELDS.len();
            if commit(state, app) && input.code == Some(Tab) { focus(state, app, next); }
        }
        Some(KeyA) if ctrl => draft.replace = true,
        Some(KeyC) if ctrl => { crate::inspector_panel::script_console::copy_clipboard(&draft.value); }
        Some(Backspace | Delete) => {
            if draft.replace { draft.value.clear(); } else { draft.value.pop(); }
            draft.replace = false;
        }
        _ => {
            let paste = (ctrl && input.code == Some(KeyV)).then(crate::inspector_panel::script_console::paste_text).flatten();
            if let Some(text) = paste.as_deref().or(input.text.filter(|_| !ctrl)) {
                for c in text.trim().chars().filter(|c| c.is_ascii_hexdigit() || *c == '#') {
                    if draft.replace { draft.value.clear(); draft.replace = false; }
                    if draft.value.len() < 10 { draft.value.push(c); }
                }
            }
        }
    }
    true
}

fn focus(state: &mut EditorState, app: &App, channel: usize) {
    state.color_wheel.draft = Some(Draft { channel, value: display(current_color(app, state), channel), replace: true });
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

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if !active(state) { return false; }
    if !event.is_pressed() {
        if button == MouseButton::Left { finish(state, app, true); }
        return true;
    }
    if button != MouseButton::Left { blur(state, app); return true; }
    let [x,y] = point;
    let id = hover_name(tree, x, y);
    #[cfg(windows)]
    if std::mem::take(&mut state.color_wheel.sampling) {
        if let Some([r,g,b]) = sample() {
            let a = current_color(app, state)[3];
            apply(state, app, [r,g,b,a]);
        }
        return true;
    }
    if id == "ColorClose" || !find_named_rect(tree, "ColorPickerPopover").is_some_and(|rect| rect.contains(x,y)) {
        commit(state, app);
        blur(state, app);
        return true;
    }
    if !commit(state, app) { return true; }
    if id == "ColorSample" { state.color_wheel.sampling = true; }
    if let Some(i) = FIELDS.iter().position(|key| *key == id) { focus(state, app, i); }
    if let Some(i) = id.strip_prefix("ColorSwatch_").and_then(|s| s.parse::<usize>().ok()) && let Some(&sw) = SWATCHES.get(i) {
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
    let draft = state.color_wheel.draft.as_ref().filter(|d| d.channel == channel);
    let value = draft.map_or_else(|| display(rgba, channel), |d| d.value.clone());
    let border = if draft.is_some_and(|d| d.parse(rgba).is_none()) { pk::ERR }
        else if draft.is_some() || state.hovered == id { pk::IC_CANVAS } else { pk::INPUT_BORDER };
    let input = tree.spawn(id, WidgetKind::TextInput { value, placeholder: String::new(), focused: draft.is_some(), ime_preedit: String::new() },
        UiStyle { width: Some(if channel == 4 { 100.0 } else { 44.0 }), height: Some(21.0), font: FontKind::Mono, font_size: 11.5,
        text_color: pk::HI, text_align: TextAlign::Left, padding: 4.0, clip_children: true, fill_color: pk::TITLE,
        border_color: border, border_width: 1.0, corner_radius: 2.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(row, input);
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, anchor: UiRect, win: [f32; 2]) {
    let rgba = current_color(app, state);
    let w = (win[0] - 16.0).clamp(180.0, 248.0);
    let size = (w - 20.0).min((win[1] - 268.0).max(80.0));
    let h = size + 244.0;
    let left = find_named_rect(tree, "InspectorBody").map_or(anchor.x, |body| body.x);
    let position = [(left - w - 8.0).clamp(6.0, (win[0] - w - 6.0).max(6.0)), (anchor.y - size * 0.5).clamp(6.0, (win[1] - h - 6.0).max(6.0))];
    let pop = tree.spawn("ColorPickerPopover", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), absolute_pos: Some(position),
        popup: true, padding: 10.0, gap: 5.0, fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER,
        border_width: 1.0, corner_radius: 4.0, shadow_blur: 16.0, ..Default::default() });
    tree.add_child(root, pop);
    let header = kit::row(tree, "ColorPicker::header", 24.0, 5.0, [0.0; 2]);
    let label = kit::text_grow(tree, "ColorPicker::title", if state.color_wheel.sampling { "Pick a pixel…" } else { "Color" }, 12.5, pk::HI, FontKind::SansSemibold);
    tree.add_child(header, label);
    #[cfg(windows)] {
        let sample = kit::icon_btn(tree, state, "ColorSample", ic::CROSSHAIR, 22.0, 15.0, state.color_wheel.sampling, pk::TEXT);
        tree.get_mut(sample).unwrap().accessible_label = Some("Pick screen color".into());
        tree.add_child(header, sample);
    }
    let preview = tree.spawn("ColorPicker::preview", WidgetKind::Panel, UiStyle {
        width: Some(62.0), height: Some(22.0), fill_color: [rgba[0],rgba[1],rgba[2],1.0], corner_radius: 2.0, ..Default::default()
    });
    tree.add_child(header, preview);
    let close = kit::icon_btn(tree, state, "ColorClose", ic::X, 22.0, 13.0, false, pk::TEXT);
    tree.add_child(header, close);
    tree.add_child(pop, header);
    let area = kit::row(tree, "ColorPicker::area", size, 0.0, [0.0; 2]);
    tree.set_style(area, UiStyle { justify: Some(Align::Center), ..tree.get(area).unwrap().style });
    let wheel = tree.spawn("ColorWheel", WidgetKind::ViewportSlot { view_id: gpu::WHEEL, title: "Hue, saturation and value".into() },
        UiStyle { width: Some(size), height: Some(size), ..Default::default() });
    tree.add_child(area, wheel);
    tree.add_child(pop, area);
    let title = kit::text(tree, "ColorPicker::range", "RGB  0–255", 11.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(pop, title);
    for (i,id) in TRACKS.into_iter().enumerate() {
        let line = kit::row(tree, format!("{id}_Row"), 21.0, 6.0, [0.0; 2]);
        let tag = kit::text(tree, format!("{id}::label"), ["R","G","B","A"][i], 12.0, pk::TEXT, FontKind::Sans, Some(12.0));
        let track = tree.spawn(id, WidgetKind::ViewportSlot { view_id: gpu::WHEEL + 1 + i as u32, title: ["Red","Green","Blue","Alpha"][i].into() },
            UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(18.0), ..Default::default() });
        tree.add_child(line, tag);
        tree.add_child(line, track);
        field(tree, state, line, rgba, i);
        tree.add_child(pop, line);
    }
    let line = kit::row(tree, "ColorPicker::hexRow", 22.0, 5.0, [0.0; 2]);
    let tag = kit::text_grow(tree, "ColorPicker::hex", "Hexadecimal", 11.5, pk::TEXT, FontKind::Sans);
    tree.add_child(line, tag);
    field(tree, state, line, rgba, 4);
    tree.add_child(pop, line);
    let title = kit::text(tree, "ColorPicker::palette", "Swatches", 11.5, pk::TEXT, FontKind::SansSemibold, None);
    tree.add_child(pop, title);
    let palette = kit::row(tree, "ColorPicker::swatches", 20.0, 3.0, [0.0; 2]);
    for (i,color) in SWATCHES.into_iter().enumerate() {
        let id = format!("ColorSwatch_{i}");
        let chip = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            width: Some(0.0), height: Some(18.0), flex_grow: 1.0, fill_color: color, corner_radius: 1.0,
            border_width: 1.0, border_color: if state.hovered == id { pk::WHITE } else { pk::INPUT_BORDER }, ..Default::default()
        });
        tree.add_child(palette, chip);
    }
    tree.add_child(pop, palette);
}
