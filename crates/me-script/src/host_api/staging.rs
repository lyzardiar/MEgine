//! Engine-side snapshot and write transaction used by both JavaScript backends.
use super::{CanvasControlCommand, CanvasGroupState, CanvasGroupWrite, SortingGroupState, SortingGroupWrite, Entity, ScriptBodyMotion2D, ScriptFixedJoint2D, ScriptHingeJoint2D, ScriptImageFillPatch, ScriptImageFillState, ScriptRuntimeCommand, ScriptHostAdapter, World};
use crate::{CanvasValueEvent, MAX_UI_CALLBACK_DEPTH, ScriptLogLevel, canvas_controls::CanvasDispatch, canvas_group::CanvasGroupLayoutChanged};
use crate::runtime_api::{CanvasLinkLayoutChanged, ScriptCanvasInputClaim, ScriptGameInput, ScriptInputSample};
use crate::scene_switch::SceneSessionValues;
use crate::{ScriptCanvasCoordinates, ScriptCanvasLayoutSource, ScriptComponentType, ScriptFixedJoint3D, ScriptHingeJoint3D, physics_3d::RaycastScope};
use crate::canvas_sibling_order::{MoveSibling, SiblingPosition, canvas_sibling_order_revision};
use me_app::Time;
use me_ecs::{HierarchyOrder, LocalTransform, ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, sibling_sort_key, bevy_ecs::system::SystemState};
mod hierarchy;
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, rc::Rc};
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct ScriptTime {
    pub dt: f32,
    pub fixed_dt: f32,
    pub elapsed: f64,
    pub frame: u64,
}

impl ScriptTime {
    pub fn read(world: &World) -> Self {
        world.get_resource::<Time>().map_or_else(Self::default, |time| Self {
            dt: time.delta_seconds, fixed_dt: time.fixed_dt, elapsed: time.elapsed_seconds, frame: time.frame_count,
        })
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
    names: HashMap<Rc<str>, Cell<NamedEntity>>,
    hierarchy: hierarchy::Hierarchy,
    pub(super) input: ScriptInputSample,
    pub(crate) entities: HashMap<Entity, EntitySnapshot>,
    world_index: usize,
    native_components: Option<HashMap<Entity, u16>>,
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
    pub(super) stable_id: Option<u64>,
    pub(super) drag_source: Option<crate::ScriptDragSourceState>,
    pub(super) drop_zone: Option<crate::ScriptDropZoneState>,
    pub(super) sorting_group: Option<SortingGroupState>,
    pub(super) canvas_group: Option<CanvasGroupState>,
    pub(super) image_fill: Option<ScriptImageFillState>,
    image_color: Option<[f32; 4]>,
    text_color: Option<[f32; 4]>,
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
    pub(super) fixed_joint_3d: Option<Box<ScriptFixedJoint3D>>,
    pub(super) hinge_joint_3d: Option<Box<ScriptHingeJoint3D>>,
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
            self.nav_mesh.0 = adapter.navigation_mesh(world);
            self.nav_mesh.1 = adapter.navigation_links(world);
        }
        self.render_texture_sizes = world.get_resource::<crate::RenderTextureSizes>().cloned().unwrap_or_default();
        if let Some(runtime) = world.get_resource::<crate::localization_api::LocalizationRuntime>() {
            self.language = runtime.snapshot();
            self.localization_available = true;
        }
        if let Some(queue) = world.get_resource::<crate::SceneSwitchQueue>() {
            self.scene = Some(queue.current.clone());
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
                stable_id: adapter.snapshot_entity_stable_id(world, row),
                drag_source: if fields.drag_source { adapter.get_drag_source(world, entity) } else { None },
                drop_zone: if fields.drop_zone { adapter.get_drop_zone(world, entity) } else { None },
                sorting_group: if fields.sorting_group { adapter.get_sorting_group(world, entity) } else { None },
                canvas_group: if fields.canvas_group { adapter.get_canvas_group(world, entity) } else { None },
                image_fill,
                image_color: image_fill.and_then(|_| adapter.get_image_color(world, entity)),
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
                body_motion: if fields.body_motion { adapter.get_body_motion_2d(world, entity) } else { None },
                one_way_support: if fields.one_way { adapter.one_way_support_2d(world, entity) } else { super::ScriptOneWaySupport2D::Unsupported },
                body_mass_properties: if read_body_mass { adapter.get_body_mass_properties_2d(world, entity) } else { None },
                collision_mask_3d: if fields.collision_mask { adapter.get_collision_mask_3d(world, entity) } else { None },
                fixed_joint: (if fields.fixed_joint { adapter.get_fixed_joint_2d(world, entity) } else { None }).map(Box::new),
                hinge_joint: (if fields.hinge_joint { adapter.get_hinge_joint_2d(world, entity) } else { None }).map(Box::new),
                fixed_joint_3d: (if fields.fixed_joint_3d { adapter.get_fixed_joint_3d(world, entity) } else { None }).map(Box::new),
                hinge_joint_3d: (if fields.hinge_joint_3d { adapter.get_hinge_joint_3d(world, entity) } else { None }).map(Box::new),
                canvas_size,
            });
        }
        // Keep the shared strings for the next capture and drop names no longer present.
        self.names.retain(|_, entry| entry.get_mut().capture_order.take().is_some());
        self.sibling_revision = canvas_sibling_order_revision(world);
    }
}

