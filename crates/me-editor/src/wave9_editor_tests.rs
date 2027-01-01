//! Focused unit tests for Wave 9 Editor & Player wiring.

use crate::state::EditorState;
use me_ecs::LocalTransform;
use me_project::environment_settings::ProjectEnvironmentSettings;
use me_project::quality_settings::{ProjectQualitySettings, QualityAntiAliasing};
use me_render::{AdvancedPbr3D, AntiAliasingMode, MeshRenderer, RenderPipelineAsset};
use me_ui::UiTree;
use std::f32::consts::TAU;
use std::fs;
use std::path::Path;

fn temp_project() -> (me_project::StagingDir, std::path::PathBuf) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir_all(&assets).unwrap();
    (stage, assets)
}

fn find_btn_label(tree: &UiTree, name: &str) -> Option<String> {
    let (_, node) = tree.iter().find(|(_, n)| n.name == name)?;
    if let me_ui::WidgetKind::Button { label, .. } = &node.kind {
        if !label.is_empty() {
            return Some(label.clone());
        }
    }
    node.children.iter().find_map(|&cid| {
        if let me_ui::WidgetKind::Label { text, .. } = &tree.get(cid)?.kind {
            Some(text.clone())
        } else {
            None
        }
    })
}

#[test]
fn wave9_urp_taa_cycle_label_clustered_lighting_and_history_slider() {
    let (stage, assets) = temp_project();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(stage.path().into(), assets);
    app.world.insert_resource(RenderPipelineAsset {
        anti_aliasing: AntiAliasingMode::Disabled,
        clustered_lighting: true,
        taa_history_weight: 0.90,
        ..Default::default()
    });

    let expected_cycle = [
        (AntiAliasingMode::FxaaQuality, "AA: FXAA"),
        (AntiAliasingMode::Msaa4x, "AA: MSAA 4x"),
        (AntiAliasingMode::Taa, "AA: TAA"),
        (AntiAliasingMode::Disabled, "AA: OFF"),
    ];
    for (mode, label) in expected_cycle {
        assert!(crate::urp_settings::handle_urp_command("UrpAa_Toggle", &mut state, &mut app));
        assert_eq!(app.world.resource::<RenderPipelineAsset>().anti_aliasing, mode);
        let mut tree = UiTree::new();
        let root = tree.spawn("SettingsQualityContent", me_ui::WidgetKind::Panel, Default::default());
        tree.set_root(root);
        crate::urp_settings::build_urp_project_settings(&mut tree, root, &app, &state);
        assert_eq!(find_btn_label(&tree, "UrpAa_Toggle").as_deref(), Some(label));
    }

    assert!(crate::urp_settings::handle_urp_command("UrpClusteredLighting_Toggle", &mut state, &mut app));
    assert!(!app.world.resource::<RenderPipelineAsset>().clustered_lighting);
    let mut tree = UiTree::new();
    let root = tree.spawn("SettingsQualityContent", me_ui::WidgetKind::Panel, Default::default());
    tree.set_root(root);
    crate::urp_settings::build_urp_project_settings(&mut tree, root, &app, &state);
    assert_eq!(find_btn_label(&tree, "UrpClusteredLighting_Toggle").as_deref(), Some("Clustered Lights: OFF"));

    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_UrpTaaHistory", 0.5));
    let weight = app.world.resource::<RenderPipelineAsset>().taa_history_weight;
    assert!((weight - 0.49).abs() < 1e-4, "expected ~0.49, got {weight}");
}

#[test]
fn wave9_quality_settings_persists_taa() {
    let (stage, assets) = temp_project();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(stage.path().into(), assets);
    app.world.insert_resource(RenderPipelineAsset {
        anti_aliasing: AntiAliasingMode::Msaa4x,
        ..Default::default()
    });

    assert!(crate::urp_settings::handle_urp_command("UrpAa_Toggle", &mut state, &mut app));
    assert_eq!(app.world.resource::<RenderPipelineAsset>().anti_aliasing, AntiAliasingMode::Taa);
    assert!(crate::urp_settings::handle_urp_command("UrpQualityApplyBtn", &mut state, &mut app));
    assert!(crate::urp_settings::handle_urp_command("UrpQualitySaveBtn", &mut state, &mut app));

    let reloaded = ProjectQualitySettings::load(stage.path()).unwrap();
    assert_eq!(reloaded.active_preset().anti_aliasing, QualityAntiAliasing::Taa);
}

#[test]
fn wave9_ssr_and_volumetric_fog_live_toggle_and_project_persistence() {
    let (stage, assets) = temp_project();
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(stage.path().into(), assets);

    assert!(crate::preview_lighting::command(&mut state, &mut app, "LightSsrEnabledToggle"));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_SsrIntensity", 0.75));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_SsrMaxDistance", 0.5));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_SsrMaxSteps", 1.0));

    assert!(crate::preview_lighting::command(&mut state, &mut app, "LightVolFogEnabledToggle"));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_VolFogDensity", 0.2));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_VolFogAnisotropy", 0.5));
    assert!(crate::preview_lighting::slider(&mut state, &mut app, "Slider_VolFogSteps", 0.5));

    let env = crate::preview_lighting::viewport_environment(&state);
    assert!(env.ssr.enabled);
    assert!((env.ssr.intensity - 1.5).abs() < 1e-4);
    assert_eq!(env.ssr.max_steps, 64);
    assert!(env.volumetric_fog.enabled);
    assert!((env.volumetric_fog.density - 0.1).abs() < 1e-4);
    assert_eq!(env.volumetric_fog.step_count, 36);

    let mut proj = ProjectEnvironmentSettings::default();
    crate::lighting_panel::sync_to_project_environment(&mut proj, &state.tools);
    assert!(proj.ssr.is_valid() && proj.volumetric_fog.is_valid());

    let encoded = ron::to_string(&proj).unwrap();
    let decoded = ProjectEnvironmentSettings::from_ron_bytes(encoded.as_bytes()).unwrap();
    let mut restored = crate::tool_state::ToolWindowState::default();
    crate::lighting_panel::apply_from_project_environment(&mut restored, &decoded);
    assert_eq!(restored.ssr, state.tools.ssr);
    assert_eq!(restored.volumetric_fog, state.tools.volumetric_fog);

    let mapped = me_scene::project_scene_environment(&decoded);
    assert_eq!(mapped.ssr.enabled, true);
    assert_eq!(mapped.ssr.max_steps, 64);
    assert_eq!(mapped.volumetric_fog.enabled, true);
    assert_eq!(mapped.volumetric_fog.step_count, 36);
}

