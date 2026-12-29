use crate::keyboard::EditorKeyInput;
use crate::scene_document::{DocumentOrigin, is_scene_document};
use crate::state::{ActiveModal, EditorState, SceneMetaIdentity};
use crate::{kit, theme_ext::pk};
use me_app::App;
use me_project::{open_plain_file, pin_plain_directory};
use me_render::SceneRenderer;
use me_ui::{FontKind, UiNodeId, UiTree};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use winit::keyboard::KeyCode;

const FOLDER: &str = "SceneRecovery";
const VERSION: u32 = 1;
const HEADER_LIMIT: u64 = 64 * 1024;
pub(crate) const DEFAULT_INTERVAL: Duration = Duration::from_secs(60);
const RESTORE: &str = "SceneRecoveryRestore";
const DISCARD: &str = "SceneRecoveryDiscard";

#[derive(Serialize, Deserialize)]
struct Source {
    relative: PathBuf,
    revision: [u8; 32],
    identity: SceneMetaIdentity,
}

impl Source {
    fn capture(state: &EditorState) -> Option<Self> {
        let path = state.active_scene_path.as_ref()?;
        let (tracked_path, revision) = state.scene_document.scene_disk_revision.as_ref()?;
        let (meta_path, identity) = state.scene_document.scene_meta_identity.as_ref()?;
        if tracked_path != path || meta_path != path || !path.starts_with(&state.assets_root) {
            return None;
        }
        let relative =
            me_project::relative_path(path.strip_prefix(&state.project_root).ok()?).ok()?;
        Some(Self {
            relative,
            revision: *revision.as_bytes(),
            identity: *identity,
        })
    }

