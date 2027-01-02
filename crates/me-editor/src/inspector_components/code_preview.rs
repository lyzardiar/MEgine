//! Bounded, read-only Project source preview. The Inspector owns all scrolling.
use crate::{kit, project_panel::preview_stamp::FileStamp, state::EditorState, theme_ext::pk};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{
    cell::RefCell, fs::Metadata, path::{Path, PathBuf},
    sync::{Arc, mpsc}, time::{Duration, Instant},
};

mod source;
#[cfg(test)]
mod tests;

const BLOCKED: &str = "Unsafe asset path";
const UNAVAILABLE: &str = "Cannot read file";
const RECHECK: Duration = Duration::from_secs(1);
const ROW: f32 = 18.0;
const HEADER: f32 = 26.0;
const GUTTER: f32 = 48.0;
const RIGHT: f32 = 8.0;

pub(super) fn supports(extension: &str) -> bool {
    matches!(extension, "txt" | "ron" | "js" | "mjs" | "ts" | "rs" | "wgsl" | "json" | "toml" | "md")
}

// Reject redirects at every level, including a mounted assets directory pointing
// back into the project. Never send a rejected script to the schema inspector.
pub(super) fn metadata(state: &EditorState, path: &Path) -> Result<Metadata, &'static str> {
    let project = &state.project_root;
    if !state.assets_root.starts_with(project) || !path.starts_with(&state.assets_root) {
        return Err(BLOCKED);
    }
    let relative = path.strip_prefix(project).map_err(|_| BLOCKED)?;
    if !me_project::relative_path(relative).is_ok_and(|safe| safe == relative) { return Err(BLOCKED); }
    let mut candidate = project.clone();
    let inspect = |path: &Path| {
        let meta = path.symlink_metadata().map_err(|_| UNAVAILABLE)?;
        if me_project::cache_paths::is_reparse_or_symlink(&meta) { return Err(BLOCKED); }
        Ok(meta)
    };
    let mut meta = inspect(project)?;
    for component in relative.components() {
        if !meta.is_dir() { return Err(BLOCKED); }
        candidate.push(component);
        meta = inspect(&candidate)?;
    }
    if !meta.is_file() && !meta.is_dir() { return Err(BLOCKED); }
    Ok(meta)
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    project: PathBuf,
    path: PathBuf,
    stamp: FileStamp,
    columns: usize,
}

type Snapshot = Result<Arc<source::Preview>, &'static str>;

struct Worker {
    send: mpsc::SyncSender<(u64, Key)>,
    receive: mpsc::Receiver<(u64, Snapshot)>,
}

impl Worker {
    fn start() -> std::io::Result<Self> {
        let (send, jobs) = mpsc::sync_channel::<(u64, Key)>(1);
        let (results, receive) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("inspector-source".into()).spawn(move || {
            let mut reuse = None;
            while let Ok((generation, key)) = jobs.recv() {
                let result = source::load(&key, &mut reuse);
                if results.send((generation, result)).is_err() { break; }
            }
        })?;
        Ok(Self { send, receive })
    }
}

#[derive(Default)]
struct Cache {
    worker: Option<Worker>,
    active: Option<Key>,
    generation: u64,
    busy: bool,
    ready: Option<(Instant, Snapshot)>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

impl Cache {
    fn select(&mut self, key: Option<Key>) {
        if self.active != key {
            self.generation = self.generation.wrapping_add(1);
            self.active = key;
            self.ready = None;
        }
    }

    fn accept(&mut self, (generation, value): (u64, Snapshot)) {
        self.busy = false;
        if generation == self.generation { self.ready = Some((Instant::now(), value)); }
    }

    // One outstanding job, no backlog. Intermediate selections and resize events
    // only change the desired key. A -> B -> A also invalidates A's first response.
    fn poll(&mut self) -> Snapshot {
        if self.busy {
            match self.worker.as_ref().unwrap().receive.try_recv() {
                Ok(reply) => self.accept(reply),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.failed(),
            }
        }
        // Native change tokens catch atomic replacement. A bounded background
        // re-read also covers writes with indistinguishable filesystem timestamps.
        if !self.busy && self.ready.as_ref().is_none_or(|(time, _)| time.elapsed() >= RECHECK)
            && let Some(key) = &self.active
        {
            if self.worker.is_none() { self.worker = Worker::start().ok(); }
            if self.worker.as_ref().is_some_and(|worker| worker.send.try_send((self.generation, key.clone())).is_ok()) {
                self.busy = true;
            } else {
                self.failed();
            }
        }
        self.ready.as_ref().map_or(Err("Loading source…"), |(_, result)| result.clone())
    }

