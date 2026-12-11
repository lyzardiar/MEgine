//! LP-07 authoring replay through the production Mixer controls.

use super::{Editor, MASTER, MUSIC, Result, SFX, err, require, ui::{find, is_button, labels, rect}, window_frames::WindowFrames};
use crate::{audio_mixer_low_pass::{ADD, BYPASS, CUTOFF, ERROR, REMOVE, SLIDER}, controls::EditorInputController, keyboard::EditorKeyInput, state::{ActiveModal, FocusPanel}};
use me_audio::AudioEngine;
use me_project::audio_mixer::{AUDIO_MIXER_SCHEMA_VERSION, MixerGroupId, MixerLowPassDef, MixerReverbDef, PROJECT_AUDIO_MIXER_REL_PATH};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::fs;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const SECTION: &str = "MixerLowPassSection";
const ERROR_ID: &str = "MixerLowPassCutoffError";
const MODE: &str = "MixerLowPassMode";
const SAVE: &str = "Btn_SaveAudioMixer";
const NAME: &str = "Weapons and environmental effects with a long name";
const DEFAULT: MixerLowPassDef = MixerLowPassDef { cutoff_hz: 5000.0, bypass: false };
const SAVED: MixerLowPassDef = MixerLowPassDef { cutoff_hz: 1234.5, bypass: true };
const REVERB: MixerReverbDef = MixerReverbDef { wet: 0.625, decay_seconds: 2.4, bypass: false };

impl Editor {
    pub(super) fn low_pass_authoring(&mut self) -> Result<Value> { self.check_low_pass(None) }

    pub(super) fn low_pass_with_frames(&mut self) -> Result<Value> {
        let mut frames = WindowFrames::for_directory(&self.output, "lp-07-frames")?;
        let mut evidence = self.check_low_pass(Some(&mut frames))?;
        evidence["window_frames"] = frames.publish(&self.output)?;
        Ok(evidence)
    }

