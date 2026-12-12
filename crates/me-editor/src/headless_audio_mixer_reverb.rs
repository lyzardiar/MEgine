//! RV-07 authoring replay through the production Mixer controls.

use super::{Editor, MASTER, Result, SFX, err, require, ui::{find, is_button, labels, rect}, window_frames::WindowFrames};
use crate::{audio_mixer_reverb as reverb, state::FocusPanel};
use me_audio::AudioEngine;
use me_project::audio_mixer::{MixerGroupId, MixerReverbDef, PROJECT_AUDIO_MIXER_REL_PATH};
use me_ui::UiTree;
use serde_json::{Value, json};
use std::fs;
use winit::keyboard::KeyCode;

const ADD: &str = "MixerReverbAdd";
const BYPASS: &str = "MixerReverbBypass";
const WET: &str = "MixerReverbWet";
const DECAY: &str = "MixerReverbDecay";
const REMOVE: &str = "MixerReverbRemove";

impl Editor {
    pub(super) fn reverb_authoring(&mut self) -> Result<Value> { self.check_reverb(None) }

    pub(super) fn reverb_with_frames(&mut self) -> Result<Value> {
        let mut frames = WindowFrames::for_directory(&self.output, "rv-07-frames")?;
        let mut evidence = self.check_reverb(Some(&mut frames))?;
        evidence["window_frames"] = frames.publish(&self.output)?;
        Ok(evidence)
    }

