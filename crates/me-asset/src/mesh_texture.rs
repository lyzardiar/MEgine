//! Mesh material textures. Index only identities and read encoded pixels on demand.
use crate::{AssetMeta, ImporterKind, SpriteFilterMode, TextureImportSettings};
use image::{ImageFormat, ImageReader, RgbaImage};
use me_base::AssetGuid;
use me_platform::{Vfs, VfsError};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 32 << 20;
const MAX_META: usize = 2 << 20;
const MAX_EDGE: u32 = 8192;
const MAX_PIXELS: u64 = 16 << 20;

#[derive(Debug)]
pub struct Source {
    pub guid: Option<AssetGuid>,
    pub path: String,
    pub bytes: Vec<u8>,
    pub digest: [u8; 32],
    pub meta: Option<Vec<u8>>,
}

impl Source {
    pub fn material_digest(&self) -> [u8; 32] {
        match self.material_settings() {
            Ok(None) => self.digest,
            Ok(Some(settings)) => {
                let mut tag = *b"mesh-texture-pixels-v1\0\0\0\0\0\0";
                tag[22] = u8::from(settings.srgb);
                tag[23] = u8::from(settings.normal_map);
                tag[24..].copy_from_slice(&settings.max_size.to_le_bytes());
                crate::CookKey::compute(&self.digest, &[], &tag).0
            }
            Err(_) => crate::CookKey::compute(&self.digest, &[*blake3::hash(self.meta.as_deref().unwrap_or_default()).as_bytes()], b"mesh-texture-invalid-sidecar-v1").0,
        }
    }

    pub fn material_settings(&self) -> Result<Option<TextureImportSettings>, String> {
        material_settings(&self.path, self.meta.as_deref())
    }

    pub fn decode_material_pixels(&self, color: bool) -> Result<RgbaImage, String> {
        let settings = self.material_settings()?;
        let pixels = self.decode()?;
        Ok(prepare_material_pixels(pixels, settings, color))
    }

    pub fn decode(&self) -> Result<RgbaImage, String> {
        let fail = |e: image::ImageError| format!("{}: {e}", self.path);
        if self.bytes.len() > MAX_BYTES {
            return Err(format!("{}: encoded texture exceeds 32 MiB", self.path));
        }
        let format = image::guess_format(&self.bytes).map_err(fail)?;
        if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) {
            return Err(format!("{}: expected PNG, JPEG or WebP", self.path));
        }
        let reader = || {
            let mut reader = ImageReader::with_format(Cursor::new(self.bytes.as_slice()), format);
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(MAX_EDGE);
            limits.max_image_height = Some(MAX_EDGE);
            limits.max_alloc = Some(128 << 20);
            reader.limits(limits);
            reader
        };
        let (w, h) = reader().into_dimensions().map_err(fail)?;
        if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE || u64::from(w) * u64::from(h) > MAX_PIXELS {
            return Err(format!("{}: invalid or oversized texture {w}x{h}", self.path));
        }
        reader().decode().map(|image| image.into_rgba8()).map_err(fail)
    }
}

/// Only the native generic importer contributes settings to a material slot.
pub fn material_settings(path: &str, bytes: Option<&[u8]>) -> Result<Option<TextureImportSettings>, String> {
    let Some(bytes) = bytes else { return Ok(None); };
    let current = bytes.starts_with(me_base::MEBIN_MAGIC) || std::str::from_utf8(bytes).is_ok_and(|text| text.trim_start_matches('\u{feff}').trim_start().starts_with('('));
    if !current { return Ok(None); }
    let meta = crate::meta::texture_meta_from_bytes(Some(bytes), path, true).map_err(|error| error.to_string())?;
    if !matches!(meta.importer, ImporterKind::TextureColor | ImporterKind::TextureNormal) { return Ok(None); }
    let default = AssetMeta::for_path(path, meta.importer).texture;
    let texture = TextureImportSettings { raw_image_filter: SpriteFilterMode::raw_image_default(), desktop_format: crate::DesktopTextureFormat::Auto, ..meta.texture };
    if texture == default { return Ok(None); }
    Ok(Some(texture.effective()))
}

