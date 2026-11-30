//! Audio §5 acceptance through the Editor's normal actions. Host registration stays in main.

use crate::control_actions::{click_asset, handle_unity_command};
use crate::controls::EditorInputController;
use crate::controls_ctx::find_named_rect;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel};
use crate::state::audio::{self, Bus, Clip, LoadType, Owner, Playback};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneAsset, SceneName, TransactionLog, capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, WidgetKind};
use serde::Serialize;
use serde_json::{Value, json};
use std::{fs, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, time::{Duration, Instant}};
use winit::keyboard::{KeyCode, ModifiersState};

const OUTPUT: &str = "tmp/docs-artifacts/testing-batches/audio-streaming";
const PACK: &str = "assets/audio-streaming-mvp";
const WAV: &str = "audio/sfx_pulse_loop.wav";
const OGG: &str = "audio/bgm_horizon_stream.ogg";
const MAIN: &str = "scenes/Main.mscene.ron";
const SWITCH: &str = "scenes/Switch.mscene.ron";
pub(crate) const WAV_POINTS: [u64; 6] = [0, 4800, 6000, 12000, 18000, 23999];

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Installed by the real runtime adapter in build_editor_app(true).
/// The observer is read-only except for draining actual output from the Kira MockBackend.
pub(crate) struct AudioUeTap {
    pub counters: fn(&App) -> AudioUeCounters,
    pub drain_pcm: fn(&mut App) -> Vec<[f32; 2]>,
    pub wav_pcm: fn(&App) -> Result<AudioUeWav>,
    pub stream_file: fn(&App) -> Result<AudioUeStream>,
    pub stream_fault: fn(&App) -> Option<AudioUeFault>,
    /// Run the real auto-backend startup with a deterministic no-device error.
    pub no_output_device: fn(&mut App) -> Result<AudioUeDeviceFallback>,
}

#[derive(Serialize)]
pub(crate) struct AudioUeCounters {
    pub cached_bytes: usize,
    pub active_voices: usize,
    pub active_streams: usize,
    pub reserved_bytes: usize,
    /// Cumulative actual read byte count of the stream, including seeks and prefetch.
    pub read_bytes: u64,
}

pub(crate) struct AudioUeWav {
    pub frames: usize,
    pub sample_rate: u32,
    pub peak: f32,
    pub samples: [[f32; 2]; WAV_POINTS.len()],
}

pub(crate) struct AudioUeStream {
    /// The actual currently open backing file and the Vorbis payload inside it.
    pub path: PathBuf,
    pub offset: u64,
    pub bytes: u64,
}

pub(crate) struct AudioUeFault {
    pub error: String,
    pub frame_offset: u64,
    /// Measured from the renderer's failure ramp.
    pub fade_frames: u32,
}

pub(crate) struct AudioUeDeviceFallback {
    pub mock_sample_rate: u32,
    pub warnings: usize,
}

