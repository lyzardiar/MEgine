//! ECHO-U01–06 through the production Mixer panel and audio engine.

use super::{Editor, MASTER, MUSIC, Result, SFX, err, input, require, ui::{find, is_button, labels, rect, verify_text}, window_frames::WindowFrames};
use crate::{audio_mixer_echo::{ADD, BYPASS, REMOVE}, controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, state::{ActiveModal, FocusPanel}};
use me_audio::AudioEngine;
use me_project::audio_mixer::{AudioMixerAsset, MixerEchoDef, MixerGroupId, PROJECT_AUDIO_MIXER_REL_PATH};
use me_ui::{UiRect, UiTree};
use serde_json::{Value, json};
use std::fs;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const DELAY: &str = "MixerEchoDelay";
const FEEDBACK: &str = "MixerEchoFeedback";
const WET: &str = "MixerEchoWet";
const SLIDER: &str = "MixerEchoSliderDelay";
const SECTION: &str = "MixerEchoSection";
const STATE: &str = "MixerEchoState";
const MODE: &str = "MixerEchoMode";
const SAVE: &str = "Btn_SaveAudioMixer";
const LONG_NAME: &str = "Weapons and environmental effects with a long name";
const DEFAULT: MixerEchoDef = MixerEchoDef { delay_ms: 250.0, feedback: 0.35, wet: 0.25, bypass: false };
const FRACTIONAL: MixerEchoDef = MixerEchoDef { delay_ms: 123.5, feedback: 0.625, wet: 0.375, bypass: false };
const FIELDS: [&str; 3] = [DELAY, FEEDBACK, WET];
const INSERT: [&str; 5] = [BYPASS, DELAY, FEEDBACK, WET, REMOVE];

impl Editor {
    pub(super) fn echo_insertion(&mut self) -> Result<Value> {
        let group = self.echo_fixture(true, false)?;
        let empty = self.echo_panel(560.0);
        text(&empty, STATE, "No Echo")?;
        self.click(&empty, ADD, "::lbl")?;
        let enabled = self.echo_panel(560.0);
        text(&enabled, "MixerEchoTitle", "Echo")?;
        text(&enabled, "MixerEchoShared", "Shared across all snapshots")?;
        echo_readout(&enabled, "Enabled", ["250", "35", "25"])?;
        require(find(&enabled, ADD).is_err() && self.echo_focus(BYPASS), "Add must leave only the installed insert and focus Bypass")?;
        for (first, second) in [("MixerLowPassSection", "MixerReverbSection"), ("MixerReverbSection", SECTION), (SECTION, "MixerBottom")] {
            require(bottom(rect(&enabled, first)?) <= rect(&enabled, second)?.y + 0.01, format!("{first} must precede {second}"))?;
        }
        self.select_echo_group(SFX)?;
        text(&self.echo_panel(300.0), STATE, "No Echo")?;
        self.select_echo_group(MASTER)?;
        let master = self.echo_panel(200.0);
        text(&master, "MixerEchoGroup", "Group: Master")?;
        text(&master, STATE, "Echo unavailable on Master")?;
        for id in [ADD].into_iter().chain(INSERT) { require(find(&master, id).is_err(), format!("Master exposes {id}"))?; }
        self.select_echo_group(group)?;
        self.rename_echo_group(group, "Close Effects")?;
        self.command(&format!("Btn_MixerRouteOut_{}", group.0))?;
        self.command(&format!("MixerParent_{}", MUSIC.0))?;
        let snapshot = self.state.mixer.asset.snapshots.iter().find(|item| item.name == "CombatFocus").ok_or("missing CombatFocus")?.id;
        self.command(&format!("MixerSelectSnap_{}", snapshot.0))?;
        self.snapshot("Default", 1)?;
        self.select_echo_group(group)?;
        let docked = self.echo_panel(560.0);
        text(&docked, "MixerEchoGroup", "Group: Close Effects")?;
        require(labels(&docked, "MixerPathPreview").contains("→ Music") && self.authored_echo(group) == Some(DEFAULT)
            && self.runtime_echo(group) == Some(DEFAULT) && self.state.mixer.selected == snapshot, "route, snapshot or ownership changed Echo")?;
        self.state.active_modal = ActiveModal::ProjectSettings;
        self.command("SettingsCat_AudioMixer")?;
        self.state.mixer.focus_control(BYPASS);
        let settings = self.docked("hierarchy", 560.0, 1600.0);
        text(&settings, "MixerEchoGroup", "Group: Close Effects")?;
        echo_readout(&settings, "Enabled", ["250", "35", "25"])?;
        require(self.echo_stops() == INSERT, "Project Settings did not expose one shared set of Echo stops")?;
        self.click(&settings, BYPASS, "::lbl")?;
        self.state.active_modal = ActiveModal::None;
        text(&self.echo_panel(560.0), STATE, "Bypassed")?;
        Ok(json!({"group_id": group.0.to_string(), "default": DEFAULT, "shared_with_project_settings": true, "snapshot": "CombatFocus"}))
    }

