use serde_json::{Value, json};

use super::frame::GameFrame;

#[cfg(feature = "ui")]
pub(super) fn canvas(frame: &GameFrame, fixed_steps: u32, mount_seq: u32, snapshot_seq: u32, frame_seq: u32) -> Value {
    use std::collections::{BTreeMap, BTreeSet, HashSet};
    #[cfg(feature = "font")]
    use std::{collections::HashMap, path::Path};
    #[cfg(feature = "font")]
    use me_scene::{CanvasBindingSlot, SceneName, UiInputField};
    #[cfg(feature = "font")]
    use me_ui_bridge::CanvasPrimitive;
    use me_ui_bridge::CanvasRuntime;

    let world = &frame.app.world;
    let runtime = world.resource::<CanvasRuntime>();
    let solved = runtime.frame();
    let mut nodes: BTreeMap<String, Value> = BTreeMap::new();

    #[cfg(feature = "font")]
    {
        let input_owners: HashMap<_, _> = solved.nodes.iter().filter_map(|node| {
            world.get::<UiInputField>(node.entity)?;
            let text = CanvasBindingSlot::InputText.resolve(world, node.entity).ok()?;
            Some((text, node.entity))
        }).collect();
        let faces: HashMap<_, _> = frame.fonts.sources().map(|source| ((source.key.guid, source.key.face_index), source)).collect();
        let project_stack: Vec<_> = frame.settings.ordered_refs().filter_map(|reference| frame.fonts.resolve(reference).ok())
            .map(|source| (source.key.guid, source.key.face_index)).collect();

        for command in runtime.draw_commands(world, |_, _, _| None) {
            let CanvasPrimitive::Text { .. } = command.primitive else { continue; };
            let Some(source) = command.font_entity() else { continue; };
            let Some(node) = solved.node(source) else { continue; };
            let Some(metrics) = solved.text_command_metrics(&command) else { continue; };
            let Some(preferred) = metrics.preferred else { continue; };
            let Some(shaped) = solved.shape_command_text(&command) else { continue; };
            let owner = input_owners.get(&source);
            let display_node = owner.and_then(|entity| solved.node(*entity)).unwrap_or(node);
            let Some(name) = world.get::<SceneName>(display_node.entity) else { continue; };
            let local = solved.font_query(Some(source));
            let mut seen = HashSet::new();
            let selected: Vec<_> = local.stack.iter().map(|key| (key.guid, key.face_index)).chain(project_stack.iter().copied())
                .filter(|key| seen.insert(*key)).filter_map(|key| faces.get(&key)).collect();
            let stack: Vec<_> = selected.iter().map(|font| {
                let stem = Path::new(&font.path).file_stem().and_then(|stem| stem.to_str()).unwrap_or(&font.path);
                format!("{}#{}", stem.strip_prefix("MeTest").unwrap_or(stem), font.key.face_index)
            }).collect();
            let selected_faces: Vec<_> = selected.iter().map(|font| json!({
                "path": font.path, "guid": font.key.guid.to_string(), "face_index": font.key.face_index, "family": font.summary.family_name,
            })).collect();
            let lines: Vec<_> = metrics.lines.iter().map(|line| (&line.text, line.width)).collect();
            let line_faces: Vec<_> = metrics.lines.iter().map(|line| line.project_faces.iter().map(|face| json!({
                "guid": face.guid.to_string(), "face_index": face.face_index,
            })).collect::<Vec<_>>()).collect();
            let missing: BTreeSet<_> = shaped.missing_codepoints().iter().map(|&ch| u32::from(ch)).collect();
            let rect = display_node.target_rect;
            nodes.insert(name.0.clone(), json!({
                "stack": stack, "resolved_faces": selected_faces, "lines": lines, "line_faces": line_faces,
                "line_height": preferred.line_height, "preferred": [preferred.preferred_width, preferred.preferred_height],
                "rect": [rect.x, rect.y, rect.width, rect.height], "node_missing_codepoints": missing,
            }));
        }
    }

    let missing_assets: HashSet<_> = solved.missing_font_assets().iter().filter_map(|diagnostic| {
        let reference = diagnostic.reference.as_ref()?;
        Some(match reference.guid.filter(|guid| !guid.is_zero()) {
            Some(guid) => (Some(guid), None),
            None => (None, Some(reference.path.as_str())),
        })
    }).collect();
    let missing: BTreeSet<_> = solved.missing_glyphs().into_iter().map(|diagnostic| diagnostic.codepoint).collect();
    #[cfg(feature = "font")]
    let (font_epoch, mounted_assets) = (frame.font_epoch, &frame.mounted_fonts);
    #[cfg(not(feature = "font"))]
    let (font_epoch, mounted_assets) = (0u64, &[] as &[String]);
    json!({
        "frame_no": fixed_steps, "mount_seq": mount_seq, "snapshot_seq": snapshot_seq, "frame_seq": frame_seq,
        "font_epoch": font_epoch, "frame_font_epoch": solved.font_epoch(),
        "mounted_assets": mounted_assets, "nodes": nodes,
        "font_diagnostics": { "missing_font_asset_count": missing_assets.len(), "missing_codepoints": missing },
    })
}

#[cfg(not(feature = "ui"))]
pub(super) fn canvas(_frame: &GameFrame, fixed_steps: u32, mount_seq: u32, snapshot_seq: u32, frame_seq: u32) -> Value {
    json!({
        "frame_no": fixed_steps, "mount_seq": mount_seq, "snapshot_seq": snapshot_seq, "frame_seq": frame_seq,
        "font_epoch": 0, "frame_font_epoch": 0, "mounted_assets": [], "nodes": {},
        "font_diagnostics": { "missing_font_asset_count": 0, "missing_codepoints": [] },
    })
}

/// Publish real script commits from the rendered world alongside shared dispatch counters.
#[cfg(feature = "animation")]
pub(super) fn animation(frame: &mut GameFrame) -> Option<Value> {
    use me_scene::{SceneName, UiText, animation_2d::{AnimationPlayer2D, AnimationRuntime2D}};
    let world = &mut frame.app.world;
    if world.query::<&AnimationPlayer2D>().iter(world).next().is_none() { return None; }
    let summary = world.get_resource::<AnimationRuntime2D>()?.event_summary();
    let mut texts: Vec<_> = world.query::<(me_ecs::Entity, &SceneName, &UiText)>().iter(world)
        .filter_map(|(entity, name, text)| Some((me_scene::scene_record_id(world, entity)?, &name.0, &text.text)))
        .collect();
    texts.sort_by_key(|(id, _, _)| *id);
    let texts: Vec<_> = texts.into_iter().map(|(id, name, text)| json!({ "id": id, "name": name, "text": text })).collect();
    Some(json!({
        "steps": summary.steps, "dispatched": summary.dispatched, "slot_commits": summary.slot_commits,
        "slot_rollbacks": summary.slot_rollbacks, "skipped": summary.skipped, "warnings": summary.warnings, "texts": texts,
    }))
}

#[cfg(not(feature = "animation"))]
pub(super) fn animation(_frame: &mut GameFrame) -> Option<Value> {
    None
}
