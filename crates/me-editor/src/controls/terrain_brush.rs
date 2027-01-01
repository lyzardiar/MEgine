//! Live 3D viewport brush tool for `Terrain3D` sculpting, splat painting, and foliage scatter.

use crate::controls_ctx::find_named_rect;
use crate::gizmo_drag::scene_ray;
use crate::state::EditorState;
use me_app::App;
use me_base::{Mat4, Vec3};
use me_ecs::{Entity, WorldTransform};
use me_render::overlay::OverlayLine;
use me_render::{Terrain3D, TerrainBrush3D, TerrainBrushMode, TerrainRayHit, apply_terrain_brush};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::{UiRect, UiTree};
use std::f32::consts::TAU;

const BRUSH_RING_SEGMENTS: usize = 24;
const BRUSH_RING_COLOR: [f32; 4] = [0.28, 0.90, 0.64, 0.96];
const BRUSH_CENTER_COLOR: [f32; 4] = [1.0, 0.78, 0.28, 0.96];
const BRUSH_MAX_DIST: f32 = 2000.0;
const BRUSH_STAMP_DT: f32 = 1.0 / 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrushToolKind {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Splat,
    Foliage,
    EraseFoliage,
}

#[derive(Clone, Debug)]
pub(crate) struct TerrainBrushState {
    pub active_mode: Option<TerrainBrushMode>,
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
    pub splat_layer: u8,
    pub foliage_density: f32,
    pub flatten_target: f32,
    pub hover_hit: Option<TerrainRayHit>,
    pub dragging_entity: Option<Entity>,
    pub stroke_before: Option<Terrain3D>,
    pub stroke_dirty: bool,
    pub stroke_seed: u32,
}

impl Default for TerrainBrushState {
    fn default() -> Self {
        Self {
            active_mode: None,
            radius: 6.0,
            strength: 0.6,
            falloff: 0.5,
            splat_layer: 0,
            foliage_density: 0.35,
            flatten_target: 0.0,
            hover_hit: None,
            dragging_entity: None,
            stroke_before: None,
            stroke_dirty: false,
            stroke_seed: 1337,
        }
    }
}

impl TerrainBrushState {
    pub(crate) fn active(&self) -> bool {
        self.active_mode.is_some()
    }

    pub(crate) fn dragging(&self) -> bool {
        self.dragging_entity.is_some()
    }

    pub(crate) fn tool_kind(&self) -> Option<BrushToolKind> {
        self.active_mode.map(|mode| match mode {
            TerrainBrushMode::Raise => BrushToolKind::Raise,
            TerrainBrushMode::Lower => BrushToolKind::Lower,
            TerrainBrushMode::Smooth => BrushToolKind::Smooth,
            TerrainBrushMode::Flatten { .. } => BrushToolKind::Flatten,
            TerrainBrushMode::PaintSplat { .. } => BrushToolKind::Splat,
            TerrainBrushMode::PaintFoliage { .. } => BrushToolKind::Foliage,
            TerrainBrushMode::EraseFoliage => BrushToolKind::EraseFoliage,
        })
    }

    pub(crate) fn effective_brush(&self) -> Option<TerrainBrush3D> {
        let mode = match self.active_mode? {
            TerrainBrushMode::Flatten { .. } => TerrainBrushMode::Flatten {
                target_height: self.flatten_target,
            },
            TerrainBrushMode::PaintSplat { .. } => TerrainBrushMode::PaintSplat {
                layer: self.splat_layer.min(3),
            },
            TerrainBrushMode::PaintFoliage { prototype_index, .. } => {
                TerrainBrushMode::PaintFoliage {
                    prototype_index,
                    density: self.foliage_density,
                }
            }
            other => other,
        };
        Some(TerrainBrush3D {
            mode,
            radius: self.radius.clamp(0.5, 64.0),
            strength: self.strength.clamp(0.05, 4.0),
            falloff: self.falloff.clamp(0.0, 1.0),
            seed: self.stroke_seed,
        })
    }
}

pub(crate) fn handle_command(
    name: &str,
    brush: &mut TerrainBrushState,
    world: Option<&mut me_ecs::World>,
) -> bool {
    if let Some(layer) = name.strip_prefix("TerrainBrushLayer_").and_then(|s| s.parse::<u8>().ok()) {
        brush.splat_layer = layer.min(3);
        if matches!(brush.active_mode, Some(TerrainBrushMode::PaintSplat { .. })) {
            brush.active_mode = Some(TerrainBrushMode::PaintSplat { layer: brush.splat_layer });
        }
        return true;
    }
    let next = match name {
        "TerrainBrush_Off" => None,
        "TerrainBrush_Raise" => Some(TerrainBrushMode::Raise),
        "TerrainBrush_Lower" => Some(TerrainBrushMode::Lower),
        "TerrainBrush_Smooth" => Some(TerrainBrushMode::Smooth),
        "TerrainBrush_Flatten" => Some(TerrainBrushMode::Flatten {
            target_height: brush.flatten_target,
        }),
        "TerrainBrush_Splat" => Some(TerrainBrushMode::PaintSplat {
            layer: brush.splat_layer.min(3),
        }),
        "TerrainBrush_Foliage" => Some(TerrainBrushMode::PaintFoliage {
            prototype_index: 0,
            density: brush.foliage_density,
        }),
        "TerrainBrush_EraseFoliage" => Some(TerrainBrushMode::EraseFoliage),
        _ => return false,
    };
    if next != brush.active_mode || brush.dragging() {
        cancel(brush, world);
    }
    brush.active_mode = next;
    if next.is_none() {
        brush.hover_hit = None;
    }
    true
}

