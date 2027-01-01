//! Round-trip and runtime tests for v108 scene schema additions.

use crate::format::{SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin, encode_scene_bin, restore_scene_snapshot};
use crate::{
    PendingReflectionProbeRenders, SceneOp, TransactionBatch, TransactionLog, UiShadow, UiText,
    UiTextRenderMode,
};
use me_ecs::{LocalTransform, World, WorldTransform};
use me_render::{
    DECAL_CHANNEL_ALBEDO, DECAL_CHANNEL_METALLIC, DECAL_CHANNEL_NORMAL, DecalBlendMode,
    DecalProjector, Light2D, Light2DKind, ReflectionProbe3D, ReflectionProbeMode,
    ReflectionProbeRefreshMode, ReflectionProbeTimeSlicing,
};

fn sample_probe() -> ReflectionProbe3D {
    ReflectionProbe3D {
        enabled: true,
        mode: ReflectionProbeMode::Realtime,
        refresh_mode: ReflectionProbeRefreshMode::ViaScripting,
        time_slicing: ReflectionProbeTimeSlicing::IndividualFaces,
        resolution: 128,
        radius: 16.0,
        box_projection: true,
        box_size: [14.0, 8.0, 12.0],
        blend_distance: 1.5,
        importance: 3,
        near_clip: 0.25,
        far_clip: 120.0,
        slot: 1,
    }
}

fn sample_decal() -> DecalProjector {
    DecalProjector {
        enabled: true,
        size: [3.0, 2.0, 1.5],
        albedo_tex: 0,
        albedo_path: "assets/decals/paint.png".into(),
        normal_tex: 0,
        normal_path: "assets/decals/paint_n.png".into(),
        orm_tex: 0,
        orm_path: "assets/decals/paint_orm.png".into(),
        base_color: [0.9, 0.8, 0.7, 1.0],
        opacity: 0.8,
        fade_angle: 0.2,
        normal_strength: 1.35,
        roughness: 0.55,
        metallic: 0.25,
        channel_mask: DECAL_CHANNEL_ALBEDO | DECAL_CHANNEL_NORMAL | DECAL_CHANNEL_METALLIC,
        blend_mode: DecalBlendMode::Additive,
        sort_order: 4,
    }
}

#[test]
fn v108_binary_and_ron_round_trip_new_components() {
    let mut world = World::new();
    let probe = sample_probe();
    let decal = sample_decal();
    let spot = Light2D {
        kind: Light2DKind::Spot,
        inner_angle_deg: 25.0,
        outer_angle_deg: 75.0,
        shadow_softness: 0.45,
        height: 2.5,
        ..Default::default()
    };
    let freeform = Light2D {
        kind: Light2DKind::Freeform,
        shape_vertices: vec![[-2.0, -1.0], [2.0, -1.0], [1.5, 2.0], [-1.5, 1.5]],
        falloff_distance: 1.75,
        shadow_softness: 0.3,
        ..Default::default()
    };
    let text = UiText {
        text: "Crisp SDF".into(),
        render_mode: UiTextRenderMode::Sdf,
        sdf_dilation: 0.12,
        sdf_softness: 0.08,
        ..Default::default()
    };
    let shadow = UiShadow { enabled: true, color: [0.1, 0.2, 0.3, 0.7], offset: [3.0, 4.0], softness: 6.5 };

    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, probe, DecalProjector { albedo_tex: 9, normal_tex: 8, orm_tex: 7, ..decal.clone() }));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, spot.clone()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, freeform.clone()));
    world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, text.clone(), shadow));

    let doc = capture_scene_document(&mut world, "v108-roundtrip");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(doc.entities[0].reflection_probe, Some(probe));
    assert_eq!(doc.entities[0].decal_projector.as_ref(), Some(&decal));

    let bin = encode_scene_bin(&doc).expect("encode v108 bin");
    let decoded_bin = decode_scene_bin(&bin).expect("decode v108 bin");
    assert_eq!(decoded_bin.entities[0].reflection_probe, Some(probe));
    assert_eq!(decoded_bin.entities[0].decal_projector.as_ref(), Some(&decal));
    assert_eq!(decoded_bin.entities[1].light_2d.as_ref(), Some(&spot));
    assert_eq!(decoded_bin.entities[2].light_2d.as_ref(), Some(&freeform));
    assert_eq!(decoded_bin.entities[3].ui_text.as_ref(), Some(&text));
    assert_eq!(decoded_bin.entities[3].ui_shadow, Some(shadow));

    #[cfg(feature = "ron-format")]
    {
        let ron_text = ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("encode ron");
        let decoded_ron = crate::format::decode_scene_ron(&ron_text).expect("decode ron");
        assert_eq!(decoded_ron.entities[0].reflection_probe, Some(probe));
        assert_eq!(decoded_ron.entities[0].decal_projector.as_ref(), Some(&decal));
        assert_eq!(decoded_ron.entities[1].light_2d.as_ref(), Some(&spot));
        assert_eq!(decoded_ron.entities[2].light_2d.as_ref(), Some(&freeform));
        assert_eq!(decoded_ron.entities[3].ui_text.as_ref(), Some(&text));
        assert_eq!(decoded_ron.entities[3].ui_shadow, Some(shadow));
    }

    let mut restored = World::new();
    restore_scene_snapshot(&mut restored, &decoded_bin);
    assert_eq!(restored.query::<&ReflectionProbe3D>().iter(&restored).next().copied(), Some(probe));
}

