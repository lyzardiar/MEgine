use super::*;
use crate::pbr_resources::LOCAL_SHADOW_SIZE_SW;
use crate::{DirectionalLight, ExtractedCamera, ExtractedDirLight, FrameTarget, PointLight, PointLightShadows, SceneRenderer, extract_scene_system, spot_light_world_direction};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, Schedule, World, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};

fn transform(matrix: Mat4) -> WorldTransform { WorldTransform { matrix: matrix.to_cols_array() } }

fn spot(entity: Entity, light: SpotLight, position: Vec3, direction: Vec3) -> ExtractedSpotLight {
    let mut matrix = Mat4::from_translation(position);
    matrix.z_axis = (-direction).extend(0.0);
    ExtractedSpotLight::from_world_transform(entity, light, &transform(matrix)).unwrap()
}

fn local_scene() -> ExtractedScene {
    let mut scene = ExtractedScene {
        camera: ExtractedCamera { view: Mat4::IDENTITY, position: Vec3::ZERO, ..Default::default() },
        ..Default::default()
    };
    scene.pipeline.additional_light_shadows = true;
    scene
}

#[test]
fn spot_light_normalizes_fields_and_world_axis() {
    let d = SpotLight::default();
    assert_eq!(d.normalized(), d);
    let missing = serde::de::value::MapDeserializer::<_, serde::de::value::Error>::new(std::iter::empty::<(&str, f32)>());
    assert_eq!(<SpotLight as serde::Deserialize>::deserialize(missing).unwrap(), d);
    let light = SpotLight {
        enabled: false, color: [f32::NAN, -1.0, 3.0], intensity: f32::INFINITY, range: -1.0,
        inner_angle_deg: f32::INFINITY, outer_angle_deg: -90.0, cast_shadows: false,
        shadow_near: f32::INFINITY, shadow_bias: f32::NAN,
    }.normalized();
    assert_eq!(light, SpotLight {
        enabled: false, color: [1.0, 0.0, 1.0], range: 0.05, shadow_near: 0.025, cast_shadows: false,
        inner_angle_deg: 1.0, outer_angle_deg: 1.0, ..d
    });
    assert_eq!(light.normalized(), light);
    let light = SpotLight {
        intensity: 10001.0, range: 1001.0, inner_angle_deg: -1.0, outer_angle_deg: 180.0, shadow_bias: 0.1, shadow_near: 500.0, ..d
    }.normalized();
    assert_eq!(light, SpotLight { intensity: 10000.0, range: 1000.0, inner_angle_deg: 0.0, outer_angle_deg: 179.0, shadow_bias: 0.05, shadow_near: 250.0, ..d });
    let facing = |z| transform(Mat4::from_scale_rotation_translation(Vec3::new(10.0, 20.0, z), Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::ONE));
    assert!(spot_light_world_direction(&facing(4.0)).unwrap().abs_diff_eq(-Vec3::Y, 1e-6));
    assert!(spot_light_world_direction(&facing(-4.0)).unwrap().abs_diff_eq(Vec3::Y, 1e-6));
    assert!(spot_light_world_direction(&facing(1e30)).unwrap().abs_diff_eq(-Vec3::Y, 1e-6));
    assert!(spot_light_world_direction(&facing(1e-6)).is_none());
    assert!(spot_light_world_direction(&facing(f32::NAN)).is_none());
}

#[test]
fn spot_light_extraction_respects_ancestors_and_point_shadow_override() {
    let mut world = World::new();
    world.insert_resource(ExtractedScene::default());
    let parent = world.spawn(SceneActive(false)).id();
    let link = ParentEntity(parent);
    world.spawn((DirectionalLight { intensity: 80.0, ..Default::default() }, WorldTransform::IDENTITY, link));
    world.spawn((PointLight::default(), WorldTransform::IDENTITY, link));
    let hidden_spot = world.spawn((SpotLight::default(), link)).id();
    world.spawn(SpotLight { enabled: false, ..Default::default() });
    world.spawn((SpotLight::default(), transform(Mat4::from_scale(Vec3::new(10.0, 1.0, 0.0)))));
    let active_spot = world.spawn(SpotLight::default()).id();
    assert!(world.get::<LocalTransform>(active_spot).is_some());
    assert!(world.get::<WorldTransform>(active_spot).is_some());
    world.spawn((DirectionalLight::default(), WorldTransform::IDENTITY));
    let active_point = world.spawn((PointLight::default(), transform(Mat4::from_translation(Vec3::new(0.0, 3.0, 0.0))), PointLightShadows(false))).id();

    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scene_system);
    schedule.run(&mut world);
    let scene = world.resource::<ExtractedScene>();
    assert_eq!(scene.dir_light.unwrap().intensity, DirectionalLight::default().intensity);
    assert_eq!(scene.spot_lights.len(), 1);
    assert_eq!(scene.spot_lights[0].entity, active_spot);
    assert_eq!(scene.point_light_sources.len(), 1);
    assert_eq!(scene.local_light_shadow_state(active_point).unwrap().status, LocalLightShadowStatus::Disabled);
    assert!(scene.local_light_shadow_state(hidden_spot).is_none());
}

