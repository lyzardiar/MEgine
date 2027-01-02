//! `.meta` sidecar identity persistence (`AssetGuid`) and path <-> GUID database.

use crate::AssetError;
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

mod binary;
mod mesh;
mod texture;
pub use mesh::*;
pub use texture::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum ImporterKind {
    #[default]
    Raw,
    TextureColor,
    TextureNormal,
    GltfMesh,
    Material,
    Scene,
    Shader,
    Audio,
    Sprite,
    SpriteAtlas,
    Animation2DClip,
    AnimatorController,
    Tile,
    Script,
    RuleTile,
    SpriteRig2D,
    Prefab,
    Font,
    RuleTileVariant,
    SpriteSkeleton2D,
    SpriteParts2D,
    StringTable,
    RenderTexture,
    NavMesh3D,
    PhysicsMaterial2D,
    Timeline,
    BehaviorTree,
}

pub const ASSET_META_SCHEMA_VERSION: u32 = 2;

/// Shared by project validation, upgrades and installation of versioned asset sets.
pub fn expected_importer(path: &Path) -> Option<ImporterKind> {
    use ImporterKind::*;
    if crate::is_script_asset(path) { return Some(Script); }
    if crate::cooker::audio::AudioSourceKind::from_path(path).is_some() { return Some(Audio); }
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    [
        (&[".mscene.ron", ".mscene.bin", ".mscene"][..], Scene),
        (&[".prefab.ron"], Prefab),
        (&[".spriteatlas.ron"], SpriteAtlas),
        (&[".spriterig.ron"], SpriteRig2D),
        (&[".spriteskeleton.ron"], SpriteSkeleton2D),
        (&[".spriteparts.ron"], SpriteParts2D),
        (&[".anim2d.ron"], Animation2DClip),
        (&[".controller.ron"], AnimatorController),
        (&[".tile.ron"], Tile),
        (&[".ruletile.ron"], RuleTile),
        (&[".ruletilevariant.ron"], RuleTileVariant),
        (&[".loctable.ron"], StringTable),
        (&[".navmesh.bin"], NavMesh3D),
        (&[".pmat2d.ron"], PhysicsMaterial2D),
        (&[".mtimeline.ron"], Timeline),
        (&[".mbt.ron"], BehaviorTree),
        (&[".rendertexture.ron"], RenderTexture),
        (&[".mgraph.ron"], Shader),
        (&[".glb", ".gltf", ".obj", ".fbx"], GltfMesh),
        (&[".ttf", ".otf", ".ttc", ".otc"], Font),
        (&[".png", ".jpg", ".jpeg", ".webp", ".tga", ".hdr"], TextureColor),
    ].into_iter().find_map(|(suffixes, importer)| suffixes.iter().any(|suffix| name.ends_with(suffix)).then_some(importer))
}

