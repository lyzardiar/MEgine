//! Tests for 24 generic properties, per-key curves/tangents, MEBIN02, transitions, and 1D blend trees.

use super::*;
use crate::{RectTransform, UiCanvas, capture_scene_snapshot, restore_scene_snapshot};
use bevy_ecs::prelude::*;
use me_anim::{
    CurveInterpMode,
    anim2d::{
        AnimationClip2D, ClipRef, ControllerRef, GenericProperty, KeyCurve2D,
        Track2D, TrackProperty2D, TrackValue2D, TransitionBlend2D, WrapMode2D,
    },
    controller::{AnimatorController, AnimatorTransition, BlendTree1D, BlendTreeChild1D, ConditionOp, ParamCondition},
};
use me_app::{App, Time};
use me_asset::{AssetMeta, ImporterKind};
use me_audio::AudioSource;
use me_base::{AssetGuid, EulerRot, Quat};
use me_ecs::{LocalTransform, ParentEntity};
use me_render::{Camera3D, DirectionalLight, Light2D, MeshRenderer, PointLight, PostProcessVolume3D, SpotLight};
use std::{fs, path::PathBuf, sync::atomic::{AtomicUsize, Ordering}};

struct TempProject(PathBuf);

impl TempProject {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("mengine-generic-anim-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn write_asset(&self, file: &str, bytes: &[u8], importer: ImporterKind) -> AssetGuid {
        let rel = format!("assets/{file}");
        let path = self.0.join(&rel);
        fs::write(&path, bytes).unwrap();
        let meta = AssetMeta::for_path(&rel, importer);
        meta.write(&path).unwrap();
        meta.guid
    }
    fn write_clip(&self, file: &str, clip: &AnimationClip2D) -> ClipRef {
        ClipRef { guid: self.write_asset(file, clip.to_ron().unwrap().as_bytes(), ImporterKind::Animation2DClip), path: format!("assets/{file}") }
    }
    fn write_controller(&self, file: &str, controller: &AnimatorController) -> ControllerRef {
        ControllerRef { guid: self.write_asset(file, ron::to_string(controller).unwrap().as_bytes(), ImporterKind::AnimatorController), path: format!("assets/{file}") }
    }
}

impl Drop for TempProject {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn generic_track(slot: u32, prop: GenericProperty, keys: impl IntoIterator<Item = (u32, TrackValue2D)>) -> Track2D {
    let mut kind = TrackProperty2D::Generic(prop).empty_kind();
    for (tick, value) in keys { assert!(kind.upsert_key(tick, value), "failed to insert key for {prop:?}"); }
    Track2D::new(slot, kind)
}

fn sample_target_value(prop: GenericProperty) -> TrackValue2D {
    use GenericProperty::*;
    use TrackValue2D::{Scalar as S, Vec2 as V2, Vec3 as V3};
    match prop {
        LocalScale => V3([2.0, 3.0, 4.0]), LocalRotationZ => S(45.0), RectSizeDelta => V2([320.0, 180.0]),
        MeshBaseColor => V3([0.2, 0.4, 0.8]), MeshOpacity => S(0.6), MeshMetallic => S(0.75), MeshRoughness => S(0.35), MeshEmissive => V3([2.5, 1.0, 0.25]),
        PointLightColor => V3([0.1, 0.5, 0.9]), PointLightIntensity => S(12.5), PointLightRange => S(24.0),
        DirLightColor => V3([0.9, 0.8, 0.7]), DirLightIntensity => S(4.25),
        SpotLightColor => V3([0.3, 0.7, 0.2]), SpotLightIntensity => S(22.0), SpotLightRange => S(18.5),
        Light2DColor => V3([0.4, 0.6, 0.8]), Light2DIntensity => S(3.5), Light2DRadius => S(8.5),
        CameraFov => S(75.0), CameraOrthoSize => S(11.0), AudioVolume => S(0.65), AudioPitch => S(1.375), PostProcessWeight => S(0.45),
    }
}

fn spawn_all_components(world: &mut World) -> (Entity, Entity) {
    let target3d = world.spawn((
        LocalTransform::from_trs(me_base::Vec3::ZERO, Quat::from_euler(EulerRot::XYZ, 0.2, -0.3, 0.0), me_base::Vec3::ONE),
        MeshRenderer::default(), PointLight::default(), DirectionalLight::default(), SpotLight::default(),
        Light2D::default(), Camera3D::default(), AudioSource::default(), PostProcessVolume3D::default(),
    )).id();
    let canvas = world.spawn(UiCanvas::default()).id();
    let rect_child = world.spawn((ParentEntity(canvas), RectTransform::default())).id();
    (target3d, rect_child)
}

fn bind_two(world: &mut World, owner: Entity, a: Entity, b: Entity, driver: AnimationDriver2D) {
    let mut player = AnimationPlayer2D::default();
    player.driver = driver;
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(a)));
    player.set_binding(2, Some(RuntimeAnimationTarget2D::bind(b)));
    world.entity_mut(owner).insert(player);
}

