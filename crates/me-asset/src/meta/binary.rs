//! Keep the original, filter-only, and desktop-format layouts for sidecars without sampler overrides.
use super::{AssetError, AssetGuid, AssetMeta, AudioImportSettings, DesktopTextureFormat, ImporterKind, SpriteFilterMode, SpriteImportSettings, TextureImportSettings};

const RAW_IMAGE_FILTER_ARCHIVE: &[u8] = b"\xffAssetMetaFilter\x01";
const DESKTOP_ARCHIVE: &[u8] = b"\xffAssetMetaTexture\x02";
const SAMPLER_ARCHIVE: &[u8] = b"\xffAssetMetaTexture\x03";
const FONT_SDF_ARCHIVE: &[u8] = b"\xffAssetMetaFont\x04";
const MESH_ARCHIVE: &[u8] = b"\xffAssetMetaMesh\x05";

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct LegacyFont {
    face_index: u32,
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct LegacyTexture {
    srgb: bool,
    normal_map: bool,
    generate_mips: bool,
    max_size: u32,
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct FilteredTexture {
    srgb: bool,
    normal_map: bool,
    generate_mips: bool,
    max_size: u32,
    raw_image_filter: SpriteFilterMode,
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct DesktopTexture {
    srgb: bool,
    normal_map: bool,
    generate_mips: bool,
    max_size: u32,
    raw_image_filter: SpriteFilterMode,
    desktop_format: DesktopTextureFormat,
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct MetaRecord<T> {
    schema_version: u32,
    guid: AssetGuid,
    importer: ImporterKind,
    texture: T,
    sprite: SpriteImportSettings,
    audio: AudioImportSettings,
    font: LegacyFont,
    prefab_canvas: Option<[u32; 2]>,
}

#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
struct FontSdfRecord {
    schema_version: u32,
    guid: AssetGuid,
    importer: ImporterKind,
    texture: TextureImportSettings,
    sprite: SpriteImportSettings,
    audio: AudioImportSettings,
    font: crate::FontImportSettings,
    prefab_canvas: Option<[u32; 2]>,
}

impl FontSdfRecord {
    fn new(meta: &AssetMeta) -> Self {
        Self {
            schema_version: meta.schema_version,
            guid: meta.guid,
            importer: meta.importer,
            texture: meta.texture,
            sprite: meta.sprite.clone(),
            audio: meta.audio,
            font: meta.font,
            prefab_canvas: meta.prefab_canvas,
        }
    }

    fn into_meta(self) -> AssetMeta {
        AssetMeta {
            schema_version: self.schema_version,
            guid: self.guid,
            importer: self.importer,
            texture: self.texture,
            sprite: self.sprite,
            audio: self.audio,
            font: self.font,
            prefab_canvas: self.prefab_canvas,
            mesh: None,
        }
    }
}

impl<T> MetaRecord<T> {
    fn new(meta: &AssetMeta, texture: T) -> Self {
        Self { schema_version: meta.schema_version, guid: meta.guid, importer: meta.importer, texture, sprite: meta.sprite.clone(),
            audio: meta.audio, font: LegacyFont { face_index: meta.font.face_index }, prefab_canvas: meta.prefab_canvas }
    }

    fn into_meta(self, texture: impl FnOnce(T) -> TextureImportSettings) -> AssetMeta {
        AssetMeta { schema_version: self.schema_version, guid: self.guid, importer: self.importer, texture: texture(self.texture),
            sprite: self.sprite, audio: self.audio, font: crate::FontImportSettings { face_index: self.font.face_index, ..Default::default() },
            prefab_canvas: self.prefab_canvas, mesh: None }
    }
}

pub(super) fn encode(meta: &AssetMeta) -> Result<Vec<u8>, AssetError> {
    let TextureImportSettings { srgb, normal_map, generate_mips, max_size, raw_image_filter, desktop_format, wrap_u, wrap_v, anisotropy } = meta.texture;
    let (marker, payload) = if meta.mesh.is_some() {
        (MESH_ARCHIVE, rkyv::to_bytes::<rkyv::rancor::Error>(meta))
    } else if meta.font.has_sdf_overrides() {
        (FONT_SDF_ARCHIVE, rkyv::to_bytes::<rkyv::rancor::Error>(&FontSdfRecord::new(meta)))
    } else if !wrap_u.is_repeat() || !wrap_v.is_repeat() || anisotropy != 0 {
        (SAMPLER_ARCHIVE, rkyv::to_bytes::<rkyv::rancor::Error>(&MetaRecord::new(meta, meta.texture)))
    } else if !desktop_format.is_auto() {
        let texture = DesktopTexture { srgb, normal_map, generate_mips, max_size, raw_image_filter, desktop_format };
        (DESKTOP_ARCHIVE, rkyv::to_bytes::<rkyv::rancor::Error>(&MetaRecord::new(meta, texture)))
    } else if !raw_image_filter.is_raw_image_default() {
        let texture = FilteredTexture { srgb, normal_map, generate_mips, max_size, raw_image_filter };
        (RAW_IMAGE_FILTER_ARCHIVE, rkyv::to_bytes::<rkyv::rancor::Error>(&MetaRecord::new(meta, texture)))
    } else {
        let texture = LegacyTexture { srgb, normal_map, generate_mips, max_size };
        (&[][..], rkyv::to_bytes::<rkyv::rancor::Error>(&MetaRecord::new(meta, texture)))
    };
    let payload = payload.map_err(invalid)?;
    let mut out = Vec::with_capacity(me_base::MEBIN_MAGIC.len() + marker.len() + payload.len());
    out.extend_from_slice(me_base::MEBIN_MAGIC);
    out.extend_from_slice(marker);
    out.extend_from_slice(&payload);
    Ok(out)
}

pub(super) fn decode(payload: &[u8]) -> Result<AssetMeta, AssetError> {
    let has_mesh = payload.starts_with(MESH_ARCHIVE);
    let font_sdf = payload.starts_with(FONT_SDF_ARCHIVE);
    let current = payload.starts_with(SAMPLER_ARCHIVE);
    let desktop = payload.starts_with(DESKTOP_ARCHIVE);
    let filtered = payload.starts_with(RAW_IMAGE_FILTER_ARCHIVE);
    let payload = payload.strip_prefix(MESH_ARCHIVE)
        .or_else(|| payload.strip_prefix(FONT_SDF_ARCHIVE))
        .or_else(|| payload.strip_prefix(SAMPLER_ARCHIVE))
        .or_else(|| payload.strip_prefix(DESKTOP_ARCHIVE))
        .or_else(|| payload.strip_prefix(RAW_IMAGE_FILTER_ARCHIVE))
        .unwrap_or(payload);
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let payload = if payload.as_ptr().align_offset(16) == 0 { payload } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    if has_mesh { return rkyv::from_bytes::<AssetMeta, rkyv::rancor::Error>(payload).map_err(invalid); }
    if font_sdf { return rkyv::from_bytes::<FontSdfRecord, rkyv::rancor::Error>(payload).map(FontSdfRecord::into_meta).map_err(invalid); }
    if current {
        let meta = rkyv::from_bytes::<MetaRecord<TextureImportSettings>, rkyv::rancor::Error>(payload).map_err(invalid)?;
        return Ok(meta.into_meta(|t| t));
    }
    if desktop {
        let meta = rkyv::from_bytes::<MetaRecord<DesktopTexture>, rkyv::rancor::Error>(payload).map_err(invalid)?;
        return Ok(meta.into_meta(|t| TextureImportSettings { srgb: t.srgb, normal_map: t.normal_map, generate_mips: t.generate_mips,
            max_size: t.max_size, raw_image_filter: t.raw_image_filter, desktop_format: t.desktop_format, ..Default::default() }));
    }
    if filtered {
        let meta = rkyv::from_bytes::<MetaRecord<FilteredTexture>, rkyv::rancor::Error>(payload).map_err(invalid)?;
        return Ok(meta.into_meta(|t| TextureImportSettings { srgb: t.srgb, normal_map: t.normal_map, generate_mips: t.generate_mips,
            max_size: t.max_size, raw_image_filter: t.raw_image_filter, ..Default::default() }));
    }
    let meta = rkyv::from_bytes::<MetaRecord<LegacyTexture>, rkyv::rancor::Error>(payload).map_err(invalid)?;
    Ok(meta.into_meta(|t| TextureImportSettings { srgb: t.srgb, normal_map: t.normal_map, generate_mips: t.generate_mips,
        max_size: t.max_size, ..Default::default() }))
}

fn invalid(error: rkyv::rancor::Error) -> AssetError { AssetError::InvalidMeta(error.to_string()) }