pub(crate) enum StagedOp {
    Mail(crate::mailbox::Command),
    EmitParticles2D(Entity, me_vfx::ParticleScriptEmitTarget2D, u32),
    ParticlePlayback3D(Entity, me_vfx::ParticlePlayback3D),
    ResizeRenderTexture(crate::RenderTextureIdentifier, [u32; 2]),
    Locale(String),
    LocalizationDiagnostic(Box<crate::localization_api::Resolution>),
    LocalizedText(Entity, crate::localization_api::BindingWrite),
    SortingGroup(Entity, SortingGroupWrite),
    CanvasGroup(Entity, CanvasGroupWrite),
    MoveSibling(MoveSibling),
    CanvasDrag(Entity, crate::ScriptCanvasDragWrite),
    ImageFill(Entity, ScriptImageFillPatch),
    Position(Entity, [f32; 3]),
    AnchoredPosition(Entity, [f32; 2]),
    FixedRect(Entity, crate::ScriptFixedRect),
    RectRotation(Entity, f32),
    Transform(Entity, LocalTransform),
    Text(Entity, String),
    SpriteOrder(Entity, i32),
    SpriteColor(Entity, [f32; 4]),
    Active(Entity, bool),
    Canvas(Entity, CanvasControlCommand, bool),
    #[cfg(not(target_arch = "wasm32"))]
    VirtualList(Entity, crate::virtual_list_api::VirtualListCommand),
    ScrollRect(crate::ScriptScrollRectBinding, [f64; 2]),
    Runtime(Entity, ScriptRuntimeCommand),
    Audio(crate::ScriptAudioCommand),
    #[cfg(target_arch = "wasm32")]
    WebOneShot2D(Entity, f32),
    RequestSceneSwitch(crate::SceneSwitchTarget),
    SceneSession(SceneSessionValues),
    #[cfg(not(target_arch = "wasm32"))]
    RuntimeEntity(super::runtime_entities::RuntimeEntityCommand),
}

impl StagedOp {
    pub(super) fn target(&self) -> Option<Entity> {
        match self {
            Self::MoveSibling(command) => Some(command.target),
            #[cfg(not(target_arch = "wasm32"))]
            Self::VirtualList(entity, _) => Some(*entity),
            Self::ScrollRect(binding, _) => Some(binding.owner),
            Self::AnchoredPosition(entity, _) | Self::FixedRect(entity, _) | Self::RectRotation(entity, _) => Some(*entity),
            Self::LocalizedText(entity, _) | Self::SortingGroup(entity, _) | Self::CanvasGroup(entity, _) | Self::CanvasDrag(entity, _) | Self::ImageFill(entity, _) | Self::Position(entity, _) | Self::Transform(entity, _) | Self::Text(entity, _)
            | Self::SpriteOrder(entity, _) | Self::SpriteColor(entity, _) | Self::Active(entity, _) | Self::Canvas(entity, _, _) | Self::Runtime(entity, _)
            | Self::EmitParticles2D(entity, ..) | Self::ParticlePlayback3D(entity, _) => Some(*entity),
            Self::Audio(_) | Self::Mail(_) => None,
            #[cfg(not(target_arch = "wasm32"))]
            Self::RuntimeEntity(_) => None,
            #[cfg(target_arch = "wasm32")]
            Self::WebOneShot2D(..) => None,
            Self::SceneSession(_) | Self::RequestSceneSwitch(_) | Self::Locale(_) | Self::LocalizationDiagnostic(_) | Self::ResizeRenderTexture(..) => None,
        }
    }

