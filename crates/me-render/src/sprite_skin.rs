//! Shared Sprite rig bindings, diagnostics, and CPU mesh evaluation.

use crate::{ExtractedScene, ExtractedSprite, SceneRenderer, SpriteRenderer, SpriteTexture};
use me_anim::{Joint, JointPose, Skeleton, SkinMatrices};
use me_asset::sprite_rig::{SpriteRig2DAsset, SpriteRigAssetIndex, SpriteRigError, SpriteRigFaultCode};
use me_base::{AssetGuid, JointPose2D, Mat4, Quat, SpriteDrawMode, Vec2, Vec3};
use me_ecs::{Component, Entity, LocalTransform, World, WorldTransform};
use me_gpu::{OrderedPrimitive, OrderedQuad, ProjectedTriangle};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Component, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpriteSkin2D {
    pub enabled: bool,
    pub rig_guid: Option<AssetGuid>,
    pub rig_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_member: Option<SpritePartMember2D>,
}

impl Default for SpriteSkin2D {
    fn default() -> Self { Self { enabled: true, rig_guid: None, rig_path: String::new(), shared_member: None } }
}

/// Authored member selection, keyed by scene record ID and library-local IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct SpritePartMember2D {
    pub group_root_id: u64,
    pub category_id: u32,
    pub part_id: u32,
}

/// Library binding on the stable scene entity that receives bone animation.
#[derive(Component, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
pub struct SharedSpriteSkeleton2D {
    pub library_guid: AssetGuid,
    #[serde(default)]
    pub library_path: String,
}

/// Transient animation or preview overrides. Absent joints use the authored bind pose.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct SpriteSkinPose2D {
    pub overrides: BTreeMap<u32, JointPose2D>,
}

type SkinBindings<'a> = (Entity, &'a SpriteSkin2D, Option<&'a SpriteRenderer>);

#[derive(Default, me_ecs::Resource)]
pub struct SpriteRigAssets2D {
    rigs: HashMap<AssetGuid, Result<Arc<ResolvedSpriteRig2D>, SpriteRigError>>,
    stable_ids: HashMap<Entity, u64>,
    active: HashSet<(u64, Option<AssetGuid>, SpriteSkinFaultCode, Option<u32>)>,
    diagnostics: Vec<SpriteSkinDiagnostic>,
}

impl SpriteRigAssets2D {
    /// Refresh bound rigs after a scene load, binding edit or asset change. Call before pose sampling.
    pub fn sync(world: &mut World, project: &Path) {
        Self::sync_world(world, project, |_, _| None, true);
    }

    /// Supply authored scene IDs when the host has them available.
    pub fn sync_with_ids(world: &mut World, project: &Path, stable_id: impl Fn(&World, Entity) -> Option<u64>) {
        Self::sync_world(world, project, stable_id, true);
    }

    /// Publish resolved rigs before animation begins and report enabled invalid bindings to the host.
    pub fn prepare_player(world: &mut World, project: &Path, stable_id: impl Fn(&World, Entity) -> Option<u64>) -> Result<(), Vec<SpriteSkinDiagnostic>> {
        Self::sync_world(world, project, stable_id, false);
        world.resource::<Self>().preflight()
    }

    pub fn install_prepared(mut self, world: &mut World, stable_id: impl Fn(&World, Entity) -> Option<u64>) {
        let mut bindings = world.query::<SkinBindings>();
        self.stable_ids = bindings.iter(world).filter_map(|(entity, ..)| stable_id(world, entity).map(|id| (entity, id))).collect();
        self.active.clear();
        self.diagnostics.clear();
        self.update_diagnostics(bindings.iter(world), false);
        world.insert_resource(self);
    }

    fn sync_world(world: &mut World, project: &Path, stable_id: impl Fn(&World, Entity) -> Option<u64>, log_rig_faults: bool) {
        let mut bindings = world.query::<SkinBindings>();
        let mut assets = world.remove_resource::<Self>().unwrap_or_default();
        assets.stable_ids = bindings.iter(world).filter_map(|(entity, ..)| stable_id(world, entity).map(|id| (entity, id))).collect();
        assets.rigs.clear();
        let bound: BTreeMap<_, _> = bindings.iter(world).filter_map(|(_, skin, _)| skin.rig_guid.map(|guid| (guid, skin.rig_path.as_str()))).collect();
        if !bound.is_empty() {
            #[cfg(feature = "ron-format")]
            {
                let index = SpriteRigAssetIndex::scan(project);
                for (guid, hint) in bound {
                    let result = index.as_ref().map_err(Clone::clone).and_then(|index| index.load(guid, hint)).and_then(ResolvedSpriteRig2D::new).map(Arc::new);
                    assets.rigs.insert(guid, result);
                }
            }
            #[cfg(not(feature = "ron-format"))]
            for (guid, hint) in bound {
                assets.rigs.insert(guid, Err(SpriteRigError::RigMissing { guid: Some(guid), hint: hint.into() }));
            }
        }
        assets.update_diagnostics(bindings.iter(world), log_rig_faults);
        world.insert_resource(assets);
    }