    fn check_low_pass(&mut self, mut frames: Option<&mut WindowFrames>) -> Result<Value> {
        let group = self.group("Weapons")?;
        let scene_dirty = self.state.scene_dirty;
        let path = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let original = fs::read(&path).map_err(err)?;
        let mut states = Vec::new();
        self.select_low_pass_group(group)?;
        self.low_pass_state(&mut frames, &mut states, 560.0, "empty", |tree| {
            expect(tree, "MixerLowPassState", "No Low Pass")?;
            interactive(tree, ADD, true)
        })?;
        let empty = self.docked("audio_mixer", 560.0, 1540.0);
        self.click(&empty, ADD, "::lbl")?;
        require(self.authored_low_pass(group) == Some(DEFAULT) && self.runtime_low_pass(group) == Some(DEFAULT)
            && self.focused_low_pass(BYPASS) && self.state.mixer.history_depths() == [1, 0], "Add did not install 5000 Hz, focus Bypass, or record exactly one edit")?;
        self.low_pass_state(&mut frames, &mut states, 560.0, "default-5000", |tree| {
            expect(tree, "MixerLowPassState", "Enabled")?;
            expect_cutoff(tree, "5000")?;
            expect(tree, "MixerSaveState", "Unsaved changes")
        })?;
        self.key(KeyCode::Tab, false, None)?;
        require(self.focused_low_pass(CUTOFF), "Tab from Bypass did not reach the cutoff field")?;
        self.key(KeyCode::ArrowRight, false, None)?;
        require(self.authored_low_pass(group).is_some_and(|value| value.cutoff_hz == 5001.0), "arrow did not add 1 Hz")?;
        self.check_low_pass_drag(group)?;
        self.type_low_pass("1234.5")?;
        self.type_low_pass("1234.5")?;
        require(self.authored_low_pass(group).is_some_and(|value| value.cutoff_hz == 1234.5) && self.state.mixer.history_depths() == [4, 0], "decimal confirmation did not preserve precision or same-value history")?;
        self.check_low_pass_invalid(group, &mut frames, &mut states)?;

        let tree = self.docked("audio_mixer", 560.0, 1540.0);
        self.click(&tree, CUTOFF, "::lbl")?;
        self.key(KeyCode::End, false, None)?;
        self.key(KeyCode::ArrowLeft, false, None)?;
        self.key(KeyCode::Digit9, false, Some("9"))?;
        require(self.authored_low_pass(group).is_some_and(|value| value.cutoff_hz == 1234.5), "draft cursor changed the author value")?;
        self.key(KeyCode::Tab, true, None)?;
        require(self.focused_low_pass(BYPASS), "Shift+Tab did not leave the cutoff draft")?;
        self.key(KeyCode::Space, false, None)?;
        require(self.authored_low_pass(group) == Some(SAVED) && self.state.mixer.history_depths() == [5, 0], "Space Bypass did not record one edit")?;
        self.command("MixerUndo")?;
        require(self.authored_low_pass(group) == Some(MixerLowPassDef { bypass: false, ..SAVED })
            && self.state.mixer.history_depths() == [4, 1] && self.focused_low_pass(&format!("MixerSelectGroup_{}", group.0)), "Undo Bypass did not restore value and selected-group focus")?;
        self.command("MixerRedo")?;
        require(self.authored_low_pass(group) == Some(SAVED), "Redo Bypass lost value")?;
        self.command("MixerReverbAdd")?;
        for (control, value) in [("MixerReverbWet", "62.5"), ("MixerReverbDecay", "2.4")] {
            self.command(control)?;
            self.key(KeyCode::Digit1, false, Some(value))?;
            self.key(KeyCode::Enter, false, None)?;
        }
        require(self.state.mixer.group(group).and_then(|def| def.reverb) == Some(REVERB), "fixture reverb was not authored")?;
        let snapshot = self.state.mixer.asset.snapshots[1].clone();
        self.command(&format!("MixerSelectSnap_{}", snapshot.id.0))?;
        self.snapshot(&snapshot.name, 1)?;
        require(self.state.mixer.selected == snapshot.id && self.authored_low_pass(group) == Some(SAVED) && self.runtime_low_pass(group) == Some(SAVED),
            "snapshot selection or transition changed the shared Low Pass")?;
        self.low_pass_state(&mut frames, &mut states, 560.0, "bypassed-with-reverb", |tree| {
            expect(tree, "MixerLowPassState", "Bypassed")?;
            expect(tree, "MixerLowPassShared", "Shared across all snapshots")?;
            expect(tree, "MixerReverbState", "Enabled")?;
            expect_cutoff(tree, "1234.5")
        })?;
        self.command(REMOVE)?;
        require(self.authored_low_pass(group).is_none() && self.runtime_low_pass(group).is_none() && self.focused_low_pass(ADD)
            && self.state.mixer.group(group).and_then(|def| def.reverb) == Some(REVERB), "Remove did not clear just Low Pass and focus Add")?;
        self.low_pass_state(&mut frames, &mut states, 300.0, "removed", |tree| expect(tree, "MixerReverbState", "Enabled"))?;
        self.command("MixerUndo")?;
        require(self.authored_low_pass(group) == Some(SAVED), "Undo Remove did not restore cutoff and bypass")?;
        self.select_low_pass_group(SFX)?;
        self.low_pass_state(&mut frames, &mut states, 300.0, "second-group-empty", |tree| {
            expect(tree, "MixerLowPassGroup", "Group: Sfx")?;
            expect(tree, "MixerLowPassState", "No Low Pass")
        })?;
        self.command(ADD)?;
        self.change_low_pass_route(group)?;
        self.select_low_pass_group(MASTER)?;
        self.command(ADD)?;
        require(self.authored_low_pass(MASTER).is_none(), "Master accepted a Low Pass insert")?;
        self.low_pass_state(&mut frames, &mut states, 200.0, "master", |tree| {
            expect(tree, "MixerLowPassState", "Low Pass unavailable on Master")?;
            for id in [ADD, BYPASS, CUTOFF, SLIDER, REMOVE] { require(find(tree, id).is_err(), format!("Master exposes {id}"))?; }
            Ok(())
        })?;
        self.select_low_pass_group(group)?;
        let layouts = self.low_pass_layout(&mut frames)?;
        self.check_low_pass_settings(&mut frames)?;
        require(fs::read(&path).map_err(err)? == original && self.state.scene_dirty == scene_dirty && self.state.mixer.dirty(), "author changes were saved implicitly or dirtied the scene")?;
        self.command(SAVE)?;
        let saved = fs::read(&path).map_err(err)?;
        let text = std::str::from_utf8(&saved).map_err(err)?;
        require(text.contains(&format!("schema_version: {AUDIO_MIXER_SCHEMA_VERSION}")) && text.contains("low_pass:"), "explicit save did not write current Low Pass fields")?;
        fs::write(self.output.join("lp-07.saved.AudioMixer.ron"), &saved).map_err(err)?;
        self.command("MixerReload")?;
        require(self.authored_low_pass(group) == Some(SAVED) && self.authored_low_pass(SFX) == Some(DEFAULT)
            && self.state.mixer.group(group).is_some_and(|def| def.name == NAME && def.output == Some(MUSIC) && def.reverb == Some(REVERB))
            && !self.state.mixer.dirty(), "reopen lost stable IDs, route, inserts or saved state")?;
        self.low_pass_state(&mut frames, &mut states, 300.0, "saved-reopened", |tree| {
            expect(tree, "MixerSaveState", "Saved")?;
            expect_cutoff(tree, "1234.5")
        })?;
        let play = self.check_low_pass_play(group, &path, &saved, &mut frames, &mut states)?;
        self.check_low_pass_locked(&path, &saved, &mut frames, &mut states)?;
        require(self.state.scene_dirty == scene_dirty, "LP-07 changed the scene dirty flag")?;
        Ok(json!({"groups": {"A": group.0.to_string(), "B": SFX.0.to_string()}, "shared_snapshot": snapshot.name,
            "saved_ron": "lp-07.saved.AudioMixer.ron", "saved_a": SAVED, "saved_b": DEFAULT, "saved_reverb": REVERB,
            "route": {"name": NAME, "parent": MUSIC.0.to_string()}, "log_slider_hz": [20, 20000, 632], "slider_undo": {"release": 1, "escape": 0},
            "play": play, "ui_states": states, "layouts": layouts}))
    }