    pub(super) fn commit(self, world: &mut World, adapter: &dyn ScriptHostAdapter, snapshot: Option<&mut EntitySnapshot>, layout_changed: Option<&mut bool>) -> bool {
        match self {
            Self::Mail(command) => {
                if let Some(mut mailbox) = world.get_resource_mut::<crate::mailbox::Mailbox>() { mailbox.commit(command); }
            }
            Self::EmitParticles2D(entity, target, count) => adapter.commit_particle_emit_2d(world, entity, target, count),
            Self::ParticlePlayback3D(entity, command) => me_vfx::queue_particle_playback_3d(world, entity, command),
            Self::MoveSibling(_) => unreachable!("sibling moves update the host snapshot and Canvas layout together"),
            Self::LocalizationDiagnostic(result) => {
                if let Some(mut runtime) = world.get_resource_mut::<crate::localization_api::LocalizationRuntime>() { runtime.warn(&result); }
            }
            Self::Locale(_) => unreachable!("locale writes update the callback snapshot"),
            Self::SceneSession(_) => unreachable!("scene session writes update the callback snapshot"),
            #[cfg(not(target_arch = "wasm32"))]
            Self::RuntimeEntity(command) => world.resource_mut::<super::runtime_entities::RuntimeEntityQueue>().operations.push(command),
            Self::LocalizedText(entity, write) => {
                if adapter.apply_localized_text(world, entity, write) && let Some(changed) = layout_changed { *changed = true; }
            }
            Self::Audio(command) => adapter.apply_audio_command(world, command),
            #[cfg(target_arch = "wasm32")]
            Self::WebOneShot2D(entity, volume_scale) => adapter.apply_web_one_shot_2d(world, entity, volume_scale),
            Self::RequestSceneSwitch(address) => {
                if let Some(mut queue) = world.get_resource_mut::<crate::SceneSwitchQueue>() { queue.request(address); }
            }
            Self::SortingGroup(entity, write) => {
                if adapter.apply_sorting_group(world, entity, write) != Some(false) && let Some(snapshot) = snapshot {
                    snapshot.sorting_group = adapter.get_sorting_group(world, entity);
                }
            }
            Self::CanvasGroup(..) => unreachable!("CanvasGroup writes need the full commit outcome"),
            Self::CanvasDrag(entity, write) => {
                if adapter.apply_canvas_drag(world, entity, write) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot {
                        snapshot.drag_source = adapter.get_drag_source(world, entity);
                        snapshot.drop_zone = adapter.get_drop_zone(world, entity);
                    }
                }
            }
            Self::ImageFill(entity, patch) => {
                if adapter.apply_image_fill(world, entity, patch) == Some(true) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.image_fill = adapter.get_image_fill(world, entity); }
                }
            }
            Self::AnchoredPosition(entity, position) => {
                if adapter.set_anchored_position(world, entity, position) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.anchored_position = Some(position); }
                }
            }
            Self::FixedRect(entity, value) => {
                if adapter.set_fixed_rect(world, entity, value) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.fixed_rect = Some(value); }
                }
            }
            Self::RectRotation(entity, degrees) => {
                if adapter.set_rect_rotation(world, entity, degrees) {
                    if let Some(changed) = layout_changed { *changed = true; }
                    if let Some(snapshot) = snapshot { snapshot.rect_rotation = Some(degrees); }
                }
            }
            Self::Position(entity, position) => {
                if let Some(mut transform) = world.get_mut::<LocalTransform>(entity) {
                    if let Some(changed) = layout_changed { *changed |= transform.translation != position; }
                    transform.translation = position;
                    if let Some(snapshot) = snapshot { snapshot.transform = Some(*transform); }
                }
            }
            Self::Transform(entity, value) => {
                if let Some(mut transform) = world.get_mut::<LocalTransform>(entity) {
                    if let Some(changed) = layout_changed { *changed |= *transform != value; }
                    *transform = value;
                    if let Some(snapshot) = snapshot { snapshot.transform = Some(value); }
                }
            }
            Self::Text(entity, value) => {
                let before = layout_changed.as_ref().and_then(|_| adapter.get_text(world, entity)).map(str::to_owned);
                let was_localized = layout_changed.is_some() && adapter.localization_enabled(world, entity);
                adapter.set_text(world, entity, value);
                if snapshot.is_some() || layout_changed.is_some() {
                    let text = adapter.get_text(world, entity);
                    if let Some(changed) = layout_changed { *changed |= was_localized || before.as_deref() != text; }
                    if let Some(snapshot) = snapshot { snapshot.text = text.map(str::to_owned); }
                }
            }
            Self::SpriteOrder(entity, value) => {
                adapter.set_sprite_order(world, entity, value);
                if let Some(snapshot) = snapshot { snapshot.sprite_order = adapter.get_sprite_order(world, entity); }
            }
            Self::SpriteColor(entity, value) => {
                adapter.set_sprite_color(world, entity, value);
                if let Some(snapshot) = snapshot { snapshot.sprite_color = adapter.get_sprite_color(world, entity); }
            }
            Self::Runtime(entity, command) => match command {
                ScriptRuntimeCommand::PointerLock(enabled) => {
                    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { input.pointer_lock = enabled; }
                }
                ScriptRuntimeCommand::ConsumeCanvasInput => {
                    if let Some(mut claim) = world.get_resource_mut::<ScriptCanvasInputClaim>() { claim.0 = true; }
                }
                command @ ScriptRuntimeCommand::Joint3D(joint) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        if joint.is_fixed() { snapshot.fixed_joint_3d = adapter.get_fixed_joint_3d(world, entity).map(Box::new); }
                        else { snapshot.hinge_joint_3d = adapter.get_hinge_joint_3d(world, entity).map(Box::new); }
                    }
                }
                #[cfg(feature = "navigation")]
                command @ (ScriptRuntimeCommand::SetAgentDestination3D { .. } | ScriptRuntimeCommand::StopAgent3D) => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot { snapshot.nav_agent = adapter.navigation_agent(world, entity); }
                }
                #[cfg(not(feature = "navigation"))]
                command @ ScriptRuntimeCommand::StopAgent3D => {
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot { snapshot.nav_agent = adapter.navigation_agent(world, entity); }
                }
                command => {
                    use ScriptRuntimeCommand::*;
                    let refresh_motion = matches!(command, BodyVelocity2D(_) | BodyFrozen2D(_));
                    let refresh_fixed = matches!(command, FixedJointEnabled(_) | FixedJointConnectedBody(_));
                    let refresh_mask = matches!(command, CollisionMask3D(_));
                    let refresh_image_color = matches!(command, ImageColor(_));
                    let refresh_text_color = matches!(command, TextColor(_));
                    let refresh_animation = matches!(command, ReplayAnimation | ReplayAnimationTracked(_));
                    let refresh_hinge = matches!(command, HingeJointEnabled(_) | HingeJointLimits { .. } | HingeJointMotor { .. });
                    // The adapter has no change query for these commands. Refresh conservatively.
                    if let Some(changed) = layout_changed {
                        *changed |= matches!(command, ButtonInteractable(_) | TextColor(_) | ImageColor(_) | ImageSprite(_) | GridColumns(_) | GridSpacing(_) | CanvasInputEnabled(_) | CanvasModal(_) | CanvasFocus(_));
                    }
                    adapter.apply_runtime_command(world, entity, command);
                    if let Some(snapshot) = snapshot {
                        if refresh_mask { snapshot.collision_mask_3d = adapter.get_collision_mask_3d(world, entity); }
                        if refresh_image_color { snapshot.image_color = adapter.get_image_color(world, entity); }
                        if refresh_text_color { snapshot.text_color = adapter.get_text_color(world, entity); }
                        if refresh_animation { snapshot.animation = adapter.get_animation_run(world, entity); }
                        if refresh_motion { snapshot.body_motion = adapter.get_body_motion_2d(world, entity); }
                        if refresh_fixed { snapshot.fixed_joint = adapter.get_fixed_joint_2d(world, entity).map(Box::new); }
                        if refresh_hinge { snapshot.hinge_joint = adapter.get_hinge_joint_2d(world, entity).map(Box::new); }
                    }
                }
            },
            Self::ScrollRect(binding, value) => {
                let changed = world.get_resource::<ScriptCanvasLayoutSource>().cloned()
                    .is_some_and(|source| source.commit_scroll(world, binding, value));
                if let Some(layout_changed) = layout_changed { *layout_changed |= changed; }
            }
            Self::Canvas(..) => unreachable!("canvas writes need the full snapshot and event queue"),
            #[cfg(not(target_arch = "wasm32"))]
            Self::VirtualList(..) => unreachable!("virtual list writes need the Canvas callback cause"),
            Self::ResizeRenderTexture(target, size) => world.get_resource_or_init::<crate::RenderTextureResizes>().0.push((target, size)),
            Self::Active(entity, value) => {
                if let Ok(mut target) = world.get_entity_mut(entity) {
                    if let Some(mut active) = target.get_mut::<SceneActive>() {
                        if active.0 == value { return false; }
                        active.0 = value;
                    } else if value {
                        return false;
                    } else {
                        target.insert(SceneActive(value));
                    }
                    if !value { adapter.entity_deactivated(world, entity); }
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod sibling_order_tests;

pub(crate) struct Invocation {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) audio_owner: std::sync::Weak<()>,
    staged_session: Option<usize>,
    pub(super) staged_particle_emits: usize,
    #[cfg(target_arch = "wasm32")]
    pub(super) staged_web_one_shots: usize,
    pub(crate) token: u32,
    pub(crate) entity: Option<Entity>,
    pub(super) mail_slot: Option<crate::lifecycle::SlotKey>,
    pub(crate) assets: crate::asset_reads::Transaction,
    pub(crate) snapshot: Rc<Snapshot>,
    canvas_coordinates: Option<ScriptCanvasCoordinates>,
    pub(crate) ops: Vec<StagedOp>,
    pub(crate) invalid: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) virtual_list_keys: HashMap<Entity, HashSet<String>>,
    pub(super) actions: super::actions::ActionTransaction,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) reload: Option<super::reload::ReloadAccess>,
    pub logs: Vec<(ScriptLogLevel, String)>,
}