#[test]
fn directional_light_extraction_normalizes_shadows_and_preserves_lighting() {
    let mut world = World::new();
    world.insert_resource(ExtractedScene::default());
    let light = DirectionalLight {
        color: [0.25, 0.5, 0.75],
        intensity: 8.0,
        cast_shadows: false,
        shadow_strength: Some(f32::NAN),
        shadow_distance: Some(250.0),
        shadow_bias: Some(f32::INFINITY),
        shadow_normal_bias: Some(0.0),
    };
    let entity = world.spawn((light, WorldTransform::IDENTITY)).id();
    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scene_system);
    schedule.run(&mut world);

    let extracted = world.resource::<ExtractedScene>().dir_light.unwrap();
    assert_eq!(extracted.source, Some(entity));
    assert_eq!((extracted.color.to_array(), extracted.intensity, extracted.cast_shadows), (light.color, light.intensity, light.cast_shadows));
    assert_eq!((extracted.shadow_strength, extracted.shadow_distance, extracted.shadow_bias, extracted.shadow_normal_bias), (None, Some(160.0), None, Some(0.0)));
    assert_eq!(world.get::<DirectionalLight>(entity).unwrap().shadow_distance, Some(250.0));
}

#[test]
fn spot_light_hard_and_narrow_cones_pack_stable_parameters() {
    // The same arithmetic as local_cone_attenuation in pbr_forward.wgsl, evaluated at cosine boundaries.
    let weight = |scale: f32, outer: f32, cosine: f32| {
        let delta = cosine - outer;
        let t = if scale < 0.0 { if delta >= 0.0 { 1.0 } else { 0.0 } } else { (delta * scale).clamp(0.0, 1.0) };
        t * t
    };
    for outer_angle_deg in [1.0, 45.0, 160.0, 179.0] {
        let (scale, outer) = cone_parameters(SpotLight { inner_angle_deg: outer_angle_deg, outer_angle_deg, ..Default::default() });
        assert!(scale.is_finite() && outer.is_finite());
        assert_eq!(weight(scale, outer, outer.next_down()), 0.0);
        assert_eq!(weight(scale, outer, outer), 1.0);
        assert_eq!(weight(scale, outer, 1.0), 1.0);
    }
    let inner_angle_deg: f32 = 0.99;
    let (scale, outer) = cone_parameters(SpotLight { inner_angle_deg, outer_angle_deg: 1.0, ..Default::default() });
    let inner = (inner_angle_deg.to_radians() * 0.5).cos();
    assert!(scale.is_finite() && scale > 1e5);
    assert_eq!(weight(scale, outer, inner), 1.0);
    assert_eq!(weight(scale, outer, outer), 0.0);
    assert!(weight(scale, outer, outer.next_up()) > 0.0);
    assert!(weight(scale, outer, outer.next_up()) < 1.0);
}

#[test]
fn spot_light_shadow_slots_cover_horizontal_short_and_wide_cones() {
    let mut world = World::new();
    let mut scene = local_scene();
    let position = Vec3::new(0.0, 0.3, -4.0);
    for outer_angle_deg in [160.0, 170.0, 179.0, 1.0] {
        let entity = world.spawn_empty().id();
        scene.spot_lights.push(spot(entity, SpotLight { outer_angle_deg, range: 0.05, ..Default::default() }, position, Vec3::X));
    }
    let plan = LocalLightPlan::new(&scene);
    let gpu = plan.gpu_lights();
    for (index, light) in scene.spot_lights.iter().enumerate() {
        let state = scene.local_light_shadow_state(light.entity).unwrap();
        if matches!(index, 1 | 2) {
            assert_eq!(state.status, LocalLightShadowStatus::AngleLimitExceeded);
            assert_eq!(gpu[index].offset_shadow[1], -1.0);
            assert!(gpu[index].offset_shadow[3] < (80.0f32.to_radians()).cos());
            assert!(gpu[index].color_intensity[3] > 0.0);
            continue;
        }
        let slot = state.slot().unwrap();
        assert_eq!(gpu[index].offset_shadow[1], slot as f32);
        let vp = plan.shadow_matrices[slot][0].unwrap();
        assert!(plan.shadow_matrices[slot][1..].iter().all(Option::is_none));
        assert!(vp.is_finite());
        let depth = |distance: f32| vp.project_point3(position + Vec3::X * distance);
        assert!(depth(light.light.shadow_near).abs_diff_eq(Vec3::ZERO, 2e-5));
        assert!(depth(light.light.range).abs_diff_eq(Vec3::Z, 2e-5));
        let half_angle = light.light.outer_angle_deg.max(4.0).to_radians() * 0.5;
        let edge = vp.project_point3(position + (Vec3::X + Vec3::Y * half_angle.tan()) * 0.03);
        assert!((edge.y - 1.0).abs() < 2e-5);
        assert!(edge.z > 0.0 && edge.z < 1.0);
    }
    let vertical = spot(Entity::PLACEHOLDER, SpotLight::default(), position, -Vec3::Y);
    assert!(spot_shadow_view_projection(vertical).is_finite());
    scene.pipeline.additional_light_shadows = false;
    assert!(LocalLightPlan::new(&scene).shadow_matrices.iter().flatten().all(Option::is_none));
}

