//! Bounded desktop texture preparation. Only the caller publishes GPU layers.
use super::{Index, Layers, LoadedRequest, MaterialMap, Missing, Pending, SceneRenderer, upload_slot};
use image::{ImageFormat, ImageReader};
use me_asset::mesh_texture::prepare_material_pixels;
use me_render::prepare_texture_mips_rgba;
use std::{collections::HashSet, io::Cursor, thread};

pub(crate) const BATCH: usize = 8;
pub(crate) const MAX_BYTES: u64 = 8 << 20;
pub(crate) const MAX_MIP_SIZE: u32 = 1024;
const MAX_WORKERS: usize = 4;
const MAX_EDGE: u32 = 4096;
const MAX_PIXELS: u64 = 4 << 20;
const MAX_BATCH_SOURCE_BYTES: usize = 32 << 20;

pub(crate) fn workers() -> Option<usize> {
    let workers = thread::available_parallelism().ok()?.get().min(MAX_WORKERS);
    (workers >= 2).then_some(workers)
}

pub(crate) fn for_each_job<T: Send>(pending: &mut [T], workers: usize, run: impl Fn(&mut T) + Sync) {
    if pending.is_empty() { return; }
    let chunk_size = pending.len().div_ceil(workers);
    let run = &run;
    thread::scope(|scope| {
        let (first, rest) = pending.split_at_mut(chunk_size);
        for chunk in rest.chunks_mut(chunk_size) {
            // An unstarted chunk keeps its original upload path.
            let _ = thread::Builder::new().spawn_scoped(scope, move || chunk.iter_mut().for_each(run));
        }
        first.iter_mut().for_each(run);
    });
}

pub(crate) fn png_reader(bytes: &[u8]) -> ImageReader<Cursor<&[u8]>> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    reader
}

pub(crate) fn small_png(bytes: &[u8]) -> bool {
    bytes.len() as u64 <= MAX_BYTES && png_reader(bytes).into_dimensions().is_ok_and(|(w, h)| {
        (1..=MAX_EDGE).contains(&w) && (1..=MAX_EDGE).contains(&h) && u64::from(w) * u64::from(h) <= MAX_PIXELS
    })
}

struct Job {
    request: LoadedRequest,
    prepare: [bool; 4],
    mips: Result<[Option<Vec<u8>>; 4], String>,
}

impl Job {
    fn new(request: LoadedRequest) -> Self {
        Self { request, prepare: [false; 4], mips: Ok(Default::default()) }
    }

    fn prepare(&mut self, sizes: [u32; 4]) {
        self.mips = (|| {
            let settings = self.request.source.material_settings()?;
            let decoded = self.request.source.decode()?;
            let data = prepare_material_pixels(decoded, settings, false);
            let wants_color = self.prepare[MaterialMap::Base.slot()] || self.prepare[MaterialMap::Emission.slot()];
            let color = settings.filter(|settings| wants_color && !settings.normal_map && !settings.srgb)
                .map(|settings| prepare_material_pixels(data.clone(), Some(settings), true));
            Ok(MaterialMap::ALL.map(|map| {
                let slot = map.slot();
                self.prepare[slot].then(|| {
                    let srgb = matches!(map, MaterialMap::Base | MaterialMap::Emission);
                    let pixels = if srgb { color.as_ref().unwrap_or(&data) } else { &data };
                    prepare_texture_mips_rgba(pixels.width(), pixels.height(), pixels.as_raw(), sizes[slot], srgb, map == MaterialMap::Normal)
                })
            }))
        })();
    }
}

fn plan(jobs: &mut [Job], sizes: [u32; 4], mut remaining: [u32; 4], resident: impl Fn(usize, [u8; 32]) -> bool) {
    let mut seen = HashSet::new();
    for job in jobs {
        let digest = job.request.source.material_digest();
        for slot in 0..4 {
            if !job.request.requested[slot] || resident(slot, digest) || !seen.insert((slot, digest)) { continue; }
            // A preceding serial fallback can also allocate a layer.
            job.prepare[slot] = remaining[slot] != 0 && sizes[slot] != 0 && sizes[slot] <= MAX_MIP_SIZE;
            remaining[slot] = remaining[slot].saturating_sub(1);
        }
    }
}