    pub fn resolve(&self, binding: &SpriteSkin2D) -> Result<&Arc<ResolvedSpriteRig2D>, SpriteRigError> {
        match binding.rig_guid.and_then(|guid| self.rigs.get(&guid)) {
            Some(Ok(rig)) => Ok(rig),
            Some(Err(error)) if error.code() != SpriteRigFaultCode::RigMissing => Err(error.clone()),
            _ => Err(SpriteRigError::RigMissing { guid: binding.rig_guid, hint: binding.rig_path.clone() }),
        }
    }

    pub fn preflight(&self) -> Result<(), Vec<SpriteSkinDiagnostic>> {
        let faults: Vec<_> = self.diagnostics.iter().filter(|diagnostic| diagnostic.code.is_rig_fault()).cloned().collect();
        if faults.is_empty() { Ok(()) } else { Err(faults) }
    }

    pub fn diagnostics(&self) -> &[SpriteSkinDiagnostic] { &self.diagnostics }

    pub(crate) fn update_diagnostics<'a>(&mut self, bindings: impl IntoIterator<Item = SkinBindings<'a>>, log_rig_faults: bool) {
        let mut diagnostics = Vec::new();
        for (entity, skin, sprite) in bindings {
            if !skin.enabled || skin.shared_member.is_some() { continue; }
            let entity_stable_id = self.stable_ids.get(&entity).copied().unwrap_or(entity.to_bits());
            let mut report = |code, joint_id, vertex_index, message| diagnostics.push(SpriteSkinDiagnostic {
                entity, entity_stable_id, rig_guid: skin.rig_guid, rig_path: skin.rig_path.clone(), code, joint_id, vertex_index, message,
            });
            match self.resolve(skin) {
                Err(error) => report(error.code().into(), error.joint_id(), error.vertex_index(), error.to_string()),
                Ok(_) if sprite.is_some_and(|sprite| matches!(sprite.draw_mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled)) =>
                    report(SpriteSkinFaultCode::DrawModeConflict, None, None, "Skinned mesh overrides Sliced/Tiled draw mode".into()),
                Ok(_) => {}
            }
            if sprite.is_none() {
                report(SpriteSkinFaultCode::SpriteRendererMissing, None, None, "SpriteRenderer required for skinning source and sorting".into());
            }
        }
        me_base::sort::sort_unstable_by_key(&mut diagnostics, |d| (d.entity_stable_id, d.rig_guid, d.code, d.joint_id));
        let mut next = HashSet::new();
        for d in &diagnostics {
            let key = (d.entity_stable_id, d.rig_guid, d.code, d.joint_id);
            if !next.insert(key) || self.active.contains(&key) { continue; }
            if d.code.is_rig_fault() {
                if log_rig_faults {
                    tracing::error!(entity_stable_id = d.entity_stable_id, rig_guid = ?d.rig_guid, rig_path = %d.rig_path,
                        code = ?d.code, joint_id = ?d.joint_id, vertex_index = ?d.vertex_index, "{}", d.message);
                }
            } else {
                tracing::warn!(entity_stable_id = d.entity_stable_id, rig_guid = ?d.rig_guid, rig_path = %d.rig_path, code = ?d.code, "{}", d.message);
            }
        }
        self.active = next;
        self.diagnostics = diagnostics;
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize)]
pub enum SpriteSkinFaultCode { RigMissing, RigInvalid, InvalidWeights, SingularBindPose, SpriteRendererMissing, DrawModeConflict }

impl SpriteSkinFaultCode {
    pub fn is_rig_fault(self) -> bool { matches!(self, Self::RigMissing | Self::RigInvalid | Self::InvalidWeights | Self::SingularBindPose) }
}

