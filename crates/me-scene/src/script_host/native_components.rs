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
        RectTransform => owner.contains::<crate::RectTransform>(),
        CanvasGroup => owner.contains::<crate::CanvasGroup>(),
        Slider => owner.contains::<crate::UiSlider>(),
        Toggle => owner.contains::<crate::UiToggle>(),
        InputField => owner.contains::<crate::UiInputField>(),
        ProgressBar => owner.contains::<crate::UiProgressBar>(),
        Dropdown => owner.contains::<crate::UiDropdown>(),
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

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_ui_component_and_mesh_getters_follow_commit_and_event_rollback() {
        use me_base::{AssetGuid, ImageFillConfig};
        use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptPlugin, ScriptSessionOptions,
            ScriptSlot, ScriptSourceLoader, begin_play_session, call_canvas_entity_click};
        use std::sync::Arc;

        struct Source;

        impl ScriptSourceLoader for Source {
            fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
                let source = r#"
                    import { Behaviour, Text, Image, Button, MeshRenderer } from '@mengine/sdk';

                    export default class Probe extends Behaviour {
                        static __mengine_component = true;
                        onCanvasClick(ctx, count) {
                            if (count === 2) {
                                if (this.getComponent(Button) !== null || ctx.getButtonInteractable() !== null ||
                                    this.getComponent(MeshRenderer) !== null || ctx.getMeshRendererEnabled() !== null)
                                    throw Error('detached component still visible');
                                for (const read of [() => this.button.interactable, () => this.mesh.enabled]) {
                                    try { read(); }
                                    catch (error) { if (error instanceof ReferenceError) continue; throw error; }
                                    throw Error('detached wrapper read succeeded');
                                }
                                return;
                            }
                            const text = this.getComponent(Text), image = this.getComponent(Image);
                            const button = this.button = this.getComponent(Button), mesh = this.mesh = this.getComponent(MeshRenderer);
                            if (this.getComponents(Button)[0] !== button || !Object.isFrozen(image.color) ||
                                ctx.getImageColor().join() !== image.color.join() || ctx.getButtonInteractable() !== button.interactable ||
                                ctx.getMeshRendererEnabled() !== mesh.enabled || ctx.getMeshRendererEnabled(null) !== null ||
                                ctx.getImageColor(null) !== null || ctx.getButtonInteractable(null) !== null) throw Error('SDK lookup or getter contract');
                            const check = (label, fill, color, enabled) => {
                                if (text.text !== label || image.fillAmount !== fill || image.color[0] !== color ||
                                    button.interactable !== enabled || mesh.enabled !== enabled) throw Error('unexpected callback snapshot');
                            };
                            if (ctx.slotId === 1) {
                                check('', 0, 0.25, false);
                                text.text = 'ready';
                                image.fillAmount = 0.5;
                                image.color = [0.75, 0.5, 0.25, 1];
                                button.interactable = true;
                                mesh.enabled = true;
                                check('', 0, 0.25, false);
                            } else if (ctx.slotId === 2) {
                                check('ready', 0.5, 0.75, true);
                                text.text = 'dirty';
                                image.fillAmount = 0;
                                image.color = [0, 0, 0, 0];
                                button.interactable = false;
                                mesh.enabled = false;
                                throw Error('discard component writes');
                            } else {
                                check('ready', 0.5, 0.75, true);
                            }
                        }
                    }
                "#;
                Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: source.into(), source_map_v3: None, content_blake3: [1; 32] })
            }
        }

        let mut app = me_app::App::new();
        app.add_plugin(ScriptPlugin);
        let actor = app.world.spawn((UiText { text: String::new(), ..Default::default() }, UiImage {
            fill: ImageFillConfig { amount: 0.0, ..ImageFillConfig::DEFAULT }, color: [0.25; 4], ..Default::default()
        }, UiButton { interactable: false, ..Default::default() }, me_render::MeshRenderer { enabled: false, mesh_id: 37, ..Default::default() },
            ScriptComponents::from_slots((1..=3).map(|slot_id| ScriptSlot {
            slot_id, script_path: "assets/ui.js".into(), ..Default::default()
        }).collect(), 4))).id();
        let mut options = ScriptSessionOptions::player(env!("CARGO_MANIFEST_DIR"), None).with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(Source));
        begin_play_session(&mut app.world, options).unwrap();

        call_canvas_entity_click(&mut app.world, actor, 1);
        assert_eq!(app.world.get::<UiText>(actor).unwrap().text, "ready");
        let image = app.world.get::<UiImage>(actor).unwrap();
        assert_eq!(image.fill.amount, 0.5);
        assert_eq!(image.color, [0.75, 0.5, 0.25, 1.0]);
        assert!(app.world.get::<UiButton>(actor).unwrap().interactable);
        let mesh = app.world.get::<me_render::MeshRenderer>(actor).unwrap();
        assert!(mesh.enabled);
        assert_eq!(mesh.mesh_id, 37);
        let host = app.world.non_send::<ScriptHost>();
        assert!(host.slot_status(actor, 2).unwrap().fault.as_ref().unwrap().message.contains("discard component writes"));

        app.world.entity_mut(actor).remove::<(UiButton, me_render::MeshRenderer)>();
        call_canvas_entity_click(&mut app.world, actor, 2);
        let host = app.world.non_send::<ScriptHost>();
        for slot in [1, 3] { assert!(host.slot_status(actor, slot).unwrap().fault.is_none()); }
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
        let ron = format!(
            r#"(
    schema_version: {},
    name: "Audio buses",
    entities: [
        (
            stable_id: 1,
            name: "Explicit Bgm",
            tag: "",
            parent_id: None,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            audio_source: Some((bus: Bgm)),
        ),
        (
            stable_id: 2,
            name: "Implicit Sfx",
            tag: "",
            parent_id: None,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            audio_source: Some(()),
        ),
    ],
)"#,
            crate::SCENE_SCHEMA_VERSION
        );
        let scene: crate::SceneAsset = ron::from_str(&ron).unwrap();
        let mut world = World::new();
        let restored = crate::restore_scene_snapshot(&mut world, &scene);
        for id in [1, 2] {
            assert!(has_script_component(&world, restored[&id], AudioSource));
            assert!(!has_script_component(&world, restored[&id], Animator));
        }
    }
}