#[test]
fn spot_light_plan_preserves_legacy_point_order_and_shadows() {
    let mut scene = local_scene();
    let mut world = World::new();
    let mut add = |position, intensity, cast_shadows| {
        let entity = world.spawn_empty().id();
        scene.point_lights.push(ExtractedPointLight { position, intensity, range: 100.0, color: Vec3::ONE });
        scene.point_light_sources.push(PointLightSource { entity, hierarchy_order: u32::MAX, cast_shadows });
        entity
    };
    let low = add(Vec3::new(0.0, 0.5, -9.0), 5.0, true);
    let first_pos = Vec3::new(0.0, 2.0, -9.0);
    let first = add(first_pos, 12.0, true);
    let duplicate = add(first_pos + Vec3::X * 0.1, 12.0, true);
    let second = add(first_pos + Vec3::X * 2.0, 8.0, true);
    let switched_off = add(first_pos + Vec3::X * 3.0, 100.0, false);
    for i in 5..=MAX_LIGHTS {
        add(Vec3::new(i as f32, 0.0, -9.0), 5.0, true);
    }
    let plan = LocalLightPlan::new(&scene);
    let gpu = plan.gpu_lights();
    assert_eq!(gpu.len(), MAX_LIGHTS);
    for (packed, source) in gpu.iter().zip(&scene.point_lights) {
        assert_eq!(packed.pos_range, source.position.extend(100.0).to_array());
        assert_eq!(packed.dir_scale, [if packed.offset_shadow[1] >= 0.0 { 1.0 } else { 0.0 }, -1.0, 0.0, 0.0]);
        assert_eq!(packed.offset_shadow[0], 1.0);
    }
    let statuses: HashMap<_, _> = scene.local_light_shadow_states().into_iter().map(|s| (s.entity, s.status)).collect();
    assert_eq!(statuses[&low], LocalLightShadowStatus::Unassigned);
    assert_eq!(statuses[&first], LocalLightShadowStatus::Assigned(0));
    assert_eq!(statuses[&duplicate], LocalLightShadowStatus::Unassigned);
    assert_eq!(statuses[&second], LocalLightShadowStatus::Assigned(1));
    assert_eq!(statuses[&switched_off], LocalLightShadowStatus::Disabled);
    assert_eq!(statuses[&scene.point_light_sources[MAX_LIGHTS].entity], LocalLightShadowStatus::NotUploaded);
    let status = |entity| scene.point_shadow_status(entity, &scene.camera, true);
    assert_eq!(status(low), PointShadowStatus::LowIntensity);
    assert_eq!(status(first), PointShadowStatus::Assigned(0));
    assert_eq!(status(duplicate), PointShadowStatus::NearbyPointAssigned);
    assert_eq!(status(second), PointShadowStatus::Assigned(1));
    assert_eq!(status(switched_off), PointShadowStatus::PointDisabled);
    assert_eq!(status(scene.point_light_sources[MAX_LIGHTS].entity), PointShadowStatus::UploadBudget);
    let expected = glam::camera::rh::proj::directx::perspective(92.0f32.to_radians(), 1.0, 0.55, 100.0)
        * glam::camera::rh::view::look_at_mat4(first_pos, first_pos - Vec3::Y * 4.0, Vec3::Z);
    assert_eq!(plan.shadow_matrices[0][3], Some(expected));
    assert_eq!(plan.shadow_matrices.iter().flatten().flatten().count(), 2 * LOCAL_SHADOW_FACES);
}

