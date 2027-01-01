//! Legacy MSCENE33-MSCENE38 migration tests.

use super::*;

fn scene<T, P, L, C>(text: T, particle: Option<P>, links: L, collider: Option<C>) -> SceneV34<T, P, L, C> {
    scene_with_mask(text, particle, links, collider, None, ())
}

fn scene_with_mask<T, P, L, C, S, M>(text: T, particle: Option<P>, links: L, collider: Option<C>, sprite: Option<S>, mask: M) -> SceneV34<T, P, L, C, S, M> {
    SceneV34 {
        schema_version: 34, name: "Historical v34".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        entities: vec![EntityV34 {
            stable_id: 1, name: "Fixture".into(), tag: String::new(), active: true, layer: 0, is_static: false,
            parent_id: None, sibling_index: 0, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
            mesh: None, camera: None, dir_light: None, point_light: None, sprite, rect_transform: None,
            ui_canvas: None, canvas_scaler: None, ui_image: None, ui_text: Some(text), ui_shadow: None, ui_outline: None, ui_button: None,
            rigid_body_2d: None, collider_2d: collider, tilemap_collider_2d: None, animation_player_2d: None, layout_group: None, layout_element: None,
            grid_2d: None, tilemap: None, ui_rect_mask_2d: None, ui_scroll_rect: None, ui_input_field: None, ui_navigation: None,
            scripts: Vec::new(), scripts_next_slot_id: None, light_2d: None, shadow_caster_2d: None, particle_system_2d: particle,
            content_size_fitter: None, ui_slider: None, ui_toggle: None, ui_toggle_group: None, ui_dropdown: None, ui_canvas_group: None,
            fixed_joint_2d: None, hinge_joint_2d: None, skinned_mesh_3d: None, sprite_skin_2d: None, camera_follow_2d: None,
            rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, audio_source: None, audio_listener: None,
            snapshot_record_id: None, prefab_link: None, ui_mask: None, ui_text_links: links, sprite_mask_2d: mask,
        }],
    }
}

fn read(magic: &[u8; 8], payload: &[u8]) -> SceneAsset {
    let mut bytes = magic.to_vec();
    bytes.extend_from_slice(payload);
    super::super::super::binary::decode_scene_bin(&bytes).unwrap()
}

#[test]
fn canvas_text_links_and_particle_archives_preserve_both_v34_layouts() {
    let text = TextV33 { text: "old literal".into(), font: None, fallback_fonts: Vec::new(), font_size: 20.0, line_height_scale: 1.5,
        color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true, raycast_target: false };
    let particles = Some(ParticleV44 { trigger_only: true, ..Default::default() });
    let particle_scene = read(b"MSCENE34", &rkyv::to_bytes::<Error>(&scene(text, particles, (), None::<ColliderV6>)).unwrap());
    let row = &particle_scene.entities[0];
    assert_eq!(particle_scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(row.particle_system_2d.as_ref().unwrap().trigger_only);
    assert!(!row.ui_text.as_ref().unwrap().rich_text && row.ui_text_links.is_none());

    let text = UiText { text: "<link=old>old</link>".into(), rich_text: true, ..Default::default() };
    let links = crate::UiTextLinks { interactable: false, ..Default::default() };
    let link_scene = read(b"MSCENE34", &rkyv::to_bytes::<Error>(&scene(TextV36::from(text), None::<ParticleV23<ParticleCollisionV31>>, Some(links), None::<ColliderV6>)).unwrap());
    let row = &link_scene.entities[0];
    assert_eq!(link_scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(row.ui_text.as_ref().unwrap().rich_text);
    assert!(!row.ui_text_links.as_ref().unwrap().interactable);
    assert!(row.particle_system_2d.is_none());
}

#[test]
fn canvas_text_links_reads_mainline_v35_polygon_archive() {
    let text = TextV33 { text: "<link=legacy>旧版字面量</link>".into(), font: None, fallback_fonts: Vec::new(), font_size: 20.0, line_height_scale: 1.5,
        color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true, raycast_target: false };
    let collider = Collider2D { shape: me_physics::ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.5, 0.75], [0.0, 2.0]] },
        offset: [0.25, -0.5], friction: 0.75, is_sensor: true, collision_mask: 11, ..Default::default() };
    let particles = ParticleV44 { trigger_only: true, ..Default::default() };
    let mut mainline = scene(text, Some(particles.clone()), (), Some(ColliderV35::from(collider.clone())));
    mainline.schema_version = 35;
    let upgraded = read(b"MSCENE35", &rkyv::to_bytes::<Error>(&mainline).unwrap());
    let row = &upgraded.entities[0];
    assert_eq!(row.collider_2d.as_ref(), Some(&collider));
    assert_eq!(row.particle_system_2d.as_ref(), Some(&SerializedParticleSystem2D::from(particles)));
    assert!(!row.ui_text.as_ref().unwrap().rich_text && row.ui_text_links.is_none());
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(super::super::super::binary::decode_scene_bin(&encode_scene_bin(&upgraded).unwrap()).unwrap(), upgraded);
}

