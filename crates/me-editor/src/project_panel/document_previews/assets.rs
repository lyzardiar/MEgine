use super::super::preview_stamp::PreviewStamp;
use image::{ImageFormat, ImageReader, RgbaImage};
use me_asset::{AssetMeta, SpriteImportSettings, SpriteRegion};
use me_base::AssetGuid;
use std::{collections::HashMap, fs, io::{Cursor, Read}, path::{Path, PathBuf}, rc::Rc};

const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_META_BYTES: u64 = 96 * 1024;
const MAX_PIXELS: usize = 6 * 1024 * 1024;
pub(super) const MAX_IMAGES: usize = 24;
const MAX_CANVAS_IMAGES: usize = 256;
const MAX_CANVAS_ENCODED_BYTES: u64 = 24 * 1024 * 1024;

#[derive(Default)]
pub(in crate::project_panel) struct Dependencies {
    files: Vec<Dependency>,
    folders: Vec<(PathBuf, Option<std::time::SystemTime>)>,
}

struct Dependency {
    relative: PathBuf,
    reject_links: bool,
    state: Option<FileState>,
}

#[derive(PartialEq, Eq)]
struct FileState {
    actual: PathBuf,
    stamp: PreviewStamp,
}

impl Dependencies {
    pub(in crate::project_panel) fn bytes(&self) -> usize {
        self.files.capacity() * std::mem::size_of::<Dependency>()
            + self.folders.capacity() * std::mem::size_of::<(PathBuf, Option<std::time::SystemTime>)>()
            + self.folders.iter().map(|(path, _)| path.capacity()).sum::<usize>()
            + self.files.iter().map(|source|
                source.relative.capacity() + source.state.as_ref().map_or(0, |state| state.actual.capacity())
            ).sum::<usize>()
    }

    pub(in crate::project_panel) fn changed(&self, project: &Path) -> bool {
        let Ok(root) = project.canonicalize() else { return true };
        let mount = me_project::asset_mount(&root);
        self.files.iter().any(|source|
            observe(&root, &mount, &source.relative, source.reject_links).as_ref() != source.state.as_ref()
        ) || self.folders.iter().any(|(path, stamp)| folder_stamp(&root, &mount, path) != *stamp)
    }

    fn watch(&mut self, root: &Path, mount: &Path, relative: PathBuf, reject_links: bool) -> Option<PathBuf> {
        let state = observe(root, mount, &relative, reject_links);
        let path = state.as_ref().map(|state| state.actual.clone());
        self.files.push(Dependency { relative, reject_links, state });
        path
    }
}

fn folder_stamp(root: &Path, mount: &Path, relative: &Path) -> Option<std::time::SystemTime> {
    let path = root.join(relative);
    if !path.starts_with(mount) { return None; }
    let mut child = root.to_owned();
    for part in relative.components() {
        child.push(part);
        let meta = fs::symlink_metadata(&child).ok()?;
        if !meta.is_dir() || me_project::cache_paths::is_reparse_or_symlink(&meta) { return None; }
    }
    let actual = path.canonicalize().ok()?;
    if !actual.starts_with(mount) || !me_project::same_absolute_path(&actual, &path) { return None; }
    fs::metadata(actual).ok()?.modified().ok()
}

fn observe(root: &Path, mount: &Path, relative: &Path, reject_links: bool) -> Option<FileState> {
    if reject_links {
        let mut path = root.to_owned();
        for part in relative.components() {
            path.push(part);
            if me_project::cache_paths::is_reparse_or_symlink(&fs::symlink_metadata(&path).ok()?) { return None; }
        }
    }
    let actual = me_project::contained_file(root, relative, "Preview source missing").ok()?;
    if !actual.starts_with(mount)
        || reject_links && !me_project::same_absolute_path(&actual, &root.join(relative))
    { return None; }
    let stamp = PreviewStamp::observe(&actual)?;
    Some(FileState { actual, stamp })
}

pub(super) fn read_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    read_bounded(path, limit, None)
}