#[test]
fn point_shadow_projection_covers_six_faces_with_pcf_guard_at_edges_and_corners() {
    let position = Vec3::new(2.0, -1.0, -10.0);
    let light = ExtractedPointLight { position, range: 8.0, intensity: 10.0, color: Vec3::ONE };
    let matrices = LocalLight::Point(&light, None).shadow_view_projections();
    let orientations = [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::Z),
        (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)];
    let tile_size = (LOCAL_SHADOW_SIZE_SW / 3) as f32;
    for (matrix, (direction, up)) in matrices.into_iter().zip(orientations) {
        let vp = matrix.unwrap();
        let right = direction.cross(up);
        let project = |ray: Vec3| vp.project_point3(position + ray * 2.0);
        let center = project(direction);
        assert!(center.x.abs() < 2e-5 && center.y.abs() < 2e-5 && center.z > 0.0 && center.z < 1.0);
        assert!((vp * (position - direction).extend(1.0)).w < 0.0);
        let extent = 46.0f32.to_radians().tan();
        assert!((project(direction + right * extent).x - 1.0).abs() < 2e-5);
        assert!((project(direction + up * extent).y - 1.0).abs() < 2e-5);
        for x in [-1.0, 0.0, 1.0] {
            for y in [-1.0, 0.0, 1.0] {
                let ndc = project(direction + right * x + up * y);
                let margin = (0.5 - 0.5 * ndc.x.abs().max(ndc.y.abs())) * tile_size;
                assert!(margin >= 2.0 && ndc.z > 0.0 && ndc.z < 1.0, "face {direction:?}, edge ({x}, {y}), margin {margin}");
            }
        }
    }
}

#[test]
fn point_shadow_fades_at_allocation_thresholds() {
    use PointShadowStatus::*;
    let mut scene = local_scene();
    let entity = World::new().spawn_empty().id();
    let position = Vec3::NEG_Z * 48.0;
    scene.point_lights.push(ExtractedPointLight { position, intensity: 7.0, range: 100.0, color: Vec3::ONE });
    scene.point_light_sources.push(PointLightSource { entity, hierarchy_order: u32::MAX, cast_shadows: true });
    let matrices = LocalLightPlan::new(&scene).shadow_matrices[0];
    assert!(matrices.iter().all(|matrix| matrix.is_some_and(|matrix| matrix.is_finite())));

    for (intensity, distance, enabled, status, weight) in [
        (7.0, 36.0, true, Assigned(0), 1.0),
        (6.5, 36.0, true, Assigned(0), 0.5),
        (7.0, 38.0, true, Assigned(0), 0.5),
        (6.5, 38.0, true, Assigned(0), 0.25),
        (6.01, 36.0, true, Assigned(0), 0.000298),
        (7.0, 39.99, true, Assigned(0), 0.00001872),
        (POINT_SHADOW_MIN_INTENSITY, 36.0, true, LowIntensity, 0.0),
        (7.0, POINT_SHADOW_MAX_DISTANCE, true, OutsideDistance, 0.0),
        (5.99, 36.0, true, LowIntensity, 0.0),
        (7.0, 40.01, true, OutsideDistance, 0.0),
        (7.0, 36.0, false, PipelineDisabled, 0.0),
    ] {
        scene.camera.position = Vec3::Z * (distance - 39.0);
        scene.point_lights[0].intensity = intensity;
        scene.pipeline.additional_light_shadows = enabled;
        let plan = LocalLightPlan::new(&scene);
        let packed = plan.gpu_lights();
        let assigned = matches!(status, Assigned(0));
        assert_eq!(scene.point_shadow_status(entity, &scene.camera, enabled), status);
        assert_eq!(packed.len(), 1);
        assert_eq!(packed[0].pos_range, position.extend(100.0).to_array());
        assert_eq!(packed[0].color_intensity, Vec3::ONE.extend(intensity).to_array());
        assert_eq!(packed[0].offset_shadow[0], 1.0);
        assert_eq!(packed[0].offset_shadow[1], if assigned { 0.0 } else { -1.0 });
        assert!((packed[0].dir_scale[0] - weight).abs() < 1e-6, "intensity {intensity}, distance {distance}, weight {}", packed[0].dir_scale[0]);
        assert_eq!(plan.shadow_matrices[0], if assigned { matrices } else { [None; LOCAL_SHADOW_FACES] });
    }
}

