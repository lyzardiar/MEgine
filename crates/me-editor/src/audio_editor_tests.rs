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
    blocked_add: Option<Entity>,
}

struct TestHost;
static ADAPTER: TestHost = TestHost;

fn fixture(app: &App) -> &Fixture { app.world.get_non_send::<Fixture>().unwrap() }

impl AudioHost for TestHost {
    fn asset(&self, _: &App, _: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
        if path.ends_with("broken.wav") { return Err(ImportError { message: "Corrupt WAV".into(), retained_cook: false }); }
        Ok(AssetInfo {
            backing: PathBuf::new(),
            guid: AssetGuid::from_hash(path.to_string_lossy().as_bytes()),
            settings: ImportSettings { load_type: LoadType::Streaming, force_to_mono: false, preload: true },
            clip: ClipInfo { codec: "Ogg Vorbis I".into(), source_channels: 2, channels: 2, sample_rate: 48000, frames: 3_072_000, peak_dbfs: -3.01, payload_bytes: 1024, peaks: [0.4; 64], waveform_warning: None },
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
        app.world.get::<me_audio::AudioSource>(entity).map(production::project_source)
    }
    fn plan(&self, app: &App, label: &str, edit: Mutation) -> Option<TransactionBatch> {
        if let Mutation::Source(entity, Some(_)) = &edit && fixture(app).blocked_add == Some(*entity)
            && app.world.get::<me_audio::AudioSource>(*entity).is_none() { return None; }
        production::plan(app, label, edit)
    }
    fn live_source(&self, app: &mut App, entity: Entity, source: Source) { app.world.get_mut::<me_audio::AudioSource>(entity).unwrap().volume = source.volume; }
    fn voice(&self, app: &App, owner: &Owner) -> Voice {
        fixture(app).voice.borrow().as_ref().filter(|(key, _)| key == owner).map_or_else(Voice::default, |(_, voice)| voice.clone())
    }
    fn transport(&self, app: &mut App, _: &Path, owner: &Owner, action: Transport) -> Result<(), String> {
        let mut slot = fixture(app).voice.borrow_mut();
        match action {
            Transport::Play { .. } => { *slot = Some((owner.clone(), Voice { playback: Playback::Playing, ..Default::default() })); }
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
    let source = me_audio::AudioSource { clip: me_audio::AudioClipRef::BuiltIn("chime".into()), volume: 1.0, ..Default::default() };
    app.world.entity_mut(entity).insert((source, me_audio::AudioListener::default()));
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

fn build_profiler_buses(app: &App, state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = importer_ui::column(&mut tree, "AudioProfiler", 200.0, 0.0);
    ui::profiler(&mut tree, app, state, root, 200.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 660.0);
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

#[test]
fn audio_add_routes_locked_inspector_and_component_menu_with_and_without_host() {
    use crate::state::OpenMenu;
    use me_audio::{AudioListener, AudioSource};
    for hosted in [false, true] {
        let mut app = crate::build_editor_app(true);
        if !hosted { app.world.remove_non_send::<Host>().unwrap(); }
        let mut state = EditorState::default();
        state.select_by_name(&mut app, "HeroSphere");
        let selected = state.selected.unwrap();
        let target = app.world.spawn((me_scene::SceneName("Pinned".into()), LocalTransform::default())).id();
        app.world.entity_mut(selected).insert(AudioSource { volume: 0.375, ..Default::default() });
        app.world.entity_mut(target).insert(AudioListener { enabled: false });
        state.inspector_locked = true;
        state.locked_entity = Some(target);
        let depth = |app: &App| app.world.resource::<me_scene::TransactionLog>().undo_len();
        let before = depth(&app);
        state.open_menu = OpenMenu::AddComponent;
        crate::component_search::reset(&mut state);
        apply("AddComp_AudioSrc", &mut state, &mut app);
        assert!(app.world.get::<AudioSource>(target).is_some());
        assert_eq!(app.world.get::<AudioSource>(selected).unwrap().volume, 0.375);
        assert_eq!(depth(&app), before + 1);
        assert_eq!(state.undo(&mut app).as_deref(), Some("Add Audio Source"));
        assert!(app.world.get::<AudioSource>(target).is_none());
        assert_eq!(state.redo(&mut app).as_deref(), Some("Add Audio Source"));
        app.world.get_mut::<AudioSource>(target).unwrap().volume = 0.625;
        apply("AddComp_AudioSrc", &mut state, &mut app);
        apply("AddComp_AudioLst", &mut state, &mut app);
        assert_eq!(app.world.get::<AudioSource>(target).unwrap().volume, 0.625);
        assert!(!app.world.get::<AudioListener>(target).unwrap().enabled);
        assert_eq!(depth(&app), before + 1);
        state.open_menu = OpenMenu::Component;
        apply("AddComp_AudioLst", &mut state, &mut app);
        assert!(app.world.get::<AudioListener>(selected).unwrap().enabled);
        assert_eq!(depth(&app), before + 2);
        assert_eq!(state.undo(&mut app).as_deref(), Some("Add Audio Listener"));
        assert!(app.world.get::<AudioListener>(selected).is_none());
        assert!(!app.world.get::<AudioListener>(target).unwrap().enabled);
    }
}

#[test]
fn audio_add_rejects_stale_target_play_and_lock_without_dirtying_unhosted_scene() {
    use crate::state::OpenMenu;
    let mut app = crate::build_editor_app(true);
    app.world.remove_non_send::<Host>().unwrap();
    let mut state = EditorState::default();
    state.select_by_name(&mut app, "HeroSphere");
    let first = state.selected.unwrap();
    let second = app.world.spawn((me_scene::SceneName("Other".into()), LocalTransform::default())).id();
    let depth = app.world.resource::<me_scene::TransactionLog>().undo_len();
    state.scene_dirty = false;
    state.open_menu = OpenMenu::AddComponent;
    crate::component_search::reset(&mut state);
    state.selected = Some(second);
    apply("AddComp_AudioSrc", &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert!(app.world.get::<me_audio::AudioSource>(second).is_none());
    state.locked_entities.insert(second.to_bits());
    state.open_menu = OpenMenu::Component;
    apply("AddComp_AudioLst", &mut state, &mut app);
    state.locked_entities.clear();
    state.is_playing = true;
    state.add_component_selected(&mut app, "audio_source");
    state.is_playing = false;
    for entity in [first, second] {
        assert!(app.world.get::<me_audio::AudioSource>(entity).is_none());
        assert!(app.world.get::<me_audio::AudioListener>(entity).is_none());
    }
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), depth);
    assert!(!state.scene_dirty);
}

#[test]
fn audio_add_multi_selection_commits_only_after_every_host_plan_succeeds() {
    use crate::state::OpenMenu;
    use me_audio::AudioSource;
    let (mut state, mut app, existing) = setup();
    let first = app.world.spawn((me_scene::SceneName("First audio target".into()), LocalTransform::IDENTITY)).id();
    let second = app.world.spawn((me_scene::SceneName("Second audio target".into()), LocalTransform::IDENTITY)).id();
    state.select_entities(crate::selection::Selection::group(vec![first, existing, second]), &app);
    app.world.get_mut::<AudioSource>(existing).unwrap().volume = 0.375;
    app.world.get_non_send_mut::<Fixture>().unwrap().blocked_add = Some(second);
    state.fold_audio = true;
    state.scene_dirty = false;
    state.open_menu = OpenMenu::Component;
    apply("AddComp_AudioSrc", &mut state, &mut app);
    assert!(app.world.get::<AudioSource>(first).is_none());
    assert!(app.world.get::<AudioSource>(second).is_none());
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    assert!(!state.scene_dirty);
    assert!(state.fold_audio);

    app.world.get_non_send_mut::<Fixture>().unwrap().blocked_add = None;
    state.open_menu = OpenMenu::Component;
    apply("AddComp_AudioSrc", &mut state, &mut app);
    assert!(app.world.get::<AudioSource>(first).is_some());
    assert!(app.world.get::<AudioSource>(second).is_some());
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);
    assert!(!state.fold_audio);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Add Audio Source"));
    assert!(app.world.get::<AudioSource>(first).is_none());
    assert!(app.world.get::<AudioSource>(second).is_none());
    assert_eq!(app.world.get::<AudioSource>(existing).unwrap().volume, 0.375);
    assert_eq!(state.redo(&mut app).as_deref(), Some("Add Audio Source"));
    assert!(app.world.get::<AudioSource>(first).is_some());
    assert!(app.world.get::<AudioSource>(second).is_some());
}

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
    for id in ["Slider_AudioPriority", "Slider_AudioVol", "Slider_AudioPitch", "AudioSrcPreviewScrub", "OpenMixerPanelBtn"] {
        assert_geometry(&tree, id, 172.0, 200.0);
    }
    let buses = build_profiler_buses(&app, &state);
    for name in ["Master", "Music", "Sfx", "Ui"] {
        assert_geometry(&buses, &format!("AudioEdit_BusGain_{name}"), 64.0, 200.0);
        assert_geometry(&buses, &format!("Slider_AudioBus_{name}"), 172.0, 200.0);
    }
    for id in ["Fold_Audio", "Fold_AudioLst", "Fold_AudioMixer", "AudioClipPickBtn", "AudioOutputGroupPickBtn"] {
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

fn drop_project(state: &mut EditorState) -> me_project::StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&base).unwrap();
    let project = me_project::StagingDir::new(&base).unwrap();
    state.project_root = project.path().canonicalize().unwrap();
    state.assets_root = state.project_root.join("assets");
    std::fs::create_dir(&state.assets_root).unwrap();
    // Hover reads the container header. The test host supplies the import metadata.
    std::fs::write(state.assets_root.join("stream.ogg"), b"OggS\0\0\0\0\0\0\0\0").unwrap();
    project
}

#[test]
fn audio_drop_feedback_rejects_locked_or_paused_sources() {
    let (mut state, mut app, entity) = setup();
    let _project = drop_project(&mut state);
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
        assert_eq!(matches!(actions::source(&app, entity).unwrap().clip, Clip::Asset { .. }), allowed);
    }
    state.undo(&mut app).unwrap();
    assert_eq!(actions::source(&app, entity).unwrap().clip, Clip::BuiltIn("chime"));
}

#[test]
fn audio_drop_failure_keeps_the_current_preview_and_selection() {
    let (mut state, mut app, entity) = setup();
    let _project = drop_project(&mut state);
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
    assert!(ADAPTER.source(&app, entity).unwrap().volume < 0.1, "Volume press must start a live edit");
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
    // Use the same narrow, scrolled Inspector as the adjacent slider test.
    let tree = build_inspector(&app, &state, 660.0);
    state.insp_scroll = (find_named_rect(&tree, "AudioEdit_Volume").unwrap().y - 150.0).max(0.0);
    let tree = build_inspector(&app, &state, 660.0);
    let point = center(&tree, "AudioEdit_Volume");
    assert_eq!(crate::controls::hover_name(&tree, point[0], point[1]), "AudioEdit_Volume", "{point:?}");
    let mut controls = EditorInputController::default();
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, point);
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Released, point);
    assert_eq!(state.audio.number.as_ref().map(|d| d.id.as_str()), Some("AudioEdit_Volume"));
    let key = |ctrl: &mut EditorInputController, state: &mut EditorState, app: &mut App, code, text| {
        ctrl.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text }, state, app, None);
    };
    key(&mut controls, &mut state, &mut app, KeyCode::KeyA, Some("abc"));
    assert_eq!(state.audio.number.as_ref().map(|d| d.text.as_str()), Some("abc"));
    key(&mut controls, &mut state, &mut app, KeyCode::Enter, None);
    assert_eq!(state.audio.number.as_ref().unwrap().text, "abc");
    assert!(state.audio.number.as_ref().unwrap().rejected);
    assert!(!state.scene_dirty);
    key(&mut controls, &mut state, &mut app, KeyCode::Escape, None);
    assert_eq!(state.audio.number.as_ref().unwrap().text, "1.00");
    key(&mut controls, &mut state, &mut app, KeyCode::Escape, None);
    assert!(state.audio.number.is_none());
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Pressed, point);
    pointer(&mut controls, &tree, &mut state, &mut app, ElementState::Released, point);
    key(&mut controls, &mut state, &mut app, KeyCode::Digit3, Some("3.5"));
    key(&mut controls, &mut state, &mut app, KeyCode::Enter, None);
    assert_eq!(ADAPTER.source(&app, entity).unwrap().volume, 2.0);
    assert_eq!(state.audio.number.as_ref().unwrap().text, "2.00");
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);
    key(&mut controls, &mut state, &mut app, KeyCode::Escape, None);
    state.scene_dirty = false;
    apply("AudioBusMute_Sfx", &mut state, &mut app);
    let _profiler_buses = build_profiler_buses(&app, &state);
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

