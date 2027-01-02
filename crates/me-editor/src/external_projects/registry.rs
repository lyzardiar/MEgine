use super::{Adapter, Dataset, Declaration, Issue, Probe, ReadError, Scene, Session, Source, cocos};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}, mpsc};

pub(crate) enum JobResult {
    Opened,
    Refreshed,
    Rejected(Probe),
    Choose { root: PathBuf, matches: Vec<(Declaration, Probe)> },
}

enum Completion {
    Ready { probe: Probe, fingerprint: String, data: Dataset, viewport: Option<(String, cocos::Preview)>, source: Source, base_issues: usize },
    Document { scene: Scene, reads: u64, viewport: Option<(String, cocos::Preview)>, linked_source: Option<Source> },
    Rejected(Probe),
    Choose(Vec<(Declaration, Probe)>),
}

enum Event {
    Progress(Probe),
    Complete(Completion),
}

/// A single worker updates these counters. The UI samples them without
/// copying the probe or queueing one event per file.
#[derive(Default)]
struct ScanProgress {
    indexed: AtomicUsize,
    index_complete: AtomicBool,
    verified: AtomicUsize,
}

impl ScanProgress {
    fn label(&self) -> Option<String> {
        let complete = self.index_complete.load(Ordering::Acquire);
        let indexed = self.indexed.load(Ordering::Relaxed);
        let verified = self.verified.load(Ordering::Relaxed);
        if !complete {
            return (indexed != 0).then(|| format!("Indexing · {indexed} files"));
        }
        if verified == 0 {
            Some(format!("Reading metadata and scenes · {indexed} files"))
        } else if verified <= indexed {
            Some(format!("Verifying · {verified} / {indexed} files"))
        } else {
            Some(format!("Verifying · {verified} files"))
        }
    }
}

struct Pending {
    root: PathBuf,
    refresh: bool,
    request: u64,
    cancelled: Arc<AtomicBool>,
    progress: Option<Arc<ScanProgress>>,
    rx: mpsc::Receiver<Event>,
}

pub(crate) struct Registry {
    adapters: BTreeMap<&'static str, &'static dyn Adapter>,
    settings: Option<PathBuf>,
    enabled: BTreeSet<String>,
    serial: u64,
    generation: u64,
    pending: Option<Pending>,
    immediate: Option<JobResult>,
    loading: Option<Probe>,
    session: Option<Session>,
    creator_engine: Option<PathBuf>,
}

impl Default for Registry {
    fn default() -> Self {
        let path = settings_dir().join("external-adapters.ron");
        Self::with_settings(Some(path))
    }
}

impl Registry {
    pub fn memory() -> Self { Self::with_settings(None) }

    pub(crate) fn user_settings_dir(&self) -> Option<&Path> {
        self.settings.as_deref()?.parent()
    }