    fn bind(&self, state: &EditorState) -> Option<DocumentOrigin> {
        let relative = me_project::relative_path(&self.relative).ok()?;
        let path = state.project_root.join(relative);
        if !path.starts_with(&state.assets_root) || !is_scene_document(&path) {
            return None;
        }
        let _pins = crate::asset_db::creation::pin_folder(state, path.parent()?).ok()?;
        match open_plain_file(&path, false, false) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        Some(DocumentOrigin {
            path,
            revision: blake3::Hash::from_bytes(self.revision),
            identity: self.identity,
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    name: String,
    source: Option<Source>,
    is_2d: bool,
}

// The separate lock stays held while replacing the snapshot or offering it in a modal.
struct Slot {
    path: PathBuf,
    lock: Option<File>,
    _directories: Vec<File>,
    clean: bool,
}

impl Slot {
    fn create(root: &Path) -> io::Result<Self> {
        let (folder, directories) = directory(root, true)?;
        let id = me_project::unique_id().map_err(io::Error::other)?;
        let path = folder.join(id).with_extension("snapshot");
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        Ok(Self {
            path,
            lock: Some(lock),
            _directories: directories,
            clean: true,
        })
    }

    fn reader(&self) -> io::Result<BufReader<File>> {
        Ok(BufReader::new(open_plain_file(&self.path, false, false)?))
    }

    fn publish(&mut self, header: &[u8], scene: &[u8]) -> io::Result<()> {
        let temp = self.path.with_extension("tmp");
        remove_if_present(&temp)?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        let written = (|| {
            output.write_all(header)?;
            output.write_all(b"\n")?;
            output.write_all(scene)?;
            output.sync_all()
        })();
        drop(output);
        if let Err(error) = written.and_then(|()| fs::rename(&temp, &self.path)) {
            let _ = remove_if_present(&temp);
            return Err(error);
        }
        self.clean = false;
        Ok(())
    }

    fn clear(&mut self) -> io::Result<()> {
        remove_if_present(&self.path.with_extension("tmp"))?;
        remove_if_present(&self.path)?;
        self.clean = true;
        Ok(())
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if self.clean {
            drop(self.lock.take());
            let _ = remove_if_present(&self.path.with_extension("lock"));
        }
    }
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn directory(root: &Path, create: bool) -> io::Result<(PathBuf, Vec<File>)> {
    let mut pins = vec![pin_plain_directory(root)?];
    let library = root.join("Library");
    let folder = library.join(FOLDER);
    for path in [&library, &folder] {
        if create {
            match fs::create_dir(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        pins.push(pin_plain_directory(path)?);
    }
    Ok((folder, pins))
}

fn read_header(reader: &mut impl BufRead) -> io::Result<Header> {
    let mut line = Vec::new();
    reader.take(HEADER_LIMIT + 1).read_until(b'\n', &mut line)?;
    if line.len() as u64 > HEADER_LIMIT || line.pop() != Some(b'\n') {
        return Err(io::Error::other("Invalid recovery snapshot header"));
    }
    let header: Header = ron::de::from_bytes(&line).map_err(io::Error::other)?;
    if header.version != VERSION {
        return Err(io::Error::other(format!(
            "Unsupported recovery snapshot version {}",
            header.version
        )));
    }
    Ok(header)
}

struct Candidate {
    slot: Slot,
    header: Option<Header>,
}

fn find(root: &Path) -> io::Result<Option<Candidate>> {
    let (folder, directories) = match directory(root, false) {
        Ok(result) => result,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut snapshots = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "snapshot")
            || !entry.file_type()?.is_file()
            || !path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| {
                    stem.len() == 32 && stem.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        {
            continue;
        }
        snapshots.push((
            entry
                .metadata()
                .and_then(|meta| meta.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH),
            path,
        ));
    }
    snapshots.sort_unstable_by(|a, b| b.cmp(a));
    for (_, path) in snapshots {
        let lock = match open_plain_file(&path.with_extension("lock"), true, false) {
            Ok(lock) => lock,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => continue,
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let header = match open_plain_file(&path, false, false) {
            Ok(file) => read_header(&mut BufReader::new(file)).ok(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let slot = Slot {
            path,
            lock: Some(lock),
            _directories: directories,
            clean: false,
        };
        return Ok(Some(Candidate { slot, header }));
    }
    Ok(None)
}

pub(crate) struct Recovery {
    enabled: bool,
    interval: Option<Duration>,
    next: Option<Instant>,
    slot: Option<Slot>,
    fingerprint: Option<blake3::Hash>,
    candidate: Option<Candidate>,
    focus_discard: bool,
    error: Option<String>,
    last_write_error: Option<String>,
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            enabled: false,
            interval: Some(DEFAULT_INTERVAL),
            next: None,
            slot: None,
            fingerprint: None,
            candidate: None,
            focus_discard: false,
            error: None,
            last_write_error: None,
        }
    }
}

impl EditorState {
    pub(crate) fn set_scene_recovery_interval(&mut self, interval: Option<Duration>) {
        let interval = interval
            .map(|period| period.clamp(Duration::from_secs(1), Duration::from_secs(24 * 60 * 60)));
        if self.scene_document.scene_recovery.interval != interval {
            self.scene_document.scene_recovery.interval = interval;
            self.scene_document.scene_recovery.next = None;
        }
    }
}

pub(crate) fn bind_native(state: &mut EditorState) {
    crate::scene_document::open_recent::enable_history(state);
    state.set_scene_recovery_interval(state.external_projects.preferences.interval());
    if !state.external_projects.routed() {
        enable(state);
    }
}

pub(crate) fn allow_launch_failure(state: &mut EditorState, error: &str) -> bool {
    if !pending(state) {
        return false;
    }
    state.log("WARN", error);
    true
}

pub(crate) fn allows_missing_startup(root: &Path, error: &me_project::ProjectError) -> bool {
    matches!(
        error.code.as_str(),
        "SceneFileMissing" | "StartupSceneMissing" | "NoEnabledStartupScene"
    ) && matches!(find(root), Ok(Some(_)))
}

fn enable(state: &mut EditorState) {
    state.scene_document.scene_recovery.enabled = true;
    offer(state);
}

fn offer(state: &mut EditorState) {
    match find(&state.project_root) {
        Ok(Some(candidate)) => {
            state.scene_document.scene_recovery.candidate = Some(candidate);
            state.scene_document.scene_recovery.focus_discard = false;
            state.active_modal = ActiveModal::SceneRecovery;
        }
        Ok(None) => {}
        Err(error) => state.log(
            "WARN",
            format!("Could not check for scene recovery snapshots: {error}"),
        ),
    }
}

pub(crate) fn pending(state: &EditorState) -> bool {
    state.scene_document.scene_recovery.candidate.is_some()
}

pub(crate) fn warn_legacy_scene(state: &mut EditorState) {
    if state.scene_document.scene_recovery.enabled && !state.external_projects.routed() {
        state.log("WARN", "Scene recovery is unavailable for imported .mscene files. Use Save Scene As, then relink imported meshes and textures to project assets.");
    }
}

pub(crate) fn clear(state: &mut EditorState) {
    let recovery = &mut state.scene_document.scene_recovery;
    recovery.next = None;
    recovery.fingerprint = None;
    recovery.last_write_error = None;
    if let Some(mut slot) = recovery.slot.take()
        && let Err(error) = slot.clear()
    {
        state.log(
            "WARN",
            format!("Could not remove scene recovery snapshot: {error}"),
        );
    }
}

fn authoring(state: &EditorState) -> bool {
    state.scene_document.scene_recovery.enabled
        && !pending(state)
        && !state.external_projects.routed()
        && !state.is_playing
        && state.scene_document.prefab_document.is_none()
        // The legacy import only keeps its mesh and texture slots in the current renderer.
        && state.scene_document.legacy_scene_source.is_none()
}

pub(crate) fn tick(state: &mut EditorState, app: &mut App, now: Instant, dragging: bool) -> bool {
    if !authoring(state) {
        return false;
    }
    if !state.scene_dirty {
        if state.scene_document.scene_recovery.slot.is_some() {
            clear(state);
        }
        state.scene_document.scene_recovery.next = None;
        return false;
    }
    let Some(interval) = state.scene_document.scene_recovery.interval else {
        return false;
    };
    let due = state.scene_document.scene_recovery.next.get_or_insert(now + interval);
    if now < *due || dragging || crate::scene_leave::check_replacement(state, app).is_err() {
        return false;
    }
    state.scene_document.scene_recovery.next = Some(now + interval);
    write(state, app)
}

pub(crate) fn write_before_play(state: &mut EditorState, app: &mut App) {
    if authoring(state) && state.scene_dirty && state.scene_document.scene_recovery.interval.is_some() {
        write(state, app);
    }
}

fn write(state: &mut EditorState, app: &mut App) -> bool {
    let result = write_snapshot(state, app);
    let Err(error) = result else {
        state.scene_document.scene_recovery.last_write_error = None;
        return false;
    };
    let message = format!("Scene recovery snapshot failed: {error}");
    if state.scene_document.scene_recovery.last_write_error.as_ref() == Some(&message) {
        return false;
    }
    state.scene_document.scene_recovery.last_write_error = Some(message.clone());
    state.log("WARN", message);
    true
}

fn write_snapshot(state: &mut EditorState, app: &mut App) -> io::Result<()> {
    let title = state
        .scene_document.opened_scene_title
        .as_ref()
        .filter(|(path, _)| state.active_scene_path.as_ref() == Some(path))
        .map_or_else(
            || {
                state
                    .active_scene_name
                    .trim_end_matches(".mscene.ron")
                    .trim_end_matches(".mscene.bin")
            },
            |(_, title)| title,
        );
    let scene = me_scene::capture_scene_document(&mut app.world, title);
    let bytes = me_scene::format::encode_scene_bin(&scene).map_err(io::Error::other)?;
    let header = Header {
        version: VERSION,
        name: state.active_scene_name.clone(),
        source: Source::capture(state),
        is_2d: state.scene_is_2d,
    };
    let header = ron::ser::to_string(&header).map_err(io::Error::other)?;
    if header.len() as u64 >= HEADER_LIMIT {
        return Err(io::Error::other("Recovery snapshot header is too large"));
    }
    let fingerprint = blake3::Hasher::new()
        .update(header.as_bytes())
        .update(&bytes)
        .finalize();
    let recovery = &mut state.scene_document.scene_recovery;
    if recovery.fingerprint == Some(fingerprint) {
        return Ok(());
    }
    if recovery.slot.is_none() {
        recovery.slot = Some(Slot::create(&state.project_root)?);
    }
    recovery
        .slot
        .as_mut()
        .unwrap()
        .publish(header.as_bytes(), &bytes)?;
    recovery.fingerprint = Some(fingerprint);
    Ok(())
}

fn restore(
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) -> Result<(), String> {
    let slot = &state.scene_document.scene_recovery.candidate.as_ref().unwrap().slot;
    let (header, bytes) = (|| -> io::Result<_> {
        let mut reader = slot.reader()?;
        let header = read_header(&mut reader)?;
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok((header, bytes))
    })()
    .map_err(|error| error.to_string())?;
    let origin = header.source.as_ref().and_then(|source| source.bind(state));
    let detached = state.assets_root.join("RecoveredScene.mscene.bin");
    let context = origin
        .as_ref()
        .map_or(detached.as_path(), |origin| origin.path.as_path());
    let (scene, diagnostics) =
        me_scene_importer::format::load_scene_bin_bytes_with_diagnostics(context, &bytes)
            .map_err(|error| error.to_string())?;
    state.restore_recovered_scene(app, origin, scene, diagnostics, header.is_2d, renderer)?;
    state.scene_document.scene_recovery.slot = state
        .scene_document.scene_recovery
        .candidate
        .take()
        .map(|candidate| candidate.slot);
    state.log(
        "INFO",
        format!(
            "Recovered scene '{}'. Save to keep the changes.",
            state.active_scene_name
        ),
    );
    Ok(())
}

pub(crate) fn command(
    id: &str,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) {
    if !pending(state) {
        return;
    }
    let result = match id {
        RESTORE => restore(state, app, renderer),
        DISCARD => state
            .scene_document.scene_recovery
            .candidate
            .as_mut()
            .unwrap()
            .slot
            .clear()
            .map_err(|error| error.to_string()),
        "CloseModalBtn" => Ok(()),
        _ => return,
    };
    if let Err(error) = result {
        let message = format!(
            "Could not {} scene snapshot: {error}",
            if id == RESTORE { "restore" } else { "discard" }
        );
        state.log("WARN", &message);
        state.scene_document.scene_recovery.error = Some(message);
        return;
    }
    state.scene_document.scene_recovery.error = None;
    state.scene_document.scene_recovery.candidate = None;
    state.active_modal = ActiveModal::None;
    if id == DISCARD {
        offer(state);
    }
}

pub(crate) fn key(
    input: EditorKeyInput<'_>,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) {
    if !input.pressed || input.repeat {
        return;
    }
    match input.code {
        Some(KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Tab) => {
            state.scene_document.scene_recovery.focus_discard = !state.scene_document.scene_recovery.focus_discard
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) => command(
            if state.scene_document.scene_recovery.focus_discard {
                DISCARD
            } else {
                RESTORE
            },
            state,
            app,
            renderer,
        ),
        Some(KeyCode::Escape) => command("CloseModalBtn", state, app, renderer),
        _ => {}
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(candidate) = &state.scene_document.scene_recovery.candidate else {
        return;
    };
    let mut line = |id: &str, value: &str, color| {
        let row = kit::row(tree, format!("{id}Row"), 34.0, 0.0, [14.0, 14.0]);
        let text = kit::text(
            tree,
            id,
            value,
            12.5,
            color,
            FontKind::Sans,
            Some(width - 28.0),
        );
        tree.add_child(row, text);
        tree.add_child(parent, row);
    };
    let source = candidate
        .header
        .as_ref()
        .and_then(|header| header.source.as_ref());
    let name = candidate
        .header
        .as_ref()
        .map_or("Scene snapshot", |header| header.name.as_str());
    line("SceneRecoveryName", name, pk::HI);
    if let Some(source) = source {
        line(
            "SceneRecoverySource",
            &source.relative.display().to_string(),
            pk::TEXT,
        );
    }
    line(
        "SceneRecoveryMessage",
        "Restore the unsaved edits, or discard this snapshot.",
        pk::TEXT,
    );
    if let Some(error) = &state.scene_document.scene_recovery.error {
        line("SceneRecoveryError", error, pk::ERR);
    }
    let row = kit::row(tree, "SceneRecoveryChoices", 42.0, 8.0, [14.0, 14.0]);
    let discard = state.scene_document.scene_recovery.focus_discard;
    for (id, label, focus) in [
        (RESTORE, "Restore", !discard),
        (DISCARD, "Discard", discard),
    ] {
        let button = kit::text_btn(
            tree,
            state,
            id,
            None,
            label,
            false,
            28.0,
            true,
            focus,
            pk::HI,
        );
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
}

#[cfg(test)]
mod tests;