    fn check_low_pass_drag(&mut self, group: MixerGroupId) -> Result {
        let tree = self.docked("audio_mixer", 560.0, 1540.0);
        let slider = rect(&tree, SLIDER)?;
        let y = slider.y + slider.height * 0.5;
        let mut controller = EditorInputController::default();
        controller.cursor_px = [slider.x + 2.0, y];
        controller.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        require(self.focused_low_pass(CUTOFF), "pointer did not start a cutoff slider gesture")?;
        for (fraction, hz) in [(0.0, 20.0), (1.0, 20000.0), (0.5, 632.0)] {
            controller.handle_cursor_moved(slider.x + slider.width * fraction, y, Some(&tree), &mut self.state, &mut self.app);
            require(self.authored_low_pass(group).is_some_and(|value| value.cutoff_hz == hz) && self.state.mixer.history_depths() == [2, 0],
                format!("slider fraction {fraction} did not preview {hz} Hz without creating history"))?;
        }
        controller.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
        require(self.runtime_low_pass(group).is_some_and(|value| value.cutoff_hz == 632.0) && self.state.mixer.history_depths() == [3, 0],
            "slider did not commit one log-mapped edit")?;
        controller.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        controller.handle_cursor_moved(slider.x + slider.width, y, Some(&tree), &mut self.state, &mut self.app);
        controller.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        require(self.authored_low_pass(group).is_some_and(|value| value.cutoff_hz == 632.0) && self.runtime_low_pass(group) == self.authored_low_pass(group)
            && self.state.mixer.history_depths() == [3, 0], "Escape did not cancel the gesture without history")?;
        Ok(())
    }

