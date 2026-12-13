use super::*;
use me_scene::{CanvasRendererSettings, UiImageLinearGradient};

fn set_cull(probe: &mut Probe, entity: Entity, cull_transparent_mesh: bool) {
    probe.world.entity_mut(entity).insert(CanvasRendererSettings { cull_transparent_mesh, ..Default::default() });
}

#[test]
fn cull_transparent_mesh_preserves_children_hits_and_missing_sprite_diagnostics() {
    let mut probe = Probe::new();
    let parent = probe.world.spawn((ParentEntity(probe.root), rect(8.0, 8.0, 40.0, 32.0),
        UiImage { color: [1.0, 0.0, 0.0, 0.0], ..Default::default() })).id();
    let child = probe.world.spawn((ParentEntity(parent), rect(16.0, 0.0, 8.0, 8.0),
        UiImage { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() })).id();

    let culled = probe.stream(None);
    assert_eq!(culled.len(), 1);
    assert_eq!(probe.runtime.frame().hit_test_detail([10.0, 10.0]).unwrap().entity, parent);
    assert_eq!(probe.runtime.frame().hit_test_detail([25.0, 10.0]).unwrap().entity, child);
    set_cull(&mut probe, parent, false);
    let submitted = probe.stream(None);
    assert_eq!(submitted.len(), 2);
    assert_eq!(probe.runtime.frame().hit_test_detail([10.0, 10.0]).unwrap().entity, parent);
    let pixels = probe.render(&submitted).0;
    assert_eq!(pixels, probe.render(&culled).0);
    assert_eq!(pixel(&pixels, 10, 10), CLEAR);
    assert_eq!(pixel(&pixels, 25, 10), GREEN);

    set_cull(&mut probe, parent, true);
    probe.world.get_mut::<UiImage>(parent).unwrap().sprite_path = "missing".into();
    let missing = probe.stream(None);
    assert_eq!(missing.len(), 2);
    assert_ne!(pixel(&probe.render(&missing).0, 10, 10), CLEAR);

    set_cull(&mut probe, parent, false);
    probe.world.entity_mut(parent).insert(CanvasGroup { alpha: 0.0, ..Default::default() });
    assert!(probe.stream(None).is_empty());
}

#[test]
fn cull_transparent_mesh_uses_gradient_alpha_without_losing_partial_color() {
    let mut probe = Probe::new();
    let node = probe.world.spawn((ParentEntity(probe.root), rect(8.0, 8.0, 20.0, 20.0),
        UiImage { linear_gradient: Some(UiImageLinearGradient {
            start_color: [1.0, 0.0, 0.0, 0.0], end_color: [0.0, 1.0, 0.0, 0.0], ..Default::default()
        }), ..Default::default() })).id();
    assert!(probe.stream(None).is_empty());
    set_cull(&mut probe, node, false);
    assert_eq!(probe.stream(None).len(), 1);

    set_cull(&mut probe, node, true);
    probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient.as_mut().unwrap().end_color[3] = 1.0;
    let ramp = probe.stream(None);
    assert_eq!(ramp.len(), 1);
    let pixels = probe.render(&ramp).0;
    assert!(pixel(&pixels, 9, 10)[3] > 0);
    assert!(pixel(&pixels, 9, 10)[3] < pixel(&pixels, 25, 10)[3]);
}

#[test]
fn cull_transparent_mesh_keeps_visible_rich_glyphs_text_lines_and_outline_coverage() {
    let mut probe = Probe::new();
    let node = probe.world.spawn((ParentEntity(probe.root), rect(28.0, 24.0, 160.0, 50.0),
        UiText { text: "A<color=#FF000000>B</color>C".into(), rich_text: true, underline: true, font_size: 20.0,
            ..Default::default() }, outline())).id();
    set_cull(&mut probe, node, false);
    let submitted = probe.stream(None);
    set_cull(&mut probe, node, true);
    let culled = probe.stream(None);

    let glyphs = |stream: &[OrderedPrimitive]| stream.iter().filter(|p| {
        matches!(p, OrderedPrimitive::Quad(_) | OrderedPrimitive::Projected(_)) && p.uses_glyph_atlas()
    }).count();
    assert_eq!(glyphs(&submitted), 3);
    assert_eq!(glyphs(&culled), 2);
    assert_eq!(submitted.len(), culled.len() + 1);
    assert!(culled.iter().any(|p| matches!(p, OrderedPrimitive::Quad(_) | OrderedPrimitive::Projected(_)) && !p.uses_glyph_atlas()));
    let (before, before_effects) = probe.render(&submitted);
    let (after, after_effects) = probe.render(&culled);
    assert_eq!(before_effects.coverage_hosts, 1);
    assert_eq!(before_effects.color_layers, 1);
    assert_eq!(after_effects, before_effects);
    assert_eq!(after, before);
}
