//! Production Mixer authoring replay for CMP-U01–06.

use super::{Editor, MASTER, MUSIC, Result, SFX, err, input, require, ui::{find, is_button, labels, rect}, window_frames::WindowFrames};
use crate::{audio_mixer_compressor as compressor, keyboard::EditorKeyInput, state::ActiveModal};
use me_audio::AudioEngine;
use me_project::audio_mixer::{MixerCompressorDef, MixerEchoDef, MixerGroupId, MixerLowPassDef, MixerReverbDef, PROJECT_AUDIO_MIXER_REL_PATH};
use me_ui::{UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::KeyCode;

const ADD: &str = "MixerCompressorAdd";
const BYPASS: &str = "MixerCompressorBypass";
const REMOVE: &str = "MixerCompressorRemove";
const FIELDS: [&str; 4] = ["MixerCompressorThreshold", "MixerCompressorRatio", "MixerCompressorAttack", "MixerCompressorRelease"];
const SLIDERS: [&str; 4] = ["MixerCompressorSliderThreshold", "MixerCompressorSliderRatio", "MixerCompressorSliderAttack", "MixerCompressorSliderRelease"];
const SAVE: &str = "Btn_SaveAudioMixer";
const LONG_NAME: &str = "Weapons and environmental effects with a long name";
const LONG_THRESHOLD: &str = "-0.000000000000000000000000000000000001";
const AUTHORED: MixerCompressorDef = MixerCompressorDef { threshold_db: -18.25, ratio: 2.75, attack_ms: 10.25, release_ms: 123.5, bypass: true };
const LEGACY_ECHO: MixerEchoDef = MixerEchoDef { delay_ms: 123.5, feedback: 0.625, wet: 0.375, bypass: true };

impl Editor {
    pub(super) fn compressor_authoring(&mut self) -> Result<Value> { self.check_compressor(None) }

    pub(super) fn compressor_with_frames(&mut self) -> Result<Value> {
        let mut frames = WindowFrames::for_directory(&self.output, "cmp-u-frames")?;
        let mut evidence = self.check_compressor(Some(&mut frames))?;
        evidence["window_frames"] = frames.publish(&self.output)?;
        Ok(evidence)
    }

    fn check_compressor(&mut self, mut frames: Option<&mut WindowFrames>) -> Result<Value> {
        let path = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let group = self.group("Weapons")?;
        let scene_dirty = self.state.scene_dirty;
        fs::remove_file(&path).map_err(err)?;
        self.command("MixerReload")?;
        self.select_compressor_group(SFX)?;
        let empty = self.docked("audio_mixer", 300.0, 1200.0);
        expect(&empty, "MixerSaveState", "Built-in defaults · No mixer file")?;
        self.check_compressor_read_only_activity(&path, None)?;

        // Stage an earlier archive with both existing inserts and original group IDs.
        let mut fixture = me_project::audio_mixer::AudioMixerAsset::from_ron(include_str!("../../../assets/audio-mixer-snapshots/ProjectSettings/AudioMixer.ron")).map_err(err)?;
        let row = fixture.groups.iter_mut().find(|row| row.id == group).ok_or("missing Weapons fixture group")?;
        row.low_pass = Some(MixerLowPassDef::default());
        row.reverb = Some(MixerReverbDef::default());
        let v3 = ron::to_string(&fixture).map_err(err)?.replacen("schema_version:8,", "schema_version:3,", 1);
        fs::write(&path, &v3).map_err(err)?;
        self.command("MixerReload")?;
        self.select_compressor_group(group)?;
        self.check_compressor_read_only_activity(&path, Some(v3.as_bytes()))?;
        fixture.groups.iter_mut().find(|row| row.id == group).ok_or("missing Weapons fixture group")?.echo = Some(LEGACY_ECHO);
        let v4 = ron::to_string(&fixture).map_err(err)?.replacen("schema_version:8,", "schema_version:4,", 1);
        fs::write(&path, &v4).map_err(err)?;
        self.command("MixerReload")?;
        self.select_compressor_group(group)?;
        self.check_compressor_read_only_activity(&path, Some(v4.as_bytes()))?;
        self.select_compressor_group(group)?;
        let empty = self.docked("audio_mixer", 560.0, 1600.0);
        expect(&empty, "MixerCompressorState", "No Compressor")?;
        self.click(&empty, ADD, "::lbl")?;
        let default = MixerCompressorDef::default();
        require(self.authored_compressor(group) == Some(default) && self.focused_compressor(BYPASS), "Add defaults or focus differ")?;
        self.command(ADD)?;
        require(self.state.mixer.history_depths() == [1, 0], "repeat Add added history")?;
        self.command("MixerUndo")?;
        require(self.authored_compressor(group).is_none() && !self.state.mixer.dirty(), "Undo Add did not clear the dirty flag")?;
        self.command("MixerRedo")?;
        require(self.authored_compressor(group) == Some(default), "Redo Add lost the default")?;
        self.select_compressor_group(SFX)?;
        require(self.authored_compressor(SFX).is_none(), "a sibling acquired the insert")?;
        self.select_compressor_group(MASTER)?;
        self.command(ADD)?;
        let master = self.docked("audio_mixer", 200.0, 1400.0);
        expect(&master, "MixerCompressorState", "Compressor unavailable on Master")?;
        require(find(&master, ADD).is_err(), "Master has an author control")?;
        self.select_compressor_group(group)?;
        self.command(&format!("MixerRename_{}", group.0))?;
        self.state.mixer.draft.as_mut().ok_or("missing rename draft")?.1 = LONG_NAME.into();
        self.command("MixerCommitDraft")?;
        self.command(&format!("Btn_MixerRouteOut_{}", group.0))?;
        self.command(&format!("MixerParent_{}", MUSIC.0))?;
        let snapshot = self.state.mixer.asset.snapshots.last().ok_or("missing snapshot")?.id;
        self.command(&format!("MixerSelectSnap_{}", snapshot.0))?;
        require(self.authored_compressor(group) == Some(default) && self.state.mixer.group(group).and_then(|row| row.output) == Some(MUSIC), "identity or shared snapshot scope changed")?;

        self.check_compressor_numbers(group)?;
        self.command(BYPASS)?;
        let bypassed = self.docked("audio_mixer", 560.0, 1600.0);
        expect(&bypassed, "MixerCompressorState", "Bypassed")?;
        expect(&bypassed, BYPASS, "[x] Bypass")?;
        require(self.authored_compressor(group) == Some(AUTHORED), "bypass changed a parameter")?;
        self.command(REMOVE)?;
        require(self.authored_compressor(group).is_none() && self.focused_compressor(ADD), "Remove did not clear and refocus")?;
        self.command("MixerUndo")?;
        require(self.authored_compressor(group) == Some(AUTHORED), "Undo Remove lost the complete configuration")?;
        self.command("MixerRedo")?;
        require(self.authored_compressor(group).is_none(), "Redo Remove failed")?;
        self.command(ADD)?;
        require(self.authored_compressor(group) == Some(default), "manual re-add retained removed parameters")?;
        self.command("MixerUndo")?;
        self.command("MixerUndo")?;
        require(self.authored_compressor(group) == Some(AUTHORED), "Undo history did not restore the original insert")?;

        self.command(SAVE)?;
        let saved = fs::read(&path).map_err(err)?;
        require(std::str::from_utf8(&saved).map_err(err)?.contains("schema_version: 8"), "save did not write schema 8")?;
        self.command("MixerReload")?;
        self.select_compressor_group(group)?;
        let reopened = self.state.mixer.group(group).ok_or("missing reopened group")?;
        require(reopened.compressor == Some(AUTHORED) && reopened.echo == Some(LEGACY_ECHO) && reopened.low_pass.is_some() && reopened.reverb.is_some() && !self.state.mixer.dirty(), "reopen lost insert fields or saved baseline")?;

        self.type_compressor(FIELDS[0], "-25")?;
        self.type_compressor(FIELDS[1], "8")?;
        self.command("MixerUndo")?;
        let before = self.state.mixer.asset.clone();
        let history = self.state.mixer.history_depths();
        self.compressor_slider(0, 0.0)?;
        self.play()?;
        require(self.state.mixer.asset == before && self.state.mixer.history_depths() == history, "entering Play committed a pending drag")?;
        self.select_compressor_group(SFX)?;
        self.command(ADD)?;
        require(self.runtime_compressor(SFX).is_none(), "Play added an insert")?;
        self.select_compressor_group(group)?;
        let live = self.docked("audio_mixer", 300.0, 1600.0);
        expect(&live, "MixerCompressorMode", "Temporary in Play · Reverts on Stop")?;
        for id in [REMOVE, SAVE, "MixerUndo", "MixerRedo"] {
            require(!is_button(find(&live, id)?), format!("{id} was enabled in Play"))?;
            self.command(id)?;
        }
        for (field, number) in FIELDS.into_iter().zip(["-30", "6", "30", "500"]) { self.type_compressor(field, number)?; }
        self.command(BYPASS)?;
        require(self.runtime_compressor(group) == Some(MixerCompressorDef { threshold_db: -30.0, ratio: 6.0, attack_ms: 30.0, release_ms: 500.0, bypass: false })
            && self.state.mixer.asset == before, "Play edits did not remain in the session")?;
        let live = self.docked("audio_mixer", 300.0, 1600.0);
        save_frame(self, &mut frames, &live, "play.png")?;
        self.state.exit_play_mode(&mut self.app);
        require(self.state.mixer.asset == before && self.state.mixer.history_depths() == history && self.state.mixer.dirty()
            && self.runtime_compressor(group) == self.authored_compressor(group), "Stop failed to restore author data and audio")?;
        self.command("MixerUndo")?;
        require(!self.state.mixer.dirty() && fs::read(&path).map_err(err)? == saved && self.state.scene_dirty == scene_dirty, "Undo to saved baseline or disk preservation failed")?;

        let layouts = self.check_compressor_layouts(group, &mut frames)?;
        let long_threshold = self.check_long_threshold_archive(group)?;
        self.type_compressor(FIELDS[0], "-16")?;
        let future = std::str::from_utf8(&saved).map_err(err)?.replacen("schema_version: 8", "schema_version: 999", 1);
        fs::write(&path, &future).map_err(err)?;
        require(self.command(SAVE).is_err() && self.state.mixer.dirty() && fs::read(&path).map_err(err)? == future.as_bytes(), "external archive was overwritten")?;
        self.command("MixerReload")?;
        require(self.command("MixerConfirmReload").is_err() && self.state.mixer.dirty(), "failed Reload lost the dirty mixer")?;
        fs::write(&path, &saved).map_err(err)?;
        self.command("MixerReload")?;
        self.command("MixerConfirmReload")?;
        fs::write(&path, &future).map_err(err)?;
        self.command("MixerReload")?;
        self.select_compressor_group(SFX)?;
        let locked = self.docked("audio_mixer", 200.0, 1400.0);
        expect(&locked, "MixerCompressorMode", "Read-only")?;
        require(!is_button(find(&locked, ADD)?) && !self.state.mixer.focus_order.borrow().iter().any(|id| id.starts_with("MixerCompressor")), "write lock allowed compressor focus")?;
        save_frame(self, &mut frames, &locked, "read-only.png")?;
        self.play()?;
        self.command(ADD)?;
        require(self.runtime_compressor(SFX).is_none() && fs::read(&path).map_err(err)? == future.as_bytes(), "write lock allowed a Play edit")?;
        self.state.exit_play_mode(&mut self.app);
        Ok(json!({"cases": ["CMP-U01", "CMP-U02", "CMP-U03", "CMP-U04", "CMP-U05", "CMP-U06"],
            "legacy_versions_preserved": [3, 4], "saved_schema_version": me_project::audio_mixer::AUDIO_MIXER_SCHEMA_VERSION, "saved_echo": LEGACY_ECHO, "saved_compressor": AUTHORED,
            "play_restored_history": history, "layouts": layouts, "long_threshold": long_threshold}))
    }

    fn check_compressor_read_only_activity(&mut self, path: &Path, source: Option<&[u8]>) -> Result {
        self.command("MixerAuditionPlayBtn")?;
        self.command("MixerAuditionStopBtn")?;
        self.play()?;
        self.state.exit_play_mode(&mut self.app);
        require(match source { Some(bytes) => fs::read(path).map_err(err)? == bytes, None => !path.exists() }, "read-only activity changed the source archive")
    }

    fn check_compressor_numbers(&mut self, group: MixerGroupId) -> Result {
        let cases = [
            ("-80", "0", "-80.1", "0.1", "-18.25"), ("1", "20", "0.9", "20.1", "2.75"),
            ("0.1", "200", "0", "200.1", "10.25"), ("1", "2000", "0.9", "2000.1", "123.5"),
        ];
        for (i, (min, max, below, above, value)) in cases.into_iter().enumerate() {
            let field = FIELDS[i];
            for (fraction, limit) in [(0.0, min), (1.0, max)] {
                self.compressor_slider(i, fraction)?;
                require(self.state.mixer.finish_drag(false, &mut self.app, false), "slider did not finish")?;
                let tree = self.docked("audio_mixer", 300.0, 1500.0);
                expect(&tree, field, limit)?;
                let history = self.state.mixer.history_depths();
                self.type_compressor(field, limit)?;
                self.key(if fraction == 0.0 { KeyCode::ArrowLeft } else { KeyCode::ArrowRight }, false, None)?;
                require(self.state.mixer.history_depths() == history, "limit or same value created a transaction")?;
            }
            let old = self.authored_compressor(group);
            for invalid in [below, above, "", "text", "NaN", "inf"] {
                let history = self.state.mixer.history_depths();
                let dirty = self.state.mixer.dirty();
                self.type_compressor(field, invalid)?;
                let tree = self.docked("audio_mixer", 200.0, 1200.0);
                require(find(&tree, &format!("{field}Error")).is_ok() && self.focused_compressor(field) && self.state.mixer.compressor_input.editing(), "invalid edit lost draft, error or focus")?;
                self.compressor_shortcut(KeyCode::KeyZ, false)?;
                require(self.authored_compressor(group) == old && self.runtime_compressor(group) == old && self.state.mixer.history_depths() == history
                    && self.state.mixer.dirty() == dirty, "invalid edit or undo shortcut changed accepted state")?;
                self.key(KeyCode::Escape, false, None)?;
            }
            self.type_compressor(field, &format!(" {value} "))?;
            let history = self.state.mixer.history_depths();
            self.key(KeyCode::ArrowRight, false, None)?;
            require(self.state.mixer.history_depths()[0] == history[0] + 1, "arrow did not record one edit")?;
            let stepped = self.docked("audio_mixer", 300.0, 1500.0);
            expect(&stepped, field, ["-18.15", "2.85", "10.35", "124.5"][i])?;
            self.compressor_shortcut(KeyCode::KeyZ, false)?;
            self.type_compressor(field, value)?;
        }
        self.type_compressor(FIELDS[0], "-18.259x")?;
        self.key(KeyCode::Backspace, false, None)?;
        self.key(KeyCode::Enter, false, None)?;
        require(!self.state.mixer.compressor_input.editing() && self.authored_compressor(group).is_some_and(|value| value.threshold_db == -18.259), "valid retry did not commit")?;
        self.type_compressor(FIELDS[0], "-18.25")?;
        self.type_compressor(FIELDS[0], "-100")?;
        self.key(KeyCode::Tab, false, None)?;
        require(!self.state.mixer.compressor_input.editing(), "Tab did not discard the draft")?;
        self.type_compressor(FIELDS[0], "-100")?;
        self.select_compressor_group(SFX)?;
        require(!self.state.mixer.compressor_input.editing(), "group change did not discard the draft")?;
        self.select_compressor_group(group)?;
        let history = self.state.mixer.history_depths();
        self.compressor_slider(0, 0.21)?;
        compressor::set_slider(SLIDERS[0], 0.314, &mut self.state, &mut self.app);
        require(self.state.mixer.finish_drag(false, &mut self.app, false) && self.state.mixer.history_depths()[0] == history[0] + 1, "drag did not create one history entry")?;
        require(self.authored_compressor(group).is_some_and(|value| value.threshold_db == -54.9), "slider did not snap to the expected tick")?;
        self.command("MixerUndo")?;
        for swap_group in [false, true] {
            self.compressor_slider(0, 0.0)?;
            if swap_group { self.select_compressor_group(SFX)?; } else { self.key(KeyCode::Escape, false, None)?; }
            require(self.authored_compressor(group) == Some(MixerCompressorDef { bypass: false, ..AUTHORED })
                && self.authored_compressor(group) == self.runtime_compressor(group) && self.state.mixer.history_depths()[0] == history[0], "cancelled slider changed author or audio state")?;
            self.select_compressor_group(group)?;
        }
        Ok(())
    }

    fn check_compressor_layouts(&mut self, group: MixerGroupId, frames: &mut Option<&mut WindowFrames>) -> Result<Value> {
        self.command(&format!("MixerSolo_{}", group.0))?;
        let order = [BYPASS, FIELDS[0], FIELDS[1], FIELDS[2], FIELDS[3], REMOVE, "Btn_MixerAddGroup", "Btn_MixerClearAllSolo"];
        let mut layouts = Vec::new();
        for settings in [false, true] {
            if settings { self.state.active_modal = ActiveModal::ProjectSettings; self.command("SettingsCat_AudioMixer")?; }
            for width in [560.0, 300.0, 200.0] {
                self.state.mixer_scroll = 0.0;
                self.state.mixer.reveal_focus = false;
                let tree = self.compressor_view(settings, width);
                expect(&tree, "MixerCompressorGroup", LONG_NAME)?;
                let pane = rect(&tree, "AudioMixerPane")?;
                let section = rect(&tree, "MixerCompressorSection")?;
                require(pane.width == width && section.width == if width >= 560.0 { 326.0 } else { width - 16.0 }, "unexpected compressor clipping width")?;
                let echo = rect(&tree, "MixerEchoSection")?;
                require(section.y >= echo.y + echo.height - 0.01, "compressor precedes the end of the echo section")?;
                for ((field, slider), unit) in FIELDS.into_iter().zip(SLIDERS).zip(["dBFS", ":1", "ms", "ms"]) {
                    let unit_id = format!("{field}Unit");
                    expect(&tree, &unit_id, unit)?;
                    let (field_box, bar, unit_box) = (rect(&tree, field)?, rect(&tree, slider)?, rect(&tree, &unit_id)?);
                    for item in [field_box, bar, unit_box] {
                        require(item.x >= pane.x + 7.9 && item.x + item.width <= pane.x + pane.width - 7.9, format!("{field} overflows the {width}px pane"))?;
                    }
                    require(field_box.x + field_box.width <= unit_box.x + 0.01 && if width == 200.0 { field_box.y + field_box.height <= bar.y + 0.01 }
                        else { bar.x + bar.width <= field_box.x + 0.01 }, format!("{field} overlaps another control"))?;
                }
                let stops = self.state.mixer.focus_order.borrow();
                let pos = stops.iter().position(|id| id == BYPASS).ok_or("no compressor tab entry")?;
                require(pos > 0 && stops[pos - 1] == "MixerEchoRemove" && stops.get(pos..pos + order.len()).is_some_and(|stops| stops == order), "compressor tab order differs")?;
                let prior = stops[pos - 1].clone();
                drop(stops);
                let entry = if settings { "settings" } else { "mixer" };
                if width == 200.0 {
                    self.state.mixer.focus_control(&prior);
                    for (shift, targets) in [(false, order.to_vec()), (true, order.iter().rev().skip(1).copied().chain([prior.as_str()]).collect())] {
                        for target in targets {
                            self.key(KeyCode::Tab, shift, None)?;
                            let clipped = self.compressor_view(settings, width);
                            let (viewport, field) = (rect(&clipped, "AudioMixerPane")?, rect(&clipped, target)?);
                            require(self.focused_compressor(target) && field.y >= viewport.y - 0.01
                                && field.y + field.height <= viewport.y + viewport.height + 0.01, format!("{entry}: Tab did not reveal {target}"))?;
                        }
                    }
                    self.type_compressor(FIELDS[0], "-80.1")?;
                    let invalid = self.compressor_view(settings, width);
                    expect(&invalid, "MixerCompressorThresholdError", "Enter a number from -80 to 0 dBFS")?;
                    let pane = rect(&invalid, "AudioMixerPane")?;
                    let error = rect(&invalid, "MixerCompressorThresholdError")?;
                    require(error.y + error.height <= pane.y + pane.height + 0.01, "invalid state did not reveal the wrapped error")?;
                    save_frame(self, frames, &invalid, &format!("{entry}-200-error.png"))?;
                    self.key(KeyCode::Escape, false, None)?;
                    self.check_long_threshold_view(group, settings, entry, frames)?;
                    let original = self.authored_compressor(group);
                    self.state.mixer.focus_control(BYPASS);
                    self.key(KeyCode::Space, false, None)?;
                    require(self.authored_compressor(group).is_some_and(|value| !value.bypass), "keyboard did not toggle bypass")?;
                    self.compressor_shortcut(KeyCode::KeyZ, false)?;
                    self.state.mixer.focus_control(REMOVE);
                    self.key(KeyCode::Enter, false, None)?;
                    require(self.authored_compressor(group).is_none() && self.focused_compressor(ADD), "keyboard remove did not expose Add")?;
                    self.key(KeyCode::Space, false, None)?;
                    require(self.authored_compressor(group) == Some(MixerCompressorDef::default()) && self.focused_compressor(BYPASS), "keyboard Add did not focus Bypass")?;
                    self.compressor_shortcut(KeyCode::KeyZ, false)?;
                    self.compressor_shortcut(KeyCode::KeyY, false)?;
                    require(self.authored_compressor(group) == Some(MixerCompressorDef::default()), "keyboard redo did not restore Add")?;
                    self.compressor_shortcut(KeyCode::KeyZ, false)?;
                    self.compressor_shortcut(KeyCode::KeyZ, false)?;
                    require(self.authored_compressor(group) == original, "keyboard undo did not restore the original values")?;
                }
                self.state.mixer.focus_control(BYPASS);
                let focused = self.compressor_view(settings, width);
                save_frame(self, frames, &focused, &format!("compressor-{entry}-{width:.0}.png"))?;
                layouts.push(json!({"entry": entry, "width": pane.width, "content_width": section.width, "previous_tab_stop": prior, "tab_order": order}));
            }
        }
        self.state.active_modal = ActiveModal::None;
        self.state.mixer_scroll = 0.0;
        self.command(&format!("MixerSolo_{}", group.0))?;
        Ok(json!(layouts))
    }

    fn check_long_threshold_view(&mut self, group: MixerGroupId, settings: bool, entry: &str, frames: &mut Option<&mut WindowFrames>) -> Result {
        let field = FIELDS[0];
        let before = self.authored_compressor(group);
        let history = self.state.mixer.history_depths();
        let dirty = self.state.mixer.dirty();
        self.state.mixer.focus_control(field);
        // Deliver the decimal one key at a time and inspect the viewport at each cursor position.
        for ch in LONG_THRESHOLD.chars() {
            let mut text = [0; 4];
            self.key(KeyCode::Digit0, false, Some(ch.encode_utf8(&mut text)))?;
        }
        for (key, expected) in [(None, "1▏"), (Some(KeyCode::ArrowLeft), "▏1"), (Some(KeyCode::Home), "▏-0"),
            (Some(KeyCode::ArrowRight), "-▏0"), (Some(KeyCode::End), "1▏")] {
            if let Some(key) = key { self.key(key, false, None)?; }
            let tree = self.compressor_view(settings, 200.0);
            verify_threshold_caret(&tree, settings, expected)?;
            expect(&tree, "MixerCompressorThresholdUnit", "dBFS")?;
        }
        self.key(KeyCode::Escape, false, None)?;
        self.key(KeyCode::Enter, false, None)?;
        self.paste_compressor(LONG_THRESHOLD)?;
        let pasted = self.compressor_view(settings, 200.0);
        verify_threshold_caret(&pasted, settings, "1▏")?;
        save_frame(self, frames, &pasted, &format!("{entry}-200-long-threshold.png"))?;
        self.paste_compressor("é")?;
        self.key(KeyCode::ArrowLeft, false, None)?;
        self.key(KeyCode::Enter, false, None)?;
        let invalid = self.compressor_view(settings, 200.0);
        verify_threshold_caret(&invalid, settings, "1▏é")?;
        expect(&invalid, "MixerCompressorThresholdError", "Enter a number from -80 to 0 dBFS")?;
        require(self.focused_compressor(field) && self.authored_compressor(group) == before && self.runtime_compressor(group) == before
            && self.state.mixer.history_depths() == history && self.state.mixer.dirty() == dirty, "invalid long draft changed the active compressor or author history")?;
        self.key(KeyCode::Escape, false, None)
    }

    fn check_long_threshold_archive(&mut self, group: MixerGroupId) -> Result<Value> {
        let field = FIELDS[0];
        let threshold = LONG_THRESHOLD.parse::<f32>().map_err(err)?;
        require(LONG_THRESHOLD.len() > 32 && threshold != 0.0, "long Threshold fixture is not a nonzero decimal")?;
        let expected = Some(MixerCompressorDef { threshold_db: threshold, ..AUTHORED });
        self.state.mixer.focus_control(field);
        self.key(KeyCode::Minus, false, Some(LONG_THRESHOLD))?;
        self.key(KeyCode::Enter, false, None)?;
        require(self.authored_compressor(group) == expected && self.runtime_compressor(group) == expected, "long initial text changed the Threshold")?;
        self.command("MixerUndo")?;
        require(self.authored_compressor(group) == Some(AUTHORED), "undo did not restore the previous Threshold")?;
        self.state.mixer.focus_control(field);
        self.paste_compressor(LONG_THRESHOLD)?;
        self.key(KeyCode::Enter, false, None)?;
        require(self.authored_compressor(group) == expected, "pasting into a focused number changed the Threshold")?;
        self.type_compressor(field, "-16")?;
        self.command("MixerUndo")?;
        require(self.authored_compressor(group) == expected && self.runtime_compressor(group) == expected, "undo lost precision in the long Threshold")?;
        self.command(SAVE)?;
        self.command("MixerReload")?;
        self.select_compressor_group(group)?;
        require(self.authored_compressor(group) == expected && !self.state.mixer.dirty(), "reopen lost the long Threshold or saved baseline")?;
        Ok(json!({"characters": LONG_THRESHOLD.len(), "threshold_db": threshold, "undo_and_reopen": true, "caret_width_px": 200, "entries": ["mixer", "settings"]}))
    }

    fn paste_compressor(&mut self, value: &str) -> Result {
        let input = EditorKeyInput { code: Some(KeyCode::KeyV), pressed: true, repeat: false, text: None };
        require(input::key_with_clipboard(input, true, false, &mut self.state, &mut self.app, || Some(value.into())), "compressor paste shortcut was not routed")
    }

    fn compressor_view(&mut self, settings: bool, width: f32) -> UiTree {
        if !settings { return self.docked("audio_mixer", width, 475.0); }
        let theme = crate::theme_ext::build_ide_theme();
        crate::workspace::layout_inspector_focus(&mut self.app, &mut self.state, |app, state| {
            crate::workspace::build_editor_ui_tree(&theme, app, state, width + 243.0, 700.0)
        })
    }

    fn select_compressor_group(&mut self, group: MixerGroupId) -> Result {
        self.command(&format!("MixerStripSelect_{}", group.0))
    }

    fn type_compressor(&mut self, field: &str, value: &str) -> Result {
        self.command(field)?;
        if value.is_empty() { self.key(KeyCode::Backspace, false, None)?; }
        else { self.key(KeyCode::Digit1, false, Some(value))?; }
        self.key(KeyCode::Enter, false, None)
    }

    fn compressor_shortcut(&mut self, code: KeyCode, shift: bool) -> Result {
        let input = EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None };
        require(input::key(input, true, shift, &mut self.state, &mut self.app), "Mixer shortcut was not routed")
    }

    fn compressor_slider(&mut self, field: usize, fraction: f32) -> Result {
        require(compressor::start_drag(SLIDERS[field], &mut self.state, &self.app), "slider did not capture")?;
        require(input::set_slider(SLIDERS[field], fraction, &mut self.state, &mut self.app), "slider preview was not routed")
    }

    fn focused_compressor(&self, id: &str) -> bool { self.state.mixer.focus.as_deref() == Some(id) }
    fn authored_compressor(&self, group: MixerGroupId) -> Option<MixerCompressorDef> { self.state.mixer.group(group)?.compressor }
    fn runtime_compressor(&self, group: MixerGroupId) -> Option<MixerCompressorDef> { self.app.world.non_send::<AudioEngine>().mixer_group_compressor(group) }
}