    pub(super) fn echo_validation(&mut self) -> Result<Value> {
        let group = self.echo_fixture(false, true)?;
        for (field, values) in [(DELAY, ["1", "2000"]), (FEEDBACK, ["0", "95"]), (WET, ["0", "100"])] {
            for (number, arrow) in values.into_iter().zip([KeyCode::ArrowLeft, KeyCode::ArrowRight]) {
                self.type_echo(field, number)?;
                let tree = self.echo_panel(300.0);
                text(&tree, field, number)?;
                text(&tree, STATE, "Enabled")?;
                let history = self.state.mixer.history_depths();
                self.key(arrow, false, None)?;
                require(self.state.mixer.history_depths() == history, format!("{field} did not stop at {number}"))?;
            }
        }
        self.type_fractional_echo()?;
        echo_readout(&self.echo_panel(300.0), "Enabled", ["123.5", "62.5", "37.5"])?;
        require(self.authored_echo(group) == Some(FRACTIONAL) && self.runtime_echo(group) == Some(FRACTIONAL), "decimal Echo values were not converted or applied")?;
        self.command(SAVE)?;
        let history = self.state.mixer.history_depths();
        let invalid = [(DELAY, "0.9", "2000.1", "Enter a number from 1 to 2000 ms"),
            (FEEDBACK, "-0.1", "95.1", "Enter a number from 0 to 95%"), (WET, "-0.1", "100.1", "Enter a number from 0 to 100%")];
        for (field, under, over, hint) in invalid {
            self.command(field)?;
            self.key(KeyCode::Enter, false, None)?;
            for value in ["", "audio", "NaN", "inf", under, over] {
                self.type_echo(field, value)?;
                let tree = self.echo_panel(200.0);
                text(&tree, &format!("{field}Error"), hint)?;
                require(labels(&tree, field).contains(value) && self.echo_focus(field) && self.authored_echo(group) == Some(FRACTIONAL)
                    && self.runtime_echo(group) == Some(FRACTIONAL) && self.state.mixer.history_depths() == history && !self.state.mixer.dirty(),
                    format!("{field} rejected {value:?} without preserving the draft, author value, live value, or clean history"))?;
                self.key(KeyCode::Escape, false, None)?;
                require(find(&self.echo_panel(200.0), &format!("{field}Error")).is_err() && self.echo_focus(field), "Escape did not clear the draft in place")?;
            }
        }
        self.type_echo(DELAY, "0.9")?;
        self.select_echo_group(SFX)?;
        self.select_echo_group(group)?;
        require(find(&self.echo_panel(200.0), "MixerEchoDelayError").is_err(), "group switch retained a rejected draft")?;
        self.type_echo(DELAY, "0.9")?;
        self.key(KeyCode::Tab, false, None)?;
        require(self.echo_focus(FEEDBACK) && find(&self.echo_panel(200.0), "MixerEchoDelayError").is_err(), "Tab retained a rejected draft")?;
        self.key(KeyCode::ArrowRight, false, None)?;
        require(self.authored_echo(group).is_some_and(|echo| echo.feedback == 0.635), "direction key did not add one percentage point")?;
        self.key(KeyCode::Tab, true, None)?;
        self.type_echo(DELAY, "0.9")?;
        for _ in 0..3 { self.key(KeyCode::Backspace, false, None)?; }
        self.key(KeyCode::Digit1, false, Some("123.5"))?;
        self.key(KeyCode::Enter, false, None)?;
        require(find(&self.echo_panel(200.0), "MixerEchoDelayError").is_err() && self.echo_focus(DELAY), "correcting an invalid draft did not clear the error in place")?;
        self.key(KeyCode::Digit1, false, Some("12.5"))?;
        self.key(KeyCode::ArrowLeft, false, None)?;
        self.key(KeyCode::Digit3, false, Some("3"))?;
        self.key(KeyCode::Enter, false, None)?;
        require(self.authored_echo(group).is_some_and(|echo| echo.delay_ms == 12.35), "typing or caret movement changed the wrong number")?;
        Ok(json!({"invalid_inputs": 18, "decimal": FRACTIONAL, "endpoint_fields": 3, "discard": ["Escape", "group", "Tab"]}))
    }

