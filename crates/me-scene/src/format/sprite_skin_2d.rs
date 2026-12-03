//! Author bindings shared by scene archives, snapshots and undo.

use me_base::AssetGuid;
use me_render::sprite_skin::{SpritePartMember2D, SpriteSkin2D};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedSpriteSkin2D {
    pub enabled: bool,
    pub rig_guid: Option<AssetGuid>,
    pub rig_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_member: Option<SpritePartMember2D>,
}

impl Default for SerializedSpriteSkin2D {
    fn default() -> Self { Self { enabled: true, rig_guid: None, rig_path: String::new(), shared_member: None } }
}

impl From<&SpriteSkin2D> for SerializedSpriteSkin2D {
    fn from(skin: &SpriteSkin2D) -> Self {
        Self { enabled: skin.enabled, rig_guid: skin.rig_guid, rig_path: skin.rig_path.clone(), shared_member: skin.shared_member }
    }
}

impl From<&SerializedSpriteSkin2D> for SpriteSkin2D {
    fn from(skin: &SerializedSpriteSkin2D) -> Self {
        Self { enabled: skin.enabled, rig_guid: skin.rig_guid, rig_path: skin.rig_path.clone(), shared_member: skin.shared_member }
    }
}
