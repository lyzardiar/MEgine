//! Isolated Scene tile preview clock, toolbar and brush readout.

use crate::{kit, state::{EditorState, ViewportTab}, theme_ext::pk};
use me_app::{App, Time};
use me_asset::{TileAnimationClock, TileAnimationSampler};
use me_ecs::tilemap::{CellCoord, TileRef};
use me_render::sprite_assets::SpriteReference;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::time::Instant;

pub(crate) const TOGGLE: &str = "SceneTileAnimToggle";
pub(crate) const RESET: &str = "SceneTileAnimResetBtn";
pub(crate) const TOOL_WIDTH: f32 = 154.0;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum PreviewPlayback {
    #[default]
    Idle,
    Running,
    Paused,
}

#[derive(Default)]
pub(crate) struct EditorTilePreviewClock {
    playback: PreviewPlayback,
    clock: TileAnimationClock,
    remainder: f64,
    previous: Option<Instant>,
}

impl EditorTilePreviewClock {
    pub(crate) fn reset(&mut self) {
        self.clock.completed_steps = 0;
        self.remainder = 0.0;
        self.hold();
    }

    pub(crate) fn hold(&mut self) { self.previous = None; }

    fn advance(&mut self, now: Instant, time: &Time) {
        let Some(previous) = self.previous.replace(now) else {
            self.clock.fixed_dt = time.fixed_step_seconds().max(1e-4);
            return;
        };
        self.remainder += now.duration_since(previous).as_secs_f64().min(0.25);
        let steps = (self.remainder / self.clock.fixed_dt).floor() as u64;
        self.remainder -= steps as f64 * self.clock.fixed_dt;
        self.clock.completed_steps = self.clock.completed_steps.saturating_add(steps);
    }

    fn playing(&self) -> bool { self.playback == PreviewPlayback::Running }

    fn toggle(&mut self) {
        self.playback = match self.playback {
            PreviewPlayback::Idle | PreviewPlayback::Paused => PreviewPlayback::Running,
            PreviewPlayback::Running => PreviewPlayback::Paused,
        };
        self.hold();
    }

    fn clock(&self) -> Option<TileAnimationClock> {
        (self.playback != PreviewPlayback::Idle).then_some(self.clock)
    }
}

pub(crate) fn advance(state: &mut EditorState, app: &App, now: Instant) {
    let preview = &mut state.tile_preview_clock;
    if preview.playing() && !state.is_playing && state.scene_is_2d && state.dock.is_tab_active("scene_view") && !state.tools.frame_dbg.frozen(0) {
        preview.advance(now, app.world.resource::<Time>());
    } else { preview.hold(); }
}

pub(crate) fn click(id: &str, state: &mut EditorState) -> bool {
    if !matches!(id, TOGGLE | RESET) { return false; }
    if state.is_playing || !state.scene_is_2d || state.tools.frame_dbg.frozen(0) { return true; }
    let preview = &mut state.tile_preview_clock;
    if id == TOGGLE { preview.toggle(); }
    else { preview.reset(); }
    true
}

pub(crate) use me_render::tilemap::register_tile_animation_clock as register_runtime;

pub(crate) fn reset_runtime(app: &mut App) { me_render::tilemap::reset_tile_animation_clock(&mut app.world); }

pub(crate) fn runtime_clock(app: &App) -> TileAnimationClock { me_render::tilemap::tile_animation_clock(&app.world) }

pub(crate) fn view_clock(state: &EditorState, app: &App, tab: ViewportTab) -> Option<TileAnimationClock> {
    if state.is_playing { return Some(runtime_clock(app)); }
    if tab == ViewportTab::Scene && state.scene_is_2d { state.tile_preview_clock.clock() } else { None }
}

pub(crate) struct BrushAnimation {
    pub frames: Vec<SpriteReference>,
    sampler: TileAnimationSampler,
    clock: TileAnimationClock,
}

