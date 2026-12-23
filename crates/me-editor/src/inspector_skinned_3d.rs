//! Model Importer and entity authoring for shared glTF skinning.

use crate::{insp_widgets as widgets, kit, state::{EditorState, FocusPanel, OpenMenu}, theme_ext::pk};
use me_anim::{AnimatorController, AnimatorStateMachine, Skeleton, SkinMatrices};
use me_app::App;
use me_asset::{ModelSource, gltf_skin::{CookedGltfModel, CookedSkin, GltfMaterialSummary, SkinDiagnosticCode, cached_cook_gltf_model, gltf_material_summaries}};
use me_ecs::Entity;
use me_render::{ExtractedScene, MeshMetadata, MeshRenderer, SceneRenderer, SkinMeshKey, SkinPaletteStatus, SkinnedMesh3D};
use me_scene::skinning_3d;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, time::Instant};

const SOFT: [f32; 4] = [0.95, 0.85, 0.62, 1.0];
const LABEL_W: f32 = 96.0;

#[derive(Default)]
pub(crate) struct SkinUi {
    importer: RefCell<Option<(PathBuf, u64, Result<Importer, String>)>>,
    tab: Cell<usize>,
    material: Cell<Option<usize>>,
    pub(crate) folded: bool,
    pub(crate) sidebar: bool,
    pub(crate) picker: Option<(String, Entity, usize)>,
    pub(crate) draft: Option<(Entity, bool, f32)>,
    pub(crate) telemetry: std::collections::HashMap<Entity, me_render::SkinInstanceTelemetry>,
}

struct Importer {
    source: ModelSource,
    cooked: CookedGltfModel,
    materials: Result<Vec<GltfMaterialSummary>, String>,
    pose: Option<(Skeleton, SkinMatrices, AnimatorStateMachine)>,
    clip: usize,
    playing_since: Option<Instant>,
    mesh_id: Option<u32>,
    upload_failed: bool,
}

impl Importer {
    fn load(state: &EditorState, path: &Path) -> Result<Self, String> {
        let source = ModelSource::from_file(&state.project_root, path)?;
        let cache = skinning_3d::gltf_cook_cache(&state.project_root.join("Library/Cache"))?;
        let cooked = cached_cook_gltf_model(&cache, &source.path, 0).map_err(|error| error.to_string())?;
        let pose = cooked.skin.as_ref().and_then(|skin| skin.as_ref().ok()).map(skinning_3d::prepare_skin_preview);
        let materials = gltf_material_summaries(&source.path).map_err(|error| error.to_string());
        let mut importer = Self { source, cooked, materials, pose, clip: 0, playing_since: None, mesh_id: None, upload_failed: false };
        importer.select_clip(0);
        Ok(importer)
    }

    fn skin(&self) -> Option<&CookedSkin> { self.cooked.skin.as_ref()?.as_ref().ok() }
    fn duration(&self) -> f32 { self.skin().and_then(|skin| skin.clips.get(self.clip)).map_or(0.0, |clip| clip.duration) }
    fn time(&self) -> f32 { self.pose.as_ref().map_or(0.0, |(_, _, sampler)| sampler.current_time) }

    fn select_clip(&mut self, index: usize) {
        let Some(name) = self.skin().and_then(|skin| skin.clips.get(index)).map(|clip| clip.name.clone()) else { return };
        self.clip = index;
        self.playing_since = None;
        if let Some((skeleton, palette, sampler)) = &mut self.pose {
            sampler.configure_playback(name, false, true, 1.0, 0.0);
            sampler.sample_skin(skeleton, palette);
        }
    }

