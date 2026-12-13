//! Text drafts for atomic scalar, range, axis, burst and color edits.

use super::{Curve, Issue, flipbook_actions::{CYCLES, EDIT_MODE, FPS, START}, settings};
use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_vfx::{FlipbookStartPhase2D as Phase, ParticleFlipbookMode2D as Mode, ParticleRingBuffer2D, ParticleSeed, ParticleShape, ParticleSystem2D};
use std::collections::BTreeMap;

pub(super) const PREFIX: &str = "Particle2DField_";
pub(super) const LIMIT_FIELDS: [&str; 2] = ["limit_velocity.speed_limit", "limit_velocity.dampen"];
pub(super) fn limit_field(field: &str) -> Option<usize> { LIMIT_FIELDS.iter().position(|&candidate| candidate == field) }

pub(super) const LOOP_RANGE: [&str; 2] = ["ring_buffer.start", "ring_buffer.end"];
pub(super) const LOOP_ERROR: &str = "Enter finite values with 0 ≤ Start < End ≤ 1.";

#[derive(Default)]
pub(super) struct LoopDraft {
    values: [Option<String>; 2],
    pub(super) invalid: [bool; 2],
}

pub(super) fn loop_field(field: &str) -> Option<usize> { LOOP_RANGE.iter().position(|&candidate| candidate == field) }

pub(super) fn cancel_loop(state: &mut EditorState) {
    if current(state).and_then(loop_field).is_some() { blur(state); }
    state.particle_inspector.loop_draft = LoopDraft::default();
}

fn finish_loop(state: &mut EditorState, app: &mut App, enter: bool) {
    let Some(mut candidate) = settings(state, app).filter(|_| super::editable(state, app)).cloned() else { cancel_loop(state); return; };
    let ParticleRingBuffer2D::LoopUntilReplaced { start, end } = candidate.ring_buffer else { cancel_loop(state); return; };
    let values = &mut state.particle_inspector.loop_draft.values;
    let [start, end] = [start, end].map(|value| value.to_string());
    let parse = |value: &str| value.trim().parse::<f32>().ok().filter(|value| value.is_finite() && (0.0..=1.0).contains(value));
    let [start, end] = [parse(values[0].as_deref().unwrap_or(&start)), parse(values[1].as_deref().unwrap_or(&end))];
    match (start, end) {
        (Some(start), Some(end)) if start < end => {
            candidate.ring_buffer = ParticleRingBuffer2D::LoopUntilReplaced { start, end };
            cancel_loop(state);
            let result = super::apply_fields(state, app, candidate, "Edit Particle Loop Range");
            super::show_result(state, result);
        }
        (start, end) => {
            let order_invalid = start.is_some() && end.is_some();
            state.particle_inspector.loop_draft.invalid = [start.is_none() || order_invalid, end.is_none() || order_invalid];
            if !enter { blur(state); }
        }
    }
}

pub(super) struct NumericScrub { x: f32, initial: f32, min: f32, max: f32, steps_per_unit: f32, moved: bool }