/// Dispatch before the desktop event loop and use the result to set the process exit code.
pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-audio-streaming-editor")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-audio-streaming-editor requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or("expected --verify-audio-streaming-editor <output directory>")?.clone();
        std::thread::Builder::new().name("audio-ue-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|error| error.to_string()))?
            .join().map_err(|_| "audio UE verification thread panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path) -> Result {
    let root = std::env::current_dir()?.canonicalize()?;
    let output = std::path::absolute(output)?;
    let evidence = std::path::absolute(OUTPUT)?;
    require(output.starts_with(&evidence) && !output.components().any(|p| p == std::path::Component::ParentDir), "report path is outside audio evidence directory")?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(evidence.canonicalize()?) && output.starts_with(&root), "report path resolves outside checkout")?;
    let mut report = json!({"schema": 1, "scene": "Main", "ui": {}, "checkpoints": {}});
    let cases: [(&str, fn(&mut Editor, &mut Value) -> Result<Value>); 12] = [
        ("AUD-01", Editor::reject), ("AUD-02", Editor::draft), ("AUD-03", Editor::preview),
        ("AUD-04", Editor::transactions), ("AUD-05", Editor::fields), ("AUD-06", Editor::wav),
        ("AUD-07", Editor::stream), ("AUD-08", Editor::mixer), ("AUD-09", Editor::listeners),
        ("AUD-10", Editor::replace_and_corrupt), ("AUD-11", Editor::archives), ("AUD-12", Editor::geometry),
    ];
    let mut failures = 0;
    for (case, run) in cases {
        let result = Editor::new(&root, &output.join(case)).and_then(|mut editor| run(&mut editor, &mut report));
        match result {
            Ok(evidence) => report["ui"][case] = json!({"passed": true, "evidence": evidence}),
            Err(error) => {
                failures += 1;
                report["ui"][case] = json!({"passed": false, "error": error.to_string()});
            }
        }
    }
    fs::write(output.join("audio-ue.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Audio Editor: {} passed, {failures} failed", 12 - failures);
    require(failures == 0, "see audio-ue.json for Editor acceptance failures")
}

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    root: PathBuf,
    repo: PathBuf,
}

impl Editor {
    fn new(repo: &Path, root: &Path) -> Result<Self> {
        require(!root.exists(), "each case needs a fresh project directory")?;
        crate::headless_canvas::copy_fixture(&repo.join(PACK), &root.join(PACK))?;
        let app = crate::build_editor_app(true);
        require(audio::host(&app).is_some(), "real Editor audio host is not installed")?;
        let state = EditorState::for_project(root.to_owned(), root.join("assets"));
        let mut editor = Self { app, state, controls: EditorInputController::default(), root: root.to_owned(), repo: repo.to_owned() };
        editor.open(MAIN)?;
        Ok(editor)
    }

    fn path(&self, relative: &str) -> PathBuf { self.root.join(PACK).join(relative) }

    fn open(&mut self, relative: &str) -> Result {
        self.state.open_scene_document(&self.path(relative), &mut self.app)?;
        Ok(())
    }

    fn host(&self) -> &'static dyn audio::AudioHost { audio::host(&self.app).expect("checked in Editor::new") }

    fn tap(&self) -> Result<&AudioUeTap> {
        self.app.world.get_non_send::<AudioUeTap>().ok_or_else(|| "runtime did not install the real Kira PCM/stream observer".into())
    }

    fn command(&mut self, id: &str) -> Result {
        require(handle_unity_command(id, &mut self.state, &mut self.app, None), format!("unhandled Editor command {id}"))
    }