#[test]
fn sprite_mask_and_canvas_links_read_both_v36_archives() {
    use me_physics::ColliderShape2D;
    use me_vfx::{ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D};
    let mut particle = ParticleV44::default();
    particle.sub_emitters.on_collision = Some(ParticleSubEmitterSlot2D { target: ParticleSubEmitterTarget2D::Entity(20), count: 2 });
    let polygon = Collider2D { shape: ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]] },
        offset: [0.5, -0.25], ..Default::default() };
    let mut link_scene = scene(
        TextV36::from(UiText { text: "<link=old>链接</link>".into(), rich_text: true, ..Default::default() }),
        Some(particle.clone()),
        Some(UiTextLinks { interactable: false, ..Default::default() }),
        Some(ColliderV35::from(polygon.clone())),
    );
    let mut target = scene(TextV36::from(UiText::default()), Some(ParticleV44 { trigger_only: true, ..Default::default() }), None, None::<ColliderV35>);
    target.entities[0].stable_id = 20;
    link_scene.entities.append(&mut target.entities);
    link_scene.schema_version = 36;
    let legacy_links = read(b"MSCENE36", &rkyv::to_bytes::<Error>(&link_scene).unwrap());
    let row = &legacy_links.entities[0];
    assert!(row.ui_text.as_ref().unwrap().rich_text);
    assert!(!row.ui_text_links.as_ref().unwrap().interactable);
    assert_eq!(row.particle_system_2d.as_ref(), Some(&SerializedParticleSystem2D::from(particle)));
    assert_eq!(row.collider_2d.as_ref(), Some(&polygon));
    assert!(row.sprite_mask_2d.is_none() && row.camera_stack_2d.is_none());
    assert!(legacy_links.entities[1].particle_system_2d.as_ref().unwrap().trigger_only);

    let text = TextV33 { text: "<link=literal>原文</link>".into(), font: None, fallback_fonts: Vec::new(), font_size: 20.0, line_height_scale: 1.5,
        color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true, raycast_target: false };
    let sprite = SerializedSpriteRenderer { mask_interaction: me_render::SpriteMaskInteraction::VisibleOutside, ..Default::default() };
    let mask = SerializedSpriteMask2D { sprite_path: "assets/coverage.png".into(), sprite_slice_id: 7, flip_x: true, ..Default::default() };
    let mut mask_scene = scene_with_mask(text, None::<ParticleV44>, (), None::<ColliderV35>, Some(LegacySpriteRenderer::from(sprite.clone())), Some(mask.clone()));
    mask_scene.schema_version = 36;
    let mut merged = read(b"MSCENE36", &rkyv::to_bytes::<Error>(&mask_scene).unwrap());
    let row = &mut merged.entities[0];
    assert_eq!(row.sprite.as_ref(), Some(&sprite));
    assert_eq!(row.sprite_mask_2d.as_ref(), Some(&mask));
    assert!(!row.ui_text.as_ref().unwrap().rich_text && row.ui_text_links.is_none());
    row.ui_text.clone_from(&legacy_links.entities[0].ui_text);
    row.ui_text_links.clone_from(&legacy_links.entities[0].ui_text_links);
    let bytes = encode_scene_bin(&merged).unwrap();
    assert_eq!(&bytes[..8], super::super::super::binary::SCENE_BIN_MAGIC);
    assert_eq!(super::super::super::binary::decode_scene_bin(&bytes).unwrap(), merged);
}