#[test]
fn all_24_generic_properties_preview_runtime_and_diagnostics() {
    let project = TempProject::new();
    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    let (target3d, rect_child) = spawn_all_components(&mut app.world);
    let owner = app.world.spawn(LocalTransform::IDENTITY).id();
    let tracks: Vec<Track2D> = GenericProperty::ALL.into_iter()
        .map(|prop| generic_track(if prop.is_canvas() { 2 } else { 1 }, prop, [(0, sample_target_value(prop))]))
        .collect();
    let clip = AnimationClip2D { duration_ticks: 10, tracks, ..Default::default() };
    let clip_ref = project.write_clip("All24.anim2d.ron", &clip);
    bind_two(&mut app.world, owner, target3d, rect_child, AnimationDriver2D::Timeline(clip_ref.clone()));

    let author_before = capture_scene_snapshot(&mut app.world, "before");
    let pose = sample_animation_preview_2d(&app.world, owner, clip_ref.guid, &clip, 0.0, &Default::default());
    assert!(pose.diagnostics().is_empty(), "{:?}", pose.diagnostics());
    assert_eq!(pose.writes().len(), 24);

    let mut preview = World::new();
    let remap = restore_scene_snapshot(&mut preview, &author_before);
    let id_map = [target3d, rect_child].into_iter()
        .map(|entity| (entity.to_bits(), remap[&crate::record_keys::record_id(&app.world, entity)]))
        .collect();
    pose.apply_to_preview(&mut preview, &id_map);

    let (p3d, p_rect) = (id_map[&target3d.to_bits()], id_map[&rect_child.to_bits()]);
    assert_eq!(preview.get::<LocalTransform>(p3d).unwrap().scale, [2.0, 3.0, 4.0]);
    assert_eq!(preview.get::<RectTransform>(p_rect).unwrap().size_delta, [320.0, 180.0]);
    assert_eq!(preview.get::<MeshRenderer>(p3d).unwrap().base_color, [0.2, 0.4, 0.8, 0.6]);
    assert_eq!(preview.get::<MeshRenderer>(p3d).unwrap().emissive, [2.5, 1.0, 0.25]);
    assert_eq!(preview.get::<PointLight>(p3d).unwrap().intensity, 12.5);
    assert_eq!(preview.get::<DirectionalLight>(p3d).unwrap().intensity, 4.25);
    assert_eq!(preview.get::<SpotLight>(p3d).unwrap().range, 18.5);
    assert_eq!(preview.get::<Light2D>(p3d).unwrap().outer_radius, 8.5);
    assert_eq!(preview.get::<Camera3D>(p3d).unwrap().fov_y_degrees, 75.0);
    assert_eq!(preview.get::<AudioSource>(p3d).unwrap().pitch, f64::from(1.375_f32));
    assert_eq!(preview.get::<PostProcessVolume3D>(p3d).unwrap().weight, 0.45);
    assert_eq!(app.world.get::<MeshRenderer>(target3d).unwrap().roughness, MeshRenderer::default().roughness);
    assert_eq!(app.world.get::<Camera3D>(target3d).unwrap().fov_y_degrees, Camera3D::default().fov_y_degrees);

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert_eq!(app.world.get::<MeshRenderer>(target3d).unwrap().metallic, 0.75);
    assert_eq!(app.world.get::<PointLight>(target3d).unwrap().color, [0.1, 0.5, 0.9]);
    assert_eq!(app.world.get::<Camera3D>(target3d).unwrap().orthographic_size, 11.0);
    assert_eq!(app.world.get::<AudioSource>(target3d).unwrap().volume, 0.65);
    assert_eq!(app.world.get::<RectTransform>(rect_child).unwrap().size_delta, [320.0, 180.0]);
    for prop in GenericProperty::ALL {
        let target = if prop.is_canvas() { rect_child } else { target3d };
        let expected = AnimationValue2D::from(sample_target_value(prop));
        let actual = AnimationChannel2D { target, property: TrackProperty2D::Generic(prop) }.read(&app.world).unwrap();
        match (expected, actual) {
            (AnimationValue2D::Scalar(e), AnimationValue2D::Scalar(a)) => assert!((e - a).abs() < 1e-3, "{prop:?}: {e} vs {a}"),
            (e, a) => assert_eq!(a, e, "{prop:?}"),
        }
    }
    AnimationRuntime2D::stop(&mut app.world);
    assert_eq!(app.world.get::<MeshRenderer>(target3d).unwrap().metallic, MeshRenderer::default().metallic);
    assert_eq!(app.world.get::<RectTransform>(rect_child).unwrap().size_delta, RectTransform::default().size_delta);

    let bare = app.world.spawn((LocalTransform::IDENTITY, RectTransform::default())).id();
    let probe_owner = app.world.spawn(LocalTransform::IDENTITY).id();
    let diag_clip = AnimationClip2D {
        tracks: vec![
            generic_track(1, GenericProperty::RectSizeDelta, [(0, TrackValue2D::Vec2([10.0, 20.0]))]),
            generic_track(1, GenericProperty::PointLightIntensity, [(0, TrackValue2D::Scalar(3.0))]),
        ],
        ..Default::default()
    };
    let mut probe_player = AnimationPlayer2D::default();
    probe_player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(bare)));
    app.world.entity_mut(probe_owner).insert(probe_player);
    let diags = sample_animation_preview_2d(&app.world, probe_owner, AssetGuid::from_hash(b"diag"), &diag_clip, 0.0, &Default::default());
    assert!(diags.diagnostics().iter().any(|d| d.key.property == Some(TrackProperty2D::Generic(GenericProperty::RectSizeDelta)) && d.key.kind == AnimationFaultKind2D::UnsupportedTargetProperty));
    assert!(diags.diagnostics().iter().any(|d| d.key.property == Some(TrackProperty2D::Generic(GenericProperty::PointLightIntensity)) && d.key.kind == AnimationFaultKind2D::ComponentMissing));
}

