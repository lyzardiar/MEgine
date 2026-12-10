use super::*;
use me_scene::PrefabInstanceNode;
use me_vfx::ParticleRuntime2D;

impl Probe {
    pub(super) fn ring_sync(&mut self) {
        particle_preview::sync(&mut self.editor.state, &mut self.editor.app, Instant::now());
    }

    pub(super) fn ring_step_to(&mut self, target: u64) -> Result {
        self.ring_sync();
        let current = self.editor.state.particle_preview.frame();
        for _ in current..target { self.ring_click("ParticlePreviewStep")?; }
        require(self.editor.state.particle_preview.frame() == target, format!("Scene Step did not reach F{target}"))
    }

    pub(super) fn ring_snapshot(&self, entity: Entity) -> Result<Value> {
        let preview = &self.editor.state.particle_preview;
        let stats = preview.stats();
        let (simulation, key) = preview.sampled_emitter(entity).ok_or("missing completed Scene emitter")?;
        let quads = simulation.quads(key);
        let samples = preview.motion_samples().into_iter().map(|sample| {
            let visible = quads.iter().any(|quad| quad.ordinal == sample.ordinal && quad.color[3] > 0.0);
            (sample.ordinal, sample.age_ticks, visible)
        }).collect::<Vec<_>>();
        Ok(json!({ "frame": preview.frame(), "seed": preview.seed(), "state": format!("{:?}", preview.playback()),
            "alive": stats.alive, "replaced": stats.replaced, "particles": samples }))
    }

    fn ring_expect_snapshot(&self, entity: Entity, frame: u64, replaced: u64, samples: &[(u64, u64, bool)]) -> Result<Value> {
        let snapshot = self.ring_snapshot(entity)?;
        require(snapshot["frame"] == frame && snapshot["seed"] == 7 && snapshot["state"] == "Paused"
            && snapshot["alive"] == samples.len() && snapshot["replaced"] == replaced && snapshot["particles"] == json!(samples),
            format!("unexpected Scene snapshot: {snapshot}; expected F{frame}, replaced {replaced}, particles {samples:?}"))?;
        Ok(snapshot)
    }

    pub(super) fn ring_history(&mut self, width: u32) -> Result<Value> {
        let entity = self.ring_setup(width, fixture(Ring::Disabled))?;
        self.ring_mode(2)?;
        self.ring_pair(".25", ".75")?;
        self.key(KeyCode::Enter, false, None);
        self.ring_mode(1)?;
        require(self.editor.history() == (3, 0), "expected three author transactions before Undo")?;
        let mut transitions = vec![self.ring_author()?];
        for (key, label, value, depth) in [
            (KeyCode::KeyZ, MODE_EDIT, QUARTER, (2, 1)), (KeyCode::KeyZ, RANGE_EDIT, FULL, (1, 2)),
            (KeyCode::KeyZ, MODE_EDIT, Ring::Disabled, (0, 3)), (KeyCode::KeyY, MODE_EDIT, FULL, (1, 2)),
            (KeyCode::KeyY, RANGE_EDIT, QUARTER, (2, 1)), (KeyCode::KeyY, MODE_EDIT, Ring::PauseUntilReplaced, (3, 0)),
        ] {
            self.ring_step_to(1)?;
            self.ring_click(RING_MODE)?;
            self.key(KeyCode::Escape, false, None);
            self.key_with_modifiers(key, ModifiersState::CONTROL, None);
            self.ring_sync();
            let tree = self.tree();
            let check = self.ring_author()?;
            let label_key = if key == KeyCode::KeyZ { "redo_label" } else { "undo_label" };
            require(check[label_key] == label && self.editor.history() == depth && self.ring_value()? == value
                && self.editor.state.particle_preview.playback() == Playback::Ready && self.editor.state.particle_preview.frame() == 0
                && self.editor.state.particle_preview.stats().alive == 0
                && focused_control(&self.editor.state) == Some(RING_MODE)
                && find_rect(&tree, START).is_some() == matches!(value, Ring::LoopUntilReplaced { .. }),
                format!("unexpected history state after {key:?}: {check}"))?;
            transitions.push(check);
        }
        let editor = &mut self.editor;
        let relative = format!("assets/Ring{width}.prefab.ron");
        let saved = me_scene::save_prefab_subtree(&mut editor.app.world, entity, &editor.state.project_root, &relative)?;
        for (owner, link) in saved.links { editor.app.world.entity_mut(owner).insert(link); }
        self.ring_mode(2)?;
        self.ring_pair(".25", ".75")?;
        self.key(KeyCode::Enter, false, None);
        let editor = &mut self.editor;
        let overridden = editor.app.world.get::<PrefabInstanceNode>(entity).ok_or("missing linked emitter")?.overridden_fields.clone();
        require(!overridden.is_empty(), "particle edits did not add a Prefab override")?;
        let path = editor.state.assets_root.join("scenes").join(format!("Ring{width}.mscene.ron"));
        editor.state.active_scene_path = Some(path.clone());
        editor.state.save_current_scene(&mut editor.app);
        let saved = me_scene::load_scene_ron(&path)?;
        let source = saved.entities.iter().find(|record| record.name == EMITTER).ok_or("saved emitter record missing")?;
        require(source.prefab_link.is_some(), "saved emitter lost its Prefab link")?;
        let saved_value = serde_json::to_value(source.particle_system_2d.as_ref().ok_or("saved particle authoring missing")?)?;
        editor.state.open_scene_document(&path, &mut editor.app)?;
        let restored = editor.select(EMITTER)?;
        require(editor.app.world.get::<PrefabInstanceNode>(restored).is_some_and(|node| node.overridden_fields == overridden)
            && !editor.state.scene_dirty && self.ring_value()? == QUARTER, "Prefab override or committed pair did not survive reopen")?;
        Ok(json!({ "transitions": transitions, "prefab_overrides": overridden, "serialized_ring": saved_value.get("ring_buffer"), "reopened": self.ring_author()? }))
    }

