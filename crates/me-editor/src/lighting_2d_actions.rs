//! Transactional 2D light authoring and shared Inspector/mixer input.

use crate::canvas_ops::{edit_components, next_sibling};
use crate::inspector_actions::components;
use crate::menu_engine::{MenuEntry, item, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_base::{Mat3, Mat4, Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_render::{Light2D, Light2DKind, LightMode2D, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D, SpriteRenderer, SORTING_LAYERS_2D};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawn, CanvasSpawnParent};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::icons::lucide as ic;

mod fields;
pub(crate) use fields::{NumberDrag, SliderBefore2D, apply_color, begin_number_drag, commit_field, finish_slider, focus_field, hex, input_id, slider};

pub(crate) const LIGHT_LAYER_PICKER: &str = "Drop_Light2dLayers";
pub(crate) const SHADOW_LAYER_PICKER: &str = "Drop_Shadow2dLayers";
pub(crate) const SHAPES: [&str; 4] = ["Rect", "Sprite Bounds", "Polygon", "Tilemap Solid Cells"];
pub(crate) const UNIT_BOX: [[f32; 2]; 4] = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];

pub(crate) fn component_entries(world: &World, entity: Option<Entity>) -> [MenuEntry; 2] {
    let entry = |id, icon, label, exists| item_ex(id, Some(icon), label, if exists { "Already added" } else { "" }, entity.is_some() && !exists, false);
    [
        entry("AddComp_Light2D", ic::LIGHTBULB, "Light 2D", entity.is_some_and(|e| world.get::<Light2D>(e).is_some())),
        entry("AddComp_ShadowCaster2D", ic::SQUARE, "Shadow Caster 2D", entity.is_some_and(|e| world.get::<ShadowCaster2D>(e).is_some())),
    ]
}

pub(crate) const MAX_LIGHT_INTENSITY: f32 = 64.0;

pub(crate) fn lights(world: &World) -> impl Iterator<Item = (Entity, &Light2D)> {
    world.archetypes().iter().flat_map(|arch| arch.entities()).filter_map(|e| Some((e.id(), world.get::<Light2D>(e.id())?)))
}

pub(crate) fn active(app: &App, entity: Entity, light: &Light2D) -> bool {
    light.enabled && light.validate().is_ok() && EditorState::is_entity_active(app, entity)
}

pub(crate) fn light_icon(kind: Light2DKind) -> (char, [f32; 4]) {
    use crate::theme_ext::pk;
    match kind {
        Light2DKind::Global => (ic::GLOBE, crate::theme_ext::hex(0x38BDF8)),
        Light2DKind::Point => (ic::LIGHTBULB, pk::IC_LIGHT),
        Light2DKind::Spot => (ic::SUN, crate::theme_ext::hex(0xFBBF24)),
        Light2DKind::Freeform => (ic::HEXAGON, crate::theme_ext::hex(0xA78BFA)),
    }
}

pub(crate) fn xy_scale(matrix: Mat4) -> f32 {
    matrix.x_axis.truncate().truncate().length().max(matrix.y_axis.truncate().truncate().length())
}

pub(crate) fn shape_index(shape: &ShadowShape2D) -> usize {
    match shape { ShadowShape2D::Rect { .. } => 0, ShadowShape2D::SpriteBounds => 1, ShadowShape2D::Polygon { .. } => 2, ShadowShape2D::TilemapSolidCells => 3 }
}

pub(crate) fn corners(size: [f32; 2], offset: [f32; 2]) -> [[f32; 2]; 4] {
    UNIT_BOX.map(|p| (Vec2::from_array(p) * Vec2::from_array(size) + Vec2::from_array(offset)).to_array())
}

pub(crate) use crate::lighting_2d_geometry::sprite_bounds;

pub(crate) fn mask_from_bits(bits: u8) -> SortingLayerMask2D {
    if bits == 31 { return SortingLayerMask2D::All; }
    SortingLayerMask2D::Layers(SORTING_LAYERS_2D.iter().enumerate().filter(|(i, _)| bits & (1 << i) != 0).map(|(_, (name, _))| (*name).into()).collect())
}