#[test]
fn light2d_radius_audio_pitch_and_rotation_z_preserve_invariants() {
    let mut world = World::new();
    let entity = world.spawn((
        LocalTransform::from_trs(me_base::Vec3::ZERO, Quat::from_euler(EulerRot::YXZ, -0.4, 0.25, 0.1), me_base::Vec3::ONE),
        Light2D { inner_radius: 4.0, outer_radius: 8.0, ..Default::default() },
        AudioSource { pitch: 1.0, ..Default::default() },
    )).id();

    let radius_ch = AnimationChannel2D { target: entity, property: TrackProperty2D::Generic(GenericProperty::Light2DRadius) };
    radius_ch.write(&mut world, &AnimationValue2D::Scalar(2.0));
    let light = world.get::<Light2D>(entity).unwrap();
    assert_eq!((light.outer_radius, light.inner_radius), (2.0, 2.0));

    let pitch_ch = AnimationChannel2D { target: entity, property: TrackProperty2D::Generic(GenericProperty::AudioPitch) };
    pitch_ch.write(&mut world, &AnimationValue2D::Scalar(1.625));
    assert_eq!(world.get::<AudioSource>(entity).unwrap().pitch, 1.625_f64);
    assert_eq!(pitch_ch.read(&world), Some(AnimationValue2D::Scalar(1.625)));

    let rot_ch = AnimationChannel2D { target: entity, property: TrackProperty2D::Generic(GenericProperty::LocalRotationZ) };
    rot_ch.write(&mut world, &AnimationValue2D::Scalar(35.0));
    let (ry, rx, rz) = Quat::from_array(world.get::<LocalTransform>(entity).unwrap().rotation).to_euler(EulerRot::YXZ);
    assert!((rx - 0.25).abs() < 1e-4 && (ry + 0.4).abs() < 1e-4 && (rz.to_degrees() - 35.0).abs() < 1e-3);

    let mut record = capture_scene_snapshot(&mut world, "rec").entities.into_iter().next().unwrap();
    record.light_2d.as_mut().unwrap().inner_radius = 6.0;
    radius_ch.write_record(&mut record, &AnimationValue2D::Scalar(1.5));
    assert_eq!((record.light_2d.as_ref().unwrap().outer_radius, record.light_2d.as_ref().unwrap().inner_radius), (1.5, 1.5));
    rot_ch.write_record(&mut record, &AnimationValue2D::Scalar(-20.0));
    let (ry2, rx2, rz2) = Quat::from_array(record.rotation).to_euler(EulerRot::YXZ);
    assert!((rx2 - 0.25).abs() < 1e-4 && (ry2 + 0.4).abs() < 1e-4 && (rz2.to_degrees() + 20.0).abs() < 1e-3);
}