impl From<SpriteRigFaultCode> for SpriteSkinFaultCode {
    fn from(value: SpriteRigFaultCode) -> Self {
        match value {
            SpriteRigFaultCode::RigMissing => Self::RigMissing,
            SpriteRigFaultCode::RigInvalid => Self::RigInvalid,
            SpriteRigFaultCode::InvalidWeights => Self::InvalidWeights,
            SpriteRigFaultCode::SingularBindPose => Self::SingularBindPose,
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct SpriteSkinDiagnostic {
    #[serde(skip)]
    pub entity: Entity,
    pub entity_stable_id: u64,
    pub rig_guid: Option<AssetGuid>,
    pub rig_path: String,
    pub code: SpriteSkinFaultCode,
    pub joint_id: Option<u32>,
    pub vertex_index: Option<usize>,
    pub message: String,
}

#[derive(Debug)]
pub struct ResolvedSpriteRig2D {
    asset: SpriteRig2DAsset,
    joint_indices: HashMap<u32, usize>,
    skeleton: Skeleton,
}

impl ResolvedSpriteRig2D {
    fn new(asset: SpriteRig2DAsset) -> Result<Self, SpriteRigError> {
        let joint_indices: HashMap<_, _> = asset.skeleton.joints.iter().enumerate().map(|(index, joint)| (joint.id, index)).collect();
        let inverse_binds = asset.skeleton.inverse_bind_matrices()?;
        let joints = asset.skeleton.joints.iter().zip(inverse_binds).map(|(joint, inverse_bind_matrix)| Joint {
            name: joint.name.clone(), parent: joint.parent_id.map(|id| joint_indices[&id]), inverse_bind_matrix, rest_pose: joint_pose(joint.bind_pose),
        }).collect();
        Ok(Self { asset, joint_indices, skeleton: Skeleton { joints } })
    }

    pub fn from_shared_part(asset: SpriteRig2DAsset) -> Result<Arc<Self>, SpriteRigError> {
        asset.validate()?;
        Self::new(asset).map(Arc::new)
    }

    /// Model-space pose shared by every member of a group.
    pub fn evaluate_pose(&self, pose: &SpriteSkinPose2D) -> SpriteSkinMatrices2D {
        let (poses, local): (Vec<_>, Vec<_>) = self.asset.skeleton.joints.iter().map(|joint| {
            let pose = pose.overrides.get(&joint.id).copied().filter(|pose| pose.is_finite()).unwrap_or(joint.bind_pose);
            (joint_pose(pose), pose)
        }).unzip();
        let mut matrices = SkinMatrices::default();
        matrices.evaluate(&self.skeleton, &poses);
        let palette = matrices.palette.iter().map(|entry| Mat4::from_cols_array_2d(&entry.cols)).collect();
        SpriteSkinMatrices2D { local, model_space: matrices.model_space, palette }
    }

    pub fn asset(&self) -> &SpriteRig2DAsset { &self.asset }
    pub fn joint_index(&self, joint_id: u32) -> Option<usize> { self.joint_indices.get(&joint_id).copied() }
}

/// Animation owns UnknownJointTrack. Unresolved rigs are diagnosed here and return None.
pub fn resolved_sprite_rig_2d(world: &World, entity: Entity) -> Option<&ResolvedSpriteRig2D> {
    let binding = world.get::<SpriteSkin2D>(entity).filter(|skin| skin.enabled)?;
    world.get_resource::<SpriteRigAssets2D>()?.resolve(binding).ok().map(Arc::as_ref)
}

fn joint_pose(pose: JointPose2D) -> JointPose {
    let [x, y] = pose.translation;
    let [sx, sy] = pose.scale;
    JointPose { translation: Vec3::new(x, y, 0.0), rotation: Quat::from_rotation_z(pose.rotation_deg.to_radians()), scale: Vec3::new(sx, sy, 1.0) }
}

#[derive(Clone, Debug)]
pub struct ExtractedSpriteSkin2D {
    pub rig: Arc<ResolvedSpriteRig2D>,
    pub pose: SpriteSkinPose2D,
    pub shared: Option<SharedSpriteSkinMatrices2D>,
}

#[derive(Debug)]
pub struct SpriteSkinMatrices2D {
    local: Vec<JointPose2D>,
    model_space: Vec<Mat4>,
    palette: Vec<Mat4>,
}

#[derive(Clone, Debug)]
pub struct SharedSpriteSkinMatrices2D {
    pub matrices: Arc<SpriteSkinMatrices2D>,
    pub bind_origin: [f32; 2],
}

/// One complete render selection. Removed on binding failure to draw the authored Sprite.
#[derive(Component, Clone, Debug)]
pub struct SharedSpriteDraw2D(pub ExtractedSpriteSkin2D);


#[derive(Clone, Copy, Debug)]
pub struct SpriteSkinVertex2D {
    pub local_position: Vec3,
    pub world_position: Vec3,
    pub uv_norm: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct SpriteSkinJoint2D {
    pub id: u32,
    pub parent_id: Option<u32>,
    pub pose: JointPose2D,
    /// Includes the Sprite flip and entity transform. Use to place Scene handles and direction rods.
    pub world_from_joint: Mat4,
}

#[derive(Clone, Debug)]
pub struct SpriteSkinEvaluation2D {
    pub rig: Arc<ResolvedSpriteRig2D>,
    pub texture: SpriteTexture,
    pub vertices: Vec<SpriteSkinVertex2D>,
    pub joints: Vec<SpriteSkinJoint2D>,
}

impl SpriteSkinEvaluation2D {
    pub fn indices(&self) -> &[u16] { &self.rig.asset().mesh.indices }

    pub fn clip_positions(&self, view_proj: Mat4) -> impl Iterator<Item = me_base::Vec4> + '_ {
        self.vertices.iter().map(move |vertex| view_proj * vertex.world_position.extend(1.0))
    }

    pub(crate) fn append_primitives(&self, sprite: &ExtractedSprite, view_proj: Mat4, capture_sources: bool, out: &mut Vec<OrderedPrimitive>) {
        let texture = self.texture;
        let source = texture.source_rect();
        let material = OrderedQuad::sprite([0.0, 0.0, 1.0, 1.0], texture.uv_rect(), sprite.color, texture.texture, texture.filter, None);
        let material = texture.isolate_sampling(material, source, source);
        let material = if capture_sources { material.with_debug_source(sprite.debug_source()) } else { material };
        let clip: Vec<_> = self.clip_positions(view_proj).collect();
        for indices in self.indices().chunks_exact(3) {
            let indices = [indices[0], indices[1], indices[2]].map(usize::from);
            if let Some(triangle) = ProjectedTriangle::new(material, indices.map(|i| clip[i]), indices.map(|i| self.vertices[i].uv_norm)) {
                out.push(OrderedPrimitive::Triangle(triangle));
            }
        }
    }
}

/// Binding-space position for a mesh point expressed in reference slice pixels.
pub fn sprite_skin_bind_position(texture: SpriteTexture, reference_size_px: [u32; 2], pos_px: Vec2) -> Vec3 {
    let [min, max] = texture.local_bounds(SpriteDrawMode::Simple, None);
    let uv = pos_px / Vec2::from_array(reference_size_px.map(|v| v as f32));
    (min + Vec2::new(uv.x, 1.0 - uv.y) * (max - min)).extend(0.0)
}

impl ExtractedSprite {
    /// Evaluate the shared mesh and joint geometry for the supplied Sprite region.
    pub fn evaluate_skin(&self, texture: SpriteTexture) -> Option<SpriteSkinEvaluation2D> {
        let skin = self.skin.as_ref()?;
        let rig = &skin.rig;
        let (independent, matrices, bind_origin);
        if let Some(shared) = &skin.shared {
            matrices = shared.matrices.as_ref();
            bind_origin = Vec2::from_array(shared.bind_origin);
        } else {
            independent = rig.evaluate_pose(&skin.pose);
            matrices = &independent;
            bind_origin = Vec2::ZERO;
        }
        let flip = Vec3::new(if self.flip_x { -1.0 } else { 1.0 }, if self.flip_y { -1.0 } else { 1.0 }, 1.0);
        let model = self.model * Mat4::from_scale(flip);
        let joints = rig.asset.skeleton.joints.iter().zip(&matrices.local).zip(&matrices.model_space).map(|((joint, &pose), &matrix)| SpriteSkinJoint2D {
            id: joint.id, parent_id: joint.parent_id, pose, world_from_joint: model * matrix,
        }).collect();
        let mesh = &rig.asset.mesh;
        let shared = skin.shared.is_some();
        let reference_size = if shared { texture.size() } else { mesh.reference_size_px };
        let reference = Vec2::from_array(reference_size.map(|v| v as f32));
        let vertices = mesh.vertices.iter().map(|vertex| {
            let position = Vec2::from_array(vertex.pos_px);
            let bind = sprite_skin_bind_position(texture, reference_size, position);
            let bind = if shared { bind + bind_origin.extend(0.0) } else { bind };
            let deformed = vertex.influences.iter().filter(|weight| weight.weight > 0.0).map(|weight| {
                matrices.palette[rig.joint_indices[&weight.joint_id]].transform_point3(bind) * weight.weight
            }).sum::<Vec3>();
            let uv_norm = if shared { (position / reference).to_array() } else { vertex.local_uv(reference_size) };
            SpriteSkinVertex2D { local_position: deformed * flip, world_position: model.transform_point3(deformed), uv_norm }
        }).collect();
        Some(SpriteSkinEvaluation2D { rig: Arc::clone(rig), texture, vertices, joints })
    }
}

impl SceneRenderer {
    /// Read the geometry used by world rendering. Evaluate after Sprite assets are bound.
    pub fn evaluate_sprite_skin(&self, scene: &ExtractedScene, entity: Entity) -> Option<SpriteSkinEvaluation2D> {
        let sprite = scene.sprites.iter().find(|sprite| sprite.entity == entity)?;
        sprite.evaluate_skin(sprite.texture(&self.frame_2d.sprites)?)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "sprite_ik_tests.rs"]
mod ik_tests;
