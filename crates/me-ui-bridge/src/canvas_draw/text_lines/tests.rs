use super::*;
use crate::{CanvasPointerSample, CanvasViewport, PointerAction};
use me_ecs::ParentEntity;
use me_platform::MouseButton::Left;
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiCanvas, UiTextAlignH, UiTextAlignV, UiTextLinks, UiTextOverflow};

fn viewport() -> CanvasViewport { CanvasViewport::from_target(1280, 720, 1.0) }

fn setup(source: &str, size: [f32; 2], rich_text: bool) -> (World, CanvasRuntime, Entity) {
    let mut world = World::new();
    let canvas = world.spawn((UiCanvas::default(), CanvasScaler {
        scale_mode: CanvasScaleMode::ScaleWithScreenSize, reference_resolution: [1280.0, 720.0],
        match_width_or_height: 0.5, ..Default::default()
    })).id();
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    let entity = world.spawn((ParentEntity(canvas), RectTransform {
        anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], anchored_position: [40.0, -40.0],
        pivot: [0.0, 1.0], size_delta: size, ..Default::default()
    }, UiText {
        text: source.into(), rich_text, underline: true, strikethrough: true, font_size: 20.0,
        line_height_scale: 1.5, h_align: UiTextAlignH::Left, v_align: UiTextAlignV::Top, ..Default::default()
    })).id();
    (world, runtime, entity)
}

fn lines(world: &mut World, runtime: &mut CanvasRuntime, entity: Entity) -> Vec<(UiRect, [f32; 4])> {
    runtime.layout_frame(world, viewport());
    let frame = runtime.frame();
    let mut out = Vec::new();
    for command in runtime.draw_commands(world, |_, _, _| None).iter().filter(|cmd| cmd.entity == entity) {
        frame.with_layout_text(|engine| frame.emit_text_lines(world, engine, command, |rect, color| out.push((rect, color))));
    }
    out
}

#[test]
fn text_lines_follow_alignment_wrapping_and_blank_rows() {
    let (mut world, mut runtime, entity) = setup("AB\n\nX", [96.0, 240.0], false);
    world.get_mut::<UiText>(entity).unwrap().h_align = UiTextAlignH::Right;
    let rules = lines(&mut world, &mut runtime, entity);
    assert_eq!(rules.len(), 4);
    assert!(rules[2].0.y - rules[0].0.y > 50.0);
    for pair in rules.chunks_exact(2) {
        let (under, strike) = (pair[0].0, pair[1].0);
        assert!(under.y > strike.y && under.width > 0.0);
        assert_eq!((under.x, under.width), (strike.x, strike.width));
        assert!((under.x + under.width - 136.0).abs() < 1.0);
    }
    {
        let mut text = world.get_mut::<UiText>(entity).unwrap();
        text.text = "long long long long long".into();
        text.wrap = true;
        text.underline = false;
    }
    let wrapped = lines(&mut world, &mut runtime, entity);
    assert!(wrapped.len() > 1 && wrapped.windows(2).all(|pair| pair[0].0.y < pair[1].0.y));
    world.get_mut::<UiText>(entity).unwrap().text.clear();
    assert!(lines(&mut world, &mut runtime, entity).is_empty());
}

#[test]
fn text_lines_follow_nested_sizes_colors_and_alpha() {
    let source = "A<color=#FF0000><size=48>B</size></color>C";
    let (mut world, mut runtime, entity) = setup(source, [240.0, 100.0], true);
    world.get_mut::<UiText>(entity).unwrap().color = [0.0, 1.0, 0.0, 0.5];
    let rules = lines(&mut world, &mut runtime, entity);
    assert_eq!(rules.len(), 6);
    assert_eq!(rules[0].1, [0.0, 1.0, 0.0, 0.5]);
    assert_eq!(rules[4].1, rules[0].1);
    assert_eq!(rules[2].1, [1.0, 0.0, 0.0, 0.5]);
    assert_eq!(rules[2].1, rules[3].1);
    assert_eq!(rules[2].0.height, 3.0);
    assert!(rules[2].0.height > rules[0].0.height);
    assert!(rules[3].0.y < rules[1].0.y);
}