pub(crate) fn handle_slider(name: &str, t: f32, brush: &mut TerrainBrushState) -> bool {
    match name {
        "Slider_TerrainBrushRadius" => brush.radius = 0.5 + t * 31.5,
        "Slider_TerrainBrushStrength" => brush.strength = 0.05 + t * 3.95,
        "Slider_TerrainBrushFalloff" => brush.falloff = t,
        "Slider_TerrainBrushDensity" => {
            brush.foliage_density = 0.05 + t * 1.95;
            if let Some(TerrainBrushMode::PaintFoliage { prototype_index, .. }) = brush.active_mode {
                brush.active_mode = Some(TerrainBrushMode::PaintFoliage {
                    prototype_index,
                    density: brush.foliage_density,
                });
            }
        }
        _ => return false,
    }
    true
}

fn selected_terrain(state: &EditorState, app: &App) -> Option<(Entity, Mat4)> {
    if state.is_playing || state.scene_is_2d || !state.tools.terrain_brush.active() {
        return None;
    }
    let entity = state.selected?;
    if state.locked_entities.contains(&entity.to_bits()) {
        return None;
    }
    app.world.get::<Terrain3D>(entity)?;
    let world_mat = app
        .world
        .get::<WorldTransform>(entity)
        .map_or(Mat4::IDENTITY, WorldTransform::to_mat4);
    Some((entity, world_mat))
}

fn raycast_selected(
    state: &EditorState,
    app: &App,
    cursor_px: [f32; 2],
    rect: UiRect,
) -> Option<(Entity, TerrainRayHit)> {
    let (entity, world_mat) = selected_terrain(state, app)?;
    let terrain = app.world.get::<Terrain3D>(entity)?;
    let ray = scene_ray(state, cursor_px, rect);
    let hit = terrain.raycast_world(world_mat, ray.origin, ray.direction, BRUSH_MAX_DIST)?;
    Some((entity, hit))
}

pub(crate) fn update_hover(
    state: &mut EditorState,
    app: &App,
    tree: Option<&UiTree>,
    cursor_px: [f32; 2],
) {
    let hit = tree
        .and_then(|t| find_named_rect(t, "scene_view"))
        .filter(|rect| rect.contains(cursor_px[0], cursor_px[1]))
        .and_then(|rect| raycast_selected(state, app, cursor_px, rect))
        .map(|(_, hit)| hit);
    state.tools.terrain_brush.hover_hit = hit;
}

pub(crate) fn press(
    state: &mut EditorState,
    app: &mut App,
    cursor_px: [f32; 2],
    rect: UiRect,
) -> bool {
    let Some((entity, hit)) = raycast_selected(state, app, cursor_px, rect) else {
        return false;
    };
    let Some(terrain_clone) = app.world.get::<Terrain3D>(entity).cloned() else {
        return false;
    };
    let target_height = terrain_clone.sample_height_local(hit.local_xz[0], hit.local_xz[1]);
    let brush_state = &mut state.tools.terrain_brush;
    if matches!(brush_state.active_mode, Some(TerrainBrushMode::Flatten { .. })) {
        brush_state.flatten_target = target_height;
    }
    brush_state.stroke_seed = brush_state.stroke_seed.wrapping_add(197).max(1);
    brush_state.stroke_before = Some(terrain_clone);
    brush_state.dragging_entity = Some(entity);
    brush_state.stroke_dirty = false;
    brush_state.hover_hit = Some(hit);
    let Some(brush) = brush_state.effective_brush() else {
        return false;
    };
    if let Some(mut terrain) = app.world.get_mut::<Terrain3D>(entity) {
        if apply_terrain_brush(&mut terrain, &brush, hit.local_xz, BRUSH_STAMP_DT) {
            state.tools.terrain_brush.stroke_dirty = true;
            state.scene_dirty = true;
        }
    }
    true
}

