//! Legacy two-slot mesh texture layout stored by MSCENE89 through MSCENE93.

use me_scene::{MeshTextureRef, MeshTextureRefs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};

/// Frozen two-slot layout stored by MSCENE89 through MSCENE93.
#[derive(Clone, Debug, Default, PartialEq, Eq, Archive, RkyvSerialize, RkyvDeserialize)]
pub(crate) struct MeshTextureRefsV93 {
    pub base: Option<MeshTextureRef>,
    pub normal: Option<MeshTextureRef>,
}

impl From<MeshTextureRefsV93> for MeshTextureRefs {
    fn from(value: MeshTextureRefsV93) -> Self {
        Self { base: value.base, normal: value.normal, orm: None, emission: None }
    }
}
