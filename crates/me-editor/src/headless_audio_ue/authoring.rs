use super::*;

impl Editor {
    pub(super) fn reject(&mut self, _: &mut Value) -> Result<Value> {
        let wav = self.path(WAV);
        let ogg = self.path(OGG);
        let folder = wav.parent().ok_or("fixture audio folder")?;
        let mut rate = fs::read(&wav)?;
        rate[24..28].copy_from_slice(&192_000u32.to_le_bytes());
        rate[28..32].copy_from_slice(&768_000u32.to_le_bytes());
        let mut nan = fs::read(&wav)?[..44].to_vec();
        nan[4..8].copy_from_slice(&44u32.to_le_bytes());
        nan[20..22].copy_from_slice(&3u16.to_le_bytes());
        nan[28..32].copy_from_slice(&384_000u32.to_le_bytes());
        nan[32..34].copy_from_slice(&8u16.to_le_bytes());
        nan[34..36].copy_from_slice(&32u16.to_le_bytes());
        nan[40..44].copy_from_slice(&8u32.to_le_bytes());
        nan.extend(f32::NAN.to_le_bytes());
        nan.extend(0f32.to_le_bytes());
        let mut chain = fs::read(&ogg)?;
        let mut other = chain.clone();
        for (at, _, end, _) in ogg_pages(&other)? {
            other[at + 14] ^= 1;
            other[at + 22..at + 26].fill(0);
            let crc = ogg_crc(&other[at..end]);
            other[at + 22..at + 26].copy_from_slice(&crc.to_le_bytes());
        }
        chain.extend(other);
        let inputs = [("fake.mp3", b"ID3fixture".to_vec()), ("rate.wav", rate), ("nan.wav", nan), ("chain.ogg", chain)];
        for (name, bytes) in &inputs { fs::write(folder.join(name), bytes)?; }
        self.state.open_folder(folder.to_owned());
        self.state.refresh_assets();
        self.command("ProjType_Audio")?;
        let filter = self.state.project_items();
        crate::control_actions::route_dynamic_click("Fav_Audio", false, &mut self.state, &mut self.app, None);
        require(matches!(self.state.project_favorite, Some(crate::theme_ext::AssetFavorite::AllAudio)), "Audio favorite did not take effect")?;
        let favorites = self.state.project_items();
        let catalog = self.host().clip_catalog(&self.app, &self.state.project_root)
            .ok_or("real Editor audio catalog is not installed")?;
        let choices = catalog.entries();
        for path in [&wav, &ogg] {
            require(choices.iter().any(|entry| entry.path.file_name() == path.file_name())
                && filter.iter().any(|p| p.path.file_name() == path.file_name())
                && favorites.iter().any(|p| p.path.file_name() == path.file_name()), "valid fixture is missing from a Project Audio filter or picker")?;
        }
        for (name, _) in &inputs {
            let path = folder.join(name);
            require(choices.iter().all(|entry| entry.path.file_name() != path.file_name()), format!("invalid clip listed in picker: {name}"))?;
            // Project must expose unimported WAV and Ogg files for inspection.
            // Only the AudioSource picker is restricted to available clip assets.
            let visible = matches!(*name, "rate.wav" | "nan.wav" | "chain.ogg");
            for list in [&filter, &favorites] {
                require(list.iter().any(|p| p.path.file_name() == path.file_name()) == visible,
                    format!("unexpected visibility of {name} in Project Audio filters"))?;
            }
        }
        let mut errors = serde_json::Map::new();
        for (name, _) in inputs {
            let path = folder.join(name);
            let before = cook_files(&self.root)?;
            let failure = self.host().import(&mut self.app, &self.root, &path, None).err().ok_or_else(|| format!("invalid asset imported: {name}"))?;
            self.asset(&path);
            let tree = self.inspector(360.0, 900.0);
            let banner = if audio::unsupported(&path) { "AudioUnsupportedBanner" } else { "AudioImportErrorBanner" };
            require(find_named_rect(&tree, banner).is_some() && !is_button(&tree, "AudioImportApplyBtn"),
                format!("invalid asset needs an error banner and disabled Apply: {name}"))?;
            require(!meta(&path).exists() && cook_files(&self.root)? == before, format!("invalid asset left a sidecar or payload: {name}"))?;
            errors.insert(name.into(), json!(failure.message));
        }
        self.clean()?;
        Ok(json!(errors))
    }