fn layer_choice(id: &str) -> Option<(&'static str, usize, bool)> {
    let (picker, suffix) = if let Some(suffix) = id.strip_prefix("Chk_Light2dLayer_") {
        (LIGHT_LAYER_PICKER, suffix)
    } else {
        (SHADOW_LAYER_PICKER, id.strip_prefix("Chk_Shadow2dLayer_")?)
    };
    let (suffix, inline) = suffix.strip_prefix("Inline_").map_or((suffix, false), |index| (index, true));
    let index = suffix.parse::<usize>().ok()?;
    (index < SORTING_LAYERS_2D.len()).then_some((picker, index, inline))
}

pub(crate) fn layer_picker_anchor(id: &str) -> Option<&'static str> {
    let (picker, _, inline) = layer_choice(id)?;
    (!inline).then_some(picker)
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if picker == "Drop_Shadow2dShape" {
        return Some(SHAPES.iter().enumerate().map(|(i, label)| item(format!("Pick_Shadow2dShape_{i}"), None, *label, "")).collect());
    }
    let shadow = match picker { LIGHT_LAYER_PICKER => false, SHADOW_LAYER_PICKER => true, _ => return None };
    let Some(entity) = components::current_owner(state, app) else { return Some(Vec::new()); };
    let mask = if shadow { &app.world.get::<ShadowCaster2D>(entity)?.target_sorting_layers } else { &app.world.get::<Light2D>(entity)?.target_sorting_layers };
    let prefix = if shadow { "Shadow2d" } else { "Light2d" };
    Some(SORTING_LAYERS_2D.iter().enumerate().map(|(i, (label, rank))| {
        item_ex(format!("Chk_{prefix}Layer_{i}"), None, *label, rank.to_string(), true, mask.bits() & (1 << i) != 0)
    }).collect())
}

fn create(state: &mut EditorState, app: &mut App, name: &str, edit: Edit, point: bool) {
    let parent = (name == "Shadow Caster 2D" && state.open_menu == OpenMenu::HierContext).then_some(state.selected).flatten();
    let scene_point = state.scene_ctx_point_2d.take();
    let origin = if point { scene_point.unwrap_or_default().with_z(0.0) } else { Default::default() };
    let record = CanvasSpawn {
        name: name.into(), parent: parent.map(CanvasSpawnParent::Existing), sibling_index: next_sibling(&app.world, parent),
        local: LocalTransform { translation: origin.to_array(), ..LocalTransform::IDENTITY }, components: vec![edit], ..Default::default()
    };
    if let Some(spawned) = state.commit_tx(app, TransactionBatch { label: format!("Create {name}"), ops: vec![SceneOp::SpawnCanvas(vec![record])] }) {
        state.select_entity(spawned.first().copied(), app);
    }
}

pub(crate) fn edit_light(state: &mut EditorState, app: &mut App, entity: Entity, f: impl FnOnce(&mut Light2D)) {
    if let Some(before) = app.world.get::<Light2D>(entity).cloned() {
        let mut after = before.clone();
        f(&mut after);
        if after != before { edit_components(state, app, entity, "Edit Light 2D", [Edit::Light2D(Some(after))]); }
    }
}

pub(crate) fn edit_caster(state: &mut EditorState, app: &mut App, entity: Entity, f: impl FnOnce(&mut ShadowCaster2D)) {
    if let Some(before) = app.world.get::<ShadowCaster2D>(entity).cloned() {
        let mut after = before.clone();
        f(&mut after);
        if after != before { edit_components(state, app, entity, "Edit Shadow Caster 2D", [Edit::ShadowCaster2D(Some(after))]); }
    }
}

pub(crate) fn set_radius(light: &mut Light2D, inner: bool, value: f32) {
    if !value.is_finite() { return; }
    let value = value.clamp(0.0, 1024.0);
    if inner {
        light.inner_radius = value;
        light.outer_radius = bounded(light.outer_radius, 0.0, 1024.0, 5.0).max(value);
    } else {
        light.outer_radius = value;
        light.inner_radius = bounded(light.inner_radius, 0.0, 1024.0, 0.5).min(value);
    }
}

pub(crate) fn clamp_rect_size(value: f32) -> f32 { value.clamp(1e-4_f32.next_up(), 4096.0) }

fn bounded(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() { value.clamp(min, max) } else { fallback }
}