pub(super) fn begin_scrub(state: &mut EditorState, app: &mut App, id: &str, x: f32) -> bool {
    let Some(field) = id.strip_prefix(PREFIX).filter(|f| matches!(*f, CYCLES | FPS | START) || limit_field(f).is_some()) else { return false; };
    let Some(value) = settings(state, app).filter(|_| super::editable(state, app)) else { return false; };
    let (initial, min, max) = match (field, value.flipbook.mode, value.flipbook.start_phase) {
        ("limit_velocity.speed_limit", _, _) if value.limit_velocity.enabled => (value.limit_velocity.speed_limit, 0.0, 1000.0),
        ("limit_velocity.dampen", _, _) if value.limit_velocity.enabled => (value.limit_velocity.dampen, 0.0, 1.0),
        (CYCLES, Mode::OverLifetime { cycles }, _) => (cycles as f32, 1.0, me_vfx::MAX_PARTICLE_FLIPBOOK_CYCLES as f32),
        (FPS, Mode::FixedFps { fps }, _) => (fps, 0.01, me_vfx::MAX_PARTICLE_FLIPBOOK_FPS),
        (START, _, Phase::FixedFrame(i)) => (i as f32, 0.0, value.flipbook.frames.len().saturating_sub(1).min(me_vfx::MAX_PARTICLE_FLIPBOOK_FRAMES - 1) as f32),
        _ => return false,
    };
    let steps_per_unit = match limit_field(field) {
        Some(0) => 10.0,
        Some(_) => 100.0,
        None => 1.0,
    };
    if !same_group(state, id) { crate::keyboard::finish_text_focus(state, app); }
    begin(field, state, app);
    state.particle_inspector.focus = Some(id.into());
    state.particle_inspector.flipbook.scrub = Some(NumericScrub { x, initial, min, max, steps_per_unit, moved: false });
    true
}

pub(super) fn move_scrub(state: &mut EditorState, x: f32) -> bool {
    let Some(scrub) = &mut state.particle_inspector.flipbook.scrub else { return false; };
    let delta = x - scrub.x;
    scrub.moved |= delta.abs() >= 3.0;
    if scrub.moved {
        let steps = (delta / 4.0).round();
        let value = if steps == 0.0 { scrub.initial } else {
            (scrub.initial + steps / scrub.steps_per_unit).clamp(scrub.min, scrub.max)
        };
        state.numeric_draft = value.to_string();
    }
    true
}

pub(super) fn end_scrub(state: &mut EditorState, app: &mut App, cancelled: bool) -> bool {
    let Some(scrub) = state.particle_inspector.flipbook.scrub.take() else { return false; };
    if cancelled { cancel(state); } else if scrub.moved { finish(state, app, false); }
    true
}

#[derive(Default)]
pub(super) struct Draft {
    values: BTreeMap<String, String>,
}

fn group(field: &str) -> &str {
    if field.starts_with("bursts[") { return field.split_once('.').map_or(field, |(group, _)| group); }
    if field.starts_with("key.") { return "key"; }
    if field.starts_with("shape.") { return "shape"; }
    if loop_field(field).is_some() { return "ring_buffer"; }
    field.split_once('[').map_or(field, |(group, _)| group)
}

pub(super) fn current(state: &EditorState) -> Option<&str> {
    if state.focused_input != FocusedInput::InspectorCanvas { return None; }
    state.numeric_field.as_deref()?.strip_prefix(PREFIX)
}

pub(crate) fn same_group(state: &EditorState, name: &str) -> bool {
    current(state).zip(name.strip_prefix(PREFIX)).is_some_and(|(before, after)| group(before) == group(after))
}

fn store_current(state: &mut EditorState) {
    if let Some(field) = current(state).map(str::to_owned) {
        if let Some(index) = loop_field(&field) { state.particle_inspector.loop_draft.values[index] = Some(state.numeric_draft.clone()); }
        else { state.particle_inspector.text.values.insert(field, state.numeric_draft.clone()); }
    }
}

pub(super) fn begin(field: &str, state: &mut EditorState, app: &App) {
    if current(state) == Some(field) { return; }
    if limit_field(field).is_some() && !settings(state, app).is_some_and(|value| value.limit_velocity.enabled) { return; }
    if field.starts_with("noise.") && !settings(state, app).is_some_and(|value| value.noise.enabled) { return; }
    let value = if field.starts_with("key.") {
        state.particle_inspector.curve.as_ref().and_then(|curve| curve.read(field))
    } else { settings(state, app).and_then(|value| read(value, field)) };
    let Some(value) = value else { return; };
    store_current(state);
    state.numeric_draft = display(state, field, &value).to_owned();
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    state.numeric_field = Some(format!("{PREFIX}{field}"));
    state.canvas_replace_draft = true;
    state.ime_preedit.clear();
}