#[test]
fn point_shadow_slots_rank_by_visible_contribution() {
    use PointShadowStatus::*;
    let mut scene = local_scene();
    let mut world = World::new();
    let mut add_point = |position, intensity| {
        let entity = world.spawn_empty().id();
        scene.point_lights.push(ExtractedPointLight { position, intensity, range: 20.0, color: Vec3::ONE });
        scene.point_light_sources.push(PointLightSource { entity, hierarchy_order: 0, cast_shadows: true });
        entity
    };
    let focus = CameraLightMetrics::new(&scene.camera).focus;
    let endpoints: [_; MAX_LOCAL_SHADOWS] = std::array::from_fn(|i| {
        let axis = |bit: usize| if i & bit == 0 { -0.5 } else { 0.5 };
        add_point(focus + Vec3::new(axis(1), axis(2), axis(4)), POINT_SHADOW_MIN_INTENSITY)
    });
    let full = add_point(focus + Vec3::NEG_Z * 10.0, POINT_SHADOW_FULL_INTENSITY);

    let plan = LocalLightPlan::new(&scene);
    let packed = plan.gpu_lights();
    assert_eq!(packed.len(), endpoints.len() + 1);
    assert_eq!(packed[endpoints.len()].offset_shadow[1], 0.0);
    assert_eq!(packed[endpoints.len()].dir_scale[0], 1.0);
    assert_eq!(plan.shadow_matrices.iter().flatten().flatten().count(), LOCAL_SHADOW_FACES);
    for (light, entity) in packed.iter().zip(endpoints) {
        assert_eq!(light.offset_shadow[1], -1.0);
        assert_eq!(light.dir_scale[0], 0.0);
        assert_eq!(light.color_intensity[3], POINT_SHADOW_MIN_INTENSITY);
        assert_eq!(scene.point_shadow_status(entity, &scene.camera, true), LowIntensity);
    }

    // The closer lights now have positive shadow weight and still rank first by raw score.
    for light in &mut scene.point_lights[..endpoints.len()] { light.intensity += 0.01; }
    let plan = LocalLightPlan::new(&scene);
    let packed = plan.gpu_lights();
    assert_eq!(packed[endpoints.len()].offset_shadow[1], 0.0);
    assert_eq!(scene.point_shadow_status(full, &scene.camera, true), Assigned(0));
    assert_eq!(plan.shadow_matrices.iter().flatten().flatten().count(), MAX_LOCAL_SHADOWS * LOCAL_SHADOW_FACES);
    let mut rejected = 0;
    for (light, entity) in packed.iter().zip(endpoints) {
        let status = scene.point_shadow_status(entity, &scene.camera, true);
        if light.offset_shadow[1] < 0.0 {
            assert_eq!(status, ShadowBudget);
            assert_eq!(light.dir_scale[0], 0.0);
            rejected += 1;
        } else {
            assert_eq!(status, Assigned(light.offset_shadow[1] as usize));
            assert!(light.dir_scale[0] > 0.0 && light.dir_scale[0] < 0.001);
        }
    }
    assert_eq!(rejected, 1);
}

#[test]
fn point_shadow_projection_scales_with_range_and_preserves_depth_offset() {
    let position = Vec3::new(2.05, -0.802, -10.1);
    let view = glam::camera::rh::view::look_to_mat4(position, Vec3::NEG_Y, Vec3::Z);
    for (range, near, far) in [(1.0, 0.20, 8.0), (8.0, 0.20, 8.0), (15.0, 0.375, 15.0), (22.0, 0.55, 22.0), (100.0, 0.55, 100.0)] {
        let light = ExtractedPointLight { position, range, intensity: 10.0, color: Vec3::ONE };
        let light = LocalLight::Point(&light, None);
        let vp = light.shadow_view_projections()[3].unwrap();
        let depth = |matrix: Mat4, d| matrix.project_point3(position - Vec3::Y * d).z;
        assert!(depth(vp, near).abs() < 2e-5);
        assert!((depth(vp, far) - 1.0).abs() < 2e-5);
        assert!(depth(vp, near * 0.95) < 0.0);

        let packed = light.gpu(Some(0), 1.0, u32::MAX);
        let legacy = glam::camera::rh::proj::directx::perspective(142.0f32.to_radians(), 1.0, 0.55, far) * view;
        let depth_delta = |matrix| depth(matrix, 1.0) - depth(matrix, 0.75);
        assert_eq!(packed.pos_range[3], range);
        assert!((packed.offset_shadow[3] - near * far / (far - near)).abs() < 1e-6);
        assert!((packed.offset_shadow[2] - depth_delta(vp) / depth_delta(legacy)).abs() < 2e-5);
        if far >= 22.0 { assert_eq!(packed.offset_shadow[2], 1.0); }
    }
    let wide = ExtractedPointLight { position, range: 32.0, intensity: 10.0, color: Vec3::ONE };
    let side = LocalLight::Point(&wide, None).shadow_view_projections()[0].unwrap();
    let ray = Vec3::new(24.0, -15.0, 0.0);
    let blocker = side.project_point3(position + ray * 0.5);
    let receiver = side.project_point3(position + ray);
    assert!(blocker.z > 0.0 && blocker.z < receiver.z && receiver.z < 1.0);
    assert!(receiver.x.abs().max(receiver.y.abs()) < 1.0);
}

