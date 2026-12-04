//! AMX-08 measures the streaming envelope and in-place route crossfade.

use super::{Editor, Result, STEP, require, rms};
use me_audio::{AudioEngine, AudioSource};
use serde_json::{Value, json};

impl Editor {
    pub(super) fn stream(&mut self) -> Result<Value> {
        const WINDOW_STEPS: usize = 72;
        const FADE_FRAMES: usize = 240;
        self.disable_fixture_autoplay()?;
        self.play()?;
        // Play prepares all scene clips, including unrelated preloaded WAVs.
        self.app.world.get_non_send_mut::<AudioEngine>().unwrap().trim_unused_clips();
        let entity = self.start("StreamingMusic")?;
        let original = self.app.world.get::<AudioSource>(entity).ok_or("missing stream source")?.clone();
        let w1 = rms(&self.step(WINDOW_STEPS)?[9600 * 2..]);
        self.snapshot("CombatFocus", 0)?;
        let w2 = rms(&self.step(WINDOW_STEPS)?[9600 * 2..]);
        let ratio = w2 / w1;
        require((0.185..=0.215).contains(&w1) && (0.0475..=0.0775).contains(&w2) && (ratio - 0.3125).abs() <= 0.01, format!("unexpected RMS {w1}, {w2}, ratio {ratio}"))?;

        let audio = self.app.world.get_non_send::<AudioEngine>().unwrap();
        let before = audio.entity_voice_telemetry(entity).ok_or("stream voice vanished")?;
        let played = audio.played_count();
        let weapons = self.group("Weapons")?;
        self.state.selected = Some(entity);
        self.command("AudioOutputGroupPickBtn")?;
        self.command(&format!("AudioGroupPick_{}", weapons.0))?;
        let migrated = self.step(1)?;
        let audio = self.app.world.get_non_send::<AudioEngine>().unwrap();
        let after = audio.entity_voice_telemetry(entity).ok_or("stream voice vanished after migration")?;
        let cached = audio.cached_bytes();
        require(before.cursor == (2 * WINDOW_STEPS * STEP) as u64 && after.id == before.id && after.cursor == before.cursor + STEP as u64 && audio.played_count() == played, "route change advanced the wrong number of frames or restarted the voice")?;
        require(cached == 0 && before.underrun_count == 0 && after.underrun_count == 0, format!("stream cached bytes {cached}, underruns {} before and {} after migration", before.underrun_count, after.underrun_count))?;

        // Replay the same PCM span at settled Music gain 0.25. Weapons has
        // gain 1.0 in CombatFocus, so the expected multiplier is 1 → 4.
        self.app.world.get_non_send_mut::<AudioEngine>().unwrap().stop_all_voices();
        self.app.world.entity_mut(entity).insert(original);
        self.start("StreamingMusic")?;
        let reference = self.step(2 * WINDOW_STEPS + 1)?;
        let reference = &reference[2 * WINDOW_STEPS * STEP * 2..];
        require(rms(reference) > 0.04, "silent stream crossfade reference")?;
        let max_error = migrated.iter().zip(reference).enumerate().map(|(sample, (actual, reference))| {
            let phase = ((sample / 2).min(FADE_FRAMES) as f32) / FADE_FRAMES as f32;
            (actual - reference * (1.0 + 3.0 * phase)).abs()
        }).fold(0.0, f32::max);
        require(max_error <= 1e-5, format!("240-frame crossfade PCM error {max_error}"))?;
        Ok(json!({"mx": "MX-06", "w1": w1, "w2": w2, "ratio": ratio, "underruns": after.underrun_count, "cached_bytes": cached, "cursor_delta": after.cursor - before.cursor, "played_count_delta": 0, "crossfade_frames": FADE_FRAMES, "crossfade_max_abs_error": max_error}))
    }
}
