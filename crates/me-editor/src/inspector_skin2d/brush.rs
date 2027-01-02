//! Scene input, transaction, and Inspector controls for Sprite Rig weight painting.
#[path = "brush_math.rs"]
mod math;
#[path = "brush_overlay.rs"]
mod overlay;

use super::*;
use crate::{controls_ctx::resolve_hit, menu_engine::{MenuEntry, item}, scene_skin2d_overlay as scene, state::{ActiveModal, FocusPanel, FocusedInput, OpenMenu}};
use math::{Settings, Vertex};
use me_asset::SpriteRigAssetIndex;
use me_base::{Mat4, Vec2, Vec3};
use me_render::sprite_skin::sprite_skin_bind_position;
use std::path::PathBuf;
use winit::keyboard::KeyCode;

pub(crate) use overlay::draw;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use overlay::weight_brush_probe;

#[derive(Default)]
pub(crate) struct Brush {
    rig: Option<(AssetGuid, PathBuf)>,
    joint: u32,
    settings: Settings,
    hover: Option<Vec2>,
    stroke: Option<Stroke>,
    feedback: Option<String>,
    cancelled: bool,
    focus: Option<&'static str>,
    detail_scroll: usize,
    detail_max: std::cell::Cell<usize>,
}

const CONTROLS: [&str; 6] = ["Btn_Skin2dPaintWeights", "Pick_Skin2dBrushJoint", "Btn_Skin2dBrushAdd", "Btn_Skin2dBrushSubtract", "Input_Skin2dBrushRadius", "Input_Skin2dBrushStrength"];

impl Brush {
    pub(crate) fn active(&self) -> bool { self.rig.is_some() }
    pub(crate) fn captured(&self) -> bool { self.stroke.is_some() }

    pub(crate) fn scroll_details(&mut self, lines: f32) {
        let step = -lines.signum() as isize;
        self.detail_scroll = self.detail_scroll.min(self.detail_max.get()).saturating_add_signed(step).min(self.detail_max.get());
    }

    pub(crate) fn cancel(&mut self) {
        self.hover = None;
        if self.stroke.take().is_some() {
            self.cancelled = true;
            self.feedback = Some("Stroke canceled".into());
        }
    }