#[test]
fn scene_leave_audio_draft_precedes_exit_and_cancel_preserves_both_drafts() {
    use crate::state::ActiveModal;
    let (mut state, mut app, _) = setup();
    state.focus_panel = FocusPanel::Project;
    let clip = state.project_root.join("assets/stream.ogg");
    click_asset(&mut state, clip, false, false, &mut app, None);
    apply("AudioImportForceMonoToggle", &mut state, &mut app);
    state.scene_dirty = true;
    crate::scene_leave::request(crate::scene_leave::Action::Exit, &mut state, &mut app, None);
    assert_eq!(crate::scene_leave::title(&state), "Unsaved Audio Import Settings");
    apply("SceneLeaveCancel", &mut state, &mut app);
    assert!(state.audio.draft.as_ref().unwrap().dirty() && state.scene_dirty && state.window_action.is_none());
    crate::scene_leave::request(crate::scene_leave::Action::Exit, &mut state, &mut app, None);
    apply("SceneLeaveSave", &mut state, &mut app);
    assert!(!state.audio.draft.as_ref().unwrap().dirty());
    assert_eq!(state.active_modal, ActiveModal::SceneLeave);
    assert_eq!(crate::scene_leave::title(&state), "Unsaved Scene Changes");
    apply("SceneLeaveCancel", &mut state, &mut app);
    assert!(state.scene_dirty && state.window_action.is_none());
}

