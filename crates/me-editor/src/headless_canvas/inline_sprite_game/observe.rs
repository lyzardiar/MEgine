//! Observations from the same Game frame used by the Editor compositor.

use super::{GameHost, TARGET, require};
use accesskit::Role;
use me_ecs::Entity;
use me_scene::SceneName;
use me_ui::{FontKind, TextRun, UiRect};
use me_ui_bridge::{CanvasA11y, CanvasA11yHostState, CanvasDrawCommand, CanvasPrimitive, CanvasRuntime};
use serde_json::{Map, Value, json};

pub(super) fn entity(editor: &GameHost, name: &str) -> Option<Entity> {
    editor.app.world.try_query::<(Entity, &SceneName)>()?.iter(&editor.app.world)
        .find_map(|(entity, label)| (label.0 == name).then_some(entity))
}

pub(super) fn frame(editor: &GameHost, a11y: &mut CanvasA11y) -> Result<Map<String, Value>, Box<dyn std::error::Error>> {
    let world = &editor.app.world;
    let runtime = world.resource::<CanvasRuntime>();
    let frame = runtime.frame();
    require(frame.view().is_some_and(|view| view.id == 2), "missing production Game Canvas frame")?;
    let draws = runtime.draw_commands(world, |_, _, _| None);
    let snapshot = a11y.sync(runtime, world, CanvasA11yHostState::OPERABLE);
    let mut result = Map::new();
    result.insert("semantic_nodes".into(), json!(snapshot.nodes.iter().map(|(_, node)| json!({
        "role": format!("{:?}", node.role()), "label": node.label(), "value": node.value(),
        "click": node.supports_action(accesskit::Action::Click)
    })).collect::<Vec<_>>()));

    if let Some(target) = entity(editor, TARGET) {
        let draw = text_draw(&draws, target)?;
        let metrics = frame.text_command_metrics(draw).ok_or("Game text metrics missing")?;
        let preferred = metrics.preferred.ok_or("Game text preferred size missing")?;
        let CanvasPrimitive::Text { text, font_size, horizontal, layout, .. } = draw.primitive else { unreachable!() };
        let shaped = frame.shape_command_text(draw).ok_or("Game text layout missing")?;
        let run = TextRun { text, font_size, font: FontKind::Sans, color: draw.color, rect: draw.rect, clip: [0.0; 4], align: horizontal, ellipsis: false };
        let geometry = shaped.canvas_geometry(run, layout);
        let mut fragments = frame.text_link_segments(target).to_vec();
        fragments.sort_by_key(|segment| (segment.span_index, segment.line_index));
        let fragments = fragments.iter().map(|segment| {
            let span = frame.parsed_rich_text(target).and_then(|parsed| parsed.links().get(segment.span_index as usize)).ok_or("missing link span")?;
            Ok(json!({"id": span.link_id, "span": segment.span_index, "line": segment.line_index, "rect": rect(segment.rect)}))
        }).collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
        result.extend([
            ("preferred".into(), json!([rounded(preferred.preferred_width), rounded(preferred.preferred_height)])),
            ("line_widths".into(), json!(metrics.lines.iter().map(|line| rounded(line.width)).collect::<Vec<_>>())),
            ("baselines".into(), json!(metrics.lines.iter().map(|line| rounded(metrics.target_rect.y + line.baseline)).collect::<Vec<_>>())),
            ("line_heights".into(), json!(geometry.lines().iter().map(|line| rounded(line.height)).collect::<Vec<_>>())),
            ("sprite_boxes".into(), json!(frame.inline_sprite_probes(world, target).map(|probe| rect(probe.placement.rect)).collect::<Vec<_>>())),
            ("hit_rects".into(), json!(fragments)),
            ("rendered_text".into(), json!(text)),
            ("font_epoch".into(), json!(metrics.font_epoch)),
            ("markup_diagnostics".into(), json!(frame.rich_text_diagnostics(target).iter().map(|item| format!("{item:?}")).collect::<Vec<_>>())),
        ]);
        let button = entity(editor, "ProbeButton");
        if let Some((_, node)) = snapshot.nodes.iter().find(|(_, node)| node.role() == Role::Button) {
            result.insert("accessible_name".into(), json!(node.label()));
        }
        result.insert("sprite_semantic_nodes".into(), json!(snapshot.nodes.len().saturating_sub(usize::from(button.is_some()))));
        if let Some(button) = button { result.insert("button_clicks".into(), json!(runtime.click_count(button))); }
        if let Some(control) = entity(editor, "FontControl") {
            let metrics = frame.text_command_metrics(text_draw(&draws, control)?).ok_or("control font metrics missing")?;
            let pure = metrics.preferred.ok_or("control preferred size missing")?;
            let line = metrics.lines.first().ok_or("control line missing")?;
            result.insert("control_relative_baseline".into(), metric(line.baseline));
            result.insert("pure_text_preferred".into(), json!([rounded(pure.preferred_width), rounded(pure.preferred_height)]));
            result.insert("pure_text_baseline".into(), metric(metrics.target_rect.y + line.baseline));
        }
    } else {
        let plain = snapshot.nodes.iter().find(|(_, node)| node.role() == Role::TextInput).ok_or("plain input semantics missing")?;
        let password = snapshot.nodes.iter().find(|(_, node)| node.role() == Role::PasswordInput).ok_or("password input semantics missing")?;
        let plain_mirror = entity(editor, "PlainMirror").ok_or("plain mirror missing")?;
        let password_mirror = entity(editor, "PasswordMirror").ok_or("password mirror missing")?;
        let visible_plain = draw_text(text_draw(&draws, plain_mirror)?);
        let visible_password = draw_text(text_draw(&draws, password_mirror)?);
        let input_sprites = [plain_mirror, password_mirror].into_iter().map(|entity| frame.inline_sprite_probes(world, entity).count()).sum::<usize>();
        require(input_sprites == 0, "input mirror drew an inline Sprite")?;
        let exposed = password.1.value().is_some() || password.1.label().is_some_and(|label| label.contains(visible_plain)) || visible_password.contains(visible_plain);
        result.extend([
            ("plain_input_value".into(), json!(plain.1.value())),
            ("plain_mirror_text".into(), json!(visible_plain)),
            ("password_role".into(), json!(format!("{:?}", password.1.role()))),
            ("password_value".into(), json!(password.1.value())),
            ("password_exposes_source".into(), json!(exposed)),
            ("sprite_semantic_nodes".into(), json!(snapshot.nodes.len() - 2)),
        ]);
    }
    Ok(result)
}

