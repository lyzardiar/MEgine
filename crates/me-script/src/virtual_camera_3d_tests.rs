//! Run a project import through the Player's TypeScript loader, QuickJS and staged transform writes.
use crate::{ScriptComponentType, ScriptComponents, ScriptHost, ScriptHostAdapter, ScriptPlugin, ScriptSessionOptions, ScriptSlot, VfsScriptSourceLoader, begin_play_session};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, World};
use me_platform::{MemoryMount, Vfs};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct Scene { output: Entity, target: Entity, other: Entity }

impl ScriptHostAdapter for Scene {
    fn entity_name<'w>(&self, _: &'w World, entity: Entity) -> Option<&'w str> {
        (entity == self.target).then_some("player")
    }
    fn has_native_component(&self, _: &World, entity: Entity, kind: ScriptComponentType) -> bool {
        kind == ScriptComponentType::Camera && (entity == self.output || entity == self.other)
    }
}

fn project(update: &str) -> (App, Scene) {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let script = ScriptSlot { slot_id: 1, script_path: "main.ts".into(), ..Default::default() };
    let scene = Scene {
        output: app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![script], 2))).id(),
        target: app.world.spawn(LocalTransform::from_translation(Vec3::X)).id(),
        other: app.world.spawn(LocalTransform::IDENTITY).id(),
    };
    let files = MemoryMount::new();
    files.insert("virtual_camera_3d.ts", include_bytes!("virtual_camera_3d.ts").to_vec()).unwrap();
    files.insert("main.ts", format!(r#"
        import {{ VirtualCameraRig3D }} from "./virtual_camera_3d.ts";
        export default {{
            frame: 0,
            onStart(ctx) {{
                this.rig = new VirtualCameraRig3D(ctx.entity);
                this.player = ctx.findEntityByName("player");
            }},
            onUpdate(ctx, dt) {{
                const frame = ++this.frame;
                {update}
            }}
        }};
    "#).into_bytes()).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, Arc::new(files));
    let mut options = ScriptSessionOptions::player("", None).with_adapter(scene);
    options.loader = Some(Arc::new(VfsScriptSourceLoader::from_vfs(Arc::new(vfs), &[]).unwrap()));
    begin_play_session(&mut app.world, options).unwrap();
    (app, scene)
}

fn tick(app: &mut App, scene: Scene) -> LocalTransform {
    app.tick(0.125);
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(app.world.get::<LocalTransform>(scene.other), Some(&LocalTransform::IDENTITY));
    *app.world.get::<LocalTransform>(scene.output).unwrap()
}

#[test]
fn camera_follow_quickjs_priority_world_space_and_lost_target_restore() {
    let (mut app, scene) = project(r#"
        const fallback = { id: "wide", position: [0, 0, 10], blendSeconds: 0, enabled: frame < 5 };
        const chase = { id: "chase", priority: 2, follow: this.player, offset: [0, 3, 4], blendSeconds: 0 };
        this.rig.update(ctx, [fallback, chase, { id: "tie", position: [99, 0, 0], priority: 2, enabled: frame === 1 }], dt);
    "#);
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::new(5., 0., 0.), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::splat(2.))).id();
    app.world.entity_mut(scene.target).insert(ParentEntity(parent));
    let home = LocalTransform::from_trs(Vec3::Y, Quat::from_rotation_x(0.5), Vec3::splat(1.5));
    app.world.entity_mut(scene.output).insert(home);
    let pose = tick(&mut app, scene);
    assert!(pose.translation_vec().abs_diff_eq(Vec3::new(5., 5., 4.), 1e-5));
    assert!((pose.rotation_quat() * Vec3::NEG_Z).abs_diff_eq(Vec3::new(0., -0.6, -0.8), 1e-5));
    assert_eq!(pose.scale, home.scale);
    app.world.entity_mut(parent).insert(SceneActive(false));
    assert_eq!(tick(&mut app, scene).translation, [0., 0., 10.]);
    app.world.entity_mut(parent).insert(SceneActive(true));
    app.world.get_mut::<LocalTransform>(scene.target).unwrap().translation = [2., 0., 0.];
    assert!(tick(&mut app, scene).translation_vec().abs_diff_eq(Vec3::new(5., 7., 4.), 1e-5));
    app.world.despawn(scene.target);
    assert_eq!(tick(&mut app, scene).translation, [0., 0., 10.]);
    assert_eq!(tick(&mut app, scene), home);
    app.world.entity_mut(scene.output).insert(LocalTransform::IDENTITY);
    assert_eq!(tick(&mut app, scene), LocalTransform::IDENTITY);
}

