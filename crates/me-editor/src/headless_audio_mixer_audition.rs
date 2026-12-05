//! AMX-05 checks Editor audition commands against rendered PCM.

use super::{Editor, MASTER, MUSIC, Result, STEP, constant, require, rms};
use me_app::App;
use me_audio::AudioEngine;
use serde_json::{Value, json};

fn audio(app: &App) -> &AudioEngine { app.world.get_non_send::<AudioEngine>().unwrap() }

impl Editor {
    fn audition_pcm(&mut self, frames: usize) -> Result<Vec<f32>> {
        let mut samples = vec![0.0; frames * 2];
        let mut audio = self.app.world.get_non_send_mut::<AudioEngine>().ok_or("Audio Engine unavailable")?;
        require(audio.render_mock_into(&mut samples) == frames, "incomplete audition capture")?;
        Ok(samples)
    }

    pub(super) fn transport(&mut self) -> Result<Value> {
        let history = |editor: &Self| {
            let log = editor.app.world.resource::<me_scene::TransactionLog>();
            (log.undo_len(), log.redo_len())
        };
        let scene_history = history(self);
        let entity = self.source("Weapons")?;
        let me_audio::AudioClipRef::Asset { guid, .. } = self.app.world.get::<me_audio::AudioSource>(entity).ok_or("missing audition source")?.clip else { return Err("expected an audition asset".into()); };
        let host = crate::state::audio::host(&self.app).ok_or("Audio Host unavailable")?;
        let path = host.resolve(&self.app, &self.root, guid).ok_or("missing audition source asset")?;
        host.inspect_asset(&mut self.app, &self.root, &path).map_err(|error| error.message)?;
        self.state.selected = Some(entity);
        self.command("AudioSrcPreviewPlayPauseBtn")?;
        let inspector_slot = audio(&self.app).preview_slot().ok_or("Inspector audition did not start")?;
        let initial_error = constant(&self.audition_pcm(STEP)?, [0.25, 0.0])?;
        self.snapshot("CombatFocus", 1)?;
        let transition = self.audition_pcm(4800)?;
        require(transition[0] < 0.251 && transition[0] >= 0.249 && transition[9598] > 0.499, "Inspector PCM did not follow the Weapons transition")?;
        let settled_error = constant(&self.audition_pcm(STEP)?, [0.50, 0.0])?;
        let solo = format!("MixerSolo_{}", MUSIC.0);
        self.command(&solo)?;
        let inspector_solo_error = constant(&self.audition_pcm(STEP)?, [0.0, 0.0])?;
        self.command(&solo)?;

        self.command(&format!("MixerSelectGroup_{}", MASTER.0))?;
        self.command("MixerAuditionPlayBtn")?;
        let mixer_slot = audio(&self.app).preview_slot().ok_or("Mixer audition did not start")?;
        require(mixer_slot != inspector_slot && audio(&self.app).active_voice_count() == 1, "Mixer did not replace Inspector in the single preview slot")?;
        let master = self.audition_pcm(STEP)?;
        self.command(&format!("MixerSelectGroup_{}", MUSIC.0))?;
        self.command("MixerAuditionPlayBtn")?;
        let music_slot = audio(&self.app).preview_slot().ok_or("Music audition did not start")?;
        let music = self.audition_pcm(STEP)?;
        let master_rms = rms(&master);
        let music_rms = rms(&music);
        let music_error = master.iter().zip(&music).map(|(master, music)| (master * 0.25 - music).abs()).fold(0.0, f32::max);
        require(master_rms > 0.001 && music_error <= 1e-5, "Mixer PCM did not follow the selected Music gain")?;
        self.command(&format!("MixerSolo_{}", self.group("Weapons")?.0))?;
        let mixer_solo_error = constant(&self.audition_pcm(STEP)?, [0.0, 0.0])?;
        self.command("Btn_MixerClearAllSolo")?;

        self.command("AudioSrcPreviewPlayPauseBtn")?;
        let inspector_again = audio(&self.app).preview_slot().ok_or("Inspector could not reclaim preview")?;
        require(inspector_again != music_slot && audio(&self.app).active_voice_count() == 1, "Inspector did not replace Mixer in the single preview slot")?;
        require(!self.state.mixer.dirty() && !self.state.mixer.can_undo() && !self.state.mixer.can_redo() && !self.state.scene_dirty && history(self) == scene_history, "audition changed authoring state")?;
        self.play()?;
        require(audio(&self.app).preview_slot().is_none(), "Play retained preview")?;
        let first_play_error = constant(&self.step(1)?, [0.25, 0.32])?;
        let entity = self.source("Weapons")?;
        let cursor = |app: &App| app.world.get_non_send::<AudioEngine>().unwrap().entity_voice_telemetry(entity).map(|voice| voice.cursor).ok_or("no Play voice for Weapons");
        self.snapshot("CombatFocus", 1)?;
        self.state.toggle_audio_pause(&mut self.app);
        let frozen = cursor(&self.app)?;
        let frozen_gain = audio(&self.app).mixer_group_volume(MUSIC);
        let pause_error = constant(&self.audition_pcm(STEP)?, [0.0, 0.0])?;
        require(cursor(&self.app)? == frozen && audio(&self.app).mixer_group_volume(MUSIC) == frozen_gain, "Pause advanced voice or transition")?;
        self.state.step_play_frame(&mut self.app);
        require(cursor(&self.app)? == frozen + STEP as u64, "Step did not advance 800 frames")?;
        let stepped_gain = audio(&self.app).mixer_group_volume(MUSIC);
        let expected_gain = 0.8 + (0.25 - 0.8) * (STEP as f32 / 4800.0);
        require(stepped_gain.is_some_and(|gain| (gain - expected_gain).abs() <= 1e-5), format!("Step transition gain {stepped_gain:?}, expected {expected_gain}"))?;
        self.state.exit_play_mode(&mut self.app);
        Ok(json!({
            "inspector_pcm": {"initial_error": initial_error, "transition_first": transition[0], "transition_last": transition[9598], "settled_error": settled_error, "solo_error": inspector_solo_error},
            "mixer_pcm": {"master_rms": master_rms, "music_rms": music_rms, "max_abs_gain_error": music_error, "solo_error": mixer_solo_error},
            "slot_replaced_in_both_directions": true, "preview_cleared": true, "first_play_error": first_play_error, "paused_cursor": frozen, "pause_error": pause_error,
            "paused_music_gain": frozen_gain, "stepped_music_gain": stepped_gain, "step_frames": STEP, "mixer_undo_added": 0, "scene_undo_added": 0,
            "mixer_dirty": self.state.mixer.dirty(), "scene_dirty": self.state.scene_dirty,
        }))
    }
}
