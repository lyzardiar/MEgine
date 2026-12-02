//! Audio §5 acceptance through the Editor's normal actions.

mod authoring;
mod observer;
mod recovery;
mod transport;

use self::transport::Pcm;

use crate::control_actions::{click_asset, handle_unity_command};
use crate::controls::EditorInputController;
use crate::controls_ctx::find_named_rect;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel};
use crate::state::audio::{self, Bus, Clip, LoadType, Owner, Playback};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, SceneName, TransactionLog, capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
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
    /// Cumulative successful reads of actual backing payload: [payload-relative offset, byte length].
    pub stream_reads: fn(&App) -> Vec<[u64; 2]>,
    pub drain_pcm: fn(&mut App) -> Vec<[f32; 2]>,
    pub wav_pcm: fn(&App) -> Result<AudioUeWav>,
    pub stream_file: fn(&App) -> Result<AudioUeStream>,
    pub stream_fault: fn(&App) -> Option<AudioUeFault>,
    /// Run the real auto-backend startup with a deterministic no-device error.
    pub no_output_device: fn(&mut App) -> Result<AudioUeDeviceFallback>,
    /// Inject loss into the real runtime device transition without a desktop device.
    pub lose_output_device: fn(&mut App) -> Result,
}

#[derive(Serialize)]
pub(crate) struct AudioUeCounters {
    pub cached_bytes: usize,
    pub active_static_pcm_bytes: usize,
    pub active_voices: usize,
    pub active_streams: usize,
    pub reserved_bytes: usize,
    pub peak_reserved_bytes: usize,
    pub open_stream_files: u64,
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
    let mut report = json!({"schema": 2, "host": "editor", "run_kind": "project", "scene": "Main", "ui": {}, "checkpoints": {}});
    let cases: [(&str, fn(&mut Editor, &mut Value) -> Result<Value>); 12] = [
        ("AUD-01", Editor::reject), ("AUD-02", Editor::draft), ("AUD-03", Editor::preview),
        ("AUD-04", Editor::transactions), ("AUD-05", Editor::fields), ("AUD-06", Editor::wav),
        ("AUD-07", Editor::stream), ("AUD-08", Editor::mixer), ("AUD-09", Editor::listeners),
        ("AUD-10", Editor::replace_and_corrupt), ("AUD-11", Editor::archives), ("AUD-12", Editor::geometry),
    ];
    let mut failures = 0;
    for (case, run) in cases {
        let isolated = match case { "AUD-06" => Some(("Pulse", OGG)), "AUD-07" => Some(("Horizon", WAV)), _ => None };
        let result = Editor::new(&root, &output.join(case), isolated).and_then(|mut editor| run(&mut editor, &mut report));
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
    fixed_steps: usize,
    peak_reserved: std::cell::Cell<usize>,
    cached_bytes_before_mount: usize,
}

impl Editor {
    fn new(repo: &Path, root: &Path, isolated: Option<(&str, &str)>) -> Result<Self> {
        require(!root.exists(), "each case needs a fresh project directory")?;
        crate::headless_canvas::copy_fixture(&repo.join(PACK), &root.join(PACK))?;
        for relative in [MAIN, SWITCH] {
            let path = root.join(PACK).join(relative);
            let source = fs::read_to_string(&path)?;
            require(source.matches("schema_version: 19,").count() == 1, "unexpected original audio fixture schema")?;
            fs::write(path, source.replacen("schema_version: 19,", &format!("schema_version: {SCENE_SCHEMA_VERSION},"), 1))?;
        }
        if let Some((voice, unused)) = isolated {
            let main = root.join(PACK).join(MAIN);
            let mut scene = load_scene_ron(&main)?;
            scene.entities.retain(|entity| entity.name == "MainCamera" || entity.name == voice);
            require(scene.entities.len() == 2, format!("missing isolated fixture for {voice}"))?;
            let unused = root.join(PACK).join(unused);
            fs::remove_file(meta(&unused))?;
            fs::remove_file(unused)?;
            save_scene_ron(&main, &scene)?;
        }
        let mut app = crate::build_editor_app(true);
        observer::install(&mut app);
        require(audio::host(&app).is_some(), "real Editor audio host is not installed")?;
        let tap = app.world.get_non_send::<AudioUeTap>().ok_or("real Editor audio observer is not installed")?;
        let cached_bytes_before_mount = (tap.counters)(&app).cached_bytes;
        let state = EditorState::for_project(root.to_owned(), root.join("assets"));
        let mut editor = Self { app, state, controls: EditorInputController::default(), root: root.to_owned(), repo: repo.to_owned(), fixed_steps: 0, peak_reserved: Default::default(), cached_bytes_before_mount };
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

    fn click_control(&mut self, id: &str) -> Result {
        use winit::event::{ElementState, MouseButton};
        let tree = self.workspace([1600, 900], 360.0);
        let bounds = rect(&tree, id)?;
        let [x, y] = [bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5];
        require(crate::controls_ctx::hover_name(&tree, x, y) == id, format!("covered control {id}"))?;
        self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for event in [ElementState::Pressed, ElementState::Released] {
            self.controls.handle_mouse_button(MouseButton::Left, event, &tree, &mut self.state, &mut self.app, None);
        }
        Ok(())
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