pub(super) fn display<'a>(state: &'a EditorState, field: &str, value: &'a str) -> &'a str {
    if current(state) == Some(field) { &state.numeric_draft }
    else if let Some(index) = loop_field(field) { state.particle_inspector.loop_draft.values[index].as_deref().unwrap_or(value) }
    else { state.particle_inspector.text.values.get(field).map_or(value, String::as_str) }
}

fn blur(state: &mut EditorState) {
    if current(state).is_some() {
        state.numeric_field = None;
        state.focused_input = FocusedInput::None;
        state.numeric_draft.clear();
        state.ime_preedit.clear();
        state.canvas_replace_draft = false;
    }
}

pub(super) fn cancel(state: &mut EditorState) {
    // Limit fields handle Escape before the generic pointer release path.
    state.particle_inspector.flipbook.scrub = None;
    blur(state);
    state.particle_inspector.text = Draft::default();
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, enter: bool) -> bool {
    let Some(field) = current(state).map(str::to_owned) else { return false; };
    if !super::owner_writable(state) { cancel(state); return true; }
    if let Some(index) = limit_field(&field) {
        let value = state.numeric_draft.trim().parse::<f32>().ok().filter(|value| (0.0..=[1000.0, 1.0][index]).contains(value));
        if let Some(number) = value {
            if !state.is_playing && let Some(mut candidate) = settings(state, app).filter(|value| value.limit_velocity.enabled).cloned() {
                if index == 0 { candidate.limit_velocity.speed_limit = number; } else { candidate.limit_velocity.dampen = number; }
                let result = super::apply_fields(state, app, candidate, super::LIMIT_EDIT);
                super::show_result(state, result);
            }
            cancel(state);
            state.particle_inspector.set_limit_error(index, None);
        } else {
            let mut message = ["Enter a finite speed from 0 to 1000.", "Enter a finite value from 0 to 1."][index].to_owned();
            if !enter {
                cancel(state);
                message.push_str(" Restored committed value.");
            }
            state.particle_inspector.set_limit_error(index, Some(message));
        }
        return true;
    }
    store_current(state);
    if loop_field(&field).is_some() { finish_loop(state, app, enter); return true; }
    let values = &state.particle_inspector.text.values;
    let result = if state.is_playing { Ok(()) }
    else if field.starts_with("key.") {
        if let Some(mut curve) = state.particle_inspector.curve.clone() {
            curve.assign(values).map(|()| {
                state.particle_inspector.curve = Some(curve);
                state.particle_inspector.issue = None;
            })
        } else { Ok(()) }
    } else if let Some(mut candidate) = settings(state, app).cloned() {
        let result = values.iter().try_for_each(|(field, value)| assign(&mut candidate, field, value));
        let label = if field.starts_with("flipbook.") { EDIT_MODE } else { "Edit Particle Parameters" };
        result.and_then(|()| super::apply_fields(state, app, candidate, label))
    } else { Ok(()) };
    match result {
        Ok(()) => cancel(state),
        Err(mut issue) => {
            if !enter {
                cancel(state);
                issue.reason.push_str(" (restored committed values)");
            } else if group(&issue.field) == group(&field) && state.particle_inspector.text.values.contains_key(&issue.field) {
                begin(&issue.field, state, app);
            }
            state.status_message = issue.description();
            state.particle_inspector.issue = Some(issue);
        }
    }
    true
}

pub(super) fn parse<T: std::str::FromStr>(field: &str, value: &str, expected: &str) -> Result<T, Issue> {
    value.trim().parse().map_err(|_| Issue::new(field, expected))
}

pub(super) fn parse_f32(field: &str, value: &str) -> Result<f32, Issue> {
    let value: f32 = parse(field, value, "enter a number")?;
    if !value.is_finite() { return Err(Issue::new(field, "must be finite")); }
    Ok(value)
}

