//! Engine-side snapshot and write transaction used by both JavaScript backends.
//!
//! Extension points for new staged script operations:
//! - Add snapshot fields on `Snapshot` / `EntitySnapshot` below and populate in `Snapshot::capture_into`.
//! - Add a variant to `StagedOp` in `staging/ops.rs` and handle `target` / `commit` (or special-case in `staging/bridge.rs`).
//! - Add invocation staging helpers in `staging/invocation.rs` when shared by both JS backends.

use super::{CanvasGroupState, SortingGroupState, Entity, ScriptBodyMotion2D, ScriptFixedJoint2D, ScriptHingeJoint2D, ScriptImageFillState, ScriptHostAdapter, World};
use crate::runtime_api::{ScriptGameInput, ScriptInputSample};
use crate::scene_switch::SceneSessionValues;
use crate::{ScriptComponentType, ScriptFixedJoint3D, ScriptHingeJoint3D, physics_3d::RaycastScope};
use crate::canvas_sibling_order::{SiblingPosition, canvas_sibling_order_revision};
#[cfg(test)]
use crate::canvas_sibling_order::MoveSibling;
use me_app::Time;
use me_ecs::{HierarchyOrder, LocalTransform, ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, sibling_sort_key, bevy_ecs::system::SystemState};
mod bridge;
mod hierarchy;
mod invocation;
mod ops;
pub(crate) use bridge::{CommitOutcome, HostBridge};
pub(crate) use invocation::Invocation;
pub(super) use invocation::{canvas_point, flush_canvas_layout};
pub(crate) use ops::StagedOp;
use std::{cell::Cell, collections::HashMap, rc::Rc};
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ScriptTime {
    pub dt: f32,
    pub fixed_dt: f32,
    pub elapsed: f64,
    pub unscaled_dt: f32,
    pub unscaled_elapsed: f64,
    pub scale: f32,
    pub frame: u64,
}

impl Default for ScriptTime {
    fn default() -> Self { Self::from_clock(&Time::default()) }
}

impl ScriptTime {
    pub fn read(world: &World) -> Self { world.get_resource::<Time>().map_or_else(Self::default, Self::from_clock) }

    fn from_clock(time: &Time) -> Self {
        Self { dt: time.delta_seconds, fixed_dt: time.fixed_dt, elapsed: time.elapsed_seconds, frame: time.frame_count,
            unscaled_dt: time.unscaled_delta_seconds, unscaled_elapsed: time.unscaled_elapsed_seconds, scale: time.time_scale() }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct NamedEntity {
    entity: Entity,
    capture_order: Option<u32>,
}

#[derive(Default)]
#[cfg_attr(not(target_arch = "wasm32"), derive(PartialEq))]
pub(crate) struct Snapshot {
    canvas_coordinates: Option<crate::ScriptCanvasCoordinates>,
    pub(crate) nav_mesh: crate::navigation_api::NavMeshSnapshot,
    pub(super) render_texture_sizes: crate::RenderTextureSizes,
    pub(super) language: crate::localization_api::LanguageSnapshot,
    pub(super) localization_available: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) android_permissions: Option<crate::android_permission_api::AndroidPermissionRuntime>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) frame_pacing: Option<me_project::frame_pacing::ProjectFramePacing>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) quality: Option<me_project::quality_settings::ProjectQualitySettings>,
    names: HashMap<Rc<str>, Cell<NamedEntity>>,
    hierarchy: hierarchy::Hierarchy,
    pub(super) input: ScriptInputSample,
    pub(crate) entities: HashMap<Entity, EntitySnapshot>,
    world_index: usize,
    native_components: Option<HashMap<Entity, u32>>,
    sibling_revision: u64,
    pub(super) scene: Option<crate::ActiveRuntimeScene>,
    pub(super) additive_scene: Option<crate::ActiveRuntimeScene>,
    scene_tearing_down: bool,
    session_values: Option<SceneSessionValues>,
    pub(super) scene_error: Option<(String, String)>,
}

