//! Render texture Inspector panels and the published-frame preview request.

use crate::{canvas_binding_ui::{property_row, wrapped_label}, insp_widgets::{self, picker_field}, kit, render_texture_actions::{self as actions, CAMERA, IMAGE}, state::EditorState, theme_ext::pk};
use me_app::App;
use me_asset::{RenderTextureAssetSource, RenderTextureRef};
use me_ecs::Entity;
use me_scene::{CameraTargetTexture, RenderTextureFrameState, RenderTextureState, RenderTextureStatus as Status, UiImage};
use me_ui::{FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

pub(crate) use me_ui_bridge::render_texture::RT_PREVIEW_VIEW_ID;
const ASSET_PREVIEW_BACKGROUND: &str = "RtLivePreview::background";

pub(crate) fn pixel_status(app: &App, state: &EditorState, camera: &me_render::Camera3D, entity: Entity) -> crate::game_input::GamePixelStatus {
    use crate::game_input::{GamePixelStatus as Pixel, game_viewport_metrics};
    let Some(frame) = app.world.get_resource::<RenderTextureFrameState>().and_then(|f| f.camera(entity))
        .filter(|s| matches!(s.status, Status::LiveProduced | Status::CycleTruncated) && s.producer == Some(entity)) else { return Pixel::Unavailable("Waiting for active offscreen output"); };
    let Some([w, h]) = frame.effective_size.filter(|size| !size.contains(&0)) else { return Pixel::Unavailable("Offscreen size unavailable"); };
    let Some(transform) = app.world.get::<me_ecs::WorldTransform>(entity) else { return Pixel::Unavailable("Camera transform unavailable"); };
    let extracted = me_render::ExtractedCamera::from_component(camera, transform, w as f32 / h as f32, None);
    let scene = app.world.resource::<me_render::ExtractedScene>();
    let has_depth = frame.guid.and_then(|guid| state.render_texture.index.resolve(Some(guid), "").ok().flatten()).is_some_and(|asset| asset.descriptor.has_depth);
    let has_3d = has_depth && (!scene.draws.is_empty() || !scene.particle_draws_3d.is_empty());
    match extracted.pixel_perfect_layout_for_target([w, h], game_viewport_metrics(&app.world).texture_limit, has_3d) {
        Ok(Some(layout)) => Pixel::Active(layout),
        Ok(None) => Pixel::Disabled,
        Err(error) => Pixel::Unavailable(error),
    }
}

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, enabled: bool) {
    let row = tree.get(parent).unwrap().style.direction == FlexDir::Row;
    let font_size = 11.5;
    let width = row.then(|| (kit::measure(label, font_size, FontKind::Sans) + 8.0).max(22.0));
    let style = UiStyle { height: Some(24.0), width, flex_grow: if row { 1.0 } else { 0.0 },
        padding: 3.0, flex_shrink: if row { 1.0 } else { 0.0 }, clip_children: true, hit_test_transparent: !enabled,
        fill_color: if enabled && state.hovered == id { pk::HOVER } else { pk::INPUT },
        border_color: pk::INPUT_BORDER, border_width: 1.0, text_color: if enabled { pk::HI } else { pk::MUTED }, ..Default::default() };
    let kind = if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel };
    let node = tree.spawn(id, kind, style);
    let text = tree.spawn(format!("{id}::label"), WidgetKind::Label { text: label.to_owned(), font_size },
        UiStyle { flex_grow: 1.0, text_color: style.text_color, text_align: TextAlign::Center, ellipsis: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(node, text);
    tree.add_child(parent, node);
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str) -> UiNodeId {
    let row = kit::row(tree, id, 24.0, 4.0, [0.0; 2]);
    tree.add_child(parent, row);
    row
}

fn wrap(tree: &mut UiTree, body: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let width = insp_widgets::inspector_available_width(tree, body);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    wrapped_label(tree, body, id, text, color, (width - left - right - 6.0).clamp(28.0, 500.0));
}

fn border(tree: &mut UiTree, id: UiNodeId, color: [f32; 4]) {
    tree.set_style(id, UiStyle { border_color: color, border_width: 1.0, ..tree.get(id).unwrap().style });
}

pub(crate) fn build_asset(tree: &mut UiTree, app: &App, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("RenderTextureInspector", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), fill_color: pk::SIDE, corner_radius: 0.0, ..Default::default() });
    let viewport = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, corner_radius: 0.0, ..Default::default() });
    let body = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some((w - 16.0).max(20.0)),
        absolute_pos: Some([8.0, 8.0 - state.insp_scroll]), gap: 5.0, ..Default::default() });
    tree.add_child(root, viewport);
    tree.add_child(viewport, body);
    wrap(tree, body, "RtAssetTitle", &path.file_name().unwrap_or_default().to_string_lossy(), pk::HI);
    let relative = state.rel_path(path);
    let source = state.render_texture.index.resolve(None, &relative).ok().flatten();
    let identity = source.map_or(relative.clone(), |asset| format!("{relative} · GUID {}", asset.guid));
    wrap(tree, body, "RtAssetIdentity", &identity, pk::MUTED);
    if state.is_playing { wrap(tree, body, "RtPlayNotice", "Asset file is read-only while playing", pk::MUTED); }
    let Some(draft) = state.render_texture.draft.as_ref().filter(|d| d.path == path) else {
        wrap(tree, body, "RtAssetError", "Render Texture descriptor could not be read.", pk::ERR);
        return root;
    };
    if let Err(error) = state.render_texture.index.resolve(None, &relative) {
        wrap(tree, body, "RtAssetError", &error.to_string(), pk::ERR);
    }
    let (candidate, name_error, bad_size) = draft.candidate(state);
    for (i, (id, title)) in [("RtName", "Logical Name"), ("RtWidth", "Width (px)"), ("RtHeight", "Height (px)")].into_iter().enumerate() {
        let row = property_row(tree, body, &format!("{id}Row"), title);
        if state.is_playing { wrap(tree, row, &format!("{id}::readonly"), &draft.fields[i], pk::MUTED); }
        else {
            crate::inspector_2d::field_in_row(tree, state, row, id, &draft.fields[i], 24.0);
            let invalid = if i == 0 { name_error.is_some() } else {
                let value = if i == 1 { candidate.width } else { candidate.height };
                !(1..=4096).contains(&value)
            };
            if invalid && let Some(node) = tree.get(row).and_then(|n| n.children.last()).copied() { border(tree, node, pk::ERR); }
        }
    }
    if let Some(error) = &name_error { wrap(tree, body, "RtNameError", error, pk::ERR); }
    if bad_size { wrap(tree, body, "RtSizeError", "Width and Height require integers from 1 to 4096 px.", pk::ERR); }
    wrap(tree, body, "RtPresets::label", "Quick Presets", pk::TEXT);
    let presets = [128, 256, 512, 1024, 2048];
    for (i, group) in presets.chunks(if w < 220.0 { 3 } else { 5 }).enumerate() {
        let row = row(tree, body, &format!("RtPresets{i}"));
        for n in group { button(tree, state, row, &format!("RtPreset_{n}"), &n.to_string(), !state.is_playing); }
    }
    let filter = property_row(tree, body, "RtFilterRow", "Filter Mode");
    button(tree, state, filter, "RtFilterPickBtn", if candidate.filter_mode == me_asset::SpriteFilterMode::Linear { "Linear" } else { "Nearest (Point)" }, !state.is_playing);
    let depth = property_row(tree, body, "RtDepthRow", "Depth Buffer");
    button(tree, state, depth, "RtDepthToggle", if candidate.has_depth { "✓ Depth32Float" } else { "□ 2D Only" }, !state.is_playing);
    let runtime = source.and_then(|source| app.world.get_resource::<RenderTextureFrameState>()?.asset(source.guid));
    let limit = crate::game_input::game_viewport_metrics(&app.world).texture_limit;
    let [ew, eh] = [candidate.width.min(limit), candidate.height.min(limit)];
    if !bad_size {
        let bytes = 4 * u64::from(ew) * u64::from(eh) * (2 + u64::from(candidate.has_depth));
        wrap(tree, body, "RtVramSummary", &format!("VRAM Estimate · {:.1} KiB · 2 × Rgba8UnormSrgb{}", bytes as f64 / 1024.0, if candidate.has_depth { " + Depth32Float" } else { "" }), pk::TEXT);
        if candidate.width.max(candidate.height) > 2048 { wrap(tree, body, "RtRecommendedWarn", "Exceeds recommended 2048 px · check WebGPU/Android 128 MiB pool limit", pk::WARN); }
        if [ew, eh] != [candidate.width, candidate.height] {
            wrap(tree, body, "RtDeviceClampWarn", &format!("Clamped to GPU limit · {ew} × {eh} px (authored {} × {} px preserved)", candidate.width, candidate.height), pk::WARN);
        }
    }
    let (used, slots) = app.world.get_resource::<RenderTextureFrameState>().map_or((0, 0), |frame| {
        state.render_texture.index.sources().filter_map(|asset| {
            let status = frame.asset(asset.guid)?;
            let [w, h] = status.effective_size?;
            status.slot.map(|_| 4 * u64::from(w) * u64::from(h) * (2 + u64::from(asset.descriptor.has_depth)))
        }).fold((0, 0), |(used, slots), bytes| (used + bytes, slots + 1))
    });
    wrap(tree, body, "RtPoolUsage", &format!("Pool · {:.1} / 256 MiB · {slots} / 64 slots", used as f64 / 1048576.0), pk::TEXT);
    let commands = row(tree, body, "RtAssetActions");
    let dirty = candidate != draft.applied || name_error.is_some() || bad_size;
    button(tree, state, commands, "RtRevertBtn", "Revert", !state.is_playing);
    button(tree, state, commands, "RtApplyBtn", "Apply", !state.is_playing && dirty && name_error.is_none() && !bad_size);
    if let Some(frame) = runtime {
        let (status, color) = status_text(app, "Render Texture", source, frame, None, true);
        wrap(tree, body, "RtLiveStatus", &status, color);
        if state.is_playing && let Some([x, y]) = frame.requested_size && [x, y] != [draft.applied.width, draft.applied.height] {
            let [x, y] = frame.effective_size.unwrap_or([x, y]);
            wrap(tree, body, "RtRuntimeOverride", &format!("Runtime Override · {x} × {y} px (Asset {} × {} px · reverts on Stop)", draft.applied.width, draft.applied.height), pk::WARN);
        }
    } else if source.is_some() {
        wrap(tree, body, "RtLiveStatus", "Unreferenced · 0 B VRAM allocated (on-demand allocation)", pk::MUTED);
    }
    let tools = row(tree, body, "RtPreviewTools");
    button(tree, state, tools, "RtPreviewFitBtn", "Fit", true);
    button(tree, state, tools, "RtPreviewOneToOneBtn", "1:1", true);
    let preview_size = runtime.and_then(|f| f.effective_size).unwrap_or([draft.applied.width, draft.applied.height]);
    preview(tree, body, "RtLivePreview", [(w - 16.0).max(20.0), 120.0], preview_size, preview_request(state, app).and_then(|(_, zoom)| zoom));
    root
}