impl BrushAnimation {
    pub(crate) fn for_tile(state: &EditorState, tile: &TileRef) -> Option<Self> {
        let clock = state.tile_preview_clock.clock()?;
        crate::tile_palette::with_tile_assets(state, |index| {
            let tile = &index.resolve(tile.tile_guid, &tile.tile_path).ok()?.source.asset;
            let animation = tile.animation.as_ref().filter(|animation| animation.plays_at_runtime())?;
            let sampler = TileAnimationSampler::new(animation).ok()?;
            let frames = (0..animation.frames.len()).filter_map(|i| tile.sprite_reference(Some(i)))
                .map(|reference| SpriteReference { guid: Some(reference.sprite.guid), path: reference.sprite_path.to_owned(), slice_id: reference.sprite.slice_id }).collect();
            Some(Self { frames, sampler, clock })
        }).flatten()
    }

    pub(crate) fn frame(&self, cell: CellCoord) -> Option<&SpriteReference> {
        self.frames.get(self.sampler.sample_runtime(self.clock, cell.x, cell.y)?.frame_index)
    }
}

pub(crate) fn controls(tree: &mut UiTree, state: &EditorState, runtime: TileAnimationClock) -> UiNodeId {
    let group = tree.spawn("SceneTileAnimControls", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(TOOL_WIDTH), height: Some(24.0), flex_shrink: 0.0, gap: 2.0,
        align_items: Some(Align::Center), ..Default::default()
    });
    if state.is_playing {
        let mode = if state.game_live() { "Play" } else { "Paused" };
        let label = kit::text(tree, TOGGLE, &format!("{mode} · Step #{}", runtime.completed_steps), 12.0, pk::DIM, FontKind::Sans, Some(TOOL_WIDTH));
        tree.set_style(label, UiStyle { height: Some(24.0), fill_color: pk::INPUT, corner_radius: 5.0, text_align: TextAlign::Center, ellipsis: true, ..tree.get(label).unwrap().style });
        tree.add_child(group, label);
        return group;
    }
    let clock = state.tile_preview_clock.clock();
    let active = state.tile_preview_clock.playing();
    let label = clock.map_or_else(|| "Anim".into(), |clock| format!("Anim · t={}", clock.completed_steps));
    let glyph = if active { ic::PAUSE } else { ic::PLAY };
    let toggle = kit::text_btn(tree, state, TOGGLE, Some(glyph), &label, false, 24.0, active, active, pk::TEXT);
    let style = tree.get(toggle).unwrap().style;
    tree.set_style(toggle, UiStyle {
        width: Some(style.width.unwrap_or(0.0).min(TOOL_WIDTH - 26.0)), clip_children: true,
        border_color: if active { pk::OK } else { style.border_color }, ..style
    });
    tree.add_child(group, toggle);
    if clock.is_some() {
        let reset = kit::text_btn(tree, state, RESET, None, "⏮", false, 24.0, false, false, pk::TEXT);
        tree.set_style(reset, UiStyle { width: Some(24.0), pad: Some([4.0, 0.0, 4.0, 0.0]), ..tree.get(reset).unwrap().style });
        tree.add_child(group, reset);
    }
    group
}