pub(crate) fn change_vertex(state: &mut EditorState, app: &mut App, entity: Entity, index: usize, insert: bool) {
    edit_caster(state, app, entity, |caster| {
        let ShadowShape2D::Polygon { vertices } = &mut caster.shape else { return };
        if index >= vertices.len() { return; }
        if insert && vertices.len() < 64 {
            let a = Vec2::from_array(vertices[index]);
            let b = Vec2::from_array(vertices[(index + 1) % vertices.len()]);
            vertices.insert(index + 1, a.lerp(b, 0.5).to_array());
        } else if !insert && vertices.len() > 3 { vertices.remove(index); }
    });
    state.lighting_gizmo.vertex = None;
}

pub(crate) fn clean_vertices(vertices: &mut Vec<[f32; 2]>) {
    vertices.dedup_by(|a, b| Vec2::from_array(*a).distance_squared(Vec2::from_array(*b)) <= 1e-10);
    if vertices.len() > 1 && Vec2::from_array(vertices[0]).distance_squared(Vec2::from_array(vertices[vertices.len()-1])) <= 1e-10 { vertices.pop(); }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(field) = input_id(name) && focus_field(state, app, field) { return true; }
    match name {
        "Btn_SpriteOpenImporter" => {
            if let Some(sprite) = state.inspected_entity().and_then(|e| app.world.get::<SpriteRenderer>(e))
                && let Some(path) = crate::canvas_preview::resolve_sprite_source(state, sprite.sprite_guid, &sprite.sprite_path)
            { crate::sprite_draft_leave::reveal_asset(state, path); }
            return true;
        }
        "Btn_SceneToggle2dLighting" | "Btn_LightingScenePreview" => {
            if state.scene_is_2d {
                state.scene_lighting_2d = !state.scene_lighting_2d;
                state.lighting_stats.scene = None;
            }
            return true;
        }
        "Fold_Light2D" | "Fold_ShadowCaster2D" | "LightSec_2D" => {
            let id = ["Fold_Light2D", "Fold_ShadowCaster2D", "LightSec_2D"].into_iter().find(|id| *id == name).unwrap();
            if !state.canvas_fields_folded.remove(id) { state.canvas_fields_folded.insert(id); }
            return true;
        }
        "Create_GlobalLight2D" | "Create_PointLight2D" | "Create_SpotLight2D" | "Create_FreeformLight2D" => {
            let (kind, title, local) = match name {
                "Create_PointLight2D" => (Light2DKind::Point, "Point Light 2D", true),
                "Create_SpotLight2D" => (Light2DKind::Spot, "Spot Light 2D", true),
                "Create_FreeformLight2D" => (Light2DKind::Freeform, "Freeform Light 2D", true),
                _ => (Light2DKind::Global, "Global Light 2D", false),
            };
            let shape_vertices = if kind == Light2DKind::Freeform { Light2D::default_freeform_vertices() } else { Vec::new() };
            create(state, app, title, Edit::Light2D(Some(Light2D { kind, shape_vertices, ..Default::default() })), local);
            return true;
        }
        "Create_ShadowCaster2D" => {
            create(state, app, "Shadow Caster 2D", Edit::ShadowCaster2D(Some(ShadowCaster2D::default())), false);
            return true;
        }
        _ => {}
    }
    if let Some((prefix, entity)) = name.split_once('@').and_then(|(prefix, bits)| Some((prefix, Entity::try_from_bits(bits.parse().ok()?)?))) {
        match prefix {
            "Chk_Lighting2dEnabled" => { edit_light(state, app, entity, |light| light.enabled = !light.enabled); return true; }
            _ => {}
        }
    }
    let Some(entity) = state.inspected_entity() else { return false };
    match name {
        "AddComp_Light2D" if app.world.get::<Light2D>(entity).is_none() => edit_components(state, app, entity, "Add Light 2D", [Edit::Light2D(Some(Light2D::default()))]),
        "AddComp_ShadowCaster2D" if app.world.get::<ShadowCaster2D>(entity).is_none() => edit_components(state, app, entity, "Add Shadow Caster 2D", [Edit::ShadowCaster2D(Some(ShadowCaster2D::default()))]),
        "AddComp_Light2D" | "AddComp_ShadowCaster2D" => {}
        LIGHT_LAYER_PICKER => components::bind_named_menu(state, OpenMenu::CanvasPicker, LIGHT_LAYER_PICKER),
        SHADOW_LAYER_PICKER => components::bind_named_menu(state, OpenMenu::CanvasPicker, SHADOW_LAYER_PICKER),
        "Drop_Shadow2dShape" => reopen_picker(state, name),
        "Btn_Shadow2dEditPoly" => {
            if !app.world.get::<ShadowCaster2D>(entity).is_some_and(|caster| matches!(caster.shape, ShadowShape2D::Polygon { .. })) { return true; }
            let mode = (state.lighting_gizmo.polygon != Some(entity)).then_some(entity);
            if mode.is_some() {
                state.select_entity(Some(entity), app);
                state.focus_panel = FocusPanel::Scene;
                state.scene_is_2d = true;
                state.show_gizmos = true;
                state.open_dock_panel("scene_view", "Scene", &["game_view"]);
            }
            state.lighting_gizmo.polygon = mode;
            state.lighting_gizmo.vertex = None;
        }
        "Btn_Shadow2dMatchSprite" | "Btn_Shadow2dFromSprite" => {
            if let Some((size, offset)) = sprite_bounds(state, &app.world, entity) {
                edit_caster(state, app, entity, |caster| caster.shape = if name == "Btn_Shadow2dMatchSprite" {
                    ShadowShape2D::Rect { size: size.map(clamp_rect_size), offset }
                } else { ShadowShape2D::Polygon { vertices: corners(size, offset).into() } });
            }
        }
        "Btn_Shadow2dFlatten" => flatten(state, app, entity),
        "Seg_Renderer2dLightMode_Lit" | "Seg_Renderer2dLightMode_Unlit" => {
            if let Some(mut sprite) = app.world.get::<SpriteRenderer>(entity).cloned() {
                let mode = if name.ends_with("_Lit") { LightMode2D::Lit } else { LightMode2D::Unlit };
                if sprite.light_mode != mode {
                    sprite.light_mode = mode;
                    edit_components(state, app, entity, "Edit Light Mode", [Edit::Sprite(Some(sprite))]);
                }
            }
        }
        _ => return component_command(name, state, app, entity),
    }
    true
}

