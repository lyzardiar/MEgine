use super::*;
use crate::{RenderPlugin, SpriteRenderer};
use me_app::{App, AppTypeRegistry};
use me_base::FieldKind;

#[test]
fn lighting_2d_masks_isolate_edited_names_from_renderer_fallback() {
    assert_eq!(SortingLayerMask2D::All.bits(), 0x1f);
    assert_eq!(SortingLayerMask2D::Layers(Vec::new()).bits(), 0);
    for (index, (name, rank)) in SORTING_LAYERS_2D.iter().enumerate() {
        assert_eq!(sorting_layer_rank(name), *rank);
        assert_eq!(sorting_layer_bit(name), 1 << index);
    }
    let mask = SortingLayerMask2D::Layers(["Gameplay", "Gmaeplay", "Background", "Gmaeplay", "Gameplay"].map(str::to_owned).into());
    assert_eq!(mask.unknown_layers(), ["Gmaeplay"]);
    assert_eq!(mask.bits(), 0b00101);
    assert_eq!(mask.canonicalized(), SortingLayerMask2D::Layers(["Background", "Gameplay", "Gmaeplay"].map(str::to_owned).into()));
    assert_eq!(SortingLayerMask2D::Layers(vec!["Gmaeplay".into()]).bits(), 0);
    assert_eq!(sorting_layer_bit("Gmaeplay"), sorting_layer_bit("Default"));
    assert_eq!(sorting_layer_rank("Gmaeplay"), 0);
}

#[test]
fn lighting_2d_validity_separates_zero_radiance_from_inactive() {
    let mut light = Light2D { intensity: 0.0, target_sorting_layers: SortingLayerMask2D::Layers(Vec::new()), ..Default::default() };
    assert!(light.is_active(true));
    assert!(!light.is_active(false));
    light.enabled = false;
    assert!(!light.is_active(true));
    light.enabled = true;
    light.inner_radius = 8.0;
    assert_eq!(light.validate(), Err(Light2DIssue::Radii));
    assert!(!light.is_active(true));
    light.kind = Light2DKind::Global;
    assert!(light.is_active(true));
    assert_eq!(light.inner_radius, 8.0);
    light.kind = Light2DKind::Point;
    assert_eq!(light.validate(), Err(Light2DIssue::Radii));

    for (invalid, issue) in [
        (Light2D { color: [1.01, 1.0, 1.0], ..Default::default() }, Light2DIssue::Color),
        (Light2D { color: [f32::NAN, 1.0, 1.0], ..Default::default() }, Light2DIssue::Color),
        (Light2D { intensity: 64.1, ..Default::default() }, Light2DIssue::Intensity),
        (Light2D { outer_radius: f32::INFINITY, ..Default::default() }, Light2DIssue::Radii),
        (Light2D { falloff_exponent: 0.09, ..Default::default() }, Light2DIssue::FalloffExponent),
        (Light2D { shadow_strength: -0.1, ..Default::default() }, Light2DIssue::ShadowStrength),
    ] {
        assert_eq!(invalid.validate(), Err(issue));
    }
    assert!(Light2D { inner_radius: 0.0, outer_radius: 0.0, ..Default::default() }.is_active(true));
    assert!(Light2D { inner_radius: 1024.0, outer_radius: 1024.0, intensity: 64.0, ..Default::default() }.is_active(true));
}

#[test]
fn lighting_2d_point_height_validates_and_global_repair_retains_it() {
    let mut light = Light2D::default();
    assert_eq!(light.height, 1.0);
    for height in [0.05, 1.0, 256.0] {
        light.height = height;
        assert!(light.is_active(true));
        light.repair_point_height();
        assert_eq!(light.height, height);
    }
    for height in [0.049, 256.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        light.height = height;
        assert_eq!(light.validate(), Err(Light2DIssue::Height));
        assert!(!light.is_active(true));
        light.kind = Light2DKind::Global;
        assert!(light.is_active(true));
        light.repair_point_height();
        assert_eq!(light.height.to_bits(), height.to_bits());
        light.kind = Light2DKind::Point;
        assert_eq!(light.validate(), Err(Light2DIssue::Height));
        light.repair_point_height();
        assert_eq!(light.height, 1.0);
    }
}

