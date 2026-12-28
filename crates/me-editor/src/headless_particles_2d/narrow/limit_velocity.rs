use super::*;
use crate::{inspector_particle_2d::focused_control, particle_preview::{self, Playback}};
use me_ecs::Entity;
use me_vfx::{ParticleLimitVelocity2D, ParticleSystem2D};
use std::time::Instant;

const FOLD: &str = "Particle2DFoldLimitVelocity";
const ENABLED: &str = "Particle2DLimitVelocityEnabled";
const SPEED: &str = "Particle2DField_limit_velocity.speed_limit";
const DAMPEN: &str = "Particle2DField_limit_velocity.dampen";
const NEXT_FOLD: &str = "Particle2DFoldAppearance";
const DISABLED: ParticleLimitVelocity2D = ParticleLimitVelocity2D { enabled: false, speed_limit: 4.0, dampen: 0.25 };

pub(super) fn record(probe: &mut Probe) {
    for width in [360.0, WIDTH] {
        for (case, run) in [
            ("PLV-U01 focus traversal", Probe::limit_focus as fn(&mut Probe, f32) -> Result<Value>),
            ("PLV-U02 disable and re-enable", Probe::limit_disabled),
            ("PLV-U03 invalid input and draft cancellation", Probe::limit_invalid),
            ("PLV-U04 field edits and endpoints", Probe::limit_fields),
            ("PLV-U05 pending seek invalidation", Probe::limit_seek),
            ("PLV-U06 Undo and Redo", Probe::limit_history),
            ("PLV-U07 File menu save and scene reopen", Probe::limit_save),
            ("PLV-U07 Prefab Overrides Apply and reopen", Probe::limit_apply),
            ("PLV-U07 Prefab Overrides Revert and Undo", Probe::limit_revert),
            ("PLV-U08 Play Pause Stop", Probe::limit_play),
        ] {
            probe.record(&format!("{case} / {width:.0} px"), |probe| run(probe, width));
        }
    }
}

impl Probe {
    fn limit_setup(&mut self, width: f32, scene: &str) -> Result<Entity> {
        let entity = self.setup(super::super::PACK, scene, super::super::MAIN, None)?;
        self.set_inspector_width(width);
        let actual = rect(&self.tree(), "InspectorBody")?.width;
        require((actual - width).abs() <= EPS, format!("expected {width} px Inspector, found {actual} px"))?;
        require(self.limit_value(entity)? == ParticleLimitVelocity2D::default(), "the legacy scene must open with false/1/1")?;
        Ok(entity)
    }

    fn limit_value(&self, entity: Entity) -> Result<ParticleLimitVelocity2D> {
        self.editor.app.world.get::<ParticleSystem2D>(entity).map(|value| value.limit_velocity).ok_or_else(|| format!("missing particle component on {entity:?}").into())
    }

    fn limit_click(&mut self, target: &str) -> Result {
        let tree = self.scroll_to(target, 48.0)?;
        self.click(&tree, target)
    }

    fn limit_open(&mut self) -> Result { self.limit_click(FOLD) }

    fn limit_tab(&mut self, reverse: bool, target: &str) -> Result<Value> {
        self.key(KeyCode::Tab, reverse, None);
        let focus = focused_control(&self.editor.state);
        let numeric = self.editor.state.numeric_field.as_deref();
        let expected_numeric = matches!(target, SPEED | DAMPEN).then_some(target);
        require(focus == Some(target) && numeric == expected_numeric, format!("Tab (reverse={reverse}) expected {target}, focus={focus:?}, draft={numeric:?}"))?;
        let tree = self.tree();
        let node = node(&tree, target)?;
        visible(&tree, node, rect(&tree, "InspectorBody")?)?;
        require(node.style.border_width >= 1.0, format!("{target} has no focus outline"))?;
        Ok(json!({"target": target, "reverse": reverse, "rect": bounds(node.computed_rect)}))
    }