    fn check_reverb(&mut self, mut frames: Option<&mut WindowFrames>) -> Result<Value> {
        let child = self.group("Weapons")?;
        let scene_dirty = self.state.scene_dirty;
        self.select_reverb_group(SFX)?;
        let empty = self.docked("audio_mixer", 560.0, 1400.0);
        expect(&empty, "MixerReverbGroup", "Group: Sfx")?;
        expect(&empty, "MixerReverbState", "No Reverb")?;
        capture(self, &mut frames, &empty, "empty.png")?;
        let mut states = vec![view("empty", &empty)];
        self.click(&empty, ADD, "::lbl")?;
        require(self.authored_reverb(SFX) == Some(MixerReverbDef::default()) && self.state.mixer.focus.as_deref() == Some(BYPASS), "Add did not install the default or focus Bypass")?;
        let enabled = self.docked("audio_mixer", 560.0, 1400.0);
        expect(&enabled, "MixerReverbState", "Enabled")?;
        expect(&enabled, "MixerReverbShared", "Shared across all snapshots")?;
        expect(&enabled, WET, "25")?;
        expect(&enabled, DECAY, "1.2")?;
        expect(&enabled, "MixerSaveState", "Unsaved changes")?;
        capture(self, &mut frames, &enabled, "enabled.png")?;
        states.push(view("enabled", &enabled));

        require(self.state.mixer.history_depths() == [1, 0], "Add was not one transaction")?;
        self.key(KeyCode::Tab, false, None)?;
        require(self.state.mixer.focus.as_deref() == Some(WET), "Tab did not enter Wet")?;
        self.key(KeyCode::Tab, false, None)?;
        require(self.state.mixer.focus.as_deref() == Some(DECAY), "Tab did not enter Decay")?;
        self.key(KeyCode::Tab, true, None)?;
        require(self.state.mixer.focus.as_deref() == Some(WET), "Shift+Tab did not return to Wet")?;
        self.key(KeyCode::ArrowRight, false, None)?;
        require(self.authored_reverb(SFX).is_some_and(|value| value.wet == 0.26), "Wet arrow did not add one percentage point")?;
        self.edit_reverb_number(WET, "62.5")?;
        self.edit_reverb_number(DECAY, "2.4")?;
        self.edit_reverb_number(DECAY, "2.4")?;
        require(self.state.mixer.history_depths() == [4, 0], "numeric commits included an extra same-value edit")?;
        for (field, invalid, hint, frame) in [(WET, "101", "Enter a number from 0 to 100%", "invalid-wet.png"),
            (DECAY, "0.1", "Enter a number from 0.2 to 5.0 s", "invalid-decay.png")] {
            self.edit_reverb_number(field, invalid)?;
            let tree = self.docked("audio_mixer", 200.0, 1400.0);
            expect(&tree, &format!("{field}Error"), hint)?;
            capture(self, &mut frames, &tree, frame)?;
            states.push(view(frame, &tree));
            require(self.state.mixer.focus.as_deref() == Some(field) && self.state.mixer.history_depths() == [4, 0], "invalid draft changed focus or history")?;
            self.key(KeyCode::Escape, false, None)?;
        }
        let slider = "MixerReverbSliderWet";
        require(reverb::start_drag(slider, &mut self.state, &self.app), "Wet drag did not start")?;
        for fraction in [0.4, 0.5, 0.75] { reverb::set_slider(slider, fraction, &mut self.state, &mut self.app); }
        require(self.state.mixer.finish_drag(false, &mut self.app, false) && self.state.mixer.history_depths() == [5, 0], "drag did not commit once")?;
        self.command(BYPASS)?;
        let expected = MixerReverbDef { bypass: true, wet: 0.75, decay_seconds: 2.4 };
        require(self.authored_reverb(SFX) == Some(expected), "parameter or bypass authoring differs")?;
        self.command("MixerUndo")?;
        require(self.authored_reverb(SFX) == Some(MixerReverbDef { bypass: false, ..expected }), "Undo did not restore bypass")?;
        self.command("MixerRedo")?;
        require(self.authored_reverb(SFX) == Some(expected), "Redo did not restore bypass")?;
        let snapshot = self.state.mixer.asset.snapshots.iter().find(|snapshot| snapshot.id != me_project::audio_mixer::MixerSnapshotId::DEFAULT).ok_or("missing second fixture snapshot")?.id;
        self.command(&format!("MixerSelectSnap_{}", snapshot.0))?;
        require(self.authored_reverb(SFX) == Some(expected), "snapshot changed shared values")?;
        let bypassed = self.docked("audio_mixer", 560.0, 1400.0);
        expect(&bypassed, "MixerReverbState", "Bypassed")?;
        expect(&bypassed, WET, "75")?;
        expect(&bypassed, DECAY, "2.4")?;
        capture(self, &mut frames, &bypassed, "bypassed.png")?;
        states.push(view("bypassed", &bypassed));

        self.command(REMOVE)?;
        require(self.authored_reverb(SFX).is_none() && self.state.mixer.focus.as_deref() == Some(ADD), "Remove did not clear slot or restore Add focus")?;
        self.command("MixerUndo")?;
        require(self.authored_reverb(SFX) == Some(expected), "Undo Remove lost configuration")?;
        self.select_reverb_group(child)?;
        let empty_child = self.docked("audio_mixer", 300.0, 1400.0);
        expect(&empty_child, "MixerReverbGroup", "Group: Weapons")?;
        expect(&empty_child, "MixerReverbState", "No Reverb")?;
        self.command(ADD)?;
        self.command("Btn_SaveAudioMixer")?;
        let path = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let saved = fs::read(&path).map_err(err)?;
        fs::write(self.output.join("rv-07.saved.AudioMixer.ron"), &saved).map_err(err)?;
        self.command("MixerReload")?;
        require(self.authored_reverb(SFX) == Some(expected) && self.authored_reverb(child) == Some(MixerReverbDef::default()), "reopened groups lost their stable IDs or inserts")?;
        self.select_reverb_group(MASTER)?;
        let master = self.docked("audio_mixer", 200.0, 1400.0);
        expect(&master, "MixerReverbState", "Reverb unavailable on Master")?;
        require(find(&master, ADD).is_err(), "Master exposed Add Reverb")?;
        capture(self, &mut frames, &master, "master.png")?;
        states.push(view("master", &master));
        self.select_reverb_group(SFX)?;
        let reopened = self.docked("audio_mixer", 300.0, 1400.0);
        expect(&reopened, "MixerSaveState", "Saved")?;
        capture(self, &mut frames, &reopened, "saved-reopened.png")?;
        states.push(view("saved-reopened", &reopened));

        self.edit_reverb_number(WET, "35")?;
        self.edit_reverb_number(DECAY, "2.8")?;
        self.command("MixerUndo")?;
        let before = self.state.mixer.asset.clone();
        let history = self.state.mixer.history_depths();
        require(self.state.mixer.dirty() && history == [1, 1], "fixture lacks dirty author state and redo history")?;
        self.command(WET)?;
        self.key(KeyCode::Digit9, false, Some("9"))?;
        self.play()?;
        self.select_reverb_group(MixerGroupId::MUSIC)?;
        let live_empty = self.docked("audio_mixer", 300.0, 1400.0);
        expect(&live_empty, "MixerReverbState", "No Reverb")?;
        require(!is_button(find(&live_empty, ADD)?), "empty Play slot exposed Add")?;
        capture(self, &mut frames, &live_empty, "play-empty.png")?;
        states.push(view("play-empty", &live_empty));
        self.select_reverb_group(SFX)?;
        let live = self.docked("audio_mixer", 300.0, 1400.0);
        expect(&live, "MixerReverbMode", "Temporary in Play · Reverts on Stop")?;
        expect(&live, "MixerSaveState", "Unsaved changes")?;
        expect(&live, WET, "35")?;
        for id in [REMOVE, "Btn_SaveAudioMixer", "MixerUndo", "MixerRedo"] { require(!is_button(find(&live, id)?), format!("{id} remained interactive in Play"))?; }
        self.command(REMOVE)?;
        self.command("Btn_SaveAudioMixer")?;
        self.command(BYPASS)?;
        self.edit_reverb_number(WET, "90")?;
        let changed = self.runtime_reverb(SFX);
        require(changed == Some(MixerReverbDef { bypass: false, wet: 0.9, decay_seconds: 2.4 }) && self.state.mixer.asset == before, "Play edit escaped session or failed to reach audio engine")?;
        let live = self.docked("audio_mixer", 300.0, 1400.0);
        capture(self, &mut frames, &live, "play-temporary.png")?;
        states.push(view("play-temporary", &live));
        self.state.exit_play_mode(&mut self.app);
        require(self.state.mixer.asset == before && self.state.mixer.dirty() && self.state.mixer.history_depths() == history && self.runtime_reverb(SFX) == self.authored_reverb(SFX),
            "Stop lost author values, dirty state, or undo/redo depth")?;
        let stopped = self.docked("audio_mixer", 300.0, 1400.0);
        expect(&stopped, WET, "35")?;
        expect(&stopped, "MixerSaveState", "Unsaved changes")?;
        capture(self, &mut frames, &stopped, "stopped.png")?;
        states.push(view("stopped", &stopped));
        require(fs::read(&path).map_err(err)? == saved && self.state.scene_dirty == scene_dirty, "reverb authoring unexpectedly changed the saved file or scene dirty state")?;
        self.command("MixerRedo")?;
        require(self.authored_reverb(SFX).is_some_and(|value| value.decay_seconds == 2.8), "Play/Stop replaced the redo entry")?;
        self.command("MixerUndo")?;
        self.command("MixerUndo")?;
        require(!self.state.mixer.dirty() && self.authored_reverb(SFX) == Some(expected), "Play/Stop replaced the undo entry")?;
        let tiers = self.reverb_layout(child, &mut frames)?;
        self.command("MixerUndo")?;
        require(!self.state.mixer.dirty(), "layout-only rename was not reverted")?;

        let mut newer = String::from_utf8(saved).map_err(err)?;
        let start = newer.find("version:").ok_or("saved mixer lacks version")? + "version:".len();
        let end = newer[start..].find(',').ok_or("saved mixer version lacks a delimiter")? + start;
        newer.replace_range(start..end, " 999");
        fs::write(&path, newer).map_err(err)?;
        self.command("MixerReload")?;
        self.select_reverb_group(SFX)?;
        let locked = self.docked("audio_mixer", 200.0, 1400.0);
        expect(&locked, "MixerReverbMode", "Read-only")?;
        require(!is_button(find(&locked, ADD)?) && !is_button(find(&locked, "Btn_SaveAudioMixer")?) && find(&locked, "MixerBlockedBanner").is_ok(), "write lock is missing or interactive")?;
        capture(self, &mut frames, &locked, "read-only.png")?;
        states.push(view("read-only", &locked));
        Ok(json!({"groups": {"Sfx": SFX.0.to_string(), "Weapons": child.0.to_string()}, "saved_ron": "rv-07.saved.AudioMixer.ron",
            "saved_reverb": expected, "saved_child_reverb": MixerReverbDef::default(), "play_reverb": changed,
            "stop_undo_redo_depth": history, "stop_dirty": true, "layouts": tiers, "ui_states": states}))
    }

