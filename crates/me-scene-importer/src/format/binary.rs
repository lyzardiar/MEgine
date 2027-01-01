//! Versioned binary scene reader supporting the current schema and legacy scene archives.

use super::{
    SceneAsset, SceneFormatError, SceneLoadDiagnostics, legacy,
    upgrade_scene_with_diagnostics,
};
pub use super::SCENE_BIN_MAGIC;
pub use crate::preview::{self, read_binary_scene_preview};
pub use me_scene::format::{encode_scene_bin, save_scene_bin};
use std::path::Path;

pub(crate) const SCENE_BIN_MAGIC_V113: &[u8; 8] = b"MSCEN113";
pub(crate) const SCENE_BIN_MAGIC_V112: &[u8; 8] = b"MSCEN112";
pub(crate) const SCENE_BIN_MAGIC_V111: &[u8; 8] = b"MSCEN111";
pub(crate) const SCENE_BIN_MAGIC_V110: &[u8; 8] = b"MSCEN110";
pub(crate) const SCENE_BIN_MAGIC_V109: &[u8; 8] = b"MSCEN109";
pub(crate) const SCENE_BIN_MAGIC_V108: &[u8; 8] = b"MSCEN108";
pub(crate) const SCENE_BIN_MAGIC_V107: &[u8; 8] = b"MSCEN107";
pub(crate) const SCENE_BIN_MAGIC_V106: &[u8; 8] = b"MSCEN106";
pub(crate) const SCENE_BIN_MAGIC_V105: &[u8; 8] = b"MSCEN105";
pub(crate) const SCENE_BIN_MAGIC_V104: &[u8; 8] = b"MSCEN104";
pub(crate) const SCENE_BIN_MAGIC_V103: &[u8; 8] = b"MSCEN103";
pub(crate) const SCENE_BIN_MAGIC_V102: &[u8; 8] = b"MSCEN102";
pub(crate) const SCENE_BIN_MAGIC_V101: &[u8; 8] = b"MSCEN101";
pub(crate) const SCENE_BIN_MAGIC_V100: &[u8; 8] = b"MSCEN100";
pub(crate) const SCENE_BIN_MAGIC_V99: &[u8; 8] = b"MSCENE99";
pub(crate) const SCENE_BIN_MAGIC_V98: &[u8; 8] = b"MSCENE98";
pub(crate) const SCENE_BIN_MAGIC_V97: &[u8; 8] = b"MSCENE97";
pub(super) const SCENE_BIN_MAGIC_V96: &[u8; 8] = b"MSCENE96";
pub(super) const SCENE_BIN_MAGIC_V95: &[u8; 8] = b"MSCENE95";
pub(super) const SCENE_BIN_MAGIC_V94: &[u8; 8] = b"MSCENE94";
pub(super) const SCENE_BIN_MAGIC_V93: &[u8; 8] = b"MSCENE93";
pub(super) const SCENE_BIN_MAGIC_V92: &[u8; 8] = b"MSCENE92";
pub(super) const SCENE_BIN_MAGIC_V91: &[u8; 8] = b"MSCENE91";
pub(super) const SCENE_BIN_MAGIC_V90: &[u8; 8] = b"MSCENE90";
pub(super) const SCENE_BIN_MAGIC_V89: &[u8; 8] = b"MSCENE89";
pub(super) const SCENE_BIN_MAGIC_V88: &[u8; 8] = b"MSCENE88";
pub(super) const SCENE_BIN_MAGIC_V87: &[u8; 8] = b"MSCENE87";
pub(super) const SCENE_BIN_MAGIC_V86: &[u8; 8] = b"MSCENE86";
pub(super) const SCENE_BIN_MAGIC_V85: &[u8; 8] = b"MSCENE85";
pub(super) const SCENE_BIN_MAGIC_V84: &[u8; 8] = b"MSCENE84";
pub(super) const SCENE_BIN_MAGIC_V83: &[u8; 8] = b"MSCENE83";
pub(super) const SCENE_BIN_MAGIC_V82: &[u8; 8] = b"MSCENE82";
pub(super) const SCENE_BIN_MAGIC_V81: &[u8; 8] = b"MSCENE81";
pub(super) const SCENE_BIN_MAGIC_V80: &[u8; 8] = b"MSCENE80";
pub(super) const SCENE_BIN_MAGIC_V79: &[u8; 8] = b"MSCENE79";
pub(super) const SCENE_BIN_MAGIC_V78: &[u8; 8] = b"MSCENE78";
pub(super) const SCENE_BIN_MAGIC_V77: &[u8; 8] = b"MSCENE77";
pub(super) const SCENE_BIN_MAGIC_V76: &[u8; 8] = b"MSCENE76";
pub(super) const SCENE_BIN_MAGIC_V75: &[u8; 8] = b"MSCENE75";
pub(super) const SCENE_BIN_MAGIC_V74: &[u8; 8] = b"MSCENE74";
pub(super) const SCENE_BIN_MAGIC_V73: &[u8; 8] = b"MSCENE73";
pub(super) const SCENE_BIN_MAGIC_V72: &[u8; 8] = b"MSCENE72";
pub(super) const SCENE_BIN_MAGIC_V71: &[u8; 8] = b"MSCENE71";
pub(super) const SCENE_BIN_MAGIC_V70: &[u8; 8] = b"MSCENE70";
pub(super) const SCENE_BIN_MAGIC_V69: &[u8; 8] = b"MSCENE69";
pub(super) const SCENE_BIN_MAGIC_V68: &[u8; 8] = b"MSCENE68";
pub(super) const SCENE_BIN_MAGIC_V67: &[u8; 8] = b"MSCENE67";
pub(super) const SCENE_BIN_MAGIC_V66: &[u8; 8] = b"MSCENE66";
pub(super) const SCENE_BIN_MAGIC_V65: &[u8; 8] = b"MSCENE65";
pub(super) const SCENE_BIN_MAGIC_V64: &[u8; 8] = b"MSCENE64";
pub(super) const SCENE_BIN_MAGIC_V63: &[u8; 8] = b"MSCENE63";
pub(super) const SCENE_BIN_MAGIC_V62: &[u8; 8] = b"MSCENE62";
pub(super) const SCENE_BIN_MAGIC_V61: &[u8; 8] = b"MSCENE61";
pub(super) const SCENE_BIN_MAGIC_V60: &[u8; 8] = b"MSCENE60";
pub(super) const SCENE_BIN_MAGIC_V59: &[u8; 8] = b"MSCENE59";
pub(super) const SCENE_BIN_MAGIC_V58: &[u8; 8] = b"MSCENE58";
pub(super) const SCENE_BIN_MAGIC_V57: &[u8; 8] = b"MSCENE57";
pub(super) const SCENE_BIN_MAGIC_V56: &[u8; 8] = b"MSCENE56";
pub(super) const SCENE_BIN_MAGIC_V55: &[u8; 8] = b"MSCENE55";
pub(super) const SCENE_BIN_MAGIC_V54: &[u8; 8] = b"MSCENE54";
pub(super) const SCENE_BIN_MAGIC_V53: &[u8; 8] = b"MSCENE53";
pub(super) const SCENE_BIN_MAGIC_V52: &[u8; 8] = b"MSCENE52";
pub(super) const SCENE_BIN_MAGIC_V51: &[u8; 8] = b"MSCENE51";
pub(super) const SCENE_BIN_MAGIC_V50: &[u8; 8] = b"MSCENE50";
pub(super) const SCENE_BIN_MAGIC_V49: &[u8; 8] = b"MSCENE49";
pub(super) const SCENE_BIN_MAGIC_V48: &[u8; 8] = b"MSCENE48";
pub(super) const SCENE_BIN_MAGIC_V47: &[u8; 8] = b"MSCENE47";
pub(super) const SCENE_BIN_MAGIC_V46: &[u8; 8] = b"MSCENE46";
pub(super) const SCENE_BIN_MAGIC_V45: &[u8; 8] = b"MSCENE45";
pub(super) const SCENE_BIN_MAGIC_V44: &[u8; 8] = b"MSCENE44";
pub(super) const SCENE_BIN_MAGIC_V43: &[u8; 8] = b"MSCENE43";
pub(super) const SCENE_BIN_MAGIC_V42: &[u8; 8] = b"MSCENE42";
pub(super) const SCENE_BIN_MAGIC_V41: &[u8; 8] = b"MSCENE41";
pub(super) const SCENE_BIN_MAGIC_V40: &[u8; 8] = b"MSCENE40";
pub(super) const SCENE_BIN_MAGIC_V39: &[u8; 8] = b"MSCENE39";
pub(super) const SCENE_BIN_MAGIC_V38: &[u8; 8] = b"MSCENE38";
pub(super) const SCENE_BIN_MAGIC_V37: &[u8; 8] = b"MSCENE37";
pub(super) const SCENE_BIN_MAGIC_V36: &[u8; 8] = b"MSCENE36";
pub(super) const SCENE_BIN_MAGIC_V35: &[u8; 8] = b"MSCENE35";
pub(super) const SCENE_BIN_MAGIC_V34: &[u8; 8] = b"MSCENE34";
pub(super) const SCENE_BIN_MAGIC_V33: &[u8; 8] = b"MSCENE33";
pub(super) const SCENE_BIN_MAGIC_V32: &[u8; 8] = b"MSCENE32";
pub(super) const SCENE_BIN_MAGIC_V31: &[u8; 8] = b"MSCENE31";
pub(super) const SCENE_BIN_MAGIC_V30: &[u8; 8] = b"MSCENE30";
pub(super) const SCENE_BIN_MAGIC_V29: &[u8; 8] = b"MSCENE29";
pub(super) const SCENE_BIN_MAGIC_V28: &[u8; 8] = b"MSCENE28";
pub(super) const SCENE_BIN_MAGIC_V27: &[u8; 8] = b"MSCENE27";
pub(super) const SCENE_BIN_MAGIC_V26: &[u8; 8] = b"MSCENE26";
pub(super) const SCENE_BIN_MAGIC_V25: &[u8; 8] = b"MSCENE25";
pub(super) const SCENE_BIN_MAGIC_V24: &[u8; 8] = b"MSCENE24";
pub(super) const SCENE_BIN_MAGIC_V23: &[u8; 8] = b"MSCENE23";
pub(super) const SCENE_BIN_MAGIC_V22: &[u8; 8] = b"MSCENE22";
pub(super) const SCENE_BIN_MAGIC_V21: &[u8; 8] = b"MSCENE21";
pub(super) const SCENE_BIN_MAGIC_V20: &[u8; 8] = b"MSCENE20";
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
pub(super) const SCENE_BIN_MAGIC_V6: &[u8; 8] = b"MSCENE06";
pub(super) const SCENE_BIN_MAGIC_V5: &[u8; 8] = b"MSCENE05";
pub(super) const SCENE_BIN_MAGIC_V4: &[u8; 8] = b"MSCENE04";
pub(super) const SCENE_BIN_MAGIC_V3: &[u8; 8] = b"MSCENE03";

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
    Ok((me_scene::format::backfill_scene_bin(path, scene), diagnostics))
}