fn parse_f64(field: &str, value: &str) -> Result<f64, Issue> {
    let value: f64 = parse(field, value, "enter a number")?;
    if !value.is_finite() { return Err(Issue::new(field, "must be finite")); }
    Ok(value)
}

fn indexed(field: &str) -> Option<(&str, usize, &str)> {
    let (base, rest) = field.split_once('[')?;
    let (index, suffix) = rest.split_once(']')?;
    Some((base, index.parse().ok()?, suffix))
}

fn read(value: &ParticleSystem2D, field: &str) -> Option<String> {
    if super::trails::numeric(field) { return super::trails::read(value.trails.as_ref()?, field); }
    if let Some(index) = loop_field(field) {
        let ParticleRingBuffer2D::LoopUntilReplaced { start, end } = value.ring_buffer else { return None; };
        return Some([start, end][index].to_string());
    }
    match field {
        "limit_velocity.speed_limit" => return Some(value.limit_velocity.speed_limit.to_string()),
        "limit_velocity.dampen" => return Some(value.limit_velocity.dampen.to_string()),
        "noise.strength" => return Some(value.noise.strength.to_string()),
        "noise.frequency" => return Some(value.noise.frequency.to_string()),
        "noise.seed" => return Some(value.noise.seed.to_string()),
        _ => {}
    }
    if let Some(key) = field.strip_prefix("collision.") { return super::collision::read(value.collision, key); }
    if let Some(slot) = super::sub_emitters::count_field(field) { return slot.editable_binding(value).map(|binding| binding.count.to_string()); }
    let format = |v: f32| v.to_string();
    Some(match field {
        CYCLES => if let Mode::OverLifetime { cycles } = value.flipbook.mode { cycles.to_string() } else { return None; },
        FPS => if let Mode::FixedFps { fps } = value.flipbook.mode { fps.to_string() } else { return None; },
        START => if let Phase::FixedFrame(index) = value.flipbook.start_phase { index.to_string() } else { return None; },
        "duration" => value.duration.to_string(),
        "rate_per_second" => value.rate_per_second.to_string(),
        "max_particles" => value.max_particles.to_string(),
        "order_in_layer" => value.order_in_layer.to_string(),
        "seed" => if let ParticleSeed::Fixed(seed) = value.seed { seed.to_string() } else { return None; },
        "shape.inner_radius" => if let ParticleShape::Disk { inner_radius, .. } = value.shape { format(inner_radius) } else { return None; },
        "shape.radius" => if let ParticleShape::Disk { radius, .. } = value.shape { format(radius) } else { return None; },
        _ => {
            let (base, i, suffix) = indexed(field)?;
            match (base, suffix) {
                ("bursts", ".time_seconds") => value.bursts.get(i)?.time_seconds.to_string(),
                ("bursts", ".count") => value.bursts.get(i)?.count.to_string(),
                ("lifetime", "") => value.lifetime.get(i)?.to_string(),
                ("direction_degrees", "") => format(*value.direction_degrees.get(i)?),
                ("start_speed", "") => format(*value.start_speed.get(i)?),
                ("acceleration", "") => format(*value.acceleration.get(i)?),
                ("start_size", "") => format(*value.start_size.get(i)?),
                ("start_color", "") => format(*value.start_color.get(i)?),
                ("shape.half_extents", "") => if let ParticleShape::Box { half_extents } = value.shape { format(*half_extents.get(i)?) } else { return None; },
                _ => return None,
            }
        }
    })
}

