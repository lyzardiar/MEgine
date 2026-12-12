//! Screen-space support arrows and sectors for the Scene 2D physics overlay.

use super::{SOLID, one_way::sensor};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_base::{Mat4, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_physics::{Collider2D, ComputedTileColliderChunks2D, MIN_COLLIDER_SIZE_2D, OneWayPlatform2D, PhysicsWorld2D, TileChunkCollisionShape2D,
    TileColliderGeometryMode, TilemapCollider2D, effective_collider_2d, live_physics_transform_2d, effective_one_way_normal_2d};

pub(super) fn world_up(world: &World, entity: Entity, platform: OneWayPlatform2D) -> Option<Vec2> {
    let local = world.get::<LocalTransform>(entity)?;
    let (matrix, _) = live_physics_transform_2d(world, entity);
    Some(effective_one_way_normal_2d(&platform, local, &WorldTransform { matrix: matrix.to_cols_array() }))
}

pub(super) fn runtime_status(world: &World, entity: Entity) -> (bool, usize) {
    let Some(physics) = world.get_resource::<PhysicsWorld2D>() else { return (false, 0); };
    let hooked = world.get::<OneWayPlatform2D>(entity).is_some_and(|p| p.enabled) && !sensor(world, entity)
        && physics.one_way_platform_has_active_hooks(entity);
    (hooked, if hooked { physics.one_way_pass_through_actor_count(entity) } else { 0 })
}

/// Anchor in the live physics pose. Collider2D takes precedence when both shapes are usable.
pub(super) fn anchor(world: &World, entity: Entity) -> Option<Vec3> {
    let local = world.get::<LocalTransform>(entity)?;
    let (matrix, active) = live_physics_transform_2d(world, entity);
    if !active { return None; }
    let origin = matrix.w_axis.truncate();
    if let Some(collider) = world.get::<Collider2D>(entity) {
        let transform = WorldTransform { matrix: matrix.to_cols_array() };
        if let Some(effective) = effective_collider_2d(collider, local, &transform) { return Some(effective.center.extend(origin.z)); }
    }
    let tilemap = world.get::<TilemapCollider2D>(entity).filter(|t| t.enabled)?;
    tilemap_anchor(matrix, tilemap, world.get::<ComputedTileColliderChunks2D>(entity))
}

fn tilemap_anchor(matrix: Mat4, tilemap: &TilemapCollider2D, chunks: Option<&ComputedTileColliderChunks2D>) -> Option<Vec3> {
    let origin = matrix.w_axis.truncate();
    let x = matrix.x_axis.truncate().truncate();
    let y = matrix.y_axis.truncate().truncate();
    let scale = Vec2::new(x.length(), y.length());
    if !origin.is_finite() || !scale.is_finite() || scale.min_element() < MIN_COLLIDER_SIZE_2D { return None; }
    // Match the Tilemap collider frame: world X gives the rotation, the XY determinant gives the remaining reflection.
    let signed_scale = Vec2::new(scale.x, scale.y.copysign(x.as_dvec2().perp_dot(y.as_dvec2()) as f32));
    let rotation = Vec2::from_angle(x.y.atan2(x.x));
    let offset = Vec2::from_array(tilemap.offset.map(|n| if n.is_finite() { n } else { 0.0 }));
    let mut bounds: Option<[Vec2; 2]> = None;
    let mut grow = |point: Vec2| {
        let world = origin.truncate() + rotation.rotate((point + offset) * signed_scale);
        if !world.is_finite() { return; }
        let corners = bounds.get_or_insert([world; 2]);
        corners[0] = corners[0].min(world);
        corners[1] = corners[1].max(world);
    };
    if let Some(chunks) = chunks {
        for chunk in chunks.chunks.values() {
            match (&chunk.shape, tilemap.geometry_mode) {
                (TileChunkCollisionShape2D::Rectangles(rectangles), TileColliderGeometryMode::MergedRects) => {
                    for &(center, half) in rectangles {
                        let (c, h) = (Vec2::from_array(center), Vec2::from_array(half));
                        if !c.is_finite() || !h.is_finite() || h.min_element() <= 0.0 { continue; }
                        for sign in [Vec2::ONE, -Vec2::ONE, Vec2::new(1.0, -1.0), Vec2::new(-1.0, 1.0)] { grow(c + sign * h); }
                    }
                }
                (TileChunkCollisionShape2D::Polylines(rings), TileColliderGeometryMode::OutlinePolylines) => {
                    for ring in rings {
                        if ring.len() < 3 || ring.iter().any(|p| !Vec2::from_array(*p).is_finite()) || ring.windows(2).all(|pair| pair[0] == pair[1]) { continue; }
                        for &point in ring { grow(Vec2::from_array(point)); }
                    }
                }
                _ => {}
            }
        }
    }
    Some(bounds.map_or(origin, |[min, max]| (min * 0.5 + max * 0.5).extend(origin.z)))
}

/// Logical viewport segments before clipping and dash emission. Shared by rendering and headless QA.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OneWaySegment {
    #[allow(dead_code)] // Entity identity is used by headless QA.
    pub entity: Entity,
    pub start: Vec2,
    pub end: Vec2,
    pub width: f32,
    pub color: [f32; 4],
    pub dashed: bool,
    pub offset: f32,
}

