use super::*;
use crate::{SceneName, SceneScriptHost, UiText};
use me_anim::{AnimPlugin, AnimationClip, AnimationEvent3D, AnimatorController, AnimatorStateMachine, AnimatorStateNode, Joint, JointPose, JointTrack, RootMotion3D, Skeleton, SkinEvent3D, SkinMatrices, SkinPlayback3D};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session};
use std::sync::Arc;

struct Scripts;

impl ScriptSourceLoader for Scripts {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        let source = if path.ends_with("fault.js") { r#"
            export default {
                record(_, event, ctx) {
                    ctx.setText("rolled back");
                    ctx.setPosition([99, 0, 0]);
                    throw Error("marker fault");
                }
            };
        "# } else { r#"
            export default {
                onFixedUpdate(ctx) {
                    ctx.setText("fixed");
                    if (ctx.getNodeInfo().name === "Walker" && !this.seeded) {
                        this.seeded = true;
                        ctx.setPosition([10, 0, 0]);
                    }
                },
                record(label, event, ctx) {
                    const x = ctx.getTransform(event.playerEntityId).position[0];
                    ctx.setText(ctx.getText() + "|" + label + ":" + event.clipName + ":" +
                        event.stateName + ":" + event.tick + ":" + event.slot + ":" + x);
                },
                deactivate(_, event, ctx) { ctx.setActive(false); }
            };
        "# };
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: source.into(), source_map_v3: None, content_blake3: *blake3::hash(source.as_bytes()).as_bytes() })
    }
}

fn app() -> App {
    let mut app = App::new();
    app.insert_resource(SkinAnimationEvents3D(Vec::new()));
    install(&mut app);
    app
}

fn actor(world: &mut World, name: &str, scripts: &[&str]) -> Entity {
    let slots = scripts.iter().enumerate().map(|(index, path)| ScriptSlot { slot_id: index as u32 + 1, script_path: (*path).into(), ..Default::default() }).collect();
    world.spawn((SceneName(name.into()), UiText::default(), LocalTransform::IDENTITY, ScriptComponents::from_slots(slots, scripts.len() as u32 + 1))).id()
}

fn start_scripts(app: &mut App) {
    app.add_plugin(ScriptPlugin);
    let mut options = ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Scripts));
    begin_play_session(&mut app.world, options).unwrap();
}

fn marker(tick: u32, slot: u32, function: &str, label: &str) -> AnimationEvent3D {
    AnimationEvent3D { tick, slot, function: function.into(), param: AnimationEventParam2D::String(label.into()) }
}

fn event(player: Entity, tick: u32, function: &str, label: &str) -> SkinEvent3D {
    SkinEvent3D { player, layer_index: 0, clip_name: "Walk".into(), state_name: "Moving".into(), marker: marker(tick, 0, function, label) }
}

fn text(world: &World, entity: Entity) -> &str { &world.get::<UiText>(entity).unwrap().text }

#[test]
fn fixed_dispatch_reads_published_pose_and_rechecks_activity_between_markers() {
    let mut app = app();
    let child = actor(&mut app.world, "Child", &["assets/healthy.js"]);
    let owner = actor(&mut app.world, "Owner", &["assets/fault.js", "assets/healthy.js"]);
    app.world.entity_mut(child).insert(ParentEntity(owner));
    let stale = actor(&mut app.world, "Stale", &["assets/healthy.js"]);
    let mut unsupported_slot = event(owner, 80, "record", "wrong slot");
    unsupported_slot.marker.slot = 2;
    let mut produced = vec![event(child, 80, "record", "child"), event(owner, 80, "record", "first"), unsupported_slot,
        event(owner, 80, "record", "second"), event(owner, 100, "deactivate", ""), event(owner, 100, "record", "inactive"),
        event(stale, 80, "record", "stale")];
    app.add_systems(Stage::FixedUpdate, (move |world: &mut World| {
        assert_eq!(text(world, owner), "fixed");
        world.get_mut::<LocalTransform>(owner).unwrap().translation[0] = 7.0;
        world.resource_mut::<SkinAnimationEvents3D>().0.append(&mut produced);
    }).in_set(SkinPlaybackSet3D));
    start_scripts(&mut app);
    assert!(app.world.despawn(stale));

    app.tick_fixed_once();

    assert_eq!(text(&app.world, owner), "fixed|first:Walk:Moving:80:0:7|second:Walk:Moving:80:0:7");
    assert_eq!(text(&app.world, child), "fixed");
    assert_eq!(app.world.get::<SceneActive>(owner), Some(&SceneActive(false)));
    assert!(app.world.get_non_send::<ScriptHost>().unwrap().slot_status(owner, 1).unwrap().fault.is_some());
    assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());
}

