//! Round-trip, snapshot, transaction, prefab diff, environment, and quality tests for Wave 9 (v110).

use crate::format::{
    SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin, encode_scene_bin,
    restore_scene_snapshot,
};
use crate::prefab_diff::{
    PrefabFieldId, copy_prefab_field, diff_prefab_instance, track_prefab_edits,
};
use crate::{
    PlayWorldSnapshot, SceneOp, SceneScriptHost, TransactionBatch, TransactionLog,
    project_scene_environment,
};
use me_ecs::{LocalTransform, World, WorldTransform};
use me_project::environment_settings::{
    ProjectEnvironmentSettings, ProjectSsrSettings, ProjectVolumetricFogSettings,
};
use me_project::quality_settings::{QualityAntiAliasing, QualityPresetDef};
use me_render::{AdvancedPbr3D, AntiAliasingMode};
use std::collections::HashMap;

fn sample_advanced_pbr() -> AdvancedPbr3D {
    AdvancedPbr3D {
        clearcoat: 0.75,
        clearcoat_roughness: 0.12,
        clearcoat_normal_tex: 4,
        subsurface_color: [0.95, 0.3, 0.2],
        subsurface_strength: 0.55,
        subsurface_wrap: 0.45,
        subsurface_thickness: 1.8,
        anisotropy: -0.6,
        anisotropy_rotation: 0.85,
    }
}

#[test]
fn v110_binary_and_ron_round_trip_advanced_pbr_some_and_none() {
    let mut world = World::new();
    let pbr = sample_advanced_pbr();
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, pbr));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY));

    let doc = capture_scene_document(&mut world, "v110-roundtrip");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(doc.schema_version, 110);
    assert_eq!(doc.entities[0].advanced_pbr_3d, Some(pbr));
    assert_eq!(doc.entities[1].advanced_pbr_3d, None);

    let bin = encode_scene_bin(&doc).expect("encode v110 bin");
    assert!(bin.starts_with(b"MSCEN110"));
    let decoded_bin = decode_scene_bin(&bin).expect("decode v110 bin");
    assert_eq!(decoded_bin.entities[0].advanced_pbr_3d, Some(pbr));
    assert_eq!(decoded_bin.entities[1].advanced_pbr_3d, None);

    #[cfg(feature = "ron-format")]
    {
        let ron_text =
            ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("encode ron");
        assert!(ron_text.contains("advanced_pbr_3d"));
        let decoded_ron = crate::format::decode_scene_ron(&ron_text).expect("decode ron");
        assert_eq!(decoded_ron.entities[0].advanced_pbr_3d, Some(pbr));
        assert_eq!(decoded_ron.entities[1].advanced_pbr_3d, None);
    }

    let mut restored = World::new();
    restore_scene_snapshot(&mut restored, &decoded_bin);
    let values: Vec<_> = restored.query::<&AdvancedPbr3D>().iter(&restored).copied().collect();
    assert_eq!(values, vec![pbr]);
}

#[test]
fn v110_play_snapshot_captures_and_restores_advanced_pbr() {
    let mut world = World::new();
    let pbr = sample_advanced_pbr();
    let e = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, pbr)).id();

    let snapshot = PlayWorldSnapshot::capture(&mut world, "play-v110");
    world.entity_mut(e).remove::<AdvancedPbr3D>();
    assert!(world.get::<AdvancedPbr3D>(e).is_none());

    snapshot.restore(&mut world);
    let values: Vec<_> = world.query::<&AdvancedPbr3D>().iter(&world).copied().collect();
    assert_eq!(values, vec![pbr]);
}

#[test]
fn v110_transactions_apply_undo_redo_and_reject_invalid_advanced_pbr() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let e = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let pbr = sample_advanced_pbr();

    log.apply(
        &mut world,
        TransactionBatch {
            label: "Set AdvancedPbr3D".into(),
            ops: vec![SceneOp::SetAdvancedPbr3D {
                entity_bits: e.to_bits(),
                pbr: Some(Box::new(pbr)),
            }],
        },
    )
    .expect("apply valid");
    assert_eq!(world.get::<AdvancedPbr3D>(e), Some(&pbr));

    log.undo(&mut world).expect("undo");
    assert!(world.get::<AdvancedPbr3D>(e).is_none());

    log.redo(&mut world).expect("redo");
    assert_eq!(world.get::<AdvancedPbr3D>(e), Some(&pbr));

    let invalid_cases = [
        AdvancedPbr3D { clearcoat: f32::NAN, ..pbr },
        AdvancedPbr3D { clearcoat: 1.5, ..pbr },
        AdvancedPbr3D { clearcoat_roughness: 0.01, ..pbr },
        AdvancedPbr3D { subsurface_color: [0.2, -0.1, 0.5], ..pbr },
        AdvancedPbr3D { subsurface_strength: 2.0, ..pbr },
        AdvancedPbr3D { subsurface_wrap: f32::INFINITY, ..pbr },
        AdvancedPbr3D { subsurface_thickness: 0.01, ..pbr },
        AdvancedPbr3D { subsurface_thickness: 12.0, ..pbr },
        AdvancedPbr3D { anisotropy: -1.5, ..pbr },
        AdvancedPbr3D { anisotropy_rotation: f32::NEG_INFINITY, ..pbr },
    ];
    for (idx, bad) in invalid_cases.into_iter().enumerate() {
        let err = log.apply(
            &mut world,
            TransactionBatch {
                label: format!("Invalid AdvancedPbr3D {idx}"),
                ops: vec![SceneOp::SetAdvancedPbr3D {
                    entity_bits: e.to_bits(),
                    pbr: Some(Box::new(bad)),
                }],
            },
        );
        assert!(err.is_err(), "invalid_cases[{idx}] should fail");
        assert_eq!(world.get::<AdvancedPbr3D>(e), Some(&pbr));
    }

    log.apply(
        &mut world,
        TransactionBatch {
            label: "Remove AdvancedPbr3D".into(),
            ops: vec![SceneOp::SetAdvancedPbr3D { entity_bits: e.to_bits(), pbr: None }],
        },
    )
    .expect("remove");
    assert!(world.get::<AdvancedPbr3D>(e).is_none());
    log.undo(&mut world).expect("undo remove");
    assert_eq!(world.get::<AdvancedPbr3D>(e), Some(&pbr));
}