    fn reverb_layout(&mut self, child: MixerGroupId, frames: &mut Option<&mut WindowFrames>) -> Result<Vec<Value>> {
        let long_name = "Weapons and environmental effects with a long name";
        self.select_reverb_group(child)?;
        self.command(&format!("MixerRename_{}", child.0))?;
        self.state.mixer.draft.as_mut().ok_or("missing group rename draft")?.1 = long_name.into();
        self.command("MixerCommitDraft")?;
        let mut tiers = Vec::new();
        for width in [560.0, 300.0, 200.0] {
            self.state.mixer_scroll = 0.0;
            let tree = self.docked("audio_mixer", width, 1400.0);
            expect(&tree, "MixerReverbGroup", long_name)?;
            expect(&tree, "MixerReverbWetUnit", "%")?;
            expect(&tree, "MixerReverbDecayUnit", "s")?;
            let section = rect(&tree, "MixerReverbSection")?;
            let pane = rect(&tree, "AudioMixerPane")?;
            for id in [BYPASS, WET, DECAY, REMOVE, "MixerReverbSliderWet", "MixerReverbSliderDecay", "MixerReverbWetUnit", "MixerReverbDecayUnit"] {
                let control = rect(&tree, id)?;
                require(control.x >= pane.x + 7.9 && control.x + control.width <= pane.x + pane.width - 7.9, format!("{id} exceeds {width}px Mixer"))?;
            }
            for (field, slider, unit) in [(WET, "MixerReverbSliderWet", "MixerReverbWetUnit"), (DECAY, "MixerReverbSliderDecay", "MixerReverbDecayUnit")] {
                let (value, slider, unit) = (rect(&tree, field)?, rect(&tree, slider)?, rect(&tree, unit)?);
                require(value.x + value.width <= unit.x + 0.01, format!("{field} overlaps its unit"))?;
                require(if width < 300.0 { value.y + value.height <= slider.y + 0.01 } else { slider.x + slider.width <= value.x + 0.01 },
                    format!("{field} overlaps its slider at {width}px"))?;
            }
            let stops: Vec<_> = self.state.mixer.focus_order.borrow().iter().filter(|id| id.starts_with("MixerReverb")).cloned().collect();
            require(stops == [BYPASS, WET, DECAY, REMOVE], "reverb controls have unexpected tab order")?;
            if width == 200.0 {
                require(section.width == 184.0 && rect(&tree, "MixerReverbSliderDecay")?.y > rect(&tree, DECAY)?.y, "narrow layout did not stack the slider")?;
                self.state.mixer.focus = Some(DECAY.into());
                self.state.mixer.reveal_focus = true;
                let clipped = self.docked("audio_mixer", width, 300.0);
                let (pane, field) = (rect(&clipped, "AudioMixerPane")?, rect(&clipped, DECAY)?);
                require(self.state.mixer_scroll > 0.0 && field.y >= pane.y && field.y + field.height <= pane.y + pane.height + 0.01, "narrow Mixer did not scroll focus into view")?;
                self.state.mixer_scroll = 0.0;
            }
            capture(self, frames, &tree, &format!("reverb-{width:.0}.png"))?;
            tiers.push(json!({"width": width, "section_width": section.width, "tab_order": stops}));
        }
        Ok(tiers)
    }

