//! Scene representation of authored IK settings and stable target IDs.
use bevy_ecs::prelude::{Entity, World};
use me_render::{BendDirection2D, IkEffector2D, IkMirrorMode, RuntimeIkTargetBinding, SerializedIkTargetBinding, SpriteIk2D, TwoBoneIkChain2D};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct SerializedSpriteIk2D {
    pub enabled: bool,
    pub weight: f32,
    pub next_solver_id: u32,
    pub solvers: Vec<SerializedTwoBoneIkChain2D>,
}

impl Default for SerializedSpriteIk2D {
    fn default() -> Self { Self { enabled: true, weight: 1.0, next_solver_id: 1, solvers: Vec::new() } }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct SerializedTwoBoneIkChain2D {
    pub id: u32,
    pub name: String,
    pub enabled: bool,
    pub root_joint_id: u32,
    pub mid_joint_id: u32,
    pub effector: IkEffector2D,
    pub target: SerializedIkTargetBinding,
    pub bend_direction: BendDirection2D,
    pub mirror_mode: IkMirrorMode,
    pub constrain_effector_rotation: bool,
    pub weight: f32,
}

impl Default for SerializedTwoBoneIkChain2D {
    fn default() -> Self { Self::capture(&TwoBoneIkChain2D::default(), |_| None) }
}

impl SerializedTwoBoneIkChain2D {
    fn capture(chain: &TwoBoneIkChain2D, id_of: impl Fn(Entity) -> Option<u64>) -> Self {
        use RuntimeIkTargetBinding as R;
        use SerializedIkTargetBinding as S;
        let target = match chain.target {
            R::Unassigned => S::Unassigned,
            R::Missing(id) => S::Missing(id),
            R::Entity { entity, stable_id } => id_of(entity).map_or(S::Missing(stable_id), S::Entity),
        };
        Self { id: chain.id, name: chain.name.clone(), enabled: chain.enabled, root_joint_id: chain.root_joint_id, mid_joint_id: chain.mid_joint_id,
            effector: chain.effector, target, bend_direction: chain.bend_direction, mirror_mode: chain.mirror_mode, constrain_effector_rotation: chain.constrain_effector_rotation, weight: chain.weight }
    }

    fn resolve(&self, target: RuntimeIkTargetBinding) -> TwoBoneIkChain2D {
        TwoBoneIkChain2D { id: self.id, name: self.name.clone(), enabled: self.enabled, root_joint_id: self.root_joint_id, mid_joint_id: self.mid_joint_id, effector: self.effector,
            target, bend_direction: self.bend_direction, mirror_mode: self.mirror_mode, constrain_effector_rotation: self.constrain_effector_rotation, weight: self.weight }
    }
}

impl SerializedSpriteIk2D {
    pub fn capture(ik: &SpriteIk2D, id_of: impl Fn(Entity) -> Option<u64>) -> Self {
        Self { enabled: ik.enabled, weight: ik.weight, next_solver_id: ik.next_solver_id,
            solvers: ik.solvers.iter().map(|chain| SerializedTwoBoneIkChain2D::capture(chain, &id_of)).collect() }
    }

    pub fn resolve(&self, lookup: impl Fn(u64) -> Option<(Entity, u64)>, missing_id: impl Fn(u64) -> u64) -> SpriteIk2D {
        use RuntimeIkTargetBinding as R;
        use SerializedIkTargetBinding as S;
        let mut ik = SpriteIk2D { enabled: self.enabled, weight: self.weight, next_solver_id: self.next_solver_id,
            solvers: self.solvers.iter().map(|chain| chain.resolve(match chain.target {
                S::Unassigned => R::Unassigned,
                S::Missing(id) => R::Missing(id),
                S::Entity(id) => lookup(id).map_or_else(|| R::Missing(missing_id(id)), |(entity, stable_id)| R::Entity { entity, stable_id }),
            })).collect() };
        ik.normalize_next_solver_id();
        ik
    }
}

pub(super) fn capture(world: &World, owner: Entity, id_of: impl Fn(Entity) -> Option<u64>) -> Option<SerializedSpriteIk2D> {
    world.get::<SpriteIk2D>(owner).map(|ik| SerializedSpriteIk2D::capture(ik, id_of))
}
