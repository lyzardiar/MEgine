//! CPU-only production-bridge replay for LK-01 through LK-10.

use crate::{CanvasLinkCancelReason, CanvasLinkClick, CanvasPointerEvent, CanvasPointerSample, CanvasPrimitive, CanvasRuntime, CanvasViewport, PointerAction, canvas_replay_trace::CanvasTrace};
use me_ecs::{Entity, ParentEntity, World};
use me_platform::MouseButton::Left;
use me_scene::{CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, SceneName, ScrollRect, TextLinkClickBinding, UiButton, UiCanvas, UiText, UiTextAlignH, UiTextAlignV, UiTextLinks};
use me_ui::LinkHitSegment;
use std::path::Path;

struct Replay {
    world: World,
    runtime: CanvasRuntime,
    canvas: Entity,
    viewport: CanvasViewport,
    trace: Vec<String>,
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], anchored_position: [x, -y], pivot: [0.0, 1.0],
        size_delta: [width, height], ..Default::default() }
}

fn label(value: &str, rich_text: bool) -> UiText {
    UiText { text: value.into(), rich_text, wrap: true, font_size: 20.0, line_height_scale: 1.5, v_align: UiTextAlignV::Top, ..Default::default() }
}

impl Replay {
    fn new(width: u32, height: u32) -> Self {
        let mut world = World::new();
        let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ScaleWithScreenSize,
            reference_resolution: [1280.0, 720.0], match_width_or_height: 0.5, ..Default::default() })).id();
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        Self { world, runtime, canvas, viewport: CanvasViewport::from_target(width, height, 1.0), trace: Vec::new() }
    }

    fn text(&mut self, parent: Entity, name: &str, bounds: RectTransform, value: &str) -> Entity {
        self.world.spawn((ParentEntity(parent), SceneName(name.into()), bounds, label(value, true), UiTextLinks::default())).id()
    }

    fn layout(&mut self) {
        self.runtime.layout_frame(&mut self.world, self.viewport);
        self.collect_cancels();
    }

    fn collect_cancels(&mut self) {
        for event in self.runtime.take_pointer_cancels() {
            if let Some(cancel) = &event.link_cancel { self.trace.push(CanvasTrace::link_cancel_line(&self.world, cancel)); }
        }
    }

    fn route(&mut self, action: PointerAction, point: [f32; 2]) -> CanvasPointerEvent {
        let event = self.runtime.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: 0, action, position: Some(point), time: 1 });
        self.collect_cancels();
        if let Some(cancel) = &event.link_cancel { self.trace.push(CanvasTrace::link_cancel_line(&self.world, cancel)); }
        self.trace.extend(self.runtime.take_standard_control_logs().into_iter().filter(|line| line.starts_with("Canvas link-click:")));
        event
    }

    fn click(&mut self, point: [f32; 2]) -> Option<CanvasLinkClick> {
        self.route(PointerAction::Press(Left), point);
        self.route(PointerAction::Release(Left), point).link_click
    }

    fn point(&self, position: [f32; 2]) -> [f32; 2] {
        let scale = self.viewport.target_size[0] as f32 / 1280.0;
        position.map(|value| value * scale)
    }

    fn segments(&self, entity: Entity) -> &[LinkHitSegment] { self.runtime.frame().text_link_segments(entity) }

    fn cancel_reason(&self, reason: CanvasLinkCancelReason) -> bool {
        self.trace.iter().rev().take(1).any(|line| line.ends_with(&format!("reason={reason:?}")))
    }

    fn pass(&mut self, id: &str) { self.trace.push(format!("{id} OK")); }
}

