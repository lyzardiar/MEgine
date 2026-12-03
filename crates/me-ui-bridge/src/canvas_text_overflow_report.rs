//! Shared frame evidence for the native Editor Game and Player Canvas replays.

mod script;

pub use script::{CanvasTextOverflowReplay, REFERENCE_SIZE, ReplayFrame};
use script::{named_entity, text_entity};
use crate::{CanvasA11y, CanvasA11yHostState, CanvasPointerEvent, CanvasRuntime, CanvasWheelDelta, CanvasWheelResult, CanvasWheelSample};
use bevy_ecs::prelude::Resource;
use me_ecs::{Entity, World};
use me_render::sprite_assets::{InlineSpriteState, SpriteSampling};
use me_scene::{SceneName, UiTextOverflow, scene_record_id};
use me_ui::{CanvasVisibleAtomKind, UiRect};
use serde_json::{Value, json};
use std::{ops::Range, path::{Path, PathBuf}};

pub const OUTPUT_ROOT: &str = "tmp/docs-artifacts/canvas-text-overflow";

/// Optional sink at the hosts' existing routed-event and queued-cancel drains.
#[derive(Default, Resource)]
pub struct TextOverflowEventTrace(Vec<Value>);

impl TextOverflowEventTrace {
    pub fn take(world: &mut World) -> Vec<Value> {
        std::mem::take(&mut world.resource_mut::<Self>().0)
    }

    pub fn record(world: &mut World, event: &CanvasPointerEvent, queued: bool) {
        if !world.contains_resource::<Self>() { return; }
        let frame = world.resource::<CanvasRuntime>().frame();
        let target = event.sample.position.and_then(|point| frame.view()?.viewport.window_to_target_unbounded(point));
        let row = json!({
            "action": format!("{:?}", event.sample.action), "queued": queued,
            "window_px": event.sample.position, "target_px": target, "consumed": event.consumed,
            "hit": event.hit.map(|hit| identify(world, hit.entity)),
            "capture": event.capture.map(|capture| identify(world, capture.entity)),
            "receiver": event.receiver.map(|receiver| identify(world, receiver.entity)),
            "button_click": event.click.map(|click| json!({"entity": identify(world, click.button), "count": click.count})),
            "cancel_reason": event.cancel_reason.map(|reason| format!("{reason:?}")),
            "link_click": event.link_click.as_ref().map(|click| json!({
                "entity": identify(world, click.entity), "link_id": click.link_id, "span": click.span_index, "count": click.count,
            })),
            "link_cancel": event.link_cancel.as_ref().map(|cancel| json!({
                "entity": identify(world, cancel.entity), "link_id": cancel.link_id, "span": cancel.span_index, "reason": format!("{:?}", cancel.reason),
            })),
        });
        world.resource_mut::<Self>().0.push(row);
    }

    pub fn record_wheel(world: &mut World, sample: CanvasWheelSample, result: CanvasWheelResult) {
        if !world.contains_resource::<Self>() { return; }
        let frame = world.resource::<CanvasRuntime>().frame();
        let target = frame.view().and_then(|view| view.viewport.window_to_target_unbounded(sample.position));
        let (unit, delta) = match sample.delta { CanvasWheelDelta::Lines(delta) => ("lines", delta), CanvasWheelDelta::PhysicalPixels(delta) => ("physical_pixels", delta) };
        let row = json!({"action": "Wheel", "queued": false, "window_px": sample.position, "target_px": target,
            "unit": unit, "delta": delta, "shift": sample.shift, "consumed": result.consumed, "layout_changed": result.layout_changed,
            "scroll_entity": result.scroll.map(|scroll| identify(world, scroll.receiver.entity)), "scroll_offset": result.scroll.map(|scroll| scroll.offset)});
        world.resource_mut::<Self>().0.push(row);
    }
}

#[derive(Default)]
pub struct TextOverflowReport {
    a11y: CanvasA11y,
    frames: Vec<Value>,
}

impl TextOverflowReport {
    pub fn frame_png(path: &Path, index: usize) -> Result<PathBuf, String> {
        let stem = path.file_stem().and_then(|stem| stem.to_str()).ok_or("Canvas text overflow report needs a UTF-8 file stem")?;
        Ok(path.with_file_name(format!("{stem}-frame-{:04}.png", index + 1)))
    }