    pub(super) fn echo_history(&mut self) -> Result<Value> {
        let group = self.echo_fixture(true, false)?;
        let baseline = self.state.mixer.asset.clone();
        self.command(SAVE)?;
        let history = self.state.mixer.history_depths()[0];
        let mut values = vec![None];
        for action in [ADD, BYPASS] {
            self.command(action)?;
            values.push(self.authored_echo(group));
        }
        let bypassed = self.echo_panel(560.0);
        text(&bypassed, STATE, "Bypassed")?;
        text(&bypassed, BYPASS, "[x] Bypass")?;
        self.type_echo(FEEDBACK, "62.5")?;
        values.push(Some(MixerEchoDef { feedback: 0.625, bypass: true, ..DEFAULT }));
        let tree = self.echo_panel(560.0);
        let slider = rect(&tree, SLIDER)?;
        let mut controller = self.press_echo_slider(&tree, slider);
        let y = slider.y + slider.height * 0.5;
        for (fraction, delay) in [(0.0, 1.0), (1.0, 2000.0), (0.5, 1001.0)] {
            controller.handle_cursor_moved(slider.x + slider.width * fraction, y, Some(&tree), &mut self.state, &mut self.app);
            require(self.runtime_echo(group).is_some_and(|echo| echo.delay_ms == delay) && self.authored_echo(group) == values[3]
                && self.state.mixer.history_depths() == [history + 3, 0], "drag preview wrote history or missed the quantized delay")?;
        }
        controller.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
        values.push(Some(MixerEchoDef { delay_ms: 1001.0, ..values[3].unwrap() }));
        require(self.authored_echo(group) == values[4] && self.state.mixer.history_depths() == [history + 4, 0], "slider release did not commit once")?;
        let mut controller = self.press_echo_slider(&tree, slider);
        controller.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        require(self.runtime_echo(group) == values[4] && self.authored_echo(group) == values[4] && self.state.mixer.history_depths() == [history + 4, 0], "Escape did not roll back the drag")?;
        let mut controller = self.press_echo_slider(&tree, slider);
        controller.handle_cursor_moved(slider.x + slider.width * 0.5, y, Some(&tree), &mut self.state, &mut self.app);
        controller.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
        require(self.state.mixer.history_depths() == [history + 4, 0], "a no-net-change drag added history")?;
        self.press_echo_slider(&tree, slider);
        self.select_echo_group(SFX)?;
        require(self.runtime_echo(group) == values[4], "changing group did not roll back the live drag")?;
        self.select_echo_group(group)?;
        self.command(REMOVE)?;
        values.push(None);
        require(self.echo_focus(ADD) && self.runtime_echo(group).is_none(), "remove did not clear the slot and focus Add")?;
        for (redo, states) in [(false, values[..5].iter().rev().copied().collect::<Vec<_>>()), (true, values[1..].to_vec())] {
            for expected in states {
                self.echo_shortcut(KeyCode::KeyZ, redo)?;
                require(self.authored_echo(group) == expected && self.runtime_echo(group) == expected && self.echo_focus(&format!("MixerSelectGroup_{}", group.0)),
                    "undo or redo changed ownership, runtime value, or group focus")?;
            }
            if !redo { require(self.state.mixer.asset == baseline && !self.state.mixer.dirty(), "undo to the saved baseline did not clear dirty")?; }
        }
        require(self.state.mixer.asset == baseline && !self.state.mixer.dirty(), "Echo history changed Low Pass or Reverb")?;
        Ok(json!({"transactions": 5, "slider_ms": [1, 2000, 1001], "cancelled": ["Escape", "change group"], "baseline_restored": true}))
    }

