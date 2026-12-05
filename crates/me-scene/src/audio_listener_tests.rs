use crate::{ScenePlugin, resolve_scene_audio_listener};
use me_app::App;
use me_audio::{AudioClipRef, AudioEngine, AudioListener, AudioPlugin, AudioSource, begin_play_session};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, SceneRecordId, World, WorldTransform};
use me_render::Camera3D;

fn spawn(world: &mut World, id: Option<u64>, order: Option<u32>, camera: Option<bool>, enabled: bool, x: f32) -> Entity {
    let mut pose = WorldTransform::IDENTITY;
    pose.matrix[0] = 0.0;
    pose.matrix[1] = 2.0;
    pose.matrix[12] = x;
    let mut entity = world.spawn((pose, AudioListener { enabled }));
    if let Some(id) = id { entity.insert(SceneRecordId(id)); }
    if let Some(order) = order { entity.insert(HierarchyOrder(order)); }
    if let Some(active) = camera { entity.insert(Camera3D { active, ..Default::default() }); }
    entity.id()
}

fn assert_frame(app: &mut App, case: &str, expected: Option<(Entity, u64, u8, f32)>, conflicts: &[Entity], ids: &[u64], warnings: (u64, u64)) {
    app.tick(1.0 / 60.0);
    let audio = app.world.non_send::<AudioEngine>();
    let actual = audio.listener_telemetry();
    assert_eq!(*actual, resolve_scene_audio_listener(&app.world), "{case} editor/runtime parity");
    let (entity, id, tier, position, right) = expected.map_or((None, None, None, Vec3::ZERO, Vec3::X), |(entity, id, tier, x)| {
        (Some(entity), Some(id), Some(tier), Vec3::X * x, Vec3::Y)
    });
    assert_eq!((actual.active, actual.active_record_id, actual.tier, actual.position, actual.right), (entity, id, tier, position, right), "{case} winner and pose");
    assert_eq!((actual.conflicts.as_slice(), actual.conflict_record_ids.as_slice()), (conflicts, ids), "{case} conflict order");
    let stats = audio.stats();
    assert_eq!((stats.listener_conflict_warnings, stats.no_active_listener_warnings), warnings, "{case} warning count");
}

#[test]
fn listener_selection_round3_truth_table() {
    let mut app = App::new();
    app.add_plugin(AudioPlugin { headless: true }).add_plugin(ScenePlugin);
    let a = spawn(&mut app.world, Some(1), Some(0), Some(true), true, 1.0);
    assert_frame(&mut app, "L-SEL-01", Some((a, 1, 0, 1.0)), &[], &[], (0, 0));

    app.world.entity_mut(a).insert(SceneRecordId(10));
    let b = spawn(&mut app.world, Some(20), Some(1), Some(false), true, 2.0);
    assert_frame(&mut app, "L-SEL-02", Some((a, 10, 0, 1.0)), &[], &[], (0, 0));
    app.world.get_mut::<Camera3D>(a).unwrap().active = false;
    app.world.get_mut::<Camera3D>(b).unwrap().active = true;
    assert_frame(&mut app, "L-SEL-03", Some((b, 20, 0, 2.0)), &[], &[], (0, 0));
    app.world.get_mut::<Camera3D>(a).unwrap().active = true;
    assert_frame(&mut app, "L-SEL-04", Some((a, 10, 0, 1.0)), &[b], &[10, 20], (1, 0));
    app.world.entity_mut(a).insert(HierarchyOrder(2));
    assert_frame(&mut app, "L-SEL-04 reordered", Some((b, 20, 0, 2.0)), &[a], &[20, 10], (1, 0));

    app.world.despawn(b);
    app.world.entity_mut(a).insert((SceneRecordId(1), HierarchyOrder(0), AudioListener { enabled: false }));
    let ear = spawn(&mut app.world, Some(30), Some(3), None, true, 3.0);
    assert_frame(&mut app, "L-SEL-05", Some((ear, 30, 0, 3.0)), &[], &[], (1, 0));

    app.world.despawn(a);
    let rig = app.world.spawn(SceneActive(false)).id();
    let child = spawn(&mut app.world, Some(11), Some(1), None, true, 1.0);
    app.world.entity_mut(child).insert((ParentEntity(rig), SceneActive(true)));
    app.world.entity_mut(ear).insert((SceneRecordId(40), HierarchyOrder(4)));
    assert_frame(&mut app, "L-SEL-06", Some((ear, 40, 0, 3.0)), &[], &[], (1, 0));

    app.world.despawn(ear);
    let boom = spawn(&mut app.world, Some(5), Some(0), None, true, 5.0);
    let main = spawn(&mut app.world, Some(1), Some(2), Some(true), true, 1.0);
    assert_frame(&mut app, "L-SEL-07", Some((boom, 5, 0, 5.0)), &[main], &[5, 1], (2, 0));

    app.world.despawn(boom);
    app.world.entity_mut(main).insert((SceneRecordId(10), HierarchyOrder(1)));
    app.world.get_mut::<Camera3D>(main).unwrap().active = false;
    let standby = spawn(&mut app.world, Some(20), Some(2), Some(false), true, 2.0);
    begin_play_session(&mut app.world);
    assert_frame(&mut app, "L-SEL-08", Some((main, 10, 1, 1.0)), &[standby], &[10, 20], (3, 0));
    app.world.entity_mut(standby).remove::<Camera3D>();
    assert_frame(&mut app, "L-SEL-08 removed camera", Some((standby, 20, 0, 2.0)), &[], &[], (3, 0));

    app.world.despawn(main);
    app.world.despawn(standby);
    let mut dynamic = [(spawn(&mut app.world, None, None, None, true, 1.0), 1.0), (spawn(&mut app.world, None, None, None, true, 2.0), 2.0)];
    dynamic.sort_by_key(|(entity, _)| entity.to_bits());
    let [(first, x), (second, _)] = dynamic;
    assert_frame(&mut app, "L-SEL-09", Some((first, first.to_bits(), 0, x)), &[second], &[first.to_bits(), second.to_bits()], (4, 0));

    app.world.entity_mut(first).remove::<AudioListener>();
    app.world.despawn(second);
    app.world.spawn((AudioListener { enabled: false }, WorldTransform::IDENTITY));
    app.world.spawn(AudioListener::default());
    app.world.spawn(AudioSource { clip: AudioClipRef::BuiltIn("beep".into()), play_on_awake: true, spatial: false, looping: true, ..Default::default() });
    assert_frame(&mut app, "L-SEL-10 with only a non-spatial source", None, &[], &[], (4, 0));
    app.world.spawn(AudioSource { clip: AudioClipRef::BuiltIn("beep".into()), play_on_awake: true, looping: true, ..Default::default() });
    assert_frame(&mut app, "L-SEL-10 with a playing source", None, &[], &[], (4, 1));
    assert_frame(&mut app, "L-SEL-10 deduplication", None, &[], &[], (4, 1));
    app.world.entity_mut(first).insert(AudioListener::default());
    assert_frame(&mut app, "L-SEL-10 same-frame recovery", Some((first, first.to_bits(), 0, x)), &[], &[], (4, 1));
    app.world.despawn(first);
    assert_frame(&mut app, "L-SEL-10 new fallback interval", None, &[], &[], (4, 2));
}