#[test]
fn decal_mesh_texture_refresh_updates_all_three_channels() {
    let mut world = World::new();
    let entity = world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        DecalProjector {
            albedo_path: "assets/a.png".into(),
            normal_path: "assets/n.png".into(),
            orm_path: "assets/o.png".into(),
            albedo_tex: 11,
            normal_tex: 12,
            orm_tex: 13,
            ..Default::default()
        },
    )).id();
    assert!(crate::mesh_textures::runtime::has_references(&world));
    let mut extracted = me_render::ExtractedScene::default();
    extracted.decals.push(me_render::ExtractedDecal {
        entity,
        model: me_base::Mat4::IDENTITY,
        inv_model: me_base::Mat4::IDENTITY,
        proj_axis: me_base::Vec3::Z,
        base_color: [1.0; 4],
        albedo_tex: 0,
        normal_tex: 0,
        orm_tex: 0,
        opacity: 1.0,
        fade_angle: 0.15,
        normal_strength: 1.0,
        roughness: 0.85,
        metallic: 0.0,
        channel_mask: DECAL_CHANNEL_ALBEDO,
        blend_mode: DecalBlendMode::Alpha,
        sort_order: 0,
    });
    world.insert_resource(extracted);
    crate::mesh_textures::runtime::refresh_extracted_mesh_textures(&mut world);
    let decal = &world.resource::<me_render::ExtractedScene>().decals[0];
    assert_eq!((decal.albedo_tex, decal.normal_tex, decal.orm_tex), (11, 12, 13));
}

#[test]
fn reflection_probe_transaction_and_pending_queue() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let probe = sample_probe();
    log.apply(&mut world, TransactionBatch {
        label: "Set Probe".into(),
        ops: vec![SceneOp::SetReflectionProbe { entity_bits: entity.to_bits(), probe: Some(Box::new(probe)) }],
    }).expect("apply probe");
    assert_eq!(world.get::<ReflectionProbe3D>(entity), Some(&probe));
    log.undo(&mut world).expect("undo");
    assert!(world.get::<ReflectionProbe3D>(entity).is_none());
    log.redo(&mut world).expect("redo");
    assert_eq!(world.get::<ReflectionProbe3D>(entity), Some(&probe));

    let mut pending = PendingReflectionProbeRenders::default();
    pending.0.push(entity);
    assert_eq!(pending.take(), vec![entity]);
    assert!(pending.0.is_empty());
}