    pub(super) fn echo_persistence(&mut self) -> Result<Value> {
        let group = self.echo_fixture(true, false)?;
        let path = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        self.command(SAVE)?;
        let modern = fs::read_to_string(&path).map_err(err)?;
        require(modern.contains("schema_version: 8") && !modern.contains("echo:"), "saving empty slots must omit Echo")?;
        let v3 = modern.replacen("schema_version: 8", "schema_version: 3", 1);
        let legacy_group = self.state.mixer.group(group).cloned().ok_or("missing legacy group")?;
        fs::write(&path, &v3).map_err(err)?;
        self.command("MixerReload")?;
        text(&self.echo_panel(300.0), STATE, "No Echo")?;
        require(self.state.mixer.group(group) == Some(&legacy_group), "v3 migration changed the earlier inserts")?;
        self.command("MixerAuditionPlayBtn")?;
        self.command("MixerAuditionStopBtn")?;
        self.play()?;
        self.state.exit_play_mode(&mut self.app);
        require(fs::read(&path).map_err(err)? == v3.as_bytes(), "v3 changed during open, audition or Play/Stop")?;
        self.command(ADD)?;
        self.type_fractional_echo()?;
        self.command(BYPASS)?;
        let dirty = self.echo_panel(200.0);
        text(&dirty, "MixerTitle", "Mixer *")?;
        text(&dirty, "MixerSaveState", "Unsaved changes")?;
        require(fs::read(&path).map_err(err)? == v3.as_bytes(), "author edits saved implicitly")?;
        self.command(SAVE)?;
        let saved = fs::read_to_string(&path).map_err(err)?;
        require(saved.contains("schema_version: 8") && saved.contains("echo:"), "explicit save did not write the Echo insert")?;
        fs::write(self.output.join("echo-u04.saved.AudioMixer.ron"), &saved).map_err(err)?;
        self.command("MixerReload")?;
        self.select_echo_group(group)?;
        let reopened = self.echo_panel(200.0);
        text(&reopened, "MixerSaveState", "Saved")?;
        echo_readout(&reopened, "Bypassed", ["123.5", "62.5", "37.5"])?;
        require(self.authored_echo(group) == Some(MixerEchoDef { bypass: true, ..FRACTIONAL }), "reopened data lost the values or bypass")?;
        self.type_echo(WET, "75")?;
        let before_lock = self.authored_echo(group);
        let panel = self.echo_panel(560.0);
        self.press_echo_slider(&panel, rect(&panel, SLIDER)?);
        require(self.runtime_echo(group) != before_lock, "pending slider did not preview before write protection")?;
        let external = self.lock_echo_by_external_edit()?;
        let locked = self.echo_panel(200.0);
        self.check_echo_lock(&locked, true)?;
        text(&locked, "MixerSaveState", "Unsaved changes")?;
        require(self.runtime_echo(group) == before_lock && self.authored_echo(group) == before_lock && self.state.mixer.dirty()
            && fs::read(&path).map_err(err)? == external, "failed save retained the drag preview, cleared dirty or overwrote disk")?;
        self.command("MixerReload")?;
        self.command("MixerConfirmReload")?;
        require(!self.state.mixer.dirty(), "confirmed Reload did not load the valid external mixer")?;
        let newer = saved.replacen("schema_version: 8", "schema_version: 999", 1);
        fs::write(&path, &newer).map_err(err)?;
        self.command("MixerReload")?;
        self.select_echo_group(SFX)?;
        let locked = self.echo_panel(200.0);
        self.check_echo_lock(&locked, false)?;
        require(self.command(SAVE).is_err() && fs::read(&path).map_err(err)? == newer.as_bytes(), "newer schema was writable")?;
        Ok(json!({"v3_bytes_preserved": true, "saved_schema_version": me_project::audio_mixer::AUDIO_MIXER_SCHEMA_VERSION, "saved_ron": "echo-u04.saved.AudioMixer.ron", "external_bytes_preserved": true, "newer_bytes_preserved": true}))
    }

