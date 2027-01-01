#[cfg(not(target_arch = "wasm32"))]
use crate::{SceneName, SceneTag, format::authored_scene_entity, record_keys::{assign_document_ids, record_id}, scene_switch::{self, SceneInstance}};
#[cfg(not(target_arch = "wasm32"))]
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SceneLayer, SceneStatic, SiblingIndex, SiblingOrdinal, With, WorldTransform};
use me_ecs::{Entity, World};
#[cfg(not(target_arch = "wasm32"))]
use me_script::ScriptEntityCreate;
use me_script::ScriptRuntimeComponent;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn owner(world: &World, entity: Option<Entity>) -> Option<u64> {
    entity.and_then(|entity| world.get::<SceneInstance>(entity)).map(|instance| instance.generation).or_else(|| scene_switch::main_generation(world))
}

#[cfg(not(target_arch = "wasm32"))]
fn append_sibling(world: &mut World, parent: Option<Entity>) -> u32 {
    world.query_filtered::<(Option<&ParentEntity>, Option<&SiblingIndex>), With<LocalTransform>>().iter(world)
        .filter_map(|(link, index)| (link.map(|link| link.0) == parent).then_some(index.map_or(0, |index| index.0)))
        .max().map_or(0, |index| index.saturating_add(1))
}