pub(crate) fn drag(
    state: &mut EditorState,
    app: &mut App,
    tree: Option<&UiTree>,
    cursor_px: [f32; 2],
) -> bool {
    let Some(entity) = state.tools.terrain_brush.dragging_entity else {
        return false;
    };
    let Some(rect) = tree.and_then(|t| find_named_rect(t, "scene_view")) else {
        return true;
    };
    let Some((hit_entity, hit)) = raycast_selected(state, app, cursor_px, rect) else {
        state.tools.terrain_brush.hover_hit = None;
        return true;
    };
    if hit_entity != entity {
        return true;
    }
    state.tools.terrain_brush.hover_hit = Some(hit);
    state.tools.terrain_brush.stroke_seed = state.tools.terrain_brush.stroke_seed.wrapping_add(31).max(1);
    let Some(brush) = state.tools.terrain_brush.effective_brush() else {
        return true;
    };
    if let Some(mut terrain) = app.world.get_mut::<Terrain3D>(entity) {
        if apply_terrain_brush(&mut terrain, &brush, hit.local_xz, BRUSH_STAMP_DT) {
            state.tools.terrain_brush.stroke_dirty = true;
            state.scene_dirty = true;
        }
    }
    true
}

pub(crate) fn release(state: &mut EditorState, app: &mut App) {
    let brush = &mut state.tools.terrain_brush;
    let Some(entity) = brush.dragging_entity.take() else {
        return;
    };
    let before = brush.stroke_before.take();
    let dirty = std::mem::take(&mut brush.stroke_dirty);
    if !dirty {
        return;
    }
    let Some(before) = before else {
        return;
    };
    let Some(after) = app.world.get::<Terrain3D>(entity).cloned() else {
        return;
    };
    // Restore pre-stroke state so TransactionLog captures exact undo snapshot.
    if let Some(mut current) = app.world.get_mut::<Terrain3D>(entity) {
        *current = before;
    }
    let label = match state.tools.terrain_brush.active_mode {
        Some(TerrainBrushMode::Raise) => "Terrain Brush Raise",
        Some(TerrainBrushMode::Lower) => "Terrain Brush Lower",
        Some(TerrainBrushMode::Smooth) => "Terrain Brush Smooth",
        Some(TerrainBrushMode::Flatten { .. }) => "Terrain Brush Flatten",
        Some(TerrainBrushMode::PaintSplat { .. }) => "Terrain Brush Splat",
        Some(TerrainBrushMode::PaintFoliage { .. }) => "Terrain Brush Foliage",
        Some(TerrainBrushMode::EraseFoliage) => "Terrain Brush Erase Foliage",
        None => "Terrain Brush Stroke",
    };
    state.commit_tx(
        app,
        TransactionBatch {
            label: label.into(),
            ops: vec![SceneOp::SetTerrain3D {
                entity_bits: entity.to_bits(),
                value: Some(Box::new(after)),
            }],
        },
    );
    me_scene::terrain_runtime::sync_terrain_colliders(&mut app.world);
}

pub(crate) fn cancel(brush: &mut TerrainBrushState, world: Option<&mut me_ecs::World>) -> bool {
    let dragging = brush.dragging_entity.take();
    let before = brush.stroke_before.take();
    let dirty = std::mem::take(&mut brush.stroke_dirty);
    brush.hover_hit = None;
    if let (Some(entity), Some(before), true, Some(world)) = (dragging, before, dirty, world)
        && let Some(mut current) = world.get_mut::<Terrain3D>(entity)
    {
        *current = before;
        return true;
    }
    false
}

pub(crate) fn append_overlay_lines(out: &mut Vec<OverlayLine>, app: &App, state: &EditorState) {
    if !state.show_gizmos || state.scene_is_2d || !state.tools.terrain_brush.active() {
        return;
    }
    let Some(hit) = state.tools.terrain_brush.hover_hit else {
        return;
    };
    let Some((entity, world_mat)) = selected_terrain(state, app) else {
        return;
    };
    let Some(terrain) = app.world.get::<Terrain3D>(entity) else {
        return;
    };
    let radius = state.tools.terrain_brush.radius.clamp(0.5, 64.0);
    let mut ring = [Vec3::ZERO; BRUSH_RING_SEGMENTS];
    for (i, pt) in ring.iter_mut().enumerate() {
        let angle = TAU * i as f32 / BRUSH_RING_SEGMENTS as f32;
        let (s, c) = angle.sin_cos();
        let sample = hit.world_pos + Vec3::new(c * radius, 0.0, s * radius);
        let y = terrain
            .sample_height_world(world_mat, sample.x, sample.z)
            .unwrap_or(hit.world_pos.y)
            + 0.08;
        *pt = Vec3::new(sample.x, y, sample.z);
    }
    for i in 0..BRUSH_RING_SEGMENTS {
        out.push(OverlayLine {
            from: ring[i],
            to: ring[(i + 1) % BRUSH_RING_SEGMENTS],
            color: BRUSH_RING_COLOR,
        });
    }
    let normal = if hit.normal.length_squared() > 1e-4 { hit.normal.normalize() } else { Vec3::Y };
    out.push(OverlayLine {
        from: hit.world_pos,
        to: hit.world_pos + normal * (radius * 0.35).clamp(0.5, 4.0),
        color: BRUSH_CENTER_COLOR,
    });
}