    pub(super) fn echo_play(&mut self) -> Result<Value> {
        let group = self.echo_fixture(false, true)?;
        let path = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let bytes = fs::read(&path).map_err(err)?;
        self.type_echo(DELAY, "123.5")?;
        self.type_echo(WET, "37.5")?;
        self.command("MixerUndo")?;
        let before = self.state.mixer.asset.clone();
        let history = self.state.mixer.history_depths();
        let tree = self.echo_panel(560.0);
        let slider = rect(&tree, SLIDER)?;
        self.press_echo_slider(&tree, slider);
        self.play()?;
        require(self.runtime_echo(group) == self.authored_echo(group), "entering Play accepted a pending slider preview")?;
        let live = self.echo_panel(300.0);
        text(&live, MODE, "Temporary in Play · Reverts on Stop")?;
        text(&live, "MixerSaveState", "Unsaved changes")?;
        for id in [REMOVE, "MixerUndo", "MixerRedo", SAVE] {
            interactive(&live, id, false)?;
            self.command(id)?;
        }
        self.select_echo_group(SFX)?;
        let empty = self.echo_panel(300.0);
        text(&empty, STATE, "No Echo")?;
        interactive(&empty, ADD, false)?;
        self.command(ADD)?;
        self.select_echo_group(group)?;
        for (field, value) in [(DELAY, "444.5"), (FEEDBACK, "55.5"), (WET, "77.5")] { self.type_echo(field, value)?; }
        self.command(BYPASS)?;
        let temporary = MixerEchoDef { delay_ms: 444.5, feedback: 0.555, wet: 0.775, bypass: true };
        require(self.runtime_echo(group) == Some(temporary) && self.state.mixer.asset == before, "Play parameter changes did not stay in the session")?;
        self.snapshot("CombatFocus", 1)?;
        self.step(7)?;
        require(self.runtime_echo(group) == Some(temporary) && self.app.world.non_send::<AudioEngine>().active_mixer_snapshot().1 == "CombatFocus",
            "Play snapshot transition replaced temporary Echo")?;
        let live = self.echo_panel(560.0);
        let slider = rect(&live, SLIDER)?;
        self.press_echo_slider(&live, slider);
        self.state.exit_play_mode(&mut self.app);
        require(self.state.mixer.asset == before && self.runtime_echo(group) == self.authored_echo(group) && self.state.mixer.dirty()
            && self.state.mixer.history_depths() == history && fs::read(&path).map_err(err)? == bytes, "Stop did not restore data, history, dirty state or file")?;
        self.echo_shortcut(KeyCode::KeyY, false)?;
        require(self.authored_echo(group).is_some_and(|echo| echo.wet == 0.375), "Stop lost redo contents")?;
        let external = self.lock_echo_by_external_edit()?;
        self.play()?;
        let locked = self.echo_panel(200.0);
        self.check_echo_lock(&locked, true)?;
        let locked_echo = self.runtime_echo(group);
        for id in [BYPASS, WET, REMOVE, SAVE] {
            require(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), format!("locked command {id} was not routed"))?;
        }
        require(self.runtime_echo(group) == locked_echo && fs::read(&path).map_err(err)? == external, "write protection allowed a temporary or persisted edit")?;
        self.state.exit_play_mode(&mut self.app);
        Ok(json!({"temporary": temporary, "restored_history": history, "write_locked_play": true}))
    }

    pub(super) fn echo_layout(&mut self) -> Result<Value> { self.check_echo_layout(None) }

    pub(super) fn echo_with_frames(&mut self) -> Result<Value> {
        let mut frames = WindowFrames::for_directory(&self.output, "echo-u06-frames")?;
        let mut evidence = self.check_echo_layout(Some(&mut frames))?;
        evidence["window_frames"] = frames.publish(&self.output)?;
        Ok(evidence)
    }

    fn check_echo_layout(&mut self, mut frames: Option<&mut WindowFrames>) -> Result<Value> {
        let group = self.echo_fixture(true, false)?;
        self.rename_echo_group(group, LONG_NAME)?;
        self.echo_panel(200.0);
        self.state.mixer.focus_control("MixerReverbRemove");
        self.key(KeyCode::Tab, false, None)?;
        require(self.echo_focus(ADD), "Tab from Reverb did not enter the Echo empty slot")?;
        self.key(KeyCode::Space, false, None)?;
        require(self.echo_focus(BYPASS), "keyboard Add did not focus Bypass")?;
        self.key(KeyCode::Enter, false, None)?;
        require(self.authored_echo(group).is_some_and(|echo| echo.bypass), "keyboard Bypass did not toggle")?;
        let mut widths = Vec::new();
        for width in [560.0, 300.0, 200.0] {
            let tree = self.echo_panel(width);
            let pane = rect(&tree, "AudioMixerPane")?;
            let section = rect(&tree, SECTION)?;
            let expected = width - 16.0 - if width == 560.0 { 218.0 } else { 0.0 };
            require(pane.width == width && section.width == expected && (section.x + section.width - pane.x - width + 8.0).abs() < 0.01, "Echo did not use the correct layout tier")?;
            require(self.echo_stops() == INSERT, "installed Echo added an extra or missing Tab stop")?;
            text(&tree, "MixerEchoGroup", &format!("Group: {LONG_NAME}"))?;
            echo_readout(&tree, "Bypassed", ["250", "35", "25"])?;
            echo_geometry(&tree, width < 300.0)?;
            if let Some(frames) = frames.as_deref_mut() { frames.save(self, &tree, &format!("mixer-{width:.0}.png"))?; }
            widths.push(json!({"clip_px": pane.width, "echo_px": section.width}));
        }
        self.state.mixer.focus_control(SAVE);
        text(&self.echo_panel(200.0), "MixerSaveHint", "Save Mixer")?;
        self.type_echo(DELAY, "0.9")?;
        let invalid = self.docked("audio_mixer", 200.0, 260.0);
        let pane = rect(&invalid, "AudioMixerPane")?;
        text(&invalid, "MixerEchoDelayError", "Enter a number from 1 to 2000 ms")?;
        verify_text(&invalid, "MixerEchoDelayError")?;
        require(contains(pane, rect(&invalid, "MixerEchoDelayParameter")?), "error or value was clipped when shown")?;
        if let Some(frames) = frames.as_deref_mut() { frames.save(self, &invalid, "mixer-200-invalid.png")?; }
        self.key(KeyCode::Escape, false, None)?;
        self.command(&format!("MixerSolo_{}", group.0))?;
        self.state.mixer_scroll = 0.0;
        self.state.mixer.focus = Some("MixerReverbRemove".into());
        self.state.mixer.reveal_focus = false;
        self.docked("audio_mixer", 200.0, 260.0);
        let order = [BYPASS, DELAY, FEEDBACK, WET, REMOVE, crate::audio_mixer_compressor::ADD, "Btn_MixerAddGroup", "Btn_MixerClearAllSolo"];
        let mut scroll_actions = Vec::new();
        for (reverse, stops) in [(false, order.to_vec()), (true, order.into_iter().rev().skip(1).chain(["MixerReverbRemove"]).collect())] {
            let start = self.state.mixer_scroll;
            for id in stops {
                self.key(KeyCode::Tab, reverse, None)?;
                let tree = self.docked("audio_mixer", 200.0, 260.0);
                let item = rect(&tree, id)?;
                let region = if let Some(region) = crate::audio_mixer_echo::focus_region(id) { rect(&tree, &region)? } else { item };
                require(self.echo_focus(id) && contains(rect(&tree, "AudioMixerPane")?, region)
                    && hover_name(&tree, item.x + item.width * 0.5, item.y + item.height * 0.5) == id, format!("reverse={reverse}: focus did not reveal {id}"))?;
                scroll_actions.push(json!({"reverse": reverse, "focus": id, "scroll_px": self.state.mixer_scroll}));
                if let Some(frames) = frames.as_deref_mut() && matches!((reverse, id), (false, "Btn_MixerClearAllSolo") | (true, DELAY)) {
                    frames.save(self, &tree, if reverse { "mixer-200-reverse.png" } else { "mixer-200-forward.png" })?;
                }
            }
            require(if reverse { self.state.mixer_scroll < start } else { self.state.mixer_scroll > start }, "Tab did not scroll in the requested direction")?;
        }
        self.state.mixer.focus_control(REMOVE);
        self.key(KeyCode::Space, false, None)?;
        require(self.echo_focus(ADD) && self.authored_echo(group).is_none(), "keyboard Remove did not restore Add")?;
        self.key(KeyCode::Enter, false, None)?;
        self.lock_echo_by_external_edit()?;
        let locked = self.echo_panel(200.0);
        self.check_echo_lock(&locked, true)?;
        require(contains(rect(&locked, SECTION)?, rect(&locked, "MixerEchoLockReason")?) && rect(&locked, "MixerEchoGroup")?.height > 17.0, "read-only reason or long group name did not fit")?;
        if let Some(frames) = frames { frames.save(self, &locked, "mixer-200-read-only.png")?; }
        Ok(json!({"widths": widths, "scroll_actions": scroll_actions, "keyboard_activation": ["Add", "Bypass", "Remove"]}))
    }

    fn echo_fixture(&mut self, other_inserts: bool, echo: bool) -> Result<MixerGroupId> {
        let group = self.group("Weapons")?;
        self.select_echo_group(group)?;
        if other_inserts {
            self.command("MixerLowPassAdd")?;
            self.command("MixerReverbAdd")?;
        }
        if echo { self.command(ADD)?; }
        Ok(group)
    }

    fn select_echo_group(&mut self, group: MixerGroupId) -> Result {
        self.state.focus_panel = FocusPanel::AudioMixer;
        self.command(&format!("MixerStripSelect_{}", group.0))
    }

    fn rename_echo_group(&mut self, group: MixerGroupId, name: &str) -> Result {
        self.command(&format!("MixerRename_{}", group.0))?;
        for _ in "Weapons".chars() { self.key(KeyCode::Backspace, false, None)?; }
        self.key(KeyCode::KeyW, false, Some(name))?;
        self.key(KeyCode::Enter, false, None)
    }

    fn type_echo(&mut self, field: &str, value: &str) -> Result {
        self.command(field)?;
        if value.is_empty() { self.key(KeyCode::Backspace, false, None)?; }
        else { self.key(KeyCode::Digit1, false, Some(value))?; }
        self.key(KeyCode::Enter, false, None)
    }

    fn type_fractional_echo(&mut self) -> Result {
        for (field, value) in FIELDS.into_iter().zip([" 123.5 ", "62.5", "37.5"]) { self.type_echo(field, value)?; }
        Ok(())
    }

    fn echo_panel(&mut self, width: f32) -> UiTree {
        self.state.mixer_scroll = 0.0;
        self.docked("audio_mixer", width, 1600.0)
    }

    fn echo_focus(&self, id: &str) -> bool { self.state.mixer.focus.as_deref() == Some(id) }
    fn authored_echo(&self, group: MixerGroupId) -> Option<MixerEchoDef> { self.state.mixer.group(group)?.echo }
    fn runtime_echo(&self, group: MixerGroupId) -> Option<MixerEchoDef> { self.app.world.non_send::<AudioEngine>().mixer_group_echo(group) }
    fn echo_stops(&self) -> Vec<String> { self.state.mixer.focus_order.borrow().iter().filter(|id| id.starts_with("MixerEcho")).cloned().collect() }

    fn echo_shortcut(&mut self, code: KeyCode, shift: bool) -> Result {
        require(input::key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, true, shift, &mut self.state, &mut self.app),
            format!("Mixer shortcut {code:?} was not routed"))
    }

    fn press_echo_slider(&mut self, tree: &UiTree, slider: UiRect) -> EditorInputController {
        let mut controller = EditorInputController::default();
        controller.cursor_px = [slider.x + 2.0, slider.y + slider.height * 0.5];
        controller.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, &mut self.state, &mut self.app, None);
        controller
    }

    fn lock_echo_by_external_edit(&mut self) -> Result<Vec<u8>> {
        let mut external = AudioMixerAsset::from_ron(&fs::read_to_string(self.root.join(PROJECT_AUDIO_MIXER_REL_PATH)).map_err(err)?).map_err(err)?;
        external.groups.iter_mut().find(|item| item.id == MUSIC).ok_or("missing Music")?.volume = 0.41;
        external.save(&self.root).map_err(err)?;
        let bytes = fs::read(self.root.join(PROJECT_AUDIO_MIXER_REL_PATH)).map_err(err)?;
        let error = self.command(SAVE).err().ok_or("external edit was overwritten")?;
        require(error.contains("changed on disk") && !self.state.mixer.writable(), "external edit did not protect the selected Echo")?;
        Ok(bytes)
    }

    fn check_echo_lock(&self, tree: &UiTree, installed: bool) -> Result {
        text(tree, MODE, "Read-only")?;
        let reason = self.state.mixer.blocked().ok_or("write lock reason is missing")?;
        require(labels(tree, "MixerEchoLockReason").split_whitespace().collect::<String>() == reason.split_whitespace().collect::<String>(), "the Echo card lost the lock reason")?;
        verify_text(tree, "MixerEchoLockReason")?;
        require(self.echo_stops().is_empty(), "read-only Echo still has Tab stops")?;
        for id in if installed { &INSERT[..] } else { &[ADD][..] } { interactive(tree, id, false)?; }
        if installed { for field in ["Delay", "Feedback", "Wet"] { interactive(tree, &format!("MixerEchoSlider{field}"), false)?; } }
        interactive(tree, SAVE, false)
    }
}