fn assign(value: &mut ParticleSystem2D, field: &str, raw: &str) -> Result<(), Issue> {
    if super::trails::numeric(field) {
        let trails = value.trails.as_mut().ok_or_else(|| Issue::new(field, "Enable Trails to edit trail settings."))?;
        return super::trails::assign(trails, field, raw);
    }
    match field {
        "noise.strength" => { value.noise.strength = parse_f32(field, raw)?; return Ok(()); }
        "noise.frequency" => { value.noise.frequency = parse_f32(field, raw)?; return Ok(()); }
        "noise.seed" => { value.noise.seed = parse(field, raw, "enter an integer in [0, 4294967295]")?; return Ok(()); }
        _ => {}
    }
    if let Some(key) = field.strip_prefix("collision.") { return super::collision::assign(&mut value.collision, field, key, raw); }
    let stale = || Issue::new(field, "the field is no longer available");
    if let Some(slot) = super::sub_emitters::count_field(field) {
        let mut binding = slot.editable_binding(value).ok_or_else(stale)?;
        binding.count = parse(field, raw, "enter an integer from 1 to 64")?;
        *slot.binding_mut(value) = Some(binding);
        return Ok(());
    }
    let float = || parse_f32(field, raw);
    let double = || parse_f64(field, raw);
    let unsigned = || parse::<u32>(field, raw, "enter an integer from 0 to 4294967295");
    match field {
        CYCLES if matches!(value.flipbook.mode, Mode::OverLifetime { .. }) => value.flipbook.mode = Mode::OverLifetime { cycles: unsigned()? },
        FPS if matches!(value.flipbook.mode, Mode::FixedFps { .. }) => value.flipbook.mode = Mode::FixedFps { fps: float()? },
        START if matches!(value.flipbook.start_phase, Phase::FixedFrame(_)) => value.flipbook.start_phase = Phase::FixedFrame(unsigned()?),
        "duration" => value.duration = double()?,
        "rate_per_second" => value.rate_per_second = double()?,
        "max_particles" => value.max_particles = parse(field, raw, "enter an integer from 1 to 16384")?,
        "order_in_layer" => value.order_in_layer = parse(field, raw, "enter a signed 32-bit integer")?,
        "seed" if matches!(value.seed, ParticleSeed::Fixed(_)) => value.seed = ParticleSeed::Fixed(unsigned()?),
        "shape.inner_radius" => if let ParticleShape::Disk { inner_radius, .. } = &mut value.shape { *inner_radius = float()?; } else { return Err(stale()); },
        "shape.radius" => if let ParticleShape::Disk { radius, .. } = &mut value.shape { *radius = float()?; } else { return Err(stale()); },
        _ => {
            let (base, i, suffix) = indexed(field).ok_or_else(stale)?;
            let axis = match (base, suffix) {
                ("bursts", ".time_seconds") => { value.bursts.get_mut(i).ok_or_else(stale)?.time_seconds = double()?; return Ok(()); }
                ("bursts", ".count") => { value.bursts.get_mut(i).ok_or_else(stale)?.count = parse(field, raw, "enter an integer from 0 to 16384")?; return Ok(()); }
                ("lifetime", "") => { *value.lifetime.get_mut(i).ok_or_else(stale)? = double()?; return Ok(()); }
                ("direction_degrees", "") => value.direction_degrees.get_mut(i),
                ("start_speed", "") => value.start_speed.get_mut(i),
                ("acceleration", "") => value.acceleration.get_mut(i),
                ("start_size", "") => value.start_size.get_mut(i),
                ("start_color", "") => value.start_color.get_mut(i),
                ("shape.half_extents", "") => match &mut value.shape { ParticleShape::Box { half_extents } => half_extents.get_mut(i), _ => None },
                _ => None,
            };
            *axis.ok_or_else(stale)? = float()?;
        }
    }
    Ok(())
}

impl Curve {
    pub(crate) fn assign(&mut self, fields: &BTreeMap<String, String>) -> Result<(), Issue> {
        let Some(key) = self.selected else { return Ok(()); };
        for (field, raw) in fields {
            let value = if self.trails() { super::trails::parse_float(field, raw, 1.0)? } else { parse_f32(field, raw)? };
            match field.as_str() {
                "key.t" => self.set_time(key, value),
                "key.multiplier" => self.set_size(key, value),
                _ => if let Some((_, channel, _)) = indexed(field) { self.set_channel(key, channel, value); },
            }
        }
        self.validate_key(key)
    }
}
