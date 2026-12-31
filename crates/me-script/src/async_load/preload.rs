//! Background asset preloading powered by `me_jobs::spawn_platform_io`.

use super::{Callback, LoadEventKind, PreloadItemResult};
use crate::asset_reads::ScriptAssetSources;
use crate::lifecycle::SlotKey;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};

pub(super) const MAX_PRELOAD_ITEMS: usize = 64;
pub(super) const MAX_ACTIVE_PRELOADS: usize = 16;
const MAX_CACHE_BYTES: usize = 16 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_ASSET_FILE_BYTES: u64 = 8 * 1024 * 1024;

pub(super) struct PreloadCache {
    limit: usize,
    total_bytes: usize,
    order: VecDeque<String>,
    entries: HashMap<String, Vec<u8>>,
}

impl Default for PreloadCache {
    fn default() -> Self {
        Self::with_limit(MAX_CACHE_BYTES)
    }
}

impl PreloadCache {
    pub(super) fn with_limit(limit: usize) -> Self {
        Self { limit, total_bytes: 0, order: VecDeque::new(), entries: HashMap::new() }
    }

    pub(super) fn get(&self, key: &str) -> Option<&[u8]> {
        self.entries.get(key).map(Vec::as_slice)
    }

    pub(super) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub(super) fn clear(&mut self) {
        self.order.clear();
        self.entries.clear();
        self.total_bytes = 0;
    }

    pub(super) fn insert(&mut self, key: String, bytes: Vec<u8>) {
        if bytes.len() > self.limit {
            return;
        }
        if let Some(prev) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.len());
            self.order.retain(|item| item != &key);
        }
        while self.total_bytes + bytes.len() > self.limit {
            let Some(oldest) = self.order.pop_front() else { break; };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.len());
            }
        }
        self.total_bytes += bytes.len();
        self.order.push_back(key.clone());
        self.entries.insert(key, bytes);
    }
}

struct WorkerOutcome {
    item: PreloadItemResult,
    cache_bytes: Option<Vec<u8>>,
}

pub(super) struct PreloadJob {
    pub(super) owner: Option<SlotKey>,
    pub(super) callback: Callback,
    total: usize,
    completed: usize,
    failed: usize,
    started_emitted: bool,
    canceled: Arc<AtomicBool>,
    cancel_emitted: bool,
    pending_items: Vec<Option<PreloadItemResult>>,
    incoming: Arc<Mutex<VecDeque<(usize, WorkerOutcome)>>>,
    _tasks: Vec<me_jobs::Task<()>>,
}

impl PreloadJob {
    pub(super) fn start(
        owner: Option<SlotKey>,
        references: Vec<String>,
        sources: Option<ScriptAssetSources>,
        project_root: Option<PathBuf>,
        cache: &PreloadCache,
        callback: Callback,
    ) -> Self {
        let total = references.len();
        let canceled = Arc::new(AtomicBool::new(false));
        let incoming = Arc::new(Mutex::new(VecDeque::new()));
        let mut tasks = Vec::new();
        let mut cached_outcomes = Vec::new();

        for (index, reference) in references.into_iter().enumerate() {
            if let Some(bytes) = cache.get(&reference) {
                cached_outcomes.push((index, WorkerOutcome {
                    item: PreloadItemResult {
                        reference: reference.clone(),
                        ok: true,
                        path: Some(reference),
                        bytes: bytes.len(),
                        from_cache: true,
                        error_code: None,
                        error_message: None,
                    },
                    cache_bytes: None,
                }));
                continue;
            }
            let out = incoming.clone();
            let flag = canceled.clone();
            let sources = sources.clone();
            let root = project_root.clone();
            let task = me_jobs::spawn_platform_io(async move {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                let outcome = load_one(reference, sources, root);
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                if let Ok(mut queue) = out.lock() {
                    queue.push_back((index, outcome));
                }
            });
            tasks.push(task);
        }

        if !cached_outcomes.is_empty() && let Ok(mut queue) = incoming.lock() {
            queue.extend(cached_outcomes);
        }

        Self {
            owner,
            callback,
            total,
            completed: 0,
            failed: 0,
            started_emitted: false,
            canceled,
            cancel_emitted: false,
            pending_items: vec![None; total],
            incoming,
            _tasks: tasks,
        }
    }

