use super::*;

fn mean_green(pixels: &[u8], x: u32) -> f32 {
    let mut sum = 0u32;
    for y in (SIZE[1] / 2 - 2)..=(SIZE[1] / 2 + 2) {
        for x in (x - 2)..=(x + 2) {
            sum += u32::from(pixels[((y * SIZE[0] + x) * 4 + 1) as usize]);
        }
    }
    sum as f32 / 25.0
}

#[test]
fn point_shadow_six_faces_darkens_only_occluded_receiver_pixels() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = crate::pipeline_asset::AntiAliasingMode::Disabled;
    scene.env.ssao_enabled = false;
    scene.env.ibl_intensity = 0.0;
    scene.dir_light = None;
    let mut world = me_ecs::World::new();
    scene.point_lights = vec![ExtractedPointLight { position: Vec3::ZERO, range: 10.0, color: Vec3::ONE, intensity: 24.0 }];
    scene.point_light_sources = vec![crate::PointLightSource { entity: world.spawn_empty().id(), hierarchy_order: 0, cast_shadows: true }];

    let mut receiver = scene.draws[0].clone();
    receiver.entity = world.spawn_empty().id();
    receiver.mesh_id = 0;
    receiver.dynamic_occlusion = false;
    receiver.render_flags[0] = 1.0;
    receiver.render_flags[2] = crate::ShadowCastingMode::Off as u8 as f32;
    let mut caster = receiver.clone();
    caster.entity = world.spawn_empty().id();
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;

    for (direction, up) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::Z),
        (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y)] {
        scene.camera = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, direction, up, 1.3, 1.5);
        // The caster covers the center ray. The offset patch still sees the light.
        receiver.model = Mat4::from_translation(direction * 4.0) * Mat4::from_scale(Vec3::splat(4.0) - direction.abs() * 3.8);
        caster.model = Mat4::from_translation(direction * 2.0) * Mat4::from_scale(Vec3::splat(0.75));
        scene.draws = vec![receiver.clone(), caster.clone()];
        scene.point_light_sources[0].cast_shadows = true;
        let shadowed = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
        assert_eq!((shadowed.local_lights_uploaded, shadowed.shadow_instances), (1, 1), "{direction:?} caster must be submitted to only one face");
        let shadowed = output.readback_rgba8(&gpu).unwrap();

        scene.point_light_sources[0].cast_shadows = false;
        let lit = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
        assert_eq!((lit.local_lights_uploaded, lit.shadow_draws), (1, 0));
        let lit = output.readback_rgba8(&gpu).unwrap();
        let center = SIZE[0] / 2;
        let control = center + 30;
        assert!(mean_green(&lit, center) - mean_green(&shadowed, center) > 12.0, "{direction:?} receiver center must show a cast shadow");
        assert!(mean_green(&lit, control) > 20.0, "{direction:?} control must receive the light");
        assert!((mean_green(&lit, control) - mean_green(&shadowed, control)).abs() < 3.0, "{direction:?} unoccluded control must stay lit");
    }
}