    pub fn sample(&mut self, world: &mut World, step: &ReplayFrame, size: [u32; 2], rgba: &[u8], png: Option<&Path>) -> Result<(), String> {
        let events = TextOverflowEventTrace::take(world);
        let runtime = world.resource::<CanvasRuntime>();
        let frame = runtime.frame();
        let viewport = frame.view().ok_or("missing production Canvas frame")?.viewport;
        if viewport.target_size != size || rgba.len() as u64 != u64::from(size[0]) * u64::from(size[1]) * 4 {
            return Err(format!("Canvas target {:?} and offscreen readback {size:?} differ", viewport.target_size));
        }
        self.a11y.sync(runtime, world, CanvasA11yHostState::OPERABLE);
        let entities = step.texts.iter().map(|name| text_entity(world, name).map(|entity| (name, entity))).collect::<Result<Vec<_>, _>>()?;
        let texts = entities.iter().map(|&(_, entity)| observe_text(world, runtime, entity)).collect::<Result<Vec<_>, String>>()?;
        let semantics = step.texts.iter().chain(&step.semantics).map(|name| {
            let entity = named_entity(world, name)?;
            let node = self.a11y.published_node(entity);
            Ok((name.clone(), node.map(|node| json!({"name": node.label(), "role": format!("{:?}", node.role()),
                "clickable": node.supports_action(accesskit::Action::Click)}))))
        }).collect::<Result<std::collections::BTreeMap<_, _>, String>>()?;
        let points = step.points.iter().map(|point| {
            let target = point.at.target(world, frame, size)?;
            let window = viewport.target_to_window(target).ok_or("cannot map point to host window")?;
            let hit = frame.hit_test_detail(window).map(|hit| identify(world, hit.entity));
            let link = frame.hit_test_text_link(window).map(|(receiver, span)| json!({
                "entity": identify(world, receiver.entity), "link_id": span.link_id, "span": span.span_index,
            }));
            let local = entities.iter().map(|&(name, entity)| {
                (name, frame.window_to_local(entity, window).map(|point| json!({
                    "local_y_up": point.local, "in_view": point.in_view, "in_frustum": point.in_frustum, "in_rect": point.in_rect, "in_clip": point.in_clip,
                })))
            }).collect::<std::collections::BTreeMap<_, _>>();
            let pixel = (target[0] >= 0.0 && target[1] >= 0.0 && target[0] < size[0] as f32 && target[1] < size[1] as f32)
                .then(|| [target[0] as u32, target[1] as u32]);
            let channels = pixel.map(|[x, y]| {
                let start = (y as usize * size[0] as usize + x as usize) * 4;
                &rgba[start..start + 4]
            });
            Ok(json!({"id": point.id, "target_px": target, "window_px": window, "pixel": pixel, "rgba": channels,
                "hit": hit, "link_hit": link, "text_points": local}))
        }).collect::<Result<Vec<_>, String>>()?;
        self.frames.push(json!({"id": step.id, "index": self.frames.len() + 1, "target_size": size,
            "window_slot": rect_xywh(viewport.window_slot), "dpi_scale": viewport.dpi_scale,
            "png": png.and_then(Path::file_name).and_then(|name| name.to_str()), "input": step.input, "input_local": step.input_local,
            "texts": texts, "semantics": semantics, "points": points, "events": events}));
        Ok(())
    }

    pub fn write(&self, path: &Path, host: &str, adapter: &str) -> Result<(), String> {
        let document = json!({"schema_version": 1, "host": host, "adapter": adapter, "reference_size": REFERENCE_SIZE, "frames": self.frames});
        let bytes = serde_json::to_vec_pretty(&document).map_err(|err| err.to_string())?;
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|err| format!("create {}: {err}", parent.display()))?;
        }
        std::fs::write(path, bytes).map_err(|err| format!("write {}: {err}", path.display()))?;
        println!("Canvas text overflow {host}: {} frames -> {}", self.frames.len(), path.display());
        Ok(())
    }
}

