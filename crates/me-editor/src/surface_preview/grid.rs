use super::*;
use std::{sync::mpsc, thread};

/// One explicit compilation owns a grid image. The worker compares only that file,
/// even when the Inspector moves away. Dropping the sender wakes it immediately.
pub(super) struct Compiled {
    pub(super) path: PathBuf,
    project: PathBuf,
    mount: PathBuf,
    revision: u64,
    view: wgpu::TextureView,
    watch: SourceWatch,
}

impl Compiled {
    pub(super) fn new(
        path: PathBuf,
        file: File,
        text: String,
        view: wgpu::TextureView,
        state: &EditorState,
    ) -> Option<Self> {
        if !path.is_absolute() || !path.starts_with(&state.assets_root) {
            return None;
        }
        let watch = SourceWatch::start(path.clone(), file, text)?;
        Some(Self {
            path,
            project: state.project_root.clone(),
            mount: state.assets_root.clone(),
            revision: state.asset_index_revision,
            view,
            watch,
        })
    }

    pub(super) fn current(&self, state: &EditorState) -> bool {
        self.revision == state.asset_index_revision
            && self.project == state.project_root
            && self.mount == state.assets_root
            && !self.watch.task.is_finished()
    }
}

struct SourceWatch {
    _cancel: mpsc::Sender<()>,
    task: thread::JoinHandle<()>,
}

impl SourceWatch {
    fn start(path: PathBuf, original: File, expected: String) -> Option<Self> {
        let (cancel, stop) = mpsc::channel();
        let task = thread::Builder::new()
            .name("compiled-wgsl-check".into())
            .spawn(move || {
                let mut bytes = Vec::with_capacity(expected.len() + 1);
                while same_source(&path, &original, &expected, &mut bytes) {
                    if stop.recv_timeout(RECHECK) != Err(mpsc::RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            _cancel: cancel,
            task,
        })
    }
}

fn same_source(path: &Path, original: &File, expected: &str, bytes: &mut Vec<u8>) -> bool {
    let Ok(file) = me_project::open_plain_file(path, false, false) else {
        return false;
    };
    // Compare handle identities before reading. A replacement (including one reached
    // through a redirected parent directory) is never a source of grid pixels.
    if !me_project::same_open_file(&file, original).unwrap_or(false) {
        return false;
    }
    bytes.clear();
    file.take(MAX_BYTES + 1).read_to_end(bytes).is_ok() && bytes.as_slice() == expected.as_bytes()
}

pub(crate) fn attach_grid_tile(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    index: usize,
    path: &Path,
    size: f32,
) -> Option<UiNodeId> {
    let compiled = state.surface_preview.grid.as_ref()?;
    if compiled.path != path || !compiled.current(state) {
        return None;
    }
    let tile = tree.spawn(
        format!("ProjItem_{index}::preview"),
        WidgetKind::ViewportSlot {
            view_id: GRID_ID,
            title: path.to_str()?.to_owned(),
        },
        UiStyle {
            absolute_pos: Some([0.0, 0.0]),
            width: Some(size),
            height: Some(size),
            align_items: Some(me_ui::Align::Center),
            justify: Some(me_ui::Align::Center),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(parent, tile);
    tree.get_mut(tile).unwrap().accessible_label = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned);
    Some(tile)
}

#[derive(Default)]
pub(super) struct Tile {
    path: Option<PathBuf>,
    pub(super) covers: Vec<UiRect>,
    pub(super) view: Option<wgpu::TextureView>,
    pub(super) blitter: Option<ViewportBlitRenderer>,
}

impl Tile {
    pub(super) fn collect(&mut self, tree: &UiTree, paint: &PaintOutput) {
        self.path = None;
        self.view = None;
        self.covers.clear();
        let mut slots = paint
            .viewports
            .iter()
            .filter(|slot| slot.view_id == GRID_ID);
        if slots.next().is_none() || slots.next().is_some() {
            return;
        }
        let mut hosts = tree.iter().filter_map(|(id, node)| match &node.kind {
            WidgetKind::ViewportSlot {
                view_id: GRID_ID,
                title,
            } => Some((id, title)),
            _ => None,
        });
        let Some((host, title)) = hosts.next() else {
            return;
        };
        if hosts.next().is_some() {
            return;
        }
        self.path = Some(title.into());
        if paint.floating_viewports.contains(&GRID_ID) {
            occlusion::windows_above(tree, host, &mut self.covers);
        }
    }

    pub(super) fn prepare(
        &mut self,
        compiled: &Option<Compiled>,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        inspector: &mut Option<ViewportBlitRenderer>,
    ) {
        self.view = None;
        let Some(compiled) = compiled
            .as_ref()
            .filter(|entry| Some(&entry.path) == self.path.as_ref())
        else {
            return;
        };
        self.view = Some(compiled.view.clone());
        self.blitter.get_or_insert_with(|| {
            inspector
                .get_or_insert_with(|| ViewportBlitRenderer::new(gpu, format))
                .with_separate_uniform(gpu)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Instant};

    #[test]
    fn grid_watch_detects_equal_length_edits_and_identical_file_replacement() {
        let stage = crate::surface_preview::tests::stage();
        let path = stage.path().join("assets/current.wgsl");
        fs::write(&path, "red").unwrap();
        let original = me_project::open_plain_file(&path, false, false).unwrap();
        let mut bytes = Vec::new();
        assert!(same_source(&path, &original, "red", &mut bytes));
        fs::write(&path, "tan").unwrap();
        assert!(!same_source(&path, &original, "red", &mut bytes));
        fs::rename(&path, path.with_extension("old")).unwrap();
        fs::write(&path, "red").unwrap();
        assert!(!same_source(&path, &original, "red", &mut bytes));
        fs::remove_file(&path).unwrap();
        assert!(!same_source(&path, &original, "red", &mut bytes));
    }

    #[test]
    fn compiled_source_watch_expires_an_external_edit_without_live_reload() {
        let stage = crate::surface_preview::tests::stage();
        let path = stage.path().join("assets/preview.wgsl");
        fs::write(&path, "before").unwrap();
        let original = me_project::open_plain_file(&path, false, false).unwrap();
        let watch = SourceWatch::start(path.clone(), original, "before".to_owned()).unwrap();
        fs::write(&path, "edited").unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        while !watch.task.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(watch.task.is_finished());
    }
}
