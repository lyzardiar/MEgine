use super::{AudioEngine, AudioError, AudioSource, Doppler, Entity, ListenerTelemetry, Occlusion, Owner, PlaybackState, Vec3, Voice, VoiceControl, VoiceId, VoiceOcclusion, VoiceParams, VoiceSpatial, normalize_position};

impl AudioEngine {
    /// Look up an independently controlled source. At most VOICE_LIMIT
    /// entries are inspected. Finished or stolen voices need no separate map.
    pub fn controlled_voice(&self, owner: &std::sync::Weak<()>, slot: u32) -> Option<(VoiceId, PlaybackState)> {
        self.voices.iter().find_map(|(&id, voice)| {
            let control = voice.control.as_ref()?;
            let state = voice.state();
            (control.slot == slot && control.owner.ptr_eq(owner) && owner.strong_count() != 0 && state != PlaybackState::Stopped)
                .then_some((id, state))
        })
    }

    pub fn play_controlled_2d(&mut self, owner: &std::sync::Weak<()>, slot: u32, source: &AudioSource,
                              volume: f32, looping: bool) -> Result<(), AudioError> {
        if owner.strong_count() == 0 { return Ok(()); }
        self.play_controlled(owner, slot, source, volume, looping, None).map(|_| ())
    }

    /// Start a VM-owned voice and return the ID used by the live voice controls.
    pub fn play_controlled(&mut self, owner: &std::sync::Weak<()>, slot: u32, source: &AudioSource,
                           volume: f32, looping: bool, spatial: Option<VoiceSpatial>) -> Result<VoiceId, AudioError> {
        let _owner = owner.upgrade().ok_or(AudioError::InvalidVoiceParameter("voice owner"))?;
        if !volume.is_finite() { return Err(AudioError::InvalidVoiceParameter("volume")); }
        if let Some(spatial) = spatial { spatial.validate()?; }
        let clip = self.resolve(&source.clip, &source.clip_id)?;
        if let Some((id, _)) = self.controlled_voice(owner, slot) { self.stop_voice(id); }
        let source_gain = crate::sanitize_gain(source.volume);
        let gain = source_gain * volume.clamp(0.0, 1.0);
        let params = VoiceParams {
            looping, loop_region: None, ..VoiceParams::from_source(source, gain, 0.0)
        };
        let id = self.play(Owner::Detached, clip, params, source.output_group.clone(), spatial)?;
        self.voices.get_mut(&id).expect("just played").control = Some(VoiceControl {
            owner: owner.clone(), slot, source_gain,
        });
        Ok(id)
    }

    pub fn update_controlled_2d(&mut self, id: VoiceId, volume: f32, looping: bool) -> Result<(), AudioError> {
        if !volume.is_finite() {
            return Err(AudioError::InvalidVoiceParameter("volume"));
        }
        let Some(voice) = self.voices.get(&id).filter(|voice| voice.is_active()) else { return Ok(()); };
        let Some(control) = voice.control.as_ref() else { return Ok(()); };
        let volume = control.source_gain * volume.clamp(0.0, 1.0);
        self.update_voice(id, VoiceParams { volume, looping, ..voice.params })
    }

    pub fn set_voice_pitch(&mut self, id: VoiceId, pitch: f64) -> Result<(), AudioError> {
        if !(crate::MIN_PITCH..=crate::MAX_PITCH).contains(&pitch) { return Err(AudioError::InvalidVoiceParameter("pitch")); }
        let voice = self.voices.get_mut(&id).filter(|voice| voice.is_active()).ok_or(AudioError::InvalidVoice(id))?;
        voice.params.pitch = pitch;
        voice.sync_params(&self.listener);
        Ok(())
    }

    /// Fade a multiplier of the source gain on the render clock. With no explicit start, continue from the current multiplier.
    pub fn fade_voice(&mut self, id: VoiceId, from: Option<f32>, to: f32, seconds: f64) -> Result<(), AudioError> {
        if !seconds.is_finite() || seconds < 0.0 { return Err(AudioError::InvalidVoiceParameter("fade duration")); }
        if !(0.0..=1.0).contains(&to) || from.is_some_and(|gain| !(0.0..=1.0).contains(&gain)) {
            return Err(AudioError::InvalidVoiceParameter("fade gain"));
        }
        self.active_voice(id)?.gain_fade.lock().unwrap().schedule(from, to, seconds);
        Ok(())
    }

    /// Return the active voice's rendered position in clip seconds, including its fractional frame.
    pub fn voice_position_seconds(&self, id: VoiceId) -> Result<f64, AudioError> {
        let voice = self.active_voice(id)?;
        Ok(voice.shared.position() / f64::from(voice.clip.sample_rate()))
    }

    /// Seek in clip time. Loops wrap within their region, and reaching the end of a non-looping voice stops it.
    pub fn seek_voice_seconds(&mut self, id: VoiceId, seconds: f64) -> Result<(), AudioError> {
        if !seconds.is_finite() || seconds < 0.0 { return Err(AudioError::InvalidVoiceParameter("seek position")); }
        let voice = self.active_voice(id)?;
        let rate = f64::from(voice.clip.sample_rate());
        let frame = seconds * rate;
        if frame >= u64::MAX as f64 { return Err(AudioError::InvalidVoiceParameter("seek position")); }
        let total = voice.clip.frames();
        let region = voice.params.region(total);
        if region.is_none() && seconds >= total as f64 / rate { self.stop_voice(id); return Ok(()); }
        let Some(position) = normalize_position(frame as u64, total, region) else { self.stop_voice(id); return Ok(()); };
        self.rebind(id, position as f64 + frame.fract(), voice.params, voice.state(), true)
    }