impl Invocation {
    pub fn invalid(&self) -> Option<&str> { self.invalid.as_deref() }
    pub fn operation_count(&self) -> usize { self.ops.len() }

    fn scene_values(&self) -> Option<&SceneSessionValues> {
        if let Some(StagedOp::SceneSession(values)) = self.staged_session.and_then(|index| self.ops.get(index)) {
            return Some(values);
        }
        self.snapshot.session_values.as_ref()
    }

    pub(super) fn scene_value(&self, key: &str) -> Option<&str> {
        self.scene_values()?.get(key)
    }

    pub(super) fn set_scene_value(&mut self, key: &str, value: Option<&str>) -> bool {
        self.edit_scene_values(|values| values.set(key, value))
    }

    pub(super) fn local_value(&self, key: &str) -> Option<&str> {
        self.scene_values()?.local.get(key)
    }

    pub(super) fn local_keys(&self) -> Vec<String> {
        self.scene_values().map(|values| values.local.keys()).unwrap_or_default()
    }

    pub(super) fn set_local_value(&mut self, key: &str, value: Option<&str>) -> bool {
        self.edit_scene_values(|values| values.local.set(key, value))
    }

    pub(super) fn clear_local_values(&mut self) -> bool {
        self.edit_scene_values(|values| { values.local.clear(); true })
    }

