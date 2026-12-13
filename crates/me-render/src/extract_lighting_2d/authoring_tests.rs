use super::*;

#[test]
fn point_extraction_preserves_height_falloff_and_shadow_toggle() {
    let mut light = Light2D::default();
    light.height = 2.5;
    light.inner_radius = 1.0;
    light.outer_radius = 4.0;
    light.falloff_exponent = 3.5;
    light.shadow_strength = 0.6;
    light.shadows_enabled = true;
    let world = Mat4::from_scale_rotation_translation(me_base::Vec3::new(2.0, 3.0, 1.0), me_base::Quat::IDENTITY, me_base::Vec3::new(7.0, 8.0, 0.0));
    let point = extract_point(&light, world).unwrap().unwrap();
    assert_eq!(point.position, Vec2::new(7.0, 8.0));
    assert_eq!((point.inner_radius, point.outer_radius), (3.0, 12.0));
    assert_eq!((point.height, point.falloff_exponent, point.shadow_strength), (2.5, 3.5, 0.6));
    light.shadows_enabled = false;
    assert_eq!(extract_point(&light, world).unwrap().unwrap().shadow_strength, 0.0);
    assert_eq!(light.shadow_strength, 0.6);
}

#[test]
fn sprite_bounds_caster_requires_sprite_and_recovers_when_restored() {
    let caster = ShadowCaster2D { shape: ShadowShape2D::SpriteBounds, ..Default::default() };
    assert!(matches!(extract_caster(&caster, Mat4::IDENTITY, false, None, None), Err(LightingIssue::Caster(ShadowCaster2DIssue::MissingSpriteBounds))));
    assert!(matches!(extract_caster(&caster, Mat4::IDENTITY, true, None, None), Ok(CasterShape::SpriteBounds)));
}