/// Convert color into the sRGB encoding required by color arrays. Data slots keep their channels.
pub fn prepare_material_pixels(mut pixels: RgbaImage, settings: Option<TextureImportSettings>, color: bool) -> RgbaImage {
    let Some(settings) = settings else { return pixels; };
    let (width, height) = settings.limited_dimensions(pixels.width(), pixels.height());
    if (width, height) != pixels.dimensions() {
        pixels = image::imageops::resize(&pixels, width, height, image::imageops::FilterType::Triangle);
    }
    if color && !settings.normal_map && !settings.srgb {
        let linear_to_srgb: [u8; 256] = std::array::from_fn(|index| {
            let linear = index as f32 / 255.0;
            let encoded = if linear <= 0.0031308 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
            (encoded * 255.0).round() as u8
        });
        for pixel in pixels.pixels_mut() {
            for value in &mut pixel.0[..3] { *value = linear_to_srgb[usize::from(*value)]; }
        }
    }
    pixels
}

enum Storage {
    Native(PathBuf),
    Mounted(Vfs),
}

pub struct Index {
    storage: Storage,
    flat: bool,
    paths: BTreeMap<String, Result<Option<AssetGuid>, String>>,
    // None means that more than one candidate owns this identity.
    guids: BTreeMap<AssetGuid, Option<String>>,
}

impl Index {
    pub fn scan(project: &Path) -> Result<Self, String> {
        let root = native_root(project)?;
        let (flat, files) = crate::sprite_index::project_asset_files(&root).map_err(|e| e.to_string())?;
        Ok(Self::build(
            Storage::Native(root),
            flat,
            files.into_iter().map(|(path, _)| path),
        ))
    }

    pub fn from_vfs(vfs: &Vfs, files: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self, String> {
        let mut paths = Vec::new();
        let mut flat = true;
        for file in files {
            let path = file.as_ref();
            if !supported(path.strip_suffix(".meta").unwrap_or(path)) {
                continue;
            }
            let path = normalized(path, true)?;
            flat &= !path.starts_with("assets/");
            paths.push(path);
        }
        Ok(Self::build(Storage::Mounted(vfs.clone()), flat, paths))
    }

    fn build(storage: Storage, flat: bool, files: impl IntoIterator<Item = String>) -> Self {
        let mut paths = BTreeMap::new();
        let mut guids = BTreeMap::new();
        // Do not open every image merely to probe for an optional sidecar.
        let mut sidecars = BTreeSet::new();
        for file in files {
            let path = file.strip_suffix(".meta").unwrap_or(&file);
            if !supported(path) || !normalized(path, flat).is_ok_and(|value| value == path) {
                continue;
            }
            if path.len() == file.len() {
                paths.insert(file, Ok(None));
            } else {
                sidecars.insert(path.to_owned());
            }
        }
        for path in sidecars {
            let guid = storage
                .metadata(&path)
                .and_then(|(id, _)| id.ok_or_else(|| format!("Missing mesh texture sidecar: {path}.meta")));
            // Orphan sidecars count towards collisions but cannot resolve as images.
            if let Ok(id) = guid {
                guids
                    .entry(id)
                    .and_modify(|row| *row = None)
                    .or_insert_with(|| Some(path.clone()));
            }
            if let Some(row) = paths.get_mut(&path) {
                *row = guid.map(Some);
            }
        }
        Self {
            storage,
            flat,
            paths,
            guids,
        }
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, path: &str) -> Result<Source, String> {
        let hint = if path.is_empty() {
            String::new()
        } else {
            normalized(path, self.flat)?
        };
        let relative = match guid {
            Some(id) => match self.guids.get(&id) {
                Some(Some(found)) => found,
                Some(None) => return Err(format!("Duplicate mesh texture GUID {id} ({path})")),
                None => return Err(format!("Missing mesh texture GUID {id} ({path})")),
            },
            None => &hint,
        };
        let indexed = self
            .paths
            .get(relative)
            .ok_or_else(|| format!("Missing mesh texture: {path}"))?
            .clone()?;
        if let Some(id) = indexed
            && self.guids.get(&id) == Some(&None)
        {
            return Err(format!("Duplicate mesh texture GUID {id} ({path})"));
        }
        let source = self.storage.load(relative, indexed)?;
        if source.guid != indexed {
            return Err(format!("{relative}: mesh texture identity changed since indexing"));
        }
        Ok(source)
    }
}

/// Read one validated selection. Only Index::resolve can detect duplicates or follow moves.
pub fn read_selected(project: &Path, guid: Option<AssetGuid>, path: &str) -> Result<Source, String> {
    let root = native_root(project)?;
    let path = normalized(path, me_project::asset_mount(&root) == root)?;
    Storage::Native(root).load(&path, guid)
}

fn supported(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        ["png", "jpg", "jpeg", "webp"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    })
}

