//! Authoring and binding forms for Sprite Rig 2D.
mod actions;
#[path = "inspector_skin2d/swap.rs"]
pub(crate) mod swap;
pub(crate) mod brush;
pub(crate) use actions::{bind_source, command, commit_field, drop_rig, inspect, picker_input, picker_marker, picker_entries, selected, shortcut, tab};

use crate::{inspector_anim2d::{button, field, short}, kit, state::EditorState, theme_ext::pk, timeline_2d_actions::History};
use me_app::App;
use me_asset::{JointPose2D, SkinVertex2D, SpriteRig2DAsset, SpriteRigError};
use me_base::{AssetGuid, SpriteDrawMode};
use me_ecs::Entity;
use me_render::{SpriteRenderer, sprite_skin::{SpriteRigAssets2D, SpriteSkin2D, SpriteSkinFaultCode}};
use me_ui::{Align, FlexDir, FontKind, UiNode, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::{collections::{HashMap, HashSet}, path::Path, time::{Duration, Instant}};

const PAGE_SIZE: usize = 32;
type BindingStamp = (Entity, bool, Option<AssetGuid>, String, bool, bool);
type DiskStamp = (std::path::PathBuf, Option<std::time::SystemTime>, Option<std::time::SystemTime>);
type TextureCache = (u64, HashMap<me_render::sprite_assets::SpriteReference, Option<me_render::SpriteTexture>>);

fn same_rig(left: &SpriteRig2DAsset, right: &SpriteRig2DAsset) -> bool {
    if left == right { return true; }
    // A draft may contain NaN until repaired. Compare two such drafts by their persisted values.
    if left.eq(left) || right.eq(right) { return false; }
    matches!((ron::to_string(left), ron::to_string(right)), (Ok(left), Ok(right)) if left == right)
}

struct Draft {
    history: History<SpriteRig2DAsset>,
    saved: SpriteRig2DAsset,
    disk: String,
    validation: std::cell::OnceCell<Result<(), SpriteRigError>>,
    result: Option<Result<String, SpriteRigError>>,
    folds: [bool; 3],
    page: usize,
    invalid_only: bool,
    cells: [u32; 2],
}

impl Draft {
    fn read(path: &Path) -> Result<Self, SpriteRigError> {
        let (value, disk) = SpriteRig2DAsset::read_draft_snapshot(path)?;
        Ok(Self { history: History::new(value.clone(), String::new()), saved: value, disk, validation: Default::default(), result: None, folds: [true; 3], page: 0, invalid_only: false, cells: [2, 1] })
    }

    fn try_edit(&mut self, edit: impl FnOnce(&mut SpriteRig2DAsset) -> Result<(), SpriteRigError>) {
        let before = self.history.value.clone();
        match edit(&mut self.history.value) {
            Ok(()) => {
                if !same_rig(&before, &self.history.value) {
                    self.history.checkpoint(before);
                    self.validation.take();
                }
                self.result = None;
            }
            Err(error) => {
                self.history.value = before;
                self.result = Some(Err(error));
                self.reveal_error();
            }
        }
    }

    fn edit(&mut self, edit: impl FnOnce(&mut SpriteRig2DAsset)) {
        self.try_edit(|asset| { edit(asset); Ok(()) });
    }

    fn dirty(&self) -> bool { !same_rig(&self.saved, &self.history.value) }

    fn validate(&self) -> Result<(), &SpriteRigError> {
        self.validation.get_or_init(|| self.history.value.validate()).as_ref().copied()
    }

    fn reveal_error(&mut self) {
        let Some(Err(error)) = &self.result else { return };
        if let Some(index) = error.vertex_index() {
            self.folds[2] = true;
            self.invalid_only = false;
            self.page = index / PAGE_SIZE;
        } else if error.joint_id().is_some() { self.folds[1] = true; }
    }

    fn vertices(&self) -> impl Iterator<Item = (usize, &SkinVertex2D)> {
        let rig = &self.history.value;
        rig.mesh.vertices.iter().enumerate().filter(|(_, v)| {
            !self.invalid_only || vertex_geometry_invalid(rig, v) || weight_status(rig, v).1 == pk::ERR
        })
    }

    fn pages(&self) -> usize { self.vertices().count().div_ceil(PAGE_SIZE).max(1) }
}

pub(crate) struct State {
    swap: swap::Swap,
    drafts: HashMap<AssetGuid, Result<Draft, SpriteRigError>>,
    pub(crate) joint_picker: Option<(String, u64)>,
    pub(crate) rig_picker: Option<(Entity, u64, SpriteSkin2D)>,
    pub brush: brush::Brush,
    pub inspect_asset: bool,
    pub show_bones: bool,
    pub show_wire: bool,
    pub expanded: HashSet<(AssetGuid, u32, u32)>,
    pub bone: Option<(Entity, u32)>,
    pub textures: std::cell::RefCell<TextureCache>,
    tab_fields: std::cell::RefCell<Vec<(String, UiRect)>>,
    tab_body: std::cell::Cell<Option<UiRect>>,
    pub(crate) stop_focus_first: bool,
    reveal: Option<String>,
    rig_stamp: Option<(u64, Vec<BindingStamp>)>,
    disk_stamp: Vec<DiskStamp>,
    checked: Option<Instant>,
    faults: HashSet<(u64, Option<AssetGuid>, SpriteSkinFaultCode, Option<u32>)>,
    pub revision: u64,
}

impl Default for State {
    fn default() -> Self {
        Self { swap: Default::default(), drafts: HashMap::new(), joint_picker: None, rig_picker: None, brush: Default::default(), inspect_asset: false, show_bones: true, show_wire: false, expanded: HashSet::new(), bone: None,
            textures: Default::default(), tab_fields: Default::default(), tab_body: Default::default(), stop_focus_first: false, reveal: None,
            rig_stamp: None, disk_stamp: Vec::new(), checked: None, faults: HashSet::new(), revision: 0 }
    }
}

impl State {
    pub fn invalidate(&mut self) { self.rig_stamp = None; }

    pub fn select_bone(&mut self, bone: Option<(Entity, u32)>) {
        if self.bone != bone { self.brush.cancel(); }
        self.bone = bone;
    }
}

pub(crate) fn refresh_rigs(state: &mut EditorState, app: &mut App) {
    swap::refresh(state, app);
    let mut bindings: Vec<_> = if let Some(id) = app.world.components().component_id::<SpriteSkin2D>()
        && app.world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
    {
        let mut query = app.world.query::<(Entity, &SpriteSkin2D, Option<&SpriteRenderer>)>();
        query.iter(&app.world).map(|(e, skin, sprite)| {
            (e, skin.enabled, skin.rig_guid, skin.rig_path.clone(), sprite.is_some(), sprite.is_some_and(|s| s.draw_mode != SpriteDrawMode::Simple))
        }).collect()
    } else {
        Vec::new()
    };
    bindings.sort_unstable_by_key(|(e, ..)| *e);
    let stamp = (state.asset_index_revision, bindings);
    let unchanged = state.skin2d.rig_stamp.as_ref() == Some(&stamp);
    if unchanged && (stamp.1.is_empty() || state.skin2d.checked.is_some_and(|last| last.elapsed() < Duration::from_millis(750))) { return; }
    state.skin2d.checked = Some(Instant::now());
    let mut disk = Vec::new();
    if !stamp.1.is_empty() {
        let mut paths: std::collections::BTreeSet<_> = state.asset_index.iter().filter(|a| SpriteRig2DAsset::is_asset_path(&a.path)).map(|a| a.path.clone()).collect();
        paths.extend(stamp.1.iter().filter(|(_, _, guid, hint, ..)| {
            guid.is_some() && !hint.is_empty() && Path::new(hint).components().all(|p| matches!(p, std::path::Component::Normal(_)))
        }).map(|(_, _, _, path, ..)| state.project_root.join(path)));
        let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        disk.extend(paths.into_iter().map(|p| {
            let stamp = modified(&p);
            let sidecar = modified(&me_asset::AssetMeta::sidecar_path(&p));
            (p, stamp, sidecar)
        }));
    }
    if !unchanged || disk != state.skin2d.disk_stamp {
        let had_rigs_or_diagnostics = state.skin2d.rig_stamp.as_ref().is_some_and(|(_, prev)| !prev.is_empty())
            || !state.skin2d.faults.is_empty()
            || app.world.get_resource::<SpriteRigAssets2D>().is_some_and(|assets| !assets.diagnostics().is_empty());
        let has_bindings = !stamp.1.is_empty();
        if !has_bindings && !had_rigs_or_diagnostics {
            app.world.init_resource::<SpriteRigAssets2D>();
            state.skin2d.disk_stamp = disk;
            state.skin2d.rig_stamp = Some(stamp);
            state.skin2d.revision = state.skin2d.revision.wrapping_add(1);
            state.skin2d.faults.clear();
            return;
        }
        SpriteRigAssets2D::sync_with_ids(&mut app.world, &state.project_root, me_scene::scene_record_id);
        state.skin2d.disk_stamp = disk;
        state.skin2d.rig_stamp = Some(stamp);
        state.skin2d.revision = state.skin2d.revision.wrapping_add(1);
        let mut faults = HashSet::new();
        for diagnostic in app.world.resource::<SpriteRigAssets2D>().diagnostics() {
            let key = (diagnostic.entity_stable_id, diagnostic.rig_guid, diagnostic.code, diagnostic.joint_id);
            if faults.insert(key) && !state.skin2d.faults.contains(&key) {
                state.log(if diagnostic.code.is_rig_fault() { "ERR" } else { "WARN" }, format!("Sprite Skin 2D {:?}: {}", diagnostic.code, diagnostic.message));
            }
        }
        state.skin2d.faults = faults;
        if !state.is_playing && (has_bindings || had_rigs_or_diagnostics) { app.tick_edit_only(); }
    }
}

pub(crate) struct FocusRegistration<'a> {
    fields: std::cell::RefMut<'a, Vec<(String, UiRect)>>,
    state: &'a EditorState,
}

