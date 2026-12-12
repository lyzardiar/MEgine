//! Decode on a single bounded worker. Failed decodes are cached too, until the file changes.
use image::RgbaImage;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Weak, mpsc::{self, Receiver, SyncSender}},
    time::{Duration, Instant, SystemTime},
};

const MAX_BYTES: usize = 48 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;
const IN_FLIGHT: usize = 12;
const RECHECK: Duration = Duration::from_secs(1);

pub(super) struct Preview {
    pub original: [u32; 2],
    pub image: RgbaImage,
}

fn decode(path: &Path, edge: u32) -> Option<Preview> {
    if !crate::canvas_ops::image_asset(path) {
        let image = super::super::asset_previews::decode(path, edge)?;
        return Some(Preview { original: [image.width(), image.height()], image });
    }
    let mut input = image::ImageReader::open(path).ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    input.limits(limits);
    let image = input.decode().ok()?;
    let original = [image.width(), image.height()];
    let image = if image.width().max(image.height()) <= edge {
        image.into_rgba8()
    } else {
        image.thumbnail(edge, edge).into_rgba8()
    };
    Some(Preview { original, image })
}

type Stamp = Option<(u64, SystemTime)>;

struct Job {
    path: PathBuf,
    previous: Option<Stamp>,
    edge: u32,
    // Only pending entries on the UI thread hold a strong reference. Scrolling or
    // refreshing cancels queued work, including old jobs for a reused path.
    ticket: Weak<()>,
}

struct Reply {
    job: Job,
    stamp: Stamp,
    pixels: Option<Preview>,
}

impl Job {
    fn run(self) -> Reply {
        let stamp = std::fs::metadata(&self.path).ok()
            .filter(|meta| meta.is_file())
            .map(|meta| (meta.len(), meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
        let pixels = if stamp.is_some() && self.previous != Some(stamp) {
            std::panic::catch_unwind(|| decode(&self.path, self.edge)).ok().flatten()
                .filter(|p| p.image.width().min(p.image.height()) > 0 && p.image.width().max(p.image.height()) <= self.edge)
        } else {
            None
        };
        Reply { job: self, stamp, pixels }
    }
}

struct Worker {
    jobs: SyncSender<Job>,
    replies: Receiver<Reply>,
}

impl Worker {
    fn start() -> Option<Self> {
        let (jobs, work) = mpsc::sync_channel::<Job>(IN_FLIGHT);
        let (done, replies) = mpsc::sync_channel(IN_FLIGHT);
        std::thread::Builder::new().name("Project thumbnails".into()).spawn(move || {
            while let Ok(job) = work.recv() {
                if job.ticket.strong_count() == 0 { continue; }
                if done.send(job.run()).is_err() { break; }
            }
        }).ok()?;
        Some(Self { jobs, replies })
    }
}

pub(super) struct Entry {
    pub pixels: Option<Preview>,
    pub version: u64,
    last_seen: u64,
    checked: Instant,
    stamp: Stamp,
}

impl Entry {
    fn bytes(&self) -> usize {
        self.pixels.as_ref().map_or(0, |p| p.image.as_raw().capacity())
    }
}

#[derive(Default)]
pub(super) struct Cache {
    entries: HashMap<PathBuf, Entry>,
    worker: Option<Worker>,
    pending: HashMap<PathBuf, (u64, Arc<()>)>,
    revision: u64,
    edge: u32,
    frame: u64,
    version: u64,
    bytes: usize,
    #[cfg(test)]
    stats: Stats,
}

#[cfg(test)]
#[derive(Default, Debug)]
struct Stats {
    enqueued: usize,
    hits: usize,
    evicted: usize,
}

impl Cache {
    pub fn begin(&mut self, revision: u64, edge: u32) {
        self.frame += 1;
        if self.revision != revision || self.edge != edge {
            self.entries.clear();
            self.pending.clear();
            self.bytes = 0;
            self.revision = revision;
            self.edge = edge;
        }
        while let Some(reply) = self.worker.as_ref().and_then(|w| w.replies.try_recv().ok()) {
            if reply.job.ticket.strong_count() > 0 {
                self.pending.remove(&reply.job.path);
                self.accept(reply);
            }
        }
    }

    pub fn request(&mut self, path: &Path, capture: bool) {
        let cached = self.entries.get_mut(path);
        let previous = cached.map(|entry| {
            entry.last_seen = self.frame;
            (entry.stamp, entry.checked)
        });
        if previous.is_some_and(|(_, checked)| checked.elapsed() < RECHECK) {
            #[cfg(test)]
            { self.stats.hits += 1; }
            return;
        }
        if !capture {
            if let Some((seen, _)) = self.pending.get_mut(path) {
                *seen = self.frame;
                return;
            }
            if self.pending.len() >= IN_FLIGHT { return; }
        }
        let ticket = Arc::new(());
        let job = Job {
            path: path.to_owned(),
            previous: previous.map(|(stamp, _)| stamp),
            edge: self.edge,
            ticket: Arc::downgrade(&ticket),
        };
        if capture {
            // The screenshot path has no subsequent redraw to pick up a completed job.
            self.pending.remove(path);
            self.accept(job.run());
            self.entries.get_mut(path).unwrap().last_seen = self.frame;
        } else {
            if self.worker.is_none() { self.worker = Worker::start(); }
            if self.worker.as_ref().is_some_and(|w| w.jobs.try_send(job).is_ok()) {
                self.pending.insert(path.to_owned(), (self.frame, ticket));
                #[cfg(test)]
                { self.stats.enqueued += 1; }
            }
        }
    }

    fn accept(&mut self, reply: Reply) {
        let Reply { job, stamp, pixels } = reply;
        if job.previous == Some(stamp) {
            if let Some(entry) = self.entries.get_mut(&job.path) {
                entry.checked = Instant::now();
            }
            return;
        }
        self.version += 1;
        let entry = Entry {
            pixels,
            stamp,
            checked: Instant::now(),
            version: self.version,
            last_seen: 0,
        };
        self.bytes += entry.bytes();
        if let Some(old) = self.entries.insert(job.path, entry) {
            self.bytes -= old.bytes();
        }
    }

    pub fn visible(&self, path: &Path) -> Option<&Entry> {
        self.entries.get(path).filter(|e| e.last_seen == self.frame)
    }

    pub fn hide(&mut self) {
        self.pending.clear();
    }

    pub fn trim(&mut self) {
        self.pending.retain(|_, (seen, _)| *seen == self.frame);
        if self.bytes <= MAX_BYTES && self.entries.len() <= MAX_ENTRIES { return; }
        let mut inactive: Vec<_> = self.entries.iter()
            .filter(|(_, e)| e.last_seen != self.frame)
            .map(|(path, e)| (e.last_seen, path.clone())).collect();
        inactive.sort_unstable_by_key(|(frame, _)| *frame);
        for (_, path) in inactive {
            self.bytes -= self.entries.remove(&path).unwrap().bytes();
            #[cfg(test)]
            { self.stats.evicted += 1; }
            // Evict in batches to avoid sorting a full cache on each wheel tick.
            if self.bytes <= MAX_BYTES * 7 / 8 && self.entries.len() <= MAX_ENTRIES * 7 / 8 { break; }
        }
    }
}

#[cfg(test)]
mod tests;
