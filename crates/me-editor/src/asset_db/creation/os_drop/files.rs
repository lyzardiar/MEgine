//! Copy on a worker, validate the copy, then hand complete pairs back for
//! exclusive publication on a still-editable editor frame.
use super::Batch;
use me_asset::{AssetMeta, ImporterKind};
use me_project::StagingDir;
use std::{sync::atomic::{AtomicBool, Ordering}, fs::File, io::{self, BufReader, Error, Read, Write}, path::{Path, PathBuf}};

pub(super) struct Prepared {
    pub(super) batch: Batch,
    pub(super) assets: Vec<(PathBuf, PathBuf)>,
    pub(super) errors: Vec<String>,
    // The stage must be dropped before releasing destination directory pins.
    stage: Option<StagingDir>,
    _pins: Vec<File>,
}

impl Prepared {
    pub(super) fn retain_recovery(&mut self) {
        if let Some(stage) = self.stage.take() { std::mem::forget(stage); }
    }
}

pub(super) fn prepare(batch: Batch, project: &Path, pins: Vec<File>, cancel: &AtomicBool) -> Result<Prepared, String> {
    let stage = StagingDir::new(&batch.destination).map_err(|e| e.to_string())?;
    let mut assets = Vec::new();
    let mut errors = Vec::new();
    for (index, source) in batch.sources.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err("Import cancelled.".into()); }
        match prepare_file(source, &batch.destination, project, stage.path(), index, cancel) {
            Ok(pair) => assets.push(pair),
            Err(error) => errors.push(format!("{}: {error}", source.display())),
        }
    }
    Ok(Prepared { batch, assets, errors, stage: Some(stage), _pins: pins })
}

fn prepare_file(source: &Path, folder: &Path, project: &Path, stage: &Path, index: usize, cancel: &AtomicBool) -> io::Result<(PathBuf, PathBuf)> {
    if !source.is_absolute() || source.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(Error::other("Expected an absolute file path"));
    }
    let name = source.file_name().ok_or_else(|| Error::other("Drop ordinary files, not directories"))?;
    let name = me_project::relative_path(Path::new(name)).map_err(Error::other)?;
    if name.components().count() != 1 || name.to_string_lossy().starts_with('.') {
        return Err(Error::other("Hidden or invalid asset name"));
    }
    let target = folder.join(&name);
    if super::super::occupied(&target)? || super::super::occupied(&AssetMeta::sidecar_path(&target))? {
        return Err(Error::other("An asset or sidecar with this name already exists"));
    }
    let mut parents: Vec<_> = source.ancestors().skip(1).collect();
    parents.reverse();
    let _pins = parents.into_iter().map(me_project::pin_plain_directory).collect::<io::Result<Vec<_>>>()?;
    let mut file = me_project::open_plain_file(source, false, false)
        .map_err(|e| Error::other(format!("Expected an ordinary file; directories and links cannot be imported ({e})")))?;
    let ext = name.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let importer = match ext.as_str() {
        _ if me_asset::cooker::audio::AudioSourceKind::from_path(&name).is_some() => ImporterKind::Audio,
        "png" | "jpg" | "jpeg" | "webp" | "tga" | "glb" | "obj" | "fbx" => {
            super::super::classify(&name)?.2.ok_or_else(|| Error::other("Missing importer for this file"))?
        }
        "gltf" => return Err(Error::other("Dependency sets are unsupported. Export a self-contained GLB.")),
        "meta" => return Err(Error::other("External sidecars are excluded. Imported files receive a new GUID.")),
        _ => return Err(Error::other("Supported files: PNG, JPEG, WebP, TGA, WAV, OGG Vorbis, MP3, FLAC, ADTS AAC-LC, GLB, OBJ and FBX")),
    };
    // Keep the real extension for the image and audio importers.
    let staged = stage.join(format!("incoming-{index}.{ext}"));
    let mut output = File::create_new(&staged)?;
    let mut chunk = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) { return Err(Error::other("Import cancelled")); }
        let count = file.read(&mut chunk)?;
        if count == 0 { break; }
        output.write_all(&chunk[..count])?;
    }
    output.sync_all()?;
    drop(output);
    let relative = target.strip_prefix(project).map_err(Error::other)?.to_string_lossy().replace('\\', "/");
    let mut meta = AssetMeta::for_path(&relative, importer);
    match importer {
        ImporterKind::Audio => {
            let probe = me_asset::probe_audio_file(&staged).map_err(Error::other)?;
            meta.audio = me_asset::AudioImportSettings::for_source(probe.total_frames, probe.sample_rate_hz);
        }
        ImporterKind::GltfMesh => match ext.as_str() {
            "obj" => {
                let bytes = std::fs::read(&staged)?;
                me_asset::obj_import::cook_obj_bytes(&bytes, None).map_err(Error::other)?;
            }
            "fbx" => {
                let bytes = std::fs::read(&staged)?;
                me_asset::fbx_import::cook_fbx_bytes(&bytes).map_err(Error::other)?;
            }
            _ => validate_glb(&staged)?,
        },
        _ => {
            let expected = image::ImageFormat::from_extension(&ext).ok_or_else(|| Error::other("Unsupported image extension"))?;
            let mut input = image::ImageReader::new(BufReader::new(File::open(&staged)?)).with_guessed_format()?;
            // TGA has no required magic. Preserve the mismatch check for recognizable formats.
            if expected == image::ImageFormat::Tga && input.format().is_none() { input.set_format(expected); }
            if input.format() != Some(expected) { return Err(Error::other("Image bytes do not match the filename extension")); }
            input.decode().map_err(Error::other)?;
        }
    }
    let bytes = super::super::encoded(meta)?;
    let mut sidecar = File::create_new(AssetMeta::sidecar_path(&staged))?;
    sidecar.write_all(&bytes)?;
    sidecar.sync_all()?;
    Ok((staged, target))
}

