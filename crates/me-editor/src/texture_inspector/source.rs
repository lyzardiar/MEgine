use crate::sprite_draft_feedback::{FileStamp, file_stamp};
use me_asset::{AssetMeta, CookCache, TextureImportSettings, meta::texture_meta_from_bytes, texture_import::cook_native_texture};
use me_project::{StagingDir, open_plain_file, pin_plain_directory, same_open_file};
use std::{fs::File, io::{self, Read}, path::Path};

const MAX_META: u64 = 2 << 20;
const MAX_SOURCE: u64 = 128 << 20;

pub(super) fn stamps(path: &Path) -> [FileStamp; 2] { [file_stamp(path), file_stamp(&AssetMeta::sidecar_path(path))] }

pub(super) fn sidecar_read_only(path: &Path) -> bool {
    std::fs::symlink_metadata(AssetMeta::sidecar_path(path)).is_ok_and(|meta| meta.permissions().readonly())
}

pub(super) struct Snapshot {
    pub meta: AssetMeta,
    pub meta_bytes: Option<Vec<u8>>,
    source: File,
    stamp: FileStamp,
}

impl Snapshot {
    pub fn read(root: &Path, path: &Path) -> Result<Self, String> {
        let relative = path.strip_prefix(root).map_err(|err| err.to_string())?;
        let canonical = root.canonicalize().map_err(|err| err.to_string())?;
        let actual = me_project::contained_file(&canonical, relative, "TextureMissing").map_err(|err| err.to_string())?;
        if actual != canonical.join(relative) { return Err("Texture path traverses a link.".into()); }
        let relative = relative.to_str().ok_or("Texture path must be Unicode.")?.replace('\\', "/");
        let source = open_plain_file(path, false, false).map_err(|err| err.to_string())?;
        let stamp = stamp(&source).map_err(|err| err.to_string())?;
        let meta_bytes = metadata(path).map_err(|err| err.to_string())?;
        let meta = texture_meta_from_bytes(meta_bytes.as_deref(), &relative, true).map_err(|err| err.to_string())?;
        Ok(Self { meta, meta_bytes, source, stamp })
    }

    fn current(&self, path: &Path) -> Result<File, String> {
        let file = open_plain_file(path, false, false).map_err(|err| err.to_string())?;
        if self.stamp != stamp(&file).map_err(|err| err.to_string())? || !same_open_file(&self.source, &file).map_err(|err| err.to_string())?
            || self.meta_bytes != metadata(path).map_err(|err| err.to_string())? {
            return Err("Texture source or sidecar changed on disk. Revert to load the current files.".into());
        }
        Ok(file)
    }

    pub fn import(&self, root: &Path, path: &Path, settings: TextureImportSettings, write: bool) -> Result<(), String> {
        let revision_error = |err| me_project::ProjectError::at("TextureChanged", path, err);
        let mut folder = root.to_owned();
        let mut pins = vec![pin_plain_directory(root).map_err(|err| err.to_string())?];
        let relative = path.strip_prefix(root).map_err(|err| err.to_string())?;
        for part in relative.parent().unwrap_or(Path::new("")).components() {
            if let std::path::Component::Normal(name) = part { folder.push(name); }
            else { return Err("Texture path is outside the Project.".into()); }
            pins.push(pin_plain_directory(&folder).map_err(|err| err.to_string())?);
        }
        if write && sidecar_read_only(path) { return Err("The texture sidecar is read-only.".into()); }
        let source = read_limited(self.current(path)?, MAX_SOURCE).map_err(|err| err.to_string())?;
        let settings = settings.effective();
        for relative in ["Library", "Library/Cache"] {
            pins.push(create_pinned_directory(&root.join(relative)).map_err(|err| err.to_string())?);
        }
        let cache_dir = root.join("Library/Cache");
        let cache = CookCache::new(&cache_dir, 2 << 30).map_err(|err| err.to_string())?;
        let cooked = cache.path_for(settings.native_cook_key(&source));
        pins.push(create_pinned_directory(cooked.parent().unwrap()).map_err(|err| err.to_string())?);
        match open_plain_file(&cooked, false, false) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        let check = || {
            if write && sidecar_read_only(path) { return Err(revision_error("The texture sidecar is read-only.".to_owned())); }
            let current = read_limited(self.current(path).map_err(revision_error)?, MAX_SOURCE)
                .map_err(|err| me_project::ProjectError::at("TextureChanged", path, err))?;
            if current == source { Ok(()) } else { Err(revision_error("Texture source changed on disk. Revert to reload.".to_owned())) }
        };
        if write {
            cook_native_texture(&cache, path, &source, settings).map_err(|err| err.to_string())?;
            let mut meta = self.meta.clone();
            meta.texture = settings;
            meta.importer = if settings.normal_map { me_asset::ImporterKind::TextureNormal } else { me_asset::ImporterKind::TextureColor };
            let sidecar = AssetMeta::sidecar_path(path);
            if self.meta_bytes.as_ref().is_some_and(|bytes| bytes.starts_with(me_base::MEBIN_MAGIC)) {
                let bytes = meta.encode_bin().map_err(|err| err.to_string())?;
                me_project::atomic_bytes_checked(&sidecar, &folder, &bytes, true, check).map_err(|err| err.to_string())?;
            } else {
                me_project::atomic_ron_checked(&sidecar, &folder, &meta, self.meta_bytes.is_some(), check).map_err(|err| err.to_string())?;
            }
        } else {
            // Explicit Reimport rebuilds the payload even if the current key exists.
            let stage = StagingDir::new(&cache_dir).map_err(|err| err.to_string())?;
            let scratch = CookCache::new(stage.path(), 0).map_err(|err| err.to_string())?;
            let (key, _) = cook_native_texture(&scratch, path, &source, settings).map_err(|err| err.to_string())?;
            check().map_err(|err| err.to_string())?;
            std::fs::rename(scratch.path_for(key), &cooked).map_err(|err| format!("{}: {err}", cooked.display()))?;
        }
        Ok(())
    }
}

fn create_pinned_directory(path: &Path) -> io::Result<File> {
    match std::fs::create_dir(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    pin_plain_directory(path)
}

fn stamp(file: &File) -> io::Result<FileStamp> {
    let meta = file.metadata()?;
    Ok(Some((meta.modified()?, meta.len())))
}

fn metadata(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match open_plain_file(&AssetMeta::sidecar_path(path), false, false) {
        Ok(file) => read_limited(file, MAX_META).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_limited(file: File, max: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max { return Err(io::Error::other("Texture file exceeds the import size limit.")); }
    Ok(bytes)
}