    fn check_low_pass_invalid(&mut self, group: MixerGroupId, frames: &mut Option<&mut WindowFrames>, states: &mut Vec<Value>) -> Result {
        let before = self.authored_low_pass(group);
        let history = self.state.mixer.history_depths();
        for (name, text) in [("invalid-low", "19.9"), ("invalid-high", "20000.1"), ("invalid-empty", ""), ("invalid-nan", "NaN"), ("invalid-infinity", "inf"), ("invalid-text", "audio")] {
            self.type_low_pass(text)?;
            let tree = self.docked("audio_mixer", 200.0, 1540.0);
            expect(&tree, ERROR_ID, ERROR)?;
            require(self.authored_low_pass(group) == before && self.runtime_low_pass(group) == before && self.focused_low_pass(CUTOFF)
                && self.state.mixer.history_depths() == history, format!("{name} changed the effective value, focus or history"))?;
            if matches!(name, "invalid-low" | "invalid-high") { record(self, frames, states, &tree, name)?; }
            self.key(KeyCode::Escape, false, None)?;
            let cleared = self.docked("audio_mixer", 200.0, 1540.0);
            require(find(&cleared, ERROR_ID).is_err() && self.focused_low_pass(CUTOFF), "Escape did not clear the error in place")?;
            expect_cutoff(&cleared, "1234.5")?;
        }
        self.type_low_pass("19.9")?;
        self.command(&format!("MixerStripSelect_{}", SFX.0))?;
        self.select_low_pass_group(group)?;
        let tree = self.docked("audio_mixer", 560.0, 1540.0);
        require(find(&tree, ERROR_ID).is_err(), "group selection kept a stale numeric draft")
    }

    fn change_low_pass_route(&mut self, group: MixerGroupId) -> Result {
        self.select_low_pass_group(group)?;
        self.command(&format!("MixerRename_{}", group.0))?;
        for _ in "Weapons".chars() { self.key(KeyCode::Backspace, false, None)?; }
        self.key(KeyCode::KeyW, false, Some(NAME))?;
        self.key(KeyCode::Enter, false, None)?;
        self.command(&format!("Btn_MixerRouteOut_{}", group.0))?;
        self.command(&format!("MixerParent_{}", MUSIC.0))?;
        require(self.state.mixer.group(group).is_some_and(|def| def.name == NAME && def.output == Some(MUSIC))
            && self.authored_low_pass(group) == Some(SAVED) && self.authored_low_pass(SFX) == Some(DEFAULT), "rename or reparent lost stable Low Pass ownership")
    }

