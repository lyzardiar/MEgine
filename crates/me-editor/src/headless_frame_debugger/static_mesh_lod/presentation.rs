use super::{Probe, Result, fixture, frames::evidence, input::{PREVIEW, bounds, clip, fits}, lifecycle::{Expected, LEVEL_TRIANGLES}, require};
use crate::{controls::hover_name, lod_viewport::LodHudPaint};
use image::RgbaImage;
use me_render::LodSelectionStatus;
use me_ui::{UiTree, WidgetKind};
use serde_json::{Value, json};
use winit::event::MouseScrollDelta;

impl Probe<'_> {
    pub(super) fn capture_presentation(&mut self, step: &str, workspace_file: Option<&str>, clipped: bool, scene_expected: Expected, game_level: usize) -> Result {
        // Position the selected preview and its summary in the fixture's 200 px Inspector before painting.
        let tree = self.editor.tree();
        let preview = crate::workspace::find_rect(&tree, PREVIEW).ok_or("missing Scene Preview control")?;
        let body = crate::workspace::find_rect(&tree, "InspectorBody").ok_or("missing InspectorBody")?;
        self.editor.state.insp_scroll = (self.editor.state.insp_scroll + preview.y - body.y - body.height * 0.48).max(0.0);
        let scene = self.editor.slot("scene_view")?;
        let game = self.editor.slot("game_view")?;
        let frame = self.editor.app.world.resource::<me_app::Time>().frame_count;
        let before = self.editor.presented_frames;
        self.editor.compositor.lod_draws = Some(Vec::new());
        self.editor.compositor.lod_hud_paint = Some(Vec::new());
        let result = self.editor.frame_with_tree();
        let draws = self.editor.compositor.lod_draws.take().unwrap_or_default();
        let hud = self.editor.compositor.lod_hud_paint.take().unwrap_or_default();
        let tree = result?;
        let presented = self.editor.presented_frames;
        require(presented == before + 1, "preview probe did not capture the first presented frame")?;
        let manual = matches!(scene_expected.2, LodSelectionStatus::Fallback | LodSelectionStatus::CulledByPreview);
        let captures = self.output.join("editor-captures");
        std::fs::create_dir_all(&captures)?;
        let pixels = self.editor.target.readback_rgba8(&self.editor.gpu)?;
        let workspace = super::super::rgba([self.editor.target.width, self.editor.target.height], pixels)?;
        if let Some(file) = workspace_file { workspace.save(self.output.join(file))?; }
        let workspace_info = evidence::save_image(&captures, &format!("{step}-workspace.png"), &workspace)?;
        for (view, slot) in [(me_render::FrameDebugTarget::SceneView, scene), (me_render::FrameDebugTarget::GameView, game)] {
            let id = view.view_id();
            let target = self.editor.compositor.viewport_color(id).ok_or("missing reference sample target")?;
            let ordinary = super::super::read_preview(&self.editor.gpu, target)?;
            let image = evidence::save_image(&captures, &format!("{step}-view-{id}-target.png"), &ordinary)?;
            let draw = draws.iter().find(|row| row.target == view).ok_or("missing same-frame Draw evidence")?;
            let paint = hud.iter().find(|row| row.view_id == id).ok_or("missing same-frame HUD")?;
            require([ordinary.width(), ordinary.height()] == draw.target_size, "raw texture size differs from Draw target")?;
            let selection = draw.lod_view.as_ref().and_then(|view| view.selections.iter().find(|row| row.group_stable_id == Some(fixture::GROUP)))
                .ok_or("actual Draw report omitted fixture group")?;
            let (requested, effective, status) = if id == 0 { scene_expected } else { (Some(game_level), Some(game_level), LodSelectionStatus::Selected) };
            require(selection.requested_level == requested && selection.effective_level == effective && selection.status == format!("{status:?}")
                && (id == 0 || selection.preview.is_none()), format!("{step}: target {id} used a different LOD in actual Draw"))?;
            let triangles = effective.map_or(0, |level| LEVEL_TRIANGLES[level]);
            for pass in ["forward_pbr_pass", "shadow_csm_pass"] {
                require(draw.passes.iter().find(|row| row.label == pass).is_some_and(|row| row.lod_triangles_for(fixture::GROUP) == triangles),
                    format!("{step}: target {id} expected {triangles} group triangles in {pass}"))?;
            }
            let inspector = (id == 0).then(|| inspector_summary(&tree, paint, step)).transpose()?;
            let reference = if id == 0 && manual { Some(reference_pixels(&ordinary, &workspace, bounds(slot), paint, clipped)?) } else { None };
            self.steps.push(json!({"step": step, "simulation_frame": frame, "previous_presentation_frame": before, "presentation_frame": presented,
                "view_id": id, "viewport_rect": bounds(slot), "workspace": workspace_info, "target": image, "hud": paint, "inspector": inspector,
                "draw": draw, "draw_counts": evidence::count(draw), "reference_pixels": reference}));
        }
        require(self.editor.app.world.resource::<me_app::Time>().frame_count == frame, "presentation readback advanced the simulation")?;
        if manual && !clipped {
            let scene_hud = hud.iter().find(|row| row.view_id == 0).ok_or("missing Scene HUD")?;
            let [x, y, w, h] = scene_hud.rect;
            let center = scene_hud.reference_center_workspace.ok_or("missing projected center")?;
            for (part, point) in [("hud", [x + w / 2.0, y + h / 2.0]), ("center-cross", center)] {
                self.probe_scene_wheel(step, part, point)?;
            }
        }
        Ok(())
    }

    pub(super) fn capture_clipped_presentation(&mut self) -> Result {
        let step = "ld-ue-01-cull";
        let scene = self.editor.slot("scene_view")?;
        let last = self.steps.iter().rev().find(|row| row["step"] == step && row["view_id"] == 0 && row.get("hud").is_some())
            .ok_or("missing manual Cull presentation")?;
        let center = &last["hud"]["reference_center_workspace"];
        let x = center[0].as_f64().ok_or("missing projected center x")? as f32;
        let y = center[1].as_f64().ok_or("missing projected center y")? as f32;
        let hud_top = last["hud"]["rect"][1].as_f64().ok_or("missing HUD top")? as f32;
        let world_per_pixel = 0.9 * self.editor.state.cam_distance / scene.height;
        let saved = self.editor.state.cam_target;
        self.editor.state.cam_target += me_base::Vec3::new(x - scene.x - 6.5, hud_top - 9.5 - y, 0.0) * world_per_pixel;
        let result = self.capture_presentation("ld-ue-01-cull-projection-clip", None, true, (None, None, LodSelectionStatus::CulledByPreview), 1);
        self.editor.state.cam_target = saved;
        result
    }

    fn probe_scene_wheel(&mut self, step: &str, part: &str, [x, y]: [f32; 2]) -> Result {
        let tree = self.editor.tree();
        let hit = hover_name(&tree, x, y);
        let editor = &mut self.editor;
        let before = editor.state.cam_distance;
        editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
        editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&tree), &mut editor.state, &mut editor.app);
        let after = editor.state.cam_distance;
        editor.state.cam_distance = before;
        editor.state.apply_camera_to_world(&mut editor.app);
        self.steps.push(json!({"step": step, "pointer": part, "point": [x, y], "hit": hit, "distance_before": before, "distance_after": after}));
        require(hit == "scene_view" && after < before, format!("{step}: {part} did not pass wheel input to Scene"))
    }
}

