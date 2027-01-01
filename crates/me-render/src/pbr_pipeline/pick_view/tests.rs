use super::*;
use crate::{ExtractedCamera, SkinMeshKey};
use me_ecs::World;

fn fixture() -> (ExtractedScene, World) {
    let mut scene = ExtractedScene::material_preview(None, 1.0);
    scene.camera = ExtractedCamera::from_pose_perspective(
        Vec3::ZERO,
        Vec3::NEG_Z,
        Vec3::Y,
        60.0,
        1.0,
        0.5,
        3000.0,
    );
    scene.draws[0].mesh_id = 5;
    scene.draws[0].model = Mat4::from_translation(Vec3::new(0.0, 0.0, -4.0));
    let mut world = World::new();
    scene.draws[0].entity = world.spawn_empty().id();
    (scene, world)
}

fn pick(scene: &ExtractedScene) -> Option<Entity> {
    pick_scene_view(None, scene, [256; 2], [0.5; 2], None, |_| true, |_, _| None).map(|h| h.entity)
}

#[test]
fn scene_mesh_pick_hits_the_near_side_of_curved_primitives() {
    let (mut scene, _world) = fixture();
    for mesh_id in [1, 3, 4] {
        scene.draws[0].mesh_id = mesh_id;
        scene.draws[0].tex_extra[3] = 0.0;
        let hit = pick_scene_view(None, &scene, [256; 2], [0.52, 0.51], None, |_| true, |_, _| None).unwrap();
        assert!((-3.55..=-3.49).contains(&hit.point.z), "mesh {mesh_id} at {:?}", hit.point);
    }
}

#[test]
fn scene_mesh_pick_clips_culls_faces_and_follows_forward_blend_order() {
    let (mut scene, mut world) = fixture();
    let back = scene.draws[0].clone();
    let mut front = back.clone();
    front.entity = world.spawn_empty().id();
    front.model = Mat4::from_translation(Vec3::new(0.0, 0.0, -2.0));
    scene.draws = vec![front.clone(), back.clone()];
    assert_eq!(pick(&scene), Some(front.entity));
    scene.draws[0].render_flags[2] = 3.0;
    assert_eq!(pick(&scene), Some(back.entity));
    scene.draws[0] = front.clone();
    scene.draws[0].model *= Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    assert_eq!(pick(&scene), Some(back.entity));
    scene.draws[0].tex_extra[3] = 1.0;
    assert_eq!(pick(&scene), Some(front.entity));
    scene.draws[0] = front.clone();
    scene.draws[0].render_flags[3] = 1.0;
    scene.draws[1].render_flags[3] = 1.0;
    assert_eq!(pick(&scene), Some(back.entity)); // last blend wins when both pass depth
    scene.draws[0] = front.clone();
    assert_eq!(pick(&scene), Some(front.entity)); // opaque depth blocks the later blend
    scene.draws[0].model = Mat4::from_translation(Vec3::new(0.0, 0.0, -0.2));
    assert_eq!(pick(&scene), Some(back.entity));
    scene.draws.truncate(1);
    scene.draws[0].model = Mat4::from_translation(Vec3::new(0.0, 0.0, -1500.0));
    assert_eq!(pick(&scene), Some(front.entity));
    scene.draws[0].model = Mat4::from_translation(Vec3::new(0.0, 0.0, -3100.0));
    assert_eq!(pick(&scene), None);
}