#[test]
fn point_shadow_cubemap_covers_fire_pit_blockers_and_receivers() {
    let light_position = Vec3::new(2.05, -0.802, -10.1);
    let main_light_position = Vec3::new(3.1, -0.802, -25.85);
    // Sun Temple ray witnesses: PitBowl (575,534), PitBowl (1313,591), PitSide (1113,551) and Main (1153,651).
    let witnesses = [
        (light_position, 1, [-0.315529, -0.299413, -0.126337], [-2.000160, -1.897998, -0.800859]),
        (light_position, 4, [-0.031250, -0.108179, 0.488938], [-0.072520, -0.251042, 1.134636]),
        (light_position, 4, [-0.426170, -0.347173, 1.132660], [-0.946941, -0.771412, 2.516749]),
        (main_light_position, 0, [2.653902, -0.527751, 0.716806], [2.851239, -0.566994, 0.770106]),
    ];
    for (position, face, blocker, receiver) in witnesses {
        let light = ExtractedPointLight { position, range: 8.0, intensity: 10.0, color: Vec3::ONE };
        let vp = LocalLight::Point(&light, None).shadow_view_projections()[face].unwrap();
        let blocker = vp.project_point3(position + Vec3::from_array(blocker));
        let receiver = vp.project_point3(position + Vec3::from_array(receiver));
        assert!(receiver.x.abs().max(receiver.y.abs()) < 1.0);
        assert!((blocker.x - receiver.x).abs().max((blocker.y - receiver.y).abs()) < 3e-5);
        assert!(blocker.z > 0.0 && blocker.z < receiver.z && receiver.z < 1.0);
    }
}

#[test]
fn point_shadow_status_uses_live_camera_thresholds_and_shared_slots() {
    let mut scene = local_scene();
    let mut world = World::new();
    let point = world.spawn_empty().id();
    let position = Vec3::new(0.0, 2.0, -9.0);
    scene.point_lights.push(ExtractedPointLight { position, intensity: 5.9, color: Vec3::ONE, range: 20.0 });
    scene.point_light_sources.push(PointLightSource { entity: point, hierarchy_order: 0, cast_shadows: true });
    let spot_bias = 0.008;
    scene.spot_lights.push(spot(point, SpotLight { shadow_bias: spot_bias, ..Default::default() }, position, Vec3::NEG_Z));
    let status = |scene: &ExtractedScene| scene.point_shadow_status(point, &scene.camera, true);
    assert_eq!(status(&scene), PointShadowStatus::LowIntensity);
    let spot_only = LocalLightPlan::new(&scene).gpu_lights();
    assert!(spot_only[1].offset_shadow[1] >= 0.0, "spot on the same entity casts independently");
    assert_eq!(spot_only[1].offset_shadow[2], spot_bias);
    scene.point_lights[0].intensity = POINT_SHADOW_FULL_INTENSITY;
    let assigned = status(&scene);
    assert!(matches!(assigned, PointShadowStatus::Assigned(_)));
    let original_camera = scene.camera;
    let offset = -Vec3::Y * 4.0;
    scene.camera = ExtractedCamera { position: offset, view: Mat4::from_translation(-offset), ..original_camera };
    scene.point_lights[0].position += offset;
    scene.spot_lights[0].position += offset;
    assert_eq!(status(&scene), assigned);
    assert_eq!(LocalLightPlan::new(&scene).gpu_lights()[1].offset_shadow[2], spot_bias);
    scene.camera = original_camera;
    scene.point_lights[0].position = position;
    scene.spot_lights[0].position = position;

    let disabled = LocalLightPlan::for_settings(&scene, &scene.camera, false);
    assert!(disabled.shadow_matrices.iter().flatten().all(Option::is_none));
    assert!(disabled.gpu_lights().iter().all(|light| light.offset_shadow[1] == -1.0));
    assert_eq!(scene.point_shadow_status(point, &scene.camera, false), PointShadowStatus::PipelineDisabled);

    let behind = ExtractedCamera { position: Vec3::new(0.0, 0.0, -20.0), ..scene.camera };
    assert_eq!(scene.point_shadow_status(point, &behind, true), PointShadowStatus::BehindCamera);
    let distant = ExtractedCamera { position: Vec3::new(0.0, 0.0, 60.0), ..scene.camera };
    assert_eq!(scene.point_shadow_status(point, &distant, true), PointShadowStatus::OutsideDistance);

    scene.spot_lights.clear();
    for i in 1..=MAX_LOCAL_SHADOWS {
        let entity = world.spawn_empty().id();
        scene.point_lights.push(ExtractedPointLight { position: position + Vec3::X * i as f32,
            intensity: 50.0, color: Vec3::ONE, range: 20.0 });
        scene.point_light_sources.push(PointLightSource { entity, hierarchy_order: i as u32, cast_shadows: true });
    }
    assert_eq!(LocalLightPlan::new(&scene).shadow_matrices.iter().flatten().flatten().count(), MAX_LOCAL_SHADOWS * LOCAL_SHADOW_FACES);
    assert_eq!(status(&scene), PointShadowStatus::ShadowBudget);
}