#[test]
fn hermite_and_mixed_segment_modes_play_from_mebin02_clip() {
    let mut track = generic_track(1, GenericProperty::PointLightIntensity, [
        (0, TrackValue2D::Scalar(2.0)),
        (30, TrackValue2D::Scalar(10.0)),
        (60, TrackValue2D::Scalar(10.0)),
        (120, TrackValue2D::Scalar(10.0)),
    ]);
    assert!(track.set_key_curve(0, KeyCurve2D { mode: Some(CurveInterpMode::Stepped), ..Default::default() }));
    assert!(track.set_key_curve(30, KeyCurve2D { mode: Some(CurveInterpMode::Linear), ..Default::default() }));
    let mut c60 = KeyCurve2D { mode: Some(CurveInterpMode::Smooth), ..Default::default() };
    c60.out_tangent[0] = Some(12.0);
    let mut c120 = KeyCurve2D::default();
    c120.in_tangent[0] = Some(-4.0);
    assert!(track.set_key_curve(60, c60));
    assert!(track.set_key_curve(120, c120));

    let clip = AnimationClip2D { ticks_per_second: 30, duration_ticks: 120, wrap_mode: WrapMode2D::Once, tracks: vec![track], ..Default::default() };
    let encoded = clip.encode_bin().unwrap();
    assert!(encoded.starts_with(b"MEBIN02\0"));
    let (decoded, diags) = AnimationClip2D::from_bytes(&encoded).unwrap();
    assert!(diags.is_empty(), "{diags:?}");

    let project = TempProject::new();
    let guid = project.write_asset("Curved.anim2d.ron", &encoded, ImporterKind::Animation2DClip);
    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    let light = app.world.spawn((LocalTransform::IDENTITY, PointLight::default())).id();
    let owner = app.world.spawn(LocalTransform::IDENTITY).id();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(ClipRef { guid, path: "assets/Curved.anim2d.ron".into() });
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(light)));
    app.world.entity_mut(owner).insert(player);

    let s15 = sample_animation_preview_2d(&app.world, owner, guid, &decoded, 15.0, &Default::default());
    assert_eq!(s15.writes()[0].value, AnimationValue2D::Scalar(2.0));
    let s90 = sample_animation_preview_2d(&app.world, owner, guid, &decoded, 90.0, &Default::default());
    let AnimationValue2D::Scalar(v90) = s90.writes()[0].value else { panic!() };
    assert!((v90 - 14.0).abs() < 1e-4, "expected 14.0, got {v90}");

    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 30.0;
    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert_eq!(app.world.get::<PointLight>(light).unwrap().intensity, 2.0);
    for _ in 0..15 { app.tick_fixed_once(); }
    assert_eq!(app.world.get::<PointLight>(light).unwrap().intensity, 2.0);
    for _ in 15..90 { app.tick_fixed_once(); }
    let intensity = app.world.get::<PointLight>(light).unwrap().intensity;
    assert!((intensity - 14.0).abs() < 1e-3, "runtime expected 14.0, got {intensity}");
}

