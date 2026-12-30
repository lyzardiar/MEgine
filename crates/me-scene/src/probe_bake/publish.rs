use me_asset::{AssetMeta, ImporterKind};
use me_project::{DirectoryFileId, EnvironmentRevision, PROJECT_FILE, Project, ProjectError, Role, SceneWriter, atomic_bytes_checked, directory_file_id, pin_plain_directory};
use me_render::reflection_probe::{BakedReflectionProbes, reflection_probe_paths};
use std::{fs::{self, File}, io::{ErrorKind, Read}, path::{Path, PathBuf}};

fn at(path: &Path, error: impl std::fmt::Display) -> String { format!("{}: {error}", path.display()) }

struct Directory {
    path: PathBuf,
    id: DirectoryFileId,
    _pin: File,
}

impl Directory {
    fn pin(path: &Path) -> Result<Self, String> {
        let pin = pin_plain_directory(path).map_err(|e| at(path, e))?;
        let id = directory_file_id(path).map_err(|e| at(path, e))?;
        Ok(Self { path: path.into(), id, _pin: pin })
    }

    fn check(&self) -> Result<(), String> {
        if directory_file_id(&self.path).ok() != Some(self.id) { return Err(at(&self.path, "reflection probe directory changed")); }
        Ok(())
    }
}

struct Revision {
    path: PathBuf,
    bytes: Option<Vec<u8>>,
}

impl Revision {
    fn read(path: PathBuf) -> Result<Self, String> {
        let bytes = match fs::symlink_metadata(&path) {
            Ok(_) => {
                let mut data = Vec::new();
                me_project::open_plain_file(&path, false, false).and_then(|mut file| file.read_to_end(&mut data)).map_err(|e| at(&path, e))?;
                Some(data)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(at(&path, e)),
        };
        Ok(Self { path, bytes })
    }

    fn required(&self) -> Result<&[u8], String> { self.bytes.as_deref().ok_or_else(|| at(&self.path, "missing reflection probe input")) }

    fn check(&self, expected: Option<&[u8]>) -> Result<(), String> {
        if Self::read(self.path.clone())?.bytes.as_deref() != expected { return Err(at(&self.path, "changed during reflection probe bake")); }
        Ok(())
    }
}

fn lock(root: &Path, target: &Path) -> Result<SceneWriter, String> {
    SceneWriter::try_lock(root, target).map_err(|e| match e.kind() {
        ErrorKind::WouldBlock => at(target, "another bake or scene save is in progress"),
        _ => at(target, e),
    })
}

/// The generated files are shared by the RON and BIN versions of the same scene.
pub(super) struct Bake {
    pub(super) root: PathBuf,
    pub(super) environment: EnvironmentRevision,
    pub(super) probes: BakedReflectionProbes,
    scene: Revision,
    manifest: Revision,
    scene_meta: Revision,
    hdr: Option<Revision>,
    outputs: [Revision; 4],
    directories: Vec<Directory>,
    _writer: SceneWriter,
}

impl Bake {
    pub(super) fn open(root: &Path, relative: &Path, expected: Option<blake3::Hash>) -> Result<Self, String> {
        let (project, source) = Project::open_with_manifest_source(root).map_err(|e| e.to_string())?;
        let location = project.scene(Some(relative), Role::Editor, true).map_err(|e| e.to_string())?;
        let root = project.root;
        let mut directories = vec![Directory::pin(&root)?];
        let mut pin_parents = |file: &Path| -> Result<(), String> {
            let mut path = root.clone();
            for part in file.parent().unwrap().components() {
                path.push(part);
                directories.push(Directory::pin(&path)?);
            }
            Ok(())
        };
        pin_parents(&location.relative)?;
        let manifest = Revision::read(root.join(PROJECT_FILE))?;
        if manifest.required()? != source { return Err("project changed while reading reflection probe inputs".into()); }
        let scene = Revision::read(root.join(location.relative))?;
        let bytes = scene.required()?;
        if expected.is_some_and(|hash| blake3::hash(bytes) != hash) { return Err(at(&scene.path, "scene changed on disk, reload before baking")); }
        let scene_meta = Revision::read(AssetMeta::sidecar_path(&scene.path))?;
        let environment = EnvironmentRevision::read(&root).map_err(|e| e.to_string())?;
        let [descriptor, radiance] = reflection_probe_paths(&scene.path);
        let hdr = environment.settings().and_then(|s| s.hdr_texture.as_deref()).map(str::trim).filter(|s| !s.is_empty()).map(|relative| {
            let path = me_project::relative_path(Path::new(relative)).map_err(|e| format!("invalid project HDR: {e}"))?;
            pin_parents(&path)?;
            let path = root.join(path);
            if me_project::same_absolute_path(&path, &radiance) { return Err(at(&path, "project HDR cannot be the probe output")); }
            Revision::read(path)
        }).transpose()?;

        let canonical = reflection_probe_paths(&location.absolute);
        let writer = lock(&root, &canonical[0])?;
        let outputs = [
            Revision::read(AssetMeta::sidecar_path(&descriptor))?, Revision::read(AssetMeta::sidecar_path(&radiance))?,
            Revision::read(radiance)?, Revision::read(descriptor)?,
        ];
        let probes = match (outputs[3].bytes.as_deref(), outputs[2].bytes.as_deref()) {
            (None, None) if outputs[0].bytes.is_none() && outputs[1].bytes.is_none() => BakedReflectionProbes::default(),
            (None, None) => return Err(at(&outputs[3].path, "orphan reflection probe .meta without its asset")),
            (Some(config), Some(hdr)) => BakedReflectionProbes::decode(config, hdr).map_err(|e| at(&outputs[3].path, e))?,
            (None, Some(_)) => return Err(at(&outputs[3].path, "missing reflection probe descriptor")),
            (Some(_), None) => return Err(at(&outputs[2].path, "missing reflection probe radiance")),
        };
        Ok(Self { root, scene, manifest, scene_meta, hdr, environment, outputs, probes, directories, _writer: writer })
    }

