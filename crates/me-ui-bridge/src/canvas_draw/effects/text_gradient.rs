use super::*;
use me_scene::{CanvasRendererSettings, InlineSpriteBinding, RuntimeCanvasEntityBinding,
    UiImageGradientDirection, UiImageLinearGradient, UiInputField, UiTextAlignH, UiTextLinks, UiTextOverflow};

fn ramp() -> UiImageLinearGradient {
    UiImageLinearGradient { start_color: [1.0, 0.0, 0.0, 1.0], end_color: [0.0, 0.0, 1.0, 1.0], ..Default::default() }
}

fn srgb(value: f32) -> u8 {
    let encoded = if value <= 0.0031308 { 12.92 * value } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
    (encoded * 255.0).round() as u8
}

#[test]
fn canvas_text_gradient_pixels_span_glyphs_and_rules_in_local_space() {
    use UiImageGradientDirection::{Horizontal, Vertical};
    let mut probe = Probe::new();
    let label = probe.world.spawn((ParentEntity(probe.root), rect(36.0, 36.0, 128.0, 88.0),
        UiText { text: "HH HH".into(), font_size: 32.0, wrap: false, h_align: UiTextAlignH::Center,
            color: [1.0; 4], underline: true, strikethrough: true, ..Default::default() })).id();
    for (direction, reverse, rotated) in [
        (Horizontal, false, false), (Vertical, true, false), (Horizontal, true, true), (Vertical, false, true),
    ] {
        if rotated {
            probe.world.entity_mut(label).insert((RectTransform { rotation_degrees: 90.0,
                ..rect(155.0, 155.0, 128.0, 88.0) }, UiTextOverflow::Clip));
            let mut text = probe.world.get_mut::<UiText>(label).unwrap();
            text.text = "<color=#00FF0000>HH HH</color>".into();
            text.rich_text = true;
            text.override_color_tags = true;
        }
        probe.world.get_mut::<UiText>(label).unwrap().linear_gradient = Some(UiImageLinearGradient { direction, reverse, ..ramp() });
        let stream = probe.stream(None);
        let (glyphs, rules): (Vec<_>, Vec<_>) = stream.into_iter().partition(OrderedPrimitive::uses_glyph_atlas);
        assert_eq!(rules.len(), 2);
        // Check each rule separately so a missing decoration cannot be hidden by glyph coverage.
        for part in [glyphs.as_slice(), &rules[..1], &rules[1..]] {
            let pixels = probe.render(part).0;
            let mut opaque = 0;
            for y in 0..88 {
                for x in 0..128 {
                    let (u, v) = (x as f32 + 0.5, y as f32 + 0.5);
                    let [px, py] = probe.runtime.frame().project_local(label, [u, -v]).unwrap();
                    let [r, g, b, a] = pixel(&pixels, px.floor() as u32, py.floor() as u32);
                    if a < 255 { continue; }
                    opaque += 1;
                    let t = if direction == Horizontal { u / 128.0 } else { v / 88.0 };
                    let t = if reverse { 1.0 - t } else { t };
                    assert!(r.abs_diff(srgb(1.0 - t)) <= 2 && g == 0 && b.abs_diff(srgb(t)) <= 2,
                        "{direction:?} reverse={reverse} rotated={rotated} local=({u}, {v}) t={t} rgb={r},{g},{b}");
                }
            }
            assert!(opaque > 32, "missing text ink for {direction:?} rotated={rotated}");
        }
    }
}

