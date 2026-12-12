use super::*;

impl Editor {
    pub(super) fn steps(&mut self, count: usize, mut capture: Option<&mut Pcm>) -> Result {
        let drain = capture.as_ref().map(|_| self.tap().map(|tap| tap.drain_pcm)).transpose()?;
        for _ in 0..count {
            if self.state.is_paused { self.app.tick_edit_only(); }
            else {
                self.app.tick_fixed_once();
                self.fixed_steps += 1;
            }
            if let (Some(drain), Some(pcm)) = (drain, capture.as_deref_mut()) { pcm.extend(drain(&mut self.app))?; }
        }
        Ok(())
    }

    pub(super) fn measured(&mut self, count: usize, seam: Option<u64>) -> Result<Pcm> {
        let drain = self.tap()?.drain_pcm;
        require(drain(&mut self.app).is_empty(), "Kira emitted unaccounted samples before measurement")?;
        let mut pcm = Pcm { seam, ..Default::default() };
        self.steps(count, Some(&mut pcm))?;
        Ok(pcm)
    }

    pub(super) fn point(&self, owner: &Owner, pcm: Pcm) -> Result<Value> {
        let voice = self.voice(owner);
        let mut counters = (self.tap()?.counters)(&self.app);
        self.peak_reserved.set(self.peak_reserved.get().max(counters.reserved_bytes));
        counters.peak_reserved_bytes = self.peak_reserved.get();
        let mut value = serde_json::to_value(counters)?;
        value["state"] = json!(format!("{:?}", voice.playback));
        value["position_frames"] = json!(voice.frame);
        value["loops"] = json!(voice.loops);
        value["underruns"] = json!(voice.underruns);
        value["voice_id"] = json!(voice.id);
        value["fixed_steps"] = json!(self.fixed_steps);
        value["read_ranges"] = json!((self.tap()?.stream_reads)(&self.app));
        value.as_object_mut().ok_or("invalid checkpoint")?.extend(pcm.value());
        Ok(value)
    }

    pub(super) fn release_stream(&self, path: &Path) -> Result {
        release_file(&self.root, path)?;
        let source = self.path(OGG);
        if source.canonicalize()? != path.canonicalize()? { release_file(&self.root, &source)?; }
        Ok(())
    }

    pub(super) fn wav(&mut self, report: &mut Value) -> Result<Value> {
        let pulse = self.select("Pulse")?;
        report["pulse_cached_before_mount"] = json!(self.cached_bytes_before_mount);
        self.command("PlayButton")?;
        self.command("AudioRuntimePlayBtn")?;
        let pcm = self.measured(96, Some(24_000))?;
        let decoded = (self.tap()?.wav_pcm)(&self.app)?;
        let samples: std::collections::BTreeMap<_, _> = WAV_POINTS.into_iter().zip(decoded.samples).collect();
        report["decoded_wav"] = json!({"source": "KiraStaticSoundData", "sample_rate": decoded.sample_rate,
            "frames": decoded.frames, "peak": decoded.peak, "samples": samples});
        report["checkpoints"]["Wav96"] = self.point(&Owner::Runtime(pulse), pcm)?;
        let tree = self.inspector(360.0, 900.0);
        require(has_text(&tree, "Loop #3") && has_text(&tree, "00:00.100"), "Inspector WAV loop count or cursor differs")?;
        self.command("PlayButton")?;
        self.clean()?;
        Ok(json!({"inspector_cursor": 4800, "inspector_loops": 3}))
    }

