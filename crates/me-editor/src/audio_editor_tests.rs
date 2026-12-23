use super::*;
use crate::{control_actions::{click_asset, handle_unity_command}, controls::EditorInputController, controls_ctx::find_named_rect, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}};
use me_ecs::LocalTransform;
use me_ui::UiTree;
use std::cell::RefCell;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

#[derive(Default)]
struct Fixture {
    voice: RefCell<Option<(Owner, Voice)>>,
    lifecycle: RefCell<Vec<Lifecycle>>,
    bus: RefCell<[BusView; 4]>,
}

struct TestHost;
static ADAPTER: TestHost = TestHost;

fn fixture(app: &App) -> &Fixture { app.world.get_non_send::<Fixture>().unwrap() }

impl AudioHost for TestHost {
    fn asset(&self, _: &App, _: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
        if path.ends_with("broken.wav") { return Err(ImportError { message: "Corrupt WAV".into(), retained_cook: false }); }
        Ok(AssetInfo {
            guid: AssetGuid::from_hash(path.to_string_lossy().as_bytes()),
            settings: ImportSettings { load_type: LoadType::Streaming, force_to_mono: false, preload: true },
            clip: ClipInfo { codec: "Ogg Vorbis I".into(), channels: 2, sample_rate: 48000, frames: 3_072_000, peak_dbfs: -3.01, payload_bytes: 1024, peaks: [0.4; 64] },
        })
    }
    fn audio_assets(&self, app: &App, root: &Path) -> Vec<(PathBuf, AssetGuid)> {
        let path = root.join("assets/stream.ogg");
        vec![(path.clone(), self.asset(app, root, &path).unwrap().guid)]
    }
    fn import(&self, app: &mut App, root: &Path, path: &Path, settings: Option<ImportSettings>) -> Result<AssetInfo, ImportError> {
        let mut asset = self.asset(app, root, path)?;
        if let Some(settings) = settings { asset.settings = settings; }
        Ok(asset)
    }
    fn source(&self, app: &App, entity: Entity) -> Option<Source> {
        app.world.get::<me_audio::AudioSource>(entity)?;
        // Use an existing transactional field to exercise Editor commit/undo on the pre-audio-scene baseline.
        let volume = app.world.get::<LocalTransform>(entity)?.translation[0];
        Some(Source { clip: Clip::BuiltIn("chime"), volume, ..Source::default() })
    }
    fn plan(&self, app: &App, label: &str, edit: Mutation) -> Option<TransactionBatch> {
        let Mutation::Source(entity, Some(source)) = edit else { return None };
        let mut transform = *app.world.get::<LocalTransform>(entity)?;
        transform.translation[0] = source.volume;
        Some(TransactionBatch {
            label: label.into(),
            ops: vec![me_scene::SceneOp::SetTransform { entity_bits: entity.to_bits(), translation: transform.translation, rotation: transform.rotation, scale: transform.scale }],
        })
    }
    fn live_source(&self, app: &mut App, entity: Entity, source: Source) { app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = source.volume; }
    fn voice(&self, app: &App, owner: &Owner) -> Voice {
        fixture(app).voice.borrow().as_ref().filter(|(key, _)| key == owner).map_or_else(Voice::default, |(_, voice)| voice.clone())
    }
    fn transport(&self, app: &mut App, _: &Path, owner: &Owner, action: Transport) -> Result<(), String> {
        let mut slot = fixture(app).voice.borrow_mut();
        match action {
            Transport::Play => { *slot = Some((owner.clone(), Voice { playback: Playback::Playing, ..Default::default() })); }
            Transport::Stop if slot.as_ref().is_some_and(|(key, _)| key == owner) => { slot.take(); }
            _ if let Some((key, voice)) = &mut *slot && key == owner => match action {
                Transport::Seek(frame) => voice.frame = frame,
                Transport::Pause => voice.playback = Playback::Paused,
                Transport::Resume => voice.playback = Playback::Playing,
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
    fn lifecycle(&self, app: &mut App, action: Lifecycle) {
        let fixture = fixture(app);
        fixture.lifecycle.borrow_mut().push(action);
        if matches!(action, Lifecycle::StopPreview | Lifecycle::SceneChanging | Lifecycle::ExitPlay) { fixture.voice.borrow_mut().take(); }
    }
    fn bus(&self, app: &App, bus: Bus) -> BusView { fixture(app).bus.borrow()[bus as usize] }
    fn set_bus(&self, app: &mut App, bus: Bus, view: BusView) { fixture(app).bus.borrow_mut()[bus as usize] = view; }
    fn device_status(&self, _: &App) -> Option<&'static str> { Some("Mock 48kHz (No Device)") }
    fn retry_device(&self, _: &mut App) {}
}

fn setup() -> (EditorState, App, Entity) {
    let mut app = crate::build_editor_app(true);
    app.world.insert_non_send(Fixture::default());
    app.world.insert_non_send(Host(&ADAPTER));
    let mut state = EditorState::default();
    state.select_by_name(&mut app, "HeroSphere");
    let entity = state.selected.unwrap();
    app.world.entity_mut(entity).insert((me_audio::AudioSource::default(), me_audio::AudioListener::default()));
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = 1.0;
    app.world.insert_resource(me_scene::TransactionLog::default());
    state.focus_panel = FocusPanel::Inspector;
    (state, app, entity)
}

fn build_inspector(app: &App, state: &EditorState, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, app, state, 200.0, height);
    tree.set_root(root);
    tree.compute_layout(200.0, height);
    input::remember_geometry(state, &tree);
    tree
}

fn mixer_tree(app: &App, state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("Mixer", me_ui::WidgetKind::Panel, me_ui::UiStyle { width: Some(200.0), ..Default::default() });
    ui::build_mixer(&mut tree, app, state, root, 200.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 660.0);
    input::remember_geometry(state, &tree);
    tree
}

fn apply(id: &str, state: &mut EditorState, app: &mut App) { assert!(handle_unity_command(id, state, app, None), "{id}"); }

fn center(tree: &UiTree, id: &str) -> [f32; 2] {
    let r = find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    [r.x + r.width * 0.5, r.y + r.height * 0.5]
}

fn pointer(input: &mut EditorInputController, tree: &UiTree, state: &mut EditorState, app: &mut App, phase: ElementState, point: [f32; 2]) {
    input.cursor_px = point;
    input.handle_mouse_button(MouseButton::Left, phase, tree, state, app, None);
}

fn assert_geometry(tree: &UiTree, id: &str, min: f32, panel: f32) {
    let node = tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing {id}")).1;
    let r = node.computed_rect;
    assert!(r.width >= min && r.x >= -0.5 && r.x + r.width <= panel + 0.5, "{id} {r:?}");
}

#[test]
fn audio_editor_200px_uistree_and_narrow_game_toolbar() {
    let (mut state, mut app, _) = setup();
    state.audio.mixer_open = true;
    let tree = build_inspector(&app, &state, 1800.0);
    for id in ["AudioEdit_Priority", "AudioEdit_Volume", "AudioEdit_Pitch", "AudioEdit_MinDist", "AudioEdit_MaxDist"] {
        assert_geometry(&tree, id, 64.0, 200.0);
    }
    for id in ["Slider_AudioPriority", "Slider_AudioVol", "Slider_AudioPitch", "AudioSrcPreviewScrub"] {
        assert_geometry(&tree, id, 172.0, 200.0);
    }
    for id in ["Fold_Audio", "Fold_AudioLst", "Fold_AudioMixer", "AudioClipPickBtn", "AudioOutputGroupPickBtn", "OpenMixerPanelBtn"] {
        assert_geometry(&tree, id, 1.0, 200.0);
    }
    assert!(find_named_rect(&tree, "AudioEdit_Volume").unwrap().y + 24.0 <= find_named_rect(&tree, "Slider_AudioVol").unwrap().y);
    let mixer = mixer_tree(&app, &state);
    for bus in ["Master", "Music", "Sfx", "Ui"] {
        assert_geometry(&mixer, &format!("AudioEdit_BusGain_{bus}"), 64.0, 200.0);
        assert_geometry(&mixer, &format!("Slider_AudioBus_{bus}"), 172.0, 200.0);
    }
    state.focus_panel = FocusPanel::Project;
    let clip = state.project_root.join("assets/stream.ogg");
    click_asset(&mut state, clip, false, false, &mut app, None);
    let tree = build_inspector(&app, &state, 660.0);
    assert_geometry(&tree, "AudioAssetWaveBar", 172.0, 200.0);
    let wave = find_named_rect(&tree, "AudioAssetWaveBar").unwrap();
    assert_eq!(wave.height, 48.0);
    let columns: Vec<_> = tree.iter().filter(|(_, node)| node.name.starts_with("AudioAssetWaveBar::peak")).collect();
    assert_eq!(columns.len(), 64);
    assert!(columns.iter().all(|(_, node)| node.style.corner_radius == 0.0 && node.computed_rect.width <= 3.0));
    let head = tree.iter().find(|(_, node)| node.name == "AudioAssetWaveBar::head").unwrap().1;
    assert_eq!((head.computed_rect.width, head.style.corner_radius), (2.0, 0.0));
    let mut game = UiTree::new();
    let root = crate::viewport_tabs::build_game_toolbar(&mut game, &state, crate::game_input::GamePixelStatus::Disabled, 220.0, 0, false);
    game.set_root(root);
    game.compute_layout(220.0, 32.0);
    let mute = find_named_rect(&game, "GameMuteBtn").unwrap();
    assert_eq!((mute.width, mute.height), (22.0, 22.0));
    assert!(mute.x + mute.width <= 220.5);
}

#[test]
fn audio_drop_feedback_rejects_locked_or_paused_sources() {
    let (mut state, mut app, entity) = setup();
    let tree = build_inspector(&app, &state, 660.0);
    state.insp_scroll = (center(&tree, "AudioClipPickBtn")[1] - 150.0).max(0.0);
    let tree = build_inspector(&app, &state, 660.0);
    let point = center(&tree, "AudioClipPickBtn");
    let path = state.project_root.join("assets/stream.ogg");
    for (locked, paused) in [(true, false), (false, true), (false, false)] {
        if locked { state.locked_entities.insert(entity.to_bits()); } else { state.locked_entities.clear(); }
        state.is_paused = paused;
        let allowed = !locked && !paused;
        input::hover_drop(&tree, point, &mut state, &app, &path);
        assert_eq!(state.audio.drop_feedback, Some(("AudioClipPickBtn".into(), allowed)));
        assert_eq!(input::drop_asset(&tree, point, &mut state, &mut app, &path), allowed);
    }
}

#[test]
fn audio_drop_failure_keeps_the_current_preview_and_selection() {
    let (mut state, mut app, entity) = setup();
    state.audio.preview_owner = Some(Owner::Source(entity));
    app.world.remove_resource::<me_scene::TransactionLog>();
    let path = state.project_root.join("assets/stream.ogg");
    for target in [Some(entity), None] {
        assert!(!actions::drop_audio_asset(&mut state, &mut app, actions::DropAudioAsset { path: &path, entity: target, position: [0.0; 3] }));
        assert_eq!(state.audio.preview_owner, Some(Owner::Source(entity)));
        assert_eq!(state.selected, Some(entity));
    }
}

#[test]
fn audio_drag_cancels_when_the_owner_becomes_locked() {
    let (mut state, mut app, entity) = setup();
    let tree = build_inspector(&app, &state, 660.0);
    let rect = find_named_rect(&tree, "Slider_AudioVol").unwrap();
    assert!(input::begin_drag("Slider_AudioVol", rect, rect.x, &mut state, &mut app));
    assert_eq!(actions::source(&app, entity).unwrap().volume, 0.0);
    state.locked_entities.insert(entity.to_bits());
    assert!(input::finish_drag(&mut state, &mut app, rect.x + rect.width));
    assert_eq!(actions::source(&app, entity).unwrap().volume, 1.0);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
}

#[test]
fn audio_editor_import_draft_preview_and_lifecycle_actions() {
    let (mut state, mut app, entity) = setup();
    state.focus_panel = FocusPanel::Project;
    let clip = state.project_root.join("assets/stream.ogg");
    click_asset(&mut state, clip.clone(), false, false, &mut app, None);
    apply("AudioImportForceMonoToggle", &mut state, &mut app);
    let broken = state.project_root.join("assets/broken.wav");
    click_asset(&mut state, broken, false, false, &mut app, None);
    assert!(state.audio.deferred.is_some());
    apply("AudioImportDirtyStayBtn", &mut state, &mut app);
    assert!(state.audio.draft.as_ref().unwrap().dirty());
    apply("AudioImportRevertBtn", &mut state, &mut app);
    assert!(!state.audio.draft.as_ref().unwrap().dirty());
    apply("AudioAssetPreviewPlayPauseBtn", &mut state, &mut app);
    let asset = Owner::Asset(clip);
    let tree = build_inspector(&app, &state, 660.0);
    let bar = find_named_rect(&tree, "AudioAssetWaveBar").unwrap();
    let mut controls = EditorInputController::default();
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, [bar.x + bar.width * 0.25, bar.y + 4.0]);
    assert_eq!(ADAPTER.voice(&app, &asset).frame, 768000);
    controls.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert_eq!(ADAPTER.voice(&app, &asset).frame, 0);
    actions::select(&mut state, &mut app, Some(entity), FocusPanel::Inspector);
    assert!(fixture(&app).voice.borrow().is_none());
    apply("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
    assert_eq!(fixture(&app).voice.borrow().as_ref().unwrap().0, Owner::Source(entity));
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    state.enter_play_mode(&mut app);
    assert!(fixture(&app).voice.borrow().is_none());
    state.toggle_audio_pause(&mut app);
    state.step_play_frame(&mut app);
    state.exit_play_mode(&mut app);
    let actions = fixture(&app).lifecycle.borrow();
    assert!(actions.windows(2).any(|pair| matches!(pair, [Lifecycle::BeforeStep, Lifecycle::AfterStep])));
    assert!(actions.iter().any(|action| matches!(action, Lifecycle::ExitPlay)));
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
}

#[test]
fn audio_editor_tab_respects_inspector_focus() {
    let (mut state, mut app, _) = setup();
    state.focus_panel = FocusPanel::Inspector;
    let _ = build_inspector(&app, &state, 660.0);
    let tab = EditorKeyInput { code: Some(KeyCode::Tab), pressed: true, repeat: false, text: None };
    assert!(!input::key(&mut state, &mut app, tab, [false; 3]));
    state.audio.keyboard = Some("Slider_AudioVol".into());
    assert!(input::key(&mut state, &mut app, tab, [false; 3]));
    assert_ne!(state.audio.keyboard.as_deref(), Some("Slider_AudioVol"));
}

#[test]
fn audio_editor_slider_is_one_undo_and_escape_reverts() {
    let (mut state, mut app, entity) = setup();
    let tree = build_inspector(&app, &state, 660.0);
    state.insp_scroll = (find_named_rect(&tree, "Slider_AudioVol").unwrap().y - 150.0).max(0.0);
    let tree = build_inspector(&app, &state, 660.0);
    let rect = find_named_rect(&tree, "Slider_AudioVol").unwrap();
    assert_eq!(crate::controls::hover_name(&tree, rect.x + 3.0, rect.y + 4.0), "Slider_AudioVol");
    let mut controls = EditorInputController::default();
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, [rect.x + 3.0, rect.y + 4.0]);
    for i in 1..=10 {
        controls.handle_cursor_moved(rect.x + rect.width * i as f32 / 10.0, rect.y + 4.0, Some(&tree), &mut state, &mut app);
    }
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Released, [rect.x + rect.width, rect.y + 4.0]);
    assert_eq!(ADAPTER.source(&app, entity).unwrap().volume, 2.0);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);
    state.undo(&mut app).unwrap();
    assert_eq!(ADAPTER.source(&app, entity).unwrap().volume, 1.0);
    let position = center(&tree, "Slider_AudioVol");
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, position);
    controls.handle_cursor_moved(rect.x, rect.y, Some(&tree), &mut state, &mut app);
    controls.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert_eq!(ADAPTER.source(&app, entity).unwrap().volume, 1.0);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
}