impl<'a> FocusRegistration<'a> {
    pub(crate) fn new(state: &'a EditorState) -> Self {
        let mut fields = state.skin2d.tab_fields.borrow_mut();
        fields.clear();
        Self { fields, state }
    }

    pub(crate) fn visit(&mut self, node: &UiNode) {
        if brush::tab_stop(&node.name, &node.kind) || (["Input_Rig", "Input_Vtx", "Input_Tl2dBone"].iter().any(|p| node.name.starts_with(p)) && !node.name.contains("::")) {
            self.fields.push((node.name.clone(), node.computed_rect));
        }
    }

    pub(crate) fn finish(mut self, inspector: Option<UiRect>) {
        self.state.skin2d.tab_body.set(inspector);
        self.fields.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    }
}

#[cfg(test)]
pub(crate) fn register_focus(tree: &UiTree, state: &EditorState) {
    let mut focus = FocusRegistration::new(state);
    for (_, node) in tree.iter() { focus.visit(node); }
    focus.finish(crate::workspace::find_rect(tree, "InspectorBody"));
}

pub(crate) fn focus_binding(state: &mut EditorState, app: &mut App, shared: bool) {
    let anchor = if shared { "SkinSwapMode" } else { "Slot_Skin2dRig" };
    state.canvas_fields_folded.remove("Fold_SpriteSkin2D");
    state.skin2d.reveal = Some(anchor.into());
    command(anchor, state, app);
}