pub(crate) fn one_way_segments(app: &mut App, state: &EditorState, viewport: Vec2, matrix: Mat4) -> Vec<OneWaySegment> {
    if !state.scene_is_2d || !viewport.is_finite() || viewport.min_element() <= 0.0 { return Vec::new(); }
    let mut query = app.world.query::<(Entity, &OneWayPlatform2D)>();
    let mut platforms: Vec<_> = query.iter(&app.world).filter_map(|(entity, &platform)| {
        let selected = state.selected == Some(entity);
        if (!selected && (!state.show_gizmos || !platform.enabled)) || state.hidden_entities.contains(&entity.to_bits()) { return None; }
        let anchor = anchor(&app.world, entity)?;
        let clip = matrix * anchor.extend(1.0);
        let ndc = clip.truncate() / clip.w;
        if !ndc.is_finite() || !(0.0..=1.0).contains(&ndc.z) { return None; }
        let origin = Vec2::new(1.0 + ndc.x, 1.0 - ndc.y) * viewport * 0.5;
        if origin.x < -44.0 || origin.y < -44.0 || origin.x > viewport.x + 44.0 || origin.y > viewport.y + 44.0 { return None; }
        let normal = world_up(&app.world, entity, platform)?;
        let warn = sensor(&app.world, entity) || (state.is_playing && runtime_status(&app.world, entity).1 > 0);
        Some((selected, entity, origin, Vec2::new(normal.x, -normal.y), platform.sanitized(), warn))
    }).collect();
    platforms.sort_unstable_by_key(|(selected, entity, ..)| (*selected, entity.to_bits()));
    let mut segments = Vec::with_capacity(platforms.len() * 22);
    for (selected, entity, origin, direction, platform, warn) in platforms {
        let (color, width, dashed) = if !platform.enabled { (pk::MUTED, 1.0, true) }
            else if warn { (pk::WARN, 1.2, true) }
            else { (SOLID, if selected { 2.0 } else { 1.2 }, false) };
        let style = OneWaySegment { entity, start: origin, end: origin, width, color, dashed, offset: 0.0 };
        let mut line = |start, end, offset| segments.push(OneWaySegment { start, end, offset, ..style });
        let tangent = Vec2::new(-direction.y, direction.x) * 8.0;
        let tip = origin + direction * 36.0;
        line(origin - tangent, origin + tangent, 0.0);
        line(origin, tip, 0.0);
        for wing in [-30.0_f32, 30.0] {
            line(tip, tip - Vec2::from_angle(wing.to_radians()).rotate(direction) * 7.0, 0.0);
        }
        let style = if dashed { style } else { OneWaySegment { width: 1.0, color: [0.34, 0.89, 0.54, 0.72], ..style } };
        let mut line = |start, end, offset| segments.push(OneWaySegment { start, end, offset, ..style });
        let half = platform.surface_arc_deg.to_radians() * 0.5;
        let point = |i| origin + Vec2::from_angle(-half + half * i as f32 / 8.0).rotate(direction) * 26.0;
        line(origin, point(0), 0.0);
        let mut offset = 0.0;
        for i in 0..16 {
            let (start, end) = (point(i), point(i + 1));
            line(start, end, offset);
            offset += start.distance(end);
        }
        line(origin, point(16), 0.0);
    }
    segments
}
