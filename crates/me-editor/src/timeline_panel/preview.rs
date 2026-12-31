//! Edit-mode transport samples a sandbox pose without changing the authored transform or Play settings.
use crate::state::{EditorState, FocusPanel};
use me_anim::TimelinePlayer;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
use winit::keyboard::KeyCode;

#[derive(Clone, Debug)]
pub(super) struct Group {
    others: Arc<[(Entity, bool)]>,
    pub looping: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Preview {
    pub owner: Entity,
    pub time: f32,
    pub running: bool,
    pub session: u64,
    pub(super) group: Option<Group>,
}

pub(crate) fn current(state: &EditorState) -> Option<Preview> {
    state.tools.tl_preview.as_ref().filter(|p| !state.is_playing && state.inspected_entity() == Some(p.owner) && state.dock.is_tab_active("timeline")).cloned()
}

pub(crate) fn group_active(state: &EditorState) -> bool { current(state).is_some_and(|p| p.group.is_some()) }

pub(crate) fn active(state: &EditorState, app: &App) -> Option<Preview> {
    current(state).filter(|p| player(app, p.owner).is_some() && !crate::timeline_2d_actions::uses_panel(state, app))
}

fn player(app: &App, entity: Entity) -> Option<&TimelinePlayer> {
    let tl = app.world.get::<TimelinePlayer>(entity)?;
    if !tl.duration.is_finite() || tl.duration <= 0.0 || !tl.time.is_finite() || app.world.get::<me_scene::TransientSceneEntity>(entity).is_some() { return None; }
    app.world.get::<LocalTransform>(entity)?;
    Some(tl)
}

impl Preview {
    pub(super) fn tracks<'a>(&'a self, app: &'a App) -> impl Iterator<Item = (Entity, bool, &'a TimelinePlayer)> + 'a {
        let others = self.group.iter().flat_map(|group| group.others.iter().copied());
        std::iter::once((self.owner, true)).chain(others).filter_map(|(e, enabled)| Some((e, enabled, player(app, e)?)))
    }

    // All lanes use seconds. Short clips hold their final pose until the whole group wraps.
    pub(super) fn duration(&self, app: &App) -> f32 {
        self.tracks(app).filter(|(_, enabled, _)| *enabled).map(|(_, _, tl)| tl.duration).fold(0.0, f32::max)
    }

    pub(crate) fn samples<'a>(&'a self, app: &'a App) -> impl Iterator<Item = (Entity, LocalTransform)> + 'a {
        self.tracks(app).filter_map(|(e, enabled, tl)| {
            let mut tr = *app.world.get::<LocalTransform>(e)?;
            if enabled { tl.apply_at(self.time.min(tl.duration), &mut tr); }
            Some((e, tr))
        })
    }
}

fn session(state: &EditorState, app: &App) -> Option<Preview> {
    static SESSION: AtomicU64 = AtomicU64::new(1);
    if !state.dock.is_tab_active("timeline") || crate::timeline_2d_actions::uses_panel(state, app) { return None; }
    let owner = state.inspected_entity()?;
    let tl = player(app, owner)?;
    Some(current(state).unwrap_or_else(|| Preview {
        owner, time: crate::legacy_animation::preview_clock(state, owner, tl).0.clamp(0.0, tl.duration),
        running: false, session: SESSION.fetch_add(1, Ordering::Relaxed), group: None,
    }))
}

pub(crate) fn group_command(name: &str, state: &mut EditorState, app: &App) -> bool {
    if state.is_playing || !(name.starts_with("TlMulti") || name == "TlTransportLoop" && current(state).is_some_and(|p| p.group.is_some())) { return false; }
    let Some(mut p) = session(state, app) else { return true; };
    if name == "TlMulti" {
        if p.group.is_some() {
            state.tools.tl_preview = None;
            return true;
        }
        let Some(owner) = player(app, p.owner) else { return true; };
        let mut others: Vec<_> = app.world.iter_entities().map(|row| row.id())
            .filter(|&e| e != p.owner && player(app, e).is_some_and(|tl| tl.validate_asset().is_ok())).map(|e| (e, true)).collect();
        others.sort_unstable_by_key(|&(e, _)| (app.world.get::<me_ecs::HierarchyOrder>(e).map_or(u32::MAX, |o| o.0), e));
        p.group = Some(Group { others: others.into(), looping: owner.looping });
        state.tools.clear_timeline_selection();
        state.tools.tl_scroll = 0.0;
        crate::legacy_animation::clear_preview(state);
    } else if let Some(group) = &mut p.group {
        if name == "TlTransportLoop" { group.looping = !group.looping; }
        else if let Some(bits) = name.strip_prefix("TlMultiTrack_").and_then(|value| value.parse::<u64>().ok())
            && let Some((_, enabled)) = Arc::make_mut(&mut group.others).iter_mut().find(|(e, _)| e.to_bits() == bits && player(app, *e).is_some())
        {
            *enabled = !*enabled;
            p.time = p.time.min(p.duration(app));
        } else { return true; }
    } else { return true; }
    state.tools.tl_preview = Some(p);
    state.focus_panel = FocusPanel::Timeline;
    true
}

pub(crate) fn toggle(state: &mut EditorState, app: &mut App) {
    if state.is_playing {
        crate::inspector_actions::fields::timeline(state, app, |tl| tl.playing = !tl.playing);
        return;
    }
    let Some(mut p) = session(state, app) else { return; };
    crate::legacy_animation::clear_preview(state);
    p.running = !p.running;
    if p.running && p.time >= p.duration(app) { p.time = 0.0; }
    state.tools.tl_preview = Some(p);
    state.focus_panel = FocusPanel::Timeline;
}

pub(crate) fn advance(state: &mut EditorState, app: &App, dt: f32) {
    if state.tools.tl_preview.is_none() { return; }
    state.tools.tl_preview = current(state).filter(|_| !crate::timeline_2d_actions::uses_panel(state, app)).and_then(|mut p| {
        let owner = player(app, p.owner)?;
        let clock = p.group.as_ref().map(|group| TimelinePlayer { duration: p.duration(app), looping: group.looping, ..Default::default() });
        let tl = clock.as_ref().unwrap_or(owner);
        if p.running && dt.is_finite() { (p.time, p.running) = tl.advance_from(p.time, dt.max(0.0)); }
        else { p.time = p.time.min(tl.duration); }
        Some(p)
    });
}

pub(crate) fn pose(state: &EditorState, app: &App) -> Option<(Preview, LocalTransform)> {
    let p = active(state, app)?;
    let (_, tr) = p.samples(app).next()?;
    Some((p, tr))
}

pub(crate) fn seek(state: &mut EditorState, app: &mut App, to: impl FnOnce(f32, f32) -> f32) {
    if state.is_playing {
        crate::inspector_actions::fields::timeline(state, app, |tl| tl.time = to(tl.time, tl.duration).clamp(0.0, tl.duration.max(0.0)));
        return;
    }
    let Some(mut p) = session(state, app) else { return; };
    let duration = p.duration(app);
    let time = to(p.time, duration);
    if !time.is_finite() { return; }
    p.time = time.clamp(0.0, duration);
    p.running = false;
    crate::legacy_animation::clear_preview(state);
    state.tools.tl_preview = Some(p);
}

pub(crate) fn key(code: KeyCode, repeat: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.focus_panel != FocusPanel::Timeline || !state.dock.is_tab_active("timeline") || crate::timeline_2d_actions::uses_panel(state, app) { return false; }
    match code {
        KeyCode::KeyK | KeyCode::Backspace | KeyCode::Delete if current(state).is_some_and(|p| p.group.is_some()) => {}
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
