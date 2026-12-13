use super::*;
use me_asset::gltf_skin::ModelAlbedo;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO;
use serde_json::json;
use std::fs;

fn renderer() -> SceneRenderer {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.configure_textures_for_scene([0; 4], (4, 4, 4, 4));
    renderer
}

fn instantiate(project: &Path, path: &Path, renderer: &mut SceneRenderer) -> (EditorState, App, Entity) {
    let mut state = EditorState::for_project(project.to_owned(), project.join("assets"));
    let mut app = crate::build_editor_app(true);
    state.instantiate_model_3d(&mut app, renderer, path, None);
    let entity = state.selected.expect("instantiated model");
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.to_owned());
    sync_preview(&state, renderer);
    assert_eq!(metadata(&state, path).unwrap().mesh_id, app.world.get::<MeshRenderer>(entity).unwrap().mesh_id);
    (state, app, entity)
}

fn reimport(state: &mut EditorState, app: &mut App, renderer: &mut SceneRenderer) {
    assert!(control_actions::handle_unity_command("Btn_GlbReimport", state, app, Some(renderer)));
    assert!(state.status_message.contains("Reimported"), "{}", state.status_message);
}

#[path = "model_refresh_tests/mesh_selection.rs"]
mod mesh_selection;

#[test]
fn model_refresh_stages_changed_static_and_skinned_buffers_until_reimport() {
    let mut renderer = renderer();
    for skinned in [true, false] {
        let project = stage();
        let path = model(project.path(), if skinned { "Animated" } else { "Static" }, 1.0);
        if !skinned {
            let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            doc.as_object_mut().unwrap().remove("skins");
            doc["nodes"][0] = json!({"mesh":0});
            doc["meshes"][0]["primitives"][0]["attributes"] = json!({"POSITION":0});
            fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        }
        let (mut state, mut app, entity) = instantiate(project.path(), &path, &mut renderer);
        let original = metadata(&state, &path).unwrap().mesh_id;
        let slots = renderer.all_meshes().len();
        let buffer = path.with_extension("bin");
        let mut bytes = fs::read(&buffer).unwrap();
        bytes[12..16].copy_from_slice(&0.75f32.to_le_bytes());
        fs::write(&buffer, bytes).unwrap();
        state.refresh_assets();
        sync_preview(&state, &mut renderer);
        let preview = metadata(&state, &path).unwrap();
        assert_ne!(preview.mesh_id, original);
        assert_eq!(preview.local_size()[0], 0.75);
        assert_eq!(renderer.mesh_skin_joint_count(preview.mesh_id).is_some(), skinned);
        for _ in 0..3 {
            state.sync_skinning_3d(&mut app, Some(&mut renderer));
            assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, original);
            state.refresh_assets();
            sync_preview(&state, &mut renderer);
            assert_eq!(metadata(&state, &path).unwrap().mesh_id, preview.mesh_id);
        }
        reimport(&mut state, &mut app, &mut renderer);
        sync_preview(&state, &mut renderer);
        assert_eq!(app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, preview.mesh_id);
        assert_eq!(renderer.all_meshes().len(), slots + 1);
    }
}

fn write_map(path: &Path, pixel: [u8; 4]) -> ModelAlbedo {
    image::RgbaImage::from_pixel(1, 1, image::Rgba(pixel)).save(path).unwrap();
    ModelAlbedo::from_encoded(fs::read(path).unwrap()).unwrap()
}

#[test]
fn model_refresh_isolates_preview_maps_and_reimports_texture_only_edits() {
    let project = stage();
    let path = model(project.path(), "Arm", 1.0);
    let map = path.with_extension("png");
    let red = write_map(&map, [255, 0, 0, 255]);
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    // The fixture's final 24 bytes can also be read as three UV pairs.
    doc["accessors"].as_array_mut().unwrap().push(json!({"bufferView":4,"componentType":5126,"count":3,"type":"VEC2"}));
    doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = json!(5);
    doc["images"] = json!([{"uri":"Arm.png"}]);
    doc["textures"] = json!([{"source":0}]);
    doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":0});
    fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut renderer = renderer();
    let (mut state, mut app, entity) = instantiate(project.path(), &path, &mut renderer);
    let mesh = *app.world.get::<MeshRenderer>(entity).unwrap();
    assert_eq!(mesh.albedo_tex, MODEL_SOURCE_ALBEDO);
    let slots = renderer.all_meshes().len();
    let layer = |app: &App, state: &EditorState| {
        let scene = crate::viewport_scene::build_preview_scene(app, state, 1.0);
        assert_eq!(scene.draws[0].mesh_id, mesh.mesh_id);
        scene.draws[0].metallic_roughness_model[3] as u32
    };
    let red_layer = layer(&app, &state);
    assert_eq!(red_layer, renderer.model_albedo_layer(&red).unwrap());
    let blue = write_map(&map, [0, 0, 255, 255]);
    state.refresh_assets();
    sync_preview(&state, &mut renderer);
    let blue_layer = layer(&app, &state);
    assert_ne!(blue_layer, red_layer);
    assert_eq!(blue_layer, renderer.model_albedo_layer(&blue).unwrap());
    assert!(renderer.bind_model_albedo(mesh.mesh_id, Some(&blue)).is_err(), "preview must leave red bound");
    reimport(&mut state, &mut app, &mut renderer);
    assert!(renderer.bind_model_albedo(mesh.mesh_id, Some(&red)).is_err(), "scene must now use blue");
    assert!(!skinning_3d::skinning_issues(&app.world, entity).iter().any(|issue| issue.code == "ModelAlbedoUnavailable"));
    sync_preview(&state, &mut renderer);
    assert_eq!(layer(&app, &state), blue_layer);

    write_map(&map, [255, 0, 0, 255]);
    reimport(&mut state, &mut app, &mut renderer);
    state.refresh_assets(); // index revision advances before the first draw after reimport
    sync_preview(&state, &mut renderer);
    assert_eq!(layer(&app, &state), red_layer);
    assert_eq!(renderer.all_meshes().len(), slots);
    renderer.configure_textures_for_scene([0; 4], (4, 4, 4, 4));
    assert_eq!(renderer.model_albedo_layer(&blue).unwrap(), red_layer);
    sync_preview(&state, &mut renderer);
    assert_ne!(layer(&app, &state), red_layer);
    assert_eq!(layer(&app, &state), renderer.model_albedo_layer(&red).unwrap());
}