/// Decode an in-memory scene archive without resolving its project dependencies.
pub fn decode_scene_bin(bytes: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_bin_with_diagnostics(bytes, &mut SceneLoadDiagnostics::default())
}

pub fn decode_scene_bin_with_diagnostics(
    bytes: &[u8],
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<SceneAsset, SceneFormatError> {
    if bytes.starts_with(SCENE_BIN_MAGIC) {
        return me_scene::format::binary::decode_scene_bin_with_diagnostics(bytes, diagnostics);
    }
    let mut upgrade_scene = |scene| upgrade_scene_with_diagnostics(scene, diagnostics);
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let bytes = if bytes.as_ptr().align_offset(16) == 0 {
        bytes
    } else {
        aligned.extend_from_slice(bytes);
        aligned.as_slice()
    };

    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V113) { return upgrade_scene(legacy::decode_bin_v113(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V112) { return upgrade_scene(legacy::decode_bin_v112(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V111) { return upgrade_scene(legacy::decode_bin_v111(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V110) { return upgrade_scene(legacy::decode_bin_v110(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V109) { return upgrade_scene(legacy::decode_bin_v109(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V108) { return upgrade_scene(legacy::decode_bin_v108(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V107) { return upgrade_scene(legacy::decode_bin_v107(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V106) { return upgrade_scene(legacy::decode_bin_v106(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V105) { return upgrade_scene(legacy::decode_bin_v105(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V104) { return upgrade_scene(legacy::decode_bin_v104(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V103) { return upgrade_scene(legacy::decode_bin_v103(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V102) { return upgrade_scene(legacy::decode_bin_v102(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V101) { return upgrade_scene(legacy::decode_bin_v101(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V100) { return upgrade_scene(legacy::decode_bin_v100(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V99) { return upgrade_scene(legacy::decode_bin_v99(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V98) { return upgrade_scene(legacy::decode_bin_v98(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V97) { return upgrade_scene(legacy::decode_bin_v97(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V96) { return upgrade_scene(legacy::decode_bin_v96(payload)?); }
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
        let scene = match (legacy::decode_bin_v31_canvas(payload), legacy::decode_bin_v31_particles(payload)) {
            (Ok(canvas), Ok(particles)) if canvas != particles => return Err(SceneFormatError::Binary("ambiguous MSCENE31 scene layout".into())),
            (Ok(scene), _) | (_, Ok(scene)) => scene,
            (Err(canvas), Err(particles)) => return Err(SceneFormatError::Binary(format!("invalid MSCENE31 scene (Canvas: {canvas}; particles: {particles})"))),
        };
        return upgrade_scene(scene);
    }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V30) { return upgrade_scene(legacy::decode_bin_v30(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V29) { return upgrade_scene(legacy::decode_bin_v29(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V28) { return upgrade_scene(legacy::decode_bin_v28(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V27) { return upgrade_scene(legacy::decode_bin_v27(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V26) { return upgrade_scene(legacy::decode_bin_v26(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V25) {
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
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V24) { return upgrade_scene(legacy::decode_bin_v24(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V23) { return upgrade_scene(legacy::decode_bin_v23(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V22) { return upgrade_scene(legacy::decode_bin_v22(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V21) { return upgrade_scene(legacy::decode_bin_v21(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V20) { return upgrade_scene(legacy::decode_bin_v20(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V19) { return upgrade_scene(legacy::decode_bin_v19(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V18) { return upgrade_scene(legacy::decode_bin_v18(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V17) { return upgrade_scene(legacy::decode_bin_v17(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V16) { return upgrade_scene(legacy::decode_bin_v16(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V15) { return upgrade_scene(legacy::decode_bin_v15(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V14) { return upgrade_scene(legacy::decode_bin_v14(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V13) { return upgrade_scene(legacy::decode_bin_v13(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V12) { return upgrade_scene(legacy::decode_bin_v12(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V11) { return upgrade_scene(legacy::decode_bin_v11(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V10) { return upgrade_scene(legacy::decode_bin_v10(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V9) { return upgrade_scene(legacy::decode_bin_v9(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V8) { return upgrade_scene(legacy::decode_bin_v8(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V7) { return upgrade_scene(legacy::decode_bin_v7(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V6) { return upgrade_scene(legacy::decode_bin_v6(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V5) { return upgrade_scene(legacy::decode_bin_v5(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V4) { return upgrade_scene(legacy::decode_bin_v4(payload)?); }
    if let Some(payload) = bytes.strip_prefix(SCENE_BIN_MAGIC_V3) { return upgrade_scene(legacy::decode_bin_v3(payload)?); }
    if bytes.starts_with(b"MSCEN") {
        return Err(SceneFormatError::Binary("unknown MSCENE archive header".into()));
    }
    upgrade_scene(legacy::decode_bin_v2(bytes)?)
}
