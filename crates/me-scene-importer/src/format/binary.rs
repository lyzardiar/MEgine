//! Versioned binary scene reader supporting the current schema and legacy scene archives.

use super::{
    SceneAsset, SceneFormatError, SceneLoadDiagnostics, legacy,
    upgrade_scene_with_diagnostics,
};
pub use super::SCENE_BIN_MAGIC;
pub use crate::preview::{self, read_binary_scene_preview};
pub use me_scene::format::{encode_scene_bin, save_scene_bin};
use std::path::Path;

macro_rules! legacy_binary_versions {
    ( $( $vis:vis $name:ident = $lit:literal => $decoder:path; )* ) => {
        $( $vis const $name: &[u8; 8] = $lit; )*

        fn legacy_decoder(
            magic: &[u8],
        ) -> Option<fn(&[u8]) -> Result<SceneAsset, SceneFormatError>> {
            match magic {
                $( m if m == $name => Some($decoder), )*
                _ => None,
            }
        }
    };
}

legacy_binary_versions! {
    pub(crate) SCENE_BIN_MAGIC_V113 = b"MSCEN113" => legacy::decode_bin_v113;
    pub(crate) SCENE_BIN_MAGIC_V112 = b"MSCEN112" => legacy::decode_bin_v112;
    pub(crate) SCENE_BIN_MAGIC_V111 = b"MSCEN111" => legacy::decode_bin_v111;
    pub(crate) SCENE_BIN_MAGIC_V110 = b"MSCEN110" => legacy::decode_bin_v110;
    pub(crate) SCENE_BIN_MAGIC_V109 = b"MSCEN109" => legacy::decode_bin_v109;
    pub(crate) SCENE_BIN_MAGIC_V108 = b"MSCEN108" => legacy::decode_bin_v108;
    pub(crate) SCENE_BIN_MAGIC_V107 = b"MSCEN107" => legacy::decode_bin_v107;
    pub(crate) SCENE_BIN_MAGIC_V106 = b"MSCEN106" => legacy::decode_bin_v106;
    pub(crate) SCENE_BIN_MAGIC_V105 = b"MSCEN105" => legacy::decode_bin_v105;
    pub(crate) SCENE_BIN_MAGIC_V104 = b"MSCEN104" => legacy::decode_bin_v104;
    pub(crate) SCENE_BIN_MAGIC_V103 = b"MSCEN103" => legacy::decode_bin_v103;
    pub(crate) SCENE_BIN_MAGIC_V102 = b"MSCEN102" => legacy::decode_bin_v102;
    pub(crate) SCENE_BIN_MAGIC_V101 = b"MSCEN101" => legacy::decode_bin_v101;
    pub(crate) SCENE_BIN_MAGIC_V100 = b"MSCEN100" => legacy::decode_bin_v100;
    pub(crate) SCENE_BIN_MAGIC_V99  = b"MSCENE99" => legacy::decode_bin_v99;
    pub(crate) SCENE_BIN_MAGIC_V98  = b"MSCENE98" => legacy::decode_bin_v98;
    pub(crate) SCENE_BIN_MAGIC_V97  = b"MSCENE97" => legacy::decode_bin_v97;
    pub(super) SCENE_BIN_MAGIC_V96  = b"MSCENE96" => legacy::decode_bin_v96;
    pub(super) SCENE_BIN_MAGIC_V95  = b"MSCENE95" => legacy::decode_bin_v95;
    pub(super) SCENE_BIN_MAGIC_V94  = b"MSCENE94" => legacy::decode_bin_v94;
    pub(super) SCENE_BIN_MAGIC_V93  = b"MSCENE93" => legacy::decode_bin_v93;
    pub(super) SCENE_BIN_MAGIC_V92  = b"MSCENE92" => legacy::decode_bin_v92;
    pub(super) SCENE_BIN_MAGIC_V91  = b"MSCENE91" => legacy::decode_bin_v91;
    pub(super) SCENE_BIN_MAGIC_V90  = b"MSCENE90" => legacy::decode_bin_v90;
    pub(super) SCENE_BIN_MAGIC_V89  = b"MSCENE89" => legacy::decode_bin_v89;
    pub(super) SCENE_BIN_MAGIC_V88  = b"MSCENE88" => legacy::decode_bin_v88;
    pub(super) SCENE_BIN_MAGIC_V87  = b"MSCENE87" => legacy::decode_bin_v87;
    pub(super) SCENE_BIN_MAGIC_V86  = b"MSCENE86" => legacy::decode_bin_v86;
    pub(super) SCENE_BIN_MAGIC_V85  = b"MSCENE85" => legacy::decode_bin_v85;
    pub(super) SCENE_BIN_MAGIC_V84  = b"MSCENE84" => legacy::decode_bin_v84;
    pub(super) SCENE_BIN_MAGIC_V83  = b"MSCENE83" => legacy::decode_bin_v83;
    pub(super) SCENE_BIN_MAGIC_V82  = b"MSCENE82" => legacy::decode_bin_v82;
    pub(super) SCENE_BIN_MAGIC_V81  = b"MSCENE81" => legacy::decode_bin_v81;
    pub(super) SCENE_BIN_MAGIC_V80  = b"MSCENE80" => legacy::decode_bin_v80;
    pub(super) SCENE_BIN_MAGIC_V79  = b"MSCENE79" => legacy::decode_bin_v79;
    pub(super) SCENE_BIN_MAGIC_V78  = b"MSCENE78" => legacy::decode_bin_v78;
    pub(super) SCENE_BIN_MAGIC_V77  = b"MSCENE77" => legacy::decode_bin_v77;
    pub(super) SCENE_BIN_MAGIC_V76  = b"MSCENE76" => legacy::decode_bin_v76;
    pub(super) SCENE_BIN_MAGIC_V75  = b"MSCENE75" => legacy::decode_bin_v75;
    pub(super) SCENE_BIN_MAGIC_V74  = b"MSCENE74" => legacy::decode_bin_v74;
    pub(super) SCENE_BIN_MAGIC_V73  = b"MSCENE73" => legacy::decode_bin_v73;
    pub(super) SCENE_BIN_MAGIC_V72  = b"MSCENE72" => legacy::decode_bin_v72;
    pub(super) SCENE_BIN_MAGIC_V71  = b"MSCENE71" => legacy::decode_bin_v71;
    pub(super) SCENE_BIN_MAGIC_V70  = b"MSCENE70" => legacy::decode_bin_v70;
    pub(super) SCENE_BIN_MAGIC_V69  = b"MSCENE69" => legacy::decode_bin_v69;
    pub(super) SCENE_BIN_MAGIC_V68  = b"MSCENE68" => legacy::decode_bin_v68;
    pub(super) SCENE_BIN_MAGIC_V67  = b"MSCENE67" => legacy::decode_bin_v67;
    pub(super) SCENE_BIN_MAGIC_V66  = b"MSCENE66" => legacy::decode_bin_v66;
    pub(super) SCENE_BIN_MAGIC_V65  = b"MSCENE65" => legacy::decode_bin_v65;
    pub(super) SCENE_BIN_MAGIC_V64  = b"MSCENE64" => legacy::decode_bin_v64;
    pub(super) SCENE_BIN_MAGIC_V63  = b"MSCENE63" => legacy::decode_bin_v63;
    pub(super) SCENE_BIN_MAGIC_V62  = b"MSCENE62" => legacy::decode_bin_v62;
    pub(super) SCENE_BIN_MAGIC_V61  = b"MSCENE61" => legacy::decode_bin_v61;
    pub(super) SCENE_BIN_MAGIC_V60  = b"MSCENE60" => legacy::decode_bin_v60;
    pub(super) SCENE_BIN_MAGIC_V59  = b"MSCENE59" => legacy::decode_bin_v59;
    pub(super) SCENE_BIN_MAGIC_V58  = b"MSCENE58" => legacy::decode_bin_v58;
    pub(super) SCENE_BIN_MAGIC_V57  = b"MSCENE57" => legacy::decode_bin_v57;
    pub(super) SCENE_BIN_MAGIC_V56  = b"MSCENE56" => legacy::decode_bin_v56;
    pub(super) SCENE_BIN_MAGIC_V55  = b"MSCENE55" => legacy::decode_bin_v55;
    pub(super) SCENE_BIN_MAGIC_V54  = b"MSCENE54" => legacy::decode_bin_v54;
    pub(super) SCENE_BIN_MAGIC_V53  = b"MSCENE53" => legacy::decode_bin_v53;
    pub(super) SCENE_BIN_MAGIC_V52  = b"MSCENE52" => legacy::decode_bin_v52;
    pub(super) SCENE_BIN_MAGIC_V51  = b"MSCENE51" => legacy::decode_bin_v51;
    pub(super) SCENE_BIN_MAGIC_V50  = b"MSCENE50" => legacy::decode_bin_v50;
    pub(super) SCENE_BIN_MAGIC_V49  = b"MSCENE49" => legacy::decode_bin_v49;
    pub(super) SCENE_BIN_MAGIC_V48  = b"MSCENE48" => legacy::decode_bin_v48;
    pub(super) SCENE_BIN_MAGIC_V47  = b"MSCENE47" => legacy::decode_bin_v47;
    pub(super) SCENE_BIN_MAGIC_V46  = b"MSCENE46" => legacy::decode_bin_v46;
    pub(super) SCENE_BIN_MAGIC_V45  = b"MSCENE45" => legacy::decode_bin_v45;
    pub(super) SCENE_BIN_MAGIC_V44  = b"MSCENE44" => legacy::decode_bin_v44;
    pub(super) SCENE_BIN_MAGIC_V43  = b"MSCENE43" => legacy::decode_bin_v43;
    pub(super) SCENE_BIN_MAGIC_V42  = b"MSCENE42" => legacy::decode_bin_v42;
    pub(super) SCENE_BIN_MAGIC_V41  = b"MSCENE41" => legacy::decode_bin_v41;
    pub(super) SCENE_BIN_MAGIC_V40  = b"MSCENE40" => legacy::decode_bin_v40;
    pub(super) SCENE_BIN_MAGIC_V39  = b"MSCENE39" => legacy::decode_bin_v39;
    pub(super) SCENE_BIN_MAGIC_V38  = b"MSCENE38" => legacy::decode_bin_v38;
    pub(super) SCENE_BIN_MAGIC_V37  = b"MSCENE37" => legacy::decode_bin_v37;
    pub(super) SCENE_BIN_MAGIC_V36  = b"MSCENE36" => legacy::decode_bin_v36;
    pub(super) SCENE_BIN_MAGIC_V35  = b"MSCENE35" => legacy::decode_bin_v35;
    pub(super) SCENE_BIN_MAGIC_V34  = b"MSCENE34" => legacy::decode_bin_v34;
    pub(super) SCENE_BIN_MAGIC_V33  = b"MSCENE33" => legacy::decode_bin_v33;
    pub(super) SCENE_BIN_MAGIC_V32  = b"MSCENE32" => legacy::decode_bin_v32;
    pub(super) SCENE_BIN_MAGIC_V31  = b"MSCENE31" => decode_bin_v31;
    pub(super) SCENE_BIN_MAGIC_V30  = b"MSCENE30" => legacy::decode_bin_v30;
    pub(super) SCENE_BIN_MAGIC_V29  = b"MSCENE29" => legacy::decode_bin_v29;
    pub(super) SCENE_BIN_MAGIC_V28  = b"MSCENE28" => legacy::decode_bin_v28;
    pub(super) SCENE_BIN_MAGIC_V27  = b"MSCENE27" => legacy::decode_bin_v27;
    pub(super) SCENE_BIN_MAGIC_V26  = b"MSCENE26" => legacy::decode_bin_v26;
    pub(super) SCENE_BIN_MAGIC_V25  = b"MSCENE25" => decode_bin_v25;
    pub(super) SCENE_BIN_MAGIC_V24  = b"MSCENE24" => legacy::decode_bin_v24;
    pub(super) SCENE_BIN_MAGIC_V23  = b"MSCENE23" => legacy::decode_bin_v23;
    pub(super) SCENE_BIN_MAGIC_V22  = b"MSCENE22" => legacy::decode_bin_v22;
    pub(super) SCENE_BIN_MAGIC_V21  = b"MSCENE21" => legacy::decode_bin_v21;
    pub(super) SCENE_BIN_MAGIC_V20  = b"MSCENE20" => legacy::decode_bin_v20;
    pub(super) SCENE_BIN_MAGIC_V19  = b"MSCENE19" => legacy::decode_bin_v19;
    pub(super) SCENE_BIN_MAGIC_V18  = b"MSCENE18" => legacy::decode_bin_v18;
    pub(super) SCENE_BIN_MAGIC_V17  = b"MSCENE17" => legacy::decode_bin_v17;
    pub(super) SCENE_BIN_MAGIC_V16  = b"MSCENE16" => legacy::decode_bin_v16;
    pub(super) SCENE_BIN_MAGIC_V15  = b"MSCENE15" => legacy::decode_bin_v15;
    pub(super) SCENE_BIN_MAGIC_V14  = b"MSCENE14" => legacy::decode_bin_v14;
    pub(super) SCENE_BIN_MAGIC_V13  = b"MSCENE13" => legacy::decode_bin_v13;
    pub(super) SCENE_BIN_MAGIC_V12  = b"MSCENE12" => legacy::decode_bin_v12;
    pub(super) SCENE_BIN_MAGIC_V11  = b"MSCENE11" => legacy::decode_bin_v11;
    pub(super) SCENE_BIN_MAGIC_V10  = b"MSCENE10" => legacy::decode_bin_v10;
    pub(super) SCENE_BIN_MAGIC_V9   = b"MSCENE09" => legacy::decode_bin_v9;
    pub(super) SCENE_BIN_MAGIC_V8   = b"MSCENE08" => legacy::decode_bin_v8;
    pub(super) SCENE_BIN_MAGIC_V7   = b"MSCENE07" => legacy::decode_bin_v7;
    pub(super) SCENE_BIN_MAGIC_V6   = b"MSCENE06" => legacy::decode_bin_v6;
    pub(super) SCENE_BIN_MAGIC_V5   = b"MSCENE05" => legacy::decode_bin_v5;
    pub(super) SCENE_BIN_MAGIC_V4   = b"MSCENE04" => legacy::decode_bin_v4;
    pub(super) SCENE_BIN_MAGIC_V3   = b"MSCENE03" => legacy::decode_bin_v3;
}