fn center(segment: LinkHitSegment) -> [f32; 2] {
    let rect = segment.rect;
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

fn require(ok: bool, reason: &str) -> Result<(), String> { if ok { Ok(()) } else { Err(reason.into()) } }

fn clicked(event: Option<CanvasLinkClick>, id: &str, span: u32, count: u32) -> bool {
    event.is_some_and(|click| click.link_id == id && click.span_index == span && click.count == count)
}

fn verify_size(width: u32, height: u32) -> Result<Vec<String>, String> {
    let mut r = Replay::new(width, height);
    let root = r.canvas;
    let parent = r.world.spawn((ParentEntity(root), rect(40.0, 40.0, 205.0, 125.0), UiButton::default())).id();
    let wrap = r.text(parent, "Txt_WrapAdjacent", rect(0.0, 0.0, 205.0, 125.0), "News: <link=lore_north>North gate warning along the outer wall</link>");
    let adjacent = r.text(root, "Txt_Adjacent", rect(285.0, 40.0, 190.0, 60.0), "<link=act_join>Join</link><link=act_skip>Skip</link>");
    let rotated = r.text(root, "Txt_Rotated", RectTransform { pivot: [0.5, 0.5], rotation_degrees: 30.0,
        ..rect(480.0, 145.0, 200.0, 60.0) }, "<link=rot_portal>Star Portal</link>");
    {
        let mut text = r.world.get_mut::<UiText>(rotated).unwrap();
        text.h_align = UiTextAlignH::Center;
        text.v_align = UiTextAlignV::Middle;
    }
    let mask = r.world.spawn((ParentEntity(root), rect(720.0, 40.0, 220.0, 60.0), RectMask2D::default())).id();
    let clipped = r.text(mask, "Txt_Clipped", rect(0.0, 15.0, 220.0, 125.0), "plain\n<link=clip_half>Half clipped</link>\n<link=clip_out>Fully clipped</link>");
    let volatile = r.text(root, "Txt_Volatile", rect(40.0, 240.0, 240.0, 60.0), "<link=claim_once>Claim reward</link>");
    let echo = r.world.spawn((ParentEntity(root), rect(400.0, 250.0, 160.0, 30.0), SceneName("Echo".into()), label("", false))).id();
    r.world.get_mut::<UiTextLinks>(wrap).unwrap().on_link_click = TextLinkClickBinding::SetText {
        target_name: "Echo".into(), template: "{linkId}:{spanIndex}:{clickCount}".into(),
    };
    let scroll = r.world.spawn((ParentEntity(root), rect(720.0, 240.0, 200.0, 85.0), RectMask2D::default())).id();
    let content = r.world.spawn((ParentEntity(scroll), rect(0.0, 0.0, 200.0, 240.0))).id();
    r.world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() });
    let in_scroll = r.text(content, "Txt_Scroll", rect(0.0, 38.0, 200.0, 30.0), "<link=scroll>Scroll link</link>");
    let raw = "<link=\"legacy_id\">Legacy</link>";
    let legacy = r.world.spawn((ParentEntity(root), rect(40.0, 340.0, 360.0, 60.0), SceneName("Txt_LegacyLiteral".into()),
        UiText { raycast_target: true, ..label(raw, false) }, UiTextLinks::default())).id();
    let broken = r.text(root, "Txt_EscapedBroken", rect(40.0, 420.0, 590.0, 60.0), r#"\<link=esc\>literal\</link\> <link="">bad</link> <link=ok>Valid</link>"#);
    r.layout();

    let wrapped = r.segments(wrap);
    require(wrapped.len() >= 2 && wrapped.iter().all(|part| part.span_index == 0), "LK-01 expected a soft-wrapped link")?;
    let (start, end) = (center(wrapped[0]), center(wrapped[1]));
    require(clicked(r.click(start), "lore_north", 0, 1) && clicked(r.click(end), "lore_north", 0, 2), "LK-01 click counts on both visual lines")?;
    require(r.route(PointerAction::Press(Left), start).link_click.is_none(), "LK-01 press alone must not dispatch")?;
    r.route(PointerAction::Move, end);
    let event = r.route(PointerAction::Release(Left), end);
    require(clicked(event.link_click, "lore_north", 0, 3) && event.layout_changed, "LK-01 cross-line release and callback relayout")?;
    require(r.runtime.click_count(parent) == 0 && r.world.get::<UiText>(echo).unwrap().text == "lore_north:0:3", "LK-01 parent suppression and single declarative callback")?;
    r.pass("LK-01");

    let rows = r.segments(adjacent);
    require(rows.len() == 2 && rows[0].rect.x + rows[0].rect.width == rows[1].rect.x, "LK-02 adjacent rows share an exact boundary")?;
    let (left, right) = (center(rows[0]), center(rows[1]));
    let boundary = [rows[1].rect.x, right[1]];
    require(clicked(r.click(left), "act_join", 0, 1) && clicked(r.click(boundary), "act_skip", 1, 1), "LK-02 boundary belongs to the right link")?;
    r.route(PointerAction::Press(Left), left);
    require(r.route(PointerAction::Release(Left), right).link_click.is_none(), "LK-02 cross-link release")?;
    r.pass("LK-02");

    for point in [[46.0, 55.0], [242.0, 85.0], [120.0, 151.0]] {
        require(r.click(r.point(point)).is_none(), "LK-03 non-link text and bounding-box gaps")?;
    }
    r.pass("LK-03");

    let font_rect = r.segments(rotated).first().ok_or("LK-04 rotated link geometry missing")?.rect;
    let target = |runtime: &CanvasRuntime, [x, y]: [f32; 2]| runtime.frame().project_local(rotated, [x, -y]);
    let middle = target(&r.runtime, [0.0, 0.0]).ok_or("LK-04 projection")?;
    let wing = target(&r.runtime, [font_rect.width * 0.30, 0.0]).ok_or("LK-04 projection")?;
    let trap = target(&r.runtime, [font_rect.width * 0.25, 25.0]).ok_or("LK-04 projection")?;
    require(clicked(r.click(middle), "rot_portal", 0, 1) && clicked(r.click(wing), "rot_portal", 0, 2) && r.click(trap).is_none(), "LK-04 rotated local-space hit and off-line trap")?;
    r.pass("LK-04");

    let rows = r.segments(clipped);
    require(rows.len() == 2, "LK-05 layout must retain the partly and fully clipped lines")?;
    let (half, outside) = (rows[0].rect, center(rows[1]));
    let half_x = half.x + half.width * 0.5;
    require(clicked(r.click([half_x, r.point([0.0, 92.0])[1]]), "clip_half", 0, 1)
        && r.click([half_x, r.point([0.0, 108.0])[1]]).is_none() && r.click(outside).is_none(), "LK-05 partial-line clipping gates hits")?;
    r.pass("LK-05");

    let point = center(*r.segments(volatile).first().ok_or("LK-06 volatile link geometry missing")?);
    r.route(PointerAction::Press(Left), point);
    r.world.get_mut::<UiTextLinks>(volatile).unwrap().interactable = false;
    r.layout();
    require(r.cancel_reason(CanvasLinkCancelReason::Disabled), "LK-06 must cancel immediately")?;
    r.world.get_mut::<UiTextLinks>(volatile).unwrap().interactable = true;
    r.layout();
    require(r.route(PointerAction::Release(Left), point).link_click.is_none(), "LK-06 re-enable must not revive capture")?;
    r.pass("LK-06");

    r.route(PointerAction::Press(Left), point);
    r.world.get_mut::<UiText>(volatile).unwrap().text = "<link=wipe_all>Claim reward</link>".into();
    require(r.route(PointerAction::Release(Left), point).link_click.is_none() && r.cancel_reason(CanvasLinkCancelReason::LinkMutated), "LK-07 release must reject changed link identity")?;
    r.pass("LK-07");

    r.route(PointerAction::Press(Left), point);
    r.runtime.focus_lost(&mut r.world);
    r.collect_cancels();
    require(r.cancel_reason(CanvasLinkCancelReason::Host) && r.route(PointerAction::Release(Left), point).link_click.is_none(), "LK-08 focus loss")?;
    let scroll_point = center(*r.segments(in_scroll).first().ok_or("LK-08 scroll link geometry missing")?);
    let drag = [scroll_point[0], scroll_point[1] - r.point([0.0, 24.0])[1]];
    r.route(PointerAction::Press(Left), scroll_point);
    r.route(PointerAction::Move, drag);
    require(r.cancel_reason(CanvasLinkCancelReason::ScrollCapture) && r.route(PointerAction::Release(Left), drag).link_click.is_none(), "LK-08 ScrollRect drag takeover")?;
    r.pass("LK-08");

    let draws = r.runtime.draw_commands(&r.world, |_, _, _| None);
    require(draws.iter().any(|draw| draw.entity == legacy && matches!(draw.primitive, CanvasPrimitive::Text { text, rich: None, .. } if text == raw))
        && r.segments(legacy).is_empty() && r.runtime.frame().rich_text_diagnostics(legacy).is_empty(), "LK-09 literal rendering and no diagnostics")?;
    drop(draws);
    require(r.click(r.point([70.0, 355.0])).is_none() && r.click(r.point([180.0, 355.0])).is_none(), "LK-09 no legacy hit")?;
    r.pass("LK-09");

    let diag = r.runtime.frame().rich_text_diagnostics(broken);
    require(diag.len() == 1 && diag[0].code == me_ui::RichTextDiagnosticCode::EmptyLinkId, "LK-10 exactly one bad-ID diagnostic")?;
    require(r.segments(broken).len() == 1, "LK-10 only the valid tail is clickable")?;
    let good = center(r.segments(broken)[0]);
    let literal = r.point([60.0, 435.0]);
    require(r.click(literal).is_none() && clicked(r.click(good), "ok", 0, 1), "LK-10 literal fallback and valid-tail selection")?;
    r.pass("LK-10");
    Ok(r.trace)
}

