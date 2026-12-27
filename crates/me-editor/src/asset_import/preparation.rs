use super::{AssetFiles, PreparedOrcaScene, gpu_sample_sources, prepare_orca_scene, resolve_asset_rel, resolve_project_mscene};
use crate::asset_cache::{GpuSampleSource, GpuSampleSources, load_or_cook_mesh_fast, load_or_prepare_tex_mips};
use me_asset::CookedMesh;
use me_gpu::GpuDevice;
use me_render::textures::MaterialTexturePlan;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, thread::{self, JoinHandle}, time::Instant};

pub(super) type TextureSizes = (u32, u32, u32, u32);
type TextureMips = Vec<(String, Vec<u8>)>;

pub(super) struct CpuAssets {
    pub(super) meshes: Vec<(String, PathBuf, CookedMesh)>,
    pub(super) textures: [TextureMips; 4],
    pub(super) mesh_ms: f64,
    pub(super) texture_ms: f64,
}

pub(super) fn file_stamp(path: &Path) -> Option<GpuSampleSource> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() { return None; }
    Some(GpuSampleSource { path: path.to_owned(), size: metadata.len(), modified: metadata.modified().ok()? })
}

pub(super) struct SceneInputs {
    scene: GpuSampleSource,
    assets: HashMap<String, GpuSampleSource>,
}

impl SceneInputs {
    pub(super) fn record(&mut self, raw: &str, path: Option<&Path>) -> Result<(), String> {
        if raw.trim().is_empty() { return Ok(()); }
        let stamp = path.and_then(file_stamp).ok_or_else(|| format!("Cannot read legacy asset metadata for {raw:?}"))?;
        if let Some(previous) = self.assets.insert(raw.to_owned(), stamp.clone()) && previous != stamp {
            return Err(format!("Legacy asset {raw:?} changed during startup preparation"));
        }
        Ok(())
    }

    fn current(&self, project: &Path, path: &Path, assets: &Path) -> bool {
        let Ok((root, scene)) = resolve_project_mscene(project, path) else { return false };
        file_stamp(&scene).as_ref() == Some(&self.scene)
            && me_project::legacy_scene_assets(&scene, Some(&root)).is_ok_and(|current| current == assets)
            && self.assets.iter().all(|(raw, expected)| match resolve_asset_rel(assets, raw) {
                Ok(Some(path)) => file_stamp(&path).as_ref() == Some(expected),
                _ => false,
            })
    }
}

/// Validated legacy scene data and CPU import work for the first native frame.
pub(crate) struct LegacyStartupPreparation {
    project: PathBuf,
    requested: PathBuf,
    scene: PreparedOrcaScene,
    inputs: SceneInputs,
    texture_plan: MaterialTexturePlan,
}

impl LegacyStartupPreparation {
    pub(crate) fn start(project: &Path, path: &Path, gpu: &GpuDevice, max_texture_size: u32) -> Option<Self> {
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mscene")) { return None; }
        let (root, resolved) = resolve_project_mscene(project, path).ok()?;
        let mut inputs = SceneInputs { scene: file_stamp(&resolved)?, assets: HashMap::new() };
        let mut scene = prepare_orca_scene(path, resolved, Some(&root), None, Some(&mut inputs)).ok()?;
        let texture_plan = MaterialTexturePlan::new(scene.textures.each_ref().map(|files| files.len() as u32), max_texture_size);
        scene.startup = Some(CpuJob::start(project.join("Library/Cache"), &scene.meshes, &scene.textures, texture_plan.target_sizes(gpu))?);
        Some(Self { project: project.to_owned(), requested: path.to_owned(), scene, inputs, texture_plan })
    }

    pub(crate) fn texture_plan(&self) -> Option<MaterialTexturePlan> {
        // Recheck before reserving GPU arrays, then again when the prepared scene is consumed.
        self.inputs.current(&self.project, &self.requested, &self.scene.assets_dir).then_some(self.texture_plan)
    }