#[test]
fn sprite_mask_reads_three_v37_layouts_and_mainline_v38() {
    let text = || TextV36::from(UiText { text: "<link=old>old</link>".into(), rich_text: true, ..Default::default() });
    let links = UiTextLinks { interactable: false, ..Default::default() };
    let stack = SerializedCameraStack2D { base_layer_mask: 7, overlays: vec![SerializedCameraStackOverlay2D {
        camera: me_render::SceneEntityBinding::Missing(71), layer_mask: 9,
    }], ..Default::default() };
    let mut cameras = scene_with_mask(text(), None::<ParticleV44>, Some(links.clone()), None::<ColliderV35>, None::<SpriteV25>, Some(stack.clone()));
    cameras.schema_version = 37;
    let camera_scene = read(b"MSCENE37", &rkyv::to_bytes::<Error>(&cameras).unwrap());
    assert_eq!(camera_scene.entities[0].camera_stack_2d.as_ref(), Some(&stack));
    assert!(camera_scene.entities[0].sprite_mask_2d.is_none());
    assert_eq!(camera_scene.entities[0].ui_text_links.as_ref(), Some(&links));
    assert!(!camera_scene.entities[0].ui_text.as_ref().unwrap().inline_sprites_enabled);

    let binding = crate::InlineSpriteBinding { key: "coin".into(), alt: "Coin".into(),
        sprite: crate::InlineSpriteRef { path: "assets/coin.png".into(), slice_id: 4, ..Default::default() }, ..Default::default() };
    let inline_text = || InlineTextV37 { text: "<link=old><sprite=coin></link>".into(), font: None, fallback_fonts: Vec::new(),
        font_size: 20.0, line_height_scale: 1.5, color: [1.0; 4], h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, wrap: true,
        raycast_target: false, rich_text: true, inline_sprites_enabled: true, inline_sprite_bindings: vec![binding.clone()] };
    let mut inline = scene(inline_text(), None::<ParticleV44>, Some(links.clone()), None::<ColliderV35>);
    inline.schema_version = 37;
    let inline_scene = read(b"MSCENE37", &rkyv::to_bytes::<Error>(&inline).unwrap());
    assert!(inline_scene.entities[0].camera_stack_2d.is_none());
    assert_eq!(inline_scene.entities[0].ui_text.as_ref().unwrap().inline_sprite_bindings, [binding.clone()]);
    let mut mainline = scene_with_mask(inline_text(), None::<ParticleV44>, Some(links.clone()), None::<ColliderV35>, None::<SpriteV25>, Some(stack.clone()));
    mainline.schema_version = 38;
    let current_mainline = read(b"MSCENE38", &rkyv::to_bytes::<Error>(&mainline).unwrap());
    assert_eq!(current_mainline.entities[0].camera_stack_2d.as_ref(), Some(&stack));
    assert_eq!(current_mainline.entities[0].ui_text.as_ref().unwrap().inline_sprite_bindings, [binding]);

    let sprite = SerializedSpriteRenderer { mask_interaction: me_render::SpriteMaskInteraction::VisibleInside, ..Default::default() };
    let mask = SerializedSpriteMask2D { sprite_slice_id: 23, sprite_path: "assets/coverage.png".into(), ..Default::default() };
    let mut masks = scene_with_mask(text(), None::<ParticleV44>, Some(mask.clone()), None::<ColliderV35>, Some(LegacySpriteRenderer::from(sprite.clone())), Some(links.clone()));
    masks.schema_version = 37;
    let mut combined = read(b"MSCENE37", &rkyv::to_bytes::<Error>(&masks).unwrap());
    let row = &mut combined.entities[0];
    assert_eq!(row.sprite.as_ref(), Some(&sprite));
    assert_eq!(row.sprite_mask_2d.as_ref(), Some(&mask));
    assert_eq!(row.ui_text_links.as_ref(), Some(&links));
    assert!(row.camera_stack_2d.is_none());
    row.camera_stack_2d = Some(stack);
    row.ui_text.clone_from(&current_mainline.entities[0].ui_text);
    let bytes = encode_scene_bin(&combined).unwrap();
    assert_eq!(&bytes[..8], super::super::super::binary::SCENE_BIN_MAGIC);
    assert_eq!(decode_scene_bin(&bytes).unwrap(), combined);
}
