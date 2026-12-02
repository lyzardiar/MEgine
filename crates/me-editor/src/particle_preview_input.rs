//! Input ownership for the Scene particle strip and captured timeline.

use super::{CompletedFrame, MAX_FRAME, ParticlePreview, Playback};
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ui::{UiRect, UiTree};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::rc::Rc;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

pub(crate) const ROOT: &str = "ParticlePreview";
pub(super) const TITLE: &str = "ParticlePreviewTitle";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Control { Play, Step, Restart, Timeline, Frame, Details, Contacts }

impl Control {
    pub(super) const ALL: [Self; 7] = [Self::Play, Self::Step, Self::Restart, Self::Contacts, Self::Timeline, Self::Frame, Self::Details];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Play => "ParticlePreviewPlay", Self::Step => "ParticlePreviewStep", Self::Restart => "ParticlePreviewRestart",
            Self::Contacts => "ParticlePreviewContacts",
            Self::Timeline => "ParticlePreviewTimeline", Self::Frame => "ParticlePreviewFrame", Self::Details => "ParticlePreviewDetails",
        }
    }

    pub(super) fn enabled(self, preview: &ParticlePreview) -> bool {
        if !preview.enabled() { return false; }
        match self {
            Self::Timeline | Self::Frame => true,
            Self::Contacts => preview.target.as_ref().is_some_and(|target| target.config.collision.enabled),
            _ if preview.replay.is_some() => false,
            Self::Step => preview.mode != Playback::Playing,
            Self::Restart => preview.completed.is_some(),
            _ => true,
        }
    }

    pub(super) fn label(self, preview: &ParticlePreview) -> &'static str {
        match self {
            Self::Play if preview.mode == Playback::Playing => "Pause",
            Self::Play => "Play",
            Self::Step => "Step",
            Self::Restart => "Restart",
            Self::Timeline => "Timeline",
            Self::Frame => "Go to Step",
            Self::Details => "Details",
            Self::Contacts => "Contacts",
        }
    }
}

struct Drag {
    track: UiRect,
    axis_end: u32,
    completed: Option<Rc<CompletedFrame>>,
    mode: Playback,
}

pub(super) struct State {
    pub(super) focus: Option<Control>,
    pub(super) draft: String,
    selected_text: bool,
    drag: Option<Drag>,
    pub(super) details_open: bool,
    pub(super) contacts: bool,
}

impl Default for State {
    fn default() -> Self {
        Self { focus: None, draft: String::new(), selected_text: false, drag: None, details_open: false, contacts: true }
    }
}

impl State {
    pub(super) fn hide(&mut self) {
        self.focus = None;
        self.drag = None;
        self.draft.clear();
        self.selected_text = false;
    }
}

fn seed() -> u32 { RandomState::new().build_hasher().finish() as u32 }

pub(super) fn set_focus(preview: &mut ParticlePreview, control: Control) {
    preview.input.focus = Some(control);
    if control == Control::Frame {
        let value = preview.replay.as_ref().map_or(preview.frame(), |job| u64::from(job.target));
        preview.input.draft = value.to_string();
        preview.input.selected_text = true;
    }
}

fn activate(preview: &mut ParticlePreview, control: Control, random_seed: impl FnOnce() -> u32) {
    match control {
        Control::Play => preview.toggle(random_seed),
        Control::Step => preview.step(random_seed),
        Control::Restart => preview.restart(),
        Control::Frame => submit(preview, random_seed),
        Control::Details => preview.input.details_open = !preview.input.details_open,
        Control::Contacts => preview.input.contacts = !preview.input.contacts,
        Control::Timeline => {}
    }
}

fn submit(preview: &mut ParticlePreview, random_seed: impl FnOnce() -> u32) {
    let text = preview.input.draft.trim();
    let digits = text.strip_prefix(['F', 'f']).unwrap_or(text);
    if let Some(frame) = digits.bytes().all(|c| c.is_ascii_digit()).then(|| digits.parse::<u32>().ok()).flatten().filter(|&frame| frame <= MAX_FRAME) {
        preview.seek(frame, random_seed);
        preview.input.draft = frame.to_string();
        preview.input.selected_text = true;
    } else {
        preview.reject_frame();
    }
}

fn begin_drag(preview: &mut ParticlePreview, track: UiRect, x: f32, random_seed: impl FnOnce() -> u32) {
    preview.input.drag = Some(Drag { track, axis_end: preview.axis_end, completed: preview.completed.clone(), mode: preview.mode });
    drag_to(preview, x, random_seed);
}

fn drag_to(preview: &mut ParticlePreview, x: f32, random_seed: impl FnOnce() -> u32) {
    let Some(drag) = &preview.input.drag else { return };
    let ratio = f64::from((x - drag.track.x) / drag.track.width.max(1.0)).clamp(0.0, 1.0);
    preview.seek((ratio * f64::from(drag.axis_end)).round() as u32, random_seed);
}

fn escape(preview: &mut ParticlePreview) {
    let cancelled = preview.replay.is_some() || preview.input.drag.is_some();
    preview.cancel_pending();
    if let Some(drag) = preview.input.drag.take() {
        preview.completed = drag.completed;
        preview.mode = drag.mode;
        preview.axis_end = drag.axis_end;
        preview.stop_clock();
    }
    preview.feedback = None;
    if preview.input.focus == Some(Control::Frame) {
        set_focus(preview, Control::Frame);
    } else if !cancelled {
        preview.input.focus = None;
    }
}

pub(super) fn blur(preview: &mut ParticlePreview) {
    if preview.input.focus.is_none() && preview.input.drag.is_none() && preview.replay.is_none() { return; }
    preview.cancel_pending();
    preview.input.hide();
    if preview.mode == Playback::Playing { preview.mode = Playback::Paused; }
    preview.stop_clock();
}