    pub(crate) fn into_scene(self, project: &Path, path: &Path) -> Option<PreparedOrcaScene> {
        if self.project != project || self.requested != path || !self.inputs.current(project, path, &self.scene.assets_dir) { return None; }
        Some(self.scene)
    }
}

pub(super) struct CpuJob {
    sizes: TextureSizes,
    sources: GpuSampleSources,
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<CpuAssets>>,
}

impl CpuJob {
    fn start(cache: PathBuf, meshes: &AssetFiles, textures: &[AssetFiles; 4], sizes: TextureSizes) -> Option<Self> {
        let [a, n, o, e] = textures.each_ref();
        let sources = gpu_sample_sources([meshes, a, n, o, e])?;
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let meshes = meshes.clone();
        let textures = (*textures).clone();
        let worker = thread::Builder::new().name("legacy-startup-import".into()).spawn(move || prepare_assets(&cache, &meshes, &textures, sizes, Some(&stop))).ok()?;
        Some(Self { sizes, sources, cancel, worker: Some(worker) })
    }

    pub(super) fn finish(mut self, sizes: TextureSizes, sources: Option<&GpuSampleSources>) -> Option<CpuAssets> {
        if self.sizes != sizes || sources != Some(&self.sources) { return None; }
        let wait = Instant::now();
        let assets = self.worker.take()?.join().ok()?;
        tracing::debug!(target: "me_editor::load", wait_ms = wait.elapsed().as_secs_f64() * 1000.0, "Waited for startup CPU import");
        if assets.meshes.len() != self.sources[0].len() || !assets.textures.iter().map(Vec::len).eq(self.sources[1..].iter().map(HashMap::len)) { return None; }
        self.sources.iter().flat_map(|role| role.values()).all(|source| file_stamp(&source.path).as_ref() == Some(source)).then_some(assets)
    }
}

impl Drop for CpuJob {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.cancel.store(true, Ordering::Relaxed);
            let _ = worker.join();
        }
    }
}

pub(super) fn prepare_assets(cache: &Path, meshes: &AssetFiles, textures: &[AssetFiles; 4], sizes: TextureSizes, cancel: Option<&AtomicBool>) -> CpuAssets {
    let workers = thread::available_parallelism().map(|n| n.get().clamp(2, 12)).unwrap_or(4);
    let start = Instant::now();
    let meshes = parallel_map(meshes, workers, cancel, |(key, path)| {
        load_or_cook_mesh_fast(cache, path).map(|mesh| (key.clone(), path.clone(), mesh))
    });
    let mesh_ms = start.elapsed().as_secs_f64() * 1000.0;

    let start = Instant::now();
    let (a, n, o, e) = sizes;
    let formats = [(a, true, false), (n, false, true), (o, false, false), (e, true, false)];
    let textures = std::array::from_fn(|index| {
        let (size, srgb, normal) = formats[index];
        parallel_map(&textures[index], workers, cancel, |(key, path)| {
            load_or_prepare_tex_mips(cache, path, size, srgb, normal).map(|mips| (key.clone(), mips))
        })
    });
    CpuAssets { meshes, textures, mesh_ms, texture_ms: start.elapsed().as_secs_f64() * 1000.0 }
}

fn parallel_map<T: Sync, R: Send, F: Fn(&T) -> Option<R> + Sync>(items: &[T], workers: usize, cancel: Option<&AtomicBool>, f: F) -> Vec<R> {
    if items.is_empty() || cancel.is_some_and(|cancel| cancel.load(Ordering::Relaxed)) { return Vec::new(); }
    let chunk_len = items.len().div_ceil(workers.max(1));
    thread::scope(|scope| {
        let handles: Vec<_> = items.chunks(chunk_len).map(|chunk| {
            let f = &f;
            scope.spawn(move || chunk.iter().take_while(|_| cancel.is_none_or(|cancel| !cancel.load(Ordering::Relaxed))).filter_map(f).collect::<Vec<_>>())
        }).collect();
        let mut output = Vec::with_capacity(items.len());
        for handle in handles {
            if let Ok(mut batch) = handle.join() { output.append(&mut batch); }
        }
        output
    })
}