pub(crate) fn scroll_to_issue(tree: &UiTree, state: &mut EditorState) -> bool {
    let Some(id) = state.skin2d.reveal.take() else { return false };
    let Some(body) = crate::workspace::find_rect(tree, "InspectorBody") else { return false };
    let Some(row) = crate::workspace::find_rect(tree, &id) else { return false };
    if row.y >= body.y && row.y + row.height <= body.y + body.height { return false; }
    state.insp_scroll = (state.insp_scroll + row.y - body.y - 8.0).max(0.0);
    true
}

pub(crate) fn pose_values(p: JointPose2D) -> [f32; 5] { [p.translation[0], p.translation[1], p.rotation_deg, p.scale[0], p.scale[1]] }

fn vertex_geometry_invalid(asset: &SpriteRig2DAsset, vertex: &SkinVertex2D) -> bool {
    !vertex.pos_px.into_iter().zip(asset.mesh.reference_size_px).all(|(v, max)| (0.0..=max as f32).contains(&v))
        || vertex.uv_norm.is_some_and(|uv| !uv.into_iter().all(|v| (0.0..=1.0).contains(&v)))
}

fn weight_status(asset: &SpriteRig2DAsset, vertex: &SkinVertex2D) -> (String, [f32; 4]) {
    let sum: f64 = vertex.influences.iter().map(|w| f64::from(w.weight)).sum();
    let error = (sum - 1.0).abs();
    let invalid = error > 0.01 || vertex.influences.iter().enumerate().any(|(i, w)| {
        !w.weight.is_finite() || w.weight < 0.0 || if w.weight == 0.0 { w.joint_id != 0 } else {
            w.joint_id == 0 || !asset.skeleton.joints.iter().any(|j| j.id == w.joint_id)
                || vertex.influences[..i].iter().any(|p| p.weight > 0.0 && p.joint_id == w.joint_id)
        }
    });
    if invalid { (format!("✖ Σ {sum:.3} Invalid"), pk::ERR) }
    else if error > 0.0001 { (format!("Σ {sum:.3} (auto-norm)"), pk::INFO) }
    else { (format!("✓ Σ {sum:.3}"), pk::OK) }
}

