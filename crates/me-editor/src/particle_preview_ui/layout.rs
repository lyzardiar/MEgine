//! Responsive sizing and scroll geometry for the Scene particle preview.

use super::{Control, LINE, MARGIN, ROW, wrap};
use crate::{state::EditorState, theme_ext::pk};
use crate::particle_preview::{ParticlePreview, Playback, scene};

#[derive(Clone, Copy)]
pub(super) struct Spacing { pub(super) pad_y: f32, pub(super) gap: f32, pub(super) line: f32 }

impl Spacing {
    const STANDARD: Self = Self { pad_y: MARGIN, gap: 3.0, line: LINE };
    const COMPACT: Self = Self { pad_y: 4.0, gap: 0.0, line: 15.0 };
    const COMPACT_2D_WARNING: Self = Self { line: 14.0, ..Self::COMPACT };

    fn height(self, rows: usize, lines: usize) -> f32 {
        2.0 * self.pad_y + rows as f32 * ROW + lines as f32 * self.line + (rows + lines - 1) as f32 * self.gap
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Density { Wide, Icons, Docked }

impl Density {
    fn at(width: f32) -> Self {
        if width >= 300.0 { Self::Wide } else if width >= 260.0 { Self::Icons } else { Self::Docked }
    }
}

pub(super) struct Layout {
    pub(super) density: Density,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) content_height: f32,
    pub(super) docked: bool,
    pub(super) spacing: Spacing,
    pub(super) status: Vec<String>,
    pub(super) diagnostics: Vec<String>,
    pub(super) counts: Vec<String>,
    pub(super) details: Vec<String>,
    pub(super) frames: Vec<String>,
    pub(super) frame_color: [f32; 4],
    pub(super) locators: Vec<Control>,
}

impl Layout {
    pub(super) fn new(state: &EditorState, scene_width: f32, available_height: f32) -> Option<Self> {
        let preview = &state.particle_preview;
        let target = preview.target.as_ref()?;
        let density = Density::at(scene_width);
        let width = match density {
            Density::Wide => (scene_width - 2.0 * MARGIN).min(378.0),
            Density::Icons => scene_width - 2.0 * MARGIN,
            Density::Docked => scene_width,
        };
        let inner = (width - 2.0 * MARGIN).max(1.0);
        let frame = preview.frame();
        let playback = match preview.playback() {
            Playback::Ready if target.error.is_some() => format!("Unavailable · F{frame}"),
            Playback::Ready => format!("Ready · F{frame}"),
            Playback::Playing => format!("Playing · F{frame}"),
            Playback::Paused => format!("Paused · F{frame}"),
            Playback::Finished => format!("Finished · F{frame}"),
            Playback::Seeking(target) => format!("F{frame} · Seeking F{target}"),
            Playback::Suspended => "Scene Preview suspended · Use main toolbar".into(),
        };
        let ms = frame as f64 * target.dt * 1000.0;
        let three_d = preview.is_3d();
        let mut status = if three_d {
            match preview.playback() {
                Playback::Suspended => wrap(&playback, inner),
                Playback::Seeking(target) if density == Density::Docked => vec![format!("F{frame} · {ms:.1} ms"), format!("Seeking F{target}…")],
                Playback::Seeking(target) => wrap(&format!("F{frame} · {ms:.1} ms · Seeking F{target}…"), inner),
                _ => wrap(&format!("{playback} · {ms:.1} ms"), inner),
            }
        } else { wrap(&format!("{playback} · {ms:.1} ms"), inner) };
        if three_d && preview.suspended {
            return Some(Self { density, width, height: Spacing::STANDARD.height(0, status.len()), content_height: 0.0, docked: density == Density::Docked,
                spacing: Spacing::STANDARD, status, diagnostics: Vec::new(), counts: Vec::new(), details: Vec::new(), frames: Vec::new(), frame_color: pk::TEXT, locators: Vec::new() });
        }
        let issue = target.error.as_deref().map(str::to_owned).or_else(|| preview.feedback.map(str::to_owned))
            .or_else(|| preview.completed.as_ref().and_then(|completed| scene::diagnostic(completed.simulation.two_d()?)).map(ToString::to_string));
        let mut diagnostics = issue.as_ref().map_or_else(Vec::new, |issue| wrap(&format!("!  {issue}"), inner));
        if let Some(simulation) = preview.completed.as_ref().and_then(|frame| frame.simulation.two_d())
            && let Some(emitter) = simulation.emitter(scene::EMITTER) && let Some(duration) = emitter.prewarm_clipped_from {
            diagnostics.extend(wrap(&format!("!  Prewarm clipped: {} / {duration} steps · dt {} s", emitter.prewarm_steps, simulation.fixed_dt()), inner));
        }
        let stats = preview.stats();
        let seed = preview.seed().map_or("—".into(), |seed| seed.to_string());
        let ring = target.config.two_d().is_some_and(|config| config.ring_buffer != me_vfx::ParticleRingBuffer2D::Disabled);
        if ring && !preview.suspended && stats.alive > 0 && preview.completed.as_ref().and_then(|frame| frame.simulation.two_d()).is_some_and(|sim| sim.emission_ended(scene::EMITTER)) {
            status.extend(wrap("Emission ended · Particles retained", inner));
        }
        let counts = if let Some(config) = target.config.three_d() {
            let stats = preview.stats_3d();
            if stats.dropped_capacity > 0 { diagnostics.extend(wrap("!  Max Alive reached · Requests dropped", inner)); }
            if preview.sprite_warning { diagnostics.extend(wrap("!  Sprite reference unavailable · Using white texture", inner)); }
            if let Some(reason) = preview.completed.as_ref().and_then(|frame| frame.simulation.three_d())
                .and_then(|sim| sim.emitter(scene::EMITTER)).and_then(|emitter| emitter.diagnostic)
            {
                diagnostics.extend(wrap(&format!("!  {reason}"), inner));
            }
            wrap(&format!("Alive {}/{} · Dropped {}", stats.alive, config.max_particles, stats.dropped_capacity), inner)
        } else if ring && preview.input.details_open {
            wrap(&format!("Seed {seed} · Alive {} / {} · Replaced {} · Dropped {}", stats.alive, target.config.two_d().unwrap().max_particles, stats.replaced, stats.dropped_capacity), inner)
        } else if density != Density::Docked || preview.input.details_open {
            wrap(&format!("Seed {seed} · Alive {}/{} · Dropped {}", stats.alive, target.config.two_d().unwrap().max_particles, stats.dropped_capacity), inner)
        } else { Vec::new() };
        let mut details = if preview.input.details_open {
            if three_d {
                let stats = preview.stats_3d();
                wrap(&format!("Seed {seed} · Requested {} · Spawned {} · Expired {} · Invalid {} · Scene limit {}",
                    stats.requested, stats.spawned, stats.expired, stats.invalid, me_vfx::MAX_PARTICLES_PER_PREVIEW_3D), inner)
            } else { wrap(&format!("Requested {} · Spawned {} · Expired {}", stats.requested, stats.spawned, stats.expired), inner) }
        } else { Vec::new() };
        if preview.input.details_open && let Some(steps) = preview.prewarm_steps() {
            details.extend(wrap(&format!("Prewarm steps: {steps}"), inner));
        }
        let trail_stats = preview.input.details_open.then(|| preview.trail_stats()).flatten();
        if let Some(trails) = trail_stats {
            details.extend(wrap(&format!("Trail points: {} / 65,536", trails.retained_points), inner));
            details.extend(wrap(&format!("Trail samples dropped: {}", trails.points_dropped_budget), inner));
            if trails.retained_points == me_vfx::MAX_PARTICLE_TRAIL_POINTS_PER_SESSION_2D {
                details.extend(wrap("Trail point budget full", inner));
            }
        }
        if preview.input.details_open && let Some(config) = preview.completed_config_2d() {
            let limit = config.limit_velocity;
            let summary = if !limit.enabled { "Off".into() } else if limit.dampen == 0.0 { "No damping".into() }
                else {
                    let space = match config.simulation_space { me_vfx::ParticleSimulationSpace::Local => "local", me_vfx::ParticleSimulationSpace::World => "world" };
                    format!("{} {space} units/s · Dampen {}", limit.speed_limit, limit.dampen)
                };
            details.extend(wrap(&format!("Limit Velocity: {summary}"), inner));
        }
        if let Some(config) = target.config.two_d().filter(|config| config.collision.enabled) && (density != Density::Docked || preview.input.details_open) {
            let c = stats.collision;
            details.extend(wrap(&format!("Queries {}/{} · Hits {}/{} · Killed {}/{} · Skipped {}/{} · Clamped {}/{}",
                c.step_queries_used, config.collision.max_queries_per_step, c.step_collided_hits, c.collided_hits,
                c.step_killed_collision, c.killed_collision, c.step_budget_skipped_particles, c.budget_skipped_particles,
                c.step_budget_clamped_substeps, c.budget_clamped_substeps), inner));
            if preview.input.details_open && let Some(hit) = c.last_hit {
                details.extend(wrap(&format!("Last Hit #{} · ({:.4}, {:.4})", hit.particle_ordinal, hit.hit_point[0], hit.hit_point[1]), inner));
            }
        }
        let (frames, missing) = preview.frame_readout(state).map_or_else(|| (Vec::new(), false), |(text, missing)| (wrap(&text, inner), missing));
        let frame_color = if missing { pk::ERR } else { pk::TEXT };
        let lines = status.len() + diagnostics.len() + counts.len() + details.len() + frames.len() + usize::from(three_d && density == Density::Docked);
        let locators: Vec<_> = Control::LOCATORS.into_iter().filter(|locator| locator.enabled(preview)).collect();
        let rows = if three_d { 4 + usize::from(density == Density::Docked) + locators.len() } else { 3 };
        let standard_height = Spacing::STANDARD.height(rows, lines);
        let docked = density == Density::Docked || standard_height + 2.0 * MARGIN + 64.0 > available_height;
        // The Scene keeps at least one pixel of canvas above its docked preview.
        let spacing = if !docked || standard_height + 1.0 <= available_height { Spacing::STANDARD }
            else if !three_d && !diagnostics.is_empty() && Spacing::COMPACT.height(rows, lines) + 1.0 > available_height { Spacing::COMPACT_2D_WARNING }
            else { Spacing::COMPACT };
        let content_height = spacing.height(rows, lines);
        let height = if docked { content_height.min((available_height - 1.0).max(1.0)) } else { content_height };
        Some(Self { density, width, height, content_height, docked, spacing, status, diagnostics, counts, details, frames, frame_color, locators })
    }