#[test]
fn point_shadow_rejects_range_at_or_below_near_plane_without_using_a_slot() {
    let mut scene = local_scene();
    let mut world = World::new();
    let point = world.spawn_empty().id();
    let position = Vec3::new(0.0, -2.0, -9.0);
    let near = point_shadow_planes(0.1).0;
    scene.point_lights.push(ExtractedPointLight { position, intensity: 100.0, color: Vec3::ONE, range: 0.1 });
    scene.point_light_sources.push(PointLightSource { entity: point, hierarchy_order: 0, cast_shadows: true });
    let status = |scene: &ExtractedScene| scene.point_shadow_status(point, &scene.camera, true);
    let empty = LocalLightPlan::new(&scene);
    assert!(empty.shadow_matrices.iter().flatten().all(Option::is_none));
    assert_eq!(empty.gpu_lights()[0].pos_range[3], 0.1);
    assert_eq!(empty.gpu_lights()[0].offset_shadow[1], -1.0);
    assert_eq!(status(&scene), PointShadowStatus::RangeTooShort);

    scene.point_lights[0].range = near.next_up();
    assert_eq!(status(&scene), PointShadowStatus::Assigned(0));

    scene.point_lights[0].range = near;
    for _ in 0..MAX_LOCAL_SHADOWS {
        scene.spot_lights.push(spot(world.spawn_empty().id(), SpotLight::default(), position, Vec3::NEG_Z));
    }
    let plan = LocalLightPlan::new(&scene);
    assert_eq!(plan.shadow_matrices.iter().flatten().flatten().count(), MAX_LOCAL_SHADOWS);
    assert!(plan.lights[1..].iter().all(|entry| entry.slot.is_some()));
    assert_eq!(status(&scene), PointShadowStatus::RangeTooShort);
}

#[test]
fn point_shadow_projection_is_finite_when_position_cannot_represent_target_offset() {
    let mut scene = local_scene();
    let mut world = World::new();
    let point = world.spawn_empty().id();
    let position = Vec3::new(67_108_864.0, -67_108_864.0, 67_108_864.0);
    scene.camera.position = position + Vec3::Z * 16.0;
    scene.camera.view = Mat4::from_translation(-scene.camera.position);
    scene.point_lights.push(ExtractedPointLight { position, intensity: 12.0, color: Vec3::ONE, range: 20.0 });
    scene.point_light_sources.push(PointLightSource { entity: point, hierarchy_order: 0, cast_shadows: true });
    let matrices = LocalLightPlan::new(&scene).shadow_matrices[0];
    for (matrix, direction) in matrices.into_iter().zip([Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z]) {
        assert_eq!(position, position + direction);
        let matrix = matrix.unwrap();
        assert!(matrix.is_finite());
        assert_eq!(matrix.row(3).truncate(), direction);
    }
    assert_eq!(scene.point_shadow_status(point, &scene.camera, true), PointShadowStatus::Assigned(0));
}

#[test]
fn local_light_upload_order_ignores_empty_target_layers() {
    let mut scene = local_scene();
    let mut world = World::new();
    let position = Vec3::new(0.0, 2.0, -9.0);
    let points: Vec<_> = (0..MAX_LIGHTS).map(|index| {
        let entity = world.spawn_empty().id();
        scene.point_lights.push(ExtractedPointLight { position, intensity: index as f32 + 1.0, range: 10.0, color: Vec3::ONE });
        scene.point_light_sources.push(PointLightSource { entity, hierarchy_order: 0, cast_shadows: false });
        entity
    }).collect();
    let spot_entity = world.spawn_empty().id();
    scene.spot_lights.push(spot(spot_entity, SpotLight { intensity: MAX_LIGHTS as f32 + 100.0, ..Default::default() }, position, -Vec3::Z));
    let uploaded = |scene: &ExtractedScene| LocalLightPlan::for_settings(scene, &scene.camera, false).lights
        .iter().map(|entry| entry.light.entity().unwrap()).collect::<Vec<_>>();
    let empty = crate::RenderTargetLayers3D { mask: 0 };

    scene.render_target_layers_3d.insert(spot_entity, empty);
    assert_eq!(uploaded(&scene), points);

    scene.render_target_layers_3d.remove(&spot_entity);
    scene.render_target_layers_3d.insert(points[0], empty);
    let mut expected = points[1..].to_vec();
    expected.push(spot_entity);
    assert_eq!(uploaded(&scene), expected);

    scene.render_target_layers_3d.remove(&points[0]);
    let ranked = uploaded(&scene);
    assert_eq!(ranked.len(), MAX_LIGHTS);
    assert_eq!(ranked[0], spot_entity);
    assert!(!ranked.contains(&points[0]));
}