    fn edit_scene_values(&mut self, change: impl FnOnce(&mut SceneSessionValues) -> bool) -> bool {
        if self.snapshot.scene_tearing_down { return false; }
        #[cfg(not(target_arch = "wasm32"))]
        if self.reload.is_some() { return false; }
        if let Some(StagedOp::SceneSession(values)) = self.staged_session.and_then(|index| self.ops.get_mut(index)) {
            return change(values);
        }
        let Some(mut values) = self.snapshot.session_values.clone() else { return false; };
        if !change(&mut values) { return false; }
        self.staged_session = Some(self.ops.len());
        self.ops.push(StagedOp::SceneSession(values));
        true
    }

    pub(super) fn canvas_geometry(&self, target: Option<Entity>) -> Option<(Entity, ScriptCanvasCoordinates)> {
        let entity = target.filter(|entity| self.snapshot.entities.contains_key(entity))?;
        Some((entity, self.canvas_coordinates.clone()?))
    }

    pub(super) fn scroll_rect(&self, scope: &RaycastScope, target: Option<Entity>) -> Option<(crate::ScriptScrollRectBinding, [f64; 2])> {
        let (entity, geometry) = self.canvas_geometry(target)?;
        let (binding, value) = geometry.scroll(entity)?;
        scope.read(|world, _| world.get_resource::<ScriptCanvasLayoutSource>()
            .is_some_and(|source| source.validate_scroll(world, binding))).filter(|valid| *valid)?;
        Some((binding, value))
    }

    pub(super) fn stage_scroll_rect(&mut self, scope: &RaycastScope, target: Option<Entity>, value: Option<[f64; 2]>) -> bool {
        let Some(value) = value.filter(|value| value.iter().all(|axis| axis.is_finite())) else { return false; };
        let Some((binding, _)) = self.scroll_rect(scope, target) else { return false; };
        self.ops.push(StagedOp::ScrollRect(binding, value));
        true
    }

    pub(super) fn request_scene_switch(&mut self, target: impl FnOnce() -> Option<crate::SceneSwitchTarget>) -> bool {
        if self.snapshot.scene_tearing_down {
            tracing::warn!("SceneSwitchIgnoredDuringTeardown");
            return false;
        }
        if self.snapshot.scene.is_none() { return false; }
        #[cfg(not(target_arch = "wasm32"))]
        if self.reload.is_some() { return false; }
        let Some(target) = target() else { return false; };
        self.ops.push(StagedOp::RequestSceneSwitch(target));
        true
    }

    pub fn stage_pod(&mut self, bytes: &[u8]) -> Result<usize, crate::ScriptError> {
        use me_ecs::{OP_SET_LOCAL_POSITION, OP_SET_LOCAL_TRANSFORM, SetPositionCommand, SetTransformCommand};
        let mut reader = me_base::PodCommandReader::new(bytes);
        let mut count = 0;
        while let Some((header, payload)) = reader.next_frame()? {
            let entity = |lo, hi| Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32));
            let (target, operation) = match header.opcode {
                OP_SET_LOCAL_POSITION => {
                    let cmd = me_base::PodCommandReader::decode_pod::<SetPositionCommand>(payload)?;
                    validate_transform(cmd.translation)?;
                    let Some(target) = entity(cmd.entity_lo, cmd.entity_hi) else { continue; };
                    (target, StagedOp::Position(target, cmd.translation))
                }
                OP_SET_LOCAL_TRANSFORM => {
                    let cmd = me_base::PodCommandReader::decode_pod::<SetTransformCommand>(payload)?;
                    validate_transform(cmd.transform.translation.into_iter().chain(cmd.transform.rotation).chain(cmd.transform.scale))?;
                    let Some(target) = entity(cmd.entity_lo, cmd.entity_hi) else { continue; };
                    let transform = LocalTransform { _pad0: 0.0, _pad1: 0.0, ..cmd.transform };
                    (target, StagedOp::Transform(target, transform))
                }
                _ => continue,
            };
            if self.snapshot.entities.get(&target).is_some_and(|entity| entity.transform.is_some()) {
                self.ops.push(operation);
                count += 1;
            }
        }
        Ok(count)
    }

}