    pub(super) fn request_cancel(&mut self) -> bool {
        if self.canceled.swap(true, Ordering::Relaxed) {
            return false;
        }
        self._tasks.clear();
        true
    }

    pub(super) fn poll(&mut self, cache: &mut PreloadCache) -> (Vec<LoadEventKind>, bool) {
        let mut events = Vec::new();
        if self.canceled.load(Ordering::Relaxed) {
            if !self.cancel_emitted {
                self.cancel_emitted = true;
                events.push(LoadEventKind::Canceled);
            }
            return (events, true);
        }

        if !self.started_emitted {
            self.started_emitted = true;
            if self.total == 0 {
                events.push(LoadEventKind::Progress {
                    progress: 1.0,
                    phase: "complete",
                    completed: 0,
                    total: 0,
                    failed: 0,
                    current: None,
                });
                events.push(LoadEventKind::PreloadDone { items: Vec::new(), failed: 0, total: 0 });
                return (events, true);
            }
            events.push(LoadEventKind::Progress {
                progress: 0.0,
                phase: "loading",
                completed: 0,
                total: self.total,
                failed: 0,
                current: None,
            });
        }

        let drained: Vec<_> = self
            .incoming
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();

        for (index, outcome) in drained {
            if let Some(bytes) = outcome.cache_bytes {
                cache.insert(outcome.item.reference.clone(), bytes);
            }
            self.completed += 1;
            if !outcome.item.ok {
                self.failed += 1;
            }
            let current = outcome.item.reference.clone();
            self.pending_items[index] = Some(outcome.item);
            let progress = (self.completed as f32 / self.total as f32).clamp(0.0, 1.0);
            events.push(LoadEventKind::Progress {
                progress,
                phase: if self.completed == self.total { "complete" } else { "loading" },
                completed: self.completed,
                total: self.total,
                failed: self.failed,
                current: Some(current),
            });
        }

        if self.completed >= self.total {
            // Progress follows I/O completion. Results and the first error follow request order.
            let items: Vec<_> = std::mem::take(&mut self.pending_items).into_iter().map(|item| item.expect("each request completed once")).collect();
            if self.failed > 0 {
                let first = items.iter().find(|item| !item.ok);
                events.push(LoadEventKind::Failed {
                    code: first.and_then(|item| item.error_code).unwrap_or("preloadFailed").into(),
                    message: first.and_then(|item| item.error_message.clone()).unwrap_or_else(|| "One or more assets failed to preload".into()),
                    items: Some(items),
                    failed: self.failed,
                    total: self.total,
                });
            } else {
                events.push(LoadEventKind::PreloadDone { items, failed: 0, total: self.total });
            }
            return (events, true);
        }

        (events, false)
    }
}