    pub(crate) fn with_settings(settings: Option<PathBuf>) -> Self {
        let enabled = settings.as_ref().and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| ron::from_str(&text).ok()).unwrap_or_default();
        let mut registry = Self { adapters: BTreeMap::new(), settings, enabled, serial: 0, generation: 0, pending: None, immediate: None, loading: None, session: None, creator_engine: None };
        registry.register(&cocos::COCOS).expect("valid built-in Cocos Creator adapter");
        registry
    }

    pub(super) fn register(&mut self, adapter: &'static dyn Adapter) -> Result<(), &'static str> {
        let declaration = adapter.declaration();
        if declaration.api_major != 1 { return Err("API_MAJOR_MISMATCH"); }
        if declaration.id.is_empty() || self.adapters.contains_key(declaration.id) { return Err("DUPLICATE_ADAPTER"); }
        self.adapters.insert(declaration.id, adapter);
        Ok(())
    }

    pub fn set_creator_engine(&mut self, installation: &Path) -> Result<(), String> {
        if self.busy() || self.session.is_some() { return Err("Choose the Creator installation before opening a project.".into()); }
        let mut source = Source::new(installation, Arc::new(AtomicBool::new(false)))
            .map_err(|_| "Expected an existing Creator installation without filesystem links.".to_owned())?;
        let installation = source.root().to_owned();
        source.configure_creator(Some(&installation))
            .map_err(|_| format!("Expected a Cocos Creator {} installation with editor assets.", cocos::VERSION))?;
        self.creator_engine = Some(installation);
        Ok(())
    }

    pub fn creator_engine(&self) -> Option<&Path> { self.creator_engine.as_deref() }

    pub fn list(&self) -> Vec<(Declaration, bool)> {
        self.adapters.values().map(|adapter| {
            let declaration = adapter.declaration();
            (declaration, self.enabled.contains(declaration.id))
        }).collect()
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), String> {
        if !self.adapters.contains_key(id) { return Err("Unknown adapter.".into()); }
        if self.enabled.contains(id) == enabled { return Ok(()); }
        let mut next = self.enabled.clone();
        if enabled { next.insert(id.to_owned()); } else { next.remove(id); }
        if let Some(path) = &self.settings {
            fs::create_dir_all(path.parent().ok_or("Missing settings directory.")?).map_err(|error| error.to_string())?;
            me_project::atomic_ron(path, &next, true).map_err(|error| error.to_string())?;
        }
        self.enabled = next;
        if !enabled {
            // A probe job can be considering every enabled adapter.
            self.cancel();
            if self.session.as_ref().is_some_and(|session| session.probe.declaration.is_some_and(|item| item.id == id)) {
                self.close();
            }
        }
        Ok(())
    }

    pub fn scan_status(&self) -> Option<String> { self.pending.as_ref()?.progress.as_ref()?.label() }
    pub fn session(&self) -> Option<&Session> { self.session.as_ref() }
    pub fn busy(&self) -> bool { self.pending.is_some() }
    pub fn loading(&self) -> Option<&Probe> { self.loading.as_ref() }
    pub fn take_viewport(&mut self) -> Option<(String, cocos::Preview)> { self.session.as_mut()?.viewport.take() }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn checked_session(&self, id: u64, generation: u64) -> Result<&Session, &'static str> {
        let session = self.session().filter(|session| session.id == id).ok_or("SESSION_CLOSED")?;
        if session.generation != generation { return Err("STALE_GENERATION"); }
        Ok(session)
    }

    pub fn start_open(&mut self, root: PathBuf) { self.start(root, None, false, None); }
    pub fn start_with(&mut self, root: PathBuf, id: &str) { self.start(root, Some(id), false, None); }

    pub fn start_refresh(&mut self, viewport_scene: Option<String>) {
        if let Some(session) = &self.session {
            let root = session.root.clone();
            let id = session.probe.declaration.map(|item| item.id);
            let selected = viewport_scene.map(|id| session.data.scenes.iter()
                .find(|scene| scene.id == id && scene.path.ends_with(".prefab"))
                .map_or(id, |scene| scene.path.clone()));
            self.start(root, id, true, selected);
        }
    }

    pub fn start_prefab(&mut self, path: &str) -> Result<(), String> {
        self.start_document(path, false)
    }

    pub fn start_linked_reload(&mut self, path: &str) -> Result<(), String> {
        self.start_document(path, true)
    }

    pub fn linked_document_matches(&self, path: &str) -> bool {
        self.session.as_ref().is_some_and(|session| !session.stale
            && session.data.assets.entries().iter().any(|asset| !asset.directory && asset.path == path
                && matches!(asset.kind.as_str(), "scene" | "prefab"))
            && session.source.linked_document_matches(path))
    }

    fn start_document(&mut self, path: &str, linked: bool) -> Result<(), String> {
        if self.busy() { return Err("An external project job is already running.".into()); }
        let session = self.session.as_ref().ok_or("Open a Creator project first.")?;
        if session.stale { return Err("Refresh the changed project before opening a document.".into()); }
        if linked {
            if session.probe.declaration.is_none_or(|adapter| adapter.id != "cocos.creator") {
                return Err("Open a Creator project first.".into());
            }
            let indexed = path.starts_with("assets/") && session.data.assets.entries().iter().any(|asset| {
                !asset.directory && asset.path == path && (asset.kind == "prefab" && path.ends_with(".prefab")
                    || asset.kind == "scene" && path.ends_with(".scene"))
            });
            if !indexed { return Err(format!("Creator document not found in the current index: {path}")); }
            session.source.ensure_current().map_err(|_| "The source changed. Refresh the project first.")?;
            // A scene may already contain an expanded copy of this prefab.
            // Replacing the prefab alone would leave a stale instance in memory.
            if path.ends_with(".prefab") && session.data.scenes.iter().any(|scene| {
                scene.path.ends_with(".scene") && std::iter::once(scene).chain(scene.serialized.as_deref())
                    .any(|view| view.references.iter().any(|reference| reference.target_path.as_deref() == Some(path)))
            }) {
                return Err("A loaded scene references this prefab. Refresh the full project.".into());
            }
        } else if !path.ends_with(".prefab") || !session.data.assets.entries().iter().any(|asset| asset.kind == "prefab" && asset.path == path) {
            return Err(format!("Prefab not found in the current index: {path}"));
        }
        let root = session.root.clone();
        let assets = Arc::clone(&session.data.assets);
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut source = session.source.fork(Arc::clone(&cancelled));
        self.serial += 1;
        let request = self.serial;
        let mut probe = session.probe.clone();
        probe.request_id = request;
        probe.stage = if linked { "Refresh" } else { "Open" };
        let path = path.to_owned();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("external-document".into()).spawn(move || {
            let _ = tx.send(Event::Progress(probe.clone()));
            let result = (|| {
                if linked { source.begin_linked_reload(&path).map_err(|error| error.issue(&path))?; }
                let scene = cocos::read_document(&source, &assets, &path)?;
                let viewport = render_viewport(&scene);
                if linked { source.finish_linked_reload(&path, cocos::linked_dependencies(&scene))?; }
                Ok((scene, viewport))
            })();
            probe.source_reads += source.reads();
            let completed = match source.ensure_current() {
                Err(error) => reject(probe, error.issue(&path)),
                Ok(()) => match result {
                    Ok((scene, viewport)) => Completion::Document { viewport, scene, reads: source.reads(), linked_source: linked.then_some(source) },
                    Err(issue) => reject(probe, issue),
                }
            };
            let _ = tx.send(Event::Complete(completed));
        }).map_err(|error| error.to_string())?;
        self.immediate = None;
        self.pending = Some(Pending { root, refresh: linked, request, cancelled, progress: None, rx });
        Ok(())
    }

    pub fn cancel(&mut self) {
        if let Some(pending) = self.pending.take() { pending.cancelled.store(true, Ordering::Relaxed); }
        self.immediate = None;
        self.loading = None;
    }

    pub fn close(&mut self) {
        self.cancel();
        self.session = None;
    }

    fn start(&mut self, root: PathBuf, selected: Option<&str>, refresh: bool, viewport_scene: Option<String>) {
        self.cancel();
        self.serial += 1;
        let request = self.serial;
        let adapters: Vec<_> = self.adapters.iter().filter(|(id, _)| self.enabled.contains(**id) && selected.is_none_or(|which| which == **id))
            .map(|(_, adapter)| *adapter).collect();
        if adapters.is_empty() {
            let mut probe = Probe::rejected("ADAPTER_DISABLED", Issue::new("info", "ADAPTER_DISABLED", ""));
            probe.declaration = selected.and_then(|id| self.adapters.get(id)).or_else(|| self.adapters.values().next()).map(|adapter| adapter.declaration());
            probe.stage = "Probe";
            probe.request_id = request;
            probe.root = Some(root);
            self.immediate = Some(JobResult::Rejected(probe));
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let worker_root = root.clone();
        let creator_engine = self.creator_engine.clone();
        let worker_cancelled = Arc::clone(&cancelled);
        let progress = Arc::new(ScanProgress::default());
        let worker_progress = Arc::clone(&progress);
        let result = std::thread::Builder::new().name("external-project".into()).spawn(move || {
            let result = open(&worker_root, &adapters, request, worker_cancelled, refresh, viewport_scene.as_deref(), creator_engine.as_deref(), &worker_progress, &tx);
            let _ = tx.send(Event::Complete(result));
        });
        if let Err(error) = result {
            let mut probe = Probe::rejected("IO_ERROR", ReadError::from(error).issue(""));
            probe.root = Some(root);
            probe.request_id = request;
            probe.stage = "Probe";
            self.immediate = Some(JobResult::Rejected(probe));
            return;
        }
        self.pending = Some(Pending { root, refresh, request, cancelled, progress: Some(progress), rx });
    }

    pub fn poll(&mut self) -> Option<JobResult> {
        if let Some(result) = self.immediate.take() { return Some(result); }
        let pending = self.pending.as_ref()?;
        let complete = loop {
            match pending.rx.try_recv() {
                Ok(Event::Progress(probe)) => self.loading = Some(probe),
                Ok(Event::Complete(result)) => break result,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    let mut probe = Probe::rejected("IO_ERROR", Issue::new("error", "IO_ERROR", ""));
                    probe.root = Some(pending.root.clone());
                    probe.request_id = pending.request;
                    probe.stage = "Open";
                    break Completion::Rejected(probe);
                }
            }
        };
        let pending = self.pending.take()?;
        self.loading = None;
        Some(match complete {
            Completion::Rejected(probe) => {
                if (pending.refresh || (probe.status == "SOURCE_CHANGED" && self.session.as_ref().is_some_and(|s| probe.root.as_ref() == Some(&s.root))))
                    && let Some(session) = &mut self.session { session.stale = true; }
                JobResult::Rejected(probe)
            }
            Completion::Choose(matches) => JobResult::Choose { root: pending.root, matches },
            Completion::Document { scene, reads, viewport, linked_source } => {
                let session = self.session.as_mut()?;
                self.generation += 1;
                session.generation = self.generation;
                session.probe.source_reads += reads;
                if let Some(source) = linked_source {
                    session.probe.request_id = pending.request;
                    session.probe.stage = "Refresh";
                    session.probe.source_fingerprint = source.fingerprint();
                    session.fingerprint = session.probe.source_fingerprint.clone().unwrap_or_default();
                    session.source = source;
                }
                // Only the most recently opened prefab owns decoded preview resources.
                session.data.scenes.retain(|scene| !scene.path.ends_with(".prefab"));
                session.data.issues.truncate(session.base_issues);
                let is_scene = scene.path.ends_with(".scene");
                if is_scene {
                    if let Some(previous) = session.data.scenes.iter().find(|old| old.path == scene.path) {
                        // Some nested-instance diagnostics name the dependency,
                        // not the scene. Remove only this scene's occurrences.
                        let mut old = previous.issues.iter().peekable();
                        session.data.issues.retain(|issue| old.next_if_eq(&issue).is_none());
                    }
                    session.data.issues.retain(|issue| issue.path != scene.path);
                }
                session.data.issues.extend(scene.issues.iter().cloned());
                if let Some((_, frame)) = &viewport { session.data.issues.extend(frame.issues.iter().cloned()); }
                if is_scene { session.base_issues = session.data.issues.len(); }
                if let Some(previous) = session.data.scenes.iter_mut().find(|old| old.path == scene.path) {
                    *previous = scene;
                } else {
                    session.data.scenes.push(scene);
                }
                session.viewport = viewport;
                JobResult::Refreshed
            }
            Completion::Ready { probe, fingerprint, data, viewport, source, base_issues } => {
                self.generation += 1;
                let id = if pending.refresh { self.session.as_ref()?.id } else { pending.request };
                let root = probe.root.clone().unwrap_or(pending.root);
                self.session = Some(Session { root, id, generation: self.generation, stale: false, fingerprint, probe, data, viewport, source, base_issues });
                if pending.refresh { JobResult::Refreshed } else { JobResult::Opened }
            }
        })
    }
}

