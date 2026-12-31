//! Atomic author groups and pointer scrubbing for numeric inputs.

use super::{Curve, Issue, advanced, change_shared, commit, settings, shared_settings, writable};
use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_vfx::{ParticleShape3D, ParticleSystem3D};

pub(super) const PREFIX: &str = "Particle3DField_";
pub(super) const SHARED_RATE: &str = "shared_rate_per_second";

pub(super) struct Scrub { x: f32, start: f64, step: f64, moved: bool }

pub(super) fn current(state: &EditorState) -> Option<&str> {
    if state.focused_input != FocusedInput::InspectorCanvas { return None; }
    state.numeric_field.as_deref()?.strip_prefix(PREFIX)
}

pub(super) fn group(field: &str) -> &str {
    if field.starts_with("bursts[") || field.starts_with("key.") || field.starts_with("collision.") || field.starts_with("flipbook.") {
        field.split_once('.').map_or(field, |(group, _)| group)
    }
    else { field.split_once('[').map_or(field, |(group, _)| group) }
}

pub(crate) fn keep_text_focus(state: &EditorState, name: &str) -> bool {
    current(state).zip(name.strip_prefix(PREFIX)).is_some_and(|(before, after)| group(before) == group(after))
}

fn remember(state: &mut EditorState) {
    if let Some(field) = current(state).map(str::to_owned) {
        state.particle_3d_inspector.text.insert(field, state.numeric_draft.clone());
    }
}

pub(super) fn begin(state: &mut EditorState, app: &App, field: &str) {
    if !editable(state, app, field) || current(state) == Some(field) { return; }
    let value = if field.starts_with("key.") {
        state.particle_3d_inspector.curve.as_ref().and_then(|curve| curve.read(field))
    } else { read_field(state, app, field) };
    let Some(value) = value else { return; };
    remember(state);
    if field == SHARED_RATE || advanced::numeric(field) { state.particle_3d_inspector.shared_draft = Some(advanced::EditStamp::new(state)); }
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some(format!("{PREFIX}{field}"));
    state.numeric_draft = state.particle_3d_inspector.text.get(field).cloned().unwrap_or(value);
    state.ime_preedit.clear();
    state.canvas_replace_draft = true;
}

pub(super) fn display<'a>(state: &'a EditorState, field: &str, committed: &'a str) -> &'a str {
    if current(state) == Some(field) { &state.numeric_draft }
    else { state.particle_3d_inspector.text.get(field).map_or(committed, String::as_str) }
}

pub(super) fn cancel(state: &mut EditorState) {
    if current(state).is_some() {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.numeric_draft.clear();
        state.ime_preedit.clear();
        state.canvas_replace_draft = false;
    }
    state.particle_3d_inspector.text.clear();
    state.particle_3d_inspector.shared_draft = None;
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, enter: bool) -> bool {
    let Some(field) = current(state).map(str::to_owned) else { return false; };
    remember(state);
    let text = &state.particle_3d_inspector.text;
    let result = if !editable(state, app, &field) { Ok(()) }
    else if field == SHARED_RATE || advanced::numeric(&field) {
        if !state.particle_3d_inspector.shared_draft.as_ref().is_some_and(|stamp| stamp.matches(state, false)) {
            cancel(state);
            return true;
        }
        let drafts = text.clone();
        if field == SHARED_RATE {
            drafts.get(SHARED_RATE).filter(|raw| !raw.is_empty()).map_or(Ok(()), |raw| {
                change_shared(state, app, "Set Particle Emission Rate", |value| assign(value, "rate_per_second", raw))
            })
        } else {
            advanced::change(state, app, "Set Particle Module Parameters", |value| {
                drafts.iter().filter(|(_, raw)| !raw.is_empty()).try_for_each(|(field, raw)| advanced::assign(value, field, raw))
            })
        }
    } else if field.starts_with("key.") {
        state.particle_3d_inspector.curve.clone().map_or(Ok(()), |mut curve: Curve| {
            curve.assign(text)?;
            state.particle_3d_inspector.curve = Some(curve);
            Ok(())
        })
    } else if let Some((entity, mut value)) = state.inspected_entity().zip(settings(state, app).cloned()) {
        text.iter().try_for_each(|(field, raw)| assign(&mut value, field, raw))
            .and_then(|()| commit(state, app, entity, Some(value), "Edit Particle System 3D Parameters"))
    } else { Ok(()) };
    let keep = enter && result.is_err();
    state.particle_3d_inspector.issue = result.err();
    if !keep { cancel(state); }
    true
}

pub(super) fn press(state: &mut EditorState, app: &mut App, field: &str, x: f32) -> bool {
    if !editable(state, app, field) || read_field(state, app, field).is_none() { return false; }
    let id = format!("{PREFIX}{field}");
    if !keep_text_focus(state, &id) { crate::keyboard::finish_text_focus(state, app); }
    begin(state, app, field);
    state.particle_3d_inspector.focus = Some(id);
    if let Ok(start) = state.numeric_draft.parse::<f64>() {
        let step = if matches!(field, "seed" | "max_particles" | advanced::LAYERS | advanced::CYCLES | advanced::START) || field.ends_with(".count") { 1.0 } else { 0.01 };
        state.particle_3d_inspector.scrub = Some(Scrub { x, start, step, moved: false });
    }
    true
}

