//! Inspector-only transport and deterministic frame sampling.

use super::{draft, draft_mut};
use crate::state::EditorState;
use me_asset::{TileAnimation, TileAnimationLoopMode as LoopMode, TileAnimationSampler};
use std::{cell::Cell, time::Instant};

pub(crate) const VIEW_ID: u32 = 7;

#[derive(Default)]
pub(crate) struct Preview {
    tick: u32,
    start: Option<(Instant, u32)>,
    pub probe: [i32; 2],
    pub focused: bool,
    pub draw_frame: Cell<Option<usize>>,
}

impl Preview {
    pub fn pause(&mut self) { self.start = None; }

    pub fn tick(&self, animation: &TileAnimation, sampler: &TileAnimationSampler) -> u32 {
        let period = sampler.preview_period_ticks();
        let limit = self.end(animation, sampler);
        if self.tick <= limit && let Some((start, tick)) = self.start.filter(|_| animation.plays_at_runtime()) {
            let elapsed = start.elapsed().as_secs_f64() * f64::from(animation.speed) * f64::from(animation.ticks_per_second);
            let tick = u64::from(tick).saturating_add(elapsed.floor() as u64);
            return if animation.loop_mode == LoopMode::Once { tick.min(u64::from(limit)) as u32 } else { (tick % u64::from(period)) as u32 };
        }
        self.tick.min(limit)
    }

    fn end(&self, animation: &TileAnimation, sampler: &TileAnimationSampler) -> u32 {
        if animation.loop_mode == LoopMode::Once {
            return sampler.total_ticks() - 1 + sampler.phase_ticks(self.probe[0], self.probe[1]) as u32;
        }
        sampler.preview_period_ticks() - 1
    }

    pub fn playing(&self, animation: &TileAnimation, sampler: &TileAnimationSampler) -> bool {
        self.start.is_some() && animation.plays_at_runtime() && !self.finished(animation, sampler)
    }

    pub fn finished(&self, animation: &TileAnimation, sampler: &TileAnimationSampler) -> bool {
        animation.loop_mode == LoopMode::Once && self.tick(animation, sampler) >= self.end(animation, sampler)
    }

    fn seek(&mut self, tick: u32) { self.tick = tick; self.pause(); }

    fn step_frame(&self, animation: &TileAnimation, sampler: &TileAnimationSampler, tick: u32, next: bool) -> u32 {
        let phase = sampler.phase_ticks(self.probe[0], self.probe[1]) as u32;
        let end = self.end(animation, sampler);
        if end == 0 { return 0; }
        let period = sampler.preview_period_ticks();
        let total = sampler.total_ticks();
        let mut boundaries = Vec::with_capacity(2 * animation.frames.len());
        let starts = &sampler.prefix_ticks()[..animation.frames.len()];
        match animation.loop_mode {
            LoopMode::Once => {
                boundaries.push(0);
                boundaries.extend(starts.iter().skip(1).map(|start| start + phase));
            }
            LoopMode::Loop => boundaries.extend(starts.iter().map(|start| (start + period - phase) % period)),
            LoopMode::PingPong => {
                boundaries.extend(starts.iter().skip(1).map(|start| (start + period - phase) % period));
                boundaries.extend(starts.iter().skip(1).map(|start| (2 * total - start + period - phase) % period));
            }
        }
        boundaries.sort_unstable();
        if next {
            boundaries.iter().copied().find(|&t| t > tick).unwrap_or_else(|| {
                if animation.loop_mode == LoopMode::Once { end } else { boundaries.first().copied().unwrap_or(0) }
            })
        } else {
            let start = boundaries.iter().copied().rev().find(|&t| t < tick);
            start.or_else(|| boundaries.last().copied()).unwrap_or(0)
        }
    }
}

pub(crate) fn sprite(state: &EditorState) -> Option<(me_render::sprite_assets::SpriteReference, [f32; 4])> {
    let d = draft(state)?;
    let frame = d.asset.sprite_reference(d.preview.draw_frame.get())?;
    Some((me_render::sprite_assets::SpriteReference { guid: Some(frame.sprite.guid), path: frame.sprite_path.into(), slice_id: frame.sprite.slice_id }, d.asset.tint))
}

pub(crate) fn command(name: &str, state: &mut EditorState) -> bool {
    if !matches!(name, "TilePreviewFirstBtn" | "TilePreviewPrevFrameBtn" | "TilePreviewPlayBtn" | "TilePreviewNextFrameBtn" | "TilePreviewLastBtn") { return false; }
    let shift = state.canvas_pick_modifiers[0];
    let Some(d) = draft_mut(state) else { return true };
    let Some(a) = &d.asset.animation else { return true };
    let Ok(sampler) = TileAnimationSampler::new(a) else { return true };
    let p = &mut d.preview;
    let tick = p.tick(a, &sampler);
    let end = p.end(a, &sampler);
    p.focused = true;
    match name {
        "TilePreviewFirstBtn" => p.seek(0),
        "TilePreviewLastBtn" => {
            let last = (sampler.total_ticks() - 1).min(end);
            p.seek(if a.loop_mode == LoopMode::PingPong && tick == last { end } else { last });
        }
        "TilePreviewPlayBtn" if a.plays_at_runtime() => {
            if p.playing(a, &sampler) { p.seek(tick); }
            else { p.start = Some((Instant::now(), if p.finished(a, &sampler) { 0 } else { tick })); p.tick = p.start.unwrap().1; }
        }
        "TilePreviewPrevFrameBtn" | "TilePreviewNextFrameBtn" => {
            let next = name == "TilePreviewNextFrameBtn";
            p.seek(if shift {
                if a.loop_mode == LoopMode::Once { if next { tick.saturating_add(1).min(end) } else { tick.saturating_sub(1) } }
                else { (i64::from(tick) + if next { 1 } else { -1 }).rem_euclid(i64::from(end) + 1) as u32 }
            } else { p.step_frame(a, &sampler, tick, next) });
        }
        _ => {}
    }
    true
}

pub(crate) fn slider(id: &str, value: f32, state: &mut EditorState) -> bool {
    if id != "Slider_TilePreviewTick" { return false; }
    if state.is_playing { return true; }
    if let Some(d) = draft_mut(state) && let Some(a) = &d.asset.animation && let Ok(sampler) = TileAnimationSampler::new(a) {
        d.preview.seek((value * (sampler.preview_period_ticks() - 1) as f32).round() as u32);
        d.preview.focused = true;
    }
    true
}

pub(crate) fn space(state: &mut EditorState) -> bool {
    if state.is_playing || !draft(state).is_some_and(|d| d.preview.focused) { return false; }
    command("TilePreviewPlayBtn", state)
}
