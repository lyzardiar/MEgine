//! No-window mixer authoring and production PCM verification.

use crate::{audio_mixer_actions::MixerEditor, audio_mixer_input as input, controls_ctx::hover_name, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}};
use me_app::App;
use me_audio::{AudioEngine, AudioSource, MixerCurve};
use me_ecs::Entity;
use me_project::audio_mixer::{MixerGroupId, PROJECT_AUDIO_MIXER_REL_PATH};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicUsize, Ordering}}};
use winit::keyboard::KeyCode;

type Result<T = ()> = std::result::Result<T, String>;
const STEP: usize = 800;
const MASTER: MixerGroupId = MixerGroupId::MASTER;
const SFX: MixerGroupId = MixerGroupId::SFX;
const MUSIC: MixerGroupId = MixerGroupId::MUSIC;

#[path = "headless_audio_mixer_audition.rs"]
mod audition;
#[path = "headless_audio_mixer_capture.rs"]
mod capture;
#[path = "headless_audio_mixer_stream.rs"]
mod stream;

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-audio-mixer")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-audio-mixer requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected --verify-audio-mixer <dir>")?;
        let project = args.iter().position(|arg| arg == "--project").and_then(|index| args.get(index + 1))
            .map(PathBuf::from).unwrap_or_else(|| "assets/audio-mixer-snapshots".into());
        let output = PathBuf::from(output);
        std::thread::Builder::new().name("audio-mixer-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&project, &output)).map_err(err)?.join().map_err(|_| "mixer probe panicked")?
    })())
}

fn verify(project: &Path, output: &Path) -> Result {
    let output = std::path::absolute(output).map_err(err)?;
    let allowed = std::path::absolute("tmp/docs-artifacts").map_err(err)?;
    require(output.starts_with(&allowed) && !output.components().any(|component| component == std::path::Component::ParentDir), "output must be within tmp/docs-artifacts")?;
    fs::create_dir_all(&allowed).map_err(err)?;
    let allowed = allowed.canonicalize().map_err(err)?;
    require(allowed.starts_with(std::env::current_dir().map_err(err)?.canonicalize().map_err(err)?), "artifact root resolves outside the checkout")?;
    for parent in output.ancestors().filter(|parent| parent.exists() && *parent != allowed) {
        if parent.starts_with(Path::new("tmp/docs-artifacts")) || parent.starts_with(std::path::absolute("tmp/docs-artifacts").map_err(err)?) {
            require(parent.canonicalize().map_err(err)?.starts_with(&allowed), "artifact path escapes the evidence root")?;
        }
    }
    fs::create_dir_all(&output).map_err(err)?;
    let output = output.canonicalize().map_err(err)?;
    require(output.starts_with(&allowed), "artifact path escapes the evidence root")?;
    let source = me_project::Project::open(project).map_err(err)?;
    let stage = me_project::StagingDir::new(&output).map_err(err)?;
    let cases: [(&str, fn(&mut Editor) -> Result<Value>); 11] = [
        ("AMX-04", Editor::orphan), ("AMX-05", Editor::transport), ("AMX-08", Editor::stream),
        ("AMX-01", Editor::graph), ("AMX-02", Editor::faders), ("AMX-03", Editor::gates),
        ("AMX-06", Editor::snapshots), ("AMX-07", Editor::interrupt), ("AMX-09", Editor::restore),
        ("AMX-10", Editor::blocked), ("AMX-11", Editor::layout),
    ];
    let mut checks = serde_json::Map::new();
    let mut failures = 0;
    for (case, check) in cases {
        let result = Editor::new(&source.root, &stage.path().join(case), &output).and_then(|mut editor| check(&mut editor));
        match result {
            Ok(data) => { checks.insert(case.into(), json!({"passed": true, "evidence": data})); }
            Err(error) => { failures += 1; checks.insert(case.into(), json!({"passed": false, "error": error})); }
        }
    }
    let report = json!({"schema": 1, "host": "editor", "sample_rate": 48000, "frames_per_step": STEP, "checks": checks});
    fs::write(output.join("audio-mixer-editor.json"), serde_json::to_vec_pretty(&report).map_err(err)?).map_err(err)?;
    println!("Audio Mixer Editor: {} passed, {failures} failed", 11 - failures);
    let captures = capture::run(&source.root, &output);
    match (failures, captures) {
        (0, result) => result,
        (_, Ok(())) => Err("see audio-mixer-editor.json".into()),
        (_, Err(error)) => Err(format!("see audio-mixer-editor.json; production capture failed: {error}")),
    }
}