    fn check_low_pass_play(&mut self, group: MixerGroupId, path: &std::path::Path, saved: &[u8], frames: &mut Option<&mut WindowFrames>, states: &mut Vec<Value>) -> Result<Value> {
        self.type_low_pass("1100.25")?;
        self.type_low_pass("1250.75")?;
        self.command("MixerUndo")?;
        let before = self.state.mixer.asset.clone();
        let history = self.state.mixer.history_depths();
        require(self.state.mixer.dirty() && history == [1, 1], "Play fixture lacks dirty author value and redo history")?;
        self.type_low_pass("19.9")?;
        self.play()?;
        self.low_pass_state(frames, states, 300.0, "play-before-edit", |tree| {
            expect(tree, MODE, "Temporary in Play · Reverts on Stop")?;
            expect(tree, "MixerSaveState", "Unsaved changes")?;
            expect_cutoff(tree, "1100.25")?;
            require(find(tree, ERROR_ID).is_err(), "Play kept a stale draft")?;
            for id in [REMOVE, SAVE, "MixerUndo", "MixerRedo"] { interactive(tree, id, false)?; }
            Ok(())
        })?;
        self.select_low_pass_group(MUSIC)?;
        self.low_pass_state(frames, states, 300.0, "play-empty", |tree| {
            expect(tree, "MixerLowPassState", "No Low Pass")?;
            interactive(tree, ADD, false)
        })?;
        self.command(ADD)?;
        self.select_low_pass_group(group)?;
        for id in [REMOVE, SAVE, "MixerUndo", "MixerRedo"] { self.command(id)?; }
        self.command(BYPASS)?;
        self.type_low_pass("777.25")?;
        let live = self.runtime_low_pass(group);
        require(live == Some(MixerLowPassDef { cutoff_hz: 777.25, bypass: false }) && self.state.mixer.asset == before
            && self.app.world.non_send::<AudioEngine>().mixer_group_reverb(group) == Some(REVERB), "Play edit did not stay temporary or affected Reverb")?;
        self.snapshot("CombatFocus", 1)?;
        self.step(7)?;
        require(self.runtime_low_pass(group) == live && self.app.world.non_send::<AudioEngine>().active_mixer_snapshot().1 == "CombatFocus",
            "completed Play snapshot transition changed the temporary Low Pass")?;
        self.low_pass_state(frames, states, 300.0, "play-temporary", |tree| expect_cutoff(tree, "777.25"))?;
        self.state.exit_play_mode(&mut self.app);
        require(self.state.mixer.asset == before && self.state.mixer.dirty() && self.state.mixer.history_depths() == history
            && self.runtime_low_pass(group) == self.authored_low_pass(group) && fs::read(path).map_err(err)? == saved, "Stop did not restore author values, file, dirty flag and history")?;
        self.low_pass_state(frames, states, 300.0, "stopped", |tree| {
            expect(tree, "MixerSaveState", "Unsaved changes")?;
            expect_cutoff(tree, "1100.25")
        })?;
        self.command("MixerRedo")?;
        require(self.authored_low_pass(group).is_some_and(|low_pass| low_pass.cutoff_hz == 1250.75), "Stop changed the redo value")?;
        self.command("MixerUndo")?;
        self.command("MixerUndo")?;
        require(!self.state.mixer.dirty() && self.authored_low_pass(group) == Some(SAVED), "Stop changed the undo value")?;
        Ok(json!({"temporary": live, "restored": {"cutoff_hz": 1100.25, "bypass": true}, "undo_redo_depth": history, "dirty": true}))
    }

    fn check_low_pass_locked(&mut self, path: &std::path::Path, saved: &[u8], frames: &mut Option<&mut WindowFrames>, states: &mut Vec<Value>) -> Result {
        let newer = std::str::from_utf8(saved).map_err(err)?.replacen(&format!("schema_version: {AUDIO_MIXER_SCHEMA_VERSION}"), "schema_version: 999", 1);
        fs::write(path, &newer).map_err(err)?;
        self.command("MixerReload")?;
        self.select_low_pass_group(SFX)?;
        self.low_pass_state(frames, states, 200.0, "read-only", |tree| {
            expect(tree, MODE, "Read-only")?;
            require(find(tree, "MixerBlockedBanner").is_ok(), "read-only reason is missing")?;
            interactive(tree, ADD, false)?;
            interactive(tree, SAVE, false)
        })?;
        let locked = self.state.mixer.asset.clone();
        self.play()?;
        self.low_pass_state(frames, states, 200.0, "read-only-in-play", |tree| expect(tree, MODE, "Read-only"))?;
        for id in [ADD, BYPASS, CUTOFF, REMOVE, SAVE] { self.command(id)?; }
        self.state.exit_play_mode(&mut self.app);
        require(self.command(SAVE).is_err() && !self.state.mixer.writable() && self.state.mixer.asset == locked
            && self.state.mixer.history_depths() == [0, 0] && fs::read(path).map_err(err)? == newer.as_bytes(), "write lock allowed a Low Pass change or save")
    }