    pub(super) fn stream(&mut self, report: &mut Value) -> Result<Value> {
        let entity = self.select("Horizon")?;
        self.number("AudioEdit_Priority", "129")?;
        self.number("AudioEdit_Priority", "130")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        let before = self.snapshot();
        let history = self.history();
        require(self.state.scene_dirty && history == (1, 1), "Play restoration setup missed dirty undo and redo")?;
        let owner = Owner::Runtime(entity);
        let ogg = self.path(OGG);
        let asset = self.host().inspect_asset(&mut self.app, &self.root, &ogg).map_err(|err| err.message)?;
        require(asset.clip.frames == 3_072_000 && asset.clip.channels == 2 && asset.clip.sample_rate == 48_000
            && (-3.5..=-2.5).contains(&asset.clip.peak_dbfs), "Vorbis decoded format or peak outside §5.2")?;
        let status = self.host().device_status(&self.app).ok_or("missing device status")?;
        require(status.contains("Mock") && status.contains("48"), "fixture did not run with 48 kHz MockBackend")?;
        report["mount_payload_read_bytes"] = json!((self.tap()?.counters)(&self.app).read_bytes);
        self.command("PlayButton")?;
        let backing = (self.tap()?.stream_file)(&self.app)?;
        report["backend"] = json!("MockBackend");
        report["sample_rate"] = json!(self.voice(&owner).sample_rate);
        report["stream_payload_bytes"] = json!(backing.bytes);
        report["stream_payload_offset"] = json!(backing.offset);
        report["stream_backing"] = json!(backing.path.canonicalize()?.strip_prefix(self.root.canonicalize()?)?);
        report["checkpoints"]["S0"] = self.point(&owner, Pcm::default())?;
        let pcm = self.measured(600, None)?;
        report["checkpoints"]["S1"] = self.point(&owner, pcm)?;
        self.command("PauseButton")?;
        require(self.state.is_paused, "PauseButton did not pause")?;
        let drain = self.tap()?.drain_pcm;
        let mut paused_pcm = Pcm::default();
        let pause_start = Instant::now();
        let mut pause_probe_ticks = 0;
        for tick in 1..=300 {
            self.app.tick_edit_only();
            paused_pcm.extend(drain(&mut self.app))?;
            pause_probe_ticks += 1;
            let deadline = pause_start + Duration::from_secs_f64(f64::from(tick) / 60.0);
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        }
        report["checkpoints"]["S2"] = self.point(&owner, paused_pcm)?;
        report["checkpoints"]["S2"]["pause_probe_ticks"] = json!(pause_probe_ticks);
        self.command("StepButton")?;
        let step_pcm = Pcm::from_frames(drain(&mut self.app))?;
        require(self.state.is_paused && self.state.play_step_count == 1, "Step did not leave the Editor paused")?;
        self.fixed_steps += self.state.play_step_count as usize;
        report["checkpoints"]["Step"] = self.point(&owner, step_pcm)?;
        self.command("PauseButton")?;
        let pcm = self.measured(120, None)?;
        report["checkpoints"]["S3"] = self.point(&owner, pcm)?;
        self.seek("AudioRuntimeSeekSlider", 2_976_000, 3_072_000)?;
        let pcm = self.measured(300, Some(96_000))?;
        report["checkpoints"]["S4"] = self.point(&owner, pcm)?;
        self.command("PlayButton")?;
        let mut stopped = self.point(&owner, Pcm::default())?;
        self.release_stream(&backing.path)?;
        stopped["backing_overwrite_remove_same_stack"] = json!(true);
        stopped["source_overwrite_remove_same_stack"] = json!(true);
        for _ in 0..3 { self.app.tick_edit_only(); }
        let after_stop = (self.tap()?.counters)(&self.app);
        stopped["post_stop_open_stream_files"] = json!(after_stop.open_stream_files);
        stopped["post_stop_read_bytes"] = json!(after_stop.read_bytes);
        report["checkpoints"]["S5"] = stopped;
        require(!self.state.is_playing && self.snapshot() == before && self.history() == history && self.state.scene_dirty,
            "Stop failed to restore scene, dirty state, or undo and redo")?;
        let entity = self.select("Horizon")?;
        self.fixed_steps = 0;
        self.command("PlayButton")?;
        let owner = Owner::Runtime(entity);
        report["checkpoints"]["Replay"] = self.point(&owner, Pcm::default())?;
        let _ = self.measured(600, None)?;
        self.command("PauseButton")?;
        self.command("PauseButton")?;
        let pcm = self.measured(120, None)?;
        report["checkpoints"]["S3NoStep"] = self.point(&owner, pcm)?;
        let before_loss = self.voice(&owner);
        (self.tap()?.lose_output_device)(&mut self.app)?;
        let after_loss = self.voice(&owner);
        require(before_loss.frame == after_loss.frame && before_loss.loops == after_loss.loops && after_loss.playback == Playback::Playing,
            "device loss changed the active voice cursor, loops, or playback state")?;
        self.steps(1, None)?;
        let advanced = self.voice(&owner);
        require(advanced.frame == after_loss.frame + 800 && advanced.loops == after_loss.loops
            && advanced.sample_rate == 48_000 && self.host().device_status(&self.app).is_some_and(|status| status.contains("Device Lost")),
            "device loss did not continue at 48 kHz MockBackend")?;
        report["device_loss"] = json!({"before": before_loss.frame, "after": after_loss.frame, "next_step": advanced.frame,
            "loops_before": before_loss.loops, "loops_after": advanced.loops, "sample_rate": advanced.sample_rate});
        self.command("PlayButton")?;
        Ok(json!({"device": status, "decoded_peak_dbfs": asset.clip.peak_dbfs, "undo_redo_after_stop": history}))
    }

    fn seek(&mut self, id: &str, frame: u64, total: u64) -> Result {
        let bar = rect(&self.inspector(360.0, 900.0), id)?;
        let ratio = frame as f32 / total as f32;
        self.drag(id, bar, ratio, ratio, false)
    }

    fn profiler(&self) -> UiTree {
        let mut tree = UiTree::new();
        let (width, height) = (960.0, 720.0);
        let root = crate::profiler_panel::build_profiler_body(&mut tree, &self.app, &self.state, width, height);
        tree.set_root(root);
        tree.compute_layout(width, height);
        tree
    }

