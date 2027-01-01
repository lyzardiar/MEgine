//! Versioned binary scene reader and writer for the current schema.

use super::{
    ArchivedSceneAsset, SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, SceneLoadDiagnostics,
    normalize_current_scene_with_diagnostics, scene_for_save,
};
use std::path::Path;

pub mod preview;
#[cfg(test)]
mod mesh_textures_tests;
#[cfg(all(test, feature = "ron-format"))]
mod render_target_layers_3d_tests;
pub use preview::{BinaryPreviewNode, read_binary_scene_preview};

pub const SCENE_BIN_MAGIC: &[u8; 8] = b"MSCEN114";

pub fn save_scene_bin(path: &Path, scene: &SceneAsset) -> Result<(), SceneFormatError> {
    let output = encode_scene_bin(scene)?;
    if let Some(p) = path.parent() { std::fs::create_dir_all(p)?; }
    std::fs::write(path, output)?;
    Ok(())
}

pub fn encode_scene_bin(scene: &SceneAsset) -> Result<Vec<u8>, SceneFormatError> {
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(scene_for_save(scene)?.as_ref())
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    let mut output = Vec::with_capacity(SCENE_BIN_MAGIC.len() + bytes.len());
    output.extend_from_slice(SCENE_BIN_MAGIC);
    output.extend_from_slice(&bytes);
    Ok(output)
}

pub fn backfill_scene_bin(path: &Path, scene: SceneAsset) -> SceneAsset {
    crate::render_texture_binding::backfill_for_load(path, scene)
}

pub fn load_scene_bin(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    load_scene_bin_with_diagnostics(path).map(|(scene, _)| scene)
}

pub fn load_scene_bin_with_diagnostics(
    path: &Path,
) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    load_scene_bin_bytes_with_diagnostics(path, &std::fs::read(path)?)
}

pub fn load_scene_bin_bytes_with_diagnostics(
    path: &Path,
    bytes: &[u8],
) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_bin_with_diagnostics(bytes, &mut diagnostics)?;
    Ok((backfill_scene_bin(path, scene), diagnostics))
}

/// Decode an in-memory scene archive without resolving its project dependencies.
pub fn decode_scene_bin(bytes: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_bin_with_diagnostics(bytes, &mut SceneLoadDiagnostics::default())
}

pub fn decode_scene_bin_with_diagnostics(
    bytes: &[u8],
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<SceneAsset, SceneFormatError> {
    let Some(raw_payload) = bytes.strip_prefix(SCENE_BIN_MAGIC) else {
        if let Some(rest) = bytes.strip_prefix(b"MSCENE")
            && rest.len() >= 2
            && rest[0].is_ascii_digit()
            && rest[1].is_ascii_digit()
        {
            let ver = u32::from((rest[0] - b'0') * 10 + (rest[1] - b'0'));
            if ver < SCENE_SCHEMA_VERSION {
                return Err(SceneFormatError::UnsupportedVersion(ver));
            }
        } else if let Some(rest) = bytes.strip_prefix(b"MSCEN")
            && rest.len() >= 3
            && rest[..3].iter().all(u8::is_ascii_digit)
        {
            let ver = u32::from(rest[0] - b'0') * 100 + u32::from(rest[1] - b'0') * 10 + u32::from(rest[2] - b'0');
            if ver < SCENE_SCHEMA_VERSION {
                return Err(SceneFormatError::UnsupportedVersion(ver));
            }
        }
        return Err(SceneFormatError::Binary("unknown MSCENE archive header".into()));
    };
    // Check 16-byte alignment AFTER stripping the 8-byte magic header so aligned
    // buffers aren't misclassified and unaligned payloads are copied cleanly.
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let payload = if raw_payload.as_ptr().align_offset(16) == 0 {
        raw_payload
    } else {
        aligned.extend_from_slice(raw_payload);
        aligned.as_slice()
    };
    let archived = rkyv::access::<ArchivedSceneAsset, rkyv::rancor::Error>(payload)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if !preview::entity_array_reaches_root(archived.entities.as_slice(), archived) {
        return Err(SceneFormatError::Binary("unexpected scene entity layout".into()));
    }
    let scene = rkyv::deserialize::<SceneAsset, rkyv::rancor::Error>(archived)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != SCENE_SCHEMA_VERSION {
        return Err(SceneFormatError::UnsupportedVersion(scene.schema_version));
    }
    normalize_current_scene_with_diagnostics(scene, diagnostics)
}

#[cfg(test)]
#[test]
fn binary_decoder_rejects_legacy_versions() {
    assert_eq!(format!("MSCEN{SCENE_SCHEMA_VERSION}").as_bytes(), SCENE_BIN_MAGIC);
    for (bytes, expected) in [
        (b"MSCENE03".as_slice(), 3),
        (b"MSCENE25".as_slice(), 25),
        (b"MSCENE69".as_slice(), 69),
        (b"MSCENE95".as_slice(), 95),
        (b"MSCENE96".as_slice(), 96),
        (b"MSCENE97".as_slice(), 97),
        (b"MSCENE98".as_slice(), 98),
        (b"MSCENE99".as_slice(), 99),
        (b"MSCEN100".as_slice(), 100),
        (b"MSCEN101".as_slice(), 101),
        (b"MSCEN102".as_slice(), 102),
        (b"MSCEN103".as_slice(), 103),
        (b"MSCEN104".as_slice(), 104),
        (b"MSCEN105".as_slice(), 105),
        (b"MSCEN106".as_slice(), 106),
        (b"MSCEN107".as_slice(), 107),
        (b"MSCEN108".as_slice(), 108),
        (b"MSCEN109".as_slice(), 109),
        (b"MSCEN110".as_slice(), 110),
        (b"MSCEN111".as_slice(), 111),
        (b"MSCEN112".as_slice(), 112),
        (b"MSCEN113".as_slice(), 113),
    ] {
        assert!(matches!(
            decode_scene_bin(bytes),
            Err(SceneFormatError::UnsupportedVersion(v)) if v == expected
        ));
    }
    assert!(matches!(decode_scene_bin(SCENE_BIN_MAGIC), Err(SceneFormatError::Binary(_))));
    assert!(matches!(decode_scene_bin(b"MSCENEXX"), Err(SceneFormatError::Binary(_))));
    assert!(matches!(decode_scene_bin(b"NOTSCENE"), Err(SceneFormatError::Binary(_))));
}