pub fn compatible_importer(expected: ImporterKind, actual: ImporterKind) -> bool {
    expected == actual || expected == ImporterKind::TextureColor && matches!(actual, ImporterKind::TextureNormal | ImporterKind::Sprite)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioLoadType {
    #[default]
    DecompressOnLoad,
    CompressedInMemory,
    Streaming,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct AudioImportSettings {
    pub load_type: AudioLoadType,
    pub force_to_mono: bool,
    pub preload_audio_data: bool,
}

impl Default for AudioImportSettings {
    fn default() -> Self { Self { load_type: AudioLoadType::DecompressOnLoad, force_to_mono: false, preload_audio_data: true } }
}

impl AudioImportSettings {
    pub fn is_default(&self) -> bool { *self == Self::default() }

    pub fn for_source(total_frames: u64, sample_rate_hz: u32) -> Self {
        let load_type = if total_frames <= 1_048_576 / 8 || total_frames <= u64::from(sample_rate_hz) * 5 {
            AudioLoadType::DecompressOnLoad
        } else {
            AudioLoadType::Streaming
        };
        Self { load_type, ..Self::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteFilterMode {
    #[default]
    Linear,
    Nearest,
}

impl SpriteFilterMode {
    pub(crate) fn raw_image_default() -> Self { Self::Nearest }
    pub(crate) fn is_raw_image_default(&self) -> bool { *self == Self::raw_image_default() }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteMode {
    #[default]
    Single,
    Multiple,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct SpriteSlice {
    pub id: u32,
    pub name: String,
    pub rect_px: [u32; 4],
    #[serde(default)]
    pub pivot: Option<[f32; 2]>,
    #[serde(default)]
    pub border: Option<[f32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct SpriteRegion {
    pub rect_px: [u32; 4],
    pub pixels_per_unit: f32,
    pub pivot: [f32; 2],
    pub border: [f32; 4],
    pub filter_mode: SpriteFilterMode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct SpriteImportSettings {
    pub pixels_per_unit: f32,
    pub pivot: [f32; 2],
    pub border: [f32; 4],
    pub filter_mode: SpriteFilterMode,
    pub srgb: bool,
    pub mode: SpriteMode,
    pub next_slice_id: u32,
    pub slices: Vec<SpriteSlice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_map_guid: Option<AssetGuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub normal_map_path: String,
}

impl Default for SpriteImportSettings {
    fn default() -> Self {
        Self { pixels_per_unit: 100.0, pivot: [0.5; 2], border: [0.0; 4], filter_mode: SpriteFilterMode::Linear, srgb: true, mode: SpriteMode::Single, next_slice_id: 1, slices: Vec::new(), normal_map_guid: None, normal_map_path: String::new() }
    }
}

impl SpriteImportSettings {
    pub fn is_normal_unpaired(&self) -> bool {
        self.normal_map_guid.is_none() && self.normal_map_path.trim().is_empty()
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn add_slice(&mut self, name: String, rect_px: [u32; 4]) -> Result<u32, AssetError> {
        let id = self.next_slice_id;
        let name = name.trim();
        if name.is_empty() || self.slices.iter().any(|slice| slice.name.trim() == name) {
            return Err(AssetError::InvalidSprite(format!("slice name must be nonempty and unique: {name:?}")));
        }
        if id == 0 || self.slices.iter().any(|slice| slice.id >= id) {
            return Err(AssetError::InvalidSprite("invalid next_slice_id".into()));
        }
        self.next_slice_id = id.checked_add(1).ok_or_else(|| AssetError::InvalidSprite("slice ID space exhausted".into()))?;
        self.slices.push(SpriteSlice { id, name: name.into(), rect_px, pivot: None, border: Some([0.0; 4]) });
        Ok(id)
    }

    /// Validate the editable source and the entire stable sub-asset table.
    pub fn validate(&self, size: [u32; 2]) -> Result<(), AssetError> {
        if !self.pixels_per_unit.is_finite() || self.pixels_per_unit < 1.0 {
            return Err(AssetError::InvalidSprite(format!("Pixels Per Unit is {}; enter a finite value of at least 1 px/unit", self.pixels_per_unit)));
        }
        if !valid_pivot(self.pivot) {
            return Err(AssetError::InvalidSprite(format!("Source Pivot {:?} requires X and Y in 0–1", self.pivot)));
        }
        if !valid_border(self.border, size) {
            return Err(AssetError::InvalidSprite(format!("Source Border {:?} px requires nonnegative finite values and opposite edges within {} × {} px", self.border, size[0], size[1])));
        }
        self.validate_slices(size)
    }

    pub(crate) fn validate_slices(&self, size: [u32; 2]) -> Result<(), AssetError> {
        if self.mode == SpriteMode::Multiple && self.slices.is_empty() {
            return Err(AssetError::InvalidSprite("Multiple requires at least one slice".into()));
        }
        if self.next_slice_id == 0 {
            return Err(AssetError::InvalidSprite("next_slice_id must be nonzero".into()));
        }
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for slice in &self.slices {
            if slice.id == 0 || slice.id >= self.next_slice_id || !ids.insert(slice.id) {
                return Err(AssetError::InvalidSprite(format!("invalid or duplicate slice ID {} (next_slice_id {})", slice.id, self.next_slice_id)));
            }
            if slice.name.trim().is_empty() || !names.insert(slice.name.trim()) {
                return Err(AssetError::InvalidSprite(format!("Slice #{} Name {:?} is blank or already in use", slice.id, slice.name)));
            }
            self.slice_region(slice, size)?;
        }
        Ok(())
    }

    pub fn region(&self, size: [u32; 2], slice_id: u32) -> Result<SpriteRegion, AssetError> {
        if slice_id != 0 {
            let slice = self.slices.iter().find(|slice| slice.id == slice_id).ok_or_else(|| AssetError::InvalidSprite(format!("missing slice ID {slice_id}")))?;
            return self.slice_region(slice, size);
        }
        let border = if valid_border(self.border, size) { self.border } else {
            tracing::warn!(?size, border = ?self.border, "using zero Border for legacy Sprite");
            [0.0; 4]
        };
        Ok(self.whole_region(size, border))
    }

    /// Retain a legacy whole Sprite's Border until shared geometry can report its fallback.
    pub fn region_for_geometry(&self, size: [u32; 2], slice_id: u32) -> Result<SpriteRegion, AssetError> {
        if slice_id == 0 { Ok(self.whole_region(size, self.border)) } else { self.region(size, slice_id) }
    }

    fn whole_region(&self, [w, h]: [u32; 2], border: [f32; 4]) -> SpriteRegion {
        SpriteRegion { rect_px: [0, 0, w, h], pixels_per_unit: self.pixels_per_unit.max(1.0), pivot: self.pivot.map(|p| p.clamp(0.0, 1.0)), border, filter_mode: self.filter_mode }
    }

    fn slice_region(&self, slice: &SpriteSlice, size: [u32; 2]) -> Result<SpriteRegion, AssetError> {
        let [x, y, w, h] = slice.rect_px;
        let pivot = slice.pivot.unwrap_or(self.pivot);
        let border = slice.border.unwrap_or(self.border);
        if w == 0 || h == 0 || x.checked_add(w).is_none_or(|right| right > size[0]) || y.checked_add(h).is_none_or(|bottom| bottom > size[1]) {
            return Err(AssetError::InvalidSprite(format!("slice {} rect {:?} is outside source {:?}", slice.id, slice.rect_px, size)));
        }
        if !valid_pivot(pivot) {
            return Err(AssetError::InvalidSprite(format!("Slice #{} Pivot {pivot:?} requires X and Y in 0–1", slice.id)));
        }
        if !valid_border(border, [w, h]) {
            return Err(AssetError::InvalidSprite(format!("Slice #{} Border {border:?} px requires nonnegative finite values and opposite edges within {w} × {h} px", slice.id)));
        }
        if !self.pixels_per_unit.is_finite() || self.pixels_per_unit < 1.0 {
            return Err(AssetError::InvalidSprite(format!("Slice #{} requires a finite value of at least 1 px/unit", slice.id)));
        }
        Ok(SpriteRegion { rect_px: slice.rect_px, pixels_per_unit: self.pixels_per_unit, pivot, border, filter_mode: self.filter_mode })
    }
}

fn valid_pivot(pivot: [f32; 2]) -> bool { pivot.into_iter().all(|p| (0.0..=1.0).contains(&p)) }

fn valid_border(border: [f32; 4], [w, h]: [u32; 2]) -> bool {
    border.into_iter().all(|p| p.is_finite() && p >= 0.0) && border[0] + border[2] <= w as f32 && border[1] + border[3] <= h as f32
}

#[derive(Clone, Debug, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct AssetMeta {
    pub schema_version: u32,
    pub guid: AssetGuid,
    pub importer: ImporterKind,
    #[serde(default)]
    pub texture: TextureImportSettings,
    #[serde(default, skip_serializing_if = "SpriteImportSettings::is_default")]
    pub sprite: SpriteImportSettings,
    #[serde(default, skip_serializing_if = "AudioImportSettings::is_default")]
    pub audio: AudioImportSettings,
    #[serde(default, skip_serializing_if = "crate::FontImportSettings::is_default")]
    pub font: crate::FontImportSettings,
    /// Design viewport for a standalone UI Prefab. Runtime instances always
    /// use their actual parent. Legacy sidecars omit the hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab_canvas: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<MeshImportSettings>,
}

impl AssetMeta {
    pub fn for_path(rel_path: &str, importer: ImporterKind) -> Self {
        Self {
            schema_version: ASSET_META_SCHEMA_VERSION,
            guid: AssetGuid::from_hash(rel_path.as_bytes()),
            importer,
            texture: TextureImportSettings::for_importer(importer),
            sprite: SpriteImportSettings::default(),
            audio: AudioImportSettings::default(),
            font: crate::FontImportSettings::default(),
            prefab_canvas: None,
            mesh: None,
        }
    }

    pub fn prefab_reference_resolution(&self) -> Option<[f32; 2]> {
        let size = self.prefab_canvas?;
        (self.importer == ImporterKind::Prefab && size.iter().all(|side| (1..=16384).contains(side)))
            .then(|| size.map(|v| v as f32))
    }

    pub fn sprite_settings(&self) -> Option<SpriteImportSettings> {
        (self.importer == ImporterKind::Sprite).then(|| self.sprite.clone())
    }

    pub fn sidecar_path(asset_path: &Path) -> PathBuf {
        let mut os = asset_path.as_os_str().to_os_string();
        os.push(".meta");
        PathBuf::from(os)
    }

    /// Encode this sidecar as `MEBIN01` `rkyv` bytes for zero-RON runtime loading.
    pub fn encode_bin(&self) -> Result<Vec<u8>, AssetError> {
        binary::encode(self)
    }

    /// Decode `MEBIN01` binary or (when `ron-format` is enabled) RON sidecar bytes.
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, AssetError> {
        if let Some(payload) = bytes.strip_prefix(me_base::MEBIN_MAGIC) {
            return binary::decode(payload);
        }
        #[cfg(feature = "ron-format")]
        {
            let text = std::str::from_utf8(bytes)
                .map_err(|err| AssetError::InvalidMeta(err.to_string()))?;
            return Ok(Self::parse_ron(text.trim_start_matches('\u{feff}'))?);
        }
        #[cfg(not(feature = "ron-format"))]
        {
            Err(AssetError::InvalidMeta("RON format support is disabled; expected MEBIN01 binary metadata".into()))
        }
    }

    #[cfg(feature = "ron-format")]
    fn parse_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        #[derive(Deserialize)]
        #[serde(rename = "AssetMeta")]
        struct RawAssetMeta {
            schema_version: u32,
            guid: AssetGuid,
            importer: ImporterKind,
            #[serde(default, deserialize_with = "read_explicit_texture")]
            texture: Option<TextureImportSettings>,
            #[serde(default)]
            sprite: SpriteImportSettings,
            #[serde(default)]
            audio: AudioImportSettings,
            #[serde(default)]
            font: crate::FontImportSettings,
            #[serde(default)]
            prefab_canvas: Option<[u32; 2]>,
            #[serde(default)]
            mesh: Option<MeshImportSettings>,
        }

        fn read_explicit_texture<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<TextureImportSettings>, D::Error> {
            TextureImportSettings::deserialize(input).map(Some)
        }

        let raw: RawAssetMeta = ron::from_str(text)?;
        let texture = raw.texture.unwrap_or_else(|| TextureImportSettings::for_importer(raw.importer));
        Ok(Self {
            schema_version: raw.schema_version,
            guid: raw.guid,
            importer: raw.importer,
            texture,
            sprite: raw.sprite,
            audio: raw.audio,
            font: raw.font,
            prefab_canvas: raw.prefab_canvas,
            mesh: raw.mesh,
        })
    }

    /// Publish a new asset and its metadata without replacing either existing file.
    #[cfg(feature = "ron-format")]
    pub fn create_asset(asset_path: &Path, rel_path: &str, importer: ImporterKind, bytes: &[u8]) -> Result<Self, AssetError> {
        let mut meta = Self::for_path(rel_path, importer);
        meta.guid = AssetGuid::from_hash(crate::file::unique_name().as_bytes());
        let text = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default())?;
        crate::file::publish_pair(asset_path, bytes, &Self::sidecar_path(asset_path), text.as_bytes())?;
        Ok(meta)
    }

    #[cfg(feature = "ron-format")]
    pub fn load_or_create(asset_path: &Path, rel_path: &str, importer: ImporterKind) -> Result<Self, AssetError> {
        if importer == ImporterKind::Font { return Ok(crate::font::import_path(asset_path, rel_path, None)?.0); }
        let sidecar = Self::sidecar_path(asset_path);
        if sidecar.is_file() {
            return Self::read(asset_path, rel_path, importer);
        }
        let created = Self::for_path(rel_path, importer);
        created.write(asset_path)?;
        Ok(created)
    }

    /// Read an existing v2 RON or `MEBIN01` sidecar.
    pub fn read(asset_path: &Path, _rel_path: &str, importer: ImporterKind) -> Result<Self, AssetError> {
        if importer == ImporterKind::Font { return Ok(crate::font::read_sidecar(asset_path, _rel_path)?); }
        let bytes = std::fs::read(Self::sidecar_path(asset_path))?;
        Self::parse_bytes(&bytes)
    }

    #[cfg(feature = "ron-format")]
    pub fn write(&self, asset_path: &Path) -> Result<(), AssetError> {
        let content = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())?;
        crate::file::atomic_write(&Self::sidecar_path(asset_path), content.as_bytes())
    }
}

/// Bidirectional registry of `AssetGuid <-> virtual path` + import settings.
#[derive(Default)]
pub struct AssetDatabase {
    guid_to_path: HashMap<AssetGuid, String>,
    path_to_meta: HashMap<String, AssetMeta>,
}

fn normalize_rel_path(rel_path: &str) -> std::borrow::Cow<'_, str> {
    if rel_path.contains('\\') {
        std::borrow::Cow::Owned(rel_path.replace('\\', "/"))
    } else {
        std::borrow::Cow::Borrowed(rel_path)
    }
}

impl AssetDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, rel_path: impl Into<String>, meta: AssetMeta) {
        let rel = rel_path.into().replace('\\', "/");
        if let Some(old_meta) = self.path_to_meta.remove(&rel)
            && old_meta.guid != meta.guid
            && self.guid_to_path.get(&old_meta.guid).map(String::as_str) == Some(rel.as_str())
        {
            self.guid_to_path.remove(&old_meta.guid);
        }
        if let Some(old_path) = self.guid_to_path.insert(meta.guid, rel.clone())
            && old_path != rel
        {
            self.path_to_meta.remove(&old_path);
        }
        self.path_to_meta.insert(rel, meta);
    }

    pub fn path_of(&self, guid: AssetGuid) -> Option<&str> {
        self.guid_to_path.get(&guid).map(String::as_str)
    }

    pub fn meta_of(&self, rel_path: &str) -> Option<&AssetMeta> {
        let key = normalize_rel_path(rel_path);
        self.path_to_meta.get(key.as_ref())
    }

    pub fn guid_of(&self, rel_path: &str) -> Option<AssetGuid> {
        self.meta_of(rel_path).map(|m| m.guid)
    }

    pub fn len(&self) -> usize {
        self.path_to_meta.len()
    }

    pub fn is_empty(&self) -> bool {
        self.path_to_meta.is_empty()
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    #[test]
    fn material_publication_never_overwrites_an_asset_or_an_orphan_sidecar() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(format!("material-{}", crate::file::unique_name()));
        std::fs::create_dir_all(&dir).unwrap();
        let asset = dir.join("Example.mat.ron");
        let sidecar = AssetMeta::sidecar_path(&asset);
        let save = || AssetMeta::create_asset(&asset, "Example.mat.ron", ImporterKind::Material, b"new");
        std::fs::write(&asset, b"old").unwrap();
        assert!(save().is_err());
        assert_eq!(std::fs::read(&asset).unwrap(), b"old");
        assert!(!sidecar.exists());
        std::fs::remove_file(&asset).unwrap();
        std::fs::write(&sidecar, b"reserved").unwrap();
        assert!(save().is_err());
        assert_eq!(std::fs::read(&sidecar).unwrap(), b"reserved");
        assert!(!asset.exists());
        std::fs::remove_file(&sidecar).unwrap();
        let created = save().unwrap();
        assert!(!created.guid.is_zero());
        assert_eq!(AssetMeta::read(&asset, "", ImporterKind::Raw).unwrap().guid, created.guid);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn animation_sidecars_roundtrip_guid_and_importer() {
        for (path, importer) in [("assets/Loop.anim2d.ron", ImporterKind::Animation2DClip), ("assets/States.controller.ron", ImporterKind::AnimatorController)] {
            let meta = AssetMeta::for_path(path, importer);
            let saved = ron::to_string(&meta).unwrap();
            let loaded: AssetMeta = ron::from_str(&saved).unwrap();
            assert_eq!(loaded.guid, meta.guid);
            assert!(!loaded.guid.is_zero());
            assert_eq!(loaded.importer, importer);
        }
    }

    #[test]
    fn legacy_color_texture_keeps_guid_and_settings_without_max_size() {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-pixel-snap");
        let index = crate::color_texture::ColorTextureIndex::scan(&project).unwrap();
        let path = "assets/textures/Green.png";
        let source = index.resolve(None, path).unwrap();
        let guid = "cc6794fc-b6a0-5dc2-b840-f138006489c6".parse().unwrap();
        assert_eq!(index.resolve(Some(guid), path).unwrap().relative, path);
        assert_eq!(source.meta.guid, guid);
        assert_eq!(source.meta.texture, TextureImportSettings { generate_mips: false, ..Default::default() });
        let explicit: TextureImportSettings = ron::from_str("(srgb:false,normal_map:true,generate_mips:false,max_size:512)").unwrap();
        assert_eq!(explicit.max_size, 512);
        assert!(ron::from_str::<TextureImportSettings>("(srgb:true,generate_mips:false)").is_err());
    }

    #[test]
    fn rejects_legacy_v1_meta_text() {
        let sample = "schema: 1\nguid: 550e8400-e29b-41d4-a716-446655440000\nimporter: texture\n";
        assert!(AssetMeta::parse_bytes(sample.as_bytes()).is_err());
    }

    #[test]
    fn expected_importer_maps_timeline_and_extended_models() {
        assert_eq!(expected_importer(Path::new("assets/Cutscene.mtimeline.ron")), Some(ImporterKind::Timeline));
        assert_eq!(expected_importer(Path::new("assets/Legacy.timeline.ron")), None);
        assert_eq!(expected_importer(Path::new("assets/Guard.mbt.ron")), Some(ImporterKind::BehaviorTree));
        assert_eq!(expected_importer(Path::new("assets/Legacy.bt.ron")), None);
        for model in ["a.glb", "b.GLTF", "c.obj", "d.FBX"] {
            assert_eq!(expected_importer(Path::new(model)), Some(ImporterKind::GltfMesh), "{model}");
        }
    }

    #[test]
    fn asset_database_normalizes_backslashes_and_cleans_stale_inverse_mappings() {
        let mut db = AssetDatabase::new();
        let meta_a = AssetMeta::for_path("assets/tex/a.png", ImporterKind::TextureColor);
        let meta_b = AssetMeta::for_path("assets/tex/b.png", ImporterKind::TextureColor);
        let guid_a = meta_a.guid;
        let guid_b = meta_b.guid;

        db.register(r"assets\tex\a.png", meta_a.clone());
        assert_eq!(db.guid_of("assets/tex/a.png"), Some(guid_a));
        assert_eq!(db.guid_of(r"assets\tex\a.png"), Some(guid_a));
        assert_eq!(db.meta_of(r"assets\tex\a.png").unwrap().guid, guid_a);
        assert_eq!(db.path_of(guid_a), Some("assets/tex/a.png"));

        // Re-registering an existing GUID under a new path removes the old path mapping.
        db.register(r"assets\tex\moved.png", meta_a.clone());
        assert_eq!(db.len(), 1);
        assert_eq!(db.path_of(guid_a), Some("assets/tex/moved.png"));
        assert!(db.meta_of("assets/tex/a.png").is_none());
        assert_eq!(db.guid_of(r"assets\tex\moved.png"), Some(guid_a));

        // Re-registering an existing path with a new GUID removes the old GUID mapping.
        db.register("assets/tex/moved.png", meta_b.clone());
        assert_eq!(db.len(), 1);
        assert_eq!(db.guid_of("assets/tex/moved.png"), Some(guid_b));
        assert_eq!(db.path_of(guid_b), Some("assets/tex/moved.png"));
        assert!(db.path_of(guid_a).is_none());

        // Cross collision between two distinct entries keeps both maps strictly bijective.
        db.register("assets/tex/other.png", meta_a);
        assert_eq!(db.len(), 2);
        db.register("assets/tex/moved.png", AssetMeta { guid: guid_a, ..meta_b });
        assert_eq!(db.len(), 1);
        assert_eq!(db.path_of(guid_a), Some("assets/tex/moved.png"));
        assert!(db.path_of(guid_b).is_none());
        assert!(db.meta_of("assets/tex/other.png").is_none());
    }
}