fn column(tree: &mut UiTree, parent: UiNodeId, id: &str, width: f32, gap: f32) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(width), direction: FlexDir::Column, gap, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, node);
    node
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, width: f32) -> UiNodeId {
    let node = kit::row(tree, id, 24.0, 4.0, [0.0; 2]);
    tree.set_style(node, UiStyle { width: Some(width), ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
    node
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    let node = kit::text(tree, id, text, 11.0, color, FontKind::Sans, Some(width));
    tree.add_child(parent, node);
}

fn action(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    let node = button(tree, state, parent, id, text, color);
    let focused = state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(id);
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { width: Some(width), flex_shrink: 0.0, border_width: if focused { 1.0 } else { style.border_width },
        border_color: if focused { pk::HI } else { style.border_color }, ..style });
}

pub(crate) fn labeled_toggle(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, checked: bool, width: f32) {
    let focused = state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(id);
    let hovered = state.hovered == id;
    let toggle = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed: false }, UiStyle {
        direction: FlexDir::Row, width: Some(width), height: Some(22.0), align_items: Some(Align::Center), gap: 2.0, pad: Some([2.0, 0.0, 2.0, 0.0]),
        flex_shrink: 0.0, clip_children: true, border_width: 1.0, border_color: if focused { pk::HI } else { crate::inspector_style::OUTLINE },
        fill_color: if hovered { crate::inspector_style::HEADER_HOVER } else { crate::inspector_style::INPUT }, corner_radius: 2.0, ..Default::default()
    });
    tree.get_mut(toggle).unwrap().accessible_label = Some(format!("{text} {}", if checked { "on" } else { "off" }));
    let mark = crate::insp_widgets::checkbox_control(tree, &format!("{id}::box"), checked, true);
    let node = tree.get_mut(mark).unwrap();
    node.kind = WidgetKind::Panel;
    node.style.hit_test_transparent = true;
    let caption = kit::text_grow(tree, format!("{id}::lbl"), text, 11.0, pk::TEXT, FontKind::Sans);
    tree.get_mut(caption).unwrap().style.hit_test_transparent = true;
    tree.add_child(toggle, mark);
    tree.add_child(toggle, caption);
    tree.add_child(parent, toggle);
}

fn text_input(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, name: &str, value: &str, width: f32) {
    let caption = if width < 110.0 { 38.0 } else { 55.0 };
    label(tree, parent, &format!("{id}::label"), name, pk::MUTED, caption);
    field(tree, state, parent, id, (width - caption - 4.0).max(22.0), value);
}

fn wrapped(tree: &mut UiTree, parent: UiNodeId, id: &str, message: &str, color: [f32; 4], width: f32) {
    crate::canvas_binding_ui::wrapped_label(tree, parent, id, message, color, width);
}