impl Snapshot {
    pub(super) fn canvas_raycast_all(&self, point: Option<[f64; 2]>) -> Vec<crate::CanvasRaycastHit> {
        // Invocation.canvas_coordinates may have been replaced by a temporary layout flush.
        self.canvas_coordinates.as_ref().zip(finite_canvas_point(point))
            .map_or_else(Vec::new, |(geometry, point)| geometry.raycast_all(point))
    }
}

fn finite_canvas_point(point: Option<[f64; 2]>) -> Option<[f32; 2]> {
    let point = point?.map(|value| value as f32);
    point.into_iter().all(f32::is_finite).then_some(point)
}

pub(super) fn canvas_point(geometry: Option<(Entity, ScriptCanvasCoordinates)>, point: Option<[f64; 2]>) -> Option<([f32; 2], bool)> {
    let (entity, geometry) = geometry?;
    geometry.query(entity, finite_canvas_point(point)?)
}

pub(super) fn flush_canvas_layout(current: &RefCell<Option<Invocation>>, token: u32, scope: &RaycastScope, allow: bool) -> Option<&'static str> {
    let flush = || solve_canvas_layout(current, token, scope, allow);
    #[cfg(feature = "canvas-layout-replay")]
    return crate::canvas_layout_replay::record_flush(flush, |target| {
        let active = current.borrow();
        let (entity, geometry) = active.as_ref().filter(|invocation| token == 0 || invocation.token == token)?.canvas_geometry(Some(target))?;
        geometry.rect(entity)
    });
    #[cfg(not(feature = "canvas-layout-replay"))]
    flush()
}

fn solve_canvas_layout(current: &RefCell<Option<Invocation>>, token: u32, scope: &RaycastScope, allow: bool) -> Option<&'static str> {
    let token = {
        let active = current.borrow();
        let invocation = active.as_ref().filter(|invocation| token == 0 || invocation.token == token)?;
        #[cfg(not(target_arch = "wasm32"))]
        if invocation.reload.is_some() { return Some("unavailable"); }
        invocation.token
    };
    if !allow { return Some("unavailable"); }
    Some(scope.read(|world, _| {
        if world.get_resource::<crate::SceneSwitchQueue>().is_some_and(|queue| queue.is_tearing_down()) { return "unavailable"; }
        let Some(source) = world.get_resource::<ScriptCanvasLayoutSource>() else { return "unavailable"; };
        let Some(_guard) = source.try_enter() else { return "reentrant"; };
        let (text, previous) = {
            let active = current.borrow();
            let invocation = active.as_ref().expect("the synchronous callback is active");
            let text = invocation.ops.iter().filter_map(|op| match op {
                StagedOp::Text(entity, text) => Some((*entity, text.clone())),
                _ => None,
            }).collect::<Vec<_>>();
            (text, invocation.canvas_coordinates.clone())
        };
        // A nested query observes the completed version while the candidate is being solved.
        match source.solve(world, &text, previous.as_ref()) {
            Ok(Some(candidate)) => {
                let mut active = current.borrow_mut();
                let invocation = active.as_mut().filter(|invocation| invocation.token == token)
                    .expect("the synchronous callback is active");
                invocation.canvas_coordinates = Some(candidate);
                "fresh"
            }
            Ok(None) => "unchanged",
            Err(()) => "failed",
        }
    }).unwrap_or("unavailable"))
}

fn validate_transform(values: impl IntoIterator<Item = f32>) -> Result<(), crate::ScriptError> {
    if values.into_iter().all(f32::is_finite) { return Ok(()); }
    Err(crate::ScriptError::Js("non-finite transform".into()))
}

#[derive(Default)]
pub(crate) struct HostBridge {
    #[cfg(not(target_arch = "wasm32"))]
    audio_owner: std::sync::Arc<()>,
    pub(super) current: Rc<RefCell<Option<Invocation>>>,
    pub(crate) asset_reads: Rc<RefCell<crate::asset_reads::Queue>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) read_only: Rc<Cell<bool>>,
    pub(super) raycast_scope: Rc<RaycastScope>,
    pub(super) snapshot: Option<Rc<Snapshot>>,
    recycled_snapshot: Option<Snapshot>,
    scratch: SnapshotScratch,
    next_token: u32,
    canvas_dispatch: Option<CanvasDispatch>,
    canvas_events: Vec<CanvasValueEvent>,
    warned_canvas_groups: HashSet<(Option<(u64, u32)>, u64)>,
}