#[cfg(test)]
#[test]
fn startup_preflight_rejects_missing_or_changed_assets() {
    let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().canonicalize().unwrap();
    let scene_path = root.join("Main.mscene");
    let mesh_path = root.join("test.glb");
    std::fs::write(&scene_path, r#"{"world":{"entities":[{"name":"Model","components":{"MeshRenderer":{"mesh":"test.glb"}}}]}}"#).unwrap();
    let capture = || {
        let mut inputs = SceneInputs { scene: file_stamp(&scene_path).unwrap(), assets: HashMap::new() };
        let scene = prepare_orca_scene(&scene_path, scene_path.clone(), Some(&root), None, Some(&mut inputs)).ok()?;
        Some(LegacyStartupPreparation { project: root.clone(), requested: scene_path.clone(), scene, inputs, texture_plan: MaterialTexturePlan::new([0; 4], 1024) })
    };
    assert!(capture().is_none());
    assert!(super::prepare_mscene(&root, &scene_path, None).unwrap().meshes.is_empty());
    std::fs::write(&mesh_path, b"asset").unwrap();
    let previous = capture().unwrap();
    assert!(previous.texture_plan().is_some());
    assert!(capture().unwrap().into_scene(&root, &scene_path).is_some());
    std::fs::write(&mesh_path, b"changed asset").unwrap();
    assert!(previous.texture_plan().is_none());
    assert!(previous.into_scene(&root, &scene_path).is_none());
    let previous = capture().unwrap();
    assert!(previous.texture_plan().is_some());
    std::fs::write(&scene_path, b"{").unwrap();
    assert!(previous.texture_plan().is_none());
    assert!(previous.into_scene(&root, &scene_path).is_none());
}

#[cfg(test)]
#[test]
fn startup_preflight_rejects_material_read_errors_with_a_valid_stamp() {
    let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().canonicalize().unwrap();
    let scene = root.join("Main.mscene");
    let material = root.join("test.material");
    std::fs::write(&scene, r#"{"world":{"entities":[{"name":"Model","components":{"MeshRenderer":{"material":"test.material"}}}]}}"#).unwrap();
    std::fs::write(&material, [0xff]).unwrap();
    assert!(file_stamp(&material).is_some());
    let mut inputs = SceneInputs { scene: file_stamp(&scene).unwrap(), assets: HashMap::new() };
    let error = prepare_orca_scene(&scene, scene.clone(), Some(&root), None, Some(&mut inputs)).err().unwrap();
    assert!(error.starts_with("Read legacy material "));
    assert_eq!(super::prepare_mscene(&root, &scene, None).unwrap().parsed_mats["test.material"].metallic, 0.0);
}

#[cfg(test)]
#[test]
fn startup_cpu_job_rejects_partial_mesh_and_texture_results() {
    let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path();
    let mesh = root.join("invalid.glb");
    let texture = root.join("valid.png");
    let invalid = root.join("invalid.png");
    std::fs::write(&mesh, b"invalid mesh").unwrap();
    image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])).save(&texture).unwrap();
    std::fs::write(&invalid, b"invalid texture").unwrap();
    let sizes = (1, 1, 1, 1);
    let finish = |meshes: AssetFiles, textures: [AssetFiles; 4]| {
        let [a, n, o, e] = textures.each_ref();
        let sources = gpu_sample_sources([&meshes, a, n, o, e]).unwrap();
        CpuJob::start(root.join("Cache"), &meshes, &textures, sizes).unwrap().finish(sizes, Some(&sources))
    };
    let textures = [vec![("valid".into(), texture)], Vec::new(), Vec::new(), Vec::new()];
    assert_eq!(finish(Vec::new(), textures.clone()).unwrap().textures[0].len(), 1);
    assert!(finish(vec![("mesh".into(), mesh)], textures.clone()).is_none());
    let mut textures = textures;
    textures[0].push(("invalid".into(), invalid));
    assert!(finish(Vec::new(), textures).is_none());
}