#[test]
fn lighting_2d_caster_validates_author_fields_and_missing_geometry() {
    let validate = |shape| ShadowCaster2D { shape, ..Default::default() }.validate_source(false, false);
    assert!(validate(ShadowShape2D::default()).is_ok());
    assert_eq!(validate(ShadowShape2D::Rect { size: [1e-4, 2.0], offset: [0.0; 2] }), Err(ShadowCaster2DIssue::Rect));
    assert_eq!(validate(ShadowShape2D::Rect { size: [1.0; 2], offset: [f32::NAN, 0.0] }), Err(ShadowCaster2DIssue::Rect));
    assert_eq!(validate(ShadowShape2D::SpriteBounds), Err(ShadowCaster2DIssue::MissingSpriteBounds));
    assert_eq!(validate(ShadowShape2D::TilemapSolidCells), Err(ShadowCaster2DIssue::MissingTilemap));
    assert_eq!(validate(ShadowShape2D::Polygon { vertices: vec![[0.0; 2]; 65] }), Err(ShadowCaster2DIssue::PolygonVertexCount));
    assert_eq!(validate(ShadowShape2D::Polygon { vertices: vec![[f32::INFINITY, 0.0]; 3] }), Err(ShadowCaster2DIssue::PolygonVertex));
    assert!(validate(ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] }).is_ok());
}

#[test]
fn lighting_2d_render_plugin_registers_authored_reflection() {
    let mut app = App::new();
    app.add_plugin(RenderPlugin);
    let registry = &app.world.resource::<AppTypeRegistry>().0;
    let light = registry.get_by_rust_type::<Light2D>().unwrap();
    assert!(!light.is_pod);
    assert_eq!(light.fields.len(), 17);
    assert_eq!(light.fields.iter().find(|field| field.name == "intensity").unwrap().constraints.range, Some((0.0, 64.0)));
    assert_eq!(light.fields.iter().find(|field| field.name == "height").unwrap().constraints.range, Some((0.05, 256.0)));
    assert_eq!(light.fields.iter().find(|field| field.name == "shadow_softness").unwrap().constraints.range, Some((0.0, 2.0)));
    assert_eq!(light.fields.iter().find(|field| field.name == "outer_angle_deg").unwrap().constraints.range, Some((1.0, 360.0)));
    assert_eq!(registry.get_by_rust_type::<ShadowCaster2D>().unwrap().fields.len(), 4);
    let sprite = registry.get_by_rust_type::<SpriteRenderer>().unwrap();
    assert!(sprite.fields.iter().any(|field| field.name == "light_mode" && matches!(field.kind, FieldKind::Struct(uuid) if registry.get_by_uuid(uuid).unwrap().name == "me.render.LightMode2D")));
    assert_eq!(sprite.fields.iter().find(|field| field.name == "normal_scale").unwrap().constraints.range, Some((0.0, 2.0)));
}

#[test]
fn lighting_2d_validates_spot_freeform_softness_and_global_normal() {
    let spot = Light2D { kind: Light2DKind::Spot, inner_angle_deg: 20.0, outer_angle_deg: 60.0, shadow_softness: 0.4, ..Default::default() };
    assert!(spot.validate().is_ok());
    assert_eq!(Light2D { inner_angle_deg: 70.0, ..spot.clone() }.validate(), Err(Light2DIssue::SpotAngles));
    assert_eq!(Light2D { outer_angle_deg: 0.5, inner_angle_deg: 0.0, ..spot.clone() }.validate(), Err(Light2DIssue::SpotAngles));
    assert_eq!(Light2D { shadow_softness: 2.5, ..spot.clone() }.validate(), Err(Light2DIssue::ShadowSoftness));

    let freeform = Light2D {
        kind: Light2DKind::Freeform,
        shape_vertices: Light2D::default_freeform_vertices(),
        falloff_distance: 1.5,
        shadow_softness: 0.25,
        ..Default::default()
    };
    assert!(freeform.validate().is_ok());
    assert_eq!(Light2D { shape_vertices: vec![], ..freeform.clone() }.validate(), Err(Light2DIssue::ShapeVertices));
    assert_eq!(Light2D { falloff_distance: 600.0, ..freeform.clone() }.validate(), Err(Light2DIssue::FalloffDistance));
    assert_eq!(Light2D { shadow_softness: -0.1, ..freeform }.validate(), Err(Light2DIssue::ShadowSoftness));

    let ambient = Light2D { kind: Light2DKind::Global, ..Default::default() };
    assert!(ambient.validate().is_ok());
    assert_eq!(ambient.directional_global_normal(), None);
    let sun = Light2D { kind: Light2DKind::Global, global_normal_dir: [1.0, 0.0, 0.0], ..Default::default() };
    assert!(sun.validate().is_ok());
    assert_eq!(sun.directional_global_normal(), Some([1.0, 0.0, 0.0]));
    assert_eq!(Light2D { kind: Light2DKind::Global, global_normal_dir: [0.0; 3], ..Default::default() }.validate(), Err(Light2DIssue::GlobalNormalDir));
}
