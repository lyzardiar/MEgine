//! Scene-only particle preview strip in the existing editor palette.

use super::{MAX_FRAME, ParticlePreview, Playback, input::{Control, ROOT, TITLE}, scene};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const MARGIN: f32 = 8.0;
const ROW: f32 = 23.0;
const LINE: f32 = 17.0;
const GAP: f32 = 3.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Density { Wide, Icons, Docked }

impl Density {
    fn at(width: f32) -> Self {
        if width >= 300.0 { Self::Wide } else if width >= 260.0 { Self::Icons } else { Self::Docked }
    }
}

struct Layout {
    density: Density,
    width: f32,
    height: f32,
    docked: bool,
    status: Vec<String>,
    diagnostics: Vec<String>,
    counts: Vec<String>,
    details: Vec<String>,
    frames: Vec<String>,
    frame_color: [f32; 4],
}

fn wrap(text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            let trial = format!("{line} {word}");
            if kit::measure(&trial, 11.0, FontKind::Sans) <= width { line = trial; continue; }
            lines.push(std::mem::take(&mut line));
        }
        if kit::measure(word, 11.0, FontKind::Sans) > width {
            for ch in word.chars() {
                line.push(ch);
                if kit::measure(&line, 11.0, FontKind::Sans) > width && line.len() > ch.len_utf8() {
                    line.pop();
                    lines.push(std::mem::take(&mut line));
                    line.push(ch);
                }
            }
        } else {
            line.push_str(word);
        }
    }
    if !line.is_empty() { lines.push(line); }
    lines
}

impl Layout {
    fn new(state: &EditorState, scene_width: f32, available_height: f32) -> Option<Self> {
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
        let status = wrap(&format!("{playback} · {ms:.1} ms"), inner);
        let issue = target.error.as_deref().map(str::to_owned).or_else(|| preview.feedback.map(str::to_owned))
            .or_else(|| preview.completed.as_ref().and_then(|completed| scene::diagnostic(&completed.simulation)).map(ToString::to_string));
        let diagnostics = issue.as_ref().map_or_else(Vec::new, |issue| wrap(&format!("!  {issue}"), inner));
        let stats = preview.stats();
        let seed = preview.seed().map_or("—".into(), |seed| seed.to_string());
        let counts = if density != Density::Docked || preview.input.details_open {
            wrap(&format!("Seed {seed} · Alive {}/{} · Dropped {}", stats.alive, target.config.max_particles, stats.dropped_capacity), inner)
        } else { Vec::new() };
        let mut details = if preview.input.details_open {
            wrap(&format!("Requested {} · Spawned {} · Expired {}", stats.requested, stats.spawned, stats.expired), inner)
        } else { Vec::new() };
        if target.config.collision.enabled && (density != Density::Docked || preview.input.details_open) {
            let c = stats.collision;
            details.extend(wrap(&format!("Queries {}/{} · Hits {}/{} · Killed {}/{} · Skipped {}/{} · Clamped {}/{}",
                c.step_queries_used, target.config.collision.max_queries_per_step, c.step_collided_hits, c.collided_hits,
                c.step_killed_collision, c.killed_collision, c.step_budget_skipped_particles, c.budget_skipped_particles,
                c.step_budget_clamped_substeps, c.budget_clamped_substeps), inner));
            if preview.input.details_open && let Some(hit) = c.last_hit {
                details.extend(wrap(&format!("Last Hit #{} · ({:.4}, {:.4})", hit.particle_ordinal, hit.hit_point[0], hit.hit_point[1]), inner));
            }
        }
        let (frames, missing) = preview.frame_readout(state).map_or_else(|| (Vec::new(), false), |(text, missing)| (wrap(&text, inner), missing));
        let frame_color = if missing { pk::ERR } else { pk::TEXT };
        let lines = status.len() + diagnostics.len() + counts.len() + details.len() + frames.len();
        let height = 2.0 * MARGIN + 3.0 * ROW + lines as f32 * LINE + (2 + lines) as f32 * GAP;
        let docked = density == Density::Docked || height + 2.0 * MARGIN + 64.0 > available_height;
        Some(Self { density, width, height, docked, status, diagnostics, counts, details, frames, frame_color })
    }
}