    fn seek(&mut self, time: f32) {
        if let Some((skeleton, palette, sampler)) = &mut self.pose {
            sampler.seek(time);
            sampler.sample_skin(skeleton, palette);
        }
    }
}
pub(crate) fn is_model(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf"))
}
pub(crate) fn selected_model(state: &EditorState) -> Option<&Path> {
    (!state.inspector_locked && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets))
        .then_some(state.selected_asset.as_deref()?).filter(|path| is_model(path))
}
pub(crate) fn preview_mode(state: &EditorState) -> crate::state::PreviewMode {
    use crate::state::PreviewMode;
    if selected_model(state).is_none() { return state.preview_mode; }
    if state.skin_ui.material.get().is_some() { PreviewMode::Material } else { PreviewMode::Mesh }
}
fn ensure_importer(state: &EditorState, path: &Path) {
    let mut cache = state.skin_ui.importer.borrow_mut();
    if cache.as_ref().is_none_or(|(cached, revision, _)| cached != path || *revision != state.asset_index_revision) {
        if cache.as_ref().is_none_or(|(cached, _, _)| cached != path) { state.skin_ui.tab.set(0); }
        state.skin_ui.material.set(None);
        *cache = Some((path.to_owned(), state.asset_index_revision, Importer::load(state, path)));
        state.inspected_glb_meta.borrow_mut().take();
    }
}
pub(crate) fn sync_preview(state: &EditorState, renderer: &mut SceneRenderer) {
    let Some(path) = selected_model(state) else {
        if let Some((_, _, Ok(model))) = state.skin_ui.importer.borrow_mut().as_mut() { model.playing_since = None; }
        return;
    };
    ensure_importer(state, path);
    let mut cache = state.skin_ui.importer.borrow_mut();
    let Some((_, _, Ok(model))) = cache.as_mut() else { return };
    let key = SkinMeshKey::new(model.source.guid, &model.source.relative, 0);
    let name = model.source.path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("Model");
    let resident = renderer.skinned_mesh_id(&key);
    let static_mesh = model.mesh_id.filter(|&id| renderer.mesh_metadata(id).is_some_and(|meta| meta.skin_vertex_stride == 0 && meta.source_path.as_ref() == Some(&model.source.relative)));
    if let Some(skin) = model.skin() && (resident.is_some() || !model.upload_failed || static_mesh.is_none()) {
        model.mesh_id = resident.or_else(|| renderer.upload_cooked_skin_mesh(key, name, model.source.relative.clone(), &model.cooked.mesh, skin));
        model.upload_failed = model.mesh_id.is_none();
    } else {
        model.mesh_id = static_mesh;
    }
    if model.mesh_id.is_none() {
        model.mesh_id = renderer.upload_named_mesh(name, Some(model.source.relative.clone()), &model.cooked.mesh);
    }
    *state.inspected_glb_meta.borrow_mut() = model.mesh_id.and_then(|id| renderer.mesh_metadata(id)).map(|meta| (path.to_owned(), meta.clone()));
    if state.show_material_preview && let Some(previous) = model.playing_since {
        model.playing_since = Some(Instant::now());
        let duration = model.duration();
        if duration > 0.0 { model.seek((model.time() + previous.elapsed().as_secs_f32()).rem_euclid(duration)); }
    } else if !state.show_material_preview {
        model.playing_since = None;
    }
}
fn factors(materials: &[GltfMaterialSummary], index: usize) -> Option<MeshRenderer> {
    if materials.is_empty() && index == 0 {
        return Some(MeshRenderer { base_color: [1.0; 4], metallic: 1.0, roughness: 1.0, ..Default::default() });
    }
    let mat = materials.get(index)?;
    Some(MeshRenderer {
        base_color: mat.base_color, metallic: mat.metallic, roughness: mat.roughness, emissive: mat.emissive,
        normal_scale: mat.normal_scale, double_sided: mat.double_sided, alpha_cutoff: mat.alpha_cutoff, transparent: mat.transparent,
        ..Default::default()
    })
}

pub(crate) fn material_preview(state: &EditorState) -> Option<MeshRenderer> {
    let index = state.skin_ui.material.get()?;
    let cache = state.skin_ui.importer.borrow();
    let (path, _, model) = cache.as_ref()?;
    if selected_model(state)? != path { return None; }
    factors(model.as_ref().ok()?.materials.as_ref().ok()?, index)
}

fn material_command(state: &mut EditorState, name: &str) -> bool {
    let save = name.strip_prefix("GlbSaveMat_");
    let slot = save.or_else(|| name.strip_prefix("GlbPreviewMat_")).and_then(|s| s.parse::<usize>().ok());
    if slot.is_none() && !matches!(name, "PreviewMode_Mesh" | "PreviewMode_Mat") { return false; }
    let Some(path) = selected_model(state) else { return false };
    ensure_importer(state, path);
    if name == "PreviewMode_Mesh" { state.skin_ui.material.set(None); return true; }
    let index = slot.or(state.skin_ui.material.get()).unwrap_or_default();
    let (label, mesh) = {
        let mut cache = state.skin_ui.importer.borrow_mut();
        let Some((_, _, Ok(model))) = cache.as_mut() else { return true };
        let Ok(materials) = &model.materials else { return true };
        let Some(mesh) = factors(materials, index) else { return true };
        if save.is_none() {
            model.playing_since = None;
            state.skin_ui.material.set(Some(index));
            state.show_material_preview = true;
            return true;
        }
        let label = match materials.get(index) {
            Some(mat) => mat.name.clone(),
            None => format!("{} Material", path.file_stem().and_then(|name| name.to_str()).unwrap_or("Model")),
        };
        (label, mesh)
    };
    match state.save_material_factors(&label, &mesh) {
        Ok(path) => {
            let relative = state.rel_path(&path);
            crate::inspector_panel::script_assets::locate(state, &relative);
            state.preview_mode = crate::state::PreviewMode::Material;
            state.show_material_preview = true;
            state.insp_scroll = 0.0;
            state.log("INFO", format!("Saved {relative}. Applying factors keeps destination textures."));
        }
        Err(error) => state.log("ERR", format!("Cannot save material: {error}")),
    }
    true
}