    fn select_reverb_group(&mut self, group: MixerGroupId) -> Result {
        self.state.focus_panel = FocusPanel::AudioMixer;
        self.command(&format!("MixerStripSelect_{}", group.0))
    }

    fn edit_reverb_number(&mut self, field: &str, number: &str) -> Result {
        self.command(field)?;
        self.key(KeyCode::Digit1, false, Some(number))?;
        self.key(KeyCode::Enter, false, None)
    }

    fn authored_reverb(&self, group: MixerGroupId) -> Option<MixerReverbDef> { self.state.mixer.group(group).and_then(|item| item.reverb) }
    fn runtime_reverb(&self, group: MixerGroupId) -> Option<MixerReverbDef> { self.app.world.non_send::<AudioEngine>().mixer_group_reverb(group) }
}

fn expect(tree: &UiTree, id: &str, expected: &str) -> Result {
    let content = labels(tree, id);
    require(content.contains(expected), format!("{id}: expected {expected:?}, got {content:?}"))
}

fn capture(editor: &Editor, frames: &mut Option<&mut WindowFrames>, tree: &UiTree, name: &str) -> Result {
    if let Some(frames) = frames.as_deref_mut() { frames.save(editor, tree, name)?; }
    Ok(())
}

fn view(name: &str, tree: &UiTree) -> Value {
    let controls: serde_json::Map<String, Value> = [ADD, BYPASS, WET, DECAY, REMOVE, "Btn_SaveAudioMixer", "MixerUndo", "MixerRedo"]
        .into_iter().filter_map(|id| find(tree, id).ok().map(|node| (id.into(), json!({"interactive": is_button(node), "text": labels(tree, id)})))).collect();
    json!({"name": name, "group": labels(tree, "MixerReverbGroup"), "state": labels(tree, "MixerReverbState"),
        "mode": labels(tree, "MixerReverbMode"), "save": labels(tree, "MixerSaveState"), "write_lock": labels(tree, "MixerBlockedBanner"),
        "wet_error": labels(tree, "MixerReverbWetError"), "decay_error": labels(tree, "MixerReverbDecayError"), "controls": controls})
}
