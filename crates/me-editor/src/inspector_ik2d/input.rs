//! In-place edit preview with one author transaction on release or Enter.
use super::{author, commands, *};
use crate::{controls::{ActiveDrag, EditorInputController}, controls_ctx::resolve_hit, state::{ActiveModal, FocusPanel, FocusedInput, OpenMenu}};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

#[derive(Clone, Copy)]
pub(super) enum Field { GlobalWeight, ChainWeight(u32), Offset(u32, usize), Name(u32) }

pub(super) fn field(id: &str) -> Option<Field> {
    if id == "Input_IkGlobalWeight" { return Some(Field::GlobalWeight); }
    let (kind, cid) = commands::control_id(id)?;
    Some(match kind {
        "Input_IkChainWeight" => Field::ChainWeight(cid),
        "Input_IkOffsetX" => Field::Offset(cid, 0),
        "Input_IkOffsetY" => Field::Offset(cid, 1),
        "Input_IkChainName" => Field::Name(cid),
        _ => return None,
    })
}

impl Field {
    fn value(self, ik: &SpriteIk2D) -> Option<String> {
        if let Self::GlobalWeight = self { return Some(format!("{:.2}", ik.weight)); }
        let cid = match self { Self::Name(id) | Self::ChainWeight(id) | Self::Offset(id, _) => id, Self::GlobalWeight => unreachable!() };
        let chain = ik.solvers.iter().find(|chain| chain.id == cid)?;
        match self {
            Self::Name(_) => Some(chain.name.clone()),
            Self::ChainWeight(_) => Some(format!("{:.2}", chain.weight)),
            Self::Offset(_, axis) => if let IkEffector2D::LocalOffset { offset } = chain.effector { Some(format!("{:.3}", offset[axis])) } else { None },
            Self::GlobalWeight => unreachable!(),
        }
    }

    fn write(self, ik: &mut SpriteIk2D, text: &str) -> Option<()> {
        if let Self::Name(cid) = self { ik.chain_mut(cid)?.name = text.trim().to_owned(); return Some(()); }
        let number = text.trim().parse::<f32>().ok().filter(|value| value.is_finite())?;
        match self {
            Self::GlobalWeight => ik.weight = number.clamp(0.0, 1.0),
            Self::ChainWeight(cid) => ik.chain_mut(cid)?.weight = number.clamp(0.0, 1.0),
            Self::Offset(cid, axis) => {
                let IkEffector2D::LocalOffset { offset } = &mut ik.chain_mut(cid)?.effector else { return None };
                offset[axis] = number;
            }
            Self::Name(_) => unreachable!(),
        }
        Some(())
    }
}

pub(super) struct Session { host: Entity, field: Field, before: SpriteIk2D, last: SpriteIk2D, initial: String }

fn begin(app: &mut App, host: Entity, field: Field) -> Option<String> {
    let before = app.world.get::<SpriteIk2D>(host)?.clone();
    let initial = field.value(&before)?;
    app.world.get_resource_or_init::<UiState>().session = Some(Session { host, field, last: before.clone(), before, initial: initial.clone() });
    Some(initial)
}

pub(super) fn begin_field(state: &mut EditorState, app: &mut App, host: Entity, id: &str) -> bool {
    let Some(field) = field(id) else { return false };
    if !author::editable(state, host) { return true; }
    if !matches!(field, Field::GlobalWeight) && author::rig(&app.world, host).is_none() { return true; }
    cancel(state, app);
    if let Some(value) = begin(app, host, field) {
        state.numeric_field = Some(id.into());
        state.numeric_draft = value;
        state.canvas_replace_draft = true;
        state.focused_input = FocusedInput::InspectorCanvas;
    }
    true
}