#[test]
fn canvas_text_gradient_alpha_drives_shadow_and_transparent_culling() {
    let mut probe = Probe::new();
    let gradient = UiImageLinearGradient { start_color: [1.0, 1.0, 1.0, 0.0], end_color: [1.0; 4], ..Default::default() };
    let label = probe.world.spawn((ParentEntity(probe.root), rect(32.0, 24.0, 200.0, 32.0),
        UiText { text: "HH HH HH".into(), font_size: 24.0, wrap: false, color: [1.0; 4], ..Default::default() })).id();
    let baseline = probe.capture(None).0;
    probe.world.get_mut::<UiText>(label).unwrap().linear_gradient = Some(gradient);
    probe.world.entity_mut(label).insert((CanvasGroup { alpha: 0.5, ..Default::default() }, UiShadow { offset: [0.0, 32.0], ..shadow() }));
    let (painted, stats) = probe.capture(None);
    assert_eq!(stats.coverage_hosts, 1);
    let mut samples = 0;
    for y in 24..56 {
        for x in 32..232 {
            if pixel(&baseline, x, y)[3] != 255 { continue; }
            let expected = (((x - 32) as f32 + 0.5) * 0.5 * 255.0 / 200.0).round() as u8;
            assert!(pixel(&painted, x, y)[3].abs_diff(expected) <= 2);
            let [_, g, b, a] = pixel(&painted, x, y + 32);
            assert!(a.abs_diff(expected) <= 2 && g == 0 && b == 0, "shadow at {x},{y}: {a} expected {expected}");
            samples += 1;
        }
    }
    assert!(samples > 32);

    probe.world.entity_mut(label).remove::<UiShadow>();
    let mut text = probe.world.get_mut::<UiText>(label).unwrap();
    text.underline = true;
    text.strikethrough = true;
    text.linear_gradient.as_mut().unwrap().end_color[3] = 0.0;
    assert!(probe.stream(None).is_empty());
    probe.world.entity_mut(label).insert(CanvasRendererSettings { cull_transparent_mesh: false, ..Default::default() });
    let submitted = probe.stream(None);
    assert!(submitted.iter().any(OrderedPrimitive::uses_glyph_atlas));
    assert!(probe.render(&submitted).0.chunks_exact(4).all(|rgba| rgba[3] == 0));
}

#[test]
fn canvas_text_gradient_excludes_inline_sprite_fallback_images_and_editable_text() {
    let mut probe = Probe::new();
    let gradient = UiImageLinearGradient { start_color: [0.0; 4], end_color: [0.0; 4], ..Default::default() };
    let label = probe.world.spawn((ParentEntity(probe.root), rect(8.0, 8.0, 200.0, 48.0),
        UiText { text: "H<sprite=coin>H".into(), font_size: 24.0, inline_sprites_enabled: true,
            inline_sprite_bindings: vec![InlineSpriteBinding { key: "coin".into(), ..Default::default() }],
            linear_gradient: Some(gradient), ..Default::default() })).id();
    let stream = probe.stream(None);
    assert!(!stream.iter().any(OrderedPrimitive::uses_glyph_atlas));
    assert!(probe.render(&stream).0.chunks_exact(4).any(|rgba| rgba == WHITE));
    probe.world.entity_mut(label).insert(UiImage { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() });
    assert_eq!(pixel(&probe.capture(None).0, 205, 16), GREEN);

    let owner = probe.world.spawn((ParentEntity(probe.root), rect(12.0, 76.0, 200.0, 50.0),
        UiInputField { text: "HH".into(), ..Default::default() })).id();
    let body = probe.world.spawn((ParentEntity(owner), rect(2.0, 2.0, 190.0, 44.0), UiText::default())).id();
    probe.world.get_mut::<UiInputField>(owner).unwrap().text_entity = RuntimeCanvasEntityBinding::bind(body);
    let baseline = probe.capture(None).0;
    assert!(probe.runtime.frame().input_text_owners.contains_key(&body));
    assert!(probe.stream(None).iter().any(OrderedPrimitive::uses_glyph_atlas));
    probe.world.get_mut::<UiText>(body).unwrap().linear_gradient = Some(gradient);
    assert_eq!(probe.capture(None).0, baseline);
}

