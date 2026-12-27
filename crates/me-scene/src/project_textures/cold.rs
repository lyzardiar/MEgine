//! Prepare small PNG maps in bounded batches, then publish in world traversal order.
use super::{MaterialMap, MaterialMaps, MeshRenderer, ProjectTextures, SceneRenderer, Source, TextureReference, World, locate_source, upload};
use image::{ImageFormat, ImageReader};
use me_asset::mesh_texture::{Source as Selected, read_selected};
use me_render::prepare_texture_mips_rgba;
use std::{collections::HashSet, fs::File, io::{Cursor, Read}, path::Path, thread};

const BATCH: usize = 8;
const MAX_WORKERS: usize = 4;
const MAX_BYTES: u64 = 8 << 20;
const MAX_EDGE: u32 = 4096;
const MAX_PIXELS: u64 = 4 << 20;
const MAX_MIP_SIZE: u32 = 1024;

type Digest = [u8; 32];
type Request<'a> = (MaterialMap, &'a TextureReference);

enum Encoded {
    Selected(Selected),
    Png(Vec<u8>),
}

enum Prepared {
    Resident(Digest),
    DecodeError(Digest, String),
    Mips(Option<Digest>, Vec<u8>),
}

struct Job {
    map: MaterialMap,
    encoded: Option<Encoded>,
    output: Option<Prepared>,
}

fn ordered_requests<'a>(maps: impl Iterator<Item = &'a MaterialMaps>) -> Vec<Request<'a>> {
    let mut seen = HashSet::new();
    let mut requests = Vec::new();
    for maps in maps {
        for map in MaterialMap::ALL {
            if let Some(reference) = maps.get_map(map) && seen.insert((map, reference)) { requests.push((map, reference)); }
        }
    }
    requests
}

fn stage_with_capacity(remaining: &mut u32, stage: impl FnOnce() -> Option<Job>) -> Option<Job> {
    if *remaining == 0 { return None; }
    let job = stage();
    // A preceding serial fallback can also allocate a layer before this batch finishes.
    if !matches!(job.as_ref().and_then(|job| job.output.as_ref()), Some(Prepared::Resident(_))) { *remaining -= 1; }
    job
}

fn stage_job(project: &Path, source: &Source, map: MaterialMap, size: u32, renderer: &SceneRenderer, digests: &mut HashSet<(MaterialMap, Digest)>) -> Option<Job> {
    if size == 0 || size > MAX_MIP_SIZE || source.stamp.bytes > MAX_BYTES || !source.file.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) { return None; }
    let encoded = match map {
        MaterialMap::Base | MaterialMap::Normal => {
            let selected = read_selected(project, source.reference.guid, &source.reference.path).ok()?;
            let digest = selected.digest;
            if renderer.project_texture_layer_slot(map.slot(), digest).is_some() || !digests.insert((map, digest)) {
                return Some(Job { map, encoded: None, output: Some(Prepared::Resident(digest)) });
            }
            if selected.bytes.len() as u64 > MAX_BYTES { return None; }
            Encoded::Selected(selected)
        }
        MaterialMap::Orm | MaterialMap::Emission => {
            let mut bytes = Vec::new();
            File::open(&source.file).ok()?.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
            if bytes.len() as u64 > MAX_BYTES { return None; }
            Encoded::Png(bytes)
        }
    };
    Some(Job { map, encoded: Some(encoded), output: None })
}

fn prepare_mips(encoded: Encoded, map: MaterialMap, size: u32) -> Option<Prepared> {
    let bytes = match &encoded { Encoded::Selected(source) => source.bytes.as_slice(), Encoded::Png(bytes) => bytes.as_slice() };
    let reader = || {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_EDGE);
        limits.max_image_height = Some(MAX_EDGE);
        limits.max_alloc = Some(64 << 20);
        reader.limits(limits);
        reader
    };
    let (w, h) = reader().into_dimensions().ok()?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS { return None; }
    let (digest, rgba) = match &encoded {
        Encoded::Selected(source) => match source.decode() {
            Ok(rgba) => (Some(source.digest), rgba),
            Err(error) => return Some(Prepared::DecodeError(source.digest, error)),
        },
        Encoded::Png(_) => (None, reader().decode().ok()?.into_rgba8()),
    };
    let srgb = matches!(map, MaterialMap::Base | MaterialMap::Emission);
    let mips = prepare_texture_mips_rgba(rgba.width(), rgba.height(), rgba.as_raw(), size, srgb, map == MaterialMap::Normal);
    Some(Prepared::Mips(digest, mips))
}

fn prepare_jobs(jobs: &mut [Option<Job>], sizes: [u32; 4], workers: usize) {
    let mut pending: Vec<_> = jobs.iter_mut().flatten().filter(|job| job.encoded.is_some()).collect();
    if pending.is_empty() { return; }
    let chunk_size = pending.len().div_ceil(workers);
    let run = |chunk: &mut [&mut Job]| {
        for job in chunk {
            job.output = job.encoded.take().and_then(|encoded| prepare_mips(encoded, job.map, sizes[job.map.slot()]));
        }
    };
    thread::scope(|scope| {
        let (first, rest) = pending.split_at_mut(chunk_size);
        for chunk in rest.chunks_mut(chunk_size) {
            // An unstarted chunk keeps its original upload path.
            let _ = thread::Builder::new().spawn_scoped(scope, move || run(chunk));
        }
        run(first);
    });
}

