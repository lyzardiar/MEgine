//! Decode one visible batch per source file. Failed decodes are cached until the file changes.
use super::Source;
use crate::inspector_anim2d::events::preview::Sample;
use crate::asset_db::refresh::PreviewPaths;
use super::super::{document_previews::{self, Dependencies}, preview_stamp::{PageChecks, PreviewStamp}};
use image::RgbaImage;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, SyncSender}},
    time::{Duration, Instant},
};

mod decode;
mod disk;
mod hdr;

pub(super) use hdr::supports as supports_hdr;

const MAX_BYTES: usize = 48 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;
// Feed a full frame of distinct visible sources. Keep speculative work capped
// independently so a reversal or a newly opened picker can still submit jobs.
const IN_FLIGHT: usize = super::atlas::UPLOADS_PER_FRAME;
const NORMAL_DEPTH: usize = 12;
const PREFETCH_DEPTH: usize = 10;
const MAX_ENCODED_INPUT: u64 = 64 * 1024 * 1024 + 1024;
const RECHECK: Duration = Duration::from_secs(1);

type Stamp = Option<(PreviewStamp, Option<PreviewStamp>)>;

fn stamp(path: &Path) -> Stamp {
    let file = PreviewStamp::observe(path)?;
    // Font collections may select another face without changing the font file.
    let sidecar = me_asset::is_font_asset(path)
        .then(|| me_asset::AssetMeta::sidecar_path(path))
        .and_then(|path| PreviewStamp::observe(&path));
    Some((file, sidecar))
}

struct Part {
    crop: Option<[u32; 4]>,
    previous: Option<Stamp>,
    pixels: Option<RgbaImage>,
}

#[derive(Default)]
struct ClipFrames {
    request: Option<Sample>,
    pixels: Vec<Option<document_previews::clip::ClipFrame>>,
    drawn: Option<(usize, [u8; 4])>,
}

// Only the UI owns the ticket. A decoder can borrow its flag without extending
// the request lifetime: revocation interrupts a reader already inside a file.
struct Ticket(Arc<AtomicBool>);

impl Drop for Ticket {
    fn drop(&mut self) { self.0.store(true, Ordering::Relaxed); }
}

struct Job {
    clip: Option<ClipFrames>,
    preview_paths: Option<Arc<PreviewPaths>>,
    path: PathBuf,
    parts: Vec<Part>,
    disk_root: Option<Arc<PathBuf>>,
    #[cfg(test)]
    disk_work: DiskWork,
    edge: u32,
    revision: u64,
    project_root: Option<Arc<PathBuf>>,
    dependencies: Option<Arc<Dependencies>>,
    // Scrolling or refreshing cancels queued work, including jobs for a reused path.
    ticket: Weak<AtomicBool>,
}

#[cfg(test)]
#[derive(Default)]
struct DiskWork {
    hits: usize,
    decodes: usize,
    writes: usize,
}

struct Reply {
    job: Job,
    stamp: Stamp,
}

impl Job {
    fn run(mut self, recent: Option<&decode::Recent>) -> Reply {
        let stamp = stamp(&self.path);
        if self.ticket.strong_count() > 0 && let Some(root) = &self.project_root
            && let Some(deps) = &self.dependencies && deps.changed(root) {
            for part in &mut self.parts { part.previous = None; }
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode::fill(&mut self, stamp, recent)));
        Reply { job: self, stamp }
    }
}

struct Worker {
    jobs: SyncSender<Job>,
    replies: Receiver<Reply>,
}

impl Worker {
    fn start() -> Option<Self> {
        // Allow one expensive file and a second, independent request to progress together.
        // A decoder can allocate up to 128 MiB, so do not scale linearly with CPU count.
        let workers = if std::thread::available_parallelism().is_ok_and(|cores| cores.get() >= 4) { 2 } else { 1 };
        Self::with_count(workers)
    }

