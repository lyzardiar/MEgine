//! No-window material import and rendering check using the same loader as the Project panel.

use crate::{asset_import, build_editor_app, build_viewport_scene, state::EditorState};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_render::{RenderPipelineAsset, SceneRenderer, UrpQualityTier};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

pub fn verify(args: &[String]) -> Result<(), String> {
    let value = |flag| args.windows(2).find(|pair| pair[0] == flag && !pair[1].starts_with("--")).map(|pair| pair[1].as_str());
    let out = Path::new(value("--verify-urp-materials").ok_or("Expected --verify-urp-materials <output directory>")?);
    let scene_rel = value("--mscene").ok_or("Expected --mscene <scene path>")?;
    let tiers = value("--urp-tiers").unwrap_or("ultra,low,ultra").split(',').map(|name| {
        let tier = match name {
            "low" => UrpQualityTier::Performant,
            "medium" => UrpQualityTier::Balanced,
            "high" => UrpQualityTier::HighFidelity,
            "ultra" => UrpQualityTier::Ultra,
            _ => return Err(format!("Unknown URP tier '{name}'")),
        };
        Ok((name, tier))
    }).collect::<Result<Vec<_>, _>>()?;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|e| e.to_string())?;
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut app = build_editor_app(true);
    let mut editor = EditorState::default();
    let path = editor.project_root.join(scene_rel);
    let (width, height) = (1280, 720);
    let mut records = Vec::new();
    for (step, (name, tier)) in tiers.into_iter().enumerate() {
        let pipeline = RenderPipelineAsset::from_tier(tier);
        let cap = pipeline.max_texture_size;
        app.world.insert_resource(pipeline);
        let loaded = asset_import::load_mscene_file(&editor.project_root, &path, &mut app, &mut renderer)?;
        let meshes = loaded.count;
        editor.apply_loaded_orca_scene(&mut app, loaded);
        app.tick_edit_only();
        let mut scene = build_viewport_scene(&app, &editor, false, width as f32 / height as f32);
        let transparent_draws = scene.draws.iter().filter(|draw| draw.is_transparent()).count();
        let (rgba, stats) = renderer.render_headless_capture(&scene, width, height).map_err(|e| e.to_string())?;
        let (a, n, o, e) = renderer.material_texture_sizes();
        let material = [a, n, o, e];
        let hdr = renderer.environment_texture_size();
        scene.draws.retain(|draw| !draw.is_transparent());
        let (opaque, _) = renderer.render_headless_capture(&scene, width, height).map_err(|e| e.to_string())?;
        let changed_pixels = rgba.as_chunks::<4>().0.iter().zip(opaque.as_chunks::<4>().0).filter(|(a, b)| a[..3] != b[..3]).count();
        let output = out.join(format!("{step:02}-{name}.png"));
        image::save_buffer(&output, &rgba, width, height, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
        let pass = material.iter().all(|&size| size <= cap) && (transparent_draws == 0 || changed_pixels > 0);
        let record = json!({
            "step": step, "tier": name, "cap": cap, "material_gpu_sizes": material, "hdr_size_with_mips": hdr,
            "meshes": meshes, "draw_count": stats.draw_count, "transparent_draws": transparent_draws,
            "transparent_changed_pixels": changed_pixels, "image": output, "pass": pass
        });
        println!("{record}");
        records.push(record);
    }
    let report = json!({ "scene": scene_rel, "adapter": crate::gpu_label(&gpu), "steps": records });
    let data = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(out.join("report.json"), data).map_err(|e| e.to_string())?;
    if records.iter().any(|record| record["pass"] != true) {
        return Err("URP import or transparent pass check failed".into());
    }
    Ok(())
}
