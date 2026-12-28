//! Shared 2D Sprite part selection, fixed-step queue and render publication.

use bevy_ecs::prelude::*;
use me_base::{JointPose2D, SpriteDrawMode};
use me_ecs::{ParentEntity, SceneRecordId};
use me_render::{SpriteRenderer, SpriteSkin2D, SpriteSkinPose2D, sprite_assets::SpriteReference};
use me_render::sprite_skin::{ExtractedSpriteSkin2D, ResolvedSpriteRig2D, SharedSpriteDraw2D, SharedSpriteSkeleton2D, SharedSpriteSkinMatrices2D, SpriteSkinMatrices2D};
use std::{collections::{BTreeMap, BTreeSet, HashMap, HashSet}, path::Path, sync::Arc};

mod assets;
pub(crate) mod references;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize)]
pub struct SpritePartSlot2D {
    pub group_root_id: u64,
    pub category_id: u32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize)]
pub struct SpritePartRequest2D {
    pub slot: SpritePartSlot2D,
    pub part_id: u32,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, serde::Serialize)]
pub enum SpritePartFault2D {
    GroupMissing,
    OutsideGroup,
    MixedBinding,
    SpriteMissing,
    DrawMode,
    DuplicateCategory,
    UnknownCategory,
    UnknownPart,
    MemberMissing,
    InvalidLibrary(String),
    InvalidSkeleton(String),
    BoneAssetMismatch,
    InvalidBindOrigin,
    InvalidMesh(String),
    InvalidWeights(String),
    MissingSlice(String),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, serde::Serialize)]
pub struct SpritePartBindingFault2D {
    pub member_id: u64,
    pub selection: SpritePartRequest2D,
    pub reason: SpritePartFault2D,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, serde::Serialize)]
pub struct SpritePartRejection2D {
    pub request: SpritePartRequest2D,
    pub reason: SpritePartFault2D,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpritePartStatus2D {
    pub member_id: u64,
    pub author_part_id: u32,
    pub active_part_id: Option<u32>,
    pub pending_part_id: Option<u32>,
    pub last_rejection: Option<SpritePartRejection2D>,
}

#[derive(Clone, Debug)]
pub struct SpritePartFrame2D {
    pub member: Entity,
    pub member_id: u64,
    pub part_id: u32,
    pub sprite: SpriteReference,
}

#[derive(Clone)]
struct Part {
    rig: Arc<ResolvedSpriteRig2D>,
    sprite: SpriteReference,
    bind_origin: [f32; 2],
}

type Parts = BTreeMap<u32, BTreeMap<u32, Result<Part, SpritePartFault2D>>>;

#[derive(Clone)]
struct Catalog {
    bind_poses: HashMap<u32, JointPose2D>,
    parts: Parts,
}

impl Catalog {
    fn part(&self, category: u32, id: u32) -> Result<&Part, SpritePartFault2D> {
        self.parts.get(&category).ok_or(SpritePartFault2D::UnknownCategory)?
            .get(&id).ok_or(SpritePartFault2D::UnknownPart)?.as_ref().map_err(Clone::clone)
    }
}

struct Group {
    root: Entity,
    catalog: Result<Arc<Catalog>, SpritePartFault2D>,
    matrices: Option<(SpriteSkinPose2D, Arc<SpriteSkinMatrices2D>)>,
    matrix_evaluations: u64,
}

struct Member {
    entity: Entity,
    id: u64,
    author: u32,
    fault: Option<SpritePartFault2D>,
}

#[derive(Resource, Default)]
pub struct SpritePartRuntime2D {
    groups: BTreeMap<u64, Group>,
    members: BTreeMap<SpritePartSlot2D, Member>,
    draws: Vec<Entity>,
    faults: Vec<SpritePartBindingFault2D>,
    queue: Vec<SpritePartRequest2D>,
    playing: bool,
    active: BTreeMap<SpritePartSlot2D, u32>,
    last_rejections: HashMap<SpritePartSlot2D, SpritePartRejection2D>,
    seen_rejections: HashSet<SpritePartRejection2D>,
    rejections: Vec<SpritePartRejection2D>,
}

#[derive(Default)]
pub(crate) struct PreparedSpriteParts2D(BTreeMap<SpritePartSlot2D, u32>);

impl SpritePartRuntime2D {
    /// Resolve authored bindings and usable parts from an Editor project or the Player's cooked root.
    pub fn load(world: &mut World, project: &Path) {
        Self::load_with(world, true, None, |bindings| assets::load(project, bindings));
    }