pub(crate) fn reopen_picker(state: &mut EditorState, id: &str) {
    state.canvas_picker = Some(id.into());
    state.open_menu = OpenMenu::CanvasPicker;
}

pub(crate) fn component_context(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    let reset = name == "CompCtx_Reset";
    let edit = match state.context_comp {
        Some(crate::state::CompKind::Light2D) => Edit::Light2D(reset.then(Light2D::default)),
        Some(crate::state::CompKind::ShadowCaster2D) => Edit::ShadowCaster2D(reset.then(ShadowCaster2D::default)),
        _ => return false,
    };
    edit_components(state, app, entity, if reset { "Reset 2D Lighting Component" } else { "Remove 2D Lighting Component" }, [edit]);
    true
}

fn component_command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if let Some((picker, index, inline)) = layer_choice(name) {
        if !inline && (state.canvas_picker.as_deref() != Some(picker) || components::current_owner(state, app) != Some(entity)) {
            return true;
        }
        let toggle = |mask: &SortingLayerMask2D| mask_from_bits(mask.bits() ^ (1 << index));
        if picker == SHADOW_LAYER_PICKER {
            edit_caster(state, app, entity, |caster| caster.target_sorting_layers = toggle(&caster.target_sorting_layers));
        } else {
            edit_light(state, app, entity, |light| light.target_sorting_layers = toggle(&light.target_sorting_layers));
        }
        return true;
    }
    if let Some(index) = name.strip_prefix("Pick_Shadow2dShape_").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < SHAPES.len()) {
        edit_caster(state, app, entity, |caster| if index != shape_index(&caster.shape) {
            caster.shape = match index {
                0 => ShadowShape2D::default(), 1 => ShadowShape2D::SpriteBounds,
                2 => ShadowShape2D::Polygon { vertices: UNIT_BOX.into() }, _ => ShadowShape2D::TilemapSolidCells,
            };
        });
        state.lighting_gizmo.polygon = None;
        state.lighting_gizmo.vertex = None;
        state.lighting_poly_scroll = 0.0;
        return true;
    }
    for (prefix, insert) in [("Btn_Shadow2dMid_", true), ("Btn_Shadow2dDel_", false)] {
        if let Some(i) = name.strip_prefix(prefix).and_then(|i| i.parse().ok()) { change_vertex(state, app, entity, i, insert); return true; }
    }
    match name {
        "Chk_Light2dEnabled" | "Btn_Light2dDisable" | "Chk_Light2dShadowsEnabled"
        | "Seg_Light2dKind_Global" | "Seg_Light2dKind_Point" | "Seg_Light2dKind_Spot" | "Seg_Light2dKind_Freeform"
        | "Btn_Light2dFreeformAddVert" | "Btn_Light2dFreeformReset"
        | "Btn_Light2dGlobalAmbient" | "Btn_Light2dGlobalDirectional"
        | "Btn_Light2dSelectAll" | "Btn_Light2dLayersAll" | "Btn_Light2dLayersNone" | "Btn_Light2dCleanLayers" | "Btn_Light2dSwapRadii" | "Btn_Light2dClampRadii" | "Btn_Light2dRepair" =>
            edit_light(state, app, entity, |light| match name {
                "Chk_Light2dEnabled" => light.enabled = !light.enabled,
                "Btn_Light2dDisable" => light.enabled = false,
                "Chk_Light2dShadowsEnabled" => light.shadows_enabled = !light.shadows_enabled,
                "Seg_Light2dKind_Global" => light.kind = Light2DKind::Global,
                "Seg_Light2dKind_Point" => light.kind = Light2DKind::Point,
                "Seg_Light2dKind_Spot" => light.kind = Light2DKind::Spot,
                "Seg_Light2dKind_Freeform" => {
                    light.kind = Light2DKind::Freeform;
                    if light.shape_vertices.len() < 3 {
                        light.shape_vertices = Light2D::default_freeform_vertices();
                    }
                }
                "Btn_Light2dFreeformAddVert" => {
                    if light.shape_vertices.len() < 3 {
                        light.shape_vertices = Light2D::default_freeform_vertices();
                    } else if light.shape_vertices.len() < 64 {
                        let last = *light.shape_vertices.last().unwrap();
                        let first = light.shape_vertices[0];
                        light.shape_vertices.push([(last[0] + first[0]) * 0.5, (last[1] + first[1]) * 0.5]);
                    }
                }
                "Btn_Light2dFreeformReset" => light.shape_vertices = Light2D::default_freeform_vertices(),
                "Btn_Light2dGlobalAmbient" => light.global_normal_dir = [0.0, 0.0, 1.0],
                "Btn_Light2dGlobalDirectional" => {
                    if light.directional_global_normal().is_none() {
                        light.global_normal_dir = [0.5, -0.5, 0.707];
                    }
                }
                "Btn_Light2dSelectAll" | "Btn_Light2dLayersAll" => light.target_sorting_layers = SortingLayerMask2D::All,
                "Btn_Light2dLayersNone" => light.target_sorting_layers = mask_from_bits(0),
                "Btn_Light2dCleanLayers" => light.target_sorting_layers = mask_from_bits(light.target_sorting_layers.bits()),
                "Btn_Light2dSwapRadii" | "Btn_Light2dClampRadii" => {
                    let a = bounded(light.inner_radius, 0.0, 1024.0, 0.5);
                    let b = bounded(light.outer_radius, 0.0, 1024.0, 5.0);
                    light.inner_radius = a.min(b);
                    light.outer_radius = if name == "Btn_Light2dSwapRadii" { a.max(b) } else { b };
                }
                _ => {
                    light.repair_point_height();
                    light.color = light.color.map(|n| bounded(n, 0.0, 1.0, 1.0));
                    light.intensity = bounded(light.intensity, 0.0, 64.0, 1.0);
                    light.falloff_exponent = bounded(light.falloff_exponent, 0.1, 16.0, 1.0);
                    light.shadow_strength = bounded(light.shadow_strength, 0.0, 1.0, 1.0);
                    light.shadow_softness = bounded(light.shadow_softness, 0.0, 2.0, 0.0);
                    light.outer_angle_deg = bounded(light.outer_angle_deg, 1.0, 360.0, 60.0);
                    light.inner_angle_deg = bounded(light.inner_angle_deg, 0.0, light.outer_angle_deg, 30.0);
                    light.falloff_distance = bounded(light.falloff_distance, 0.0, 512.0, 1.0);
                    if light.kind == Light2DKind::Freeform {
                        let valid_len = (3..=64).contains(&light.shape_vertices.len());
                        let valid_poly = valid_len && {
                            let verts: Vec<Vec2> = light.shape_vertices.iter().copied().map(Vec2::from_array).collect();
                            me_base::shadow_2d::ShadowPolygon2D::new(&verts).is_ok()
                        };
                        if !valid_poly {
                            light.shape_vertices = Light2D::default_freeform_vertices();
                        }
                    }
                    let d = light.global_normal_dir;
                    if !d.iter().all(|v| v.is_finite()) || d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= 1.0e-10 {
                        light.global_normal_dir = [0.0, 0.0, 1.0];
                    }
                }
            }),
        "Chk_Shadow2dEnabled" | "Chk_Shadow2dSelfShadows" | "Btn_Shadow2dLayersAll" | "Btn_Shadow2dLayersNone" | "Btn_Shadow2dCleanLayers"
        | "Btn_Shadow2dResetRect" | "Btn_Shadow2dResetBox" | "Btn_Shadow2dMerge" => {
            edit_caster(state, app, entity, |caster| match name {
                "Chk_Shadow2dEnabled" => caster.enabled = !caster.enabled,
                "Chk_Shadow2dSelfShadows" => caster.self_shadows = !caster.self_shadows,
                "Btn_Shadow2dLayersAll" => caster.target_sorting_layers = SortingLayerMask2D::All,
                "Btn_Shadow2dLayersNone" => caster.target_sorting_layers = mask_from_bits(0),
                "Btn_Shadow2dCleanLayers" => caster.target_sorting_layers = mask_from_bits(caster.target_sorting_layers.bits()),
                "Btn_Shadow2dResetRect" => caster.shape = ShadowShape2D::default(),
                "Btn_Shadow2dResetBox" => caster.shape = ShadowShape2D::Polygon { vertices: UNIT_BOX.into() },
                _ => if let ShadowShape2D::Polygon { vertices } = &mut caster.shape { clean_vertices(vertices); },
            });
            state.lighting_gizmo.vertex = None;
        }
        _ => return false,
    }
    true
}