#[test]
fn fixed_dispatch_drops_queued_events_without_an_enabled_host() {
    let mut app = app();
    let owner = actor(&mut app.world, "Owner", &["assets/healthy.js"]);
    for label in ["no host", "still no host"] {
        app.world.resource_mut::<SkinAnimationEvents3D>().0.push(event(owner, 80, "record", label));
        app.tick_fixed_once();
        assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());
    }

    start_scripts(&mut app);
    app.world.get_non_send_mut::<ScriptHost>().unwrap().enabled = false;
    app.world.resource_mut::<SkinAnimationEvents3D>().0.push(event(owner, 80, "record", "disabled host"));
    app.tick_fixed_once();
    assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());

    app.world.get_non_send_mut::<ScriptHost>().unwrap().enabled = true;
    app.world.resource_mut::<SkinAnimationEvents3D>().0.push(event(owner, 100, "record", "fresh"));
    app.tick_fixed_once();
    assert_eq!(text(&app.world, owner), "fixed|fresh:Walk:Moving:100:0:0");
    assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());
}

#[test]
fn skin_playback_dispatches_real_markers_after_root_motion_and_drops_disabled_delivery() {
    let mut app = App::new();
    app.add_plugin(AnimPlugin).add_plugin(crate::ScenePlugin);
    app.world.resource_mut::<me_app::Time>().fixed_dt = 0.25;
    let walker = actor(&mut app.world, "Walker", &["assets/healthy.js"]);
    let bystander = actor(&mut app.world, "Bystander", &["assets/healthy.js"]);

    let mut animator = AnimatorStateMachine::new("Walk");
    animator.add_clip(AnimationClip { name: "Walk".into(), duration: 1.0, looping: false,
        tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(),
            JointPose { translation: Vec3::X * 4.0, scale: Vec3::splat(5.0), ..Default::default() }])],
        morph_tracks: Vec::new() });
    let mut controller = AnimatorController::idle();
    controller.current_state = "Moving".into();
    controller.default_state = "Moving".into();
    let mut moving = AnimatorStateNode::empty("Moving".into(), [0.0; 2]);
    moving.motion = "Walk".into();
    moving.looping = false;
    moving.events_3d = vec![marker(0, 0, "record", "head"), marker(250, 0, "record", "quarter"),
        marker(750, 0, "record", "muted"), marker(1000, 0, "record", "tail")];
    controller.states = vec![moving];
    let skeleton = Skeleton { joints: vec![Joint { name: "Root".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: JointPose::default() }] };
    app.world.entity_mut(walker).insert((SkinPlayback3D, animator, controller, skeleton, SkinMatrices::default(), RootMotion3D::new(0)));
    start_scripts(&mut app);

    app.tick_fixed_once();
    assert_eq!(text(&app.world, walker), "fixed|head:Walk:Moving:0:0:11|quarter:Walk:Moving:250:0:11");
    assert_eq!(text(&app.world, bystander), "fixed");
    assert_eq!(app.world.get::<RootMotion3D>(walker).unwrap().delta.translation, Vec3::X);
    assert_eq!(app.world.get::<SkinMatrices>(walker).unwrap().model_space, [Mat4::from_scale(Vec3::splat(2.0))]);
    assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());

    app.tick_fixed_once();
    assert_eq!(text(&app.world, walker), "fixed");
    app.world.get_non_send_mut::<ScriptHost>().unwrap().enabled = false;
    app.tick_fixed_once();
    assert_eq!(app.world.get::<LocalTransform>(walker).unwrap().translation[0], 13.0);
    assert_eq!(text(&app.world, walker), "fixed");
    assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());

    app.world.get_non_send_mut::<ScriptHost>().unwrap().enabled = true;
    app.tick_fixed_once();
    assert_eq!(text(&app.world, walker), "fixed|tail:Walk:Moving:1000:0:14");
    app.tick_fixed_once();
    assert_eq!(text(&app.world, walker), "fixed");
    assert_eq!(app.world.get::<LocalTransform>(walker).unwrap().translation[0], 14.0);
    assert_eq!(text(&app.world, bystander), "fixed");
    assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());
}