#[test]
fn play_pause_flow_startup_error_notifies_audio_after_enter_and_balances_step() {
    let (mut state, mut app, _) = setup();
    state.console_error_pause = true;
    state.enter_play_mode_with(&mut app, |state, app, _| {
        state.log("ERR", "error during Play initialization");
        crate::script_ui::consume_diagnostics(state, app);
        assert!(state.game_input.frozen && state.is_paused);
        assert!(!fixture(app).lifecycle.borrow().iter().any(|event| matches!(event, Lifecycle::Pause(_))));
        Ok(())
    });

    let assert_lifecycle = |app: &App, expected: &[&str]| {
        let actions: Vec<_> = fixture(app).lifecycle.borrow().iter().filter_map(|event| match event {
            Lifecycle::EnterPlay => Some("enter"),
            Lifecycle::Pause(true) => Some("pause"),
            Lifecycle::Pause(false) => Some("resume"),
            Lifecycle::BeforeStep => Some("before-step"),
            Lifecycle::AfterStep => Some("after-step"),
            Lifecycle::ExitPlay => Some("stop"),
            _ => None,
        }).collect();
        assert_eq!(actions, expected);
    };
    assert_lifecycle(&app, &["enter", "pause"]);
    state.sync_game_lifecycle(&mut app);
    assert_lifecycle(&app, &["enter", "pause"]);
    state.step_play_frame(&mut app);
    assert!(state.is_playing && state.is_paused);
    state.toggle_audio_pause(&mut app);
    assert!(state.game_live());

    assert!(crate::tool_state::frame_debugger_actions::command("Btn_FdToggleEnable", &mut state, &mut app, false));
    assert!(state.is_paused && state.game_input.frozen);
    assert!(crate::tool_state::frame_debugger_actions::command("Btn_FrozenResumeLive", &mut state, &mut app, false));
    assert!(state.game_live() && !state.game_input.frozen);

    assert!(crate::tool_state::frame_debugger_actions::command("Btn_FdToggleEnable", &mut state, &mut app, false));
    state.exit_play_mode(&mut app);
    assert_lifecycle(&app, &["enter", "pause", "before-step", "after-step", "resume", "pause", "resume", "pause", "stop"]);
    assert!(!state.is_playing && !state.is_paused && state.play_audio_paused.is_none());
}