    pub(super) fn ring_feedback(&mut self, width: u32) -> Result<Value> {
        let mut frames = Vec::new();
        for (mode, expected, replaced) in [
            (Ring::Disabled, [(3, 1, true), (4, 0, true)], 0),
            (Ring::PauseUntilReplaced, [(5, 0, true), (6, 0, true)], 5),
            (QUARTER, [(5, 0, true), (6, 0, true)], 5),
        ] {
            let entity = self.ring_setup(width, fixture(mode))?;
            self.ring_step_to(7)?;
            if mode != Ring::Disabled { self.ring_click("ParticlePreviewDetails")?; }
            let tree = self.tree();
            let counts = labels(&tree, "ParticlePreview::Counts");
            if mode != Ring::Disabled {
                require(counts.contains("Alive 2 / 2") && counts.contains("Replaced 5"), format!("missing F7 Details: {counts}"))?;
            }
            frames.push(json!({ "mode": mode, "snapshot": self.ring_expect_snapshot(entity, 7, replaced, &expected)?, "details": counts }));
            if mode == QUARTER { self.shot(&tree, "scene-loop-f7")?; }
        }
        for alpha in [1.0, 0.0] {
            let mut frozen = fixture(Ring::PauseUntilReplaced);
            frozen.max_particles = 1;
            frozen.bursts.truncate(1);
            frozen.color_gradient.last_mut().unwrap().value[3] = alpha;
            let entity = self.ring_setup(width, frozen)?;
            self.ring_step_to(6)?;
            frames.push(json!({ "terminal_alpha": alpha, "snapshot": self.ring_expect_snapshot(entity, 6, 0, &[(0, 4, alpha > 0.0)])? }));
        }
        let mut ended = fixture(FULL);
        ended.duration = DT;
        ended.max_particles = 1;
        ended.bursts = vec![ParticleBurst { time_seconds: 0.0, count: 3 }];
        let entity = self.ring_setup(width, ended)?;
        self.ring_step_to(5)?;
        self.ring_click("ParticlePreviewDetails")?;
        let tree = self.tree();
        let status = labels(&tree, "ParticlePreview::Status");
        let counts = labels(&tree, "ParticlePreview::Counts");
        require(status.contains("Emission ended · Particles retained") && counts.contains("Alive 1 / 1") && counts.contains("Replaced 2"),
            format!("missing retained-particle status or Details: {status} / {counts}"))?;
        frames.push(json!({ "burst": 3, "snapshot": self.ring_expect_snapshot(entity, 5, 2, &[(2, 0, true)])?, "status": status, "details": counts }));
        Ok(json!(frames))
    }