fn preview(tree: &mut UiTree, parent: UiNodeId, name: &str, bounds: [f32; 2], pixels: [u32; 2], zoom: Option<f32>) {
    let [width, height] = bounds;
    let panel = tree.spawn(format!("{name}::background"), WidgetKind::Panel, UiStyle { height: Some(height), flex_shrink: 0.0, corner_radius: 0.0, clip_children: true, fill_color: [0.09, 0.09, 0.09, 1.0], ..Default::default() });
    tree.add_child(parent, panel);
    for y in 0..(height / 8.0).ceil() as usize {
        for x in (y % 2..(width / 8.0).ceil() as usize).step_by(2) {
            let square = tree.spawn(format!("{name}::check{x}_{y}"), WidgetKind::Panel, UiStyle { width: Some(8.0), height: Some(8.0),
                absolute_pos: Some([(x * 8) as f32, (y * 8) as f32]), fill_color: [0.15, 0.15, 0.15, 1.0], corner_radius: 0.0, hit_test_transparent: true, ..Default::default() });
            tree.add_child(panel, square);
        }
    }
    let [w, h] = pixels.map(|v| v.max(1) as f32);
    let scale = zoom.unwrap_or_else(|| (width / w).min(height / h));
    let [w, h] = [w * scale, h * scale];
    let view = tree.spawn(name, WidgetKind::ViewportSlot { view_id: RT_PREVIEW_VIEW_ID, title: String::new() },
        UiStyle { width: Some(w), height: Some(h), absolute_pos: Some([(width - w) * 0.5, (height - h) * 0.5]), corner_radius: 0.0, ..Default::default() });
    tree.add_child(panel, view);
}

