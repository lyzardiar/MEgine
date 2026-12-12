use super::*;
use crate::inspector_particle_2d::{curve_open, focused_control, trails::{EDIT_GRADIENT, ENABLED, FOLD}};
use me_gpu::OrderedQuadDraw;
use me_vfx::{ParticleColorKey, ParticleTrails2D};

const POINTS: &str = "Particle2DField_trails.max_points_per_particle";
const DISTANCE: &str = "Particle2DField_trails.min_vertex_distance";
const RIBBON: &str = "Particle2DField_trails.width";
const APPLY: &str = "Particle2DCurveApply";
const CANCEL: &str = "Particle2DCurveCancel";

impl Probe {
    fn pt2_inspector_hit(&mut self, id: &str) -> Result<Value> {
        let tree = self.scroll_to(id, 80.0)?;
        let bounds = bounds(rect(&tree, id)?);
        let center = hit(&tree, id)?;
        self.click(&tree, id)?;
        Ok(json!({ "control": id, "rect": bounds, "center_hit": center }))
    }

    fn pt2_trails(&self) -> Result<Option<ParticleTrails2D>> {
        let editor = &self.editor;
        let entity = editor.state.selected.ok_or("missing PT2 selection")?;
        Ok(editor.app.world.get::<ParticleSystem2D>(entity).ok_or("missing PT2 author component")?.trails.clone())
    }