pub(crate) fn window_blur(preview: &mut ParticlePreview) {
    if preview.mode == Playback::Playing && !preview.suspended && preview.visible { preview.mode = Playback::Paused; preview.stop_clock(); }
    blur(preview);
}

pub(crate) fn captured_move(preview: &mut ParticlePreview, x: f32) -> bool {
    if preview.input.drag.is_none() { return false; }
    drag_to(preview, x, seed);
    true
}

pub(crate) fn blocks_wheel(preview: &ParticlePreview, tree: Option<&UiTree>, [x, y]: [f32; 2]) -> bool {
    preview.input.drag.is_some() || tree.is_some_and(|tree| crate::controls_ctx::region_at(tree, x, y, &[ROOT]).is_some())
}

pub(crate) fn pointer(state: &mut EditorState, app: &mut App, tree: &UiTree, [x, y]: [f32; 2], button: MouseButton, edge: ElementState) -> bool {
    if state.particle_preview.input.drag.is_some() {
        if button == MouseButton::Left && edge == ElementState::Released {
            drag_to(&mut state.particle_preview, x, seed);
            state.particle_preview.input.drag = None;
        }
        return true;
    }
    if edge != ElementState::Pressed { return false; }
    let hit = tree.hit_test(x, y).and_then(|id| crate::controls_ctx::resolve_hit(tree, id));
    let Some((name, rect)) = hit else { blur(&mut state.particle_preview); return false };
    if !name.starts_with(ROOT) {
        // A scene tab switch parks its preview. The global toolbar snapshots before local focus is cleared.
        if !matches!(name.as_str(), "PlayButton" | "StepButton" | "PauseButton" | "StopButton") && !name.starts_with("DockTab_") {
            blur(&mut state.particle_preview);
        }
        return false;
    }
    if state.active_modal != ActiveModal::None { return false; }
    if button != MouseButton::Left { return true; }
    crate::keyboard::finish_text_focus(state, app);
    state.close_menus();
    state.focus_panel = FocusPanel::Scene;
    let preview = &mut state.particle_preview;
    let Some(control) = Control::ALL.into_iter().find(|c| c.id() == name && c.enabled(preview)) else { return true };
    set_focus(preview, control);
    if control == Control::Timeline {
        let track = UiRect { x: rect.x + 4.0, width: (rect.width - 8.0).max(1.0), ..rect };
        begin_drag(preview, track, x, seed);
    } else if control != Control::Frame {
        activate(preview, control, seed);
    }
    true
}

pub(crate) fn key(state: &mut EditorState, input: crate::keyboard::EditorKeyInput<'_>, [ctrl, shift, alt]: [bool; 3]) -> bool {
    if !input.pressed || state.focus_panel != FocusPanel::Scene || state.focused_input != FocusedInput::None
        || state.open_menu != OpenMenu::None || state.active_modal != ActiveModal::None { return false; }
    let preview = &mut state.particle_preview;
    let Some(code) = input.code else { return false };
    if preview.input.focus.is_none() && preview.replay.is_none() && preview.input.drag.is_none() { return false; }
    route_key(preview, code, [ctrl, shift, alt], input.repeat, input.text, seed)
}

pub(super) fn route_key(preview: &mut ParticlePreview, code: KeyCode, [ctrl, shift, alt]: [bool; 3], repeat: bool, text: Option<&str>, random_seed: impl FnOnce() -> u32) -> bool {
    if code == KeyCode::Escape && !ctrl && !alt {
        escape(preview);
        return true;
    }
    let Some(focus) = preview.input.focus else { return false };
    if alt || shift && code == KeyCode::Space || ctrl && (focus != Control::Frame || code != KeyCode::KeyA) { return false; }
    if preview.input.drag.is_some() { return true; }
    if code == KeyCode::Tab {
        let index = Control::ALL.iter().position(|&control| control == focus).unwrap() as i32;
        let delta = if shift { -1 } else { 1 };
        let count = Control::ALL.len() as i32;
        if let Some(next) = (1..=count).map(|i| Control::ALL[(index + i * delta).rem_euclid(count) as usize]).find(|c| c.enabled(preview)) {
            set_focus(preview, next);
        }
        return true;
    }
    if !focus.enabled(preview) { return true; }
    match focus {
        Control::Timeline => {
            let frame = preview.replay.as_ref().map_or(preview.axis_frame(), |job| job.target);
            let target = match code {
                KeyCode::ArrowLeft => frame.saturating_sub(1),
                KeyCode::ArrowRight => (frame + 1).min(MAX_FRAME),
                KeyCode::Home => 0,
                KeyCode::End => preview.axis_end,
                _ => return true,
            };
            preview.seek(target, random_seed);
        }
        Control::Frame => match code {
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => submit(preview, random_seed),
            KeyCode::KeyA if ctrl => preview.input.selected_text = true,
            KeyCode::Backspace | KeyCode::Delete if preview.input.selected_text => {
                preview.input.draft.clear();
                preview.input.selected_text = false;
            }
            KeyCode::Backspace => { preview.input.draft.pop(); }
            KeyCode::Delete => preview.input.draft.clear(),
            _ => {
                if let Some(text) = text.filter(|text| text.chars().all(|c| c.is_ascii_digit() || matches!(c, 'f' | 'F' | '-' | '+'))) {
                    if preview.input.selected_text { preview.input.draft.clear(); preview.input.selected_text = false; }
                    if preview.input.draft.len() + text.len() <= 32 { preview.input.draft.push_str(text); }
                }
            }
        },
        _ if !repeat && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) => activate(preview, focus, random_seed),
        _ => {}
    }
    true
}