fn verify_threshold_caret(tree: &UiTree, settings: bool, expected: &str) -> Result {
    let label_id = format!("{}::lbl", FIELDS[0]);
    // Project Settings can coexist with a docked Mixer that uses the same control IDs.
    let ancestors = |node: &me_ui::UiNode| std::iter::successors(node.parent.and_then(|id| tree.get(id)), move |parent| parent.parent.and_then(|id| tree.get(id)));
    let mut labels = tree.iter().filter(|(_, node)| node.name == label_id
        && ancestors(node).any(|parent| parent.name == "SettingsPane") == settings);
    let (_, label) = labels.next().ok_or("missing active Threshold label")?;
    require(labels.next().is_none(), "multiple Threshold labels in the active entry")?;
    let WidgetKind::Label { text, font_size } = &label.kind else { return Err("Threshold value is not a text label".into()); };
    let rect = label.computed_rect;
    let [left, _, right, _] = label.style.padding_sides();
    let width = rect.width - left - right;
    let text_width = crate::kit::measure(text, *font_size, label.style.font);
    require(text.contains(expected) && !label.style.ellipsis, format!("active Threshold expected caret segment {expected:?}, got {text:?}"))?;
    require(rect.height > 0.0 && text_width > 0.0 && text_width <= width + 0.01,
        format!("active Threshold clips label {text:?} at {width} px"))?;
    let text_x = rect.x + left;
    for parent in ancestors(label).filter(|parent| parent.style.clip_children) {
        let clip = parent.computed_rect;
        require(text_x >= clip.x - 0.01 && text_x + text_width <= clip.x + clip.width + 0.01
            && rect.y >= clip.y - 0.01 && rect.y + rect.height <= clip.y + clip.height + 0.01,
            format!("active Threshold label is clipped by {}", parent.name))?;
    }
    Ok(())
}

fn expect(tree: &UiTree, id: &str, value: &str) -> Result {
    let text = labels(tree, id);
    require(text.contains(value), format!("{id}: expected {value:?}, got {text:?}"))
}

fn save_frame(editor: &Editor, frames: &mut Option<&mut WindowFrames>, tree: &UiTree, name: &str) -> Result {
    if let Some(frames) = frames.as_deref_mut() { frames.save(editor, tree, name)?; }
    Ok(())
}