    pub(super) fn scroll_offset(&self, preview: &ParticlePreview) -> f32 {
        let spacing = self.spacing;
        let three_d = preview.is_3d();
        let narrow = three_d && self.density == Density::Docked;
        let row = ROW + spacing.gap;
        let action_top = spacing.pad_y + row + (self.status.len() + usize::from(narrow)) as f32 * (spacing.line + spacing.gap);
        let offset = preview.input.scroll;
        let Some(focus) = preview.input.reveal_focus else { return offset.clamp(0.0, self.content_height - self.height); };
        let top = match focus {
            Control::Details => spacing.pad_y,
            Control::Play | Control::Step => action_top,
            Control::Restart | Control::Stop => action_top + if narrow { row } else { 0.0 },
            Control::Timeline => action_top + if narrow { 2.0 * row } else { row },
            Control::Frame => action_top + row * if narrow { 3.0 } else if three_d { 2.0 } else { 1.0 },
            Control::LocateIssue | Control::LocateBudget | Control::LocateTexture => {
                let locator = self.locators.iter().position(|control| *control == focus).unwrap_or_default();
                let lines = self.counts.len() + self.details.len() + self.diagnostics.len();
                action_top + (locator + if narrow { 4 } else { 3 }) as f32 * row + lines as f32 * (spacing.line + spacing.gap)
            }
            _ => offset,
        };
        let offset = if top < offset { top } else { offset.max(top + ROW - self.height) };
        offset.clamp(0.0, self.content_height - self.height)
    }
}
