use super::{CTRL, Member, Probe, Result, State, fixture, input::{ADD, BOUNDS, DIAMETER, PREVIEW, THRESHOLD}, require};
use crate::{lod_viewport::{LodScenePreviewMode, status_lines}, state::FocusedInput, tool_state::frame_debugger_actions::Target};
use me_ecs::ParentEntity;
use me_render::{FrameEventKind, LodGroup, LodSelectionStatus, MeshRenderer};
use me_scene::{SceneName, load_scene_bin, load_scene_ron, scene_record_id};
use me_scene::format::SerializedLodMemberRef;
use serde_json::{Value, json};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) const LEVEL_TRIANGLES: [u64; 3] = [120, 48, 12];
pub(super) type Expected = (Option<usize>, Option<usize>, LodSelectionStatus);

impl Probe<'_> {
    fn hierarchy_click(&mut self, id: u64) -> Result {
        let entity = self.entity(id)?;
        self.click(&format!("EntityRow_{}", entity.to_bits()))
    }

    fn preview(&mut self, id: &str) -> Result {
        let before = self.editor.presented_frames;
        self.click(PREVIEW)?;
        self.click(id)?;
        require(self.editor.presented_frames == before, "preview input presented an unrecorded frame")
    }

    fn views(&mut self, step: &str, scene_expected: Expected, game_level: usize, freeze: bool) -> Result {
        match step {
            "ld-ue-01-auto" | "ld-ue-01-auto-restored" => self.capture_presentation(step, None, false, scene_expected, game_level)?,
            "ld-ue-01-forced-missing" => self.capture_presentation(step, Some("ld-ue-01-03-forced-missing.png"), false, scene_expected, game_level)?,
            "ld-ue-01-cull" => self.capture_presentation(step, Some("ld-ue-01-04-preview-cull.png"), false, scene_expected, game_level)?,
            _ => self.editor.frame()?,
        }
        let group = self.entity(fixture::GROUP)?;
        let state = &self.editor.state;
        let read_only = state.is_playing || state.is_paused;
        let scene = state.lod_view_selection(0, group).ok_or("no published Scene LOD result")?;
        let game = state.lod_view_selection(2, group).ok_or("no published Game LOD result")?;
        let summarize = |id, selection: &me_render::LodSelection| json!({"view_id": id, "coverage": selection.coverage,
            "requested": selection.requested_level, "effective": selection.effective_level, "forward_visible": selection.color_visible,
            "status": format!("{:?}", selection.status), "preview": format!("{:?}", selection.preview), "hud": status_lines(selection, read_only)});
        let frame = self.editor.app.world.resource::<me_app::Time>().frame_count;
        let sample = self.steps.len();
        self.steps.push(json!({"step": step, "presentation_sample": sample, "simulation_frame": frame, "views": [summarize(0, scene), summarize(2, game)]}));
        require((scene.requested_level, scene.effective_level, scene.status) == scene_expected, format!("{step}: unexpected Scene selection {:?}", scene.status))?;
        require(game.requested_level == Some(game_level) && game.effective_level == Some(game_level) && game.preview.is_none(),
            format!("{step}: Game selection or preview leaked across viewports"))?;
        require((scene.coverage.unwrap_or(-1.0) - 0.125).abs() <= 1e-6 && (game.coverage.unwrap_or(-1.0) - 1.0 / 3.0).abs() <= 1e-6,
            format!("{step}: coverage did not match the fixture projections"))?;
        if freeze {
            for (target, expected) in [(Target::Scene, scene_expected.1), (Target::Game, Some(game_level))] {
                let evidence = self.frozen_view(target, step, expected)?;
                require(self.editor.app.world.resource::<me_app::Time>().frame_count == frame, format!("{step}: frozen evidence advanced the simulation frame"))?;
                self.steps.push(json!({"step": step, "presentation_sample": sample, "simulation_frame": frame, "frozen": evidence}));
            }
        }
        Ok(())
    }

    fn frozen_view(&mut self, target: Target, step: &str, level: Option<usize>) -> Result<Value> {
        self.editor.state.tools.frame_dbg.target = target;
        self.editor.state.arm_frame_debugger();
        let result = (|| {
            self.editor.frozen()?;
            let report = self.editor.state.tools.frame_dbg.session.as_ref().and_then(|session| session.shared_report()).ok_or("missing shared frozen frame report")?;
            let view = report.lod_view.as_ref().ok_or("frozen frame omitted LOD view evidence")?;
            require(report.target_viewport.view_id() == target.id(), "frozen report used the wrong viewport")?;
            let selection = view.selections.iter().find(|row| row.group_stable_id == Some(fixture::GROUP)).ok_or("frozen report omitted fixture group")?;
            require(selection.effective_level == level, format!("{step}: frozen selection differs from the live viewport"))?;
            let expected = level.map_or(0, |level| LEVEL_TRIANGLES[level]);
            let triangles = |name: &str| report.passes.iter().find(|pass| pass.pass_label == name).map(|pass| {
                report.events.iter().filter(|event| event.pass_index == pass.pass_index
                    && event.lod_source.is_some_and(|source| source.group_stable_id == Some(fixture::GROUP))).map(|event| event.lod_triangles()).sum::<u64>()
            });
            require(triangles("forward_pbr_pass") == Some(expected) && triangles("shadow_csm_pass") == Some(expected),
                format!("{step}: target {} disagrees with the expected {expected} Forward/CSM triangles", target.id()))?;
            let draws: Vec<_> = report.events.iter().filter_map(|event| {
                let source = event.lod_source.filter(|source| source.group_stable_id == Some(fixture::GROUP))?;
                let FrameEventKind::DrawIndexed { indices, instances, base_vertex } = event.kind else { return None; };
                Some(json!({"event_id": event.event_id, "pass": report.passes[event.pass_index as usize].pass_label,
                    "indices": indices, "instances": instances, "base_vertex": base_vertex, "source": source, "triangles": event.lod_triangles()}))
            }).collect();
            let file = format!("{step}-view-{}.ron", target.id());
            super::super::write_ron(&self.output.join(&file), report)?;
            Ok(json!({"view_id": target.id(), "size": report.target_size, "camera_entity_bits": view.camera_entity_bits,
                "selection": selection, "forward_triangles": expected, "main_shadow_triangles": expected, "indexed_draws": draws, "report": file}))
        })();
        self.editor.state.close_frame_debugger(None);
        result
    }

    pub(super) fn preview_and_member_identity(&mut self) -> Result {
        use LodSelectionStatus::{CulledByPreview, Fallback, Selected};
        let baseline = self.record("before-member-delete")?;
        let original = self.entity(fixture::FINE)?;
        let name = self.editor.app.world.get::<SceneName>(original).ok_or("mesh member has no name")?.0.clone();
        self.hierarchy_click(fixture::FINE)?;
        self.tap(KeyCode::Delete);
        require(self.entity(fixture::FINE).is_err(), "Delete did not remove the original member")?;
        self.hierarchy_click(fixture::GROUP)?;
        let missing = self.record("deleted-member-stable-reference")?;
        require(missing.undo == baseline.undo + 1 && missing.author()?.levels[0].members == [Member { id: fixture::FINE, resolved: false }],
            "deleted member did not preserve the stable missing reference")?;
        self.expect_label("LodGroup_Member_0_0", "Missing · #11")?;

        self.views("ld-ue-01-auto", (Some(2), Some(2), Selected), 1, true)?;
        self.passive_click(PREVIEW, "outside")?;
        self.click_child(PREVIEW, "lbl")?;
        self.tap(KeyCode::Escape);
        self.click_child(PREVIEW, "chev")?;
        self.tap(KeyCode::Escape);
        require(self.record("preview-label-arrow-cancel")? == missing, "opening or cancelling preview wrote an Undo entry")?;
        self.preview("LodGroup_PreviewLevel_0")?;
        self.views("ld-ue-01-forced-missing", (Some(0), Some(1), Fallback), 1, true)?;
        self.expect_label("LodGroup_PreviewOnly", "Scene preview only")?;
        require(self.record("forced-missing-zero-transactions")? == missing, "forcing a missing level wrote an author transaction")?;
        self.preview("LodGroup_PreviewCull")?;
        self.views("ld-ue-01-cull", (None, None, CulledByPreview), 1, true)?;
        self.capture_clipped_presentation()?;
        require(self.record("cull-zero-transactions")? == missing, "preview Cull wrote an author transaction")?;
        self.preview("LodGroup_PreviewAuto")?;
        self.views("ld-ue-01-auto-restored", (Some(2), Some(2), Selected), 1, true)?;
        require(self.record("auto-zero-transactions")? == missing, "returning to Auto wrote an author transaction")?;

        self.hierarchy_click(fixture::GROUP)?;
        self.editor.key(KeyCode::KeyN, ModifiersState::ALT | ModifiersState::SHIFT);
        let recreated = self.editor.state.selected.ok_or("Create Child did not select the new entity")?;
        let group = self.entity(fixture::GROUP)?;
        require(recreated != original && self.editor.app.world.get::<ParentEntity>(recreated).is_some_and(|parent| parent.0 == group), "Create Child did not make a new strict descendant")?;
        self.click(&format!("EntityRow_{}", recreated.to_bits()))?;
        self.tap(KeyCode::F2);
        require(self.editor.state.focused_input == FocusedInput::HierarchyRename, "F2 did not enter hierarchy rename")?;
        for _ in 0..self.editor.state.rename_draft.chars().count() { self.tap(KeyCode::Backspace); }
        self.editor.controls.handle_ime_commit(&name, &mut self.editor.state);
        self.tap(KeyCode::Enter);
        require(self.editor.app.world.get::<SceneName>(recreated).is_some_and(|value| value.0 == name), "same-name child rename did not commit")?;
        for id in ["OpenAddCompBtn", "MenuSub_comp-mesh", "AddComp_Mesh"] { self.click(id)?; }
        require(self.editor.app.world.get::<MeshRenderer>(recreated).is_some(), "same-name child was not a MeshRenderer")?;
        self.save("ld-recreated-member.mscene.ron")?;
        let recreated_id = scene_record_id(&self.editor.app.world, recreated).ok_or("recreated child has no saved author ID")?;
        self.hierarchy_click(fixture::GROUP)?;
        let still_missing = self.record("same-name-mesh-keeps-missing-id")?;
        self.steps.push(json!({"original_id": fixture::FINE, "same_name_recreated_id": recreated_id, "name": name}));
        require(recreated_id != fixture::FINE && still_missing.author == missing.author, "same-name recreation retargeted the stable member reference")?;
        self.expect_label("LodGroup_Member_0_0", "Missing · #11")?;
        for _ in missing.undo..still_missing.undo { self.editor.key(KeyCode::KeyZ, CTRL); }
        require(self.record("undo-recreate-keeps-missing")?.author == missing.author, "Undo of recreation changed the missing binding")?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        self.select(fixture::GROUP)?;
        let restored = self.record("undo-delete-reconnects-original-id")?;
        require(restored.author == baseline.author && restored.undo == baseline.undo && self.entity(fixture::FINE).is_ok(), "Undo of Delete did not restore the stable reference")?;
        self.views("ld-ue-01-undo-delete", (Some(2), Some(2), Selected), 1, false)
    }

    fn save(&mut self, name: &str) -> Result {
        let relative = format!("assets/scenes/{name}");
        let path = self.editor.state.project_root.join(&relative);
        self.editor.state.active_scene_path = Some(path.clone());
        self.editor.key(KeyCode::KeyS, CTRL);
        require(self.editor.state.console_logs.back().is_some_and(|entry| entry.message == format!("Saved scene -> {}", self.editor.state.rel_path(&path))),
            format!("Ctrl+S did not publish {relative}"))?;
        self.steps.push(json!({"archive": relative, "blake3": fixture::fingerprint(&path)?, "sidecar_blake3": fixture::fingerprint(&me_asset::AssetMeta::sidecar_path(&path))?}));
        Ok(())
    }

    fn check_disk(&mut self, path: &str, expected: &State) -> Result {
        let path = self.editor.state.project_root.join(path);
        let scene = if path.extension().is_some_and(|ext| ext == "bin") { load_scene_bin(&path)? } else { load_scene_ron(&path)? };
        let group = scene.entities.iter().find(|entity| entity.stable_id == fixture::GROUP).and_then(|entity| entity.lod_group.as_ref()).ok_or("saved scene lost its LOD Group")?;
        let author = expected.author()?;
        require(group.local_center == author.center && group.local_diameter == author.diameter && group.levels.len() == author.levels.len(), "saved scene lost the authored reference sphere or thresholds")?;
        for (row, expected) in group.levels.iter().zip(&author.levels) {
            require(row.min_screen_height == expected.threshold && row.members.iter().copied().eq(expected.members.iter().map(|member| {
                if member.resolved { SerializedLodMemberRef::Entity(member.id) } else { SerializedLodMemberRef::Missing(member.id) }
            })), "saved scene lost a threshold or stable member reference")?;
        }
        Ok(())
    }

    pub(super) fn archives_and_play(&mut self) -> Result {
        use LodSelectionStatus::Selected;
        self.edit(THRESHOLD, "60", KeyCode::Enter)?;
        let author = self.record("archive-author-input")?;
        for name in ["ld-authored.mscene.ron", "ld-authored.mscene.bin"] { self.save(name)?; }
        for (label, path) in [("reopen-ron", "assets/scenes/ld-authored.mscene.ron"), ("reopen-binary", "assets/scenes/ld-authored.mscene.bin")] {
            self.check_disk(path, &author)?;
            self.reset(path)?;
            let reopened = self.record(label)?;
            require(reopened.author == author.author && reopened.undo == 0 && reopened.redo == 0 && !reopened.dirty, format!("{label} did not restore authored thresholds and stable bindings"))?;
            self.views(label, (Some(2), Some(2), Selected), 1, true)?;
        }

        self.edit("LodGroup_Threshold_1", "30", KeyCode::Enter)?;
        let entry = self.record("play-author-entry")?;
        self.preview("LodGroup_PreviewLevel_0")?;
        let group = self.entity(fixture::GROUP)?;
        require(self.editor.state.lod_scene_preview(group) == LodScenePreviewMode::Level(0), "preview setup did not force LOD0")?;
        self.editor.key(KeyCode::KeyP, CTRL);
        let playing = self.record("playing")?;
        require(playing.playing && !playing.paused && playing.author == entry.author, "Play did not start with the author fields")?;
        self.views("playing-auto", (Some(2), Some(2), Selected), 1, false)?;
        self.read_only("play")?;
        self.capture("ld-ue-01-05-playing-read-only.png")?;

        let group = self.entity(fixture::GROUP)?;
        self.editor.app.world.get_mut::<LodGroup>(group).ok_or("runtime LOD Group missing")?.local_diameter = 9.0;
        self.editor.app.tick_edit_only();
        let runtime = self.record("runtime-only-diameter")?;
        require(runtime.author()?.diameter == 9.0, "runtime-only fixture edit was not observed")?;
        self.editor.key(KeyCode::KeyP, CTRL | ModifiersState::SHIFT);
        let paused = self.record("paused")?;
        require(paused.playing && paused.paused && paused.author == runtime.author, "Pause did not preserve the current runtime group")?;
        self.read_only("pause")?;
        self.capture("ld-ue-01-06-paused-read-only.png")?;
        self.editor.key(KeyCode::KeyP, CTRL);
        self.select(fixture::GROUP)?;
        let stopped = self.record("stop-restores-author-and-history")?;
        require(stopped == entry, "Stop did not restore author fields, dirty state and undo/redo depth")?;
        self.views("post-stop-auto", (Some(2), Some(2), Selected), 1, false)?;
        self.capture("ld-ue-01-07-stop.png")
    }

    fn read_only(&mut self, mode: &str) -> Result {
        self.expect_label("LodGroup_ReadOnly", "Read-only while playing")?;
        let before = self.record(&format!("{mode}-read-only-before"))?;
        for id in [THRESHOLD, "LodGroup_PickMember_0", "LodGroup_Center_0", DIAMETER, BOUNDS, ADD, "LodGroup_RemoveLevel_0", PREVIEW] {
            self.passive_click(&format!("{id}::disabled"), "disabled-center")?;
        }
        self.tap(KeyCode::Tab);
        require(!self.editor.tree().iter().any(|(_, node)| node.name.starts_with("LodGroup_") && !node.name.contains("::")
            && node.style.border_color == crate::theme_ext::pk::PINK), format!("{mode}: Tab focused an author control"))?;
        require(self.record(&format!("{mode}-read-only-after"))? == before, format!("{mode}: disabled input wrote an author transaction"))
    }
}