    pub(super) fn pt2_sort_blend(&mut self) -> Result<Value> {
        let mut config = pt2_fixture();
        config.bursts.push(ParticleBurst { time_seconds: PT2_DT, count: 1 });
        config.color_gradient = vec![ParticleColorKey { t: 2.0 / 8.0, value: [0.0, 1.0, 0.0, 1.0] },
            ParticleColorKey { t: 3.0 / 8.0, value: [1.0, 0.0, 0.0, 1.0] }];
        config.trails = Some(ParticleTrails2D { max_points_per_particle: 4, color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0, 1.0, 1.0, 0.5] }],
            ..config.trails.take().unwrap() });
        self.pt2_setup(WIDTH, config);
        self.pt2_inspector_hit("Particle2DFoldRendering")?;
        let mut matrix = Vec::new();
        for (field, index, additive, order) in [("", 0, false, [0, 1]), ("Particle2DSort", 1, false, [1, 0]),
            ("Particle2DBlend", 1, true, [1, 0]), ("Particle2DSort", 0, true, [0, 1])] {
            if !field.is_empty() {
                self.pt2_inspector_hit(field)?;
                self.pt2_click(&format!("CanvasPick_{field}_{index}"))?;
                self.pt2_sync(Instant::now());
            }
            self.pt2_click(PLAY)?;
            self.pt2_click(PLAY)?;
            for _ in 0..4 { self.pt2_click(STEP)?; }
            let snapshot = self.pt2_snapshot()?;
            let draw = self.pt2_draw()?;
            let stream: Vec<_> = draw.draws().map(|group| match group.draw {
                OrderedQuadDraw::Stream(_) => "quad-alpha",
                OrderedQuadDraw::Additive(_) => "quad-additive",
                OrderedQuadDraw::Projected(_) => "ribbon-alpha",
                OrderedQuadDraw::ProjectedAdditive(_) => "ribbon-additive",
                _ => "unexpected",
            }).collect();
            let expected = if additive { ["ribbon-additive", "quad-additive"] } else { ["ribbon-alpha", "quad-alpha"] };
            let ordinals: Vec<_> = snapshot["histories"].as_array().ok_or("missing PT2 sorted histories")?.iter().map(|history| &history["ordinal"]).collect();
            require(snapshot["frame"] == 4 && snapshot["segments"] == 5 && snapshot["quads"] == 2
                && ordinals == [&json!(order[0]), &json!(order[1])] && stream == expected.repeat(2),
                format!("PT2-U07 F4 order/blend mismatch: {stream:?}, {snapshot}"))?;
            matrix.push(json!({ "additive": additive, "order": order, "stream": stream, "snapshot": snapshot, "history": self.editor.history() }));
        }
        Ok(json!(matrix))
    }

    pub(in crate::headless_particles_2d::narrow) fn pt2_author(&mut self, width: f32) -> Result<Value> {
        let mut config = pt2_fixture();
        config.trails = None;
        self.pt2_setup(width, config);
        let tree = self.scroll_to(FOLD, 80.0)?;
        let body = rect(&tree, "InspectorBody")?;
        let (fold, check) = (rect(&tree, FOLD)?, rect(&tree, ENABLED)?);
        require(body.width == width && fold.width >= 20.0 && fold.height >= 20.0 && check.width >= 20.0 && check.height >= 20.0
            && fold.x + fold.width <= check.x && self.pt2_trails()?.is_none(), "invalid PT2 Inspector width, initial value or header targets")?;
        let mut hits = vec![self.pt2_inspector_hit(ENABLED)?];
        let tree = self.tree();
        require(self.pt2_trails()? == Some(ParticleTrails2D::default()) && self.editor.history() == (1, 0)
            && crate::workspace::find_rect(&tree, POINTS).is_none(), "enabling a collapsed group changed the fold or default values")?;
        self.key(KeyCode::Tab, true, None);
        require(focused_control(&self.editor.state) == Some(FOLD), "Shift+Tab missed Trails fold")?;
        hits.push(json!({ "control": FOLD, "rect": bounds(rect(&self.tree(), FOLD)?), "center_hit": hit(&self.tree(), FOLD)? }));
        self.key(KeyCode::Enter, false, None);
        require(self.editor.history() == (1, 0), "fold action authored a transaction")?;

        let mut tab = Vec::new();
        for id in [ENABLED, POINTS, DISTANCE, RIBBON, EDIT_GRADIENT] {
            self.key(KeyCode::Tab, false, None);
            let tree = self.tree();
            require(focused_control(&self.editor.state) == Some(id), format!("PT2 Tab missed {id}"))?;
            tab.push(json!({ "control": id, "rect": bounds(rect(&tree, id)?), "center_hit": hit(&tree, id)? }));
        }
        self.key(KeyCode::Tab, true, None);
        require(focused_control(&self.editor.state) == Some(RIBBON), "Shift+Tab missed Width")?;
        self.key(KeyCode::Tab, false, None);
        self.key(KeyCode::Enter, false, None);
        require(curve_open(&self.editor.state), "keyboard failed to open Trail Gradient")?;
        let tree = self.tree();
        hit(&tree, CANCEL)?;
        self.key(KeyCode::Tab, false, None);
        require(focused_control(&self.editor.state) == Some(APPLY), "gradient Tab missed Apply")?;
        let tree = self.tree();
        for id in [APPLY, CANCEL] { hits.push(json!({ "control": id, "rect": bounds(rect(&tree, id)?), "center_hit": hit(&tree, id)? })); }
        self.key(KeyCode::Enter, false, None);
        require(!curve_open(&self.editor.state) && self.editor.history() == (1, 0), "unchanged gradient Apply authored a transaction")?;

        hits.push(self.pt2_inspector_hit(POINTS)?);
        self.key(KeyCode::Digit1, false, Some("1"));
        self.key(KeyCode::Enter, false, None);
        let tree = self.tree();
        let errors = text_lines(&tree, "trails.max_points_per_particle::issue", body)?;
        let overflow = horizontal_overflow(&tree, "Particle2DTrails", body);
        let input = rect(&tree, POINTS)?;
        let label = rect(&tree, &format!("{POINTS}::label"))?;
        require((label.y + label.height <= input.y) == (width == WIDTH) && overflow <= EPS
            && self.pt2_trails()? == Some(ParticleTrails2D::default()) && self.editor.history() == (1, 0),
            "PT2 field arrangement, error or failed Enter changed author data")?;
        self.key(KeyCode::Escape, false, None);
        hits.push(self.pt2_inspector_hit(RIBBON)?);
        self.key(KeyCode::Digit0, false, Some("0.5"));
        self.key(KeyCode::Enter, false, None);
        let custom = self.pt2_trails()?;
        require(custom.as_ref().is_some_and(|value| value.width == 0.5) && self.editor.history() == (2, 0), "valid Width edit did not commit exactly once")?;

        self.pt2_sync(Instant::now());
        for _ in 0..3 { self.pt2_click(STEP)?; }
        let f3 = self.pt2_snapshot()?;
        require(f3["frame"] == 3 && f3["retained"] == 3 && f3["segments"] == 2, format!("missing enabled F3 snapshot: {f3}"))?;
        hits.push(self.pt2_inspector_hit(ENABLED)?);
        self.pt2_sync(Instant::now());
        require(self.pt2_trails()?.is_none() && self.editor.history() == (3, 0) && self.editor.state.particle_preview.playback() == Playback::Ready
            && self.editor.state.particle_preview.trail_stats().is_none() && self.pt2_segments()? == 0, "disable did not clear the completed Scene snapshot")?;
        for _ in 0..3 { self.pt2_click(STEP)?; }
        let closed_f3 = self.pt2_snapshot()?;
        require(closed_f3["retained"] == 0 && closed_f3["quads"] == 1 && closed_f3["segments"] == 0,
            "disabled replay did not preserve the quad or submitted a ribbon")?;
        self.pt2_click("PlayButton")?;
        self.pt2_click("StepButton")?;
        self.pt2_click("PlayButton")?;
        self.pt2_sync(Instant::now());
        require(self.editor.state.particle_preview.playback() == Playback::Paused && self.pt2_snapshot()? == closed_f3
            && !self.editor.app.world.contains_resource::<ParticleRuntime2D>(), "Stop did not restore the closed preview at F3")?;
        self.key_with_modifiers(KeyCode::KeyZ, ModifiersState::CONTROL, None);
        self.pt2_sync(Instant::now());
        require(self.pt2_trails()? == custom && self.editor.history() == (2, 1)
            && self.editor.state.particle_preview.playback() == Playback::Ready, "Undo did not restore the customized trail config in Ready")?;
        self.key_with_modifiers(KeyCode::KeyY, ModifiersState::CONTROL, None);
        require(self.pt2_trails()?.is_none() && self.editor.history() == (3, 0), "Redo did not close Trails with one history move")?;
        self.key_with_modifiers(KeyCode::KeyZ, ModifiersState::CONTROL, None);
        require(self.pt2_trails()? == custom && self.editor.history() == (2, 1), "second Undo did not restore the customized trail config")?;
        let archive = self.pt2_archive(width, "enabled", custom.as_ref())?;
        hits.push(self.pt2_inspector_hit(ENABLED)?);
        let disabled = self.pt2_archive(width, "disabled", None)?;
        hits.push(self.pt2_inspector_hit(ENABLED)?);
        require(self.pt2_trails()? == Some(ParticleTrails2D::default()) && self.editor.history() == (1, 0),
            "re-enabling from saved None did not create defaults with one transaction")?;
        Ok(json!({ "inspector": bounds(body), "hits": hits, "tab": tab, "error_lines": errors, "overflow_x": overflow,
            "enabled_f3": f3, "closed_f3_after_stop": closed_f3, "undo": [2, 1], "archive": [archive, disabled] }))
    }

    fn pt2_archive(&mut self, width: f32, name: &str, expected: Option<&ParticleTrails2D>) -> Result<Value> {
        let ron = self.editor.state.assets_root.join("scenes").join(format!("PT2-{width}-{name}.mscene.ron"));
        self.editor.state.active_scene_path = Some(ron.clone());
        self.editor.state.save_current_scene(&mut self.editor.app);
        let saved = me_scene::load_scene_ron(&ron)?;
        let sidecar = me_asset::AssetMeta::sidecar_path(&ron);
        let metadata = fs::read(&sidecar)?;
        let bin = ron.with_extension("bin");
        me_scene::save_scene_bin(&bin, &saved)?;
        let from_bin = me_scene::load_scene_bin(&bin)?;
        require(saved == from_bin, "PT2 RON and BIN author data differs")?;
        for path in [&ron, &bin] {
            let bytes = fs::read(path)?;
            self.editor.state.open_scene_document(path, &mut self.editor.app)?;
            self.editor.select(EMITTER)?;
            self.pt2_sync(Instant::now());
            require(self.pt2_trails()?.as_ref() == expected && self.editor.state.particle_preview.playback() == Playback::Ready
                && self.editor.state.particle_preview.trail_stats().is_none() && !self.editor.state.scene_dirty
                && fs::read(path)? == bytes && fs::read(&sidecar)? == metadata,
                format!("PT2 reopen changed author data or retained an old preview: {}", path.display()))?;
        }
        Ok(json!({ "ron": ron.file_name(), "bin": bin.file_name(), "enabled": expected.is_some(), "reopened_frame": 0 }))
    }
}