#[test]
fn wave9_advanced_pbr_attach_edit_undo_redo_and_remove() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn((MeshRenderer::default(), LocalTransform::IDENTITY)).id();
    state.select_entity(Some(entity), &app);

    assert!(app.world.get::<AdvancedPbr3D>(entity).is_none());
    assert!(crate::inspector_advanced_pbr::command("Btn_AdvancedPbr_Toggle", &mut state, &mut app));
    assert!(app.world.get::<AdvancedPbr3D>(entity).is_some());

    assert!(crate::inspector_advanced_pbr::slider("Slider_AdvPbr_Clearcoat", 0.75, &mut state, &mut app));
    assert!(crate::inspector_advanced_pbr::slider("Slider_AdvPbr_Anisotropy", 0.75, &mut state, &mut app));
    assert!(crate::inspector_advanced_pbr::slider("Slider_AdvPbr_AnisotropyRotation", 0.25, &mut state, &mut app));
    assert!(crate::inspector_advanced_pbr::slider("Slider_AdvPbr_SssStrength", 0.6, &mut state, &mut app));
    assert!(crate::inspector_advanced_pbr::slider("Slider_AdvPbr_SssColorR", 0.9, &mut state, &mut app));

    let pbr = app.world.get::<AdvancedPbr3D>(entity).copied().unwrap();
    assert!((pbr.clearcoat - 0.75).abs() < 1e-4);
    assert!((pbr.anisotropy - 0.5).abs() < 1e-4);
    assert!((pbr.anisotropy_rotation - 0.25 * TAU).abs() < 1e-4);
    assert!((pbr.subsurface_strength - 0.6).abs() < 1e-4);
    assert!((pbr.subsurface_color[0] - 0.9).abs() < 1e-4);

    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<AdvancedPbr3D>(entity).unwrap().subsurface_color[0], AdvancedPbr3D::default().subsurface_color[0]);
    assert!(state.redo(&mut app).is_some());
    assert!((app.world.get::<AdvancedPbr3D>(entity).unwrap().subsurface_color[0] - 0.9).abs() < 1e-4);

    assert!(crate::inspector_advanced_pbr::command("Btn_AdvancedPbr_Toggle", &mut state, &mut app));
    assert!(app.world.get::<AdvancedPbr3D>(entity).is_none());
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<AdvancedPbr3D>(entity).is_some());
}

#[test]
fn wave9_mmat_and_legacy_v1_material_roundtrip_advanced_pbr() {
    let json = r#"{
        "shader": "pbr",
        "base_color": [0.8, 0.7, 0.6, 1.0],
        "metallic": 0.2,
        "roughness": 0.3,
        "clearcoat": 0.85,
        "clearcoat_roughness": 0.12,
        "anisotropy": -0.45
    }"#;
    let v1: crate::asset_import::V1MaterialFile = serde_json::from_str(json).unwrap();
    assert!((v1.clearcoat - 0.85).abs() < 1e-5);
    assert!((v1.clearcoat_roughness - 0.12).abs() < 1e-5);
    assert!((v1.anisotropy + 0.45).abs() < 1e-5);

    let (stage, assets) = temp_project();
    let state = EditorState::for_project(stage.path().into(), assets);
    let mmat_path = stage.path().join("assets/Clearcoat.mmat");
    fs::write(&mmat_path, json).unwrap();
    let authoring = crate::asset_db::material_authoring_roundtrip_for_test(&state, &mmat_path, json).unwrap();
    assert!((authoring.clearcoat - 0.85).abs() < 1e-5);
    assert!((authoring.clearcoat_roughness - 0.12).abs() < 1e-5);
    assert!((authoring.anisotropy + 0.45).abs() < 1e-5);

    let ron_text = r#"(
        schema_version: 1,
        base_color: (0.8, 0.7, 0.6, 1.0),
        metallic: 0.2,
        roughness: 0.3,
        clearcoat: 0.7,
        clearcoat_roughness: 0.15,
        subsurface_color: (0.9, 0.4, 0.3),
        subsurface_strength: 0.5,
        subsurface_wrap: 0.6,
        subsurface_thickness: 2.2,
        anisotropy: 0.35,
        anisotropy_rotation: 1.1,
    )"#;
    let decoded = crate::asset_db::material_snapshot_roundtrip_for_test(ron_text).unwrap();
    assert!((decoded.clearcoat - 0.7).abs() < 1e-5);
    assert!((decoded.subsurface_strength - 0.5).abs() < 1e-5);
    assert!((decoded.subsurface_thickness - 2.2).abs() < 1e-5);
    assert!((decoded.anisotropy - 0.35).abs() < 1e-5);
    assert!((decoded.anisotropy_rotation - 1.1).abs() < 1e-5);
}
