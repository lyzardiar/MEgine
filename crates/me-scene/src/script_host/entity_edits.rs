use crate::{SceneName, SceneTag, format::authored_scene_entity, record_keys::{assign_document_ids, record_id}, scene_switch::{self, SceneInstance}};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SceneLayer, SceneStatic, SiblingIndex, SiblingOrdinal, With, World, WorldTransform};
use me_script::{ScriptEntityCreate, ScriptRuntimeComponent};
use std::collections::HashSet;

#[cfg(test)]
mod tests;

pub(super) fn owner(world: &World, entity: Option<Entity>) -> Option<u64> {
    entity.and_then(|entity| world.get::<SceneInstance>(entity)).map(|instance| instance.generation).or_else(|| scene_switch::main_generation(world))
}

fn append_sibling(world: &mut World, parent: Option<Entity>) -> u32 {
    world.query_filtered::<(Option<&ParentEntity>, Option<&SiblingIndex>), With<LocalTransform>>().iter(world)
        .filter_map(|(link, index)| (link.map(|link| link.0) == parent).then_some(index.map_or(0, |index| index.0)))
        .max().map_or(0, |index| index.saturating_add(1))
}

fn check_parent(world: &World, parent: Option<Entity>, generation: Option<u64>) -> Result<(), &'static str> {
    let Some(parent) = parent else { return Ok(()); };
    if !authored_scene_entity(world, parent) { return Err("ParentMissing"); }
    if owner(world, Some(parent)) != generation { return Err("CrossSceneParent"); }
    Ok(())
}

fn mark_owner(world: &mut World, entities: &[Entity], generation: Option<u64>) {
    assign_document_ids(world);
    if let Some(generation) = generation {
        for &entity in entities {
            let local_id = record_id(world, entity);
            world.entity_mut(entity).insert(SceneInstance { generation, local_id });
        }
    }
}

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
        ScriptRuntimeComponent::Rigidbody3D => cfg!(feature = "physics-3d"),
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
    }
}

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
    }
    Ok(())
}
