//! Single current `MEBIN01` `rkyv` layout for `AssetMeta` sidecars.
use super::{AssetError, AssetMeta};

pub(super) fn encode(meta: &AssetMeta) -> Result<Vec<u8>, AssetError> {
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(meta).map_err(invalid)?;
    let mut out = Vec::with_capacity(me_base::MEBIN_MAGIC.len() + payload.len());
    out.extend_from_slice(me_base::MEBIN_MAGIC);
    out.extend_from_slice(&payload);
    Ok(out)
}

pub(super) fn decode(payload: &[u8]) -> Result<AssetMeta, AssetError> {
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let payload = if payload.as_ptr().align_offset(16) == 0 {
        payload
    } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    rkyv::from_bytes::<AssetMeta, rkyv::rancor::Error>(payload).map_err(invalid)
}

fn invalid(error: rkyv::rancor::Error) -> AssetError {
    AssetError::InvalidMeta(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::TextureWrapMode;
    use crate::{DesktopTextureFormat, FontImportSettings, ImporterKind, MeshCompression, MeshImportSettings, SpriteFilterMode};

    #[test]
    fn encodes_and_decodes_current_asset_meta_roundtrip() {
        let mut meta = AssetMeta::for_path("assets/models/hero.glb", ImporterKind::GltfMesh);
        meta.texture.raw_image_filter = SpriteFilterMode::Linear;
        meta.texture.desktop_format = DesktopTextureFormat::Rgba8;
        meta.texture.wrap_u = TextureWrapMode::Clamp;
        meta.texture.wrap_v = TextureWrapMode::Mirror;
        meta.texture.anisotropy = 8;
        meta.font = FontImportSettings { face_index: 1, sdf_enabled: true, sdf_glyph_size: 64, sdf_spread: 12 };
        meta.prefab_canvas = Some([1920, 1080]);
        meta.mesh = Some(MeshImportSettings { compression: MeshCompression::High, ..Default::default() });

        let encoded = encode(&meta).unwrap();
        assert!(encoded.starts_with(me_base::MEBIN_MAGIC));
        assert!(!encoded[me_base::MEBIN_MAGIC.len()..].starts_with(b"\xffAssetMeta"));

        // Verify both aligned and intentionally unaligned payload decoding.
        let payload = &encoded[me_base::MEBIN_MAGIC.len()..];
        let mut unaligned = vec![0u8; payload.len() + 1];
        unaligned[1..].copy_from_slice(payload);
        for slice in [payload, &unaligned[1..]] {
            let decoded = decode(slice).unwrap();
            assert_eq!(decoded.schema_version, meta.schema_version);
            assert_eq!(decoded.guid, meta.guid);
            assert_eq!(decoded.importer, meta.importer);
            assert_eq!(decoded.texture, meta.texture);
            assert_eq!(decoded.font, meta.font);
            assert_eq!(decoded.prefab_canvas, meta.prefab_canvas);
            assert_eq!(decoded.mesh, meta.mesh);
        }
    }

    #[test]
    fn rejects_corrupt_bytes_and_legacy_markers() {
        assert!(decode(&[]).is_err());
        assert!(decode(b"not-valid-rkyv-bytes").is_err());
        let meta = AssetMeta::for_path("assets/ui/icon.png", ImporterKind::TextureColor);
        let encoded = encode(&meta).unwrap();
        let payload = &encoded[me_base::MEBIN_MAGIC.len()..];
        assert!(decode(&payload[..payload.len() - 1]).is_err());
        let mut corrupted = payload.to_vec();
        for b in &mut corrupted {
            *b ^= 0xff;
        }
        assert!(decode(&corrupted).is_err());

        for marker in [
            &b"\xffAssetMetaFilter\x01"[..],
            b"\xffAssetMetaTexture\x02",
            b"\xffAssetMetaTexture\x03",
            b"\xffAssetMetaFont\x04",
            b"\xffAssetMetaMesh\x05",
        ] {
            let mut legacy = Vec::from(marker);
            legacy.extend_from_slice(&encoded[me_base::MEBIN_MAGIC.len()..]);
            assert!(decode(&legacy).is_err());
        }
    }
}
