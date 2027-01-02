//! Scene 2D image-mask guides and the runtime-raycast probe.

#[path = "canvas_image_mask_raster.rs"]
pub(crate) mod raster;

use crate::{canvas_ops::rgba, kit, rect_tool_layout::named_stroke_segment, rect_tool_projection::{corners, window_point}, state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_base::{SpriteDrawMode, Vec2};
use me_ecs::{Entity, ParentEntity, World};
use me_scene::{SceneName, UiImage, UiMask};
use me_ui::{FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, image_mask::effective_alpha_cutoff, rect_layout::contains_pixel};
use me_ui_bridge::{CanvasFrame, CanvasHitDetail, CanvasIssue, CanvasMaskObservation, CanvasMaskSampler, CanvasNode};

pub(crate) const TOGGLE: &str = "Btn_SceneToggleMaskAperture";
const BORDER: [f32; 4] = rgba(0x38BDF8BF);
const PASS: [f32; 4] = rgba(0x2EA04338);
const HOLE: [f32; 4] = rgba(0xF851492E);
const GREEN: [f32; 4] = rgba(0x3FB950FF);
const HATCH: [f32; 4] = rgba(0xD946EF7A);

pub(crate) fn toolbar_button(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let label = if width < 420.0 { "◐ Hole" } else if width < 620.0 { "◐ Aperture" } else { "◐ Mask Aperture" };
    let active = state.tools.scene_mask_aperture_preview;
    kit::text_btn(tree, state, TOGGLE, None, label, false, 22.0, false, active, if active { BORDER } else { pk::MUTED })
}

pub(crate) fn toggle(state: &mut EditorState) -> bool {
    if !state.scene_is_2d || state.tools.frame_dbg.frozen(0) { return false; }
    state.tools.scene_mask_aperture_preview = !state.tools.scene_mask_aperture_preview;
    true
}

/// Called by the Editor shortcut dispatcher after its modal and Game-capture routing.
pub(crate) fn shortcut(state: &mut EditorState, code: winit::keyboard::KeyCode, repeat: bool, alt_only: bool) -> bool {
    use winit::keyboard::KeyCode::KeyM;
    code == KeyM && alt_only && !repeat && state.focus_panel == FocusPanel::Scene && state.focused_input == FocusedInput::None
        && state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None && toggle(state)
}

#[derive(Debug)]
pub(crate) struct MaskRayProbe {
    pub hit: Option<CanvasHitDetail>,
    pub verdict: String,
    pub detail: String,
    pub through: bool,
}

struct RayLayer {
    kind: &'static str,
    passes: bool,
    reason: String,
    observation: Option<CanvasMaskObservation>,
}

/// Window coordinates use the same slot as Canvas input. The sampler is pinned to this frame.
pub(crate) fn probe_mask_ray(frame: &CanvasFrame, world: &World, sampler: CanvasMaskSampler<'_>, cursor_px: [f32; 2]) -> MaskRayProbe {
    let hit = frame.hit_test_detail(cursor_px);
    let mut layers = Vec::new();
    for node in frame.nodes.iter().rev().filter(|node| node.raycast_candidate()) {
        if frame.window_to_local(node.entity, cursor_px).is_some_and(|p| p.in_view && p.in_frustum && p.in_rect) {
            layers = ray_layers(frame, world, sampler, node, cursor_px);
        }
        if !layers.is_empty() || hit.is_some_and(|hit| hit.entity == node.entity) { break; }
    }
    let failed = layers.iter().find(|layer| !layer.passes);
    let winner = hit.map(|hit| hit.button.or(hit.input).unwrap_or(hit.entity));
    let verdict = failed.map(|layer| layer.reason.as_str()).unwrap_or_else(|| {
        if layers.is_empty() { "Canvas Ray" } else { "Pass" }
    });
    let verdict = format!("{verdict} -> Hits {}", winner.map_or("None", |entity| name(world, entity)));
    let sample = |layer: &RayLayer| layer.observation.and_then(|observation| observation.sample);
    let coordinates = layers.iter().filter(|layer| !layer.passes).find_map(sample).or_else(|| layers.iter().rev().find_map(sample));
    let mut detail = coordinates.map_or(String::new(), |sample| format!("texel ({},{}) u8={} · ", sample.texel[0], sample.texel[1], sample.texel_alpha));
    for (i, layer) in layers.iter().enumerate() {
        if i > 0 { detail.push_str(" · "); }
        detail.push_str(&format!("{} {}", layer.kind, if layer.passes { "Pass" } else { "Reject" }));
    }
    MaskRayProbe { hit, verdict, detail, through: failed.is_some() }
}

fn ray_layers(frame: &CanvasFrame, world: &World, sampler: CanvasMaskSampler<'_>, node: &CanvasNode, cursor: [f32; 2]) -> Vec<RayLayer> {
    let mut entity = node.entity;
    let mut chain = Vec::new();
    for _ in 0..=frame.nodes.len() {
        chain.push(entity);
        if entity == node.canvas { break; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { break; };
        entity = parent.0;
    }
    let mut layers = Vec::new();
    for entity in chain.into_iter().rev() {
        let point = frame.window_to_local(entity, cursor);
        if world.get::<UiMask>(entity).is_some_and(|mask| mask.enabled) {
            let observation = point.and_then(|point| sampler.observe(entity, point));
            let reason = if let Some(observation) = observation {
                let alpha = observation.sample.map_or(0.0, |sample| sample.alpha);
                let kind = if alpha == 0.0 { "Hole" } else { "Cutoff" };
                if observation.cutoff == 0.0 { format!("Pass-through {kind} (α={alpha:.2})") }
                else { format!("Pass-through {kind} (α={alpha:.2} < {:.2})", observation.cutoff) }
            } else { format!("Fail-Closed Pass-through ({})", issue_text(world, entity, mask_issue(frame, entity))) };
            layers.push(RayLayer { kind: "IM", passes: observation.is_some_and(|o| o.passes), reason, observation });
        }
        if entity != node.entity && let Some(clip) = frame.own_rect_clip(entity) {
            let passes = point.zip(clip.plane_to_local).is_some_and(|(p, inv)| clip.rect.contains(inv.transform_point2(p.plane.into())));
            layers.push(RayLayer { kind: "Rect", passes, reason: "Pass-through Rect Clip".into(), observation: None });
        }
    }
    layers
}

fn name(world: &World, entity: Entity) -> &str { world.get::<SceneName>(entity).map_or("Unnamed", |name| name.0.as_str()) }

fn mask_issue(frame: &CanvasFrame, entity: Entity) -> Option<CanvasIssue> {
    frame.diagnostics().iter().find(|d| d.entity == entity && d.reason.is_image_mask() && d.reason != CanvasIssue::InvalidMaskCutoff).map(|d| d.reason)
}

fn issue_text(world: &World, entity: Entity, issue: Option<CanvasIssue>) -> String {
    match issue {
        Some(CanvasIssue::MissingMaskImage) => "Missing Image".into(),
        Some(CanvasIssue::MissingMaskSprite) => world.get::<UiImage>(entity).map_or("Missing Sprite".into(), |image| {
            if image.sprite_guid.is_none() && image.sprite_path.is_empty() { "Unbound Sprite".into() }
            else if image.sprite_slice_id == 0 { "Missing Sprite".into() }
            else { format!("Missing Slice #{}", image.sprite_slice_id) }
        }),
        Some(CanvasIssue::MaskDepthExceeded) => "Mask Depth Exceeded".into(),
        Some(CanvasIssue::InvalidMaskGeometry) => "Invalid Geometry".into(),
        _ => "Ancestor Clipped".into(),
    }
}

pub(crate) fn attach(tree: &mut UiTree, app: &mut App, state: &EditorState) -> bool {
    let aperture = state.tools.scene_mask_aperture_preview;
    if !state.scene_is_2d || state.tools.frame_dbg.frozen(0) || (!aperture && !state.show_gizmos) { return false; }
    // Debug cards for every mask obscure ordinary authored text in dense Canvas
    // hierarchies. Inspect the selection, or explicitly opt into all apertures.
    if !aperture && state.selected.and_then(|e| app.world.get::<UiMask>(e)).is_none() { return false; }
    let Some((parent, bounds)) = tree.iter().find_map(|(id, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: 0, .. }).then_some((id, n.computed_rect))) else { return false; };
    let viewport = UiRect { x: 0.0, y: 0.0, ..bounds };
    let frame = crate::rect_tool::viewport_frame(app, viewport, state);
    let world = &app.world;
    let sampler = frame.image_mask_sampler();
    let masks: Vec<_> = frame.nodes.iter().filter_map(|node| {
        if !aperture && state.selected != Some(node.entity) { return None; }
        let mask = world.get::<UiMask>(node.entity)?;
        (!state.hidden_entities.contains(&node.entity.to_bits())).then_some((node, mask))
    }).collect();
    if masks.is_empty() && !aperture { return false; }
    paint_aperture(tree, parent, &frame, sampler, &masks, world, aperture);
    for (node, mask) in &masks { draw_guide(tree, parent, viewport, &frame, world, sampler, node, mask); }
    if aperture {
        card(tree, parent, viewport, "scene_view::im_aperture_legend", Vec2::new(8.0, viewport.height - 27.0), "■ Pass   ▨ Pass-through", "", GREEN, 172.0);
        let cursor = Vec2::from_array(state.camera_follow_gizmo.cursor) - Vec2::new(bounds.x, bounds.y);
        if state.hovered == "scene_view" && contains_pixel(viewport, cursor.to_array()) {
            draw_probe(tree, parent, viewport, &frame, world, sampler, cursor);
        }
    }
    true
}

fn fit_graphic(world: &World, entity: Entity) -> bool {
    world.get::<UiImage>(entity).is_some_and(|image| image.draw_mode == SpriteDrawMode::Simple && image.preserve_aspect)
}

fn draw_guide(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, frame: &CanvasFrame, world: &World, sampler: CanvasMaskSampler<'_>, node: &CanvasNode, mask: &UiMask) {
    let entity = node.entity;
    let issue = mask_issue(frame, entity);
    let closed = frame.clipped_out(entity);
    let color = if !mask.enabled { pk::MUTED } else { match issue {
        Some(CanvasIssue::MaskDepthExceeded) => pk::ERR,
        Some(CanvasIssue::MissingMaskSprite) if world.get::<UiImage>(entity).is_some_and(|image| image.sprite_guid.is_some() || !image.sprite_path.is_empty()) => pk::ERR,
        Some(_) | None if closed => pk::WARN,
        _ => BORDER,
    }};
    let quad = corners(node.local_rect).map(|point| frame.project_local(entity, point).and_then(|target| window_point(frame, target)));
    outline(tree, parent, viewport, quad, color, 1.0, true, "scene_view::im_local_quad");
    if mask.enabled && fit_graphic(world, entity) && let Some(fit) = sampler.fit_target_quad(entity) {
        let fit = fit.map(|target| window_point(frame, target));
        if quad != fit { outline(tree, parent, viewport, fit, pk::IC_CANVAS, 1.0, false, "scene_view::im_fit_quad"); }
    }
    if let Some(anchor) = quad[0] {
        let y = if world.get::<me_scene::CanvasGroup>(entity).is_some() { -38.0 } else { -20.0 };
        let text = if !mask.enabled { "IM Disabled".into() } else if closed { format!("IM Fail-Closed · {}", issue_text(world, entity, issue)) }
            else {
                let mode = if sampler.source_fallback(entity) { "SrcFallback" } else if mask.show_mask_graphic { "Show" } else { "Hide" };
                format!("IM d={}/8 · τ={:.2} · {mode}", node.stencil_depth(), effective_alpha_cutoff(mask.alpha_cutoff))
            };
        card(tree, parent, viewport, "scene_view::im_tag", anchor + Vec2::new(0.0, y), &text, "", color, 246.0);
    }
}

fn draw_probe(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, frame: &CanvasFrame, world: &World, sampler: CanvasMaskSampler<'_>, cursor: Vec2) {
    let probe = probe_mask_ray(frame, world, sampler, cursor.to_array());
    for dir in [Vec2::X, Vec2::Y] {
        named_stroke_segment(tree, parent, viewport, [cursor - dir * 6.0, cursor + dir * 6.0], pk::WHITE, 1.0, false, "scene_view::im_probe_cross");
    }
    if probe.through && let Some(hit) = probe.hit {
        let entity = hit.button.or(hit.input).unwrap_or(hit.entity);
        if let Some(node) = frame.node(entity) {
            let quad = corners(node.local_rect).map(|p| frame.project_local(entity, p).and_then(|target| window_point(frame, target)));
            outline(tree, parent, viewport, quad, GREEN, 1.5, true, "scene_view::im_probe_hit_box");
        }
    }
    let width = viewport.width.min(502.0);
    let x = if cursor.x + width + 14.0 > viewport.width { cursor.x - width - 12.0 } else { cursor.x + 12.0 };
    let y = if cursor.y + 44.0 > viewport.height { cursor.y - 44.0 } else { cursor.y + 12.0 };
    card(tree, parent, viewport, "scene_view::im_ray_probe", Vec2::new(x, y), &probe.verdict, &probe.detail, pk::WHITE, width);
}

fn outline(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, quad: [Option<Vec2>; 4], color: [f32; 4], thickness: f32, dashed: bool, name: &str) {
    for i in 0..4 {
        if let (Some(a), Some(b)) = (quad[i], quad[(i + 1) % 4]) {
            named_stroke_segment(tree, parent, viewport, [a, b], color, thickness, dashed, name);
        }
    }
}

fn card(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, id: &str, p: Vec2, title: &str, detail: &str, color: [f32; 4], width: f32) {
    let width = width.min(viewport.width).max(1.0);
    let height = if detail.is_empty() { 18.0 } else { 32.0 };
    let p = p.clamp(Vec2::ZERO, Vec2::new((viewport.width - width).max(0.0), (viewport.height - height).max(0.0)));
    let card = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some(p.to_array()), overlay: true, direction: FlexDir::Column,
        width: Some(width), height: Some(height), pad: Some([5.0, 0.0, 5.0, 0.0]), clip_children: true, hit_test_transparent: true, corner_radius: 0.0, fill_color: pk::EDITOR, ..Default::default() });
    for (suffix, text, ink) in [("Verdict", title, color), ("Detail", detail, pk::MUTED)] {
        if !text.is_empty() {
            let text = kit::text(tree, format!("{id}::{suffix}"), text, 10.0, ink, FontKind::Mono, Some((width - 10.0).max(1.0)));
            tree.set_style(text, UiStyle { corner_radius: 0.0, hit_test_transparent: true, ..tree.get(text).unwrap().style });
            tree.add_child(card, text);
        }
    }
    tree.add_child(parent, card);
}

