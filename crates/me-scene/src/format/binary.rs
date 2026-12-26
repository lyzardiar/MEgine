//! Versioned binary scene reader and writer.

use super::{ArchivedSceneAsset, SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, SceneLoadDiagnostics, legacy, scene_for_save, upgrade_scene_with_diagnostics};
use std::path::Path;

pub(in crate::format) mod preview;
#[cfg(test)]
mod mesh_textures_tests;
pub use preview::{BinaryPreviewNode, read_binary_scene_preview};

pub(crate) const SCENE_BIN_MAGIC: &[u8; 8] = b"MSCENE96";
const SCENE_BIN_MAGIC_V95: &[u8; 8] = b"MSCENE95";
const SCENE_BIN_MAGIC_V94: &[u8; 8] = b"MSCENE94";
const SCENE_BIN_MAGIC_V93: &[u8; 8] = b"MSCENE93";
const SCENE_BIN_MAGIC_V92: &[u8; 8] = b"MSCENE92";
const SCENE_BIN_MAGIC_V91: &[u8; 8] = b"MSCENE91";
const SCENE_BIN_MAGIC_V90: &[u8; 8] = b"MSCENE90";
const SCENE_BIN_MAGIC_V89: &[u8; 8] = b"MSCENE89";
const SCENE_BIN_MAGIC_V88: &[u8; 8] = b"MSCENE88";
const SCENE_BIN_MAGIC_V87: &[u8; 8] = b"MSCENE87";
const SCENE_BIN_MAGIC_V86: &[u8; 8] = b"MSCENE86";
const SCENE_BIN_MAGIC_V85: &[u8; 8] = b"MSCENE85";
const SCENE_BIN_MAGIC_V84: &[u8; 8] = b"MSCENE84";
const SCENE_BIN_MAGIC_V83: &[u8; 8] = b"MSCENE83";
const SCENE_BIN_MAGIC_V82: &[u8; 8] = b"MSCENE82";
const SCENE_BIN_MAGIC_V81: &[u8; 8] = b"MSCENE81";
const SCENE_BIN_MAGIC_V80: &[u8; 8] = b"MSCENE80";
const SCENE_BIN_MAGIC_V79: &[u8; 8] = b"MSCENE79";
const SCENE_BIN_MAGIC_V78: &[u8; 8] = b"MSCENE78";
const SCENE_BIN_MAGIC_V77: &[u8; 8] = b"MSCENE77";
const SCENE_BIN_MAGIC_V76: &[u8; 8] = b"MSCENE76";
const SCENE_BIN_MAGIC_V75: &[u8; 8] = b"MSCENE75";
const SCENE_BIN_MAGIC_V74: &[u8; 8] = b"MSCENE74";
const SCENE_BIN_MAGIC_V73: &[u8; 8] = b"MSCENE73";
const SCENE_BIN_MAGIC_V72: &[u8; 8] = b"MSCENE72";
const SCENE_BIN_MAGIC_V71: &[u8; 8] = b"MSCENE71";
const SCENE_BIN_MAGIC_V70: &[u8; 8] = b"MSCENE70";
const SCENE_BIN_MAGIC_V69: &[u8; 8] = b"MSCENE69";
const SCENE_BIN_MAGIC_V68: &[u8; 8] = b"MSCENE68";
const SCENE_BIN_MAGIC_V67: &[u8; 8] = b"MSCENE67";
const SCENE_BIN_MAGIC_V66: &[u8; 8] = b"MSCENE66";
const SCENE_BIN_MAGIC_V65: &[u8; 8] = b"MSCENE65";
const SCENE_BIN_MAGIC_V64: &[u8; 8] = b"MSCENE64";
const SCENE_BIN_MAGIC_V63: &[u8; 8] = b"MSCENE63";
const SCENE_BIN_MAGIC_V62: &[u8; 8] = b"MSCENE62";
const SCENE_BIN_MAGIC_V61: &[u8; 8] = b"MSCENE61";
const SCENE_BIN_MAGIC_V60: &[u8; 8] = b"MSCENE60";
const SCENE_BIN_MAGIC_V59: &[u8; 8] = b"MSCENE59";
const SCENE_BIN_MAGIC_V58: &[u8; 8] = b"MSCENE58";
const SCENE_BIN_MAGIC_V57: &[u8; 8] = b"MSCENE57";
const SCENE_BIN_MAGIC_V56: &[u8; 8] = b"MSCENE56";
const SCENE_BIN_MAGIC_V55: &[u8; 8] = b"MSCENE55";
const SCENE_BIN_MAGIC_V54: &[u8; 8] = b"MSCENE54";
const SCENE_BIN_MAGIC_V53: &[u8; 8] = b"MSCENE53";
const SCENE_BIN_MAGIC_V52: &[u8; 8] = b"MSCENE52";
const SCENE_BIN_MAGIC_V51: &[u8; 8] = b"MSCENE51";
const SCENE_BIN_MAGIC_V50: &[u8; 8] = b"MSCENE50";
const SCENE_BIN_MAGIC_V49: &[u8; 8] = b"MSCENE49";
const SCENE_BIN_MAGIC_V48: &[u8; 8] = b"MSCENE48";
const SCENE_BIN_MAGIC_V47: &[u8; 8] = b"MSCENE47";
const SCENE_BIN_MAGIC_V46: &[u8; 8] = b"MSCENE46";
const SCENE_BIN_MAGIC_V45: &[u8; 8] = b"MSCENE45";
const SCENE_BIN_MAGIC_V44: &[u8; 8] = b"MSCENE44";
const SCENE_BIN_MAGIC_V43: &[u8; 8] = b"MSCENE43";
const SCENE_BIN_MAGIC_V42: &[u8; 8] = b"MSCENE42";
const SCENE_BIN_MAGIC_V41: &[u8; 8] = b"MSCENE41";
const SCENE_BIN_MAGIC_V40: &[u8; 8] = b"MSCENE40";
const SCENE_BIN_MAGIC_V39: &[u8; 8] = b"MSCENE39";
const SCENE_BIN_MAGIC_V38: &[u8; 8] = b"MSCENE38";
const SCENE_BIN_MAGIC_V37: &[u8; 8] = b"MSCENE37";
const SCENE_BIN_MAGIC_V36: &[u8; 8] = b"MSCENE36";
const SCENE_BIN_MAGIC_V35: &[u8; 8] = b"MSCENE35";
const SCENE_BIN_MAGIC_V34: &[u8; 8] = b"MSCENE34";
const SCENE_BIN_MAGIC_V33: &[u8; 8] = b"MSCENE33";
const SCENE_BIN_MAGIC_V32: &[u8; 8] = b"MSCENE32";
const SCENE_BIN_MAGIC_V31: &[u8; 8] = b"MSCENE31";
const SCENE_BIN_MAGIC_V30: &[u8; 8] = b"MSCENE30";
const SCENE_BIN_MAGIC_V29: &[u8; 8] = b"MSCENE29";
const SCENE_BIN_MAGIC_V28: &[u8; 8] = b"MSCENE28";
const SCENE_BIN_MAGIC_V27: &[u8; 8] = b"MSCENE27";
pub(super) const SCENE_BIN_MAGIC_V26: &[u8; 8] = b"MSCENE26";
pub(super) const SCENE_BIN_MAGIC_V25: &[u8; 8] = b"MSCENE25";
pub(super) const SCENE_BIN_MAGIC_V24: &[u8; 8] = b"MSCENE24";
pub(super) const SCENE_BIN_MAGIC_V23: &[u8; 8] = b"MSCENE23";
const SCENE_BIN_MAGIC_V22: &[u8; 8] = b"MSCENE22";
const SCENE_BIN_MAGIC_V21: &[u8; 8] = b"MSCENE21";
const SCENE_BIN_MAGIC_V20: &[u8; 8] = b"MSCENE20";
pub(super) const SCENE_BIN_MAGIC_V19: &[u8; 8] = b"MSCENE19";
pub(super) const SCENE_BIN_MAGIC_V18: &[u8; 8] = b"MSCENE18";
pub(super) const SCENE_BIN_MAGIC_V17: &[u8; 8] = b"MSCENE17";
pub(super) const SCENE_BIN_MAGIC_V16: &[u8; 8] = b"MSCENE16";
pub(super) const SCENE_BIN_MAGIC_V15: &[u8; 8] = b"MSCENE15";
pub(super) const SCENE_BIN_MAGIC_V14: &[u8; 8] = b"MSCENE14";
pub(super) const SCENE_BIN_MAGIC_V13: &[u8; 8] = b"MSCENE13";
pub(super) const SCENE_BIN_MAGIC_V12: &[u8; 8] = b"MSCENE12";
pub(super) const SCENE_BIN_MAGIC_V11: &[u8; 8] = b"MSCENE11";
pub(super) const SCENE_BIN_MAGIC_V10: &[u8; 8] = b"MSCENE10";
pub(super) const SCENE_BIN_MAGIC_V9: &[u8; 8] = b"MSCENE09";
pub(super) const SCENE_BIN_MAGIC_V8: &[u8; 8] = b"MSCENE08";
pub(super) const SCENE_BIN_MAGIC_V7: &[u8; 8] = b"MSCENE07";
const SCENE_BIN_MAGIC_V6: &[u8; 8] = b"MSCENE06";
const SCENE_BIN_MAGIC_V5: &[u8; 8] = b"MSCENE05";
const SCENE_BIN_MAGIC_V4: &[u8; 8] = b"MSCENE04";
const SCENE_BIN_MAGIC_V3: &[u8; 8] = b"MSCENE03";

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