#[test]
fn rich_decoration_uses_nested_colors_and_visible_ranges() {
    let source = "P<u><s><color=#F00>AB</color></s></u>X\n<s><color=#00F>CD</color></s>";
    let (mut world, mut runtime, entity) = setup(source, [240.0, 100.0], true);
    {
        let mut text = world.get_mut::<UiText>(entity).unwrap();
        text.underline = false;
        text.strikethrough = false;
        text.color[3] = 0.5;
    }
    let rules = lines(&mut world, &mut runtime, entity);
    assert_eq!(rules.len(), 3);
    let [(under, under_color), (strike, strike_color), (next, next_color)] = rules.as_slice() else { unreachable!() };
    assert_eq!(*under_color, [1.0, 0.0, 0.0, 0.5]);
    assert_eq!(*strike_color, *under_color);
    assert_eq!(*next_color, [0.0, 0.0, 1.0, 0.5]);
    assert_eq!((under.x, under.width), (strike.x, strike.width));
    assert!(under.x > 40.0 && strike.y < under.y && under.y < next.y);
    assert!((next.x - 40.0).abs() < 1.0);
    world.get_mut::<UiText>(entity).unwrap().rich_text = false;
    assert!(lines(&mut world, &mut runtime, entity).is_empty());
}

#[test]
fn rich_decoration_wraps_clips_and_leaves_ellipsis_unstyled() {
    let (mut world, mut runtime, entity) = setup("<u>WW WW WW WW WW WW</u>", [72.0, 65.0], true);
    {
        let mut text = world.get_mut::<UiText>(entity).unwrap();
        text.underline = false;
        text.strikethrough = false;
        text.wrap = true;
    }
    world.entity_mut(entity).insert(UiTextOverflow::Clip);
    let clipped = lines(&mut world, &mut runtime, entity);
    assert_eq!(clipped.len(), 2);
    assert!(clipped[0].0.y < clipped[1].0.y && clipped.iter().all(|(rect, _)| rect.x + rect.width <= 112.01));
    world.entity_mut(entity).insert(UiTextOverflow::Ellipsis);
    let decorated = lines(&mut world, &mut runtime, entity);
    let frame = runtime.frame();
    let marker = frame.text_overflow(entity).unwrap().lines().iter().find_map(|line| line.marker).unwrap();
    assert_eq!(decorated.len(), 2);
    let last = decorated.last().unwrap().0;
    assert!(last.x + last.width <= marker.x + 40.01);
}

#[test]
fn text_lines_keep_auto_sized_link_geometry_and_sprite_gap() {
    let source = "<link=go><b><i><cspace=2px>AB</cspace></i></b></link><sprite=coin>";
    let (mut world, mut runtime, entity) = setup(source, [160.0, 36.0], true);
    {
        let mut text = world.get_mut::<UiText>(entity).unwrap();
        text.auto_size = me_scene::UiTextAutoSize { enabled: true, min: 6.0, max: 60.0 };
        text.inline_sprites_enabled = true;
        text.inline_sprite_bindings.push(me_scene::InlineSpriteBinding { key: "coin".into(), ..Default::default() });
    }
    world.entity_mut(entity).insert((UiTextOverflow::Ellipsis, UiTextLinks { underline_thickness: 3.0, ..Default::default() }));
    let rules = lines(&mut world, &mut runtime, entity);
    let frame = runtime.frame();
    let size = frame.auto_sized_font_size(entity).unwrap();
    assert!(size > 6.0 && size <= 24.0);
    let sprite = frame.inline_sprite_probes(&world, entity).next().unwrap().placement.rect;
    let hit = frame.text_link_segments(entity)[0].rect;
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].0.height, 3.0);
    for (rect, color) in rules {
        assert_eq!(color, UiTextLinks::default().normal_color);
        assert!((rect.x - hit.x).abs() < 1.0 && (rect.width - hit.width).abs() < 1.0);
        assert!(rect.x + rect.width <= sprite.x + 0.51);
    }
    let position = Some([hit.x + hit.width * 0.5, hit.y + hit.height * 0.5]);
    let mut route = |action| runtime.route_pointer(&mut world, CanvasPointerSample { pointer_id: 0, action, position, time: 1 });
    route(PointerAction::Press(Left));
    assert_eq!(route(PointerAction::Release(Left)).link_click.unwrap().link_id, "go");
    assert_eq!(world.get::<UiText>(entity).unwrap().text, source);
}