pub(super) fn move_scrub(state: &mut EditorState, x: f32) -> bool {
    let Some(scrub) = &mut state.particle_3d_inspector.scrub else { return false; };
    let delta = x - scrub.x;
    scrub.moved |= delta.abs() >= 3.0;
    if scrub.moved {
        let units = (delta as f64 / 3.0).round();
        let value = scrub.start + units * scrub.step;
        state.numeric_draft = if scrub.step == 1.0 { format!("{value:.0}") }
            else if units == 0.0 { scrub.start.to_string() } else { format!("{value:.6}") };
    }
    true
}

pub(super) fn release(state: &mut EditorState, app: &mut App) -> bool {
    let Some(scrub) = state.particle_3d_inspector.scrub.take() else { return false; };
    if scrub.moved { finish(state, app, false); }
    true
}

fn editable(state: &EditorState, app: &App, field: &str) -> bool {
    if field == SHARED_RATE { state.inspected_entities().len() > 1 && advanced::editable(state, app) }
    else if advanced::numeric(field) { advanced::editable(state, app) }
    else { state.inspected_entity().is_some_and(|entity| writable(state, entity)) }
}

fn read_field(state: &EditorState, app: &App, field: &str) -> Option<String> {
    if field == SHARED_RATE {
        let values = shared_settings(state, app)?;
        return Some(advanced::agreed(&values, |value| value.rate_per_second).map(|value| value.to_string()).unwrap_or_default());
    }
    if !advanced::numeric(field) { return settings(state, app).and_then(|value| read(value, field)); }
    let values = advanced::values(state, app)?;
    if values.iter().any(|value| advanced::read(value, field).is_none()) { return None; }
    Some(advanced::agreed(&values, |value| advanced::read(value, field)).flatten().unwrap_or_default())
}

fn indexed(field: &str) -> Option<(&str, usize, &str)> {
    let (base, rest) = field.split_once('[')?;
    let (index, suffix) = rest.split_once(']')?;
    Some((base, index.parse().ok()?, suffix))
}

fn read(value: &ParticleSystem3D, field: &str) -> Option<String> {
    Some(match field {
        "duration" => value.duration.to_string(),
        "seed" => value.seed.to_string(),
        "rate_per_second" => value.rate_per_second.to_string(),
        "max_particles" => value.max_particles.to_string(),
        "spread_degrees" => value.spread_degrees.to_string(),
        "shape.radius" => match value.shape {
            ParticleShape3D::Sphere { radius } => radius.to_string(),
            _ => return None,
        },
        _ => match indexed(field)? {
            ("direction", i, "") => value.direction.get(i)?.to_string(),
            ("gravity", i, "") => value.gravity.get(i)?.to_string(),
            ("shape.half_extents", i, "") => match value.shape {
                ParticleShape3D::Box { half_extents } => half_extents.get(i)?.to_string(),
                _ => return None,
            },
            ("start_speed", i, "") => value.start_speed.get(i)?.to_string(),
            ("lifetime", i, "") => value.lifetime.get(i)?.to_string(),
            ("start_size", i, "") => value.start_size.get(i)?.to_string(),
            ("bursts", i, ".time_seconds") => value.bursts.get(i)?.time_seconds.to_string(),
            ("bursts", i, ".count") => value.bursts.get(i)?.count.to_string(),
            _ => return None,
        },
    })
}

fn parse<T: std::str::FromStr>(field: &str, raw: &str, expected: &str) -> Result<T, Issue> {
    raw.trim().parse().map_err(|_| Issue::new(field, expected))
}

fn assign(value: &mut ParticleSystem3D, field: &str, raw: &str) -> Result<(), Issue> {
    let number = || parse::<f64>(field, raw, "enter a number");
    let float = || parse::<f32>(field, raw, "enter a number");
    let integer = || parse::<u32>(field, raw, "enter an unsigned integer");
    let stale = || Issue::new(field, "field is no longer available");
    match field {
        "duration" => value.duration = number()?,
        "seed" => value.seed = integer()?,
        "rate_per_second" => value.rate_per_second = number()?,
        "max_particles" => value.max_particles = integer()?,
        "spread_degrees" => value.spread_degrees = float()?,
        "shape.radius" => match &mut value.shape {
            ParticleShape3D::Sphere { radius } => *radius = float()?,
            _ => return Err(stale()),
        },
        _ => match indexed(field).ok_or_else(stale)? {
            ("direction", i, "") => *value.direction.get_mut(i).ok_or_else(stale)? = float()?,
            ("gravity", i, "") => *value.gravity.get_mut(i).ok_or_else(stale)? = float()?,
            ("shape.half_extents", i, "") => match &mut value.shape {
                ParticleShape3D::Box { half_extents } => *half_extents.get_mut(i).ok_or_else(stale)? = float()?,
                _ => return Err(stale()),
            },
            ("start_speed", i, "") => *value.start_speed.get_mut(i).ok_or_else(stale)? = float()?,
            ("lifetime", i, "") => *value.lifetime.get_mut(i).ok_or_else(stale)? = number()?,
            ("start_size", i, "") => *value.start_size.get_mut(i).ok_or_else(stale)? = float()?,
            ("bursts", i, ".time_seconds") => value.bursts.get_mut(i).ok_or_else(stale)?.time_seconds = number()?,
            ("bursts", i, ".count") => value.bursts.get_mut(i).ok_or_else(stale)?.count = integer()?,
            _ => return Err(stale()),
        },
    }
    Ok(())
}