    fn low_pass_layout(&mut self, frames: &mut Option<&mut WindowFrames>) -> Result<Vec<Value>> {
        let group = self.state.mixer.group;
        let solo = format!("MixerSolo_{}", group.0);
        self.command(&solo)?;
        let mut layouts = Vec::new();
        for width in [560.0, 300.0, 200.0] {
            self.state.mixer_scroll = 0.0;
            let tree = self.docked("audio_mixer", width, 1540.0);
            expect(&tree, "MixerLowPassGroup", NAME)?;
            expect_cutoff(&tree, "1234.5")?;
            let section = layout_rects(&tree, width, false)?;
            let stops = insert_stops(&self.state);
            require(stops == [BYPASS, CUTOFF, REMOVE, "MixerReverbBypass", "MixerReverbWet", "MixerReverbDecay", "MixerReverbRemove"], "Low Pass and Reverb have incorrect Tab stops")?;
            save_frame(self, frames, &tree, &format!("mixer-{width:.0}"))?;
            layouts.push(json!({"width": width, "section_width": section.width, "tab_order": stops}));
        }
        self.type_low_pass("19.9")?;
        let invalid = self.docked("audio_mixer", 200.0, 1540.0);
        expect(&invalid, ERROR_ID, ERROR)?;
        layout_rects(&invalid, 200.0, true)?;
        save_frame(self, frames, &invalid, "mixer-200-both-inserts-error")?;
        self.key(KeyCode::Tab, true, None)?;
        layouts[2]["scroll_actions"] = self.low_pass_tab_scroll(frames)?;
        self.command(&solo)?;
        Ok(layouts)
    }

    fn low_pass_tab_scroll(&mut self, frames: &mut Option<&mut WindowFrames>) -> Result<Value> {
        let mut order = insert_stops(&self.state);
        order.push(crate::audio_mixer_echo::ADD.into());
        order.extend(["Btn_MixerAddGroup".into(), "Btn_MixerClearAllSolo".into()]);
        let all = self.state.mixer.focus_order.borrow();
        let start = all.iter().position(|id| id == BYPASS).and_then(|index| index.checked_sub(1)).map(|index| all[index].clone()).ok_or("missing focus stop before Low Pass")?;
        drop(all);
        self.state.mixer.focus_control(&start);
        self.state.mixer_scroll = 0.0;
        let mut entries = Vec::new();
        for (shift, stops) in [(false, order.clone()), (true, order.iter().rev().skip(1).cloned().collect())] {
            let start_scroll = self.state.mixer_scroll;
            let mut moved = false;
            for id in &stops {
                let before = self.state.mixer_scroll;
                self.key(KeyCode::Tab, shift, None)?;
                let tree = self.docked("audio_mixer", 200.0, 250.0);
                require(self.focused_low_pass(id), format!("Tab shift={shift} did not focus {id}"))?;
                let pane = rect(&tree, "AudioMixerPane")?;
                let item = rect(&tree, id)?;
                require(item.y >= pane.y - 0.01 && item.y + item.height <= pane.y + pane.height + 0.01, format!("Tab did not scroll {id} into view"))?;
                let hit = crate::controls_ctx::hover_name(&tree, item.x + item.width * 0.5, item.y + item.height * 0.5);
                require(hit == *id, format!("revealed control {id} is occluded by {hit}"))?;
                let scroll = self.state.mixer_scroll;
                moved |= if shift { scroll < before } else { scroll > before };
                entries.push(json!({"shift": shift, "focus": id, "scroll_px": scroll, "focus_y": item.y - pane.y}));
                if matches!((shift, id.as_str()), (false, "Btn_MixerClearAllSolo") | (true, BYPASS)) {
                    save_frame(self, frames, &tree, if shift { "mixer-200-tab-reverse" } else { "mixer-200-tab-forward" })?;
                }
            }
            require(moved && if shift { self.state.mixer_scroll < start_scroll } else { self.state.mixer_scroll > start_scroll }, "Tab did not scroll in both directions")?;
        }
        self.state.mixer_scroll = 0.0;
        self.key(KeyCode::Tab, false, None)?;
        let tree = self.docked("audio_mixer", 200.0, 1540.0);
        require(find(&tree, ERROR_ID).is_err(), "Tab returned to a stale cutoff error")?;
        Ok(json!(entries))
    }