fn normalized(path: &str, flat: bool) -> Result<String, String> {
    let path = path.replace('\\', "/");
    me_project::relative_path(Path::new(&path)).map_err(|e| e.to_string())?;
    let root = path.split('/').next().unwrap_or_default();
    if (!flat && root != "assets")
        || path.split('/').any(|part| part.starts_with('.'))
        || ["Library", "target", "tmp", "ProjectSettings"]
            .iter()
            .any(|dir| root.eq_ignore_ascii_case(dir))
    {
        return Err(format!("Invalid mesh texture path: {path}"));
    }
    Ok(path)
}

pub(crate) fn native_root(project: &Path) -> Result<PathBuf, String> {
    let meta = project.symlink_metadata().map_err(|e| e.to_string())?;
    if !meta.is_dir() || crate::file::is_link(&meta) {
        return Err(format!("Invalid project root: {}", project.display()));
    }
    project.canonicalize().map_err(|e| e.to_string())
}

impl Storage {
    fn load(&self, path: &str, expected: Option<AssetGuid>) -> Result<Source, String> {
        if !supported(path) {
            return Err(format!("Unsupported mesh texture: {path}"));
        }
        let (guid, meta) = self.metadata(path)?;
        if let Some(id) = expected
            && guid != Some(id)
        {
            return Err(format!(
                "{path}: mesh texture GUID mismatch, expected {id}, got {guid:?}"
            ));
        }
        let bytes = self
            .read(path, MAX_BYTES)?
            .ok_or_else(|| format!("Missing mesh texture: {path}"))?;
        let digest = *blake3::hash(&bytes).as_bytes();
        Ok(Source {
            guid,
            path: path.into(),
            bytes,
            digest,
            meta,
        })
    }

    fn metadata(&self, path: &str) -> Result<(Option<AssetGuid>, Option<Vec<u8>>), String> {
        let Some(bytes) = self.read(&format!("{path}.meta"), MAX_META)? else {
            return Ok((None, None));
        };
        let id = identity(&bytes).ok_or_else(|| format!("{path}.meta: invalid mesh texture metadata"))?;
        Ok((Some(id), Some(bytes)))
    }

    fn read(&self, path: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
        let vfs = match self {
            Self::Native(root) => return read_native(root, path, limit),
            Self::Mounted(vfs) => vfs,
        };
        if let Some(os) = vfs.resolve_os_path(path) {
            let root = os
                .ancestors()
                .nth(Path::new(path).components().count())
                .ok_or_else(|| format!("Invalid mount: {path}"))?;
            return read_native(&native_root(root)?, path, limit);
        }
        let stamp = match vfs.stamp(path) {
            Ok(stamp) => stamp,
            Err(VfsError::NotFound(_)) => return Ok(None),
            Err(error) => return Err(format!("{path}: {error}")),
        };
        if stamp.len > limit as u64 {
            return Err(format!("{path} exceeds {limit} bytes"));
        }
        let bytes = vfs.read_shared_bytes(path).map_err(|e| format!("{path}: {e}"))?;
        if bytes.len() as u64 != stamp.len {
            return Err(format!("{path}: inconsistent VFS length"));
        }
        Ok(Some(bytes.to_vec()))
    }
}