fn echo_readout(tree: &UiTree, status: &str, values: [&str; 3]) -> Result {
    text(tree, STATE, status)?;
    for ((field, value), unit) in FIELDS.into_iter().zip(values).zip(["ms", "%", "%"]) {
        text(tree, field, value)?;
        verify_text(tree, field)?;
        text(tree, &format!("{field}Unit"), unit)?;
    }
    Ok(())
}

fn echo_geometry(tree: &UiTree, narrow: bool) -> Result {
    let section = rect(tree, SECTION)?;
    for (field, slider) in FIELDS.into_iter().zip([SLIDER, "MixerEchoSliderFeedback", "MixerEchoSliderWet"]) {
        let value = rect(tree, field)?;
        let label = rect(tree, &format!("{field}LabelBox"))?;
        let unit = rect(tree, &format!("{field}UnitBox"))?;
        let slider = rect(tree, slider)?;
        require([label, slider, value, unit].into_iter().all(|item| contains(section, item)) &&
            label.x + label.width <= value.x && value.x + value.width <= unit.x && value.height == 24.0 && slider.height == 24.0,
            format!("{field} label, value or unit exceeds its row or card"))?;
        require(if narrow { bottom(value) <= slider.y && slider.width == section.width } else { label.x + label.width <= slider.x && slider.x + slider.width <= value.x },
            format!("{field} slider overlaps controls or uses the wrong tier"))?;
    }
    Ok(())
}

fn bottom(rect: UiRect) -> f32 { rect.y + rect.height }
fn contains(outer: UiRect, inner: UiRect) -> bool {
    inner.x >= outer.x - 0.01 && inner.x + inner.width <= outer.x + outer.width + 0.01 && inner.y >= outer.y - 0.01 && bottom(inner) <= bottom(outer) + 0.01
}

fn text(tree: &UiTree, id: &str, value: &str) -> Result {
    let actual = labels(tree, id);
    require(actual == value, format!("{id} expected {value:?}, got {actual:?}"))
}

fn interactive(tree: &UiTree, id: &str, enabled: bool) -> Result {
    require(is_button(find(tree, id)?) == enabled, format!("{id} interaction must be {enabled}"))
}