/// Compositor asks for this GUID and uses the published sampled texture for viewport 10.
pub(crate) fn preview_request(state: &EditorState, app: &App) -> Option<(me_base::AssetGuid, Option<f32>)> {
    if !state.inspector_locked && matches!(state.focus_panel, crate::state::FocusPanel::Assets | crate::state::FocusPanel::Project) {
        let guid = state.render_texture.index.resolve(None, &state.rel_path(state.selected_asset.as_ref()?)).ok().flatten()?.guid;
        Some((guid, state.render_texture.one_to_one.then_some(state.render_texture.preview_zoom.max(1.0 / 16.0))))
    } else if state.render_texture.camera_preview {
        let target = app.world.get::<CameraTargetTexture>(state.inspected_entity()?)?.target();
        Some((state.render_texture.index.resolve_ref(&target).ok().flatten()?.guid, None))
    } else { None }
}

pub(crate) fn preview_wheel(tree: &UiTree, state: &mut EditorState, p: [f32; 2], lines: f32) -> bool {
    if !state.render_texture.one_to_one || crate::controls_ctx::region_at(tree, p[0], p[1], &[ASSET_PREVIEW_BACKGROUND]).is_none() { return false; }
    state.render_texture.preview_zoom = (state.render_texture.preview_zoom * 1.15_f32.powf(lines)).clamp(0.0625, 16.0);
    true
}