    fn failed(&mut self) {
        self.busy = false;
        self.worker = None;
        self.ready = Some((Instant::now(), Err("Preview unavailable")));
    }
}

/// Native frames always poll without blocking. A single offscreen image has
/// no next frame, so let the worker finish and request a fresh layout once.
/// Waiting on the reply also covers a superseded job already in flight.
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn settle_for_capture(tree: &UiTree, timeout: Duration) -> bool {
    if !tree.iter().any(|(_, node)| node.name == "AssetCodePreview") { return false; }
    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.active.is_none() || cache.ready.is_some() { return false; }
        let start = Instant::now();
        while cache.ready.is_none() {
            let _ = cache.poll();
            if cache.ready.is_some() { break; }
            let worker = cache.worker.as_ref().expect("pending source request");
            let remaining = timeout.saturating_sub(start.elapsed());
            match worker.receive.recv_timeout(remaining) {
                Ok(reply) => cache.accept(reply),
                Err(mpsc::RecvTimeoutError::Disconnected) => cache.failed(),
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("source preview did not settle for capture"),
            }
        }
        true
    })
}

fn snapshot(state: &EditorState, path: &Path, width: f32, error: Option<&'static str>) -> Snapshot {
    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        let Some(stamp) = error.is_none().then(|| FileStamp::observe(path)).flatten() else {
            cache.select(None);
            return Err(error.unwrap_or(UNAVAILABLE));
        };
        let columns = ((width - GUTTER - RIGHT) / 7.5).floor().clamp(2.0, 512.0) as usize;
        if !cache.active.as_ref().is_some_and(|key| key.project == state.project_root
            && key.path == path && key.stamp == stamp && key.columns == columns)
        {
            cache.select(Some(Key { project: state.project_root.clone(), path: path.to_owned(), stamp, columns }));
        }
        cache.poll()
    })
}

// Before layout, the preceding Inspector sections are columns of fixed-height
// children (including variable counts of wrapped schema lines and button rows).
fn column_height(tree: &UiTree, id: UiNodeId) -> f32 {
    let node = tree.get(id).unwrap();
    if let Some(height) = node.style.height { return height; }
    let [_, top, _, bottom] = node.style.padding_sides();
    top + bottom + node.style.gap * node.children.len().saturating_sub(1) as f32
        + node.children.iter().map(|child| column_height(tree, *child)).sum::<f32>()
}

pub(super) fn attach(
    tree: &mut UiTree, content: UiNodeId, state: &EditorState, path: &Path,
    [width, height]: [f32; 2], error: Option<&'static str>,
) {
    let snapshot = snapshot(state, path, width, error);
    let (title, rows) = match &snapshot {
        Ok(preview) => (preview.title, preview.rows.as_slice()),
        Err(message) => (*message, &[][..]),
    };
    let divider = kit::hline(tree, "AssetInsp::sep2");
    tree.add_child(content, divider);
    let start = column_height(tree, content) + HEADER;
    let body_height = rows.len() as f32 * ROW;
    let limit = (start + body_height - height + 16.0).max(0.0);
    let scroll = state.insp_scroll.clamp(0.0, limit);
    tree.set_style(content, UiStyle {
        absolute_pos: Some([0.0, -scroll]), ..tree.get(content).unwrap().style
    });
    let panel = tree.spawn("AssetCodePreview", WidgetKind::Panel, UiStyle {
        height: Some(HEADER + body_height), width: Some(width), flex_shrink: 0.0,
        corner_radius: 0.0, fill_color: pk::PRESSED, clip_children: true,
        hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(content, panel);
    let heading = kit::text(tree, "AssetCodePreview::h", title, 11.5, pk::HI,
        FontKind::SansSemibold, Some((width - 16.0).max(1.0)));
    tree.set_style(heading, UiStyle {
        absolute_pos: Some([8.0, 4.0]), ..tree.get(heading).unwrap().style
    });
    tree.add_child(panel, heading);

    let first = ((scroll - start) / ROW).floor().max(0.0) as usize;
    let end = (((scroll + height - start) / ROW).ceil().max(0.0) as usize).min(rows.len());
    for (index, row) in rows.iter().enumerate().take(end).skip(first) {
        let y = HEADER + index as f32 * ROW;
        let number = if row.continuation { format!("{}+", row.line) } else { row.line.to_string() };
        let label = tree.spawn(format!("AssetCode::n{index}"),
            WidgetKind::Label { text: number, font_size: 11.0 }, UiStyle {
                absolute_pos: Some([2.0, y]), width: Some(GUTTER - 10.0), height: Some(ROW),
                text_align: TextAlign::Right, text_color: pk::MUTED, font: FontKind::Mono, ..Default::default()
            });
        let source = tree.spawn(format!("AssetCode::l{index}"),
            WidgetKind::Label { text: row.text.clone(), font_size: 11.5 }, UiStyle {
                absolute_pos: Some([GUTTER, y]), width: Some((width - GUTTER - RIGHT).max(1.0)), height: Some(ROW),
                text_align: TextAlign::Left, text_color: pk::TEXT, font: FontKind::Mono, ..Default::default()
            });
        tree.add_child(panel, label);
        tree.add_child(panel, source);
    }
}