#[test]
fn point_shadow_keeps_flat_receivers_lit_and_captures_thin_nearby_casters() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Disabled;
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.dir_light = None;

    let mut world = me_ecs::World::new();
    scene.point_light_sources = vec![crate::PointLightSource { entity: world.spawn_empty().id(), hierarchy_order: 0, cast_shadows: false }];
    let mut receiver = scene.draws[0].clone();
    receiver.entity = world.spawn_empty().id();
    receiver.mesh_id = 2; // Plane extends 10 units on each side with a +Y normal.
    receiver.dynamic_occlusion = false;
    receiver.base_color = [0.8, 0.8, 0.8, 1.0];
    receiver.metallic_roughness_model[0] = 0.0;
    receiver.metallic_roughness_model[1] = 0.85;
    receiver.render_flags[0] = 1.0;
    receiver.render_flags[2] = crate::ShadowCastingMode::On as u8 as f32;
    let mut caster = receiver.clone();
    caster.entity = world.spawn_empty().id();
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;

    for (range, surface, gap) in [(22.0, Vec3::new(12.0, -6.0, 0.0), 0.022), (60.0, Vec3::new(36.0, -18.0, 0.0), 0.5)] {
        scene.camera = crate::ExtractedCamera::from_pose_ortho(surface + Vec3::Y * 18.0, Vec3::NEG_Y, Vec3::Z, 3.0, 1.5);
        scene.camera.clear_flags = crate::CameraClearFlags::SolidColor;
        receiver.model = Mat4::from_translation(surface) * Mat4::from_scale(Vec3::new(0.5, 1.0, 0.5));
        // Put the blocker on the center light ray and leave room for the full +X PCF footprint.
        let blocker = surface * (1.0 + gap / surface.y);
        caster.model = Mat4::from_translation(blocker) * Mat4::from_scale(Vec3::new(0.195, 1.0, 0.195));
        let point = ExtractedPointLight { position: Vec3::ZERO, range, color: Vec3::ONE, intensity: 2.0 * surface.length_squared() };
        let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene, lights, casters| {
            let stats = renderer.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
            assert_eq!((stats.local_lights_uploaded, stats.shadow_instances, stats.mesh_instances), (lights, casters, 1), "range {range}, gap {gap}");
            let pixels = output.readback_rgba8(&gpu).unwrap();
            [SIZE[0] / 2, SIZE[0] / 2 + 40].map(|x| mean_green(&pixels, x))
        };

        scene.draws = vec![receiver.clone(), caster.clone()];
        scene.point_light_sources[0].cast_shadows = false;
        scene.point_lights.clear();
        let no_light = render(&mut renderer, &scene, 0, 0);
        scene.point_lights.push(ExtractedPointLight { range: range * 0.25, ..point });
        let short_range = render(&mut renderer, &scene, 1, 0);
        scene.point_lights[0] = point;
        let shadows_disabled = render(&mut renderer, &scene, 1, 0);

        scene.point_light_sources[0].cast_shadows = true;
        scene.draws.truncate(1);
        let unobstructed = render(&mut renderer, &scene, 1, 1);
        scene.draws.push(caster.clone());
        let obstructed = render(&mut renderer, &scene, 1, 2);

        for patch in 0..2 {
            let dark = no_light[patch];
            assert!(dark <= 3.0, "range {range}, patch {patch}: no-light green level {dark}");
            assert!((short_range[patch] - dark).abs() <= 3.0, "range {range}, patch {patch}: short-range green level {}", short_range[patch]);
            assert!(shadows_disabled[patch] - dark > 30.0, "range {range}, patch {patch}: lit green level {}", shadows_disabled[patch]);
        }
        let retained = |sample: [f32; 2], patch: usize| (sample[patch] - no_light[patch]) / (shadows_disabled[patch] - no_light[patch]);
        let clear = [retained(unobstructed, 0), retained(unobstructed, 1)];
        let blocked = [retained(obstructed, 0), retained(obstructed, 1)];
        eprintln!("range {range}, gap {gap}: no light {no_light:?}, short range {short_range:?}, shadows disabled {shadows_disabled:?}, clear {unobstructed:?}, blocked {obstructed:?}");
        assert!(clear.iter().all(|green| (green - 1.0).abs() <= 0.06), "range {range}, gap {gap}: unoccluded plane retained {clear:?}");
        assert!(blocked[0] <= 0.60, "range {range}, gap {gap}: center retained {}", blocked[0]);
        assert!((blocked[1] - 1.0).abs() <= 0.06, "range {range}, gap {gap}: side retained {}", blocked[1]);
    }
}