fn name(app: &App, e: Entity) -> &str { app.world.get::<me_scene::SceneName>(e).map_or("Camera", |n| n.0.as_str()) }

fn status_text(app: &App, label: &str, source: Option<&RenderTextureAssetSource>, frame: &RenderTextureState, owner: Option<Entity>, camera: bool) -> (String, [f32; 4]) {
    let asset = source.map_or(label, |asset| asset.descriptor.name.as_str());
    let metrics = frame.effective_size.map_or(String::new(), |[w, h]| format!(" · {w} × {h} px"));
    let slot = frame.slot.map_or(String::new(), |slot| format!(" · Slot #{slot}"));
    if camera && frame.auxiliary_limit_exceeded {
        return (format!("AuxiliaryCameraLimitExceeded · {} is active · {asset} is idle", frame.producer.map_or("Another camera", |e| name(app, e))), pk::WARN);
    }
    if camera && owner.is_some() && frame.producer.is_some() && frame.producer != owner {
        let winner = frame.producer.unwrap();
        return (format!("DuplicateRenderTextureProducer · {} (#{}) wins production for {asset}", name(app, winner), me_scene::scene_record_id(&app.world, winner).unwrap_or(winner.to_bits())), pk::WARN);
    }
    match &frame.status {
        Status::Unbound => ("Unbound · Offscreen Standby".into(), pk::MUTED),
        Status::InvalidTarget(_) => ("MissingRenderTexture · Target missing or invalid. Blocks Player startup and build.".into(), pk::ERR),
        Status::IdleCleared => (format!("IdleCleared · No active producer for {asset} · transparent black"), pk::MUTED),
        Status::LiveProduced | Status::CycleTruncated if camera && owner.is_some() => (format!("● Active Offscreen Producer · AuxCameraPass:{asset}{metrics}{slot}"), pk::OK),
        Status::LiveProduced => (format!("● Live · {asset}{metrics}{slot}{}", frame.producer.map_or(String::new(), |e| format!(" · {}", name(app, e)))), pk::OK),
        Status::CycleTruncated => (format!("RenderTextureFeedbackLoop · Sampling {asset} in its producer view. Stage 1 uses solid black."), pk::WARN),
    }
}