pub(crate) fn read_native(root: &Path, path: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
    let relative = Path::new(path);
    let error = |e: std::io::Error| format!("{path}: {e}");
    let mut parent = root.to_owned();
    #[cfg(any(windows, unix))]
    let mut pins = vec![me_project::pin_plain_directory(root).map_err(error)?];
    for part in relative.parent().unwrap_or(Path::new("")) {
        parent.push(part);
        #[cfg(any(windows, unix))]
        pins.push(me_project::pin_plain_directory(&parent).map_err(error)?);
        #[cfg(not(any(windows, unix)))]
        if crate::file::is_link(&parent.symlink_metadata().map_err(error)?) {
            return Err(format!("Linked folder: {path}"));
        }
    }
    let full = root.join(relative);
    match full.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(error(e)),
        Ok(m) if !m.is_file() || crate::file::is_link(&m) => return Err(format!("Expected a regular file: {path}")),
        Ok(m) if m.len() > limit as u64 => return Err(format!("{path} exceeds {limit} bytes")),
        _ => {}
    }
    #[cfg(any(windows, unix))]
    let file = me_project::open_plain_file(&full, false, false).map_err(error)?;
    #[cfg(not(any(windows, unix)))]
    let file = std::fs::File::open(&full).map_err(error)?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(error)?;
    if bytes.len() > limit {
        return Err(format!("{path} exceeds {limit} bytes"));
    }
    Ok(Some(bytes))
}

fn identity(bytes: &[u8]) -> Option<AssetGuid> {
    if bytes.starts_with(me_base::MEBIN_MAGIC) {
        let meta = crate::AssetMeta::parse_bytes(bytes).ok()?;
        if !(1..=crate::meta::ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version)
            || !matches!(
                meta.importer,
                ImporterKind::Sprite | ImporterKind::TextureColor | ImporterKind::TextureNormal | ImporterKind::Raw
            )
            || meta.guid.is_zero()
        {
            return None;
        }
        return Some(meta.guid);
    }
    #[cfg(feature = "ron-format")]
    {
        // Avoid materializing potentially large Sprite slice lists when indexing.
        #[derive(serde::Deserialize)]
        struct Header {
            schema_version: u32,
            guid: AssetGuid,
            importer: ImporterKind,
        }
        let text = std::str::from_utf8(bytes).ok()?.trim_start_matches('\u{feff}').trim();
        let id = if text.starts_with('{') {
            let json: serde_json::Value = serde_json::from_str(text).ok()?;
            if json
                .get("schemaVersion")
                .or_else(|| json.get("schema_version"))
                .is_some_and(|v| !matches!(v.as_u64(), Some(1 | 2)))
            {
                return None;
            }
            let mut ids = ["/guid", "/uuid", "/mengine/guid"]
                .into_iter()
                .filter_map(|field| json.pointer(field));
            let first = ids.next()?.as_str()?.parse::<AssetGuid>().ok()?;
            if ids.any(|value| value.as_str().and_then(|s| s.parse().ok()) != Some(first)) {
                return None;
            }
            first
        } else if let Some(id) = text.strip_prefix("guid:") {
            id.trim().trim_matches('"').parse().ok()?
        } else {
            let header: Header = ron::from_str(text).ok()?;
            if !(1..=crate::meta::ASSET_META_SCHEMA_VERSION).contains(&header.schema_version)
                || !matches!(
                    header.importer,
                    ImporterKind::Sprite | ImporterKind::TextureColor | ImporterKind::TextureNormal | ImporterKind::Raw
                )
            {
                return None;
            }
            header.guid
        };
        return (!id.is_zero()).then_some(id);
    }
    #[cfg(not(feature = "ron-format"))]
    None
}

#[cfg(test)]
mod tests;