// Only inspect the JSON chunk. A multi-gigabyte embedded BIN buffer should
// stay on disk; this import never resolves a URI on disk or over the network.
fn validate_glb(path: &Path) -> io::Result<()> {
    let mut file = BufReader::new(File::open(path)?);
    let length = file.get_ref().metadata()?.len();
    let mut header = [0; 20];
    file.read_exact(&mut header)?;
    let u32_at = |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
    let json_size = u64::from(u32_at(12));
    if &header[..4] != b"glTF" || u32_at(4) != 2 || u64::from(u32_at(8)) != length
        || &header[16..] != b"JSON" || json_size % 4 != 0 || json_size + 20 > length {
        return Err(Error::other("Invalid GLB 2 header or JSON chunk"));
    }
    let root = serde_json::from_reader(file.by_ref().take(json_size)).map_err(Error::other)?;
    let doc = gltf::Document::from_json(root).map_err(Error::other)?;
    for buffer in doc.buffers() {
        if let gltf::buffer::Source::Uri(uri) = buffer.source() && !uri.starts_with("data:") {
            return Err(Error::other("GLB references an external buffer. Embed the buffer before importing."));
        }
    }
    for image in doc.images() {
        if let gltf::image::Source::Uri { uri, .. } = image.source() && !uri.starts_with("data:") {
            return Err(Error::other("GLB references an external image. Embed the image before importing."));
        }
    }
    let remaining = length - 20 - json_size;
    let embedded = doc.buffers().find(|buffer| matches!(buffer.source(), gltf::buffer::Source::Bin));
    if remaining != 0 || embedded.is_some() {
        let mut chunk = [0; 8];
        file.read_exact(&mut chunk)?;
        let size = u64::from(u32::from_le_bytes(chunk[..4].try_into().unwrap()));
        if &chunk[4..] != b"BIN\0" || size % 4 != 0 || size + 8 != remaining
            || embedded.is_some_and(|buffer| size < buffer.length() as u64 || size - buffer.length() as u64 > 3) {
            return Err(Error::other("Invalid GLB binary buffer"));
        }
    }
    Ok(())
}