#[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
fn load_one(reference: String, sources: Option<ScriptAssetSources>, project_root: Option<PathBuf>) -> WorkerOutcome {
    if reference.is_empty() || reference.len() > 1024 {
        return failed_outcome(reference, "invalidPath", "Asset reference must be 1 to 1024 UTF-8 bytes");
    }

    if let Some(sources) = sources {
        match read_from_sources(&sources, &reference) {
            Ok(bytes) => {
                return WorkerOutcome {
                    item: PreloadItemResult {
                        reference: reference.clone(),
                        ok: true,
                        path: Some(reference),
                        bytes: bytes.len(),
                        from_cache: false,
                        error_code: None,
                        error_message: None,
                    },
                    cache_bytes: Some(bytes),
                };
            }
            Err(err) if matches!(err.code(), "invalidPath" | "invalidType" | "unregistered") && project_root.is_some() => {}
            Err(err) => return failed_outcome(reference, err.code(), err.to_string()),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(root) = project_root {
        let normalized = reference.replace('\\', "/");
        if !normalized.starts_with("assets/") {
            return failed_outcome(reference, "invalidPath", "Expected a registered asset GUID or an assets/ path");
        }
        let path = std::path::Path::new(&normalized);
        let absolute = match me_project::contained_file(&root, path, "missing") {
            Ok(file) => file,
            Err(err) => return failed_outcome(reference, "missing", err.to_string()),
        };
        let metadata = match std::fs::symlink_metadata(&absolute) {
            Ok(meta) if meta.is_file() && !me_project::cache_paths::is_reparse_or_symlink(&meta) => meta,
            Ok(_) => return failed_outcome(reference, "invalidFile", "Asset must be a regular file without links"),
            Err(err) => return failed_outcome(reference, "missing", err.to_string()),
        };
        if metadata.len() > MAX_ASSET_FILE_BYTES {
            return failed_outcome(reference, "tooLarge", "Preloaded asset exceeds 8 MiB");
        }
        return match std::fs::read(&absolute) {
            Ok(bytes) => WorkerOutcome {
                item: PreloadItemResult {
                    reference,
                    ok: true,
                    path: Some(normalized),
                    bytes: bytes.len(),
                    from_cache: false,
                    error_code: None,
                    error_message: None,
                },
                cache_bytes: Some(bytes),
            },
            Err(err) => failed_outcome(reference, "readFailed", err.to_string()),
        };
    }

    failed_outcome(reference, "unavailable", "Asset source is unavailable")
}

fn read_from_sources(sources: &ScriptAssetSources, reference: &str) -> Result<Vec<u8>, crate::ScriptAssetReadError> {
    let lower = reference.to_ascii_lowercase();
    if lower.ends_with(".json") {
        return sources.read(reference, crate::asset_reads::AssetReadKind::Json).map(String::into_bytes);
    }
    if lower.ends_with(".txt") {
        return sources.read(reference, crate::asset_reads::AssetReadKind::Text).map(String::into_bytes);
    }
    match sources.read(reference, crate::asset_reads::AssetReadKind::Json) {
        Err(crate::ScriptAssetReadError::InvalidType) => {
            sources.read(reference, crate::asset_reads::AssetReadKind::Text).map(String::into_bytes)
        }
        result => result.map(String::into_bytes),
    }
}

fn failed_outcome(reference: String, code: &'static str, message: impl Into<String>) -> WorkerOutcome {
    WorkerOutcome {
        item: PreloadItemResult {
            reference,
            ok: false,
            path: None,
            bytes: 0,
            from_cache: false,
            error_code: Some(code),
            error_message: Some(message.into()),
        },
        cache_bytes: None,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn preload_reports_progress_as_ready_but_settles_in_request_order() {
    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    context.with(|ctx| {
        let callback = rquickjs::Persistent::save(&ctx, ctx.eval::<rquickjs::Function, _>("() => {}").unwrap());
        let mut cache = PreloadCache::default();
        cache.insert("a".into(), vec![1]);
        cache.insert("b".into(), vec![2, 3]);
        for fail in [false, true] {
            let mut job = PreloadJob::start(None, vec!["a".into(), "a".into(), "b".into()], None, None, &cache, callback.clone());
            // Hold back the first two requests until the next tick.
            let mut held = job.incoming.lock().unwrap().drain(..2).collect::<Vec<_>>();
            let (events, done) = job.poll(&mut cache);
            assert!(!done);
            assert!(matches!(events.last(), Some(LoadEventKind::Progress { current: Some(key), completed: 1, .. }) if key == "b"));
            if fail {
                held[0].1 = failed_outcome("a".into(), "missing", "first");
                held[1].1 = failed_outcome("a".into(), "readFailed", "second");
            }
            job.incoming.lock().unwrap().extend(held.into_iter().rev());
            let (events, done) = job.poll(&mut cache);
            assert!(done);
            match events.last().unwrap() {
                LoadEventKind::PreloadDone { items, total: 3, .. } if !fail => {
                    assert_eq!(items.iter().map(|item| item.bytes).collect::<Vec<_>>(), [1, 1, 2]);
                }
                LoadEventKind::Failed { code, items: Some(items), failed: 2, .. } if fail => {
                    assert_eq!(code, "missing");
                    assert_eq!(items.iter().map(|item| item.error_code).collect::<Vec<_>>(), [Some("missing"), Some("readFailed"), None]);
                }
                event => panic!("unexpected event {event:?}"),
            }
        }
    });
}