pub fn load_scene_bin(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    load_scene_bin_with_diagnostics(path).map(|(scene, _)| scene)
}

pub fn load_scene_bin_with_diagnostics(path: &Path) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    load_scene_bin_bytes_with_diagnostics(path, &std::fs::read(path)?)
}

pub fn load_scene_bin_bytes_with_diagnostics(path: &Path, bytes: &[u8]) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_bin_with_diagnostics(bytes, &mut diagnostics)?;
    Ok((crate::render_texture_binding::backfill_for_load(path, scene), diagnostics))
}

/// Decode an in-memory scene archive without resolving its project dependencies.
pub fn decode_scene_bin(bytes: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_bin_with_diagnostics(bytes, &mut SceneLoadDiagnostics::default())
}

fn decode_scene_bin_with_diagnostics(bytes: &[u8], diagnostics: &mut SceneLoadDiagnostics) -> Result<SceneAsset, SceneFormatError> {
    let mut upgrade_scene = |scene| upgrade_scene_with_diagnostics(scene, diagnostics);
    // VFS callers can provide a slice with arbitrary alignment.
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let bytes = if bytes.as_ptr().align_offset(16) == 0 { bytes } else {
        aligned.extend_from_slice(bytes);
        aligned.as_slice()
    };

    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V95) { return upgrade_scene(legacy::decode_bin_v95(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V94) { return upgrade_scene(legacy::decode_bin_v94(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V93) { return upgrade_scene(legacy::decode_bin_v93(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V92) { return upgrade_scene(legacy::decode_bin_v92(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V91) { return upgrade_scene(legacy::decode_bin_v91(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V90) { return upgrade_scene(legacy::decode_bin_v90(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V89) { return upgrade_scene(legacy::decode_bin_v89(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V88) { return upgrade_scene(legacy::decode_bin_v88(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V87) { return upgrade_scene(legacy::decode_bin_v87(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V86) { return upgrade_scene(legacy::decode_bin_v86(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V85) { return upgrade_scene(legacy::decode_bin_v85(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V84) { return upgrade_scene(legacy::decode_bin_v84(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V83) { return upgrade_scene(legacy::decode_bin_v83(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V82) { return upgrade_scene(legacy::decode_bin_v82(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V81) { return upgrade_scene(legacy::decode_bin_v81(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V80) { return upgrade_scene(legacy::decode_bin_v80(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V79) { return upgrade_scene(legacy::decode_bin_v79(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V78) { return upgrade_scene(legacy::decode_bin_v78(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V77) { return upgrade_scene(legacy::decode_bin_v77(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V76) { return upgrade_scene(legacy::decode_bin_v76(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V75) { return upgrade_scene(legacy::decode_bin_v75(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V74) { return upgrade_scene(legacy::decode_bin_v74(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V73) { return upgrade_scene(legacy::decode_bin_v73(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V72) { return upgrade_scene(legacy::decode_bin_v72(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V71) { return upgrade_scene(legacy::decode_bin_v71(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V70) { return upgrade_scene(legacy::decode_bin_v70(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V69) { return upgrade_scene(legacy::decode_bin_v69(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V68) { return upgrade_scene(legacy::decode_bin_v68(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V67) { return upgrade_scene(legacy::decode_bin_v67(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V66) { return upgrade_scene(legacy::decode_bin_v66(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V65) { return upgrade_scene(legacy::decode_bin_v65(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V64) { return upgrade_scene(legacy::decode_bin_v64(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V63) { return upgrade_scene(legacy::decode_bin_v63(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V62) { return upgrade_scene(legacy::decode_bin_v62(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V61) { return upgrade_scene(legacy::decode_bin_v61(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V60) { return upgrade_scene(legacy::decode_bin_v60(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V59) { return upgrade_scene(legacy::decode_bin_v59(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V58) { return upgrade_scene(legacy::decode_bin_v58(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V57) { return upgrade_scene(legacy::decode_bin_v57(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V56) { return upgrade_scene(legacy::decode_bin_v56(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V55) { return upgrade_scene(legacy::decode_bin_v55(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V54) { return upgrade_scene(legacy::decode_bin_v54(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V53) { return upgrade_scene(legacy::decode_bin_v53(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V52) { return upgrade_scene(legacy::decode_bin_v52(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V51) { return upgrade_scene(legacy::decode_bin_v51(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V50) { return upgrade_scene(legacy::decode_bin_v50(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V49) { return upgrade_scene(legacy::decode_bin_v49(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V48) { return upgrade_scene(legacy::decode_bin_v48(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V47) { return upgrade_scene(legacy::decode_bin_v47(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V46) { return upgrade_scene(legacy::decode_bin_v46(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V45) { return upgrade_scene(legacy::decode_bin_v45(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V44) { return upgrade_scene(legacy::decode_bin_v44(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V43) { return upgrade_scene(legacy::decode_bin_v43(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V42) { return upgrade_scene(legacy::decode_bin_v42(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V41) { return upgrade_scene(legacy::decode_bin_v41(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V40) { return upgrade_scene(legacy::decode_bin_v40(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V39) { return upgrade_scene(legacy::decode_bin_v39(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V38) { return upgrade_scene(legacy::decode_bin_v38(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V37) { return upgrade_scene(legacy::decode_bin_v37(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V36) { return upgrade_scene(legacy::decode_bin_v36(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V35) { return upgrade_scene(legacy::decode_bin_v35(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V34) { return upgrade_scene(legacy::decode_bin_v34(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V33) { return upgrade_scene(legacy::decode_bin_v33(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V32) { return upgrade_scene(legacy::decode_bin_v32(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V31) {
        // Canvas and particle collision independently wrote this magic with different layouts.
        let scene = match (legacy::decode_bin_v31_canvas(payload), legacy::decode_bin_v31_particles(payload)) {
            (Ok(canvas), Ok(particles)) if canvas != particles => return Err(SceneFormatError::Binary("ambiguous MSCENE31 scene layout".into())),
            (Ok(scene), _) | (_, Ok(scene)) => scene,
            (Err(canvas), Err(particles)) => return Err(SceneFormatError::Binary(format!("invalid MSCENE31 scene (Canvas: {canvas}; particles: {particles})"))),
        };
        return upgrade_scene(scene);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V30) {
        return upgrade_scene(legacy::decode_bin_v30(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V29) {
        return upgrade_scene(legacy::decode_bin_v29(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V28) {
        return upgrade_scene(legacy::decode_bin_v28(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V27) {
        return upgrade_scene(legacy::decode_bin_v27(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V26) {
        return upgrade_scene(legacy::decode_bin_v26(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V25) {
        // The audio and Canvas font branches shared this magic with Sprite normal.
        // Their readers require a byte-for-byte re-encode before claiming the payload.
        let audio = legacy::decode_bin_v25_audio(payload);
        let fonts = legacy::decode_bin_v25_font(payload);
        let scene = match (audio, fonts) {
            (Ok(audio), Ok(fonts)) if audio != fonts => return Err(SceneFormatError::Binary("ambiguous MSCENE25 scene layout".into())),
            (Ok(scene), _) | (_, Ok(scene)) => scene,
            (Err(audio), Err(fonts)) => legacy::decode_bin_v25(payload)
                .map_err(|sprite| SceneFormatError::Binary(format!("invalid MSCENE25 scene (Sprite: {sprite}; Audio: {audio}; Canvas font: {fonts})")))?,
        };
        return upgrade_scene(scene);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V24) {
        return upgrade_scene(legacy::decode_bin_v24(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V23) {
        return upgrade_scene(legacy::decode_bin_v23(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V22) {
        return upgrade_scene(legacy::decode_bin_v22(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V21) {
        return upgrade_scene(legacy::decode_bin_v21(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V20) {
        return upgrade_scene(legacy::decode_bin_v20(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V19) {
        return upgrade_scene(legacy::decode_bin_v19(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V18) {
        return upgrade_scene(legacy::decode_bin_v18(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V17) {
        return upgrade_scene(legacy::decode_bin_v17(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V16) {
        return upgrade_scene(legacy::decode_bin_v16(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V15) {
        return upgrade_scene(legacy::decode_bin_v15(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V14) {
        return upgrade_scene(legacy::decode_bin_v14(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V13) {
        return upgrade_scene(legacy::decode_bin_v13(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V12) {
        return upgrade_scene(legacy::decode_bin_v12(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V11) {
        return upgrade_scene(legacy::decode_bin_v11(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V10) {
        return upgrade_scene(legacy::decode_bin_v10(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V9) {
        return upgrade_scene(legacy::decode_bin_v9(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V8) {
        return upgrade_scene(legacy::decode_bin_v8(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V7) {
        return upgrade_scene(legacy::decode_bin_v7(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V6) {
        return upgrade_scene(legacy::decode_bin_v6(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V5) {
        return upgrade_scene(legacy::decode_bin_v5(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V4) {
        return upgrade_scene(legacy::decode_bin_v4(payload)?);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V3) {
        return upgrade_scene(legacy::decode_bin_v3(payload)?);
    }
    let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC) else {
        if bytes.starts_with(b"MSCENE") { return Err(SceneFormatError::Binary("unknown MSCENE archive header".into())); }
        return upgrade_scene(legacy::decode_bin_v2(bytes)?);
    };
    let archived = rkyv::access::<ArchivedSceneAsset, rkyv::rancor::Error>(payload)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    let scene = rkyv::deserialize::<SceneAsset, rkyv::rancor::Error>(archived)
        .map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != SCENE_SCHEMA_VERSION { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    upgrade_scene(scene)
}