    fn limit_focus(&mut self, width: f32) -> Result<Value> {
        let emitter = self.limit_setup(width, "Main")?;
        let history = self.editor.history();
        let tree = self.tree();
        let body = rect(&tree, "InspectorBody")?;
        let tree = self.scroll_to(FOLD, body.height - 30.0)?;
        let checkbox = rect(&tree, ENABLED)?;
        require(checkbox.width >= 20.0 && checkbox.height >= 20.0, "Limit Velocity checkbox needs a 20 px hit rectangle")?;
        self.click(&tree, FOLD)?;
        let tree = self.tree();
        require(self.editor.history() == history && matches!(node(&tree, SPEED)?.kind, WidgetKind::Panel)
            && matches!(node(&tree, DAMPEN)?.kind, WidgetKind::Panel), "folding must show read-only fields without a transaction")?;
        let mut path = vec![self.limit_tab(false, ENABLED)?];
        self.key(KeyCode::Space, false, None);
        require(self.limit_value(emitter)?.enabled && self.editor.history() == (history.0 + 1, 0), "Space needs one Enable transaction")?;
        // Keep the pre-Space tree until the next Tab to exercise input before redraw.
        for (reverse, target) in [(false, SPEED), (false, DAMPEN), (false, NEXT_FOLD), (true, DAMPEN), (true, SPEED), (true, ENABLED), (true, FOLD)] {
            path.push(self.limit_tab(reverse, target)?);
        }
        Ok(json!({"inspector_body": bounds(body), "checkbox": bounds(checkbox), "focus_path": path, "history": self.editor.history()}))
    }

    fn limit_text(&mut self, value: &str) {
        self.key_with_modifiers(KeyCode::KeyA, ModifiersState::CONTROL, None);
        if value.is_empty() { self.key(KeyCode::Backspace, false, None); }
        else { self.key(KeyCode::Digit1, false, Some(value)); }
    }

    fn limit_edit(&mut self, field: &str, value: &str) -> Result {
        self.limit_click(field)?;
        require(self.editor.state.numeric_field.as_deref() == Some(field), format!("pointer did not focus {field}"))?;
        self.limit_text(value);
        self.key(KeyCode::Enter, false, None);
        Ok(())
    }

    fn limit_configure(&mut self, entity: Entity) -> Result {
        self.limit_open()?;
        self.limit_click(ENABLED)?;
        self.limit_edit(SPEED, "4")?;
        self.limit_edit(DAMPEN, ".25")?;
        self.limit_click(ENABLED)?;
        require(self.limit_value(entity)? == DISABLED, format!("disable should retain {DISABLED:?}, got {:?}", self.limit_value(entity)?))
    }