#[derive(Default)]
pub(crate) struct CommitOutcome {
    pub active_changed: bool,
    pub canvas_depth_exceeded: bool,
    pub missing_canvas_groups: Vec<Entity>,
}

impl HostBridge {
    pub(crate) fn with_raycast<R>(&self, world: &World, adapter: &dyn ScriptHostAdapter, run: impl FnOnce() -> R) -> R {
        self.raycast_scope.run(world, adapter, run)
    }
}

impl HostBridge {
    pub fn invalidate_snapshot(&mut self) {
        if let Some(snapshot) = self.snapshot.take()
            && let Ok(mut recycled) = Rc::try_unwrap(snapshot)
        {
            recycled.clear_for_reuse();
            self.recycled_snapshot = Some(recycled);
        }
    }

    pub fn replace_canvas_dispatch(&mut self, dispatch: Option<CanvasDispatch>) -> Option<CanvasDispatch> {
        std::mem::replace(&mut self.canvas_dispatch, dispatch)
    }

    pub fn drain_canvas_events(&mut self) -> Vec<CanvasValueEvent> { std::mem::take(&mut self.canvas_events) }

    pub fn begin(&mut self, world: &mut World, adapter: &dyn ScriptHostAdapter, entity: Option<Entity>) -> u32 {
        let canvas_rev = world.get_resource::<crate::ScriptCanvasCoordinates>().map(ScriptCanvasCoordinates::revision);
        let queue = world.get_resource::<crate::SceneSwitchQueue>();
        if self.snapshot.as_ref().is_some_and(|snapshot| match (queue, &snapshot.session_values) {
            (Some(q), Some(values)) => q.is_tearing_down() != snapshot.scene_tearing_down || !q.session_values.same_snapshot(values),
            (None, None) => false,
            _ => true,
        }) {
            self.invalidate_snapshot();
        }
        if self.snapshot.as_ref().is_some_and(|snapshot| snapshot.canvas_coordinates.as_ref().map(ScriptCanvasCoordinates::revision) != canvas_rev || snapshot.sibling_revision != canvas_sibling_order_revision(world)) {
            self.invalidate_snapshot();
        }
        let snapshot = match self.snapshot.as_ref() {
            Some(existing) => existing.clone(),
            None => {
                let mut next = self.recycled_snapshot.take().unwrap_or_default();
                next.capture_into(world, adapter, &mut self.scratch);
                let rc = Rc::new(next);
                self.snapshot = Some(rc.clone());
                rc
            }
        };
        let token = self.begin_snapshot(snapshot, entity);
        self.capture_actions(world);
        token
    }

    pub(super) fn begin_snapshot(&mut self, snapshot: Rc<Snapshot>, entity: Option<Entity>) -> u32 {
        let token = self.next_token.checked_add(1).expect("script bridge token exhausted");
        self.next_token = token;
        let invocation = Invocation {
            #[cfg(not(target_arch = "wasm32"))]
            audio_owner: std::sync::Arc::downgrade(&self.audio_owner),
            staged_session: None,
            #[cfg(target_arch = "wasm32")]
            staged_web_one_shots: 0,
            token, entity, mail_slot: None, assets: Default::default(), canvas_coordinates: snapshot.canvas_coordinates.clone(), snapshot, ops: Vec::new(), invalid: None, logs: Vec::new(), staged_particle_emits: 0,
            #[cfg(not(target_arch = "wasm32"))]
            virtual_list_keys: HashMap::new(),
            actions: super::actions::ActionTransaction::default(),
            #[cfg(not(target_arch = "wasm32"))]
            reload: None,
        };
        debug_assert!(self.current.borrow().is_none());
        *self.current.borrow_mut() = Some(invocation);
        token
    }

