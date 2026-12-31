use super::*;

fn assert_mscene103_upgrade(bytes: &[u8]) -> SceneAsset {
    assert!(bytes.starts_with(b"MSCEN103"));
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_bin_with_diagnostics(bytes, &mut diagnostics).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(diagnostics.source_schema_version, 103);
    assert!(diagnostics.upgraded_from_legacy());
    assert_eq!(scene.name, "Timeline archive");
    assert_eq!(scene.entities.len(), 2);
    let row = &scene.entities[0];
    let timeline = row.timeline_player.as_ref().unwrap();
    assert_eq!(timeline.duration, 2.0);
    assert!(timeline.looping);
    assert_eq!(timeline.curve_mode, me_anim::CurveInterpMode::Stepped);
    assert_eq!(timeline.translation_keys, [(0.25, [1.0, 2.0, 3.0])]);
    assert_eq!(timeline.rotation_keys, [(0.5, [0.0, 0.0, 1.0, 0.0])]);
    assert_eq!(timeline.scale_keys, [(0.75, [2.0, 3.0, 4.0])]);
    assert!(timeline.key_curves.is_empty());
    assert_eq!(row.ui_safe_area, Some(me_scene::UiSafeArea { apply_bottom: false, ..Default::default() }));
    assert_eq!(
        row.ui_tooltip.as_ref(),
        Some(&me_scene::UiTooltipTrigger { text: "Legacy tooltip".into(), delay_ms: Some(250), ..Default::default() })
    );
    assert_eq!(
        row.physics_combine_3d,
        Some(me_physics::PhysicsCombine3D {
            friction: me_physics::PhysicsCombineRule3D::Multiply,
            restitution: me_physics::PhysicsCombineRule3D::Max,
        })
    );
    assert_eq!(scene.entities[1].render_target_layers_3d, Some(me_render::RenderTargetLayers3D { mask: 0b101 }));

    let preview = read_binary_scene_preview(bytes, 2, || false).unwrap();
    assert_eq!(preview.iter().map(|row| row.stable_id).collect::<Vec<_>>(), [1, 2]);
    assert!(preview.iter().all(|row| row.unsupported_mesh_components));

    let current = encode_scene_bin(&scene).unwrap();
    assert!(current.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(me_scene::format::decode_scene_bin(&current).unwrap(), scene);
    scene
}

#[test]
fn mscene103_preserves_timeline_and_scene_components() {
    let timeline = SerializedTimelinePlayerV103 {
        duration: 2.0,
        looping: true,
        curve_mode: me_anim::CurveInterpMode::Stepped,
        translation_keys: vec![(0.25, [1.0, 2.0, 3.0])],
        rotation_keys: vec![(0.5, [0.0, 0.0, 1.0, 0.0])],
        scale_keys: vec![(0.75, [2.0, 3.0, 4.0])],
    };
    let safe_area = me_scene::UiSafeArea { apply_bottom: false, ..Default::default() };
    let tooltip = me_scene::UiTooltipTrigger { text: "Legacy tooltip".into(), delay_ms: Some(250), ..Default::default() };
    let physics_combine = me_physics::PhysicsCombine3D { friction: me_physics::PhysicsCombineRule3D::Multiply, restitution: me_physics::PhysicsCombineRule3D::Max };
    let render_layers = me_render::RenderTargetLayers3D { mask: 0b101 };
    let old = SceneV103 {
        schema_version: 103,
        name: "Timeline archive".into(),
        entities: vec![
            EntityV103 { stable_id: 1, active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
                timeline_player: Some(timeline), ui_safe_area: Some(safe_area), ui_tooltip: Some(tooltip),
                physics_combine_3d: Some(physics_combine), ..Default::default() },
            EntityV103 { stable_id: 2, active: true, rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
                render_target_layers_3d: Some(render_layers), ..Default::default() },
        ],
        ..Default::default()
    };
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
    let bytes = [b"MSCEN103".as_slice(), payload.as_slice()].concat();
    assert_mscene103_upgrade(&bytes);
}

#[test]
fn mscene103_original_upgrades_timeline_and_scene_components() {
    // Written by the frozen A-batch v103 scene writer (a01bf891 + preexisting.zip).
    let scene = assert_mscene103_upgrade(include_bytes!("fixtures/mscene103-original.bin"));
    assert_eq!(scene.entities[0].name, "Animated entity");
    assert_eq!(scene.entities[1].name, "Lighting receiver");
    assert_eq!(scene.entities[1].translation, [1.0, 0.0, 0.0]);
}

#[test]
fn mscene103_ron_defaults_timeline_key_curves() {
    let text = r#"(
        schema_version: 103,
        name: "Legacy timeline",
        entities: [(
            stable_id: 1,
            name: "Animated entity",
            tag: "",
            parent_id: None,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            timeline_player: Some((
                duration: 2.0,
                looping: true,
                curve_mode: Linear,
                translation_keys: [(0.5, (1.0, 2.0, 3.0))],
            )),
        )],
    )"#;
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_ron_with_diagnostics(text, &mut diagnostics).unwrap();
    assert_eq!(diagnostics.source_schema_version, 103);
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let timeline = scene.entities[0].timeline_player.as_ref().unwrap();
    assert_eq!(timeline.curve_mode, me_anim::CurveInterpMode::Linear);
    assert_eq!(timeline.translation_keys, [(0.5, [1.0, 2.0, 3.0])]);
    assert!(timeline.key_curves.is_empty());
}
