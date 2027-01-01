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
            mesh: None,
            camera: None,
            dir_light: None,
            point_light: None,
            spot_light: None,
            sprite: None,
            rect_transform: None,
            ui_canvas: None,
            canvas_scaler: None,
            ui_image: None,
            ui_text: None,
            ui_shadow: None,
            ui_outline: None,
            ui_button: None,
            rigid_body_2d: None,
            collider_2d: None,
            tilemap_collider_2d: None,
            animation_player_2d: None,
            layout_group: None,
            layout_element: None,
            grid_2d: None,
            tilemap: None,
            ui_rect_mask_2d: None,
            ui_scroll_rect: None,
            ui_scrollbar: None,
            ui_input_field: None,
            ui_navigation: None,
            scripts: Vec::new(),
            scripts_next_slot_id: None,
            light_2d: None,
            shadow_caster_2d: None,
            particle_system_2d: None,
            particle_system_3d: None,
            content_size_fitter: None,
            ui_slider: None,
            ui_toggle: None,
            ui_toggle_group: None,
            ui_dropdown: None,
            ui_canvas_group: None,
            fixed_joint_2d: None,
            hinge_joint_2d: None,
            skinned_mesh_3d: None,
            sprite_skin_2d: None,
            camera_follow_2d: None,
            rigid_body_3d: None,
            collider_3d: None,
            fixed_joint_3d: None,
            hinge_joint_3d: None,
            audio_source: None,
            audio_listener: None,
            sprite_shape_2d: None,
            snapshot_record_id: None,
            prefab_link: None,
            ui_mask: None,
            sprite_mask_2d: None,
            ui_text_links: None,
            camera_stack_2d: None,
            aspect_ratio_fitter: None,
            lod_group: None,
            ui_text_overflow: None,
            composite_collider_2d: None,
            composite_member_2d: None,
            trail_renderer_2d: None,
            sorting_group: None,
            area_directional_force_2d: None,
            virtual_camera_2d: None,
            virtual_camera_rig_2d: None,
            shared_sprite_skeleton_2d: None,
            localized_text: None,
            camera_target_texture: None,
            ui_drag_source: None,
            ui_drop_zone: None,
            ui_virtual_list: None,
            line_renderer_2d: None,
            sprite_ik_2d: None,
            navmesh_surface_3d: None,
            nav_agent_3d: None,
            ui_event_trigger: None,
            surface_effector_2d: None,
            ui_raw_image: None,
            constant_force_2d: None,
            relative_joint_2d: None,
            buoyancy_effector_2d: None,
            navmesh_link_3d: None,
            one_way_platform_2d: None,
            one_way_platform_2d_source: None,
            timeline_player: None,
            animator_controller: None,
            collider_material_3d: None,
            physics_combine_3d: None,
            static_mesh_3d: None,
            prefab_audio_tracked: false,
            mesh_textures: None,
            collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None,
            collider_2d_material_path: String::new(),
            tilemap_collider_2d_material_path: String::new(),
            canvas_renderer: None,
            rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None,
            water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None,
            morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None,
            behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None,
            network_object_3d: None, network_transform_3d: None,
            render_target_layers_3d: None,
            post_process_volume_3d: None,
            distance_joint_2d: None,
            spring_joint_2d: None,
            prismatic_joint_2d: None,
            distance_joint_3d: None,
            spring_joint_3d: None,
            prismatic_joint_3d: None,
            configurable_joint_3d: None,
            ui_safe_area: None, ui_tooltip: None,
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
    extras: HashMap<usize, Box<EntityRecord>>,
    has_parents: bool,
    runtime_lightmap_meshes: Vec<(u64, crate::lightmap_bake::BakedLightmapRuntimeMesh3D)>,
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
                    extras: HashMap::new(),
                    has_parents: false,
                    runtime_lightmap_meshes: Vec::new(),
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
        let mut extras = HashMap::new();
        let mut runtime_ids = HashMap::with_capacity(order.len());
        let mut has_parents = false;
        let mut runtime_lightmap_meshes = Vec::new();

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
                has_parents |= record.parent_id.is_some();
                runtime_ids.insert(e.to_bits(), record.stable_id);
                let ordinal = base.len();
                base.push(BaseEntityRecord::from_entity_record(&record));
                extras.insert(ordinal, Box::new(record));
            } else {
                let er = world.entity(e);
                let local = er.get::<LocalTransform>().copied().unwrap_or_default();
                let stable_id = er.get::<SceneRecordId>().map_or(e.to_bits(), |id| id.0);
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
            .values()
            .find(|record| record.stable_id == stable_id)
            .map(Box::as_ref)
    }

    pub fn to_scene_asset(&self) -> SceneAsset {
        let entities = self
            .base
            .iter()
            .enumerate()
            .map(|(ordinal, base)| {
                self.extras
                    .get(&ordinal)
                    .map_or_else(|| base.to_entity_record(), |extra| (**extra).clone())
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
        let mut extra_entries: Vec<(usize, &EntityRecord)> = self
            .extras
            .iter()
            .map(|(&ordinal, rec)| (ordinal, rec.as_ref()))
            .collect();
        let mut extra_tilemaps: Vec<Option<me_ecs::tilemap::Tilemap>> = Vec::new();
        if !extra_entries.is_empty() {
            me_base::sort::sort_unstable_by_key(&mut extra_entries, |(ordinal, _)| *ordinal);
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
            for (ordinal, rec) in self.base.iter().enumerate() {
                if !self.extras.contains_key(&ordinal) {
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

        crate::hierarchy::update_hierarchy_order(world);
        Ok(id_map)
    }
}

struct BaseComponentIds {
    ids: [ComponentId; 13],
    len: usize,
}

impl BaseComponentIds {
    fn from_world(world: &World, local_id: ComponentId) -> Self {
        let components = world.components();
        let mut out = Self {
            ids: [local_id; 13],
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

fn clear_password_text_mirrors_map(extras: &mut HashMap<usize, Box<EntityRecord>>) {
    let mirrors: HashSet<(u64, String)> = extras
        .values()
        .filter_map(|record| {
            let input = record.ui_input_field.as_ref()?;
            if input.content_type != InputContentType::Password || input.text.is_empty() {
                return None;
            }
            let CanvasEntityBinding::Entity(target) = input.text_entity else {
                return None;
            };
            Some((target, input.text.clone()))
        })
        .collect();
    if mirrors.is_empty() {
        return;
    }
    for record in extras.values_mut() {
        if let Some(text) = record.ui_text.as_mut()
            && mirrors.contains(&(record.stable_id, text.text.clone()))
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