    fn check_low_pass_settings(&mut self, frames: &mut Option<&mut WindowFrames>) -> Result {
        self.state.active_modal = ActiveModal::ProjectSettings;
        self.command("SettingsCat_AudioMixer")?;
        self.state.mixer.focus_control(BYPASS);
        self.docked("audio_mixer", 560.0, 900.0);
        require(insert_stops(&self.state) == [BYPASS, CUTOFF, REMOVE, "MixerReverbBypass", "MixerReverbWet", "MixerReverbDecay", "MixerReverbRemove"],
            "Project Settings did not expose exactly one shared insert focus order")?;
        self.key(KeyCode::Tab, false, None)?;
        let tree = self.docked("audio_mixer", 560.0, 900.0);
        require(self.focused_low_pass(CUTOFF), "Project Settings Tab did not reach cutoff")?;
        let field = rect(&tree, CUTOFF)?;
        let hit = crate::controls_ctx::hover_name(&tree, field.x + field.width * 0.5, field.y + field.height * 0.5);
        require(hit == CUTOFF, format!("Project Settings did not reveal cutoff: {hit}"))?;
        self.click(&tree, CUTOFF, "::lbl")?;
        self.key(KeyCode::Digit1, false, Some("1234.5"))?;
        self.key(KeyCode::Enter, false, None)?;
        save_frame(self, frames, &tree, "project-settings")?;
        self.state.active_modal = ActiveModal::None;
        self.state.mixer_scroll = 0.0;
        Ok(())
    }

    fn low_pass_state(&mut self, frames: &mut Option<&mut WindowFrames>, states: &mut Vec<Value>, width: f32, name: &str, check: impl FnOnce(&UiTree) -> Result) -> Result {
        self.state.mixer_scroll = 0.0;
        let tree = self.docked("audio_mixer", width, 1540.0);
        check(&tree)?;
        record(self, frames, states, &tree, name)
    }

    fn select_low_pass_group(&mut self, group: MixerGroupId) -> Result {
        self.state.mixer_scroll = 0.0;
        self.state.focus_panel = FocusPanel::AudioMixer;
        self.command(&format!("MixerStripSelect_{}", group.0))
    }

    fn type_low_pass(&mut self, text: &str) -> Result {
        self.command(CUTOFF)?;
        if text.is_empty() { self.key(KeyCode::Backspace, false, None)?; } else { self.key(KeyCode::Digit1, false, Some(text))?; }
        self.key(KeyCode::Enter, false, None)
    }

    fn focused_low_pass(&self, id: &str) -> bool { self.state.mixer.focus.as_deref() == Some(id) }
    fn authored_low_pass(&self, group: MixerGroupId) -> Option<MixerLowPassDef> { self.state.mixer.group(group)?.low_pass }
    fn runtime_low_pass(&self, group: MixerGroupId) -> Option<MixerLowPassDef> { self.app.world.non_send::<AudioEngine>().mixer_group_low_pass(group) }
}

fn insert_stops(state: &crate::state::EditorState) -> Vec<String> {
    state.mixer.focus_order.borrow().iter().filter(|id| id.starts_with("MixerLowPass") || id.starts_with("MixerReverb")).cloned().collect()
}

