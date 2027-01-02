//! Fast archetype-aware in-memory snapshot/restore for Play Mode.
//!
//! Stores compact `BaseEntityRecord` entries (~100 bytes each) for every authored scene entity
//! and materializes a full boxed `EntityRecord` only for entities whose archetype contains at
//! least one optional component beyond the base transform/metadata set.

use crate::animation_2d::AnimationRuntime2D;
use crate::format::{
    authored_scene_entity, particle_record_errors, resolve_record_bindings, snapshot_record,
    spawn_record_with_id, validate_line_renderers, EntityRecord, SCENE_SCHEMA_VERSION,
    SceneActive, SceneAsset, SceneFormatError, SceneLayer, SceneName, SceneRecordData,
    SceneStatic, SceneTag,
};
use crate::record_keys::{assign_document_ids, record_id};
use crate::{CanvasEntityBinding, InputContentType, TransientSceneEntity};
use bevy_ecs::component::ComponentId;
use bevy_ecs::prelude::*;
use me_base::{Quat, Vec3};
use me_ecs::{
    HierarchyDepth, HierarchyOrder, LocalTransform, ParentEntity, SceneRecordId, SiblingIndex,
    SiblingOrdinal, WorldTransform, sibling_sort_key,
};
use me_physics::{
    PhysicsSettings2D, PhysicsSettings3D, PhysicsWorld2D, PhysicsWorld3D, reset_physics_2d,
    reset_physics_3d, set_physics_settings_2d, set_physics_settings_3d,
};
use me_vfx::{reset_particle_simulation_2d, reset_particle_simulation_3d};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct BaseEntityRecord {
    pub stable_id: u64,
    pub name: String,
    pub tag: String,
    pub active: bool,
    pub layer: u8,
    pub is_static: bool,
    pub sibling_index: u32,
    pub parent_id: Option<u64>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl BaseEntityRecord {
    fn from_entity_record(record: &EntityRecord) -> Self {
        Self {
            stable_id: record.stable_id,
            name: record.name.clone(),
            tag: record.tag.clone(),
            active: record.active,
            layer: record.layer,
            is_static: record.is_static,
            sibling_index: record.sibling_index,
            parent_id: record.parent_id,
            translation: record.translation,
            rotation: record.rotation,
            scale: record.scale,
        }
    }

    pub fn to_entity_record(&self) -> EntityRecord {
        EntityRecord {
            stable_id: self.stable_id,
            name: self.name.clone(),
            tag: self.tag.clone(),
            active: self.active,
            layer: self.layer,
            is_static: self.is_static,
            parent_id: self.parent_id,
            sibling_index: self.sibling_index,
            translation: self.translation,
            rotation: self.rotation,
            scale: self.scale,
            ..EntityRecord::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlayWorldSnapshot {
    pub schema_version: u32,
    pub name: String,
    pub physics_2d: PhysicsSettings2D,
    pub physics_3d: PhysicsSettings3D,
    pub audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    base: Vec<BaseEntityRecord>,
    extras: Vec<(usize, Box<EntityRecord>)>,
    has_parents: bool,
    runtime_lightmap_meshes: Vec<(u64, crate::lightmap_bake::BakedLightmapRuntimeMesh3D)>,
    static_flags: HashMap<u64, crate::SceneStaticFlags>,
}

impl PlayWorldSnapshot {
    pub fn capture(world: &mut World, name: impl Into<String>) -> Self {
        Self::capture_with_runtime_ids(world, name).0
    }

    pub fn capture_with_runtime_ids(
        world: &mut World,
        name: impl Into<String>,
    ) -> (Self, HashMap<u64, u64>) {
        assign_document_ids(world);
        let name = name.into();
        let physics_2d = world
            .get_resource::<PhysicsSettings2D>()
            .copied()
            .unwrap_or_default();
        let physics_3d = world
            .get_resource::<PhysicsSettings3D>()
            .copied()
            .unwrap_or_default();
        let audio_startup_snapshot = world
            .get_resource::<crate::SceneStartupSnapshot>()
            .map(|snapshot| snapshot.0);

        let components = world.components();
        let Some(local_id) = components.component_id::<LocalTransform>() else {
            return (
                Self {
                    schema_version: SCENE_SCHEMA_VERSION,
                    name,
                    physics_2d,
                    physics_3d,
                    audio_startup_snapshot,
                    base: Vec::new(),
                    extras: Vec::new(),
                    has_parents: false,
                    runtime_lightmap_meshes: Vec::new(),
                    static_flags: HashMap::new(),
                },
                HashMap::new(),
            );
        };
        let transient_id = components.component_id::<TransientSceneEntity>();
        let sibling_id = components.component_id::<SiblingIndex>();
        let ordinal_id = components.component_id::<SiblingOrdinal>();
        let base_ids = BaseComponentIds::from_world(world, local_id);

        // Classify each archetype ONCE (O(archetypes), not O(entities)).
        let mut order: Vec<((u32, usize, u32), Entity, bool)> = Vec::new();
        let mut any_extra = false;
        for arch in world.archetypes().iter() {
            if arch.is_empty() || !arch.contains(local_id) {
                continue;
            }
            if transient_id.is_some_and(|id| arch.contains(id)) {
                continue;
            }
            let is_base = base_ids.is_base_only(arch.components());
            if !is_base {
                any_extra = true;
            }
            let has_sibling = sibling_id.is_some_and(|id| arch.contains(id));
            let has_ordinal = ordinal_id.is_some_and(|id| arch.contains(id));
            order.reserve(arch.len() as usize);
            for row in arch.entities() {
                let e = row.id();
                let key = if has_sibling || has_ordinal {
                    let er = world.entity(e);
                    let sibling = if has_sibling { er.get::<SiblingIndex>() } else { None };
                    let ordinal = if has_ordinal { er.get::<SiblingOrdinal>() } else { None };
                    sibling_sort_key(e, sibling, ordinal)
                } else {
                    sibling_sort_key(e, None, None)
                };
                order.push((key, e, !is_base));
            }
        }
        me_base::sort::sort_unstable_by_key(&mut order, |(key, _, _)| *key);

        let mut base = Vec::with_capacity(order.len());
        let mut extras: Vec<(usize, Box<EntityRecord>)> = Vec::new();
        let mut runtime_ids = HashMap::with_capacity(order.len());
        let mut has_parents = false;
        let mut runtime_lightmap_meshes = Vec::new();
        let mut static_flags = HashMap::new();

        let mut extra_query = any_extra
            .then(|| world.query_filtered::<SceneRecordData, Without<TransientSceneEntity>>());
        let live_parent =
            |parent| authored_scene_entity(world, parent).then(|| record_id(world, parent));

        for (key, e, has_extra) in order {
            if has_extra {
                let Some(row) = extra_query
                    .as_mut()
                    .and_then(|query| query.get(world, e).ok())
                else {
                    continue;
                };
                let (_, record) = snapshot_record(world, row, &record_id, live_parent);
                if let Some(&rt) = world.get::<crate::lightmap_bake::BakedLightmapRuntimeMesh3D>(e) {
                    runtime_lightmap_meshes.push((record.stable_id, rt));
                }
                if let Some(&flags) = world.get::<crate::SceneStaticFlags>(e) {
                    static_flags.insert(record.stable_id, flags);
                }
                has_parents |= record.parent_id.is_some();
                runtime_ids.insert(e.to_bits(), record.stable_id);
                let ordinal = base.len();
                base.push(BaseEntityRecord::from_entity_record(&record));
                extras.push((ordinal, Box::new(record)));
            } else {
                let er = world.entity(e);
                let local = er.get::<LocalTransform>().copied().unwrap_or_default();
                let stable_id = er.get::<SceneRecordId>().map_or(e.to_bits(), |id| id.0);
                if let Some(&flags) = er.get::<crate::SceneStaticFlags>() {
                    static_flags.insert(stable_id, flags);
                }
                let parent_id = er
                    .get::<ParentEntity>()
                    .and_then(|p| live_parent(p.0));
                has_parents |= parent_id.is_some();
                runtime_ids.insert(e.to_bits(), stable_id);
                base.push(BaseEntityRecord {
                    stable_id,
                    name: er
                        .get::<SceneName>()
                        .map(|s| s.0.clone())
                        .unwrap_or_else(|| format!("Entity_{}", e.index_u32())),
                    tag: er.get::<SceneTag>().map(|t| t.0.clone()).unwrap_or_default(),
                    active: er.get::<SceneActive>().is_none_or(|a| a.0),
                    layer: er.get::<SceneLayer>().map_or(0, |l| l.0),
                    is_static: er.get::<SceneStatic>().is_some_and(|s| s.0),
                    sibling_index: key.0,
                    parent_id,
                    translation: local.translation,
                    rotation: local.rotation,
                    scale: local.scale,
                });
            }
        }

        if !extras.is_empty() {
            clear_password_text_mirrors_map(&mut extras);
        }

        (
            Self {
                schema_version: SCENE_SCHEMA_VERSION,
                name,
                physics_2d,
                physics_3d,
                audio_startup_snapshot,
                base,
                extras,
                has_parents,
                runtime_lightmap_meshes,
                static_flags,
            },
            runtime_ids,
        )
    }

    pub fn entity_count(&self) -> usize {
        self.base.len()
    }

    pub fn has_extras(&self) -> bool {
        !self.extras.is_empty()
    }

    pub fn entity_record(&self, stable_id: u64) -> Option<&EntityRecord> {
        self.extras
            .iter()
            .find(|(_, record)| record.stable_id == stable_id)
            .map(|(_, record)| record.as_ref())
    }

    pub fn to_scene_asset(&self) -> SceneAsset {
        let mut extra_idx = 0usize;
        let entities = self
            .base
            .iter()
            .enumerate()
            .map(|(ordinal, base)| {
                if let Some((extra_ord, extra)) = self.extras.get(extra_idx)
                    && *extra_ord == ordinal
                {
                    extra_idx += 1;
                    (**extra).clone()
                } else {
                    base.to_entity_record()
                }
            })
            .collect();
        SceneAsset {
            schema_version: self.schema_version,
            name: self.name.clone(),
            physics_2d: self.physics_2d,
            physics_3d: self.physics_3d,
            audio_startup_snapshot: self.audio_startup_snapshot,
            entities,
        }
    }

    pub fn restore(&self, world: &mut World) -> HashMap<u64, Entity> {
        self.try_restore(world).unwrap_or_else(|err| {
            tracing::warn!(%err, "play world snapshot restore rejected");
            HashMap::new()
        })
    }

    pub fn try_restore(&self, world: &mut World) -> Result<HashMap<u64, Entity>, SceneFormatError> {
        let extra_entries: Vec<(usize, &EntityRecord)> = self
            .extras
            .iter()
            .map(|(ordinal, rec)| (*ordinal, rec.as_ref()))
            .collect();
        let mut extra_tilemaps: Vec<Option<me_ecs::tilemap::Tilemap>> = Vec::new();
        if !extra_entries.is_empty() {
            extra_tilemaps.reserve(extra_entries.len());
            for &(_, rec) in &extra_entries {
                validate_line_renderers(std::slice::from_ref(rec))?;
                let tilemap = rec
                    .tilemap
                    .as_ref()
                    .map(|map| {
                        map.to_component().map_err(|reason| SceneFormatError::InvalidTilemap {
                            entity: rec.stable_id,
                            reason,
                        })
                    })
                    .transpose()?;
                extra_tilemaps.push(tilemap);
            }
            for &(_, rec) in &extra_entries {
                for err in particle_record_errors(rec) {
                    tracing::warn!(%err, "invalid particle emitter retained for repair");
                }
            }
        }

        me_audio::stop_all_scene_voices(world);
        if let Some(snapshot) = self.audio_startup_snapshot {
            world.insert_resource(crate::SceneStartupSnapshot(snapshot));
        } else {
            world.remove_resource::<crate::SceneStartupSnapshot>();
        }
        AnimationRuntime2D::stop(world);
        reset_particle_simulation_2d(world);
        reset_particle_simulation_3d(world);
        crate::ai_runtime::clear_ai_runtime(world);
        crate::cloth_runtime::clear_cloth_softbody_runtime(world);
        crate::ragdoll_3d::clear_ragdoll_3d_runtime(world);
        crate::timeline_director::clear_timeline_path_cache(world);
        crate::net_runtime::clear_net_runtime(world);

        if world.components().component_id::<LocalTransform>().is_some() {
            let existing: Vec<Entity> = world
                .query_filtered::<Entity, With<LocalTransform>>()
                .iter(world)
                .collect();
            for e in existing {
                world.despawn(e);
            }
        }

        if world.contains_resource::<PhysicsWorld2D>() {
            reset_physics_2d(world, self.physics_2d);
        } else {
            set_physics_settings_2d(world, self.physics_2d);
            if let Some(mut time) = world.get_resource_mut::<me_app::Time>() {
                time.reset();
            }
        }
        if world.contains_resource::<PhysicsWorld3D>() {
            reset_physics_3d(world, self.physics_3d);
        } else {
            set_physics_settings_3d(world, self.physics_3d);
        }

        let mut id_map = HashMap::with_capacity(self.base.len());
        if self.extras.is_empty() {
            let bundles = self.base.iter().enumerate().map(|(ordinal, rec)| {
                (
                    SceneName(rec.name.clone()),
                    SceneTag(rec.tag.clone()),
                    SceneActive(rec.active),
                    SceneLayer(rec.layer),
                    SceneStatic(rec.is_static),
                    SiblingIndex(rec.sibling_index),
                    SiblingOrdinal(ordinal),
                    SceneRecordId(rec.stable_id),
                    LocalTransform::from_trs(
                        Vec3::from_array(rec.translation),
                        Quat::from_array(rec.rotation),
                        Vec3::from_array(rec.scale),
                    ),
                    WorldTransform::IDENTITY,
                )
            });
            for (rec, entity) in self.base.iter().zip(world.spawn_batch(bundles)) {
                id_map.insert(rec.stable_id, entity);
            }
        } else {
            let mut base_ids = Vec::with_capacity(self.base.len().saturating_sub(extra_entries.len()));
            let mut base_bundles = Vec::with_capacity(base_ids.capacity());
            let mut extra_idx = 0usize;
            for (ordinal, rec) in self.base.iter().enumerate() {
                if self.extras.get(extra_idx).is_some_and(|(o, _)| *o == ordinal) {
                    extra_idx += 1;
                    continue;
                }
                base_ids.push(rec.stable_id);
                base_bundles.push((
                    SceneName(rec.name.clone()),
                    SceneTag(rec.tag.clone()),
                    SceneActive(rec.active),
                    SceneLayer(rec.layer),
                    SceneStatic(rec.is_static),
                    SiblingIndex(rec.sibling_index),
                    SiblingOrdinal(ordinal),
                    SceneRecordId(rec.stable_id),
                    LocalTransform::from_trs(
                        Vec3::from_array(rec.translation),
                        Quat::from_array(rec.rotation),
                        Vec3::from_array(rec.scale),
                    ),
                    WorldTransform::IDENTITY,
                ));
            }
            if !base_bundles.is_empty() {
                for (stable_id, entity) in base_ids.into_iter().zip(world.spawn_batch(base_bundles)) {
                    id_map.insert(stable_id, entity);
                }
            }
            for ((ordinal, rec), tilemap) in extra_entries.iter().copied().zip(extra_tilemaps) {
                let entity = spawn_record_with_id(
                    world,
                    rec,
                    rec.sibling_index,
                    Some(ordinal),
                    None,
                    tilemap,
                    Some(SceneRecordId(rec.stable_id)),
                );
                id_map.insert(rec.stable_id, entity);
            }
        }

        if self.has_parents {
            let mut parent_batch = Vec::new();
            for rec in &self.base {
                if let Some(parent_id) = rec.parent_id
                    && let Some(&parent) = id_map.get(&parent_id)
                {
                    parent_batch.push((id_map[&rec.stable_id], ParentEntity(parent)));
                }
            }
            if !parent_batch.is_empty() {
                world.insert_batch(parent_batch);
            }
        }

        if !extra_entries.is_empty() {
            clear_password_text_mirrors_world(world, &extra_entries, &id_map);
            let extra_records = extra_entries.iter().map(|&(_, rec)| rec);
            resolve_record_bindings(world, extra_records, &id_map, None, None, None, false, false);
            if extra_entries.iter().any(|&(_, rec)| rec.prefab_link.is_some()) {
                let prefab_records: Vec<EntityRecord> = extra_entries
                    .iter()
                    .filter(|&&(_, rec)| rec.prefab_link.is_some())
                    .map(|&(_, rec)| rec.clone())
                    .collect();
                crate::prefab_instance::restore_prefab_links(world, &prefab_records, &id_map);
            }
        }

        if !self.runtime_lightmap_meshes.is_empty() {
            for &(stable_id, rt) in &self.runtime_lightmap_meshes {
                if let Some(&entity) = id_map.get(&stable_id)
                    && let Ok(mut em) = world.get_entity_mut(entity)
                {
                    if let Some(mut mr) = em.get_mut::<me_render::MeshRenderer>() {
                        mr.mesh_id = rt.lightmapped_mesh_id;
                    }
                    em.insert(rt);
                }
            }
        }

        if !self.static_flags.is_empty() {
            for (&stable_id, &flags) in &self.static_flags {
                if let Some(&entity) = id_map.get(&stable_id) {
                    world.entity_mut(entity).insert(flags);
                }
            }
        }

        crate::hierarchy::update_hierarchy_order(world);
        Ok(id_map)
    }
}

struct BaseComponentIds {
    ids: [ComponentId; 14],
    len: usize,
}

impl BaseComponentIds {
    fn from_world(world: &World, local_id: ComponentId) -> Self {
        let components = world.components();
        let mut out = Self {
            ids: [local_id; 14],
            len: 0,
        };
        let mut push = |id: Option<ComponentId>| {
            if let Some(id) = id {
                out.ids[out.len] = id;
                out.len += 1;
            }
        };
        push(Some(local_id));
        push(components.component_id::<SceneName>());
        push(components.component_id::<SceneTag>());
        push(components.component_id::<SceneActive>());
        push(components.component_id::<SceneLayer>());
        push(components.component_id::<SceneStatic>());
        push(components.component_id::<crate::SceneStaticFlags>());
        push(components.component_id::<SiblingIndex>());
        push(components.component_id::<SiblingOrdinal>());
        push(components.component_id::<SceneRecordId>());
        push(components.component_id::<WorldTransform>());
        push(components.component_id::<ParentEntity>());
        push(components.component_id::<HierarchyOrder>());
        push(components.component_id::<HierarchyDepth>());
        out
    }

    #[inline]
    fn is_base_only(&self, arch_components: &[ComponentId]) -> bool {
        let allowed = &self.ids[..self.len];
        arch_components.iter().all(|id| allowed.contains(id))
    }
}

fn clear_password_text_mirrors_map(extras: &mut [(usize, Box<EntityRecord>)]) {
    let mut mirrors: HashMap<u64, Vec<String>> = HashMap::new();
    for (_, record) in extras.iter() {
        let Some(input) = record.ui_input_field.as_ref() else { continue };
        if input.content_type != InputContentType::Password || input.text.is_empty() {
            continue;
        }
        if let CanvasEntityBinding::Entity(target) = input.text_entity {
            mirrors.entry(target).or_default().push(input.text.clone());
        }
    }
    if mirrors.is_empty() {
        return;
    }
    for (_, record) in extras.iter_mut() {
        if let Some(text) = record.ui_text.as_mut()
            && mirrors
                .get(&record.stable_id)
                .is_some_and(|list| list.iter().any(|s| s == &text.text))
        {
            text.text.clear();
        }
    }
}

fn clear_password_text_mirrors_world(
    world: &mut World,
    extra_entries: &[(usize, &EntityRecord)],
    id_map: &HashMap<u64, Entity>,
) {
    let mirrors: HashSet<(u64, &str)> = extra_entries
        .iter()
        .filter_map(|&(_, record)| {
            let input = record.ui_input_field.as_ref()?;
            if input.content_type != InputContentType::Password || input.text.is_empty() {
                return None;
            }
            let CanvasEntityBinding::Entity(target) = input.text_entity else {
                return None;
            };
            Some((target, input.text.as_str()))
        })
        .collect();
    if mirrors.is_empty() {
        return;
    }
    for &(_, record) in extra_entries {
        if let Some(text) = record.ui_text.as_ref()
            && mirrors.contains(&(record.stable_id, text.text.as_str()))
            && let Some(mut live) = world.get_mut::<crate::UiText>(id_map[&record.stable_id])
        {
            live.text.clear();
        }
    }
}
