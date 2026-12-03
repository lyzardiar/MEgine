use super::{collision::hotspots, *};
use crate::{particle_preview::{self, Playback}, state::FocusedInput};
use std::time::Instant;

const PREVIEW: &str = "ParticlePreview";
const CONTROLS: [&str; 7] = ["ParticlePreviewPlay", "ParticlePreviewStep", "ParticlePreviewRestart", "ParticlePreviewContacts",
    "ParticlePreviewTimeline", "ParticlePreviewFrame", "ParticlePreviewDetails"];
const TIMELINE: &str = CONTROLS[4];
const WARNING: &str = "ParticlePreview::Diagnostic";

impl Probe {
    fn sync_preview(&mut self, now: Instant) {
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, now);
    }

    fn seek_to(&mut self, now: Instant, step: u64) -> Result {
        for _ in 0..8 {
            self.sync_preview(now);
            let preview = &self.editor.state.particle_preview;
            if preview.frame() == step && preview.playback() == Playback::Paused { return Ok(()); }
        }
        Err(format!("preview did not settle on paused F{step}").into())
    }

    pub(super) fn warning(&mut self) -> Result<Value> {
        self.setup(COLLISION, "BudgetAndRegression", "T5_Emitter", None)?;
        let now = Instant::now();
        self.sync_preview(now);
        for _ in 0..2 {
            let tree = self.tree();
            self.click(&tree, CONTROLS[1])?;
        }
        let tree = self.tree();
        self.click(&tree, CONTROLS[6])?;
        let tree = self.tree();
        self.shot(&tree, "t5-warning-f2")?;
        let stats = budget(&self.editor.state.particle_preview);
        self.click(&tree, CONTROLS[1])?;
        let recovered = self.tree();
        self.shot(&recovered, "t5-recovered-f3")?;
        let f3_stats = budget(&self.editor.state.particle_preview);
        let f3_details = text_lines(&recovered, "ParticlePreview::Details", rect(&recovered, PREVIEW)?)?;
        require(self.editor.state.particle_preview.frame() == 3 && f3_stats == [4, 0, 0, 2, 0]
            && recovered.iter().all(|(_, n)| !n.name.starts_with(WARNING)) && f3_details.join(" ").contains("Skipped 0/2 · Clamped 0/0"),
            format!("T5 F3 did not clear warning and preserve cumulative skips: {f3_stats:?}, {f3_details:?}"))?;
        let strip = rect(&tree, PREVIEW)?;
        let scene = rect(&tree, "scene_view")?;
        let pane = node(&tree, PREVIEW)?.parent.and_then(|id| tree.get(id)).ok_or("Scene preview has no dock parent")?.computed_rect;
        require((scene.width - WIDTH).abs() < EPS && strip.width == scene.width && strip.x == scene.x
            && (strip.y - scene.y - scene.height).abs() < EPS && node(&tree, PREVIEW)?.style.corner_radius == 0.0
            && node(&tree, PREVIEW)?.parent == node(&tree, "scene_view")?.parent, "200 px preview strip is not docked below Scene")?;
        visible(&tree, node(&tree, PREVIEW)?, self.window()).map_err(|_| format!("Scene F2 warning strip {strip:?} is clipped within {pane:?}. F3 recovery passed."))?;
        let f2_hits = hotspots(&tree, strip, &CONTROLS)?;
        let warning = text_lines(&tree, WARNING, strip)?;
        require(tree.iter().filter(|(_, n)| n.name.starts_with(WARNING)).all(|(_, n)| n.style.text_color == pk::WARN),
            "budget warning lost its amber text token")?;
        let status = text_lines(&tree, "ParticlePreview::Status", strip)?;
        let details = text_lines(&tree, "ParticlePreview::Details", strip)?;
        require(stats == [4, 2, 2, 2, 0] && warning.len() > 1
            && compact(&warning.join(" ")) == compact(&format!("! {}", me_vfx::ParticleDiagnostic2D::CollisionBudgetExhausted))
            && status.join(" ").contains("Paused · F2") && details.join(" ").contains("Skipped 2/2 · Clamped 0/0"),
            format!("incomplete F2 warning, state or stats: {warning:?}, {status:?}, {details:?}, {stats:?}"))?;
        Ok(json!({ "scene": bounds(scene), "strip": bounds(strip), "corner_radius": 0, "center_hits": f2_hits,
            "warning_lines": warning, "status": status, "f2_details": details, "f3_details": f3_details,
            "fields": ["step_queries", "step_hits", "step_skips", "total_skips", "step_clamps"], "f2": stats, "f3": f3_stats }))
    }

    pub(super) fn isolation(&mut self) -> Result<Value> {
        self.setup(COLLISION, "BudgetAndRegression", "T5_Emitter", None)?;
        let now = Instant::now();
        self.sync_preview(now);
        let tree = self.tree();
        self.click(&tree, CONTROLS[1])?;
        let tree = self.tree();
        let scene = rect(&tree, "scene_view")?;
        let game = rect(&tree, "game_view")?;
        let inspector = rect(&tree, "InspectorBody")?;
        let scene_at = [scene.x + scene.width / 2.0, scene.y + scene.height / 2.0];
        require(hover_name(&tree, scene_at[0], scene_at[1]) == "scene_view", "no exposed Scene canvas for the drag check")?;
        let original_camera = self.editor.state.cam_target;
        self.move_to(&tree, scene_at);
        self.button(&tree, MouseButton::Middle, ElementState::Pressed);
        self.move_to(&tree, [scene_at[0] + 24.0, scene_at[1] + 8.0]);
        self.button(&tree, MouseButton::Middle, ElementState::Released);
        let camera = self.editor.state.cam_target;
        require(camera != original_camera && self.input.active_drag.is_none(), "ordinary Scene pan positive control failed")?;
        let author = self.editor.snapshot();
        let selected = self.editor.state.selected;
        let history = self.editor.history();
        let dirty = self.editor.state.scene_dirty;
        let scroll = self.editor.state.insp_scroll;
        let before_game = self.editor.compositor.capture_game(&mut self.editor.app, &mut self.editor.state, game)?;
        let tree = self.tree();
        // Contacts uses the same pink border for its on state as the keyboard focus outline.
        self.click(&tree, CONTROLS[3])?;
        let tree = self.tree();
        let at = hit(&tree, TIMELINE)?;
        self.move_to(&tree, at);
        self.button(&tree, MouseButton::Left, ElementState::Pressed);
        for point in [scene_at, center(game), center(inspector)] {
            self.move_to(&tree, point);
            self.button(&tree, MouseButton::Middle, ElementState::Pressed);
            self.button(&tree, MouseButton::Middle, ElementState::Released);
            require(self.input.active_drag.is_none() && self.editor.state.cam_target == camera
                && self.editor.state.focus_panel == FocusPanel::Scene, format!("timeline drag leaked at {point:?}"))?;
        }
        self.button(&tree, MouseButton::Left, ElementState::Released);
        let tree = self.tree();
        self.shot(&tree, "scene-timeline-focus")?;
        self.key(KeyCode::Home, false, None);
        self.seek_to(now, 0)?;
        self.key(KeyCode::ArrowRight, false, None);
        self.seek_to(now, 1)?;
        self.key(KeyCode::ArrowLeft, false, None);
        self.seek_to(now, 0)?;
        self.key(KeyCode::End, false, None);
        let tree = self.tree();
        let end = text_lines(&tree, "ParticlePreview::End", rect(&tree, PREVIEW)?)?.join(" ");
        let end = end.strip_prefix('F').ok_or("missing right timeline endpoint")?.parse::<u64>()?;
        self.seek_to(now, end)?;
        self.key(KeyCode::Home, false, None);
        self.seek_to(now, 0)?;
        let order = [CONTROLS[5], CONTROLS[6], CONTROLS[0], CONTROLS[1], CONTROLS[2], CONTROLS[3], TIMELINE];
        for (shift, targets) in [(false, order.to_vec()), (true, order.iter().rev().skip(1).copied().chain([TIMELINE]).collect())] {
            for target in targets {
                self.key(KeyCode::Tab, shift, None);
                let tree = self.tree();
                require(focused(&tree, PREVIEW)? == target, format!("Scene Tab missed {target}"))?;
                hit(&tree, target)?;
            }
        }
        for _ in 0..4 { self.key(KeyCode::Tab, false, None); }
        self.key(KeyCode::Space, false, None);
        require(self.editor.state.particle_preview.frame() == 1 && self.editor.state.particle_preview.playback() == Playback::Paused, "Space did not Step locally")?;
        self.key(KeyCode::Tab, false, None);
        self.key(KeyCode::Enter, false, None);
        self.seek_to(now, 0)?;
        let tree = self.tree();
        self.click(&tree, CONTROLS[5])?;
        self.key(KeyCode::Digit2, false, Some("2"));
        self.key(KeyCode::Enter, false, None);
        self.seek_to(now, 2)?;
        self.key(KeyCode::Tab, false, None);
        self.key(KeyCode::Tab, false, None);
        self.key(KeyCode::Enter, false, None);
        require(self.editor.state.particle_preview.playback() == Playback::Playing, "Enter did not start local playback")?;
        self.key(KeyCode::Space, false, None);
        self.seek_to(now, 2)?;
        let after_game = self.editor.compositor.capture_game(&mut self.editor.app, &mut self.editor.state, game)?;
        require(before_game == after_game && particle_preview::scene_quads(&self.editor.state, &self.editor.app, 2).is_none(), "local Scene preview changed Game pixels or draws")?;
        let state = &self.editor.state;
        require(!state.game_input.captured && state.game_input.pointer.is_empty() && state.game_input.key_presses.is_empty()
            && state.game_input.held_keys.is_empty() && state.game_input.typed_samples.is_empty()
            && state.focused_input == FocusedInput::None && state.numeric_field.is_none() && state.numeric_draft.is_empty()
            && state.insp_scroll == scroll && state.selected == selected && state.scene_dirty == dirty
            && state.cam_target == camera && self.input.active_drag.is_none() && self.editor.history() == history && self.editor.snapshot() == author,
            "Scene controls changed Game input, Scene drag, or Inspector selection/draft/author state")?;

        // The regular input paths must still work once they own focus.
        let field = "Particle2DField_duration";
        let tree = self.scroll_to(field, 32.0)?;
        self.click(&tree, field)?;
        self.key(KeyCode::Digit7, false, Some("7"));
        require(self.editor.state.numeric_field.as_deref() == Some(field) && self.editor.state.numeric_draft == "7", "Inspector input positive control failed")?;
        self.key(KeyCode::Escape, false, None);
        self.editor.state.enter_play_mode(&mut self.editor.app);
        let tree = self.tree();
        self.click(&tree, "game_view")?;
        self.key(KeyCode::ArrowRight, false, None);
        require(self.editor.state.game_captured() && !self.editor.state.game_input.key_presses.is_empty()
            && self.editor.state.particle_preview.playback() == Playback::Suspended, "Game input positive control failed")?;
        self.editor.state.exit_play_mode(&mut self.editor.app);
        Ok(json!({ "scene": bounds(scene), "game": bounds(game), "inspector": bounds(inspector), "drag_release": center(inspector),
            "tab": order, "shift_tab": order.iter().rev().skip(1).copied().chain([TIMELINE]).collect::<Vec<_>>(),
            "timeline_keys": ["Home=F0", "Right=F1", "Left=F0", &format!("End=F{end}")], "space_step": 1, "enter_restart": 0,
            "frame_input": 2, "keyboard_play_pause": true,
            "game_rgba_blake3": blake3::hash(before_game.as_raw()).to_hex().to_string(), "scene_game_inspector_positive_controls": true }))
    }
}

fn budget(preview: &particle_preview::ParticlePreview) -> [u64; 5] {
    let c = preview.stats().collision;
    [c.step_queries_used.into(), c.step_collided_hits.into(), c.step_budget_skipped_particles.into(), c.budget_skipped_particles, c.step_budget_clamped_substeps.into()]
}