pub(crate) fn asset(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { absolute_pos: Some([7.0, 5.0 - state.insp_scroll]), width: Some(w - 14.0), direction: FlexDir::Column, gap: 4.0, ..Default::default() });
    tree.add_child(root, content);
    let width = (w - 14.0).max(120.0);
    let panel = column(tree, content, "AssetInsp_SpriteRig2D", width, 4.0);
    let title = path.file_name().unwrap_or_default().to_string_lossy();
    let meta = actions::identity(state, path);
    let Some(draft) = meta.as_ref().and_then(|m| state.skin2d.drafts.get(&m.guid)) else {
        label(tree, panel, "AssetInsp_SpriteRig2D::title", &title, pk::HI, width);
        wrapped(tree, panel, "AssetInsp_SpriteRig2D::error", "Rig sidecar is missing or invalid", pk::ERR, width);
        return root;
    };
    let doc = match draft {
        Ok(doc) => doc,
        Err(error) => { wrapped(tree, panel, "AssetInsp_SpriteRig2D::error", &error.to_string(), pk::ERR, width); return root; }
    };
    label(tree, panel, "AssetInsp_SpriteRig2D::title", &format!("{} · {title}", if doc.dirty() { "Rig *" } else { "Rig" }), pk::HI, width);
    let toolbar = row(tree, panel, "RigAssetToolbar", width);
    let tiny = w < 240.0;
    for (id, caption, compact, span) in [
        ("Btn_RigValidate", "Validate Rig", "Validate", 58.0),
        ("Btn_RigNormalizeWeights", "Normalize Weights", "Normalize", 72.0),
        ("Btn_RigSave", "Save", "Save", 40.0),
    ] {
        action(tree, state, toolbar, id, if tiny { compact } else { caption }, pk::HI, if !tiny && id != "Btn_RigSave" { span + 32.0 } else { span });
    }
    if let Some(result) = &doc.result {
        let (text, color) = match result { Ok(text) => (text.clone(), pk::OK), Err(error) => (error.to_string(), pk::ERR) };
        wrapped(tree, panel, "RigAssetToolbar::diagnostic", &text, color, width);
    }
    for (i, (id, heading)) in [("Fold_RigSource", "Reference Source"), ("Fold_RigJoints", "Joint Topology"), ("Fold_RigMesh", "Vertex Weights")].into_iter().enumerate() {
        action(tree, state, panel, id, &format!("{} {heading}", if doc.folds[i] { "▾" } else { "▸" }), pk::HI, width);
        if !doc.folds[i] { continue; }
        match i {
            0 => source(tree, state, panel, doc, width, tiny),
            1 => joints(tree, state, panel, doc, width, w),
            _ => mesh(tree, state, panel, doc, width, w),
        }
    }
    root
}

fn source(tree: &mut UiTree, state: &EditorState, panel: UiNodeId, doc: &Draft, width: f32, tiny: bool) {
    let mesh = &doc.history.value.mesh;
    let path = Path::new(&mesh.source_sprite_path).file_name().unwrap_or_default().to_string_lossy();
    let meta = crate::canvas_preview::resolve_sprite_source(state, Some(mesh.source_sprite_guid), &mesh.source_sprite_path)
        .and_then(|path| crate::canvas_preview::asset_meta(&path)).filter(|m| m.guid == mesh.source_sprite_guid);
    let slice = if mesh.source_sprite_slice_id == 0 { "Full Rect" } else {
        meta.as_ref().and_then(|m| m.sprite.slices.iter().find(|s| s.id == mesh.source_sprite_slice_id)).map_or("Missing slice", |s| s.name.as_str())
    };
    let name = if mesh.source_sprite_guid.is_zero() { "Unassigned".into() } else { format!("{path} / {slice} #{}", mesh.source_sprite_slice_id) };
    let source_row = if tiny { panel } else { row(tree, panel, "RigSource::row", width) };
    label(tree, source_row, "RigSource::label", "Source Slice", pk::MUTED, if tiny { width } else { 72.0 });
    action(tree, state, source_row, "Slot_RigSourceSprite", &short(&name, ((width - if tiny { 0.0 } else { 76.0 }) / 6.3) as usize), pk::TEXT, width - if tiny { 0.0 } else { 76.0 });
    let [w, h] = mesh.reference_size_px;
    let ppu = meta.map_or(100.0, |m| m.sprite.pixels_per_unit).max(1.0);
    wrapped(tree, panel, "RigSource::size", &format!("Reference Size: {w} × {h} px · {:.3} × {:.3} u", w as f32 / ppu, h as f32 / ppu), pk::MUTED, width);
    let grid = row(tree, panel, "RigSource::grid", width);
    label(tree, grid, "RigSource::cols", "Cols", pk::MUTED, 23.0);
    field(tree, state, grid, "Input_RigGridX", 27.0, &doc.cells[0].to_string());
    label(tree, grid, "RigSource::rows", "Rows", pk::MUTED, 29.0);
    field(tree, state, grid, "Input_RigGridY", 27.0, &doc.cells[1].to_string());
    action(tree, state, grid, "Btn_RigResetQuadMesh", if tiny { "Reset" } else { "Reset Quad…" }, pk::INFO, if tiny { 48.0 } else { 86.0 });
}