#[test]
fn transition_crossfade_and_blend_tree_1d_mix_and_clamp_generic_properties() {
    let project = TempProject::new();
    let make_clip = |file, intensity, rgb: [f32; 3], scale: [f32; 3]| project.write_clip(file, &AnimationClip2D {
        ticks_per_second: 16, duration_ticks: 16, wrap_mode: WrapMode2D::Loop,
        tracks: vec![
            generic_track(1, GenericProperty::PointLightIntensity, [(0, TrackValue2D::Scalar(intensity))]),
            generic_track(1, GenericProperty::MeshBaseColor, [(0, TrackValue2D::Vec3(rgb))]),
            generic_track(1, GenericProperty::LocalScale, [(0, TrackValue2D::Vec3(scale))]),
        ],
        ..Default::default()
    });
    let (low, high, burst) = (
        make_clip("Low.anim2d.ron", 0.0, [0.0, 0.2, 0.4], [1.0, 1.0, 1.0]),
        make_clip("High.anim2d.ron", 10.0, [1.0, 0.6, 0.8], [3.0, 5.0, 7.0]),
        make_clip("Burst.anim2d.ron", 20.0, [1.0, 1.0, 1.0], [5.0, 5.0, 5.0]),
    );
    let mut graph = AnimatorController::default();
    graph.states.truncate(2);
    graph.parameters[0].name = "Blend".into();
    graph.parameters[1].name = "Go".into();
    graph.default_state = "Move".into();
    graph.states[0].name = "Move".into(); graph.states[0].looping = true;
    graph.states[0].blend_tree_1d = Some(BlendTree1D { parameter: "Blend".into(), children: vec![BlendTreeChild1D { threshold: 0.0, clip: low }, BlendTreeChild1D { threshold: 1.0, clip: high }] });
    graph.states[1].name = "Burst".into(); graph.states[1].looping = true; graph.states[1].motion_2d = Some(burst);
    graph.transitions = vec![AnimatorTransition {
        from_state: "Move".into(), to_state: "Burst".into(), duration: 0.0,
        blend_2d: TransitionBlend2D { duration_sec: 0.25, ..Default::default() },
        has_exit_time: false, exit_time: 0.0,
        condition: Some(ParamCondition { param: "Go".into(), op: ConditionOp::IfTrue, threshold: 0.0 }),
    }];
    let ctrl_ref = project.write_controller("Generic.controller.ron", &graph);

    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    let target = app.world.spawn((LocalTransform::IDENTITY, PointLight::default(), MeshRenderer::default())).id();
    let owner = app.world.spawn(LocalTransform::IDENTITY).id();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Animator(ctrl_ref);
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(target)));
    app.world.entity_mut(owner).insert(player);

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    app.world.resource_mut::<AnimationRuntime2D>().animator_mut(owner).unwrap().set_float("Blend", 0.5);
    app.tick_fixed_once();

    assert!((app.world.get::<PointLight>(target).unwrap().intensity - 5.0).abs() < 1e-4);
    let color = app.world.get::<MeshRenderer>(target).unwrap().base_color;
    assert!((color[0] - 0.5).abs() < 1e-4 && (color[1] - 0.4).abs() < 1e-4 && (color[2] - 0.6).abs() < 1e-4);
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().scale, [2.0, 3.0, 4.0]);

    app.world.resource_mut::<AnimationRuntime2D>().animator_mut(owner).unwrap().set_bool("Go", true);
    app.tick_fixed_once();
    assert!((app.world.get::<PointLight>(target).unwrap().intensity - 12.5).abs() < 1e-3);
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().scale, [3.5, 4.0, 4.5]);
    app.tick_fixed_once();
    assert!((app.world.get::<PointLight>(target).unwrap().intensity - 20.0).abs() < 1e-4);
}