    fn select(&mut self, name: &str) -> Result<Entity> {
        let entity = self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(entity, value)| (value.0 == name).then_some(entity)).ok_or_else(|| format!("missing entity {name}"))?;
        audio::actions::select(&mut self.state, &mut self.app, Some(entity), FocusPanel::Hierarchy);
        Ok(entity)
    }

    fn asset(&mut self, path: &Path) {
        self.state.focus_panel = FocusPanel::Project;
        click_asset(&mut self.state, path.to_owned(), false, false, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
    }

    fn number(&mut self, id: &str, value: &str) -> Result {
        require(audio::input::focus_number(id, &mut self.state, &mut self.app), format!("field {id} did not take focus"))?;
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) }, &mut self.state, &mut self.app, None);
        self.key(KeyCode::Enter, ModifiersState::empty());
        Ok(())
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn snapshot(&mut self) -> SceneAsset { capture_scene_document(&mut self.app.world, "AudioStreaming") }

    fn clean(&self) -> Result { require(!self.state.scene_dirty && self.history() == (0, 0), "scene dirty flag or undo/redo changed") }

    fn source(&self, entity: Entity) -> Result<audio::Source> {
        self.host().source(&self.app, entity).ok_or_else(|| "missing AudioSource".into())
    }

    fn voice(&self, owner: &Owner) -> audio::Voice { self.host().voice(&self.app, owner) }

    fn inspector(&self, width: f32, height: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, height);
        tree.set_root(root);
        tree.compute_layout(width, height);
        tree
    }

    fn workspace(&mut self, [w, h]: [u32; 2], inspector: f32) -> UiTree {
        let tabs = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let split = crate::workspace::SPLIT;
        let hierarchy = 180.0;
        let available = w as f32 - hierarchy - 2.0 * split;
        self.state.show_activity_bar = false;
        self.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: hierarchy / (w as f32 - split),
            first: tabs("hierarchy"), second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal,
                ratio: (available - inspector) / available, first: tabs("scene_view"), second: tabs("inspector") }) };
        self.state.dock.maximized = None;
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, w as f32, h as f32)
    }

    fn drag(&mut self, id: &str, rect: UiRect, from: f32, to: f32, cancel: bool) -> Result {
        let x = |fraction| rect.x + rect.width * fraction;
        require(audio::input::begin_drag(id, rect, x(from), &mut self.state, &mut self.app), format!("drag {id} did not capture"))?;
        for i in 1..=10 {
            audio::input::update_drag(&mut self.state, &mut self.app, x(from + (to - from) * i as f32 / 11.0));
        }
        if cancel {
            self.key(KeyCode::Escape, ModifiersState::empty());
        } else {
            require(audio::input::finish_drag(&mut self.state, &mut self.app, x(to)), format!("drag {id} did not release"))?;
        }
        Ok(())
    }

    fn reject(&mut self, _: &mut Value) -> Result<Value> {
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
        self.command("Fav_Audio")?;
        let favorites = self.state.project_items();
        let choices = audio::input::choices(&self.state, &self.app);
        for path in [&wav, &ogg] {
            require(choices.iter().any(|(p, _)| p.file_name() == path.file_name())
                && filter.iter().any(|p| p.path.file_name() == path.file_name())
                && favorites.iter().any(|p| p.path.file_name() == path.file_name()), "valid fixture is missing from a Project Audio filter or picker")?;
        }
        for (name, _) in &inputs {
            let path = folder.join(name);
            require(choices.iter().all(|(p, _)| p.file_name() != path.file_name()), format!("invalid clip listed in picker: {name}"))?;
            require(filter.iter().chain(&favorites).all(|p| p.path.file_name() != path.file_name()), format!("invalid clip listed by Project Audio filters: {name}"))?;
        }
        let mut errors = serde_json::Map::new();
        for (name, _) in inputs {
            let path = folder.join(name);
            let before = cook_files(&self.root)?;
            let failure = self.host().import(&mut self.app, &self.root, &path, None).err().ok_or_else(|| format!("invalid asset imported: {name}"))?;
            self.asset(&path);
            let tree = self.inspector(360.0, 900.0);
            require(find_named_rect(&tree, "AudioImportErrorBanner").is_some() && !is_button(&tree, "AudioImportApplyBtn"),
                format!("invalid asset needs an error banner and disabled Apply: {name}"))?;
            require(!meta(&path).exists() && cook_files(&self.root)? == before, format!("invalid asset left a sidecar or payload: {name}"))?;
            errors.insert(name.into(), json!(failure.message));
        }
        self.clean()?;
        Ok(json!(errors))
    }

    fn draft(&mut self, _: &mut Value) -> Result<Value> {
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

    fn preview(&mut self, _: &mut Value) -> Result<Value> {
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

    fn atomic(&mut self, action: impl FnOnce(&mut Self) -> Result) -> Result {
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

    fn transactions(&mut self, _: &mut Value) -> Result<Value> {
        self.atomic(|editor| editor.command("CreateAudioBtn"))?;
        self.atomic(|editor| editor.command("CreateAudioListenerBtn"))?;
        let camera = self.select("MainCamera")?;
        self.atomic(|editor| editor.command("AddComp_AudioSrc"))?;
        let before = self.history();
        self.command("AddComp_AudioSrc")?;
        require(self.history() == before && self.source(camera).is_ok(), "duplicate source was not blocked")?;
        self.command("Menu_Component")?;
        self.state.submenu_id = Some("audio".into());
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

    fn fields(&mut self, _: &mut Value) -> Result<Value> {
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

    fn steps(&mut self, count: usize, mut capture: Option<&mut Pcm>) -> Result {
        let drain = capture.as_ref().map(|_| self.tap().map(|tap| tap.drain_pcm)).transpose()?;
        for _ in 0..count {
            if self.state.is_paused { self.app.tick_edit_only(); }
            else { self.app.tick_fixed_once(); }
            if let (Some(drain), Some(pcm)) = (drain, capture.as_deref_mut()) { pcm.extend(drain(&mut self.app))?; }
        }
        Ok(())
    }

    fn measured(&mut self, count: usize, seam: Option<u64>) -> Result<Pcm> {
        let drain = self.tap()?.drain_pcm;
        require(drain(&mut self.app).is_empty(), "Kira emitted unaccounted samples before measurement")?;
        let mut pcm = Pcm { seam, ..Default::default() };
        self.steps(count, Some(&mut pcm))?;
        Ok(pcm)
    }

    fn point(&self, owner: &Owner, pcm: Pcm) -> Result<Value> {
        let voice = self.voice(owner);
        let mut value = serde_json::to_value((self.tap()?.counters)(&self.app))?;
        value["state"] = json!(format!("{:?}", voice.playback));
        value["position_frames"] = json!(voice.frame);
        value["loops"] = json!(voice.loops);
        value["underruns"] = json!(voice.underruns);
        value["voice_id"] = json!(voice.id);
        value.as_object_mut().ok_or("invalid checkpoint")?.extend(pcm.value());
        Ok(value)
    }

    fn release_stream(&self, path: &Path) -> Result {
        release_file(&self.root, path)?;
        let source = self.path(OGG);
        if source.canonicalize()? != path.canonicalize()? { release_file(&self.root, &source)?; }
        Ok(())
    }

    fn wav(&mut self, report: &mut Value) -> Result<Value> {
        let horizon = self.select("Horizon")?;
        self.command("PlayButton")?;
        self.command("AudioRuntimeStopBtn")?;
        require(self.voice(&Owner::Runtime(horizon)).playback == Playback::Stopped, "music overlapped WAV sample run")?;
        let pulse = self.select("Pulse")?;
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

    fn stream(&mut self, report: &mut Value) -> Result<Value> {
        self.select("Pulse")?;
        self.command("AudioLoopToggle")?;
        self.command("AudioLoopToggle")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        let before = self.snapshot();
        let history = self.history();
        require(self.state.scene_dirty && history == (1, 1), "Play restoration setup missed dirty undo and redo")?;
        let entity = self.select("Horizon")?;
        let owner = Owner::Runtime(entity);
        let ogg = self.path(OGG);
        let asset = self.host().asset(&self.app, &self.root, &ogg).map_err(|err| err.message)?;
        require(asset.clip.frames == 3_072_000 && asset.clip.channels == 2 && asset.clip.sample_rate == 48_000
            && (-3.5..=-2.5).contains(&asset.clip.peak_dbfs), "Vorbis decoded format or peak outside §5.2")?;
        let status = self.host().device_status(&self.app).ok_or("missing device status")?;
        require(status.contains("Mock") && status.contains("48"), "fixture did not run with 48 kHz MockBackend")?;
        self.command("PlayButton")?;
        let backing = (self.tap()?.stream_file)(&self.app)?;
        report["backend"] = json!("MockBackend");
        report["sample_rate"] = json!(self.voice(&owner).sample_rate);
        report["stream_payload_bytes"] = json!(backing.bytes);
        report["checkpoints"]["S0"] = self.point(&owner, Pcm::default())?;
        let pcm = self.measured(600, None)?;
        report["checkpoints"]["S1"] = self.point(&owner, pcm)?;
        self.command("PauseButton")?;
        require(self.state.is_paused, "PauseButton did not pause")?;
        let drain = self.tap()?.drain_pcm;
        let mut paused_pcm = Pcm::default();
        let paused_until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < paused_until {
            self.app.tick_edit_only();
            paused_pcm.extend(drain(&mut self.app))?;
            std::thread::sleep(Duration::from_millis(16));
        }
        report["checkpoints"]["S2"] = self.point(&owner, paused_pcm)?;
        self.command("StepButton")?;
        let step_pcm = Pcm::from_frames(drain(&mut self.app))?;
        report["checkpoints"]["Step"] = self.point(&owner, step_pcm)?;
        require(self.state.is_paused && self.state.play_step_count == 1, "Step did not leave the Editor paused")?;
        self.command("PauseButton")?;
        let pcm = self.measured(120, None)?;
        report["checkpoints"]["S3"] = self.point(&owner, pcm)?;
        self.seek("AudioRuntimeSeekSlider", 2_976_000, 3_072_000)?;
        let pcm = self.measured(300, Some(96_000))?;
        report["checkpoints"]["S4"] = self.point(&owner, pcm)?;
        self.command("PlayButton")?;
        let mut stopped = self.point(&owner, Pcm::default())?;
        self.release_stream(&backing.path)?;
        stopped["overwrite_remove_same_stack"] = json!(true);
        report["checkpoints"]["S5"] = stopped;
        require(!self.state.is_playing && self.snapshot() == before && self.history() == history && self.state.scene_dirty,
            "Stop failed to restore scene, dirty state, or undo and redo")?;
        let entity = self.select("Horizon")?;
        self.command("PlayButton")?;
        let owner = Owner::Runtime(entity);
        report["checkpoints"]["Replay"] = self.point(&owner, Pcm::default())?;
        let _ = self.measured(600, None)?;
        self.command("PauseButton")?;
        self.command("PauseButton")?;
        let pcm = self.measured(120, None)?;
        report["checkpoints"]["S3NoStep"] = self.point(&owner, pcm)?;
        self.command("PlayButton")?;
        Ok(json!({"device": status, "decoded_peak_dbfs": asset.clip.peak_dbfs, "undo_redo_after_stop": history}))
    }

    fn seek(&mut self, id: &str, frame: u64, total: u64) -> Result {
        let bar = rect(&self.inspector(360.0, 900.0), id)?;
        let ratio = frame as f32 / total as f32;
        self.drag(id, bar, ratio, ratio, false)
    }

    fn gain(&mut self, bus: Bus, gain: f32) -> Result {
        let id = format!("Slider_AudioBus_{}", bus.label());
        let slider = rect(&self.inspector(360.0, 900.0), &id)?;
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

    fn mixer(&mut self, report: &mut Value) -> Result<Value> {
        let pulse = self.select("Pulse")?;
        self.command("PlayButton")?;
        self.command("AudioRuntimePlayBtn")?;
        self.command("Fold_AudioMixer")?;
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
            require(has_text(&self.inspector(360.0, 900.0), "Muted by Game Bar"), "Mixer lacks GameMute label")?;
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
        self.command("AudioBusPick_Ui")?;
        require(self.source(pulse)?.bus == Bus::Ui, "runtime bus selection did not select Ui")?;
        self.command("AudioRuntimePlayBtn")?;
        evidence["ui"] = self.mixer_window(false)?;
        evidence["settings_restored"] = json!(true);
        report["mixer"] = evidence;
        self.command("PlayButton")?;
        self.clean()?;
        Ok(json!({"music_gain": settings.gain, "mute_cycles": 2}))
    }

    fn listeners(&mut self, _: &mut Value) -> Result<Value> {
        let primary = self.select("MainCamera")?;
        let secondary = self.select("SecondaryListener")?;
        require(audio::actions::active_listeners(&self.app) == [primary, secondary], "listener priority ignored hierarchy")?;
        require(has_text(&self.inspector(360.0, 900.0), "Shadowed") && has_text(&self.inspector(360.0, 900.0), "MainCamera"),
            "shadowed listener does not identify the active one")?;
        self.command("AudioLstSelectWinnerBtn")?;
        require(self.state.selected == Some(primary) && has_text(&self.inspector(360.0, 900.0), "Primary"), "winner navigation or status")?;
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

    fn replace_and_corrupt(&mut self, report: &mut Value) -> Result<Value> {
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
        let backing = (self.tap()?.stream_file)(&self.app)?;
        self.open(SWITCH)?;
        let mut switched = self.point(&owner, Pcm::default())?;
        self.release_stream(&backing.path)?;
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
            "overwrite_remove_same_stack": true, "corrupt_crc_byte": offset});
        self.command("PlayButton")?;
        Ok(json!({"missing_reference_round_trip": true, "same_stack_scene_switch": true}))
    }

    fn archives(&mut self, _: &mut Value) -> Result<Value> {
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
        for version in 2..19 {
            let text = legacy.replacen("schema_version: 19", &format!("schema_version: {version}"), 1);
            fs::write(&path, &text)?;
            let scene = load_scene_ron(&path)?;
            require(scene.entities.len() == 1 && scene.entities[0].name == "SwitchCamera"
                && scene.entities.iter().all(|e| e.audio_source.is_none() && e.audio_listener.is_none())
                && fs::read_to_string(&path)? == text, format!("legacy v{version} RON upgrade"))?;
        }
        let mut binaries = Vec::new();
        if let Some(dir) = std::env::var_os("ME_AUDIO_UE_LEGACY_BIN_DIR") {
            for version in 2..19 {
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
        Ok(json!({"current_ron_and_bin": current.schema_version, "legacy_ron": [2, 18], "legacy_bin_versions": binaries,
            "no_device_mock_hz": no_device.mock_sample_rate, "no_device_warnings": no_device.warnings}))
    }

    fn geometry(&mut self, report: &mut Value) -> Result<Value> {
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

#[derive(Default)]
struct Pcm {
    frames: u64,
    sum: [f64; 2],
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

fn require(ok: bool, message: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(message.into().into()) }
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing UI control {id}").into())
}

fn has_text(tree: &UiTree, value: &str) -> bool {
    let value = value.to_lowercase();
    tree.iter().any(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => text.to_lowercase().contains(&value),
        WidgetKind::Button { label, .. } => label.to_lowercase().contains(&value),
        _ => false,
    })
}

fn is_button(tree: &UiTree, id: &str) -> bool {
    tree.iter().any(|(_, node)| node.name == id && matches!(node.kind, WidgetKind::Button { .. }))
}

fn verify_legacy_bin(path: &Path, version: u32) -> Result {
    let bytes = fs::read(path)?;
    let correct_magic = if version == 2 { !bytes.starts_with(b"MSCENE") }
        else { bytes.starts_with(format!("MSCENE{version:02}").as_bytes()) };
    let scene = load_scene_bin(path)?;
    require(correct_magic && !scene.entities.is_empty()
        && scene.entities.iter().all(|e| e.audio_source.is_none() && e.audio_listener.is_none())
        && fs::read(path)? == bytes, format!("legacy v{version} binary upgrade did not preserve the asset"))
}

fn meta(path: &Path) -> PathBuf {
    let mut sidecar = path.as_os_str().to_owned();
    sidecar.push(".meta");
    sidecar.into()
}

fn cook_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() { dirs.push(entry.path()); }
            else if entry.path().extension().is_some_and(|ext| ext == "mcook") { files.push(entry.path()); }
        }
    }
    files.sort();
    Ok(files)
}

fn ogg_pages(bytes: &[u8]) -> Result<Vec<(usize, usize, usize, u64)>> {
    let mut at = 0;
    let mut pages = Vec::new();
    while at < bytes.len() {
        require(bytes.get(at..at + 5) == Some(b"OggS\0") && at + 27 <= bytes.len(), "invalid fixture Ogg page")?;
        let data = at + 27 + usize::from(bytes[at + 26]);
        let lacing = bytes.get(at + 27..data).ok_or("invalid lacing")?;
        let end = data + lacing.iter().map(|&n| usize::from(n)).sum::<usize>();
        require(end <= bytes.len(), "invalid Ogg page size")?;
        let granule = u64::from_le_bytes(bytes[at + 6..at + 14].try_into()?);
        pages.push((at, data, end, granule));
        at = end;
    }
    Ok(pages)
}

fn ogg_crc(bytes: &[u8]) -> u32 {
    let mut crc = 0;
    for byte in bytes {
        crc ^= u32::from(*byte) << 24;
        for _ in 0..8 { crc = (crc << 1) ^ if crc >> 31 != 0 { 0x04c11db7 } else { 0 }; }
    }
    crc
}

fn release_file(project: &Path, path: &Path) -> Result {
    let path = path.canonicalize()?;
    require(path.starts_with(project) && path.is_file(), "backing file is outside disposable test project")?;
    let bytes = fs::read(&path)?;
    fs::write(&path, b"Windows audio release probe")?;
    fs::remove_file(&path)?;
    fs::write(&path, bytes)?;
    Ok(())
}

fn flip_crc(project: &Path, stream: &AudioUeStream) -> Result<u64> {
    let path = stream.path.canonicalize()?;
    require(path.starts_with(project) && stream.bytes <= 1_048_576, "CRC injection requires the small disposable Vorbis stream")?;
    let mut file = fs::OpenOptions::new().read(true).write(true).open(path)?;
    file.seek(SeekFrom::Start(stream.offset))?;
    let mut data = vec![0; stream.bytes as usize];
    file.read_exact(&mut data)?;
    let (page, _, _, _) = ogg_pages(&data)?.into_iter()
        .find(|(_, _, _, granule)| (480_000..720_000).contains(granule)).ok_or("no interior Ogg page past initial prefetch")?;
    let crc_byte = page + 22;
    let offset = stream.offset + crc_byte as u64;
    file.seek(SeekFrom::Start(offset))?;
    file.write_all(&[data[crc_byte] ^ 1])?;
    file.sync_data()?;
    Ok(offset)
}

fn assert_geometry(tree: &UiTree, panel: &str, width: f32) -> Result {
    let (root, parent) = tree.iter().find(|(_, node)| node.name == panel).ok_or_else(|| format!("missing {panel}"))?;
    let left = parent.computed_rect.x;
    let right = left + width;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let node = tree.get(id).ok_or("stale layout node")?;
        if node.name.starts_with("Audio") || node.name.starts_with("Fold_Audio") || node.name.starts_with("Slider_Audio") {
            let rect = node.computed_rect;
            require(rect.x >= left - 0.5 && rect.x + rect.width <= right + 0.5, format!("{} overflows {width}px panel", node.name))?;
        }
        let children: Vec<_> = node.children.iter().filter_map(|&child| tree.get(child))
            .filter(|node| node.style.absolute_pos.is_none())
            .filter(|node| node.name.starts_with("Audio") || node.name.starts_with("Fold_Audio") || node.name.starts_with("Slider_Audio"))
            .collect();
        for (index, first) in children.iter().enumerate() {
            let a = first.computed_rect;
            for second in &children[index + 1..] {
                let b = second.computed_rect;
                let x = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
                let y = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
                require(x <= 0.5 || y <= 0.5, format!("{} overlaps {} at {width}px", first.name, second.name))?;
            }
        }
        stack.extend(node.children.iter().copied());
    }
    Ok(())
}