    /// Resolve the scene for Play before sampling or publishing F0.
    pub fn prepare(world: &mut World, project: &Path) {
        Self::load_with(world, false, None, |bindings| assets::load(project, bindings));
    }

    pub(crate) fn add_scene(world: &mut World, project: &Path, entities: &HashSet<Entity>) {
        Self::load_with(world, false, Some(entities), |bindings| assets::load(project, bindings));
    }

    pub(crate) fn remove_scene(world: &mut World, entities: &HashSet<Entity>) {
        let removed_ids: HashSet<_> = entities.iter().map(|&entity| crate::record_keys::record_id(world, entity)).collect();
        let Some(mut runtime) = world.get_resource_mut::<Self>() else { return; };
        runtime.groups.retain(|_, group| !entities.contains(&group.root));
        runtime.members.retain(|_, member| !entities.contains(&member.entity));
        let runtime = &mut *runtime;
        let live = |slot: &SpritePartSlot2D| runtime.groups.contains_key(&slot.group_root_id) && runtime.members.contains_key(slot);
        runtime.draws.retain(|entity| !entities.contains(entity));
        runtime.faults.retain(|fault| !removed_ids.contains(&fault.member_id));
        runtime.queue.retain(|request| live(&request.slot));
        runtime.active.retain(|slot, _| live(slot));
        runtime.last_rejections.retain(|slot, _| live(slot));
        runtime.seen_rejections.retain(|rejection| live(&rejection.request.slot));
        runtime.rejections.retain(|rejection| live(&rejection.request.slot));
    }

    /// Rebind the prepared catalogs to the entities of an isolated author preview.
    pub fn load_preview(world: &mut World, author: &World) {
        Self::load_with(world, false, None, |_| {
            author.get_resource::<Self>().into_iter().flat_map(|runtime| runtime.groups.values()).filter_map(|group| {
                let binding = author.get::<SharedSpriteSkeleton2D>(group.root)?;
                Some((binding.library_guid, group.catalog.clone()))
            }).collect()
        });
    }

