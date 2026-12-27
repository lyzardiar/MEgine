use super::*;
use image::{ImageEncoder, codecs::png::PngEncoder};
use me_asset::gltf_skin::ModelAlbedo;

#[test]
fn project_texture_layers_share_capacity_without_overwriting_legacy_or_gltf() {
    let gpu = GpuDevice::new_headless(Default::default()).expect("headless GPU adapter");
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = SceneRenderer::new(gpu.clone(), format);
    let initial = renderer.project_texture_generation();
    // Keep the real array and upload path while making capacity tests inexpensive.
    renderer.configure_textures_for_scene([0; 4], (4, 4, 4, 4));
    let configured = renderer.project_texture_generation();
    assert_ne!(configured, initial);

    let legacy = renderer.upload_albedo_rgba(1, 1, &[255, 255, 255, 151]);
    let mut png = Vec::new();
    PngEncoder::new(&mut png).write_image(&[200, 90, 40, 255], 1, 1, image::ExtendedColorType::Rgba8).unwrap();
    let image = ModelAlbedo::from_encoded(png).unwrap();
    renderer.bind_model_albedo(0, Some(&image)).unwrap();
    let model = renderer.model_materials.resolve(0, MODEL_SOURCE_ALBEDO as f32) as u32;
    assert!(legacy > 0 && model > legacy);

    let digest = [7; 32];
    let rgba = [128, 129, 255, 23];
    assert!(renderer.upload_project_texture(false, digest, 0, 1, &rgba).is_err());
    assert!(renderer.upload_project_texture(false, digest, 2, 1, &rgba).is_err());
    assert!(renderer.upload_project_texture(false, digest, u32::MAX, 2, &rgba).is_err());
    assert_eq!(renderer.project_texture_layer(false, digest), None);

    let mips = crate::textures::prepare_texture_mips_rgba(1, 1, &rgba, 4, true, false);
    assert!(renderer.upload_project_texture_prepared(false, digest, &mips[..mips.len() - 4]).is_err());
    assert_eq!(renderer.project_texture_layer(false, digest), None);
    let albedo = renderer.upload_project_texture_prepared(false, digest, &mips).unwrap();
    assert_eq!(renderer.upload_project_texture(false, digest, 1, 1, &rgba).unwrap(), albedo);
    assert!(albedo > model);
    assert_eq!(renderer.project_texture_layer(true, digest), None);
    let normal = renderer.upload_project_texture(true, digest, 1, 1, &rgba).unwrap();
    assert_eq!(normal, 1);
    assert_eq!(renderer.project_texture_layer(false, digest), Some(albedo));
    assert_eq!(renderer.project_texture_layer(true, digest), Some(normal));
    assert_eq!(renderer.textures.albedo_max_alpha[legacy as usize], 151);
    assert_eq!(renderer.textures.albedo_max_alpha[model as usize], 255);
    assert_eq!(renderer.textures.albedo_max_alpha[albedo as usize], 23);

    for (role, first, limit, resident) in [
        (false, renderer.textures.albedo_count(), renderer.textures.albedo_max_layers, albedo),
        (true, renderer.textures.normal_count(), renderer.textures.normal_max_layers, normal),
    ] {
        for layer in first..limit {
            let mut next_digest = [0; 32];
            next_digest[..4].copy_from_slice(&layer.to_le_bytes());
            assert_eq!(renderer.upload_project_texture(role, next_digest, 1, 1, &rgba).unwrap(), layer);
        }
        let error = renderer.upload_project_texture(role, [255; 32], 1, 1, &rgba).unwrap_err();
        assert!(error.contains("texture array is full"));
        assert_eq!(renderer.project_texture_layer(role, [255; 32]), None);
        assert_eq!(renderer.upload_project_texture(role, digest, 1, 1, &rgba).unwrap(), resident);
    }
    assert_eq!(renderer.project_texture_generation(), configured);
    assert_eq!(renderer.model_materials.resolve(0, MODEL_SOURCE_ALBEDO as f32), model as f32);
    assert_eq!(renderer.textures.albedo_max_alpha[albedo as usize], 23);

    // A reset with identical dimensions can reuse every numeric layer for different content.
    renderer.configure_textures_for_scene([0; 4], (4, 4, 4, 4));
    let reconfigured = renderer.project_texture_generation();
    assert_ne!(reconfigured, configured);
    assert_eq!(renderer.project_texture_layer(false, digest), None);
    assert_eq!(renderer.project_texture_layer(true, digest), None);
    assert_eq!(renderer.model_materials.resolve(0, MODEL_SOURCE_ALBEDO as f32), 0.0);
    assert_eq!(renderer.upload_project_texture(false, digest, 1, 1, &rgba).unwrap(), 1);
    renderer.clear_custom_assets();
    let cleared = renderer.project_texture_generation();
    assert_ne!(cleared, reconfigured);
    assert_eq!(renderer.project_texture_layer(false, digest), None);
    drop(renderer);
    gpu.queue.submit([]);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();

    let fresh = SceneRenderer::new(gpu, format);
    assert!(![initial, configured, reconfigured, cleared].contains(&fresh.project_texture_generation()));
    assert_eq!(fresh.project_texture_layer(false, digest), None);
    assert_eq!(fresh.project_texture_layer(true, digest), None);
}
