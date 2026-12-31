//! Stable entity references and shared joint models for 2D and 3D joints.

use me_base::{FieldMeta, ReflectedType, SchemaVersion, TypeMeta, TypeUuid};
use me_ecs::Entity;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Spring force interpretation shared by 2D and 3D spring joints.
#[repr(u8)]
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub enum JointSpringModel {
    /// Spring stiffness and damping produce absolute forces (mass-dependent, N/m and N·s/m).
    #[default]
    ForceBased = 0,
    /// Spring stiffness and damping auto-scale with attached body masses (mass-independent).
    AccelerationBased = 1,
}

impl JointSpringModel {
    #[cfg(feature = "physics-2d")]
    pub fn to_rapier_2d(self) -> rapier2d::prelude::MotorModel {
        match self {
            Self::ForceBased => rapier2d::prelude::MotorModel::ForceBased,
            Self::AccelerationBased => rapier2d::prelude::MotorModel::AccelerationBased,
        }
    }

    #[cfg(feature = "physics-3d")]
    pub fn to_rapier_3d(self) -> rapier3d::prelude::MotorModel {
        match self {
            Self::ForceBased => rapier3d::prelude::MotorModel::ForceBased,
            Self::AccelerationBased => rapier3d::prelude::MotorModel::AccelerationBased,
        }
    }
}

impl ReflectedType for JointSpringModel {
    fn type_meta() -> TypeMeta {
        const NAME: &str = "me.physics.JointSpringModel";
        const FIELDS: &[FieldMeta] = &[];
        TypeMeta {
            name: NAME,
            uuid: TypeUuid::from_name(NAME),
            version: SchemaVersion(1),
            size: std::mem::size_of::<Self>(),
            align: std::mem::align_of::<Self>(),
            is_pod: true,
            fields: FIELDS,
        }
    }
}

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