pub(crate) fn preview_command(state: &mut EditorState, name: &str) -> bool {
    if material_command(state, name) { return true; }
    if let Some(index) = name.strip_prefix("GlbTab_").and_then(|s| s.parse::<usize>().ok()).filter(|&index| index < 4) {
        state.skin_ui.tab.set(index);
        if index != 3 { state.skin_ui.material.set(None); }
        state.insp_scroll = 0.0;
    } else if name == "Btn_GlbPrevPlay" || name.starts_with("GlbClipRow_") {
        state.skin_ui.material.set(None);
        state.show_material_preview = true;
        if let Some((_, _, Ok(model))) = state.skin_ui.importer.borrow_mut().as_mut() {
            if name == "Btn_GlbPrevPlay" {
                model.playing_since = model.playing_since.is_none().then(Instant::now);
            } else if let Some(index) = name.strip_prefix("GlbClipRow_").and_then(|s| s.parse().ok()) { model.select_clip(index); }
        }
    } else { return false; }
    true
}
pub(crate) fn preview_scrub(state: &EditorState, fraction: f32) {
    state.skin_ui.material.set(None);
    if let Some((_, _, Ok(model))) = state.skin_ui.importer.borrow_mut().as_mut() {
        model.playing_since = None;
        model.seek(model.duration() * fraction);
    }
}
pub(crate) fn invalidate_importer(state: &EditorState) {
    if let Some((_, revision, _)) = state.skin_ui.importer.borrow_mut().as_mut() { *revision = state.asset_index_revision.wrapping_add(1); }
}
pub(crate) fn importer_palette(state: &EditorState) -> Option<std::cell::Ref<'_, [me_anim::SkinMatrixGpu]>> {
    std::cell::Ref::filter_map(state.skin_ui.importer.borrow(), |cache| {
        let (path, _, model) = cache.as_ref()?;
        if selected_model(state)? != path { return None; }
        Some(model.as_ref().ok()?.pose.as_ref()?.1.palette.as_slice())
    }).ok()
}

pub(crate) fn instance_palette<'a>(app: &'a App, state: &EditorState, entity: Entity, meta: &MeshMetadata) -> Option<&'a [me_anim::SkinMatrixGpu]> {
    if meta.skin_vertex_stride == 0 || !app.world.get::<SkinnedMesh3D>(entity)?.enabled { return None; }
    if state.skin_ui.telemetry.get(&entity).is_some_and(|draw| draw.mesh_id == meta.mesh_id && draw.status != SkinPaletteStatus::Skinned) { return None; }
    Some(&app.world.get::<SkinMatrices>(entity)?.palette)
}

pub(crate) fn posed_bounds(app: &App, state: &EditorState, entity: Entity, meta: &MeshMetadata, model: me_base::Mat4) -> Option<(me_base::Vec3, me_base::Vec3)> {
    meta.skin_bounds.as_ref()?.transformed(model, instance_palette(app, state, entity, meta)?)
}