impl Drop for Registry { fn drop(&mut self) { self.cancel(); } }

pub(crate) fn settings_dir() -> PathBuf {
    if cfg!(windows) && let Some(app_data) = std::env::var_os("APPDATA") { return PathBuf::from(app_data).join("MEgine"); }
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") { return PathBuf::from(config).join("megine"); }
    if let Some(home) = std::env::home_dir() { return home.join(".config/megine"); }
    std::env::temp_dir().join("megine")
}

pub(crate) fn default_export_dir() -> PathBuf { settings_dir() }

fn open(root: &Path, adapters: &[&'static dyn Adapter], request_id: u64, cancelled: Arc<AtomicBool>, refresh: bool, viewport_scene: Option<&str>, creator_engine: Option<&Path>, progress: &ScanProgress, tx: &mpsc::Sender<Event>) -> Completion {
    let mut source = match Source::new(root, cancelled) {
        Ok(source) => source,
        Err(error) => {
            let issue = error.issue("");
            let mut probe = Probe::rejected(issue.code, issue);
            probe.stage = if refresh { "Refresh" } else { "Probe" };
            probe.root = Some(root.to_owned());
            probe.request_id = request_id;
            return Completion::Rejected(probe);
        }
    };
    let mut probes: Vec<_> = adapters.iter().map(|adapter| {
        source.set_markers(adapter.declaration().markers);
        let mut probe = adapter.probe(&source);
        probe.declaration = Some(adapter.declaration());
        probe.creator_engine = creator_engine.map(Path::to_owned);
        probe.stage = "Probe";
        probe.root = Some(source.root().to_owned());
        probe.request_id = request_id;
        probe.source_reads = source.reads();
        (*adapter, probe)
    }).collect();
    let matches: Vec<_> = probes.iter().filter(|(_, probe)| matches!(probe.status, "MATCHED" | "VERSION_UNKNOWN" | "VERSION_UNSUPPORTED"))
        .map(|(adapter, probe)| (adapter.declaration(), probe.clone())).collect();
    if matches.len() > 1 { return Completion::Choose(matches); }
    probes.sort_by_key(|(_, probe)| match probe.status { "MATCHED" => 0, "VERSION_UNKNOWN" | "VERSION_UNSUPPORTED" => 1, "NOT_RECOGNIZED" => 3, _ => 2 });
    let (adapter, mut probe) = probes.remove(0);
    if probe.status != "MATCHED" { return Completion::Rejected(probe); }
    probe.stage = if refresh { "Refresh" } else { "Open" };
    let _ = tx.send(Event::Progress(probe.clone()));
    let capture = (|| {
        source.set_markers(adapter.declaration().markers);
        let live_markers = source.marker_files().map(|path| source.file(path).map(|bytes| (path, bytes))).collect::<Result<Vec<_>, _>>()?;
        if adapter.declaration().id == "cocos.creator" { source.configure_creator(creator_engine)?; }
        source.capture_snapshot(&|path| adapter.retain_file(path), &progress.indexed)?;
        progress.index_complete.store(true, Ordering::Release);
        for (path, live) in live_markers {
            if source.file(path)? != live { return Err(ReadError::Changed); }
        }
        let frozen_probe = adapter.probe(&source);
        if frozen_probe.status != probe.status || frozen_probe.name != probe.name || frozen_probe.version != probe.version { return Err(ReadError::Changed); }
        Ok(())
    })();
    probe.source_reads = source.reads();
    if let Err(error) = capture { return reject(probe, error.issue("")); }
    probe.source_fingerprint = source.fingerprint();
    let data = adapter.open(&source, &probe).and_then(|mut data| {
        data.issues.extend(source.issues().iter().cloned());
        let base_issues = data.issues.len();
        if let Some(path) = viewport_scene.filter(|path| path.ends_with(".prefab"))
            && data.assets.entries().iter().any(|entry| entry.path == path && entry.kind == "prefab") {
            let prefab = cocos::read_document(&source, &data.assets, path)?;
            data.issues.extend(prefab.issues.iter().cloned());
            data.scenes.push(prefab);
        }
        let scene = if let Some(id) = viewport_scene { data.scenes.iter().find(|scene| scene.id == id || scene.path == id) }
            else if !refresh && data.scenes.len() == 1 { data.scenes.first() } else { None };
        let viewport = scene.and_then(render_viewport);
        if let Some((_, frame)) = &viewport { data.issues.extend(frame.issues.iter().cloned()); }
        let base_issues = if scene.is_some_and(|scene| scene.path.ends_with(".prefab")) { base_issues } else { data.issues.len() };
        Ok((data, viewport, base_issues))
    });
    let validation = source.validate_snapshot(&progress.verified);
    probe.source_reads = source.reads();
    if let Err(error) = validation { return reject(probe, error.issue("")); }
    match data {
        Ok((data, viewport, base_issues)) => {
            source.compact();
            Completion::Ready { fingerprint: source.fingerprint().unwrap_or_default(), probe, data, viewport, source, base_issues }
        }
        Err(issue) => reject(probe, issue),
    }
}

fn render_viewport(scene: &Scene) -> Option<(String, cocos::Preview)> {
    let prepared = scene.preview.as_ref()?;
    let [width, height] = prepared.preview_dimensions();
    prepared.render(width, height, 1.0).ok().map(|frame| (scene.id.clone(), frame))
}

fn reject(mut probe: Probe, issue: Issue) -> Completion {
    probe.status = issue.code;
    probe.issues.push(issue);
    Completion::Rejected(probe)
}