struct Editor {
    app: App,
    state: EditorState,
    root: PathBuf,
    output: PathBuf,
    scene: PathBuf,
}

impl Editor {
    fn new(source: &Path, root: &Path, output: &Path) -> Result<Self> {
        fn copy(source: &Path, target: &Path) -> Result {
            fs::create_dir_all(target).map_err(err)?;
            for entry in fs::read_dir(source).map_err(err)? {
                let entry = entry.map_err(err)?;
                let kind = entry.file_type().map_err(err)?;
                let dest = target.join(entry.file_name());
                if kind.is_dir() { copy(&entry.path(), &dest)?; }
                else if kind.is_file() { fs::copy(entry.path(), dest).map_err(err)?; }
            }
            Ok(())
        }
        fs::create_dir_all(root).map_err(err)?;
        for dir in ["ProjectSettings", "clips", "scenes"] { copy(&source.join(dir), &root.join(dir))?; }
        fs::copy(source.join("meproject.ron"), root.join("meproject.ron")).map_err(err)?;
        let scene = root.join("scenes/MixerVerify.mscene.ron");
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(root.into(), root.into());
        state.open_scene_document(&scene, &mut app)?;
        state.mixer.sync(&mut app)?;
        Ok(Self { app, state, root: root.into(), output: output.into(), scene })
    }