    fn load_with(world: &mut World, publish_author: bool, added: Option<&HashSet<Entity>>, load_catalogs: impl FnOnce(Vec<SharedSpriteSkeleton2D>) -> assets::Catalogs) {
        let previous = world.remove_resource::<Self>();
        let mut runtime = if added.is_some() {
            previous.unwrap_or_else(|| Self { playing: true, ..Self::default() })
        } else {
            if let Some(previous) = previous {
                for member in previous.draws {
                    if let Ok(mut entity) = world.get_entity_mut(member) { entity.remove::<SharedSpriteDraw2D>(); }
                }
            }
            Self::default()
        };
        let roots: Vec<_> = world.query::<(Entity, &SceneRecordId, &SharedSpriteSkeleton2D)>().iter(world)
            .filter(|(entity, ..)| added.is_none_or(|added| added.contains(entity)))
            .map(|(entity, id, binding)| (entity, id.0, binding.clone())).collect();
        let catalogs = load_catalogs(roots.iter().map(|(_, _, binding)| binding.clone()).collect());
        for (root, id, binding) in roots {
            let catalog = catalogs.get(&binding.library_guid).cloned().unwrap_or_else(|| Err(SpritePartFault2D::InvalidLibrary("library was not resolved".into())));
            runtime.groups.insert(id, Group { root, catalog, matrices: None, matrix_evaluations: 0 });
        }
        let authored: Vec<_> = world.query::<(Entity, &SpriteSkin2D)>().iter(world).filter_map(|(entity, skin)| {
            if !skin.enabled || added.is_some_and(|added| !added.contains(&entity)) { return None; }
            let binding = skin.shared_member?;
            let slot = SpritePartSlot2D { group_root_id: binding.group_root_id, category_id: binding.category_id };
            Some((entity, binding, slot, runtime.validate_owner(world, entity, skin, slot)))
        }).collect();
        let mut slots = HashSet::new();
        let duplicates: HashSet<_> = authored.iter().filter_map(|(_, _, slot, owner)| owner.is_ok().then_some(*slot)).filter(|slot| !slots.insert(*slot)).collect();
        for (entity, binding, slot, owner) in authored {
            let id = crate::record_keys::record_id(world, entity);
            let author = binding.part_id;
            let unique = owner.is_ok() && !duplicates.contains(&slot);
            let result = owner.and_then(|()| Self::validate_sprite(world, entity, !unique))
                .and_then(|()| runtime.catalog(slot)?.part(slot.category_id, author).map(|_| ()));
            let fault = result.err();
            if let Some(reason) = &fault {
                runtime.faults.push(SpritePartBindingFault2D { member_id: id, selection: SpritePartRequest2D { slot, part_id: author }, reason: reason.clone() });
            }
            if unique { runtime.members.insert(slot, Member { entity, id, author, fault }); }
        }
        me_base::sort::sort_unstable_by_key(&mut runtime.faults, |fault| (fault.member_id, fault.selection.slot));
        if publish_author { runtime.publish(world, false); }
        world.insert_resource(runtime);
    }

    fn validate_owner(&self, world: &World, entity: Entity, skin: &SpriteSkin2D, slot: SpritePartSlot2D) -> Result<(), SpritePartFault2D> {
        use SpritePartFault2D::*;
        if skin.rig_guid.is_some() || !skin.rig_path.is_empty() { return Err(MixedBinding); }
        let group = self.groups.get(&slot.group_root_id).ok_or(GroupMissing)?;
        let parent = world.get::<ParentEntity>(entity).ok_or(OutsideGroup)?.0;
        if group.root == entity || references::ancestor(world, parent, slot.group_root_id) != Some(group.root) { return Err(OutsideGroup); }
        Ok(())
    }

    fn validate_sprite(world: &World, entity: Entity, duplicate: bool) -> Result<(), SpritePartFault2D> {
        use SpritePartFault2D::*;
        if duplicate { return Err(DuplicateCategory); }
        let sprite = world.get::<SpriteRenderer>(entity).ok_or(SpriteMissing)?;
        if sprite.draw_mode != SpriteDrawMode::Simple { return Err(DrawMode); }
        Ok(())
    }

    fn catalog(&self, slot: SpritePartSlot2D) -> Result<&Catalog, SpritePartFault2D> {
        self.groups.get(&slot.group_root_id).ok_or(SpritePartFault2D::GroupMissing)?.catalog.as_deref().map_err(Clone::clone)
    }

    pub fn is_empty(&self) -> bool { self.groups.is_empty() && self.members.is_empty() && self.faults.is_empty() }

    pub fn active_members(&self) -> impl Iterator<Item = Entity> + '_ {
        self.members.values().filter(|member| member.fault.is_none()).map(|member| member.entity)
    }

    pub fn binding_faults(&self) -> &[SpritePartBindingFault2D] { &self.faults }

    /// Valid source references for preloading all runtime-selectable parts.
    pub fn sprite_references(&self) -> BTreeSet<SpriteReference> {
        self.groups.values().filter_map(|group| group.catalog.as_ref().ok()).flat_map(|catalog| catalog.parts.values())
            .flat_map(|parts| parts.values()).filter_map(|part| part.as_ref().ok().map(|part| part.sprite.clone())).collect()
    }

    pub fn author_sprite_references(&self) -> BTreeSet<SpriteReference> {
        self.members.keys().filter_map(|&slot| self.frame(slot).map(|frame| frame.sprite)).collect()
    }

