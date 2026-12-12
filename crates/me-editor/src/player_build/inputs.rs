//! Bind the saved build list to bytes before the CLI opens it, leaving unrelated
//! project assets and the import cache in their original locations.
use me_asset::{AssetMeta, ImporterKind};
use me_project::{PROJECT_FILE, ProjectSceneEntry, StagingDir};
use std::{fs::{self, File}, io::{self, Read, Write}, path::{Path, PathBuf}};

pub(super) struct Snapshot {
    stage: StagingDir,
    files: Vec<(PathBuf, blake3::Hash)>,
}

impl Snapshot {
    pub(super) fn path(&self) -> &Path { self.stage.path() }

    pub(super) fn capture(root: &Path, parent: &Path, manifest: &[u8], rows: &[ProjectSceneEntry]) -> Result<Self, String> {
        let stage = StagingDir::new(parent).map_err(|e| e.to_string())?;
        let layout = if me_project::asset_mount(root) == root { "scenes" } else { "assets" };
        fs::create_dir(stage.path().join(layout)).map_err(|e| e.to_string())?;
        let mut snapshot = Self { stage, files: Vec::new() };
        let manifest_path = Path::new(PROJECT_FILE);
        if snapshot.copy(root, manifest_path)? != blake3::hash(manifest) {
            return Err("The saved project manifest changed. Reopen Build Settings before building.".into());
        }
        for scene in rows {
            let path = me_project::relative_path(Path::new(&scene.path)).map_err(|e| e.to_string())?;
            snapshot.copy(root, &path)?;
            snapshot.copy(root, &AssetMeta::sidecar_path(&path))?;
            let meta = AssetMeta::read(&snapshot.path().join(&path), &scene.path, ImporterKind::Scene)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.importer != ImporterKind::Scene || meta.guid != scene.guid || meta.guid.is_zero() {
                return Err(format!("Saved scene identity changed: {}", path.display()));
            }
        }
        snapshot.verify(root)?;
        Ok(snapshot)
    }

    fn copy(&mut self, root: &Path, path: &Path) -> Result<blake3::Hash, String> {
        let source = open_source(root, path)?;
        let target = self.path().join(path);
        let write = || -> io::Result<blake3::Hash> {
            fs::create_dir_all(target.parent().expect("captured file has parent"))?;
            let mut target = File::create_new(&target)?;
            let mut hash = blake3::Hasher::new();
            let mut source = source;
            let mut buf = [0; 64 * 1024];
            loop {
                let n = source.read(&mut buf)?;
                if n == 0 { break; }
                target.write_all(&buf[..n])?;
                hash.update(&buf[..n]);
            }
            Ok(hash.finalize())
        };
        let digest = write().map_err(|e| format!("Could not capture {}: {e}", path.display()))?;
        self.files.push((path.to_owned(), digest));
        Ok(digest)
    }

    pub(super) fn publish(&self, root: &Path, staged: &Path, destination: &Path) -> Result<(), String> {
        self.verify(root)?;
        me_project::rename_exclusive(staged, destination)
            .map_err(|e| format!("Publish {}: {e}", destination.display()))
    }

    pub(super) fn verify(&self, root: &Path) -> Result<(), String> {
        for (path, expected) in &self.files {
            let mut hash = blake3::Hasher::new();
            hash.update_reader(open_source(root, path)?).map_err(|e| format!("{}: {e}", path.display()))?;
            if hash.finalize() != *expected {
                return Err(format!("Saved build input changed during packaging: {}. Review the scene list and build again.", path.display()));
            }
        }
        Ok(())
    }
}

fn open_source(root: &Path, path: &Path) -> Result<File, String> {
    let source = me_project::contained_file(root, path, "BuildInputMissing").map_err(|e| e.to_string())?;
    File::open(&source).map_err(|e| format!("{}: {e}", source.display()))
}