    fn with_count(count: usize) -> Option<Self> {
        let (jobs, work) = mpsc::sync_channel::<Job>(IN_FLIGHT);
        let (done, replies) = mpsc::sync_channel(IN_FLIGHT);
        // Only the workers touch these locks. The UI uses try_send and try_recv.
        let work = Arc::new(Mutex::new(work));
        let recent = Arc::new(decode::Recent::default());
        for index in 0..count {
            let (work, recent, done) = (work.clone(), recent.clone(), done.clone());
            let thread = std::thread::Builder::new().name(format!("Project thumbnail {index}")).spawn(move || {
                loop {
                    let next = work.lock().unwrap().recv_timeout(decode::IDLE);
                    let job = match next {
                        Ok(job) => job,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            decode::expire(&recent);
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    let result = if job.ticket.strong_count() == 0 {
                        // Acknowledge cancelled jobs without opening the source.
                        Reply { job, stamp: None }
                    } else {
                        // Unrelated paths never wait for a sheet decode or resize.
                        decode::expire(&recent);
                        job.run(Some(recent.as_ref()))
                    };
                    if done.send(result).is_err() { break; }
                }
            });
            if thread.is_err() {
                if index == 0 { return None; }
                break;
            }
        }
        Some(Self { jobs, replies })
    }
}

pub(super) struct Entry {
    pub pixels: Option<RgbaImage>,
    pub version: u64,
    last_seen: u64,
    held: bool,
    checked: Instant,
    // A new Project index can reuse a path for different pixels. Hide the previous
    // entry until the worker validates its source stamp in the current index.
    revalidating: bool,
    stamp: Stamp,
    dependencies: Option<Arc<Dependencies>>,
}

impl Entry {
    fn bytes(&self) -> usize {
        self.pixels.as_ref().map_or(0, |p| p.as_raw().capacity()) + self.dependencies.as_ref().map_or(0, |deps| deps.bytes())
    }
}

#[derive(Default)]
pub(super) struct Cache {
    clip: ClipFrames,
    #[cfg(test)]
    pub(super) probe_depth: Option<usize>,
    preview_paths: Option<Arc<PreviewPaths>>,
    page_checks: Option<Arc<PageChecks>>,
    entries: HashMap<Source, Entry>,
    paths_changed: bool,
    project_root: Option<Arc<PathBuf>>,
    disk_enabled: bool,
    worker: Option<Worker>,
    // Keep cancelled paths until the worker acknowledges completion. Until
    // then a new viewport must not start a second decode of the same source.
    pending: HashMap<PathBuf, (u64, Option<Ticket>)>,
    revision: u64,
    edge: u32,
    frame: u64,
    version: u64,
    bytes: usize,
    holding: bool,
    #[cfg(test)]
    stats: Stats,
}

#[cfg(test)]
#[derive(Default, Debug)]
struct Stats {
    enqueued: usize,
    hits: usize,
    evicted: usize,
    disk_hits: usize,
    disk_decodes: usize,
    disk_writes: usize,
}

impl Cache {
    #[cfg(test)]
    pub(super) fn pixel_bytes(&self) -> usize { self.bytes }

    #[cfg(test)]
    pub(super) fn raster_bytes(&self) -> usize {
        self.entries.values().filter_map(|e| e.pixels.as_ref()).map(|p| p.as_raw().len()).sum()
    }

    #[cfg(test)]
    pub(super) fn decoded_versions(&self) -> u64 { self.version }
    #[cfg(test)]
    pub(super) fn disk_counts(&self) -> (usize, usize, usize) {
        (self.stats.disk_hits, self.stats.disk_decodes, self.stats.disk_writes)
    }

    pub(super) fn set_project_root(&mut self, root: &Path) -> bool {
        if self.project_root.as_deref().is_some_and(|previous| previous == root) { return false; }
        self.project_root = Some(Arc::new(root.to_owned()));
        self.preview_paths = None;
        self.page_checks = None;
        self.clear();
        true
    }

    pub(super) fn set_preview_paths(&mut self, paths: &Arc<PreviewPaths>, checks: Option<&Arc<PageChecks>>) {
        if self.preview_paths.as_ref().is_some_and(|previous| Arc::ptr_eq(previous, paths)) { return; }
        self.preview_paths = Some(Arc::clone(paths));
        self.page_checks = checks.cloned();
        self.paths_changed = true;
    }

    pub(super) fn set_disk_enabled(&mut self, enabled: bool) {
        if self.disk_enabled != enabled {
            self.disk_enabled = enabled;
            self.clear();
        }
    }