#[cfg_attr(not(target_arch = "wasm32"), derive(PartialEq))]
pub(crate) struct EntitySnapshot {
    pub(super) name: Option<Rc<str>>,
    pub(super) parent: Option<Entity>,
    pub(super) active_self: bool,
    pub(super) anchored_position: Option<[f32; 2]>,
    pub(super) fixed_rect: Option<crate::ScriptFixedRect>,
    pub(super) rect_rotation: Option<f32>,
    pub(crate) nav_agent: Option<crate::ScriptAgentStatus3D>,
    #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
    pub(crate) nav_agent_area_filter: Option<Box<me_nav::NavAreaFilter3D>>,
    pub(super) stable_id: Option<u64>,
    pub(super) drag_source: Option<crate::ScriptDragSourceState>,
    pub(super) drop_zone: Option<crate::ScriptDropZoneState>,
    pub(super) sorting_group: Option<SortingGroupState>,
    pub(super) canvas_group: Option<CanvasGroupState>,
    pub(super) image_fill: Option<ScriptImageFillState>,
    pub(super) image_color: Option<[f32; 4]>,
    pub(super) button_interactable: Option<bool>,
    pub(super) mesh_renderer_enabled: Option<bool>,
    pub(super) material_base_color: Option<[f32; 4]>,
    pub(super) text_color: Option<[f32; 4]>,
    pub(super) ui: Option<Box<crate::ScriptUiSnapshot>>,
    animation: Option<crate::ScriptAnimationRun>,
    pub(super) transform: Option<LocalTransform>,
    pub(super) text: Option<String>,
    pub(super) localizable: bool,
    pub(super) sprite_order: Option<i32>,
    pub(super) sprite_color: Option<[f32; 4]>,
    pub(super) slider_value: Option<f32>,
    pub(super) toggle_on: Option<bool>,
    pub(super) dropdown_value: Option<i32>,
    pub(super) body_motion: Option<ScriptBodyMotion2D>,
    pub(super) one_way_support: super::ScriptOneWaySupport2D,
    pub(super) body_mass_properties: Option<crate::ScriptBodyMassProperties2D>,
    pub(super) collision_mask_3d: Option<u32>,
    pub(super) fixed_joint: Option<Box<ScriptFixedJoint2D>>,
    pub(super) hinge_joint: Option<Box<ScriptHingeJoint2D>>,
    pub(super) distance_joint_2d: Option<Box<crate::ScriptDistanceJoint2D>>,
    pub(super) spring_joint_2d: Option<Box<crate::ScriptSpringJoint2D>>,
    pub(super) prismatic_joint_2d: Option<Box<crate::ScriptPrismaticJoint2D>>,
    pub(super) fixed_joint_3d: Option<Box<ScriptFixedJoint3D>>,
    pub(super) hinge_joint_3d: Option<Box<ScriptHingeJoint3D>>,
    pub(super) distance_joint_3d: Option<Box<crate::ScriptDistanceJoint3D>>,
    pub(super) spring_joint_3d: Option<Box<crate::ScriptSpringJoint3D>>,
    pub(super) prismatic_joint_3d: Option<Box<crate::ScriptPrismaticJoint3D>>,
    pub(super) configurable_joint_3d: Option<Box<crate::ScriptConfigurableJoint3D>>,
    pub(super) animator_state_3d: Option<Box<crate::ScriptAnimatorState3D>>,
    pub(super) canvas_size: Option<[f32; 2]>,
}

pub(super) struct NodeInfo<'a> {
    pub name: &'a str,
    pub parent: Option<Entity>,
    pub children: &'a [Entity],
    pub active: bool,
    pub has_text: bool,
    pub has_image: bool,
    pub image_color: Option<[f32; 4]>,
    pub text_color: Option<[f32; 4]>,
    pub animation: Option<crate::ScriptAnimationRun>,
}

impl Snapshot {
    pub(super) fn find_entity_by_name(&self, name: &str) -> Option<Entity> {
        self.names.get(name).map(|entry| entry.get().entity)
    }

    pub(super) fn node_info(&self, target: Entity) -> Option<NodeInfo<'_>> {
        let state = self.entities.get(&target)?;
        let hierarchy = self.hierarchy.index();
        Some(NodeInfo {
            name: state.name.as_deref().unwrap_or_default(),
            parent: state.parent.filter(|parent| self.entities.contains_key(parent)),
            children: hierarchy.children.get(&target).map_or(&[], Vec::as_slice),
            active: state.active_self,
            has_text: state.text.is_some(),
            has_image: state.image_fill.is_some(),
            image_color: state.image_color,
            text_color: state.text_color,
            animation: state.animation.filter(|_| self.is_active(target)),
        })
    }

    pub(super) fn sibling_position(&self, target: Entity) -> Option<SiblingPosition> {
        self.hierarchy.index().siblings.get(&target).copied()
    }

    pub(super) fn is_active(&self, target: Entity) -> bool {
        let mut current = Some(target);
        let mut hare = current;
        let parent = |entity| self.entities.get(&entity)?.parent;
        while let Some(entity) = current {
            // A missing starting entity is inactive. A missing ancestor ends the branch.
            let Some(state) = self.entities.get(&entity) else { return entity != target; };
            if !state.active_self { return false; }
            current = state.parent;
            hare = hare.and_then(parent).and_then(parent);
            if current.is_some() && current == hare { return false; }
        }
        true
    }
}

