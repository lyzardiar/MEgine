use super::*;
use crate::particle_preview::{self, Playback};
use me_vfx::{ParticleLimitVelocity2D, ParticleSystem2D};
use std::time::Instant;

const FOLD: &str = "Particle2DFoldLimitVelocity";
const ENABLED: &str = "Particle2DLimitVelocityEnabled";
const SPEED: &str = "Particle2DField_limit_velocity.speed_limit";
const DAMPEN: &str = "Particle2DField_limit_velocity.dampen";
const ERROR: &str = "Particle2D::note-limit_velocity.speed_limit-error::text-";

impl Probe {
    pub(super) fn limit_velocity(&mut self) -> Result<Value> {
        let mut cases = Vec::new();
        for width in [360.0, 200.0] {
            let emitter = self.setup(super::super::PACK, "Main", super::super::MAIN, None)?;
            self.set_inspector_width(width);
            let authored = |probe: &Self| probe.editor.app.world.get::<ParticleSystem2D>(emitter).unwrap().limit_velocity;
            let initial = authored(self);
            let history = self.editor.history();
            let tree = self.scroll_to(FOLD, 48.0)?;
            let checkbox = rect(&tree, ENABLED)?;
            require(checkbox.width >= 20.0 && checkbox.height >= 20.0, "Limit Velocity checkbox needs a 20 px hit rectangle")?;
            self.click(&tree, FOLD)?;
            let tree = self.tree();
            require(self.editor.history() == history && matches!(node(&tree, SPEED)?.kind, WidgetKind::Panel)
                && matches!(node(&tree, DAMPEN)?.kind, WidgetKind::Panel), "opening disabled Limit Velocity must show read-only values")?;
            self.key(KeyCode::Tab, false, None);
            require(crate::inspector_particle_2d::focused_control(&self.editor.state) == Some(ENABLED), "Tab did not reach Limit Velocity checkbox")?;
            self.key(KeyCode::Space, false, None);
            require(authored(self).enabled && self.editor.history() == (history.0 + 1, 0), "Space must enable Limit Velocity in one transaction")?;
            self.key(KeyCode::Tab, false, None);
            require(self.editor.state.numeric_field.as_deref() == Some(SPEED), "Tab did not reach Speed Limit")?;
            self.key(KeyCode::Tab, false, None);
            require(self.editor.state.numeric_field.as_deref() == Some(DAMPEN), "Tab did not reach Dampen")?;
            self.key(KeyCode::Tab, true, None);
            require(self.editor.state.numeric_field.as_deref() == Some(SPEED), "Shift+Tab did not return to Speed Limit")?;
            let now = Instant::now();
            particle_preview::sync(&mut self.editor.state, &mut self.editor.app, now);
            super::super::noise::control(&mut self.editor.state, &mut self.editor.app, "ParticlePreviewStep")?;
            let dirty = self.editor.state.scene_dirty;
            for invalid in ["", "NaN", "inf", "junk", "-0.01", "1001"] {
                self.editor.state.numeric_draft = invalid.into();
                self.key(KeyCode::Enter, false, None);
                require(self.editor.state.numeric_field.as_deref() == Some(SPEED) && self.editor.state.numeric_draft == invalid
                    && self.editor.history() == (history.0 + 1, 0) && self.editor.state.scene_dirty == dirty
                    && self.editor.state.particle_preview.frame() == 1, "invalid Speed Limit modified the document, history or preview")?;
            }
            self.key(KeyCode::Tab, false, None);
            let tree = self.scroll_to(SPEED, 38.0)?;
            let body = rect(&tree, "InspectorBody")?;
            let errors = text_lines(&tree, ERROR, body)?;
            require(compact(&errors.join(" ")) == compact("Enter a finite speed from 0 to 1000. Restored committed value.")
                && self.editor.state.numeric_field.as_deref() == Some(DAMPEN), "invalid blur must restore Speed Limit and retain its error")?;
            require(horizontal_overflow(&tree, "Particle2D", body) <= EPS && (width != 200.0 || errors.len() > 1), "Limit Velocity error overflows the Inspector")?;
            for invalid in ["", "NaN", "inf", "junk", "-0.01", "1.01"] {
                self.editor.state.numeric_draft = invalid.into();
                self.key(KeyCode::Enter, false, None);
                require(self.editor.state.numeric_field.as_deref() == Some(DAMPEN) && authored(self).dampen == initial.dampen
                    && self.editor.history() == (history.0 + 1, 0) && self.editor.state.particle_preview.frame() == 1,
                    "invalid Dampen modified the author tuple, history or preview")?;
            }
            self.key(KeyCode::Tab, true, None);
            super::super::noise::seek(&mut self.editor.state, &mut self.editor.app, 120)?;
            require(self.editor.state.particle_preview.playback() == Playback::Seeking(120)
                && self.editor.state.particle_preview.frame() == 1, "pending seek must retain the completed F1 preview")?;
            self.editor.state.numeric_draft = "4".into();
            self.key(KeyCode::Enter, false, None);
            particle_preview::sync(&mut self.editor.state, &mut self.editor.app, now);
            particle_preview::sync(&mut self.editor.state, &mut self.editor.app, now);
            require(self.editor.state.particle_preview.playback() == Playback::Ready && self.editor.state.particle_preview.frame() == 0
                && self.editor.history() == (history.0 + 2, 0), "legal Speed Limit edit must create one transaction and reset to Ready F0")?;
            let tree = self.scroll_to(DAMPEN, 68.0)?;
            self.click(&tree, DAMPEN)?;
            self.editor.state.numeric_draft = ".25".into();
            self.key(KeyCode::Enter, false, None);
            let tree = self.scroll_to(ENABLED, 48.0)?;
            self.click(&tree, ENABLED)?;
            let disabled = ParticleLimitVelocity2D { enabled: false, speed_limit: 4.0, dampen: 0.25 };
            require(authored(self) == disabled && self.editor.history() == (history.0 + 4, 0), "disable must preserve both author values")?;
            for value in [ParticleLimitVelocity2D { enabled: true, ..disabled },
                ParticleLimitVelocity2D { enabled: true, speed_limit: 4.0, ..initial },
                ParticleLimitVelocity2D { enabled: true, ..initial }, initial] {
                require(self.editor.state.undo(&mut self.editor.app).is_some() && authored(self) == value, "Limit Velocity undo did not restore the author tuple")?;
            }
            require(!self.editor.state.scene_dirty, "undo to the saved Limit Velocity state must clear the dirty flag")?;
            for _ in 0..4 { require(self.editor.state.redo(&mut self.editor.app).is_some(), "missing Limit Velocity redo")?; }
            require(authored(self) == disabled && self.editor.history() == (history.0 + 4, 0), "Limit Velocity redo did not restore the disabled tuple")?;
            let tree = self.scroll_to(ENABLED, 48.0)?;
            self.click(&tree, ENABLED)?;
            for (field, number) in [(SPEED, "0"), (SPEED, "1e3"), (DAMPEN, "0"), (DAMPEN, "1"), (DAMPEN, ".5")] {
                let tree = self.scroll_to(field, 64.0)?;
                self.click(&tree, field)?;
                self.editor.state.numeric_draft = number.into();
                let before = self.editor.history().0;
                self.key(KeyCode::Enter, false, None);
                let value = authored(self);
                let stored = if field == SPEED { value.speed_limit } else { value.dampen };
                require(stored == number.parse::<f32>()? && self.editor.history().0 == before + 1, "valid endpoint needs one committed field edit")?;
            }
            let tree = self.scroll_to(DAMPEN, 64.0)?;
            self.click(&tree, DAMPEN)?;
            self.editor.state.numeric_draft = "0.75".into();
            let history = self.editor.history();
            self.editor.state.game_maximize_on_play = false;
            self.click(&tree, "PlayButton")?;
            let locked = self.tree();
            require(self.editor.state.is_playing && self.editor.state.numeric_field.is_none()
                && crate::inspector_particle_2d::focused_control(&self.editor.state) == Some(FOLD)
                && matches!(node(&locked, ENABLED)?.kind, WidgetKind::Panel) && matches!(node(&locked, DAMPEN)?.kind, WidgetKind::Panel),
                "entering Play must discard the draft, lock author controls and focus the fold")?;
            self.editor.state.toggle_pause();
            require(matches!(node(&self.tree(), DAMPEN)?.kind, WidgetKind::Panel), "global Pause unlocked Dampen")?;
            self.editor.state.exit_play_mode(&mut self.editor.app);
            let restored = self.editor.state.inspected_entity().ok_or("Stop did not restore the selected emitter")?;
            require(self.editor.app.world.get::<ParticleSystem2D>(restored).is_some_and(|value| value.limit_velocity.dampen == 0.5)
                && self.editor.history() == history, "Play, Pause or Stop committed a draft")?;
            cases.push(json!({"width": width, "checkbox": bounds(checkbox), "error_lines": errors, "history": self.editor.history()}));
        }
        Ok(json!(cases))
    }
}