    /// Set a detached voice's world position and distance range. Clearing spatial mode restores its authored gain and pan.
    pub fn set_voice_spatial(&mut self, id: VoiceId, spatial: Option<VoiceSpatial>) -> Result<(), AudioError> {
        self.set_voice_spatial_with_motion_reset(id, spatial, false)
    }

    /// Reset the velocity baseline when positioning a voice after a known world-space jump.
    pub fn set_voice_spatial_with_motion_reset(&mut self, id: VoiceId, spatial: Option<VoiceSpatial>, reset_motion: bool) -> Result<(), AudioError> {
        if let Some(spatial) = spatial { spatial.validate()?; }
        let voice = self.voices.get_mut(&id).filter(|voice| voice.is_active()).ok_or(AudioError::InvalidVoice(id))?;
        if voice.owner != Owner::Detached { return Err(AudioError::UnsupportedVoiceOperation("spatial control of a scene or preview voice")); }
        if (reset_motion || spatial.is_none()) && let Some(doppler) = &mut voice.doppler { doppler.reset(); }
        if spatial.is_none() && let Some(occlusion) = &mut voice.occlusion { occlusion.blocked = false; }
        voice.spatial = spatial;
        voice.sync_params(&self.listener);
        Ok(())
    }

    /// Enable Doppler for a detached 3D voice. World distance uses one unit per meter.
    pub fn set_voice_doppler(&mut self, id: VoiceId, enabled: bool) -> Result<(), AudioError> {
        let voice = self.voices.get_mut(&id).filter(|voice| voice.is_active()).ok_or(AudioError::InvalidVoice(id))?;
        if voice.owner != Owner::Detached || (enabled && voice.spatial.is_none()) { return Err(AudioError::UnsupportedVoiceOperation("Doppler requires a detached 3D voice")); }
        if enabled == voice.doppler.is_some() { return Ok(()); }
        voice.doppler = enabled.then(Doppler::default);
        voice.sync_params(&self.listener);
        Ok(())
    }

    /// Set optional line-of-sight occlusion for a controlled spatial voice.
    pub fn set_voice_occlusion(&mut self, id: VoiceId, settings: Option<VoiceOcclusion>) -> Result<(), AudioError> {
        if let Some(settings) = settings { settings.validate()?; }
        let voice = self.voices.get_mut(&id).filter(|voice| voice.is_active()).ok_or(AudioError::InvalidVoice(id))?;
        if voice.control.is_none() || (settings.is_some() && voice.spatial.is_none()) {
            return Err(AudioError::UnsupportedVoiceOperation("occlusion requires a controlled 3D voice"));
        }
        if voice.occlusion.map(|occlusion| occlusion.settings) != settings {
            voice.occlusion = settings.map(|settings| Occlusion { settings, blocked: false });
            voice.sync_params(&self.listener);
        }
        Ok(())
    }

    /// Update the per-voice occlusion targets with a host-owned segment query.
    /// The callback receives the settings, listener entity, listener-to-source direction and segment length.
    pub fn update_voice_occlusion(&mut self, listener: &ListenerTelemetry, mut blocked: impl FnMut(VoiceOcclusion, Entity, Vec3, f32) -> bool) {
        for voice in self.voices.values_mut() {
            let Some(occlusion) = voice.occlusion else { continue; };
            if voice.state() != PlaybackState::Playing || !voice.is_active() { continue; }
            let settings = occlusion.settings;
            let hit = listener.active.zip(voice.spatial).is_some_and(|(listener_id, spatial)| {
                let direction = spatial.position - listener.position;
                let distance = direction.length();
                settings.layer_mask != 0 && (0.001..spatial.max_distance).contains(&distance)
                    && blocked(settings, listener_id, direction, distance)
            });
            if hit != occlusion.blocked {
                voice.occlusion = Some(Occlusion { settings, blocked: hit });
                voice.sync_params(listener);
            }
        }
    }

    pub(crate) fn update_doppler(&mut self, frame: u64, dt: f32) {
        for voice in self.voices.values_mut() {
            let Some(doppler) = &mut voice.doppler else { continue; };
            let changed = match voice.spatial.filter(|_| voice.shared.state() == PlaybackState::Playing) {
                Some(spatial) => doppler.update(frame, dt, self.listener.active, self.listener.position, spatial.position),
                None => doppler.reset(),
            };
            if changed { voice.sync_params(&self.listener); }
        }
    }

    fn active_voice(&self, id: VoiceId) -> Result<&Voice, AudioError> {
        self.voices.get(&id).filter(|voice| voice.is_active()).ok_or(AudioError::InvalidVoice(id))
    }

    pub(crate) fn refresh_spatial_voices(&self) {
        for voice in self.voices.values().filter(|voice| voice.spatial.is_some()) { voice.sync_params(&self.listener); }
    }

    pub(crate) fn has_playing_spatial_voice(&self) -> bool {
        self.voices.values().any(|voice| voice.spatial.is_some() && voice.state() == PlaybackState::Playing)
    }
}