pub(super) fn events(editor: &GameHost, start: usize) -> Result<(Vec<Value>, Vec<&str>), Box<dyn std::error::Error>> {
    let trace: Vec<_> = editor.state.console_logs.iter().skip(start).map(|entry| entry.message.as_str())
        .filter(|line| line.starts_with("Canvas link-click:") || line.starts_with("Canvas link-cancel:")).collect();
    let events = trace.iter().map(|line| {
        let (_, fields) = line.split_once(" link_id=").ok_or("missing link trace ID")?;
        let (id, fields) = fields.rsplit_once(" span=").ok_or("missing link trace span")?;
        let (span, field) = fields.split_once(' ').ok_or("missing link trace detail")?;
        let id: String = serde_json::from_str(id)?;
        let span: u32 = span.parse()?;
        if let Some(count) = field.strip_prefix("count=") { return Ok(json!({"kind": "click", "id": id, "span": span, "count": count.parse::<u32>()?})); }
        let reason = field.strip_prefix("reason=").ok_or("missing link cancel reason")?;
        Ok(json!({"kind": "cancel", "id": id, "span": span, "reason": reason}))
    }).collect::<Result<_, Box<dyn std::error::Error>>>()?;
    Ok((events, trace))
}

fn text_draw<'a>(draws: &'a [CanvasDrawCommand<'a>], target: Entity) -> Result<&'a CanvasDrawCommand<'a>, Box<dyn std::error::Error>> {
    draws.iter().find(|draw| draw.entity == target && matches!(draw.primitive, CanvasPrimitive::Text { .. }))
        .ok_or_else(|| format!("Game Canvas has no text draw for {target:?}").into())
}

fn draw_text<'a>(draw: &CanvasDrawCommand<'a>) -> &'a str {
    let CanvasPrimitive::Text { text, .. } = draw.primitive else { unreachable!() };
    text
}

fn rounded(number: f32) -> f32 { if (number - number.round()).abs() <= 0.001 { number.round() } else { number } }
fn metric(number: f32) -> Value {
    let number = rounded(number);
    if number.fract() == 0.0 { json!(number as i64) } else { json!(number) }
}
fn rect(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height].map(rounded) }

pub(super) fn equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(key, value)| b.get(key).is_some_and(|other| equal(value, other))),
        _ => left == right,
    }
}