    pub(super) fn ring_stop(&mut self, width: u32) -> Result<Value> {
        let entity = self.ring_setup(width, fixture(FULL))?;
        self.ring_pair(".25", ".75")?;
        self.key(KeyCode::Enter, false, None);
        let author = self.ring_author()?;
        require(self.editor.history() == (1, 0) && self.ring_value()? == QUARTER && self.editor.state.scene_dirty, "missing committed edit before Play")?;
        self.ring_step_to(5)?;
        self.ring_click("ParticlePreviewDetails")?;
        let f5 = self.ring_expect_snapshot(entity, 5, 1, &[(1, 1, true), (2, 2, true)])?;
        let quads = self.ring_scene_quads()?;
        let tree = self.tree();
        self.shot(&tree, "scene-f5-before-play")?;
        self.ring_pair(".5", ".5")?;
        self.key(KeyCode::Enter, false, None);
        require(find_rect(&self.tree(), &format!("{ERROR}0")).is_some(), "missing invalid draft before Play")?;
        self.ring_click("PlayButton")?;
        let tree = self.tree();
        require(self.editor.state.is_playing && self.editor.state.particle_preview.playback() == Playback::Suspended
            && labels(&tree, "Particle2DLocked").contains("Author fields locked during Play")
            && !matches!(node(&tree, START)?.kind, WidgetKind::Button { .. }) && !matches!(node(&tree, END)?.kind, WidgetKind::Button { .. })
            && find_rect(&tree, &format!("{ERROR}0")).is_none() && field_text(&tree, START)? == "0.25" && field_text(&tree, END)? == "0.75"
            && self.ring_runtime_frame()? == 0, "Play did not cancel the draft, lock authoring and start globally from F0")?;
        self.shot(&tree, "global-play-locked")?;
        self.ring_click("PauseButton")?;
        require(self.editor.state.is_paused, "toolbar Pause did not pause global Play")?;
        self.ring_click("StepButton")?;
        require(self.ring_runtime_frame()? == 1, "toolbar Step did not publish global F1")?;
        self.ring_click("PlayButton")?;
        self.ring_sync();
        let restored = self.editor.state.selected.ok_or("Stop did not restore selection")?;
        require(!self.editor.state.is_playing && !self.editor.app.world.contains_resource::<ParticleRuntime2D>()
            && self.editor.app.world.get::<SceneName>(restored).is_some_and(|name| name.0 == EMITTER)
            && self.ring_author()? == author && self.ring_snapshot(restored)? == f5
            && self.ring_scene_quads()? == quads, "Stop did not restore F5, selection, quad data or authoring")?;
        let tree = self.tree();
        self.shot(&tree, "scene-f5-after-stop")?;
        self.ring_step_to(6)?;
        let f6 = self.ring_expect_snapshot(restored, 6, 2, &[(2, 1, true), (3, 0, true)])?;
        self.ring_click("PlayButton")?;
        let restarted = self.ring_runtime_frame()?;
        require(restarted == 0, "second global Play reused the previous runtime")?;
        self.ring_click("PlayButton")?;
        Ok(json!({ "before_play": f5, "after_stop": f5, "restored_quads": quads.len(), "selection": EMITTER, "local_step": f6,
            "global_frames": [0, 1, restarted], "author": author, "play_cleared_draft": true, "play_locked_fields": true }))
    }

    fn ring_scene_quads(&self) -> Result<Vec<me_vfx::ParticleQuad2D>> {
        particle_preview::scene_quads(&self.editor.state, &self.editor.app, 0).map(|scene| scene.quads.to_vec()).ok_or_else(|| "missing Scene quads".into())
    }

    fn ring_runtime_frame(&self) -> Result<u64> {
        let entity = self.editor.state.selected.ok_or("global Play has no selected emitter")?;
        self.editor.app.world.get_resource::<ParticleRuntime2D>().and_then(|runtime| runtime.simulation().frame(entity.to_bits()))
            .ok_or_else(|| "missing global Play particle frame".into())
    }
}

fn labels(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if n.name.starts_with(prefix) => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ")
}