fn layout_rects(tree: &UiTree, width: f32, invalid: bool) -> Result<UiRect> {
    let pane = rect(tree, "AudioMixerPane")?;
    let section = rect(tree, SECTION)?;
    let path = rect(tree, "MixerPathPreview")?;
    let reverb = rect(tree, "MixerReverbSection")?;
    let bottom = rect(tree, "MixerBottom")?;
    require(pane.width == width && section.width == if width >= 560.0 { 326.0 } else { width - 16.0 }, "unexpected Mixer or Low Pass width")?;
    require(path.y + path.height <= section.y + 0.01 && section.y + section.height <= reverb.y + 0.01
        && reverb.y + reverb.height <= bottom.y + 0.01, "route, Low Pass, Reverb and bottom actions are out of order")?;
    let value = rect(tree, CUTOFF)?;
    let slider = rect(tree, SLIDER)?;
    let unit = rect(tree, "MixerLowPassCutoffUnit")?;
    require(value.height == 24.0 && slider.height == 24.0 && value.x + value.width <= unit.x + 0.01, "cutoff height or fixed unit is incorrect")?;
    require(if width < 300.0 { slider.width == width - 16.0 && slider.y >= value.y + value.height }
        else { (slider.y - value.y).abs() < 0.01 && slider.x + slider.width <= value.x + 0.01 }, "cutoff slider is in the wrong layout tier")?;
    let limits = [pane.x + 7.9, pane.x + width - 7.9];
    for id in [SECTION, BYPASS, CUTOFF, SLIDER, REMOVE, "MixerReverbSection", "MixerReverbRemove", "Btn_MixerAddGroup", "Btn_MixerClearAllSolo"] {
        let r = rect(tree, id)?;
        require(r.x >= limits[0] && r.x + r.width <= limits[1], format!("{id} exceeds horizontal bounds at {width}px"))?;
    }
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("MixerLowPass") || node.name.starts_with("MixerReverb")) {
        if let WidgetKind::Label { text, font_size } = &node.kind {
            require(crate::kit::measure(text, *font_size, node.style.font) <= node.computed_rect.width + 0.01,
                format!("{} clips {text:?} at {width}px", node.name))?;
        }
    }
    if invalid {
        let error = rect(tree, ERROR_ID)?;
        require(error.height > 0.0 && error.x >= limits[0] && error.x + error.width <= limits[1]
            && rect(tree, "MixerLowPassGroup")?.height > 17.0, "error or wrapped group name exceeded 200px layout")?;
    }
    Ok(section)
}

fn expect(tree: &UiTree, id: &str, expected: &str) -> Result {
    let actual = labels(tree, id);
    require(actual.contains(expected), format!("{id}: expected {expected:?}, got {actual:?}"))
}

fn expect_cutoff(tree: &UiTree, number: &str) -> Result {
    expect(tree, CUTOFF, number)?;
    expect(tree, "MixerLowPassCutoffUnit", "Hz")
}

fn interactive(tree: &UiTree, id: &str, expected: bool) -> Result {
    require(is_button(find(tree, id)?) == expected, format!("{id} interactive should be {expected}"))
}

fn save_frame(editor: &Editor, frames: &mut Option<&mut WindowFrames>, tree: &UiTree, name: &str) -> Result {
    if let Some(frames) = frames.as_deref_mut() { frames.save(editor, tree, &format!("{name}.png"))?; }
    Ok(())
}

fn record(editor: &Editor, frames: &mut Option<&mut WindowFrames>, states: &mut Vec<Value>, tree: &UiTree, name: &str) -> Result {
    let controls: serde_json::Map<String, Value> = [ADD, BYPASS, CUTOFF, REMOVE, SAVE, "MixerUndo", "MixerRedo"].into_iter()
        .filter_map(|id| find(tree, id).ok().map(|node| (id.into(), json!({"interactive": is_button(node), "text": labels(tree, id)})))).collect();
    states.push(json!({"name": name, "width": rect(tree, "AudioMixerPane")?.width, "focus": editor.state.mixer.focus,
        "group": labels(tree, "MixerLowPassGroup"), "state": labels(tree, "MixerLowPassState"), "mode": labels(tree, MODE),
        "save": labels(tree, "MixerSaveState"), "write_lock": labels(tree, "MixerBlockedBanner"), "error": labels(tree, ERROR_ID), "controls": controls}));
    save_frame(editor, frames, tree, name)
}