fn joints(tree: &mut UiTree, state: &EditorState, panel: UiNodeId, doc: &Draft, width: f32, w: f32) {
    let skeleton = &doc.history.value.skeleton;
    let fault = doc.result.as_ref().and_then(|r| r.as_ref().err()).and_then(SpriteRigError::joint_id);
    let header = row(tree, panel, "RigJoints::header", width);
    label(tree, header, "RigJoints::count", &format!("Joints: {} / 64 · next #{}", skeleton.joints.len(), skeleton.next_joint_id), pk::MUTED, width - 72.0);
    action(tree, state, header, "Btn_RigAddJoint", "+ Add Joint", pk::INFO, 68.0);
    for joint in &skeleton.joints {
        let id = joint.id;
        let item = column(tree, panel, &format!("RigJoint_{id}"), width, 2.0);
        if fault == Some(id) && let Some(Err(error)) = &doc.result { wrapped(tree, item, "RigJoint::diagnostic", &error.to_string(), pk::ERR, width); }
        let name = row(tree, item, "RigJoint::name", width);
        label(tree, name, "RigJoint::id", &format!("#{id}"), if fault == Some(id) { pk::ERR } else { pk::INFO }, 40.0);
        field(tree, state, name, &format!("Input_RigJointName_{id}"), width - 88.0, &joint.name);
        action(tree, state, name, &format!("Btn_RigDelJoint_{id}"), "×", pk::MUTED, 40.0);
        let parent = if w < 240.0 { item } else { row(tree, item, "RigJoint::parent", width) };
        label(tree, parent, "RigJoint::parentLabel", "Parent", pk::MUTED, if w < 240.0 { width } else { 55.0 });
        let value = joint.parent_id.map_or_else(|| "None (Root)".into(), |p| skeleton.joints.iter().find(|j| j.id == p).map_or_else(|| format!("#{p} Missing"), |j| format!("#{p} {}", j.name)));
        action(tree, state, parent, &format!("Pick_RigJointParent_{id}"), &short(&value, 23), pk::TEXT, width - if w < 240.0 { 0.0 } else { 59.0 });
        let values = pose_values(joint.bind_pose);
        for (start, end) in if w < 240.0 { vec![(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)] } else { vec![(0, 2), (2, 3), (3, 5)] } {
            let line = row(tree, item, "RigJoint::pose", width);
            let span = if end - start == 2 { (width - 4.0) * 0.5 } else { width };
            let names = [("PosX", "Pos X"), ("PosY", "Pos Y"), ("Rot", "Rot Z"), ("ScaleX", "Scale X"), ("ScaleY", "Scale Y")];
            for n in start..end {
                let (key, caption) = names[n];
                text_input(tree, state, line, &format!("Input_RigBind{key}_{id}"), caption, &format!("{:.3}", values[n]), span);
            }
        }
    }
}

fn mesh(tree: &mut UiTree, state: &EditorState, panel: UiNodeId, doc: &Draft, width: f32, w: f32) {
    let pages = doc.pages();
    let page = doc.page.min(pages - 1);
    let bar = row(tree, panel, "RigMesh::pager", width);
    action(tree, state, bar, "Btn_RigMeshPrevPage", "‹", pk::TEXT, 22.0);
    label(tree, bar, "RigMesh::page", &format!("{}/{}", page + 1, pages), pk::MUTED, 36.0);
    action(tree, state, bar, "Btn_RigMeshNextPage", "›", pk::TEXT, 22.0);
    labeled_toggle(tree, state, bar, "Chk_RigInvalidOnly", "Invalid Only", doc.invalid_only, 88.0);
    let invalid = doc.result.as_ref().and_then(|r| r.as_ref().err()).and_then(SpriteRigError::vertex_index);
    for (v, vertex) in doc.vertices().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
        let item = column(tree, panel, &format!("RigVertex_{v}"), width, 2.0);
        let (mut text, mut color) = weight_status(&doc.history.value, vertex);
        if vertex_geometry_invalid(&doc.history.value, vertex) { text.push_str(" · Invalid geometry"); color = pk::ERR; }
        label(tree, item, "RigVertex::sum", &format!("V{v} · {text}"), if invalid == Some(v) { pk::ERR } else { color }, width);
        if invalid == Some(v) && let Some(Err(error)) = &doc.result { wrapped(tree, item, "RigVertex::diagnostic", &error.to_string(), pk::ERR, width); }
        let paired = (w >= 240.0).then(|| row(tree, item, "RigVertex::position", width));
        for (axis, n) in ["X", "Y"].into_iter().zip(vertex.pos_px) {
            let pos = paired.unwrap_or_else(|| row(tree, item, "RigVertex::position", width));
            text_input(tree, state, pos, &format!("Input_VtxPos{axis}_{v}"), axis, &format!("{n:.3}"), if paired.is_some() { (width - 4.0) * 0.5 } else { width });
        }
        for (k, influence) in vertex.influences.iter().enumerate() {
            let span = if w >= 320.0 { (width - 4.0) * 0.5 } else { width };
            let group = if w < 240.0 { item } else if k % 2 == 1 && w >= 320.0 {
                tree.get(item).unwrap().children.last().copied().unwrap()
            } else { row(tree, item, "RigVertex::influences", width) };
            let id = influence.joint_id;
            let joint = doc.history.value.skeleton.joints.iter().find(|j| j.id == id);
            let caption = joint.map_or_else(|| if id == 0 { format!("{} · None", k + 1) } else { format!("{} · #{id} Missing", k + 1) }, |j| format!("{} · #{id} {}", k + 1, j.name));
            let pick_w = if w < 240.0 { width } else { span - 50.0 };
            action(tree, state, group, &format!("Pick_VtxJoint_{v}_{k}"), &short(&caption, (pick_w / 6.0) as usize), pk::TEXT, pick_w);
            field(tree, state, group, &format!("Input_VtxWeight_{v}_{k}"), if w < 240.0 { width } else { 42.0 }, &format!("{:.3}", influence.weight));
        }
    }
}

