//! The Inspector owns at most one page of untinted 256px crops. The worker
//! loads one sheet per turn, never a page of full-size independent sources.
use super::{Cache, Dependencies, Entry, Job, Part, PreviewPaths, RECHECK, Sample, Source, Stamp};
use super::document_previews::clip::{ClipFrame, sheet};
use me_anim::anim2d::SpriteFrameRef;
use std::{path::Path, sync::{Arc, Weak}, time::Instant};

struct Slot {
    // A completed failure is checked again on changes. An absent Slot has
    // never been attempted and must not look like a cached failure.
    frame: Option<ClipFrame>,
    stamp: Stamp,
    checked: Instant,
    dependencies: Option<Arc<Dependencies>>,
}

#[derive(Default)]
pub(super) struct ClipFrames {
    pub(super) request: Option<Sample>,
    slots: Vec<Option<Slot>>,
    drawn: Option<(usize, [u8; 4])>,
}

pub(super) struct ClipBatch {
    frames: Arc<Vec<SpriteFrameRef>>,
    indices: Vec<usize>,
    pixels: Vec<Option<ClipFrame>>,
}

impl ClipBatch {
    pub(super) fn decode(&mut self, root: &Path, path: &Path, paths: Option<&PreviewPaths>,
        deps: &mut Dependencies, edge: u32, cancelled: impl Fn() -> bool)
    {
        let source = &self.frames[self.indices[0]];
        let slices = self.indices.iter().map(|&i| self.frames[i].sprite_slice_id);
        self.pixels = sheet(root, path, paths, deps, source, slices, edge, cancelled).unwrap_or_default();
    }
}

impl ClipFrames {
    pub(super) fn invalidate(&mut self) {
        self.slots.clear();
        self.drawn = None;
    }

    fn next(&self, capture: bool) -> Option<usize> {
        let request = self.request.as_ref()?;
        let current = request.index;
        let slot = self.slots.get(current)?;
        let Some(slot) = slot else { return Some(current) };
        if !capture {
            // Demand wins over lookahead. Keep at most one speculative source
            // in flight, so a rapid scrub cannot queue a page of stale reads.
            let count = self.slots.len();
            if let Some(next) = (1..count).map(|i| (current + i) % count).find(|&i| self.slots[i].is_none()) {
                return Some(next);
            }
        }
        (slot.checked.elapsed() >= RECHECK).then_some(current)
    }

    pub(super) fn accept(&mut self, batch: ClipBatch, stamp: Stamp, deps: Option<Arc<Dependencies>>, unchanged: bool) {
        let checked = Instant::now();
        let mut frames = batch.pixels.into_iter();
        for i in batch.indices {
            if unchanged {
                if let Some(slot) = self.slots[i].as_mut() { slot.checked = checked; }
                continue;
            }
            self.slots[i] = Some(Slot {
                frame: frames.next().flatten(), stamp, checked, dependencies: deps.clone(),
            });
            if self.drawn.is_some_and(|(drawn, _)| drawn == i) { self.drawn = None; }
        }
    }
}

impl Cache {
    pub(in crate::project_panel::thumbnails) fn select_clip(&mut self, request: Option<Sample>) {
        if self.clip.request.as_ref().map(|r| (&r.path, &r.frames))
            != request.as_ref().map(|r| (&r.path, &r.frames))
        {
            self.clear();
        }
        self.clip.request = request;
    }

    fn queue_clip(&mut self, source: &Source, capture: bool) {
        if !capture && let Some((seen, _)) = self.pending.get_mut(&source.path) {
            // Finish this one sheet even if playback moved on within the page.
            // Repeatedly cancelling a slow decode at each tick would starve it.
            *seen = self.frame;
            return;
        }
        let Some(index) = self.clip.next(capture) else { return };
        let frames = self.clip.request.as_ref().unwrap().frames.clone();
        let first = &frames[index];
        let by_guid = self.preview_paths.is_some() && !first.sprite_guid.is_zero();
        let mut indices = vec![index];
        for (i, frame) in frames.iter().enumerate() {
            if i != index && frame.sprite_guid == first.sprite_guid
                && (by_guid || frame.sprite_path == first.sprite_path)
            {
                indices.push(i);
            }
        }
        let slot = self.clip.slots[index].as_ref();
        self.submit(Job {
            clip: Some(ClipBatch { frames, indices, pixels: Vec::new() }),
            path: source.path.clone(), edge: self.edge, revision: self.revision,
            parts: vec![Part { crop: None, previous: slot.map(|s| s.stamp), pixels: None }],
            preview_paths: self.preview_paths.clone(), project_root: self.project_root.clone(),
            dependencies: slot.and_then(|s| s.dependencies.clone()),
            ticket: Weak::new(), disk_root: None,
            #[cfg(test)]
            disk_work: Default::default(),
        }, capture);
    }

    pub(super) fn request_clip(&mut self, source: &Source, capture: bool) {
        let request = self.clip.request.as_ref().unwrap();
        if request.path != source.path || request.index >= request.frames.len() { return; }
        self.clip.slots.resize_with(request.frames.len(), || None);
        let sample = (request.index, request.tint);
        self.queue_clip(source, capture);
        let Some(slot) = &self.clip.slots[sample.0] else {
            // The Inspector must not draw the last frame under the new tick.
            self.entries.clear();
            self.bytes = 0;
            self.clip.drawn = None;
            return;
        };
        if self.clip.drawn == Some(sample) && let Some(entry) = self.entries.get_mut(source) {
            entry.last_seen = self.frame;
            return;
        }
        self.version += 1;
        let entry = Entry {
            pixels: slot.frame.as_ref().map(|frame| me_asset::thumbnail::tinted_rgba8(&frame.pixels, sample.1)),
            version: self.version, last_seen: self.frame, held: false, checked: slot.checked,
            stamp: slot.stamp, dependencies: slot.dependencies.clone(), revalidating: false,
        };
        self.bytes = entry.bytes();
        self.entries.insert(source.clone(), entry);
        self.clip.drawn = Some(sample);
    }