fn preview(state: &EditorState, app: &mut App, text: &str, preserve_display: bool) -> bool {
    let Some(mut session) = app.world.get_resource_mut::<UiState>().and_then(|mut ui| ui.session.take()) else { return false };
    let same = app.world.get::<SpriteIk2D>(session.host).is_some_and(|current| matches_snapshot(&app.world, current, &session.last));
    if !same { return false; }
    if !author::editable(state, session.host) || state.inspected_entity() != Some(session.host) {
        if !matches_snapshot(&app.world, &session.before, &session.last) {
            *app.world.get_mut::<SpriteIk2D>(session.host).unwrap() = session.before;
            app.tick_edit_only();
        }
        return false;
    }
    let mut value = session.before.clone();
    let valid = (preserve_display && text == session.initial) || session.field.write(&mut value, text).is_some();
    if !matches_snapshot(&app.world, &value, &session.last) {
        *app.world.get_mut::<SpriteIk2D>(session.host).unwrap() = value.clone();
        app.tick_edit_only();
        session.last = value;
    }
    app.world.get_resource_or_init::<UiState>().session = Some(session);
    valid
}

/// Compare floating author values by bits, including invalid imported NaNs.
fn matches_snapshot(world: &me_ecs::World, a: &SpriteIk2D, b: &SpriteIk2D) -> bool {
    let normalize = |ik: &SpriteIk2D| {
        let mut value = author::snapshot(world, ik);
        let mut bits = vec![std::mem::replace(&mut value.weight, 0.0).to_bits()];
        for chain in &mut value.solvers {
            bits.push(std::mem::replace(&mut chain.weight, 0.0).to_bits());
            if let IkEffector2D::LocalOffset { offset } = &mut chain.effector {
                bits.extend(std::mem::replace(offset, [0.0; 2]).map(f32::to_bits));
            }
        }
        (value, bits)
    };
    normalize(a) == normalize(b)
}

pub(crate) fn preview_field(state: &EditorState, app: &mut App) -> bool {
    if !state.numeric_field.as_deref().is_some_and(|id| field(id).is_some()) { return false; }
    preview(state, app, &state.numeric_draft, true);
    true
}

fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(session) = app.world.get_resource_mut::<UiState>().and_then(|mut ui| ui.session.take()) else { return false };
    let Some(current) = app.world.get::<SpriteIk2D>(session.host) else { return true };
    if !matches_snapshot(&app.world, current, &session.last) { return true; }
    if matches_snapshot(&app.world, current, &session.before) { return true; }
    *app.world.get_mut::<SpriteIk2D>(session.host).unwrap() = session.before;
    if !commit || !author::editable(state, session.host) || state.inspected_entity() != Some(session.host)
        || !author::save(state, app, session.host, &session.last, "Edit Sprite IK 2D") { app.tick_edit_only(); }
    true
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    if field(id).is_none() { return false; }
    let valid = preview(state, app, &state.numeric_draft, true);
    finish(state, app, valid);
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    true
}

pub(crate) fn cancel(state: &mut EditorState, app: &mut App) -> bool {
    if state.numeric_field.as_deref().is_some_and(|id| field(id).is_some()) {
        state.numeric_field = None;
        state.numeric_draft.clear();
        state.ime_preedit.clear();
        state.focused_input = FocusedInput::None;
        state.canvas_replace_draft = false;
    }
    finish(state, app, false)
}

pub(super) fn press_slider(state: &mut EditorState, app: &mut App, id: &str, fraction: Option<f32>) -> bool {
    let field = if id == "Slider_IkGlobalWeight" { Some(Field::GlobalWeight) }
        else { commands::control_id(id).filter(|(prefix, _)| *prefix == "Slider_IkChainWeight").map(|(_, cid)| Field::ChainWeight(cid)) };
    let Some(field) = field else { return false };
    if let Some(host) = state.inspected_entity().filter(|&host| author::editable(state, host))
        && (matches!(field, Field::GlobalWeight) || author::rig(&app.world, host).is_some()) {
        cancel(state, app);
        if begin(app, host, field).is_some() && let Some(fraction) = fraction { move_slider(state, app, fraction); }
    }
    true
}