type CaptureQuery<'w, 's> = me_ecs::Query<'w, 's, (
    me_ecs::bevy_ecs::world::EntityRef<'w>,
    Option<&'w HierarchyOrder>,
    Option<&'w ParentEntity>,
    Option<&'w SceneActive>,
    Option<&'w LocalTransform>,
    Option<&'w SiblingIndex>,
    Option<&'w SiblingOrdinal>,
    Option<&'w crate::ScriptCanvasState>,
)>;

#[derive(Default)]
struct SnapshotScratch {
    query: Option<(me_ecs::bevy_ecs::world::WorldId, SystemState<CaptureQuery<'static, 'static>>)>,
    access: Vec<super::ScriptSnapshotAccess>,
}

impl Snapshot {
    fn clear_for_reuse(&mut self) {
        self.canvas_coordinates = None;
        self.nav_mesh = Default::default();
        self.render_texture_sizes = Default::default();
        self.language = Default::default();
        self.localization_available = false;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.android_permissions = None;
            self.frame_pacing = None;
            self.quality = None;
        }
        self.hierarchy.clear();
        self.input = Default::default();
        self.entities.clear();
        self.native_components = None;
        self.sibling_revision = 0;
        self.scene = None;
        self.additive_scene = None;
        self.scene_tearing_down = false;
        self.session_values = None;
        self.scene_error = None;
    }

    pub(super) fn capture(world: &mut World, adapter: &dyn ScriptHostAdapter) -> Self {
        let mut snapshot = Self::default();
        let mut scratch = SnapshotScratch::default();
        snapshot.capture_into(world, adapter, &mut scratch);
        // Reload callbacks run without a live world. Freeze presence for the
        // baseline check as well, without scanning components on ordinary frames.
        snapshot.native_components = Some(snapshot.entities.keys().filter_map(|&entity| {
            let mask = ScriptComponentType::ALL.iter().enumerate().fold(0, |mask, (index, &component)| {
                // Controller reads are live-only. Its field binding is checked separately before publication.
                if component != ScriptComponentType::CharacterController3D && adapter.has_native_component(world, entity, component) { mask | (1 << index) } else { mask }
            });
            (mask != 0).then_some((entity, mask))
        }).collect());
        snapshot
    }

    pub(super) fn matches_world(&self, tag: &str) -> bool { tag.parse::<usize>() == Ok(self.world_index) }

    pub(super) fn has_native_component(&self, scope: &RaycastScope, entity: Entity, component: ScriptComponentType) -> bool {
        if let Some(components) = &self.native_components {
            let Some(index) = ScriptComponentType::ALL.iter().position(|&kind| kind == component) else { return false; };
            return components.get(&entity).is_some_and(|&mask| mask & (1 << index) != 0);
        }
        self.entities.contains_key(&entity) && scope.read(|world, adapter| {
            world.get_entity(entity).is_ok() && adapter.has_native_component(world, entity, component)
        }).unwrap_or(false)
    }

    fn capture_into(&mut self, world: &mut World, adapter: &dyn ScriptHostAdapter, scratch: &mut SnapshotScratch) {
        use me_ecs::bevy_ecs::storage::SparseSetIndex;
        let world_id = world.id();
        self.world_index = world_id.sparse_set_index();
        if let Some((cached_id, _)) = &scratch.query && *cached_id != world_id {
            scratch.query = None;
        }
        let (_, state) = scratch.query.get_or_insert_with(|| (world_id, SystemState::new(world)));
        let query = state.get(world).expect("optional scene queries are available");
        self.input = world.get_resource::<ScriptGameInput>().map_or_else(ScriptInputSample::default, |input| input.sample().clone());
        self.canvas_coordinates = world.get_resource::<crate::ScriptCanvasCoordinates>().cloned();
        #[cfg(feature = "navigation")]
        {
            self.nav_mesh.meshes = adapter.navigation_meshes(world);
            self.nav_mesh.links = adapter.navigation_links_by_type(world);
        }
        self.render_texture_sizes = world.get_resource::<crate::RenderTextureSizes>().cloned().unwrap_or_default();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.android_permissions = world.get_resource::<crate::android_permission_api::AndroidPermissionRuntime>().cloned();
            self.frame_pacing = world.get_resource::<crate::frame_pacing_api::FramePacingRuntime>().map(|runtime| runtime.0);
            self.quality = world.get_resource::<crate::quality_api::QualityRuntime>().map(|runtime| runtime.0.clone());
        }
        if let Some(runtime) = world.get_resource::<crate::localization_api::LocalizationRuntime>() {
            self.language = runtime.snapshot();
            self.localization_available = true;
        }
        if let Some(queue) = world.get_resource::<crate::SceneSwitchQueue>() {
            self.scene = queue.scene_switching.then(|| queue.current.clone());
            self.additive_scene = queue.additive.clone();
            self.scene_tearing_down = queue.is_tearing_down();
            self.session_values = Some(queue.session_values.clone());
            self.scene_error = queue.last_error.as_ref().map(|error| (error.code.clone(), error.message.clone()));
        }
        let count = query.iter().len();
        self.hierarchy.reserve(count);
        self.entities.reserve(count);
        // Archetype ids are dense indices in this world. Derive hints anew
        // each capture so component additions, removals and scene swaps take
        // effect immediately. Host reads may still come from outside the ECS.
        scratch.access.clear();
        scratch.access.extend(world.archetypes().iter().map(|arch| {
            if arch.is_empty() { super::ScriptSnapshotAccess::ALL }
            else { adapter.snapshot_access(world, arch) }
        }));
        let read_body_mass = adapter.snapshot_may_have_body_mass_properties_2d(world);
        for (row, order, parent, active, transform, index, ordinal, canvas) in &query {
            let entity = row.id();
            let fields = scratch.access[row.archetype().id().index()];
            let is_canvas = fields.canvas && adapter.is_canvas(world, entity);
            let parent = parent.map(|parent| parent.0);
            self.hierarchy.record(entity, parent, sibling_sort_key(entity, index, ordinal), is_canvas, transform.is_some());
            let name = adapter.snapshot_entity_name(world, row).map(|name| {
                let order = order.map_or(u32::MAX, |order| order.0);
                let captured = NamedEntity { entity, capture_order: Some(order) };
                if let Some((shared, selected)) = self.names.get_key_value(name) {
                    let previous = selected.get();
                    if previous.capture_order.is_none_or(|previous_order| (order, entity.to_bits()) < (previous_order, previous.entity.to_bits())) {
                        selected.set(captured);
                    }
                    return Rc::clone(shared);
                }
                let shared = Rc::<str>::from(name);
                self.names.insert(Rc::clone(&shared), Cell::new(captured));
                shared
            });
            let image_fill = if fields.image { adapter.get_image_fill(world, entity) } else { None };
            let text = if fields.text { adapter.get_text(world, entity) } else { None };
            let fixed_rect = if fields.rect { adapter.get_fixed_rect(world, entity) } else { None };
            // Input registration is optional. Read geometry published by the Game view
            // for passive roots as well, without giving them a navigation policy.
            // A fixed design rect provides initial dimensions before the first layout.
            let canvas_size = if is_canvas {
                self.canvas_coordinates.as_ref()
                    .and_then(|layout| layout.rect(entity))
                    .map(|rect| [rect.local[2], rect.local[3]])
                    .or_else(|| canvas.and_then(|state| state.logical_size))
                    .or_else(|| fixed_rect.and_then(|rect| {
                        let [w, h, _, _] = rect.components();
                        (w > 0.0 && h > 0.0).then_some([w, h])
                    }))
            } else { None };
            self.entities.insert(entity, EntitySnapshot {
                name, parent, active_self: active.is_none_or(|flag| flag.0),
                anchored_position: if fields.rect { adapter.get_anchored_position(world, entity) } else { None },
                fixed_rect,
                rect_rotation: if fields.rect { adapter.get_rect_rotation(world, entity) } else { None },
                nav_agent: if fields.navigation { adapter.navigation_agent(world, entity) } else { None },
                #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
                nav_agent_area_filter: (if fields.navigation { adapter.navigation_agent_area_filter(world, entity) } else { None }).map(Box::new),
                stable_id: adapter.snapshot_entity_stable_id(world, row),
                drag_source: if fields.drag_source { adapter.get_drag_source(world, entity) } else { None },
                drop_zone: if fields.drop_zone { adapter.get_drop_zone(world, entity) } else { None },
                sorting_group: if fields.sorting_group { adapter.get_sorting_group(world, entity) } else { None },
                canvas_group: if fields.canvas_group { adapter.get_canvas_group(world, entity) } else { None },
                image_fill,
                image_color: image_fill.and_then(|_| adapter.get_image_color(world, entity)),
                button_interactable: if fields.button { adapter.get_button_interactable(world, entity) } else { None },
                mesh_renderer_enabled: if fields.mesh_renderer { adapter.get_mesh_renderer_enabled(world, entity) } else { None },
                material_base_color: if fields.mesh_renderer { adapter.get_material_base_color(world, entity) } else { None },
                animation: if fields.animation { adapter.get_animation_run(world, entity) } else { None },
                transform: transform.copied(),
                text: text.map(str::to_owned),
                text_color: text.and_then(|_| adapter.get_text_color(world, entity)),
                localizable: fields.text && adapter.supports_localization(world, entity),
                sprite_order: if fields.sprite { adapter.get_sprite_order(world, entity) } else { None },
                sprite_color: if fields.sprite { adapter.get_sprite_color(world, entity) } else { None },
                slider_value: if fields.slider { adapter.get_slider_value(world, entity) } else { None },
                toggle_on: if fields.toggle { adapter.get_toggle_on(world, entity) } else { None },
                dropdown_value: if fields.dropdown { adapter.get_dropdown_value(world, entity) } else { None },
                ui: if fields.rect || fields.image || fields.text || fields.slider || fields.toggle || fields.dropdown || fields.input_field || fields.progress_bar {
                    adapter.get_ui_snapshot(world, entity).map(Box::new)
                } else { None },
                body_motion: if fields.body_motion { adapter.get_body_motion_2d(world, entity) } else { None },
                one_way_support: if fields.one_way { adapter.one_way_support_2d(world, entity) } else { super::ScriptOneWaySupport2D::Unsupported },
                body_mass_properties: if read_body_mass { adapter.get_body_mass_properties_2d(world, entity) } else { None },
                collision_mask_3d: if fields.collision_mask { adapter.get_collision_mask_3d(world, entity) } else { None },
                fixed_joint: (if fields.fixed_joint { adapter.get_fixed_joint_2d(world, entity) } else { None }).map(Box::new),
                hinge_joint: (if fields.hinge_joint { adapter.get_hinge_joint_2d(world, entity) } else { None }).map(Box::new),
                distance_joint_2d: (if fields.distance_joint_2d { adapter.get_distance_joint_2d(world, entity) } else { None }).map(Box::new),
                spring_joint_2d: (if fields.spring_joint_2d { adapter.get_spring_joint_2d(world, entity) } else { None }).map(Box::new),
                prismatic_joint_2d: (if fields.prismatic_joint_2d { adapter.get_prismatic_joint_2d(world, entity) } else { None }).map(Box::new),
                fixed_joint_3d: (if fields.fixed_joint_3d { adapter.get_fixed_joint_3d(world, entity) } else { None }).map(Box::new),
                hinge_joint_3d: (if fields.hinge_joint_3d { adapter.get_hinge_joint_3d(world, entity) } else { None }).map(Box::new),
                distance_joint_3d: (if fields.distance_joint_3d { adapter.get_distance_joint_3d(world, entity) } else { None }).map(Box::new),
                spring_joint_3d: (if fields.spring_joint_3d { adapter.get_spring_joint_3d(world, entity) } else { None }).map(Box::new),
                prismatic_joint_3d: (if fields.prismatic_joint_3d { adapter.get_prismatic_joint_3d(world, entity) } else { None }).map(Box::new),
                configurable_joint_3d: (if fields.configurable_joint_3d { adapter.get_configurable_joint_3d(world, entity) } else { None }).map(Box::new),
                animator_state_3d: (if fields.animator_state_3d { adapter.get_animator_state_3d(world, entity) } else { None }).map(Box::new),
                canvas_size,
            });
        }
        // Keep the shared strings for the next capture and drop names no longer present.
        self.names.retain(|_, entry| entry.get_mut().capture_order.take().is_some());
        self.sibling_revision = canvas_sibling_order_revision(world);
    }
}

#[cfg(test)]
mod sibling_order_tests;