    pub(super) fn clear(&mut self) {
        self.clip.pixels.clear();
        self.clip.drawn = None;
        self.entries.clear();
        self.hide();
        self.bytes = 0;
    }

    pub fn begin(&mut self, revision: u64, edge: u32) {
        self.frame += 1;
        let checked = self.page_checks.take().filter(|page| page.revision == revision && page.checked.elapsed() < RECHECK);
        if self.edge != edge {
            self.clear();
        } else if self.paths_changed || self.revision != revision {
            self.hide();
            // An image and its crop are entirely described by the source stamp and
            // cache key. Scenes, material maps and import settings also depend on the
            // index, so they must be resolved again. Never revalidate on the UI thread.
            self.entries.retain(|source, entry| {
                let Some((stamp, None)) = entry.stamp else { return false };
                if entry.pixels.is_none() || entry.dependencies.is_some() || !super::supports_image(&source.path) {
                    return false;
                }
                entry.revalidating = true;
                if let Some(page) = &checked && page.stamps.get(&source.path) == Some(&stamp) {
                    entry.checked = page.checked;
                    entry.revalidating = false;
                }
                true
            });
            self.bytes = self.entries.values().map(Entry::bytes).sum();
        }
        self.paths_changed = false;
        self.revision = revision;
        self.edge = edge;
        while let Some(reply) = self.worker.as_ref().and_then(|w| w.replies.try_recv().ok()) {
            self.arrived(reply);
        }
    }

    fn arrived(&mut self, reply: Reply) {
        // A decoder may still hold the flag when its UI ticket has been revoked.
        let live = reply.job.ticket.upgrade().is_some_and(|flag| !flag.load(Ordering::Relaxed));
        self.pending.remove(&reply.job.path);
        if live {
            self.accept(reply, false);
        }
    }

    pub fn request_many<'a>(&mut self, sources: impl Iterator<Item = &'a Source>, capture: bool) {
        // Only dense grids trade resolution for throughput. Keep the original
        // decode budget for large tiles and the single-selection Inspector.
        let limit = if self.edge < 160 { IN_FLIGHT } else { NORMAL_DEPTH };
        #[cfg(test)]
        let limit = self.probe_depth.unwrap_or(limit);
        let mut grouped = HashMap::<&Path, usize>::new();
        let mut jobs: Vec<Job> = Vec::new();
        let mut seen = HashSet::new();
        let mut candidates = Vec::new();
        let mut has_rechecks = false;
        for key in sources {
            if !seen.insert(key) { continue; }
            let previous = self.entries.get_mut(key).map(|entry| {
                entry.last_seen = self.frame;
                (entry.stamp, (!entry.revalidating).then_some(entry.checked), entry.dependencies.clone())
            });
            if previous.as_ref().is_some_and(|(_, checked, _)| checked.is_some_and(|time| time.elapsed() < RECHECK)) {
                #[cfg(test)]
                { self.stats.hits += 1; }
                continue;
            }
            let path = key.path.as_path();
            if !capture && let Some((seen, _)) = self.pending.get_mut(path) {
                *seen = self.frame;
                continue;
            }
            if !capture && self.pending.len() >= limit { continue; }
            has_rechecks |= previous.is_some();
            candidates.push((key, previous));
        }
        // A dense grid can take longer than RECHECK to visit once. Giving each
        // expired row its original position would starve the bottom rows forever.
        // Keep new requests in paint order, then service the oldest checks first.
        if !capture && has_rechecks && candidates.len() + self.pending.len() > limit {
            candidates.sort_by_key(|(_, previous)| previous.as_ref().and_then(|(_, checked, _)| *checked));
        }
        for (key, previous) in candidates {
            let path = key.path.as_path();
            let idx = if let Some(&idx) = grouped.get(path) {
                idx
            } else {
                if !capture && self.pending.len() + jobs.len() >= limit { continue; }
                let idx = jobs.len();
                grouped.insert(path, idx);
                let document = document_previews::supports(path) || super::super::material_previews::supports(path);
                let external_model = super::super::model_previews::supports_external_buffers(path);
                jobs.push(Job {
                    clip: self.clip.request.clone().map(|request| ClipFrames { request: Some(request), ..Default::default() }),
                    path: key.path.clone(), parts: Vec::new(), edge: self.edge,
                    preview_paths: if document { self.preview_paths.clone() } else { None },
                    revision: self.revision, ticket: Weak::new(),
                    disk_root: self.project_root.clone().filter(|_| self.disk_enabled && !capture && super::supports_image(path)),
                    #[cfg(test)]
                    disk_work: DiskWork::default(),
                    project_root: self.project_root.clone().filter(|_| document || external_model),
                    dependencies: previous.as_ref().and_then(|(_, _, deps)| deps.clone()) });
                idx
            };
            jobs[idx].parts.push(Part { crop: key.crop, previous: previous.map(|(stamp, _, _)| stamp), pixels: None });
        }
        for mut job in jobs {
            let ticket = Ticket(Arc::new(AtomicBool::new(false)));
            job.ticket = Arc::downgrade(&ticket.0);
            if capture {
                // A one-shot export has no subsequent redraw to pick up a completed job.
                if let Some((_, pending)) = self.pending.get_mut(&job.path) { pending.take(); }
                self.accept(job.run(None), true);
            } else {
                if self.worker.is_none() { self.worker = Worker::start(); }
                let path = job.path.clone();
                if self.worker.as_ref().is_some_and(|w| w.jobs.try_send(job).is_ok()) {
                    self.pending.insert(path, (self.frame, Some(ticket)));
                    #[cfg(test)]
                    { self.stats.enqueued += 1; }
                }
            }
        }
    }