pub(crate) fn metadata(state: &EditorState, path: &Path) -> MeshMetadata {
    ensure_importer(state, path);
    if let Some((cached, meta)) = state.inspected_glb_meta.borrow().as_ref() && cached == path { return meta.clone(); }
    let name = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("Model");
    let cache = state.skin_ui.importer.borrow();
    if let Some((_, _, Ok(model))) = cache.as_ref() {
        let meta = MeshMetadata::from_cooked(skinning_3d::UNRESOLVED_MESH, name, Some(model.source.relative.clone()), false, &model.cooked.mesh);
        return if model.skin().is_some() { meta.with_skin_stream() } else { meta };
    }
    MeshMetadata { name: name.into(), sphere_radius: 0.5, ..crate::mesh_inspector::resolve_mesh_meta(state, skinning_3d::UNRESOLVED_MESH) }
}
pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, width: f32, active: bool, color: [f32; 4]) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, color);
    tree.set_style(node, UiStyle { width: Some(width), pad: Some([4.0, 0.0, 4.0, 0.0]), ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
    node
}
pub(crate) fn wrapped(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4]) {
    let mut lines = Vec::new();
    let mut line = String::new();
    let fits = |text: &str| kit::measure(text, 11.0, FontKind::Sans) + 2.0 <= width;
    for word in text.split_whitespace() {
        if !line.is_empty() {
            let next = format!("{line} {word}");
            if fits(&next) { line = next; continue; }
            lines.push(std::mem::take(&mut line));
        }
        for ch in word.chars() {
            line.push(ch);
            if !fits(&line) && line.len() > ch.len_utf8() {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(ch);
            }
        }
    }
    if !line.is_empty() { lines.push(line); }
    for (index, line) in lines.into_iter().enumerate() {
        let node = kit::text(tree, format!("{id}::{index}"), &line, 11.0, color, FontKind::Sans, Some(width));
        tree.set_style(node, UiStyle { ellipsis: false, flex_shrink: 0.0, ..tree.get(node).unwrap().style });
        tree.add_child(parent, node);
    }
}
fn card(tree: &mut UiTree, parent: UiNodeId, id: &str, color: [f32; 4]) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, padding: 6.0, fill_color: color, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, node);
    node
}
fn diagnostic(tree: &mut UiTree, parent: UiNodeId, id: &str, detail: &str, width: f32, fatal: bool) -> UiNodeId {
    let fill = if fatal { [0.28, 0.10, 0.12, 1.0] } else { pk::TITLE_BOX };
    let node = card(tree, parent, id, fill);
    wrapped(tree, node, id, detail, width - 12.0, if fatal { pk::ERR } else { SOFT });
    node
}
pub(crate) fn importer_contents(tree: &mut UiTree, state: &EditorState, content: UiNodeId, header: UiNodeId, path: &Path, meta: &MeshMetadata, w: f32) {
    let width = w - 20.0;
    button(tree, state, header, "Btn_GlbReimport", "Reimport", 61.0, false, pk::TEXT);
    let cache = state.skin_ui.importer.borrow();
    let model = cache.as_ref().and_then(|(_, _, model)| model.as_ref().ok());
    let skin = model.and_then(Importer::skin);
    let tab = state.skin_ui.tab.get();
    let counts = skin.map_or((0, 0), |skin| (skin.joints.len(), skin.clips.len()));
    let tabs = kit::row(tree, "GlbImporterTabs", 26.0, 0.0, [0.0, 0.0]);
    tree.add_child(content, tabs);
    let labels = if w < 240.0 { ["Mdl", "Rig", "Anim", "Mat"].map(str::to_owned) }
        else if w < 300.0 { ["Model", "Rig", "Anim", "Materials"].map(str::to_owned) }
        else { ["Model".into(), format!("Rig ({})", counts.0), format!("Animation ({})", counts.1), "Materials".into()] };
    let animation_width = if w >= 300.0 { (width * 0.29).max(84.0) } else { width * 0.25 };
    for (index, text) in labels.iter().enumerate() {
        let size = if index == 2 { animation_width } else { (width - animation_width) / 3.0 };
        button(tree, state, tabs, &format!("GlbTab_{index}"), text, size, index == tab, if index == tab { pk::PINK } else { pk::MUTED });
    }
    if let Some((_, _, Err(error))) = cache.as_ref() {
        diagnostic(tree, content, "GlbImportFault", &format!("ModelInvalid: {error}"), width, true);
    }
    if let Some(model) = model {
        if let Some(Err(error)) = &model.cooked.skin {
            let fault = diagnostic(tree, content, "GlbImportFault", &format!("{} · Static bind pose", error), width, true);
            button(tree, state, fault, "Btn_GlbReimportFault", "Reimport", width - 12.0, false, pk::ERR);
        } else if model.upload_failed {
            diagnostic(tree, content, "GlbImportFault", "MeshUploadFailed · Static bind pose", width, true);
        }
        match tab {
            1 => {
                let summary = card(tree, content, "GlbRigSummaryCard", pk::TITLE_BOX);
                let text = skin.map_or_else(|| "No validated skin".into(), |skin| format!("✓ Skin #0 · {} / 256 Joints · Topological Order Verified · Valid IBM", skin.joints.len()));
                wrapped(tree, summary, "GlbRigSummaryCard", &text, width - 12.0, if skin.is_some() { pk::OK } else { pk::MUTED });
                if let Some(skin) = skin {
                    let list = card(tree, content, "GlbJointList", pk::SIDE);
                    for (index, joint) in skin.joints.iter().enumerate() {
                        let parent = joint.parent.map_or_else(|| "None".into(), |i| format!("#{i} {}", skin.joints[usize::from(i)].name));
                        let [x, y, z] = joint.rest_pose.translation;
                        wrapped(tree, list, &format!("GlbJoint_{index}"), &format!("#{index} {} · parent: {parent} · rest: ({x:.2}, {y:.2}, {z:.2})", joint.name), width - 12.0, pk::TEXT);
                    }
                }
            }
            2 => {
                if let Some(skin) = skin.filter(|skin| !skin.clips.is_empty()) {
                    let row = kit::row(tree, "GlbPreviewControls", 22.0, 5.0, [0.0, 0.0]);
                    tree.add_child(content, row);
                    button(tree, state, row, "Btn_GlbPrevPlay", if model.playing_since.is_some() { "Pause" } else { "Play" }, 46.0, false, pk::OK);
                    slider(tree, row, "Slider_GlbPrevTime", model.time(), model.duration(), &format!("{:.2}s / {:.2}s", model.time(), model.duration()), true);
                    for (index, clip) in skin.clips.iter().enumerate() {
                        use me_asset::gltf_skin::CookedAnimInterpolation::Step;
                        let step = clip.tracks.iter().any(|t| [t.translation.as_ref().map(|c| c.interpolation), t.rotation.as_ref().map(|c| c.interpolation), t.scale.as_ref().map(|c| c.interpolation)].contains(&Some(Step)));
                        let mode = if clip.cubic_spline_downgraded { "⚠ Cubic→Linear" } else if step { "Step channels" } else { "Linear" };
                        let id = format!("GlbClipRow_{index}");
                        let node = card(tree, content, &id, if index == model.clip { pk::SEL } else { pk::INPUT });
                        wrapped(tree, node, &id, &format!("[{}] {} · {:.2}s · {} tracks · {mode}", clip.source_animation_index, clip.name, clip.duration, clip.tracks.len()), width - 12.0, if clip.cubic_spline_downgraded { SOFT } else { pk::HI });
                    }
                } else { wrapped(tree, content, "GlbNoClips", "No embedded joint clips", width, pk::WARN); }
            }
            3 => {
                let summary = card(tree, content, "GlbMatSummary", pk::TITLE_BOX);
                match &model.materials {
                    Ok(materials) => {
                        for index in 0..materials.len().max(1) {
                            let actions = kit::row(tree, &format!("GlbMatActions_{index}"), 26.0, 4.0, [0.0, 0.0]);
                            tree.add_child(summary, actions);
                            let button_w = (width - 16.0) * 0.5;
                            button(tree, state, actions, &format!("GlbPreviewMat_{index}"), "Preview", button_w, state.skin_ui.material.get() == Some(index), pk::INFO);
                            button(tree, state, actions, &format!("GlbSaveMat_{index}"), "Save Factors", button_w, false, pk::HI);
                            let Some(mat) = materials.get(index) else {
                                wrapped(tree, summary, "GlbMatSummary::default", "Default glTF material", width - 12.0, pk::MUTED);
                                continue;
                            };
                            let [r, g, b, a] = mat.base_color;
                            let slots = if mat.textures.is_empty() { "None".into() } else { mat.textures.iter().map(|(slot, index)| format!("{slot} #{index}")).collect::<Vec<_>>().join(", ") };
                            wrapped(tree, summary, &format!("GlbMatSummary::{index}"), &format!("{} · Base Color ({r:.2}, {g:.2}, {b:.2}, {a:.2}) · Metallic {:.2} · Roughness {:.2} · Textures: {slots}", mat.name, mat.metallic, mat.roughness), width - 12.0, pk::TEXT);
                        }
                        wrapped(tree, summary, "GlbMatSummary::hint", "Preview and save use material factors only. Applying the saved material keeps the mesh textures.", width - 12.0, pk::MUTED);
                    }
                    Err(error) => wrapped(tree, summary, "GlbMatSummary::error", error, width - 12.0, SOFT),
                }
            }
            _ => {
                let node = card(tree, content, "GlbMetaCard", pk::TITLE_BOX);
                let streams = if meta.skin_vertex_stride > 0 { "Slot0 Static (48B) + Slot1 Skin (24B)" } else { "Slot0 Static (48B only · 0B skin overhead)" };
                wrapped(tree, node, "GlbMetaCard::counts", &format!("{} vertices · {} triangles · {} submeshes · {:.1} KiB", meta.vertex_count, meta.triangle_count, meta.submesh_count, meta.vram_bytes as f32 / 1024.0), width - 12.0, pk::INFO);
                wrapped(tree, node, "GlbMetaCard::streams", &format!("Streams: {streams}"), width - 12.0, pk::TEXT);
                let [x, y, z] = meta.local_size();
                wrapped(tree, node, "GlbMetaCard::bounds", &format!("Local Bounds: {x:.2} × {y:.2} × {z:.2} m"), width - 12.0, pk::MUTED);
            }
        }
        if tab == 0 && model.cooked.warnings.iter().any(|warning| warning.code == SkinDiagnosticCode::ExtraInfluencesTruncated) {
            diagnostic(tree, content, "GlbInfluencesWarning", "4-bone limit: extra influences truncated & renormalized", width, false);
        }
    }
    wrapped(tree, content, "GlbRelPath", &state.asset_rel(path), width, pk::MUTED);
    let row = if w < 240.0 { content } else {
        let row = kit::row(tree, "GlbActions", 26.0, 4.0, [0.0, 0.0]);
        tree.add_child(content, row);
        row
    };
    let action_width = if w < 240.0 { width } else { (width - 4.0) / 2.0 };
    let labels = if (240.0..300.0).contains(&w) { ["Instantiate", "Show in Explorer"] } else { ["Instantiate in Scene", "Show in Explorer"] };
    button(tree, state, row, "AssetOpenSelectedBtn", labels[0], action_width, false, pk::PINK);
    button(tree, state, row, "AssetRevealBtn", labels[1], action_width, false, pk::TEXT);
}
fn field(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, w: f32) -> UiNodeId {
    let row = kit::row(tree, format!("{id}::row"), 22.0, 5.0, [0.0, 0.0]);
    let text = kit::text(tree, format!("{id}::label"), label, 11.5, pk::TEXT, FontKind::Sans, Some(if w < 260.0 { w - 20.0 } else { LABEL_W }));
    tree.add_child(if w < 260.0 { parent } else { row }, text);
    tree.add_child(parent, row);
    row
}
fn slider(tree: &mut UiTree, row: UiNodeId, id: &str, time: f32, max: f32, text: &str, editable: bool) {
    let node = tree.spawn(if editable { id.to_owned() } else { format!("{id}::read") }, WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, align_items: Some(Align::Center), flex_grow: 1.0, width: Some(0.0), height: Some(22.0), corner_radius: 0.0, ..Default::default() });
    let fraction = if max > 0.0 { (time / max).clamp(0.0, 1.0) } else { 0.0 };
    for (suffix, fraction, color) in [("fill", fraction, pk::PINK), ("track", 1.0 - fraction, pk::INPUT_BORDER)] {
        let bar = tree.spawn(format!("{id}::{suffix}"), WidgetKind::Panel, UiStyle { width: Some(0.0), height: Some(3.0), flex_grow: fraction, corner_radius: 0.0, fill_color: color, ..Default::default() });
        tree.add_child(node, bar);
    }
    tree.add_child(row, node);
    let label = kit::text(tree, format!("{id}::value"), text, 10.5, pk::HI, FontKind::Mono, None);
    tree.add_child(row, label);
}
pub(crate) fn label_for_clip(name: &str) -> &str { if name.is_empty() { "None (Bind Pose)" } else { name } }
pub(crate) fn entity_section(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, entity: Entity, w: f32) {
    let Some(skin) = app.world.get::<SkinnedMesh3D>(entity) else { return };
    let open = !state.skin_ui.folded;
    let editable = crate::skinning_3d::read_only(state, entity).is_none();
    let check = widgets::component_header_checkable(tree, state, content, "Fold_SkinnedMesh3D", if !editable { "Fold_SkinnedMesh3D::read" } else { "Chk_Skin3dEnabled" }, skin.enabled, Some((ic::LAYERS, pk::IC_PHYSICS)), "Skinned Mesh 3D", open, "CompMenu_SkinnedMesh3D");
    tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), ..tree.get(check).unwrap().style });
    if !open { return; }
    let body = card(tree, content, "Skin3dBody", pk::SIDE);
    tree.set_style(body, UiStyle { gap: 4.0, pad: Some([10.0, 4.0, 10.0, 8.0]), ..tree.get(body).unwrap().style });
    let width = w - 20.0;
    let issues = skinning_3d::skinning_issues(&app.world, entity);
    for issue in issues.iter().filter(|issue| issue.fatal) {
        let fallback = if issue.code == "ModelMissing" { "Mesh omitted" } else { "Fallback: static bind pose" };
        let diagnostic = diagnostic(tree, body, "Skin3dFault", &format!("{} · {} · {fallback} · {}", issue.code, issue.path, issue.detail), width, true);
        if editable {
            button(tree, state, diagnostic, "Btn_Skin3dRebind", "Rebind Model…", width - 12.0, false, pk::ERR);
            if issue.code != "ModelMissing" { button(tree, state, diagnostic, "Btn_Skin3dReimport", "Reimport", width - 12.0, false, pk::ERR); }
        }
    }
    let row = field(tree, body, "Skin3dModel", "Model Asset", w);
    let name = Path::new(&skin.model_path).file_name().and_then(|name| name.to_str()).unwrap_or("Missing Model");
    let slot = widgets::picker_field(tree, state, if !editable { "Skin3dModel::read" } else { "Slot_Skin3dModel" }, None, &format!("{name} (Skin #{})", skin.skin_index), state.open_menu == OpenMenu::MeshPick && state.component_search.model_anchor == Some("Slot_Skin3dModel"));
    tree.add_child(row, slot);
    if !state.is_playing {
        let actions = if w < 260.0 {
            let node = kit::row(tree, "Skin3dModelActions", 22.0, 5.0, [0.0, 0.0]);
            tree.add_child(body, node);
            node
        } else { row };
        button(tree, state, actions, "Btn_Skin3dLocate", "Locate", 45.0, false, pk::TEXT);
        button(tree, state, actions, "Btn_Skin3dInspect", "Import", 46.0, false, pk::TEXT);
    }
    let sampler = app.world.get::<AnimatorStateMachine>(entity);
    let controller = app.world.get::<AnimatorController>(entity);
    let motion = sampler.map_or(skin.clip_name.as_str(), |sampler| sampler.current_state.as_str());
    let duration = sampler.and_then(|sampler| sampler.clips.get(motion)).map_or(0.0, |clip| clip.duration);
    if let Some(ctrl) = controller {
        wrapped(tree, body, "Skin3dAnimatorDriven", &format!("Driven by Animator: '{}' → '{}'", ctrl.current_state, label_for_clip(motion)), width, pk::OK);
        button(tree, state, body, "Btn_Skin3dOpenGraph", "Open Graph", width, false, pk::INFO);
    } else {
        let missing = issues.iter().any(|issue| issue.code == "ClipMissing");
        let row = field(tree, body, "Skin3dClip", "Animation Clip", w);
        let label = if missing { format!("⚠ Missing Clip '{}' (Bind Pose)", skin.clip_name) } else { label_for_clip(&skin.clip_name).into() };
        let picker = widgets::picker_field(tree, state, if !editable { "Skin3dClip::read" } else { "Pick_Skin3dClip" }, None, &label, state.open_menu == OpenMenu::Skin3dPicker);
        if missing { tree.set_style(picker, UiStyle { border_color: pk::WARN, ..tree.get(picker).unwrap().style }); }
        tree.add_child(row, picker);
        if missing { wrapped(tree, body, "Skin3dClipMissing", &format!("ClipMissing · {label}"), width, pk::WARN); }
    }
    if editable {
        let flags = kit::row(tree, "Skin3dPlaybackFlags", 22.0, 4.0, [0.0, 0.0]);
        tree.add_child(body, flags);
        for (id, label, checked) in [("Chk_Skin3dPlaying", "Playing", skin.playing), ("Chk_Skin3dLoop", "Loop Time", skin.looping)] {
            let box_node = widgets::checkbox_box(tree, id, checked);
            tree.set_style(box_node, UiStyle { width: Some(20.0), height: Some(20.0), ..tree.get(box_node).unwrap().style });
            tree.add_child(flags, box_node);
            let text = kit::text(tree, format!("{id}::lbl"), label, 11.0, pk::TEXT, FontKind::Sans, None);
            tree.add_child(flags, text);
        }
        let row = field(tree, body, "Skin3dSpeed", "Speed", w);
        let speed = state.skin_ui.draft.filter(|&(target, time, _)| target == entity && !time).map_or(skin.speed, |(_, _, value)| value);
        slider(tree, row, "Slider_Skin3dSpeed", speed + 4.0, 8.0, &format!("{speed:.2}×"), true);
        button(tree, state, row, "Btn_Skin3dSpeedReset", "1×", 24.0, false, pk::TEXT);
    }
    let time = if state.is_playing { sampler.map_or(0.0, |sampler| sampler.current_time) }
        else { state.skin_ui.draft.filter(|&(target, time, _)| target == entity && time).map_or(skin.initial_time, |(_, _, value)| value) };
    let row = field(tree, body, "Skin3dTime", if state.is_playing { "Progress" } else { "Initial Time (s)" }, w);
    let label = if state.is_playing { format!("{time:.2}/{duration:.2}s · F{}", (time * 60.0).round()) } else { format!("{time:.2}s / {duration:.2}s") };
    slider(tree, row, "Slider_Skin3dTime", time, duration, &label, editable && duration > 0.0);
    let draw = app.world.get_resource::<ExtractedScene>().and_then(|scene| scene.draws.iter().find(|draw| draw.entity == entity));
    let mesh = app.world.get::<MeshRenderer>(entity).map(|mesh| mesh.mesh_id).filter(|&id| id != skinning_3d::UNRESOLVED_MESH);
    let count = app.world.get::<Skeleton>(entity).map_or(0, |skeleton| skeleton.joints.len());
    let extracted = draw.and_then(|draw| draw.skin);
    let gpu = state.skin_ui.telemetry.get(&entity).filter(|draw| skin.enabled && Some(draw.mesh_id) == mesh && extracted.is_some_and(|skin| skin.status() == SkinPaletteStatus::Skinned));
    let status = gpu.map(|draw| draw.status).or_else(|| extracted.map(|skin| skin.status()));
    let [offset, size, ..] = gpu.map_or_else(|| extracted.map_or([0; 4], |skin| skin.skin_info()), |draw| draw.skin_info);
    let range = if size == 0 { "—".into() } else { format!("[{offset}..{})", offset + size) };
    let mesh = mesh.map_or("—".into(), |id| format!("#{id}"));
    let node = card(tree, body, "Skin3dInstanceTelemetry", pk::TITLE_BOX);
    let (mesh_line, second) = if w < 240.0 { (format!("Shared Mesh {mesh}"), format!("Joints: {count}\nSlice: {range}")) }
        else { (format!("Shared Mesh {mesh} · Slot0 48B{}", if gpu.map_or(count > 0, |draw| draw.skin_stream_offset_bytes.is_some()) { " + Slot1 24B" } else { "" }), format!("Joints: {count} · Palette Slice: {range}")) };
    wrapped(tree, node, "Skin3dInstanceTelemetry::mesh", &mesh_line, width - 12.0, pk::INFO);
    for (index, line) in second.lines().enumerate() { wrapped(tree, node, &format!("Skin3dInstanceTelemetry::{index}"), line, width - 12.0, pk::INFO); }
    if !issues.iter().any(|issue| issue.fatal) && let Some(status @ (SkinPaletteStatus::MissingSkinPalette | SkinPaletteStatus::InvalidSkinPalette | SkinPaletteStatus::PaletteOverflow)) = status {
        diagnostic(tree, body, "Skin3dPaletteFault", &format!("{status:?} · Static bind pose. Toggle Enabled after restoring the skin."), width, false);
    }
}
pub(crate) fn badge(app: &App, state: &EditorState, entity: Entity) -> Option<(String, [f32; 4])> {
    let skin = app.world.get::<SkinnedMesh3D>(entity)?;
    let issues = skinning_3d::skinning_issues(&app.world, entity);
    if issues.iter().any(|issue| issue.fatal) { return Some(("⚠ Skin Static".into(), pk::ERR)); }
    if !skin.enabled || issues.iter().any(|issue| issue.code == "ClipMissing") || app.world.get::<SkinMatrices>(entity).is_none()
        || state.skin_ui.telemetry.get(&entity).is_some_and(|draw| draw.status != SkinPaletteStatus::Skinned && app.world.get::<MeshRenderer>(entity).is_some_and(|mesh| mesh.mesh_id == draw.mesh_id)) {
        return Some(("⚠ Skin Static".into(), pk::WARN));
    }
    let name = app.world.get::<AnimatorStateMachine>(entity).map_or(skin.clip_name.as_str(), |sampler| sampler.current_state.as_str());
    Some((format!("Skin · {}", if name.is_empty() { "Bind Pose" } else { name }), pk::IC_PHYSICS))
}

#[cfg(test)]
mod tests;