pub(crate) fn component(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, w: f32) {
    let Some(skin) = app.world.get::<SpriteSkin2D>(entity) else { return };
    let width = (w - 16.0).max(120.0);
    let folded = state.canvas_fields_folded.contains("Fold_SpriteSkin2D");
    let editable = crate::inspector_actions::components::edit_lock(state, entity).is_empty();
    let check_id = if editable { "Chk_Skin2dEnabled" } else { "Chk_Skin2dEnabled::readonly" };
    let check = crate::insp_widgets::component_header_checkable(tree, state, parent, "Fold_SpriteSkin2D", check_id, skin.enabled,
        Some((me_ui::icons::lucide::IMAGE, pk::IC_CANVAS)), "Sprite Skin 2D", !folded, "");
    if editable && state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(check_id) {
        let style = &mut tree.get_mut(check).unwrap().style;
        style.border_width = 1.0;
        style.border_color = pk::HI;
    }
    if folded { return; }
    let frame = column(tree, parent, "Skin2dComponent", w, 3.0);
    tree.set_style(frame, UiStyle { pad: Some([8.0, 2.0, 8.0, 4.0]), ..tree.get(frame).unwrap().style });
    let member = swap::mode(tree, state, app, frame, entity, width);
    if member {
        swap::member(tree, state, app, frame, entity, width);
        if let Some(sprite) = app.world.get::<SpriteRenderer>(entity) {
            wrapped(tree, frame, "Skin2d::sorting", &format!("Inherits SpriteRenderer ({}, Order {})", sprite.sorting_layer, sprite.order_in_layer), pk::MUTED, width);
        }
    } else { independent(tree, state, app, frame, entity, skin, width, w < 240.0); }
    crate::inspector_ik2d::skin_shortcut(tree, app, state, frame, entity, width);
    let views = if w < 240.0 { frame } else { row(tree, frame, "Skin2d::views", width) };
    let view_width = if views == frame { width } else { (width - 4.0) / 2.0 };
    labeled_toggle(tree, state, views, "Chk_Skin2dShowBones", "Show Bones", state.skin2d.show_bones, view_width);
    labeled_toggle(tree, state, views, "Chk_Skin2dShowWire", "Mesh Wire", state.skin2d.show_wire, view_width);
    if !member { brush::component(tree, app, state, frame, entity, width, w < 240.0); }
    if !state.is_playing { action(tree, state, frame, "RemoveComp_SpriteSkin2D", "Remove", pk::MUTED, width); }
}

