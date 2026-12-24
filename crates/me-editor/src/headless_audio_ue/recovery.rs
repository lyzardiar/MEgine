use super::*;

impl Editor {
    pub(super) fn listeners(&mut self, _: &mut Value) -> Result<Value> {
        let primary = self.select("MainCamera")?;
        let secondary = self.select("SecondaryListener")?;
        require(audio::actions::active_listeners(&self.app) == [primary, secondary], "listener priority ignored hierarchy")?;
        require(has_text(&self.inspector(360.0, 900.0), "Shadowed") && has_text(&self.inspector(360.0, 900.0), "MainCamera"),
            "shadowed listener does not identify the active one")?;
        self.command("AudioLstSelectWinnerBtn")?;
        let inspector = self.inspector(360.0, 900.0);
        let winner = me_scene::resolve_scene_audio_listener(&self.app.world);
        require(self.state.selected == Some(primary) && self.state.inspected_entity() == Some(primary)
            && winner.active == Some(primary) && winner.tier == Some(0) && winner.conflicts == [secondary],
            "navigation did not select the fixture's Tier 0 winner")?;
        let badge = inspector.iter().find(|(_, node)| node.name == "AudioListenerStatus::Badge")
            .ok_or("missing winner status badge")?.1;
        let badge = badge.children.iter().filter_map(|&id| match &inspector.get(id)?.kind {
            WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
        }).collect::<Vec<_>>().join(" ");
        require(badge == "Active Winner (1 of 2 in Tier 0 · Duplicates muted)"
            && has_text(&inspector, "SecondaryListener")
            && is_button(&inspector, "AudioLstDisableOthersBtn"),
            format!("winner card omits conflict status, shadowed listener, or disable action: {badge}"))?;
        self.atomic(|editor| {
            editor.state.reparent_entity(primary, Some(secondary), &mut editor.app);
            editor.app.tick_edit_only();
            require(audio::actions::active_listeners(&editor.app) == [secondary, primary], "reordering did not change primary listener")
        })?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        self.app.tick_edit_only();
        require(audio::actions::active_listeners(&self.app) == [primary, secondary], "listener order did not recover after Undo")?;
        self.command("PlayButton")?;
        self.steps(4, None)?;
        let warnings = self.state.console_logs.iter().filter(|entry| entry.level == "WARN" && entry.message.to_ascii_lowercase().contains("listener")).count();
        self.command("PlayButton")?;
        require(warnings == 1, format!("expected one deduplicated listener warning, saw {warnings}"))?;
        self.select("SecondaryListener")?;
        self.atomic(|editor| {
            editor.command("AudioLstRemoveSelfBtn")?;
            require(audio::actions::active_listeners(&editor.app).len() == 1, "listener removal did not recalculate immediately")
        })?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(audio::actions::active_listeners(&self.app).len() == 2, "listener undo did not recalculate immediately")?;
        Ok(json!({"primary": "MainCamera", "shadowed": "SecondaryListener", "deduplicated_warnings": warnings}))
    }