#[test]
fn audio_editor_number_focus_and_non_destructive_mixer() {
    let (mut state, mut app, entity) = setup();
    state.audio.mixer_open = true;
    let tree = build_inspector(&app, &state, 660.0);
    state.insp_scroll = (center(&tree, "AudioEdit_Volume")[1] - 150.0).max(0.0);
    let tree = build_inspector(&app, &state, 660.0);
    let [x, y] = center(&tree, "AudioEdit_Volume");
    assert_eq!(crate::controls::hover_name(&tree, x, y), "AudioEdit_Volume");
    let mut controls = EditorInputController::default();
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, [x, y]);
    let key = |ctrl: &mut EditorInputController, state: &mut EditorState, app: &mut App, code, text| {
        ctrl.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text }, state, app, None);
    };
    key(&mut controls, &mut state, &mut app, KeyCode::KeyA, Some("abc"));
    key(&mut controls, &mut state, &mut app, KeyCode::Enter, None);
    assert_eq!(state.audio.number.as_ref().unwrap().text, "abc");
    assert!(!state.scene_dirty);
    key(&mut controls, &mut state, &mut app, KeyCode::Escape, None);
    assert_eq!(state.audio.number.as_ref().unwrap().text, "1.00");
    key(&mut controls, &mut state, &mut app, KeyCode::Escape, None);
    assert!(state.audio.number.is_none());
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, [x, y]);
    key(&mut controls, &mut state, &mut app, KeyCode::Digit3, Some("3.5"));
    key(&mut controls, &mut state, &mut app, KeyCode::Enter, None);
    assert_eq!(ADAPTER.source(&app, entity).unwrap().volume, 2.0);
    assert_eq!(state.audio.number.as_ref().unwrap().text, "2.00");
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);
    key(&mut controls, &mut state, &mut app, KeyCode::Escape, None);
    state.scene_dirty = false;
    apply("AudioBusMute_Sfx", &mut state, &mut app);
    let tree = build_inspector(&app, &state, 660.0);
    state.insp_scroll = (state.insp_scroll + center(&tree, "Slider_AudioBus_Music")[1] - 300.0).max(0.0);
    let tree = build_inspector(&app, &state, 660.0);
    assert_eq!(tree.iter().filter(|(_, node)| node.name == "OpenMixerPanelBtn").count(), 1);
    let rect = find_named_rect(&tree, "Slider_AudioBus_Music").unwrap();
    let x = rect.x + rect.width / 4.0;
    assert_eq!(crate::controls::hover_name(&tree, x, rect.y + 4.0), "Slider_AudioBus_Music");
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, [x, rect.y + 4.0]);
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Released, [x, rect.y + 4.0]);
    apply("GameMuteBtn", &mut state, &mut app);
    assert!(state.game_mute_audio);
    apply("GameMuteBtn", &mut state, &mut app);
    assert!(!state.game_mute_audio);
    assert_eq!(ADAPTER.bus(&app, Bus::Music).gain, 0.5);
    assert!(ADAPTER.bus(&app, Bus::Sfx).muted);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);
    assert!(!state.scene_dirty);
}