    /// Record a source that passed metadata checks but failed Player texture preparation.
    pub fn reject_unavailable_source(&mut self, reference: &SpriteReference, error: String) {
        for group in self.groups.values_mut() {
            let Ok(catalog) = &mut group.catalog else { continue };
            for part in Arc::make_mut(catalog).parts.values_mut().flat_map(BTreeMap::values_mut) {
                if part.as_ref().is_ok_and(|part| &part.sprite == reference) {
                    *part = Err(SpritePartFault2D::MissingSlice(error.clone()));
                }
            }
        }
    }

    pub fn status(&self, slot: SpritePartSlot2D) -> Option<SpritePartStatus2D> {
        let member = self.members.get(&slot)?;
        Some(SpritePartStatus2D { member_id: member.id, author_part_id: member.author, active_part_id: self.active_part(slot),
            pending_part_id: self.queue.iter().rev().find(|request| request.slot == slot).map(|request| request.part_id),
            last_rejection: self.last_rejections.get(&slot).cloned() })
    }

    pub fn frame(&self, slot: SpritePartSlot2D) -> Option<SpritePartFrame2D> {
        let member = self.members.get(&slot)?;
        let part_id = self.active_part(slot)?;
        let part = self.catalog(slot).ok()?.part(slot.category_id, part_id).ok()?;
        Some(SpritePartFrame2D { member: member.entity, member_id: member.id, part_id, sprite: part.sprite.clone() })
    }

    pub fn matrix_evaluations(&self, group_root_id: u64) -> Option<u64> {
        self.groups.get(&group_root_id).map(|group| group.matrix_evaluations)
    }

    pub fn rejections(&self) -> &[SpritePartRejection2D] { &self.rejections }

    /// Queue a request for the next fixed step. Also accepts requests during Pause.
    /// Returns false outside a prepared Play session.
    pub fn enqueue(world: &mut World, group_root_id: u64, category_id: u32, part_id: u32) -> bool {
        let Some(mut runtime) = world.get_resource_mut::<Self>().filter(|runtime| runtime.playing) else { return false };
        runtime.queue.push(SpritePartRequest2D { slot: SpritePartSlot2D { group_root_id, category_id }, part_id });
        true
    }

    fn active_part(&self, slot: SpritePartSlot2D) -> Option<u32> {
        let member = self.members.get(&slot)?;
        member.fault.is_none().then(|| self.active.get(&slot).copied().unwrap_or(member.author))
    }

    fn validate_request(&self, world: &World, request: SpritePartRequest2D) -> Result<(), SpritePartFault2D> {
        let slot = request.slot;
        self.catalog(slot)?.part(slot.category_id, request.part_id)?;
        let member = self.members.get(&slot).ok_or_else(|| {
            if self.faults.iter().any(|fault| fault.selection.slot == slot && fault.reason == SpritePartFault2D::DuplicateCategory) {
                SpritePartFault2D::DuplicateCategory
            } else {
                self.faults.iter().find(|fault| fault.selection.slot == slot).map_or(SpritePartFault2D::MemberMissing, |fault| fault.reason.clone())
            }
        })?;
        if let Some(fault) = &member.fault { return Err(fault.clone()); }
        let skin = world.get::<SpriteSkin2D>(member.entity).filter(|skin| skin.enabled).ok_or(SpritePartFault2D::MemberMissing)?;
        self.validate_owner(world, member.entity, skin, slot)?;
        Self::validate_sprite(world, member.entity, false)
    }