fn flatten(state: &mut EditorState, app: &mut App, entity: Entity) {
    let Some(tr) = app.world.get::<LocalTransform>(entity).copied() else { return };
    // Parent linear transform maps these local basis vectors into the world XY plane.
    let parent = app.world.get::<me_ecs::ParentEntity>(entity).and_then(|p| transform(&app.world, p.0)).unwrap_or(Mat4::IDENTITY);
    let Some(normal) = parent.transpose().transform_vector3(Vec3::Z).try_normalize() else { return };
    let current_x = Quat::from_array(tr.rotation) * Vec3::X;
    let fallback = if normal.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let project = |axis| (axis - normal * normal.dot(axis)).try_normalize();
    let Some(x) = project(current_x).or_else(|| project(fallback)) else { return };
    let rotation = Quat::from_mat3(&Mat3::from_cols(x, normal.cross(x), normal)).to_array();
    let scale = tr.scale;
    let local = Mat4::from(LocalTransform { rotation, ..tr }.to_affine());
    if crate::lighting_2d_geometry::polygon_world(&UNIT_BOX, parent * local).is_err() {
        state.log("WARN", "Caster needs an invertible XY transform");
        return;
    }
    state.commit_tx(app, TransactionBatch { label: "Flatten Caster Rotation to Z-Only".into(), ops: vec![SceneOp::SetTransform { entity_bits: entity.to_bits(),
        translation: tr.translation, scale, rotation }] });
}

pub(crate) fn scroll_vertices(state: &mut EditorState, app: &App, step: f32) {
    let count = state.inspected_entity().and_then(|e| app.world.get::<ShadowCaster2D>(e)).and_then(|caster| {
        if let ShadowShape2D::Polygon { vertices } = &caster.shape { Some(vertices.len()) } else { None }
    }).unwrap_or(0);
    let max = (count.min(64) as f32 * crate::inspector_lighting_2d::VERTEX_ROW_H - crate::inspector_lighting_2d::VERTEX_LIST_H).max(0.0);
    if max > 0.0 { state.lighting_poly_scroll = (state.lighting_poly_scroll - step).clamp(0.0, max); }
    else { state.insp_scroll = (state.insp_scroll - step).clamp(0.0, state.scroll_max.get()[3]); }
}

pub(crate) fn transform(world: &World, entity: Entity) -> Option<Mat4> {
    world.get::<WorldTransform>(entity).map(|t| t.to_mat4())
}