pub(crate) fn brush_readout(state: &EditorState, tile: &TileRef, cell: CellCoord, clock: Option<TileAnimationClock>) -> Option<String> {
    let (mut text, binding) = crate::tile_palette::with_tile_assets(state, |index| {
        let source = index.resolve(tile.tile_guid, &tile.tile_path).ok()?.source;
        let asset = &source.asset;
        let animation = asset.animation.as_ref()?;
        let sampler = TileAnimationSampler::new(animation).ok()?;
        let count = animation.frames.len();
        let phase = sampler.phase_ticks(cell.x, cell.y);
        let period = sampler.period_ticks();
        if let Some((clock, sample)) = clock.and_then(|clock| Some((clock, sampler.sample_runtime(clock, cell.x, cell.y)?))) {
            let tick = clock.tick(animation);
            let frame = sample.frame_index;
            let sprite = asset.sprite_reference(Some(frame))?;
            let text = format!("φ={phase}/{period} · t={tick} → Frame #{frame}/{count} (Slice #{})", sprite.sprite.slice_id);
            Some((text, Some((sprite.sprite, sprite.sprite_path.to_owned(), asset.sprite_slice_id))))
        } else {
            let name = source.relative.rsplit('/').next().unwrap_or(&source.relative).trim_end_matches(".tile.ron");
            let mode = if !animation.enabled { "Anim Off" } else if animation.speed == 0.0 { "Speed 0" } else { "Preview Off" };
            Some((format!("{name} (Anim {count}f · φ={phase}/{period} · {mode})"), None))
        }
    }).flatten()?;
    if let Some((sprite, path, base)) = binding && !crate::tile_palette::rule_sprite_available(state, sprite, &path) {
        text.push_str(&format!(" · Fallback → Base #{base}"));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn tile_scene_controls_use_green_border_and_read_only_play_label() {
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        let mut tree = UiTree::new();
        assert!(click(TOGGLE, &mut state));
        controls(&mut tree, &state, TileAnimationClock::default());
        let toggle = tree.iter().find_map(|(_, node)| (node.name == TOGGLE).then_some(node)).unwrap();
        assert_eq!(toggle.style.border_color, pk::OK);
        assert!(tree.iter().any(|(_, node)| node.name == RESET));
        state.is_playing = true;
        state.is_paused = true;
        let clock = TileAnimationClock { completed_steps: 9, ..Default::default() };
        let mut tree = UiTree::new();
        controls(&mut tree, &state, clock);
        assert!(tree.iter().any(|(_, node)| node.name == TOGGLE && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Paused · Step #9")));
        assert!(!tree.iter().any(|(_, node)| node.name == RESET));
    }

    #[test]
    fn tile_scene_preview_pause_flow_keeps_frame_until_resume_or_reset() {
        let mut app = App::new();
        app.world.insert_resource(Time::default());
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        let now = Instant::now();
        let steps = |state: &EditorState| view_clock(state, &app, ViewportTab::Scene).unwrap().completed_steps;

        assert!(click(TOGGLE, &mut state));
        advance(&mut state, &app, now);
        advance(&mut state, &app, now + Duration::from_millis(36));
        assert_eq!(steps(&state), 2);

        assert!(click(TOGGLE, &mut state));
        advance(&mut state, &app, now + Duration::from_secs(1));
        assert_eq!(steps(&state), 2);
        assert!(view_clock(&state, &app, ViewportTab::Game).is_none());
        let mut tree = UiTree::new();
        controls(&mut tree, &state, TileAnimationClock::default());
        assert!(tree.iter().any(|(_, node)| node.name == RESET));
        assert_ne!(tree.iter().find(|(_, node)| node.name == TOGGLE).unwrap().1.style.border_color, pk::OK);

        assert!(click(TOGGLE, &mut state));
        advance(&mut state, &app, now + Duration::from_secs(2));
        assert_eq!(steps(&state), 2);
        advance(&mut state, &app, now + Duration::from_millis(2018));
        assert_eq!(steps(&state), 3);
        assert!(click(TOGGLE, &mut state));
        assert!(click(RESET, &mut state));
        advance(&mut state, &app, now + Duration::from_secs(3));
        assert_eq!(steps(&state), 0);
    }

    #[test]
    fn tile_play_clock_counts_only_completed_fixed_substeps() {
        let mut app = App::new();
        register_runtime(&mut app);
        reset_runtime(&mut app);
        assert_eq!(runtime_clock(&app).completed_steps, 0);
        app.tick_edit_only();
        assert_eq!(runtime_clock(&app).completed_steps, 0);
        app.tick_fixed_once();
        assert_eq!(runtime_clock(&app).completed_steps, 1);
        for _ in 0..3 { app.tick_edit_only(); }
        assert_eq!(runtime_clock(&app).completed_steps, 1);
        app.tick(0.055);
        assert_eq!(runtime_clock(&app).completed_steps, 4);
        reset_runtime(&mut app);
        assert_eq!(runtime_clock(&app).completed_steps, 0);
    }

    #[test]
    fn tile_preview_clock_hold_reset_and_reentry_start_at_f00() {
        let mut preview = EditorTilePreviewClock::default();
        assert!(preview.clock().is_none());
        preview.toggle();
        let now = Instant::now();
        let time = Time::default();
        preview.advance(now, &time);
        assert_eq!(preview.clock().unwrap().completed_steps, 0);
        preview.advance(now + Duration::from_millis(18), &time);
        assert_eq!(preview.clock().unwrap().completed_steps, 1);
        preview.hold();
        preview.advance(now + Duration::from_secs(10), &time);
        assert_eq!(preview.clock().unwrap().completed_steps, 1);
        preview.reset();
        preview.advance(now + Duration::from_secs(20), &time);
        assert_eq!(preview.clock().unwrap().completed_steps, 0);
    }
}