#[test]
fn point_shadow_seams_keep_sloped_receivers_and_atlas_slots_consistent() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let mut scene = ExtractedScene::material_preview(None, 1.5);
    scene.pipeline.additional_light_shadows = true;
    scene.pipeline.fallback_directional_light = false;
    scene.pipeline.anti_aliasing = crate::AntiAliasingMode::Disabled;
    scene.env.ambient_intensity = 0.0;
    scene.env.ibl_intensity = 0.0;
    scene.env.ssao_enabled = false;
    scene.dir_light = None;

    let mut world = me_ecs::World::new();
    let light = world.spawn_empty().id();
    scene.point_light_sources = [light, world.spawn_empty().id()].map(|entity| crate::PointLightSource {
        entity, hierarchy_order: 0, cast_shadows: false,
    }).to_vec();
    let mut receiver = scene.draws[0].clone();
    receiver.entity = world.spawn_empty().id();
    receiver.mesh_id = 2;
    receiver.dynamic_occlusion = false;
    receiver.base_color = [0.8, 0.8, 0.8, 1.0];
    receiver.metallic_roughness_model[0] = 0.0;
    receiver.metallic_roughness_model[1] = 0.85;
    receiver.render_flags[0] = 1.0;
    receiver.render_flags[2] = crate::ShadowCastingMode::On as u8 as f32;
    let mut caster = receiver.clone();
    caster.entity = world.spawn_empty().id();
    caster.render_flags[2] = crate::ShadowCastingMode::ShadowsOnly as u8 as f32;

    for (surface, right) in [(Vec3::new(6.0, -3.0, 6.0), Vec3::X - Vec3::Z), (Vec3::new(-6.0, -6.0, 6.0), Vec3::X + Vec3::Z)] {
        let right = right.normalize();
        let normal = Vec3::Y * 0.8 - Vec3::new(surface.x, 0.0, surface.z).normalize() * 0.6;
        let up = normal.cross(right);
        scene.camera = crate::ExtractedCamera::from_pose_ortho(surface + normal * 20.0, -normal, up, 1.35, 1.5);
        scene.camera.clear_flags = crate::CameraClearFlags::SolidColor;
        let plane = |center: Vec3, scale: f32| Mat4::from_cols((right * scale).extend(0.0), normal.extend(0.0), (-up * scale).extend(0.0), center.extend(1.0));
        receiver.model = plane(surface, 0.2);
        caster.model = plane(surface * (1.0 + 0.045 / normal.dot(surface)), 0.055);
        scene.draws = vec![receiver.clone(), caster.clone()];
        scene.point_lights = vec![
            ExtractedPointLight { position: Vec3::ZERO, range: 18.0, color: Vec3::ONE, intensity: 2.0 * surface.length_squared() },
            // This light has priority for a shadow slot but cannot illuminate either mesh.
            ExtractedPointLight { position: -surface.normalize() * 12.0, range: 1.0, color: Vec3::ONE, intensity: 5_000.0 },
        ];
        let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
            let stats = renderer.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
            assert_eq!((stats.local_lights_uploaded, stats.mesh_instances), (2, 1), "receiver at {surface:?}");
            let pixels = output.readback_rgba8(&gpu).unwrap();
            // Columns 47/48 cross the face blend. Row 19 samples the filtering footprint at the blocker edge.
            let probes = [(18u32, 32u32), (44, 32), (47, 32), (48, 32), (51, 32), (77, 32), (47, 19), (48, 19)];
            let green = probes.map(|(x, y)| {
                ((y - 1)..=(y + 1)).map(|row| u32::from(pixels[((row * SIZE[0] + x) * 4 + 1) as usize])).sum::<u32>() as f32 / 3.0
            });
            (stats.shadow_instances, green)
        };

        scene.point_light_sources.iter_mut().for_each(|source| source.cast_shadows = false);
        let (shadow_instances, lit) = render(&mut renderer, &scene);
        assert_eq!(shadow_instances, 0);
        assert!(lit.iter().all(|green| *green > 30.0), "receiver at {surface:?}, lit {lit:?}");
        let retained = |sample: [f32; 8]| std::array::from_fn::<_, 8, _>(|i| sample[i] / lit[i]);

        scene.point_light_sources[0].cast_shadows = true;
        scene.draws.truncate(1);
        let (shadow_instances, clear) = render(&mut renderer, &scene);
        assert!(shadow_instances >= 2, "receiver at {surface:?} must cast across the face boundary");
        let clear = retained(clear);
        assert!(clear.iter().all(|green| (1.0 - green).abs() <= 0.08), "receiver at {surface:?}, unobstructed {clear:?}");

        scene.draws.push(caster.clone());
        assert_eq!(scene.point_shadow_status(light, &scene.camera, true), crate::PointShadowStatus::Assigned(0));
        let (shadow_instances, first_slot) = render(&mut renderer, &scene);
        assert!(shadow_instances >= 2, "blocker at {surface:?} must cast across the face boundary");
        scene.point_light_sources[1].cast_shadows = true;
        assert_eq!(scene.point_shadow_status(light, &scene.camera, true), crate::PointShadowStatus::Assigned(1));
        let (_, second_slot) = render(&mut renderer, &scene);

        let blocked = retained(first_slot);
        eprintln!("receiver at {surface:?}: lit {lit:?}, clear {clear:?}, atlas slot 0 {first_slot:?}, atlas slot 1 {second_slot:?}");
        assert!(first_slot.iter().zip(second_slot).all(|(a, b)| (a - b).abs() <= 3.0), "point shadow changed across atlas slots at {surface:?}");
        assert!(blocked[1..5].iter().all(|green| *green <= 0.60), "receiver at {surface:?}, occluded seam {blocked:?}");
        assert!([blocked[0], blocked[5]].iter().all(|green| (1.0 - green).abs() <= 0.06), "receiver at {surface:?}, side controls {blocked:?}");
        assert!(blocked[6..].iter().all(|green| (0.12..=0.96).contains(green)), "receiver at {surface:?}, blocker edge {blocked:?}");
        assert!((blocked[6] - blocked[7]).abs() <= 0.10, "receiver at {surface:?}, penumbra differs across the seam {blocked:?}");
    }
}