    // Visible requests always go first. Retain jobs that are still immediately ahead and
    // leave room for an abrupt reversal. Never recheck cached files until they are visible.
    pub(super) fn prefetch(&mut self, sources: &[Source]) {
        if sources.is_empty() { return; }
        // At minimum zoom a 4K viewport can pin more than MAX_ENTRIES.
        // Don't keep decoding a speculative row that trim must drop every frame.
        if self.entries.len() + sources.len() > MAX_ENTRIES
            && self.entries.values().filter(|e| e.last_seen == self.frame).count() + sources.len() > MAX_ENTRIES
        {
            return;
        }
        let mut waiting = Vec::new();
        for source in sources {
            if let Some((seen, _)) = self.pending.get_mut(&source.path) {
                *seen = self.frame;
            } else if let Some(entry) = self.entries.get_mut(source) {
                // Rank the next row above old pages without marking it visible.
                entry.last_seen = entry.last_seen.max(self.frame.saturating_sub(1));
            } else if self.pending.len() + waiting.len() < PREFETCH_DEPTH {
                waiting.push(source);
            }
        }
        if !waiting.is_empty() { self.request_many(waiting.into_iter(), false); }
    }

    fn accept(&mut self, reply: Reply, capture: bool) {
        let Reply { mut job, stamp } = reply;
        #[cfg(test)]
        {
            self.stats.disk_hits += job.disk_work.hits;
            self.stats.disk_decodes += job.disk_work.decodes;
            self.stats.disk_writes += job.disk_work.writes;
        }
        for part in job.parts {
            let key = Source { path: job.path.clone(), crop: part.crop };
            if part.previous == Some(stamp) {
                if let Some(entry) = self.entries.get_mut(&key) {
                    entry.checked = Instant::now();
                    entry.revalidating = false;
                }
                continue;
            }
            if let Some(frames) = &mut job.clip {
                self.clip.pixels = std::mem::take(&mut frames.pixels);
                self.clip.drawn = None;
            }
            self.version += 1;
            let pixels = part.pixels.filter(|p| p.width().min(p.height()) > 0 && p.width().max(p.height()) <= self.edge);
            let held = self.entries.get(&key).is_some_and(|entry| entry.held);
            let entry = Entry { pixels, stamp, checked: Instant::now(), revalidating: false, version: self.version, held,
                last_seen: if capture { self.frame } else { 0 }, dependencies: job.dependencies.clone() };
            self.bytes += entry.bytes();
            if let Some(old) = self.entries.insert(key, entry) { self.bytes -= old.bytes(); }
        }
    }

