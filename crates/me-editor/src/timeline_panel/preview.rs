//! Edit-mode transport samples a sandbox pose without changing the authored transform or Play settings.
use crate::state::{EditorState, FocusPanel};
use me_anim::TimelinePlayer;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use std::sync::atomic::{AtomicU64, Ordering};
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Preview {
    pub owner: Entity,
    pub time: f32,
    pub running: bool,
    pub session: u64,
}

pub(crate) fn current(state: &EditorState) -> Option<Preview> {
    state.tools.tl_preview.filter(|p| !state.is_playing && state.inspected_entity() == Some(p.owner) && state.dock.is_tab_active("timeline"))
}

fn session(state: &EditorState, owner: Entity, tl: &TimelinePlayer) -> Preview {
    static SESSION: AtomicU64 = AtomicU64::new(1);
    current(state).unwrap_or_else(|| Preview {
        owner, time: crate::legacy_animation::preview_clock(state, owner, tl).0.clamp(0.0, tl.duration),
        running: false, session: SESSION.fetch_add(1, Ordering::Relaxed),
    })
}

pub(crate) fn toggle(state: &mut EditorState, app: &mut App) {
    if state.is_playing {
        crate::inspector_actions::fields::timeline(state, app, |tl| tl.playing = !tl.playing);
        return;
    }
    let Some(owner) = state.inspected_entity() else { return; };
    let Some(tl) = app.world.get::<TimelinePlayer>(owner) else { return; };
    if !tl.duration.is_finite() || tl.duration <= 0.0 || !tl.time.is_finite() || crate::timeline_2d_actions::uses_panel(state, app) { return; }
    let mut p = session(state, owner, tl);
    crate::legacy_animation::clear_preview(state);
    p.running = !p.running;
    if p.running && p.time >= tl.duration { p.time = 0.0; }
    state.tools.tl_preview = Some(p);
    state.focus_panel = FocusPanel::Timeline;
}

pub(crate) fn advance(state: &mut EditorState, app: &App, dt: f32) {
    if state.tools.tl_preview.is_none() { return; }
    state.tools.tl_preview = current(state).filter(|_| !crate::timeline_2d_actions::uses_panel(state, app)).and_then(|mut p| {
        let tl = app.world.get::<TimelinePlayer>(p.owner)?;
        if !tl.duration.is_finite() || tl.duration <= 0.0 { return None; }
        if p.running && dt.is_finite() { (p.time, p.running) = tl.advance_from(p.time, dt.max(0.0)); }
        Some(p)
    });
}

pub(crate) fn pose(state: &EditorState, app: &App) -> Option<(Preview, LocalTransform)> {
    let p = current(state)?;
    let tl = app.world.get::<TimelinePlayer>(p.owner)?;
    let mut tr = *app.world.get::<LocalTransform>(p.owner)?;
    tl.apply_at(p.time, &mut tr);
    Some((p, tr))
}

pub(crate) fn seek(state: &mut EditorState, app: &mut App, to: impl FnOnce(f32, f32) -> f32) {
    if state.is_playing {
        crate::inspector_actions::fields::timeline(state, app, |tl| tl.time = to(tl.time, tl.duration).clamp(0.0, tl.duration.max(0.0)));
        return;
    }
    if !state.dock.is_tab_active("timeline") || crate::timeline_2d_actions::uses_panel(state, app) { return; }
    let Some(owner) = state.inspected_entity() else { return };
    let Some(tl) = app.world.get::<TimelinePlayer>(owner).filter(|tl| tl.duration.is_finite() && tl.duration > 0.0 && tl.time.is_finite()) else { return };
    let mut p = session(state, owner, tl);
    let time = to(p.time, tl.duration);
    if !time.is_finite() { return; }
    p.time = time.clamp(0.0, tl.duration);
    p.running = false;
    crate::legacy_animation::clear_preview(state);
    state.tools.tl_preview = Some(p);
}

pub(crate) fn key(code: KeyCode, repeat: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.focus_panel != FocusPanel::Timeline || !state.dock.is_tab_active("timeline") || crate::timeline_2d_actions::uses_panel(state, app) { return false; }
    match code {
        KeyCode::Space => if !repeat { toggle(state, app); },
        KeyCode::Home => seek(state, app, |_, _| 0.0),
        KeyCode::End => seek(state, app, |_, duration| duration),
        KeyCode::Comma | KeyCode::Period => {
            crate::tool_actions::handle_tool_command(if code == KeyCode::Comma { "TlStepBackBtn" } else { "TlStepFwdBtn" }, state, app);
        }
        KeyCode::KeyK if !state.is_playing => if !repeat { crate::tool_actions::handle_tool_command("TlAddKeyBtn", state, app); },
        _ => return false,
    }
    true
}