    fn limit_disabled(&mut self, width: f32) -> Result<Value> {
        let emitter = self.limit_setup(width, "Main")?;
        self.limit_configure(emitter)?;
        let history = self.editor.history();
        let tree = self.scroll_to(FOLD, 48.0)?;
        let help = text_lines(&tree, "Particle2D::note-limit-velocity-off", rect(&tree, "InspectorBody")?)?;
        require(compact(&help.join(" ")) == compact("Enable Limit Velocity to edit these values."), format!("disabled help was {help:?}"))?;
        for field in [SPEED, DAMPEN] { require(matches!(node(&tree, field)?.kind, WidgetKind::Panel), format!("{field} is editable while disabled"))?; }
        self.limit_tab(false, NEXT_FOLD)?;
        self.limit_tab(true, ENABLED)?;
        self.key(KeyCode::Space, false, None);
        self.limit_tab(false, SPEED)?;
        require(self.limit_value(emitter)? == (ParticleLimitVelocity2D { enabled: true, ..DISABLED }) && self.editor.history() == (history.0 + 1, 0), "re-enable did not preserve both stored values")?;
        self.limit_click("Particle2DEnabled")?;
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, Instant::now());
        let tree = self.tree();
        require(matches!(node(&tree, DAMPEN)?.kind, WidgetKind::Button { .. }) && self.editor.app.world.get::<ParticleSystem2D>(emitter).is_some_and(|value| !value.enabled)
            && self.editor.state.particle_preview.seed().is_none() && self.editor.state.particle_preview.frame() == 0, "component disable must keep author fields editable without starting preview")?;
        Ok(json!({"value": self.limit_value(emitter)?, "history": self.editor.history(), "help": help, "component_disabled_preview_frame": 0}))
    }

    fn limit_invalid(&mut self, width: f32) -> Result<Value> {
        let emitter = self.limit_setup(width, "Main")?;
        self.limit_open()?;
        self.limit_click(ENABLED)?;
        self.limit_step(Instant::now())?;
        let history = self.editor.history();
        let dirty = self.editor.state.scene_dirty;
        let before = self.limit_value(emitter)?;
        let generation = self.editor.state.particle_preview.generation();
        let mut errors = Vec::new();
        for (field, other, reverse, out_of_range, key, error) in [
            (SPEED, DAMPEN, false, "1001", "speed_limit", "Enter a finite speed from 0 to 1000."),
            (DAMPEN, SPEED, true, "1.01", "dampen", "Enter a finite value from 0 to 1."),
        ] {
            for invalid in ["", "junk", "NaN", "inf", "-0.01", out_of_range] {
                self.limit_click(field)?;
                self.limit_text(invalid);
                self.key(KeyCode::Enter, false, None);
                require(self.editor.state.numeric_field.as_deref() == Some(field) && self.editor.state.numeric_draft == invalid,
                    format!("{field} did not retain rejected input {invalid:?}"))?;
                self.limit_tab(reverse, other)?;
                require(self.limit_value(emitter)? == before && self.editor.history() == history && self.editor.state.scene_dirty == dirty
                    && self.editor.state.particle_preview.frame() == 1 && self.editor.state.particle_preview.generation() == generation,
                    format!("{field} rejected input changed author state or preview"))?;
            }
            let tree = self.scroll_to(field, 38.0)?;
            let body = rect(&tree, "InspectorBody")?;
            let lines = text_lines(&tree, &format!("Particle2D::note-limit_velocity.{key}-error::text-"), body)?;
            require(compact(&lines.join(" ")) == compact(&format!("{error} Restored committed value."))
                && horizontal_overflow(&tree, "Particle2D", body) <= EPS && (width != WIDTH || lines.len() > 1), format!("{field} error clips or omits text: {lines:?}"))?;
            errors.push(lines);
        }
        for action in [None, Some(FOLD), Some(ENABLED)] {
            self.limit_click(SPEED)?;
            self.limit_text("9");
            if let Some(action) = action { self.limit_click(action)?; } else { self.key(KeyCode::Escape, false, None); }
            let toggled = action == Some(ENABLED);
            require(self.editor.state.numeric_field.is_none() && self.limit_value(emitter)? == (ParticleLimitVelocity2D { enabled: !toggled, ..before })
                && self.editor.history() == (history.0 + usize::from(toggled), 0), format!("{action:?} committed a pending field draft"))?;
            if action == Some(FOLD) { self.limit_open()?; }
        }
        Ok(json!({"input_paths": 24, "errors": errors, "preview_generation_after_invalid_input": generation, "history": self.editor.history(), "value": self.limit_value(emitter)?}))
    }

    fn limit_fields(&mut self, width: f32) -> Result<Value> {
        let emitter = self.limit_setup(width, "Main")?;
        self.limit_open()?;
        self.limit_click(ENABLED)?;
        let mut values = Vec::new();
        for (field, number) in [(SPEED, "0"), (SPEED, "1e3"), (DAMPEN, "0"), (DAMPEN, "1"), (DAMPEN, ".5"), (DAMPEN, ".5")] {
            let before = self.editor.history().0;
            let prior = self.limit_value(emitter)?;
            let number_value = number.parse::<f32>()?;
            let expected = if field == SPEED { ParticleLimitVelocity2D { speed_limit: number_value, ..prior } } else { ParticleLimitVelocity2D { dampen: number_value, ..prior } };
            self.limit_edit(field, number)?;
            require(self.limit_value(emitter)? == expected && self.editor.history() == (before + usize::from(prior != expected), 0), format!("{field}={number} did not commit the expected tuple"))?;
            values.push(json!({"field": field, "input": number, "value": expected, "history": self.editor.history()}));
        }
        self.limit_click(SPEED)?;
        self.limit_text("4");
        let depth = self.editor.history().0;
        let blur = self.limit_tab(false, DAMPEN)?;
        require(self.limit_value(emitter)?.speed_limit == 4.0 && self.editor.history() == (depth + 1, 0), "valid Tab blur did not commit Speed Limit")?;
        let before = self.limit_value(emitter)?;
        let mut units = Vec::new();
        for (index, expected) in [(0, "Local units/s. World speed can exceed this limit when scaled."), (1, "World units/s.")] {
            self.limit_click("Particle2DSpace")?;
            let tree = self.tree();
            self.click(&tree, &format!("CanvasPick_Particle2DSpace_{index}"))?;
            let tree = self.scroll_to(SPEED, 48.0)?;
            let lines = text_lines(&tree, "Particle2D::note-limit_velocity.speed_limit-help::text-", rect(&tree, "InspectorBody")?)?;
            require(compact(&lines.join(" ")) == compact(expected) && self.limit_value(emitter)? == before, "Simulation Space changed limits or showed the wrong units")?;
            units.push(lines);
        }
        Ok(json!({"edits": values, "valid_blur": blur, "value": before, "units": units}))
    }

    fn limit_step(&mut self, now: Instant) -> Result {
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, now);
        let tree = self.tree();
        self.click(&tree, "ParticlePreviewStep")
    }

    fn limit_seek(&mut self, width: f32) -> Result<Value> {
        let emitter = self.limit_setup(width, "Main")?;
        self.limit_open()?;
        self.limit_click(ENABLED)?;
        let now = Instant::now();
        self.limit_step(now)?;
        let tree = self.tree();
        self.click(&tree, "ParticlePreviewFrame")?;
        self.key(KeyCode::Digit1, false, Some("120"));
        self.key(KeyCode::Enter, false, None);
        require(self.editor.state.particle_preview.playback() == Playback::Seeking(120) && self.editor.state.particle_preview.frame() == 1, "pending seek must retain completed F1")?;
        let generation = self.editor.state.particle_preview.generation();
        let depth = self.editor.history().0;
        self.limit_edit(SPEED, "4")?;
        for _ in 0..8 { particle_preview::sync(&mut self.editor.state, &mut self.editor.app, now); }
        let preview = &self.editor.state.particle_preview;
        require(preview.playback() == Playback::Ready && preview.frame() == 0 && preview.seed().is_none() && preview.generation() != generation
            && self.editor.history() == (depth + 1, 0) && self.limit_value(emitter)?.speed_limit == 4.0, "committed edit did not invalidate the pending seek")?;
        Ok(json!({"before": "Seeking F120 with completed F1", "after": "Ready F0", "generations": [generation, preview.generation()], "history": self.editor.history()}))
    }

    fn limit_history(&mut self, width: f32) -> Result<Value> {
        let emitter = self.limit_setup(width, "Main")?;
        let initial = self.limit_value(emitter)?;
        let history = self.editor.history();
        self.limit_configure(emitter)?;
        let states = [initial, ParticleLimitVelocity2D { enabled: true, ..initial }, ParticleLimitVelocity2D { enabled: true, speed_limit: 4.0, ..initial },
            ParticleLimitVelocity2D { enabled: true, ..DISABLED }, DISABLED];
        let mut entries = Vec::new();
        for (key, step) in (0..4).rev().map(|step| (KeyCode::KeyZ, step)).chain((1..5).map(|step| (KeyCode::KeyY, step))) {
            self.limit_step(Instant::now())?;
            require(self.editor.state.particle_preview.frame() == 1, format!("pre-history preview did not reach F1 at {key:?}/{step}"))?;
            let generation = self.editor.state.particle_preview.generation();
            self.key_with_modifiers(key, ModifiersState::CONTROL, None);
            particle_preview::sync(&mut self.editor.state, &mut self.editor.app, Instant::now());
            let depths = (history.0 + step, 4 - step);
            let value = self.limit_value(emitter)?;
            let tree = self.tree();
            require(value == states[step] && self.editor.history() == depths && self.editor.state.scene_dirty == (step != 0)
                && self.editor.state.particle_preview.playback() == Playback::Ready && self.editor.state.particle_preview.frame() == 0 && self.editor.state.particle_preview.generation() != generation
                && matches!(node(&tree, SPEED)?.kind, WidgetKind::Button { .. }) == value.enabled,
                format!("{key:?} expected {:?}/{depths:?}, got {value:?}/{:?} (dirty={}, preview={:?})", states[step], self.editor.history(), self.editor.state.scene_dirty, self.editor.state.particle_preview.playback()))?;
            entries.push(json!({"key": format!("{key:?}"), "value": value, "history": depths, "dirty": self.editor.state.scene_dirty, "preview": "Ready F0", "generation": self.editor.state.particle_preview.generation()}));
        }
        Ok(json!(entries))
    }

    fn limit_save(&mut self, width: f32) -> Result<Value> {
        let name = format!("LimitVelocitySave-{}x{}-{width:.0}", self.size[0], self.size[1]);
        let folder = self.editor.state.project_root.join(super::super::PACK).join("scenes");
        let path = folder.join(format!("{name}.mscene.ron"));
        fs::copy(folder.join("Main.mscene.ron"), &path)?;
        let emitter = self.limit_setup(width, &name)?;
        self.limit_configure(emitter)?;
        self.limit_step(Instant::now())?;
        let tree = self.tree();
        self.click(&tree, "Menu_File")?;
        let tree = self.tree();
        self.click(&tree, "SaveSceneBtn")?;
        require(!self.editor.state.scene_dirty, "File > Save Scene left the document dirty")?;
        let archive = me_scene_importer::load_scene_ron(&path)?;
        require(archive.entities.iter().find(|record| record.name == super::super::MAIN).and_then(|record| record.particle_system_2d.as_ref())
            .is_some_and(|value| value.limit_velocity == DISABLED), "saved Scene omitted disabled author values")?;
        self.editor.state.open_asset(&folder.join("Main.mscene.ron"), &mut self.editor.app, None);
        self.editor.state.open_asset(&path, &mut self.editor.app, None);
        require(self.editor.state.active_scene_path.as_ref() == Some(&path), "asset open did not reload the saved Scene")?;
        let reopened = self.editor.select(super::super::MAIN)?;
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, Instant::now());
        require(self.limit_value(reopened)? == DISABLED && self.editor.state.particle_preview.playback() == Playback::Ready
            && self.editor.state.numeric_field.is_none() && self.editor.history() == (0, 0), "reopen did not restore the saved tuple in a clean author session")?;
        Ok(json!({"menu": ["Menu_File", "SaveSceneBtn"], "archive": self.editor.state.rel_path(&path), "value": DISABLED, "preview": "Ready F0"}))
    }

    fn limit_prefab_fixture(&mut self, width: f32, name: &str) -> Result<(Entity, std::path::PathBuf)> {
        let emitter = self.limit_setup(width, "Main")?;
        let path = format!("assets/LimitVelocity-{name}-{}x{}-{width:.0}.prefab.ron", self.size[0], self.size[1]);
        let project = &self.editor.state.project_root;
        let path = me_scene::save_prefab_subtree(&mut self.editor.app.world, emitter, project, &path)?.asset.path;
        self.editor.state.open_prefab_asset(&path, &mut self.editor.app, glam::Vec3::ZERO)?;
        let instance = self.editor.state.inspected_entity().ok_or("Prefab Open did not select its instance")?;
        self.limit_configure(instance)?;
        self.limit_click("Particle2DNoiseEnabled")?;
        require(self.editor.app.world.get::<ParticleSystem2D>(instance).is_some_and(|value| value.noise.enabled), "other Prefab override was not created")?;
        Ok((instance, path))
    }

    fn limit_override(&mut self, action: &str) -> Result {
        self.limit_click(crate::particle_prefab::PICKER)?;
        let tree = self.tree();
        self.click(&tree, &format!("CanvasPick_{}_{}LimitVelocity", crate::particle_prefab::PICKER, action))
    }

    fn limit_apply(&mut self, width: f32) -> Result<Value> {
        let (instance, path) = self.limit_prefab_fixture(width, "Apply")?;
        let before = prefab_particle(&path)?;
        let history = self.editor.history();
        self.limit_override("Apply")?;
        let saved = prefab_particle(&path)?;
        require(saved == (ParticleSystem2D { limit_velocity: DISABLED, ..before }) && self.limit_value(instance)? == DISABLED
            && self.editor.history() == history, "Apply must save the three limit values and preserve other Prefab fields")?;
        require(self.editor.app.world.get::<ParticleSystem2D>(instance).is_some_and(|value| value.noise.enabled), "Apply changed the other instance override")?;
        self.editor.state.open_prefab_asset(&path, &mut self.editor.app, glam::Vec3::ZERO)?;
        let reopened = self.editor.state.inspected_entity().ok_or("reopening Prefab did not select its instance")?;
        require(reopened != instance && self.editor.app.world.get::<ParticleSystem2D>(reopened) == Some(&saved), "reopened Prefab did not load the saved author tuple")?;
        Ok(json!({"archive": self.editor.state.rel_path(&path), "value": saved.limit_velocity, "other_override_preserved": true}))
    }

    fn limit_revert(&mut self, width: f32) -> Result<Value> {
        let (instance, path) = self.limit_prefab_fixture(width, "Revert")?;
        let source = fs::read(&path)?;
        let history = self.editor.history();
        self.limit_step(Instant::now())?;
        self.limit_override("Revert")?;
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, Instant::now());
        let value = self.editor.app.world.get::<ParticleSystem2D>(instance).ok_or("Revert removed the emitter")?;
        require(value.limit_velocity == ParticleLimitVelocity2D::default() && value.noise.enabled && self.editor.history() == (history.0 + 1, 0)
            && self.editor.state.particle_preview.playback() == Playback::Ready, "Revert must restore all three source values in one transaction and reset preview")?;
        self.key_with_modifiers(KeyCode::KeyZ, ModifiersState::CONTROL, None);
        let value = self.editor.app.world.get::<ParticleSystem2D>(instance).ok_or("Undo removed the emitter")?;
        require(value.limit_velocity == DISABLED && value.noise.enabled && self.editor.history() == (history.0, 1) && fs::read(&path)? == source,
            "Undo Revert did not restore the tuple or preserve the other override and source file")?;
        Ok(json!({"archive": self.editor.state.rel_path(&path), "after_revert": ParticleLimitVelocity2D::default(), "after_undo": DISABLED, "history": self.editor.history()}))
    }

    fn limit_play(&mut self, width: f32) -> Result<Value> {
        let emitter = self.limit_setup(width, "Main")?;
        self.limit_open()?;
        self.limit_click(ENABLED)?;
        self.limit_edit(DAMPEN, "0")?;
        self.limit_step(Instant::now())?;
        let before = self.limit_value(emitter)?;
        let history = self.editor.history();
        self.limit_click(DAMPEN)?;
        self.limit_text("0.75");
        self.editor.state.game_maximize_on_play = false;
        let tree = self.tree();
        self.click(&tree, "PlayButton")?;
        let tree = self.tree();
        require(self.editor.state.is_playing && self.editor.state.numeric_field.is_none() && focused_control(&self.editor.state) == Some(FOLD)
            && matches!(node(&tree, ENABLED)?.kind, WidgetKind::Panel) && matches!(node(&tree, DAMPEN)?.kind, WidgetKind::Panel)
            && self.editor.state.particle_preview.playback() == Playback::Suspended, "Play must cancel the draft, lock author controls and suspend preview")?;
        let status = text_lines(&tree, "ParticlePreview::Status", rect(&tree, "ParticlePreview")?)?;
        require(compact(&status.join(" ")).starts_with(&compact("Scene Preview suspended · Use main toolbar")), format!("missing suspended message: {status:?}"))?;
        self.click(&tree, "PauseButton")?;
        let tree = self.tree();
        require(self.editor.state.is_paused && matches!(node(&tree, DAMPEN)?.kind, WidgetKind::Panel), "Pause did not keep author controls locked")?;
        self.click(&tree, "PlayButton")?;
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, Instant::now());
        let restored = self.editor.state.inspected_entity().ok_or("Stop did not restore the emitter selection")?;
        require(!self.editor.state.is_playing && self.limit_value(restored)? == before && self.editor.history() == history && self.editor.state.particle_preview.frame() == 1
            && self.editor.state.particle_preview.playback() == Playback::Paused, "Stop did not restore the author tuple and paused F1")?;
        Ok(json!({"value": before, "history": history, "preview": ["Paused F1", "Suspended", "Paused F1"], "suspended_status": status}))
    }
}

fn prefab_particle(path: &Path) -> Result<ParticleSystem2D> {
    let prefab: me_scene::PrefabAsset = ron::from_str(&fs::read_to_string(path)?)?;
    prefab.entities.into_iter().find_map(|record| record.particle_system_2d).ok_or_else(|| "Prefab has no particle emitter".into())
}