fn observe_text(world: &World, runtime: &CanvasRuntime, entity: Entity) -> Result<Value, String> {
    let frame = runtime.frame();
    let mode = world.get::<UiTextOverflow>(entity).copied().unwrap_or_default();
    let node = frame.node(entity).ok_or_else(|| format!("{} has no solved Canvas node", identify(world, entity)))?;
    let paint = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
    let project = |point: [f32; 2]| if node.legacy { Some(point) } else { frame.project_local(entity, [point[0], -point[1]]) };
    let paint_box = |rect| {
        let clipped = if mode == UiTextOverflow::Legacy { Some(rect) } else { me_ui::rect_layout::intersect_rect(rect, paint) };
        let window_bounds = clipped.and_then(|rect| frame.clipped_paint_rect(node, rect));
        json!({"paint": rect_xywh(rect), "target_quad": corners(rect).map(project), "clip_window_bounds": window_bounds.map(rect_xywh)})
    };
    let parsed = frame.parsed_rich_text(entity);
    let visible = frame.text_overflow(entity).map(|visible| {
        // The published shape rect may use logical units even when this Overlay paints in target pixels.
        let shape = visible.text_rect();
        let scale_x = if shape.width > 0.0 { paint.width / shape.width } else { 1.0 };
        let scale_y = if shape.height > 0.0 { paint.height / shape.height } else { 1.0 };
        let shape_point = |[x, y]: [f32; 2]| project(if shape == paint { [x, y] }
            else { [paint.x + (x - shape.x) * scale_x, paint.y + (y - shape.y) * scale_y] });
        let shape_box = |rect| json!({"shape": rect_xywh(rect), "target_quad": corners(rect).map(shape_point)});
        let lines: Vec<_> = visible.lines().iter().map(|line| {
            let atoms: Vec<_> = line.atoms.iter().map(|atom| {
                let (kind, sprite) = match atom.kind {
                    CanvasVisibleAtomKind::Text => ("text", None),
                    CanvasVisibleAtomKind::InlineSprite(index) => ("inline_sprite", Some(index)),
                };
                json!({"kind": kind, "sprite_index": sprite, "link_span": atom.link_span, "box": shape_box(atom.rect),
                    "source_bytes": range(&atom.source_bytes), "source_scalars": range(&atom.source_scalars)})
            }).collect();
            let baseline = [[line.rect.x, line.baseline], [line.rect.x + line.rect.width, line.baseline]];
            json!({"source_bytes": range(&line.source_bytes), "box": shape_box(line.rect), "rtl": line.rtl, "atoms": atoms,
                "baseline": line.baseline, "baseline_target": baseline.map(shape_point),
                "marker": line.marker.map(|rect| json!({"source_bytes": null, "box": shape_box(rect)}))})
        }).collect();
        json!({"text_box": shape_box(shape), "intrinsic_size": visible.intrinsic_size(), "lines": lines})
    });
    let links: Vec<_> = frame.text_link_segments(entity).iter().map(|segment| {
        let span = parsed.and_then(|text| text.links().get(segment.span_index as usize));
        json!({"link_id": span.map(|span| &span.link_id), "source_scalars": span.map(|span| range(&span.char_range)),
            "span": segment.span_index, "line": segment.line_index, "box": paint_box(segment.rect)})
    }).collect();
    let sprites: Vec<_> = frame.inline_sprite_probes(world, entity).map(|probe| {
        let (state, sampling) = match probe.sample.map(|sample| &sample.state) {
            None => ("unpublished", None),
            Some(InlineSpriteState::Missing { .. }) => ("missing", None),
            Some(InlineSpriteState::Ready { sampling, .. }) => ("ready", Some(match sampling {
                SpriteSampling::Source { .. } => "source",
                SpriteSampling::Atlas(_) => "atlas",
                SpriteSampling::SourceFallback { .. } => "source_fallback",
            })),
        };
        let placement = probe.placement;
        json!({"key": placement.key, "source_markup_bytes": range(&placement.source_range), "logical_index": placement.logical_index,
            "line": placement.line_index, "box": paint_box(placement.rect), "state": state, "sampling": sampling, "resource_epoch": probe.resource_epoch,
            "generation": probe.sample.map(|sample| sample.generation)})
    }).collect();
    let (hover, press) = runtime.text_link_visual(entity);
    Ok(json!({"entity": identify(world, entity), "canvas": identify(world, node.canvas), "render_mode": frame.root(node.canvas).map(|root| root.mode),
        "mode": mode, "visible": visible, "parsed_text": parsed.map(|text| text.text()),
        "logical_semantic_text": frame.text_semantics(entity),
        "paint_space": if node.legacy { "target_px" } else { "node_local_y_down" }, "target_rect": rect_xywh(node.target_rect),
        "clipped_window_bounds": frame.clipped_screen_rect(entity).map(rect_xywh), "mask_depth": node.stencil_depth(), "links": links, "sprites": sprites,
        "hovered_span": hover, "pressed_span": press}))
}

fn identify(world: &World, entity: Entity) -> Value {
    json!({"id": scene_record_id(world, entity), "name": world.get::<SceneName>(entity).map(|name| &name.0)})
}

fn range(range: &Range<usize>) -> [usize; 2] { [range.start, range.end] }