    pub(super) fn snapshot(&self) -> Result<crate::SceneAsset, String> {
        let path = &self.scene.path;
        let bytes = self.scene.required()?;
        if path.extension().is_some_and(|ext| ext == "bin") {
            return crate::format::load_scene_bin_bytes_with_diagnostics(path, bytes).map(|(scene, _)| scene).map_err(|e| at(path, e));
        }
        let (mut scene, _) = crate::format::load_scene_ron_bytes_with_diagnostics(path, bytes).map_err(|e| at(path, e))?;
        crate::scene_switch::prepare_scene_prefabs(&self.root, &mut scene)?;
        Ok(scene)
    }

    pub(super) fn hdr_blob(&self) -> Result<Option<Vec<u8>>, String> {
        let Some(hdr) = &self.hdr else { return Ok(None); };
        let (w, h, pixels) = me_render::decode_radiance_hdr_rgba32f(hdr.required()?).map_err(|e| at(&hdr.path, format!("invalid project HDR: {e}")))?;
        me_render::prepare_environment_hdr_f16(w, h, &pixels).map(Some).ok_or_else(|| at(&hdr.path, "invalid project HDR"))
    }

    fn sidecar(&self, slot: usize, importer: ImporterKind) -> Result<Vec<u8>, String> {
        if let Some(bytes) = &self.outputs[slot].bytes { return Ok(bytes.clone()); }
        let path = self.outputs[3 - slot].path.strip_prefix(&self.root).unwrap();
        let mut meta = AssetMeta::for_path(&path.to_string_lossy(), importer);
        meta.guid = me_base::AssetGuid::from_hash(me_project::unique_id().map_err(|e| e.to_string())?.as_bytes());
        if importer == ImporterKind::TextureColor { meta.texture.srgb = false; }
        ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default()).map(String::into_bytes).map_err(|e| e.to_string())
    }

    fn check(&self, next: &[Vec<u8>; 4], written: usize) -> Result<(), String> {
        for directory in &self.directories { directory.check()?; }
        for input in [&self.manifest, &self.scene, &self.scene_meta].into_iter().chain(&self.hdr) { input.check(input.bytes.as_deref())?; }
        if EnvironmentRevision::read(&self.root).map_err(|e| e.to_string())? != self.environment {
            return Err("project environment changed during reflection probe bake".into());
        }
        for (i, output) in self.outputs.iter().enumerate() {
            output.check(if i < written { Some(&next[i]) } else { output.bytes.as_deref() })?;
        }
        Ok(())
    }

    /// Keep the descriptor last. Readers verify its digest, so a partially
    /// published pair can never be mistaken for a complete new bake.
    pub(super) fn publish(&self, [descriptor, radiance]: [Vec<u8>; 2], cancelled: impl Fn() -> bool) -> Result<(), String> {
        if cancelled() { return Err(super::CANCELLED.into()); }
        let canonical = self.scene.path.canonicalize().map_err(|e| at(&self.scene.path, e))?;
        let _scene = lock(&self.root, &canonical)?;
        let next = [self.sidecar(0, ImporterKind::Raw)?, self.sidecar(1, ImporterKind::TextureColor)?, radiance, descriptor];
        let mut written = 0;
        let mut publish = || -> Result<(), String> {
            for (i, output) in self.outputs.iter().enumerate() {
                if output.bytes.as_ref() == Some(&next[i]) { continue; }
                let path = &output.path;
                atomic_bytes_checked(path, path.parent().unwrap(), &next[i], output.bytes.is_some(), || {
                    self.check(&next, i).map_err(|e| ProjectError::at("BakeConflict", path, e))?;
                    if cancelled() { return Err(ProjectError::new("BakeCancelled", super::CANCELLED)); }
                    Ok(())
                }).map_err(|e| if e.code == "BakeCancelled" { super::CANCELLED.to_owned() } else { e.to_string() })?;
                written = i + 1;
            }
            self.check(&next, next.len())
        };
        match publish() {
            Ok(()) => Ok(()),
            Err(error) => {
                let mut failures = Vec::new();
                for i in (0..written).rev() {
                    let output = &self.outputs[i];
                    if output.bytes.as_ref() == Some(&next[i]) { continue; }
                    if let Err(e) = self.restore(output, &next[i]) { failures.push(e); }
                }
                if failures.is_empty() { Err(error) } else { Err(format!("{error}. Could not restore: {}", failures.join(", "))) }
            }
        }
    }

    fn restore(&self, output: &Revision, written: &[u8]) -> Result<(), String> {
        let own_write = || {
            for dir in &self.directories { dir.check()?; }
            output.check(Some(written))
        };
        let path = &output.path;
        if let Some(old) = &output.bytes {
            atomic_bytes_checked(path, path.parent().unwrap(), old, true, || own_write().map_err(|e| ProjectError::at("BakeConflict", path, e))).map_err(|e| e.to_string())
        } else {
            own_write()?;
            fs::remove_file(path).map_err(|e| at(path, e))
        }
    }
}