fn publish(batch: &mut Vec<Job>, pending: &mut Pending, renderer: &mut SceneRenderer, workers: usize) -> Result<(), String> {
    if batch.is_empty() { return Ok(()); }
    let (base, normal, orm, emission) = renderer.material_texture_sizes();
    let sizes = [base, normal, orm, emission];
    plan(batch, sizes, renderer.remaining_material_texture_layers(), |slot, digest| renderer.project_texture_layer_slot(slot, digest).is_some());
    let mut jobs: Vec<_> = batch.iter_mut().filter(|job| job.prepare.contains(&true)).collect();
    for_each_job(&mut jobs, workers, |job| job.prepare(sizes));
    for Job { request, mut mips, .. } in batch.drain(..) {
        pending.push(request.upload(|source, map| {
            let slot = map.slot();
            let digest = source.material_digest();
            if let Some(layer) = renderer.project_texture_layer_slot(slot, digest) { return Ok(layer); }
            match mips.as_mut().map_err(|e| e.clone())?[slot].take() {
                Some(bytes) => renderer.upload_project_texture_prepared_slot(slot, digest, &bytes),
                None => upload_slot(renderer, source, map),
            }
        })?);
    }
    Ok(())
}

pub(super) fn prepare(renderer: &mut SceneRenderer, index: &Index, previous: Option<&Layers>, missing: Missing, workers: usize) -> Result<Pending, String> {
    let mut pending = Vec::with_capacity(missing.len());
    let mut batch = Vec::with_capacity(BATCH);
    let mut source_bytes = 0;
    let mut map_count = 0;
    for request in missing {
        let request = match LoadedRequest::load(index, previous, request) {
            Ok(request) => request,
            Err(error) => {
                publish(&mut batch, &mut pending, renderer, workers)?;
                return Err(error);
            }
        };
        let bytes = request.source.bytes.len() + request.source.meta.as_ref().map_or(0, Vec::len);
        let maps = request.requested.iter().filter(|required| **required).count();
        let eligible = small_png(&request.source.bytes);
        if !eligible || source_bytes + bytes > MAX_BATCH_SOURCE_BYTES || map_count + maps > BATCH {
            publish(&mut batch, &mut pending, renderer, workers)?;
            source_bytes = 0;
            map_count = 0;
        }
        if eligible {
            source_bytes += bytes;
            map_count += maps;
            batch.push(Job::new(request));
        } else {
            pending.push(request.upload(|source, map| upload_slot(renderer, source, map))?);
        }
    }
    publish(&mut batch, &mut pending, renderer, workers)?;
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshTextureRef;
    use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
    use me_asset::mesh_texture::Source;
    use me_ecs::World;

    fn job(path: &str, digest: [u8; 32], requested: [bool; 4]) -> Job {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes).write_image(&[4, 30, 176, 222, 128, 194, 240, 0], 2, 1, ExtendedColorType::Rgba8).unwrap();
        let source = Source { guid: None, path: path.into(), bytes, digest, meta: None };
        Job::new(LoadedRequest {
            reference: MeshTextureRef { guid: None, path: path.into() }, requested, entity: World::new().spawn_empty().id(), source, slots: [0; 4],
        })
    }

    #[test]
    fn preparation_uses_the_serial_mip_parameters_for_every_role() {
        let mut job = job("assets/maps.png", [1; 32], [true; 4]);
        let sizes = [4, 8, 2, 4];
        job.prepare = [true; 4];
        job.prepare(sizes);
        let pixels = job.request.source.decode().unwrap();
        let flags = [(true, false), (false, true), (false, false), (true, false)];
        for (slot, (srgb, is_normal)) in flags.into_iter().enumerate() {
            let expected = prepare_texture_mips_rgba(pixels.width(), pixels.height(), pixels.as_raw(), sizes[slot], srgb, is_normal);
            assert_eq!(job.mips.as_ref().unwrap()[slot].as_deref(), Some(expected.as_slice()));
        }
    }

    #[test]
    fn capacity_and_duplicates_follow_input_order_and_map_role() {
        let mut batch = [
            job("assets/first.png", [1; 32], [true, false, true, false]),
            job("assets/alias.png", [1; 32], [true, true, false, true]),
            job("assets/next.png", [2; 32], [true; 4]),
        ];
        plan(&mut batch, [4, 4, 4, MAX_MIP_SIZE + 1], [1, 2, 0, 2], |slot, digest| slot == 1 && digest == [2; 32]);
        assert_eq!(batch.map(|job| job.prepare), [
            [true, false, false, false],
            [false, true, false, false],
            [false, false, false, false],
        ]);
    }

    #[test]
    fn first_upload_error_keeps_its_map_and_path() {
        let request = job("assets/source.png", [1; 32], [true; 4]).request;
        let mut calls = Vec::new();
        let error = request.upload(|_, map| {
            calls.push(map);
            if map == MaterialMap::Orm { Err("ORM map texture array is full".into()) } else { Ok(1) }
        }).unwrap_err();
        assert_eq!(calls, [MaterialMap::Base, MaterialMap::Normal, MaterialMap::Orm]);
        assert!(error.ends_with(" ORM Map 'assets/source.png': ORM map texture array is full"));
    }
}