#[test]
fn canvas_text_override_color_tags_preserves_styles_links_and_opacity() {
    use crate::CanvasPrimitive;
    use me_ui::RichTextGlyph;

    let source = "<b><i><size=28><color=#FF000080>A</color></size></i></b><link=go><color=#FF000080>B</color></link>";
    let mut world = World::new();
    let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let settings = UiTextLinks { normal_color: [0.0, 1.0, 0.0, 0.5], ..Default::default() };
    let entity = world.spawn((ParentEntity(root), rect(8.0, 8.0, 240.0, 80.0), settings.clone(),
        CanvasGroup { alpha: 0.5, ..Default::default() }, UiText { text: source.into(), font_size: 20.0, rich_text: true,
            color: [0.0, 0.0, 1.0, 0.5], underline: true, strikethrough: true, ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    for mode in [UiTextOverflow::Legacy, UiTextOverflow::Clip, UiTextOverflow::Ellipsis] {
        world.entity_mut(entity).insert(mode);
        runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
        let frame = runtime.frame();
        let parsed = frame.parsed_rich_text(entity).unwrap();
        assert_eq!(parsed.text(), "AB");
        let style = parsed.styles()[0].style;
        assert!(style.bold && style.italic && style.size == Some(28.0));
        assert_eq!(style.color, Some([255, 0, 0, 128]));
        let link = frame.text_link_segments(entity)[0].rect;
        // Change only the paint flag. The cached layout and hit geometry stay live.
        for override_color_tags in [false, true] {
            world.get_mut::<UiText>(entity).unwrap().override_color_tags = override_color_tags;
            let draw = runtime.draw_commands(&world, |_, _, _| None).into_iter().find(|c| c.entity == entity).unwrap();
            let CanvasPrimitive::Text { rich: Some(rich), .. } = draw.primitive else { panic!("missing rich draw") };
            assert_eq!(draw.color, [0.0, 0.0, 1.0, 0.25]);
            let authored = [1.0, 0.0, 0.0, 32.0 / 255.0];
            let expected = if override_color_tags { [draw.color, [0.0, 1.0, 0.0, 0.125]] } else { [authored; 2] };
            for (index, color) in expected.into_iter().enumerate() {
                let glyph = RichTextGlyph { char_range: index..index + 1, color: style.color };
                assert_eq!(rich.glyph_color(&glyph, glyph.authored_color(draw.color), draw.color), color);
            }
            assert_eq!(rich.underline_color(0, draw.color[3]), expected[1]);
            let mut lines = Vec::new();
            frame.with_layout_text(|engine| frame.emit_text_lines(&world, engine, &draw, |_, color| lines.push(color)));
            assert_eq!(lines, [expected[0], expected[0], expected[1], expected[1]]);
            assert_eq!(frame.text_link_segments(entity)[0].rect, link);
        }
        for (hover, press, mut state) in [(Some(0), None, settings.hovered_color), (Some(0), Some(0), settings.pressed_color)] {
            let rich = frame.rich_paint(&world, entity, hover, press, true).unwrap();
            state[3] *= 0.25;
            assert_eq!(rich.underline_color(0, 0.25), state);
        }
        world.get_mut::<UiTextLinks>(entity).unwrap().interactable = false;
        let rich = frame.rich_paint(&world, entity, Some(0), Some(0), true).unwrap();
        let mut disabled = settings.disabled_color;
        disabled[3] *= 0.25;
        assert_eq!(rich.underline_color(0, 0.25), disabled);
        world.get_mut::<UiTextLinks>(entity).unwrap().interactable = true;
    }

    let mut text = world.get_mut::<UiText>(entity).unwrap();
    text.rich_text = false;
    text.text = "<color=#FF0000>A</color>".into();
    world.entity_mut(entity).remove::<UiTextOverflow>();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
    let draw = runtime.draw_commands(&world, |_, _, _| None).into_iter().find(|c| c.entity == entity).unwrap();
    assert!(matches!(draw.primitive, CanvasPrimitive::Text { rich: None, text: "<color=#FF0000>A</color>", .. }));
}

#[test]
fn canvas_text_gradient_link_underline_follows_override_and_link_tint() {
    let mut probe = Probe::new();
    let entity = probe.world.spawn((ParentEntity(probe.root), rect(16.0, 16.0, 160.0, 64.0),
        UiTextLinks { normal_color: [0.0, 0.0, 1.0, 1.0], underline_thickness: 3.0, ..Default::default() },
        UiText { text: "<link=go><color=#FF000000>HHHH</color></link>".into(), rich_text: true,
            font_size: 32.0, h_align: UiTextAlignH::Center, linear_gradient: Some(ramp()), ..Default::default() })).id();
    assert!(probe.stream(None).is_empty());
    probe.world.get_mut::<UiText>(entity).unwrap().override_color_tags = true;
    let stream = probe.stream(None);
    let (glyphs, rules): (Vec<_>, Vec<_>) = stream.into_iter().partition(OrderedPrimitive::uses_glyph_atlas);
    assert_eq!(rules.len(), 1);
    for part in [glyphs, rules] {
        let pixels = probe.render(&part).0;
        let mut samples = 0;
        for y in 16..80 {
            for x in 16..176 {
                let [r, g, b, a] = pixel(&pixels, x, y);
                if a < 255 { continue; }
                assert_eq!([r, g], [0, 0]);
                assert!(b.abs_diff(srgb(((x - 16) as f32 + 0.5) / 160.0)) <= 2);
                samples += 1;
            }
        }
        assert!(samples > 32);
    }
}