#[cfg(not(target_arch = "wasm32"))]
fn check_parent(world: &World, parent: Option<Entity>, generation: Option<u64>) -> Result<(), &'static str> {
    let Some(parent) = parent else { return Ok(()); };
    if !authored_scene_entity(world, parent) { return Err("ParentMissing"); }
    if owner(world, Some(parent)) != generation { return Err("CrossSceneParent"); }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn mark_owner(world: &mut World, entities: &[Entity], generation: Option<u64>) {
    assign_document_ids(world);
    if let Some(generation) = generation {
        for &entity in entities {
            let local_id = record_id(world, entity);
            world.entity_mut(entity).insert(SceneInstance { generation, local_id });
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn create(world: &mut World, generation: Option<u64>, parent: Option<Entity>, options: ScriptEntityCreate) -> Result<Entity, String> {
    check_parent(world, parent, generation)?;
    let sibling = append_sibling(world, parent);
    let mut entity = world.spawn((SceneName(options.name), SceneTag(options.tag), SceneActive::default(), SceneLayer::default(), SceneStatic::default(),
        SiblingIndex(sibling), LocalTransform::IDENTITY, WorldTransform::IDENTITY));
    if let Some(parent) = parent { entity.insert(ParentEntity(parent)); }
    let entity = entity.id();
    mark_owner(world, &[entity], generation);
    Ok(entity)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn clone_subtree(world: &mut World, generation: Option<u64>, source: Entity, parent: Option<Entity>, name: Option<String>) -> Result<Entity, String> {
    check_parent(world, parent, generation)?;
    let subtree = crate::capture_scene_subtree(world, source).ok_or("TargetMissing")?;
    let sibling = append_sibling(world, parent);
    let entities = subtree.spawn_runtime_copy(world, parent, name, sibling).map_err(|error| error.to_string())?;
    mark_owner(world, &entities, generation);
    let root = entities[0];
    if let Some(mut changes) = world.get_resource_mut::<scene_switch::RuntimePrefabRenderChanges>() { changes.0.push((entities, Default::default())); }
    Ok(root)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn validate_reparent(world: &World, target: Entity, parent: Option<Entity>) -> Result<(), &'static str> {
    if !authored_scene_entity(world, target) { return Err("TargetMissing"); }
    check_parent(world, parent, owner(world, Some(target)))?;
    let mut seen = HashSet::new();
    let mut cursor = parent;
    while let Some(node) = cursor {
        if node == target || !seen.insert(node) { return Err("HierarchyCycle"); }
        cursor = world.get::<ParentEntity>(node).map(|parent| parent.0);
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn reparent(world: &mut World, target: Entity, parent: Option<Entity>) -> Result<bool, String> {
    validate_reparent(world, target, parent)?;
    if world.get::<ParentEntity>(target).map(|link| link.0) == parent { return Ok(false); }
    let sibling = append_sibling(world, parent);
    let mut entity = world.entity_mut(target);
    if let Some(parent) = parent { entity.insert(ParentEntity(parent)); } else { entity.remove::<ParentEntity>(); }
    entity.insert(SiblingIndex(sibling)).remove::<SiblingOrdinal>();
    Ok(true)
}

pub(super) fn supports_component(component: ScriptRuntimeComponent) -> bool {
    match component {
        ScriptRuntimeComponent::NavAgent3D => cfg!(feature = "navigation"),
        ScriptRuntimeComponent::Rigidbody2D | ScriptRuntimeComponent::Collider2D => cfg!(feature = "physics-2d"),
        ScriptRuntimeComponent::Rigidbody3D | ScriptRuntimeComponent::Collider3D => cfg!(feature = "physics-3d"),
        _ => true,
    }
}

pub(super) fn has_component(world: &World, target: Entity, component: ScriptRuntimeComponent) -> bool {
    use ScriptRuntimeComponent::*;
    match component {
        SpriteRenderer => world.get::<me_render::SpriteRenderer>(target).is_some(),
        AudioSource => world.get::<me_audio::AudioSource>(target).is_some(),
        NavAgent3D => world.get::<crate::NavAgent3D>(target).is_some(),
        Rigidbody2D => world.get::<me_physics::RigidBody2D>(target).is_some(),
        Rigidbody3D => world.get::<me_physics::RigidBody3D>(target).is_some(),
        Collider2D => world.get::<me_physics::Collider2D>(target).is_some(),
        Collider3D => world.get::<me_physics::Collider3D>(target).is_some(),
        MeshRenderer => world.get::<me_render::MeshRenderer>(target).is_some(),
        DirectionalLight => world.get::<me_render::DirectionalLight>(target).is_some(),
        PointLight => world.get::<me_render::PointLight>(target).is_some(),
        SpotLight => world.get::<me_render::SpotLight>(target).is_some(),
        Light2D => world.get::<me_render::Light2D>(target).is_some(),
        Camera3D => world.get::<me_render::Camera3D>(target).is_some(),
        PostProcessVolume3D => world.get::<me_render::PostProcessVolume3D>(target).is_some(),
        RectTransform => world.get::<crate::RectTransform>(target).is_some(),
        UiImage => world.get::<crate::UiImage>(target).is_some(),
        UiText => world.get::<crate::UiText>(target).is_some(),
        UiButton => world.get::<crate::UiButton>(target).is_some(),
        Terrain3D => world.get::<me_render::Terrain3D>(target).is_some(),
        BakedLightmap3D => world.get::<me_render::BakedLightmap3D>(target).is_some(),
        BehaviorTreeAgent3D => world.get::<crate::BehaviorTreeAgent3D>(target).is_some(),
        AiPerception3D => world.get::<crate::AiPerception3D>(target).is_some(),
        AiStimulusSource3D => world.get::<crate::AiStimulusSource3D>(target).is_some(),
        Vehicle3D => world.get::<me_physics::Vehicle3D>(target).is_some(),
        Cloth3D => world.get::<me_physics::Cloth3D>(target).is_some(),
        SoftBody3D => world.get::<me_physics::SoftBody3D>(target).is_some(),
        NetworkObject3D => world.get::<crate::NetworkObject3D>(target).is_some(),
        NetworkTransform3D => world.get::<crate::NetworkTransform3D>(target).is_some(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn edit_component(world: &mut World, target: Entity, component: ScriptRuntimeComponent, add: bool) -> Result<(), String> {
    use ScriptRuntimeComponent::*;
    if !authored_scene_entity(world, target) { return Err("TargetMissing".into()); }
    if !supports_component(component) { return Err("UnsupportedComponent".into()); }
    if has_component(world, target, component) == add { return Ok(()); }
    #[cfg(feature = "native-audio")]
    if component == AudioSource && !add && let Some(mut audio) = world.get_non_send_mut::<me_audio::AudioEngine>() { audio.stop_entity_voice(target); }
    let mut entity = world.entity_mut(target);
    macro_rules! edit {
        ($component:ty) => { if add { entity.insert(<$component>::default()); } else { entity.remove::<$component>(); } };
    }
    match component {
        SpriteRenderer => edit!(me_render::SpriteRenderer),
        AudioSource => edit!(me_audio::AudioSource),
        NavAgent3D => {
            edit!(crate::NavAgent3D);
            #[cfg(feature = "navigation")]
            if !add { entity.remove::<(crate::NavAgentRuntime3D, crate::NavAgentAvoidance3D)>(); }
        }
        Rigidbody2D => edit!(me_physics::RigidBody2D),
        Rigidbody3D => edit!(me_physics::RigidBody3D),
        Collider2D => edit!(me_physics::Collider2D),
        Collider3D => edit!(me_physics::Collider3D),
        MeshRenderer => edit!(me_render::MeshRenderer),
        DirectionalLight => edit!(me_render::DirectionalLight),
        PointLight => edit!(me_render::PointLight),
        SpotLight => edit!(me_render::SpotLight),
        Light2D => edit!(me_render::Light2D),
        Camera3D => edit!(me_render::Camera3D),
        PostProcessVolume3D => edit!(me_render::PostProcessVolume3D),
        RectTransform => edit!(crate::RectTransform),
        UiImage => edit!(crate::UiImage),
        UiText => edit!(crate::UiText),
        UiButton => edit!(crate::UiButton),
        Terrain3D => {
            edit!(me_render::Terrain3D);
            if !add {
                entity.remove::<crate::terrain_runtime::TerrainColliderSync3D>();
            }
        }
        BakedLightmap3D => edit!(me_render::BakedLightmap3D),
        BehaviorTreeAgent3D => {
            edit!(crate::BehaviorTreeAgent3D);
            if !add { entity.remove::<crate::BehaviorTreeRuntime3D>(); }
        }
        AiPerception3D => {
            edit!(crate::AiPerception3D);
            if !add { entity.remove::<crate::AiPerceptionRuntime3D>(); }
        }
        AiStimulusSource3D => edit!(crate::AiStimulusSource3D),
        Vehicle3D => {
            edit!(me_physics::Vehicle3D);
            if !add { entity.remove::<me_physics::VehicleRuntime3D>(); }
        }
        Cloth3D => {
            edit!(me_physics::Cloth3D);
            if !add {
                entity.remove::<me_physics::ClothRuntime3D>();
                if !entity.contains::<me_physics::SoftBody3D>() {
                    entity.remove::<(me_render::DynamicMesh3D, crate::cloth_runtime::ClothSoftBodyPreviewSync3D)>();
                }
            }
        }
        SoftBody3D => {
            edit!(me_physics::SoftBody3D);
            if !add {
                entity.remove::<me_physics::SoftBodyRuntime3D>();
                if !entity.contains::<me_physics::Cloth3D>() {
                    entity.remove::<(me_render::DynamicMesh3D, crate::cloth_runtime::ClothSoftBodyPreviewSync3D)>();
                }
            }
        }
        NetworkObject3D => edit!(crate::NetworkObject3D),
        NetworkTransform3D => edit!(crate::NetworkTransform3D),
    }
    Ok(())
}