fn move_slider(state: &EditorState, app: &mut App, fraction: f32) -> bool {
    if !fraction.is_finite() { return false; }
    preview(state, app, &fraction.clamp(0.0, 1.0).to_string(), false)
}

pub(crate) fn picker_key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, input: Option<&str>, ctrl: bool, alt: bool) -> bool {
    if !commands::target_picker_open(state) { return false; }
    let mut ui = app.world.get_resource_or_init::<UiState>();
    match code {
        Some(KeyCode::Escape) => { state.close_menus(); return true; }
        Some(KeyCode::Tab) => return false,
        Some(KeyCode::Backspace) if !ctrl && !alt => { ui.search.pop(); }
        Some(KeyCode::KeyA) if ctrl => ui.search.clear(),
        _ if !ctrl && !alt => {
            let Some(text) = input.filter(|s| s.chars().any(|ch| !ch.is_control())) else { return true };
            ui.search.extend(text.chars().filter(|ch| !ch.is_control()));
        }
        _ => return true,
    }
    state.menu_navigation.reset();
    state.menu_navigation.focus = Some(commands::SEARCH.into());
    state.canvas_picker_page = 0;
    true
}

fn ik_slider(id: &str) -> bool { id == "Slider_IkGlobalWeight" || id.starts_with("Slider_IkChainWeight_") }

impl EditorInputController {
    pub(crate) fn ik_inspector_pointer(&mut self, button: MouseButton, event: ElementState, tree: &UiTree, state: &mut EditorState, app: &mut App) -> bool {
        let slider_active = matches!(&self.active_drag, Some(ActiveDrag::Slider { id, .. }) if ik_slider(id));
        let [x, y] = self.cursor_px;
        let left_press = button == MouseButton::Left && event.is_pressed();
        let hit = || tree.hit_test(x, y).and_then(|hit| resolve_hit(tree, hit).map(|(id, rect)| (id, rect, hit)));
        if left_press && (slider_active || state.ik2d_drag.is_some()) && hit().is_some_and(|(id, ..)| matches!(id.as_str(), "Scene2DBtn" | "PlayButton")) {
            self.cancel_ik_inspector(state, app);
            crate::scene_ik2d_overlay::finish(state, app, false);
            return false;
        }
        if slider_active {
            if button == MouseButton::Left && !event.is_pressed() {
                self.ik_inspector_motion(state, app);
                finish(state, app, true);
                self.active_drag = None;
            }
            return true;
        }
        if !left_press || self.active_drag.is_some() || state.ik2d_drag.is_some()
            || state.active_modal != ActiveModal::None || state.open_menu != OpenMenu::None || state.is_playing { return false; }
        let Some((id, rect, target)) = hit().filter(|(id, ..)| ik_slider(id)) else { return false; };
        crate::keyboard::finish_text_focus(state, app);
        state.focus_panel = FocusPanel::Inspector;
        let thumb_x = crate::inspector_style::slider_grab(tree, target, [x, y]);
        let fraction = thumb_x.is_none().then(|| (x - rect.x) / rect.width.max(1.0));
        if press_slider(state, app, &id, fraction) { self.active_drag = Some(ActiveDrag::slider(id, rect, thumb_x, state)); }
        true
    }

    pub(crate) fn ik_inspector_motion(&mut self, state: &EditorState, app: &mut App) -> bool {
        let Some(ActiveDrag::Slider { id, rect, thumb }) = &self.active_drag else { return false; };
        if !ik_slider(id) { return false; }
        if thumb.as_ref().is_some_and(|grab| !grab.moved(self.cursor_px[0], state)) { return true; }
        move_slider(state, app, (self.cursor_px[0] - rect.x) / rect.width.max(1.0));
        true
    }

    pub(crate) fn cancel_ik_inspector(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        if matches!(&self.active_drag, Some(ActiveDrag::Slider { id, .. }) if ik_slider(id)) { self.active_drag = None; }
        cancel(state, app)
    }
}