#[test]
fn scene_mesh_pick_uses_resident_pose_and_uploaded_alpha_bounds() {
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
    let target = OffscreenCaptureTarget::new(&gpu, 64, 64);
    let mut renderer = SceneRenderer::new(gpu.clone(), target.format);
    let pixel = |r: &mut SceneRenderer, scene: &ExtractedScene| {
        r.render_urp_frame(
            scene,
            crate::FrameTarget {
                color: &target.view,
                depth: None,
                size: [64; 2],
                format: target.format,
            },
            None,
            None,
        )
        .unwrap();
        target.readback_rgba8(&gpu).unwrap().as_chunks::<4>().0[32 * 64 + 32]
    };
    let (mut scene, mut world) = fixture();
    let mut subject = scene.draws[0].clone();
    let mesh = crate::primitives::create_quad_mesh(0.5);
    let weights = vec![
        SkinVertexData {
            joints: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0]
        };
        mesh.vertices.len()
    ];
    subject.mesh_id = renderer
        .upload_skinned_mesh(
            SkinMeshKey::new(None, "animated.glb", 0),
            "animated",
            None,
            &mesh,
            bytemuck::cast_slice(&weights),
            1,
        )
        .unwrap();
    subject.entity = world.spawn_empty().id();
    subject.model = Mat4::from_translation(Vec3::new(3.0, 0.0, -2.0));
    let pose = SkinMatrixGpu {
        cols: Mat4::from_translation(Vec3::new(-3.0, 0.0, 0.0)).to_cols_array_2d(),
    };
    let skin = crate::skinning_3d::extract_skin(
        &mut scene.skin_matrices,
        crate::skinning_3d::SkinAssetIdentity::new(None, "animated.glb"),
        true,
        &[pose],
        Some(1),
    );
    subject.skin = Some(skin);
    subject.base_color = [1.0, 0.0, 0.0, 1.0];
    subject.metallic_roughness_model[2] = 2.0;
    scene.draws[0].base_color = [0.0, 0.0, 1.0, 1.0];
    scene.draws[0].metallic_roughness_model[2] = 2.0;
    let back = scene.draws[0].clone();
    let subject_entity = subject.entity;
    let subject_mesh_id = subject.mesh_id;
    scene.draws.push(subject);
    let probe = |renderer: &SceneRenderer, scene: &ExtractedScene| {
        pick_scene_view(
            Some(renderer),
            scene,
            [256; 2],
            [0.5; 2],
            None,
            |_| true,
            |e, id| (e == subject_entity && id == subject_mesh_id).then_some(weights.as_slice()),
        )
        .unwrap()
        .entity
    };
    assert_eq!(probe(&renderer, &scene), subject_entity); // outside the rest-pose AABB
    let red = pixel(&mut renderer, &scene);
    assert!(red[0] > red[2], "posed foreground pixel {red:?}");
    scene.draws[1].skin = None;
    assert_eq!(probe(&renderer, &scene), back.entity);
    scene.draws[1].skin = Some(skin);
    let digest = [31; 32];
    let layer = renderer.upload_project_texture(false, digest, 1, 1, &[255, 255, 255, 20]).unwrap();
    assert_eq!(renderer.project_texture_layer(false, digest), Some(layer));
    assert_ne!(layer, 0);
    scene.draws[1].metallic_roughness_model[3] = layer as f32;
    scene.draws[1].tex_extra[2] = 0.3;
    let probe = |renderer: &SceneRenderer, scene: &ExtractedScene| {
        pick_scene_view(
            Some(renderer),
            scene,
            [256; 2],
            [0.5; 2],
            None,
            |_| true,
            |_, _| Some(weights.as_slice()),
        )
        .unwrap()
        .entity
    };
    assert_eq!(probe(&renderer, &scene), back.entity);
    let blue = pixel(&mut renderer, &scene);
    assert!(
        blue[2] > blue[0],
        "background exposed through discarded fragment {blue:?}"
    );
    scene.draws[1].tex_extra[2] = 0.05;
    assert_eq!(probe(&renderer, &scene), subject_entity);
    scene.draws[1].tex_extra[2] = 0.0;
    scene.draws[1].render_flags[3] = 1.0;
    scene.draws[1].base_color[3] = 0.0;
    scene.draws[1].metallic_roughness_model[2] = 2.0;
    assert_eq!(probe(&renderer, &scene), back.entity);
    scene.draws[1].metallic_roughness_model[2] = 0.0;
    assert_eq!(probe(&renderer, &scene), subject_entity);

    // A nonuniform texture must not select the opaque rim when aiming through the center.
    let mut cutout = vec![255u8; 16 * 16 * 4];
    for y in 4..12 {
        for x in 4..12 { cutout[(y * 16 + x) * 4 + 3] = 0; }
    }
    let layer = renderer.upload_project_texture(false, [32; 32], 16, 16, &cutout).unwrap();
    let front = &mut scene.draws[1];
    front.metallic_roughness_model[3] = layer as f32;
    front.metallic_roughness_model[2] = 2.0;
    front.base_color[3] = 1.0;
    front.render_flags[3] = 0.0;
    front.tex_extra[2] = 0.5;
    front.uv_scale_offset = [1.0, 1.0, 0.0, 0.0];
    assert_eq!(probe(&renderer, &scene), back.entity);
    let through = pixel(&mut renderer, &scene);
    assert!(through[2] > through[0], "background seen through local cutout {through:?}");
    scene.draws[1].uv_scale_offset = [-1.0, 1.0, -0.375, 0.0];
    assert_eq!(probe(&renderer, &scene), subject_entity);
    let rim = pixel(&mut renderer, &scene);
    assert!(rim[0] > rim[2], "opaque rim after UV transform {rim:?}");
    scene.draws[1].uv_scale_offset = [1.0, 1.0, 0.0, 0.0];
    scene.draws[1].tex_extra[2] = 0.0;
    assert_eq!(probe(&renderer, &scene), subject_entity); // opaque material ignores alpha
    scene.draws[1].render_flags[3] = 1.0;
    assert_eq!(probe(&renderer, &scene), back.entity); // transparent Unlit
    scene.draws[1].metallic_roughness_model[2] = 0.0;
    assert_eq!(probe(&renderer, &scene), subject_entity); // Lit glass still contributes
}

#[test]
fn scene_pick_surface_alpha_wrap_seams_invalid_inputs_and_same_mesh_layers() {
    let alpha = AlphaTest { texels: &[0, 255, 0, 255], size: 2, mode: DebugViewMode::Lit };
    assert_eq!(alpha.sample([0.0, 0.5]), Some(0.5));
    assert_eq!(alpha.sample([-0.25, 1.75]), Some(1.0));
    assert_eq!(alpha.sample([f64::NAN, 0.0]), None);
    let invalid = AlphaTest { texels: &[255], size: 2, mode: DebugViewMode::Lit };
    assert_eq!(invalid.sample([0.5, 0.5]), None);
    let (scene, _) = fixture();
    let mut draw = scene.draws[0].clone();
    draw.model = Mat4::IDENTITY;
    draw.uv_scale_offset = [1.0, 1.0, 0.0, 0.0];
    draw.tex_extra[2] = 0.5;
    draw.base_color[3] = 1.0;
    let mut mesh = PickMeshData::from_cooked(&crate::primitives::create_quad_mesh(0.5));
    mesh.positions.extend_from_within(..);
    for p in &mut mesh.positions[4..] { p[2] = -1.0; }
    mesh.bounds_min.z = -1.0;
    mesh.indices.extend([4, 5, 6, 4, 6, 7]);
    mesh.uvs = vec![[0.25; 2]; 4];
    mesh.uvs.extend([[0.75; 2]; 4]);
    let ray = Ray { origin: DVec3::Z, direction: DVec3::NEG_Z, far: 10.0 };
    assert_eq!(intersect(ray, &mesh, &mesh.indices, &draw, None, true, None), Some(1.0));
    assert_eq!(intersect(ray, &mesh, &mesh.indices, &draw, None, true, Some(alpha)), Some(2.0));
}