fn publish(renderer: &mut SceneRenderer, project: &Path, source: &Source, map: MaterialMap, prepared: Option<Prepared>) -> Result<u32, String> {
    match prepared {
        Some(Prepared::Resident(digest)) => {
            if let Some(layer) = renderer.project_texture_layer_slot(map.slot(), digest) { return Ok(layer); }
        }
        Some(Prepared::DecodeError(digest, error)) => return renderer.project_texture_layer_slot(map.slot(), digest).ok_or(error),
        Some(Prepared::Mips(Some(digest), mips)) => return renderer.upload_project_texture_prepared(map == MaterialMap::Normal, digest, &mips),
        Some(Prepared::Mips(None, mips)) => match map {
            MaterialMap::Orm => return Ok(renderer.upload_orm_prepared(&mips)),
            MaterialMap::Emission => return Ok(renderer.upload_emissive_prepared(&mips)),
            _ => {}
        },
        None => {}
    }
    upload(Some(renderer), project, source, map)
}

pub(super) fn prepare(state: &mut ProjectTextures, world: &mut World, project: &Path, renderer: &mut SceneRenderer, warnings: &mut Vec<String>) {
    let workers = thread::available_parallelism().map_or(1, |n| n.get().min(MAX_WORKERS));
    if workers < 2 { return; }
    let mut query = world.query::<(&MaterialMaps, &mut MeshRenderer)>();
    let requests = ordered_requests(query.iter(world).map(|(maps, _)| maps));
    if requests.len() < BATCH { return; }
    let (base, normal, orm, emission) = renderer.material_texture_sizes();
    let sizes = [base, normal, orm, emission];
    for batch in requests.chunks(BATCH) {
        for &(_, reference) in batch {
            if !state.sources.contains_key(reference) {
                let source = locate_source(project, reference, &mut state.by_guid);
                state.sources.insert(reference.clone(), source);
            }
        }
        let mut files = HashSet::new();
        let mut digests = HashSet::new();
        let mut remaining = renderer.remaining_material_texture_layers();
        let mut jobs: Vec<_> = batch.iter().map(|&(map, reference)| {
            let slot = map.slot();
            let source = state.sources[reference].as_ref().ok()?;
            if state.layers[slot].get(&source.file).is_some_and(|(stamp, _)| *stamp == source.stamp) { return None; }
            if !files.insert((map, source.file.as_path(), source.stamp)) { return None; }
            stage_with_capacity(&mut remaining[slot], || stage_job(project, source, map, sizes[slot], renderer, &mut digests))
        }).collect();
        prepare_jobs(&mut jobs, sizes, workers);
        for (&(map, reference), job) in batch.iter().zip(jobs) {
            let prepared = job.and_then(|job| job.output);
            state.bind_source(reference, map, warnings, |source| publish(renderer, project, source, map, prepared));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

    #[test]
    fn requests_keep_first_encounter_order_and_keep_map_roles_distinct() {
        let a = TextureReference { path: "assets/a.png".into(), guid: None };
        let b = TextureReference { path: "assets/b.png".into(), guid: None };
        let mut first = MaterialMaps::default();
        first.set_map(MaterialMap::Base, Some(b.clone()));
        first.set_map(MaterialMap::Normal, Some(a.clone()));
        let mut second = MaterialMaps::default();
        second.set_map(MaterialMap::Base, Some(a.clone()));
        second.set_map(MaterialMap::Normal, Some(a.clone()));
        second.set_map(MaterialMap::Orm, Some(b.clone()));
        assert_eq!(ordered_requests([&first, &second, &first].into_iter()), vec![
            (MaterialMap::Base, &b), (MaterialMap::Normal, &a),
            (MaterialMap::Base, &a), (MaterialMap::Orm, &b),
        ]);
    }

    #[test]
    fn capacity_counts_possible_serial_allocations_and_skips_digest_hits() {
        let mut remaining = 1;
        let resident = stage_with_capacity(&mut remaining, || Some(Job {
            map: MaterialMap::Base, encoded: None, output: Some(Prepared::Resident([1; 32])),
        }));
        assert!(resident.is_some());
        assert_eq!(remaining, 1);
        assert!(stage_with_capacity(&mut remaining, || None).is_none());
        assert_eq!(remaining, 0);
        assert!(stage_with_capacity(&mut remaining, || panic!("A full slot must not stage a job")).is_none());
    }

    #[test]
    fn selected_png_decode_failure_keeps_the_original_diagnostic() {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes).write_image(&[255; 4], 1, 1, ExtendedColorType::Rgba8).unwrap();
        let data = bytes.windows(4).position(|tag| tag == b"IDAT").unwrap() + 4;
        bytes[data] = 0; // Corrupt the zlib header while keeping the image dimensions readable.
        let digest = [1; 32];
        let source = Selected { guid: None, path: "assets/bad.png".into(), bytes, digest, meta: None };
        let error = source.decode().unwrap_err();
        let prepared = prepare_mips(Encoded::Selected(source), MaterialMap::Base, 1);
        assert!(matches!(prepared, Some(Prepared::DecodeError(actual_digest, actual)) if actual_digest == digest && actual == error));
    }
}