    pub(crate) fn exit(&mut self) {
        self.cancel();
        self.rig = None;
        self.feedback = None;
        self.cancelled = false;
        self.detail_scroll = 0;
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Projection {
    origin: Vec2,
    x_axis: Vec2,
    y_axis: Vec2,
}

impl Projection {
    fn point(self, source: Vec2) -> Vec2 { self.origin + self.x_axis * source.x + self.y_axis * source.y }

    fn source(self, point: Vec2) -> Vec2 {
        let offset = point - self.origin;
        let det = self.x_axis.perp_dot(self.y_axis);
        Vec2::new(offset.perp_dot(self.y_axis) / det, self.x_axis.perp_dot(offset) / det)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    entity: Entity,
    guid: AssetGuid,
    joint: u32,
    projection: Projection,
}

struct Stroke {
    target: Target,
    settings: Settings,
    baseline: SpriteRig2DAsset,
    disk: String,
    points: Vec<Vec2>,
    vertices: Vec<Vertex>,
}

impl Stroke {
    fn extend(&mut self, point: Vec2) {
        let previous = self.points.last().copied().unwrap_or(point);
        if self.points.last() == Some(&point) { return; }
        for vertex in &mut self.vertices { vertex.extend(previous, point, self.target.joint, self.settings); }
        if let [.., a, b] = self.points.as_slice() {
            let [ab, bc] = [*b - *a, point - *b];
            if ab.perp_dot(bc) == 0.0 && ab.dot(bc) >= 0.0 { self.points.pop(); }
        }
        self.points.push(point);
    }
}

fn bound_skin<'a>(state: &EditorState, app: &'a App) -> Result<(Entity, &'a SpriteSkin2D), String> {
    if state.is_playing { return Err("Paint Weights requires Edit Mode".into()); }
    if !state.scene_is_2d { return Err("Open Scene 2D to paint weights".into()); }
    let entity = state.selected.ok_or("Select one Sprite Skin 2D entity")?;
    if !EditorState::is_entity_active(app, entity) || state.hidden_entities.contains(&entity.to_bits()) || state.locked_entities.contains(&entity.to_bits()) {
        return Err("Selected Sprite Skin 2D is inactive, hidden or locked".into());
    }
    let skin = app.world.get::<SpriteSkin2D>(entity).filter(|skin| skin.enabled).ok_or("Enable Sprite Skin 2D")?;
    Ok((entity, skin))
}

fn target<'a>(state: &'a EditorState, app: &App, view: UiRect) -> Result<(Target, &'a Draft), String> {
    let brush = &state.skin2d.brush;
    let (entity, skin) = bound_skin(state, app)?;
    let (guid, _) = brush.rig.as_ref().filter(|(guid, _)| Some(*guid) == skin.rig_guid).ok_or("Selected Sprite Skin 2D has a different Rig")?;
    let doc = state.skin2d.drafts.get(guid).ok_or("Rig draft is unavailable")?.as_ref().map_err(ToString::to_string)?;
    let rig = &doc.history.value;
    doc.validate().map_err(ToString::to_string)?;
    if !rig.skeleton.joints.iter().any(|joint| joint.id == brush.joint) { return Err("Select a valid joint".into()); }
    let sprite = app.world.get::<SpriteRenderer>(entity).filter(|sprite| sprite.enabled).ok_or("Assign a valid Sprite")?;
    let pose = crate::timeline_2d_actions::pose(state, app);
    let reference = scene::sprite_reference(pose.as_ref(), entity, sprite);
    let texture = scene::lookup_texture(state, &reference).ok_or("Assign a valid Sprite")?;
    let model = crate::lighting_2d_actions::transform(&app.world, entity).ok_or("Entity transform is unavailable")?;
    let flip = Vec3::new(if sprite.flip_x { -1.0 } else { 1.0 }, if sprite.flip_y { -1.0 } else { 1.0 }, 1.0);
    let model = model * Mat4::from_scale(flip);
    let bind = |point| sprite_skin_bind_position(texture, rig.mesh.reference_size_px, point);
    let bind_origin = bind(Vec2::ZERO);
    let origin = Vec2::new(view.x, view.y) + scene::project(state, [view.width, view.height], model.transform_point3(bind_origin));
    let axis = |point| {
        let world = model.transform_vector3(bind(point) - bind_origin);
        Vec2::new(world.x, -world.y) * scene::project_scale(state, view.height)
    };
    let projection = Projection { origin, x_axis: axis(Vec2::X), y_axis: axis(Vec2::Y) };
    let det = projection.x_axis.perp_dot(projection.y_axis);
    if !origin.is_finite() || !det.is_finite() || det == 0.0 {
        return Err("Cannot project brush · check Sprite transform".into());
    }
    Ok((Target { entity, guid: *guid, joint: brush.joint, projection }, doc))
}

fn view_hit(tree: &UiTree, cursor: [f32; 2], state: &EditorState) -> Option<UiRect> {
    if state.active_modal != ActiveModal::None || state.open_menu != OpenMenu::None || state.tools.frame_dbg.frozen(0) || state.game_capture_owned() || state.code.debugger.paused.is_some() { return None; }
    let hit = tree.hit_test(cursor[0], cursor[1])?;
    let (name, _) = resolve_hit(tree, hit)?;
    let scene = name == "scene_view" || scene::handle_id(&name).is_some() || name.starts_with("P2Handle_");
    scene.then(|| crate::workspace::find_rect(tree, "scene_view")).flatten().filter(|rect| rect.contains(cursor[0], cursor[1]))
}

pub(crate) fn motion(state: &mut EditorState, app: &App, tree: Option<&UiTree>, cursor: [f32; 2], update: bool) {
    if !state.skin2d.brush.active() { return; }
    let next = tree.and_then(|tree| view_hit(tree, cursor, state)).and_then(|view| target(state, app, view).ok().map(|(target, _)| target));
    let brush = &mut state.skin2d.brush;
    let Some(target) = next else { brush.cancel(); return; };
    let source = target.projection.source(Vec2::from_array(cursor));
    if !source.is_finite() || brush.stroke.as_ref().is_some_and(|stroke| stroke.target != target) { brush.cancel(); return; }
    if !update && brush.hover.is_some() && !brush.captured() { brush.hover = Some(source); }
    if update {
        brush.hover = Some(source);
        brush.cancelled = false;
        if let Some(stroke) = &mut brush.stroke { stroke.extend(source); }
    }
}

pub(crate) fn press(state: &mut EditorState, app: &mut App, tree: &UiTree, cursor: [f32; 2]) -> bool {
    let Some((guid, _)) = &state.skin2d.brush.rig else { return false; };
    if !bound_skin(state, app).is_ok_and(|(_, skin)| skin.rig_guid == Some(*guid)) { return false; }
    let Some(view) = view_hit(tree, cursor, state) else { return false; };
    crate::keyboard::finish_text_focus(state, app);
    state.ime_preedit.clear();
    state.focus_panel = FocusPanel::Scene;
    state.skin2d.brush.cancel();
    let stroke = (|| {
        let (target, doc) = target(state, app, view)?;
        let source = target.projection.source(Vec2::from_array(cursor));
        if !source.is_finite() { return Err("Binding pose projection is non-invertible".into()); }
        let (_, path) = state.skin2d.brush.rig.as_ref().unwrap();
        check_disk(state, target.guid, path, &doc.disk)?;
        let baseline = doc.history.value.clone();
        let vertices = baseline.mesh.vertices.iter().enumerate().map(|(index, vertex)| Vertex::new(index, vertex)).collect();
        let mut stroke = Stroke { target, settings: state.skin2d.brush.settings, baseline, disk: doc.disk.clone(), points: Vec::new(), vertices };
        stroke.extend(source);
        Ok(stroke)
    })();
    let brush = &mut state.skin2d.brush;
    brush.cancelled = false;
    match stroke {
        Ok(stroke) => { brush.stroke = Some(stroke); brush.feedback = None; }
        Err(error) => brush.feedback = Some(error),
    }
    true
}

fn check_disk(state: &EditorState, guid: AssetGuid, path: &Path, disk: &str) -> Result<(), String> {
    let reload = "Rig changed on disk. Reload the Rig before painting or saving.";
    if !actions::identity(state, path).is_some_and(|meta| meta.guid == guid) { return Err(reload.into()); }
    SpriteRig2DAsset::check_draft_snapshot(path, disk).map_err(|error| error.to_string())
}

pub(crate) fn release(state: &mut EditorState, app: &App, tree: &UiTree, cursor: [f32; 2]) {
    if !state.skin2d.brush.captured() { return; }
    motion(state, app, Some(tree), cursor, true);
    let Some(stroke) = state.skin2d.brush.stroke.take() else { return; };
    let result = (|| {
        let (guid, path) = state.skin2d.brush.rig.as_ref().unwrap();
        check_disk(state, *guid, path, &stroke.disk)?;
        let doc = state.skin2d.drafts.get_mut(guid).and_then(|doc| doc.as_mut().ok()).ok_or("Rig draft is unavailable")?;
        if doc.disk != stroke.disk || doc.history.value != stroke.baseline { return Err("Rig draft changed during the stroke".into()); }

        let changed = stroke.vertices.iter().filter(|vertex| vertex.changed).count();
        if changed == 0 { return Ok("No weights changed".to_owned()); }
        let mut candidate = stroke.baseline;
        for vertex in stroke.vertices.into_iter().filter(|vertex| vertex.changed) { candidate.mesh.vertices[vertex.index].influences = vertex.after; }
        candidate.validate().map_err(|error| error.to_string())?;
        let before = std::mem::replace(&mut doc.history.value, candidate);
        doc.history.checkpoint(before);
        doc.validation.take();
        doc.result = None;
        Ok(format!("{changed} vertices changed"))
    })();
    state.skin2d.brush.feedback = Some(result.unwrap_or_else(|error: String| error));
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: KeyCode, ctrl: bool) -> bool {
    if !state.skin2d.brush.active() || state.focus_panel != FocusPanel::Scene || state.open_menu != OpenMenu::None || state.focused_input != FocusedInput::None { return false; }
    if code == KeyCode::Escape && !ctrl {
        if state.skin2d.brush.captured() { state.skin2d.brush.cancel(); }
        else { state.skin2d.brush.exit(); }
        return true;
    }
    if !ctrl || !matches!(code, KeyCode::KeyZ | KeyCode::KeyY | KeyCode::KeyS) { return false; }
    let Some((guid, path)) = state.skin2d.brush.rig.clone() else { return false; };
    if !state.selected.and_then(|entity| app.world.get::<SpriteSkin2D>(entity)).is_some_and(|skin| skin.rig_guid == Some(guid)) { return false; }
    state.skin2d.brush.cancel();
    if state.is_playing { return true; }
    if code == KeyCode::KeyS {
        let result = actions::save_guid(state, guid, &path);
        if result.is_ok() { refresh_rigs(state, app); }
        state.skin2d.brush.feedback = Some(result.map_or_else(|error| error.to_string(), |()| "Rig saved".into()));
    } else if let Some(Ok(doc)) = state.skin2d.drafts.get_mut(&guid) {
        actions::step_doc(doc, code == KeyCode::KeyY);
        state.skin2d.brush.feedback = None;
    }
    state.skin2d.brush.cancelled = false;
    true
}

fn activate(state: &mut EditorState, app: &App) -> Result<(), String> {
    let (_, skin) = bound_skin(state, app)?;
    let guid = skin.rig_guid.ok_or("Assign a Sprite Rig")?;
    let index = SpriteRigAssetIndex::scan(&state.project_root).map_err(|error| error.to_string())?;
    let source = index.resolve(guid, &skin.rig_path).map_err(|error| error.to_string())?;
    actions::load_draft(state, guid, &source.path);
    let doc = state.skin2d.drafts.get(&guid).and_then(|draft| draft.as_ref().ok());
    let previous = state.skin2d.brush.joint;
    let joint = doc.and_then(|doc| {
        let joints = &doc.history.value.skeleton.joints;
        let selected = state.skin2d.bone.filter(|(entity, _)| Some(*entity) == state.selected).map(|(_, id)| id);
        selected.filter(|id| joints.iter().any(|joint| joint.id == *id))
            .or_else(|| joints.iter().find(|joint| joint.id == previous).map(|joint| joint.id))
            .or_else(|| joints.first().map(|joint| joint.id))
    }).unwrap_or(0);
    crate::tile_palette::deactivate_tool(state, "Tool changed");
    state.set_rect_tool(false);
    state.skin2d.brush.rig = Some((guid, source.path.clone()));
    state.skin2d.brush.joint = joint;
    state.skin2d.brush.feedback = None;
    state.skin2d.brush.cancelled = false;
    state.focus_panel = FocusPanel::Scene;
    Ok(())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &App) -> bool {
    if let Some(&id) = CONTROLS.iter().find(|&&id| id == name) { state.skin2d.brush.focus = Some(id); }
    match name {
        "Btn_Skin2dPaintWeights" => {
            let active_here = state.skin2d.brush.rig.as_ref().is_some_and(|(guid, _)| {
                bound_skin(state, app).is_ok_and(|(_, skin)| skin.rig_guid == Some(*guid))
            });
            if active_here { state.skin2d.brush.exit(); }
            else if let Err(error) = activate(state, app) { state.skin2d.brush.feedback = Some(error); }
        }
        "Input_Skin2dBrushRadius" | "Input_Skin2dBrushStrength" => {
            state.skin2d.brush.cancel();
            let settings = state.skin2d.brush.settings;
            let value = if name.ends_with("Radius") { settings.radius } else { settings.strength * 100.0 };
            state.focus_panel = FocusPanel::Inspector;
            state.focused_input = FocusedInput::InspectorCanvas;
            state.numeric_field = Some(name.into());
            state.numeric_draft = value.to_string();
            state.canvas_replace_draft = true;
        }
        "Pick_Skin2dBrushJoint" => { state.skin2d.brush.cancel(); actions::open(state, name); }
        "Btn_Skin2dBrushMode" | "Btn_Skin2dBrushAdd" | "Btn_Skin2dBrushSubtract" => {
            state.skin2d.brush.cancel();
            state.skin2d.brush.settings.remove = name == "Btn_Skin2dBrushSubtract" || (name == "Btn_Skin2dBrushMode" && !state.skin2d.brush.settings.remove);
        }
        _ if let Some(id) = name.strip_prefix("Skin2dBrushJoint_").and_then(|id| id.parse().ok()) => {
            state.skin2d.brush.cancel();
            state.skin2d.brush.joint = id;
            state.close_menus();
        }
        _ => return false,
    }
    true
}

pub(super) fn tab_stop(name: &str, kind: &WidgetKind) -> bool {
    CONTROLS.contains(&name) && (name.starts_with("Input_") || matches!(kind, WidgetKind::Button { .. }))
}

pub(crate) fn inspector_key(code: KeyCode, reverse: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.focus_panel != FocusPanel::Inspector || state.skin2d.inspect_asset || state.open_menu != OpenMenu::None { return false; }
    let current = state.skin2d.brush.focus;
    if code == KeyCode::Tab {
        if state.focused_input != FocusedInput::None && !state.numeric_field.as_deref().is_some_and(|name| name.starts_with("Input_Skin2dBrush")) { return false; }
        let next = {
            let fields = state.skin2d.tab_fields.borrow();
            let controls: Vec<_> = CONTROLS.iter().filter_map(|&id| fields.iter().find(|(name, _)| name == id).map(|(_, rect)| (id, *rect))).collect();
            if controls.is_empty() { return false; }
            let last = controls.len() - 1;
            let index = controls.iter().position(|(id, _)| Some(*id) == current);
            controls[index.map_or(if reverse { last } else { 0 }, |i| (i + if reverse { last } else { 1 }) % controls.len())]
        };
        crate::inspector_2d_actions::commit_field(state, app);
        state.skin2d.brush.focus = Some(next.0);
        if let Some(body) = state.skin2d.tab_body.get() {
            let rect = next.1;
            let delta = if rect.y < body.y { rect.y - body.y } else { (rect.y + rect.height - body.y - body.height).max(0.0) };
            state.insp_scroll = (state.insp_scroll + delta).max(0.0);
        }
        if next.0.starts_with("Input_") { command(next.0, state, app); }
        return true;
    }
    if matches!(code, KeyCode::Space | KeyCode::Enter) && state.focused_input == FocusedInput::None && let Some(id) = current {
        let visible = state.skin2d.tab_fields.borrow().iter().any(|(name, _)| name == id);
        return visible && command(id, state, app);
    }
    false
}

pub(super) fn joint_entries(state: &EditorState) -> Option<Vec<MenuEntry>> {
    let (guid, _) = state.skin2d.brush.rig.as_ref()?;
    let doc = state.skin2d.drafts.get(guid)?.as_ref().ok()?;
    Some(doc.history.value.skeleton.joints.iter().map(|joint| item(format!("Skin2dBrushJoint_{}", joint.id), None, format!("{} (#{})", joint.name, joint.id), "")).collect())
}

pub(super) fn commit_field(state: &mut EditorState, name: &str) -> bool {
    if !matches!(name, "Input_Skin2dBrushRadius" | "Input_Skin2dBrushStrength") { return false; }
    if state.is_playing { return true; }
    if let Ok(value) = state.numeric_draft.trim().parse::<f32>() && value.is_finite() {
        let brush = &mut state.skin2d.brush;
        brush.cancel();
        if name.ends_with("Radius") { brush.settings.radius = value.round().clamp(1.0, 256.0); }
        else { brush.settings.strength = value.clamp(0.0, 100.0) / 100.0; }
    }
    true
}

pub(super) fn component(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32, narrow: bool) {
    let brush = &state.skin2d.brush;
    let active = brush.rig.as_ref().is_some_and(|(guid, _)| app.world.get::<SpriteSkin2D>(entity).is_some_and(|skin| skin.rig_guid == Some(*guid)));
    let reason = if active {
        target(state, app, UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 }).err()
    } else {
        bound_skin(state, app).and_then(|(entity, skin)| {
            let loaded = actions::resolved(app, skin).ok_or("Assign a valid Rig")?.map_err(|error| error.to_string())?;
            let sprite = app.world.get::<SpriteRenderer>(entity).filter(|sprite| sprite.enabled).ok_or("Assign a valid Sprite")?;
            let pose = crate::timeline_2d_actions::pose(state, app);
            scene::lookup_texture(state, &scene::sprite_reference(pose.as_ref(), entity, sprite)).ok_or("Assign a valid Sprite")?;
            if loaded.asset().skeleton.joints.is_empty() { return Err("No valid joints in Rig".into()); }
            Ok(())
        }).err()
    };
    if let Some(reason) = reason {
        let entry = kit::text(tree, "Btn_Skin2dPaintWeights", "Paint Weights", 11.0, pk::MUTED, FontKind::Sans, Some(width));
        tree.set_style(entry, UiStyle { height: Some(20.0), hit_test_transparent: true, ..tree.get(entry).unwrap().style });
        tree.add_child(parent, entry);
        wrapped(tree, parent, "Skin2d::brushDisabled", &reason, pk::ERR, width);
        return;
    }
    let button = |tree: &mut UiTree, parent: UiNodeId, id: &'static str, text: &str, color: [f32; 4], width: f32| {
        action(tree, state, parent, id, text, color, width);
        if state.focus_panel == FocusPanel::Inspector && brush.focus == Some(id)
            && let Some(node) = tree.get(parent).and_then(|parent| parent.children.last()).copied() {
            tree.set_style(node, UiStyle { border_color: pk::HI, border_width: 1.0, ..tree.get(node).unwrap().style });
        }
    };
    button(tree, parent, "Btn_Skin2dPaintWeights", if active { "Exit Paint Weights" } else { "Paint Weights" }, if active { pk::HI } else { pk::INFO }, width);
    if !active {
        if let Some(feedback) = &brush.feedback { wrapped(tree, parent, "Skin2d::brushFeedback", feedback, pk::WARN, width); }
        return;
    }
    let doc = brush.rig.as_ref().and_then(|(guid, _)| state.skin2d.drafts.get(guid)).and_then(|doc| doc.as_ref().ok());
    let joint = doc.and_then(|doc| doc.history.value.skeleton.joints.iter().find(|joint| joint.id == brush.joint));
    let title = joint.map_or_else(|| "Choose joint".into(), |joint| {
        let suffix = format!(" (#{})", joint.id);
        let full = format!("{}{suffix}", joint.name);
        if kit::measure(&full, 11.0, FontKind::Sans) <= width - 12.0 { return full; }
        let max = ((width - 12.0 - kit::measure(&suffix, 11.0, FontKind::Sans)) / 10.0).max(1.0) as usize;
        format!("{}{suffix}", short(&joint.name, max))
    });
    button(tree, parent, "Pick_Skin2dBrushJoint", &title, pk::TEXT, width);
    let modes = row(tree, parent, "Skin2d::brushModes", width);
    let half = (width - 4.0) * 0.5;
    button(tree, modes, "Btn_Skin2dBrushAdd", if brush.settings.remove { "Add" } else { "✓ Add" }, pk::TEXT, half);
    button(tree, modes, "Btn_Skin2dBrushSubtract", if brush.settings.remove { "✓ Subtract" } else { "Subtract" }, pk::TEXT, half);
    let parameters = if narrow { parent } else { row(tree, parent, "Skin2d::brushParameters", width) };
    let span = if narrow { width } else { half };
    for (name, title, value) in [
        ("Input_Skin2dBrushRadius", "Radius (px)", brush.settings.radius),
        ("Input_Skin2dBrushStrength", "Strength (%)", brush.settings.strength * 100.0),
    ] {
        let line = row(tree, parameters, &format!("Skin2d::{name}"), span);
        label(tree, line, &format!("Skin2d::{name}Label"), title, pk::MUTED, span * 0.62);
        field(tree, state, line, name, span * 0.38 - 4.0, &value.to_string());
    }
    if let Some(feedback) = &brush.feedback {
        wrapped(tree, parent, "Skin2d::brushFeedback", feedback, pk::TEXT, width);
    }
}