fn paint_aperture(tree: &mut UiTree, parent: UiNodeId, frame: &CanvasFrame, sampler: CanvasMaskSampler<'_>, masks: &[(&CanvasNode, &UiMask)], world: &World, aperture: bool) {
    let Some(view) = frame.view().filter(|view| view.id == 0) else { return; };
    if !masks.iter().any(|(node, mask)| mask.enabled && (aperture || fit_graphic(world, node.entity))) { return; }
    let [w, h] = view.viewport.target_size;
    let mut pixels = vec![0u8; w as usize * h as usize];
    for (node, mask) in masks {
        if !mask.enabled || !aperture && !fit_graphic(world, node.entity) { continue; }
        let Some(bounds) = raster::target_bounds(corners(node.local_rect).into_iter().filter_map(|p| frame.project_local(node.entity, p).map(Vec2::from_array)))
            .and_then(|rect| raster::pixel_rect(frame, rect)) else { continue; };
        raster::paint_pixels(frame, sampler, node, aperture, bounds, &mut pixels);
    }
    let base_alpha = HOLE[3] * (1.0 - HATCH[3]);
    let alpha = HATCH[3] + base_alpha;
    let hatch = std::array::from_fn(|i| if i == 3 { alpha } else { (HATCH[i] * HATCH[3] + HOLE[i] * base_alpha) / alpha });
    for (kind, rect) in raster::runs([0, 0, w, h], |x, y| raster::decoration(&pixels, [w, h], x, y)) {
        let (color, id) = match kind {
            1 => (PASS, "scene_view::im_pass"), 2 => (HOLE, "scene_view::im_hole"),
            3 => (hatch, "scene_view::im_hole_hatch"), 4 => (GREEN, "scene_view::im_threshold"),
            _ => ([0.22, 0.74, 0.97, 0.09], "scene_view::im_aspect_margin"),
        };
        let Some([x, y]) = view.viewport.target_to_window([rect.x, rect.y]) else { continue; };
        let Some([r, b]) = view.viewport.target_to_window([rect.x + rect.width, rect.y + rect.height]) else { continue; };
        let id = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(r - x), height: Some(b - y),
            overlay: true, hit_test_transparent: true, fill_color: color, corner_radius: 0.0, ..Default::default() });
        tree.add_child(parent, id);
    }
}

#[cfg(any(test, feature = "qa-harness"))]
#[path = "canvas_image_mask_gizmos_tests.rs"]
pub(crate) mod tests;