    pub(super) fn draft(&mut self, _: &mut Value) -> Result<Value> {
        let wav = self.path(WAV);
        let ogg = self.path(OGG);
        let draft_dir = wav.parent().ok_or("fixture audio folder")?;
        for (source, name, want) in [(&wav, "first.wav", LoadType::DecompressOnLoad), (&ogg, "first.ogg", LoadType::Streaming)] {
            let new = draft_dir.join(name);
            fs::copy(source, &new)?;
            let imported = self.host().import(&mut self.app, &self.root, &new, None).map_err(|err| err.message)?;
            require(imported.settings.load_type == want && meta(&new).is_file(), format!("first-import heuristic for {name}"))?;
        }
        self.asset(&ogg);
        require(has_text(&self.inspector(360.0, 900.0), "Header-only (0 B sample RAM)"), "streaming preload label")?;
        self.asset(&wav);
        let original = fs::read(meta(&wav))?;
        let guid = self.host().asset(&self.app, &self.root, &wav).map_err(|err| err.message)?.guid;
        self.command("AudioImportForceMonoToggle")?;
        self.command("AudioImportType_1")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(self.state.audio.draft.as_ref().and_then(|draft| draft.settings).is_some_and(|s| s.force_to_mono && s.load_type == LoadType::DecompressOnLoad), "draft Ctrl+Z did not independently revert load mode")?;
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        self.asset(&ogg);
        require(self.state.audio.deferred.is_some(), "leaving a dirty draft did not ask")?;
        self.command("AudioImportDirtyStayBtn")?;
        require(self.state.selected_asset.as_deref() == Some(wav.as_path()), "Stay changed selection")?;
        self.command("AudioImportRevertBtn")?;
        require(fs::read(meta(&wav))? == original && !self.state.audio.draft.as_ref().is_some_and(|draft| draft.dirty()), "Revert changed disk or left a dirty draft")?;
        self.command("AudioImportForceMonoToggle")?;
        self.command("AudioImportType_1")?;
        self.command("AudioImportApplyBtn")?;
        let saved = self.host().asset(&self.app, &self.root, &wav).map_err(|err| err.message)?;
        require(saved.guid == guid && saved.settings.force_to_mono && saved.settings.load_type == LoadType::CompressedInMemory
            && saved.clip.channels == 1 && (saved.clip.peak_dbfs - (-6.603823)).abs() <= 0.01
            && fs::read(meta(&wav))? != original, "Apply did not persist the recomputed one-channel summary with original GUID")?;
        self.clean()?;
        Ok(json!({"channels_after_apply": saved.clip.channels, "mono_peak_dbfs": saved.clip.peak_dbfs, "revert_sidecar_unchanged": true}))
    }

    pub(super) fn preview(&mut self, _: &mut Value) -> Result<Value> {
        let ogg = self.path(OGG);
        self.asset(&ogg);
        self.command("AudioAssetPreviewPlayPauseBtn")?;
        let asset = Owner::Asset(ogg);
        require(self.voice(&asset).playback == Playback::Playing, "Project preview did not play")?;
        let tree = self.inspector(360.0, 900.0);
        self.drag("AudioAssetWaveBar", rect(&tree, "AudioAssetWaveBar")?, 0.0, 0.25, false)?;
        require(self.voice(&asset).frame == 768_000, "Project scrub did not reach 16 s")?;
        let horizon = self.select("Horizon")?;
        self.command("AudioSrcPreviewPlayPauseBtn")?;
        let source = Owner::Source(horizon);
        require(self.voice(&asset).playback == Playback::Stopped && self.voice(&source).playback == Playback::Playing
            && (self.tap()?.counters)(&self.app).active_streams == 1, "previews were not mutually exclusive")?;
        let path = (self.tap()?.stream_file)(&self.app)?.path;
        self.command("AudioSrcPreviewStopBtn")?;
        require(self.voice(&source).playback == Playback::Stopped && (self.tap()?.counters)(&self.app).active_streams == 0, "preview Stop did not close stream")?;
        self.release_stream(&path)?;
        self.clean()?;
        self.command("AudioSrcPreviewPlayPauseBtn")?;
        self.command("PlayButton")?;
        require(self.state.audio.preview_owner.is_none() && self.voice(&source).playback == Playback::Stopped
            && self.voice(&Owner::Runtime(horizon)).playback == Playback::Playing, "preview did not hand off to Play")?;
        self.command("PlayButton")?;
        self.clean()?;
        Ok(json!({"scrub_frame": 768_000, "max_active_streams": 1, "preview_unlock": true, "play_handoff": true}))
    }