    pub(in crate::project_panel::thumbnails) fn nearest_frame(&self) -> bool {
        self.clip.drawn.and_then(|(i, _)| self.clip.slots.get(i))
            .and_then(Option::as_ref).and_then(|s| s.frame.as_ref()).is_some_and(|frame| frame.nearest)
    }
}

#[cfg(test)]
impl Cache {
    pub(in crate::project_panel::thumbnails) fn clip_completed(&self) -> Vec<usize> {
        self.clip.slots.iter().enumerate().filter_map(|(i, slot)| slot.is_some().then_some(i)).collect()
    }
}

#[cfg(test)]
#[test]
fn clip_stream_rechecks_failed_sheet_and_rejects_cancelled_project_reply() {
    use crate::project_panel::tests::stage;
    use image::{Rgba, RgbaImage};
    use std::{fs, time::Duration};

    let project = stage();
    let path = project.path().join("assets/run.anim2d.ron");
    fs::write(&path, "()").unwrap();
    let source = Source { path: path.clone(), crop: None };
    let make = |name: &str| SpriteFrameRef {
        sprite_guid: Default::default(), sprite_path: format!("assets/{name}.png"), sprite_slice_id: 0,
    };
    let red = Rgba([255u8, 0, 0, 255]);
    let blue = Rgba([0u8, 0, 255, 255]);
    let save = |name: &str, color| RgbaImage::from_pixel(4, 4, color)
        .save(project.path().join(make(name).sprite_path)).unwrap();
    save("first", red);
    let mut sample = Sample { path, frames: Arc::new(vec![make("first"), make("missing"), make("third")]),
        index: 1, tint: [255; 4] };
    let mut cache = Cache::default();
    cache.set_project_root(project.path());
    let capture = |cache: &mut Cache, request: &Sample| {
        cache.select_clip(Some(request.clone()));
        cache.begin(1, 256);
        assert!(cache.request_detail(&source, true));
        cache.visible(&source).unwrap().pixels.as_ref().map(|image| image[(0, 0)])
    };
    assert_eq!(capture(&mut cache, &sample), None);
    assert_eq!(cache.clip_completed(), vec![1]);
    sample.index = 0;
    assert_eq!(capture(&mut cache, &sample), Some(red));
    save("missing", blue);
    cache.clip.slots[1].as_mut().unwrap().checked = Instant::now() - RECHECK;
    sample.index = 1;
    assert_eq!(capture(&mut cache, &sample), Some(blue));
    assert_eq!(cache.clip_completed(), vec![0, 1]);

    // The idle turn starts one speculative read. Hold the result until the
    // project has been replaced, as can happen between two UI frames.
    cache.begin(1, 256);
    assert!(cache.request_detail(&source, false));
    let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(reply.job.clip.as_ref().unwrap().indices, vec![2]);
    let replacement = stage();
    assert!(cache.set_project_root(replacement.path()));
    cache.arrived(reply);
    assert!(cache.clip_completed().is_empty());
    assert!(cache.visible(&source).is_none() && cache.pending.is_empty());
}

#[cfg(test)]
#[test]
fn clip_stream_moving_clock_finishes_inflight_work_and_reuses_loop() {
    use crate::project_panel::tests::stage;
    use image::{Rgba, RgbaImage};
    use std::{fs, time::Duration};
    let project = stage();
    let path = project.path().join("assets/cycle.anim2d.ron");
    fs::write(&path, "()").unwrap();
    let source = Source { path: path.clone(), crop: None };
    let frames = (0..3u8).map(|i| {
        let sprite_path = format!("assets/cycle{i}.png");
        RgbaImage::from_pixel(4, 4, Rgba([i, 0, 0, 255])).save(project.path().join(&sprite_path)).unwrap();
        SpriteFrameRef { sprite_guid: Default::default(), sprite_path, sprite_slice_id: 0 }
    }).collect::<Vec<_>>();
    let mut sample = Sample { path, frames: Arc::new(frames), index: 0, tint: [255; 4] };
    let mut cache = Cache::default();
    cache.set_project_root(project.path());
    cache.begin(1, 256);
    // Hold each reply for one extra playback tick, including loop wrap.
    for i in 0..3 {
        sample.index = i;
        cache.select_clip(Some(sample.clone()));
        assert!(cache.request_detail(&source, false));
        let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
        sample.index = (i + 1) % 3;
        cache.select_clip(Some(sample.clone()));
        assert!(cache.request_detail(&source, false));
        cache.arrived(reply);
        assert_eq!(cache.clip_completed().len(), i + 1);
    }
    for slot in cache.clip.slots.iter_mut().flatten() { slot.checked = Instant::now(); }
    for i in [0usize, 1, 2, 0, 1, 2] {
        sample.index = i;
        cache.select_clip(Some(sample.clone()));
        cache.begin(1, 256);
        assert!(cache.request_detail(&source, false));
        assert_eq!(cache.visible(&source).unwrap().pixels.as_ref().unwrap()[(0, 0)][0], i as u8);
    }
    assert_eq!(cache.stats.enqueued, 3);
}