#[test]
fn mesh_emissive_vec3_hdr_animates_and_restores_without_hue_loss() {
    let project = TempProject::new();
    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    let initial = [2.0, 0.4, 0.0];
    let target_hdr = [0.1, 3.5, 1.2];
    let target = app.world.spawn((
        LocalTransform::IDENTITY,
        MeshRenderer { emissive: initial, ..Default::default() },
    )).id();
    let owner = app.world.spawn(LocalTransform::IDENTITY).id();
    let clip = AnimationClip2D {
        duration_ticks: 10,
        tracks: vec![generic_track(1, GenericProperty::MeshEmissive, [(0, TrackValue2D::Vec3(target_hdr))])],
        ..Default::default()
    };
    let clip_ref = project.write_clip("EmissiveHdr.anim2d.ron", &clip);
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(clip_ref);
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(target)));
    app.world.entity_mut(owner).insert(player);

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert_eq!(app.world.get::<MeshRenderer>(target).unwrap().emissive, target_hdr);

    let snapshot = capture_scene_snapshot(&mut app.world, "hdr");
    let rec = snapshot.entities.iter().find(|r| r.mesh.is_some()).unwrap();
    assert_eq!(rec.mesh.as_ref().unwrap().emissive, initial);

    AnimationRuntime2D::stop(&mut app.world);
    assert_eq!(app.world.get::<MeshRenderer>(target).unwrap().emissive, initial);

    // Negative HDR channels are clamped to 0.0 while preserving positive channels.
    let ch = AnimationChannel2D { target, property: TrackProperty2D::Generic(GenericProperty::MeshEmissive) };
    ch.write(&mut app.world, &AnimationValue2D::Vec3([-1.0, 2.5, 0.25]));
    assert_eq!(app.world.get::<MeshRenderer>(target).unwrap().emissive, [0.0, 2.5, 0.25]);
}

#[test]
fn light2d_radius_restores_original_inner_radius_on_release_stop_and_capture() {
    let project = TempProject::new();
    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    let target = app.world.spawn((
        LocalTransform::IDENTITY,
        Light2D { inner_radius: 2.0, outer_radius: 5.0, ..Default::default() },
    )).id();
    let owner = app.world.spawn(LocalTransform::IDENTITY).id();
    let clip = AnimationClip2D {
        duration_ticks: 10,
        tracks: vec![generic_track(1, GenericProperty::Light2DRadius, [(0, TrackValue2D::Scalar(0.5))])],
        ..Default::default()
    };
    let clip_ref = project.write_clip("LightRadius.anim2d.ron", &clip);
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(clip_ref);
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(target)));
    app.world.entity_mut(owner).insert(player);

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    let light = app.world.get::<Light2D>(target).unwrap();
    assert_eq!((light.inner_radius, light.outer_radius), (0.5, 0.5));

    let snapshot = capture_scene_snapshot(&mut app.world, "light2d");
    let rec = snapshot.entities.iter().find(|r| r.light_2d.is_some()).unwrap();
    let saved = rec.light_2d.as_ref().unwrap();
    assert_eq!((saved.inner_radius, saved.outer_radius), (2.0, 5.0));

    // Release channel via stop_player.
    AnimationRuntime2D::stop_player(&mut app.world, owner);
    let light = app.world.get::<Light2D>(target).unwrap();
    assert_eq!((light.inner_radius, light.outer_radius), (2.0, 5.0));

    // Re-play and release via AnimationRuntime2D::stop.
    AnimationRuntime2D::play(&mut app.world, owner);
    let light = app.world.get::<Light2D>(target).unwrap();
    assert_eq!((light.inner_radius, light.outer_radius), (0.5, 0.5));
    AnimationRuntime2D::stop(&mut app.world);
    let light = app.world.get::<Light2D>(target).unwrap();
    assert_eq!((light.inner_radius, light.outer_radius), (2.0, 5.0));
}