#[test]
fn text_lines_clip_or_decorate_the_visible_ellipsis_once() {
    let (mut world, mut runtime, entity) = setup("<link=go>WWWWWWWWWWWW</link>", [88.0, 35.0], true);
    world.get_mut::<UiText>(entity).unwrap().wrap = false;
    world.entity_mut(entity).insert((UiTextOverflow::Clip, UiTextLinks::default()));
    let clipped = lines(&mut world, &mut runtime, entity);
    assert_eq!(clipped.len(), 2);
    assert!(clipped.iter().all(|(rect, _)| rect.x >= 40.0 && rect.x + rect.width <= 128.01));
    world.entity_mut(entity).insert(UiTextOverflow::Ellipsis);
    let rules = lines(&mut world, &mut runtime, entity);
    let marker = runtime.frame().text_overflow(entity).unwrap().lines()[0].marker.unwrap();
    assert_eq!(rules.len(), 4);
    for (rect, color) in &rules[2..] {
        assert!((rect.x - (40.0 + marker.x)).abs() < 1.0 && (rect.width - marker.width).abs() < 1.0);
        assert_ne!(*color, UiTextLinks::default().normal_color);
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn rich_decoration_game_and_scene_streams_do_not_double_paint_underlined_links() {
    let (mut world, mut runtime, entity) = setup("<link=go>AB</link>", [200.0, 90.0], true);
    world.entity_mut(entity).insert(UiTextLinks::default());
    world.get_mut::<RectTransform>(entity).unwrap().rotation_degrees = 15.0;
    let gpu = GpuDevice::new_headless(Default::default()).unwrap();
    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let mut engine = TextEngine::new();
    for (source, underline, strike, link, expected) in [
        ("<link=go>AB</link>", true, true, true, 2), ("<link=go>AB</link>", false, false, true, 1),
        ("<link=go>AB</link>", true, false, false, 1), ("<link=go>AB</link>", false, false, false, 0),
        ("<link=go><u><s>AB</s></u></link>", false, false, true, 2), ("<u><link=go>AB</link></u>", false, false, false, 1),
        ("<u><link=go>AB</link></u>", true, false, true, 1),
    ] {
        {
            let mut text = world.get_mut::<UiText>(entity).unwrap();
            text.text = source.into();
            text.underline = underline;
            text.strikethrough = strike;
        }
        world.get_mut::<UiTextLinks>(entity).unwrap().underline = link;
        runtime.layout_frame(&mut world, viewport());
        let mut game = Vec::new();
        let mut scene = Vec::new();
        runtime.append_screen_primitives(&world, &gpu, &mut atlas, &mut engine, |_, _, _| None, &mut game, &mut Vec::new());
        runtime.append_scene_camera_primitives(&world, &gpu, &mut atlas, &mut engine, |_, _, _| None,
            |root| Some((root.projection.plane_to_clip, [0.0, 0.0, 1280.0, 720.0])), &mut scene);
        for stream in [game, scene] {
            assert!(stream.iter().any(OrderedPrimitive::uses_glyph_atlas));
            assert_eq!(stream.iter().filter(|p| !p.uses_glyph_atlas()).count(), expected);
        }
    }
}