    pub(super) fn replace_and_corrupt(&mut self, report: &mut Value) -> Result<Value> {
        let entity = self.select("MissingClip")?;
        let missing = self.source(entity)?.clip;
        require(matches!(&missing, Clip::Asset { path, .. } if path.ends_with("missing.ogg"))
            && has_text(&self.inspector(360.0, 900.0), "Missing Audio"), "missing GUID was discarded or is not visible")?;
        self.command("SaveSceneBtn")?;
        self.open(MAIN)?;
        let saved = self.select("MissingClip")?;
        require(self.source(saved)?.clip == missing, "saving changed the missing asset GUID or path")?;
        let owner = Owner::Runtime(self.select("Horizon")?);
        self.command("PlayButton")?;
        self.select("Pulse")?;
        self.command("AudioRuntimePlayBtn")?;
        let before = (self.tap()?.counters)(&self.app);
        require((before.active_voices, before.active_streams, before.open_stream_files, before.active_static_pcm_bytes) == (2, 1, 1, 192_000),
            "scene switch needs both a streamed and a static voice")?;
        let backing = (self.tap()?.stream_file)(&self.app)?;
        self.open(SWITCH)?;
        let mut switched = self.point(&owner, Pcm::default())?;
        self.release_stream(&backing.path)?;
        switched["before_switch"] = serde_json::to_value(before)?;
        switched["overwrite_remove_same_stack"] = json!(true);
        report["checkpoints"]["Switch"] = switched;
        self.open(MAIN)?;
        let owner = Owner::Runtime(self.select("Horizon")?);
        self.command("PlayButton")?;
        let backing = (self.tap()?.stream_file)(&self.app)?;
        let offset = flip_crc(&self.root, &backing)?;
        let probe = self.tap()?.stream_fault;
        let mut fault = None;
        let mut steps = 0;
        while steps < 1800 && fault.is_none() {
            let _ = self.measured(1, None)?;
            fault = probe(&self.app);
            steps += 1;
        }
        let fault = fault.ok_or("no midstream decode failure reached the runtime")?;
        let silence = self.measured(2, None)?;
        let stats = (self.tap()?.counters)(&self.app);
        require(self.voice(&owner).playback == Playback::Stopped, "failed voice did not stop")?;
        require(has_text(&self.inspector(360.0, 900.0), &fault.frame_offset.to_string()), "Inspector omitted stream fault frame")?;
        self.release_stream(&backing.path)?;
        report["corrupt"] = json!({"error": fault.error, "frame_offset": fault.frame_offset, "fade_frames": fault.fade_frames,
            "silent_after_fade": silence.frames == 1600 && silence.sum == [0.0, 0.0],
            "active_voices": stats.active_voices, "active_streams": stats.active_streams, "reserved_bytes": stats.reserved_bytes,
            "open_stream_files": stats.open_stream_files,
            "overwrite_remove_same_stack": true, "corrupt_crc_byte": offset});
        self.command("PlayButton")?;
        Ok(json!({"missing_reference_round_trip": true, "same_stack_scene_switch": true}))
    }

    pub(super) fn archives(&mut self, _: &mut Value) -> Result<Value> {
        let input = load_scene_ron(&self.path(MAIN))?;
        let original = self.snapshot();
        self.command("SaveSceneBtn")?;
        let current = load_scene_ron(&self.path(MAIN))?;
        self.open(MAIN)?;
        require(original == self.snapshot() && input.entities == current.entities, "authoring changed during save and reopen")?;
        let bin = self.root.join("roundtrip.mscene.bin");
        save_scene_bin(&bin, &current)?;
        require(load_scene_bin(&bin)? == current, "current binary scene round trip")?;
        let legacy = fs::read_to_string(self.path(SWITCH))?;
        let path = self.root.join("legacy.mscene.ron");
        let schema_marker = format!("schema_version: {SCENE_SCHEMA_VERSION},");
        require(legacy.matches(schema_marker.as_str()).count() == 1, "missing Switch schema marker")?;
        for version in 2..SCENE_SCHEMA_VERSION {
            let text = legacy.replacen(schema_marker.as_str(), &format!("schema_version: {version},"), 1);
            fs::write(&path, &text)?;
            let scene = load_scene_ron(&path)?;
            require(scene.entities.len() == 1 && scene.entities[0].name == "SwitchCamera"
                && scene.entities.iter().all(|e| e.audio_source.is_none() && e.audio_listener.is_none())
                && fs::read_to_string(&path)? == text, format!("legacy v{version} RON upgrade"))?;
        }
        let mut binaries = Vec::new();
        if let Some(dir) = std::env::var_os("ME_AUDIO_UE_LEGACY_BIN_DIR") {
            for version in 2..SCENE_SCHEMA_VERSION {
                let path = PathBuf::from(&dir).join(format!("v{version:02}.mscene.bin"));
                verify_legacy_bin(&path, version)?;
                binaries.push(version);
            }
        } else {
            verify_legacy_bin(&self.repo.join("assets/script-lifecycle-mvp/scenes/LegacyCanvasV8.mscene.bin"), 8)?;
            binaries.push(8);
        }
        let no_device = (self.tap()?.no_output_device)(&mut self.app)?;
        require(no_device.mock_sample_rate == 48_000 && no_device.warnings == 1, "no-device auto-backend fallback")?;
        self.asset(&self.path(OGG));
        require(has_text(&self.inspector(360.0, 900.0), "Mock 48kHz (No Device)"), "no-device Inspector badge is missing")?;
        Ok(json!({"current_ron_and_bin": current.schema_version, "legacy_ron": [2, SCENE_SCHEMA_VERSION - 1], "legacy_bin_versions": binaries,
            "no_device_mock_hz": no_device.mock_sample_rate, "no_device_warnings": no_device.warnings}))
    }