/// Reserve the strip as a sibling of the viewport when it cannot safely float over the Scene.
pub(crate) fn reserved_height(state: &EditorState, width: f32, available_height: f32) -> f32 {
    if state.tools.frame_dbg.frozen(0) { return 0.0; }
    Layout::new(state, width, available_height).filter(|layout| layout.docked).map_or(0.0, |layout| layout.height)
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, pane: UiNodeId, viewport: UiNodeId, width: f32, viewport_height: f32, reserved: f32) {
    if state.tools.frame_dbg.frozen(0) { return; }
    let preview = &state.particle_preview;
    let Some(layout) = Layout::new(state, width, viewport_height + reserved) else { return };
    let floating = reserved == 0.0;
    let root = tree.spawn(ROOT, WidgetKind::Panel, UiStyle {
        width: Some(layout.width), height: Some(layout.height), direction: FlexDir::Column, flex_shrink: 0.0,
        padding: MARGIN, gap: GAP, fill_color: pk::FLOAT_BG, border_color: pk::FLOAT_BORDER, border_width: 1.0,
        corner_radius: if floating { 5.0 } else { 0.0 }, overlay: floating,
        absolute_pos: floating.then_some([width - layout.width - MARGIN, (viewport_height - layout.height - MARGIN).max(0.0)]),
        ..Default::default()
    });
    tree.add_child(if floating { viewport } else { pane }, root);
    let name = &preview.target.as_ref().unwrap().name;
    let header = row(tree, root, "Title");
    let title = kit::text_grow(tree, TITLE, &format!("Particle Preview · {name}"), 11.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(header, title);
    let details = button(tree, state, Control::Details, Some(if preview.input.details_open { ic::CHEVRON_UP } else { ic::CHEVRON_DOWN }));
    tree.add_child(header, details);

    lines(tree, root, "Status", &layout.status, pk::HI);

    let controls = row(tree, root, "Controls");
    let icons = layout.density == Density::Icons;
    let play_icon = if preview.mode == Playback::Playing { ic::PAUSE } else { ic::PLAY };
    for (control, glyph) in [(Control::Play, play_icon), (Control::Step, ic::ARROW_RIGHT), (Control::Restart, ic::ROTATE_CCW)] {
        let id = button(tree, state, control, icons.then_some(glyph));
        tree.add_child(controls, id);
    }

    if preview.target.as_ref().is_some_and(|target| target.config.collision.enabled) {
        let contacts = button(tree, state, Control::Contacts, (layout.density != Density::Wide).then_some(ic::CROSSHAIR));
        if preview.input.contacts {
            let style = tree.get(contacts).unwrap().style;
            tree.set_style(contacts, UiStyle { border_color: pk::PINK, border_width: 1.0, ..style });
        }
        tree.add_child(controls, contacts);
    }
    let slider_row = row(tree, root, "Seek");
    let left = kit::text(tree, "ParticlePreview::Start", "F0", 11.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(slider_row, left);
    let track = timeline(tree, preview);
    tree.add_child(slider_row, track);
    let end = kit::text(tree, "ParticlePreview::End", &format!("F{}", preview.axis_end), 11.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(slider_row, end);

    if layout.density == Density::Wide {
        let label = kit::text(tree, "ParticlePreview::GoToLabel", "Go to Step", 11.0, pk::TEXT, FontKind::Sans, None);
        tree.add_child(slider_row, label);
    }
    let frame_focused = preview.input.focus == Some(Control::Frame);
    let value = if frame_focused { preview.input.draft.clone() } else { format!("F{}", preview.frame().min(u64::from(MAX_FRAME))) };
    let frame = kit::search_box(tree, Control::Frame.id(), &value, "Go to Step", frame_focused, "");
    let mut style = tree.get(frame).unwrap().style;
    style.width = Some(63.0);
    style.height = Some(ROW - 1.0);
    style.flex_grow = 0.0;
    style.flex_shrink = 0.0;
    style.text_color = if Control::Frame.enabled(preview) { pk::HI } else { pk::MUTED };
    if frame_focused && preview.feedback.is_some() { style.border_color = pk::WARN; }
    tree.set_style(frame, style);
    tree.add_child(slider_row, frame);

    lines(tree, root, "Counts", &layout.counts, pk::TEXT);
    lines(tree, root, "Details", &layout.details, pk::TEXT);
    lines(tree, root, "Frames", &layout.frames, layout.frame_color);
    lines(tree, root, "Diagnostic", &layout.diagnostics, pk::WARN);

    let hint = if state.hovered == TITLE { Some(name.as_str()) } else {
        Control::ALL.into_iter().find(|control| state.hovered == control.id())
            .or(preview.input.focus.filter(|control| matches!(control, Control::Frame | Control::Details) || icons && matches!(control, Control::Play | Control::Step | Control::Restart)))
            .filter(|control| icons || matches!(control, Control::Frame | Control::Details))
            .map(|control| control.label(preview))
    };
    if let Some(hint) = hint { tooltip(tree, root, hint, layout.width); }
}

fn row(tree: &mut UiTree, root: UiNodeId, name: &str) -> UiNodeId {
    let row = kit::row(tree, format!("ParticlePreview::{name}"), ROW, 4.0, [0.0, 0.0]);
    tree.add_child(root, row);
    row
}

fn lines(tree: &mut UiTree, root: UiNodeId, name: &str, lines: &[String], color: [f32; 4]) {
    for (index, line) in lines.iter().enumerate() {
        let node = if name == "Frames" && index == 0 { "ParticlePreview::Frames".into() } else { format!("ParticlePreview::{name}{index}") };
        let id = kit::text_grow(tree, node, line, 11.0, color, FontKind::Sans);
        tree.set_style(id, UiStyle { width: None, height: Some(LINE), flex_grow: 0.0, flex_shrink: 0.0, ..tree.get(id).unwrap().style });
        tree.add_child(root, id);
    }
}

fn button(tree: &mut UiTree, state: &EditorState, control: Control, icon: Option<char>) -> UiNodeId {
    let preview = &state.particle_preview;
    let enabled = control.enabled(preview);
    let color = if enabled { pk::HI } else { pk::MUTED };
    let id = if let Some(icon) = icon {
        kit::icon_btn(tree, state, control.id(), icon, ROW, 13.0, false, color)
    } else {
        kit::text_btn(tree, state, control.id(), None, control.label(preview), false, ROW, true, false, color)
    };
    let mut style = tree.get(id).unwrap().style;
    if !enabled { style.fill_color = pk::CLEAR; }
    if preview.input.focus == Some(control) {
        style.border_color = pk::PINK;
        style.border_width = 1.0;
    }
    tree.set_style(id, style);
    id
}

fn timeline(tree: &mut UiTree, preview: &ParticlePreview) -> UiNodeId {
    let enabled = Control::Timeline.enabled(preview);
    let focused = preview.input.focus == Some(Control::Timeline);
    let track = tree.spawn(Control::Timeline.id(), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(0.0), flex_grow: 1.0, height: Some(ROW - 1.0), align_items: Some(Align::Center),
        padding: 4.0, corner_radius: 4.0, border_width: 1.0, border_color: if focused { pk::PINK } else { pk::INPUT_BORDER },
        fill_color: pk::INPUT, ..Default::default()
    });
    let progress = preview.axis_frame() as f32 / preview.axis_end.max(1) as f32;
    let range = tree.spawn("ParticlePreviewTimeline::Range", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, height: Some(3.0), flex_grow: 1.0, width: Some(0.0), align_items: Some(Align::Center),
        fill_color: pk::FLOAT_BORDER, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(track, range);
    let elapsed = tree.spawn("ParticlePreviewTimeline::Elapsed", WidgetKind::Panel, UiStyle {
        width: Some(0.0), height: Some(3.0), flex_grow: progress, corner_radius: 0.0, fill_color: if enabled { pk::PINK } else { pk::MUTED }, ..Default::default()
    });
    let thumb = tree.spawn("ParticlePreviewTimeline::Thumb", WidgetKind::Panel, UiStyle {
        width: Some(7.0), height: Some(10.0), corner_radius: 3.0, flex_shrink: 0.0,
        fill_color: if enabled { pk::HI } else { pk::MUTED }, ..Default::default()
    });
    let remaining = tree.spawn("ParticlePreviewTimeline::Remaining", WidgetKind::Panel, UiStyle { width: Some(0.0), flex_grow: 1.0 - progress, ..Default::default() });
    for id in [elapsed, thumb, remaining] { tree.add_child(range, id); }
    track
}

fn tooltip(tree: &mut UiTree, root: UiNodeId, hint: &str, panel_width: f32) {
    let width = (kit::measure(hint, 11.0, FontKind::Sans) + 16.0).min(panel_width);
    let text = wrap(hint, width - 10.0);
    let height = text.len() as f32 * LINE + 8.0;
    let tip = tree.spawn("ParticlePreview::Tooltip", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, -height]), width: Some(width), height: Some(height), padding: 4.0,
        overlay: true, fill_color: pk::POPOVER, border_color: pk::FLOAT_BORDER, border_width: 1.0, corner_radius: 3.0,
        ..Default::default()
    });
    tree.add_child(root, tip);
    lines(tree, tip, "TooltipLabel", &text, pk::HI);
}