fn independent(tree: &mut UiTree, state: &EditorState, app: &App, frame: UiNodeId, entity: Entity, skin: &SpriteSkin2D, width: f32, tiny: bool) {
    let assigned = skin.rig_guid.is_some() || !skin.rig_path.is_empty();
    let rig = if assigned { actions::resolved(app, skin) } else { None };
    let name = Path::new(&skin.rig_path).file_name().and_then(|name| name.to_str());
    let picker = if tiny { frame } else { row(tree, frame, "Skin2d::rigRow", width) };
    label(tree, picker, "Skin2d::rigLabel", "Rig Asset", pk::MUTED, if tiny { width } else { 50.0 });
    let value = if !assigned { "Unassigned" } else { name.unwrap_or(if rig.as_ref().is_some_and(Result::is_ok) { "Assigned" } else { "Unresolved" }) };
    let slot_width = if tiny { width } else if skin.rig_guid.is_some() { width - 160.0 } else { width - 54.0 };
    if state.is_playing { label(tree, picker, "Skin2d::RigValue", value, pk::MUTED, slot_width); }
    else {
        let id = "Slot_Skin2dRig";
        let open = state.open_menu == crate::state::OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
        let slot = crate::insp_widgets::picker_field(tree, state, id, None, value, open);
        let style = &mut tree.get_mut(slot).unwrap().style;
        style.width = Some(slot_width);
        style.flex_grow = 0.0;
        style.flex_shrink = 0.0;
        if !open && state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(id) { style.border_color = pk::HI; }
        tree.add_child(picker, slot);
    }
    if skin.rig_guid.is_some() {
        let buttons = if tiny { row(tree, frame, "Skin2d::rigActions", width) } else { picker };
        let button_width = if tiny { (width - 4.0) * 0.5 } else { 49.0 };
        action(tree, state, buttons, "Btn_Skin2dLocateRig", "Locate", pk::TEXT, button_width);
        action(tree, state, buttons, "Btn_Skin2dInspectRig", "Edit", pk::INFO, button_width);
    }

    if !skin.enabled { wrapped(tree, frame, "Skin2d::disabled", "Disabled · Static SpriteRenderer", pk::MUTED, width); }
    else if !assigned {
        if !state.is_playing { action(tree, state, frame, "Btn_Skin2dRepairRig", "Choose Rig Asset", pk::INFO, width); }
    } else if let Some(Err(error)) = &rig {
        let diagnostic = column(tree, frame, "Skin2d::fallbackCard", width, 3.0);
        tree.set_style(diagnostic, UiStyle { fill_color: crate::theme_ext::with_alpha(pk::ERR, 0.13), corner_radius: 3.0, ..tree.get(diagnostic).unwrap().style });
        wrapped(tree, diagnostic, "Skin2d::fallback", "Fallback: static SpriteRenderer", pk::ERR, width);
        let detail = match error {
            SpriteRigError::RigMissing { guid, hint } => {
                let mut detail = "RigMissing: Rig asset or sidecar is missing".to_owned();
                if let Some(guid) = guid { detail.push_str(&format!(" · GUID {guid}")); }
                if !hint.is_empty() { detail.push_str(&format!(" · {hint}")); }
                detail
            }
            _ => error.to_string(),
        };
        wrapped(tree, diagnostic, "Skin2d::detail", &detail, pk::ERR, width);
        if !state.is_playing { action(tree, state, diagnostic, "Btn_Skin2dRepairRig", if skin.rig_guid.is_some() { "Inspect & Normalize Rig" } else { "Choose Rig Asset" }, pk::INFO, width); }
    }
    let sprite = app.world.get::<SpriteRenderer>(entity);
    if let Some(sprite) = sprite {
        if skin.enabled && let Some(Ok(rig)) = rig {
            let a = rig.asset();
            wrapped(tree, frame, "Skin2d::ready", &format!("✓ Ready · {} Joints · {} Vertices · {} Triangles", a.skeleton.joints.len(), a.mesh.vertices.len(), a.mesh.indices.len() / 3), pk::OK, width);
        }
        wrapped(tree, frame, "Skin2d::sorting", &format!("Inherits SpriteRenderer ({}, Order {})", sprite.sorting_layer, sprite.order_in_layer), pk::MUTED, width);
        if skin.enabled && sprite.draw_mode != SpriteDrawMode::Simple {
            wrapped(tree, frame, "Skin2d::drawConflict", "⚠ Skinned mesh overrides Sliced/Tiled draw mode", pk::WARN, width);
            if !state.is_playing { action(tree, state, frame, "Btn_Skin2dSetSimpleMode", "Switch Draw Mode to Simple", pk::INFO, width); }
        }
    } else {
        wrapped(tree, frame, "Skin2d::missingRenderer", "⚠ SpriteRenderer required for skinning source & sorting", pk::WARN, width);
        if !state.is_playing { action(tree, state, frame, "Btn_Skin2dAddSpriteRenderer", "+ Add SpriteRenderer", pk::INFO, width); }
    }
}

#[cfg(test)]
#[path = "inspector_skin2d/skin2d_picker_entry_tests.rs"]
mod picker_entry_tests;