fn rect_xywh(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn corners(rect: UiRect) -> [[f32; 2]; 4] {
    let [x, y, w, h] = rect_xywh(rect);
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasPointerSample, CanvasViewport, MOUSE_POINTER_ID, canvas_replay::CanvasEvent};
    use me_ecs::ParentEntity;
    use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiText, UiTextAlignV, UiTextLinks};

    const TO_07: &str = r#"CanvasTextOverflowReplay(frames: [
        (id: "press", input: "[Press(46,51)]", texts: ["Label"], semantics: ["Button"],
            points: [(id: "claim", at: Logical(46,51)), (id: "claim-local", at: Local("Label",6,11))]),
        (id: "shrink", before: [Size("Label", 0, 30)], texts: ["Label"]),
        (id: "restore", before: [Size("Label", 100, 30)], texts: ["Label"]),
        (id: "old-release", input: "[Release(46,51)]", texts: ["Label"]),
        (id: "new-click", input: "[Press(46,51), Release(46,51)]", texts: ["Label"]),
    ])"#;

    #[test]
    fn canvas_text_overflow_report_keeps_cancel_and_click_on_their_own_frames_at_both_sizes() {
        for size in [[320, 180], [640, 360]] {
            let mut world = World::new();
            let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ScaleWithScreenSize,
                reference_resolution: [320.0, 180.0], ..Default::default() })).id();
            let rect = RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: [100.0, 30.0], ..Default::default() };
            let button = world.spawn((ParentEntity(root), SceneName("Button".into()), RectTransform { anchored_position: [40.0, -40.0], ..rect }, UiButton::default())).id();
            world.spawn((ParentEntity(button), SceneName("Label".into()), rect,
                UiText { text: "<link=claim>ABC</link>".into(), rich_text: true, font_size: 20.0, v_align: UiTextAlignV::Top, ..Default::default() },
                UiTextLinks::default(), UiTextOverflow::Ellipsis));
            world.init_resource::<CanvasRuntime>();
            world.init_resource::<TextOverflowEventTrace>();
            world.resource_scope(|world, mut runtime: bevy_ecs::prelude::Mut<CanvasRuntime>| runtime.begin_play(world));
            let viewport = CanvasViewport::from_target(size[0], size[1], 1.0);
            let mut report = TextOverflowReport::default();
            let rgba = vec![7; (size[0] * size[1] * 4) as usize];
            for (index, mut step) in CanvasTextOverflowReplay::parse(TO_07, Path::new("TO-07.ron")).unwrap().frames.into_iter().enumerate() {
                step.apply_before(&mut world).unwrap();
                world.resource_scope(|world, mut runtime: bevy_ecs::prelude::Mut<CanvasRuntime>| { runtime.layout_frame(world, viewport); });
                for event in world.resource_mut::<CanvasRuntime>().take_pointer_cancels() {
                    TextOverflowEventTrace::record(&mut world, &event, true);
                }
                for event in step.inputs(&world).unwrap() {
                    let CanvasEvent::Pointer(action, position) = event else { panic!("expected pointer input") };
                    let event = world.resource_scope(|world, mut runtime: bevy_ecs::prelude::Mut<CanvasRuntime>| {
                        runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: index as u64 })
                    });
                    TextOverflowEventTrace::record(&mut world, &event, false);
                }
                report.sample(&mut world, &step, size, &rgba, None).unwrap();
            }
            let [press, shrink, restore, release, click] = report.frames.as_slice() else { panic!("expected five frames") };
            assert_eq!(press["texts"][0]["visible"]["lines"].as_array().unwrap().len(), 1);
            assert_eq!(press["texts"][0]["pressed_span"], 0);
            assert_eq!(press["semantics"]["Button"]["name"], "ABC");
            assert_eq!(press["points"][0]["pixel"], json!([46 * size[0] / 320, 51 * size[1] / 180]));
            assert_eq!(press["points"][0]["rgba"], json!([7, 7, 7, 7]));
            assert_eq!(press["points"][0]["link_hit"]["link_id"], "claim");
            assert_eq!(press["points"][1]["link_hit"]["link_id"], "claim");
            assert_eq!(shrink["texts"][0]["links"], json!([]));
            assert_eq!(shrink["texts"][0]["visible"]["lines"], json!([]));
            assert_eq!(shrink["events"][0]["link_cancel"]["reason"], "ClippedOrMovedOut");
            assert_eq!(shrink["events"].as_array().unwrap().len(), 1);
            assert_eq!(restore["events"], json!([]));
            assert!(release["events"][0]["link_click"].is_null());
            assert_eq!(click["events"][1]["link_click"]["count"], 1);
        }
    }

    #[test]
    fn canvas_text_overflow_report_rejects_ambiguous_frame_ids_and_resize_input() {
        let path = Path::new("input.ron");
        assert_eq!(CanvasTextOverflowReplay::parse(TO_07, path).unwrap().frames.len(), 5);
        assert!(CanvasTextOverflowReplay::parse(r#"CanvasTextOverflowReplay(frames: [(id: "x"), (id: "x")])"#, path).is_err());
        assert!(CanvasTextOverflowReplay::parse(r#"CanvasTextOverflowReplay(frames: [(id: "x", input: "[Resize(640,360)]")])"#, path).is_err());
        assert!(CanvasTextOverflowReplay::parse(r#"CanvasTextOverflowReplay(frames: [(id: "x", before: [Mode("Label", Clip), Size("Label", 25, 24)], input_local: Some("Label"))])"#, path).is_ok());
    }
}
