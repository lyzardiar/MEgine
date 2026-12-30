use crate::{AnimationDriver2D, AnimationPlayer2D, UiButton, UiCanvas, UiImage, UiText};
use me_ecs::{Entity, World};
use me_script::ScriptComponentType;

/// Reports an attached script-visible component regardless of its enabled state.
pub fn has_script_component(world: &World, entity: Entity, component: ScriptComponentType) -> bool {
    use ScriptComponentType::*;

    let Ok(owner) = world.get_entity(entity) else { return false; };
    match component {
        CharacterController3D => owner.contains::<me_physics::CharacterController3D>(),
        Text => owner.contains::<UiText>(),
        Image => owner.contains::<UiImage>(),
        Button => owner.contains::<UiButton>(),
        AudioSource => owner.contains::<me_audio::AudioSource>(),
        Animator => owner.get::<AnimationPlayer2D>().is_some_and(|player| matches!(player.driver, AnimationDriver2D::Animator(_)))
            || owner.contains::<me_anim::controller::AnimatorController>() || owner.contains::<me_anim::clip::AnimatorStateMachine>(),
        Camera => owner.contains::<me_render::Camera3D>(),
        Rigidbody3D => owner.contains::<me_physics::RigidBody3D>(),
        Light => owner.contains::<me_render::DirectionalLight>() || owner.contains::<me_render::PointLight>()
            || owner.contains::<me_render::SpotLight>() || owner.contains::<me_render::Light2D>(),
        ParticleSystem3D => owner.contains::<me_vfx::ParticleSystem3D>(),
        MeshRenderer => owner.contains::<me_render::MeshRenderer>(),
        Canvas => owner.contains::<UiCanvas>(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SceneScriptHost;
    use me_ecs::SceneActive;
    use me_script::{ScriptComponentType::*, ScriptHostAdapter};

    #[test]
    fn detects_each_attached_component_including_disabled_components() {
        let mut world = World::new();
        let controller = world.spawn(me_physics::CharacterController3D::default()).id();
        let button = world.spawn((SceneActive(false), UiButton { interactable: false, ..Default::default() })).id();
        let cases = [
            (CharacterController3D, controller),
            (Text, world.spawn(UiText::default()).id()),
            (Image, world.spawn(UiImage::default()).id()),
            (Button, button),
            (AudioSource, world.spawn(me_audio::AudioSource::default()).id()),
            (Animator, world.spawn(me_anim::clip::AnimatorStateMachine::default()).id()),
            (Camera, world.spawn(me_render::Camera3D::default()).id()),
            (Rigidbody3D, world.spawn(me_physics::RigidBody3D::default()).id()),
            (Light, world.spawn(me_render::DirectionalLight::default()).id()),
            (ParticleSystem3D, world.spawn(me_vfx::ParticleSystem3D::default()).id()),
            (MeshRenderer, world.spawn(me_render::MeshRenderer { enabled: false, ..Default::default() }).id()),
            (Canvas, world.spawn(UiCanvas::default()).id()),
        ];
        for (attached, entity) in cases {
            for (kind, _) in cases {
                assert_eq!(has_script_component(&world, entity, kind), attached == kind, "{attached:?}/{kind:?}");
                assert_eq!(SceneScriptHost.has_native_component(&world, entity, kind), attached == kind);
            }
        }
        assert!(SceneScriptHost.has_character_controller_3d(&world, controller));
        world.entity_mut(controller).remove::<me_physics::CharacterController3D>();
        assert!(!SceneScriptHost.has_character_controller_3d(&world, controller));
        assert!(!has_script_component(&world, controller, CharacterController3D));
        assert!(world.despawn(button));
        assert!(!has_script_component(&world, button, Button));
    }

    #[test]
    fn animator_and_light_match_their_native_variants() {
        use me_anim::anim2d::{ClipRef, ControllerRef};
        use me_base::AssetGuid;

        let mut world = World::new();
        let guid = AssetGuid::from_hash(b"component-presence");
        let mut player = AnimationPlayer2D::default();
        player.enabled = false;
        player.driver = AnimationDriver2D::Animator(ControllerRef { guid, path: String::new() });
        let animated = world.spawn(player).id();
        assert!(has_script_component(&world, animated, Animator));
        world.get_mut::<AnimationPlayer2D>(animated).unwrap().driver = AnimationDriver2D::Timeline(ClipRef { guid, path: String::new() });
        assert!(!has_script_component(&world, animated, Animator));
        let graph = world.spawn(me_anim::controller::AnimatorController::idle()).id();
        assert!(has_script_component(&world, graph, Animator));
        let rig = world.spawn(crate::SerializedRig3D::default()).id();
        assert!(!has_script_component(&world, rig, Animator));
        for light in [world.spawn(me_render::PointLight::default()).id(), world.spawn(me_render::SpotLight::default()).id(), world.spawn(me_render::Light2D::default()).id()] {
            assert!(has_script_component(&world, light, Light));
        }
    }

    #[cfg(feature = "ron-format")]
    #[test]
    fn recognizes_components_restored_from_a_legacy_scene() {
        let scene: crate::SceneAsset = ron::from_str(include_str!("../format/fixtures/audio_legacy_v51.ron")).unwrap();
        let mut world = World::new();
        let restored = crate::restore_scene_snapshot(&mut world, &scene);
        for id in [1, 2] {
            assert!(has_script_component(&world, restored[&id], AudioSource));
            assert!(!has_script_component(&world, restored[&id], Animator));
        }
    }
}
