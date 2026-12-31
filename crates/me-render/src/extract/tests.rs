use super::*;

#[test]
fn mesh_extraction_keeps_runtime_and_authoritative_view_state() {
    use crate::lod_group::{LodGroup, LodMeshIdentity, LodPlanResources, plan_view};
    use me_base::Vec2;
    use me_ecs::transform::RuntimeDisplayBody2D;
    use me_ecs::{LocalTransform, ParentEntity, SceneActive, Schedule};
    use std::{collections::HashMap, sync::Arc};

    let mut world = World::new();
    world.insert_resource(ExtractedScene::default());
    world.insert_resource(AuthoritativeScene::default());
    let group = world.spawn((LodGroup::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let inactive = world.spawn((SceneActive(false), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let hidden = world.spawn((MeshRenderer::default(), ParentEntity(inactive), WorldTransform::IDENTITY)).id();
    let palette = SkinMatrixGpu::from_mat4(Mat4::from_translation(Vec3::Z));
    let actor = world.spawn((MeshRenderer::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(group),
        SkinnedMesh3D::default(), SkinMatrices { palette: vec![palette], ..Default::default() })).id();
    let static_mesh = world.spawn((MeshRenderer::default(), WorldTransform::IDENTITY)).id();
    let camera = world.spawn((Camera3D { active: true, ..Default::default() }, LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let bodies = HashMap::from([(group, RuntimeDisplayBody2D { position: Vec2::new(3.0, 5.0), angle_delta: 0.0, interpolating: true })]);
    let display = RuntimeDisplayTransforms::sample(&mut world, 0.5, &bodies, &HashMap::from([(camera, Vec2::new(1.0, 2.0))]));
    world.insert_resource(display);
    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scene_system);
    schedule.run(&mut world);

    let game = world.resource::<ExtractedScene>();
    let scene = AuthoritativeScene::get(&world);
    assert!(game.uses_runtime_display);
    assert!(!scene.uses_runtime_display);
    assert_eq!(game.camera.position, Vec3::new(1.0, 2.0, 0.0));
    assert_eq!(scene.camera.position, Vec3::ZERO);
    assert_eq!(game.draws.len(), 2);
    assert!(game.draws.iter().all(|draw| draw.entity != hidden));
    let lod_center = |scene: &ExtractedScene| {
        let resources = LodPlanResources { generation: Arc::new(()), mesh_slots: 1 };
        plan_view(scene, [640, 480], 4096, resources, None, |_| None, |mesh| LodMeshIdentity(u64::from(mesh))).selection(group).unwrap().world_sphere.unwrap().center
    };
    assert_eq!(lod_center(game), [3.0, 5.0, 0.0]);
    assert_eq!(lod_center(scene), [0.0; 3]);
    assert_eq!(scene.draws.len(), game.draws.len());
    for (game_draw, scene_draw) in game.draws.iter().zip(&scene.draws) {
        assert_eq!(game_draw.entity, scene_draw.entity);
        assert_eq!(scene_draw.model, Mat4::IDENTITY);
        if game_draw.entity == actor {
            assert_eq!(game_draw.model.w_axis.truncate(), Vec3::new(3.0, 5.0, 0.0));
            for (view, draw) in [(game, game_draw), (scene, scene_draw)] {
                let skin = draw.skin.unwrap();
                assert_eq!(skin.skin_info(), [1, 1, 0, 0]);
                assert_eq!(skin.draw_palette(&view.skin_matrices, Some(1)).unwrap()[0].cols, palette.cols);
            }
        } else {
            assert_eq!(game_draw.entity, static_mesh);
            assert_eq!(game_draw.model, Mat4::IDENTITY);
        }
    }

    world.get_mut::<MeshRenderer>(actor).unwrap().albedo_tex = 19;
    schedule.run(&mut world);
    for view in [world.resource::<ExtractedScene>(), AuthoritativeScene::get(&world)] {
        assert_eq!(view.draws.iter().find(|draw| draw.entity == actor).unwrap().metallic_roughness_model[3], 19.0);
    }
    world.remove_resource::<RuntimeDisplayTransforms>();
    world.get_mut::<MeshRenderer>(actor).unwrap().enabled = false;
    schedule.run(&mut world);
    let game = world.resource::<ExtractedScene>();
    assert!(!game.uses_runtime_display);
    assert!(std::ptr::eq(game, AuthoritativeScene::get(&world)));
    assert_eq!(game.draws.len(), 1);
    assert_eq!(game.draws[0].entity, static_mesh);
    assert_eq!(game.skin_matrices.len(), 1);
}

#[test]
fn post_process_volume_extraction_and_effective_env() {
    use crate::{ColorGradingSettings, PostProcessVolume3D, PostProcessVolumeShape, VignetteSettings};
    use me_base::Affine3A;
    use me_ecs::{ParentEntity, SceneActive, Schedule};

    let mut world = World::new();
    world.insert_resource(ExtractedScene {
        env: SceneEnvironment { exposure_ev: 0.25, ..Default::default() },
        ..Default::default()
    });
    let cam = world.spawn((
        Camera3D { active: true, ..Default::default() },
        WorldTransform::from_affine(Affine3A::from_translation(Vec3::ZERO)),
    )).id();
    world.spawn((
        PostProcessVolume3D {
            enabled: true,
            is_global: false,
            shape: PostProcessVolumeShape::Sphere { radius: 3.0 },
            blend_distance: 2.0,
            weight: 1.0,
            priority: 1,
            exposure_ev: Some(2.25),
            color_grading: Some(ColorGradingSettings { enabled: true, temperature: 0.5, ..Default::default() }),
            vignette: Some(VignetteSettings { enabled: true, intensity: 0.4, ..Default::default() }),
            ..Default::default()
        },
        WorldTransform::from_affine(Affine3A::from_translation(Vec3::ZERO)),
    ));
    let hidden_parent = world.spawn(SceneActive(false)).id();
    world.spawn((
        PostProcessVolume3D { is_global: true, priority: 99, exposure_ev: Some(-9.0), ..Default::default() },
        ParentEntity(hidden_parent),
        WorldTransform::IDENTITY,
    ));
    world.spawn((
        PostProcessVolume3D { enabled: false, is_global: true, priority: 99, exposure_ev: Some(-9.0), ..Default::default() },
        WorldTransform::IDENTITY,
    ));

    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scene_system);
    schedule.run(&mut world);

    let extracted = world.resource::<ExtractedScene>();
    assert_eq!(extracted.post_process_volumes.len(), 1);
    assert_eq!(extracted.env.exposure_ev, 0.25);
    let inside_env = extracted.effective_env();
    assert!((inside_env.exposure_ev - 2.25).abs() < 1e-5);
    assert!(inside_env.color_grading.enabled);
    assert!((inside_env.color_grading.temperature - 0.5).abs() < 1e-5);
    assert!(inside_env.vignette.enabled);
    assert!((inside_env.vignette.intensity - 0.4).abs() < 1e-5);

    // Leaving the volume restores the untouched base SceneEnvironment.
    world.entity_mut(cam).insert(WorldTransform::from_affine(Affine3A::from_translation(Vec3::new(20.0, 0.0, 0.0))));
    schedule.run(&mut world);
    let outside_env = world.resource::<ExtractedScene>().effective_env();
    assert_eq!(outside_env.exposure_ev, 0.25);
    assert!(!outside_env.color_grading.enabled);
    assert!(!outside_env.vignette.enabled);
}

#[cfg(all(test, feature = "anim", feature = "assets"))]
#[test]
fn skinned_lod_extraction_selects_its_own_pose_and_material_and_handles_unavailable_skin() {
    use crate::lod_group::{LodGroup, LodLevel, LodMemberIssueKind, LodMemberRef, LodMeshIdentity, LodPlanResources, LodScenePreviewOverride, LodSelectionStatus, lod_skin_issue, plan_view};
    use me_ecs::{ParentEntity, Schedule};
    use std::sync::Arc;

    let mut world = World::new();
    world.insert_resource(ExtractedScene::default());
    let group = world.spawn(WorldTransform::IDENTITY).id();
    let matrix = |translation| WorldTransform { matrix: Mat4::from_translation(translation).to_cols_array() };
    let camera = world.spawn((Camera3D { active: true, fov_y_degrees: 90.0, ..Default::default() }, matrix(Vec3::Z * 1.5))).id();
    let colors = [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]];
    let poses = [Vec3::X, Vec3::Y].map(|axis| SkinMatrixGpu::from_mat4(Mat4::from_translation(axis)));
    let members: [Entity; 3] = std::array::from_fn(|index| {
        let mut row = world.spawn((WorldTransform::IDENTITY, ParentEntity(group), SceneRecordId(index as u64 + 1), MeshRenderer {
            mesh_id: index as u32 + 10, base_color: colors[index], albedo_tex: 20 + index as u32, ..Default::default()
        }));
        if let Some(&pose) = poses.get(index) {
            row.insert((SkinnedMesh3D::default(), SkinMatrices { palette: vec![pose; index + 1], ..Default::default() }));
        }
        row.id()
    });
    world.entity_mut(group).insert(LodGroup { local_center: [0.0; 3], local_diameter: 2.0, fade_mode: crate::LodFadeMode::None,
        levels: [0.5, 0.25, 0.1].into_iter().enumerate().map(|(index, min_screen_height)| LodLevel {
            min_screen_height, fade_transition_width: 0.0, members: vec![LodMemberRef::Resolved { entity: members[index], stable_id: index as u64 + 1 }],
        }).collect(),
    });
    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scene_system);
    let plan = |scene: &ExtractedScene, preview, counts: [Option<u16>; 3]| {
        plan_view(scene, [640, 640], 4096, LodPlanResources { generation: Arc::new(()), mesh_slots: 13 }, preview,
            |draw| lod_skin_issue(scene, draw, counts[(draw.mesh_id - 10) as usize]), |mesh| LodMeshIdentity(u64::from(mesh)))
    };
    let counts = [Some(1), Some(2), None];
    for (index, distance) in [1.5, 3.0, 6.0].into_iter().enumerate() {
        world.entity_mut(camera).insert(matrix(Vec3::Z * distance));
        schedule.run(&mut world);
        let scene = world.resource::<ExtractedScene>();
        let plan = plan(scene, None, counts);
        assert_eq!(plan.selection(group).unwrap().effective_level, Some(index));
        let [draw] = plan.draws() else { panic!("expected one LOD draw"); };
        assert_eq!(draw.entity, members[index]);
        assert_eq!(draw.base_color, colors[index]);
        assert_eq!(draw.metallic_roughness_model[3], 20.0 + index as f32);
        if let Some(joints) = counts[index] {
            let palette = draw.skin.unwrap().draw_palette(&scene.skin_matrices, Some(joints)).unwrap();
            assert!(palette.iter().all(|matrix| matrix.cols == poses[index].cols));
        } else {
            assert!(draw.skin.is_none());
        }
    }

    let forced = Some(LodScenePreviewOverride::Level { group, level: 0 });
    for invalid in [[Some(2), Some(2), None], [None, Some(2), None]] {
        let fallback = plan(world.resource::<ExtractedScene>(), forced, invalid);
        let selection = fallback.selection(group).unwrap();
        assert_eq!((selection.effective_level, selection.status), (Some(1), LodSelectionStatus::Fallback));
        assert_eq!(selection.levels[0].member_issues[0].kind, LodMemberIssueKind::SkinUnavailable);
        assert_eq!(fallback.draws()[0].entity, members[1]);
    }
    world.get_mut::<SkinMatrices>(members[1]).unwrap().palette.clear();
    world.get_mut::<SkinMatrices>(members[0]).unwrap().palette.clear();
    schedule.run(&mut world);
    let fallback = plan(world.resource::<ExtractedScene>(), forced, counts);
    assert_eq!(fallback.selection(group).unwrap().effective_level, Some(2));
    assert_eq!(fallback.draws()[0].entity, members[2]);

    world.get_mut::<SkinnedMesh3D>(members[0]).unwrap().enabled = false;
    schedule.run(&mut world);
    let disabled = plan(world.resource::<ExtractedScene>(), forced, counts);
    assert_eq!(disabled.selection(group).unwrap().effective_level, Some(0));
    assert_eq!(disabled.draws()[0].skin.unwrap().status(), crate::SkinPaletteStatus::Disabled);

    world.get_mut::<SkinnedMesh3D>(members[0]).unwrap().enabled = true;
    world.get_mut::<SkinMatrices>(members[0]).unwrap().palette.push(poses[0]);
    world.entity_mut(group).insert(matrix(Vec3::X * 100.0));
    schedule.run(&mut world);
    let offscreen_reference = plan(world.resource::<ExtractedScene>(), forced, counts);
    assert_eq!(offscreen_reference.selection(group).unwrap().color_visible, Some(true));
    assert!(offscreen_reference.draw_source(members[0]).unwrap().1);
    let static_level = Some(LodScenePreviewOverride::Level { group, level: 2 });
    assert!(!plan(world.resource::<ExtractedScene>(), static_level, counts).draw_source(members[2]).unwrap().1);
}