/// Execute the same CPU-only Canvas replay in the Editor and Player headless entry points.
#[cfg(feature = "ron-format")]
pub fn verify_canvas_text_links(output: &Path) -> Result<(), String> {
    let mut report = Vec::new();
    for (width, height) in [(1280, 720), (960, 540)] {
        report.push(format!("Canvas text links {width}x{height}"));
        report.extend(verify_size(width, height).map_err(|error| format!("{width}x{height}: {error}"))?);
    }
    let body = ron::ser::to_string_pretty(&report, ron::ser::PrettyConfig::default()).map_err(|error| error.to_string())?;
    if let Some(parent) = output.parent().filter(|path| !path.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(output, body).map_err(|error| error.to_string())?;
    for line in report { println!("{line}"); }
    Ok(())
}

#[cfg(not(feature = "ron-format"))]
pub fn verify_canvas_text_links(_output: &Path) -> Result<(), String> {
    Err("RON format disabled in this build".into())
}

#[test]
fn canvas_text_links_lk01_to_lk10_at_both_resolutions() {
    for (width, height) in [(1280, 720), (960, 540)] {
        let report = verify_size(width, height).unwrap_or_else(|reason| panic!("{width}x{height}: {reason}"));
        assert_eq!(report.iter().filter(|line| line.ends_with(" OK")).count(), 10);
    }
}

#[test]
fn rich_typography_replay_updates_draw_measurement_and_link_hit_geometry() {
    for (width, height) in [(1280, 720), (960, 540)] {
        let mut r = Replay::new(width, height);
        let entity = r.text(r.canvas, "Tracking", rect(40.0, 40.0, 300.0, 60.0), "<link=go><b><i>AB</i></b></link>");
        let measure = |r: &Replay| {
            let draws = r.runtime.draw_commands(&r.world, |_, _, _| None);
            let draw = draws.iter().find(|draw| draw.entity == entity && matches!(draw.primitive,
                CanvasPrimitive::Text { text: "AB", rich: Some(_), .. })).unwrap();
            r.runtime.frame().shape_command_text(draw).unwrap().metrics().width
        };
        r.layout();
        let original = measure(&r);
        let before = r.segments(entity)[0].rect;
        r.world.get_mut::<UiText>(entity).unwrap().text = "<link=go><b><i><cspace=10px>AB</cspace></i></b></link>".into();
        r.layout();
        let after = r.segments(entity)[0].rect;
        assert!((measure(&r) - original - 20.0).abs() < 0.01);
        assert!((after.width - before.width - 20.0 * width as f32 / 1280.0).abs() < 0.01);
        let point = [after.x + after.width - 1.0, after.y + after.height * 0.5];
        assert!(point[0] > before.x + before.width);
        assert!(clicked(r.click(point), "go", 0, 1));
    }
}

#[test]
fn auto_size_replay_keeps_rich_glyphs_sprites_clicks_and_static_frames_in_sync() {
    for (width, height) in [(1280, 720), (960, 540)] {
        let mut r = Replay::new(width, height);
        let source = "<link=go><b><i><cspace=2px>AB</cspace></i></b></link><sprite=coin>";
        let entity = r.text(r.canvas, "Auto", rect(40.0, 40.0, 160.0, 36.0), source);
        {
            let mut text = r.world.get_mut::<UiText>(entity).unwrap();
            text.auto_size = me_scene::UiTextAutoSize { enabled: true, min: 6.0, max: 60.0 };
            text.inline_sprites_enabled = true;
            text.inline_sprite_bindings.push(me_scene::InlineSpriteBinding { key: "coin".into(), ..Default::default() });
        }
        r.world.entity_mut(entity).insert(me_scene::UiTextOverflow::Ellipsis);
        r.layout();
        let frame = r.runtime.frame();
        let size = frame.auto_sized_font_size(entity).unwrap();
        assert!(size > 6.0 && size <= 24.0);
        let visible = frame.text_overflow(entity).unwrap();
        assert!(visible.intrinsic_size()[0] <= 160.0 && visible.intrinsic_size()[1] <= 36.0);
        let sprite = frame.inline_sprite_probes(&r.world, entity).next().unwrap().placement;
        assert!((sprite.rect.width - size * width as f32 / 1280.0).abs() < 0.1);
        let row = r.runtime.draw_commands(&r.world, |_, _, _| None).into_iter().find(|command| command.entity == entity).unwrap();
        let shape = frame.shape_command_text(&row).unwrap();
        assert!(std::sync::Arc::ptr_eq(&shape, &visible.shared_layout()));
        let (run, _, _, _) = frame.command_text_run(&row).unwrap();
        assert_eq!(run.font_size, size);
        let segment = frame.text_link_segments(entity)[0].rect;
        let static_frame = crate::layout_frame(&mut r.world, r.viewport.into());
        assert_eq!(static_frame.auto_sized_font_size(entity), Some(size));
        assert_eq!(static_frame.text_link_segments(entity)[0].rect, segment);
        assert!(clicked(r.click([segment.x + segment.width * 0.5, segment.y + segment.height * 0.5]), "go", 0, 1));
        assert_eq!(r.world.get::<UiText>(entity).unwrap().font_size, 20.0);
    }
}

#[test]
fn canvas_text_links_rejects_other_stale_captures_once() {
    use CanvasLinkCancelReason::*;
    for reason in [Despawned, Deactivated, MarkupDisabled, ClippedOrMovedOut, ModalOccluded, Host] {
        let mut r = Replay::new(1280, 720);
        let parent = r.world.spawn((ParentEntity(r.canvas), rect(40.0, 40.0, 200.0, 60.0), UiButton::default())).id();
        let entity = r.text(parent, "Held", rect(0.0, 0.0, 200.0, 60.0), "<link=held>Held</link>");
        r.layout();
        let p = center(r.segments(entity)[0]);
        assert!(r.route(PointerAction::Press(Left), p).link_click.is_none());
        match reason {
            Despawned => { r.world.despawn(entity); }
            Deactivated => { r.world.entity_mut(parent).insert(me_ecs::SceneActive(false)); }
            MarkupDisabled => { r.world.get_mut::<UiText>(entity).unwrap().rich_text = false; }
            ClippedOrMovedOut => { r.world.get_mut::<RectTransform>(entity).unwrap().anchored_position[0] += 200.0; }
            ModalOccluded => { r.world.spawn((ParentEntity(r.canvas), me_ecs::SiblingIndex(99), rect(40.0, 40.0, 200.0, 60.0), me_scene::UiImage { raycast_target: true, ..Default::default() })); }
            Host => { r.route(PointerAction::Press(me_platform::MouseButton::Right), p); }
            _ => unreachable!(),
        }
        r.layout();
        assert!(r.cancel_reason(reason), "{reason:?}: {:?}", r.trace);
        assert!(r.route(PointerAction::Release(Left), p).link_click.is_none());
        assert_eq!(r.trace.iter().filter(|line| line.starts_with("Canvas link-cancel:")).count(), 1);
        assert_eq!(r.runtime.click_count(parent), 0);
    }
}