pub(crate) fn producer(app: &App, state: &EditorState, entity: Entity, camera: bool) -> Option<Entity> {
    let reference = if camera { app.world.get::<CameraTargetTexture>(entity)?.target() } else { app.world.get::<UiImage>(entity)?.render_texture() };
    let target = state.render_texture.index.resolve_ref(&reference).ok().flatten()?.guid;
    let frame = app.world.get_resource::<RenderTextureFrameState>();
    let found = frame.and_then(|f| if camera { f.camera(entity) } else { f.consumer(entity) }).filter(|f| f.guid == Some(target)).and_then(|f| f.producer);
    if camera || found.is_some() { return found; }
    if let Some(producer) = frame.and_then(|f| f.asset(target)).and_then(|f| f.producer) { return Some(producer); }
    #[allow(deprecated)]
    app.world.iter_entities().filter(|e| e.contains::<me_render::Camera3D>())
        .filter(|e| e.get::<CameraTargetTexture>().and_then(|t| state.render_texture.index.resolve_ref(&t.target()).ok().flatten()).is_some_and(|s| s.guid == target))
        .min_by_key(|e| e.id().to_bits()).map(|e| e.id())
}

pub(crate) fn camera(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity) {
    let target = app.world.get::<CameraTargetTexture>(entity);
    let role = if target.is_some() { "Offscreen Producer" } else { "Main Display" };
    wrap(tree, body, "CamRoleBadge::lbl", role, pk::IC_CAMERA);
    binding(tree, app, state, body, entity, CAMERA, target.map(CameraTargetTexture::target));
}

pub(crate) fn image(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, image: &UiImage) {
    binding(tree, app, state, body, entity, IMAGE, Some(image.render_texture()));
}