fn decode_bin_v31(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    match (legacy::decode_bin_v31_canvas(payload), legacy::decode_bin_v31_particles(payload)) {
        (Ok(canvas), Ok(particles)) if canvas != particles => {
            Err(SceneFormatError::Binary("ambiguous MSCENE31 scene layout".into()))
        }
        (Ok(scene), _) | (_, Ok(scene)) => Ok(scene),
        (Err(canvas), Err(particles)) => Err(SceneFormatError::Binary(format!(
            "invalid MSCENE31 scene (Canvas: {canvas}; particles: {particles})"
        ))),
    }
}

fn decode_bin_v25(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let audio = legacy::decode_bin_v25_audio(payload);
    let fonts = legacy::decode_bin_v25_font(payload);
    match (audio, fonts) {
        (Ok(audio), Ok(fonts)) if audio != fonts => {
            Err(SceneFormatError::Binary("ambiguous MSCENE25 scene layout".into()))
        }
        (Ok(scene), _) | (_, Ok(scene)) => Ok(scene),
        (Err(audio), Err(fonts)) => legacy::decode_bin_v25(payload).map_err(|sprite| {
            SceneFormatError::Binary(format!(
                "invalid MSCENE25 scene (Sprite: {sprite}; Audio: {audio}; Canvas font: {fonts})"
            ))
        }),
    }
}

fn with_aligned_payload(
    payload: &[u8],
    decode: fn(&[u8]) -> Result<SceneAsset, SceneFormatError>,
) -> Result<SceneAsset, SceneFormatError> {
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let payload = if payload.as_ptr().align_offset(16) == 0 {
        payload
    } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    decode(payload)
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
    if let Some((magic, payload)) = bytes.split_at_checked(8)
        && let Some(decode) = legacy_decoder(magic)
    {
        return upgrade_scene_with_diagnostics(with_aligned_payload(payload, decode)?, diagnostics);
    }
    if bytes.starts_with(b"MSCEN") {
        return Err(SceneFormatError::Binary("unknown MSCENE archive header".into()));
    }
    upgrade_scene_with_diagnostics(with_aligned_payload(bytes, legacy::decode_bin_v2)?, diagnostics)
}
