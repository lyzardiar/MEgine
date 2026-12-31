use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Folder { External, Native, Export }

pub(super) enum Dialog {
    Settings,
    Disable { id: &'static str },
    Folder(Folder),
    Pending,
    Rejected,
    Choice { root: PathBuf, matches: Vec<(Declaration, Probe)>, selected: Option<usize> },
    ProbeReport,
    CreatorScenes { page: usize },
    CreatorColor(view::color::Picker),
    CreatorLink(Result<read_only_link::Plan, String>),
}

pub(super) enum Effect { Browse(Folder), Copy(String), Paste, Native(PathBuf) }

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LeftTab { Project, Hierarchy }

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Content { Preview, Report, Details }

#[derive(PartialEq, Eq)]
pub(super) enum Selection { Asset(String), Node(String), Component(String) }

#[derive(Default)]
pub(super) struct Pages {
    pub(super) assets: usize,
    pub(super) scenes: usize,
    pub(super) nodes: usize,
    pub(super) details: usize,
    pub(super) report: usize,
}

#[derive(Clone, Copy, Default)]
pub(super) struct ScrollWindow {
    pub(super) total: usize,
    pub(super) start: usize,
    pub(super) count: usize,
}

impl ScrollWindow {
    pub(super) fn max_start(self) -> usize { self.total.saturating_sub(self.count) }
    pub(super) fn step(self, rows: isize) -> usize { self.start.saturating_add_signed(rows).min(self.max_start()) }
}

#[derive(Default)]
pub(super) struct AssetTree {
    pub(super) folders: BTreeMap<String, Vec<usize>>,
    pub(super) rows: Vec<(usize, usize)>,
    pub(super) search_rows: Vec<(usize, usize)>,
}

impl AssetTree {
    pub(super) fn new(assets: &[crate::external_projects::cocos::Asset]) -> Self {
        let mut tree = Self::default();
        for (index, asset) in assets.iter().enumerate() {
            if let Some((parent, _)) = asset.path.rsplit_once('/') {
                tree.folders.entry(parent.into()).or_default().push(index);
            }
        }
        for indices in tree.folders.values_mut() {
            indices.sort_unstable_by(|&left, &right| assets[right].directory.cmp(&assets[left].directory)
                .then(assets[left].path.cmp(&assets[right].path)));
        }
        tree
    }

    pub(super) fn update_rows(&mut self, assets: &[crate::external_projects::cocos::Asset], open: &BTreeSet<String>) {
        self.rows.clear();
        if !open.contains("assets") { return; }
        let mut next = self.folders.get("assets").into_iter().flatten().rev().map(|&index| (index, 0)).collect::<Vec<_>>();
        while let Some((index, depth)) = next.pop() {
            self.rows.push((index, depth));
            if open.contains(&assets[index].path) {
                next.extend(self.folders.get(&assets[index].path).into_iter().flatten().rev().map(|&index| (index, depth + 1)));
            }
        }
    }

    pub(super) fn search(&mut self, assets: &[crate::external_projects::cocos::Asset], query: &str) {
        self.search_rows.clear();
        if query.is_empty() { return; }
        let query = query.to_lowercase();
        self.search_rows.extend(assets.iter().enumerate().filter(|(_, asset)| !asset.directory && asset.path.to_lowercase().contains(&query))
            .map(|(index, _)| (index, 0)));
    }
}

#[derive(Default)]
pub(super) struct Preview {
    pub(super) moving: Option<link::movement::Move>,
    pub(super) moved: Option<link::movement::Draft>,
    pub(super) receiver: Option<mpsc::Receiver<Frame>>,
    pub(super) hidden: BTreeSet<usize>,
    pub(super) suppressed: BTreeSet<usize>,
    pub(super) outline: Cell<Option<(u64, usize, Option<[f32; 4]>)>>,
    pub(super) rerender: bool,
    pub(super) frame: Option<Frame>,
    pub(super) serial: u64,
    pub(super) zoom: Option<f32>,
    pub(super) pan: [f32; 2],
}

pub(super) struct Frame {
    pub(super) pixels: Option<Arc<image::RgbaImage>>,
    pub(super) status: &'static str,
    pub(super) camera: String,
    pub(super) clear: Option<[f32; 4]>,
    pub(super) reason: Option<String>,
}

impl Frame {
    pub(super) fn decoded(frame: crate::external_projects::cocos::Preview) -> Self {
        Self {
            pixels: frame.pixels.map(Arc::new), status: frame.status.label(),
            camera: frame.camera.as_ref().map_or_else(String::new, |camera| format!("Orthographic · {:.0} × {:.0} · RGBA8", camera.design_resolution[0], camera.design_resolution[1])),
            clear: frame.camera.as_ref().map(|camera| camera.clear.map(|channel| f32::from(channel) / 255.0)),
            reason: frame.issues.iter().find_map(|issue| issue.message.clone()),
        }
    }

    pub(super) fn unavailable(reason: impl Into<String>) -> Self {
        Self { pixels: None, status: "UNAVAILABLE", camera: String::new(), clear: None, reason: Some(reason.into()) }
    }
}

pub(super) struct Drag {
    pub(super) id: &'static str,
    pub(super) from: [f32; 2],
    pub(super) start: [f32; 2],
}

#[derive(Clone, Copy)]
pub(super) enum RetrySetting {
    Adapter(&'static str, bool),
    Prefetch(bool),
}

pub(super) const PREFETCH: &str = "ExternalProjectPrefetch";
pub(super) const PREFETCH_FILE: &str = "project-thumbnail-prefetch.ron";