#[test]
fn camera_follow_quickjs_moving_destination_interrupted_blend_cut_and_release() {
    let (mut app, scene) = project(r#"
        const chase = { id: "chase", follow: this.player, offset: [0, 0, 8], rotation: [0, 2, 0, 0], blendSeconds: 0.5 };
        const close = { id: "close", priority: 3, enabled: frame >= 3, position: [0, 0, 20], rotation: [0, 0, 0, -1], blendSeconds: 0.25 };
        if (frame === 5) this.rig.release(ctx);
        else this.rig.update(ctx, [chase, close], frame === 4 ? 0 : dt, frame === 4 ? "cut" : "blend");
    "#);
    assert_eq!(tick(&mut app, scene).translation[2], 1.25);
    app.world.get_mut::<LocalTransform>(scene.target).unwrap().translation = [4., 0., 0.];
    let mid = tick(&mut app, scene);
    assert_eq!(mid.translation, [2., 0., 4.]);
    assert!((mid.rotation_quat() * Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_X, 1e-5));
    let interrupted = tick(&mut app, scene);
    assert_eq!(interrupted.translation, [1., 0., 12.]);
    assert!(interrupted.rotation_quat().abs_diff_eq(Quat::from_rotation_y(std::f32::consts::FRAC_PI_4), 1e-5));
    assert_eq!(tick(&mut app, scene).translation, [0., 0., 20.]);
    assert_eq!(tick(&mut app, scene), LocalTransform::IDENTITY);
}

#[test]
fn camera_follow_quickjs_retargets_same_shot_and_ignores_invalid_time() {
    let (mut app, scene) = project(r#"
        const follow = frame === 1 ? this.player : ctx.getNodeInfo(this.player).parent;
        const shot = { id: "shared", follow, offset: [0, 0, 5], blendSeconds: 0.25 };
        this.rig.update(ctx, [shot], frame === 2 ? NaN : frame === 3 ? -1 : dt, frame === 1 ? "cut" : "blend");
    "#);
    let parent = app.world.spawn(LocalTransform::from_translation(Vec3::X * 5.)).id();
    app.world.entity_mut(scene.target).insert(ParentEntity(parent));
    for x in [6., 6., 6., 5.5, 5.] {
        assert_eq!(tick(&mut app, scene).translation, [x, 0., 5.]);
    }
}

#[test]
fn camera_follow_quickjs_rejects_invalid_shots_dependencies_and_non_camera_output() {
    let (mut app, scene) = project(r#"
        const root = { id: "safe", position: [1, 2, 3], priority: -1, blendSeconds: 0 };
        const shots = [
            { id: "self", follow: ctx.entity, offset: [1, 0, 0] },
            { id: "child", follow: this.player, offset: [0, 0, 1] },
            { id: "missing", follow: null, offset: [1, 0, 0] },
            { id: "broken", follow: { lo: 1, hi: -1 }, offset: [1, 0, 0] },
            { id: "bad", position: [NaN, 0, 0] },
            { id: "overflow", position: [Number.MAX_VALUE, 0, 0] },
            { id: "zero", position: [0, 0, 0], rotation: [0, 0, 0, 0] },
            { id: "rank", priority: Infinity, position: [0, 0, 0] },
            { id: "duration", blendSeconds: -1, position: [0, 0, 0] }, root
        ];
        if (this.rig.update(ctx, shots, dt) !== "safe") throw Error("invalid winner");
        if (new VirtualCameraRig3D(this.player).update(ctx, [root], dt) !== null) throw Error("not a camera");
    "#);
    app.world.entity_mut(scene.target).insert(ParentEntity(scene.output));
    assert_eq!(tick(&mut app, scene).translation, [1., 2., 3.]);
    assert_eq!(app.world.get::<LocalTransform>(scene.target).unwrap().translation, [1., 0., 0.]);
}