    fn command(&mut self, name: &str) -> Result {
        require(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), format!("unknown command {name}"))?;
        self.state.mixer.notice.clone().map_or(Ok(()), Err)
    }
    fn source(&mut self, name: &str) -> Result<Entity> {
        self.app.world.query::<(Entity, &me_scene::SceneName)>().iter(&self.app.world)
            .find_map(|(entity, label)| (label.0 == name).then_some(entity)).ok_or_else(|| format!("missing entity {name}"))
    }
    fn group(&self, name: &str) -> Result<MixerGroupId> {
        self.state.mixer.asset.groups.iter().find(|group| group.name == name).map(|group| group.id).ok_or_else(|| format!("missing group {name}"))
    }
    fn play(&mut self) -> Result {
        self.state.enter_play_mode(&mut self.app);
        require(self.state.is_playing, "Play failed")
    }
    fn disable_fixture_autoplay(&mut self) -> Result {
        for name in ["Weapons", "Music"] {
            let entity = self.source(name)?;
            self.app.world.get_mut::<AudioSource>(entity).ok_or("missing fixture AudioSource")?.play_on_awake = false;
        }
        Ok(())
    }
    fn snapshot(&mut self, name: &str, duration: usize) -> Result {
        let id = self.state.mixer.asset.snapshots.iter().find(|snap| snap.name == name).ok_or("missing snapshot")?.id;
        self.state.mixer.duration = duration;
        self.command(&format!("Btn_MixerPreviewSnap_{}", id.0))
    }
    fn gain(&mut self, id: MixerGroupId, value: f32) -> Result {
        let name = format!("MixerFader_{}", id.0);
        require(input::set_fader(&name, value * 0.5, &mut self.state, &mut self.app), "fader not routed")
    }
    fn mute(&mut self, id: MixerGroupId) -> Result { self.command(&format!("MixerMute_{}", id.0)) }
    fn start(&mut self, name: &str) -> Result<Entity> {
        let entity = self.source(name)?;
        let source = self.app.world.get::<AudioSource>(entity).ok_or("missing AudioSource")?.clone();
        self.app.world.get_non_send_mut::<AudioEngine>().unwrap().play_entity_voice(entity, &source, source.volume, 0.0).map_err(err)?;
        Ok(entity)
    }
    fn step(&mut self, count: usize) -> Result<Vec<f32>> {
        let mut samples = Vec::with_capacity(count * STEP * 2);
        self.app.world.get_non_send_mut::<AudioEngine>().unwrap().set_mock_capture_capacity(STEP + 1);
        let mut step = [0.0; STEP * 2];
        for _ in 0..count {
            self.app.tick_fixed_once();
            let frames = self.app.world.get_non_send_mut::<AudioEngine>().unwrap().drain_mock_capture(&mut step);
            require(frames == STEP, format!("expected {STEP} captured frames, got {frames}"))?;
            samples.extend(step);
        }
        Ok(samples)
    }
    fn graph(&mut self) -> Result<Value> {
        let path = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        fs::remove_file(&path).map_err(err)?;
        self.state.mixer = MixerEditor::load(&self.root);
        require(!path.exists() && !self.state.scene_dirty && self.state.mixer.legacy(), "legacy view wrote to disk")?;
        self.command("Btn_CreateAudioMixer")?;
        self.command(&format!("Btn_MixerAddChild_{}", SFX.0))?;
        let child = self.state.mixer.group;
        require(self.state.mixer.parent_reason(SFX, child) == Some("Cycle") && self.state.mixer.reparent(SFX, child).is_err(), "descendant was accepted as parent")?;
        for _ in 0..5 { self.command("Btn_MixerAddGroup")?; }
        require(self.state.mixer.add_reason(self.state.mixer.group).is_some() && self.command("Btn_MixerAddGroup").is_err(), "depth 8 was not gated")?;
        self.command("Btn_SaveAudioMixer")?;
        require(MixerEditor::load(&self.root).asset == self.state.mixer.asset, "saved graph did not reopen")?;
        Ok(json!({"groups": self.state.mixer.asset.groups.len(), "cycle": "blocked", "depth": 8, "saved": true}))
    }
    fn faders(&mut self) -> Result<Value> {
        let original = self.state.mixer.asset.clone();
        let name = format!("MixerFader_{}", MASTER.0);
        let scene_dirty = self.state.scene_dirty;
        for cancel in [true, false] {
            require(input::start_fader(&name, &mut self.state, &self.app), "fader did not capture")?;
            for gain in [0.8, 0.65, 0.5] { self.gain(MASTER, gain)?; }
            self.state.mixer.finish_drag(cancel, &mut self.app, false);
            require(self.state.mixer.can_undo() != cancel, "incorrect mixer undo depth after release or cancel")?;
        }
        self.command("MixerUndo")?;
        require(self.state.mixer.asset == original && !self.state.mixer.can_undo() && self.state.scene_dirty == scene_dirty, "drag did not undo in one entry")?;
        self.play()?;
        let first = constant(&self.step(1)?, [0.25, 0.32])?;
        self.gain(MASTER, 0.5)?;
        self.gain(SFX, 0.8)?;
        let second = constant(&self.step(1)?, [0.10, 0.16])?;
        self.start("SfxStack")?;
        let third = constant(&self.step(1)?, [0.25, 0.16])?;
        Ok(json!({"mx": "MX-01", "max_abs_error": [first, second, third], "release_undo": 1, "cancel_undo": 0}))
    }
    fn gates(&mut self) -> Result<Value> {
        self.play()?;
        self.mute(SFX)?;
        let inherited = constant(&self.step(1)?, [0.0, 0.32])?;
        self.mute(MASTER)?;
        let master = constant(&self.step(1)?, [0.0, 0.0])?;
        self.mute(MASTER)?;
        let inherited_again = constant(&self.step(1)?, [0.0, 0.32])?;
        self.mute(SFX)?;
        let weapons = self.group("Weapons")?;
        self.command(&format!("MixerSolo_{}", weapons.0))?;
        self.start("SfxStack")?;
        let solo = constant(&self.step(1)?, [0.25, 0.0])?;
        self.command("GameMuteBtn")?;
        let game = constant(&self.step(1)?, [0.0, 0.0])?;
        Ok(json!({"mx": "MX-02", "max_abs_error": [inherited, master, inherited_again, solo, game]}))
    }
    fn orphan(&mut self) -> Result<Value> {
        let entity = self.source("MissingGroup")?;
        let legacy = self.source("LegacySfx")?;
        let id = self.group("Weapons")?;
        let binding = |editor: &Self, entity| editor.app.world.get::<AudioSource>(entity).and_then(|source| source.output_group.clone());
        let undo_depth = |editor: &Self| editor.app.world.resource::<me_scene::TransactionLog>().undo_len();
        let orphan_card = |editor: &Self, entity| {
            let mut tree = UiTree::new();
            let parent = crate::state::audio::importer_ui::column(&mut tree, "RouteProbe", 200.0, 8.0);
            crate::inspector_audio_routing::build(&mut tree, &editor.app, &editor.state, parent, entity, 184.0);
            tree.iter().any(|(_, node)| node.name == "AudioOrphanGroupCard")
        };
        let original = binding(self, entity);
        require(original.is_some() && orphan_card(self, entity), "scene migration lost orphan ID or fallback diagnostic")?;
        require(binding(self, legacy).is_none() && !orphan_card(self, legacy), "legacy source acquired a binding or fallback diagnostic")?;
        let scene_depth = undo_depth(self);
        self.state.selected = Some(entity);
        self.command("Btn_AudioRelinkGroup")?;
        self.command(&format!("AudioGroupPick_{}", id.0))?;
        require(binding(self, entity).is_some_and(|group| group.id == id) && !orphan_card(self, entity) && undo_depth(self) == scene_depth + 1 && !self.state.mixer.can_undo() && !self.state.mixer.dirty(), "relink did not clear the card and add exactly one scene entry")?;
        require(self.state.undo(&mut self.app).is_some(), "scene undo unavailable")?;
        require(binding(self, entity) == original && orphan_card(self, entity) && undo_depth(self) == scene_depth, "scene undo lost orphan ID or fallback diagnostic")?;
        self.state.selected = Some(entity);
        self.command("Btn_AudioRelinkGroup")?;
        self.command(&format!("AudioGroupPick_{}", id.0))?;
        self.state.save_current_scene(&mut self.app);
        require(!self.state.scene_dirty, "scene save failed")?;
        self.state.open_scene_document(&self.scene, &mut self.app)?;
        let entity = self.source("MissingGroup")?;
        require(binding(self, entity).is_some_and(|group| group.id == id), "scene reopen lost output binding")?;
        let weapons = self.source("Weapons")?;
        let scene_depth = undo_depth(self);
        self.command(&format!("Btn_MixerDeleteGroup_{}", id.0))?;
        self.command("MixerConfirmDelete")?;
        require(self.state.mixer.group(id).is_none() && binding(self, weapons).is_some_and(|group| group.id == id) && orphan_card(self, weapons), "deletion damaged authored binding or hid fallback diagnostic")?;
        self.command("MixerUndo")?;
        require(self.state.mixer.group(id).is_some() && !orphan_card(self, weapons) && !self.state.mixer.can_undo() && undo_depth(self) == scene_depth, "single mixer undo did not reconnect independently of scene history")?;
        self.app.world.get_mut::<AudioSource>(entity).unwrap().output_group = original;
        self.disable_fixture_autoplay()?;
        self.play()?;
        self.app.world.get_non_send_mut::<AudioEngine>().unwrap().stop_all_voices();
        self.app.tick_fixed_once();
        self.gain(MASTER, 0.5)?;
        self.gain(SFX, 0.4)?;
        let warnings = MixerOrphanWarnings::default();
        let _trace = tracing::subscriber::set_default(warnings.clone());
        self.start("LegacySfx")?;
        self.start("MissingGroup")?;
        let first = constant(&self.step(1)?, [0.10, 0.20])?;
        self.app.world.get_non_send_mut::<AudioEngine>().unwrap().stop_all_voices();
        let clip = self.app.world.get::<AudioSource>(weapons).unwrap().clip.clone();
        self.app.world.get_mut::<AudioSource>(entity).unwrap().clip = clip;
        self.start("LegacySfx")?;
        self.start("MissingGroup")?;
        self.mute(SFX)?;
        let second = constant(&self.step(1)?, [0.25, 0.0])?;
        let warning_count = warnings.0.load(Ordering::Relaxed);
        require(warning_count == 1, format!("expected one orphan WARN, observed {warning_count}"))?;
        Ok(json!({"mx": "MX-03", "relinked": true, "undo_reconnected": true, "binding_saved_and_reopened": true, "orphan_warnings": warning_count, "max_abs_error": [first, second]}))
    }
    fn snapshots(&mut self) -> Result<Value> {
        self.command("Btn_MixerAddSnapshot")?;
        let selected = self.state.mixer.selected;
        self.gain(MUSIC, 0.42)?;
        require(self.state.mixer.selected_snapshot().overrides.contains_key(&MUSIC), "no sparse override")?;
        self.command(&format!("Btn_SnapClearOverride_{}", MUSIC.0))?;
        require(!self.state.mixer.selected_snapshot().overrides.contains_key(&MUSIC), "override was retained")?;
        self.command("MixerDeleteSnapshot")?;
        require(!self.state.mixer.asset.snapshots.iter().any(|snap| snap.id == selected), "snapshot was retained")?;
        self.play()?;
        self.snapshot("CombatFocus", 1)?;
        let data = self.step(7)?;
        let expected = [(0, [0.25, 0.32]), (1200, [0.3125, 0.265]), (2400, [0.375, 0.21]), (3600, [0.4375, 0.155]), (4800, [0.50, 0.10])];
        let checkpoints = checkpoints(&data, &expected)?;
        self.snapshot("Default", 0)?;
        let first = constant(&self.step(1)?, [0.25, 0.32])?;
        self.snapshot("CombatFocus", 0)?;
        let instant = constant(&self.step(1)?, [0.5, 0.1])?;
        self.snapshot("PauseMenu", 1)?;
        self.snapshot("Default", 0)?;
        let invalid = self.app.world.get_non_send_mut::<AudioEngine>().unwrap().transition_to_snapshot("unknown", 0.0, MixerCurve::LinearAmplitude);
        require(invalid.is_err(), "invalid snapshot was accepted")?;
        self.snapshot("PauseMenu", 0)?;
        let arbitration = constant(&self.step(1)?, [0.0, 0.1])?;
        Ok(json!({"mx": ["MX-04", "MX-08"], "checkpoints": checkpoints, "max_abs_error": [first, instant, arbitration]}))
    }

    fn interrupt(&mut self) -> Result<Value> {
        self.play()?;
        self.snapshot("CombatFocus", 1)?;
        let mut data = self.step(3)?;
        self.snapshot("PauseMenu", 1)?;
        data.extend(self.step(7)?);
        let checked = checkpoints(&data, &[(2399, [0.3749479, 0.21004584]), (2400, [0.375, 0.21]), (2401, [0.37490886, 0.20997605]), (7200, [0.0, 0.10])])?;
        let jump = data.chunks_exact(2).zip(data[2..].chunks_exact(2)).map(|(a, b)| peak(a, b)).fold(0.0, f32::max);
        require(jump <= 1.5e-4, format!("transition jump {jump} exceeds bound"))?;
        self.snapshot("Default", 1)?;
        self.step(1)?;
        self.gain(MUSIC, 0.36)?;
        let weapons = self.group("Weapons")?;
        let previous = self.app.world.get_non_send::<AudioEngine>().unwrap().mixer_group_volume(weapons).unwrap();
        self.step(2)?;
        let audio = self.app.world.get_non_send::<AudioEngine>().unwrap();
        require((audio.mixer_group_volume(MUSIC).unwrap() - 0.36).abs() < 1e-5 && audio.mixer_group_volume(weapons).unwrap() != previous, "manual override did not isolate transition")?;
        Ok(json!({"mx": "MX-05", "checkpoints": checked, "max_adjacent_jump": jump}))
    }

    fn restore(&mut self) -> Result<Value> {
        let config = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let disk = fs::read(&config).map_err(err)?;
        let author = self.state.mixer.asset.clone();
        self.play()?;
        let captured = self.step(12)?;
        let sample_error = constant(&captured, [0.25, 0.32])?;
        self.start("StreamingMusic")?;
        self.snapshot("PauseMenu", 1)?;
        self.mute(MASTER)?;
        self.step(1)?;
        self.state.exit_play_mode(&mut self.app);
        require(self.state.mixer.asset == author && !self.state.mixer.dirty() && !self.state.scene_dirty && fs::read(config).map_err(err)? == disk, "Stop did not restore author state")?;
        let stream = self.root.join("clips/bgm_pad_48k.ogg");
        let mut options = fs::OpenOptions::new();
        options.write(true);
        #[cfg(windows)] {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        drop(options.open(stream).map_err(err)?);
        self.play()?;
        let replay_error = constant(&self.step(1)?, [0.25, 0.32])?;
        write_wav(&self.output.join("editor-audio.wav"), &captured)?;
        Ok(json!({"mx": "MX-07", "frames": captured.len() / 2, "sample_error": sample_error, "replay_error": replay_error, "exclusive_open_after_stop": true}))
    }

    fn blocked(&mut self) -> Result<Value> {
        let path = self.root.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let original = fs::read_to_string(&path).map_err(err)?;
        let weapons = self.group("Weapons")?;
        let mut cyclic = self.state.mixer.asset.clone();
        cyclic.groups.iter_mut().find(|group| group.id == SFX).unwrap().output = Some(weapons);
        let cyclic = ron::to_string(&cyclic).map_err(err)?;
        for (text, corrupt) in [("invalid RON".to_owned(), true), (cyclic, true), (original.replacen("schema_version: 1", "schema_version: 99", 1), false)] {
            fs::write(&path, &text).map_err(err)?;
            self.command("MixerReload")?;
            require(!self.state.mixer.writable() && self.state.mixer.corrupt() == corrupt, "invalid mixer was writable or misclassified")?;
            let mut tree = UiTree::new();
            crate::audio_mixer_panel::build(&mut tree, &self.app, &self.state, 200.0, 1800.0);
            require(tree.iter().any(|(_, node)| node.name == "MixerBlockedBanner"), "write lock banner was missing")?;
            require(tree.iter().any(|(_, node)| node.name == "Btn_SaveAudioMixer" && !matches!(node.kind, WidgetKind::Button { .. })), "blocked save was interactive")?;
            require(tree.iter().any(|(_, node)| node.name == "MixerRecover") == corrupt, "reset action did not follow the schema write lock")?;
            require(self.command("Btn_SaveAudioMixer").is_err(), "write lock accepted direct save command")?;
            require(fs::read_to_string(&path).map_err(err)? == text, "write lock changed bad source")?;
        }
        Ok(json!({"corrupt": "write-locked", "cycle": "write-locked", "newer_schema": "write-locked"}))
    }

    fn layout(&mut self) -> Result<Value> {
        self.state.focus_panel = FocusPanel::AudioMixer;
        self.state.mixer.menu = Some("snapshots".into());
        let mut tree = UiTree::new();
        let root = crate::audio_mixer_panel::build(&mut tree, &self.app, &self.state, 200.0, 1800.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 1800.0);
        let mixer = geometry(&tree, 200.0)?;
        let audition = self.state.mixer.audition;
        for code in [KeyCode::Tab, KeyCode::ArrowDown, KeyCode::Space] {
            require(input::key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, false, false, &mut self.state, &mut self.app), "keyboard navigation was not routed")?;
        }
        require(self.state.mixer.focus.as_deref() == Some("MixerAuditionClipPick") && self.state.mixer.audition != audition, "Space did not activate the focused clip picker")?;
        self.state.mixer.focus = Some(format!("MixerFader_{}", MUSIC.0));
        let right = EditorKeyInput { code: Some(KeyCode::ArrowRight), pressed: true, repeat: false, text: None };
        require(input::key(right, false, false, &mut self.state, &mut self.app) && (self.state.mixer.values(self.state.mixer.group(MUSIC).unwrap()).0 - 0.81).abs() < 1e-5, "ArrowRight did not nudge Music gain")?;
        let entity = self.source("MissingGroup")?;
        self.state.selected = Some(entity);
        self.command("Btn_AudioRelinkGroup")?;
        let mut tree = UiTree::new();
        let root = crate::state::audio::importer_ui::column(&mut tree, "InspectorProbe", 200.0, 8.0);
        tree.set_root(root);
        crate::inspector_audio_routing::build(&mut tree, &self.app, &self.state, root, entity, 184.0);
        tree.compute_layout(200.0, 1000.0);
        let inspector = geometry(&tree, 200.0)?;
        for code in [KeyCode::Tab, KeyCode::ArrowDown, KeyCode::Space] {
            require(input::key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, false, false, &mut self.state, &mut self.app), "Inspector keyboard navigation was not routed")?;
        }
        require(self.state.mixer_group_picker.is_none() && self.app.world.get::<AudioSource>(entity).is_some_and(|source| source.output_group.is_none() && source.bus == me_audio::AudioBus::Master), "keyboard selection did not bind the focused Master row")?;
        Ok(json!({"width": 200, "net_width": 184, "mixer_buttons": mixer, "inspector_buttons": inspector, "keyboard": ["Tab", "ArrowDown", "Space", "ArrowRight"]}))
    }
}
#[derive(Clone, Default)]
struct MixerOrphanWarnings(Arc<AtomicUsize>);
impl tracing::Subscriber for MixerOrphanWarnings {
    fn enabled(&self, meta: &tracing::Metadata<'_>) -> bool { *meta.level() == tracing::Level::WARN && meta.target() == "me_audio::mixer_session" && meta.fields().field("group").is_some() }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id { tracing::span::Id::from_u64(1) }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) { if self.enabled(event.metadata()) { self.0.fetch_add(1, Ordering::Relaxed); } }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}
fn geometry(tree: &UiTree, width: f32) -> Result<usize> {
    let buttons: Vec<_> = tree.iter().filter(|(_, node)| matches!(node.kind, WidgetKind::Button { .. })).collect();
    for (index, (_, node)) in buttons.iter().enumerate() {
        let rect = node.computed_rect;
        require(rect.x >= -0.01 && rect.x + rect.width <= width + 0.01, format!("{} overflows the pane", node.name))?;
        require(hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5) == node.name, format!("{} center did not hit", node.name))?;
        require(!buttons[index + 1..].iter().any(|(_, other)| overlaps(rect, other.computed_rect)), format!("{} overlaps another control", node.name))?;
    }
    for (_, node) in tree.iter().filter(|(_, node)| node.name.contains("::") && node.computed_rect.width > 0.0 && node.computed_rect.height > 0.0) {
        if node.computed_rect.width.min(node.computed_rect.height) <= 4.0 { require(node.style.corner_radius == 0.0, format!("{} thin corner radius", node.name))?; }
    }
    Ok(buttons.len())
}
fn overlaps(a: UiRect, b: UiRect) -> bool {
    a.x + a.width > b.x + 0.01 && b.x + b.width > a.x + 0.01 && a.y + a.height > b.y + 0.01 && b.y + b.height > a.y + 0.01
}
fn err(error: impl std::fmt::Display) -> String { error.to_string() }
fn require(ok: bool, message: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(message.into()) } }
fn peak(left: &[f32], right: &[f32]) -> f32 { left.iter().zip(right).map(|(left, right)| (left - right).abs()).fold(0.0, f32::max) }
fn constant(samples: &[f32], expected: [f32; 2]) -> Result<f32> {
    let error = samples.chunks_exact(2).map(|frame| peak(frame, &expected)).fold(0.0, f32::max);
    require(error <= 1e-5, format!("expected {expected:?}; first {:?}, max error {error}", samples.get(..2)))?;
    Ok(error)
}
fn checkpoints(samples: &[f32], expected: &[(usize, [f32; 2])]) -> Result<Vec<Value>> {
    expected.iter().map(|(index, sample)| {
        let actual = &samples[*index * 2..*index * 2 + 2];
        let error = constant(actual, *sample)?;
        Ok(json!({"frame": index, "stereo": actual, "absolute_error": error}))
    }).collect()
}
fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / samples.len() as f64).sqrt() as f32
}
fn write_wav(path: &Path, samples: &[f32]) -> Result {
    let bytes = (samples.len() * size_of::<f32>()) as u32;
    let mut wav = Vec::with_capacity(bytes as usize + 44);
    wav.extend(b"RIFF");
    wav.extend((bytes + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(3u16.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(384_000u32.to_le_bytes());
    wav.extend(8u16.to_le_bytes());
    wav.extend(32u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for sample in samples { wav.extend(sample.to_le_bytes()); }
    fs::write(path, wav).map_err(err)
}