    pub fn commit(&mut self, invocation: Invocation, world: &mut World, adapter: &dyn ScriptHostAdapter, slot_key: Option<(u64, u32)>) -> CommitOutcome {
        invocation.actions.commit(world);
        let Invocation { snapshot, ops, assets, .. } = invocation;
        assets.commit();
        drop(snapshot);
        if ops.is_empty() { return CommitOutcome::default(); }
        let mut outcome = CommitOutcome::default();
        let mut dispatch = self.canvas_dispatch.clone();
        let mut cached = self.snapshot.as_mut().and_then(Rc::get_mut);
        let mut invalidate_snapshot = cached.is_none();
        let mut canvas_group_changed = false;
        let mut layout_changed = world.get_resource::<CanvasLinkLayoutChanged>().map(|changed| changed.0);
        for op in ops {
            #[cfg(not(target_arch = "wasm32"))]
            if let StagedOp::VirtualList(list, command) = op {
                use crate::virtual_list_api::{VirtualListCallbackCause, VirtualListCommand, VirtualListScriptQueue, VirtualListScrollRequest};
                let cause = VirtualListCallbackCause(dispatch.clone().unwrap_or_default());
                if let VirtualListCommand::Scroll(target) = command {
                    world.get_resource_or_init::<VirtualListScriptQueue>().record_scroll(VirtualListScrollRequest { list, target, cause });
                } else if adapter.apply_virtual_list(world, list, command) {
                    world.get_resource_or_init::<VirtualListScriptQueue>().record_data_change(list, cause);
                }
                continue;
            }
            if let StagedOp::SceneSession(values) = op {
                if let Some(mut queue) = world.get_resource_mut::<crate::SceneSwitchQueue>() && !queue.is_tearing_down() {
                    if let Some(snapshot) = cached.as_deref_mut() { snapshot.session_values = Some(values.clone()); }
                    queue.commit_values(values);
                }
            } else if let StagedOp::Locale(tag) = op {
                if let Some(mut runtime) = world.get_resource_mut::<crate::localization_api::LocalizationRuntime>() {
                    runtime.set_locale(&tag);
                    if let Some(snapshot) = cached.as_deref_mut() { snapshot.language = runtime.snapshot(); }
                }
            } else if let StagedOp::MoveSibling(command) = op {
                if command.commit(world, adapter) {
                    cached = None;
                    invalidate_snapshot = true;
                    if let Some(changed) = &mut layout_changed { *changed = true; }
                }
            } else if let StagedOp::Canvas(entity, command, notify) = op {
                let replaces_options = matches!(command, CanvasControlCommand::SetDropdownOptions(_));
                let changes = adapter.apply_canvas_control(world, entity, command);
                if let Some(changed) = &mut layout_changed { *changed |= replaces_options || !changes.is_empty(); }
                // A group write can change controls other than the command's target.
                cached = None;
                invalidate_snapshot = true;
                if !notify || changes.is_empty() { continue; }
                let parent = dispatch.get_or_insert_with(CanvasDispatch::default);
                if parent.depth >= MAX_UI_CALLBACK_DEPTH {
                    outcome.canvas_depth_exceeded |= parent.first_overflow();
                } else {
                    let child = CanvasDispatch { depth: parent.depth + 1, warned: parent.warned.clone() };
                    self.canvas_events.extend(changes.into_iter().map(|change| CanvasValueEvent::with_dispatch(change, child.clone())));
                }
            } else if let StagedOp::CanvasGroup(entity, write) = op {
                match adapter.apply_canvas_group(world, entity, write) {
                    Some(true) => {
                        canvas_group_changed = true;
                        if let Some(state) = cached.as_deref_mut().and_then(|snapshot| snapshot.entities.get_mut(&entity)) {
                            state.canvas_group = adapter.get_canvas_group(world, entity);
                        }
                    }
                    Some(false) => {}
                    None if world.get_entity(entity).is_ok() && self.warned_canvas_groups.insert((slot_key, entity.to_bits())) => outcome.missing_canvas_groups.push(entity),
                    None => {}
                }
            } else {
                let entity = cached.as_deref_mut().and_then(|snapshot| snapshot.entities.get_mut(&op.target()?));
                outcome.active_changed |= op.commit(world, adapter, entity, layout_changed.as_mut().filter(|changed| !**changed));
            }
        }
        if canvas_group_changed { world.get_resource_or_init::<CanvasGroupLayoutChanged>().0 = true; }
        if let Some(changed) = layout_changed {
            world.resource_mut::<CanvasLinkLayoutChanged>().0 = changed || canvas_group_changed || outcome.active_changed;
        }
        if outcome.active_changed || invalidate_snapshot { self.invalidate_snapshot(); }
        outcome
    }

    pub(crate) fn set_asset_slot(&mut self, key: crate::lifecycle::SlotKey, sources: Option<crate::ScriptAssetSources>, update: u64) {
        if let Some(invocation) = self.current.borrow_mut().as_mut() { invocation.assets.set_scope(&self.asset_reads, key, sources, update); }
    }

    pub(crate) fn set_mail_slot(&mut self, key: crate::lifecycle::SlotKey) {
        if let Some(invocation) = self.current.borrow_mut().as_mut() { invocation.mail_slot = Some(key); }
    }

    pub fn finish(&self) -> Invocation {
        self.current.borrow_mut().take().expect("script invocation was started")
    }

    pub(super) fn capture_actions(&self, world: &World) {
        if let Some(state) = world.get_resource::<crate::ScriptActionState>() {
            self.current.borrow_mut().as_mut().expect("active invocation").actions.capture(state);
        }
    }
}
