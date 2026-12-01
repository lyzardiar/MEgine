//! Stable entity references shared by 2D and 3D joints.

use me_ecs::Entity;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SerializedBodyBinding {
    #[default]
    Unassigned,
    Entity(u64),
    Missing(u64),
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(from = "SerializedBodyBinding", into = "SerializedBodyBinding")]
pub enum RuntimeBodyBinding {
    #[default]
    Unassigned,
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}

impl From<RuntimeBodyBinding> for SerializedBodyBinding {
    fn from(binding: RuntimeBodyBinding) -> Self {
        match binding {
            RuntimeBodyBinding::Unassigned => Self::Unassigned,
            RuntimeBodyBinding::Entity { stable_id, .. } => Self::Entity(stable_id),
            RuntimeBodyBinding::Missing(stable_id) => Self::Missing(stable_id),
        }
    }
}

impl From<SerializedBodyBinding> for RuntimeBodyBinding {
    /// A scene loader resolves stable IDs to live entities after all entities have been spawned.
    fn from(binding: SerializedBodyBinding) -> Self {
        match binding {
            SerializedBodyBinding::Unassigned => Self::Unassigned,
            SerializedBodyBinding::Entity(id) | SerializedBodyBinding::Missing(id) => Self::Missing(id),
        }
    }
}