#[test]
fn listener_frame_uses_same_frame_hierarchy_and_transform() {
    let mut app = App::new();
    app.add_plugin(ScenePlugin).add_plugin(AudioPlugin { headless: true });
    let parent = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let a = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(parent), SceneRecordId(10), Camera3D::default())).id();
    let b = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneRecordId(20), Camera3D::default(), AudioListener::default())).id();
    let emitter = app.world.spawn((LocalTransform::from_translation(Vec3::new(8.0, -1.0, 0.0)), WorldTransform::IDENTITY, AudioSource {
        clip_id: "camera-switch".into(), play_on_awake: true, looping: true, min_distance: 10.0, ..Default::default()
    })).id();
    begin_play_session(&mut app.world);
    {
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        let mut clip = me_audio::generate_sine_clip(100.0, 0.1, 48_000);
        clip.frames = vec![me_audio::Frame::from_mono(0.25); 4_800].into();
        audio.register_clip("camera-switch", clip);
        audio.set_mock_capture_capacity(800);
    }
    app.tick(1.0 / 60.0);
    let mut pcm = [0.0; 1600];
    let id = {
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        assert_eq!(audio.listener_telemetry().active, Some(b));
        assert_eq!(audio.drain_mock_capture(&mut pcm), 800);
        assert!(pcm[1025] > 0.34 && pcm[1024] < 0.03);
        audio.entity_voice(emitter).unwrap()
    };

    app.world.entity_mut(a).insert(AudioListener::default());
    app.world.get_mut::<Camera3D>(b).unwrap().active = false;
    app.world.entity_mut(parent).insert(LocalTransform::from_trs(Vec3::X * 8.0, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::ONE));
    app.tick(1.0 / 60.0);
    {
        let mut audio = app.world.non_send_mut::<AudioEngine>();
        let listener = audio.listener_telemetry();
        assert_eq!((listener.active, listener.position), (Some(a), Vec3::X * 8.0));
        assert!(listener.conflict_record_ids.is_empty());
        assert!(listener.right.distance(Vec3::Y) < 1e-6);
        assert_eq!(audio.entity_voice(emitter), Some(id));
        assert_eq!(audio.voice_telemetry(id).unwrap().cursor, 1600);
        assert_eq!(audio.drain_mock_capture(&mut pcm), 800);
        assert!(pcm[1024] > 0.34 && pcm[1025] < 0.0002);
    }

    app.world.get_mut::<Camera3D>(b).unwrap().active = true;
    app.tick(1.0 / 60.0);
    assert_eq!(app.world.non_send::<AudioEngine>().listener_telemetry().conflict_record_ids, [10, 20]);

    app.world.entity_mut(parent).insert(LocalTransform::from_trs(Vec3::X * 8.0, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(0.001, 1.0, 1.0)));
    app.tick(1.0 / 60.0);
    assert_eq!(app.world.non_send::<AudioEngine>().listener_telemetry().right, Vec3::X);
}