#[test]
fn spot_light_mixed_budget_uses_score_hierarchy_and_entity() {
    let mut scene = local_scene();
    let mut world = World::new();
    let position = Vec3::new(0.0, 2.0, -9.0);
    let point = world.spawn_empty().id();
    scene.point_lights.push(ExtractedPointLight { position, intensity: 16.0, range: 10.0, color: Vec3::ONE });
    scene.point_light_sources.push(PointLightSource { entity: point, hierarchy_order: 0, cast_shadows: true });
    for _ in 0..=MAX_LIGHTS {
        scene.spot_lights.push(spot(world.spawn_empty().id(), SpotLight::default(), position, -Vec3::Z));
    }
    scene.spot_lights[0].light.intensity = 40.0;
    scene.spot_lights.sort_by_key(|s| std::cmp::Reverse(s.entity.to_bits()));
    let strongest = scene.spot_lights.iter().find(|s| s.light.intensity == 40.0).unwrap().entity;
    let expected_spot = scene.spot_lights.iter().filter(|s| s.entity != strongest).min_by_key(|s| s.entity.to_bits()).unwrap().entity;
    let plan = LocalLightPlan::new(&scene);
    assert_eq!(plan.lights.len(), MAX_LIGHTS);
    assert_eq!(plan.lights[0].light.entity(), Some(strongest));
    assert_eq!(plan.lights[1].light.entity(), Some(point));
    assert_eq!(plan.lights[2].light.entity(), Some(expected_spot));
    assert_eq!(plan.shadow_matrices.iter().flatten().flatten().count(), MAX_LOCAL_SHADOWS - 1 + LOCAL_SHADOW_FACES);
    assert_eq!(scene.local_light_shadow_state(strongest).unwrap().slot(), Some(0));
    assert_eq!(scene.local_light_shadow_state(point).unwrap().slot(), Some(1));
    assert_eq!(scene.local_light_shadow_state(expected_spot).unwrap().slot(), Some(2));
    let excluded = scene.spot_lights.iter().filter(|s| s.entity != strongest).max_by_key(|s| s.entity.to_bits()).unwrap().entity;
    assert_eq!(scene.local_light_shadow_state(excluded).unwrap().status, LocalLightShadowStatus::NotUploaded);
}

#[test]
fn spot_light_wgsl_matches_point_inside_and_has_no_contribution_outside() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let [width, height] = [96, 64];
    let target = OffscreenCaptureTarget::new(&gpu, width, height);
    let mut renderer = SceneRenderer::new(gpu.clone(), target.format);
    let mut scene = ExtractedScene::material_preview(None, width as f32 / height as f32);
    scene.point_lights.clear();
    scene.dir_light = Some(ExtractedDirLight { source: None, cast_shadows: true, direction: -Vec3::Y, color: Vec3::ONE, intensity: 0.0, ..Default::default() });
    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        renderer.render_urp_with_debug(scene, FrameTarget { color: &target.view, depth: None, size: [width, height], format: target.format }, None);
        target.readback_rgba8(&gpu).unwrap()
    };
    let baseline = render(&mut renderer, &scene);
    let position = Vec3::new(0.0, 3.0, 4.0);
    let intensity = 32.0;
    scene.point_lights.push(ExtractedPointLight { position, intensity, range: 10.0, color: Vec3::ONE });
    let point = render(&mut renderer, &scene);
    let changed = baseline.iter().zip(&point).filter(|(a, b)| a != b).count();
    assert!(changed > 100, "{changed} bytes changed by the point light");

    scene.point_lights.clear();
    let light = SpotLight { color: [1.0; 3], intensity, range: 10.0, inner_angle_deg: 45.0, outer_angle_deg: 45.0, ..Default::default() };
    scene.spot_lights.push(spot(Entity::PLACEHOLDER, light, position, -position.normalize()));
    let inside = render(&mut renderer, &scene);
    let inside_delta = inside.iter().zip(&point).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert_eq!(inside_delta, 0, "max byte delta inside the hard cone");

    scene.pipeline.additional_light_shadows = true;
    scene.spot_lights[0].light.inner_angle_deg = 160.0;
    scene.spot_lights[0].light.outer_angle_deg = 170.0;
    let wide = render(&mut renderer, &scene);
    let wide_delta = wide.iter().zip(&point).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert_eq!(wide_delta, 0, "max byte delta with a 170-degree shadow bypass");

    scene.spot_lights[0].direction = position.normalize();
    let outside = render(&mut renderer, &scene);
    let outside_delta = outside.iter().zip(&baseline).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert_eq!(outside_delta, 0, "max byte delta outside the hard cone");
}
