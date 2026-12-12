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
pub(crate) const STOP: &str = "SceneTileAnimStopBtn";
const STATUS: &str = "SceneTileAnimStatus";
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
    fn reset(&mut self) {
        self.clock.completed_steps = 0;
        self.remainder = 0.0;
        self.hold();
    }

    pub(crate) fn hold(&mut self) { self.previous = None; }

    fn advance(&mut self, now: Instant, time: &Time) {
        let Some(previous) = self.previous.replace(now) else {
            // Pausing or visiting Play cannot reinterpret a nonzero edit cursor at a new fixed rate.
            if self.clock.completed_steps == 0 && self.remainder == 0.0 {
                self.clock.fixed_dt = time.fixed_step_seconds().max(1e-4);
            }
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

    fn status(&self, frozen: bool) -> String {
        let mode = match self.playback {
            PreviewPlayback::Idle => return if frozen { "Anim frozen" } else { "Anim stopped" }.into(),
            _ if frozen => "Frozen",
            PreviewPlayback::Running => "Playing",
            PreviewPlayback::Paused => "Paused",
        };
        let seconds = self.clock.completed_steps as f64 * self.clock.fixed_dt;
        let time = if seconds < 60.0 {
            format!("{seconds:.2}s")
        } else {
            let whole = seconds as u64;
            format!("{}:{:02}", whole / 60, whole % 60)
        };
        format!("{mode} {time}")
    }
}

pub(crate) fn advance(state: &mut EditorState, app: &App, now: Instant) {
    let preview = &mut state.tile_preview_clock;
    if preview.playing() && !state.is_playing && state.scene_is_2d && state.dock.is_tab_active("scene_view") && !state.tools.frame_dbg.frozen(0) {
        preview.advance(now, app.world.resource::<Time>());
    } else { preview.hold(); }
}

pub(crate) fn click(id: &str, state: &mut EditorState) -> bool {
    if !matches!(id, TOGGLE | RESET | STOP) { return false; }
    if state.is_playing || !state.scene_is_2d || state.tools.frame_dbg.frozen(0) { return true; }
    let preview = &mut state.tile_preview_clock;
    match id {
        TOGGLE => preview.toggle(),
        RESET => preview.reset(),
        STOP => *preview = EditorTilePreviewClock::default(),
        _ => unreachable!(),
    }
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
    let preview = &state.tile_preview_clock;
    let frozen = state.tools.frame_dbg.frozen(0);
    if !state.is_playing && !frozen {
        let (glyph, label) = match preview.playback {
            PreviewPlayback::Idle => (ic::PLAY, "Play tile animation preview"),
            PreviewPlayback::Running => (ic::PAUSE, "Pause tile animation preview"),
            PreviewPlayback::Paused => (ic::PLAY, "Resume tile animation preview"),
        };
        let toggle = anim_button(tree, state, TOGGLE, glyph, label, preview.playing());
        tree.add_child(group, toggle);
        if preview.clock().is_some() {
            let reset = anim_button(tree, state, RESET, ic::ROTATE_CCW, "Reset tile animation preview to start", false);
            let stop = anim_button(tree, state, STOP, ic::SQUARE, "Stop tile animation preview", false);
            tree.add_child(group, reset);
            tree.add_child(group, stop);
        }
    }
    let status = if state.is_playing {
        let mode = if state.game_live() { "Play" } else { "Paused" };
        format!("{mode} · Step #{}", runtime.completed_steps)
    } else {
        preview.status(frozen)
    };
    let label = kit::text_grow(tree, STATUS, &status, 11.0, pk::TEXT, FontKind::Sans);
    tree.add_child(group, label);
    group
}

fn anim_button(tree: &mut UiTree, state: &EditorState, id: &str, glyph: char, label: &str, active: bool) -> UiNodeId {
    let button = kit::icon_btn(tree, state, id, glyph, 22.0, 13.0, active, if active { pk::OK } else { pk::TEXT });
    let node = tree.get_mut(button).unwrap();
    node.accessible_label = Some(label.into());
    if active {
        node.style.border_width = 1.0;
        node.style.border_color = pk::OK;
    }
    button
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
        assert!(tree.iter().any(|(_, node)| node.name == STOP));
        state.is_playing = true;
        state.is_paused = true;
        let clock = TileAnimationClock { completed_steps: 9, ..Default::default() };
        let mut tree = UiTree::new();
        controls(&mut tree, &state, clock);
        assert!(tree.iter().any(|(_, node)| node.name == STATUS && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Paused · Step #9")));
        assert!(!tree.iter().any(|(_, node)| matches!(node.name.as_str(), TOGGLE | RESET | STOP)));
    }

    #[test]
    fn tile_scene_preview_pause_flow_keeps_frame_until_resume_or_reset() {
        let mut app = App::new();
        app.world.insert_resource(Time::default());
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        let now = Instant::now();
        let steps = |state: &EditorState| state.tile_preview_clock.clock().unwrap().completed_steps;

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
        assert!(tree.iter().any(|(_, node)| node.name == STATUS
            && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Paused 0.03s")));

        app.world.resource_mut::<Time>().fixed_dt = 1.0 / 30.0;
        assert!(click(TOGGLE, &mut state));
        advance(&mut state, &app, now + Duration::from_secs(2));
        assert_eq!(steps(&state), 2);
        advance(&mut state, &app, now + Duration::from_millis(2018));
        assert_eq!(steps(&state), 3);
        assert!(click(TOGGLE, &mut state));
        assert!(click(RESET, &mut state));
        advance(&mut state, &app, now + Duration::from_secs(3));
        assert_eq!(steps(&state), 0);
        assert!(click(STOP, &mut state));
        assert!(view_clock(&state, &app, ViewportTab::Scene).is_none());
        assert_eq!(state.tile_preview_clock.status(false), "Anim stopped");
    }

    #[test]
    fn tile_scene_preview_play_lifecycle_preserves_edit_clock() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        state.scene_is_2d = true;
        state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        let baseline = app.world.resource::<me_scene::TransactionLog>().undo_len();
        let now = Instant::now();

        assert!(click(TOGGLE, &mut state));
        advance(&mut state, &app, now);
        advance(&mut state, &app, now + Duration::from_millis(110));
        let edit_clock = view_clock(&state, &app, ViewportTab::Scene).unwrap();
        assert_eq!(edit_clock.completed_steps, 6);
        assert!(view_clock(&state, &app, ViewportTab::Game).is_none());
        state.dock.maximized = Some(me_ui::DockTab::new("game_view", "Game", true));
        advance(&mut state, &app, now + Duration::from_secs(1));
        state.dock.maximized = None;
        advance(&mut state, &app, now + Duration::from_secs(2));
        assert_eq!(view_clock(&state, &app, ViewportTab::Scene), Some(edit_clock));

        assert!(click(TOGGLE, &mut state));
        state.enter_play_mode(&mut app);
        assert!(state.is_playing);
        for tab in [ViewportTab::Scene, ViewportTab::Game] {
            assert_eq!(view_clock(&state, &app, tab).unwrap().completed_steps, 0);
        }
        assert!(click(STOP, &mut state));
        state.step_play_frame(&mut app);
        assert_eq!(view_clock(&state, &app, ViewportTab::Game).unwrap().completed_steps, 1);
        state.exit_play_mode(&mut app);

        assert_eq!(view_clock(&state, &app, ViewportTab::Scene), Some(edit_clock));
        assert!(view_clock(&state, &app, ViewportTab::Game).is_none());
        assert!(!state.tile_preview_clock.playing());
        assert!(click(STOP, &mut state));
        assert!(view_clock(&state, &app, ViewportTab::Scene).is_none());
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), baseline);
        assert!(!state.scene_dirty);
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