    pub(super) fn atomic(&mut self, action: impl FnOnce(&mut Self) -> Result) -> Result {
        let before = self.snapshot();
        let depth = self.history().0;
        action(self)?;
        let after = self.snapshot();
        require(self.state.scene_dirty && after != before && self.history().0 == depth + 1, "action did not commit once")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(self.snapshot() == before && self.history() == (depth, 1), "undo did not restore exact scene")?;
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        require(self.snapshot() == after && self.history() == (depth + 1, 0), "redo did not restore exact edit")
    }

    pub(super) fn transactions(&mut self, _: &mut Value) -> Result<Value> {
        self.atomic(|editor| editor.command("CreateAudioBtn"))?;
        self.atomic(|editor| editor.command("CreateAudioListenerBtn"))?;
        let camera = self.select("MainCamera")?;
        self.atomic(|editor| editor.command("AddComp_AudioSrc"))?;
        let before = self.history();
        self.command("AddComp_AudioSrc")?;
        require(self.history() == before && self.source(camera).is_ok(), "duplicate source was not blocked")?;
        self.click_control("Menu_Component")?;
        self.click_control("MenuSub_audio")?;
        let menu = self.workspace([1600, 900], 360.0);
        require(has_text(&menu, "Already added") && !is_button(&menu, "AddComp_AudioSrc"), "duplicate source entry should be disabled")?;
        self.state.close_menus();
        let wav = self.path(WAV);
        let ogg = self.path(OGG);
        self.atomic(|editor| editor.drop_asset(&wav, "AudioClipPickBtn", Some(camera)))?;
        let row = format!("EntityRow_{}", camera.to_bits());
        self.atomic(|editor| editor.drop_asset(&ogg, &row, Some(camera)))?;
        self.atomic(|editor| editor.drop_asset(&wav, "HierarchyBody", None))?;
        Ok(json!({"one_transaction_each": 6, "duplicate_added": false}))
    }

    fn drop_asset(&mut self, path: &Path, id: &str, want: Option<Entity>) -> Result {
        let tree = self.workspace([1600, 900], 360.0);
        let r = rect(&tree, id)?;
        let point = if want.is_none() { [r.x + 8.0, r.y + r.height - 8.0] }
            else { [r.x + r.width * 0.5, r.y + r.height * 0.5] };
        let target = audio::input::target(&tree, point, &self.state);
        require(target.is_some_and(|(id, entity)| id != "scene_view" && entity == want), format!("incorrect drop destination at {id}"))?;
        require(audio::input::drop_asset(&tree, point, &mut self.state, &mut self.app, path), format!("drop at {id} was not handled"))
    }

    pub(super) fn fields(&mut self, _: &mut Value) -> Result<Value> {
        let pulse = self.select("Pulse")?;
        let slider = rect(&self.inspector(360.0, 900.0), "Slider_AudioVol")?;
        self.atomic(|editor| editor.drag("Slider_AudioVol", slider, 0.5, 0.8, false))?;
        let before = (self.source(pulse)?.volume, self.history());
        self.drag("Slider_AudioVol", slider, 0.8, 0.2, true)?;
        require((self.source(pulse)?.volume, self.history()) == before, "Esc did not cancel the drag")?;
        self.atomic(|editor| editor.number("AudioEdit_Volume", "3.5"))?;
        self.atomic(|editor| editor.number("AudioEdit_Pitch", "0.01"))?;
        let source = self.source(pulse)?;
        require(source.volume == 2.0 && source.pitch == 0.05, "numeric clamps")?;
        self.command("SaveSceneBtn")?;
        require(!self.state.scene_dirty, "could not establish a clean scene for invalid input")?;
        let before = self.history();
        self.number("AudioEdit_Pitch", "abc")?;
        require(self.source(pulse)?.pitch == 0.05 && self.history() == before && !self.state.scene_dirty, "invalid Pitch committed")?;
        self.command("AudioLoopRegionCustomToggle")?;
        self.number("AudioEdit_LoopStart", "20000")?;
        self.number("AudioEdit_LoopEnd", "10000")?;
        require(has_text(&self.inspector(360.0, 900.0), "fallback") || has_text(&self.inspector(360.0, 900.0), "full clip"), "loop region fallback warning is absent")?;
        self.number("AudioEdit_Pitch", "1")?;
        self.command("PlayButton")?;
        self.command("AudioRuntimePlayBtn")?;
        self.steps(31, None)?;
        let voice = self.voice(&Owner::Runtime(pulse));
        require((voice.loops, voice.frame) == (1, 800), "invalid loop region did not fall back to full WAV")?;
        Ok(json!({"volume_max": 2.0, "pitch_min": 0.05, "invalid_region_fallback_frame": voice.frame}))
    }
}