fn read_bounded(path: &Path, limit: u64, cancelled: Option<&dyn Fn() -> bool>) -> Option<Vec<u8>> {
    if cancelled.is_some_and(|stop| stop()) { return None; }
    if !fs::symlink_metadata(path).ok()?.is_file() { return None; }
    let mut file = fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > limit { return None; }
    let mut contents = Vec::with_capacity(meta.len() as usize);
    if let Some(stop) = cancelled {
        while contents.len() as u64 <= limit {
            if stop() { return None; }
            let bytes = (limit + 1 - contents.len() as u64).min(64 * 1024);
            if (&mut file).take(bytes).read_to_end(&mut contents).ok()? == 0 { break; }
        }
    } else {
        (&mut file).take(limit + 1).read_to_end(&mut contents).ok()?;
    }
    (contents.len() as u64 <= limit).then_some(contents)
}

#[derive(Clone)]
pub(super) struct Texture {
    pub pixels: Rc<RgbaImage>,
    pub region: SpriteRegion,
}

pub(super) struct ImageSource {
    pub(super) guid: Option<AssetGuid>,
    pub(super) settings: SpriteImportSettings,
    pub(super) pixels: Rc<RgbaImage>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageKind { Regular, Atlas, Pack }

// The sample packs use v1 JSON sidecars. These carry identity only, never
// sprite import settings. Do not accept them as a fallback for malformed RON.
fn pack_guid(text: &str) -> Option<AssetGuid> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields, rename_all = "camelCase")]
    struct Header {
        schema_version: u32,
        guid: String,
        importer: String,
    }
    let guid = if text.trim_start().starts_with('{') {
        let header: Header = serde_json::from_str(text).ok()?;
        if header.schema_version != 1 || header.importer != "texture" { return None; }
        header.guid.parse::<AssetGuid>().ok()?
    } else {
        use me_asset::ImporterKind::{Raw, Sprite, TextureColor, TextureNormal};
        let meta: AssetMeta = ron::Options::default().with_recursion_limit(16).from_str(text).ok()?;
        if !(1..=me_asset::meta::ASSET_META_SCHEMA_VERSION).contains(&meta.schema_version)
            || !matches!(meta.importer, Raw | Sprite | TextureColor | TextureNormal) { return None; }
        meta.guid
    };
    (!guid.is_zero()).then_some(guid)
}

impl ImageSource {
    pub(super) fn texture(&self, slice: u32) -> Option<Texture> {
        if slice != 0 && (self.settings.mode != me_asset::SpriteMode::Multiple
            || self.settings.slices.iter().filter(|item| item.id == slice).take(2).count() != 1)
        { return None; }
        let region = self.settings.region([self.pixels.width(), self.pixels.height()], slice).ok()?;
        Some(Texture { pixels: Rc::clone(&self.pixels), region })
    }
}

pub(in crate::project_panel) struct Assets<'a> {
    pub(in crate::project_panel) paths: Option<&'a crate::asset_db::refresh::PreviewPaths>,
    pub(super) cancelled: Option<&'a dyn Fn() -> bool>,
    project: PathBuf,
    mount: PathBuf,
    deps: &'a mut Dependencies,
    images: HashMap<PathBuf, ImageSource>,
    pixels_left: usize,
    image_limit: usize,
    encoded_left: u64,
}

impl<'a> Assets<'a> {
    pub(in crate::project_panel) fn new(project: &Path, deps: &'a mut Dependencies) -> Option<Self> {
        let project = project.canonicalize().ok()?;
        let mount = me_project::asset_mount(&project);
        if !mount.is_dir() { return None; }
        Some(Self { paths: None, cancelled: None, project, mount, deps, images: HashMap::new(), pixels_left: MAX_PIXELS,
            image_limit: MAX_IMAGES, encoded_left: u64::MAX })
    }

    pub(super) fn enable_canvas_fallback(&mut self, cancelled: &'a dyn Fn() -> bool) {
        self.image_limit = MAX_CANVAS_IMAGES;
        self.encoded_left = MAX_CANVAS_ENCODED_BYTES;
        self.cancelled = Some(cancelled);
    }

    pub(in crate::project_panel) fn document(&mut self, path: &Path) -> Option<PathBuf> {
        let actual = path.canonicalize().ok()?;
        let relative = actual.strip_prefix(&self.project).ok()?.to_owned();
        self.deps.watch(&self.project, &self.mount, relative, false)
    }

    pub(super) fn prefab_canvas(&mut self, file: &Path) -> Option<[f32; 2]> {
        let relative = AssetMeta::sidecar_path(file).strip_prefix(&self.project).ok()?.to_owned();
        let path = self.deps.watch(&self.project, &self.mount, relative, true)?;
        let bytes = read_bounded(&path, MAX_META_BYTES, self.cancelled)?;
        let meta: AssetMeta = ron::Options::default().with_recursion_limit(16).from_bytes(&bytes).ok()?;
        meta.prefab_reference_resolution()
    }