#[test]
fn scene_leave_keeps_audio_draft_on_cancel_save_failure_and_bad_target() {
    use crate::state::ActiveModal;
    use std::fs;

    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/audio-leave");
    fs::create_dir_all(&temp).unwrap();
    let project = me_project::StagingDir::new(&temp).unwrap();
    let root = project.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let broken = assets.join("Other.mscene.ron");
    fs::write(&broken, b"corrupt scene").unwrap();
    let audio = assets.join("Clip.wav");

    let mut app = crate::build_editor_app(true);
    app.world.insert_non_send(Fixture::default());
    app.world.insert_non_send(Host(&ADAPTER));
    let mut state = EditorState::for_project(root.clone(), assets.clone());
    state.new_2d_scene(&mut app);
    state.spawn_gameobject("empty", None, &mut app);
    let selected = state.selected;
    let undo = app.world.resource::<me_scene::TransactionLog>().undo_len();
    assert!(state.scene_dirty);
    let mut draft = importer::AudioImportDraft::new(&audio, ADAPTER.asset(&app, &root, &audio));
    draft.settings.as_mut().unwrap().force_to_mono = true;
    state.audio.draft = Some(draft);
    state.selected_asset = Some(audio.clone());

    apply("LoadCustomLayoutBtn", &mut state, &mut app);
    assert!(matches!(&state.audio.deferred,
        Some(importer::Deferred::Command(id)) if id == "LoadCustomLayoutBtn"));
    assert_eq!(state.active_modal, ActiveModal::None);
    apply("AudioImportDirtyStayBtn", &mut state, &mut app);
    assert!(state.audio.deferred.is_none());

    for (sample, choice) in [
        (None, "SceneLeaveCancel"),
        (None, "SceneLeaveSave"),
        (None, "SceneLeaveDiscard"),
        (Some("LoadCanvas2DMvpBtn"), "SceneLeaveCancel"),
        (Some("LoadPhysics2DMvpBtn"), "SceneLeaveDiscard"),
    ] {
        if let Some(command) = sample {
            apply(command, &mut state, &mut app);
        } else {
            click_asset(&mut state, broken.clone(), false, true, &mut app, None);
        }
        assert_eq!(state.active_modal, ActiveModal::SceneLeave);
        assert!(state.audio.deferred.is_none());
        assert_eq!(crate::scene_leave::title(&state), "Unsaved Audio Import Settings");
        apply("SceneLeaveDiscard", &mut state, &mut app);
        assert_eq!(crate::scene_leave::title(&state), "Unsaved Scene Changes");
        if choice == "SceneLeaveSave" {
            let blocker = assets.join("blocker");
            fs::write(&blocker, b"keep").unwrap();
            state.active_scene_path = Some(blocker.join("Draft.mscene.ron"));
        }
        apply(choice, &mut state, &mut app);
        if choice == "SceneLeaveSave" {
            assert_eq!(state.active_modal, ActiveModal::SceneLeave);
            apply("SceneLeaveCancel", &mut state, &mut app);
            state.active_scene_path = None;
        }
        assert_eq!(state.active_modal, ActiveModal::None);
        assert!(state.audio.deferred.is_none() && !state.audio.scene_replacement_confirmed);
        let draft = state.audio.draft.as_ref().unwrap();
        assert_eq!(draft.path, audio);
        assert!(draft.dirty() && draft.settings.unwrap().force_to_mono);
        assert_eq!(state.selected, selected);
        assert!(state.scene_dirty);
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), undo);
        assert_eq!(fs::read(&broken).unwrap(), b"corrupt scene");
    }

    apply("New2DSceneBtn", &mut state, &mut app);
    apply("SceneLeaveDiscard", &mut state, &mut app);
    apply("SceneLeaveDiscard", &mut state, &mut app);
    assert!(state.audio.draft.is_none() && !state.scene_dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
}
