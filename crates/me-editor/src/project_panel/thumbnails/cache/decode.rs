//! Keep a single recently used sheet on the worker while scrolling consecutive slices.
//! The main thumbnail cache only contains downscaled pixels, never the source image.
use super::{Job, MAX_ENCODED_INPUT, Stamp, disk::Input, hdr};
use image::{DynamicImage, GenericImageView, ImageFormat, ImageReader, RgbaImage};
use std::{io::{BufRead, Cursor, Read, Seek}, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::{Duration, Instant}};

const MAX_SHEET_BYTES: usize = 32 * 1024 * 1024;
pub(super) const IDLE: Duration = Duration::from_secs(2);

pub(super) struct Sheet {
    path: PathBuf,
    stamp: Stamp,
    revision: u64,
    used: Instant,
    pixels: Arc<DynamicImage>,
}

pub(super) type Recent = Mutex<Option<Sheet>>;

pub(super) fn expire(recent: &Recent) {
    if let Ok(mut slot) = recent.try_lock()
        && slot.as_ref().is_some_and(|sheet| sheet.used.elapsed() >= IDLE)
    {
        *slot = None;
    }
}

fn sheet_image(
    job: &Job,
    stamp: Stamp,
    recent: Option<&Recent>,
    load: impl FnOnce(&Path) -> Option<DynamicImage>,
) -> Option<Arc<DynamicImage>> {
    if job.ticket.strong_count() == 0 {
        return None;
    }
    if let Some(recent) = recent && let Ok(mut slot) = recent.lock() {
        if slot.as_ref().is_some_and(|sheet| sheet.used.elapsed() >= IDLE || sheet.revision != job.revision) {
            *slot = None;
        }
        if let Some(sheet) = slot.as_mut().filter(|sheet| sheet.path == job.path && sheet.stamp == stamp) {
            sheet.used = Instant::now();
            return Some(Arc::clone(&sheet.pixels));
        }
    }
    // No cache lock is held during load. A replacement can evict the cached
    // reference while the other worker is still resizing its own reference.
    let pixels = Arc::new(load(&job.path)?);
    if job.ticket.strong_count() == 0 {
        return None;
    }
    if pixels.as_bytes().len() <= MAX_SHEET_BYTES
        && let Some(recent) = recent
        && let Ok(mut slot) = recent.lock()
    {
        *slot = Some(Sheet {
            path: job.path.clone(), stamp, revision: job.revision,
            used: Instant::now(), pixels: Arc::clone(&pixels),
        });
    }
    Some(pixels)
}

fn read(path: &Path) -> Option<DynamicImage> {
    let input = ImageReader::open(path).ok()?;
    if input.format() != Some(ImageFormat::Jpeg) {
        return read_image(input);
    }
    // The JPEG decoder buffers the encoded stream before checking dimensions.
    // Taking only the allowed bytes also bounds files being appended concurrently.
    let reader = input.into_inner();
    if reader.get_ref().metadata().ok()?.len() > MAX_ENCODED_INPUT {
        return None;
    }
    read_image(ImageReader::with_format(reader.take(MAX_ENCODED_INPUT), ImageFormat::Jpeg))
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
        if let Some(rgb) = image.as_rgb8()
            && let Some(pixels) = me_asset::thumbnail::rgb8_downsample(rgb, edge)
        {
            return Some(pixels);
        }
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

pub(super) fn fill(job: &mut Job, stamp: Stamp, recent: Option<&Recent>) {
    if job.ticket.strong_count() == 0 || stamp.is_none() || job.parts.iter().all(|p| p.previous == Some(stamp)) { return; }
    if let Some(root) = job.project_root.as_ref() {
        if let Some(clip) = &mut job.clip && let Some(sample) = &clip.request {
            let mut deps = super::Dependencies::default();
            clip.pixels = super::document_previews::clip::page(root, &job.path, job.preview_paths.as_deref(),
                &mut deps, &sample.frames, job.edge, || job.ticket.strong_count() == 0).unwrap_or_default();
            job.dependencies = Some(Arc::new(deps));
            return;
        }
        let (pixels, deps) = super::super::super::document_previews::decode_indexed(
            root, &job.path, job.edge, job.preview_paths.as_deref(), || job.ticket.strong_count() == 0,
        );
        job.dependencies = Some(Arc::new(deps));
        if let Some(part) = job.parts.iter_mut().find(|part| part.crop.is_none()) { part.pixels = pixels; }
        return;
    }
    if !super::super::supports_image(&job.path) {
        if let Some(item) = job.parts.iter_mut().find(|part| part.crop.is_none())
            && let Some(cancelled) = job.ticket.upgrade()
        {
            item.pixels = super::super::super::asset_previews::decode(&job.path, job.edge, &cancelled);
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
        part.pixels = if input.format == ImageFormat::Hdr {
            hdr::decode(Cursor::new(&input.bytes), job.edge, || job.ticket.strong_count() == 0)
        } else {
            read_image(ImageReader::with_format(Cursor::new(&input.bytes), input.format))
                .and_then(|image| thumbnail(&image, None, job.edge))
        };
        if job.ticket.strong_count() > 0 && let Some(pixels) = &part.pixels {
            let stored = input.store(pixels);
            #[cfg(test)]
            { job.disk_work.writes += usize::from(stored); }
            #[cfg(not(test))]
            let _ = stored;
        }
        return;
    }
    if hdr::supports(&job.path) {
        if let Some(part) = job.parts.iter_mut().find(|part| part.crop.is_none() && part.previous != Some(stamp)) {
            part.pixels = hdr::open(&job.path, job.edge, || job.ticket.strong_count() == 0);
        }
        return;
    }
    let recent = recent.filter(|_| has_slices);
    let Some(image) = sheet_image(job, stamp, recent, read) else { return };
    for part in &mut job.parts {
        if job.ticket.strong_count() == 0 { break; }
        if part.previous != Some(stamp) {
            part.pixels = thumbnail(&image, part.crop, job.edge);
        }
    }
}

#[cfg(test)]
pub(super) fn decode(path: &Path, edge: u32) -> Option<RgbaImage> {
    if hdr::supports(path) {
        return hdr::open(path, edge, || false);
    }
    thumbnail(&read(path)?, None, edge)
}

#[cfg(test)]
mod tests;