    pub(super) fn atlas_path(&self, relative: &Path) -> Option<PathBuf> {
        if relative.as_os_str().len() > 1024 { return None; }
        let relative = me_project::relative_path(relative).ok()?;
        if relative.components().count() > 32 || !self.project.join(&relative).starts_with(&self.mount)
            || relative.components().any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
        { return None; }
        Some(relative)
    }

    pub(super) fn atlas_document(&mut self, relative: &Path) -> Option<PathBuf> {
        let relative = self.atlas_path(relative)?;
        self.deps.watch(&self.project, &self.mount, relative, true)
    }

    pub(super) fn atlas_folder(&mut self, relative: &Path) -> Option<PathBuf> {
        let relative = self.atlas_path(relative)?;
        let stamp = folder_stamp(&self.project, &self.mount, &relative);
        let actual = stamp.map(|_| self.project.join(&relative));
        self.deps.folders.push((relative, stamp));
        actual
    }

    pub(super) fn model_buffer(&mut self, model: &Path, buffer: &Path) -> Option<PathBuf> {
        let relative = model.parent()?.strip_prefix(&self.project).ok()?.join(buffer);
        self.deps.watch(&self.project, &self.mount, relative, true)
    }

    pub(super) fn texture(&mut self, path: &str, guid: Option<AssetGuid>, slice: u32) -> Option<Option<Texture>> {
        let guid = guid.filter(|guid| !guid.is_zero());
        if path.is_empty() && guid.is_none() { return (slice == 0).then_some(None); }
        self.image(path, guid)?.texture(slice).map(Some)
    }

    // Resolve by identity before looking at the hint. Recheck the actual
    // sidecar when opening it so a replacement cannot inherit an old preview.
    pub(super) fn image(&mut self, path: &str, guid: Option<AssetGuid>) -> Option<&ImageSource> {
        if path.len() > 1024 { return None; }
        let relative = match (guid, self.paths) {
            (Some(id), Some(paths)) => paths.get(&id)?.clone()?,
            _ => me_project::relative_path(Path::new(path)).ok()?,
        };
        if !self.images.contains_key(&relative) {
            if self.images.len() == self.image_limit { return None; }
            let child = self.load(relative.clone(), ImageKind::Regular)?;
            self.images.insert(relative.clone(), child);
        }
        let entry = self.images.get(&relative)?;
        if guid.is_some() && guid != entry.guid { return None; }
        Some(entry)
    }

    pub(super) fn resolve_map_path(&self, reference: &me_scene::MeshTextureRef) -> Option<PathBuf> {
        if reference.guid.is_some_and(|id| id.is_zero()) || reference.path.len() > 1024 { return None; }
        let relative = match (reference.guid, self.paths) {
            (Some(id), Some(paths)) => paths.get(&id)?.clone()?,
            _ => me_project::relative_path(Path::new(&reference.path)).ok()?,
        };
        if !crate::canvas_ops::mesh_texture_asset(&relative) { return None; }
        Some(relative)
    }

    pub(in crate::project_panel) fn watch_map(&mut self, reference: &me_scene::MeshTextureRef) -> Option<PathBuf> {
        let relative = self.resolve_map_path(reference)?;
        let sidecar = AssetMeta::sidecar_path(&relative);
        let actual = self.deps.watch(&self.project, &self.mount, relative, false)?;
        let _ = self.deps.watch(&self.project, &self.mount, sidecar, false);
        Some(actual)
    }

    pub(super) fn map(&mut self, reference: &me_scene::MeshTextureRef) -> Option<Rc<RgbaImage>> {
        let _ = self.resolve_map_path(reference)?;
        let image = self.image(&reference.path, reference.guid)?;
        Some(Rc::clone(&image.pixels))
    }

    pub(super) fn atlas_sheet(&mut self, relative: &Path) -> Option<ImageSource> {
        let relative = self.atlas_path(relative)?;
        self.load(relative, ImageKind::Atlas)
    }