#[test]
fn v110_prefab_diff_override_and_revert_advanced_pbr() {
    let mut world = World::new();
    let base_pbr = sample_advanced_pbr();
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, base_pbr));
    let source = capture_scene_document(&mut world, "src").entities.pop().unwrap();
    let mut before = source.clone();
    before.prefab_link = Some(crate::SerializedPrefabLink {
        source: crate::PrefabSourceRef { guid: None, path: "assets/sample.mprefab.ron".into() },
        instance_root_id: before.stable_id,
        source_entity_id: source.stable_id,
        overridden_fields: Default::default(),
    });
    let mut instance = before.clone();
    let map = HashMap::from([(source.stable_id, instance.stable_id)]);

    let mut overridden = base_pbr;
    overridden.clearcoat = 0.25;
    overridden.anisotropy = 0.4;
    instance.advanced_pbr_3d = Some(overridden);

    let tracked = track_prefab_edits(&before, &instance, Some(&source), &map).expect("track");
    assert!(tracked.has_effective_change);
    assert!(tracked.overridden_fields.contains("advanced_pbr_3d.clearcoat"));
    assert!(tracked.overridden_fields.contains("advanced_pbr_3d.anisotropy"));
    assert!(!tracked.overridden_fields.contains("advanced_pbr_3d.subsurface_wrap"));

    let diffs = diff_prefab_instance(&instance, Some(&source), &map).expect("diff");
    let keys: Vec<_> = diffs.iter().map(|d| d.field.as_str()).collect();
    assert!(keys.contains(&"advanced_pbr_3d.clearcoat"));
    assert!(keys.contains(&"advanced_pbr_3d.anisotropy"));

    let field_cc: PrefabFieldId = "advanced_pbr_3d.clearcoat".parse().expect("parse clearcoat key");
    copy_prefab_field(&mut instance, &source, &map, &field_cc).expect("revert clearcoat");
    assert_eq!(instance.advanced_pbr_3d.unwrap().clearcoat, base_pbr.clearcoat);
    assert_eq!(instance.advanced_pbr_3d.unwrap().anisotropy, 0.4);

    let field_aniso: PrefabFieldId = "advanced_pbr_3d.anisotropy".parse().expect("parse anisotropy key");
    copy_prefab_field(&mut instance, &source, &map, &field_aniso).expect("revert anisotropy");
    assert_eq!(instance.advanced_pbr_3d, Some(base_pbr));
    assert!(diff_prefab_instance(&instance, Some(&source), &map).expect("diff clean").is_empty());
}

#[test]
fn project_environment_maps_ssr_and_volumetric_fog() {
    let cfg = ProjectEnvironmentSettings {
        ssr: ProjectSsrSettings {
            enabled: true,
            intensity: 1.25,
            max_distance: 48.0,
            max_roughness: 0.65,
            thickness: 0.4,
            max_steps: 40,
        },
        volumetric_fog: ProjectVolumetricFogSettings {
            enabled: true,
            density: 0.06,
            anisotropy: 0.5,
            height_falloff: 0.12,
            base_height: 2.5,
            max_distance: 140.0,
            step_count: 32,
            scatter_color: [0.7, 0.8, 0.95],
            ambient_intensity: 0.45,
            shadow_strength: 0.8,
        },
        ..Default::default()
    };
    let env = project_scene_environment(&cfg);
    assert!(env.ssr.enabled);
    assert_eq!(env.ssr.intensity, 1.25);
    assert_eq!(env.ssr.max_distance, 48.0);
    assert_eq!(env.ssr.max_roughness, 0.65);
    assert_eq!(env.ssr.thickness, 0.4);
    assert_eq!(env.ssr.max_steps, 40);

    assert!(env.volumetric_fog.enabled);
    assert_eq!(env.volumetric_fog.density, 0.06);
    assert_eq!(env.volumetric_fog.anisotropy, 0.5);
    assert_eq!(env.volumetric_fog.height_falloff, 0.12);
    assert_eq!(env.volumetric_fog.base_height, 2.5);
    assert_eq!(env.volumetric_fog.max_distance, 140.0);
    assert_eq!(env.volumetric_fog.step_count, 32);
    assert_eq!(env.volumetric_fog.scatter_color, [0.7, 0.8, 0.95]);
    assert_eq!(env.volumetric_fog.ambient_intensity, 0.45);
    assert_eq!(env.volumetric_fog.shadow_strength, 0.8);
}

#[test]
fn quality_preset_applies_and_reads_back_taa() {
    let mut preset = QualityPresetDef::high_fidelity();
    preset.anti_aliasing = QualityAntiAliasing::Taa;

    let pipeline = SceneScriptHost::pipeline_from_quality_preset(&preset);
    assert_eq!(pipeline.anti_aliasing, AntiAliasingMode::Taa);

    let captured = SceneScriptHost::quality_preset_from_pipeline(&pipeline, &preset);
    assert_eq!(captured.anti_aliasing, QualityAntiAliasing::Taa);
}