    fn gain(&mut self, bus: Bus, gain: f32) -> Result {
        let id = format!("Slider_AudioBus_{}", bus.label());
        let slider = rect(&self.profiler(), &id)?;
        self.drag(&id, slider, gain * 0.5, gain * 0.5, false)
    }

    fn mixer_window(&mut self, seek_music: bool) -> Result<Value> {
        if seek_music {
            self.select("Horizon")?;
            self.seek("AudioRuntimeSeekSlider", 480_000, 3_072_000)?;
        }
        let _ = self.measured(3, None)?;
        Ok(json!(self.measured(1, None)?.value()))
    }

    pub(super) fn mixer(&mut self, report: &mut Value) -> Result<Value> {
        let pulse = self.select("Pulse")?;
        self.command("PlayButton")?;
        self.command("AudioRuntimePlayBtn")?;
        self.command("Win_Profiler")?;
        rect(&self.profiler(), "ProfMod_Audio")?;
        self.command("ProfMod_Audio")?;
        rect(&self.profiler(), "AudioBusMute_Sfx")?;
        let combined = self.mixer_window(true)?;
        self.command("AudioBusMute_Sfx")?;
        let music_full = self.mixer_window(true)?;
        self.gain(Bus::Music, 0.5)?;
        let settings = self.host().bus(&self.app, Bus::Music);
        require((settings.gain - 0.5).abs() < 0.001 && self.host().bus(&self.app, Bus::Sfx).muted, "independent Music/Sfx settings")?;
        let isolated = self.mixer_window(true)?;
        self.gain(Bus::Master, 0.5)?;
        let master_half = self.mixer_window(true)?;
        self.gain(Bus::Master, 1.0)?;
        let mut evidence = json!({"order": Bus::ALL.map(Bus::label), "combined": combined, "music_full": music_full,
            "isolated": isolated, "master_half": master_half});
        for cycle in 1..=2 {
            self.command("GameMuteBtn")?;
            require(has_text(&self.profiler(), "Muted by Game Bar"), "Mixer lacks GameMute label")?;
            evidence[format!("mute{cycle}")] = self.mixer_window(true)?;
            self.command("GameMuteBtn")?;
            evidence[format!("restore{cycle}")] = self.mixer_window(true)?;
            require(self.host().bus(&self.app, Bus::Music).gain == settings.gain && self.host().bus(&self.app, Bus::Sfx).muted,
                "GameMute changed a child bus setting")?;
        }
        self.command("AudioRuntimeStopBtn")?;
        self.select("Pulse")?;
        self.command("AudioBusMute_Sfx")?;
        evidence["sfx"] = self.mixer_window(false)?;
        self.command("AudioRuntimeStopBtn")?;
        rect(&self.inspector(360.0, 900.0), "AudioOutputGroupPickBtn")?;
        self.command("AudioOutputGroupPickBtn")?;
        let ui_group = format!("AudioGroupPick_{}", me_project::audio_mixer::MixerGroupId::UI.0);
        rect(&self.inspector(360.0, 900.0), &ui_group)?;
        self.command(&ui_group)?;
        require(self.source(pulse)?.bus == Bus::Ui, "runtime bus selection did not select Ui")?;
        self.command("AudioRuntimePlayBtn")?;
        evidence["ui"] = self.mixer_window(false)?;
        evidence["settings_restored"] = json!(true);
        report["mixer"] = evidence;
        self.command("PlayButton")?;
        self.clean()?;
        Ok(json!({"music_gain": settings.gain, "mute_cycles": 2}))
    }
}

#[derive(Default)]
pub(super) struct Pcm {
    pub(super) frames: u64,
    pub(super) sum: [f64; 2],
    previous: Option<[f32; 2]>,
    seam: Option<u64>,
    seam_delta: Option<f32>,
}

impl Pcm {
    fn from_frames(frames: Vec<[f32; 2]>) -> Result<Self> {
        let mut pcm = Self::default();
        pcm.extend(frames)?;
        Ok(pcm)
    }

    fn extend(&mut self, frames: Vec<[f32; 2]>) -> Result {
        for pair in frames {
            require(pair.iter().all(|sample| sample.is_finite()), "Kira produced non-finite PCM")?;
            for (sum, value) in self.sum.iter_mut().zip(pair) { *sum += f64::from(value).powi(2); }
            if self.seam == Some(self.frames) && let Some(last) = self.previous {
                self.seam_delta = Some((pair[0] - last[0]).abs().max((pair[1] - last[1]).abs()));
            }
            self.previous = Some(pair);
            self.frames += 1;
        }
        Ok(())
    }

    fn value(&self) -> serde_json::Map<String, Value> {
        let rms = self.sum.map(|ss| (ss / self.frames.max(1) as f64).sqrt());
        let mut value = serde_json::Map::from_iter([("pcm_frames".into(), json!(self.frames)),
            ("rms".into(), json!(rms)), ("pcm_source".into(), json!("KiraMockBackend"))]);
        if let Some(delta) = self.seam_delta { value.insert("seam_delta".into(), json!(delta)); }
        value
    }
}