    fn resolve_pack_map_path(&self, file: &Path, raw: &str) -> Option<PathBuf> {
        let folder = file.strip_prefix(&self.project).ok()?.parent()?;
        if !folder.file_name()?.eq_ignore_ascii_case("Materials") || raw.len() > 1024 { return None; }
        let raw = raw.trim().replace('\\', "/");
        let path = raw.strip_prefix("Assets/").or_else(|| raw.strip_prefix("assets/")).unwrap_or(&raw);
        let child = me_project::relative_path(Path::new(path)).ok()?;
        let relative = self.atlas_path(&folder.parent()?.join(child))?;
        if !crate::canvas_ops::mesh_texture_asset(&relative) { return None; }
        Some(relative)
    }

    pub(in crate::project_panel) fn watch_pack_map(&mut self, file: &Path, raw: &str) -> Option<PathBuf> {
        let relative = self.resolve_pack_map_path(file, raw)?;
        let sidecar = AssetMeta::sidecar_path(&relative);
        let actual = self.deps.watch(&self.project, &self.mount, relative, true)?;
        let _ = self.deps.watch(&self.project, &self.mount, sidecar, true);
        Some(actual)
    }

    // The package importer resolves Assets/... against the pack root. Only
    // infer that root for <pack>/Materials/file.mmat, never search ancestors.
    pub(in crate::project_panel) fn pack_map(&mut self, file: &Path, raw: &str) -> Option<Rc<RgbaImage>> {
        let relative = self.resolve_pack_map_path(file, raw)?;
        // Each worker job owns its Assets. A pack job only reads pack maps.
        if !self.images.contains_key(&relative) {
            if self.images.len() == MAX_IMAGES { return None; }
            let image = self.load(relative.clone(), ImageKind::Pack)?;
            self.images.insert(relative.clone(), image);
        }
        Some(Rc::clone(&self.images.get(&relative)?.pixels))
    }

    fn load(&mut self, relative: PathBuf, kind: ImageKind) -> Option<ImageSource> {
        let require_sprite = kind == ImageKind::Atlas;
        let reject_links = kind != ImageKind::Regular;
        let format = ImageFormat::from_path(&relative).ok()?;
        if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tga | ImageFormat::Bmp) { return None; }
        let sidecar = AssetMeta::sidecar_path(&relative);
        let source = self.deps.watch(&self.project, &self.mount, relative, reject_links)?;
        // Watch missing sidecars too. A newly imported slice must invalidate a cached failure.
        let meta = self.deps.watch(&self.project, &self.mount, sidecar, reject_links);
        let (guid, settings) = if let Some(path) = meta {
            let bytes = read_bounded(&path, MAX_META_BYTES, self.cancelled)?;
            let text = std::str::from_utf8(&bytes).ok()?.trim_start_matches('\u{feff}');
            if kind == ImageKind::Pack {
                (Some(pack_guid(text)?), SpriteImportSettings::default())
            } else {
                let meta: AssetMeta = ron::Options::default().with_recursion_limit(16).from_str(text).ok()?;
                if require_sprite && (meta.guid.is_zero() || meta.importer != me_asset::ImporterKind::Sprite
                    || meta.sprite.slices.len() > 256) { return None; }
                let settings = meta.sprite_settings().unwrap_or_default();
                (Some(meta.guid), settings)
            }
        } else {
            if require_sprite { return None; }
            // A rejected link or unreadable sidecar is not a missing sidecar.
            if kind == ImageKind::Pack && !matches!(fs::symlink_metadata(AssetMeta::sidecar_path(&source)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound) { return None; }
            (None, SpriteImportSettings::default())
        };
        let bytes = read_bounded(&source, MAX_IMAGE_BYTES.min(self.encoded_left), self.cancelled)?;
        self.encoded_left = self.encoded_left.checked_sub(bytes.len() as u64)?;
        if self.cancelled.is_some_and(|stop| stop()) { return None; }
        let reader = || ImageReader::with_format(Cursor::new(bytes.as_slice()), format);
        let (w, h) = reader().into_dimensions().ok()?;
        if w == 0 || h == 0 || w.max(h) > 2048 { return None; }
        if require_sprite { settings.validate([w, h]).ok()?; }
        self.pixels_left = self.pixels_left.checked_sub((w * h) as usize)?;
        let mut reader = reader();
        let mut caps = image::Limits::default();
        caps.max_image_width = Some(2048);
        caps.max_image_height = Some(2048);
        caps.max_alloc = Some(32 * 1024 * 1024);
        reader.limits(caps);
        if self.cancelled.is_some_and(|stop| stop()) { return None; }
        let pixels = Rc::new(reader.decode().ok()?.into_rgba8());
        Some(ImageSource { guid, settings, pixels })
    }
}