    pub(crate) fn take_step(world: &mut World) -> PreparedSpriteParts2D {
        if !world.contains_resource::<Self>() { return PreparedSpriteParts2D::default(); }
        world.resource_scope(|world, mut runtime: Mut<Self>| {
            let mut selected = BTreeMap::new();
            for request in std::mem::take(&mut runtime.queue) {
                match runtime.validate_request(world, request) {
                    Ok(()) => { selected.insert(request.slot, request.part_id); }
                    Err(reason) => {
                        let rejection = SpritePartRejection2D { request, reason };
                        runtime.last_rejections.insert(request.slot, rejection.clone());
                        if runtime.seen_rejections.insert(rejection.clone()) {
                            tracing::warn!(?rejection, "2D Sprite part request rejected");
                            runtime.rejections.push(rejection);
                        }
                    }
                }
            }
            selected.retain(|&slot, part| runtime.active_part(slot) != Some(*part));
            PreparedSpriteParts2D(selected)
        })
    }

    pub(crate) fn begin(world: &mut World) {
        if let Some(mut runtime) = world.get_resource_mut::<Self>() {
            runtime.playing = true;
            for group in runtime.groups.values_mut() {
                group.matrices = None;
                group.matrix_evaluations = 0;
            }
        }
    }

    pub(crate) fn stop(world: &mut World) {
        if let Some(mut runtime) = world.get_resource_mut::<Self>().filter(|runtime| runtime.playing) {
            runtime.playing = false;
            runtime.queue.clear();
            runtime.active.clear();
            runtime.last_rejections.clear();
            runtime.seen_rejections.clear();
            runtime.rejections.clear();
        } else { return; }
        Self::refresh_pose(world);
    }

    pub(crate) fn commit_step(world: &mut World, prepared: PreparedSpriteParts2D) {
        if world.contains_resource::<Self>() {
            world.resource_scope(|world, mut runtime: Mut<Self>| {
                runtime.active.extend(prepared.0);
                runtime.publish(world, true);
            });
        }
    }

    /// Refresh author preview geometry after applying a pose to an isolated preview world.
    pub fn refresh_pose(world: &mut World) {
        if world.contains_resource::<Self>() {
            world.resource_scope(|world, mut runtime: Mut<Self>| runtime.publish(world, false));
        }
    }

    pub(crate) fn group_bind_poses(world: &World, root: Entity) -> Option<&HashMap<u32, JointPose2D>> {
        let id = world.get::<SceneRecordId>(root)?.0;
        let group = world.get_resource::<Self>()?.groups.get(&id)?;
        Some(&group.catalog.as_ref().ok()?.bind_poses)
    }

    fn publish(&mut self, world: &mut World, fixed: bool) {
        let mut draws = Vec::new();
        let mut evaluated = HashSet::new();
        for (&slot, member) in &self.members {
            let Some(id) = self.active_part(slot) else { continue };
            let Some(group) = self.groups.get_mut(&slot.group_root_id) else { continue };
            let Some(part) = group.catalog.as_ref().ok().and_then(|catalog| catalog.part(slot.category_id, id).ok()) else { continue };
            // A group's first valid member updates the palette; every other member reuses its Arc.
            if evaluated.insert(slot.group_root_id) {
                let pose = world.get::<SpriteSkinPose2D>(group.root).cloned().unwrap_or_default();
                if fixed || group.matrices.as_ref().is_none_or(|(applied, _)| applied != &pose) {
                    let matrices = Arc::new(part.rig.evaluate_pose(&pose));
                    group.matrices = Some((pose, matrices));
                    group.matrix_evaluations += 1;
                }
            }
            let Some((_, matrices)) = &group.matrices else { continue };
            if let Ok(mut entity) = world.get_entity_mut(member.entity) {
                if entity.get::<SharedSpriteDraw2D>().is_none_or(|draw| !Arc::ptr_eq(&draw.0.rig, &part.rig)
                    || draw.0.shared.as_ref().is_none_or(|shared| !Arc::ptr_eq(&shared.matrices, matrices))) {
                    entity.insert(SharedSpriteDraw2D(ExtractedSpriteSkin2D { rig: part.rig.clone(), pose: SpriteSkinPose2D::default(),
                        shared: Some(SharedSpriteSkinMatrices2D { matrices: matrices.clone(), bind_origin: part.bind_origin }) }));
                }
                draws.push(member.entity);
            }
        }
        self.draws = draws;
    }
}

#[cfg(test)]
mod tests;