fn binding(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, id: &str, reference: Option<RenderTextureRef>) {
    let camera = id == CAMERA;
    let width = insp_widgets::inspector_available_width(tree, body);
    insp_widgets::compact_inspector_section(tree, body, width);
    let editable = actions::edit_allowed(state, entity);
    let resolved = reference.as_ref().map(|r| state.render_texture.index.resolve_ref(r)).transpose();
    let source = resolved.as_ref().ok().copied().flatten().flatten();
    let frame = app.world.get_resource::<RenderTextureFrameState>().and_then(|f| if camera { f.camera(entity) } else { f.consumer(entity) })
        .filter(|f| source.is_some_and(|asset| f.guid == Some(asset.guid)));
    let missing = resolved.is_err() || frame.is_some_and(|f| matches!(f.status, Status::InvalidTarget(_)));
    let bound = reference.as_ref().is_some_and(|r| !r.is_unbound());
    let label = if missing {
        let hint = reference.as_ref().map_or("", |r| r.path.as_str());
        format!("Missing ({})", Path::new(hint).file_name().and_then(|f| f.to_str()).unwrap_or("Render Texture"))
    } else if let Some(source) = source {
        let [w, h] = frame.and_then(|f| f.effective_size).unwrap_or([source.descriptor.width, source.descriptor.height]);
        format!("{} ({w} × {h})", source.descriptor.name)
    } else if camera && reference.is_none() { "Main Display".into() }
    else if camera { "None (Offscreen Standby)".into() } else { "None (Use Source Image)".into() };
    let row_id = if camera { "CamTargetTextureRow" } else { "UiImgRtRow" };
    let prop = property_row(tree, body, row_id, if camera { "Target Texture" } else { "Render Texture" });
    let chip = picker_field(tree, state, id, None, &label, actions::is_open(state) && state.canvas_picker.as_deref() == Some(id));
    tree.add_child(prop, chip);
    if !editable { tree.set_style(chip, UiStyle { hit_test_transparent: true, ..tree.get(chip).unwrap().style }); }
    if let Some((_, allowed)) = state.render_texture.hover.filter(|(target, _)| *target == id) {
        border(tree, chip, if allowed { pk::OK } else { pk::ERR });
        if !allowed { wrap(tree, body, "RtDropRejected", "Requires a valid .rendertexture.ron asset", pk::ERR); }
    } else if missing { border(tree, chip, pk::ERR); }
    if reference.is_none() || !camera && !bound { return; }
    let action_row = if width < 260.0 { row(tree, body, if camera { "CamTargetActions" } else { "UiImgRtActions" }) } else { prop };
    let clear = if camera { "CamUnbindRtRefBtn" } else { "UiImgClearRtBtn" };
    if source.is_some() { button(tree, state, action_row, if camera { "CamPingRtBtn" } else { "UiImgPingRtBtn" }, "Locate", true); }
    if bound { button(tree, state, action_row, clear, if missing { "Clear Ref" } else { "✕" }, editable); }
    if camera { button(tree, state, action_row, "CamRemoveTargetCompBtn", "Main", editable); }

    let fallback = RenderTextureState { status: match resolved {
        Err(error) => Status::InvalidTarget(error),
        Ok(_) if bound => Status::IdleCleared,
        Ok(_) => Status::Unbound,
    }, ..Default::default() };
    let observed = frame.unwrap_or(&fallback);
    let (status, color) = status_text(app, "target", source, observed, Some(entity), camera);
    let banner = if camera { "CamRtStatusBanner" } else if observed.status == Status::CycleTruncated { "UiImgCycleBanner" } else { "UiImgRtStatusBanner" };
    wrap(tree, body, banner, &status, color);
    if observed.status == Status::CycleTruncated { wrap(tree, body, "UiImgCycleRecovery", "Clear the Render Texture reference to break the feedback loop.", pk::MUTED); }
    if missing { button(tree, state, body, if camera { "CamRtRebindBtn" } else { "UiImgRtRebindBtn" }, "Rebind…", editable); }
    if let Some(producer) = producer(app, state, entity, camera).filter(|&e| e != entity) {
        let label = if camera { "Select Winner" } else if observed.status == Status::IdleCleared { "Select Camera" } else { "Select Producer" };
        button(tree, state, body, if camera { "CamSelectWinnerBtn" } else { "UiImgLocateProducerBtn" }, label, app.world.get_entity(producer).is_ok());
    }
    if let Some(source) = source {
        if camera {
            if !source.descriptor.has_depth {
                wrap(tree, body, "CamRtDepthWarn", "Depth32Float disabled · Skybox and 3D meshes skipped", pk::WARN);
            }
            button(tree, state, body, "Fold_CamRtPreview", "Offscreen Preview", true);
            if state.render_texture.camera_preview {
                let pixels = frame.and_then(|f| f.effective_size).unwrap_or([source.descriptor.width, source.descriptor.height]);
                preview(tree, body, "CamOffscreenPreview", [(width.min(500.0) - 16.0).max(20.0), 140.0], pixels, None);
            }
        } else if app.world.get::<UiImage>(entity).is_some_and(|image| image.preserve_aspect)
            && let Some([rw, rh]) = app.world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|canvas| canvas.frame().node(entity))
                .map(|node| [node.target_rect.width, node.target_rect.height]).or_else(|| app.world.get::<me_scene::RectTransform>(entity).map(|rect| rect.size_delta)) {
            let [w, h] = frame.and_then(|f| f.effective_size).unwrap_or([source.descriptor.width, source.descriptor.height]).map(|n| n as f32);
            if rw > 0.0 && rh > 0.0 && w > 0.0 && h > 0.0 {
                let scale = (rw / w).min(rh / h);
                wrap(tree, body, "UiImgAspectHint::lbl", &format!("Inscribed {:.0} × {:.0} px", w * scale, h * scale), pk::IC_CAMERA);
            }
        }
    }
}