fn inspector_summary(tree: &UiTree, hud: &LodHudPaint, step: &str) -> Result<Vec<Value>> {
    let mut labels = Vec::new();
    for (_, node) in tree.iter() {
        if !node.name.starts_with("LodGroup_SceneStatus_") && !node.name.starts_with("LodGroup_PreviewOnly::label") { continue; }
        let WidgetKind::Label { text, .. } = &node.kind else { continue; };
        let visible = clip(tree, node).is_some_and(|area| fits(node.computed_rect, area));
        labels.push((text.as_str(), visible, json!({"id": node.name, "text": text, "rect": bounds(node.computed_rect), "visible": visible})));
    }
    let expected = hud.rows.iter().flat_map(|row| row.split_whitespace()).collect::<Vec<_>>();
    let inspector = labels.iter().flat_map(|row| row.0.split_whitespace()).collect::<Vec<_>>();
    require(inspector == expected, format!("{step}: painted Inspector summary {inspector:?} differs from HUD {expected:?}"))?;
    require(labels.iter().all(|row| row.1), format!("{step}: a summary row is clipped in the painted Inspector"))?;
    Ok(labels.into_iter().map(|row| row.2).collect())
}

fn reference_pixels(target: &RgbaImage, workspace: &RgbaImage, slot: [f32; 4], hud: &LodHudPaint, clipped: bool) -> Result<serde_json::Value> {
    let [cx, cy] = hud.reference_center_target.ok_or("missing Scene target center")?;
    let [left, top, width, height] = slot.map(f32::round);
    let [hx, hy, hw, hh] = hud.rect;
    let mut ring = 0;
    let mut composed_ring = 0;
    let mut cross = [0; 2];
    let mut ring_on_hud = 0;
    let mut ring_at_clip = 0;
    for (x, y, pixel) in target.enumerate_pixels() {
        let [r, g, b, _] = pixel.0;
        let px = (left + (x as f32 + 0.5) * width / target.width() as f32).floor();
        let py = (top + (y as f32 + 0.5) * height / target.height() as f32).floor();
        let Some(out) = workspace.get_pixel_checked(px as u32, py as u32) else { continue; };
        let [rr, gg, bb, _] = out.0;
        let dx = (x as f32 + 0.5 - cx).abs();
        let dy = (y as f32 + 0.5 - cy).abs();
        if (199..=222).contains(&r) && g >= 245 && b >= 250 && rr >= 195 && gg >= 240 && bb >= 248 {
            cross[0] += usize::from((3.0..=5.5).contains(&dx) && dy <= 1.5);
            cross[1] += usize::from((3.0..=5.5).contains(&dy) && dx <= 1.5);
        }
        if (105..=125).contains(&r) && g >= 222 && b >= 247 {
            ring += usize::from(dx >= 8.0 || dy >= 8.0);
            composed_ring += usize::from((dx >= 8.0 || dy >= 8.0) && (105..=125).contains(&rr) && gg >= 222 && bb >= 247);
            ring_at_clip += usize::from(x <= 1);
            let under_panel = px >= hx + 3.0 && px < hx + hw - 3.0 && py >= hy + 3.0 && py < hy + hh - 3.0;
            ring_on_hud += usize::from(under_panel && gg.saturating_sub(rr) >= 18 && bb.saturating_sub(gg) >= 5);
        }
    }
    require(ring > 12 && composed_ring > 12 && cross.iter().all(|&axis| axis > 0),
        format!("reference sphere or center cross lost in presentation: ring={ring}, composed ring={composed_ring}, cross={cross:?}, HUD={:?}, center={:?}", hud.rect, hud.reference_center_workspace))?;
    let clip_bleed = if clipped {
        let outside = (left as u32).checked_sub(1).ok_or("clipped fixture needs a workspace column beside Scene")?;
        let leaks = (top as u32..(top + height) as u32).filter(|&y| workspace.get_pixel_checked(outside, y)
            .is_some_and(|p| (105..=125).contains(&p[0]) && p[1] >= 222 && p[2] >= 247)).count();
        require(ring_at_clip > 0 && leaks == 0, format!("expected a clipped ring without bleed: clip={ring_at_clip}, bleed={leaks}"))?;
        Some(leaks)
    } else {
        require(ring_on_hud > 0, "LOD HUD concealed all overlapping ring pixels")?;
        None
    };
    Ok(json!({"ring_pixels": ring, "workspace_ring_pixels": composed_ring, "cross_arm_pixels": cross, "hud_overlap_pixels": ring_on_hud, "clip_edge_pixels": ring_at_clip,
        "clip_bleed_pixels": clip_bleed, "clipped": clipped}))
}