    pub(super) fn geometry(&mut self, report: &mut Value) -> Result<Value> {
        for (window, width) in [([1600, 900], 360.0), ([1024, 720], 280.0), ([880, 640], 240.0), ([880, 640], 200.0)] {
            self.asset(&self.path(OGG));
            let importer = self.workspace(window, width);
            assert_geometry(&importer, "AudioImporter", width)?;
            let wave = rect(&importer, "AudioAssetWaveBar")?;
            let cursor = rect(&importer, "AudioAssetWaveBar::head")?;
            require((cursor.width - 2.0).abs() <= 0.5 && wave.x <= cursor.x && cursor.x + cursor.width <= wave.x + wave.width + 0.5,
                "waveform cursor is clipped at zero progress")?;
            let peaks: Vec<_> = importer.iter().filter(|(_, n)| n.name.starts_with("AudioAssetWaveBar::peak")).collect();
            require(peaks.len() == 64 && peaks.iter().all(|(_, n)| n.style.corner_radius == 0.0 && n.computed_rect.height > 0.0),
                "waveform peaks need 64 visible square bars")?;
            require(importer.iter().any(|(_, n)| n.name == "AudioAssetWaveBar::head" && n.style.corner_radius == 0.0), "waveform cursor has rounded corners")?;
            self.select("Horizon")?;
            if !self.state.audio.mixer_open { self.command("Fold_AudioMixer")?; }
            let source = self.workspace(window, width);
            rect(&source, "Fold_Audio")?;
            rect(&source, "Fold_AudioMixer")?;
            assert_geometry(&source, "InspectorBody", width)?;
            self.select("SecondaryListener")?;
            let listener = self.workspace(window, width);
            rect(&listener, "Fold_AudioLst")?;
            assert_geometry(&listener, "InspectorBody", width)?;
        }
        let mut game = UiTree::new();
        let root = crate::viewport_tabs::build_game_pane(&mut game, &mut self.app, &self.state, 220.0, 400.0);
        game.set_root(root);
        game.compute_layout(220.0, 400.0);
        let mute = rect(&game, "GameMuteBtn")?;
        require((mute.width - 22.0).abs() <= 0.5 && (mute.height - 22.0).abs() <= 0.5
            && mute.x >= 0.0 && mute.x + mute.width <= 220.5
            && crate::controls_ctx::hover_name(&game, mute.x + mute.width * 0.5, mute.y + mute.height * 0.5) == "GameMuteBtn",
            "GameMuteBtn is clipped, unclickable, or not 22 × 22 at 220 px")?;
        require(!game.iter().any(|(_, n)| n.name.starts_with("Audio") || n.name.starts_with("Slider_Audio")), "authoring controls leaked into Game")?;
        report["game_audio_widgets"] = json!(0);
        Ok(json!({"windows": [[1600, 900], [1024, 720], [880, 640]], "narrow_inspector_px": 200,
            "game_bar_px": 220, "game_mute_px": [mute.width, mute.height], "waveform_bars": 64}))
    }
}