    pub fn visible(&self, source: &Source) -> Option<&Entry> {
        self.entries.get(source).filter(|e| !self.paths_changed && !e.revalidating && e.last_seen == self.frame)
    }

    pub(super) fn cached(&self, source: &Source) -> bool {
        self.entries.get(source).is_some_and(|entry| !self.paths_changed && !entry.revalidating && entry.pixels.is_some())
    }

    pub(super) fn select_clip(&mut self, request: Option<Sample>) {
        if self.clip.request.as_ref().map(|r| (&r.path, &r.frames))
            != request.as_ref().map(|r| (&r.path, &r.frames))
        {
            self.clear();
        }
        self.clip.request = request;
    }

    fn present_frame(&mut self, source: &Source) {
        let Some(request) = &self.clip.request else { return };
        let Some(entry) = self.entries.get_mut(source) else { return };
        let sample = (request.index, request.tint);
        if self.clip.drawn == Some(sample) { return; }
        self.bytes -= entry.bytes();
        entry.pixels = self.clip.pixels.get(request.index).and_then(Option::as_ref)
            .map(|frame| me_asset::thumbnail::tinted_rgba8(&frame.pixels, request.tint));
        self.bytes += entry.bytes();
        self.version += 1;
        entry.version = self.version;
        self.clip.drawn = Some(sample);
    }

    pub(super) fn nearest_frame(&self) -> bool {
        self.clip.drawn.and_then(|(i, _)| self.clip.pixels.get(i))
            .and_then(Option::as_ref).is_some_and(|frame| frame.nearest)
    }

    /// The Inspector retains just its current selection. Keep the worker across clicks,
    /// but revoke outstanding tickets before looking up the next asset.
    pub(super) fn request_detail(&mut self, source: &Source, capture: bool) -> bool {
        self.entries.retain(|key, _| key == source);
        self.bytes = self.entries.get(source).map_or(0, Entry::bytes);
        for (path, (_, ticket)) in &mut self.pending {
            if path != &source.path { ticket.take(); }
        }
        if !capture && self.worker.is_none() {
            self.worker = Worker::with_count(1);
            if self.worker.is_none() { return false; }
        }
        self.request_many(std::iter::once(source), capture);
        self.present_frame(source);
        self.trim();
        true
    }

    /// An obsolete version has priority for eviction. Current draws are pinned,
    /// including cells the atlas has not visited yet this frame.
    pub(super) fn eviction_rank(&self, source: &Source, version: u64) -> Option<u64> {
        match self.entries.get(source) {
            Some(entry) if entry.version == version => (entry.last_seen != self.frame && !entry.held).then_some(entry.last_seen),
            _ => Some(0),
        }
    }

    pub(super) fn hold_visible(&mut self, hold: bool) {
        if self.holding == hold { return; }
        self.holding = hold;
        // Pin only the outgoing frame. Files visited in the Inspector while the
        // tab is hidden still participate in ordinary eviction.
        for entry in self.entries.values_mut() {
            entry.held = hold && entry.last_seen == self.frame;
        }
    }

    pub fn hide(&mut self) {
        for (_, ticket) in self.pending.values_mut() { ticket.take(); }
    }

    pub fn trim(&mut self) {
        for (seen, ticket) in self.pending.values_mut() {
            if *seen != self.frame { ticket.take(); }
        }
        if self.bytes <= MAX_BYTES && self.entries.len() <= MAX_ENTRIES { return; }
        let mut inactive: Vec<_> = self.entries.iter()
            .filter(|(_, e)| e.last_seen != self.frame && !e.held)
            .map(|(source, e)| (e.last_seen, source.clone())).collect();
        inactive.sort_unstable_by_key(|(frame, _)| *frame);
        for (_, source) in inactive {
            self.bytes -= self.entries.remove(&source).unwrap().bytes();
            #[cfg(test)]
            { self.stats.evicted += 1; }
            // Evict in batches to avoid sorting a full cache on each wheel tick.
            if self.bytes <= MAX_BYTES * 7 / 8 && self.entries.len() <= MAX_ENTRIES * 7 / 8 { break; }
        }
    }
}

#[cfg(test)]
mod tests;
