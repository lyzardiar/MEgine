//! Keep a single recently used sheet on the worker while scrolling consecutive slices.
//! The main thumbnail cache only contains downscaled pixels, never the source image.
use super::{Job, Stamp, disk::Input};
use image::{DynamicImage, GenericImageView, RgbaImage};
use std::{io::{BufRead, Cursor, Seek}, path::{Path, PathBuf}, sync::Arc, time::{Duration, Instant}};

const MAX_SHEET_BYTES: usize = 32 * 1024 * 1024;
pub(super) const IDLE: Duration = Duration::from_secs(2);

pub(super) struct Sheet {
    path: PathBuf,
    stamp: Stamp,
    revision: u64,
    used: Instant,
    pixels: DynamicImage,
}

pub(super) fn expire(recent: &mut Option<Sheet>) {
    if recent.as_ref().is_some_and(|sheet| sheet.used.elapsed() >= IDLE) { *recent = None; }
}

fn read(path: &Path) -> Option<DynamicImage> {
    read_image(image::ImageReader::open(path).ok()?)
}

fn read_image<R: BufRead + Seek>(mut input: image::ImageReader<R>) -> Option<DynamicImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    input.limits(limits);
    input.decode().ok()
}

// Slice rectangles are top-left source pixels. Taking a view before resampling avoids
// bleeding adjacent sprites into each other, even when one frame is only a few pixels.
fn thumbnail(image: &DynamicImage, crop: Option<[u32; 4]>, edge: u32) -> Option<RgbaImage> {
    if let Some(pixels) = image.as_rgba8() {
        let rect = crop.unwrap_or([0, 0, pixels.width(), pixels.height()]);
        let limit = if crop.is_some() { edge.min(48) } else { edge };
        return me_asset::thumbnail::rgba8(pixels, rect, limit);
    }
    let Some([x, y, w, h]) = crop else {
        if image.width().max(image.height()) <= edge { return Some(image.to_rgba8()); }
        return Some(image.thumbnail(edge, edge).into_rgba8());
    };
    if w == 0 || h == 0 || x.checked_add(w)? > image.width() || y.checked_add(h)? > image.height() {
        return None;
    }
    let view = image.view(x, y, w, h);
    // These are 18-pixel rows. Preserve enough detail for high DPI without caching
    // 160px textures for every sprite of a large sheet.
    let edge = edge.min(48);
    let largest = w.max(h);
    if largest <= edge { return Some(view.to_image()); }
    let scale = |n: u32| ((n * edge + largest / 2) / largest).max(1);
    Some(image::imageops::thumbnail(&*view, scale(w), scale(h)))
}

pub(super) fn fill(job: &mut Job, stamp: Stamp, recent: &mut Option<Sheet>) {
    if stamp.is_none() || job.parts.iter().all(|p| p.previous == Some(stamp)) { return; }
    if let Some(root) = job.project_root.as_ref() {
        let (pixels, deps) = super::super::super::document_previews::decode(root, &job.path, job.edge, || job.ticket.strong_count() == 0);
        job.dependencies = Some(Arc::new(deps));
        if let Some(part) = job.parts.iter_mut().find(|part| part.crop.is_none()) { part.pixels = pixels; }
        return;
    }
    if !super::super::supports_image(&job.path) {
        if let Some(item) = job.parts.iter_mut().find(|part| part.crop.is_none()) {
            item.pixels = super::super::super::asset_previews::decode(&job.path, job.edge);
        }
        return;
    }
    let has_slices = job.parts.iter().any(|part| part.crop.is_some());
    if !has_slices && let Some(root) = &job.disk_root
        && let Some(input) = Input::read(root, &job.path, job.edge, || job.ticket.strong_count() == 0)
    {
        let Some(part) = job.parts.first_mut() else { return };
        if let Some(pixels) = input.cached() {
            part.pixels = Some(pixels);
            #[cfg(test)]
            { job.disk_work.hits += 1; }
            return;
        }
        if job.ticket.strong_count() == 0 { return; }
        #[cfg(test)]
        { job.disk_work.decodes += 1; }
        part.pixels = read_image(image::ImageReader::with_format(Cursor::new(&input.bytes), input.format))
            .and_then(|image| thumbnail(&image, None, job.edge));
        if job.ticket.strong_count() > 0 && let Some(pixels) = &part.pixels {
            let stored = input.store(pixels);
            #[cfg(test)]
            { job.disk_work.writes += usize::from(stored); }
            #[cfg(not(test))]
            let _ = stored;
        }
        return;
    }
    if recent.as_ref().is_some_and(|s| s.used.elapsed() >= IDLE || s.revision != job.revision) {
        *recent = None;
    }
    let can_reuse = recent.as_ref().is_some_and(|s| s.path == job.path && s.stamp == stamp);
    let fresh;
    let image = if can_reuse {
        let sheet = recent.as_mut().unwrap();
        sheet.used = Instant::now();
        &sheet.pixels
    } else {
        if has_slices { *recent = None; }
        let Some(next) = read(&job.path) else { return };
        if has_slices && next.as_bytes().len() <= MAX_SHEET_BYTES {
            &recent.insert(Sheet { path: job.path.clone(), stamp, revision: job.revision,
                used: Instant::now(), pixels: next }).pixels
        } else {
            fresh = next;
            &fresh
        }
    };
    for part in &mut job.parts {
        if job.ticket.strong_count() == 0 { break; }
        if part.previous != Some(stamp) {
            part.pixels = thumbnail(image, part.crop, job.edge);
        }
    }
}

#[cfg(test)]
pub(super) fn decode(path: &Path, edge: u32) -> Option<RgbaImage> {
    thumbnail(&read(path)?, None, edge)
}