#[test]
fn local_rotation_z_uses_yxz_and_losslessly_restores_quaternion_baseline() {
    let project = TempProject::new();
    let mut app = App::new();
    app.add_plugin(AnimationPlugin2D);
    let (x_deg, y_deg, z_deg) = (30.0_f32, 45.0_f32, 10.0_f32);
    let initial_q = Quat::from_euler(EulerRot::YXZ, y_deg.to_radians(), x_deg.to_radians(), z_deg.to_radians()).normalize();
    let initial_raw = initial_q.to_array();
    let target = app.world.spawn(LocalTransform::from_trs(me_base::Vec3::ZERO, initial_q, me_base::Vec3::ONE)).id();
    let owner = app.world.spawn(LocalTransform::IDENTITY).id();
    let clip = AnimationClip2D {
        duration_ticks: 10,
        tracks: vec![generic_track(1, GenericProperty::LocalRotationZ, [(0, TrackValue2D::Scalar(90.0))])],
        ..Default::default()
    };
    let clip_ref = project.write_clip("RotZ.anim2d.ron", &clip);
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(clip_ref);
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(target)));
    app.world.entity_mut(owner).insert(player);

    let assets = AnimationAssets2D::load(&mut app.world, &project.0).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    let (ry, rx, rz) = Quat::from_array(app.world.get::<LocalTransform>(target).unwrap().rotation).to_euler(EulerRot::YXZ);
    assert!((rx.to_degrees() - x_deg).abs() < 1e-3, "X jumped: {}", rx.to_degrees());
    assert!((ry.to_degrees() - y_deg).abs() < 1e-3, "Y jumped: {}", ry.to_degrees());
    assert!((rz.to_degrees() - 90.0).abs() < 1e-3, "Z unexpected: {}", rz.to_degrees());

    let snapshot = capture_scene_snapshot(&mut app.world, "rot");
    let target_key = crate::record_keys::record_id(&app.world, target);
    let rec = snapshot.entities.iter().find(|r| r.stable_id == target_key).unwrap();
    assert_eq!(rec.rotation.map(f32::to_bits), initial_raw.map(f32::to_bits));

    // Release channel via stop_player.
    AnimationRuntime2D::stop_player(&mut app.world, owner);
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().rotation.map(f32::to_bits), initial_raw.map(f32::to_bits));

    // Re-play and release via AnimationRuntime2D::stop.
    AnimationRuntime2D::play(&mut app.world, owner);
    AnimationRuntime2D::stop(&mut app.world);
    assert_eq!(app.world.get::<LocalTransform>(target).unwrap().rotation.map(f32::to_bits), initial_raw.map(f32::to_bits));

    // Zero quaternion falls back safely without NaN.
    let mut bad = app.world.get_mut::<LocalTransform>(target).unwrap();
    bad.rotation = [0.0; 4];
    drop(bad);
    let rot_ch = AnimationChannel2D { target, property: TrackProperty2D::Generic(GenericProperty::LocalRotationZ) };
    assert_eq!(rot_ch.read(&app.world), Some(AnimationValue2D::Scalar(0.0)));
    rot_ch.write(&mut app.world, &AnimationValue2D::Scalar(45.0));
    let written = Quat::from_array(app.world.get::<LocalTransform>(target).unwrap().rotation);
    assert!(written.is_finite() && (written.length() - 1.0).abs() < 1e-5);
}
